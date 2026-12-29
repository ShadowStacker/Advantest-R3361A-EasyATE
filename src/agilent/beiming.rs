//! Makes the BEIMING S82357 as fast as the analyzer, with a few changes to its program while that's in its working memory. They're
//! gone when it's unplugged, and nothing is written into the adapter for good.
//!
//! Its processor, a Cypress FX2, could run at 48 MHz, but its program leaves it at 12. That's too slow to fetch an analyzer's answer
//! as fast as it comes: 1403 bytes take 160 ms instead of 122. Running it faster all the time doesn't work, because taking control of
//! the bus relies on being slow. So it's fast only while an answer comes in. And after each message, the program waits for 1 ms, where
//! 0.2 are enough.
//!
//! It also couldn't read on behind an end mark, because it addressed the analyzer again there, in the middle of its sending. Now
//! it doesn't if it's told so. The exact copy of the screen needs that.
//!
//! If the adapter has any other program than the one this was made for, it's left alone. Then it's only slower.
use super::{Usb, MEMORY};
use std::io;

const SIZE: usize = 0x2000;
/// The parts of its memory with its program. The rest is by chance, and different after each power-on.
const PROGRAM: [(usize, usize); 6] = [(0, 0x03), (0x80, 0xC2D), (0xDFC, 0xF00), (0xFB8, 0x1084), (0x108C, 0x1469), (0x1487, 0x14B4)];
/// What that has to add up to, without the places that are changed.
const KNOWN: u64 = 0x1AB8_F304_FFB3_96DE;

/// Each one leaves a program that works, in this order. So it's no harm if this is broken off.
const CHANGES: [(usize, &[u8]); 9] = [
    // back to 12 MHz, and on
    (0x1C20, &[
        0x90, 0xE6, 0x00, // mov dptr, #CPUCS
        0x74, 0x02, //       mov a, #02h
        0xF0, //             movx @dptr, a
        0x02, 0x03, 0xD0, // ljmp 03D0h
    ]),
    // 48 MHz, what was at 0296h, and back
    (0x1C00, &[
        0x90, 0xE6, 0x00, // mov dptr, #CPUCS
        0x74, 0x12, //       mov a, #12h
        0xF0, //             movx @dptr, a
        0xE4, //             clr a
        0xFF, //             mov r7, a
        0xFE, //             mov r6, a
        0x02, 0x02, 0x99, // ljmp 0299h
    ]),
    // Read a register of the bus chip: r7 is its number, and then what's in it. The old one set the number while the write before
    // could still be under way, which only goes well at 12 MHz.
    (0x1346, &[
        0xE5, 0xBB, //       mov a, GPIFTRIG
        0x30, 0xE7, 0xFB, // jnb acc.7, $-2      ; until it's done with the one before
        0x90, 0xE6, 0xC5, // mov dptr, #GPIFADRL
        0xEF, //             mov a, r7
        0xF0, //             movx @dptr, a
        0x00, 0x00, //       nop, nop
        0xE5, 0xBE, //       mov a, GPIFSGLDATLX ; starts it
        0x00, 0x00, 0x00, // nop, nop, nop
        0xE5, 0xBB, //       mov a, GPIFTRIG
        0x30, 0xE7, 0xFB, // jnb acc.7, $-2
        0xE5, 0xBF, //       mov a, GPIFSGLDATLNOX
        0xFF, //             mov r7, a
        0x7E, 0x00, //       mov r6, #0
        0x22, //             ret
    ]),
    // write one: r7 is its number, r5 the value
    (0x1428, &[
        0xE5, 0xBB, //       mov a, GPIFTRIG
        0x30, 0xE7, 0xFB, // jnb acc.7, $-2
        0x90, 0xE6, 0xC5, // mov dptr, #GPIFADRL
        0xEF, //             mov a, r7
        0xF0, //             movx @dptr, a
        0x00, 0x00, //       nop, nop
        0x8D, 0xBE, //       mov GPIFSGLDATLX, r5
        0x22, //             ret
        0x00,
    ]),
    // Read on without addressing the analyzer, if the flags are 3, or if the last part didn't reach the end. Otherwise with it.
    (0x1C40, &[
        0x90, 0xF8, 0x03, // mov dptr, #0F803h   ; the flags in the message
        0xE0, //             movx a, @dptr
        0xB4, 0x03, 0x09, // cjne a, #3, $+0Ch
        0x7D, 0x02, //       mov r5, #02h        ; the analyzer may go on
        0x7F, 0x03, //       mov r7, #3
        0x12, 0x14, 0x28, // lcall 1428h
        0x80, 0x03, //       sjmp $+5
        0x30, 0x06, 0x03, // jnb 20h.6, $+6
        0x02, 0x02, 0x96, // ljmp 0296h
        0x02, 0x02, 0x76, // ljmp 0276h
    ]),
    // how long it waits after a message: 44 rounds instead of 300
    (0x0563, &[0x00]),
    // all bytes that were asked for are there
    (0x02A9, &[0x02, 0x1C, 0x20]), // ljmp 1C20h
    // the bytes of an answer begin
    (0x0296, &[0x02, 0x1C, 0x00]), // ljmp 1C00h
    // it's asked to read
    (0x0273, &[0x02, 0x1C, 0x40]), // ljmp 1C40h
];

fn sum(memory: &[u8]) -> u64 {
    let mut m = memory.to_vec();
    CHANGES.iter().for_each(|(at, b)| m[*at..at + b.len()].fill(0));
    PROGRAM.iter().flat_map(|(from, to)| &m[*from..*to]).fold(0xCBF2_9CE4_8422_2325, |s, b| (s ^ u64::from(*b)).wrapping_mul(0x100_0000_01B3))
}

#[derive(Debug, PartialEq)]
pub enum Program {
    /// It isn't the one this was made for, or the changes didn't arrive.
    Slow,
    /// It has the changes.
    Quick,
}

/// Also true if there was something to change. Then the processor is stopped, and has to be started.
pub fn quicken(usb: &mut dyn Usb, stop: u16) -> io::Result<(Program, bool)> {
    make(usb, stop, KNOWN)
}

fn make(usb: &mut dyn Usb, stop: u16, known: u64) -> io::Result<(Program, bool)> {
    let mut memory = vec![0; SIZE];
    for (i, b) in memory.chunks_mut(512).enumerate() {
        usb.control(0xC0, MEMORY, (i * 512) as u16, 0, b)?;
    }
    if sum(&memory) != known {
        return Ok((Program::Slow, false));
    }
    if CHANGES.iter().all(|(at, b)| memory[*at..].starts_with(b)) {
        return Ok((Program::Quick, false));
    }
    usb.control(0x40, MEMORY, stop, 0, &mut [1])?;
    for (at, b) in CHANGES {
        // it reads and writes two bytes at once, so from an even place to an even place
        let (from, to) = (at & !1, (at + b.len() + 1) & !1);
        memory[at..at + b.len()].copy_from_slice(b);
        usb.control(0x40, MEMORY, from as u16, 0, &mut memory[from..to].to_vec())?;
        let mut there = vec![0; to - from];
        usb.control(0xC0, MEMORY, from as u16, 0, &mut there)?;
        if there != memory[from..to] {
            return Ok((Program::Slow, true));
        }
    }
    Ok((Program::Quick, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[derive(Default)]
    struct Chip {
        memory: Vec<u8>,
        stopped: bool,
        writes: usize,
        fails_at: usize,
    }

    impl Usb for Chip {
        fn send(&mut self, _: &[u8], _: Duration) -> io::Result<()> {
            unreachable!()
        }
        fn receive(&mut self, _: usize, _: Duration) -> io::Result<Vec<u8>> {
            unreachable!()
        }
        fn told(&mut self, _: Duration) -> io::Result<Vec<u8>> {
            unreachable!()
        }
        fn control(&mut self, kind: u8, request: u8, value: u16, _: u16, b: &mut [u8]) -> io::Result<()> {
            let at = usize::from(value);
            assert_eq!(request, MEMORY);
            if at == 0xE600 {
                self.stopped = b == [1];
                return Ok(());
            }
            assert!(at.is_multiple_of(2) && b.len().is_multiple_of(2));
            if kind == 0xC0 {
                b.copy_from_slice(&self.memory[at..at + b.len()]);
                return Ok(());
            }
            assert!(self.stopped);
            self.writes += 1;
            if self.writes == self.fails_at {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.memory[at..at + b.len()].copy_from_slice(b);
            Ok(())
        }
    }

    #[test]
    fn only_the_known_program_and_only_once() {
        let memory: Vec<u8> = (0..SIZE).map(|i| (i * 7 + i / 256) as u8).collect();
        let known = sum(&memory);
        let mut chip = Chip { memory: memory.clone(), ..Chip::default() };
        // some other program: nothing is written, and it isn't even stopped
        assert_eq!(quicken(&mut chip, 0xE600).unwrap(), (Program::Slow, false));
        assert_eq!((chip.writes, chip.stopped, &chip.memory), (0, false, &memory));
        // the right one: the changes, and nothing else
        assert_eq!((make(&mut chip, 0xE600, known).unwrap(), chip.stopped), ((Program::Quick, true), true));
        let mut want = memory.clone();
        CHANGES.iter().for_each(|(at, b)| want[*at..at + b.len()].copy_from_slice(b));
        assert!(chip.memory == want && sum(&want) == known);
        // it's still there when the next program is started
        (chip.writes, chip.stopped) = (0, false);
        assert_eq!((make(&mut chip, 0xE600, known).unwrap(), chip.stopped, chip.writes), ((Program::Quick, false), false, 0));
        // broken off halfway, and done the next time
        chip = Chip { memory, fails_at: 4, ..Chip::default() };
        assert!(make(&mut chip, 0xE600, known).is_err() && chip.memory != want);
        assert_eq!(make(&mut chip, 0xE600, known).unwrap(), (Program::Quick, true));
        assert!(chip.memory == want);
    }

    #[test]
    fn the_changes_fit() {
        // jumps to them, and nothing beside the program and the free part
        for (jump, to) in [(8, 4), (7, 1), (6, 0)] {
            assert_eq!(CHANGES[jump].1, [2, (CHANGES[to].0 >> 8) as u8, CHANGES[to].0 as u8]);
        }
        assert_eq!((CHANGES[2].1.len(), CHANGES[3].1.len()), (0x1362 - 0x1346, 0x1438 - 0x1428));
        for (at, b) in CHANGES {
            assert!(at >= 0x1C00 || PROGRAM.iter().any(|(from, to)| (*from..*to).contains(&at) && at + b.len() <= *to));
        }
    }
}
