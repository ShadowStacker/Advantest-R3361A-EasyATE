# The factory tests

[← Back to the README](../README.md)

Does your analyzer still do what its factory promised 30 years ago? The operating manual tells how to find out, in its chapter "Performance Test". Most of that takes a bench full of other instruments. But for eleven of the tests, the analyzer has everything on board: its 30 MHz test signal, its own noise, and the line that its oscillator leaves at 0 Hz.

EasyATE runs these eleven by itself, in about six minutes. It compares the results with the factory's limits, tells you in plain words what's fine and what isn't, and puts it all on one page.

![The panel says that 2 of 11 tests failed. "Noise beside a signal" is open: what it means, what helps, and a chart with the noise above its limit. In the plot, the 30 MHz test signal stands on a broad foot of noise](images/factory-tests.jpg)

*An invented analyzer that needs a repair.*

## Using it

1. **Let the analyzer warm up** for half an hour, and then run CAL ALL, for example with the [calibration wizard](CALIBRATION.md). That's what the limits are meant for.
2. Open the tab **Factory tests**.
3. **Is nothing connected to INPUT and TG OUTPUT?** Tick that, and all eleven tests run. If you'd rather leave your antenna where it is, start without the tick: nine of them work that way, in about three minutes. You can add the other two within a day.
4. **Read the result.** Click a test to see what it means, with all of its values and a chart. If it failed, the page tells what helps.

At the end, your settings come back.

## The report

![Two reports on white sheets. On the left, 2 of 11 tests failed, and it says what helps. On the right, all 11 passed. Both have a table with each test, what was measured and the limit, six small charts, and a table with the width and the level of every filter](images/factory-report.jpg)

*Invented, too: on the left an analyzer with two faults, on the right the same one after its repair.*

EasyATE makes it by itself, as a PDF on one sheet, Letter or A4. It's in the folder `factory-tests`, next to the file with the measurements. Give the tests a name and a note, such as *before the repair*, and you can compare them with the next ones.

## What's tested

| Test | What it tells you | Limit | Manual |
|---|---|---|---|
| **Marker frequency** | How far off the frequency is that the marker reads, in three spans | ±1.05 MHz with a span of 20 MHz, ±550 kHz with 10 MHz, ±160 kHz with 2 MHz | 3.6 |
| **Frequency counter** | Whether it counts right | ±1 Hz at 30 MHz | 3.7 |
| **Drift in a minute** | How far the analyzer's oscillator wanders | 300 Hz | 3.2 |
| **Noise beside a signal** | How much noise the oscillator puts next to every signal. Beside a strong one, weak ones drown in it | −105 dBc/Hz, 20 kHz away. That's for a bandwidth of 1 Hz, compared with the signal | 3.1 |
| **Filter widths** | How wide each of the ten RBW filters really is | ±20% | 3.3 |
| **Filter levels** | Whether a signal reads the same with all of them | ±0.3 dB, compared with the one of 300 kHz | 3.10 |
| **Filter steepness** | How well a filter keeps out a strong neighbor: how much wider it is 60 dB below its top than 3 dB below it | 15 times | 3.4 |
| **Quasi-peak filters** | Whether the three filters for measuring interference are as wide as the international rules (CISPR) want them | 110 to 130 kHz, 8 to 10 kHz, 170 to 220 Hz | 3.5 |
| **Own noise** | How strong a signal has to be so that it doesn't drown, from 5 MHz to the top | from −121 dBm at the bottom to −117 dBm at 2.6 GHz, with a filter of 300 Hz | 3.8 |
| **False signals** | What the analyzer shows although nothing comes in | −100 dBm, from 500 kHz up | 3.9 |
| **Generator leakage** | How much of the tracking generator's signal the analyzer sees without a cable. The [filter check](FILTER-CHECK.md) can't look any deeper than that | −110 dBm, and −100 dBm above 3 GHz | 4.15 |

An R3261 has no tracking generator, so there are ten for it.

## Why an antenna can stay on for nine of them

While the test signal is on, a relay in the analyzer disconnects INPUT. Nothing gets in from there, and nothing there can do any harm, not even while the attenuator is at 0 dB for some of the tests.

For the last two, the test signal has to be off. So nothing may be connected then. EasyATE looks first, with the attenuator still at 10 dB or more, and stops if something stronger than −60 dBm comes in.

## Lines from outside

An open socket is a small antenna. So even with nothing connected, there can be lines that don't come from the analyzer at all. EasyATE takes a closer look at everything that gets near the limit, and tells them apart:

- **With 10 dB more attenuation,** the analyzer turns everything up by as much. So its own lines get 10 dB stronger, and those from outside stay where they are. It's the same trick as in the [ghost test](GHOST-TEST.md).
- **A line that's wide, or comes and goes,** would drown in the noise that rises along with that. For these, EasyATE switches the test signal on instead. That disconnects INPUT, and if the line is gone, it came from outside.

Only the analyzer's own lines count. The page lists the others, too, and says where they come from. Sometimes it can't tell, for example because a line changes by itself. Then repeat the tests with a 50 Ω terminator on INPUT: what's gone then came from outside.

## If something fails

First of all: was the analyzer warm, and were its corrections on (CAL CORR and FREQ CORR)? If not, the report says so. Put that right, and repeat the tests.

| It failed | What helps |
|---|---|
| **Marker frequency, filter levels** | Run CAL ALL. It corrects exactly this |
| **Drift in a minute** | An hour of warm-up, and no draft |
| **Noise beside a signal** | Move away what shakes or hums, like a fan or a power supply. If it stays, an oscillator or its supply needs a repair. In an analyzer of this age, dried-out capacitors are the first suspects |
| **Filter widths, steepness, quasi-peak** | These filters age slowly. They can be adjusted inside the analyzer, which takes its service manual |
| **Own noise,** at all frequencies | The input has lost strength, often because of [too strong a signal](INPUT-PROTECTION.md). CAL ALL makes up for that in the levels, but not in the noise |
| **False signals** of its own | Look for a loose cable or cover inside |
| **Generator leakage** | Tight connectors, and all screws of the covers in |
| **Frequency counter** | Only a repair, if it fails again |

## What they can't tell

The analyzer tests itself here. There are two things that it can't notice:

- **Its test signal is off.** All levels are compared with that signal. Only a generator or a power meter that you trust can tell.
- **Its crystal is off.** The test signal and the counter both run on it, so they always agree. Here's [how to check it](CALIBRATION.md#3-service-level-adjustment-only-with-proper-equipment).

The manual has more tests, and for these, the factory used other instruments:

- levels at other frequencies and other reference levels, on the logarithmic and the linear scale, and with every step of the attenuator
- frequencies away from 30 MHz, and the span
- how the analyzer copes with strong signals
- sweep times
- the tracking generator's level, its flatness, and what else it sends

A part of that is in the [calibration wizard](CALIBRATION.md): with a cable from TG OUTPUT to INPUT, it checks the generator's level and the flatness up to 2.6 GHz. And CAL ALL measures the attenuator, the scales and the reference levels, and corrects them. How much it had to correct is in the [health record](HEALTH.md).
