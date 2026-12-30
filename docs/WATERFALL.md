# The waterfall and recordings

[← Back to the README](../README.md)

The plot shows one sweep. The **waterfall** (press **W**) shows all of them, one below the other. Each sweep is a line, the newest is at the top, and the color is the level: dark is noise, bright is strong. So you see not only which signals there are, but when they come and go.

![The waterfall below the plot, from 902 to 928 MHz: stripes, dots and dashes](images/waterfall.jpg)

*A band full of short signals. The bright dashes at 919 MHz spell EASYATE in Morse code, from the bottom up. The pictures on this page come from a simulated analyzer with invented signals.*

| It looks like | It's probably |
|---|---|
| a straight stripe | a transmitter that's always on |
| dashes in one place | someone talking, or a sensor that reports now and then |
| dots all over a band | something that keeps changing its frequency, such as Bluetooth |
| a slanted line | a frequency that drifts, for example while a transmitter warms up |
| a black line across | nothing was measured: a setting was changed, or the picture was paused |

**What it can't show:** the analyzer passes every frequency three or four times a second, and only for a moment. What's on the air for less than a third of a second can slip through. With [Turbo](TURBO.md), it's three to four times as often. Slow sweeps miss even more, so keep the sweep time short when you look for short signals. A narrow span or a wide RBW helps with that.

## Looking back

Click anywhere in the waterfall. The plot then shows that moment, with a marker on the signal you clicked, and the settings show how it was measured. The analyzer goes on in the meantime.

![A moment 42 seconds ago: a line marks it in the waterfall, and the plot shows it with a marker](images/waterfall-past.jpg)

| | |
|---|---|
| Click | show that moment in the plot. Close to a short signal is close enough |
| **↑** **↓** | one sweep newer or older |
| **Space** | play from there, at 1 to 500 times the speed |
| **Esc** | back to the live picture |
| Mouse wheel, or drag up and down | scroll through time |
| Drag sideways, or Shift + drag | move or zoom, as in the plot |

- **More or less time:** the list next to the word *Waterfall* goes from 30 seconds to 12 hours. However much one line then stands for, it shows the highest level of every sweep in it. So short signals never disappear.
- **Colors:** they adjust themselves. To see weak signals better, drag the color bar to the left. The mouse wheel on it changes the contrast, and a double-click makes it automatic again.
- **Weak signals:** what's below the bottom line of the plot isn't in the waterfall either. Lower **Ref level** to see it.
- **Max hold** shows the highest of everything that's in the waterfall at the moment. With *All of it*, that's what a whole night has brought.
- **Compare then and now:** click a moment, choose **Store reference** and go back to live. The plot shows the difference.

**Who was that, and how often?** Press **K** for the [band watch](BAND-WATCH.md). It lists the transmissions in the waterfall or in a recording, and tells how busy each channel was.

The program remembers the last 30,000 sweeps: about two hours, or 40 minutes with [Turbo](TURBO.md). Closing the page doesn't matter, but closing the program does. To keep more, record.

## Recording

Click **Record** above the waterfall. Every sweep then goes into a file, about 22 MB an hour, or 60 with Turbo, until you click **Stop recording** or close the program. A red dot at the top shows that it's running.

- **You can close the page.** The program goes on by itself. Just keep the computer from going to sleep.
- **You can change the range** while recording. Every line keeps its own frequencies.
- **The analyzer's own keys stay locked,** even with the page closed. Click **Pause** to use them. The recording then waits. With Turbo, they work meanwhile, except with [settings that it waits for](TURBO.md#when-it-waits).
- **Not recorded:** zero span (which Listen uses) and calibration steps. The recording waits then, too.
- **Too late?** Under **Recordings…**, **Save the last … min** keeps what's still in memory.

**Recordings…** (press **O**) lists them all. Click one to open it: you can look around in it, play it, and save pictures and CSV files, just like in the live waterfall. The files are in the folder `recordings` next to the program. To use another one, start it with `--recordings DIR`.

If the program or the computer crashes, the file is still good. At most, the last half minute is missing.

## The file

For your own programs: a recording is a row of blocks of 1486 bytes. The first is JSON text about the rest, filled up with spaces. Every other block is one sweep. All numbers are little-endian.

If it's from a [band watch](BAND-WATCH.md), the JSON text also has a `watch` with its name, its channels (`raster`: the middle of the first one and the distance between two) and its range in Hz. The analyzer's frequencies are a little off, so the range that was `set` differs from the one that was really measured, from `start` to `stop`. The sweeps have the real one.

| Bytes | | |
|---|---|---|
| 0 | f64 | time when the sweep was read, in ms since 1970 (UTC) |
| 8, 16 | f64 | start and stop frequency in Hz |
| 24 | f64 | reference level |
| 32 | f64 | dB per division |
| 40 | f64 | divisions on the screen |
| 48, 56 | f64 | RBW and VBW in Hz |
| 64 | f64 | sweep time in seconds |
| 72 | f64 | attenuator in dB |
| 80 | u8 | unit of the reference level: its place in `units` in the first block |
| 81 | u8 | detector: its place in `detectors` |
| 82 | | 2 spare bytes |
| 84 | 701 × u16 | the points, evenly spaced from start to stop. 400 is the top line of the screen |

The level of a point is *reference level + (point − 400) × dB per division × divisions ÷ 400*. This Python script prints the strongest signal of every sweep. In full span, that's the analyzer's own spike at 0 Hz.

```python
import json, struct, sys
from datetime import datetime

data = open(sys.argv[1], "rb").read()
units = json.loads(data[:1486])["units"]
for at in range(1486, len(data) - 1485, 1486):
    t, start, stop, ref, per_div, divs, rbw, vbw, sweep, att, unit, detector, *points = \
        struct.unpack("<10d2B2x701H", data[at:at + 1486])
    best = max(range(701), key=lambda i: points[i])
    freq = start + (stop - start) * best / 700
    level = ref + (points[best] - 400) * per_div * divs / 400
    print(datetime.fromtimestamp(t / 1000), f"{freq / 1e6:.3f} MHz  {level:.1f} {units[unit]}")
```
