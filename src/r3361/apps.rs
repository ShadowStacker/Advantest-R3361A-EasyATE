//! Apps for the analyzer's own screen: a maze and a waterfall in its settings memory, and a menu with thirteen more in its working
//! memory. Any choice of them can be loaded. All start with its USER key. docs/APPS.md tells more, and apps/ has the programs.
//!
//! Like Turbo, this writes to the analyzer's memory, and `put` keeps it to the places in `OURS`.
use super::R3361;
use crate::prologix::Res;
use sha2::{Digest, Sha256};
use std::ops::Range;
use std::sync::OnceLock;

const MAZE: &[u8] = include_bytes!("../../apps/maze.bin");
const FALL: &[u8] = include_bytes!("../../apps/fall.bin");
const GUARD: &[u8] = include_bytes!("../../apps/guard.bin");
const CART: &[u8] = include_bytes!("../../apps/cart.bin");
/// Where the parts of CART belong: name, from, to, and which other part it needs. The last one is the core, which all of them share.
const PARTS: &str = include_str!("../../apps/parts.txt");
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
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Behind {
    /// None of our apps. There may be something of the analyzer's owner, though.
    #[default]
    Nothing,
    Ours,
    /// An earlier version of the same.
    Older,
}

/// A choice of the apps, one bit for each.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Set(u32);

const IN_BATTERY: [&str; 2] = ["maze", "fall"]; // behind softkeys 1 and 2, and with the first two bits

impl Set {
    fn bit(name: &str) -> Option<u32> {
        IN_BATTERY.iter().position(|n| *n == name).or_else(|| programs().position(|p| p.name == name).map(|i| i + 2)).map(|i| 1 << i)
    }
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Res<Self> {
        names.into_iter().try_fold(Self(0), |set, n| Ok(Self(set.0 | Self::bit(n).ok_or_else(|| format!("there's no app {n}"))?)))
    }
    pub fn names(self) -> Vec<&'static str> {
        IN_BATTERY.into_iter().chain(programs().map(|p| p.name)).filter(|n| self.has(n)).collect()
    }
    pub fn has(self, name: &str) -> bool {
        Self::bit(name).is_some_and(|b| self.0 & b != 0)
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    fn battery(self) -> bool {
        self.0 & 3 != 0
    }
    /// The parts of CART that belong to it.
    fn parts(self) -> Vec<&'static Part> {
        let on: Vec<&Part> = programs().filter(|p| self.has(p.name)).collect();
        parts().iter().filter(|p| on.iter().any(|o| o.name == p.name || o.needs == Some(p.name) || p.name == "core")).collect()
    }
}

pub struct Part {
    pub name: &'static str,
    pub at: Range<u32>,
    pub needs: Option<&'static str>,
}

impl Part {
    fn data(&self) -> &'static [u8] {
        &CART[(self.at.start - APPS.start) as usize..(self.at.end - APPS.start) as usize]
    }
}

pub fn parts() -> &'static [Part] {
    static ALL: OnceLock<Vec<Part>> = OnceLock::new();
    ALL.get_or_init(|| {
        let hex = |t: &str| u32::from_str_radix(t, 16).expect("parts.txt");
        PARTS.lines().map(|l| l.split(' ').collect::<Vec<_>>()).map(|w| Part { name: w[0], at: hex(w[1])..hex(w[2]), needs: w.get(3).copied() }).collect()
    })
}

/// The thirteen, in the order of the analyzer's own list.
fn programs() -> impl DoubleEndedIterator<Item = &'static Part> {
    parts().iter().filter(|p| !["ray", "core"].contains(&p.name))
}

/// What the maze and the waterfall take of the settings memory (they only come together), and the guard, which every choice needs.
pub fn battery_sizes() -> [usize; 2] {
    [TRACES.len(), RECORDS.len()]
}

/// What's in the analyzer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Look {
    pub behind: Behind,
    /// Those that can be started now. The ones in working memory are gone after switching off.
    pub inside: Set,
    /// Its owner has chosen softkeys of their own for USER.
    pub keys: bool,
    /// Something of the owner's is in channels 1 and 2, where the maze and the waterfall go.
    pub traces: bool,
    /// The maze and the waterfall are there, even if no softkey starts them.
    code: bool,
    /// The parts of CART that are there.
    loaded: Vec<&'static str>,
}

impl Look {
    /// What the settings memory tells. `code`: whether TRACES has our two, `used`: whether it has something else, or a part of them.
    fn new(menu: &[u32], guard: bool, code: bool, used: bool) -> Self {
        let ours = menu.iter().any(|m| *m != 0) && menu.iter().zip(records()).all(|(m, r)| *m == 0 || *m == r);
        let behind = if ours && guard { Behind::Ours } else if menu == FIRST || ours { Behind::Older } else { Behind::Nothing };
        let start = |i: usize| u32::from(behind == Behind::Ours && code && menu[i] != 0) << i;
        // records that point to our own are left over from a load that was stopped
        let keys = behind == Behind::Nothing && menu.iter().any(|m| *m != 0 && !records().contains(m));
        Self { behind, inside: Set(start(0) | start(1)), keys, traces: used && !code && behind != Behind::Older, code, loaded: vec![] }
    }

    /// The same, with what a whole copy of the settings memory tells instead of samples.
    pub fn with(&self, copy: &[u8]) -> Self {
        let look = look_at(copy);
        Self { inside: Set(look.inside.0 | self.inside.0 & !3), loaded: self.loaded.clone(), ..look }
    }

    /// Whether loading these replaces something of the owner's.
    pub fn in_the_way(&self, want: Set) -> bool {
        self.keys || self.traces && want.battery()
    }
}

/// What has to be done to get from what's there to a choice.
struct Way {
    guard: bool,
    code: bool,
    parts: Vec<&'static Part>,
}

impl Way {
    fn new(now: &Look, want: Set) -> Self {
        let parts = if want.parts().len() > 1 { want.parts() } else { vec![] }; // the core alone is of no use
        Self { guard: now.behind != Behind::Ours, code: want.battery() && !now.code, parts: parts.into_iter().filter(|p| !now.loaded.contains(&p.name)).collect() }
    }
}

/// Whether a copy of the settings memory comes first, and how many bytes `apps_load` writes and reads.
pub fn work(now: &Look, want: Set) -> (bool, usize) {
    let way = Way::new(now, want);
    let sum = way.parts.iter().map(|p| p.data().len()).sum::<usize>() + if way.guard { RECORDS.len() } else { 0 } + if way.code { TRACES.len() } else { 0 };
    (way.guard || way.code, 2 * sum)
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

/// Where the menu keeps which of the thirteen is chosen.
fn chosen() -> Res<u32> {
    let offset = CHOSEN.trim().strip_prefix("chosen ").and_then(|c| u32::from_str_radix(c, 16).ok()).ok_or("chosen.txt")?;
    Ok(APPS.end + offset)
}

/// What's in a copy of the settings memory. It doesn't know about the working memory.
pub fn look_at(memory: &[u8]) -> Look {
    let part = |r: &Range<u32>| &memory[(r.start - MEMORY.start) as usize..(r.end - MEMORY.start) as usize];
    let is = |r, b: &[u8]| part(r).starts_with(b);
    let code = padded(&[MAZE, FALL]);
    let whole = is(&TRACES, &code);
    // something of ours that was stopped on the way isn't the owner's
    let used = !whole && (longs(part(&TRACES)).zip(longs(&code)).any(|(a, b)| a != b && a != 0) || part(&TRACES)[code.len()..].iter().any(|b| *b != 0));
    Look::new(&longs(part(&MENU)).collect::<Vec<_>>(), is(&RECORDS, &padded(&[GUARD])), whole, used)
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
        step(out.len() % CHUNK)?;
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
        self.ask("TYP?")?;
        step(data.len() % CHUNK)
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
            // the first or last ones have what makes the sum right, and the number of the version, so another version shows there
            let mut same = |at: u32, data: &[u8], every: usize| {
                let last = data.len() / 4 - 1;
                for (i, v) in longs(data).enumerate().filter(|(i, _)| i % every == 0 || *i == last) {
                    if sa.read_long(at + 4 * i as u32)? != v {
                        return Ok::<_, String>(false);
                    }
                }
                Ok(true)
            };
            let guard = menu.iter().any(|m| records().contains(m) && *m != 0) && same(RECORDS.start, &padded(&[GUARD]), 1)?; // it knows how long the core is, and changes with it
            let code = padded(&[MAZE, FALL]);
            let whole = same(TRACES.start, &code, 40)?;
            // the version's number is in the core's third and fourth words, so look at all of its beginning
            let core = parts().iter().find(|p| p.name == "core").ok_or("parts.txt")?;
            let mut loaded = vec![];
            if same(core.at.start, &core.data()[..16], 1)? {
                for p in parts() {
                    if same(p.at.start, p.data(), 200)? {
                        loaded.push(p.name);
                    }
                }
            }
            let mut used = false;
            if !whole {
                for a in TRACES.step_by(128) {
                    let own = code.get((a - TRACES.start) as usize..).and_then(|c| longs(c).next()).unwrap_or(0);
                    used |= ![0, own].contains(&sa.read_long(a)?);
                }
            }
            let mut look = Look::new(&menu, guard, whole, used);
            if look.behind == Behind::Ours && menu[2] != 0 && loaded.contains(&"core") {
                let on = programs().filter(|p| loaded.contains(&p.name) && p.needs.is_none_or(|n| loaded.contains(&n)));
                look.inside = Set(on.fold(look.inside.0, |s, p| s | Set::bit(p.name).unwrap_or(0)));
            }
            look.loaded = loaded;
            Ok(look)
        })
    }

    /// All of the settings memory, as a copy to keep.
    pub fn settings_memory(&mut self, step: Step) -> Res<Vec<u8>> {
        self.summed_up("(Copy of the settings memory)", |sa| sa.bytes_at(MEMORY, step))
    }

    /// From what's there to exactly this choice. Only writes what's missing. `now`: the last look, or what a copy of the memory told.
    pub fn apps_load(&mut self, now: &Look, want: Set, step: Step) -> Res<()> {
        self.summed_up("(Load the apps)", |sa| {
            sa.num("SW?")?;
            sa.apps_fit()?;
            let way = Way::new(now, want);
            let written = |sa: &mut Self, at: u32, data: &[u8], step: Step| {
                sa.put(at, data, step)?;
                if sa.bytes_at(at..at + data.len() as u32, step)? != data {
                    return Err("the apps didn't arrive in one piece. Try again".to_string());
                }
                Ok(())
            };
            let filled = |r: &Range<u32>, mut data: Vec<u8>| {
                data.resize(r.len(), 0);
                data
            };
            // nothing may point to what isn't whole
            let softkeys = |sa: &mut Self, ready: [bool; 3]| sa.apps_menu(std::array::from_fn(|i| if i < 3 && ready[i] { records()[i] } else { 0 }));
            let run = programs().any(|p| want.has(p.name));
            let ready = [want.has("maze"), want.has("fall"), run];
            if way.guard || way.code {
                softkeys(sa, [false, false, !way.guard && run])?;
            }
            if way.code {
                written(sa, TRACES.start, &filled(&TRACES, padded(&[MAZE, FALL])), step)?;
            }
            if way.guard {
                written(sa, RECORDS.start, &filled(&RECORDS, padded(&[GUARD])), step)?;
            }
            // those that aren't wanted any more lose the number of their version. The analyzer doesn't list them then
            let stay = want.parts();
            for p in parts().iter().filter(|p| p.name != "core" && now.loaded.contains(&p.name) && !stay.iter().any(|s| s.name == p.name)) {
                sa.put(p.at.start, &[0; 4], &mut |_| Ok(()))?;
            }
            for p in way.parts.iter().rev() {
                written(sa, p.at.start, p.data(), step)?; // the core first
            }
            softkeys(sa, ready)?;
            if now.code && !want.battery() {
                sa.put(TRACES.start, &vec![0; TRACES.len()], &mut |_| Ok(()))?;
            }
            Ok(())
        })
    }

    fn apps_menu(&mut self, to: [u32; 6]) -> Res<()> {
        self.put(MENU.start, &to.map(u32::to_be_bytes).concat(), &mut |_| Ok(()))
    }

    /// Take everything out again. Whoever calls this knows that it's ours. If the maze and the waterfall aren't there, channels 1 and 2 stay as they are.
    pub fn apps_remove(&mut self, now: &Look, step: Step) -> Res<()> {
        self.summed_up("(Take the apps out)", |sa| {
            sa.apps_menu([0; 6])?;
            for r in if now.code || now.behind == Behind::Older { vec![TRACES, RECORDS] } else { vec![RECORDS] } {
                sa.put(r.start, &vec![0; r.len()], step)?;
            }
            // that's enough, their numbers are wrong then
            for p in parts() {
                sa.put(p.at.start, &[0; 16], step)?;
            }
            Ok(())
        })
    }

    /// Choose this one in the analyzer's own list, if it's there, and free the keys. From here on, everything's done with them: USER, and a softkey. An
    /// app ends as soon as anything is said to the analyzer.
    pub fn apps_open(&mut self, app: &str) -> Res<()> {
        self.summed_up("(Over to the apps)", |sa| {
            sa.num("SW?")?;
            if let Some(app) = programs().position(|p| p.name == app) {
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

    fn all() -> Set {
        Set::of(IN_BATTERY.into_iter().chain(programs().map(|p| p.name))).unwrap()
    }
    fn some(names: &[&str]) -> Set {
        Set::of(names.iter().copied()).unwrap()
    }
    /// As EasyATE does it, without the copy. Returns how many bytes it was.
    fn load(sa: &mut R3361, want: Set) -> usize {
        let now = sa.apps_look().unwrap();
        let mut done = 0;
        sa.apps_load(&now, want, &mut |n| { done += n; Ok(()) }).unwrap();
        assert_eq!(done, work(&now, want).1);
        done
    }

    #[test]
    fn the_programs_belong_together() {
        // each part's words add up to BA69. The guard checks the maze, the waterfall and the core before it starts one of them, and the core the rest
        let sum = |b: &[u8]| b.as_chunks::<2>().0.iter().fold(0u16, |a, w| a.wrapping_add(u16::from_be_bytes(*w)));
        let battery = padded(&[MAZE, FALL]);
        assert_eq!(sum(&battery), 0xBA69);
        assert!(battery.len() <= TRACES.len() && GUARD.len() <= RECORDS.len() && CART.len() <= APPS.len());
        let core = parts().last().unwrap();
        assert_eq!((core.name, parts().len(), programs().count()), ("core", 15, 13));
        let mut places: Vec<_> = parts().iter().map(|p| (p.at.start, p.at.end)).collect();
        places.sort_unstable();
        assert!(places[0].0 == APPS.start && places.windows(2).all(|w| w[0].1 == w[1].0) && places[14].1 == APPS.start + CART.len() as u32);
        for p in parts() {
            let number = if p.name == "core" { 6 } else { 0 };
            assert_eq!((sum(p.data()), p.data().len() % 4, &p.data()[number..number + 4]), (0xBA69, 0, &parts()[0].data()[..4]), "{}", p.name);
        }
        for n in [battery.len(), core.data().len()] {
            let words = (n / 2 - 1) as u16;
            assert!(GUARD.windows(2).any(|w| w == words.to_be_bytes()), "the guard is for another length than {n}");
        }
        assert_eq!(CALLS.lines().count(), 13);
        assert!(MEMORY.contains(&MENU.start) && MENU.len() == 24);
        assert!(Set::of(["snake", "ray"]).is_err());
    }

    #[test]
    fn loading_and_taking_out() {
        let (mut sa, inside) = analyzer();
        let look = |sa: &mut R3361| sa.apps_look().map(|l| (l.behind, l.inside)).unwrap();
        assert_eq!(look(&mut sa), (Behind::Nothing, Set::default()));
        load(&mut sa, all());
        assert_eq!(look(&mut sa), (Behind::Ours, all()));
        assert_eq!(look_at(&sa.settings_memory(&mut nothing).unwrap()).behind, Behind::Ours);
        // all of it went to places of ours
        assert!(inside.lock().unwrap().written.iter().all(|a| OURS.iter().any(|r| r.contains(a))));
        sa.apps_open("breakout").unwrap();
        assert_eq!(inside.lock().unwrap().long(chosen().unwrap()) >> 16, 7);
        assert!(!inside.lock().unwrap().remote);
        // switched off: only the battery keeps its part
        inside.lock().unwrap().ram.retain(|a, _| MEMORY.contains(a) || *a < 0x11_0000);
        assert_eq!(look(&mut sa), (Behind::Ours, some(&["maze", "fall"])));
        inside.lock().unwrap().written.clear();
        load(&mut sa, all());
        assert!(inside.lock().unwrap().written.iter().all(|a| APPS.contains(a) || MENU.contains(a)));
        assert_eq!(look(&mut sa), (Behind::Ours, all()));
        let now = sa.apps_look().unwrap();
        sa.apps_remove(&now, &mut nothing).unwrap();
        assert_eq!(look(&mut sa), (Behind::Nothing, Set::default()));
        assert!(copy(&inside.lock().unwrap(), MEMORY).iter().all(|b| *b == 0));
    }

    #[test]
    fn any_choice() {
        let (mut sa, inside) = analyzer();
        let menu = || longs(&copy(&inside.lock().unwrap(), MENU)).map(|m| m != 0).take(3).collect::<Vec<_>>();
        let traces = || copy(&inside.lock().unwrap(), TRACES);
        for a in TRACES.step_by(4) {
            inside.lock().unwrap().set(a, 0x01C0_01D3); // a saved trace of the owner's
        }
        // without the maze and the waterfall, it isn't in the way, and stays
        let now = sa.apps_look().unwrap();
        assert!(now.traces && !now.in_the_way(some(&["snake"])) && now.in_the_way(some(&["snake", "maze"])));
        let first = load(&mut sa, some(&["snake", "fox"]));
        assert_eq!((sa.apps_look().unwrap().inside, menu()), (some(&["snake", "fox"]), vec![false, false, true]));
        assert!(traces().iter().step_by(4).all(|b| *b == 1) && first < CART.len());
        // one more: only that one is written
        inside.lock().unwrap().written.clear();
        load(&mut sa, some(&["snake", "fox", "hop"]));
        let hop = &parts()[0].at;
        assert!(inside.lock().unwrap().written.iter().all(|a| hop.contains(a) || MENU.contains(a)));
        // one that shares a part with another one stays when that is taken out
        load(&mut sa, some(&["shooter"]));
        let now = sa.apps_look().unwrap();
        assert_eq!((now.inside, now.traces, menu()), (some(&["shooter"]), true, vec![false, false, true]));
        sa.apps_remove(&now, &mut nothing).unwrap();
        assert!(traces().iter().step_by(4).all(|b| *b == 1));
        // the owner's trace may go: only the waterfall
        load(&mut sa, some(&["fall"]));
        let now = sa.apps_look().unwrap();
        assert_eq!((now.behind, now.inside, now.traces, menu()), (Behind::Ours, some(&["fall"]), false, vec![false, true, false]));
        assert_eq!(load(&mut sa, some(&["fall", "maze"])), 0);
        assert_eq!(menu(), [true, true, false]);
        load(&mut sa, some(&["snake"]));
        assert_eq!((sa.apps_look().unwrap().inside, menu()), (some(&["snake"]), vec![false, false, true]));
        assert!(traces().iter().all(|b| *b == 0));
    }

    #[test]
    fn what_was_there_before() {
        let (mut sa, inside) = analyzer();
        let both = |sa: &mut R3361| {
            let (quick, whole) = (sa.apps_look().unwrap(), look_at(&sa.settings_memory(&mut nothing).unwrap()));
            assert_eq!((quick.behind, quick.keys, quick.traces), (whole.behind, whole.keys, whole.traces));
            (whole.behind, whole.keys, whole.traces)
        };
        let set = |at, v| inside.lock().unwrap().set(at, v);
        set(MENU.start, 0x5_1234); // a softkey that its owner has put there
        assert_eq!(both(&mut sa), (Behind::Nothing, true, false));
        set(MENU.start, 0);
        for a in TRACES.step_by(4) {
            set(a, 0x01C0_01D3); // a saved trace
        }
        assert_eq!(both(&mut sa), (Behind::Nothing, false, true));
        for (a, v) in MENU.step_by(4).zip(FIRST) {
            set(a, v);
        }
        assert_eq!(both(&mut sa), (Behind::Older, false, false));
        load(&mut sa, all());
        set(RECORDS.start + 40, 1); // the guard of another version
        assert_eq!(both(&mut sa).0, Behind::Older);
        load(&mut sa, all());
        // SAVE has put a trace over the maze: the others still work, and the maze asks before it comes back
        for a in (TRACES.start..TRACES.start + 0x57C).step_by(4) {
            set(a, 0x01C0_01D3);
        }
        assert_eq!(both(&mut sa), (Behind::Ours, false, true));
        let now = sa.apps_look().unwrap();
        assert!(!now.inside.has("maze") && !now.inside.has("fall") && now.inside.has("snake") && now.in_the_way(all()));
    }

    #[test]
    fn when_it_cant_be_loaded() {
        let (mut sa, inside) = analyzer();
        let now = Look::default();
        inside.lock().unwrap().other = true;
        assert!(sa.apps_load(&now, all(), &mut nothing).unwrap_err().contains("another one"));
        inside.lock().unwrap().other = false;
        inside.lock().unwrap().set(0x10_D67C, APPS.start);
        assert!(sa.apps_load(&now, all(), &mut nothing).unwrap_err().contains("PRESET"));
        assert!(inside.lock().unwrap().written.is_empty());
        inside.lock().unwrap().set(0x10_D67C, 0x10_D684);
        // stopped on the way: no softkey starts what isn't whole, and it isn't taken for something of the owner's
        let mut left = 30;
        assert_eq!(sa.apps_load(&now, all(), &mut |_| { left -= 1; if left == 0 { Err("stopped".into()) } else { Ok(()) } }).unwrap_err(), "stopped");
        assert!(copy(&inside.lock().unwrap(), MENU).iter().all(|b| *b == 0));
        let now = sa.apps_look().unwrap();
        assert_eq!((now.behind, now.inside, now.keys, now.traces), (Behind::Nothing, Set::default(), false, false));
        // and the next time goes on from there
        let mut left = 200;
        assert!(sa.apps_load(&now, all(), &mut |_| { left -= 1; if left == 0 { Err("stopped".into()) } else { Ok(()) } }).is_err());
        assert!(load(&mut sa, all()) < 2 * CART.len());
        assert_eq!(sa.apps_look().unwrap().inside, all());
        for (at, data) in [(0x18_0000, 4), (MENU.end - 4, 8), (APPS.end, 4), (APPS.start, 3)] {
            assert!(sa.put(at, &vec![0; data], &mut nothing).is_err(), "{at:X}");
        }
        assert!(inside.lock().unwrap().written.iter().all(|a| OURS.iter().any(|r| r.contains(a))));
    }
}
