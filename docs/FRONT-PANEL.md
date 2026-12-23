# The front panel

[← Back to the README](../README.md)

Press **V**, or choose *Window → Front panel*, and you get the front of the analyzer on your screen: its picture, live, and its keys to click. A click there does the same as pressing the key by hand.

It's good for three things: working an analyzer that you can't reach from your chair, getting to know its keys, and using what has no button of its own in EasyATE, such as trace B, averaging in the analyzer, the frequency counter or the quasi-peak detector.

![The front panel, with the marker on the analyzer's own test signal](images/front-panel.jpg)

| | |
|---|---|
| Rest the mouse on a key | tells you what it does, and its GPIB code. Works for the jacks and lamps, too |
| Click a key | presses it on the analyzer |
| Click one of the six **softkeys**, or its text on the screen | does what the screen says beside it |
| Drag the **knob**, or use the mouse wheel on it | changes the value on the left of the screen. Hold Shift for fine steps |
| Click **SHIFT**, then a key with blue text | does what the blue text says |
| Type `0`–`9` `.` `−` | enters a number. Then press **G** **M** **K** **H** for GHz, MHz, kHz, Hz, or Enter for the unit that fits |
| **←** **→** and **↑** **↓** | knob and step keys |

For example, 100 MHz in the middle: click CENTER FREQ, 1, 0, 0, MHz. Or click CENTER FREQ and type `100m`.

The button with the small arrow at the top right moves the panel to a window of its own, so that you can have the plot next to it.

## What works by hand only

- **POWER, INTENSITY and the memory card.** No command reaches those.
- **The channels of RECALL and SAVE.** The analyzer hangs when a computer sends RECALL, and SAVE opens the same list. On the panel, both open EasyATE's own [saved settings](SAVED-SETTINGS.md) instead.
- **DEFINE, MEM CD** and the tables for limit lines and antennas. The analyzer opens a window for these, too, so EasyATE doesn't send them.
- **USER.** What its softkeys do is stored in the analyzer, and it doesn't tell.
- **PLOT and ADRS.** A plotter would need the cable that the computer is using, and a new address would cut the connection.

To use the analyzer's own keys, click **LCL** first. It pauses the live picture. **Run** carries on. If you open a window on the analyzer, close it there before you click anything here: while it's open, the analyzer may take no commands and hang.

## Good to know

- **When a key does nothing,** it's often because of another setting: in full span, for example, the center can't be changed. The analyzer keeps quiet about that, the panel tells you.
- **PEAK waits up to a second** after a change, until the new trace is there. By hand, you can catch a peak that's already gone.
- **The texts beside the softkeys come from EasyATE,** because the analyzer doesn't send them. If someone opens another menu on the analyzer itself, the panel doesn't notice. What's chosen in a menu, the settings, the traces and the markers do come from the analyzer.
- **ATT, RBW, VBW and SWP are underlined** when they're set by hand, as on the analyzer. Without the line, the analyzer chooses them.
- **Every key and softkey here has been tried on a real analyzer,** except the generator's FREQ CAL.
- **CAL ALL, TOTAL GAIN and EACH ITEM** open the calibration wizard, which does the same and checks the result.
- **The input protection stays on.** It refuses keys that would set the attenuator too low.
- **PRESET** asks first.
