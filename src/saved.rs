//! All of the analyzer's settings at once: to put them back after the survey, and to keep them in files under a name
//! and set them again with one click.
//!
//! The analyzer has a memory for ten of them itself, see `channels`. These here are as many as you like, and the analyzer's
//! battery can't lose them.
use crate::prologix::Res;
use crate::r3361::{freq_code, label_code, level_in, Settings, Val, POINTS, R3361};
use crate::store::Store;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const FORMAT: &str = "EasyATE settings";

/// What a trace does. Pictures that stand still aren't kept: what they show is gone when the settings come back.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Trace {
    Live,
    MaxHold,
    Average(i64),
    Off,
}

impl Trace {
    fn read(sa: &mut R3361, which: char) -> Res<Self> {
        let state = sa.ask(&format!("T{which}?"))?;
        Ok(match (state.as_bytes().first(), state.as_bytes().get(1)) {
            (Some(b'0'), Some(b'1')) => Trace::MaxHold,
            (Some(b'0'), Some(b'2')) => Trace::Average(sa.int(&format!("{which}G?"))?),
            (Some(b'0'), _) => Trace::Live,
            (Some(b'2'), _) => Trace::Off,
            // frozen, or calculated from the other one
            _ => if which == 'A' { Trace::Live } else { Trace::Off },
        })
    }

    /// What the analyzer says about a trace that does this from now on. Max hold and averaging always begin anew.
    fn state(self) -> &'static str {
        match self {
            Trace::Live => "00",
            Trace::Off => "20",
            _ => "",
        }
    }

    fn code(self, which: char) -> String {
        match self {
            Trace::Live => format!("{which}W"),
            Trace::MaxHold => format!("{which}M"),
            Trace::Average(n) => format!("{which}G {n}GZ"), // without the space, AG16 is AG1 and a 6
            Trace::Off => format!("{which}B"),
        }
    }

    fn text(self) -> String {
        match self {
            Trace::Live => "live".into(),
            Trace::MaxHold => "max hold".into(),
            Trace::Average(n) => format!("average {n}"),
            Trace::Off => "off".into(),
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "live" => Some(Trace::Live),
            "max hold" => Some(Trace::MaxHold),
            "off" => Some(Trace::Off),
            _ => s.strip_prefix("average ")?.parse().ok().filter(|n| (1..=1000).contains(n)).map(Trace::Average),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub main: Settings,
    /// For volts: the screen shows the reference level divided by 1, 2, 4 or 8 (as 0 to 3).
    volts: i64,
    /// First and last frequency of the logarithmic sweep. The analyzer keeps them apart from the others.
    log: (f64, f64),
    /// Added to every frequency and level it shows, for a converter or an attenuator in front of it.
    freq_offset: Option<f64>,
    level_offset: Option<f64>,
    quasi_peak: bool,
    trace_a: Trace,
    trace_b: Trace,
    display_line: Option<f64>,
    /// The marker's frequency, and how much farther the second one is.
    marker: Option<(f64, Option<f64>)>,
    /// How far the step keys move the center, unless that's left to the analyzer.
    center_step: Option<f64>,
    /// The text in the top line of the screen, if it's to be put back as well. It isn't in the files.
    pub label: Option<String>,
}

/// For settings that tell with one answer whether they're on, and their value.
fn switched(sa: &mut R3361, query: &str) -> Res<Option<f64>> {
    Ok(sa.ask(query)?.split_once(',').filter(|a| a.0.trim() == "1").and_then(|a| a.1.trim().parse().ok()))
}

impl Setup {
    pub fn read(sa: &mut R3361) -> Res<Self> {
        let main = sa.settings()?;
        // in zero span, markers are at a time
        let marker = match sa.int("MN?")? {
            1 if main.span > 0.0 => Some((sa.num("MF?")?, None)),
            2 if main.span > 0.0 && main.span_mode != "log" => {
                let place = sa.ask("G1?")?;
                let place: f64 = place.split(',').next().and_then(|i| i.trim().parse().ok()).unwrap_or(0.0);
                Some((main.start + (main.stop - main.start) * place / (POINTS - 1) as f64, Some(sa.num("MF?")?)))
            }
            _ => None,
        };
        Ok(Self {
            volts: if main.unit == "V" { sa.int("LL?")? } else { 0 },
            log: (sa.num("LGA?")?, sa.num("LGB?")?),
            freq_offset: switched(sa, "FO?")?,
            level_offset: switched(sa, "RO?")?,
            quasi_peak: sa.flag("QP?")?,
            trace_a: Trace::read(sa, 'A')?,
            trace_b: Trace::read(sa, 'B')?,
            display_line: switched(sa, "DL?")?,
            marker,
            center_step: if sa.flag("CA?")? { None } else { Some(sa.num("CS?")?) },
            label: None,
            main,
        })
    }

    /// The same with other settings, for a measurement: a live trace, and nothing that changes its numbers.
    pub fn changed(&self, change: impl FnOnce(&mut Settings)) -> Self {
        let mut s = Self { freq_offset: None, level_offset: None, quasi_peak: false, trace_a: Trace::Live, trace_b: Trace::Off, marker: None, ..self.clone() };
        change(&mut s.main);
        s
    }

    /// The same view with other settings. What's added to frequencies and levels stays.
    pub fn same_view(&self, change: impl FnOnce(&mut Settings)) -> Self {
        Self { freq_offset: self.freq_offset, level_offset: self.level_offset, ..self.changed(change) }
    }

    /// Set all of it. `floor`: the least attenuation the input protection allows. With `hands_off`, the attenuator stays as
    /// it is, because a transmitter is connected.
    pub fn apply(&self, sa: &mut R3361, floor: f64, hands_off: bool) -> Res<()> {
        let mut s = self.main.clone();
        if hands_off {
            (s.att, s.att_auto) = (sa.num("AT?")?, false);
        }
        s.att = s.att.max(floor);
        sa.ensure("SWM?", 0.0, "SN")?; // no manual sweep, and none that's limited to a window
        if let (Some((level, on)), true) = (s.generator, sa.has_generator()?) {
            let unit = sa.unit()?;
            let now = sa.generator(unit)?;
            if now.0 != level {
                sa.set_unit("dBm")?;
                sa.set("tg", Val::Num(level))?;
            }
            if now.1 != on {
                sa.generator_on(on)?;
            }
        }
        // the offsets first: frequencies and levels are given with them
        sa.set_unit(s.unit)?;
        if switched(sa, "FO?")? != self.freq_offset {
            sa.cmd(&self.freq_offset.map_or("FOF".into(), |f| format!("FON{}", freq_code(f))))?;
        }
        if switched(sa, "RO?")? != self.level_offset {
            sa.cmd(&self.level_offset.map_or("ROF".into(), |l| format!("RON{}", level_in("dB", l))))?;
        }
        if sa.flag("QP?")? {
            sa.cmd("QF")?; // it has bandwidths of its own, and leaves them behind. They're put right with the others
        }
        sa.restore(&s)?;
        if self.quasi_peak {
            sa.cmd("QN")?;
            for (name, query, want) in [("rbw", "RB?", s.rbw), ("vbw", "VB?", s.vbw)] {
                if sa.num(query)? != want {
                    sa.set(name, Val::Num(want))?;
                }
            }
        }
        if s.unit == "V" {
            sa.ensure("LL?", self.volts as f64, ["LL1", "LL2", "LL4", "LL8"][self.volts.clamp(0, 3) as usize])?;
            sa.cmd(&format!("RE{}", level_in("V", s.reference)))?;
        }
        if s.span_mode == "log" {
            sa.ensure("LGA?", self.log.0, &format!("FA{}", freq_code(self.log.0)))?;
            sa.ensure("LGB?", self.log.1, &format!("FB{}", freq_code(self.log.1)))?;
        }
        match self.center_step {
            Some(f) => sa.cmd(&format!("CS{}", freq_code(f)))?,
            None => sa.ensure("CA?", 1.0, "CA")?,
        }
        if switched(sa, "DL?")? != self.display_line {
            sa.cmd(&self.display_line.map_or("DLF".into(), |l| format!("DLN{}", level_in(s.unit, l))))?;
        }
        if let Some(label) = &self.label {
            sa.cmd(&label_code(label))?;
        }
        if let Some((f, more)) = self.marker {
            sa.cmd(&format!("MN{}", freq_code(f)))?;
            if let Some(more) = more {
                sa.cmd(&format!("MT{}", freq_code(more)))?;
            }
        }
        // last, so that max hold has nothing in it from before
        for (which, t) in [('A', self.trace_a), ('B', self.trace_b)] {
            if sa.ask(&format!("T{which}?"))? != t.state() {
                sa.cmd(&t.code(which))?;
            }
        }
        Ok(())
    }

    /// What's clearly different now, for a message. A few settings are rounded by the analyzer.
    pub fn missed(&self, now: &Self) -> Vec<&'static str> {
        let (a, b) = (&self.main, &now.main);
        let near = |x: f64, y: f64| (x - y).abs() <= 0.02 * x.abs().max(y.abs());
        let hertz = |x: f64, y: f64| (x - y).abs() <= (0.01 * a.span).max(1e3);
        [
            ("unit", a.unit == b.unit),
            ("center", hertz(a.center, b.center)),
            ("span", a.span_mode == b.span_mode && hertz(a.span, b.span)),
            ("ref", (a.reference - b.reference).abs() <= if a.unit == "V" { 0.02 * a.reference.abs() } else { 0.2 }),
            ("dbdiv", a.unit == "V" || (a.dbdiv, a.ndiv) == (b.dbdiv, b.ndiv)), // it has no effect in volts, and can't be set there
            ("att", a.att_auto == b.att_auto && (a.att_auto || a.att == b.att)),
            ("rbw", a.rbw_auto == b.rbw_auto && (a.rbw_auto || near(a.rbw, b.rbw))),
            ("vbw", a.vbw_auto == b.vbw_auto && (a.vbw_auto || near(a.vbw, b.vbw))),
            ("sweep", a.sweep_auto == b.sweep_auto && (a.sweep_auto || near(a.sweep, b.sweep))),
            ("detector", a.detector == b.detector),
            ("trigger", a.trigger == b.trigger),
            ("cal", a.cal == b.cal),
            ("tg", match (a.generator, b.generator) { (Some(a), Some(b)) => a.1 == b.1 && (a.0 - b.0).abs() < 0.6, (a, _) => a.is_none_or(|a| !a.1) }),
            ("offsets", (self.freq_offset, self.level_offset) == (now.freq_offset, now.level_offset)),
            ("traces", (self.trace_a, self.trace_b) == (now.trace_a, now.trace_b)),
        ]
        .into_iter().filter(|x| !x.1).map(|x| x.0).collect()
    }

    pub fn to_json(&self) -> Value {
        let mut m = self.main.to_json();
        m.shift_remove("model");
        let Value::Object(more) = json!({
            "volts": self.volts, "log_start": self.log.0, "log_stop": self.log.1, "freq_offset": self.freq_offset, "level_offset": self.level_offset, "quasi_peak": self.quasi_peak,
            "trace_a": self.trace_a.text(), "trace_b": self.trace_b.text(),
            "display_line": self.display_line, "marker": self.marker.map(|m| m.0), "marker_delta": self.marker.and_then(|m| m.1), "center_step": self.center_step,
        }) else { unreachable!() };
        m.extend(more);
        m.into()
    }

    pub fn from_json(v: &Value) -> Res<Self> {
        let number = |k: &str| v[k].as_f64().filter(|x| x.abs() < 1e12);
        let trace = |k: &str, other| v[k].as_str().map_or(Ok(other), |t| Trace::parse(t).ok_or(format!("\"{k}\" is \"{t}\"")));
        Ok(Self {
            main: Settings::from_json(v)?,
            volts: v["volts"].as_i64().unwrap_or(0).clamp(0, 3),
            log: (number("log_start").unwrap_or(100e6), number("log_stop").unwrap_or(1e9)),
            freq_offset: number("freq_offset"),
            level_offset: number("level_offset"),
            quasi_peak: v["quasi_peak"] == true,
            trace_a: trace("trace_a", Trace::Live)?,
            trace_b: trace("trace_b", Trace::Off)?,
            display_line: number("display_line"),
            marker: number("marker").map(|f| (f, number("marker_delta"))),
            center_step: number("center_step"),
            label: None,
        })
    }
}

/// The folder with the saved settings, one file each.
pub struct Saved {
    store: Store,
    /// The settings before the last ones that were set from here, and what the page had to them.
    pub before: Option<(Setup, Value)>,
}

impl Saved {
    pub fn new(folder: PathBuf) -> Self {
        Self { store: Store::new(folder, "settings", ".json"), before: None }
    }

    /// `page`: what belongs to them on the page, such as its markers. It comes back as it is.
    pub fn save(&self, name: &str, setup: &Setup, page: &Value, now: f64, replace: bool) -> Res<String> {
        let name = self.store.file_name(name)?;
        let all = json!({"format": FORMAT, "version": 1, "program": env!("CARGO_PKG_VERSION"), "model": setup.main.model, "saved": now, "settings": setup.to_json(), "page": page});
        self.store.write(&name, format!("{all:#}\n").as_bytes(), replace)?;
        Ok(name)
    }

    pub fn load(&self, name: &str) -> Res<(Setup, Value)> {
        let all = self.read(name)?;
        let mut setup = Setup::from_json(&all["settings"]).map_err(|e| format!("can't use {name}: {e}"))?;
        setup.main.model = all["model"].as_str().unwrap_or("?").into();
        Ok((setup, all["page"].clone()))
    }

    fn read(&self, name: &str) -> Res<Value> {
        let text = fs::read(self.store.path(name)?).map_err(|e| format!("can't read {name}: {e}"))?;
        let all: Value = serde_json::from_slice(&text).map_err(|e| format!("can't read {name}: {e}"))?;
        if all["format"] == FORMAT { Ok(all) } else { Err(format!("{name} has no saved settings in it")) }
    }

    pub fn list(&self) -> Value {
        let entry = |name: &String| {
            let all = self.read(name).ok()?;
            let s = Setup::from_json(&all["settings"]).ok()?.main;
            Some(json!({"name": name, "saved": all["saved"], "center": s.center, "span": s.span, "span_mode": s.span_mode, "ref": s.reference, "unit": s.unit, "rbw": s.rbw, "rbw_auto": s.rbw_auto}))
        };
        let mut names = self.store.names();
        names.sort_by_key(|n| n.to_lowercase());
        let list: Vec<Value> = names.iter().filter_map(entry).collect();
        json!({"folder": self.store.folder.display().to_string(), "list": list, "before": self.before.is_some()})
    }

    pub fn path(&self, name: &str) -> Res<PathBuf> {
        self.store.path(name)
    }

    pub fn delete(&self, name: &str) -> Res<()> {
        self.store.delete(name)
    }

    pub fn rename(&self, name: &str, to: &str) -> Res<String> {
        self.store.rename(name, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use crate::measure::tests::analyzer;
    use crate::store::tests::Folder;

    fn setup() -> Setup {
        Setup {
            main: Settings {
                model: "R3361A".into(), center: 98e6, span: 20e6, span_mode: "linear", start: 88e6, stop: 108e6, reference: -20.0, dbdiv: Some(5.0), ndiv: 10.0, unit: "dBuV",
                rbw: 100e3, vbw: 100e3, sweep: 0.05, att: 10.0, rbw_auto: false, vbw_auto: true, sweep_auto: true, att_auto: false, detector: "posi", trigger: "free run", cal: false,
                generator: Some((-10.0, false)),
            },
            volts: 0,
            log: (100e6, 1e9),
            freq_offset: Some(-5e6),
            level_offset: None,
            quasi_peak: false,
            trace_a: Trace::Average(16),
            trace_b: Trace::MaxHold,
            display_line: Some(-45.6),
            marker: Some((100e6, Some(-2.5e6))),
            center_step: None,
            label: None,
        }
    }

    #[test]
    fn settings_come_back_from_a_file() {
        let folder = Folder::new("saved");
        let mut s = Saved::new(folder.0.clone());
        let page = json!({"marks": [{"f": 101.3e6}], "hold": true});
        let name = s.save("FM: my stations", &setup(), &page, 1.0, false).unwrap();
        assert_eq!(name, "FM my stations.json");
        assert_eq!(s.load(&name).unwrap(), (setup(), page));
        assert!(s.save("FM my stations", &setup(), &Value::Null, 2.0, false).unwrap_err().contains("already"));
        s.save("FM my stations", &setup(), &Value::Null, 2.0, true).unwrap();
        // other files in the folder are no settings
        fs::write(folder.0.join("a.json"), "{\"format\": \"something else\"}").unwrap();
        fs::write(folder.0.join("b.json"), "").unwrap();
        s.save("air", &setup(), &Value::Null, 3.0, false).unwrap();
        s.before = Some((setup(), Value::Null));
        let list = s.list();
        assert_eq!(list["list"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect::<Vec<_>>(), ["air.json", "FM my stations.json"]);
        assert_eq!((&list["list"][1]["saved"], &list["list"][1]["center"], &list["before"]), (&json!(2.0), &json!(98e6), &json!(true)));
        assert!(s.load("a.json").is_err() && s.load("b.json").is_err() && s.load("../a.json").is_err());
    }

    #[test]
    fn a_changed_file_does_no_harm() {
        let good = setup().to_json();
        assert_eq!(Setup::from_json(&good).unwrap(), Setup { main: Settings { model: "?".into(), ..setup().main }, ..setup() });
        // what goes to the analyzer is made of these, so nothing else may come through
        for (key, bad) in [("center", json!("98e6 IP")), ("unit", json!("RC")), ("detector", json!("DTP RC")), ("trigger", json!(1)), ("trace_a", json!("average 5 RC")), ("ref", Value::Null), ("span", json!(1e300))] {
            let mut v = good.clone();
            v[key] = bad;
            assert!(Setup::from_json(&v).is_err(), "{key}");
        }
        // a file from an older version may have less in it
        let mut v = good;
        for key in ["trace_b", "marker", "log_start", "freq_offset", "volts", "center_step"] {
            v.as_object_mut().unwrap().remove(key);
        }
        let s = Setup::from_json(&v).unwrap();
        assert_eq!((s.trace_b, s.marker, s.log.0, s.freq_offset), (Trace::Off, None, 100e6, None));
    }

    #[test]
    fn a_high_reference_level_gets_its_attenuation_first() {
        let (mut sa, air) = analyzer(10.0, |_| vec![]);
        let now = Setup::read(&mut sa).unwrap();
        for auto in [false, true] {
            now.changed(|s| (s.reference, s.att, s.att_auto) = (20.0, 30.0, auto)).apply(&mut sa, 10.0, false).unwrap();
            assert_eq!(["RE", "AT"].map(|k| lock(&air).of(k)), [20.0, 30.0]);
            now.apply(&mut sa, 10.0, false).unwrap();
            assert_eq!(["RE", "AT"].map(|k| lock(&air).of(k)), [0.0, 10.0]);
        }
    }

    #[test]
    fn it_tells_what_the_analyzer_did_not_take() {
        let mut now = setup();
        // rounded, and a time that's automatic
        (now.main.center, now.main.reference, now.main.sweep) = (98.01e6, -19.9, 0.1);
        assert!(setup().missed(&now).is_empty());
        (now.main.att, now.main.rbw_auto, now.trace_b) = (30.0, true, Trace::Off);
        assert_eq!(setup().missed(&now), ["att", "rbw", "traces"]);
        // one from an analyzer with a generator, on one without
        now = setup();
        now.main.generator = None;
        assert!(setup().missed(&now).is_empty());
        let mut on = setup();
        on.main.generator = Some((-10.0, true));
        assert_eq!(on.missed(&now), ["tg"]);
    }
}
