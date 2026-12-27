//! A LoRa node with MeshCore's companion firmware, connected over USB, too. For the transmitter check: it sends whenever it should, and
//! its power and frequency change without anybody's hands. Own code, after the project's public description of the protocol.
//!
//! What it sends is nonsense for nobody: raw packets with an empty path, and no other node passes these on. Only the few commands below
//! can go out. None of them touches its name, keys, contacts or messages. In the end, it gets its own settings back.
use crate::prologix::Res;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const START: u8 = 1;
const RADIO: u8 = 11;
const POWER: u8 = 12;
const TUNING: u8 = 21;
const QUERY: u8 = 22;
const SEND: u8 = 25;
const GET_TUNING: u8 = 43;
const STATS: u8 = 56;
const MAY_REPEAT: u8 = 60;
/// Its answers, and what it says instead if it doesn't like something.
const OK: u8 = 0;
const ERROR: u8 = 1;
const SELF_INFO: u8 = 5;
const DEVICE_INFO: u8 = 13;
const TUNING_INFO: u8 = 23;
const STATS_INFO: u8 = 24;
const REPEAT_INFO: u8 = 26;
const FULL: u8 = 3;
const NOT_ALLOWED: u8 = 6;
/// The longest message in both directions, and the longest packet that it sends for us.
const FRAME: usize = 176;
pub const BYTES: usize = 170;
const PATIENCE: Duration = Duration::from_secs(3);
const GONE: &str = "the node is gone from USB";
/// The least power that it can be set to, in dBm. Older versions of the firmware begin at 1.
const LEAST: i8 = -9;
/// Where such nodes may send, in MHz. It only leaves its own frequency for others in the same range.
const BANDS: [(f64, f64); 3] = [(433.05, 434.79), (863.0, 870.0), (902.0, 928.0)];

/// Bytes in both directions. That's a serial port, or a node that a test makes up.
pub trait Wire: Read + Write + Send {}
impl<T: Read + Write + Send> Wire for T {}

/// The serial ports over USB that could be a node: their names, and what's there. `adapter`: this one is the analyzer's.
pub fn ports(adapter: &str) -> Vec<(String, String)> {
    let real = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|_| p.into());
    let mut all: Vec<_> = serialport::available_ports().unwrap_or_default().into_iter().filter_map(|p| {
        // macOS lists every port twice; the cu.* one is right for us
        let serialport::SerialPortType::UsbPort(u) = p.port_type else { return None };
        if p.port_name.starts_with("/dev/tty.") || real(&p.port_name) == real(adapter) {
            return None;
        }
        let (maker, product) = (u.manufacturer.unwrap_or_default(), u.product.unwrap_or_default());
        // many products already have the maker's name in them
        let what = if product.to_lowercase().contains(&maker.to_lowercase()) { product } else { format!("{maker} {product}") };
        (!what.to_lowercase().contains("prologix")).then(|| (p.port_name, what.replace('_', " ").trim().to_string()))
    }).collect();
    all.sort();
    all
}

/// What a node is set to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub power: i8,
    pub khz: u32,
    /// The bandwidth in Hz, the spreading factor and the coding rate.
    pub width: u32,
    pub sf: u8,
    pub cr: u8,
    /// Whether it passes on what others send. Only newer versions tell.
    repeats: Option<bool>,
    /// How long it waits before it passes something on, and after it has sent something. Both in thousandths.
    tuning: Option<(u32, u32)>,
}

impl Settings {
    /// How long a packet with so many bytes is on the air, in s. That's from the data sheet of the SX1262, with MeshCore's preamble.
    pub fn airtime(&self, bytes: usize) -> f64 {
        let (n, sf) = (bytes as f64 + 2.0, f64::from(self.sf));
        let symbol = sf.exp2() / f64::from(self.width);
        let (preamble, slow) = (if self.sf <= 8 { 32.0 } else { 16.0 }, if symbol >= 0.016 { 2.0 } else { 0.0 });
        let quick = self.sf < 7;
        let bits = 8.0 * n + 16.0 - 4.0 * sf + if quick { 20.0 } else { 28.0 };
        (preamble + if quick { 6.25 } else { 4.25 } + 8.0 + (bits.max(0.0) / (4.0 * (sf - slow))).ceil() * f64::from(self.cr)) * symbol
    }

    /// So many bytes make a packet that comes close to this time.
    fn bytes_for(&self, secs: f64) -> usize {
        (8..=BYTES).min_by(|a, b| (self.airtime(*a) - secs).abs().total_cmp(&(self.airtime(*b) - secs).abs())).unwrap_or(BYTES)
    }

    /// Some frequencies in Hz from one edge of its band to the other.
    pub fn band(&self) -> Vec<f64> {
        let mhz = f64::from(self.khz) / 1e3;
        let Some((lo, hi)) = BANDS.into_iter().find(|(lo, hi)| (*lo..=*hi).contains(&mhz)) else { return vec![] };
        let (room, most) = (f64::from(self.width) / 2e6 + 0.05, if hi - lo > 20.0 { 10.0 } else { 6.0 });
        let (from, to) = (lo + room.max(0.02 * (hi - lo)), hi - room.max(0.02 * (hi - lo)));
        (0..=most as usize).map(|k| ((from + (to - from) * k as f64 / most) * 1e3).round() * 1e3).collect()
    }

    fn json(&self) -> Value {
        json!({"power": self.power, "khz": self.khz, "width": self.width, "sf": self.sf, "cr": self.cr, "repeats": self.repeats, "tuning": self.tuning.map(|(a, b)| [a, b])})
    }

    fn read(v: &Value) -> Option<Self> {
        let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
        let tuning = v["tuning"][0].as_u64().zip(v["tuning"][1].as_u64()).map(|(a, b)| (a as u32, b as u32));
        Some(Self { power: v["power"].as_i64()? as i8, khz: n("khz")?, width: n("width")?, sf: n("sf")? as u8, cr: n("cr")? as u8, repeats: v["repeats"].as_bool(), tuning })
    }
}

pub struct Node {
    wire: Box<dyn Wire>,
    heard: Vec<u8>,
    /// What it had when it came, and has to get back.
    pub own: Settings,
    pub now: Settings,
    /// The highest power that it lets anybody set.
    pub most: i8,
    /// No more than that while it's measured. Behind the chip, there can be an amplifier that breaks with all that the firmware allows.
    pub limit: i8,
    /// How strong it is with its lowest power has been looked at, and it can have more.
    pub tried: bool,
    pub maker: String,
    pub version: String,
    /// It passes on what others send. A new frequency switches that off, and at its own one, it couldn't be switched on again.
    pub fixed: bool,
    /// Its own settings, in a file for as long as it has others. If the program gets ended meanwhile, the next time puts them back.
    /// `id` tells whose they are.
    notes: PathBuf,
    id: String,
    seed: u64,
}

impl Node {
    pub fn open(path: &str, notes: PathBuf) -> Res<Self> {
        // without DTR, those with a USB port of their own say nothing
        let port = serialport::new(path, 115_200).dtr_on_open(true).timeout(Duration::from_millis(20)).open().map_err(|e| match e.kind() {
            serialport::ErrorKind::Io(ErrorKind::PermissionDenied) => format!("the node's port {path} can't be opened, because your user isn't allowed to. On Linux, the group that it belongs to is \
                dialout, or uucp on Arch. The adapter for the analyzer needs that, too: see the installation notes"),
            _ => format!("the node's port {path} can't be opened: {e}. Is another program connected to it?"),
        })?;
        std::thread::sleep(Duration::from_millis(200));
        Self::with(Box::new(port), notes)
    }

    fn with(wire: Box<dyn Wire>, notes: PathBuf) -> Res<Self> {
        let none = Settings { power: 0, khz: 0, width: 0, sf: 0, cr: 0, repeats: None, tuning: None };
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64) | 1;
        let mut n = Self { wire, heard: vec![], own: none, now: none, most: 0, limit: 0, tried: false, maker: String::new(), version: String::new(), fixed: false, notes, id: String::new(), seed };
        let about = n.ask(QUERY, &[3], DEVICE_INFO).map_err(|e| format!("{e}. Only nodes with MeshCore's companion firmware for USB can be operated from here"))?;
        let text = |from: usize, to: usize| about.get(from..to.min(about.len())).map(|b| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(b)).trim().to_string()).unwrap_or_default();
        (n.maker, n.version) = (text(20, 60), text(60, 80));
        let repeats = about.get(80).map(|r| *r == 1);
        n.look()?;
        n.limit = n.most;
        // versions before this one don't tell. Then it stays as it is
        let tuning = n.ask(GET_TUNING, &[], TUNING_INFO).ok().and_then(|t| Some((number(&t, 1)?, number(&t, 5)?)));
        (n.now.repeats, n.now.tuning) = (repeats, tuning);
        if repeats == Some(true) {
            // from where to where it may, in kHz
            let all = n.ask(MAY_REPEAT, &[], REPEAT_INFO).unwrap_or_default();
            n.fixed = !(1..all.len()).step_by(8).any(|i| number(&all, i).zip(number(&all, i + 4)).is_some_and(|(lo, hi)| (lo..=hi).contains(&n.now.khz)));
        }
        let left: Option<Value> = std::fs::read(&n.notes).ok().and_then(|t| serde_json::from_slice(&t).ok());
        n.own = left.filter(|v| v["id"] == n.id).and_then(|v| Settings::read(&v["own"])).unwrap_or(n.now);
        let kept = json!({"id": n.id, "own": n.own.json()}).to_string();
        std::fs::create_dir_all(n.notes.parent().unwrap_or(&n.notes)).and_then(|()| std::fs::write(&n.notes, kept)).map_err(|e| format!("the node's settings can't be noted: {e}"))?;
        Ok(n)
    }

    /// The next message from the node. None if there's none until then.
    fn frame(&mut self, end: Instant) -> Res<Option<Vec<u8>>> {
        let mut chunk = [0u8; 512];
        loop {
            let from = self.heard.iter().position(|b| *b == b'>').unwrap_or(self.heard.len());
            self.heard.drain(..from);
            if self.heard.len() >= 3 {
                let n = usize::from(u16::from_le_bytes([self.heard[1], self.heard[2]]));
                if n == 0 || n > FRAME {
                    self.heard.remove(0);
                    continue;
                }
                if self.heard.len() >= 3 + n {
                    return Ok(Some(self.heard.drain(..3 + n).skip(3).collect()));
                }
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            match self.wire.read(&mut chunk) {
                Ok(n) => self.heard.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(_) => return Err(GONE.into()),
            }
        }
    }

    /// Send a command and wait for the answer. What the node reports by itself meanwhile isn't looked at. An error is its number.
    fn command(&mut self, command: u8, data: &[u8], want: u8) -> Res<Result<Vec<u8>, u8>> {
        assert!([START, RADIO, POWER, TUNING, QUERY, SEND, GET_TUNING, STATS, MAY_REPEAT].contains(&command), "that command isn't meant to be used");
        let mut out = vec![b'<'];
        out.extend((data.len() as u16 + 1).to_le_bytes());
        out.push(command);
        out.extend(data);
        self.wire.write_all(&out).and_then(|()| self.wire.flush()).map_err(|_| GONE)?;
        let end = Instant::now() + PATIENCE;
        while let Some(f) = self.frame(end)? {
            if f[0] == want {
                return Ok(Ok(f));
            }
            if f[0] == ERROR {
                return Ok(Err(f.get(1).copied().unwrap_or(0)));
            }
        }
        Err("the node doesn't answer".into())
    }

    fn ask(&mut self, command: u8, data: &[u8], want: u8) -> Res<Vec<u8>> {
        self.command(command, data, want)?.map_err(|e| format!("the node refused a command (number {command}, error {e})"))
    }

    /// Read its settings.
    fn look(&mut self) -> Res<()> {
        let mut hello = vec![0; 7];
        hello.extend(b"EasyATE");
        let r = self.ask(START, &hello, SELF_INFO)?;
        let (Some(khz), Some(width), Some([sf, cr])) = (number(&r, 48), number(&r, 52), r.get(56..58)) else { return Err("the node's answer is too short".into()) };
        self.now = Settings { power: r[2] as i8, khz, width, sf: *sf, cr: *cr, ..self.now };
        (self.most, self.id) = (r[3] as i8, Sha256::digest(&r[4..36]).iter().take(8).map(|b| format!("{b:02x}")).collect());
        Ok(())
    }

    /// From now on, it never sends with more than that.
    pub fn up_to(&mut self, limit: i8) {
        self.limit = limit.min(self.most).max(LEAST);
    }

    /// Set its power in dBm. False if it can't have that one.
    pub fn power(&mut self, dbm: i8) -> Res<bool> {
        if dbm > self.limit { Err(self.too_much(dbm)) } else { self.set_power(dbm) }
    }

    fn too_much(&self, dbm: i8) -> String {
        format!("a power setting of {dbm} is more than the {} that this node may have here", self.limit)
    }

    fn set_power(&mut self, dbm: i8) -> Res<bool> {
        match self.command(POWER, &[dbm as u8], OK)? {
            Ok(_) => self.look().map(|()| self.now.power == dbm),
            Err(NOT_ALLOWED) => Ok(false),
            Err(e) => Err(format!("the node refused {dbm} dBm (error {e})")),
        }
    }

    /// Set it to the lowest power that it can have, and tell which one that is.
    pub fn lowest(&mut self) -> Res<i8> {
        for dbm in self.powers() {
            if self.power(dbm)? {
                return Ok(dbm);
            }
        }
        Err("the node doesn't take any power setting".into())
    }

    /// All the powers that it can have here.
    pub fn powers(&self) -> Vec<i8> {
        (LEAST..=self.limit).collect()
    }

    /// Go to another frequency in the same band, in Hz.
    pub fn tune(&mut self, f: f64) -> Res<()> {
        let mhz = |khz: u32| f64::from(khz) / 1e3;
        let band = BANDS.iter().find(|(lo, hi)| (*lo..=*hi).contains(&mhz(self.own.khz)));
        let khz = (f / 1e3).round() as u32;
        if khz == self.now.khz {
            return Ok(());
        }
        if self.fixed {
            return Err("the node passes on what others send, and with another frequency, it would lose that setting".into());
        }
        if khz != self.own.khz && !band.is_some_and(|(lo, hi)| (*lo..=*hi).contains(&mhz(khz))) {
            return Err(format!("{} MHz isn't in the node's band", mhz(khz)));
        }
        self.radio(Settings { khz, ..self.now }, false)
    }

    fn radio(&mut self, s: Settings, repeats: bool) -> Res<()> {
        let mut data = [s.khz.to_le_bytes(), s.width.to_le_bytes()].concat();
        data.extend([s.sf, s.cr]);
        if repeats {
            data.push(1);
        }
        self.ask(RADIO, &data, OK)?;
        self.now.repeats = self.now.repeats.map(|_| repeats);
        self.look()?;
        if (self.now.khz, self.now.width, self.now.sf, self.now.cr) == (s.khz, s.width, s.sf, s.cr) { Ok(()) } else { Err("the node didn't take its new frequency".into()) }
    }

    /// Whether it may send one packet right after the other, or rests for as long as it has sent.
    pub fn without_rests(&mut self) -> Res<()> {
        let Some((wait, _)) = self.now.tuning else { return Ok(()) };
        self.tuning((wait, 0))
    }

    fn tuning(&mut self, t: (u32, u32)) -> Res<()> {
        self.ask(TUNING, &[t.0.to_le_bytes(), t.1.to_le_bytes()].concat(), OK)?;
        self.now.tuning = Some(t);
        Ok(())
    }

    /// Let it send a packet of about this length. Returns how long it will be on the air, in s.
    pub fn packet(&mut self, secs: f64) -> Res<f64> {
        if self.now.power > self.limit {
            return Err(self.too_much(self.now.power));
        }
        let n = self.now.bytes_for(secs);
        let mut data = vec![0];
        data.extend(b"TEST");
        while data.len() <= n {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            data.push((self.seed >> 24) as u8);
        }
        let end = Instant::now() + PATIENCE;
        loop {
            match self.command(SEND, &data, OK)? {
                Ok(_) => return Ok(self.now.airtime(n)),
                // too many of them are waiting. It gets rid of one after the other
                Err(FULL) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => return Err(format!("the node doesn't take any more packets (error {e})")),
            }
        }
    }

    /// How many packets wait for the one that's on the air. Older versions don't tell.
    pub fn waiting(&mut self) -> Option<u8> {
        self.ask(STATS, &[0], STATS_INFO).ok()?.get(10).copied()
    }

    /// Give it its own settings back.
    pub fn put_back(&mut self) -> Res<()> {
        let own = self.own;
        if self.now != own {
            // the power first: at another frequency, it may be too much
            if self.now.power != own.power {
                self.set_power(own.power)?;
            }
            if (own.khz, own.width, own.sf, own.cr, own.repeats) != (self.now.khz, self.now.width, self.now.sf, self.now.cr, self.now.repeats) {
                self.radio(own, own.repeats == Some(true))?;
            }
            if let Some(t) = own.tuning.filter(|t| self.now.tuning != Some(*t)) {
                self.tuning(t)?;
            }
            if self.now != own {
                return Err("the node didn't take all of its own settings back. Look at them in its app".into());
            }
        }
        let _ = std::fs::remove_file(&self.notes);
        Ok(())
    }

    /// For the result: what it is, and what it was set to. Nothing about whose it is.
    pub fn json(&self) -> Value {
        let mut own = self.own.json();
        own.as_object_mut().expect("it's an object").retain(|k, _| k != "tuning");
        json!({"maker": self.maker, "version": self.version, "most": self.most, "limit": self.limit, "own": own, "fixed": self.fixed})
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        // if that fails, the file with its settings stays for the next time
        let _ = self.put_back();
    }
}

fn number(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::store::tests::Folder;
    use std::sync::{Arc, Mutex};

    /// A node as far as the protocol goes, and what it has sent: when, for how long, with which settings.
    pub struct Fake {
        pub now: Settings,
        pub most: i8,
        pub least: i8,
        pub old: bool,
        pub gone: bool,
        /// How long it needs between two packets, in s.
        pub rest: f64,
        pub sent: Vec<(Instant, f64, Settings)>,
        pub commands: Vec<Vec<u8>>,
        out: Vec<u8>,
    }

    impl Fake {
        fn waiting(&self) -> usize {
            self.sent.iter().rev().take_while(|(at, ..)| *at > Instant::now()).count()
        }

        pub fn new() -> Arc<Mutex<Self>> {
            let now = Settings { power: 17, khz: 910_525, width: 62_500, sf: 7, cr: 5, repeats: Some(false), tuning: Some((0, 1000)) };
            Arc::new(Mutex::new(Self { now, most: 22, least: LEAST, old: false, gone: false, rest: 0.0, sent: vec![], commands: vec![], out: vec![] }))
        }

        fn answer(&mut self, c: &[u8]) -> Vec<u8> {
            let s = &mut self.now;
            match c[0] {
                QUERY => {
                    let mut r = vec![DEVICE_INFO; 1];
                    r.resize(20, 9);
                    r.extend(b"Test board"); r.resize(60, 0);
                    r.extend(b"v1.19.0"); r.resize(80, 0);
                    if !self.old { r.push(u8::from(s.repeats == Some(true))); }
                    r
                }
                START => {
                    let mut r = vec![SELF_INFO, 1, s.power as u8, self.most as u8];
                    r.resize(48, 7);
                    r.extend(s.khz.to_le_bytes()); r.extend(s.width.to_le_bytes()); r.extend([s.sf, s.cr]);
                    r.extend(b"somebody's private name");
                    r
                }
                POWER if (self.least..=self.most).contains(&(c[1] as i8)) => { s.power = c[1] as i8; vec![OK] }
                POWER => vec![ERROR, NOT_ALLOWED],
                RADIO if c.get(11) == Some(&1) && !MAY.contains(&number(c, 1).unwrap()) => vec![ERROR, NOT_ALLOWED],
                MAY_REPEAT => [vec![REPEAT_INFO], MAY.iter().flat_map(|f| [f.to_le_bytes(), f.to_le_bytes()].concat()).collect()].concat(),
                RADIO => {
                    (s.khz, s.width, s.sf, s.cr) = (number(c, 1).unwrap(), number(c, 5).unwrap(), c[9], c[10]);
                    s.repeats = s.repeats.map(|_| c.get(11) == Some(&1));
                    vec![OK]
                }
                GET_TUNING if self.old => vec![ERROR, 1],
                GET_TUNING => { let (a, b) = s.tuning.unwrap(); [&[TUNING_INFO][..], &a.to_le_bytes(), &b.to_le_bytes()].concat() }
                TUNING => { s.tuning = Some((number(c, 1).unwrap(), number(c, 5).unwrap())); vec![OK] }
                SEND => {
                    assert!(c[1] == 0 && c.len() >= 10);
                    // it waits for the one before
                    let (now, t, s) = (Instant::now(), s.airtime(c.len() - 2), *s);
                    if self.waiting() > 14 { return vec![ERROR, FULL]; }
                    let from = self.sent.last().map_or(now, |(at, t, _)| (*at + Duration::from_secs_f64(*t + self.rest)).max(now));
                    self.sent.push((from, t, s));
                    vec![OK]
                }
                STATS if self.old => vec![ERROR, 1],
                STATS => { let mut r = vec![STATS_INFO, c[1]]; r.resize(10, 9); r.push(self.waiting() as u8); r }
                other => panic!("command {other}"),
            }
        }
    }

    /// Where it may repeat what others send, in kHz.
    const MAY: [u32; 3] = [433_000, 869_495, 918_000];

    /// The other end of its wire.
    pub struct End(pub Arc<Mutex<Fake>>);

    impl Read for End {
        fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
            let mut f = lock(&self.0);
            if f.gone { return Err(ErrorKind::BrokenPipe.into()); }
            if f.out.is_empty() { drop(f); std::thread::sleep(Duration::from_millis(1)); return Err(ErrorKind::TimedOut.into()); }
            // in pieces, as a serial port does it
            let n = f.out.len().min(to.len()).min(5);
            to[..n].copy_from_slice(&f.out[..n]);
            f.out.drain(..n);
            Ok(n)
        }
    }

    impl Write for End {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            let mut f = lock(&self.0);
            if f.gone { return Err(ErrorKind::BrokenPipe.into()); }
            assert!(b[0] == b'<' && usize::from(u16::from_le_bytes([b[1], b[2]])) == b.len() - 3);
            f.commands.push(b[3..].to_vec());
            let r = f.answer(&b[3..]);
            // first noise from its log, and something that it reports by itself
            f.out.extend(b"log\n>\x02\x00\x83\x00");
            f.out.push(b'>');
            f.out.extend((r.len() as u16).to_le_bytes());
            f.out.extend(r);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    pub fn open(f: &Arc<Mutex<Fake>>, folder: &Folder) -> Res<Node> {
        Node::with(Box::new(End(f.clone())), folder.0.join("node.before"))
    }

    #[test]
    fn everything_is_put_back() {
        let (folder, f) = (Folder::new("node"), Fake::new());
        { let n = &mut lock(&f).now; (n.repeats, n.khz) = (Some(true), 918_000); }
        let own = lock(&f).now;
        let mut n = open(&f, &folder).unwrap();
        assert_eq!((n.maker.as_str(), n.version.as_str(), n.most, n.now), ("Test board", "v1.19.0", 22, own));
        assert_eq!(n.powers().len(), 32);
        assert!(n.power(-9).unwrap() && n.power(23).is_err());
        n.without_rests().unwrap();
        n.tune(927.5e6).unwrap();
        let t = n.packet(0.4).unwrap();
        assert!((t - 0.4).abs() < 0.02, "{t}");
        // one is on the air, and the others wait for it. When there are too many, so does EasyATE
        assert_eq!(n.waiting(), Some(0));
        let since = Instant::now();
        for k in 1..=16 {
            n.packet(0.02).unwrap();
            assert_eq!(n.waiting(), Some(k.min(15)), "after {:?}", since.elapsed());
        }
        let (at, now) = { let f = lock(&f); (f.sent[0].2, f.now) };
        assert_eq!((at.power, at.khz, at.repeats, now.tuning), (-9, 927_500, Some(false), Some((0, 0))));
        // only in its own band
        assert!(n.tune(869.5e6).unwrap_err().contains("isn't in the node's band") && n.tune(928.2e6).is_err());
        assert!(folder.0.join("node.before").exists());
        drop(n);
        assert_eq!(lock(&f).now, own);
        assert!(!folder.0.join("node.before").exists());
        // nothing but what's meant to go out, and nothing private stays
        let all: Vec<u8> = lock(&f).commands.iter().map(|c| c[0]).collect();
        assert!(all.iter().all(|c| [START, RADIO, POWER, TUNING, QUERY, SEND, GET_TUNING, STATS, MAY_REPEAT].contains(c)));
        let mut n = open(&f, &folder).unwrap();
        assert!(!n.json().to_string().contains("private") && n.json()["own"]["power"] == 17);
        n.put_back().unwrap();
    }

    #[test]
    fn one_that_must_keep_its_frequency() {
        // it repeats at a frequency where that can't be switched on. A real one was like that
        let (folder, f) = (Folder::new("node4"), Fake::new());
        lock(&f).now.repeats = Some(true);
        let own = lock(&f).now;
        let mut n = open(&f, &folder).unwrap();
        assert!(n.fixed && n.tune(915e6).unwrap_err().contains("lose that setting") && n.tune(910.525e6).is_ok());
        n.power(3).unwrap();
        n.without_rests().unwrap();
        n.packet(0.3).unwrap();
        n.put_back().unwrap();
        assert!(lock(&f).now == own && !lock(&f).commands.iter().any(|c| c[0] == RADIO), "it never got that command");
    }

    #[test]
    fn never_more_than_its_amplifier_takes() {
        // the firmware would allow 22, and that's what it's set to. But the module behind the chip breaks with more than 9
        let (folder, f) = (Folder::new("node5"), Fake::new());
        lock(&f).now.power = 22;
        let mut n = open(&f, &folder).unwrap();
        n.up_to(8);
        assert!(n.packet(0.1).unwrap_err().contains("more than the 8") && lock(&f).sent.is_empty(), "it has to be turned down first");
        assert_eq!(n.powers(), (-9..=8).collect::<Vec<i8>>());
        assert!(n.power(9).unwrap_err().contains("more than the 8") && n.power(8).unwrap());
        n.packet(0.1).unwrap();
        assert_eq!((lock(&f).sent[0].2.power, n.json()["limit"].as_i64(), n.json()["most"].as_i64()), (8, Some(8), Some(22)));
        // what it had before is up to its owner
        drop(n);
        assert_eq!(lock(&f).now.power, 22);
        let mut n = open(&f, &folder).unwrap();
        n.up_to(99);
        assert_eq!(n.limit, 22);
        n.up_to(-99);
        assert_eq!(n.powers(), [-9]);
    }

    #[test]
    fn after_a_sudden_end() {
        // the program is ended while the node has other settings. The next time, it gets its own ones back
        let (folder, f) = (Folder::new("node2"), Fake::new());
        let own = lock(&f).now;
        let mut n = open(&f, &folder).unwrap();
        n.power(3).unwrap();
        n.tune(903e6).unwrap();
        lock(&f).gone = true;
        drop(n);
        lock(&f).gone = false;
        assert_ne!(lock(&f).now, own);
        let n = open(&f, &folder).unwrap();
        assert_eq!((n.own, n.now.power), (own, 3));
        drop(n);
        assert_eq!(lock(&f).now, own);
        // those of another one aren't for this
        std::fs::write(folder.0.join("node.before"), r#"{"id": "another", "own": {"power": 1, "khz": 1, "width": 1, "sf": 7, "cr": 5}}"#).unwrap();
        assert_eq!(open(&f, &folder).unwrap().own, own);
    }

    #[test]
    fn an_older_firmware() {
        let (folder, f) = (Folder::new("node3"), Fake::new());
        { let mut f = lock(&f); (f.old, f.least, f.now.repeats) = (true, 1, None); }
        let mut n = open(&f, &folder).unwrap();
        assert_eq!((n.now.repeats, n.now.tuning), (None, None));
        assert_eq!(n.powers().into_iter().find(|&p| n.power(p).unwrap()), Some(1), "the least that it takes");
        n.without_rests().unwrap();
        assert_eq!(lock(&f).now.power, 1);
        drop(n);
        let now = lock(&f).now;
        assert_eq!((now.power, now.tuning), (17, Some((0, 1000))));
        // something else answers nothing
        lock(&f).gone = true;
        assert!(open(&f, &folder).err().unwrap().contains("Only nodes with MeshCore"));
    }

    #[test]
    fn times_and_frequencies() {
        let of = |width: u32, sf: u8| Settings { power: 0, khz: 910_525, width, sf, cr: 5, repeats: None, tuning: None };
        // from the data sheet's formula, and checked with a real node
        for (width, sf, bytes, ms) in [(62_500, 7, 60, 285.0), (250_000, 11, 60, 723.0), (125_000, 7, 155, 281.0), (500_000, 11, 39, 280.0), (62_500, 10, 30, 1200.0)] {
            let t = of(width, sf).airtime(bytes) * 1e3;
            assert!((t / ms - 1.0).abs() < 0.01, "{width} {sf} {bytes}: {t}");
        }
        let band = of(62_500, 7).band();
        assert!(band.len() == 11 && band[0] > 902.1e6 && *band.last().unwrap() < 927.9e6 && band.windows(2).all(|w| w[1] > w[0] + 2e6), "{band:?}");
        assert!(Settings { khz: 869_618, ..of(62_500, 8) }.band().iter().all(|f| (863.1e6..=869.9e6).contains(f)));
        assert!(Settings { khz: 446_000, ..of(62_500, 8) }.band().is_empty());
    }
}
