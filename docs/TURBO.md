# Turbo

[← Back to the README](../README.md)

The analyzer sweeps up to 11 times a second, but the live picture normally shows only 4 of them. Reading a trace over the cable takes that long, and the analyzer doesn't sweep meanwhile.

With Turbo, every sweep arrives: up to 16 a second. And the analyzer's own keys and knob work while the picture runs.

## What you gain

| Span | Traces a second | With Turbo |
|---|---|---|
| Full span | 4.1 | **11.7** |
| Full span, sweep time set to 30 ms | 4.4 | **15.5** |
| 1 GHz | 4.0 | **11.7** |
| 100 MHz | 3.9 | **9.7** |
| 20 MHz | 3.9 | **10.8** |
| 5 MHz | 3.1 | **6.5** |
| 1 MHz | 3.5 | **8.6** |

*Measured on the development unit.*

- **Short signals show up more often.** The [waterfall](WATERFALL.md) and the [band watch](BAND-WATCH.md#good-to-know) see every sweep that the analyzer makes.
- **The analyzer's keys aren't locked.** EasyATE frees them right after every picture, so the REMOTE lamp only glimmers faintly. Turn the knob, and the page follows. Only with the [front panel](FRONT-PANEL.md) open on the page, a step may get lost now and then.
- **Levels are finer:** steps of 0.025 dB instead of 0.2 dB, at 10 dB per division.

With some of the narrow spans, the analyzer itself takes a longer break between two sweeps, and with a slow sweep, most of the time goes into the sweep. So there, you gain less.

![The same half minute from 902 to 928 MHz as two waterfalls: with Turbo, many short packets show up that are missing without it](images/turbo.jpg)

*The same half minute with 64 short radio packets, which are made up. From a [simulation](#how-well-is-it-tested) of the analyzer. The real one is a bit faster there: 10.8 traces a second.*

## What's different in the picture

- **Levels are 0.1 dB higher** on average. The analyzer's normal answers leave out everything below a step of 0.2 dB. With Turbo, that's there.
- **Signals can be up to 1.5 points further to the left or right,** out of 700. That's 0.2% of the span, and the data sheet allows the analyzer ten times as much. With the same settings, it's always the same. The reason is probably the shorter break: the analyzer's oscillator has less time to swing back for the next sweep. The band watch knows about it, because it measures its frequencies the same way as it watches.

## Switching it on

Click **Turbo** at the top right, or press **Q**. The first time, EasyATE asks you, and it wants a [backup](BACKUPS.md) of the calibration on your computer. Loading takes about three seconds.

| The dot on the button | |
|---|---|
| filled | every sweep arrives |
| a ring | it's on, but right now the traces come the normal way, see below |
| gray | it's off |

It stays on until you click it again, close EasyATE or switch the analyzer off. If it goes off by itself, the page says why.

## When it waits

Some settings leave Turbo nothing to gain, or need the analyzer's own way of working. The traces then come the normal way, which locks the analyzer's keys again. The fast ones are back as soon as that's over:

- a sweep time of more than 200 ms, a single sweep, or a trigger other than free run
- trace B instead of trace A
- max hold, average, the counter or a measuring window **of the analyzer itself**. Those of the page (**H** and **A**) are fine
- an open list or window on the analyzer's screen, or a calibration

During a survey, the ghost test, the noise finder, the calibration wizard, a backup, SAVE and RECALL, EasyATE lets it rest: they all measure the way they always did.

## Is that safe for the analyzer?

Turbo is the only part of EasyATE that runs a program of its own inside the analyzer. This is what it does, and what it doesn't:

- **It's small and doesn't last.** 1.7 KB go into working memory that the analyzer doesn't use. When it's switched off, that's gone.
- **The firmware, the calibration and your saved settings stay as they are.** Nothing is written there.
- **It looks before it writes.** EasyATE checks that the analyzer has the firmware that Turbo was made for, and that the memory is free. If not, it says so and changes nothing. Then it reads back every byte before it starts.
- **Nothing else in EasyATE writes to the analyzer's memory.** The [terminal](GPIB.md#the-analyzers-memory) still refuses commands that do.

**What's left:** the calibration memory of this analyzer has no write protection. So any program in it that goes astray could damage it, in theory, and that includes Advantest's own. It hasn't happened in any test. But that's why EasyATE wants a backup first.

**If the analyzer ever hangs:**

1. Pull the GPIB adapter off the analyzer.
2. Switch the analyzer off and on, and let it finish booting.
3. Plug the adapter in again. Turbo is gone now, and stays off until you click it.

**It needs firmware F00 from March 1994.** With another one, the button only tells you that. If that's yours, [please say so](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

## How well is it tested?

- **On the development unit,** it was switched on and off more than 20 times so far, with nearly 4,000 pictures and no error. Levels, noise and frequencies agree with the normal way, except for the [two small differences](#whats-different-in-the-picture). The analyzer's knob, CENTER FREQ, FREQ SPAN, START, PEAK, the number keys and the step keys were tried by hand while the picture ran. Afterwards, its calibration and its saved settings were byte for byte the same as before.
- **In a simulation** of that analyzer, which runs its real firmware, the present version has been through much more: 781 commands in ten situations each, 903 keys, 2,506 steps of the knob, all calibrations, and 7,670 steps in random order. The analyzer always ended up set the same as without Turbo. Only averages and measurements that go on from sweep to sweep had seen more sweeps.
- **EasyATE itself ran on that simulation, too:** half an hour of random changes (14,273 pictures, 134 comparisons of the page with the analyzer), 90 rounds of changes made only with the analyzer's keys (9,499 pictures, 90 comparisons), and 450 single key presses at the pace of a person. There was no error, no difference, and no key got lost. With the front panel open on the page, 5 of 64 steps of the knob did.
- **Not tried yet on the real one:** hours at a time. If you try it, tell us how it went.

## For programmers: how it works

The program is in [`helper/turbo.s`](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/blob/main/helper/turbo.s), with comments. It contains nothing of Advantest's, only addresses in the firmware.

**Why the normal way is slow.** The firmware sends `TBA?` byte by byte through a general routine, 122 ms for a trace. It answers in an interrupt, so everything else stands still. And its main loop does one thing after the other: it draws the trace, looks for keys and commands, waits for the sweep to end, corrects 701 values, and starts the next one.

**What Turbo does.** It takes the place of that loop. A finished sweep is corrected in one go, and the next one starts right away. While that runs, the trace is drawn, and the PC gets the finished one in 24 ms. For everything else, such as keys, commands, markers, trace B and calibration, it calls the firmware's own routines, in the same order as the loop did.

**Loading.** `$WMLH<address>,<8 digits>` writes four bytes to the analyzer's memory. The firmware keeps the end of its free memory at `10D678`. EasyATE lowers that from `137000` to `136000`, and the program goes to `136000`. A routine address at `1045A2` says what answers when the analyzer is read next:

| Address | A read then gets |
|---|---|
| `136000` | `1` when the program has taken over, `0` if the firmware is busy (try again), `2` if it's already running |
| `136004` | the next picture, or `N` if there are none now, or `X` if the program isn't running |

After that, `++read eoi` alone brings one picture after the other. Each one locks the analyzer's keys when it's there. So send `++loc` right behind the `++read eoi`, without waiting for the picture: then they're free again at once. If you wait, someone who turns the knob loses most of its steps. Any question in between sets `1045A2` back to the firmware's own answers, so write `136004` there again. PRESET sets `10D678` back, and the program puts that right by itself. To end it, write 1 to the word at `136008`, wait until it's 0, and set `10D678` back to `137000`.

**A picture** is 1,474 bytes, big-endian:

| Bytes | |
|---|---|
| 0–1401 | 701 values. `(value − 448) ÷ 8` is what `TBA?` gives, with three more binary digits. Below the bottom line, `TBA?` says 0 |
| 1402–1471 | the settings that it was made with, as the firmware keeps them |
| 1472 | the number of the sweep, from 0 to 255 and over again. So you notice if one is missing |
| 1473 | a line feed, with EOI |

| Settings, counted from byte 1402 | |
|---|---|
| 0, 4 | start frequency: whole MHz, then the rest in 0.1 Hz (4 bytes each) |
| 8, 12 | stop frequency, the same way |
| 16, 20, 25 | frequency offset, the same way, and whether it's on |
| 26 | span mode, as in `SPM?` |
| 28, 32 | RBW and VBW in Hz (4 bytes each) |
| 36, 40 | sweep time in µs, attenuator in 0.1 dB (4 bytes each) |
| 44 | reference level in 0.1 dBm, whatever the unit is |
| 48, 57 | level offset in 0.1 dB, and whether it's on |
| 52, 53, 55 | unit as in `UN?`, scale as in `DD?`, 8 or 12 divisions as in `DV?` |
| 58, 60 | trigger as in `TM?`, detector as in `DM?` |
| 63, 66 | whether quasi peak is on, and its bandwidth in Hz |

They were compared with the firmware's own answers for 4,570 different settings.

**Changing it.** `helper/asm.py` is a small assembler for the 68000, in Python:

```bash
python3 helper/asm.py helper/turbo.s 136000 helper/turbo.bin
cargo build --release
```

A mistake in there can hang the analyzer. Try it on a simulation first. `cargo test` checks that the program is the version that was tested, so a new one needs its checksum in `src/r3361/turbo.rs`, too.
