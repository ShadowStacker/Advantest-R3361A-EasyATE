# Calibrating the R3361A

[← Back to the README](../README.md)

> **Easiest way:** open the control page and click the tab **Calibrate** at the top. The wizard walks through steps 1 and 2 below one at a time. Each step tells you what to connect, what you should see on the analyzer, and which front-panel keys do the same thing. It runs the step over GPIB and shows a pass/fail table against these specs. At the end it puts your settings back and lets you download a report.
>
> Example, from the R3361A this was developed on: CAL CORR had been switched off, and the CAL signal read −21.5 dBm. After CAL ALL (3 min 14 s) it read **−20.08 dBm**, and RBW switching from 1 MHz to 300 Hz stayed within **±0.08 dB**. With an N–N cable from TG OUTPUT to INPUT, the TG read **−9.70 dBm** at 30 MHz (limit −10 ± 0.8). Flatness from 100 kHz to 2.6 GHz was **+0.6 / −1.2 dB** relative to 30 MHz, including −0.85 dB at 2.6 GHz, mostly cable loss.
>
> A tall spike at the far left of a full-span sweep (0 to about 15 MHz) is the analyzer's own LO feedthrough, not a fault. The wizard checks 100 kHz – 20 MHz in its own sweep at RBW 30 kHz.

Sources: operating manual §4.6 (Calibration Function), chapter 5 (Tracking Generator), and the specifications in chapter 10. Page numbers below are manual pages. The specs quoted are for the R3361C, the closest model the manual covers.

There are three levels of calibration. Levels 1 and 2 are things you can do at the bench. Level 3 is a service job.

| Level | What it fixes | Equipment |
|---|---|---|
| 1. Self-calibration (CAL ALL) | Reference level, RBW switching, log linearity, IF gain steps, attenuator steps | None. The analyzer uses its own 30 MHz reference |
| 2. Checks with the TG and the N–N cable | Shows whether the analyzer and TG are healthy across the band. Normalizes out the cable for later measurements | An N-to-N cable |
| 3. Service adjustment (frequency-response EEPROM, reference oscillator) | Factory-level accuracy | Calibrated generator and power meter, 10 MHz standard, maintenance manual |

**Back up the EEPROM first:** *Calibrate → Back up calibration and firmware…* in the menu, see [Backups](BACKUPS.md). Levels 1 and 2 don't write to the EEPROM, but keep the backup in case something ever does.

---

## 1. Self-calibration (do this first, and repeat whenever the room temperature changes)

1. **Warm up for at least 30 minutes; an hour is better.** The manual says to calibrate only after warm-up (p. 4-88), and the frequency drift spec assumes one hour.
2. Remove any strong signal from INPUT. The calibration uses an internal path, but don't leave a strong signal on the input while it runs.
3. Press **SHIFT**, then **7** (CALIBRATION), then the **CAL ALL** softkey.
   It works through total gain, input attenuator, IF step amplitude, RBW switching (30 Hz–1 MHz), log linearity at 10/5/2/1 dB per division, and TG tracking. It takes a few minutes. When it finishes, the analyzer switches to error-correction mode by itself.
4. In the same menu, make sure **CAL CORR = ON** (use the calibration results) and **FREQ CORR = ON** (use the factory frequency-response table).

Over GPIB: `S2` (clear status), then `CLA`, then wait for status bit 1 (cal done). Then `CCN` and `FCN`. Query with `CC?` and `FC?`.

EasyATE keeps what CAL ALL had to correct in the [health record](HEALTH.md). There you see what has changed since the last time.

### Check that it worked

Turn on the CAL signal (*Analyzer → 30 MHz test signal* in the menu, or `CLN-20DB`). Then set:
- center 30 MHz, span 1 MHz
- RBW 300 kHz
- ref level −10 dBm, 1 dB/div

Run a peak search. The marker should read **−20.0 dBm ± 0.3 dB**. That's the spec: reference level accuracy ±0.3 dB from 0 to −50 dBm after automatic calibration.

Then switch RBW through 1 MHz, 100 kHz, 10 kHz, 1 kHz and 300 Hz. The level should stay within **±0.3 dB** (RBW switching spec).

That's the level. What about the filters, the frequencies and the noise? The [factory tests](FACTORY-TESTS.md) compare those with the factory's limits, without any other instruments.

---

## 2. Checks with the tracking generator and an N–N cable

Connect **TG OUTPUT → cable → INPUT**. Keep the TG at **−10 dBm or lower** (p. 5-15 recommends this to protect its output, and it's the level all the TG specs use).

What the TG specs say you should expect:
| | Spec |
|---|---|
| TG level at 30 MHz, −10 dBm | ±0.5 dB |
| TG flatness 100 kHz–1 GHz / 9 kHz–2.6 GHz | ±0.7 dB / ±1.5 dB |
| Analyzer frequency response 100 kHz–2 GHz / 9 kHz–2.6 GHz | ±0.5 dB / ±1.0 dB |
| A good 1 m N cable | about 0.1 dB at 30 MHz, ~0.5–1 dB at 2.6 GHz |

### 2a. Level cross-check at 30 MHz
TG on at −10 dBm (`TG`, then `TGL-10DB`). Center 30 MHz, span 1 MHz, ref 0 dBm, 1 dB/div, peak search.
The marker should read **−10 dBm ± about 0.8 dB**, which is the TG and analyzer tolerances added together.

### 2b. Through-response (flatness) check
- Start 100 kHz, stop 2.6 GHz, RBW auto
- Ref level −5 dBm, **1 dB/div** (or 2 dB/div)
- **Pos peak** detector, max hold off

You'll see the combined TG + analyzer + cable response. It should be a smooth line within roughly **±2 dB**, sloping down a little at the top end because of cable loss.
- **Healthy:** smooth and within about 2 dB.
- **Look into it:** dips or steps of several dB, a sharp notch, or a sudden jump at a band edge. Those usually mean a bad cable or connector, or a problem in the TG or front end.

This check can't tell whether an error comes from the TG or the analyzer, because both are in the loop. To pin it on one of them you need an independent reference, such as a power meter or a known-good generator.

### 2c. Normalize for measuring a device (the TG's own kind of "calibration")
This is what you do before measuring a filter, amplifier or cable. It removes the TG, cable and analyzer response, so that 0 dB means the "through" connection. For filters, cables and attenuators, EasyATE's [filter check](FILTER-CHECK.md) does all of it for you.

On the control page: switch the **Generator** on, set the frequency range, connect the through cable and click **Store reference**. Then put the device in its place.

On the analyzer itself (pp. 5-4 to 5-8):

1. Set the frequency range, ref level and RBW you'll use for the measurement. **Changing any of them afterwards invalidates the normalization.**
2. With the through cable connected, press **A**, **NORMALIZE**, **DISP LINE ON**, and move the display line close to the trace.
3. Press **CORRECT** (stores the through response), then **NORM A** (switches on A − DL → A).
4. Put the device under test in place of the through connection. The trace now shows its response relative to the through.

Over GPIB: `ANN` (normalize on), `AR` (save correction data), `ANF` (normalize off). Display line: `DLN…`/`DLF`.

When RBW is **300 Hz or less**, press **FREQ CAL AUTO** (`TGA`) first. Otherwise the TG and the analyzer drift apart in frequency and the level reads low (p. 5-2).

---

## 3. Service-level adjustment (only with proper equipment)

- **Reference oscillator (10 MHz):** aging spec is 1 × 10⁻⁷ per year, so a 30-year-old unit may be several ppm off. The analyzer can't notice that by itself: its 30 MHz CAL signal and its counter both run on this crystal, so the counter always reads 30 MHz ± 1 Hz, however far off the crystal is. (An older version of this guide told you to check it that way. That was wrong.) These two ways work, both with the switch **10 MHz REF** at the back on **INT**:
  - **Count a signal that you know exactly,** for example the 10 MHz of a GPS-disciplined oscillator. Weaken it to about −20 dBm, connect it to INPUT, and put it in the center with a span of 1 kHz and an RBW of 300 Hz. After a peak search and `CN3`, the counter reads it to 1 Hz. If it reads too much, the crystal is too slow, and by the same share. 1 Hz is 0.1 ppm at 10 MHz, and only 0.001 ppm at 1 GHz: the higher the frequency, the finer.
  - **Measure the crystal itself.** In that position of the switch, the connector next to it puts out its 10 MHz, with about −5 dBm. That's for a good counter, or for a comparison with a standard.

  The other position, **EXT**, is for *using* a better reference with at least 0 dBm: then the whole analyzer follows it. Meanwhile, its own crystal isn't heated, so give it half an hour after you've switched back. Trimming it is covered in the maintenance manual.
- **Frequency-response table (in the EEPROM):** 41 frequencies × 6 attenuator sections, in units of 1/1000 dB. Measuring a new table needs a calibrated generator and a power meter. This driver deliberately can't write it. If you ever restore or edit it, the checksum at 0x1A0520 has to be rewritten too (the 16-bit sum of 0x290 words). Don't do this without the maintenance manual (`advantest_r3261_r3361_sm.pdf`, on the same i1epj site as the operating manual).
