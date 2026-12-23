//! The band watch: the analyzer looks at one band over and over, for hours. This gets it ready for that. The sweeps go into a
//! recording, and `activity` works out from them what was on the air.
use crate::activity::MIDDLE;
use crate::explore::Explorer;
use crate::measure::{settle, Limits, Stop, Task, ATT, REF};
use crate::prologix::Res;
use crate::r3361::{Scale, POINTS, R3361};
use crate::ruler::{Ruler, TEST_HZ};
use crate::saved::Setup;
use serde_json::{json, Value};

/// What a recording is about, in its first block.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub name: String,
    /// The range as it's set, and as it really is.
    pub set: (f64, f64),
    pub range: (f64, f64),
    /// None if it couldn't be measured. Then the two are the same.
    pub ruler: Option<Ruler>,
    /// How wide a channel is, in Hz. 0 if that isn't known.
    pub width: f64,
    /// If the channels are evenly spaced: the middle of one of them, and how far it is to the next.
    pub raster: Option<(f64, f64)>,
    /// Whether signals can be shorter than a point of the sweep.
    pub bursts: bool,
    /// The analyzer has settings of its own for it, and gets the ones from before back at the end.
    pub own: bool,
}

/// It shouldn't break the block of JSON at the start of the recording.
const LONGEST_NAME: usize = 60;
/// A sweep covers up to 1% less than it's set to, and is up to 1.5% off to one side (measured on an R3361A). So set this much
/// more on both sides, as a part of the range.
const MORE: f64 = 0.02;

fn pair(a: &Value, b: &Value) -> Option<(f64, f64)> {
    a.as_f64().zip(b.as_f64())
}

impl Watch {
    /// Get the analyzer ready. `plan`: `name`, `width`, `raster`, `bursts`, and `start` and `stop` with `rbw` and `sweep`. Without
    /// a range, it's the one that's on the screen now, and all the settings stay. Returns the settings as well. None if it was
    /// stopped on request.
    pub fn prepare(sa: &mut R3361, explorer: &mut Explorer, limits: &Limits, task: &Task, left: &mut Option<Setup>, plan: &Value) -> Res<Option<(Self, Setup)>> {
        let wanted = pair(&plan["start"], &plan["stop"]);
        let own = wanted.is_some();
        task.done(0.0);
        if let Some((start, stop)) = wanted {
            let more = MORE * (stop - start);
            explorer.prepare(sa, &json!({"start": (start - more).max(0.0).round(), "stop": (stop + more).round(), "rbw": plan["rbw"], "sweep": plan["sweep"], "ref": REF, "save": true}))?;
        }
        sa.free_run()?; // it may have been in single sweep
        task.done(0.2);
        let measured = limits.with_settings_back(sa, left, |sa, before| {
            let m = &before.main;
            if m.span <= 0.0 || m.span_mode == "log" {
                return Err(Stop::Refused("the band watch needs a normal span. View, Full span gets you there".into()));
            }
            if m.unit == "V" {
                return Err(Stop::Refused("the band watch needs levels in dB. Set the unit to dBm".into()));
            }
            before.changed(|s| {
                (s.unit, s.dbdiv, s.ndiv, s.reference) = ("dBm", Some(10.0), 8.0, REF);
                (s.att, s.att_auto) = (m.att.max(ATT).max(limits.floor), false); // it may be up for a reason
                (s.detector, s.trigger, s.cal) = ("posi", "free run", true);
                s.center = TEST_HZ;
            }).apply(sa, limits.floor, false)?;
            settle(sa)?;
            task.done(0.4);
            Ok((Ruler::measure(m.span, MIDDLE, |code| limits.next_sweeps(sa, code))?, before.clone()))
        });
        let (ruler, setup) = match measured {
            Ok(Some(both)) => both,
            other => {
                if own && left.is_none() {
                    explorer.put_back(sa)?;
                }
                return other.map(|_| None);
            }
        };
        task.done(0.9);
        let sc = sa.scale()?;
        let (middle, span) = ((sc.start + sc.stop) / 2.0, sc.stop - sc.start);
        let real = |point: usize| (middle + ruler.unwrap_or(Ruler::NONE).offset(point as f64, span)).round();
        let watch = Self {
            name: plan["name"].as_str().unwrap_or("").chars().take(LONGEST_NAME).collect(),
            set: (sc.start, sc.stop),
            range: (real(0), real(POINTS - 1)),
            ruler,
            width: plan["width"].as_f64().unwrap_or(0.0),
            raster: ruler.and_then(|_| pair(&plan["raster"][0], &plan["raster"][1])), // otherwise nobody knows which channel it is
            bursts: plan["bursts"] == true,
            own,
        };
        Ok(Some((watch, setup)))
    }

    /// What the analyzer really covers when it's set to this range.
    pub fn real(&self, range: (f64, f64)) -> (f64, f64) {
        if range == self.set { self.range } else { range }
    }

    /// The scale of a sweep, with the frequencies as they really are.
    pub fn correct(&self, scale: Scale) -> Scale {
        let (start, stop) = self.real((scale.start, scale.stop));
        Scale { start, stop, ..scale }
    }

    pub fn to_json(&self) -> Value {
        json!({"name": self.name, "start": self.range.0, "stop": self.range.1, "set": [self.set.0, self.set.1], "ruler": self.ruler.map(Ruler::to_json),
               "width": self.width, "raster": self.raster.map(|r| [r.0, r.1]), "bursts": self.bursts, "own": self.own})
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            name: v["name"].as_str()?.into(),
            set: pair(&v["set"][0], &v["set"][1])?,
            range: pair(&v["start"], &v["stop"])?,
            ruler: Ruler::from_json(&v["ruler"]),
            width: v["width"].as_f64()?,
            raster: pair(&v["raster"][0], &v["raster"][1]),
            bursts: v["bursts"] == true,
            own: v["own"] == true,
        })
    }
}
