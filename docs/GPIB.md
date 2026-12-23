# GPIB notes for the R3261/R3361

[← Back to the README](../README.md)

What it took to talk to this analyzer reliably. Commands come from chapter 7 of the operating manual and were checked on an R3361A.

## Connecting

- **Boot the analyzer before plugging in the adapter.** With the Prologix attached during power-up, the development unit hung on its splash screen.
- GPIB address: **8** by default. To change it: SHIFT, LCL, number, GHz. Nothing appears on screen when you do this.
- There is no `*IDN?`. Identify it with `TYP?`, which returns for example `R3361A`.
- The default reply ending (`DL3`) is CR LF *without* EOI. Send **`DL4`** (LF + EOI) and **`HD0`** (no headers) first. After every power-up the analyzer has forgotten both, and then every question takes seconds instead of milliseconds, because the adapter waits for an EOI that never comes. EasyATE recognizes that by the CR and sends both again.
- After a batch of settings the analyzer can take **over 2 seconds** to answer. If you give up too early, the late reply gets mixed up with the next one. EasyATE handles this by asking the adapter for `++ver`: whatever arrives before the version is the analyzer's reply.
- The adapter's USB chip holds short replies back for 16 ms unless told otherwise. On Linux, EasyATE sets that to 1 ms, and a question then takes 5 ms instead of 16. On Windows there's a setting that should do the same (not tried): *Device Manager → Ports → the adapter → Port Settings → Advanced → Latency Timer*.

## How fast is it?

Measured on the development unit, on Linux:

| | |
|---|---|
| A question, such as `CF?` | 5 ms |
| A trace, 1403 bytes | 122 ms: 64 ms until the first byte, then 41 µs for each one |
| A setting | 50 to 700 ms |
| A live picture | 240 ms, so 4 a second: the trace, a few questions, and time for a new sweep |

- **The analyzer is the slow part.** It delivers 24 kB/s. The adapter alone sends the computer about 450 kB/s.
- **The baud rate makes no difference.** The times are the same from 9,600 to 3,000,000 baud. The adapter only looks like a serial port: it's a USB device, and its chip ignores that number.
- **What does help:** ask before you set something, because a question is 10 to 100 times faster. And leave the analyzer alone between two traces, see below.

## Traps

- In **full span** (`FS`) the analyzer silently ignores `CF`, `SP`, `FA` and `FB`, and its CENTER FREQ and FREQ SPAN keys do nothing either. Send `LS` (linear span) first; it brings back the center and span from before full span. `SPM?` tells you the mode.
- Use `ZS` for zero span. `SP0HZ` works too, but the analyzer still calls that mode linear, and `LS` won't lead back.
- **It doesn't sweep while it answers.** Traces read back to back come 8 times a second, but 99% of their points are old. Leave the analyzer alone for one sweep + 50 ms between readings. At a 50 ms sweep that gives nearly 4 whole new sweeps a second.
- **After a change, the trace is wrong for a while,** and a peak search (`PS`) finds what isn't there any more. It still holds points from before, and the first sweep afterwards can have wrong frequencies. On the new scale such points mean nothing: an old LO spike can look like a strong signal. So first ask something: the analyzer answers when it's done with the change (up to 0.3 s, for dB/div 0.7 s). Then either leave it alone for 0.8 s + 2.2 × sweep time, or wait 0.3 s and take a single sweep (`SI`, `S2`, `SR`, then poll for bit 2). Going back from single to continuous sweeps (`FR`) counts as a change, too. Two big jumps within half a second sometimes (2 of 70 tries) brought one more bad sweep about 2 s later.
- **Setting something takes 50 to 700 ms, even if it's set that way already.** A question takes 4 ms, so ask first. Until the next answer, it's about 80 ms for `FR`, `LI` and the detector, 100 ms for `RE`, `RB`, `SW` and `AT`, 180 ms for `ZS`, 240 to 350 ms for `LS` and 500 ms for dB/div.
- **The analyzer's keys are locked while it's in REMOTE**, and every command puts it there. `++loc` frees them. Asking for one setting takes a few ms and doesn't disturb a half-typed number, so a program can watch what someone does on the front panel.
- **Never send `SM?`.** It switches on *manual sweep* and sweeps stop finishing. `SN` goes back to normal. The query you want is `SWM?`.
- **Don't send `RC` (RECALL).** The development unit takes that line, but nothing after it, and the adapter hangs with it. The analyzer's own keys LCL and CENTER FREQ didn't end that, only a restart did: pull the adapter off the analyzer, switch it off and on, and put the adapter back when the trace is on the screen. It happened with `RC` alone, and also with `RF RC 9 CF` (fast mode, channel 9, then another key). The second time, the screen looked normal and no list was open. The manual's own example, `RN` and then `RC5SF1`, hasn't been tried. `SHRC` (SAVE) opens the same list. EasyATE refuses both. It [saves the settings](SAVED-SETTINGS.md) by asking for each one, and sends them back later. DEFINE (`SH` `UR`) and MEM CD (`SH` `4`) open a window, too, and haven't been tried.
- **`TGL-10DB` also switches the tracking generator on.** To set only the level, send `TGL-10DB TGF`.
- **The generator's level goes by the unit of the screen.** −10 dBm is `TGL97DB` when the screen is in dBµV, and `TGL?` says 97. In volts, the level comes out about 1 dB wrong, so go back to dBm first (`UB`).
- **Offsets count for what you send, too.** With `FON10MZ`, `CF100MZ` gives 100 MHz on the screen and 90 MHz at the input. So set the offsets first, then frequencies, levels and markers.
- A center close to 0 Hz makes the span narrower: at 2.6 GHz span, `CF100MZ` leaves 600 MHz. When you move, set the center first and then the span.
- Quasi peak (`QN`) sets an RBW of 120 kHz and a VBW of 1 MHz, and `QF` leaves both behind. Send `BA VA` after it.
- VBW comes in steps of ten: `VB3KZ` gives 1 kHz. Its automatic setting takes 1 kHz for an RBW of 3 kHz, and then a sweep over 5 MHz takes 4 s. With `VB10KZ` it's 1.2 s, for 1.4 dB more noise.
- **The line trigger (`LI`) is good for more than TV sets.** In zero span, every sweep then begins at the same moment of the mains cycle, so noise that goes up and down with the mains stands still on the screen. Three things to know: sweeps take 0.7% longer than set, the "sweep done" bit is of no use there (wait for the sweep time and 50 ms more), and after a new `CF` the trace needs 0.5 s. After 0.3 s, 2 of 12 still had points of the frequency before. The [noise finder](NOISE-FINDER.md) works that way.
- **Two levels of attenuation in turns** go fast in single sweep: `AT20DB SR` in one line, and the sweep is right from its first point on. With 50 ms sweeps, that takes half a second. The 30 MHz test signal read −20.0, −19.8, −19.8, −20.0 and −20.0 dBm at 10 to 50 dB, while the noise rose by 8 to 10 dB each time. So a signal whose level changes with the attenuator doesn't come in through INPUT as it's shown: that's the [ghost test](GHOST-TEST.md).
- "Sweep done" comes a little early. For up to 40 ms afterwards, the trace can still have points of the sweep before.
- `RB`, `VB`, `SW`, `AT`, `CS` and `MPM` without a number don't change the value, but they end its automatic setting.
- `NIU` (noise in dBµV/√Hz), `AN0` to `AN2` (antennas) and `CRN` (antenna correction) switch all levels to dBµV, and it stays that way after `NIF`, `AF` and `CRF`. `UB` goes back to dBm.
- The analyzer doesn't say so when it ignores a command. For example, `SDM`, `DS`, `M1`, `M3`, `ADJ` and `ADG` need both markers, and in manual sweep `SDM`, `SDW` and `PUN` do nothing.
- Adjacent channel power (`ADJ`) is measured around the first marker, not around the delta marker, whose distance only tells the width. For the 2 MHz around 32 MHz: `MN32MZ`, `MT2MZ`, `ADJ`.
- Titles (`LON/…/`) come out in capitals.
- **A signal far above the top of the screen reads too low:** at most 10 dB over the reference level at 10 dB/div, and only 0.4 to 1.25 dB at 1 dB/div and finer, however strong it really is.
- With automatic sweep time, frequencies are off by up to 1.7% of the span (the worst was +86 kHz at a 5 MHz span). Four times slower, the error stayed within 0.6%. It grows evenly from the center to both edges, so the test signal at a few places on the screen tells how to correct it. The [survey](SURVEY.md) and the [band watch](BAND-WATCH.md) do that, and 1 to 14 kHz are left at a 10 MHz span.
- **What that can't correct:** the scale is slightly bent, by up to one point (a 700th of the span). If you read one trace after the other, as for a live picture, signals move to the right from about the fourth one on: by 0.7 points at the left edge and 0.15 at the right one, with 50 ms sweeps over 27 MHz. So read the test signal the same way. And at 500 to 600 MHz, with spans of 1 to 2 MHz, the whole picture was 10 to 40 kHz off at some center frequencies, once 77 kHz.
- **A sweep that begins at 0 Hz shows a tall spike at the left edge.** That's the analyzer's own LO feedthrough, not a signal. It reads +13 to +14 dBm at 10 dB of attenuation, and 10 dB more with every 10 dB you add. It isn't always where it belongs, either: it was found up to 1.6% of the span farther right (at 6.4 MHz with a span of 500 MHz), and in other sweeps it was out of the picture. So a program that looks for strong signals can't just skip the first few points. EasyATE looks for the spike and begins where it ends.
- Codes are matched longest first. If two could run together, put a space between them: `MF LC`, not `MFLC`. That goes for numbers, too: `AG16GZ` (average 16 sweeps) is read as `AG1` and `6GZ`, and you get 6. `AG 16GZ` works.

## Trace data

- 701 points, read left to right from the start frequency. Binary `TBA?`/`TBB?` gives 1402 bytes of **big-endian** 16-bit values, then a line feed with EOI. Read the line feed too: left behind, it passes for the next answer. `TAA?`/`TAB?` gives text, one value per line.
- Count 400 = top graticule line = reference level, and 400 counts always span the full screen height.
  The number of divisions depends on the scale (`DV?`): 8 at 10 dB/div (50 counts each), 10 at 5 dB/div and finer (40 counts each). `DV1` gives 12 at 10 dB/div, `DV0` goes back to 8.
  `level = ref + (count − 400) × dB/div × divisions ÷ 400`. Checked against the marker at every scale from 10 down to 0.2 dB/div, to within about 0.1 dB.
- In the **Normal** detector the analyzer stores alternating high/low samples, so a noisy floor looks like a comb. Use **Pos peak** or **Sample** for clean data.

## Command cheat sheet (manual ch. 7)

| Set | Query | |
|---|---|---|
| `CF100MZ` | `CF?` | center (units `GZ MZ KZ HZ`) |
| `SP10MZ` | `SP?` | span |
| `LS` `FS` `LG` `ZS` | `SPM?` → 0–3 | span mode: linear / full / log / zero |
| `SN` / `SM` | `SWM?` | normal / manual sweep. Don't send `SM?`: it switches manual sweep on |
| `FA…` / `FB…` | `FA?` / `FB?` | start / stop |
| `RE-20DB` | `RL?` | reference level |
| `UB` `UM` `UU` `UE` `UW` | `UN?` → 0–4 | unit: dBm, dBmV, dBµV, dBµV emf, dBpW |
| `LL1` `LL2` `LL4` `LL8` | `UN?` → 6, `LL?` → 0–3 | volts. The reference level is then `RE100MV`. `DD10DB` goes back to dBm |
| `FON10MZ` / `FOF`, `RON30DB` / `ROF` | `FO?`, `RO?` → on, value | offset for frequencies and levels |
| `DD5DB` | `DD?` → 0=10,1=5,2=2,3=1,4=0.5,5=0.2,6=0.1 | dB/div |
| `RB30KZ` / `BA` (auto) | `RB?` / `BA?` | RBW |
| `VB10KZ` / `VA` | `VB?` / `VA?` | VBW |
| `SW200MS` / `AS` | `SW?` / `AS?` | sweep time (`SC MS US`), 30 ms to 1000 s |
| `AT20DB` / `AA` | `AT?` / `AA?` | attenuator |
| `AL` | | all auto |
| `DTN DTP DTG DTS` | `DM?` | detector normal / pos / neg / sample |
| `QN` / `QF` | `QP?` | quasi peak on / off |
| `FR` / `SI` / `SR` | `TM?` → 0 / 5 | free run / single / start sweep |
| `LI` `VI` `TV` `EX` | `TM?` → 1–4 | trigger: line, video, TV, external |
| `MN30MZ`, `MT5MZ`, `MO` | `MN?` → 1, 2, 0 | marker, delta marker (its distance), off |
| `PS`, `NXP`, `MC` | `MFL?`, `MF?`, `ML?` | peak, next peak, marker→center |
| `AW AV AB AM`, `AG 16GZ` | `TA?`, `AG?` | trace A write / view / blank / max hold, average of 16 |
| `DLN-30DB` / `DLF` | `DL?` → on, value | display line |
| `CS25MZ` / `CA` | `CS?`, `CA?` | step of the center / automatic |
| `CLN` / `CLF` | `CL?` | 30 MHz CAL signal on/off |
| `TG` / `TGF`, `TGL-10DB` | `TG?`, `TGL?` | tracking generator on / off, level (−50 to 0 dBm) |
| `SAM` / `SFM` | | sound: AM / FM (PHONE jack) |
| `VX` `VD` `VN` | | sound volume: loud / medium / quiet, about 8 dB apart. Also switches the sound and a marker on |
| `SON` / `SOF` | | sound on / off. Plays while the sweep stands still: zero span, or a marker pause |
| `IP` | | preset |
| `S0` / `S1` / `S2` | serial poll | SRQ on / off / clear status |
| | `TYP?`, `VER?` | model |

Status byte bits: 0 UNCAL, 1 cal done, **2 sweep done**, 3 average done, **5 syntax error**, 6 RQS.

## The front panel's keys

Every key except LCL has a code, so a program can press them. Several can go in one line, separated by spaces.

| Keys | Codes |
|---|---|
| CENTER FREQ, FREQ SPAN, START, STOP | `CF` `SP` `FA` `FB` |
| COUPLE, REF LEVEL, MENU | `CO` `RE` `ME` |
| TRACE A, B; USER, RECALL (see above), SHIFT, PRESET | `TA` `TB`; `UR` `RC` `SH` `IP` |
| MARKER ON, PEAK, MKR→, OFF | `MN` `PS` `MG` `MO` |
| Digits, BK SP | `0`–`9` `.` `BS` |
| GHz, MHz, kHz, Hz | `GZ` `MZ` `KZ` `HZ` |
| ↓ ↑ | `DN` `UP` |
| Knob left, right; the same in fine steps | `CD` `CU`; `FD` `FU` |
| Softkeys, from the top | `SF1`–`SF6` |
| TG | `TG` |

Most softkeys also have a code of their own, for example `DTP` for MENU, DETECTOR, POSI. These are better: they work whatever menu is open, and even if someone has rearranged the softkeys with DEFINE. The front panel in EasyATE uses them. Rest the mouse on a softkey to see its code.

`GPL?` returns the text on the analyzer's screen: 24 lines of up to 64 letters, separated by the byte 03. The manual says that's for analyzers with option 81 only, but an R3361A without it answers too. The active function is in lines 5 and 6 (counted from 0). The texts beside the softkeys are missing, and so is a number that's being typed. `G0?` and `G1?` tell where the markers are on the screen (0–700 across, 0–400 up), `G2?` the display line. `WN?` tells whether the measuring window is on, and `WTF?` `WPF?` `WUL?` `WLL?` its left and right edge, its top and its bottom.

`TA?` and `TB?` answer with two digits. The first one is what the trace shows: 0 write, 1 view, 2 blank, 3 normalized, 4 minus the display line, 5 A − B, 6 B − A. The second one is 1 for max hold and 2 for average.

A step of the center frequency takes the analyzer about 100 ms, one of the reference level or the marker about 20 ms.

Not every analyzer does everything in the manual. The development unit ignores two softkeys: PK RANGE (`PS SF6 SF3`) and SSB NOISE (`ME SF6 SF4`).

## Calibration EEPROM backup

*Calibrate → Back up the EEPROM…* (or `easyate eeprom-backup file.bin`) reads the 16 KiB compensation EEPROM at 0x1A0000–0x1A3FFF. It uses the firmware's undocumented memory monitor (`$RMLH<addr>`, which returns hex).

- The control page reads the whole EEPROM **twice** and saves only if both reads match. It writes `backups/eeprom-R361A-<time>.bin` and a `.json` report. The report has the model and option words and the checksum check (16-bit sum of 0x290 words, compared with the value stored at 0x1A0520).
- The driver **refuses every memory-write command** (`$W…`, `$S…`, anything with `$` that isn't `$RM`). This applies everywhere, including the terminal.

References: EEVblog threads "Previously undocumented GPIB read/write commands for Advantest R3361/R3261" and "Hacking the Advantest R3*61", and github.com/macafeeje/R3361A.
