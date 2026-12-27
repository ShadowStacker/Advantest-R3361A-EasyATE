//! The transmitter check: how strong is a radio's signal, where is it, how wide is it, and what else does the radio send? Its
//! output goes through an attenuator into INPUT, and someone holds its key for about 20 seconds. Or it sends packets by itself.
//!
//! First it finds the signal and zooms in. Then it looks at multiples of the frequency from close up, and at everything else
//! with a narrower filter. Meanwhile the signal itself isn't on the screen, so it looks again and again whether it's still there.
//! Nobody knows when the next packet comes. So for these, the signal has to be on the screen all the time.
//!
//! All levels are as they arrive at INPUT. The page knows what's in between, and what's allowed.
use crate::guard::{limit_dbm, strongest, Seen, MARGIN_DB, MAX_ATT, TX_FLOOR};
use crate::measure::{clear_from, go_near, hills, middle_at, part_of, screen, settle, Hill, Limits, Stop, Task, ATT};
use crate::node::Node;
use crate::prologix::Res;
use crate::r3361::{freq_code, max_hz, plain, Scale, Settings, Val, POINTS, R3361};
use crate::ruler::{TEST_DBM, TEST_HZ};
use crate::saved::Setup;
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod series;
pub use series::{series, Known, Part, CHECK};

/// The mixer gets no more than this, in dBm. Then the multiples that the analyzer makes itself are 67 dB or more below the signal.
const MIXER: f64 = -27.0;
/// So many multiples of the frequency are worth a look from close up.
const MULTIPLES: usize = 5;
/// How far off a signal can be, as a share of the span: in the quickest sweeps, in others, and in the middle of these.
const EDGE: f64 = 0.017;
const SLOW: f64 = 0.01;
const MIDDLE: f64 = 0.006;
/// Shortwave radios get a picture of their own. In a wider one, their multiples would all be in the same place.
const LOW: View = View { center: 31e6, span: 62e6, rbw: 30e3, vbw: 30e3, sweep: Some(0.5) };
const SHORTWAVE: f64 = 45e6;
/// How far the analyzer's old crystal can be off.
const CRYSTAL: f64 = 2e-6;
/// Signals have to be this far above the noise.
const CLEAR: f64 = 8.0;
/// A packet can be shorter than the time that a sweep takes from one edge of the signal to the other. Then every sweep shows only a part
/// of it. So that many of them have to agree about where the edges are.
const AGREE: usize = 4;
/// Through the air, a radio that's nearby is at least this strong, in dBm.
const NEARBY: f64 = -45.0;
/// More of them are of no use in a list.
const MOST: usize = 6;
const FORMAT: &str = "easyate transmitter 1";

/// What's known about the radio: how it sends, and how it's connected.
#[derive(Clone, Debug)]
pub struct Radio {
    /// It sends short packets. Others send for as long as someone holds the key.
    pub packets: bool,
    /// The most that can arrive at INPUT, in dBm.
    pub most: f64,
    /// What arrives there when the attenuator gets all the power that it's made for. That's infinite if nobody knows.
    pub rated: f64,
    /// About where it sends, if that's known.
    pub freq: Option<f64>,
    /// Through the air, from one antenna to another. That way, only the signal itself can be measured.
    pub air: bool,
    /// The analyzer's own test signal instead, to try the check without a radio.
    pub trial: bool,
    /// A LoRa node on USB: nobody has to do anything for its packets.
    pub node: bool,
    /// How long to wait for it, in s.
    pub patience: f64,
}

impl Radio {
    /// From what someone has told about it. All of that stays with the result.
    pub fn new(notes: &Value) -> Res<Self> {
        let trial = notes["trial"] == true;
        let n = |k: &str| notes[k].as_f64().filter(|v| v.is_finite());
        let (air, highest) = (notes["air"] == true && !trial, limit_dbm(TX_FLOOR) - MARGIN_DB);
        // through the air, nobody knows. Then the plan is to be so far away that it's no more than this
        let most = if trial { TEST_DBM } else if air { 10.0 } else { n("tx_dbm").zip(n("ext_db")).map(|(tx, ext)| tx - ext).ok_or("missing the transmitter's highest power")? };
        if most > highest {
            return Err(format!("INPUT would get {most:.0} dBm, and more than {highest:.0} dBm isn't safe. Use more attenuation"));
        }
        let packets = notes["packets"] == true && !trial;
        let rated = n("rating_w").filter(|w| *w > 0.0).zip(n("ext_db")).map_or(f64::INFINITY, |(w, ext)| 10.0 * (1e3 * w).log10() - ext);
        Ok(Self { packets, most, rated, freq: if trial { Some(TEST_HZ) } else { n("freq") }, air, trial, node: false, patience: if packets { 180.0 } else if trial { 15.0 } else { 60.0 } })
    }

    /// It's a node on USB. Then nobody has to be waited for.
    pub fn on_usb(self, node: bool) -> Self {
        Self { node, patience: if node { 40.0 } else { self.patience }, ..self }
    }
}

/// What's on the screen: the range, both filters, and how long a sweep takes, in s. Or as long as the analyzer thinks it should.
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    center: f64,
    span: f64,
    rbw: f64,
    vbw: f64,
    sweep: Option<f64>,
}

impl View {
    fn new(center: f64, span: f64, rbw: f64) -> Self {
        Self { center, span, rbw, vbw: rbw, sweep: None }
    }
}

/// A picture for the page.
struct Picture {
    range: (f64, f64),
    rbw: f64,
    levels: Vec<f64>,
}

impl Picture {
    fn json(&self) -> Value {
        json!({"start": self.range.0, "stop": self.range.1, "rbw": self.rbw, "levels": self.levels.iter().map(|l| tenths(*l)).collect::<Vec<_>>()})
    }
}

/// In a wide picture, signals can be up to `reach` Hz off, and a bit too weak. So move everything until the known ones are where they
/// belong. These are their frequencies and levels.
fn straighten(p: &mut Picture, known: &[(f64, f64)], reach: f64) {
    let last = (POINTS - 1) as f64;
    let step = (p.range.1 - p.range.0) / last;
    let reach = reach / step + 1.0;
    let mut known = known.to_vec();
    known.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the first one is always the analyzer's own at 0 Hz. That can be too far right, too
    let alone = p.range.0 < step && known.first().is_none_or(|(f, _)| f / step > reach + 1.0);
    let usual = part_of(&p.levels, 0.5);
    let zero = (0..=reach as usize).find(|i| alone && p.levels[*i] > usual + 20.0).map_or(0.0, |i| {
        let top = (i..last as usize).find(|k| p.levels[k + 1] < p.levels[*k]).unwrap_or(i);
        middle_at(&p.levels, top, 3.0)
    });
    // where they are, and where they should be
    let mut pairs = vec![(zero, 0.0)];
    let mut tops = vec![];
    for (f, dbm) in known {
        let to = ((f - p.range.0) / step).round();
        if to >= last {
            break;
        }
        let from = top_of(&p.levels, ((to - reach).max(1.0) as usize, (to + reach).min(last - 1.0) as usize));
        let before = pairs[pairs.len() - 1];
        if (p.levels[from] - dbm).abs() < 8.0 && from as f64 > before.0 && to > before.1 {
            pairs.push((from as f64, to));
            tops.push((to as usize, dbm));
        }
    }
    pairs.push((last, last));
    let source = |to: f64| {
        let n = pairs.iter().position(|p| p.1 >= to).unwrap_or(pairs.len() - 1).max(1);
        let (a, b) = (pairs[n - 1], pairs[n]);
        a.0 + (b.0 - a.0) * (to - a.1) / (b.1 - a.1)
    };
    p.levels = (0..POINTS).map(|i| {
        let to = i as f64;
        let (from, end) = (source(to - 0.5).ceil().max(0.0), source(to + 0.5).ceil().min(last + 1.0));
        let near = p.levels[source(to).round().clamp(0.0, last) as usize];
        (from as usize..end as usize).map(|k| p.levels[k]).fold(near, f64::max)
    }).collect();
    tops.into_iter().for_each(|(i, dbm)| p.levels[i] = dbm);
}

/// Everything that the analyzer can see, and for shortwave radios only the lowest part of it, too.
struct Wide {
    all: Picture,
    low: Option<Picture>,
    /// What stands out there, and by how many Hz it can be somewhere else.
    found: Vec<(Tone, f64)>,
}

/// The signal from close up.
struct Shape {
    /// The picture that it fills a good part of, and one with what's next to it.
    signal: Picture,
    close: Picture,
    /// Where it begins and ends, and whether it's too narrow to tell.
    from: f64,
    to: f64,
    narrow: bool,
    others: Vec<Tone>,
}

/// What the sweeps in one view showed with the transmitter on, and without it.
#[derive(Default)]
struct Catch {
    on: Vec<Vec<f64>>,
    off: Vec<Vec<f64>>,
}

/// Which sweeps count while someone holds a key. When it goes down or up in the middle of a sweep, that leaves a spike in it which isn't
/// the radio's fault. So the signal has to be there in the sweeps before and after it, too.
struct Held {
    before: bool,
    waits: Option<Vec<f64>>,
}

impl Held {
    /// The next sweep, if the signal is in it. This returns the one before, if that counts.
    fn next(&mut self, sweep: Option<Vec<f64>>) -> Option<Vec<f64>> {
        let there = sweep.is_some();
        let good = self.waits.take().filter(|_| there);
        self.waits = sweep.filter(|_| self.before);
        self.before = there;
        good
    }
}

/// Something that the radio may or may not send.
#[derive(Clone, Debug)]
struct Tone {
    f: f64,
    /// Its level. If it isn't `seen`, it can't be more than this.
    dbm: f64,
    seen: bool,
    /// Which multiple of the frequency it is.
    multiple: Option<usize>,
    /// Whether the analyzer makes it.
    own: Option<bool>,
    /// Whether it's there without the transmitter, too.
    off: Option<bool>,
    rbw: f64,
}

impl Tone {
    fn json(&self) -> Value {
        json!({"f": self.f.round(), "dbm": tenths(self.dbm), "seen": self.seen, "n": self.multiple, "own": self.own, "off": self.off, "rbw": self.rbw})
    }
}

struct Check<'a> {
    sa: &'a mut R3361,
    limits: &'a Limits<'a>,
    task: &'a Task,
    radio: &'a Radio,
    /// The node on USB, whether it gets the next packet to send during every sweep, and when it's time for that.
    node: Option<&'a mut Node>,
    feeds: bool,
    due: Instant,
    /// The highest frequency that the analyzer has.
    max: f64,
    view: View,
    range: (f64, f64),
    att: f64,
    reference: f64,
    dbdiv: f64,
    /// The signal: where it is and by how much that can be wrong, how strong it is, and how wide.
    f: f64,
    off: f64,
    power: f64,
    width: f64,
    /// How long it will take from `since` on, in s. For packets: how many sweeps it needs, and how many there were.
    all: f64,
    since: Instant,
    caught: f64,
}

fn tenths(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn power_of(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

fn up_to_ten(x: f64) -> f64 {
    (x / 10.0).ceil() * 10.0
}

/// The attenuator for a signal of this level.
fn attenuator(dbm: f64, least: f64) -> f64 {
    up_to_ten(dbm - MIXER).clamp(least, MAX_ATT)
}

/// The top line for a signal of this level.
fn top_line(dbm: f64, att: f64) -> f64 {
    up_to_ten(dbm + 2.0).clamp(-40.0, (att - 10.0).min(30.0))
}

fn highest(sweeps: &[Vec<f64>]) -> Vec<f64> {
    (0..POINTS).map(|i| sweeps.iter().map(|s| s[i]).fold(f64::MIN, f64::max)).collect()
}

/// What at least `least` sweeps show, so that a click when a key goes down doesn't count. A signal can be up to `reach` points off.
fn lasting(sweeps: &[Vec<f64>], least: usize, reach: usize) -> Vec<f64> {
    (0..POINTS).map(|i| {
        let mut all: Vec<f64> = sweeps.iter().map(|s| s[i.saturating_sub(reach)..(i + reach + 1).min(POINTS)].iter().copied().fold(f64::MIN, f64::max)).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        all[least.min(all.len()) - 1]
    }).collect()
}

/// The middle of the noise, up to `reach` points around every one. Signals have to be a lot narrower than that.
fn floor_of(levels: &[f64], reach: usize) -> Vec<f64> {
    (0..levels.len()).map(|i| part_of(&levels[i.saturating_sub(reach)..(i + reach + 1).min(levels.len())], 0.4)).collect()
}

fn top_of(levels: &[f64], (from, to): (usize, usize)) -> usize {
    (from..=to).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).expect("a range has points")
}

/// The first and last place where it's `below` its top. Chirps leave gaps in a sweep, so these don't count unless they are long.
fn edges(levels: &[f64], top: usize, below: f64) -> (f64, f64) {
    const GAP: usize = 60;
    let cut = levels[top] - below;
    let last = |on: &mut dyn Iterator<Item = usize>| {
        let mut edge = top;
        for i in on {
            if levels[i] >= cut { edge = i } else if i.abs_diff(edge) > GAP { break }
        }
        edge
    };
    let (a, b) = (last(&mut (0..top).rev()), last(&mut (top + 1..levels.len())));
    // between the last point above and the next one below
    let part = |high: usize, low: usize| (levels[high] - cut) / (levels[high] - levels[low]).max(0.1);
    (if a > 0 { a as f64 - part(a, a - 1) } else { 0.0 }, if b + 1 < levels.len() { b as f64 + part(b, b + 1) } else { b as f64 })
}

/// How much the sweeps disagree about where a signal begins and ends, in points on the left and on the right: from the farthest edge of
/// any sweep to the `AGREE`th one, or to the edge in all of them together. That's in `edges`. `cut`: the signal is what's above that.
/// `within`: where it can be.
fn apart(sweeps: &[Vec<f64>], cut: f64, within: (usize, usize), edges: (f64, f64)) -> (f64, f64) {
    let ends = sweeps.iter().filter_map(|l| {
        let mut on = (within.0..=within.1).filter(|i| l[*i] >= cut);
        let first = on.next()?;
        Some((first as f64, on.next_back().unwrap_or(first) as f64))
    });
    let (mut from, mut to): (Vec<f64>, Vec<f64>) = ends.unzip();
    if from.len() < AGREE {
        return (POINTS as f64, POINTS as f64);
    }
    from.sort_by(f64::total_cmp);
    to.sort_by(|a, b| b.total_cmp(a));
    (from[AGREE - 1].max(edges.0) - from[0], to[0] - to[AGREE - 1].min(edges.1))
}

/// The first and last point of the range that has 99% of the power, and whether the signal is too narrow to tell. `about`: where it is.
/// `filter`: its width in points. It makes a signal wider by half of that on both sides, and one without a width three times as wide.
fn occupied(levels: &[f64], about: (f64, f64), filter: f64) -> (f64, f64, bool) {
    let room = ((about.1 - about.0) / 2.0).max(15.0);
    let (from, to) = ((about.0 - room).max(0.0) as usize, ((about.1 + room) as usize).min(levels.len() - 1));
    let noise = power_of(part_of(levels, 0.25));
    let all: Vec<f64> = levels[from..=to].iter().map(|l| (power_of(*l) - noise).max(0.0)).collect();
    let sum: f64 = all.iter().sum();
    let place = |share: f64| {
        let mut before = 0.0;
        for (i, p) in all.iter().enumerate() {
            if before + p >= share * sum && *p > 0.0 {
                return (from + i) as f64 - 0.5 + (share * sum - before) / p;
            }
            before += p;
        }
        to as f64
    };
    let (from, to) = (place(0.005), place(0.995));
    if to - from < 3.6 * filter { (from, to, true) } else { (from + filter / 2.0, to - filter / 2.0, false) }
}

/// How far below a signal the analyzer's filter shows it at this distance: it consists of four resonators.
fn skirt(away: f64, rbw: f64) -> f64 {
    40.0 * (1.0 + 0.1892 * (2.0 * away / rbw).powi(2)).log10()
}

impl Check<'_> {
    /// Set a view, on the way there with a stop in a narrow one if the oscillator needs that.
    fn show(&mut self, view: View) -> Result<(), Stop> {
        let center = view.center.min(self.max - view.span / 2.0).max(view.span / 2.0);
        go_near(self.sa, center, view.span)?;
        self.set(View { center, ..view })
    }

    fn set(&mut self, view: View) -> Result<(), Stop> {
        let sweep = view.sweep.map_or("AS".into(), |s| format!("SW{:.0}MS", s * 1e3));
        self.sa.cmd(&format!("CF{} SP{} RB{} VB{} {sweep}", freq_code(view.center.round()), freq_code(view.span.round()), freq_code(view.rbw), freq_code(view.vbw)))?;
        settle(self.sa)?;
        let sc = self.sa.scale()?;
        (self.view, self.range) = (view, (sc.start, sc.stop));
        Ok(())
    }

    fn gain(&mut self, att: f64, reference: f64) -> Result<(), Stop> {
        if (att, reference) != (self.att, self.reference) {
            (self.att, self.reference) = (att, reference);
            self.sa.cmd(&format!("AT{att}DB RE{reference}DB"))?;
        }
        Ok(())
    }

    /// One sweep, in dBm.
    fn sweep(&mut self) -> Result<Vec<f64>, Stop> {
        loop {
            self.feed()?;
            let counts = self.limits.sweep(self.sa, "")?;
            if self.f > 0.0 && self.all.is_finite() {
                let share = if self.radio.packets { self.caught } else { self.since.elapsed().as_secs_f64() } / self.all;
                self.task.done(share.min(0.97));
            }
            let seen = strongest(&self.scale(), &counts, self.view.rbw);
            self.limits.check(seen, self.att)?;
            // above the top line, nobody knows how strong it is
            if matches!(seen, Seen::OffScreen(_)) && self.reference + 10.0 <= self.att - 10.0 {
                self.gain(self.att, self.reference + 10.0)?;
                continue;
            }
            return Ok(self.scale().levels(&counts));
        }
    }

    fn scale(&self) -> Scale {
        // the screen has 8 divisions at 10 dB each, and 10 of every finer kind
        Scale { dbdiv: Some(self.dbdiv), ndiv: if self.dbdiv < 10.0 { 10.0 } else { 8.0 }, ..screen(self.range, self.reference) }
    }

    /// The first point that's clear of the analyzer's own signal at 0 Hz.
    fn clear(&self, levels: &[f64]) -> usize {
        clear_from(&self.scale(), levels, self.view.rbw)
    }

    fn step(&self) -> f64 {
        (self.range.1 - self.range.0) / (POINTS - 1) as f64
    }

    fn at(&self, point: f64) -> f64 {
        self.range.0 + point * self.step()
    }

    /// By how many Hz a signal can be somewhere else than this view shows it.
    fn error(&self) -> f64 {
        self.view.span * if self.sa.sweep < 0.1 { EDGE } else { SLOW }
    }

    /// The points that are no farther than `off` from a frequency.
    fn around(&self, f: f64, off: f64) -> (usize, usize) {
        let place = |f: f64| ((f - self.range.0) / self.step()).clamp(0.0, (POINTS - 1) as f64);
        (place(f - off).floor() as usize, place(f + off).ceil() as usize)
    }

    fn picture(&self, levels: Vec<f64>) -> Picture {
        Picture { range: self.range, rbw: self.view.rbw, levels }
    }

    /// Whether the transmitter was on in a sweep over its frequency.
    fn there(&self, levels: &[f64]) -> bool {
        self.there_within(levels, self.off + self.width)
    }

    fn there_within(&self, levels: &[f64], reach: f64) -> bool {
        let top = levels[self.own(levels, reach)];
        top >= part_of(&levels[self.clear(levels)..], 0.25) + 14.0 && top >= self.power - 28.0
    }

    /// The transmitter's own signal in a view, no farther than `reach` from where it should be. The one at 0 Hz is stronger.
    fn own(&self, levels: &[f64], reach: f64) -> usize {
        let ((from, to), first) = (self.around(self.f, reach), self.clear(levels));
        top_of(levels, (from.max(first), to.max(first)))
    }

    /// Sweep until the transmitter was on in `least` of them, and until they are `enough`. But no more than `most`.
    fn catch(&mut self, least: usize, most: usize, enough: impl Fn(&Self, &[Vec<f64>]) -> bool) -> Result<Catch, Stop> {
        let (mut c, mut last, mut held) = (Catch::default(), Instant::now(), Held { before: true, waits: None });
        loop {
            let levels = self.sweep()?;
            let there = self.there(&levels);
            if there {
                last = Instant::now();
                self.task.say(self.go_on());
            } else {
                if c.off.len() < 6 {
                    c.off.push(levels.clone());
                }
                if !self.radio.packets && !self.radio.trial {
                    self.task.say("again");
                }
                if last.elapsed().as_secs_f64() > self.radio.patience {
                    return Err(self.gone());
                }
            }
            let levels = there.then_some(levels);
            if let Some(good) = if self.radio.packets { levels } else { held.next(levels) } {
                c.on.push(good);
                self.caught += 1.0;
                // some signals need more of them than others
                if c.on.len() > least + 1 {
                    self.all += 1.0;
                }
                if c.on.len() >= least && (c.on.len() >= most || enough(self, &c.on)) {
                    return Ok(c);
                }
            }
        }
    }

    /// Whether whatever stands out in these sweeps of packets does so in two of them, and about as strong. A single one can come too
    /// late for the end of a packet, or cross a chirp where it jumps. Through the air, all kinds of others come and go.
    fn sure(&self, on: &[Vec<f64>]) -> bool {
        let (all, twice) = (highest(on), lasting(on, 2, 2));
        let first = self.clear(&all) + 2;
        self.radio.air || hills(&all, first, &floor_of(&all, 45), CLEAR, 5.0, 4 * MOST).iter().all(|h| twice[h.top] > all[h.top] - 5.0)
    }

    /// What to do while it's measuring.
    fn go_on(&self) -> &'static str {
        if self.radio.trial { "trial" } else if self.radio.node { "node" } else if self.radio.packets { "next" } else { "hold" }
    }

    fn gone(&self) -> Stop {
        Stop::Failed(match self.radio {
            Radio { trial: true, .. } => "the analyzer's own test signal can't be found",
            Radio { node: true, .. } => "the node's packets don't arrive any more. Is everything still connected, from its antenna socket through the attenuator to INPUT?",
            Radio { packets: true, .. } => "no more packets came. The check needs a few of them: send several long messages, one after the other",
            _ => "the signal is gone, and it didn't come back. Hold the key until it says that you can let go",
        }.into())
    }

    /// Wait until there's a signal, and find out about where it is.
    fn find(&mut self) -> Result<(), Stop> {
        let all = View::new(self.max / 2.0, self.max, if self.radio.packets { 300e3 } else { 1e6 });
        // near the analyzer's own signal at 0 Hz, only a narrower filter sees anything
        let views: &[(View, usize)] = match self.radio.freq {
            Some(f) if f < SHORTWAVE => &[(LOW, 4)],
            None if !self.radio.packets && !self.radio.air => &[(all, 6), (LOW, 2)],
            _ => &[(all, usize::MAX)],
        };
        // through the air, others are there already. So look at these first, and wait for something stronger
        let mut before = vec![f64::MIN; POINTS];
        if self.radio.air {
            self.task.say("quiet");
            self.show(views[0].0)?;
            let sweeps = (0..5).map(|_| self.sweep()).collect::<Result<Vec<_>, _>>()?;
            // its own packets can be among these. So only what's always there counts, and nothing that's too weak for a radio nearby
            let steady = lasting(&sweeps, if self.radio.packets { sweeps.len() } else { 2 }, (EDGE * (POINTS - 1) as f64) as usize + 1);
            before = steady.into_iter().map(|l| l.max(NEARBY - 10.0)).collect();
        }
        self.task.say(if self.radio.trial || self.radio.node { self.go_on() } else if self.radio.packets { "send" } else { "press" });
        let since = Instant::now();
        // a shortwave radio's view shows weak ones, too. And through the air, all kinds of them are there
        let mut closer = (!self.radio.air && !self.radio.trial && self.radio.freq.is_none_or(|f| f >= SHORTWAVE)).then_some(self.radio.patience / 6.0);
        for (view, times) in views.iter().cycle() {
            if self.view != *view {
                self.show(*view)?;
            }
            let mut seen: Vec<(usize, f64)> = vec![];
            for _ in 0..*times {
                let levels = self.sweep()?;
                let first = self.clear(&levels);
                // next to 0 Hz, the level only falls. That isn't a signal
                let there = hills(&levels, first, &floor_of(&levels, 45), 12.0, 5.0, 4 * MOST).into_iter()
                    .filter(|h| h.from > first && levels[h.top] > before[h.top] + 10.0).map(|h| h.top).max_by(|a, b| levels[*a].total_cmp(&levels[*b]));
                if let Some(top) = there {
                    // when it begins or ends in the middle of a sweep, there's a click somewhere else. So it has to be in the same place twice
                    if seen.iter().any(|(s, _)| s.abs_diff(top) as f64 <= EDGE * (POINTS - 1) as f64) && self.itself(self.at(top as f64), levels[top], &seen) {
                        (self.f, self.off, self.power) = (self.at(middle_at(&levels, top, 10.0)), EDGE * view.span, levels[top]);
                        return Ok(());
                    }
                    seen.push((top, levels[top]));
                }
                if closer.is_some_and(|at| since.elapsed().as_secs_f64() > at) {
                    if let Some((f, dbm)) = self.faint()?.filter(|(_, dbm)| *dbm < part_of(&levels[first..], 0.4) + 14.0) {
                        // without a known frequency, that was a wide view
                        let place = if self.radio.freq.is_some() { format!("at {} MHz", plain(f / 1e6, 2)) } else { format!("around {:.0} MHz", up_to_ten(f / 1e6 - 5.0)) };
                        return Err(Stop::Failed(format!("there's only a weak signal {place}, with {dbm:.0} dBm at INPUT. That's {:.0} dB less than planned. Is the attenuator set to \
                            what you typed in, are all plugs tight, and do they fit? SMA and RP-SMA go together, but then the pin in the middle can be missing. If all of that is right, \
                            the radio sends a lot less than you typed in. Then use less attenuation", self.radio.most - dbm)));
                    }
                    closer = Some(since.elapsed().as_secs_f64() + self.radio.patience / 6.0);
                    self.show(*view)?;
                }
                if since.elapsed().as_secs_f64() > self.radio.patience {
                    if self.radio.trial {
                        return Err(self.gone());
                    }
                    return Err(Stop::Failed(format!("no signal has come in. {} And {}", if self.radio.air { "Is there an antenna on INPUT?" } else { "Is everything connected, from the transmitter through the attenuator to INPUT?" }, if self.radio.node { "does its USB cable belong to the same node?" } else if self.radio.packets { "did it send anything?" } else { "was the key down?" })));
                }
            }
        }
        unreachable!("views aren't empty")
    }

    /// Whether something is the signal itself. When a packet begins in the middle of a sweep, that can be too late for the signal, but not
    /// for one of its multiples. So if something isn't where the signal should be, and weaker than planned, it has to be the strongest of
    /// a few sweeps in a row. `seen`: the ones before.
    fn itself(&self, f: f64, dbm: f64, seen: &[(usize, f64)]) -> bool {
        const TIMES: usize = 8;
        let planned = dbm > self.radio.most - 10.0 || self.radio.freq.is_some_and(|at| (at - f).abs() < EDGE * self.view.span);
        !self.radio.packets || planned || seen.iter().rev().take_while(|(_, l)| *l < dbm + 10.0).count() + 1 >= TIMES
    }

    /// When nothing comes in, is there something that's too weak for the widest view? If so, its frequency and level.
    fn faint(&mut self) -> Result<Option<(f64, f64)>, Stop> {
        let part = self.max / 3.0;
        let (views, times) = match self.radio.freq {
            // a packet has to come along meanwhile
            Some(f) => (vec![View::new(f, 20e6, 30e3)], if self.radio.packets { 25 } else { 3 }),
            None if self.radio.packets => return Ok(None),
            None => ((0..3).map(|k| View::new((k as f64 + 0.5) * part, 1.03 * part, 100e3)).collect(), 3),
        };
        let mut best: Option<(f64, f64)> = None;
        for view in views {
            self.show(view)?;
            let sweeps = (0..times).map(|_| self.sweep()).collect::<Result<Vec<_>, _>>()?;
            let l = lasting(&sweeps, 2, 3);
            let first = self.clear(&l);
            for h in hills(&l, first, &floor_of(&l, 45), 12.0, 5.0, MOST).into_iter().filter(|h| h.from > first) {
                if best.is_none_or(|b| b.1 < l[h.top]) {
                    best = Some((self.at(middle_at(&l, h.top, 10.0)), l[h.top]));
                }
            }
        }
        Ok(best)
    }

    /// Closer: how strong is it, and what's next to it?
    fn near(&mut self) -> Result<Vec<Tone>, Stop> {
        let (span, rbw) = match self.f {
            // that's enough for everything of a packet, and shows more of what's next to it. For others, `everything` looks closer
            f if f >= 25e6 => (110e6, if self.radio.packets { 300e3 } else { 1e6 }),
            f if f >= 3e6 => (20e6, 100e3),
            _ => (5e6, 30e3),
        };
        self.gain(self.att, top_line(self.power, self.att))?;
        self.show(View::new(self.f, span, rbw))?;
        self.off = self.off.min(0.45 * span);
        let c = if self.radio.packets { self.catch(3, 6, Self::sure)? } else { self.catch(2, 2, |_, _| true)? };
        let tops: Vec<f64> = c.on.iter().map(|l| l[self.own(l, self.off)]).collect();
        // a sweep that misses a part of a chirp shows less than there is
        self.power = part_of(&tops, if self.radio.packets { 1.0 } else { 0.5 });
        let hold = highest(&c.on);
        self.f = self.at(middle_at(&hold, self.own(&hold, self.off), 10.0));
        self.off = self.error();
        let mut others = self.once_more(&c, 0.01 * span)?;
        for t in &mut others {
            t.multiple = self.multiple(t.f, 0.0);
        }
        Ok(others)
    }

    /// What else is in these sweeps. When a packet begins or ends in the middle of one, that leaves a click somewhere, and two of them
    /// can be in about the same place. So with packets, everything has to be there once more.
    fn once_more(&mut self, c: &Catch, reach: f64) -> Result<Vec<Tone>, Stop> {
        let mut others = self.others(c, reach);
        if self.radio.packets && !others.is_empty() {
            let more = self.catch(3, 3, |_, _| true)?;
            let again = self.others(&more, reach);
            others.retain(|t| again.iter().any(|a| (a.f - t.f).abs() < reach + 2.0 * self.step()));
        }
        Ok(others)
    }

    /// Zoom in until the signal fills a good part of the screen.
    fn zoom(&mut self) -> Result<Shape, Stop> {
        let slow = |view: View| View { sweep: Some(if self.radio.packets { 0.4 } else { 0.3 }), ..view };
        let mut view = View { sweep: Some(if self.radio.packets { 0.3 } else { 0.05 }), ..View::new(self.f, 5e6, 30e3) };
        let mut close = None;
        for _ in 0..6 {
            self.show(view)?;
            // where all of these sweeps together have its edges, and what they disagree about
            let ends = |s: &Self, on: &[Vec<f64>]| {
                let hold = highest(on);
                let top = s.own(&hold, s.off + s.width);
                let (a, b) = edges(&hold, top, 20.0);
                (a, b, apart(on, hold[top] - 20.0, s.around(s.f, s.off + s.width), (a, b)))
            };
            let c = match (self.radio.packets, close.is_none()) {
                // on the way there, that doesn't matter yet
                (true, true) => self.catch(3, 3, |_, _| true)?,
                (true, false) => self.catch(5, 24, |s, on| { let (a, b, (left, right)) = ends(s, on); left.max(right) <= 0.06 * (b - a) + 1.0 })?,
                // of one that keeps sending, the edges stay where they are, even without the last sweep
                _ => self.catch(2, 16, |s, on| {
                    let (now, then) = (ends(s, on), ends(s, &on[..on.len() - 1]));
                    (now.0 - then.0).abs().max((now.1 - then.1).abs()) < 0.015 * (now.1 - now.0) + 1.0
                })?,
            };
            let hold = highest(&c.on);
            let (a, b, (left, right)) = ends(self, &c.on);
            (self.f, self.off) = (self.at((a + b) / 2.0), self.error());
            // that much of it is the filter's
            let own = 3.4 * view.rbw;
            let wide = (b - a) * self.step() - own;
            self.width = wide.max(0.0);
            if close.is_none() {
                close = Some((self.f, self.picture(hold.clone()), self.once_more(&c, 1.2 * self.width + 0.004 * view.span)?));
            }
            let next = if wide < 0.3 * own {
                if view.rbw > 3e3 { View::new(self.f, 200e3, 3e3) } else { slow(View::new(self.f, 20e3, 1e3)) }
            } else {
                let rbw = [30e3, 10e3, 3e3].into_iter().find(|r| *r <= wide / 14.0).unwrap_or(1e3);
                slow(View::new(self.f, (4.0 * wide).max(20e3), rbw))
            };
            let fits = self.sa.sweep >= 0.1 && view.rbw <= next.rbw && (0.6..=1.7).contains(&(view.span / next.span));
            if fits {
                let (from, to, narrow) = occupied(&hold, (a, b), view.rbw / self.step());
                self.width = (to - from) * self.step();
                // Chirps don't reach their edges in every sweep. This covers the error in more than 99 of 100 checks, even with packets of
                // 40 ms (measured with the sweeps of a real node, in any order)
                self.off = MIDDLE * view.span + CRYSTAL * self.f + if self.radio.packets { 0.012 * self.width + 0.25 * (left + right) * self.step() } else { 0.0 };
                // by now it's known how far off that one was
                let (f, mut close, mut others) = close.expect("the first round has it");
                let off = self.f - f;
                close.range = (close.range.0 + off, close.range.1 + off);
                others.iter_mut().for_each(|t| t.f += off);
                return Ok(Shape { signal: self.picture(hold), close, from: self.at(from), to: self.at(to), narrow, others });
            }
            view = next;
        }
        Err(Stop::Failed("the signal changes too much to tell how wide it is. Hold the key, and don't talk".into()))
    }

    /// Other signals in the same view, apart from the transmitter's own. Two sweeps have to show them, but in packets, the best one
    /// tells the level. `reach`: how far off they can be from sweep to sweep.
    fn others(&self, c: &Catch, reach: f64) -> Vec<Tone> {
        let reach = (reach / self.step()) as usize + 1;
        let all = lasting(&c.on, 2, reach);
        let best = if self.radio.packets { lasting(&c.on, 1, reach) } else { all.clone() };
        let quiet = (c.off.len() > 1).then(|| lasting(&c.off, 2, reach));
        let first = self.clear(&all) + reach;
        let hills = hills(&all, first, &floor_of(&all, 45), CLEAR, 5.0, 4 * MOST);
        // where this view shows the transmitter's own signal: that can be several points of the same level
        let (from, to) = if (self.range.0..self.range.1).contains(&self.f) {
            let top = self.own(&all, self.off + self.width + self.error());
            let (a, b) = hills.iter().map(|h| (h.from, h.to)).find(|(a, b)| (*a..=*b).contains(&top)).unwrap_or((top, top));
            (self.at(a as f64), self.at(b as f64))
        } else {
            (self.f, self.f)
        };
        hills.into_iter().filter_map(|h| {
            let f = self.at((h.from + h.to) as f64 / 2.0);
            let (away, off) = ((from - f).max(f - to).max(0.0), quiet.as_ref().map(|q| q[h.top] > all[h.top] - 5.0));
            (h.from > first && all[h.top] > self.hidden(away, reach)).then(|| Tone { f, dbm: best[h.top], seen: true, multiple: None, own: None, off, rbw: self.view.rbw })
        }).take(MOST).collect()
    }

    /// The transmitter's own signal is up to this strong at a distance from it, give or take a few points.
    fn hidden(&self, away: f64, points: usize) -> f64 {
        let away = away - self.width - points as f64 * self.step();
        if away <= 0.0 { f64::MAX } else { self.power + 12.0 - skirt(away, self.view.rbw) }
    }

    /// What's at a frequency, give or take `off`? If there's more than one signal, that's the one with a level `like` this, or the strongest.
    /// With a narrow video filter, noise has much less up and down. In a wide view, frequencies are only roughly right, so it looks again.
    /// And they are better in sweeps that aren't too quick.
    fn tone(&mut self, f: f64, off: f64, rbw: f64, like: Option<f64>) -> Result<Tone, Stop> {
        let (span, vbw) = ((30.0 * rbw).max(4.0 * off), rbw / 10.0);
        // the transmitter's own signal mustn't be off the top
        let with_it = (f - self.f).abs() < 0.6 * span + self.width + 5.0 * rbw;
        self.gain(self.att, top_line(self.power - if with_it { 0.0 } else { 30.0 }, self.att))?;
        let quick = 6.2 * span / (rbw * vbw) < 0.2;
        self.show(View { vbw, sweep: quick.then_some(0.2), ..View::new(f, span, rbw) })?;
        let levels = self.sweep()?;
        let floor = floor_of(&levels, 150);
        let first = self.clear(&levels);
        let (from, to) = self.around(f, off + 2.0 * rbw + self.error());
        let (from, to) = (from.max(first), to.max(first));
        let there = |h: &Hill| h.from > first && (from..=to).contains(&h.top) && levels[h.top] > self.hidden((self.at(h.top as f64) - self.f).abs(), 2);
        let hills: Vec<Hill> = hills(&levels, first, &floor, 5.0, 3.0, 4 * MOST).into_iter().filter(there).collect();
        let far = |h: &&Hill| like.map_or(0.0, |l| (levels[h.top] - l).abs());
        let none = Tone { f, dbm: levels[top_of(&levels, (from, to))], seen: false, multiple: None, own: None, off: None, rbw };
        let Some(top) = hills.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|h| h.top) else { return Ok(none) };
        let (f, dbm) = (self.at(middle_at(&levels, top, 5.0)), levels[top]);
        if self.view.span > 60.0 * rbw { self.tone(f, self.error(), rbw, Some(dbm)) } else { Ok(Tone { f, dbm, seen: true, ..none }) }
    }

    /// Whether a multiple could be the analyzer's own. It makes some, up to that strong. With more attenuation, these get weaker.
    fn doubtful(&self, t: &Tone, n: usize) -> bool {
        let mixer = self.power - self.att + 30.0;
        let own = self.power - 70.0 + if n.is_multiple_of(2) { mixer } else { 2.0 * mixer };
        t.seen && t.dbm > self.power - 60.0 && t.dbm < own + 15.0 && self.att + 10.0 <= MAX_ATT
    }

    /// Multiples of the frequency, one after the other.
    fn multiples(&mut self) -> Result<Vec<Tone>, Stop> {
        let mut all = vec![];
        for n in 2..=MULTIPLES {
            let (f, wide) = (n as f64 * self.f, n as f64 * self.width);
            if f + wide > self.max {
                break;
            }
            let rbw = [10e3, 30e3, 100e3, 300e3].into_iter().find(|r| *r >= 1.5 * wide).unwrap_or(1e6);
            let off = n as f64 * self.off + wide / 2.0;
            let mut tone = self.tone(f, off, rbw, None)?;
            if self.doubtful(&tone, n) {
                self.gain(self.att + 10.0, self.reference)?;
                let again = self.tone(f, off, rbw, Some(tone.dbm))?;
                self.gain(self.att - 10.0, self.reference)?;
                // the transmitter's is no stronger than what's left then
                if again.dbm < tone.dbm - 5.0 {
                    (tone.own, tone.dbm) = (Some(true), again.dbm);
                } else {
                    tone.own = again.seen.then_some(false);
                }
            }
            tone.multiple = Some(n);
            all.push(tone);
        }
        Ok(all)
    }

    /// Everything that the analyzer can see, with a narrower filter, in three parts. The first one has the signal in it. None if it
    /// isn't there any more. With 10 dB less attenuation, there's less noise. That makes the analyzer's own multiples stronger, so
    /// `multiples` has to tell how strong they really are.
    fn everything(&mut self, multiples: &[Tone]) -> Result<Option<Wide>, Stop> {
        let part = self.max / 3.0;
        let mut order = vec![0, 1, 2];
        order.sort_by_key(|k| (self.f / part) as usize != *k);
        let (mut found, mut picture) = (vec![], vec![f64::MIN; POINTS]);
        let att = self.att;
        let less = (att - 10.0).max(self.limits.floor.max(ATT));
        self.gain(less, top_line(self.power, less))?;
        for (n, k) in order.into_iter().enumerate() {
            self.show(View::new((k as f64 + 0.5) * part, 1.03 * part, 100e3))?;
            let c = Catch { on: vec![self.sweep()?], off: vec![] };
            // too close to 0 Hz, it can't be seen here. `still_there` will tell
            let reach = EDGE * self.view.span;
            if n == 0 && self.f >= 25e6 && !c.on.iter().all(|l| self.there_within(l, reach)) {
                self.gain(att, self.reference)?;
                return Ok(None);
            }
            found.extend(self.others(&c, 0.0).into_iter().map(|t| (t, reach)));
            let mut levels = highest(&c.on);
            // with less attenuation, the analyzer itself makes them stronger. What a closer look has shown counts, but the noise stays
            let noise = floor_of(&levels, 45);
            for m in multiples.iter().filter(|m| m.f - self.f > 2.0 * reach) {
                let (from, to) = self.around(m.f, reach);
                (from..=to).for_each(|i| levels[i] = levels[i].min(m.dbm.max(noise[i] + 4.0)));
            }
            for (i, l) in levels.into_iter().enumerate() {
                let to = (self.at(i as f64) / self.max * (POINTS - 1) as f64).round();
                if (0.0..POINTS as f64).contains(&to) {
                    picture[to as usize] = picture[to as usize].max(l);
                }
            }
        }
        self.gain(att, top_line(self.power, att))?;
        let mut low = None;
        if self.f < SHORTWAVE {
            self.show(LOW)?;
            let c = Catch { on: vec![self.sweep()?], off: vec![] };
            found.extend(self.others(&c, 0.0).into_iter().map(|t| (t, EDGE * LOW.span)));
            low = Some(self.picture(highest(&c.on)));
        }
        Ok(Some(Wide { all: Picture { range: (0.0, self.max), rbw: 100e3, levels: picture }, low, found }))
    }

    /// Whether it still sends, and how strong it is by now.
    fn still_there(&mut self) -> Result<Option<f64>, Stop> {
        self.gain(self.att, top_line(self.power, self.att))?;
        let rbw = match self.f { f if f >= 25e6 => 1e6, f if f >= 3e6 => 100e3, _ => 30e3 };
        self.show(View::new(self.f, 20e6_f64.min(2.0 * self.f), rbw))?;
        let levels = self.sweep()?;
        let reach = self.off + self.width + self.error();
        Ok(self.there_within(&levels, reach).then(|| levels[self.own(&levels, reach)]))
    }

    /// Whether something is the `n`th multiple of the frequency, as far as that can be told.
    fn multiple(&self, f: f64, off: f64) -> Option<usize> {
        let n = (f / self.f).round();
        (n >= 2.0 && (f - n * self.f).abs() < off + n * (self.off + self.width)).then_some(n as usize)
    }

    /// The rest, for a transmitter that sends for as long as it should.
    fn rest_held(&mut self) -> Result<(Wide, Vec<Tone>, Vec<Tone>, f64), Stop> {
        for _ in 0..3 {
            let mut multiples = self.multiples()?;
            if let Some(wide) = self.everything(&multiples)? {
                // these frequencies are only roughly right. So look again at the strongest ones that aren't known yet
                let mut others: Vec<Tone> = vec![];
                for (t, off) in &wide.found {
                    let same = |f: f64, dbm: f64| (f - t.f).abs() < *off && (dbm - t.dbm).abs() < 8.0;
                    let known = |all: &[Tone]| all.iter().any(|a| a.seen && same(a.f, a.dbm));
                    if same(self.f, self.power) || known(&multiples) || known(&others) || others.len() >= MOST {
                        continue;
                    }
                    let mut near = self.tone(t.f, *off, 100e3, Some(t.dbm))?;
                    near.multiple = self.multiple(near.f, self.error());
                    if near.seen && near.dbm > t.dbm - 10.0 && !(near.multiple.is_some() && multiples.iter().any(|m| m.multiple == near.multiple)) {
                        if near.multiple.is_some() { &mut multiples } else { &mut others }.push(near);
                    }
                }
                if let Some(end) = self.still_there()? {
                    return Ok((wide, multiples, others, end));
                }
            }
            // it stopped somewhere in between, so nobody knows what's right
            self.task.say(if self.radio.trial { "trial" } else { "again" });
            let since = Instant::now();
            while self.still_there()?.is_none() {
                if since.elapsed().as_secs_f64() > self.radio.patience {
                    return Err(self.gone());
                }
            }
            self.task.say(self.go_on());
            // the first part doesn't have to be done again
            self.since = Instant::now() - Duration::from_secs(8);
        }
        Err(self.gone())
    }

    /// Signals can come from somewhere else. So look which ones stay without the transmitter.
    fn without(&mut self, others: &mut [&mut Tone]) -> Result<(), Stop> {
        if others.is_empty() || self.radio.trial {
            return Ok(());
        }
        self.task.say("release");
        let since = Instant::now();
        while self.still_there()?.is_some() {
            if since.elapsed().as_secs() > 25 {
                return Ok(());
            }
        }
        self.task.say("after");
        for t in others {
            let again = self.tone(t.f, 0.0, t.rbw, Some(t.dbm))?;
            t.off = Some(again.seen && again.dbm > t.dbm - 5.0);
        }
        Ok(())
    }

    /// The rest, for one that sends packets: everything at once, with the signal in every sweep.
    fn rest_packets(&mut self) -> Result<(Wide, Vec<Tone>, Vec<Tone>), Stop> {
        let (f, off) = (self.f, self.off);
        // what's found, and by how much this view shows everything too far right: the signal itself tells
        let look = |s: &mut Self| {
            s.show(View::new(s.max / 2.0, s.max, 300e3))?;
            s.off = EDGE * s.max;
            let c = s.catch(3, 6, Self::sure)?;
            let hold = highest(&c.on);
            let shift = s.at(s.own(&hold, s.off) as f64) - f;
            let found: Vec<Tone> = s.others(&c, 0.0).into_iter().map(|t| Tone { f: t.f - shift, ..t }).collect();
            Ok::<_, Stop>((s.picture(hold), found, shift))
        };
        let least = |p: &Picture, (a, b): (usize, usize)| p.levels[a..=b].iter().copied().fold(f64::MIN, f64::max);
        let (picture, found, shift) = look(self)?;
        let reach = EDGE * self.max * 0.45;
        let mut multiples: Vec<Tone> = (2..).map(|n| (n, n as f64 * f)).take_while(|(_, at)| *at + self.width < self.max).map(|(n, at)| {
            let there = found.iter().filter(|t| (t.f - at).abs() < reach).max_by(|a, b| a.dbm.total_cmp(&b.dbm));
            let none = Tone { f: at, dbm: least(&picture, self.around(at + shift, reach)), seen: false, multiple: None, own: None, off: None, rbw: 300e3 };
            Tone { f: at, multiple: Some(n), ..there.cloned().unwrap_or(none) }
        }).collect();
        let doubt: Vec<usize> = (0..multiples.len()).filter(|i| self.doubtful(&multiples[*i], i + 2)).collect();
        if !doubt.is_empty() {
            self.gain(self.att + 10.0, self.reference)?;
            // with that, the noise is 10 dB higher, too. And what one look misses isn't the analyzer's yet
            let (mut there, mut noise) = (vec![f64::MIN; doubt.len()], f64::MIN);
            for _ in 0..2 {
                let (again, _, shift) = look(self)?;
                noise = noise.max(part_of(&again.levels, 0.5) + CLEAR);
                doubt.iter().zip(&mut there).for_each(|(i, l)| *l = l.max(least(&again, self.around((i + 2) as f64 * f + shift, reach))));
                if doubt.iter().zip(&there).all(|(i, l)| *l >= multiples[*i].dbm - 5.0) {
                    break;
                }
            }
            for (i, there) in doubt.into_iter().zip(there) {
                let t = &mut multiples[i];
                if there < t.dbm - 5.0 {
                    (t.own, t.dbm) = (Some(true), there);
                } else {
                    t.own = (there > noise).then_some(false);
                }
            }
            self.gain(self.att - 10.0, self.reference)?;
        }
        let mut others: Vec<Tone> = found.into_iter().filter(|t| !multiples.iter().any(|m| (m.f - t.f).abs() < reach)).collect();
        if !others.is_empty() {
            let (_, again, _) = look(self)?;
            others.retain(|t| again.iter().any(|a| (a.f - t.f).abs() < 3.0 * self.step()));
        }
        (self.f, self.off) = (f, off);
        Ok((Wide { all: picture, low: None, found: vec![] }, multiples, others))
    }

    fn run(&mut self) -> Result<Value, Stop> {
        self.find()?;
        let least = self.limits.floor.max(ATT);
        let count = ((self.max / self.f) as usize).clamp(1, MULTIPLES) - 1;
        self.all = if self.radio.packets { if self.radio.air { 12.0 } else { 15.0 } } else { 8.0 + if self.radio.air { 0.0 } else { 1.6 * count as f64 + 6.5 } };
        self.since = Instant::now();
        self.task.done(0.0);
        self.gain(attenuator(self.power, least), top_line(self.power, attenuator(self.power, least)))?;
        let mut pictures = json!({});
        let (mut multiples, mut others, mut end) = (vec![], vec![], None);
        let next_to = self.near()?;
        // now that the level is known, the attenuator can be right
        self.gain(attenuator(self.power, least), top_line(self.power, attenuator(self.power, least)))?;
        let shape = self.zoom()?;
        pictures["signal"] = shape.signal.json();
        pictures["close"] = shape.close.json();
        let doubt = self.off;
        if !self.radio.air {
            let mut wide;
            if self.radio.packets {
                (wide, multiples, others) = self.rest_packets()?;
            } else {
                let at_end;
                (wide, multiples, others, at_end) = self.rest_held()?;
                end = Some(tenths(at_end));
            }
            let mut known = vec![(self.f, self.power)];
            known.extend(multiples.iter().chain(if self.radio.packets { &[][..] } else { &others[..] }).filter(|t| t.seen).map(|t| (t.f, t.dbm)));
            straighten(&mut wide.all, &known, EDGE * if self.radio.packets { 0.7 * self.max } else { self.max / 3.0 });
            pictures["all"] = wide.all.json();
            if let Some(low) = &mut wide.low {
                straighten(low, &known, EDGE * LOW.span);
                pictures["low"] = low.json();
            }
            // the same one can be in several views. The closest look is the best
            let mut all = shape.others;
            for t in next_to.into_iter().chain(others) {
                if t.multiple.is_some() {
                    if !multiples.iter().any(|m| m.multiple == t.multiple) {
                        multiples.push(t);
                    }
                } else if !all.iter().any(|a: &Tone| (a.f - t.f).abs() < 1e6 + 0.005 * t.f) {
                    all.push(t);
                }
            }
            others = all;
            if !self.radio.packets {
                self.without(&mut others.iter_mut().collect::<Vec<_>>())?;
            }
        }
        let list = |all: &[Tone]| all.iter().map(Tone::json).collect::<Vec<_>>();
        Ok(json!({"f": self.f.round(), "doubt": doubt.round(), "dbm": tenths(self.power), "end": end, "att": self.att,
                  "from": shape.from.round(), "to": shape.to.round(), "rbw": shape.signal.rbw, "narrow": shape.narrow,
                  "multiples": list(&multiples), "others": list(&others), "max": self.max, "pictures": pictures}))
    }
}

/// How to begin: everything on the screen, one sweep at a time, and the generator off.
fn begin(s: &mut Settings, max: f64, att: f64, reference: f64, trial: bool) {
    (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, reference);
    (s.center, s.span, s.span_mode) = (max / 2.0, max, "linear");
    (s.att, s.att_auto, s.rbw_auto, s.vbw_auto, s.sweep_auto) = (att, false, true, true, true);
    (s.detector, s.trigger, s.cal) = ("posi", "single", trial);
    s.generator = s.generator.map(|(level, _)| (level, false));
}

/// Get the analyzer ready before someone connects a transmitter. From then on, the input protection watches the live picture. So that
/// has to be a quick one, and it mustn't miss or change anything. Without a frequency, it shows all of them.
pub fn set_up(sa: &mut R3361, att: f64, reference: f64, freq: Option<f64>) -> Res<()> {
    let now = Setup::read(sa)?;
    now.changed(|s| {
        begin(s, max_hz(&now.main.model), att, reference, false);
        (s.detector, s.trigger) = ("normal", "free run");
        if let Some(f) = freq {
            (s.center, s.span) = (f, 2e6);
        }
    }).apply(sa, TX_FLOOR, false)?;
    let is = sa.num("AT?")?;
    if is < att { Err(format!("the analyzer's attenuator is at {is} dB, not {att}. Don't connect the transmitter")) } else { Ok(()) }
}

fn ready<T>(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, radio: &Radio, node: Option<&mut Node>, work: impl FnOnce(&mut Check) -> Result<T, Stop>) -> Res<Option<T>> {
    limits.with_settings_back(sa, left, |sa, before| {
        if !radio.trial && limits.floor < TX_FLOOR {
            return Err(Stop::Refused("transmitter mode is off, so the input isn't protected. Set up the analyzer first".into()));
        }
        if radio.trial {
            limits.look_first(sa, before)?;
        }
        let max = max_hz(&before.main.model);
        let att = attenuator(radio.most, limits.floor.max(ATT));
        let reference = top_line(radio.most, att);
        before.changed(|s| begin(s, max, att, reference, radio.trial)).apply(sa, limits.floor, false)?;
        let view = View::new(max / 2.0, max, 0.0); // that's where it is now
        let mut c = Check { sa, limits, task, radio, node, feeds: true, due: Instant::now(), max, view, range: (0.0, max), att, reference, dbdiv: 10.0, f: 0.0, off: 0.0, power: f64::MIN, width: 0.0, all: 1.0, since: Instant::now(), caught: 0.0 };
        c.careful()?;
        work(&mut c)
    })
}

/// Check a transmitter. A node does that with all the power that it may have.
pub fn measure(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, radio: &Radio, node: Option<&mut Node>) -> Res<Option<Value>> {
    ready(sa, limits, task, left, radio, node, |c| c.run())
}

/// How wide is an FM radio's signal while someone talks? In the pauses there's only the carrier, and it has most of the power. So this
/// is about how far the highest levels reach until they are 26 dB below it. `f` and `dbm`: where it is and how strong, from the check.
pub fn talk(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, radio: &Radio, f: f64, dbm: f64) -> Res<Option<Value>> {
    ready(sa, limits, task, left, radio, None, |c| {
        const SWEEPS: usize = 12;
        (c.f, c.off, c.power, c.width) = (f, 5e3, dbm, 10e3);
        c.gain(c.att, top_line(dbm, c.att))?;
        c.task.say("talk");
        // slow sweeps, to catch loud syllables everywhere
        c.show(View { sweep: Some(0.8), ..View::new(f, 60e3, 1e3) })?;
        let (mut on, mut held) = (vec![], Held { before: false, waits: None });
        let since = Instant::now();
        while on.len() < SWEEPS {
            let levels = c.sweep()?;
            let there = c.there(&levels);
            if !there && since.elapsed().as_secs_f64() > c.radio.patience {
                return Err(c.gone());
            }
            on.extend(held.next(there.then_some(levels)));
            c.task.done((on.len() as f64 / SWEEPS as f64).min(0.98));
        }
        let hold = highest(&on);
        let (from, to) = edges(&hold, top_of(&hold, (0, POINTS - 1)), 26.0);
        Ok(json!({"from": c.at(from).round(), "to": c.at(to).round(), "rbw": 1e3, "picture": c.picture(hold).json()}))
    })
}

const EXTENSION: &str = ".json";

/// The PDF of a check has the name of its file.
fn as_pdf(name: &str) -> String {
    format!("{}.pdf", name.trim_end_matches(EXTENSION))
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut n) = (Vec::with_capacity(text.len() / 4 * 3), 0_u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        (bits, n) = (bits << 6 | u32::from(six), n + 6);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n & 0xff) as u8);
        }
    }
    Some(out)
}

/// The results so far, a file for each.
pub struct Reports {
    pub store: Store,
    /// The file of the last one.
    last: Option<String>,
}

impl Reports {
    pub fn new(folder: PathBuf) -> Self {
        Self { store: Store::new(folder, "transmitter", EXTENSION), last: None }
    }

    /// `notes`: what someone has told about the radio, and the name for this.
    pub fn save(&mut self, notes: &Value, result: &Value, model: &str, now: f64) -> Res<String> {
        let all = json!({"format": FORMAT, "version": env!("CARGO_PKG_VERSION"), "model": model, "at": now, "notes": notes, "result": result, "talk": null, "series": {}});
        let name = self.store.keep(notes["name"].as_str().unwrap_or(""), all.to_string().as_bytes())?;
        self.last = Some(name.clone());
        Ok(name)
    }

    pub fn read(&self, name: &str) -> Option<Value> {
        let all: Value = serde_json::from_slice(&std::fs::read(self.store.path(name).ok()?).ok()?).ok()?;
        (all["format"] == FORMAT && all["result"]["f"].is_number()).then_some(all)
    }

    /// What was measured while someone talked.
    pub fn add(&mut self, name: &str, talk: Value) -> Res<()> {
        self.last = Some(name.into());
        self.change(name, |all| all["talk"] = talk)
    }

    /// A part of the series, see `Part`.
    pub fn more(&mut self, name: &str, part: &str, mut v: Value, now: f64) -> Res<()> {
        v["at"] = json!(now);
        self.last = Some(name.into());
        self.change(name, |all| all["series"][part] = v)
    }

    /// Someone has told more about the radio, or something else.
    pub fn note(&mut self, name: &str, more: &Map<String, Value>) -> Res<()> {
        self.change(name, |all| if let Value::Object(notes) = &mut all["notes"] { notes.extend(more.clone()) })
    }

    fn change(&mut self, name: &str, change: impl FnOnce(&mut Value)) -> Res<()> {
        let mut all = self.read(name).ok_or("that file can't be read")?;
        change(&mut all);
        self.store.write(name, all.to_string().as_bytes(), true)?;
        self.forget_pdf(name);
        Ok(())
    }

    /// Its report as a PDF, in Base64. The page makes that, and it's kept next to the file of the check until something about it changes.
    pub fn keep_pdf(&self, name: &str, base64: &str) -> Res<String> {
        self.store.path(name)?;
        let data = from_base64(base64).filter(|d| d.starts_with(b"%PDF-")).ok_or("that isn't a PDF")?;
        let pdf = as_pdf(name);
        self.store.write(&pdf, &data, true).map(|()| pdf)
    }

    /// Where a PDF is. Like with the other files, a request can't reach anything else with that.
    pub fn pdf(&self, pdf: &str) -> Option<PathBuf> {
        self.store.path(&format!("{}{EXTENSION}", pdf.strip_suffix(".pdf")?)).ok()?;
        Some(self.store.folder.join(pdf)).filter(|p| p.is_file())
    }

    fn forget_pdf(&self, name: &str) {
        let _ = std::fs::remove_file(self.store.folder.join(as_pdf(name))); // mostly there's none
    }

    pub fn delete(&mut self, name: &str) -> Res<()> {
        self.store.delete(name)?;
        self.forget_pdf(name);
        Ok(())
    }

    pub fn rename(&mut self, name: &str, to: &str) -> Res<String> {
        let new = self.store.rename(name, to)?;
        if new != name {
            self.forget_pdf(name);
        }
        if self.last.as_deref() == Some(name) {
            self.last = Some(new.clone());
        }
        Ok(new)
    }

    /// All of them, the newest first. Of their pictures, only the wide ones: whether one passes can depend on these.
    pub fn json(&self) -> Value {
        let mut all: Vec<Value> = self.store.names().iter().filter_map(|n| {
            let mut one = self.read(n)?;
            one["name"] = json!(n);
            one["pdf"] = json!(self.pdf(&as_pdf(n)).is_some());
            if let Value::Object(m) = &mut one["result"]["pictures"] {
                m.retain(|k, _| k == "all" || k == "low");
            }
            if let Value::Object(m) = &mut one["talk"] {
                m.remove("picture");
            }
            Some(one)
        }).collect();
        all.sort_by(|a, b| b["at"].as_f64().partial_cmp(&a["at"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        json!({"folder": self.store.folder.display().to_string(), "last": self.last, "list": all})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};
    use crate::store::tests::Folder;
    use std::sync::{Arc, Mutex};

    /// What's on the air right now, as (frequency, level at INPUT). It hears what someone at the radio is told to do.
    type OnAir = Box<dyn FnMut(&Air, &str) -> Vec<(f64, f64)> + Send>;

    /// How much too far right a signal is on the screen, and how much too long the scale is, as shares of the span. These are the real
    /// one's errors in the views that the check uses, and a fifth more.
    fn off_scale(span: f64, sweep: f64) -> (f64, f64) {
        match (span, sweep >= 0.1) {
            (500e6.., _) => (0.008, 0.001),
            (15e6.., true) => (-0.002, -0.004),
            (15e6.., false) => (0.004, 0.004),
            (2.5e6.., true) => (0.002, 0.013),
            (2.5e6.., false) => (0.015, 0.001),
            (700e3.., true) => (0.0, 0.001),
            (700e3.., false) => (-0.009, 0.004),
            (100e3.., _) => (-0.003, -0.009),
            (30e3.., _) => (0.0, -0.013),
            (_, true) => (-0.005, 0.002),
            (_, false) => (0.007, -0.007),
        }
    }

    /// What the analyzer sees of that. Frequencies are off as far as the real one's can be, and it makes the 2nd multiple of a strong
    /// signal by itself: more of it than it should, and `bad` tells how much. `off`: how much too far right everything is.
    fn trace(a: &Air, all: &[(f64, f64)], bad: f64, off: f64) -> Vec<f64> {
        let (rbw, att) = (a.of("RB"), a.of("AT"));
        let (shift, stretch) = off_scale(a.of("SP"), a.of("SW"));
        let half = a.of("SP") / (POINTS - 1) as f64 / 2.0;
        let own: Vec<(f64, f64)> = all.iter().map(|(f, dbm)| (2.0 * f, 2.0 * dbm - att + 30.0 - bad)).collect();
        (0..POINTS).map(|i| {
            let f = (a.of("CF") - off + (i as f64 / (POINTS - 1) as f64 - 0.5 - shift) / (1.0 + stretch) * a.of("SP")).abs();
            let noise = a.noise(i) + 10.0 * (rbw / 30e3).log10() - if a.of("VB") < rbw { 6.0 } else { 0.0 };
            let of = |(at, dbm): &(f64, f64)| dbm - skirt(((f - at).abs() - half).max(0.0), rbw);
            all.iter().chain(&own).map(of).fold(of(&(0.0, att)).max(noise), f64::max)
        }).collect()
    }

    pub(super) struct Setting {
        pub sa: R3361,
        pub air: Arc<Mutex<Air>>,
        pub task: Arc<Task>,
        /// Everything that someone was told, in this order.
        pub told: Arc<Mutex<Vec<String>>>,
    }

    impl Setting {
        pub fn new(bad: f64, mut on_air: OnAir) -> Self {
            let (task, told) = (Arc::new(Task::default()), Arc::new(Mutex::new(vec![])));
            let (hears, notes) = (task.clone(), told.clone());
            let (sa, air) = analyzer(10.0, move |a| {
                let note = hears.json()["note"].as_str().unwrap_or("").to_string();
                let mut told: std::sync::MutexGuard<Vec<String>> = lock(&notes);
                if told.last() != Some(&note) {
                    told.push(note.clone());
                }
                trace(a, &on_air(a, &note), bad, a.tuned.1)
            });
            lock(&air).model = "R3361A";
            Self { sa, air, task, told }
        }

        pub fn run<T>(&mut self, floor: f64, f: impl FnOnce(&mut R3361, &Limits, &Task, &mut Option<Setup>) -> Res<Option<T>>) -> Res<Option<T>> {
            let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
            let (task, mut left) = (self.task.clone(), None);
            let before = lock(&self.air).set.clone();
            task.begin("transmitter", (0, 0));
            let res = f(&mut self.sa, &Limits { floor, judge: &judge, cancelled: &|| task.cancelled() }, &task, &mut left);
            task.end(&res);
            let now = lock(&self.air).set.clone();
            if res.is_ok() {
                assert!(left.is_none() && ["CF", "SP", "RE", "DD", "RB", "VB", "CL", "TM"].iter().all(|k| before[*k] == now[*k]), "the settings are back");
            }
            res
        }

        fn check(&mut self, notes: Value) -> Res<Option<Value>> {
            self.check_for(3.0, notes)
        }

        fn check_for(&mut self, patience: f64, notes: Value) -> Res<Option<Value>> {
            let radio = Radio { patience, ..Radio::new(&notes)? };
            self.run(if radio.trial { 10.0 } else { TX_FLOOR }, |sa, limits, task, left| measure(sa, limits, task, left, &radio, None))
        }
    }

    pub(super) fn near(v: &Value, want: f64, by: f64) {
        let v = v.as_f64().unwrap_or(f64::NAN);
        assert!((v - want).abs() <= by, "{v} instead of {want}");
    }

    fn holds(note: &str) -> bool {
        ["press", "hold", "again"].contains(&note)
    }

    #[test]
    fn a_handheld() {
        // a bit low, with a real 2nd multiple, and something 13 MHz above. The FM station stays without it
        const F: f64 = 146_519_880.0;
        let mut s = Setting::new(65.0, Box::new(|_, note| {
            let mut all = vec![(98.5e6, -38.0)];
            if holds(note) { all.extend([(F, 7.0), (2.0 * F, -43.0), (F + 13e6, -45.0)]); }
            all
        }));
        let r = s.check(json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap().unwrap();
        near(&r["f"], F, r["doubt"].as_f64().unwrap());
        near(&r["doubt"], 413.0, 10.0);
        near(&r["dbm"], 7.0, 0.5);
        near(&r["end"], 7.0, 0.5);
        assert_eq!((&r["narrow"], &r["att"]), (&json!(true), &json!(40.0)));
        let m = r["multiples"].as_array().unwrap();
        assert_eq!(m.iter().map(|t| t["n"].as_u64().unwrap()).collect::<Vec<_>>(), [2, 3, 4, 5]);
        near(&m[0]["dbm"], -43.0, 1.0);
        near(&m[0]["f"], 2.0 * F, 1e4);
        assert!(m[0]["seen"] == true && m[0]["own"] != true && m[1..].iter().all(|t| t["seen"] == false && t["dbm"].as_f64().unwrap() < -55.0), "{m:?}");
        let mut o: Vec<&Value> = r["others"].as_array().unwrap().iter().collect();
        o.sort_by(|a, b| a["f"].as_f64().partial_cmp(&b["f"].as_f64()).unwrap());
        assert_eq!(o.iter().map(|t| &t["off"]).collect::<Vec<_>>(), [&json!(true), &json!(false)], "{o:?}");
        near(&o[0]["f"], 98.5e6, 1e5);
        near(&o[1]["f"], F + 13e6, 1e5);
        near(&o[1]["dbm"], -45.0, 1.0);
        // in the wide picture, everything is where it belongs
        let all: Vec<f64> = r["pictures"]["all"]["levels"].as_array().unwrap().iter().map(|l| l.as_f64().unwrap()).collect();
        for f in [F, 2.0 * F, 98.5e6] {
            let i = (f / 2.6e9 * 700.0_f64).round() as usize;
            let top = all[i - 1..=i + 1].iter().copied().fold(f64::MIN, f64::max);
            assert!(top > all[i - 3] + 15.0 && top > all[i + 3] + 15.0, "{f}: {:?}", &all[i - 5..i + 6]);
        }
        assert_eq!(*lock(&s.told), ["press", "hold", "release", "after"]);
    }

    #[test]
    fn a_shortwave_radio() {
        // in the widest picture, all of this is in the same place
        const F: f64 = 7.2e6;
        let mut s = Setting::new(65.0, Box::new(|_, note| if holds(note) { vec![(F, 8.0), (2.0 * F, -36.0), (3.0 * F, -42.0), (7.0 * F, -44.0), (33e6, -40.0)] } else { vec![] }));
        let r = s.check(json!({"tx_dbm": 50.0, "ext_db": 40.0, "freq": 7.2e6})).unwrap().unwrap();
        near(&r["f"], F, r["doubt"].as_f64().unwrap());
        near(&r["dbm"], 8.0, 0.5);
        near(&r["end"], 8.0, 0.5);
        let mut m: Vec<(u64, f64)> = r["multiples"].as_array().unwrap().iter().filter(|t| t["seen"] == true).map(|t| (t["n"].as_u64().unwrap(), t["dbm"].as_f64().unwrap())).collect();
        m.sort_by_key(|m| m.0);
        assert_eq!(m.iter().map(|m| m.0).collect::<Vec<_>>(), [2, 3, 7], "{m:?}");
        assert!(m.iter().zip([-36.0, -42.0, -44.0]).all(|(m, want)| (m.1 - want).abs() < 1.0), "{m:?}");
        assert_eq!(r["others"].as_array().unwrap().len(), 1, "{}", r["others"]);
        near(&r["others"][0]["f"], 33e6, 5e4);
        let low = &r["pictures"]["low"];
        assert_eq!((&low["start"], &low["stop"]), (&json!(0.0), &json!(62e6)));
        for (f, dbm) in [(F, 8.0), (2.0 * F, -36.0), (33e6, -40.0)] {
            let i = (f / 62e6 * 700.0_f64).round() as usize;
            near(&json!((i - 1..=i + 1).map(|i| low["levels"][i].as_f64().unwrap()).fold(f64::MIN, f64::max)), dbm, 1.0);
        }
        assert!(r["pictures"]["all"].is_object() && *lock(&s.told) == ["press", "hold", "release", "after"]);
    }

    #[test]
    fn multiples_that_the_analyzer_makes() {
        // its 2nd is 59.5 dB down, and with 10 dB more attenuation 69.5
        let mut s = Setting::new(56.5, Box::new(|_, note| if holds(note) { vec![(146e6, 7.0)] } else { vec![] }));
        let r = s.check(json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap().unwrap();
        let second = &r["multiples"][0];
        assert_eq!((&second["own"], &second["seen"]), (&json!(true), &json!(true)));
        near(&second["dbm"], -62.5, 2.0);
        assert!(r["others"].as_array().unwrap().is_empty() && !lock(&s.told).contains(&"release".to_string()), "nothing to tell apart without the radio");
    }

    #[test]
    fn packets() {
        // chirps: every sweep meets them somewhere else. In every third one there's only a click, because a packet ends there. A narrow
        // filter shows less of that
        const F: f64 = 906.875e6;
        let mut s = Setting::new(65.0, Box::new(|a, note| {
            assert!(!holds(note), "nobody can hold its key");
            let click = -8.0 + 20.0 * (a.of("RB") / 300e3).log10();
            if a.sweeps % 3 == 0 {
                let at = a.of("CF") + (0.07 * a.sweeps as f64 % 0.9 - 0.45) * a.of("SP");
                // right at the signal's place, it would count as a packet
                return vec![(if (at - F).abs() < 0.03 * a.of("SP") { at + 0.06 * a.of("SP") } else { at }, click)];
            }
            let place = |k: usize| ((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
            // of the sweeps with a packet in them, two out of three miss a part of the 2nd multiple
            let second = if (a.sweeps - a.sweeps / 3) % 3 == 0 { -46.0 } else { -56.0 };
            (0..50).map(|k| F + 250e3 * place(k)).flat_map(|f| [(f, 2.0), (2.0 * f, second)]).collect()
        }));
        let r = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true})).unwrap().unwrap();
        near(&r["f"], F, r["doubt"].as_f64().unwrap());
        near(&json!(r["to"].as_f64().unwrap() - r["from"].as_f64().unwrap()), 250e3, 15e3);
        assert_eq!((&r["narrow"], &r["end"]), (&json!(false), &Value::Null));
        let m = r["multiples"].as_array().unwrap();
        assert!(m.len() == 1 && m[0]["seen"] == true && r["others"].as_array().unwrap().is_empty(), "{m:?} {}", r["others"]);
        near(&m[0]["f"], 2.0 * F, 2.0 * r["doubt"].as_f64().unwrap());
        near(&m[0]["dbm"], -46.0, 1.0);
        assert_eq!(*lock(&s.told), ["send", "next"]);
    }

    #[test]
    fn packets_shorter_than_a_sweep_over_the_signal() {
        // 41 ms long. From close up, a sweep needs 100 ms from one edge to the other, so it never shows both of them
        const F: f64 = 916.4e6;
        for seed in [0, 1, 2] {
            let mut s = Setting::new(65.0, Box::new(move |a, _| {
                let any = |k: usize, by: usize| ((a.sweeps * by + k * 104_729 + seed * 331) % 1000) as f64 / 1000.0;
                let shown = 0.041 / a.of("SW") * a.of("SP");
                let from = F - 125e3 - shown + any(0, 5077) * (250e3 + shown);
                (0..80).map(|k| F + 250e3 * (any(k, 7919) - 0.5)).filter(|f| (from..from + shown).contains(f)).map(|f| (f, 2.0)).collect()
            }));
            let r = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true, "freq": F})).unwrap().unwrap();
            let doubt = r["doubt"].as_f64().unwrap();
            near(&r["f"], F, doubt);
            assert!(doubt < 30e3, "{seed}: {doubt}");
            near(&json!(r["to"].as_f64().unwrap() - r["from"].as_f64().unwrap()), 250e3, 20e3);
        }
    }

    #[test]
    fn packets_that_begin_too_late() {
        // some sweeps show only the 2nd multiple, because the packet begins when they are past the signal. The first three do
        const F: f64 = 906.875e6;
        for (told, planned) in [(None, true), (Some(F), true), (None, false)] {
            let less = if planned { 0.0 } else { 25.0 };
            let mut s = Setting::new(65.0, Box::new(move |a, note| {
                let place = |k: usize| ((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
                let late = a.of("SP") > 1e9 && (note == "send" && a.sweeps < 4 || a.sweeps % 4 == 0);
                (0..50).map(|k| F + 250e3 * place(k)).flat_map(|f| [(f, if late { -120.0 } else { 2.0 - less }), (2.0 * f, -36.0 - less / 3.0)]).collect()
            }));
            let r = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true, "freq": told})).unwrap().unwrap();
            near(&r["f"], F, r["doubt"].as_f64().unwrap());
            near(&r["dbm"], 2.0 - less, 1.0);
            assert_eq!(r["multiples"][0]["seen"], true, "{told:?} {planned}");
        }
    }

    #[test]
    fn packets_with_clicks_in_the_same_place() {
        // twice in every new view, in about the same place. That's no signal, but the one at 880 MHz is
        const F: f64 = 910.525e6;
        let (mut view, mut n) = ((0.0, 0.0), 0);
        let mut s = Setting::new(65.0, Box::new(move |a, _| {
            let now = (a.of("CF"), a.of("SP"));
            n = if now == view { n + 1 } else { 1 };
            view = now;
            let place = |k: usize| ((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
            let mut all: Vec<_> = (0..50).map(|k| (F + 62.5e3 * place(k), 2.0)).chain([(880e6, -35.0)]).collect();
            if n < 3 { all.push((F + if now.1 > 1e9 { 0.31 * now.1 } else { 0.1 * now.1 } + 0.0005 * n as f64 * now.1, -30.0)); }
            all
        }));
        let r = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true})).unwrap().unwrap();
        near(&r["f"], F, r["doubt"].as_f64().unwrap());
        assert_eq!(r["others"].as_array().unwrap().len(), 1, "{}", r["others"]);
        near(&r["others"][0]["f"], 880e6, 3e6);
        assert_eq!(r["multiples"][0]["seen"], false);
    }

    #[test]
    fn packets_between_two_points() {
        // in the widest view, they can show up at both of them. Then it's a hill with several points of the same level
        for part in [0.0, 0.25, 0.45, 0.5, 0.55, 0.75] {
            let f = (246.0 + part) * 2.6e9 / 700.0;
            let mut s = Setting::new(65.0, Box::new(move |a, _| {
                let place = |k: usize| ((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
                (0..50).map(|k| (f + 250e3 * place(k), 2.0)).collect()
            }));
            let r = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true, "freq": f})).unwrap().unwrap();
            near(&r["f"], f, r["doubt"].as_f64().unwrap());
            assert!(r["others"].as_array().unwrap().is_empty(), "{part}: {}", r["others"]);
        }
    }

    #[test]
    fn before_it_gets_connected() {
        // sweeps of 18 s, a detector that misses narrow signals, and the generator is on
        let mut s = Setting::new(65.0, Box::new(|_, _| vec![]));
        s.sa.cmd("CF1300MZ SP2600MZ RB30KZ VB10KZ AS DTS SI TGL-10DB CLN").unwrap();
        assert!(lock(&s.air).of("SW") > 18.0);
        set_up(&mut s.sa, 40.0, 20.0, None).unwrap();
        let is = |k: &str| lock(&s.air).of(k);
        assert_eq!(["AT", "RE", "CF", "SP", "TM", "DM", "TG", "CL"].map(is), [40.0, 20.0, 1.3e9, 2.6e9, 0.0, 0.0, 0.0, 0.0]);
        let sent = lock(&s.air).sent.join(" ");
        assert!(["BA", "VA", "AS"].iter().all(|c| sent.split(' ').any(|s| s == *c)), "{sent}");
        set_up(&mut s.sa, 40.0, 20.0, Some(146.52e6)).unwrap();
        assert_eq!(["CF", "SP"].map(|k| lock(&s.air).of(k)), [146.52e6, 2e6]);
        // if the attenuator doesn't do what it should, nothing may be connected
        lock(&s.air).stuck = Some(10.0);
        assert!(set_up(&mut s.sa, 40.0, 20.0, None).unwrap_err().contains("Don't connect"));
    }

    #[test]
    fn someone_lets_go_too_early() {
        // anywhere on the way to the last close look. When the key changes in the middle of a sweep, there's a spike in it
        let tries: Vec<_> = (3..=15).map(|last| std::thread::spawn(move || {
            let (mut on, mut pause) = (0, 0);
            let mut s = Setting::new(65.0, Box::new(move |a, note| {
                on += usize::from(holds(note));
                pause += usize::from(note == "again");
                if !holds(note) || on > last && pause <= 5 { return vec![]; }
                let mut all = vec![(446e6, 6.0), (892e6, -44.0)];
                if on == last || note == "again" { all.push((a.of("CF") + 0.3 * a.of("SP"), -20.0)); }
                all
            }));
            let r = s.check(json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap().unwrap();
            near(&r["f"], 446e6, r["doubt"].as_f64().unwrap());
            near(&r["multiples"][0]["dbm"], -44.0, 1.0);
            let told = lock(&s.told).clone();
            assert!(told.ends_with(&["again", "hold"].map(String::from)) && !told.contains(&"release".into()), "{last}: nothing else to look into: {told:?}");
            assert!(r["others"].as_array().unwrap().is_empty(), "{last}: {}", r["others"]);
            for k in ["close", "signal"] {
                let far = r["pictures"][k]["levels"].as_array().unwrap()[555..].iter().map(|l| l.as_f64().unwrap()).fold(f64::MIN, f64::max);
                assert!(far < -40.0, "{last}: a spike of {far} dBm in \"{k}\"");
            }
        })).collect();
        let bad = tries.into_iter().map(std::thread::JoinHandle::join).filter(Result::is_err).count();
        assert_eq!(bad, 0);
    }

    #[test]
    fn through_the_air() {
        // a strong station is there all the time, and the radio's multiples don't matter
        let mut s = Setting::new(65.0, Box::new(|_, note| {
            let mut all = vec![(98.5e6, -14.0), (770e6, -30.0)];
            if holds(note) { all.extend([(446.1e6, -20.0), (892.2e6, -50.0)]); }
            all
        }));
        let r = s.check(json!({"air": true, "freq": 446.1e6})).unwrap().unwrap();
        near(&r["f"], 446.1e6, r["doubt"].as_f64().unwrap());
        assert!(r["multiples"] == json!([]) && r["others"] == json!([]) && r["pictures"]["all"].is_null() && r["pictures"]["close"].is_object());
        assert_eq!(lock(&s.told)[..3], ["quiet", "press", "hold"]);
    }

    #[test]
    fn a_trial_without_a_radio() {
        // it needs no transmitter mode, and leaves nothing on
        let mut s = Setting::new(65.0, Box::new(|a, note| {
            assert!(!holds(note));
            if a.of("CL") == 1.0 { vec![(30e6, -20.0), (90e6, -61.0)] } else { vec![] }
        }));
        let r = s.check(json!({"trial": true, "tx_dbm": -20.0, "ext_db": 0.0, "freq": 30e6})).unwrap().unwrap();
        near(&r["f"], 30e6, r["doubt"].as_f64().unwrap());
        near(&r["doubt"], 180.0, 10.0);
        near(&r["dbm"], -20.0, 0.5);
        near(&r["multiples"][1]["dbm"], -61.0, 1.0);
        assert_eq!((&r["att"], lock(&s.told).contains(&"trial".to_string())), (&json!(10.0), true));
    }

    #[test]
    fn what_goes_wrong() {
        // nothing comes in
        let mut s = Setting::new(65.0, Box::new(|_, _| vec![]));
        let plan = json!({"tx_dbm": 37.0, "ext_db": 30.0});
        assert!(s.check_for(0.3, plan.clone()).unwrap_err().contains("no signal has come in"));
        // the input isn't protected
        let radio = Radio::new(&plan).unwrap();
        let sent = lock(&s.air).sent.len();
        assert!(s.run(10.0, |sa, limits, task, left| measure(sa, limits, task, left, &radio, None)).unwrap_err().contains("transmitter mode is off"));
        assert!(!lock(&s.air).sent[sent..].iter().any(|c| c.contains("AT")), "it changed nothing");
        // more than there should be
        let mut s = Setting::new(65.0, Box::new(|_, note| if holds(note) { vec![(146e6, 22.0)] } else { vec![] }));
        assert!(s.check(plan.clone()).unwrap_err().contains("Stop transmitting now"));
        assert_eq!(lock(&s.air).of("AT"), 50.0);
        // the key stays up
        let mut on = 0;
        let mut s = Setting::new(65.0, Box::new(move |_, note| { on += usize::from(holds(note)); if holds(note) && on < 9 { vec![(146e6, 7.0)] } else { vec![] } }));
        assert!(s.check(plan.clone()).unwrap_err().contains("the signal is gone"));
        // someone stops it
        let mut s = Setting::new(65.0, Box::new(|_, note| if holds(note) { vec![(146e6, 7.0)] } else { vec![] }));
        let task = s.task.clone();
        lock(&s.air).on_sweep = Box::new(move |n| if n == 10 { task.stop() });
        assert_eq!(s.check(plan), Ok(None));
    }

    #[test]
    fn something_weak() {
        // when it's 40 dB weaker than it should be, something is wrong with the attenuator or the plugs
        let weak = |f: f64, dbm: f64, notes: Value| Setting::new(65.0, Box::new(move |_, note| if holds(note) { vec![(f, dbm)] } else { vec![] })).check(notes);
        for freq in [json!(915e6), json!(null)] {
            let e = weak(914.984e6, -45.0, json!({"tx_dbm": 15.0, "ext_db": 20.0, "freq": freq})).unwrap_err();
            assert!(e.contains(if freq.is_null() { "a weak signal around 9" } else { "a weak signal at 914.9" }) && e.contains("-45 dBm at INPUT") && e.contains("40 dB less"), "{freq}: {e}");
        }
        // packets, too
        let mut s = Setting::new(65.0, Box::new(|a, _| if a.sweeps % 6 < 2 { vec![(906.875e6, -50.0)] } else { vec![] }));
        let e = s.check(json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true, "freq": 906.875e6})).unwrap_err();
        assert!(e.contains("at 906.8") && e.contains("52 dB less"), "{e}");
        // if it only comes late, that isn't weak
        let mut n = 0;
        let mut s = Setting::new(65.0, Box::new(move |a, note| {
            n += usize::from(a.of("SP") < 100e6);
            if holds(note) && (n > 1 || note != "press") { vec![(146e6, -3.0)] } else { vec![] }
        }));
        near(&s.check(json!({"tx_dbm": 37.0, "ext_db": 40.0, "freq": 146e6})).unwrap().unwrap()["dbm"], -3.0, 0.5);
    }

    #[test]
    fn what_a_radio_can_be() {
        let of = |v: Value| Radio::new(&v);
        assert_eq!(of(json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap().most, 7.0);
        assert!(of(json!({"tx_dbm": 37.0, "ext_db": 10.0})).unwrap_err().contains("27 dBm"));
        assert!(of(json!({"tx_dbm": 37.0})).is_err() && of(json!({"tx_dbm": 50.0, "ext_db": 29.0})).is_err() && of(json!({"tx_dbm": 50.0, "ext_db": 30.0})).is_ok());
        let trial = of(json!({"trial": true, "packets": true, "air": true})).unwrap();
        assert_eq!((trial.packets, trial.air, trial.freq, trial.most), (false, false, Some(TEST_HZ), TEST_DBM));
        assert!(of(json!({"air": true, "packets": true, "freq": 906e6})).unwrap().packets);
    }

    #[test]
    fn talking() {
        // 1 kHz tones: loud ones and quiet ones, and pauses. These are the strengths of the lines on both sides, for 4 kHz up and down.
        // The key goes down in the middle of a sweep, and that leaves a spike in it
        const LOUD: [f64; 7] = [-8.0, -23.6, -8.8, -7.3, -11.0, -17.6, -26.2];
        let mut spike = Some((146.54e6, -20.0));
        let mut s = Setting::new(65.0, Box::new(move |a, note| {
            if note != "talk" { return vec![]; }
            match a.sweeps % 3 {
                0 => vec![(146.52e6, 7.0)],
                _ => LOUD.iter().enumerate().flat_map(|(n, db)| [-1.0, 1.0].map(|side| (146.52e6 + side * n as f64 * 1e3, 7.0 + db - if n == 0 { 3.0 } else { 0.0 }))).chain(spike.take()).collect(),
            }
        }));
        let radio = Radio::new(&json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap();
        let t = s.run(TX_FLOOR, |sa, limits, task, left| talk(sa, limits, task, left, &radio, 146.52e6, 7.0)).unwrap().unwrap();
        near(&json!((t["from"].as_f64().unwrap() + t["to"].as_f64().unwrap()) / 2.0), 146.52e6, 500.0);
        near(&json!(t["to"].as_f64().unwrap() - t["from"].as_f64().unwrap()), 12e3, 1.5e3);
        let levels = t["picture"]["levels"].as_array().unwrap();
        assert_eq!(levels.len(), POINTS);
        assert!(levels[555..].iter().all(|l| l.as_f64().unwrap() < -40.0), "without the spike");
    }

    #[test]
    fn wide_pictures_get_straightened() {
        // three signals, 4 points too low, 6 too high and right. One that nobody knows, and the analyzer's own at 0 Hz
        let picture = |with: &[(usize, f64)]| {
            let mut levels = vec![-60.0; POINTS];
            with.iter().for_each(|(i, l)| levels[*i] = *l);
            Picture { range: (0.0, 700e6), rbw: 100e3, levels }
        };
        let peaks = |p: &Picture| (0..POINTS).filter(|i| p.levels[*i] > -55.0).collect::<Vec<_>>();
        let mut p = picture(&[(2, -14.0), (3, -14.0), (96, 0.0), (306, -40.0), (600, -30.0), (201, -50.0)]);
        straighten(&mut p, &[(600e6, -30.0), (100e6, 0.0), (300e6, -41.0), (450e6, -20.0)], 10e6);
        assert_eq!(peaks(&p), [0, 1, 100, 200, 300, 600]);
        assert_eq!((p.levels.len(), p.levels[100], p.levels[200], p.levels[300]), (POINTS, 0.0, -50.0, -41.0), "with the levels from close up");
        // a shortwave radio's signal isn't taken for the one at 0 Hz
        let mut p = picture(&[(0, -14.0), (3, 5.0)]);
        straighten(&mut p, &[(3e6, 5.0)], 10e6);
        assert_eq!(peaks(&p), [0, 3]);
    }

    #[test]
    fn edges_and_widths() {
        // a flat top from 300 to 400 with gaps, and a far one that doesn't belong to it
        let mut l = vec![-80.0; POINTS];
        for i in (300..=400).filter(|i| i % 7 != 0) { l[i] = -10.0; }
        l[620] = -20.0;
        let (a, b) = edges(&l, top_of(&l, (0, POINTS - 1)), 20.0);
        assert!((299.0..=300.5).contains(&a) && (399.0..=400.5).contains(&b), "{a} {b}");
        let (from, to, narrow) = occupied(&l, (a, b), 4.0);
        assert!(!narrow && (301.0..=303.5).contains(&from) && (396.5..=399.0).contains(&to), "{from} {to}");
        // sweeps that show only a part of it, from here to there
        let look = |from: usize, to: usize| (0..POINTS).map(|i| if (from..=to).contains(&i) { l[i] } else { -80.0 }).collect::<Vec<_>>();
        let on = [(300, 340), (330, 390), (300, 320), (360, 400), (301, 380), (350, 400), (310, 400)].map(|(a, b)| look(a, b));
        let all = |n: usize| { let hold = highest(&on[..n]); edges(&hold, top_of(&hold, (0, 600)), 20.0) };
        assert_eq!(apart(&on[..3], -30.0, (0, 600), all(3)), (POINTS as f64, POINTS as f64), "these are too few");
        assert_eq!(apart(&on, -30.0, (0, 600), all(7)), (10.0, 10.0));
        // with something else far away in one of them, they don't agree. And neither if nothing connects them
        let mut other = on.to_vec();
        other[1][500] = -20.0;
        assert_eq!(apart(&other, -30.0, (0, 600), all(7)), (10.0, 100.0));
        assert!(apart(&other, -30.0, (0, 600), (299.5, 345.0)).1 > 150.0);
        // a bare carrier is only as wide as the filter
        let filter = 35.0;
        let l: Vec<f64> = (0..POINTS).map(|i| (-10.0 - skirt((i as f64 - 350.0).abs(), filter)).max(-90.0)).collect();
        assert!(occupied(&l, (330.0, 370.0), filter).2);
        assert_eq!(tenths(skirt(50.0, 100.0)), 3.0);
    }

    #[test]
    fn reports() {
        let folder = Folder::new("transmitters");
        let mut r = Reports::new(folder.0.clone());
        let picture = |n: f64| json!({"start": 0.0, "stop": 2.6e9, "rbw": 1e5, "levels": [n]});
        let result = json!({"f": 146.52e6, "pictures": {"all": picture(1.0), "low": picture(4.0), "signal": picture(2.0)}});
        r.save(&json!({"name": "Handheld", "tx_dbm": 37.0}), &result, "R3361A", 5.0).unwrap();
        r.save(&json!({"name": "Handheld", "tx_dbm": 37.0}), &result, "R3361A", 9.0).unwrap();
        r.save(&json!({}), &result, "R3361A", 7.0).unwrap();
        let list = |r: &Reports| r.json()["list"].as_array().unwrap().iter().map(|v| v["at"].as_f64().unwrap()).collect::<Vec<_>>();
        assert_eq!(list(&r), [9.0, 7.0, 5.0], "none of them is lost, and the newest comes first");
        r.add("Handheld.json", json!({"from": 1.0, "to": 2.0, "picture": picture(3.0)})).unwrap();
        r.note("Handheld.json", json!({"rule": "ham", "tx_dbm": 36.0}).as_object().unwrap()).unwrap();
        let v = r.read("Handheld.json").unwrap();
        assert_eq!((&v["notes"], &v["talk"]["to"], &v["result"]), (&json!({"name": "Handheld", "tx_dbm": 36.0, "rule": "ham"}), &json!(2.0), &result));
        let all = r.json();
        let one = all["list"].as_array().unwrap().iter().find(|v| v["name"] == "Handheld.json").unwrap();
        assert!(["all", "low"].iter().all(|k| one["result"]["pictures"][k].is_object()) && one["result"]["pictures"]["signal"].is_null() && one["talk"]["picture"].is_null() && one["talk"]["to"] == 2.0);
        assert_eq!(all["last"], "Handheld.json");
        assert_eq!(r.rename("Handheld.json", "Quansheng").as_deref(), Ok("Quansheng.json"));
        assert!(r.json()["last"] == "Quansheng.json" && r.read("Handheld.json").is_none());
        std::fs::write(folder.0.join("other.json"), r#"{"format": "something else"}"#).unwrap();
        assert!(r.read("other.json").is_none() && list(&r).len() == 3);
        assert!(r.note("missing.json", &Map::new()).is_err());
    }

    #[test]
    fn a_report_as_a_pdf() {
        let folder = Folder::new("transmitters-pdf");
        let mut r = Reports::new(folder.0.clone());
        r.save(&json!({"name": "Node"}), &json!({"f": 9e8}), "R3361A", 5.0).unwrap();
        let has = |r: &Reports| r.json()["list"][0]["pdf"] == true;
        assert!(!has(&r) && r.pdf("Node.pdf").is_none());
        // "%PDF-1.5" and a few more bytes, among them all 64 characters
        assert_eq!(from_base64("AAECA/8=").as_deref(), Some(&[0, 1, 2, 3, 255][..]));
        assert_eq!(from_base64("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/").map(|b| (b.len(), b[47])), Some((48, 0xbf)));
        assert!(from_base64("a b").is_none() && r.keep_pdf("Node.json", "AAEC").is_err() && r.keep_pdf("other.json", "JVBERi0xLjU=").is_err());
        assert_eq!(r.keep_pdf("Node.json", "JVBERi0xLjU=").as_deref(), Ok("Node.pdf"));
        assert_eq!(std::fs::read(r.pdf("Node.pdf").unwrap()).unwrap(), b"%PDF-1.5");
        assert!(has(&r) && r.json()["list"].as_array().unwrap().len() == 1 && ["Node", "Node.json", "../Node.pdf", "x.pdf"].iter().all(|n| r.pdf(n).is_none()));
        // once something about the check changes, it would be wrong
        r.note("Node.json", json!({"rule": "own"}).as_object().unwrap()).unwrap();
        assert!(!has(&r));
        for go in [|r: &mut Reports| r.rename("Node.json", "New").map(|_| ()), |r: &mut Reports| r.delete("New.json")] {
            let name = r.json()["list"][0]["name"].as_str().unwrap().to_string();
            r.keep_pdf(&name, "JVBERi0xLjU=").unwrap();
            go(&mut r).unwrap();
            assert!(!folder.0.join(as_pdf(&name)).exists());
        }
        assert!(r.json()["list"].as_array().unwrap().is_empty());
    }
}
