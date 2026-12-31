# Apps for the analyzer's own screen

[← Back to the README](../README.md)

Six tools and nine games that run **on the analyzer itself**, on its amber screen, with its own knob and keys. They work on the signals that it receives. Once they're loaded, you don't need the computer any more.

![The fifteen apps on the analyzer's screen](images/apps.png)

*From the simulation, with invented signals.*

[Choose and load them](#choose-and-load-them) · [Start one](#start-one) · [The tools](#the-tools) · [The games](#the-games) · [Is that safe?](#is-that-safe-for-the-analyzer) · [For programmers](#for-programmers)

## Choose and load them

![The Apps tab: a list of all apps on the left, and a page about one of them on the right](images/apps-tab.png)

1. Open the tab **Apps**. EasyATE looks at what's in the analyzer now.
2. **Click an app** to see its picture, what it's for, and how to use it.
3. **Tick the ones that you want.** At the bottom, you see how long that takes.
4. Click **Load**. The first time, EasyATE wants a [backup](BACKUPS.md) of the calibration, as with Turbo.

You can change your choice at any time. Then only what's new is loaded, and what isn't ticked any more is taken out. One more app takes 2 to 12 seconds, and all fifteen take about a minute and a half. The analyzer's own list shows only those that are there.

| Where they live | What stays when it's switched off |
|---|---|
| The **maze** and the **waterfall** are in the memory behind the backup battery | they stay |
| The **thirteen others** are in working memory | they're gone. The page remembers which ones you had, and one click loads them again |

**What they need of the battery's memory:** all of them need the USER key's first three softkeys. The maze and the waterfall also need the places of saved traces 1 and 2. If you have something of your own there, the page says so and asks first. In any case, it saves a copy of that memory in the folder `backups` before it changes anything there.

> [!IMPORTANT]
> With the maze or the waterfall loaded, **don't SAVE to channel 1 or 2** together with a trace. That overwrites them. All other channels are fine, and without these two, so are channels 1 and 2.

To take all of them out again, untick everything.

## Start one

**With the page:** click an app, then **Use it** or **Play it on the analyzer**. The page tells you which keys to press, and shows what the knob and the softkeys do. Meanwhile, EasyATE says nothing to the analyzer, because an app ends as soon as anything comes over the cable. So the live picture stands still, and the [input protection](INPUT-PROTECTION.md) can't warn you. When you're done, click **Done, back to the live picture**. That also puts your settings back.

**Without a computer:** press **USER**. Softkey 1 is the maze, softkey 2 the waterfall, and softkey 3 the list of the others. Choose one with the knob, and start it with softkey 1. Softkey 6 brings you back to the list, and from there to the analyzer.

If a screen ever stands still, press **PRESET**. If that doesn't help either, switch the analyzer off and on.

## The tools

| | |
|---|---|
| **Waterfall** | What was on the air in the last minutes, in the view that the analyzer has right now. Any key ends it |
| **Hopping watch** | Four bands in turn, each with its own waterfall. The analyzer tunes from one to the next by itself. At each hop, some of the analyzer's own labels flash up over the names of the bands |
| **Burst catcher** | Stands on the center frequency and lists every transmission: when, how long, how strong, and how long after the last one. Good for remote controls and LoRa packets. The knob sets how far above the noise it has to be |
| **Logger** | Notes the strongest signal of every interval, up to 4,800 times. The knob sets the interval |
| **Tuning helper** | The level in huge digits, to be read from across the bench, with a mark at the best so far. For filters and antennas |
| **Heat view** | How often each level occurs. What's there only now and then stays visible, even behind a steady signal |

## The games

| | |
|---|---|
| **Signal Invaders** | The strongest signals on the air are the attackers |
| **Spectrum Lander** | The live spectrum is the ground. Land between the peaks, gently |
| **Breakout** | The spectrum builds the wall |
| **Snake** | The food appears where the signals are |
| **Falling Blocks** | Ten wide, twenty high |
| **Asteroids** | Turn, thrust, fire |
| **Fox hunt** | Three real signals are hidden in a maze. The bar grows as you get closer |
| **Interference** | Something is jamming the band. Find it in the maze, and switch it off |
| **Maze** | A walk in 3D, on a spectrum analyzer from 1994 |

An antenna makes the games that use real signals more fun. Without one, they make do with noise.

## Is that safe for the analyzer?

- **The firmware and the calibration aren't touched.** The apps never write there. In the simulation, every app was operated at random, and the calibration was the same afterwards. On the real analyzer, it was byte for byte the same after loading.
- **EasyATE checks first** that the analyzer has the firmware that the apps were made for (F00 from March 1994), and that the memory is free. Then it reads back every byte.
- **The analyzer checks every app** each time before it lists or starts one. If a single bit has changed, it doesn't.
- **What's left:** as with [Turbo](TURBO.md#is-that-safe-for-the-analyzer), the calibration memory has no write protection. So a program that goes astray could damage it, in theory. That's what the backup is for.
- **Seldom, the screen may hang** if you press PRESET in the middle of the waterfall or the hopping watch. Then switch the analyzer off and on. Softkey 6 is the better way out.

They're new. So far, they were tried mostly in the simulation. [Tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

## For programmers

Thirteen apps are written in a small language of their own, and `apps/toy.py` translates that into code for the 68000. The maze, the waterfall and the guard are generated by the Python programs next to it. `apps/make.sh` builds them all. Each app is a part of its own, with the number of its version and a check sum, and `apps/parts.txt` tells where it belongs. So any choice of them can be loaded. What all of them share is the part `core`, which also has the menu. A mistake can hang the analyzer, so try changes on a simulation first.

| Memory | What's there |
|---|---|
| `117000`–`122000` | the thirteen, and behind that what they work with |
| `181406`–`181EFE` | the maze and the waterfall, in the places of saved traces 1 and 2 |
| `183F50`–`183FF0` | the guard, which checks the maze, the waterfall and the core |
| `1828BA`–`1828D2` | the softkeys of USER |
