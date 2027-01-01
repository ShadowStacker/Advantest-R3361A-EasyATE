//! Local web server: serves the page and the JSON API it uses.
use crate::activity::{Activity, Rules};
use crate::apps::{self, Apps, Away};
use crate::r3361::apps::Set;
use crate::backup::{self, Chips};
use crate::calwizard::{lock, CalJob};
use crate::channels::{self, quietly, Memory};
use crate::console::{Console, Source};
use crate::datalog::{self, Logs, Plan as LogPlan};
use crate::explore::Explorer;
use crate::filter::{self, Bench, Cable};
use crate::guard::{self, Seen};
use crate::health::Health;
use crate::history::{self, History, Line, Lines};
use crate::measure::{Limits, Task};
use crate::noise::Finder;
use crate::prologix::Res;
use crate::r3361::{max_hz, settle_time, Look, Val, APP_OPEN, R3361};
use crate::saved::{Saved, Setup};
use crate::screenshot::{self, Picture};
use crate::sdr;
use crate::store::Records;
use crate::survey::{Plan, Survey};
use crate::transmitter::{self, Known, Part, Radio, Reports};
use crate::watch::Watch;
use crate::node::{self, Node};
use crate::{factory, ghosts, mains, noise};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, ResponseBox, StatusCode};

/// The page, compiled into the program.
const PAGE: [(&str, &str, &str); 45] = [
    ("/", "text/html", include_str!("../web/index.html")),
    ("/window", "text/html", include_str!("../web/window.html")),
    ("/report", "text/html", include_str!("../web/report.html")),
    ("/style.css", "text/css", include_str!("../web/style.css")),
    ("/common.js", "text/javascript", include_str!("../web/common.js")),
    ("/core.js", "text/javascript", include_str!("../web/core.js")),
    ("/plot.js", "text/javascript", include_str!("../web/plot.js")),
    ("/waterfall.js", "text/javascript", include_str!("../web/waterfall.js")),
    ("/terminal.js", "text/javascript", include_str!("../web/terminal.js")),
    ("/panelkeys.js", "text/javascript", include_str!("../web/panelkeys.js")),
    ("/panel.js", "text/javascript", include_str!("../web/panel.js")),
    ("/bandplan.js", "text/javascript", include_str!("../web/bandplan.js")),
    ("/explore.js", "text/javascript", include_str!("../web/explore.js")),
    ("/sdr.js", "text/javascript", include_str!("../web/sdr.js")),
    ("/survey.js", "text/javascript", include_str!("../web/survey.js")),
    ("/checks.js", "text/javascript", include_str!("../web/checks.js")),
    ("/noise.js", "text/javascript", include_str!("../web/noise.js")),
    ("/filter.js", "text/javascript", include_str!("../web/filter.js")),
    ("/limits.js", "text/javascript", include_str!("../web/limits.js")),
    ("/transmitter.js", "text/javascript", include_str!("../web/transmitter.js")),
    ("/txseries.js", "text/javascript", include_str!("../web/txseries.js")),
    ("/report.js", "text/javascript", include_str!("../web/report.js")),
    ("/charts.js", "text/javascript", include_str!("../web/charts.js")),
    ("/series.js", "text/javascript", include_str!("../web/series.js")),
    ("/sheets.js", "text/javascript", include_str!("../web/sheets.js")),
    ("/compare.js", "text/javascript", include_str!("../web/compare.js")),
    ("/pdf.js", "text/javascript", include_str!("../web/pdf.js")),
    ("/watch.js", "text/javascript", include_str!("../web/watch.js")),
    ("/logcurve.js", "text/javascript", include_str!("../web/logcurve.js")),
    ("/datalog.js", "text/javascript", include_str!("../web/datalog.js")),
    ("/logchart.js", "text/javascript", include_str!("../web/logchart.js")),
    ("/logreport.js", "text/javascript", include_str!("../web/logreport.js")),
    ("/saved.js", "text/javascript", include_str!("../web/saved.js")),
    ("/channels.js", "text/javascript", include_str!("../web/channels.js")),
    ("/backup.js", "text/javascript", include_str!("../web/backup.js")),
    ("/screenshot.js", "text/javascript", include_str!("../web/screenshot.js")),
    ("/health.js", "text/javascript", include_str!("../web/health.js")),
    ("/learn.js", "text/javascript", include_str!("../web/learn.js")),
    ("/wizard.js", "text/javascript", include_str!("../web/wizard.js")),
    ("/factorytests.js", "text/javascript", include_str!("../web/factorytests.js")),
    ("/factory.js", "text/javascript", include_str!("../web/factory.js")),
    ("/factoryreport.js", "text/javascript", include_str!("../web/factoryreport.js")),
    ("/applist.js", "text/javascript", include_str!("../web/applist.js")),
    ("/apps.js", "text/javascript", include_str!("../web/apps.js")),
    ("/app.js", "text/javascript", include_str!("../web/app.js")),
];
/// The apps on the analyzer's screen, for the Apps tab: a large picture and a small one of each.
macro_rules! pictures { ($($name:literal)*) => { [$((concat!("/apps/", $name, ".png"), include_bytes!(concat!("../web/apps/", $name, ".png")) as &[u8]), (concat!("/apps/", $name, "-small.png"), include_bytes!(concat!("../web/apps/", $name, "-small.png")) as &[u8])),*] } }
const APP_PICTURES: [(&str, &[u8]); 30] = pictures!("maze" "fall" "hop" "bursts" "logger" "tuner" "heat" "invaders" "lander" "breakout" "snake" "blocks" "asteroids" "fox" "shooter");
/// What the front panel may ask for to show which softkeys are chosen. None of these changes anything (`SM?` would).
const STATES: [&str; 33] = ["AA", "AL", "AS", "BA", "CA", "CC", "CL", "CN", "CP", "CR", "DC", "DL", "DM", "DV", "FC", "FO", "FX", "LL", "MN", "MPA", "NI", "PU", "QP", "RO", "SG", "SPM", "SWM", "TA", "TB", "TG", "TM", "UN", "VA"];
const BUSY: &str = "A calibration step is running. The live picture pauses so that it doesn't disturb the analyzer.";
const SURVEYING: &str = "A survey is running. The live picture comes back when it's done.";
const CHECKING: &str = "A measurement is running. The live picture comes back when it's done.";
const PRINTING: &str = "The analyzer is sending its screen. The live picture comes back when it's done.";
const WATCHING: &str = "The band watch is running. Stop it before you change the settings.";
const LOGGING: &str = "The data log is running. Stop it before you change the settings.";
const LOADING: &str = "The apps are being loaded. The live picture comes back when that's done.";
const THERE: &str = "An app is open on the analyzer. The live picture comes back when you leave it: softkey 6, Quit.";
const AWAY: &str = "The analyzer is yours: its apps end as soon as EasyATE says anything to it. The live picture comes back with a click in the Apps tab.";
const TESTING: &str = "The data log is looking at the analyzer's test signal. Your signal comes back in a few seconds.";
/// Results of `activity` that are kept, so that only the new lines have to be read.
const ACTIVITIES: usize = 3;

/// JSON with its status code.
type Answer = (Value, u16);

/// A measurement that has the analyzer to itself.
enum Job {
    Ghosts,
    Mains,
    /// Which gadget, whether it's on or off, and the range.
    Noise(u64, usize, Option<(f64, f64)>),
    /// The filter check: first the cables alone, then a part between them, which gets this name.
    Cable,
    Filter(String),
    /// The transmitter check, with what someone has told about the radio, and what to measure after that.
    Transmitter(Radio, Value, Series),
    /// Only that, or how wide its signal is while someone talks. Both belong to the file of a check, which knows the frequency and the level.
    More(Radio, String, Known, Series),
    Talk(Radio, String, (f64, f64)),
    /// Get ready for a band watch, and start it.
    Watch(Value),
    /// A picture of its screen, as lines or as dots.
    Screen(bool),
    Factory(Tests),
}

/// Which of the factory's tests to do.
struct Tests {
    /// The file that these belong to. If there's none yet, the ones with the test signal come first.
    file: Option<String>,
    /// The ones for which nothing may be connected.
    nothing: bool,
    /// Whether the analyzer has warmed up, if that's known.
    warm: Option<bool>,
}

/// What the transmitter check does besides the check itself, and the node if that's a radio that sends by itself.
struct Series {
    node: Option<Node>,
    parts: Vec<Part>,
}

impl Job {
    fn node(&mut self) -> Option<&mut Node> {
        if let Self::Transmitter(.., s) | Self::More(.., s) = self { s.node.as_mut() } else { None }
    }
}

/// Where files go.
pub struct Folders {
    pub backups: PathBuf,
    pub factory: PathBuf,
    pub filters: PathBuf,
    pub health: PathBuf,
    pub logs: PathBuf,
    pub recordings: PathBuf,
    pub settings: PathBuf,
    pub surveys: PathBuf,
    pub transmitters: PathBuf,
}

pub struct App {
    pub sa: Arc<Mutex<R3361>>,
    pub cal: Arc<CalJob>,
    health: Arc<Health>,
    /// The adapter's port. A node is on another one.
    port: String,
    pub survey: Survey,
    /// The ghost test, the noise finder, the mains test, the filter check, the start of a band watch and a picture of the
    /// analyzer's screen: one of them at a time. And what they found.
    pub check: Task,
    finder: Mutex<Finder>,
    bench: Mutex<Bench>,
    reports: Mutex<Reports>,
    factory: Mutex<Records>,
    ghosts: Mutex<Value>,
    mains: Mutex<Value>,
    /// Whether that picture consists of lines, and what the analyzer has sent of it so far.
    screenshot: Mutex<(bool, Vec<u8>)>,
    backups: PathBuf,
    /// Also held while starting a backup, a calibration step or a measurement, so that no two of them can start
    /// at the same time.
    backup: Mutex<backup::Job>,
    apps: Mutex<Apps>,
    model: String,
    /// Give the front panel back after every request.
    auto_local: AtomicBool,
    console: Arc<Console>,
    guard: Mutex<GuardState>,
    explorer: Mutex<Explorer>,
    history: Mutex<History>,
    logs: Mutex<Logs>,
    /// The data log is looking at the analyzer's test signal.
    testing: AtomicBool,
    /// What went wrong last, and whether something did more than once in a row.
    trouble: Mutex<Option<(String, bool)>>,
    /// What was on the air, for the recordings that were asked for last. The name is empty for the waterfall's memory.
    activities: Mutex<Vec<(String, Activity)>>,
    /// The settings that the band watch or the data log began with, and whether Turbo was on.
    watching: Mutex<Option<(Setup, bool)>>,
    saved: Mutex<Saved>,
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
    /// What takes something off between the transmitter and INPUT, in dB, as someone has told.
    ext: f64,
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
        json!({"on": self.on, "tx": self.tx, "ext": if self.tx { self.ext } else { 0.0 }, "floor": self.floor(), "alarm": self.alarm})
    }
}

impl App {
    pub fn new(sa: R3361, model: String, folders: Folders) -> Arc<Self> {
        let (console, port) = (sa.console.clone(), sa.port_name());
        let sa = Arc::new(Mutex::new(sa));
        let health = Arc::new(Health::new(folders.health));
        Arc::new(Self {
            console,
            port,
            guard: Mutex::new(GuardState { on: true, tx: false, ext: 0.0, alarm: None, strong_since: None }),
            explorer: Mutex::default(),
            history: Mutex::new(History::new(folders.recordings, model.clone())),
            logs: Mutex::new(Logs::new(folders.logs, model.clone())),
            testing: AtomicBool::new(false),
            trouble: Mutex::default(),
            activities: Mutex::default(),
            watching: Mutex::default(),
            saved: Mutex::new(Saved::new(folders.settings)),
            survey: Survey::new(folders.surveys),
            check: Task::default(),
            finder: Mutex::default(),
            bench: Mutex::new(Bench::new(folders.filters)),
            reports: Mutex::new(Reports::new(folders.transmitters)),
            factory: Mutex::new(factory::files(folders.factory)),
            ghosts: Mutex::default(),
            mains: Mutex::default(),
            screenshot: Mutex::default(),
            model,
            glanced: Mutex::default(),
            answers: Mutex::default(),
            cal: CalJob::new(sa.clone(), health.clone()),
            health,
            sa,
            backups: folders.backups,
            backup: Mutex::default(),
            apps: Mutex::default(),
            auto_local: AtomicBool::new(true),
        })
    }

    /// The program ends: stop any calibration step or measurement, and free the front panel. A survey still puts the settings
    /// back, and saves what it has. So does a band watch. And the analyzer goes on with its own program.
    pub fn leave(&self) {
        if lock(&self.apps).away.is_some() {
            let _ = self.back_from_apps();
        }
        lock(&self.apps).stop = true;
        if let Err(e) = lock(&self.logs).stop() {
            eprintln!("error: {e}");
        }
        self.cal.stop();
        self.survey.stop();
        self.check.stop();
        if self.check.running() && self.check.is("screen") {
            println!("One moment, the analyzer is still sending its screen…");
        }
        let end = Instant::now() + Duration::from_secs(if self.survey.running() || self.check.running() || self.testing.load(Ordering::Relaxed) { 17 } else { 3 });
        while Instant::now() < end {
            if let Ok(mut sa) = self.sa.try_lock() {
                if self.end_recording() {
                    let _ = lock(&self.explorer).put_back(&mut sa);
                }
                let _ = sa.turbo_off();
                let _ = sa.local();
                return;
            }
            sleep(Duration::from_millis(5));
        }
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
            Method::Post if from_other_site(&req) => json_reply((json!({"error": "request from another website refused"}), 403)),
            Method::Post => {
                let mut body = String::new();
                let read = req.as_reader().take(1 << 20).read_to_string(&mut body);
                let body = if body.trim().is_empty() { "{}" } else { &body };
                match (read, serde_json::from_str(body)) {
                    (Ok(_), Ok(data)) => self.post(path, &data),
                    _ => json_reply((json!({"error": "bad json"}), 400)),
                }
            }
            _ => not_found(),
        };
        let _ = req.respond(reply); // fails only if the browser went away
    }

    fn get(&self, path: &str, query: &str) -> ResponseBox {
        let arg = |name: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|kv| kv.0 == name)).map(|kv| kv.1);
        let num = |name: &str| arg(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
        match path {
            "/api/settings" => json_reply(self.share("settings", |_| Duration::ZERO, |sa| {
                self.hold_attenuator(sa)?;
                let mut m = obj(json!({"version": env!("CARGO_PKG_VERSION"), "addr": sa.addr(), "port": sa.port_name(), "delay_ms": sa.delay(),
                                       "auto_local": self.auto_local.load(Ordering::Relaxed)}));
                let mut s = sa.settings_lately()?;
                if let Some(w) = lock(&self.history).watch() {
                    (s.start, s.stop) = w.real((s.start, s.stop)); // as in the trace
                }
                m.extend(s.to_json());
                m.insert("guard".into(), lock(&self.guard).json());
                m.insert("explore".into(), lock(&self.explorer).json());
                m.insert("turbo".into(), sa.turbo());
                Ok(m.into())
            })),
            "/api/trace" => json_reply(self.trace(arg("which").unwrap_or("A"))),
            // for the front panel: the text on the analyzer's screen, its markers, and `ask`ed settings
            "/api/screen" => {
                let ask = states(arg("ask").unwrap_or(""));
                json_reply(self.share(&format!("screen {}", ask.join(",")), |_| Duration::ZERO, |sa| sa.screen(&ask)))
            }
            // rows of the waterfall, from memory or from a recording
            "/api/waterfall" => {
                let n = num("rows").clamp(0.0, 4000.0) as usize;
                let unit = arg("unit").map(decode).unwrap_or_default();
                match self.with_lines(arg("rec"), |lines| history::picture(lines, num("from"), num("step").max(1.0), n, &unit, now())) {
                    Ok(b) => Response::from_data(b).with_header(header("Content-Type", "application/octet-stream")).boxed(),
                    Err(e) => json_reply((json!({"error": e}), 404)),
                }
            }
            // what one of its rows shows, as a trace, and when the next lines before and after it are. With `f`,
            // only the line that has the strongest signal there
            "/api/line" => {
                let (from, step) = (num("from"), num("step").max(1.0));
                let line = self.with_lines(arg("rec"), |lines| {
                    let one = if arg("f").is_some() { history::strongest(lines, from, step, num("f"), num("reach"))? } else { None };
                    let from = one.as_ref().map_or(from, |l| l.t);
                    let row = if one.is_some() { one } else { history::rows(lines, from, step, 1)?.remove(0) };
                    let mut res = row.as_ref().map_or(json!({}), Line::json);
                    res["prev"] = json!(history::around(lines, from)?[0]);
                    res["next"] = json!(history::around(lines, row.map_or(from, |l| l.t + 0.5))?[1]);
                    Ok(res)
                });
                json_reply(line.map_or_else(|e| (json!({"error": e}), 404), |v| (v, 200)))
            }
            // what was on the air in a recording, or in what the waterfall has
            "/api/activity" => {
                let given = |name: &str| arg(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
                json_reply(self.activity(arg("rec"), given).map_or_else(|e| (json!({"error": e}), 404), |v| (v, 200)))
            }
            "/api/logs" => json_reply((datalog::list(&self.logs), 200)),
            // how the data log is getting on, for a page that doesn't ask for traces
            "/api/logging" => json_reply((json!({"log": lock(&self.logs).status()}), 200)),
            // a part of a data log for its chart, or with `picture` what the screen looked like then
            "/api/log" => {
                let name = arg("name").map(decode).unwrap_or_default();
                let given = |name: &str| arg(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
                let res = given("picture").map_or_else(
                    || datalog::view(&self.logs, &name, given("from"), given("to"), num("columns") as usize),
                    |t| datalog::picture(&self.logs, &name, t));
                json_reply(res.map_or_else(|e| (json!({"error": e}), 404), |v| (v, 200)))
            }
            "/api/recordings" => json_reply((lock(&self.history).list(), 200)),
            "/api/recording" => json_reply((lock(&self.history).status(), 200)),
            "/api/saved" => json_reply((lock(&self.saved).list(), 200)),
            "/api/channels" => json_reply(self.with_analyzer(Source::App, |sa| Memory::read(sa)?.list(sa))),
            "/api/surveys" => json_reply((self.survey.list(), 200)),
            // how far the survey is, and with `from` its levels from that point on
            "/api/survey" => json_reply((self.survey.progress(arg("from").map(|_| num("from") as usize)), 200)),
            // how far the ghost test, the noise finder, the mains test, the filter check, the start of a band watch or a picture of
            // the analyzer's screen is, and what they found
            "/api/check" => json_reply((self.check.json(), 200)),
            "/api/filters" => json_reply((lock(&self.bench).json(), 200)),
            "/api/transmitters" => json_reply((lock(&self.reports).json(), 200)),
            "/api/factory" => json_reply((lock(&self.factory).json(factory::shorten), 200)),
            "/api/apps" => {
                self.look_for_app();
                json_reply((lock(&self.apps).json(), 200))
            }
            // the USB ports that a LoRa node could be on
            "/api/nodes" => json_reply((json!({"list": node::ports(&self.port).into_iter().map(|(port, what)| json!({"port": port, "what": what})).collect::<Vec<_>>()}), 200)),
            // which SDR program is running on this computer, and what it's tuned to
            "/api/sdr" => json_reply((sdr::look(&sdr::PORTS), 200)),
            "/screenshot.svg" => {
                let (lines, sent) = &*lock(&self.screenshot);
                Response::from_data(Picture::read(*lines, sent).svg(arg("look") == Some("paper")))
                    .with_header(header("Content-Type", "image/svg+xml")).with_header(header("Cache-Control", "no-store")).boxed()
            }
            "/api/ghosts" => json_reply((Some(lock(&self.ghosts).clone()).filter(|g| !g.is_null()).unwrap_or(json!({})), 200)),
            "/api/noise" if arg("id").is_some() => {
                json_reply(lock(&self.finder).traces(num("id") as u64).map_or_else(|e| (json!({"error": e}), 404), |v| (v, 200)))
            }
            "/api/noise" => json_reply((json!({"tests": lock(&self.finder).json(), "mains": *lock(&self.mains)}), 200)),
            // for while someone uses the analyzer's own keys: one setting, with as little traffic as possible
            "/api/glance" => {
                let name = arg("name").unwrap_or("");
                *lock(&self.glanced) = Some(Instant::now());
                json_reply(self.with_analyzer(Source::Poll, |sa| {
                    if name == "att" {
                        self.hold_attenuator(sa)?;
                    }
                    Ok(json!({name: sa.glance(name)?}))
                }))
            }
            "/api/console" => json_reply((self.console.since(num("since") as u64, num("all") == 1.0), 200)),
            _ if path.starts_with("/apps/") => match APP_PICTURES.iter().find(|(name, _)| *name == path) {
                Some((_, data)) => Response::from_data(*data).with_header(header("Content-Type", "image/png")).with_header(header("Cache-Control", "max-age=3600")).boxed(),
                None => not_found(),
            },
            "/api/backup" => {
                let mut all = lock(&self.backup).json();
                all["folder"] = json!(self.backups.display().to_string());
                all["list"] = Chips::ALL.map(|c| (c.name().to_string(), backup::list(&self.backups, c).into())).into_iter().collect::<Map<_, _>>().into();
                json_reply((all, 200))
            }
            "/api/health" => {
                let (looked, _) = self.with_analyzer(Source::Poll, |sa| self.health.look(sa).map(|()| json!({})));
                let mut all = self.health.json();
                all["trouble"] = [&looked["busy"], &looked["error"]].into_iter().find(|t| t.is_string()).cloned().into();
                json_reply((all, 200))
            }
            "/api/cal" => {
                let mut m = self.cal.status();
                m.insert("backups".into(), backup::list(&self.backups, Chips::Eeprom).into());
                let job = lock(&self.backup).json();
                m.insert("backing_up".into(), if job["running"] == true { job["chips"].clone() } else { Value::Null });
                json_reply((m.into(), 200))
            }
            _ => match PAGE.iter().find(|p| p.0 == path) {
                Some((_, kind, text)) => Response::from_data(*text)
                    .with_header(header("Content-Type", &format!("{kind}; charset=utf-8")))
                    .with_header(header("Cache-Control", "no-cache")).boxed(), // so that an update shows at once
                None => {
                    let backup = path.strip_prefix("/backups/").filter(|n| backup::is_one(n, &[".bin", ".json"])).map(|n| self.backups.join(n));
                    let named = |folder: &str| path.strip_prefix(folder).map(decode);
                    if let Some((name, table)) = named("/logs/").zip(arg("table")) {
                        return send_table(&self.logs, &name, table).unwrap_or_else(not_found);
                    }
                    let file = backup.or_else(|| lock(&self.history).path(&named("/recordings/")?).ok())
                        .or_else(|| lock(&self.logs).store.either(&named("/logs/")?))
                        .or_else(|| lock(&self.saved).path(&named("/settings/")?).ok()).or_else(|| self.survey.store.path(&named("/surveys/")?).ok())
                        .or_else(|| lock(&self.bench).store.path(&named("/filters/")?).ok())
                        .or_else(|| lock(&self.reports).files.store.either(&named("/transmitters/")?))
                        .or_else(|| lock(&self.factory).store.either(&named("/factory-tests/")?));
                    file.and_then(|f| send(&f)).unwrap_or_else(not_found)
                }
            },
        }
    }

    /// The live trace. It also goes into the history.
    fn trace(&self, which: &str) -> Answer {
        self.share(which, |sa| sa.patience(which), |sa| {
            if !lock(&self.backup).running() {
                sa.turbo_again(); // it rests during measurements
            }
            // someone may open an app at the analyzer. During a data log or a band watch, that's more important, and ends the app
            sa.steps_aside = lock(&self.logs).running().is_none() && lock(&self.history).watch().is_none();
            let look = sa.look(which);
            sa.steps_aside = false;
            if look.as_ref().is_err_and(|e| e == APP_OPEN) {
                lock(&self.apps).away = Some(Away::There(Instant::now()));
                return Ok(json!({"busy": THERE, "apps": true}));
            }
            let mut look = look?;
            sa.apps_after_power()?;
            lock(&self.apps).started(sa.starts);
            self.hold_attenuator(sa)?; // someone may have turned it down at the analyzer, or pressed PRESET
            self.watch(sa, &look)?;
            let t = now();
            if let Some(w) = lock(&self.history).watch() {
                look.scale = w.correct(look.scale);
            }
            // in zero span, there's nothing to draw a line of
            if which == "A" && look.fresh && look.whole && look.scale.stop > look.scale.start {
                let line = Line { t, scale: look.scale.clone(), details: sa.details()?, counts: look.counts.clone() };
                // The same picture again is still the same sweep: the analyzer stands still. But if the noise is
                // below the bottom line, two sweeps can look the same, and only the analyzer knows.
                let again = lock(&self.history).repeats(&line);
                if !again || look.done || line.quiet() && sa.sweeps()? {
                    let mut logs = lock(&self.logs);
                    if logs.running().is_some() {
                        logs.push(t, &line.scale, &line.details, &look.levels(), look.number);
                    }
                    drop(logs);
                    lock(&self.history).push(line);
                }
            }
            let mut turbo = sa.turbo();
            if which != "A" {
                turbo["fast"] = json!(false); // the other trace comes the normal way
            }
            let (levels, sc) = (look.levels(), look.scale);
            Ok(json!({"start": sc.start, "stop": sc.stop, "ref": sc.reference, "dbdiv": sc.dbdiv,
                      "ndiv": sc.ndiv, "unit": sc.unit, "levels": levels, "counts": look.counts, "t": t, "fresh": look.fresh, "sweep": sa.sweep,
                      "turbo": turbo, "guard": lock(&self.guard).json(), "rec": lock(&self.history).status(), "log": lock(&self.logs).status(), "starts": sa.starts}))
        })
    }

    /// The traces of a recording, or else the last ones: from memory, or from the running recording if
    /// that has more.
    fn with_lines<T>(&self, rec: Option<&str>, f: impl FnOnce(&mut dyn Lines) -> Res<T>) -> Res<T> {
        let mut h = lock(&self.history);
        match rec.map(decode).filter(|r| !r.is_empty()).or_else(|| h.longer().map(String::from)) {
            Some(name) => {
                let mut tape = h.open(&name)?;
                drop(h);
                f(&mut tape)
            }
            None => f(&mut h.ring),
        }
    }

    fn recordings(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let name = text(data, "name");
        let history = || lock(&self.history);
        let forget = |name: &str| lock(&self.activities).retain(|a| a.0 != name);
        let mut res = json!({});
        match text(data, "do")? {
            "start" => self.record(None)?,
            "stop" => self.stop_recording()?,
            "save" => res = json!({"name": history().save()?}),
            "rename" => {
                let name = name?;
                res = json!({"name": history().rename(name, text(data, "to")?)?});
                forget(name);
            }
            "delete" => {
                let name = name?;
                history().delete(name)?;
                forget(name);
            }
            "pause" => {
                let mut h = history();
                h.paused = h.watch().is_none(); // a band watch goes on without a picture
            }
            "run" => history().paused = false,
            other => return Err(format!("unknown request {other}")),
        }
        res["rec"] = history().status();
        Ok(res)
    }

    /// Start a recording, or with `watch` a band watch. That ends another recording.
    fn record(self: &Arc<Self>, watch: Option<Watch>) -> Res<()> {
        let mut h = lock(&self.history);
        if watch.is_some() {
            h.stop();
            h.paused = false;
        }
        if h.recording().is_none() {
            h.start(now(), watch)?;
            let (app, name) = (self.clone(), h.recording().map(String::from));
            std::thread::spawn(move || app.feed(|| {
                let h = lock(&app.history);
                (h.recording() == name.as_deref(), h.paused)
            }));
        }
        Ok(())
    }

    /// End it, and tell whether it's a band watch with settings of its own.
    fn end_recording(&self) -> bool {
        let mut h = lock(&self.history);
        let own = h.watch().is_some_and(|w| w.own);
        h.stop();
        own
    }

    /// If it's a band watch, the analyzer gets the settings from before it.
    fn stop_recording(&self) -> Res<()> {
        if self.end_recording() {
            let (answer, code) = self.with_analyzer(Source::App, |sa| lock(&self.explorer).put_back(sa));
            if code != 200 {
                return Err(format!("the watch is saved, but the settings from before didn't come back: {}", answer["error"].as_str().unwrap_or("no answer")));
            }
        }
        Ok(())
    }

    fn log(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let name = text(data, "name");
        let logs = || lock(&self.logs);
        Ok(match text(data, "do")? {
            "start" => return self.start_log(data),
            "stop" => {
                logs().stop()?;
                json!({})
            }
            // without `note`, it's a new one, and without a text, that one is gone
            "note" => json!({"note": logs().note(name?, data["note"].as_u64().map(|n| n as u32), data["t"].as_f64().unwrap_or_else(now), data["text"].as_str().unwrap_or(""))?}),
            "change" => {
                logs().change(name?, data["to"].as_object().ok_or("missing \"to\"")?)?;
                json!({})
            }
            "rename" => json!({"name": logs().rename(name?, text(data, "to")?)?}),
            "pdf" => json!({"pdf": logs().store.keep_pdf(name?, text(data, "data")?)?}),
            "delete" => {
                logs().delete(name?)?;
                json!({})
            }
            other => return Err(format!("unknown request {other}")),
        })
    }

    /// Start a data log of what the analyzer shows. It keeps its settings, but it has to sweep by itself, and with a live trace.
    fn start_log(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let plan = LogPlan::from_json(data)?;
        let (answer, _) = self.with_analyzer(Source::App, |sa| {
            let backup = lock(&self.backup); // so that nothing else begins meanwhile
            if let Some(what) = self.at_work(&backup) {
                return Err(format!("{what} first"));
            }
            let s = sa.settings()?;
            if s.span <= 0.0 || s.span_mode == "log" {
                return Err("the data log needs a normal span. View, Full span gets you there".into());
            }
            sa.free_run()?;
            if sa.ask("TA?")? != "00" {
                sa.cmd("AW")?;
            }
            *lock(&self.watching) = Some((Setup::read(sa)?, sa.turbo()["on"] == true));
            let (scale, details) = (sa.scale()?, sa.details()?);
            Ok(json!({"name": lock(&self.logs).start(data["name"].as_str().unwrap_or(""), plan, now(), &scale, &details)?}))
        });
        let Some(name) = answer["name"].as_str().map(String::from) else {
            return Err([&answer["error"], &answer["busy"]].into_iter().find_map(Value::as_str).unwrap_or("no answer").into());
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let goes_on = || lock(&app.logs).running() == Some(&name);
            app.feed(|| {
                if goes_on() && lock(&app.logs).check_due() {
                    app.look_at_test_signal(&goes_on);
                }
                (goes_on(), false)
            });
        });
        Ok(answer)
    }

    /// For the data log: how the analyzer shows its own test signal now.
    fn look_at_test_signal(&self, goes_on: &dyn Fn() -> bool) {
        self.testing.store(true, Ordering::Relaxed);
        let from = now();
        let mut sa = lock(&self.sa);
        sa.source = Source::Check;
        let (floor, mut left) = (lock(&self.guard).floor(), None);
        let limits = Limits { floor, judge: &|_, _| None, cancelled: &|| !goes_on() };
        let seen = datalog::test_signal(&mut sa, &limits, &mut left);
        // a log with the settings of this look would be good for nothing
        while let Some(before) = left.take() {
            if !goes_on() {
                self.keep_left(Some(before));
            } else if before.apply(&mut sa, floor, false).is_err() {
                left = Some(before);
                sleep(Duration::from_secs(2));
            }
        }
        sleep(datalog::JUMP);
        let _ = sa.free_keys();
        drop(sa);
        lock(&self.logs).checked(from, now(), seen);
        self.testing.store(false, Ordering::Relaxed);
    }

    /// Which transmissions there were in a recording, or in what the waterfall has, and how busy the channels were. The recording
    /// of a band watch knows its range and what to expect there. For others, `given` has it.
    fn activity(&self, rec: Option<&str>, given: impl Fn(&str) -> Option<f64>) -> Res<Value> {
        let name = rec.map(decode).unwrap_or_default();
        let watch = if name.is_empty() { None } else { lock(&self.history).open(&name)?.watch };
        let number = |key: &str| given(key).ok_or(format!("missing {key}"));
        let (start, stop) = match &watch { Some(w) => w.range, None => (number("start")?, number("stop")?) };
        let rules = Rules {
            start,
            stop,
            margin: given("margin").unwrap_or(10.0).clamp(6.0, 60.0),
            width: watch.as_ref().map_or_else(|| given("width").unwrap_or(0.0), |w| w.width),
            raster: watch.as_ref().map_or_else(|| given("base").zip(given("each")), |w| w.raster),
            bursts: watch.as_ref().map_or_else(|| given("bursts") == Some(1.0), |w| w.bursts),
        };
        let mut all = lock(&self.activities);
        let known = all.iter().position(|(n, a)| *n == name && a.rules == rules);
        let mut a = known.map_or_else(|| Activity::new(rules), |i| all.remove(i).1);
        self.with_lines(rec, |lines| a.follow(lines))?;
        let mut res = a.json(given("log").unwrap_or(200.0) as usize, given("only"));
        res["watch"] = watch.as_ref().map_or(Value::Null, Watch::to_json);
        all.insert(0, (name, a));
        all.truncate(ACTIVITIES);
        Ok(res)
    }

    /// While recording, read traces no matter whether a page does: it may be closed, or slowed down in the
    /// background. Open pages get the same readings, so this doesn't make them slower. `goes_on` tells whether it does, and
    /// whether it's paused.
    fn feed(&self, goes_on: impl Fn() -> (bool, bool)) {
        while let (true, paused) = goes_on() {
            let res = if paused { json!({}) } else { self.trace("A").0 };
            if res["levels"].is_null() {
                sleep(Duration::from_millis(if res["error"].is_null() { 500 } else { 3000 }));
            }
        }
    }

    fn post(self: &Arc<Self>, path: &str, data: &Value) -> ResponseBox {
        let files = |res: Res<Value>| json_reply(res.map_or_else(|e| (json!({"error": e}), 409), |v| (v, 200)));
        match path {
            "/api/recordings" => return files(self.recordings(data)),
            "/api/logs" => return files(self.log(data)),
            "/api/surveys" => return files(self.surveys(data)),
            "/api/check" => return files(self.checks(data)),
            "/api/filters" => return files(self.filters(data)),
            "/api/transmitters" => return files(change_file(&mut lock(&self.reports).files, data)),
            "/api/factory" => return files(change_file(&mut lock(&self.factory), data)),
            "/api/nodes" => return files(self.look_at_node(data)),
            "/api/backup" => return files(self.back_up(data)),
            "/api/apps" => return files(self.use_apps(data)),
            "/api/sdr" => return files(sdr::tune(&sdr::PORTS, data["freq"].as_f64().unwrap_or(0.0), data["mode"].as_str())),
            "/api/health" => return files(text(data, "name").and_then(|name| match text(data, "do")? {
                "note" => self.health.note(name, text(data, "text")?),
                "delete" => self.health.delete(name),
                other => Err(format!("unknown request {other}")),
            }).map(|()| json!({}))),
            _ => {}
        }
        if disturbs(path, data) {
            let (watching, logging) = (lock(&self.history).watch().is_some(), lock(&self.logs).running().is_some());
            // Turbo ends by itself if the analyzer is switched off for a moment. What began with it can have it back
            let back = path == "/api/action" && data["name"] == "turbo" && data["arg"] == true && self.began_with().is_some_and(|b| b.1);
            if (watching || logging) && !back {
                return json_reply((json!({"error": if watching { WATCHING } else { LOGGING }}), 409));
            }
        }
        *lock(&self.glanced) = None;
        json_reply(match path {
            "/api/cal/run" => {
                let step = data["step"].as_str().unwrap_or("");
                let backup = lock(&self.backup);
                let started = if let Some(what) = self.at_work(&backup) {
                    Err(format!("{what} first"))
                } else if lock(&self.guard).tx && step != "finish" {
                    Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first: calibration lowers the attenuator".into())
                } else {
                    self.cal.run(step, data["warm"].as_bool())
                };
                match started {
                    Ok(()) => (json!({"started": step}), 200),
                    Err(e) => (json!({"error": e}), 409),
                }
            }
            "/api/cal/stop" => {
                self.cal.stop();
                (json!({}), 200)
            }
            "/api/cal/reset" => {
                self.cal.reset();
                (json!({}), 200)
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
            // keys of the front panel. With `ask`, the answer is what the screen shows afterwards
            "/api/key" => self.with_analyzer(Source::Panel, |sa| {
                let keys = text(data, "keys")?.trim();
                self.allow(keys)?;
                sa.press(keys)?;
                self.hold_attenuator(sa)?;
                let Some(ask) = data["ask"].as_str() else { return Ok(json!({})) };
                sa.source = Source::Poll;
                sa.screen(&states(ask))
            }),
            "/api/saved" => self.settings(data),
            "/api/channels" => self.with_analyzer(Source::Panel, |sa| self.channel(sa, data)),
            "/api/raw" => self.with_analyzer(Source::You, |sa| {
                let t = text(data, "text")?.trim();
                self.allow(t)?;
                let reply = if has_answer(t) { Some(sa.ask_typed(t)?) } else { sa.cmd(t).map(|()| None)? };
                self.hold_attenuator(sa)?;
                Ok(json!({"reply": reply}))
            }),
            _ => return not_found(),
        })
    }

    /// Read something for the live view. Several open pages share one reading: a request that had to wait
    /// while the same thing was being read gets that answer, so every page is as fast as a single one.
    /// `patience`: how long to wait before reading. Commands don't wait for that.
    fn share(&self, what: &str, patience: impl Fn(&mut R3361) -> Duration, f: impl FnOnce(&mut R3361) -> Res<Value>) -> Answer {
        // the analyzer locks its keys while it's being talked to
        if lock(&self.glanced).is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return (json!({"busy": "Paused: the analyzer's own keys are being used."}), 200);
        }
        let asked = Instant::now();
        let ready = || lock(&self.answers).get(what).filter(|(at, _)| *at > asked).map(|(_, v)| v.clone());
        self.run(Source::Poll, ready, patience, |sa| {
            let v = f(sa)?;
            lock(&self.answers).insert(what.into(), (Instant::now(), v.clone()));
            Ok(v)
        })
    }

    /// Run `f` with exclusive use of the analyzer, unless a calibration step has it.
    fn with_analyzer(&self, source: Source, f: impl FnOnce(&mut R3361) -> Res<Value>) -> Answer {
        self.run(source, || None, |_| Duration::ZERO, f)
    }

    /// Like `with_analyzer`, but waits as `share` describes, and leaves the analyzer alone if `ready` has
    /// an answer by then.
    fn run(&self, source: Source, ready: impl Fn() -> Option<Value>, patience: impl Fn(&mut R3361) -> Duration,
           f: impl FnOnce(&mut R3361) -> Res<Value>) -> Answer {
        self.look_for_app();
        let mut sa = loop {
            if self.cal.running() {
                return (json!({"busy": BUSY}), 200);
            }
            if self.survey.running() {
                return (json!({"busy": SURVEYING, "survey": true}), 200);
            }
            if self.check.running() {
                return (json!({"busy": if self.check.is("screen") { PRINTING } else { CHECKING }, "check": true}), 200);
            }
            if self.testing.load(Ordering::Relaxed) {
                return (json!({"busy": TESTING}), 200);
            }
            {
                let apps = lock(&self.apps);
                if apps.running() || apps.away.is_some() {
                    return (json!({"busy": if apps.running() { LOADING } else if matches!(apps.away, Some(Away::There(_))) { THERE } else { AWAY }, "apps": true}), 200);
                }
            }
            let free = self.sa.try_lock();
            if let Some(v) = ready() {
                return (v, 200);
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
        sa.frees_keys = self.auto_local.load(Ordering::Relaxed);
        sa.least_att = lock(&self.guard).floor();
        let out = f(&mut sa).and_then(|v| {
            sa.source = Source::Poll; // returning the panel to local isn't worth showing
            sa.frees_keys = self.auto_local.load(Ordering::Relaxed); // that may just have changed
            sa.free_keys()?;
            Ok(v)
        });
        drop(sa);
        match out {
            Ok(v) => {
                self.all_right();
                (v, 200)
            }
            Err(e) => {
                self.complain(&e);
                (json!({"error": e}), 500)
            }
        }
    }

    /// If someone has opened an app at the analyzer, notice when it's closed.
    fn look_for_app(&self) {
        if !lock(&self.apps).ask() {
            return;
        }
        if let Ok(mut sa) = self.sa.try_lock() {
            sa.source = Source::Poll;
            let open = sa.app_open();
            let _ = sa.free_keys();
            let away = &mut lock(&self.apps).away;
            if !matches!(open, Ok(true)) && matches!(away, Some(Away::There(_))) {
                *away = None;
            }
        }
    }

    /// Tell in the program's window what's wrong, but only once if it stays the same, and tell when that's over.
    fn complain(&self, e: &str) {
        let short = e.split(" (").next().unwrap_or(e); // the first time, it may have the reason in brackets
        let mut now = lock(&self.trouble);
        match &mut *now {
            Some((what, often)) if what == short => *often = true,
            _ => {
                eprintln!("{} error: {e}", chrono::Local::now().format("%H:%M:%S"));
                *now = Some((short.into(), now.as_ref().is_some_and(|t| t.1)));
            }
        }
    }

    fn all_right(&self) {
        if lock(&self.trouble).take().is_some_and(|(_, often)| often) {
            eprintln!("{} It works again.", chrono::Local::now().format("%H:%M:%S"));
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
                    _ if arg["keep"] == true => e.keep(sa),
                    _ => e.put_back(sa),
                };
            }
            "exact" => return lock(&self.explorer).exact(sa, arg),
            // someone has used the analyzer's own keys, or it was off for a moment
            "watch_again" => {
                let (setup, turbo) = self.began_with().ok_or("no band watch or data log is running")?;
                let floor = lock(&self.guard).floor();
                setup.apply(sa, floor, false)?;
                if turbo && sa.turbo()["on"] == false {
                    sa.turbo_on().map_err(|e| format!("the settings are back, but Turbo isn't: {e}"))?;
                }
            }
            "preset" => {
                self.allow("IP")?;
                let before = Setup::read(sa)?;
                sa.preset()?;
                lock(&self.saved).before = Some((before, arg.clone()));
            }
            "turbo" if arg == true => self.turbo_on(sa)?,
            "turbo" => sa.turbo_off()?,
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
            _ => return Err(format!("unknown action {name}")),
        }
        Ok(json!({}))
    }

    /// What the band watch or the data log that's running began with.
    fn began_with(&self) -> Option<(Setup, bool)> {
        let watching = lock(&self.history).watch().is_some();
        let runs = watching || lock(&self.logs).running().is_some();
        lock(&self.watching).clone().filter(|_| runs)
    }

    /// Only with a copy of the factory's calibration at hand. A program of our own in the analyzer could damage that, at least in theory.
    fn turbo_on(&self, sa: &mut R3361) -> Res<()> {
        if self.began_with().is_some_and(|b| b.1) {
            return sa.turbo_on(); // it had ended by itself, see `post`
        }
        if let Some(what) = self.at_work(&lock(&self.backup)) {
            return Err(format!("{what} first"));
        }
        if !backup::list(&self.backups, Chips::Eeprom).iter().any(|b| b["checksum_ok"] == true) {
            return Err("make a backup of the calibration memory first. It takes a minute, and you need it only once".into());
        }
        sa.turbo_on()
    }

    /// What else needs the analyzer for a while, as something to do.
    fn at_work(&self, backup: &backup::Job) -> Option<&'static str> {
        if backup.running() {
            Some("wait for the backup to finish, or stop it,")
        } else if self.cal.running() {
            Some("wait for the calibration step to finish")
        } else if self.survey.running() {
            Some("wait for the survey to finish, or stop it,")
        } else if self.check.running() {
            Some(if self.check.is("screen") { "wait for the screenshot to finish" } else { "wait for the measurement to finish, or stop it," })
        } else if lock(&self.apps).running() {
            Some("wait until the apps are loaded")
        } else if lock(&self.apps).away.is_some() {
            Some("bring the live picture back, in the Apps tab,")
        } else if lock(&self.history).watch().is_some() {
            Some("stop the band watch")
        } else if lock(&self.logs).running().is_some() {
            Some("stop the data log")
        } else {
            None
        }
    }

    // --- saved settings ---
    /// `page`: what the page has to the present settings, such as its markers. It's saved with them, or kept for "back".
    fn settings(&self, data: &Value) -> Answer {
        let files = |res: Res<Value>| res.map_or_else(|e| (json!({"error": e}), 409), |v| (v, 200));
        let name = || text(data, "name");
        match data["do"].as_str().unwrap_or("") {
            "save" => self.with_analyzer(Source::App, |sa| {
                let setup = Setup::read(sa)?;
                Ok(json!({"name": lock(&self.saved).save(name()?, &setup, &data["page"], now(), data["replace"] == true)?}))
            }),
            what @ ("recall" | "back") => self.with_analyzer(Source::App, |sa| {
                let (setup, page) = if what == "recall" { lock(&self.saved).load(name()?)? } else { lock(&self.saved).before.clone().ok_or("there's nothing to go back to")? };
                let before = Setup::read(sa)?;
                lock(&self.explorer).abandon(sa)?;
                let (floor, tx) = { let g = lock(&self.guard); (g.floor(), g.tx) };
                lock(&self.saved).before = Some((before, data["page"].clone()));
                setup.apply(sa, floor, tx)?;
                self.hold_attenuator(sa)?;
                Ok(json!({"missed": setup.missed(&Setup::read(sa)?), "page": page}))
            }),
            "rename" => files(name().and_then(|n| lock(&self.saved).rename(n, text(data, "to")?)).map(|n| json!({"name": n}))),
            "delete" => files(name().and_then(|n| lock(&self.saved).delete(n)).map(|()| json!({}))),
            other => files(Err(format!("unknown request {other}"))),
        }
    }

    /// The same in the analyzer's own memory, which has ten channels.
    fn channel(&self, sa: &mut R3361, data: &Value) -> Res<Value> {
        sa.turbo_rests()?;
        let n = data["channel"].as_u64().map(|n| n as usize).filter(|n| *n < channels::CHANNELS).ok_or("missing \"channel\"")?;
        let memory = Memory::read(sa)?;
        match text(data, "do")? {
            "recall" => {
                let mut before = quietly(sa, Setup::read)?;
                before.label = Some(memory.label.clone());
                let missed = memory.recall(sa, n, |sa, att| {
                    if let Some(why) = guard::refuse_channel(n, att, lock(&self.guard).floor()) {
                        self.console.log(Source::Guard, &format!("RC {n}"), Err(&why), Duration::ZERO);
                        return Err(why);
                    }
                    lock(&self.explorer).abandon(sa)?;
                    lock(&self.saved).before = Some((before, data["page"].clone()));
                    Ok(())
                })?;
                self.hold_attenuator(sa)?;
                // some channels come with a trace, which then stands still
                Ok(json!({"missed": missed, "still": sa.ask("TA?")?.starts_with('1')}))
            }
            "save" => memory.save(sa, n, data["title"].as_str()),
            "protect" => memory.protect(sa, n, data["on"].as_bool().ok_or("missing \"on\"")?),
            other => Err(format!("unknown request {other}")),
        }
    }

    // --- survey ---
    fn surveys(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let name = text(data, "name");
        Ok(match text(data, "do")? {
            "start" => {
                let n = |k: &str| data[k].as_f64().ok_or(format!("missing \"{k}\""));
                let plan = Plan::new(text(data, "detail")?, n("start")?, n("stop")?, max_hz(&self.model))?;
                let backup = lock(&self.backup);
                if let Some(what) = self.at_work(&backup) {
                    return Err(format!("{what} first"));
                }
                if lock(&self.guard).tx {
                    return Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first: a survey needs the attenuator at 10 dB".into());
                }
                self.survey.begin(plan);
                let app = self.clone();
                std::thread::spawn(move || app.survey_job());
                self.survey.progress(None)
            }
            "stop" => {
                self.survey.stop();
                json!({})
            }
            "rename" => json!({"name": self.survey.store.rename(name?, text(data, "to")?)?}),
            "delete" => {
                self.survey.store.delete(name?)?;
                json!({})
            }
            other => return Err(format!("unknown request {other}")),
        })
    }

    /// Whether a signal is too strong for this much attenuation: how much it needs, and why. It also raises the alarm.
    /// `what`: what has to stop.
    fn judge(&self, what: &str, seen: Seen, att: f64) -> Option<(f64, String)> {
        let mut g = lock(&self.guard);
        let r = guard::react(seen, att).filter(|_| g.on)?;
        g.alarm = Some(json!({"danger": r.danger, "text": r.text}));
        Some((r.att, format!("the {what} was stopped to protect the input. {}", r.text)))
    }

    /// The settings that a measurement couldn't put back.
    fn keep_left(&self, left: Option<Setup>) {
        if let Some(setup) = left {
            lock(&self.saved).before = Some((setup, Value::Null));
        }
    }

    fn survey_job(&self) {
        let mut sa = lock(&self.sa);
        let _ = sa.turbo_rests();
        let _ = lock(&self.explorer).abandon(&mut sa); // it's no use to go on listening
        let floor = lock(&self.guard).floor();
        self.keep_left(self.survey.work(&mut sa, floor, &|seen, att| self.judge("survey", seen, att), &now));
    }

    /// The files of the filter check.
    fn filters(&self, data: &Value) -> Res<Value> {
        let (name, mut bench) = (text(data, "name")?, lock(&self.bench));
        Ok(match text(data, "do")? {
            "rename" => json!({"name": bench.rename(name, text(data, "to")?)?}),
            "delete" => {
                bench.store.delete(name)?;
                json!({})
            }
            other => return Err(format!("unknown request {other}")),
        })
    }

    /// The node on a USB port. That has to be one that we have found, so that a request can't open anything else.
    fn node(&self, port: &str) -> Res<Node> {
        if !node::ports(&self.port).iter().any(|(p, _)| p == port) {
            return Err("the node's USB port isn't there any more. Is it plugged in?".into());
        }
        Node::open(port, lock(&self.reports).files.store.folder.join("node.before"))
    }

    /// What's connected there, and what it's set to?
    fn look_at_node(&self, data: &Value) -> Res<Value> {
        let _backup = lock(&self.backup);
        if self.check.running() {
            return Err("wait for the measurement to finish, or stop it, first".into());
        }
        let mut node = self.node(text(data, "port")?)?;
        node.put_back()?;
        Ok(node.json())
    }

    /// A radio and what to measure, as a request tells it. A node gets ready for that: without rests, and with its lowest power, until the
    /// check has seen what comes out of it. `up_to`: it never gets more than this setting.
    fn series(&self, data: &Value) -> Res<Series> {
        let mut node = data["port"].as_str().map(|p| self.node(p)).transpose()?;
        let parts = Part::all(&data["series"], node.is_some(), max_hz(&self.model))?;
        if let Some(n) = &mut node {
            if let Some(limit) = data["up_to"].as_i64() {
                n.up_to(limit.clamp(-9, 99) as i8);
            }
            n.lowest()?;
            n.without_rests()?;
        }
        Ok(Series { node, parts })
    }

    // --- ghost test, noise finder, mains test, filter and transmitter check, band watch and pictures of the screen ---
    fn checks(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let id = || data["id"].as_u64().ok_or("missing \"id\"");
        let name = data["name"].as_str().unwrap_or("");
        let what = match text(data, "do")? {
            "ghosts" => "ghosts",
            "noise" => "noise",
            "mains" => "mains",
            "cable" => "cable",
            "filter" => "filter",
            "transmitter" => "transmitter",
            "series" => "series",
            "talk" => "talk",
            "watch" => "watch",
            "screen" => "screen",
            "factory" => "factory",
            "stop" => {
                self.check.stop();
                return Ok(json!({}));
            }
            // someone has changed a setting, and the series can go on
            "go" => {
                self.check.go();
                return Ok(json!({}));
            }
            "rename" => {
                lock(&self.finder).rename(id()?, name);
                return Ok(json!({}));
            }
            "forget" => {
                lock(&self.finder).forget(Some(id()?));
                return Ok(json!({}));
            }
            other => return Err(format!("unknown request {other}")),
        };
        let backup = lock(&self.backup);
        if let Some(work) = self.at_work(&backup) {
            return Err(format!("{work} first"));
        }
        // the ghost test works with more attenuation as well, and is of most use for what a transmitter sends
        if !["ghosts", "screen", "transmitter", "series", "talk"].contains(&what) && lock(&self.guard).tx {
            return Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first: weak signals need the attenuator at 10 dB".into());
        }
        let job = match what {
            "ghosts" => Job::Ghosts,
            "mains" => Job::Mains,
            "cable" => Job::Cable,
            "filter" => {
                lock(&self.bench).cable.as_ref().ok_or("measure the cable first")?;
                Job::Filter(name.into())
            }
            "transmitter" => {
                let (series, mut notes) = (self.series(data)?, data["notes"].clone());
                if let Some(n) = &series.node {
                    (notes["node"], notes["set"], notes["packets"], notes["freq"]) = (n.json(), json!(n.limit), json!(true), json!(f64::from(n.own.khz) * 1e3));
                }
                Job::Transmitter(Radio::new(&notes)?.on_usb(series.node.is_some()), notes, series)
            }
            "series" => {
                let file = lock(&self.reports).files.read(name).ok_or("that file can't be read")?;
                let (series, known) = (self.series(data)?, Known::of(&file["result"]).ok_or("that file can't be read")?);
                if series.node.as_ref().is_some_and(|n| (f64::from(n.own.khz) * 1e3 - known.f).abs() > 1e5) {
                    return Err("this node sends on another frequency than it did in the check. Check it again first".into());
                }
                let radio = Radio::new(&file["notes"])?.on_usb(series.node.is_some());
                if radio.air || radio.trial {
                    return Err("that only works with a radio that's connected".into());
                }
                Job::More(radio, name.into(), known, series)
            }
            "talk" => {
                let file = lock(&self.reports).files.read(name).ok_or("that file can't be read")?;
                let place = file["result"]["f"].as_f64().zip(file["result"]["dbm"].as_f64()).ok_or("that file can't be read")?;
                Job::Talk(Radio::new(&file["notes"])?, name.into(), place)
            }
            "watch" => Job::Watch(data.clone()),
            "factory" => {
                let file = data["name"].as_str().map(|n| lock(&self.factory).read(n).map(|_| n.to_string()).ok_or("that file can't be read")).transpose()?;
                Job::Factory(Tests { nothing: file.is_some() || data["nothing"] == true, file, warm: data["warm"].as_bool() })
            }
            "screen" => {
                let lines = data["lines"] == true;
                *lock(&self.screenshot) = (lines, vec![]);
                Job::Screen(lines)
            }
            _ => {
                let mut f = lock(&self.finder);
                let state = data["state"].as_u64().unwrap_or(0) as usize;
                let range = data["start"].as_f64().zip(data["stop"].as_f64());
                let id = if state == 0 && data["id"].is_null() { f.begin(name, range, max_hz(&self.model), now())? } else { id()? };
                Job::Noise(id, state, f.next(id, state)?)
            }
        };
        self.check.begin(what, if let Job::Noise(id, state, _) = job { (id, state) } else { (0, 0) });
        let app = self.clone();
        std::thread::spawn(move || app.check_job(job));
        Ok(self.check.json())
    }

    fn check_job(self: &Arc<Self>, mut job: Job) {
        let mut sa = lock(&self.sa);
        sa.source = Source::Check;
        // a band watch measures how far the frequencies are off, and that depends on how the traces are read later
        if matches!(job, Job::Watch(_)) {
            sa.turbo_again();
        } else {
            let _ = sa.turbo_rests();
        }
        let floor = lock(&self.guard).floor();
        let limits = Limits { floor, judge: &|seen, att| self.judge("measurement", seen, att), cancelled: &|| self.check.cancelled() };
        let mut left = None;
        let about = &mut job;
        let mut measure = || -> Res<Option<()>> {
            // a picture has to show the screen as it is
            if !matches!(about, Job::Screen(_)) {
                let mut e = lock(&self.explorer);
                if e.listening() {
                    e.listen_stop(&mut sa)?;
                }
            }
            let (task, keep) = (&self.check, |place: &Mutex<Value>, v: Option<Value>| v.map(|v| *lock(place) = v));
            Ok(match about {
                Job::Ghosts => keep(&self.ghosts, ghosts::test(&mut sa, &limits, task, &mut left, now())?),
                Job::Mains => keep(&self.mains, mains::test(&mut sa, &limits, task, &mut left, now())?),
                Job::Noise(id, state, range) => noise::measure(&mut sa, &limits, task, &mut left, *range)?.map(|parts| lock(&self.finder).keep(*id, *state, parts)),
                Job::Cable => Cable::measure(&mut sa, &limits, task, &mut left, now())?.map(|c| lock(&self.bench).cable = Some(Arc::new(c))),
                Job::Filter(name) => {
                    let cable = lock(&self.bench).cable.clone().ok_or("measure the cable first")?;
                    let points = filter::measure(&mut sa, &limits, task, &mut left, &cable)?;
                    points.map(|p| lock(&self.bench).save(name, &p, &self.model, now())).transpose()?
                }
                Job::Transmitter(radio, notes, Series { node, parts }) => {
                    let more: f64 = parts.iter().map(|p| p.takes(node.as_ref())).sum();
                    let share = more / (more + transmitter::CHECK);
                    task.part(0.0, 1.0 - share);
                    let Some(r) = transmitter::measure(&mut sa, &limits, task, &mut left, radio, node.as_mut())? else { return Ok(None) };
                    let name = lock(&self.reports).save(notes, &r, &self.model, now())?;
                    let known = Known::of(&r).ok_or("the check has no result")?;
                    let keep = &mut |part: &str, v| lock(&self.reports).more(&name, part, v, now());
                    if parts.is_empty() { Some(()) } else { transmitter::series(&mut sa, &limits, task, &mut left, radio, node.as_mut(), known, parts, share, keep)? }
                }
                Job::More(radio, name, known, Series { node, parts }) => {
                    let keep = &mut |part: &str, v| lock(&self.reports).more(name, part, v, now());
                    transmitter::series(&mut sa, &limits, task, &mut left, radio, node.as_mut(), *known, parts, 1.0, keep)?
                }
                Job::Talk(radio, name, (f, dbm)) => {
                    let result = transmitter::talk(&mut sa, &limits, task, &mut left, radio, *f, *dbm)?;
                    result.map(|r| lock(&self.reports).add(name, r)).transpose()?
                }
                Job::Watch(plan) => {
                    let mut e = lock(&self.explorer);
                    let Some((watch, setup)) = Watch::prepare(&mut sa, &mut e, &limits, task, &mut left, plan)? else { return Ok(None) };
                    *lock(&self.watching) = Some((setup, sa.turbo()["on"] == true));
                    let own = watch.own;
                    if let Err(e2) = self.record(Some(watch)) {
                        if own {
                            e.put_back(&mut sa)?;
                        }
                        return Err(e2);
                    }
                    Some(())
                }
                Job::Factory(tests) => {
                    let _ = self.health.look(&mut sa); // when CAL ALL ran last belongs to the results
                    let takes = factory::takes(tests.file.is_none(), tests.nothing);
                    task.part(0.0, takes[0] / (takes[0] + takes[1]));
                    if tests.file.is_none() {
                        let about = factory::about(&mut sa, self.health.last(), tests.warm)?;
                        let Some(found) = factory::with_signal(&mut sa, &limits, task, &mut left)? else { return Ok(None) };
                        tests.file = Some(factory::save(&mut lock(&self.factory), about, found, now())?);
                    }
                    task.part(takes[0] / (takes[0] + takes[1]), 1.0);
                    let more = if tests.nothing { factory::with_nothing(&mut sa, &limits, task, &mut left)? } else { Some(vec![]) };
                    more.zip(tests.file.as_ref()).map(|(more, name)| factory::add(&mut lock(&self.factory), name, more)).transpose()?
                }
                Job::Screen(lines) => {
                    task.done(0.0);
                    let sent = sa.print_screen(*lines, &mut |sent| {
                        task.done((sent.len() as f64 / screenshot::size(*lines)).min(0.99));
                        let all = &mut lock(&self.screenshot).1;
                        all.extend_from_slice(&sent[all.len()..]);
                    })?;
                    Picture::read(*lines, &sent).check().map(Some)?
                }
            })
        };
        let mut res = catch_unwind(AssertUnwindSafe(&mut measure)).unwrap_or_else(|_| Err("internal error, see the console".into()));
        if let Some(Err(e)) = job.node().map(Node::put_back) {
            let why = match res.err() {
                Some(first) if first != e => format!("{first}. And {e}"),
                _ => e,
            };
            res = Err(format!("{why}. It still has the settings of the measurement, so plug it in again and choose it here once more. Then it gets its own ones back"));
        }
        lock(&self.finder).forget(None);
        self.keep_left(left);
        let _ = sa.local();
        self.check.end(&res);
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
        if floor > 0.0 && sa.attenuation()? < floor {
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
            let rbw;
            (rbw, att) = match &look.details {
                Some(d) => (d.rbw, d.att),
                None => (sa.num("RB?")?, sa.num("AT?")?),
            };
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
        transmitter::set_up(sa, p.att, p.reference, arg["freq"].as_f64())?;
        let mut g = lock(&self.guard);
        (g.on, g.tx, g.ext, g.alarm) = (true, true, n("ext_db").max(0.0), None);
        Ok(p.json)
    }

    /// Measure a signal that runs off the screen, using full attenuation, then frame it.
    fn find_level(&self, sa: &mut R3361) -> Res<Value> {
        sa.set("att", Val::Num(guard::MAX_ATT))?;
        sa.set_unit("dBm")?;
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

    // --- backups ---
    /// The apps for the analyzer's own screen: look for them, load them, take them out, use one, and come back.
    fn use_apps(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let what = match text(data, "do")? {
            "stop" => {
                lock(&self.apps).stop = true;
                return Ok(lock(&self.apps).json());
            }
            "back" => return self.back_from_apps(),
            "look" => "look",
            "load" => "load",
            "remove" => "remove",
            "open" => "open",
            other => return Err(format!("unknown request {other}")),
        };
        let backup = lock(&self.backup);
        if let Some(work) = self.at_work(&backup) {
            return Err(format!("{work} first"));
        }
        let tx = lock(&self.guard).tx;
        if tx && what != "look" {
            return Err("transmitter mode is on. Disconnect the transmitter and end transmitter mode first: nothing protects the input while an app runs".into());
        }
        if what == "open" {
            let app = text(data, "app")?;
            let mut sa = lock(&self.sa);
            sa.source = Source::App;
            sa.turbo_rests()?;
            // it may have been switched off since the last look
            let look = sa.apps_look()?;
            lock(&self.apps).found(&look);
            if !look.inside.has(app) {
                return Err("this app isn't loaded".into());
            }
            if lock(&self.explorer).put_back(&mut sa).is_err() {
                return Err("the settings from before couldn't be put back".into());
            }
            let before = Setup::read(&mut sa)?;
            sa.apps_open(app)?;
            lock(&self.apps).away = Some(Away::Here(Box::new(before)));
            return Ok(lock(&self.apps).json());
        }
        if what == "load" && !backup::list(&self.backups, Chips::Eeprom).iter().any(|b| b["checksum_ok"] == true) {
            return Err("make a backup of the calibration memory first. It takes a minute, and you need it only once".into());
        }
        let want = match (what, data["apps"].as_array()) {
            ("load", Some(names)) if !names.is_empty() => Set::of(names.iter().filter_map(Value::as_str))?,
            ("load", _) => return Err("choose at least one app".into()),
            _ => Set::default(),
        };
        lock(&self.apps).begin(what);
        let (app, replace) = (self.clone(), data["replace"] == true);
        std::thread::spawn(move || {
            let mut sa = lock(&app.sa);
            let work = || -> Res<()> {
                sa.turbo_rests()?;
                let res = if what == "look" { Ok(()) } else { apps::change(&mut sa, &app.apps, &app.backups, want, replace) };
                // also after an error: it tells what can be started now
                let look = sa.apps_look();
                if let Ok(look) = &look {
                    lock(&app.apps).found(look);
                }
                res.and(look.map(|_| ()))
            };
            let res = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err("internal error, see the console".into()));
            if app.auto_local.load(Ordering::Relaxed) {
                let _ = sa.local();
            }
            lock(&app.apps).end(res);
        });
        Ok(lock(&self.apps).json())
    }

    /// The first word to the analyzer ends the app. Some of them have changed the view.
    fn back_from_apps(&self) -> Res<Value> {
        let mut sa = lock(&self.sa);
        let Some(away) = lock(&self.apps).away.clone() else { return Ok(lock(&self.apps).json()) };
        sa.source = Source::App;
        let asked = (0..4).find_map(|_| {
            sleep(Duration::from_millis(300));
            sa.model().ok()
        });
        lock(&self.apps).away = None;
        asked.ok_or("the analyzer doesn't answer. If its screen stands still, press PRESET. If that doesn't help, switch it off and on")?;
        if let Away::Here(before) = away {
            let floor = lock(&self.guard).floor();
            before.apply(&mut sa, floor, false)?;
        }
        sa.local()?;
        Ok(lock(&self.apps).json())
    }

    fn back_up(self: &Arc<Self>, data: &Value) -> Res<Value> {
        let mut job = lock(&self.backup);
        match text(data, "do")? {
            "start" => {
                let chips = Chips::ALL.into_iter().find(|c| data["chips"] == c.name()).ok_or("there are no such chips")?;
                if let Some(what) = self.at_work(&job) {
                    return Err(format!("{what} first"));
                }
                job.begin(chips);
                let app = self.clone();
                std::thread::spawn(move || app.backup_job(chips));
            }
            "stop" => job.stop = true,
            other => return Err(format!("unknown request {other}")),
        }
        Ok(json!({}))
    }

    fn backup_job(&self, chips: Chips) {
        let _ = lock(&self.sa).turbo_rests();
        let step = |done, size| {
            lock(&self.backup).step(done, size)?;
            self.sweep_between();
            Ok(())
        };
        let make = || backup::make(&self.sa, chips, &self.backups, &step);
        let res = catch_unwind(AssertUnwindSafe(make)).unwrap_or_else(|_| Err("internal error, see the console".into()));
        if self.auto_local.load(Ordering::Relaxed) {
            let _ = lock(&self.sa).local();
        }
        lock(&self.backup).end(res);
    }

    /// Between two blocks of a backup, let the analyzer make a sweep for the live picture, if anyone's watching: it can't
    /// while it answers. The picture is read right after that.
    fn sweep_between(&self) {
        if lock(&self.answers).get("A").is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(5)) {
            let sa = lock(&self.sa);
            sleep(Duration::from_secs_f64(sa.sweep.clamp(0.0, 0.25) + 0.05));
        }
        sleep(Duration::from_millis(15));
    }
}

/// Browsers name the calling site in `Origin`. Any web page can send requests to localhost, so
/// accept them only from our own page (programs like curl send no Origin).
fn from_other_site(req: &Request) -> bool {
    let get = |k: &'static str| req.headers().iter().find(|h| h.field.equiv(k)).map(|h| h.value.as_str().to_string());
    get("Origin").is_some_and(|o| o.split_once("://").map(|x| x.1) != get("Host").as_deref())
}

/// Whether a request changes the analyzer's settings, so that a band watch would go wrong.
fn disturbs(path: &str, data: &Value) -> bool {
    let is = |key: &str, list: &[&str]| data[key].as_str().is_some_and(|x| list.contains(&x));
    match path {
        "/api/set" | "/api/key" | "/api/channels" => true,
        "/api/saved" => is("do", &["recall", "back"]),
        "/api/action" => !is("name", &["guard", "guard_ack", "local", "auto_local", "watch_again"]),
        "/api/raw" => data["text"].as_str().is_some_and(|t| !has_answer(t)),
        _ => false,
    }
}

/// Whether the analyzer answers this line: it ends with a question, or with reading its memory.
fn has_answer(line: &str) -> bool {
    let last = line.split_whitespace().last().unwrap_or("");
    last.ends_with('?') || last.get(..3).is_some_and(|w| w.eq_ignore_ascii_case("$RM"))
}

fn states(names: &str) -> Vec<&str> {
    names.split(',').filter(|n| STATES.contains(n)).collect()
}

/// What a page can do with a file of results.
fn change_file(files: &mut Records, data: &Value) -> Res<Value> {
    let name = text(data, "name")?;
    match text(data, "do")? {
        "rename" => return Ok(json!({"name": files.rename(name, text(data, "to")?)?})),
        "pdf" => return Ok(json!({"pdf": files.store.keep_pdf(name, text(data, "data")?)?})),
        "delete" => files.delete(name)?,
        "note" => files.note(name, data["notes"].as_object().ok_or("missing \"notes\"")?)?,
        other => return Err(format!("unknown request {other}")),
    }
    Ok(json!({}))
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

fn json_reply((v, code): Answer) -> ResponseBox {
    Response::from_data(v.to_string()).with_status_code(code).with_header(header("Content-Type", "application/json")).boxed()
}

fn not_found() -> ResponseBox {
    Response::from_string("not found").with_status_code(404).boxed()
}

/// A file for the browser to save. The page's link gives it its name.
fn send(file: &Path) -> Option<ResponseBox> {
    let file = File::open(file).ok()?;
    let len = file.metadata().ok()?.len();
    let headers = vec![header("Content-Type", "application/octet-stream"), header("Content-Disposition", "attachment")];
    // not a byte more than announced, even if it's a recording that's still growing
    Some(Response::new(StatusCode(200), headers, file.take(len), Some(len as usize), None).boxed())
}

/// A data log as a table: `events`, or else its sweeps, one line for every so many ms. It's made on the way.
fn send_table(logs: &Mutex<Logs>, name: &str, table: &str) -> Option<ResponseBox> {
    let headers = vec![header("Content-Type", "text/csv; charset=utf-8"), header("Content-Disposition", "attachment")];
    if table == "events" {
        let text = datalog::events_csv(logs, name).ok()?;
        return Some(Response::new(StatusCode(200), headers, io::Cursor::new(text), None, None).boxed());
    }
    let every = table.parse().ok().filter(|x| (0.0..1e9).contains(x))?;
    Some(Response::new(StatusCode(200), headers, datalog::csv(logs, name, every).ok()?, None, None).boxed())
}

/// Undo what `encodeURIComponent` does to a name.
fn decode(s: &str) -> String {
    let mut parts = s.split('%');
    let mut out = parts.next().unwrap_or("").as_bytes().to_vec();
    for p in parts {
        match p.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(b) => out.extend(std::iter::once(b).chain(p.bytes().skip(2))),
            None => out.extend(p.bytes()),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Time in ms since 1970.
fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| (d.as_secs_f64() * 1e3).round())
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
        sweep: f64,
        single: bool,
        frozen: bool,
        silent: bool, // doesn't tell the text on it
        halts: bool, // in the middle of a picture of it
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
                "SW?" => s.sweep,
                "DD?" => 1.0,
                "SPM?" => 3.0,
                "MF?" => 30e6,
                "TM?" if s.single => 5.0,
                "GPL?" if s.silent => return Ok(String::new()),
                "GPL?" => return Ok(["", "  REF 0.0 dBm             ATT 10 dB    A_write B_blank", "  10dB/"].join("\x03") + &"\x03".repeat(22)),
                "MN?" if s.sent.iter().any(|c| c == "MN") => 1.0,
                "TG?" if s.sent.iter().any(|c| c == "TG") => 1.0,
                "G0?" => return Ok("00350,00020".into()),
                "WN?" if s.sent.iter().any(|c| c == "WN") => 1.0,
                "WTF?" => 28e6,
                "WPF?" => 32e6,
                "WLL?" => -70.0,
                _ => 0.0, // reference level 0 dBm, 8 divisions
            }.to_string())
        }
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            let mut s = lock(&self.0);
            // no two sweeps are the same, except where the noise is below the bottom line
            let changes = !s.frozen;
            if let Some(last) = s.trace.last_mut().filter(|l| changes && **l > 0) {
                *last = 20 + (*last - 19) % 5;
            }
            Ok(s.trace.iter().flat_map(|c| c.to_be_bytes()).collect())
        }
        fn read_all(&mut self, dots: bool, seen: &mut dyn FnMut(&[u8])) -> Res<Vec<u8>> {
            if lock(&self.0).silent {
                return Ok(vec![]);
            }
            if !dots {
                return Ok(b"0000001.3000E+9\n".to_vec()); // it can't draw, and gives its last answer again
            }
            let all = screenshot::tests::print(false, |x, y| y == 100 && x % 100 == 0);
            seen(&all[..all.len() / 2]);
            while lock(&self.0).halts {
                sleep(Duration::from_millis(5));
            }
            seen(&all);
            Ok(all)
        }
    }

    /// A trace at the noise floor, except for signals that run off the top at these points.
    fn off_the_top(at: &[usize]) -> Vec<u16> {
        (0..701).map(|i| if at.contains(&i) { 415 } else { 20 }).collect()
    }

    fn app(range: (f64, f64), trace: Vec<u16>) -> (Arc<App>, Arc<Mutex<Screen>>) {
        app_with_folder(range, trace, PathBuf::new())
    }

    fn app_with_folder(range: (f64, f64), trace: Vec<u16>, recordings: PathBuf) -> (Arc<App>, Arc<Mutex<Screen>>) {
        let screen = Arc::new(Mutex::new(Screen { range, trace, att: 10.0, sweep: 0.05, single: false, frozen: false, silent: false, halts: false, sent: vec![] }));
        let sa = R3361::new(Box::new(Sim(screen.clone())), 8).unwrap();
        let folders = Folders { backups: recordings.join("backups"), factory: recordings.join("factory-tests"), filters: recordings.join("filters"), health: PathBuf::new(), logs: recordings.join("logs"), recordings, settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() };
        (App::new(sa, "R3361A".into(), folders), screen)
    }

    fn get(app: &App, path: &str, query: &str) -> Value {
        serde_json::from_reader(app.get(path, query).into_reader()).unwrap()
    }

    #[test]
    fn every_connection_gets_an_answer() {
        // A browser opens several at once, and keeps them. tiny_http 0.12.0 forgets some of them now and then
        let http = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let at = http.server_addr().to_ip().unwrap();
        let (app, _) = app((88e6, 108e6), off_the_top(&[]));
        std::thread::spawn(move || app.serve(http));
        let mut kept = vec![];
        for _ in 0..20 {
            let mut some: Vec<_> = (0..8).map(|_| std::net::TcpStream::connect(at).unwrap()).collect();
            for c in &mut some {
                std::io::Write::write_all(c, b"GET /style.css HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            }
            for c in &mut some {
                let mut start = [0; 12];
                c.read_exact(&mut start).expect("an answer");
                assert_eq!(&start, b"HTTP/1.1 200");
            }
            // some stay open, so there are always new threads needed
            kept.extend(some.into_iter().take(6));
        }
    }

    #[test]
    fn turbo_needs_a_backup_and_the_right_firmware() {
        let folder = std::env::temp_dir().join(format!("easyate-turbo-{}", std::process::id()));
        let (app, screen) = app_with_folder((88e6, 108e6), off_the_top(&[]), folder.clone());
        let on = || serde_json::from_reader::<_, Value>(app.post("/api/action", &json!({"name": "turbo", "arg": true})).into_reader()).unwrap()["error"].to_string();
        assert!(on().contains("backup"), "{}", on());
        std::fs::create_dir_all(folder.join("backups")).unwrap();
        std::fs::write(folder.join("backups/eeprom-R361A-1.json"), r#"{"file": "eeprom-R361A-1.bin", "time": "1", "checksum": {"match": "sum"}}"#).unwrap();
        assert!(on().contains("firmware"), "{}", on()); // the simulated one has none
        assert_eq!(get(&app, "/api/trace", "which=A")["turbo"], json!({"on": false, "fast": false, "ended": null}));
        assert!(!lock(&screen).sent.iter().any(|s| s.contains('$')));
        std::fs::remove_dir_all(folder).unwrap();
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
    fn a_sweep_of_a_quiet_band_is_a_line_as_well() {
        let (app, screen) = app((9e8, 9.1e8), vec![0; 701]);
        let more = |n: usize| {
            let before = lock(&app.history).ring.len();
            for _ in 0..n { get(&app, "/api/trace", "which=A"); }
            lock(&app.history).ring.len() - before
        };
        let act = |name: &str| app.post("/api/action", &json!({"name": name}));
        assert_eq!(more(3), 3);
        // a single sweep is one line, and then the analyzer stands still
        act("single");
        assert_eq!(more(4), 1);
        act("continuous");
        assert_eq!(more(3), 3);
        // a picture with noise in it that never changes isn't a new sweep
        lock(&screen).trace = off_the_top(&[]);
        assert_eq!(more(2), 2);
        lock(&screen).frozen = true;
        assert!(more(3) <= 1);
    }

    #[test]
    fn every_sweep_is_one_line_of_the_waterfall() {
        let (app, screen) = app((0.0, 1e9), off_the_top(&[]));
        let line = |from: f64, step: f64| get(&app, "/api/line", &format!("from={from}&step={step}"));
        let start = now();
        assert!(line(start, 1e5)["next"].is_null());
        for _ in 0..3 { get(&app, "/api/trace", "which=A"); }
        assert_eq!(lock(&app.history).ring.len(), 3);
        // a slow sweep: the live picture shows its progress, but it's a line only once it's through
        lock(&screen).sweep = 0.8;
        app.post("/api/action", &json!({"name": "view", "arg": {"center": 5e8, "span": 1e6}}));
        while get(&app, "/api/trace", "which=A")["fresh"] == false {}
        let before = (lock(&app.history).ring.len(), Instant::now());
        for _ in 0..6 { get(&app, "/api/trace", "which=A"); }
        let lines = lock(&app.history).ring.len() - before.0;
        assert!(lines >= 2 && lines as f64 <= before.1.elapsed().as_secs_f64() / 0.8, "{lines} lines in {:?}", before.1.elapsed());

        // the page gets what it draws, and the trace behind it
        let all = line(start, 1e5);
        assert_eq!((all["levels"].as_array().unwrap().len(), &all["sweep"], &all["prev"], &all["next"]), (701, &json!(0.8), &Value::Null, &Value::Null));
        let times: Vec<f64> = lock(&app.history).ring.iter().map(|l| l.t).collect();
        assert_eq!(line(start - 1e4, 1.0), json!({"prev": null, "next": times[0]}));
        let second = line(times[1], 1.0);
        assert_eq!((&second["t"], &second["prev"], &second["next"]), (&json!(times[1]), &json!(times[0]), &json!(times[2])));
        let one = get(&app, "/api/line", &format!("from={start}&step={}&f=5e8&reach=1e6", times[2] - start + 1.0));
        assert!(times[..3].contains(&one["t"].as_f64().unwrap()) && one["prev"].as_f64() < one["t"].as_f64());
        let mut b = vec![];
        app.get("/api/waterfall", &format!("from={start}&step=1000&rows=20")).into_reader().read_to_end(&mut b).unwrap();
        assert_eq!(b.len(), 24 + 20 * (32 + 2 * 701));
    }

    #[test]
    fn a_recording_goes_on_without_a_page() {
        let folder = std::env::temp_dir().join(format!("easyate-test-{}-server", std::process::id()));
        let (app, screen) = app_with_folder((0.0, 1e9), off_the_top(&[]), folder.clone());
        let ask = |v: Value| {
            let r = app.post("/api/recordings", &v);
            let code = r.status_code();
            (code, serde_json::from_reader::<_, Value>(r.into_reader()).unwrap())
        };
        let size = || get(&app, "/api/recordings", "")["rec"]["bytes"].as_u64().unwrap();
        let (_, r) = ask(json!({"do": "start"}));
        let name = r["rec"]["name"].as_str().unwrap().to_string();
        sleep(Duration::from_millis(2000));
        let first = size();
        assert!(first > 4000, "{first} bytes");
        // paused, so that the analyzer's own keys work
        ask(json!({"do": "pause"}));
        sleep(Duration::from_millis(300));
        let (then, sent) = (size(), lock(&screen).sent.len());
        sleep(Duration::from_millis(700));
        assert_eq!((size(), lock(&screen).sent.len()), (then, sent));
        ask(json!({"do": "run"}));
        sleep(Duration::from_millis(1200));
        assert!(size() > then);
        assert_eq!(ask(json!({"do": "delete", "name": name})).0, 409);
        assert!(ask(json!({"do": "stop"})).1["rec"]["on"] == false);

        let list = get(&app, "/api/recordings", "");
        assert_eq!((list["list"].as_array().unwrap().len(), &list["list"][0]["name"]), (1, &json!(name)));
        assert_eq!(ask(json!({"do": "rename", "name": name, "to": "Näheres 1%"})).1["name"], "Näheres 1%.easyate");
        let file = "N%C3%A4heres%201%25.easyate";
        assert_eq!(app.get(&format!("/recordings/{file}"), "").status_code(), 200);
        assert!(get(&app, "/api/line", &format!("rec={file}&from=0&step=1e15"))["levels"].is_array());
        for bad in ["..%2Fsecret", "..%2F..%2Fetc%2Fpasswd", "/etc/passwd", ""] {
            assert_eq!(app.get(&format!("/recordings/{bad}"), "").status_code(), 404, "{bad}");
        }
        assert_eq!(app.get("/api/line", "rec=nope&from=0&step=1").status_code(), 404);
        assert_eq!(ask(json!({"do": "delete", "name": "Näheres 1%.easyate"})).0, 200);
        let _ = std::fs::remove_dir_all(folder);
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
        // in the menus, everything has a key of its own, and none is one of those for the fields above the plot
        let mut keys: Vec<&str> = PAGE.iter().filter(|p| p.0.ends_with(".js")).flat_map(|p| p.2.split("[\"").skip(1))
            .filter_map(|entry| entry.split_once("\", \"")?.1.split_once("\", ")).map(|(key, _)| key).filter(|key| key.chars().count() == 1).collect();
        let all = keys.len();
        keys.extend(["C", "S", "R", "B"]);
        keys.sort_unstable();
        keys.dedup();
        assert!(all > 20 && keys.len() == all + 4, "{all} of {keys:?}");
    }

    /// The page's scripts share one scope: a name that two of them declare would keep one of the two from running.
    #[test]
    fn names_are_declared_once() {
        let word = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>();
        let mut seen = std::collections::HashMap::new();
        for (file, _, text) in PAGE.iter().filter(|p| p.0.ends_with(".js")) {
            for line in text.lines() {
                let mut names = vec![];
                if let Some(rest) = line.strip_prefix("async ").unwrap_or(line).strip_prefix("function ") {
                    names.push(word(rest));
                } else if let Some(rest) = ["const ", "let ", "class "].iter().find_map(|w| line.strip_prefix(w)) {
                    // `const a = f(b, c), d = 2;` has two
                    let (mut depth, mut quote, mut next) = (0, None, true);
                    for (i, c) in rest.char_indices() {
                        if next && c.is_alphanumeric() {
                            names.push(word(&rest[i..]));
                            next = false;
                        }
                        match (quote, c) {
                            (Some(q), _) if c == q => quote = None,
                            (Some(_), _) => {}
                            (_, '"' | '\'' | '`') => quote = Some(c),
                            (_, '(' | '[' | '{') => depth += 1,
                            (_, ')' | ']' | '}') => depth -= 1,
                            (_, ',') if depth == 0 => next = true,
                            (_, ';') if depth == 0 => break,
                            _ => {}
                        }
                    }
                }
                for name in names {
                    if let Some(other) = seen.insert(name.clone(), *file) {
                        panic!("{name} is in {other} and in {file}");
                    }
                }
            }
        }
        assert!(seen.len() > 500, "{}", seen.len());
    }

    #[test]
    fn keys_of_the_front_panel() {
        let (app, screen) = app((0.0, 1e9), off_the_top(&[]));
        let post = |what: Value| serde_json::from_reader::<_, Value>(app.post("/api/key", &what).into_reader()).unwrap();
        let press = |keys: &str| post(json!({"keys": keys, "ask": "DM,SM,TM"}));
        let s = get(&app, "/api/screen", "ask=DM");
        assert_eq!((s["text"].as_array().unwrap().len(), &s["text"][2], &s["marks"], &s["line"], &s["state"]), (24, &json!("  10dB/"), &json!([]), &Value::Null, &json!({"DM": "0"})));
        // one missing answer doesn't mean that there will never be one
        for silent in [true, false] {
            lock(&screen).silent = silent;
            assert_eq!(press("CF")["text"].is_null(), silent);
        }
        // the answer to a key is what the screen shows then. SM? would switch manual sweep on, so nobody can ask that
        let s = press("MN");
        assert_eq!((&s["marks"], &s["state"]), (&json!([[350.0, 20.0]]), &json!({"DM": "0", "TM": "0"})));
        assert!(get(&app, "/api/console", "since=0")["entries"].as_array().unwrap().iter().any(|e| e["src"] == "panel" && e["tx"] == "MN"));
        assert_eq!(post(json!({"keys": "CF"})), json!({})); // more keys are on their way, so nobody needs to know yet

        // a search straight after a change waits for the new trace, other keys don't
        press("CF100MZ");
        let t = Instant::now();
        press("MN");
        assert!(t.elapsed() < Duration::from_millis(300));
        press("PS");
        assert!(t.elapsed() > Duration::from_millis(700));

        assert!(press("CF")["window"].is_null());
        assert_eq!(press("WN")["window"], json!([28e6, 32e6, 0.0, -70.0]));

        // nothing goes out that would leave the analyzer waiting for one of its own keys
        let sent = lock(&screen).sent.len();
        for keys in ["RC", "CF RC", "RC5SF1", "SHRC5SF1"] {
            assert!(press(keys)["error"].as_str().unwrap().contains("crash"));
        }
        for text in ["RC", "RC?", "rn?"] {
            let r = app.post("/api/raw", &json!({"text": text}));
            assert!(serde_json::from_reader::<_, Value>(r.into_reader()).unwrap()["error"].as_str().unwrap().contains("crash"), "{text}");
        }
        assert!(press("AT0DB")["error"].as_str().unwrap().contains("protection"));
        lock(&app.guard).tx = true;
        for keys in ["AT DN", "IP", "CO SF6"] {
            assert!(press(keys)["error"].as_str().unwrap().contains("transmitter"), "{keys}");
        }
        assert_eq!(lock(&screen).sent.len(), sent);
    }

    #[test]
    fn the_analyzers_own_channels() {
        let (sa, analyzer) = channels::tests::analyzer();
        let app = App::new(sa, "R3361A".into(), Folders { backups: PathBuf::new(), factory: PathBuf::new(), filters: PathBuf::new(), health: PathBuf::new(), logs: PathBuf::new(), recordings: PathBuf::new(), settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() });
        let post = |path: &str, what: Value| serde_json::from_reader::<_, Value>(app.post(path, &what).into_reader()).unwrap();
        let ask = |what: Value| post("/api/channels", what);
        let sent = || std::mem::take(&mut lock(&analyzer).sent);
        assert_eq!(ask(json!({"do": "save", "channel": 5, "title": "One"}))["title"], "ONE");
        let list = get(&app, "/api/channels", "");
        assert_eq!((&list["channels"][5]["title"], &list["channels"][5]["center"], &list["channels"][6]["saved"]), (&json!("ONE"), &json!(98.1e6), &json!(false)));
        sent();
        // what the input protection wouldn't like stays in the channel
        let recall = json!({"do": "recall", "channel": 5, "page": {"hold": true}});
        lock(&app.guard).tx = true;
        assert!(ask(recall.clone())["error"].as_str().unwrap().contains("transmitter"));
        lock(&app.guard).tx = false;
        assert_eq!(get(&app, "/api/saved", "")["before"], false);
        assert!(sent().is_empty());
        lock(&analyzer).set(433, 100);
        assert_eq!(ask(recall), json!({"missed": [], "still": false}));
        assert_eq!((sent()[0].as_str(), &get(&app, "/api/saved", "")["before"]), ("RC 5 SF1", &json!(true)));
        // the way back, with the title line. The channel had put its own there
        post("/api/saved", json!({"do": "back"}));
        assert!(sent().contains(&"LOF".into()));
        // the way there is seen in the terminal, but not the questions
        let seen = get(&app, "/api/console", "since=0");
        assert_eq!(seen["entries"].as_array().unwrap().iter().filter(|e| e["src"] == "panel").map(|e| e["tx"].as_str().unwrap()).collect::<Vec<_>>(), ["LON/ONE/", "SH RC 5 SF1 CF", "LOF", "RC 5 SF1"]);
        for bad in [json!({"do": "recall"}), json!({"do": "recall", "channel": 10}), json!({"do": "protect", "channel": 5}), json!({"do": "RC", "channel": 5})] {
            assert!(ask(bad)["error"].is_string());
        }
        // where the names are garbage
        let (app, screen) = self::app((0.0, 1e9), off_the_top(&[]));
        let r = app.post("/api/channels", &json!({"do": "save", "channel": 5}));
        assert_eq!((r.status_code().0, lock(&screen).sent.iter().any(|s| s.contains("RC"))), (500, false));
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
        // and also while only the picture runs
        lock(&screen).att = 0.0;
        while lock(&screen).att == 0.0 {
            assert!(get(&app, "/api/trace", "which=A")["levels"].is_array());
            sleep(Duration::from_millis(50));
        }
        assert_eq!(lock(&screen).att, 10.0);
    }

    #[test]
    fn setting_its_level_leaves_the_generator_off() {
        let (app, screen) = app((0.0, 1e9), off_the_top(&[]));
        for sent in ["TGL-20DB TGF", "TGL-20DB"] {
            assert_eq!(app.post("/api/set", &json!({"name": "tg", "value": -20})).status_code().0, 200);
            assert_eq!(lock(&screen).sent.last().unwrap(), sent);
            app.post("/api/action", &json!({"name": "tg", "arg": true}));
        }
    }

    #[test]
    fn questions_and_memory_are_answered() {
        assert!(["CF?", " cf1gz cf? ", "$RMLH0", "CF1GZ $rmwh1A3FE2"].into_iter().all(has_answer));
        assert!(!["", "CF", "CF? SP1MZ", "$", "é", "LON/WHY?/"].into_iter().any(has_answer));
    }

    #[test]
    fn the_apps_tab_knows_every_app() {
        let list = include_str!("../web/applist.js");
        let ids: Vec<&str> = list.split("{ id: \"").skip(1).map(|p| p.split('"').next().unwrap()).collect();
        let all = Set::of(ids.iter().copied()).unwrap();
        assert_eq!((ids.len(), all.names().len()), (15, 15));
        let folder = crate::store::tests::Folder::new("applist");
        let (app, _) = app_with_folder((88e6, 108e6), off_the_top(&[]), folder.0.clone());
        for id in ids {
            for picture in [format!("/apps/{id}.png"), format!("/apps/{id}-small.png")] {
                assert!(APP_PICTURES.iter().any(|(name, data)| *name == picture && data.starts_with(b"\x89PNG")), "{picture}");
            }
            assert!(get(&app, "/api/apps", "")["parts"].get(id).is_some());
        }
    }

    #[test]
    fn while_someone_uses_an_app_nothing_is_said_to_the_analyzer() {
        let folder = crate::store::tests::Folder::new("apps");
        let (app, screen) = app_with_folder((88e6, 108e6), off_the_top(&[]), folder.0.clone());
        let ask = |path: &str, data: Value| serde_json::from_reader::<_, Value>(app.post(path, &data).into_reader()).unwrap();
        assert!(get(&app, "/api/trace", "which=A")["levels"].is_array());
        // an analyzer that has none
        assert!(ask("/api/apps", json!({"do": "open", "app": "tuner"}))["error"].as_str().unwrap().contains("loaded"));
        // after it was switched off, what was found out about it counts no more, and the page hears of it
        assert!(get(&app, "/api/apps", "")["behind"].is_object());
        lock(&app.sa).starts += 1;
        assert_eq!(get(&app, "/api/trace", "which=A")["starts"], 1);
        assert!(get(&app, "/api/apps", "")["behind"].is_null());
        assert!(ask("/api/apps", json!({"do": "load", "apps": ["snake"]}))["error"].as_str().unwrap().contains("backup of the calibration"));
        let before = Setup::read(&mut lock(&app.sa)).unwrap();
        lock(&app.apps).away = Some(Away::Here(Box::new(before)));
        lock(&screen).sent.clear();
        assert_eq!(get(&app, "/api/apps", "")["away"], true);
        for (path, data) in [("/api/set", json!({"name": "ref", "value": -10})), ("/api/action", json!({"name": "peak"})), ("/api/key", json!({"keys": "MK"})), ("/api/raw", json!({"text": "CF?"})),
                             ("/api/check", json!({"do": "ghosts"})), ("/api/backup", json!({"do": "start", "chips": "eeprom"})), ("/api/cal/run", json!({"step": "selfcal"})), ("/api/apps", json!({"do": "load"})),
                             ("/api/surveys", json!({"do": "start", "detail": "quick", "start": 0, "stop": 1e9}))] {
            let r = ask(path, data);
            assert!(r["busy"].is_string() || r["error"].as_str().unwrap().contains("Apps tab"), "{path}: {r}");
        }
        for path in ["/api/trace", "/api/settings"] {
            assert!(get(&app, path, "which=A")["busy"].is_string(), "{path}");
        }
        assert!(lock(&screen).sent.is_empty(), "{:?}", lock(&screen).sent);
        assert_eq!(ask("/api/apps", json!({"do": "back"}))["away"], false);
        assert!(!lock(&screen).sent.is_empty());
        let look = get(&app, "/api/trace", "which=A");
        assert!(look["levels"].is_array(), "{look}");
    }

    #[test]
    fn during_a_backup_the_picture_goes_on_but_nothing_else_starts() {
        let folder = crate::store::tests::Folder::new("backup");
        let (app, _) = app_with_folder((88e6, 108e6), off_the_top(&[]), folder.0.clone());
        let ask = |path: &str, data: Value| {
            let r = app.post(path, &data);
            (r.status_code().0, serde_json::from_reader::<_, Value>(r.into_reader()).unwrap())
        };
        let start = |chips: &str| ask("/api/backup", json!({"do": "start", "chips": chips}));
        let end = || loop {
            let all = get(&app, "/api/backup", "");
            if all["running"] == false {
                return all;
            }
            sleep(Duration::from_millis(10));
        };
        assert_eq!(start("fuse").0, 409);
        assert_eq!(start("eeprom").0, 200);
        for other in [start("firmware"), ask("/api/surveys", json!({"do": "start", "detail": "quick", "start": 0, "stop": 1e9})), ask("/api/cal/run", json!({"step": "selfcal"}))] {
            assert!(other.0 == 409 && other.1["error"].as_str().unwrap().contains("backup"), "{other:?}");
        }
        assert_eq!(get(&app, "/api/cal", "")["backing_up"], "eeprom");
        assert_eq!(ask("/api/raw", json!({"text": "$rmlh181F22"})).1, json!({"reply": "0"}));
        assert!(get(&app, "/api/trace", "which=A")["levels"].is_array());
        let all = end();
        let file = all["report"]["file"].as_str().unwrap();
        assert!(all["trouble"].is_null() && all["report"]["size"] == 16384 && all["list"]["eeprom"][0]["file"] == file, "{all}");
        assert_eq!(app.get(&format!("/backups/{file}"), "").status_code(), 200);

        // this analyzer says 0 for everything, and that's no firmware
        assert_eq!(start("firmware").0, 200);
        assert!(end()["trouble"].as_str().unwrap().contains("firmware"));
        start("eeprom");
        ask("/api/backup", json!({"do": "stop"}));
        let all = end();
        assert!(all["trouble"].as_str().unwrap().contains("stopped") && all["list"]["eeprom"].as_array().unwrap().len() == 1 && all["list"]["firmware"] == json!([]), "{all}");
    }

    #[test]
    fn names_in_addresses() {
        assert_eq!(decode("Night%20915%20MHz.easyate"), "Night 915 MHz.easyate");
        assert_eq!(decode("%C3%A4%"), "ä");
        assert_eq!(decode("50%zz%é"), "50zzé");
    }

    #[test]
    fn values() {
        assert_eq!(parse_val(&json!("auto")).unwrap(), Val::Auto);
        assert_eq!(parse_val(&json!(1e6)).unwrap(), Val::Num(1e6));
        assert_eq!(parse_val(&json!("-10")).unwrap(), Val::Num(-10.0));
        assert!(parse_val(&json!("abc")).is_err());
        assert!(parse_val(&json!(null)).is_err());
    }

    #[test]
    fn measurements_have_the_analyzer_to_themselves() {
        // one signal, and a gadget's noise around it as long as that is on
        let on = Arc::new(AtomicBool::new(true));
        let gadget = on.clone();
        let (sa, air) = crate::measure::tests::analyzer(10.0, move |a| {
            let noise = if gadget.load(Ordering::Relaxed) { -70.0 } else { -90.0 };
            (0..crate::r3361::POINTS).map(|i| (-40.0 - a.filter(a.of("CF") + crate::measure::tests::Air::share(i) * a.of("SP"), 1e9)).max(noise + (i % 3) as f64)).collect()
        });
        let app = App::new(sa, "R3361A".into(), Folders { backups: PathBuf::new(), factory: PathBuf::new(), filters: PathBuf::new(), health: PathBuf::new(), logs: PathBuf::new(), recordings: PathBuf::new(), settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() });
        let post = |v: Value| -> Value { serde_json::from_reader(app.post("/api/check", &v).into_reader()).unwrap() };
        let finish = || {
            while app.check.running() {
                sleep(Duration::from_millis(5));
            }
            assert_eq!(get(&app, "/api/check", "")["trouble"], Value::Null);
        };
        let refused = |v: Value, why: &str| assert!(post(v.clone())["error"].as_str().is_some_and(|e| e.contains(why)), "{v}");
        refused(json!({"do": "nonsense"}), "unknown");
        refused(json!({"do": "noise", "state": 1}), "missing");
        refused(json!({"do": "noise", "state": 1, "id": 7}), "isn't there");

        // while a transmitter is connected, only the ghost test is possible, and it keeps the attenuator up
        lock(&app.guard).tx = true;
        refused(json!({"do": "noise"}), "transmitter");
        refused(json!({"do": "mains"}), "transmitter");
        assert_eq!(post(json!({"do": "ghosts"}))["state"], "running");
        assert_eq!(get(&app, "/api/trace", "which=A")["check"], true);
        refused(json!({"do": "ghosts"}), "first");
        finish();
        let g = get(&app, "/api/ghosts", "");
        assert_eq!((g["signals"][0]["kind"].as_str(), g["att"].as_f64()), (Some("real"), Some(30.0)));
        assert!(!lock(&air).sent.iter().any(|l| l.starts_with("AT10") || l.starts_with("AT20")));
        lock(&app.guard).tx = false;

        // a gadget: on and off
        let id = post(json!({"do": "noise", "name": "Lamp", "start": 999e6, "stop": 1001e6}))["id"].clone();
        finish();
        on.store(false, Ordering::Relaxed);
        assert_eq!(post(json!({"do": "noise", "state": 1, "id": id}))["id"], id);
        finish();
        let n = get(&app, "/api/noise", "");
        assert_eq!((n["tests"][0]["name"].as_str(), n["tests"][0]["have"].as_u64()), (Some("Lamp"), Some(2)));
        assert!(n["tests"][0]["changes"][0]["by"].as_f64().unwrap() > 15.0, "{n}");
        assert_eq!(get(&app, "/api/noise", &format!("id={id}"))["parts"][0]["off"].as_array().unwrap().len(), 701);
        post(json!({"do": "rename", "id": id, "name": "Desk lamp"}));
        assert_eq!(get(&app, "/api/noise", "")["tests"][0]["name"], "Desk lamp");
        post(json!({"do": "forget", "id": id}));
        assert_eq!(get(&app, "/api/noise", "")["tests"], json!([]));

        // one that's stopped right away leaves nothing behind
        post(json!({"do": "noise"}));
        post(json!({"do": "stop"}));
        while app.check.running() {
            sleep(Duration::from_millis(5));
        }
        assert_eq!((get(&app, "/api/check", "")["state"].as_str(), &get(&app, "/api/noise", "")["tests"]), (Some("stopped"), &json!([])));
        assert!(get(&app, "/api/trace", "which=A")["busy"].is_null());
    }

    #[test]
    fn a_filter_check_from_the_cable_to_the_list() {
        // a low-pass filter for 30 MHz, as soon as it's between the cables
        let there = Arc::new(AtomicBool::new(false));
        let filter = there.clone();
        let (sa, air) = crate::measure::tests::analyzer(10.0, move |a| {
            let sent = |f: f64| a.of("TGL") - 0.5 - if filter.load(Ordering::Relaxed) { 10.0 * (1.0 + (f / 30e6).powi(10)).log10() } else { 0.0 };
            (0..crate::r3361::POINTS).map(|i| {
                let f = a.of("CF") + crate::measure::tests::Air::share(i) * a.of("SP");
                let signal = if a.of("TG") == 1.0 { sent(f) } else { -200.0 };
                signal.max(a.noise(i)).max(-10.0 - 60.0 * (f / a.of("RB") / 5.0).powi(2))
            }).collect()
        });
        {
            let mut a = lock(&air);
            a.model = "R3361A";
            a.set.extend([("TG", 0.0), ("TGL", -10.0)].map(|(k, v)| (k.to_string(), v)));
        }
        let folder = crate::store::tests::Folder::new("bench");
        let folders = Folders { backups: PathBuf::new(), factory: PathBuf::new(), filters: folder.0.clone(), health: PathBuf::new(), logs: PathBuf::new(), recordings: PathBuf::new(), settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() };
        let app = App::new(sa, "R3361A".into(), folders);
        let post = |path: &str, v: Value| -> Value { serde_json::from_reader(app.post(path, &v).into_reader()).unwrap() };
        let run = |v: Value| {
            assert_eq!(post("/api/check", v)["state"], "running");
            while app.check.running() {
                sleep(Duration::from_millis(5));
            }
            assert_eq!(get(&app, "/api/check", "")["trouble"], Value::Null);
        };
        let all = || get(&app, "/api/filters", "");
        let refused = |why: &str| assert!(post("/api/check", json!({"do": "filter"}))["error"].as_str().is_some_and(|e| e.contains(why)));
        assert_eq!((&all()["cable"], &all()["list"]), (&Value::Null, &json!([])));
        refused("cable first");
        run(json!({"do": "cable"}));
        assert!(all()["cable"].is_number());
        there.store(true, Ordering::Relaxed);
        run(json!({"do": "filter", "name": "Low pass"}));
        assert_eq!((&all()["last"], &all()["list"][0]["kind"]), (&json!("Low pass.csv"), &json!("lowpass")));
        assert_eq!(app.get("/filters/Low%20pass.csv", "").status_code(), 200);
        assert_eq!(app.get("/filters/../Low%20pass.csv", "").status_code(), 404);
        assert_eq!(post("/api/filters", json!({"do": "rename", "name": "Low pass.csv", "to": "LPF 30"}))["name"], "LPF 30.csv");
        assert!(post("/api/filters", json!({"do": "delete", "name": "Low pass.csv"}))["error"].is_string());
        post("/api/filters", json!({"do": "delete", "name": "LPF 30.csv"}));
        assert_eq!(all()["list"], json!([]));
        lock(&app.guard).tx = true;
        refused("transmitter");
    }

    #[test]
    fn a_picture_of_its_screen() {
        let (app, screen) = app((88e6, 108e6), off_the_top(&[]));
        let post = |v: Value| -> Value { serde_json::from_reader(app.post("/api/check", &v).into_reader()).unwrap() };
        let picture = |look: &str| std::io::read_to_string(app.get("/screenshot.svg", look).into_reader()).unwrap();
        let trouble = |lines: bool| {
            assert_eq!(post(json!({"do": "screen", "lines": lines}))["what"], "screen");
            while app.check.running() {
                sleep(Duration::from_millis(5));
            }
            get(&app, "/api/check", "")["trouble"].as_str().unwrap_or("").to_string()
        };
        assert!(!picture("").contains("stroke"));
        // the screen as it is: nothing is set for it, also with a transmitter
        let sent = lock(&screen).sent.len();
        lock(&app.guard).tx = true;
        lock(&screen).halts = true;
        assert_eq!(post(json!({"do": "screen"}))["state"], "running");
        while get(&app, "/api/check", "")["share"].as_f64().unwrap() < 0.1 {
            sleep(Duration::from_millis(5));
        }
        // it grows from the left, and nothing else happens meanwhile
        assert!(picture("").contains("M200 100.5h1") && !picture("").contains("M700 100.5h1"));
        assert!(get(&app, "/api/trace", "which=A")["busy"].as_str().unwrap().contains("sending its screen"));
        assert!(post(json!({"do": "ghosts"}))["error"].as_str().unwrap().contains("screenshot"));
        lock(&screen).halts = false;
        while app.check.running() {
            sleep(Duration::from_millis(5));
        }
        assert_eq!((get(&app, "/api/check", "")["state"].as_str(), &lock(&screen).sent[sent..]), (Some("done"), &["PRT".to_string()][..]));
        assert!(picture("").contains("M700 100.5h1") && !picture("").contains("#ffffff") && picture("look=paper").contains("#ffffff"));
        assert!(get(&app, "/api/trace", "which=A")["levels"].is_array());
        // an answer that's something else, and none
        assert!(trouble(true).contains("didn't send"));
        lock(&screen).silent = true;
        assert!(trouble(false).contains("no reply"));
    }

    #[test]
    fn a_band_watch_from_start_to_stop() {
        use crate::r3361::POINTS;
        use crate::ruler::{Ruler, TEST_DBM, TEST_HZ};
        const REAL: Ruler = Ruler { stretch: 1.009, shift: -0.002 };
        let mut n = 0;
        // one transmitter, and noise that's never the same
        let (sa, air) = crate::measure::tests::analyzer(20.0, move |a| {
            n += 1;
            let (at, level) = if a.of("CL") == 1.0 { (TEST_HZ, TEST_DBM) } else { (906.875e6, -50.0) };
            (0..POINTS).map(|i| (level - a.filter(a.of("CF") + REAL.offset(i as f64, a.of("SP")), at)).max(a.noise(i * n % 700))).collect()
        });
        let folder = std::env::temp_dir().join(format!("easyate-test-{}-watch", std::process::id()));
        let app = App::new(sa, "R3361A".into(), Folders { backups: PathBuf::new(), factory: PathBuf::new(), filters: PathBuf::new(), health: PathBuf::new(), logs: folder.join("logs"), recordings: folder.clone(), settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() });
        let post = |path: &str, v: Value| {
            let r = app.post(path, &v);
            let code = r.status_code().0;
            (serde_json::from_reader::<_, Value>(r.into_reader()).unwrap(), code)
        };
        let start = |v: Value| {
            assert_eq!(post("/api/check", v).0["state"], "running");
            while app.check.running() {
                sleep(Duration::from_millis(5));
            }
            assert_eq!(get(&app, "/api/check", "")["trouble"], Value::Null);
            get(&app, "/api/recording", "")
        };
        let is = |keys: [&str; 4]| keys.map(|k| lock(&air).set[k]);
        let plan = json!({"do": "watch", "name": "LoRa", "start": 902e6, "stop": 928e6, "rbw": 100e3, "width": 250e3, "raster": [902.125e6, 250e3], "bursts": true});
        post("/api/recordings", json!({"do": "start"}));
        let rec = start(plan.clone());
        assert_eq!(is(["CF", "SP", "CL", "TM"]), [915e6, 27.04e6, 0.0, 0.0]);
        let w = &rec["watch"];
        assert!(w["start"].as_f64().unwrap() < 902e6 && w["stop"].as_f64().unwrap() > 928e6, "{w}");
        assert!((w["ruler"][0].as_f64().unwrap() - REAL.stretch).abs() < 1e-3 && (w["ruler"][1].as_f64().unwrap() - REAL.shift).abs() < 1e-3, "{w}");
        let name = rec["name"].as_str().unwrap().to_string();

        // meanwhile, the settings stay
        for (path, data) in [("/api/set", json!({"name": "span", "value": 1e6})), ("/api/key", json!({"keys": "CF1GZ"})), ("/api/channels", json!({"do": "recall", "channel": 5})), ("/api/raw", json!({"text": "CF1GZ"})), ("/api/action", json!({"name": "put_back"})),
                             ("/api/surveys", json!({"do": "start", "detail": "quick", "start": 0, "stop": 1e9})), ("/api/check", json!({"do": "ghosts"})), ("/api/check", plan.clone())] {
            let (answer, code) = post(path, data);
            assert!(code == 409 && answer["error"].as_str().unwrap().to_lowercase().contains("stop"), "{path}: {answer}");
        }
        assert_eq!((post("/api/raw", json!({"text": "CF?"})).1, post("/api/action", json!({"name": "guard", "arg": true})).1), (200, 200));

        // the frequencies are right, in the live picture as well. And without one, it goes on
        post("/api/recordings", json!({"do": "pause"}));
        sleep(Duration::from_millis(1500));
        for path in ["/api/trace", "/api/settings"] {
            let live = get(&app, path, "which=A");
            assert_eq!((&live["start"], &live["stop"]), (&w["start"], &w["stop"]));
        }
        let a = get(&app, "/api/activity", &format!("rec={name}"));
        assert!(a["sweeps"].as_u64().unwrap() >= 2 && a["others"] == 0, "{a}");
        let p = &a["places"][0];
        assert!((p["f"].as_f64().unwrap() - 906.875e6).abs() < 25e3 && p["channel"] == 19 && p["busy"] == 1.0 && a["places"].as_array().unwrap().len() == 1, "{a}");
        // someone turns the knob
        lock(&air).set.insert("CF".into(), 100e6);
        sleep(Duration::from_millis(1500));
        assert!(get(&app, "/api/activity", &format!("rec={name}&margin=20"))["others"].as_u64().unwrap() > 0);
        assert_eq!((post("/api/action", json!({"name": "watch_again"})).1, is(["CF", "SP", "RB", "TM"])), (200, [915e6, 27.04e6, 100e3, 0.0]));

        // at the end, everything is as before
        let (r, code) = post("/api/recordings", json!({"do": "stop"}));
        assert_eq!((code, &r["rec"]["on"], &r["rec"]["watch"], is(["CF", "SP", "AT", "TM"])), (200, &json!(false), &Value::Null, [1e9, 5e6, 20.0, 0.0]));
        assert_eq!(post("/api/action", json!({"name": "watch_again"})).1, 500);
        let list = get(&app, "/api/recordings", "");
        assert_eq!(list["list"].as_array().unwrap().iter().filter(|r| r["watch"] == "LoRa").count(), 1);
        post("/api/recordings", json!({"do": "rename", "name": name, "to": "Night"}));
        assert_eq!(get(&app, "/api/activity", "rec=Night.easyate")["places"][0]["channel"], 19);
        assert_eq!(app.get("/api/activity", &format!("rec={name}")).status_code(), 404);

        // what's on the screen now
        let w = start(json!({"do": "watch", "name": "Now"}))["watch"].clone();
        assert_eq!((&w["set"], &w["own"], &w["raster"], is(["CF", "SP", "AT", "TM"])), (&json!([997.5e6, 1002.5e6]), &json!(false), &Value::Null, [1e9, 5e6, 20.0, 0.0]));
        assert_eq!((post("/api/recordings", json!({"do": "stop"})).1, is(["CF", "SP", "AT", "TM"])), (200, [1e9, 5e6, 20.0, 0.0]));

        // the program ends in the middle of one
        start(plan.clone());
        app.leave();
        assert_eq!((&get(&app, "/api/recording", "")["on"], is(["CF", "SP", "AT", "TM"])), (&json!(false), [1e9, 5e6, 20.0, 0.0]));

        // one that's stopped before it has begun
        let (stop, set) = (app.clone(), air.clone());
        let stops = std::thread::spawn(move || {
            while lock(&set).set["CL"] != 1.0 {
                sleep(Duration::from_millis(5));
            }
            stop.check.stop();
        });
        let rec = start(plan);
        stops.join().unwrap();
        assert_eq!((&rec["on"], get(&app, "/api/check", "")["state"].as_str(), is(["CF", "SP", "AT", "TM"])), (&json!(false), Some("stopped"), [1e9, 5e6, 20.0, 0.0]));
        // what the waterfall has in its memory
        let a = get(&app, "/api/activity", "start=997500000&stop=1002500000");
        assert!(a["watch"].is_null() && a["count"] == 0, "{a}");
        assert_eq!(app.get("/api/activity", "").status_code(), 404);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_data_log_from_start_to_stop() {
        use crate::r3361::POINTS;
        use crate::ruler::{TEST_DBM, TEST_HZ};
        let mut n = 0;
        // a transmitter that comes and goes, one that stays, and noise that's never the same. Its own oscillator is 2 kHz off
        let (sa, air) = crate::measure::tests::analyzer(20.0, move |a| {
            n += 1;
            let on: &[(f64, f64)] = if a.of("CL") == 1.0 { &[(TEST_HZ, TEST_DBM)] } else if a.of("off") == 1.0 { &[(1000.5e6, -40.0)] } else { &[(1000.5e6, -40.0), (999e6, -30.0)] };
            let line = |i: usize| on.iter().map(|(f, l)| l - a.filter(a.of("CF") + a.of("SP") * (i as f64 / 700.0 - 0.5), f + 2e3)).fold(f64::MIN, f64::max);
            (0..POINTS).map(|i| line(i).max(a.noise(i * n % 700))).collect()
        });
        lock(&air).set.insert("off".into(), 1.0);
        let folder = std::env::temp_dir().join(format!("easyate-test-{}-server-log", std::process::id()));
        let app = App::new(sa, "R3361A".into(), Folders { backups: PathBuf::new(), factory: PathBuf::new(), filters: PathBuf::new(), health: PathBuf::new(), logs: folder.clone(), recordings: PathBuf::new(), settings: PathBuf::new(), surveys: PathBuf::new(), transmitters: PathBuf::new() });
        let post = |path: &str, v: Value| {
            let r = app.post(path, &v);
            let code = r.status_code().0;
            (serde_json::from_reader::<_, Value>(r.into_reader()).unwrap(), code)
        };
        let logs = |v: Value| post("/api/logs", v);
        let is = || ["CF", "SP", "AT", "RE", "CL", "TM"].map(|k| lock(&air).set[k]);
        let wait = |what: &dyn Fn(&Value) -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            loop {
                let s = lock(&app.logs).status();
                if what(&s) {
                    return s;
                }
                assert!(Instant::now() < end, "{s}");
                sleep(Duration::from_millis(5));
            }
        };
        let plan = json!({"do": "start", "name": "Test", "check": 0.05, "signals": [{"name": "A", "f": 999e6, "half": 200e3, "limit": -50.0}, {"name": "B", "f": 1000.5e6, "half": 200e3}]});
        for (v, why) in [(json!({"do": "start"}), "at least one"), (json!({"do": "start", "signals": [{"f": 5e6, "half": 1e5}]}), "isn't in the picture")] {
            let (answer, code) = logs(v);
            assert!(code == 409 && answer["error"].as_str().unwrap().contains(why), "{answer}");
        }
        assert_eq!(get(&app, "/api/logs", "")["list"], json!([]));

        // it begins with a look at the test signal, and gets its settings back. No page is needed for all that
        let before = is();
        let name = logs(plan.clone()).0["name"].as_str().unwrap().to_string();
        assert_eq!(name, "Test.datalog");
        while is()[4] != 1.0 {
            sleep(Duration::from_millis(2));
        }
        assert!(get(&app, "/api/trace", "which=A")["busy"].as_str().unwrap().contains("test signal"));
        let s = wait(&|s| s["sweeps"].as_u64() > Some(4));
        assert_eq!((is(), &s["events"], &s["signals"][0]["now"]["there"], &s["signals"][1]["now"]["there"]), (before, &json!(0), &json!(false), &json!(true)));
        assert!((s["signals"][1]["now"]["f"].as_f64().unwrap() - 1000.502e6).abs() < 1e3, "{s}");
        assert_eq!(get(&app, "/api/trace", "which=A")["log"]["name"], name);

        // meanwhile, the settings stay, and nothing else begins
        for (path, data) in [("/api/set", json!({"name": "span", "value": 1e6})), ("/api/key", json!({"keys": "CF1GZ"})), ("/api/action", json!({"name": "turbo", "arg": true})), ("/api/saved", json!({"do": "back"})),
                             ("/api/surveys", json!({"do": "start", "detail": "quick", "start": 0, "stop": 1e9})), ("/api/check", json!({"do": "ghosts"})), ("/api/check", json!({"do": "watch"})), ("/api/logs", plan.clone()), ("/api/backup", json!({"do": "start", "chips": "eeprom"}))] {
            let (answer, code) = post(path, data);
            assert!(code == 409 && answer["error"].as_str().unwrap().to_lowercase().contains("stop"), "{path}: {answer}");
        }

        // (now and then, the log is just looking at the test signal)
        let action = |v: Value| loop {
            let (answer, code) = post("/api/action", v.clone());
            if answer["busy"].is_null() {
                return (answer, code);
            }
            sleep(Duration::from_millis(20));
        };

        // someone turns its knob, and gets the settings of the log back
        assert_eq!(s["changed"], false);
        lock(&air).set.insert("CF".into(), 1001e6);
        wait(&|s| s["changed"] == true);
        assert_eq!((action(json!({"name": "watch_again"})).1, is()), (200, before));
        wait(&|s| s["changed"] == false);
        let more = || {
            let had = lock(&app.logs).status()["sweeps"].as_u64();
            wait(&|s| s["sweeps"].as_u64() > had.map(|n| n + 3));
        };
        // one that began with Turbo may have it back. (This analyzer isn't one that can)
        more();
        let turbo = || { let (v, code) = action(json!({"name": "turbo", "arg": true})); (v["error"].as_str().unwrap().contains("data log"), code) };
        assert_eq!(turbo(), (true, 409));
        lock(&app.watching).as_mut().unwrap().1 = true;
        assert_eq!(turbo(), (false, 500));
        assert!(action(json!({"name": "watch_again"})).0["error"].as_str().unwrap().contains("the settings are back, but"));
        lock(&app.watching).as_mut().unwrap().1 = false;
        more();

        // the other one comes, and goes again
        lock(&air).set.insert("off".into(), 0.0);
        wait(&|s| s["signals"][0]["event"] == true);
        assert_eq!(logs(json!({"do": "note", "name": name, "text": "It's here"})).0["note"], 0);
        lock(&air).set.insert("off".into(), 1.0);
        wait(&|s| s["signals"][0]["event"] == false);
        // the next look at the test signal is after 3 s
        while is()[4] != 1.0 {
            sleep(Duration::from_millis(2));
        }
        more();
        assert_eq!(logs(json!({"do": "delete", "name": name})).1, 409);
        assert_eq!((logs(json!({"do": "stop"})).1, is()), (200, before));
        assert!(lock(&app.logs).status().is_null());

        // what's in it
        let v = get(&app, "/api/log", &format!("name={name}&columns=50"));
        let checks = v["checks"].as_array().unwrap();
        assert!(checks.len() >= 2 && checks.iter().all(|c| (c["check"]["level"].as_f64().unwrap() + 20.0).abs() < 0.2 && (c["check"]["f"].as_f64().unwrap() - 30.002e6).abs() < 500.0), "{checks:?}");
        // (after someone's change, and each time that the settings came back, the first sweeps don't count)
        assert_eq!((&v["events"]["count"], &v["notes"][0]["text"], v["breaks"].as_array().map(Vec::len), v["changes"].as_array().map(Vec::len), &v["running"]), (&json!(1), &json!("It's here"), Some(3), Some(2), &json!(false)));
        let e = &v["events"]["list"][0];
        assert!((e["level"].as_f64().unwrap() + 30.0).abs() < 0.5 && e["picture"] == true, "{e}");
        let p = get(&app, "/api/log", &format!("name={name}&picture={}", e["at"]));
        assert!((p["levels"][210].as_f64().unwrap() + 30.0).abs() < 0.5 && p["t"] == e["at"], "{p}");
        assert_eq!((app.get("/api/log", "name=no.datalog").status_code(), app.get("/api/log", "").status_code()), (StatusCode(404), StatusCode(404)));
        let text = |query: &str| {
            let r = app.get(&format!("/logs/{name}"), query);
            let (code, mut b) = (r.status_code().0, vec![]);
            r.into_reader().read_to_end(&mut b).unwrap();
            (code, String::from_utf8_lossy(&b).into_owned())
        };
        assert_eq!(text("table=0").1.lines().count() as u64, 3 + v["total"]["sweeps"].as_u64().unwrap());
        assert_eq!((text("table=events").1.lines().count(), text("table=x").0), (4, 404));
        assert!(text("").1.starts_with("{") && text("").1.contains("EasyATE data log"));

        // its files
        assert_eq!(logs(json!({"do": "change", "name": name, "to": {"add": 30, "names": ["Radio"]}})).1, 200);
        let new = logs(json!({"do": "rename", "name": name, "to": "Night"})).0["name"].as_str().unwrap().to_string();
        let v = get(&app, "/api/log", &format!("name={new}"));
        assert!((v["events"]["list"][0]["level"].as_f64().unwrap()).abs() < 0.5 && v["signals"][0]["name"] == "Radio");
        assert_eq!((logs(json!({"do": "delete", "name": new})).1, get(&app, "/api/logs", "")["list"].clone()), (200, json!([])));

        // the program ends in the middle of a look at the test signal
        logs(plan);
        while is()[4] != 1.0 {
            sleep(Duration::from_millis(2));
        }
        app.leave();
        assert_eq!(is(), before);
        let _ = std::fs::remove_dir_all(folder);
    }
}
