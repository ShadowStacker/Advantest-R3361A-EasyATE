//! What the analyzer's driver needs from an adapter, and the Prologix GPIB-USB (Linux, Windows, macOS). Others are in `agilent`.
use serialport::{ClearBuffer, SerialPort, SerialPortType};
use std::io::{ErrorKind, Read, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;

/// What the analyzer driver needs from a GPIB controller. Tests use a simulated one.
pub trait Bus: Send {
    fn addr(&mut self, a: u8) -> Res<()>;
    fn write(&mut self, s: &str) -> Res<()>;
    /// The answer without its line feed. A carriage return before that stays: it tells which format the analyzer uses.
    fn query(&mut self, s: &str) -> Res<String>;
    /// Like `query`, then hands the front panel back as fast as possible.
    fn query_and_release(&mut self, s: &str) -> Res<String> {
        let r = self.query(s)?;
        self.local()?;
        Ok(r)
    }
    /// Read `n` bytes of data and the line feed after them.
    fn read_raw(&mut self, n: usize) -> Res<Vec<u8>>;
    /// Read an answer without asking for it. `done` tells from what has come so far whether that's all. Reading locks the front
    /// panel, too, so with `release`, it's handed back as fast as possible.
    fn read_answer(&mut self, _done: &dyn Fn(&[u8]) -> bool, _release: bool) -> Res<Vec<u8>> {
        Err("this isn't possible with this adapter".into())
    }
    /// Read a long answer without asking for it, for as long as more of it keeps coming. `through`: read on behind the analyzer's
    /// end marks, until nothing has come for a while. `seen` gets everything that's there so far, every time there's more.
    fn read_all(&mut self, _through: bool, _seen: &mut dyn FnMut(&[u8])) -> Res<Vec<u8>> {
        Err("this isn't possible with this adapter".into())
    }
    /// Whether `read_all` can read on behind end marks.
    fn reads_through(&self) -> bool {
        true
    }
    fn spoll(&mut self) -> Res<Option<u8>>;
    fn local(&mut self) -> Res<()>;
    fn name(&self) -> String;
    /// True once after the adapter was unplugged and is back. The analyzer may have other settings by then.
    fn came_back(&mut self) -> bool {
        false
    }
    /// How long an answer takes that the adapter knows by itself.
    fn delay(&self) -> Duration {
        Duration::ZERO
    }
}

#[cfg(unix)]
type Port = serialport::TTYPort;
#[cfg(windows)]
type Port = serialport::COMPort;

pub struct Prologix {
    /// None while the adapter is unplugged. Windows opens a port only once, so the old one has to be closed before the next try.
    port: Option<Port>,
    name: String,
    version: String,
    addr: Option<u8>,
    /// Questions that the adapter still has to work through because it was stuck. It ends each of them with
    /// its version, and until the last one, everything it sends is old.
    behind: usize,
    delay: Duration,
    /// Have the adapter's version follow every short answer, see `receive_line`.
    push: bool,
    /// While it's unplugged: when it was looked for last.
    looked: Option<Instant>,
    /// How often it was there by then, but didn't answer. It takes a few seconds to start.
    starts: u8,
    /// Why it isn't back yet.
    why: String,
    back: bool,
}

/// Serial ports that could be the adapter, most likely first.
fn candidates() -> Vec<String> {
    let mut found: Vec<(u8, String)> = Vec::new();
    // Linux gives the adapter a stable name that includes "Prologix".
    if let Ok(dir) = std::fs::read_dir("/dev/serial/by-id") {
        for e in dir.flatten() {
            if e.file_name().to_string_lossy().starts_with("usb-Prologix") {
                found.push((0, e.path().to_string_lossy().into_owned()));
            }
        }
    }
    for p in serialport::available_ports().unwrap_or_default() {
        if p.port_name.starts_with("/dev/tty.") {
            continue; // macOS lists every port twice; the cu.* one is right for us
        }
        let rank = match &p.port_type {
            SerialPortType::UsbPort(u) => {
                let text = format!("{:?} {:?}", u.manufacturer, u.product).to_lowercase();
                if text.contains("prologix") {
                    1
                } else if u.vid == 0x0403 {
                    2 // FTDI chip, which is what the Prologix uses
                } else {
                    continue;
                }
            }
            _ if p.port_name.contains("ttyUSB") => 3,
            _ => continue,
        };
        found.push((rank, p.port_name));
    }
    found.sort();
    found.into_iter().map(|(_, n)| n).collect()
}

/// Escape the characters the Prologix treats specially and encode as Latin-1.
fn escape(s: &str) -> Res<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() + 4);
    for c in s.chars() {
        let b = u8::try_from(c as u32).map_err(|_| format!("character {c:?} can't be sent over GPIB"))?;
        if matches!(b, 0x1b | b'+' | b'\r' | b'\n') {
            out.push(0x1b);
        }
        out.push(b);
    }
    Ok(out)
}

pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&b| b as char).collect()
}

/// If an earlier run was ended by force while the analyzer sent a trace or its screen, the rest of that comes before the version.
fn left_over(version: &str) -> bool {
    version.contains("\x1b*") || version.ends_with(';') || version.contains("GPIB") && version.contains(char::is_control)
}

/// If `buf` ends with the adapter's version line, how many bytes came before it.
fn before_version(buf: &[u8], version: &[u8]) -> Option<usize> {
    let line = buf.strip_suffix(b"\n")?.trim_ascii_end();
    line.strip_suffix(version).map(<[u8]>::len)
}

/// The adapter's USB chip holds a short reply back for 16 ms in case more follows. On Windows, that time can only be changed with an
/// administrator's rights. But the chip sends at once what ends with a certain character, and here, that's the line feed. The driver
/// passes that on to the chip when a program wants to know about the character, too. That leaves out answers of a single digit, see
/// `receive_line`. If it doesn't work, things are only slower.
#[cfg(windows)]
fn low_latency(port: &Port) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Devices::Communication::{GetCommState, SetCommMask, SetCommState, DCB, EV_RXFLAG};
    let handle = port.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: the handle is open, and a DCB is plain numbers that GetCommState fills in
    unsafe {
        let mut dcb: DCB = std::mem::zeroed();
        dcb.DCBlength = std::mem::size_of::<DCB>() as u32;
        if GetCommState(handle, &mut dcb) != 0 {
            dcb.EvtChar = b'\n' as _;
            if SetCommState(handle, &dcb) != 0 {
                SetCommMask(handle, EV_RXFLAG);
            }
        }
    }
}

/// The same on Linux: ask the driver for 1 ms. A question then takes 5 ms instead of 16.
#[cfg(target_os = "linux")]
fn low_latency(port: &Port) {
    use std::os::fd::AsRawFd;
    const FLAGS: usize = 4; // where the kernel's serial_struct has its flags
    const ASYNC_LOW_LATENCY: i32 = 1 << 13;
    let mut info = [0i32; 32]; // larger than serial_struct
    // SAFETY: the descriptor is open, and the buffer is large enough for what the kernel reads and writes
    unsafe {
        if libc::ioctl(port.as_raw_fd(), libc::TIOCGSERIAL, info.as_mut_ptr()) == 0 {
            info[FLAGS] |= ASYNC_LOW_LATENCY;
            libc::ioctl(port.as_raw_fd(), libc::TIOCSSERIAL, info.as_ptr());
        }
    }
}

/// How long to wait before checking whether a reply is only late.
pub const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(2) };
pub const GIVE_UP: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(20) };
/// While the adapter is unplugged, look for it so often.
pub const LOOK_AGAIN: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_millis(900) };
pub const GONE: &str = "the adapter is gone. Plug it into this computer's USB again, and EasyATE carries on by itself. If that doesn't help, leave it unplugged for half a minute";
pub const STARTS: &str = "the adapter is plugged in again and starts. That takes a few seconds";
pub const STUCK: &str = "the analyzer takes no commands. Check that it's on and the cable is plugged in. If a list or a window is open on its screen, press LCL on the analyzer, then CENTER FREQ. If nothing helps, restart it: pull the adapter off the analyzer (its USB side can stay), switch the analyzer off and on, and put the adapter back when it shows a trace again";

impl Prologix {
    /// Open the given port, or find the adapter by asking each likely port to identify itself.
    pub fn open(port: Option<&str>) -> Res<Self> {
        if let Some(p) = port {
            return Self::open_port(p)?.setup();
        }
        let mut tried = Vec::new();
        for name in candidates() {
            match Self::open_port(&name).and_then(Self::setup) {
                Ok(p) => return Ok(p),
                Err(e) => tried.push(e),
            }
        }
        Err(if tried.is_empty() {
            "No GPIB adapter found. Is it plugged in?".into()
        } else {
            format!("No GPIB adapter found. Tried:\n  {}", tried.join("\n  "))
        })
    }

    fn open_port(name: &str) -> Res<Self> {
        let port = serialport::new(name, 115_200) // the USB Prologix ignores the baud rate
            .timeout(Duration::from_millis(50))
            .open_native()
            .map_err(|e| format!("{name}: {e}"))?;
        let _ = port.clear(ClearBuffer::All);
        Ok(Self::on(port, name.into()))
    }

    fn on(port: Port, name: String) -> Self {
        Self { port: Some(port), name, version: String::new(), addr: None, behind: 0, delay: Duration::ZERO, push: cfg!(windows), looked: None, starts: 0, why: GONE.into(), back: false }
    }

    fn port(&mut self) -> Res<&mut Port> {
        self.port.as_mut().ok_or_else(|| GONE.into())
    }

    /// The port doesn't work any more, so it's unplugged. Close it: only then it can be opened again.
    fn gone(&mut self, e: &dyn std::fmt::Display) -> String {
        (self.port, self.looked, self.why) = (None, Some(Instant::now()), GONE.into());
        format!("{GONE} ({}: {e})", self.name)
    }

    /// Look if it's plugged in again. Under the same name only: other devices with the same USB chip aren't to be disturbed.
    fn come_back(&mut self) -> Res<()> {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
            return Err(self.why.clone());
        }
        let found = Self::open_port(&self.name).map_err(|_| {
            self.starts = 0;
            GONE.to_string()
        }).and_then(|p| {
            self.starts = self.starts.saturating_add(1);
            p.setup().map_err(|e| if self.starts < 4 { STARTS.into() } else { e })
        });
        self.looked = Some(Instant::now());
        match found {
            Ok(p) => *self = Self { back: true, ..p },
            Err(e) => {
                self.why.clone_from(&e);
                return Err(e);
            }
        }
        Ok(())
    }

    fn setup(mut self) -> Res<Self> {
        // Identify first: don't send settings to some other device that uses the same USB chip.
        self.drain()?;
        self.version = self.ask_version()?;
        if left_over(&self.version) {
            let end = Instant::now() + GIVE_UP;
            while Instant::now() < end && !self.read_until(vec![], PATIENCE, |b| !b.is_empty())?.is_empty() {}
            self.version = self.ask_version()?;
        }
        if self.version.is_empty() {
            return Err(format!("{}: the adapter doesn't answer. It may be waiting for an analyzer that takes no commands. Pull it off the analyzer, switch the analyzer off and on, and put the adapter back when the analyzer shows a trace. If that doesn't help, unplug the adapter's USB side, too", self.name));
        }
        if !self.version.to_uppercase().contains("GPIB") {
            return Err(format!("{}: not a Prologix GPIB adapter", self.name));
        }
        #[cfg(any(target_os = "linux", windows))]
        low_latency(self.port()?);
        for c in [
            "++savecfg 0", // don't write the adapter's EEPROM on every change
            "++mode 1",    // controller
            "++auto 0",    // we issue ++read ourselves
            "++eoi 1",     // assert EOI on the last byte we send
            "++eos 2",     // append LF to what we send to the instrument
            "++read_tmo_ms 1500",
        ] {
            self.cmd(c)?;
        }
        self.delay = Duration::MAX;
        for _ in 0..3 {
            let t = Instant::now();
            self.ask_version()?;
            self.delay = self.delay.min(t.elapsed());
        }
        Ok(self)
    }

    fn ask_version(&mut self) -> Res<String> {
        self.send(b"++ver")?;
        Ok(latin1(&self.read_until(vec![], PATIENCE, |b| b.ends_with(b"\n"))?).trim().into())
    }

    fn send(&mut self, bytes: &[u8]) -> Res<()> {
        let mut line = bytes.to_vec();
        line.push(b'\n');
        self.port()?.write_all(&line).map_err(|e| self.gone(&e))
    }

    fn cmd(&mut self, s: &str) -> Res<()> {
        self.send(s.as_bytes())?;
        sleep(Duration::from_millis(10));
        Ok(())
    }

    fn drain(&mut self) -> Res<()> {
        self.port()?.clear(ClearBuffer::Input).map_err(|e| self.gone(&e))
    }

    /// Add to `buf` until `done(buffer)` or the timeout. Returns whatever arrived.
    fn read_until(&mut self, mut buf: Vec<u8>, timeout: Duration, done: impl Fn(&[u8]) -> bool) -> Res<Vec<u8>> {
        let end = Instant::now() + timeout;
        let mut chunk = [0u8; 4096];
        while !done(&buf) && Instant::now() < end {
            match self.port()?.read(&mut chunk) {
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(self.gone(&e)),
            }
        }
        Ok(buf)
    }

    /// Receive one reply; empty or short if the instrument didn't answer.
    ///
    /// The analyzer can take over 2 s to work through queued settings before it answers. If a reply
    /// is late, ask the adapter for its version: it handles requests in order, so everything that
    /// arrives before the version is the reply, and no late reply can be mistaken for the next one.
    fn receive(&mut self, done: impl Fn(&[u8]) -> bool) -> Res<Vec<u8>> {
        let buf = self.read_until(vec![], PATIENCE, &done)?;
        if done(&buf) {
            return Ok(buf);
        }
        self.send(b"++ver")?;
        self.up_to_version(buf)
    }

    /// Receive a line. On Windows, its version is asked for right away: a line feed makes the chip send at once what it has, but not
    /// if that's only two bytes (measured). So an answer of a single digit would wait for 16 ms, but the version takes it along.
    fn receive_line(&mut self) -> Res<Vec<u8>> {
        if !self.push {
            return self.receive(|b| b.ends_with(b"\n"));
        }
        self.send(b"++ver")?;
        self.up_to_version(vec![])
    }

    /// The version was asked for. Everything that comes before it is the reply.
    fn up_to_version(&mut self, buf: Vec<u8>) -> Res<Vec<u8>> {
        let ver = self.version.clone().into_bytes();
        let buf = self.read_until(buf, GIVE_UP, |b| before_version(b, &ver).is_some())?;
        match before_version(&buf, &ver) {
            Some(n) => Ok(buf[..n].to_vec()),
            None => {
                self.behind = 1;
                Err(STUCK.into())
            }
        }
    }

    /// The analyzer can stop taking commands, and the adapter then waits with it. Sending more would only pile up,
    /// so wait for it to carry on, and drop what it still had to say.
    fn catch_up(&mut self) -> Res<()> {
        if self.behind > 0 {
            let ver = self.version.clone().into_bytes();
            let seen = |b: &[u8]| b.split(|c| *c == b'\n').filter(|line| line.trim_ascii_end().ends_with(&ver)).count();
            let behind = self.behind;
            let buf = self.read_until(vec![], PATIENCE, |b| seen(b) >= behind)?;
            self.behind = behind.saturating_sub(seen(&buf));
            if self.behind > 0 {
                return Err(STUCK.into());
            }
        }
        Ok(())
    }

    fn read_line(&mut self) -> Res<String> {
        Ok(latin1(&self.receive_line()?).trim().to_string())
    }

    fn ask_adapter(&mut self, s: &str) -> Res<String> {
        self.drain()?;
        self.send(s.as_bytes())?;
        self.read_line()
    }
}

impl Bus for Prologix {
    fn addr(&mut self, a: u8) -> Res<()> {
        // the driver calls this before everything it does
        if self.port.is_none() {
            self.come_back()?;
        }
        self.catch_up()?;
        if self.addr != Some(a) {
            self.cmd(&format!("++addr {a}"))?;
            self.addr = Some(a);
        }
        Ok(())
    }

    fn write(&mut self, s: &str) -> Res<()> {
        let b = escape(s)?;
        self.send(&b)
    }

    fn query(&mut self, s: &str) -> Res<String> {
        self.drain()?;
        self.write(s)?;
        self.send(b"++read eoi")?;
        Ok(latin1(&self.receive_line()?).trim_end_matches('\n').to_string())
    }

    fn query_and_release(&mut self, s: &str) -> Res<String> {
        self.drain()?;
        self.write(s)?;
        self.send(b"++read eoi")?;
        self.send(b"++loc")?; // done in order, so there's no need to wait for the reply to reach us
        self.read_line()
    }

    fn read_raw(&mut self, n: usize) -> Res<Vec<u8>> {
        // wait for the line feed as well, or it could pass for the reply to the next question
        self.read_answer(&|b| b.len() > n, false)
    }

    fn read_answer(&mut self, done: &dyn Fn(&[u8]) -> bool, release: bool) -> Res<Vec<u8>> {
        self.drain()?;
        self.send(b"++read eoi")?;
        if release {
            self.send(b"++loc")?; // as above
        }
        self.receive(done)
    }

    fn read_all(&mut self, through: bool, seen: &mut dyn FnMut(&[u8])) -> Res<Vec<u8>> {
        self.drain()?;
        self.send(if through { b"++read".as_slice() } else { b"++read eoi" })?;
        self.send(b"++ver")?; // it answers in order, so this marks the end
        let ver = self.version.clone().into_bytes();
        let mut buf = vec![];
        loop {
            let had = buf.len();
            // it stops waiting for more long before this does
            buf = self.read_until(buf, GIVE_UP, |b| b.len() > had)?;
            if let Some(n) = before_version(&buf, &ver) {
                buf.truncate(n);
                return Ok(buf);
            }
            if buf.len() == had {
                self.behind = 1;
                return Err(STUCK.into());
            }
            seen(&buf);
        }
    }

    fn spoll(&mut self) -> Res<Option<u8>> {
        Ok(self.ask_adapter("++spoll")?.parse().ok())
    }

    fn local(&mut self) -> Res<()> {
        self.send(b"++loc")
    }

    fn name(&self) -> String {
        self.name.clone()
    }

    fn came_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }

    fn delay(&self) -> Duration {
        self.delay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_replies_are_separated_from_the_version_line() {
        assert_eq!(before_version(b"0050E-3\nPrologix GPIB 6.1\r\n", b"Prologix GPIB 6.1"), Some(8));
        assert_eq!(before_version(b"Prologix GPIB 6.1\r\n", b"Prologix GPIB 6.1"), Some(0));
        assert_eq!(before_version(b"0050E-3\n", b"Prologix GPIB 6.1"), None);
        assert_eq!(before_version(b"0050E-3\nPrologix GPIB 6.1", b"Prologix GPIB 6.1"), None);
    }

    #[cfg(unix)]
    const VERSION: &str = "GPIB-USB 6.1";

    /// An adapter that does what `line` says with every line it gets.
    #[cfg(unix)]
    fn adapter(mut line: impl FnMut(&str, &mut Port) + Send + 'static) -> Prologix {
        let (mut far, near) = Port::pair().unwrap();
        std::thread::spawn(move || {
            let (mut text, mut byte) = (String::new(), [0u8]);
            loop {
                match far.read(&mut byte) {
                    Ok(1) if byte[0] != b'\n' => text.push(byte[0] as char),
                    Ok(1) => line(&std::mem::take(&mut text), &mut far),
                    Err(e) if e.kind() != ErrorKind::TimedOut => return, // the test is over
                    _ => {}
                }
            }
        });
        Prologix { version: VERSION.into(), ..Prologix::on(near, String::new()) }
    }

    /// The adapter is a file that points to a terminal. When that's closed, it's as if the plug was pulled. (On a Mac, a terminal can't be opened
    /// with a speed.)
    #[cfg(target_os = "linux")]
    #[test]
    fn an_unplugged_adapter_comes_back() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        use std::sync::Arc;
        let place = std::env::temp_dir().join(format!("easyate-plug-{}", std::process::id()));
        let plug_in = |answer: &'static str| {
            let (mut far, near) = Port::pair().unwrap();
            let _ = std::fs::remove_file(&place);
            std::os::unix::fs::symlink(near.name().unwrap(), &place).unwrap();
            let plugged = Arc::new(AtomicBool::new(true));
            let still = plugged.clone();
            std::thread::spawn(move || {
                let (_near, mut text, mut byte) = (near, String::new(), [0u8]);
                while still.load(SeqCst) {
                    match far.read(&mut byte) {
                        Ok(1) if byte[0] != b'\n' => text.push(byte[0] as char),
                        Ok(1) => match &std::mem::take(&mut text)[..] {
                            "++ver" => far.write_all(format!("{VERSION}\r\n").as_bytes()).unwrap(),
                            "++read eoi" => far.write_all(format!("{answer}\n").as_bytes()).unwrap(),
                            _ => {}
                        },
                        _ => {}
                    }
                }
            });
            plugged
        };
        let first = plug_in("before");
        let mut p = Prologix::open_port(place.to_str().unwrap()).and_then(Prologix::setup).unwrap();
        let ask = |p: &mut Prologix| p.addr(8).and_then(|()| p.query("CF?"));
        assert!(ask(&mut p).unwrap() == "before" && !p.came_back());
        first.store(false, SeqCst);
        sleep(Duration::from_millis(100));
        std::fs::remove_file(&place).unwrap();
        for _ in 0..5 {
            assert!(ask(&mut p).unwrap_err().starts_with(GONE) && !p.came_back());
            sleep(Duration::from_millis(30));
        }
        let second = plug_in("after");
        sleep(LOOK_AGAIN);
        assert_eq!(ask(&mut p).unwrap(), "after");
        assert!(p.came_back() && !p.came_back());
        second.store(false, SeqCst);
        std::fs::remove_file(&place).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn carries_on_after_a_standstill() {
        standstill(false);
    }

    /// The way it is on Windows.
    #[cfg(unix)]
    #[test]
    fn carries_on_after_a_standstill_with_versions() {
        standstill(true);
    }

    #[cfg(unix)]
    fn standstill(push: bool) {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        static NOW: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
        let stuck_now = &NOW[usize::from(push)];
        // with an analyzer that repeats every question. While that takes nothing, the adapter does nothing either
        let mut asked = String::new();
        let mut p = adapter(move |line, far| {
            while stuck_now.load(SeqCst) {
                sleep(Duration::from_millis(5));
            }
            match line {
                "++ver" => far.write_all(format!("{VERSION}\r\n").as_bytes()).unwrap(),
                "++read eoi" => far.write_all(format!("{asked}\n").as_bytes()).unwrap(),
                l if l.starts_with("++") => {}
                l => asked = l.into(),
            }
        });
        p.push = push;
        let mut ask = |q: &str| p.addr(8).and_then(|()| p.query(q));
        assert_eq!(ask("CF?").unwrap(), "CF?");
        stuck_now.store(true, SeqCst);
        assert_eq!(ask("SP?").unwrap_err(), STUCK);
        let t = Instant::now();
        assert_eq!(ask("FA?").unwrap_err(), STUCK);
        assert!(t.elapsed() < GIVE_UP); // from now on, it says so at once
        stuck_now.store(false, SeqCst);
        // the late answers don't pass for new ones
        for q in ["FB?", "RL?"] {
            assert_eq!(ask(q).unwrap(), q);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_rest_of_an_earlier_answer_is_no_version() {
        let pieces: [&[&[u8]]; 5] = [
            &[],
            &[&[0; 70], b"\x1b*b70W\x00\x01\n", b"\x0c\x1b*rB"],
            &[b"PD  860,   30;\r\n", b"IN;SP0;PU0,0;\r\n0\n"],
            &[&[1, 0x90, 1, 0x91]],
            &[b"GPIB-USB 6.1\r\n"],
        ];
        for rest in pieces {
            let mut rest = Some(rest);
            let p = adapter(move |line, far| {
                if line == "++ver" {
                    for piece in rest.take().unwrap_or_default() {
                        far.write_all(piece).unwrap();
                        sleep(Duration::from_millis(30));
                    }
                    far.write_all(format!("{VERSION}\r\n").as_bytes()).unwrap();
                }
            });
            assert_eq!(p.setup().unwrap().version, VERSION);
        }
        let other = adapter(|_, far| far.write_all(b"$GPGGA,1,2*47\r\n").unwrap());
        assert!(other.setup().err().unwrap().contains("not a Prologix"));
    }

    #[cfg(unix)]
    #[test]
    fn a_long_answer_comes_in_pieces() {
        let mut dead = false;
        let mut p = adapter(move |line, far| match line {
            "++read" | "++read eoi" => {
                for piece in 1..=3u8 {
                    far.write_all(&[piece, b'\n', 0x1b, 0].repeat(500)).unwrap();
                    sleep(Duration::from_millis(30));
                }
                dead = line == "++read eoi";
            }
            "++ver" if !dead => far.write_all(format!("{VERSION}\r\n").as_bytes()).unwrap(),
            _ => {}
        });
        let mut had = vec![];
        let all = p.read_all(true, &mut |b| had.push(b.len())).unwrap();
        assert_eq!((all.len(), &all[..4], &all[5996..]), (6000, &[1, b'\n', 0x1b, 0][..], &[3, b'\n', 0x1b, 0][..]));
        assert!(had.len() >= 3 && had.is_sorted() && had.last() == Some(&6000), "{had:?}");
        // the end never comes
        assert_eq!(p.read_all(false, &mut |_| {}).unwrap_err(), STUCK);
        assert_eq!(p.behind, 1);
    }

    #[test]
    fn escapes_prologix_specials() {
        assert_eq!(escape("RE+5DB").unwrap(), b"RE\x1b+5DB");
        assert_eq!(escape("A\r\n\x1b").unwrap(), b"A\x1b\r\x1b\n\x1b\x1b");
        assert!(escape("50Ω").is_err());
    }
}
