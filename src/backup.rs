//! Copies of the analyzer's memory chips: the EEPROM with the factory's calibration, and the EPROMs with its firmware.
//! Both are only read. Every block is read twice, because nothing else would tell if an answer was wrong.
use crate::calwizard::lock;
use crate::console::Source;
use crate::prologix::Res;
use crate::r3361::R3361;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chips {
    /// The factory's corrections for this one analyzer, and which options it has.
    Eeprom,
    /// The program that runs the analyzer.
    Firmware,
}

/// How much is read at a time, before others have their turn. That takes 0.8 s with both readings.
const BLOCK: usize = 512;
/// How often a block is read again after an error, before giving up.
const TRIES: usize = 5;

const EEPROM_BASE: u32 = 0x1A0000;
const EEPROM_SIZE: usize = 0x4000;
const EEPROM_WORDS: [(usize, &str, &str); 17] = [
    (0x3FD0, "checksum type", "0x1111 = 0x290-word sum stored at +0x520, otherwise 0x280 words at +0x500"),
    (0x3FE0, "model, first digit", "0003"),
    (0x3FE2, "model", "e.g. 361A / 361B / 261A"),
    (0x3FE4, "controller board (opt 81)", "1111 = installed"),
    (0x3FE6, "OBW/ADJ option", "2222 = enabled"),
    (0x3FE8, "gated sweep option", "3333 = enabled"),
    (0x3FEA, "serial I/O option", "4444 = enabled"),
    (0x3FEC, "preselector option", "5555 = enabled"),
    (0x3FEE, "new synthesizer", "6666 = present"),
    (0x3FF0, "RECALL mode", "7777 = FAST, otherwise NORMAL"),
    (0x3FF2, "multi-marker option", "8888 = enabled"),
    (0x3FF4, "multi-marker readout", "9999 = at the bottom of the screen, otherwise at the top"),
    (0x3FF6, "printer option", "AAAA = enabled"),
    (0x3FF8, "unknown", ""),
    (0x3FFA, "power averaging option", "CCCC = enabled"),
    (0x3FFC, "CDMA option", "DDDD = enabled"),
    (0x3FFE, "QP bandwidth 10 kHz option", "EEEE = enabled"),
];

/// From here on it's no longer the firmware's chips: the memory it works with.
const RAM: u32 = 0x100000;
/// The firmware's size is a multiple of this.
const EPROM: usize = 0x20000;

/// Told after every block how much there is, and of how much, if that's known. An error ends the backup.
pub type Step<'a> = &'a dyn Fn(usize, Option<usize>) -> Res<()>;

impl Chips {
    pub const ALL: [Chips; 2] = [Chips::Eeprom, Chips::Firmware];

    pub fn name(self) -> &'static str {
        match self {
            Chips::Eeprom => "eeprom",
            Chips::Firmware => "firmware",
        }
    }

    fn base(self) -> u32 {
        if self == Chips::Eeprom { EEPROM_BASE } else { 0 }
    }

    /// How large they are, as far as `data`, their beginning, tells.
    fn size(self, data: &[u8]) -> Res<Option<usize>> {
        if self == Chips::Eeprom {
            return Ok(Some(EEPROM_SIZE));
        }
        // where the processor puts its stack, and where it begins
        if let [a, b, c, d, e, f, g, h, ..] = *data {
            let (stack, start) = (u32::from_be_bytes([a, b, c, d]), u32::from_be_bytes([e, f, g, h]));
            if stack % 2 != 0 || start % 2 != 0 || !(RAM..=2 * RAM).contains(&stack) || !(8..RAM).contains(&start) {
                return Err(format!("this doesn't look like the firmware of an R3261 or R3361: it begins with {stack:08X} {start:08X}"));
            }
        }
        let size = firmware_size(data);
        if size.is_none() && data.len() >= EPROM {
            return Err("there's no telling how large this firmware is".into());
        }
        Ok(size)
    }

    /// What a copy says about itself.
    pub fn report(self, data: &[u8]) -> Map<String, Value> {
        match self {
            Chips::Eeprom => eeprom_report(data),
            Chips::Firmware => Map::from_iter([("version".to_string(), json!(firmware_version(data)))]),
        }
    }
}

/// The analyzer doesn't say how large its firmware is, but that calls functions in all of its chips. An address that turns up
/// only once or twice may be something else that looks like a call.
fn firmware_size(data: &[u8]) -> Option<usize> {
    let (mut calls, mut last) = (HashMap::new(), None);
    for w in data.windows(6).step_by(2) {
        let [0x4E, 0xB9, a, b, c, d] = *w else { continue };
        let to = u32::from_be_bytes([a, b, c, d]);
        if to < RAM && to % 2 == 0 {
            let n = calls.entry(to).or_insert(0);
            *n += 1;
            if *n == 3 {
                last = last.max(Some(to as usize));
            }
        }
    }
    last.map(|to| (to / EPROM + 1) * EPROM)
}

/// Version and date, such as "F00 Mar 09 15:25 1994". The analyzer itself shows neither.
fn firmware_version(data: &[u8]) -> Option<&str> {
    const LIKE: &[u8] = b"A00 Aaa 00 00:00 0000";
    let fits = |(c, like): (&u8, &u8)| match like {
        b'A' => c.is_ascii_uppercase(),
        b'a' => c.is_ascii_lowercase(),
        b'0' => c.is_ascii_digit(),
        _ => c == like,
    };
    data.windows(LIKE.len()).find(|w| w.iter().zip(LIKE).all(fits)).and_then(|w| std::str::from_utf8(w).ok())
}

/// Decode a 16 KiB EEPROM image: identity/option words and checksum check.
fn eeprom_report(data: &[u8]) -> Map<String, Value> {
    let w = |off: usize| u16::from_be_bytes([data[off], data[off + 1]]);
    let words: Map<String, Value> = EEPROM_WORDS
        .iter()
        .map(|&(off, name, note)| {
            let key = format!("0x{:06X}", EEPROM_BASE as usize + off);
            (key, json!({"name": name, "value": format!("{:04X}", w(off)), "note": note}))
        })
        .collect();
    let (n, at) = if w(0x3FD0) == 0x1111 { (0x290, 0x520) } else { (0x280, 0x500) };
    let total = (0..n).fold(0u16, |a, i| a.wrapping_add(w(2 * i)));
    let stored = w(at);
    let matched = if stored == total {
        Some("sum")
    } else if stored == total.wrapping_neg() {
        Some("negated sum")
    } else if stored == !total {
        Some("complement")
    } else {
        None
    };
    let blank = data.iter().all(|&b| b == 0xFF) || data.iter().all(|&b| b == 0);
    let mut m = Map::new();
    m.insert("model".into(), json!(format!("{:04X}", w(0x3FE2))));
    m.insert("words".into(), words.into());
    m.insert(
        "checksum".into(),
        json!({"words_summed": n, "stored_at": format!("0x{:06X}", EEPROM_BASE as usize + at),
               "computed": format!("{total:04X}"), "stored": format!("{stored:04X}"), "match": matched}),
    );
    m.insert("blank".into(), json!(blank));
    m
}

/// Read all of it. Between the blocks, others can use the analyzer.
pub fn read(sa: &Mutex<R3361>, chips: Chips, step: Step) -> Res<Vec<u8>> {
    let (mut out, mut size) = (vec![], None);
    loop {
        out.extend(read_block(sa, chips.base() + out.len() as u32)?);
        // what turned up since then may call a function further on
        if size.is_none_or(|s| out.len() >= s) || out.len() <= 0x1_0000 {
            size = chips.size(&out)?;
        }
        step(out.len(), size)?;
        if size == Some(out.len()) {
            return Ok(out);
        }
    }
}

fn read_block(sa: &Mutex<R3361>, at: u32) -> Res<Vec<u8>> {
    let mut why = String::new();
    for _ in 0..TRIES {
        let mut sa = lock(sa);
        sa.source = Source::Backup;
        let mut twice = || {
            sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
            let mut once = || (0..BLOCK as u32).step_by(4).map(|i| Ok(sa.read_long(at + i)?.to_be_bytes())).collect::<Res<Vec<_>>>();
            Ok((once()?, once()?))
        };
        match twice() {
            Ok((a, b)) if a == b => return Ok(a.concat()),
            Ok(_) => why = "two readings of the same place are different, so something is wrong with the connection".into(),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Read the chips and save what's in them, with a report beside it. Returns the report.
pub fn make(sa: &Mutex<R3361>, chips: Chips, folder: &Path, step: Step) -> Res<Value> {
    let cannot_save = |e: std::io::Error| format!("could not save to {}: {e}", folder.display());
    fs::create_dir_all(folder).map_err(cannot_save)?; // that shows before it has taken a quarter of an hour
    let model = lock(sa).model()?;
    let data = read(sa, chips, step)?;
    let mut rep = chips.report(&data);
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let words = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let title = match chips {
        Chips::Eeprom => format!("R{}", rep["model"].as_str().unwrap_or("?")),
        Chips::Firmware => match rep["version"].as_str() {
            Some(v) => format!("{}-{}", words(&model), words(&v[..3])),
            None => words(&model),
        },
    };
    let name = format!("{}-{title}-{stamp}", chips.name());
    let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    rep.extend([("file", json!(format!("{name}.bin"))), ("sha256", json!(sha)), ("size", json!(data.len())), ("model_reported", json!(model)),
                ("time", json!(stamp)), ("verified_two_reads", json!(true))].map(|(k, v)| (k.to_string(), v)));
    let rep = Value::Object(rep);
    fs::write(folder.join(format!("{name}.bin")), &data).and_then(|()| fs::write(folder.join(format!("{name}.json")), format!("{rep:#}"))).map_err(cannot_save)?;
    Ok(rep)
}

/// The backups that there are, the latest first.
pub fn list(folder: &Path, chips: Chips) -> Vec<Value> {
    let entry = |name: &str| {
        let r: Value = serde_json::from_slice(&fs::read(folder.join(name)).ok()?).ok()?;
        Some(json!({"file": r["file"].as_str()?, "time": r["time"].as_str()?, "checksum_ok": r["checksum"]["match"].is_string(), "version": r["version"], "sha256": r["sha256"]}))
    };
    let names = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut all: Vec<Value> = names.filter(|n| n.starts_with(chips.name()) && is_one(n, &[".json"])).filter_map(|n| entry(&n)).collect();
    all.sort_by(|a, b| b["time"].as_str().cmp(&a["time"].as_str()));
    all
}

/// Only plain names of backups: no path separators, so a request can't reach other files.
pub fn is_one(name: &str, extensions: &[&str]) -> bool {
    Chips::ALL.iter().any(|c| name.strip_prefix(c.name()).is_some_and(|n| n.starts_with('-')))
        && extensions.iter().any(|e| name.ends_with(e))
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// The backup that's being made, or how the last one ended.
#[derive(Default)]
pub struct Job {
    chips: Option<Chips>,
    /// While it's running.
    since: Option<Instant>,
    done: usize,
    size: Option<usize>,
    pub stop: bool,
    end: Option<Res<Value>>,
}

impl Job {
    pub fn begin(&mut self, chips: Chips) {
        *self = Self { chips: Some(chips), since: Some(Instant::now()), ..Self::default() };
    }

    pub fn running(&self) -> bool {
        self.since.is_some()
    }

    pub fn step(&mut self, done: usize, size: Option<usize>) -> Res<()> {
        (self.done, self.size) = (done, size);
        if self.stop { Err("the backup was stopped. Nothing was saved".into()) } else { Ok(()) }
    }

    pub fn end(&mut self, res: Res<Value>) {
        (self.since, self.end) = (None, Some(res));
    }

    /// `left`: how many seconds it still takes.
    pub fn json(&self) -> Value {
        let left = |since: Instant| Some(since.elapsed().as_secs_f64() * (self.size? as f64 / self.done as f64 - 1.0));
        json!({"chips": self.chips.map(Chips::name), "running": self.running(), "stopped": self.stop, "done": self.done, "size": self.size, "left": self.since.and_then(left),
               "report": self.end.as_ref().and_then(|r| r.as_ref().ok()), "trouble": self.end.as_ref().and_then(|r| r.as_ref().err())})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prologix::Bus;

    /// An analyzer with this in its memory. Every so many answers, one is wrong.
    struct Memory {
        at: u32,
        data: Vec<u8>,
        wrong: usize,
        asked: usize,
    }

    impl Bus for Memory {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, _: &str) -> Res<()> { Ok(()) }
        fn query(&mut self, q: &str) -> Res<String> {
            let Some(at) = q.strip_prefix("$RMLH") else { return Ok(if q == "TYP?" { "R3361A" } else { "0.05" }.into()) };
            self.asked += 1;
            let i = (u32::from_str_radix(at, 16).unwrap() - self.at) as usize;
            let x = u32::from_be_bytes(self.data[i..i + 4].try_into().unwrap());
            Ok(match self.asked % self.wrong {
                0 if self.asked.is_multiple_of(2) => format!("{:08X}", x ^ 0x10),
                0 => String::new(),
                _ => format!("{x:08X}"),
            })
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> { Ok(vec![]) }
    }

    fn analyzer(at: u32, data: &[u8], wrong: usize) -> Mutex<R3361> {
        Mutex::new(R3361::new(Box::new(Memory { at, data: data.into(), wrong, asked: 0 }), 8).unwrap())
    }

    /// Two chips' worth of invented firmware, and more behind it that isn't.
    fn firmware() -> Vec<u8> {
        let mut d: Vec<u8> = (0..3 * EPROM as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8 | 1).collect();
        d[..8].copy_from_slice(&[0, 0x13, 0x8F, 0xFE, 0, 0, 1, 0]);
        // the second chip only turns up late, and what's called twice doesn't count
        for (at, to) in [(0x200, 0x1000), (0x300, 0x1000), (0x3000, 0x1000), (0x4000, 0x2_0400), (0x5000, 0x2_0400), (0x1_F000, 0x2_0400), (0x600, 0x5_0000), (0x2_1000, 0x5_0000)] {
            d[at..at + 2].copy_from_slice(&[0x4E, 0xB9]);
            d[at + 2..at + 6].copy_from_slice(&u32::to_be_bytes(to));
        }
        d[0x2_3456..0x2_3456 + 21].copy_from_slice(b"Z99 Feb 30 12:34 1990");
        d
    }

    #[test]
    fn a_copy_is_right_even_if_some_answers_are_wrong() {
        let data = firmware();
        let seen = Mutex::new(vec![]);
        let step = |done, size| { seen.lock().unwrap().push((done, size)); Ok(()) };
        let copy = read(&analyzer(0, &data, 1999), Chips::Firmware, &step).unwrap();
        assert!(copy == data[..2 * EPROM], "{} bytes", copy.len());
        assert_eq!(Chips::Firmware.report(&copy)["version"], "Z99 Feb 30 12:34 1990");
        let seen = seen.into_inner().unwrap();
        assert_eq!((seen[0], seen[0x3000 / BLOCK]), ((BLOCK, None), (0x3000 + BLOCK, Some(EPROM))));
        assert_eq!(seen.last(), Some(&(2 * EPROM, Some(2 * EPROM))));

        // but not if that never ends
        assert!(read(&analyzer(0, &data, 100), Chips::Firmware, &|_, _| Ok(())).is_err());
    }

    #[test]
    fn something_else_is_not_taken_for_firmware() {
        for start in [[0u8; 8], [0xFF; 8], [0, 0x13, 0x8F, 0xFF, 0, 0, 1, 0], [0, 0x13, 0x8F, 0xFE, 0, 0, 1, 1]] {
            let mut data = firmware();
            data[..8].copy_from_slice(&start);
            assert!(read(&analyzer(0, &data, usize::MAX), Chips::Firmware, &|_, _| Ok(())).is_err(), "{start:?}");
        }
        assert_eq!(firmware_version(b"no version in here, only Mar 09 15:25 1994"), None);
    }

    #[test]
    fn a_backup_can_be_stopped() {
        let job = Mutex::new(Job::default());
        lock(&job).begin(Chips::Eeprom);
        let step = |done, size| {
            let mut job = lock(&job);
            job.stop = done >= 1024;
            job.step(done, size)
        };
        let res = make(&analyzer(EEPROM_BASE, &[0; EEPROM_SIZE], usize::MAX), Chips::Eeprom, Path::new(""), &step);
        let mut job = lock(&job);
        assert!(job.running() && job.json()["left"].as_f64().is_some_and(|s| s >= 0.0), "{}", job.json());
        job.end(res);
        let j = job.json();
        assert!(j["running"] == false && j["done"] == 1024 && j["report"].is_null() && j["trouble"].as_str().unwrap().contains("stopped"), "{j}");
    }

    #[test]
    fn the_latest_backup_comes_first() {
        let folder = crate::store::tests::Folder::new("backups");
        let mut data = vec![7; EEPROM_SIZE];
        for (i, time) in ["20261221-194525", "20261223-190300"].into_iter().enumerate() {
            data[9] = i as u8;
            let rep = make(&analyzer(EEPROM_BASE, &data, usize::MAX), Chips::Eeprom, &folder.0, &|_, _| Ok(())).unwrap();
            // both in the same second, so give them the names of two that weren't
            let (old, new) = (rep["file"].as_str().unwrap(), format!("eeprom-R0707-{time}.bin"));
            let text = format!("{rep}").replace(rep["time"].as_str().unwrap(), time);
            fs::rename(folder.0.join(old), folder.0.join(&new)).unwrap();
            fs::remove_file(folder.0.join(old.replace(".bin", ".json"))).unwrap();
            fs::write(folder.0.join(new.replace(".bin", ".json")), text).unwrap();
        }
        let all = list(&folder.0, Chips::Eeprom);
        assert!(all.len() == 2 && all[0]["file"] == "eeprom-R0707-20261223-190300.bin" && all[0]["sha256"] != all[1]["sha256"], "{all:?}");
        assert!(list(&folder.0, Chips::Firmware).is_empty());
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        for good in ["eeprom-R361A-20261221-194525.bin", "firmware-R3361A-F00-20261223-210000.json"] {
            assert!(is_one(good, &[".bin", ".json"]), "{good}");
        }
        for bad in ["eeprom-/../../x.bin", "eeprom-..\\x.json", "other.bin", "eepromx.bin", "firmware-x.exe", "eeprom-%2e%2e/x.bin"] {
            assert!(!is_one(bad, &[".bin", ".json"]), "{bad}");
        }
    }

    #[test]
    fn eeprom_checksum() {
        let mut d = vec![0u8; EEPROM_SIZE];
        d[0..2].copy_from_slice(&[0x12, 0x34]);
        d[2..4].copy_from_slice(&[0xFF, 0xFF]);
        d[0x3FD0..0x3FD2].copy_from_slice(&[0x11, 0x11]);
        d[0x520..0x522].copy_from_slice(&[0x12, 0x33]);
        assert_eq!(eeprom_report(&d)["checksum"]["match"], "sum");
        d[5] ^= 1;
        assert!(eeprom_report(&d)["checksum"]["match"].is_null());
    }
}
