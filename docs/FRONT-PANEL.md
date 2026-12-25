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

**SHIFT** and **PLOT** gets you the analyzer's real screen as a [picture to save](SCREENSHOT.md).

The button with the small arrow at the top right moves the panel to a window of its own, so that you can have the plot next to it.

## SAVE and RECALL

The analyzer has room for ten setups in its own memory. They work without the computer: prepare them here, save them in the analyzer, and take it to where you need it.

<img src="images/channels.jpg" width="531" alt="The list of RECALL on the panel's screen: ten channels with their titles. Five of them are in use, and channel 5 is chosen">

- **To save:** set up what you want to keep. Click **SHIFT** and **RECALL**, and choose a channel with a number, the knob or a click. Click **SAVE EXECUTE** and type a title, so that you know later what it's for.
- **To recall:** click **RECALL**, choose a channel, and click **RECALL EXECUTE**. It's the same on the analyzer's own keys.
- **WRITE PROTECT** keeps a channel from being replaced, here and on the analyzer. Another click ends that.

Enter does the same as EXECUTE, and Esc closes the list. *Save/Recall* in the menu opens it, too. *Back to the settings before* brings back what was set before you recalled something.

**Channels 1 and 2** keep trace A as well. After you recall one of them, that trace stands still, so that you can look at it. WRITE A starts it again. **Channel 0** belongs to the analyzer: whenever it's switched on, it puts the settings there that it starts with.

**If nothing but a message comes up:** EasyATE looks at that memory first. If it's garbage, the analyzer [would crash](GPIB.md#when-recall-or-save-crashes-the-analyzer), with its own keys, too. So EasyATE sends nothing and tells you how to put it right.

A battery in the analyzer keeps that memory alive. If it runs empty, the ten setups are gone, so keep the important ones [on the computer](SAVED-SETTINGS.md), too: that's what SAVE ON PC and SAVED ON PC are for.

## What works by hand only

- **POWER, INTENSITY and the memory card.** No command reaches those.
- **SAVE TITLE, TRACE A/B and NORMAL/FAST** in the menus of SAVE and RECALL. The first one changes the title of a channel that has one.
- **DEFINE, MEM CD** and the tables for limit lines and antennas. The analyzer opens a window for these, too, so EasyATE doesn't send them.
- **USER.** What its softkeys do is stored in the analyzer, and it doesn't tell.
- **ADRS.** A new address would cut the connection.

To use the analyzer's own keys, click **LCL** first. It pauses the live picture. **Run** carries on. With [Turbo](TURBO.md), they work while the picture runs, but as long as this window is open, one may get lost now and then. If you open a window on the analyzer, close it there before you click anything here: while it's open, the analyzer may take no commands and hang.

## Good to know

- **When a key does nothing,** it's often because of another setting: in full span, for example, the center can't be changed. The analyzer keeps quiet about that, the panel tells you.
- **PEAK waits up to a second** after a change, until the new trace is there. By hand, you can catch a peak that's already gone.
- **The texts beside the softkeys come from EasyATE,** because the analyzer doesn't send them. If someone opens another menu on the analyzer itself, the panel doesn't notice. What's chosen in a menu, the settings, the traces and the markers do come from the analyzer.
- **ATT, RBW, VBW and SWP are underlined** when they're set by hand, as on the analyzer. Without the line, the analyzer chooses them.
- **Every key and softkey here has been tried on a real analyzer,** except the generator's FREQ CAL, and channels 1 and 2 of SAVE and RECALL.
- **CAL ALL, TOTAL GAIN and EACH ITEM** open the calibration wizard, which does the same and checks the result.
- **The input protection stays on.** It refuses keys that would set the attenuator too low.
- **PRESET** asks first.
