# The noise finder

[← Back to the README](../README.md)

Chargers, LED lamps, screens, solar inverters: many gadgets make radio noise that covers weak signals. The **noise finder** (press **I**) finds out which ones do, how much, and where.

![The noise finder's result for a desk lamp: up to 26 dB more noise in 3 ranges, marked with stripes in the plot](images/noise-finder.jpg)

*All pictures on this page come from a simulated analyzer with invented signals.*

## Is it this gadget?

You need an antenna on INPUT, in the same room as the gadget. Don't move it between the steps.

1. **Switch the gadget on,** open the noise finder, give it a name if you like, and click **Measure with it on**. That takes about 20 seconds.
2. **Switch it off,** best by pulling its plug, because many make noise in standby as well. Measure again.
3. **Switch it on once more** and measure. Radios come and go by themselves, but what's from the gadget comes back with it.

In the plot, yellow is with the gadget on and blue with it off. Stripes show where that's clearly different. The list has one line for each of these ranges, with the bands in it. Click one to zoom in.

**What do the numbers mean?** As a rule of thumb, 6 dB more noise halves the distance from which a radio can be heard. With 20 dB more, only a tenth of it is left.

**What helps?** Move the gadget away from the antenna, clip a ferrite core onto its cable close to the gadget, or replace it. Then test it again. **Tested so far** keeps the results until you close EasyATE, so you can compare.

To look at one range only, zoom to it first and choose **What the plot shows now**. That takes 5 to 12 seconds.

## Is it something on the mains?

Often you don't know where to begin. Then click **Test for mains noise**.

Many kinds of noise go up and down with the mains voltage, mostly 120 times a second where that has 60 Hz, and 100 times where it has 50 Hz. That's typical of sparks on power lines, dimmers and simple power supplies. The analyzer can start its sweeps in step with the mains, and that way it can tell whether noise does that.

![Mains noise from 2.5 to 63 MHz, and what it looks like during two cycles of the mains](images/mains-noise.jpg)

The test looks at 16 places between 2 and 228 MHz where no signal is, and takes about 25 seconds. A yellow bar means that the noise there is in step with the mains.

### Finding the source

![The noise at 2.5 MHz, live: six humps in three cycles of the mains. The panel beside it says how strong it is now, and whether that has changed](images/mains-live.jpg)

1. **Click Watch it live.** The plot shows the noise during three cycles of the mains, as humps that stand still.
2. **Unplug one thing after the other.** When it's the right one, the humps shrink and the level falls. The analyzer's own screen shows them too, so you can also switch off the computer's screen for a moment.
3. **Nothing helps?** Switch off the breakers one by one, but not the one for the analyzer and the computer.
4. **Still there?** Then it comes from outside. A battery radio, set to AM, buzzes loudest near the source. If that's a power line, your power company can repair it. The ARRL's [power line noise FAQ](https://www.arrl.org/power-line-noise-faq) tells more about that.

> [!WARNING]
> Never open anything that runs on mains power, and stay away from power poles. A plug you can pull is all you need for this.

## Good to know

- **How sure is it?** EasyATE averages six sweeps for each part. It counts a difference from 3 dB on, and only if it's five times as big as it would be by chance.
- **It finds noise that hardly shows.** 4 dB more over a wide range is easy to miss in the live picture.
- **"More with it off"** in the result is something else that came on meanwhile, such as a radio.
- **Not everything pulses with the mains.** Many modern power supplies make steady noise. So "No mains noise" doesn't mean that nothing makes any: comparing on and off finds these, too.
- **The antenna decides.** One that's far away, or on the roof, hears less of your gadgets and more of your neighbors'.
- **Transmitter mode** has to be off, because noise needs the attenuator at 10 dB.
- Your settings come back after every measurement.

| Range | RBW | Points |
|---|---|---|
| 0–30 MHz | 10 kHz | every 43 kHz |
| 30–230 MHz | 100 kHz | every 290 kHz |
| 230–1000 MHz | 300 kHz | every 1.1 MHz |
| 1–2.6 GHz | 1 MHz | every 2.3 MHz |

*Positive peak detector, attenuator at 10 dB, reference level at −20 dBm. The highest level between two points counts, so nothing is left out.*
