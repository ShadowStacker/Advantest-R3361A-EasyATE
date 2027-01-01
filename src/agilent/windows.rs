//! Windows' own way to talk to a USB device: its driver WinUSB. It's in every Windows since 8, but somebody has to choose it for the
//! adapter once. docs/GPIB.md tells how. No other software is needed.
use super::{Found, Usb, A, A_EMPTY, B, B_EMPTY, MAKER};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::core::PCWSTR;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation as cm;
use windows_sys::Win32::Devices::Usb::{
    WinUsb_ControlTransfer, WinUsb_Free, WinUsb_GetDescriptor, WinUsb_Initialize, WinUsb_ReadPipe, WinUsb_ResetPipe, WinUsb_SetPipePolicy, WinUsb_WritePipe,
    GUID_DEVINTERFACE_USB_DEVICE, PIPE_TRANSFER_TIMEOUT, WINUSB_INTERFACE_HANDLE, WINUSB_SETUP_PACKET,
};
use windows_sys::Win32::Foundation::{BOOL, HANDLE};

const READS: u8 = 0x82;
const OVERLAPPED: u32 = 0x4000_0000;

pub struct Plug {
    usb: WINUSB_INTERFACE_HANDLE,
    /// It has to stay open for as long as that.
    _file: File,
    out: u8,
    tells: u8,
    /// How long each pipe waits, in ms.
    waits: Vec<(u8, u32)>,
}

fn done(ok: BOOL) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

impl Plug {
    /// `node`: what Windows calls the device, such as `USB\VID_0957&PID_0718\5&1234&0&3`.
    pub fn open(node: &Path, out: u32, tells: u32) -> io::Result<Self> {
        let id = node.to_string_lossy();
        let service = property(&id, cm::CM_DRP_SERVICE).unwrap_or_default();
        if !service.eq_ignore_ascii_case("WinUSB") {
            return Err(io::Error::new(ErrorKind::Unsupported, no_driver(&id, &service)));
        }
        let path = interface(&id).ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
        let file = OpenOptions::new().read(true).write(true).custom_flags(OVERLAPPED).open(path)?;
        let mut usb = 0;
        // SAFETY: the file is open, and stays so until `drop` has given back what this makes of it
        done(unsafe { WinUsb_Initialize(file.as_raw_handle() as HANDLE, &mut usb) })?;
        let mut plug = Self { usb, _file: file, out: out as u8, tells: tells as u8, waits: vec![] };
        plug.wait(0, Duration::from_secs(1))?;
        Ok(plug)
    }

    /// Windows gives it to one program only, as soon as it's open.
    pub fn claim(&self) -> io::Result<()> {
        Ok(())
    }

    fn wait(&mut self, pipe: u8, wait: Duration) -> io::Result<()> {
        let ms = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX).max(1); // 0 would be forever
        if self.waits.contains(&(pipe, ms)) {
            return Ok(());
        }
        // SAFETY: the value is a u32, and lives until this returns
        done(unsafe { WinUsb_SetPipePolicy(self.usb, pipe, PIPE_TRANSFER_TIMEOUT, size_of::<u32>() as u32, std::ptr::from_ref(&ms).cast()) })?;
        self.waits.retain(|(p, _)| *p != pipe);
        self.waits.push((pipe, ms));
        Ok(())
    }

    fn read(&mut self, pipe: u8, most: usize, wait: Duration) -> io::Result<Vec<u8>> {
        self.wait(pipe, wait)?;
        let (mut b, mut n) = (vec![0; most], 0);
        // SAFETY: there's room for as much as it's told, and without an OVERLAPPED it returns when it's done with it
        done(unsafe { WinUsb_ReadPipe(self.usb, pipe, b.as_mut_ptr(), b.len() as u32, &mut n, null()) })?;
        b.truncate(n as usize);
        Ok(b)
    }

    fn descriptor(&self, kind: u8, index: u8, language: u16) -> Option<Vec<u8>> {
        let (mut b, mut n) = (vec![0; 255], 0);
        // SAFETY: there's room for as much as it's told
        done(unsafe { WinUsb_GetDescriptor(self.usb, kind, index, language, b.as_mut_ptr(), b.len() as u32, &mut n) }).ok()?;
        b.truncate(n as usize);
        Some(b)
    }

    /// Who made it, as it says itself. One that waits for its firmware may not tell.
    fn maker(&self) -> Option<String> {
        let index = *self.descriptor(1, 0, 0)?.get(14).filter(|i| **i != 0)?;
        let language = self.descriptor(3, 0, 0)?.get(2..4).map_or(0x0409, |l| u16::from_le_bytes([l[0], l[1]]));
        let b = self.descriptor(3, index, language)?;
        Some(String::from_utf16_lossy(&b.get(2..)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
    }
}

impl Usb for Plug {
    fn send(&mut self, b: &[u8], wait: Duration) -> io::Result<()> {
        self.wait(self.out, wait)?;
        let mut n = 0;
        // SAFETY: it only reads what's in `b`, and without an OVERLAPPED it returns when it's done with it
        done(unsafe { WinUsb_WritePipe(self.usb, self.out, b.as_ptr(), b.len() as u32, &mut n, null()) })
    }
    fn receive(&mut self, most: usize, wait: Duration) -> io::Result<Vec<u8>> {
        self.read(READS, most, wait)
    }
    fn told(&mut self, wait: Duration) -> io::Result<Vec<u8>> {
        self.read(self.tells, 8, wait)
    }
    fn control(&mut self, kind: u8, request: u8, value: u16, index: u16, b: &mut [u8]) -> io::Result<()> {
        let (what, mut n) = (WINUSB_SETUP_PACKET { RequestType: kind, Request: request, Value: value, Index: index, Length: b.len() as u16 }, 0);
        // SAFETY: there's room for as much as it's told, and without an OVERLAPPED it returns when it's done with it
        done(unsafe { WinUsb_ControlTransfer(self.usb, what, b.as_mut_ptr(), b.len() as u32, &mut n, null()) })?;
        if n as usize == b.len() { Ok(()) } else { Err(ErrorKind::UnexpectedEof.into()) }
    }
    fn count_anew(&mut self) -> io::Result<()> {
        for pipe in [self.out, READS, self.tells] {
            // SAFETY: it's still open
            done(unsafe { WinUsb_ResetPipe(self.usb, pipe) })?;
        }
        Ok(())
    }
}

impl Drop for Plug {
    fn drop(&mut self) {
        // SAFETY: nobody uses it any more
        unsafe { WinUsb_Free(self.usb) };
    }
}

// ---------- which ones are there ----------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Windows gives lists of texts as one: each has a zero at its end.
fn texts(b: &[u16]) -> Vec<String> {
    b.split(|c| *c == 0).filter(|t| !t.is_empty()).map(String::from_utf16_lossy).collect()
}

/// A list that Windows tells the length of first. It may have grown when it's asked for.
fn list(size: impl Fn(&mut u32) -> cm::CONFIGRET, get: impl Fn(&mut [u16]) -> cm::CONFIGRET) -> Vec<String> {
    for _ in 0..5 {
        let mut n = 0;
        if size(&mut n) != cm::CR_SUCCESS || n == 0 {
            break;
        }
        let mut b = vec![0; n as usize + 200];
        if get(&mut b) == cm::CR_SUCCESS {
            return texts(&b);
        }
    }
    vec![]
}

/// What Windows calls the USB devices that are plugged in.
fn devices() -> Vec<String> {
    let (only, flags) = (wide("USB"), cm::CM_GETIDLIST_FILTER_ENUMERATOR | cm::CM_GETIDLIST_FILTER_PRESENT);
    // SAFETY: the text ends with a zero, and there's room for as much as it's told
    list(|n| unsafe { cm::CM_Get_Device_ID_List_SizeW(n, only.as_ptr(), flags) }, |b| unsafe { cm::CM_Get_Device_ID_ListW(only.as_ptr(), b.as_mut_ptr(), b.len() as u32, flags) })
}

/// What to open. Every USB device that runs has this one, whichever way it got its driver.
fn interface(id: &str) -> Option<String> {
    let id = wide(id);
    let (id, kind): (PCWSTR, _) = (id.as_ptr(), &GUID_DEVINTERFACE_USB_DEVICE);
    let flags = cm::CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    // SAFETY: the text ends with a zero, and there's room for as much as it's told
    list(|n| unsafe { cm::CM_Get_Device_Interface_List_SizeW(n, kind, id, flags) }, |b| unsafe { cm::CM_Get_Device_Interface_ListW(kind, id, b.as_mut_ptr(), b.len() as u32, flags) }).into_iter().next()
}

fn property(id: &str, which: u32) -> Option<String> {
    let (id, mut device) = (wide(id), 0);
    let mut b = [0u16; 300];
    let mut size = size_of_val(&b) as u32;
    // SAFETY: the text ends with a zero, and there's room for as much as it's told
    let res = unsafe {
        match cm::CM_Locate_DevNodeW(&mut device, id.as_ptr(), cm::CM_LOCATE_DEVNODE_NORMAL) {
            cm::CR_SUCCESS => cm::CM_Get_DevNode_Registry_PropertyW(device, which, null_mut(), b.as_mut_ptr().cast(), &mut size, 0),
            e => e,
        }
    };
    if res == cm::CR_SUCCESS { texts(&b[..size as usize / 2]).into_iter().next() } else { None }
}

/// The product, if it's one of Agilent's adapters.
fn product(id: &str) -> Option<u16> {
    let rest = id.to_ascii_uppercase().strip_prefix(&format!("USB\\VID_{MAKER:04X}&PID_"))?.to_string();
    let product = u16::from_str_radix(rest.split('\\').next()?, 16).ok()?;
    [A, A_EMPTY, B, B_EMPTY].contains(&product).then_some(product)
}

/// "Port_#0003.Hub_#0002" is the place 2-3, as on Linux: first the hub, then its port.
fn place(location: &str) -> Option<String> {
    let number = |name: &str| location.split('.').find_map(|part| part.strip_prefix(name)?.parse::<u32>().ok());
    Some(format!("{}-{}", number("Hub_#")?, number("Port_#")?))
}

fn no_driver(id: &str, service: &str) -> String {
    let copy = if product(id) == Some(B) { " (A BEIMING S82357 shows up like this, too.)" } else { "" };
    let again = " With its firmware, it's a new device for Windows. So leave it plugged in, and choose the driver once more, for this one. That's the last time.";
    let how = "docs/GPIB.md tells how to choose Windows' own driver WinUSB for it, in six clicks (\"On Windows\")";
    if service.is_empty() {
        match product(id) {
            Some(A) => format!("it has its firmware now.{again} {how}"),
            Some(B) => format!("Windows has no driver for it yet.{copy} {how}. Did you choose it for an 82357B a moment ago?{again}"),
            _ => format!("Windows has no driver for it yet. {how}"),
        }
    } else {
        format!("it belongs to other software, with the driver \"{service}\".{copy} EasyATE needs another one, and then that software can't use it any more. {how}")
    }
}

pub fn plugged_in() -> Vec<Found> {
    let mut found: Vec<Found> = devices().into_iter().filter_map(|id| {
        let product = product(&id)?;
        let place = property(&id, cm::CM_DRP_LOCATION_INFORMATION).and_then(|l| place(&l)).unwrap_or_else(|| "0-0".into());
        let maker = Plug::open(Path::new(&id), 0, 0).ok().and_then(|p| p.maker()).unwrap_or_default();
        Some(Found { place, node: id.into(), product, copy: super::is_copy(&maker) })
    }).collect();
    found.sort_by(|a, b| a.place.cmp(&b.place));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_windows_calls_them() {
        assert_eq!(product(r"USB\VID_0957&PID_0718\5&1A2B3C4&0&3"), Some(B));
        assert_eq!(product(r"usb\vid_0957&pid_0007\MY1234"), Some(A_EMPTY));
        for other in [r"USB\VID_0957&PID_1234\1", r"USB\VID_0403&PID_6001\1", r"USB\VID_0957&PID_0718&MI_00\1", r"USB\ROOT_HUB30\1", ""] {
            assert_eq!(product(other), None, "{other}");
        }
        assert_eq!(place("Port_#0003.Hub_#0002").as_deref(), Some("2-3"));
        assert_eq!(place("USB 2.0 Hub"), None);
        assert_eq!(texts(&wide("a\0bc\0")), ["a", "bc"]);
    }

    #[test]
    fn without_a_driver() {
        assert!(no_driver(r"USB\VID_0957&PID_0718\1", "").contains("BEIMING"));
        assert!(no_driver(r"USB\VID_0957&PID_0107\1", "agtusb").contains("agtusb"));
        // the 82357A has to be told twice, and the second time isn't a mistake
        assert!(!no_driver(r"USB\VID_0957&PID_0007\1", "").contains("once more") && no_driver(r"USB\VID_0957&PID_0107\1", "").contains("once more"));
        assert!(plugged_in().iter().all(|f| super::super::is_place(&f.place)));
    }
}
