//! Input overload guard.
//!
//! The manual's corrected limit (errata to p. 3-2, and spec p. 10-4) is +25 dBm with the input
//! attenuator at 30 dB OR MORE. It gives no figure for smaller settings, so this assumes the same
//! level behind the attenuator: 10 dB less attenuation, 10 dB less input.
//!
//! No software can stop an overload that is already on the connector. The guard helps by planning
//! before a transmitter is connected, by keeping attenuation switched in, and by warning early.
use crate::prologix::Res;
use crate::r3361::{above_dbm, Scale, STEPS, TOP};
use serde_json::{json, Value};

pub const MAX_INPUT_DBM: f64 = 25.0;
const MAX_AFTER_ATT_DBM: f64 = MAX_INPUT_DBM - 30.0;
/// Warn and act this far below a limit.
pub const MARGIN_DB: f64 = 5.0;
/// Lowest attenuator setting the guard allows normally, and while a transmitter is connected.
pub const FLOOR: f64 = 10.0;
pub const TX_FLOOR: f64 = 30.0;
pub const MAX_ATT: f64 = 50.0;

/// The LO feedthrough reads +13 dBm at 10 dB attenuation, and more with more.
pub const SPIKE_DBM: f64 = -10.0;

pub fn limit_dbm(att: f64) -> f64 {
    (att + MAX_AFTER_ATT_DBM).min(MAX_INPUT_DBM)
}

/// Convert a displayed level to dBm. None for units that can't be judged.
fn to_dbm(level: f64, unit: &str) -> Option<f64> {
    Some(level - above_dbm(unit)?)
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Seen {
    /// Strongest signal, dBm.
    Peak(f64),
    /// Runs off the top of the screen, which is at this many dBm. However strong the signal is, the
    /// analyzer reads at most 0.4 to 10 dB above the top line, depending on the scale.
    OffScreen(f64),
    Unknown,
}

/// From which frequency on the analyzer's own LO feedthrough at 0 Hz is out of the way. Frequencies can be off by 1.7% of the
/// span, so this spike isn't always where it belongs. `big`: whether a point is as strong as the spike or off the top of
/// the screen. `skirt`: how far it reaches to the side, in filter widths.
pub fn past_spike(freqs: &[f64], rbw: f64, skirt: f64, big: impl Fn(usize) -> bool) -> f64 {
    let step = freqs[1] - freqs[0];
    let least = (20.0 * rbw).max(6.0 * step);
    let near = freqs.partition_point(|f| *f < 0.02 * (freqs[freqs.len() - 1] - freqs[0]));
    let Some(from) = (0..near).find(|i| big(*i)) else { return least };
    let to = (from..freqs.len()).take_while(|i| big(*i)).last().unwrap_or(from);
    least.max(freqs[to] + skirt * rbw + step)
}

/// Strongest external signal in a trace. Skips the analyzer's own LO feedthrough near 0 Hz.
pub fn strongest(sc: &Scale, counts: &[u16], rbw: f64) -> Seen {
    let freqs = sc.freqs();
    let big = |i: usize| f64::from(counts[i]) >= TOP || to_dbm(sc.levels(&counts[i..=i])[0], sc.unit).is_some_and(|l| l >= SPIKE_DBM);
    let lo_end = past_spike(&freqs, rbw, 5.0, big);
    let Some(top) = freqs.iter().zip(counts).filter(|(f, _)| **f > lo_end).map(|(_, c)| *c).max() else {
        return Seen::Unknown;
    };
    let peak = sc.levels(&[top])[0];
    let over = f64::from(top) >= TOP + 5.0 && peak >= sc.reference + 0.3;
    match (to_dbm(peak, sc.unit), to_dbm(sc.reference, sc.unit)) {
        (Some(p), Some(r)) => if over { Seen::OffScreen(r) } else { Seen::Peak(p) },
        _ => Seen::Unknown,
    }
}

/// What to do about a signal, given the present attenuator setting.
#[derive(Debug, PartialEq)]
pub struct Reaction {
    pub danger: bool,
    pub att: f64,
    pub text: String,
}

pub fn react(seen: Seen, att: f64) -> Option<Reaction> {
    let (p, off) = match seen {
        Seen::Peak(p) => (p, false),
        Seen::OffScreen(p) => (p, true),
        Seen::Unknown => return None,
    };
    let danger = p >= MAX_INPUT_DBM - MARGIN_DB;
    if off && !danger {
        let least = if p.round() == 0.0 { "0".into() } else { format!("{p:+.0}") };
        return (att < TX_FLOOR).then(|| Reaction {
            danger,
            att: TX_FLOOR,
            text: format!("A signal runs off the top of the screen, so its real level is unknown (more than {least} dBm). The attenuator was raised to 30 dB as a precaution."),
        });
    }
    (p >= limit_dbm(att) - MARGIN_DB).then(|| Reaction {
        danger,
        att: MAX_ATT,
        text: if danger {
            format!("Input is at {p:+.1} dBm{}. The absolute limit is +25 dBm. Stop transmitting now, then add attenuation in front of INPUT.", if off { " or more" } else { "" })
        } else {
            format!("Strong signal: {p:+.1} dBm at INPUT, too close to what the analyzer should get at {att:.0} dB attenuation. The attenuator was raised to 50 dB.")
        },
    })
}

/// Refuse a command that would obviously take the attenuator below `floor`. Other routes are caught
/// afterwards by reading the setting back. While a transmitter is connected that's too late, so then
/// everything is refused that could do it: softkeys and recalled settings too, and keys that could be
/// for the attenuator.
pub fn refuse(text: &str, floor: f64) -> Option<String> {
    let text = text.to_uppercase();
    let words: Vec<&str> = text.split([' ', ',', ';']).filter(|w| !w.is_empty()).collect();
    let letters = |c: char| c.is_ascii_alphabetic();
    let changes = |w: &&str| STEPS.contains(w) || w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || ["GZ", "MZ", "KZ", "HZ", "DB"].contains(w);
    words.iter().enumerate().find_map(|(i, w)| {
        let below = w.strip_prefix("AT").and_then(|n| n.trim_end_matches(letters).parse::<f64>().ok()).is_some_and(|v| v < floor);
        let may_reset = ["IP", "AL", "AA", "AC", "CLA", "CLG"].contains(w) || ["IT", "RC", "SHRC", "SF", "UR"].iter().any(|k| w.strip_prefix(k).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())));
        let lowers = changes(w) && !["UP", "CU", "FU"].contains(w) && words[..i].iter().rev().find(|w| !changes(w)).is_none_or(|f| *f == "AT");
        (below || floor > FLOOR && (may_reset || lowers)).then(|| {
            if floor > FLOOR {
                format!("Blocked by input protection: {w} could lower the attenuator while a transmitter is connected. End transmitter mode first.")
            } else {
                format!("Blocked by input protection: it keeps the attenuator at {floor:.0} dB or more. Switch the guard off if you need less.")
            }
        })
    })
}

/// The same for a channel of the analyzer, which was saved with this much attenuation.
pub fn refuse_channel(n: usize, att: f64, floor: f64) -> Option<String> {
    let why = if floor > FLOOR {
        format!("While a transmitter is connected, it has to be {floor:.0} dB or more. End transmitter mode first.")
    } else {
        format!("The protection keeps it at {floor:.0} dB or more. Switch the guard off if you need less.")
    };
    (att < floor).then(|| format!("Blocked by input protection: channel {n} was saved with the attenuator at {att:.0} dB. {why}"))
}

/// A checked plan for connecting a transmitter.
#[derive(Debug)]
pub struct Plan {
    pub ok: bool,
    pub att: f64,
    pub reference: f64,
    pub json: Value,
}

fn ceil10(x: f64) -> f64 {
    (x / 10.0).ceil() * 10.0
}

/// `tx_dbm`: highest transmitter power. `ext_db`: attenuation between it and INPUT.
/// `rating_w`: power rating of the first attenuator.
pub fn plan(tx_dbm: f64, ext_db: f64, rating_w: f64) -> Res<Plan> {
    if !(tx_dbm.is_finite() && (-60.0..=70.0).contains(&tx_dbm)) {
        return Err("enter the transmitter's highest power".into());
    }
    if !(ext_db.is_finite() && (0.0..=120.0).contains(&ext_db)) || !rating_w.is_finite() || rating_w < 0.0 {
        return Err("enter the external attenuation (0 if none) and its power rating".into());
    }
    let watts = 10f64.powf((tx_dbm - 30.0) / 10.0);
    let level = tx_dbm - ext_db;
    // aim for +10 dBm or less at INPUT, in the 10 dB steps attenuators come in
    let need = ceil10(tx_dbm - 10.0).max(0.0);
    let mut problems = vec![];
    let mut cautions = vec![];
    if level > MAX_INPUT_DBM - MARGIN_DB {
        problems.push(format!("INPUT would get {level:+.1} dBm. The absolute limit is +25 dBm, and this program stops at +20 dBm. Use at least {need:.0} dB of external attenuation."));
    } else if level > 10.0 {
        cautions.push(format!("INPUT would get {level:+.1} dBm. That's allowed, but {need:.0} dB of external attenuation would leave a comfortable margin."));
    } else if level < -20.0 && ext_db >= need + 10.0 {
        cautions.push(format!("INPUT would get only {level:.0} dBm. That's safe, but weak harmonics drown in the noise then. {need:.0} dB of external attenuation are enough."));
    }
    if ext_db > 0.0 && rating_w < watts {
        problems.push(format!("The attenuator is rated for {} W but the transmitter makes {} W. It could burn out and let full power through.", sig(rating_w), sig(watts)));
    } else if ext_db > 0.0 && rating_w < 1.95 * watts {
        cautions.push("The attenuator is close to its power rating. Keep transmissions short and let it cool.".into());
    }
    let att = ceil10(level + 30.0).clamp(TX_FLOOR, MAX_ATT);
    let reference = ceil10(level + 5.0).clamp(-20.0, 30.0);
    let ok = problems.is_empty();
    let json = json!({"ok": ok, "tx_watts": watts, "tx_dbm": tx_dbm, "input_dbm": level, "needed_db": need,
                      "needed_w": 2.0 * watts, "att": att, "ref": reference, "problems": problems, "cautions": cautions});
    Ok(Plan { ok, att, reference, json })
}

fn sig(x: f64) -> String {
    crate::r3361::plain(x, if x >= 10.0 { 0 } else if x >= 1.0 { 1 } else { 3 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_follow_the_attenuator() {
        assert_eq!([0.0, 10.0, 30.0, 50.0].map(limit_dbm), [-5.0, 5.0, 25.0, 25.0]);
    }

    #[test]
    fn plans() {
        let p = |w: f64, ext, rating| plan(10.0 * (w * 1000.0).log10(), ext, rating).unwrap();
        assert!(!p(5.0, 0.0, 0.0).ok, "5 W straight in");
        assert!(!p(1.0, 0.0, 0.0).ok, "1 W straight in");
        assert!(!p(5.0, 30.0, 2.0).ok, "attenuator too small");
        let hand = p(5.0, 30.0, 10.0);
        assert!(hand.ok && hand.json["cautions"].as_array().unwrap().is_empty());
        assert_eq!((hand.att, hand.reference), (40.0, 20.0));
        assert_eq!(hand.json["needed_db"], 30.0);
        assert!(p(0.001, 0.0, 0.0).ok, "1 mW needs nothing");
        // too much of it hides things, if less would do
        let caution = |tx, ext| plan(tx, ext, 100.0).unwrap().json["cautions"][0].as_str().unwrap_or("").to_string();
        assert!(caution(22.0, 60.0).contains("only -38 dBm") && caution(22.0, 60.0).contains("20 dB of external attenuation are enough"));
        assert!(caution(22.0, 40.0).is_empty() && caution(-30.0, 0.0).is_empty());
        assert!(plan(f64::NAN, 0.0, 0.0).is_err() && plan(30.0, -3.0, 1.0).is_err() && plan(30.0, 30.0, f64::NAN).is_err());
        // whatever the inputs, an approved plan never exceeds the limit at the attenuation it sets
        for tx in -20..=60 {
            for ext in 0..=60 {
                let p = plan(f64::from(tx), f64::from(ext), 1e6).unwrap();
                assert!(!p.ok || f64::from(tx - ext) <= limit_dbm(p.att) - MARGIN_DB, "{tx} dBm, {ext} dB");
            }
        }
    }

    #[test]
    fn sees_past_the_lo_feedthrough() {
        let mut sc = Scale { start: 0.0, stop: 2.6e9, reference: 0.0, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" };
        let mut c = vec![50; 701];
        c[2] = 450;
        assert_eq!(strongest(&sc, &c, 1e6), Seen::Peak(-70.0));
        c[300] = 340;
        assert_eq!(strongest(&sc, &c, 1e6), Seen::Peak(-12.0));
        c[300] = 450;
        assert_eq!(strongest(&sc, &c, 1e6), Seen::OffScreen(0.0));
        sc.unit = "V";
        assert_eq!(strongest(&sc, &c, 1e6), Seen::Unknown);
    }

    #[test]
    fn finds_the_lo_feedthrough_where_it_does_not_belong() {
        // measured: 0 to 500 MHz with an RBW of 300 kHz. The spike is at 6.4 MHz, and off the top of the screen
        let look = |c: &[u16], stop: f64, reference: f64, rbw: f64| strongest(&Scale { start: 0.0, stop, reference, dbdiv: Some(10.0), ndiv: 8.0, unit: "dBm" }, c, rbw);
        let mut c = vec![50; 701];
        c[8..=11].copy_from_slice(&[180, 450, 450, 390]);
        assert_eq!(look(&c, 500e6, 0.0, 3e5), Seen::Peak(-70.0));
        // a transmitter next to it, just as far off the top
        c[20] = 450;
        assert_eq!(look(&c, 500e6, 0.0, 3e5), Seen::OffScreen(0.0));
        // with a higher reference level all of it is on the screen
        let mut c = vec![50; 701];
        c[7..=10].copy_from_slice(&[330, 369, 366, 200]); // the top is at 30 dBm - 31 * 0.2 dB
        assert_eq!(look(&c, 30e6, 30.0, 1e4), Seen::Peak(-40.0));
        // and without the spike, a signal close to 0 Hz isn't one, unless it's as strong
        let mut c = vec![50; 701];
        c[12] = 290;
        assert_eq!(look(&c, 30e6, 0.0, 1e4), Seen::Peak(-22.0));
    }

    #[test]
    fn notices_signals_above_the_top_line_at_every_scale() {
        // the highest counts an R3361A gave for a signal 2 dB or more above the reference level
        for (dbdiv, ndiv, highest) in [(10.0, 8.0, 409), (5.0, 10.0, 415), (2.0, 10.0, 437), (1.0, 10.0, 448), (0.5, 10.0, 486), (0.2, 10.0, 486), (0.1, 10.0, 617)] {
            let sc = Scale { start: 1e9, stop: 1.1e9, reference: -20.0, dbdiv: Some(dbdiv), ndiv, unit: "dBm" };
            let look = |count| strongest(&sc, &[vec![90; 700], vec![count]].concat(), 1e6);
            assert_eq!(look(highest), Seen::OffScreen(-20.0), "{dbdiv} dB/div");
            assert!(matches!(look(404), Seen::Peak(p) if (p + 20.0).abs() < 1.0), "{dbdiv} dB/div");
        }
    }

    #[test]
    fn reactions() {
        assert_eq!(react(Seen::Peak(-12.0), 10.0), None);
        assert_eq!(react(Seen::Peak(2.0), 10.0).map(|r| (r.danger, r.att)), Some((false, 50.0)));
        assert_eq!(react(Seen::Peak(8.0), 40.0), None);
        assert_eq!(react(Seen::Peak(21.0), 50.0).map(|r| r.danger), Some(true));
        assert_eq!(react(Seen::OffScreen(0.0), 10.0).map(|r| r.att), Some(30.0));
        assert_eq!(react(Seen::OffScreen(10.0), 40.0), None);
        // however strong it is, that's too much
        assert_eq!(react(Seen::OffScreen(20.0), 40.0).map(|r| (r.danger, r.att)), Some((true, 50.0)));
        assert!(react(Seen::OffScreen(20.0), 30.0).unwrap().text.contains("+20.0 dBm or more"));
    }

    #[test]
    fn refusals() {
        assert!(refuse("at0db", FLOOR).is_some() && refuse("CF1GZ AT0", FLOOR).is_some());
        assert!(refuse("AT10DB", FLOOR).is_none() && refuse("AL", FLOOR).is_none() && refuse("AT?", FLOOR).is_none());
        assert!(refuse("AT20DB", TX_FLOOR).is_some() && refuse("AL", TX_FLOOR).is_some() && refuse("AT30DB", TX_FLOOR).is_none());
        // the same with keys
        assert!(refuse("AT0GZ", FLOOR).is_some() && refuse("AT DN", FLOOR).is_none());
        for bad in ["AT DN", "AT UP CD", "AT 2 0 GZ", "DN", "20GZ", "CO SF6", "RC5SF1", "IT0", "AC", "UR1", "CF AT FD"] {
            assert!(refuse(bad, TX_FLOOR).is_some(), "{bad}");
        }
        for ok in ["AT UP", "CF DN", "CF CD CD", "RE-10DB", "CF 1 0 0 MZ", "CO", "UR", "ME", "MN FD", "AT", "AT?"] {
            assert!(refuse(ok, TX_FLOOR).is_none(), "{ok}");
        }
        assert!(refuse_channel(5, 10.0, FLOOR).is_none() && refuse_channel(5, 0.0, 0.0).is_none() && refuse_channel(5, 30.0, TX_FLOOR).is_none());
        assert!(refuse_channel(5, 0.0, FLOOR).unwrap().contains("guard off") && refuse_channel(5, 10.0, TX_FLOOR).unwrap().contains("transmitter mode"));
    }
}
