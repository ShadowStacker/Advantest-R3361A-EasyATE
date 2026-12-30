//! The analyzer's health record. CAL ALL measures the analyzer's own errors with its 30 MHz test signal and keeps them in the
//! memory that its battery holds up. The next one overwrites them, and an empty battery erases them. So whenever there are new
//! ones, they are saved here with the date, and a part that gets worse over the years shows.
//!
//! Everything is only read. The addresses are those of firmware F00, from 1994. With another one, the record has what the
//! calibration wizard checks, and nothing else.
use crate::calwizard::lock;
use crate::channels::{bytes, quietly, sum};
use crate::prologix::Res;
use crate::r3361::R3361;
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const FORMAT: &str = "EasyATE calibration";
/// The firmware leaves its version here, four letters.
const VERSION: u32 = 0x18_0000;
const KNOWN: &str = "F00";
/// The results, and at the end which of them have been measured. All but these last ones are in the sum.
const RESULTS: u32 = 0x18_218E;
const LENGTH: usize = 850;
const SUMMED: usize = 812;
const SUM: u32 = 0x18_2502;
const MEASURED: u32 = 0x18_24C8;
/// 1 while the corrections are used.
const IN_USE: u32 = 0x18_24E0;
/// Which item is being calibrated now, or 0.
const RUNNING: u32 = 0x18_24F4;
/// The analyzer's model, and the sum of the factory's corrections for it: that tells one analyzer from another. There are two
/// kinds of EEPROM, see `backup`, and the sum isn't in the same place.
const MODEL: u32 = 0x1A_3FE0;
const KIND: u32 = 0x1A_3FD0;
const FACTORY_SUM: [u32; 2] = [0x1A_0500, 0x1A_0520];
/// How often the results are read again if their sum is wrong.
const TRIES: usize = 3;

/// One kind of correction.
struct Part {
    key: &'static str,
    unit: &'static str,
    /// Which of the words at `MEASURED` tells whether there are any.
    flag: usize,
    /// The settings that they belong to.
    steps: &'static [&'static str],
    values: fn(&Results) -> Vec<f64>,
}

const TENS: [&str; 7] = ["0 dB", "10 dB", "20 dB", "30 dB", "40 dB", "50 dB", "60 dB"];
const ONES: [&str; 16] = ["0 dB", "1 dB", "2 dB", "3 dB", "4 dB", "5 dB", "6 dB", "7 dB", "8 dB", "9 dB", "10 dB", "11 dB", "12 dB", "13 dB", "14 dB", "15 dB"];
const FILTERS: [&str; 13] = ["1 MHz", "300 kHz", "100 kHz", "30 kHz", "10 kHz", "3 kHz", "1 kHz", "300 Hz", "100 Hz", "30 Hz", "QP 120 kHz", "QP 9 kHz", "QP 200 Hz"];
const SCALES: [&str; 6] = ["1 dB/div", "2 dB/div", "5 dB/div", "10 dB/div", "120 dB", "linear"];
/// Every correction is what the analyzer adds to its reading.
const PARTS: [Part; 10] = [
    // how much too low the −20 dBm test signal reads without any correction
    Part { key: "gain", unit: "dB", flag: 1, steps: &[""], values: |r| r.db(0x18_218E, 1) },
    Part { key: "att", unit: "dB", flag: 2, steps: TENS.split_at(6).0, values: |r| r.db(0x18_2190, 6) },
    Part { key: "amp1", unit: "dB", flag: 3, steps: &TENS, values: |r| r.db(0x18_219E, 7) },
    Part { key: "amp2", unit: "dB", flag: 3, steps: TENS.split_at(5).0, values: |r| r.db(0x18_21AE, 5) },
    Part { key: "fine", unit: "dB", flag: 3, steps: &ONES, values: |r| r.db(0x18_21B8, 16) },
    Part { key: "level", unit: "dB", flag: 4, steps: &FILTERS, values: |r| r.db(0x18_21D8, 13) },
    // how far the middle of each filter is off: MHz, and hundredths of a Hz
    Part { key: "middle", unit: "Hz", flag: 4, steps: &FILTERS, values: |r| (0..13).map(|i| r.long(0x18_21FE + 8 * i) * 1e6 + r.long(0x18_2202 + 8 * i) / 100.0).collect() },
    // where the test signal was on the screen at 10 dB per division, for every dB below the top. A dB is 40 there
    Part { key: "log", unit: "dB", flag: 5, steps: &[], values: |r| (0..71).map(|i| (r.word(0x18_2334) - r.word(0x18_2334 + 2 * i)) / 40.0 - f64::from(i)).collect() },
    Part { key: "scale", unit: "dB", flag: 6, steps: &SCALES, values: |r| r.db(0x18_21F2, 6) },
    // how the tracking generator is tuned to the middle of the narrowest filters. It's not tuned at 2048
    Part { key: "tg", unit: "steps", flag: 7, steps: FILTERS.split_at(6).1.split_at(4).0, values: |r| (6..10).map(|i| r.word(0x18_2266 + 2 * i) - 2048.0).collect() },
];

/// What the last calibration has left in the analyzer's memory.
struct Results(Vec<u8>);

impl Results {
    fn word(&self, at: u32) -> f64 {
        let i = (at - RESULTS) as usize;
        i16::from_be_bytes([self.0[i], self.0[i + 1]]).into()
    }

    fn long(&self, at: u32) -> f64 {
        let i = (at - RESULTS) as usize;
        i32::from_be_bytes([self.0[i], self.0[i + 1], self.0[i + 2], self.0[i + 3]]).into()
    }

    fn db(&self, at: u32, n: u32) -> Vec<f64> {
        (0..n).map(|i| self.word(at + 2 * i) / 1000.0).collect()
    }

    fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02X}")).collect()
    }

    fn from_hex(hex: &str) -> Option<Self> {
        let b: Option<Vec<u8>> = hex.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
        b.filter(|b| b.len() == LENGTH).map(Self)
    }

    fn sum(&self) -> u16 {
        sum(&self.0[..SUMMED])
    }

    /// For every part what was corrected, or null if that hasn't been measured.
    fn values(&self) -> Value {
        let measured = |flag: usize| self.word(MEASURED + 2 * flag as u32) != 0.0;
        let round = |x: f64| (x * 1000.0).round() / 1000.0;
        PARTS.iter().map(|p| if measured(p.flag) { json!((p.values)(self).into_iter().map(round).collect::<Vec<_>>()) } else { Value::Null }).collect()
    }
}

/// What the analyzer's memory said when it was last looked at.
#[derive(Clone)]
struct Now {
    /// "fine", "none", "damaged", "running", or "other" if it has other firmware than the one that EasyATE knows
    state: &'static str,
    in_use: bool,
    firmware: String,
    unit: String,
    /// What's in the memory now is in this file.
    entry: Option<String>,
}

/// Who has calibrated.
#[derive(Clone, Copy, PartialEq)]
pub enum Who {
    /// The wizard, just now. And whether the analyzer had warmed up, if that's known.
    Wizard(Option<bool>),
    /// Someone with the analyzer's own keys, at some time before.
    Someone,
}

pub struct Health {
    store: Store,
    now: Mutex<Option<Now>>,
}

fn word(sa: &mut R3361, at: u32) -> Res<u16> {
    Ok((sa.read_long(at)? >> 16) as u16)
}

impl Health {
    pub fn new(folder: PathBuf) -> Self {
        Self { store: Store::new(folder, "calibration", ".json"), now: Mutex::default() }
    }

    /// See what's in the analyzer's memory now. If that isn't in the record yet, it's saved.
    pub fn look(&self, sa: &mut R3361) -> Res<()> {
        self.look_for(sa, Who::Someone)
    }

    /// The wizard has just calibrated.
    pub fn calibrated(&self, sa: &mut R3361, warm: Option<bool>) -> Res<()> {
        self.look_for(sa, Who::Wizard(warm))
    }

    fn look_for(&self, sa: &mut R3361, who: Who) -> Res<()> {
        let now = quietly(sa, |sa| self.examine(sa, who))?;
        *lock(&self.now) = Some(now);
        Ok(())
    }

    fn examine(&self, sa: &mut R3361, who: Who) -> Res<Now> {
        sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
        let version = sa.read_long(VERSION)?.to_be_bytes();
        let firmware = String::from_utf8_lossy(&version).trim().to_string();
        let firmware = if firmware.chars().all(|c| c.is_ascii_graphic()) { firmware } else { String::new() };
        let factory_sum = FACTORY_SUM[usize::from(word(sa, KIND)? == 0x1111)];
        let unit = format!("{:04X}-{:04X}", sa.read_long(MODEL)? as u16, word(sa, factory_sum)?);
        let last = self.entries().into_iter().rfind(|(_, e)| e["unit"] == unit.as_str());
        let mut now = Now { state: "other", in_use: true, firmware, unit, entry: None };
        if now.firmware != KNOWN {
            now.entry = if who == Who::Someone { last.map(|l| l.0) } else { Some(self.add(sa, &now, who, None)?) };
            return Ok(now);
        }
        if word(sa, RUNNING)? != 0 {
            now.state = "running";
            return Ok(now);
        }
        now.in_use = word(sa, IN_USE)? != 0;
        if word(sa, MEASURED)? == 0 {
            now.state = "none";
            return Ok(now);
        }
        // the analyzer compares this with the results at every start, and drops them if it's wrong
        let stored = word(sa, SUM)?;
        if let Some((name, _)) = last.filter(|(_, e)| results(e).is_some_and(|r| r.sum() == stored)) {
            (now.state, now.entry) = ("fine", Some(name));
            return Ok(now);
        }
        for _ in 0..TRIES {
            let r = Results(bytes(sa, RESULTS, LENGTH)?);
            if r.sum() == stored {
                (now.state, now.entry) = ("fine", Some(self.add(sa, &now, who, Some(&r))?));
                return Ok(now);
            }
        }
        now.state = "damaged";
        Ok(now)
    }

    fn add(&self, sa: &mut R3361, now: &Now, who: Who, r: Option<&Results>) -> Res<String> {
        let (found, warm) = match who {
            Who::Wizard(warm) => (false, warm),
            Who::Someone => (true, None),
        };
        let entry = json!({"format": FORMAT, "time": chrono::Local::now().timestamp_millis(), "model": sa.model()?, "unit": now.unit, "firmware": now.firmware,
                           "found": found, "warm": warm, "note": "", "checks": {}, "results": r.map(Results::hex)});
        let (name, _) = self.store.create()?;
        self.store.write(&name, format!("{entry:#}").as_bytes(), true)?;
        Ok(name)
    }

    /// What the wizard has checked belongs to the calibration that it was checked with.
    pub fn checked(&self, sa: &mut R3361, step: &str, result: &Value) -> Res<()> {
        self.look(sa)?;
        let entry = lock(&self.now).as_ref().and_then(|n| n.entry.clone());
        entry.map_or(Ok(()), |name| self.change(&name, |e| e["checks"][step] = result.clone()))
    }

    pub fn note(&self, name: &str, text: &str) -> Res<()> {
        let text: String = text.trim().chars().filter(|c| !c.is_control()).take(200).collect();
        self.change(name, |e| e["note"] = json!(text))
    }

    pub fn delete(&self, name: &str) -> Res<()> {
        if lock(&self.now).as_ref().is_some_and(|n| n.state == "fine" && n.entry.as_deref() == Some(name)) {
            return Err("these results are still in the analyzer's memory, so they would come back at once".into());
        }
        self.store.delete(name)
    }

    fn change(&self, name: &str, f: impl FnOnce(&mut Value)) -> Res<()> {
        let mut e = self.load(name)?;
        f(&mut e);
        self.store.write(name, format!("{e:#}").as_bytes(), true)
    }

    fn load(&self, name: &str) -> Res<Value> {
        let data = fs::read(self.store.path(name)?).map_err(|e| format!("could not read {name}: {e}"))?;
        serde_json::from_slice(&data).ok().filter(|e: &Value| e["format"] == FORMAT && e["checks"].is_object()).ok_or(format!("{name} isn't from a calibration"))
    }

    /// All of them, the oldest first.
    fn entries(&self) -> Vec<(String, Value)> {
        let mut all: Vec<_> = self.store.names().into_iter().filter_map(|n| self.load(&n).ok().map(|e| (n, e))).collect();
        all.sort_by_key(|(_, e)| e["time"].as_i64());
        all
    }

    /// When the results that are in use now were measured, in ms. If EasyATE only found them later (`found`), it was before that. Null if
    /// there are none, or nobody knows.
    pub fn last(&self) -> Value {
        let now = lock(&self.now).clone().filter(|n| n.state != "none" && n.state != "damaged");
        let entry = now.and_then(|n| self.load(&n.entry?).ok());
        entry.map_or(Value::Null, |e| json!({"at": e["time"], "found": e["found"]}))
    }

    /// For the page: the record of this analyzer, or of the last one if there's none connected.
    pub fn json(&self) -> Value {
        let (now, all) = (lock(&self.now).clone(), self.entries());
        let unit = now.as_ref().map(|n| n.unit.clone()).or_else(|| Some(all.last()?.1["unit"].as_str()?.into()));
        let (mine, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, e)| e["unit"].as_str() == unit.as_deref());
        let entry = |(name, mut e): (String, Value)| {
            e["values"] = results(&e).map_or(Value::Null, |r| r.values());
            for r in e["checks"].as_object_mut().into_iter().flat_map(Map::values_mut).filter_map(Value::as_object_mut) {
                r.remove("trace"); // it's long, and the page doesn't show it
            }
            let keep = ["time", "found", "warm", "note", "checks", "values"].map(|k| (k.to_string(), e[k].take()));
            Value::Object(keep.into_iter().chain([("name".to_string(), json!(name))]).collect::<Map<_, _>>())
        };
        json!({"now": now.map(|n| json!({"state": n.state, "in_use": n.in_use, "firmware": n.firmware, "entry": n.entry})),
               "parts": PARTS.iter().map(|p| json!({"key": p.key, "unit": p.unit, "steps": p.steps})).collect::<Vec<_>>(),
               "entries": mine.into_iter().map(entry).collect::<Vec<_>>(), "others": others.len(), "folder": self.store.folder.display().to_string()})
    }
}

fn results(entry: &Value) -> Option<Results> {
    Results::from_hex(entry["results"].as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prologix::Bus;
    use crate::store::tests::Folder;
    use std::collections::HashMap;
    use std::sync::Arc;

    /// An analyzer's memory, by address. What isn't there is 0.
    #[derive(Clone, Default)]
    struct Memory(Arc<Mutex<HashMap<u32, u8>>>);

    impl Memory {
        fn put(&self, at: u32, words: &[i16]) {
            lock(&self.0).extend((at..).zip(words.iter().flat_map(|w| w.to_be_bytes())));
        }

        /// A calibration with invented results. `drift`: how much worse the attenuator's 30 dB are, in thousandths of a dB.
        fn calibrate(&self, drift: i16) {
            self.put(0x18_218E, &[1234]);
            self.put(0x18_2190, &[50, 0, -20, 300 + drift, 40, 60]);
            self.put(0x18_21B8, &[-7; 16]);
            self.put(0x18_21FE, &[0, 0, 0, 0x7530, -1, -1, 0xF_4240_u32 as i16, 0]); // 300 Hz, and something with whole MHz
            self.put(0x18_2334, &(0..71).map(|i| 3600 - 40 * i - i16::from(i == 9) * 8).collect::<Vec<_>>());
            self.put(0x18_2272, &[2046, 2030, 2050, 2010]);
            self.put(MEASURED, &[1, 1, 1, 1, 1, 1, 1, 1]);
            self.put(IN_USE, &[1]);
            self.seal();
        }

        fn seal(&self) {
            let words: Vec<u8> = (RESULTS..RESULTS + SUMMED as u32).map(|at| lock(&self.0).get(&at).copied().unwrap_or(0)).collect();
            self.put(SUM, &[sum(&words) as i16]);
        }

        fn analyzer(&self) -> R3361 {
            R3361::new(Box::new(self.clone()), 8).unwrap()
        }
    }

    impl Bus for Memory {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, _: &str) -> Res<()> { Ok(()) }
        fn query(&mut self, q: &str) -> Res<String> {
            let Some(at) = q.strip_prefix("$RMLH") else { return Ok(if q == "TYP?" { "R3361A" } else { "0.05" }.into()) };
            let at = u32::from_str_radix(at, 16).unwrap();
            Ok((at..at + 4).map(|a| format!("{:02X}", lock(&self.0).get(&a).copied().unwrap_or(0))).collect())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> { Ok(vec![]) }
    }

    fn known() -> Memory {
        let m = Memory::default();
        m.put(VERSION, &[0x4630, 0x3020]);
        m.put(MODEL, &[3, 0x361A]);
        m.put(KIND, &[0x1111]);
        m.put(FACTORY_SUM[1], &[0x1234]);
        m
    }

    fn state(h: &Health) -> (String, usize) {
        let j = h.json();
        (j["now"]["state"].as_str().unwrap().into(), j["entries"].as_array().unwrap().len())
    }

    #[test]
    fn every_calibration_is_kept_once() {
        let (folder, m) = (Folder::new("health"), known());
        let (h, mut sa) = (Health::new(folder.0.clone()), m.analyzer());
        assert_eq!(h.json(), json!({"now": null, "parts": h.json()["parts"], "entries": [], "others": 0, "folder": folder.0.display().to_string()}));
        h.look(&mut sa).unwrap();
        assert_eq!(state(&h), ("none".into(), 0));
        m.calibrate(0);
        for _ in 0..2 {
            h.look(&mut sa).unwrap();
            assert_eq!(state(&h), ("fine".into(), 1), "the same results are the same calibration");
        }
        m.calibrate(450);
        h.calibrated(&mut sa, Some(false)).unwrap();
        h.checked(&mut sa, "flatness", &json!({"checks": [{"name": "x", "pass": true}], "trace": {"levels": [1, 2]}})).unwrap();
        let j = h.json();
        let [a, b] = j["entries"].as_array().unwrap().as_slice() else { panic!("{j}") };
        assert_eq!((&a["found"], &a["warm"], &b["found"], &b["warm"]), (&json!(true), &Value::Null, &json!(false), &json!(false)));
        assert_eq!((&a["checks"], &b["checks"]), (&json!({}), &json!({"flatness": {"checks": [{"name": "x", "pass": true}]}})), "without the trace");
        assert_eq!(j["now"], json!({"state": "fine", "in_use": true, "firmware": "F00", "entry": b["name"]}));

        // what the numbers are
        let part = |e: &Value, key: &str| e["values"][PARTS.iter().position(|p| p.key == key).unwrap()].clone();
        assert_eq!((part(a, "gain"), part(a, "att"), part(b, "att")), (json!([1.234]), json!([0.05, 0.0, -0.02, 0.3, 0.04, 0.06]), json!([0.05, 0.0, -0.02, 0.75, 0.04, 0.06])));
        assert_eq!((part(a, "middle")[0].as_f64(), part(a, "tg")), (Some(300.0), json!([-2.0, -18.0, 2.0, -38.0])));
        let log = part(a, "log");
        assert_eq!((log.as_array().unwrap().len(), &log[8], &log[9]), (71, &json!(0.0), &json!(0.2)));
        for (p, v) in PARTS.iter().zip(a["values"].as_array().unwrap()) {
            let n = v.as_array().unwrap().len();
            assert!(p.steps.len() == n || p.key == "log", "{}: {n} values", p.key);
        }

        // the flags say what has been measured
        m.put(MEASURED, &[1, 1, 0]);
        m.calibrate(451);
        m.put(MEASURED + 4, &[0]);
        h.look(&mut sa).unwrap();
        let last = h.json()["entries"][2].clone();
        assert!(part(&last, "att").is_null() && part(&last, "gain") == json!([1.234]));
    }

    #[test]
    fn results_that_are_gone_or_not_ready() {
        let (folder, m) = (Folder::new("health-gone"), known());
        let (h, mut sa) = (Health::new(folder.0.clone()), m.analyzer());
        m.calibrate(0);
        h.look(&mut sa).unwrap();
        for (what, words, at) in [("running", [7], RUNNING), ("damaged", [99], SUM), ("none", [0], MEASURED)] {
            m.put(at, &words);
            h.look(&mut sa).unwrap();
            assert_eq!(state(&h), (what.into(), 1));
            m.put(RUNNING, &[0]);
        }
        let name = h.json()["entries"][0]["name"].as_str().unwrap().to_string();
        m.calibrate(0);
        m.put(IN_USE, &[0]);
        h.look(&mut sa).unwrap();
        assert_eq!((state(&h), &h.json()["now"]["in_use"]), (("fine".into(), 1), &json!(false)));
        assert!(h.delete(&name).unwrap_err().contains("still in the analyzer"));
        m.calibrate(7);
        h.look(&mut sa).unwrap();
        h.note(&name, " new battery\n").unwrap();
        assert_eq!(h.json()["entries"][0]["note"], "new battery");
        h.delete(&name).unwrap();
        assert!(state(&h) == ("fine".into(), 1) && h.note(&name, "x").is_err() && h.delete("../Cargo.toml").is_err());
    }

    #[test]
    fn each_analyzer_has_its_own() {
        let folder = Folder::new("health-two");
        let h = Health::new(folder.0.clone());
        for serial in [0x1111, 0x2222] {
            let m = known();
            m.put(FACTORY_SUM[1], &[serial]);
            m.calibrate(0);
            h.look(&mut m.analyzer()).unwrap();
        }
        assert_eq!((state(&h), &h.json()["others"]), (("fine".into(), 1), &json!(1)));
        // without an analyzer, it's the one that was there last
        assert_eq!(Health::new(folder.0.clone()).json()["others"], 1);
        fs::write(folder.0.join("calibration-x.json"), "{}").unwrap();
        fs::write(folder.0.join("calibration-y.json"), format!(r#"{{"format": "{FORMAT}", "checks": {{}}, "results": "12é4"}}"#)).unwrap();
        assert_eq!(state(&h).1, 1, "files of something else don't matter");
    }

    #[test]
    fn other_firmware_only_has_the_checks() {
        let (folder, m) = (Folder::new("health-other"), known());
        m.put(VERSION, &[0x4730, 0x3120]);
        m.calibrate(0);
        let (h, mut sa) = (Health::new(folder.0.clone()), m.analyzer());
        h.look(&mut sa).unwrap();
        assert_eq!(state(&h), ("other".into(), 0));
        h.checked(&mut sa, "calsignal", &json!({})).unwrap();
        h.calibrated(&mut sa, None).unwrap();
        h.checked(&mut sa, "calsignal", &json!({"cal_level": -20.0})).unwrap();
        let j = h.json();
        assert_eq!((&j["now"]["firmware"], &j["entries"][0]["values"], &j["entries"][0]["checks"]["calsignal"]["cal_level"]), (&json!("G01"), &Value::Null, &json!(-20.0)));
    }
}
