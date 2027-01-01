//! Advantest R3261/R3361 driver. Command set from the operating manual, chapter 7 (verified on an R3361A).
use crate::console::{Console, Source};
use crate::prologix::{Bus, Res};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub mod apps;
mod turbo;
pub use turbo::APP_OPEN;

pub const POINTS: usize = 701;
/// Trace count of the top graticule line (= reference level). 400 counts always span the screen height.
pub const TOP: f64 = 400.0;

const DB_PER_DIV: [f64; 7] = [10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1];
pub const UNITS: [&str; 7] = ["dBm", "dBmV", "dBuV", "dBuV emf", "dBpW", "dB", "V"];
/// The codes for the first ones. Volts have scales of their own, and dB is only for the difference to a stored trace.
const UNIT_CODES: [&str; 5] = ["UB", "UM", "UU", "UE", "UW"];
pub const DETECTORS: [(&str, &str); 4] = [("normal", "DTN"), ("posi", "DTP"), ("nega", "DTG"), ("sample", "DTS")];

/// How long to wait before an analyzer that doesn't answer is told its reply format once more.
const REMIND: Duration = Duration::from_secs(10);

/// The highest frequency a model goes to.
pub fn max_hz(model: &str) -> f64 {
    if model.ends_with('D') { 3.6e9 } else { 2.6e9 }
}

/// Bandwidths of the filters for measuring interference, in Hz.
const QUASI_PEAK: [f64; 3] = [200.0, 9e3, 120e3];
/// SPM? reply -> name and the code that selects it. Only LINEAR accepts every frequency change; the
/// analyzer silently ignores CF/SP/FA/FB in FULL and SP in LOG and ZERO.
const SPAN_MODES: [(&str, &str); 4] = [("linear", "LS"), ("full", "FS"), ("log", "LG"), ("zero", "ZS")];
const TRIGGERS: [(&str, &str); 6] = [("free run", "FR"), ("line", "LI"), ("video", "VI"), ("TV", "TV"), ("ext", "EX"), ("single", "SI")];

pub mod status {
    pub const UNCAL: u8 = 0x01;
    pub const CAL_DONE: u8 = 0x02;
    pub const SWEEP_DONE: u8 = 0x04;
    pub const SYNTAX_ERROR: u8 = 0x20;
}

/// Allow only the read form of the firmware memory monitor ($RM...). $W... writes memory and could
/// corrupt the calibration, and so does FCS: it isn't in the manual, and writes a new checksum to the
/// calibration EEPROM. The instrument ignores spaces after a $, so check with them stripped.
fn check_safe(s: &str) -> Res<()> {
    let norm: String = s.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_uppercase();
    if norm.match_indices('$').any(|(i, _)| !norm[i..].starts_with("$RM")) {
        return Err(format!("memory write / unknown $ command blocked by driver: {s}"));
    }
    if outside_title(s).contains("FCS") {
        return Err("FCS writes to the calibration memory, so it isn't sent. If you mean two commands that only look like it together, put a space between them".into());
    }
    Ok(())
}

/// The line in capitals without the title that's in it: a title may say anything.
fn outside_title(line: &str) -> String {
    let line = line.to_uppercase();
    let Some((before, title)) = line.split_once("LON/") else { return line };
    format!("{before} {}", title.split_once('/').map_or("", |t| t.1))
}

/// All of these open the analyzer's own list of saved settings. If its settings memory was never set up after the backup
/// battery had run empty, the firmware crashes while it draws that list: the names in it have no end. The analyzer starts
/// again, and the whole GPIB cable stands still. That happened with `RC` alone, and with `RF RC 9 CF`. `channels` checks the
/// names first, and only it can send these codes, except for `RF` and `RN`: they write to the EEPROM as well.
fn check_no_list(line: &str) -> Res<()> {
    // these three are the only other commands with such letters
    let opens_it = |word: &str| !matches!(word, "CRF" | "CRN" | "RFCT") && ["RC", "RF", "RN"].iter().any(|code| word.contains(code));
    if outside_title(line).split(|c: char| !c.is_ascii_alphabetic()).any(opens_it) {
        return Err("RC, RF and RN (RECALL) and SHRC (SAVE) open the analyzer's own list of saved settings. That can crash it, and then only switching it off and on helps. RECALL and SAVE on the control page's front panel check the analyzer's memory first. If you mean two commands that only look like one of these together, put a space between them".into());
    }
    Ok(())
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

pub fn time_code(s: f64) -> String {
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

/// A text that the analyzer can take: it writes capitals, and in a command, a few characters would mean something else.
pub fn sendable(text: &str, letters: usize) -> String {
    let text: String = text.to_uppercase().chars().map(|c| if c.is_ascii_graphic() && !"/?$".contains(c) { c } else { ' ' }).take(letters).collect();
    text.trim_end().into()
}

/// Puts a text in the top line of the screen, or none.
pub fn label_code(text: &str) -> String {
    let text = sendable(text, 49);
    if text.is_empty() { "LOF".into() } else { format!("LON/{text}/") }
}

/// A level in the unit the analyzer uses now.
pub fn level_in(unit: &str, level: f64) -> String {
    if unit == "V" { plain(level * 1e3, 6) + "MV" } else { level_code(level) }
}

/// How much higher the number for a level is in this unit than in dBm, at 50 Ω. None for volts.
pub fn above_dbm(unit: &str) -> Option<f64> {
    match unit {
        "dBm" => Some(0.0),
        "dBmV" => Some(47.0),
        "dBuV" => Some(107.0),
        "dBuV emf" => Some(113.0),
        "dBpW" => Some(90.0),
        _ => None,
    }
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

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub model: String,
    pub center: f64,
    pub span: f64,
    pub span_mode: &'static str,
    pub start: f64,
    pub stop: f64,
    pub reference: f64,
    pub dbdiv: Option<f64>,
    pub ndiv: f64,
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
    /// The tracking generator's level in dBm and whether it's on. Only the R3361 models have one.
    pub generator: Option<(f64, bool)>,
}

impl Settings {
    pub fn to_json(&self) -> Map<String, Value> {
        let v = json!({
            "model": self.model, "center": self.center, "span": self.span, "span_mode": self.span_mode, "start": self.start, "stop": self.stop,
            "ref": self.reference, "dbdiv": self.dbdiv, "ndiv": self.ndiv, "unit": self.unit,
            "rbw": self.rbw, "vbw": self.vbw, "sweep": self.sweep, "att": self.att,
            "rbw_auto": self.rbw_auto, "vbw_auto": self.vbw_auto,
            "sweep_auto": self.sweep_auto, "att_auto": self.att_auto,
            "detector": self.detector, "trigger": self.trigger, "cal": self.cal,
        });
        let Value::Object(mut m) = v else { unreachable!() };
        if let Some((level, on)) = self.generator {
            m.insert("tg".into(), json!(level));
            m.insert("tg_on".into(), json!(on));
        }
        m
    }

    pub fn from_json(v: &Value) -> Res<Self> {
        let number = |k: &str| v[k].as_f64().filter(|x| x.abs() < 1e12).ok_or(format!("\"{k}\" isn't a number"));
        let yes = |k: &str| v[k] == true;
        // "?" stands for something this program doesn't know, and is left alone
        let one_of = |k: &str, all: &[&'static str]| all.iter().chain(&["?"]).find(|x| v[k] == **x).copied().ok_or(format!("\"{k}\" is {}", v[k]));
        Ok(Self {
            model: v["model"].as_str().unwrap_or("?").into(),
            center: number("center")?,
            span: number("span")?,
            span_mode: one_of("span_mode", &SPAN_MODES.map(|m| m.0))?,
            start: number("start")?,
            stop: number("stop")?,
            reference: number("ref")?,
            dbdiv: v["dbdiv"].as_f64().filter(|d| DB_PER_DIV.contains(d)),
            ndiv: number("ndiv")?,
            unit: one_of("unit", &UNITS)?,
            rbw: number("rbw")?,
            vbw: number("vbw")?,
            sweep: number("sweep")?,
            att: number("att")?,
            rbw_auto: yes("rbw_auto"),
            vbw_auto: yes("vbw_auto"),
            sweep_auto: yes("sweep_auto"),
            att_auto: yes("att_auto"),
            detector: one_of("detector", &DETECTORS.map(|d| d.0))?,
            trigger: one_of("trigger", &TRIGGERS.map(|t| t.0))?,
            cal: yes("cal"),
            generator: v["tg"].as_f64().map(|level| (level, yes("tg_on"))),
        })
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
    pub fn level(&self, count: f64) -> f64 {
        self.reference + (count - TOP) * (self.dbdiv.unwrap_or(10.0) * self.ndiv / TOP)
    }

    /// From this level on, something runs off the top of the screen: however strong it is, the analyzer reads at most 0.4 to 10 dB
    /// above the top line, depending on the scale.
    pub fn off_top(&self) -> f64 {
        self.level(TOP + 5.0).max(self.reference + 0.3)
    }

    /// The same, but for the digits that the analyzer leaves out in its answers.
    pub fn alike(&self, other: &Self) -> bool {
        let hz = 0.004 * (self.stop - self.start).max(1e-6 * self.start).max(1.0);
        let level = if self.unit == "V" { 0.002 * self.reference } else { 0.06 };
        (self.start - other.start).abs() <= hz && (self.stop - other.stop).abs() <= hz && (self.reference - other.reference).abs() <= level
            && (self.dbdiv, self.ndiv, self.unit) == (other.dbdiv, other.ndiv, other.unit)
    }

    pub fn levels(&self, counts: &[u16]) -> Vec<f64> {
        counts.iter().map(|&c| self.level(f64::from(c))).collect()
    }

    pub fn freqs(&self) -> Vec<f64> {
        let step = (self.stop - self.start) / (POINTS - 1) as f64;
        (0..POINTS).map(|i| self.start + i as f64 * step).collect()
    }
}

/// Settings that belong to a record of a trace, although its numbers can be read without them.
#[derive(Clone, PartialEq, Debug)]
pub struct Details {
    pub rbw: f64,
    pub vbw: f64,
    pub sweep: f64,
    pub att: f64,
    pub detector: &'static str,
}

impl Details {
    /// The same, but for the digits that the analyzer leaves out in its answers.
    pub fn alike(&self, other: &Self) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() <= 0.01 * a.abs();
        same(self.rbw, other.rbw) && same(self.vbw, other.vbw) && same(self.sweep, other.sweep) && same(self.att, other.att) && self.detector == other.detector
    }
}

/// One look at the screen.
pub struct Look {
    pub scale: Scale,
    pub counts: Vec<u16>,
    /// The same more exactly. Only Turbo knows that.
    fine: Option<Vec<f64>>,
    /// If they came with the trace.
    pub details: Option<Details>,
    /// False while the trace may still hold points from before the last change.
    pub fresh: bool,
    /// There was time for a whole sweep since the last look that was both this and fresh. With a slow
    /// sweep, most looks show the same one, a little further on.
    pub whole: bool,
    /// It's certain that this is a sweep of its own, even if it looks like the last one: after `single_sweep`, and with Turbo.
    pub done: bool,
    /// Which sweep it is, counted in the analyzer up to 255 and on from 0. So it shows if some were missed. Only Turbo knows that.
    pub number: Option<u8>,
}

impl Look {
    pub fn levels(&self) -> Vec<f64> {
        // the smallest step is 0.0003 dB, at 0.1 dB per division
        let short = |l: f64| (l * 1e4).round() / 1e4;
        self.fine.as_ref().map_or_else(|| self.scale.levels(&self.counts), |f| f.iter().map(|c| short(self.scale.level(*c))).collect())
    }
}

/// How long the analyzer must be left alone until every point of the trace is right, from its first answer
/// after a change. It first makes a sweep with the wrong frequencies (measured on an R3361A).
pub fn settle_time(sweep: f64) -> Duration {
    Duration::try_from_secs_f64(0.8 + 2.2 * sweep).unwrap_or(Duration::ZERO)
}

/// Time the analyzer needs from one sweep to the next, in seconds.
const BREAK: f64 = 0.05;

/// Commands that don't change what the trace shows: they choose a function, a menu or a marker, or make sound.
/// `FR` is not one of them: the first sweep after a single one starts with wrong frequencies too.
const HARMLESS: [&str; 42] = [
    "SI", "S2", "SR", "DL4", "HD0", "GN", "GF", "SON", "SOF", "SAM", "SFM", "VX", "VD", "VN", "CF", "CS", "CA", "SP", "FA", "FB", "CO", "RE", "ME",
    "TA", "TB", "UR", "RB", "VB", "SW", "AT", "DD", "MO", "MN", "MK", "MT", "MG", "PS", "NXP", "NXR", "NXL", "MIS", "NMM",
];
/// Codes that search, measure, store or freeze the trace as it is at that moment.
const USES_THE_TRACE: [&str; 20] = [
    "PS", "NXP", "NXR", "NXL", "NXM", "NMM", "MIS", "MR", "XDB", "XDL", "XDR", "OBW", "ADJ", "ADG", "AV", "BV", "AI", "BI", "AR", "BR",
];
/// The step keys and the knob, coarse and fine.
pub const STEPS: [&str; 6] = ["UP", "DN", "CU", "CD", "FU", "FD"];

fn harmless(line: &str) -> bool {
    let mut marker = false; // the steps move the marker, not the picture
    line.split(' ').all(|w| {
        marker = w.starts_with("MN") || marker && STEPS.contains(&w);
        marker || HARMLESS.contains(&w)
    })
}

/// The analyzer does one thing at a time: while it answers, it doesn't sweep. Traces read back to back
/// consist of 99% old points. With a break of one sweep in between, they're new, and there are more of them.
pub struct R3361 {
    bus: Box<dyn Bus>,
    addr: u8,
    /// The scale of the last trace, until something is sent that could change it.
    scale: Option<Scale>,
    /// How long the analyzer was left alone since the last change. None once the trace has caught up with it.
    settling: Option<Duration>,
    idle_since: Instant,
    /// How long the analyzer was left alone since the last whole sweep that was read.
    swept: Duration,
    /// When they were read, until something is sent that could change them.
    details: Option<(Instant, Details)>,
    /// A command may still be keeping the analyzer busy: up to 0.7 s for a change of scale. It answers when it's done.
    busy: bool,
    /// The last trace, or the first change after it.
    waiting_since: Instant,
    /// Sweep time, when last asked for.
    pub sweep: f64,
    /// Whether it tells the text on its screen, once that's known.
    tells: Option<bool>,
    /// All status bits seen during the last `single_sweep`.
    pub last_status: u8,
    /// Everything sent and received, labelled with `source`.
    pub console: Arc<Console>,
    pub source: Source,
    /// Leave it out there for now.
    unseen: bool,
    /// An answer that means it didn't know the question.
    stale: Option<String>,
    /// When there was no answer, and the reply format was sent again.
    reminded: Option<Instant>,
    /// How often it was found to have started anew. Its working memory is empty then.
    pub starts: u32,
    /// It has just been switched on, so what was in its working memory isn't to be trusted, even if most of it is still there.
    forgets: bool,
    /// Its keys are to work whenever nothing else is going on.
    pub frees_keys: bool,
    /// Whether a look at the trace ends with `APP_OPEN` if someone has opened an app at the analyzer. Otherwise, it closes the app.
    pub steps_aside: bool,
    /// They're locked, because something was sent or read since they were freed last.
    locked: bool,
    /// The input protection doesn't want the attenuator below this.
    pub least_att: f64,
    turbo: turbo::Turbo,
}

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}

pub fn lookup(table: &[&'static str], i: i64) -> &'static str {
    usize::try_from(i).ok().and_then(|i| table.get(i)).copied().unwrap_or("?")
}

/// Whether an answer begins with the question's name, such as "CF  0000001.3000E+9".
fn has_header(question: &str, answer: &str) -> bool {
    let name = question.trim().trim_end_matches('?');
    !name.is_empty() && answer.trim_start().strip_prefix(name).is_some_and(|rest| rest.starts_with(' '))
}

/// The name for what `SPM?` answers.
pub fn span_mode(i: i64) -> &'static str {
    lookup(&SPAN_MODES.map(|m| m.0), i)
}

impl R3361 {
    pub fn new(bus: Box<dyn Bus>, addr: u8) -> Res<Self> {
        let now = Instant::now();
        let mut sa = Self {
            bus, addr, scale: None, settling: None, idle_since: now, swept: Duration::ZERO, details: None, busy: false, waiting_since: now, sweep: 0.0,
            tells: None, last_status: 0, console: Arc::default(), source: Source::App, unseen: false, stale: None, reminded: None, starts: 0, forgets: false, frees_keys: false, steps_aside: false, locked: false, least_att: 0.0, turbo: turbo::Turbo::default(),
        };
        sa.init_replies()?;
        Ok(sa)
    }

    /// It has been switched off and on: it's back in its slow reply format, and its settings are new.
    fn restarted(&mut self) -> Res<()> {
        self.init_replies()?;
        self.starts += 1;
        (self.scale, self.details, self.settling, self.busy) = (None, None, Some(Duration::ZERO), true);
        self.turbo_forgotten();
        Ok(())
    }

    fn init_replies(&mut self) -> Res<()> {
        self.cmd("DL4")?; // LF + EOI terminates every reply (default DL3 has no EOI)
        ms(50);
        // Only switching on brings the headers back. PRESET and IP don't. So see that before they're gone: the first answers after it has started can be
        // cut short. `ask_showing` finds the headers later then
        let answer = self.ask_once("CF?", String::clone).unwrap_or_default();
        let on = has_header("CF?", &answer);
        self.forgets |= on;
        if on || answer.contains('E') {
            self.cmd("HD0")?; // no headers on replies
            ms(50);
        }
        Ok(())
    }

    pub fn port_name(&self) -> String {
        self.bus.name()
    }

    /// How long an answer takes that the adapter knows by itself, in ms. If that's more than 10, its driver holds answers back.
    pub fn delay(&self) -> f64 {
        self.bus.delay().as_secs_f64() * 1000.0
    }

    pub fn addr(&self) -> u8 {
        self.addr
    }

    // --- raw access ---
    pub fn cmd(&mut self, s: &str) -> Res<()> {
        self.send(s, check_no_list)
    }

    /// For lines that open the analyzer's list of saved settings, and close it. Only for `channels`, which checks first
    /// whether that's safe.
    pub fn cmd_with_list(&mut self, s: &str) -> Res<()> {
        self.send(s, |_| Ok(()))
    }

    fn send(&mut self, s: &str, check: impl FnOnce(&str) -> Res<()>) -> Res<()> {
        self.turbo.settings_change();
        let harmless = harmless(s);
        if !harmless && self.scale.take().is_some() {
            self.waiting_since = Instant::now();
        }
        let sent = self.logged(s, |sa| {
            check_safe(s)?;
            check(s)?;
            sa.bus.addr(sa.addr)?;
            sa.bus.write(s)
        }, |()| None);
        if !harmless {
            (self.settling, self.busy, self.details) = (Some(Duration::ZERO), true, None);
        }
        sent
    }

    /// Do some I/O and record it for the terminal window.
    fn logged<T>(&mut self, tx: &str, io: impl FnOnce(&mut Self) -> Res<T>, show: impl FnOnce(&T) -> Option<String>) -> Res<T> {
        let t = Instant::now();
        let idle = t - self.idle_since;
        self.swept = self.swept.saturating_add(idle);
        if let Some(rest) = &mut self.settling {
            *rest += idle;
        }
        self.locked |= tx != "++loc";
        if !["++read eoi", "++loc"].contains(&tx) {
            self.turbo.interrupted();
        }
        let res = io(self);
        if self.bus.came_back() {
            // someone may have used the analyzer meanwhile
            (self.scale, self.details, self.settling, self.busy) = (None, None, Some(Duration::ZERO), true);
            self.turbo.came_back();
            self.console.log(self.source, "(The adapter is back)", Ok(None), Duration::ZERO);
        }
        self.idle_since = Instant::now();
        if !self.unseen {
            let rx = res.as_ref().map(show).map_err(String::as_str);
            self.console.log(self.source, tx, rx, t.elapsed());
        }
        res
    }

    pub fn ask(&mut self, s: &str) -> Res<String> {
        self.ask_showing(s, Clone::clone)
    }

    /// A question that someone typed. One that the analyzer doesn't know gets its last answer again. So it's asked something else
    /// first, with an answer that nothing else has: how its firmware begins.
    pub fn ask_typed(&mut self, s: &str) -> Res<String> {
        if s.contains('$') {
            return self.ask(s);
        }
        self.unseen = true;
        let before = self.ask("$RMLH0");
        self.unseen = false;
        self.stale = before.ok().filter(|a| a.len() == 8);
        let answer = self.ask(s);
        self.stale = None;
        answer
    }

    /// `show`: what the terminal says about the answer.
    fn ask_showing(&mut self, s: &str, show: impl Fn(&String) -> String) -> Res<String> {
        let mut answer = self.ask_once(s, &show);
        // DL4 ends answers without a carriage return, and HD0 takes their headers. One with either comes from an analyzer that has forgotten that
        if !s.starts_with('$') && answer.as_ref().is_ok_and(|a| a.ends_with('\r') || has_header(s, a)) {
            self.restarted()?;
            answer = self.ask_once(s, &show);
        }
        // Without DL4, an answer has no end mark, and with a BEIMING nothing of it arrives. If it's silent for another reason, don't
        // try that every time
        if answer.as_ref().is_ok_and(String::is_empty) && self.reminded.is_none_or(|at| at.elapsed() > REMIND) {
            self.reminded = Some(Instant::now());
            self.init_replies()?;
            answer = self.ask_once(s, &show);
            if answer.as_ref().is_ok_and(|a| !a.is_empty()) {
                self.restarted()?;
                answer = self.ask_once(s, &show);
            }
        }
        answer.map(|a| a.trim().to_string())
    }

    fn ask_once(&mut self, s: &str, show: impl Fn(&String) -> String) -> Res<String> {
        let answer = self.logged(s, |sa| {
            check_safe(s)?;
            check_no_list(s)?; // the analyzer carries out what it can't answer: SM? does the same as SM
            sa.bus.addr(sa.addr)?;
            let answer = sa.bus.query(s)?;
            if sa.stale.as_ref().is_some_and(|old| old == answer.trim()) {
                return Err("the analyzer doesn't know this question".into());
            }
            Ok(answer)
        }, |a| Some(show(&a.trim().to_string())));
        if std::mem::take(&mut self.busy) {
            self.settling = Some(Duration::ZERO);
        }
        answer
    }

    pub fn num(&mut self, s: &str) -> Res<f64> {
        parse_num(&self.ask(s)?).map_err(|e| format!("{s}: {e}"))
    }

    pub fn int(&mut self, s: &str) -> Res<i64> {
        Ok(self.num(s)?.round() as i64)
    }

    pub fn flag(&mut self, s: &str) -> Res<bool> {
        Ok(self.int(s)? == 1)
    }

    pub fn local(&mut self) -> Res<()> {
        self.locked = false;
        self.logged("++loc", |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.local()
        }, |()| None)
    }

    /// The same if they're locked and `frees_keys` is set.
    pub fn free_keys(&mut self) -> Res<()> {
        if self.frees_keys && self.locked { self.local() } else { Ok(()) }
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

    pub fn unit(&mut self) -> Res<&'static str> {
        Ok(lookup(&UNITS, self.int("UN?")?))
    }

    /// The tracking generator's level in dBm, and whether it's on. The analyzer tells the level in the unit of its screen.
    pub fn generator(&mut self, unit: &str) -> Res<(f64, bool)> {
        let level = self.num("TGL?")?;
        let dbm = if unit == "V" { 20.0 * level.log10() + 13.0 } else { level - above_dbm(unit).unwrap_or(0.0) };
        Ok((dbm.round(), self.flag("TG?")?))
    }

    fn dbdiv(&mut self) -> Res<Option<f64>> {
        let i = self.int("DD?")?;
        Ok(usize::try_from(i).ok().and_then(|i| DB_PER_DIV.get(i)).copied())
    }

    pub fn settings(&mut self) -> Res<Settings> {
        let model = self.model()?;
        self.details = None;
        let (details, unit) = (self.details()?, self.unit()?);
        let mut s = Settings {
            sweep: details.sweep,
            generator: None,
            model,
            center: self.num("CF?")?,
            span: self.num("SP?")?,
            span_mode: span_mode(self.int("SPM?")?),
            start: self.num("FA?")?,
            stop: self.num("FB?")?,
            reference: self.num("RL?")?,
            dbdiv: self.dbdiv()?,
            ndiv: self.divisions()?,
            unit,
            rbw: details.rbw,
            vbw: details.vbw,
            att: details.att,
            rbw_auto: false,
            vbw_auto: false,
            sweep_auto: false,
            att_auto: false,
            detector: details.detector,
            trigger: self.trigger()?,
            cal: false,
        };
        self.switches(&mut s)?;
        Ok(s)
    }

    /// Those that don't come with Turbo's pictures.
    fn switches(&mut self, s: &mut Settings) -> Res<()> {
        if s.model.starts_with("R3361") {
            s.generator = Some(self.generator(s.unit)?);
        }
        (s.rbw_auto, s.vbw_auto, s.sweep_auto, s.att_auto) = (self.flag("BA?")?, self.flag("VA?")?, self.flag("AS?")?, self.flag("AA?")?);
        s.cal = self.flag("CL?")?;
        Ok(())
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
            "span_mode" => json!(span_mode(v as i64)),
            "dbdiv" => json!(DB_PER_DIV.get(v as usize)),
            "rbw_auto" => json!(v == 1.0),
            _ => json!(v),
        })
    }

    /// Put back what `settings()` returned, except for the generator. There's no marker afterwards.
    pub fn restore(&mut self, s: &Settings) -> Res<()> {
        self.set_unit(s.unit)?;
        self.linear()?;
        self.set("center", Val::Num(s.center))?;
        if s.span > 0.0 || s.span_mode == "linear" {
            self.set("span", Val::Num(s.span))?;
        }
        if let Some((_, code)) = SPAN_MODES.iter().find(|m| m.0 == s.span_mode && m.0 != "linear") {
            self.cmd(code)?;
        }
        if let Some(d) = s.dbdiv.filter(|_| s.unit != "V") {
            self.set("dbdiv", Val::Num(d))?;
            if d == 10.0 {
                let twelve = s.ndiv == 12.0;
                self.ensure("DV?", f64::from(u8::from(twelve)), if twelve { "DV1" } else { "DV0" })?;
            }
        }
        // While the attenuator is set by hand, the reference level can't be higher than 10 dB below it. So it goes up first, and
        // down last
        if s.att > self.num("AT?")? {
            self.set("att", Val::Num(s.att))?;
        }
        self.set("ref", Val::Num(s.reference))?;
        self.set("att", Val::or_auto(s.att_auto, s.att))?;
        self.set("rbw", Val::or_auto(s.rbw_auto, s.rbw))?;
        self.set("vbw", Val::or_auto(s.vbw_auto, s.vbw))?;
        self.set("sweep", Val::or_auto(s.sweep_auto, s.sweep))?;
        if s.detector != "?" {
            self.set_detector(s.detector)?;
        }
        if let Some(i) = TRIGGERS.iter().position(|t| t.0 == s.trigger) {
            self.ensure("TM?", i as f64, TRIGGERS[i].1)?;
        }
        self.ensure("MN?", 0.0, "MO")?; // the sound and the peak search leave a marker behind
        self.cal_signal(s.cal)
    }

    pub fn set_unit(&mut self, unit: &str) -> Res<()> {
        let code = match UNITS.iter().position(|u| *u == unit) {
            Some(i) if i < UNIT_CODES.len() => UNIT_CODES[i],
            _ if unit == "V" => "LL1",
            _ => return Ok(()),
        };
        let now = self.unit()?;
        if now == unit {
            return Ok(());
        }
        if now == "V" {
            self.cmd("DD10DB")?; // the other units don't fit the scale for volts
        }
        self.cmd(code)
    }

    /// Whether the analyzer makes one sweep after the other, and shows them. Otherwise, it waits for something, or trace A is frozen.
    pub fn sweeps(&mut self) -> Res<bool> {
        Ok(matches!(self.trigger()?, "free run" | "line") && self.ask("TA?")?.starts_with('0'))
    }

    fn trigger(&mut self) -> Res<&'static str> {
        Ok(lookup(&TRIGGERS.map(|t| t.0), self.int("TM?")?))
    }

    /// 8 or 12 at 10 dB each, 10 at every finer scale.
    fn divisions(&mut self) -> Res<f64> {
        Ok(match self.int("DV?")? {
            0 => 8.0,
            1 => 12.0,
            _ => 10.0,
        })
    }

    pub fn scale(&mut self) -> Res<Scale> {
        Ok(Scale {
            start: self.num("FA?")?,
            stop: self.num("FB?")?,
            reference: self.num("RL?")?,
            dbdiv: self.dbdiv()?,
            ndiv: self.divisions()?,
            unit: self.unit()?,
        })
    }

    // --- setters ---
    /// Send `code` unless `query` already gives `want`: a question takes the analyzer 4 ms, but a setting
    /// takes it 50 to 700, even if nothing changes.
    pub fn ensure(&mut self, query: &str, want: f64, code: &str) -> Res<()> {
        if self.num(query)? == want { Ok(()) } else { self.cmd(code) }
    }

    pub fn linear(&mut self) -> Res<()> {
        self.ensure("SPM?", 0.0, "LS")
    }

    pub fn free_run(&mut self) -> Res<()> {
        self.ensure("TM?", 0.0, "FR")
    }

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
            ("ref", Val::Num(x)) => "RE".to_string() + &level_in(self.unit()?, x),
            ("dbdiv", Val::Num(x)) => "DD".to_string() + &level_code(x),
            ("att", Val::Num(x)) => "AT".to_string() + &level_code(x),
            ("sweep", Val::Num(x)) => "SW".to_string() + &time_code(x),
            ("tg", Val::Num(x)) if !(-50.0..=0.0).contains(&x) => return Err("the tracking generator goes from -50 to 0 dBm".into()),
            // it goes by the unit of the screen, and in volts it comes out wrong
            ("tg", Val::Num(x)) => "TGL".to_string() + &level_code(x.round() + above_dbm(self.unit()?).ok_or("the generator's level can't be set while the screen is in volts. Choose dBm first")?),
            _ => return Err(format!("can't set {name} to {v:?}")),
        };
        // Leave a span mode that would ignore this change.
        let ignored_in: &[&str] = match (name, v) {
            ("span", Val::Num(_)) => &["full", "log", "zero"],
            ("center" | "start" | "stop", _) => &["full"],
            _ => &[],
        };
        if !ignored_in.is_empty() && ignored_in.contains(&span_mode(self.int("SPM?")?)) {
            self.cmd("LS")?;
        }
        match (name, v) {
            // these stay, no matter what `BA` says, and after `QF` even `BA?` is wrong about them. So a usual filter comes first
            ("rbw", Val::Auto) if QUASI_PEAK.contains(&self.num("RB?")?) => self.cmd("RB30KZ BA"),
            (_, Val::Auto) => self.ensure(&format!("{code}?"), 1.0, &code),
            ("dbdiv", Val::Num(x)) if self.dbdiv()? == Some(x) => Ok(()),
            ("tg", _) if !self.flag("TG?")? => self.cmd(&(code + " TGF")), // TGL switches the generator on
            _ => self.cmd(&code),
        }
    }

    /// Press keys of the front panel. A search straight after a change would find what was there before, so
    /// it waits for the new trace. With slow sweeps no more than a second: then people know that it isn't done.
    pub fn press(&mut self, keys: &str) -> Res<()> {
        if keys.split(' ').any(|k| USES_THE_TRACE.contains(&k)) {
            sleep(self.settles_in().min(Duration::from_secs(1)));
        }
        self.cmd(keys)
    }

    pub fn set_detector(&mut self, name: &str) -> Res<()> {
        let i = DETECTORS.iter().position(|d| d.0 == name).ok_or(format!("unknown detector {name}"))?;
        self.ensure("DM?", i as f64, DETECTORS[i].1)
    }

    pub fn preset(&mut self) -> Res<()> {
        self.cmd("IP")?;
        ms(1000);
        self.init_replies()
    }

    pub fn has_generator(&mut self) -> Res<bool> {
        Ok(self.model()?.starts_with("R3361"))
    }

    pub fn generator_on(&mut self, on: bool) -> Res<()> {
        self.cmd(if on { "TG" } else { "TGF" })
    }

    pub fn cal_signal(&mut self, on: bool) -> Res<()> {
        self.ensure("CL?", f64::from(u8::from(on)), if on { "CLN" } else { "CLF" })
    }

    /// Trigger one sweep and wait for the "sweep done" status bit. False on timeout.
    pub fn single_sweep(&mut self) -> Res<bool> {
        self.single_sweep_unless(|| false)
    }

    /// Like `single_sweep`, but gives up (returning false) as soon as `cancelled()` is true.
    pub fn single_sweep_unless(&mut self, cancelled: impl Fn() -> bool) -> Res<bool> {
        let sweep = self.num("SW?")?;
        if self.settling.is_some() {
            ms(300); // started right after a change of span, part of the sweep can have wrong frequencies
        }
        self.ensure("TM?", 5.0, "SI")?; // that takes half a second, even if nothing changes
        self.last_status = 0;
        self.cmd("S2")?;
        self.status()?; // clears stale bits, and returns once all earlier commands are done
        self.cmd("SR")?;
        self.sweep_ends(sweep, 50, cancelled)
    }

    /// Wait for the "sweep done" status bit, asking every so many ms. False if it doesn't come, or when `cancelled()`.
    fn sweep_ends(&mut self, sweep: f64, every: u64, cancelled: impl Fn() -> bool) -> Res<bool> {
        let end = Instant::now() + Duration::from_secs_f64((sweep * 1.5 + 3.0).clamp(3.0, 3600.0));
        while Instant::now() < end && !cancelled() {
            if let Some(st) = self.status()? {
                self.last_status |= st; // keep UNCAL etc. seen during the sweep
                if st & status::SWEEP_DONE != 0 {
                    ms(40); // the last points come a little after it
                    (self.settling, self.swept) = (None, Duration::MAX);
                    return Ok(true);
                }
            }
            ms(every);
        }
        Ok(false)
    }

    /// One sweep around another frequency, as fast as the analyzer can: 0.5 s and the sweep time itself. It must be in
    /// single sweep already. Measured: with the start of the sweep in the same line, every point is right from the first
    /// sweep on. None if the sweep didn't end, or when `cancelled()`.
    pub fn sweep_with(&mut self, code: &str, cancelled: impl Fn() -> bool) -> Res<Option<Vec<u16>>> {
        if self.sweep_only(code, cancelled)? { self.trace_counts("A").map(Some) } else { Ok(None) }
    }

    /// The same without reading the trace. False if the sweep didn't end. If the view changes right after the end of a sweep, the
    /// analyzer sometimes stands still (once in 130 times on an R3361A, and never in 400 with the 40 ms of `sweep_ends`). Neither
    /// another `SR` nor free run gets it going again then, but setting the span does, even to what it is. So the second try begins
    /// with that.
    pub fn sweep_only(&mut self, code: &str, cancelled: impl Fn() -> bool) -> Res<bool> {
        let mut code = code.to_string();
        for last in [false, true] {
            self.last_status = 0;
            self.cmd("S2")?;
            self.status()?;
            self.cmd(format!("{code} SR").trim_start())?;
            if self.sweep_ends(self.sweep, 10, &cancelled)? {
                return Ok(true);
            }
            if last || cancelled() {
                break;
            }
            let span = self.num("SP?")?;
            code = if span > 0.0 { format!("SP{}", freq_code(span)) } else { String::new() };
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
        if raw.get(2 * POINTS) == Some(&b'\r') {
            self.restarted()?; // as in `ask_showing`
        }
        Ok(raw[..2 * POINTS].as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect())
    }

    /// How much longer to leave the analyzer alone until its trace is right.
    fn settles_in(&mut self) -> Duration {
        if self.busy {
            match self.num("SW?") {
                Ok(sweep) => self.sweep = sweep,
                Err(_) => return Duration::ZERO, // `look` will tell
            }
        }
        let wait = |rest| settle_time(self.sweep).saturating_sub(rest + self.idle_since.elapsed());
        self.settling.map_or(Duration::ZERO, wait)
    }

    /// How much longer to leave the analyzer alone before the next `look`: after a change until the trace
    /// is right, otherwise for one sweep. With slow sweeps not quite as long, to show their progress.
    pub fn patience(&mut self, which: &str) -> Duration {
        if let Some(breath) = self.breath().filter(|_| which == "A") {
            return breath;
        }
        let settles = self.settles_in();
        let (wait, at_most) = if self.settling.is_some() { (settles, 1.5) } else {
            // a slow sweep is read in parts of about 0.5 s, the last one just as it ends
            let sweep = self.one_sweep();
            let part = sweep.div_f64((sweep.as_secs_f64() / 0.5).round().max(1.0));
            (part.saturating_sub(self.idle_since.elapsed()), 0.8)
        };
        wait.min(Duration::from_secs_f64(at_most).saturating_sub(self.waiting_since.elapsed()))
    }

    fn one_sweep(&self) -> Duration {
        Duration::try_from_secs_f64(self.sweep + BREAK).unwrap_or(Duration::ZERO)
    }

    /// What `Details` says about the trace that was just read.
    pub fn details(&mut self) -> Res<Details> {
        // someone may have used the analyzer's own keys
        if let Some((_, d)) = self.details.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(5)) {
            return Ok(d.clone());
        }
        let d = Details { rbw: self.num("RB?")?, vbw: self.num("VB?")?, sweep: self.num("SW?")?, att: self.num("AT?")?, detector: self.detector()? };
        self.sweep = d.sweep;
        self.details = Some((Instant::now(), d.clone()));
        Ok(d)
    }

    fn detector(&mut self) -> Res<&'static str> {
        Ok(lookup(&DETECTORS.map(|d| d.0), self.int("DM?")?))
    }

    /// Read a trace with its scale while the analyzer keeps sweeping, for the live view.
    pub fn look(&mut self, which: &str) -> Res<Look> {
        if which == "A" {
            if let Some(look) = self.fast_look()? {
                return Ok(look);
            }
        }
        let scale = self.scale()?;
        if self.scale.as_ref().is_some_and(|last| *last != scale) {
            (self.settling, self.details) = (Some(Duration::ZERO), None); // changed with the analyzer's own keys
        }
        if let Some(rest) = self.settling {
            self.sweep = self.num("SW?")?;
            // in single sweep, time alone doesn't bring a new trace
            if rest >= settle_time(self.sweep) && self.trigger()? != "single" {
                self.settling = None;
            }
        }
        let (fresh, whole, done) = (self.settling.is_none(), self.swept >= self.one_sweep(), self.swept == Duration::MAX);
        let counts = self.trace_counts(which)?;
        self.scale = Some(scale.clone());
        self.waiting_since = Instant::now();
        if fresh && whole && which == "A" {
            self.swept = Duration::ZERO;
        }
        if fresh {
            self.turbo.settled_without();
        }
        Ok(Look { scale, counts, fine: None, details: None, fresh, whole, done, number: None })
    }

    /// Wait for a trace that's entirely from the present settings, while the analyzer keeps sweeping.
    pub fn steady_look(&mut self, which: &str) -> Res<Look> {
        let start = Instant::now();
        loop {
            sleep(self.settles_in());
            let look = self.look(which)?;
            if look.fresh {
                return Ok(look);
            }
            if start.elapsed() > 3 * settle_time(self.sweep) + Duration::from_secs(10) {
                return Err("the sweep did not finish".into());
            }
        }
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

    /// What the analyzer's own screen shows besides its traces: the text, line by line, where the markers and the
    /// display line are, the measuring window (start, stop, top, bottom), and the answers to `questions` such as
    /// `DM` for `DM?`.
    pub fn screen(&mut self, questions: &[&str]) -> Res<Value> {
        let mut text = Value::Null; // the manual says that only analyzers with option 81 tell it, but an R3361A without does
        if self.tells != Some(false) {
            let all = self.ask_showing("GPL?", |t| format!("[{} letters on the screen]", t.len()))?;
            if !all.is_empty() {
                self.tells = Some(true);
                text = all.split('\x03').take(24).collect();
            }
            self.tells.get_or_insert(false); // after it has told it once, no answer is only a hiccup
        }
        let mut point = |q: &str| -> Res<Vec<f64>> { self.ask(q)?.split(',').map(parse_num).collect() };
        let mut marks = vec![];
        let on = point("MN?")?[0];
        for (q, wants) in [("G0?", 1.0), ("G1?", 2.0)] {
            if on >= wants {
                marks.push(point(q)?);
            }
        }
        let line = if point("DL?")?[0] == 1.0 { point("G2?")?.pop() } else { None };
        let mut window = None;
        if point("WN?").is_ok_and(|on| on[0] == 1.0) {
            window = Some(["WTF?", "WPF?", "WUL?", "WLL?"].map(|q| Ok(point(q)?[0])).into_iter().collect::<Res<Vec<f64>>>()?);
        }
        let state: Map<String, Value> = questions.iter().map(|q| Ok((q.to_string(), json!(self.ask(&format!("{q}?"))?)))).collect::<Res<_>>()?;
        Ok(json!({"text": text, "marks": marks, "line": line, "window": window, "state": state}))
    }

    /// What its screen shows, the way it would go to a printer (PCL), or as lines to a pen plotter (HP-GL). That takes 14 s or 3 s,
    /// and it doesn't sweep meanwhile. The commands aren't in the manual. `seen` gets everything that has come so far.
    pub fn print_screen(&mut self, lines: bool, seen: &mut dyn FnMut(&[u8])) -> Res<Vec<u8>> {
        if !lines && !self.bus.reads_through() {
            return Err("%s can't pass on an exact copy of the screen. Take the other kind: \"Drawing\"".replace("%s", &self.bus.name()));
        }
        self.turbo_rests()?; // only its own program knows how to print
        let code = if lines { "PLT" } else { "PRT" };
        let sent = self.logged(code, |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.write(code)?;
            sa.bus.read_all(!lines, seen) // for a printer, every row of dots has three end marks
        }, |sent| Some(format!("[{} bytes: its screen]", sent.len())))?;
        if sent.is_empty() { Err("no reply from the analyzer".into()) } else { Ok(sent) }
    }

    // --- memory (read only) ---
    pub fn read_long(&mut self, addr: u32) -> Res<u32> {
        let r = self.ask(&format!("$RMLH{addr:X}"))?;
        if r.is_empty() {
            return Err("no reply from the analyzer when asked about its memory".into());
        }
        if r.len() > 8 || !r.bytes().all(|b| b.is_ascii_hexdigit()) {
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
        for ok in ["CF30MZ", "$RMLH1A0000", "$ rm w H1A3FE2", "CF CS1MZ", "LON/FCS/"] {
            assert!(check_safe(ok).is_ok(), "{ok}");
        }
        for bad in ["$WMWH1A0000", "$ W", "$S", "$", "$RMLH0;$WMLH0", "$\nWM", "$\x00WM", "CF1GZ$w", "FCS", "cf1gz fcs", "CFFCS", "FCS?"] {
            assert!(check_safe(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn no_line_leaves_the_analyzer_waiting() {
        for ok in ["FR CF100MZ", "FR,CF", "RB30KZ", "CRN", "CRF UB", "RFCT0.5", "LON/MY RC CAR/", "$RMLH7FC", "lon/search/ CF"] {
            assert!(check_no_list(ok).is_ok(), "{ok}");
        }
        for bad in ["RC", "rc", "CF RC", "CFRC", "RC5SF1", "RC?", "RN", "rf", "CF1GZ RN", "SW1SCRF", "FRFA1MZ", "RN RC 5 SF1", "RF RC 9 CF", "SHRC", "SH RC", "shrc5sf1", "LON/MY CAR/ RC", "FRCF"] {
            assert!(check_no_list(bad).is_err(), "{bad}");
        }
    }

    /// Answers in the format it's in: after power-up with headers and CR LF, after DL4 and HD0 without.
    struct Restarts(std::sync::Arc<std::sync::Mutex<(bool, Vec<String>)>>, bool);

    impl Bus for Restarts {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, s: &str) -> Res<()> {
            let mut a = self.0.lock().unwrap();
            self.1 = (self.1 || a.0) && s != "HD0";
            a.0 &= s != "DL4";
            a.1.push(s.into());
            Ok(())
        }
        fn query(&mut self, _: &str) -> Res<String> {
            let off = self.0.lock().unwrap().0;
            Ok(format!("{}000000030.00E+6{}", if off || self.1 { "CF  " } else { "" }, if off { "\r" } else { "" }))
        }
        fn read_raw(&mut self, n: usize) -> Res<Vec<u8>> {
            let end: &[u8] = if self.0.lock().unwrap().0 { b"\r\n" } else { b"\n" };
            Ok([&vec![1; n][..], end].concat())
        }
    }

    #[test]
    fn a_restarted_analyzer_gets_its_reply_format_back() {
        let state = std::sync::Arc::new(std::sync::Mutex::new((true, vec![])));
        let mut sa = R3361::new(Box::new(Restarts(state.clone(), false)), 8).unwrap();
        let switched_off_and_on = || *state.lock().unwrap() = (true, vec![]);
        let sent = || state.lock().unwrap().1.join(" ");
        assert_eq!((sa.num("CF?").unwrap(), sent().as_str()), (30e6, "DL4 HD0"));
        switched_off_and_on();
        assert_eq!((sa.num("CF?").unwrap(), sa.num("SP?").unwrap(), sent().as_str()), (30e6, 30e6, "DL4 HD0"));
        switched_off_and_on();
        assert_eq!((sa.trace_counts("A").unwrap().len(), sent().as_str()), (POINTS, "TBA? DL4 HD0"));
        assert_eq!(sa.starts, 2);
        sa.trace_counts("A").unwrap();
        assert_eq!(sent(), "TBA? DL4 HD0 TBA?");
        assert!(sa.settling.is_some()); // its settings are new, so the picture isn't to be trusted yet
    }

    /// What a BEIMING makes of it: without an end mark, there's no answer. And so many more don't arrive.
    struct Swallows(Restarts, u32);

    impl Bus for Swallows {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, s: &str) -> Res<()> { self.0.write(s) }
        fn query(&mut self, s: &str) -> Res<String> {
            let a = self.0.query(s)?;
            if a.ends_with('\r') || self.1 > 0 {
                self.1 = self.1.saturating_sub(1);
                return Ok(String::new());
            }
            Ok(a)
        }
        fn read_raw(&mut self, n: usize) -> Res<Vec<u8>> { self.0.read_raw(n) }
    }

    #[test]
    fn also_if_its_answers_do_not_arrive() {
        let state = std::sync::Arc::new(std::sync::Mutex::new((true, vec![])));
        let mut sa = R3361::new(Box::new(Swallows(Restarts(state.clone(), false), 0)), 8).unwrap();
        *state.lock().unwrap() = (true, vec![]);
        assert_eq!(sa.num("CF?").unwrap(), 30e6);
        assert!(sa.settling.is_some() && sa.starts == 1 && sa.forgets);
        // the first answers after it has started don't arrive either, so it has to see the headers later
        for lost in 1..4 {
            *state.lock().unwrap() = (false, vec![]);
            let mut bus = Swallows(Restarts(state.clone(), false), 0);
            (bus.0.1, bus.1) = (true, lost);
            let mut sa = R3361::new(Box::new(bus), 8).unwrap();
            let got = (0..4).find_map(|_| sa.num("CF?").ok());
            assert_eq!((got, sa.forgets), (Some(30e6), true), "{lost}");
        }
        // one that's silent for good isn't told every time
        let mut sa = R3361::new(Box::new(Swallows(Restarts(state.clone(), false), u32::MAX)), 8).unwrap();
        state.lock().unwrap().1.clear();
        for _ in 0..5 {
            assert!(sa.num("CF?").is_err());
        }
        assert_eq!(state.lock().unwrap().1.join(" "), "DL4");
        assert!(!sa.forgets);
        for (q, a, yes) in [("CF?", "CF  0000001.3000E+9", true), ("CF?", "0000001.3000E+9", false), ("TYP?", "R3361A", false), ("CF?", "", false), ("?", " x", false)] {
            assert_eq!(has_header(q, a), yes, "{q} {a}");
        }
    }

    /// Repeats its last answer when it doesn't know a question.
    struct Repeats(String);

    impl Bus for Repeats {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, _: &str) -> Res<()> { Ok(()) }
        fn query(&mut self, q: &str) -> Res<String> {
            self.0 = match q { "$RMLH0" => "00ABCDEF".into(), "CF?" => "000000030.00E+6".into(), _ => return Ok(self.0.clone()) };
            Ok(self.0.clone())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> { Ok(vec![]) }
    }

    #[test]
    fn an_old_answer_is_no_answer() {
        let mut sa = R3361::new(Box::new(Repeats(String::new())), 8).unwrap();
        assert_eq!(sa.ask_typed("CF?").unwrap(), "000000030.00E+6");
        assert!(sa.ask_typed("HELLO?").unwrap_err().contains("know"));
        assert_eq!((sa.ask_typed("$RMLH0").unwrap(), sa.ask_typed("CF?").unwrap()), ("00ABCDEF".into(), "000000030.00E+6".into()));
        // the terminal shows the questions that were typed, and what's wrong with one of them
        let log = sa.console.since(0, true)["entries"].as_array().unwrap()[3..].to_vec(); // after DL4, CF? and HD0
        assert_eq!(log.iter().map(|l| l["tx"].as_str().unwrap()).collect::<Vec<_>>(), ["CF?", "HELLO?", "$RMLH0", "CF?"]);
        assert!(log[1]["err"].as_str().unwrap().contains("know") && log[1]["rx"].is_null());
    }

    /// Always gives the same answers, and notes what it's told.
    struct Fixed(Vec<(&'static str, &'static str)>, std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl Bus for Fixed {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, s: &str) -> Res<()> { self.1.lock().unwrap().push(s.into()); Ok(()) }
        fn query(&mut self, q: &str) -> Res<String> { Ok(self.0.iter().find(|a| a.0 == q).map_or("0", |a| a.1).into()) }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> { Ok(vec![]) }
    }

    #[test]
    fn the_generators_level_is_in_dbm_whatever_the_screen_shows() {
        // what an R3361A says about -10 dBm, and what it needs for -20 dBm
        for (unit, says, needs) in [("0", "-00000010E+0", Some("-20DB")), ("1", "00000037E+0", Some("27DB")), ("2", "00000097E+0", Some("87DB")),
                                    ("3", "00000103E+0", Some("93DB")), ("4", "00000080E+0", Some("70DB")), ("6", "00070.71E-3", None)] {
            let sent = std::sync::Arc::default();
            let mut sa = R3361::new(Box::new(Fixed(vec![("UN?", unit), ("TGL?", says)], std::sync::Arc::clone(&sent))), 8).unwrap();
            let name = sa.unit().unwrap();
            assert_eq!(sa.generator(name).unwrap(), (-10.0, false), "{name}");
            assert_eq!(sa.set("tg", Val::Num(-20.0)).is_ok(), needs.is_some(), "{name}");
            assert_eq!(sent.lock().unwrap().iter().find(|s| s.starts_with("TGL")).cloned(), needs.map(|n| format!("TGL{n} TGF")), "{name}");
        }
    }

    #[test]
    fn keys_that_leave_the_picture_alone() {
        for yes in ["CF", "ME", "MN CU CU", "MN100MZ", "PS", "SON VX", "CF SP"] {
            assert!(harmless(yes), "{yes}");
        }
        for no in ["CF100MZ", "CF CU", "CU", "MN CU CF CU", "FR", "RB30KZ", "MC", "IP", "RB DN", "TGL"] {
            assert!(!harmless(no), "{no}");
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
        // measured on an R3361A: after being left alone for this long, a trace still had wrong points
        for (sweep, last) in [(0.05, 0.75), (0.3, 1.0), (1.0, 2.2)] {
            assert!(settle_time(sweep).as_secs_f64() > last, "{sweep} s sweep");
        }
        assert_eq!(settle_time(f64::NAN), Duration::ZERO);
    }
}
