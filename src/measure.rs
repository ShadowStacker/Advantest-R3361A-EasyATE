//! What the longer measurements share: the survey, the noise finder and the ghost test. The analyzer has nothing else to
//! do meanwhile, and gets its settings back at the end.
use crate::calwizard::lock;
use crate::guard::{past_spike, strongest, Seen, MAX_ATT, SPIKE_DBM};
use crate::prologix::Res;
use crate::r3361::{freq_code, max_hz, Scale, Val, POINTS, R3361, TOP};
use crate::saved::Setup;
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The screen shows 80 dB below the reference level, so this is the lowest that has all of the noise on it.
pub const REF: f64 = -20.0;
pub const ATT: f64 = 10.0;
/// For signals that run off the top: more attenuation, and room for them on the screen.
const STRONG: [(f64, f64); 2] = [(30.0, 0.0), (50.0, 30.0)];

/// Over a span between these two, the analyzer's oscillator has only a moment to lock before a sweep. If the center has moved, even
/// by a few MHz, that's often not enough. Then everything is 1 to 25 MHz too far to the right, for up to 10 sweeps, and the analyzer
/// doesn't notice. A narrow view is always right, and so is the first sweep after it in the same place. Over more than that it never
/// locks, and the frequencies are off by the same every time. (Measured on an R3361A. It's only about single sweeps: while it sweeps
/// by itself, it finds its way within a second.)
pub const LOCKS: (f64, f64) = (2e6, 500e6);
const NO_END: &str = "the analyzer didn't report the end of a sweep";

/// Why a measurement ended early.
pub enum Stop {
    Asked,
    /// Something is too strong for the analyzer's input: how far the attenuator has to go up and stay, and why.
    Alarm(f64, String),
    Failed(String),
    /// It didn't even begin.
    Refused(String),
}

impl From<String> for Stop {
    fn from(e: String) -> Self {
        Stop::Failed(e)
    }
}

/// What every measurement has to respect.
#[derive(Clone, Copy)]
pub struct Limits<'a> {
    /// The least attenuation that the input protection allows.
    pub floor: f64,
    /// Whether a signal is too strong for this much attenuation: how much it needs, and why.
    pub judge: &'a dyn Fn(Seen, f64) -> Option<(f64, String)>,
    /// Whether it should stop.
    pub cancelled: &'a dyn Fn() -> bool,
}

impl Limits<'_> {
    /// Do `measure`, and then put the settings back. None if it was stopped on request. `left`: the settings from before,
    /// for as long as they aren't back.
    pub fn with_settings_back<T>(&self, sa: &mut R3361, left: &mut Option<Setup>, measure: impl FnOnce(&mut R3361, &Setup) -> Result<T, Stop>) -> Res<Option<T>> {
        let before = left.insert(Setup::read(sa)?).clone();
        let res = catch_unwind(AssertUnwindSafe(|| measure(sa, &before))).unwrap_or_else(|_| Err(Stop::Failed("internal error, see the console".into())));
        if let Err(Stop::Refused(e)) = res {
            *left = None;
            return Err(e);
        }
        let up = if let Err(Stop::Alarm(att, _)) = &res { Some(*att) } else { None };
        let back = up.map_or(Ok(()), |att| sa.set("att", Val::Num(att))).and_then(|()| before.apply(sa, self.floor, up.is_some()));
        if back.is_ok() {
            *left = None;
        }
        match (res, back) {
            (Err(Stop::Alarm(_, e)), _) | (Err(Stop::Failed(e) | Stop::Refused(e)), Ok(())) => Err(e),
            (Err(Stop::Failed(e) | Stop::Refused(e)), _) | (_, Err(e)) => Err(format!("the analyzer still has the settings of the measurement. To get yours back: Save/Recall, Back to the settings before. What went wrong: {e}")),
            (Err(Stop::Asked), _) => Ok(None),
            (Ok(v), _) => Ok(Some(v)),
        }
    }

    /// If the attenuator is up, that may be for a reason. So look at everything through all of it before lowering it.
    pub fn look_first(&self, sa: &mut R3361, before: &Setup) -> Result<(), Stop> {
        if before.main.att <= ATT {
            return Ok(());
        }
        let max = max_hz(&before.main.model);
        before.changed(|s| {
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, 30.0);
            (s.center, s.span, s.span_mode) = (max / 2.0, max, "linear");
            (s.att, s.att_auto, s.rbw_auto, s.vbw_auto, s.sweep_auto) = (MAX_ATT, false, true, true, true);
            (s.detector, s.trigger, s.cal) = ("posi", "single", false);
        }).apply(sa, MAX_ATT, false)?;
        if !sa.single_sweep_unless(self.cancelled)? {
            return Err(self.no_sweep());
        }
        let (sc, counts, rbw) = (sa.scale()?, sa.trace_counts("A")?, sa.num("RB?")?);
        self.check(at_least(strongest(&sc, &counts, rbw)), ATT)
    }

    pub fn check(&self, seen: Seen, att: f64) -> Result<(), Stop> {
        (self.judge)(seen, att).map_or(Ok(()), |(att, why)| Err(Stop::Alarm(att, why)))
    }

    pub fn no_sweep(&self) -> Stop {
        if (self.cancelled)() { Stop::Asked } else { Stop::Failed(NO_END.into()) }
    }

    /// Send a command, and make one sweep with it. The analyzer has to be in single sweep.
    pub fn sweep(&self, sa: &mut R3361, code: &str) -> Result<Vec<u16>, Stop> {
        sa.sweep_with(code, self.cancelled)?.ok_or_else(|| self.no_sweep())
    }

    /// The same for an analyzer that sweeps by itself: two traces from after the command. They are read one after the other, as
    /// for the live picture. That keeps it busy, and from about the fourth one on, signals are further to the right: by 0.7
    /// points at the left edge, and 0.15 at the right one (measured on an R3361A with sweeps of 50 ms over 27 MHz).
    pub fn next_sweeps(&self, sa: &mut R3361, code: &str) -> Result<Vec<Vec<u16>>, Stop> {
        sa.cmd(code)?;
        sa.steady_look("A")?;
        let (start, mut traces) = (Instant::now(), vec![]);
        while traces.len() < 2 {
            if (self.cancelled)() {
                return Err(Stop::Asked);
            }
            std::thread::sleep(sa.patience("A"));
            let look = sa.look("A")?;
            if look.whole && start.elapsed() > Duration::from_millis(700) {
                traces.push(look.counts);
            }
        }
        Ok(traces)
    }

    /// One sweep with the reference level and the attenuator at `REF` and `ATT`, in dBm. If something runs off the top, that
    /// part is measured again. `code`: a command that goes there.
    pub fn careful_sweep(&self, sa: &mut R3361, code: &str, range: (f64, f64), rbw: f64) -> Result<Vec<f64>, Stop> {
        let look = |counts: &[u16], reference: f64| strongest(&screen(range, reference), counts, rbw);
        let first = self.sweep(sa, code)?;
        let mut levels: Vec<f64> = first.iter().map(|c| level(*c, REF)).collect();
        let mut seen = look(&first, REF);
        if !matches!(seen, Seen::OffScreen(_)) {
            return Ok(levels);
        }
        let mut high: Vec<bool> = first.iter().map(|c| f64::from(*c) >= TOP).collect();
        for (att, reference) in STRONG {
            sa.set("att", Val::Num(att))?;
            sa.set("ref", Val::Num(reference))?;
            let again = self.sweep(sa, code)?;
            for ((l, h), c) in levels.iter_mut().zip(&mut high).zip(&again) {
                if *h {
                    *l = l.max(level(*c, reference));
                    *h = f64::from(*c) >= TOP;
                }
            }
            seen = look(&again, reference);
            if !matches!(seen, Seen::OffScreen(_)) {
                break;
            }
        }
        self.check(at_least(seen), ATT)?;
        sa.set("ref", Val::Num(REF))?;
        sa.set("att", Val::Num(ATT))?;
        Ok(levels)
    }
}

/// After a change of the span: part of a sweep that's started right away can have wrong frequencies.
pub fn settle(sa: &mut R3361) -> Res<()> {
    sa.sweep = sa.num("SW?")?;
    std::thread::sleep(Duration::from_millis(300));
    Ok(())
}

/// Before a jump to another view for single sweeps. If the oscillator could lock in the wrong place there, see `LOCKS`, this stops in
/// a narrow view first. After that, the bandwidths and the sweep time have to be set again.
pub fn go_near(sa: &mut R3361, center: f64, span: f64) -> Res<()> {
    if span <= LOCKS.0 || span > LOCKS.1 {
        return Ok(());
    }
    stop_in(sa, &format!("CF{} SP1MZ RB30KZ VB30KZ AS", freq_code(center.round())))
}

/// A sweep over a narrow view, only for the oscillator. `code` sets that view. This takes 0.7 to 1 s.
pub fn stop_in(sa: &mut R3361, code: &str) -> Res<()> {
    if sa.sweep_only(code, || false)? { Ok(()) } else { Err(NO_END.into()) }
}

/// Where a signal is this many dB lower than at its top, on the left and on the right, in points and parts of them. None if the trace
/// ends before that.
pub fn sides_at(levels: &[f64], top: usize, below: f64) -> (Option<f64>, Option<f64>) {
    let cut = levels[top] - below;
    // between a point above the cut and its neighbor below it
    let cross = |high: usize, low: usize| low as f64 + (cut - levels[low]) / (levels[high] - levels[low]) * (high as f64 - low as f64);
    let left = (0..top).rev().find(|i| levels[*i] <= cut).map(|low| cross(low + 1, low));
    (left, (top + 1..levels.len()).find(|i| levels[*i] <= cut).map(|low| cross(low - 1, low)))
}

/// The middle of a signal: halfway between these two sides. The filter's response isn't quite the same on both, so the middle depends
/// on how far down that is.
pub fn middle_at(levels: &[f64], top: usize, below: f64) -> f64 {
    let (left, right) = sides_at(levels, top, below);
    (left.unwrap_or(0.0) + right.unwrap_or((levels.len() - 1) as f64)) / 2.0
}

/// A screen of 80 dB below a reference level in dBm.
pub fn screen((start, stop): (f64, f64), reference: f64) -> Scale {
    Scale { start, stop, reference, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" }
}

/// The level of a point on such a screen.
pub fn level(count: u16, reference: f64) -> f64 {
    reference + (f64::from(count) - TOP) / 5.0
}

/// With the highest setting, a signal that runs off the top is at least that strong.
pub fn at_least(seen: Seen) -> Seen {
    if let Seen::OffScreen(top) = seen { Seen::Peak(top) } else { seen }
}

/// The first point of a sweep in dBm that's clear of the analyzer's own spike at 0 Hz.
pub fn clear_from(sc: &Scale, levels: &[f64], rbw: f64) -> usize {
    let freqs = sc.freqs();
    let end = past_spike(&freqs, rbw, 20.0, |i| levels[i] >= sc.reference.min(SPIKE_DBM));
    freqs.partition_point(|f| *f < end).min(levels.len() - 1)
}

/// The value that a share of the others is below, from 0 to 1.
pub fn part_of(values: &[f64], share: f64) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 * share) as usize).min(v.len() - 1)]
}

pub fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

pub fn power_of(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

/// The middle of the noise, up to `reach` points around every one. Signals have to be a lot narrower than that.
pub fn floor_of(levels: &[f64], reach: usize) -> Vec<f64> {
    (0..levels.len()).map(|i| part_of(&levels[i.saturating_sub(reach)..(i + reach + 1).min(levels.len())], 0.4)).collect()
}

/// The highest point from one place to another.
pub fn top_of(levels: &[f64], (from, to): (usize, usize)) -> usize {
    (from..=to).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).expect("a range has points")
}

/// The middle one of several sweeps, for every point.
pub fn middle_of(sweeps: &[Vec<f64>]) -> Vec<f64> {
    (0..POINTS).map(|i| {
        let v: Vec<f64> = sweeps.iter().map(|s| s[i]).collect();
        // of an even number, halfway between the two in the middle
        (part_of(&v, 0.5) + part_of(&v, 0.499)) / 2.0
    }).collect()
}

/// A signal's highest point, and the first and last one around it before the level has fallen by `dip`.
#[derive(Debug, PartialEq)]
pub struct Hill {
    pub top: usize,
    pub from: usize,
    pub to: usize,
}

/// The separate signals in a trace, the strongest first, and no more than `most`. `first`: where to begin. `floor`: the middle
/// of the noise at every point. `least`: how far above that a signal has to be. `dip`: how far the level falls between two of them.
pub fn hills(levels: &[f64], first: usize, floor: &[f64], least: f64, dip: f64, most: usize) -> Vec<Hill> {
    let mut order: Vec<usize> = (first..levels.len()).filter(|i| levels[*i] >= floor[*i] + least).collect();
    order.sort_by(|a, b| levels[*b].total_cmp(&levels[*a]));
    let mut used = vec![false; levels.len()];
    let mut out = vec![];
    for top in order {
        if used[top] || out.len() == most {
            continue;
        }
        used[top] = true;
        // it counts only if the level falls on both sides before it meets a stronger one
        let falls = |to: &mut dyn Iterator<Item = usize>| {
            let mut edge = top;
            for i in to {
                if used[i] {
                    return None;
                }
                if levels[i] < levels[top] - dip {
                    break;
                }
                edge = i;
            }
            Some(edge)
        };
        let (Some(from), Some(to)) = (falls(&mut (first..top).rev()), falls(&mut (top + 1..levels.len()))) else { continue };
        let side = |i: &usize| levels[*i] > (levels[top] - 5.0 - dip).max(floor[*i] + 4.0);
        let (a, b) = ((first..from).rev().take_while(side).last().unwrap_or(from), (to + 1..levels.len()).take_while(side).last().unwrap_or(to));
        used[a..=b].fill(true);
        out.push(Hill { top, from, to });
    }
    out
}

/// For the page: whether a measurement is running, how far it is, and how the last one ended.
pub struct Task {
    now: Mutex<Progress>,
    cancel: AtomicBool,
    /// Someone has done what they were asked to.
    go: AtomicBool,
}

struct Progress {
    state: &'static str,
    what: &'static str,
    /// For the noise finder: which one, and whether it's on (0), off (1) or on again (2).
    gadget: (u64, usize),
    /// For the transmitter check: what someone should do now.
    note: &'static str,
    share: f64,
    /// If it consists of several parts: which share of all the work this one is, from where to where.
    part: (f64, f64),
    /// What it has brought so far, for the page.
    seen: Value,
    /// When the part began that `share` tells about.
    began: Instant,
    trouble: Option<String>,
}

impl Default for Task {
    fn default() -> Self {
        Self { now: Mutex::new(Progress { state: "idle", what: "", gadget: (0, 0), note: "", share: 0.0, part: (0.0, 1.0), seen: Value::Null, began: Instant::now(), trouble: None }), cancel: AtomicBool::new(false), go: AtomicBool::new(false) }
    }
}

impl Task {
    pub fn running(&self) -> bool {
        lock(&self.now).state == "running"
    }

    /// Whether that's what is running, or what ran last.
    pub fn is(&self, what: &str) -> bool {
        lock(&self.now).what == what
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// From now on it counts as running. `end` has to follow.
    pub fn begin(&self, what: &'static str, gadget: (u64, usize)) {
        self.cancel.store(false, Ordering::Relaxed);
        *lock(&self.now) = Progress { state: "running", what, gadget, note: "", share: 0.0, part: (0.0, 1.0), seen: Value::Null, began: Instant::now(), trouble: None };
    }

    pub fn say(&self, note: &'static str) {
        lock(&self.now).note = note;
    }

    pub fn show(&self, seen: Value) {
        lock(&self.now).seen = seen;
    }

    /// Someone says that they are ready.
    pub fn go(&self) {
        self.go.store(true, Ordering::Relaxed);
    }

    /// Whether someone has said that since the last time.
    pub fn went(&self) -> bool {
        self.go.swap(false, Ordering::Relaxed)
    }

    /// What `done` tells about from now on.
    pub fn part(&self, from: f64, to: f64) {
        lock(&self.now).part = (from, to);
    }

    /// How much of the work is done, from 0 to 1. The time that's left is reckoned from the first call on.
    pub fn done(&self, share: f64) {
        let mut p = lock(&self.now);
        let share = p.part.0 + (p.part.1 - p.part.0) * share;
        if p.share == 0.0 && share == 0.0 {
            p.began = Instant::now();
        }
        p.share = share;
    }

    /// What it brought has to be in its place before this: pages fetch it as soon as they see that it's done.
    pub fn end<T>(&self, res: &Res<Option<T>>) {
        let mut p = lock(&self.now);
        (p.state, p.trouble) = match res {
            Ok(Some(_)) => ("done", None),
            Ok(None) => ("stopped", None),
            Err(e) => ("error", Some(e.clone())),
        };
    }

    pub fn json(&self) -> Value {
        let p = lock(&self.now);
        let left = (p.state == "running" && p.share > 0.0).then(|| (p.began.elapsed().as_secs_f64() / p.share * (1.0 - p.share)).ceil());
        json!({"state": p.state, "what": p.what, "id": p.gadget.0, "step": p.gadget.1, "note": p.note, "share": p.share, "left": left, "trouble": p.trouble, "seen": p.seen})
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::prologix::Bus;
    use crate::r3361::status;
    use std::collections::HashMap;
    use std::sync::Arc;

    type See = Box<dyn FnMut(&Air) -> Vec<f64> + Send>;

    /// An analyzer for tests. It keeps what was set, and `trace` knows what it sees with that.
    pub struct Air {
        pub set: HashMap<String, f64>,
        pub trace: See,
        pub sweeps: usize,
        /// Called at the start of every single sweep, with how many there were.
        pub on_sweep: Box<dyn Fn(usize) + Send>,
        pub sent: Vec<String>,
        pub model: &'static str,
        /// The attenuator stays there, whatever it's told.
        pub stuck: Option<f64>,
        /// Its sweep stands still, until so many more times the span is set.
        pub stands: usize,
        /// Center and span of the last sweep, and by how much everything in it was too far to the right.
        pub tuned: ((f64, f64), f64),
    }

    pub struct Sim(pub Arc<Mutex<Air>>);

    /// How many dB each of the 8 parts of its screen can have, in the order of its numbers for them.
    const SCALES: [f64; 4] = [10.0, 5.0, 2.0, 1.0];

    impl Air {
        pub fn of(&self, k: &str) -> f64 {
            self.set[k]
        }

        /// How far a point is from the center, as a share of the span.
        pub fn share(i: usize) -> f64 {
            i as f64 / (POINTS - 1) as f64 - 0.5
        }

        /// What a point really shows.
        pub fn at(&self, i: usize) -> f64 {
            self.of("CF") - self.tuned.1 + Self::share(i) * self.of("SP")
        }

        /// The oscillator, for another sweep. It takes a while if it wasn't right there. The real one is right more often than this.
        fn tune(&mut self) {
            let (now, (last, off)) = ((self.of("CF"), self.of("SP")), self.tuned);
            let there = (last.0 - now.0).abs() < 1.0 && last.1 <= 500e6;
            let off = if now.1 <= 2e6 || now.1 > 500e6 || there && off == 0.0 { 0.0 } else if last == now { (off - 0.7e6).max(0.0) } else { 5.8e6 };
            self.tuned = (now, off);
        }

        /// The analyzer's own noise, a little of it up and down.
        pub fn noise(&self, i: usize) -> f64 {
            -92.0 + self.of("AT") - 10.0 + (i * 7 % 5) as f64 / 2.0
        }

        /// How far below its peak a signal is at `f`. The filter is 60 dB down after 5 bandwidths, and a point has the
        /// highest of what's up to halfway to the next ones.
        pub fn filter(&self, f: f64, signal: f64) -> f64 {
            60.0 * (((f - signal).abs() - self.of("SP") / 1400.0).max(0.0) / self.of("RB") / 5.0).powi(2)
        }
    }

    /// An analyzer with everything at 1 GHz, and what it sees.
    pub fn analyzer(att: f64, trace: impl FnMut(&Air) -> Vec<f64> + Send + 'static) -> (R3361, Arc<Mutex<Air>>) {
        let set = [("CF", 1e9), ("SP", 5e6), ("RE", 0.0), ("AT", att), ("RB", 30e3), ("VB", 30e3), ("SW", 0.05), ("CL", 0.0), ("TM", 0.0), ("SPM", 0.0), ("DD", 0.0), ("BA", 0.0), ("quasi", 0.0), ("CN", 0.0), ("counts", 30e6), ("idle", 0.0)].map(|(k, v)| (k.to_string(), v));
        let air = Arc::new(Mutex::new(Air { set: HashMap::from(set), trace: Box::new(trace), sweeps: 0, on_sweep: Box::new(|_| {}), sent: vec![], model: "R3261A", stuck: None, stands: 0, tuned: ((1e9, 5e6), 0.0) }));
        (R3361::new(Box::new(Sim(air.clone())), 8).unwrap(), air)
    }

    impl Sim {
        fn see(&self) -> Vec<f64> {
            let mut a = lock(&self.0);
            let mut trace = std::mem::replace(&mut a.trace, Box::new(|_| vec![]));
            let levels = trace(&a);
            a.trace = trace;
            levels
        }
    }

    impl Bus for Sim {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(Some(if lock(&self.0).of("idle") == 1.0 { 0 } else { status::SWEEP_DONE })) }
        fn write(&mut self, line: &str) -> Res<()> {
            let mut a = lock(&self.0);
            a.sent.push(line.into());
            for c in line.split(' ') {
                let (name, number) = c.split_at(c.find(|c: char| c == '-' || c.is_ascii_digit()).unwrap_or(c.len()));
                let digits = number.trim_end_matches(char::is_alphabetic);
                if let (Ok(v), true) = (digits.parse::<f64>(), name != "QP") {
                    a.set.insert(name.into(), v * match &number[digits.len()..] { "GZ" => 1e9, "MZ" => 1e6, "KZ" => 1e3, "MS" => 1e-3, _ => 1.0 });
                    if name == "RB" { a.set.extend(["BA", "quasi"].map(|k| (k.to_string(), 0.0))); }
                    if name == "TGL" { a.set.insert("TG".into(), 1.0); }
                    if name == "DD" { a.set.insert(name.into(), SCALES.iter().position(|d| *d == v).expect("it has that scale") as f64); }
                    if name == "SP" { a.stands = a.stands.saturating_sub(1); }
                    if let Some(att) = a.stuck { a.set.insert("AT".into(), att); }
                    // while the attenuator is set by hand, the reference level can't be higher than 10 dB below it
                    let most = a.of("AT") - 10.0;
                    if a.of("RE") > most { a.set.insert("RE".into(), most); }
                }
                if let Some(n) = ["QP0", "QP1", "QP2"].iter().position(|q| *q == c) {
                    a.set.extend([("RB", [200.0, 9e3, 120e3][n]), ("BA", 0.0), ("quasi", 1.0)].map(|(k, v)| (k.to_string(), v)));
                }
                let (k, v) = match c {
                    // these filters stay, even after `QF`, and then `BA?` is wrong
                    "QN" => {
                        a.set.extend([("RB", 120e3), ("VB", 1e6)].map(|(k, v)| (k.to_string(), v)));
                        ("quasi", 1.0)
                    }
                    "BA" => ("BA", if a.of("quasi") == 1.0 { a.of("BA") } else { 1.0 }),
                    "VA" => ("VB", a.of("RB")),
                    "CNF" => ("CN", 0.0),
                    "CLN" => ("CL", 1.0),
                    "CLF" => ("CL", 0.0),
                    "SI" => ("TM", 5.0),
                    "LI" => ("TM", 1.0),
                    "FR" => ("TM", 0.0),
                    "ZS" => ("SPM", 3.0),
                    "LS" => ("SPM", 0.0),
                    "AS" => ("SW", (6.2 * a.of("SP") / a.of("RB") / a.of("VB")).max(0.05)),
                    "DTN" => ("DM", 0.0),
                    "DTP" => ("DM", 1.0),
                    "DTG" => ("DM", 2.0),
                    "DTS" => ("DM", 3.0),
                    "TG" => ("TG", 1.0),
                    "TGF" => ("TG", 0.0),
                    "SR" => {
                        let idle = a.stands > 0;
                        a.set.insert("idle".into(), f64::from(u8::from(idle)));
                        if idle { continue; }
                        a.tune();
                        a.sweeps += 1;
                        (a.on_sweep)(a.sweeps);
                        continue;
                    }
                    _ => continue,
                };
                a.set.insert(k.into(), v);
            }
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            // the marker is on the highest point. The counter knows better where that is
            if ["MF?", "MFL?"].contains(&q) {
                let levels = self.see();
                let a = lock(&self.0);
                let top = top_of(&levels, (0, POINTS - 1));
                let f = a.of("CF") + Air::share(top) * a.of("SP");
                return Ok(match (q, a.of("CN") > 0.0) { ("MFL?", _) => format!("{f},{}", levels[top]), (_, true) => a.of("counts").to_string(), _ => f.to_string() });
            }
            let a = lock(&self.0);
            let span = if a.of("SPM") == 3.0 { 0.0 } else { a.of("SP") };
            Ok(match q {
                "TYP?" => a.model.into(),
                "FA?" => (a.of("CF") - span / 2.0).to_string(),
                "FB?" => (a.of("CF") + span / 2.0).to_string(),
                "SP?" => span.to_string(),
                "RL?" => a.of("RE").to_string(),
                "DV?" => if a.of("DD") > 0.0 { "2" } else { "0" }.into(),
                "TA?" => "00".into(),
                "TB?" => "20".into(),
                _ => a.set.get(q.trim_end_matches('?')).unwrap_or(&0.0).to_string(),
            })
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            let levels = self.see();
            let a = lock(&self.0);
            // like the real one: 8 divisions at 10 dB each, but 10 of every finer kind
            let by = match SCALES[a.of("DD") as usize] { 10.0 => 5.0, fine => TOP / (10.0 * fine) };
            Ok(levels.iter().flat_map(|l| ((((l - a.of("RE")) * by + TOP).round().clamp(0.0, 450.0)) as u16).to_be_bytes()).collect())
        }
    }

    #[test]
    fn sweeps_that_do_not_begin() {
        let limits = Limits { floor: 10.0, judge: &|_, _| None, cancelled: &|| false };
        let sweep = |stands: usize| {
            let (mut sa, air) = analyzer(10.0, |a| vec![-50.0 - a.of("CF") / 1e9; POINTS]);
            lock(&air).stands = stands;
            let counts = limits.sweep(&mut sa, "CF2GZ").map(|c| c[0]);
            let a = lock(&air);
            (counts, a.sweeps, a.of("SP"))
        };
        // the second try gets it going again, with everything that was sent for the first one, and in the same view
        assert!(matches!(sweep(1), (Ok(140), 1, 5e6)));
        assert!(matches!(sweep(2), (Err(Stop::Failed(why)), 0, 5e6) if why.contains("didn't report the end")));
    }

    #[test]
    fn jumps_to_another_view() {
        let (mut sa, air) = analyzer(10.0, |_| vec![-50.0; POINTS]);
        sa.cmd("SI").unwrap();
        // how far off the first sweep there is, and how many it took
        let mut jump = |center: f64, span: f64, careful: bool| {
            let before = lock(&air).sweeps;
            if careful { go_near(&mut sa, center, span).unwrap(); }
            sa.cmd(&format!("CF{} SP{} RB100KZ VB100KZ AS", freq_code(center), freq_code(span))).unwrap();
            assert!(sa.single_sweep().unwrap() && (sa.num("CF?").unwrap(), sa.num("SP?").unwrap()) == (center, span));
            let a = lock(&air);
            (a.tuned.1, a.sweeps - before)
        };
        assert_eq!(jump(1.3e9, 2.6e9, false), (0.0, 1));
        assert_eq!(jump(50e6, 100e6, false), (5.8e6, 1), "that's what it's for");
        // from anywhere, to the next place, far away, with everything on the screen, back, and to a narrow one
        for (center, span, sweeps) in [(50e6, 100e6, 2), (55e6, 100e6, 2), (915e6, 5e6, 2), (1.3e9, 2.6e9, 1), (1.3e9, 400e6, 2), (433e6, 2e6, 1), (440e6, 20e6, 2)] {
            assert_eq!(jump(center, span, true), (0.0, sweeps), "{center} {span}");
        }
    }

    #[test]
    fn a_usual_filter_after_quasi_peak() {
        let (mut sa, air) = analyzer(10.0, |_| vec![-50.0; POINTS]);
        for code in ["QN QF", "QP1"] {
            sa.set("rbw", Val::Auto).unwrap();
            sa.cmd(code).unwrap();
            assert_eq!(lock(&air).of("quasi"), 1.0);
            sa.set("rbw", Val::Auto).unwrap();
            assert_eq!(["quasi", "BA"].map(|k| lock(&air).of(k)), [0.0, 1.0], "after {code}");
        }
    }

    #[test]
    fn middles_and_shares() {
        let v: Vec<f64> = (0..100).map(f64::from).collect();
        assert_eq!((part_of(&v, 0.0), part_of(&v, 0.25), part_of(&v, 1.0)), (0.0, 25.0, 99.0));
        let flat = |l: f64| vec![l; POINTS];
        assert_eq!(middle_of(&[flat(-5.0), flat(1.0), flat(-90.0)])[0], -5.0);
        assert_eq!(middle_of(&[flat(-5.0), flat(1.0), flat(-90.0), flat(-9.0)])[700], -7.0);
    }

    #[test]
    fn sweeps_are_clear_of_the_spike() {
        // 43 kHz from point to point. What's at 0 Hz shows up at 300 kHz, and hides everything up to 20 filter widths from there
        let (sc, mut l) = (screen((0.0, 30e6), REF), vec![-90.0; POINTS]);
        assert_eq!(clear_from(&sc, &l, 10e3), 6);
        l[6..=8].copy_from_slice(&[-40.0, -10.0, -15.0]);
        assert_eq!(clear_from(&sc, &l, 10e3), 14);
        assert_eq!(clear_from(&screen((88e6, 108e6), REF), &l, 10e3), 0, "it isn't there");
        assert_eq!(clear_from(&screen((0.0, 1e6), REF), &l, 1e6), POINTS - 1, "and here, it's everywhere");
    }

    #[test]
    fn middle_of_a_signal() {
        for (at, slow) in [(350.0, 1.0), (350.4, 1.0), (70.0, 1.0), (630.0, 1.0), (350.0, 1.3)] {
            // it rises faster than it falls
            let hill: Vec<f64> = (0..POINTS).map(|i| (-20.0 - 1.5 * ((i as f64 - at) / if i as f64 > at { slow } else { 1.0 }).powi(2)).max(-90.0)).collect();
            let m = [5.0, 20.0].map(|below| middle_at(&hill, f64::round(at) as usize, below) - at);
            assert!(if slow > 1.0 { m[0] > 0.2 && m[1] > m[0] + 0.2 } else { m[0].abs() < 0.1 && m[1].abs() < 0.1 }, "{at}: {m:?}");
        }
    }

    #[test]
    fn hills_are_signals_once() {
        let mut l = vec![-90.0; 100];
        // a wide one with noise on it, a narrow one with skirts, one on the skirt of that, and one at the very end
        for (i, v) in l.iter_mut().enumerate().take(40).skip(10) { *v = -50.0 - (i * 7 % 5) as f64 / 2.0; }
        for (i, v) in [(60, -70.0), (61, -55.0), (62, -30.0), (63, -55.0), (64, -62.0), (65, -60.0), (66, -75.0), (99, -60.0)] { l[i] = v; }
        let floor = [-90.0; 100];
        let found = hills(&l, 0, &floor, 8.0, 5.0, 40);
        assert_eq!(found.iter().map(|h| h.top).collect::<Vec<_>>(), [62, 10, 99]);
        assert_eq!((found[1].from, found[1].to), (10, 39));
        assert!(hills(&l, 63, &floor, 8.0, 5.0, 40).iter().all(|h| h.top != 62), "what's before `first` doesn't count");
        assert_eq!((hills(&l, 0, &floor, 35.0, 5.0, 40).len(), hills(&l, 0, &floor, 8.0, 5.0, 1).len()), (2, 1));
    }

    #[test]
    fn how_a_task_ends() {
        let t = Task::default();
        assert!(!t.running());
        t.begin("test", (0, 0));
        t.done(0.5);
        assert!(t.running() && !t.cancelled() && t.json()["left"].is_number());
        t.stop();
        assert!(t.running() && t.cancelled());
        t.end(&Ok(None::<u8>));
        assert_eq!((t.running(), t.json()["state"].as_str()), (false, Some("stopped")));
        t.begin("test", (0, 0));
        assert!(!t.cancelled());
        t.end(&Ok(Some(3)));
        assert_eq!(t.json()["state"], "done");
        t.begin("test", (0, 0));
        t.end(&Err::<Option<u8>, _>("oh".into()));
        assert_eq!(t.json()["trouble"], "oh");
    }
}
