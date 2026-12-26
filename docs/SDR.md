# Your SDR as a partner

[← Back to the README](../README.md)

The analyzer sees a whole band at once and tells how strong everything is, but it can't decode anything. An SDR is the other way round: it receives one piece of the spectrum, and plays or decodes it. So let them work together. Click a signal in EasyATE, and your SDR program tunes to it, while the analyzer goes on sweeping.

![The FM band in Explore, with "A click tunes my SDR" chosen. A green line in the plot and a dial at the side show that the SDR program is at 97.3 MHz](images/sdr.jpg)

*The pictures on this page come from a simulated analyzer with invented signals.*

## What you need

- **An SDR,** for example an RTL-SDR, a HackRF or a PlutoSDR, **with an antenna of its own**. It plugs into the computer and has nothing to do with the analyzer's sockets.
- **One of these programs,** on the computer that runs EasyATE:

| Program | Good for | Switch this on |
|---|---|---|
| [OnAir](https://github.com/adswill/OnAir-SDR) | Listening and decoding: Meshtastic, MeshCore, aircraft, weather sensors and much more | Open **Server › Data feeds** and tick **rigctl server**. Choose **General receiver** for sound, or a decoder. Then press **Start** there, because EasyATE can't do that. It starts by itself if you switch on **Settings › General › Start the receiver when OnAir SDR starts** |
| [SDR++](https://github.com/AlexandreRouma/SDRPlusPlus) | Listening | Open **Rigctl Server** in the menu on the left. Leave **Tuning** ticked, and click **Start**. With **Listen on startup**, it's ready by itself next time |
| [Gqrx](https://gqrx.dk/doc/remote-control) | Listening, mostly on Linux | Open **Tools** and click **Remote control**. It stays on |

EasyATE finds the program by itself. **Measure › My SDR program…** says whether one answers.

> [!IMPORTANT]
> **Don't minimize OnAir's window.** While it is, it takes no commands. Behind other windows is fine.

## Click a signal

1. Open **Explore** (press **E**) and pick a band.
2. At **A click**, choose **tunes my SDR**. EasyATE remembers that.
3. Click a signal in the list or in the plot.

The dial shows where the SDR is, and so does the green line in the plot. ◀ ▶ go one channel down or up, and the buttons below choose the mode: WFM for FM radio, FM for other voice radio, AM for aircraft. If you tune by hand in the SDR program, EasyATE notices and follows.

- **In bands without sound,** such as LoRa or TV, EasyATE changes only the frequency. So a decoder keeps running.
- **≈ means that the channel isn't sure yet.** In a wide view, the analyzer's frequencies are a little off. The SDR goes to the nearest channel at once. Then the analyzer zooms in for 3 to 6 seconds, finds the exact frequency, and the SDR moves there. If the signal stops before that, EasyATE says how far off it can be, and looks again when the signal is back.
- **LoRa packets are too short for that.** The band watch finds their channel, see [below](#read-the-lora-packets).

**With markers:** *To SDR* tunes to the marker (or press **Z**). *From SDR* puts the marker where the SDR is, so you can measure what you hear.

## The scanner

![A band watch of the aircraft band with the scanner on. Five channels are in use, and the SDR is at the one where someone talks](images/sdr-scanner.jpg)

An ordinary scanner steps through its channels one by one, and misses what happens on the others. Here, the analyzer watches all of them together, several times a second, and the SDR goes straight to whoever transmits.

1. Start a [band watch](BAND-WATCH.md) (press **K**), for example of the aircraft band or of the walkie-talkies.
2. Tick **Scanner**.

The SDR gets there a second or two after someone begins, and stays until it has been quiet for three seconds, because the answer often comes on the same channel. Channels that are in use for more than 70% of the time don't count: that's mostly recorded weather. If you tune to something else, the scanner stops.

**Does it hit the right channel?** For walkie-talkies, CB and marine radio, yes. In the whole aircraft band or in a ham band, the watch is too wide to tell two neighboring channels apart. Then there's a ≈, and the SDR can be one channel off. The longer someone talks, the better the watch knows the frequency, and it corrects the SDR if necessary. For the exact channel every time, watch less at once: the page says how much. In the aircraft band that's 5 MHz, for example 118 to 123 MHz.

It isn't there for LoRa, Wi-Fi and remote controls. Their signals are over before an SDR could get there.

## Read the LoRa packets

The analyzer shows which of the 104 LoRa slots are in use, but not what's in the packets. OnAir can decode them:

1. In OnAir, choose **Meshtastic**, set **Band plan** to **US 915** and press **Start**.
2. In EasyATE, start the [band watch](BAND-WATCH.md) for LoRa / Meshtastic (press **K**), and give it a few minutes.
3. Pick a slot in the list, and click **▶ SDR**. OnAir goes there and keeps its decoder.

A node hears far more than the analyzer does, and so does an SDR. So OnAir also gets packets that EasyATE can't see.

## If it doesn't work

- **"No SDR program answers":** is the switch from the table above on? OnAir and SDR++ use the network port 4532, and Gqrx 7356. If you've changed that, change it back. Only one program can have port 4532 at a time.
- **It stays at another frequency:** in SDR++, **Tuning** has to be ticked. Otherwise the signal may be beyond your SDR's range.
- **It's silent:** is the program receiving at all? In OnAir, press **Start**. And does the SDR have an antenna?
- **OnAir's Meshtastic receiver gets nothing?** It begins with the European band plan. In the Americas, choose **US 915** under **Band plan** there.
- **FM radio sounds sharp in OnAir?** In the Americas, set **de-emphasis** in its General receiver to 75 µs. It begins with 50, as in Europe.
- **It's weak there and strong here, or the other way round:** the two have different antennas. An SDR is also far more sensitive than the analyzer.
- **SDR++ says it's busy:** it talks to one program at a time. Another one, such as a satellite tracker, may be connected.

*Tried with OnAir 5.7 and a PlutoSDR next to a real R3361A. SDR++ and Gqrx have only been tried with stand-ins that answer like them. If you use one of them, [tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).*

Other programs that work with Hamlib's `rigctl` commands may do as well. If there's a real transceiver behind it, EasyATE leaves that alone. **It only sends a frequency, a mode and "start receiving", never the command to transmit.**
