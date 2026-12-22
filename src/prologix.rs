//! Minimal Prologix GPIB-USB controller transport (Linux, Windows, macOS).
use serialport::{ClearBuffer, SerialPort, SerialPortType};
use std::io::{ErrorKind, Read, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;

/// What the analyzer driver needs from a GPIB controller. Tests use a simulated one.
pub trait Bus: Send {
    fn addr(&mut self, a: u8) -> Res<()>;
    fn write(&mut self, s: &str) -> Res<()>;
    fn query(&mut self, s: &str) -> Res<String>;
    /// Like `query`, then hands the front panel back as fast as possible.
    fn query_and_release(&mut self, s: &str) -> Res<String> {
        let r = self.query(s)?;
        self.local()?;
        Ok(r)
    }
    /// Read `n` bytes of data and the line feed after them.
    fn read_raw(&mut self, n: usize) -> Res<Vec<u8>>;
    fn spoll(&mut self) -> Res<Option<u8>>;
    fn local(&mut self) -> Res<()>;
    fn name(&self) -> String;
}

#[cfg(unix)]
type Port = serialport::TTYPort;
#[cfg(windows)]
type Port = serialport::COMPort;

pub struct Prologix {
    port: Port,
    name: String,
    version: String,
    addr: Option<u8>,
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

fn latin1(b: &[u8]) -> String {
    b.iter().map(|&b| b as char).collect()
}

/// If `buf` ends with the adapter's version line, how many bytes came before it.
fn before_version(buf: &[u8], version: &[u8]) -> Option<usize> {
    let line = buf.strip_suffix(b"\n")?.trim_ascii_end();
    line.strip_suffix(version).map(<[u8]>::len)
}

/// The adapter's USB chip holds a short reply back for 16 ms in case more follows. Ask the driver for 1 ms:
/// a question then takes 5 ms instead of 16. If it doesn't work, things are only slower.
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
const PATIENCE: Duration = Duration::from_secs(2);
const GIVE_UP: Duration = Duration::from_secs(20);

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
            "No Prologix adapter found. Is it plugged in?".into()
        } else {
            format!("No Prologix adapter found. Tried:\n  {}", tried.join("\n  "))
        })
    }

    fn open_port(name: &str) -> Res<Self> {
        let port = serialport::new(name, 115_200) // the USB Prologix ignores the baud rate
            .timeout(Duration::from_millis(50))
            .open_native()
            .map_err(|e| format!("{name}: {e}"))?;
        let _ = port.clear(ClearBuffer::All);
        Ok(Self { port, name: name.into(), version: String::new(), addr: None })
    }

    fn setup(mut self) -> Res<Self> {
        // Identify first: don't send settings to some other device that uses the same USB chip.
        self.drain()?;
        self.send(b"++ver")?;
        let buf = self.read_until(vec![], PATIENCE, |b| b.ends_with(b"\n"))?;
        self.version = latin1(&buf).trim().to_string();
        if !self.version.to_uppercase().contains("GPIB") {
            return Err(format!("{}: not a Prologix GPIB adapter", self.name));
        }
        #[cfg(target_os = "linux")]
        low_latency(&self.port);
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
        Ok(self)
    }

    fn send(&mut self, bytes: &[u8]) -> Res<()> {
        let mut line = bytes.to_vec();
        line.push(b'\n');
        self.port.write_all(&line).map_err(|e| format!("adapter write failed: {e}"))
    }

    fn cmd(&mut self, s: &str) -> Res<()> {
        self.send(s.as_bytes())?;
        sleep(Duration::from_millis(10));
        Ok(())
    }

    fn drain(&mut self) -> Res<()> {
        self.port.clear(ClearBuffer::Input).map_err(|e| format!("adapter: {e}"))
    }

    /// Add to `buf` until `done(buffer)` or the timeout. Returns whatever arrived.
    fn read_until(&mut self, mut buf: Vec<u8>, timeout: Duration, done: impl Fn(&[u8]) -> bool) -> Res<Vec<u8>> {
        let end = Instant::now() + timeout;
        let mut chunk = [0u8; 4096];
        while !done(&buf) && Instant::now() < end {
            match self.port.read(&mut chunk) {
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(format!("adapter read failed: {e}")),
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
        let ver = self.version.clone().into_bytes();
        let buf = self.read_until(buf, GIVE_UP, |b| before_version(b, &ver).is_some())?;
        match before_version(&buf, &ver) {
            Some(n) => Ok(buf[..n].to_vec()),
            None => Err("the GPIB adapter stopped answering. Unplug it, plug it back in and restart this program".into()),
        }
    }

    fn read_line(&mut self) -> Res<String> {
        Ok(latin1(&self.receive(|b| b.ends_with(b"\n"))?).trim().to_string())
    }

    fn ask_adapter(&mut self, s: &str) -> Res<String> {
        self.drain()?;
        self.send(s.as_bytes())?;
        self.read_line()
    }
}

impl Bus for Prologix {
    fn addr(&mut self, a: u8) -> Res<()> {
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
        self.read_line()
    }

    fn query_and_release(&mut self, s: &str) -> Res<String> {
        self.drain()?;
        self.write(s)?;
        self.send(b"++read eoi")?;
        self.send(b"++loc")?; // done in order, so there's no need to wait for the reply to reach us
        self.read_line()
    }

    fn read_raw(&mut self, n: usize) -> Res<Vec<u8>> {
        self.drain()?;
        self.send(b"++read eoi")?;
        // wait for the line feed as well, or it could pass for the reply to the next question
        self.receive(|b| b.len() > n)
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

    #[test]
    fn escapes_prologix_specials() {
        assert_eq!(escape("RE+5DB").unwrap(), b"RE\x1b+5DB");
        assert_eq!(escape("A\r\n\x1b").unwrap(), b"A\x1b\r\x1b\n\x1b\x1b");
        assert!(escape("50Ω").is_err());
    }
}
