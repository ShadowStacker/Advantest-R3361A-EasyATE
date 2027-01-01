//! Turbo: the live picture as fast as the analyzer can sweep.
//!
//! After every sweep, its firmware first redraws the screen before it begins the next one, and then it takes 0.12 s to hand a trace
//! over. A small program, helper/turbo.s, takes the place of the firmware's main loop and is better at both. It goes into working
//! memory that nothing else uses, so it's gone when the analyzer is switched off. docs/TURBO.md tells more.
//!
//! Besides this, only the apps (apps.rs) write to the analyzer's memory. `poke` keeps it to the places in `OURS`: the factory's
//! calibration has no protection against being written.
use super::apps::APPS;
use super::{above_dbm, lookup, span_mode, Details, Look, Scale, Settings, DB_PER_DIV, DETECTORS, POINTS, R3361, TRIGGERS, UNITS, Val};
use crate::console::Source;
use crate::prologix::Res;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The program, translated with helper/asm.py. Its beginning is described there: it's the same in every version.
const CODE: &[u8] = include_bytes!("../../helper/turbo.bin");
const AT: u32 = 0x13_6000;
const SENDER: u32 = AT + 4;
/// Two words: whether the fast loop should stop, and whether it runs.
const STOP: u32 = AT + 8;
const MARK: u32 = AT + 0x10;
const MARKED: u32 = u32::from_be_bytes(*b"EATE");

/// Where the firmware's memory manager ends, normally at `END`, and how far it uses its memory.
const LIMIT: u32 = 0x10_D678;
const USED: u32 = 0x10_D67C;
const END: u32 = 0x13_7000;
/// It uses 20 kB. If that ever gets close, something is different from what's known.
const FULL: u32 = 0x13_0000;
/// The address of the routine that makes the next answer. Every question sets it.
const ANSWER: u32 = 0x10_45A2;
const OURS: [Range<u32>; 3] = [AT..END, LIMIT..LIMIT + 4, ANSWER..ANSWER + 4];
/// Where the main loop's calls leave their return address, and which ones the firmware's own loop has there while it draws.
const CALLED: u32 = 0x13_88F6;
const DRAWS: [u32; 2] = [0x4_5136, 0x4_5186];
/// How the analyzer ends its answers, in the third byte: `DL4`, as EasyATE sets it. PRESET keeps that, switching off doesn't.
const ENDINGS: u32 = 0x10_45AC;
const DL4: u32 = 15;

/// One of the apps is open, and says so instead of a picture. Anything else that's said to the analyzer would close it.
const APP: &[u8] = b"A\n";
pub const APP_OPEN: &str = "an app is open on the analyzer";

/// Where the program touches the firmware. Its text there and at the end, with the version, has to be exactly what's expected.
const SPOTS: [u32; 34] = [
    0x312A, 0x3362, 0x5414, 0x55B8, 0x4_5114, 0x4_5136, 0x4_5186, 0x4_52A6, 0x4_52C2, 0x4_52D6, 0x4_BC0E, 0x4_8B34, 0x4_5976, 0x4_6516, 0xF4E2, 0x1_0196, 0xBFC4,
    0xBE68, 0x5_4306, 0x7_0C90, 0x7_0C54, 0x7_0CD6, 0x3_789A, 0x7_03D2, 0x5_46F0, 0x5_480A, 0x5_48E0, 0x5_4874, 0x5_525E, 0x5_5284, 0x5_52B8, 0x7_26D4, 0x7_26DC, 0x7_26E4,
];
/// SHA-256 of the eight bytes at each of these.
#[cfg(not(test))]
const FIRMWARE: &str = "74a089478de69f00acb4db740774720d778f24f542cc18ff915072852a164ab0";
#[cfg(test)]
use tests::FIRMWARE;

/// A picture: the trace, the settings that it was made with, the number of the sweep, and a line feed.
const SETTINGS: usize = 70;
const PICTURE: usize = 2 * POINTS + SETTINGS + 2;
const WAS_OFF: &str = "the analyzer was switched off, or it has started anew";
/// Of the values in it, this is the bottom line of the screen, and so many are one count of `TBA?`.
const BOTTOM: f64 = 448.0;
const PER_COUNT: f64 = 8.0;

/// How often to try to get into the firmware's loop, or to find it there. That's possible while it draws a trace, which is most of the time.
const TRIES: u64 = 60;
/// Between two pictures, so that others can say something to the analyzer, too.
const BREATH: Duration = Duration::from_millis(6);
/// While a key or a command keeps the analyzer busy, there are no pictures. How long to wait before trying again, and how often.
const PAUSE: Duration = Duration::from_millis(30);
const AGAIN: u32 = 8;
/// The same if nothing was sent since the last picture: then someone uses the analyzer's own keys, which reading the normal way
/// would lock. One step of the knob takes it a quarter of a second.
const AGAIN_WITH_KEYS: u32 = 50;
/// No key keeps it from saying that there's no picture now for this long, except PRESET.
const NO_KEY: Duration = Duration::from_millis(900);
/// Pictures come as regularly as the sweeps, to a few ms. If one takes this much longer (in seconds), its sweep was broken off and
/// begun again. The page's own questions cost at most 0.06 (measured on an R3361A).
const HELD_UP: f64 = if cfg!(test) { 1.0 } else { 0.1 };
/// In most views, the analyzer tunes its oscillators only once in eight sweeps, see `pace` in turbo.s. That's the picture that comes late,
/// and by how much at most (measured).
const TUNED: u8 = 2;
const TUNING: f64 = 0.11;
/// If the analyzer's answers say something else than its pictures, they count, and it's asked again after this time.
const EXPIRES: Duration = Duration::from_secs(30);
/// A few settings don't come with the pictures, such as whether the test signal is on. If someone changes them with the analyzer's
/// own keys, it takes this long until that shows.
const ALL_EXPIRE: Duration = Duration::from_secs(20);
/// Questions lock its keys for a moment. So nothing is asked before nobody has changed anything with them for this long.
const QUIET: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 3000 });

/// What's known about the program in the analyzer.
#[derive(Default)]
pub struct Turbo {
    /// Someone has switched it on. It may be resting while something else is measured.
    wanted: bool,
    /// The fast loop runs.
    runs: bool,
    /// The next answer is a picture: nothing was asked since the last one.
    pointed: bool,
    /// Something was sent since the last picture.
    sent: bool,
    /// How often in a row there was none, and when the last time was.
    none: u32,
    none_at: Option<Instant>,
    /// How often in a row there was no answer at all.
    silent: u32,
    /// Since the last command, the analyzer was asked once for its settings, and that's what the pictures say.
    checked: bool,
    /// If not, its answers, by the settings that came with the picture.
    known: HashMap<Vec<u8>, (Instant, Scale, Details)>,
    /// The settings of the last picture, when it came, and when they changed.
    last: Vec<u8>,
    last_at: Option<Instant>,
    changed: Option<Instant>,
    /// The number of its sweep, and how long the last sweeps took, in seconds.
    number: u8,
    took: VecDeque<f64>,
    /// All settings as they were at some time, and the bytes then.
    all: Option<(Instant, Vec<u8>, Settings)>,
    /// Why it has ended by itself.
    ended: Option<String>,
}

impl Turbo {
    /// Pictures come one after the other.
    pub fn flows(&self) -> bool {
        self.runs && self.none == 0
    }

    /// Something else is being asked.
    pub fn interrupted(&mut self) {
        self.pointed = false;
    }

    /// A trace that was read the normal way shows that the analyzer has settled since the last picture.
    pub fn settled_without(&mut self) {
        self.last.clear();
    }

    /// Something is sent that may change settings, also those which don't come with the pictures. And there may be pictures now if
    /// there weren't before.
    /// The adapter was away. If the program still runs, it has to be told again to send its pictures.
    pub fn came_back(&mut self) {
        self.pointed = false;
        self.settings_change();
    }

    pub fn settings_change(&mut self) {
        self.all = None;
        self.checked = false;
        self.sent = true;
        self.none = self.none.min(1);
    }

    /// Whether the sweep of this picture was held up, although the settings are the same as before. That's so when someone bumps the
    /// knob and turns it right back.
    fn held_up(&mut self, number: u8) -> bool {
        let n = f64::from(number.wrapping_sub(self.number).max(1));
        let tuned = (1..=number.wrapping_sub(self.number)).any(|i| self.number.wrapping_add(i) % 8 == TUNED);
        self.number = number;
        let Some(gap) = self.last_at.map(|at| at.elapsed().as_secs_f64()) else { return false };
        let mut took = Vec::from(self.took.clone());
        took.sort_by(f64::total_cmp);
        let held_up = took.len() > 4 && gap > n * took[took.len() / 2] + HELD_UP + if tuned { TUNING } else { 0.0 };
        if took.len() > 8 {
            self.took.pop_front();
        }
        self.took.push_back(gap / n);
        held_up
    }

    /// The last picture tells how the analyzer is set: it's new, and nothing was sent since.
    fn tells(&self) -> bool {
        self.flows() && self.pointed && self.last_at.is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    }

    pub fn json(&self) -> Value {
        json!({"on": self.wanted, "fast": self.flows(), "ended": self.ended})
    }
}

struct Picture {
    values: Vec<i16>,
    settings: Vec<u8>,
    /// The sweep's number.
    number: u8,
}

/// What the settings that come with a picture mean. They're the firmware's own variables, as `places` in turbo.s lists them. The
/// analyzer's answers say the same, but leave out digits. None if there's something in them that isn't known here.
fn meaning(b: &[u8]) -> Option<(Scale, Details)> {
    let long = |at: usize| b.get(at..at + 4).map(|b| f64::from(i32::from_be_bytes([b[0], b[1], b[2], b[3]])));
    let hz = |at| Some(long(at)? * 1e6 + long(at + 4)? / 10.0);
    let index = |at: usize| b.get(at).copied().map(usize::from);
    let offset = if index(25)? != 0 { hz(16)? } else { 0.0 };
    let dbm = long(44)? / 10.0 + if index(57)? != 0 { long(48)? / 10.0 } else { 0.0 };
    let unit = *UNITS.get(index(52)?)?;
    let reference = match above_dbm(unit) {
        Some(more) => dbm + more,
        None if unit == "V" => 0.05_f64.sqrt() * 10_f64.powf(dbm / 20.0), // at 50 Ω
        None => return None,
    };
    let step = index(53)?;
    let ndiv = if step > 0 { 10.0 } else if index(55)? == 1 { 12.0 } else { 8.0 };
    let scale = Scale { start: hz(0)? + offset, stop: hz(8)? + offset, reference, dbdiv: Some(*DB_PER_DIV.get(step)?), ndiv, unit };
    let quasi_peak = index(63)? == 1; // it has filters of its own
    let detector = lookup(&DETECTORS.map(|d| d.0), index(60)? as i64);
    Some((scale, Details { rbw: long(if quasi_peak { 66 } else { 28 })?, vbw: long(32)?, sweep: long(36)? / 1e6, att: long(40)? / 10.0, detector }))
}

/// Whether this is all of an answer: a picture, or else a line of text. A picture can't begin like one.
fn complete(b: &[u8]) -> bool {
    b.len() >= PICTURE || b.first().is_some_and(u8::is_ascii_graphic) && b.ends_with(b"\n")
}

/// The program in units of four bytes, without the empty space at its end.
fn code() -> Vec<u32> {
    let len = CODE.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let four = |c: &[u8]| u32::from_be_bytes(std::array::from_fn(|i| c.get(i).copied().unwrap_or(0)));
    CODE[..len].chunks(4).map(four).collect()
}

impl R3361 {
    /// For the page.
    pub fn turbo(&self) -> Value {
        self.turbo.json()
    }

    /// Load the program and start it. Nothing is written before it's certain that this is the firmware that it's made for, and
    /// that the memory is free.
    pub fn turbo_on(&mut self) -> Res<()> {
        if self.turbo.runs {
            return Ok(());
        }
        self.turbo = Turbo::default();
        let text = format!("(Turbo on: {} bytes into free working memory at {AT:X})", CODE.len());
        let res = self.summed_up(&text, |sa| {
            sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
            sa.know_firmware()?;
            sa.load()?;
            sa.start()
        });
        if res.is_ok() {
            (self.turbo.wanted, self.turbo.runs) = (true, true);
        } else {
            let _ = self.give_back();
        }
        res
    }

    /// Back to the firmware's own loop, and the memory is free again.
    pub fn turbo_off(&mut self) -> Res<()> {
        if !std::mem::take(&mut self.turbo).wanted {
            return Ok(());
        }
        self.summed_up("(Turbo off: back to the analyzer's own program)", Self::give_back)
    }

    /// For a measurement, the analyzer works with its own program only. `turbo_again` ends that.
    pub fn turbo_rests(&mut self) -> Res<()> {
        if !std::mem::take(&mut self.turbo.runs) {
            return Ok(());
        }
        self.summed_up("(Turbo rests)", Self::stop)
    }

    /// If it's only resting, go on.
    pub fn turbo_again(&mut self) {
        if !self.turbo.wanted || self.turbo.runs {
            return;
        }
        (self.turbo.pointed, self.turbo.none, self.turbo.silent) = (false, 0, 0);
        let res = self.summed_up("(Turbo goes on)", |sa| {
            if !sa.is_there()? {
                sa.num("SW?")?; // tells if it was switched off meanwhile
                if !sa.turbo.wanted {
                    return Err(WAS_OFF.into());
                }
                sa.know_firmware()?;
                sa.load()?;
            }
            sa.start()
        });
        match res {
            Ok(()) => self.turbo.runs = true,
            Err(e) => self.turbo_ends(&format!("it couldn't go on after the measurement: {e}")),
        }
    }

    /// If EasyATE was killed, the fast loop still runs at the next start. That does no harm, but Turbo is off then.
    pub fn turbo_left_over(&mut self) -> Res<bool> {
        self.summed_up("(Is Turbo off?)", |sa| {
            let there = sa.is_there()?;
            if there {
                sa.give_back()?;
            }
            Ok(there)
        })
    }

    fn turbo_ends(&mut self, why: &str) {
        self.console.log(self.source, "(Turbo off)", Err(why), Duration::ZERO);
        self.turbo = Turbo { ended: Some(why.into()), ..Turbo::default() };
        let _ = self.summed_up("(Turbo: free the memory)", Self::give_back);
    }

    // --- the program in the analyzer ---
    /// Write to the analyzer's memory: `hex` has two digits for each byte.
    fn poke(&mut self, at: u32, hex: &str) -> Res<()> {
        let bytes = hex.len() as u32 / 2;
        if !OURS.iter().any(|r| r.contains(&at) && r.contains(&(at + bytes - 1))) {
            return Err(format!("EasyATE never writes to {at:X}"));
        }
        self.write_memory(at, hex)
    }

    /// Whoever calls this has made sure that it's a place of ours.
    pub(super) fn write_memory(&mut self, at: u32, hex: &str) -> Res<()> {
        let line = format!("$WM{}H{at:X},{hex}", if hex.len() == 8 { 'L' } else { 'W' });
        self.logged(&line, |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.write(&line)
        }, |()| None)
    }

    fn write_long(&mut self, at: u32, v: u32) -> Res<()> {
        self.poke(at, &format!("{v:08X}"))
    }

    /// It's in the memory, whole, and the firmware keeps out of there. After PRESET and after a restart, it doesn't.
    fn is_there(&mut self) -> Res<bool> {
        Ok(self.read_long(LIMIT)? == AT && self.read_long(MARK)? == MARKED)
    }

    /// How far the firmware uses its working memory.
    pub(super) fn memory_used(&mut self) -> Res<u32> {
        self.read_long(USED)
    }

    fn know_firmware(&mut self) -> Res<()> {
        let mut sum = Sha256::new();
        for spot in SPOTS {
            for at in [spot, spot + 4] {
                sum.update(self.read_long(at)?.to_be_bytes());
            }
        }
        if format!("{:x}", sum.finalize()) == FIRMWARE { Ok(()) } else {
            Err("Turbo only works with firmware F00 from March 1994, and this analyzer has another one. Nothing was changed".into())
        }
    }

    fn load(&mut self) -> Res<()> {
        self.stop()?; // never write over a program that's running
        let (used, limit) = (self.read_long(USED)?, self.read_long(LIMIT)?);
        // an app that has run leaves the limit where the apps begin. That's far below, so both fit
        if used > FULL || ![AT, END, APPS.start].contains(&limit) {
            return Err("the analyzer uses the memory that Turbo needs. Nothing was changed. Switch the analyzer off and on, and try again".into());
        }
        self.write_long(LIMIT, AT)?; // from now on, the firmware keeps out
        let code = code();
        let places = || (AT..).step_by(4).zip(&code);
        for (at, v) in places() {
            self.write_long(at, *v)?;
            if at % 32 == 28 {
                self.ask("TYP?")?; // or more would pile up than the adapter can take
            }
        }
        for (at, v) in places().chain([(LIMIT, &AT)]) {
            if self.read_long(at)? != *v {
                return Err("the program didn't arrive in one piece. Try again".into());
            }
        }
        Ok(())
    }

    /// The program takes over when it's asked for the first time, as soon as the firmware draws.
    fn start(&mut self) -> Res<()> {
        self.write_long(ANSWER, AT)?;
        for n in 0..TRIES {
            match &self.read_from_it()?[..] {
                b"1\n" | b"2\n" => return Ok(()),
                b"0\n" => sleep(Duration::from_millis(5 * (n % 7))),
                other => return Err(format!("the program didn't start, but said {:?}", String::from_utf8_lossy(&other[..other.len().min(20)]))),
            }
        }
        Err("the analyzer's own program is busy. If a list or a window is open on its screen, press LCL on the analyzer, then CENTER FREQ. Then try again".into())
    }

    /// The program ends itself between two sweeps, and the firmware's own loop goes on.
    fn stop(&mut self) -> Res<()> {
        if !self.is_there()? || self.read_long(STOP)? & 0xFFFF == 0 {
            return Ok(());
        }
        self.poke(STOP, "0001")?;
        let end = Instant::now() + Duration::from_secs(3);
        while self.read_long(STOP)? != 0 {
            if Instant::now() > end {
                return Err("the analyzer is busy with something else. Turbo ends when that's done".into());
            }
            sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn give_back(&mut self) -> Res<()> {
        self.stop()?;
        if self.read_long(LIMIT)? == AT { self.write_long(LIMIT, END) } else { Ok(()) }
    }

    /// Hundreds of lines for the analyzer, but only one in the terminal.
    pub(super) fn summed_up<T>(&mut self, text: &str, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let t = Instant::now();
        self.unseen = true;
        let res = f(self);
        self.unseen = false;
        self.console.log(self.source, text, res.as_ref().map(|_| None).map_err(String::as_str), t.elapsed());
        res
    }

    // --- pictures ---
    fn read_from_it(&mut self) -> Res<Vec<u8>> {
        let t = Instant::now();
        let show = |b: &Vec<u8>| Some(if b.len() < PICTURE { String::from_utf8_lossy(b).trim().into() } else { "[a picture with its settings]".into() });
        // the analyzer locks its keys whenever it's read, so give them back at once: the next picture takes a sweep to come
        let release = self.frees_keys;
        let b = self.logged("++read eoi", |sa| {
            sa.bus.addr(sa.addr)?;
            sa.bus.read_answer(&complete, release)
        }, show)?;
        self.locked = !release;
        if let Some(rest) = &mut self.settling {
            *rest += t.elapsed(); // the analyzer goes on sweeping while it's asked, so this isn't lost
        }
        Ok(b)
    }

    /// See to it that the next answer comes from the program. False if that isn't there any more.
    fn point(&mut self) -> Res<bool> {
        if self.read_long(LIMIT)? != AT && !self.after_preset()? {
            return Ok(false);
        }
        self.write_long(ANSWER, SENDER)?;
        self.free_keys()?; // its keys work until the picture is there
        self.turbo.pointed = true;
        Ok(true)
    }

    /// PRESET sets the memory up anew. If that was a command, the program puts it right when it's done. The key starts the firmware's
    /// own loop, so the program has to begin again. But an analyzer that was switched off has forgotten it, and then it stays off:
    /// that's the way to get rid of it if anything goes wrong. Returns whether it goes on.
    fn after_preset(&mut self) -> Res<bool> {
        for n in 0..TRIES {
            sleep(Duration::from_millis(5 * (n % 7)));
            if self.read_long(LIMIT)? == AT {
                return Ok(true);
            }
            // (a moment without power may not be enough for the memory to forget the program)
            if self.read_long(MARK)? != MARKED || self.read_long(ENDINGS)? >> 8 & 0xFF != DL4 {
                break;
            }
            // never write over a program that's running
            if DRAWS.contains(&self.read_long(CALLED)?) {
                // first of all, the attenuator: PRESET has turned that down, and there may be a transmitter on INPUT
                if self.num("AT?")? < self.least_att {
                    let source = std::mem::replace(&mut self.source, Source::Guard);
                    let res = self.set("att", Val::Num(self.least_att));
                    self.source = source;
                    res?;
                }
                let res = self.summed_up("(Turbo begins again after PRESET)", |sa| {
                    sa.num("SW?")?; // as in `turbo_on`
                    if sa.turbo.wanted {
                        sa.load()?;
                        sa.start()?;
                    }
                    Ok(())
                });
                if let Err(e) = &res {
                    self.turbo_ends(&format!("it couldn't go on after PRESET: {e}"));
                }
                self.turbo.settings_change();
                return Ok(self.turbo.wanted);
            }
        }
        self.turbo_ends(WAS_OFF);
        Ok(false)
    }

    /// The analyzer has forgotten how to answer, probably because it was switched off.
    pub(super) fn turbo_forgotten(&mut self) {
        if self.turbo.wanted && self.read_long(LIMIT).is_ok_and(|l| l != AT) {
            self.turbo_ends(WAS_OFF);
        }
    }

    /// The next one, which may take a sweep to come. None if there are no pictures now: with these settings, or because the
    /// analyzer is busy with a key or a command.
    fn picture(&mut self) -> Res<Option<Picture>> {
        let tries = if self.turbo.none > 0 { 1 } else if self.turbo.sent { AGAIN } else { AGAIN_WITH_KEYS };
        for n in 0..tries {
            if n > 0 {
                sleep(PAUSE);
            }
            if !self.turbo.pointed && !self.point()? {
                return Ok(None);
            }
            let t = Instant::now();
            let b = self.read_from_it()?;
            if b.len() >= PICTURE && b[PICTURE - 1] == b'\n' {
                (self.turbo.none, self.turbo.silent, self.turbo.sent) = (0, 0, false);
                let (trace, rest) = b.split_at(2 * POINTS);
                return Ok(Some(Picture { values: trace.as_chunks::<2>().0.iter().map(|b| i16::from_be_bytes(*b)).collect(), settings: rest[..SETTINGS].to_vec(), number: rest[SETTINGS] }));
            }
            if b == APP {
                if self.steps_aside {
                    return Err(APP_OPEN.into());
                }
                self.turbo.pointed = false; // the question that comes now closes it
                continue;
            }
            if b == b"X\n" {
                self.turbo_ends("the program in the analyzer has ended");
                return Ok(None);
            }
            if t.elapsed() > NO_KEY {
                self.turbo.pointed = false; // so look if that was PRESET
            }
            if b != b"N\n" {
                self.turbo.pointed = false;
                self.turbo.silent += 1;
                if self.turbo.silent > 2 {
                    self.turbo_ends("the analyzer didn't send any more pictures");
                    return Ok(None);
                }
            }
        }
        self.turbo.none += 1;
        self.turbo.none_at = Some(Instant::now());
        Ok(None)
    }

    /// Whether the app is still open. That's the only question which doesn't close it.
    pub fn app_open(&mut self) -> Res<bool> {
        Ok(self.turbo.runs && self.turbo.pointed && self.read_from_it()? == APP)
    }

    /// A look at trace A that takes only as long as the sweep. None if it has to be read the normal way.
    pub(super) fn fast_look(&mut self) -> Res<Option<Look>> {
        let t = &mut self.turbo;
        // with settings that don't allow it, trying costs time, too
        if !t.runs || t.none > 2 && t.none_at.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            return Ok(None);
        }
        t.known.retain(|_, k| k.0.elapsed() < EXPIRES);
        let Some(mut p) = self.picture()? else { return Ok(None) };
        self.same_settings(&p);
        // After a command, the analyzer is asked once if it's really set to what comes with the pictures, as soon as it has settled.
        // From then on, they have to do: questions lock its own keys, and someone may be using them
        let means = meaning(&p.settings);
        let settles = means.as_ref().is_some_and(|(_, d)| self.settling.is_some_and(|rest| rest < super::settle_time(d.sweep)));
        let trusted = self.turbo.checked && means.is_some();
        if !settles && !trusted && !self.turbo.known.contains_key(&p.settings) {
            self.details = None;
            let (scale, details) = (self.scale()?, self.details()?);
            // these answers are about the picture if the next one still has the same settings
            let Some(next) = self.picture()? else { return Ok(None) };
            if self.same_settings(&next) {
                self.turbo.checked = meaning(&next.settings).is_some_and(|(s, d)| s.alike(&scale) && d.alike(&details));
                if !self.turbo.checked {
                    self.turbo.known.insert(next.settings.clone(), (Instant::now(), scale, details));
                }
            }
            p = next;
        }
        let known = self.turbo.known.get(&p.settings).map(|(_, scale, details)| (scale.clone(), details.clone()));
        let Some((scale, details)) = known.or_else(|| meaning(&p.settings)) else { return Ok(None) };
        if self.scale.as_ref().is_some_and(|last| !last.alike(&scale)) {
            self.settling = Some(Duration::ZERO);
        }
        self.sweep = details.sweep;
        if self.settling.is_some_and(|rest| rest >= super::settle_time(self.sweep)) {
            self.settling = None;
        }
        let fresh = self.settling.is_none();
        if fresh {
            self.swept = Duration::ZERO;
        }
        self.waiting_since = Instant::now();
        (self.scale, self.details) = (Some(scale.clone()), Some((self.waiting_since, details.clone())));
        // Below the bottom line, the analyzer isn't calibrated. The normal way, it doesn't tell what's there either.
        let fine: Vec<f64> = p.values.iter().map(|v| ((f64::from(*v) - BOTTOM) / PER_COUNT).max(0.0)).collect();
        Ok(Some(Look { scale, counts: fine.iter().map(|c| *c as u16).collect(), fine: Some(fine), details: Some(details), fresh, whole: true, done: true, number: Some(p.number) }))
    }

    /// Whether a picture has the settings of the one before. Otherwise, it takes a while until the analyzer has settled, no
    /// matter whether they were changed with a command or with its own keys.
    fn same_settings(&mut self, p: &Picture) -> bool {
        let same = self.turbo.last == p.settings || self.turbo.last.is_empty();
        if self.turbo.last != p.settings {
            (self.turbo.last_at, self.turbo.number) = (None, p.number);
            self.turbo.took.clear();
        }
        if self.turbo.held_up(p.number) || !same {
            self.settling = Some(Duration::ZERO);
            self.turbo.changed = Some(Instant::now());
        }
        self.turbo.last.clone_from(&p.settings);
        self.turbo.last_at = Some(Instant::now());
        same
    }

    /// For the page, which asks every few seconds. After a command, the analyzer is asked for everything. Otherwise, the pictures
    /// tell what someone has changed with its own keys, and the rest is asked when they haven't been used for a while.
    pub fn settings_lately(&mut self) -> Res<Settings> {
        if let Some((at, bytes, all)) = self.turbo.all.clone().filter(|_| self.turbo.tells()) {
            if bytes == self.turbo.last && at.elapsed() < ALL_EXPIRE {
                return Ok(all);
            }
            if let (Some(s), Some((_, d))) = (&self.scale, &self.details) {
                let mut now = Settings {
                    center: (s.start + s.stop) / 2.0, span: s.stop - s.start, span_mode: span_mode(self.turbo.last.get(26).map_or(-1, |m| i64::from(*m))),
                    start: s.start, stop: s.stop, reference: s.reference, dbdiv: s.dbdiv, ndiv: s.ndiv, unit: s.unit,
                    rbw: d.rbw, vbw: d.vbw, sweep: d.sweep, att: d.att, detector: d.detector,
                    trigger: TRIGGERS[0].0, // otherwise, there are no pictures
                    ..all
                };
                if self.turbo.changed.is_none_or(|at| at.elapsed() >= QUIET) {
                    let bytes = self.turbo.last.clone();
                    self.switches(&mut now)?;
                    self.turbo.all = Some((Instant::now(), bytes, now.clone()));
                }
                return Ok(now);
            }
        }
        // without pictures, nothing is known about what they'll come with
        let bytes = if self.turbo.flows() { self.turbo.last.clone() } else { Vec::new() };
        let all = self.settings()?;
        self.turbo.all = Some((Instant::now(), bytes, all.clone()));
        Ok(all)
    }

    pub fn attenuation(&mut self) -> Res<f64> {
        match &self.details {
            Some((_, d)) if self.turbo.tells() => Ok(d.att),
            _ => self.num("AT?"),
        }
    }

    /// How long to wait before the next picture, if they come one after the other. Reading them doesn't disturb the analyzer, so
    /// it needn't be left alone after a change.
    pub(super) fn breath(&self) -> Option<Duration> {
        let wait = match self.turbo.none {
            0 => BREATH,
            1 | 2 => 2 * PAUSE,
            _ => return None, // with these settings, they're read the normal way
        };
        self.turbo.runs.then(|| wait.saturating_sub(self.idle_since.elapsed()))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::prologix::Bus;
    use std::sync::{Arc, Mutex};

    /// That of the analyzer below. In its ROM, there's the address itself in every place, only upside down.
    pub const FIRMWARE: &str = "a950e26e44b520d76f83e4c1e9af2fa60c3ffb198c991935a6f99fac663cf247";

    /// The analyzer's memory, and what the program in it does.
    #[derive(Default)]
    pub struct Inside {
        /// By address, in words.
        pub ram: HashMap<u32, u16>,
        /// A version of the firmware that nobody knows.
        pub other: bool,
        /// How often it's not a good moment to begin, and how often there's no picture now.
        refuses: u32,
        busy: u32,
        /// A command for PRESET: so often, the limit is the firmware's own, until the program puts that right.
        preset: u32,
        silent: bool,
        /// Since it was switched on, nobody has sent HD0.
        headers: bool,
        /// Someone has opened an app. It's closed as soon as anything is said.
        app: bool,
        center: f64,
        sweeps: u8,
        asked: Vec<String>,
        pub written: Vec<u32>,
        /// Answers to these questions, instead of the usual ones.
        told: HashMap<&'static str, String>,
        /// Its keys don't work: it's under remote control since the last command, question or reading.
        pub remote: bool,
    }

    impl Inside {
        fn word(&self, at: u32) -> u16 {
            self.ram.get(&at).copied().unwrap_or(0)
        }
        pub fn long(&self, at: u32) -> u32 {
            if at < 0x10_0000 {
                return !at ^ u32::from(self.other);
            }
            u32::from(self.word(at)) << 16 | u32::from(self.word(at + 2))
        }
        pub fn set(&mut self, at: u32, v: u32) {
            self.ram.insert(at, (v >> 16) as u16);
            self.ram.insert(at + 2, v as u16);
        }
        fn runs(&self) -> bool {
            self.word(STOP + 2) == 1
        }
        /// Switched on, with some of the memory in use.
        fn boot(&mut self) {
            self.ram.clear();
            self.switched_on();
        }
        /// The same, but so shortly after it was switched off that the memory has kept what was in it.
        pub fn switched_on(&mut self) {
            self.headers = true;
            self.set(ENDINGS, 0x0B00);
            self.set(LIMIT, END);
            self.set(USED, 0x10_D684);
        }
    }

    pub struct Fake(pub Arc<Mutex<Inside>>);

    impl Bus for Fake {
        fn addr(&mut self, _: u8) -> Res<()> { Ok(()) }
        fn local(&mut self) -> Res<()> { let mut a = self.0.lock().unwrap(); a.asked.push("++loc".into()); a.remote = false; Ok(()) }
        fn name(&self) -> String { "sim".into() }
        fn spoll(&mut self) -> Res<Option<u8>> { Ok(None) }
        fn write(&mut self, s: &str) -> Res<()> {
            let mut a = self.0.lock().unwrap();
            (a.remote, a.app) = (true, false);
            if let Some((at, hex)) = s.strip_prefix("$WM").and_then(|w| w[2..].split_once(',')) {
                let at = u32::from_str_radix(at, 16).unwrap();
                for (i, four) in hex.as_bytes().chunks(4).enumerate() {
                    a.ram.insert(at + 2 * i as u32, u16::from_str_radix(std::str::from_utf8(four).unwrap(), 16).unwrap());
                }
                a.written.push(at);
                if a.word(STOP) == 1 {
                    a.set(STOP, 0); // the loop ends, and says so
                }
            } else {
                a.set(ANSWER, 0x5_A988);
                if s == "DL4" {
                    a.set(ENDINGS, DL4 << 8);
                }
                a.headers &= s != "HD0";
                if let Some(mhz) = s.strip_prefix("CF").and_then(|c| c.strip_suffix("MZ")) {
                    a.center = mhz.parse::<f64>().unwrap() * 1e6;
                }
                a.asked.push(s.into());
            }
            Ok(())
        }
        fn query(&mut self, q: &str) -> Res<String> {
            let mut a = self.0.lock().unwrap();
            (a.remote, a.app) = (true, false);
            if a.silent {
                return Ok(String::new());
            }
            a.set(ANSWER, 0x5_A988);
            if let Some(at) = q.strip_prefix("$RMLH") {
                let at = u32::from_str_radix(at, 16).unwrap();
                if at == LIMIT && a.preset > 0 {
                    a.preset -= 1;
                    return Ok(format!("{END:08X}"));
                }
                return Ok(format!("{:08X}", a.long(at)));
            }
            a.asked.push(q.into());
            if a.long(ENDINGS) >> 8 != DL4 {
                return Ok("CF 0\r".into());
            }
            if a.headers {
                return Ok(format!("{}  0", &q[..2]));
            }
            if let Some(told) = a.told.get(q) {
                return Ok(told.clone());
            }
            Ok(match q {
                "TYP?" => return Ok("R3361A".into()),
                "FA?" => a.center - 50e6,
                "FB?" => a.center + 50e6,
                "SW?" => 0.05,
                "RB?" => 1e6,
                "AT?" => 10.0,
                _ => 0.0, // 0 dBm at the top, 8 divisions of 10 dB
            }.to_string())
        }
        /// The normal way.
        fn read_raw(&mut self, _: usize) -> Res<Vec<u8>> {
            Ok([5u16.to_be_bytes().repeat(POINTS), vec![b'\n']].concat())
        }
        fn read_answer(&mut self, done: &dyn Fn(&[u8]) -> bool, release: bool) -> Res<Vec<u8>> {
            let mut a = self.0.lock().unwrap();
            a.remote = !release;
            let there = a.long(AT) == code()[0] && a.long(MARK) == MARKED;
            let answer = match a.long(ANSWER) {
                AT if there && a.refuses > 0 => { a.refuses -= 1; b"0\n".to_vec() }
                AT if there => { a.ram.insert(STOP + 2, 1); a.set(CALLED, AT + 0x100); b"1\n".to_vec() }
                SENDER if there && !a.runs() => b"X\n".to_vec(),
                SENDER if there && a.long(LIMIT) != AT => b"N\n".to_vec(),
                SENDER if there && a.app => b"A\n".to_vec(),
                SENDER if there && a.busy > 0 => { a.busy -= 1; b"N\n".to_vec() }
                SENDER if there && !a.silent => {
                    a.sweeps = a.sweeps.wrapping_add(1);
                    // one count and a bit above the bottom line, the last ones below it
                    let trace = (0..POINTS as i16).map(|i| if i < 700 { 448 + 9 } else { 448 - 80 });
                    let mut settings = [0; SETTINGS];
                    for (at, v) in [(0, a.center / 1e6 - 50.0), (8, a.center / 1e6 + 50.0), (28, 1e6), (36, 5e4), (40, 100.0)] {
                        settings[at..at + 4].copy_from_slice(&(v as i32).to_be_bytes());
                    }
                    [trace.flat_map(i16::to_be_bytes).collect(), settings.to_vec(), vec![a.sweeps, b'\n']].concat()
                }
                _ => vec![], // nobody answers
            };
            assert!(answer.is_empty() || (1..answer.len()).all(|n| !done(&answer[..n])) && done(&answer));
            Ok(answer)
        }
    }

    pub fn analyzer() -> (R3361, Arc<Mutex<Inside>>) {
        let inside = Arc::new(Mutex::new(Inside { center: 100e6, ..Inside::default() }));
        inside.lock().unwrap().boot();
        let sa = R3361::new(Box::new(Fake(inside.clone())), 8).unwrap();
        inside.lock().unwrap().asked.clear();
        (sa, inside)
    }

    /// Byte for byte the version that went through all the tests in the simulation. A new one has to do that first.
    #[test]
    fn the_program_is_the_one_that_was_tested() {
        assert_eq!(format!("{:x}", Sha256::digest(CODE)), "f41348b8f4d72ced39012bf9e956c8ffaa5044daffff291878d8a9d0c6f187a5");
    }

    #[test]
    fn the_program_has_its_fixed_places() {
        let code = code();
        assert_eq!((code[(MARK - AT) as usize / 4], code[(STOP - AT) as usize / 4]), (MARKED, 0));
        assert!(CODE.len() < (END - AT) as usize && CODE.len() - 4 * code.len() < SETTINGS + 4);
        assert!([0, 2].iter().all(|i| code[*i / 2] >> 16 == 0x6000), "it begins with two jumps");
    }

    #[test]
    fn what_comes_with_a_picture_means_the_same_as_the_answers() {
        // settings as the firmware keeps them, and what it answers then (from its simulation; 4,570 were compared that way)
        let pairs = [
            ("000000000000000000000A28000000000000000A0000000000000100000027100000000A000075300000012CFFFFFCE1FFFFFFE20304000000010000020000000C00000000C8", "000000000000E+6|0000002.6000E+9|000030.1E+0|4|2|3|000000000010E+3|000000000010E+0|0030E-3|000030.0E+0|2"),
            ("000004960056A73E000004FA0056A73E0000000A0000000000010000000186A0000F42400000753000000064FFFFFF9C000000640401000100000000010000010B0100002328", "0000001.1845E+9|0000001.2845E+9|000080.0E+0|1|2|4|000000000009E+3|000000000001E+6|0030E-3|000010.0E+0|1"),
            ("000000000001D4C0000000000001D4C0000000000000000000000300000F42400000000A0001117000000064FFFFFC19FFFFFFE20000000000010000000000000A000001D4C0", "00000012.000E+3|00000012.000E+3|-000102.9E+0|0|0|0|000000000001E+6|000000000010E+0|0070E-3|000010.0E+0|0"),
            ("FFFFFFCFFF693E40000000FA0001D4C0000000000000000000000200000027100000000A000186A00000012CFFFFFF38000000640106000000000000030000000B0000002328", "-0000000049.9E+6|0000000250.0E+6|000027.0E+0|6|2|1|000000000010E+3|000000000010E+0|0100E-3|000030.0E+0|3"),
            ("000007CC00319750000007D30066FF30000000000000000000000000000186A0000186A00000C35000000064FFFFFE89000000000602000100000000020000000C00000000C8", "00001.996325E+9|00002.003675E+9|0002.981E-3|2|2|6|000000000100E+3|000000000100E+3|0050E-3|000010.0E+0|2"),
            ("000000000001D4C0000000000001D4C0000000000000000000000000000F4240000F42400000C35000000064FFFFFE89000000000205000000000000000000000C01000000C8", "00000012.000E+3|00000012.000E+3|000069.5E+0|5|2|2|000000000001E+6|000000000001E+6|0050E-3|000010.0E+0|0"),
            ("000001F3007270E0000001F4002625A0000000000000000000000000000186A0000186A0000111700000012C00000000000000640003000000010000030000000A000001D4C0", "0000499.7500E+6|0000500.2500E+6|000010.0E+0|3|2|0|000000000100E+3|000000000100E+3|0070E-3|000030.0E+0|3"),
        ];
        let questions = ["FA?", "FB?", "RL?", "DD?", "DV?", "UN?", "RB?", "VB?", "SW?", "AT?", "DM?"];
        let (mut sa, inside) = analyzer();
        for (bytes, told) in pairs {
            let bytes: Vec<u8> = (0..SETTINGS).map(|i| u8::from_str_radix(&bytes[2 * i..2 * i + 2], 16).unwrap()).collect();
            inside.lock().unwrap().told = questions.into_iter().zip(told.split('|').map(String::from)).collect();
            sa.details = None;
            let (told, details) = (sa.scale().unwrap(), sa.details().unwrap());
            let mine = meaning(&bytes).unwrap();
            assert!(told.alike(&mine.0) && mine.0.alike(&told), "{told:?} and {:?}", mine.0);
            assert_eq!(details, mine.1);
        }
        // a step of the knob is something else
        let (scale, _) = meaning(&[0, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0, 200].into_iter().chain([0; SETTINGS - 12]).collect::<Vec<u8>>()).unwrap();
        assert!(!scale.alike(&Scale { start: scale.start + 1e6, stop: scale.stop + 1e6, ..scale.clone() }));
        assert!(!scale.alike(&Scale { reference: 0.1, ..scale.clone() }) && !scale.alike(&Scale { ndiv: 12.0, ..scale.clone() }));
        // and nothing is made up
        for (at, unknown) in [(52, 5), (52, 7), (53, 7)] {
            let mut b = [0; SETTINGS];
            b[at] = unknown;
            assert_eq!(meaning(&b), None);
        }
        assert_eq!(meaning(&[0; 10]), None);
    }

    #[test]
    fn it_takes_over_and_goes_again() {
        let (mut sa, inside) = analyzer();
        inside.lock().unwrap().refuses = 3;
        assert_eq!(sa.turbo(), json!({"on": false, "fast": false, "ended": null}));
        sa.turbo_on().unwrap();
        {
            let a = inside.lock().unwrap();
            assert!(code().iter().zip((AT..).step_by(4)).all(|(v, at)| a.long(at) == *v || at == STOP), "all of it is there");
            assert_eq!((a.long(LIMIT), a.runs()), (AT, true));
        }
        assert_eq!(sa.turbo(), json!({"on": true, "fast": true, "ended": null}));
        assert_eq!(sa.console.since(0, true)["entries"].as_array().unwrap().iter().filter(|l| l["src"] == "app").count(), 4, "DL4, CF?, HD0, and one line for all of it");
        let look = sa.look("A").unwrap();
        assert!(look.fresh && look.whole && look.done);
        assert_eq!((look.counts[0], look.counts[700], look.levels()[0], look.levels()[700]), (1, 0, -79.775, -80.0));
        assert_eq!((look.scale.start, look.details.unwrap().rbw), (50e6, 1e6));
        sa.turbo_off().unwrap();
        let a = inside.lock().unwrap();
        assert_eq!((a.long(LIMIT), a.runs()), (END, false));
        drop(a);
        let look = sa.look("A").unwrap();
        assert_eq!((look.counts[0], look.fine), (5, None));
    }

    #[test]
    fn it_only_writes_to_free_memory() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        sa.turbo_off().unwrap();
        assert!(inside.lock().unwrap().written.iter().all(|at| (0x13_6000..0x13_7000).contains(at) || [0x10_D678, 0x10_45A2].contains(at)));
        for at in [0x1A_0000, 0x18_0000, 0x13_5FFE, 0x13_6FFE, 0x10_45A0, 0x10_D676, 0] {
            assert!(sa.write_long(at, 0).unwrap_err().contains("never writes"), "{at:X}");
        }
        assert!(sa.cmd("$WMLH136000,00000000").is_err() && sa.ask("$WMLH136000,00000000").is_err(), "and nobody else can");
    }

    #[test]
    fn it_leaves_an_analyzer_alone_that_it_does_not_know() {
        let (mut sa, inside) = analyzer();
        inside.lock().unwrap().other = true;
        assert!(sa.turbo_on().unwrap_err().contains("firmware"));
        inside.lock().unwrap().other = false;
        inside.lock().unwrap().set(USED, 0x13_6800);
        assert!(sa.turbo_on().unwrap_err().contains("memory"));
        inside.lock().unwrap().set(USED, 0x10_D684);
        inside.lock().unwrap().set(LIMIT, 0x13_8000);
        assert!(sa.turbo_on().unwrap_err().contains("memory"));
        assert!(inside.lock().unwrap().written.is_empty());
        assert_eq!(sa.turbo(), json!({"on": false, "fast": false, "ended": null}));
    }

    #[test]
    fn while_there_are_only_pictures_nothing_locks_the_keys() {
        let (mut sa, inside) = analyzer();
        sa.frees_keys = true;
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        sa.settings_lately().unwrap(); // the first time, it has to ask
        sa.look("A").unwrap();
        sa.free_keys().unwrap();
        inside.lock().unwrap().asked.clear();
        for _ in 0..5 {
            assert_eq!(sa.look("A").unwrap().scale.start, 50e6);
            assert_eq!((sa.settings_lately().unwrap().start, sa.attenuation().unwrap()), (50e6, 10.0));
            assert!(!inside.lock().unwrap().remote); // reading does lock them, but they're freed with it
            sa.free_keys().unwrap();
        }
        assert_eq!(inside.lock().unwrap().asked.join(" "), "");
        // a key that takes long, too
        inside.lock().unwrap().busy = 30;
        assert!(sa.look("A").unwrap().fine.is_some());
        assert_eq!(inside.lock().unwrap().asked.join(" "), "");
        // someone turns the knob: the page follows, and still nothing is asked, or the analyzer would miss some of its steps
        for center in [200e6, 210e6, 220e6] {
            inside.lock().unwrap().center = center;
            let look = sa.look("A").unwrap();
            assert_eq!((look.scale.start, look.scale.stop, look.fresh), (center - 50e6, center + 50e6, false));
            let s = sa.settings_lately().unwrap();
            assert_eq!((s.center, s.span, s.rbw, s.att, s.model.as_str()), (center, 100e6, 1e6, 10.0, "R3361A"));
            assert!(!inside.lock().unwrap().remote);
            sa.free_keys().unwrap();
        }
        assert_eq!(inside.lock().unwrap().asked.join(" "), "");
        // not even when that's over, because the pictures tell. Only what doesn't come with them is asked, after a while
        while !sa.look("A").unwrap().fresh {}
        assert_eq!(sa.look("A").unwrap().scale.start, 170e6);
        sleep(QUIET);
        sa.look("A").unwrap();
        assert_eq!(sa.settings_lately().unwrap().start, 170e6);
        assert_eq!(inside.lock().unwrap().asked.join(" "), "TGL? TG? BA? VA? AS? AA? CL?");
        inside.lock().unwrap().asked.clear();
        sa.look("A").unwrap();
        sa.settings_lately().unwrap();
        assert!(!inside.lock().unwrap().asked.iter().any(|q| q.ends_with('?')));
        // and a command counts at once, also if nothing about it comes with the pictures
        sa.look("A").unwrap();
        sa.cmd("TG").unwrap();
        sa.look("A").unwrap();
        inside.lock().unwrap().asked.clear();
        sa.settings_lately().unwrap();
        assert!(inside.lock().unwrap().asked.contains(&"TG?".to_string()));
    }

    #[test]
    fn after_a_change_it_has_to_settle() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        assert!(sa.look("A").unwrap().fresh);
        for change in ["CF200MZ", ""] {
            if change.is_empty() { inside.lock().unwrap().center = 60e6 } else { sa.cmd(change).unwrap() }
            let t = Instant::now();
            while !sa.look("A").unwrap().fresh {
                sleep(sa.patience("A"));
            }
            let took = t.elapsed().as_secs_f64();
            assert!((0.9..1.3).contains(&took), "{change}: {took} s");
            assert_eq!(sa.turbo()["fast"], true);
        }
    }

    #[test]
    fn it_notices_when_someone_bumps_the_knob_and_turns_it_back() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        let mut next = || { sleep(Duration::from_millis(5)); sa.look("A").unwrap().fresh };
        assert!((0..9).all(|_| next()));
        // the settings are the same, only the picture takes longer: its sweep may have begun at another frequency
        for (sweeps, fresh) in [(1, false), (250, true)] {
            sleep(Duration::from_millis(1100));
            let was = inside.lock().unwrap().sweeps;
            inside.lock().unwrap().sweeps = was.wrapping_add(sweeps - 1);
            assert_eq!(next(), fresh, "{sweeps} sweeps later");
            while !next() {}
        }
    }

    #[test]
    fn it_notices_when_someone_changes_the_trigger_and_changes_it_back() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        for _ in 0..3 {
            sa.look("A").unwrap();
            sa.settings_lately().unwrap();
        }
        // the video trigger: no pictures
        inside.lock().unwrap().told.insert("TM?", "2".into());
        inside.lock().unwrap().busy = 100;
        for _ in 0..2 {
            sa.look("A").unwrap();
        }
        assert_eq!(sa.settings_lately().unwrap().trigger, "video");
        // and back to what it was
        inside.lock().unwrap().told.clear();
        inside.lock().unwrap().busy = 0;
        while sa.look("A").unwrap().fine.is_none() {}
        assert_eq!(sa.settings_lately().unwrap().trigger, "free run");
        sleep(QUIET);
        sa.look("A").unwrap();
        assert_eq!((sa.settings_lately().unwrap().trigger, sa.settings_lately().unwrap().trigger), ("free run", "free run"));
    }

    #[test]
    fn it_steps_aside_for_an_app_that_someone_opens_at_the_analyzer() {
        let (mut sa, a) = analyzer();
        sa.frees_keys = true;
        sa.turbo_on().unwrap();
        while !sa.look("A").unwrap().fresh {}
        sa.steps_aside = true;
        a.lock().unwrap().app = true;
        a.lock().unwrap().asked.clear();
        assert!(sa.look("A").is_err_and(|e| e == APP_OPEN));
        for _ in 0..5 {
            assert!(sa.app_open().unwrap());
        }
        {
            let mut a = a.lock().unwrap();
            assert!(a.app && !a.remote && a.asked.iter().all(|s| s == "++loc"), "{:?}", a.asked);
            a.app = false; // left with its softkey
        }
        assert!(!sa.app_open().unwrap());
        assert_eq!(sa.look("A").unwrap().scale.start, sa.scale().unwrap().start);
        // a data log doesn't step aside
        sa.steps_aside = false;
        sa.look("A").unwrap();
        a.lock().unwrap().app = true;
        sa.look("A").unwrap();
        assert!(!a.lock().unwrap().app && sa.turbo()["on"] == true);
    }

    #[test]
    fn without_pictures_it_reads_the_normal_way() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        // a key takes a moment
        inside.lock().unwrap().busy = 3;
        assert!(sa.look("A").unwrap().fine.is_some());
        // with these settings, there are none
        inside.lock().unwrap().busy = u32::MAX;
        for _ in 0..4 {
            assert_eq!(sa.look("A").unwrap().counts[0], 5);
        }
        assert_eq!(sa.turbo(), json!({"on": true, "fast": false, "ended": null}));
        let left = inside.lock().unwrap().busy;
        sa.look("A").unwrap();
        assert_eq!(inside.lock().unwrap().busy, left, "it doesn't try every time");
        // until there are some again
        inside.lock().unwrap().busy = 0;
        sleep(Duration::from_secs(1));
        assert!(sa.look("A").unwrap().fine.is_some());
        assert_eq!(sa.turbo()["fast"], true);
    }

    #[test]
    fn it_survives_preset_but_not_switching_off() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        sa.num("CF?").unwrap();
        inside.lock().unwrap().preset = 1;
        let written = inside.lock().unwrap().written.len();
        assert!(sa.look("A").unwrap().fine.is_some());
        assert_eq!(inside.lock().unwrap().written.len(), written + 1, "it was still running");
        // the key: the firmware's own loop runs again, and soon draws. The program is loaded and started anew
        let key = |called: u32| {
            let mut a = inside.lock().unwrap();
            a.set(LIMIT, END);
            a.set(CALLED, called);
            a.written.clear();
            a.asked.clear();
        };
        sa.num("CF?").unwrap();
        key(0x4_5136);
        sa.least_att = 30.0;
        assert!(sa.look("A").unwrap().fine.is_some());
        assert_eq!(inside.lock().unwrap().asked[..2], ["AT?", "AT30DB"], "that comes first");
        sa.least_att = 0.0;
        assert_eq!(sa.turbo(), json!({"on": true, "fast": true, "ended": null}));
        assert!(inside.lock().unwrap().written.len() > code().len() && inside.lock().unwrap().long(LIMIT) == AT);
        // as long as it's not certain whose loop that is, nothing is written
        sa.num("CF?").unwrap();
        key(AT + 0x100);
        assert_eq!(sa.look("A").unwrap().counts[0], 5);
        assert!(sa.turbo()["on"] == false && inside.lock().unwrap().written.is_empty());
        inside.lock().unwrap().set(CALLED, 0x4_5186);
        sa.turbo_on().unwrap();
        // it was off only for a moment, and the program is still in the memory. That's noticed when a picture is due, or with any question
        for asks in [false, true] {
            sa.num("CF?").unwrap();
            key(0x4_5136);
            inside.lock().unwrap().set(ENDINGS, 0x0B00);
            if asks {
                sa.num("CF?").unwrap();
            }
            assert_eq!(sa.look("A").unwrap().counts[0], 5);
            assert!(sa.turbo()["on"] == false && inside.lock().unwrap().written.is_empty());
            sa.turbo_on().unwrap();
        }
        // the same while it rests
        sa.turbo_rests().unwrap();
        inside.lock().unwrap().boot();
        inside.lock().unwrap().written.clear();
        sa.turbo_again();
        assert!(inside.lock().unwrap().written.is_empty());
        assert!(sa.turbo()["on"] == false && sa.turbo()["ended"].is_string(), "{}", sa.turbo());
        sa.turbo_on().unwrap();
        // now it's switched off and on. Until someone asks for it again, Turbo is off
        sa.num("CF?").unwrap();
        inside.lock().unwrap().boot();
        assert_eq!(sa.look("A").unwrap().counts[0], 5);
        assert!(sa.turbo()["on"] == false && sa.turbo()["ended"].as_str().unwrap().contains("switched off"), "{}", sa.turbo());
        let before = inside.lock().unwrap().written.len();
        sa.look("A").unwrap();
        assert_eq!(inside.lock().unwrap().written.len(), before);
        sa.turbo_on().unwrap();
        assert!(sa.look("A").unwrap().fine.is_some() && sa.turbo()["ended"].is_null());
    }

    #[test]
    fn it_gives_up_when_nothing_comes_any_more() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        // the program's memory is damaged, but the firmware still runs
        inside.lock().unwrap().set(MARK, 0);
        assert_eq!(sa.look("A").unwrap().counts[0], 5);
        assert!(sa.turbo()["ended"].as_str().unwrap().contains("any more pictures"), "{}", sa.turbo());
        // no answer to anything is another matter: that's an error, and may pass
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        sa.look("A").unwrap();
        sa.num("CF?").unwrap();
        inside.lock().unwrap().silent = true;
        assert!(sa.look("A").is_err());
        inside.lock().unwrap().silent = false;
        assert!(sa.look("A").unwrap().fine.is_some());
    }

    #[test]
    fn it_rests_during_measurements() {
        let (mut sa, inside) = analyzer();
        let runs = || inside.lock().unwrap().runs();
        sa.turbo_on().unwrap();
        sa.turbo_rests().unwrap();
        assert_eq!((runs(), sa.turbo()), (false, json!({"on": true, "fast": false, "ended": null})));
        assert_eq!(sa.look("A").unwrap().counts[0], 5);
        inside.lock().unwrap().written.clear();
        sa.turbo_again();
        assert!(runs() && inside.lock().unwrap().written.len() == 1, "it was still there");
        assert!(sa.look("A").unwrap().fine.is_some());
        // PRESET gives its memory back to the firmware, which nobody puts right while it rests
        sa.turbo_rests().unwrap();
        inside.lock().unwrap().set(LIMIT, END);
        sa.turbo_again();
        assert!(runs() && inside.lock().unwrap().long(LIMIT) == AT);
    }

    #[test]
    fn at_the_next_start_it_is_off() {
        let (mut sa, inside) = analyzer();
        sa.turbo_on().unwrap();
        let mut next = R3361::new(Box::new(Fake(inside.clone())), 8).unwrap(); // the first one was killed
        assert_eq!(next.turbo_left_over(), Ok(true));
        let a = inside.lock().unwrap();
        assert_eq!((a.long(LIMIT), a.runs()), (END, false));
        drop(a);
        assert_eq!(next.turbo_left_over(), Ok(false));
    }
}
