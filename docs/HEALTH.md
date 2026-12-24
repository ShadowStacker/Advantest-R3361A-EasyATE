# The health record

[← Back to the README](../README.md)

CAL ALL measures the analyzer's own errors with its test signal and corrects them. That's good for your readings, but it hides that a part is getting worse. The analyzer only knows the last results: the next CAL ALL overwrites them, and an empty backup battery erases them.

EasyATE keeps them all, with the date: *Calibrate → Health record…*

![The health record. One line for each part says what had to be corrected, how much that has changed, and how it went over the years. The input attenuator is in red: at 30 dB, it has changed by 0.37 dB since the last calibration](images/health.jpg)

*The numbers in this picture are invented. They show an attenuator that's wearing out.*

## How calibrations get in there

- **The wizard's step 2** runs CAL ALL and saves the results.
- **CAL ALL on the analyzer's own keys** is found, too, as soon as you open the page or the health record. EasyATE can't tell when it ran, so the record says "before" and the date.
- **Steps 3 to 5 of the wizard** compare the analyzer with its specs. What they find is kept with the calibration that was on at the time.

It only reads, less than 1 KB of the analyzer's memory, in about a second.

## What the first line tells you

| It says | What that means |
|---|---|
| **OK,** nothing has changed by more than 0.1 dB | That's normal. On the development unit, four calibrations in a row were up to 0.1 dB apart |
| **OK,** something has changed by up to 0.3 dB | That's still within what the manual promises after a calibration. See if it goes on the next time |
| **CHECK,** more than 0.3 dB | The levels were off by about that much, and now they're right again. Calibrate more often, and keep an eye on that part |
| **CHECK,** more than 2 dB | Parts don't change that much by getting older. If nothing was repaired, something may be broken |
| **CHECK,** the analyzer has no calibration results | If it had some, its backup battery may be empty. The status line of the page says *Not calibrated*, too |

A calibration counts if the analyzer was warm. The wizard knows whether it was, and doesn't compare with one that was made too early.

## The parts

*Largest* is what had to be corrected most, *Change* is the largest difference from the calibration that you compare with. A plus means that the analyzer read too low, and now adds that much. Click a line to see all settings of that part.

| Part | What it is | On the development unit |
|---|---|---|
| Overall level | The whole way through the analyzer, checked with its own −20 dBm signal | +1.4 dB |
| Input attenuator | Its six settings, compared with 10 dB | up to 0.3 dB |
| IF amplifier 1 and 2, IF fine steps | How much it amplifies for lower reference levels, in steps of 10 dB and 1 dB | up to 0.1, 0.6 and 0.1 dB |
| Filters: level | Each RBW, compared with 300 kHz | up to 0.6 dB |
| Filters: center | How far the middle of each filter is off. The analyzer shifts the picture by that much | up to 5% of its width |
| Log amplifier | It turns the signal into dB. Several stages take turns, and that makes waves of a few tenths | +0.5 to −0.5 dB |
| Scales | The settings for dB per division, compared with 1 dB. *Linear* is the one for volts | up to 0.7 dB |
| Generator tuning | How the tracking generator is tuned to the middle of the narrowest filters | 26 steps |

## What a change can mean

- **One setting moves away, and its neighbors stay:** a contact or a switch is wearing out. The attenuator is the first candidate, because it has contacts that move.
- **Everything moves slowly:** the parts are getting older. CAL ALL takes care of it.
- **The overall level jumps by several dB:** something near the input is broken, for example by a [signal that was too strong](INPUT-PROTECTION.md).
- **The narrow filters move a little, all together:** that's the temperature.

**What it can't see:** CAL ALL measures at 30 MHz, inside the analyzer. It knows nothing about other frequencies or the INPUT connector. Step 5 of the wizard checks those, with a cable. And if the test signal itself changes, everything else seems to, in the overall level. Only another signal that you trust can tell these two apart.

## Notes, comparing, saving

- Write down what happened: a new battery, a repair, a move. The note shows in the lists.
- Compare any calibration with any older one.
- **Save as CSV** puts everything in one table, for a spreadsheet.
- The files are in the folder `health` next to the program, one for each calibration. If you have several analyzers, each has a record of its own. EasyATE tells them apart by the factory's calibration.

The record can't be put back into the analyzer, and that wouldn't help either: run [CAL ALL](CALIBRATION.md) again, it only takes 3 to 4 minutes.

## With other firmware

EasyATE knows where firmware `F00` from 1994 [keeps the results](GPIB.md#the-results-of-cal-all). If yours is another one, the record has the dates and what the wizard checks. [Please tell](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues) which one you have.
