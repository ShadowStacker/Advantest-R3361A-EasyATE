# Changelog

## 1.1.0

- **Explore:** 16 one-click bands, from AM radio to Wi-Fi, with band names on the plot and a list of the signals found
- **Listen:** hear FM, aircraft, weather radio and more through the analyzer's PHONE jack, or through your computer with a cable to its line input
- **Learn:** four hands-on lessons. Press the analyzer's own keys and the lesson notices, or let the page do each step
- Zero span now shows time along the bottom of the plot
- The terminal explains the sound commands

Fixed:

- Input protection no longer raises a false alarm right after a change of span, center or reference level
- Max hold and average no longer pick up a leftover sweep from before a change
- The page now says that the analyzer's own keys only work while the live view is paused

There are no Mac downloads for now. [1.0.0](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/releases/tag/v1.0.0) still has them.

## 1.0.0

First public release.

- Live control page: traces, markers, max hold, averaging, relative view, CSV/PNG export
- Calibration wizard with pass/fail checks against the factory specs, and a report
- Input protection: transmitter planning, attenuator floor, strong-signal warnings
- GPIB terminal with plain-language explanations, completion and history
- Read-only calibration EEPROM backup, verified by reading twice
- Command line for scripts
