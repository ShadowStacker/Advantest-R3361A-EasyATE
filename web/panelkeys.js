// The keys on the analyzer's front panel and the softkey menus behind them: names, commands and explanations.
// How the panel looks and works is in panel.js.

// id (its GPIB code): [text, what it does, blue text above it, what it does after SHIFT]
const FACE = {
  CF: ["CENTER FREQ", "The frequency in the middle of the screen. Click this, then type a number and a unit, or turn the knob."],
  SP: ["FREQ SPAN", "How much you see from the left edge to the right edge. A smaller span shows more detail."],
  FA: ["START", "The left edge of the screen. START and STOP are handy when you know the range you want to see."],
  FB: ["STOP", "The right edge of the screen."],
  CO: ["COUPLE", "Bandwidths, sweep time and attenuator. The analyzer chooses them by itself, and here you can set each one yourself."],
  RE: ["REF LEVEL", "The level of the top line. Raise it if a signal runs off the top, lower it to bring up weak ones."],
  ME: ["MENU", "Trigger, detector, sweep modes, display line, calculating with traces, and sound."],
  TA: ["A", "What trace A shows: every sweep, a frozen one, the highest levels, an average, or the difference to a stored one.",
    "NORM", "Makes what trace A shows now the flat 0 line. Then you see only what changes, for example a filter without its cables."],
  TB: ["B", "The same for the second trace. Freeze a trace in B to compare it with what A shows now.",
    "NORM", "Makes what trace B shows now the flat 0 line."],
  LC: ["LCL", "Pauses the live picture, so that the analyzer's own keys work. Click Run to carry on.",
    "ADRS", "The analyzer's address on the GPIB cable. Changing it would cut this connection, so that works with its own keys only."],
  UR: ["USER", "Your own six softkeys. What they do is stored in the analyzer, and it doesn't tell, so they work with its own keys only.",
    "DEFINE", "Chooses what the six USER softkeys do. It opens a list on the analyzer's screen, so it works with its own keys only."],
  RC: ["RECALL", "Sets everything again that you saved, from one of the analyzer's own ten channels or from this computer.",
    "SAVE", "Saves all the present settings, in one of the analyzer's own ten channels or on this computer."],
  SH: ["SHIFT", "For the blue functions. Click this, then a key with blue text above it."],
  IP: ["PRESET", "Back to the factory settings. Saved channels and calibration data stay."],
  MN: ["ON", "Puts a marker on the trace, with its frequency and level. The knob moves it."],
  PS: ["PEAK", "Puts the marker on the highest peak."],
  MG: ["MKR→", "Uses the marker for a setting, for example its frequency as the new center."],
  MO: ["OFF", "Removes the markers."],
  DN: ["↓", "One step down: a tenth of the screen for frequencies, 10 dB for levels, the next lower one for spans and bandwidths."],
  UP: ["↑", "One step up: a tenth of the screen for frequencies, 10 dB for levels, the next higher one for spans and bandwidths."],
  GZ: ["GHz", "Ends a number: GHz for frequencies, +dBm or dB for levels."],
  MZ: ["MHz", "Ends a number: MHz for frequencies, −dBm for levels, seconds for times."],
  KZ: ["kHz", "Ends a number: kHz for frequencies, millivolts for levels, milliseconds for times."],
  HZ: ["Hz", "Ends a number: Hz for frequencies, microseconds for times, and ENTER for everything without a unit."],
  BS: ["BK SP", "Deletes the last digit."],
  0: ["0", "", "M.W", "The measuring window: a part of the screen that the marker or the sweep keeps to."],
  1: ["1", "", "EMC", "Interference measurements: antennas, the quasi-peak detector and a limit line."],
  2: ["2"], 3: ["3"],
  4: ["4", "", "MEM CD", "Formats a memory card, or keeps your USER softkeys on it. Works with the analyzer's own keys only."],
  5: ["5"],
  6: ["6", "", "OPTION", "Measures how much bandwidth a signal takes up, and how much of it lands in the channels next to it."],
  7: ["7", "", "CAL", "Self-calibration, and the built-in 30 MHz test signal."],
  8: ["8", "", "PLOT", "Sends the screen to a plotter from the nineties, over the cable that this program uses. File › Save picture is the way to do it today."],
  9: ["9", "", "LABEL", "Writes a title in the top line of the screen."],
  ".": ["."],
  TG: ["TG", "Switches the tracking generator on: a test signal at TG OUTPUT that follows the sweep, for measuring filters, cables and amplifiers."],
};

// Parts of the panel that only say what they are.
const PARTS = {
  knob: ["Data knob", "Changes the value on the left of the screen. Drag it around, or use the mouse wheel. Hold Shift for fine steps."],
  power: ["POWER", "Works by hand only. Switch the analyzer on first and plug the GPIB cable in when it's through with starting, or it may hang."],
  intensity: ["INTENSITY", "The brightness of the analyzer's own screen. Works by hand only."],
  probe: ["PROBE POWER", "±15 V for an active probe, 80 mA at most."],
  phone: ["PHONE", "For headphones, 8 Ω. With the sound switched on, you hear the signal at the marker."],
  tgout: ["TG OUTPUT", "The tracking generator's signal comes out here: 50 Ω, 0 dBm at most."],
  input: ["INPUT", "The signal goes in here: 50 Ω. More than +25 dBm (0.3 W) or 50 V DC destroys it."],
  card: ["MEMORY CARD", "For cards that keep settings and traces. Works by hand only."],
  drive: ["DRIVE", "On while the memory card is being read or written. Don't take it out then."],
  sweep: ["SWEEP", "On while the analyzer sweeps."],
  remote: ["REMOTE", "On while this program controls the analyzer. Its own keys are locked then."],
};

// Softkey menus. id: [title, six softkeys]. A softkey: [text, what it does, command, state].
//   command: one code; several with / between them that take turns; >id opens a menu; "code >id" does both;
//            ! is something panel.js does itself
//   state:   the question that tells whether it's chosen. "DM=1": chosen if the answer is 1. "!FO": ON if the answer
//            is 1. "DV": the answer is the number of the part that's chosen. TA? and TB? answer with two digits,
//            and "TA:1=2" is about the second one: 1 max hold, 2 average.
//            "#BA": gets a frame if the answer is 0, because it was set by hand
const prevMenu = id => ["PREV|MENU", "Back to the menu before.", ">" + id];
const freqOffset = ["FREQ OFS|ON/OFF", "Adds a fixed amount to every frequency on the screen, for example behind a converter. Type the amount.", "FON/FOF", "!FO"];
const sign = ["+/-", "Makes the number you type negative.", "!sign"];
const displayLine = ["DSP LINE|ON/OFF", "A horizontal line to compare levels with. The knob moves it.", "DLN/DLF", "!DL"];
const limitLine = ["LIMIT A|ON/OFF", "Shows the limit line that's stored in the analyzer. It takes the place of trace B.", "LAN/LAF"];
const BYHAND = "It opens a window on the analyzer's screen, so it works with its own keys only.";
const counter = ["COUNTER", "Counts the frequency of the signal at the marker, down to 1 Hz.", ">CNT"];
const traceMenus = t => ({
  ["T" + t]: ["TRACE " + t, [
    ["WRITE " + t, "Every sweep draws the trace anew. That's the normal setting.", t + "W", `T${t}=0`],
    ["VIEW " + t, "Freezes the trace.", t + "V", `T${t}=1`],
    ["BLANK " + t, "Hides the trace. VIEW brings it back.", t + "B", `T${t}=2`],
    ["MAX HOLD|" + t, "Keeps the highest level that was seen at every point. Good for signals that come and go.", t + "M", `T${t}:1=1`],
    ["AVG " + t, "Averages many sweeps: noise gets smooth and weak signals stand out. Type how many.", `${t}G >G${t}`, `T${t}:1=2`],
    ["NORM " + t, "Shows only the difference to a stored trace, for example a filter without its cables.", ">N" + t, `T${t}=3`]]],
  ["G" + t]: ["AVG " + t, [
    [`AVG ${t}|ST/SP`, "Starts averaging over, or stops it.", `${t}GR/${t}GS`, `T${t}:1=2`],
    [t + " PAUSE|/CONT", "Pauses averaging, or carries on.", `${t}GP/${t}GC`],
    [t + " 1 TIME|/CONT", "1 TIME: stops when all sweeps are in. CONT: goes on with the newest ones.", `${t}G1/${t}G0`], 0, 0, prevMenu("T" + t)]],
  ["N" + t]: ["NORM " + t, [
    [`NORM ${t}|ON/OFF`, "Shows the difference to the stored trace.", `${t}NN/${t}NF`, `T${t}=3`],
    ["CORRECT|SAVE", "Stores the present trace, to show the difference to it.", t + "R"],
    ["DSP LINE|ON/OFF", "The line where no difference is drawn. The knob moves it.", "DLN/DLF", "!DL"],
    ["INSTANT|NORM " + t, "All in one: stores the trace and shows the difference to it.", t + "I"], 0, prevMenu("T" + t)]],
});
const SOFT = {
  CF: ["CENTER", [
    ["CF STEP|SIZE", "How far the ↓ and ↑ keys move the center.", "CS"],
    ["CF STEP|AUTO", "The ↓ and ↑ keys move the center by a tenth of the span.", "CA", "CA=1"], freqOffset, sign, 0, 0]],
  SP: ["SPAN", [
    ["LINEAR|SPAN", "The normal scale: every division is the same number of MHz.", "LS", "SPM=0"],
    ["FULL|SPAN", "Everything the analyzer can receive. To change the range again, choose LINEAR SPAN.", "FS", "SPM=1"],
    ["LOG|SPAN", "Every factor of ten gets the same width. START and STOP set the range.", "LG", "SPM=2"],
    ["ZERO|SPAN", "Stays at the center frequency and shows its level over time.", "ZS", "SPM=3"], 0, 0]],
  FA: ["START", [freqOffset, sign, 0, 0, 0, 0]],
  FB: ["STOP", [freqOffset, sign, 0, 0, 0, 0]],
  CO: ["COUPLE", [
    ["RBW", "Resolution bandwidth. Narrower tells close signals apart and shows weaker ones, but sweeps slower.", "RB", "#BA"],
    ["VBW", "Video bandwidth. Narrower makes the trace smoother, but sweeps slower.", "VB", "#VA"],
    ["SWP", "The time for one sweep. If it's too short, levels read too low.", "SW", "#AS"],
    ["ATT", "The input attenuator. More of it protects the analyzer from strong signals, but raises the noise.", "AT", "#AA"],
    ["AUTO", "Lets the analyzer choose the one that you selected last.", "!auto"],
    ["ALL AUTO", "Lets the analyzer choose all four.", "AL", "AL=1"]]],
  RE: ["REF LEVEL", [
    ["X dB/div", "How many dB one line of the grid is. 10 shows most, 1 shows small differences.", "DD"],
    ["8/12div", "80 or 120 dB from top to bottom. At 10 dB per line only.", "DV0/DV1", "DV"],
    ["LINEAR", "A scale in volts instead of dB.", ">LL", "UN=6"],
    ["DISPLAY|UNIT", "The unit for all levels.", ">UN"],
    ["REF OFS|ON/OFF", "Adds a fixed number of dB to every level, for example for an attenuator in front of INPUT. Type the number.", "RON/ROF", "!RO"], 0]],
  LL: ["LINEAR", [
    ["× 1", "From zero up to the reference level.", "LL1", "LL=0"], ["× 1.6", "The upper part of that, 1.6 times as large.", "LL2", "LL=1"],
    ["× 4", "The upper quarter.", "LL4", "LL=2"], ["× 8", "The upper eighth.", "LL8", "LL=3"], 0, prevMenu("RE")]],
  UN: ["UNIT", [
    ["dBm", "Relative to a milliwatt. The usual unit.", "UB", "UN=0"], ["dBmV", "Relative to a millivolt. Common in cable TV.", "UM", "UN=1"],
    ["dBµV", "Relative to a microvolt. Common for reception and interference.", "UU", "UN=2"], ["dBµVemf", "The same for a source without a load: 6 dB more.", "UE", "UN=3"],
    ["dBpW", "Relative to a picowatt.", "UW", "UN=4"], prevMenu("RE")]],
  ME: ["MENU 1/2", [
    ["TRIGGER", "What a sweep waits for.", ">TM"], ["DETECTOR", "What each point shows of the signal inside it.", ">DM"], ["SWEEP|MODE", "Which part is swept, and how.", ">SM"],
    displayLine, ["TRACE|MENU", "Swaps the two traces, or calculates with them.", ">TR"], ["NEXT|MENU", "Sound and more.", ">M2"]]],
  M2: ["MENU 2/2", [
    ["SOUND", "Makes signals audible at the PHONE jack.", ">SD"], 0, ["GRATIC.|ON/OFF", "The grid on the screen.", "GN/GF"],
    ["SSB NOI|CLOSE/BD", "For noise beside a carrier, in spans of 10 kHz or less. CLOSE is right near the carrier, BD shows more further out. Some analyzers don't have it, then nothing happens.", "ME SF6 SF4"], 0, prevMenu("ME")]],
  TM: ["TRIGGER", [
    ["FREE RUN", "One sweep after the other. That's the normal setting.", "!run", "TM=0"], ["LINE", "In step with the mains. Hum stands still then.", "LI", "TM=1"],
    ["VIDEO", "Waits for the signal itself. Good for pulses in zero span.", "VI", "TM=2"], ["TV_V", "Waits for the next picture of an analog TV signal.", "TV", "TM=3"],
    ["EXT", "Waits for the EXT TRIG input at the back to go from high to low.", "EX", "TM=4"], ["SINGLE", "One sweep for every click, then the trace stands still.", "!single", "TM=5"]]],
  DM: ["DETECTOR", [
    ["NORMAL|DET", "Shows highs and lows side by side: noise looks like noise, and no peak gets lost.", "DTN", "DM=0"], ["POSI|DET", "The highest level inside each point. Never misses a signal, not even short pulses.", "DTP", "DM=1"],
    ["NEGA|DET", "The lowest level inside each point.", "DTG", "DM=2"], ["SAMPLE|DET", "The level at one moment. Right for averaging and for measuring noise.", "DTS", "DM=3"], 0, prevMenu("ME")]],
  SM: ["SWEEP", [
    ["NORMAL|SWEEP", "Sweeps the whole screen.", "SN", "SWM=0"], ["MANUAL|SWEEP", "Stops sweeping. The knob moves the point that's measured. NORMAL SWEEP ends it.", "SM", "SWM=1"],
    ["∆ MKR|SWEEP", "Sweeps only between the two markers. Switch them on first: ON under MARKER, then ∆ MKR.", "SDM", "SWM=2"], ["WINDOW|SWEEP", "Sweeps only inside the measuring window. SHIFT, M.W sets it.", "SDW", "SWM=3"],
    ["MK PAUSE|ON/OFF", "Every sweep waits at the marker for a while, so that you can hear the signal there. Type how long.", "PUN/PUF", "!PU"], prevMenu("ME")]],
  TR: ["TRACE", [
    ["A XCH B", "Swaps traces A and B.", "CH"], ["A-B→A", "Trace A shows how far A is above B.", "TR0", "TA=5"], ["B-A→A", "Trace A shows how far B is above A.", "TR1", "TA=6"],
    ["A-DL→A", "Trace A shows how far A is above the display line.", "TR2", "TA=4"], ["B-DL→B", "Trace B shows how far B is above the display line.", "TR3", "TB=4"], prevMenu("ME")]],
  SD: ["SOUND", [
    ["AM", "For aircraft, shortwave and CB.", "SAM"], ["FM", "For FM radio, walkie-talkies and most other voice radio.", "SFM"],
    ["VOLUME|MAX", "Loud. Also switches the sound on.", "VX"], ["VOLUME|MID", "Medium. Also switches the sound on.", "VD"], ["VOLUME|MIN", "Quiet. Also switches the sound on.", "VN"],
    ["SOUND|ON/OFF", "The Explore panel is easier: it tunes in to a signal and switches the sound on with one click.", "SON/SOF"]]],
  ...traceMenus("A"), ...traceMenus("B"),
  MN: ["MKR 1/2", [
    ["NORMAL|MKR", "One marker, with its frequency and level.", "MK", "MN=1"], ["∆ MKR", "Two markers: shows how far apart they are, and the difference in level.", "MT >DK", "MN=2"], counter,
    ["SIG TRK|ON/OFF", "Follows a drifting signal and keeps it in the middle.", "SGN/SGF", "!SG"], ["NOISE/Hz", "The noise at the marker, for 1 Hz of bandwidth.", ">NI", "NI=1"], ["NEXT|MENU", "Measures how wide a signal is.", ">K2"]]],
  DK: ["∆ MKR", [
    ["NORMAL|MKR", "Back to one marker.", "MK >MN", "MN=1"], ["∆ MKR", "Starts over: both markers where the first one is now.", "MT", "MN=2"], counter,
    ["FIXED MK|ON/OFF", "Holds the first marker's level, even if the trace changes there.", "FXN/FXF", "!FX"], sign, prevMenu("MN")]],
  CNT: ["COUNTER", [
    ["1 kHz", "Counts to 1 kHz.", "CN0"], ["100 Hz", "Counts to 100 Hz.", "CN1"], ["10 Hz", "Counts to 10 Hz. Sweeps get slower.", "CN2"], ["1 Hz", "Counts to 1 Hz. Sweeps get much slower.", "CN3"],
    ["FORWARD|/BACK", "When to count: during the sweep, or between two sweeps, which leaves the trace alone but takes longer.", "FW/BK"], ["COUNTER|ON/OFF", "Works for signals 15 dB or more above the noise.", "CN1/CNF", "!CN"]]],
  NI: ["NOISE/Hz", [["dBm/Hz", "The noise power for 1 Hz of bandwidth.", "NIM"], ["dBµV/√Hz", "The noise voltage for 1 Hz of bandwidth. Switches all levels to dBµV. REF LEVEL, DISPLAY UNIT changes them back.", "NIU"], ["NOISE/Hz|OFF", "Back to the normal level.", "NIF", "NI=0"], 0, 0, prevMenu("MN")]],
  K2: ["MKR 2/2", [
    ["x dB|DOWN", "Two markers left and right of the peak, where the signal is x dB lower: that's its bandwidth. Type x, or keep 3 dB.", "XDB"], ["x dB|LEFT", "The same for the left side only.", "XDL"], ["x dB|RIGHT", "The same for the right side only.", "XDR"],
    ["REL/ABS1|/ABS2", "What it shows: the distance, the right marker or the left one.", "DC0/DC1/DC2", "DC"], 0, prevMenu("MN")]],
  PS: ["PEAK 1/2", [
    ["NEXT PK", "On to the next lower peak.", "NXP"], ["NEXT PK|RIGHT", "On to the next peak on the right.", "NXR"], ["NEXT PK|LEFT", "On to the next peak on the left.", "NXL"],
    ["NEXT PK|MAX/MIN", "Goes through peaks and dips in turn, from the left.", "NMM"], ["MIN", "Puts the marker on the lowest point.", "MIS"], ["NEXT|MENU", "More ways to search.", ">P2"]]],
  P2: ["PEAK 2/2", [
    ["NEXT|MIN", "On to the next dip.", "NXM"], ["PK CONT|ON/OFF", "The marker goes to the highest peak after every sweep.", "CPN/CPF", "!CP"], ["PK RANGE|UP/FULL", "UP: looks for peaks above the display line only. Some analyzers don't have it, then nothing happens.", "PS SF6 SF3"], 0,
    ["∆X/∆Y", "How far a peak must stand out to count: first in points sideways (15), then in points up (40; the screen has 400). Type a number, then ENTER.", "DX/DY"], prevMenu("PS")]],
  MG: ["MKR→ 1/2", [
    ["MKR→|CF", "The marker's frequency becomes the center.", "MC"], ["MKR→|REF", "The marker's level becomes the top line.", "MR"], ["MKR∆→|SPAN", "The range between the two markers fills the screen.", "DS"],
    ["MKR→|CF STEP", "The marker's frequency becomes the step of ↓ and ↑ for the center: they go from harmonic to harmonic then.", "M0"],
    ["MKR∆→|CF STEP", "The distance of the two markers becomes that step: ↓ and ↑ go from channel to channel then.", "M1"], ["NEXT|MENU", "The marker's own steps.", ">G2"]]],
  G2: ["MKR→ 2/2", [
    ["MKR→|MK STEP", "The marker's frequency becomes the step of ↓ and ↑ for the marker.", "M2"], ["MKR∆→|MK STEP", "The distance of the two markers becomes that step.", "M3"],
    ["MK STEP|SIZE", "How far the ↓ and ↑ keys move the marker.", "MPM"], ["MK STEP|AUTO", "The ↓ and ↑ keys move the marker by a tenth of the span.", "MPA", "MPA=1"], 0, prevMenu("MG")]],
  TG: ["TG", [
    ["LEVEL", "How strong the test signal is, from −50 to 0 dBm. Also switches it on.", "TGL"], 0, 0, ["FREQ CAL|AUTO", "Matches the generator's frequency to the receiver. Connect TG OUTPUT to INPUT with a cable first. Needed for an RBW of 1 kHz or less.", "TGA"],
    ["FREQ CAL|MANUAL", "The same by hand: turn the knob until the level is highest.", "TGM"], ["OFF", "Switches the generator off.", "TGF", "TG=0"]]],
  RC: ["RECALL", [
    ["RECALL|EXECUTE", "Sets everything again that's in the channel with the arrow. The Enter key does the same.", "!recall"], 0, 0, 0,
    ["SAVED|ON PC", "What you saved on this computer, under names of your own.", "!stored"],
    ["NORMAL|/FAST", "With FAST, the analyzer's own RECALL key doesn't wait for EXECUTE. Works with its own keys only.", "!hand"]]],
  // after SHIFT
  SHRC: ["SAVE", [
    ["SAVE|EXECUTE", "Saves all the present settings in the channel with the arrow. They stay there when the analyzer is off, and don't need this computer. The Enter key does the same.", "!save"],
    ["SAVE|TITLE", "Changes a channel's title. Works with the analyzer's own keys only. A channel without a title gets one here when you save to it.", "!hand"], 0,
    ["WRITE|PROTECT", "Protects the channel with the arrow, so that nothing else can be saved there. Click it again to end that.", "!protect"],
    ["TRACE|A/B", "Channels 1 and 2 keep a trace as well: trace A, unless you choose B here. Works with the analyzer's own keys only.", "!hand"],
    ["SAVE|ON PC", "Saves all the present settings on this computer instead, under a name. As many as you like.", "!stored"]]],
  SH7: ["CAL", [
    ["CAL ALL", "The whole self-calibration, about 5 minutes. Opens the Calibrate panel, which does it step by step and checks the result.", "!wizard"], ["TOTAL|GAIN", "Only the overall level. Opens the Calibrate panel, which does everything.", "!wizard"],
    ["EACH|ITEM", "The parts of the self-calibration one by one. Opens the Calibrate panel, which does all of them.", "!wizard"],
    ["CAL SIG|ON/OFF", "The built-in 30 MHz test signal. While it's on, INPUT is disconnected.", "CLN/CLF", "!CL"],
    ["FRQ CORR|ON/OFF", "Uses the factory's correction for levels at different frequencies. Leave it on.", "FCN/FCF", "!FC"], ["CAL CORR|ON/OFF", "Uses the results of the last self-calibration. Leave it on.", "CCN/CCF", "!CC"]]],
  SH1: ["EMC", [
    ["FIELD|STR", "Shows field strength instead of voltage, for a known antenna.", ">FS"], ["QP", "The quasi-peak detector, which rates interference by how annoying it is.", ">QP"], ["LIMIT|LINE A", "A line that signals should stay below.", ">LA"], 0, limitLine, 0]],
  FS: ["FIELD STR", [
    ["ANTENNA", "Which antenna you use. Switches all levels to dBµV.", ">AN"], 0, ["ANTENNA|CORR", "Your own antenna's correction table. " + BYHAND, "!hand"], ["CORRECT|ON/OFF", "Uses your own antenna's correction table. Switches all levels to dBµV.", "CRN/CRF", "!CR"], 0, prevMenu("SH1")]],
  AN: ["ANTENNA", [
    ["DIPOLE", "A half-wave dipole.", "AN0"], ["LOG PERD", "A logarithmic-periodic antenna.", "AN1"], ["TR17203", "Advantest's own antenna.", "AN2"], 0, 0, ["ANTENNA|OFF", "Back to the level at INPUT. It stays in dBµV: REF LEVEL, DISPLAY UNIT changes that.", "AF"]]],
  QP: ["QP", [
    ["QP|ON/OFF", "The quasi-peak detector. Afterwards, COUPLE, ALL AUTO brings the usual bandwidth back.", "QN/QF", "!QP"], ["QP BW|AUTO", "The analyzer picks the bandwidth that belongs to the frequency.", "QA"], ["QP BW|200 Hz", "For 9 to 150 kHz.", "QP0"],
    ["QP BW|9 kHz", "For 150 kHz to 30 MHz.", "QP1"], ["QP BW|120 kHz", "For 30 MHz to 1 GHz.", "QP2"], prevMenu("SH1")]],
  LA: ["LIMIT A", [limitLine, 0, 0, 0, 0, ["NEXT|MENU", "Edits the limit line's table. " + BYHAND, "!hand"]]],
  SH0: ["WINDOW", [["WINDOW|OFF", "Removes the measuring window.", "WF"], 0, 0, 0, 0, ["NEXT|MENU", "Moves the window and changes its size.", ">W2"]]],
  W2: ["WINDOW", [
    ["LOCATE|X", "Moves the window left and right.", "WLX"], ["LOCATE|Y", "Moves the window up and down.", "WLY"], ["∆X", "How wide it is.", "WDX"], ["∆Y", "How high it is.", "WDY"], ["ABS|DATA", "Sets its four edges.", ">W3"], prevMenu("SH0")]],
  W3: ["WINDOW", [
    ["WINDOW|START", "Its left edge.", "WTF"], ["WINDOW|STOP", "Its right edge.", "WPF"], ["WINDOW|UPPER", "Its top.", "WUL"], ["WINDOW|LOWER", "Its bottom.", "WLL"], 0, ["RETURN", "Back to the menu before.", ">W2"]]],
  SH6: ["OPTION", [
    0, ["OBW", "Occupied bandwidth: the range that holds 99 % of a signal's power. For another percentage, type it.", "OBW"], ["ADJ", "How much of a transmitter's power lands in a channel next to its own. First put the marker in the middle of that channel, click ∆ MKR and type the channel's width.", "ADJ"], ["ADJ|GRAPH", "The same for every point of the screen, as a curve in trace B. The distance between the two markers is the channel's width.", "ADG"], 0, 0]],
};

// Functions that take a number, by what the analyzer calls them on the left of its screen. Some share a name.
const ENTRY = {
  CENTER: "CF", SPAN: "SP", START: "FA", STOP: "FB", "LOG START": "FA", "LOG STOP": "FB", "CF STEP": "CS", "FREQ OFFSET": "FON", RBW: "RB", VBW: "VB", SWP: "SW", ATT: "AT",
  "REF LEVEL": "RE", "X dB/div": "DD", "REF OFST": "RON", "DSPL LINE": "DLN", "CAL LEVEL": "CLN", MARKER: "MN", "D MKR": "MN", "MKR STEP": "MPM", "MKR PAUSE": "PUN", "X dB DOWN": "XDB XDL XDR", "NOISE/X Hz": "NIM NIU", DX: "DX", DY: "DY",
  "TG LEVEL": "TGL", "AVG A TIMES": "AG", "AVG B TIMES": "BG", "WDO START": "WTF", "WDO STOP": "WPF", "WDO UP LEVEL": "WUL", "WDO LOW LEVEL": "WLL", OBW: "OBW",
};

// the codes that a softkey sends
const codesOf = cmd => cmd.startsWith("!") ? "" : cmd.split(">")[0].trim();
// a softkey's text in one line; `turn`: only that one of the parts that take turns
const keyText = (text, turn) => text.replace("|/", "/").split("|").map(t => turn != null && t.includes("/") ? t.split("/")[turn] : t).join(" ");
// code: the key's name with its menu, for the terminal
const KEYNAMES = {};
for (const [id, [name]] of Object.entries(FACE)) if (/^[A-Z]{2}$/.test(id)) KEYNAMES[id] = name + " key";
for (const [menu, keys] of Object.values(SOFT)) for (const [text, , cmd] of keys.filter(Boolean))
  codesOf(cmd).split("/").forEach((code, i, all) => { if (/^\w+$/.test(code)) KEYNAMES[code] ??= `${menu.replace(/ \d.*/, "")}: ${keyText(text, all.length > 1 ? i : null)}`; });
