# Backups of the analyzer's chips

[← Back to the README](../README.md)

Two kinds of memory chips in the analyzer can't be bought again, because of what's in them. EasyATE copies both over the GPIB cable, without opening the case: *Calibrate → Back up calibration and firmware…*

![The window for backups. The calibration is saved, and its checksum is right. The firmware is being read: 210 of 512 KB, about 11 minutes left](images/backups.jpg)

| | Calibration | Firmware |
|---|---|---|
| Chips | EEPROM, 16 KB | EPROMs, 512 KB in the development unit |
| What's in it | The factory's corrections for this one analyzer, and which options it has | The program that runs the analyzer |
| If it's lost | Only a calibration lab can make it again | The analyzer doesn't start any more |
| Time for a backup | About a minute, longer if the [driver holds answers back](GPIB.md#connecting) | About 18 minutes |

- **It only reads.** There's no button to put a backup back, and commands that would change the calibration are refused, even in the terminal.
- **Everything is read twice and compared,** in small pieces. If two readings differ, that piece is read again. If they never agree, nothing is saved.
- **The live picture goes on,** at about one sweep a second. Pause it, and the firmware takes about 15 minutes instead of 18. The analyzer's own keys are locked meanwhile.
- You can close the window, and the page, too. The program goes on until the backup is done, and the status line of the page shows how far it is.

## What you get

Two files for each backup, in the folder `backups` next to the program:

- `eeprom-R361A-<time>.bin` or `firmware-R3361A-F00-<time>.bin` is the copy. `F00` is the version of the firmware, which the analyzer itself doesn't show.
- The `.json` file with the same name is a report: when it was made, the SHA-256 of the copy, and for the calibration whether its checksum is right and [which options](GPIB.md#options) are on.

**Keep another copy somewhere else,** for example on a USB stick.

**Make a new backup once in a while.** The window says if it's the same as the one before. If the firmware isn't, make another one. If that's different again, a chip may be failing.

## When a chip fails one day

A new chip can be made from the copy with a chip programmer, but not by EasyATE. The file has the bytes in the order in which the analyzer's processor reads them, and that takes two at a time. With 8-bit chips, one chip has all the even bytes and its partner all the odd ones, so the file has to be split first, for example like this in Python:

```python
data = open("firmware.bin", "rb").read()
open("even.bin", "wb").write(data[0::2])
open("odd.bin", "wb").write(data[1::2])
```

If there are more than two chips, each pair has a part of the file. Read the old chips with the programmer first, as far as they still work: that shows which one has which part, and that the copy is good. This hasn't been tried yet.

## Keep the firmware to yourself

The firmware is Advantest's work. The copy is for your own analyzer, so please don't put it on the internet. EasyATE has nothing of it built in.

## What isn't in these backups

There's a third memory, with the present settings, the channels of the SAVE key, the results of CAL ALL and the limit lines. A battery keeps it alive while the analyzer is off, and when that's empty, it's all gone. Nothing in there is hard to make again: run [CAL ALL](CALIBRATION.md) once more (what it had to correct so far is in the [health record](HEALTH.md)), and keep your setups as [saved settings](SAVED-SETTINGS.md) on the computer. But an empty battery can leave a trap behind: [RECALL and SAVE can crash the analyzer](GPIB.md#when-recall-or-save-crashes-the-analyzer) from then on.

## From the command line

```bash
easyate eeprom-backup calibration.bin
easyate firmware-backup firmware.bin
```

These two read everything twice as well, but write no report.
