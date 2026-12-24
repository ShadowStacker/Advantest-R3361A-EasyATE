// The plot: traces, markers, zooming and dragging, and the loop that reads the analyzer.
const canvas = $("plot");
const BACK = "#0b0d0f", INK = "#dfe5ea", DIM = "#98a4b1", GRID = "#1f252b", LIVE = "#f2b84b", HOLD = "#4fb3e6", LAST = 700;   // a sweep has the points 0 to 700
const last = () => T.levels.length - 1;   // a survey has more
let hold = null, avg = null, avgN = 0, holdOn = false, avgOn = false;
let refTrace = null, relOn = false;   // stored reference trace, and whether to show the difference to it
let overlay = null;                   // tolerance limits from the calibration wizard
let marks = [], cur = 0;              // markers: {f} at a frequency, or {t} at a share of the sweep in zero span
let wish = null;                      // {start, stop} the user zoomed or dragged to, until the analyzer is set to it
let views = [], goingBack = false;    // earlier frequency ranges, for Back
let showNames = localStorage.getItem("easyate_names") !== "off";
let geo = null, hover = null, sel = null, drag = null;

const shown = () => avgOn && avg ? avg : T.levels;
const fits = () => !!refTrace && refTrace.start === T.start && refTrace.stop === T.stop && refTrace.unit === T.unit;
const relative = () => relOn && !picture() && fits();
const tf = arr => relative() ? arr.map((v, i) => v - refTrace.levels[i]) : arr;
const unit = () => relative() ? "dB" : T.unit;
const isZero = () => T.stop <= T.start;
// After a change, the analyzer needs a second or so until its trace is right. Until then the plot has the new scale
// already, with the last good trace on it.
const ahead = () => live() && S.at > T.at && !isZero() && S.stop > S.start;
const range = () => past?.view ?? wish ?? (ahead() ? S : T);
const onlyEnlarges = () => watching() && !past;   // zooming then doesn't change the analyzer
const waitingForTrace = () => live() && (wish && !watching() || !T.fresh || ahead() && (S.start !== T.start || S.stop !== T.stop));
const freqAt = i => T.start + (T.stop - T.start) * i / last();
// no more digits than the trace can tell apart
const tidy = (f, step = (T.stop - T.start) / last() / 2) => { const p = 10 ** Math.floor(Math.log10(step)); return +(Math.round(f / p) * p).toPrecision(12); };
const exactly = i => past?.survey ? surveyFreq(i) : tidy(freqAt(i));
const where = i => isZero() ? fmtT((S.sweep || 0) * i / LAST) : fmtF(exactly(i));
const noise = () => !T ? NaN : past?.survey ? past.survey.noise : [...T.levels].sort((a, b) => a - b)[last() >> 1];
// the second trace: max hold, or what's compared
const blue = () => past?.survey ? past.survey.other?.view : past?.pair ? past.pair.two : holdOn && !isZero() ? hold : null;
// the analyzer doesn't tell how far things are below its bottom line
function noiseText(v = noise()) { const low = T.ref - (T.ndiv || 8) * (T.dbdiv || 10); return v > low + .1 ? fmtL(v, T.unit) : "below " + fmtL(low, T.unit, 0); }

// ---------- drawing ----------
let queued = false;
function draw() {
  if (queued || document.readyState === "loading") return; queued = true;
  canvas.ownerDocument.defaultView.requestAnimationFrame(() => {
    queued = false;
    const r = canvas.getBoundingClientRect(), d = canvas.ownerDocument.defaultView.devicePixelRatio || 1, w = Math.round(r.width * d), h = Math.round(r.height * d);
    if (!w || !h) return;
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    const c = canvas.getContext("2d"); c.setTransform(d, 0, 0, d, 0, 0);
    geo = paint(c, r.width, r.height); readout(); drawStrip(); drawFall();
  });
}
function ticks(a, b, most) {
  const raw = (b - a) / most, p = 10 ** Math.floor(Math.log10(raw)), step = p * [1, 2, 5, 10].find(m => m * p >= raw * .999), out = [];
  for (let n = Math.ceil(a / step - 1e-6); n * step <= b + step * 1e-6; n++) out.push(+(n * step).toPrecision(12));
  return out;
}
// Draw everything for a plot of this size. `print`: for a picture file, with the settings written next to it.
function paint(c, W, H, print) {
  c.fillStyle = BACK; c.fillRect(0, 0, W, H);
  if (!T) return null;
  const zero = isZero(), R = range(), names = !zero && (showNames || panelOpen("ex") || !!past?.pair?.tags), now = ahead() ? S : T, per = now.dbdiv || 10, N = now.ndiv || 8, top = relative() ? 2 * per : now.ref;
  const y0 = (print ? 34 : 6) + (names ? 15 : 0), left = fallOpen() ? 58 : 40, g = { x: left, y: y0, w: W - left - 12, h: H - y0 - (print ? 44 + 16 * marks.length : 20) };
  const xf = f => g.x + g.w * (f - R.start) / (R.stop - R.start);
  const X = g.X = zero ? i => g.x + g.w * i / LAST : i => xf(freqAt(i)), Y = g.Y = v => g.y + g.h * (top - v) / (N * per);
  g.tip = v => clamp(Y(v), g.y + 22, g.y + g.h);   // where a marker points, with room for its number above

  c.lineWidth = 1; c.strokeStyle = GRID; c.fillStyle = DIM; c.font = "11px system-ui, sans-serif"; c.textBaseline = "middle"; c.textAlign = "right"; c.beginPath();
  const skip = g.h / N < 13 ? 2 : 1;
  for (let j = 0; j <= N; j++) {
    const y = Math.round(g.y + g.h * j / N) + .5; c.moveTo(g.x, y); c.lineTo(g.x + g.w, y);
    if (j % skip === 0) c.fillText(String(+(top - j * per).toFixed(2)).replace("-", "−"), g.x - 5, y);
  }
  c.textBaseline = "top"; c.textAlign = "center"; let right = 0;
  for (const v of zero ? ticks(0, S.sweep || 1, g.w / 100) : ticks(R.start, R.stop, g.w / 100)) {
    const x = Math.round(zero ? g.x + g.w * v / (S.sweep || 1) : xf(v)) + .5, t = zero ? fmtT(v) : fmtF(v), w = c.measureText(t).width / 2, at = clamp(x, w + 2, W - w - 2);
    c.moveTo(x, g.y); c.lineTo(x, g.y + g.h);
    if (at - w > right + 8) { c.fillText(t, at, g.y + g.h + 5); right = at + w; }
  }
  c.stroke(); c.strokeStyle = "#39434c"; c.strokeRect(g.x + .5, Math.round(g.y) + .5, g.w, Math.round(g.h));

  c.save(); c.beginPath(); c.rect(g.x, g.y, g.w, g.h + 1); c.clip();
  const line = (arr, color, width) => { c.strokeStyle = color; c.lineWidth = width; c.lineJoin = "round"; c.beginPath(); arr.forEach((v, i) => c.lineTo(X(i), Y(v))); c.stroke(); };
  // The Normal detector puts highs and lows side by side. As one line, noise would be a dense comb that
  // buries small signals, so draw the highs as the line and fill the space down to the lows.
  const comb = S.detector === "normal", edge = (arr, pick) => arr.map((v, i) => pick(v, ((arr[i - 1] ?? v) + (arr[i + 1] ?? v)) / 2)), highs = arr => comb ? edge(arr, Math.max) : arr;
  const dashed = (x0, x1, v) => { c.moveTo(x0, Y(v)); c.lineTo(x1, Y(v)); };
  c.strokeStyle = DIM; c.lineWidth = 1.25; c.setLineDash([6, 4]); c.beginPath();
  if (relative()) dashed(g.x, g.x + g.w, 0);
  const limits = overlay && !relative() && !zero && Math.abs(overlay.freqs[0] - T.start) < 1e3 && Math.abs(overlay.freqs[1] - T.stop) < 1e3;
  if (limits) for (const [, lo, hi, up, down] of overlay.bands) { dashed(xf(lo), xf(hi), overlay.ref30 + up); dashed(xf(lo), xf(hi), overlay.ref30 - down); }
  c.stroke(); c.setLineDash([]); if (!relative() && !zero) paintLimit(c, g, xf, Y);
  if (limits) { c.fillStyle = DIM; c.textAlign = "left"; c.textBaseline = "bottom"; c.fillText("Spec limits, relative to 30 MHz", g.x + 6, Y(overlay.ref30 + overlay.bands[0][3]) - 3); }
  if (!print && (busyMsg || waitingForTrace())) c.globalAlpha = .45;
  const d = tf(shown());
  if (blue()) line(highs(tf(blue())), HOLD, 1.25);
  const lows = comb ? edge(d, Math.min) : past?.survey?.lows;
  if (lows?.length) {
    c.fillStyle = LIVE + "38"; c.beginPath(); highs(d).forEach((v, i) => c.lineTo(X(i), Y(v)));
    for (let i = last(); i >= 0; i--) c.lineTo(X(i), Y(lows[i])); c.fill();
  }
  line(highs(d), LIVE, 1.25);
  c.globalAlpha = 1; if (picture()) paintChanges(c, g, xf);
  if (!print && sel) { c.fillStyle = "#dfe5ea22"; c.fillRect(Math.min(...sel), g.y, Math.abs(sel[1] - sel[0]), g.h); }
  c.textAlign = "center"; c.textBaseline = "bottom"; c.font = "600 11px system-ui, sans-serif";
  marks.forEach((m, n) => {
    const i = idx(m); if (i == null) return;
    const x = X(i), y = g.tip(d[i]);
    c.beginPath(); c.moveTo(x, y - 1); c.lineTo(x - 5, y - 9); c.lineTo(x + 5, y - 9); c.closePath();
    c.strokeStyle = BACK; c.lineWidth = 3; c.stroke(); c.strokeText(n + 1, x, y - 10);
    c.fillStyle = n === cur || print ? "#fff" : DIM; c.fill(); c.fillText(n + 1, x, y - 10);
  });
  if (!print && hover != null && !drag) {
    const x = Math.round(X(hover)) + .5; c.strokeStyle = "#ffffff30"; c.lineWidth = 1; c.beginPath(); c.moveTo(x, g.y); c.lineTo(x, g.y + g.h); c.stroke();
    c.fillStyle = LIVE; c.beginPath(); c.arc(x, Y(d[hover]), 3, 0, 7); c.fill();
  }
  c.restore();
  if (names) drawNames(c, g, R, xf, Y);
  if (print) caption(c, g, W);
  return g;
}
function caption(c, g, W) {
  c.font = "600 14px system-ui, sans-serif"; c.fillStyle = INK; c.textAlign = "left"; c.textBaseline = "top"; c.fillText(S.model || "", g.x, 9);
  c.font = "12px system-ui, sans-serif"; c.fillStyle = DIM; c.textAlign = "right"; c.fillText((past ? new Date(past.at) : new Date()).toLocaleString(), W - 12, 10);
  c.textAlign = "left";
  let y = g.y + g.h + 23; const R = range(), part = isZero() ? "Zero span at " + fmtF(T.start) : past?.survey ? `Survey, ${fmtF(tidy(R.start))} to ${fmtF(tidy(R.stop))}` : `Center ${fmtF((T.start + T.stop) / 2)}   Span ${fmtF(T.stop - T.start)}`;
  c.fillText(`${part}   Ref ${fmtL(T.ref, T.unit)}   ${T.dbdiv || 10} dB/div   Atten ${S.att} dB   RBW ${fmtF(S.rbw)}   VBW ${fmtF(S.vbw)}   Sweep ${fmtT(S.sweep || 0)}${relative() ? "   relative to a stored reference" : ""}${avgOn && avg ? "   average of " + avgN : ""}${past?.survey ? surveyNote() : past?.pair ? pairNote() : holdOn ? "   blue: max hold" : ""}`, g.x, y);
  c.fillStyle = INK;
  markRows().forEach(r => { y += 16; c.fillText([r.n, r.at, r.level, r.df, r.dl, r.name].filter(Boolean).join("   "), g.x, y); });
}
function readout() {
  const out = $("readout"); if (hover == null || !T) { out.replaceChildren(); return; }
  const val = (cls, v) => [el("i", "key " + cls), el("b", "", fmtL(v, unit()))];
  out.replaceChildren(el("b", "", where(hover)), " ", ...val("now", tf(shown())[hover]), ...(blue() ? val("hold", tf(blue())[hover]) : []));
}
new ResizeObserver(draw).observe(canvas);
document.addEventListener("DOMContentLoaded", draw);   // not before: some of what draws is in the scripts after this one

// ---------- markers ----------
// the trace point a marker sits on, if it's in the picture
function idx(m) {
  if (!m || !T || "t" in m !== isZero()) return null;
  const i = Math.round(("t" in m ? m.t : (m.f - T.start) / (T.stop - T.start)) * last());
  return i >= 0 && i <= last() ? i : null;
}
const markAt = i => isZero() ? { t: i / LAST } : { f: exactly(i) };
const markNow = () => idx(marks[cur]);
function setMark(m, another) {
  if (another && marks.length < 8) { marks.push(m); cur = marks.length - 1; } else if (another) return log("Eight markers is the most. Remove one first.", true); else marks[cur] = m;
  showMarks(); draw();
}
function clearMarks() { marks = []; cur = 0; showMarks(); draw(); }
function markRows() {
  const d = tf(shown()), one = marks[0], i1 = idx(one);
  return marks.map((m, n) => {
    const i = idx(m), at = "t" in m ? m.t * (S.sweep || 0) : m.f, same = n && "t" in m === "t" in one, gap = same && ("t" in m ? (m.t - one.t) * (S.sweep || 0) : m.f - one.f), show = "t" in m ? fmtT : fmtF;
    return { n: n + 1, at: show(at), level: i == null ? "off screen" : fmtL(d[i], unit()), df: same ? (gap < 0 ? "−" : "+") + show(Math.abs(gap)) : "",
      dl: same && i != null && i1 != null ? plus((Math.round((d[i] - d[i1]) * 10) / 10 || 0).toFixed(1)) + " dB" : "", name: "f" in m ? namesNear(m.f) : "" };
  });
}
function showMarks() {
  const box = $("mkrows"); if (!T) return;
  while (box.children.length > marks.length) box.lastChild.remove();
  while (box.children.length < marks.length) {
    const tr = el("tr"); for (let i = 0; i < 6; i++) tr.append(el("td"));
    const td = el("td"), b = el("button", "", "×"); b.title = "Remove this marker"; td.append(b); tr.append(td); box.append(tr);
  }
  // change the text in place: replacing the elements would swallow clicks
  markRows().forEach((r, n) => { const tr = box.children[n]; tr.className = n === cur ? "cur" : ""; [r.n, r.at, r.level, r.df, r.dl, r.name].forEach((t, i) => { if (tr.children[i].textContent !== String(t)) tr.children[i].textContent = t; }); });
  const d = tf(shown()), h = highest(d);
  if (!d.length) return $("stats").replaceChildren();   // a survey that has just begun
  $("stats").replaceChildren("Highest", el("b", "", `${where(h)}, ${fmtL(d[h], unit())}`), ...(relative() ? [] : isZero() ? ["Average", el("b", "", fmtL(d.reduce((a, b) => a + b) / d.length, unit()))] : ["Noise", el("b", "", noiseText())]));
}
$("mkrows").addEventListener("click", e => {
  const tr = e.target.closest("tr"); if (!tr) return;
  const n = [...tr.parentNode.children].indexOf(tr);
  if (e.target.closest("button")) { marks.splice(n, 1); cur = clamp(cur > n ? cur - 1 : cur, 0, Math.max(0, marks.length - 1)); } else cur = n;
  showMarks(); draw();
});
// Where the analyzer's own spike at 0 Hz ends. Frequencies can be off by 1.7% of the span, so it isn't always where it belongs, see guard.rs
function pastSpike(by) {
  const big = i => T.levels[i] >= (T.unit === "dBm" ? Math.min(T.ref, -10) : T.ref), near = .02 * last() - T.start / by, rbw = S.rbw || 0; let i = 0;
  while (i < near && !big(i)) i++;
  if (i >= near) return Math.max(20 * rbw, 6 * by);
  while (i < last() && big(i + 1)) i++;
  return Math.max(20 * rbw, 6 * by, T.start + (i + 1) * by + 5 * rbw);
}
// that spike doesn't count as a signal
function firstReal() {
  if (isZero()) return 0;
  const by = (T.stop - T.start) / last(), i = Math.ceil(((past?.survey ? 20 * (S.rbw || 0) + by / 2 : pastSpike(by)) - T.start) / by);
  return i > 0 && i < last() ? i : 0;
}
// the part of the trace that's in the picture
function inPicture() {
  if (isZero()) return [0, last()];
  const R = range(), first = firstReal(), at = f => clamp((f - T.start) / (T.stop - T.start), 0, 1) * last(), a = Math.max(first, Math.ceil(at(R.start))), b = Math.floor(at(R.stop));
  return a < b ? [a, b] : [first, last()];
}
function highest(d) { const [a, b] = inPicture(); let best = a; for (let i = a; i <= b; i++) if (d[i] > d[best]) best = i; return best; }
function peak() { if (T?.levels.length) setMark(markAt(highest(tf(shown())))); }
function nextPeak() {
  const now = T && markNow(); if (!T || now == null || isZero()) return peak();
  const d = tf(shown()), [from, to] = inPicture(), next = findSignals(d, T.start, T.stop, {}, S.rbw || 0).find(s => s.i >= from && s.i <= to && s.i !== now && Math.abs(s.i - now) > 3 && d[s.i] <= d[now]);
  if (next) setMark(markAt(next.i)); else log("No lower peak stands out from the noise.");
}
function markerToCenter() {
  if (!T || isZero()) return; if (markNow() == null) peak();
  const f = marks[cur].f, R = range(), half = Math.min((R.stop - R.start) / 2, f, maxHz() - f);
  goTo(f - half, f + half, 0);
}
$("peak").onclick = peak; $("nextpeak").onclick = nextPeak; $("mk2cf").onclick = markerToCenter; $("clrmk").onclick = clearMarks;

// ---------- zooming and moving ----------
// The picture follows at once. The analyzer gets the new range when the hand rests, since each change costs it a sweep.
let viewTimer;
function goTo(start, stop, wait = 250) {
  if (past?.survey) return goInSurvey(start, stop);
  if (!past && (tuning || S.explore?.listening)) return;   // until the sound is there, a turn of the wheel would leave the station again
  const [lo, hi] = past?.pair || onlyEnlarges() ? [T.start, T.stop] : [0, maxHz()], span = clamp(stop - start, 1e3, hi - lo), mid = clamp((start + stop) / 2, lo + span / 2, hi - span / 2);
  wish = { start: mid - span / 2, stop: mid + span / 2 }; draw(); clearTimeout(viewTimer);
  if (onlyEnlarges()) return log("This only enlarges the picture. The band watch goes on with its whole range.");
  if (live()) viewTimer = setTimeout(sendView, wait); else log(past ? "This only enlarges the picture. Go back to live to measure there." : "Paused: this only enlarges the picture. Click Run to measure there.");
}
async function sendView(now) {
  const w = wish; if (!w || !live() && !now || watching()) return;
  const round = v => tidy(v, (w.stop - w.start) / 100), span = round(w.stop - w.start), mid = clamp(round((w.start + w.stop) / 2), span / 2, maxHz() - span / 2);
  if (await act("view", { center: mid, span })) log("");
  if (wish === w) { wish = null; draw(); }
}
function zoom(k) {
  if (!T) return; if (isZero()) return stepSetting("sweep", k < 1 ? -1 : 1);   // there, the axis is time
  const R = range(), i = markNow(), c = i == null ? (R.start + R.stop) / 2 : marks[cur].f;   // the marker stays where it is
  goTo(c - (c - R.start) * k, c + (R.stop - c) * k);
}
function move(d) { if (!T || isZero()) return; const R = range(), by = d * (R.stop - R.start) / 10; goTo(R.start + by, R.stop + by); }
function back() {
  if (past?.survey) return backInSurvey();
  if (S.explore?.listening) return stopListen();   // back to the band
  if (NF.watch) return stopWatch();
  if (wish && (!live() || watching())) { wish = null; return draw(); }
  if (past) return backToLive();
  if (atWork()) return;
  const v = views.pop(); $("back").disabled = !views.length;
  if (v) { goingBack = true; goTo(v.start, v.stop, 0); } else if (S.span === 0) S.span_mode === "zero" ? act("linear") : set("span", "full");
}
$("zin").onclick = () => zoom(.5); $("zout").onclick = () => zoom(2); $("back").onclick = back;

const pos = e => { const r = canvas.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
function pointAt(x) {
  const share = (x - geo.x) / geo.w, R = range(); if (share < 0 || share > 1) return null;
  const i = Math.round(isZero() ? share * LAST : (R.start + share * (R.stop - R.start) - T.start) / (T.stop - T.start) * last());
  return i < 0 || i > last() ? null : i;
}
// the point of the trace nearest to a click, so that the tip of a peak or the bottom of a dip is easy to hit
function nearest(p) {
  const at = pointAt(p.x); if (at == null) return null;
  const d = tf(shown()); let best = at, dist = Infinity;
  for (const s of [-1, 1]) for (let i = at; i >= 0 && i <= last() && Math.abs(geo.X(i) - p.x) <= 7; i += s) {
    const q = Math.hypot(geo.X(i) - p.x, geo.Y(d[i]) - p.y); if (q < dist) { best = i; dist = q; }
  }
  const slope = (d[best] - d[best - 1]) * (d[best] - d[best + 1]) < 0;
  return slope && dist > 25 ? at : best;   // a click far from the trace means what's straight below, unless that's a tip
}
// zoom into what was marked with Shift + drag
function zoomTo() {
  if (!sel) return;
  const R = range(), at = x => R.start + (R.stop - R.start) * (x - geo.x) / geo.w, [a, b] = sel.sort((a, b) => a - b); sel = null;
  if (!isZero() && b - a > 6) goTo(at(a), at(b), 0);
}
const overMark = p => { const d = tf(shown()); return marks.findIndex(m => { const i = idx(m); return i != null && Math.abs(geo.X(i) - p.x) < 8 && p.y < geo.tip(d[i]) + 3 && p.y > geo.tip(d[i]) - 24; }); };
const overScale = p => p.x < geo.x;
let onPlotClick = () => false;   // Explore listens to what's clicked
canvas.addEventListener("pointerdown", e => {
  if (e.button || !T || !geo) return;
  const p = pos(e), R = range(); if (overScale(p)) return;
  drag = { x: p.x, start: R.start, stop: R.stop, box: e.shiftKey, mark: overMark(p), far: false };
  try { canvas.setPointerCapture(e.pointerId); } catch (x) { /* the pointer is gone already */ }
});
canvas.addEventListener("pointermove", e => {
  if (!T || !geo) return;
  const p = pos(e); hover = overScale(p) ? null : pointAt(p.x);
  if (!drag) canvas.style.cursor = overScale(p) ? "ns-resize" : overMark(p) >= 0 ? "ew-resize" : "";
  else {
    if (Math.abs(p.x - drag.x) > 4) drag.far = true;
    if (drag.far && drag.mark >= 0) { const i = pointAt(clamp(p.x, geo.x, geo.x + geo.w)); cur = drag.mark; if (i != null) setMark(markAt(i)); }
    else if (drag.far && drag.box) sel = [clamp(drag.x, geo.x, geo.x + geo.w), clamp(p.x, geo.x, geo.x + geo.w)];
    else if (drag.far && !isZero()) { const by = (drag.x - p.x) / geo.w * (drag.stop - drag.start); canvas.style.cursor = "grabbing"; goTo(drag.start + by, drag.stop + by, 600); }
  }
  draw();
});
canvas.addEventListener("pointerup", e => {
  if (!drag) return;
  const was = drag, p = pos(e); drag = null; canvas.style.cursor = "";
  if (sel) zoomTo(); else if (was.far) { if (was.mark < 0 && wish && live()) { clearTimeout(viewTimer); sendView(); } }
  else if (was.mark >= 0) { cur = was.mark; showMarks(); }
  else { const i = nearest(p); if (i != null && !onPlotClick(i)) setMark(markAt(i), e.shiftKey && marks.length > 0); }
  draw();
});
canvas.addEventListener("pointercancel", () => { drag = sel = null; draw(); });
canvas.addEventListener("pointerleave", () => { hover = null; draw(); });
canvas.addEventListener("wheel", e => {
  e.preventDefault(); if (!T || !geo || !e.deltaY) return;
  const p = pos(e), dy = clamp(e.deltaY * (e.deltaMode ? 33 : 1), -100, 100);
  if (overScale(p)) return stepSetting("ref", dy < 0 ? 1 : -1);
  if (isZero()) return stepSetting("sweep", dy < 0 ? -1 : 1);
  const R = range(), f = R.start + (R.stop - R.start) * clamp((p.x - geo.x) / geo.w, 0, 1), k = Math.exp(dy * .0025);
  goTo(f - (f - R.start) * k, f + (R.stop - f) * k);
}, { passive: false });

// ---------- max hold, average, reference ----------
function resetHold() { hold = null; avg = null; avgN = 0; holdFor = ""; }
const LIVE_ONLY = "That works in the live picture only.";
function setHold(on) { if (picture()) return log(LIVE_ONLY); holdOn = on; hold = null; holdFor = ""; $("hold").classList.toggle("on", on); draw(); }
function setAvg(on) { if (past) return log(LIVE_ONLY); avgOn = on; avg = null; avgN = 0; $("avg").classList.toggle("on", on); draw(); }
function setRel(on) { relOn = on; $("relref").classList.toggle("on", on); showMarks(); draw(); }
function startOver() { resetHold(); draw(); }
function storeRef() {
  if (!T) return; if (picture()) return log(LIVE_ONLY);
  refTrace = { start: T.start, stop: T.stop, unit: T.unit, levels: shown().slice() };
  $("relref").disabled = false; setRel(true);
  log("Reference stored. The plot now shows the difference to it: 0 dB means no change.");
}
function accumulate() {
  const L = T.levels;
  if (holdOn) hold = hold ? hold.map((v, i) => Math.max(v, L[i])) : L.slice();
  if (avgOn) { avgN = Math.min(avgN + 1, 16); avg = avg ? avg.map((v, i) => v + (L[i] - v) / avgN) : L.slice(); }
}
$("hold").onclick = () => setHold(!holdOn); $("avg").onclick = () => setAvg(!avgOn); $("clr").onclick = startOver;
$("setref").onclick = storeRef; $("relref").onclick = () => setRel(!relOn);
$("which").onchange = () => { resetHold(); draw(); };

// ---------- reading the analyzer ----------
let frames = [];
// returns true if there's nothing to read now
async function grab() {
  const j = await api("/api/trace?which=" + $("which").value);
  if (j.busy) { if (j.survey) followSurvey(); if (j.check) followCheck(); showBusy(j.survey && past?.survey ? null : j.busy); return true; }
  if (busyMsg) showBusy(null);
  skew = j.t - Date.now(); showGuard(j.guard); showTurbo(j.turbo); showRec(j.rec); j.at = performance.now();
  frames = [...frames.filter(t => j.at - t < 3000), j.at]; if (running) $("fps").textContent = (frames.length / 3).toFixed(1) + " traces/s";
  frontTrace($("which").value, j); if (past) return draw();   // it goes on in the waterfall
  const prev = T;
  const moved = prev && (prev.start !== j.start || prev.stop !== j.stop);
  if (moved && !j.fresh && j.sweep < .4 && prev.stop > prev.start && j.stop > j.start) {
    // someone is turning the analyzer's own knob: its trace is nonsense until it has settled, so only move the scale
    Object.assign(S, { start: j.start, stop: j.stop, center: (j.start + j.stop) / 2, span: j.stop - j.start, ref: j.ref, dbdiv: j.dbdiv, ndiv: j.ndiv, at: j.at });
    fill(); return draw();
  }
  T = j;
  if (moved && prev.stop > prev.start && !goingBack) { views = [...views.slice(-29), { start: prev.start, stop: prev.stop }]; $("back").disabled = false; }
  if (moved) { goingBack = false; if (watching()) wish = null; }
  if (moved || prev && (prev.ref !== T.ref || prev.dbdiv !== T.dbdiv)) { resetHold(); refreshSettings(); }
  if (refTrace && !fits()) {
    log(`Stored reference cleared: the ${refTrace.unit === T.unit ? "frequency range" : "unit"} changed.`, true);
    refTrace = null; setRel(false); $("relref").disabled = true;
  }
  if (T.fresh) accumulate();   // leftovers of the sweep before a change would stay in max hold for good
  draw(); showMarks(); afterTrace();
}
// browsers slow down timers in hidden windows, so use one of a window that's visible
const rest = ms => new Promise(r => (docs.find(d => !d.hidden) ?? document).defaultView.setTimeout(r, ms));
async function loop() {
  for (;;) {
    let nothing = !polling();
    if (!nothing) { try { nothing = await grab(); showTrouble(""); } catch (e) { showTrouble(e.message); await rest(1000); } }
    await rest(nothing ? 300 : 5);   // the server leaves the analyzer time to sweep
  }
}

// ---------- saving ----------
function savePicture() {
  if (!T) return;
  const c = document.createElement("canvas"), x = c.getContext("2d"), W = 1200, top = 675 + 16 * marks.length, B = stripOpen() ? 76 : 0, H = top + B, F = fallOpen() && !picture() ? timeView().n + 36 : 0;
  c.width = 2 * W; c.height = 2 * (H + F); x.scale(2, 2); const g = paint(x, W, top, true); x.fillStyle = BACK; x.fillRect(0, top, W, B + F);
  if (B) { paintStrip(x, g, range(), top, 54); x.font = "11px system-ui, sans-serif"; x.fillStyle = DIM; x.textAlign = "left"; x.textBaseline = "middle"; x.fillText(`How busy it was, ${fromTo(BW.data.from, BW.data.to)}`, g.x, top + 64); }
  if (F) { paintFall(x, g.x, H + 6, g.w, F - 36); x.textAlign = "left"; x.fillText(`Waterfall, ${fallDays()}. Colors from ${minus(tint?.lo)} (dark) to ${minus(tint?.hi)} ${T.unit} (bright)`, g.x, H + F - 12); }
  c.toBlob(b => download(b, "png"));
}
function saveCsv() {
  if (!T) return; if (past?.survey) return saveSurveyCsv(); if (past?.pair) return savePairCsv();
  const cols = [["freq_hz", i => isZero() ? T.start : Math.round(freqAt(i))], ...(isZero() ? [["time_s", i => ((S.sweep || 0) * i / LAST).toPrecision(5)]] : []), ["level", i => T.levels[i].toFixed(2)]];
  if (holdOn && hold) cols.push(["max_hold", i => hold[i].toFixed(2)]);
  if (avgOn && avg) cols.push(["average", i => avg[i].toFixed(2)]);
  if (fits()) cols.push(["reference", i => refTrace.levels[i].toFixed(2)], ["relative_db", i => (shown()[i] - refTrace.levels[i]).toFixed(2)]);
  const rows = T.levels.map((_, i) => cols.map(c => c[1](i)).join(","));
  download(new Blob([`# ${S.model}  RBW ${S.rbw} VBW ${S.vbw} sweep ${S.sweep} att ${S.att} ref ${T.ref} ${T.unit}\n${cols.map(c => c[0]).join(",")}\n${rows.join("\n")}\n`], { type: "text/csv" }), "csv");
}
