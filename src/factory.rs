//! The factory's own tests, as far as the analyzer can do them alone: with its 30 MHz test signal, the line that its oscillator
//! leaves at 0 Hz, and its own noise. The operating manual has them under "Performance Test", in 3.1 to 3.10, and in 4.15 for the
//! tracking generator. The limits are those.
//!
//! While the test signal is on, a relay disconnects INPUT. So for most of these tests, an antenna can stay where it is, and the
//! attenuator can go to 0 dB. For the last two, nothing may be connected.
use crate::guard::{strongest, Seen};
use crate::measure::{clear_from, floor_of, go_near, hills, mean, part_of, power_of, settle, sides_at, top_of, Limits, Stop, Task, ATT};
use crate::prologix::Res;
use crate::r3361::{freq_code, max_hz, time_code, Scale, Val, POINTS, R3361};
use crate::saved::Setup;
use crate::store::Records;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

const SIGNAL: f64 = 30e6;
/// Every filter, and the span that shows it best.
const FILTERS: [(f64, f64); 10] = [(1e6, 2e6), (300e3, 500e3), (100e3, 200e3), (30e3, 50e3), (10e3, 20e3), (3e3, 5e3), (1e3, 2e3), (300.0, 1e3), (100.0, 1e3), (30.0, 1e3)];
/// The one that the others are compared with.
const USUAL: usize = 1;
/// How long the drift is watched, in s.
const MINUTE: f64 = if cfg!(test) { 1.0 } else { 60.0 };
/// The analyzer mustn't show anything above this, in dBm, while nothing is connected.
const NOTHING: f64 = -100.0;
/// From here on, that holds: below, there's the edge of the line at 0 Hz. In a wide view, that hides everything up to `LOW`.
const CLEAN: f64 = 500e3;
const LOW: f64 = 10e6;
/// With nothing connected, at most this much comes in, in dBm.
const CONNECTED: f64 = -60.0;
/// So many false signals get a closer look, the strongest first.
const MOST: usize = 12;
/// The changes of a line in dB that tell where it comes from: at most this much is none, and at least that much is one. See `ghosts`.
const SAME: f64 = 3.0;
const RISES: f64 = 7.0;

type Found = Result<Vec<Value>, Stop>;
/// What it's called, about how long it takes in s, and how it's done. Some of them bring the results of two tests.
type Step = (&'static str, f64, fn(&mut Run) -> Found);
const WITH_SIGNAL: [Step; 8] = [
    ("readout", 8.0, readout), ("counter", 6.0, counter), ("width", 19.0, filters), ("steep", 4.0, steepness),
    ("quasi", 6.0, quasi_peak), ("sideband", 34.0, sideband), ("drift", 61.0, drift), ("noise", 31.0, noise),
];
const WITH_NOTHING: [Step; 2] = [("false", 140.0, false_signals), ("leak", 55.0, leak)];

/// How long all of that takes, in s.
pub fn takes(signal: bool, nothing: bool) -> [f64; 2] {
    let sum = |on: bool, steps: &[Step]| if on { steps.iter().map(|s| s.1).sum() } else { 0.0 };
    [sum(signal, &WITH_SIGNAL), sum(nothing, &WITH_NOTHING)]
}

/// One look at the screen.
struct Picture {
    scale: Scale,
    counts: Vec<u16>,
    levels: Vec<f64>,
}

impl Picture {
    fn step(&self) -> f64 {
        (self.scale.stop - self.scale.start) / (POINTS - 1) as f64
    }

    fn f(&self, point: f64) -> f64 {
        self.scale.start + point * self.step()
    }

    fn top(&self) -> usize {
        top_of(&self.levels, (0, POINTS - 1))
    }

    fn highest(&self) -> f64 {
        self.levels[self.top()]
    }

    /// Where the signal is so many dB below its top, in Hz. None if the picture ends before that.
    fn sides(&self, below: f64) -> Option<(f64, f64)> {
        let (left, right) = sides_at(&self.levels, self.top(), below);
        Some((self.f(left?), self.f(right?)))
    }

    fn width(&self, below: f64) -> Option<f64> {
        self.sides(below).map(|(from, to)| to - from)
    }

    /// For a chart.
    fn json(&self) -> Value {
        json!({"start": self.scale.start, "stop": self.scale.stop, "levels": self.levels.iter().map(|l| short(*l)).collect::<Vec<_>>()})
    }
}

/// Every test gets the part of the progress bar that goes with the time it usually takes.
struct Clock<'a> {
    task: &'a Task,
    limits: &'a Limits<'a>,
    all: f64,
    before: f64,
    takes: f64,
    since: Instant,
}

impl Clock<'_> {
    /// Show how far it is. Whether it should stop.
    fn tick(&self) -> bool {
        let share = (self.before + self.since.elapsed().as_secs_f64().min(self.takes)) / self.all;
        self.task.done(if share < 0.005 { 0.0 } else { share }); // the very first moments tell nothing about the time that's left
        (self.limits.cancelled)()
    }
}

struct Run<'a> {
    sa: &'a mut R3361,
    clock: Clock<'a>,
    /// How wide each of the `FILTERS` is.
    widths: Vec<Option<f64>>,
}

impl Run<'_> {
    /// Set something, and make a sweep with it.
    fn sweep(&mut self, code: &str) -> Result<Picture, Stop> {
        self.sa.cmd(code)?;
        settle(self.sa)?;
        self.again()
    }

    fn again(&mut self) -> Result<Picture, Stop> {
        let clock = &self.clock;
        let counts = self.sa.sweep_with("", || clock.tick())?.ok_or_else(|| clock.limits.no_sweep())?;
        let scale = self.sa.scale()?;
        Ok(Picture { levels: scale.levels(&counts), counts, scale })
    }

    /// That's less than the input protection allows, so it's only for tests that INPUT has nothing to do with.
    fn no_attenuation(&mut self) -> Res<()> {
        self.sa.set("att", Val::Num(0.0))
    }

    fn steps(&mut self, steps: &[Step]) -> Found {
        let mut all: Vec<Value> = vec![];
        for (name, takes, step) in steps {
            if *name == "leak" && !self.sa.has_generator()? {
                continue;
            }
            self.clock.before += std::mem::replace(&mut self.clock.takes, *takes);
            self.clock.since = Instant::now();
            self.clock.task.say(name);
            self.clock.tick();
            all.extend(step(self)?);
            self.clock.task.show(json!(all.iter().map(|t| brief(t.clone())).collect::<Vec<_>>()));
        }
        Ok(all)
    }
}

/// What a list needs of a test: everything but its curves.
pub fn brief(mut test: Value) -> Value {
    if let Value::Object(t) = &mut test {
        t.retain(|k, _| ["id", "pass", "rows"].contains(&&**k));
    }
    test
}

fn short(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// One of the values that a test measures, and between which limits it has to be. `of`: the filter, the span or the frequency that it's
/// for. A value that's missing isn't within them.
fn row(of: f64, value: Option<f64>, lo: Option<f64>, hi: Option<f64>) -> Value {
    let pass = value.is_some_and(|v| lo.is_none_or(|x| v >= x) && hi.is_none_or(|x| v <= x));
    json!({"of": of, "value": value.map(short), "lo": lo.map(short), "hi": hi.map(short), "pass": pass})
}

fn around(of: f64, value: Option<f64>, limit: f64) -> Value {
    row(of, value, Some(-limit), Some(limit))
}

fn test(id: &str, rows: Vec<Value>) -> Value {
    json!({"id": id, "pass": rows.iter().all(|r| r["pass"] != false), "rows": rows})
}

/// What all of them begin with. `signal`: whether the test signal is on.
fn begin(sa: &mut R3361, before: &Setup, limits: &Limits, signal: bool) -> Res<()> {
    before.changed(|s| {
        (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, -10.0);
        (s.center, s.span, s.span_mode) = (SIGNAL, 20e6, "linear");
        (s.att, s.att_auto, s.rbw_auto, s.vbw_auto, s.sweep_auto) = (ATT, false, true, true, true);
        (s.detector, s.trigger, s.cal) = ("posi", "single", signal);
        s.generator = s.generator.map(|g| (g.0, false));
    }).apply(sa, limits.floor, false)
}

fn work(sa: &mut R3361, limits: &Limits, task: &Task, steps: &[Step]) -> Found {
    let all = steps.iter().map(|s| s.1).sum();
    Run { sa, clock: Clock { task, limits, all, before: 0.0, takes: 0.0, since: Instant::now() }, widths: vec![] }.steps(steps)
}

/// The ones with the test signal.
pub fn with_signal(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>) -> Res<Option<Vec<Value>>> {
    limits.with_settings_back(sa, left, |sa, before| {
        sa.cal_signal(true)?; // before anything else, because it disconnects INPUT. At the end, it goes off after the attenuator is back
        begin(sa, before, limits, true)?;
        work(sa, limits, task, &WITH_SIGNAL)
    })
}

/// The ones for which nothing may be connected.
pub fn with_nothing(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>) -> Res<Option<Vec<Value>>> {
    limits.with_settings_back(sa, left, |sa, before| {
        // is that so? The attenuator mustn't go down before that's clear
        limits.look_first(sa, before)?;
        begin(sa, before, limits, false)?;
        let max = max_hz(&before.main.model);
        sa.cmd(&format!("CF{} SP{} RE-20DB RB1MZ VB10KZ", freq_code(max / 2.0), freq_code(max)))?;
        settle(sa)?;
        let counts = limits.sweep(sa, "")?;
        let seen = strongest(&sa.scale()?, &counts, 1e6);
        limits.check(seen, ATT)?;
        if let Seen::Peak(dbm) | Seen::OffScreen(dbm) = seen {
            if dbm > CONNECTED {
                return Err(Stop::Failed(format!("a signal with {dbm:.0} dBm comes in, so something is still connected to INPUT. Take it off and try again. If nothing is connected, \
                    a transmitter is very near: then close INPUT with a 50 Ω terminator")));
            }
        }
        work(sa, limits, task, &WITH_NOTHING)
    })
}

/// The marker on the test signal, in three spans.
fn readout(r: &mut Run) -> Found {
    let mut rows = vec![];
    // single sweeps right after a change of the view can be off by a lot, see `measure::LOCKS`
    r.sa.free_run()?;
    for (span, limit) in [(20e6, 1.05e6), (10e6, 0.55e6), (2e6, 0.16e6)] {
        r.clock.limits.next_sweeps(r.sa, &format!("SP{}", freq_code(span)))?;
        let (f, dbm) = r.sa.peak()?;
        if dbm < -40.0 {
            return Err(Stop::Failed(format!("the analyzer's own 30 MHz test signal isn't there. It should have −20 dBm, but nothing is stronger than {dbm:.0} dBm")));
        }
        rows.push(around(span, Some(f - SIGNAL), limit));
        r.clock.tick();
    }
    Ok(vec![test("readout", rows)])
}

/// The frequency counter, which has to be right to 1 Hz: the test signal and its clock come from the same crystal.
fn counter(r: &mut Run) -> Found {
    r.clock.limits.next_sweeps(r.sa, "SP1KZ RB300HZ VB1KZ AS")?;
    r.sa.peak()?;
    r.sa.cmd("CN3")?;
    let mut read = vec![];
    // it takes a moment until it has counted. Then the last digit can still change
    while read.len() < 12 && read.iter().filter(|f: &&f64| f.abs() <= 1.0).count() < 3 {
        sleep(Duration::from_millis(if cfg!(test) { 5 } else { 500 }));
        read.push(r.sa.num("MF?")? - SIGNAL);
        if r.clock.tick() {
            return Err(Stop::Asked);
        }
    }
    let off = Some(part_of(&read[read.len() - 3..], 0.5));
    r.sa.cmd("CNF")?;
    r.sa.cmd("MO")?;
    r.sa.cmd("SI")?;
    Ok(vec![test("counter", vec![around(1.0, off, 1.0)])])
}

/// How wide the filters are, 3 dB below their top, and whether the level stays the same with all of them.
fn filters(r: &mut Run) -> Found {
    r.sa.cmd("DD1DB RE-18DB")?;
    let mut tops = vec![];
    for (rbw, span) in FILTERS {
        let p = r.sweep(&format!("SP{} RB{} VA AS", freq_code(span), freq_code(rbw)))?;
        r.widths.push(p.width(3.0));
        tops.push(p.highest());
    }
    let widths = FILTERS.iter().zip(&r.widths).map(|((rbw, _), w)| row(*rbw, *w, Some(0.8 * rbw), Some(1.2 * rbw))).collect();
    let levels = FILTERS.iter().zip(&tops).enumerate().filter(|(i, _)| *i != USUAL).map(|(_, ((rbw, _), l))| around(*rbw, Some(l - tops[USUAL]), 0.3)).collect();
    Ok(vec![test("width", widths), test("level", levels)])
}

/// How much wider they are 60 dB below their top.
fn steepness(r: &mut Run) -> Found {
    r.no_attenuation()?;
    r.sa.cmd("DD10DB RE-20DB")?;
    let mut rows = vec![];
    let mut shapes = vec![];
    for (rbw, span, vbw) in [(1e6, 5e6, 10e3), (300e3, 5e6, 10e3), (3e3, 50e3, 1e3)] {
        let mut p = r.sweep(&format!("SP{} RB{} VB{} AS", freq_code(span), freq_code(rbw), freq_code(vbw)))?;
        if p.width(60.0).is_none() {
            p = r.sweep(&format!("SP{} AS", freq_code(3.0 * span)))?;
        }
        let narrow = FILTERS.iter().position(|f| f.0 == rbw).and_then(|i| r.widths[i]);
        rows.push(row(rbw, p.width(60.0).zip(narrow).map(|(wide, narrow)| wide / narrow), None, Some(15.0)));
        let mut shape = p.json();
        (shape["of"], shape["width"]) = (json!(rbw), json!(narrow.map(short)));
        shapes.push(shape);
    }
    let mut t = test("steep", rows);
    t["shapes"] = json!(shapes);
    Ok(vec![t])
}

/// The three filters for measuring interference, 6 dB below their top.
fn quasi_peak(r: &mut Run) -> Found {
    r.sa.set("att", Val::Num(ATT))?;
    r.sa.cmd("DD2DB RE-18DB")?;
    let mut rows = vec![];
    for (rbw, code, span, sweep, lo, hi) in [(120e3, "QP2", 200e3, 0.05, 110e3, 130e3), (9e3, "QP1", 20e3, 0.1, 8e3, 10e3), (200.0, "QP0", 2e3, 2.0, 170.0, 220.0)] {
        let p = r.sweep(&format!("SP{} {code} VA SW{}", freq_code(span), time_code(sweep)))?;
        rows.push(row(rbw, p.width(6.0), Some(lo), Some(hi)));
    }
    r.sa.set("rbw", Val::Auto)?; // as long as one of them is chosen, others are ignored in a line with it
    Ok(vec![test("quasi", rows)])
}

/// The noise of the analyzer's oscillator, 20 kHz away from the line that it leaves at 0 Hz.
fn sideband(r: &mut Run) -> Found {
    r.no_attenuation()?;
    let line = r.sweep("CF0HZ SP2KZ RB300HZ VB1KZ AS DD10DB RE-10DB")?.highest();
    r.sa.set_detector("sample")?;
    let p = r.sweep("SP40KZ VB10HZ AS RE-50DB")?;
    // 1 kHz at both ends
    let ends: Vec<f64> = p.levels[..18].iter().chain(&p.levels[POINTS - 18..]).copied().collect();
    // compared with the line, and in a bandwidth of 1 Hz: the filter has 300, and the analyzer shows noise too low by a little
    let beside = |dbm: f64| dbm - line - 23.0;
    let mut t = test("sideband", vec![row(20e3, Some(beside(mean(&ends))), None, Some(-105.0))]);
    t["curve"] = Picture { levels: p.levels.iter().map(|l| beside(*l)).collect(), ..p }.json();
    Ok(vec![t])
}

/// How far that line moves within a minute.
fn drift(r: &mut Run) -> Found {
    r.sa.set("att", Val::Num(ATT))?;
    r.sa.set_detector("posi")?;
    r.sa.cmd("SP1KZ RB100HZ VB100HZ AS RE0DB")?;
    settle(r.sa)?;
    let (start, mut moves, mut gone) = (Instant::now(), vec![], false);
    while start.elapsed().as_secs_f64() <= MINUTE && !gone {
        let p = r.again()?;
        match p.sides(6.0).filter(|_| p.highest() > -30.0) {
            Some((from, to)) => moves.push((start.elapsed().as_secs_f64(), (from + to) / 2.0)),
            None => gone = true,
        }
    }
    let range = |f: fn(f64, f64) -> f64| moves.iter().map(|m| m.1).reduce(f);
    let far = range(f64::max).zip(range(f64::min)).map(|(a, b)| a - b).filter(|_| !gone);
    let mut t = test("drift", vec![row(MINUTE, far, None, Some(300.0))]);
    let first = moves.first().map_or(0.0, |m| m.1);
    t["moves"] = moves.iter().map(|(t, f)| [short(*t), short(f - first)]).collect();
    Ok(vec![t])
}

/// Its own noise, from the bottom to the top. None of these frequencies is a multiple of the test signal's 10 MHz.
fn noise(r: &mut Run) -> Found {
    r.no_attenuation()?;
    r.sa.set_detector("sample")?;
    r.sa.cmd("SP1KZ RB300HZ VB1KZ SW1SC RE-70DB")?;
    let max = max_hz(&r.sa.model()?);
    let places = (0..).map(|n| 5e6 + 200e6 * f64::from(n)).take_while(|f| *f < max - 50e6).chain([max - 5e6]);
    let mut rows = vec![];
    for f in places {
        let p = r.sweep(&format!("CF{}", freq_code(f)))?;
        rows.push(row(f, Some(mean(&p.levels)), None, Some(-121.0 + 1.55 * f / 1e9)));
    }
    Ok(vec![test("noise", rows)])
}

/// Something that stands out in a picture of nothing.
#[derive(Clone, Copy)]
struct Line {
    f: f64,
    /// How far away from there it can be, in Hz.
    off: f64,
    dbm: f64,
    /// Its level without the noise that's in it.
    alone: f64,
}

/// The highest point from here to there. `f`, `off`: around this frequency.
fn line_at(p: &Picture, f: f64, off: f64) -> Line {
    let at = |hz: f64| (((hz.max(CLEAN) - p.scale.start) / p.step()).round().max(0.0) as usize).min(POINTS - 1);
    line_of(p, &floor_of(&p.levels, 100), top_of(&p.levels, (at(f - off), at(f + off))), 0.0)
}

fn line_of(p: &Picture, floor: &[f64], top: usize, off: f64) -> Line {
    let dbm = p.levels[top];
    Line { f: p.f(top as f64), off, dbm, alone: 10.0 * (power_of(dbm) - power_of(floor[top])).max(1e-20).log10() }
}

/// What's about as strong as the limit.
fn stands_out(p: &Picture, first: usize, off: f64) -> Vec<Line> {
    let floor = floor_of(&p.levels, 20);
    // there's more noise in it than in the closer look that comes later
    hills(&p.levels, first, &floor, 2.0, 2.0, POINTS).iter().map(|h| line_of(p, &floor, h.top, off)).filter(|l| l.dbm >= NOTHING - 1.5).collect()
}

/// What the analyzer shows although nothing comes in.
fn false_signals(r: &mut Run) -> Found {
    const WIDE: f64 = 500e6;
    r.no_attenuation()?;
    r.sa.cmd("DD10DB RE-60DB")?;
    let max = max_hz(&r.sa.model()?);
    // in a wide view, the line at 0 Hz hides what's next to it. So the lowest part gets a view of its own
    let (center, span) = ((CLEAN + LOW) / 2.0, LOW - CLEAN);
    go_near(r.sa, center, span)?;
    let p = r.sweep(&format!("CF{} SP{} RB3KZ VB1KZ AS", freq_code(center), freq_code(span)))?;
    let mut lines = stands_out(&p, 0, 0.2e6);
    let (mut start, mut curves, mut shift) = (0.0, vec![], 0.0);
    while start < max {
        let stop = (start + WIDE).min(max);
        let (center, span) = ((start + stop) / 2.0, stop - start);
        go_near(r.sa, center, span)?;
        // that's twice as fast as the analyzer would like, and costs up to 1 dB
        let p = r.sweep(&format!("CF{} SP{} RB30KZ VB1KZ SW{}", freq_code(center), freq_code(span), time_code(20.0 * span / WIDE)))?;
        r.clock.limits.check(strongest(&p.scale, &p.counts, 30e3), 0.0)?;
        let mut first = 0;
        if start == 0.0 {
            // that line tells how far off everything is in such a view
            let line = top_of(&p.levels, (0, clear_from(&p.scale, &p.levels, 30e3)));
            if p.levels[line] >= CONNECTED {
                shift = p.f(line as f64) / WIDE;
            }
            first = ((shift * WIDE + LOW) / p.step()) as usize;
        }
        lines.extend(stands_out(&p, first, 3e6).iter().map(|l| Line { f: l.f - shift * span, ..*l }));
        let mut curve = p.json();
        (curve["start"], curve["levels"]) = (json!((p.f(first as f64) - shift * span).round()), curve["levels"].as_array().map_or(Value::Null, |l| json!(l[first..])));
        curve["stop"] = json!((stop - shift * span).round());
        curves.push(curve);
        start = stop;
    }
    lines.sort_by(|a, b| b.dbm.total_cmp(&a.dbm));
    let mut rows: Vec<Value> = vec![];
    for line in lines.iter().take(MOST) {
        let Some((found, kind)) = look_closer(r, line)? else { continue };
        if rows.iter().any(|r| (r["of"].as_f64().unwrap_or(0.0) - found.f).abs() < 50e3) {
            continue;
        }
        let mut one = row(found.f.round(), Some(found.alone), None, Some(NOTHING));
        // only its own ones are the analyzer's fault
        if kind != "own" && one["pass"] == false {
            one["pass"] = Value::Null;
        }
        one["kind"] = json!(kind);
        rows.push(one);
    }
    rows.sort_by(|a, b| a["of"].as_f64().unwrap_or(0.0).total_cmp(&b["of"].as_f64().unwrap_or(0.0)));
    let mut t = test("false", rows);
    // the weakest ones, if there are too many of them
    (t["curves"], t["more"]) = (json!(curves), json!(lines.len().saturating_sub(MOST)));
    Ok(vec![t])
}

/// One of them from closer up: where it really is, how strong, and whether the analyzer makes it. None if there was only noise.
fn look_closer(r: &mut Run, seen: &Line) -> Result<Option<(Line, &'static str)>, Stop> {
    let view = |f: f64, rest: &str| format!("CF{} {rest} AS", freq_code(f.round()));
    // with the same filter as before. After that, narrower ones, which let less noise through
    let same = view(seen.f, if seen.off > 1e6 { "SP10MZ RB30KZ VB1KZ" } else { "SP1MZ RB3KZ VB1KZ" });
    go_near(r.sa, seen.f, 10e6)?;
    let all = line_at(&r.sweep(&same)?, seen.f, seen.off);
    if all.alone < NOTHING - 3.0 {
        return Ok((seen.alone > NOTHING).then_some((*seen, "gone")));
    }
    let place = if seen.off > 1e6 { line_at(&r.sweep(&view(all.f, "SP1MZ RB3KZ VB1KZ"))?, all.f, 0.2e6).f } else { all.f };
    let one = line_at(&r.sweep(&view(place, "SP60KZ RB1KZ VB1KZ"))?, place, 30e3);
    if one.alone > all.alone - 4.0 {
        // A steady line. With more attenuation, the analyzer turns up everything that it makes by itself
        r.sa.set("att", Val::Num(ATT))?;
        let rise = line_at(&r.again()?, one.f, 1e3).alone - one.alone;
        r.no_attenuation()?;
        r.sa.cmd("RE-60DB")?;
        return Ok(Some((one, if rise >= RISES { "own" } else if rise.abs() <= SAME { "outside" } else { "unclear" })));
    }
    // It's wide, or it doesn't stand still, and more attenuation would hide it. But while the test signal is on, nothing comes in
    go_near(r.sa, seen.f, 10e6)?;
    let before = line_at(&r.sweep(&same)?, all.f, 0.5e6).alone;
    r.sa.cal_signal(true)?;
    let less = before - line_at(&r.again()?, all.f, 0.5e6).alone;
    r.sa.cal_signal(false)?;
    // the test signal is made from 10 MHz, and a little of that is left at every multiple. There, it can take the place of the line
    let covered = (all.f - (all.f / 10e6).round() * 10e6).abs() < 0.6e6;
    Ok(Some((all, if less >= RISES { "outside" } else if less.abs() <= SAME && !covered { "own" } else { "unclear" })))
}

/// How much of the tracking generator's signal the analyzer sees although there's no cable between them.
fn leak(r: &mut Run) -> Found {
    let max = max_hz(&r.sa.model()?);
    r.no_attenuation()?;
    r.sa.set("tg", Val::Num(0.0))?;
    r.sa.generator_on(true)?;
    let p = r.sweep(&format!("CF{} SP{} RB100HZ VB1HZ SW50SC DD10DB RE-80DB", freq_code(max / 2.0), freq_code(max)))?;
    r.sa.generator_on(false)?;
    // the line at 0 Hz fades away slowly with such a narrow video filter
    let line = top_of(&p.levels, (0, POINTS / 30));
    let from = (line..POINTS - 1).find(|i| p.levels[i + 1] > p.levels[*i] - 0.1).unwrap_or(line);
    let most = |from: usize, to: usize, limit: f64| {
        let top = top_of(&p.levels, (from, to));
        row(p.f(top as f64).round(), Some(p.levels[top]), None, Some(limit))
    };
    // it may be more above 3 GHz
    let high = (from..POINTS).find(|i| p.f(*i as f64) > 3e9);
    let mut rows = vec![most(from, high.unwrap_or(POINTS) - 1, -110.0)];
    rows.extend(high.map(|h| most(h, POINTS - 1, -100.0)));
    let mut t = test("leak", rows);
    (t["curve"], t["from"]) = (p.json(), json!(from));
    Ok(vec![t])
}

const FORMAT: &str = "easyate factory tests 1";

/// The results so far.
pub fn files(folder: PathBuf) -> Records {
    Records::new(folder, "factory-tests", FORMAT, |all| all["tests"].is_array())
}

/// For a list of them.
pub fn shorten(all: &mut Value) {
    if let Some(tests) = all["tests"].as_array_mut() {
        tests.iter_mut().for_each(|t| *t = brief(t.take()));
    }
}

/// What the analyzer was like before the tests. `calibrated`: see `Health::last`.
pub fn about(sa: &mut R3361, calibrated: Value, warm: Option<bool>) -> Res<Value> {
    Ok(json!({"model": sa.model()?, "calibrated": calibrated, "warm": warm, "corrected": sa.flag("CC?")? && sa.flag("FC?")?, "notes": {}}))
}

pub fn save(files: &mut Records, mut about: Value, tests: Vec<Value>, now: f64) -> Res<String> {
    (about["at"], about["tests"]) = (json!(now), json!(tests));
    files.keep("", about)
}

/// Some more of them. If one was done before, this one counts.
pub fn add(files: &mut Records, name: &str, tests: Vec<Value>) -> Res<()> {
    files.add(name, |all| {
        if let Some(old) = all["tests"].as_array_mut() {
            old.retain(|t| tests.iter().all(|n| n["id"] != t["id"]));
            old.extend(tests);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};
    use crate::store::tests::Folder;
    use std::sync::{Arc, Mutex};

    /// What's different from a healthy analyzer with nothing connected.
    #[derive(Clone, Default)]
    struct Fault {
        /// How much wider its filters are, as a share.
        wide: f64,
        /// How much lower a signal is with the ones below 10 kHz, in dB.
        weak: f64,
        /// How much more noise it has, in dB.
        noise: f64,
        /// How far the line at 0 Hz moves from one sweep to the next, in Hz.
        drift: f64,
        /// How much more of the generator's signal it sees, in dB.
        leak: f64,
        /// Lines that it shows: where, how strong without attenuation, and how much stronger with 10 dB of it.
        lines: Vec<(f64, f64, f64)>,
        /// The same for wide ones: where, how strong in a filter of 30 kHz, and what else is true about them: "outside" or "brief".
        wide_ones: Vec<(f64, f64, &'static str)>,
        /// How strong something at INPUT is, in dBm.
        input: Option<f64>,
        no_signal: bool,
    }

    fn trace(a: &Air, w: &Fault) -> Vec<f64> {
        let (rbw, att, span, signal) = (a.of("RB"), a.of("AT"), a.of("SP"), a.of("CL") == 1.0);
        assert!(att >= 10.0 || signal || w.input.is_none(), "INPUT is open");
        // the quasi-peak filters are measured farther down
        let width = rbw * (1.0 + w.wide) / if a.of("quasi") == 1.0 { 1.618 } else { 1.0 };
        let shape = |d: f64| 3.0 * (2.0 * d.abs() / width).powf(1.44);
        // a point shows the highest of what's around it
        let near = |d: f64| shape((d.abs() - span / 1400.0).max(0.0));
        let zero = w.drift * a.sweeps as f64;
        (0..POINTS).map(|i| {
            // in a wide view, everything is a little too far right
            let f = a.at(i) - if span >= 1e8 { 0.008 * span } else { 0.0 };
            let noise = -127.0 + 1.55e-9 * f.abs() + 10.0 * (rbw / 300.0).log10() + att + w.noise + (i * 7 % 5) as f64 / 10.0;
            let away = (f - zero).abs();
            let mut all = vec![noise, -6.6 + att - near(away).min(if away < 50e3 { 87.0 } else { 200.0 })];
            // with the slowest video filter, the sweep is over them before they show
            all.extend(w.lines.iter().filter(|_| a.of("VB") > 1.0).map(|(at, dbm, rise)| dbm + rise * att / 10.0 - near(f - at)));
            all.extend(w.wide_ones.iter().filter(|o| (f - o.0).abs() < 0.2e6 + span / 1400.0 && !(signal && o.2 == "outside" || span < 1e8 && o.2 == "brief")).map(|o| o.1 + 10.0 * (rbw / 30e3).log10()));
            if signal && !w.no_signal {
                all.push(-20.0 - if rbw < 10e3 { w.weak } else { 0.0 } - near(f - SIGNAL));
                all.push(-97.0 - near(f - (f / 10e6).round().max(1.0) * 10e6));
            }
            all.extend(w.input.filter(|_| !signal).map(|dbm| dbm - near(f - 98e6)));
            if a.set.get("TG") == Some(&1.0) {
                assert!(w.input.is_none(), "something may be connected to TG OUTPUT, too");
                all.push(-118.0 + w.leak + att);
            }
            all.into_iter().fold(f64::MIN, f64::max)
        }).collect()
    }

    type Tests = fn(&mut R3361, &Limits, &Task, &mut Option<Setup>) -> Res<Option<Vec<Value>>>;

    /// `stop_after`: how many sweeps, or 0 for all of them.
    fn run(which: Tests, w: &Fault, model: &'static str, stop_after: usize) -> (Res<Option<Vec<Value>>>, Arc<Mutex<Air>>) {
        let (task, w) = (Arc::new(Task::default()), w.clone());
        let (mut sa, air) = analyzer(20.0, move |a| trace(a, &w));
        let stop = task.clone();
        {
            let mut a = lock(&air);
            a.model = model;
            a.on_sweep = Box::new(move |n| if n == stop_after { stop.stop() });
        }
        let before = lock(&air).set.clone();
        task.begin("factory", (0, 0));
        let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
        let mut left = None;
        let res = which(&mut sa, &Limits { floor: 10.0, judge: &judge, cancelled: &|| task.cancelled() }, &task, &mut left);
        let now = lock(&air).set.clone();
        assert!(left.is_none() && ["CF", "SP", "RE", "DD", "CL", "TM"].iter().all(|k| before[*k] == now[*k]) && now["AT"] >= before["AT"], "the settings are back: {now:?}");
        (res, air)
    }

    /// Which tests there are, and which of them failed.
    fn verdicts(tests: &[Value]) -> (Vec<&str>, Vec<&str>) {
        let names = |t: &mut dyn Iterator<Item = &'_ Value>| t.map(|t| t["id"].as_str().unwrap().to_string().leak() as &str).collect::<Vec<_>>();
        (names(&mut tests.iter()), names(&mut tests.iter().filter(|t| t["pass"] != true)))
    }

    fn values(tests: &[Value], id: &str) -> Vec<f64> {
        tests.iter().find(|t| t["id"] == id).unwrap()["rows"].as_array().unwrap().iter().map(|r| r["value"].as_f64().unwrap_or(f64::NAN)).collect()
    }

    fn near(v: f64, want: f64, by: f64) {
        assert!((v - want).abs() <= by, "{v} instead of {want}");
    }

    #[test]
    fn a_healthy_analyzer() {
        // with an antenna: the test signal keeps that away
        let (res, air) = run(with_signal, &Fault { input: Some(-20.0), drift: 0.02, ..Fault::default() }, "R3361A", 0);
        let t = res.unwrap().unwrap();
        assert_eq!(verdicts(&t), (vec!["readout", "counter", "width", "level", "steep", "quasi", "sideband", "drift", "noise"], vec![]));
        near(values(&t, "width")[2], 100e3, 1e3);
        near(values(&t, "steep")[0], 8.0, 0.2);
        near(values(&t, "quasi")[1], 9e3, 200.0);
        near(values(&t, "sideband")[0], -110.0, 0.5);
        near(values(&t, "noise")[0], -126.8, 0.1);
        assert_eq!(values(&t, "noise").len(), 14);
        assert!(values(&t, "drift")[0] < 5.0 && t[7]["moves"].as_array().unwrap().len() > 1);
        // the attenuator goes up before INPUT is back
        let sent = lock(&air).sent.join(" ");
        assert!(sent.find("CLN") < sent.find("AT0DB") && sent.rfind("AT20DB") < sent.rfind("CLF"), "{sent}");
        assert!(!sent.contains("TG "), "what's connected there isn't known");
    }

    #[test]
    fn one_with_faults() {
        let (res, _) = run(with_signal, &Fault { wide: 0.3, weak: 0.5, noise: 9.0, drift: 40.0, ..Fault::default() }, "R3361A", 0);
        let t = res.unwrap().unwrap();
        assert_eq!(verdicts(&t).1, ["width", "level", "quasi", "drift", "noise"]);
        near(values(&t, "width")[4], 13e3, 100.0);
        let passes = |id: &str| t.iter().find(|t| t["id"] == id).unwrap()["rows"].as_array().unwrap().iter().filter(|r| r["pass"] == true).count();
        assert_eq!((passes("width"), passes("level"), passes("noise")), (0, 4, 0));
        let (res, _) = run(with_signal, &Fault { no_signal: true, ..Fault::default() }, "R3361A", 0);
        assert!(res.unwrap_err().contains("30 MHz test signal isn't there"));
    }

    #[test]
    fn with_nothing_connected() {
        // its own line, one from outside in the last part, one that's within the limit, and one that isn't steady. Then two in the lowest part,
        // and one below everything that counts
        let lines = vec![(612.3e6, -92.0, 10.0), (2464e6, -95.0, 0.0), (1500.7e6, -100.4, 10.0), (333e6, -97.0, 5.0), (575e3, -100.5, 10.0), (1.88e6, -96.0, 0.0), (430e3, -80.0, 10.0)];
        let wide_ones = vec![(812e6, -97.0, "outside"), (1.234e9, -96.0, ""), (1.74e9, -97.0, "outside"), (2.1e9, -95.0, "brief")];
        let (res, air) = run(with_nothing, &Fault { lines, wide_ones, ..Fault::default() }, "R3361A", 0);
        let t = res.unwrap().unwrap();
        assert_eq!(verdicts(&t), (vec!["false", "leak"], vec!["false"]));
        let rows: Vec<(f64, &str, &Value)> = t[0]["rows"].as_array().unwrap().iter().map(|r| (r["of"].as_f64().unwrap(), r["kind"].as_str().unwrap(), &r["pass"])).collect();
        let (yes, no, open) = (Some(true), Some(false), None);
        let want = [(575e3, "own", yes), (1.88e6, "outside", open), (333e6, "unclear", open), (612.3e6, "own", no), (812e6, "outside", open), (1.234e9, "own", no), (1500.7e6, "own", yes), (1.74e9, "unclear", open), (2.1e9, "gone", open), (2464e6, "outside", open)];
        assert_eq!(rows.iter().map(|r| (r.1, r.2.as_bool())).collect::<Vec<_>>(), want.map(|w| (w.1, w.2)));
        rows.iter().zip(want).for_each(|(r, w)| near(r.0, w.0, if w.1 == "gone" { 5e6 } else if [812e6, 1.234e9, 1.74e9].contains(&w.0) { 0.25e6 } else { 200.0 }));
        near(values(&t, "false")[3], -92.0, 0.2);
        near(values(&t, "false")[5], -96.0, 1.0); // the simulation doesn't add the noise to it
        near(t[0]["curves"][0]["start"].as_f64().unwrap(), 10e6, 1e6);
        near(values(&t, "leak")[0], -118.0, 0.2);
        assert_eq!((t[0]["curves"].as_array().unwrap().len(), lock(&air).set["TG"]), (6, 0.0));
        let (res, _) = run(with_nothing, &Fault { leak: 15.0, ..Fault::default() }, "R3361A", 0);
        assert_eq!(verdicts(&res.unwrap().unwrap()).1, ["leak"]);
        let (res, air) = run(with_nothing, &Fault::default(), "R3261A", 0);
        assert_eq!(verdicts(&res.unwrap().unwrap()), (vec!["false"], vec![]));
        assert!(!lock(&air).sent.join(" ").contains("TG"), "it has no generator");
    }

    #[test]
    fn something_is_still_connected() {
        for (dbm, why) in [(-35.0, "-35 dBm"), (5.0, "raised to")] {
            let (res, air) = run(with_nothing, &Fault { input: Some(dbm), ..Fault::default() }, "R3361A", 0);
            let e = res.unwrap_err();
            assert!(e.contains(why), "{e}");
            let sent = lock(&air).sent.join(" ");
            assert!(!sent.contains("AT0DB") && !sent.contains("TG "), "{sent}");
        }
    }

    #[test]
    fn it_can_be_stopped() {
        for after in [1, 15] {
            assert!(matches!(run(with_signal, &Fault { input: Some(-20.0), ..Fault::default() }, "R3361A", after).0, Ok(None)));
        }
    }

    #[test]
    fn results_are_kept() {
        let folder = Folder::new("factory-tests");
        let mut f = files(folder.0.clone());
        let mut one = test("noise", vec![row(5e6, Some(-127.004), None, Some(-120.99))]);
        one["curve"] = json!([1, 2, 3]);
        let name = save(&mut f, json!({"model": "R3361A", "notes": {}}), vec![one, test("false", vec![])], 5.0).unwrap();
        add(&mut f, &name, vec![test("false", vec![row(1e9, Some(-90.0), None, Some(-100.0))]), test("leak", vec![row(1e9, None, None, Some(-110.0))])]).unwrap();
        let all = f.read(&name).unwrap();
        let t = all["tests"].as_array().unwrap();
        assert_eq!((verdicts(t), &t[0]["curve"][2], t[0]["rows"][0]["value"].as_f64()), ((vec!["noise", "false", "leak"], vec!["false", "leak"]), &json!(3), Some(-127.0)));
        f.note(&name, json!({"text": "new battery"}).as_object().unwrap()).unwrap();
        let list = f.json(shorten);
        assert_eq!((&list["last"], &list["list"][0]["notes"]["text"], &list["list"][0]["tests"][0]["curve"], &list["list"][0]["tests"][0]["pass"]), (&json!(name), &json!("new battery"), &Value::Null, &json!(true)));
        assert_eq!(takes(true, true).map(|s| s > 60.0), [true, true]);
    }
}
