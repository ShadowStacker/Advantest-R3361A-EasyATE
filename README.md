<p align="center"><img src="docs/images/banner.svg" width="100%" alt="EasyATE: new life for the Advantest R3361A spectrum analyzer"></p>

<h1 align="center">Advantest R3361A EasyATE</h1>

<p align="center"><b>Your 1990s spectrum analyzer, in the browser.</b><br>
Live picture, waterfall, radio, lessons and guided calibration, in one small program for Windows, Linux and Mac.<br>
And with <a href="#-turbo"><b>Turbo</b></a>, the analyzer sends its picture three to four times as fast as Advantest made it.<br>
No installer, no internet, no account.</p>

<p align="center">
<a href="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ShadowStacker/Advantest-R3361A-EasyATE?label=download&color=f2b84b"></a>
<a href="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/actions/workflows/build.yml"><img alt="Build" src="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/actions/workflows/build.yml/badge.svg"></a>
<a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-4fb3e6"></a>
<a href="#get-started"><img alt="Runs on Windows, Linux and Mac (untested)" src="https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux%20%7C%20Mac%20(untested)-5ccb97"></a>
<a href="#build-it-yourself"><img alt="Vibe coded in Rust" src="https://img.shields.io/badge/vibe%20coded%20in-Rust-b86d24?logo=rust"></a>
</p>

<p align="center">
<a href="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest"><b>Download</b></a> &nbsp;·&nbsp;
<a href="#-turbo"><b>⚡ Turbo</b></a> &nbsp;·&nbsp;
<a href="#get-started">Get started</a> &nbsp;·&nbsp;
<a href="#what-can-i-do-with-it">What can I do with it?</a> &nbsp;·&nbsp;
<a href="#guides">Guides</a> &nbsp;·&nbsp;
<a href="#questions-and-answers">Questions</a> &nbsp;·&nbsp;
<a href="CHANGELOG.md">Changelog</a>
</p>

<table align="center">
<tr>
<td width="50%"><a href="https://www.youtube.com/watch?v=T_iV2t1gcd4"><img src="docs/images/video.jpg" width="100%" alt="Watch the video on YouTube: EasyATE gives a 1990s analyzer new life, and Turbo makes it up to three times as fast"></a></td>
<td width="50%"><a href="https://www.youtube.com/watch?v=VEua4z-mZ-k"><img src="docs/images/video-how-it-works.jpg" width="100%" alt="Watch the video on YouTube: how a spectrum analyzer works, inside the R3361A"></a></td>
</tr>
<tr>
<td align="center" valign="top"><b><a href="https://www.youtube.com/watch?v=T_iV2t1gcd4">Watch: EasyATE and Turbo</a></b><br>What the program can do, and how Turbo works. 7&nbsp;minutes</td>
<td align="center" valign="top"><b><a href="https://www.youtube.com/watch?v=VEua4z-mZ-k">Watch: how the analyzer works</a></b><br>The R3361A taken apart in 3D, following one signal from the input to the screen. 9&nbsp;minutes</td>
</tr>
</table>

![EasyATE in 45 seconds: finding FM stations and listening to one, zooming, looking back in the waterfall, comparing two surveys, and clicking the keys of the front panel](docs/images/demo.webp)

> **New in 1.18.0:** [apps](docs/APPS.md) for the analyzer's own screen. Pick from fifteen tools and games, from a burst catcher to Asteroids. They run on the analyzer itself, with its knob and keys. And [Turbo](#-turbo) is faster once more. See [all changes](CHANGELOG.md).

## ⚡ Turbo

**Up to 20 sweeps a second instead of 4. No soldering, no new parts, nothing permanent.**

![The same half minute in two waterfalls, three times as fast as in real time. Without Turbo, 3.8 sweeps a second catch 33 of 60 short radio packets. With Turbo, 8.5 sweeps a second catch 53 of them](docs/images/turbo-race.svg)

By itself, the R3361A sends a computer about four sweeps a second, and whatever happens in between is lost. We wanted to know why, so we read its firmware. The answer: its processor isn't too slow, it's busy with the wrong things. So EasyATE lends it a program of its own. It's only 2 KB, goes over the same old GPIB cable in three seconds, and is gone when you switch it off.

![Sweeps that reach the PC each second, normal and with Turbo: full span 4.1 and 14.2, with 30 ms sweeps 4.4 and 20.5, 1 GHz 4.0 and 14.2, 100 MHz 3.9 and 13.5, 20 MHz 3.9 and 13.8, 5 MHz 3.1 and 12.0, 1 MHz 3.5 and 9.1](docs/images/turbo-speed.svg)

### How we found it

1. **It wasn't the cable.** From 9,600 to 3,000,000 baud, nothing changed. The adapter can pass on 450 kB a second, and the analyzer sent 24 kB.
2. **So we looked inside.** With memory commands that aren't in the manual, [found by macafeeje](https://www.eevblog.com/forum/testgear/previously-undocumented-gpib-readwrite-commands-for-advantest-r3361-r3261/), EasyATE copied all 512 KB of the firmware over the GPIB cable. Then we took it apart, about 2,850 routines.
3. **There it was.** For each trace, the firmware does 701 slow divisions and sends every byte the long way round. That takes 122 ms, and the analyzer doesn't sweep meanwhile.
4. **There was a way in, too.** The same commands can write to working memory, and that's where the firmware looks up which routine answers next. So it can be sent to a program of ours.
5. **We didn't dare to try that on the real one.** A program that goes astray could damage the factory's calibration. So we built a second R3361A first: a simulation that runs the real firmware, instruction by instruction.
6. **Then came the big moment.** Our first program inside the real analyzer was 14 bytes long, and all it could say was "HI". It did. A few steps later, 4 sweeps a second had become 12.

### How it works

![Half a second inside the analyzer. Normally, it doesn't sweep while it answers, and 2 sweeps reach the PC. With Turbo, it answers and draws during the next sweep, and 6 sweeps reach the PC](docs/images/turbo-inside.svg)

The sweep hardware writes its values into memory all by itself, so the processor is free while a sweep runs. The firmware uses that time only for its own screen. Turbo uses it for your computer, too: it starts the next sweep at once, and sends the last one meanwhile. So in full span, the analyzer looks at the signals for more than half of the time, instead of a fifth.

For the keys, the knob, the markers and everything else, Turbo calls Advantest's own routines. That's why the analyzer still behaves the way you know it.

The firmware, the calibration and your saved settings are never written to. EasyATE also wants a backup of the calibration first, and it checks that it knows your firmware: Turbo needs version F00 from 1994.

So far, it has run in one real analyzer, for up to 16 hours at a time. If you try it, [tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

**[The whole story](docs/TURBO.md#how-we-found-it)** · [Is it safe?](docs/TURBO.md#is-that-safe-for-the-analyzer) · [How it's tested](docs/TURBO.md#how-well-is-it-tested) · [The program, with comments](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/blob/main/helper/turbo.s)

## What can I do with it?

| You want to | EasyATE has |
|---|---|
| 📡 See what's on the air | **[Explore](docs/EXPLORE.md):** click a band in the strip above the plot, from AM radio to 5G. The analyzer sets itself up, and the page says who's there and names what it finds |
| 🎧 Hear it | **[Listen](docs/EXPLORE.md#listen):** one click, and the analyzer is a radio for FM, aircraft, weather radio and more |
| 📻 Let your SDR decode it | **[SDR partner](docs/SDR.md):** click a signal, and OnAir, SDR++ or Gqrx tunes to it while the analyzer goes on sweeping. Or let your SDR jump to whoever transmits, as a scanner that watches the whole band at once |
| 🔭 See everything at once, and what's new | **[Survey](docs/SURVEY.md):** the whole range in one picture, 250 times finer than a single sweep. Compare two of them to see what has changed |
| 💡 Find out what makes the noise | **[Noise finder](docs/NOISE-FINDER.md):** switch a gadget on and off, and see what it puts on the air. It also knows noise from the mains, and helps you to hunt it down |
| 👻 Know which signals are real | **[Ghost test](docs/GHOST-TEST.md):** strong signals can make the analyzer show others that nobody sends. One key sorts them out |
| 🌊 Catch what comes and goes | **[Waterfall](docs/WATERFALL.md):** every sweep is a line of color. Go back up to two hours, or record a whole night |
| ⚡ Miss less of it | **[Turbo](docs/TURBO.md):** three to four times as many sweeps a second, and the analyzer's own keys work while the picture runs |
| 🕒 Know who's on the air, and when | **[Band watch](docs/BAND-WATCH.md):** logs every transmission in a band for minutes or for a whole night, and shows how busy each channel is. For example, which of the 104 Meshtastic slots are in use |
| 🌙 See what drifts, and what happened at night | **[Data log](docs/DATA-LOG.md):** notes the level, frequency and width of up to eight signals with every sweep, for minutes or for days. One chart goes from the whole night down to a single sweep, with events, notes and a report as a PDF |
| 🕹️ Play on a 1994 spectrum analyzer | **[Apps](docs/APPS.md):** six tools and nine games on its own screen, with its own knob. Shoot down real signals, or list every burst of a remote control |
| 🎓 Learn how to use it | **[Four short lessons](docs/EXPLORE.md#learn)** on your own analyzer. Press its keys yourself and the lesson notices, or let the page do each step |
| 🎯 Know if it's still accurate | **[Calibration wizard](docs/CALIBRATION.md):** says what to connect, what to press and what you'll see. At the end you get a pass/fail report against the factory's limits |
| 🏭 See if it's still as good as new | **[Factory tests](docs/FACTORY-TESTS.md):** its frequencies, its filters, its noise and its false signals, each compared with the factory's limit. Eleven tests from the operating manual, in six minutes and without any other instruments. With a report on one page |
| 🩺 See a part getting worse | **[Health record](docs/HEALTH.md):** keeps what each self-calibration had to correct, and says if a part has moved too far, or if the backup battery has lost it all |
| 💾 Have a copy before a chip dies | **[Backups](docs/BACKUPS.md):** saves the factory's calibration and the firmware over the GPIB cable, without opening the case. It only reads: commands that would change the calibration are refused |
| 📶 Know what your radio really sends | **[Transmitter check](docs/TRANSMITTER-CHECK.md):** how strong it is, whether it's on frequency, how wide it gets while you talk, and what else it puts on the air. Every point passes or fails. A LoRa node on USB also shows what each of its power settings really gives. With a report as a PDF, and up to eight radios side by side |
| 🔒 Connect a transmitter without killing the input | **[Input protection](docs/INPUT-PROTECTION.md):** tells you which attenuator you need *before* you connect the radio, and watches the level afterwards |
| 🎛️ Work the analyzer from your chair | **[Front panel](docs/FRONT-PANEL.md):** its screen, live, and its keys to click. Rest the mouse on a key to see what it does |
| 📸 Show others what you see | **[Screenshots](docs/SCREENSHOT.md):** the analyzer's own screen as a picture, dot by dot. No camera, and no reflections |
| ⭐ Come back to a setup | **[Saved settings](docs/SAVED-SETTINGS.md):** everything that's set, under a name, back with one click. Or [in the analyzer's own memory](docs/FRONT-PANEL.md#save-and-recall), to take along without the computer |
| 📈 Know what a filter or a cable really does | **[Filter check](docs/FILTER-CHECK.md):** connect it between the analyzer's two sockets, and read in plain words what it lets through and what it holds back. Compare two of them, or ask if one fits your band |
| ⌨️ Do it your own way | A **[terminal](docs/GPIB.md)** that explains every command, a [command line](#command-line) for scripts, and pictures (PNG) and data (CSV) to save |

And the basics, of course: all settings in two rows above the plot, zoom with the mouse wheel, markers with a click, max hold, average, and a [keyboard shortcut](#keyboard-and-mouse) for nearly everything.

## A closer look

*The pictures with radio signals come from a simulated analyzer with invented signals. The front panel, the lesson and the calibration results are from a real R3361A.*

### See what's on the air

![The FM band: the stations have their frequencies above them, a list at the side has a Listen button for each, and the waterfall below shows the last minute](docs/images/main.jpg)

Yellow is now, blue is the highest level so far, and the waterfall shows the last minute. Click a station in the list to hear it.

![The strip of band names above the plot. The mouse is at 146 MHz, and a list tells what's there: aircraft, satellites, military, 2 m ham, business and police, marine](docs/images/bands.jpg)

What's at 146 MHz? Point at the strip above the plot, and it tells who's there. A click takes the analyzer to that band.

### Click a signal, and your SDR plays it

![The FM band again. Someone has clicked the station at 97.3 MHz, OnAir plays it, and a green line in the plot shows where the SDR is](docs/images/sdr.jpg)

The analyzer sees the whole band, but it can't decode what's sent there. An SDR can, but it has to know where. So they make a good team: click a signal, and the SDR program on your computer tunes to it, while the analyzer goes on sweeping. As a scanner, the SDR even goes to whoever transmits, all by itself.

### Everything in one sharp picture

![Top: a single sweep from 0 to 2.6 GHz. Bottom: a survey of the same, with narrow, clearly separated signals and much less noise](docs/images/survey-before-after.jpg)

At the top is what a single sweep shows, below it a survey of the same signals. EasyATE goes through the range in small pieces and joins them. A quick survey takes 3 minutes, the finest 23, with 350,000 points to zoom into.

![Two surveys compared. The list says what's new, weaker and gone](docs/images/survey-compare.jpg)

Compare two surveys, and the list says what's new, stronger, weaker or gone.

### Which gadget makes the noise?

![The noise finder after three measurements: a desk lamp makes up to 27 dB more noise in 3 ranges, marked with stripes in the plot](docs/images/noise-finder.jpg)

Switch it on, off, and on again. EasyATE measures each time, and shows what the gadget does to the bands around it. Don't know which one it is? The test for mains noise gives you a trail to follow.

### Is this signal real?

![The ghost test: two strong FM stations have a green check mark, and five other signals are marked as ghosts](docs/images/ghost-test.jpg)

Two strong FM stations overload the analyzer, and it shows five more signals that nobody sends. The ghost test measures again with 10 dB more attenuation: real signals stay where they are, and ghosts fall.

### What does this filter really do?

![The filter check of a low-pass filter for 30 MHz: it holds back 20 dB or more from 43 to 856 MHz, and lets signals through again from there on](docs/images/filter-check.jpg)

Connect the cables and click. Put the filter in between and click again. Half a minute later, you know what it is, where it begins and ends, and what its label didn't say: this one lets signals through again above 856 MHz.

### What does this radio really send?

![The transmitter check of a handheld. It doesn't pass: its 2nd harmonic is 11 dB above the limit](docs/images/transmitter-check.jpg)

This handheld is on frequency and puts out nearly the 5 W on its label. But at twice its frequency, it's 11 dB louder than the rules allow. Hold the key when the page says so, and half a minute later you know that about yours, too.

### See when signals come and go

![The waterfall from 902 to 928 MHz, with stripes, dots and dashes](docs/images/waterfall-lora.jpg)

Each line is one sweep, the newest at the top. Stripes are always on, dots are sensors and other gadgets. The bright dashes at 919 MHz spell EASYATE in Morse code, from the bottom up.

![The waterfall from 2.4 to 2.5 GHz: two Wi-Fi channels, a microwave oven, and Bluetooth all over the band](docs/images/waterfall-wifi.jpg)

Two Wi-Fi channels, a microwave oven, and Bluetooth hopping all over the place. Click anywhere in the past, and the plot shows that moment.

### Who's on the air, and when?

![A night in the LoRa band: 7 of 104 Meshtastic slots in use, with a small chart of the night for each of them](docs/images/band-watch.jpg)

A whole night in the LoRa band: 7 of the 104 Meshtastic slots were in use, the busiest one for 4% of the time. Each channel has a small chart of when it was busy, and a click shows its transmissions.

### What drifts, and what happened?

![A night at 433 MHz in one chart: the level and the frequency of four signals, with two notes, and below them when they were on the air. The panel beside it lists 66 events](docs/images/data-log.jpg)

Four signals in one night, with every single sweep. A beacon drifts until it's warm. An old transmitter gets weaker, and is off the air for seven minutes. A weather sensor sends every ten minutes, and now and then, someone opens the garage gate. Click an event, and the chart goes there.

### Is it still as good as new?

![Two reports on white sheets. On the left, 2 of 11 tests failed, and it says what helps. On the right, all 11 passed. Both have a table with each test, what was measured and the limit, six small charts, and a table with the width and the level of every filter](docs/images/factory-report.jpg)

Two invented reports of the same analyzer, before and after its repair. Its oscillator put 7 dB too much noise beside every signal, and its narrow filters read up to 0.5 dB too much. EasyATE finds that by itself, without any other instruments, and says what helps.

### The whole front panel, on your screen

![The front panel of the R3361A in the browser, with its amber screen, softkeys, knob and keys. A tooltip explains the key MKR→](docs/images/front-panel.jpg)

The picture is live, and a click on a key does the same as pressing it by hand. The softkeys and the knob work, too.

### The analyzer's own screen, as a picture

![The analyzer's own amber screen in a window of EasyATE, with two traces, a marker and a title, and buttons to save it as PNG or SVG](docs/images/screenshot.jpg)

The R3361A can send its screen to a printer from the nineties. EasyATE pretends to be that printer, and gets every dot of it. Or it plays the pen plotter, and gets a drawing that stays sharp at any size.

### For people who aren't engineers

![A lesson on resolution bandwidth. It says what has changed: the noise went from −81.6 to −92.8 dBm](docs/images/learn.jpg)

Three of the four lessons use the analyzer's own test signal, so there's nothing to connect. They measure along with you, and explain what you've just seen.

| Is this transmitter safe to connect? | Is the analyzer still accurate? |
|---|---|
| ![The transmitter dialog: a handheld with 5 W through a 30 dB attenuator is safe to connect](docs/images/transmitter.jpg) | ![The results of the calibration wizard, all checks passed](docs/images/wizard.jpg) |
| Say what your radio puts out and which attenuator you have. EasyATE works out what reaches INPUT, and says no if that's too much. | The analyzer that EasyATE was developed on read 1.5 dB too low. After its self-calibration, it was right to within 0.1 dB. |

### And for those who are: every command, explained

![The terminal, with an explanation beside each command, for example CF98.1MZ: center frequency → 98.1 MHz](docs/images/terminal.jpg)

The terminal shows what goes over the wire, in plain words. Type your own commands, with completion and history. The [GPIB notes](docs/GPIB.md) tell what it took to talk to this analyzer reliably, traps included.

## You need

- An Advantest **R3361A**. Other R3261/R3361 models use the same commands and will probably work, but haven't been tried.
- A **Prologix GPIB-USB** adapter, or an [**Agilent 82357A** or a **BEIMING S82357**](docs/GPIB.md#agilent-82357a-and-82357b). All three were tried on Linux and on Windows 10. On a Mac, only the Prologix can work.
- A computer with **Windows 10/11 or Linux**, and a browser. There's a version for the **Mac**, too, but it's untested.
- An antenna. A piece of wire does for a start, and the first three lessons don't need any.
- If you want to test radios, an [attenuator](docs/TRANSMITTER-CHECK.md#what-goes-in-between) that takes off enough and stands the power.
- If you like, an SDR with a program such as OnAir, SDR++ or Gqrx, to [play and decode](docs/SDR.md) what the analyzer finds.

![An antenna, a cable, or a radio with an attenuator goes to INPUT of the R3361A. GPIB connects the analyzer to the Prologix adapter, and USB the adapter to your computer. EasyATE runs there, in your browser](docs/images/setup.svg)

## Get started

1. **Download** the file for your system and unpack it.

   | System | File | |
   |---|---|---|
   | **Windows** 10/11 | [easyate-windows-x64.zip](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest/download/easyate-windows-x64.zip) | The program isn't signed, so SmartScreen may ask: *More info → Run anyway*. If no adapter is found, install the [FTDI VCP driver](https://ftdichip.com/drivers/vcp-drivers/) |
   | **Linux** PC | [easyate-linux-x64.tar.gz](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest/download/easyate-linux-x64.tar.gz) | Give yourself access to the adapter once: `sudo usermod -aG dialout $USER` (on Arch, `uucp` instead of `dialout`), then log out and in |
   | **Raspberry Pi** and other ARM, 64-bit | [easyate-linux-arm64.tar.gz](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest/download/easyate-linux-arm64.tar.gz) | The same as for a Linux PC |
   | **Mac,** untested | [Apple chip](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest/download/easyate-macos-arm64.tar.gz) or [Intel chip](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest/download/easyate-macos-x64.tar.gz) | The program isn't signed. If macOS blocks it, type `xattr -d com.apple.quarantine easyate` in a terminal, in its folder. Only with a Prologix |

2. **Switch the analyzer on and let it finish booting. Then plug in the adapter.** That's the safe order. If it hangs on its splash screen, its backup battery [may be empty](docs/GPIB.md#when-recall-or-save-crashes-the-analyzer).
3. **Run `easyate`** (on Linux and a Mac: `./easyate` in a terminal). It finds the adapter and opens the control page in your browser.

Tested with a real analyzer so far: **Linux and Windows 10 PCs**. Windows found the Prologix without installing anything, and the other two need [six clicks](docs/GPIB.md#on-windows). The version for the Raspberry Pi passes the automated tests but hasn't been used with an analyzer yet. **The Mac versions are untested:** they pass the same tests, but nobody has tried them on an Apple computer with an analyzer. [Reports are welcome](#you-can-help).

> [!WARNING]
> **Never connect a transmitter straight to INPUT.** More than +25 dBm (0.3 W) can destroy it, and at the default attenuator setting it should get no more than about +5 dBm. Open the tab **Transmitter check** first: it tells you what has to go in between. See also [Input protection](docs/INPUT-PROTECTION.md).

### Your first ten minutes

1. Press <kbd>L</kbd> and take the lesson **Find a signal**. It needs no antenna.
2. Connect an antenna or a piece of wire to INPUT, press <kbd>E</kbd> and choose **FM radio**. With headphones or a small speaker in the PHONE jack, click **Listen** next to a station.
3. Press <kbd>W</kbd> for the waterfall. Now try **LoRa / Meshtastic** or **Wi-Fi / Bluetooth**, and watch things come and go.
4. Press <kbd>I</kbd> and find out how much noise your desk lamp or phone charger makes.
5. Press <kbd>Y</kbd> and start a **Quick** survey. Make another one next month, and compare.
6. Before you go to bed, press <kbd>K</kbd> and click **LoRa / Meshtastic**. In the morning, you'll see who was on the air.

> [!TIP]
> While the page shows a live picture, the analyzer's own keys are locked. Press <kbd>Space</kbd> or click **Pause** to use them. With [Turbo](docs/TURBO.md), they work while the picture runs.

## Keyboard and mouse

<details>
<summary><b>The most useful ones</b> (press <kbd>?</kbd> in EasyATE for all of them)</summary>

| Key | | Key | |
|---|---|---|---|
| <kbd>Space</kbd> | live picture on or off | <kbd>E</kbd> | Explore |
| <kbd>Enter</kbd> | one sweep, then stand still | <kbd>Y</kbd> | survey |
| <kbd>F</kbd> | full span | <kbd>W</kbd> | waterfall |
| <kbd>+</kbd> <kbd>−</kbd> | zoom in, zoom out | <kbd>O</kbd> | recordings |
| <kbd>Backspace</kbd> | previous view | <kbd>V</kbd> | front panel |
| <kbd>←</kbd> <kbd>→</kbd> | move left, right | <kbd>U</kbd> | saved settings |
| <kbd>↑</kbd> <kbd>↓</kbd> | reference level | <kbd>L</kbd> | lessons |
| <kbd>P</kbd> <kbd>N</kbd> | highest peak, next peak | <kbd>T</kbd> | terminal |
| <kbd>M</kbd> | marker to center | <kbd>C</kbd> <kbd>S</kbd> | type a center frequency, a span |
| <kbd>H</kbd> <kbd>A</kbd> | max hold, average | <kbd>R</kbd> <kbd>B</kbd> | type a reference level, an RBW |
| <kbd>G</kbd> | ghost test | <kbd>I</kbd> | noise finder |
| <kbd>K</kbd> | band watch | <kbd>J</kbd> | filter check |
| <kbd>Z</kbd> | tune the SDR to the marker | | |
| <kbd>X</kbd> | start max hold and average over | <kbd>Q</kbd> | Turbo |
| <kbd>D</kbd> | screenshot of the analyzer | <kbd>?</kbd> | all the others |

| Mouse | |
|---|---|
| Wheel | zoom. On the scale at the left: reference level |
| Drag | move. With Shift: zoom into that range |
| Click | set the marker. With Shift: add another one |
| Click a band name above the plot | go to that band. Just point at it to read who's there |
| Click in the waterfall | show that moment |

</details>

## Command line

<details>
<summary><b>For scripts, and for a quick look without the browser</b></summary>

```bash
easyate                          # start the control page
easyate info                     # model and all settings
easyate peak                     # strongest signal
easyate trace out.csv --single   # one fresh sweep to a file
easyate ask "MFL?"               # any query
easyate cmd "CF100MZ"            # any command
easyate eeprom-backup cal.bin    # save the calibration EEPROM
easyate firmware-backup fw.bin   # save the firmware
easyate --data DIR               # keep your files in another folder
easyate --help                   # all options
```

The input guard belongs to the control page. Command-line commands bypass it.

</details>

## Guides

| Guide | What's in it |
|---|---|
| [Explore, listen and learn](docs/EXPLORE.md) | What to look for, how the sound works, how exact the frequencies are |
| [Your SDR as a partner](docs/SDR.md) | How to connect OnAir, SDR++ or Gqrx, send your SDR to a signal, and use it as a scanner |
| [The survey](docs/SURVEY.md) | How to make, read and compare them, and what they can't show |
| [The noise finder](docs/NOISE-FINDER.md) | How to test a gadget, and how to track down noise from the mains |
| [The ghost test](docs/GHOST-TEST.md) | How it tells real signals from made-up ones, and what helps against those |
| [The filter check](docs/FILTER-CHECK.md) | What to connect, what the words and numbers mean, and what it can't measure |
| [The transmitter check](docs/TRANSMITTER-CHECK.md) | Which attenuator you need, how to test handhelds, LoRa nodes and SDRs, what the points mean, and which rules they're compared with |
| [The waterfall and recordings](docs/WATERFALL.md) | How to read it, look back and record |
| [The band watch](docs/BAND-WATCH.md) | How to watch a band for hours, how to read the result, and what it can't tell |
| [The data log](docs/DATA-LOG.md) | How to log signals for hours, how to read the chart, how exact it is, and what's in its files |
| [Turbo](docs/TURBO.md) | What you gain, when it waits, whether it's safe for the analyzer, and how it works |
| [Apps](docs/APPS.md) | Six tools and nine games for the analyzer's own screen: how to load and start them, and what they need |
| [The front panel](docs/FRONT-PANEL.md) | What you can click, SAVE and RECALL, and what works by hand only |
| [Screenshots](docs/SCREENSHOT.md) | The analyzer's own screen as a picture, and how that works |
| [Saved settings](docs/SAVED-SETTINGS.md) | What's kept and what isn't, on the computer or in the analyzer |
| [Calibration](docs/CALIBRATION.md) | The wizard's steps by hand, with the specs behind them |
| [The factory tests](docs/FACTORY-TESTS.md) | What they test, the factory's limits, what helps if something fails, and what they can't tell |
| [The health record](docs/HEALTH.md) | What the self-calibration had to correct, part by part, and what a change can mean |
| [Backups](docs/BACKUPS.md) | What's in the chips, what a backup is good for, and what isn't in it |
| [Input protection](docs/INPUT-PROTECTION.md) | The limits, which attenuator for which radio, and what the guard can't do |
| [GPIB notes](docs/GPIB.md) | Commands, speed, trace format, traps, memory and options, what the manual leaves out, and why RECALL can crash the analyzer. Useful for your own programs, too |
| [Changelog](CHANGELOG.md) | What's new in each version |

## Questions and answers

**How fast is the live picture?**<br>
About 4 new sweeps a second, and 8 to 20 with [Turbo](docs/TURBO.md). The analyzer sets the limit: normally, it sends 24 kB/s, and the adapter could do about 450. The baud rate makes no difference. Here are the [measurements](docs/GPIB.md#how-fast-is-it).

**Does it need the internet?**<br>
No. The page comes from the program itself, and nothing is sent anywhere. Only the links to these guides lead to GitHub.

**Can it damage my analyzer?**<br>
It refuses commands that change the calibration memory. [Turbo](docs/TURBO.md#is-that-safe-for-the-analyzer) puts a small program into the analyzer's working memory, but only if you switch it on, and it's gone when the analyzer is switched off. So do the [apps](docs/APPS.md#is-that-safe-for-the-analyzer). The real danger is too much power at INPUT, and against that only an attenuator helps. EasyATE tells you which one, and warns you if a signal gets close to the limit.

**It says that no adapter was found.**<br>
On Linux it's usually the access to the port, on Windows the driver: see [Get started](#get-started). Another program that uses the adapter can be the reason, too. If you have several, `--port NAME` picks one.

**The adapter was unplugged. What now?**<br>
Plug it into the same computer again. The picture comes back by itself, and so does a data log that was running. If Windows says that it doesn't recognize the device, leave it unplugged for half a minute first.

**Do other GPIB adapters work?**<br>
The **Agilent 82357A** does, as fast as the Prologix. It needs a file, and one step in your system once: [here's how](docs/GPIB.md#agilent-82357a-and-82357b). The **BEIMING S82357**, a copy of the 82357B, works just as well and needs no file. Both were tried on Linux and on Windows 10. On a Mac, neither works yet. The 82357B itself hasn't been tried yet: [reports are welcome](#you-can-help). Any other adapter that takes the Prologix's `++` commands may work, too.

**Where are my files?**<br>
Next to the program, in the folders `recordings`, `logs`, `surveys`, `filters`, `transmitters`, `factory-tests`, `settings`, `health` and `backups`. `--data DIR` puts them somewhere else.

**Are the band names right where I live?**<br>
They follow the band plan of the US. Elsewhere the frequencies are still right, but some names won't be.

**Can others on my network open the page?**<br>
No, only your own computer can, unless you start EasyATE with `--bind`. There is no password, so don't do that on a network you don't trust.

## Roadmap

- [x] Explore, Listen and the first lessons (1.1)
- [x] Compact layout, zoom with the mouse, eight markers (1.2)
- [x] Waterfall with recording (1.3)
- [x] The front panel on your screen (1.4)
- [x] Survey and saved settings (1.5)
- [x] Noise finder and ghost test (1.6)
- [x] Band watch: who's on the air, when, and how busy each channel is (1.7)
- [x] Backup of the firmware, and SAVE and RECALL on the front panel (1.8)
- [x] Health record: what each calibration had to correct, over the years (1.9)
- [x] Turbo: every sweep in the live picture (1.10)
- [x] Screenshots of the analyzer's own screen (1.11)
- [x] Filter check: what filters, cables and attenuators do to a signal, in plain words (1.12)
- [x] SDR partner: click a signal, and your SDR program tunes to it. With a scanner that watches the whole band (1.13)
- [x] Transmitter check: power, frequency, width and harmonics of handhelds, LoRa nodes and SDRs, with limits and a report as a PDF. LoRa nodes on USB go through all of their power settings by themselves (1.14)
- [x] Data log: how levels and frequencies drift, and what happens at night, with every sweep, for minutes or for days (1.15)
- [x] Agilent 82357A and BEIMING S82357 as GPIB adapters on Linux (1.16)
- [x] Factory tests: eleven tests from the manual that need no other instruments, with a report on one page (1.17)
- [x] Apps: tools and games that run on the analyzer's own screen (1.18)
- [x] The Agilent and the BEIMING on Windows, too (1.18)
- [ ] The filter check for amplifiers
- [ ] Tuning helper for cavity filters and others with screws: turn one, and see right away whether it got better
- [ ] Antenna and SWR wizard, using the tracking generator and a return-loss bridge
- [ ] Transmitter check: operate Meshtastic nodes on USB, too
- [ ] A door for Python, LabVIEW and MATLAB: the analyzer understands SCPI over the network, like a modern one
- [ ] Limit lines, and corrections for cables, attenuators and antennas
- [ ] More lessons

## You can help

Do you have an analyzer from this family and a Prologix adapter? Then please [open an issue](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues) and say how it went, good or bad. Reports from a **Mac**, **Windows 11** or a **Raspberry Pi** and from **other R3261 and R3361 models** help most. Does the [SDR partner](docs/SDR.md) work with your **SDR++** or **Gqrx**? Only OnAir has been tried so far. Ideas are welcome, too.

## Build it yourself

With [Rust](https://rustup.rs) installed:

```bash
cargo test
cargo build --release
```

The tests run against a simulated analyzer, so you don't need the hardware.

<details>
<summary><b>What's where in the code</b></summary>

| File | |
|---|---|
| `src/prologix.rs`, `src/agilent.rs` | GPIB adapters |
| `src/r3361.rs` | Analyzer driver |
| `src/r3361/turbo.rs` | Turbo: loads its program into the analyzer, and reads the pictures |
| `helper/` | That program, for the analyzer's 68000 processor, and a small assembler for it |
| `src/apps.rs`, `src/r3361/apps.rs` | Apps: looks what's in the analyzer, loads them, and takes them out |
| `apps/` | The apps themselves, and what turns them into code for the 68000 |
| `src/calwizard.rs` | Calibration steps and limits |
| `src/health.rs` | The health record: reads and keeps the results of CAL ALL |
| `src/factory.rs` | The factory tests: measures, and compares with the limits |
| `src/explore.rs` | Explore, Listen and lesson setups |
| `src/guard.rs` | Input protection rules |
| `src/history.rs` | The waterfall's memory and recordings |
| `src/survey.rs` | The survey |
| `src/watch.rs`, `src/activity.rs` | The band watch: its setup, and how it finds and counts transmissions |
| `src/datalog.rs` | The data log: what it notes with every sweep, its file, and how the chart gets any part of it at once |
| `src/ruler.rs` | How far the analyzer's frequencies are off |
| `src/ghosts.rs` | The ghost test |
| `src/noise.rs`, `src/mains.rs` | The noise finder and its test for mains noise |
| `src/filter.rs` | The filter check: measures a part, and tells what it is |
| `src/transmitter.rs` | The transmitter check: measures a radio, from its power to its harmonics |
| `src/transmitter/series.rs` | More about a radio: every power setting, other frequencies, a minute without a break |
| `src/node.rs` | Operates a LoRa node on USB for that |
| `src/measure.rs` | What these measurements share, such as putting your settings back |
| `src/screenshot.rs` | Screenshots: turns what the analyzer would send to a printer or a plotter into a picture |
| `src/saved.rs` | Saved settings |
| `src/sdr.rs` | Tunes an SDR program on the same computer |
| `src/channels.rs` | SAVE and RECALL in the analyzer's own memory |
| `src/backup.rs` | Backups of the calibration and the firmware |
| `src/store.rs` | Folders with files that people name |
| `src/console.rs` | Traffic log for the terminal |
| `src/server.rs` | Local web server |
| `src/main.rs` | Command line and start |
| `web/` | The control page, in plain JavaScript. It's built into the program, so rebuild after changing it |
| `vendor/tiny_http/` | The web server library, with one correction that its README tells about |

</details>

## License

EasyATE is free software under the [MIT license](LICENSE): use it, change it, pass it on. The packages built into it have licenses of their own, listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

This is an independent hobby project, not affiliated with Advantest, Prologix or Agilent. Use it at your own risk.
