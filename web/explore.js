// Explore: one-click views of what's on the air, the signals found there, and listening to them. The bands are in bandplan.js.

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
    if (!band.step || wide) { const p = 10 ** Math.floor(Math.log10(df)); f = Math.round(f / p) * p; }
    if (out.some(s => Math.abs(s.f - f) < Math.max((band.step || 0) / 2, df))) continue;
    out.push({ f, level: L[p], width, wide, i: p });
  }
  return out;
}
// How far off a frequency read from the plot can be: the analyzer's scale is off by up to 0.8% of the span (measured), and more in
// narrow views. A survey and a band watch correct theirs.
const scaleError = span => (span < 15e6 ? .02 : .008) * span;
// A band watch checks its scale. Then it's off by up to a point of the sweep, and for something short by some more (measured on an R3361A)
const watchError = (span, checked) => checked ? 1.5 * span / LAST : scaleError(span);
const errorAt = f => past?.filter ? f / 2e3 : picture() && !past.pair ? 2e4 : !past && watching() ? watchError(T.stop - T.start, rec.watch.ruler) : scaleError(T.stop - T.start);
// The same for what's found in this band's view, also if its first trace is still on the way. In bands with a slower sweep, the scale is
// three times better
const offHere = () => { const v = ahead() ? S : T; return scaleError(v.stop > v.start ? v.stop - v.start : band.hi - band.lo) / (band.sweep ? 3 : 1); };
// The frequencies that zooming in has found, by the view and by what's read off it there
const EXACT = {}, viewNow = () => `${T.start} ${T.stop} `, exactAt = f => T && EXACT[viewNow() + f];
// is that too much to tell the band's channels apart?
const rough = () => !!band?.step && offHere() > band.step / 2;
// then a click finds the exact one
const looksCloser = () => rough() && (SDR.on || !!band.mode);
// ---------- bands ----------
let band = null, found = [], moreBands = false;   // moreBands: the list of the rarer ones is open
function renderBands() {
  if (band) return renderBand();
  const hint = "Point at a band to read about it. 🎧 has something to listen to. The names follow the band plan of the US.", more = PLACES.filter(b => !BANDS.includes(b));
  const button = b => `<button data-band="${b.id}"><b>${b.name}</b><span>${b.range || rangeText(b.lo, b.hi, 1e3)}</span><i>${b.mode ? "🎧" : ""}</i></button>`;
  $("excard").innerHTML = `<p>Pick something to look at. The analyzer sets itself up, and the page names what it finds.</p>
    <div class="box do"><b class="lbl">You need</b>An antenna on INPUT. A piece of wire works for strong stations.</div>
    <div class="bands">${BANDS.map(button).join("")}</div>
    <details class="more" ${moreBands ? "open" : ""}><summary>${more.length} more bands</summary><div class="bands">${more.map(button).join("")}</div></details>
    <p class="hint" id="ex-about">${hint}</p>`;
  const about = e => { const b = bandNamed(e.target.closest("[data-band]")?.dataset.band); $("ex-about").textContent = b ? b.about : hint; };
  $("excard").querySelector(".more").ontoggle = e => { moreBands = e.target.open; };
  $("excard").querySelectorAll(".bands").forEach(list => { list.onmouseover = list.onfocusin = about; list.onmouseleave = about; });
}
const bandNamed = id => [...BANDS, ...PLACES].find(b => b.id === id);
// The plot goes there at once, and of several quick clicks the last one counts
let toOpen = null, opening = false;
async function openBand(b) {
  const show = b => { clearTimeout(viewTimer); if (!past) wish = { start: b.lo ?? 0, stop: b.hi ?? maxHz() }; draw(); };
  toOpen = b; show(b); if (opening) return; opening = true;
  try {
    while (toOpen) {
      const b = toOpen; toOpen = null; show(b);
      const r = await goView(b.full ? { full: true, sweep: b.sweep } : { start: b.lo, stop: b.hi, rbw: b.rbw, sweep: b.sweep });
      if (r && !toOpen) { band = b; found = []; setHold(true); renderBand(); if (SDR.on) readSdr(); }
    }
  } finally { opening = false; }
}
function renderBand() {
  const plan = WATCHES.find(w => w.id === band.id), own = !BANDS.includes(band);
  $("excard").innerHTML = `<div class="btns"><button id="ex-back">← All bands</button><button id="ex-again" title="Forget the blue trace and start collecting again">Start over</button><button id="ex-watch" title="For minutes or a whole night: what's on the air, and how busy each channel is" ${plan || own && band.mode ? "" : "hidden"}>Watch this band</button></div>
    <h3 style="margin-top:10px">${band.name}${band.full ? "" : ` <span class="hint">${band.range ?? rangeText(band.lo, band.hi, 1e3)}</span>`}</h3>
    <div class="box see"><b class="lbl">${band.see ? "What you'll see" : "Who's there"}</b>${band.see ?? band.about}</div>
    ${band.full ? "" : `<div class="ear"><span>A click</span><button data-ear="" class="${SDR.on ? "" : "on"}">${band.mode ? "plays it on PHONE" : "sets a marker"}</button><button data-ear="sdr" class="${SDR.on ? "on" : ""}" title="An SDR program on this computer plays or decodes it, and the analyzer goes on sweeping">tunes my SDR</button></div>`}
    <div id="ex-listen"></div>
    <b class="lbl2">Found so far</b><div id="ex-found"></div>
    <p class="hint">The blue trace keeps the highest level seen, so short transmissions leave a mark. ${SDR.on && !band.full ? "To tune to something that isn't listed, click it in the plot. With Shift, a click only sets a marker." : band.mode ? "To hear something that isn't listed, click it on the plot." : "Click the plot to read any point."}<span id="ex-near"> ≈ means the exact channel is found when you click.</span></p>`;
  $("ex-back").onclick = async () => {
    const from = band.id; await stopListen(); band = null; setHold(false); renderBands();
    const b = $("excard").querySelector(`[data-band="${from}"]`); if (b?.checkVisibility?.()) b.scrollIntoView({ block: "center" });
  };
  $("ex-again").onclick = async () => { await stopListen(); resetHold(); found = []; renderFound(); };
  $("ex-watch").onclick = () => { band = null; setHold(false); startBandWatch(plan); };
  renderListen(); renderFound();
}
$("excard").addEventListener("click", e => {
  const b = e.target.closest("[data-band]"), s = e.target.closest("[data-f]");
  if (b) openBand(bandNamed(b.dataset.band));
  if (s) pickSignal(+s.dataset.f);
});
function modeFor(f) { const b = usedAt(f); return b?.mode ? { mode: b.mode, rbw: b.lrbw, step: b.step ?? 25e3 } : { mode: f < 30e6 ? "am" : "fm", rbw: 30e3, step: 25e3 }; }
const listenable = f => !!usedAt(f)?.mode;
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
  $("ex-near").hidden = !looksCloser();
  for (const b of $("ex-listen").querySelectorAll("[data-sdr=prev],[data-sdr=next]")) b.disabled = found.every(odd);   // in the SDR's card
  if (!found.length) { box.innerHTML = `<p class="hint">Nothing clear of the noise yet. Give it a moment, or try a longer antenna.</p>`; return; }
  const now = SDR.on ? SDR.to : tuned;
  box.innerHTML = found.map(s => `<button class="sig ${now && Math.abs(now.from - s.f) < 1 ? "on" : ""}" data-f="${s.f}"><b>${rough() && !exactAt(s.f) ? "≈ " : ""}${fmtF(exactAt(s.f) ?? s.f)}</b><span>${odd(s) ? fmtF(+s.width.toPrecision(2)) + " wide: interference?" : (s.wide && !band.full ? fmtF(+s.width.toPrecision(2)) + " wide · " : "") + (band.full ? namesNear(s.f) : nameOf(exactAt(s.f) ?? s.f, s.wide))}</span><i>${fmtL(s.level, "dBm", 0)}</i><em>${SDR.on && !band.full ? "▶ SDR" : listenable(s.f) && !s.wide ? "▶ Listen" : ""}</em></button>`).join("");
}
setInterval(() => {
  if (past || !panelOpen("ex") || !band || !hold || !T || T.stop <= T.start || S.explore?.listening) return;
  const next = findSignals(hold, T.start, T.stop, band, S.rbw || 0).sort((a, b) => a.f - b.f), key = l => l.map(s => s.f + ":" + Math.round(s.level)).join();
  if ((key(next) !== key(found) || $("ex-near")?.hidden === looksCloser()) && !$("ex-found")?.matches(":active")) { found = next; renderFound(); draw(); }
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
// the names of the bands above the plot, and frequencies over the peaks found
function drawNames(c, g, R, xf, Y, print) {
  paintBands(c, g, R, print); c.textAlign = "center";
  const peaks = past?.survey ? past.survey.found : past?.pair ? past.pair.tags ?? [] : past?.filter ? [] : panelOpen("ex") && band && !relative() ? found : [];
  const under = tf(shown()), tips = marks.map(idx).filter(i => i != null).map(i => [g.X(i), g.tip(under[i])]);
  c.textBaseline = "bottom"; const boxes = [];
  for (const s of [...peaks].sort((a, b) => b.level - a.level)) {
    if (s.f < R.start || s.f > R.stop) continue;
    const t = s.text ?? String(+((exactAt(s.f) ?? s.f) / 1e6).toFixed(3)), w = c.measureText(t).width / 2 + 3, x = clamp(xf(s.f), g.x + w, g.x + g.w - w); let y = clamp(Y(s.level) - 4, g.y + 14, g.y + g.h);
    for (const [at, tip] of [...tips].sort((a, b) => b[1] - a[1])) if (Math.abs(at - x) < w + 5 && y > tip - 23 && y - 12 < tip) y = Math.max(tip - 23, g.y + 14);   // over the markers' numbers
    if (boxes.some(b => Math.abs(b[0] - x) < b[1] + w && Math.abs(b[2] - y) < 13)) continue;
    boxes.push([x, w, y]); c.fillStyle = s.color ?? INK; c.fillText(t, x, y);
  }
  return boxes;
}
