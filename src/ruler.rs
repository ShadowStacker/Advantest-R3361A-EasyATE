//! How far the analyzer's frequencies are off. Its scale is stretched by up to 2%, and it's shifted a little. Both depend on the
//! span and the sweep time, and change slowly from day to day. The analyzer's own test signal tells by how much.
use crate::measure::{level, middle_at, Stop, REF};
use crate::r3361::{freq_code, POINTS};
use serde_json::{json, Value};

/// The analyzer's own test signal.
pub const TEST_HZ: f64 = 30e6;
pub const TEST_DBM: f64 = -20.0;
/// The analyzer's spike at 0 Hz would be stronger than the test signal. So sweeps have to begin above this.
pub const CLEAR_HZ: f64 = 2e6;

/// Where in a sweep a frequency really is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    pub stretch: f64,
    pub shift: f64,
}

impl Ruler {
    /// For when it isn't known.
    pub const NONE: Self = Self { stretch: 1.0, shift: 0.0 };

    /// Find it out, with the test signal near both edges of the span and in its middle. It has to be on, with the reference
    /// level at `REF`. `traces` makes some after a command, which should be done as it is afterwards. `below`: what counts as the
    /// middle of a signal, see `middle_at`. None if the signal isn't there, or if the span is too wide for it.
    pub fn measure(span: f64, below: f64, mut traces: impl FnMut(&str) -> Result<Vec<Vec<u16>>, Stop>) -> Result<Option<Self>, Stop> {
        let right = ((TEST_HZ - CLEAR_HZ) / span - 0.5).min(0.4);
        if right < 0.1 {
            return Ok(None);
        }
        let mut pairs = vec![];
        for place in [-0.4, 0.0, right] {
            for counts in traces(&center_code(TEST_HZ - place * span))? {
                let levels: Vec<f64> = counts.into_iter().map(|c| level(c, REF)).collect();
                let top = (0..POINTS).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).expect("a trace has points");
                if (levels[top] - TEST_DBM).abs() > 3.0 {
                    return Ok(None);
                }
                pairs.push((share(middle_at(&levels, top, below)), place));
            }
        }
        Ok(Some(Self::fit(&pairs)).filter(|r| (r.stretch - 1.0).abs() < 0.03 && r.shift.abs() < 0.03))
    }

    /// The line through pairs of (where a signal is in the sweep, where it should be), from -0.5 to 0.5.
    fn fit(pairs: &[(f64, f64)]) -> Self {
        let mean = |f: fn(&(f64, f64)) -> f64| pairs.iter().map(f).sum::<f64>() / pairs.len() as f64;
        let (x, y) = (mean(|p| p.0), mean(|p| p.1));
        let stretch = pairs.iter().map(|p| (p.0 - x) * (p.1 - y)).sum::<f64>() / pairs.iter().map(|p| (p.0 - x).powi(2)).sum::<f64>();
        Self { stretch, shift: y - stretch * x }
    }

    /// How far a point is from the center.
    pub fn offset(self, point: f64, span: f64) -> f64 {
        (self.stretch * share(point) + self.shift) * span
    }

    pub fn to_json(self) -> Value {
        json!([self.stretch, self.shift].map(|x| (x * 1e7).round() / 1e7))
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self { stretch: v[0].as_f64()?, shift: v[1].as_f64()? })
    }
}

fn share(point: f64) -> f64 {
    point / (POINTS - 1) as f64 - 0.5
}

pub fn center_code(hz: f64) -> String {
    format!("CF{}", freq_code(hz))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_a_file() {
        let r = Ruler { stretch: 0.9921, shift: -0.0007 };
        assert_eq!(Ruler::from_json(&serde_json::from_str(&r.to_json().to_string()).unwrap()), Some(r));
        assert_eq!((Ruler::from_json(&Value::Null), Ruler::from_json(&json!([1.0]))), (None, None));
        assert_eq!(Ruler::NONE.offset(700.0, 20e6), 10e6);
    }
}
