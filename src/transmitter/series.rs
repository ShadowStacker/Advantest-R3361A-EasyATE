//! More about a radio that has been checked: how strong it is with every setting of its power, at other frequencies, and while it keeps
//! sending. A LoRa node on USB does all of that by itself, see node.rs. With others, someone changes the settings, and the page tells when.
use super::*;

/// How long a node's packets should be, in s. Some of its settings only allow shorter ones.
const PACKET: f64 = 0.6;
/// How long it sends without a break, in s. The least that's worth keeping, if someone lets go too early. And how long the signal has
/// to be gone for that.
const STEADY: f64 = if cfg!(test) { 2.0 } else { 60.0 };
const ENOUGH: f64 = STEADY / 3.0;
const GONE: f64 = if cfg!(test) { 0.6 } else { 4.0 };
/// More settings or frequencies than that are too many to go through.
const STEPS: usize = 40;
/// How long someone has for the next setting, in s.
const PATIENCE: f64 = if cfg!(test) { 1.0 } else { 180.0 };
const LOST: &str = "the node's packets don't arrive any more. Is everything still connected, from its antenna socket through the attenuator to INPUT?";

/// One more measurement. A node knows by itself what it can be set to, and then these lists are empty.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// All settings of its power. If someone else changes them: how they're called.
    Power(Vec<String>),
    /// Other frequencies, in Hz.
    Band(Vec<f64>),
    Steady,
}

impl Part {
    /// What someone wants to know: `{"power": ["low", "high"], "band": [146e6], "steady": true}`, or only some of that.
    pub fn all(v: &Value, node: bool, max: f64) -> Res<Vec<Self>> {
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        let mut all = vec![];
        if !v["power"].is_null() {
            let names: Vec<String> = list("power").iter().filter_map(|n| n.as_str()).map(|n| n.trim().chars().take(30).collect::<String>()).filter(|n| !n.is_empty()).collect();
            all.push(Self::Power(names));
        }
        if !v["band"].is_null() {
            let freqs: Vec<f64> = list("band").iter().filter_map(Value::as_f64).collect();
            if let Some(f) = freqs.iter().find(|f| !(1e5..=max).contains(*f)) {
                return Err(format!("{} MHz is outside of what the analyzer can see", plain(f / 1e6, 3)));
            }
            all.push(Self::Band(freqs));
        }
        if v["steady"] == true {
            all.push(Self::Steady);
        }
        for p in &all {
            let n = match p { Self::Power(l) => l.len(), Self::Band(l) => l.len(), Self::Steady => 1 };
            if !node && n == 0 || n > STEPS {
                return Err(format!("type in what it can be set to, no more than {STEPS} of them"));
            }
        }
        Ok(all)
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Power(_) => "power",
            Self::Band(_) => "band",
            Self::Steady => "steady",
        }
    }

    /// About how long it takes, in s: a real node took 2.3 for every step. Compared with these, the check itself takes `CHECK`.
    pub fn takes(&self, node: Option<&Node>) -> f64 {
        let steps = match self {
            Self::Power(names) => node.map_or(names.len(), |n| n.powers().len()),
            Self::Band(freqs) => node.map_or(freqs.len(), |n| if n.fixed { 0 } else { n.own.band().len() }),
            Self::Steady => return STEADY + 4.0,
        };
        2.3 * steps as f64
    }
}

/// About how long the check of a node takes, in s.
pub const CHECK: f64 = 31.0;

/// How much stronger than the plan a node can be with its lowest power, in dB.
const NEARER: f64 = 12.0;

/// What's known from the check: where the signal is, how wide, and how strong.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub f: f64,
    pub width: f64,
    pub dbm: f64,
}

impl Known {
    pub fn of(result: &Value) -> Option<Self> {
        let n = |k: &str| result[k].as_f64();
        Some(Self { f: n("f")?, width: if result["narrow"] == true { 0.0 } else { n("to")? - n("from")? }, dbm: n("dbm")? })
    }
}

/// What several sweeps over the same signal agree on, in dB. A packet's first moment can be stronger, until the amplifier's supply has
/// settled: 0.8 dB for 0.3 ms with a real one. And when a packet begins or ends just then, a sweep shows less. So one alone doesn't count.
fn agreed(seen: &[f64]) -> Option<f64> {
    let mut v = seen.to_vec();
    v.sort_by(f64::total_cmp);
    v.windows(2).rev().find(|w| w[1] - w[0] <= 0.3).map(|w| (w[0] + w[1]) / 2.0)
}

impl Check<'_> {
    /// A node sends whenever it should. So see to it that during the check, the next packet comes soon after every one. In the pauses,
    /// there's only what isn't the node's.
    pub(super) fn feed(&mut self) -> Result<(), Stop> {
        if let Some(node) = self.node.as_deref_mut().filter(|_| self.feeds && Instant::now() >= self.due) {
            let t = node.packet(PACKET)?;
            self.due = Instant::now() + Duration::from_secs_f64(1.3 * t + 0.05);
        }
        Ok(())
    }

    fn node(&mut self) -> &mut Node {
        self.node.as_deref_mut().expect("only asked for with a node")
    }

    /// A node begins with its lowest power. If that's far too strong already, the attenuator takes off less than someone has said, or an
    /// amplifier makes a lot more of it, as in a 2 W module. Many of these don't bear all that the firmware allows. So it gets no more then.
    pub(super) fn careful(&mut self) -> Result<(), Stop> {
        let Some(f) = self.radio.freq.filter(|_| self.node.as_deref().is_some_and(|n| !n.tried)) else { return Ok(()) };
        let (least, limit, feeds) = (self.node().lowest()?, self.node().limit, std::mem::replace(&mut self.feeds, false));
        self.look_at(f)?;
        let mut seen = vec![];
        for _ in 0..2 {
            let end = Instant::now() + Duration::from_secs_f64(self.node().packet(PACKET)? + 0.3);
            while Instant::now() < end {
                let levels = self.sweep()?;
                seen.extend(self.level_in(&levels));
            }
            if seen.len() > 1 {
                break;
            }
        }
        // A chip's steps are 1 dB each. An amplifier that's at its end has come closer: by 7 to 8 dB with two real ones
        if seen.iter().any(|l| *l > self.radio.most - f64::from(limit - least) + NEARER) {
            return Err(Stop::Refused(format!("with its lowest power setting, {least}, the node is far stronger than it should be already. So it didn't get any more. Is the \
                attenuator set to what you said? If so, there's a strong amplifier behind the node's chip, as in a 2 W module. Many of these break with a setting above 8 \
                or 9. Look up what yours can take, and choose the kind of node that it is").replace('-', "−")));
        }
        self.node().power(limit)?;
        self.node().tried = true;
        self.feeds = feeds;
        Ok(())
    }

    /// Go where only its level counts: with a filter that's wider than the signal.
    fn look_at(&mut self, f: f64) -> Result<(), Stop> {
        self.f = f;
        self.show(View::new(f, 2e6_f64.min(f), match f { f if f >= 25e6 => 300e3, f if f >= 3e6 => 100e3, _ => 30e3 }))
    }

    /// So many dB for each division of the screen, with the top line at least 3 dB above a level.
    fn scale_to(&mut self, dbdiv: f64, dbm: f64) -> Result<(), Stop> {
        if dbdiv != self.dbdiv {
            self.sa.set("dbdiv", Val::Num(dbdiv))?;
            self.dbdiv = dbdiv;
        }
        // while it's in the upper half, it can stay where it is
        let (top, least) = (self.reference - 3.0, self.reference - 4.0 * dbdiv);
        if !(least..=top).contains(&dbm) {
            self.gain(self.att, (dbdiv * ((dbm + 3.0) / dbdiv).ceil()).min(self.att - 10.0))?;
        }
        Ok(())
    }

    /// How strong the signal is in one sweep. None if it isn't there. With a fine scale, the noise is far below the bottom line, and
    /// everything that's lower counts as if it were there.
    fn level_in(&self, levels: &[f64]) -> Option<f64> {
        let top = levels[self.own(levels, self.error() + self.width)];
        (top >= part_of(levels, 0.25) + if self.dbdiv > 2.0 { 10.0 } else { 3.0 }).then_some(top)
    }

    /// Tell the page how far this is, and what it has brought so far. `set`: what the radio has to be set to now.
    fn tell(&self, part: &str, (n, of): (usize, usize), set: &Value, points: &[Value]) {
        self.task.done(n as f64 / of as f64);
        self.task.show(json!({"part": part, "n": n, "of": of, "set": set, "points": points, "packets": self.radio.packets}));
    }

    /// Let the node send a packet, and measure its level. Two sweeps have to agree about that. With short packets, this takes more of them.
    fn packet(&mut self) -> Result<f64, Stop> {
        let (since, mut seen) = (Instant::now(), vec![]);
        while since.elapsed().as_secs_f64() < 12.0 {
            let end = Instant::now() + Duration::from_secs_f64(self.node().packet(PACKET)? + 0.8);
            let before = seen.len();
            loop {
                let levels = self.sweep()?;
                match self.level_in(&levels) {
                    Some(l) => seen.push(l),
                    // it's over, so the next setting won't change anything about this one
                    None if seen.len() > before => break,
                    None => {}
                }
                if Instant::now() > end {
                    break;
                }
            }
            if let Some(l) = agreed(&seen) {
                return Ok(l);
            }
        }
        if seen.len() > 2 { Ok(part_of(&seen, 0.5)) } else { Err(Stop::Failed(LOST.into())) }
    }

    /// The level of a packet with a finer scale. `about`: how strong it should be. If it's something else, it looks again.
    fn fine(&mut self, mut about: f64, dbdiv: f64) -> Result<f64, Stop> {
        for _ in 0..3 {
            self.scale_to(dbdiv, about)?;
            let dbm = self.packet()?;
            if (self.reference - 7.0 * dbdiv..=self.reference).contains(&dbm) {
                return Ok(dbm);
            }
            about = dbm;
        }
        Ok(about)
    }

    /// Someone changes a setting, and lets the radio send. How strong is it then?
    fn by_hand(&mut self) -> Result<f64, Stop> {
        // it can only be weaker than in the check
        self.gain(self.att, top_line(self.power, self.att))?;
        let mut since = Instant::now();
        let late = |since: Instant| since.elapsed().as_secs_f64() > PATIENCE;
        let nothing = || Stop::Failed("nothing has come in for three minutes. What was measured before that is kept".into());
        self.task.went();
        self.task.say("set");
        let mut seen: Vec<f64> = vec![];
        if self.radio.packets {
            // some nodes send by themselves now and then, and that could still be with the setting before. So someone has to say when it's done
            while !self.task.went() {
                self.sweep()?;
                if late(since) {
                    return Err(nothing());
                }
            }
            self.task.say("one");
            since = Instant::now();
            while seen.len() < 4 && agreed(&seen).is_none() {
                let levels = self.sweep()?;
                seen.extend(self.level_in(&levels));
                if late(since) {
                    return Err(nothing());
                }
            }
            return Ok(agreed(&seen).unwrap_or_else(|| part_of(&seen, 0.5)));
        }
        // the first sweep can have a click in it
        while seen.len() < 5 {
            let levels = self.sweep()?;
            match self.level_in(&levels) {
                Some(l) => seen.push(l),
                None => seen.clear(),
            }
            if seen.len() == 2 {
                self.task.say("keep");
            }
            if late(since) {
                return Err(nothing());
            }
        }
        self.free()?;
        Ok(part_of(&seen[1..], 0.5))
    }

    /// Someone can let go now. Wait until that has happened.
    fn free(&mut self) -> Result<(), Stop> {
        self.task.say("free");
        self.silence()
    }

    /// Wait until nothing comes in any more. A node may still have packets left, with short breaks in between.
    fn silence(&mut self) -> Result<(), Stop> {
        let (since, mut gone, mut last) = (Instant::now(), 0, Instant::now());
        let least = Duration::from_millis(if self.node.is_some() { 600 } else { 0 });
        while (gone < 2 || last.elapsed() < least) && since.elapsed().as_secs_f64() < PATIENCE {
            let levels = self.sweep()?;
            if self.level_in(&levels).is_none() { gone += 1 } else { (gone, last) = (0, Instant::now()) }
        }
        Ok(())
    }

    /// How strong is it with every setting of its power?
    fn powers(&mut self, names: &[String]) -> Result<Value, Stop> {
        let f = self.f;
        self.look_at(f)?;
        let mut points = vec![];
        if self.node.is_none() {
            for (n, name) in names.iter().enumerate() {
                self.tell("power", (n, names.len()), &json!(name), &points);
                let dbm = self.by_hand()?;
                points.push(json!([name, hundredths(dbm)]));
            }
        } else {
            let all = self.node().powers();
            // from the least power up. Nobody knows where that begins
            let mut about = None;
            for (n, set) in all.iter().enumerate() {
                self.tell("power", (n, all.len()), &json!(set), &points);
                if !self.node().power(*set)? {
                    continue;
                }
                let dbm = match about {
                    Some(l) => self.fine(l, 5.0)?,
                    None => {
                        self.gain(self.att, top_line(self.power, self.att))?;
                        let rough = self.packet()?;
                        self.fine(rough, 5.0)?
                    }
                };
                about = Some(dbm);
                points.push(json!([set, hundredths(dbm)]));
            }
            let limit = self.node().limit;
            self.node().power(limit)?;
        }
        Ok(json!({"f": f.round(), "points": points}))
    }

    /// How strong is it at other frequencies?
    fn band(&mut self, freqs: &[f64]) -> Result<Value, Stop> {
        let (f, mut points) = (self.f, vec![]);
        if self.node.is_none() {
            for (n, to) in freqs.iter().enumerate() {
                self.tell("band", (n, freqs.len()), &json!(to), &points);
                self.look_at(*to)?;
                let dbm = self.by_hand()?;
                points.push(json!([to, hundredths(dbm)]));
            }
        } else if self.node().fixed {
            return Ok(json!({"points": [], "why": "repeats"}));
        } else {
            let own = f64::from(self.node().own.khz) * 1e3;
            let (freqs, mut about) = (self.node().own.band(), self.power);
            for (n, to) in freqs.iter().enumerate() {
                self.tell("band", (n, freqs.len()), &json!(to), &points);
                self.node().tune(*to)?;
                // its crystal is off by as much as before
                self.look_at(to + f - own)?;
                about = self.fine(about, 2.0)?;
                points.push(json!([to, hundredths(about)]));
            }
            self.node().tune(own)?;
        }
        self.f = f;
        Ok(json!({"points": points}))
    }

    /// Does it get weaker while it keeps sending?
    fn steady(&mut self) -> Result<Value, Stop> {
        const PARTS: usize = 40;
        let by_hand = self.node.is_none();
        // For a whole minute, the attenuator should get less than what it's made for. By how much, that's as much as it's often off by
        let most = if by_hand { self.power } else { self.power.max(self.radio.most) };
        if most > self.radio.rated - 2.0 {
            return if by_hand {
                Err(Stop::Refused("the attenuator gets about as much power as it's made for. For a whole minute, use one that can take more".into()))
            } else {
                Ok(json!({"points": [], "why": "rating"}))
            };
        }
        self.look_at(self.f)?;
        if by_hand {
            self.gain(self.att, top_line(self.power, self.att))?;
            self.task.say("long");
        } else {
            let about = self.packet()?;
            self.scale_to(2.0, about)?;
        }
        let mut all: Vec<Vec<f64>> = vec![vec![]; PARTS];
        let part = |t: f64| ((t / STEADY * PARTS as f64) as usize).min(PARTS - 1);
        let points = |all: &[Vec<f64>]| -> Vec<Value> {
            all.iter().enumerate().filter(|(_, l)| !l.is_empty()).map(|(i, l)| json!([hundredths((i as f64 + 0.5) * STEADY / PARTS as f64), hundredths(part_of(l, 0.5))])).collect()
        };
        let (mut since, mut last) = (Instant::now(), None);
        let (mut air, mut due, mut n) = (0.0, since, 0);
        loop {
            // while one packet is on the air, the next one already waits. If the node doesn't tell, it's a guess
            if !by_hand && self.node().waiting().map_or_else(|| Instant::now() + Duration::from_secs_f64(0.4 * PACKET) >= due, |n| n == 0) {
                let t = self.node().packet(PACKET)?;
                air += t;
                due = due.max(Instant::now()) + Duration::from_secs_f64(t + 0.05);
            }
            // A bit later or earlier every time. Otherwise, packets and sweeps can keep pace with each other for a while, and then half of
            // them show the first moment of a packet
            if !by_hand && !cfg!(test) {
                std::thread::sleep(Duration::from_millis(n * 37 % 60));
                n += 1;
            }
            let levels = self.sweep()?;
            let level = self.level_in(&levels);
            if by_hand && last.is_none() {
                // it begins when the key goes down
                if since.elapsed().as_secs_f64() > PATIENCE {
                    return Err(Stop::Failed("nothing has come in for three minutes".into()));
                }
                if level.is_none() {
                    continue;
                }
                self.task.say("keep");
                (since, last) = (Instant::now(), Some(Instant::now()));
                self.task.done(0.0);
                continue;
            }
            let t = since.elapsed().as_secs_f64();
            if let Some(l) = level {
                all[part(t)].push(l);
                last = Some(Instant::now());
            }
            self.task.done((t / STEADY).min(1.0));
            self.task.show(json!({"part": "steady", "of": STEADY, "points": points(&all)}));
            let gone = last.map_or(t, |l| l.elapsed().as_secs_f64());
            if t >= STEADY || gone > GONE {
                if t - gone < ENOUGH {
                    return Err(Stop::Failed(if by_hand { "the signal was gone too early. This takes a minute with the key down".into() } else { LOST.into() }));
                }
                break;
            }
        }
        let share = if by_hand { 1.0 } else { (air / since.elapsed().as_secs_f64()).min(1.0) };
        if by_hand { self.free()? } else { self.silence()? }
        Ok(json!({"points": points(&all), "share": hundredths(share)}))
    }
}

fn hundredths(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// More about a radio that has been checked. `keep` gets every part as soon as it's done, so that nothing is lost if someone stops the rest.
#[allow(clippy::too_many_arguments)]
pub fn series(sa: &mut R3361, limits: &Limits, task: &Task, left: &mut Option<Setup>, radio: &Radio, node: Option<&mut Node>, known: Known, parts: &[Part], share: f64, keep: &mut dyn FnMut(&str, Value) -> Res<()>) -> Res<Option<()>> {
    let takes: Vec<f64> = parts.iter().map(|p| p.takes(node.as_deref())).collect();
    let all = takes.iter().sum::<f64>().max(1.0);
    ready(sa, limits, task, left, radio, node, |c| {
        (c.f, c.width, c.power, c.feeds, c.all) = (known.f, known.width, known.dbm, false, f64::INFINITY);
        c.gain(attenuator(known.dbm, limits.floor.max(ATT)), c.reference)?;
        let mut before = 0.0;
        for (p, takes) in parts.iter().zip(&takes) {
            // the progress goes on from where the check has ended
            let at = |t: f64| 1.0 - share + share * t / all;
            task.part(at(before), at(before + takes));
            before += takes;
            // someone who has to set something first reads that later
            c.task.say(if c.node.is_some() { c.go_on() } else { "" });
            let by = if c.node.is_some() { "node" } else { "hand" };
            let set = c.node.as_deref().map(|n| n.now.power);
            let mut v = match p {
                Part::Power(names) => c.powers(names)?,
                Part::Band(freqs) => c.band(freqs)?,
                Part::Steady => c.steady()?,
            };
            (v["by"], v["set"]) = (json!(by), if matches!(p, Part::Power(_)) { Value::Null } else { json!(set) });
            keep(p.name(), v)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{near, Setting};
    use super::*;
    use crate::calwizard::lock;
    use crate::node::tests::{open, Fake};
    use crate::store::tests::Folder;
    use std::sync::{Arc, Mutex};

    const F: f64 = 910_525_000.0;
    /// Its crystal is a bit off.
    const OFF: f64 = 3100.0;

    /// The power that comes out of a node whose amplifier is at its end from 17 on. At the upper edge of the band, it's a bit less.
    fn real(set: i8, f: f64) -> f64 {
        (10.0 + f64::from(set)).min(27.3) - (f - 915e6).max(0.0) / 13e6 * 0.6
    }

    /// A node behind 30 dB. After 12 packets without a rest or a change, it's 0.5 dB weaker.
    fn connected(f: &Arc<Mutex<Fake>>) -> Setting {
        stronger(f, 0.0)
    }

    /// The same, but everything arrives so many dB stronger.
    fn stronger(f: &Arc<Mutex<Fake>>, more: f64) -> Setting {
        let f = f.clone();
        Setting::new(65.0, Box::new(move |a, note| {
            assert!(["", "node"].contains(&note), "nobody has to do anything: {note}");
            let node = lock(&f);
            let Some(n) = node.sent.iter().rposition(|(at, t, _)| *at <= Instant::now() && at.elapsed().as_secs_f64() < *t) else { return vec![] };
            let s = node.sent[n].2;
            let rests = |k: usize| node.sent[k].2 != node.sent[k - 1].2 || node.sent[k].0 - node.sent[k - 1].0 > Duration::from_secs_f64(node.sent[k - 1].1 + 0.06);
            let busy = (1..=n).rev().take_while(|k| !rests(*k)).count();
            let center = f64::from(s.khz) * 1e3 + OFF;
            let dbm = real(s.power, center) - 30.0 + more - if busy > 12 { 0.5 } else { 0.0 };
            let place = |k: usize| ((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5;
            (0..50).map(|k| (center + f64::from(s.width) * place(k), dbm)).collect()
        }))
    }

    fn quick_node() -> Arc<Mutex<Fake>> {
        let f = Fake::new();
        // with these, packets are short, and so is the test
        { let n = &mut lock(&f).now; (n.width, n.sf) = (500_000, 7); }
        f
    }

    fn points(v: &Value) -> Vec<(f64, f64)> {
        v["points"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
    }

    #[test]
    fn a_node_by_itself() {
        let (folder, fake) = (Folder::new("series"), quick_node());
        let own = lock(&fake).now;
        let mut node = open(&fake, &folder).unwrap();
        node.without_rests().unwrap();
        let mut s = connected(&fake);
        let radio = Radio::new(&json!({"tx_dbm": 28.0, "ext_db": 30.0, "packets": true, "freq": F})).unwrap().on_usb(true);
        // first the check
        let r = s.run(TX_FLOOR, |sa, limits, task, left| measure(sa, limits, task, left, &radio, Some(&mut node))).unwrap().unwrap();
        near(&r["f"], F + OFF, r["doubt"].as_f64().unwrap());
        near(&r["dbm"], -2.7, 0.3);
        let known = Known::of(&r).unwrap();
        near(&json!(known.width), 500e3, 40e3);
        // then the rest
        let mut kept = json!({});
        let parts = Part::all(&json!({"power": [], "band": [], "steady": true}), true, 2.6e9).unwrap();
        s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, Some(&mut node), known, &parts, 0.7, &mut |part, v| { kept[part] = v; Ok(()) })).unwrap().unwrap();
        let power = points(&kept["power"]);
        assert_eq!((power.len(), power[0].0, power[31].0), (32, -9.0, 22.0));
        assert!(power.iter().all(|(set, dbm)| (dbm - (real(*set as i8, F) - 30.0)).abs() < 0.2), "{power:?}");
        let band = points(&kept["band"]);
        assert!(band.len() == 11 && band[0].0 < 903e6 && band[10].0 > 927e6 && band.iter().all(|(f, dbm)| (dbm - (real(22, *f) - 30.0)).abs() < 0.1), "{band:?}");
        assert_eq!((&kept["band"]["set"], &kept["power"]["set"], &kept["steady"]["by"]), (&json!(22), &Value::Null, &json!("node")));
        let steady = points(&kept["steady"]);
        assert!(steady.len() > 15 && (steady[0].1 - steady.last().unwrap().1 - 0.5).abs() < 0.1 && kept["steady"]["share"].as_f64().unwrap() > 0.7, "{steady:?} {}", kept["steady"]["share"]);
        // it never got anything that's too much, and it has its own settings back
        assert_eq!(lock(&fake).sent.iter().map(|(_, _, s)| s.power).max(), Some(22));
        node.put_back().unwrap();
        assert_eq!(lock(&fake).now, own);
        let done = s.task.json();
        assert!(done["share"] == 1.0 && done["seen"]["part"] == "steady" && done["seen"]["points"].as_array().unwrap().len() == steady.len(), "{done}");
    }

    #[test]
    fn a_node_that_takes_its_time() {
        // between its packets, it does something else. It must not end up with more and more of them
        for old in [false, true] {
            let (folder, fake) = (Folder::new(if old { "series4" } else { "series3" }), quick_node());
            { let f = &mut lock(&fake); (f.old, f.rest) = (old, 0.08); }
            let mut node = open(&fake, &folder).unwrap();
            let mut s = connected(&fake);
            let radio = Radio::new(&json!({"tx_dbm": 28.0, "ext_db": 30.0, "packets": true, "freq": F})).unwrap().on_usb(true);
            let (known, mut kept) = (Known { f: F + OFF, width: 5e5, dbm: -2.7 }, json!({}));
            s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, Some(&mut node), known, &[Part::Steady], 1.0, &mut |part, v| { kept[part] = v; Ok(()) })).unwrap().unwrap();
            let steady = points(&kept["steady"]);
            assert!(steady.len() > 15 && steady.iter().all(|(_, dbm)| (dbm + 2.7).abs() < 0.1), "{steady:?}");
            // it's silent again
            assert!(lock(&fake).sent.last().is_some_and(|(at, t, _)| at.elapsed().as_secs_f64() > *t));
        }
    }

    #[test]
    fn a_node_with_a_module_that_breaks_easily() {
        // its chip may only give 8, and with that, the amplifier behind it gives as much as the attenuator can take
        let (folder, fake) = (Folder::new("series5"), quick_node());
        let own = lock(&fake).now;
        let mut node = open(&fake, &folder).unwrap();
        node.up_to(8);
        let mut s = connected(&fake);
        let radio = Radio::new(&json!({"tx_dbm": 18.0, "ext_db": 30.0, "rating_w": 0.063, "packets": true, "freq": F})).unwrap().on_usb(true);
        let (known, mut kept) = (Known { f: F + OFF, width: 5e5, dbm: -12.0 }, json!({}));
        let parts = Part::all(&json!({"power": [], "steady": true}), true, 2.6e9).unwrap();
        assert!(parts[0].takes(Some(&node)) < 50.0);
        s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, Some(&mut node), known, &parts, 1.0, &mut |part, v| { kept[part] = v; Ok(()) })).unwrap().unwrap();
        let power = points(&kept["power"]);
        assert_eq!((power.len(), power[17].0, kept["steady"].get("why")), (18, 8.0, Some(&json!("rating"))));
        assert_eq!((lock(&fake).sent.iter().map(|(_, _, s)| s.power).max(), kept["steady"]["points"].as_array().map(Vec::len)), (Some(8), Some(0)));
        node.put_back().unwrap();
        assert_eq!(lock(&fake).now, own);
        // with someone at the key, it says why
        let radio = Radio::new(&json!({"tx_dbm": 37.0, "ext_db": 30.0, "rating_w": 5.0})).unwrap();
        let known = Known { f: 146.52e6, width: 0.0, dbm: 6.5 };
        let e = operated(vec![(146.52e6, 6.5)]).run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, None, known, &[Part::Steady], 1.0, &mut |_, _| Ok(()))).unwrap_err();
        assert!(e.contains("one that can take more"), "{e}");
    }

    #[test]
    fn a_node_that_is_too_strong() {
        // a 2 W module that someone takes for one with 1 W, and an attenuator that was forgotten
        for (k, (tx, more)) in [(30.0, 17.0), (22.0, 30.0)].into_iter().enumerate() {
            let (folder, fake) = (Folder::new(&format!("series6{k}")), quick_node());
            let own = lock(&fake).now;
            let mut node = open(&fake, &folder).unwrap();
            let radio = Radio::new(&json!({"tx_dbm": tx, "ext_db": 30.0, "packets": true, "freq": F})).unwrap().on_usb(true);
            let e = stronger(&fake, more).run(TX_FLOOR, |sa, limits, task, left| measure(sa, limits, task, left, &radio, Some(&mut node))).unwrap_err();
            assert!(e.contains("lowest power setting, −9,") && e.contains("above 8 or 9"), "{e}");
            node.put_back().unwrap();
            let f = lock(&fake);
            assert!(f.now == own && (1..=2).contains(&f.sent.len()) && f.sent.iter().all(|(_, _, s)| s.power == -9), "{:?}", f.sent.len());
        }
        // one that isn't connected is no danger. The check itself tells that nothing comes
        let (folder, fake) = (Folder::new("series7"), quick_node());
        let mut node = open(&fake, &folder).unwrap();
        let radio = Radio { patience: 1.0, ..Radio::new(&json!({"tx_dbm": 22.0, "ext_db": 30.0, "packets": true, "freq": F})).unwrap().on_usb(true) };
        let e = stronger(&fake, -90.0).run(TX_FLOOR, |sa, limits, task, left| measure(sa, limits, task, left, &radio, Some(&mut node))).unwrap_err();
        assert!(!e.contains("lowest power") && node.tried, "{e}");
    }

    #[test]
    fn what_sweeps_agree_on() {
        // a real node: every other sweep showed the first moment of a packet
        assert!((agreed(&[-1.2, -0.45, -1.25]).unwrap() + 1.225).abs() < 1e-9);
        assert_eq!((agreed(&[]), agreed(&[-1.2]), agreed(&[-1.2, -4.0]), agreed(&[-1.2, -0.45])), (None, None, None, None));
        assert_eq!(agreed(&[-9.0, -1.0, -1.0]), Some(-1.0));
    }

    #[test]
    fn a_node_whose_cable_comes_off() {
        let (folder, fake) = (Folder::new("series2"), quick_node());
        let mut node = open(&fake, &folder).unwrap();
        let mut s = connected(&fake);
        let radio = Radio::new(&json!({"tx_dbm": 28.0, "ext_db": 30.0, "packets": true, "freq": F})).unwrap().on_usb(true);
        lock(&fake).gone = true;
        let known = Known { f: F, width: 5e5, dbm: -2.7 };
        let mut kept = 0;
        let e = s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, Some(&mut node), known, &[Part::Steady], 1.0, &mut |_, _| { kept += 1; Ok(()) })).unwrap_err();
        assert!(e.contains("the node is gone") && kept == 0, "{e}");
        lock(&fake).gone = false;
    }

    /// A radio that someone operates as they are told. `levels`: at INPUT, step by step.
    fn operated(levels: Vec<(f64, f64)>) -> Setting {
        let (mut step, mut before) = (0, String::new());
        Setting::new(65.0, Box::new(move |a, note| {
            if note == "set" && before != "set" { step += 1; }
            before = note.to_string();
            let (f, dbm) = levels[step.clamp(1, levels.len()) - 1];
            match note {
                // it takes a moment until the key is down
                "set" | "keep" | "long" if a.sweeps % 7 > 2 || note == "keep" => vec![(f, dbm)],
                _ => vec![],
            }
        }))
    }

    #[test]
    fn with_a_key() {
        let radio = Radio::new(&json!({"tx_dbm": 37.0, "ext_db": 30.0})).unwrap();
        let known = Known { f: 146.52e6, width: 0.0, dbm: 7.0 };
        let run = |s: &mut Setting, v: Value| {
            let (mut kept, parts) = (json!({}), Part::all(&v, false, 2.6e9).unwrap());
            s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, None, known, &parts, 1.0, &mut |part, v| { kept[part] = v; Ok(()) })).unwrap().unwrap();
            kept
        };
        let mut s = operated(vec![(146.52e6, -13.0), (146.52e6, -3.2), (146.52e6, 7.0)]);
        let v = run(&mut s, json!({"power": ["low", " mid ", "", "high"]}));
        assert_eq!(v["power"]["points"], json!([["low", -13.0], ["mid", -3.2], ["high", 7.0]]));
        assert!(v["power"]["by"] == "hand" && lock(&s.told).join(" ").trim() == "set keep free set keep free set keep free", "{:?}", s.told);
        let mut s = operated(vec![(144.1e6, 6.0), (147.9e6, 6.8)]);
        assert_eq!(run(&mut s, json!({"band": [144.1e6, 147.9e6]}))["band"]["points"], json!([[144.1e6, 6.0], [147.9e6, 6.8]]));
        let mut s = operated(vec![(146.52e6, 7.0)]);
        let v = run(&mut s, json!({"steady": true}));
        assert!(points(&v["steady"]).len() > 15 && points(&v["steady"]).iter().all(|(_, dbm)| *dbm == 7.0) && v["steady"]["share"] == 1.0, "{v}");
        assert!(lock(&s.told).ends_with(&["long", "keep", "free"].map(String::from)));
    }

    #[test]
    fn packets_by_hand() {
        // someone has to say when the setting is changed. What it sends before that doesn't count
        let radio = Radio::new(&json!({"tx_dbm": 22.0, "ext_db": 20.0, "packets": true})).unwrap();
        let known = Known { f: 906.875e6, width: 250e3, dbm: 2.0 };
        let (mut step, mut before) = (0, String::new());
        let mut s = Setting::new(65.0, Box::new(move |a, note| {
            if note == "one" && before != "one" { step += 1; }
            before = note.to_string();
            if a.sweeps % 3 == 0 { return vec![]; }
            let dbm = if note == "one" { [-8.0, 2.0][step - 1] } else { -30.0 };
            (0..50).map(|k| (906.875e6 + 250e3 * (((a.sweeps * 7919 + k * 104_729) % 1000) as f64 / 1000.0 - 0.5), dbm)).collect()
        }));
        let task = s.task.clone();
        lock(&s.air).on_sweep = Box::new(move |n| if n % 5 == 0 && task.json()["note"] == "set" { task.go() });
        let mut kept = json!({});
        let parts = Part::all(&json!({"power": ["10", "20"]}), false, 2.6e9).unwrap();
        s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, None, known, &parts, 1.0, &mut |part, v| { kept[part] = v; Ok(()) })).unwrap().unwrap();
        assert_eq!(kept["power"]["points"], json!([["10", -8.0], ["20", 2.0]]));
        // if nobody does anything, it ends
        lock(&s.air).on_sweep = Box::new(|_| {});
        let e = s.run(TX_FLOOR, |sa, limits, task, left| series(sa, limits, task, left, &radio, None, known, &parts, 1.0, &mut |_, _| Ok(()))).unwrap_err();
        assert!(e.contains("nothing has come in"), "{e}");
    }

    #[test]
    fn what_can_be_measured() {
        let of = |v: Value, node: bool| Part::all(&v, node, 2.6e9);
        assert_eq!(of(json!(null), false), Ok(vec![]));
        assert_eq!(of(json!({"steady": true, "power": []}), true), Ok(vec![Part::Power(vec![]), Part::Steady]));
        assert!(of(json!({"power": []}), false).unwrap_err().contains("type in"));
        assert!(of(json!({"power": ["", " "]}), false).is_err() && of(json!({"band": vec![146e6; 41]}), false).is_err());
        assert!(of(json!({"band": [146e6, 3e9]}), false).unwrap_err().contains("3000 MHz is outside"));
    }
}
