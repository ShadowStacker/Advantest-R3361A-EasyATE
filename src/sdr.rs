//! The user's SDR program as a partner: it tunes to a signal that the analyzer shows, and plays or decodes it with an
//! antenna of its own. The analyzer goes on sweeping meanwhile.
//!
//! OnAir, SDR++ and Gqrx all take the commands of Hamlib's rigctl, lines of text on a network port of this computer, but
//! each has habits of its own (read in their sources in December 2026). `F` and `M` set the frequency and the mode, `f` and
//! `m` read them, and `_` and `v` tell the programs apart. Never `T`: with that, OnAir and real radios start to transmit.
use crate::prologix::Res;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// Where they listen, unless someone has changed that: Gqrx, and then the others.
pub const PORTS: [u16; 2] = [7356, 4532];
/// Names that all of them know.
const MODES: [&str; 5] = ["WFM", "FM", "AM", "USB", "LSB"];
/// A program that's there tells who it is right away. SDR++ talks to one client at a time, and lets others wait.
const QUICK: Duration = Duration::from_millis(1500);
/// OnAir gives up after 3 s, and Gqrx answers once the radio is running.
const PATIENT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Program {
    OnAir,
    SdrPlusPlus,
    Gqrx,
    /// SDRangel, for example. Its commands for the mode are different.
    Other,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Self::OnAir => "OnAir",
            Self::SdrPlusPlus => "SDR++",
            Self::Gqrx => "Gqrx",
            Self::Other => "Your SDR program",
        }
    }
}

struct Link {
    stream: TcpStream,
    got: Vec<u8>,
}

impl Link {
    /// None if nobody listens there.
    fn open(port: u16) -> Option<Self> {
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&at, Duration::from_millis(300)).ok()?;
        stream.set_write_timeout(Some(QUICK)).ok()?;
        Some(Self { stream, got: vec![] })
    }

    /// The line ends with "\n" only: SDR++ would take a "\r" for a part of the last word.
    fn say(&mut self, line: &str) -> Res<()> {
        self.stream.write_all(format!("{line}\n").as_bytes()).map_err(|_| "it hung up".into())
    }

    fn line(&mut self, patience: Duration) -> Res<String> {
        let end = Instant::now() + patience;
        loop {
            if let Some(n) = self.got.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.got.drain(..=n).collect();
                return Ok(String::from_utf8_lossy(&line).trim().to_string());
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() || self.got.len() > 10_000 {
                return Err("it doesn't answer".into());
            }
            self.stream.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
            let mut some = [0; 512];
            match self.stream.read(&mut some) {
                Ok(0) => return Err("it hung up".into()),
                Ok(n) => self.got.extend(&some[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Err("it doesn't answer".into()),
            }
        }
    }

    fn ask(&mut self, line: &str, patience: Duration) -> Res<String> {
        self.say(line)?;
        self.line(patience)
    }

    /// Whether it did what it was told.
    fn order(&mut self, line: &str) -> Res<bool> {
        Ok(self.ask(line, PATIENT)? == "RPRT 0")
    }

    fn who(&mut self) -> Res<Program> {
        Ok(match self.ask("_", QUICK)?.as_str() {
            "RPRT 1" => Program::SdrPlusPlus,
            "RPRT -4" if self.ask("v", QUICK)? == "VFOA" => Program::OnAir,
            "RPRT -4" => Program::Other,
            i if i.starts_with("Gqrx") => Program::Gqrx,
            // Hamlib's own rigctld tells something about the radio here
            _ => return Err("that's Hamlib with a real radio, or something else that isn't an SDR program. EasyATE leaves it alone".into()),
        })
    }
}

/// The first SDR program that answers, or why none does.
fn find(ports: &[u16]) -> Result<(Link, Program), Option<String>> {
    let mut trouble = None;
    for &port in ports {
        let Some(mut link) = Link::open(port) else { continue };
        match link.who() {
            // it answers unknown commands twice, so begin anew
            Ok(Program::Other) => match Link::open(port) {
                Some(link) => return Ok((link, Program::Other)),
                None => trouble = Some(format!("the program on port {port} hung up")),
            },
            Ok(program) => return Ok((link, program)),
            Err(e) => trouble = Some(match e.as_str() {
                "it doesn't answer" => format!("the program on port {port} doesn't answer. SDR++ only talks to one program at a time, so another one may be connected to it"),
                _ => format!("something listens on port {port}, but {e}"),
            }),
        }
    }
    Err(trouble)
}

/// Where the program is now. OnAir has a mode only in its General receiver, and not while it decodes something.
fn now(link: &mut Link, program: Program) -> Res<Value> {
    let freq: Option<f64> = link.ask("f", PATIENT)?.parse().ok();
    if freq.is_none() && program == Program::OnAir {
        return Err(HIDDEN.into());
    }
    let mode = link.ask("m", PATIENT)?;
    let mode = mode.split_whitespace().next().filter(|m| *m != "RPRT");
    Ok(json!({"program": program.name(), "freq": freq, "mode": mode}))
}

const HIDDEN: &str = "OnAir doesn't react. It takes no commands while its window is minimized, so leave it open. It can be behind other windows";
const LOCKED: &str = "OnAir doesn't let itself be tuned. Open Server, Data feeds, and take the tick off \u{201c}rigctl: let other computers connect\u{201d}";

/// Which SDR program is running, and what it's tuned to.
pub fn look(ports: &[u16]) -> Value {
    match find(ports) {
        Ok((mut link, program)) => now(&mut link, program).unwrap_or_else(|e| json!({"program": program.name(), "trouble": e})),
        Err(trouble) => json!({"program": null, "trouble": trouble}),
    }
}

/// Tune the program that's running, and start it if it can be started like this. `mode`: one of `MODES`, or nothing for a
/// signal that has no sound. The answer tells where the program is afterwards, which can be somewhere else: SDR++ says yes
/// to everything while its Tuning box isn't ticked.
pub fn tune(ports: &[u16], freq: f64, mode: Option<&str>) -> Res<Value> {
    if !(1e3..=1e11).contains(&freq) {
        return Err("that's not a frequency".into());
    }
    if let Some(m) = mode.filter(|m| !MODES.contains(m)) {
        return Err(format!("unknown mode {m}"));
    }
    let (mut link, program) = find(ports).map_err(|e| e.unwrap_or_else(|| "no SDR program answers".into()))?;
    if !link.order(&format!("F {freq:.0}"))? {
        return Err(match program {
            // open to other computers, it wants a password for changes, but not for questions
            Program::OnAir if now(&mut link, program).is_ok() => LOCKED.into(),
            Program::OnAir => HIDDEN.into(),
            _ => format!("{} refused that frequency", program.name()),
        });
    }
    if let Some(mode) = mode.filter(|_| program != Program::Other) {
        link.order(&format!("M {mode} 0"))?; // 0: with the width that the program thinks fits
    }
    match program {
        Program::Gqrx if link.ask("u DSP", PATIENT)? == "0" => {
            link.order("U DSP 1")?;
        }
        Program::SdrPlusPlus => link.say("\\start")?, // no answer to this one
        _ => {}
    }
    now(&mut link, program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calwizard::lock;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// What a stand-in for one of the programs knows, and what it was told.
    #[derive(Default)]
    struct Desk {
        freq: String,
        mode: String,
        running: bool,
        /// OnAir decodes something, or SDR++'s Tuning box isn't ticked.
        stubborn: bool,
        /// OnAir's window is minimized.
        hidden: bool,
        /// OnAir is open to other computers.
        locked: bool,
        told: Vec<String>,
    }

    fn onair(d: &mut Desk, w: &[&str]) -> String {
        match w {
            ["_" | "u", ..] | ["\\start"] => "RPRT -4\n".into(),
            ["v"] => "VFOA\n".into(),
            ["F", _] | ["M", _, _] if d.hidden || d.locked => "RPRT -1\n".into(),
            ["f" | "m"] if d.hidden => "RPRT -11\n".into(),
            ["f"] => format!("{}\n", d.freq),
            ["F", f] => { d.freq = f.to_string(); "RPRT 0\n".into() }
            ["m"] | ["M", _, _] if d.stubborn => "RPRT -11\n".into(),
            ["m"] => format!("{}\n0\n", d.mode),
            ["M", m, _] => { d.mode = m.to_string(); "RPRT 0\n".into() }
            _ => "RPRT -1\n".into(),
        }
    }

    fn sdr_plus_plus(d: &mut Desk, w: &[&str]) -> String {
        match w {
            ["f"] => format!("{}\n", d.freq),
            ["F", f] => { if !d.stubborn { d.freq = f.to_string(); } "RPRT 0\n".into() }
            ["m"] => format!("{}\n12500\n", d.mode),
            ["M", m, n] if n.bytes().all(|c| c.is_ascii_digit()) => { if !d.stubborn { d.mode = m.to_string(); } "RPRT 0\n".into() }
            ["\\start"] => { d.running = true; String::new() }
            _ => "RPRT 1\n".into(),
        }
    }

    fn gqrx(d: &mut Desk, w: &[&str]) -> String {
        match w {
            ["_"] => "Gqrx 2.17.7\n".into(),
            ["f"] => format!("{}\n", d.freq),
            ["F", f] => { d.freq = f.to_string(); "RPRT 0\n".into() }
            ["m"] => format!("{}\n10000\n", d.mode),
            ["M", m, ..] => { d.mode = m.to_string(); "RPRT 0\n".into() }
            ["u", "DSP"] => format!("{}\n", u8::from(d.running)),
            ["U", "DSP", on] => { d.running = *on == "1"; "RPRT 0\n".into() }
            _ => "RPRT 1\n".into(),
        }
    }

    fn sdrangel(d: &mut Desk, w: &[&str]) -> String {
        match w {
            ["f"] => format!("{}\n", d.freq),
            ["F", f] => { d.freq = f.to_string(); "RPRT 0\n".into() }
            ["m"] => format!("{} 12500\n", d.mode),
            _ => "RPRT -4\nRPRT -4\n".into(),
        }
    }

    fn rigctld(d: &mut Desk, w: &[&str]) -> String {
        match w {
            ["_"] => "None\n".into(),
            ["v"] => "VFOA\n".into(),
            ["F", f] => { d.freq = f.to_string(); "RPRT 0\n".into() }
            _ => "RPRT -4\n".into(),
        }
    }

    /// One client after the other, as in SDR++.
    fn start(answer: fn(&mut Desk, &[&str]) -> String, desk: Desk) -> (u16, Arc<Mutex<Desk>>) {
        let (door, desk) = (TcpListener::bind("127.0.0.1:0").unwrap(), Arc::new(Mutex::new(desk)));
        let (port, inside) = (door.local_addr().unwrap().port(), desk.clone());
        std::thread::spawn(move || {
            for client in door.incoming() {
                let mut out = client.unwrap();
                let mut lines = BufReader::new(out.try_clone().unwrap());
                let mut line = String::new();
                while lines.read_line(&mut line).unwrap_or(0) > 0 {
                    let text = line.trim_end_matches('\n');
                    assert!(!text.contains('\r') && !text.starts_with('T'), "{text:?}");
                    let mut d = lock(&inside);
                    d.told.push(text.into());
                    let reply = answer(&mut d, &text.split(' ').collect::<Vec<_>>());
                    if out.write_all(reply.as_bytes()).is_err() {
                        break;
                    }
                    line.clear();
                }
            }
        });
        (port, desk)
    }

    fn desk(freq: &str, mode: &str) -> Desk {
        Desk { freq: freq.into(), mode: mode.into(), ..Desk::default() }
    }

    fn nobody() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn each_program_is_recognized_tuned_and_started() {
        for (answer, name, orders) in [
            (onair as fn(&mut Desk, &[&str]) -> String, "OnAir", vec!["_", "v", "F 100100000", "M WFM 0", "f", "m"]),
            (sdr_plus_plus, "SDR++", vec!["_", "F 100100000", "M WFM 0", "\\start", "f", "m"]),
            (gqrx, "Gqrx", vec!["_", "F 100100000", "M WFM 0", "u DSP", "U DSP 1", "f", "m"]),
        ] {
            let (port, desk) = start(answer, desk("88000000", "AM"));
            let ports = [nobody(), port];
            assert_eq!(look(&ports), json!({"program": name, "freq": 88e6, "mode": "AM"}));
            lock(&desk).told.clear();
            assert_eq!(tune(&ports, 100.1e6, Some("WFM")).unwrap(), json!({"program": name, "freq": 100.1e6, "mode": "WFM"}));
            assert_eq!(lock(&desk).told, orders, "{name}");
            // a signal without sound: the program keeps its mode, for example a decoder's
            lock(&desk).told.clear();
            assert_eq!(tune(&ports, 906.875e6, None).unwrap()["freq"], 906.875e6);
            assert!(!lock(&desk).told.iter().any(|t| t.starts_with('M') || t.starts_with("U ")), "{name}");
        }
    }

    #[test]
    fn what_a_program_did_not_do_shows() {
        // a decoder is running in OnAir: it has no mode, but it can be tuned
        let (port, _) = start(onair, Desk { stubborn: true, ..desk("1", "") });
        assert_eq!(tune(&[port], 906.875e6, Some("FM")).unwrap(), json!({"program": "OnAir", "freq": 906.875e6, "mode": null}));
        // SDR++ says yes and stays where it is
        let (port, _) = start(sdr_plus_plus, Desk { stubborn: true, ..desk("88000000", "WFM") });
        assert_eq!(tune(&[port], 100.1e6, Some("FM")).unwrap(), json!({"program": "SDR++", "freq": 88e6, "mode": "WFM"}));
        // OnAir's window is minimized
        let (port, _) = start(onair, Desk { hidden: true, ..desk("1", "FM") });
        assert_eq!(tune(&[port], 100.1e6, Some("FM")).unwrap_err(), HIDDEN);
        assert_eq!(look(&[port]), json!({"program": "OnAir", "trouble": HIDDEN}));
        let (port, _) = start(onair, Desk { locked: true, ..desk("1", "FM") });
        assert_eq!(tune(&[port], 100.1e6, Some("FM")).unwrap_err(), LOCKED);
        // SDRangel: only the frequency
        let (port, d) = start(sdrangel, desk("88000000", "AM"));
        assert_eq!(tune(&[port], 100.1e6, Some("WFM")).unwrap(), json!({"program": "Your SDR program", "freq": 100.1e6, "mode": "AM"}));
        assert_eq!(lock(&d).told, ["_", "v", "F 100100000", "f", "m"]);
    }

    #[test]
    fn a_real_radio_is_left_alone() {
        let (radio, d) = start(rigctld, desk("14074000", "USB"));
        assert!(tune(&[radio], 100.1e6, Some("FM")).unwrap_err().contains("real radio"));
        assert_eq!(lock(&d).told, ["_"]);
        // but it doesn't keep EasyATE from finding a program on the other port
        let (port, _) = start(gqrx, desk("88000000", "WFM"));
        assert_eq!(look(&[radio, port])["program"], "Gqrx");
    }

    #[test]
    fn nobody_there_or_no_answer() {
        assert_eq!(look(&[nobody()]), json!({"program": null, "trouble": null}));
        assert_eq!(tune(&[nobody()], 1e8, None).unwrap_err(), "no SDR program answers");
        // SDR++ with another client: the call goes through, but nobody talks
        let (port, _) = start(sdr_plus_plus, desk("88000000", "WFM"));
        let mut other = Link::open(port).unwrap();
        assert_eq!(other.ask("f", QUICK).unwrap(), "88000000");
        let t = Instant::now();
        assert!(tune(&[port], 1e8, None).unwrap_err().contains("one program at a time"));
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        drop(other);
        assert_eq!(look(&[port])["program"], "SDR++");
    }

    #[test]
    fn nonsense_goes_nowhere() {
        let (port, d) = start(gqrx, desk("88000000", "WFM"));
        for f in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            assert!(tune(&[port], f, None).is_err(), "{f}");
        }
        assert!(tune(&[port], 1e8, Some("FM 0\nT 1")).is_err());
        assert!(lock(&d).told.is_empty());
    }
}
