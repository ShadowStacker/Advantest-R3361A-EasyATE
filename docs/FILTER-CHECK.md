# The filter check

[← Back to the README](../README.md)

What does this filter really let through? Is that old cable still good? Does the attenuator do what its label says, at every frequency? The **filter check** (press **J**) measures it, and tells you in plain words.

![A low-pass filter for 30 MHz. The panel says that it holds back 20 dB or more from 43 to 856 MHz, and that it lets signals through again from there on](images/filter-check.jpg)

*All pictures on this page come from a simulated analyzer with invented filters.*

It needs an **R3361**. These models have a tracking generator: a test signal that's always where the sweep is. The R3261 models have none.

## How to do it

![First, the cables from TG OUTPUT and INPUT are joined with a coupler. Then the filter takes the place of the coupler](images/filter-setup.svg)

1. **Take the antenna off INPUT.** Join TG OUTPUT and INPUT with all the cables and adapters that the filter needs, only without the filter. Click **Measure the cables**. That takes about 20 seconds.
2. **Put the filter in between,** give it a name if you like, and click **Measure the filter**. That takes 25 to 40 seconds.

For the next filter, only the second step is needed. **If you change a cable or an adapter, measure the cables again,** or else the difference counts as part of the filter. Do that every two hours or so as well: EasyATE reminds you.

### Which adapters?

Both sockets of the analyzer are N sockets.

| Your filter has | You need |
|---|---|
| One SMA plug and one SMA socket | Two adapters from N plug to SMA socket, and one SMA cable with plugs on both ends. In the first step, the cable alone joins them |
| Two SMA sockets | The same with two cables, and a coupler with two sockets for the first step |
| Tiny U.FL sockets, as on many demo boards | The two adapters, and two cables from SMA plug to U.FL. For the first step, use the part of the board that says *Thru*. These sockets wear out after about 30 connections |
| Two N sockets | Two N cables, and a coupler with two sockets |

*A plug has a pin in the middle, a socket has a hole. RP-SMA, as on many Wi-Fi antennas, has them the other way around: it can be screwed onto SMA, but the contacts in the middle don't fit.*

### A board to practice with

The *RF Demo Kit*, a small board that's made for the NanoVNA, has a few filters and attenuators on it, each between two U.FL sockets. Measure the cables on the section *Thru*. Then move both plugs to another one:

| Section | What to expect |
|---|---|
| **LPF 30 MHz** | A low-pass filter with only three parts. It isn't steep, and far above, it lets signals through again |
| **HPF 100 MHz** | A high-pass filter, just as simple |
| **BPF 433 MHz** | A band-pass filter, much steeper than the others |
| **BSF 6.5 MHz** | A ceramic trap from a TV set. It takes out 6.5 MHz, but it isn't made for 50 Ω, so more than 15 dB get lost next to that as well. EasyATE shows it in red, but [that's how it is](https://leap.tardate.com/equipment/nanovna/rfdemokit/) on this board |
| **Attenuators** | The same loss everywhere |

There are several versions of the board, with other numbers and other filters. Sections with only one socket are for network analyzers.

### “There's a gap”

Everything is screwed on well, but somewhere the contact in the middle doesn't touch. Then low frequencies don't arrive, and high ones only jump across. EasyATE recognizes that when it measures the cables, and says about where it is, for example right next to TG OUTPUT. Look into the plugs there:

- **Two pins or two holes?** Then an RP-SMA part has got in. Take another adapter.
- **Is one pin shorter than usual, or dark?** In cheap adapters, it can slip back or lose its contact inside. Swap both adapters and measure again: if the gap moves to the other side, it's the adapter.
- **A tiny U.FL plug** has to click. Press it straight down.
- **A cable** can be broken inside. With a multimeter, there's contact from pin to pin, but none from a pin to the metal around it.

## What it tells you

| It says | That's one that |
|---|---|
| **Low-pass filter** | lets everything up to a certain frequency through. For example, it keeps the harmonics of a shortwave transmitter off the air |
| **High-pass filter** | lets everything from a certain frequency on through. It helps against strong AM stations |
| **Band-pass filter** | lets one range through, for example the LoRa band |
| **Band-stop filter** or **notch filter** | takes one range out, for example the FM stations |
| **Attenuator** | takes off the same everywhere |
| **A cable** | takes off more, the higher the frequency is |
| **Several ranges** | splits or joins bands, for example for two radios on one antenna |
| **Everything gets through** | makes no real difference. That's right for an adapter or a very short cable |
| **Not evenly** | isn't made for 50 Ω, or has a loose plug |
| **Hardly anything gets through** | is broken, isn't screwed on well, or is made for something above 2.6 GHz |

And the numbers below, with their names in data sheets:

- **Takes off** *(insertion loss)*: how much gets lost where the filter should let everything through. Less is better. 1 dB is a fifth of the power, 3 dB is half of it.
- **Lets through** *(3 dB bandwidth)*: where it takes off no more than 3 dB more than at its best.
- **Holds back 20, 40 or 60 dB** *(rejection)*: where at most a hundredth, a ten-thousandth or a millionth of the power gets through.

**Read on after the first sentence.** The filter at the top of this page does its job up to 856 MHz. Above that, it's as if it weren't there. Many simple filters do that, and the label doesn't say so.

**Does it take off 10 dB or more, even where it should let signals through?** Most filters take off 1 to 5 dB. Check the plugs first: they have to be screwed on all the way, and in each of them, a pin has to meet a hole. If that changes nothing, put another filter in the same place. If that one is fine, the first one is broken, or it isn't made for 50 Ω. Ceramic filters from radios and TV sets need 300 Ω or more: between 50 Ω, they still work, but take off a lot.

### The plot

- **0 dB is the cables alone.** Every step to the right multiplies the frequency, as in data sheets. That way, both 1 MHz and 1 GHz are easy to see.
- **Where it's gray, the analyzer hears only its own noise.** There, the filter can hold back even more than the line shows. That's almost 80 dB down, and less below 5 MHz.
- **Edges** shows how steep the filter is. **What it takes off** has 1 dB for every line.
- Zoom, drag and set markers as always. **Back to live** ends it.

## Does it fit?

![Two filters for 915 MHz on top of each other, with their numbers side by side. No. 2 is too low: at the upper end of the LoRa band, it takes off up to 8.7 dB](images/filter-compare.jpg)

- **Use it for:** choose a band, or type a frequency. EasyATE says whether the filter fits. It also shows how much less gets through of twice and three times that frequency, where transmitters send a little as well, and of strong neighbors such as cell towers, which can disturb a receiver.
- **Compare it with:** puts a second one into the plot, in blue, and its numbers beside the first. Two filters with the same label can differ a lot. In the picture, no. 2 is a little too low: at the upper end of the LoRa band, it takes off up to 8.7 dB.

## Good to know

- **Not for amplifiers.** One could put out more than INPUT should get. EasyATE begins with a weak signal and a lot of attenuation, and stops if more comes out than goes in.
- **Never with a transmitter.** Power that goes into TG OUTPUT can destroy the generator, and at INPUT it's just as bad. Disconnect the filter from the radio first.
- **Only for 50 Ω.** Parts for TV antennas have 75 Ω. They seem to take off more than they do, and their curves get ripples.
- **Ripples** come from signals that go back and forth between the plugs. Two attenuators of 6 or 10 dB, one at each end of the filter, calm them down. Put them in before you measure the cables.
- **Keep the cables still** between the two steps, and screw the plugs on well, by hand.
- **Narrow spikes** far away from what a filter lets through are real. Many small filters (SAW) have a crystal chip inside, and it rings at a few frequencies, like a bell. At 50 dB down or more, that rarely matters.
- **Filters only a few kHz wide,** such as those with crystals, can look worse than they are: the sweep goes past them too fast.
- **A handful of the same kind?** With cheap filters, some can be duds. Measure one after the other, with the same cables: **Checked so far** lists how much each one takes off, and what's far too much is red.
- **All of them are kept** in the folder `filters`, one CSV file each, with frequency, level and noise for your spreadsheet.
- **Transmitter mode** has to be off, because this needs the attenuator at 10 dB.
- Your settings come back after every measurement.

> [!NOTE]
> The filter check is brand new. It has been tried on one real R3361A, with several cables, two band-pass filters, six sections of the demo board and an adapter that made no contact, and on a simulated one with two dozen other parts. If you use it, [tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

| Range | RBW | Points |
|---|---|---|
| 0–30 MHz | 10 kHz | every 43 kHz |
| 25–300 MHz | 30 kHz | every 390 kHz |
| 260 MHz–2.6 GHz | 100 kHz | every 3.3 MHz |

*Generator at −10 dBm, reference level at −10 dBm, attenuator at 10 dB. Every range is swept for the highest and for the lowest level between two points, and once more without the generator to see the noise. Before each range, EasyATE stops at a narrow view in the middle of it, because [the analyzer can lose its way](GPIB.md#traps) on big jumps. Then it looks closer, up to six times, with slower sweeps wherever the level changes too fast for that.*
