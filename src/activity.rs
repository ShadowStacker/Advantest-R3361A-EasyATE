//! What was on the air, worked out from the lines of the waterfall: which transmissions there were, when and how strong, and
//! how busy every channel was. It needs nothing but these lines. So it also works for a recording from last week, and can be
//! done again with other rules.
//!
//! A line is one sweep, about four of them a second, and it's at any frequency only for a moment. The share of sweeps with
//! a signal on a channel is the share of the time that the channel is in use, also if most of its signals are shorter than
//! the time from sweep to sweep. Only their number is too low then.
use crate::history::{find, highs, Line, Lines};
use crate::measure::{clear_from, hills, middle_at, Hill};
use crate::prologix::Res;
use crate::r3361::{above_dbm, Scale, POINTS};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::ops::Range;

/// Positions are told in half points of the sweep.
const BINS: usize = 2 * POINTS - 1;
/// Transmissions that are kept. Older ones still count for their channel.
const LOG: usize = 10_000;
/// More signals than this in one sweep, or places in a list, are of no use.
const MOST: usize = 150;
/// A transmission is over when it's missing in this many sweeps, and for this long, in ms.
const MISSED: (u32, f64) = (2, 600.0);
/// How far above its middle single points of the noise get, as a multiple of what one in twenty reaches. Hardly any is above the
/// first in two sweeps in a row, and above the second in one of a night's sweeps (measured on an R3361A, 27 MHz to 2.4 GHz).
const TAIL: [f64; 2] = [3.2, 4.8];
/// One in twenty can't be further above the middle than this, in dB, even if there's only one look at every point. If it is,
/// that's from signals: the band is full of them.
const LONGEST_TAIL: f64 = 6.5;

/// Signals with at least this many points are wide. They are as uneven as the noise, so go by the average of `SMOOTH` points to
/// both sides. That has to fall by `GAP` dB between two of them.
const WIDE: usize = 30;
const SMOOTH: usize = 4;
const GAP: f64 = 10.0;

/// The middle of a narrow signal is halfway between the points where it's this much lower than at its top, in dB.
pub const MIDDLE: f64 = 10.0;

/// What counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// Only sweeps over exactly this range.
    pub start: f64,
    pub stop: f64,
    /// In dB. A signal has to be this far above the noise.
    pub margin: f64,
    /// How wide a channel is, in Hz. 0 if that isn't known.
    pub width: f64,
    /// If the channels are evenly spaced: the middle of one of them, and how far it is to the next, in Hz.
    pub raster: Option<(f64, f64)>,
    /// Whether signals count that are narrower than the filter. They are clicks, or so short that they were over before the
    /// sweep got to the next point.
    pub bursts: bool,
}

/// The noise isn't the same everywhere. So it's told for pieces of this many points.
const PIECE: usize = 50;
const PIECES: usize = POINTS / PIECE;
/// Its level is the middle one of this many sweeps.
const SWEEPS: usize = 15;
/// A piece that's this far above the quiet ones, in dB, isn't noise but a wide signal.
const UNEVEN: f64 = 8.0;

#[derive(Default)]
struct Noise {
    /// For each of the last sweeps, the lowest quarter in every piece, and how far above that the middle is and what only one
    /// point in twenty reaches.
    last: VecDeque<([f64; PIECES], [f64; 2])>,
    /// These two distances again, but from sweep to sweep at the same point. A band that's full of stations has very different
    /// levels side by side, but they don't change much. It's worked out from some of the sweeps, now and then.
    change: Option<[f64; 2]>,
    some: Vec<Vec<f64>>,
    /// Sweeps so far.
    count: usize,
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The lowest quarter, the middle, and what only one in twenty reaches.
fn quarters(mut v: Vec<f64>) -> [f64; 3] {
    v.sort_by(f64::total_cmp);
    [v[v.len() / 4], v[v.len() / 2], v[v.len() * 19 / 20]]
}

/// How far these are apart. Signals make it more, so go by the pieces where it's less.
fn spread(parts: &[[f64; 3]]) -> [f64; 2] {
    [1, 2].map(|i| {
        let mut v: Vec<f64> = parts.iter().map(|p| p[i] - p[i - 1]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 3]
    })
}

impl Noise {
    /// The middle of the noise in every piece, for a sweep in dBm, and how far above that one point in twenty is.
    fn next(&mut self, levels: &[f64], first: usize) -> ([f64; PIECES], f64) {
        let mut parts = [[0.0; 3]; PIECES];
        for p in (0..PIECES).rev() {
            let end = if p == PIECES - 1 { POINTS } else { (p + 1) * PIECE };
            let v = levels[(p * PIECE).max(first).min(end)..end].to_vec();
            parts[p] = if v.len() < PIECE / 2 && p < PIECES - 1 { parts[p + 1] } else { quarters(v) };
        }
        // where it's high in only one or two pieces, that's a signal
        let low = |from: usize| parts[from.saturating_sub(2)..(from + 1).min(PIECES)].iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let own = std::array::from_fn(|p| (p..p + 3).map(low).fold(f64::NEG_INFINITY, f64::max));
        if self.last.len() == SWEEPS {
            self.last.pop_front();
        }
        self.last.push_back((own, spread(&parts)));
        if self.count % (10 * SWEEPS) < SWEEPS {
            self.some.push(levels.to_vec());
        }
        self.count += 1;
        if self.some.len() == SWEEPS {
            let some = std::mem::take(&mut self.some);
            let off: Vec<Vec<f64>> = (first..POINTS).map(|i| {
                let here: Vec<f64> = some.iter().map(|l| l[i]).collect();
                let m = middle(here.clone());
                here.into_iter().map(|l| l - m).collect()
            }).collect();
            self.change = Some(spread(&off.chunks(PIECE).map(|p| quarters(p.concat())).collect::<Vec<_>>()));
        }
        let [half, tail] = [0, 1].map(|i| middle(self.last.iter().map(|l| l.1[i]).collect()).min(self.change.map_or(LONGEST_TAIL, |c| c[i].min(LONGEST_TAIL))));
        // if it has just gone up everywhere, that's no signal either
        let mut noise: [f64; PIECES] = std::array::from_fn(|p| middle(self.last.iter().map(|l| l.0[p]).collect()).max(own[p]) + half);
        let mut sorted = noise;
        sorted.sort_by(f64::total_cmp);
        noise.iter_mut().for_each(|n| *n = n.min(sorted[PIECES / 4] + UNEVEN));
        (noise, tail)
    }
}

/// A signal in one sweep. Its middle and its width are in points.
struct Hit {
    at: f64,
    width: f64,
    level: f64,
    /// It's too strong to be noise. A weaker one has to be there in two sweeps in a row.
    sure: bool,
}

#[derive(Clone)]
struct Transmission {
    at: f64,
    width: f64,
    level: f64,
    first: f64,
    last: f64,
    sweeps: u32,
    /// Sweeps since it was last there.
    missed: u32,
    /// Whether it counts, also if it's never there again.
    sure: bool,
    counted: bool,
}

/// What was at one position, in all the time.
#[derive(Clone, Default)]
struct Bin {
    hits: u32,
    starts: u32,
    width: f64,
    seen: Option<Seen>,
}

#[derive(Clone, Copy)]
struct Seen {
    first: f64,
    last: f64,
    level: f64,
}

impl Seen {
    fn with(self, other: Self) -> Self {
        Self { first: self.first.min(other.first), last: self.last.max(other.last), level: self.level.max(other.level) }
    }
}

/// How long the steps of time can be, in ms. Each is a multiple of the one before.
const STEPS: [f64; 9] = [1e3, 5e3, 15e3, 60e3, 300e3, 900e3, 3600e3, 14400e3, 86400e3];
/// If there are more steps than this, they get longer.
const MOST_STEPS: usize = 300;

/// How often each position was busy, step by step.
struct Steps {
    size: usize,
    /// Number of the first one since 1970.
    first: i64,
    list: Vec<Step>,
}

#[derive(Clone)]
struct Step {
    sweeps: u32,
    hits: Vec<u32>,
}

impl Steps {
    fn at(&mut self, t: f64) -> &mut Step {
        let number = |size: usize| (t / STEPS[size]).floor() as i64;
        if self.list.is_empty() {
            self.first = number(self.size);
        }
        while number(self.size) - self.first >= MOST_STEPS as i64 && self.size + 1 < STEPS.len() {
            self.merge();
        }
        let i = (number(self.size) - self.first).max(0) as usize;
        if i >= self.list.len() {
            self.list.resize(i + 1, Step { sweeps: 0, hits: vec![0; BINS] });
        }
        &mut self.list[i]
    }

    fn merge(&mut self) {
        let n = (STEPS[self.size + 1] / STEPS[self.size]) as i64;
        let (first, old) = (self.first.div_euclid(n), std::mem::take(&mut self.list));
        for (i, s) in old.into_iter().enumerate() {
            let to = ((self.first + i as i64).div_euclid(n) - first) as usize;
            match self.list.get_mut(to) {
                Some(into) => {
                    into.sweeps += s.sweeps;
                    into.hits.iter_mut().zip(&s.hits).for_each(|(a, b)| *a += b);
                }
                None => self.list.push(s),
            }
        }
        (self.first, self.size) = (first, self.size + 1);
    }
}

/// A channel, or whatever else has signals: its middle and the width of its signals, both in points, and which positions belong
/// to it.
struct Place {
    at: f64,
    width: f64,
    /// Number of its channel in the raster, from 0 on.
    channel: Option<i64>,
    hits: u32,
    starts: u32,
    seen: Seen,
    bins: Vec<usize>,
}

pub struct Activity {
    pub rules: Rules,
    /// Time of the last line that was looked at.
    fed: f64,
    /// Of those that count: the first, the last, how many, and the time in ms without the breaks.
    first: f64,
    last: f64,
    sweeps: u32,
    watched: f64,
    /// Lines that don't count, because they are of another range.
    others: u32,
    clicks: u32,
    noise: Noise,
    /// In the last sweep, the noise in every piece, and how far a signal had to be above it.
    now: ([f64; PIECES], f64),
    open: Vec<Transmission>,
    log: VecDeque<Transmission>,
    /// How many there were in all.
    count: u32,
    bins: Vec<Bin>,
    steps: Steps,
    /// Points per filter width.
    filter: f64,
}

/// Signals with a flat top, such as those of cell towers and TV stations.
fn wide(levels: &[f64], first: usize, floor: &[f64], least: f64) -> Vec<Hill> {
    let mean = |i: usize| { let r = &levels[i.saturating_sub(SMOOTH)..(i + SMOOTH + 1).min(POINTS)]; r.iter().sum::<f64>() / r.len() as f64 };
    // it ends where it's no longer clear of the noise, also if that's before it has fallen by `GAP`
    let smooth: Vec<f64> = (0..POINTS).map(|i| Some(mean(i)).filter(|m| *m >= floor[i] + least / 2.0).unwrap_or(f64::MIN)).collect();
    hills(&smooth, first, floor, least, GAP, MOST).into_iter().filter(|h| {
        // a row of narrow signals has gaps in it
        let gaps = (h.from..=h.to).filter(|i| levels[*i] < smooth[*i] - GAP / 2.0).count();
        h.to - h.from + 1 >= WIDE && 10 * gaps <= h.to - h.from
    }).collect()
}

impl Activity {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules, fed: 0.0, first: 0.0, last: 0.0, sweeps: 0, watched: 0.0, others: 0, clicks: 0, noise: Noise::default(), now: ([0.0; PIECES], 0.0),
            open: vec![], log: VecDeque::new(), count: 0, bins: vec![Bin::default(); BINS], steps: Steps { size: 0, first: 0, list: vec![] }, filter: 0.0,
        }
    }

    /// Go on with the lines that have come since the last time.
    pub fn follow(&mut self, lines: &mut dyn Lines) -> Res<()> {
        let next = find(lines, self.fed + 0.5)?;
        lines.read(next, &mut |line| {
            self.feed(line);
            true
        })
    }

    fn feed(&mut self, line: &Line) {
        self.fed = line.t;
        let (s, d) = (&line.scale, &line.details);
        let Some(more) = above_dbm(s.unit).filter(|_| (s.start, s.stop) == (self.rules.start, self.rules.stop)) else {
            self.others += 1;
            return;
        };
        let sc = Scale { reference: s.reference - more, unit: "dBm", ..s.clone() };
        let mut levels = sc.levels(&line.counts);
        if d.detector == "normal" {
            levels = highs(&levels);
        }
        self.filter = d.rbw / self.point();
        let first = if s.start < 0.1 * s.stop { clear_from(&sc, &levels, d.rbw) } else { 0 };
        if self.sweeps == 0 {
            (self.first, self.last) = (line.t, line.t);
        } else if line.t - self.last > line.reach() {
            // nobody knows what was in the break
            let open = std::mem::take(&mut self.open);
            open.into_iter().for_each(|e| self.over(e));
        }
        self.watched += (line.t - self.last).min(line.reach());
        self.last = line.t;
        self.sweeps += 1;
        self.steps.at(line.t).sweeps += 1;
        let hits = self.hits(&levels, first);
        self.track(line.t, hits);
    }

    /// The signals in one sweep: the wide ones, and then the others, the strongest first.
    fn hits(&mut self, levels: &[f64], first: usize) -> Vec<Hit> {
        let (noise, tail) = self.noise.next(levels, first);
        let [least, sure] = TAIL.map(|t| self.rules.margin.max(t * tail));
        self.now = (noise, least);
        // halfway between two pieces, it's halfway between their levels
        let floor: Vec<f64> = (0..POINTS).map(|i| {
            let at = ((i as f64 + 0.5) / PIECE as f64 - 0.5).clamp(0.0, (PIECES - 1) as f64);
            let p = (at as usize).min(PIECES - 2);
            noise[p] + (noise[p + 1] - noise[p]) * (at - p as f64)
        }).collect();
        let narrow = !self.rules.bursts && self.filter >= 2.0;
        let wide = wide(levels, first, &floor, least);
        let mut rest = levels.to_vec();
        wide.iter().for_each(|h| rest[h.from.saturating_sub(SMOOTH)..=(h.to + SMOOTH).min(POINTS - 1)].fill(f64::MIN));
        let narrow: Vec<Hill> = hills(&rest, first, &floor, least, 5.0, MOST).into_iter().filter(|h| {
            let click = narrow && h.from == h.to;
            self.clicks += u32::from(click);
            !click
        }).collect();
        let hit = |h: &Hill, at: f64, sure: bool| Hit { at, width: (h.to - h.from + 1) as f64, level: levels[h.top], sure };
        let narrow = narrow.iter().map(|h| hit(h, middle_at(levels, h.top, MIDDLE).clamp(h.from as f64, h.to as f64), levels[h.top] >= floor[h.top] + sure));
        wide.iter().map(|h| hit(h, (h.from + h.to) as f64 / 2.0, true)).chain(narrow).collect()
    }

    /// Whether a signal, told by its position and level, can be a part of a stronger one that's there in the same sweep, or in
    /// the one before or after. A chirp runs through its channel again and again, and the sweep can meet it twice: once more
    /// after it has jumped to the other end. It can also begin or end when the sweep is so far away that only the flank of the
    /// filter shows it. Wherever in its channel the chirp was, the flank isn't above the line that this takes.
    fn is_part(&self, (at, level): (f64, f64), of: &Transmission) -> bool {
        let away = ((at - of.at).abs() - self.rules.width / self.point()) / self.filter;
        self.chirps() && level <= of.level + 3.0 - 9.0 * (away - 0.65).max(0.0)
    }

    /// Whether signals can be like those of LoRa: as short as a sweep, and somewhere else in a narrow channel every time.
    fn chirps(&self) -> bool {
        self.rules.bursts && self.rules.width / self.point() < WIDE as f64
    }

    /// Which hits belong to a transmission that's already there, which begin a new one, and which ones are over.
    fn track(&mut self, t: f64, hits: Vec<Hit>) {
        self.open.iter_mut().for_each(|e| e.missed += 1);
        // a signal can be anywhere in its channel from one sweep to the next, but one that fills it can't
        let (near, channel, filter) = (self.near(), self.rules.width / self.point(), self.filter);
        for h in hits {
            let gap = |e: &Transmission| (e.at - h.at).abs();
            let fills = |width: f64| 0.5 * (width - 2.0 * filter).max(0.0);
            let reach = |e: &Transmission| near.max(channel - fills(e.width) - fills(h.width)).max(0.5 * (e.width + h.width));
            let part = self.open.iter().any(|e| e.missed <= 1 && self.is_part((h.at, h.level), e));
            let mine = self.open.iter_mut().filter(|e| gap(e) <= reach(e)).min_by(|a, b| gap(a).total_cmp(&gap(b)));
            match mine {
                Some(e) if e.missed == 0 => {} // two parts of the same signal
                Some(e) => {
                    let before = (!e.counted).then(|| e.clone());
                    let n = f64::from(e.sweeps);
                    (e.at, e.width) = ((e.at * n + h.at) / (n + 1.0), (e.width * n + h.width) / (n + 1.0));
                    (e.level, e.last, e.sweeps, e.missed, e.counted) = (e.level.max(h.level), t, e.sweeps + 1, 0, true);
                    let at = e.at;
                    if let Some(b) = before {
                        self.begins(&b);
                    }
                    self.is_there(t, at, h.width, h.level);
                }
                None if part => {}
                None => self.open.push(Transmission { at: h.at, width: h.width, level: h.level, first: t, last: t, sweeps: 1, missed: 0, sure: h.sure, counted: false }),
            }
        }
        // what's new counts at once, but a chirp has to wait for the next sweep: it can be the beginning of what's there then
        for i in 0..self.open.len() {
            let e = &self.open[i];
            let waits = self.chirps() && e.missed == 0;
            if e.sure && !e.counted && !waits && !self.open.iter().any(|o| o.missed == 0 && self.is_part((e.at, e.level), o)) {
                let e = e.clone();
                self.open[i].counted = true;
                self.begins(&e);
            }
        }
        let (over, open) = std::mem::take(&mut self.open).into_iter().partition(|e| if e.counted { e.missed >= MISSED.0 && t - e.last >= MISSED.1 } else { e.missed > 0 });
        self.open = open;
        Vec::into_iter(over).for_each(|e| self.over(e));
    }

    fn begins(&mut self, e: &Transmission) {
        self.count += 1;
        self.bins[bin(e.at)].starts += 1;
        self.is_there(e.first, e.at, e.width, e.level);
    }

    fn is_there(&mut self, t: f64, at: f64, width: f64, level: f64) {
        let b = &mut self.bins[bin(at)];
        b.hits += 1;
        b.width += width;
        let now = Seen { first: t, last: t, level };
        b.seen = Some(b.seen.map_or(now, |s| s.with(now)));
        self.steps.at(t).hits[bin(at)] += 1;
    }

    fn over(&mut self, e: Transmission) {
        if !e.counted {
            return;
        }
        if self.log.len() == LOG {
            self.log.pop_front();
        }
        self.log.push_back(e);
    }

    /// Hz from point to point.
    fn point(&self) -> f64 {
        (self.rules.stop - self.rules.start) / (POINTS - 1) as f64
    }

    /// Signals that are closer than this, in points, can't be told apart.
    fn near(&self) -> f64 {
        self.filter.max(2.5)
    }

    fn hz(&self, at: f64) -> f64 {
        (self.rules.start + at * self.point()).round()
    }

    /// Where there were signals. First the busiest place, with everything that's near enough to belong to it, then the
    /// busiest one of the rest, and so on.
    fn places(&self) -> Vec<Place> {
        let mut left: Vec<u32> = self.bins.iter().map(|b| b.hits).collect();
        let wide = self.rules.width / self.point();
        let reach = 2.0 * self.near().max((0.6 * wide).min(0.5 * wide + 1.0));
        let around = |at: f64, reach: f64| (at - reach).ceil().max(0.0) as usize..((at + reach).floor() as usize + 1).min(BINS);
        // the channels of the raster: their numbers and their bins
        let raster = self.rules.raster.filter(|r| r.1 > self.point());
        let step = 2.0 * raster.map_or(0.0, |r| r.1) / self.point();
        let raster: Vec<(i64, f64)> = raster.map_or(vec![], |(base, step)| {
            let number = |hz: f64| ((hz - base) / step).ceil() as i64;
            (number(self.rules.start)..number(self.rules.stop)).map(|n| (n, 2.0 * (base + n as f64 * step - self.rules.start) / self.point())).collect()
        });
        // through the filter, a signal looks wider than its channel
        let widest = 0.75 * step + 2.0 * self.filter;
        let mut out: Vec<Place> = vec![];
        while out.len() < MOST {
            let mut before = 0; // what the bins up to here have
            let sums: Vec<u32> = std::iter::once(0).chain(left.iter().map(|n| { before += n; before })).collect();
            let all = |r: Range<usize>| sums[r.end] - sums[r.start];
            let most = (0..BINS).map(|i| all(around(i as f64, reach))).max().unwrap_or(0);
            let Some(from) = (0..BINS).find(|i| most > 0 && all(around(*i as f64, reach)) == most) else { break };
            // The same signals are around some of the next positions too. From the middle of them, go to the middle of the signals
            let end = around(from as f64, reach).end;
            let to = (from..BINS).take_while(|i| { let start = around(*i as f64, reach).start; start < end && all(start..end) == most }).last().unwrap_or(from);
            let Some(mut place) = Place::of(self, &left, around((from + to) as f64 / 2.0, reach)) else { break };
            for _ in 0..3 {
                // of a wide channel, mostly only parts are seen, and there can be others right next to it. They shouldn't pull it away
                let center = if wide > WIDE as f64 { place.middle(&left) } else { place.at };
                // all that's in a wide signal belongs to it
                let Some(better) = Place::of(self, &left, around(2.0 * center, reach.max(place.width))) else { break };
                place = better;
            }
            // The busiest channel, if the signals are around its middle, and not somewhere between two of them. Frequencies are off by
            // half a point or so, and of only a few signals, all can be on the same side of the middle
            let from_middle = |c: &(i64, f64)| (2.0 * place.at - c.1).abs();
            let best = raster.iter().filter(|_| place.width <= widest)
                .max_by(|a, b| all(around(a.1, reach)).cmp(&all(around(b.1, reach))).then(from_middle(b).total_cmp(&from_middle(a))))
                .filter(|c| 2 * all(around(c.1, reach)) >= most);
            if let Some((n, at)) = best {
                if let Some(one) = Place::of(self, &left, around(*at, reach)) {
                    if (2.0 * one.at - at).abs() <= (0.15 * step).max(1.5) + 0.6 * step / f64::from(one.hits).sqrt() {
                        place = Place { channel: Some(*n), ..one };
                    }
                }
            }
            place.bins.iter().for_each(|b| left[*b] = 0);
            // A few that were a bit off belong to a busy one too. Channels are further apart than that, so there it can be some more.
            // Next to a wide channel, it's something else
            let few = if raster.is_empty() { 10 } else { 5 };
            let near = |p: &Place| if wide > WIDE as f64 { reach.max(p.width) + 2.0 * self.near() } else { 1.4 * reach.max(p.width) };
            let main = out.iter_mut().find(|p| 2.0 * (p.at - place.at).abs() <= near(p) && place.hits <= (p.hits / few).max(1));
            match main {
                Some(p) => p.take(place),
                None => out.push(place),
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        out
    }

    /// All of it for the page. `log`: how many of the last transmissions. `only`: just those of the place that's at this frequency.
    pub fn json(&self, log: usize, only: Option<f64>) -> Value {
        let places = self.places();
        let mut owner = vec![None; BINS];
        for (i, p) in places.iter().enumerate() {
            p.bins.iter().for_each(|b| owner[*b] = Some(i));
        }
        let only = only.map(|hz| (0..places.len()).min_by(|a, b| (self.hz(places[*a].at) - hz).abs().total_cmp(&(self.hz(places[*b].at) - hz).abs())));
        let share = |n: u32, of: u32| (f64::from(n) / f64::from(of.max(1)) * 1e5).round() / 1e5;
        let tenth = |x: f64| (x * 10.0).round() / 10.0;
        let wide = |points: f64| (points * self.point()).round();
        // what's there now, and then the others, each with the newest first. They were kept in the order in which they ended
        let now = self.open.iter().filter(|e| e.counted).map(|e| (e, true));
        let mut log: Vec<_> = now.chain(self.log.iter().rev().map(|e| (e, false))).filter(|(e, _)| only.is_none_or(|o| o == owner[bin(e.at)])).take(log).collect();
        log.sort_by(|(a, on_a), (b, on_b)| on_b.cmp(on_a).then(b.first.total_cmp(&a.first)));
        let log: Vec<Value> = log.into_iter().map(|(e, on)| {
            json!({"f": self.hz(e.at), "place": owner[bin(e.at)], "from": e.first, "to": e.last, "sweeps": e.sweeps, "level": tenth(e.level), "width": wide(e.width), "on": on})
        }).collect();
        let places: Vec<Value> = places.iter().map(|p| {
            // null where there was no sweep
            let steps: Vec<Option<f64>> = self.steps.list.iter().map(|s| (s.sweeps > 0).then(|| share(p.bins.iter().map(|b| s.hits[*b]).sum(), s.sweeps))).collect();
            let on = self.open.iter().any(|e| e.counted && p.bins.contains(&bin(e.at)));
            // All of what its signals cover, but without one in twenty on each side. A short one of a wide channel shows only the
            // part of the channel that the sweep got to in that time
            let mut bins = p.bins.clone();
            bins.sort_unstable();
            let part = |share: f64| {
                let mut left = share * f64::from(p.hits);
                bins.iter().find(|b| { left -= f64::from(self.bins[**b].hits); left <= 0.0 }).map_or(0.0, |b| *b as f64 / 2.0)
            };
            let width = p.width + part(0.95) - part(0.05);
            json!({"f": self.hz(p.at), "channel": p.channel, "width": wide(width), "busy": share(p.hits, self.sweeps), "times": p.starts, "level": tenth(p.seen.level),
                   "first": p.seen.first, "last": p.seen.last, "on": on, "steps": steps})
        }).collect();
        // where signals begin to count
        let line: Vec<(f64, f64)> = self.now.0.iter().enumerate().map(|(p, n)| (self.hz((p as f64 + 0.5) * PIECE as f64), tenth(n + self.now.1))).collect();
        let step = STEPS[self.steps.size];
        json!({"start": self.rules.start, "stop": self.rules.stop, "margin": self.rules.margin, "from": self.first, "to": self.last, "sweeps": self.sweeps,
               "watched": self.watched.round(), "others": self.others, "clicks": self.clicks, "noise": tenth(middle(self.now.0.to_vec())), "least": tenth(self.now.1), "line": line,
               "step": step, "step0": self.steps.first as f64 * step, "places": places, "count": self.count, "log": log})
    }
}

impl Place {
    /// What there still is in a range, if anything.
    fn of(a: &Activity, left: &[u32], range: Range<usize>) -> Option<Self> {
        let bins: Vec<usize> = range.filter(|b| left[*b] > 0).collect();
        let hits = bins.iter().map(|b| left[*b]).sum();
        let mean = |f: &dyn Fn(usize) -> f64| bins.iter().map(|b| f(*b)).sum::<f64>() / f64::from(hits);
        // Of a wide channel, there's often only a part to be seen. The signals that just fill it tell best where it is
        let channel = a.rules.width / a.point();
        let fills = |b: usize| a.bins[b].width / f64::from(a.bins[b].hits.max(1)) / channel;
        let tells = |b: usize| f64::from(left[b]) * if channel > WIDE as f64 { fills(b).min(1.0 / fills(b)).max(0.5).powi(8) } else { 1.0 };
        Some(Self {
            at: bins.iter().map(|b| *b as f64 * tells(*b)).sum::<f64>() / bins.iter().map(|b| tells(*b)).sum::<f64>() / 2.0,
            width: mean(&|b| a.bins[b].width),
            channel: None,
            hits,
            starts: bins.iter().map(|b| a.bins[*b].starts).sum(),
            seen: bins.iter().filter_map(|b| a.bins[*b].seen).reduce(Seen::with)?,
            bins,
        })
    }

    /// Where as many of the signals are to the left as to the right.
    fn middle(&self, left: &[u32]) -> f64 {
        let nth = |n: u32| {
            let mut before = 0;
            self.bins.iter().find(|b| { before += left[**b]; before > n }).copied().unwrap_or(0) as f64 / 2.0
        };
        (nth((self.hits - 1) / 2) + nth(self.hits / 2)) / 2.0
    }

    fn take(&mut self, other: Self) {
        self.hits += other.hits;
        self.starts += other.starts;
        self.seen = self.seen.with(other.seen);
        self.bins.extend(other.bins);
    }
}

fn bin(at: f64) -> usize {
    ((2.0 * at).round() as usize).min(BINS - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r3361::Details;

    /// Noise that's the same in every run, with `samples` looks at it for every point: the fewer, the higher its peaks.
    struct Sky {
        seed: u64,
        samples: usize,
    }

    impl Sky {
        fn chance(&mut self) -> f64 {
            self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.seed >> 11) as f64 / (1u64 << 53) as f64
        }

        /// The middle of the noise is at about -90 dBm.
        fn noise(&mut self) -> Vec<f64> {
            (0..POINTS).map(|_| {
                let power = (0..self.samples).map(|_| -(1.0 - self.chance()).ln()).sum::<f64>() / self.samples as f64;
                -90.0 + 10.0 * power.max(1e-3).log10()
            }).collect()
        }

        /// A sweep from 902 to 928 MHz with signals: their middle in points, their level, and their width.
        fn line(&mut self, t: f64, signals: &[(f64, f64, f64)]) -> Line {
            let mut l = self.noise();
            for (at, level, width) in signals {
                l.iter_mut().enumerate().for_each(|(i, l)| *l = l.max(level - 6.0 * ((i as f64 - at).abs() - width / 2.0).max(0.0)));
            }
            line(t, &l)
        }
    }

    const EVERY: f64 = 250.0;
    const T0: f64 = 1_700_000_000_000.0;
    const RULES: Rules = Rules { start: 902e6, stop: 928e6, margin: 10.0, width: 0.0, raster: None, bursts: false };
    const MHZ: f64 = 700.0 / 26.0; // points

    fn line(t: f64, levels: &[f64]) -> Line {
        Line {
            t,
            scale: Scale { start: 902e6, stop: 928e6, reference: -20.0, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" },
            details: Details { rbw: 100e3, vbw: 100e3, sweep: 0.05, att: 10.0, detector: "posi" },
            counts: levels.iter().map(|l| (400.0 + (l + 20.0) * 5.0).round().max(0.0) as u16).collect(),
        }
    }

    fn sky() -> Sky {
        Sky { seed: 1, samples: 8 }
    }

    fn run(rules: Rules, sweeps: usize, mut f: impl FnMut(usize) -> Line) -> (Activity, Value) {
        let mut a = Activity::new(rules);
        (0..sweeps).for_each(|i| a.feed(&f(i)));
        let j = a.json(100, None);
        (a, j)
    }

    fn list<'a>(j: &'a Value, what: &str) -> &'a Vec<Value> {
        j[what].as_array().unwrap()
    }

    /// Frequency in MHz and share of the time of every place.
    fn places(j: &Value) -> Vec<(f64, f64)> {
        list(j, "places").iter().map(|p| (p["f"].as_f64().unwrap() / 1e6, p["busy"].as_f64().unwrap())).collect()
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() <= by
    }

    #[test]
    fn a_transmission_from_its_start_to_its_end() {
        let mut sky = sky();
        // it's missing in one sweep. After two, it's another one
        let on = |i: usize| (20..30).contains(&i) && i != 25 || (35..38).contains(&i);
        let (_, j) = run(RULES, 100, |i| {
            let signal = [(300.0, -40.0 - i as f64 / 10.0, 2.0)];
            sky.line(T0 + EVERY * i as f64, if on(i) { &signal } else { &[] })
        });
        let f = 902.0 + 300.0 / MHZ;
        assert!(list(&j, "places").len() == 1 && near(places(&j)[0].0, f, 0.02) && places(&j)[0].1 == 0.12, "{j}");
        assert_eq!((&j["places"][0]["times"], &j["count"], &j["sweeps"], &j["watched"]), (&json!(2), &json!(2), &json!(100), &json!(99.0 * EVERY)));
        let log = list(&j, "log");
        assert_eq!((&log[1]["from"], &log[1]["to"], &log[1]["sweeps"], &log[1]["level"]), (&json!(T0 + 20.0 * EVERY), &json!(T0 + 29.0 * EVERY), &json!(9), &json!(-42.0)));
        assert_eq!((&log[0]["from"], &log[0]["place"], &log[0]["on"]), (&json!(T0 + 35.0 * EVERY), &json!(0), &json!(false)), "the last one comes first");
        // while it's there
        let (_, j) = run(RULES, 30, |i| sky.line(T0 + EVERY * i as f64, if i >= 20 { &[(300.0, -40.0, 2.0)] } else { &[] }));
        assert_eq!((&j["log"][0]["on"], &j["places"][0]["on"], &j["places"][0]["times"], &j["places"][0]["busy"]), (&json!(true), &json!(true), &json!(1), &json!(0.33333)));
    }

    const MESH: Rules = Rules { width: 250e3, raster: Some((902.125e6, 250e3)), bursts: true, ..RULES };

    /// Somewhere in the slot with this number, counted from 0, and `off` points from there.
    fn chirp(sky: &mut Sky, slot: f64, off: f64, level: f64) -> (f64, f64, f64) {
        ((0.125 + 0.25 * (slot + sky.chance() - 0.5)) * MHZ + off, level, 1.5)
    }

    #[test]
    fn chirps_belong_to_their_channel() {
        // the analyzer's frequencies can be off by half a point
        for off in [-0.5, 0.0, 0.5] {
            let mut sky = sky();
            // the next channel is as busy, and there's something between two others
            let (a, j) = run(MESH, 4000, |i| {
                let s = match i % 40 { 0..4 => Some((19.0, -35.0)), 20..24 => Some((20.0, -60.0)), 30 => Some((60.5, -60.0)), 35 if i % 200 == 35 => Some((90.0, -60.0)), _ => None };
                let s: Vec<_> = s.map(|(slot, level)| chirp(&mut sky, slot, off, level)).into_iter().collect();
                sky.line(T0 + EVERY * i as f64, &s)
            });
            let p = places(&j);
            assert!(p.len() == 4 && [906.875, 907.125, 917.25, 924.625].iter().zip(&p).all(|(f, p)| near(*f, p.0, 0.06)), "{off}: {p:?}");
            assert!([0.1, 0.1, 0.025, 0.005].iter().zip(&p).all(|(share, p)| near(*share, p.1, 0.016)), "{off}: {p:?}");
            let width = j["places"][0]["width"].as_f64().unwrap();
            assert!((200e3..500e3).contains(&width), "{off}: {width}");
            assert_eq!(list(&j, "places").iter().map(|p| p["channel"].as_i64()).collect::<Vec<_>>(), [Some(19), Some(20), None, Some(90)], "{off}: {p:?}");
            // only what was on one channel
            let one = a.json(1000, Some(924.6e6));
            assert!(list(&one, "log").len() == 20 && list(&one, "log").iter().all(|e| e["place"] == 3), "{one}");
            assert_eq!(list(&j, "log").len(), 100);
        }
    }

    #[test]
    fn a_few_chirps_are_enough() {
        // two to six times, and mostly on one side of the middle
        for n in 2..7 {
            let (mut sky, mut wrong) = (sky(), 0);
            for _ in 0..40 {
                let (_, j) = run(MESH, 40, |i| {
                    let s: Vec<_> = (i % 5 == 4 && i / 5 < n).then(|| chirp(&mut sky, 30.0, 0.5, -50.0)).into_iter().collect();
                    sky.line(T0 + EVERY * i as f64, &s)
                });
                wrong += usize::from(list(&j, "places").len() != 1 || j["places"][0]["channel"] != 30);
            }
            assert!(wrong <= 1, "{n} chirps: {wrong} of 40 are wrong");
        }
    }

    #[test]
    fn a_chirp_that_jumps_is_one_signal() {
        // from one end of slot 20 to the other, just when the sweep gets there
        let mut sky = sky();
        let (_, j) = run(MESH, 4000, |i| {
            let t = T0 + EVERY * i as f64;
            if i % 20 > 0 {
                return sky.line(t, &[]);
            }
            let ends = [19.0, 20.0].map(|slot| 0.25 * slot * MHZ);
            let (from, to) = if sky.chance() < 0.5 { (0, 1) } else { (1, 0) };
            let jump = (ends[0] - 12.0 + sky.chance() * (ends[1] - ends[0] + 24.0)) as usize;
            let [before, after] = [from, to].map(|e| sky.line(t, &[(ends[e], -31.0, 1.5)]));
            let counts = [&before.counts[..jump], &after.counts[jump..]].concat();
            Line { counts, ..before }
        });
        let p = places(&j);
        assert!(p.len() == 1 && near(p[0].0, 906.875, 0.03) && p[0].1 == 0.05 && j["count"] == 200, "{p:?}, {}", j["count"]);
    }

    #[test]
    fn the_flank_of_a_chirp_is_no_signal() {
        // for three sweeps, but in the first one it begins when the sweep is somewhere near, and in the last one it ends there
        let mut sky = sky();
        let (_, j) = run(MESH, 4000, |i| {
            let (at, border) = ((0.125 + 0.25 * (19.0 + sky.chance() - 0.5)) * MHZ, (0.125 + 0.25 * 19.0) * MHZ + 60.0 * (sky.chance() - 0.5));
            let there = |p: usize| match i % 20 { 0 => p as f64 >= border, 1 => true, 2 => (p as f64) < border, _ => false };
            let mut l = sky.noise();
            l.iter_mut().enumerate().filter(|(p, _)| there(*p)).for_each(|(p, l)| *l = l.max(-31.0 - 3.6 * ((p as f64 - at).abs() - 1.0).max(0.0)));
            line(T0 + EVERY * i as f64, &l)
        });
        let p = places(&j);
        assert!(p.len() == 1 && near(p[0].0, 906.875, 0.03) && near(p[0].1, 0.1, 0.01) && j["count"] == 200, "{p:?}, {}", j["count"]);
    }

    #[test]
    fn noise_is_no_signal() {
        for samples in [1, 3, 8] {
            let mut sky = Sky { seed: 7, samples };
            // it's higher in a part of the range, and after a while it's 10 dB higher everywhere
            let (_, j) = run(RULES, 1500, |i| {
                let mut l = sky.noise();
                l.iter_mut().enumerate().for_each(|(p, l)| *l += if i > 900 { 10.0 } else { 0.0 } + (((p as f64 - 300.0) / 100.0).min((600.0 - p as f64) / 100.0).clamp(0.0, 1.0) * 6.0));
                line(T0 + EVERY * i as f64, &l)
            });
            assert_eq!((&j["count"], list(&j, "places").len()), (&json!(0), 0), "{samples}: {j}");
            assert!(near(j["noise"].as_f64().unwrap(), -79.0, 3.0));
        }
    }

    #[test]
    fn weak_signals_have_to_be_there_twice() {
        // the noise has high peaks, so it takes 20 dB
        let mut sky = Sky { seed: 3, samples: 1 };
        let (a, j) = run(RULES, 400, |i| sky.line(T0 + EVERY * i as f64, &match i { 100 | 200 | 201 => vec![(300.0, -67.0, 2.0)], 300 => vec![(500.0, -50.0, 2.0)], _ => vec![] }));
        assert!((17.0..23.0).contains(&a.now.1), "{}", a.now.1);
        assert_eq!(list(&j, "log").iter().map(|e| e["sweeps"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2], "{j}");
        assert_eq!((&j["log"][1]["from"], &j["places"][0]["busy"]), (&json!(T0 + 200.0 * EVERY), &json!(0.005)), "the first of the two counts as well");
    }

    #[test]
    fn two_places_side_by_side() {
        // equally busy, and close together, down to where they can't be told apart
        for gap in 4..40 {
            let mut sky = sky();
            let at = [300.0, 300.0 + f64::from(gap) / 2.0];
            let (_, j) = run(RULES, 80, |i| sky.line(T0 + EVERY * i as f64, &match i { 10 | 11 => vec![(at[0], -50.0, 2.0)], 50 | 51 => vec![(at[1], -50.0, 2.0)], _ => vec![] }));
            let p = places(&j);
            assert!(p.len() == if gap > 10 { 2 } else { 1 } && near(p.iter().map(|p| p.1).sum(), 0.05, 1e-9), "{gap}: {p:?}");
        }
    }

    #[test]
    fn nothing_gets_lost() {
        let mut sky = sky();
        for i in 0..600 {
            let mut a = Activity::new(if i % 2 == 0 { RULES } else { MESH });
            a.filter = [0.1, 2.7, 7.6, 30.0][i % 4];
            // from a few signals to many, spread out or all in one corner, of any width
            let (n, part) = ([1, 2, 3, 10, 40, 200][i % 6], [1.0, 0.1, 0.02][i % 3]);
            for _ in 0..n {
                let b = &mut a.bins[(sky.chance() * part * BINS as f64) as usize];
                let hits = 1 + (sky.chance() * 4.0) as u32;
                (b.hits, b.starts) = (b.hits + hits, b.starts + 1);
                b.width += f64::from(hits) * if sky.chance() < 0.1 { 200.0 } else { 3.0 };
                b.seen = Some(Seen { first: 0.0, last: 1.0, level: -50.0 });
            }
            let all: u32 = a.bins.iter().map(|b| b.hits).sum();
            let p = a.places();
            assert_eq!(p.iter().map(|p| p.hits).sum::<u32>(), all, "{i}");
            let mut bins: Vec<_> = p.iter().flat_map(|p| p.bins.clone()).collect();
            bins.sort_unstable();
            bins.dedup();
            assert_eq!(bins.len(), a.bins.iter().filter(|b| b.hits > 0).count(), "{i}");
        }
    }

    #[test]
    fn a_weak_signal_is_not_wide() {
        // the average around it is about 10 dB above the noise
        for (margin, level) in [(8.0, -72.0), (8.0, -70.0), (10.0, -70.5), (10.0, -69.5)] {
            let (mut sky, signal) = (sky(), [(300.0, level, 1.5)]);
            let (_, j) = run(Rules { margin, ..RULES }, 300, |i| sky.line(T0 + EVERY * i as f64, if i % 3 == 0 { &signal } else { &[] }));
            let p = list(&j, "places");
            assert!(p.len() == 1 && p[0]["busy"] == 0.33333 && p[0]["width"].as_f64().unwrap() < 3e5, "{margin} {level}: {j}");
        }
    }

    #[test]
    fn a_wide_signal_is_one() {
        let mut sky = sky();
        // 10 MHz wide and as uneven as noise, with a narrow one next to it
        let (_, j) = run(RULES, 200, |i| {
            let (mut l, wide) = (sky.noise(), sky.noise());
            (300..570).for_each(|p| l[p] = wide[p] + 25.0);
            (99..102).for_each(|p| l[p] = -50.0);
            line(T0 + EVERY * i as f64, &l)
        });
        let p = places(&j);
        assert!(p.len() == 2 && p.iter().all(|p| p.1 == 1.0) && near(p[1].0, 902.0 + 434.5 / MHZ, 0.1), "{p:?}");
        assert!(near(j["places"][1]["width"].as_f64().unwrap(), 10e6, 3e5), "{j}");
        assert!(near(j["noise"].as_f64().unwrap(), -90.0, 1.0));
    }

    #[test]
    fn a_wide_channel_in_pieces() {
        // like Wi-Fi: only a part of it each time, wherever the sweep was at that moment. Bluetooth is close to it, often or not
        for every in [20, 80] {
            let mut sky = sky();
            let (_, j) = run(Rules { width: 121.0 / MHZ * 1e6, bursts: true, ..RULES }, 2000, |i| {
                let s = match i % 20 { 0..5 => Some((240.0 + 100.0 * sky.chance(), -45.0, 10.0)), 10 if i % every == 10 => Some((223.0, -50.0, 1.5)), 15 if i % every == 15 => Some((384.0, -50.0, 1.5)), _ => None };
                sky.line(T0 + EVERY * i as f64, &s.into_iter().collect::<Vec<_>>())
            });
            let (p, share) = (places(&j), 1.0 / every as f64);
            assert!(p.len() == 3 && [(223.0, share), (290.0, 0.25), (384.0, share)].iter().zip(&p).all(|(a, b)| near(902.0 + a.0 / MHZ, b.0, 0.15) && near(a.1, b.1, 0.01)), "{every}: {p:?}");
        }
    }

    #[test]
    fn the_whole_of_a_channel_tells_where_it_is() {
        // mostly, only its left part is there
        let mut sky = sky();
        let (_, j) = run(Rules { width: 121.0 / MHZ * 1e6, bursts: true, ..RULES }, 400, |i| {
            let s = match i % 20 { 0..3 => Some((290.0, -45.0, 110.0)), 8..14 => Some((255.0, -45.0, 40.0)), _ => None };
            sky.line(T0 + EVERY * i as f64, &s.into_iter().collect::<Vec<_>>())
        });
        let p = places(&j);
        assert!(p.len() == 1 && near(902.0 + 290.0 / MHZ, p[0].0, 0.05) && near(p[0].1, 0.45, 0.005), "{p:?}");
    }

    #[test]
    fn next_to_a_wide_signal() {
        // one that fills its channel, and right after it a narrow one that's too far away to be in the same channel
        let mut sky = sky();
        let (_, j) = run(Rules { width: 121.0 / MHZ * 1e6, bursts: true, ..RULES }, 400, |i| {
            let s = match i % 20 { 0..5 => Some((290.0, -45.0, 110.0)), 5 | 6 => Some((384.0, -50.0, 1.5)), _ => None };
            sky.line(T0 + EVERY * i as f64, &s.into_iter().collect::<Vec<_>>())
        });
        let p = places(&j);
        assert!(p.len() == 2 && [(290.0, 0.25), (384.0, 0.1)].iter().zip(&p).all(|(a, b)| near(902.0 + a.0 / MHZ, b.0, 0.05) && near(a.1, b.1, 0.005)) && j["count"] == 40, "{p:?}");
    }

    #[test]
    fn a_band_full_of_stations() {
        // one every MHz that takes up half of it. They are always there, and each one is as strong as it always is, more or less
        let mut sky = sky();
        let (_, j) = run(RULES, 200, |i| {
            let s: Vec<_> = (1..26).map(|n| (f64::from(n) * MHZ, -45.0 - f64::from(n * 7 % 25) + 2.0 * sky.chance(), 11.0)).collect();
            sky.line(T0 + EVERY * i as f64, &s)
        });
        let p = places(&j);
        assert!(p.len() == 25 && p.iter().all(|p| p.1 > 0.9), "{p:?}");
    }

    #[test]
    fn clicks_count_only_where_signals_are_that_short() {
        for (bursts, places, clicks) in [(false, 0, 10), (true, 10, 0)] {
            let mut sky = sky();
            let (_, j) = run(Rules { bursts, ..RULES }, 400, |i| {
                let mut l = sky.noise();
                if i % 40 == 5 { l[60 + i] = -50.0; }
                line(T0 + EVERY * i as f64, &l)
            });
            assert_eq!((list(&j, "places").len(), &j["clicks"]), (places, &json!(clicks)));
        }
    }

    #[test]
    fn other_ranges_and_breaks() {
        let mut sky = sky();
        let mut lines: VecDeque<Line> = (0..100).map(|i| {
            let mut l = sky.line(T0 + EVERY * i as f64 + if i >= 60 { 5000.0 } else { 0.0 }, &[(300.0, -40.0, 2.0)]);
            if (20..30).contains(&i) { l.scale.start = 900e6; }
            if i >= 90 { l.scale.unit = "V"; }
            l
        }).collect();
        let mut all = Activity::new(RULES);
        all.follow(&mut lines).unwrap();
        let j = all.json(10, None);
        assert_eq!((&j["sweeps"], &j["others"], &j["count"]), (&json!(80), &json!(20), &json!(3)), "both are a break");
        // each break stands for as long as a line does at most
        assert_eq!(j["watched"], 77.0 * EVERY + 2.0 * 800.0);
        // piece by piece, it's the same
        let mut parts = Activity::new(RULES);
        for n in [17, 45, 46, 100] {
            parts.follow(&mut lines.iter().take(n).cloned().collect::<VecDeque<_>>()).unwrap();
        }
        assert_eq!(parts.json(10, None), j);
    }

    #[test]
    fn steps_of_time_get_longer() {
        let mut sky = sky();
        // 3 hours with a line every 10 s, and in the second hour there's a signal
        let (_, j) = run(RULES, 1080, |i| sky.line(T0 + 10_000.0 * i as f64, if (360..720).contains(&i) { &[(300.0, -40.0, 2.0)] } else { &[] }));
        assert_eq!((j["step"].as_f64(), j["step0"].as_f64().unwrap() % 60e3), (Some(60e3), 0.0));
        let steps: Vec<f64> = list(&j["places"][0], "steps").iter().map(|s| s.as_f64().unwrap()).collect();
        let start = ((T0 - j["step0"].as_f64().unwrap()) / 60e3) as usize;
        assert!((180..=181).contains(&steps.len()) && start == 0);
        assert!(steps[..60].iter().all(|s| *s == 0.0) && steps[61..120].iter().all(|s| *s == 1.0) && steps[121..].iter().all(|s| *s == 0.0), "{steps:?}");
        assert_eq!(j["places"][0]["busy"], 0.33333);
        // where nobody watched, nothing is known
        let (_, j) = run(RULES, 20, |i| sky.line(T0 + EVERY * i as f64 + if i > 9 { 20_000.0 } else { 0.0 }, &[(300.0, -40.0, 2.0)]));
        let steps = list(&j["places"][0], "steps");
        assert!(steps[0] == 1.0 && steps[10].is_null() && steps.last().unwrap() == 1.0);
    }
}
