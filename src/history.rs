//! The waterfall's memory: the last traces with their times, and recordings of them in files.
//!
//! A recording is a row of blocks of equal size. So any moment is quick to find, and a file that was cut off
//! is good up to there. The first block is JSON text about the rest. docs/WATERFALL.md describes the format.
use crate::prologix::Res;
use crate::r3361::{Details, Scale, DETECTORS, POINTS, UNITS};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Traces kept in memory: 40 minutes of the fastest sweeps, in 15 MB.
const KEEP: usize = 10_000;
/// The numbers of a line: its time, then its settings in the order of `Line::encode`.
const NUMBERS: usize = 10;
const BLOCK: usize = 8 * NUMBERS + 4 + 2 * POINTS;
const FORMAT: &str = "EasyATE recording";
const EXTENSION: &str = ".easyate";

/// One sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// When it was done, in ms since 1970.
    pub t: f64,
    pub scale: Scale,
    pub details: Details,
    pub counts: Vec<u16>,
}

impl Line {
    fn encode(&self) -> Vec<u8> {
        let (s, d) = (&self.scale, &self.details);
        let numbers: [f64; NUMBERS] = [self.t, s.start, s.stop, s.reference, s.dbdiv.unwrap_or(0.0), s.ndiv, d.rbw, d.vbw, d.sweep, d.att];
        let place = |list: &[&str], x: &str| list.iter().position(|y| *y == x).map_or(255, |i| i as u8);
        let mut b: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        b.extend([place(&UNITS, s.unit), place(&DETECTORS.map(|d| d.0), d.detector), 0, 0]);
        b.extend(self.counts.iter().flat_map(|c| c.to_le_bytes()));
        b
    }

    fn decode(b: &[u8]) -> Self {
        let n = |i: usize| f64::from_le_bytes(b[8 * i..8 * i + 8].try_into().expect("8 bytes"));
        let (kind, counts) = b[8 * NUMBERS..].split_at(4);
        Self {
            t: n(0),
            scale: Scale { start: n(1), stop: n(2), reference: n(3), dbdiv: Some(n(4)).filter(|d| *d > 0.0), ndiv: n(5), unit: UNITS.get(usize::from(kind[0])).copied().unwrap_or("?") },
            details: Details { rbw: n(6), vbw: n(7), sweep: n(8), att: n(9), detector: DETECTORS.get(usize::from(kind[1])).map_or("?", |d| d.0) },
            counts: counts.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect(),
        }
    }

    /// The same names as in the live trace and the settings, so that the page can show it in their place.
    pub fn json(&self) -> Value {
        let (s, d) = (&self.scale, &self.details);
        json!({"t": self.t, "start": s.start, "stop": s.stop, "ref": s.reference, "dbdiv": s.dbdiv, "ndiv": s.ndiv, "unit": s.unit,
               "rbw": d.rbw, "vbw": d.vbw, "sweep": d.sweep, "att": d.att, "detector": d.detector, "levels": s.levels(&self.counts)})
    }

    /// There's next to nothing above the bottom line of the screen.
    pub fn quiet(&self) -> bool {
        self.counts.iter().filter(|c| **c > 0).count() < 10
    }

    /// The most time before `t` that it stands for. If the line before is older, there was a break.
    fn reach(&self) -> f64 {
        1e3 * (0.7 + 2.0 * self.details.sweep)
    }
}

/// Traces in order of time: those in memory, or those in a file.
pub trait Lines {
    fn len(&self) -> usize;
    fn time(&mut self, i: usize) -> Res<f64>;
    /// Hand out the lines from number `i` on, until `f` has enough.
    fn read(&mut self, i: usize, f: &mut dyn FnMut(&Line) -> bool) -> Res<()>;
}

impl Lines for VecDeque<Line> {
    fn len(&self) -> usize {
        self.len()
    }

    fn time(&mut self, i: usize) -> Res<f64> {
        Ok(self[i].t)
    }

    fn read(&mut self, i: usize, f: &mut dyn FnMut(&Line) -> bool) -> Res<()> {
        self.range(i..).all(f);
        Ok(())
    }
}

/// A recording.
pub struct Tape {
    file: File,
    len: usize,
}

impl Tape {
    fn open(path: &Path) -> Res<Self> {
        let fail = |e: std::io::Error| format!("can't read {}: {e}", path.display());
        let mut file = File::open(path).map_err(fail)?;
        let mut head = vec![0; BLOCK];
        file.read_exact(&mut head).map_err(fail)?;
        let head: Value = serde_json::from_slice(&head).unwrap_or_default();
        if head["format"] != FORMAT || head["block_bytes"] != BLOCK {
            return Err(format!("{} isn't a recording this version can read", path.display()));
        }
        let len = file.metadata().map_err(fail)?.len() as usize / BLOCK - 1;
        Ok(Self { file, len })
    }

    fn seek(&mut self, i: usize) -> Res<()> {
        self.file.seek(SeekFrom::Start(((i + 1) * BLOCK) as u64)).map(|_| ()).map_err(|e| e.to_string())
    }

    fn line(&mut self, i: usize) -> Res<Line> {
        let mut line = None;
        self.read(i, &mut |l| {
            line = Some(l.clone());
            false
        })?;
        line.ok_or("the recording is empty".into())
    }
}

impl Lines for Tape {
    fn len(&self) -> usize {
        self.len
    }

    fn time(&mut self, i: usize) -> Res<f64> {
        self.seek(i)?;
        let mut t = [0; 8];
        self.file.read_exact(&mut t).map_err(|e| e.to_string())?;
        Ok(f64::from_le_bytes(t))
    }

    fn read(&mut self, i: usize, f: &mut dyn FnMut(&Line) -> bool) -> Res<()> {
        self.seek(i)?;
        let mut file = BufReader::with_capacity(64 * BLOCK, &self.file);
        let mut block = vec![0; BLOCK];
        for _ in i..self.len {
            file.read_exact(&mut block).map_err(|e| e.to_string())?;
            if !f(&Line::decode(&block)) {
                break;
            }
        }
        Ok(())
    }
}

/// Number of the first line at or after `t`.
fn find(lines: &mut dyn Lines, t: f64) -> Res<usize> {
    let (mut lo, mut hi) = (0, lines.len());
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        if lines.time(mid)? < t { lo = mid + 1 } else { hi = mid }
    }
    Ok(lo)
}

/// The times of the last line before `t` and of the first one after it.
pub fn around(lines: &mut dyn Lines, t: f64) -> Res<[Option<f64>; 2]> {
    let i = find(lines, t)?;
    let mut time = |i: usize| if i < lines.len() { lines.time(i).map(Some) } else { Ok(None) };
    Ok([time(i.wrapping_sub(1))?, time(i)?])
}

/// `n` rows of `step` ms each, from `from` on. A row holds the highest level of every point in that time,
/// so a short signal stays visible no matter how much time is on the screen.
pub fn rows(lines: &mut dyn Lines, from: f64, step: f64, n: usize) -> Res<Vec<Option<Line>>> {
    let mut rows: Vec<Option<Line>> = vec![None; n];
    let first = find(lines, from)?;
    let mut before = if first > 0 { lines.time(first - 1)? } else { f64::MIN };
    let row_of = |t: f64| ((t - from) / step).floor();
    lines.read(first, &mut |line| {
        let own = row_of(line.t);
        // if rows are shorter than sweeps, it also fills those since the line before
        for row in rows.iter_mut().take(own.min(n as f64) as usize).skip(row_of(before.max(line.t - line.reach())).max(0.0) as usize) {
            row.get_or_insert_with(|| line.clone());
        }
        before = line.t;
        let Some(row) = rows.get_mut(own as usize) else { return false };
        match row {
            Some(r) if r.scale == line.scale => {
                (r.t, r.details) = (line.t, line.details.clone());
                r.counts.iter_mut().zip(&line.counts).for_each(|(a, b)| *a = (*a).max(*b));
            }
            _ => *row = Some(line.clone()),
        }
        true
    })?;
    Ok(rows)
}

/// Of the lines within `step` ms from `from` on, the one with the strongest signal at `f` ± `reach` Hz. So a
/// dot in the picture leads to the moment when the signal was there.
pub fn strongest(lines: &mut dyn Lines, from: f64, step: f64, f: f64, reach: f64) -> Res<Option<Line>> {
    let mut best: Option<(f64, Line)> = None;
    let first = find(lines, from)?;
    lines.read(first, &mut |line| {
        if line.t >= from + step {
            return false;
        }
        let s = &line.scale;
        let point = |f: f64| (f - s.start) / (s.stop - s.start) * (POINTS - 1) as f64;
        let (a, b) = (point(f - reach).round().max(0.0), point(f + reach).round().min((POINTS - 1) as f64));
        if a <= b {
            let level = s.levels(&line.counts[a as usize..=b as usize]).into_iter().fold(f64::MIN, f64::max);
            if best.as_ref().is_none_or(|(l, _)| level > *l) {
                best = Some((level, line.clone()));
            }
        }
        true
    })?;
    Ok(best.map(|b| b.1))
}

/// What to add to dBm for a unit, at 50 ohms. The others have nothing to do with it.
fn above_dbm(unit: &str) -> Option<f64> {
    [("dBm", 0.0), ("dBmV", 46.99), ("dBuV", 106.99), ("dBuV emf", 113.01), ("dBpW", 90.0)].iter().find(|u| u.0 == unit).map(|u| u.1)
}

/// Rows for the page to draw, as little-endian numbers. First, as f64: the time of the first and the last
/// line there is, and the time now. Then, as f64, every row's time, start, stop and RBW, all 0 if there's
/// nothing. Then, as i16, the rows' levels in hundredths of a dB, all in the same `unit`.
pub fn picture(lines: &mut dyn Lines, from: f64, step: f64, n: usize, unit: &str, now: f64) -> Res<Vec<u8>> {
    let len = lines.len();
    let ends = if len > 0 { [lines.time(0)?, lines.time(len - 1)?] } else { [0.0; 2] };
    let rows = rows(lines, from, step, n)?;
    let mut out: Vec<u8> = [ends[0], ends[1], now].iter().flat_map(|x| x.to_le_bytes()).collect();
    for r in &rows {
        out.extend(r.as_ref().map_or([0.0; 4], |l| [l.t, l.scale.start, l.scale.stop, l.details.rbw]).iter().flat_map(|x| x.to_le_bytes()));
    }
    for r in &rows {
        let Some(l) = r else {
            out.resize(out.len() + 2 * POINTS, 0);
            continue;
        };
        let mut levels = l.scale.levels(&l.counts);
        if l.details.detector == "normal" {
            // it puts highs and lows side by side: show the highs only, or there'd be stripes
            let at = |i: usize| levels.get(i).copied();
            levels = (0..levels.len()).map(|i| levels[i].max((at(i.wrapping_sub(1)).unwrap_or(levels[i]) + at(i + 1).unwrap_or(levels[i])) / 2.0)).collect();
        }
        let shift = above_dbm(unit).zip(above_dbm(l.scale.unit)).map_or(0.0, |(to, from)| to - from);
        out.extend(levels.iter().flat_map(|v| (((v + shift) * 100.0).round() as i16).to_le_bytes()));
    }
    Ok(out)
}

/// The recording that's being made.
struct Recording {
    name: String,
    file: File,
    started: f64,
    /// Time of its first line.
    first: Option<f64>,
    lines: usize,
}

pub struct History {
    folder: PathBuf,
    model: String,
    pub ring: VecDeque<Line>,
    rec: Option<Recording>,
    /// Why the last recording ended by itself.
    error: Option<String>,
    /// How far the times are ahead of the computer's clock, because someone has set it back.
    ahead: f64,
    /// The live picture is paused, so that the analyzer's own keys work.
    pub paused: bool,
}

impl History {
    pub fn new(folder: PathBuf, model: String) -> Self {
        Self { folder, model, ring: VecDeque::new(), rec: None, error: None, ahead: 0.0, paused: false }
    }

    /// Whether a line shows exactly the same as the last one.
    pub fn repeats(&self, line: &Line) -> bool {
        self.ring.back().is_some_and(|last| last.counts == line.counts && last.scale == line.scale)
    }

    pub fn push(&mut self, mut line: Line) {
        if let Some(last) = self.ring.back() {
            if line.t > last.t {
                self.ahead = 0.0;
            } else {
                self.ahead = self.ahead.max(last.t + 1.0 - line.t);
                line.t += self.ahead;
            }
        }
        if let Some(rec) = &mut self.rec {
            match rec.file.write_all(&line.encode()) {
                Ok(()) => {
                    rec.first.get_or_insert(line.t);
                    rec.lines += 1;
                }
                Err(e) => {
                    self.error = Some(format!("The recording stopped: {e}"));
                    self.rec = None;
                }
            }
        }
        if self.ring.len() >= KEEP {
            self.ring.pop_front();
        }
        self.ring.push_back(line);
    }

    pub fn status(&self) -> Value {
        let (rec, last) = (self.rec.as_ref(), self.ring.back().map(|l| l.t));
        let first = self.longer().and(rec).and_then(|r| r.first).or_else(|| self.ring.front().map(|l| l.t));
        json!({"on": rec.is_some(), "name": self.recording(), "started": rec.map(|r| r.started), "bytes": rec.map(|r| (r.lines + 1) * BLOCK),
               "first": first, "last": last, "kept": last.zip(self.ring.front()).map(|(t, l)| t - l.t), "full": self.ring.len() >= KEEP, "paused": self.paused, "error": self.error})
    }

    /// The running recording, if it has all that's in memory and more.
    pub fn longer(&self) -> Option<&str> {
        self.rec.as_ref().filter(|r| r.first.zip(self.ring.front()).is_some_and(|(first, kept)| first < kept.t)).map(|r| r.name.as_str())
    }

    /// The name of the recording that's being made.
    pub fn recording(&self) -> Option<&str> {
        self.rec.as_ref().map(|r| r.name.as_str())
    }

    fn create(&self) -> Res<(String, File)> {
        let head = json!({"format": FORMAT, "version": 1, "block_bytes": BLOCK, "points": POINTS, "model": self.model,
                          "program": env!("CARGO_PKG_VERSION"), "units": UNITS, "detectors": DETECTORS.map(|d| d.0)}).to_string();
        let stamp = chrono::Local::now().format("recording-%Y-%m-%d-%H%M%S").to_string();
        let make = || {
            fs::create_dir_all(&self.folder)?;
            let mut names = (1..).map(|n| if n == 1 { format!("{stamp}{EXTENSION}") } else { format!("{stamp}-{n}{EXTENSION}") });
            let (name, mut file) = loop {
                let name = names.next().expect("endless");
                match File::options().write(true).create_new(true).open(self.folder.join(&name)) {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    made => break (name, made?),
                }
            };
            file.write_all(format!("{head:0$}\n", BLOCK - 1).as_bytes())?;
            Ok((name, file))
        };
        make().map_err(|e: std::io::Error| format!("could not save to {}: {e}", self.folder.display()))
    }

    pub fn start(&mut self, now: f64) -> Res<()> {
        if self.rec.is_none() {
            let (name, file) = self.create()?;
            (self.rec, self.error) = (Some(Recording { name, file, started: now, first: None, lines: 0 }), None);
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        self.error = None;
        if let Some(Recording { name, file, lines: 0, .. }) = self.rec.take() {
            drop(file); // Windows can't delete it otherwise
            let _ = fs::remove_file(self.folder.join(name));
        }
    }

    /// Save what's in memory as a recording.
    pub fn save(&self) -> Res<String> {
        if self.ring.is_empty() {
            return Err("there is nothing to save yet".into());
        }
        let (name, file) = self.create()?;
        let mut file = BufWriter::new(file);
        self.ring.iter().try_for_each(|l| file.write_all(&l.encode())).and_then(|()| file.flush()).map_err(|e| format!("could not save {name}: {e}"))?;
        Ok(name)
    }

    pub fn list(&self) -> Value {
        let entry = |name: String| {
            let path = self.folder.join(&name);
            let mut tape = Tape::open(&path).ok()?;
            let (first, last) = if tape.len > 0 { (tape.line(0).ok()?, tape.line(tape.len - 1).ok()?) } else { return None };
            Some(json!({"name": name, "first": first.t, "last": last.t, "start": first.scale.start, "stop": first.scale.stop,
                        "same": (first.scale.start, first.scale.stop) == (last.scale.start, last.scale.stop), "bytes": (tape.len + 1) * BLOCK}))
        };
        let mut all: Vec<Value> = self.names().into_iter().filter_map(entry).collect();
        all.sort_by(|a, b| b["first"].as_f64().partial_cmp(&a["first"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        json!({"folder": self.folder.display().to_string(), "list": all, "rec": self.status()})
    }

    fn names(&self) -> Vec<String> {
        fs::read_dir(&self.folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(EXTENSION)).collect()
    }

    /// Only for names that are in the folder, so that a request can't reach any other file.
    pub fn path(&self, name: &str) -> Res<PathBuf> {
        if self.names().iter().any(|n| n == name) { Ok(self.folder.join(name)) } else { Err(format!("there is no recording \"{name}\"")) }
    }

    pub fn open(&self, name: &str) -> Res<Tape> {
        Tape::open(&self.path(name)?)
    }

    fn at_rest(&self, name: &str) -> Res<PathBuf> {
        if self.recording() == Some(name) { Err("stop the recording first".into()) } else { self.path(name) }
    }

    pub fn delete(&self, name: &str) -> Res<()> {
        fs::remove_file(self.at_rest(name)?).map_err(|e| format!("could not delete {name}: {e}"))
    }

    pub fn rename(&self, name: &str, to: &str) -> Res<String> {
        let old = self.at_rest(name)?;
        // characters that some system doesn't allow in a file name
        let to: String = to.trim().trim_end_matches(EXTENSION).chars().filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c)).take(80).collect();
        let to = to.trim().trim_matches('.');
        if to.is_empty() {
            return Err("that name can't be used".into());
        }
        let to = format!("{to}{EXTENSION}");
        if to != name {
            if self.folder.join(&to).exists() {
                return Err(format!("there already is a recording \"{to}\""));
            }
            fs::rename(old, self.folder.join(&to)).map_err(|e| format!("could not rename {name}: {e}"))?;
        }
        Ok(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: f64, start: f64, at: &[(usize, u16)]) -> Line {
        let mut counts = vec![20; POINTS];
        at.iter().for_each(|&(i, c)| counts[i] = c);
        // no two sweeps are the same
        counts[POINTS - 1] = 21 + (t / 100.0) as u16 % 7;
        Line {
            t,
            scale: Scale { start, stop: start + 7e6, reference: -20.0, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" },
            details: Details { rbw: 1e4, vbw: 1e4, sweep: 0.05, att: 10.0, detector: "posi" },
            counts,
        }
    }

    /// A folder of its own for every test, gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let f = std::env::temp_dir().join(format!("easyate-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&f);
            Self(f)
        }

        fn history(&self) -> History {
            History::new(self.0.clone(), "R3361A".into())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_recording_comes_back_as_it_was() {
        let folder = Folder::new("same");
        let mut h = folder.history();
        h.push(line(500.0, 1e6, &[]));
        h.start(900.0).unwrap();
        let mut odd = line(1300.0, 88.123e6, &[(300, 812)]);
        (odd.scale.dbdiv, odd.scale.ndiv, odd.scale.unit) = (None, 12.0, "dBuV");
        odd.details = Details { rbw: 30.0, vbw: 10.0, sweep: 1000.0, att: 50.0, detector: "normal" };
        let sent = [line(1000.0, 1e6, &[(5, 300)]), odd];
        sent.iter().for_each(|l| h.push(l.clone()));
        let name = h.recording().unwrap().to_string();
        h.stop();
        h.push(line(1600.0, 1e6, &[]));

        let mut tape = h.open(&name).unwrap();
        let mut got = vec![];
        tape.read(0, &mut |l| { got.push(l.clone()); true }).unwrap();
        assert_eq!(got, sent);
        h.save().unwrap();
        let list = h.list();
        assert_eq!(list["list"].as_array().unwrap().len(), 2);
        assert_eq!((&list["list"][0]["first"], &list["list"][0]["same"]), (&json!(1000.0), &json!(false)));

        // cut off in the middle of a line, for example because the computer crashed
        let path = h.path(&name).unwrap();
        let whole = fs::read(&path).unwrap();
        assert_eq!(whole.len(), 3 * BLOCK);
        fs::write(&path, &whole[..3 * BLOCK - 7]).unwrap();
        assert_eq!(h.open(&name).unwrap().len(), 1);
    }

    #[test]
    fn short_signals_stay_visible_at_any_time_scale() {
        let mut lines: VecDeque<Line> = (0..400).map(|i| line(1e6 + 250.0 * f64::from(i), 1e6, if i == 123 { &[(350, 380)] } else { &[] })).collect();
        for step in [50.0, 250.0, 1000.0, 7000.0, 60000.0] {
            let n = (399.0 * 250.0 / step) as usize + 1;
            let r = rows(&mut lines, 1e6, step, n).unwrap();
            assert!(r.iter().all(Option::is_some), "{step} ms: a hole");
            let with: Vec<usize> = (0..n).filter(|&k| r[k].as_ref().unwrap().counts[350] == 380).collect();
            // in the row it was done in, and at most in those back to the line before
            assert_eq!(*with.last().unwrap(), (123.0 * 250.0 / step) as usize, "{step} ms");
            assert!(with.len() as f64 <= (250.0 / step).max(1.0), "{step} ms: in {} rows", with.len());
        }
    }

    #[test]
    fn a_dot_leads_to_the_moment_of_its_signal() {
        let mut lines: VecDeque<Line> = (0..400).map(|i| line(1e6 + 250.0 * f64::from(i), 1e6, match i { 123 => &[(350, 380)], 130 => &[(100, 390)], _ => &[] })).collect();
        // point 350 is at 4.5 MHz, point 100 at 2 MHz
        let mut at = |from: f64, step: f64, f: f64| strongest(&mut lines, from, step, f, 5e4).unwrap().map(|l| l.t);
        assert_eq!(at(1e6, 1e5, 4.53e6), Some(1e6 + 123.0 * 250.0));
        assert_eq!(at(1e6, 1e5, 2.0e6), Some(1e6 + 130.0 * 250.0));
        assert_eq!(at(1e6 + 124.0 * 250.0, 1e5, 4.5e6), Some(1e6 + 124.0 * 250.0), "it was over by then");
        assert_eq!((at(1e6, 1e5, 20e6), at(5e6, 1e5, 2e6)), (None, None));
    }

    #[test]
    fn breaks_and_changes_show() {
        let mut lines: VecDeque<Line> = [line(1000.0, 1e6, &[]), line(1250.0, 1e6, &[(9, 90)]), line(9000.0, 5e6, &[])].into();
        let starts: Vec<f64> = rows(&mut lines, 0.0, 250.0, 40).unwrap().iter().map(|r| r.as_ref().map_or(0.0, |l| l.scale.start)).collect();
        // a line stands for 0.8 s at most, and nothing for the break
        let expected = |row| match row { 0..=5 => 1e6, 32..=36 => 5e6, _ => 0.0 };
        assert_eq!(starts, (0..40).map(expected).collect::<Vec<_>>());
        // two ranges in one row: the later one counts
        let r = rows(&mut lines, 0.0, 1e4, 1).unwrap();
        assert_eq!(r[0].as_ref().unwrap().scale.start, 5e6);
        for (t, expected) in [(500.0, [None, Some(1000.0)]), (4000.0, [Some(1250.0), Some(9000.0)]), (9001.0, [Some(9000.0), None])] {
            assert_eq!(around(&mut lines, t).unwrap(), expected);
        }
        assert_eq!(rows(&mut VecDeque::new(), 0.0, 250.0, 3).unwrap(), [None, None, None]);
    }

    #[test]
    fn the_picture_has_the_documented_layout() {
        let mut comb = line(1000.0, 1e6, &[]);
        comb.details.detector = "normal";
        comb.counts = (0..POINTS as u16).map(|i| if i % 2 == 0 { 100 } else { 60 }).collect();
        let b = picture(&mut VecDeque::from([comb]), 900.0, 200.0, 2, "dBuV", 77.0).unwrap();
        let f = |i: usize| f64::from_le_bytes(b[8 * i..8 * i + 8].try_into().unwrap());
        assert_eq!([f(0), f(1), f(2)], [1000.0, 1000.0, 77.0]);
        assert_eq!([f(3), f(4), f(5), f(6), f(7)], [1000.0, 1e6, 8e6, 1e4, 0.0]);
        assert_eq!(b.len(), 8 * 11 + 2 * 2 * POINTS);
        let level = |i: usize| i16::from_le_bytes(b[88 + 2 * i..90 + 2 * i].try_into().unwrap());
        assert_eq!([level(0), level(1), level(350), level(351)], [-8000 + 10699; 4], "only the highs count");
    }

    #[test]
    fn time_only_goes_forward_and_old_lines_go() {
        let folder = Folder::new("old");
        let mut h = folder.history();
        h.push(line(20000.0, 1e6, &[]));
        // the clock is set back by 10 s: time goes on evenly, and is right again once the clock is ahead
        for t in [20200.0, 11400.0, 11700.0, 12000.0, 25000.0] {
            h.push(line(t, 1e6, &[]));
        }
        assert_eq!(h.ring.iter().map(|l| l.t).collect::<Vec<_>>(), [20000.0, 20200.0, 20201.0, 20501.0, 20801.0, 25000.0]);
        h.start(0.0).unwrap();
        h.push(line(30100.0, 1e6, &[]));
        assert_eq!((h.longer(), &h.status()["first"], &h.status()["full"]), (None, &json!(20000.0), &json!(false)));
        for i in 1..=KEEP {
            h.push(line(30100.0 + 100.0 * i as f64, 1e6, &[]));
        }
        assert_eq!((h.ring.len(), h.ring[0].t), (KEEP, 30200.0));
        // now, only the recording still has the first line
        assert_eq!((h.longer(), &h.status()["first"], &h.status()["full"]), (h.recording(), &json!(30100.0), &json!(true)));
        assert_eq!(h.open(h.longer().unwrap()).unwrap().len(), KEEP + 1);
        h.stop();
        assert_eq!((h.longer(), &h.status()["first"]), (None, &json!(30200.0)));
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        let folder = Folder::new("names");
        let mut h = folder.history();
        h.start(0.0).unwrap();
        h.push(line(1000.0, 1e6, &[]));
        let name = h.recording().unwrap().to_string();
        assert!(h.delete(&name).is_err() && h.rename(&name, "x").is_err(), "it's still being made");
        h.stop();
        fs::write(folder.0.join("secret.txt"), "x").unwrap();
        for bad in ["secret.txt", "../secret.easyate", "/etc/passwd", "", "."] {
            assert!(h.open(bad).is_err() && h.delete(bad).is_err(), "{bad}");
        }
        assert!(h.rename(&name, " .. ").is_err() && h.rename(&name, "/").is_err());
        let new = h.rename(&name, " ../Night: 915 MHz? ").unwrap();
        assert_eq!(new, "Night 915 MHz.easyate");
        assert!(h.open(&new).is_ok() && h.open(&name).is_err());
        let other = h.save().unwrap();
        assert!(h.rename(&other, "Night 915 MHz").is_err(), "must not replace another one");
        h.delete(&new).unwrap();
        assert!(h.open(&new).is_err());
        // one without a single line isn't worth keeping
        let before = h.names().len();
        h.start(0.0).unwrap();
        assert_eq!(h.names().len(), before + 1);
        h.stop();
        assert_eq!((h.names().len(), h.recording()), (before, None));
    }
}
