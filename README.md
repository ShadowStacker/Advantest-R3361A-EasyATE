<h1 align="center">Advantest R3361A EasyATE</h1>

<p align="center"><b>Bring a 1990s spectrum analyzer into the browser.</b><br>
Live control, guided calibration, input protection and a GPIB terminal for the Advantest R3361A,<br>in one small program for Windows and Linux.</p>

<p align="center">
<a href="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ShadowStacker/Advantest-R3361A-EasyATE?label=download"></a>
<a href="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/actions/workflows/build.yml"><img alt="Build" src="https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/actions/workflows/build.yml/badge.svg"></a>
</p>

![EasyATE showing the analyzer's own 30 MHz test signal, with markers and the terminal open](docs/images/main.jpg)

## What it does

- **Live picture.** The analyzer's trace in your browser. Zoom with the mouse wheel, drag to move, click for a marker. With max hold, averaging, a relative (normalized) view, and CSV and PNG export.
- **Waterfall.** Every sweep is a line of color below the plot, so you see when signals come and go. Click a moment to go back to it.
- **Recording.** Keeps every sweep in a file, for a minute or a whole night, and plays it back.
- **Front panel.** The analyzer's front on your screen: its picture, live, and its keys to click. Rest the mouse on a key to see what it does.
- **Compact.** All settings in two rows above the plot, everything else in menus with keyboard shortcuts. The plot, the front panel and the terminal can move to a second screen.
- **Explore.** Pick FM radio, aircraft, weather radio, cell towers, LoRa, Wi-Fi and more. The analyzer sets itself up, and the page names what it finds.
- **Listen.** Turns the analyzer into a radio, using the AM/FM sound output it already has.
- **Learn.** Four short lessons on your own analyzer. Press its keys yourself and the lesson notices, or let the page do each step.
- **Calibration wizard.** Runs the analyzer's self-calibration, then checks level, RBW switching, tracking generator and flatness against the factory specs. Each step says what to connect, what you'll see and which keys do the same by hand. You get a pass/fail report.
- **Tracking generator** on, off and level from the page.
- **Input protection.** Tells you which attenuator you need *before* you connect a radio, and keeps the analyzer's attenuator switched in.
- **Terminal.** Every command and reply, explained in plain words. Type your own, with completion and history.
- **EEPROM backup.** Saves the factory calibration data, which can't be recreated without lab equipment. Read-only: the program refuses every memory-write command.
- **Command line** for scripts.

![The waterfall below the plot, with the test signal switched on and off](docs/images/waterfall.jpg)

![The analyzer's front panel, with the marker on its own test signal](docs/images/front-panel.jpg)

![A lesson on resolution bandwidth, using the analyzer's own test signal](docs/images/learn.jpg)

| Transmitter check | Calibration wizard |
|---|---|
| ![The transmitter dialog approves a 5 W handheld with a 30 dB attenuator](docs/images/transmitter.jpg) | ![The wizard's results table, all checks passed](docs/images/wizard.jpg) |

## You need

- An Advantest **R3361A**. Other R3261/R3361 models use the same commands and will probably work, but haven't been tried.
- A **Prologix GPIB-USB** controller.

## Get started

1. **Download** the file for your system from [Releases](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/latest) and unpack it.
2. **Switch the analyzer on and let it finish booting. Then plug in the adapter.** The other way round, it can hang on its splash screen.
3. **Run `easyate`.** It finds the adapter and opens the control page in your browser.

While the page shows a live picture, the analyzer's own keys are locked. Click **Pause** to use them.

| System | Notes |
|---|---|
| **Windows** 10/11 | Double-click `easyate.exe`. The program isn't signed, so SmartScreen may ask: *More info → Run anyway*. If no adapter is found, install the [FTDI VCP driver](https://ftdichip.com/drivers/vcp-drivers/). |
| **Linux** | Give yourself access to the port once: `sudo usermod -aG dialout $USER` (`uucp` on Arch), then log out and in. |

Tested on hardware so far: **Linux only**. The Windows version passes the automated tests but hasn't been used with an analyzer yet. Reports are welcome.

> [!WARNING]
> **Never connect a transmitter straight to INPUT.** More than +25 dBm (0.3 W) can destroy it, and at the default attenuator setting it should get no more than about +5 dBm. Choose **Measure → Connect a transmitter…** first, and see [Input protection](docs/INPUT-PROTECTION.md).

## Command line

```bash
easyate                          # start the control page
easyate info                     # model and all settings
easyate peak                     # strongest signal
easyate trace out.csv --single   # one fresh sweep to a file
easyate ask "MFL?"               # any query
easyate cmd "CF100MZ"            # any command
easyate eeprom-backup cal.bin    # save the calibration EEPROM
easyate --help                   # all options
```

The input guard belongs to the control page. Command-line commands bypass it.

## Documentation

- [Explore, listen and learn](docs/EXPLORE.md): what to look for, how the sound works, how exact the frequencies are
- [The front panel](docs/FRONT-PANEL.md): what you can click, and what works by hand only
- [The waterfall and recordings](docs/WATERFALL.md): how to read it, how to look back and record, the file format
- [Calibration guide](docs/CALIBRATION.md): the wizard's steps by hand, with the specs behind them
- [Input protection](docs/INPUT-PROTECTION.md): limits, attenuator table, what the guard can't do
- [GPIB notes](docs/GPIB.md): command cheat sheet, trace format, traps, EEPROM layout
- [Changelog](CHANGELOG.md)

## Planned

- Filter check with plain-language results
- An event log for the waterfall: what appeared, when, and for how long
- Meshtastic / LoRa transmitter tests: step a USB-connected node through its power settings and chart what it really puts out
- Guided handheld and ham radio checks: power, harmonics, frequency error
- Antenna and SWR wizard, using the tracking generator and a return-loss bridge
- Cable and amplifier checks
- More lessons
- Limit lines

## Build it yourself

With [Rust](https://rustup.rs) installed:

```bash
cargo test
cargo build --release
```

The tests run the calibration wizard against a simulated analyzer, so you don't need the hardware.

| File | |
|---|---|
| `src/prologix.rs` | GPIB adapter |
| `src/r3361.rs` | Analyzer driver |
| `src/calwizard.rs` | Calibration steps and limits |
| `src/explore.rs` | Explore, Listen and lesson setups |
| `src/guard.rs` | Input protection rules |
| `src/history.rs` | The waterfall's memory and recordings |
| `src/console.rs` | Traffic log for the terminal |
| `src/server.rs` | Local web server |
| `web/` | The control page. It's built into the program, so rebuild after changing it |

The control page is reachable only from your own computer unless you start it with `--bind`. There is no password, so don't do that on a network you don't trust.

---

An independent hobby project, not affiliated with Advantest or Prologix. Use it at your own risk.
