//! The data log: the level, the frequency and the width of chosen signals with every sweep, for hours or days.
//!
//! A log is one file that only grows. It begins with JSON text about the rest. Then come records of equal size, one for each
//! sweep. What else there is to remember, such as a note, an event or a picture of the screen, sits between them, and takes as
//! many records as it needs. So a file that was cut off is good up to there. docs/DATA-LOG.md describes the format.
//!
//! For charts and numbers of any part of it, a log has an index in memory, with sums over every 64 sweeps or more. What's shown
//! closer than that is read from the file.
use crate::calwizard::lock;
use crate::history::highs;
use crate::later::Later;
use crate::measure::{clear_from, part_of, Limits, Stop, REF};
use crate::prologix::Res;
use crate::r3361::{above_dbm, max_hz, Details, Scale, POINTS, R3361};
use crate::ruler::{CLEAR_HZ, TEST_DBM, TEST_HZ};
use crate::saved::Setup;
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const FORMAT: &str = "EasyATE data log";
/// The most signals in one log.
pub const MOST: usize = 8;
/// Bytes of the text at the beginning. That's more than it can need, so there's room for what's only known at the end.
const HEAD: usize = 8192;
const LAST: usize = POINTS - 1;

/// The first byte of a record tells how many sweeps went by unseen before this one, or it's one of these.
const NOT_COUNTED: u8 = 251;
const TEXT: u8 = 255;

/// A signal is there if it's so many dB above the middle of the noise. A point of noise is that high about once in a million times.
const SURE: f64 = 13.0;
/// The width of a signal is taken so many dB below its top, and so is its middle, unless it's too weak for that.
const DOWN: f64 = 10.0;
/// Above the middle of the noise, there's none of it that matters.
const CLEAR: f64 = 9.0;
/// How far a window goes along with every sweep, as a part of the way to where the signal is.
const FOLLOW: f64 = 0.1;

/// An event is over when the level was back for so many sweeps, or for so many ms.
const BACK: (u32, f64) = (3, 1000.0);
/// How far the level has to get back for that, in dB. Otherwise, one at the limit would make many events.
const SLACK: f64 = 1.0;
/// A break of so many ms more than usual doesn't end one.
const PATIENCE: f64 = 5_000.0;
/// If only events are logged: so many ms before and after one, and otherwise a sweep every so many ms.
const AROUND: f64 = 3_000.0;
const QUIET: f64 = 10_000.0;
/// Pictures of the screen: one every so many ms, and at the most one for the events in so many.
const PICTURES: f64 = 60_000.0;
const EVENT_PICTURES: f64 = 2_000.0;

/// A look at the test signal takes so many sweeps, or fewer if that takes longer than this.
const LOOKS: (usize, Duration) = (10, Duration::from_secs(2));
/// After a jump, the analyzer's oscillator needs up to a second to find its place.
pub const JUMP: Duration = Duration::from_millis(1200);

/// The index has at most so many stretches, 32 to 64 bytes for each of their numbers. It begins with so many sweeps in one.
const STRETCHES: usize = 32_768;
const SWEEPS: u32 = 64;
/// Logs whose index is kept after they were looked at.
const KNOWN: usize = 4;
/// What a signal was like at the start: the mean of the first sweeps that it was there in.
const STARTS: u32 = 20;

fn round(x: f64, digits: i32) -> f64 {
    let p = 10_f64.powi(digits);
    (x * p).round() / p
}

// ---------- what's wanted ----------

/// A level that makes an event when a signal gets above it, or below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub level: f64,
    pub below: bool,
}

/// A signal to log: whatever is strongest in its window.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub name: String,
    /// The middle of the window at the start, and how far it reaches to both sides, in Hz.
    pub f: f64,
    pub half: f64,
    pub limit: Option<Limit>,
}

impl Signal {
    fn from_json(v: &Value) -> Option<Self> {
        let name: String = v["name"].as_str().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        Some(Self {
            name: name.trim().chars().take(40).collect(),
            f: v["f"].as_f64().filter(|f| (0.0..1e11).contains(f))?,
            half: v["half"].as_f64().filter(|h| (1.0..=1e9).contains(h))?,
            limit: v["limit"].as_f64().filter(|l| l.abs() <= 300.0).map(|level| Limit { level, below: v["below"] == true }),
        })
    }

    fn to_json(&self) -> Value {
        json!({"name": self.name, "f": self.f, "half": self.half, "limit": self.limit.map(|l| l.level), "below": self.limit.is_some_and(|l| l.below)})
    }

    /// For columns in a table, and wherever there's no name.
    fn called(&self) -> String {
        if self.name.is_empty() { format!("{} MHz", round(self.f / 1e6, 6)) } else { self.name.clone() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub signals: Vec<Signal>,
    /// Log only what's near an event, and now and then a sweep in between.
    pub only_events: bool,
    /// The windows go along with signals that drift.
    pub follow: bool,
    /// Minutes between two looks at the analyzer's own test signal. 0 for none.
    pub check: f64,
    /// It ends by itself after so many hours. 0 if it doesn't.
    pub hours: f64,
    /// What an attenuator in front of the analyzer takes away, in dB. Levels are kept as the analyzer sees them, and this is added.
    pub add: f64,
}

impl Plan {
    pub fn from_json(v: &Value) -> Res<Self> {
        let signals = v["signals"].as_array().map_or(&[][..], Vec::as_slice);
        if signals.is_empty() {
            return Err("choose at least one signal for the log".into());
        }
        if signals.len() > MOST {
            return Err(format!("a log can have up to {MOST} signals"));
        }
        let signals: Option<Vec<Signal>> = signals.iter().map(Signal::from_json).collect();
        let number = |key: &str, most: f64| v[key].as_f64().unwrap_or(0.0).clamp(0.0, most);
        let plan = Self {
            signals: signals.ok_or("one of the signals has no frequency or no window")?,
            only_events: v["only_events"] == true,
            follow: v["follow"] != false,
            check: number("check", 1e4),
            hours: number("hours", 1e5),
            add: number("add", 200.0),
        };
        if plan.only_events && plan.signals.iter().all(|s| s.limit.is_none()) {
            return Err("to log only events, give at least one signal a limit".into());
        }
        Ok(plan)
    }

    fn to_json(&self) -> Value {
        json!({"signals": self.signals.iter().map(Signal::to_json).collect::<Vec<_>>(), "only_events": self.only_events, "follow": self.follow,
               "check": self.check, "hours": self.hours, "add": self.add})
    }
}

// ---------- what a sweep says ----------

/// What one sweep says about a signal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The highest point in its window, in dBm.
    pub level: f64,
    /// It stands out from the noise. Otherwise, the level is that of the noise, or of something next to the window.
    pub there: bool,
    /// It runs off the top of the screen, so it's stronger than that.
    pub over: bool,
    /// Its middle, in Hz. None if it reaches beyond the window.
    pub f: Option<f64>,
    /// How wide it is 10 dB below its top. Only if it's strong enough for that.
    pub width: Option<f64>,
}

/// A sweep in dBm, ready for finding signals in it.
struct Trace {
    levels: Vec<f64>,
    start: f64,
    /// Hz from point to point.
    step: f64,
    /// The first point that's clear of the analyzer's own spike at 0 Hz.
    first: usize,
    /// The bottom line of the screen, and from which level on something is off its top.
    bottom: f64,
    off_top: f64,
}

impl Trace {
    /// None in zero span, and if the levels aren't in dB.
    fn new(scale: &Scale, details: &Details, levels: &[f64]) -> Option<Self> {
        let more = above_dbm(scale.unit).filter(|_| scale.stop > scale.start && levels.len() == POINTS)?;
        let sc = Scale { reference: scale.reference - more, unit: "dBm", ..scale.clone() };
        let mut levels: Vec<f64> = levels.iter().map(|l| l - more).collect();
        if details.detector == "normal" {
            levels = highs(&levels);
        }
        let first = if sc.start < 0.1 * sc.stop { clear_from(&sc, &levels, details.rbw) } else { 0 };
        Some(Self { start: sc.start, step: (sc.stop - sc.start) / LAST as f64, first, bottom: sc.level(0.0), off_top: sc.off_top(), levels })
    }

    fn hz(&self, at: f64) -> f64 {
        self.start + at * self.step
    }

    /// The points of a window. If it's narrower than a point of the sweep, that's the one next to its middle.
    fn points(&self, (from, to): (f64, f64)) -> Option<(usize, usize)> {
        let (a, b) = ((from - self.start) / self.step, (to - self.start) / self.step);
        let (a, b) = if b - a < 1.0 { let m = f64::midpoint(a, b).round(); (m, m) } else { (a.ceil(), b.floor()) };
        let (a, b) = (a.max(self.first as f64), b.min(LAST as f64));
        (a <= b).then_some((a as usize, b as usize))
    }

    /// The middle of the noise among some points. If that's below the bottom line of the screen, only its peaks show, and one
    /// point in ten is 5 dB above the middle.
    fn noise(&self, points: impl Iterator<Item = usize>) -> Option<f64> {
        let v: Vec<f64> = points.map(|i| self.levels[i]).collect();
        if v.len() < 10 {
            return None;
        }
        let middle = part_of(&v, 0.5);
        Some(if middle > self.bottom + 0.5 { middle } else { part_of(&v, 0.9) - 5.0 })
    }

    /// The noise next to a window, without the windows of the `others`. If there's more on one side, something is there, and the
    /// other one counts.
    fn noise_beside(&self, a: usize, b: usize, others: &[(f64, f64)]) -> f64 {
        let n = (b - a + 1).max(60);
        let taken: Vec<_> = others.iter().filter_map(|w| self.points(*w)).filter(|w| *w != (a, b)).collect();
        let free = |i: &usize| !taken.iter().any(|(x, y)| (x..=y).contains(&i));
        let left: Vec<usize> = (self.first.min(a)..a).rev().filter(free).take(n).collect();
        let right: Vec<usize> = (b + 1..POINTS).filter(free).take(n).collect();
        match (self.quietest(&left), self.quietest(&right)) {
            (Some(l), Some(r)) if (l - r).abs() < 3.0 => self.noise(left.into_iter().chain(right)),
            (Some(l), Some(r)) => Some(l.min(r)),
            (l, r) => l.or(r),
        }.or_else(|| self.noise(self.first..POINTS)).unwrap_or(self.bottom)
    }

    /// The noise among points in a row. If something fills most of them, for example a station that isn't in the log, a third of them
    /// is far below the rest, and that's the noise. Noise alone never differs that much.
    fn quietest(&self, points: &[usize]) -> Option<f64> {
        let all = self.noise(points.iter().copied())?;
        let parts = points.chunks(points.len().div_ceil(3)).filter_map(|p| self.noise(p.iter().copied()));
        Some(parts.fold(all, |low, p| if p < all - 10.0 { low.min(p) } else { low }))
    }

    /// The signal in a window. None if that isn't on the screen. `others`: the windows of the other signals.
    fn read(&self, window: (f64, f64), others: &[(f64, f64)]) -> Option<Reading> {
        let (a, b) = self.points(window)?;
        let l = &self.levels;
        let top = (a..=b).max_by(|x, y| l[*x].total_cmp(&l[*y]))?;
        let rise = l[top] - self.noise_beside(a, b, others);
        // at the edge of the window, it can be the flank of something stronger outside
        let flank = top == a && a > self.first && l[a - 1] > l[top] || top == b && b < LAST && l[b + 1] > l[top];
        let there = rise >= SURE && !flank;
        let over = there && l[top] >= self.off_top;
        let down = (rise - CLEAR).clamp(3.0, DOWN);
        let ends = if there { self.ends(a, b, l[top] - down) } else { None };
        Some(Reading {
            level: l[top],
            there,
            over,
            f: ends.map(|(x, y)| self.hz(f64::midpoint(x, y))),
            width: ends.filter(|_| down >= DOWN && !over).map(|(x, y)| (y - x) * self.step),
        })
    }

    /// Where a signal's level gets above `cut` for the first time in a window, and where it gets below it for the last time. Both
    /// are between two points. None if one of them isn't in the window.
    fn ends(&self, a: usize, b: usize, cut: f64) -> Option<(f64, f64)> {
        let l = &self.levels;
        let (from, to) = ((a..=b).find(|i| l[*i] > cut)?, (a..=b).rfind(|i| l[*i] > cut)?);
        let cross = |high: usize, low: usize| low as f64 + (cut - l[low]) / (l[high] - l[low]) * (high as f64 - low as f64);
        (from > self.first && l[from - 1] <= cut && to < LAST && l[to + 1] <= cut).then(|| (cross(from, from - 1), cross(to, to + 1)))
    }
}

/// What one sweep brought.
#[derive(Clone, Debug, PartialEq)]
struct Sweep {
    /// When it was done, in ms since 1970.
    t: f64,
    /// How many others went by unseen since the one before. Only Turbo knows that.
    missed: Option<u32>,
    /// The middle of the noise, in dBm. The level of the screen's bottom line if all of it is below that.
    noise: Option<f64>,
    /// For each signal. None if its window isn't on the screen, or can't be seen well enough there.
    seen: Vec<Option<Reading>>,
}

/// A frequency in the file is so many tenths of a Hz from where the signal was at the start.
const NO_HZ: i32 = i32::MIN;
const NO_LEVEL: i16 = i16::MIN;
/// Widths are kept as logarithms, to 0.03%. These three aren't widths: nothing is there, or it is and nobody knows how wide, or it's
/// off the top of the screen.
const NOT_THERE: u16 = 0;
const NO_WIDTH: u16 = 1;
const OVER: u16 = 2;

fn hundredths(x: f64) -> i16 {
    (x * 100.0).round().clamp(-32_000.0, 32_000.0) as i16
}

impl Sweep {
    fn empty(signals: usize) -> Self {
        Self { t: 0.0, missed: None, noise: None, seen: vec![None; signals] }
    }

    fn encode(&self, began: f64, signals: &[Signal]) -> Vec<u8> {
        let mut b = vec![self.missed.map_or(NOT_COUNTED, |n| n.min(u32::from(NOT_COUNTED) - 1) as u8)];
        b.extend(&((self.t - began).max(0.0) as u64).to_le_bytes()[..5]);
        b.extend(self.noise.map_or(NO_LEVEL, hundredths).to_le_bytes());
        for (s, r) in signals.iter().zip(&self.seen) {
            let (level, width, f) = r.map_or((NO_LEVEL, NOT_THERE, NO_HZ), |r| (
                hundredths(r.level),
                match r {
                    Reading { there: false, .. } => NOT_THERE,
                    Reading { over: true, .. } => OVER,
                    _ => r.width.map_or(NO_WIDTH, |w| (w.max(1.0).log2() * 2048.0).round().clamp(3.0, 65_535.0) as u16),
                },
                r.f.map_or(NO_HZ, |f| ((f - s.f) * 10.0).round().clamp(-2.1e9, 2.1e9) as i32),
            ));
            b.extend(level.to_le_bytes());
            b.extend(width.to_le_bytes());
            b.extend(f.to_le_bytes());
        }
        b
    }

    fn decode(&mut self, b: &[u8], began: f64, signals: &[Signal]) {
        let level = |b: &[u8]| Some(i16::from_le_bytes([b[0], b[1]])).filter(|l| *l != NO_LEVEL).map(|l| f64::from(l) / 100.0);
        self.missed = (b[0] < NOT_COUNTED).then(|| u32::from(b[0]));
        self.t = began + u64::from_le_bytes([b[1], b[2], b[3], b[4], b[5], 0, 0, 0]) as f64;
        self.noise = level(&b[6..]);
        for ((s, r), b) in signals.iter().zip(&mut self.seen).zip(b[8..].as_chunks::<8>().0) {
            let (width, f) = (u16::from_le_bytes([b[2], b[3]]), i32::from_le_bytes([b[4], b[5], b[6], b[7]]));
            *r = level(b).map(|level| Reading {
                level,
                there: width != NOT_THERE,
                over: width == OVER,
                f: (f != NO_HZ).then(|| s.f + f64::from(f) / 10.0),
                width: (width > OVER).then(|| (f64::from(width) / 2048.0).exp2()),
            });
        }
    }
}

// ---------- the file ----------

/// How a log begins.
#[derive(Clone, Debug)]
struct Head {
    plan: Plan,
    began: f64,
    model: String,
    program: String,
    /// The analyzer's settings at the start.
    settings: Value,
    bytes: usize,
    /// What there was altogether. It's not there while the log is running, or if the program didn't end in order.
    total: Option<Value>,
}

impl Head {
    fn encode(&self) -> Vec<u8> {
        let mut all = json!({"format": FORMAT, "version": 1, "program": self.program, "model": self.model, "head_bytes": self.bytes, "record_bytes": self.record(), "began": self.began});
        if let (Value::Object(all), Value::Object(plan)) = (&mut all, self.plan.to_json()) {
            all.extend(plan);
            all.insert("settings".into(), self.settings.clone());
            all.insert("total".into(), self.total.clone().unwrap_or(Value::Null));
        }
        let mut b = all.to_string().into_bytes();
        b.resize(self.bytes - 1, b' ');
        b.push(b'\n');
        b
    }

    fn read(file: &mut File) -> Res<Self> {
        let mut b = vec![];
        file.take(1 << 16).read_to_end(&mut b).map_err(|e| e.to_string())?;
        let end = b.iter().position(|c| *c == b'\n').ok_or("that isn't a data log")?;
        let v: Value = serde_json::from_slice(&b[..end]).unwrap_or_default();
        let head = Self {
            plan: Plan::from_json(&v).map_err(|_| "that isn't a data log")?,
            began: v["began"].as_f64().ok_or("that isn't a data log")?,
            model: v["model"].as_str().unwrap_or("?").into(),
            program: v["program"].as_str().unwrap_or("?").into(),
            settings: v["settings"].clone(),
            bytes: end + 1,
            total: Some(v["total"].clone()).filter(Value::is_object),
        };
        if v["format"] != FORMAT || v["version"] != 1 || v["head_bytes"] != head.bytes || v["record_bytes"] != head.record() {
            return Err("that isn't a data log that this version can read".into());
        }
        Ok(head)
    }

    /// Bytes of a record.
    fn record(&self) -> usize {
        8 + 8 * self.plan.signals.len()
    }
}

/// Text, and maybe what belongs to it, as records.
fn text(size: usize, v: &Value, data: &[u8]) -> Vec<u8> {
    let mut body = v.to_string().into_bytes();
    if !data.is_empty() {
        body.push(b'\n');
        body.extend(data);
    }
    let mut b = vec![TEXT];
    b.extend(&(body.len() as u32).to_le_bytes()[..3]);
    b.extend([0; 4]);
    b.extend(body);
    b.resize(b.len().next_multiple_of(size), 0);
    b
}

/// How long a file is, and when it was last changed.
fn state_of(path: &Path) -> (u64, Option<SystemTime>) {
    path.metadata().map_or((0, None), |m| (m.len(), m.modified().ok()))
}

/// The records of a log, one after the other.
struct Records {
    file: BufReader<io::Take<File>>,
    /// The number of the next one.
    next: u64,
    size: usize,
    b: Vec<u8>,
}

enum Found {
    Sweep,
    /// The number of its first record, the text, and what belongs to it.
    Text(u64, Value, Vec<u8>),
}

impl Records {
    /// From the one with this number on, up to what's in the file now.
    fn open(path: &Path, head: &Head, from: u64) -> Res<Self> {
        let fail = |e: io::Error| format!("can't read {}: {e}", path.display());
        let mut file = File::open(path).map_err(fail)?;
        let size = head.record();
        let all = (file.metadata().map_err(fail)?.len().saturating_sub(head.bytes as u64)) / size as u64;
        file.seek(SeekFrom::Start(head.bytes as u64 + from * size as u64)).map_err(fail)?;
        Ok(Self { file: BufReader::with_capacity(1 << 18, file.take(all.saturating_sub(from) * size as u64)), next: from, size, b: vec![0; size] })
    }

    /// The next one. If it's a sweep, it's in `sweep` then. None at the end.
    fn next(&mut self, head: &Head, sweep: &mut Sweep) -> Option<Found> {
        self.file.read_exact(&mut self.b).ok()?;
        let number = self.next;
        self.next += 1;
        if self.b[0] != TEXT {
            sweep.decode(&self.b, head.began, &head.plan.signals);
            return Some(Found::Sweep);
        }
        let len = u32::from_le_bytes([self.b[1], self.b[2], self.b[3], 0]) as usize;
        let all = (8 + len).next_multiple_of(self.size);
        let mut body = self.b[8..].to_vec();
        body.resize(all - 8, 0);
        self.file.read_exact(&mut body[self.size - 8..]).ok()?;
        self.next = number + (all / self.size) as u64;
        body.truncate(len);
        let data = body.iter().position(|c| *c == b'\n').map_or(vec![], |i| { let d = body.split_off(i + 1); body.pop(); d });
        Some(Found::Text(number, serde_json::from_slice(&body).unwrap_or_default(), data))
    }
}

// ---------- the index ----------

/// How many values there were, and what they were like.
#[derive(Clone, Copy)]
struct Sum {
    n: u32,
    lowest: f32,
    highest: f32,
    sum: f64,
    squares: f64,
}

impl Sum {
    const NONE: Self = Self { n: 0, lowest: f32::MAX, highest: f32::MIN, sum: 0.0, squares: 0.0 };

    fn add(&mut self, x: f64) {
        self.join(&Self { n: 1, lowest: x as f32, highest: x as f32, sum: x, squares: x * x });
    }

    fn join(&mut self, o: &Self) {
        *self = Self { n: self.n + o.n, lowest: self.lowest.min(o.lowest), highest: self.highest.max(o.highest), sum: self.sum + o.sum, squares: self.squares + o.squares };
    }

    fn mean(&self) -> f64 {
        self.sum / f64::from(self.n)
    }

    /// How far the values are from their mean, as a standard deviation.
    fn spread(&self) -> f64 {
        (self.squares / f64::from(self.n) - self.mean().powi(2)).max(0.0).sqrt()
    }

    /// `more` is added to the values.
    fn json(&self, more: f64, digits: i32) -> Value {
        let r = |x: f64| round(x, digits);
        if self.n == 0 { Value::Null } else { json!({"n": self.n, "mean": r(self.mean() + more), "spread": round(self.spread(), digits + 1), "lowest": r(f64::from(self.lowest) + more), "highest": r(f64::from(self.highest) + more)}) }
    }
}

/// The sums for a signal, in this order. The third one is the frequency, counted from where the signal was at the start.
const LEVEL: usize = 0;
const LEVEL_THERE: usize = 1;
const HZ: usize = 2;
const WIDTH: usize = 3;
const SUMS: usize = 4;

/// Sweeps in a row, with their sums: a part of the index, or a column of the chart.
#[derive(Clone)]
struct Stretch {
    from: f64,
    to: f64,
    /// The number of its first record.
    record: u64,
    sweeps: u32,
    missed: u32,
    /// How many of the sweeps know what was missed before them.
    counted: u32,
    /// `SUMS` for each signal, and then the noise.
    sums: Vec<Sum>,
    /// How many of the sweeps had each signal off the top of the screen.
    over: Vec<u32>,
}

impl Stretch {
    fn new(signals: usize) -> Self {
        Self { from: f64::MAX, to: f64::MIN, record: 0, sweeps: 0, missed: 0, counted: 0, sums: vec![Sum::NONE; SUMS * signals + 1], over: vec![0; signals] }
    }

    fn add(&mut self, s: &Sweep, signals: &[Signal]) {
        (self.from, self.to, self.sweeps) = (self.from.min(s.t), self.to.max(s.t), self.sweeps + 1);
        if let Some(n) = s.missed {
            (self.missed, self.counted) = (self.missed + n, self.counted + 1);
        }
        for (((r, signal), sums), over) in s.seen.iter().zip(signals).zip(self.sums.as_chunks_mut::<SUMS>().0).zip(&mut self.over) {
            let Some(r) = r else { continue };
            *over += u32::from(r.over);
            sums[LEVEL].add(r.level);
            if r.there {
                sums[LEVEL_THERE].add(r.level);
            }
            if let Some(f) = r.f {
                sums[HZ].add(f - signal.f);
            }
            if let Some(w) = r.width {
                sums[WIDTH].add(w);
            }
        }
        if let Some((sum, noise)) = self.sums.last_mut().zip(s.noise) {
            sum.add(noise);
        }
    }

    fn join(&mut self, o: &Self) {
        (self.from, self.to, self.sweeps) = (self.from.min(o.from), self.to.max(o.to), self.sweeps + o.sweeps);
        (self.missed, self.counted) = (self.missed + o.missed, self.counted + o.counted);
        self.sums.iter_mut().zip(&o.sums).for_each(|(a, b)| a.join(b));
        self.over.iter_mut().zip(&o.over).for_each(|(a, b)| *a += b);
    }
}

/// A signal was beyond its limit for a while.
#[derive(Clone, Debug, PartialEq)]
struct Event {
    signal: usize,
    /// The first and the last sweep that showed it.
    from: f64,
    to: f64,
    /// Its highest level, or the lowest one if the limit is about getting too weak. When that was, and at which frequency.
    level: f64,
    at: f64,
    f: Option<f64>,
    /// It was off the top of the screen then, so it was stronger than that.
    over: bool,
    sweeps: u32,
    /// It's still going on, or it was when the log ended.
    open: bool,
    /// There's a picture of the screen from that moment.
    picture: bool,
}

impl Event {
    fn to_json(&self, id: u32) -> Value {
        json!({"event": id, "signal": self.signal, "from": self.from, "to": self.to, "level": round(self.level, 2), "at": self.at, "f": self.f.map(|f| round(f, 1)),
               "over": self.over, "sweeps": self.sweeps, "open": self.open, "picture": self.picture})
    }

    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            signal: v["signal"].as_u64()? as usize,
            from: v["from"].as_f64()?,
            to: v["to"].as_f64()?,
            level: v["level"].as_f64()?,
            at: v["at"].as_f64()?,
            f: v["f"].as_f64(),
            over: v["over"] == true,
            sweeps: v["sweeps"].as_u64()? as u32,
            open: v["open"] == true,
            picture: v["picture"] == true,
        })
    }
}

#[derive(Clone)]
struct Index {
    /// The file's state when this was read. If it's different now, someone else has changed it, or it's still being copied to this
    /// folder.
    state: (u64, Option<SystemTime>),
    signals: Vec<Signal>,
    only_events: bool,
    /// What each signal was like at the start: its level, and its frequency counted like in a stretch.
    starts: Vec<[Sum; 2]>,
    stretches: Vec<Stretch>,
    /// How many sweeps are in one.
    each: u32,
    /// How many records there are, sweeps and all.
    records: u64,
    sweeps: u64,
    missed: u64,
    counted: u64,
    first: Option<f64>,
    last: Option<f64>,
    /// The most time between two sweeps, in ms. If it's more, there was a break.
    reach: f64,
    breaks: Vec<(f64, f64)>,
    events: BTreeMap<u32, Event>,
    /// Notes with their time.
    notes: BTreeMap<u32, (f64, String)>,
    /// Looks at the analyzer's test signal, and new settings, each with its time.
    checks: Vec<Value>,
    changes: Vec<Value>,
    /// Pictures of the screen: their time, and the number of their record.
    pictures: Vec<(f64, u64)>,
}

impl Index {
    fn new(head: &Head) -> Self {
        let mut index = Self {
            state: (0, None),
            signals: head.plan.signals.clone(),
            only_events: head.plan.only_events,
            starts: vec![[Sum::NONE; 2]; head.plan.signals.len()],
            stretches: vec![],
            each: SWEEPS,
            records: 0,
            sweeps: 0,
            missed: 0,
            counted: 0,
            first: None,
            last: None,
            reach: 0.0,
            breaks: vec![],
            events: BTreeMap::new(),
            notes: BTreeMap::new(),
            checks: vec![],
            changes: vec![],
            pictures: vec![],
        };
        index.set_reach(&head.settings);
        index
    }

    fn set_reach(&mut self, settings: &Value) {
        self.reach = usual(settings["sweep"].as_f64().unwrap_or(0.0)) + if self.only_events { QUIET + AROUND } else { 0.0 };
    }

    /// All of a file.
    fn read(path: &Path, head: &Head) -> Res<Self> {
        let mut index = Self { state: state_of(path), ..Self::new(head) };
        let (mut records, mut sweep) = (Records::open(path, head, 0)?, Sweep::empty(head.plan.signals.len()));
        while let Some(found) = { index.records = records.next; records.next(head, &mut sweep) } {
            match found {
                Found::Sweep => index.add(&sweep, index.records),
                Found::Text(number, v, _) => index.text(&v, number),
            }
        }
        Ok(index)
    }

    /// `record`: the number of this one.
    fn add(&mut self, s: &Sweep, record: u64) {
        let broken = self.last.filter(|last| s.t - last > self.reach);
        let checked = self.checks.last().map_or(0.0, |c| c["check"]["to"].as_f64().unwrap_or(0.0)); // that's no break
        self.breaks.extend(broken.filter(|last| checked < *last).map(|last| (last, s.t)));
        self.first.get_or_insert(s.t);
        self.last = Some(s.t);
        (self.sweeps, self.missed, self.counted) = (self.sweeps + 1, self.missed + u64::from(s.missed.unwrap_or(0)), self.counted + u64::from(s.missed.is_some()));
        for ((start, r), signal) in self.starts.iter_mut().zip(&s.seen).zip(&self.signals) {
            if let Some(r) = r.filter(|r| r.there && start[0].n < STARTS) {
                start[0].add(r.level);
                r.f.into_iter().for_each(|f| start[1].add(f - signal.f));
            }
        }
        if broken.is_some() || self.stretches.last().is_none_or(|x| x.sweeps >= self.each) {
            if self.stretches.len() >= STRETCHES {
                self.stretches = self.stretches.chunks(2).map(|two| { let mut one = two[0].clone(); two[1..].iter().for_each(|x| one.join(x)); one }).collect();
                self.each *= 2;
            }
            self.stretches.push(Stretch { record, ..Stretch::new(self.signals.len()) });
        }
        self.stretches.last_mut().expect("there's one now").add(s, &self.signals);
    }

    /// What's between the sweeps, see `Log`.
    fn text(&mut self, v: &Value, record: u64) {
        let id = |key: &str| v[key].as_u64().map(|n| n as u32);
        if let Some((id, event)) = id("event").zip(Event::from_json(v)).filter(|(_, e)| e.signal < self.signals.len()) {
            self.events.insert(id, event);
        } else if let Some(id) = id("note") {
            match v["text"].as_str().filter(|t| !t.is_empty()) {
                Some(text) => { self.notes.insert(id, (v["t"].as_f64().unwrap_or(0.0), text.into())); }
                None => { self.notes.remove(&id); }
            }
        } else if v["check"].is_object() {
            self.checks.push(v.clone());
        } else if v["picture"].is_object() {
            self.pictures.push((v["t"].as_f64().unwrap_or(0.0), record));
        } else if v["settings"].is_object() {
            self.set_reach(&v["settings"]);
            self.changes.push(v.clone());
        }
    }

    fn total(&self) -> Value {
        json!({"first": self.first, "last": self.last, "sweeps": self.sweeps, "missed": self.missed, "counted": self.counted, "events": self.events.len(), "notes": self.notes.len()})
    }
}

/// The most time in ms from one sweep to the next, as long as nothing is wrong.
fn usual(sweep: f64) -> f64 {
    1e3 * (0.7 + 2.0 * sweep)
}

/// How many sweeps went by between number `m` and number `n`, `gone` ms later. If the computer is held up for a moment, the next sweeps don't count until
/// it's sure again that they're right, which takes 1.3 s. None if that's too long ago to tell, or if so many don't fit into that time.
fn between(m: u8, n: u8, gone: f64, sweep: f64) -> Option<u8> {
    let missed = n.wrapping_sub(m).wrapping_sub(1);
    (gone <= usual(sweep).max(2_000.0) && (missed == 255 || f64::from(missed) * 1e3 * sweep <= gone + 200.0)).then_some(missed)
}

// ---------- a log that's running ----------

/// Watches the limit of a signal.
#[derive(Default)]
struct Guard {
    /// The number of the event that's going on.
    event: Option<u32>,
    /// How many sweeps the level has been back for.
    back: u32,
    /// The sweep with its highest level.
    best: Vec<f64>,
    /// It has been written to the file that it began.
    told: bool,
}

struct Log {
    name: String,
    file: Later,
    head: Head,
    index: Index,
    /// Where the middle of every window is now.
    middles: Vec<f64>,
    guards: Vec<Guard>,
    seen: Vec<Option<Reading>>,
    now: (Scale, Details),
    /// The settings at the start.
    first: (Scale, Details),
    /// Of the last sweep: when it was, and its number in the analyzer.
    last: Option<f64>,
    number: Option<u8>,
    /// How far the times are ahead of the computer's clock, because someone has set it back.
    ahead: f64,
    /// When the last sweeps came, to tell how many there are in a second.
    recent: VecDeque<f64>,
    /// If only events are logged: sweeps that may belong to the next one, and until when all of them do.
    waiting: VecDeque<Sweep>,
    until: f64,
    /// When there was a picture last, and one for an event, and a look at the test signal.
    pictured: f64,
    shown: f64,
    checked: f64,
}

impl Log {
    fn write(&mut self, b: Vec<u8>) -> io::Result<()> {
        let n = b.len() / self.head.record();
        self.file.add(b)?;
        self.index.records += n as u64;
        Ok(())
    }

    fn write_text(&mut self, v: &Value, data: &[u8]) -> io::Result<()> {
        let record = self.index.records;
        self.write(text(self.head.record(), v, data))?;
        self.index.text(v, record);
        Ok(())
    }

    fn write_sweep(&mut self, s: &Sweep) -> io::Result<()> {
        let record = self.index.records;
        self.write(s.encode(self.head.began, &self.head.plan.signals))?;
        self.index.add(s, record);
        Ok(())
    }

    fn write_picture(&mut self, t: f64, levels: &[f64]) -> io::Result<()> {
        let data: Vec<u8> = levels.iter().flat_map(|l| hundredths(*l).to_le_bytes()).collect();
        let v = json!({"t": t, "picture": settings(&self.now.0, &self.now.1)});
        self.write_text(&v, &data)
    }

    /// The windows as they are now. Between two signals, each has half of the way.
    fn windows(&self) -> Vec<(f64, f64)> {
        self.head.plan.signals.iter().zip(&self.middles).map(|(s, m)| {
            let others = || self.middles.iter().filter(|o| *o != m);
            let below = others().filter(|o| *o < m).map(|o| f64::midpoint(*o, *m)).fold(m - s.half, f64::max);
            let above = others().filter(|o| *o > m).map(|o| f64::midpoint(*o, *m)).fold(m + s.half, f64::min);
            (below, above)
        }).collect()
    }

    /// Whether a signal in this window can be told from what's next to it. In a view that's much wider than the one at the start, for
    /// example after PRESET, it can't.
    fn sharp(&self, (from, to): (f64, f64)) -> bool {
        let fine = |now: f64, first: f64, least: f64| now <= 1.01 * first || to - from >= least * now;
        let ((now, d), (first, e)) = (&self.now, &self.first);
        fine(now.stop - now.start, first.stop - first.start, 6.0 / LAST as f64) && fine(d.rbw, e.rbw, 1.0)
    }

    /// A new sweep. `number`: which one it is in the analyzer, if Turbo tells that. False if the log is over now.
    fn push(&mut self, mut t: f64, scale: &Scale, details: &Details, levels: &[f64], number: Option<u8>) -> io::Result<bool> {
        self.ahead = if self.last.is_some_and(|last| t <= last) { self.ahead.max(self.last.map_or(0.0, |last| last + 1.0 - t)) } else { 0.0 };
        t += self.ahead;
        let gone = self.last.map(|last| t - last);
        let missed = number.zip(self.number).zip(gone).and_then(|((n, m), gone)| between(m, n, gone, details.sweep));
        if missed == Some(255) {
            return Ok(true); // the same one again
        }
        (self.last, self.number) = (Some(t), number);
        self.recent.push_back(t);
        while self.recent.front().is_some_and(|r| *r < t - 5e3) && self.recent.len() > 2 {
            self.recent.pop_front();
        }
        if !self.now.0.alike(scale) || !self.now.1.alike(details) {
            self.now = (scale.clone(), details.clone());
            self.write_text(&json!({"t": t, "settings": settings(scale, details)}), &[])?;
        }
        let trace = Trace::new(scale, details, levels);
        let windows = self.windows();
        self.seen = windows.iter().map(|w| trace.as_ref().filter(|_| self.sharp(*w))?.read(*w, &windows)).collect();
        let noise = trace.as_ref().and_then(|x| {
            let taken: Vec<_> = windows.iter().filter_map(|w| x.points(*w)).collect();
            let noise = x.noise((x.first..POINTS).filter(|i| !taken.iter().any(|(a, b)| (a..=b).contains(&i)))).or_else(|| x.noise(x.first..POINTS))?;
            // if nothing of it shows, all that's known is that it's below the bottom line
            Some(if noise > x.bottom - 4.5 { noise } else { x.bottom })
        });
        if self.head.plan.follow {
            for (m, r) in self.middles.iter_mut().zip(&self.seen) {
                *m += r.and_then(|r| r.f).map_or(0.0, |f| (f - *m) * FOLLOW);
            }
        }
        for i in 0..self.guards.len() {
            self.guard(i, t, gone.unwrap_or(0.0), levels)?;
        }
        let sweep = Sweep { t, missed: missed.map(u32::from), noise, seen: self.seen.clone() };
        if self.head.plan.only_events { self.keep(sweep)? } else { self.write_sweep(&sweep)? }
        if t - self.pictured >= PICTURES && trace.is_some() {
            self.pictured = t;
            self.write_picture(t, levels)?;
        }
        Ok(self.head.plan.hours == 0.0 || t < self.head.began + 3.6e6 * self.head.plan.hours)
    }

    /// Only what's near an event is written, and one of the others now and then.
    fn keep(&mut self, sweep: Sweep) -> io::Result<()> {
        let t = sweep.t;
        if self.guards.iter().any(|g| g.event.is_some()) {
            self.until = t + AROUND;
        }
        self.waiting.push_back(sweep);
        let near = t <= self.until;
        while self.waiting.front().is_some_and(|s| near || s.t < t - AROUND) {
            let Some(s) = self.waiting.pop_front() else { break };
            if near || self.index.last.is_none_or(|last| s.t >= last + QUIET) {
                self.write_sweep(&s)?;
            }
        }
        Ok(())
    }

    /// Whether signal number `i` is beyond its limit, and what that means for its event. `gone`: ms since the last sweep.
    fn guard(&mut self, i: usize, t: f64, gone: f64, levels: &[f64]) -> io::Result<()> {
        let Some(limit) = self.head.plan.signals[i].limit else { return Ok(()) };
        // in the direction that counts, more is worse
        let worse = |level: f64| if limit.below { -level } else { level };
        if gone > usual(self.now.1.sweep) + PATIENCE {
            self.end_event(i, false)?; // nobody knows what was in the break
        }
        let Some(Reading { level, over, .. }) = self.seen[i] else { return self.end_event(i, false) };
        let by = worse(level) - worse(limit.level - self.head.plan.add);
        let guard = &mut self.guards[i];
        let Some(id) = guard.event else {
            if by >= 0.0 {
                let id = self.index.events.last_key_value().map_or(0, |(id, _)| id + 1);
                let f = self.seen[i].and_then(|r| r.f);
                self.index.events.insert(id, Event { signal: i, from: t, to: t, level, at: t, f, over, sweeps: 1, open: true, picture: false });
                *guard = Guard { event: Some(id), back: 0, best: levels.to_vec(), told: false };
            }
            return Ok(());
        };
        let e = self.index.events.get_mut(&id).expect("it's in the index as long as it goes on");
        if by >= -SLACK {
            (e.to, e.sweeps, guard.back) = (t, e.sweeps + 1, 0);
            if worse(level) > worse(e.level) {
                (e.level, e.at, e.f, e.over) = (level, t, self.seen[i].and_then(|r| r.f).or(e.f), over);
                guard.best = levels.to_vec();
            }
            if !guard.told && t - e.from > QUIET {
                guard.told = true;
                let v = e.to_json(id);
                self.write_text(&v, &[])?;
            }
            return Ok(());
        }
        guard.back += 1;
        if guard.back >= BACK.0 || t - e.to >= BACK.1 { self.end_event(i, false) } else { Ok(()) }
    }

    /// `open`: it's only the log that ends.
    fn end_event(&mut self, i: usize, open: bool) -> io::Result<()> {
        let guard = std::mem::take(&mut self.guards[i]);
        let Some(id) = guard.event else { return Ok(()) };
        let mut e = self.index.events[&id].clone();
        e.open = open;
        if e.at - self.shown >= EVENT_PICTURES {
            (self.shown, e.picture) = (e.at, true);
            self.write_picture(e.at, &guard.best)?;
        }
        self.write_text(&e.to_json(id), &[])
    }

    fn end(mut self) -> io::Result<()> {
        for i in 0..self.guards.len() {
            self.end_event(i, true)?;
        }
        if let Some(s) = self.waiting.pop_back() {
            self.write_sweep(&s)?;
        }
        self.head.total = Some(self.index.total());
        self.file.begin(self.head.encode())?;
        self.file.close()
    }

    /// Sweeps in a second.
    fn rate(&self) -> f64 {
        let (n, time) = (self.recent.len(), self.recent.back().zip(self.recent.front()).map_or(0.0, |(b, a)| b - a));
        if time > 0.0 { round(1e3 * (n - 1) as f64 / time, 2) } else { 0.0 }
    }

    /// For the page, with every trace.
    fn json(&self) -> Value {
        let add = self.head.plan.add;
        let signals: Vec<Value> = self.head.plan.signals.iter().zip(self.windows()).zip(&self.seen).zip(&self.guards).map(|(((s, w), r), g)| {
            let mut v = s.to_json();
            v["window"] = json!([w.0.round(), w.1.round()]);
            v["now"] = r.map_or(Value::Null, |r| json!({"level": round(r.level + add, 2), "there": r.there, "over": r.over, "f": r.f.map(|f| round(f, 1)), "width": r.width.map(f64::round)}));
            v["event"] = json!(g.event.is_some());
            v
        }).collect();
        let i = &self.index;
        json!({"name": self.name, "began": self.head.began, "last": self.last, "sweeps": i.sweeps, "missed": i.missed, "counted": i.counted, "rate": self.rate(),
               "bytes": self.head.bytes as u64 + i.records * self.head.record() as u64, "events": i.events.len(), "add": add, "only_events": self.head.plan.only_events,
               "hours": self.head.plan.hours, "signals": signals, "changed": !(self.first.0.alike(&self.now.0) && self.first.1.alike(&self.now.1))})
    }
}

/// Everything that a picture of the screen needs, with the same names as in the live trace.
fn settings(s: &Scale, d: &Details) -> Value {
    json!({"start": s.start, "stop": s.stop, "ref": s.reference, "dbdiv": s.dbdiv, "ndiv": s.ndiv, "unit": s.unit,
           "rbw": d.rbw, "vbw": d.vbw, "sweep": d.sweep, "att": d.att, "detector": d.detector})
}

// ---------- all of them ----------

pub struct Logs {
    pub store: Store,
    model: String,
    run: Option<Log>,
    /// Others that were looked at, the last one first.
    known: Vec<(String, Arc<(Head, Index)>)>,
    /// Why the last one ended by itself.
    error: Option<String>,
}

impl Logs {
    pub fn new(folder: PathBuf, model: String) -> Self {
        Self { store: Store::new(folder, "log", ".datalog"), model, run: None, known: vec![], error: None }
    }

    /// The name of the log that's running.
    pub fn running(&self) -> Option<&str> {
        self.run.as_ref().map(|r| r.name.as_str())
    }

    /// What the page shows about it with every trace.
    pub fn status(&self) -> Value {
        self.run.as_ref().map_or_else(|| self.error.as_ref().map_or(Value::Null, |e| json!({"error": e})), Log::json)
    }

    pub fn start(&mut self, name: &str, plan: Plan, now: f64, scale: &Scale, details: &Details) -> Res<String> {
        if self.run.is_some() {
            return Err("stop the data log first".into());
        }
        if above_dbm(scale.unit).is_none() {
            return Err("the data log needs levels in dB. Set the unit to dBm".into());
        }
        let on_screen = |s: &Signal| s.f + s.half > scale.start && s.f - s.half < scale.stop;
        if let Some(s) = plan.signals.iter().find(|s| !on_screen(s)) {
            return Err(format!("{} isn't in the picture. Go there first, or take it out of the list", s.called()));
        }
        let head = Head { began: now, model: self.model.clone(), program: env!("CARGO_PKG_VERSION").into(), settings: settings(scale, details), bytes: HEAD, total: None, plan };
        let name = self.store.keep(name, &head.encode())?;
        let fail = |e: io::Error| format!("could not save {name}: {e}");
        let mut file = File::options().read(true).write(true).open(self.store.folder.join(&name)).map_err(fail)?;
        file.seek(SeekFrom::End(0)).map_err(fail)?;
        self.error = None;
        self.run = Some(Log {
            name: name.clone(),
            file: Later::new(file),
            index: Index::new(&head),
            middles: head.plan.signals.iter().map(|s| s.f).collect(),
            guards: head.plan.signals.iter().map(|_| Guard::default()).collect(),
            seen: vec![None; head.plan.signals.len()],
            now: (scale.clone(), details.clone()),
            first: (scale.clone(), details.clone()),
            last: None,
            number: None,
            ahead: 0.0,
            recent: VecDeque::new(),
            waiting: VecDeque::new(),
            until: f64::MIN,
            pictured: f64::MIN,
            shown: f64::MIN,
            checked: f64::MIN,
            head,
        });
        Ok(name)
    }

    /// A new sweep, see `Log::push`.
    pub fn push(&mut self, t: f64, scale: &Scale, details: &Details, levels: &[f64], number: Option<u8>) {
        let Some(run) = &mut self.run else { return };
        match run.push(t, scale, details, levels, number) {
            Ok(true) => {}
            Ok(false) => { let _ = self.stop(); }
            Err(e) => {
                self.run = None;
                self.error = Some(format!("The data log stopped: {e}"));
            }
        }
    }

    /// Whether it's time for a look at the test signal. The first one is right at the start.
    pub fn check_due(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.head.plan.check > 0.0 && r.last.unwrap_or(r.head.began) >= r.checked + 60e3 * r.head.plan.check)
    }

    /// That look took from `from` to `to`, see `test_signal`.
    pub fn checked(&mut self, from: f64, to: f64, seen: Res<Option<(f64, Option<f64>)>>) {
        let Some(run) = &mut self.run else { return };
        let (from, to) = (from + run.ahead, to + run.ahead);
        (run.checked, run.last, run.number) = (to, Some(to), None);
        let v = match seen {
            Ok(Some((level, f))) => json!({"from": from, "to": to, "level": round(level, 3), "f": f.map(|f| round(f, 1))}),
            Ok(None) => return,
            Err(e) => json!({"from": from, "to": to, "error": e}),
        };
        if let Err(e) = run.write_text(&json!({"t": from, "check": v}), &[]) {
            self.run = None;
            self.error = Some(format!("The data log stopped: {e}"));
        }
    }

    pub fn stop(&mut self) -> Res<()> {
        self.error = None;
        let Some(run) = self.run.take() else { return Ok(()) };
        let name = run.name.clone();
        if run.last.is_none() {
            drop(run); // Windows can't delete it otherwise
            return self.store.delete(&name);
        }
        run.end().map_err(|e| format!("could not save the end of {name}: {e}"))
    }

    fn at_rest(&self, name: &str) -> Res<&Store> {
        if self.running() == Some(name) { Err("stop the data log first".into()) } else { Ok(&self.store) }
    }

    pub fn delete(&mut self, name: &str) -> Res<()> {
        self.at_rest(name)?.delete(name)?;
        self.store.forget_pdf(name);
        self.known.retain(|k| k.0 != name);
        Ok(())
    }

    pub fn rename(&mut self, name: &str, to: &str) -> Res<String> {
        let new = self.at_rest(name)?.rename(name, to)?;
        if new != name {
            self.store.forget_pdf(name);
            self.known.retain(|k| k.0 != name);
        }
        Ok(new)
    }

    /// Someone's note about a moment. `id` is that of an earlier one to change, and without a text, that one is gone.
    pub fn note(&mut self, name: &str, id: Option<u32>, t: f64, words: &str) -> Res<u32> {
        let words: String = words.trim().chars().take(500).collect();
        let next = |notes: &BTreeMap<u32, (f64, String)>| notes.last_key_value().map_or(0, |(id, _)| id + 1);
        if let Some(run) = self.run.as_mut().filter(|r| r.name == name) {
            let id = id.unwrap_or_else(|| next(&run.index.notes));
            return run.write_text(&json!({"note": id, "t": t, "text": words}), &[]).map(|()| id).map_err(|e| format!("could not save the note: {e}"));
        }
        let (path, mut head, mut index) = self.known_now(name)?;
        let id = id.unwrap_or_else(|| next(&index.notes));
        let v = json!({"note": id, "t": t, "text": words});
        index.text(&v, index.records);
        head.total = Some(index.total());
        let b = text(head.record(), &v, &[]);
        let save = || {
            let mut file = File::options().write(true).open(&path)?;
            // what was cut off, isn't good for anything
            let end = head.bytes as u64 + index.records * head.record() as u64;
            file.set_len(end)?;
            file.seek(SeekFrom::Start(end))?;
            file.write_all(&b)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&head.encode())
        };
        save().map_err(|e: io::Error| format!("could not save the note: {e}"))?;
        index.records += (b.len() / head.record()) as u64;
        index.state = state_of(&path);
        self.store.forget_pdf(name);
        self.keep_known(name, head, index);
        Ok(id)
    }

    /// Someone has other names for the signals, or remembers the attenuator in front of the analyzer.
    pub fn change(&mut self, name: &str, to: &Map<String, Value>) -> Res<()> {
        let new = |head: &mut Head| {
            for (s, n) in head.plan.signals.iter_mut().zip(to.get("names").and_then(Value::as_array).into_iter().flatten()) {
                s.name = Signal::from_json(&json!({"name": n, "f": 0, "half": 1})).map_or(String::new(), |s| s.name);
            }
            if let Some(add) = to.get("add").and_then(Value::as_f64).map(|x| x.clamp(0.0, 200.0)) {
                // what's an event stays the same for the analyzer
                head.plan.signals.iter_mut().filter_map(|s| s.limit.as_mut()).for_each(|l| l.level += add - head.plan.add);
                head.plan.add = add;
            }
        };
        let write = |file: &mut File, head: &Head, end: SeekFrom| {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&head.encode())?;
            file.seek(end).map(|_| ())
        };
        let fail = |e: io::Error| format!("could not save {name}: {e}");
        if let Some(run) = self.run.as_mut().filter(|r| r.name == name) {
            new(&mut run.head);
            run.index.signals.clone_from(&run.head.plan.signals);
            return run.file.begin(run.head.encode()).map_err(fail);
        }
        let (path, mut head, mut index) = self.known_now(name)?;
        new(&mut head);
        index.signals.clone_from(&head.plan.signals);
        File::options().write(true).open(&path).and_then(|mut f| write(&mut f, &head, SeekFrom::End(0))).map_err(fail)?;
        index.state = state_of(&path);
        self.store.forget_pdf(name);
        self.keep_known(name, head, index);
        Ok(())
    }

    /// What's known about a log that isn't running, to change something in it.
    fn known_now(&self, name: &str) -> Res<(PathBuf, Head, Index)> {
        let path = self.store.path(name)?;
        let known = self.known.iter().find(|k| k.0 == name && k.1.1.state == state_of(&path)).ok_or("open the log first")?;
        Ok((path, known.1.0.clone(), known.1.1.clone()))
    }

    fn keep_known(&mut self, name: &str, head: Head, index: Index) {
        self.known.retain(|k| k.0 != name);
        self.known.insert(0, (name.into(), Arc::new((head, index))));
        self.known.truncate(KNOWN);
    }
}

/// Have the index of a log ready. Reading all of a long one takes a second or two, and a log that's running can't wait for that.
fn learn(logs: &Mutex<Logs>, name: &str) -> Res<PathBuf> {
    let path = {
        let l = lock(logs);
        let path = l.store.path(name)?;
        if l.running() == Some(name) || l.known.iter().any(|k| k.0 == name && k.1.1.state == state_of(&path)) {
            return Ok(path);
        }
        path
    };
    let head = File::open(&path).map_err(|e| format!("can't read {name}: {e}")).and_then(|mut f| Head::read(&mut f))?;
    let index = Index::read(&path, &head)?;
    let mut l = lock(logs);
    if l.running() != Some(name) {
        l.keep_known(name, head, index);
    }
    Ok(path)
}

/// Every log there is, the newest first, and the one that's running.
pub fn list(logs: &Mutex<Logs>) -> Value {
    let (names, folder, running) = { let l = lock(logs); (l.store.names(), l.store.folder.clone(), l.running().map(String::from)) };
    let entry = |name: String| {
        let path = folder.join(&name);
        let head = Head::read(&mut File::open(&path).ok()?).ok()?;
        let total = if running.as_ref() == Some(&name) {
            lock(logs).run.as_ref().map(|r| r.index.total())?
        } else if let Some(total) = &head.total {
            total.clone()
        } else {
            learn(logs, &name).ok()?;
            let known = lock(logs).known.iter().find(|k| k.0 == name)?.1.clone();
            // The program was ended the hard way, unless another one is still busy with this file. Next time, this is known at once.
            // For everyone else, the file is as old as before
            if let Some(t) = known.1.state.1.filter(|t| state_of(&path).1 == Some(*t) && t.elapsed().is_ok_and(|d| d.as_secs() > 60)) {
                let head = Head { total: Some(known.1.total()), ..known.0.clone() };
                let _ = File::options().write(true).open(&path).and_then(|mut f| { f.write_all(&head.encode())?; f.set_modified(t) });
            }
            known.1.total()
        };
        total["first"].as_f64()?;
        let bytes = path.metadata().ok()?.len();
        let pdf = { let l = lock(logs); l.store.pdf(&l.store.as_pdf(&name)).is_some() };
        Some(json!({"name": name, "began": head.began, "bytes": bytes, "total": total, "signals": head.plan.signals.iter().map(Signal::to_json).collect::<Vec<_>>(),
                    "only_events": head.plan.only_events, "settings": head.settings, "running": running.as_ref() == Some(&name), "pdf": pdf}))
    };
    let mut all: Vec<Value> = names.into_iter().filter_map(entry).collect();
    all.sort_by(|a, b| b["began"].as_f64().partial_cmp(&a["began"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    json!({"folder": folder.display().to_string(), "list": all, "log": lock(logs).status()})
}

/// How the analyzer shows its own test signal: the level and the middle of it, with the settings of the log but for the center.
/// If they change, it's the analyzer itself that drifts. INPUT is cut off meanwhile. None if `limits` says that it should stop.
pub fn test_signal(sa: &mut R3361, limits: &Limits, left: &mut Option<Setup>) -> Res<Option<(f64, Option<f64>)>> {
    limits.with_settings_back(sa, left, |sa, before| {
        let half = before.main.span / 2.0;
        before.changed(|s| {
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, REF);
            (s.att, s.att_auto) = (s.att.max(limits.floor), false);
            (s.trigger, s.cal) = ("free run", true);
            // without the analyzer's spike at 0 Hz, if that's possible
            s.center = TEST_HZ.max(half + CLEAR_HZ).min(max_hz(&s.model) - half);
        }).apply(sa, limits.floor, false)?;
        sa.steady_look("A")?;
        let (start, mut level, mut hz) = (Instant::now(), Sum::NONE, Sum::NONE);
        while (level.n as usize) < LOOKS.0 && (level.n < 2 || start.elapsed() < JUMP + LOOKS.1) {
            if (limits.cancelled)() {
                return Err(Stop::Asked);
            }
            std::thread::sleep(sa.patience("A"));
            let look = sa.look("A")?;
            if !look.whole || start.elapsed() < JUMP {
                continue;
            }
            let trace = Trace::new(&look.scale, &sa.details()?, &look.levels());
            let seen = trace.and_then(|t| t.read((look.scale.start, look.scale.stop), &[])).filter(|r| r.there && (r.level - TEST_DBM).abs() < 5.0);
            let seen = seen.ok_or_else(|| Stop::Failed("the analyzer's test signal didn't show up".into()))?;
            level.add(seen.level);
            if let Some(f) = seen.f {
                hz.add(f - TEST_HZ);
            }
        }
        Ok((level.mean(), (hz.n > 0).then(|| TEST_HZ + hz.mean())))
    })
}

// ---------- a part of one, for the page ----------

/// Columns of the chart at the most, and events in the list.
const COLUMNS: usize = 4000;
const LISTED: usize = 300;

/// The next round number of ms, so that the columns stay where they are while the log grows.
fn round_up(x: f64) -> f64 {
    let p = 10_f64.powf(x.log10().floor());
    [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0].iter().map(|m| (m * p * 1e6).round() / 1e6).find(|s| *s >= 0.999_999 * x).unwrap_or(10.0 * p)
}

struct View {
    head: Head,
    starts: Vec<[Sum; 2]>,
    from: f64,
    /// Ms in a column.
    step: f64,
    columns: Vec<Stretch>,
    /// If the index is too coarse for this: the number of the record to begin with.
    closer: Option<u64>,
    /// What doesn't depend on the columns.
    rest: Value,
}

impl View {
    fn new(head: &Head, index: &Index, from: Option<f64>, to: Option<f64>, n: usize) -> Self {
        let from = from.or(index.first).unwrap_or(head.began);
        let to = to.or(index.last.map(|t| t + 1.0)).unwrap_or(from).max(from + 1.0);
        let step = round_up((to - from) / n.clamp(1, COLUMNS) as f64);
        let from = head.began + ((from - head.began) / step).floor() * step;
        let n = (((to - from) / step).ceil() as usize).clamp(1, COLUMNS + 1);
        let end = from + n as f64 * step;
        let mut view = Self { head: head.clone(), starts: index.starts.clone(), from, step, columns: vec![Stretch::new(head.plan.signals.len()); n], closer: None, rest: index.lists(head, from, end, step) };
        let part = index.stretches.partition_point(|s| s.to < from)..index.stretches.partition_point(|s| s.from < end);
        let part = index.stretches.get(part).unwrap_or(&[]);
        if part.len() >= 4 * n {
            for s in part {
                if let Some(c) = view.column(f64::midpoint(s.from, s.to)) {
                    c.join(s);
                }
            }
        } else {
            view.closer = part.first().map(|s| s.record);
        }
        view
    }

    fn column(&mut self, t: f64) -> Option<&mut Stretch> {
        let at = ((t - self.from) / self.step).floor();
        if at >= 0.0 { self.columns.get_mut(at as usize) } else { None }
    }

    /// If it has to be, read every sweep of that part.
    fn read(mut self, path: &Path) -> Res<Self> {
        let Some(record) = self.closer else { return Ok(self) };
        let (head, end) = (self.head.clone(), self.from + self.step * self.columns.len() as f64);
        let (mut records, mut sweep) = (Records::open(path, &head, record)?, Sweep::empty(head.plan.signals.len()));
        while let Some(found) = records.next(&head, &mut sweep) {
            if matches!(found, Found::Sweep) {
                if sweep.t >= end {
                    break;
                }
                if let Some(c) = self.column(sweep.t) {
                    c.add(&sweep, &head.plan.signals);
                }
            }
        }
        Ok(self)
    }

    fn json(self) -> Value {
        let (plan, columns) = (&self.head.plan, &self.columns);
        let mut all = Stretch::new(plan.signals.len());
        columns.iter().for_each(|c| all.join(c));
        let row = |k: usize, f: &dyn Fn(&Sum) -> f64| columns.iter().map(|c| if c.sums[k].n > 0 { json!(f(&c.sums[k])) } else { Value::Null }).collect::<Vec<_>>();
        let rows = |k: usize, more: f64, digits: i32| json!({
            "lowest": row(k, &|s| round(f64::from(s.lowest) + more, digits)),
            "mean": row(k, &|s| round(s.mean() + more, digits)),
            "highest": row(k, &|s| round(f64::from(s.highest) + more, digits)),
            "all": all.sums[k].json(more, digits),
        });
        let part = |n: u32, of: &Sum| if of.n > 0 { json!(round(f64::from(n) / f64::from(of.n), 4)) } else { Value::Null };
        let shares = |f: &dyn Fn(&Stretch) -> Value| json!({"share": columns.iter().map(f).collect::<Vec<_>>(), "all": f(&all)});
        let signals: Vec<Value> = plan.signals.iter().zip(&self.starts).enumerate().map(|(i, (s, [level, hz]))| {
            let (k, mut v) = (SUMS * i, s.to_json());
            // Its level counts only while it's there. One that never was has just the highest point in its window
            v["raw"] = json!(level.n == 0);
            v["level"] = rows(k + if level.n > 0 { LEVEL_THERE } else { LEVEL }, plan.add, 2);
            v["there"] = shares(&|c| part(c.sums[k + LEVEL_THERE].n, &c.sums[k]));
            v["over"] = if all.over[i] > 0 { shares(&|c| part(c.over[i], &c.sums[k])) } else { Value::Null };
            v["hz"] = rows(k + HZ, 0.0, 1);
            v["width"] = rows(k + WIDTH, 0.0, 0);
            v["start"] = json!({"level": (level.n > 0).then(|| round(level.mean() + plan.add, 2)), "hz": (hz.n > 0).then(|| round(hz.mean(), 1))});
            v
        }).collect();
        let mut res = self.rest;
        res["from"] = json!(self.from);
        res["step"] = json!(self.step);
        res["sweeps"] = json!(columns.iter().map(|c| c.sweeps).collect::<Vec<_>>());
        res["missed"] = json!(columns.iter().map(|c| c.missed).collect::<Vec<_>>());
        res["noise"] = rows(SUMS * plan.signals.len(), plan.add, 2);
        res["signals"] = signals.into();
        res["in_view"] = json!({"sweeps": all.sweeps, "missed": all.missed, "counted": all.counted, "first": (all.sweeps > 0).then_some(all.from), "last": (all.sweeps > 0).then_some(all.to)});
        res
    }
}

impl Index {
    /// What else there is to know about the time from `from` to `to`. Where events are closer together than `step`, they're one bar.
    fn lists(&self, head: &Head, from: f64, to: f64, step: f64) -> Value {
        let add = head.plan.add;
        let events = || self.events.iter().filter(|(_, e)| e.to >= from && e.from < to);
        let mut bars: Vec<Vec<[f64; 2]>> = vec![vec![]; self.signals.len()];
        let mut sums = vec![(0_u32, 0.0, 0.0); self.signals.len()];
        for (_, e) in events() {
            let (bars, sum) = (&mut bars[e.signal], &mut sums[e.signal]);
            match bars.last_mut().filter(|b| e.from - b[1] < step) {
                Some(b) => b[1] = b[1].max(e.to),
                None => bars.push([e.from, e.to]),
            }
            *sum = (sum.0 + 1, sum.1 + e.to - e.from, f64::max(sum.2, e.to - e.from));
        }
        let shown = |(id, e): (&u32, &Event)| {
            let mut v = e.to_json(*id);
            v["level"] = json!(round(e.level + add, 2));
            v
        };
        json!({
            "began": head.began, "model": head.model, "program": head.program, "settings": head.settings, "total": self.total(), "only_events": head.plan.only_events, "follow": head.plan.follow,
            "add": add, "check": head.plan.check, "reach": self.reach,
            "events": {"count": sums.iter().map(|s| s.0).sum::<u32>(), "list": events().rev().take(LISTED).map(shown).collect::<Vec<_>>(), "bars": bars,
                       "each": sums.iter().map(|(n, all, longest)| json!({"count": n, "time": all, "longest": longest})).collect::<Vec<_>>()},
            "notes": self.notes.iter().map(|(id, (t, text))| json!({"note": id, "t": t, "text": text})).collect::<Vec<_>>(),
            "checks": self.checks, "changes": self.changes, "pictures": self.pictures.len(),
            "breaks": self.breaks.iter().filter(|b| b.1 > from && b.0 < to).take(LISTED).collect::<Vec<_>>(),
        })
    }
}

/// Look something up in a log, whether it's running or not. Its index has to be ready, see `learn`.
fn with_log<T>(logs: &Mutex<Logs>, name: &str, f: impl FnOnce(&Head, &Index) -> T) -> Res<T> {
    let l = lock(logs);
    if let Some(run) = l.run.as_ref().filter(|r| r.name == name) {
        let (found, written) = (f(&run.head, &run.index), run.file.written());
        drop(l);
        written(); // what the index knows may not be in the file yet
        return Ok(found);
    }
    let known = l.known.iter().find(|k| k.0 == name).ok_or(format!("\"{name}\" isn't there any more"))?.1.clone();
    drop(l); // the one that's running goes on
    Ok(f(&known.0, &known.1))
}

/// A part of a log for the chart, in up to `n` columns, and what there is to know about it. Without `from` and `to`, it's all of it.
pub fn view(logs: &Mutex<Logs>, name: &str, from: Option<f64>, to: Option<f64>, n: usize) -> Res<Value> {
    let path = learn(logs, name)?;
    let mut res = with_log(logs, name, |head, index| View::new(head, index, from, to, n))?.read(&path)?.json();
    res["name"] = json!(name);
    res["bytes"] = json!(path.metadata().map_or(0, |m| m.len()));
    res["running"] = json!(lock(logs).running() == Some(name));
    Ok(res)
}

/// The picture of the screen that's next to a moment, as a trace with its settings, and when the ones before and after it are from.
pub fn picture(logs: &Mutex<Logs>, name: &str, t: f64) -> Res<Value> {
    let path = learn(logs, name)?;
    let (head, times, record) = with_log(logs, name, |head, index| {
        let nearest = index.pictures.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).copied();
        let at = nearest.map_or(0.0, |p| p.0);
        let before = index.pictures.iter().map(|p| p.0).filter(|p| *p < at).reduce(f64::max);
        let after = index.pictures.iter().map(|p| p.0).filter(|p| *p > at).reduce(f64::min);
        (head.clone(), (before, after), nearest.map(|p| p.1))
    })?;
    let mut records = Records::open(&path, &head, record.ok_or("there's no picture in this log yet")?)?;
    match records.next(&head, &mut Sweep::empty(head.plan.signals.len())) {
        Some(Found::Text(_, v, data)) if v["picture"].is_object() => {
            let mut res = v["picture"].clone();
            res["t"] = v["t"].clone();
            res["levels"] = data.as_chunks::<2>().0.iter().map(|b| json!(f64::from(i16::from_le_bytes(*b)) / 100.0)).collect();
            (res["prev"], res["next"]) = (json!(times.0), json!(times.1));
            Ok(res)
        }
        _ => Err("that picture can't be read".into()),
    }
}

// ---------- as a table ----------

fn clock(t: f64) -> String {
    chrono::DateTime::from_timestamp_millis(t as i64).map_or(String::new(), |d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S%.3f").to_string())
}

/// Names for the columns of a table: letters, digits and underlines, and no two of them the same.
fn columns(signals: &[Signal]) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for s in signals {
        let plain: String = s.called().chars().map(|c| if c.is_alphanumeric() || c == '.' { c } else { '_' }).collect();
        let name = (1..).map(|n| if n == 1 { plain.clone() } else { format!("{plain}_{n}") }).find(|n| !names.contains(n));
        names.extend(name);
    }
    names
}

fn heading(head: &Head, name: &str) -> String {
    let (p, s) = (&head.plan, &head.settings);
    let mut out = format!("# EasyATE data log {}, {}, began {}\n", name.trim_end_matches(".datalog"), head.model, clock(head.began));
    out += &format!("# {} to {} Hz, RBW {} Hz, VBW {} Hz, sweep {} s, ref {} {}, attenuator {} dB, detector {}\n",
                    s["start"], s["stop"], s["rbw"], s["vbw"], s["sweep"], s["ref"], s["unit"].as_str().unwrap_or("?"), s["att"], s["detector"].as_str().unwrap_or("?"));
    if p.add != 0.0 {
        out += &format!("# all levels include {} dB for what's in front of the analyzer\n", p.add);
    }
    out
}

/// All sweeps of a log as a table, or one line for the sweeps of every so many ms. It's made while it's being sent.
pub struct Csv {
    head: Head,
    names: Vec<String>,
    records: Records,
    sweep: Sweep,
    every: f64,
    /// The sweeps that will be the next line.
    line: Option<Stretch>,
    ready: Vec<u8>,
    sent: usize,
    done: bool,
}

pub fn csv(logs: &Mutex<Logs>, name: &str, every: f64) -> Res<Csv> {
    let path = learn(logs, name)?;
    let head = with_log(logs, name, |head, _| head.clone())?;
    let names = columns(&head.plan.signals);
    let of = |parts: &[&str]| names.iter().flat_map(|n| parts.iter().map(move |p| format!(",{n}_{p}"))).collect::<String>();
    let title = if every > 0.0 {
        format!("time,seconds{},noise_dbm,sweeps,missed,off_top\n", of(&["dbm", "lowest_dbm", "highest_dbm", "hz", "width_hz"]))
    } else {
        format!("time,seconds{},noise_dbm,missed,off_top\n", of(&["dbm", "hz", "width_hz"]))
    };
    let (records, sweep) = (Records::open(&path, &head, 0)?, Sweep::empty(head.plan.signals.len()));
    Ok(Csv { ready: (heading(&head, name) + &title).into_bytes(), names, head, records, sweep, every, line: None, sent: 0, done: false })
}

fn cell(x: Option<f64>, digits: usize) -> String {
    x.map_or_else(|| ",".into(), |x| format!(",{x:.digits$}"))
}

impl Csv {
    fn add(&mut self) {
        let (s, plan) = (&self.sweep, &self.head.plan);
        let mut out = format!("{},{:.3}", clock(s.t), (s.t - self.head.began) / 1e3);
        for r in &s.seen {
            out += &cell(r.map(|r| r.level + plan.add), 2);
            out += &cell(r.and_then(|r| r.f), 0);
            out += &cell(r.and_then(|r| r.width), 0);
        }
        out += &cell(s.noise.map(|n| n + plan.add), 2);
        out += &cell(s.missed.map(f64::from), 0);
        out += &format!(",{}\n", self.off_top(|i| s.seen[i].is_some_and(|r| r.over)));
        self.ready.extend(out.bytes());
    }

    /// The names of the signals that ran off the top of the screen.
    fn off_top(&self, over: impl Fn(usize) -> bool) -> String {
        self.names.iter().enumerate().filter(|(i, _)| over(*i)).map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(" ")
    }

    fn add_line(&mut self) {
        let Some(line) = self.line.take() else { return };
        let (add, mean) = (self.head.plan.add, |s: &Sum| (s.n > 0).then(|| s.mean()));
        let mut out = format!("{},{:.3}", clock(line.from), (line.from - self.head.began) / 1e3);
        for (s, sums) in self.head.plan.signals.iter().zip(line.sums.as_chunks::<SUMS>().0) {
            let level = &sums[LEVEL];
            out += &cell(mean(level).map(|l| l + add), 2);
            out += &cell((level.n > 0).then(|| f64::from(level.lowest) + add), 2);
            out += &cell((level.n > 0).then(|| f64::from(level.highest) + add), 2);
            out += &cell(mean(&sums[HZ]).map(|f| f + s.f), 0);
            out += &cell(mean(&sums[WIDTH]), 0);
        }
        out += &cell(line.sums.last().and_then(mean).map(|n| n + add), 2);
        out += &format!(",{},{},{}\n", line.sweeps, if line.counted > 0 { line.missed.to_string() } else { String::new() }, self.off_top(|i| line.over[i] > 0));
        self.ready.extend(out.bytes());
    }

    /// Some more of it.
    fn go_on(&mut self) {
        for _ in 0..500 {
            match self.records.next(&self.head, &mut self.sweep) {
                Some(Found::Sweep) if self.every > 0.0 => {
                    let part = |t: f64| ((t - self.head.began) / self.every).floor();
                    if self.line.as_ref().is_some_and(|l| part(l.from) != part(self.sweep.t)) {
                        self.add_line();
                    }
                    self.line.get_or_insert_with(|| Stretch::new(self.head.plan.signals.len())).add(&self.sweep, &self.head.plan.signals);
                }
                Some(Found::Sweep) => self.add(),
                Some(Found::Text(..)) => {}
                None => {
                    self.add_line();
                    self.done = true;
                    return;
                }
            }
        }
    }
}

impl Read for Csv {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        while self.sent == self.ready.len() && !self.done {
            self.ready.clear();
            self.sent = 0;
            self.go_on();
        }
        let n = b.len().min(self.ready.len() - self.sent);
        b[..n].copy_from_slice(&self.ready[self.sent..self.sent + n]);
        self.sent += n;
        Ok(n)
    }
}

/// Its events as a table.
pub fn events_csv(logs: &Mutex<Logs>, name: &str) -> Res<String> {
    learn(logs, name)?;
    with_log(logs, name, |head, index| {
        let names = columns(&head.plan.signals);
        let mut out = heading(head, name) + "time,seconds,signal,length_s,dbm,hz,sweeps,goes_on,off_top\n";
        for e in index.events.values() {
            out += &format!("{},{:.3},{},{:.3},{:.2}{},{},{},{}\n", clock(e.from), (e.from - head.began) / 1e3, names[e.signal], (e.to - e.from) / 1e3, e.level + head.plan.add,
                            cell(e.f, 0), e.sweeps, u8::from(e.open), u8::from(e.over));
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::Folder;

    const T0: f64 = 1_700_000_000_000.0;
    /// From one sweep to the next, and from point to point.
    const EVERY: f64 = 80.0;
    const STEP: f64 = 20e6 / 700.0;

    fn scale() -> Scale {
        Scale { start: 905e6, stop: 925e6, reference: 0.0, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" }
    }

    fn details() -> Details {
        Details { rbw: 100e3, vbw: 100e3, sweep: 0.05, att: 10.0, detector: "posi" }
    }

    /// Noise around -70 dBm that's never the same, and signals: their frequency, level and width.
    struct Sky(u64);

    impl Sky {
        fn chance(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }

        fn sweep(&mut self, signals: &[(f64, f64, f64)]) -> Vec<f64> {
            (0..POINTS).map(|i| {
                let noise = -70.0 + 10.0 * (-(1.0 - self.chance()).ln() / 2_f64.ln()).max(1e-3).log10();
                let f = scale().start + i as f64 * STEP;
                // through a filter of 100 kHz
                signals.iter().map(|(at, level, wide)| level - 12.0 * (((f - at).abs() - wide / 2.0).max(0.0) / 100e3).powi(2)).fold(noise, f64::max).max(-80.0)
            }).collect()
        }

        fn read(&mut self, signals: &[(f64, f64, f64)], window: (f64, f64)) -> Reading {
            Trace::new(&scale(), &details(), &self.sweep(signals)).unwrap().read(window, &[]).unwrap()
        }
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() <= by
    }

    fn signal(name: &str, f: f64, limit: Option<f64>) -> Signal {
        Signal { name: name.into(), f, half: 400e3, limit: limit.map(|l| Limit { level: -l.abs(), below: l > 0.0 }) }
    }

    fn plan(signals: Vec<Signal>) -> Plan {
        Plan { signals, only_events: false, follow: true, check: 0.0, hours: 0.0, add: 0.0 }
    }

    fn logs(folder: &Folder) -> Mutex<Logs> {
        Mutex::new(Logs::new(folder.0.clone(), "R3361A".into()))
    }

    fn start(l: &Mutex<Logs>, name: &str, plan: Plan) -> String {
        lock(l).start(name, plan, T0, &scale(), &details()).unwrap()
    }

    /// Sweeps in a row, with what `f` says is on the air at each of them.
    fn run(l: &Mutex<Logs>, sky: &mut Sky, sweeps: std::ops::Range<usize>, f: impl Fn(usize) -> Vec<(f64, f64, f64)>) {
        for i in sweeps {
            lock(l).push(T0 + EVERY * i as f64, &scale(), &details(), &sky.sweep(&f(i)), Some(i as u8));
        }
    }

    /// Until everything is in the file of the log that's running.
    fn written(l: &Mutex<Logs>) {
        let written = lock(l).run.as_ref().unwrap().file.written();
        written();
    }

    #[test]
    fn a_carrier_is_measured_between_the_points() {
        let mut sky = Sky(1);
        for i in 0..200 {
            let f = 915e6 + f64::from(i) * 1234.5;
            let r = sky.read(&[(f, -20.0, 0.0)], (914.6e6, 915.6e6));
            assert!(r.there && near(r.level, -20.0, 0.3) && near(r.f.unwrap(), f, 0.06 * STEP) && near(r.width.unwrap(), 183e3, 5e3), "{i}: {r:?}");
        }
        // one that fills a channel has its middle and its width there, no matter where its top is
        let r = sky.read(&[(911e6, -30.0, 1.5e6)], (909.5e6, 912.5e6));
        assert!(r.there && near(r.f.unwrap(), 911e6, 1e3) && near(r.width.unwrap(), 1.68e6, 5e3), "{r:?}");
    }

    #[test]
    fn weak_ones_and_those_next_door() {
        let mut sky = Sky(2);
        let r = sky.read(&[(915e6, -55.0, 0.0)], (914.6e6, 915.4e6));
        assert!(r.there && near(r.f.unwrap(), 915e6, 0.7 * STEP) && r.width.is_none(), "too weak for its width: {r:?}");
        // the noise alone, in 2,000 sweeps
        let hits = (0..2000).filter(|_| sky.read(&[], (914.6e6, 915.4e6)).there).count();
        assert!(hits <= 1, "{hits}");
        // only the flank of something stronger reaches into the window
        let r = sky.read(&[(915.6e6, -10.0, 0.0)], (914.6e6, 915.4e6));
        assert!(!r.there && r.f.is_none() && r.level > -60.0, "{r:?}");
        // it reaches beyond the window, so nobody knows its middle
        let r = sky.read(&[(915.35e6, -10.0, 0.0)], (914.6e6, 915.4e6));
        assert!(r.there && r.f.is_none() && near(r.level, -10.0, 0.5), "{r:?}");
        // a window without a point in it, one at the edge, and one off the screen
        let trace = Trace::new(&scale(), &details(), &sky.sweep(&[(905.5e6, -20.0, 0.0)])).unwrap();
        assert!(near(trace.read((905.5e6, 905.501e6), &[]).unwrap().level, -20.0, 0.5));
        assert!(trace.read((904e6, 905.8e6), &[]).unwrap().there && trace.read((900e6, 904e6), &[]).is_none() && trace.read((925.1e6, 926e6), &[]).is_none());
        assert!(Trace::new(&Scale { unit: "V", ..scale() }, &details(), &trace.levels).is_none() && Trace::new(&Scale { stop: 905e6, ..scale() }, &details(), &trace.levels).is_none());
        // in other units, it's still dBm
        let other = Trace::new(&Scale { unit: "dBuV", reference: 107.0, ..scale() }, &details(), &trace.levels.iter().map(|l| l + 107.0).collect::<Vec<_>>()).unwrap();
        assert!(near(other.read((905.2e6, 905.8e6), &[]).unwrap().level, -20.0, 0.5));
    }

    /// Two radio stations close together, the second one at the edge of the screen: all that's next to it is the first one.
    #[test]
    fn a_strong_neighbor_is_no_noise() {
        let mut sky = Sky(4);
        let end = scale().stop;
        let (near_one, edge) = ((end - 2.2e6, -20.0, 1e6), (end - 0.6e6, -25.0, 0.2e6));
        let (w, v) = ((end - 1.2e6, end + 0.1e6), (end - 3.2e6, end - 1.2e6));
        for others in [&[w, v][..], &[]] {
            for _ in 0..200 {
                let trace = Trace::new(&scale(), &details(), &sky.sweep(&[near_one, edge])).unwrap();
                assert!(trace.read(w, others).unwrap().there && trace.read(v, others).unwrap().there, "{}", others.len());
            }
            // when it's off the air, its neighbor doesn't make it one
            let hits = (0..2000).filter(|_| Trace::new(&scale(), &details(), &sky.sweep(&[near_one])).unwrap().read(w, others).unwrap().there).count();
            assert!(hits <= 2, "{hits} with {}", others.len());
        }
    }

    #[test]
    fn noise_below_the_screen_is_no_signal() {
        let mut sky = Sky(3);
        let mut read = |down: f64, level: f64| {
            let levels: Vec<f64> = sky.sweep(&[(915e6, level + down, 0.0)]).iter().map(|l| (l - down).max(-80.0)).collect();
            Trace::new(&scale(), &details(), &levels).unwrap().read((914.6e6, 915.4e6), &[]).unwrap()
        };
        let hits = [12.0, 14.0, 25.0].map(|down| (0..1000).filter(|_| read(down, -90.0).there).count());
        assert!(hits.iter().all(|n| *n <= 2), "{hits:?}");
        assert!(read(25.0, -70.0).there && !read(25.0, -77.0).there);
    }

    #[test]
    fn a_sweep_survives_the_file() {
        let signals = [signal("A", 915e6, None), signal("B", 906e6, None), signal("C", 920e6, None), signal("D", 1e6, None)];
        let r = |level, there, f, width| Some(Reading { level, there, over: there && level > 0.0, f, width });
        let s = Sweep { t: T0 + 4e9 + 7.0, missed: Some(12), noise: Some(-71.25), seen: vec![r(-20.13, true, Some(915_012_345.6), Some(182_000.0)), r(-90.0, false, None, None), None, r(4.5, true, Some(2.6e9), None)] };
        let mut back = Sweep::empty(4);
        back.decode(&s.encode(T0, &signals), T0, &signals);
        let width = back.seen[0].unwrap().width.unwrap();
        assert!(near(width, 182e3, 40.0), "{width}");
        back.seen[0].as_mut().unwrap().width = Some(182e3);
        assert!(back.seen[3].unwrap().f.unwrap() < 0.3e9, "no further away than there's room for");
        back.seen[3].as_mut().unwrap().f = Some(2.6e9);
        assert_eq!(back, s);
        let none = Sweep { missed: None, noise: None, ..s.clone() };
        back.decode(&none.encode(T0, &signals), T0, &signals);
        assert_eq!((back.missed, back.noise), (None, None));
        back.decode(&Sweep { missed: Some(100_000), ..s }.encode(T0, &signals), T0, &signals);
        assert_eq!(back.missed, Some(250));
    }

    #[test]
    fn a_log_from_start_to_end() {
        let folder = Folder::new("log");
        let (l, mut sky) = (logs(&folder), Sky(4));
        assert!(lock(&l).status().is_null());
        let name = start(&l, "Warm-up", plan(vec![signal("Pluto", 915e6, None), signal("", 906.875e6, None)]));
        assert_eq!(name, "Warm-up.datalog");
        assert!(lock(&l).start("x", plan(vec![signal("", 915e6, None)]), T0, &scale(), &details()).is_err(), "one at a time");
        // it drifts by 20 kHz and 1 dB, and the other one is only there half of the time
        let air = |i: usize| {
            let k = i as f64 / 3000.0;
            let mut all = vec![(915e6 + 20e3 * k, -20.0 - k, 0.0)];
            all.extend((i % 200 < 100).then_some((906.875e6, -40.0, 0.0)));
            all
        };
        run(&l, &mut sky, 0..3000, air);
        let s = lock(&l).status();
        assert_eq!((&s["name"], &s["sweeps"], &s["missed"], &s["counted"], &s["rate"]), (&json!(name), &json!(3000), &json!(0), &json!(2999), &json!(12.5)), "{s}");
        assert!(near(s["signals"][0]["now"]["level"].as_f64().unwrap(), -21.0, 0.3) && s["signals"][1]["now"]["there"] == false, "{s}");
        written(&l);
        assert_eq!(s["bytes"].as_u64().unwrap(), lock(&l).store.path(&name).unwrap().metadata().unwrap().len());
        assert!(lock(&l).delete(&name).is_err() && lock(&l).rename(&name, "x").is_err());
        let check = |v: Value, running: bool| {
            assert_eq!((&v["running"], &v["total"]["sweeps"], &v["in_view"]["sweeps"], &v["pictures"]), (&json!(running), &json!(3000), &json!(3000), &json!(4)), "{v}");
            let (a, b) = (&v["signals"][0], &v["signals"][1]);
            assert!(near(a["hz"]["mean"][0].as_f64().unwrap(), 0.0, 700.0) && near(a["hz"]["all"]["mean"].as_f64().unwrap(), 10e3, 200.0), "{} {}", a["hz"]["mean"], a["hz"]["all"]);
            assert!(near(a["level"]["all"]["mean"].as_f64().unwrap(), -20.6, 0.15) && near(a["hz"]["all"]["highest"].as_f64().unwrap(), 21e3, 1.5e3), "{} {}", a["level"]["all"], a["hz"]["all"]);
            assert!(near(a["width"]["all"]["mean"].as_f64().unwrap(), 183e3, 3e3) && near(b["level"]["all"]["mean"].as_f64().unwrap(), -40.0, 0.2), "{} {}", a["width"]["all"], b["level"]["all"]);
            assert_eq!((&b["there"]["all"], &b["level"]["all"]["n"], &b["raw"], &a["there"]["all"]), (&json!(0.5), &json!(1500), &json!(false), &json!(1.0)));
            assert!(near(a["start"]["level"].as_f64().unwrap(), -20.0, 0.1) && near(a["start"]["hz"].as_f64().unwrap(), 70.0, 500.0), "{}", a["start"]);
            assert!(near(v["noise"]["all"]["mean"].as_f64().unwrap(), -70.0, 0.2) && v["breaks"] == json!([]));
        };
        check(view(&l, &name, None, None, 100).unwrap(), true);
        lock(&l).stop().unwrap();
        assert!(lock(&l).running().is_none() && lock(&l).status().is_null());
        // from the file alone
        let l = logs(&folder);
        let all = list(&l);
        assert_eq!((&all["list"][0]["name"], &all["list"][0]["total"]["sweeps"], &all["list"][0]["running"], all["list"][1].is_null()), (&json!(name), &json!(3000), &json!(false), true), "{all}");
        check(view(&l, &name, None, None, 100).unwrap(), false);
        // a closer look: every sweep in a column of its own
        let v = view(&l, &name, Some(T0 + 80e3), Some(T0 + 81e3), 500).unwrap();
        assert_eq!((&v["step"], &v["in_view"]["sweeps"], v["sweeps"].as_array().unwrap().len()), (&json!(2.0), &json!(13), 500));
        assert!(view(&l, "other.datalog", None, None, 10).is_err() && view(&l, &name, Some(T0 + 1e9), None, 10).unwrap()["in_view"]["sweeps"] == 0);
        // the screen as it was
        let p = picture(&l, &name, T0 + 100e3).unwrap();
        assert_eq!((&p["t"], &p["start"], &p["prev"], &p["next"], p["levels"].as_array().unwrap().len()), (&json!(T0 + 120e3), &json!(905e6), &json!(T0 + 60e3), &json!(T0 + 180e3), POINTS));
        assert!(near(p["levels"][350].as_f64().unwrap(), -20.5, 0.6), "{}", p["levels"][350]);
        let new = lock(&l).rename(&name, "Night").unwrap();
        assert!(view(&l, &name, None, None, 10).is_err() && view(&l, &new, None, None, 10).is_ok());
        lock(&l).delete(&new).unwrap();
        assert_eq!(list(&l)["list"], json!([]));
    }

    #[test]
    fn what_was_cut_off_is_good_up_to_there() {
        let folder = Folder::new("log-cut");
        let (l, mut sky) = (logs(&folder), Sky(5));
        let name = start(&l, "", plan(vec![signal("A", 915e6, Some(-50.0))]));
        assert!(name.starts_with("log-2"), "{name}");
        run(&l, &mut sky, 0..2000, |i| if i % 100 < 5 { vec![(915e6, -30.0, 0.0)] } else { vec![] });
        // the program was ended the hard way, and the last thing it wrote is only half there
        written(&l);
        let path = lock(&l).store.path(&name).unwrap();
        let mut b = std::fs::read(&path).unwrap();
        b.truncate(b.len() - 7);
        std::fs::write(&path, &b).unwrap();
        let l = logs(&folder);
        let all = list(&l);
        assert_eq!((&all["list"][0]["total"]["sweeps"], &all["list"][0]["total"]["events"]), (&json!(1999), &json!(20)), "{all}");
        let (total, file) = (|| Head::read(&mut File::open(&path).unwrap()).unwrap().total, File::options().write(true).open(&path).unwrap());
        assert_eq!(total(), None, "maybe it's still being copied");
        file.set_modified(SystemTime::now() - Duration::from_secs(100)).unwrap();
        list(&l);
        assert_eq!(total(), Some(all["list"][0]["total"].clone()), "the next time, it's known at once");
        lock(&l).change(&name, json!({"add": 0}).as_object().unwrap()).expect("and it can be changed right away");
        // another file with the same name and length is read as well
        let other = String::from_utf8_lossy(&std::fs::read(&path).unwrap()[..HEAD]).replace("\"name\":\"A\"", "\"name\":\"B\"");
        (&file).write_all(other.as_bytes()).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(50)).unwrap();
        assert_eq!(view(&l, &name, None, None, 100).unwrap()["signals"][0]["name"], "B");
        // if there's more of it than before, it's read again, and until then, nothing is written into it
        std::fs::write(&path, &b[..b.len() / 2]).unwrap();
        assert!(view(&l, &name, None, None, 100).unwrap()["total"]["sweeps"].as_u64().unwrap() < 1100);
        std::fs::write(&path, &b).unwrap();
        assert!(lock(&l).note(&name, None, T0, "too soon").is_err() && path.metadata().unwrap().len() == b.len() as u64);
        assert_eq!(view(&l, &name, None, None, 100).unwrap()["total"]["sweeps"], 1999);
        // a note goes to the end of what's good, and the totals to the beginning
        lock(&l).note(&name, None, T0 + 5e3, " It rained ").unwrap();
        let l = logs(&folder);
        assert_eq!(list(&l)["list"][0]["total"]["notes"], 1);
        let v = view(&l, &name, None, None, 100).unwrap();
        assert_eq!((&v["notes"], &v["total"]["sweeps"]), (&json!([{"note": 0, "t": T0 + 5e3, "text": "It rained"}]), &json!(1999)));
        // other files don't get in the way
        std::fs::write(folder.0.join("x.datalog"), "nothing").unwrap();
        std::fs::write(folder.0.join("y.datalog"), "{\"format\": \"something\"}\n").unwrap();
        assert_eq!(list(&l)["list"].as_array().unwrap().len(), 1);
        assert!(view(&l, "x.datalog", None, None, 10).is_err() && view(&l, "y.datalog", None, None, 10).is_err());
    }

    #[test]
    fn sweeps_that_were_missed_and_breaks() {
        let folder = Folder::new("log-missed");
        let (l, mut sky) = (logs(&folder), Sky(6));
        let name = start(&l, "x", plan(vec![signal("A", 915e6, None)]));
        let mut push = |t: f64, number: Option<u8>| lock(&l).push(T0 + t, &scale(), &details(), &sky.sweep(&[(915e6, -30.0, 0.0)]), number);
        push(0.0, Some(254));
        push(80.0, Some(255));
        push(160.0, Some(255)); // the same one again
        push(320.0, Some(2)); // two in between
        push(400.0, None); // the normal way
        push(700.0, None);
        push(60_000.0, Some(9)); // after a break
        push(50_000.0, Some(10)); // someone has set the clock back
        push(50_080.0, Some(11));
        push(60_500.0, Some(12)); // and it's right again
        lock(&l).stop().unwrap();
        let v = view(&l, &name, None, None, 4000).unwrap();
        assert_eq!((&v["total"]["sweeps"], &v["total"]["missed"], &v["total"]["counted"]), (&json!(9), &json!(2), &json!(5)), "{}", v["total"]);
        assert_eq!((&v["breaks"], &v["total"]["last"]), (&json!([[T0 + 700.0, T0 + 60e3]]), &json!(T0 + 60_500.0)));
    }

    #[test]
    fn what_can_be_counted() {
        assert_eq!((between(7, 8, 71.0, 0.05), between(7, 7, 20.0, 0.05), between(250, 2, 560.0, 0.05)), (Some(0), Some(255), Some(7)));
        assert_eq!(between(7, 24, 1_250.0, 0.05), Some(16)); // the computer was held up
        assert_eq!(between(7, 24, 3_160.0, 0.05), None); // too long, or someone has set the clock
        assert_eq!(between(7, 200, 900.0, 0.05), None); // the analyzer counts from anew
        assert_eq!(between(7, 8, 3_000.0, 2.0), Some(0));
    }

    #[test]
    fn a_window_goes_along() {
        let folder = Folder::new("log-follow");
        let (l, mut sky) = (logs(&folder), Sky(7));
        // 3 MHz in 8 minutes: far beyond the window. On the way, it passes another one that stays
        let air = |i: usize| vec![(915e6 + 500.0 * i as f64, -20.0, 0.0), (920e6, -35.0, 0.0)];
        let name = start(&l, "goes along", plan(vec![signal("A", 915e6, None), signal("B", 920e6, None)]));
        run(&l, &mut sky, 0..6000, air);
        let s = lock(&l).status();
        assert!(near(s["signals"][0]["now"]["f"].as_f64().unwrap(), 918e6, 2e3) && near(s["signals"][0]["window"][0].as_f64().unwrap(), 917.6e6, 10e3), "{s}");
        lock(&l).stop().unwrap();
        assert_eq!(view(&l, &name, None, None, 100).unwrap()["signals"][0]["there"]["all"], 1.0);
        let name = start(&l, "stays", Plan { follow: false, ..plan(vec![signal("A", 915e6, None)]) });
        run(&l, &mut sky, 0..6000, air);
        lock(&l).stop().unwrap();
        let n = view(&l, &name, None, None, 100).unwrap()["signals"][0]["level"]["all"]["n"].as_u64().unwrap();
        assert!((790..=860).contains(&n), "{n}");
        // two windows that touch share what's between them
        lock(&l).start("two", plan(vec![signal("A", 915e6, None), signal("B", 915.5e6, None)]), T0, &scale(), &details()).unwrap();
        assert_eq!(lock(&l).run.as_ref().unwrap().windows(), [(914.6e6, 915.25e6), (915.25e6, 915.9e6)]);
        lock(&l).stop().unwrap();
        assert!(lock(&l).store.path("two.datalog").is_err(), "nothing in it");
    }

    #[test]
    fn events() {
        let folder = Folder::new("log-events");
        let (l, mut sky) = (logs(&folder), Sky(8));
        // the first one counts when it's there, and the second one when it's gone
        let name = start(&l, "x", plan(vec![signal("A", 915e6, Some(-50.0)), signal("B", 920e6, Some(45.0))]));
        let air = |i: usize| {
            let mut all = vec![];
            // 10 sweeps, with one missing. Then one alone, 30 that end at the limit, and one that goes on
            all.extend(match i { 100..=109 if i != 104 => Some(-30.0), 300 => Some(-49.0), 500..=529 => Some(-40.0), 530..=540 => Some(-50.5), 900.. => Some(-35.0 + f64::from(i == 950)), _ => None }.map(|level| (915e6, level, 0.0)));
            all.extend((!(200..260).contains(&i)).then_some((920e6, -20.0, 0.0)));
            all
        };
        run(&l, &mut sky, 0..1000, air);
        let s = lock(&l).status();
        assert_eq!((&s["events"], &s["signals"][0]["event"]), (&json!(5), &json!(true)));
        lock(&l).stop().unwrap();
        for l in [&l, &logs(&folder)] {
            let v = view(l, &name, None, None, 200).unwrap();
            let list = v["events"]["list"].as_array().unwrap();
            let e = |i: usize| (list[4 - i]["signal"].as_u64().unwrap(), (list[4 - i]["from"].as_f64().unwrap() - T0) / EVERY, (list[4 - i]["to"].as_f64().unwrap() - T0) / EVERY, list[4 - i]["sweeps"].as_u64().unwrap(), list[4 - i]["open"] == true);
            assert_eq!([0, 1, 2, 3, 4].map(e), [(0, 100.0, 109.0, 9, false), (1, 200.0, 259.0, 60, false), (0, 300.0, 300.0, 1, false), (0, 500.0, 540.0, 41, false), (0, 900.0, 999.0, 100, true)]);
            assert!(near(list[4]["level"].as_f64().unwrap(), -30.0, 0.3) && near(list[4]["f"].as_f64().unwrap(), 915e6, 3e3) && list[3]["level"].as_f64().unwrap() < -55.0);
            assert_eq!((&list[0]["at"], &list[0]["picture"], &v["events"]["count"], &v["events"]["each"][0]["count"]), (&json!(T0 + 950.0 * EVERY), &json!(true), &json!(5), &json!(4)));
            // its picture is from that sweep
            assert!(near(picture(l, &name, T0 + 950.0 * EVERY).unwrap()["levels"][350].as_f64().unwrap(), -34.0, 0.2));
            // in the chart, some of them are one bar
            assert_eq!(view(l, &name, None, None, 2).unwrap()["events"]["bars"], json!([[[T0 + 8000.0, T0 + 79920.0]], [[T0 + 16000.0, T0 + 20720.0]]]));
            assert_eq!(view(l, &name, Some(T0 + 20e3), Some(T0 + 30e3), 100).unwrap()["events"]["count"], 2);
        }
        let table = events_csv(&l, &name).unwrap();
        let line = table.lines().nth(3).unwrap();
        assert!(line.contains(",8.000,A,0.720,-") && line.ends_with(",9,0,0"), "{table}");
    }

    #[test]
    fn a_view_that_is_too_wide() {
        let folder = Folder::new("datalog-wide");
        let (l, mut sky) = (logs(&folder), Sky(4));
        start(&l, "wide", plan(vec![signal("node", 915e6, Some(-60.0))]));
        // its window is 800 kHz wide. That has to be six points, and as wide as the filter
        for (i, (span, rbw, seen)) in [(20e6, 100e3, true), (90e6, 100e3, true), (95e6, 100e3, false), (2.6e9, 1e6, false), (20e6, 700e3, true), (20e6, 1e6, false), (20e6, 100e3, true)].into_iter().enumerate() {
            let levels = sky.sweep(&[(915e6, -20.0, 0.0)]);
            lock(&l).push(T0 + EVERY * i as f64, &Scale { stop: 905e6 + span, ..scale() }, &Details { rbw, ..details() }, &levels, None);
            let now = lock(&l).status()["signals"][0].clone();
            assert_eq!(!now["now"].is_null(), seen, "{span} {rbw}");
            assert!(seen || now["event"] == false, "an event ends there");
        }
    }

    #[test]
    fn one_that_runs_off_the_top() {
        let folder = Folder::new("log-top");
        let (l, mut sky) = (logs(&folder), Sky(14));
        let name = start(&l, "x", plan(vec![signal("A", 915e6, Some(-10.0)), signal("B", 906e6, None)]));
        // the top line is at 0 dBm. What's a little above that is still right
        let air = |i: usize| vec![(915e6, match i { 50..=59 => 0.5, 100..=149 => 8.0, _ => -20.0 }, 0.0), (906e6, -30.0, 0.0)];
        run(&l, &mut sky, 0..120, air);
        let now = |i: usize| lock(&l).status()["signals"][i]["now"].clone();
        assert_eq!((&now(0)["over"], &now(0)["width"], &now(1)["over"]), (&json!(true), &Value::Null, &json!(false)));
        run(&l, &mut sky, 120..200, air);
        assert_eq!(now(0)["over"], false);
        lock(&l).stop().unwrap();
        for l in [&l, &logs(&folder)] {
            let v = view(l, &name, None, None, 4).unwrap();
            let (a, b) = (&v["signals"][0], &v["signals"][1]);
            assert_eq!((&a["over"]["all"], &a["there"]["all"], &a["width"]["all"]["n"], &a["hz"]["all"]["n"], &b["over"]), (&json!(0.25), &json!(1.0), &json!(150), &json!(200), &Value::Null));
            assert_eq!(a["over"]["share"].as_array().unwrap().iter().filter(|x| x.as_f64() > Some(0.0)).count(), 1);
            let e = |i: usize| (&v["events"]["list"][i]["over"], v["events"]["list"][i]["level"].as_f64().unwrap().round());
            assert_eq!([e(1), e(0)], [(&json!(false), 1.0), (&json!(true), 8.0)]);
            assert_eq!(view(l, &name, Some(T0), Some(T0 + 7e3), 4).unwrap()["signals"][0]["over"], Value::Null);
        }
        let last = |every: f64| {
            let mut table = String::new();
            csv(&l, &name, every).unwrap().read_to_string(&mut table).unwrap();
            table.lines().skip(3).map(|l| l.rsplit(',').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!((last(0.0).iter().filter(|x| *x == "A").count(), last(0.0).iter().filter(|x| x.is_empty()).count(), last(8e3)), (50, 150, vec!["".into(), "A".into()]));
        assert!(events_csv(&l, &name).unwrap().ends_with(",50,0,1\n"));
    }

    #[test]
    fn only_events() {
        let folder = Folder::new("log-only");
        let (l, mut sky) = (logs(&folder), Sky(9));
        let only = |signals| Plan { only_events: true, ..plan(signals) };
        assert!(Plan::from_json(&only(vec![signal("A", 915e6, None)]).to_json()).unwrap_err().contains("limit"));
        let name = start(&l, "x", only(vec![signal("A", 915e6, Some(-50.0)), signal("B", 906e6, None)]));
        // an hour with an event of one sweep, and one of 20
        run(&l, &mut sky, 0..45_000, |i| if i == 20_000 || (30_000..30_020).contains(&i) { vec![(915e6, -30.0, 0.0)] } else { vec![] });
        lock(&l).stop().unwrap();
        let v = view(&l, &name, None, None, 4000).unwrap();
        let sweeps = v["total"]["sweeps"].as_u64().unwrap();
        // 360 in between, and 3 s before and after the two
        assert!((480..=540).contains(&sweeps) && v["events"]["count"] == 2 && v["breaks"] == json!([]), "{sweeps} {}", v["breaks"]);
        assert_eq!((&v["total"]["last"], &v["total"]["missed"]), (&json!(T0 + 44_999.0 * EVERY), &json!(0)));
        let part = view(&l, &name, Some(T0 + 20_000.0 * EVERY - 2900.0), Some(T0 + 20_000.0 * EVERY + 2900.0), 100).unwrap();
        assert_eq!(part["in_view"]["sweeps"], 73);
        assert!(lock(&l).store.path(&name).unwrap().metadata().unwrap().len() < 130_000);
    }

    #[test]
    fn notes_names_and_what_is_in_front() {
        let folder = Folder::new("log-notes");
        let (l, mut sky) = (logs(&folder), Sky(10));
        let name = start(&l, "x", Plan { add: 20.0, ..plan(vec![signal("A", 915e6, Some(-15.0)), signal("B", 906e6, None)]) });
        // the limit is about levels with the 20 dB on top
        run(&l, &mut sky, 0..100, |i| if i > 50 { vec![(915e6, -30.0, 0.0)] } else { vec![(915e6, -40.0, 0.0)] });
        let note = |id: Option<u32>, t: f64, words: &str| lock(&l).note(&name, id, T0 + t, words).unwrap();
        assert_eq!([note(None, 1e3, "One"), note(None, 2e3, "Two"), note(None, 3e3, "Three")], [0, 1, 2]);
        assert_eq!((note(Some(1), 2500.0, "Zwei"), note(Some(0), 0.0, "")), (1, 0));
        lock(&l).change(&name, json!({"names": ["Radio \n1", ""]}).as_object().unwrap()).unwrap();
        // someone puts another attenuator in front of it, and then takes it out again. That makes no events
        for (add, sweeps) in [(40.0, 100..130), (5.0, 130..160), (20.0, 160..200)] {
            lock(&l).change(&name, json!({"add": add}).as_object().unwrap()).unwrap();
            run(&l, &mut sky, sweeps, |_| vec![(915e6, -30.0, 0.0)]);
        }
        let check = |l: &Mutex<Logs>, add: f64| {
            let v = view(l, &name, None, None, 100).unwrap();
            assert_eq!(v["notes"], json!([{"note": 1, "t": T0 + 2500.0, "text": "Zwei"}, {"note": 2, "t": T0 + 3000.0, "text": "Three"}]));
            assert_eq!((&v["signals"][0]["name"], &v["signals"][1]["name"], &v["events"]["count"]), (&json!("Radio  1"), &json!(""), &json!(1)));
            assert!(near(v["signals"][0]["level"]["all"]["highest"].as_f64().unwrap(), add - 30.0, 0.3) && near(v["events"]["list"][0]["level"].as_f64().unwrap(), add - 30.0, 0.3), "{v}");
            assert_eq!((&v["signals"][0]["limit"], &v["add"]), (&json!(add - 35.0), &json!(add)));
        };
        check(&l, 20.0);
        lock(&l).stop().unwrap();
        check(&l, 20.0);
        // later, too
        lock(&l).change(&name, json!({"add": 30}).as_object().unwrap()).unwrap();
        check(&l, 30.0);
        check(&logs(&folder), 30.0);
        assert!(lock(&l).change("y.datalog", &Map::new()).is_err() && lock(&l).note("y.datalog", None, 0.0, "x").is_err());
        let mut table = String::new();
        csv(&l, &name, 0.0).unwrap().read_to_string(&mut table).unwrap();
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!((lines.len(), lines[3]), (204, "time,seconds,Radio__1_dbm,Radio__1_hz,Radio__1_width_hz,906_MHz_dbm,906_MHz_hz,906_MHz_width_hz,noise_dbm,missed,off_top"), "{table}");
        assert!(lines[2].contains("30 dB") && lines[4].split(',').count() == 11 && lines[4].contains(",0.000,") && lines[5].ends_with(",0,"), "{table}");
    }

    #[test]
    fn a_busy_disk_holds_nothing_up() {
        let folder = Folder::new("log-busy");
        let (l, mut sky) = (logs(&folder), Sky(12));
        let name = start(&l, "x", plan(vec![signal("A", 915e6, Some(-50.0))]));
        let slow = |name: &str, busy: u64, room: usize| {
            let mut file = File::options().write(true).open(folder.0.join(name)).unwrap();
            file.seek(SeekFrom::End(0)).unwrap();
            lock(&l).run.as_mut().unwrap().file = Later::new(crate::later::tests::Slow { file, busy: Duration::from_millis(busy), room });
        };
        // each record takes the disk half a second, and the sweeps come without a pause
        slow(&name, 500, usize::MAX);
        let before = Instant::now();
        run(&l, &mut sky, 0..5, |_| vec![(915e6, -30.0, 0.0)]);
        assert!(before.elapsed() < Duration::from_millis(400), "{:?}", before.elapsed());
        // someone who looks at every sweep gets them all, and so does the file
        let v = view(&l, &name, None, None, 1000).unwrap();
        assert_eq!((&v["in_view"]["sweeps"], &v["total"]["sweeps"], &v["breaks"]), (&json!(5), &json!(5), &json!([])));
        assert_eq!(picture(&l, &name, T0).unwrap()["levels"].as_array().unwrap().len(), POINTS);
        lock(&l).stop().unwrap();
        let again = logs(&folder);
        assert_eq!(view(&again, &name, None, None, 1000).unwrap()["in_view"]["sweeps"], 5);
        // and a full one ends the log with a reason
        let name = start(&l, "y", plan(vec![signal("A", 915e6, None)]));
        slow(&name, 0, 3000);
        run(&l, &mut sky, 0..300, |_| vec![(915e6, -30.0, 0.0)]);
        std::thread::sleep(Duration::from_millis(100));
        run(&l, &mut sky, 300..302, |_| vec![(915e6, -30.0, 0.0)]);
        assert!(lock(&l).running().is_none() && lock(&l).status()["error"].as_str().unwrap().starts_with("The data log stopped: "), "{}", lock(&l).status());
        assert!(view(&l, &name, None, None, 1000).unwrap()["in_view"]["sweeps"].as_u64().unwrap() > 10);
    }

    #[test]
    fn a_long_log_has_a_coarser_index() {
        let folder = Folder::new("log-long");
        let l = logs(&folder);
        let mut p = plan(vec![signal("A", 915e6, None)]);
        p.hours = 100.0;
        let name = start(&l, "x", p);
        // without the measuring, which would take long
        let sweep = |i: usize| Sweep { t: T0 + 2000.0 + EVERY * i as f64, missed: Some(u32::from(i % 1000 == 7)), noise: Some(-70.0),
            seen: vec![Some(Reading { level: -20.0 - i as f64 / 1e6, there: true, over: false, f: Some(915e6 + i as f64 / 1e3), width: None })] };
        let n = STRETCHES * SWEEPS as usize + 200;
        {
            let mut logs = lock(&l);
            let run = logs.run.as_mut().unwrap();
            run.last = Some(T0);
            let (record, signals) = (run.index.records, run.head.plan.signals.clone());
            let all: Vec<u8> = (0..n).flat_map(|i| sweep(i).encode(T0, &signals)).collect();
            (0..n).for_each(|i| run.index.add(&sweep(i), record + i as u64));
            run.write(all).unwrap();
        }
        lock(&l).stop().unwrap();
        for l in [&l, &logs(&folder)] {
            let v = view(l, &name, None, None, 1000).unwrap();
            assert_eq!((&v["total"]["sweeps"], &v["in_view"]["sweeps"], &v["total"]["missed"]), (&json!(n), &json!(n), &json!(n.div_ceil(1000))));
            let known = lock(l).known[0].1.clone();
            assert_eq!((known.1.each, known.1.stretches.len()), (2 * SWEEPS, STRETCHES / 2 + 2));
            let hz = &v["signals"][0]["hz"];
            assert!(near(hz["all"]["mean"].as_f64().unwrap(), n as f64 / 2e3, 0.2) && near(hz["mean"][500].as_f64().unwrap(), v["step"].as_f64().unwrap() * 500.5 / EVERY / 1e3, 1.0), "{hz}");
            // closer up, it's every sweep again
            let part = view(l, &name, Some(T0 + 1e8), Some(T0 + 1e8 + 8e3), 1000).unwrap();
            assert_eq!((&part["in_view"]["sweeps"], &part["step"]), (&json!(100), &json!(8.0)));
        }
        let mut table = String::new();
        csv(&l, &name, 3.6e6).unwrap().read_to_string(&mut table).unwrap();
        assert_eq!(table.lines().count(), 3 + (n as f64 * EVERY / 3.6e6).ceil() as usize, "{table}");
    }

    #[test]
    fn it_ends_by_itself() {
        let folder = Folder::new("log-ends");
        let (l, mut sky) = (logs(&folder), Sky(12));
        let name = start(&l, "x", Plan { hours: 0.01, ..plan(vec![signal("A", 915e6, None)]) });
        run(&l, &mut sky, 0..1000, |_| vec![]);
        assert!(lock(&l).running().is_none());
        let v = view(&l, &name, None, None, 10).unwrap();
        assert_eq!(v["total"]["last"], T0 + 36e3);
        // nothing was ever there, so it's just the noise
        let a = &v["signals"][0];
        assert!(a["raw"] == true && a["there"]["all"] == 0.0 && a["start"]["level"].is_null() && near(a["level"]["all"]["mean"].as_f64().unwrap(), -64.0, 2.0), "{a}");
    }

    #[test]
    fn round_steps() {
        for x in [0.13, 1.0, 1.2, 1.21, 7.9, 8.1, 99.0, 100.0, 86_400.0] {
            let s = round_up(x);
            assert!(s >= 0.999 * x && s <= 1.26 * x, "{x}: {s}");
        }
        assert_eq!((round_up(1000.0), round_up(1001.0)), (1000.0, 1200.0));
    }

    #[test]
    fn plans() {
        let v = json!({"signals": [{"name": " A\tb ", "f": 915e6, "half": 1e5, "limit": -40.5, "below": true}, {"f": 1e6, "half": 1e4, "limit": null}], "check": 30, "hours": 8, "add": 30, "follow": false});
        let p = Plan::from_json(&v).unwrap();
        assert_eq!((p.signals[0].name.as_str(), p.signals[0].limit, p.signals[1].limit, p.signals[1].called().as_str()), ("A b", Some(Limit { level: -40.5, below: true }), None, "1 MHz"));
        assert_eq!((p.check, p.hours, p.add, p.follow, p.only_events), (30.0, 8.0, 30.0, false, false));
        assert_eq!(Plan::from_json(&p.to_json()).unwrap(), p);
        for bad in [json!({}), json!({"signals": []}), json!({"signals": [{"f": 915e6}]}), json!({"signals": [{"f": -1, "half": 5}]}), json!({"signals": vec![json!({"f": 1e6, "half": 5}); 9]})] {
            assert!(Plan::from_json(&bad).is_err(), "{bad}");
        }
        let folder = Folder::new("log-plans");
        let l = logs(&folder);
        for (f, unit) in [(904e6, "dBm"), (926e6, "dBm"), (915e6, "V")] {
            assert!(lock(&l).start("x", plan(vec![signal("A", f, None)]), T0, &Scale { unit, ..scale() }, &details()).is_err());
        }
        assert_eq!(lock(&l).store.names().len(), 0);
    }
}
