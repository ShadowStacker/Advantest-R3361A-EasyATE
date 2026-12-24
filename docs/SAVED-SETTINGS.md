# Saved settings

[← Back to the README](../README.md)

Keep the analyzer's settings under a name, and set all of them again with one click.

- **Save:** *Save/Recall → Save these settings…*, type a name, Enter.
- **Recall:** pick the name in the *Save/Recall* menu. Or press **U** for the list, which also shows what's in each one, and where you can rename, copy and delete them.
- **Changed your mind?** *Back to the settings before* brings back what was set before the last recall. That works after **Preset** and after a survey that went wrong, too.

On the [front panel](FRONT-PANEL.md), it's the softkey SAVED ON PC, after RECALL.

![The list of saved settings](images/saved-settings.jpg)

## On the computer or in the analyzer?

The analyzer has ten channels of its own for this. *Save/Recall → Save in the analyzer…* and *Recall from the analyzer…* open them [on the front panel](FRONT-PANEL.md#save-and-recall).

| | On the computer | In the analyzer |
|---|---|---|
| Good for | keeping them for years, and passing them on | using the analyzer without the computer |
| How many | as many as you like | nine, and one that belongs to the analyzer |
| Names | what you like | 30 letters, capitals only |
| Gone when | you delete the file | the analyzer's battery is empty, or it's reset |

Nothing keeps you from using both.

## What's kept

| | |
|---|---|
| Frequency | center, span, full, zero and log span, frequency offset, step of the center |
| Level | reference level, unit, dB per division, number of divisions, level offset, display line |
| Sweep | RBW, VBW, sweep time, trigger: free run, line, video, TV, external, single |
| Input | attenuator, test signal, tracking generator with its level |
| Traces | detector, quasi peak, and what trace A and B do: live, max hold, average or off |
| Markers | the analyzer's marker and delta marker, and the ones on the page |
| Page | max hold and average of the plot |

For everything that can be automatic, it keeps that, too.

**Not kept:** pictures, such as frozen traces and what max hold has collected, limit lines, antenna and other correction tables, the measuring window, and which menu is open.

## Good to know

- **It takes 2 to 4 seconds,** and about 10 with a log span. The analyzer is slow at taking settings. EasyATE only sends what's different.
- **The input protection comes first.** If the saved attenuator is lower than the protection allows, the analyzer keeps the higher one, and the page says so. In transmitter mode, the attenuator stays as it is.
- **If something couldn't be set,** the page tells you what. That happens with settings from another model, for example.
- **The files** are in the folder `settings` next to the program: plain text (JSON), one for each name. Copy them to another computer, or pass them on. To put all your data somewhere else, start EasyATE with `--data DIR`.
