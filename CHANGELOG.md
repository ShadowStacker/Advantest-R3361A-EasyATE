# Changelog

## 1.18.0

- **Apps for the analyzer's own screen:** six tools and nine games that run on the analyzer itself, with its knob and keys, also without a computer. Among them are a burst catcher that lists every transmission, a hopping watch over four bands, a tuning helper with huge digits, Asteroids, Snake, and invaders made of real signals. The new tab **Apps** is a menu of all fifteen, each with a picture, a description and instructions. Tick the ones that you want, and only these are loaded: a few take half a minute, all of them a minute and a half. More in the [guide](docs/APPS.md)
- **Turbo is faster once more:** 14 sweeps a second in full span instead of 12, twice as many as before at 5 MHz, and up to 20 with sweeps of 30 ms. It lets the analyzer wait only as long as it has to. [How that works](docs/TURBO.md#for-programmers)
- **The Agilent 82357A, 82357B and the BEIMING S82357 on Windows,** without any other GPIB software. You choose Windows' own driver for them once, see the [guide](docs/GPIB.md#on-windows). The 82357A and the BEIMING were tried on Windows 10, and with Turbo they're as fast as on Linux. The 82357B itself hasn't been tried yet
- **Mac downloads are back,** for Apple and for Intel chips. **They're untested:** they pass the automated tests, but nobody has tried them on an Apple computer with an analyzer yet. They only work with a Prologix adapter. If you try one, please [tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues)

Fixed:

- With a BEIMING adapter, the live picture didn't come back after the analyzer had been switched off and on while EasyATE was running. Now it does by itself
- **The data log left out some missed sweeps.** If the computer was held up for a moment, the log paused for 1.3 s, and nobody counted what went by meanwhile. Now it's among the missed ones
- The page said that EasyATE isn't running when the browser had lost a single question, for example because the Wi-Fi started anew. Now it asks once more
- The program tells its version first, also when it can't start, and the folder in the download has it in its name

## 1.17.0

- **Factory tests:** does your analyzer still do what its factory promised 30 years ago? EasyATE runs eleven tests from the operating manual, all that need no other instruments, in about six minutes. They cover its frequencies, the noise beside a signal, every filter, its own noise, false signals, and what leaks from the tracking generator, each with the factory's limit. In plain words, you read what a test means, and what helps if it fails. More in the [guide](docs/FACTORY-TESTS.md)
- **A report as a PDF,** made by itself, all on one page. So you can compare before and after a repair, or this year and next year
- **An antenna can stay on** for nine of the eleven, because the analyzer disconnects INPUT during these. You can add the other two later

Fixed:

- **The calibration guide told you to check the analyzer's 10 MHz crystal in a way that can't work:** by counting its own test signal. Both run on that crystal, so they always agree. Now the guide has [two ways that do work](docs/CALIBRATION.md#3-service-level-adjustment-only-with-proper-equipment)
- After a filter for quasi-peak, the RBW didn't become automatic any more, neither with a click on *auto* nor with saved settings. The analyzer said that it was, but it stayed at that filter's width
- With a BEIMING adapter, EasyATE often didn't start again after it had been ended by force, for example by a crash. It said that the analyzer takes no commands, or that the adapter is gone. Now it starts, at the latest after four seconds

## 1.16.0

- **Two more adapters,** on Linux and without any other GPIB software: the **Agilent 82357A** and the **BEIMING S82357**, a copy of the 82357B. Both are just as fast as the Prologix. The first needs a file, and both a line in the terminal once, see the [guide](docs/GPIB.md#agilent-82357a-and-82357b). The 82357B itself is built in, but hasn't been tried yet
- **If several adapters are plugged in,** EasyATE takes the one with the analyzer. `--port` can also name an Agilent, by its USB place

## 1.15.0

- **Data log:** what drifts, and what happens while you're away? Click up to eight signals in the plot, and EasyATE notes how strong each one is, where it is and how wide, with every sweep, for minutes or for days. One chart shows it all, and you can zoom from the whole night down to a single sweep. More in the [guide](docs/DATA-LOG.md)
- **Events:** give a signal a limit, and the log notes whenever it's above or below that: when, how long, how strong and at which frequency, with a picture of the screen. If only these matter to you, the rest can be left out of the file
- **Is it the radio that drifts, or the analyzer?** Now and then, the log looks at the analyzer's own test signal, and tells you how much that has changed
- **Numbers for any part of it:** average, lowest and highest, how much has changed and how fast, and when a radio that warms up was steady
- **With [Turbo](docs/TURBO.md), it knows if a sweep got lost,** and the chart shows where
- **Notes** about what you've done and when, such as *Lid on* or *Window opened*
- **A report as a PDF,** made by itself when a log ends. And tables (CSV) for a spreadsheet

Fixed:

- With Turbo on, the PRESET key could leave an analyzer that didn't hear the computer any more, until it was switched off and on. So the input protection couldn't put the attenuator back up, either. We found that in the simulation. Now the attenuator is back after two seconds, and the live picture after five, with Turbo
- If Turbo ended by itself during a band watch, there was no way to switch it on again without stopping the watch
- With Turbo on, someone could bump the analyzer's knob and turn it right back without EasyATE noticing. Then up to three sweeps with the signals a little beside their place counted as good ones, for example in *Max hold* or in a recording
- Without Turbo, recordings and band watches could leave out sweeps while a steady signal was the only thing above the bottom of the screen. Two sweeps look exactly the same then, and the second one was taken for the first
- While the computer's disk was busy, for example with a backup, a recording or a band watch could miss sweeps. Now they wait in memory until the disk has time
- After the input protection had raised the attenuator, the page showed the old one for up to 4 seconds, and for up to 20 during a band watch
- If you had moved a panel into its own window, what you were typing there could be overwritten
- **An unplugged adapter comes back by itself** when you plug it in again. Before, EasyATE had to be started anew. Meanwhile, the page says so, and the last picture is dimmed. Before, it looked as if the picture and the input protection were still running
- On Windows, the live picture without Turbo came only two thirds as often as on Linux, because the adapter holds short answers back. Now it's as fast, without any setting in Windows. And a backup of the calibration takes half a minute instead of two and a half
- If the analyzer shows UNCAL, the plot now does so, too: the sweep is too fast for the filters, and signals look weaker than they are. One click puts that right
- The menu *Help* was cut off in narrow windows
- If something goes wrong again and again, the program's window tells it once, with the time, and not a hundred times

This is the first version that was tried with a real analyzer on Windows.

## 1.14.0

- **Transmitter check:** what does your handheld, your LoRa node or your SDR really send? Connect it through an attenuator, and send when the page says so. Half a minute later, you know how strong it is, whether it's on frequency, how wide it is, and what it sends at multiples of its frequency and elsewhere. Every point passes or fails, in plain words. More in the [guide](docs/TRANSMITTER-CHECK.md)
- **It knows some rules:** those for ham radio, for LoRa nodes without a license, for GMRS and business radio in the US, and for radios without a license in Europe. Or set a limit of your own
- **A LoRa node on USB goes through a whole series by itself:** every setting of its power, eleven frequencies across the band, and a minute without a break. After three minutes, you see from which setting on more doesn't help. It starts with the lowest power, and stops there if that's stronger than it should be. And with a 2 W node, it never goes above the setting that its amplifier can take. It works with MeshCore's companion firmware for USB, and the node gets its own settings back. More in the [guide](docs/TRANSMITTER-CHECK.md#a-whole-series)
- **The same for radios with a key:** type in what it can be set to, for example *low, mid, high* or the gains of an SDR, and the page tells you when to send
- **A report as a PDF,** made by itself after every check and every series, and kept next to the measurement. You can also look at it, print it, or save it as a web page
- **How wide does it get while you talk?** Too loud, and a radio disturbs the channels next to it. Hold the key, talk for 20 seconds, and see
- **Compare two:** with and without a filter, or this year and next year. Or up to eight on a page of their own, with all their numbers and curves
- **Not sure yet?** *Try it* checks the analyzer's own test signal, without a radio. And through the air, from antenna to antenna, you can at least learn the frequency and the width
- *Set up the analyzer* in transmitter mode now also puts filters, detector, trigger and offsets back to normal. Before, odd ones from earlier stayed
- The exact look before a signal goes to the SDR takes half a second less

Fixed:

- **Surveys could show parts of the range 1 to 7 MHz too far to the right.** Here and there, that happened with every detail, and most often with *Fine*. The reason: when the analyzer goes to another frequency, its oscillator [can lock in the wrong place](docs/GPIB.md#traps), and it doesn't notice. Now EasyATE stops at a narrow view on the way to each part. So a survey takes longer: 3 minutes instead of 1½ for a quick one. Repeat the ones that matter to you, above all before you compare them. The page of an older survey reminds you of that
- For the same reason, the filter check could take a filter for an amplifier after a close look at a signal far away, or show its curve at the wrong frequencies. The noise finder and the test for mains noise now take the same precaution
- Once in a while, the analyzer's sweep can stand still after a change of the view, and that would have ended a whole survey or check. Now EasyATE [gets it going again](docs/GPIB.md#traps)
- The input protection says that you should stop transmitting, if a signal runs off the top of the screen while the top is at +20 dBm or higher. Before, it did nothing if the attenuator was already at 30 dB
- The waterfall stayed black if you opened it in a narrow view next to 0 Hz, with a wide RBW
- When a check was done, "A measurement is running" stayed on top of the result for another 2 or 3 seconds

## 1.13.1

Fixed:

- After opening a band in Explore, *Previous found* and *Next found* stayed gray for the SDR, until you clicked a signal

## 1.13.0

- **Your SDR as a partner:** click a signal in Explore, and an SDR program on the same computer tunes to it, to play or decode it. The analyzer goes on sweeping meanwhile. It's made for OnAir, SDR++ and Gqrx, and has been tried with OnAir and a PlutoSDR so far. A green line in the plot shows where the SDR is, also when you tune it by hand. More in the [guide](docs/SDR.md)
- **It finds the exact channel:** in a wide view, the analyzer's frequencies are a little off. So it zooms in for a few seconds and corrects the SDR
- **Scanner:** during a [band watch](docs/BAND-WATCH.md), the SDR can go to whoever transmits. The analyzer watches all channels together, and doesn't step through them like an ordinary scanner
- **LoRa packets:** pick a slot in the band watch and click **▶ SDR**, and OnAir decodes the Meshtastic packets there. [How to set it up](docs/SDR.md#read-the-lora-packets)
- **Markers:** *To SDR* (or **Z**) tunes the SDR to the marker, and *From SDR* puts the marker where the SDR is
- **The strip above the plot** now tells who's there when you point at it, and a click sets the analyzer to that band. Where many thin ones are side by side, you get a list to choose from. Arrows at both ends go to the next band. It knows 68 bands now, and has a color for each kind of use. More in the [guide](docs/EXPLORE.md#the-strip-above-the-plot)
- Explore's list has all of these bands as well, and offers a band watch for the ones with voice radio
- In Explore, a click with Shift only sets a marker

Fixed:

- Listening on the ham bands could miss a signal: the analyzer looked for it too close to where the wide view had shown it. Now it looks as far as the scale can be off, and it's done sooner with a steady signal
- Explore gave the middle of a TV station or of another wide signal to the last kilohertz. Now it's a round number, because nobody can know it better than that

## 1.12.0

- **Filter check** (press **J**): what does this filter, cable or attenuator really do to a signal? Connect TG OUTPUT to INPUT and click. Put the part in between and click again. Half a minute later, EasyATE says in plain words what it is, what it lets through and what it holds back, all the way from 0.3 MHz to 2.6 GHz. It also tells what's easily missed: many simple filters let signals through again far above, and some cheap ones are duds. More in the [guide](docs/FILTER-CHECK.md)
- **Does it fit?** Choose what you need a filter for, such as LoRa. EasyATE says how much it takes off there, and how much less gets through of harmonics and of strong neighbors
- **Compare two filters:** both curves on top of each other, and their numbers side by side
- **It finds loose contacts:** a plug can be screwed on well and still not touch in the middle, for example RP-SMA on SMA. EasyATE recognizes that when it measures the cables, and says about where it is, such as "right next to TG OUTPUT"
- Markers that are close together no longer cover each other's numbers
- The [GPIB notes](docs/GPIB.md) tell how the attenuator limits the reference level

Fixed:

- Saved settings with a high reference level came back with a lower one if the attenuator had been set to a low value by hand. The analyzer cuts the level then, without saying so. Now EasyATE sets the attenuator first

## 1.11.0

- **Screenshots of the analyzer's own screen:** click *Screenshot* at the top right, or press **D**. You get an exact copy of every dot in 15 seconds, or a drawing that stays sharp at any size in 4. Save it as PNG or SVG, in the screen's colors or black on white. The analyzer thinks that it's talking to a printer from the nineties: the commands for that aren't in its manual. More in the [guide](docs/SCREENSHOT.md)
- **PLOT works on the front panel:** SHIFT and PLOT makes such a drawing
- The [GPIB notes](docs/GPIB.md#the-screen-as-a-picture) tell how to get that picture in your own programs

Fixed:

- If EasyATE was ended by force while the analyzer was sending something, the next start could say that there's no Prologix adapter. Now it waits until the rest has come

## 1.10.0

**⚡ Turbo: up to 16 sweeps a second instead of 4.** The R3361A's processor isn't too slow, it's busy with the wrong things. We found that out by reading its firmware. Now EasyATE lends the analyzer a program of its own, 1.7 KB small, over the GPIB cable. [How we found it, and how it works](docs/TURBO.md#how-we-found-it)

- **Every sweep arrives on the page.** That's two to three times as many as before: 11.7 a second in full span instead of 4.1, and 15.5 instead of 4.4 with a sweep time of 30 ms. So short signals show up more often in the waterfall and the band watch
- **The analyzer's own keys and knob work** while the picture runs, and the levels come in finer steps
- **Nothing stays in the analyzer.** The program goes into working memory that the analyzer doesn't use, after EasyATE has checked that it knows this firmware and that the memory is free. The firmware, the calibration and your saved settings aren't touched
- **To switch it on,** click Turbo at the top right, or press **Q**. It needs firmware F00 from 1994. More in the [guide](docs/TURBO.md)

Also new:

- **Tabs at the top:** Explore, Survey, Band watch and the other tools have moved from the right edge of the window to a row below the menus, and their names no longer stand sideways
- The waterfall keeps the last 30,000 sweeps instead of 10,000. That's about two hours, or 40 minutes with Turbo
- The terminal says so if the analyzer doesn't know a question. Before, it showed the answer to the last one, because that's what the analyzer sends then

Fixed:

- The frequency and level under the mouse were cut off when a panel was open beside the plot

## 1.9.0

- **Health record:** *Calibrate → Health record…* shows what the analyzer's self-calibration had to correct, every time it ran, and how that changes over the years. CAL ALL corrects a worn part so well that nobody notices it. Now you do. EasyATE reads the results from the analyzer's memory after each CAL ALL, also after one that you've started on the analyzer itself. Write notes, compare any two, save them all as a table. More in the [guide](docs/HEALTH.md)
- The status line says **Not calibrated** if the analyzer has no calibration results, for example because its backup battery is empty
- The [GPIB notes](docs/GPIB.md#the-results-of-cal-all) tell where the results of CAL ALL are in the analyzer's memory

## 1.8.0

- **SAVE and RECALL on the front panel:** the ten channels in the analyzer's own memory, with their titles, their main settings and WRITE PROTECT. Prepare your setups on the computer, and use them without it. EasyATE looks at that memory first and sends nothing if the analyzer would crash. More in the [guide](docs/FRONT-PANEL.md#save-and-recall)
- **Backup of the firmware:** *Calibrate → Back up calibration and firmware…* now copies the program that runs the analyzer, too. Both chips are only read, over the GPIB cable, and everything is read twice and compared. The firmware takes about 18 minutes. Meanwhile the live picture goes on, and you can close the window. `easyate firmware-backup FILE` does it from the command line
- **Why RECALL and SAVE can crash the analyzer,** how to check whether yours does that, and how to put it right: it's all in the [GPIB notes](docs/GPIB.md#when-recall-or-save-crashes-the-analyzer). The analyzer's own keys show the same list, so check that before you use them. The advice in 1.4.0 left that out. On the development unit, both have worked since its memory was cleared
- The GPIB notes also tell what's where in the analyzer's memory, how to save and recall over the cable, and which commands and menus the manual leaves out
- The report of a calibration backup names more options

Fixed:

- Questions such as the one before PRESET come in a box of EasyATE's own. Browsers that show none, for example those inside other programs, took them for cancelled: PRESET, LABEL, deleting and replacing files, ending transmitter mode and turning off the input protection did nothing there. The live picture goes on meanwhile, too
- That report took the word for the RECALL mode for the printer option
- `RC?`, `RF` and `RN` open the same list as `RC`, but the terminal still sent them. It refuses them now, and so it does with `FCS`, which writes to the calibration memory
- The terminal shows the answer when you read the analyzer's memory with `$RM…`. Before, it sent the line and didn't wait. And `VER?` is the model as a number, not the version of the firmware

## 1.7.0

- **Band watch** (press **K**): who's on the air, and when? It looks at one of 12 bands again and again, for minutes or for a whole night, and shows how busy each channel was, with a list of all transmissions. For example, it tells which of the 104 Meshtastic slots are in use. The page can be closed meanwhile
- It can also count what the waterfall has in memory, and any recording

Fixed:

- Now and then the page stopped halfway while loading, until it was loaded again
- If you had zoomed into a moment of the past, **Peak** and **Next peak** could jump to signals outside the picture

## 1.6.0

- **Ghost test** (press **G**): which signals are real, and which does the analyzer make up because something strong overloads it? It measures with and without 10 dB more attenuation, and marks each signal in the plot. That takes a few seconds
- **Noise finder** (press **I**): which gadget makes the radio noise? It measures with the gadget on, off and on again, and shows where that makes a difference, and how much
- **Mains test,** in the noise finder: does the noise come from something that runs on mains power? If so, you can watch it live while you unplug one thing after the other
- Names over the peaks make room for markers

Fixed:

- **False alarm of the input protection:** with a wide span and a narrow RBW that was set by hand, for example 0 to 500 MHz and 300 kHz, the analyzer's own spike at 0 Hz could pass for a signal that's far too strong

## 1.5.0

- **Survey** (press **Y**): goes through everything from 0 to 2.6 GHz, or a part of it, in small pieces and joins them into one sharp picture. A single sweep has a point every 3.7 MHz, a survey every 7.5 to 30 kHz. That takes 1½ to 16 minutes. It names the bands, shows which are in use, and compares two surveys: what's new, stronger, weaker or gone
- **Saved settings** (press **U**, or the new menu *Save/Recall*): keep all of the analyzer's settings under a name and set them again with one click. RECALL and SAVE on the front panel open them, too
- `--data DIR` puts all your data in another folder
- **MIT license:** EasyATE is now free software. Use it, change it, pass it on. The licenses of the packages built into it are in `THIRD-PARTY-LICENSES.txt`

Fixed:

- With another unit than dBm on the screen, for example dBµV, a lot went wrong: Explore, Listen, transmitter mode, the calibration steps and the tracking generator's level. Now they switch to dBm first where they need it
- A single sweep could still have a few points of the sweep before
- Listening and the calibration steps left a marker behind on the analyzer's screen
- Zooming while Explore was still tuning in to a station left the station, and the page didn't notice

## 1.4.0

- **Front panel** (press **V**): the analyzer's front on your screen, with its picture live and its keys, softkeys and knob to click. Rest the mouse on a key to see what it does. It can move to a window of its own. RECALL, SAVE, USER and a few others work with the analyzer's own keys only
- The terminal explains all of the front panel's codes
- You can switch the analyzer off and on while EasyATE runs. Before, everything was very slow afterwards

Fixed:

- `RC` (RECALL) made the analyzer hang until it was switched off and on. The terminal refuses it now, and `SHRC` (SAVE), which opens the same list. Use the analyzer's own keys for both
- If the analyzer takes no commands, the page says what to do, and carries on by itself afterwards. Before, the program had to be started again
- When EasyATE itself was closed, the page showed only a technical message from the browser. Now it says so
- Typing a level for the tracking generator also switched the generator on
- In transmitter mode, a few more commands that could have lowered the attenuator are refused

## 1.3.0

- **Waterfall** (press **W**): every sweep is a line of color below the plot, so you see when signals come and go. Scroll back, click a moment to see it in the plot, or play it again
- **Recording:** keeps every sweep in a file, for a minute or a whole night, even with the page closed. Open a recording to look around in it and play it back. The last 40 minutes can also be saved afterwards
- Saved pictures include the waterfall if it's open, and its lines can be saved as CSV
- Names of saved pictures and CSV files now have the local time

Fixed:

- While a dialog was open, keys still worked on the page behind it

## 1.2.0

- **New layout:** all settings in two compact rows, everything else in menus, and far more room for the plot. Explore, Learn and the calibration wizard open at the side
- **Zoom and move with the mouse:** the wheel zooms, dragging moves, Shift + drag picks a range, **Back** returns to the view before
- **Up to eight markers,** with the difference to the first one and the name of the band
- **Windows of their own** for the plot, the side panel and the terminal, for example on a second screen
- **Keyboard shortcuts** for nearly everything. Press **?** for the list
- Switch the tracking generator on and set its level from the page
- Step a setting with ↑ and ↓. A number typed without a unit gets the one that fits: 30 over "1.3 GHz" means 30 MHz
- **A faster live picture.** The analyzer doesn't sweep while it's being asked, so the page now leaves it alone in between: 3.7 whole sweeps a second instead of 1 (20 MHz span, automatic sweep)
- After a change, the old trace is dimmed until one arrives that's right. That takes about 1.5 seconds instead of 2.5
- Explore opens a band in about 3 seconds instead of nearly 4
- The EEPROM backup takes under a minute on Linux, instead of four

Fixed:

- **Input protection** didn't notice signals above the top line at 1 dB/div and finer scales
- Answers could get out of step, which showed up as "no reply" or as a wrong setting
- For a second or two after zooming in, the picture was wrong, and max hold and the average kept those errors
- Single sweeps and Explore could catch a bad sweep right after a change, which could put a signal on Explore's list that isn't there
- After a calibration step, the plot kept showing the step's last measurement, on a scale that was no longer right
- Frequencies below 0 Hz or above the analyzer's range are no longer sent

## 1.1.0

- **Explore:** 16 one-click bands, from AM radio to Wi-Fi, with band names on the plot and a list of the signals found
- **Listen:** hear FM, aircraft, weather radio and more through the analyzer's PHONE jack, or through your computer with a cable to its line input
- **Learn:** four hands-on lessons. Press the analyzer's own keys and the lesson notices, or let the page do each step
- Zero span now shows time along the bottom of the plot
- The terminal explains the sound commands

Fixed:

- Input protection no longer raises a false alarm right after a change of span, center or reference level
- Max hold and average no longer pick up a leftover sweep from before a change
- The page now says that the analyzer's own keys only work while the live view is paused

There are no Mac downloads for now. [1.0.0](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/tag/v1.0.0) still has them.

## 1.0.0

First public release.

- Live control page: traces, markers, max hold, averaging, relative view, CSV/PNG export
- Calibration wizard with pass/fail checks against the factory specs, and a report
- Input protection: transmitter planning, attenuator floor, strong-signal warnings
- GPIB terminal with plain-language explanations, completion and history
- Read-only calibration EEPROM backup, verified by reading twice
- Command line for scripts
