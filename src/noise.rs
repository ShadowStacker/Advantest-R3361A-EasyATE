//! The noise finder: which gadget makes the radio noise? It measures with the gadget on, with it off, and once more with
//! it on. What's clearly different, and comes back, is from the gadget.
use crate::measure::{clear_from, go_near, screen, settle, Limits, Task, ATT, REF};
use crate::prologix::Res;
use crate::r3361::{freq_code, max_hz, Val, R3361};
use crate::saved::Setup;
use serde_json::{json, Value};

/// Everything, in parts that fit into a sweep each. Most of what gadgets make is in the first two.
const ALL: [f64; 4] = [0.0, 30e6, 230e6, 1000e6];
/// Sweeps of every part. Noise is different in each, so their average tells more than a single one.
const SWEEPS: usize = 6;
/// With narrower ones, sweeps get too slow.
const RBWS: [f64; 5] = [10e3, 30e3, 100e3, 300e3, 1e6];
/// Noise covers a lot more than this, so a closer look tells nothing about it.
const NARROWEST: f64 = 1e6;

/// Smaller differences than this many dB aren't worth telling.
const LEAST: f64 = 3.0;
/// And they have to be this many times as big as they would be by chance.
const SURE: f64 = 5.0;
/// Noise often covers many points, each by a few dB only. So look at averages of this many as well.
const WINDOWS: [usize; 4] = [1, 5, 21, 61];
/// Different points with no more than this many others between them belong together.
const GAP: usize = 14;
/// Tests that are kept.
const KEPT: usize = 20;

/// What was measured in one part of the spectrum.
pub struct Part {
    start: f64,
    stop: f64,
    rbw: f64,
    vbw: f64,
    sweep: f64,
    /// The average level of every point, and how sure that is: the variance of the average.
    levels: Vec<f64>,
    doubt: Vec<f64>,
    /// The first point that's clear of the analyzer's own spike at 0 Hz.
    clear: usize,
}

impl Part {
    fn new(range: (f64, f64), [rbw, vbw, sweep]: [f64; 3], sweeps: &[Vec<f64>]) -> Self {
        let n = sweeps.len() as f64;
        let points = 0..sweeps[0].len();
        let levels: Vec<f64> = points.clone().map(|i| sweeps.iter().map(|s| s[i]).sum::<f64>() / n).collect();
        let doubt = points.map(|i| sweeps.iter().map(|s| (s[i] - levels[i]).powi(2)).sum::<f64>() / (n - 1.0).max(1.0) / n).collect();
        let clear = sweeps.iter().map(|s| clear_from(&screen(range, REF), s, rbw)).max().unwrap_or(0);
        Self { start: range.0, stop: range.1, rbw, vbw, sweep, levels, doubt, clear }
    }

    fn step(&self) -> f64 {
        (self.stop - self.start) / (self.levels.len() - 1) as f64
    }
}

/// A range of points where something is different.
#[derive(Clone, Debug, PartialEq)]
struct Change {
    from: usize,
    to: usize,
    /// Where it's most different, and by how much: more than 0 if there's more with the gadget on.
    top: usize,
    by: f64,
}

/// The average of the points around each one.
fn smooth(v: &[f64], width: usize) -> Vec<f64> {
    let mut sums = vec![0.0];
    for x in v {
        sums.push(sums[sums.len() - 1] + x);
    }
    (0..v.len()).map(|i| {
        let (a, b) = (i.saturating_sub(width / 2), (i + width / 2 + 1).min(v.len()));
        (sums[b] - sums[a]) / (b - a) as f64
    }).collect()
}

/// What's clearly different between two measurements of the same part.
fn changes(on: &Part, off: &Part) -> Vec<Change> {
    let n = on.levels.len();
    let plain: Vec<f64> = on.levels.iter().zip(&off.levels).map(|(a, b)| a - b).collect();
    // on the steep sides of a strong signal, levels are far apart if the frequencies are only a point off
    let around = |l: &[f64], i: usize| l[i.saturating_sub(1)..(i + 2).min(n)].iter().copied().fold(f64::MIN, f64::max);
    let careful: Vec<f64> = (0..n).map(|i| (on.levels[i] - around(&off.levels, i)).max(0.0) - (off.levels[i] - around(&on.levels, i)).max(0.0)).collect();
    // the spike at 0 Hz isn't in the same place every time
    let clear = on.clear.max(off.clear);
    let past = |i: usize, v: f64| if i < clear { 0.0 } else { v };
    let careful: Vec<f64> = careful.into_iter().enumerate().map(|(i, c)| past(i, c)).collect();
    let plain: Vec<f64> = plain.iter().zip(&careful).enumerate().map(|(i, (p, c))| past(i, p.clamp(c - LEAST, c + LEAST))).collect();
    // a few sweeps tell little about how much a single point changes by itself, so its surroundings count as well
    let doubt: Vec<f64> = (0..n).map(|i| on.doubt[i.max(clear)] + off.doubt[i.max(clear)]).collect();
    let doubt: Vec<f64> = smooth(&doubt, 5).into_iter().zip(smooth(&doubt, 41)).map(|(a, b)| a.max(b)).collect();
    // a wide window is for noise that covers most of it. A single strong signal shouldn't make up for all the others
    let limited: Vec<f64> = plain.iter().map(|d| d.clamp(-2.0 * LEAST, 2.0 * LEAST)).collect();
    let mut sign = vec![0.0; n];
    for width in WINDOWS {
        let difference = if width < 10 { &careful } else { &limited };
        // points that are closer together than the filter is wide aren't independent
        let independent = (width as f64 * on.step() / on.rbw).clamp(1.0, width as f64);
        for (i, (d, v)) in smooth(difference, width).into_iter().zip(smooth(&doubt, width)).enumerate() {
            if d.abs() >= LEAST && d.abs() >= SURE * (v / independent).sqrt() {
                for k in i.saturating_sub(width / 2)..(i + width / 2 + 1).min(n) {
                    if difference[k] * d.signum() >= LEAST / 2.0 {
                        sign[k] = d.signum();
                    }
                }
            }
        }
    }
    let mut found: Vec<Change> = vec![];
    for i in (0..n).filter(|i| sign[*i] != 0.0) {
        match found.last_mut().filter(|c| i - c.to <= GAP + 1 && c.by == sign[i]) {
            Some(c) => c.to = i,
            None => found.push(Change { from: i, to: i, top: i, by: sign[i] }),
        }
    }
    // the averages of a wide window can mark single points at its edge that are only a little higher by chance
    let five = smooth(&plain, 5);
    for c in &mut found {
        let holds = |i: &usize| five[*i] * c.by >= LEAST / 2.0 || careful[*i] * c.by >= LEAST;
        (c.from, c.to) = ((c.from..=c.to).find(holds).unwrap_or(c.from), (c.from..=c.to).rev().find(holds).unwrap_or(c.to));
    }
    let mean = |v: &[f64], c: &Change| v[c.from..=c.to].iter().sum::<f64>() / (c.to - c.from + 1) as f64;
    found.retain(|c| {
        let independent = ((c.to - c.from + 1) as f64 * on.step() / on.rbw).clamp(1.0, (c.to - c.from + 1) as f64);
        let d = mean(if c.to - c.from < 4 { &careful } else { &plain }, c).abs();
        d >= LEAST / 1.5 && d >= SURE * (mean(&doubt, c) / independent).sqrt()
    });
    for c in &mut found {
        let of = if c.to - c.from >= 4 { &five } else { &careful };
        c.top = (c.from..=c.to).max_by(|a, b| (of[*a] * c.by).total_cmp(&(of[*b] * c.by))).unwrap_or(c.from);
        c.by = of[c.top];
    }
    found
}

/// Whether at least half of a difference is there again.
fn came_back(c: &Change, on: &Part, off: &Part, again: &Part) -> bool {
    let sum = |a: &Part| (c.from.max(again.clear)..=c.to).map(|i| a.levels[i] - off.levels[i]).sum::<f64>();
    again.clear <= c.to && sum(again) * c.by.signum() >= 0.5 * sum(on) * c.by.signum()
}

/// One gadget.
struct Test {
    id: u64,
    name: String,
    began: f64,
    /// What to look at, unless it's everything.
    range: Option<(f64, f64)>,
    /// With it on, with it off, and on again.
    states: [Option<Vec<Part>>; 3],
}

impl Test {
    /// `traces`: with the levels, for the plot.
    fn json(&self, traces: bool) -> Value {
        let [on, off, again] = &self.states;
        let mut found = vec![];
        if let (Some(on), Some(off)) = (on, off) {
            for (n, (a, b)) in on.iter().zip(off).enumerate() {
                let f = |i: usize| a.start + i as f64 * a.step();
                found.extend(changes(a, b).iter().map(|c| json!({
                    "part": n, "lo": f(c.from), "hi": f(c.to), "f": f(c.top), "by": c.by, "on": a.levels[c.top], "off": b.levels[c.top],
                    "back": again.as_ref().map(|p| came_back(c, a, b, &p[n])),
                })));
            }
        }
        let mut v = json!({"id": self.id, "name": self.name, "at": self.began, "all": self.range.is_none(), "have": self.states.iter().filter(|s| s.is_some()).count(), "changes": found});
        if let (true, Some(on)) = (traces, on) {
            let trace = |s: &Option<Vec<Part>>, n: usize| s.as_ref().map(|p| p[n].levels.clone());
            v["parts"] = on.iter().enumerate().map(|(n, p)| json!({
                "start": p.start, "stop": p.stop, "rbw": p.rbw, "vbw": p.vbw, "sweep": p.sweep, "ref": REF, "att": ATT,
                "on": p.levels, "off": trace(off, n), "again": trace(again, n),
            })).collect();
        }
        v
    }
}

/// The gadgets that were tested. They're gone when the program ends.
#[derive(Default)]
pub struct Finder {
    tests: Vec<Test>,
    last: u64,
}

impl Finder {
    pub fn json(&self) -> Value {
        self.tests.iter().map(|t| t.json(false)).collect()
    }

    pub fn traces(&self, id: u64) -> Res<Value> {
        Ok(self.tests.iter().find(|t| t.id == id).ok_or("that test isn't there any more")?.json(true))
    }

    /// Begin with another gadget, which is on now.
    pub fn begin(&mut self, name: &str, range: Option<(f64, f64)>, max: f64, now: f64) -> Res<u64> {
        if let Some((a, b)) = range {
            if !(a >= 0.0 && a < b && b <= max) {
                return Err(format!("the range must be between 0 and {} GHz", max / 1e9));
            }
            if b - a < NARROWEST {
                return Err("that's too narrow for the noise finder. Zoom out to 1 MHz or more, or measure everything".into());
            }
        }
        self.tests.retain(|t| t.states[1].is_some()); // with one measurement, there's nothing to see
        self.last += 1;
        self.tests.push(Test { id: self.last, name: name.trim().into(), began: now, range, states: [None, None, None] });
        self.tests.drain(..self.tests.len().saturating_sub(KEPT));
        Ok(self.last)
    }

    /// What's measured next of a gadget. `state`: 0 for on, 1 for off, 2 for on again.
    pub fn next(&self, id: u64, state: usize) -> Res<Option<(f64, f64)>> {
        let t = self.tests.iter().find(|t| t.id == id).ok_or("that test isn't there any more")?;
        if state > 2 || t.states[..state].iter().any(Option::is_none) {
            return Err("the measurement before that is missing".into());
        }
        Ok(t.range)
    }

    /// A new measurement takes the place of an older one, and those after it are of no use any more.
    pub fn keep(&mut self, id: u64, state: usize, parts: Vec<Part>) {
        if let Some(t) = self.tests.iter_mut().find(|t| t.id == id) {
            t.states[state] = Some(parts);
            t.states[state + 1..].fill_with(|| None);
        }
    }

    pub fn rename(&mut self, id: u64, name: &str) {
        if let Some(t) = self.tests.iter_mut().find(|t| t.id == id) {
            t.name = name.trim().chars().take(60).collect();
        }
    }

    /// Forget a gadget. Without an `id`, forget those that nothing was measured of.
    pub fn forget(&mut self, id: Option<u64>) {
        self.tests.retain(|t| id.map_or(t.states[0].is_some(), |id| t.id != id));
    }
}

/// The filter that goes with a sweep of this width. It's narrower than from point to point, but the detector catches the
/// highest level on the way from one to the next.
fn rbw_for(span: f64) -> f64 {
    RBWS.into_iter().rev().find(|r| *r <= span / 1500.0).unwrap_or(RBWS[0])
}

/// Measure a range, or everything.
pub fn measure(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, range: Option<(f64, f64)>) -> Res<Option<Vec<Part>>> {
    if limits.floor > ATT {
        return Err("a transmitter is connected, and the noise finder needs the attenuator at 10 dB".into());
    }
    limits.with_settings_back(sa, left, |sa, before| {
        let max = max_hz(&before.main.model);
        let ranges: Vec<(f64, f64)> = range.map_or_else(|| ALL.into_iter().zip(ALL.into_iter().skip(1).chain([max])).collect(), |r| vec![r]);
        limits.look_first(sa, before)?;
        let settings = |s: &mut crate::r3361::Settings| {
            let (a, b) = ranges[0];
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, REF);
            (s.center, s.span, s.span_mode) = ((a + b) / 2.0, b - a, "linear");
            (s.att, s.att_auto) = (ATT, false);
            (s.rbw, s.rbw_auto, s.vbw_auto, s.sweep_auto) = (rbw_for(b - a), false, true, true);
            (s.detector, s.trigger, s.cal) = ("posi", "single", false);
        };
        // what's added to the frequencies in the plot belongs to a range that was taken from there
        if range.is_some() { before.same_view(settings) } else { before.changed(settings) }.apply(sa, ATT, false)?;
        // the narrow filter makes the first part slow
        let weights: Vec<f64> = ranges.iter().map(|(a, b)| 0.5 + 2.0 * (b - a) / rbw_for(b - a).powi(2)).collect();
        let all: f64 = weights.iter().sum();
        let mut done = 0.0;
        task.done(0.0);
        let mut parts = vec![];
        for (n, (a, b)) in ranges.iter().enumerate() {
            let (rbw, middle) = (rbw_for(b - a), (a + b) / 2.0);
            let center = format!("CF{}", freq_code(middle));
            go_near(sa, middle, b - a)?;
            for (name, v) in [("center", Val::Num(middle)), ("span", Val::Num(b - a)), ("rbw", Val::Num(rbw)), ("vbw", Val::Auto)] {
                sa.set(name, v)?;
            }
            settle(sa)?;
            let mut sweeps = vec![];
            for i in 0..SWEEPS {
                sweeps.push(limits.careful_sweep(sa, if i == 0 { &center } else { "" }, (*a, *b), rbw)?);
                task.done((done + weights[n] * (i + 1) as f64 / SWEEPS as f64) / all);
            }
            done += weights[n];
            parts.push(Part::new((*a, *b), [rbw, sa.num("VB?")?, sa.sweep], &sweeps));
        }
        Ok(parts)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};
    use crate::r3361::POINTS;
    use std::sync::{Arc, Mutex};

    /// Noise as the positive peak detector shows it: about 2 dB up and down, never the same twice.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f64 {
            (0..4).map(|_| {
                self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (self.0 >> 40) as f64 / (1u64 << 24) as f64 - 0.5
            }).sum::<f64>() * 3.6
        }
    }

    fn part(dice: &mut Dice, level: impl Fn(usize) -> f64) -> Part {
        let sweeps: Vec<Vec<f64>> = (0..SWEEPS).map(|_| (0..POINTS).map(|i| level(i) + dice.roll()).collect()).collect();
        Part::new((30e6, 230e6), [100e3, 100e3, 0.05], &sweeps)
    }

    #[test]
    fn chance_makes_no_difference() {
        let mut dice = Dice(1);
        for n in 0..60 {
            // signals with steep sides that are a point off, as the analyzer's are now and then
            let air = |by: usize| move |i: usize| if (i + by) % 90 < 3 { -40.0 } else { -80.0 + (i / 100) as f64 };
            let (a, b) = (part(&mut dice, air(0)), part(&mut dice, air(n % 2)));
            assert_eq!(changes(&a, &b), [], "{n}");
        }
    }

    #[test]
    fn it_finds_lines_and_hills() {
        let mut dice = Dice(7);
        for _ in 0..20 {
            let off = part(&mut dice, |i| if i == 500 { -60.0 } else { -80.0 });
            // 4 dB more over a wide range, a single line, and one that's there only with the gadget off
            let on = part(&mut dice, |i| match i { 100..300 => -76.0, 400 => -65.0, _ => -80.0 });
            let c = changes(&on, &off);
            assert_eq!(c.len(), 3, "{c:?}");
            assert!(c.iter().all(|c| c.by.abs() >= 3.0));
            assert!(c[0].from.abs_diff(100) < 6 && c[0].to.abs_diff(299) < 6 && (3.0..8.0).contains(&c[0].by), "{c:?}");
            assert!(c[1].top == 400 && (12.0..18.0).contains(&c[1].by) && c[1].to - c[1].from < 3, "{c:?}");
            assert!(c[2].top == 500 && c[2].by < -15.0, "{c:?}");
            // however strong one is, only its own points count
            let c = changes(&part(&mut dice, |i| if (400..404).contains(&i) { -45.0 } else { -80.0 }), &part(&mut dice, |_| -80.0));
            assert!(c.len() == 1 && c[0].from >= 397 && c[0].to <= 406, "{c:?}");
            let c = changes(&on, &off);
            // on again: the hill comes back, the line doesn't
            let again = part(&mut dice, |i| match i { 100..300 => -76.0, _ => -80.0 });
            assert_eq!([0, 1, 2].map(|n| came_back(&c[n], &on, &off, &again)), [true, false, true]);
        }
    }

    #[test]
    fn neighbors_in_a_narrow_span_say_the_same() {
        // the filter is 4 points wide, so noise goes up and down in hills of that width
        let mut dice = Dice(3);
        let mut quiet = || {
            let sweeps: Vec<Vec<f64>> = (0..SWEEPS).map(|_| {
                let r: Vec<f64> = (0..POINTS / 4 + 2).map(|_| 1.5 * dice.roll()).collect();
                (0..POINTS).map(|i| -80.0 + r[i / 4] + (r[i / 4 + 1] - r[i / 4]) * (i % 4) as f64 / 4.0).collect()
            }).collect();
            Part::new((100e6, 100.5e6), [3e3, 3e3, 0.05], &sweeps)
        };
        for n in 0..60 {
            assert_eq!(changes(&quiet(), &quiet()), [], "{n}");
        }
    }

    /// A gadget with noise around 60 MHz, a radio station, and the analyzer's own spike, which isn't quite at 0 Hz.
    fn see(a: &Air, on: bool, spike: f64) -> Vec<f64> {
        (0..POINTS).map(|i| {
            let f = a.at(i);
            let hill = if on && (50e6..75e6).contains(&f) { -75.0 } else { -120.0 };
            (-30.0 - a.filter(f, 98e6)).max(3.0 + a.of("AT") - a.filter(f, spike)).max(a.noise(i)).max(hill)
        }).collect()
    }

    fn run(finder: &mut Finder, id: u64, state: usize, on: bool, floor: f64) -> (Value, Arc<Mutex<Air>>) {
        let (mut sa, air) = analyzer(10.0, move |a| see(a, on, [300e3, -100e3, 450e3][state]));
        let task = Task::default();
        task.begin("noise", (1, 0));
        let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
        let limits = Limits { floor, judge: &judge, cancelled: &|| task.cancelled() };
        let range = finder.next(id, state).unwrap();
        let res = measure(&mut sa, &limits, &task, &mut None, range);
        task.end(&res);
        if let Ok(Some(parts)) = res {
            finder.keep(id, state, parts);
        }
        (task.json(), air)
    }

    #[test]
    fn a_gadget_from_on_to_on_again() {
        let mut f = Finder::default();
        let id = f.begin(" Desk lamp ", None, 2.6e9, 5.0).unwrap();
        assert!(f.next(id, 1).is_err(), "one after the other");
        for (state, on) in [(0, true), (1, false), (2, true)] {
            let (task, air) = run(&mut f, id, state, on, 10.0);
            assert_eq!((task["state"].as_str(), task["share"].as_f64().map(|s| s.round())), (Some("done"), Some(1.0)), "{task}");
            assert_eq!(["CF", "SP", "RE", "AT", "RB", "TM"].map(|k| lock(&air).set[k]), [1e9, 5e6, 0.0, 10.0, 30e3, 0.0]);
        }
        let t = f.traces(id).unwrap();
        assert_eq!((t["name"].as_str(), t["have"].as_u64(), t["all"].as_bool(), t["parts"].as_array().unwrap().len()), (Some("Desk lamp"), Some(3), Some(true), 4));
        assert_eq!([&t["parts"][0]["rbw"], &t["parts"][1]["rbw"], &t["parts"][3]["stop"]].map(|v| v.as_f64().unwrap()), [10e3, 100e3, 2.6e9]);
        let c = t["changes"].as_array().unwrap();
        assert_eq!(c.len(), 1, "{c:?}");
        let n = |k: &str| c[0][k].as_f64().unwrap();
        assert!(c[0]["part"] == 1 && c[0]["back"] == true && (n("lo") - 50e6).abs() < 1e6 && (n("hi") - 75e6).abs() < 1e6 && n("by") > 4.0, "{c:?}");
        // off once more: what came after it is gone
        run(&mut f, id, 1, true, 10.0);
        let t = f.json();
        assert_eq!((t[0]["have"].as_u64(), t[0]["changes"].as_array().map(Vec::len)), (Some(2), Some(0)));
        f.forget(Some(id));
        assert_eq!(f.json(), json!([]));
    }

    #[test]
    fn a_range_from_the_plot() {
        let mut f = Finder::default();
        for range in [(1e9, 3e9), (f64::NAN, 1e9), (5e6, 5e6), (5e6, 5.9e6)] {
            assert!(f.begin("", Some(range), 2.6e9, 0.0).is_err());
        }
        let id = f.begin("", Some((40e6, 80e6)), 2.6e9, 0.0).unwrap();
        run(&mut f, id, 0, true, 10.0);
        let t = f.traces(id).unwrap();
        assert_eq!((t["parts"].as_array().unwrap().len(), t["parts"][0]["start"].as_f64(), t["parts"][0]["rbw"].as_f64()), (1, Some(40e6), Some(10e3)));
        // a transmitter needs more attenuation than this allows
        let (task, _) = run(&mut f, id, 1, false, 30.0);
        assert!(task["trouble"].as_str().unwrap().contains("transmitter") && f.json()[0]["have"] == 1);
    }

    #[test]
    fn filters_fit_the_span() {
        assert_eq!([1e6, 5e6, 30e6, 200e6, 770e6, 1.6e9, 2.6e9].map(rbw_for), [10e3, 10e3, 10e3, 100e3, 300e3, 1e6, 1e6]);
    }
}
