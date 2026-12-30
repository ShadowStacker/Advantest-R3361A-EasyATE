# Turbo

[← Back to the README](../README.md)

The analyzer sweeps up to 11 times a second, but the live picture normally shows only 4 of them. Reading a trace over the cable takes that long, and the analyzer doesn't sweep meanwhile.

With Turbo, every sweep arrives: up to 20 a second. And the analyzer's own keys and knob work while the picture runs. It's a program of about 2 KB that EasyATE lends the analyzer, and that's gone when you switch it off.

![The same half minute in two waterfalls, three times as fast as in real time. Without Turbo, 3.8 sweeps a second catch 33 of 60 short radio packets. With Turbo, 8.5 sweeps a second catch 53 of them](images/turbo-race.svg)

[What you gain](#what-you-gain) · [Switching it on](#switching-it-on) · [Is that safe?](#is-that-safe-for-the-analyzer) · [How we found it](#how-we-found-it) · [How it works](#how-it-works) · [For programmers](#for-programmers)

## What you gain

| Span | Traces a second | With Turbo |
|---|---|---|
| Full span | 4.1 | **14.2** |
| Full span, sweep time set to 30 ms | 4.4 | **20.5** |
| 1 GHz | 4.0 | **14.2** |
| 100 MHz | 3.9 | **13.5** |
| 20 MHz | 3.9 | **13.8** |
| 5 MHz | 3.1 | **12.0** |
| 1 MHz | 3.5 | **9.1** |

*Measured on the development unit. EasyATE 1.18 made it faster once more: before, it was 11.7 in full span, and 6.5 at 5 MHz.*

- **Short signals show up more often.** The [waterfall](WATERFALL.md) and the [band watch](BAND-WATCH.md#good-to-know) see every sweep that the analyzer makes.
- **The analyzer's keys aren't locked.** EasyATE frees them right after every picture, so the REMOTE lamp only glimmers faintly. Turn the knob, and the page follows. Once in a while, a single press gets lost, because EasyATE was just asking for something. With the [front panel](FRONT-PANEL.md) open on the page, that happens more often.
- **Levels are finer:** steps of 0.025 dB instead of 0.2 dB, at 10 dB per division.

With a slow sweep, most of the time goes into the sweep. So there, you gain less.

![The same half minute from 902 to 928 MHz as two waterfalls: with Turbo, many short packets show up that are missing without it](images/turbo.jpg)

*The same half minute with 64 short radio packets, which are made up. From a [simulation](#how-well-is-it-tested) of the analyzer, with the first version of Turbo. The real one makes 13.8 traces a second there now.*

## What's different in the picture

- **Levels are 0.1 dB higher** on average. The analyzer's normal answers leave out everything below a step of 0.2 dB. With Turbo, that's there.
- **Signals can be up to 3 points further to the left or right,** out of 700, and mostly it's less than one. That's 0.4% of the span at most, and the data sheet allows the analyzer five times as much. With the same settings, it's always the same. The reason is probably the shorter break: the analyzer's oscillator has less time to swing back for the next sweep. The band watch knows about it, because it measures its frequencies the same way as it watches.

## Switching it on

Click **Turbo** at the top right, or press **Q**. The first time, EasyATE asks you, and it wants a [backup](BACKUPS.md) of the calibration on your computer. Loading takes about three seconds.

| The dot on the button | |
|---|---|
| filled | every sweep arrives |
| a ring | it's on, but right now the traces come the normal way, see below |
| gray | it's off |

It stays on until you click it again, close EasyATE or switch the analyzer off. If it goes off by itself, the page says why. If you press PRESET on the analyzer, the live picture stands still for about five seconds, then Turbo goes on.

## When it waits

Some settings leave Turbo nothing to gain, or need the analyzer's own way of working. The traces then come the normal way, which locks the analyzer's keys again. The fast ones are back as soon as that's over:

- a sweep time of more than 200 ms, a single sweep, or a trigger other than free run
- trace B instead of trace A
- max hold, average, the counter or a measuring window **of the analyzer itself**. Those of the page (**H** and **A**) are fine
- an open list or window on the analyzer's screen, or a calibration

During a survey, the ghost test, the noise finder, the calibration wizard, a backup, SAVE and RECALL, EasyATE lets it rest: they all measure the way they always did.

## Is that safe for the analyzer?

Turbo runs a program of its own inside the analyzer. This is what it does, and what it doesn't:

- **It's small and doesn't last.** About 2 KB go into working memory that the analyzer doesn't use. When it's switched off, that's gone.
- **The firmware, the calibration and your saved settings stay as they are.** Nothing is written there.
- **It looks before it writes.** EasyATE checks that the analyzer has the firmware that Turbo was made for, and that the memory is free. If not, it says so and changes nothing. Then it reads back every byte before it starts.
- **Only the [apps](APPS.md) write to the analyzer's memory, too,** and only if you load them. The [terminal](GPIB.md#the-analyzers-memory) still refuses commands that do.

**What's left:** the calibration memory of this analyzer has no write protection. So any program in it that goes astray could damage it, in theory, and that includes Advantest's own. It hasn't happened in any test. But that's why EasyATE wants a backup first.

**If the analyzer ever hangs:**

1. Pull the GPIB adapter off the analyzer.
2. Switch the analyzer off and on, and let it finish booting.
3. Plug the adapter in again. Turbo is gone now, and stays off until you click it.

**It needs firmware F00 from March 1994.** With another one, the button only tells you that. If that's yours, [please say so](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

## How well is it tested?

- **On the development unit,** the version in EasyATE 1.10 to 1.14 was switched on and off more than 20 times, with nearly 4,000 pictures and no error. Later, it ran through a night: nearly nine hours, about 360,000 pictures, no error. Levels, noise and frequencies agree with the normal way, except for the [two small differences](#whats-different-in-the-picture). The analyzer's knob, CENTER FREQ, FREQ SPAN, START, PEAK, the number keys and the step keys were tried by hand while the picture ran. Afterwards, its calibration and its saved settings were byte for byte the same as before.
- **The version in 1.15 to 1.17** sends its pictures [in another way](#for-programmers). On the same analyzer, we compared it with the normal way in eight views, and made random changes for seven minutes (151 of them, with 2,743 pictures and 33 comparisons of the page with the analyzer). Two [data logs](DATA-LOG.md) didn't miss one of 6,525 sweeps. PRESET was pressed twice by hand: the live picture was back after 5.2 and 5.4 seconds, and in transmitter mode, the attenuator was up again after 2. There was no error, and here, too, the calibration and the saved settings stayed the same.
- **In a simulation** of that analyzer, which runs its real firmware, it has been through much more: 781 commands in ten situations each, 903 keys, 2,506 steps of the knob, all calibrations, and 10,857 steps in random order. The analyzer always ended up set the same as without Turbo. Only averages and measurements that go on from sweep to sweep had seen more sweeps. PRESET was pressed 2,000 times while a picture was due. Two times, the analyzer had to be switched off and on afterwards.
- **EasyATE itself ran on that simulation, too:** 25 minutes of random changes (13,299 pictures, 111 comparisons of the page with the analyzer), and 90 rounds of changes made only with the analyzer's keys (9,697 pictures, 90 comparisons). There was no error and no difference. Of 450 single key presses at the pace of a person, 3 got lost. So did 20 of 192 steps of the knob with the front panel open on the page, and none without it. And a [data log](DATA-LOG.md) that ran for more than two hours didn't miss one of its 55,754 sweeps.
- **A whole night on the real one, with the version in 1.15:** a data log of 16 hours with 381,359 sweeps, about 6.6 a second in a span of 5 MHz. None got lost while it was reading, and Turbo never ended. There were nine short breaks, 22 seconds in all, while big files were copied on the same computer. Since then, a busy disk doesn't hold EasyATE up any more. That was tried by copying up to 40 GB during a log, without a single sweep lost.
- **The present version, since 1.18,** only [waits less](#for-programmers) between two sweeps. The tests with commands, keys, the knob and the calibrations were repeated in the simulation, with the same results as before. On the real analyzer, the test signal was compared with the normal way in 15 views, and followed in 12 spans from 0.1 to 60 MHz: it stays where it is from sweep to sweep. It hasn't run through a whole night yet.

## How we found it

It began with a simple question: can the connection between the analyzer and the computer be any faster? The live picture showed 4 sweeps a second, and the analyzer makes 11.

**It wasn't the cable.** We set the adapter to everything from 9,600 to 3,000,000 baud, and nothing changed. By itself, the adapter passes on 450 kB a second, and the analyzer sent 24 kB. A single trace took it 122 ms: 64 until the first byte, then 41 µs for each of the 1,403. So the analyzer was the slow one. But why?

**New hardware?** Its processor is a 68000 at 8 MHz, like the one in the first Macintosh. We thought about a modern microcontroller in its place, or an FPGA beside it that listens in on its memory. Both are a lot of soldering. So first, we wanted to know what the old one is so busy with.

**Reading its mind.** The firmware has commands for looking into its memory that aren't in the manual. macafeeje found them and [wrote about them on the EEVblog forum](https://www.eevblog.com/forum/testgear/previously-undocumented-gpib-readwrite-commands-for-advantest-r3361-r3261/). With these, EasyATE copied the whole firmware over the GPIB cable, 512 KB in 18 minutes, without opening the case. You can do that, too, it's part of the [backups](BACKUPS.md). Then we took it apart, 3,010 routines, and followed a sweep on its way from the detector to the cable.

**Busy with the wrong things.** For each of the 701 points, the firmware works out the level with a general division that can do any numbers, and takes its time: 62 ms for one trace. Then a routine that's made for every kind of answer sends it byte by byte, with 334 clock cycles for each. Everything else stands still meanwhile, and so does the sweep. And there's only one sweep for each time that the analyzer redraws its own screen, which takes 91 ms.

**A way in.** The same commands can write to memory. And when the computer asks for something, the firmware looks up in its working memory which routine has the answer. So we can put a program of our own into a corner that the analyzer never uses, change that one address, and the next question runs it. No soldering, no new chips. And after switching off and on, everything is as Advantest made it.

**A second analyzer, made of software.** There was a catch. The factory's calibration is in a memory without write protection, and a program that goes astray could damage it. So we didn't dare to try it on the real one. We built a simulated R3361A first. It runs the real firmware, instruction by instruction, with the sweep, the keys, the screen and the GPIB adapter around it. Two of them ran side by side, one with our program and one without. Both got the same commands, keys and turns of the knob, thousands of them, and then we compared everything. [That's still how each version is tested](#how-well-is-it-tested).

**"HI".** The first program in the real analyzer was 14 bytes long, and all it could do was to answer "HI". It did. The second one had 112 bytes and read a trace in 23 ms instead of 122, with all 701 points the same. Then came the whole thing, and 4 sweeps a second became 12.

**Two surprises** were left, because the simulation didn't know about them:

- After each sweep, the sweep hardware takes a break of 32 ms. The firmware is too slow for that to ever show. Without that break, it would be 18 sweeps a second in full span instead of 12. (It has a reason, though: the oscillator swings back in that time. Half of it is enough, as we found out much later. So now it's 14.)
- With Turbo on, the analyzer's own keys and its knob were dead. Every answer locks them, and now there was one answer after the other. So EasyATE gives them back right behind each picture. You can see that on the REMOTE lamp: it glimmers.

The simulation knows both by now.

## How it works

![Half a second inside the analyzer. Normally, it doesn't sweep while it answers, and 2 sweeps reach the PC. With Turbo, it answers and draws during the next sweep, and 6 sweeps reach the PC](images/turbo-inside.svg)

*From the simulation, in full span.*

**Normally,** one thing waits for the other. The computer asks for the trace, and the analyzer works out the levels and sends them. It answers a few more questions, begins to redraw its screen, and only then starts the next sweep. That goes round four times a second, and with a sweep of 50 ms, the analyzer looks at the signals for a fifth of the time.

**With Turbo,** the next sweep starts as soon as one is over. That's possible because the sweep hardware writes its values into memory all by itself, and the processor is free meanwhile. It uses that time to send the last sweep, with a short calculation instead of the long one, and to draw the screen. So the analyzer looks at the signals for more than half of the time. For everything else, such as the keys, the knob, the markers and the calibration, it calls Advantest's own routines. That's why the analyzer still behaves the way you know it.

## For programmers

The program is in [`helper/turbo.s`](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/blob/main/helper/turbo.s), with comments. It contains nothing of Advantest's, only addresses in the firmware.

**Why the normal way is slow.** The firmware sends `TBA?` byte by byte through a general routine, 122 ms for a trace. It answers in an interrupt, so everything else stands still. And its main loop does one thing after the other: it draws the trace, looks for keys and commands, waits for the sweep to end, corrects 701 values, and starts the next one.

**What Turbo does.** It takes the place of that loop. A finished sweep is corrected in one go, and the next one starts right away. While that runs, the trace is drawn, and the PC gets the finished one in 24 ms. For everything else, such as keys, commands, markers, trace B and calibration, it calls the firmware's own routines, in the same order as the loop did.

**Waiting less.** Between two sweeps, the firmware lets the oscillator swing back for about 30 ms, and for spans above 2 MHz, it also sets its frequency anew. That takes another 30 to 100 ms, during which nothing sweeps. Turbo leaves the oscillator 15 ms if the span is above 10 MHz. And it sets the frequency only before every eighth sweep, and whenever a setting changes. In between, it doesn't drift by anything that shows. So every eighth picture comes a bit later than the others.

**The PRESET key** starts the firmware's own loop anew, and that's the end of the program. It is still in the memory, but nothing calls it, and its place is no longer reserved. So EasyATE loads it again. There was a trap, too. While the firmware owes the PC an answer, it keeps the interrupts of its GPIB chip off, and PRESET doesn't switch them on again. Pressed in that moment, it leaves an analyzer that doesn't hear the PC any more until it's switched off and on. With Turbo, an answer is nearly always due. So since EasyATE 1.15, the interrupts stay on while the program waits for a sweep. When there's a picture, its loop only writes the first byte. The chip then asks for the next one with an interrupt, and all the others go out from there.

**Loading.** `$WMLH<address>,<8 digits>` writes four bytes to the analyzer's memory. The firmware keeps the end of its free memory at `10D678`. EasyATE lowers that from `137000` to `136000`, and the program goes to `136000`. A routine address at `1045A2` says what answers when the analyzer is read next:

| Address | A read then gets |
|---|---|
| `136000` | `1` when the program has taken over, `0` if the firmware is busy (try again), `2` if it's already running |
| `136004` | the next picture, or `N` if there are none now, or `X` if the program isn't running |

After that, `++read eoi` alone brings one picture after the other. Each one locks the analyzer's keys when it's there. So send `++loc` right behind the `++read eoi`, without waiting for the picture: then they're free again at once. If you wait, someone who turns the knob loses most of its steps. Any question in between sets `1045A2` back to the firmware's own answers, so write `136004` there again. The command `IP` sets `10D678` back, and the program puts that right by itself. After the PRESET key, it has to be loaded again, see above. To end it, write 1 to the word at `136008`, wait until it's 0, and set `10D678` back to `137000`.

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
