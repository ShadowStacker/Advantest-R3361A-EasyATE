//! Linux' own way to talk to a USB device: usbfs. It needs no driver, only the permission.
use super::{Found, Usb, A, A_EMPTY, B, B_EMPTY, MAKER};
use std::io::{self, ErrorKind};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::time::Duration;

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

pub struct Plug {
    fd: OwnedFd,
    out: u32,
    tells: u32,
}

impl Plug {
    pub fn open(node: &Path, out: u32, tells: u32) -> io::Result<Self> {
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
    pub fn claim(&self) -> io::Result<()> {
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

fn all(devices: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = std::fs::read_dir(devices).into_iter().flatten().flatten().filter_map(|e| {
        let read = |name: &str| Some(std::fs::read_to_string(e.path().join(name)).ok()?.trim().to_string());
        let id = |name: &str| u16::from_str_radix(&read(name)?, 16).ok();
        let number = |name: &str| read(name)?.parse::<u16>().ok();
        let product = id("idProduct").filter(|p| id("idVendor") == Some(MAKER) && [A, A_EMPTY, B, B_EMPTY].contains(p))?;
        let maker = read("manufacturer").unwrap_or_default();
        Some(Found {
            place: e.file_name().to_string_lossy().into_owned(),
            node: format!("/dev/bus/usb/{:03}/{:03}", number("busnum")?, number("devnum")?).into(),
            product,
            copy: super::is_copy(&maker),
        })
    }).collect();
    found.sort_by(|a, b| a.place.cmp(&b.place));
    found
}

pub fn plugged_in() -> Vec<Found> {
    all(Path::new("/sys/bus/usb/devices"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agilent::is_place;
    use crate::store::tests::Folder;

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
