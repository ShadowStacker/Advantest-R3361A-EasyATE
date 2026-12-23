# The ghost test

[← Back to the README](../README.md)

A strong signal can overload the analyzer. Then it shows signals that nobody sends: **ghosts**. They look just like real ones. The **ghost test** (press **G**) tells which is which in a few seconds.

![The ghost test: two strong stations at 98 and 104 MHz are real and have a green check mark. The signals at 92, 110, 196, 202 and 208 MHz are ghosts](images/ghost-test.jpg)

*A simulated analyzer with invented signals.*

Here, two strong stations at 98 and 104 MHz overload the analyzer. So it makes up signals at twice their frequencies (196 and 208 MHz), at their sum (202 MHz), and on either side of them, just as far away as they are from each other (92 and 110 MHz). The one at 92 MHz looks like any other FM station.

## Using it

1. Let the plot show the signals you wonder about.
2. Press **G**, or click **Ghost test** below the plot.
3. Read the answer. In the plot, real signals get a ✓, and ghosts are called that. Click a line in the list to see that signal.

If a transmitter is connected, keep transmitting until the test is done. Your settings stay as they are.

## How it works

The attenuator at the analyzer's input weakens everything that comes in, and the analyzer makes up for that in what it shows. So with 10 dB more of it:

| The signal | It's | because |
|---|---|---|
| stays where it is | **real** | it comes in through INPUT |
| falls, or disappears | **a ghost** | an overload makes it, and that gets weaker two or three times as fast as the signals behind it |
| rises by about 10 dB | **made by the analyzer** | it arises behind the attenuator, like the analyzer's own noise |

EasyATE measures several times in turns, with and without the additional 10 dB. So it notices signals that change by themselves, and calls them **not clear**.

**Too weak to tell** means that noise covers the signal, because the noise rises with the attenuator. Click it, and EasyATE goes ten times closer and tests again. There, less noise gets through the narrower filter.

## It's a ghost. What now?

- **Use more attenuation.** Ghosts disappear first. The button for that is in the result.
- **Keep the strong signal out.** If you need all the sensitivity, put a filter in front of INPUT, for example one that blocks FM radio.
- **Find it.** What causes the ghosts doesn't have to be in the picture. Press **F** to see everything: often it's an FM station, a cell tower, or your own transmitter.

## Good to know

- **When to expect ghosts:** when something is stronger than about −10 dBm, with the attenuator at 10 dB. By the analyzer's specs, two signals of −20 dBm make ghosts that are at least 70 dB weaker than themselves, and those get lost in the noise.
- **Harmonics of a transmitter,** at two or three times its frequency, are the classic case: does the radio send them, or does the overloaded analyzer make them up? The test works in [transmitter mode](INPUT-PROTECTION.md), too.
- **The noise** gets an answer as well. If it rises by 10 dB, it's the analyzer's own. If it hardly rises, most of it comes in through INPUT, and the [noise finder](NOISE-FINDER.md) helps to find out what makes it.
- **An amplifier in front of the analyzer** can make ghosts of its own, and so can an active antenna. For the analyzer, these are real. To test the amplifier, put an attenuator in front of *it*.
- It needs a normal span, not zero span or log span.
