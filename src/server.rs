//! Local web server: serves the page and the JSON API it uses.
use crate::calwizard::{lock, CalJob};
use crate::console::{Console, Source};
use crate::explore::Explorer;
use crate::guard::{self, Seen};
use crate::prologix::Res;
use crate::r3361::{eeprom_report, settle_time, Look, Val, EEPROM_BASE, EEPROM_SIZE, R3361};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response};

/// The page, compiled into the program.
const PAGE: [(&str, &str, &str); 10] = [
    ("/", "text/html", include_str!("../web/index.html")),
    ("/window", "text/html", include_str!("../web/window.html")),
    ("/style.css", "text/css", include_str!("../web/style.css")),
    ("/core.js", "text/javascript", include_str!("../web/core.js")),
    ("/plot.js", "text/javascript", include_str!("../web/plot.js")),
    ("/terminal.js", "text/javascript", include_str!("../web/terminal.js")),
    ("/explore.js", "text/javascript", include_str!("../web/explore.js")),
    ("/learn.js", "text/javascript", include_str!("../web/learn.js")),
    ("/wizard.js", "text/javascript", include_str!("../web/wizard.js")),
    ("/app.js", "text/javascript", include_str!("../web/app.js")),
];
const BUSY: &str = "A calibration step is running. The live picture pauses so that it doesn't disturb the analyzer.";

type Reply = Response<std::io::Cursor<Vec<u8>>>;

pub struct App {
    pub sa: Arc<Mutex<R3361>>,
    pub cal: Arc<CalJob>,
    backups: PathBuf,
    /// Give the front panel back after every request.
    auto_local: AtomicBool,
    /// Progress of the EEPROM backup. Also held while starting a backup or a calibration step,
    /// so the two can't start at the same time.
    eeprom: Mutex<Map<String, Value>>,
    console: Arc<Console>,
    guard: Mutex<GuardState>,
    explorer: Mutex<Explorer>,
    /// When a page last asked for a single setting because someone is using the analyzer's own keys.
    glanced: Mutex<Option<Instant>>,
    /// The last answer of each kind and when it was ready, for `share`.
    answers: Mutex<HashMap<String, (Instant, Value)>>,
}

/// Input overload guard: on by default at every start.
struct GuardState {
    on: bool,
    /// Set while a transmitter is connected: keeps more attenuation switched in.
    tx: bool,
    /// Stays until acknowledged.
    alarm: Option<Value>,
    /// Since when every look at the screen showed a signal that's too strong.
    strong_since: Option<Instant>,
}

impl GuardState {
    fn floor(&self) -> f64 {
        match (self.tx, self.on) {
            (true, _) => guard::TX_FLOOR,
            (_, true) => guard::FLOOR,
            _ => 0.0,
        }
    }

    fn json(&self) -> Value {
        json!({"on": self.on, "tx": self.tx, "floor": self.floor(), "alarm": self.alarm})
    }
}

impl App {
    pub fn new(sa: R3361, backups: PathBuf) -> Arc<Self> {
        let console = sa.console.clone();
        let sa = Arc::new(Mutex::new(sa));
        Arc::new(Self {
            console,
            guard: Mutex::new(GuardState { on: true, tx: false, alarm: None, strong_since: None }),
            explorer: Mutex::default(),
            glanced: Mutex::default(),
            answers: Mutex::default(),
            cal: CalJob::new(sa.clone()),
            sa,
            backups,
            auto_local: AtomicBool::new(true),
            eeprom: Mutex::new(obj(json!({"state": "idle"}))),
        })
    }

    pub fn serve(self: &Arc<Self>, http: tiny_http::Server) {
        for req in http.incoming_requests() {
            let app = self.clone();
            std::thread::spawn(move || app.handle(req));
        }
    }

    fn handle(self: &Arc<Self>, mut req: Request) {
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let reply = match req.method() {
            Method::Get => self.get(path, query),
            Method::Post if from_other_site(&req) => json_reply(json!({"error": "request from another website refused"}), 403),
            Method::Post => {
                let mut body = String::new();
                let read = req.as_reader().take(1 << 20).read_to_string(&mut body);
                let body = if body.trim().is_empty() { "{}" } else { &body };
                match (read, serde_json::from_str(body)) {
                    (Ok(_), Ok(data)) => self.post(path, &data),
                    _ => json_reply(json!({"error": "bad json"}), 400),
                }
            }
            _ => not_found(),
        };
        let _ = req.respond(reply); // fails only if the browser went away
    }

    fn get(&self, path: &str, query: &str) -> Reply {
        match path {
            // the analyzer locks its keys while it's being talked to, so every open page has to wait
            "/api/settings" | "/api/trace" if lock(&self.glanced).is_some_and(|t| t.elapsed() < Duration::from_secs(2)) => {
                json_reply(json!({"busy": "Paused: the analyzer's own keys are being used."}), 200)
            }
            "/api/settings" => self.share("settings", |_| Duration::ZERO, |sa| {
                self.hold_attenuator(sa)?;
                let mut m = obj(json!({"version": env!("CARGO_PKG_VERSION"), "addr": sa.addr(), "port": sa.port_name(),
                                       "auto_local": self.auto_local.load(Ordering::Relaxed)}));
                m.extend(sa.settings()?.to_json());
                m.insert("guard".into(), lock(&self.guard).json());
                m.insert("explore".into(), lock(&self.explorer).json());
                Ok(m.into())
            }),
            "/api/trace" => {
                let which = query.split('&').find_map(|kv| kv.strip_prefix("which=")).unwrap_or("A");
                self.share(which, R3361::patience, |sa| {
                    let look = sa.look(which)?;
                    self.watch(sa, &look)?;
                    let (sc, counts) = (look.scale, look.counts);
                    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    Ok(json!({"start": sc.start, "stop": sc.stop, "ref": sc.reference, "dbdiv": sc.dbdiv,
                              "ndiv": sc.ndiv, "unit": sc.unit, "levels": sc.levels(&counts), "counts": counts, "t": t, "fresh": look.fresh, "sweep": sa.sweep,
                              "guard": lock(&self.guard).json()}))
                })
            }
            // for while someone uses the analyzer's own keys: one setting, with as little traffic as possible
            "/api/glance" => {
                let name = query.strip_prefix("name=").unwrap_or("");
                *lock(&self.glanced) = Some(Instant::now());
                self.with_analyzer(Source::Poll, |sa| {
                    if name == "att" {
                        self.hold_attenuator(sa)?;
                    }
                    Ok(json!({name: sa.glance(name)?}))
                })
            }
            "/api/console" => {
                let arg = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(k)).and_then(|v| v.parse::<u64>().ok());
                json_reply(self.console.since(arg("since=").unwrap_or(0), arg("all=") == Some(1)), 200)
            }
            "/api/eeprom" => json_reply(lock(&self.eeprom).clone().into(), 200),
            "/api/cal" => {
                let mut m = self.cal.status();
                m.insert("backups".into(), self.list_backups().into());
                m.insert("eeprom_running".into(), json!(lock(&self.eeprom)["state"] == "running"));
                json_reply(m.into(), 200)
            }
            _ => match PAGE.iter().find(|p| p.0 == path) {
                Some((_, kind, text)) => Response::from_data(*text)
                    .with_header(header("Content-Type", &format!("{kind}; charset=utf-8")))
                    .with_header(header("Cache-Control", "no-cache")), // so that an update shows at once
                None => path.strip_prefix("/backups/").map_or_else(not_found, |n| self.backup_file(n)),
            },
        }
    }

    fn post(self: &Arc<Self>, path: &str, data: &Value) -> Reply {
        *lock(&self.glanced) = None;
        match path {
            "/api/cal/run" => {
                let step = data["step"].as_str().unwrap_or("");
                let eeprom = lock(&self.eeprom);
                let started = if eeprom["state"] == "running" {
                    Err("wait for the EEPROM backup to finish first".into())
                } else if lock(&self.guard).tx && step != "finish" {
                    Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first: calibration lowers the attenuator".into())
                } else {
                    self.cal.run(step)
                };
                match started {
                    Ok(()) => json_reply(json!({"started": step}), 200),
                    Err(e) => json_reply(json!({"error": e}), 409),
                }
            }
            "/api/cal/stop" => {
                self.cal.stop();
                json_reply(json!({}), 200)
            }
            "/api/cal/reset" => {
                self.cal.reset();
                json_reply(json!({}), 200)
            }
            "/api/set" => self.with_analyzer(Source::App, |sa| {
                let (name, v) = (text(data, "name")?, parse_val(&data["value"])?);
                match v {
                    Val::Num(x) if name == "att" => self.allow(&format!("AT{x}DB"))?,
                    Val::Auto if name == "att" => self.allow("AA")?,
                    _ => {}
                }
                sa.set(name, v)?;
                self.hold_attenuator(sa)?;
                Ok(json!({}))
            }),
            "/api/action" => self.with_analyzer(Source::App, |sa| {
                let res = self.action(sa, text(data, "name")?, &data["arg"])?;
                self.hold_attenuator(sa)?;
                Ok(res)
            }),
            "/api/raw" => self.with_analyzer(Source::You, |sa| {
                let t = text(data, "text")?.trim();
                self.allow(t)?;
                let reply = if t.ends_with('?') { Some(sa.ask(t)?) } else { sa.cmd(t).map(|()| None)? };
                self.hold_attenuator(sa)?;
                Ok(json!({"reply": reply}))
            }),
            _ => not_found(),
        }
    }

    /// Read something for the live view. Several open pages share one reading: a request that had to wait
    /// while the same thing was being read gets that answer, so every page is as fast as a single one.
    /// `patience`: how long to wait before reading. Commands don't wait for that.
    fn share(&self, what: &str, patience: impl Fn(&mut R3361) -> Duration, f: impl FnOnce(&mut R3361) -> Res<Value>) -> Reply {
        let asked = Instant::now();
        let ready = || lock(&self.answers).get(what).filter(|(at, _)| *at > asked).map(|(_, v)| v.clone());
        self.run(Source::Poll, ready, patience, |sa| {
            let v = f(sa)?;
            lock(&self.answers).insert(what.into(), (Instant::now(), v.clone()));
            Ok(v)
        })
    }

    /// Run `f` with exclusive use of the analyzer, unless a calibration step has it.
    fn with_analyzer(&self, source: Source, f: impl FnOnce(&mut R3361) -> Res<Value>) -> Reply {
        self.run(source, || None, |_| Duration::ZERO, f)
    }

    /// Like `with_analyzer`, but waits as `share` describes, and leaves the analyzer alone if `ready` has
    /// an answer by then.
    fn run(&self, source: Source, ready: impl Fn() -> Option<Value>, patience: impl Fn(&mut R3361) -> Duration,
           f: impl FnOnce(&mut R3361) -> Res<Value>) -> Reply {
        let mut sa = loop {
            if self.cal.running() {
                return json_reply(json!({"busy": BUSY}), 200);
            }
            let free = self.sa.try_lock();
            if let Some(v) = ready() {
                return json_reply(v, 200);
            }
            let wait = match free {
                Ok(mut sa) => match patience(&mut sa) {
                    Duration::ZERO => break sa,
                    wait => wait,
                },
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) => Duration::from_millis(3),
            };
            sleep(wait.min(Duration::from_millis(20)));
        };
        sa.source = source;
        let out = f(&mut sa).and_then(|v| {
            sa.source = Source::Poll; // returning the panel to local isn't worth showing
            if self.auto_local.load(Ordering::Relaxed) {
                sa.local()?;
            }
            Ok(v)
        });
        drop(sa);
        match out {
            Ok(v) => json_reply(v, 200),
            Err(e) => {
                eprintln!("error: {e}");
                json_reply(json!({"error": e}), 500)
            }
        }
    }

    fn action(self: &Arc<Self>, sa: &mut R3361, name: &str, arg: &Value) -> Res<Value> {
        match name {
            "guard" => {
                let on = arg.as_bool().unwrap_or(true);
                let mut g = lock(&self.guard);
                if !on && g.tx {
                    return Err("end transmitter mode first".into());
                }
                (g.on, g.alarm) = (on, None);
            }
            "guard_ack" => lock(&self.guard).alarm = None,
            "tx_prepare" => return self.tx_prepare(sa, arg),
            "tx_end" => {
                {
                    let mut g = lock(&self.guard);
                    (g.tx, g.alarm) = (false, None);
                }
                sa.set("att", Val::Auto)?;
            }
            "find_level" => return self.find_level(sa),
            "prepare" | "listen" | "sound" | "listen_stop" | "put_back" => {
                if lock(&self.guard).tx {
                    return Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first".into());
                }
                let mut e = lock(&self.explorer);
                return match name {
                    "prepare" => e.prepare(sa, arg),
                    "listen" => e.listen(sa, arg),
                    "sound" => e.sound(sa, arg),
                    "listen_stop" => e.listen_stop(sa),
                    _ => e.put_back(sa),
                };
            }
            "preset" => {
                self.allow("IP")?;
                sa.preset()?;
            }
            "single" => return Ok(json!({"done": sa.single_sweep()?})),
            "continuous" => sa.cmd("FR")?,
            "view" => {
                let n = |k: &str| arg[k].as_f64().map(Val::Num).ok_or(format!("missing {k}"));
                let (center, span) = (n("center")?, n("span")?);
                sa.set("center", center)?;
                sa.set("span", span)?;
            }
            "linear" => sa.cmd("LS")?,
            "tg" => sa.generator_on(arg.as_bool().unwrap_or(false))?,
            "all_auto" => {
                self.allow("AL")?;
                sa.cmd("AL")?;
            }
            "cal_on" => sa.cal_signal(true)?,
            "cal_off" => sa.cal_signal(false)?,
            "detector" => sa.set_detector(arg.as_str().unwrap_or(""))?,
            "local" => sa.local()?,
            "auto_local" => self.auto_local.store(arg.as_bool().unwrap_or(false), Ordering::Relaxed),
            "eeprom_backup" => {
                let mut job = lock(&self.eeprom);
                if self.cal.running() {
                    return Err("wait for the calibration step to finish first".into());
                }
                if job["state"] != "running" {
                    *job = obj(json!({"state": "running", "done": 0, "total": 2 * EEPROM_SIZE}));
                    let app = self.clone();
                    std::thread::spawn(move || app.eeprom_job());
                }
                return Ok(json!({"started": true}));
            }
            _ => return Err(format!("unknown action {name}")),
        }
        Ok(json!({}))
    }

    // --- input overload guard ---
    fn allow(&self, text: &str) -> Res<()> {
        let floor = lock(&self.guard).floor();
        if floor == 0.0 {
            return Ok(());
        }
        guard::refuse(text, floor).map_or(Ok(()), |why| {
            self.console.log(Source::Guard, text, Err(&why), Duration::ZERO);
            Err(why)
        })
    }

    /// Put the attenuator back up if anything (a command, the front panel) took it below the floor.
    fn hold_attenuator(&self, sa: &mut R3361) -> Res<()> {
        let floor = lock(&self.guard).floor();
        sa.source = Source::Poll; // the check itself isn't worth showing
        if floor > 0.0 && sa.num("AT?")? < floor {
            sa.source = Source::Guard;
            sa.set("att", Val::Num(floor))?;
        }
        Ok(())
    }

    /// Look for dangerously strong signals in a trace that was just read.
    fn watch(&self, sa: &mut R3361, look: &Look) -> Res<()> {
        {
            let g = lock(&self.guard);
            if !g.on && !g.tx {
                return Ok(());
            }
        }
        let sc = &look.scale;
        let strong = |s| matches!(s, Seen::OffScreen(_)) || matches!(s, Seen::Peak(p) if p > guard::limit_dbm(0.0) - 5.0);
        let (mut reaction, mut att) = (None, 0.0);
        // these settings only matter when something is strong, so don't ask every time
        if strong(guard::strongest(sc, &look.counts, 0.0)) {
            let rbw = sa.num("RB?")?;
            att = sa.num("AT?")?;
            reaction = guard::react(guard::strongest(sc, &look.counts, rbw), att);
        }
        let strong_for = {
            let mut g = lock(&self.guard);
            g.strong_since = reaction.as_ref().map(|_| g.strong_since.unwrap_or_else(Instant::now));
            g.strong_since.map_or(Duration::ZERO, |t| t.elapsed())
        };
        let Some(r) = reaction else { return Ok(()) };
        // Leftovers of the sweep before a change can look like a strong signal on the new scale, and
        // so can a trace from after a change that was made between reading the scale and the trace.
        // The next look tells. But don't wait forever for someone who keeps turning a knob.
        if (!look.fresh || sa.scale()? != *sc) && strong_for < settle_time(sa.num("SW?")?).max(Duration::from_secs(2)) {
            return Ok(());
        }
        sa.source = Source::Guard;
        if r.att > att {
            sa.set("att", Val::Num(r.att))?;
        }
        let mut g = lock(&self.guard);
        let worse = g.alarm.as_ref().is_none_or(|a| a["danger"] != true || r.danger);
        if worse {
            g.alarm = Some(json!({"danger": r.danger, "text": r.text}));
        }
        Ok(())
    }

    /// Check a transmitter setup; if it's safe and `arg.go` is set, get the analyzer ready for it.
    fn tx_prepare(&self, sa: &mut R3361, arg: &Value) -> Res<Value> {
        let n = |k: &str| arg[k].as_f64().unwrap_or(f64::NAN);
        let p = guard::plan(n("tx_dbm"), n("ext_db"), n("rating_w"))?;
        if !p.ok || arg["go"] != true {
            return Ok(p.json);
        }
        lock(&self.explorer).abandon(sa)?;
        sa.set("att", Val::Num(p.att))?;
        sa.set("ref", Val::Num(p.reference))?;
        sa.set("dbdiv", Val::Num(10.0))?;
        if let Some(f) = arg["freq"].as_f64() {
            sa.set("center", Val::Num(f))?;
            sa.set("span", Val::Num(2e6))?;
        }
        let att = sa.num("AT?")?;
        if att < p.att {
            return Err(format!("the analyzer's attenuator is at {att} dB, not {}. Don't connect the transmitter", p.att));
        }
        let mut g = lock(&self.guard);
        (g.on, g.tx, g.alarm) = (true, true, None);
        Ok(p.json)
    }

    /// Measure a signal that runs off the screen, using full attenuation, then frame it.
    fn find_level(&self, sa: &mut R3361) -> Res<Value> {
        sa.set("att", Val::Num(guard::MAX_ATT))?;
        sa.set("ref", Val::Num(30.0))?;
        sa.set("dbdiv", Val::Num(10.0))?;
        if !sa.single_sweep()? {
            return Err("the sweep did not finish".into());
        }
        let sc = sa.scale()?;
        let counts = sa.trace_counts("A")?;
        let rbw = sa.num("RB?")?;
        sa.cmd("FR")?;
        let Seen::Peak(p) = guard::strongest(&sc, &counts, rbw) else {
            return Err("still off the screen at the highest setting. Disconnect the signal".into());
        };
        let top = ((p + 5.0) / 10.0).ceil() * 10.0;
        sa.set("att", Val::Num((top + 20.0).clamp(guard::TX_FLOOR, guard::MAX_ATT)))?;
        sa.set("ref", Val::Num(top))?;
        lock(&self.guard).alarm = None;
        Ok(json!({"level": p}))
    }

    // --- EEPROM backup ---
    fn eeprom_job(&self) {
        let res = self.backup_eeprom();
        if self.auto_local.load(Ordering::Relaxed) {
            let _ = lock(&self.sa).local();
        }
        let mut job = lock(&self.eeprom);
        match res {
            Ok(rep) => {
                job.insert("state".into(), json!("done"));
                job.insert("report".into(), rep);
            }
            Err(e) => {
                eprintln!("EEPROM backup: {e}");
                job.insert("state".into(), json!("error"));
                job.insert("error".into(), json!(e));
            }
        }
    }

    /// Read the calibration EEPROM twice, compare, and save .bin + .json.
    fn backup_eeprom(&self) -> Res<Value> {
        let progress = |n: usize| {
            lock(&self.eeprom).insert("done".into(), json!(n));
        };
        let a = read_eeprom(&self.sa, progress)?;
        let b = read_eeprom(&self.sa, |n| progress(n + EEPROM_SIZE))?;
        let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        if diff > 0 {
            return Err(format!("two reads differ in {diff} bytes; GPIB link unreliable, nothing saved"));
        }
        let model = lock(&self.sa).model()?;
        let mut rep = eeprom_report(&a);
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let name = format!("eeprom-R{}-{stamp}", rep["model"].as_str().unwrap_or("?"));
        let sha: String = Sha256::digest(&a).iter().map(|b| format!("{b:02x}")).collect();
        rep.extend(obj(json!({"file": format!("{name}.bin"), "sha256": sha, "size": a.len(),
                              "model_reported": model, "time": stamp, "verified_two_reads": true})));
        let rep = Value::Object(rep);
        let save = || {
            fs::create_dir_all(&self.backups)?;
            fs::write(self.backups.join(format!("{name}.bin")), &a)?;
            fs::write(self.backups.join(format!("{name}.json")), format!("{rep:#}"))
        };
        save().map_err(|e| format!("could not save to {}: {e}", self.backups.display()))?;
        Ok(rep)
    }

    fn list_backups(&self) -> Vec<Value> {
        let mut files: Vec<PathBuf> = fs::read_dir(&self.backups).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort_by(|a, b| b.cmp(a));
        let entry = |p: &Path| {
            let r: Value = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
            let ok = r["checksum"]["match"].is_string();
            Some(json!({"file": r["file"].as_str()?, "time": r["time"].as_str()?, "checksum_ok": ok}))
        };
        files.iter().filter(|p| p.file_name().is_some_and(|n| is_backup(&n.to_string_lossy(), &[".json"]))).filter_map(|p| entry(p)).collect()
    }

    fn backup_file(&self, name: &str) -> Reply {
        if !is_backup(name, &[".bin", ".json"]) {
            return not_found();
        }
        match fs::read(self.backups.join(name)) {
            Ok(body) => Response::from_data(body)
                .with_header(header("Content-Type", "application/octet-stream"))
                .with_header(header("Content-Disposition", &format!("attachment; filename=\"{name}\""))),
            Err(_) => not_found(),
        }
    }
}

/// Read the whole EEPROM, letting other requests use the analyzer between blocks.
pub fn read_eeprom(sa: &Mutex<R3361>, progress: impl Fn(usize)) -> Res<Vec<u8>> {
    let mut out = Vec::with_capacity(EEPROM_SIZE);
    while out.len() < EEPROM_SIZE {
        let mut sa = lock(sa);
        sa.source = Source::Eeprom;
        for _ in 0..64 {
            out.extend(sa.read_long(EEPROM_BASE + out.len() as u32)?.to_be_bytes());
        }
        drop(sa);
        progress(out.len());
        sleep(Duration::from_millis(10));
    }
    Ok(out)
}

/// Only plain backup names: no path separators, so a request can't reach other files.
fn is_backup(name: &str, ext: &[&str]) -> bool {
    name.starts_with("eeprom-")
        && ext.iter().any(|e| name.ends_with(e))
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// Browsers name the calling site in `Origin`. Any web page can send requests to localhost, so
/// accept them only from our own page (programs like curl send no Origin).
fn from_other_site(req: &Request) -> bool {
    let get = |k: &'static str| req.headers().iter().find(|h| h.field.equiv(k)).map(|h| h.value.as_str().to_string());
    get("Origin").is_some_and(|o| o.split_once("://").map(|x| x.1) != get("Host").as_deref())
}

fn text<'a>(data: &'a Value, key: &str) -> Res<&'a str> {
    data[key].as_str().ok_or(format!("missing \"{key}\""))
}

fn parse_val(v: &Value) -> Res<Val> {
    match v {
        Value::Number(n) => n.as_f64().map(Val::Num),
        Value::String(s) if s == "auto" => Some(Val::Auto),
        Value::String(s) if s == "full" => Some(Val::Full),
        Value::String(s) => s.trim().parse().ok().map(Val::Num),
        _ => None,
    }
    .ok_or(format!("not a number: {v}"))
}

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k, v).expect("valid header")
}

fn json_reply(v: Value, code: u16) -> Reply {
    Response::from_data(v.to_string()).with_status_code(code).with_header(header("Content-Type", "application/json"))
}

fn not_found() -> Reply {
    Response::from_string("not found").with_status_code(404)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The analyzer's screen: the range it's set to, and the points in the trace, which only change
    /// when a sweep passes.
    #[derive(Default)]
    struct Screen {
        range: (f64, f64),
        trace: Vec<u16>,
        att: f64,
        single: bool,
        sent: Vec<String>,
    }

    struct Sim(Arc<Mutex<Screen>>);

    impl crate::prologix::Bus for Sim {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(Some(crate::r3361::status::SWEEP_DONE)) }
        fn write(&mut self, c: &str) -> Res<()> {
            let mut s = lock(&self.0);
            if let Some(a) = c.strip_prefix("AT").and_then(|a| a.strip_suffix("DB")) {
                s.att = a.parse().unwrap();
            }
            s.single = c == "SI" || s.single && c != "FR";
            s.sent.push(c.into());
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            let s = lock(&self.0);
            Ok(match q {
                "FA?" => s.range.0,
                "FB?" => s.range.1,
                "AT?" => s.att,
                "RB?" => 1e6,
                "SW?" => 0.05,
                "DD?" => 1.0,
                "SPM?" => 3.0,
                "MF?" => 30e6,
                "TM?" if s.single => 5.0,
                _ => 0.0, // reference level 0 dBm, 8 divisions
            }.to_string())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            Ok(lock(&self.0).trace.iter().flat_map(|c| c.to_be_bytes()).collect())
        }
    }

    /// A trace at the noise floor, except for signals that run off the top at these points.
    fn off_the_top(at: &[usize]) -> Vec<u16> {
        (0..701).map(|i| if at.contains(&i) { 415 } else { 20 }).collect()
    }

    fn app(range: (f64, f64), trace: Vec<u16>) -> (Arc<App>, Arc<Mutex<Screen>>) {
        let screen = Arc::new(Mutex::new(Screen { range, trace, att: 10.0, single: false, sent: vec![] }));
        let sa = R3361::new(Box::new(Sim(screen.clone())), 8).unwrap();
        (App::new(sa, PathBuf::new()), screen)
    }

    fn get(app: &App, path: &str, query: &str) -> Value {
        serde_json::from_reader(app.get(path, query).into_reader()).unwrap()
    }

    #[test]
    fn leftovers_of_an_old_sweep_are_no_alarm() {
        // everything from 0 Hz, with the analyzer's own spike at the left edge
        let (app, screen) = app((0.0, 2.6e9), off_the_top(&[0, 1, 2]));
        let look = || get(&app, "/api/trace", "which=A");
        let long_enough = |since: Instant| since.elapsed() + Duration::from_millis(20) >= settle_time(0.05);
        assert_eq!(look()["fresh"], true);

        // zoom in with the analyzer's keys: until a sweep has passed, that spike seems to be at 1.3 GHz
        lock(&screen).range = (1.2975e9, 1.3025e9);
        let t = look();
        assert!(t["fresh"] == false && t["guard"]["alarm"].is_null(), "{t}");
        lock(&screen).trace = off_the_top(&[]);
        let changed = Instant::now();
        let t = look();
        assert!(t["fresh"] == true && t["guard"]["alarm"].is_null(), "{t}");
        assert!(long_enough(changed), "read too early");

        // the same with a command
        app.post("/api/action", &json!({"name": "view", "arg": {"center": 1e9, "span": 1e6}}));
        let changed = Instant::now();
        assert_eq!(look()["fresh"], true);
        assert!(long_enough(changed), "read too early");
        assert_eq!(lock(&screen).att, 10.0);

        // a real signal gets through at once
        lock(&screen).trace = off_the_top(&[350]);
        assert_eq!(look()["guard"]["alarm"]["danger"], false);
        assert_eq!(lock(&screen).att, 30.0);
    }

    #[test]
    fn a_real_signal_gets_through_while_the_view_keeps_changing() {
        let (app, screen) = app((1e9, 1.1e9), off_the_top(&[]));
        get(&app, "/api/trace", "which=A");
        lock(&screen).trace = off_the_top(&[350]);
        let start = Instant::now();
        while lock(&screen).att < 30.0 {
            assert!(start.elapsed() < Duration::from_secs(4), "never noticed");
            lock(&screen).range.0 += 1e5; // someone is turning the knob
            get(&app, "/api/trace", "which=A");
            sleep(Duration::from_millis(100));
        }
        assert!(start.elapsed() >= Duration::from_secs(2));
    }

    #[test]
    fn in_single_sweep_time_brings_no_new_trace() {
        let (app, _) = app((0.0, 1e9), off_the_top(&[]));
        let act = |name: &str, arg: Value| app.post("/api/action", &json!({"name": name, "arg": arg}));
        let fresh = || get(&app, "/api/trace", "which=A")["fresh"] == true;
        act("single", json!(null));
        assert!(fresh());
        act("view", json!({"center": 1e8, "span": 1e6}));
        assert!(!fresh() && !fresh());
        act("continuous", json!(null));
        assert!(fresh());
    }

    #[test]
    fn open_pages_share_one_reading() {
        let (app, screen) = app((0.0, 1e9), off_the_top(&[]));
        get(&app, "/api/trace", "which=A");
        let reads = || lock(&screen).sent.iter().filter(|c| *c == "TBA?").count();
        let before = reads();
        // all of them ask while the analyzer is given time for the next sweep
        std::thread::scope(|s| for _ in 0..5 {
            s.spawn(|| assert!(get(&app, "/api/trace", "which=A")["levels"].is_array()));
        });
        assert_eq!(reads() - before, 1);
    }

    #[test]
    fn the_page_is_complete() {
        let (app, _) = app((0.0, 1e9), vec![]);
        for p in PAGE {
            // everything a file refers to is there
            for name in p.2.split(['"', '\'']).filter(|s| s.starts_with('/') && !s.starts_with("//") && (s.ends_with(".js") || s.ends_with(".css"))) {
                assert!(PAGE.iter().any(|q| q.0 == name), "{} needs {name}", p.0);
            }
            assert_eq!(app.get(p.0, "").status_code(), 200);
        }
        assert_eq!(app.get("/nope.js", "").status_code(), 404);
    }

    #[test]
    fn one_setting_at_a_time() {
        let (app, screen) = app((0.0, 1e9), off_the_top(&[]));
        assert_eq!(get(&app, "/api/glance", "name=dbdiv"), json!({"dbdiv": 5.0}));
        assert_eq!(get(&app, "/api/glance", "name=span_mode"), json!({"span_mode": "zero"}));
        assert_eq!(get(&app, "/api/glance", "name=marker"), json!({"marker": 30e6}));
        assert!(get(&app, "/api/glance", "name=IP")["error"].is_string());
        // the attenuator's floor holds for the analyzer's own keys as well
        lock(&screen).att = 0.0;
        assert_eq!(get(&app, "/api/glance", "name=att"), json!({"att": 10.0}));
        // meanwhile other pages leave the analyzer alone, until this one is done
        let sent = lock(&screen).sent.len();
        assert!(get(&app, "/api/trace", "which=A")["busy"].is_string());
        assert_eq!(lock(&screen).sent.len(), sent);
        app.post("/api/action", &json!({"name": "local"}));
        assert!(get(&app, "/api/trace", "which=A")["levels"].is_array());
    }

    #[test]
    fn backup_names_cannot_escape_the_folder() {
        assert!(is_backup("eeprom-R361A-20261221-194525.bin", &[".bin", ".json"]));
        for bad in ["eeprom-/../../x.bin", "eeprom-..\\x.json", "other.bin", "eeprom-x.exe", "eeprom-%2e%2e/x.bin"] {
            assert!(!is_backup(bad, &[".bin", ".json"]), "{bad}");
        }
    }

    #[test]
    fn values() {
        assert_eq!(parse_val(&json!("auto")).unwrap(), Val::Auto);
        assert_eq!(parse_val(&json!(1e6)).unwrap(), Val::Num(1e6));
        assert_eq!(parse_val(&json!("-10")).unwrap(), Val::Num(-10.0));
        assert!(parse_val(&json!("abc")).is_err());
        assert!(parse_val(&json!(null)).is_err());
    }
}
