// The waterfall below the plot: every sweep is a line of color, the newest at the top. The program keeps the last ones
// in memory, and longer stretches in recordings. A click shows that moment in the plot, and all of it can be played.
const fall = $("fallmap"), fallOpen = () => !$("fall").hidden;
let tape = "", tapeTitle = "";      // the recording that's shown, or "" for what's in memory
let ends = { first: 0, last: 0 };   // when its first and its last line were made, in ms
let topAt = null;                   // the time at the top edge, or null to stay with the newest line
let rows = new Map(), rowMs = 0;    // the loaded rows, each `rowMs` long, by number: time / rowMs
let loaded = "", loading = false, version = 0, rowUnit = "";
let tint = null, tintSet = false;   // levels of the darkest and the brightest color in dB, and whether they were set by hand
let fallAt = null, pull = null;     // the mouse: where it is, and what it drags
let player = null, liveSpan = "60"; // while playing, and the time scale to go back to after a recording
let rec = { on: false }, skew = 0;  // the recording that's being made, and how far the program's clock is ahead of ours

// Every step up is equally much brighter, from the plot's background to nearly white.
const COLORS = ["0d0b10", "1e142e", "391c4a", "632158", "912455", "b83749", "d9522c", "ec7d0f", "f4aa2c", "f4d68d", "fefadb"].map(h => [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16)));
const LUT = Uint32Array.from({ length: 256 }, (_, n) => {
  const x = n / 255 * (COLORS.length - 1), i = Math.min(Math.floor(x), COLORS.length - 2), [r, g, b] = COLORS[i].map((v, j) => Math.round(v + (COLORS[i + 1][j] - v) * (x - i)));
  return (255 << 24 | b << 16 | g << 8 | r) >>> 0;
});

// ---------- times ----------
const hms = t => new Date(t).toTimeString().slice(0, 8), dayOf = t => new Date(t).toLocaleDateString("en-US", { month: "short", day: "numeric" }), dayAndTime = t => `${dayOf(t)}, ${hms(t).slice(0, 5)}`;
const lasted = ms => { const s = Math.round(ms / 1e3), m = Math.round(s / 60); return s < 90 ? s + " s" : m < 90 ? m + " min" : `${Math.floor(m / 60)} h ${m % 60} min`; };
const stopwatch = ms => { const s = Math.max(0, Math.floor(ms / 1e3)); return `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`; };
const megabytes = b => b < 1e7 ? (b / 1e6).toFixed(1) + " MB" : Math.round(b / 1e6) + " MB";
const clockNow = () => Date.now() + skew;
const recUrl = () => tape ? "rec=" + encodeURIComponent(tape) + "&" : "";

// How many rows are on the screen, how long each of them is, and the number of the one at the top.
function timeView() {
  const n = Math.max(1, Math.floor(fall.getBoundingClientRect().height)), much = $("fallspan").value * 1e3;
  let s = (much || Math.max(ends.last - ends.first, 1e4)) / Math.max(1, n - 1);
  // all of it grows with every line, so change the scale only now and then
  if (!much) { const p = 10 ** Math.floor(Math.log10(s)); s = p * ([1, 1.25, 1.6, 2, 2.5, 3.2, 4, 5, 6.4, 8].find(m => m * p >= s) ?? 10); }
  s = Math.max(1, Math.ceil(s));
  return { n, step: s, top: Math.floor((topAt ?? ends.last) / s) };
}
// a row that isn't over yet changes with every new line
const wanted = v => [tape, v.step, v.top, v.n, T.unit, (v.top + 1) * v.step > ends.last ? ends.last : ""].join();
async function load() {
  if (loading) return; loading = true;
  try {
    for (let v = timeView(), key; ends.last && loaded !== (key = wanted(v)); v = timeView()) {
      if (v.step !== rowMs || T.unit !== rowUnit) { rows.clear(); rowMs = v.step; rowUnit = T.unit; }
      let hi = v.top, lo = v.top - v.n + 1;
      while (hi >= lo && rows.get(hi)?.done) hi--;
      while (lo <= hi && rows.get(lo)?.done) lo++;
      if (lo <= hi) {
        const from = tape, unit = rowUnit, n = hi - lo + 1, r = await fetch(`/api/waterfall?${recUrl()}from=${lo * v.step}&step=${v.step}&rows=${n}&unit=${encodeURIComponent(unit)}`);
        if (!r.ok) throw new Error((await r.json()).error);
        const buf = await r.arrayBuffer(); if (from !== tape || v.step !== rowMs || unit !== rowUnit) continue;
        const head = new Float64Array(buf, 0, 3 + 4 * n), levels = new Int16Array(buf, head.byteLength), whole = tape && tape !== rec.name;
        for (let i = 0; i < n; i++) {
          const [t, start, stop, rbw] = head.subarray(3 + 4 * i, 7 + 4 * i);
          rows.set(lo + i, { t, start, stop, rbw, v: t ? levels.subarray(i * (LAST + 1), (i + 1) * (LAST + 1)) : null, done: whole || (lo + i + 1) * v.step <= head[1] });
        }
      }
      loaded = key; version++;
      if (rows.size > 5 * v.n + 500) for (const k of rows.keys()) if (k > v.top + 2 * v.n || k < v.top - 3 * v.n) rows.delete(k);
      draw();
    }
  } catch (e) { log(e.message, true); } finally { loading = false; }
}
const lineAt = (from, ms, more = "") => api(`/api/line?${recUrl()}from=${from}&step=${ms}${more}`);

// ---------- drawing ----------
let lastRange = null;   // zero span has none
const fallRange = () => T && !isZero() && !past?.filter ? lastRange = range() : lastRange;
// Strong signals are bright, and the noise is just visible. Follows only larger changes, so that it doesn't flicker.
let tintFor = "";
function autoTint(v, R) {
  const key = [v.n, v.top, version, R.start, R.stop].join(); if (key === tintFor && tint) return; tintFor = key;
  const n = new Uint32Array(400); let all = 0;
  // what's in view, without the analyzer's own spike at 0 Hz, unless there's nothing else
  const count = spike => {
    for (let k = v.top - v.n + 1; k <= v.top; k++) {
      const r = rows.get(k); if (!usable(r, R)) continue;
      const df = (r.stop - r.start) / LAST, least = spike ? 0 : Math.max(20 * r.rbw, 6 * df), from = Math.max(0, Math.ceil((Math.max(R.start, least) - r.start) / df)), to = Math.min(LAST, Math.floor((R.stop - r.start) / df));
      for (let i = from; i <= to; i++, all++) n[clamp(Math.round(r.v[i] / 100) + 250, 0, 399)]++;
    }
  };
  count(false); if (!all) count(true); if (!all) return;
  const at = share => { let i = 0; for (let sum = n[0]; sum < share * all && i < 399; sum += n[++i]); return i - 250; };
  const lo = at(.5) - 6, hi = Math.max(lo + 35, at(.998));
  if (!tint || Math.abs(lo - tint.lo) > 3 || Math.abs(hi - tint.hi) > 4) tint = { lo, hi };
}
// After zooming in, a line from before may have only a few points in view. They'd just be large blocks: leave it out.
const usable = (r, R) => !!r?.v && (R.stop - R.start) * LAST > 12 * (r.stop - r.start);
// which points of a line with this range belong to each column
let columns = new Map(), columnsFor = "";
function pointsOf(start, stop, R, w) {
  const k = [R.start, R.stop, w].join(); if (k !== columnsFor) { columns.clear(); columnsFor = k; }
  let c = columns.get(start + "," + stop); if (c) return c;
  c = { a: new Int16Array(w), b: new Int16Array(w) }; columns.set(start + "," + stop, c);
  const at = x => (R.start + (R.stop - R.start) * x / w - start) / (stop - start) * LAST;
  for (let x = 0; x < w; x++) {
    let a = Math.ceil(at(x)), b = Math.ceil(at(x + 1)) - 1; if (b < a) a = b = Math.round(at(x + .5));
    a = Math.max(a, 0); b = Math.min(b, LAST); c.a[x] = a <= b ? a : -1; c.b[x] = b;
  }
  return c;
}
const pic = document.createElement("canvas"); let picFor = "";
function image(w, v, R) {
  if (!tintSet) autoTint(v, R);
  const key = [w, v.n, v.top, version, R.start, R.stop, tint?.lo, tint?.hi].join();
  if (key === picFor) return pic; picFor = key;
  if (pic.width !== w || pic.height !== v.n) { pic.width = w; pic.height = v.n; }
  const c = pic.getContext("2d"), img = c.createImageData(w, v.n), px = new Uint32Array(img.data.buffer), k = tint ? 2.55 / (tint.hi - tint.lo) : 0;
  for (let y = 0; y < v.n; y++) {
    const r = rows.get(v.top - y); if (!usable(r, R)) continue;
    const { a, b } = pointsOf(r.start, r.stop, R, w), l = r.v;
    for (let x = 0, o = y * w; x < w; x++, o++) {
      let i = a[x]; if (i < 0) continue;
      let m = l[i]; while (i < b[x]) if (l[++i] > m) m = l[i];
      const n = (m - 100 * tint.lo) * k; px[o] = LUT[n < 0 ? 0 : n > 255 ? 255 : n | 0];
    }
  }
  c.putImageData(img, 0, 0); showTint(); return pic;
}
const TICKS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400].map(s => s * 1e3);
function paintFall(c, x, y, w, h) {
  const v = timeView(), R = fallRange(), per = h / v.n / v.step, newest = (v.top + 1) * v.step;
  if (R && T && rowMs === v.step && rowUnit === T.unit) { c.imageSmoothingEnabled = false; c.drawImage(image(Math.round(w), v, R), x, y, w, h); }
  c.strokeStyle = "#39434c"; c.lineWidth = 1; c.strokeRect(x + .5, y + .5, w, h - 1);
  if (!ends.last) return;
  const by = TICKS.find(t => t * per >= 30) ?? TICKS.at(-1), zone = new Date(newest).getTimezoneOffset() * 6e4;
  c.font = "11px system-ui, sans-serif"; c.fillStyle = DIM; c.textAlign = "right"; c.textBaseline = "middle"; c.beginPath();
  for (let t = Math.floor((newest - zone) / by) * by + zone, at; (at = y + (newest - t) * per) < y + h; t -= by) {
    const text = hms(t); if (at < y + 6 || at > y + h - 6) continue;
    c.moveTo(x - 3, Math.round(at) + .5); c.lineTo(x, Math.round(at) + .5);
    c.fillText(by < 6e4 ? text : text === "00:00:00" ? dayOf(t) : text.slice(0, 5), x - 6, at);
  }
  c.stroke();
}
function drawFall() {
  if (!fallOpen() || !geo) return;
  const r = fall.getBoundingClientRect(), d = fall.ownerDocument.defaultView.devicePixelRatio || 1, w = Math.round(r.width * d), h = Math.round(r.height * d);
  if (!w || !h || !T) return;
  if (fall.width !== w || fall.height !== h) { fall.width = w; fall.height = h; }
  const c = fall.getContext("2d"), v = timeView(), x = geo.x, right = x + geo.w, H = v.n; c.setTransform(d, 0, 0, d, 0, 0);
  if (loaded !== wanted(v)) load();
  c.fillStyle = BACK; c.fillRect(0, 0, r.width, r.height); if (!past?.filter) paintFall(c, x, 0, geo.w, H);
  if (sel) { c.fillStyle = "#dfe5ea22"; c.fillRect(Math.min(...sel), 0, Math.abs(sel[1] - sel[0]), H); }
  const across = (y, color) => { c.fillStyle = color; c.fillRect(x, Math.round(y), geo.w, 1); }, down = (at, color) => { c.fillStyle = color; c.fillRect(Math.round(at), 0, 1, H); };
  if (hover != null && !pull && !drag && !isZero()) down(geo.X(hover), "#ffffff40");
  if (past && !picture()) {
    holdPast(v); const y = ((v.top + 1) * v.step - past.at) / v.step;
    if (y >= 0 && y < H) { across(y - 1, "#000a"); across(y + 1, "#000a"); across(y, "#ffffff8c"); c.fillStyle = "#fff"; c.beginPath(); c.moveTo(x, y + .5); c.lineTo(x - 6, y - 3.5); c.lineTo(x - 6, y + 4.5); c.fill(); }
  }
  const why = past?.filter ? "The waterfall goes on with the live picture." : past || !running ? "" : isZero() ? "The waterfall waits while the analyzer stays on one frequency." : $("which").value === "B" && !rec.on ? "The waterfall shows trace A only." : "";
  if (why) { c.font = "12px system-ui, sans-serif"; const w = c.measureText(why).width + 20; c.fillStyle = "#15191dee"; c.fillRect(x + (geo.w - w) / 2, 10, w, 24); c.fillStyle = INK; c.textAlign = "center"; c.textBaseline = "middle"; c.fillText(why, x + geo.w / 2, 23); }
  if (fallAt && !pull && !past?.filter) label(c, fallAt, v, right, H);
}
// what's under the mouse
function label(c, p, v, right, H) {
  const l = rows.get(v.top - Math.floor(p.y)), R = fallRange(); if (!R) return;
  const f = R.start + (R.stop - R.start) * (p.x - geo.x) / geo.w; let text = hms((v.top - Math.floor(p.y) + .5) * v.step);
  if (usable(l, R)) {
    const { a, b } = pointsOf(l.start, l.stop, R, Math.round(geo.w)), at = clamp(Math.round(p.x - geo.x), 0, a.length - 1);
    if (a[at] >= 0) text += `   ${fmtF(tidy(f, (l.stop - l.start) / LAST / 2))}   ${fmtL(Math.max(...l.v.subarray(a[at], b[at] + 1)) / 100, T.unit)}`;
  }
  c.font = "11.5px system-ui, sans-serif"; const w = c.measureText(text).width + 14, x = p.x + 14 + w > right ? p.x - 12 - w : p.x + 14, y = clamp(p.y - 26, 3, H - 23);
  c.fillStyle = "#15191dee"; c.strokeStyle = "#45515c"; c.lineWidth = 1; c.beginPath(); c.roundRect(x + .5, y + .5, w, 20, 3); c.fill(); c.stroke();
  c.fillStyle = INK; c.textAlign = "left"; c.textBaseline = "middle"; c.fillText(text, x + 7, y + 11);
}
new ResizeObserver(draw).observe(fall);

// ---------- the colors' range ----------
function showTint() {
  if (!tint) return;
  $("tintrange").textContent = `${minus(tint.lo)} to ${minus(tint.hi)} ${T?.unit ?? "dBm"}`;
}
$("tintbar").style.background = `linear-gradient(90deg, ${COLORS.map(c => `rgb(${c})`).join()})`;
function setTint(lo, hi) { hi = clamp(hi, lo + 5, lo + 150); tint = { lo: Math.round(lo), hi: Math.round(hi) }; tintSet = true; $("tint").classList.add("on"); draw(); }
$("tint").ondblclick = () => { tintSet = false; tint = null; $("tint").classList.remove("on"); draw(); };
$("tint").addEventListener("wheel", e => { e.preventDefault(); if (!tint) return; const by = e.deltaY < 0 ? -3 : 3; setTint(tint.lo - (by > 0 ? 1 : -1), tint.hi + by); }, { passive: false });
$("tint").onpointerdown = e => { if (tint) { $("tint").setPointerCapture(e.pointerId); $("tint").from = { x: e.clientX, ...tint }; } };
$("tint").onpointermove = e => { const f = $("tint").from; if (f && Math.abs(e.clientX - f.x) > 2) { const by = (e.clientX - f.x) / 3; setTint(f.lo + by, f.hi + by); } };
$("tint").onpointerup = $("tint").onpointercancel = () => { $("tint").from = null; };

// ---------- looking back ----------
// While `past` is set, the plot shows a moment of the past: S and T are its settings and its trace, and the live ones wait in
// `past`. The analyzer goes on measuring, and any command to it leads back to the live picture.
function holdLive() { past = { S, T, hold, avg, avgN }; resetHold(); wish = null; clearTimeout(viewTimer); }
function freeLive() { ({ S, T, hold, avg, avgN } = past); if (past.own) ({ marks, cur } = past.own); past = null; wish = null; $("back").disabled = !views.length; }
// the settings for the strip above the plot, where `j` doesn't tell
const thenS = ({ start, stop, ref, dbdiv, ndiv, unit, rbw, vbw, sweep, att, detector }) => ({ ...past.S, start, stop, center: (start + stop) / 2, span: stop - start, span_mode: "linear", ref, dbdiv, ndiv, unit, rbw, vbw, sweep, att, detector,
  rbw_auto: false, vbw_auto: false, sweep_auto: false, att_auto: false, cal: false, at: 0 });
function showPast(j, at) {
  const other = picture(); if (other) freeLive();
  if (!past) holdLive();
  Object.assign(past, { at, t: j.t, prev: j.prev, next: j.next });
  S = thenS(j);
  T = { ...j, fresh: true, at: performance.now() };
  // keep the moment on the screen while playing
  const v = timeView(); if (at >= (v.top + 1) * v.step || at < (v.top - v.n + 1) * v.step) scrollTo(at + (player ? .8 : .5) * v.n * v.step);
  fill(); showMarks(); draw(); showWhen(); if (other) showPanels();
}
// what the side panels say about the picture in the plot
function showPanels() { renderSurveys(); renderCheck(); }
function leavePast() {
  if (!past && topAt == null) return;
  stopPlaying(); topAt = null;
  if (tape) { tape = ""; $("fallspan").value = liveSpan; rows.clear(); loaded = ""; tint = tintSet ? tint : null; ends = { first: rec.first || 0, last: rec.last || 0 }; }
  const other = picture(); if (past) { freeLive(); fill(); showMarks(); }
  showWhen(); draw(); if (other) showPanels(); sourceChanged();
}
function backToLive() { leavePast(); if (running) refreshSettings(); else toggleRun(); }
function showWhen() {
  const back = past || topAt != null; showRun(); showBanner();
  $("strip").classList.toggle("past", !!past); $("when").hidden = !past; $("playbar").hidden = !past || !!picture(); $("golive").hidden = !back;
  $("avg").disabled = $("clr").disabled = !!past; $("which").disabled = $("hold").disabled = $("setref").disabled = !!picture(); $("relref").disabled = !!picture() || !fits(); $("ghostbtn").disabled = !!past?.filter;
  if (!past) return;
  if (past.survey) { $("when").textContent = past.survey.growing ? `Survey, ${Math.floor(100 * SV.job.share)}%` : "Survey: " + titleOf(past.survey); return; }
  if (past.pair || past.filter) { $("when").textContent = past.pair ? past.pair.title : "Filter check: " + nameOfFilter(past.filter); return; }
  const at = `${hms(past.at)}.${Math.floor(past.at / 100) % 10}`; $("when").textContent = tape ? `${dayOf(past.at)}, ${at}` : `${at} · ${lasted(clockNow() - past.at)} ago`;
}
// Short signals are lines only a pixel high, and they move while someone aims at them. So a click up to 5 rows off counts,
// if there's a signal that stands out against the row that was hit.
function nearRow(k, f, reach, R) {
  const level = n => {
    const r = rows.get(n); if (!usable(r, R)) return -1e9;
    const at = x => Math.round((x - r.start) / (r.stop - r.start) * LAST); let m = -1e9;
    for (let i = Math.max(0, at(f - reach)); i <= Math.min(LAST, at(f + reach)); i++) m = Math.max(m, r.v[i]);
    return m;
  };
  let best = k, top = level(k) + 600;   // 6 dB
  for (const d of [1, -1, 2, -2, 3, -3, 4, -4, 5, -5]) { const l = level(k + d); if (l > top) { best = k + d; top = l; } }
  return best;
}
async function lookAt(k, f) {
  stopPlaying(); const R = past && wish || fallRange(), near = 6 / geo.w * (R.stop - R.start); k = nearRow(k, f, near, R);
  try {
    // a row can stand for many sweeps: take the one with the strongest signal there
    let at = (k + .5) * rowMs, j = await lineAt(k * rowMs, rowMs, `&f=${f}&reach=${near}`); if (Math.floor(j.t / rowMs) === k) at = j.t;
    if (!j.levels) {   // in a break: take what's next to it, if the click was only a little off
      at = [j.next, j.prev].filter(t => t && Math.abs(t - at) < 8 * rowMs).sort((a, b) => Math.abs(a - at) - Math.abs(b - at))[0];
      if (!at) return log(k * rowMs < ends.first && !tape && rec.full ? "That's longer ago than the program remembers. A recording keeps everything." : "Nothing was measured at that moment.");
      j = await lineAt(at, 1);
    }
    showPast(j, at);
    if ((R.start !== T.start || R.stop !== T.stop) && R.start < T.stop && R.stop > T.start) wish = { start: R.start, stop: R.stop };   // the picture stays as it is
    // the marker goes to the top of the signal that was clicked
    const d = T.levels, i = Math.round((f - T.start) / (T.stop - T.start) * LAST), reach = Math.ceil(6 * (range().stop - range().start) / geo.w / (T.stop - T.start) * LAST);
    let best = clamp(i, 0, LAST); for (let n = Math.max(0, i - reach); n <= Math.min(LAST, i + reach); n++) if (d[n] > d[best]) best = n;
    if (i >= -reach && i <= LAST + reach) setMark(markAt(best));
  } catch (e) { log(e.message, true); }
}
// one sweep newer (1) or older (−1)
async function stepLine(d) {
  if (!past || picture()) return;
  stopPlaying(); const at = d > 0 ? past.next : past.prev; if (at == null) return;
  try { const j = await lineAt(at, 1); if (past) showPast(j, at); } catch (e) { log(e.message, true); }
}
// here, max hold shows the highest of everything in the picture
let holdFor = "";
async function holdPast(v) {
  const key = [tape, v.step, v.top, v.n, T.start, T.stop].join(); if (!holdOn || key === holdFor) return; holdFor = key;
  try { const j = await lineAt((v.top - v.n + 1) * v.step, v.n * v.step); if (past && holdFor === key) { hold = j.start === T.start && j.stop === T.stop ? j.levels : null; draw(); } } catch (e) { log(e.message, true); }
}

// ---------- playing ----------
function stopPlaying() { player = null; $("play").textContent = "▶ Play"; }
function play() {
  if (!past || picture()) return; if (player) return stopPlaying();
  player = { at: performance.now() }; $("play").textContent = "❚❚ Pause"; playOn(player);
}
async function playOn(me) {
  for (; player === me; await rest(80)) {
    const now = performance.now(), by = (now - me.at) * $("speed").value, from = past.at; me.at = now; if (by <= 0) continue;
    let j; try { j = await lineAt(from, by); } catch (e) { log(e.message, true); return stopPlaying(); }
    if (player !== me) return;
    if (j.levels) showPast(j, from + by);
    else if (j.next == null) { stopPlaying(); return tape ? log("End of the recording.") : backToLive(); }
    else { past.at = Math.max(from + by, j.next - 1000); draw(); }   // skip breaks
  }
}
$("play").onclick = play;

// ---------- scrolling, clicking, dragging ----------
function scrollTo(t) {
  const v = timeView(), much = v.n * v.step;
  topAt = t >= ends.last ? null : Math.min(ends.last, Math.max(t, ends.first + much - v.step)); if (topAt === ends.last) topAt = null;
  showWhen(); draw();
}
fall.addEventListener("wheel", e => {
  e.preventDefault(); const v = timeView(); if (!e.deltaY || !ends.last) return;
  scrollTo((v.top + .5) * v.step - clamp(e.deltaY * (e.deltaMode ? 33 : 1), -100, 100) / 100 * Math.max(1, v.n / 6) * v.step);
}, { passive: false });
const fallPos = e => { const r = fall.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
fall.addEventListener("pointerdown", e => {
  if (e.button || !geo || !fallRange()) return;
  const p = fallPos(e), R = fallRange(), v = timeView(); if (p.x < geo.x) return;
  pull = { ...p, start: R.start, stop: R.stop, top: (v.top + .5) * v.step, box: e.shiftKey, way: "" };
  try { fall.setPointerCapture(e.pointerId); } catch (x) { /* the pointer is gone already */ }
});
fall.addEventListener("pointermove", e => {
  if (!geo || !T) return;
  const p = fallPos(e), inside = x => clamp(x, geo.x, geo.x + geo.w); fallAt = p.x >= geo.x && p.x <= geo.x + geo.w ? p : null; hover = fallAt && !isZero() ? pointAt(p.x) : null;
  if (pull) {
    const dx = p.x - pull.x, dy = p.y - pull.y;
    if (!pull.way && Math.hypot(dx, dy) > 4) pull.way = pull.box ? "box" : Math.abs(dx) > Math.abs(dy) ? "x" : "y";
    if (pull.way === "box") sel = [inside(pull.x), inside(p.x)];
    else if (pull.way === "x" && !isZero()) { const by = -dx / geo.w * (pull.stop - pull.start); goTo(pull.start + by, pull.stop + by, 600); }
    else if (pull.way === "y") scrollTo(pull.top + dy * rowMs);
    fall.style.cursor = { x: "grabbing", y: "grabbing" }[pull.way] ?? "";
  }
  draw();
});
fall.addEventListener("pointerup", e => {
  if (!pull) return;
  const was = pull, v = timeView(); pull = null; fall.style.cursor = "";
  if (was.way === "box") zoomTo(was);
  else if (was.way === "x") { if (wish && live()) { clearTimeout(viewTimer); sendView(); } }
  else if (!was.way && ends.last) lookAt(v.top - Math.floor(was.y), was.start + (was.stop - was.start) * (was.x - geo.x) / geo.w);
  draw();
});
fall.addEventListener("pointercancel", () => { pull = sel = null; draw(); });
fall.addEventListener("pointerleave", () => { fallAt = hover = null; draw(); });
$("fallspan").onchange = () => { if (!tape) liveSpan = $("fallspan").value; if (past && !picture()) { const v = timeView(); topAt = null; scrollTo(past.at + .5 * v.n * v.step); } draw(); };
$("golive").onclick = $("when").onclick = backToLive;

function showFall(on) {
  if (!on) { if (picture()) topAt = null; else leavePast(); }
  $("fall").hidden = !on; $("fallbtn").classList.toggle("on", on); localStorage.setItem("easyate_fallopen", on ? "1" : ""); draw();
}
const toggleFall = () => showFall(!fallOpen());
$("fallbtn").onclick = toggleFall; $("fallclose").onclick = () => showFall(false);

// ---------- recording ----------
const recordings = body => api("/api/recordings", body).then(j => { showRec(j.rec); return j; });
function showRec(r) {
  if (!r) return;
  if (rec.on && !r.on && r.error) log(r.error, true);
  rec = r; if (!tape) ends = { first: r.first || 0, last: r.last || 0 }; else if (tape === r.name) ends.last = r.last;
  recClock(); sourceChanged();
}
function recClock() {
  // it says so when nothing new comes in: paused, in zero span, during a calibration step
  const now = clockNow(), still = now - rec.last > (running ? 5000 : 1500) + 3000 * ((past?.S ?? S).sweep || 0), t = rec.on ? stopwatch(now - rec.started) : "";
  $("recbar").hidden = !rec.on; $("recbar").classList.toggle("still", !!still); $("rectime").textContent = still ? "paused" : t;
  $("recbar").title = `${rec.watch ? "The band watch" : "Recording"}${still ? " is waiting for new sweeps" : ""}: ${t}, ${megabytes(rec.bytes || 0)}. Click to see it.`;
  $("rec").classList.toggle("on", !!rec.on); $("rectext").textContent = rec.on ? `Stop ${rec.watch ? "the watch" : "recording"} · ${t} · ${megabytes(rec.bytes || 0)}` : "Record";
}
setInterval(() => {
  if (rec.on) { if (polling()) recClock(); else api("/api/recording").then(showRec).catch(() => {}); }
  if (past && !picture() && !tape && !player) showWhen();
}, 1000);
async function toggleRecord() {
  try {
    if (rec.watch) return await stopBandWatch();
    const was = rec, { rec: now } = await recordings({ do: was.on ? "stop" : "start" });
    if (now.on) { if (!fallOpen()) showFall(true); if (!running) toggleRun(); log("Recording. It goes on when you close this page, until you stop it or quit EasyATE."); }
    else log(was.bytes < 2000 ? "Nothing was recorded: no new sweep came in." : `Saved ${lasted(clockNow() - was.started)}, ${megabytes(was.bytes)}. It's in the list of recordings.`);
  } catch (e) { log(e.message, true); }
}
$("rec").onclick = toggleRecord; $("recbar").onclick = () => { if (tape) leavePast(); showFall(true); if (rec.watch) showPanel("bw"); };

const nameOfRec = r => /^recording-[\d-]+\.easyate$/.test(r.name) ? r.watch || "Recording" : r.name.replace(/\.easyate$/, "");
async function changeRecordings(body) {
  let j; try { j = await recordings(body); } catch (e) { $("recmsg").textContent = e.message; return; }
  if (tape && tape === body.name) { if (j.name) { tape = j.name; tapeTitle = nameOfRec(j); sourceChanged(); } else leavePast(); }   // the one that's shown
  await openRecordings(); if (body.do === "save") $("recmsg").textContent = "Saved. It's in the list now.";
}
async function openRecordings() {
  let j; try { j = await recordings(); } catch (e) { return log(e.message, true); }
  $("reclist").replaceChildren(...j.list.map(r => {
    const busy = r.name === j.rec.name, f = v => fmtF(tidy(v, (r.stop - r.start) / 500));
    return fileRow({ name: r.name, title: nameOfRec(r), cells: [dayAndTime(r.first), busy ? "recording…" : lasted(r.last - r.first), r.watch ? "Band watch" : r.same ? `${f(r.start)} to ${f(r.stop)}` : "several ranges", megabytes(r.bytes)],
      tip: "Show it", folder: "recordings", busy, open: () => { $("recdlg").close(); openTape(r); }, change: changeRecordings });
  }));
  $("recmsg").textContent = "";
  $("recnone").hidden = j.list.length > 0; $("recwhere").textContent = j.folder;
  $("keep").hidden = !j.rec.last; $("keep").textContent = `Save the last ${lasted(j.rec.kept || 0)}`;
  if (!$("recdlg").open) $("recdlg").showModal();
}
$("recs").onclick = openRecordings;
$("keep").onclick = () => changeRecordings({ do: "save" });
async function openTape(r) {
  leavePast(); showFall(true);
  tape = r.name; tapeTitle = nameOfRec(r); BW.named = !!r.watch; ends = { first: r.first, last: r.last }; rows.clear(); loaded = ""; tint = tintSet ? tint : null; $("fallspan").value = "0";
  try { showPast(await lineAt(r.first, 1), r.first); if (r.watch) await showPanel("bw"); sourceChanged(); log(`${nameOfRec(r)}: ${lasted(r.last - r.first)}. Click anywhere in the waterfall, or press Space to play it.`); } catch (e) { log(e.message, true); leavePast(); }
}

// ---------- saving ----------
function fallDays() { const v = timeView(), days = [Math.max(ends.first, (v.top - v.n + 1) * v.step), v.top * v.step].map(dayOf); return [...new Set(days)].join(" to "); }
// one row per line of the picture, on the frequencies of the plot
function saveFallCsv() {
  const R = fallRange(), v = timeView(); if (!fallOpen() || !R || rowMs !== v.step || !ends.last) return log("Open the waterfall first (W).", true);
  const n = LAST + 1, wide = { start: R.start - (R.stop - R.start) / LAST / 2, stop: R.stop + (R.stop - R.start) / LAST / 2 }, out = [["time", ...Array.from({ length: n }, (_, i) => Math.round(R.start + (R.stop - R.start) * i / LAST))].join()];
  for (let k = v.top; k > v.top - v.n; k--) {
    const r = rows.get(k); if (!usable(r, R)) continue;
    const at = (k + .5) * rowMs, { a, b } = pointsOf(r.start, r.stop, wide, n), cells = [new Date(at - new Date(at).getTimezoneOffset() * 6e4).toISOString().replace("T", " ").slice(0, -1)];
    for (let x = 0; x < n; x++) cells.push(a[x] < 0 ? "" : (Math.max(...r.v.subarray(a[x], b[x] + 1)) / 100).toFixed(1));
    out.push(cells.join());
  }
  download(new Blob([out.join("\n") + "\n"], { type: "text/csv" }), "csv");
}
