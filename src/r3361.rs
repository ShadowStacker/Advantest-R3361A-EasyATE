//! Advantest R3261/R3361 driver. Command set from the operating manual, chapter 7 (verified on an R3361A).
use crate::console::{Console, Source};
use crate::prologix::{Bus, Res};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const POINTS: usize = 701;
/// Trace count of the top graticule line (= reference level). 400 counts always span the screen height.
pub const TOP: f64 = 400.0;

const DB_PER_DIV: [f64; 7] = [10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1];
const UNITS: [&str; 7] = ["dBm", "dBmV", "dBuV", "dBuV emf", "dBpW", "dB", "V"];
const DETECTORS: [(&str, &str); 4] = [("normal", "DTN"), ("posi", "DTP"), ("nega", "DTG"), ("sample", "DTS")];
/// SPM? reply -> name and the code that selects it. Only LINEAR accepts every frequency change; the
/// analyzer silently ignores CF/SP/FA/FB in FULL and SP in LOG and ZERO.
const SPAN_MODES: [(&str, &str); 4] = [("linear", "LS"), ("full", "FS"), ("log", "LG"), ("zero", "ZS")];
const TRIGGERS: [&str; 6] = ["free run", "line", "video", "TV", "ext", "single"];

/// Calibration EEPROM (frequency-response data + option flags). Read-only: memory writes are refused.
pub const EEPROM_BASE: u32 = 0x1A0000;
pub const EEPROM_SIZE: usize = 0x4000;
const EEPROM_WORDS: [(usize, &str, &str); 11] = [
    (0x3FD0, "checksum type", "0x1111 = 0x290-word sum stored at +0x520, otherwise 0x280 words at +0x500"),
    (0x3FE0, "unknown", "forum: don't change"),
    (0x3FE2, "model", "e.g. 361A / 361B / 261A"),
    (0x3FE4, "controller board (opt 81)", "1111 = installed"),
    (0x3FE6, "OBW/ADJ option", "2222 = enabled"),
    (0x3FE8, "gated sweep option", "3333 = enabled"),
    (0x3FEA, "serial I/O option", "4444 = enabled"),
    (0x3FEC, "preselector option", "5555 = enabled"),
    (0x3FEE, "new synthesizer", "6666 = present"),
    (0x3FF0, "printer option", "7777 = enabled"),
    (0x3FF2, "multi-marker option", "8888 = enabled"),
];

pub mod status {
    pub const UNCAL: u8 = 0x01;
    pub const CAL_DONE: u8 = 0x02;
    pub const SWEEP_DONE: u8 = 0x04;
    pub const SYNTAX_ERROR: u8 = 0x20;
}

/// Allow only the read form of the firmware memory monitor ($RM...). $W... writes memory and could
/// corrupt the calibration. The instrument ignores spaces, so check with them stripped.
fn check_safe(s: &str) -> Res<()> {
    let norm: String = s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_uppercase();
    if norm.match_indices('$').any(|(i, _)| !norm[i..].starts_with("$RM")) {
        return Err(format!("memory write / unknown $ command blocked by driver: {s}"));
    }
    Ok(())
}

/// Decode a 16 KiB EEPROM image: identity/option words and checksum check.
pub fn eeprom_report(data: &[u8]) -> Map<String, Value> {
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

/// Parse "00000029.997E+6", "CF  0000001.3E+9" or "-00022.27E+0".
fn parse_num(s: &str) -> Res<f64> {
    let mut t = s.trim();
    if t.starts_with(|c: char| c.is_ascii_alphabetic()) {
        if let Some((_, rest)) = t.split_once(' ') {
            t = rest; // strip a header if one slipped through
        }
    }
    let t = t.replace(' ', "");
    if t.is_empty() {
        return Err("no reply from the analyzer".into());
    }
    t.parse().map_err(|_| format!("unexpected reply from the analyzer: {s:?}"))
}

/// Fixed-point text without trailing zeros (the analyzer accepts no exponents).
pub fn plain(x: f64, digits: usize) -> String {
    let s = format!("{x:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s.is_empty() || s == "-0" { "0".into() } else { s.into() }
}

pub fn freq_code(hz: f64) -> String {
    for (div, unit) in [(1e9, "GZ"), (1e6, "MZ"), (1e3, "KZ")] {
        if hz.abs() >= div {
            return plain(hz / div, 9) + unit;
        }
    }
    plain(hz, 9) + "HZ"
}

fn time_code(s: f64) -> String {
    if s >= 1.0 {
        plain(s, 9) + "SC"
    } else if s >= 1e-3 {
        plain(s * 1e3, 9) + "MS"
    } else {
        plain(s * 1e6, 9) + "US"
    }
}

fn level_code(db: f64) -> String {
    plain(db, 3) + "DB"
}

/// A setting that is either a number or left to the analyzer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val {
    Auto,
    Full,
    Num(f64),
}

impl Val {
    fn or_auto(auto: bool, v: f64) -> Self {
        if auto { Val::Auto } else { Val::Num(v) }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub center: f64,
    pub span: f64,
    pub span_mode: &'static str,
    pub start: f64,
    pub stop: f64,
    pub reference: f64,
    pub dbdiv: Option<f64>,
    pub unit: &'static str,
    pub rbw: f64,
    pub vbw: f64,
    pub sweep: f64,
    pub att: f64,
    pub rbw_auto: bool,
    pub vbw_auto: bool,
    pub sweep_auto: bool,
    pub att_auto: bool,
    pub detector: &'static str,
    pub trigger: &'static str,
    pub cal: bool,
}

impl Settings {
    pub fn to_json(&self) -> Map<String, Value> {
        let v = json!({
            "center": self.center, "span": self.span, "span_mode": self.span_mode, "start": self.start, "stop": self.stop,
            "ref": self.reference, "dbdiv": self.dbdiv, "unit": self.unit,
            "rbw": self.rbw, "vbw": self.vbw, "sweep": self.sweep, "att": self.att,
            "rbw_auto": self.rbw_auto, "vbw_auto": self.vbw_auto,
            "sweep_auto": self.sweep_auto, "att_auto": self.att_auto,
            "detector": self.detector, "trigger": self.trigger, "cal": self.cal,
        });
        match v {
            Value::Object(m) => m,
            _ => unreachable!(),
        }
    }
}

/// What is needed to convert trace counts to levels.
#[derive(Clone, PartialEq, Debug)]
pub struct Scale {
    pub start: f64,
    pub stop: f64,
    pub reference: f64,
    pub dbdiv: Option<f64>,
    pub ndiv: f64,
    pub unit: &'static str,
}

impl Scale {
    pub fn levels(&self, counts: &[u16]) -> Vec<f64> {
        let k = self.dbdiv.unwrap_or(10.0) * self.ndiv / TOP;
        counts.iter().map(|&c| self.reference + (f64::from(c) - TOP) * k).collect()
    }

    pub fn freqs(&self) -> Vec<f64> {
        let step = (self.stop - self.start) / (POINTS - 1) as f64;
        (0..POINTS).map(|i| self.start + i as f64 * step).collect()
    }
}

/// One look at the screen.
pub struct Look {
    pub scale: Scale,
    pub counts: Vec<u16>,
    /// False while the trace may still hold points from before the scale changed.
    pub fresh: bool,
}

/// How long a change takes to reach every point of the trace. The analyzer doesn't restart its sweep
/// when a setting changes, so old points stay for up to one more sweep (measured: 3.4 s at a 3 s
/// sweep, 0.5 s at 0.3 s). Read on the new scale they mean nothing.
pub fn settle_time(sweep: f64) -> Duration {
    Duration::try_from_secs_f64(1.25 * sweep + 0.4).unwrap_or(Duration::ZERO)
}

/// Since when `look` has seen this scale, and whether the trace has caught up with it.
struct Steady {
    scale: Scale,
    since: Instant,
    fresh: bool,
}

pub struct R3361 {
    bus: Box<dyn Bus>,
    addr: u8,
    steady: Option<Steady>,
    /// Nothing was sent since a complete single sweep, so the trace is entirely from the present settings.
    swept: bool,
    /// All status bits seen during the last `single_sweep`.
    pub last_status: u8,
    /// Everything sent and received, labelled with `source`.
    pub console: Arc<Console>,
    pub source: Source,
}

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}

fn lookup(table: &[&'static str], i: i64) -> &'static str {
    usize::try_from(i).ok().and_then(|i| table.get(i)).copied().unwrap_or("?")
}

impl R3361 {
    pub fn new(bus: Box<dyn Bus>, addr: u8) -> Res<Self> {
        let mut sa = Self { bus, addr, steady: None, swept: false, last_status: 0, console: Arc::default(), source: Source::App };
        sa.init_replies()?;
        Ok(sa)
    }

    fn init_replies(&mut self) -> Res<()> {
        self.cmd("DL4")?; // LF + EOI terminates every reply (default DL3 has no EOI)
        ms(50);
        self.cmd("HD0")?; // no headers on replies
        ms(50);
        Ok(())
    }

    pub fn port_name(&self) -> String {
        self.bus.name()
    }

    // --- raw access ---
    pub fn cmd(&mut self, s: &str) -> Res<()> {
        self.swept = false;
        self.logged(s, |sa| {
            check_safe(s)?;
            sa.bus.addr(sa.addr)?;
            sa.bus.write(s)
        }, |()| None)
    }

    /// Do some I/O and record it for the terminal window.
    fn logged<T>(&mut self, tx: &str, io: impl FnOnce(&mut Self) -> Res<T>, show: impl FnOnce(&T) -> Option<String>) -> Res<T> {
        let t = Instant::now();
        let res = io(self);
        let rx = res.as_ref().map(show).map_err(String::as_str);
        self.console.log(self.source, tx, rx, t.elapsed());
        res
    }

    pub fn ask(&mut self, s: &str) -> Res<String> {
        self.logged(s, |sa| {
            check_safe(s)?;
            sa.bus.addr(sa.addr)?;
            sa.bus.query(s)
        }, |r| Some(r.clone()))
    }

    pub fn num(&mut self, s: &str) -> Res<f64> {
        parse_num(&self.ask(s)?).map_err(|e| format!("{s}: {e}"))
    }

    pub fn int(&mut self, s: &str) -> Res<i64> {
        Ok(self.num(s)?.round() as i64)
    }

    fn flag(&mut self, s: &str) -> Res<bool> {
        Ok(self.int(s)? == 1)
    }

    pub fn local(&mut self) -> Res<()> {
        self.logged("++loc", |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.local()
        }, |()| None)
    }

    /// Serial poll. Reading the status byte clears it.
    pub fn status(&mut self) -> Res<Option<u8>> {
        self.logged("++spoll", |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.spoll()
        }, |st| Some(st.map_or(String::new(), |b| b.to_string())))
    }

    // --- identity / state ---
    pub fn model(&mut self) -> Res<String> {
        let m = self.ask("TYP?")?;
        if m.is_empty() {
            return Err(format!(
                "the analyzer isn't answering at GPIB address {}. Check that it has finished booting and the address is right",
                self.addr
            ));
        }
        Ok(m)
    }

    fn dbdiv(&mut self) -> Res<Option<f64>> {
        let i = self.int("DD?")?;
        Ok(usize::try_from(i).ok().and_then(|i| DB_PER_DIV.get(i)).copied())
    }

    pub fn settings(&mut self) -> Res<Settings> {
        Ok(Settings {
            center: self.num("CF?")?,
            span: self.num("SP?")?,
            span_mode: lookup(&SPAN_MODES.map(|m| m.0), self.int("SPM?")?),
            start: self.num("FA?")?,
            stop: self.num("FB?")?,
            reference: self.num("RL?")?,
            dbdiv: self.dbdiv()?,
            unit: lookup(&UNITS, self.int("UN?")?),
            rbw: self.num("RB?")?,
            vbw: self.num("VB?")?,
            sweep: self.num("SW?")?,
            att: self.num("AT?")?,
            rbw_auto: self.flag("BA?")?,
            vbw_auto: self.flag("VA?")?,
            sweep_auto: self.flag("AS?")?,
            att_auto: self.flag("AA?")?,
            detector: lookup(&DETECTORS.map(|d| d.0), self.int("DM?")?),
            trigger: lookup(&TRIGGERS, self.int("TM?")?),
            cal: self.flag("CL?")?,
        })
    }

    /// One setting by the name it has in `Settings`, or `marker`: its frequency, 0 if it's off.
    /// The analyzer locks its keys while it's being talked to. This takes a few ms, so they keep
    /// working even if it's called often, and it doesn't disturb a half-typed number.
    pub fn glance(&mut self, name: &str) -> Res<Value> {
        let code = match name {
            "center" => "CF?",
            "span" => "SP?",
            "span_mode" => "SPM?",
            "ref" => "RL?",
            "dbdiv" => "DD?",
            "rbw" => "RB?",
            "rbw_auto" => "BA?",
            "att" => "AT?",
            "marker" => "MF?",
            _ => return Err(format!("unknown setting {name}")),
        };
        let v = parse_num(&self.logged(code, |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.query_and_release(code)
        }, |r| Some(r.clone()))?)?;
        Ok(match name {
            "span_mode" => json!(lookup(&SPAN_MODES.map(|m| m.0), v as i64)),
            "dbdiv" => json!(DB_PER_DIV.get(v as usize)),
            "rbw_auto" => json!(v == 1.0),
            _ => json!(v),
        })
    }

    /// Put back what `settings()` returned.
    pub fn restore(&mut self, s: &Settings) -> Res<()> {
        self.cmd("LS")?;
        self.set("center", Val::Num(s.center))?;
        if s.span > 0.0 {
            self.set("span", Val::Num(s.span))?;
        }
        if let Some((_, code)) = SPAN_MODES.iter().find(|m| m.0 == s.span_mode && m.0 != "linear") {
            self.cmd(code)?;
        }
        self.set("ref", Val::Num(s.reference))?;
        if let Some(d) = s.dbdiv {
            self.set("dbdiv", Val::Num(d))?;
        }
        self.set("att", Val::or_auto(s.att_auto, s.att))?;
        self.set("rbw", Val::or_auto(s.rbw_auto, s.rbw))?;
        self.set("vbw", Val::or_auto(s.vbw_auto, s.vbw))?;
        self.set("sweep", Val::or_auto(s.sweep_auto, s.sweep))?;
        if s.detector != "?" {
            self.set_detector(s.detector)?;
        }
        self.cmd(if s.trigger == "single" { "SI" } else { "FR" })?;
        self.cal_signal(s.cal)
    }

    pub fn scale(&mut self) -> Res<Scale> {
        Ok(Scale {
            start: self.num("FA?")?,
            stop: self.num("FB?")?,
            reference: self.num("RL?")?,
            dbdiv: self.dbdiv()?,
            // DV?: 0 = 8 divisions, 1 = 12 (both 10 dB/div), 2 = 10 (every finer scale)
            ndiv: match self.int("DV?")? {
                0 => 8.0,
                1 => 12.0,
                _ => 10.0,
            },
            unit: lookup(&UNITS, self.int("UN?")?),
        })
    }

    // --- setters ---
    pub fn set(&mut self, name: &str, v: Val) -> Res<()> {
        let code = match (name, v) {
            ("span", Val::Full) => "FS".into(),
            ("rbw", Val::Auto) => "BA".into(),
            ("vbw", Val::Auto) => "VA".into(),
            ("sweep", Val::Auto) => "AS".into(),
            ("att", Val::Auto) => "AA".into(),
            (_, Val::Num(x)) if !x.is_finite() => return Err(format!("{name}: not a number")),
            ("center", Val::Num(x)) => "CF".to_string() + &freq_code(x),
            ("span", Val::Num(x)) => "SP".to_string() + &freq_code(x),
            ("start", Val::Num(x)) => "FA".to_string() + &freq_code(x),
            ("stop", Val::Num(x)) => "FB".to_string() + &freq_code(x),
            ("rbw", Val::Num(x)) => "RB".to_string() + &freq_code(x),
            ("vbw", Val::Num(x)) => "VB".to_string() + &freq_code(x),
            ("ref", Val::Num(x)) => "RE".to_string() + &level_code(x),
            ("dbdiv", Val::Num(x)) => "DD".to_string() + &level_code(x),
            ("att", Val::Num(x)) => "AT".to_string() + &level_code(x),
            ("sweep", Val::Num(x)) => "SW".to_string() + &time_code(x),
            _ => return Err(format!("can't set {name} to {v:?}")),
        };
        // Leave a span mode that would ignore this change.
        let ignored_in: &[&str] = match (name, v) {
            ("span", Val::Num(_)) => &["full", "log", "zero"],
            ("center" | "start" | "stop", _) => &["full"],
            _ => &[],
        };
        if !ignored_in.is_empty() && ignored_in.contains(&lookup(&SPAN_MODES.map(|m| m.0), self.int("SPM?")?)) {
            self.cmd("LS")?;
        }
        self.cmd(&code)
    }

    pub fn set_detector(&mut self, name: &str) -> Res<()> {
        let (_, code) = DETECTORS.iter().find(|d| d.0 == name).ok_or(format!("unknown detector {name}"))?;
        self.cmd(code)
    }

    pub fn preset(&mut self) -> Res<()> {
        self.cmd("IP")?;
        ms(1000);
        self.init_replies()
    }

    pub fn cal_signal(&mut self, on: bool) -> Res<()> {
        self.cmd(if on { "CLN" } else { "CLF" })
    }

    /// Trigger one sweep and wait for the "sweep done" status bit. False on timeout.
    pub fn single_sweep(&mut self) -> Res<bool> {
        self.single_sweep_unless(|| false)
    }

    /// Like `single_sweep`, but gives up (returning false) as soon as `cancelled()` is true.
    pub fn single_sweep_unless(&mut self, cancelled: impl Fn() -> bool) -> Res<bool> {
        let sweep = self.num("SW?")?;
        self.last_status = 0;
        self.cmd("SI")?;
        self.cmd("S2")?;
        self.status()?; // clears stale bits, and returns once all earlier commands are done
        self.cmd("SR")?;
        let end = Instant::now() + Duration::from_secs_f64((sweep * 1.5 + 3.0).clamp(3.0, 3600.0));
        while Instant::now() < end && !cancelled() {
            if let Some(st) = self.status()? {
                self.last_status |= st; // keep UNCAL etc. seen during the sweep
                if st & status::SWEEP_DONE != 0 {
                    self.swept = true;
                    return Ok(true);
                }
            }
            ms(50);
        }
        Ok(false)
    }

    // --- trace / markers ---
    pub fn trace_counts(&mut self, which: &str) -> Res<Vec<u16>> {
        let code = match which {
            "A" | "a" => "TBA?",
            "B" | "b" => "TBB?",
            _ => return Err(format!("unknown trace {which}")),
        };
        let raw = self.logged(code, |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.write(code)?;
            sa.bus.read_raw(2 * POINTS)
        }, |raw| Some(format!("[{} bytes of trace data]", raw.len())))?;
        if raw.len() < 2 * POINTS {
            return Err(format!("short trace read: {} bytes", raw.len()));
        }
        Ok(raw[..2 * POINTS].as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect())
    }

    /// Read a trace with its scale while the analyzer keeps sweeping, for the live view.
    pub fn look(&mut self, which: &str) -> Res<Look> {
        let scale = self.scale()?;
        let at = Instant::now();
        let counts = self.trace_counts(which)?;
        let (since, mut fresh) = match &self.steady {
            Some(s) if s.scale == scale => (s.since, s.fresh),
            _ => (at, false),
        };
        fresh = fresh || self.swept || at - since >= settle_time(self.num("SW?")?);
        self.steady = Some(Steady { scale: scale.clone(), since, fresh });
        Ok(Look { scale, counts, fresh })
    }

    /// Frequencies and levels of a trace.
    pub fn trace_levels(&mut self, which: &str) -> Res<(Vec<f64>, Vec<f64>)> {
        let sc = self.scale()?;
        let counts = self.trace_counts(which)?;
        Ok((sc.freqs(), sc.levels(&counts)))
    }

    /// Peak search, then the marker's frequency and level.
    pub fn peak(&mut self) -> Res<(f64, f64)> {
        self.cmd("PS")?;
        ms(100);
        let r = self.ask("MFL?")?;
        let (f, l) = r.split_once(',').ok_or(format!("unexpected marker reply: {r:?}"))?;
        Ok((parse_num(f)?, parse_num(l)?))
    }

    // --- memory (read only) ---
    pub fn read_long(&mut self, addr: u32) -> Res<u32> {
        let r = self.ask(&format!("$RMLH{addr:X}"))?;
        if r.is_empty() || r.len() > 8 || !r.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("bad memory read reply at 0x{addr:06X}: {r:?}"));
        }
        u32::from_str_radix(&r, 16).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(freq_code(1.3e9), "1.3GZ");
        assert_eq!(freq_code(906.875e6), "906.875MZ");
        assert_eq!(freq_code(100e3), "100KZ");
        assert_eq!(freq_code(300.0), "300HZ");
        assert_eq!(freq_code(0.0), "0HZ");
        assert_eq!(level_code(-20.0), "-20DB");
        assert_eq!(level_code(0.1), "0.1DB");
        assert_eq!(time_code(0.05), "50MS");
        assert_eq!(time_code(20.0), "20SC");
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_num("00000029.997E+6").unwrap(), 29.997e6);
        assert_eq!(parse_num("CF  0000001.3E+9").unwrap(), 1.3e9);
        assert_eq!(parse_num("-00022.27E+0").unwrap(), -22.27);
        assert!(parse_num("").is_err());
    }

    #[test]
    fn only_memory_reads_are_allowed() {
        for ok in ["CF30MZ", "$RMLH1A0000", "$ rm w H1A3FE2"] {
            assert!(check_safe(ok).is_ok(), "{ok}");
        }
        for bad in ["$WMWH1A0000", "$ W", "$S", "$", "$RMLH0;$WMLH0", "$\nWM", "$\x00WM", "CF1GZ$w"] {
            assert!(check_safe(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn levels_follow_the_division_count() {
        let mut sc = Scale { start: 0.0, stop: 700.0, reference: 0.0, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" };
        assert_eq!(sc.levels(&[400, 350, 0]), [0.0, -10.0, -80.0]);
        (sc.dbdiv, sc.ndiv, sc.reference) = (Some(1.0), 10.0, -4.0);
        assert_eq!(sc.levels(&[400, 360]), [-4.0, -5.0]);
        assert_eq!(sc.freqs()[700], 700.0);
    }

    #[test]
    fn old_points_get_time_to_go() {
        // measured on an R3361A: the last read that still had old points started this long after the change
        for (sweep, last) in [(0.05, 0.05), (0.3, 0.49), (1.0, 0.97), (3.0, 3.41)] {
            assert!(settle_time(sweep).as_secs_f64() > last, "{sweep} s sweep");
        }
        assert_eq!(settle_time(f64::NAN), Duration::ZERO);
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
