mod activity;
#[cfg(any(target_os = "linux", windows))]
mod agilent;
mod apps;
mod backup;
mod calwizard;
mod channels;
mod console;
mod datalog;
mod explore;
mod factory;
mod filter;
mod ghosts;
mod guard;
mod health;
mod history;
mod later;
mod mains;
mod measure;
mod node;
mod noise;
mod prologix;
mod r3361;
mod ruler;
mod saved;
mod screenshot;
mod sdr;
mod server;
mod store;
mod survey;
mod transmitter;
mod watch;

use backup::Chips;
use prologix::{Bus, Prologix, Res};
use r3361::R3361;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;

const HELP: &str = "\
Advantest R3361A EasyATE
Control and guided calibration for Advantest R3261/R3361 spectrum analyzers
over a Prologix, Agilent 82357A or 82357B GPIB-USB adapter.

Usage: easyate [options] [command]

With no command, starts the control page and opens it in your browser.

Commands:
  info                      model and current settings
  trace FILE.csv [--single] save trace A (after one fresh sweep with --single)
  peak                      peak search
  cmd TEXT                  send a GPIB command, e.g. cmd CF100MZ
  ask TEXT                  send a query, e.g. ask MFL?
  local                     return the front panel to local control
  eeprom-backup FILE.bin    read the calibration EEPROM to a file (read only)
  firmware-backup FILE.bin  read the analyzer's firmware to a file (read only,
                            takes about a quarter of an hour)

Options:
  -a, --addr N       analyzer GPIB address (default 8)
  -p, --port NAME    which adapter: its serial port, e.g. COM3 or /dev/ttyUSB0, or for
                     an Agilent its USB place, e.g. 1-3 (default: find it)
      --http N       web page port (default 8361)
      --bind ADDR    address to listen on (default 127.0.0.1, this computer only)
      --data DIR     folder for your files (default: next to this program). In it are
                     the folders backups, factory-tests, filters, firmware,
                     health, logs, recordings, settings, surveys and
                     transmitters
      --backups DIR, --recordings DIR
                     other places for these two
      --no-browser   don't open the browser
  -h, --help
  -V, --version";

struct Opts {
    addr: u8,
    port: Option<String>,
    http: u16,
    bind: String,
    data: Option<PathBuf>,
    backups: Option<PathBuf>,
    recordings: Option<PathBuf>,
    browser: bool,
    single: bool,
    words: Vec<String>,
}

fn parse_args(args: impl Iterator<Item = String>) -> Res<Option<Opts>> {
    let mut o = Opts {
        addr: 8,
        port: None,
        http: 8361,
        bind: "127.0.0.1".into(),
        data: None,
        backups: None,
        recordings: None,
        browser: true,
        single: false,
        words: vec![],
    };
    let mut args = args;
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "-a" | "--addr" => {
                o.addr = value()?.parse().ok().filter(|n| *n <= 30).ok_or("--addr must be 0 to 30")?;
            }
            "-p" | "--port" => o.port = Some(value()?),
            "--http" => o.http = value()?.parse().map_err(|_| "--http must be a port number")?,
            "--bind" => o.bind = value()?,
            "--data" => o.data = Some(value()?.into()),
            "--backups" => o.backups = Some(value()?.into()),
            "--recordings" => o.recordings = Some(value()?.into()),
            "--no-browser" => o.browser = false,
            "--single" => o.single = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("easyate {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            _ if a.starts_with('-') => return Err(format!("unknown option {a} (try --help)")),
            _ => o.words.push(a),
        }
    }
    Ok(Some(o))
}

/// Where your files are: next to this program, if you haven't chosen another folder.
fn data_folder(o: &Opts) -> PathBuf {
    o.data.clone().or_else(|| Some(std::env::current_exe().ok()?.parent()?.to_path_buf())).unwrap_or_else(|| ".".into())
}

fn connect(o: &Opts) -> Res<R3361> {
    R3361::new(adapter(o)?, o.addr)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn adapter(o: &Opts) -> Res<Box<dyn Bus>> {
    Ok(Box::new(Prologix::open(o.port.as_deref())?))
}

/// If there are several, take the one that has the analyzer. An Agilent can tell. A Prologix is a serial port, and to find it, others
/// that look like it have to be asked, too. So that comes second.
#[cfg(any(target_os = "linux", windows))]
fn adapter(o: &Opts) -> Res<Box<dyn Bus>> {
    let port = o.port.as_deref();
    let place = port.filter(|p| agilent::is_place(p));
    if port.is_some() && place.is_none() {
        return Ok(Box::new(Prologix::open(port)?));
    }
    let found = agilent::open(place, &agilent::folders(&data_folder(o)));
    match (found, place) {
        (Some(Ok((a, true))), _) => Ok(Box::new(a)),
        (Some(found), Some(_)) => Ok(Box::new(found?.0)),
        (None, Some(p)) => Err(format!("There is no Agilent 82357A or 82357B at USB {p}")),
        (found, None) => match (Prologix::open(None), found) {
            (Ok(p), _) => Ok(Box::new(p)),
            (Err(_), Some(found)) => Ok(Box::new(found?.0)),
            (Err(e), None) => Err(e),
        },
    }
}

fn command(o: &Opts, words: &[&str]) -> Res<()> {
    // check the arguments before touching the hardware
    if !matches!(words, ["info" | "peak" | "local"] | ["trace" | "cmd" | "ask" | "eeprom-backup" | "firmware-backup", _]) {
        return Err(format!("don't understand \"{}\" (try --help)", words.join(" ")));
    }
    let mut sa = connect(o)?;
    let res = match words {
        ["info"] => info(&mut sa),
        ["trace", file] => trace(&mut sa, file, o.single),
        ["peak"] => sa.peak().map(|(f, l)| println!("{:.6} MHz  {l:.2}", f / 1e6)),
        ["cmd", text] => sa.cmd(text),
        ["ask", text] => sa.ask_typed(text).map(|r| println!("{r}")),
        [what @ ("eeprom-backup" | "firmware-backup"), file] => {
            let sa = Mutex::new(sa);
            let r = backup(&sa, if *what == "eeprom-backup" { Chips::Eeprom } else { Chips::Firmware }, file);
            let _ = calwizard::lock(&sa).local();
            return r;
        }
        _ => Ok(()),
    };
    sa.local()?;
    res
}

fn info(sa: &mut R3361) -> Res<()> {
    for (k, v) in sa.settings()?.to_json() {
        println!("  {k:11} {}", v.as_str().map_or_else(|| v.to_string(), str::to_string));
    }
    Ok(())
}

fn trace(sa: &mut R3361, file: &str, single: bool) -> Res<()> {
    if single && !sa.single_sweep()? {
        return Err("the sweep did not finish".into());
    }
    let (f, l) = sa.trace_levels("A")?;
    let rows: String = f.iter().zip(&l).map(|(f, l)| format!("{f:.0},{l:.2}\n")).collect();
    save(file, format!("freq_hz,level\n{rows}").as_bytes())?;
    println!("wrote {} points to {file}", f.len());
    Ok(())
}

fn backup(sa: &Mutex<R3361>, chips: Chips, file: &str) -> Res<()> {
    let data = backup::read(sa, chips, &|n, size| {
        print!("\r{n}{} bytes", size.map_or(String::new(), |s| format!("/{s}")));
        std::io::stdout().flush().map_err(|e| e.to_string())
    })?;
    println!();
    save(file, &data)?;
    let rep = chips.report(&data);
    if chips == Chips::Firmware {
        println!("wrote {} bytes to {file}; version {}", data.len(), rep["version"].as_str().unwrap_or("unknown"));
        return Ok(());
    }
    let (m, c) = (&rep["model"], &rep["checksum"]);
    println!(
        "wrote {} bytes to {file}; model {}; checksum computed {} stored {} -> {}",
        data.len(),
        m.as_str().unwrap_or("?"),
        c["computed"].as_str().unwrap_or("?"),
        c["stored"].as_str().unwrap_or("?"),
        c["match"].as_str().unwrap_or("MISMATCH")
    );
    Ok(())
}

fn save(file: &str, data: &[u8]) -> Res<()> {
    std::fs::write(file, data).map_err(|e| format!("{file}: {e}"))
}

fn serve(o: Opts) -> Res<()> {
    println!("EasyATE {}", env!("CARGO_PKG_VERSION")); // also if it can't start, because someone may have several versions
    let http = tiny_http::Server::http((o.bind.as_str(), o.http))
        .map_err(|e| format!("can't use web port {}: {e}\nIs this program already running?", o.http))?;
    let data = data_folder(&o);
    let folders = server::Folders {
        backups: o.backups.clone().unwrap_or_else(|| data.join("backups")),
        factory: data.join("factory-tests"),
        filters: data.join("filters"),
        health: data.join("health"),
        logs: data.join("logs"),
        recordings: o.recordings.clone().unwrap_or_else(|| data.join("recordings")),
        settings: data.join("settings"),
        surveys: data.join("surveys"),
        transmitters: data.join("transmitters"),
    };
    let mut sa = connect(&o)?;
    let model = sa.model()?;
    println!("Connected: {model} at GPIB {} via {}", o.addr, sa.port_name());
    if sa.delay() > 10.0 {
        println!("The adapter's driver holds answers back, so the picture comes less often without Turbo. docs/GPIB.md tells how to change that (\"Latency\").");
    }
    if sa.turbo_left_over() == Ok(true) {
        println!("Turbo was still running from last time. It's off now.");
    }
    sa.local()?;
    let app = server::App::new(sa, model, folders);

    // Ctrl+C or closing the window
    let on_exit = app.clone();
    let _ = ctrlc::set_handler(move || {
        on_exit.leave();
        std::process::exit(0);
    });

    let url = format!("http://localhost:{}", o.http);
    println!("EasyATE is running at {url}\nPress Ctrl+C to quit.");
    if o.browser {
        open_browser(&url);
    }
    app.serve(http);
    Ok(())
}

fn open_browser(url: &str) {
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    let quiet = std::process::Stdio::null;
    let _ = c.arg(url).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn();
}

fn main() -> ExitCode {
    let mut serving = false;
    let res = parse_args(std::env::args().skip(1)).and_then(|o| match o {
        None => Ok(()),
        Some(o) if o.words.is_empty() => {
            serving = true;
            serve(o)
        }
        Some(o) => command(&o, &o.words.iter().map(String::as_str).collect::<Vec<_>>()),
    });
    let Err(e) = res else { return ExitCode::SUCCESS };
    eprintln!("Error: {e}");
    if cfg!(windows) && serving {
        // started by double-click: keep the window open so the message can be read
        eprintln!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Res<Option<Opts>> {
        parse_args(s.split_whitespace().map(String::from))
    }

    #[test]
    fn arguments() {
        let o = parse("-a 5 --port COM3 --recordings r --data d trace x.csv --single").unwrap().unwrap();
        assert_eq!((o.addr, o.port.as_deref(), o.single, o.recordings, o.data), (5, Some("COM3"), true, Some("r".into()), Some("d".into())));
        assert_eq!(o.words, ["trace", "x.csv"]);
        for bad in ["--addr", "--addr 31", "--http x", "--wat"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
