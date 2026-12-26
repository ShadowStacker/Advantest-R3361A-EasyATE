// Who uses which part of the spectrum: the views that Explore opens, the names for what's found, and the strip of names above the
// plot. Pointing at a band there tells about it, and a click goes to it.
//
// A band has its range `lo` to `hi`, `about`: who's there, and `see`: what to look for. `rbw` and `sweep` are for the view. `mode`: how
// the analyzer plays its sound, and `sdr`: how an SDR program does, if that's another way. `lrbw`: the filter for listening. `step`: how
// far its channels are apart, `base`: the middle of one of them, and `turn`: how far one turn of the dial goes if there are none
const BANDS = [
  { id: "all", name: "Everything", full: true, sweep: 0.3, range: "0 – 2.6 GHz", about: "The whole range at once. A good first look at which parts are busy where you live.",
    see: "The tall spike at the far left is the analyzer itself, not a signal. Expect FM radio near 100 MHz and cell towers from about 600 MHz up." },
  { id: "am", name: "AM radio", lo: 530e3, hi: 1700e3, rbw: 10e3, sweep: 0.2, mode: "am", lrbw: 10e3, step: 10e3, base: 530e3, about: "Local talk and news. Distant stations appear after dark.",
    see: "Evenly spaced peaks, 10 kHz apart at the closest. A short antenna picks up little here: try a long wire." },
  { id: "sw", name: "Shortwave", lo: 5.8e6, hi: 12.2e6, rbw: 10e3, mode: "am", lrbw: 10e3, step: 5e3, base: 5800e3, about: "Broadcasters from around the world, best in the evening. Needs a long wire.",
    see: "Clusters of peaks near 6, 7.3, 9.6 and 11.8 MHz. Humps that come and go all over are usually noise from household electronics." },
  { id: "cb", name: "CB radio", lo: 26.9e6, hi: 27.5e6, rbw: 10e3, mode: "am", lrbw: 10e3, step: 10e3, base: 26965e3, about: "40 channels of short-range chatter. Channel 19 is the busy one.",
    see: "Mostly empty, with peaks that pop up while someone talks." },
  { id: "fm", name: "FM radio", lo: 87.5e6, hi: 108.3e6, rbw: 100e3, sweep: 0.2, mode: "fm", sdr: "WFM", lrbw: 300e3, step: 200e3, base: 87.9e6, about: "The easiest signals to find and hear. Start here.",
    see: "A row of peaks about 0.2 MHz wide. Taller means stronger here, which mostly means closer." },
  { id: "air", name: "Aircraft", lo: 118e6, hi: 137e6, rbw: 30e3, mode: "am", lrbw: 30e3, step: 25e3, base: 118e6, about: "Pilots and control towers. They still use AM.",
    see: "Short transmissions of a few seconds. Near an airport, a constant peak is usually the recorded weather (ATIS): easy to listen to." },
  { id: "2m", name: "2 m ham", lo: 144e6, hi: 148e6, rbw: 10e3, mode: "fm", lrbw: 30e3, step: 5e3, base: 144e6, about: "The most popular VHF ham band: handhelds and repeaters.",
    see: "Narrow peaks while someone talks. Repeaters mostly sit between 145.1 and 147.4 MHz." },
  { id: "wx", name: "Weather radio", lo: 162.3e6, hi: 162.65e6, rbw: 3e3, mode: "fm", lrbw: 30e3, step: 25e3, base: 162.4e6, about: "NOAA forecasts, on air all day and night. A good test of an antenna.",
    see: "One to three steady peaks on seven possible channels." },
  { id: "marine", name: "Marine", lo: 156e6, hi: 158e6, rbw: 10e3, mode: "fm", lrbw: 30e3, step: 25e3, base: 156e6, about: "Boats and harbors. Channel 16 is for calling and distress.",
    see: "Short transmissions, only near water." },
  { id: "70cm", name: "70 cm ham", lo: 420e6, hi: 450e6, rbw: 30e3, mode: "fm", lrbw: 30e3, step: 12.5e3, base: 420e6, about: "UHF handhelds, repeaters and digital voice. Also garage remotes and sensors at 433.9 MHz.",
    see: "Narrow peaks. Digital voice sounds like buzzing." },
  { id: "frs", name: "FRS / GMRS", lo: 462.4e6, hi: 467.9e6, rbw: 10e3, mode: "fm", lrbw: 30e3, step: 12.5e3, base: 462.55e6, about: "Store-bought walkie-talkies.",
    see: "Peaks near 462.6 and 467.6 MHz. Have your own walkie-talkie? Transmit from across the room and watch." },
  { id: "tv", name: "TV stations", lo: 470e6, hi: 608e6, rbw: 100e3, about: "Digital TV. Each station fills 6 MHz.",
    see: "Flat blocks 6 MHz wide, with a small spike (the pilot) at their left edge. Digital: nothing to listen to." },
  { id: "cell", name: "Cell towers", lo: 600e6, hi: 900e6, rbw: 300e3, turn: 5e6, about: "4G and 5G downlinks. Often the strongest signals in town.",
    see: "Flat-topped blocks 5–20 MHz wide, for example at 617–652, 728–768 and 869–894 MHz." },
  { id: "ism", name: "LoRa / Meshtastic", lo: 902e6, hi: 928e6, rbw: 100e3, turn: 250e3, about: "Mesh nodes, smart meters and other gadgets share this band.",
    see: "Bursts at changing frequencies. The waterfall (W) shows them one by one: give it a few minutes. Meshtastic's US default sits at 906.875 MHz, 250 kHz wide." },
  { id: "adsb", name: "Aircraft beacons", lo: 1085e6, hi: 1095e6, rbw: 1e6, about: "Planes report their position on 1090 MHz.",
    see: "A hump at 1090 MHz that builds up slowly from very short pulses." },
  { id: "wifi", name: "Wi-Fi / Bluetooth", lo: 2400e6, hi: 2500e6, rbw: 300e3, turn: 5e6, about: "Wi-Fi, Bluetooth, and your microwave oven.",
    see: "Humps 20 MHz wide near 2412, 2437 and 2462 MHz. In the waterfall (W), Bluetooth is a scatter of dots. Run the microwave and look again." },
];
const SW = { mode: "am", lrbw: 10e3, step: 5e3, about: "Broadcasters from around the world, best in the evening. Needs a long wire." };
const CELL = { turn: 5e6, about: "Cell towers send to the phones here. They're on the air all the time, and often the strongest signals in town." };
const PHONES = { turn: 5e6, about: "Phones send to the cell towers here. You'll see one only if it's close and in use." };
const ARMY = { mode: "fm", step: 12.5e3, about: "Military bases and aircraft." };
// What it's used for. There are only four of these, because that's how many colors can be told apart by everyone
const USES = { cast: ["Broadcasts", "#338ced"], talk: ["Two-way radio", "#00a888"], data: ["Phones and data", "#e76624"], sky: ["Satellites and navigation", "#7f8b97"] };
// The band plan of the US, in MHz. What's not in it has no name. At the end: which of the bands above that is, or what there is to know
const ALLOC = [
  [0.53, 1.7, "AM radio", "cast", "am"],
  [1.8, 2, "160 m ham", "talk", { sdr: "LSB", about: "Ham radio at night, over a few hundred miles. Needs a very long wire." }],
  [3.5, 4, "80 m ham", "talk", { sdr: "LSB", about: "Ham radio after dark: voice above 3.6 MHz, Morse code and digital below. Needs a long wire." }],
  [5.9, 6.2, "Shortwave", "cast", SW],
  [7, 7.3, "40 m ham", "talk", { sdr: "LSB", about: "The busiest ham band below 10 MHz, day and night. Morse code and digital at the bottom, voice above." }],
  [7.3, 7.45, "Shortwave", "cast", SW], [9.4, 9.9, "Shortwave", "cast", SW],
  [10.1, 10.15, "30 m ham", "talk", { sdr: "USB", about: "Ham radio: Morse code and digital only, no voice." }],
  [11.6, 12.1, "Shortwave", "cast", SW], [13.57, 13.87, "Shortwave", "cast", SW],
  [14, 14.35, "20 m ham", "talk", { sdr: "USB", about: "Ham radio around the world, mostly by day. Morse code and digital at the bottom, voice above 14.15 MHz." }],
  [15.1, 15.8, "Shortwave", "cast", SW],
  [18.068, 18.168, "17 m ham", "talk", { sdr: "USB", about: "Ham radio around the world, by day." }],
  [21, 21.45, "15 m ham", "talk", { sdr: "USB", about: "Ham radio around the world by day, in years with many sunspots." }],
  [24.89, 24.99, "12 m ham", "talk", { sdr: "USB", about: "Ham radio around the world by day, in years with many sunspots." }],
  [26.965, 27.405, "CB", "talk", "cb"],
  [28, 29.7, "10 m ham", "talk", { sdr: "USB", about: "Ham radio: silent for days, then suddenly open across oceans. Voice from 28.3 MHz on, and FM near 29.6 MHz." }],
  [30, 50, "Business, police", "talk", { mode: "fm", step: 20e3, about: "Older radios of businesses, power companies and some highway patrols. Most have moved to higher bands." }],
  [50, 54, "6 m ham", "talk", { sdr: "USB", about: "Ham radio, mostly local. On some summer days it reaches over a thousand miles." }],
  [54, 88, "TV 2–6", "cast", { turn: 6e6, about: "A few TV stations, each 6 MHz wide. Most have moved to higher channels." }],
  [88, 108, "FM radio", "cast", "fm"],
  [108, 118, "Air navigation", "sky", { mode: "am", step: 50e3, about: "Beacons that guide aircraft on their way and to the runway (VOR, ILS). They're always on, and in AM you can hear their Morse code." }],
  [118, 137, "Aircraft", "talk", "air"],
  [137, 138, "Satellites", "sky", { mode: "fm", about: "Small satellites with data and weather pictures. Each one is heard for ten minutes or so while it passes." }],
  [138, 144, "Military", "talk", ARMY],
  [144, 148, "2 m ham", "talk", "2m"],
  [148, 150.8, "Military", "talk", ARMY],
  [150.8, 156, "Business, police", "talk", { mode: "fm", step: 2.5e3, about: "Police, fire, road crews and businesses. Also walkie-talkies without a license (MURS), near 151.9 and 154.6 MHz." }],
  [156, 157.45, "Marine", "talk", "marine"],
  [157.45, 160.2, "Business", "talk", { mode: "fm", step: 2.5e3, about: "Tow trucks, taxis and other businesses." }],
  [160.2, 161.6, "Railroads", "talk", { mode: "fm", step: 15e3, about: "Train crews and their dispatchers." }],
  [161.6, 162.03, "Ships", "data", { mode: "fm", step: 25e3, about: "Ships report their name, position and course at 161.975 and 162.025 MHz (AIS), in short bursts. Some SDR programs draw a map of them." }],
  [162.4, 162.55, "Weather", "cast", "wx"],
  [162.6, 174, "Government", "talk", { mode: "fm", step: 12.5e3, about: "Federal agencies, such as national parks and forests." }],
  [174, 216, "TV 7–13", "cast", { turn: 6e6, about: "Digital TV stations, each 6 MHz wide." }],
  [217, 222, "Utilities, trains", "data", { about: "Short bursts of data: train control, and meters of power and water companies." }],
  [222, 225, "1.25 m ham", "talk", { mode: "fm", step: 20e3, about: "Ham radio: a few repeaters." }],
  [225, 400, "Military air", "talk", { mode: "am", step: 25e3, sweep: 0.3, about: "Military aircraft and their control towers, in AM. 243 MHz is their emergency frequency." }],
  [400.15, 406, "Weather balloons", "sky", { mode: "fm", about: "Weather balloons report temperature and wind while they rise. Most stations launch one twice a day." }],
  [406.1, 420, "Government", "talk", { mode: "fm", step: 12.5e3, about: "Federal agencies, with handhelds and repeaters." }],
  [420, 450, "70 cm ham", "talk", "70cm"],
  [450, 470, "Business, FRS", "talk", { mode: "fm", step: 6.25e3, about: "Shops, factories, buses and police. Walkie-talkies (FRS, GMRS) are near 462.6 and 467.6 MHz." }],
  [470, 608, "TV 14–36", "cast", "tv"],
  [617, 652, "Cell towers", "data", CELL], [663, 716, "Phones", "data", PHONES], [717, 768, "Cell towers", "data", CELL],
  [769, 775, "Police, fire", "talk", { mode: "fm", step: 12.5e3, base: 6250, about: "Police and fire departments, in digital voice. Each call gets whatever channel is free." }],
  [777, 798, "Phones", "data", PHONES],
  [799, 824, "Trunked radio", "talk", { mode: "fm", step: 6.25e3, about: "Radios of police, fire and businesses send to their base stations here. Those are near 770 and 860 MHz." }],
  [824, 849, "Phones", "data", PHONES],
  [851, 869, "Trunked radio", "talk", { mode: "fm", step: 12.5e3, about: "Police, fire, buses and businesses share channels here: each call gets whatever channel is free. Near the top, also cell towers." }],
  [869, 894, "Cell towers", "data", CELL],
  [902, 928, "LoRa, ISM", "data", "ism"],
  [929, 932, "Pagers", "data", { mode: "fm", step: 25e3, base: 12.5e3, about: "Pagers for hospitals and fire departments: short bursts of data from strong transmitters." }],
  [960, 1215, "Air navigation", "sky", { rbw: 1e6, about: "Aircraft measure their distance to beacons and answer radars, in very short pulses. At 1090 MHz they report their position." }],
  [1240, 1300, "23 cm ham", "talk", { mode: "fm", step: 25e3, about: "Ham radio: a few repeaters, and also radars." }],
  [1525, 1559, "Satellites", "sky", { about: "Satellites for ships and aircraft, 22,000 miles away (Inmarsat). Too weak without an antenna that has an amplifier." }],
  [1573, 1578, "GPS", "sky", { about: "GPS satellites. What arrives from them is far weaker than the noise, so nothing shows here." }],
  [1616, 1626.5, "Satellite phones", "sky", { about: "Satellite phones and pagers, in short bursts (Iridium). Too weak without an antenna that has an amplifier." }],
  [1675, 1695, "Weather satellites", "sky", { about: "Pictures of the whole Earth, from satellites 22,000 miles away (GOES). Needs a dish and an amplifier." }],
  [1710, 1780, "Phones", "data", PHONES], [1850, 1920, "Phones", "data", PHONES],
  [1920, 1930, "Cordless phones", "data", { turn: 1.728e6, about: "Cordless phones and baby monitors at home (DECT)." }],
  [1930, 2000, "Cell towers", "data", CELL], [2110, 2200, "Cell towers", "data", CELL],
  [2320, 2345, "Satellite radio", "cast", { about: "SiriusXM, from satellites, and in cities also from the ground." }],
  [2400, 2483.5, "Wi-Fi, Bluetooth", "data", "wifi"],
  [2496, 2690, "5G", "data", { turn: 5e6, about: "5G cell towers and phones. They take turns on the same frequencies." }],
];
const KNOWN = [[27.065, "CB 9, emergency"], [27.185, "CB 19, truckers"], [121.5, "Aircraft emergency"], [144.39, "APRS position reports"], [146.52, "2 m calling channel"], [156.8, "Marine 16, distress"], [162.4, "NOAA WX2"], [162.425, "NOAA WX4"], [162.45, "NOAA WX5"], [162.475, "NOAA WX3"], [162.5, "NOAA WX6"], [162.525, "NOAA WX7"], [162.55, "NOAA WX1"],
  [433.92, "Remotes and sensors"], [446, "70 cm calling channel"], [906.875, "Meshtastic default"], [1090, "Aircraft beacons"]];
// What's opened for each of these: one of the bands above, or its own range with a bit of what's next to it. The filter is as narrow as it
// can be without making the sweep slow
const PLACES = ALLOC.map(([lo, hi, name, , more]) => {
  if (typeof more === "string") return BANDS.find(b => b.id === more);
  const by = .03 * (hi - lo), at = f => Math.round(f * 1e6), a = at(lo - by), b = Math.min(at(hi + by), 2.6e9);
  return { id: `${lo}`, name, range: `${lo}–${hi} MHz`, lo: a, hi: b, rbw: [3e3, 1e4, 3e4, 1e5].find(r => 6 * (b - a) / r ** 2 < .4) ?? 3e5, lrbw: 3e4, base: 0, ...more };
});
// what's known about a frequency, from the narrowest band there that has what's wanted
const NARROW = [...ALLOC.map((a, n) => [a[0] * 1e6, a[1] * 1e6, PLACES[n]]), ...BANDS.filter(b => !b.full && !PLACES.includes(b)).map(b => [b.lo, b.hi, b])].sort((a, b) => a[1] - a[0] - b[1] + b[0]);
const placeAt = (f, has = () => true) => (NARROW.find(([lo, hi, b]) => f >= lo && f <= hi && has(b)) ?? [])[2] ?? BANDS.find(b => f >= b.lo && f <= b.hi && has(b));
// how it's used: `step` and `base` of its channels, `mode` for the analyzer's PHONE socket, `sdr` for an SDR where that's different
const usedAt = f => placeAt(f, b => b.step || b.mode || b.sdr);

// ---------- names ----------
function nameOf(f, wide) {
  const m = f / 1e6, k = !wide && KNOWN.find(k => Math.abs(k[0] - m) < 0.004); if (k) return k[1];
  const a = ALLOC.find(a => m >= a[0] && m <= a[1]); return a ? a[2] : "";
}

// Which band something read off the plot belongs to. Two if it could be either, nothing if it's anyone's guess. In wide views, frequencies are always too high.
function namesNear(f) {
  const span = T.stop - T.start, sharp = picture() && !past.pair, off = errorAt(f), hi = span > 1e8 && !sharp ? f : f + off;
  if (off < 4e3) return nameOf(f);
  const names = [...new Set(ALLOC.filter(a => a[1] * 1e6 >= f - off && a[0] * 1e6 <= hi).map(a => a[2]))];
  return names.length > 2 ? "" : names.join(" or ");
}

// ---------- the strip above the plot ----------
// `lit`: the bands that are pointed at. `x`: where. `go`: it's an arrow, to the next band on that side. `held`: someone has to choose one of them
const NAMED = { lit: [], x: 0, go: 0, held: false, timer: 0 };
const ARROW_W = 13;   // how wide they are
const middleHz = a => (a[0] + Math.min(a[1], maxHz() / 1e6)) * 5e5;
// where they are in the picture
const slices = (g, R) => ALLOC.filter(a => a[1] * 1e6 > R.start && a[0] * 1e6 < R.stop).map(a => { const [x0, x1] = [a[0], a[1]].map(m => clamp(g.x + g.w * share(m * 1e6, R), g.x, g.x + g.w)); return { a, x0, x1 }; });
// the next one to the left (-1) or to the right (1) of what's shown, if there's something to see
function nextBand(R, side) {
  const [lo, hi] = past?.survey ? [allOf(past.survey).start, allOf(past.survey).stop] : past?.filter ? [wholeOf(past.filter).start, wholeOf(past.filter).stop] : past || onlyEnlarges() ? [T.start, T.stop] : [0, maxHz()];
  const a = side > 0 ? ALLOC.find(a => middleHz(a) > R.stop) : ALLOC.findLast(a => middleHz(a) < R.start); return a && middleHz(a) > lo && middleHz(a) < hi ? a : null;
}
function paintBands(c, g, R, print) {
  const y = g.y - 15, lit = print ? [] : NAMED.lit; let right = -1;
  c.font = "11px system-ui, sans-serif"; c.textAlign = "center"; c.textBaseline = "top";
  for (const { a, x0, x1 } of slices(g, R)) {
    const on = lit.includes(a), w = c.measureText(a[2]).width, mid = (x0 + x1) / 2, wide = Math.max(1, x1 - x0 - 1), color = USES[a[3]][1];
    c.fillStyle = color + (on ? "b0" : x1 - x0 < 5 ? "80" : "40"); c.fillRect(x0, y, wide, 13); c.fillStyle = color; c.fillRect(x0, y, wide, 1.5);
    if (on) { c.fillStyle = color + "26"; c.fillRect(Math.min(x0, x1 - 2), g.y, Math.max(2, x1 - x0), g.h); }
    if (x1 - x0 < w + 4 || mid - w / 2 < right) continue;
    c.fillStyle = on ? "#fff" : INK; c.fillText(a[2], mid, y + 2); right = mid + w / 2 + 4;
  }
  if (!print) for (const side of [-1, 1]) if (nextBand(R, side)) {
    const x = side < 0 ? g.x : g.x + g.w - ARROW_W, at = x + ARROW_W / 2, on = NAMED.go === side;
    c.fillStyle = on ? "#566570" : "#2a333b"; c.fillRect(x, y, ARROW_W, 13); c.strokeStyle = on ? "#fff" : INK; c.lineWidth = 1.25;
    c.beginPath(); c.moveTo(at - 2 * side, y + 3); c.lineTo(at + 2 * side, y + 6.5); c.lineTo(at - 2 * side, y + 10); c.stroke();
  }
}
const overBands = p => !!geo?.names && p.y < geo.y && p.x >= geo.x && p.x <= geo.x + geo.w;
// What's there. Many are too thin to be pointed at, so then it's all that are near
function bandsAt(x) {
  const R = range(), side = x < geo.x + ARROW_W ? -1 : x > geo.x + geo.w - ARROW_W ? 1 : 0, next = side && nextBand(R, side); if (next) return [[next], side];
  const all = slices(geo, R), one = all.find(s => x >= s.x0 && x < s.x1 && s.x1 - s.x0 >= 4); return [(one ? [one] : all.filter(s => x > s.x0 - 4 && x < s.x1 + 4)).map(s => s.a), 0];
}
const rangeOfBand = a => `${a[0]}–${a[1]} MHz`, aboutBand = a => PLACES[ALLOC.indexOf(a)].about;
const dotOf = a => { const d = el("i", "kind"); d.style.background = USES[a[3]][1]; return d; };
// `x`: where the mouse is. null: somewhere else
function pointAtBands(x) {
  if (NAMED.held) return; const [lit, go] = x == null ? [[], 0] : bandsAt(x); NAMED.x = x;
  if (go === NAMED.go && lit.length === NAMED.lit.length && lit.every((a, i) => a === NAMED.lit[i])) return;
  Object.assign(NAMED, { lit, go }); clearTimeout(NAMED.timer); if (!lit.length) { $("bandtip").hidden = true; return draw(); }
  NAMED.timer = setTimeout(showBandTip, $("bandtip").hidden ? 250 : 40); draw();
}
function leaveBands() { NAMED.held = false; pointAtBands(null); }
function showBandTip() {
  const tip = $("bandtip"), { lit, x, held } = NAMED, one = lit.length === 1, to = opensBand() || live() && !watching() ? "set the analyzer to it" : "zoom in on it"; if (!lit.length || !geo) return;
  tip.className = held ? "held" : "";
  if (one) { const head = el("b", "", lit[0][2]); head.append(el("span", "", rangeOfBand(lit[0]))); const kind = el("p", "hint"); kind.append(dotOf(lit[0]), USES[lit[0][3]][0]); tip.replaceChildren(head, kind, el("p", "", aboutBand(lit[0])), el("p", "hint", "Click: " + to)); }
  else {
    // the one that's nearest is marked
    const mid = freqOf((x - geo.x) / geo.w), off = a => Math.max(a[0] * 1e6 - mid, mid - a[1] * 1e6, 0), least = Math.min(...lit.map(off));
    tip.replaceChildren(el("p", "hint", held ? "Which one?" : "Click to choose one of these"), ...lit.map(a => {
      const b = el("button", off(a) === least ? "here" : ""), name = el("b"); name.append(dotOf(a), a[2]); b.append(name, el("span", "", rangeOfBand(a)), el("em", "", aboutBand(a).split(/[.:] /)[0].replace(/\.$/, "")));
      b.onpointerenter = () => { if (held) { NAMED.lit = [a]; draw(); } }; b.onclick = () => { leaveBands(); goBand(a); }; return b;
    }));
  }
  tip.hidden = false; const main = tip.parentNode; tip.style.top = geo.y + 3 + "px"; tip.style.left = clamp(x - tip.offsetWidth / 2, 4, Math.max(4, main.clientWidth - tip.offsetWidth - 4)) + "px";
}
function clickBands(x) {
  const [lit] = bandsAt(x); if (!lit.length) return leaveBands(); if (lit.length === 1) { leaveBands(); return goBand(lit[0]); }
  clearTimeout(NAMED.timer); Object.assign(NAMED, { lit, x, go: 0, held: true }); showBandTip(); draw();
}
// In Explore, it's opened there. Everywhere else, only the range changes
const opensBand = () => panelOpen("ex") && !past && !watching();
function goBand(a) { const b = PLACES[ALLOC.indexOf(a)]; if (opensBand()) openBand(b); else goTo(b.lo, b.hi, 0); }
