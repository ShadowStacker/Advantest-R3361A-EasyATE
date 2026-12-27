# The survey

[← Back to the README](../README.md)

A sweep has 701 points. Over the full 2.6 GHz they are almost 4 MHz apart, so a whole band shrinks to a few of them, and weak signals disappear in the noise of the wide filter. The **survey** (press **Y**) goes through the same range in small pieces and joins them into one picture with up to 350,000 points. You can zoom in anywhere, see which bands are in use, and compare two surveys to find what's new.

![A single sweep over everything, and a survey of the same](images/survey-before-after.jpg)

*Top: one sweep over 2.6 GHz. Bottom: a survey of the same. All pictures on this page come from a simulated analyzer with invented signals.*

## Making one

1. Connect an antenna to INPUT.
2. Open the tab **Survey** at the top of the page, or press **Y**.
3. Choose the range and the detail, and click **Start**.

| Detail | Points | Noise | Time for everything |
|---|---|---|---|
| **Quick** | every 30 kHz | −90 dBm | 3 minutes |
| **Normal** | every 15 kHz | −92 dBm | 7 minutes |
| **Fine** | every 7.5 kHz | −95 dBm | 23 minutes |

*Measured on an R3361A. The noise is the middle of it, with the positive peak detector.*

To survey only a part, zoom to it in the live picture first and choose **What the plot shows now**.

- **The picture grows while you wait,** and you can already zoom in. The live picture comes back at the end.
- **You can close the page.** The program goes on by itself, and the survey is there when you open the page again.
- **Stop and keep what's done** saves the part that's finished. Closing the program with Ctrl+C does the same.
- **The analyzer gets its settings back** at the end, all of them. If that goes wrong, for example because it was switched off, use *Save/Recall → Back to the settings before*.
- **A waterfall recording** has a gap for that time.

## Looking at it

A survey opens like a moment from the waterfall: you can move and zoom with the mouse, set markers, and save pictures and CSV files. **Backspace** goes back one view, **Esc** back to the live picture.

![The FM band in a survey of everything](images/survey-zoom.jpg)

- **The shading:** where there are more points than pixels, the line shows the highest of them, and the shading reaches down to the lowest. So noise is a shaded band, while a wide signal, such as TV, is dark below: all of its points are high. Zoom in, and the shading disappears.
- **In use** lists every band with a signal at least 10 dB above the noise, how much of the band is in use, and the highest level. Click a band to zoom to it.
- **Nothing but noise, though more of it than elsewhere:** often electronics nearby, such as chargers, LED lamps and computers. The [noise finder](NOISE-FINDER.md) tells which one it is.
- **Other** is what lies between the named bands.
- **Look here live** sets the analyzer to what the plot shows.

Names follow the **band plan of the US and the Americas**. Elsewhere, the frequencies are still right but some names won't be.

## What's new?

Open a survey and choose another one next to **Compare**. The newer one is yellow, the older one blue, and the list says what is **New**, **Stronger**, **Weaker** or **Gone** by 10 dB or more. Click an entry to see it.

![Two surveys compared: the list says what's new, stronger and gone](images/survey-compare.jpg)

This works between different ranges and details, too. Two of the same kind compare best.

**Good uses:** make one a month and see what has changed around you. Or compare two antennas. To see what a charger or an LED lamp puts on the air, the [noise finder](NOISE-FINDER.md) is faster, and it finds noise that's only a few dB stronger.

## What it can't show

**A survey sees every frequency for a moment only,** in *Normal* for less than a thousandth of a second. It finds what's always on: radio and TV stations, cell towers, beacons, interference. Things that transmit now and then, like handhelds, garage remotes, Wi-Fi, Bluetooth and LoRa, are there only by chance. So something **new** may only have been silent before, and something **gone** may only be pausing. To be sure, make another one, or let the [band watch](BAND-WATCH.md) look at the place for a while.

Also good to know:

- **Levels:** the filter is 3 to 30 kHz wide. Wide signals, such as TV and cell towers, have their power spread over megahertz, so they read much lower than their total power. FM stations vary by a few dB from one survey to the next.
- **Frequencies:** at the start, EasyATE measures its own 30 MHz test signal at several places on the screen, and corrects the frequencies with that. In *Normal*, they're then right to about 20 kHz. In bands with fixed channels, such as FM radio, the labels show the nearest channel.
- **Surveys from before version 1.14** can have parts in them that are 1 to 7 MHz too far to the right ([why](GPIB.md#traps)). So don't compare them with newer ones. Their page says which version made them.
- **The spike at 0 Hz** is the analyzer's own.
- **Ghosts:** strong signals can make the analyzer show others that nobody sends. Zoom in on them and press **G**: the [ghost test](GHOST-TEST.md) tells.
- **Strong signals:** a survey needs the attenuator at 10 dB. What runs off the top is measured again with more attenuation. If something comes close to what the input can take, the survey stops and the attenuator goes to 50 dB. In [transmitter mode](INPUT-PROTECTION.md), there's no survey at all.

## The file

Surveys are in the folder `surveys` next to the program. *Normal* takes 350 kB for everything. The first line is JSON text, the rest are the levels, one 16-bit number for every point, little-endian, in hundredths of a dBm.

| In the first line | |
|---|---|
| `format`, `version` | `"EasyATE survey"`, 1 |
| `program`, `model` | version of EasyATE, and the analyzer |
| `began`, `ended` | time in ms since 1970 (UTC) |
| `detail`, `whole` | `quick`, `normal` or `fine`, and `false` if it was stopped early |
| `start`, `stop`, `step` | frequency of the first and last point, and from one to the next, in Hz |
| `points` | how many there are |
| `unit`, `per_db` | always `"dBm"` and 100 |
| `rbw`, `vbw`, `sweep` | in Hz, and seconds for one piece |
| `ref`, `att`, `detector` | reference level in dBm, attenuator in dB, positive peak |
| `ruler` | how the frequencies were corrected: stretch and shift of a piece. `null` if the test signal wasn't found |
| `uncal` | only there if the analyzer reported UNCAL: the levels may be too low |

A level of −32768 means that the point wasn't measured. This Python script lists everything above −60 dBm:

```python
import json, struct, sys

head, levels = open(sys.argv[1], "rb").read().split(b"\n", 1)
s = json.loads(head)
for i, level in enumerate(struct.unpack(f"<{s['points']}h", levels)):
    if level > -6000:
        print(f"{(s['start'] + i * s['step']) / 1e6:.3f} MHz  {level / 100:.1f} dBm")
```
