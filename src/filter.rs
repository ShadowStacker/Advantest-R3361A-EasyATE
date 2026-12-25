//! The filter check: how much of a signal gets through a filter, a cable or an attenuator? The analyzer's tracking generator
//! sends a signal that's always where the sweep is. First it goes through the cables alone, then through the part between them
//! as well, and the difference is what the part does.
//!
//! Three sweeps show everything from 0.3 MHz to the end. Then it looks closer wherever the level changes so fast that they
//! can't tell exactly where, for example at the edges of a band-pass filter.
use crate::guard::{strongest, Seen};
use crate::measure::{clear_from, level, part_of, screen, settle, Limits, Stop, Task, ATT};
use crate::prologix::Res;
use crate::r3361::{freq_code, max_hz, Settings, Val, POINTS, R3361, TOP};
use crate::saved::Setup;
use crate::store::Store;
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

/// What the generator sends, in dBm. The top line of the screen is there as well: that leaves almost 80 dB down to the noise.
const SENT: f64 = -10.0;
/// The bottom line. Nobody knows how far below it something is.
const BOTTOM: f64 = SENT - 80.0;
/// For a first look at a part, which could be an amplifier: what the generator sends, the attenuator, and the top line.
const CAREFUL: (f64, f64, f64) = (-30.0, 30.0, 20.0);
/// More than what a part without power of its own can seem to add, because the plugs aren't perfect.
const GAIN: f64 = 3.0;
/// What the analyzer's own spike at 0 Hz takes of a sweep that begins there, at most.
const CLEAR: f64 = 0.037;
/// No more looks from close up than this.
const CLOSER: i32 = 6;
/// What gets through is what's no more than this many dB below the best.
const PASS: f64 = 3.0;
const FORMAT: &str = "easyate filter 1";

/// Everything, in parts that fit into a sweep each: from where to where, RBW and VBW. They overlap, because the frequencies at
/// both ends of a sweep can be off by 1.7% of it. The last one goes to the highest frequency that the analyzer has.
const PARTS: [(f64, f64, f64, f64); 3] = [(0.0, 30e6, 10e3, 10e3), (25e6, 300e6, 30e3, 100e3), (260e6, f64::INFINITY, 100e3, 100e3)];

/// The part that a frequency is in.
fn part_at(f: f64) -> usize {
    PARTS.iter().position(|p| f <= p.1).unwrap_or(2)
}

/// A range as it looked: the highest and the lowest level around every point, so that nothing between two of them gets lost.
#[derive(Clone, Debug)]
struct Look {
    start: f64,
    stop: f64,
    high: Vec<f64>,
    low: Vec<f64>,
    /// With a slow sweep over a small range. Its frequencies are better.
    close: bool,
    /// By how much its scale is wrong, as far as a closer look has shown that.
    stretch: f64,
}

impl Look {
    fn span(&self) -> f64 {
        self.stop - self.start
    }

    fn center(&self) -> f64 {
        (self.start + self.stop) / 2.0
    }

    fn step(&self) -> f64 {
        self.span() / (POINTS - 1) as f64
    }

    /// Where a point is.
    fn at(&self, i: usize) -> f64 {
        self.center() + (self.start + i as f64 * self.step() - self.center()) * self.stretch
    }

    fn middle(&self, i: usize) -> f64 {
        (self.high[i] + self.low[i]) / 2.0
    }

    /// The level at a frequency, or at the nearest end.
    fn level(&self, f: f64) -> f64 {
        let x = ((self.center() + (f - self.center()) / self.stretch - self.start) / self.step()).clamp(0.0, (POINTS - 1) as f64);
        let i = (x as usize).min(POINTS - 2);
        self.middle(i) + (self.middle(i + 1) - self.middle(i)) * (x - i as f64)
    }

    /// How far off its frequencies can be there. Slow sweeps are better, and it grows from the center to both ends.
    fn doubt(&self, f: f64) -> f64 {
        let away = (f - self.center()).abs();
        if self.close { 0.002 * self.span() + 0.008 * away } else { 0.004 * self.span() + 0.026 * away }
    }

    /// How much farther right it shows things than a closer look at some of it. `least`: lower levels don't count.
    fn apart(&self, closer: &Look, least: f64) -> f64 {
        let most = 1.2 * self.doubt(closer.center());
        let steps = (most / self.step() * 4.0).ceil() as i32;
        let difference = |by: f64| (0..200).map(|k| {
            let f = closer.start + (k as f64 + 0.5) / 200.0 * closer.span();
            (self.level(f + by).max(least) - closer.level(f).max(least)).abs()
        }).sum::<f64>() / 200.0;
        let all: Vec<(f64, f64)> = (-steps..=steps).map(|n| f64::from(n) / f64::from(steps) * most).map(|by| (by, difference(by))).collect();
        let (best, worst) = all.iter().fold((all[0], all[0]), |(b, w), x| (if x.1 < b.1 { *x } else { b }, if x.1 > w.1 { *x } else { w }));
        if worst.1 - best.1 < 0.3 { 0.0 } else { best.0 }
    }
}

/// After a jump to another range. Now and then, the first sweep there begins before the oscillator has arrived. Then everything is
/// too far to the right: once by 4 MHz, which looked like an amplifier (seen on an R3361A). So that sweep doesn't count.
fn arrive(sa: &mut R3361, limits: &Limits) -> Result<(), Stop> {
    settle(sa)?;
    limits.sweep(sa, "").map(drop)
}

/// The highest level around a point can't be below the lowest one. If it is, something changed between both sweeps.
fn torn(high: &[f64], low: &[f64]) -> bool {
    high.iter().zip(low).filter(|(h, l)| **h < **l - 3.0).count() > 2
}

/// Sweep over a range, once with the highest and once with the lowest level around every point. The generator has to be on.
fn look(sa: &mut R3361, limits: &Limits, part: usize, center: f64, span: f64, close: bool) -> Result<Look, Stop> {
    let (_, _, rbw, vbw) = PARTS[part];
    // four times as long as the analyzer would take
    let sweep = if close { format!("SW{:.0}MS", (8.0 * span / rbw / rbw.min(vbw)).clamp(0.2, 1.0) * 1e3) } else { "AS".into() };
    sa.cmd(&format!("TG CF{} SP{} RB{} VB{} {sweep}", freq_code(center), freq_code(span), freq_code(rbw), freq_code(vbw)))?;
    arrive(sa, limits)?;
    let sc = sa.scale()?;
    // the analyzer's own signal at 0 Hz isn't what the generator sends
    let top = |counts: &[u16]| sc.freqs().iter().zip(counts).filter(|(f, _)| **f > 1e6).map(|(_, c)| *c).max().unwrap_or(0);
    // up to 10 dB above the top line can still be read
    let strong = |top: u16| f64::from(top) >= TOP + 45.0;
    let mut tries = 0;
    loop {
        let mut both = vec![];
        for detector in ["DTP", "DTG"] {
            let mut counts = limits.sweep(sa, detector)?;
            if strong(top(&counts)) {
                counts = limits.sweep(sa, "")?; // that's worth a second look before raising the alarm
            }
            let top = top(&counts);
            limits.check(if strong(top) { Seen::OffScreen(SENT) } else { Seen::Peak(level(top, SENT)) }, ATT)?;
            both.push(counts.into_iter().map(|c| level(c, SENT)).collect::<Vec<f64>>());
        }
        let (low, high) = (both.pop().expect("two sweeps"), both.remove(0));
        tries += 1;
        if tries == 3 || !torn(&high, &low) {
            return Ok(Look { start: sc.start, stop: sc.stop, high, low, close, stretch: 1.0 });
        }
    }
}

/// The same for one of the parts.
fn overview(sa: &mut R3361, limits: &Limits, part: usize, max: f64) -> Result<Look, Stop> {
    let (start, stop) = (PARTS[part].0, PARTS[part].1.min(max));
    look(sa, limits, part, (start + stop) / 2.0, stop - start, false)
}

/// The highest levels of the same range without the generator: that's what noise looks like there, and signals from outside.
fn quiet(sa: &mut R3361, limits: &Limits, look: &Look, part: usize) -> Result<Vec<f64>, Stop> {
    sa.cmd("TGF DTP")?;
    settle(sa)?; // the generator needs a moment, too
    let counts = limits.sweep(sa, "")?;
    limits.check(strongest(&screen((look.start, look.stop), SENT), &counts, PARTS[part].2), ATT)?;
    Ok(counts.into_iter().map(|c| level(c, SENT)).collect())
}

/// How to begin: everything on the screen, one sweep at a time, and the generator still off.
fn begin(s: &mut Settings, max: f64, (sent, att, reference): (f64, f64, f64)) {
    (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, reference);
    (s.center, s.span, s.span_mode) = (max / 2.0, max, "linear");
    (s.att, s.att_auto, s.rbw_auto, s.vbw_auto, s.sweep_auto) = (att, false, true, true, true);
    (s.detector, s.trigger, s.cal, s.generator) = ("posi", "single", false, Some((sent, false)));
}

fn refused(before: &Setup, limits: &Limits) -> Result<(), Stop> {
    if before.main.generator.is_none() {
        return Err(Stop::Refused("the filter check needs a tracking generator, and this model has none".into()));
    }
    if limits.floor > ATT {
        return Err(Stop::Refused("a transmitter is connected, and the filter check needs the attenuator at 10 dB".into()));
    }
    Ok(())
}

/// Where the contacts in the middle of two plugs don't touch, a signal has to jump across the gap, as through a tiny capacitor: 20 dB
/// more gets through at ten times the frequency. No filter does that (0.1 pF, seen on an R3361A). `levels`: how much gets through
/// at a frequency, from the lowest to the highest one. `within`: by how many dB that may go up and down.
fn jumps(levels: impl Iterator<Item = (f64, f64)>, within: f64) -> bool {
    // a long cable takes off a lot above 1 GHz, and the weakest is just noise
    let all: Vec<(f64, f64)> = levels.filter(|(f, db)| (2e6..1e9).contains(f) && *db > -62.0).map(|(f, db)| (f, db - 20.0 * (f / 1e8).log10())).collect();
    let (least, most) = all.iter().fold((f64::MAX, f64::MIN), |(a, b), (_, db)| (a.min(*db), b.max(*db)));
    all.len() > 9 && all[all.len() - 1].0 > 5.0 * all[0].0 && most < -25.0 && most - least < within
}

/// How long a signal takes to something that sends it back, there and back in s. That's in the ripples of `change`, the difference between
/// two sweeps over a range of `span`: the farther away, the finer. None if there's nothing clear.
fn echo(span: f64, change: &[f64]) -> Option<f64> {
    let last = (change.len() - 1) as f64;
    let all: Vec<(f64, f64)> = change.iter().enumerate().map(|(i, db)| (2.0 * i as f64 / last - 1.0, *db)).collect();
    // what changes slowly isn't a ripple, so a parabola comes off. Then both ends fade out
    let shapes: [fn(f64) -> f64; 3] = [|_| 1.0, |x| x, |x| 1.5 * x * x - 0.5];
    let fit = shapes.map(|s| all.iter().map(|(x, db)| db * s(*x)).sum::<f64>() / all.iter().map(|(x, _)| s(*x).powi(2)).sum::<f64>());
    let slow = |x: f64| (0..3).map(|n| fit[n] * shapes[n](x)).sum::<f64>();
    let rest: Vec<(f64, f64)> = all.iter().map(|(x, db)| (*x, (db - slow(*x)) * (1.0 + (PI * x).cos()))).collect();
    // how high the ripple is that belongs to a time, in dB
    let ripple = |time: f64| {
        let (a, b) = rest.iter().map(|(x, db)| (x * PI * span * time, db)).fold((0.0, 0.0), |(a, b), (turn, db)| (a + db * turn.cos(), b + db * turn.sin()));
        2.0 * a.hypot(b) / rest.len() as f64
    };
    let all: Vec<(f64, f64)> = (5..600).map(|n| f64::from(n) * 1e-10).map(|time| (time, ripple(time))).collect();
    let (time, height) = all.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let next = all.iter().filter(|a| (a.0 - time).abs() > 2.5 / span).map(|a| a.1).fold(0.0, f64::max);
    (height > 0.1 && height > 2.0 * next).then_some(time)
}

/// About where the line has a gap. It sends everything back, and so do both sockets with a little of that. The part that changes with the
/// generator's level goes back and forth between the gap and TG OUTPUT, and what changes with the attenuator is on the other side.
fn whereabouts(sa: &mut R3361, limits: &Limits, look: &Look) -> Result<String, Stop> {
    let mut all: Vec<(f64, &str)> = vec![];
    for (code, socket) in [("TGL-20DB DTP", "TG OUTPUT"), ("TGL-10DB AT20DB", "INPUT")] {
        sa.cmd(code)?;
        settle(sa)?;
        let counts = limits.sweep(sa, "")?;
        limits.check(strongest(&screen((look.start, look.stop), SENT), &counts, PARTS[2].2), ATT)?;
        let change: Vec<f64> = counts.iter().zip(&look.high).map(|(c, before)| level(*c, SENT) - before).collect();
        // in cm of cable, where it's two thirds as fast as light. Some of the way is inside the analyzer
        all.extend(echo(look.span(), &change).map(|time| ((time / 2.0 - 0.3e-9) * 20e9, socket)));
    }
    Ok(match all.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
        Some((cm, socket)) if cm < 10.0 => format!(", right next to {socket}"),
        Some((cm, socket)) => format!(", about {:.0} cm from {socket}", (cm / 10.0).round() * 10.0),
        None => String::new(),
    })
}

/// What arrives through the cables alone.
pub struct Cable {
    /// When that was, in ms.
    pub at: f64,
    looks: Vec<Look>,
}

impl Cable {
    /// The level that arrives at a frequency.
    fn level(&self, f: f64) -> f64 {
        self.looks[part_at(f)].level(f)
    }

    pub fn measure(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, now: f64) -> Res<Option<Self>> {
        limits.with_settings_back(sa, left, |sa, before| {
            refused(before, limits)?;
            limits.look_first(sa, before)?;
            let max = max_hz(&before.main.model);
            before.changed(|s| begin(s, max, (SENT, ATT, SENT))).apply(sa, limits.floor, false)?;
            task.done(0.0);
            arrive(sa, limits)?;
            // an antenna that's still on INPUT picks up something, but the cable doesn't
            let (sc, counts) = (sa.scale()?, limits.sweep(sa, "")?);
            limits.check(strongest(&sc, &counts, 1e6), ATT)?;
            let there: Vec<f64> = sc.freqs().into_iter().zip(sc.levels(&counts)).filter(|(f, _)| *f > CLEAR * max).map(|(_, l)| l).collect();
            if part_of(&there, 1.0) > (part_of(&there, 0.25) + 15.0).max(-65.0) {
                return Err(Stop::Failed("signals come in although the generator is off, so INPUT isn't connected to TG OUTPUT. Is the antenna still on it? Take it off, connect the cable from TG OUTPUT to INPUT, and try again".into()));
            }
            let mut looks = vec![];
            for part in 0..PARTS.len() {
                task.done((part as f64 + 0.4) / 3.7);
                looks.push(overview(sa, limits, part, max)?);
            }
            let all: Vec<f64> = looks.iter().flat_map(|l| (0..POINTS).filter(|i| l.at(*i) > 1e6).map(|i| l.middle(i))).collect();
            let most = part_of(&all, 1.0);
            if most < SENT - 50.0 {
                return Err(Stop::Failed("no signal from the generator arrives at INPUT. Is everything connected and screwed on, from TG OUTPUT to INPUT? And does a pin meet a hole in every plug?".into()));
            }
            if jumps(looks.iter().flat_map(|l| (0..POINTS).map(|i| (l.at(i), l.middle(i) - SENT))), 10.0) {
                let place = whereabouts(sa, limits, &looks[2])?;
                return Err(Stop::Failed(format!("there's a gap{place}. A contact in the middle doesn't touch, so low frequencies don't arrive, and high ones only jump across. Look into the plugs: a pin has to meet a hole. SMA and RP-SMA can be screwed together, but don't fit in the middle. It can also be a pin that has slipped back, a small plug that isn't pushed on all the way, or a broken cable")));
            }
            if most - part_of(&all, 0.0) > 20.0 {
                return Err(Stop::Failed("that's more than a cable: some frequencies arrive at least 20 dB weaker than others. Take the filter out, and check that all plugs are screwed on".into()));
            }
            Ok(Self { at: now, looks })
        })
    }
}

/// Frequencies between two others, at even distances on a logarithmic scale.
fn spread(from: f64, to: f64) -> impl Iterator<Item = f64> {
    (0..=120).map(move |k| from * (to / from).powf(f64::from(k) / 120.0))
}

/// How much gets through at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub f: f64,
    /// In dB, compared with the cable alone.
    pub db: f64,
    /// That's how noise looks there. If `db` isn't more, it can be any less.
    pub least: f64,
}

/// A point as it was measured, and which look it's from.
struct Spot {
    f: f64,
    high: f64,
    low: f64,
    least: f64,
    look: usize,
}

/// What's known about a part. All levels are compared with the cable.
struct Response {
    looks: Vec<Look>,
    /// Frequencies, and what noise looks like there.
    noise: Vec<(f64, f64)>,
    /// Below this, the analyzer's own signal at 0 Hz is in the way.
    clear: f64,
    max: f64,
}

/// A range where the level changes a lot: the points at its ends, how exact its frequencies are, and how exact they should be.
#[derive(Clone, Copy, Debug)]
struct Change {
    from: f64,
    to: f64,
    doubt: f64,
    fine: f64,
}

impl Response {
    fn new(max: f64) -> Self {
        Self { looks: vec![], noise: vec![], clear: 0.0, max }
    }

    fn add(&mut self, mut look: Look, cable: &Cable) {
        for i in 0..POINTS {
            let sent = cable.level(look.at(i));
            look.high[i] -= sent;
            look.low[i] -= sent;
        }
        self.looks.push(look);
        self.align();
    }

    fn add_noise(&mut self, look: &Look, quiet: &[f64], part: usize, cable: &Cable) {
        if part == 0 {
            let first = clear_from(&screen((look.start, look.stop), SENT), quiet, PARTS[part].2);
            self.clear = look.at((first + 1).min(POINTS - 1));
        }
        let from = self.noise.last().map_or(0.0, |n| n.0);
        for i in (0..POINTS).filter(|i| look.at(*i) > from) {
            let around = part_of(&quiet[i.saturating_sub(4)..(i + 5).min(POINTS)], 0.8);
            self.noise.push((look.at(i), around.max(BOTTOM + 1.0) - cable.level(look.at(i))));
        }
    }

    fn noise_at(&self, f: f64) -> f64 {
        let i = self.noise.partition_point(|n| n.0 < f);
        self.noise.get(i).or(self.noise.last()).map_or(f64::MIN, |n| n.1)
    }

    /// The most that gets through anywhere.
    fn top(&self) -> f64 {
        self.looks.iter().flat_map(|l| (0..POINTS).filter(|i| l.at(*i) > self.clear).map(|i| l.high[i])).fold(f64::MIN, f64::max)
    }

    /// Closer looks tell how far the frequencies of the wide ones are off.
    fn align(&mut self) {
        let least = self.top() - 30.0;
        let mut order: Vec<usize> = (0..self.looks.len()).collect();
        order.sort_by(|a, b| self.looks[*a].span().total_cmp(&self.looks[*b].span()));
        for (n, wide) in order.iter().enumerate() {
            self.looks[*wide].stretch = 1.0;
            let w = &self.looks[*wide];
            let (mut up, mut down) = (0.0, (0.1 * w.span()).powi(2));
            for closer in order[..n].iter().map(|k| &self.looks[*k]).filter(|k| k.close && k.span() < 0.7 * w.span() && k.center() > w.start && k.center() < w.stop) {
                let x = closer.center() - w.center();
                up += w.apart(closer, least) * x;
                down += x * x;
            }
            self.looks[*wide].stretch = 1.0 - up / down;
        }
    }

    /// All points, each from the closest look there is.
    fn joined(&self) -> Vec<Spot> {
        let mut order: Vec<usize> = (0..self.looks.len()).collect();
        order.sort_by(|a, b| self.looks[*a].span().total_cmp(&self.looks[*b].span()));
        let (mut all, mut taken) = (vec![], Vec::<(f64, f64)>::new());
        for n in order {
            let l = &self.looks[n];
            let edge = if l.close { 0.02 * l.span() } else { 0.0 };
            let (from, to) = ((l.at(0) + edge).max(self.clear), (l.at(POINTS - 1) - edge).min(self.max));
            for i in 0..POINTS {
                let f = l.at(i);
                if f >= from && f <= to && !taken.iter().any(|t| f >= t.0 && f <= t.1) {
                    all.push(Spot { f, high: l.high[i], low: l.low[i], least: self.noise_at(f), look: n });
                }
            }
            taken.push((from, to));
        }
        all.sort_by(|a, b| a.f.total_cmp(&b.f));
        all
    }

    /// Where the level goes up or down by a lot, and how well that's known.
    fn changes(&self) -> Vec<Change> {
        #[derive(Clone, Copy, PartialEq)]
        enum Is {
            Through,
            Between,
            Blocked,
        }
        let (all, top) = (self.joined(), self.top());
        let mut now = Is::Between;
        let is: Vec<Is> = all.iter().map(|s| {
            // on a slow slope, the level hops up and down a little, and that's still only one change
            let more = |state: Is| if now == state { 1.0 } else { 0.0 };
            now = if s.high < top - 20.0 + more(Is::Blocked) {
                Is::Blocked
            } else if s.low > top - 1.5 - more(Is::Through) {
                Is::Through
            } else {
                Is::Between
            };
            now
        }).collect();
        // from the last point before it to the first one after it
        let mut found: Vec<(usize, usize)> = vec![];
        for i in 1..all.len() {
            match (is[i - 1], is[i]) {
                (a, b) if a == b && a != Is::Between => {}
                (Is::Between, _) if found.last().is_some_and(|c| c.1 == i - 1) => found.last_mut().expect("it's there").1 = i,
                _ => found.push((i - 1, i)),
            }
        }
        // a little up and down isn't worth it
        found.retain(|(a, b)| all[*a..=*b].iter().any(|s| s.low < top - 8.0));
        found.iter().enumerate().map(|(n, (a, b))| {
            let (from, to) = (all[*a].f, all[*b].f);
            let doubt = [a, b].map(|i| self.looks[all[*i].look].doubt(all[*i].f)).into_iter().fold(0.0, f64::max);
            // what's narrow has to be more exact: the band between two of them, or a notch
            let gaps = [n.checked_sub(1).map(|p| from - all[found[p].1].f), found.get(n + 1).map(|c| all[c.0].f - to), (is[*a] == is[*b]).then_some(to - from)];
            let narrow = gaps.into_iter().flatten().fold(f64::INFINITY, f64::min);
            Change { from, to, doubt, fine: (0.003 * from).min(0.03 * narrow).max(0.02 * (to - from)) }
        }).collect()
    }

    /// Where a closer look is worth the most: its center and span.
    fn unclear(&self) -> Option<(f64, f64)> {
        if self.top() < -50.0 {
            return None;
        }
        let around = |c: &Change| (1.3 * (c.to - c.from + 2.4 * c.doubt)).max(5e3);
        let mut open: Vec<Change> = self.changes().into_iter().filter(|c| c.doubt > c.fine).collect();
        // one that needs almost as much as there was already wouldn't tell anything new
        open.retain(|c| self.looks.iter().filter(|l| l.at(0) <= c.from && l.at(POINTS - 1) >= c.to).all(|l| around(c) < 0.6 * l.span()));
        open.sort_by(|a, b| (b.doubt / b.fine).total_cmp(&(a.doubt / a.fine)));
        let mut c = *open.first()?;
        // what's next to it fits in as well
        for other in &open[1..] {
            let both = Change { from: c.from.min(other.from), to: c.to.max(other.to), doubt: c.doubt.max(other.doubt), fine: c.fine.min(other.fine) };
            if around(&both) < 2.0 * around(&c) && 0.003 * around(&both) < both.fine {
                c = both;
            }
        }
        let span = around(&c);
        Some((((c.from + c.to) / 2.0).clamp(span / 2.0, self.max - span / 2.0), span))
    }

    /// Look closer for as long as that tells anything new. `look` gets how many times that was before, a center and a span.
    fn look_closer(&mut self, cable: &Cable, mut look: impl FnMut(i32, f64, f64) -> Result<Look, Stop>) -> Result<(), Stop> {
        for n in 0..CLOSER {
            let Some((center, span)) = self.unclear() else { break };
            self.add(look(n, center, span)?, cable);
        }
        Ok(())
    }

    fn points(&self) -> Vec<Point> {
        let all = self.joined();
        let middles: Vec<f64> = all.iter().map(|s| (s.high + s.low) / 2.0).collect();
        all.iter().enumerate().map(|(i, s)| {
            // a weak signal goes up and down together with the noise, and that isn't something narrow
            let noise = 10_f64.powf((s.least - middles[i]) / 20.0);
            let restless = if noise < 1.0 { 20.0 * ((1.0 + noise) / (1.0 - noise)).log10() } else { f64::INFINITY };
            let db = if s.high - s.low < 3.0 + restless {
                middles[i]
            } else {
                // something narrow, up or down: what stands out against its surroundings counts
                let around = part_of(&middles[i.saturating_sub(6)..(i + 7).min(all.len())], 0.5);
                if s.high - around > around - s.low { s.high } else { s.low }
            };
            Point { f: s.f, db, least: s.least }
        }).collect()
    }
}

/// How much gets through a part, from the lowest to the highest frequency.
pub fn measure(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, cable: &Cable) -> Res<Option<Vec<Point>>> {
    limits.with_settings_back(sa, left, |sa, before| {
        refused(before, limits)?;
        let max = max_hz(&before.main.model);
        before.changed(|s| begin(s, max, CAREFUL)).apply(sa, limits.floor, false)?;
        // What an amplifier makes of the generator's signal could be too strong for INPUT. The spike at 0 Hz is in the way at the
        // left end of a sweep, so the second one looks there
        for (n, (stop, rbw)) in [(max, "BA"), (100e6, "RB100KZ")].into_iter().enumerate() {
            task.done(0.08 * n as f64);
            sa.cmd(&format!("TG CF{} SP{} {rbw}", freq_code(stop / 2.0), freq_code(stop)))?;
            arrive(sa, limits)?;
            let mut most = f64::INFINITY; // an amplifier has to look like one twice
            for _ in 0..2 {
                if most > GAIN {
                    let (sc, counts) = (sa.scale()?, limits.sweep(sa, "")?);
                    limits.check(strongest(&sc, &counts, 1e6), CAREFUL.1)?;
                    let gain = |f: f64, count: u16| level(count, sc.reference) - CAREFUL.0 - (cable.level(f) - SENT);
                    most = most.min(sc.freqs().into_iter().zip(&counts).filter(|(f, _)| *f > CLEAR * stop).map(|(f, c)| gain(f, *c)).fold(f64::MIN, f64::max));
                }
            }
            if most > GAIN {
                return Err(Stop::Failed(format!("what's connected amplifies by {most:.0} dB or more. The filter check is only for parts that don't: an amplifier can put out more than the analyzer's input should get")));
            }
        }
        for (name, v) in [("att", ATT), ("ref", SENT), ("tg", SENT)] {
            sa.set(name, Val::Num(v))?;
        }
        let mut seen = Response::new(max);
        for part in 0..PARTS.len() {
            task.done(0.16 + 0.225 * part as f64);
            let look = overview(sa, limits, part, max)?;
            seen.add_noise(&look, &quiet(sa, limits, &look, part)?, part, cable);
            seen.add(look, cable);
        }
        seen.look_closer(cable, |n, center, span| {
            task.done(1.0 - 0.2 * 0.65_f64.powi(n));
            look(sa, limits, part_at(center), center, span, true)
        })?;
        Ok(seen.points())
    })
}

/// The level at a frequency between the points.
fn at(points: &[Point], f: f64) -> f64 {
    let i = points.partition_point(|p| p.f < f).clamp(1, points.len() - 1);
    let (a, b) = (points[i - 1], points[i]);
    a.db + (b.db - a.db) * ((f - a.f) / (b.f - a.f)).clamp(0.0, 1.0)
}

/// Neighbors that something holds for: the first and the last one of each group.
fn runs(points: &[Point], holds: impl Fn(&Point) -> bool) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = vec![];
    for (i, _) in points.iter().enumerate().filter(|(_, p)| holds(p)) {
        match found.last_mut() {
            Some(r) if r.1 + 1 == i => r.1 = i,
            _ => found.push((i, i)),
        }
    }
    found
}

/// Where at least so much gets through, from which point to which. A dip that's hardly deeper than that doesn't make two of one.
fn passed(points: &[Point], line: f64) -> Vec<(usize, usize)> {
    let mut bands: Vec<(usize, usize)> = vec![];
    for r in runs(points, |p| p.db >= line) {
        match bands.last_mut() {
            Some(b) if points[b.1..r.0].iter().all(|p| p.db >= line - PASS) => b.1 = r.1,
            _ => bands.push(r),
        }
    }
    bands
}

/// Something narrow that a part takes out: the best points on both sides of it, up to an octave away. They can differ, and take off a
/// lot as well, like a ceramic trap from a TV set, which isn't made for 50 ohms (seen on an R3361A). `best`: the most anywhere.
fn trap(points: &[Point], best: f64) -> Option<[usize; 2]> {
    let db = |i: usize| points[i].db.max(points[i].least);
    let place = |f: f64| points.partition_point(|p| p.f < f);
    let highest = |all: std::ops::Range<usize>| all.max_by(|a, b| db(*a).total_cmp(&db(*b)));
    let steps: Vec<usize> = spread(points[0].f, points[points.len() - 1].f).map(place).collect();
    steps.windows(2).filter_map(|s| {
        let low = (s[0]..s[1]).min_by(|a, b| db(*a).total_cmp(&db(*b)))?;
        let sides = [highest(place(points[low].f / 2.0)..low)?, highest(low + 1..place(points[low].f * 2.0))?];
        let side = db(sides[0]).min(db(sides[1]));
        let ends = [(0..low).rev().find(|i| db(*i) > side - 10.0)?, (low..points.len()).find(|i| db(*i) > side - 10.0)?].map(|i| points[i].f);
        (side > best - 15.0 && side - db(low) > 15.0 && ends[1] < 1.5 * ends[0]).then_some((side - db(low), sides))
    }).max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1)
}

/// Whether the loss grows with the frequency like that of a cable, or not at all: what's lost at the lowest frequency, and how much
/// more at the highest. None if it goes up and down, or bends. `samples`: levels at even distances on a logarithmic scale.
fn like_a_cable(points: &[Point], samples: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = samples.len() as f64;
    let (first, last) = (samples[0].0 / 1e9, samples[samples.len() - 1].0 / 1e9);
    // a part of it grows with the root, and the rest evenly
    let fits = [0.0, 0.25, 0.5, 0.75, 1.0].map(|even| {
        let shape = |g: f64| (1.0 - even) * g.sqrt() + even * g;
        let pairs: Vec<(f64, f64)> = samples.iter().map(|(f, db)| (shape(f / 1e9), -db)).collect();
        let (x, y) = (pairs.iter().map(|p| p.0).sum::<f64>() / n, pairs.iter().map(|p| p.1).sum::<f64>() / n);
        let slope = (pairs.iter().map(|p| (p.0 - x) * (p.1 - y)).sum::<f64>() / pairs.iter().map(|p| (p.0 - x).powi(2)).sum::<f64>()).max(0.0);
        let loss = |g: f64| y + slope * (shape(g) - x);
        let wrong = |f: f64, db: f64| (loss(f / 1e9) + db).abs();
        let rough = (samples.iter().map(|(f, db)| wrong(*f, *db).powi(2)).sum::<f64>() / n).sqrt();
        (rough, points.iter().map(|p| wrong(p.f, p.db)).fold(0.0, f64::max), loss(first), loss(last) - loss(first))
    });
    let (rough, worst, least, more) = fits.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    (rough <= 0.35 + 0.03 * more && worst <= 1.5 + 0.1 * more).then_some((least, more))
}

/// What a part does, in numbers. The page makes words of them.
pub fn verdict(points: &[Point]) -> Value {
    let (first, last) = (points[0].f, points[points.len() - 1].f);
    let known = |p: &&Point| p.db > p.least;
    let best = points.iter().filter(known).max_by(|a, b| a.db.total_cmp(&b.db)).copied().unwrap_or(points[0]);
    // where something crosses a level, between a point on this side and its neighbor on the other
    let cross = |a: usize, b: usize, db: f64| {
        let (a, b) = (points[a], points[b]);
        a.f + (b.f - a.f) * ((db - a.db) / (b.db - a.db)).clamp(0.0, 1.0)
    };
    let end = points.len() - 1;
    // both edges of a band. Nothing gets stronger without power: what's above 0 dB comes from the plugs
    let line = |db: f64| db.min(0.0) - PASS;
    let edges = |(a, b): (usize, usize), line: f64| (if a == 0 { first } else { cross(a - 1, a, line) }, if b == end { last } else { cross(b + 1, b, line) });
    let mut bands: Vec<((usize, usize), (f64, f64))> = passed(points, line(best.db)).into_iter().map(|b| (b, edges(b, line(best.db)))).collect();
    // on each side of something narrow, that's compared with this side
    let around = |i: usize| {
        let line = line(points[i].db);
        passed(points, line).into_iter().find(|b| (b.0..=b.1).contains(&i)).map(|b| (b, edges(b, line)))
    };
    let trap = trap(points, best.db).and_then(|[a, b]| Some([around(a)?, around(b)?])).filter(|[a, b]| a.0.0 == 0 || b.0.1 == end);
    let samples: Vec<(f64, f64)> = spread(first, last).map(|f| (f, at(points, f))).collect();
    // the least that gets through anywhere, as far as that's known
    let worst = points.iter().map(|p| p.db.max(p.least)).fold(f64::INFINITY, f64::min);
    // how much it takes off, and up to where that's within 1 dB
    let plain = part_of(&samples.iter().filter(|s| s.0 < 300e6).map(|s| s.1).collect::<Vec<_>>(), 0.5);
    let flat = points.iter().filter(|p| p.f > 1.5 * first).find(|p| (p.db - plain).abs() > 1.05).map_or(last, |p| p.f);
    let cable = like_a_cable(points, &samples);
    let edges: Vec<(f64, f64)> = bands.iter().map(|b| b.1).collect();
    let (open_low, open_high) = (bands[0].0.0 == 0, bands[bands.len() - 1].0.1 == end);
    let (lo, hi) = (edges[0].0, edges[edges.len() - 1].1);
    // how much gets past it on both sides, all in all
    let beside = |from: f64, to: f64| part_of(&spread(from, to).map(|f| at(points, f)).collect::<Vec<_>>(), 0.5);
    // noise is just as even as what comes out of an attenuator
    let only_noise = points.iter().filter(known).count() * 10 < points.len();
    let kind = if jumps(samples.iter().copied(), 5.0) || best.db < -25.0 && (only_noise || cable.is_none_or(|c| c.1 > 5.0) && flat < 300e6) {
        "nothing"
    } else if let Some((loss, more)) = cable {
        match (loss < 1.5, more < 1.5) {
            (true, true) => "straight",
            (true, false) => "cable",
            _ => "attenuator",
        }
    } else if best.db - worst < 8.0 {
        if flat < 100e6 { "uneven" } else if plain > -1.5 { "straight" } else { "attenuator" }
    } else if flat > 300e6 && plain < -1.5 && best.db < plain + 12.0 && worst > plain - 20.0 {
        "attenuator" // that isn't one farther up
    } else if let Some(both) = trap {
        bands = both.to_vec();
        "bandstop"
    } else {
        match edges.len() {
            1 if open_low => "lowpass",
            1 if open_high => "highpass",
            // on a scale from 0.3 MHz to 2.6 GHz, many filters get worse again far away
            1 if hi > 8.0 * lo && beside(hi, last) > best.db - 20.0 => "highpass",
            1 if hi > 8.0 * lo && beside(first, lo) > best.db - 20.0 => "lowpass",
            1 => "bandpass",
            _ if open_low && edges[1].0 > 8.0 * edges[0].1 => "lowpass",
            _ if open_low && edges[1].1 > 2.0 * edges[1].0 => "bandstop",
            _ => "several",
        }
    };
    let least = |points: &[Point]| {
        let low = points.iter().fold(points[0], |l, p| if p.db.max(p.least) < l.db.max(l.least) { *p } else { l });
        json!({"f": low.f.round(), "db": round(low.db.max(low.least)), "sure": low.db > low.least})
    };
    // what a band-stop filter takes out
    let gap = (kind == "bandstop").then(|| {
        let mut gap = least(&points[bands[0].0.1..=bands[1].0.0]);
        (gap["lo"], gap["hi"]) = (json!(bands[0].1.1.round()), json!(bands[1].1.0.round()));
        gap
    });
    let bands: Vec<Value> = bands.iter().filter(|_| kind != "nothing").map(|((a, b), (lo, hi))| {
        let top = points[*a..=*b].iter().fold(points[*a], |t, p| if p.db > t.db { *p } else { t });
        json!({"lo": lo.round(), "hi": hi.round(), "f": top.f.round(), "db": round(top.db), "mid": round(beside(*lo, *hi))})
    }).collect();
    // where it holds back at least so much
    let stops: Vec<Value> = [20.0, 30.0, 40.0, 50.0, 60.0, 70.0].iter().map(|by| {
        let held = |p: &Point, by: f64| p.db.max(p.least) <= -by;
        let mut all: Vec<(usize, usize)> = vec![];
        for r in runs(points, |p| held(p, *by)) {
            match all.last_mut() {
                // noise goes up and down
                Some(s) if points[s.1..r.0].iter().all(|p| held(p, by - 1.5)) => s.1 = r.1,
                _ => all.push(r),
            }
        }
        all.retain(|(a, b)| b - a >= 2);
        json!([by, all.iter().map(|(a, b)| [if *a == 0 { first } else { cross(a - 1, *a, -by) }, if *b == end { last } else { cross(b + 1, *b, -by) }].map(f64::round)).collect::<Vec<_>>()])
    }).collect();
    json!({"kind": kind, "start": first.round(), "stop": last.round(), "best": {"f": best.f.round(), "db": round(best.db)}, "plain": round(plain), "flat": flat.round(), "low": least(points), "bands": bands, "gap": gap, "stops": stops})
}

fn round(db: f64) -> f64 {
    (db * 100.0).round() / 100.0
}

/// The parts that were checked, each in a file, and the cable they're compared with.
pub struct Bench {
    pub cable: Option<Arc<Cable>>,
    pub store: Store,
    /// The file of the last one.
    last: Option<String>,
}

impl Bench {
    pub fn new(folder: PathBuf) -> Self {
        Self { cable: None, store: Store::new(folder, "filter", ".csv"), last: None }
    }

    /// Save one: a line that says where it's from, and the numbers for a spreadsheet.
    pub fn save(&mut self, name: &str, points: &[Point], model: &str, now: f64) -> Res<()> {
        let head = json!({"format": FORMAT, "model": model, "at": now, "cable": self.cable.as_ref().map(|c| c.at)});
        let mut text = format!("# {head}\nfreq_hz,through_db,noise_db\n");
        for p in points {
            text += &format!("{:.0},{:.2},{:.2}\n", p.f, p.db, p.least);
        }
        let file = if name.trim().is_empty() {
            let (file, _) = self.store.create()?;
            self.store.write(&file, text.as_bytes(), true)?;
            file
        } else {
            // the next one of the same name gets a number
            let file = (1..).map(|n| self.store.file_name(&if n == 1 { name.to_string() } else { format!("{} {n}", name.trim()) }))
                .find(|f| f.as_ref().map_or(true, |f| !self.store.folder.join(f).exists())).expect("one of them is free")?;
            self.store.write(&file, text.as_bytes(), false)?;
            file
        };
        self.last = Some(file);
        Ok(())
    }

    pub fn rename(&mut self, name: &str, to: &str) -> Res<String> {
        let new = self.store.rename(name, to)?;
        if self.last.as_deref() == Some(name) {
            self.last = Some(new.clone());
        }
        Ok(new)
    }

    /// What's in a file: its first line, and what the points say. A newer version may understand old ones better.
    fn read(&self, name: &str) -> Option<Value> {
        let mut text = String::new();
        File::open(self.store.path(name).ok()?).ok()?.take(1 << 24).read_to_string(&mut text).ok()?;
        let mut lines = text.lines();
        let mut head: Value = serde_json::from_str(lines.next()?.strip_prefix("# ")?).ok().filter(|h: &Value| h["format"] == FORMAT)?;
        let mut points: Vec<Point> = vec![];
        for line in lines.skip(1) {
            let numbers: Vec<f64> = line.split(',').filter_map(|n| n.trim().parse().ok().filter(|n: &f64| n.is_finite())).collect();
            if let [f, db, least] = numbers[..] {
                if points.last().map_or(0.0, |p| p.f) < f {
                    points.push(Point { f, db, least });
                }
            }
        }
        if points.len() < POINTS {
            return None;
        }
        if let (Value::Object(h), Value::Object(v)) = (&mut head, verdict(&points)) {
            h.extend(v);
        }
        head["name"] = json!(name);
        Some(head)
    }

    /// All files, the newest first.
    pub fn json(&self) -> Value {
        let mut all: Vec<Value> = self.store.names().iter().filter_map(|n| self.read(n)).collect();
        all.sort_by(|a, b| b["at"].as_f64().partial_cmp(&a["at"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        json!({"folder": self.store.folder.display().to_string(), "cable": self.cable.as_ref().map(|c| c.at), "last": self.last, "list": all})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};
    use crate::ruler::Ruler;
    use crate::store::tests::Folder;
    use std::sync::Mutex;

    fn power(all: &[f64]) -> f64 {
        10.0 * all.iter().map(|l| 10_f64.powf(l / 10.0)).sum::<f64>().log10()
    }

    /// A few invented parts: how much gets through at a frequency, in dB.
    fn low(f: f64, edge: f64, n: i32) -> f64 { -10.0 * (1.0 + (f / edge).powi(2 * n)).log10() }
    fn band(f: f64, middle: f64, width: f64, loss: f64, rest: f64) -> f64 { power(&[-loss - 10.0 * (1.0 + (2.0 * (f - middle) / width).powi(12)).log10(), -rest]) }
    fn notch(f: f64, middle: f64, width: f64, deep: f64) -> f64 { power(&[-10.0 * (1.0 + (width / 2.0 / (f - middle).abs().max(1.0)).powi(2)).log10(), -deep]) }
    fn cable(f: f64) -> f64 { -0.3 - 1.4 * (f / 1e9).sqrt() - 0.3 * (f / 170e6).sin() }
    /// A trap for TV sound: much gets lost next to it as well, more above than below. Far away, it slowly lets signals through again.
    fn ceramic(f: f64) -> f64 { power(&[-16.5 + low(f, 7e6, 2) + notch(f, 6.5e6, 0.7e6, 36.0), -25.0 + 10.0 * (f / 2.6e9).log10()]) }
    /// A plug whose pin touches nothing.
    fn gap(f: f64) -> f64 { let x = 200.0 * PI * f * 0.106e-12; 20.0 * (x / x.hypot(1.0)).log10() }
    /// What goes back and forth between a gap and both sockets, as on the real one: the times are `ToTG` and `ToIN`, in ns.
    fn ripples(a: &Air, f: f64) -> f64 {
        let ripple = |time: &str, much: f64, turn: f64| a.set.get(time).map_or(0.0, |ns| 0.9 * much * (2.0 * PI * f * ns * 1e-9 + turn).cos());
        let (level, att) = (a.of("TGL") < -15.0, a.of("AT") > 15.0);
        ripple("ToTG", if level { 0.82 } else { 1.0 }, if level { 0.75 } else { 0.0 }) + ripple("ToIN", if att { 0.66 } else { 1.0 }, if att { 0.37 } else { 0.0 })
    }

    /// What the analyzer sees with `part` between the cables: its frequencies are off as far as the real one's can be. With an
    /// antenna (`ANT`), the generator's signal doesn't get there. `late`: by how much everything is too far to the right.
    fn trace(a: &Air, part: &dyn Fn(f64) -> f64, late: f64) -> Vec<f64> {
        let ruler = if a.of("SW") >= 0.2 { Ruler { stretch: 1.006, shift: 0.0015 } } else { Ruler { stretch: 1.022, shift: 0.003 } };
        let is = |k: &str, v: f64| a.set.get(k) == Some(&v);
        let (antenna, lowest, rbw) = (is("ANT", 1.0), is("DM", 2.0), a.of("RB"));
        (0..POINTS).map(|i| {
            let noise = a.noise(i) + 10.0 * (rbw / 30e3).log10() - if lowest { 9.0 } else { 0.0 };
            let all: Vec<f64> = (0..9).map(|k| {
                let f = (a.of("CF") - late + ruler.offset(i as f64 + (f64::from(k) - 4.0) / 9.0, a.of("SP"))).abs();
                let spike = 3.0 + a.of("AT") - (3.0 * (2.0 * f / rbw).powi(2)).min(150.0);
                let sent = if is("TG", 1.0) && !antenna { a.of("TGL") + cable(f) + part(f) + ripples(a, f) } else { -200.0 };
                power(&[noise, spike, sent, if antenna { -45.0 - a.filter(f, 98e6).min(150.0) } else { -200.0 }])
            }).collect();
            // no level is quite steady, and the weaker it is, the more that shows
            let (level, shaky) = (part_of(&all, if lowest { 0.0 } else { 1.0 }), ((i * 29 + usize::from(lowest) * 5) % 13) as f64 / 6.0 - 1.0);
            level + shaky * (0.06 + 4.0 * 10_f64.powf((noise - level) / 20.0)).min(1.0)
        }).collect()
    }

    type Part = Arc<Mutex<Box<dyn Fn(f64) -> f64 + Send>>>;

    struct Setting {
        sa: R3361,
        air: Arc<Mutex<Air>>,
        part: Part,
        task: Arc<Task>,
    }

    impl Setting {
        fn new() -> Self {
            let part: Part = Arc::new(Mutex::new(Box::new(|_| 0.0)));
            let there = part.clone();
            let mut last = ((0.0, 0.0), 0.0);
            let (sa, air) = analyzer(10.0, move |a| {
                // after every jump, the first sweeps are off: so many (`LATE`)
                let now = (a.of("CF"), a.of("SP"));
                last = (now, if last.0 == now { last.1 + 1.0 } else { 1.0 });
                trace(a, &**lock(&there), if last.1 > a.of("LATE") { 0.0 } else { 0.04 * now.1 })
            });
            {
                let mut a = lock(&air);
                a.model = "R3361A";
                a.set.extend([("TGL".to_string(), -20.0), ("SW".to_string(), 0.05), ("LATE".to_string(), 1.0)]);
            }
            Self { sa, air, part, task: Arc::default() }
        }

        fn limits<T>(&mut self, floor: f64, f: impl FnOnce(&mut R3361, &Limits, &Task, &mut Option<Setup>) -> Res<Option<T>>) -> Res<Option<T>> {
            let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
            let (task, mut left) = (self.task.clone(), None);
            task.begin("filter", (0, 0));
            let res = f(&mut self.sa, &Limits { floor, judge: &judge, cancelled: &|| task.cancelled() }, &task, &mut left);
            assert!(left.is_none(), "the settings are back");
            task.end(&res);
            res
        }

        fn cable(&mut self) -> Res<Option<Cable>> {
            self.limits(10.0, |sa, limits, task, left| Cable::measure(sa, limits, task, left, 1.0))
        }

        fn check(&mut self, cable: &Cable, part: impl Fn(f64) -> f64 + Send + 'static) -> Res<Option<Vec<Point>>> {
            *lock(&self.part) = Box::new(part);
            lock(&self.air).sweeps = 0;
            self.limits(10.0, |sa, limits, task, left| measure(sa, limits, task, left, cable))
        }
    }

    /// The same without an analyzer, which takes no time. And where it looked closer: the centers.
    fn see(part: &dyn Fn(f64) -> f64) -> (Vec<Point>, Vec<f64>) {
        let look = |n: usize, center: f64, span: f64, close: bool, part: Option<&dyn Fn(f64) -> f64>| {
            let set = [("CF", center), ("SP", span), ("RB", PARTS[n].2), ("AT", ATT), ("SW", if close { 0.2 } else { 0.05 }), ("TGL", SENT), ("TG", f64::from(u8::from(part.is_some())))];
            let mut a = Air { set: set.map(|(k, v)| (k.to_string(), v)).into(), trace: Box::new(|_| vec![]), sweeps: 0, on_sweep: Box::new(|_| {}), sent: vec![], model: "" };
            let [high, low] = [1.0, 2.0].map(|detector| {
                a.set.insert("DM".into(), detector);
                trace(&a, part.unwrap_or(&|_| 0.0), 0.0).into_iter().map(|l| ((l * 5.0).round() / 5.0).clamp(BOTTOM, SENT + 10.0)).collect::<Vec<f64>>()
            });
            Look { start: center - span / 2.0, stop: center + span / 2.0, high, low, close, stretch: 1.0 }
        };
        let all = |part: Option<&dyn Fn(f64) -> f64>| -> Vec<Look> {
            (0..3).map(|n| (n, PARTS[n].0, PARTS[n].1.min(2.6e9))).map(|(n, a, b)| look(n, (a + b) / 2.0, b - a, false, part)).collect()
        };
        let cable = Cable { at: 1.0, looks: all(Some(&|_| 0.0)) };
        let mut seen = Response::new(2.6e9);
        for (n, (l, quiet)) in all(Some(part)).into_iter().zip(all(None)).enumerate() {
            seen.add_noise(&l, &quiet.high, n, &cable);
            seen.add(l, &cable);
        }
        let mut centers = vec![];
        let closer = seen.look_closer(&cable, |_, center, span| {
            centers.push(center);
            Ok(look(part_at(center), center, span, true, Some(part)))
        });
        assert!(closer.is_ok());
        (seen.points(), centers)
    }

    fn near(v: &Value, want: f64, share: f64) {
        let v = v.as_f64().unwrap();
        assert!((v - want).abs() <= share * want.abs(), "{v} instead of {want}");
    }

    /// Where it holds back so much.
    fn stop(v: &Value, by: f64) -> &Vec<Value> {
        v["stops"].as_array().unwrap().iter().find(|s| s[0] == by).unwrap()[1].as_array().unwrap()
    }

    #[test]
    fn it_tells_what_a_part_is() {
        let is = |kind: &str, part: &dyn Fn(f64) -> f64| {
            let v = verdict(&see(part).0);
            assert_eq!(v["kind"], kind, "{v}");
            v
        };
        // how far from the edge of `low` it holds back so much
        let far = |by: f64, n: i32| (10_f64.powf(by / 10.0) - 1.0).powf(0.5 / f64::from(n));

        let v = is("lowpass", &|f| low(f, 31e6, 7));
        near(&v["bands"][0]["hi"], 31e6, 0.005);
        assert_eq!((v["bands"][0]["lo"] == v["start"], v["best"]["db"].as_f64().unwrap().abs() < 0.2), (true, true), "{v}");
        for by in [20.0, 40.0, 60.0] {
            let s = stop(&v, by);
            assert!(s.len() == 1 && s[0][1] == v["stop"], "{v}");
            near(&s[0][0], 31e6 * far(by, 7), 0.01);
        }
        assert!(v["low"]["sure"] == false && v["low"]["db"].as_f64().unwrap() < -70.0, "{v}");

        let v = is("highpass", &|f| low(1e16 / f, 100e6, 7));
        near(&v["bands"][0]["lo"], 100e6, 0.01);
        near(&stop(&v, 40.0)[0][1], 100e6 / far(40.0, 7), 0.01);
        // a little more than everything is still everything
        near(&is("highpass", &|f| low(1e16 / f, 100e6, 3) + 0.8 * (f / 2.6e9).powi(2))["bands"][0]["lo"], 100e6, 0.02);

        // like many for LoRa
        let v = is("bandpass", &|f| band(f, 915e6, 27e6, 2.2, 52.0));
        near(&v["bands"][0]["lo"], 901.5e6, 0.0005);
        near(&v["bands"][0]["hi"], 928.5e6, 0.0005);
        near(&v["best"]["db"], -2.2, 0.1);
        assert_eq!((stop(&v, 40.0).len(), stop(&v, 50.0).len(), stop(&v, 60.0).len()), (2, 2, 0), "{v}");

        // much narrower than two points of the first sweeps
        let v = is("bandpass", &|f| band(f, 10.7e6, 15e3, 3.0, 60.0));
        near(&v["bands"][0]["lo"], 10.6925e6, 0.0001);
        near(&v["bands"][0]["hi"], 10.7075e6, 0.0001);
        near(&v["best"]["db"], -3.0, 0.1);

        let v = is("bandstop", &|f| notch(f, 146.94e6, 0.4e6, 35.0));
        near(&v["bands"][0]["hi"], 146.74e6, 0.0002);
        near(&v["bands"][1]["lo"], 147.14e6, 0.0002);
        near(&stop(&v, 30.0)[0][0], 146.93e6, 0.0002);
        near(&v["gap"]["f"], 146.94e6, 0.0001);
        near(&v["gap"]["db"], -35.0, 0.05);

        // both sides of it can be different, and weak as well
        let v = is("bandstop", &ceramic);
        near(&v["gap"]["f"], 6.5e6, 0.002);
        near(&v["gap"]["db"], -49.5, 0.03);
        near(&v["bands"][0]["mid"], -16.6, 0.02);
        near(&v["bands"][1]["mid"], -21.8, 0.04);
        assert!(v["bands"][0]["lo"] == v["start"] && v["bands"][1]["hi"].as_f64().unwrap() < 12e6, "{v}");
        let v = is("bandstop", &|f| -10.0 - 5.0 / (1.0 + (f / 50e6).powi(6)) + notch(f, 50e6, 6e6, 40.0));
        near(&v["bands"][0]["mid"], -15.0, 0.02);
        near(&v["bands"][1]["mid"], -10.0, 0.02);
        // even if more gets through far away
        is("bandstop", &|f| power(&[ceramic(f), -8.0 + 30.0 * (f / 2.6e9).log10()]));
        // close to the end, and before a low-pass filter
        let v = is("bandstop", &|f| -0.5 + notch(f, 2.2e9, 60e6, 40.0));
        near(&v["gap"]["lo"], 2.17e9, 0.002);
        let v = is("bandstop", &|f| low(f, 1e9, 5) + notch(f, 98e6, 20e6, 40.0));
        near(&v["bands"][1]["hi"], 1e9, 0.01);
        // a low-pass filter can have one behind its edge, where not much gets through anyway
        is("lowpass", &|f| power(&[low(f, 31e6, 7), -42.0]) + notch(f, 45e6, 8e6, 30.0));
        is("several", &|f| power(&[band(f, 915e6, 26e6, 1.0, 50.0), band(f, 1015e6, 30e6, 1.5, 50.0)]));

        // one that lets signals through again farther up, and one with two bands
        let v = is("lowpass", &|f| power(&[low(f, 31e6, 5), low(2.5e18 / f, 1.7e9, 5)]));
        assert!(v["bands"].as_array().unwrap().len() == 2 && stop(&v, 20.0)[0][1].as_f64().unwrap() < 1.4e9, "{v}");
        let v = is("several", &|f| power(&[band(f, 435e6, 30e6, 1.0, 50.0), band(f, 1270e6, 60e6, 1.5, 50.0)]));
        near(&v["bands"][1]["f"], 1270e6, 0.03);
        // a wide one that loses more and more at its upper end
        is("highpass", &|f| low(2e16 / f, 200e6, 5) - (f / 1.1e9).powi(2));

        let v = is("attenuator", &|_| -10.0);
        assert!(v["flat"] == v["stop"], "{v}");
        near(&v["plain"], -10.0, 0.01);
        is("attenuator", &|_| -30.0);
        let v = is("attenuator", &|f| -20.0 - 3.0 * (f / 2.6e9).powi(2) * (1.0 + (f / 40e6).sin()));
        assert!((1e9..2.2e9).contains(&v["flat"].as_f64().unwrap()), "{v}");
        is("attenuator", &|f| -10.0 + 7.0 * (f / 2.6e9).powi(3) * (f / 60e6).sin());
        is("bandpass", &|f| band(f, 2.45e9, 80e6, 1.5, 48.0));
        is("cable", &|f| -0.1 - 5.0 * (f / 1e9).sqrt() - 1.2 * f / 1e9);
        is("cable", &|f| -0.7 * (f / 1e9).sqrt() - 0.9 * f / 1e9);
        is("straight", &|_| 0.0);
        is("straight", &|f| -0.1 - 0.2 * f / 1e9);
        is("uneven", &|f| -3.0 - 3.0 * (f / 20e6).sin());
        is("nothing", &|_| -90.0);
        is("nothing", &|f| -85.0 + 35.0 * f / 2.6e9);
        // a loose plug isn't a high-pass filter, but the third connector of a coupler for 0.5 to 2.6 GHz is almost one
        is("nothing", &gap);
        is("highpass", &|f| -20.0 - 10.0 * (1.0 + (0.5e9 / f).powi(2)).log10());
    }

    #[test]
    fn noise_is_nothing_narrow() {
        let mut seen = Response::new(2.6e9);
        // not much stronger than the noise, like a real filter with a plug that made no contact
        let shake = |i: usize| (i * 7 % 5) as f64 * 0.5;
        let (mut high, mut low): (Vec<f64>, Vec<f64>) = (0..POINTS).map(|i| (-66.0 - shake(i), -78.0 - shake(i + 3))).unzip();
        (high[300], low[300]) = (-20.0, -70.0);
        (high[500], low[500]) = (-31.0, -80.0);
        seen.looks.push(Look { start: 25e6, stop: 300e6, high, low, close: false, stretch: 1.0 });
        seen.noise = vec![(25e6, -74.0), (300e6, -74.0)];
        let mut p = seen.points();
        assert_eq!((p.remove(500).db, p.remove(300).db), (-31.0, -20.0), "that's narrow");
        assert!(p.iter().all(|p| (-75.0..-71.0).contains(&p.db)), "{p:?}");
    }

    #[test]
    fn it_only_looks_closer_where_that_helps() {
        assert_eq!([&(|_| -10.0) as &dyn Fn(f64) -> f64, &|_| -90.0, &|f| -5.0 * (f / 1e9).sqrt()].map(|part| see(part).1.len()), [0, 0, 0]);
        // all at the notch, and none where the level creeps up again
        let looks = see(&ceramic).1;
        assert!((1..4).contains(&looks.len()) && looks.iter().all(|f| (4e6..20e6).contains(f)), "{looks:?}");
        for part in [&(|f| low(f, 31e6, 7)) as &dyn Fn(f64) -> f64, &|f| band(f, 915e6, 27e6, 2.2, 52.0), &|f| band(f, 10.7e6, 15e3, 3.0, 60.0), &|f| band(f, 9e6, 2.4e3, 4.0, 70.0)] {
            let (points, looks) = see(part);
            assert!((1..CLOSER as usize).contains(&looks.len()), "{looks:?}");
            assert!(points.windows(2).all(|p| p[0].f < p[1].f));
            // from one to the next, no more than that
            let steps = points.windows(2).filter(|p| p[0].db.min(p[1].db) > -40.0).map(|p| (p[0].db - p[1].db).abs()).fold(0.0, f64::max);
            assert!(steps < 9.0, "{steps}");
        }
    }

    #[test]
    fn from_the_cable_to_the_file() {
        let mut s = Setting::new();
        let cable = s.cable().unwrap().unwrap();
        assert!((cable.level(1e9) - SENT - super::tests::cable(1e9)).abs() < 0.3);
        let points = s.check(&cable, |f| low(f, 31e6, 7)).unwrap().unwrap();
        {
            let a = lock(&s.air);
            assert_eq!(["TG", "TGL", "AT", "RE", "CF", "SP"].map(|k| a.of(k)), [0.0, -20.0, 10.0, 0.0, 1e9, 5e6], "everything is back");
            assert!((17..=21).contains(&a.sweeps), "{}", a.sweeps);
        }
        assert_eq!(s.task.json()["state"], "done");

        let folder = Folder::new("filters");
        let mut b = Bench::new(folder.0.clone());
        assert!(b.json()["cable"].is_null());
        b.cable = Some(Arc::new(cable));
        for (n, name) in ["30 MHz: low-pass", " 30 MHz: low-pass ", ""].into_iter().enumerate() {
            b.save(name, &points, "R3361A", n as f64).unwrap();
        }
        let v = b.json();
        let names: Vec<&str> = v["list"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert!(names[0].starts_with("filter-2") && names[1..] == ["30 MHz low-pass 2.csv", "30 MHz low-pass.csv"], "{names:?}");
        assert_eq!((&v["last"], &v["cable"], &v["list"][1]["kind"]), (&json!(names[0]), &json!(1.0), &json!("lowpass")));
        let text = std::fs::read_to_string(b.store.path(names[1]).unwrap()).unwrap();
        assert_eq!(text.lines().nth(1), Some("freq_hz,through_db,noise_db"));
        assert!(text.lines().count() == points.len() + 2 && text.lines().skip(2).all(|l| l.split(',').all(|n| n.parse::<f64>().is_ok())));
        let new = b.rename(names[0], "another").unwrap();
        assert_eq!((b.json()["last"].as_str(), b.json()["list"].as_array().unwrap().len()), (Some(&*new), 3));
        std::fs::write(folder.0.join("something else.csv"), "1,2\n").unwrap();
        // what isn't whole can't be told either
        std::fs::write(folder.0.join("cut off.csv"), text.lines().take(100).collect::<Vec<_>>().join("\n")).unwrap();
        assert_eq!(b.json()["list"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_sweep_that_comes_too_early() {
        let mut s = Setting::new();
        let cable = s.cable().unwrap().unwrap();
        let v = verdict(&s.check(&cable, |f| low(f, 31e6, 3)).unwrap().unwrap());
        near(&v["bands"][0]["hi"], 31e6, 0.01);
        // the first one doesn't count anyway, but the second one does
        for late in [1.0, 2.0] {
            lock(&s.air).set.insert("LATE".into(), late);
            let v = verdict(&s.check(&cable, |f| band(f, 915e6, 27e6, 2.2, 52.0)).unwrap().unwrap());
            assert_eq!(v["kind"], "bandpass", "{late}: {v}");
            near(&v["bands"][0]["lo"], 901.5e6, 0.001);
            near(&v["bands"][0]["hi"], 928.5e6, 0.001);
        }
    }

    #[test]
    fn where_the_gap_is() {
        let mut s = Setting::new();
        *lock(&s.part) = Box::new(gap);
        // in ns, there and back. The first one is like the one on the real analyzer
        for (tg, input, place) in [(0.85, 5.2, "a gap, right next to TG OUTPUT."), (5.2, 0.85, "a gap, right next to INPUT."), (20.6, 5.6, "a gap, about 50 cm from INPUT."), (10.6, 50.0, "a gap, about 100 cm from TG OUTPUT.")] {
            lock(&s.air).set.extend([("ToTG".to_string(), tg), ("ToIN".to_string(), input)]);
            let said = s.cable().err().unwrap();
            assert!(said.contains(place), "{said}");
            assert_eq!(["TG", "TGL", "AT"].map(|k| lock(&s.air).of(k)), [0.0, -20.0, 10.0], "everything is back");
        }
        // without ripples, it says nothing about the place
        lock(&s.air).set.retain(|k, _| !k.starts_with("To"));
        assert!(s.cable().err().unwrap().contains("a gap. A"));
        // with long cables, high frequencies get weaker again
        *lock(&s.part) = Box::new(|f| gap(f) - 7.0 * (f / 1e9).sqrt());
        assert!(s.cable().err().unwrap().contains("a gap. A"));
    }

    #[test]
    fn what_has_to_be_connected() {
        let mut s = Setting::new();
        let set = |s: &Setting, k: &str, v: f64| lock(&s.air).set.insert(k.into(), v);
        let sent = |s: &Setting| std::mem::take(&mut lock(&s.air).sent).join(" ");
        let off = |s: &Setting| assert!(lock(&s.air).of("TG") == 0.0 && lock(&s.air).of("TGL") == -20.0, "the generator is as it was");
        // the antenna is still on INPUT: then the generator doesn't even go on
        set(&s, "ANT", 1.0);
        sent(&s);
        assert!(s.cable().err().unwrap().contains("antenna"));
        assert!(!sent(&s).split(' ').any(|c| c == "TG"));
        set(&s, "ANT", 0.0);
        *lock(&s.part) = Box::new(|_| -200.0);
        assert!(s.cable().err().unwrap().contains("no signal"));
        // a filter that nobody took out, whatever it lets through
        for part in [(|f| low(f, 31e6, 7)) as fn(f64) -> f64, |f| band(f, 915e6, 27e6, 2.2, 52.0)] {
            *lock(&s.part) = Box::new(part);
            assert!(s.cable().err().unwrap().contains("Take the filter out"));
        }
        off(&s);
        *lock(&s.part) = Box::new(|_| 0.0);
        let cable = s.cable().unwrap().unwrap();
        // an amplifier never gets the full level
        sent(&s);
        assert!(s.check(&cable, |f| 20.0 + low(1e14 / f, 50e6, 1)).err().unwrap().contains("amplifies by 20 dB"));
        assert!(!sent(&s).contains("TGL-10DB"));
        off(&s);
        // stopped in the middle
        lock(&s.air).on_sweep = Box::new({ let task = s.task.clone(); move |n| if n == 4 { task.stop() } });
        assert!(s.check(&cable, |_| -3.0).unwrap().is_none());
        assert_eq!((s.task.json()["state"].clone(), lock(&s.air).sweeps), (json!("stopped"), 4));
        off(&s);
        let refused = |s: &mut Setting, floor: f64| s.limits(floor, |sa, limits, task, left| measure(sa, limits, task, left, &cable)).unwrap_err();
        assert!(refused(&mut s, 30.0).contains("transmitter"));
        let (sa, air) = analyzer(10.0, |a| trace(a, &|_| 0.0, 0.0));
        (s.sa, s.air) = (sa, air);
        assert!(refused(&mut s, 10.0).contains("tracking generator"));
    }
}
