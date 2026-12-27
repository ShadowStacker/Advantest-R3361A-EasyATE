//! The survey: a wide range in small pieces, joined into one picture that shows far more detail than a single sweep.
//!
//! A file with one begins with a line of JSON text about it. Then come the levels as 16-bit numbers, little-endian, in
//! 1/100 dB: one for every `step` Hz from `start` on. docs/SURVEY.md describes that.
use crate::calwizard::lock;
use crate::console::Source;
use crate::guard::Seen;
use crate::measure::{settle, stop_in, Limits, Stop, ATT, REF};
use crate::prologix::Res;
use crate::r3361::{freq_code, status, R3361};
use crate::ruler::{center_code, Ruler, TEST_HZ};
use crate::saved::Setup;
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

const FORMAT: &str = "EasyATE survey";
/// Stands for "not measured".
const NOTHING: i16 = i16::MIN;
/// The analyzer's own choice would be 1 kHz for the fine one. That lowers the noise by 1.4 dB, but takes three times as long.
const VBW: f64 = 10e3;

/// How closely to look.
struct Detail {
    name: &'static str,
    /// What one sweep is for.
    piece: f64,
    rbw: f64,
    /// From point to point in the joined picture. That's a little more than in a sweep, so that no point stays empty.
    step: f64,
}

const DETAILS: [Detail; 3] = [
    Detail { name: "quick", piece: 20e6, rbw: 30e3, step: 30e3 },
    Detail { name: "normal", piece: 10e6, rbw: 10e3, step: 15e3 },
    Detail { name: "fine", piece: 5e6, rbw: 3e3, step: 7.5e3 },
];

/// Surveys begin at a multiple of this. So they all have the same points, whatever their range, and the center of every
/// piece is a number that the analyzer doesn't round.
const GRID: f64 = 300e3;

impl Detail {
    /// Sweeps reach 2% beyond their piece on either side, because the analyzer's frequencies aren't exact.
    fn span(&self) -> f64 {
        1.04 * self.piece
    }
}

pub struct Plan {
    detail: &'static Detail,
    start: f64,
    stop: f64,
}

impl Plan {
    /// `max`: the analyzer's highest frequency.
    pub fn new(detail: &str, start: f64, stop: f64, max: f64) -> Res<Self> {
        let detail = DETAILS.iter().find(|d| d.name == detail).ok_or(format!("unknown detail \"{detail}\""))?;
        if !(start >= 0.0 && start < stop && stop <= max) {
            return Err(format!("the range must be between 0 and {} GHz", max / 1e9));
        }
        let (start, stop) = ((start / GRID).floor() * GRID, (stop / detail.step + 1e-6).floor() * detail.step);
        if stop - start < 1.5 * detail.piece {
            return Err("that range fits into a single sweep, so the live picture shows just as much".into());
        }
        Ok(Self { detail, start, stop })
    }

    fn pieces(&self) -> usize {
        ((self.stop - self.start) / self.detail.piece - 0.01).ceil() as usize // a few points more fit into the last one
    }

    fn points(&self) -> usize {
        ((self.stop - self.start) / self.detail.step).round() as usize + 1
    }

    /// How many points are done after `n` pieces.
    fn done(&self, n: usize) -> usize {
        if n < self.pieces() { (n as f64 * self.detail.piece / self.detail.step) as usize } else { self.points() }
    }
}

struct Job {
    state: &'static str,
    plan: Plan,
    levels: Vec<i16>,
    /// Pieces.
    done: usize,
    /// When the first piece began.
    sweeping: Option<Instant>,
    /// What's only known on the way, for the file.
    more: Map<String, Value>,
    error: Option<String>,
    /// The file it was saved in.
    name: Option<String>,
}

pub struct Survey {
    pub store: Store,
    job: Mutex<Option<Job>>,
    cancel: AtomicBool,
}

impl Survey {
    pub fn new(folder: PathBuf) -> Self {
        Self { store: Store::new(folder, "survey", ".survey"), job: Mutex::default(), cancel: AtomicBool::new(false) }
    }

    pub fn running(&self) -> bool {
        lock(&self.job).as_ref().is_some_and(|j| j.state == "running")
    }

    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// From now on it counts as running. `work` has to follow.
    pub fn begin(&self, plan: Plan) {
        self.cancel.store(false, Ordering::Relaxed);
        let levels = vec![NOTHING; plan.points()];
        *lock(&self.job) = Some(Job { state: "running", plan, levels, done: 0, sweeping: None, more: Map::new(), error: None, name: None });
    }

    fn with_job<T>(&self, f: impl FnOnce(&mut Job) -> T) -> T {
        f(lock(&self.job).as_mut().expect("`begin` was called"))
    }

    /// How far it is. `from`: also the levels, from this one on.
    pub fn progress(&self, from: Option<usize>) -> Value {
        let job = lock(&self.job);
        let Some(j) = job.as_ref() else { return json!({"state": "idle"}) };
        let (d, all) = (j.plan.detail, j.plan.pieces());
        let left = j.sweeping.filter(|_| j.done > 0 && j.state == "running").map(|t| (t.elapsed().as_secs_f64() / j.done as f64 * (all - j.done) as f64).round());
        let mut v = json!({"state": j.state, "detail": d.name, "start": j.plan.start, "stop": j.plan.stop, "step": d.step, "rbw": d.rbw, "ref": REF, "att": ATT,
                           "share": j.done as f64 / all as f64, "left": left, "trouble": j.error, "name": j.name});
        v.as_object_mut().expect("an object").extend(j.more.clone());
        if let Some(from) = from {
            let done = j.plan.done(j.done);
            let from = from.min(done);
            v["from"] = json!(from);
            v["levels"] = json!(j.levels[from..done]);
        }
        v
    }

    /// Make the survey and save it, no matter how far it gets. The analyzer has nothing else to do meanwhile, and gets its
    /// settings back at the end. `floor` and `judge` are for the `Limits`. Returns the settings if they couldn't be put back.
    pub fn work(&self, sa: &mut R3361, floor: f64, judge: &dyn Fn(Seen, f64) -> Option<(f64, String)>, now: &dyn Fn() -> f64) -> Option<Setup> {
        sa.source = Source::Survey;
        let began = now();
        let mut left = None;
        let limits = Limits { floor, judge, cancelled: &|| self.cancelled() };
        let res = catch_unwind(AssertUnwindSafe(|| self.measure(sa, &limits, &mut left))).unwrap_or_else(|_| Err("internal error, see the console".into()));
        let _ = sa.local();
        let mut errors: Vec<String> = res.err().into_iter().collect();
        let mut job = lock(&self.job);
        let j = job.as_mut().expect("`begin` was called");
        let (d, points) = (j.plan.detail, j.plan.done(j.done));
        if points > 0 {
            let mut head = json!({"format": FORMAT, "version": 1, "program": env!("CARGO_PKG_VERSION"), "began": began, "ended": now(), "detail": d.name, "whole": j.done == j.plan.pieces(),
                                  "start": j.plan.start, "stop": j.plan.start + (points - 1) as f64 * d.step, "step": d.step, "points": points, "unit": "dBm", "per_db": 100,
                                  "rbw": d.rbw, "ref": REF, "att": ATT, "detector": "posi"});
            head.as_object_mut().expect("an object").append(&mut j.more);
            match self.save(&head, &j.levels[..points]) {
                Ok(name) => j.name = Some(name),
                Err(e) => errors.push(e),
            }
        }
        j.error = errors.into_iter().next();
        j.state = if j.error.is_some() { "error" } else if self.cancelled() { "stopped" } else { "done" };
        left
    }

    /// `left`: the settings from before, for as long as they aren't back.
    fn measure(&self, sa: &mut R3361, limits: &Limits, left: &mut Option<Setup>) -> Res<()> {
        if limits.floor > ATT {
            return Err("a transmitter is connected, and a survey needs the attenuator at 10 dB".into());
        }
        limits.with_settings_back(sa, left, |sa, before| {
            self.with_job(|j| j.more.insert("model".into(), json!(before.main.model)));
            limits.look_first(sa, before)?;
            self.sweep_all(sa, before, limits)
        }).map(|_| ())
    }

    fn sweep_all(&self, sa: &mut R3361, before: &Setup, limits: &Limits) -> Result<(), Stop> {
        let (d, start, stop, pieces) = self.with_job(|j| (j.plan.detail, j.plan.start, j.plan.stop, j.plan.pieces()));
        let span = d.span();
        before.changed(|s| {
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, REF);
            (s.center, s.span, s.span_mode) = (TEST_HZ, span, "linear");
            (s.att, s.att_auto) = (ATT, false);
            (s.rbw, s.rbw_auto, s.vbw, s.vbw_auto, s.sweep_auto) = (d.rbw, false, VBW, false, true);
            (s.detector, s.trigger, s.cal) = ("posi", "single", true);
        }).apply(sa, ATT, false)?;
        settle(sa)?;
        limits.sweep(sa, "")?; // this one may still be from before the signal was there
        // on the way to every piece, stop in a narrow view, see `LOCKS`. With the same bandwidths, that's quicker
        let (narrow, wide) = (format!("SP{}", freq_code((100.0 * d.rbw).min(1e6))), format!("SP{}", freq_code(span)));
        let ruler = Ruler::measure(span, 20.0, |code| {
            (0..2).map(|_| {
                stop_in(sa, &format!("{code} {narrow}"))?;
                limits.sweep(sa, &wide)
            }).collect()
        })?;
        sa.cal_signal(false)?;
        self.with_job(|j| {
            j.sweeping = Some(Instant::now());
            j.more.extend([("vbw".into(), json!(VBW)), ("sweep".into(), json!(sa.sweep)), ("ruler".into(), json!(ruler.map(Ruler::to_json)))]);
        });
        let ruler = ruler.unwrap_or(Ruler::NONE);
        for n in 0..pieces {
            let center = start + (n as f64 + 0.5) * d.piece;
            stop_in(sa, &format!("{} {narrow}", center_code(center)))?;
            let levels = limits.careful_sweep(sa, &wide, (center - span / 2.0, center + span / 2.0), d.rbw)?;
            if sa.last_status & status::UNCAL != 0 {
                self.with_job(|j| j.more.insert("uncal".into(), json!(true)));
            }
            self.with_job(|j| {
                for (i, l) in levels.iter().enumerate() {
                    let at = (center + ruler.offset(i as f64, span) - start) / d.step;
                    if (-0.5..(stop - start) / d.step + 0.5).contains(&at) {
                        let p = &mut j.levels[at.round() as usize];
                        *p = (*p).max((l * 100.0).round() as i16);
                    }
                }
                // now and then, no point of a sweep falls on one of these
                for i in j.plan.done(n)..j.plan.done(n + 1) {
                    if j.levels[i] == NOTHING {
                        j.levels[i] = j.levels[i.saturating_sub(1)];
                    }
                }
                j.done = n + 1;
            });
        }
        Ok(())
    }

    fn save(&self, head: &Value, levels: &[i16]) -> Res<String> {
        let (name, mut file) = self.store.create()?;
        let mut all = format!("{head}\n").into_bytes();
        all.extend(levels.iter().flat_map(|l| l.to_le_bytes()));
        file.write_all(&all).map_err(|e| format!("could not save {name}: {e}"))?;
        Ok(name)
    }

    /// The first line of every file, the newest first.
    pub fn list(&self) -> Value {
        let entry = |name: String| {
            let file = File::open(self.store.path(&name).ok()?).ok()?;
            let bytes = file.metadata().ok()?.len();
            let mut line = vec![];
            BufReader::new(file.take(1 << 16)).read_until(b'\n', &mut line).ok()?;
            let mut head: Value = serde_json::from_slice(&line).ok().filter(|h: &Value| h["format"] == FORMAT)?;
            (head["name"], head["bytes"]) = (json!(name), json!(bytes));
            Some(head)
        };
        let mut all: Vec<Value> = self.store.names().into_iter().filter_map(entry).collect();
        all.sort_by(|a, b| b["began"].as_f64().partial_cmp(&a["began"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        json!({"folder": self.store.folder.display().to_string(), "list": all})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};
    use crate::r3361::POINTS;
    use crate::ruler::TEST_DBM;
    use crate::store::tests::Folder;
    use std::sync::Arc;

    /// Its frequency scale is stretched and shifted, as the real one's is.
    const REAL: Ruler = Ruler { stretch: 1.009, shift: -0.002 };

    /// What the analyzer sees. `signals`: frequency and level.
    fn trace(a: &Air, signals: &[(f64, f64)]) -> Vec<f64> {
        let signals = if a.of("CL") == 1.0 { &[(TEST_HZ, TEST_DBM)] } else { signals };
        (0..POINTS).map(|i| {
            let f = a.of("CF") - a.tuned.1 + REAL.offset(i as f64, a.of("SP"));
            signals.iter().map(|(at, l)| l - a.filter(f, *at)).fold(a.noise(i), f64::max)
        }).collect()
    }

    /// Make a survey of a range. Returns its first line, its levels, and the analyzer afterwards.
    /// `att`: the attenuator before.
    fn run(folder: &Folder, range: (f64, f64), signals: &[(f64, f64)], att: f64, stop_after: usize) -> (Arc<Survey>, Value, Vec<f64>, Arc<Mutex<Air>>) {
        let survey = Arc::new(Survey::new(folder.0.clone()));
        let (signals, stop) = (signals.to_vec(), survey.clone());
        let (mut sa, air) = analyzer(att, move |a| trace(a, &signals));
        lock(&air).on_sweep = Box::new(move |n| if n == stop_after { stop.stop() });
        survey.begin(Plan::new("normal", range.0, range.1, 2.6e9).unwrap());
        assert!(survey.running());
        let judge = |seen: Seen, att: f64| guard::react(seen, att).map(|r| (r.att, r.text));
        survey.work(&mut sa, 10.0, &judge, &|| 1.0);
        assert!(!survey.running());
        let Some(name) = survey.progress(None)["name"].as_str().map(String::from) else { return (survey, Value::Null, vec![], air) };
        let file = std::fs::read(survey.store.path(&name).unwrap()).unwrap();
        let end = file.iter().position(|b| *b == b'\n').unwrap();
        let levels = file[end + 1..].as_chunks::<2>().0.iter().map(|b| f64::from(i16::from_le_bytes(*b)) / 100.0).collect();
        (survey, serde_json::from_slice(&file[..end]).unwrap(), levels, air)
    }

    /// The strongest point near a frequency, and its level.
    fn at(head: &Value, levels: &[f64], f: f64) -> (f64, f64) {
        let (start, step) = (head["start"].as_f64().unwrap(), head["step"].as_f64().unwrap());
        let i = ((f - start) / step).round() as usize;
        let best = (i.saturating_sub(5)..(i + 6).min(levels.len())).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap();
        (start + best as f64 * step, levels[best])
    }

    #[test]
    fn pieces_become_one_picture() {
        let folder = Folder::new("survey");
        // in the middle of a piece, where two of them meet, and at the very end
        let signals = [(93.1e6, -40.0), (98.0e6, -60.0), (108.0e6, -50.0), (117.9e6, -70.0)];
        let (survey, head, levels, air) = run(&folder, (88e6, 118e6), &signals, 20.0, 0);
        let j = survey.progress(Some(0));
        assert_eq!((j["state"].as_str(), j["share"].as_f64(), j["trouble"].is_null()), (Some("done"), Some(1.0), true), "{j}");
        assert_eq!((head["whole"].as_bool(), head["points"].as_u64(), j["levels"].as_array().unwrap().len()), (Some(true), Some(levels.len() as u64), levels.len()));
        assert_eq!((head["start"].as_f64(), head["stop"].as_f64()), (Some(87.9e6), Some(117.99e6)));
        assert!(levels.iter().all(|l| (-93.0..=-39.0).contains(l)), "every point was measured");
        for (f, l) in signals {
            let (found, level) = at(&head, &levels, f);
            assert!((found - f).abs() <= 15e3 && (level - l).abs() < 0.5, "{f}: {found}, {level}");
        }
        // it corrects the analyzer's frequency scale
        let ruler = [&head["ruler"][0], &head["ruler"][1]].map(|v| v.as_f64().unwrap());
        assert!((ruler[0] - REAL.stretch).abs() < 1e-3 && (ruler[1] - REAL.shift).abs() < 1e-3, "{ruler:?}");
        // and puts everything back
        let a = lock(&air);
        assert_eq!(["CF", "SP", "RE", "AT", "RB", "CL", "TM"].map(|k| a.set[k]), [1e9, 5e6, 0.0, 20.0, 30e3, 0.0, 0.0]);
        assert_eq!(survey.list()["list"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn strong_signals_are_measured_again_with_more_attenuation() {
        let folder = Folder::new("survey-strong");
        let (survey, head, levels, _) = run(&folder, (88e6, 108e6), &[(93.1e6, -7.0), (101e6, -60.0)], 10.0, 0);
        assert_eq!(survey.progress(None)["state"], "done");
        assert!((at(&head, &levels, 93.1e6).1 + 7.0).abs() < 0.5);
        assert!((at(&head, &levels, 101e6).1 + 60.0).abs() < 0.5 && levels[0] < -89.0, "the others keep their low noise");
        // too much for the input: it stops, and the attenuator stays up
        for (level, att, begins) in [(8.0, 10.0, true), (0.6, 10.0, true), (8.0, 20.0, false)] {
            let (survey, head, _, air) = run(&folder, (88e6, 118e6), &[(105e6, level)], att, 0);
            let j = survey.progress(None);
            assert_eq!((j["state"].as_str(), head["whole"].as_bool()), (Some("error"), begins.then_some(false)), "{j}");
            assert!(j["trouble"].as_str().unwrap().contains(&format!("{level:+.1} dBm")), "{j}");
            let a = lock(&air);
            assert_eq!((a.set["AT"], a.set["CF"], a.set["TM"]), (50.0, 1e9, 0.0));
            assert_eq!(a.sent.iter().any(|l| l.contains("AT10")), begins, "where the attenuator is up, it comes down only if that's safe");
        }
    }

    #[test]
    fn a_stopped_one_keeps_what_it_has() {
        let folder = Folder::new("survey-stopped");
        // 13 sweeps for the test signal, and the 3rd piece is under way
        let (survey, head, levels, air) = run(&folder, (0.0, 100e6), &[(12e6, -40.0)], 10.0, 19);
        assert_eq!((survey.progress(None)["state"].as_str(), head["whole"].as_bool(), levels.len()), (Some("stopped"), Some(false), 1333));
        assert_eq!(at(&head, &levels, 12e6).0, 12e6);
        assert_eq!(lock(&air).set["CF"], 1e9);
        // before the first piece, there's nothing to keep
        let (survey, head, ..) = run(&folder, (0.0, 100e6), &[], 10.0, 3);
        assert!(survey.progress(None)["state"] == "stopped" && head.is_null());
    }

    #[test]
    fn plans() {
        let all = Plan::new("normal", 0.0, 2.6e9, 2.6e9).unwrap();
        assert_eq!((all.pieces(), all.points(), all.done(1), all.done(260)), (260, 173_334, 666, 173_334));
        let fm = Plan::new("quick", 88.12e6, 128e6, 2.6e9).unwrap();
        assert_eq!((fm.start, fm.pieces()), (87.9e6, 2)); // 40.1 MHz: the sweeps reach a little farther
        assert_eq!(Plan::new("quick", 88.12e6, 129e6, 2.6e9).unwrap().pieces(), 3);
        for bad in [("normal", -1.0, 1e9), ("normal", 1e9, 1e9), ("normal", 1e9, 2.7e9), ("normal", 1e9, 1.01e9), ("normal", f64::NAN, 1e9), ("best", 0.0, 1e9)] {
            assert!(Plan::new(bad.0, bad.1, bad.2, 2.6e9).is_err(), "{bad:?}");
        }
    }
}
