# GPIB notes for the R3261/R3361

[← Back to the README](../README.md)

What it took to talk to this analyzer reliably. Commands come from chapter 7 of the operating manual and were checked on an R3361A.

## Connecting

- **Boot the analyzer before plugging in the adapter,** to be on the safe side. The development unit once hung on its splash screen with the Prologix attached. An empty backup battery is the more likely reason, [see below](#when-recall-or-save-crashes-the-analyzer), but it hasn't been tried again.
- GPIB address: **8** by default. To change it: SHIFT, LCL, number, GHz. Nothing appears on screen when you do this.
- There is no `*IDN?`. Identify it with `TYP?`, which returns for example `R3361A`.
- The default reply ending (`DL3`) is CR LF *without* EOI. Send **`DL4`** (LF + EOI) and **`HD0`** (no headers) first. After every power-up the analyzer has forgotten both, and then every question takes seconds instead of milliseconds, because the adapter waits for an EOI that never comes. EasyATE recognizes that by the CR and sends both again. Headers are also the sure sign that it was switched off: neither PRESET nor `IP` brings them back.
- After a batch of settings the analyzer can take **over 2 seconds** to answer. If you give up too early, the late reply gets mixed up with the next one. EasyATE handles this by asking the adapter for `++ver`: whatever arrives before the version is the analyzer's reply.
- **Latency:** the adapter's USB chip holds short replies back for 16 ms unless told otherwise. On Linux, EasyATE sets that to 1 ms, and a question then takes 5 ms instead of 16. On Windows, only an administrator can change that time. So EasyATE has the chip send at every line feed (the *event character* of the port). That works for all replies but those of a single digit: the chip doesn't send two bytes early. Therefore every question is followed by `++ver`, whose long answer takes the short one along. With both, the live picture comes 3.8 times a second instead of 2.5, as often as on Linux. If the program still says at its start that the driver holds answers back, set *Device Manager → Ports → USB Serial Port → Port Settings → Advanced → Latency Timer* to 1 ms, then unplug the adapter and plug it in again. With [Turbo](TURBO.md), all that makes no difference.

## Agilent 82357A and 82357B

Agilent's USB adapters (now Keysight) work without Linux-GPIB, Keysight's IO Libraries or any other GPIB software. That's for Linux and Windows. On a Mac, EasyATE only knows the Prologix, and nobody has tried that on an Apple computer yet.

| | Linux | Windows |
|---|---|---|
| **82357A** | works, tried on the development unit: the live picture, Turbo, the data log, the screenshot and the backup | works, tried on Windows 10 |
| **82357B** | built in, not tried yet | built in, not tried yet |
| **BEIMING S82357**, a copy of the 82357B | works, tried in the same way | works, tried on Windows 10, also with a data log over 12 hours |

The first two forget their firmware whenever they're unplugged, and the computer has to [send it again](#its-firmware). The BEIMING has its own.

If several adapters are plugged in, EasyATE takes the one with a device on its cable. `--port 1-3` picks one by its USB place, which is shown behind its name.

### On Linux

**Let yourself use it,** once. Paste this into a terminal, then unplug the adapter and plug it in again:

```bash
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="0957", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-gpib-usb.rules && sudo udevadm control --reload
```

### On Windows

**Choose its driver,** once. It's called WinUSB and comes with Windows 10 and 11, so there's nothing to download:

1. Plug in the adapter. Right-click the Start button, and open the **Device Manager**.
2. Find the adapter. Without a driver, it's under *Other devices*: a BEIMING is called **S82357** there, and an 82357A **Unknown device**. Right-click it, then **Update driver**.
3. **Browse my computer for drivers**, then **Let me pick from a list of available drivers on my computer**.
4. If a list of device types comes up, choose **Universal Serial Bus devices**, then **Next**. That's not the similar *Universal Serial Bus controllers*. If another list comes up, take the tick off *Show compatible hardware* first.
5. Choose **WinUsb Device** on both sides, then **Next**.
6. Windows warns that it can't tell whether the driver fits. It does: click **Yes**.

- **An 82357A or 82357B needs that twice.** Before it has its firmware, it's another device for Windows. So choose the driver, and start EasyATE, which sends the firmware. Then choose it again for the device that shows up, such as **82357A (041012-10:21)**, and start EasyATE again. **Leave the adapter plugged in meanwhile,** or it forgets its firmware. That's only the first time: later, EasyATE does it by itself in a few seconds.
- **If you have Keysight's IO Libraries:** they have a driver of their own, and only one can have the adapter. With WinUSB, Keysight's software doesn't find it any more. To go back, open the adapter in the Device Manager, then *Uninstall device* or *Roll Back Driver*, and plug it in again.
- At another USB port, Windows may want to be told again. On our PC, it didn't.

### Its firmware

Not for the BEIMING. The file is Agilent's, so it can't come with EasyATE. The Linux-GPIB project keeps both in its [firmware collection](https://github.com/fmhess/linux_gpib_firmware), in the folder `agilent_82357a`:

| Adapter | File |
|---|---|
| 82357A | `82357a_fw.hex` |
| 82357B | `measat_releaseX1.8.hex` |

Put the file into a folder named `firmware` next to EasyATE. If you have Linux-GPIB's firmware installed, EasyATE finds it there.

### Good to know

**What EasyATE changes in the BEIMING copy.** As it is, it takes 160 ms for a trace, and the analyzer could send it in 122. Its processor runs at a quarter of its speed. So EasyATE changes a few bytes of the adapter's program: it's faster while an answer comes in, waits less between two messages, and can read on behind an end mark, which the exact copy of the screen needs. With Turbo, that made 11.6 pictures a second instead of 8.3 when we measured it. The change is only in the adapter's working memory and gone when it's unplugged, and nothing is written into it for good. If the adapter has another version of that program, EasyATE leaves it alone. Then it works as well, only slower and without the exact copy.

**For programmers:** the BEIMING copy takes far fewer messages than Agilent's adapters. If it gets one it doesn't know, it confirms it over and over and does nothing else until it begins anew. That's why other software may hang with it. The rules are at the top of [agilent.rs](../src/agilent.rs), and the changes in [beiming.rs](../src/agilent/beiming.rs).

If the adapter was in the middle of something when a program was ended by force, EasyATE ends that and goes on. If it doesn't answer at all any more, unplug it and plug it in again.

## How fast is it?

Measured on the development unit, on Linux:

| | |
|---|---|
| A question, such as `CF?` | 5 ms |
| A trace, 1403 bytes | 122 ms: 64 ms until the first byte, then 41 µs for each one |
| A setting | 50 to 700 ms |
| A live picture | 240 ms, so 4 a second: the trace, a few questions, and time for a new sweep |
| A live picture with [Turbo](TURBO.md) | 70 ms, and 24 ms of that for the trace. With 30 ms sweeps, 49 ms |

- **The analyzer is the slow part.** It delivers 24 kB/s. The adapter alone sends the computer about 450 kB/s. That's why the Agilent 82357A and the BEIMING S82357 are just as fast: 3.9 pictures a second, and 14 with Turbo. It's the firmware's way of sending that takes so long: with a [short program of its own](TURBO.md#for-programmers), the analyzer reaches about 60 kB/s.
- **The baud rate makes no difference.** The times are the same from 9,600 to 3,000,000 baud. The adapter only looks like a serial port: it's a USB device, and its chip ignores that number.
- **What does help:** ask before you set something, because a question is 10 to 100 times faster. And leave the analyzer alone between two traces, see below.

## Traps

- In **full span** (`FS`) the analyzer silently ignores `CF`, `SP`, `FA` and `FB`, and its CENTER FREQ and FREQ SPAN keys do nothing either. Send `LS` (linear span) first; it brings back the center and span from before full span. `SPM?` tells you the mode.
- Use `ZS` for zero span. `SP0HZ` works too, but the analyzer still calls that mode linear, and `LS` won't lead back.
- **It doesn't sweep while it answers,** except with [Turbo](TURBO.md). Traces read back to back come 8 times a second, but 99% of their points are old. Leave the analyzer alone for one sweep + 50 ms between readings. At a 50 ms sweep that gives nearly 4 whole new sweeps a second.
- **After a change, the trace is wrong for a while,** and a peak search (`PS`) finds what isn't there any more. It still holds points from before, and the first sweep afterwards can have wrong frequencies. On the new scale such points mean nothing: an old LO spike can look like a strong signal. So first ask something: the analyzer answers when it's done with the change (up to 0.3 s, for dB/div 0.7 s). Then either leave it alone for 0.8 s + 2.2 × sweep time, or wait 0.3 s and take a single sweep (`SI`, `S2`, `SR`, then poll for bit 2). Even then, the first sweep's frequencies differ from the next one's by up to 0.3% of the span. Going back from single to continuous sweeps (`FR`) counts as a change, too. Two big jumps within half a second sometimes (2 of 70 tries) brought one more bad sweep about 2 s later.
- **Single sweeps can be 1 to 25 MHz off after the center has moved.** For spans up to 500 MHz, the analyzer locks its oscillator before a sweep. It gives it only a moment for that, and doesn't check whether it has worked. So after a step of 1 MHz or more, everything can be too far to the right, for up to 10 sweeps. How often depends on the place: when we went on by 20 MHz each time, 5 of 24 sweeps were wrong at 90 MHz, and none of 76 at 915 MHz. With steps of 5 MHz, it was every second one there. **The cure:** before every step, take one single sweep of a narrow view at the new place, such as `CF50MZ SP1MZ RB30KZ`. That costs 0.7 s. Views up to 2 MHz were always right, and so was the first wide sweep after one with the same center. In continuous sweep, the analyzer finds its way by itself within about a second. With more than 500 MHz it never locks, and everything is 5 to 15 MHz too far right, but the same every time.
- **Now and then, a single sweep doesn't begin** if the view changes right after the end of the last one: once in 130 times here, and not once in 400 with a pause of 40 ms before. Bit 2 never comes then, and the analyzer stands still even in free run. Another `SR` doesn't help. Setting the span again does, even to what it is: `SP20MZ SR`.
- **Setting something takes 50 to 700 ms, even if it's set that way already.** A question takes 4 ms, so ask first. Until the next answer, it's about 80 ms for `FR`, `LI` and the detector, 100 ms for `RE`, `RB`, `SW` and `AT`, 180 ms for `ZS`, 240 to 350 ms for `LS`, 500 ms for dB/div and 550 ms for `SI`.
- **The analyzer's keys are locked while it's in REMOTE**, and every command, question and reading puts it there. `++loc` frees them. Asking for one setting takes a few ms and doesn't disturb a half-typed number, so a program can watch what someone does on the front panel.
- **Never send `SM?`.** It switches on *manual sweep* and sweeps stop finishing. `SN` goes back to normal. The query you want is `SWM?`.
- **Don't send `RC` (RECALL) or `SHRC` (SAVE) unless you've checked the analyzer's memory.** They open its list of saved settings, and [that can crash it](#when-recall-or-save-crashes-the-analyzer). The adapter hangs with it, and only switching the analyzer off and on helps. Leave out `RF` and `RN` (RECALL, too), because they also write to the EEPROM. EasyATE's terminal refuses them all. On its [front panel](FRONT-PANEL.md#save-and-recall), RECALL and SAVE look at that memory first. DEFINE (`SH` `UR`) and MEM CD (`SH` `4`) open a window, too, and haven't been tried.
- **`TGL-10DB` also switches the tracking generator on.** To set only the level, send `TGL-10DB TGF`.
- **The generator's level goes by the unit of the screen.** −10 dBm is `TGL97DB` when the screen is in dBµV, and `TGL?` says 97. In volts, the level comes out about 1 dB wrong, so go back to dBm first (`UB`).
- **Offsets count for what you send, too.** With `FON10MZ`, `CF100MZ` gives 100 MHz on the screen and 90 MHz at the input. So set the offsets first, then frequencies, levels and markers.
- A center close to 0 Hz makes the span narrower: at 2.6 GHz span, `CF100MZ` leaves 600 MHz. When you move, set the center first and then the span.
- Quasi peak (`QN`) sets an RBW of 120 kHz and a VBW of 1 MHz, and `QF` leaves both behind. Send `RB30KZ BA VA` after it, in one line, or `AL`. With `BA` alone, the RBW stays at 120 kHz, although `BA?` says that it's automatic.
- VBW comes in steps of ten: `VB3KZ` gives 1 kHz. Its automatic setting takes 1 kHz for an RBW of 3 kHz, and then a sweep over 5 MHz takes 4 s. With `VB10KZ` it's 1.2 s, for 1.4 dB more noise.
- **The line trigger (`LI`) is good for more than TV sets.** In zero span, every sweep then begins at the same moment of the mains cycle, so noise that goes up and down with the mains stands still on the screen. Three things to know: sweeps take 0.7% longer than set, the "sweep done" bit is of no use there (wait for the sweep time and 50 ms more), and after a new `CF` the trace needs 0.5 s. After 0.3 s, 2 of 12 still had points of the frequency before. The [noise finder](NOISE-FINDER.md) works that way.
- **Two levels of attenuation in turns** go fast in single sweep: `AT20DB SR` in one line, and the sweep is right from its first point on. With 50 ms sweeps, that takes half a second. The 30 MHz test signal read −20.0, −19.8, −19.8, −20.0 and −20.0 dBm at 10 to 50 dB, while the noise rose by 8 to 10 dB each time. So a signal whose level changes with the attenuator doesn't come in through INPUT as it's shown: that's the [ghost test](GHOST-TEST.md).
- "Sweep done" comes a little early. For up to 40 ms afterwards, the trace can still have points of the sweep before.
- `RB`, `VB`, `SW`, `AT`, `CS` and `MPM` without a number don't change the value, but they end its automatic setting.
- `NIU` (noise in dBµV/√Hz), `AN0` to `AN2` (antennas) and `CRN` (antenna correction) switch all levels to dBµV, and it stays that way after `NIF`, `AF` and `CRF`. `UB` goes back to dBm.
- **A question that it doesn't know gets its last answer once more.** To find out, first ask something with an answer that can't be mistaken, such as `$RMLH0`. EasyATE's terminal does that.
- The analyzer doesn't say so when it ignores a command. For example, `SDM`, `DS`, `M1`, `M3`, `ADJ` and `ADG` need both markers, and in manual sweep `SDM`, `SDW` and `PUN` do nothing.
- Adjacent channel power (`ADJ`) is measured around the first marker, not around the delta marker, whose distance only tells the width. For the 2 MHz around 32 MHz: `MN32MZ`, `MT2MZ`, `ADJ`.
- Titles (`LON/…/`) come out in capitals.
- **A signal far above the top of the screen reads too low:** at most 10 dB over the reference level at 10 dB/div, and only 0.4 to 1.25 dB at 1 dB/div and finer, however strong it really is. With less than 30 dB of attenuation, one that was 10 dB over the top read 2 to 3 dB too low already.
- **While the 30 MHz test signal is on, INPUT is disconnected.** So it can be measured with an antenna in place, and nothing from there gets in.
- **With an attenuator that's set by hand, the reference level goes up to 10 dB below the attenuation, and no higher:** 0 dBm at 10 dB, +20 dBm at 30 dB. A higher one is cut without a word, and if you lower the attenuation, the level goes down with it. So when both go up, set the attenuator first. With `AA`, it goes up by itself.
- With automatic sweep time, frequencies are off by up to 1.7% of the span (the worst was +86 kHz at a 5 MHz span). Four times slower, the error stayed within 0.6%. It grows evenly from the center to both edges, so the test signal at a few places on the screen tells how to correct it. The [survey](SURVEY.md) and the [band watch](BAND-WATCH.md) do that, and 1 to 14 kHz are left at a 10 MHz span.
- **What that can't correct:** the scale is slightly bent, by up to one point (a 700th of the span). If you read one trace after the other, as for a live picture, signals move to the right from about the fourth one on: by 0.7 points at the left edge and 0.15 at the right one, with 50 ms sweeps over 27 MHz. So read the test signal the same way. With [Turbo](TURBO.md#whats-different-in-the-picture), they're elsewhere again, by up to 1.5 points. And at 500 to 600 MHz, with spans of 1 to 2 MHz, the whole picture was 10 to 40 kHz off at some center frequencies, once 77 kHz.
- **A sweep that begins at 0 Hz shows a tall spike at the left edge.** That's the analyzer's own LO feedthrough, not a signal. It reads about −7 dBm without attenuation, +3 dBm at 10 dB, and 10 dB more with every 10 dB you add. It isn't always where it belongs, either: it was found up to 1.6% of the span farther right (at 6.4 MHz with a span of 500 MHz), and in other sweeps it was out of the picture. So a program that looks for strong signals can't just skip the first few points. EasyATE looks for the spike and begins where it ends.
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

## The analyzer's memory

The firmware has a memory monitor that isn't in the manual. `$RMLH1A3FE0` returns the 4 bytes from address 1A3FE0 on, `$RMWH1A3FE0` only 2. The answer is a hex number with 8 digits, or 4. It ends with CR and LF even after `DL4`, and takes 3 ms.

| Address (hex) | |
|---|---|
| 000000–07FFFF | the firmware, in EPROMs. 512 KB in version F00 |
| 100000–13FFFF | working memory |
| 180000–183FFF | settings: the present ones, the channels of SAVE, the results of CAL ALL, limit lines and antenna tables. A battery keeps it. It begins with the version of the firmware: `$RMLH180000` returns 46303020, which is `F00` and a space. `VER?` doesn't tell that, it only says 3 |
| 1A0000–1A3FFF | EEPROM: the factory's calibration, and the options |

[Backups](BACKUPS.md) copies the firmware and the EEPROM. The calibration has a checksum: the 16-bit sum of the first 0x290 words is at 1A0520. If the word at 1A3FD0 isn't 1111, it's the sum of 0x280 words, at 1A0500. The firmware has no checksum that's known. Its size isn't written anywhere either, so EasyATE goes by the function calls in it: they lead to all of its chips.

**`$W…` and `$S…` write to that memory.** EasyATE refuses them, and everything else with a `$` that isn't `$RM`. That goes for the terminal and the command line, too. Only [Turbo](TURBO.md) writes there, to three places in the working memory.

### Options

The last words of the EEPROM tell what the analyzer is and which options it has. This is how firmware F00 reads them:

| Address | | On |
|---|---|---|
| 1A3FE0, 1A3FE2 | model, for example 0003 and 361A | |
| 1A3FE4 | built-in controller (option 81) | 1111 |
| 1A3FE6 | occupied bandwidth and adjacent channels | 2222 |
| 1A3FE8 | gated sweep | 3333 |
| 1A3FEA | serial port | 4444 |
| 1A3FEC | preselector | 5555 |
| 1A3FEE | new synthesizer | 6666 |
| 1A3FF0 | RECALL mode, written by `RF` and `RN`. It's NORMAL if this isn't 7777 | 7777 = FAST |
| 1A3FF2 | multi marker | 8888 |
| 1A3FF4 | where the multi marker's readout is. It's at the top if this isn't 9999 | 9999 = bottom |
| 1A3FF6 | printer | AAAA |
| 1A3FFA | power averaging | CCCC |
| 1A3FFC | CDMA measurements | DDDD |
| 1A3FFE | 10 kHz bandwidth for quasi peak | EEEE |

The report of a calibration backup lists them. An option that needs parts of its own won't work without them, so it's no use to write to these words.

### The results of CAL ALL

EasyATE's [health record](HEALTH.md) reads these. The addresses are those of firmware `F00`. All numbers are signed, with the high byte first. Levels are in 1/1000 dB, and they're what the analyzer adds: positive if it read too low.

| Address | |
|---|---|
| 18218E | overall level |
| 182190 | attenuator, 0 to 50 dB: 6 words |
| 18219E | first IF amplifier, 0 to 60 dB: 7 words |
| 1821AE | second IF amplifier, 0 to 40 dB: 5 words |
| 1821B8 | the steps of 1 dB: 16 words |
| 1821D8 | level of the RBW filters: 13 words, from 1 MHz down to 30 Hz, then those for quasi-peak, 120 kHz, 9 kHz and 200 Hz |
| 1821F2 | scales: 1, 2, 5 and 10 dB per division, 10 dB with 12 divisions, linear |
| 1821FE | centers of the same 13 filters: 4 bytes for the MHz and 4 for the rest in 1/100 Hz, each |
| 182266 | tuning of the tracking generator for the first 10 of them. 2048 is the middle |
| 182334 | log amplifier at 10 dB per division: 71 words, where the test signal was on the screen for every dB below the top. A dB is 40 |
| 1824C8 | not 0 if there are results |
| 1824E0 | not 0 while they're used (CAL CORR) |
| 1824F4 | the item that's being calibrated right now, or 0 |
| 182502 | the sum of the 406 words from 18218E on. The analyzer checks it when it's switched on. If it's wrong, it drops the results |

## What the manual leaves out

Firmware F00 knows 393 commands, and about 60 of them aren't in the operating manual. They were found by reading the firmware, and **except for `PRT` and `PLT`, they haven't been tried**. Some of them:

| Codes | What they seem to do | Option |
|---|---|---|
| `PWAN` / `PWAF`, `PWA?` | average power on / off | power averaging |
| `PWTN` / `PWTF`, `PWT?` | total power on / off | power averaging |
| `PWTM` *n* | how many sweeps to average | power averaging |
| `NQSTN` / `NQSTF`, `NQST?` | root-Nyquist filter for the adjacent channels on / off, with `SRATE` (symbol rate) and `RFCT` (roll-off) | power averaging |
| `NADC`, `JDC` | presets for the digital mobile radio of the US and of Japan | power averaging |
| `CDN` / `CDF` | CDMA measurements on / off | CDMA |
| `PCHN` / `PCHF`, `PNON` / `PNOF`, `PAVN` / `PAVF` | power of the channel, of the noise, average power, each on / off | CDMA |
| `TMF` / `TMR`, `CMDL` *n* / `CMDH` *n* | transmit direction forward / reverse, channel number | CDMA |
| `PRT`, `PLT` | the next answer is a picture of the screen, [see below](#the-screen-as-a-picture) | |
| `TVCH` *n*, `TVCHMODE`, `TVCHED` | TV channels. **Leave out `TVCHED`:** it opens a window, and in a simulation, the analyzer took no more commands after that. Switching it off should help | |
| **`FCS`** | **writes to the calibration memory: never send it.** It makes the checksum fit whatever is in there, so damage doesn't show any more. EasyATE refuses it | |

That's also why it's a bad idea to try out codes at random.

**Two menus aren't in the manual either.** They open with SHIFT and a key without blue text, if the option is there:

- **SHIFT, 2: CDMA,** with the power of a channel, the noise and the carrier
- **SHIFT, 3: UTILITY,** with average power, total power, and a graph and a filter for the adjacent channels

Their settings are in the memory with the battery, too. So check first [whether that's in order](#when-recall-or-save-crashes-the-analyzer): on the development unit, those of the CDMA menu were garbage as well.

## The screen as a picture

Send `PRT` or `PLT`, then read. The analyzer answers as if you were a printer or a plotter. That's what EasyATE's [screenshots](SCREENSHOT.md) are made of. The times are from a real R3361A.

| | `PRT` | `PLT` |
|---|---|---|
| Made for | an HP 2225 printer (ThinkJet), in PCL | a pen plotter, in HP-GL |
| What comes | every dot, 880 × 480, without the names of the softkeys | lines and letters: what PLOT MODE chooses in the menu PLOT (SHIFT, 8) |
| Size | 66,906 bytes | about 16,000 with one trace |
| Time | 15 s | 3.3 s |
| How to read it | until nothing more comes, because EOI is there three times for each row: `++read` without `eoi` | up to the EOI at the end: `++read eoi` |

- **`PRT` sends the screen lying on its side:** 880 times `ESC*b70W` and 70 bytes. The first 10 of these are the empty margin, and the other 60 are one *column* of the screen, from the bottom to the top. With HALF in the printer's menu on the analyzer, it's 492 rows of 118 bytes instead, upright, and it takes 10 s.
- **`PLT`** puts the edges of the drawing into `IP` and `SC`, writes each letter by itself, and ends with `IN;SP0;PU0,0;`. The `0` after that doesn't belong to it.
- It doesn't sweep while it sends. If you stop reading halfway, it gives up after a moment and takes the next command. That has only been tried in a simulation.
- EasyATE's [decoder](../src/screenshot.rs) reads both.

## When RECALL or SAVE crashes the analyzer

RECALL froze the development unit twice: with `RC` alone, and with `RF RC 9 CF` (fast mode, channel 9, then another key). The analyzer took that line and nothing after it, the adapter hung with it, and only switching it off and on helped. This is the reason, going by the firmware and by what was in the memory for the settings:

1. That memory lives on a battery. When the battery has been empty, it wakes up with garbage in it. The analyzer notices that when it's switched on, and sets everything up anew.
2. Firmware F00 has a mistake in there. With about every second kind of garbage, it's busy for hours with that, and **hangs on its splash screen**. Switch it off and on, and it starts, because it thinks that this has been done already.
3. From then on, the saved channels have garbage for names, and these names have no end. Whatever would have been set up after them has garbage in it, too. RECALL and SAVE show a list of them. That writes over memory that's needed for something else, and the analyzer crashes. Its own keys RECALL and SAVE show the same list, so they should do the same.

**Is yours affected?** Click RECALL on EasyATE's [front panel](FRONT-PANEL.md#save-and-recall). It only reads the ten names. If they're in order, you see them in a list, and otherwise a message.

Or look yourself: open the terminal (key T), type `$RMLH181F22` and press Enter. That reads how the name of channel 1 begins:

- `20202020` is four spaces, so there's no name. All is well.
- Other text is fine, too. Each pair of digits is then between 20 and 7E, for example 41 for an A.
- Anything else is garbage: **don't press RECALL or SAVE.** The development unit said `0F0FF8F0`, and `20202020` after the reset.

The address is right for firmware F00, and maybe not for others.

**How to put it right:** clear that memory with Advantest's own [reset](https://docs.ampnuts.ru/eevblog.docs/Advantest/Advantest_Reset_Instructions.pdf). It worked on the development unit: half of that memory was garbage before, and nothing of it was left. SAVE and RECALL have worked since then, on its keys and over the cable.

1. Switch the analyzer off. Pull the adapter off its GPIB socket.
2. Switch it on, and tap **SHIFT** at once, several times a second, until the screen says **Forced initialize mode**. The key only counts for about a second. If the trace comes up, that was too late: switch it off and try again.
3. Type **94375**. The digits don't show. After the fifth one, the analyzer says OK and goes on starting. If it says NG, a digit was wrong and nothing has been cleared.
4. When the trace is there, plug the adapter in again. When the analyzer is warm, run [CAL ALL](CALIBRATION.md) again.

That clears the present settings, the saved channels, the results of CAL ALL, the limit lines, the antenna tables and the USER softkeys. The factory's calibration isn't touched, and the GPIB address is 8 again.

> [!CAUTION]
> If the screen says **Forced EEPROM initialize** instead, switch the analyzer off and type nothing. That's another reset, on the OFF key of the markers, and it wipes the model and the options.

If the analyzer hangs on its splash screen again after it was off for a while, its battery is empty.

## RECALL and SAVE over the cable

Only with that memory in order, see above. These lines do what the keys do, here for channel 9:

| Send | |
|---|---|
| `SH RC 9 SF1 CF` | save the settings. If the channel has no title, it gets the text in the top line of the screen (`LON/text/`), up to 30 letters |
| `RC 9 SF1` | recall them. The top line is one of them, and if it was empty, the title goes there |
| `SH RC 9 GZ SF4 CF` | protect the channel, or end that |

- **The `CF` closes the list.** RECALL does that by itself. While the list is open, the analyzer still answers questions.
- **`SH` switches SHIFT on, or off if someone has just pressed it.** Then `SH RC 9 SF1` would recall instead of saving. SHIFT is on if the last digit of `$RMLH1000C4` is odd.
- If RECALL is in its FAST mode ([1A3FF0](#options) is 7777), it doesn't wait for `SF1`, so send `RC 9 CF`. This one hasn't been tried.

**What's in the channels** can be read without opening the list. These are the addresses in firmware F00, in hex, for channel *n*:

| Address | |
|---|---|
| 180042 | the present settings, 1CA bytes. The channels have copies of this block |
| 18020E + 1CC × *n* | the settings of a channel |
| 181EFE + 24 × *n* | its title: 30 letters and a 0 |
| 181F1E + 24 × *n* | 2 bytes: the 16-bit sum of the settings, or 0 if nothing is saved |
| 181F20 + 24 × *n* | 2 bytes: 0001 if it's protected |

In such a block, the center frequency is at 34 (MHz) and 38 (tenths of a Hz), the span at 70 and 74, the RBW at AC, the VBW at B0 (Hz), the sweep time at B4 (µs), the attenuator at B8 and the reference level at C2 (tenths of a dB, in dBm). Each has 4 bytes.

## Sources

EEVblog threads "Previously undocumented GPIB read/write commands for Advantest R3361/R3261" and "Hacking the Advantest R3*61", github.com/macafeeje/R3361A, and the firmware of the development unit.
