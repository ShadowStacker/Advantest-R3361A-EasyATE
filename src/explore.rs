//! Explore, Listen and lessons: set up a view in one go, play a signal's sound, and put things back.
//!
//! Sound (manual 4.1.6 and 9.3): the analyzer demodulates AM or FM to its PHONE jack. It only plays
//! while the sweep stands still; zero span keeps it still, so the sound is continuous.
use crate::guard::{strongest, Seen};
use crate::measure::LOCKS;
use crate::prologix::Res;
use crate::r3361::{Settings, Val, R3361};
use serde_json::{json, Value};

const MAX_HZ: f64 = 2.6e9;

#[derive(Default)]
pub struct Explorer {
    /// Settings from before the lesson, to put back afterwards.
    before: Option<Settings>,
    /// The view to return to when listening stops. Set while listening.
    view: Option<Settings>,
}

/// Bands: no lower than this, so a burst doesn't run off the top (which would alarm the guard). The
/// noise is still on the screen.
const VIEW_REF: f64 = -20.0;
const LISTEN_REF: f64 = -50.0;

/// Reference level that puts the strongest signal in the top two divisions.
fn pick_ref(seen: Seen, lowest: f64) -> f64 {
    match seen {
        Seen::Peak(p) => (((p + 3.0) / 10.0).ceil() * 10.0).clamp(lowest, 0.0),
        _ => 0.0,
    }
}

fn volume_code(v: &str) -> Res<&'static str> {
    match v {
        "max" => Ok("VX"),
        "mid" => Ok("VD"),
        "min" => Ok("VN"),
        _ => Err(format!("unknown volume {v}")),
    }
}

fn sound_code(mode: &str) -> Res<&'static str> {
    match mode {
        "am" => Ok("SAM"),
        "fm" => Ok("SFM"),
        _ => Err(format!("unknown sound mode {mode}")),
    }
}

impl Explorer {
    pub fn listening(&self) -> bool {
        self.view.is_some()
    }

    pub fn json(&self) -> Value {
        json!({"listening": self.listening(), "saved": self.before.is_some()})
    }

    /// Set up a view: `start`+`stop` or `"full": true`, and optionally `rbw`, `sweep`, `ref`,
    /// `detector`, `cal`.
    /// With `pulse`, it stays in the middle of that, and shows how the level changes in step with the mains.
    /// Without `ref`, it looks at the picture and picks a level that fits. `save` remembers the present settings
    /// for `put_back`, unless it already has some: lessons can follow one another.
    pub fn prepare(&mut self, sa: &mut R3361, a: &Value) -> Res<Value> {
        // "full" isn't the analyzer's FULL SPAN mode: in that one its CENTER FREQ and FREQ SPAN keys do nothing
        let range = if a["full"] == true { (0.0, MAX_HZ) } else { (a["start"].as_f64().unwrap_or(f64::NAN), a["stop"].as_f64().unwrap_or(f64::NAN)) };
        if !(range.0 >= 0.0 && range.0 < range.1 && range.1 <= MAX_HZ) {
            return Err("the frequency range must be between 0 and 2.6 GHz".into());
        }
        if a["save"] == true && self.before.is_none() {
            self.before = Some(sa.settings()?);
        }
        if self.view.take().is_some() {
            sa.cmd("SOF")?;
        }
        sa.cmd("MO")?; // an old marker means nothing in the new view
        sa.free_run()?;
        sa.linear()?;
        sa.set("center", Val::Num((range.0 + range.1) / 2.0))?;
        sa.set("span", Val::Num(range.1 - range.0))?;
        sa.cal_signal(a["cal"] == true)?;
        sa.set("rbw", a["rbw"].as_f64().map_or(Val::Auto, Val::Num))?;
        for auto in ["vbw", "att"] {
            sa.set(auto, Val::Auto)?;
        }
        // Over a wide span the fastest sweep reads up to 0.7% of the span too high (measured on FM
        // stations); a slower one names channels correctly.
        sa.set("sweep", a["sweep"].as_f64().map_or(Val::Auto, Val::Num))?;
        sa.set_detector(a["detector"].as_str().unwrap_or("posi"))?;
        sa.set_unit("dBm")?;
        sa.set("dbdiv", Val::Num(10.0))?;
        let level = a["ref"].as_f64();
        sa.set("ref", Val::Num(level.unwrap_or(VIEW_REF)))?;
        if a["pulse"] == true {
            sa.set("vbw", Val::Num(1e6))?;
            sa.cmd("ZS")?;
            sa.set("sweep", Val::Num(0.05))?;
            sa.ensure("TM?", 1.0, "LI")?;
        }
        if level.is_none() {
            fit_ref(sa, VIEW_REF)?;
        }
        Ok(self.json())
    }

    /// Stay on one frequency and play it. `seek`: first look this far to either side (Hz) for the
    /// signal's exact frequency, and round it to the channel grid `base` + n * `step`.
    pub fn listen(&mut self, sa: &mut R3361, a: &Value) -> Res<Value> {
        let f = a["freq"].as_f64().filter(|f| (9e3..=MAX_HZ).contains(f)).ok_or("that frequency is outside 9 kHz to 2.6 GHz")?;
        let sound = sound_code(a["mode"].as_str().unwrap_or("fm"))?;
        let volume = volume_code(a["volume"].as_str().unwrap_or("min"))?;
        let first = self.view.is_none();
        if first {
            self.view = Some(sa.settings()?);
            sa.set_unit("dBm")?;
        }
        let f = match (a["seek"].as_f64(), a["base"].as_f64(), a["step"].as_f64()) {
            (Some(d), Some(base), Some(step)) if step > 0.0 => {
                sa.cmd("SOF")?;
                zoom_in(sa, f, d.clamp(5e3, 1e6), step / 2.0)?.map_or(f, |(found, _)| base + ((found - base) / step).round() * step)
            }
            _ => f,
        };
        sa.set("center", Val::Num(f))?;
        sa.cmd("ZS")?;
        sa.set("rbw", Val::Num(a["rbw"].as_f64().unwrap_or(30e3)))?;
        sa.set("vbw", Val::Auto)?;
        sa.set("sweep", Val::Auto)?;
        sa.set_detector("sample")?;
        sa.cmd(sound)?;
        sa.cmd(volume)?;
        sa.cmd("SON")?;
        // the sound chain needs the signal near the top of the screen
        if first {
            sa.set("ref", Val::Num(-20.0))?;
        }
        sa.free_run()?;
        fit_ref(sa, LISTEN_REF)?;
        let mut r = self.json();
        r["freq"] = json!(f);
        Ok(r)
    }

    /// Change volume or AM/FM without retuning.
    pub fn sound(&mut self, sa: &mut R3361, a: &Value) -> Res<Value> {
        if let Some(m) = a["mode"].as_str() {
            sa.cmd(sound_code(m)?)?;
        }
        if let Some(v) = a["volume"].as_str() {
            sa.cmd(volume_code(v)?)?;
        }
        Ok(self.json())
    }

    pub fn listen_stop(&mut self, sa: &mut R3361) -> Res<Value> {
        if let Some(view) = &self.view {
            sa.cmd("SOF")?;
            sa.restore(view)?;
            self.view = None;
        }
        Ok(self.json())
    }

    /// The frequency of the signal near `freq`, which can be `off` by that much, to within `near` (all in Hz). For that it
    /// zooms in as far as it has to, and then puts the view back. `found` is false if there's no signal now. `off` tells how
    /// far off the answer can still be: if the signal stops meanwhile, that's more than `near`.
    pub fn exact(&mut self, sa: &mut R3361, a: &Value) -> Res<Value> {
        let n = |k: &str| a[k].as_f64().filter(|v| *v > 0.0).ok_or(format!("missing {k}"));
        let (f, off, near) = (n("freq")?, n("off")?, n("near")?);
        if self.listening() {
            return Err("stop listening first".into());
        }
        let view = sa.settings()?;
        let found = zoom_in(sa, f, off.clamp(5e3, 1e6), near);
        let back = sa.restore(&view);
        let found = found?;
        let (freq, left) = found.unwrap_or((f, off));
        back.map(|()| json!({"freq": freq, "off": left, "found": found.is_some()}))
    }

    /// Back to the settings from before the lesson.
    pub fn put_back(&mut self, sa: &mut R3361) -> Res<Value> {
        if let Some(s) = &self.before {
            sa.cmd("SOF")?; // also if it was switched on with the analyzer's own keys
            sa.restore(s)?;
        }
        *self = Self::default();
        Ok(self.json())
    }

    /// Someone has left the prepared view with the analyzer's keys. So go on with theirs, and forget the settings from
    /// before. What `prepare` has fixed doesn't fit any more.
    pub fn keep(&mut self, sa: &mut R3361) -> Res<Value> {
        if self.before.take().is_some() {
            for auto in ["rbw", "vbw", "sweep"] {
                sa.set(auto, Val::Auto)?;
            }
            sa.free_run()?;
        }
        Ok(self.json())
    }

    /// Stop the sound and forget the saved views, because something else takes over the analyzer.
    pub fn abandon(&mut self, sa: &mut R3361) -> Res<()> {
        if self.view.take().is_some() {
            sa.cmd("SOF")?;
        }
        self.before = None;
        Ok(())
    }
}

/// Zoom in on the signal that's within `off` of `f`, until its frequency is known to within `near`. The answer is where it is
/// and how far off that can be, if there's a signal.
fn zoom_in(sa: &mut R3361, mut f: f64, mut off: f64, near: f64) -> Res<Option<(f64, f64)>> {
    let mut found = None;
    while let Some(at) = find_center(sa, f, off)? {
        // a fast sweep can be off by up to 1.7% of what it shows
        let left = 0.017 * 4.0 * off;
        (f, found) = (at, Some((at, left)));
        if left <= near || off <= 5e3 {
            break;
        }
        off = left.max(5e3);
    }
    Ok(found)
}

/// Zoom in on `f` and return the middle of the strongest signal within `d` of it, if there is one now.
fn find_center(sa: &mut R3361, f: f64, d: f64) -> Res<Option<f64>> {
    let span = (4.0 * d).min(LOCKS.0); // with that, the oscillator can't lock in the wrong place
    sa.linear()?;
    sa.set("center", Val::Num(f))?;
    sa.set("span", Val::Num(span))?;
    let rbw = [300e3, 100e3, 30e3, 10e3, 3e3].into_iter().find(|r| *r <= span / 30.0).unwrap_or(1e3);
    sa.set("rbw", Val::Num(rbw))?;
    sa.set("vbw", Val::Auto)?;
    sa.set("sweep", Val::Auto)?;
    sa.set_detector("posi")?;
    let mut hold = vec![f64::NEG_INFINITY; crate::r3361::POINTS];
    let mut last = None;
    // speech moves a signal to and fro, so it takes a few sweeps to find its middle. A steady one stays where it is
    for _ in 0..4 {
        if !sa.single_sweep()? {
            return Err("the sweep did not finish".into());
        }
        let (freqs, l) = sa.trace_levels("A")?;
        hold.iter_mut().zip(l).for_each(|(h, v)| *h = h.max(v));
        let now = middle(&freqs, &hold, f, d);
        if now.zip(last).is_some_and(|(a, b): (f64, f64)| (a - b).abs() < span / 500.0) {
            return Ok(now);
        }
        last = now;
    }
    Ok(last)
}

fn middle(freqs: &[f64], levels: &[f64], f: f64, d: f64) -> Option<f64> {
    let mut sorted = levels.to_vec();
    sorted.sort_by(f64::total_cmp);
    let floor = *sorted.get(sorted.len() / 4)?;
    let (peak, &top) = levels.iter().enumerate().filter(|(i, _)| (freqs[*i] - f).abs() <= d).max_by(|a, b| a.1.total_cmp(b.1))?;
    if top < floor + 10.0 {
        return None;
    }
    let edge = (top - 10.0).max(floor + 4.0);
    let lo = levels[..peak].iter().rposition(|l| *l < edge).map_or(0, |i| i + 1);
    let hi = levels[peak..].iter().position(|l| *l < edge).map_or(levels.len(), |i| peak + i) - 1;
    Some((freqs[lo] + freqs[hi]) / 2.0)
}

/// Move the reference level to fit the strongest signal in the live picture.
fn fit_ref(sa: &mut R3361, lowest: f64) -> Res<()> {
    for _ in 0..2 {
        let look = sa.steady_look("A")?;
        let rbw = sa.num("RB?")?;
        let r = pick_ref(strongest(&look.scale, &look.counts, rbw), lowest);
        if r == look.scale.reference {
            return Ok(());
        }
        sa.set("ref", Val::Num(r))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::prologix::Bus;
    use crate::r3361::{status, POINTS};
    use std::sync::{Arc, Mutex};

    /// Remembers settings; shows a constant level everywhere.
    struct Sim {
        level: f64,
        reference: f64,
        mode: f64,
        marker: f64,
        trigger: f64,
        sent: Arc<Mutex<Vec<String>>>,
    }

    impl Bus for Sim {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(Some(status::SWEEP_DONE)) }
        fn write(&mut self, c: &str) -> Res<()> {
            lock(&self.sent).push(c.into());
            match c {
                "LS" => self.mode = 0.0,
                "FS" => self.mode = 1.0,
                "ZS" => self.mode = 3.0,
                "VX" | "VD" | "VN" => self.marker = 1.0, // the real one does that, too
                "MO" => self.marker = 0.0,
                "FR" => self.trigger = 0.0,
                "LI" => self.trigger = 1.0,
                _ => if let Some(r) = c.strip_prefix("RE") { self.reference = r.trim_end_matches("DB").parse().unwrap() }
            }
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            Ok(match q {
                "RL?" => self.reference,
                "SPM?" => self.mode,
                "FA?" => 88e6,
                "FB?" => 108e6,
                "SP?" => 20e6,
                "RB?" => 1e5,
                "SW?" => 0.05,
                "MN?" => self.marker,
                "TM?" => self.trigger,
                _ => 0.0,
            }.to_string())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            // 10 dB over the top line is all the analyzer can show
            let c = (400.0 + (self.level - self.reference).min(10.0) * 5.0).max(0.0) as u16;
            Ok(c.to_be_bytes().repeat(POINTS))
        }
    }

    fn sim(level: f64) -> (R3361, Arc<Mutex<Vec<String>>>) {
        let sent = Arc::new(Mutex::new(vec![]));
        let bus = Sim { level, reference: 0.0, mode: 1.0, marker: 0.0, trigger: 0.0, sent: sent.clone() };
        (R3361::new(Box::new(bus), 8).unwrap(), sent)
    }

    #[test]
    fn view_fits_weak_and_strong_signals() {
        for (level, want) in [(-34.6, -20.0), (-61.0, -20.0), (-20.5, -10.0), (-4.0, 0.0)] {
            let (mut sa, _) = sim(level);
            Explorer::default().prepare(&mut sa, &json!({"start": 88e6, "stop": 108e6})).unwrap();
            assert_eq!(sa.num("RL?").unwrap(), want, "{level} dBm");
        }
    }

    #[test]
    fn sound_goes_off_and_settings_come_back() {
        let (mut sa, sent) = sim(-35.0);
        let mut e = Explorer::default();
        e.prepare(&mut sa, &json!({"start": 88e6, "stop": 108e6, "save": true})).unwrap();
        let on = e.listen(&mut sa, &json!({"freq": 100.1e6, "mode": "fm", "rbw": 3e5})).unwrap();
        assert_eq!(on["listening"], true);
        assert_eq!(sa.num("SPM?").unwrap(), 3.0);
        assert_eq!(sa.num("RL?").unwrap(), -30.0, "sound needs the signal near the top");
        e.listen(&mut sa, &json!({"freq": 101.1e6, "mode": "fm"})).unwrap();
        assert_eq!(e.listen_stop(&mut sa).unwrap(), json!({"listening": false, "saved": true}));
        assert_eq!(sa.num("SPM?").unwrap(), 0.0, "back to the band, not to the first station");
        assert_eq!(sa.num("MN?").unwrap(), 0.0, "no marker left behind");
        e.put_back(&mut sa).unwrap();
        assert_eq!(sa.num("SPM?").unwrap(), 1.0, "back to full span");
        let sent = lock(&sent);
        assert!(sent.iter().rposition(|c| c == "SOF") > sent.iter().rposition(|c| c == "SON"));
        assert!(sent.contains(&"VN".to_string()), "starts quietly");
    }

    #[test]
    fn a_view_in_step_with_the_mains() {
        let (mut sa, sent) = sim(-60.0);
        let mut e = Explorer::default();
        let pulse = json!({"start": 20.5e6, "stop": 21.5e6, "rbw": 1e5, "ref": -20, "pulse": true, "save": true});
        e.prepare(&mut sa, &pulse).unwrap();
        assert_eq!(["SPM?", "TM?", "RL?"].map(|q| sa.num(q).unwrap()), [3.0, 1.0, -20.0]);
        assert!(lock(&sent).contains(&"CF21MZ".to_string()));
        e.put_back(&mut sa).unwrap();
        assert_eq!(["SPM?", "TM?", "RL?"].map(|q| sa.num(q).unwrap()), [1.0, 0.0, 0.0]);
        // someone sets a span with the analyzer's keys: it stays, but the sweeps fit it again
        e.prepare(&mut sa, &pulse).unwrap();
        sa.cmd("LS").unwrap();
        lock(&sent).clear();
        assert_eq!(e.keep(&mut sa).unwrap(), json!({"listening": false, "saved": false}));
        assert_eq!(*lock(&sent), ["BA", "VA", "AS", "FR"]);
    }

    #[test]
    fn a_lesson_puts_back_what_was_there_just_before_it() {
        let (mut sa, _) = sim(-35.0);
        let mut e = Explorer::default();
        e.prepare(&mut sa, &json!({"start": 88e6, "stop": 108e6})).unwrap(); // exploring
        sa.set("ref", Val::Num(-42.0)).unwrap(); // then working by hand
        e.prepare(&mut sa, &json!({"full": true, "ref": 0, "save": true})).unwrap(); // a lesson
        e.prepare(&mut sa, &json!({"start": 27.5e6, "stop": 32.5e6, "ref": -15, "save": true})).unwrap(); // the next one
        e.put_back(&mut sa).unwrap();
        assert_eq!(sa.num("RL?").unwrap(), -42.0);
    }

    #[test]
    fn finds_the_middle_of_a_signal() {
        let freqs: Vec<f64> = (0..701).map(|i| 122.0e6 + f64::from(i) * 1e3).collect();
        let mut l = vec![-90.0; 701];
        l[340..=360].fill(-50.0);
        l[352] = -45.0; // a lopsided peak must not pull the result
        l[600] = -20.0; // stronger, but too far away
        assert_eq!(middle(&freqs, &l, 122.36e6, 60e3), Some(122.35e6));
        assert_eq!(middle(&freqs, &l, 122.2e6, 60e3), None);
        l[690..].fill(-30.0); // cut off by the edge of the screen
        assert_eq!(middle(&freqs, &l, 122.7e6, 50e3), Some(122.695e6));
    }

    /// One signal, 12 kHz wide, that's there for so many sweeps. As on the real one, frequencies in a fast sweep are too high,
    /// by 1.7% of the span.
    struct Air {
        signal: f64,
        lasts: usize,
        now: std::collections::HashMap<String, f64>,
        sent: Arc<Mutex<Vec<String>>>,
    }

    impl Bus for Air {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "air".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(Some(status::SWEEP_DONE)) }
        fn write(&mut self, c: &str) -> Res<()> {
            lock(&self.sent).push(c.into());
            let unit = [("GZ", 1e9), ("MZ", 1e6), ("KZ", 1e3), ("HZ", 1.0)].into_iter().find(|u| c.ends_with(u.0));
            if let (Some((u, by)), Some(name)) = (unit, c.get(..2)) {
                self.now.insert(name.into(), c[2..].trim_end_matches(u).parse::<f64>().unwrap() * by);
            }
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            let (center, span) = (self.now["CF"], self.now["SP"]);
            Ok(match q {
                "FA?" => center - span / 2.0,
                "FB?" => center + span / 2.0,
                "SW?" => 0.05,
                _ => q.strip_suffix('?').and_then(|n| self.now.get(n)).copied().unwrap_or(0.0),
            }.to_string())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            let (center, span, rbw, on) = (self.now["CF"], self.now["SP"], self.now["RB"], self.lasts > 0);
            self.lasts = self.lasts.saturating_sub(1);
            Ok((0..POINTS).flat_map(|i| {
                let f = center + span * (i as f64 / (POINTS - 1) as f64 - 0.5 - 0.017);
                let away = ((f - self.signal).abs() - 6e3).max(0.0) / rbw;
                if on { (50.0 + (200.0 - 60.0 * away * away).max(0.0)) as u16 } else { 50 }
            }.to_be_bytes()).collect())
        }
    }

    /// The view of the aircraft band, with that on the air.
    fn aircraft(signal: f64, lasts: usize) -> (R3361, Arc<Mutex<Vec<String>>>) {
        let (sent, now) = (Arc::default(), [("CF", 127.5e6), ("SP", 19e6), ("RB", 30e3)].map(|(k, v)| (k.to_string(), v)).into());
        (R3361::new(Box::new(Air { signal, lasts, now, sent: Arc::clone(&sent) }), 8).unwrap(), sent)
    }

    #[test]
    fn the_exact_frequency_and_the_view_from_before() {
        // aircraft, 25 kHz apart: the view of the band is off by up to 95 kHz. And a marker in a view of 100 MHz
        for (seen, signal, off, near) in [(125.42e6, 125.35e6, 95e3, 12.5e3), (125.9e6, 125.35e6, 1e6, 5e3), (125.3493e6, 125.35e6, 5e3, 5e3)] {
            let (mut sa, sent) = aircraft(signal, 99);
            let r = Explorer::default().exact(&mut sa, &json!({"freq": seen, "off": off, "near": near})).unwrap();
            assert_eq!(r["found"], true, "{seen}");
            assert!((r["freq"].as_f64().unwrap() - signal).abs() < near && r["off"].as_f64().unwrap() <= near, "{r} for {signal}");
            assert_eq!(["CF?", "SP?", "RB?"].map(|q| sa.num(q).unwrap()), [127.5e6, 19e6, 30e3]);
            assert!(!lock(&sent).iter().any(|c| c.starts_with("SM") || c == "SON" || c.starts_with("AT") && c != "AT0DB"), "{:?}", lock(&sent));
        }
        // it stops when it has zoomed in once: closer than before, but not close enough
        let mut e = Explorer::default();
        let (mut sa, _) = aircraft(125.35e6, 2);
        let r = e.exact(&mut sa, &json!({"freq": 125.9e6, "off": 1e6, "near": 5e3})).unwrap();
        assert_eq!((&r["found"], &r["off"]), (&json!(true), &json!(68e3)));
        assert!((r["freq"].as_f64().unwrap() - 125.35e6).abs() <= 68e3, "{r}");
        // it's gone from the start: the frequency stays, and so does the view
        let (mut sa, _) = aircraft(125.35e6, 0);
        assert_eq!(e.exact(&mut sa, &json!({"freq": 125.42e6, "off": 95e3, "near": 12.5e3})).unwrap(), json!({"freq": 125.42e6, "off": 95e3, "found": false}));
        assert_eq!(sa.num("SP?").unwrap(), 19e6);
        assert!(e.exact(&mut sa, &json!({"freq": 125.42e6})).is_err());
    }

    #[test]
    fn nonsense_is_refused_before_touching_the_analyzer() {
        let (mut sa, sent) = sim(-35.0);
        lock(&sent).clear();
        let mut e = Explorer::default();
        assert!(e.prepare(&mut sa, &json!({"start": 108e6, "stop": 88e6})).is_err());
        assert!(e.prepare(&mut sa, &json!({"start": 1e6, "stop": 5e9})).is_err());
        assert!(e.prepare(&mut sa, &json!({})).is_err());
        assert!(e.listen(&mut sa, &json!({"freq": 3e9})).is_err());
        assert!(e.listen(&mut sa, &json!({"freq": 1e8, "mode": "ssb"})).is_err());
        assert!(lock(&sent).is_empty());
    }
}
