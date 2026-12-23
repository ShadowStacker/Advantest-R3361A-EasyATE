//! The ghost test: which of the signals on the screen are really there?
//!
//! Strong signals overload the analyzer, and then it shows others that nobody sends. With 10 dB more attenuation,
//! everything gets in 10 dB weaker, and the analyzer adds these 10 dB again to what it shows. So a signal that comes in
//! through INPUT keeps its level. One that's made by an overload falls, because it gets weaker two or three times as fast
//! as what makes it. And one that's made farther inside rises by 10 dB, just like the analyzer's own noise.
use crate::guard::{strongest, MAX_ATT};
use crate::measure::{clear_from, middle_of, part_of, settle, Limits, Stop, Task};
use crate::prologix::Res;
use crate::r3361::{above_dbm, R3361};
use crate::saved::Setup;
use serde_json::{json, Value};

const MORE: f64 = 10.0;
/// In dB. A signal that changes by no more than this is real,
const SAME: f64 = 3.0;
/// one that falls by this much is a ghost,
const FALLS: f64 = 6.0;
/// and one that rises by this much is the analyzer's own.
const RISES: f64 = 7.0;
/// Signals that aren't this far above the raised noise get lost in it.
const CLEAR: f64 = 6.0;
/// The highest of a few points of noise is up to this far above its middle. So one that's no higher any more is gone.
const GONE: f64 = 4.0;
/// Levels that differ more than this from sweep to sweep do so by themselves.
const STEADY: f64 = 6.0;
/// The analyzer still reads up to 10 dB above the top line.
const OFF_TOP: f64 = 9.0;
/// Signals with more points than this are wide.
const WIDE: usize = 12;
/// More than this are of no use in a list.
const MOST: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Real,
    Ghost,
    Own,
    Weak,
    Unclear,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Real => "real",
            Kind::Ghost => "ghost",
            Kind::Own => "own",
            Kind::Weak => "weak",
            Kind::Unclear => "unclear",
        }
    }
}

/// A signal's highest point, and the first and last one around it before the level has fallen by 5 dB.
#[derive(Debug, PartialEq)]
struct Hill {
    top: usize,
    from: usize,
    to: usize,
}

/// The separate signals in a trace, the strongest first. `first`: where to begin. `floor`: the middle of the noise.
fn hills(levels: &[f64], first: usize, floor: f64) -> Vec<Hill> {
    let mut order: Vec<usize> = (first..levels.len()).filter(|i| levels[*i] >= floor + 8.0).collect();
    order.sort_by(|a, b| levels[*b].total_cmp(&levels[*a]));
    let mut used = vec![false; levels.len()];
    let mut out = vec![];
    for top in order {
        if used[top] || out.len() == MOST {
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
                if levels[i] < levels[top] - 5.0 {
                    break;
                }
                edge = i;
            }
            Some(edge)
        };
        let (Some(from), Some(to)) = (falls(&mut (first..top).rev()), falls(&mut (top + 1..levels.len()))) else { continue };
        let side = |i: &usize| levels[*i] > (levels[top] - 10.0).max(floor + 4.0);
        let (a, b) = ((first..from).rev().take_while(side).last().unwrap_or(from), (to + 1..levels.len()).take_while(side).last().unwrap_or(to));
        used[a..=b].fill(true);
        out.push(Hill { top, from, to });
    }
    out
}

impl Hill {
    /// How strong it is in one sweep. Frequencies can be a point or two off from one to the next. Wide signals look like
    /// noise, so what counts is their middle.
    fn strength(&self, sweep: &[f64]) -> f64 {
        if self.to - self.from >= WIDE {
            return part_of(&sweep[self.from..=self.to], 0.5);
        }
        sweep[self.top.saturating_sub(2)..(self.top + 3).min(sweep.len())].iter().copied().fold(f64::MIN, f64::max)
    }
}

/// What kind of signal it is, its level, and how that changes. `plain` and `more`: how strong it is in every sweep without
/// and with more attenuation. `noise`: the middle of the noise with more of it.
fn judge(plain: &[f64], more: &[f64], noise: f64, top: f64) -> (Kind, f64, f64) {
    let range = |v: &[f64]| part_of(v, 1.0) - part_of(v, 0.0);
    let steady = range(plain) <= STEADY && range(more) <= STEADY;
    // of one that comes and goes, the strongest moments can be compared
    let share = if steady { 0.5 } else { 1.0 };
    let (level, then) = (part_of(plain, share), part_of(more, share));
    let change = then - level;
    let kind = if level > top + OFF_TOP {
        Kind::Unclear
    } else if change >= RISES && then >= noise + CLEAR {
        Kind::Own
    } else if level < noise + CLEAR {
        Kind::Weak
    } else if change.abs() <= SAME {
        Kind::Real
    } else if steady && (change <= -FALLS || then <= noise + GONE) {
        Kind::Ghost
    } else {
        Kind::Unclear
    };
    (kind, level, change)
}

/// How many pairs of sweeps are worth the time.
fn pairs(sweep: f64) -> usize {
    match sweep {
        s if s <= 0.3 => 4,
        s if s <= 1.0 => 3,
        _ => 2,
    }
}

/// Test every signal in the present view. In turns with and without more attenuation, so that signals that change by
/// themselves don't pass for ghosts.
pub fn test(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, now: f64) -> Res<Option<Value>> {
    limits.with_settings_back(sa, left, |sa, before| {
        let m = &before.main;
        if m.span <= 0.0 || m.span_mode == "log" {
            return Err(Stop::Refused("the ghost test needs a normal span. View, Full span gets you there".into()));
        }
        let low = m.att.max(limits.floor).min(MAX_ATT - MORE);
        let top = above_dbm(m.unit).map_or(0.0, |a| m.reference - a);
        before.same_view(|s| {
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, top);
            (s.att, s.att_auto) = (low, false);
            (s.detector, s.trigger) = ("posi", "single");
        }).apply(sa, limits.floor, false)?;
        settle(sa)?;
        let (sc, rbw, vbw) = (sa.scale()?, sa.num("RB?")?, sa.num("VB?")?);
        let all = 2 * pairs(sa.sweep);
        let (mut plain, mut more) = (vec![], vec![]);
        task.done(0.0);
        for n in 0..all {
            let with = n % 2 == 1;
            let counts = limits.sweep(sa, &format!("AT{}DB", if with { low + MORE } else { low }))?;
            if !with {
                limits.check(strongest(&sc, &counts, rbw), low)?;
            }
            if with { &mut more } else { &mut plain }.push(sc.levels(&counts));
            task.done((n + 1) as f64 / all as f64);
        }
        let step = (sc.stop - sc.start) / (plain[0].len() - 1) as f64;
        // the analyzer's own spike at 0 Hz is no secret
        let first = plain.iter().chain(&more).map(|l| clear_from(&sc, l, rbw)).max().unwrap_or(0);
        let (a, b) = (middle_of(&plain), middle_of(&more));
        // a quarter of the noise is about 1 dB below its middle
        let noise = [&a, &b].map(|l| part_of(&l[first..], 0.25) + 1.0);
        let signals: Vec<Value> = hills(&a, first, noise[0]).iter().map(|h| {
            let strength = |sweeps: &[Vec<f64>]| sweeps.iter().map(|s| h.strength(s)).collect::<Vec<_>>();
            let (kind, level, change) = judge(&strength(&plain), &strength(&more), noise[1], top);
            let at = if h.to - h.from >= WIDE { (h.from + h.to) as f64 / 2.0 } else { h.top as f64 };
            // one that's lost in the noise may have fallen by more than that
            let gone = kind == Kind::Ghost && level + change <= noise[1] + GONE;
            json!({"f": sc.start + at * step, "width": (h.to - h.from) as f64 * step, "level": level, "change": change, "kind": kind.name(), "gone": gone})
        }).collect();
        Ok(json!({"at": now, "start": sc.start, "stop": sc.stop, "rbw": rbw, "vbw": vbw, "sweep": sa.sweep, "ref": top, "att": low, "more": low + MORE,
                  "plain": a, "with": b, "noise": noise, "signals": signals}))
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

    /// What the analyzer sees. For every signal its frequency, its level at 10 dB of attenuation, and by how much that
    /// changes with 10 dB more.
    fn trace(a: &Air, signals: &[(f64, f64, f64)]) -> Vec<f64> {
        (0..POINTS).map(|i| {
            let f = a.of("CF") + Air::share(i) * a.of("SP");
            signals.iter().map(|(at, l, by)| l + by * (a.of("AT") - 10.0) / 10.0 - a.filter(f, *at)).fold(a.noise(i), f64::max)
        }).collect()
    }

    fn run(att: f64, floor: f64, stop_after: usize, see: impl FnMut(&Air) -> Vec<f64> + Send + 'static) -> (Task, Option<Value>, Arc<Mutex<Air>>) {
        run_at(-20.0, att, floor, stop_after, see) // so that the noise is on the screen
    }

    fn run_at(reference: f64, att: f64, floor: f64, stop_after: usize, see: impl FnMut(&Air) -> Vec<f64> + Send + 'static) -> (Task, Option<Value>, Arc<Mutex<Air>>) {
        let task = Arc::new(Task::default());
        let (mut sa, air) = analyzer(att, see);
        let stop = task.clone();
        lock(&air).set.insert("RE".into(), reference);
        lock(&air).on_sweep = Box::new(move |n| if n == stop_after { stop.stop() });
        task.begin("ghosts", (0, 0));
        let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
        let limits = Limits { floor, judge: &judge, cancelled: &|| task.cancelled() };
        let mut left = None;
        let res = test(&mut sa, &limits, &task, &mut left, 1.0);
        task.end(&res);
        assert!(left.is_none(), "the settings are back");
        lock(&air).on_sweep = Box::new(|_| {});
        (Arc::into_inner(task).unwrap(), res.ok().flatten(), air)
    }

    const REAL: (f64, f64, f64) = (999e6, -40.0, 0.0);
    const SECOND: (f64, f64, f64) = (1000e6, -60.0, -10.0);
    const THIRD: (f64, f64, f64) = (1001e6, -50.0, -20.0);
    const OWN: (f64, f64, f64) = (1001.5e6, -78.0, 10.0);
    const WEAK: (f64, f64, f64) = (998.5e6, -79.0, 0.0);

    #[test]
    fn it_tells_real_signals_from_ghosts() {
        let (task, res, air) = run(10.0, 10.0, 0, |a| trace(a, &[REAL, SECOND, THIRD, OWN, WEAK]));
        let r = res.unwrap_or_else(|| panic!("{}", task.json()));
        let mut found: Vec<(f64, &str, f64)> = r["signals"].as_array().unwrap().iter().map(|s| (s["f"].as_f64().unwrap(), s["kind"].as_str().unwrap(), s["change"].as_f64().unwrap())).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(found.iter().map(|f| f.1).collect::<Vec<_>>(), ["weak", "real", "ghost", "ghost", "own"], "{found:?}");
        for ((f, _, change), (at, _, by)) in found.iter().zip([WEAK, REAL, SECOND, THIRD, OWN]) {
            assert!((f - at).abs() < 20e3 && ((change - by).abs() < 0.5 || at == WEAK.0), "{f}: {change}");
        }
        let noise = [&r["noise"][0], &r["noise"][1]].map(|n| n.as_f64().unwrap());
        assert!((noise[1] - noise[0] - 10.0).abs() < 0.5);
        assert_eq!((r["att"].as_f64(), r["more"].as_f64(), r["start"].as_f64(), r["plain"].as_array().unwrap().len()), (Some(10.0), Some(20.0), Some(997.5e6), POINTS));
        // everything is as it was
        assert_eq!(["CF", "SP", "RE", "AT", "RB", "TM"].map(|k| lock(&air).set[k]), [1e9, 5e6, -20.0, 10.0, 30e3, 0.0]);
        assert_eq!((task.json()["state"].as_str(), task.json()["share"].as_f64()), (Some("done"), Some(1.0)));
    }

    #[test]
    fn it_never_goes_below_the_least_attenuation() {
        // with a transmitter connected, and with the attenuator all the way up
        for (att, floor, low) in [(30.0, 30.0, 30.0), (10.0, 30.0, 30.0), (50.0, 10.0, 40.0)] {
            let (_, res, air) = run(att, floor, 0, |a| trace(a, &[(999e6, -20.0, 0.0)]));
            let r = res.unwrap();
            assert_eq!((r["att"].as_f64(), r["signals"][0]["kind"].as_str()), (Some(low), Some("real")));
            let a = lock(&air);
            assert_eq!(a.set["AT"], att.max(floor));
            assert!(!a.sent.iter().any(|l| l.starts_with("AT10") || l.starts_with("AT20")) || floor == 10.0 && att == 10.0);
        }
    }

    #[test]
    fn it_can_be_stopped_and_protects_the_input() {
        let (task, res, air) = run(10.0, 10.0, 3, |a| trace(a, &[REAL]));
        assert!(res.is_none() && task.json()["state"] == "stopped" && lock(&air).set["AT"] == 10.0);
        // it runs off the top, or its level can be told; the attenuator goes where the message says
        for (level, att) in [(5.0, 30.0), (-19.0, 30.0), (3.0, 50.0)] {
            let reference = if att == 50.0 { 10.0 } else { -20.0 };
            let (task, res, air) = run_at(reference, 10.0, 10.0, 0, move |a| trace(a, &[(999e6, level, 0.0)]));
            assert!(res.is_none() && task.json()["trouble"].as_str().unwrap().contains(&format!("raised to {att:.0} dB")), "{level}: {}", task.json());
            assert_eq!(["CF", "SP", "RE", "AT", "TM"].map(|k| lock(&air).set[k]), [1e9, 5e6, reference, att, 0.0]);
        }
    }

    #[test]
    fn signals_that_change_by_themselves() {
        // there in every other pair only: the strongest moments are compared
        let mut n = 0;
        let (_, res, _) = run(10.0, 10.0, 0, move |a| { n += 1; trace(a, &[(999e6, if n % 4 < 2 { -40.0 } else { -48.0 }, 0.0)]) });
        assert_eq!(res.unwrap()["signals"][0]["kind"], "real");
        // it goes away for good during the test
        let mut n = 0;
        let (_, res, _) = run(10.0, 10.0, 0, move |a| { n += 1; trace(a, &[(999e6, if n < 6 { -40.0 - 4.0 * f64::from(n) } else { -70.0 }, 0.0)]) });
        assert_ne!(res.unwrap()["signals"][0]["kind"], "ghost");
    }

    #[test]
    fn hills_are_signals_once() {
        let mut l = vec![-90.0; 100];
        // a wide one with noise on it, a narrow one with skirts, one on the skirt of that, and one at the very end
        for (i, v) in l.iter_mut().enumerate().take(40).skip(10) { *v = -50.0 - (i * 7 % 5) as f64 / 2.0; }
        for (i, v) in [(60, -70.0), (61, -55.0), (62, -30.0), (63, -55.0), (64, -62.0), (65, -60.0), (66, -75.0), (99, -60.0)] { l[i] = v; }
        let found = hills(&l, 0, -90.0);
        assert_eq!(found.iter().map(|h| h.top).collect::<Vec<_>>(), [62, 10, 99]);
        assert_eq!((found[1].from, found[1].to), (10, 39));
        assert_eq!(found[1].strength(&l), -51.0);
        assert!(hills(&l, 63, -90.0).iter().all(|h| h.top != 62), "what's before `first` doesn't count");
    }

    #[test]
    fn verdicts() {
        let k = |a: &[f64], b: &[f64]| judge(a, b, -80.0, 0.0).0;
        assert_eq!(k(&[-50.0, -50.5, -49.0], &[-50.2, -51.0, -50.0]), Kind::Real);
        assert_eq!(k(&[-50.0; 3], &[-60.0; 3]), Kind::Ghost);
        assert_eq!(k(&[-50.0; 3], &[-54.5; 3]), Kind::Unclear);
        assert_eq!(k(&[-73.0; 3], &[-77.5; 3]), Kind::Ghost, "it fell as far as it could");
        assert_eq!(k(&[-50.0; 3], &[-40.0; 3]), Kind::Own);
        assert_eq!(k(&[-76.0; 3], &[-77.0; 3]), Kind::Weak);
        assert_eq!(k(&[-84.0; 3], &[-74.0; 3]), Kind::Own, "it can be told even if a real one would be lost");
        assert_eq!(k(&[-84.0; 3], &[-77.0; 3]), Kind::Weak, "that's only the noise");
        assert_eq!(k(&[-50.0, -50.0, -30.0], &[-75.0, -31.0, -75.0]), Kind::Real, "it was as strong for a moment");
        assert_eq!(k(&[-50.0, -40.0, -30.0], &[-75.0, -76.0, -75.0]), Kind::Unclear);
        assert_eq!(k(&[9.8; 3], &[9.8; 3]), Kind::Unclear, "off the top");
    }
}
