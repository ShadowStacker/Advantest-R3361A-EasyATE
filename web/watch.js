// The band watch: what was on the air in a band, when, and how busy each channel was. The program does the watching, see
// src/watch.rs, and the counting, see src/activity.rs. A watch is a recording of the waterfall, so any recording can be counted,
// and what the waterfall has in memory too. The results are in the side panel, and in a strip below the plot.
const FIRST = 12, HEARD = 60;   // channels and transmissions that are listed before someone wants more
// `source`: what the results are about, and `at`: what was asked for. `only`: near this frequency. `over`: under the mouse
const BW = { data: null, at: "", source: "", memory: false, only: null, margin: 10, all: false, heard: HEARD, reading: false, trouble: "", past: [], bars: [], over: null };
const WATCH_RUNS = "The band watch is running. Stop it before you change the settings.";
const watching = () => !!rec.watch;

// Channels: what they're called, and where they are in MHz
const every = (n, from, by, first = 1, end = "") => Array.from({ length: n }, (_, i) => [first + i + end, +(from + i * by).toFixed(4)]);
const CB_KHZ = [965, 975, 985, 1005, 1015, 1025, 1035, 1055, 1065, 1075, 1085, 1105, 1115, 1125, 1135, 1155, 1165, 1175, 1185, 1205, 1215, 1225, 1255, 1235, 1245];
// What there is to watch, on top of what the explorer knows about these bands. `raster`: evenly spaced channels, as the middle of
// the first one and how far it is to the next. `usual`: what's mostly heard at a frequency
const WATCHES = [
  { id: "ism", width: 250e3, raster: [902.125e6, 250e3], bursts: true, word: "slot", channels: every(104, 902.125, .25), reach: 65e3,
    usual: [[906.875, "LongFast"], [913.125, "MediumFast"], [914.875, "MediumSlow"], [918.875, "ShortFast"], [920.625, "ShortSlow"], [902.6875, "LongModerate"], [908.75, "LongTurbo"], [925.25, "MediumTurbo"], [926.75, "ShortTurbo"], [910.525, "MeshCore"], ...every(8, 903.9, .2).map(c => [c[1], "LoRaWAN"]), ...every(7, 903.875, .25).map(c => [c[1], "or LoRaWAN"])],
    about: "Mesh radios, smart meters and other gadgets. Shows which of the 104 Meshtastic slots are in use, how busy they are, and which ones are silent.",
    note: "A LoRa radio hears signals that are 50 dB weaker than the weakest ones here. So a slot that's silent here can still be busy for your node." },
  { id: "wifi", width: 18e6, bursts: true, word: "Wi-Fi channel", usual: [[2402, "Bluetooth"], [2426, "Bluetooth"], [2480, "Bluetooth"]], reach: 1e6, about: "How busy the Wi-Fi channels are. Bluetooth and the microwave oven show up as well." },
  { id: "433", name: "Remotes, 433 MHz", lo: 433.05e6, hi: 434.8e6, rbw: 30e3, width: 100e3, bursts: true, usual: [[433.92, "where most are"]], reach: 6e4, about: "Weather sensors, doorbells, garage remotes. Each one is on the air for a fraction of a second." },
  { id: "315", name: "Remotes, 315 MHz", lo: 314e6, hi: 316e6, rbw: 30e3, width: 100e3, bursts: true, usual: [[315, "where most are"]], reach: 6e4, about: "Car keys, garage remotes and tire sensors, mostly in North America." },
  { id: "frs", name: "FRS / GMRS 1–7, 15–22", lo: 462.5e6, hi: 462.775e6, width: 12.5e3, raster: [462.55e6, 12.5e3], word: "channel", channels: [...every(7, 462.5625, .025), ...every(8, 462.55, .025, 15)], about: "Which channels the walkie-talkies around you use, and when." },
  { id: "frs2", name: "FRS / GMRS 8–14", lo: 467.5e6, hi: 467.775e6, rbw: 10e3, width: 12.5e3, raster: [467.55e6, 12.5e3], word: "channel", channels: [...every(7, 467.5625, .025, 8), ...every(8, 467.55, .025, 15, "R")], about: "The low-power channels of the walkie-talkies. The ones with an R are where GMRS repeaters listen." },
  { id: "cb", rbw: 3e3, width: 10e3, raster: [26.965e6, 10e3], word: "channel", channels: [...CB_KHZ, ...every(15, 1265, 10).map(c => c[1])].map((k, i) => [`${i + 1}`, +(26 + k / 1e3).toFixed(3)]), usual: [[27.065, "emergency"], [27.185, "truckers"]], reach: 2e3,
    about: "When the 40 channels are in use. They can be silent for hours, and full of far-away voices when the band is open." },
  { id: "marine", width: 16e3, raster: [156.05e6, 25e3], word: "channel", channels: [...every(28, 156.05, .05), ...every(29, 156.025, .05, 60)], usual: [[156.8, "distress"], [156.525, "digital calls"]], reach: 5e3, about: "Which channels the boats and harbors around you use." },
  { id: "air", width: 8e3, usual: [[121.5, "Emergency"]], reach: 2e4, about: "When pilots and towers talk, and on which frequencies. One that's always on is recorded weather, or interference." },
  { id: "2m", width: 16e3, usual: [[144.39, "APRS"], [146.52, "Calling"]], reach: 6e3, about: "When the repeaters around you are in use, and which ones." },
  { id: "70cm", width: 16e3, usual: [[433.92, "Remotes"], [446, "Calling"]], reach: 5e4, about: "Repeaters, handhelds, digital voice, and remotes at 433.9 MHz." },
  { id: "sw", width: 8e3, about: "Stations come and go with the time of day. A watch from noon to midnight shows when each one gets through." },
].map(w => ({ ...BANDS.find(b => b.id === w.id), ...w }));
// the one a range belongs to: the narrowest that isn't much smaller than the range
const planAt = (start, stop) => WATCHES.filter(w => (start + stop) / 2 > w.lo && (start + stop) / 2 < w.hi && stop - start < 1.1 * (w.hi - w.lo)).sort((a, b) => a.hi - a.lo - b.hi + b.lo)[0];
const planNow = () => BW.data && planAt(BW.data.start, BW.data.stop);

// ---------- what the results are about ----------
// a recording that's open, or the watch that's running, or what the waterfall has in memory, if someone wants that
const sourceNow = () => tape ? "tape " + tape : rec.watch ? "watch " + rec.name : BW.memory ? "memory" : "";
function sourceChanged() {
  const s = sourceNow(); if (s === BW.source) return;
  Object.assign(BW, { source: s, data: null, at: "", only: null, all: false, heard: HEARD, trouble: "", over: null }); showStrip(); renderBandWatch(); followActivity();
}
// The recording of a watch knows its range and its channels. For another one, it's the range that's in the plot
function activityUrl(log = BW.heard, only = BW.only) {
  if (!T || !BW.source || !tape && !rec.watch && (picture() || isZero())) return null;
  const name = tape || (rec.watch ? rec.name : ""), plan = planAt(T.start, T.stop), q = [];
  if (name) q.push("rec=" + encodeURIComponent(name));
  if (!rec.watch || tape) q.push(`start=${T.start}`, `stop=${T.stop}`, `width=${plan?.width ?? 0}`, `bursts=${plan?.bursts ? 1 : 0}`);
  q.push("margin=" + BW.margin, "log=" + log); if (only != null) q.push("only=" + only);
  return "/api/activity?" + q.join("&");
}
// Ask for the results: again and again while something can be added, and otherwise once. Not if nobody would see them.
async function followActivity() {
  sourceChanged();
  const url = activityUrl(), grows = !tape || tape === rec.name; if (!url || BW.reading || !grows && url === BW.at || !panelOpen("bw") && !rec.watch && !BW.data?.watch && !BW.named) return;
  const source = BW.source, slow = setTimeout(() => { if ($("bw-verdict")) put($("bw-verdict"), "Counting…"); }, 500); BW.reading = true;   // it's a second for three hours
  try { const j = await api(url); if (source === BW.source) { Object.assign(BW, { data: j, at: url, trouble: "" }); j.places.forEach(describe); } }
  catch (e) { if (source === BW.source) { BW.at = url; BW.trouble = e.message; } }
  finally { BW.reading = false; clearTimeout(slow); }
  if (source !== BW.source || !grows && url !== activityUrl()) return followActivity();   // something else is wanted by now
  showStrip(); fillBandWatch(); draw(); scanSdr();
}
setInterval(followActivity, 1000);

// ---------- starting and stopping ----------
// `plan`: one of WATCHES. Without one, it's what the plot shows
async function startBandWatch(plan) {
  if (atWork()) return;
  let ask = plan && { start: plan.lo, stop: plan.hi, rbw: plan.rbw, sweep: plan.sweep };
  if (!plan) { await goWherePlotIs(); const b = bandAt((S.start + S.stop) / 2); plan = planAt(S.start, S.stop) ?? { name: b && S.stop - S.start < 1.5e6 * (b[1] - b[0]) ? b[2] : rangeOf(S) }; }
  await showPanel("bw");
  await startCheck({ do: "watch", name: plan.name, ...ask, width: plan.width ?? 0, raster: plan.raster, bursts: !!plan.bursts });
}
async function watchBegun() {
  leavePast(); wish = null; clearMarks(); showRec(await api("/api/recording")); BW.memory = false; if (!fallOpen()) showFall(true); if (!running) setRunning(true);
  log("The watch goes on when you close this page, until you stop it or quit EasyATE. Make sure that the computer doesn't go to sleep.");
}
async function stopBandWatch() {
  const { name, watch, started } = rec; let went = "";
  if (watch.own) showBusy("Putting your settings back…");
  try { await recordings({ do: "stop" }); } catch (e) { went = e.message; } finally { showBusy(null); }
  await refreshSettings(); const r = (await recordings()).list.find(r => r.name === name);
  if (r) await openTape(r); else sourceChanged();
  log(went || (r ? `Saved, ${lasted(r.last - r.first)}. It's in the list of recordings.` : `Nothing was recorded in ${lasted(clockNow() - started)}.`), !!went);
}

// ---------- names and numbers ----------
const percent = v => v ? +(100 * v).toPrecision(2) + "%" : "0%";
// without the test signal, the frequencies are as the analyzer tells them
const about = () => BW.data.watch?.ruler ? "" : "≈ ";
const capital = s => s[0].toUpperCase() + s.slice(1);
// a round number, not further away than half of `by`
const even = (f, by) => { const p = 10 ** Math.floor(Math.log10(by)), s = [5, 2, 1].find(n => n * p <= by) * p; return Math.round(f / s) * s; };
// What a place is. `at`: its frequency, or that of its channel, and `fine` the same without rounding. `sure`: it's known which channel that is. `label`: what the channel is called, or null. `usual`: what's mostly heard
// there. `lo`, `hi`: from where to where it goes
function describe(p) {
  const d = BW.data, plan = planNow(), raster = d.watch?.raster, middle = raster && p.channel != null ? raster[0] + p.channel * raster[1] : null, off = f => Math.abs(f - p.f);
  const u = (plan?.usual ?? []).map(([mhz, what]) => ({ f: mhz * 1e6, what })).filter(u => off(u.f) <= plan.reach).sort((a, b) => off(a.f) - off(b.f))[0], own = u && (middle == null || Math.abs(u.f - middle) > 1e3 && off(u.f) < off(middle));
  const on = middle != null && !own, wifi = plan?.id === "wifi" && p.width > 8e6 && p.width < 3e7 ? Math.round((p.f / 1e6 - 2407) / 5) : 0;   // `own`: it has a frequency of its own, between the channels
  // how exactly it's known. Above 300 MHz, the analyzer is off by 10 kHz here and there
  const by = (d.stop - d.start) / LAST, sure = !!d.watch?.ruler, rough = Math.max(by / 2, !sure ? 4e-3 * (d.stop - d.start) : d.start > 3e8 ? 5e3 : 0), used = usedAt(p.f), grid = sure && !raster && used?.step > 4 * by && used;
  const known = on ? middle : wifi > 0 && wifi < 14 ? (2407 + 5 * wifi) * 1e6 : own && off(u.f) < 2 * rough ? u.f : grid ? grid.base + Math.round((p.f - grid.base) / grid.step) * grid.step : null;
  p.sure = known != null; p.fine = known ?? p.f; p.at = known ?? even(p.f, 2 * rough);
  p.label = on ? plan?.channels?.find(c => Math.abs(c[1] * 1e6 - middle) < 1e3)?.[0] ?? null : wifi > 0 && wifi < 14 ? `${wifi}` : null;
  p.usual = !plan ? nameOf(p.f, p.width > 1.5e6) : on ? plan.usual?.find(u => Math.abs(u[0] * 1e6 - middle) < 1e3)?.[1] ?? "" : p.label == null && u?.what || "";
  const wide = on ? d.watch.width : p.label != null ? plan.width : p.width; p.lo = p.at - wide / 2; p.hi = p.at + wide / 2;
  p.name = p.label != null ? `${capital(plan.word)} ${p.label}` : ""; p.where = about() + +(p.at / 1e6).toFixed(4) + " MHz";
}
const nameOfPlace = p => [p.name, p.usual].filter(Boolean).join(", ");
const finished = () => !!tape && tape !== rec.name, isOn = p => p.on && !finished();
function picked() {
  if (BW.only == null || !BW.data) return null; const by = Math.max(BW.data.watch?.width ?? 0, (BW.data.stop - BW.data.start) / 100);
  return BW.data.places.filter(p => Math.abs(p.f - BW.only) < by).sort((a, b) => Math.abs(a.f - BW.only) - Math.abs(b.f - BW.only))[0] ?? null;
}
// the channels of the band that are in the range
const channelsIn = d => d.watch?.raster ? planNow()?.channels?.filter(([, m]) => m * 1e6 > d.start && m * 1e6 < d.stop) : null;
// 1, 2, 3, 5 → 1–3, 5
function runs(labels) {
  const out = [], next = (a, b) => parseInt(b) === parseInt(a) + 1 && isNaN(a) === isNaN(b);   // "15R" doesn't go on after "14"
  labels.forEach((l, i) => { if (i && next(labels[i - 1], l)) out.at(-1).push(l); else out.push([l]); });
  return out.map(r => r.length > 2 ? `${r[0]}–${r.at(-1)}` : r.join(", ")).join(", ");
}
const timeOf = t => today(t) ? hms(t) : `${dayOf(t)}, ${hms(t)}`;
// it's seen only once per sweep
function howLong(e) { const d = BW.data.watched / Math.max(1, BW.data.sweeps), ms = e.to - e.from + d; return e.sweeps < 2 ? `under ${(Math.ceil(2 * d / 100) / 10).toFixed(1)} s` : ms < 1e4 ? (ms / 1e3).toFixed(1) + " s" : lasted(ms); }

// ---------- the strip below the plot ----------
const busyMap = $("busymap"), stripOpen = () => !$("busy").hidden;
// Channels can be in use for hours, or for a second a day. This makes both visible, and has a zero
const tall = share => Math.cbrt(Math.min(1, share));
function showStrip() { $("busy").hidden = !BW.data || !!picture() || !T || isZero(); }
function paintStrip(c, g, R, top, h) {
  const xf = f => g.x + g.w * (f - R.start) / (R.stop - R.start), base = top + h - 1, high = h - 14, sel = picked(), bars = [];
  c.font = "10px system-ui, sans-serif"; c.textBaseline = "middle"; c.textAlign = "right"; c.lineWidth = 1; c.strokeStyle = GRID; c.fillStyle = DIM; c.beginPath();
  for (const [v, text] of [[1, "100%"], [.1, "10%"], [.01, "1%"]]) { const y = Math.round(base - high * tall(v)) + .5; c.moveTo(g.x, y); c.lineTo(g.x + g.w, y); c.fillText(text, g.x - 5, y); }
  c.stroke(); c.strokeStyle = "#39434c"; c.beginPath(); c.moveTo(g.x, base + .5); c.lineTo(g.x + g.w, base + .5); c.stroke();
  c.save(); c.beginPath(); c.rect(g.x, top, g.w, h); c.clip();
  for (const p of BW.data.places.filter(p => p.hi > R.start && p.lo < R.stop).sort((a, b) => b.busy - a.busy)) {
    const w = Math.max(3, xf(p.hi) - xf(p.lo) - 1), x = xf(p.at) - w / 2, y = base - Math.max(2, high * tall(p.busy));
    c.globalAlpha = sel && sel !== p ? .35 : 1; c.fillStyle = LIVE; c.beginPath(); c.roundRect(x, y, w, base - y, [Math.min(2, w / 2), Math.min(2, w / 2), 0, 0]); c.fill(); bars.push({ p, x, w, y });
    if (isOn(p)) { c.fillStyle = "#fff"; c.fillRect(x, y, w, 2); }   // it's there right now
  }
  c.globalAlpha = 1; c.textAlign = "center"; c.textBaseline = "bottom"; c.fillStyle = INK; const taken = [];
  for (const { p, x, w, y } of bars) {
    const text = String(p.label ?? (planNow()?.channels ? "" : +(p.at / 1e6).toFixed(R.stop - R.start > 5e7 ? 0 : 3))), half = c.measureText(text).width / 2 + 3, at = clamp(x + w / 2, g.x + half, g.x + g.w - half);
    if (!text || taken.some(t => Math.abs(t[0] - at) < t[1] + half)) continue; taken.push([at, half]); c.fillText(text, at, y - 1);
  }
  c.restore(); return bars;
}
function drawStrip() {
  if (!stripOpen() || !geo || !BW.data) return;
  const r = busyMap.getBoundingClientRect(), d = busyMap.ownerDocument.defaultView.devicePixelRatio || 1, w = Math.round(r.width * d), h = Math.round(r.height * d); if (!w || !h) return;
  if (busyMap.width !== w || busyMap.height !== h) { busyMap.width = w; busyMap.height = h; }
  const c = busyMap.getContext("2d"); c.setTransform(d, 0, 0, d, 0, 0); c.fillStyle = BACK; c.fillRect(0, 0, r.width, r.height);
  BW.bars = paintStrip(c, geo, range(), 0, r.height);
  if (hover != null && !drag) { c.fillStyle = "#ffffff30"; c.fillRect(Math.round(geo.X(hover)), 0, 1, r.height); }
  const p = BW.over; if (!p || !BW.data.places.includes(p.p)) return;
  const text = [p.p.where, nameOfPlace(p.p), percent(p.p.busy) + " busy", `${p.p.times} ×`, `up to ${fmtL(p.p.level, "dBm", 0)}`].filter(Boolean).join("   ");
  c.font = "11.5px system-ui, sans-serif"; const wide = c.measureText(text).width + 14, x = p.at + 14 + wide > geo.x + geo.w ? Math.max(2, p.at - 12 - wide) : p.at + 14;
  c.fillStyle = "#15191dee"; c.strokeStyle = "#45515c"; c.beginPath(); c.roundRect(x + .5, 3.5, wide, 20, 3); c.fill(); c.stroke(); c.fillStyle = INK; c.textAlign = "left"; c.textBaseline = "middle"; c.fillText(text, x + 7, 14);
}
const barAt = x => BW.bars.filter(b => x > b.x - 4 && x < b.x + b.w + 4).sort((a, b) => Math.abs(a.x + a.w / 2 - x) - Math.abs(b.x + b.w / 2 - x))[0]?.p;
busyMap.addEventListener("pointermove", e => {
  const x = e.clientX - busyMap.getBoundingClientRect().left, p = barAt(x); if (!geo || !T) return;
  BW.over = p ? { p, at: x } : null; hover = x < geo.x ? null : pointAt(x); busyMap.style.cursor = p ? "pointer" : "default"; draw();
});
busyMap.addEventListener("pointerleave", () => { BW.over = hover = null; draw(); });
busyMap.addEventListener("click", e => { const p = barAt(e.clientX - busyMap.getBoundingClientRect().left); if (p) showPanel("bw").then(() => choosePlace(p)); });
new ResizeObserver(draw).observe(busyMap);
// in the plot: from where on signals count, by the noise in the last sweep. Or what a transmitter may send
function paintLimit(c, g, xf, Y) {
  if (past?.pair?.limit) return paintRule(c, g, xf, Y);
  const d = BW.data; if (!d || past || T.unit !== "dBm" || d.start !== T.start || d.stop !== T.stop || !d.line.length) return;
  const at = [[T.start, d.line[0][1]], ...d.line, [T.stop, d.line.at(-1)[1]]];
  c.strokeStyle = DIM; c.lineWidth = 1; c.setLineDash([3, 4]); c.beginPath(); at.forEach(([f, l]) => c.lineTo(xf(f), Y(l))); c.stroke(); c.setLineDash([]);
  c.fillStyle = DIM; c.font = "10px system-ui, sans-serif"; c.textAlign = "left"; c.textBaseline = "bottom"; c.fillText("Signals count from here", g.x + 6, Y(Math.max(...at.slice(0, 3).map(a => a[1]))) - 2);
}

// ---------- the side panel ----------
const inBand = (...parts) => $("bwcard").replaceChildren(...parts);
async function openBandWatch() { try { const j = await recordings(); BW.past = j.list.filter(r => r.watch && r.name !== j.rec.name); } catch (e) { log(e.message, true); } sourceChanged(); renderBandWatch(); followCheck(); followActivity(); }
function renderBandWatch() {
  if (!panelOpen("bw")) return;
  if (CK.job.state === "running") { inBand(progressBox(CK.job.what === "watch" ? "Setting the analyzer up, and measuring with its test signal how far its frequencies are off. That takes 10 to 15 seconds." : "Another measurement is running…")); return showCheck(); }
  if (BW.source) renderBandResults(); else renderBandStart();
}
function renderBandStart() {
  const hint = "Point at a band to read about it. The names follow the band plan of the US and the Americas.";
  const box = htmlOf(`<p>Who's on the air, and when? The analyzer looks at one band again and again, for minutes or for a whole night. You get a list of all transmissions, and see how busy each channel is.</p>
    <div class="bands">${WATCHES.map(w => `<button data-watch="${w.id}"><b>${w.name}</b><span>${fmtF(w.lo)} – ${fmtF(w.hi)}</span></button>`).join("")}</div><p class="hint" id="bw-about">${hint}</p>
    <div class="btns"><button id="bw-now" title="With the settings it has now">Watch what the plot shows</button><button id="bw-memory" title="What was on the air in the last minutes, as far as the waterfall remembers">Count what the waterfall has</button></div>
    <div id="bw-past"><b class="lbl2">Your watches</b><div class="files"></div></div>`);
  inBand(troubleBox("watch"), box);
  const list = box.querySelector(".bands"), tell = e => { const w = WATCHES.find(w => w.id === e.target.closest("[data-watch]")?.dataset.watch); $("bw-about").textContent = w ? w.about : hint; };
  list.onmouseover = list.onfocusin = tell; list.onmouseleave = tell; list.onclick = e => { const w = WATCHES.find(w => w.id === e.target.closest("[data-watch]")?.dataset.watch); if (w) startBandWatch(w); };
  $("bw-now").onclick = () => startBandWatch(); $("bw-memory").onclick = () => { BW.memory = true; if (!fallOpen()) showFall(true); sourceChanged(); };
  $("bw-past").hidden = !BW.past.length;
  box.querySelector(".files").append(...BW.past.map(r => { const b = el("button", "sv"); b.append(el("b", "", nameOfRec(r)), el("span", "", `${dayAndTime(r.first)}, ${lasted(r.last - r.first)}`)); b.title = "Show it"; b.onclick = () => openTape(r); return b; }));
}
function renderBandResults() {
  const live = !tape && watching(), box = htmlOf(`<div class="btns"><button id="bw-stop" class="primary">Stop the watch</button><button id="bw-back">← Band watch</button><button id="bw-start" title="From now on, with the settings it has now">Start a watch here</button><button id="bw-csv" title="All transmissions in this list, for a spreadsheet">Save as CSV</button></div>
    <h3 id="bw-name"></h3><p class="hint" id="bw-what"></p><div class="box warn" id="bw-lost"><b class="lbl">The analyzer shows something else now</b>The watch counts only what's in its own range.<div class="btns"><button id="bw-again">Back to the watch</button></div></div>
    <p class="verdict" id="bw-verdict"></p><label class="check" id="bw-scanner" title="The analyzer sees the whole band several times a second, and an SDR program on this computer plays what it finds"><input type="checkbox" id="bw-scan">Scanner: my SDR goes to whoever transmits</label><p class="hint" id="bw-near"></p><div id="bw-list"><div class="chans" id="bw-places"></div><div class="axis"><span id="bw-from"></span><span id="bw-to"></span></div><button id="bw-all"></button></div>
    <div id="bw-free"><b class="lbl2">Silent so far</b><p class="names" id="bw-silent"></p></div>
    <div id="bw-log"><div class="keyline"><b class="lbl2" id="bw-count"></b><div class="btns"><button id="bw-sdr" title="An SDR program on this computer plays or decodes it">▶ SDR</button><button id="bw-only">Show all</button></div></div><div id="bw-heard"></div><button id="bw-more">Show more</button></div>
    <div class="row" id="bw-set"><label for="bw-margin">Count</label><select id="bw-margin"><option value="8">weak signals too, some may be noise</option><option value="10">what's clear of the noise</option><option value="20">strong signals only</option></select></div>
    <p class="hint" id="bw-note"></p>`);
  inBand(box, troubleBox("watch")); $("bw-stop").hidden = !live; $("bw-back").hidden = live; $("bw-start").hidden = !!tape || live; $("bw-margin").value = BW.margin;
  $("bw-stop").onclick = e => { e.target.disabled = true; stopBandWatch().catch(e => log(e.message, true)); }; $("bw-start").onclick = () => startBandWatch();
  $("bw-back").onclick = () => { BW.memory = false; if (tape) leavePast(); sourceChanged(); openBandWatch(); };
  $("bw-csv").onclick = saveHeard; $("bw-again").onclick = () => act("watch_again"); $("bw-only").onclick = () => choosePlace(null);
  $("bw-sdr").onclick = () => { const p = picked(); if (p) sendSdr(p.fine, { off: p.sure ? 0 : offWatched(), wide: p.width > 1e6 }); }; $("bw-scan").onchange = e => setScan(e.target.checked);
  $("bw-all").onclick = () => { BW.all = !BW.all; fillBandWatch(); }; $("bw-more").onclick = () => { BW.heard = Math.min(1000, BW.heard * 4); followActivity(); };
  $("bw-margin").onchange = () => { BW.margin = +$("bw-margin").value; followActivity(); };
  fillBandWatch();
}
function choosePlace(p) { BW.only = p && picked() !== p ? p.f : null; BW.heard = HEARD; fillBandWatch(); draw(); followActivity(); }
// Bring a list up to date without replacing its elements, or clicks would get lost. Not under a finger that's clicking
function rowsIn(box, items, make, tell) {
  if (box.matches(":active")) return;
  while (box.children.length > items.length) box.lastChild.remove(); while (box.children.length < items.length) box.append(make());
  items.forEach((it, i) => { const e = box.children[i]; e.item = it; tell(e, it); });
}
const put = (e, text) => { if (e.textContent !== text) e.textContent = text; };
const some = (n, word) => `${n} ${n === 1 ? word : word.endsWith("y") ? word.slice(0, -1) + "ies" : word + "s"}`;
const hourMin = (t, sharp) => sharp ? hms(t) : hms(t).slice(0, 5), today = t => dayOf(t) === dayOf(clockNow());
const fromTo = (a, b) => `${dayAndTime(a)} to ${dayOf(b) === dayOf(a) ? hourMin(b) : dayAndTime(b)}`;
function fillBandWatch() {
  if (!panelOpen("bw") || !$("bw-verdict") || !BW.source) return;
  const d = BW.data, w = d?.watch, live = !tape && watching(), over = finished(), plan = planNow();
  $("bw-lost").hidden = !live || !!past || !T || T.start === rec.watch.start && T.stop === rec.watch.stop;
  for (const id of ["bw-csv", "bw-list", "bw-log"]) $(id).hidden = !d?.places.length; $("bw-free").hidden = $("bw-set").hidden = !d?.sweeps; $("bw-scanner").hidden = !live || !d?.sweeps || !!plan?.bursts; $("bw-scan").checked = SDR.scan; put($("bw-near"), live && d?.sweeps && SDR.scan ? scanNote() : "");
  put($("bw-name"), tape ? tapeTitle : live ? rec.watch.name : "In the waterfall's memory");
  if (!d?.sweeps) { put($("bw-what"), ""); put($("bw-note"), ""); return put($("bw-verdict"), BW.trouble ? sentence(BW.trouble) : tape && !d ? "Counting…" : over ? "Nothing was measured in this range." : "Waiting for the first sweeps…"); }

  const R = w && plan && d.start <= plan.lo && d.stop >= plan.hi ? { start: plan.lo, stop: plan.hi } : allOf(d), gap = d.watched / Math.max(1, d.sweeps) / 1e3 || .25;
  const time = over ? fromTo(d.from, d.to) : "Since " + (today(d.from) ? hourMin(d.from) : dayAndTime(d.from));
  put($("bw-what"), `${about()}${fmtF(R.start)} to ${fmtF(R.stop)}. ${time}, ${(1 / gap).toFixed(1)} looks a second. Signals count from ${fmtL(Math.min(...d.line.map(l => l[1])), "dBm", 0)}.`);
  const list = [...d.places].sort((a, b) => b.busy - a.busy || a.f - b.f), sel = picked(), all = channelsIn(d), used = list.filter(p => p.label != null).length, rest = list.length - used;
  if (BW.only != null && !sel) { BW.only = null; followActivity(); }   // with other limits, it's gone
  put($("bw-verdict"), !list.length ? over ? "Nothing was heard." : "Nothing heard yet." : all ? `${used} of ${some(all.length, plan.word)} in use${rest ? `, and ${some(rest, "frequency")} between them` : ""}.` : used ? `${some(used, plan.word)} in use${rest ? `, and ${some(rest, "other frequency")}` : ""}.` : `${some(rest, "frequency")} in use.`);

  // how busy each channel was. All lines show the same time, which grows from left to right
  const n = Math.max(60, list[0]?.steps.length ?? 0), start = d.step0, end = start + n * d.step, sharp = n * d.step < 9e5, side = t => dayOf(start) === dayOf(end) ? hourMin(t, sharp) : dayAndTime(t);
  rowsIn($("bw-places"), BW.all ? list : list.filter((p, i) => i < FIRST || p === sel), makeChannel, (e, p) => {
    const [name, freq, more, share, map, level] = e.parts, [lit, dark] = pathOf(p.steps);
    put(name, p.name || p.where); put(freq, [p.name && p.where, p.usual, live && sdrAt(p) && `▶ SDR${SDR.to.sure ? "" : " ≈ " + fmtF(SDR.to.f)}`].filter(Boolean).join(" · ")); put(share, percent(p.busy)); put(level, fmtL(p.level, "dBm", 0));
    e.classList.toggle("on", p === sel); e.classList.toggle("now", isOn(p));
    map.setAttribute("viewBox", `0 0 ${n} 100`); map.children[0].setAttribute("d", dark); map.children[1].setAttribute("d", lit);
    more.hidden = p !== sel; if (p === sel) put(more, `Heard ${p.times === 1 ? "once" : p.times + " times"}, first ${timeOf(p.first)}, last ${timeOf(p.last)}.${p.width > 1e6 ? ` ${fmtF(+p.width.toPrecision(2))} wide.` : ""}`);
  });
  put($("bw-from"), side(start)); put($("bw-to"), side(end > d.to && !over ? end : Math.min(end, d.to))); $("bw-all").hidden = list.length <= FIRST; put($("bw-all"), BW.all ? "Show the busiest only" : `Show all ${list.length}`);
  $("bw-free").hidden = !all;
  if (all) {
    const free = all.filter(([, mhz]) => !list.some(p => Math.abs(mhz * 1e6 - p.at) < .45 * (w.width + p.hi - p.lo))).map(c => c[0]);
    put($("bw-silent"), free.length ? `${capital(plan.word)}${free.length === 1 ? "" : "s"} ${runs(free)}` : "None.");
  }
  // the transmissions, with a line for every new day
  const items = []; let day = dayOf(clockNow());
  for (const e of d.log) { const its = dayOf(e.from); if (its !== day) items.push({ day: its }); day = its; items.push(e); }
  put($("bw-count"), sel ? "Heard on " + (sel.name ? `${plan.word} ${sel.label}` : sel.where) : `Heard (${d.count}), the newest first`); $("bw-only").hidden = $("bw-sdr").hidden = !sel;
  rowsIn($("bw-heard"), items, makeHeard, (e, it) => {
    const [time, name, long, level] = e.parts, p = d.places[it.place]; e.disabled = !!it.day; e.classList.toggle("day", !!it.day); e.classList.toggle("now", !!it.on && !over);
    put(time, it.day ?? hms(it.from)); put(name, it.day ? "" : p ? nameOfPlace(p) || p.where : about() + fmtF(tidy(it.f, 1e4))); put(long, it.day ? "" : howLong(it)); put(level, it.day ? "" : fmtL(it.level, "dBm", 0));
  });
  $("bw-more").hidden = d.log.length < BW.heard || BW.heard >= 1000;
  put($("bw-note"), [`It looks at each frequency every ${gap < 1 ? gap.toFixed(2) : gap.toFixed(1)} s. Shorter signals can slip through, but how busy a channel is stays right.`,
    !w ? "The frequencies are as the analyzer tells them, up to 1% of the range off. A band watch corrects them." : !w.ruler ? "This range is too wide to check the frequencies with the test signal, so they can be off by 1% of it." : "", d.others && over ? "Sweeps over another range aren't counted." : "", plan?.note].filter(Boolean).join(" "));
}
function makeChannel() {
  const b = el("button", "chan"), map = document.createElementNS("http://www.w3.org/2000/svg", "svg"); map.setAttribute("preserveAspectRatio", "none"); map.innerHTML = `<path class="dark"/><path class="lit"/>`;
  b.parts = [el("b"), el("span"), el("small"), el("i"), map, el("em")]; const [name, freq, more, share, , level] = b.parts, head = el("div"); head.append(name, freq); b.append(head, share, map, level, more);
  // a click on the times shows the strongest signal of that time
  const step = e => { const r = map.getBoundingClientRect(); return Math.floor((e.clientX - r.left) / r.width * map.viewBox.baseVal.width); };
  map.addEventListener("pointermove", e => { const i = step(e), v = b.item.steps[i], t = BW.data.step0 + i * BW.data.step; b.title = v == null ? "" : `${BW.data.step < 6e4 ? hms(t) : dayAndTime(t)}: ${percent(v)}${v ? ". Click to see it" : ""}`; });
  map.addEventListener("pointerleave", () => { b.title = ""; });
  b.onclick = e => { const p = b.item, i = map.contains(e.target) && e.detail ? step(e) : -1; if (p.steps[i]) { if (picked() !== p) choosePlace(p); showMoment(BW.data.step0 + i * BW.data.step, BW.data.step, p); } else choosePlace(p); }; return b;
}
// one path for the times with signals, and one for those that nobody watched
function pathOf(steps) {
  let lit = "", dark = "";
  steps.forEach((v, i) => { if (v == null) dark += `M${i} 0h1v100h-1z`; else if (v) lit += `M${i} 100V${(100 - Math.max(10, 100 * tall(v))).toFixed(0)}h1V100z`; });
  return [lit, dark];
}
function makeHeard() {
  const b = el("button", "sig heard"); b.parts = [el("b"), el("span"), el("i"), el("em")]; b.append(...b.parts); b.title = "Show it in the plot and the waterfall";
  b.onclick = () => showMoment(b.item.from, b.item.to - b.item.from + 1, { f: b.item.f, width: b.item.width }); return b;
}
// the strongest moment of a signal within some time
async function showMoment(from, ms, p) {
  stopPlaying(); const by = (BW.data.stop - BW.data.start) / LAST, reach = Math.max(3 * by, p.width / 2), R = past && !picture() && wish || !past && range();
  try {
    const j = await lineAt(from, ms, `&f=${p.f}&reach=${reach}`); if (!j.levels) return log("That's longer ago than the program remembers.");
    if (!fallOpen()) showFall(true); showPast(j, j.t); if (R && (R.start !== T.start || R.stop !== T.stop) && p.f > R.start && p.f < R.stop) wish = { start: R.start, stop: R.stop };
    let best = null; T.levels.forEach((l, i) => { if (Math.abs(freqAt(i) - p.f) <= reach && (best == null || l > T.levels[best])) best = i; }); if (best != null) setMark(markAt(best)); log("");
  } catch (e) { log(e.message, true); }
}
async function saveHeard() {
  try {
    const d = await api(activityUrl(10000)); d.places.forEach(describe); const at = t => new Date(t - new Date(t).getTimezoneOffset() * 6e4).toISOString().replace("T", " ").slice(0, -1), cell = s => /[",]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
    const rows = d.log.sort((a, b) => a.from - b.from).map(e => { const p = d.places[e.place]; return [at(e.from), at(e.to), e.sweeps, cell(p ? nameOfPlace(p) : ""), p ? Math.round(p.at) : e.f, e.f, e.level, e.width].join(); });
    download(new Blob([`# ${nowS().model}  band watch ${d.watch?.name ?? ""}, signals from ${Math.min(...d.line.map(l => l[1]))} dBm on\nfirst_seen,last_seen,times_seen,name,channel_hz,freq_hz,level_dbm,width_hz\n${rows.join("\n")}\n`], { type: "text/csv" }), "csv");
  } catch (e) { log(e.message, true); }
}
