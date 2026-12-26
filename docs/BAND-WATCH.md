# The band watch

[← Back to the README](../README.md)

Who's on the air, and when? The **band watch** (press **K**) looks at one band again and again, for minutes or for a whole night. It shows how busy each channel is, and lists every transmission with its time, length and level.

![A night from 902 to 928 MHz: 7 of 104 slots in use, and a small chart of the night for each of them. Slot 20 was busy for 4% of the time](images/band-watch.jpg)

*A night in the LoRa band. All pictures on this page come from a simulated analyzer with invented signals.*

**What it's good for:** find out which Meshtastic slots are in use around you. Check how often your own node or weather sensor transmits. See when the local repeater is busy, when a shortwave band opens, or what disturbs you every evening.

## Starting one

1. Connect an antenna to INPUT.
2. Open the tab **Band watch** at the top of the page, or press **K**, and click a band.
3. The analyzer sets itself up and checks with its own test signal how far its frequencies are off. That takes 10 to 15 seconds. Then the watch begins.
4. Let it run. **You can close the page,** but not the program, and the computer mustn't go to sleep.
5. Click **Stop the watch**. The analyzer gets its settings back, and the watch stays in the list **Your watches**.

- **Another range?** Set it up first, then click **Watch what the plot shows**.
- **Too late?** **Count what the waterfall has** does the same for the last minutes, as far as they're still in memory. And you can count any [recording](WATERFALL.md#recording): open it, then press **K**.
- **The settings stay** while a watch is running. You can zoom, but that only enlarges the picture. If someone turns a knob on the analyzer itself, the page notices, and **Back to the watch** sets it right.

## Reading it

![Three minutes of Wi-Fi: channel 6 was busy for 49% of the time, channel 1 for 20% and channel 11 for 2.8%, with Bluetooth beside them](images/band-watch-wifi.jpg)

- **The strip below the plot** has a bar for every channel in use: the higher, the busier. The scale is stretched at the bottom, so you can still see 0.1%. A white edge at the top means that it's on the air right now. Rest the mouse on a bar for the numbers, or click it to pick that channel.
- **The channels** are in the panel, the busiest first. The percentage is the share of the time that it was in use, and the level is the highest one. The small chart shows when that was. Click into it, and the plot shows the strongest signal of that time.
- **Silent so far** names the channels that nobody used.
- **Heard** lists the transmissions, the newest first. Click one to see it in the plot and in the waterfall. If you pick a channel first, these are only the ones on that channel.
- **Save as CSV** puts them into a file for a spreadsheet.
- **▶ SDR** tunes your [SDR program](SDR.md) to the channel that you've picked. With **[Scanner](SDR.md#the-scanner)**, it goes to whoever transmits, by itself.

**What counts as a signal?** What's above the dashed line in the plot. That's normally 10 dB above the noise. With **Count**, further down in the panel, you can include weaker signals or only count the strong ones, also when the watch is over.

## What it can't tell

- **Who it is.** The analyzer sees that there's a signal, but not who sends it or what's in it. Names such as *LongFast* or *Calling* only tell what's usual at that frequency in the US. LoRaWAN, for example, uses some of the same frequencies as Meshtastic, and then the page names both.
- **Every short signal.** The analyzer looks at each frequency up to four times a second, and only for a moment. What's shorter than a quarter of a second can slip through. With [Turbo](TURBO.md), it's up to eleven times a second. How busy a channel is stays right all the same, because that's the share of the looks that found something. "Under 0.6 s", or 0.2 with Turbo, means that only one look did.
- **All that a LoRa radio hears.** Such a radio receives signals that are 50 dB weaker than the weakest ones here. So you see the nodes in the neighborhood, not the whole mesh, and a slot that's silent here can still be busy for your node. By calculation, a node with 22 dBm shows up from a mile away if nothing is in between. Among houses, it's far less.
- **Two at the same time** on one channel count as one. In the LoRa band, a much weaker one that begins right beside a strong one is left out, too: the edge of the strong one can look just like that.
- **Real or not?** If a strong station nearby overloads the analyzer, the ghosts that it makes are counted, too. If something is always on, try the [ghost test](GHOST-TEST.md) (press **G**) after the watch.

## Good to know

- **The frequencies** are right to about one point, which is a 700th of the range: 40 kHz in the LoRa band, 0.4 kHz for walkie-talkies. At 315 and 433 MHz it can be 10 to 30 kHz. The Wi-Fi band is too wide for the test signal, so there they can be off by 1 MHz.
- **A watch is a recording,** about 22 MB an hour, or up to 60 with Turbo. So you can also play it, look around in it, and count again with other limits. It's in the list under **Recordings…**, too, where you can rename or delete it.
- **Closing the program** with Ctrl+C ends the watch as well. What was recorded until then is kept, and the analyzer gets its settings back.
- **Transmitter mode** has to be off, because weak signals need the attenuator at 10 dB.
- **Channel names** follow the band plan of the US and the Americas.

| Band | Range | RBW | Looks per second | [With Turbo](TURBO.md) | Channels |
|---|---|---|---|---|---|
| LoRa / Meshtastic | 902–928 MHz | 100 kHz | 4.1 | 10.8 | 104 slots |
| Wi-Fi / Bluetooth | 2.4–2.5 GHz | 300 kHz | 4.1 | 9.7 | 1–13 |
| Remotes | 433.05–434.8 MHz | 30 kHz | 3.7 | 8.5 | |
| Remotes | 314–316 MHz | 30 kHz | 3.2 | 6.1 | |
| FRS / GMRS 1–7, 15–22 | 462.5–462.775 MHz | 10 kHz | 3.7 | 8.5 | 15 |
| FRS / GMRS 8–14 | 467.5–467.775 MHz | 10 kHz | 3.7 | 8.5 | 7, and 8 repeater inputs |
| CB radio | 26.9–27.5 MHz | 3 kHz | 1.5 | the same | 40 |
| Marine | 156–158 MHz | 10 kHz | 3.2 | 6.1 | 1–28, 60–88 |
| Aircraft | 118–137 MHz | 30 kHz | 3.0 | 5.2 | |
| 2 m ham | 144–148 MHz | 10 kHz | 3.1 | 4.8 | |
| 70 cm ham | 420–450 MHz | 30 kHz | 2.0 | the same | |
| Shortwave | 5.8–12.2 MHz | 10 kHz | 2.7 | 4.2 | |

*Measured on an R3361A. Positive peak detector, attenuator at 10 dB, reference level at −20 dBm.*
