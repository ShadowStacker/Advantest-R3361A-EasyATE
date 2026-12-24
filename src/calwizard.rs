//! Guided calibration / verification steps, run in a background thread.
//!
//! Limits are the R3361C specifications from the operating manual, chapter 10:
//!   reference level accuracy     ±0.3 dB (0 to -50 dBm, after automatic calibration)
//!   RBW switching accuracy       ±0.3 dB (after automatic calibration)
//!   TG output level accuracy     ±0.5 dB (30 MHz, -10 dBm)
//!   TG flatness                  ±0.7 dB 100 kHz-1 GHz, ±1.5 dB to 2.6 GHz
//!   analyzer frequency response  ±0.5 dB 100 kHz-2 GHz, ±1.0 dB to 2.6 GHz
//! Every step uses only normal front-panel GPIB codes.
use crate::console::Source;
use crate::health::Health;
use crate::r3361::{freq_code, plain, status, Settings, R3361};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

const TG_LEVEL: f64 = -10.0; // dBm, the level all TG specs are given at; safe for the TG output
const TG_LEVEL_CODE: &str = "TGL-10DB";
const CAL_LEVEL: f64 = -20.0; // dBm, internal 30 MHz reference
const RBWS: [f64; 7] = [1e6, 100e3, 30e3, 10e3, 3e3, 1e3, 300.0]; // each compared with 300 kHz

/// Name, lower and upper frequency, + limit, - limit (which includes an allowance for cable loss).
type Band = (&'static str, f64, f64, f64, f64);
const FLAT_BANDS: [Band; 2] =
    [("20 MHz – 1 GHz", 20e6, 1e9, 1.2, 1.5), ("1 GHz – 2.6 GHz", 1e9, 2.6e9, 2.5, 3.5)];
/// Below ~20 MHz the full sweep (RBW 1 MHz) is swamped by the analyzer's own LO feedthrough
/// (manual 5.4.5: "narrowly set RBW"), so that band gets its own sweep at RBW 30 kHz.
const LOW_BAND: Band = ("100 kHz – 20 MHz (RBW 30 kHz)", 100e3, 20e6, 1.2, 1.5);

const STEPS: [&str; 6] = ["begin", "selfcal", "calsignal", "tglevel", "flatness", "finish"];

/// Lock even if another thread panicked while holding it; one failed request mustn't kill the app.
pub fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug)]
enum Stop {
    Cancelled,
    Failed(String),
}

impl From<String> for Stop {
    fn from(s: String) -> Self {
        Stop::Failed(s)
    }
}

type Step<T> = Result<T, Stop>;

fn fail<T>(msg: impl Into<String>) -> Step<T> {
    Err(Stop::Failed(msg.into()))
}

struct State {
    state: &'static str,
    step: Option<&'static str>,
    log: Vec<Value>,
    results: serde_json::Map<String, Value>,
    error: Option<String>,
    started: Option<Instant>,
    snapshot: Option<Settings>,
    info: Value,
}

impl State {
    fn new() -> Self {
        State {
            state: "idle",
            step: None,
            log: vec![],
            results: Default::default(),
            error: None,
            started: None,
            snapshot: None,
            info: json!({}),
        }
    }

    fn elapsed(&self) -> Option<f64> {
        self.started.map(|t| round(t.elapsed().as_secs_f64(), 1))
    }
}

pub struct CalJob {
    sa: Arc<Mutex<R3361>>,
    health: Arc<Health>,
    st: Mutex<State>,
    cancel: AtomicBool,
}

impl CalJob {
    pub fn new(sa: Arc<Mutex<R3361>>, health: Arc<Health>) -> Arc<Self> {
        Arc::new(Self { sa, health, st: Mutex::new(State::new()), cancel: AtomicBool::new(false) })
    }

    pub fn running(&self) -> bool {
        lock(&self.st).state == "running"
    }

    pub fn status(&self) -> serde_json::Map<String, Value> {
        let s = lock(&self.st);
        let log = &s.log[s.log.len().saturating_sub(60)..];
        match json!({"state": s.state, "step": s.step, "log": log, "error": s.error, "elapsed": s.elapsed(),
                     "results": s.results, "snapshot_saved": s.snapshot.is_some(), "info": s.info})
        {
            Value::Object(m) => m,
            _ => unreachable!(),
        }
    }

    /// `warm`: whether the analyzer has warmed up, if that's known.
    pub fn run(self: &Arc<Self>, step: &str, warm: Option<bool>) -> Result<(), String> {
        let step = *STEPS.iter().find(|s| **s == step).ok_or(format!("unknown step {step}"))?;
        {
            let mut s = lock(&self.st);
            if s.state == "running" {
                return Err("a calibration step is already running".into());
            }
            self.cancel.store(false, Ordering::Relaxed);
            (s.state, s.step, s.error, s.started) = ("running", Some(step), None, Some(Instant::now()));
            s.log.clear();
        }
        let job = self.clone();
        std::thread::spawn(move || job.work(step, warm));
        Ok(())
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn reset(&self) {
        let mut s = lock(&self.st);
        if s.state != "running" {
            *s = State::new();
        }
    }

    fn say(&self, msg: impl Into<String>) {
        let mut s = lock(&self.st);
        let t = s.elapsed();
        s.log.push(json!({"t": t, "msg": msg.into()}));
    }

    /// Runs one step while holding the analyzer, so nothing else can talk to it in between.
    fn work(&self, step: &'static str, warm: Option<bool>) {
        let mut sa = lock(&self.sa);
        sa.source = Source::Wizard;
        let _ = sa.turbo_rests();
        let mut r = Runner { sa: &mut sa, job: self, uncal: false };
        let res = catch_unwind(AssertUnwindSafe(|| r.step(step))).unwrap_or_else(|_| fail("internal error, see the console"));
        let uncal = r.uncal;
        if !["begin", "finish"].contains(&step) {
            let _ = sa.cmd("FR"); // or the live picture would keep showing the step's last measurement
        }
        let saved = match (step, &res) {
            ("selfcal", Ok(_)) => self.health.calibrated(&mut sa, warm),
            ("calsignal" | "tglevel" | "flatness", Ok(r)) => self.health.checked(&mut sa, step, r),
            _ => Ok(()),
        };
        if let Err(e) = saved {
            self.say(format!("This isn't in the health record: {e}"));
        }
        let _ = sa.local();
        drop(sa);
        let (state, msg) = match res {
            Ok(mut res) => {
                if uncal {
                    if let Some(c) = res["checks"].as_array_mut() {
                        c.push(json!({"name": "No UNCAL warning during the measurement", "pass": false,
                                      "text": "UNCAL was flagged: sweep too fast for the RBW/VBW"}));
                    }
                }
                res["time"] = json!(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
                lock(&self.st).results.insert(step.into(), res);
                ("done", "Step finished.".to_string())
            }
            Err(Stop::Cancelled) => ("cancelled", "Stopped.".to_string()),
            Err(Stop::Failed(e)) => {
                lock(&self.st).error = Some(e.clone());
                ("error", e)
            }
        };
        self.say(msg);
        lock(&self.st).state = state;
    }
}

struct Runner<'a> {
    sa: &'a mut R3361,
    job: &'a CalJob,
    uncal: bool,
}

impl Runner<'_> {
    fn step(&mut self, step: &str) -> Step<Value> {
        if !["begin", "finish"].contains(&step) {
            self.sa.set_unit("dBm")?; // all the codes and numbers below are in it
        }
        match step {
            "begin" => self.begin(),
            "selfcal" => self.selfcal(),
            "calsignal" => self.calsignal(),
            "tglevel" => self.tglevel(),
            "flatness" => self.flatness(),
            "finish" => self.finish(),
            _ => fail(format!("unknown step {step}")),
        }
    }

    // --- plumbing ---
    fn say(&self, msg: impl Into<String>) {
        self.job.say(msg);
    }

    fn check_cancel(&self) -> Step<()> {
        if self.job.cancel.load(Ordering::Relaxed) { Err(Stop::Cancelled) } else { Ok(()) }
    }

    fn send(&mut self, codes: &[&str]) -> Step<()> {
        for c in codes {
            self.check_cancel()?;
            self.sa.cmd(c)?;
            sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn sweep(&mut self) -> Step<()> {
        let done = self.sa.single_sweep_unless(|| self.job.cancel.load(Ordering::Relaxed))?;
        self.check_cancel()?;
        if !done {
            return fail(
                "The analyzer did not report the end of a sweep. Check that it is not \
                 stuck in a menu, press LCL on the analyzer, and try again.",
            );
        }
        if self.sa.last_status & status::UNCAL != 0 {
            self.uncal = true;
            self.say("  (the analyzer flagged UNCAL on this sweep: readings may be slightly low)");
        }
        Ok(())
    }

    /// Zoom to 1 dB/div with a signal at `lvl` near mid-screen, and sweep.
    fn zoom(&mut self, lvl: f64) -> Step<()> {
        self.send(&[&format!("RE{}DB", lvl.ceil() as i64 + 4), "DD1DB"])?;
        self.sweep()
    }

    /// Two-stage peak measurement: find it at 10 dB/div, then re-measure at 1 dB/div.
    fn measure_cw(&mut self, what: &str) -> Step<f64> {
        self.send(&["RE0DB", "DD10DB"])?;
        self.sweep()?;
        let (_, lvl) = self.sa.peak()?;
        if lvl < -60.0 {
            return fail(format!("No {what} found (peak only {lvl:.1} dBm)."));
        }
        self.zoom(lvl)?;
        Ok(self.sa.peak()?.1)
    }

    fn flat_level(&mut self) -> Step<f64> {
        Ok(median(&self.sa.trace_levels("A")?.1[100..600]))
    }

    fn tg_query(&mut self) -> Option<i64> {
        self.sa.ask("TG?").ok()?.parse().ok()
    }

    // --- steps ---
    fn begin(&mut self) -> Step<Value> {
        self.say("Reading the analyzer's current settings so they can be restored at the end…");
        let s = self.sa.settings()?;
        let model = self.sa.model()?;
        let cc = self.sa.int("CC?")? == 1;
        let fc = self.sa.int("FC?")? == 1;
        let tg = self.tg_query().is_some();
        self.say(format!(
            "Saved: center {} MHz, span {} MHz, ref {} {}.",
            plain(s.center / 1e6, 6), plain(s.span / 1e6, 6), plain(s.reference, 2), s.unit
        ));
        {
            let mut st = lock(&self.job.st);
            st.snapshot = Some(s);
            st.info = json!({"model": model, "cal_corr": cc, "freq_corr": fc, "tg_present": tg});
        }
        Ok(json!({"checks": [
            note("Analyzer", &model),
            note("CAL CORR (use self-cal results)", on_off(cc)),
            note("FREQ CORR (use factory table)", on_off(fc)),
        ]}))
    }

    fn selfcal(&mut self) -> Step<Value> {
        self.send(&["TGF", "CLF"])?;
        self.say("Clearing the status byte and starting CAL ALL (GPIB code CLA)…");
        self.send(&["S2"])?;
        self.sa.status()?;
        self.send(&["CLA"])?;
        let (t0, mut last) = (Instant::now(), 0);
        loop {
            self.check_cancel()?;
            sleep(Duration::from_secs(1));
            let st = self.sa.status()?.unwrap_or(0);
            let el = t0.elapsed().as_secs();
            if st & status::SYNTAX_ERROR != 0 {
                return fail("The analyzer reported a GPIB syntax error and did not start CAL ALL.");
            }
            if st & status::CAL_DONE != 0 {
                break;
            }
            if el >= last + 15 {
                last = el;
                self.say(format!("Still calibrating… {}:{:02}", el / 60, el % 60));
            }
            if el > 900 {
                return fail(
                    "CAL ALL did not report completion within 15 minutes. \
                     Look at the analyzer screen for an error message.",
                );
            }
        }
        let el = t0.elapsed().as_secs();
        let dur = format!("{} min {} s", el / 60, el % 60);
        self.say(format!("CAL ALL finished in {dur}. Turning on CAL CORR and FREQ CORR…"));
        self.send(&["CCN", "FCN"])?;
        let cc = self.sa.int("CC?")? == 1;
        let fc = self.sa.int("FC?")? == 1;
        self.send(&["S2"])?;
        self.sa.status()?; // clear bits latched while the calibration ran
        Ok(json!({"checks": [
            note("CAL ALL completed", &dur),
            {"name": "CAL CORR is ON", "pass": cc, "text": on_off(cc)},
            {"name": "FREQ CORR is ON", "pass": fc, "text": on_off(fc)},
        ]}))
    }

    fn calsignal(&mut self) -> Step<Value> {
        self.say("Turning on the internal 30 MHz −20 dBm CAL signal and setting 30 MHz / 1 MHz span, RBW 300 kHz…");
        self.send(&["TGF", "CLN-20DB", "SN", "LS", "CF30MZ", "SP1MZ", "AT10DB", "RB300KZ", "VA", "AS", "DTP"])?;
        let l300 = self.measure_cw("CAL signal")?;
        self.say(format!("CAL signal reads {l300:.2} dBm at RBW 300 kHz."));
        let mut checks = vec![within("CAL signal level (RBW 300 kHz)", l300, "dBm", CAL_LEVEL, 0.3)];
        for rbw in RBWS {
            let span = (rbw * 10.0).max(3e3);
            self.say(format!("RBW {}, span {}…", hz(rbw), hz(span)));
            self.send(&[&format!("SP{}", freq_code(span)), &format!("RB{}", freq_code(rbw)), "VA", "AS"])?;
            self.sweep()?;
            self.send(&["PS", "MC"])?; // keep the signal centred as the span narrows
            self.sweep()?;
            let (_, lvl) = self.sa.peak()?;
            let dev = lvl - l300;
            self.say(format!("  {lvl:.2} dBm ({dev:+.2} dB)"));
            checks.push(within(&format!("RBW {} vs 300 kHz", hz(rbw)), dev, "dB", 0.0, 0.3));
        }
        self.send(&["CLF", "CF30MZ", "SP1MZ", "RE0DB", "DD10DB", "BA", "VA", "AS", "AA"])?;
        Ok(json!({"checks": checks, "cal_level": l300}))
    }

    fn tglevel(&mut self) -> Step<Value> {
        self.say("Turning off the CAL signal and turning on the tracking generator at −10 dBm…");
        self.send(&["CLF", "SN", "LS", "CF30MZ", "SP1MZ", "AT10DB", "RB300KZ", "VA", "AS", "DTS", "TG", TG_LEVEL_CODE])?;
        sleep(Duration::from_millis(300));
        if self.tg_query() != Some(1) {
            return fail(
                "The analyzer did not switch its tracking generator on (TG? did not return 1). \
                 This unit may not have a TG fitted.",
            );
        }
        self.send(&["RE0DB", "DD10DB"])?;
        self.sweep()?;
        let lvl = self.flat_level()?;
        if lvl < -40.0 {
            return fail(format!(
                "No tracking-generator signal at the input (reads {lvl:.1} dBm). Connect the \
                 N–N cable from TG OUTPUT to INPUT and run the step again."
            ));
        }
        self.zoom(lvl)?;
        let lvl = self.flat_level()?;
        self.say(format!("TG reads {lvl:.2} dBm at 30 MHz."));
        // TG accuracy ±0.5 dB plus analyzer reference level accuracy ±0.3 dB
        Ok(json!({"checks": [within("TG level at 30 MHz (set −10 dBm)", lvl, "dBm", TG_LEVEL, 0.8)], "tg_level": lvl}))
    }

    fn full_sweep(&mut self) -> Step<(Vec<f64>, Vec<f64>)> {
        self.send(&["SN", "LS", "FA100KZ", "FB2.6GZ", "BA", "VA", "AS"])?;
        self.sweep()?;
        Ok(self.sa.trace_levels("A")?)
    }

    fn flatness(&mut self) -> Step<Value> {
        self.say("Full sweep 100 kHz – 2.6 GHz with the TG at −10 dBm, 2 dB/div…");
        self.send(&["CLF", "TG", TG_LEVEL_CODE, "AT10DB", "DTS", "RE-4DB", "DD2DB"])?;
        let (f, l) = self.full_sweep()?;
        let i30 = f.iter().position(|&x| x >= 30e6).unwrap_or(1).clamp(1, f.len() - 2);
        let i30 = if (f[i30 - 1] - 30e6).abs() < (f[i30] - 30e6).abs() { i30 - 1 } else { i30 };
        let ref30 = median(&l[i30.saturating_sub(1)..i30 + 2]);
        // The screen only goes down to -24 dBm at this scale, so a missing signal reads -24, not the noise floor.
        if ref30 < -20.0 {
            return fail(
                "No tracking-generator signal at the input (30 MHz is at the bottom of the screen). \
                 Connect TG OUTPUT → cable → INPUT and run the step again.",
            );
        }

        self.say("Low end 100 kHz – 20 MHz at RBW 30 kHz (keeps the analyzer's 0 Hz LO feedthrough out of the way)…");
        self.send(&["FA100KZ", "FB20MZ", "RB30KZ", "VA", "AS"])?;
        self.sweep()?;
        let (lf, ll) = self.sa.trace_levels("A")?;
        let mut checks = band_checks(&LOW_BAND, &lf, &ll, ref30);

        self.say("Full sweep again for the display…");
        let (f, l) = self.full_sweep()?;
        for b in &FLAT_BANDS {
            checks.extend(band_checks(b, &f, &l, ref30));
        }
        let (jmax, jf) = (0..l.len() - 1)
            .filter(|&i| f[i] >= FLAT_BANDS[0].1)
            .map(|i| ((l[i + 1] - l[i]).abs(), f[i]))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0.0));
        let mut step = check("Largest step between neighbouring points (above 20 MHz)", jmax, "dB", None, Some(1.5), 0.0);
        step["text"] = json!(format!("at {:.0} MHz", jf / 1e6));
        checks.push(step);
        let mut loss = note("Loss at 2.6 GHz vs 30 MHz (mostly cable)", "");
        loss["text"] = Value::Null;
        loss["value"] = json!(round(l[l.len() - 1] - ref30, 3));
        loss["unit"] = json!("dB");
        checks.push(loss);
        self.say(format!("Reference at 30 MHz {ref30:.2} dBm; largest step {jmax:.2} dB at {:.0} MHz.", jf / 1e6));
        let levels: Vec<f64> = l.iter().map(|&x| round(x, 2)).collect();
        Ok(json!({"checks": checks,
                  "trace": {"freqs": [f[0], f[f.len() - 1]], "levels": levels, "ref30": ref30, "bands": FLAT_BANDS}}))
    }

    fn finish(&mut self) -> Step<Value> {
        self.say("Turning off the tracking generator and CAL signal…");
        self.send(&["TGF", "CLF"])?;
        let snapshot = lock(&self.job.st).snapshot.clone();
        let (pass, text) = if let Some(s) = snapshot {
            self.say("Putting your original settings back…");
            self.sa.restore(&s)?;
            (Some(true), "restored")
        } else {
            self.send(&["FR"])?;
            (None, "no snapshot was saved")
        };
        Ok(json!({"checks": [{"name": "TG and CAL signal off", "pass": true, "text": "done"},
                             {"name": "Original settings restored", "pass": pass, "text": text}]}))
    }
}

// --- helpers ---
fn check(name: &str, v: f64, unit: &str, lo: Option<f64>, hi: Option<f64>, nominal: f64) -> Value {
    let pass = lo.is_none_or(|x| v >= x) && hi.is_none_or(|x| v <= x);
    json!({"name": name, "value": round(v, 3), "unit": unit, "lo": lo, "hi": hi, "nominal": nominal,
           "pass": pass, "text": null})
}

fn within(name: &str, v: f64, unit: &str, nominal: f64, tol: f64) -> Value {
    check(name, v, unit, Some(nominal - tol), Some(nominal + tol), nominal)
}

/// An information row, neither pass nor fail.
fn note(name: &str, text: &str) -> Value {
    json!({"name": name, "value": null, "unit": "", "lo": null, "hi": null, "nominal": null, "pass": null, "text": text})
}

fn band_checks(&(name, lo, hi, plus, minus): &Band, f: &[f64], l: &[f64], reference: f64) -> Vec<Value> {
    // half a hertz of slack so rounding can't drop a band's end points
    let dev = || f.iter().zip(l).filter(|(x, _)| (lo - 0.5..=hi + 0.5).contains(*x)).map(|(_, y)| y - reference);
    let (max, min) = (dev().fold(f64::NEG_INFINITY, f64::max), dev().fold(f64::INFINITY, f64::min));
    vec![
        check(&format!("{name}: highest"), max, "dB", None, Some(plus), 0.0),
        check(&format!("{name}: lowest"), min, "dB", Some(-minus), None, 0.0),
    ]
}

fn on_off(b: bool) -> &'static str {
    if b { "ON" } else { "OFF" }
}

fn round(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

fn hz(x: f64) -> String {
    for (d, u) in [(1e9, "GHz"), (1e6, "MHz"), (1e3, "kHz")] {
        if x >= d {
            return format!("{} {u}", plain(x / d, 6));
        }
    }
    format!("{} Hz", plain(x, 6))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prologix::{Bus, Res};
    use crate::r3361::POINTS;
    use crate::store::tests::Folder;
    use std::path::Path;

    /// Just enough of an analyzer: remembers settings, and shows a flat TG line or a CAL peak.
    struct Sim {
        cable: bool,
        notch: bool,
        status: u8,
        uncal: bool,
        s: std::collections::HashMap<&'static str, f64>,
        sent: Arc<Mutex<Vec<String>>>,
    }

    impl Sim {
        fn level(&self, f: f64) -> f64 {
            if self.s["TG"] == 1.0 && self.cable {
                -10.2 - if self.notch && (f - 1.8e9).abs() < 5e6 { 3.0 } else { 0.0 }
            } else {
                -80.0
            }
        }
    }

    impl Bus for Sim {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(Some(std::mem::take(&mut self.status))) }

        fn write(&mut self, c: &str) -> Res<()> {
            lock(&self.sent).push(c.into());
            if self.s["SPM"] == 1.0 && ["CF", "SP", "FA", "FB"].iter().any(|p| c.starts_with(p)) {
                return Ok(());
            }
            let mut set = |k, v| { self.s.insert(k, v); };
            match c {
                "LS" => set("SPM", 0.0),
                "FS" => { set("SPM", 1.0); set("FB", 2.6e9) }
                "SR" => self.status = status::SWEEP_DONE | if self.uncal { status::UNCAL } else { 0 },
                "CLA" => self.status = status::CAL_DONE,
                "TG" => set("TG", 1.0),
                "TGF" => set("TG", 0.0),
                "FB2.6GZ" => set("FB", 2.6e9),
                "FB20MZ" => set("FB", 20e6),
                "DD10DB" => { set("DD", 0.0); set("DV", 0.0) }
                "DD2DB" => { set("DD", 2.0); set("DV", 2.0) }
                "DD1DB" => { set("DD", 3.0); set("DV", 2.0) }
                _ => if let Some(r) = c.strip_prefix("RE") { set("RL", r.trim_end_matches("DB").parse().unwrap()) }
            }
            Ok(())
        }

        fn query(&mut self, q: &str) -> Res<String> {
            Ok(match q {
                "TYP?" => "R3361A".into(),
                "MFL?" => "00000030.000E+6,-00020.10E+0".into(),
                "CC?" | "FC?" => "1".into(),
                _ => self.s.get(q.trim_end_matches('?')).copied().unwrap_or(0.0).to_string(),
            })
        }

        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            let (div, n) = [(10.0, 8.0), (5.0, 10.0), (2.0, 10.0), (1.0, 10.0)][self.s["DD"] as usize];
            Ok((0..POINTS)
                .flat_map(|i| {
                    let f = 100e3 + (self.s["FB"] - 100e3) * i as f64 / 700.0;
                    let c = 400.0 + (self.level(f) - self.s["RL"]) * 400.0 / (div * n);
                    (c.round().max(0.0) as u16).to_be_bytes()
                })
                .collect())
        }
    }

    fn job(cable: bool, notch: bool, uncal: bool) -> (Arc<CalJob>, Arc<Mutex<Vec<String>>>) {
        job_with_record(cable, notch, uncal, Path::new("Cargo.toml/none"))
    }

    fn job_with_record(cable: bool, notch: bool, uncal: bool, folder: &Path) -> (Arc<CalJob>, Arc<Mutex<Vec<String>>>) {
        let sent = Arc::new(Mutex::new(vec![]));
        let s = [("SPM", 1.0), ("CF", 1.3e9), ("SP", 2.6e9), ("TG", 0.0), ("DD", 0.0), ("DV", 0.0), ("RL", 0.0), ("FA", 100e3), ("FB", 2.6e9), ("SW", 0.05)];
        let sim = Sim { cable, notch, uncal, status: 0, s: s.into(), sent: sent.clone() };
        let sa = Arc::new(Mutex::new(R3361::new(Box::new(sim), 8).unwrap()));
        (CalJob::new(sa, Arc::new(Health::new(folder.into()))), sent)
    }

    fn run(j: &Arc<CalJob>, step: &str) -> Value {
        j.run(step, None).unwrap();
        while j.running() {
            sleep(Duration::from_millis(5));
        }
        j.status().into()
    }

    fn passes(st: &Value, step: &str) -> Vec<Option<bool>> {
        st["results"][step]["checks"].as_array().unwrap().iter().map(|c| c["pass"].as_bool()).collect()
    }

    #[test]
    fn healthy_analyzer_passes() {
        let folder = Folder::new("wizard");
        let (j, sent) = job_with_record(true, false, false, &folder.0);
        for step in STEPS {
            let st = run(&j, step);
            assert_eq!(st["state"], "done", "{step}: {}", st["error"]);
            assert!(!st["log"].to_string().contains("health record"), "{step}: {}", st["log"]);
            assert!(!passes(&st, step).contains(&Some(false)), "{step}: {}", st["results"][step]);
            let trigger = lock(&sent).iter().rfind(|c| ["SI", "FR"].contains(&c.as_str())).cloned();
            assert!(step == "begin" || trigger.as_deref() == Some("FR"), "{step} must end with a live picture");
        }
        // that's kept with the calibration, whatever firmware it is
        let record = j.health.json();
        let checks = record["entries"][0]["checks"].as_object().unwrap();
        assert!(checks.keys().eq(["calsignal", "tglevel", "flatness"]) && record["entries"].as_array().unwrap().len() == 1, "{record}");
        let sent = lock(&sent);
        assert!(sent.iter().rposition(|c| c == "FS") > sent.iter().rposition(|c| c == "LS"), "FULL span mode must come back");
        assert!(sent.iter().rposition(|c| c == "TGF") > sent.iter().rposition(|c| c == "TG"), "TG must end up off");
    }

    #[test]
    fn missing_cable_is_explained() {
        let (j, _) = job(false, false, false);
        for step in ["tglevel", "flatness"] {
            let st = run(&j, step);
            assert_eq!(st["state"], "error");
            assert!(st["error"].as_str().unwrap().contains("TG OUTPUT"));
        }
    }

    #[test]
    fn notch_and_uncal_fail() {
        let st = run(&job(true, true, false).0, "flatness");
        assert_eq!(passes(&st, "flatness")[6], Some(false));
        let st = run(&job(true, false, true).0, "tglevel");
        assert_eq!(passes(&st, "tglevel"), [Some(true), Some(false)]);
    }

    #[test]
    fn stop_and_double_start() {
        let (j, _) = job(true, false, false);
        j.run("calsignal", None).unwrap();
        assert!(j.run("begin", None).is_err());
        j.stop();
        while j.running() {
            sleep(Duration::from_millis(5));
        }
        assert_eq!(j.status()["state"], "cancelled");
        assert!(j.run("nonsense", None).is_err());
    }
}
