# GPIB notes for the R3261/R3361

[← Back to the README](../README.md)

What it took to talk to this analyzer reliably. Commands come from chapter 7 of the operating manual and were checked on an R3361A.

## Connecting

- **Boot the analyzer before plugging in the adapter.** With the Prologix attached during power-up, the development unit hung on its splash screen.
- GPIB address: **8** by default. To change it: SHIFT, LCL, number, GHz. Nothing appears on screen when you do this.
- There is no `*IDN?`. Identify it with `TYP?`, which returns for example `R3361A`.
- The default reply ending (`DL3`) is CR LF *without* EOI. Send **`DL4`** (LF + EOI) and **`HD0`** (no headers) first.
- After a batch of settings the analyzer can take **over 2 seconds** to answer. If you give up too early, the late reply gets mixed up with the next one. EasyATE handles this by asking the adapter for `++ver`: whatever arrives before the version is the analyzer's reply.
- The adapter's USB chip holds short replies back for 16 ms unless told otherwise. On Linux, EasyATE sets that to 1 ms, and a question then takes 5 ms instead of 16. On Windows there's a setting that should do the same (not tried): *Device Manager → Ports → the adapter → Port Settings → Advanced → Latency Timer*.

## Traps

- In **full span** (`FS`) the analyzer silently ignores `CF`, `SP`, `FA` and `FB`, and its CENTER FREQ and FREQ SPAN keys do nothing either. Send `LS` (linear span) first; it brings back the center and span from before full span. `SPM?` tells you the mode.
- Use `ZS` for zero span. `SP0HZ` works too, but the analyzer still calls that mode linear, and `LS` won't lead back.
- **It doesn't sweep while it answers.** Traces read back to back come 8 times a second, but 99% of their points are old. Leave the analyzer alone for one sweep + 50 ms between readings. At a 50 ms sweep that gives nearly 4 whole new sweeps a second.
- **After a change, the trace is wrong for a while.** It still holds points from before, and the first sweep afterwards can have wrong frequencies. On the new scale such points mean nothing: an old LO spike can look like a strong signal. So first ask something: the analyzer answers when it's done with the change (up to 0.3 s, for dB/div 0.7 s). Then either leave it alone for 0.8 s + 2.2 × sweep time, or wait 0.3 s and take a single sweep (`SI`, `S2`, `SR`, then poll for bit 2). Going back from single to continuous sweeps (`FR`) counts as a change, too. Two big jumps within half a second sometimes (2 of 70 tries) brought one more bad sweep about 2 s later.
- **Setting something takes 50 to 700 ms, even if it's set that way already.** A question takes 4 ms, so ask first.
- **The analyzer's keys are locked while it's in REMOTE**, and every command puts it there. `++loc` frees them. Asking for one setting takes a few ms and doesn't disturb a half-typed number, so a program can watch what someone does on the front panel.
- **Never send `SM?`.** It switches on *manual sweep* and sweeps stop finishing. `SN` goes back to normal. The query you want is `SWM?`.
- **A signal far above the top of the screen reads too low:** at most 10 dB over the reference level at 10 dB/div, and only 0.4 to 1.25 dB at 1 dB/div and finer, however strong it really is.
- With automatic sweep time, frequencies are off by up to 1.7% of the span (the worst was +86 kHz at a 5 MHz span). Four times slower, the error stayed within 0.6%.
- A full-span sweep shows a tall spike at the far left. That's the analyzer's own LO feedthrough at 0 Hz, widened by the 1 MHz RBW.
- Codes are matched longest first. If two could run together, put a space between them: `MF LC`, not `MFLC`.

## Trace data

- 701 points, read left to right from the start frequency. Binary `TBA?`/`TBB?` gives 1402 bytes of **big-endian** 16-bit values, then a line feed with EOI. Read the line feed too: left behind, it passes for the next answer. `TAA?`/`TAB?` gives text, one value per line.
- Count 400 = top graticule line = reference level, and 400 counts always span the full screen height.
  The number of divisions depends on the scale (`DV?`): 8 at 10 dB/div (50 counts each), 10 at 5 dB/div and finer (40 counts each).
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
| `DD5DB` | `DD?` → 0=10,1=5,2=2,3=1,4=0.5,5=0.2,6=0.1 | dB/div |
| `RB30KZ` / `BA` (auto) | `RB?` / `BA?` | RBW |
| `VB10KZ` / `VA` | `VB?` / `VA?` | VBW |
| `SW200MS` / `AS` | `SW?` / `AS?` | sweep time (`SC MS US`), 30 ms to 1000 s |
| `AT20DB` / `AA` | `AT?` / `AA?` | attenuator |
| `AL` | | all auto |
| `DTN DTP DTG DTS` | `DM?` | detector normal / pos / neg / sample |
| `FR` / `SI` / `SR` | `TM?` | free run / single / start sweep |
| `PS`, `NXP`, `MC` | `MFL?`, `MF?`, `ML?` | peak, next peak, marker→center |
| `AW AV AB AM` | `TA?` | trace A write / view / blank / max hold |
| `CLN` / `CLF` | `CL?` | 30 MHz CAL signal on/off |
| `TG` / `TGF`, `TGL-10DB` | `TG?`, `TGL?` | tracking generator on / off, level (−50 to 0 dBm) |
| `SAM` / `SFM` | | sound: AM / FM (PHONE jack) |
| `VX` `VD` `VN` | | sound volume: loud / medium / quiet, about 8 dB apart. Also switches the sound on |
| `SON` / `SOF` | | sound on / off. Plays while the sweep stands still: zero span, or a marker pause |
| `IP` | | preset |
| `S0` / `S1` / `S2` | serial poll | SRQ on / off / clear status |
| | `TYP?`, `VER?` | model |

Status byte bits: 0 UNCAL, 1 cal done, **2 sweep done**, 3 average done, **5 syntax error**, 6 RQS.

## Calibration EEPROM backup

*Calibrate → Back up the EEPROM…* (or `easyate eeprom-backup file.bin`) reads the 16 KiB compensation EEPROM at 0x1A0000–0x1A3FFF. It uses the firmware's undocumented memory monitor (`$RMLH<addr>`, which returns hex).

- The control page reads the whole EEPROM **twice** and saves only if both reads match. It writes `backups/eeprom-R361A-<time>.bin` and a `.json` report. The report has the model and option words and the checksum check (16-bit sum of 0x290 words, compared with the value stored at 0x1A0520).
- The driver **refuses every memory-write command** (`$W…`, `$S…`, anything with `$` that isn't `$RM`). This applies everywhere, including the terminal.

References: EEVblog threads "Previously undocumented GPIB read/write commands for Advantest R3361/R3261" and "Hacking the Advantest R3*61", and github.com/macafeeje/R3361A.
