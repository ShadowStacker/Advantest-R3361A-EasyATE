//! The analyzer's own memory for settings: the ten channels of its RECALL and SAVE keys. What's saved there works without a
//! computer, too.
//!
//! Both keys open a list on the analyzer's screen. If that memory was never set up after its battery had run empty, the names in
//! the list have no end, and the firmware crashes while it draws them, see `check_no_list`. So nothing is sent before
//! `Memory::read` has seen that all ten are in order, and every line that opens the list closes it again.
//!
//! The addresses are those of firmware F00, from 1994. If another version keeps its settings in other places, that shows in the
//! analyzer's own table of them, and nothing is sent either.
use crate::console::Source;
use crate::prologix::Res;
use crate::r3361::{above_dbm, label_code, lookup, sendable, span_mode, R3361, UNITS};
use serde_json::{json, Value};

pub const CHANNELS: usize = 10;
/// The settings in use. A channel has a copy of this block, and two more bytes.
const PRESENT: u32 = 0x18_0042;
const BLOCK: usize = 458;
const COPIES: u32 = 0x18_020E;
/// A name has 30 letters and a zero. After one more byte come the sum of the copy, or 0 if there's none, and whether it's protected.
const NAMES: u32 = 0x18_1EFE;
const NAME: usize = 36;
/// Channels 1 and 2 have a trace besides the settings.
const TRACES: [u32; 3] = [0, 0x18_1406, 0x18_1982];
/// The analyzer's own table: for every channel, where its copy, its trace and its name are.
const TABLE: u32 = 0x18_20A4;
/// The text in the top line of the screen, 49 letters and a zero. It's part of the settings.
const LABEL: u32 = PRESENT + 2;
/// 7777 at this place of the EEPROM makes RECALL work without EXECUTE.
const MODE: u32 = 0x1A_3FF0;
/// The last bit of these four bytes tells whether SHIFT is on.
const KEYS: u32 = 0x10_00C4;
/// The first two bytes are 0 unless the list is on the analyzer's screen.
const LIST: u32 = 0x10_010E;

const ELSEWHERE: &str = "this analyzer's firmware keeps its channels in other places than the one that EasyATE knows, so there's no telling whether RECALL and SAVE would crash it. They work with its own keys only";
const NO_NAMES: &str = "the analyzer's memory for its channels isn't set up: their names are garbage. RECALL and SAVE would crash the analyzer now, with its own keys, too. That happens when its backup battery has run empty. The guide tells how to set the memory up again: GPIB notes, “When RECALL or SAVE crashes the analyzer”";

/// For many short questions, which nobody wants to see in the terminal.
pub fn quietly<T>(sa: &mut R3361, f: impl FnOnce(&mut R3361) -> Res<T>) -> Res<T> {
    let source = std::mem::replace(&mut sa.source, Source::Poll);
    let res = f(sa);
    sa.source = source;
    res
}

pub fn bytes(sa: &mut R3361, at: u32, n: usize) -> Res<Vec<u8>> {
    let longs: Res<Vec<_>> = (at..at + n as u32).step_by(4).map(|a| Ok(sa.read_long(a)?.to_be_bytes())).collect();
    let mut all = longs?.concat();
    all.truncate(n);
    Ok(all)
}

/// The text before the zero. None if there's no zero, or something that's no letter.
fn text(b: &[u8]) -> Option<String> {
    let b = &b[..b.iter().position(|c| *c == 0)?];
    let letters = b.iter().map(|c| if c.is_ascii() { *c as char } else { '?' }).collect::<String>();
    b.iter().all(|c| *c >= b' ').then(|| letters.trim_end().into())
}

pub fn sum(block: &[u8]) -> u16 {
    block.as_chunks::<2>().0.iter().fold(0, |sum, w| sum.wrapping_add(u16::from_be_bytes(*w)))
}

fn number(block: &[u8], at: usize) -> f64 {
    i32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]]).into()
}

/// Frequencies are two numbers: MHz, and tenths of a Hz.
fn hertz(block: &[u8], at: usize) -> f64 {
    number(block, at) * 1e6 + number(block, at + 4) / 10.0
}

/// The main settings of a block: for the list, and to see whether the analyzer did what it was told.
#[derive(Clone, Debug, PartialEq)]
struct Brief {
    center: f64,
    span: f64,
    span_mode: &'static str,
    /// In dBm, with the offset that's added on the screen.
    reference: f64,
    unit: &'static str,
    rbw: f64,
    vbw: f64,
    sweep: f64,
    att: f64,
}

impl Brief {
    /// Where they are in the block, and how many bytes.
    const PARTS: [(usize, usize); 5] = [(0x34, 8), (0x70, 12), (0xAC, 16), (0xC2, 4), (0xCE, 12)];

    fn new(block: &[u8]) -> Self {
        let mode = span_mode(block[0x78].into());
        Self {
            center: hertz(block, 0x34),
            span: if mode == "zero" { 0.0 } else { hertz(block, 0x70) },
            span_mode: mode,
            reference: (number(block, 0xC2) + if block[0xD7] == 0 { 0.0 } else { number(block, 0xCE) }) / 10.0,
            unit: lookup(&UNITS, block[0xD2].into()),
            rbw: number(block, 0xAC),
            vbw: number(block, 0xB0),
            sweep: number(block, 0xB4) / 1e6,
            att: number(block, 0xB8) / 10.0,
        }
    }

    fn read(sa: &mut R3361, at: u32) -> Res<Self> {
        let mut block = vec![0; BLOCK];
        for (from, n) in Self::PARTS {
            block[from..from + n].copy_from_slice(&bytes(sa, at + from as u32, n)?);
        }
        Ok(Self::new(&block))
    }

    /// What's different now, by the names in `Settings`.
    fn missed(&self, now: &Self) -> Vec<&'static str> {
        [
            ("center", self.center == now.center),
            ("span", (self.span, self.span_mode) == (now.span, now.span_mode)),
            ("ref", (self.reference, self.unit) == (now.reference, now.unit)),
            ("rbw", self.rbw == now.rbw),
            ("vbw", self.vbw == now.vbw),
            ("sweep", self.sweep == now.sweep),
            ("att", self.att == now.att),
        ]
        .into_iter().filter(|x| !x.1).map(|x| x.0).collect()
    }
}

struct Channel {
    title: String,
    /// The sum of its settings. 0: nothing is saved.
    sum: u16,
    protected: bool,
}

impl Channel {
    fn new(name: &[u8]) -> Option<Self> {
        Some(Self { title: text(&name[..31])?, sum: sum(&name[32..34]), protected: sum(&name[34..36]) != 0 })
    }

    fn json(&self, sa: &mut R3361, n: usize) -> Res<Value> {
        let mut c = json!({"channel": n, "title": self.title, "saved": self.sum != 0, "protected": self.protected, "trace": n == 1 || n == 2});
        if self.sum != 0 {
            let s = Brief::read(sa, copy(n))?;
            let (level, unit) = above_dbm(s.unit).map_or((s.reference, "dBm"), |above| (s.reference + above, s.unit));
            for (k, v) in [("center", json!(s.center)), ("span", json!(s.span)), ("span_mode", json!(s.span_mode)), ("ref", json!(level)), ("unit", json!(unit)), ("rbw", json!(s.rbw))] {
                c[k] = v;
            }
            if s.span_mode == "log" {
                let ends = bytes(sa, copy(n) + 0x4C, 16)?;
                (c["start"], c["stop"]) = (json!(hertz(&ends, 0)), json!(hertz(&ends, 8)));
            }
        }
        Ok(c)
    }

    /// One of them, after something was done to it.
    fn read(sa: &mut R3361, n: usize) -> Res<Self> {
        Self::new(&bytes(sa, NAMES + (NAME * n) as u32, NAME)?).ok_or(NO_NAMES.into())
    }
}

fn copy(n: usize) -> u32 {
    COPIES + ((BLOCK + 2) * n) as u32
}

/// The channels, as long as nothing's wrong with them. Only this can send lines that open the analyzer's list.
pub struct Memory {
    channels: Vec<Channel>,
    pub label: String,
    /// RECALL works without EXECUTE.
    fast: bool,
}

impl Memory {
    /// Read the names and check them. That takes half a second.
    pub fn read(sa: &mut R3361) -> Res<Self> {
        quietly(sa, |sa| {
            sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
            let places = (0..CHANNELS).flat_map(|n| [copy(n), TRACES.get(n).copied().unwrap_or(0), NAMES + (NAME * n) as u32]).flat_map(u32::to_be_bytes);
            if !bytes(sa, TABLE, 12 * CHANNELS)?.into_iter().eq(places) {
                return Err(ELSEWHERE.into());
            }
            let channels = bytes(sa, NAMES, NAME * CHANNELS)?.chunks(NAME).map(Channel::new).collect::<Option<_>>().ok_or(NO_NAMES)?;
            Ok(Self { channels, label: text(&bytes(sa, LABEL, 50)?).unwrap_or_default(), fast: sa.read_long(MODE)? >> 16 == 0x7777 })
        })
    }

    /// For the page.
    pub fn list(&self, sa: &mut R3361) -> Res<Value> {
        let channels = quietly(sa, |sa| self.channels.iter().enumerate().map(|(n, c)| c.json(sa, n)).collect::<Res<Vec<_>>>())?;
        Ok(json!({"channels": channels, "label": self.label, "fast": self.fast}))
    }

    /// The analyzer's own keys work, too, so someone can have opened the list already, or pressed SHIFT.
    fn send(&self, sa: &mut R3361, line: &str) -> Res<()> {
        let close = |sa: &mut R3361| if quietly(sa, |sa| sa.read_long(LIST))? >> 16 == 0 { Ok(()) } else { sa.cmd("CF") };
        close(sa)?;
        // SH does what the key does: it switches SHIFT on, or off again. SAVE and RECALL would change places then
        if quietly(sa, |sa| sa.read_long(KEYS))? & 1 == 1 {
            sa.cmd("SH")?;
        }
        sa.cmd_with_list(line)?;
        close(sa)
    }

    /// Set what's in a channel, and return what the analyzer did otherwise. `ready` gets the attenuation that comes with it.
    /// It's called when nothing speaks against it, but before anything has changed.
    pub fn recall(&self, sa: &mut R3361, n: usize, ready: impl FnOnce(&mut R3361, f64) -> Res<()>) -> Res<Vec<&'static str>> {
        let c = &self.channels[n];
        if c.sum == 0 {
            return Err(format!("nothing is saved in channel {n}"));
        }
        let (saved, before) = quietly(sa, |sa| Ok((bytes(sa, copy(n), BLOCK)?, Brief::read(sa, PRESENT)?)))?;
        if sum(&saved) != c.sum {
            return Err(format!("what's in channel {n} is damaged: its checksum is wrong, so the analyzer wouldn't set it"));
        }
        let saved = Brief::new(&saved);
        ready(sa, saved.att)?;
        self.send(sa, &if self.fast { format!("RC {n} CF") } else { format!("RC {n} SF1") })?;
        let now = quietly(sa, |sa| Brief::read(sa, PRESENT))?;
        if now == before && now != saved {
            return Err(format!("the analyzer didn't set channel {n}"));
        }
        Ok(saved.missed(&now))
    }

    /// Save the present settings in a channel. If it has no title yet, the analyzer takes the text in the top line of its
    /// screen. So that's where `title` goes in the meantime.
    pub fn save(&self, sa: &mut R3361, n: usize, title: Option<&str>) -> Res<Value> {
        let c = &self.channels[n];
        let title = title.map(|t| sendable(t.trim(), 30)).filter(|t| c.title.is_empty() && *t != sendable(&self.label, 30));
        if n == 0 {
            return Err("channel 0 has the settings that the analyzer started with. Nothing else can be saved there".into());
        }
        if c.protected {
            return Err(format!("channel {n} is protected"));
        }
        let before = quietly(sa, |sa| Brief::read(sa, PRESENT))?;
        if let Some(title) = &title {
            sa.cmd(&label_code(title))?;
        }
        let sent = self.send(sa, &format!("SH RC {n} SF1 CF"));
        if title.is_some() {
            sa.cmd(&label_code(&self.label))?;
        }
        sent?;
        quietly(sa, |sa| {
            let c = Channel::read(sa, n)?;
            if c.sum == 0 || Brief::read(sa, copy(n))? != before {
                return Err(format!("the analyzer didn't save it in channel {n}"));
            }
            c.json(sa, n)
        })
    }

    /// Protect a channel, so that nothing else can be saved in it, or end that.
    pub fn protect(&self, sa: &mut R3361, n: usize, on: bool) -> Res<Value> {
        let c = &self.channels[n];
        if n == 0 || c.sum == 0 {
            return Err(if n == 0 { "channel 0 is always protected".into() } else { format!("nothing is saved in channel {n}") });
        }
        if c.protected != on {
            self.send(sa, &format!("SH RC {n} GZ SF4 CF"))?; // unlike EXECUTE, this softkey needs a unit key after the number
        }
        quietly(sa, |sa| {
            let c = Channel::read(sa, n)?;
            if c.protected != on {
                return Err(format!("the analyzer didn't change the protection of channel {n}"));
            }
            c.json(sa, n)
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::prologix::Bus;
    use std::sync::{Arc, Mutex};

    /// The analyzer's memory from 180000 on, and what its keys do to it.
    pub struct Analyzer {
        mem: Vec<u8>,
        fast: bool,
        shift: bool,
        /// Which list is open: the one of SAVE, or of RECALL.
        list: Option<bool>,
        typed: usize,
        channel: usize,
        pub sent: Vec<String>,
    }

    impl Analyzer {
        fn at(&mut self, at: u32, n: usize) -> &mut [u8] {
            &mut self.mem[at as usize - 0x18_0000..][..n]
        }

        fn put(&mut self, at: u32, b: &[u8]) {
            self.at(at, b.len()).copy_from_slice(b);
        }

        /// What a block says about 98.1 MHz, a span of 20 MHz, -12.3 dBm, 100 and 300 kHz, 50 ms and 10 dB.
        pub fn set(&mut self, center: i32, att: i32) {
            for (at, x) in [(0x34, center), (0x38, 1_000_000), (0x70, 20), (0xAC, 100_000), (0xB0, 300_000), (0xB4, 50_000), (0xB8, att), (0xC2, -123)] {
                self.put(PRESENT + at, &x.to_be_bytes());
            }
        }

        fn press(&mut self, key: &str) {
            let n = self.channel;
            let name = NAMES + (NAME * n) as u32;
            match key {
                "SH" => self.shift = !self.shift,
                "RC" => (self.list, self.shift, self.channel) = (Some(self.shift), false, 0),
                "GZ" => self.channel = self.typed,
                "SF1" => {
                    self.channel = self.typed;
                    if self.list == Some(true) { self.save() } else if self.list == Some(false) && !self.fast { self.recall() }
                }
                "SF4" if self.list == Some(true) && self.at(name, NAME)[32..34] != [0, 0] => self.at(name, NAME)[35] ^= 1,
                "CF" => self.list = None,
                "LOF" => self.put(LABEL, &[b' '; 49]),
                _ => {
                    let Ok(digit) = key.parse() else { return }; // other settings
                    self.typed = digit;
                    if self.fast && self.list == Some(false) {
                        self.channel = self.typed;
                        self.recall();
                    }
                }
            }
        }

        fn save(&mut self) {
            let name = NAMES + (NAME * self.channel) as u32;
            if self.channel == 0 || self.at(name, NAME)[35] != 0 {
                return;
            }
            if self.at(name, 30) == [b' '; 30] {
                let label = self.at(LABEL, 30).to_vec();
                self.put(name, &label);
            }
            let now = self.at(PRESENT, BLOCK).to_vec();
            self.put(copy(self.channel), &now);
            self.put(name + 32, &sum(&now).to_be_bytes());
        }

        fn recall(&mut self) {
            let saved = self.at(copy(self.channel), BLOCK).to_vec();
            if sum(&saved) != 0 {
                self.put(PRESENT, &saved);
                if self.at(LABEL, 49) == [b' '; 49] {
                    let title = self.at(NAMES + (NAME * self.channel) as u32, 30).to_vec();
                    self.put(LABEL, &title);
                }
            }
            if !self.fast {
                self.list = None;
            }
        }
    }

    struct Sim(Arc<Mutex<Analyzer>>);

    impl Bus for Sim {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> { Ok(vec![]) }
        fn write(&mut self, line: &str) -> Res<()> {
            let mut a = lock(&self.0);
            if matches!(line, "DL4" | "HD0") {
                return Ok(()); // sent at the start
            }
            a.sent.push(line.into());
            match line.strip_prefix("LON/").and_then(|l| l.strip_suffix('/')) {
                Some(label) => a.put(LABEL, format!("{label:49}").as_bytes()),
                None => line.split(' ').for_each(|key| a.press(key)),
            }
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            let mut a = lock(&self.0);
            let Some(at) = q.strip_prefix("$RMLH") else { return Ok(if q == "AT?" { "10" } else { "0" }.into()) };
            Ok(match u32::from_str_radix(at, 16).unwrap() {
                KEYS => format!("{:08X}\r", 0x2400 | u32::from(a.shift)),
                LIST => if a.list.is_some() { "0001BEEF\r" } else { "0000BEEF\r" }.into(),
                MODE => if a.fast { "77771234\r" } else { "00001234\r" }.into(),
                at => a.at(at, 4).iter().map(|b| format!("{b:02X}")).collect::<String>() + "\r",
            })
        }
    }

    /// Right after its memory was set up: only channel 0 is in use.
    pub fn analyzer() -> (R3361, Arc<Mutex<Analyzer>>) {
        let mut a = Analyzer { mem: vec![0; 0x4000], fast: false, shift: false, list: None, typed: 0, channel: 0, sent: vec![] };
        a.set(98, 100);
        a.press("LOF");
        for n in 0..CHANNELS {
            let name = NAMES + (NAME * n) as u32;
            a.put(name, &[b' '; 30]);
            for (i, x) in [copy(n), TRACES.get(n).copied().unwrap_or(0), name].into_iter().enumerate() {
                a.put(TABLE + (12 * n + 4 * i) as u32, &x.to_be_bytes());
            }
        }
        a.put(NAMES, b"RECALL ON POWER !!");
        a.save(); // does nothing in channel 0
        let now = a.at(PRESENT, BLOCK).to_vec();
        a.put(COPIES, &now);
        let s = sum(&now).to_be_bytes();
        a.put(NAMES + 32, &[s[0], s[1], 0, 1]);
        let a = Arc::new(Mutex::new(a));
        (R3361::new(Box::new(Sim(a.clone())), 8).unwrap(), a)
    }

    fn sent(a: &Mutex<Analyzer>) -> Vec<String> {
        assert_eq!(lock(a).list, None, "the list is still open");
        std::mem::take(&mut lock(a).sent)
    }

    #[test]
    fn without_proper_names_nothing_is_sent() {
        let (mut sa, a) = analyzer();
        assert!(Memory::read(&mut sa).is_ok());
        // what an empty battery left behind
        lock(&a).put(NAMES + 36 * 7, &[0x0F, 0x0F, 0xF0, 0xF0].repeat(9));
        assert_eq!(Memory::read(&mut sa).err().unwrap(), NO_NAMES);
        // with an end, but what's before it is no text
        lock(&a).put(NAMES + 36 * 7, b"\x07\x00");
        assert_eq!(Memory::read(&mut sa).err().unwrap(), NO_NAMES);
        lock(&a).put(NAMES + 36 * 7, b"A\x00");
        assert_eq!(Memory::read(&mut sa).unwrap().channels[7].title, "A");
        // another firmware, with everything 16 bytes further on
        lock(&a).put(TABLE + 8, &(NAMES + 16).to_be_bytes());
        assert_eq!(Memory::read(&mut sa).err().unwrap(), ELSEWHERE);
        assert!(sent(&a).is_empty());
    }

    #[test]
    fn save_and_recall() {
        let (mut sa, a) = analyzer();
        let save = |sa: &mut R3361, n, title| Memory::read(sa).unwrap().save(sa, n, title).unwrap();
        let c = save(&mut sa, 5, Some("  my stations: 98/99 MHz?"));
        assert_eq!(c, json!({"channel": 5, "title": "MY STATIONS: 98 99 MHZ", "saved": true, "protected": false, "trace": false,
                             "center": 98.1e6, "span": 20e6, "span_mode": "linear", "ref": -12.3, "unit": "dBm", "rbw": 1e5}));
        assert_eq!(sent(&a), ["LON/MY STATIONS: 98 99 MHZ/", "SH RC 5 SF1 CF", "LOF"]);
        // a title stays
        lock(&a).set(433, 100);
        let c = save(&mut sa, 5, Some("new"));
        assert_eq!((&c["title"], &c["center"], sent(&a)), (&json!("MY STATIONS: 98 99 MHZ"), &json!(433.1e6), vec!["SH RC 5 SF1 CF".to_string()]));
        // without one, the analyzer takes what's on the screen, and that stays there
        lock(&a).put(LABEL, b"LABEL");
        assert_eq!(save(&mut sa, 1, None)["title"], "LABEL");
        assert_eq!(save(&mut sa, 2, Some("label "))["title"], "LABEL");
        assert_eq!(sent(&a), ["SH RC 1 SF1 CF", "SH RC 2 SF1 CF"]);
        assert_eq!((&save(&mut sa, 3, Some("Two"))["title"], &save(&mut sa, 4, Some(""))["title"]), (&json!("TWO"), &json!("")));
        assert_eq!(sent(&a), ["LON/TWO/", "SH RC 3 SF1 CF", "LON/LABEL/", "LOF", "SH RC 4 SF1 CF", "LON/LABEL/"]);
        let list = Memory::read(&mut sa).unwrap().list(&mut sa).unwrap();
        assert_eq!((&list["label"], &list["fast"], &list["channels"][0]["protected"], &list["channels"][1]["trace"]), (&json!("LABEL"), &json!(false), &json!(true), &json!(true)));
        assert_eq!(list["channels"].as_array().unwrap().iter().filter(|c| c["saved"] == true).map(|c| c["channel"].as_u64().unwrap()).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        // back again, and what the attenuator was saved with
        lock(&a).set(900, 0);
        let m = Memory::read(&mut sa).unwrap();
        assert_eq!(m.recall(&mut sa, 5, |_, att| if att == 10.0 { Err("stop".into()) } else { Ok(()) }).unwrap_err(), "stop");
        assert!(sent(&a).is_empty());
        assert_eq!(m.recall(&mut sa, 5, |_, _| Ok(())).unwrap(), [""; 0]);
        assert_eq!(Brief::read(&mut sa, PRESENT).unwrap().center, 433.1e6);
        assert_eq!(sent(&a), ["RC 5 SF1"]);
        // in FAST mode, the digit does it, and another key ends it
        lock(&a).fast = true;
        lock(&a).set(900, 0);
        assert_eq!(Memory::read(&mut sa).unwrap().recall(&mut sa, 5, |_, _| Ok(())).unwrap(), [""; 0]);
        assert_eq!(sent(&a), ["RC 5 CF"]);
    }

    #[test]
    fn whatever_was_pressed_on_the_analyzer_before() {
        let (mut sa, a) = analyzer();
        let m = Memory::read(&mut sa).unwrap();
        m.save(&mut sa, 5, None).unwrap();
        lock(&a).set(433, 100);
        lock(&a).shift = true;
        sent(&a);
        Memory::read(&mut sa).unwrap().recall(&mut sa, 5, |_, _| Ok(())).unwrap();
        assert_eq!((sent(&a), Brief::read(&mut sa, copy(5)).unwrap().center), (vec!["SH".into(), "RC 5 SF1".into()], 98.1e6));
        lock(&a).shift = true;
        m.save(&mut sa, 6, None).unwrap();
        assert_eq!(sent(&a), ["SH", "SH RC 6 SF1 CF"]);
        lock(&a).list = Some(true);
        m.save(&mut sa, 6, None).unwrap();
        assert_eq!(sent(&a), ["CF", "SH RC 6 SF1 CF"]);
    }

    #[test]
    fn what_a_channel_does_not_do() {
        let (mut sa, a) = analyzer();
        let m = Memory::read(&mut sa).unwrap();
        assert!(m.recall(&mut sa, 5, |_, _| Ok(())).unwrap_err().contains("nothing is saved"));
        assert!(m.protect(&mut sa, 5, true).unwrap_err().contains("nothing is saved"));
        assert!(m.save(&mut sa, 0, None).unwrap_err().contains("channel 0"));
        assert!(sent(&a).is_empty());
        // protected, and free again
        m.save(&mut sa, 5, None).unwrap();
        let m = Memory::read(&mut sa).unwrap();
        assert_eq!(m.protect(&mut sa, 5, true).unwrap()["protected"], true);
        assert_eq!(sent(&a), ["SH RC 5 SF1 CF", "SH RC 5 GZ SF4 CF"]);
        let m = Memory::read(&mut sa).unwrap();
        assert!(m.save(&mut sa, 5, Some("new")).unwrap_err().contains("protected"));
        assert_eq!(m.protect(&mut sa, 5, true).unwrap()["protected"], true);
        assert!(sent(&a).is_empty()); // it was already
        assert_eq!(m.protect(&mut sa, 5, false).unwrap()["protected"], false);
        // a battery that's getting weak
        lock(&a).at(copy(5), BLOCK)[0x35] ^= 0x10;
        sent(&a);
        assert!(Memory::read(&mut sa).unwrap().recall(&mut sa, 5, |_, _| unreachable!()).unwrap_err().contains("damaged"));
        assert!(sent(&a).is_empty());
    }

    #[test]
    fn settings_as_the_analyzer_keeps_them() {
        let mut block = vec![0; BLOCK];
        let mut put = |at: usize, x: i32| block[at..at + 4].copy_from_slice(&x.to_be_bytes());
        // read out of an R3361A: 98.1234567 MHz in a zero span, with 5.5 dB added to levels, in dBuV
        for (at, x) in [(0x34, 98), (0x38, 1_234_567), (0x70, 2), (0x74, 5_000_000), (0xAC, 30_000), (0xB4, 18_000_000), (0xB8, 300), (0xC2, -123), (0xCE, 55)] {
            put(at, x);
        }
        (block[0x78], block[0xD2], block[0xD7]) = (3, 2, 1);
        let s = Brief::new(&block);
        assert_eq!((s.center, s.span, s.span_mode, s.reference, s.unit, s.rbw, s.sweep, s.att), (98_123_456.7, 0.0, "zero", -6.8, "dBuV", 3e4, 18.0, 30.0));
        assert_eq!(s.missed(&Brief { rbw: 1e4, reference: 0.0, ..s.clone() }), ["ref", "rbw"]);
        // a logarithmic span has ends of its own
        let (mut sa, a) = analyzer();
        for (at, x) in [(0x4C, 100), (0x54, 1000), (0x78, 0x0200_0000)] {
            lock(&a).put(PRESENT + at, &i32::to_be_bytes(x));
        }
        let c = Memory::read(&mut sa).unwrap().save(&mut sa, 5, None).unwrap();
        assert_eq!((&c["span_mode"], &c["start"], &c["stop"]), (&json!("log"), &json!(100e6), &json!(1e9)));
    }

    #[test]
    fn texts_that_the_analyzer_takes() {
        assert_eq!(sendable("98 MHz, span 20 MHz", 30), "98 MHZ, SPAN 20 MHZ");
        assert_eq!(sendable("a/b?c$d\n é ", 30), "A B C D");
        assert_eq!(sendable("12345678901234567890123456789 123", 30), "12345678901234567890123456789");
        assert_eq!((label_code("RC?").as_str(), label_code(" é ").as_str()), ("LON/RC/", "LOF"));
        assert_eq!(text(b"TITLE   \0\xff"), Some("TITLE".into()));
        assert_eq!((text(b"\0"), text(b"NO END"), text(b"A\x1b[7m\0")), (Some(String::new()), None, None));
    }
}
