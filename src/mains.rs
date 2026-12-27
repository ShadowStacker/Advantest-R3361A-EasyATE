//! The mains test: does the noise come from something that runs on mains power?
//!
//! Sparks, dimmers and many power supplies make their noise at the top of every half wave, so 120 times a second, or 100
//! times where the mains has 50 Hz. Some do it in one half of the cycle only, or more there than in the other. The
//! analyzer can start its sweeps in step with the mains. With a span of zero, a sweep shows how the level at one frequency
//! goes up and down. If it does so in step with the mains, the mains is behind it.
use crate::guard::strongest;
use crate::measure::{go_near, level, screen, settle, Limits, Stop, Task, ATT, REF};
use crate::prologix::Res;
use crate::r3361::{freq_code, Settings, Val, POINTS, R3361};
use crate::saved::Setup;
use serde_json::{json, Value};
use std::thread::sleep;
use std::time::Duration;

/// Where to look for a frequency without a signal, in MHz. Above these, mains noise is rare. The FM stations are left out.
const SLOTS: [(f64, f64); 16] = [(2.0, 3.5), (3.5, 5.5), (5.5, 8.0), (8.0, 11.0), (11.0, 14.0), (14.0, 18.0), (18.0, 22.0), (22.0, 26.0), (26.0, 30.0),
    (30.0, 38.0), (38.0, 50.0), (50.0, 65.0), (65.0, 87.0), (109.0, 136.0), (136.0, 174.0), (174.0, 228.0)];
/// The sweeps that show where the signals are.
const LOOKS: [(f64, f64); 2] = [(0.0, 30e6), (30e6, 230e6)];
const LOOK_SWEEPS: usize = 3;
const RBW: f64 = 100e3;
/// Wide enough for pulses of a few microseconds.
const VBW: f64 = 1e6;
/// Whole cycles of the mains, for 50 Hz as well as for 60 Hz.
const SWEEP: f64 = 0.1;
/// Measured: sweeps take a little longer than they should.
const LONGER: f64 = 1.007;
/// Parts of one cycle.
const BINS: usize = 24;
/// It's in step with the mains if that explains this many times as much of the ups and downs as it would by chance, and if
/// the level changes by this many dB. Noise that has nothing to do with the mains gets to 2 and 0.5.
const SURE: f64 = 8.0;
const LEAST: f64 = 2.0;

/// A frequency between the signals.
struct Spot {
    f: f64,
    level: f64,
    /// For a mains of 60 and of 50 Hz.
    cycles: [Cycle; 2],
}

/// The level during one cycle of the mains, compared with its average.
struct Cycle {
    shape: Vec<f64>,
    /// From the lowest to the highest.
    swing: f64,
    /// How many times as much it explains as it would by chance.
    sure: f64,
}

impl Cycle {
    fn pulses(&self) -> bool {
        self.sure > SURE && self.swing >= LEAST
    }
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Lay all cycles of a trace on top of each other.
fn fold(levels: &[f64], hz: f64) -> Cycle {
    let mut bins = vec![vec![]; BINS];
    for (i, l) in levels.iter().enumerate() {
        let cycles = i as f64 / (levels.len() - 1) as f64 * SWEEP * LONGER * hz;
        bins[((cycles.fract() * BINS as f64) as usize).min(BINS - 1)].push(*l);
    }
    let all = mean(levels);
    let shape: Vec<f64> = bins.iter().map(|b| mean(b) - all).collect();
    let explained: f64 = bins.iter().zip(&shape).map(|(b, m)| b.len() as f64 * m * m).sum();
    let rest = levels.iter().map(|l| (l - all).powi(2)).sum::<f64>() - explained;
    let sure = explained / (BINS - 1) as f64 / (rest / (levels.len() - BINS) as f64).max(1e-6);
    let three: Vec<f64> = (0..BINS).map(|i| (shape[(i + BINS - 1) % BINS] + shape[i] + shape[(i + 1) % BINS]) / 3.0).collect();
    let end = |f: fn(f64, f64) -> f64| three.iter().copied().reduce(f).unwrap_or(0.0);
    Cycle { swing: end(f64::max) - end(f64::min), sure, shape }
}

/// In every slot of a look, the frequency where the least is going on. `levels`: the highest of a few sweeps.
fn quiet_spots(levels: &[f64], (start, stop): (f64, f64)) -> Vec<f64> {
    let f = |i: usize| start + (stop - start) * i as f64 / (levels.len() - 1) as f64;
    let around = |i: usize| levels[i - 2..=i + 2].iter().copied().fold(f64::MIN, f64::max);
    SLOTS.iter().map(|(a, b)| (a * 1e6, b * 1e6)).filter(|(a, b)| *a >= start && *b <= stop).filter_map(|(a, b)| {
        (2..levels.len() - 2).filter(|i| (a..=b).contains(&f(*i))).min_by(|x, y| around(*x).total_cmp(&around(*y))).map(f)
    }).collect()
}

/// Wait, but not if it should stop.
fn wait(limits: &Limits, seconds: f64) -> Result<(), Stop> {
    for _ in 0..(seconds / 0.05).round() as usize {
        if (limits.cancelled)() {
            return Err(Stop::Asked);
        }
        sleep(Duration::from_millis(if cfg!(test) { 1 } else { 50 }));
    }
    Ok(())
}

pub fn test(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, now: f64) -> Res<Option<Value>> {
    if limits.floor > ATT {
        return Err("a transmitter is connected, and the mains test needs the attenuator at 10 dB".into());
    }
    limits.with_settings_back(sa, left, |sa, before| {
        limits.look_first(sa, before)?;
        before.changed(|s: &mut Settings| {
            (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, REF);
            (s.center, s.span, s.span_mode) = (mean(&[LOOKS[0].0, LOOKS[0].1]), LOOKS[0].1 - LOOKS[0].0, "linear");
            (s.att, s.att_auto, s.sweep_auto) = (ATT, false, true);
            (s.rbw, s.rbw_auto, s.vbw, s.vbw_auto) = (RBW, false, VBW, false);
            (s.detector, s.trigger, s.cal) = ("posi", "single", false);
        }).apply(sa, ATT, false)?;
        // a look takes about as long as one and a half spots
        let all = 1.5 * LOOKS.len() as f64 + SLOTS.len() as f64;
        task.done(0.0);
        let mut quiet = vec![];
        for (n, (a, b)) in LOOKS.into_iter().enumerate() {
            let (middle, span) = ((a + b) / 2.0, b - a);
            let center = format!("CF{}", freq_code(middle));
            go_near(sa, middle, span)?;
            sa.cmd(&format!("{center} SP{} RB{} VB{}", freq_code(span), freq_code(RBW), freq_code(VBW)))?;
            settle(sa)?;
            let mut top = vec![f64::MIN; POINTS];
            for i in 0..LOOK_SWEEPS {
                let sweep = limits.careful_sweep(sa, if i == 0 { &center } else { "" }, (a, b), RBW)?;
                top.iter_mut().zip(sweep).for_each(|(t, l)| *t = t.max(l));
            }
            quiet.extend(quiet_spots(&top, (a, b)));
            task.done(1.5 * (n + 1) as f64 / all);
        }
        sa.cmd("ZS")?;
        sa.set("sweep", Val::Num(SWEEP))?;
        sa.ensure("TM?", 1.0, "LI")?;
        let mut spots = vec![];
        for f in quiet {
            sa.cmd(&format!("CF{}", freq_code(f)))?;
            wait(limits, 0.6)?; // measured: until then, a trace can still have points from the frequency before
            let mut sweeps = vec![];
            for _ in 0..2 {
                wait(limits, SWEEP + 0.05)?;
                let counts = sa.trace_counts("A")?;
                limits.check(strongest(&screen((f, f), REF), &counts, 0.0), ATT)?;
                sweeps.push(counts);
            }
            if sweeps[0] == sweeps[1] {
                return Err(Stop::Failed("the analyzer doesn't sweep in step with the mains. That works only while it runs on mains power".into()));
            }
            let levels: Vec<f64> = (0..POINTS).map(|i| (level(sweeps[0][i], REF) + level(sweeps[1][i], REF)) / 2.0).collect();
            spots.push(Spot { f, level: mean(&levels), cycles: [60.0, 50.0].map(|hz| fold(&levels, hz)) });
            task.done((1.5 * LOOKS.len() as f64 + spots.len() as f64) / all);
        }
        Ok(result(&spots, now))
    })
}

fn result(spots: &[Spot], now: f64) -> Value {
    let pulsing = [0, 1].map(|n| spots.iter().filter(|s| s.cycles[n].pulses()).map(|s| s.cycles[n].sure).sum::<f64>());
    let n = usize::from(pulsing[1] > pulsing[0]);
    json!({"at": now, "hz": if n == 0 { 60 } else { 50 }, "pulses": pulsing[n] > 0.0, "ref": REF, "att": ATT, "rbw": RBW, "spots": spots.iter().map(|s| {
        let c = &s.cycles[n];
        json!({"f": s.f, "level": s.level, "swing": c.swing, "sure": c.sure, "pulses": c.pulses(), "shape": c.shape})
    }).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::guard;
    use crate::measure::tests::{analyzer, Air};

    /// Noise that's 6 dB stronger near the top of every half wave below `up_to` MHz, and a station at 10 MHz.
    fn see(a: &Air, hz: f64, up_to: f64, dice: &mut u64) -> Vec<f64> {
        (0..POINTS).map(|i| {
            *dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let r = (*dice >> 40) as f64 / (1u64 << 24) as f64 * 5.0 - 2.5;
            if a.of("SPM") != 3.0 {
                let f = a.at(i);
                return (-75.0 + r).max(-30.0 - a.filter(f, 10e6));
            }
            let t = i as f64 / (POINTS - 1) as f64 * SWEEP * LONGER;
            let on = a.of("TM") == 1.0 && a.of("CF") < up_to && (std::f64::consts::TAU * hz * t).sin().abs() > 0.8;
            -75.0 + r + if on { 6.0 } else { 0.0 }
        }).collect()
    }

    fn run(hz: f64, up_to: f64, floor: f64) -> (Task, Option<Value>, bool) {
        let mut dice = 11;
        let (mut sa, air) = analyzer(10.0, move |a| see(a, hz, up_to, &mut dice));
        let task = Task::default();
        task.begin("mains", (0, 0));
        let judge = |seen, att| guard::react(seen, att).map(|r| (r.att, r.text));
        let limits = Limits { floor, judge: &judge, cancelled: &|| task.cancelled() };
        let res = test(&mut sa, &limits, &task, &mut None, 7.0);
        task.end(&res);
        let back = ["CF", "SP", "RE", "AT", "RB", "TM", "SPM"].map(|k| lock(&air).set[k]) == [1e9, 5e6, 0.0, 10.0, 30e3, 0.0, 0.0];
        (task, res.ok().flatten(), back)
    }

    #[test]
    fn it_finds_what_goes_with_the_mains() {
        for hz in [60.0, 50.0] {
            let (task, res, back) = run(hz, 45e6, 10.0);
            let r = res.unwrap_or_else(|| panic!("{}", task.json()));
            assert!(back && r["pulses"] == true && r["hz"].as_f64() == Some(hz), "{r}");
            let spots = r["spots"].as_array().unwrap();
            assert_eq!(spots.len(), SLOTS.len());
            for (s, (a, b)) in spots.iter().zip(SLOTS) {
                let (f, swing) = (s["f"].as_f64().unwrap(), s["swing"].as_f64().unwrap());
                assert!((a * 1e6..=b * 1e6).contains(&f) && (f - 10e6).abs() > 0.5e6, "{f}");
                assert_eq!(s["pulses"], f < 45e6, "{f}: {swing}");
                assert!(if f < 45e6 { (3.5..7.5).contains(&swing) } else { swing < 1.5 }, "{f}: {swing}");
            }
        }
    }

    #[test]
    fn noise_that_goes_its_own_way() {
        let (_, res, _) = run(60.0, 0.0, 10.0);
        assert_eq!(res.unwrap()["pulses"], false);
        // 4 dB up and down, but 137 times a second
        let (_, res, _) = run(137.0, 45e6, 10.0);
        assert_eq!(res.unwrap()["pulses"], false);
    }

    #[test]
    fn it_needs_low_attenuation_and_the_mains() {
        let (task, _, _) = run(60.0, 45e6, 30.0);
        assert!(task.json()["trouble"].as_str().unwrap().contains("transmitter"));
        // without a trigger, the picture stands still
        let (mut sa, _) = analyzer(10.0, |a| (0..POINTS).map(|i| a.noise(i)).collect());
        let task = Task::default();
        let limits = Limits { floor: 10.0, judge: &|_, _| None, cancelled: &|| false };
        assert!(test(&mut sa, &limits, &task, &mut None, 0.0).unwrap_err().contains("mains power"));
    }
}
