//! Apps for the analyzer's own screen: a menu with fifteen of them in its working memory, behind the USER key. Any choice of them can be
//! loaded. docs/APPS.md tells more, and apps/ has the programs.
//!
//! Like Turbo, this writes to the analyzer's memory, and `put` keeps it to the places in `OURS`.
use super::R3361;
use crate::prologix::Res;
use sha2::{Digest, Sha256};
use std::ops::Range;
use std::sync::OnceLock;

const GUARD: &[u8] = include_bytes!("../../apps/guard.bin");
const CART: &[u8] = include_bytes!("../../apps/cart.bin");
/// Where the parts of CART belong: name, from, to, and which other part it needs. The last one is the core, which all of them share.
const PARTS: &str = include_str!("../../apps/parts.txt");
const CALLS: &str = include_str!("../../apps/calls.txt");
const CHOSEN: &str = include_str!("../../apps/chosen.txt");

/// The settings memory, which has a battery.
pub const MEMORY: Range<u32> = 0x18_0000..0x18_4000;
/// What the six softkeys of USER do: the address of a record for each, or 0.
const MENU: Range<u32> = 0x18_28BA..0x18_28D2;
/// Where channels 1 and 2 of the SAVE key keep their traces. The first versions had a maze and a waterfall there. This one only takes them out.
const TRACES: Range<u32> = 0x18_1406..0x18_1EFE;
/// How that maze began.
const OLD_MAZE: [u8; 12] = [0, 1, 0, 0x18, 0x1A, 0x6C, 0, 0x18, 0x14, 0x10, 0x4A, 0xAF];
/// Such a record for our menu, with a check of the core: the softkey stays blank if one bit of that is wrong.
const RECORD: Range<u32> = 0x18_3F50..0x18_3FF0;
/// The records of the first versions, which were never published.
const OLD: [u32; 4] = [0x18_3F80, 0x18_3F8A, 0x18_3F5A, 0x18_3F64];
/// Working memory. The firmware's memory manager begins far below it, and the menu keeps it out.
pub(super) const APPS: Range<u32> = 0x11_7000..0x12_3000;
const OURS: [Range<u32>; 4] = [MENU, TRACES, RECORD, APPS];

/// SHA-256 of the 16 bytes at each of the places in the firmware that the apps call.
#[cfg(not(test))]
const FIRMWARE: &str = "b322e32a4ad9a9a399240b7a135a1103ef12e16c25e162e7bb2d29110ac5505a";
#[cfg(test)]
use tests::FIRMWARE;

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

impl Set {
    fn bit(name: &str) -> Option<u32> {
        programs().position(|p| p.name == name).map(|i| 1 << i)
    }
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Res<Self> {
        names.into_iter().try_fold(Self(0), |set, n| Ok(Self(set.0 | Self::bit(n).ok_or_else(|| format!("there's no app {n}"))?)))
    }
    pub fn names(self) -> Vec<&'static str> {
        programs().map(|p| p.name).filter(|n| self.has(n)).collect()
    }
    pub fn has(self, name: &str) -> bool {
        Self::bit(name).is_some_and(|b| self.0 & b != 0)
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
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

/// The fifteen, in the order of the analyzer's own list.
fn programs() -> impl DoubleEndedIterator<Item = &'static Part> {
    parts().iter().filter(|p| !["ray", "core"].contains(&p.name))
}

/// How much of the settings memory every choice needs.
pub fn record_size() -> usize {
    RECORD.len()
}

/// What's in the analyzer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Look {
    pub behind: Behind,
    /// Those that can be started now. They're gone after switching off.
    pub inside: Set,
    /// Its owner has chosen something of their own for the first softkey of USER.
    pub keys: bool,
    /// The other five softkeys, without what's ours. They stay as they are.
    others: [u32; 5],
    /// The maze and the waterfall of the first versions are where traces belong.
    old: bool,
    /// The parts of CART that are there.
    loaded: Vec<&'static str>,
}

impl Look {
    /// What the settings memory tells.
    fn new(menu: &[u32], guard: bool, old: bool) -> Self {
        let ours = |m: u32| m == RECORD.start || OLD.contains(&m);
        let behind = if menu[0] == RECORD.start && guard && !old { Behind::Ours } else if menu.iter().any(|m| ours(*m)) { Behind::Older } else { Behind::Nothing };
        let others = std::array::from_fn(|i| if ours(menu[i + 1]) { 0 } else { menu[i + 1] });
        Self { behind, keys: menu[0] != 0 && !ours(menu[0]), others, old, ..Self::default() }
    }

    /// The same, with what a whole copy of the settings memory tells instead of samples.
    pub fn with(&self, copy: &[u8]) -> Self {
        Self { inside: self.inside, loaded: self.loaded.clone(), ..look_at(copy) }
    }
}

/// The parts that are missing for a choice.
fn missing(now: &Look, want: Set) -> Vec<&'static Part> {
    let parts = if want.is_empty() { vec![] } else { want.parts() }; // the core alone is of no use
    parts.into_iter().filter(|p| !now.loaded.contains(&p.name)).collect()
}

/// Whether a copy of the settings memory comes first, because something in there changes, and how many bytes `apps_load` writes and reads.
pub fn work(now: &Look, want: Set) -> (bool, usize) {
    let guard = now.behind != Behind::Ours;
    (guard, 2 * (missing(now, want).iter().map(|p| p.data().len()).sum::<usize>() + if guard { RECORD.len() } else { 0 }))
}

/// Told how many bytes are done. An error ends it.
pub type Step<'a> = &'a mut dyn FnMut(usize) -> Res<()>;

fn padded(data: &[u8]) -> Vec<u8> {
    let mut all = data.to_vec();
    all.resize(all.len().next_multiple_of(4), 0);
    all
}

fn longs(b: &[u8]) -> impl DoubleEndedIterator<Item = u32> + ExactSizeIterator + '_ {
    b.as_chunks::<4>().0.iter().map(|c| u32::from_be_bytes(*c))
}

/// Where the menu keeps which of the fifteen is chosen.
fn chosen() -> Res<u32> {
    let offset = CHOSEN.trim().strip_prefix("chosen ").and_then(|c| u32::from_str_radix(c, 16).ok()).ok_or("chosen.txt")?;
    Ok(APPS.end + offset)
}

/// What's in a copy of the settings memory. It doesn't know about the working memory.
pub fn look_at(memory: &[u8]) -> Look {
    let part = |r: &Range<u32>| &memory[(r.start - MEMORY.start) as usize..(r.end - MEMORY.start) as usize];
    Look::new(&longs(part(&MENU)).collect::<Vec<_>>(), part(&RECORD).starts_with(&padded(GUARD)), part(&TRACES).starts_with(&OLD_MAZE))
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

    /// After a short time without power, nearly all of the working memory can still be right (on an R3361A, after 10 s). The samples of `apps_look` don't
    /// find the few wrong bits then, but the analyzer itself does, and its softkey stays blank. So after switching on, the apps count as gone. That's noted
    /// in the analyzer, for the next start of EasyATE and for other computers.
    pub fn apps_after_power(&mut self) -> Res<()> {
        if self.forgets {
            if self.read_long(MENU.start)? == RECORD.start {
                self.summed_up("(The analyzer was switched off: the apps are gone)", Self::apps_gone)?;
            }
            self.forgets = false;
        }
        Ok(())
    }

    /// Only reads, and only samples, so it takes about a second. The analyzer itself checks every bit before it starts one.
    pub fn apps_look(&mut self) -> Res<Look> {
        self.summed_up("(Are the apps there?)", |sa| {
            sa.num("SW?")?; // if the analyzer was switched off and on, this gets it back into its fast reply format
            sa.apps_after_power()?;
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
            let guard = menu[0] == RECORD.start && same(RECORD.start, &padded(GUARD), 1)?; // it knows how long the core is, and changes with it
            let old = same(TRACES.start, &OLD_MAZE, 1)?;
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
            let mut look = Look::new(&menu, guard, old);
            if look.behind == Behind::Ours && loaded.contains(&"core") {
                let on = programs().filter(|p| loaded.contains(&p.name) && p.needs.is_none_or(|n| loaded.contains(&n)));
                look.inside = Set(on.fold(0, |s, p| s | Set::bit(p.name).unwrap_or(0)));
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
            let written = |sa: &mut Self, at: u32, data: &[u8], step: Step| {
                sa.put(at, data, step)?;
                if sa.bytes_at(at..at + data.len() as u32, step)? != data {
                    return Err("the apps didn't arrive in one piece. Try again".to_string());
                }
                Ok(())
            };
            if now.behind != Behind::Ours {
                sa.apps_menu(now, 0)?; // it may not point to what isn't whole
                sa.no_old_ones(now)?;
                let mut guard = padded(GUARD);
                guard.resize(RECORD.len(), 0);
                written(sa, RECORD.start, &guard, step)?;
            }
            // those that aren't wanted any more lose the number of their version. The analyzer doesn't list them then
            let stay = want.parts();
            for p in parts().iter().filter(|p| p.name != "core" && now.loaded.contains(&p.name) && !stay.iter().any(|s| s.name == p.name)) {
                sa.put(p.at.start, &[0; 4], &mut |_| Ok(()))?;
            }
            for p in missing(now, want).iter().rev() {
                written(sa, p.at.start, p.data(), step)?; // the core first
            }
            sa.apps_menu(now, RECORD.start)
        })
    }

    /// What the first softkey of USER does. The others stay with their owner.
    fn apps_menu(&mut self, now: &Look, first: u32) -> Res<()> {
        let all: Vec<u8> = std::iter::once(first).chain(now.others).flat_map(u32::to_be_bytes).collect();
        self.put(MENU.start, &all, &mut |_| Ok(()))
    }

    /// The first versions had two apps where traces belong. That place is free again then.
    fn no_old_ones(&mut self, now: &Look) -> Res<()> {
        if now.old { self.put(TRACES.start, &vec![0; TRACES.len()], &mut |_| Ok(())) } else { Ok(()) }
    }

    /// Take everything out again. Whoever calls this knows that it's ours.
    pub fn apps_remove(&mut self, now: &Look, step: Step) -> Res<()> {
        self.summed_up("(Take the apps out)", |sa| {
            sa.apps_menu(now, 0)?;
            sa.no_old_ones(now)?;
            sa.put(RECORD.start, &vec![0; RECORD.len()], step)?;
            sa.apps_gone()?;
            step(16 * parts().len())
        })
    }

    /// Take the numbers of their versions. That's enough: nothing starts them then, and nothing lists them.
    fn apps_gone(&mut self) -> Res<()> {
        parts().iter().try_for_each(|p| self.put(p.at.start, &[0; 16], &mut |_| Ok(())))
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
    use super::super::turbo::tests::{analyzer, Fake, Inside};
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
        Set::of(programs().map(|p| p.name)).unwrap()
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
    fn menu(inside: &Inside) -> Vec<u32> {
        longs(&copy(inside, MENU)).collect()
    }

    #[test]
    fn the_programs_belong_together() {
        // each part's words add up to BA69. The guard checks the core before it starts it, and the core the rest
        let sum = |b: &[u8]| b.as_chunks::<2>().0.iter().fold(0u16, |a, w| a.wrapping_add(u16::from_be_bytes(*w)));
        assert!(GUARD.len() <= RECORD.len() && CART.len() <= APPS.len());
        let core = parts().last().unwrap();
        assert_eq!((core.name, parts().len(), programs().count()), ("core", 17, 15));
        let mut places: Vec<_> = parts().iter().map(|p| (p.at.start, p.at.end)).collect();
        places.sort_unstable();
        assert!(places[0].0 == APPS.start && places.windows(2).all(|w| w[0].1 == w[1].0) && places[16].1 == APPS.start + CART.len() as u32);
        for p in parts() {
            let number = if p.name == "core" { 6 } else { 0 };
            assert_eq!((sum(p.data()), p.data().len() % 4, &p.data()[number..number + 4]), (0xBA69, 0, &parts()[0].data()[..4]), "{}", p.name);
        }
        let words = (core.data().len() / 2 - 1) as u16;
        assert!(GUARD.windows(2).any(|w| w == words.to_be_bytes()), "the guard is for another length");
        assert_eq!(CALLS.lines().count(), 13);
        assert!(MEMORY.contains(&MENU.start) && MENU.len() == 24);
        assert!(Set::of(["snake", "ray"]).is_err());
    }

    #[test]
    fn loading_and_taking_out() {
        let (mut sa, inside) = analyzer();
        let look = |sa: &mut R3361| sa.apps_look().map(|l| (l.behind, l.inside)).unwrap();
        for a in TRACES.step_by(4) {
            inside.lock().unwrap().set(a, 0x01C0_01D3); // saved traces of the owner's
        }
        inside.lock().unwrap().set(MENU.start + 8, 0x5_1234); // and a softkey
        let before = copy(&inside.lock().unwrap(), MEMORY);
        assert_eq!(look(&mut sa), (Behind::Nothing, Set::default()));
        load(&mut sa, all());
        assert_eq!(look(&mut sa), (Behind::Ours, all()));
        assert_eq!(look_at(&sa.settings_memory(&mut nothing).unwrap()).behind, Behind::Ours);
        // all of it went to places of ours, and what's the owner's stays
        assert!(inside.lock().unwrap().written.iter().all(|a| [MENU, RECORD, APPS].iter().any(|r| r.contains(a))));
        assert_eq!(menu(&inside.lock().unwrap()), [RECORD.start, 0, 0x5_1234, 0, 0, 0]);
        sa.apps_open("breakout").unwrap();
        assert_eq!(inside.lock().unwrap().long(chosen().unwrap()) >> 16, 8);
        assert!(!inside.lock().unwrap().remote);
        // switched off: all of them are gone, and only they have to be loaded again
        inside.lock().unwrap().ram.retain(|a, _| MEMORY.contains(a) || *a < 0x11_0000);
        assert_eq!(look(&mut sa), (Behind::Ours, Set::default()));
        inside.lock().unwrap().written.clear();
        assert_eq!(load(&mut sa, all()), 2 * CART.len());
        assert!(inside.lock().unwrap().written.iter().all(|a| APPS.contains(a) || MENU.contains(a)));
        assert_eq!(look(&mut sa), (Behind::Ours, all()));
        let now = sa.apps_look().unwrap();
        sa.apps_remove(&now, &mut nothing).unwrap();
        assert_eq!(look(&mut sa), (Behind::Nothing, Set::default()));
        assert!(copy(&inside.lock().unwrap(), MEMORY) == before);
    }

    #[test]
    fn after_a_short_time_without_power() {
        let (mut sa, inside) = analyzer();
        load(&mut sa, all());
        assert_eq!(sa.apps_look().unwrap().inside, all());
        // one bit of the core is wrong afterwards, where no sample looks. The analyzer finds that, and its softkey stays blank
        let wrong = parts().last().unwrap().at.start + 4 * 77;
        let v = inside.lock().unwrap().long(wrong);
        inside.lock().unwrap().set(wrong, v ^ 0x10);
        assert_eq!(sa.apps_look().unwrap().inside, all());
        inside.lock().unwrap().switched_on();
        sa.num("SW?").unwrap();
        let now = sa.apps_look().unwrap();
        assert_eq!((now.behind, now.inside), (Behind::Ours, Set::default()));
        load(&mut sa, all());
        assert_eq!((sa.apps_look().unwrap().inside, inside.lock().unwrap().long(wrong)), (all(), v));
        // EasyATE wasn't running meanwhile. It finds that out when it starts, and the next one still knows it
        inside.lock().unwrap().switched_on();
        let mut sa = R3361::new(Box::new(Fake(inside.clone())), 8).unwrap();
        sa.apps_after_power().unwrap();
        for _ in 0..2 {
            sa = R3361::new(Box::new(Fake(inside.clone())), 8).unwrap();
            assert_eq!(sa.apps_look().unwrap().inside, Set::default());
        }
        // if nobody has switched it off, they stay, and nothing is written
        load(&mut sa, some(&["snake"]));
        inside.lock().unwrap().written.clear();
        let mut sa = R3361::new(Box::new(Fake(inside.clone())), 8).unwrap();
        sa.apps_after_power().unwrap();
        assert_eq!(sa.apps_look().unwrap().inside, some(&["snake"]));
        // and without any apps, nothing is written either
        inside.lock().unwrap().set(MENU.start, 0);
        inside.lock().unwrap().switched_on();
        R3361::new(Box::new(Fake(inside.clone())), 8).unwrap().apps_after_power().unwrap();
        assert!(inside.lock().unwrap().written.is_empty());
    }

    #[test]
    fn any_choice() {
        let (mut sa, inside) = analyzer();
        let first = load(&mut sa, some(&["snake", "fox"]));
        assert_eq!(sa.apps_look().unwrap().inside, some(&["snake", "fox"]));
        assert!(first < CART.len());
        // one more: only that one is written
        inside.lock().unwrap().written.clear();
        load(&mut sa, some(&["snake", "fox", "maze"]));
        let maze = &parts().iter().find(|p| p.name == "maze").unwrap().at;
        assert!(inside.lock().unwrap().written.iter().all(|a| maze.contains(a) || MENU.contains(a)));
        // one that shares a part with another one stays when that is taken out
        load(&mut sa, some(&["shooter"]));
        assert_eq!(sa.apps_look().unwrap().inside, some(&["shooter"]));
        assert_eq!(load(&mut sa, some(&["shooter"])), 0);
    }

    #[test]
    fn what_was_there_before() {
        let (mut sa, inside) = analyzer();
        let both = |sa: &mut R3361| {
            let (quick, whole) = (sa.apps_look().unwrap(), look_at(&sa.settings_memory(&mut nothing).unwrap()));
            assert_eq!(quick.with(&sa.settings_memory(&mut nothing).unwrap()), quick);
            (whole.behind, whole.keys, whole.old)
        };
        let set = |at, v| inside.lock().unwrap().set(at, v);
        set(MENU.start, 0x5_1234); // a softkey that its owner has put there
        assert_eq!(both(&mut sa), (Behind::Nothing, true, false));
        // both of the first versions, with their maze where traces belong
        for old in [[OLD[0], OLD[1], 0], [RECORD.start, OLD[2], OLD[3]]] {
            for (i, v) in old.into_iter().enumerate() {
                set(MENU.start + 4 * i as u32, v);
            }
            for a in TRACES.step_by(4) {
                set(a, 0x4E71_4E71);
            }
            for (i, v) in longs(&OLD_MAZE).enumerate() {
                set(TRACES.start + 4 * i as u32, v);
            }
            assert_eq!(both(&mut sa), (Behind::Older, false, true));
            load(&mut sa, some(&["maze"]));
            assert_eq!(both(&mut sa), (Behind::Ours, false, false));
            assert_eq!(menu(&inside.lock().unwrap()), [RECORD.start, 0, 0, 0, 0, 0]);
            assert!(copy(&inside.lock().unwrap(), TRACES).iter().all(|b| *b == 0));
        }
        // the owner has saved a trace over that maze: it stays
        set(MENU.start + 4, OLD[2]);
        set(RECORD.start + 40, 1);
        for a in TRACES.step_by(4) {
            set(a, 0x01C0_01D3);
        }
        assert_eq!(both(&mut sa), (Behind::Older, false, false));
        load(&mut sa, all());
        assert_eq!(both(&mut sa), (Behind::Ours, false, false));
        assert!(copy(&inside.lock().unwrap(), TRACES).iter().step_by(4).all(|b| *b == 1));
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
        assert_eq!((now.behind, now.inside, now.keys), (Behind::Nothing, Set::default(), false));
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
