# Input protection

[← Back to the README](../README.md)

Too much power destroys the analyzer's input mixer, and repairs are expensive. EasyATE's guard makes that mistake harder to make. **It can't stop an overload that has already reached the connector.** A proper external attenuator is what protects the analyzer.

## The limit

**+25 dBm (0.3 W) at INPUT, with the analyzer's own attenuator at 30 dB or more, and ±50 V DC.**

Some copies of the manual say "10 dB or more" on page 3-2. The manual's own corrections change that to 30 dB, and the specifications (p. 10-4) agree.

The manual gives no figure for lower attenuator settings. EasyATE assumes the same level behind the attenuator:

| Analyzer attenuator | Keep INPUT below |
|---|---|
| 0 dB | −5 dBm |
| 10 dB (the default) | +5 dBm (3 mW) |
| 20 dB | +15 dBm |
| 30 dB or more | +25 dBm |

## What to put in front of INPUT

| Transmitter | External attenuator |
|---|---|
| Meshtastic / LoRa node, 22 dBm (0.16 W) | 20 dB, 1 W |
| Node with a 1 W amplifier | 20 dB, 2 W or more |
| Handheld, 5 W | 30 dB, 10 W or more |
| Mobile, 50 W | 40 dB, 100 W or more |
| HF rig, 100 W | 40 dB, 200 W or more |

If you chain attenuators, the first one after the radio takes nearly all the heat. Connect in this order: attenuator to INPUT, then the radio to the attenuator, then transmit.

## What the guard does

It's on every time the program starts. **Input protected** at the top right shows that; click it for the details.

- **The [transmitter check](TRANSMITTER-CHECK.md)** asks for the radio's power, your attenuator and its rating, works out what reaches INPUT, and refuses unsafe setups. If the setup is safe, it sets the analyzer up and enters *transmitter mode*, which holds the attenuator at 30 dB or more. Preset, "all auto" and the calibration steps are blocked until you end that mode.
- **Connect a transmitter…** (in the *Measure* menu) does the same, for when you want to look around by yourself.
- **Attenuator floor.** It refuses settings below 10 dB, and puts the attenuator back if the front panel took it lower.
- **The [front panel](FRONT-PANEL.md) on your screen** follows the same rules. Keys that would set the attenuator too low are refused, and so are those that could lower it in transmitter mode, like PRESET.
- **[Saved settings](SAVED-SETTINGS.md)** with a lower attenuator than allowed get the lowest that is.
- **[Surveys](SURVEY.md)** need the attenuator at 10 dB, so there are none in transmitter mode. If it was higher before, they first look at everything with 50 dB. They watch every piece, and stop with the attenuator at 50 dB if something is too strong.
- **The [noise finder](NOISE-FINDER.md)** needs 10 dB as well, and follows the same rules as surveys. The [ghost test](GHOST-TEST.md) keeps the 30 dB of transmitter mode, so it works there, too.
- **Strong signals.** Within 5 dB of the limit for the present setting, it raises the attenuator to 50 dB and warns. At +20 dBm it tells you to stop transmitting, and a transmitter check stops.
- **Signals off the top of the screen.** Their real level can't be seen, so it raises the attenuator to 30 dB. **Find its level** then measures the signal with full attenuation. With the top of the screen at +20 dBm or higher, it tells you to stop transmitting, whatever the attenuator is at.

## What it can't do

- It only watches while the **live picture is running** in an open browser page, or during a survey or another measurement, and only the frequencies being swept.
- It reacts after the fact, in a fraction of a second at best. That's too late for a big overload.
- **PRESET on the analyzer itself** turns the attenuator down to 10 dB, also in transmitter mode. It takes EasyATE two seconds to put it back up. So stop transmitting before you press that key.
- It ignores the lowest part of the sweep (below 20 × RBW, and the tall spike there) because of the analyzer's own LO feedthrough. For HF work, use a narrower span or RBW.
- **If the attenuator is already at 30 dB or more, it can't tell how strong a signal off the top is,** unless the top of the screen is at +20 dBm or higher. So in transmitter mode, keep the reference level above your signal.
- It trusts the numbers you type in.

For very small signals you may want 0 dB attenuation. Click **Input protected**, then **Turn guard off** for that, with no transmitter nearby.
