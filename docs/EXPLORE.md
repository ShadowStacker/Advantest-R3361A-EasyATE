# Explore, listen and learn

[← Back to the README](../README.md)

## Explore

Connect an antenna to INPUT, click the tab **Explore** at the top of the page (or press **E**) and pick a band: from the list, or in the [strip above the plot](#the-strip-above-the-plot). A piece of wire is enough for strong stations. AM and shortwave need a long one.

- **Yellow** is the signal now. **Blue** keeps the highest level seen, so short transmissions leave a mark. The [waterfall](WATERFALL.md) (press **W**) shows when they were.
- **Found so far** lists what stands at least 10 dB above the noise.
- **Watch this band** starts a [band watch](BAND-WATCH.md): it tells what's on the air for hours, and how busy each channel is.
- Something much wider than a channel is marked "interference?". Chargers, LED lamps and solar inverters are common causes. The [noise finder](NOISE-FINDER.md) (press **I**) tells which one it is.
- **Is it really there?** A strong station nearby can make the analyzer show signals that nobody sends. The [ghost test](GHOST-TEST.md) (press **G**) sorts them out.
- Band names and channels follow the **US band plan**. Elsewhere, the frequencies are still right but some names won't be.

### The strip above the plot

![The range from 0 to 2.6 GHz. In the strip above the plot, the mouse is at a crowded place near 146 MHz, and a list shows the seven bands there, from Aircraft to Marine](images/bands.jpg)

*This picture comes from a simulated analyzer with invented signals.*

The strip shows who uses which frequencies: 68 bands, from AM radio to 5G.

- **Rest the mouse on it** to read who's there. The plot lights up where that is.
- **Click it,** and the analyzer goes there.
- **Where many thin ones are side by side,** you get a list. Click, then choose one of them.
- **The arrows** at both ends go to the next band on that side.
- **The colors:** blue for broadcasts, green for two-way radio, orange for phones and data, gray for satellites and navigation.

The strip is there in recordings, surveys and filter checks, too. In these, and while a band watch is running, a click only enlarges the picture. **View › Band names** switches the strip off.

### How exact are the frequencies?

In Explore, the analyzer is good to about 1% of the span, and to 0.3% in the FM band, where it sweeps more slowly. That's enough to name FM channels, but not aircraft or ham channels. Those are marked **≈**. When you listen to one, or send your SDR there, EasyATE zooms in and finds the exact channel.

Elsewhere, expect up to 2% with automatic sweep time. For an exact reading, zoom in or make the sweep slower. The [survey](SURVEY.md) and the [band watch](BAND-WATCH.md) check the frequencies with the analyzer's test signal and correct them.

## Listen

The analyzer can turn AM and FM into sound at its **PHONE** jack. EasyATE parks it on one frequency (zero span), so the sound is continuous.

1. Plug headphones or a small speaker into PHONE. **Set the volume before you put headphones on.**
2. In Explore, click **Listen** next to a signal, or click anywhere on the plot.
3. ◀ ▶ step one channel. **Next found** jumps to the next signal.

Good first picks: FM radio, then Weather radio, which is on air around the clock.

The sound is mono, so stereo headphones may play on one side only. Single sideband (most HF ham voice) and digital signals won't be understandable.

**Do you have an SDR?** Then a click can [tune your SDR program](SDR.md) instead. It has the better sound, can decode digital signals, and the analyzer goes on sweeping meanwhile.

### Through your computer's speakers

Run a cable from PHONE to the computer's **line in**, then click **Play through this computer** and allow the microphone. That's what browsers call any audio input.

- "Distorted" means the input level is too high. Lower it in your computer's sound settings.
- Don't use a microphone input if you have a line input: PHONE is much louder than a microphone.
- This works only when the page is open on the computer that runs EasyATE (`localhost`). The sound isn't recorded or sent anywhere.

## Learn

| Lesson | You need | You learn |
|---|---|---|
| Find a signal | nothing | the screen, center, span, marker |
| See smaller signals | nothing | resolution bandwidth, noise, sweep time |
| Get the level right | nothing | reference level, scale, attenuator |
| Hear a real signal | antenna, headphones or speaker | putting it together, zero span |

The first three use the analyzer's built-in 30 MHz test signal. Leaving a lesson puts your settings back.

Each step can be done two ways:

- **Do it for me:** the page does it, and you watch what happens.
- **Use the analyzer's keys:** the page shows which keys to press, and notices when you've done it. Meanwhile its picture is paused, so watch the analyzer's own screen.

Explore, Listen and Learn are switched off in transmitter mode, because they lower the attenuator.

## Using the analyzer's own keys

The analyzer locks its keys while a program talks to it, and the live picture does that several times a second. To work on the front panel, click **Pause** first (or press the space bar). In a lesson, click **Use the analyzer's keys** instead. With [Turbo](TURBO.md), the keys work while the picture runs.
