//! The USB adapters Agilent (Keysight) 82357A and 82357B, and copies of them, on Linux. They don't look like a serial port: they
//! have messages of their own. No other GPIB software is needed.
//!
//! Most of them forget their firmware when they're unplugged, and wait for it when they're plugged in. It's Agilent's, so it can't
//! come with EasyATE. If the file is there, it's sent to the adapter. docs/GPIB.md tells where it goes.
//!
//! The BEIMING S82357 is a copy with a firmware of its own, which it keeps. It's strict:
//! - It sets itself up. It has the address 21 on the bus, and that can't be changed.
//! - "No secondary address" is 0xFF, not 0. Data has the flags 3 (the last byte with the end mark) or 2, commands 0x1C, and a serial
//!   poll is reading with 0x0A. It confirms any other message, doesn't carry it out, and then does so forever.
//! - A message is for one register. It really knows only the auxiliary command register and the bus lines.
//! - An answer comes in packets of 511 bytes, which the computer takes for its end. So it has to be read in smaller parts.
//! - It addresses the analyzer for the first part only, and goes on reading until an end mark came. If a program is ended before,
//!   the next one's first question gets no answer, until the adapter begins anew.
//! - While it sends, it hears nothing. Without a device on the cable, that's forever.
//!
//! It's also slow, and can't read on behind an end mark. That can be helped, see agilent/beiming.rs.
mod beiming;

use crate::prologix::{latin1, Bus, Res, GIVE_UP, GONE, LOOK_AGAIN, PATIENCE, STARTS, STUCK};
use std::io::{self, ErrorKind};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

const MAKER: u16 = 0x0957;
/// Without their firmware, they have other numbers.
const A: u16 = 0x0107;
const A_EMPTY: u16 = 0x0007;
const B: u16 = 0x0718;
const B_EMPTY: u16 = 0x0518;

// messages
const WRITE: u8 = 1;
const READ: u8 = 3;
const SET: u8 = 4;
const GET: u8 = 5;
// how to write
const WITH_END: u8 = 1;
const SLOW_START: u8 = 2;
const SLOW: u8 = 4;
const AS_COMMANDS: u8 = 0x10;
// how to read
const UP_TO_END: u8 = 1;
// the adapter doesn't send any addresses: that has been done
const GO_ON_READING: u8 = 2;
const GO_ON_WRITING: u8 = 8;
/// What the last byte of an answer says: the analyzer has sent its end mark, or as many bytes have come as were asked for.
const END: u8 = 1;
const COUNT: u8 = 0x20;
/// What the adapter tells by itself: something is written.
const WRITTEN: u8 = 2;

// registers of its GPIB chip (a TMS9914), and from 10 on, of the adapter
const BUS: u8 = 3;
const AUX: u8 = 3;
const HARDWARE: u8 = 10;
const SOMEBODY: u8 = 0x30;
// commands for AUX
const STANDBY: u8 = 0x0B;
const TAKE_CONTROL: u8 = 0x0C;

const ABORT: u16 = 0xA0;
/// While its processor stands still, the USB chip itself takes this request to write to its memory.
const MEMORY: u8 = 0xA0;

/// How long to wait for an answer or for the next part of it.
const SILENCE: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_millis(1500) };
/// So many bytes at a time. A trace with its settings fits.
const PART: usize = 4096;
/// For a copy.
const SMALL_PART: usize = 500;
/// What a copy wants instead of the flags above.
const NONE: u8 = 0xFF;
const COPY_COMMANDS: u8 = 0x1C;
const COPY_DATA: u8 = 2;
const COPY_POLL: u8 = 0x0A;
const COPY_ABORT: u16 = 0xC1;
/// Only with our changes.
const COPY_READ_ON: u8 = 3;
/// Looking for a device before each message would take longer than the message.
const HEARD: Duration = Duration::from_millis(300);
const SOON: Duration = Duration::from_secs(1);

/// The four ways to talk to it. Tests have others.
trait Usb: Send {
    fn send(&mut self, b: &[u8], wait: Duration) -> io::Result<()>;
    fn receive(&mut self, most: usize, wait: Duration) -> io::Result<Vec<u8>>;
    /// What it tells by itself.
    fn told(&mut self, wait: Duration) -> io::Result<Vec<u8>>;
    /// Bit 7 of `kind` is set if it's to fill `b`.
    fn control(&mut self, kind: u8, request: u8, value: u16, index: u16, b: &mut [u8]) -> io::Result<()>;
    /// Its processor has begun anew and counts its packets from the start. So this side has to do the same.
    fn count_anew(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// ---------- USB on Linux ----------

#[repr(C)]
struct Control {
    kind: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    ms: u32,
    data: *mut u8,
}

#[repr(C)]
struct Bulk {
    endpoint: u32,
    length: u32,
    ms: u32,
    data: *mut u8,
}

#[repr(C)]
struct Driver {
    interface: i32,
    code: i32,
    data: *mut u8,
}

/// The number of a request to the kernel, as in its asm/ioctl.h. Bit 0 of `way`: it reads what's there, bit 1: it changes it.
const fn code(way: u32, number: u32, size: usize) -> u32 {
    way << 30 | (size as u32) << 16 | (b'U' as u32) << 8 | number
}

struct Plug {
    fd: OwnedFd,
    out: u32,
    tells: u32,
}

impl Plug {
    fn open(node: &Path, out: u32, tells: u32) -> io::Result<Self> {
        let path = std::ffi::CString::new(node.to_string_lossy().as_bytes())?;
        // SAFETY: the path ends with a zero, and the descriptor is new and belongs to nobody else
        let fd = unsafe {
            let fd = libc::open(path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            OwnedFd::from_raw_fd(fd)
        };
        Ok(Self { fd, out, tells })
    }

    /// The kernel may have a driver for it that nobody uses. It goes back to that when this program ends.
    fn claim(&self) -> io::Result<()> {
        let _ = self.driver(22);
        self.ask(code(2, 15, 4), &mut 0u32).map(|_| ())
    }

    fn let_go(&self) {
        let _ = self.ask(code(2, 16, 4), &mut 0u32);
        let _ = self.driver(23);
    }

    fn driver(&self, what: u32) -> io::Result<i32> {
        self.ask(code(3, 18, size_of::<Driver>()), &mut Driver { interface: 0, code: code(0, what, 0) as i32, data: std::ptr::null_mut() })
    }

    fn ask<T>(&self, request: u32, about: &mut T) -> io::Result<i32> {
        // SAFETY: the request has the size of `about` in it, and what that points to lives until this returns
        let n = unsafe { libc::ioctl(self.fd.as_raw_fd(), request as _, std::ptr::from_mut(about)) };
        if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n) }
    }

    fn bulk(&self, endpoint: u32, b: &mut [u8], wait: Duration) -> io::Result<usize> {
        let ms = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX).max(1); // 0 would be forever
        self.ask(code(3, 2, size_of::<Bulk>()), &mut Bulk { endpoint, length: b.len() as u32, ms, data: b.as_mut_ptr() }).map(|n| n as usize)
    }
}

impl Usb for Plug {
    fn send(&mut self, b: &[u8], wait: Duration) -> io::Result<()> {
        self.bulk(self.out, &mut b.to_vec(), wait).map(|_| ())
    }
    fn receive(&mut self, most: usize, wait: Duration) -> io::Result<Vec<u8>> {
        let mut b = vec![0; most];
        let n = self.bulk(0x82, &mut b, wait)?;
        b.truncate(n);
        Ok(b)
    }
    fn told(&mut self, wait: Duration) -> io::Result<Vec<u8>> {
        let mut b = vec![0; 8];
        let n = self.bulk(self.tells, &mut b, wait)?;
        b.truncate(n);
        Ok(b)
    }
    fn control(&mut self, kind: u8, request: u8, value: u16, index: u16, b: &mut [u8]) -> io::Result<()> {
        let n = self.ask(code(3, 0, size_of::<Control>()), &mut Control { kind, request, value, index, length: b.len() as u16, ms: 1000, data: b.as_mut_ptr() })?;
        if n as usize == b.len() { Ok(()) } else { Err(ErrorKind::UnexpectedEof.into()) }
    }
    fn count_anew(&mut self) -> io::Result<()> {
        self.let_go();
        self.claim()
    }
}

impl Drop for Plug {
    fn drop(&mut self) {
        self.let_go();
    }
}

// ---------- which ones are there ----------

#[derive(Clone, Debug, PartialEq)]
struct Found {
    /// Where it's plugged in, such as 1-3. That stays the same while it starts anew.
    place: String,
    node: PathBuf,
    product: u16,
    /// Not made by Agilent.
    copy: bool,
}

impl Found {
    fn name(&self) -> String {
        let maker = if self.copy { "82357 copy" } else if matches!(self.product, A | A_EMPTY) { "Agilent 82357A" } else { "Agilent 82357B" };
        format!("{maker} (USB {})", self.place)
    }

    fn waits_for_firmware(&self) -> bool {
        matches!(self.product, A_EMPTY | B_EMPTY)
    }
}

fn all(devices: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = std::fs::read_dir(devices).into_iter().flatten().flatten().filter_map(|e| {
        let read = |name: &str| Some(std::fs::read_to_string(e.path().join(name)).ok()?.trim().to_string());
        let id = |name: &str| u16::from_str_radix(&read(name)?, 16).ok();
        let number = |name: &str| read(name)?.parse::<u16>().ok();
        let product = id("idProduct").filter(|p| id("idVendor") == Some(MAKER) && [A, A_EMPTY, B, B_EMPTY].contains(p))?;
        // one that waits for its firmware may not tell who made it
        let maker = read("manufacturer").unwrap_or_default().to_lowercase();
        Some(Found {
            place: e.file_name().to_string_lossy().into_owned(),
            node: format!("/dev/bus/usb/{:03}/{:03}", number("busnum")?, number("devnum")?).into(),
            product,
            copy: !maker.is_empty() && !["agilent", "keysight"].iter().any(|m| maker.contains(m)),
        })
    }).collect();
    found.sort_by(|a, b| a.place.cmp(&b.place));
    found
}

fn plugged_in() -> Vec<Found> {
    all(Path::new("/sys/bus/usb/devices"))
}

/// Whether this is the name of a place on USB, such as 1-3 or 3-1.4, and not of a serial port.
pub fn is_place(port: &str) -> bool {
    port.split_once('-').is_some_and(|(bus, rest)| !bus.is_empty() && !rest.is_empty() && bus.bytes().all(|c| c.is_ascii_digit()) && rest.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
}

// ---------- firmware ----------

/// Intel HEX: pieces of up to 512 bytes, and where each of them goes.
fn pieces(text: &str) -> Option<Vec<(u16, Vec<u8>)>> {
    let mut out: Vec<(u16, Vec<u8>)> = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let hex = line.strip_prefix(':').filter(|h| h.is_ascii() && h.len() % 2 == 0)?;
        let b: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect::<Option<_>>()?;
        if b.len() < 5 || b.len() != usize::from(b[0]) + 5 || b.iter().fold(0u8, |sum, x| sum.wrapping_add(*x)) != 0 {
            return None;
        }
        let (at, data) = (u16::from_be_bytes([b[1], b[2]]), &b[4..b.len() - 1]);
        match b[3] {
            0 => match out.last_mut() {
                Some((from, piece)) if usize::from(*from) + piece.len() == usize::from(at) && piece.len() + data.len() <= 512 => piece.extend(data),
                _ => out.push((at, data.to_vec())),
            },
            1 => return (!out.is_empty()).then_some(out),
            _ => return None,
        }
    }
    None // it was cut off
}

fn firmware(product: u16, folders: &[PathBuf]) -> Res<Vec<(u16, Vec<u8>)>> {
    let name = if product == A_EMPTY { "82357a_fw.hex" } else { "measat_releaseX1.8.hex" };
    let file = folders.iter().map(|f| f.join(name)).find(|f| f.is_file()).ok_or_else(|| {
        format!("the adapter needs its firmware first, the file {name}. Put it into the folder {}. docs/GPIB.md tells where to get it", folders.first().map_or_else(String::new, |f| f.display().to_string()))
    })?;
    std::fs::read_to_string(&file).ok().and_then(|t| pieces(&t)).ok_or_else(|| format!("{} is damaged, or not the firmware of the adapter", file.display()))
}

/// Into its working memory, and start it. That keeps it until it's unplugged.
fn load(usb: &mut dyn Usb, stop: u16, program: &[(u16, Vec<u8>)]) -> io::Result<()> {
    usb.control(0x40, MEMORY, stop, 0, &mut [1])?;
    for (at, b) in program {
        usb.control(0x40, MEMORY, *at, 0, &mut b.clone())?;
    }
    for (at, b) in program {
        let mut there = vec![0; b.len()];
        usb.control(0xC0, MEMORY, *at, 0, &mut there)?;
        if there != *b {
            return Err(io::Error::other("its firmware didn't arrive in one piece"));
        }
    }
    let _ = usb.control(0x40, MEMORY, stop, 0, &mut [0]); // it may be gone before it answers
    Ok(())
}

/// The register that stops the processor.
fn stop_register(product: u16) -> u16 {
    if matches!(product, A | A_EMPTY) { 0x7F92 } else { 0xE600 }
}

fn trouble(name: &str, e: &io::Error) -> String {
    match e.kind() {
        ErrorKind::PermissionDenied => format!("{name}: this computer doesn't let you use it yet. docs/GPIB.md has the line that changes that (\"Agilent 82357A and 82357B\")"),
        ErrorKind::ResourceBusy => format!("{name}: another program uses it"),
        _ => format!("{name}: {e}"),
    }
}

/// Load its firmware. Then it unplugs itself, so to speak, and comes back as another device.
fn begin_anew(found: &Found, folders: &[PathBuf]) -> Res<Found> {
    let name = found.name();
    let program = firmware(found.product, folders)?;
    let mut plug = Plug::open(&found.node, 0, 0).map_err(|e| trouble(&name, &e))?;
    load(&mut plug, stop_register(found.product), &program).map_err(|e| trouble(&name, &e))?;
    drop(plug);
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        sleep(Duration::from_millis(200));
        // it's there a moment before everybody may use it
        if let Some(f) = plugged_in().into_iter().find(|f| f.place == found.place && f.node != found.node && Plug::open(&f.node, 0, 0).is_ok()) {
            return Ok(f);
        }
    }
    Err(format!("{name}: it has its firmware, but didn't start. Unplug it, and plug it in again"))
}

/// Give it its firmware if it waits for that, and open it.
fn start(mut found: Found, folders: &[PathBuf]) -> Res<(Found, Box<dyn Usb>)> {
    let name = found.name();
    for _ in 0..3 { // the 82357B wants it twice
        if !found.waits_for_firmware() {
            break;
        }
        found = begin_anew(&found, folders)?;
    }
    if found.waits_for_firmware() {
        return Err(format!("{name}: it didn't take its firmware. Unplug it, and plug it in again"));
    }
    let (out, tells) = if found.product == A { (4, 0x86) } else { (6, 0x88) };
    let plug = Plug::open(&found.node, out, tells).and_then(|p| p.claim().map(|()| p)).map_err(|e| trouble(&found.name(), &e))?;
    Ok((found, Box::new(plug)))
}

// ---------- the adapter ----------

pub struct Agilent {
    /// None while it's unplugged.
    usb: Option<Box<dyn Usb>>,
    found: Found,
    folders: Vec<PathBuf>,
    addr: u8,
    /// The analyzer took nothing the last time.
    stuck: bool,
    /// An answer came in full, so a copy isn't at an old one any more.
    clean: bool,
    /// When a copy last had a device on its cable.
    heard: Option<Instant>,
    /// A copy with our changes in its program.
    quick: bool,
    /// The last part was as long as asked for, so there's more. Otherwise there was an end mark, or a pause.
    full: bool,
    delay: Duration,
    looked: Option<Instant>,
    why: String,
    back: bool,
}

/// Where the firmware can be: in the folder `firmware` with your other files, or where Linux-GPIB has it.
pub fn folders(data: &Path) -> Vec<PathBuf> {
    [data.join("firmware")].into_iter().chain(["/usr/local/share/usb/agilent_82357a", "/usr/share/usb/agilent_82357a"].map(PathBuf::from)).collect()
}

/// All that are plugged in, or the one at that place. The first one with something on its cable comes first, and `true` with it. None if there are none.
pub fn open(place: Option<&str>, folders: &[PathBuf]) -> Option<Res<(Agilent, bool)>> {
    let (mut other, mut why) = (None, vec![]);
    for f in plugged_in().into_iter().filter(|f| place.is_none_or(|p| f.place == p)) {
        match Agilent::open(f, folders).and_then(|mut a| Ok((a.hears()?, a))) {
            Ok((true, a)) => return Some(Ok((a, true))),
            Ok((false, a)) => other = other.or(Some(a)),
            Err(e) => why.push(e),
        }
    }
    match other {
        Some(a) => Some(Ok((a, false))),
        None if why.is_empty() => None,
        None => Some(Err(why.join("\n  "))),
    }
}

/// The adapter that takes the place of the one that is gone: what is plugged in there now, or any other with something on its cable.
fn back_again<T>(mut there: Vec<Found>, place: &str, mut open: impl FnMut(Found) -> Res<(bool, T)>) -> Res<T> {
    there.sort_by_key(|f| f.place != place);
    let mut why = GONE.to_string();
    for f in there {
        let same = f.place == place;
        match open(f) {
            Ok((hears, a)) if same || hears => return Ok(a),
            Err(e) if same => why = if e.starts_with(GONE) { STARTS.into() } else { e },
            _ => {}
        }
    }
    Err(why)
}

impl Agilent {
    fn open(found: Found, folders: &[PathBuf]) -> Res<Self> {
        let (found, usb) = start(found, folders)?;
        Self::on(usb, found, folders.to_vec())
    }

    fn on(usb: Box<dyn Usb>, found: Found, folders: Vec<PathBuf>) -> Res<Self> {
        let mut a = Self { usb: Some(usb), found, folders, addr: 0, stuck: false, clean: false, delay: Duration::MAX, looked: None, why: GONE.into(), back: false, heard: None, quick: false, full: false };
        let mut changed = false;
        if a.found.copy {
            let (program, stopped) = a.io(|u| beiming::quicken(u, stop_register(B)))?.unwrap_or((beiming::Program::Slow, true));
            (a.quick, changed) = (program == beiming::Program::Quick, stopped);
        }
        if changed {
            a.restart()?;
        } else if a.setup().is_err() {
            // the last program was ended by force, and it's still at something
            if !a.found.copy {
                a.abort(false)?;
                a.abort(true)?;
            }
            a.forget_received()?;
            if a.setup().is_err() {
                a.restart()?;
            }
        }
        for _ in 0..3 {
            let t = Instant::now();
            a.get(BUS)?;
            a.delay = a.delay.min(t.elapsed());
        }
        Ok(a)
    }

    fn usb(&mut self) -> Res<&mut dyn Usb> {
        match &mut self.usb {
            Some(u) => Ok(&mut **u),
            None => Err(GONE.into()),
        }
    }

    /// Something went wrong that isn't just a timeout: it's unplugged, or as good as that.
    fn gone(&mut self, e: &io::Error) -> String {
        (self.usb, self.looked, self.why) = (None, Some(Instant::now()), GONE.into());
        format!("{GONE} ({}: {e})", self.found.name())
    }

    /// Ok(None) if the time is up.
    fn io<T>(&mut self, f: impl FnOnce(&mut dyn Usb) -> io::Result<T>) -> Res<Option<T>> {
        match f(self.usb()?) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == ErrorKind::TimedOut => Ok(None),
            Err(e) => Err(self.gone(&e)),
        }
    }

    fn message(&mut self, b: &[u8]) -> Res<Vec<u8>> {
        self.io(|u| u.send(b, SOON))?;
        let a = self.io(|u| u.receive(512, SOON))?.unwrap_or_default(); // room for a whole packet: it can be one that the last program left there
        if a.len() >= 2 && a[0] == !b[0] && a[1] == 0 { Ok(a[2..].to_vec()) } else { Err(format!("{}: the adapter doesn't answer. Unplug it, and plug it in again", self.found.name())) }
    }

    /// One register at a time, see at the top.
    fn set(&mut self, register: u8, value: u8) -> Res<()> {
        self.message(&[SET, 1, register, value]).map(|_| ())
    }

    fn get(&mut self, register: u8) -> Res<u8> {
        self.message(&[GET, 1, register])?.first().copied().ok_or_else(|| "the adapter's answer was empty".into())
    }

    fn setup(&mut self) -> Res<()> {
        self.forget_told()?;
        if self.found.copy {
            self.get(BUS)?; // it wants to be asked something first
            self.set(AUX, 0x8F)?; // clear the interface of everything on the bus
            sleep(Duration::from_millis(1));
            self.set(AUX, 0x0F)?;
            return self.set(AUX, 0x90); // remote control on
        }
        self.set(11, 0x20)?; // light
        self.set(12, 1)?; // everything as after power-on
        sleep(Duration::from_millis(5));
        for v in [0x05, 0x04, 0x0A, 0x09, 0x18, 0x01, 0x0E, 0x15, 0x17] {
            self.set(AUX, v)?; // all special modes off
        }
        // the adapter's time between bytes: 0.8 µs. Its own address: 0. No polls. It tells when something is written
        for (register, value) in [(14, 38), (4, 0), (6, 0), (5, 0), (13, 1), (0, 0x30), (1, 0), (AUX, 0), (11, 1)] {
            self.set(register, value)?;
        }
        self.set(AUX, 0x11)?;
        let h = self.get(HARDWARE)?;
        self.set(HARDWARE, h | 7)?; // it's the controller
        self.set(AUX, 0x8F)?; // clear the interface of everything on the bus
        sleep(Duration::from_millis(1));
        self.set(AUX, 0x0F)?;
        self.set(AUX, 0x90) // remote control on
    }

    /// If something was ended, what it tells about that is still waiting, and would pass for the next message's.
    fn forget_told(&mut self) -> Res<()> {
        for _ in 0..20 {
            if self.io(|u| u.told(Duration::from_millis(5)))?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// The rest of an answer nobody waits for any more.
    fn forget_received(&mut self) -> Res<()> {
        for _ in 0..20 {
            if self.io(|u| u.receive(PART + 1, Duration::from_millis(20)))?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Its processor begins anew, with the firmware that it has.
    ///
    /// Only a copy can do that. The 82357A vanishes from USB then, also with its firmware loaded anew, until it's unplugged.
    fn restart(&mut self) -> Res<()> {
        if !self.found.copy {
            (self.usb, self.looked, self.why) = (None, Some(Instant::now()), format!("{}: the adapter doesn't answer. Unplug it, and plug it in again", self.found.name()));
            return Err(self.why.clone());
        }
        let stop = stop_register(self.found.product);
        for v in [1, 0] {
            self.io(|u| u.control(0x40, MEMORY, stop, 0, &mut [v]))?;
            sleep(Duration::from_millis(50));
        }
        // what is sent before it's ready can make it hang again
        sleep(if cfg!(test) { Duration::ZERO } else { Duration::from_millis(1500) });
        self.io(|u| u.count_anew())?;
        // some of them unplug themselves then, and that's fine, too: it comes back like any other
        let end = Instant::now() + 3 * SOON;
        loop {
            match self.setup() {
                Err(_) if self.usb.is_some() && Instant::now() < end => sleep(Duration::from_millis(100)),
                res => return res,
            }
        }
    }

    /// End what it's at. Returns what had come so far. A copy can only do that while it reads.
    fn abort(&mut self, reading: bool) -> Res<Vec<u8>> {
        if self.found.copy && !reading {
            self.restart()?;
            return Ok(vec![]);
        }
        let mut answer = [0; 2];
        let (value, index) = if self.found.copy { (COPY_ABORT, 0) } else { (ABORT, reading.into()) };
        if self.io(|u| u.control(0xC0, 4, value, index, &mut answer))?.is_none() {
            self.restart()?;
            return Ok(vec![]);
        }
        let mut b = if reading { self.io(|u| u.receive(PART + 1, SILENCE.min(Duration::from_millis(200))))?.unwrap_or_default() } else { vec![] };
        b.pop(); // that's no byte of the answer, but tells how it ended
        Ok(b)
    }

    fn give(&mut self, b: &[u8], addr: u8, flags: u8) -> Res<()> {
        // see at the top. The cable can be pulled at any time
        if self.found.copy && self.heard.is_none_or(|at| at.elapsed() > HEARD) && !self.hears()? {
            self.stuck = true;
            return Err(STUCK.into());
        }
        self.heard = None;
        let end = Instant::now() + if self.stuck { PATIENCE } else { GIVE_UP };
        let (second, flags) = match flags {
            f if !self.found.copy => (0, f),
            f if f & AS_COMMANDS != 0 => (NONE, COPY_COMMANDS),
            f => (NONE, COPY_DATA | f & WITH_END),
        };
        let mut m = vec![WRITE, addr, second, flags];
        m.extend((b.len() as u32).to_le_bytes());
        m.extend(b);
        let mut taken = self.io(|u| u.send(&m, PATIENCE))?.is_some();
        while taken {
            let left = end.saturating_duration_since(Instant::now());
            match self.io(|u| u.told(left))? {
                Some(t) if t.first().is_some_and(|f| f & WRITTEN != 0) => {
                    // how it ended, and how many bytes were taken. If neither fits, that's about an earlier message
                    if t.len() < 6 || t[1] & COUNT != 0 && t[2..6] == (b.len() as u32).to_le_bytes() {
                        (self.stuck, self.heard) = (false, Some(Instant::now()));
                        return Ok(());
                    }
                }
                Some(_) => {}
                None => taken = false,
            }
        }
        self.stuck = true;
        self.abort(false)?;
        self.forget_told()?;
        Err(STUCK.into())
    }

    /// Commands for the interfaces on the bus, not for the analyzer itself.
    fn commands(&mut self, b: &[u8]) -> Res<()> {
        self.set(AUX, TAKE_CONTROL)?;
        self.give(b, 0, AS_COMMANDS | GO_ON_WRITING | SLOW | SLOW_START)
    }

    /// Whether there's a device on the cable. While it's told to take commands, it holds one or two of the lines. Which address it
    /// has can't be seen from here.
    fn hears(&mut self) -> Res<bool> {
        self.set(AUX, TAKE_CONTROL)?;
        sleep(Duration::from_micros(200));
        Ok(self.get(BUS)? & SOMEBODY != 0)
    }

    /// What comes next, and whether that's the end of the answer. Nothing, if nothing comes.
    fn part(&mut self, most: usize, goes_on: bool) -> Res<(Vec<u8>, bool)> {
        if !self.found.copy {
            let flags = UP_TO_END | if goes_on { GO_ON_READING } else { 0 };
            return self.read(most, if goes_on { 0 } else { self.addr }, 0, flags);
        }
        let behind = goes_on && !self.full && self.quick;
        let mut res = self.read(most, self.addr, NONE, if behind { COPY_READ_ON } else { UP_TO_END })?;
        if res.0.is_empty() && !behind {
            // it may still be at an answer that the last program didn't read to its end
            self.restart()?;
            if !self.clean {
                res = self.read(most, self.addr, NONE, UP_TO_END)?;
            }
        }
        self.clean |= !res.0.is_empty();
        Ok(res)
    }

    fn read(&mut self, most: usize, addr: u8, second: u8, flags: u8) -> Res<(Vec<u8>, bool)> {
        let mut m = vec![READ, addr, second, flags];
        m.extend((most as u32).to_le_bytes());
        m.push(b'\n');
        self.io(|u| u.send(&m, PATIENCE))?;
        match self.io(|u| u.receive(most + 1, SILENCE))? {
            Some(mut b) => {
                let how = b.pop().unwrap_or(0);
                self.full = how & (END | COUNT) == COUNT;
                Ok((b, how & END != 0 || how & COUNT == 0))
            }
            None => {
                let b = self.abort(true)?;
                self.full = false;
                let nothing = b.is_empty();
                Ok((b, nothing)) // if there was something, it may only have paused
            }
        }
    }

    /// Up to the analyzer's end mark. Empty or cut off if it didn't answer in time.
    fn receive(&mut self) -> Res<Vec<u8>> {
        let most = if self.found.copy { SMALL_PART } else { PART };
        let (mut all, mut ended) = self.part(most, false)?;
        while !ended {
            let next = self.part(most, true)?;
            ended = next.1;
            all.extend(next.0);
        }
        // without a cable, a copy says that everything was taken
        if all.is_empty() && !self.hears()? {
            self.stuck = true;
            return Err(STUCK.into());
        }
        Ok(all)
    }

    /// Look if it's plugged in again: at the same place, or anywhere else.
    fn come_back(&mut self) -> Res<()> {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
            return Err(self.why.clone());
        }
        let found = back_again(plugged_in(), &self.found.place, |f| Self::open(f, &self.folders).and_then(|mut a| Ok((a.hears()?, a))));
        self.looked = Some(Instant::now());
        match found {
            Ok(a) => *self = Self { addr: self.addr, back: true, ..a },
            Err(e) => {
                self.why.clone_from(&e);
                return Err(e);
            }
        }
        Ok(())
    }
}

impl Bus for Agilent {
    fn addr(&mut self, a: u8) -> Res<()> {
        // the driver calls this before everything it does
        if self.usb.is_none() {
            self.come_back()?;
        }
        self.addr = a;
        Ok(())
    }

    fn write(&mut self, s: &str) -> Res<()> {
        let b: Option<Vec<u8>> = s.chars().chain(['\n']).map(|c| u8::try_from(c as u32).ok()).collect();
        let b = b.ok_or("there's a character that can't be sent over GPIB")?;
        // a copy takes only one packet at once
        let mut parts = b.chunks(if self.found.copy { SMALL_PART - 100 } else { b.len() }).peekable();
        while let Some(part) = parts.next() {
            self.give(part, self.addr, SLOW_START | if parts.peek().is_none() { WITH_END } else { 0 })?;
        }
        Ok(())
    }

    fn query(&mut self, s: &str) -> Res<String> {
        self.write(s)?;
        Ok(latin1(&self.receive()?).trim_end_matches('\n').to_string())
    }

    fn query_and_release(&mut self, s: &str) -> Res<String> {
        let r = self.query(s)?;
        self.local()?;
        Ok(r.trim().into())
    }

    fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
        self.receive()
    }

    fn read_answer(&mut self, _: &dyn Fn(&[u8]) -> bool, release: bool) -> Res<Vec<u8>> {
        let b = self.receive()?;
        if release {
            self.local()?;
        }
        Ok(b)
    }

    fn read_all(&mut self, through: bool, seen: &mut dyn FnMut(&[u8])) -> Res<Vec<u8>> {
        let mut all = vec![];
        loop {
            let (b, ended) = self.part(256, !all.is_empty())?;
            let nothing = b.is_empty();
            all.extend(b);
            if nothing {
                return Ok(all);
            }
            seen(&all);
            if ended && !through {
                return Ok(all);
            }
        }
    }

    /// Without our changes, a copy addresses the analyzer again after an end mark. That fails if the analyzer goes on sending.
    fn reads_through(&self) -> bool {
        !self.found.copy || self.quick
    }

    fn spoll(&mut self) -> Res<Option<u8>> {
        if self.found.copy {
            return if self.hears()? { Ok(self.read(1, self.addr, NONE, COPY_POLL)?.0.first().copied()) } else { Err(STUCK.into()) };
        }
        self.commands(&[0x3F, 0x20, 0x18, 0x40 | self.addr])?; // it listens, and the analyzer tells its status
        self.set(AUX, STANDBY)?;
        let b = self.part(1, true)?.0;
        self.commands(&[0x19, 0x5F])?;
        Ok(b.first().copied())
    }

    fn local(&mut self) -> Res<()> {
        self.commands(&[0x3F, 0x20 | self.addr, 0x01])
    }

    fn name(&self) -> String {
        self.found.name()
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
    use crate::calwizard::lock;
    use crate::store::tests::Folder;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// An adapter with an analyzer that repeats what it's sent, `times` times, with its end mark only at the very end.
    #[derive(Default)]
    struct World {
        copy: bool,
        nobody: bool,
        deaf: bool,
        unplugged: bool,
        times: usize,
        /// What comes behind the first end mark.
        more: VecDeque<Vec<u8>>,
        // inside
        hung: bool,
        ready: VecDeque<Vec<u8>>,
        told: VecDeque<Vec<u8>>,
        asked: Vec<u8>,
        asked_last: Vec<u8>,
        /// The program before didn't read its answer to the end.
        old_answer: bool,
        quick: bool,
        at_end: bool,
        new_question: bool,
        answer: Vec<u8>,
        commands: Vec<Vec<u8>>,
        restarts: usize,
        told_rest: bool,
        memory: Vec<u8>,
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<World>>);

    impl Fake {
        fn plugged(&self) -> io::Result<std::sync::MutexGuard<'_, World>> {
            let w = lock(&self.0);
            if w.unplugged { Err(io::Error::from_raw_os_error(libc::ENODEV)) } else { Ok(w) }
        }
    }

    impl Usb for Fake {
        fn send(&mut self, b: &[u8], _: Duration) -> io::Result<()> {
            let mut w = self.plugged()?;
            if w.hung {
                return Ok(()); // its buffers take it, but nothing happens
            }
            match b[0] {
                SET => {
                    assert_eq!((b[1], b.len()), (1, 4));
                    assert!(!w.copy || b[2] == AUX);
                    w.ready.push_back(vec![!SET, 0]);
                }
                GET => {
                    assert_eq!((b[1], b.len()), (1, 3));
                    if w.copy && ![BUS, 14].contains(&b[2]) {
                        return Ok(()); // no answer, and goes on
                    }
                    let lines = if w.nobody { 0x81 } else { 0xA1 };
                    w.ready.push_back(vec![!GET, 0, lines]);
                }
                WRITE => {
                    let (flags, data) = (b[3], &b[8..]);
                    assert_eq!(b[4..8], (data.len() as u32).to_le_bytes());
                    let commands = if w.copy { flags == COPY_COMMANDS } else { flags & AS_COMMANDS != 0 };
                    if w.copy {
                        assert!(!w.nobody && b[2] == NONE && b.len() <= 512);
                        assert!([COPY_COMMANDS, COPY_DATA, COPY_DATA | WITH_END].contains(&flags));
                    }
                    if commands {
                        w.commands.push(data.to_vec());
                    } else if w.deaf {
                        w.hung = w.copy;
                        return Ok(());
                    } else {
                        assert_eq!(b[1], 8);
                        w.asked.extend(data);
                        if flags & WITH_END != 0 {
                            let asked = std::mem::take(&mut w.asked);
                            w.answer = asked[..asked.len() - 1].repeat(w.times);
                            w.answer.push(b'\n');
                            w.asked_last = asked;
                            w.new_question = true;
                        }
                    }
                    let mut t = vec![WRITTEN, 0x20];
                    t.extend(&b[4..8]);
                    w.told.push_back(vec![1]); // something else first, and something old
                    w.told.push_back(vec![WRITTEN, 0x20, 99, 0, 0, 0]);
                    w.told.push_back(t);
                }
                READ => {
                    let most = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
                    if w.copy {
                        assert_eq!((b[1], b[2]), (8, NONE));
                        // with our changes, it's told to read on behind an end mark, and only there
                        let behind = w.quick && w.at_end && !w.new_question;
                        assert_eq!(b[3], if behind { COPY_READ_ON } else { UP_TO_END });
                        w.new_question = false;
                        assert!(most < 511);
                        if w.old_answer {
                            return Ok(());
                        }
                    } else if b[3] & GO_ON_READING == 0 {
                        assert_eq!(b[1], 8);
                    }
                    if w.answer.is_empty() {
                        w.answer = w.more.pop_front().unwrap_or_default();
                    }
                    if w.answer.is_empty() {
                        return Ok(());
                    }
                    let n = most.min(w.answer.len());
                    let mut part: Vec<u8> = w.answer.drain(..n).collect();
                    w.at_end = w.answer.is_empty();
                    part.push(if w.at_end { END } else { COUNT });
                    w.ready.push_back(part);
                }
                other => panic!("message {other}"),
            }
            Ok(())
        }
        fn receive(&mut self, most: usize, _: Duration) -> io::Result<Vec<u8>> {
            let mut w = self.plugged()?;
            let mut b = w.ready.pop_front().ok_or(ErrorKind::TimedOut)?;
            if b.len() > most {
                if w.copy {
                    return Err(io::Error::from_raw_os_error(libc::EOVERFLOW)); // its packets have up to 512 bytes
                }
                let rest = b.split_off(most);
                w.ready.push_front(rest);
            }
            Ok(b)
        }
        fn told(&mut self, wait: Duration) -> io::Result<Vec<u8>> {
            if let Some(b) = self.plugged()?.told.pop_front() {
                return Ok(b);
            }
            sleep(wait);
            Err(ErrorKind::TimedOut.into())
        }
        fn control(&mut self, kind: u8, request: u8, value: u16, index: u16, b: &mut [u8]) -> io::Result<()> {
            let mut w = self.plugged()?;
            match (kind, request) {
                (0x40, MEMORY) if value >= 0x7F92 => {
                    if b == [0] {
                        w.restarts += 1;
                        (w.hung, w.old_answer) = (false, false);
                        w.ready.clear();
                    }
                }
                (0x40, MEMORY) => {
                    let (at, end) = (usize::from(value), usize::from(value) + b.len());
                    let size = w.memory.len().max(end);
                    w.memory.resize(size, 0);
                    w.memory[at..end].copy_from_slice(b);
                }
                (0xC0, MEMORY) => b.copy_from_slice(&w.memory[usize::from(value)..usize::from(value) + b.len()]),
                (0xC0, 4) => {
                    assert_eq!(value, if w.copy { COPY_ABORT } else { ABORT });
                    if index == 1 || w.copy {
                        let rest = if w.told_rest { &b"\x10"[..] } else { b"rest\x10" };
                        w.ready.push_back(rest.to_vec());
                        w.told_rest = true;
                    }
                }
                other => panic!("request {other:?}"),
            }
            Ok(())
        }
    }

    fn agilent(world: World) -> (Agilent, Arc<Mutex<World>>) {
        let found = Found { place: "9-9".into(), node: PathBuf::new(), product: if world.copy { B } else { A }, copy: world.copy };
        let world = Arc::new(Mutex::new(World { times: world.times.max(1), memory: vec![0; 0x2000], ..world }));
        let mut a = Agilent::on(Box::new(Fake(world.clone())), found, vec![]).unwrap();
        a.addr = 8;
        (a, world)
    }

    #[test]
    fn questions_and_long_answers() {
        for copy in [false, true] {
            let (mut a, w) = agilent(World { copy, ..World::default() });
            assert!(a.hears().unwrap());
            assert_eq!((a.query("CF?").unwrap(), lock(&w).asked_last.clone()), ("CF?".into(), b"CF?\n".to_vec()));
            assert_eq!(a.query_and_release("µ").unwrap(), "µ");
            assert_eq!(lock(&w).commands.last().unwrap(), &[0x3F, 0x28, 1]);
            assert!(a.write("Ω").is_err());
            // exactly one part, one byte more, and many
            for times in [PART / 2 - 1, PART / 2, 9 * PART] {
                lock(&w).times = times;
                a.write("ab").unwrap();
                assert_eq!(a.read_raw(0).unwrap(), [b"ab".repeat(times), b"\n".to_vec()].concat());
            }
            lock(&w).times = 1;
            assert_eq!((a.query("last").unwrap(), lock(&w).restarts), ("last".into(), 0));
        }
    }

    #[test]
    fn what_goes_on_behind_the_end_mark() {
        for (copy, quick) in [(false, false), (true, false), (true, true)] {
            let (mut a, w) = agilent(World { copy, quick, times: 200, ..World::default() });
            a.quick = quick;
            assert_eq!(a.reads_through(), !copy || quick);
            let more: Vec<Vec<u8>> = vec![vec![1; 700], vec![2; 3], vec![3; 256]];
            lock(&w).more = more.clone().into();
            let mut seen = vec![];
            a.write("PLT").unwrap();
            let first = a.read_all(false, &mut |b| seen.push(b.len())).unwrap();
            assert_eq!((first.len(), seen), (601, vec![256, 512, 601]));
            a.write("PRT").unwrap();
            let all = a.read_all(true, &mut |_| {}).unwrap();
            let want = [b"PRT".repeat(200), b"\n".to_vec(), more.concat()].concat();
            assert!(all.starts_with(&want));
            assert_eq!(a.query("CF?").unwrap().len(), 600); // and it still works
        }
    }

    #[test]
    fn an_analyzer_that_does_not_answer() {
        for copy in [false, true] {
            let (mut a, w) = agilent(World { copy, ..World::default() });
            let b = a.read_answer(&|_| true, true).unwrap();
            assert_eq!(b, b"rest");
            assert_eq!(a.query("CF?").unwrap(), "CF?");
            lock(&w).deaf = true;
            assert_eq!(a.query("CF?").unwrap_err(), STUCK);
            let t = Instant::now();
            assert_eq!(a.query("CF?").unwrap_err(), STUCK);
            assert!(t.elapsed() < GIVE_UP); // from now on, it says so sooner
            lock(&w).deaf = false;
            assert_eq!(a.query("SP?").unwrap(), "SP?");
            assert_eq!(lock(&w).restarts, if copy { 3 } else { 0 });
        }
    }

    #[test]
    fn nothing_on_the_cable_and_unplugged() {
        let (mut a, w) = agilent(World { copy: true, nobody: true, told_rest: true, ..World::default() });
        assert!(!a.hears().unwrap());
        assert_eq!(a.receive().unwrap_err(), STUCK);
        let before = lock(&w).restarts;
        assert_eq!(a.query("CF?").unwrap_err(), STUCK); // the simulated copy would stop the test if it were sent anything
        assert_eq!(lock(&w).restarts, before);
        assert_eq!(a.spoll().unwrap_err(), STUCK);
        lock(&w).nobody = false;
        assert!(a.query("CF?").is_ok());
        lock(&w).unplugged = true;
        assert!(a.query("CF?").unwrap_err().starts_with(GONE));
        assert!(a.usb.is_none() && a.query("CF?").unwrap_err().starts_with(GONE));
        assert!(a.addr(8).is_err() && !a.came_back());
    }

    #[test]
    fn after_a_program_that_was_ended_by_force() {
        for (copy, left) in [false, true].into_iter().flat_map(|c| [(c, 5), (c, if c { SMALL_PART } else { PART } + 1)]) {
            let left = VecDeque::from([vec![b'0'; left], b"000E+9\n\x01".to_vec()]);
            let (mut a, w) = agilent(World { copy, ready: left, told: [vec![WRITTEN, 0x20, 4, 0, 0, 0]].into(), ..World::default() });
            assert_eq!(a.query("CF?").unwrap(), "CF?");
            assert_eq!(lock(&w).restarts, 0);
        }
    }

    #[test]
    fn a_copy_that_is_still_at_an_old_answer() {
        let (mut a, w) = agilent(World { copy: true, old_answer: true, told_rest: true, ..World::default() });
        assert_eq!(a.query("CF?").unwrap(), "CF?");
        assert_eq!(lock(&w).restarts, 1);
        let long = "x".repeat(1100); // in several messages, and one answer
        assert_eq!(a.query(&long).unwrap(), long);
        assert_eq!(lock(&w).asked_last.len(), 1101);
    }

    #[test]
    fn which_one_carries_on() {
        let there = |places: &[&str]| places.iter().map(|p| Found { place: (*p).into(), node: PathBuf::new(), product: A, copy: false }).collect::<Vec<_>>();
        let on_the_cable = |place: &'static str| move |f: Found| Ok((f.place == place, f.place));
        assert_eq!(back_again(there(&["1-5"]), "1-3", on_the_cable("1-3")).unwrap_err(), GONE); // another one, without a cable
        assert_eq!(back_again(there(&["1-5", "1-3"]), "1-3", on_the_cable("-")).unwrap(), "1-3"); // the analyzer may be off
        assert_eq!(back_again(there(&["1-5", "1-7"]), "1-3", on_the_cable("1-7")).unwrap(), "1-7"); // in another socket
        assert_eq!(back_again(there(&["1-3"]), "1-3", |_| Err::<(bool, ()), _>("no firmware".into())).unwrap_err(), "no firmware");
        assert_eq!(back_again(there(&["1-3"]), "1-3", |_| Err::<(bool, ()), _>(format!("{GONE} (1-3)"))).unwrap_err(), STARTS);
    }

    #[test]
    fn an_agilent_is_never_restarted() {
        let (mut a, w) = agilent(World::default());
        assert!(a.restart().unwrap_err().contains("Unplug it"));
        assert!(a.usb.is_none() && a.query("CF?").is_err());
        assert_eq!(lock(&w).restarts, 0);
    }

    #[test]
    fn firmware_files() {
        let text = ":03000000020003F8\n:0200030001FFFB\r\n:01100000AA45\n:00000001FF\n";
        let want = vec![(0, vec![2, 0, 3, 1, 0xFF]), (0x1000, vec![0xAA])];
        assert_eq!(pieces(text), Some(want.clone()));
        for bad in ["", ":00000001FF", ":03000000020003F9\n:00000001FF", ":03000000020003F8", "hello", ":0", ":é00", ":0400000502000000F5\n:00000001FF"] {
            assert_eq!(pieces(bad), None, "{bad}");
        }
        let long: String = (0..100u16).map(|i| { let mut b = vec![16, (i >> 4) as u8, (i * 16) as u8, 0]; b.extend([i as u8; 16]); b.push(b.iter().fold(0u8, |s, x| s.wrapping_sub(*x))); format!(":{}\n", b.iter().map(|x| format!("{x:02X}")).collect::<String>()) }).collect();
        assert_eq!(pieces(&(long + ":00000001FF")).unwrap().iter().map(|p| (p.0, p.1.len())).collect::<Vec<_>>(), [(0, 512), (512, 512), (1024, 512), (1536, 64)]);

        let world = Arc::new(Mutex::new(World::default()));
        load(&mut Fake(world.clone()), 0x7F92, &want).unwrap();
        let w = lock(&world);
        assert_eq!((&w.memory[..5], w.restarts), (&[2, 0, 3, 1, 0xFF][..], 1));

        let folder = Folder::new("firmware");
        std::fs::create_dir_all(&folder.0).unwrap();
        let e = firmware(A_EMPTY, std::slice::from_ref(&folder.0)).unwrap_err();
        assert!(e.contains("82357a_fw.hex") && e.contains("docs/GPIB.md"), "{e}");
        std::fs::write(folder.0.join("82357a_fw.hex"), text).unwrap();
        assert_eq!(firmware(A_EMPTY, &["/nowhere".into(), folder.0.clone()]).unwrap(), want);
        assert!(firmware(B_EMPTY, std::slice::from_ref(&folder.0)).unwrap_err().contains("measat_releaseX1.8.hex"));
    }

    #[test]
    fn finding_them() {
        let folder = Folder::new("usb");
        let device = |place: &str, files: &[(&str, &str)]| {
            std::fs::create_dir_all(folder.0.join(place)).unwrap();
            files.iter().for_each(|(name, text)| std::fs::write(folder.0.join(place).join(name), format!("{text}\n")).unwrap());
        };
        device("3-2", &[("idVendor", "0957"), ("idProduct", "0718"), ("busnum", "3"), ("devnum", "12"), ("manufacturer", "BEIMING Technologies, Inc.")]);
        device("1-3", &[("idVendor", "0957"), ("idProduct", "0007"), ("busnum", "1"), ("devnum", "20")]);
        device("1-4", &[("idVendor", "0403"), ("idProduct", "6001"), ("busnum", "1"), ("devnum", "9")]);
        device("1-5", &[("idVendor", "0957"), ("idProduct", "1755"), ("busnum", "1"), ("devnum", "8")]);
        device("1-3:1.0", &[]);
        let found = all(&folder.0);
        assert_eq!(found.iter().map(Found::name).collect::<Vec<_>>(), ["Agilent 82357A (USB 1-3)", "82357 copy (USB 3-2)"]);
        assert_eq!((found[0].node.to_str(), found[0].waits_for_firmware(), found[1].waits_for_firmware()), (Some("/dev/bus/usb/001/020"), true, false));
        assert!(all(Path::new("/nowhere")).is_empty());
        assert!(is_place("1-3") && is_place("3-1.4") && !is_place("/dev/ttyUSB0") && !is_place("COM3") && !is_place("-") && !is_place("1-"));
    }
}
