// Explore: one-click views of what's on the air, the signals found there, and listening to them.
const BANDS = [
  { id: "all", name: "Everything", full: true, sweep: 0.3, range: "0 – 2.6 GHz", about: "The whole range at once. A good first look at which parts are busy where you live.",
    see: "The tall spike at the far left is the analyzer itself, not a signal. Expect FM radio near 100 MHz and cell towers from about 600 MHz up." },
  { id: "am", name: "AM radio", lo: 530e3, hi: 1700e3, rbw: 10e3, sweep: 0.2, mode: "am", lrbw: 10e3, step: 10e3, base: 530e3, about: "Local talk and news. Distant stations appear after dark.",
    see: "Evenly spaced peaks, 10 kHz apart at the closest. A short antenna picks up little here: try a long wire." },
  { id: "sw", name: "Shortwave", lo: 5.8e6, hi: 12.2e6, rbw: 10e3, mode: "am", lrbw: 10e3, step: 5e3, base: 5800e3, about: "Broadcasters from around the world, best in the evening. Needs a long wire.",
    see: "Clusters of peaks near 6, 7.3, 9.6 and 11.8 MHz. Humps that come and go all over are usually noise from household electronics." },
  { id: "cb", name: "CB radio", lo: 26.9e6, hi: 27.5e6, rbw: 10e3, mode: "am", lrbw: 10e3, step: 10e3, base: 26965e3, about: "40 channels of short-range chatter. Channel 19 is the busy one.",
    see: "Mostly empty, with peaks that pop up while someone talks." },
  { id: "fm", name: "FM radio", lo: 87.5e6, hi: 108.3e6, rbw: 100e3, sweep: 0.2, mode: "fm", lrbw: 300e3, step: 200e3, base: 87.9e6, about: "The easiest signals to find and hear. Start here.",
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
const ALLOC = [
  [0.53, 1.7, "AM radio"], [3.5, 4, "80 m ham"], [5.9, 6.2, "Shortwave"], [7, 7.3, "40 m ham"], [9.4, 9.9, "Shortwave"], [11.6, 12.1, "Shortwave"], [14, 14.35, "20 m ham"], [21, 21.45, "15 m ham"], [26.965, 27.405, "CB"], [28, 29.7, "10 m ham"],
  [30, 50, "Business, police"], [50, 54, "6 m ham"], [54, 88, "TV 2–6"], [88, 108, "FM radio"], [108, 118, "Air navigation"], [118, 137, "Aircraft"], [137, 138, "Satellites"], [144, 148, "2 m ham"], [150.8, 156, "Business, police"], [156, 162, "Marine"], [162.4, 162.55, "Weather"], [174, 216, "TV 7–13"], [222, 225, "1.25 m ham"],
  [225, 400, "Military air"], [400.15, 406, "Weather balloons"], [406.1, 420, "Government"], [420, 450, "70 cm ham"], [450, 470, "Business, FRS"], [470, 608, "TV 14–36"], [617, 652, "Cell towers"], [663, 698, "Phones"], [698, 716, "Phones"], [728, 768, "Cell towers"], [777, 798, "Phones"], [824, 849, "Phones"], [851, 869, "Trunked radio"], [869, 894, "Cell towers"], [902, 928, "LoRa, ISM"], [929, 932, "Pagers"],
  [960, 1215, "Air navigation"], [1240, 1300, "23 cm ham"], [1525, 1559, "Satellites"], [1573, 1578, "GPS"], [1675, 1695, "Weather satellites"], [1710, 1780, "Phones"], [1850, 1920, "Phones"], [1930, 2000, "Cell towers"], [2110, 2200, "Cell towers"], [2320, 2345, "Satellite radio"], [2400, 2483.5, "Wi-Fi, Bluetooth"], [2496, 2690, "5G"],
];
const KNOWN = [[27.065, "CB 9, emergency"], [27.185, "CB 19, truckers"], [121.5, "Aircraft emergency"], [144.39, "APRS position reports"], [146.52, "2 m calling channel"], [156.8, "Marine 16, distress"], [162.4, "NOAA WX2"], [162.425, "NOAA WX4"], [162.45, "NOAA WX5"], [162.475, "NOAA WX3"], [162.5, "NOAA WX6"], [162.525, "NOAA WX7"], [162.55, "NOAA WX1"],
  [433.92, "Remotes and sensors"], [446, "70 cm calling channel"], [906.875, "Meshtastic default"], [1090, "Aircraft beacons"]];

// Pick separate signals out of a trace. `step`/`base` snap to a channel grid.
function findSignals(L, f0, f1, band = {}, rbw = 0, most = 15) {
  const n = L.length, df = (f1 - f0) / (n - 1), floor = [...L].sort((a, b) => a - b)[Math.floor(n / 4)];
  const used = new Uint8Array(n), order = L.map((v, i) => i).sort((a, b) => L[b] - L[a]), out = [];
  const skip = Math.max(20 * rbw, 6 * df);   // the analyzer's own spike at 0 Hz
  for (const p of order) {
    if (out.length >= most || L[p] < floor + 10) break;
    if (used[p] || f0 + p * df < skip) continue;
    // a peak counts only if the level falls clearly on both sides before meeting a stronger one
    let a = p, b = p, slope = false;
    while (a > 0 && L[a] > L[p] - 5) { a--; if (used[a]) { slope = true; break; } }
    while (!slope && b < n - 1 && L[b] > L[p] - 5) { b++; if (used[b]) { slope = true; break; } }
    if (slope) { used[p] = 1; continue; }
    while (a > 0 && !used[a - 1] && L[a] > Math.max(L[p] - 10, floor + 4)) a--;
    while (b < n - 1 && !used[b + 1] && L[b] > Math.max(L[p] - 10, floor + 4)) b++;
    used.fill(1, a, b + 1);
    const width = (b - a) * df, wide = width > 1.5e6;
    let f = f0 + (a + b) / 2 * df;
    if (band.step && !wide) f = band.base + Math.round((f - band.base) / band.step) * band.step;
    if (!band.step) { const p = 10 ** Math.floor(Math.log10(df)); f = Math.round(f / p) * p; }
    if (out.some(s => Math.abs(s.f - f) < Math.max((band.step || 0) / 2, df))) continue;
    out.push({ f, level: L[p], width, wide, i: p });
  }
  return out;
}
function nameOf(f, wide) {
  const m = f / 1e6, k = !wide && KNOWN.find(k => Math.abs(k[0] - m) < 0.004); if (k) return k[1];
  const a = ALLOC.find(a => m >= a[0] && m <= a[1]); return a ? a[2] : "";
}

// How far off a frequency read from the plot can be: the analyzer's scale is off by up to 0.8% of the span (measured), and more in
// narrow views. A survey and a band watch correct theirs.
const scaleError = span => (span < 15e6 ? .02 : .008) * span;
const errorAt = f => past?.filter ? f / 2e3 : picture() && !past.pair ? 2e4 : !past && watching() ? 1e4 : scaleError(T.stop - T.start);
// The same for what's found in this band's view. In bands with a slower sweep, the scale is three times better
const offHere = () => scaleError(T.stop > T.start ? T.stop - T.start : band.hi - band.lo) / (band.sweep ? 3 : 1);
// The frequencies that zooming in has found, by the view and by what's read off it there
const EXACT = {}, viewNow = () => `${T.start} ${T.stop} `, exactAt = f => T && EXACT[viewNow() + f];
// is that too much to tell the band's channels apart?
const rough = () => !!band?.step && offHere() > band.step / 2;
// Which band something read off the plot belongs to. Two if it could be either, nothing if it's anyone's guess. In wide views, frequencies are always too high.
function namesNear(f) {
  const span = T.stop - T.start, sharp = picture() && !past.pair, off = errorAt(f), hi = span > 1e8 && !sharp ? f : f + off;
  if (off < 4e3) return nameOf(f);
  const names = [...new Set(ALLOC.filter(a => a[1] * 1e6 >= f - off && a[0] * 1e6 <= hi).map(a => a[2]))];
  return names.length > 2 ? "" : names.join(" or ");
}

// ---------- bands ----------
let band = null, found = [];
function renderBands() {
  if (band) return renderBand();
  const hint = "Point at a band to read about it. 🎧 has something to listen to. The names follow the band plan of the US and the Americas.";
  $("excard").innerHTML = `<p>Pick something to look at. The analyzer sets itself up, and the page names what it finds.</p>
    <div class="box do"><b class="lbl">You need</b>An antenna on INPUT. A piece of wire works for strong stations.</div>
    <div class="bands">${BANDS.map(b => `<button data-band="${b.id}"><b>${b.name}</b><span>${b.range || `${fmtF(b.lo)} – ${fmtF(b.hi)}`}</span><i>${b.mode ? "🎧" : ""}</i></button>`).join("")}</div>
    <p class="hint" id="ex-about">${hint}</p>`;
  const about = e => { const b = BANDS.find(b => b.id === e.target.closest("[data-band]")?.dataset.band); $("ex-about").textContent = b ? b.about : hint; };
  const list = $("excard").querySelector(".bands"); list.onmouseover = list.onfocusin = about; list.onmouseleave = about;
}
async function openBand(b) {
  const r = await goView(b.full ? { full: true, sweep: b.sweep } : { start: b.lo, stop: b.hi, rbw: b.rbw, sweep: b.sweep });
  if (!r) return;
  band = b; found = []; setHold(true); renderBand(); if (SDR.on) readSdr();
}
function renderBand() {
  const on = S.explore?.listening;
  $("excard").innerHTML = `<div class="btns"><button id="ex-back">← All bands</button><button id="ex-again" title="Forget the blue trace and start collecting again">Start over</button><button id="ex-watch" title="For minutes or a whole night: what's on the air, and how busy each channel is" ${WATCHES.some(w => w.id === band.id) ? "" : "hidden"}>Watch this band</button></div>
    <h3 style="margin-top:10px">${band.name}</h3>
    <div class="box see"><b class="lbl">What you'll see</b>${band.see}</div>
    ${band.full ? "" : `<div class="ear"><span>A click</span><button data-ear="" class="${SDR.on ? "" : "on"}">${band.mode ? "plays it on PHONE" : "sets a marker"}</button><button data-ear="sdr" class="${SDR.on ? "on" : ""}" title="An SDR program on this computer plays or decodes it, and the analyzer goes on sweeping">tunes my SDR</button></div>`}
    <div id="ex-listen"></div>
    <b class="lbl2">Found so far</b><div id="ex-found"></div>
    <p class="hint">The blue trace keeps the highest level seen, so short transmissions leave a mark. ${SDR.on && !band.full ? "To tune to something that isn't listed, click it in the plot. With Shift, a click only sets a marker." : band.mode ? "To hear something that isn't listed, click it on the plot." : "Click the plot to read any point."}${rough() && (SDR.on || band.mode) ? " ≈ means the exact channel is found when you click." : ""}</p>`;
  $("ex-back").onclick = async () => { await stopListen(); band = null; setHold(false); renderBands(); };
  $("ex-again").onclick = async () => { await stopListen(); resetHold(); found = []; renderFound(); };
  $("ex-watch").onclick = () => { const w = WATCHES.find(w => w.id === band.id); band = null; setHold(false); startBandWatch(w); };
  renderListen(); renderFound();
}
$("excard").addEventListener("click", e => {
  const b = e.target.closest("[data-band]"), s = e.target.closest("[data-f]");
  if (b) openBand(BANDS.find(x => x.id === b.dataset.band));
  if (s) pickSignal(+s.dataset.f);
});
function modeFor(f) { const b = BANDS.find(b => b.mode && f >= b.lo && f <= b.hi); return b ? { mode: b.mode, rbw: b.lrbw, step: b.step } : { mode: f < 30e6 ? "am" : "fm", rbw: 30e3, step: 25e3 }; }
function listenable(f) { return BANDS.some(b => b.mode && f >= b.lo && f <= b.hi); }
function pickSignal(f) {
  const s = SDR.on && !band.full && found.find(s => s.f === f); if (s) return sendFound(s);
  if (listenable(f)) return listenTo(f);
  if (!T || T.stop <= T.start) return;
  setMark({ f });
}
// much wider than this band's channels: not a station
const odd = s => !!band?.step && s.width > Math.max(8 * band.step, 6 * (band.hi - band.lo) / 700, 5 * (band.rbw || 0));
function renderFound() {
  const box = $("ex-found"); if (!box || !band || box.matches(":active")) return;   // not under a finger that's clicking
  if (!found.length) { box.innerHTML = `<p class="hint">Nothing clear of the noise yet. Give it a moment, or try a longer antenna.</p>`; return; }
  const now = SDR.on ? SDR.to : tuned;
  box.innerHTML = found.map(s => `<button class="sig ${now && Math.abs(now.from - s.f) < 1 ? "on" : ""}" data-f="${s.f}"><b>${rough() && !exactAt(s.f) ? "≈ " : ""}${fmtF(exactAt(s.f) ?? s.f)}</b><span>${odd(s) ? fmtF(+s.width.toPrecision(2)) + " wide: interference?" : (s.wide && !band.full ? fmtF(+s.width.toPrecision(2)) + " wide · " : "") + (band.full ? namesNear(s.f) : nameOf(exactAt(s.f) ?? s.f, s.wide))}</span><i>${fmtL(s.level, "dBm", 0)}</i><em>${SDR.on && !band.full ? "▶ SDR" : listenable(s.f) && !s.wide ? "▶ Listen" : ""}</em></button>`).join("");
}
setInterval(() => {
  if (past || !panelOpen("ex") || !band || !hold || !T || T.stop <= T.start || S.explore?.listening) return;
  const next = findSignals(hold, T.start, T.stop, band, S.rbw || 0).sort((a, b) => a.f - b.f), key = l => l.map(s => s.f + ":" + Math.round(s.level)).join();
  if (key(next) !== key(found) && !$("ex-found")?.matches(":active")) { found = next; renderFound(); draw(); }
}, 1000);

// ---------- listen ----------
let tuned = null, volume = "min", tuning = false;
async function listenTo(f, exact) {
  if (tuning) return; tuning = true;
  const m = modeFor(f), was = tuned;
  tuned = { f, mode: (tuned && Math.abs(tuned.f - f) < 1e6 ? tuned.mode : m.mode), rbw: m.rbw, step: m.step };
  const seek = !exact && rough() ? { seek: offHere(), step: band.step, base: band.base } : {};
  const r = await setup("listen", { freq: f, mode: tuned.mode, rbw: tuned.rbw, volume, ...seek });
  tuning = false;
  if (!r) tuned = was; else { tuned.from = f; tuned.f = r.freq; }
  renderListen(); renderFound();
}
async function stopListen() {
  if (!S.explore?.listening && !tuned) return;
  pcStop(); await setup("listen_stop"); tuned = null; renderListen(); renderFound();
}
function renderListen() {
  const box = $("ex-listen"); if (!box) return; if (SDR.on && !band.full) { box.innerHTML = sdrCard(); return; }
  if (!tuned) { box.innerHTML = ""; return; }
  const name = nameOf(tuned.f);
  box.innerHTML = `<div class="radio"><div class="hint">Listening on the analyzer's PHONE jack</div>
    <div class="dial"><button data-r="down" title="One channel down">◀</button><div><b>${fmtF(tuned.f)}</b><span>${name || "&nbsp;"}</span></div><button data-r="up" title="One channel up">▶</button></div>
    <div class="meter"><div id="ex-lvl"></div></div><div class="hint" id="ex-lvltxt">&nbsp;</div>
    <div class="btns">${[["min", "Quiet"], ["mid", "Medium"], ["max", "Loud"]].map(([v, t]) => `<button data-vol="${v}" class="${v === volume ? "on" : ""}">${t}</button>`).join("")}
      <span style="width:8px"></span>${["fm", "am"].map(m => `<button data-mode="${m}" class="${m === tuned.mode ? "on" : ""}">${m.toUpperCase()}</button>`).join("")}</div>
    <div class="btns"><button data-r="prev" ${found.length ? "" : "disabled"}>Previous found</button><button data-r="next" ${found.length ? "" : "disabled"}>Next found</button><button data-r="stop" class="primary">Stop</button></div>
    <p class="hint">Plug headphones or a small speaker into <b>PHONE</b>. Set the volume before you put headphones on. The plot now shows this one frequency over time.</p>
    <div class="btns"><button data-pc="1" class="${pc ? "on" : ""}">${pc ? "Stop playing through this computer" : "Play through this computer"}</button></div>
    ${pc ? `<div class="row"><label for="pc-in">Input</label><select id="pc-in"></select></div><div class="row"><label for="pc-vol">Volume</label><input id="pc-vol" type="range" min="0" max="1" step="0.01" value="${pc.gain.gain.value}"></div>` : ""}
    <p class="hint" id="pc-msg">${pc ? "" : "For this, run a cable from PHONE to the computer's <b>line in</b>."}</p></div>`;
  if (pc) showInputs();
}
// PHONE → cable → line in → this page → the computer's speakers
let pc = null;
async function pcStart(id) {
  pcStop();
  const off = { echoCancellation: false, noiseSuppression: false, autoGainControl: false };
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { ...off, ...(id ? { deviceId: { exact: id } } : {}) } });
    const ac = new AudioContext(), src = ac.createMediaStreamSource(stream), split = ac.createChannelSplitter(2), gain = ac.createGain(), meter = ac.createAnalyser();
    // the analyzer's sound is mono and arrives on one side only: mix both sides and play that everywhere
    gain.channelCount = 1; gain.channelCountMode = "explicit"; gain.gain.value = 0.3;
    src.connect(split); split.connect(gain, 0); split.connect(gain, 1); gain.connect(ac.destination); src.connect(meter);
    pc = { stream, ac, gain, meter, loud: 0 }; await ac.resume();
    pc.timer = setInterval(() => {
      const b = new Float32Array(meter.fftSize); meter.getFloatTimeDomainData(b);
      const peak = b.reduce((m, v) => Math.max(m, Math.abs(v)), 0); pc.loud = pc.loud * 0.8 + (peak > 0.98 ? 0.2 : 0);
      pc.peak = Math.max(peak, (pc.peak || 0) * 0.9); const m = $("pc-msg"); if (!m) return;
      m.textContent = pc.loud > 0.3 ? "Distorted: the input level is too high. Lower the line-in level in your computer's sound settings." : pc.peak < 0.002 ? "No sound arriving. Is the right input chosen, and the cable in line in?" : "Playing.";
    }, 250);
  } catch (e) { pc = null; renderListen(); $("pc-msg").textContent = e.name === "NotAllowedError" ? "The browser blocked the audio input. Allow the microphone for this page and try again." : "Can't open an audio input: " + e.message; return; }
  renderListen();
}
function pcStop() { if (!pc) return; clearInterval(pc.timer); pc.stream.getTracks().forEach(t => t.stop()); pc.ac.close(); pc = null; }
async function showInputs() {
  const now = pc.stream.getAudioTracks()[0].getSettings().deviceId, list = (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === "audioinput"), sel = $("pc-in"); if (!sel) return;
  sel.replaceChildren(...list.map(d => new Option(d.label || "Audio input", d.deviceId, false, d.deviceId === now)));
  sel.onchange = () => pcStart(sel.value); $("pc-vol").oninput = e => { pc.gain.gain.value = +e.target.value; };
}
$("excard").addEventListener("click", async e => {
  const b = e.target.closest("[data-r],[data-vol],[data-mode],[data-pc]"); if (!b || !tuned) return;
  if (b.dataset.pc) { if (pc) { pcStop(); renderListen(); } else await pcStart(); return; }
  if (b.dataset.vol) { volume = b.dataset.vol; await act("sound", { volume }); return renderListen(); }
  if (b.dataset.mode) { tuned.mode = b.dataset.mode; await act("sound", { mode: tuned.mode }); return renderListen(); }
  const r = b.dataset.r;
  if (r === "stop") return stopListen();
  if (r === "up" || r === "down") return listenTo(tuned.f + (r === "up" ? 1 : -1) * tuned.step, true);
  const list = found.filter(s => !s.wide && listenable(s.f)); if (!list.length) return;
  listenTo(r === "next" ? (list.find(s => s.f > tuned.from + 1) || list[0]).f : ([...list].reverse().find(s => s.f < tuned.from - 1) || list[list.length - 1]).f);
});
onPlotClick = (i, more) => {
  const sdr = SDR.on && !band?.full; if (more || !panelOpen("ex") || !band || !sdr && !band.mode || isZero()) return false;
  // clicking near a found signal means that signal
  const near = found.find(s => Math.abs(s.f - freqAt(i)) < Math.max(s.width, (T.stop - T.start) / 100));
  const f = near ? near.f : band.step ? band.base + Math.round((freqAt(i) - band.base) / band.step) * band.step : exactly(i);
  if (sdr) sendFound(near ?? { f }); else listenTo(f);
  return true;
};
function afterTrace() {
  showTime(); showWatch(); lookAgain();
  const m = $("ex-lvl"); if (!m || !tuned || T.stop > T.start) return;
  const avg = T.levels.reduce((a, b) => a + b, 0) / T.levels.length;
  m.style.width = Math.max(0, Math.min(100, (avg + 90) / 70 * 100)) + "%";
  $("ex-lvltxt").textContent = "Signal " + fmtL(avg, "dBm", 0) + (avg < -70 ? ": weak, expect noise" : avg < -50 ? ": usable" : ": strong");
}
// who uses which part of the spectrum, in a line above the plot, and frequencies over the peaks found
function drawNames(c, g, R, xf, Y) {
  c.font = "11px system-ui, sans-serif"; c.textAlign = "center"; c.textBaseline = "top";
  let right = -1;
  for (const [a, b, name] of ALLOC) {
    if (b * 1e6 <= R.start || a * 1e6 >= R.stop) continue;
    const x0 = Math.max(g.x, xf(a * 1e6)), x1 = Math.min(g.x + g.w, xf(b * 1e6)), w = c.measureText(name).width, mid = (x0 + x1) / 2;
    c.fillStyle = "#1d2931"; c.fillRect(x0, g.y - 15, Math.max(1, x1 - x0 - 1), 13);
    if (x1 - x0 < w + 4 || mid - w / 2 < right) continue;
    c.fillStyle = DIM; c.fillText(name, mid, g.y - 14); right = mid + w / 2 + 4;
  }
  const peaks = past?.survey ? past.survey.found : past?.pair ? past.pair.tags ?? [] : past?.filter ? [] : panelOpen("ex") && band && !relative() ? found : [];
  const under = tf(shown()), tips = marks.map(idx).filter(i => i != null).map(i => [g.X(i), g.tip(under[i])]);
  c.textBaseline = "bottom"; const boxes = [];
  for (const s of [...peaks].sort((a, b) => b.level - a.level)) {
    if (s.f < R.start || s.f > R.stop) continue;
    const t = s.text ?? String(+((exactAt(s.f) ?? s.f) / 1e6).toFixed(3)), w = c.measureText(t).width / 2 + 3, x = clamp(xf(s.f), g.x + w, g.x + g.w - w); let y = clamp(Y(s.level) - 4, g.y + 14, g.y + g.h);
    for (const [at, tip] of tips) if (Math.abs(at - x) < w + 5 && y > tip - 23 && y - 12 < tip) y = Math.max(tip - 23, g.y + 14);   // over the marker's number
    if (boxes.some(b => Math.abs(b[0] - x) < b[1] + w && Math.abs(b[2] - y) < 13)) continue;
    boxes.push([x, w, y]); c.fillStyle = s.color ?? INK; c.fillText(t, x, y);
  }
}
