//! Apps for the analyzer's own screen: a maze and a waterfall in its settings memory, and a menu with thirteen more in its working
//! memory. All of them start with its USER key. docs/APPS.md tells more, and apps/ has the programs.
//!
//! Like Turbo, this writes to the analyzer's memory, and `put` keeps it to the places in `OURS`.
use super::R3361;
use crate::prologix::Res;
use sha2::{Digest, Sha256};
use std::ops::Range;

const MAZE: &[u8] = include_bytes!("../../apps/maze.bin");
const FALL: &[u8] = include_bytes!("../../apps/fall.bin");
const GUARD: &[u8] = include_bytes!("../../apps/guard.bin");
const CART: &[u8] = include_bytes!("../../apps/cart.bin");
const CALLS: &str = include_str!("../../apps/calls.txt");
const CHOSEN: &str = include_str!("../../apps/chosen.txt");

/// The settings memory, which has a battery. Channels 1 and 2 of its SAVE key keep their traces where the maze and the waterfall go.
pub const MEMORY: Range<u32> = 0x18_0000..0x18_4000;
/// What the six softkeys of USER do: the address of a record for each, or 0.
const MENU: Range<u32> = 0x18_28BA..0x18_28D2;
const TRACES: Range<u32> = 0x18_1406..0x18_1EFE;
/// Three such records, each with a check of its program: a softkey stays blank if one bit of that is wrong.
const RECORDS: Range<u32> = 0x18_3F50..0x18_3FF0;
const RECORD: u32 = 10;
/// Working memory. The firmware's memory manager begins far below it, and the menu keeps it out.
pub(super) const APPS: Range<u32> = 0x11_7000..0x12_2000;
const OURS: [Range<u32>; 4] = [MENU, TRACES, RECORDS, APPS];

/// SHA-256 of the 16 bytes at each of the places in the firmware that the apps call.
#[cfg(not(test))]
const FIRMWARE: &str = "b322e32a4ad9a9a399240b7a135a1103ef12e16c25e162e7bb2d29110ac5505a";
#[cfg(test)]
use tests::FIRMWARE;
/// The records of the first version, which was never published.
const FIRST: [u32; 6] = [0x18_3F80, 0x18_3F8A, 0, 0, 0, 0];

/// So much is written or read at a time, before the job looks whether it should stop.
pub const CHUNK: usize = 128;

/// What's behind the USER key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Behind {
    Nothing,
    Ours,
    /// An earlier version of the same.
    Older,
    /// Something of the analyzer's owner: softkeys that they've chosen, or traces that they've saved.
    Theirs { keys: bool, traces: bool },
}

pub struct Look {
    pub behind: Behind,
    /// The thirteen in working memory. They're gone after switching off.
    pub loaded: bool,
}

/// Told how many bytes are done. An error ends it.
pub type Step<'a> = &'a mut dyn FnMut(usize) -> Res<()>;

fn padded(parts: &[&[u8]]) -> Vec<u8> {
    let mut all = vec![];
    for p in parts {
        all.extend_from_slice(p);
        all.resize(all.len().next_multiple_of(4), 0);
    }
    all
}

fn longs(b: &[u8]) -> impl DoubleEndedIterator<Item = u32> + ExactSizeIterator + '_ {
    b.as_chunks::<4>().0.iter().map(|c| u32::from_be_bytes(*c))
}

fn records() -> [u32; 6] {
    std::array::from_fn(|i| if i < 3 { RECORDS.start + i as u32 * RECORD } else { 0 })
}

/// How many bytes `apps_load` writes and reads, for the progress. The copy of the settings memory comes on top.
pub fn work(battery: bool) -> usize {
    2 * padded(&[CART]).len() + if battery { 2 * (TRACES.len() + RECORDS.len()) } else { 0 }
}

/// Where the menu keeps which of the thirteen is chosen.
fn chosen() -> Res<u32> {
    let offset = CHOSEN.trim().strip_prefix("chosen ").and_then(|c| u32::from_str_radix(c, 16).ok()).ok_or("chosen.txt")?;
    Ok(APPS.end + offset)
}

/// What's in a copy of the settings memory.
pub fn behind(memory: &[u8]) -> Behind {
    let part = |r: &Range<u32>| &memory[(r.start - MEMORY.start) as usize..(r.end - MEMORY.start) as usize];
    let menu: Vec<u32> = longs(part(&MENU)).collect();
    let is = |r, b: &[u8]| part(r).starts_with(b);
    if menu == records() && is(&TRACES, &padded(&[MAZE, FALL])) && is(&RECORDS, &padded(&[GUARD])) {
        Behind::Ours
    } else if menu == FIRST || menu == records() && !is(&RECORDS, &padded(&[GUARD])) {
        Behind::Older
    } else {
        // records that point to our own are left over from a load that was stopped
        let keys = menu.iter().any(|m| *m != 0 && !records().contains(m));
        let traces = part(&TRACES).iter().any(|b| *b != 0) && !longs(part(&TRACES)).zip(longs(&padded(&[MAZE, FALL]))).all(|(a, b)| a == b || a == 0);
        if keys || traces { Behind::Theirs { keys, traces } } else { Behind::Nothing }
    }
}

impl R3361 {
    fn bytes_at(&mut self, at: Range<u32>, step: Step) -> Res<Vec<u8>> {
        let mut out = Vec::with_capacity(at.len());
        for a in at.step_by(4) {
            out.extend(self.read_long(a)?.to_be_bytes());
            if out.len().is_multiple_of(CHUNK) {
                step(CHUNK)?;
            }
        }
        Ok(out)
    }

    fn put(&mut self, at: u32, data: &[u8], step: Step) -> Res<()> {
        let end = at + data.len() as u32;
        if !data.len().is_multiple_of(4) || !OURS.iter().any(|r| r.start <= at && end <= r.end) {
            return Err(format!("EasyATE never writes to {at:X}"));
        }
        for (i, v) in longs(data).enumerate() {
            self.write_memory(at + 4 * i as u32, &format!("{v:08X}"))?;
            if i % 8 == 7 {
                self.ask("TYP?")?; // or more would pile up than the adapter can take
            }
            if (4 * i + 4).is_multiple_of(CHUNK) {
                step(CHUNK)?;
            }
        }
        self.ask("TYP?").map(|_| ())
    }

    /// The firmware that the apps are made for, and the working memory that they need is free.
    fn apps_fit(&mut self) -> Res<()> {
        let mut sum = Sha256::new();
        for call in CALLS.lines() {
            let at = u32::from_str_radix(call, 16).map_err(|e| e.to_string())?;
            for a in (at..at + 16).step_by(4) {
                sum.update(self.read_long(a)?.to_be_bytes());
            }
        }
        if format!("{:x}", sum.finalize()) != FIRMWARE {
            return Err("the apps only work with firmware F00 from March 1994, and this analyzer has another one. Nothing was changed".into());
        }
        let used = self.memory_used()?;
        if used >= APPS.start {
            return Err("the analyzer uses the memory that the apps need. Press PRESET, and try again".into());
        }
        Ok(())
    }

    /// Only reads, and only samples, so it takes about a second. The analyzer itself checks every bit before it starts one.
    pub fn apps_look(&mut self) -> Res<Look> {
        self.summed_up("(Are the apps there?)", |sa| {
            sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
            let menu = sa.bytes_at(MENU, &mut |_| Ok(()))?;
            let menu: Vec<u32> = longs(&menu).collect();
            // the last ones have what makes the check sum right, so another version shows there
            let mut same = |at: u32, data: &[u8], every: usize| {
                let last = data.len() / 4 - 1;
                for (i, v) in longs(data).enumerate().filter(|(i, _)| i % every == 0 || *i == last) {
                    if sa.read_long(at + 4 * i as u32)? != v {
                        return Ok::<_, String>(false);
                    }
                }
                Ok(true)
            };
            let guard = menu == records() && same(RECORDS.start, &padded(&[GUARD]), 1)?; // it knows how long the others are, and changes with them
            let ours = guard && same(TRACES.start, &padded(&[MAZE, FALL]), 40)?;
            let loaded = same(APPS.start, &padded(&[CART]), 400)?;
            let behind = if ours {
                Behind::Ours
            } else if menu == FIRST || menu == records() && !guard {
                Behind::Older
            } else {
                let mut traces = false;
                for a in TRACES.step_by(128) {
                    traces |= sa.read_long(a)? != 0;
                }
                let keys = menu.iter().any(|m| *m != 0 && !records().contains(m));
                if keys || traces { Behind::Theirs { keys, traces } } else { Behind::Nothing }
            };
            Ok(Look { behind, loaded })
        })
    }

    /// All of the settings memory, as a copy to keep.
    pub fn settings_memory(&mut self, step: Step) -> Res<Vec<u8>> {
        self.summed_up("(Copy of the settings memory)", |sa| sa.bytes_at(MEMORY, step))
    }

    /// `battery`: the maze, the waterfall and the entries of the menu, too. Otherwise only what's gone after switching off.
    pub fn apps_load(&mut self, battery: bool, step: Step) -> Res<()> {
        self.summed_up("(Load the apps)", |sa| {
            sa.num("SW?")?;
            sa.apps_fit()?;
            let written = |sa: &mut Self, at: u32, data: &[u8], step: Step| {
                sa.put(at, data, step)?;
                if sa.bytes_at(at..at + data.len() as u32, step)? != data {
                    return Err("the apps didn't arrive in one piece. Try again".to_string());
                }
                Ok(())
            };
            if battery {
                sa.apps_menu([0; 6])?; // nothing may point there meanwhile
                for (r, mut data) in [(&TRACES, padded(&[MAZE, FALL])), (&RECORDS, padded(&[GUARD]))] {
                    data.resize(r.len(), 0);
                    written(sa, r.start, &data, step)?;
                }
            }
            written(sa, APPS.start, &padded(&[CART]), step)?;
            if battery { sa.apps_menu(records()) } else { Ok(()) }
        })
    }

    fn apps_menu(&mut self, to: [u32; 6]) -> Res<()> {
        self.put(MENU.start, &to.map(u32::to_be_bytes).concat(), &mut |_| Ok(()))
    }

    /// Take everything out again. Whoever calls this knows that it's ours.
    pub fn apps_remove(&mut self, step: Step) -> Res<()> {
        self.summed_up("(Take the apps out)", |sa| {
            sa.apps_menu([0; 6])?;
            for r in [TRACES, RECORDS] {
                sa.put(r.start, &vec![0; r.len()], step)?;
            }
            sa.put(APPS.start, &[0; 64], step) // that's enough, its check sum is wrong then
        })
    }

    /// Choose this one in the list of the thirteen, and free the keys. From here on, everything's done with them: USER, and a softkey. An
    /// app ends as soon as anything is said to the analyzer.
    pub fn apps_open(&mut self, app: Option<usize>) -> Res<()> {
        self.summed_up("(Over to the apps)", |sa| {
            sa.num("SW?")?;
            if let Some(app) = app {
                sa.write_memory(chosen()?, &format!("{app:04X}"))?;
            }
            Ok::<_, String>(())
        })?;
        self.local()
    }
}

#[cfg(test)]
mod tests {
    use super::super::turbo::tests::{analyzer, Inside};
    use super::*;

    /// That of the invented analyzer.
    pub const FIRMWARE: &str = "cdab997eaec0a8d71bfb359280a35fee96c5b4adcc60e20c83bab10077401c9a";

    fn nothing(_: usize) -> Res<()> {
        Ok(())
    }
    /// What's in the memory of the invented analyzer.
    fn copy(inside: &Inside, at: Range<u32>) -> Vec<u8> {
        at.step_by(4).flat_map(|a| inside.long(a).to_be_bytes()).collect()
    }

    #[test]
    fn the_programs_belong_together() {
        // each part's words add up to BA69, and the guard checks exactly these parts before it starts one of them
        let sum = |b: &[u8]| b.as_chunks::<2>().0.iter().fold(0u16, |a, w| a.wrapping_add(u16::from_be_bytes(*w)));
        let battery = padded(&[MAZE, FALL]);
        assert_eq!((sum(&battery), sum(&padded(&[CART]))), (0xBA69, 0xBA69));
        assert!(battery.len() <= TRACES.len() && GUARD.len() <= RECORDS.len() && padded(&[CART]).len() <= APPS.len());
        for n in [battery.len(), padded(&[CART]).len()] {
            let words = (n / 2 - 1) as u16;
            assert!(GUARD.windows(2).any(|w| w == words.to_be_bytes()), "the guard is for another length than {n}");
        }
        assert_eq!(CALLS.lines().count(), 13);
        assert!(MEMORY.contains(&MENU.start) && MENU.len() == 24);
    }

    #[test]
    fn loading_and_taking_out() {
        let (mut sa, inside) = analyzer();
        let look = |sa: &mut R3361| sa.apps_look().map(|l| (l.behind, l.loaded)).unwrap();
        assert_eq!(look(&mut sa), (Behind::Nothing, false));
        let mut done = 0;
        sa.apps_load(true, &mut |n| { done += n; Ok(()) }).unwrap();
        assert!(done <= work(true) && done + 1000 > work(true), "{done} of {}", work(true));
        assert_eq!(look(&mut sa), (Behind::Ours, true));
        assert_eq!(behind(&sa.settings_memory(&mut nothing).unwrap()), Behind::Ours);
        // all of it went to places of ours
        assert!(inside.lock().unwrap().written.iter().all(|a| OURS.iter().any(|r| r.contains(a))));
        sa.apps_open(Some(7)).unwrap();
        assert_eq!(inside.lock().unwrap().long(chosen().unwrap()) >> 16, 7);
        assert!(!inside.lock().unwrap().remote);
        // switched off: only the battery keeps its part
        inside.lock().unwrap().ram.retain(|a, _| MEMORY.contains(a) || *a < 0x11_0000);
        assert_eq!(look(&mut sa), (Behind::Ours, false));
        inside.lock().unwrap().written.clear();
        sa.apps_load(false, &mut nothing).unwrap();
        assert!(inside.lock().unwrap().written.iter().all(|a| APPS.contains(a)));
        assert_eq!(look(&mut sa), (Behind::Ours, true));
        sa.apps_remove(&mut nothing).unwrap();
        assert_eq!(look(&mut sa), (Behind::Nothing, false));
        assert!(copy(&inside.lock().unwrap(), MEMORY).iter().all(|b| *b == 0));
    }

    #[test]
    fn what_was_there_before() {
        let (mut sa, inside) = analyzer();
        let both = |sa: &mut R3361| {
            let (quick, whole) = (sa.apps_look().unwrap().behind, behind(&sa.settings_memory(&mut nothing).unwrap()));
            assert_eq!(quick, whole);
            whole
        };
        let set = |at, v| inside.lock().unwrap().set(at, v);
        set(MENU.start, 0x5_1234); // a softkey that its owner has put there
        assert_eq!(both(&mut sa), Behind::Theirs { keys: true, traces: false });
        set(MENU.start, 0);
        for a in TRACES.step_by(4) {
            set(a, 0x01C0_01D3); // a saved trace
        }
        assert_eq!(both(&mut sa), Behind::Theirs { keys: false, traces: true });
        for (a, v) in MENU.step_by(4).zip(FIRST) {
            set(a, v);
        }
        assert_eq!(both(&mut sa), Behind::Older);
        sa.apps_load(true, &mut nothing).unwrap();
        set(RECORDS.start + 40, 1); // the guard of another version
        assert_eq!(both(&mut sa), Behind::Older);
        sa.apps_load(true, &mut nothing).unwrap();
        // SAVE has put a trace over the maze
        for a in (TRACES.start..TRACES.start + 0x57C).step_by(4) {
            set(a, 0x01C0_01D3);
        }
        assert_eq!(both(&mut sa), Behind::Theirs { keys: false, traces: true });
    }

    #[test]
    fn when_it_cant_be_loaded() {
        let (mut sa, inside) = analyzer();
        inside.lock().unwrap().other = true;
        assert!(sa.apps_load(true, &mut nothing).unwrap_err().contains("another one"));
        inside.lock().unwrap().other = false;
        inside.lock().unwrap().set(0x10_D67C, APPS.start);
        assert!(sa.apps_load(true, &mut nothing).unwrap_err().contains("PRESET"));
        assert!(inside.lock().unwrap().written.is_empty());
        inside.lock().unwrap().set(0x10_D67C, 0x10_D684);
        // stopped on the way: no softkey starts what isn't whole, and it isn't taken for something of the owner's
        let mut left = 30;
        assert_eq!(sa.apps_load(true, &mut |_| { left -= 1; if left == 0 { Err("stopped".into()) } else { Ok(()) } }).unwrap_err(), "stopped");
        assert!(copy(&inside.lock().unwrap(), MENU).iter().all(|b| *b == 0));
        assert_eq!(behind(&sa.settings_memory(&mut nothing).unwrap()), Behind::Nothing);
        for (at, data) in [(0x18_0000, 4), (MENU.end - 4, 8), (APPS.end, 4), (APPS.start, 3)] {
            assert!(sa.put(at, &vec![0; data], &mut nothing).is_err(), "{at:X}");
        }
        assert!(inside.lock().unwrap().written.iter().all(|a| OURS.iter().any(|r| r.contains(a))));
    }
}
