// The chart of a data log, below the plot: levels, frequencies and widths, one below the other over the same time. The program puts
// together what's in every column, so it's quick for a second and for a week. A click shows what the analyzer's screen looked like then.
const logMap = $("logmap"), logTip = $("logtip"), chartOpen = () => !$("logbox").hidden;
// `view`: {from, to} in ms, or {last}: the newest so many ms, with 0 for everything. `had`: what `data` is the answer to. `only`: the number
// of a signal that's shown alone. `at`: where the mouse is, `pull`: what it drags, and `box`: what it marks. `plan`: where everything is
const LC = { view: { last: 0 }, data: null, had: "", readAt: 0, reading: false, version: 0, only: null, at: null, pull: null, box: null, plan: null, queued: false, pic: document.createElement("canvas"), picFor: "" };
const LOG_SHOWN = { level: true, hz: true, width: false, noise: false, change: false, ppm: false };
try { Object.assign(LOG_SHOWN, JSON.parse(localStorage.getItem("easyate_logshow"))); } catch (e) { /* there's none yet */ }

// ---------- what's in view ----------
// the log in the chart, if it's the one that's running
const growing = () => LG.run?.name === LG.open ? LG.run : null;
function logEnds() { const all = LC.data?.total, run = growing(), first = all?.first || run?.began || LC.data?.began || 0; return { first, last: Math.max(all?.last ?? 0, run?.last ?? 0, first + 1000) }; }
function logView() { const { from, to, last: long } = LC.view, { first, last } = logEnds(); return from != null ? { from, to } : { from: long ? Math.max(first, last - long) : first, to: last }; }
// Look at this part of it. At the end of a log that's still running, the chart goes along
function lookAtLog(from, to) {
  const { first, last } = logEnds(), all = last - first, long = Math.max(to - from, 200); if (long >= all) LC.view = { last: 0 };
  else { const a = clamp(from, first, last - long); LC.view = growing() && a + long > last - .01 * long ? { last: long } : { from: a, to: a + long }; }
  showSpan(); drawLog(); followChart();
}
function showSpan() { for (const b of document.querySelectorAll("#logbox [data-last]")) b.classList.toggle("on", LC.view.last === +b.dataset.last * 1e3); }
// Ask for what's in view: at once when that has changed, and again and again while something is added at its end
async function followChart() {
  if (!LG.open || LC.reading || !chartOpen() && !panelOpen("dl")) return;
  const name = LG.open, { from, to } = logView(), fixed = LC.view.from != null, all = !fixed && !LC.view.last, n = Math.round(clamp((chartOpen() ? logMap.getBoundingClientRect().width : 700) - 76, 200, 4000));
  const want = [name, n, fixed ? from + " " + to : LC.view.last].join(" "), grows = growing() && (!fixed || to >= logEnds().last), now = performance.now(); if (want === LC.had && !(grows && now - LC.readAt > clamp((to - from) / n, 300, 1e4))) return;
  LC.reading = true; let data = null;
  try { data = await api(`/api/log?name=${encodeURIComponent(name)}&columns=${n}${all ? "" : `&from=${from}&to=${to}`}`); } catch (e) { if (name === LG.open && want !== LC.had) log(e.message, true); }
  LC.reading = false; LC.readAt = now; if (name !== LG.open) return followChart(); LC.had = want;
  // (the first look at the test signal is right before the first sweep)
  if (data) { for (const c of data.checks) c.t = Math.max(c.t, data.total.first ?? c.t); LC.data = data; LC.version++; }
  drawLog(); fillLog(); followChart();   // something else may be wanted by now
}
setInterval(followChart, 250);
const readLogAgain = () => { LC.had = ""; followChart(); };

// ---------- drawing ----------
function drawLog() { if (LC.queued || !chartOpen()) return; LC.queued = true; logMap.ownerDocument.defaultView.requestAnimationFrame(() => { LC.queued = false; if (chartOpen()) paintLogMap(); }); }
const inkOf = i => i < 0 ? DIM : LOG_INKS[i], shownNow = () => ({ ...LOG_SHOWN, only: LC.only });
function paintLogMap() {
  const r = logMap.getBoundingClientRect(), d = logMap.ownerDocument.defaultView.devicePixelRatio || 1, w = Math.round(r.width * d), h = Math.round(r.height * d); if (!w || !h) return;
  if (logMap.width !== w || logMap.height !== h) { logMap.width = w; logMap.height = h; }
  const c = logMap.getContext("2d"), view = logView(); c.setTransform(d, 0, 0, d, 0, 0); c.fillStyle = BACK; c.fillRect(0, 0, r.width, r.height);
  if (!LC.data) { LC.plan = null; c.fillStyle = DIM; c.font = "12px system-ui, sans-serif"; c.textAlign = "center"; c.textBaseline = "middle"; c.fillText(LG.open ? "Waiting for the first sweeps…" : "", r.width / 2, r.height / 2); return showLogTip(); }
  // what doesn't move with the mouse is painted only once
  const key = [LC.version, w, h, view.from, view.to, JSON.stringify(shownNow())].join();
  if (key !== LC.picFor) { LC.picFor = key; LC.pic.width = w; LC.pic.height = h; const p = LC.pic.getContext("2d"); p.setTransform(d, 0, 0, d, 0, 0); LC.plan = paintChart(p, r.width, r.height, LC.data, view, shownNow()); }
  c.drawImage(LC.pic, 0, 0, r.width, r.height); const g = LC.plan, up = (x, color) => { c.fillStyle = color; c.fillRect(Math.round(x), g.top, 1, g.bottom - g.top); };
  if (LC.box) { c.fillStyle = "#dfe5ea22"; c.fillRect(Math.min(...LC.box), g.top, Math.abs(LC.box[1] - LC.box[0]), g.bottom - g.top); }
  const then = past?.pair?.log === LG.open ? g.X(past.at) : null;
  if (then != null && then >= g.left && then <= g.right) { up(then, "#ffffff8c"); c.fillStyle = "#fff"; c.beginPath(); c.moveTo(then + .5, g.top); c.lineTo(then - 4, g.top - 6); c.lineTo(then + 5, g.top - 6); c.fill(); }
  const k = LC.at && !LC.pull ? columnAt(LC.at.x) : null;
  if (k != null) {
    up(g.X(LC.data.from + (k + .5) * LC.data.step), "#ffffff30");
    for (const { row, Y } of g.rows) for (const q of row.curves) if (q.mean[k] != null) { c.fillStyle = inkOf(q.i); c.strokeStyle = BACK; c.lineWidth = 2; c.beginPath(); c.arc(g.X(LC.data.from + (k + .5) * LC.data.step), Y(q, q.mean[k]), 3.5, 0, 7); c.stroke(); c.fill(); }
  }
  showLogTip(k);
}
// The whole chart for a part of a log. Tells where everything is
function paintChart(c, W, H, data, view, show) {
  const left = 64, right = W - 12, foot = 20, signals = data.signals.map((s, i) => ({ s, i })).filter(({ i }) => show.only == null || show.only === i);
  const rows = ["level", "hz", "width"].filter(k => show[k]).map(k => logRow(data, k, show)).filter(Boolean);
  // one line for each signal that wasn't always there, and one for each with a limit
  const lanes = [...signals.filter(({ s }) => !s.raw && s.there.all < .999).map(x => ({ ...x, kind: "there" })), ...signals.filter(({ s }) => s.limit != null).map(x => ({ ...x, kind: "event" }))];
  c.fillStyle = BACK; c.fillRect(0, 0, W, H); c.font = "11px system-ui, sans-serif"; c.lineWidth = 1; c.textBaseline = "middle";

  // the names, which can be clicked
  const names = []; let x = left; const all = data.signals.map(nameOfSignal), most = Math.max(60, (right - left) / all.length - 26);
  all.forEach((name, i) => {
    let t = name; while (c.measureText(t).width > most) t = t.slice(0, -2).trimEnd() + "…"; const w = c.measureText(t).width; if (data.signals.length < 2 && !data.signals[0].name && !show.noise) return;
    c.globalAlpha = show.only == null || show.only === i ? 1 : .4; c.fillStyle = inkOf(i); c.fillRect(x, 9, 12, 3); c.fillStyle = INK; c.textAlign = "left"; c.fillText(t, x + 17, 11); names.push({ i, x: x - 4, w: w + 25 }); x += w + 34;
  });
  if (show.noise && rows[0]?.curves.some(q => q.i < 0)) { c.globalAlpha = 1; c.fillStyle = DIM; c.fillRect(x, 9, 12, 3); c.fillStyle = INK; c.fillText("Noise", x + 17, 11); }
  c.globalAlpha = 1;

  const top = names.length || show.noise ? 24 : 10, bottom = H - foot, high = 5, step = high + 3, tall = kind => { const n = lanes.filter(x => x.kind === kind).length; return n && Math.max(n * step, 14); }, lanesHigh = lanes.length ? tall("there") + tall("event") + 5 : 0, room = bottom - top - lanesHigh, X = t => left + (t - view.from) / (view.to - view.from) * (right - left), parts = rows.reduce((n, r) => n + LOG_ROWS[r.kind].part, 0) || 1;
  const at = k => X(data.from + (k + .5) * data.step), per = X(data.from + data.step) - X(data.from), from = clamp(Math.floor((view.from - data.from) / data.step) - 1, 0, data.sweeps.length - 1), to = clamp(Math.ceil((view.to - data.from) / data.step) + 1, 0, data.sweeps.length - 1);
  const filled = []; for (let k = from; k <= to; k++) if (data.sweeps[k]) filled.push(k);
  const placed = []; let y = top;
  rows.forEach((row, n) => { const end = n === rows.length - 1 ? top + room : y + (room - 9 * (rows.length - 1)) * LOG_ROWS[row.kind].part / parts; const a = y, b = end; placed.push({ row, top: a, bottom: b, Y: (q, v) => b - ((v - q.off) * q.by - row.lo) / (row.hi - row.lo) * (b - a) }); y = end + 9; });
  // their titles go into a corner where no curve is. If there's none, they get some room above the curves
  c.font = "10.5px system-ui, sans-serif";
  for (const p of placed) {
    const wide = p.wide = c.measureText(p.row.title).width + 9, over = (a, b, y) => a < y + 17 && b > y - 2, free = ([x, y]) => !p.row.curves.some(q => q.limit != null && over(p.Y(q, q.limit), p.Y(q, q.limit), y) || filled.some(k => at(k) > x - 4 && at(k) < x + wide + 4 && q.mean[k] != null && over(p.Y(q, q.highest[k]), p.Y(q, q.lowest[k]), y)));
    p.title = [[left + 2, p.top + 2], [right - wide - 1, p.top + 2], [left + 2, p.bottom - 16], [right - wide - 1, p.bottom - 16]].find(free); if (!p.title) { p.title = [left + 2, p.top + 2]; p.row.hi += (p.row.hi - p.row.lo) * 17 / (p.bottom - p.top - 17); }
  }
  c.font = "11px system-ui, sans-serif";

  // the grid
  c.strokeStyle = GRID; c.fillStyle = DIM; c.beginPath(); const times = timeMarks(view.from, view.to, (right - left) / 84);
  for (const [t] of times) for (const p of placed) { const at = Math.round(X(t)) + .5; c.moveTo(at, p.top); c.lineTo(at, p.bottom); }
  c.textAlign = "right";
  for (const p of placed) for (const [v, text] of marksOf(p.row, Math.max(2, (p.bottom - p.top) / 26))) {
    const at = Math.round(p.bottom - (v - p.row.lo) / (p.row.hi - p.row.lo) * (p.bottom - p.top)) + .5; c.moveTo(left, at); c.lineTo(right, at); if (at > p.top + 3 && at < p.bottom - 2) c.fillText(text, left - 6, at);
  }
  c.stroke();

  // when nothing was measured
  const inside = (a, b) => [clamp(X(a), left, right), clamp(X(b), left, right)];
  for (const [a, b] of data.breaks) { const [p, q] = inside(a, b); if (q - p < 1) continue; c.fillStyle = "#ffffff0d"; c.fillRect(p, top, q - p, room); if (q - p > 110 && placed.length) { c.fillStyle = DIM; c.textAlign = "center"; c.fillText("Nothing measured", (p + q) / 2, (placed[0].top + placed[0].bottom) / 2); } }

  // the curves
  for (const { row, top: a, bottom: b, Y, title: [x, y], wide } of placed) {
    c.save(); c.beginPath(); c.rect(left, a, right - left, b - a); c.clip();
    for (const q of row.curves) {
      const pieces = piecesOf(q, data, from, to), line = new Path2D(), band = new Path2D(), y = v => Y(q, v); for (const p of pieces) drawPiece(p, q, at, y, line, band);
      const ink = inkOf(q.i); c.globalAlpha = q.i < 0 ? .12 : .28; c.fillStyle = ink; c.fill(band); c.globalAlpha = q.i < 0 ? .7 : 1; c.strokeStyle = ink; c.lineWidth = 1.5; c.lineJoin = "round"; c.stroke(line);
      // single sweeps, once they're far enough apart
      if ((to - from) * per > 7 * filled.length) { c.beginPath(); for (const p of pieces) for (const k of p) { c.moveTo(at(k) + 2, y(q.mean[k])); c.arc(at(k), y(q.mean[k]), 2, 0, 7); } c.fill(); }
      if (q.limit != null) { const l = Math.round(y(q.limit)) + .5; c.lineWidth = 1; c.setLineDash([5, 4]); c.beginPath(); c.moveTo(left, l); c.lineTo(right, l); c.stroke(); c.setLineDash([]); }
      c.globalAlpha = 1;
    }
    c.restore(); c.strokeStyle = "#39434c"; c.lineWidth = 1; c.strokeRect(left + .5, Math.round(a) + .5, Math.round(right - left), Math.round(b - a));
    c.font = "10.5px system-ui, sans-serif"; c.textAlign = "left"; c.textBaseline = "top"; c.fillStyle = BACK + "c0"; c.fillRect(Math.round(x), Math.round(y), wide, 15); c.fillStyle = DIM; c.fillText(row.title, x + 4, y + 2); c.font = "11px system-ui, sans-serif"; c.textBaseline = "middle";
  }
  // sweeps that got lost
  if (placed.length) { c.fillStyle = "#ff7272"; for (let k = from; k <= to; k++) if (data.missed[k]) c.fillRect(at(k) - Math.max(1, per) / 2, placed[0].bottom - 3, Math.max(1, per), 3); }

  // when they were there, and beyond their limit
  const bars = [];
  c.save(); c.beginPath(); c.rect(left, top + room, right - left, lanesHigh); c.clip();
  let l = top + room + 5; const labels = [];
  for (const [kind, text] of [["there", "On the air"], ["event", "Events"]]) {
    const some = lanes.filter(x => x.kind === kind); let y = l + (tall(kind) - some.length * step + 3) / 2; if (some.length) labels.push([text, l + tall(kind) / 2]);
    for (const { s, i } of some) {
      c.fillStyle = "#ffffff0f"; c.fillRect(left, y, right - left, high); c.fillStyle = inkOf(i);
      if (kind === "there") { for (const [a, b, much] of runsOf(s.there, data, from, to)) { c.globalAlpha = .25 + .75 * much; c.fillRect(X(data.from + a * data.step), y, Math.max(2, (b - a) * per), high); } c.globalAlpha = 1; }
      else for (const [a, b] of data.events.bars[i]) { const p = X(a), w = Math.max(2, X(b) - p); c.fillRect(p, y, w, high); } bars.push({ i, kind, y }); y += step;
    }
    l += tall(kind);
  }
  c.restore(); c.fillStyle = DIM; c.textAlign = "right"; for (const [text, y] of labels) c.fillText(text, left - 6, y);

  // the time
  c.textBaseline = "top"; c.textAlign = "center"; c.fillStyle = DIM; let end = 0;
  for (const [t, text] of times) { const w = c.measureText(text).width / 2, p = clamp(X(t), left + w - 20, W - w - 2); if (p - w > end + 8) { c.fillText(text, p, bottom + 5); end = p + w; } }
  // looks at the test signal, and new settings
  const small = (t, color) => { const p = X(t); if (p < left || p > right) return; c.fillStyle = color; c.beginPath(); c.moveTo(p, bottom); c.lineTo(p - 3.5, bottom + 5); c.lineTo(p + 3.5, bottom + 5); c.fill(); };
  for (const { t } of data.checks) small(t, HOLD); for (const { t } of data.changes) small(t, INK);
  // notes, with as much of their text as there's room for
  const flags = data.notes.map(n => ({ ...n, x: X(n.t) })).filter(n => n.x >= left - 1 && n.x <= right + 1).sort((a, b) => a.x - b.x); c.textAlign = "left"; c.textBaseline = "middle";
  flags.forEach((n, i) => {
    c.strokeStyle = INK + "80"; c.setLineDash([2, 3]); c.beginPath(); c.moveTo(Math.round(n.x) + .5, top); c.lineTo(Math.round(n.x) + .5, top + room); c.stroke(); c.setLineDash([]);
    const free = Math.min((flags[i + 1]?.x ?? right) - n.x - 4, 220); let t = n.text; while (t && c.measureText(t).width > free - 10) t = t.slice(0, -2).trimEnd() + (t.length > 2 ? "…" : ""); if (t === "…") t = ""; n.w = t ? c.measureText(t).width + 10 : 7; n.y = top + 20;
    c.fillStyle = "#2a323a"; c.beginPath(); c.roundRect(n.x, n.y, n.w, 16, [0, 3, 3, 0]); c.fill(); c.fillStyle = INK; if (t) c.fillText(t, n.x + 5, n.y + 8.5);
  });
  return { left, right, top, bottom: top + room, foot: bottom, X, T: x => view.from + (x - left) / (right - left) * (view.to - view.from), rows: placed, names, bars, flags, high };
}

// ---------- under the mouse ----------
// the column there, or the closest one with a sweep in it
function columnAt(x) {
  const g = LC.plan, d = LC.data; if (!g || x < g.left || x > g.right) return null; const k = Math.floor((g.T(x) - d.from) / d.step), per = (g.right - g.left) * d.step / (g.T(g.right) - g.T(g.left)), far = Math.ceil(Math.max(d.reach / d.step / 2, 5 / per));
  for (let i = 0; i <= far; i++) for (const n of [k - i, k + i]) if (d.sweeps[n]) return n; return null;
}
const overFlag = p => LC.plan?.flags.find(n => p.x >= n.x - 4 && p.x <= n.x + n.w && p.y >= n.y - 2 && p.y <= n.y + 18), overName = p => p.y < 20 && LC.plan?.names.find(n => p.x >= n.x && p.x <= n.x + n.w);
// an event, if the mouse is on its bar
function overEvent(p) {
  const g = LC.plan, bar = g?.bars.find(b => b.kind === "event" && p.y >= b.y - 2 && p.y <= b.y + g.high + 2); if (!bar) return null; const t = g.T(p.x), by = g.T(p.x + 4) - t;
  return LC.data.events.list.filter(e => e.signal === bar.i && t >= e.from - by && t <= e.to + by).sort((a, b) => Math.abs(a.at - t) - Math.abs(b.at - t))[0];
}
// The noise can be below the bottom line of the screen, and then nobody knows where
const hiddenNoise = (v, d) => { const { ref, ndiv, dbdiv, unit } = d.settings, low = ref - ndiv * dbdiv - (ABOVE_DBM[unit] ?? 0) + d.add; return v < low + .05 ? "below " + fmtL(low, "dBm", 0) : fmtL(v, "dBm", 1); };
const eventText = e => { const s = LC.data.signals[e.signal]; return `${nameOfSignal(s)}: ${s.below ? "below" : "above"} ${fmtL(s.limit, "dBm", 1)} for ${longTime(Math.max(e.to - e.from, 0)) === "0 ms" ? "one sweep" : longTime(e.to - e.from)}${e.open ? ", and it goes on" : ""}, ${s.below ? "down" : "up"} to ${levelSaid(e.level, e.over, 1)}`; };
function showLogTip(k = null) {
  const p = LC.at, g = LC.plan, d = LC.data, flag = p && !LC.pull && overFlag(p), hit = p && !LC.pull && overEvent(p); logTip.hidden = !(p && g && !LC.pull && (k != null || flag || hit)); if (logTip.hidden) return;
  const day = dayOf(logEnds().first) === dayOf(logEnds().last) ? "" : dayOf(d.from + (k ?? 0) * d.step) + ", ", rows = [], tr = (...cells) => { const r = el("tr"); r.append(...cells); return r; }, td = (text, cls = "") => el("td", cls, text);
  if (k != null) {
    const t = d.from + (k + .5) * d.step, lost = d.missed[k], lines = []; rows.push(tr(Object.assign(td(`${day}${d.step < 1e3 ? exactTime(t) : hms(t)}`), { colSpan: 5 })));
    d.signals.forEach((s, i) => {
      if (LC.only != null && LC.only !== i || s.level.mean[k] == null && s.hz.mean[k] == null && !(s.there.share[k] === 0)) return; const key = el("i"), first = td(""); key.style.background = inkOf(i); first.append(key, nameOfSignal(s));
      const [lo, l, hi] = [s.level.lowest[k], s.level.mean[k], s.level.highest[k]], f = s.hz.mean[k], by = f == null ? null : f - (s.start.hz ?? 0), part = s.there.share[k];
      lines.push([first, td(l == null ? "not there" : levelSaid(l, s.over?.share[k]), "n"), td(l != null && hi - lo > .05 ? `${minus(lo.toFixed(1))} … ${minus(hi.toFixed(1))}` : "", "n d"), td(by == null ? "" : LOG_SHOWN.ppm ? plus(+(by / s.f * 1e6).toFixed(3)) + " ppm" : movedF(roundTo(by, fineOf(d))), "n"),
        td([LOG_SHOWN.width && s.width.mean[k] != null ? fmtF(+s.width.mean[k].toPrecision(3)) : "", part != null && part < 1 && part > 0 ? percent(part) : ""].filter(Boolean).join(", "), "n d")]);
    });
    const used = [0, 1, 2, 3, 4].filter(n => lines.some(l => l[n].textContent)); rows.push(...lines.map(l => tr(...used.map(n => l[n]))));
    if (LOG_SHOWN.noise && d.noise.mean[k] != null) rows.push(tr(td("Noise"), td(hiddenNoise(d.noise.mean[k], d), "n")));
    if (lost) rows.push(tr(Object.assign(td(`${some(lost, "sweep")} missed`, "d"), { colSpan: 5 })));
  }
  const near = t => g && Math.abs(g.X(t) - p.x) < 5, look = p.y > g.foot - 4 && [...d.checks, ...d.changes].find(c => near(c.t)), say = text => rows.push(tr(Object.assign(td(text, "w"), { colSpan: 5 })));
  if (hit) say(eventText(hit)); if (flag) say(flag.text);
  if (look?.check) say(look.check.error ? "The look at the test signal didn't work: " + look.check.error : `The analyzer's test signal: ${fmtL(look.check.level, "dBm", 2)}${look.check.f == null ? "" : `, ${fmtF(look.check.f)}`}`);
  if (look?.settings) say(`New settings: ${settingsText(look.settings)}`);
  logTip.replaceChildren(...rows); const box = logMap.getBoundingClientRect(), { offsetWidth: w, offsetHeight: h } = logTip; logTip.style.left = (p.x + 16 + w > box.width ? Math.max(2, p.x - 14 - w) : p.x + 16) + "px"; logTip.style.top = clamp(p.y - h / 2, 2, Math.max(2, box.height - h - 2)) + "px";
}
const settingsText = s => `${rangeText(s.start, s.stop, (s.stop - s.start) / 500)}, RBW ${fmtF(s.rbw)}, sweep ${fmtT(s.sweep)}, ref ${fmtL(s.ref, s.unit, 0)}, ${s.att} dB attenuation`;

const logPos = e => { const r = logMap.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
logMap.addEventListener("wheel", e => {
  e.preventDefault(); const g = LC.plan; if (!g || !e.deltaY) return;
  const { from, to } = logView(), t = clamp(g.T(logPos(e).x), from, to), k = Math.exp(clamp(e.deltaY * (e.deltaMode ? 33 : 1), -100, 100) * .003); lookAtLog(t - (t - from) * k, t + (to - t) * k);
}, { passive: false });
logMap.addEventListener("pointerdown", e => {
  const p = logPos(e), g = LC.plan; if (e.button || !g) return; LC.pull = { ...p, ...logView(), box: e.shiftKey, far: false }; try { logMap.setPointerCapture(e.pointerId); } catch (x) { /* the pointer is gone already */ }
});
logMap.addEventListener("pointermove", e => {
  const p = logPos(e), g = LC.plan, was = LC.pull; if (!g) return; LC.at = p;
  if (was) {
    if (Math.abs(p.x - was.x) > 4) was.far = true;
    if (was.far && was.box) LC.box = [was.x, p.x].map(x => clamp(x, g.left, g.right)); else if (was.far) { const by = (was.x - p.x) / (g.right - g.left) * (was.to - was.from); lookAtLog(was.from + by, was.to + by); }
  }
  logMap.style.cursor = was?.far && !was.box ? "grabbing" : overName(p) || overFlag(p) || overEvent(p) ? "pointer" : ""; drawLog();
});
logMap.addEventListener("pointerup", e => {
  const was = LC.pull, p = logPos(e), g = LC.plan; LC.pull = null; if (!was || !g) return;
  if (LC.box) { const [a, b] = LC.box.map(g.T).sort((a, b) => a - b); LC.box = null; if (b > a) lookAtLog(a, b); } else if (!was.far) clickLog(p); drawLog();
});
logMap.addEventListener("pointercancel", () => { LC.pull = LC.box = null; drawLog(); });
logMap.addEventListener("pointerleave", () => { LC.at = null; drawLog(); });
logMap.addEventListener("dblclick", e => { if (!overName(logPos(e))) lookAtLog(-Infinity, Infinity); });
new ResizeObserver(() => { drawLog(); followChart(); }).observe(logMap);
function clickLog(p) {
  const name = overName(p), flag = overFlag(p), hit = overEvent(p); if (name) return pickSignalOf(name.i); if (flag) return changeNote(flag);
  if (p.x >= LC.plan.left && p.x <= LC.plan.right) showLogMoment(hit ? hit.at : LC.plan.T(p.x));
}
// one signal alone, and with another click all of them again
function pickSignalOf(i) { LC.only = LC.only === i ? null : i; drawLog(); fillLog(); }

// What the screen looked like then: there's a picture every minute, and one of every event
async function showLogMoment(t) {
  const name = LG.open; let p; try { p = await api(`/api/log?name=${encodeURIComponent(name)}&picture=${t}`); } catch (e) { return log(e.message, true); } if (name !== LG.open) return;
  const same = past?.pair?.log === name && T.start === p.start && T.stop === p.stop;
  showPair({ ...p, title: `${nameOfLog(name)}, ${dayOf(p.t)}, ${hms(p.t)}`, at: p.t, one: p.levels, two: null, names: [nameOfLog(name)], log: name }, same ? wish : null); drawLog();
  log(`The screen at ${hms(p.t)}. There's a picture every minute, and one of every event.`);
}
// The windows of the signals in the plot, and their limits: those that are chosen, those of the log that's running, or those of that moment
function windowsNow() {
  if (past) {
    const d = LC.data, k = d && past.pair?.log === LG.open ? Math.floor((past.at - d.from) / d.step) : null; if (k == null) return [];
    return d.signals.map((s, i) => { const by = s.hz.mean[k] ?? 0; return { i, a: s.f + by - s.half, b: s.f + by + s.half, limit: s.limit == null ? null : s.limit - d.add, name: s.name }; });
  }
  if (LG.run) return LG.run.signals.map((s, i) => ({ i, a: s.window[0], b: s.window[1], limit: s.limit == null ? null : s.limit - LG.run.add, name: s.name }));
  return panelOpen("dl") && !LG.open ? LG.form.signals.map((s, i) => ({ i, ...windowFor(s), limit: limitOf(s), name: s.name })) : [];
}
function paintLogs(c, g, xf, Y) {
  for (const { i, a, b, limit, name } of windowsNow()) {
    const line = limit == null ? null : limit + (ABOVE_DBM[T.unit] ?? 0);
    const x = clamp(xf(a), g.x, g.x + g.w), w = Math.max(2, clamp(xf(b), g.x, g.x + g.w) - x); if (xf(b) < g.x || xf(a) > g.x + g.w) continue;
    c.fillStyle = LOG_INKS[i] + "1c"; c.fillRect(x, g.y, w, g.h); c.fillStyle = LOG_INKS[i]; c.fillRect(x, g.y + g.h - 3, w, 3);
    if (line != null && Y) { c.strokeStyle = LOG_INKS[i]; c.lineWidth = 1.25; c.setLineDash([4, 3]); c.beginPath(); c.moveTo(x - 6, Y(line)); c.lineTo(x + w + 6, Y(line)); c.stroke(); c.setLineDash([]); }
    if (name) { c.font = "10.5px system-ui, sans-serif"; c.textAlign = "center"; c.textBaseline = "bottom"; c.lineWidth = 3; c.strokeStyle = BACK; const at = clamp(x + w / 2, g.x + 30, g.x + g.w - 30); c.strokeText(name, at, g.y + g.h - 6); c.fillStyle = INK; c.fillText(name, at, g.y + g.h - 6); }
  }
}

// ---------- the bar above it ----------
// In a low window, there's no room for the waterfall as well. It comes back afterwards
function showChart(on) {
  if (on && fallOpen() && $("plotbox").clientHeight < 900) { showFall(false); localStorage.setItem("easyate_logfall", "1"); } else if (!on && localStorage.getItem("easyate_logfall")) { localStorage.removeItem("easyate_logfall"); showFall(true); }
  $("logbox").hidden = !on; localStorage.setItem("easyate_logchart", on ? "1" : ""); showChartBar(); draw(); drawLog(); fillLog(); if (on) followChart();
}
const toggleChart = () => LG.open ? showChart(!chartOpen()) : showPanel("dl");
function showChartBar() {
  $("logbox").querySelectorAll("[data-show]").forEach(b => b.classList.toggle("on", LOG_SHOWN[b.dataset.show])); $("logname").textContent = LG.open ? nameOfLog(LG.open) : ""; showSpan();
}
$("logbox").querySelectorAll("[data-show]").forEach(b => b.onclick = () => {
  const what = b.dataset.show; LOG_SHOWN[what] = !LOG_SHOWN[what]; if (!LOG_SHOWN.level && !LOG_SHOWN.hz && !LOG_SHOWN.width) LOG_SHOWN[what === "level" ? "hz" : "level"] = true;
  localStorage.setItem("easyate_logshow", JSON.stringify(LOG_SHOWN)); showChartBar(); drawLog(); fillLog();
});
$("logbox").querySelectorAll("[data-last]").forEach(b => b.onclick = () => {
  const long = b.dataset.last * 1e3, { from, to } = logView(); if (!long) return lookAtLog(-Infinity, Infinity); if (growing()) { LC.view = { last: long }; showSpan(); drawLog(); return followChart(); } lookAtLog((from + to - long) / 2, (from + to + long) / 2);
});
$("logclose").onclick = () => showChart(false);
// a picture of the chart as it is, for a letter or a forum
function saveLogPicture() {
  if (!LC.data) return log("Open a data log first.", true); const c = document.createElement("canvas"), x = c.getContext("2d"), W = 1200, H = 620, view = logView(); c.width = 2 * W; c.height = 2 * H; x.scale(2, 2); x.fillStyle = BACK; x.fillRect(0, 0, W, H); x.save(); x.translate(0, 30);
  paintChart(x, W, H - 56, LC.data, view, shownNow()); x.restore(); x.textBaseline = "top"; x.textAlign = "left"; x.fillStyle = INK; x.font = "600 14px system-ui, sans-serif"; x.fillText(nameOfLog(LG.open), 64, 9); x.font = "12px system-ui, sans-serif"; x.fillStyle = DIM; x.textAlign = "right"; x.fillText(fromTo(view.from, view.to), W - 12, 10);
  x.textAlign = "left"; x.fillText(`${LC.data.model}   ${settingsText(LC.data.settings)}`, 64, H - 20); c.toBlob(b => download(b, "png"));
}
$("logpng").onclick = saveLogPicture; $("lognote").onclick = () => addNote();
