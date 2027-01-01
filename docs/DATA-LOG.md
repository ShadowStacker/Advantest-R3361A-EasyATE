# The data log

[← Back to the README](../README.md)

What drifts, and what happens while you're away? The **data log** notes how strong up to eight signals are, where they are and how wide, with every single sweep, for minutes or for days. One chart shows it all, and you can zoom from the whole night down to a single sweep.

![A night at 433 MHz in one chart: the level and the frequency of four signals, with two notes, and below them when they were on the air. The panel beside it has their numbers and a list of 66 events, the plot above it the analyzer's screen at 22:58:19](images/data-log.jpg)

*A night with a beacon that drifts, an old transmitter that gets weaker, a weather sensor and a garage gate. All pictures on this page come from a simulated analyzer with invented signals.*

**What it's good for:** watch how far a radio drifts until it's warm. See if a transmitter keeps its power for hours, and when it drops out. Find out what comes and goes at night, when that was, and how strong it was.

| | Keeps | A day, with Turbo |
|---|---|---|
| **Data log** | the level, frequency and width of a few signals, with every sweep | 15 to 100 MB |
| [Recording](WATERFALL.md#recording) | the whole picture, to look at anything later | 1.4 GB |
| [Band watch](BAND-WATCH.md) | the same, and it counts who's on the air in a band | 1.4 GB |

## Starting one

1. Go where your signals are. They all have to be in the picture, and none of them should run off the top of the screen.
2. Switch [Turbo](TURBO.md) on. It brings three to four times as many sweeps. And only with Turbo does anyone know if a sweep got lost.
3. Open the tab **Data log** at the top of the page, and click the signals in the plot. **Add all that stand out** takes them all at once.
4. Click **Start the log**, and let it run. **You can close the page,** but not the program, and the computer mustn't go to sleep.
5. Click **Stop the log**. It stays in the list **Your logs**, together with a report as a PDF.

![Three signals in the plot, each in a window of its own color. In the panel, they have a name, and two of them have a limit](images/data-log-form.jpg)

What you can choose:

- **±** is how far to look to both sides of a signal. If you make this window so narrow that the signal goes beyond it, the log only knows its level, not its frequency. With **Follow signals that drift**, the window goes along with it.
- **Event above** or **event below** gives a signal a limit. Whenever it's beyond that, the log notes when that was, how long, how strong and at which frequency, and keeps a picture of the screen. *Above* is for what comes and goes, such as a sensor. *Below* is for what should always be there.
- **Keep only what's near an event** makes a long log small. It has every sweep from 3 s before an event until 3 s after it, and otherwise one every 10 s.
- **Test signal:** the analyzer drifts a little, too. A look at its own test signal now and then shows how much. Each one takes 5 to 8 s, and INPUT is cut off meanwhile. If you can't do without these seconds, choose *never*.
- **Attenuator:** what you have between the radio and INPUT. It's added to all levels, so you see what the radio really sends. In [transmitter mode](INPUT-PROTECTION.md), it's already filled in. You can also change it later.

### Three to try

- **A radio that warms up:** connect it [through an attenuator](TRANSMITTER-CHECK.md#what-goes-in-between), go to its frequency with a span of 1 MHz or less, and start the log right after you've switched it on. Half an hour later, you know how far it drifts, and how long you have to wait until it's steady.
- **A LoRa node that sends for hours:** set the RBW to 300 kHz, so that a whole packet fits into the filter, and choose *event above*. Then you see when it sent, and how strong each packet was. Short packets can slip through, see [below](#what-it-cant-tell).
- **What's on at night:** put an antenna on INPUT, click a frequency where nothing is right now, and choose *event above*. A click between the signals works just as well as one on a signal.

## Reading it

![The first 45 minutes of a cheap SDR: its level goes down by 0.45 dB and its frequency by 1.5 kHz, and both are steady after about 20 minutes](images/data-log-drift.jpg)

*A cheap SDR that has just been switched on. After 19 minutes, its frequency has settled.*

- **The line is the average,** and the paler area around it goes from the lowest to the highest value. Where there's a gap, the signal wasn't there.
- **The wheel zooms, and you move by dragging.** With Shift, you zoom into the part that you drag over, and a double click shows it all again.
- **A click into the chart** puts the analyzer's screen of that moment into the plot. There's a picture every minute, and one of every event.
- **On the air** shows when a signal was there, and **Events** when it was beyond its limit.
- **Change only** lets all levels begin at 0 dB, so you can compare a strong signal with a weak one. **ppm** shows the frequencies as millionths, the way crystals are specified.
- **Small marks:** red ones are sweeps that got lost. At the bottom edge, blue triangles are looks at the test signal, and white ones are new settings.

**The panel has the numbers.** They're always about the part that's in the chart, so zoom in to learn about one hour. Click a signal to see it alone: its average, how far it has moved, how much that is per hour, and when it had settled.

![Ten seconds of the same night, with a dot for every sweep. The gate sends for 0.8 seconds, and a small window tells the levels and frequencies at 22:58:20](images/data-log-event.jpg)

*The gate opens. Each dot is one sweep.*

**Click an event** in the list, and the chart zooms in until you see its single sweeps.

**Notes** help you to remember what you've done: *Lid on*, *Window opened*. Type one while the log is running, and it gets the time at which you began to write. Later, click the moment in the chart first.

## The report

![The report on two white sheets. The first one has a table with all four signals, charts of their levels and frequencies, and when they were on the air. The second one lists the events](images/data-log-report.jpg)

When a log ends, its report is saved as a PDF next to it, in the folder `logs`. If the page is closed at that moment, that happens when you open the log later. **Report** opens a page with just the part that's in the chart, to look at or to print.

**CSV** makes a table for a spreadsheet: every sweep, one line for every second, minute or hour, or the events.

## What it can't tell

- **What's too short.** A sweep passes each frequency only once. So what's shorter than the time from one sweep to the next can slip through. The tab says how short that is at the moment.
- **The power of wide signals.** The level is the highest point in the window. If a signal is wider than the analyzer's filter (RBW), its real power is higher. How much it changes is right all the same.
- **A signal without any quiet next to it.** *There* means 13 dB above the noise around the window, and the other signals of the log don't count as noise. But something needs to be quiet: between two stations that touch, there's no telling.
- **Two in one window** count as one, the stronger one. Give each its own window, or make the windows narrower.
- **What runs off the top of the screen.** Then it says *> −20 dBm*, because it's at least that strong.
- **Whose fault it is.** If everything drifts at the same time and in the same way, it's probably the analyzer, or the cable. The looks at the test signal tell you more.

## How exact is it?

- **Levels** are right to about ±1.5 dB, and frequencies to about 1% of the span, now and then only to 2%. **What has changed** is known much better.
- **For small drifts, choose a small span.** The log can tell a tenth of a point of the sweep, and there are always 701 of them. Besides, the analyzer's own frequency is much steadier in a span of 2 MHz or less.
- **The analyzer needs to warm up as well.** Its manual says half an hour, and its data sheet counts from a full hour.
- **How steady is it when it's warm?** A log of its own test signal, over seven minutes in a span of 2 MHz: from one sweep to the next, the level changed by 0.01 dB and the frequency by 60 Hz on average, now and then by up to 540 Hz. The averages of half a minute stayed within 0.03 dB and 40 Hz.

| Span | Sweeps a second | [With Turbo](TURBO.md) | Then the next one comes after | One point | Its own frequency shakes by up to |
|---|---|---|---|---|---|
| 1 MHz | 3.5 | 9.1 | 110 ms | 1.4 kHz | 20 Hz |
| 5 MHz | 3.1 | 12.0 | 83 ms | 7 kHz | 2 kHz |
| 20 MHz | 3.9 | 13.8 | 72 ms | 29 kHz | 50 kHz |
| 100 MHz | 3.9 | 13.5 | 74 ms | 143 kHz | 50 kHz |
| 1 GHz | 4.0 | 14.2 | 70 ms | 1.4 MHz | 50 kHz |
| 2.6 GHz | 4.1 | 14.2 | 70 ms | 3.7 MHz | 50 kHz |
| 2.6 GHz, sweeps of 30 ms | 4.4 | 20.5 | 49 ms | 3.7 MHz | 50 kHz |

*The sweeps were measured on an R3361A, with sweeps of 50 ms where nothing else is said. With Turbo, every eighth one comes up to 0.1 s later than the others in spans above 2 MHz. The last column is from its data sheet.*

## Good to know

- **The settings stay** while a log is running, and so does Turbo, on or off. You can zoom in the plot, but that only enlarges the picture. Measurements such as the ghost test have to wait.
- **If someone turns a knob on the analyzer or presses PRESET,** the log goes on, and notes the new settings. **Back to the log's settings** sets it right. If the view gets much wider than it was, the log can't tell your signals from what's next to them any more. Then it writes no levels for them until you're back.
- **If the analyzer was off for a moment,** the log goes on when it's back, but without Turbo. A click on **Turbo on again** in the tab starts that.
- **The [input protection](INPUT-PROTECTION.md) keeps working.** If a signal gets too strong, it raises the attenuator, and the log notes that, too. And a transmitter needs transmitter mode, as always.
- **If the program or the computer crashes,** the file is still good. At most, the last half minute is missing.
- **Log it again** begins a new log with the same signals in the same range, for example to see if it's any different the next day.
- **Long logs are no problem.** One about a whole day, with 1.4 million sweeps, opens in less than a second.

## The file

Logs are in the folder `logs` next to the program. A log begins with a line of JSON text, padded with spaces to `head_bytes`. Then come the records, all of the same length, `record_bytes`. That's 8 bytes, and 8 more for each signal. All numbers are little-endian.

| In the first line | |
|---|---|
| `format`, `version` | `"EasyATE data log"`, 1 |
| `program`, `model` | version of EasyATE, and the analyzer |
| `head_bytes`, `record_bytes` | see above |
| `began` | time in ms since 1970 (UTC) |
| `signals` | for each one `name`, `f` and `half` in Hz (its window goes from `f − half` to `f + half`), `limit` in dBm or `null`, and `below` |
| `only_events`, `follow` | what was chosen, `true` or `false` |
| `check`, `hours` | minutes between two looks at the test signal, and when it ends by itself. 0 means never |
| `add` | what's in front of the analyzer, in dB. `limit` includes it, but the levels in the records don't |
| `settings` | the analyzer's, in Hz, s, dB and dBm |
| `total` | first and last sweep, how many there are, and how many were missed. `null` if the program didn't end in order |

| Bytes of a sweep | |
|---|---|
| 1 | how many were missed before this one. 251 means that nobody counted, for example after more than two seconds without a sweep |
| 5 | time in ms since `began` |
| 2 | noise in hundredths of a dBm, signed |
| for each signal: 2 | level in hundredths of a dBm, signed. −32768: not in the picture |
| 2 | width *w* as 2048 · log₂(*w* in Hz). 0: it's not there, only noise. 1: nobody knows how wide it is. 2: it runs off the top of the screen |
| 4 | tenths of a Hz from `f`, signed. −2147483648: nobody knows |

If the first byte is 255, the record is a text. Its length is in the next 3 bytes, and it begins after 8. It takes as many records as it needs, with zeros at the end. It's JSON again: a note, an event, a look at the test signal, new settings, or a picture of the screen. After a picture's text, there's a line feed, and then 701 levels like those above.

This Python script lists every sweep and all notes:

```python
import json, struct, sys

data = open(sys.argv[1], "rb").read()
head = json.loads(data[:data.index(b"\n")])
at, size = head["head_bytes"], head["record_bytes"]
while at + size <= len(data):
    if data[at] == 255:                                      # a text
        length = int.from_bytes(data[at + 1:at + 4], "little")
        text = json.loads(data[at + 8:at + 8 + length].split(b"\n")[0])
        if text.get("text"):
            print("# note:", text["text"])
        at += -(-(8 + length) // size) * size
        continue
    t = int.from_bytes(data[at + 1:at + 6], "little") / 1000  # seconds since the start
    line = [f"{t:.3f}"]
    for i, s in enumerate(head["signals"]):
        level, width, hz = struct.unpack_from("<hHi", data, at + 8 + 8 * i)
        if width:                                            # it was there
            line += [f"{level / 100 + head['add']:.2f} dBm"]
            if hz != -2**31:
                line += [f"{(s['f'] + hz / 10) / 1e6:.6f} MHz"]
    print(*line)
    at += size
```
