# Screenshots

[← Back to the README](../README.md)

Press **D**, or click *Screenshot* at the top right, and the analyzer sends what its own screen shows. The picture grows while it comes in. Then save it: for a report, for a question in a forum, or for your notes. No camera, and no reflections.

![The window with the analyzer's screen: two traces, a marker and a title](images/screenshot.jpg)

*Two traces, a marker and a title. All pictures on this page come from a simulated analyzer with invented signals.*

## Two kinds

| Exact copy, 15 s | Drawing, 4 s |
|---|---|
| <img src="images/screenshot-exact.png" width="380" alt="Every dot of the screen"> | <img src="images/screenshot-drawing.svg" width="380" alt="The same screen as a drawing, with a darker grid"> |
| Every dot, as it is on the screen | The same as lines and letters. The grid is darker, so the traces stand out |

- **Screenshot** takes the kind that you chose last in that window.
- **Black on white,** at the top of the window, is for paper.
- **Save as PNG** goes everywhere: a file with 1800 × 1480 pixels. **Save as SVG** keeps a drawing sharp at any size, for example on a poster.
- On the [front panel](FRONT-PANEL.md), **SHIFT** and **PLOT** makes a drawing, too.
- For EasyATE's own plot instead of the analyzer's screen, choose *File → Save picture*.

## Good to know

- **The names of the softkeys** at the right edge are missing. The analyzer doesn't send those.
- **The analyzer doesn't measure while it sends.** Then it carries on where it was, with the same settings. A recording has a gap there, and [Turbo](TURBO.md) comes back by itself.
- **A drawing differs in a few details:** the markers have other symbols, and it always calls them MKR, also where the screen says NOISE/1 Hz.
- **Is something missing in a drawing?** Then look at the analyzer itself: SHIFT and PLOT opens a menu there, and PLOT MODE chooses whether everything is drawn, or only the traces, the texts or the grid. Paper, pens and the like make no difference here.
- **It has been tried on an R3361A with firmware F00.** The commands for this aren't in the manual, so another firmware may not know them. EasyATE tells you if nothing comes.

## How it works

In the nineties, such a picture went to paper: to an ink-jet printer, or to a plotter that draws with pens. The analyzer still knows how to talk to both, and two forgotten commands make it do that over the GPIB cable. EasyATE pretends to be the printer, and turns what comes back into a picture.

The commands are `PRT` and `PLT`. The [GPIB notes](GPIB.md#the-screen-as-a-picture) tell how to use them in your own programs.
