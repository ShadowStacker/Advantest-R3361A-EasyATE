# The transmitter check

[← Back to the README](../README.md)

Does this radio put out the 5 W that its label promises? Is it on the right frequency? And does it send anything that it shouldn't? The **transmitter check** measures it, and tells you point by point, in plain words, what's fine and what isn't. At the end, you get [a report as a PDF](#the-report). And with a [series](#a-whole-series), you also learn how strong it is with each of its settings.

![A handheld at 146.52 MHz. The panel says that it doesn't pass because of its 2nd harmonic. Every other point has a green check mark. In the plot, the 2nd harmonic sticks out above the dashed line of the limit](images/transmitter-check.jpg)

*All pictures on this page come from a simulated analyzer with invented radios.*

**Just want to see how it works?** Open the tab **Transmitter check** and click **Try it**. Then the analyzer checks its own test signal, and there's nothing to connect.

> [!WARNING]
> **Never connect a radio straight to INPUT, not even at low power.** A handheld with 5 W has 16 times what INPUT can take. An attenuator goes in between, always.

## What goes in between

An attenuator takes off what's too much, and turns it into heat. So it has to take off enough, and it has to stand that heat.

| Your radio | Attenuator |
|---|---|
| SDR that can send, such as a HackRF or a PlutoSDR | 10 to 20 dB |
| LoRa node, 22 dBm (0.16 W) | 20 dB, 1 W or more |
| LoRa node, 28 or 30 dBm (up to 1 W) | 20 to 30 dB, 2 W or more |
| LoRa node, 33 dBm (2 W) | 30 dB, 5 W or more |
| Handheld, 5 W | 30 dB, 10 W or more |
| Mobile radio, 50 W | 40 dB, 100 W or more |

You don't have to work it out. Type in what you have, and EasyATE says whether that's safe, or what you need instead.

- **Two in a row** add up: 10 dB and 20 dB are 30 dB. The first one after the radio gets nearly all of the heat.
- **Attenuators with a knob** are handy, but look up how much power they stand. Often it's 2 W or less. That's fine for SDRs and LoRa nodes, but a handheld at full power would burn it.
- **It's also a stand-in for the antenna.** A radio that sends with nothing on its antenna socket can break.
- **Have you measured yours with the [filter check](FILTER-CHECK.md)?** Then choose it from the list at **Through**. What it takes off at each frequency counts then, not one number for all.

No attenuator, or no antenna socket? Then [measure through the air](#through-the-air). That tells less, but better than nothing.

## How to do it

![First, an attenuator is screwed onto INPUT. Then a cable goes from the radio to the attenuator. 5 W go in, and 5 mW come out](images/transmitter-setup.svg)

1. **Say what you'll connect:** the radio, the highest power that it can have, and the attenuator. Don't connect anything yet.
2. Click **Set up the analyzer.** It goes into *transmitter mode*, where [its own attenuator can't be set too low](INPUT-PROTECTION.md#what-the-guard-does). Only its PRESET key still turns it down, for two seconds, so leave that one alone until you're done.
3. **Take the antenna off INPUT. Then the attenuator goes onto INPUT, and the radio to the attenuator.** Switch it on, but don't send yet.
4. Click **Start the check,** and do what the page says. It listens for a moment without your radio. Then it says **Send now**, and tells you when you can stop.
5. **When you're done,** switch the radio off, disconnect it, and click **End transmitter mode**.

![Three steps: say what you connect, see how it has to be connected, and send when the page says so](images/transmitter-steps.jpg)

That takes about half a minute. With LoRa, it's up to a minute if you send long messages, and more with short ones.

### Handhelds, mobile radios, and others with a key

- **Hold the key, and don't talk.** If you let go too early, the page says so, and it goes on when you send again.
- **Choose a free channel without a repeater.** A little always gets out, even with an attenuator instead of the antenna.
- **Digital radios** need a channel with analog FM. DMR handhelds, for example, send in bursts of 30 ms, and the check needs a signal that stays.
- **Check it with high and with low power.** They can differ in more than the power.

### LoRa nodes: Meshtastic, MeshCore and others

- **Is it a MeshCore node with the USB companion firmware?** Then [it can do all of this by itself](#a-lora-node-on-usb-does-it-by-itself), and much more.
- **Choose “in short packets”** if you type in the power yourself. The nodes in the list bring that along.
- **Go by the power that the maker promises, not by the number in the app.** A node with an amplifier puts out more than its app says. With MeshCore on a Heltec T096, for example, [9 in the app is about 22 dBm, and 22 is about 28 dBm](https://github.com/meshcore-dev/MeshCore/blob/companion-v1.19.0/variants/heltec_t096/platformio.ini).
- **Send long messages,** as long as your app allows, one after the other. The check needs about 15 good looks at the signal, and it only gets one while the node is sending. If each message is on the air for 2 seconds, as with Meshtastic's *Long Fast*, that takes about 10 of them. With half a second, it's about 25, and with a tenth of a second, 80 or more.
- **With MeshCore, you don't have to type.** Click the advert button in its app, and choose *zero hop*. [Then other nodes don't pass it on](https://github.com/meshcore-dev/MeshCore/blob/main/docs/faq.md#24-q-what-is-an-advert-in-meshcore). Each click sends one packet of about half a second.
- **Type in the frequency** that your app shows, for example 906.875 MHz for the default channel of *Long Fast* in the US. Then you'll also know how far off your node is.

### SDRs

An SDR counts as a radio with a key: let it send a steady signal, and start and stop it when the page says so. Don't be surprised by its harmonics. Most SDRs have no filter behind their amplifier. How strong it is with each of its gains, a [series](#a-whole-series) shows. Its harmonics often get weaker much faster than its signal when you turn it down.

## What it tells you

✓ is fine, ✗ isn't, and ? means that [the analyzer can't tell](#when-it-cant-tell). A dash has nothing to be compared with. Click a point, and the plot shows it.

| Point | What it's about |
|---|---|
| **Power** | What the radio really puts out. Within 3 dB of what you typed in is fine: that's from half to twice as much. If it gets weaker while it sends, the page says that, too. An empty battery does that, or heat |
| **Frequency** | Is it where it should be? Voice radios may be off by 1.5 kHz, those for shortwave by 200 Hz, and LoRa by a tenth of its width |
| **Band** | Whether all of the signal is inside the band that the rules allow |
| **Width** | How much room it takes. For LoRa, it says which kind that is. A voice radio is only as wide as [what you say](#how-wide-does-it-get-while-you-talk) |
| **2nd harmonic,** 3rd and so on | Every transmitter also sends a little at twice its frequency, at three times and so on. A filter in the radio has to hold that back. If it can't, a radio at 146 MHz disturbs others at 293 MHz |
| **A frequency** | Something else that the radio sends. If it's there without the radio as well, the page says so, and it doesn't count |
| **Everything else** | Nothing else stands out. The number says how weak something would have to be to go unnoticed |

### How wide does it get while you talk?

![The same handheld while someone talks: the signal is 9 kHz wide, and two markers show its edges](images/transmitter-talk.jpg)

As long as nobody talks, an FM radio sends a carrier that's very narrow. Speech makes it wider, and with too much of that, it gets into the channels next to it. So after the check, click **Measure it**, hold the key and talk for 20 seconds, loudly and close to the microphone. The edges are where the signal has fallen by 26 dB.

A normal FM radio comes out at about 16 kHz, and one that's set to narrow at 10 to 11 kHz. [The rules allow 20 kHz in channels of 25 kHz, and 11.25 kHz in those of 12.5 kHz](https://www.law.cornell.edu/cfr/text/47/90.209). They count 99% of the power, and this way of measuring gives a bit more, so the page allows 12 kHz for the narrow ones. A second try can differ by 1 kHz or so, because you never say it the same way twice.

### Which rules?

EasyATE picks the ones that fit your radio best. Choose others at **What it's compared with**, and the marks change at once.

| Rules | How weak everything else has to be |
|---|---|
| **Ham radio, USA** | Up to 25 W: at least 40 dB weaker than the signal and no more than 25 µW (−16 dBm), but 10 µW are always fine. More than 25 W: 60 dB weaker. Below 30 MHz: 43 dB weaker. From 225 MHz on, [the rules](https://www.law.cornell.edu/cfr/text/47/97.307) have no number, so there it's only a guide |
| **No license, 902–928 MHz, USA** | Outside of the band, [at least 20 dB weaker](https://www.law.cornell.edu/cfr/text/47/15.247) |
| **GMRS, MURS, business, USA** | Away from the channel, [no more than 50 µW](https://www.law.cornell.edu/cfr/text/47/90.210) (−13 dBm) |
| **No license, Europe, below 1 GHz** | [No more than](https://www.etsi.org/deliver/etsi_en/300200_300299/30022001/03.01.01_60/en_30022001v030101p.pdf) −36 dBm below 1 GHz, −30 dBm above, and −54 dBm where radio and TV stations are |
| **A limit of my own** | As many dB as you like |
| **No limit** | It only measures |

> [!IMPORTANT]
> **That's not a certified test.** The real rules are longer, and some have stricter limits for certain frequencies. EasyATE compares with their main numbers. That's good for finding a bad radio, but it doesn't prove that one is legal.

### When it can't tell

- **“There's only a weak signal”** means that much less arrives than you've typed in. Is the attenuator set to that value, are all plugs tight, and does the radio really send with full power? Do the plugs fit, too? SMA and RP-SMA go together, but then the pin in the middle can be missing, and 20 to 30 dB get lost there. If all of that is right, its output stage may be damaged. With less attenuation in between, it can be measured anyway.
- **“Under −37 dBm”** means that nothing was found there. If there's something, it's weaker than that.
- **A question mark** means that the limit is lower than what the analyzer can hear. With less attenuation in between, it hears more. The page says so, and how much less, but only if INPUT can take that.
- **Harmonics that the analyzer makes itself:** a strong signal gets multiples inside the analyzer, too. If one could be such a [ghost](GHOST-TEST.md), EasyATE measures it again with 10 dB more attenuation. Real ones stay, and ghosts fall.
- **Above 2.6 GHz** the analyzer sees nothing. For a radio at 915 MHz, that's where the 3rd harmonic is, and all the others after it.

## A whole series

The check tells how a radio does with one setting. A series goes on from there: how strong is it with *every* setting, on other frequencies, and while it keeps sending?

![The result of a series. A chart shows the power of a LoRa node for each setting from −9 to 22, and it gets flat at the end. Below, there's its power across the band, and during a minute of sending](images/transmitter-series.jpg)

### A LoRa node on USB does it by itself

A MeshCore node with the companion firmware for USB can stay plugged into your computer. EasyATE sets its power and lets it send, and you don't touch anything for three minutes.

1. **Plug the node into USB.** In the tab **Transmitter check**, choose **by itself, over USB** next to its power. EasyATE looks for it, and tells you what it's set to.
2. **Type in the power that its maker promises,** and what your attenuator takes off.
3. Click **Set up the analyzer.** Then connect it as the page says: attenuator onto INPUT, and the node's antenna socket to that. Its USB cable stays in.
4. Click **Start the series.** The curves grow while you watch.

| What it measures | What you learn |
|---|---|
| **The check** | The same as for any other radio |
| **Every power setting** | What really comes out, and from which setting on more doesn't help. In nodes with an amplifier, the last few steps often bring nothing: the amplifier already gives all that it has. Then a lower setting is just as strong, and it takes less out of the battery |
| **11 frequencies across the band** | Whether it's as strong at the edges as in the middle |
| **A minute without a break** | Whether it gets weaker when it gets warm. If that's too much for your attenuator, EasyATE leaves it out |

- **What it sends** are packets without content or address. No other node passes them on.
- **It starts with its lowest power.** If that's far stronger than it should be, EasyATE stops right there. Then the attenuator isn't set to what you typed in, or there's a bigger amplifier in the node than you thought.
- **Careful with 2 W modules.** Many of them break if the chip in front of their amplifier gives them too much. For the E22-900M33S, [Ebyte allows 9 dBm at most](https://www.cdebyte.com/products/E22-900M33S), but the app of a MeshCore node may let you choose 22. So with a 2 W node, EasyATE never sets more than 8. Look up what yours can take, and type it in at **Settings, up to**.
- **Your node gets its own settings back,** and EasyATE makes sure that it took them. If the USB cable comes off in the middle, plug it in again and choose the node: then it gets them back. Its name, its keys, your contacts and your messages are never touched.
- **Some nodes pass on what others send.** With another frequency, they could lose that setting for good. So EasyATE leaves their frequency as it is, and only skips that part.
- **On Linux,** your user needs the same permission as for the adapter: see [Get started](../README.md#get-started).
- **Meshtastic nodes** can't be operated from here yet. Let them send by hand, as below.

### Other radios: you set it, EasyATE measures

Below the result of a check, there's **Measure more**. Choose what you'd like to know, and click **Start**:

- **Its power settings:** type in what it can be set to, for example `low, mid, high`, or the gains of an SDR: `-40, -30, -20, -10, 0`. If these are five numbers or more, the report draws a curve from them. The page tells you which one is next, when to send, and when you can let go.
- **Other frequencies:** for example `144.1, 146, 147.9`. Is it as strong at the edges of the band?
- **A minute without a break:** hold the key without talking. Many handhelds get weaker when they get hot, or when the battery is low.

A radio that sends in packets, such as a LoRa node, can't tell you when it has its new setting. So click **It's set**, and then send one long message.

## Compare two

![A LoRa node with a filter in yellow and without it in blue. The filter takes away the 2nd harmonic, and 2 dB of the power](images/transmitter-compare.jpg)

Open one of the results, and choose another one at **Compare it with**. The numbers are side by side then, and the other one is blue in the plot. For example:

- **How much does a filter help?** Check the radio as it is. Then put the filter between the radio and the attenuator, change only the name, and check it again. In the picture, the filter takes away the 2nd harmonic, and it costs 2 dB of the power.
- **Full power and low power,** or one radio and the next one of the same kind.
- **The same radio, a year later.**

### Up to eight side by side

![Three LoRa nodes on one page: a table with their numbers, and a chart with their power curves in three colors](images/transmitter-many.jpg)

**Compare them,** next to *Checked so far*, opens a page with all of them: their numbers in one table, and the curves of their series in the same charts. Take out the ones that you don't want to see. That page can be saved as a PDF, too.

## Through the air

Choose **the air** at **Through**, and type in the frequency. An antenna goes onto INPUT, and the page says how far away the radio has to stay so that it isn't too strong.

That way, you learn only its frequency and its width. How strong a signal arrives depends on both antennas and on everything around them, so nobody can tell the power, and harmonics neither.

## The report

![The report of a LoRa node on two white sheets. The first one has the verdict, a table with all points and three pictures of the signal, the second one the power for each setting, as a chart and as a table](images/transmitter-report.jpg)

**When a check or a series is done, EasyATE makes a report as a PDF by itself.** It's in the folder `transmitters`, next to the file with the measurement. It has one sheet, Letter or A4, and two if there's a series:

- the verdict, the most important numbers, and every point with its limit
- pictures of the signal: everything up to 2.6 GHz, what's next to it, and the signal itself
- after a series, the power with every setting, as a chart and as a table, across the band, and over time
- how it was connected and measured, and how exact that is

**PDF** gives you a copy of it. **Report** opens it as a page in your browser, to look at or to print. There, you can also save it as a web page: that's a single file, and it looks the same on every computer.

EasyATE lists everything that you've measured at **Checked so far**. Another rule, another name, or what the radio should have: you can change all of that later, and the report goes along.

## Good to know

- **How exact is it?** Levels are right to about ±1.5 dB, plus what your attenuator is off. For frequencies, the page always says how far off the analyzer itself could be: about ±400 Hz at 146 MHz, ±1 kHz at 446 MHz, and for LoRa ±5 kHz to ±30 kHz, depending on its width. Let it warm up for an hour, and it's at its best.
- **The tall line at 0 Hz** is the analyzer's own. Weak signals can hide behind it. The report says up to where.
- **For radios below 45 MHz,** there's one more picture, from 0 to 62 MHz. That's where their first multiples are.
- **In transmitter mode,** surveys, the filter check and the noise finder have to wait, because they need the attenuator at 10 dB.
- **If more arrives than you typed in,** EasyATE stops the check at +20 dBm and says that you should stop sending. It can't be faster than an overload, though. Only the attenuator protects INPUT.
- Your settings come back after every check.

> [!NOTE]
> The transmitter check is brand new. So far, it has been tried with three LoRa nodes (22, 28 and 30 dBm) and two SDRs (a PlutoSDR and a HackRF One) on one real R3361A, and with some two dozen invented radios on a simulated one. A handheld hasn't been among the real ones yet. Have you tried it with yours? [Tell us how it went](https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/issues).

| Step | RBW |
|---|---|
| Everything, without the radio and to find the signal | 300 kHz or 1 MHz |
| 5 MHz around it | 30 kHz |
| Closer and closer, until the signal fills the picture | 1 to 30 kHz |
| Each harmonic, from close up | 10 or 30 kHz |
| Everything from 0 to 2.6 GHz, in three parts | 100 kHz |
| If there are other signals: these once more, without the radio | 100 kHz |
| A series: every setting, every frequency, and the minute | 300 kHz, below 25 MHz 30 or 100 kHz |

*That's for radios with a key. With packets, the highest level of several sweeps counts, and the last look at everything has an RBW of 300 kHz. The reference level goes with the signal, and the analyzer's attenuator is at 30 dB or more. In the series of a node on USB, the scale is 5 dB per division for its settings and 2 dB for the rest, so that small steps show.*
