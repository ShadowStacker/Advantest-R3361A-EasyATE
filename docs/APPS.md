# Apps for the analyzer's own screen

[← Back to the README](../README.md)

Six tools and nine games that run **on the analyzer itself**, on its amber screen, with its own knob and keys. They work on the signals that it receives. Once they're loaded, you don't need the computer any more.

![The fifteen apps on the analyzer's screen](images/apps.png)

*From the simulation, with invented signals.*

[Load them](#load-them) · [Start one](#start-one) · [The tools](#the-tools) · [The games](#the-games) · [Is that safe?](#is-that-safe-for-the-analyzer) · [For programmers](#for-programmers)

## Load them

1. Open the tab **Apps** and click **Look**. EasyATE looks at what's in the analyzer now.
2. Click **Load**. That takes about a minute and a half. The first time, EasyATE wants a [backup](BACKUPS.md) of the calibration, as with Turbo.

| Where they live | What stays when it's switched off |
|---|---|
| The **maze** and the **waterfall** are in the memory behind the backup battery | they stay |
| The **thirteen others** are in working memory | they're gone. **Load them again** brings them back in about a minute |

**They need three things in the battery's memory:** the places of saved traces 1 and 2, and the USER key's softkeys. If you have something of your own there, the page says so and asks first. In any case, it saves a copy of that memory in the folder `backups` before it changes anything.

> [!IMPORTANT]
> From then on, **don't SAVE to channel 1 or 2** together with a trace. That overwrites the maze and the waterfall. All other channels are fine.

**Take them out** empties these places again.

## Start one

**With the page:** click an app, then **Use it** or **Play it on the analyzer**. The page tells you which three keys to press, and shows what the knob and the softkeys do. Meanwhile, EasyATE says nothing to the analyzer, because an app ends as soon as anything comes over the cable. So the live picture stands still, and the [input protection](INPUT-PROTECTION.md) can't warn you. When you're done, click **Done, back to the live picture**. That also puts your settings back.

**Without a computer:** press **USER**. Softkey 1 is the maze, softkey 2 the waterfall, and softkey 3 the list of the other thirteen. Choose one with the knob, and start it with softkey 1. Softkey 6 brings you back to the list, and from there to the analyzer.

If a screen ever stands still, press **PRESET**. If that doesn't help either, switch the analyzer off and on.

## The tools

| | |
|---|---|
| **Waterfall** | What was on the air in the last minutes, in the view that the analyzer has right now. The knob sets the brightness |
| **Hopping watch** | Four bands in turn, each with its own waterfall. The analyzer tunes from one to the next by itself. At each hop, some of the analyzer's own labels flash up over the names of the bands |
| **Burst catcher** | Stands on the center frequency and lists every transmission: when, how long, how strong, and how long after the last one. Good for remote controls and LoRa packets. The knob sets how far above the noise it has to be |
| **Logger** | Notes the strongest signal of every interval, up to 4,800 times |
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
- **A small guard program** checks the apps each time before it starts one. If something has changed in there, it doesn't.
- **What's left:** as with [Turbo](TURBO.md#is-that-safe-for-the-analyzer), the calibration memory has no write protection. So a program that goes astray could damage it, in theory. That's what the backup is for.
- **Seldom, the screen may hang** if you press PRESET in the middle of the waterfall or the hopping watch. Then switch the analyzer off and on. Softkey 6 is the better way out.

They're new. So far, they were tried mostly in the simulation. [Tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

## For programmers

Thirteen apps are written in a small language of their own, and `apps/toy.py` translates that into code for the 68000. The maze, the waterfall and the guard are generated by the Python programs next to it. `apps/make.sh` builds them all. A mistake can hang the analyzer, so try changes on a simulation first.

| Memory | What's there |
|---|---|
| `117000`–`122000` | the thirteen, and behind that what they work with |
| `181406`–`181EFE` | the maze and the waterfall, in the places of saved traces 1 and 2 |
| `183F50`–`183FF0` | the guard |
| `1828BA`–`1828D2` | the softkeys of USER |
