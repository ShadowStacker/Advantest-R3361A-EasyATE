// The survey: a wide range in fine detail, made in small pieces by the program, see src/survey.rs. The plot shows one like a
// moment of the past, see waterfall.js: `past.survey` has all of its points, and S and T are made from them for the part in view.
const SV = { job: { state: "idle" }, list: [], folder: "", detail: "normal", range: "all", following: false };
// what the list says, the width of a piece, and how many seconds it takes (measured on an R3361A)
const DETAILS = { quick: ["Quick", 20e6, 12, 1.4], normal: ["Normal", 10e6, 12, 1.55], fine: ["Fine", 5e6, 20, 2.65] };
const EMPTY = -32768;   // not measured
const CLEAR = 8;        // dB. 99% of the noise is less than half of that above its middle

const SURVEY_RUNS = "A survey is running. Stop it first, or wait until it's done.";
const surveying = () => SV.job.state === "running" && (log(SURVEY_RUNS, true), true);
const plainName = s => /^survey-[\d-]+\.survey$/.test(s.name) ? "" : s.name.replace(/\.survey$/, "");
// Before 1.14, the analyzer's oscillator could be in the wrong place for a piece, see LOCKS in src/measure.rs
const unsure = s => { const [a, b] = (s.program ?? "0.0").split(".").map(Number); return a < 1 || a === 1 && b < 14; };
const titleOf = s => plainName(s) || (s.began ? dayAndTime(s.began) : "New survey");
const rangeOf = s => s.start < 1e6 && s.stop > maxHz() - 1e6 ? "everything" : `${fmtF(tidy(s.start, 5e4))} to ${fmtF(tidy(s.stop, 5e4))}`;
// all of it, in round numbers
const allOf = v => { const by = (v.stop - v.start) / 500; return { start: tidy(v.start, by), stop: tidy(v.stop, by) }; };

// ---------- reading and showing one ----------
async function readSurvey(name) {
  const r = await fetch("/surveys/" + encodeURIComponent(name)); if (!r.ok) throw new Error("That survey isn't there any more.");
  // a line of text, then a number for every point
  const b = await r.arrayBuffer(), end = new Uint8Array(b).indexOf(10), head = JSON.parse(new TextDecoder().decode(b.slice(0, end)));
  const n = Math.min(head.points, b.byteLength - end - 1 >> 1), v = { ...head, name, n, levels: new Int16Array(b.slice(end + 1, end + 1 + 2 * n)), views: [], fit: true };
  v.noise = noiseOf(v.levels); return v;
}
const partOf = (l, share) => l.length ? Int16Array.from(l).sort()[Math.floor(l.length * share)] / 100 : -100;
// A quarter of the noise is more than 1 dB below its middle (measured). Counting from there works as long as signals fill less than three quarters.
const noiseOf = l => partOf(l, .25) + 1;
const middleIn = (v, lo, hi) => partOf(v.levels.subarray(Math.max(0, Math.ceil((lo - v.start) / v.step)), clamp(Math.floor((hi - v.start) / v.step) + 1, 0, v.n)), .5);
// It's higher where electronics nearby make more of it.
const noiseNear = (v, lo, hi) => Math.max(v.noise, middleIn(v, lo, hi));
function showSurvey(v, view) {
  leavePast(); holdLive();
  Object.assign(past, { survey: v, at: v.began, view: view ?? allOf(v) });
  viewSurvey(); showWhen(); renderSurveys();
}
async function openSurvey(name, view) { try { showSurvey(await readSurvey(name), view); log(""); } catch (e) { log(e.message, true); } }

// The highest point between two frequencies, or the one that's nearest if there's none
function highestIn(v, f0, f1) {
  let a = Math.max(0, Math.ceil((f0 - v.start) / v.step)), b = Math.min(v.n, Math.ceil((f1 - v.start) / v.step));
  if (a >= b) { a = Math.round(((f0 + f1) / 2 - v.start) / v.step); if (a < 0 || a >= v.n) return -1; b = a + 1; }
  let best = a; for (let i = a + 1; i < b; i++) if (v.levels[i] > v.levels[best]) best = i;
  return best;
}
// The middle of what's around the strongest point of a signal, in Hz. Gaps are part of a modulated one.
function centerOf(v, i, wide) {
  const at = v.start + i * v.step, cut = Math.max(v.levels[i] - 1200, 100 * ((wide ? v.noise : noiseNear(v, at - 1e6, at + 1e6)) + 5)), gap = Math.ceil(3e4 / v.step); let a = i, b = i;
  for (let k = i - 1; k >= 0 && a - k <= gap; k--) if (v.levels[k] >= cut) a = k;
  for (let k = i + 1; k < v.n && k - b <= gap; k++) if (v.levels[k] >= cut) b = k;
  const width = (b - a) * v.step, f = v.start + (b - a < 4 ? i : (a + b) / 2) * v.step, w = BANDS.find(w => w.step >= 1.6 * v.step && f >= w.lo && f <= w.hi);
  return w && width < 1.5e6 ? w.base + Math.round((f - w.base) / w.step) * w.step : tidy(f, Math.max(v.step, width / 50));   // in some bands, only certain channels are used
}
// Make S and T for the part in view. The plot gets about two points for every pixel, each the highest of those that fall
// together there, and the lowest for the space below the line: that tells narrow signals from wide ones.
function viewSurvey() {
  const v = past.survey, R = past.view, per = Math.max(1, Math.ceil((R.stop - R.start) / v.step / 2800)), wide = per * v.step, zero = v.start - v.step / 2;
  const a = Math.max(0, Math.floor((R.start - zero) / wide)), b = Math.min(Math.ceil(v.n / per), Math.ceil((R.stop - zero) / wide)), at = [], lows = [], other = v.other && [];
  for (let k = a; k < b; k++) { const f = zero + k * wide; at.push(highestIn(v, f, f + wide)); if (per > 1) lows.push(v.levels.subarray(k * per, Math.min(v.n, (k + 1) * per)).reduce((x, y) => Math.min(x, y), 32767) / 100); if (other) { const i = highestIn(v.other, f, f + wide); other.push(i < 0 ? NaN : v.other.levels[i] / 100); } }
  const some = at.length > 1, levels = some ? at.map(i => v.levels[i] / 100) : [];
  v.at = at; v.lows = lows; if (other) v.other.view = other;
  if (v.fit) {   // everything fits, from the lowest it can tell
    const skip = Math.ceil((20 * v.rbw - v.start) / v.step); let top = -20; for (let i = Math.max(0, skip); i < v.n; i++) if (v.levels[i] > 100 * top) top = Math.ceil(v.levels[i] / 1000) * 10;
    v.scale = { ref: top, dbdiv: 10, ndiv: (top + 100) / 10 };
  }
  T = { start: some ? zero + (a + .5) * wide : R.start, stop: some ? zero + (b - .5) * wide : R.stop, levels, ...v.scale, unit: "dBm", fresh: true, at: performance.now() };
  S = thenS({ ...v, ...v.scale, ...R, unit: "dBm" });
  // hills of noise have neither peaks that stand out from what's around them, nor edges
  v.found = (some ? findSignals(levels, T.start, T.stop, {}, v.rbw, 40) : []).map(s => {
    const at = surveyFreq(s.i), w = s.width, broad = w > Math.max(1.5e6, 3 * wide), f = centerOf(v, v.at[s.i], broad);
    const clear = broad ? middleIn(v, f - w / 2, f + w / 2) - 6 >= Math.min(middleIn(v, f - 1.5 * w, f - .6 * w), middleIn(v, f + .6 * w, f + 1.5 * w)) : s.level >= noiseNear(v, at - 1e6, at + 1e6) + CLEAR + 2;
    return clear && { ...s, f };
  }).filter(Boolean);
  $("back").disabled = !v.views.length; fill(); showMarks(); draw();
}
const surveyFreq = i => past.survey.start + past.survey.at[i] * past.survey.step;

let sameMove = 0;   // while the wheel turns or the hand moves, all of it is one step for Back
function goInSurvey(start, stop) {
  const v = past.survey, all = allOf(v), least = 40 * v.step, close = stop - start < least, span = clamp(stop - start, least, all.stop - all.start), mid = clamp((start + stop) / 2, all.start + span / 2, all.stop - span / 2);
  if (close) log("That's as close as this survey gets. “Look here live” shows more.");
  if (!sameMove) v.views.push(past.view); clearTimeout(sameMove); sameMove = setTimeout(() => { sameMove = 0; }, 700);
  past.view = { start: tidy(mid - span / 2, span / 500), stop: tidy(mid + span / 2, span / 500) }; viewSurvey();
}
function backInSurvey() {
  clearTimeout(sameMove); sameMove = 0; const was = past.survey.views.pop(); if (!was) return backToLive();
  past.view = was; viewSurvey();
}
function scaleSurvey(change) { const v = past.survey; v.fit = false; Object.assign(v.scale, change); viewSurvey(); }
async function lookLive() {
  if (atWork()) return; const R = range(); leavePast(); if (!running) await toggleRun();
  goTo(R.start, R.stop, 0);
}
const surveyNote = () => past.survey.other ? `   yellow: ${titleOf(past.survey)}   blue: ${titleOf(past.survey.other)}` : "";
function saveSurveyCsv() {
  const v = past.survey, o = v.other, R = past.view, rows = [`# ${v.model || S.model}  survey of ${new Date(v.began).toLocaleString()}  RBW ${v.rbw} att ${v.att} positive peak`, "freq_hz,level_dbm" + (o ? ",compared_dbm" : "")];
  for (let i = Math.max(0, Math.ceil((R.start - v.start) / v.step)); i < v.n && v.start + i * v.step <= R.stop; i++) {
    const f = v.start + i * v.step, j = o ? Math.round((f - o.start) / o.step) : -1;
    rows.push(`${f},${(v.levels[i] / 100).toFixed(2)}` + (o ? "," + (j >= 0 && j < o.n ? (o.levels[j] / 100).toFixed(2) : "") : ""));
  }
  download(new Blob([rows.join("\n") + "\n"], { type: "text/csv" }), "csv");
}

// ---------- making one ----------
const wantedRange = () => { const R = T && !isZero() ? range() : S; return SV.range === "all" ? [0, maxHz()] : [Math.max(0, R.start ?? 0), Math.min(maxHz(), R.stop ?? 0)]; };
async function startSurvey() {
  const [start, stop] = wantedRange();
  try { SV.job = await api("/api/surveys", { do: "start", detail: SV.detail, start, stop }); } catch (e) { return log(e.message, true); }
  log(""); showGrowing(); followSurvey();
}
function showGrowing() {
  const j = SV.job, n = Math.round((j.stop - j.start) / j.step) + 1;
  showSurvey({ ...j, detector: "posi", growing: true, began: 0, n: 0, noise: -92, levels: new Int16Array(n).fill(EMPTY), views: [], fit: true });
}
// Ask how it's getting on until it's done, and let the picture grow. If another page started it, or this one before it
// was loaded again, show it as well: there's no live picture meanwhile.
async function followSurvey() {
  if (SV.following) return; SV.following = true;
  try {
    do {
      const v = past?.survey?.growing ? past.survey : null, was = SV.job.state; let j;
      try { j = await api("/api/survey" + (v ? "?from=" + v.n : "")); } catch (e) { await rest(2000); continue; }
      SV.job = j; if (v) Object.assign(v, { vbw: j.vbw, sweep: j.sweep });
      if (v && past?.survey === v && j.levels?.length && j.from === v.n) { v.levels.set(j.levels, v.n); v.n += j.levels.length; v.noise = noiseOf(v.levels.subarray(0, v.n)); viewSurvey(); }
      if (j.state === "running") { if (was !== "running") if (past) renderSurveys(); else showGrowing(); showProgress(); showWhen(); await rest(400); } else if (was === "running") await surveyDone(j);
    } while (SV.job.state === "running");
  } finally { SV.following = false; }
}
async function surveyDone(j) {
  const v = past?.survey; await listSurveys();
  if (v?.growing) { if (j.name) await openSurvey(j.name, v.n < v.levels.length && past.view.stop >= v.stop ? null : past.view); else leavePast(); }
  renderSurveys();
  if (j.state === "error") log(sentence(j.trouble), true);
  else log(j.state === "done" ? "The survey is done and saved." : j.name ? "Stopped. What was done until then is saved." : "Stopped.");
}

// ---------- what each band has, and what's different ----------
const mega = f => +(f / 1e6).toFixed(1);
// what lies between them has no name, and is only worth mentioning if there's something
function bandsOf(v) {
  const all = ALLOC.map(([a, b, name]) => [a * 1e6, b * 1e6, name]), gaps = []; let end = 20 * v.rbw;   // the analyzer's own spike is at 0 Hz
  for (const [a, b] of [...all, [maxHz(), maxHz()]]) { if (a - end > 1e6) gaps.push([end + 3e5, a - 3e5, ""]); end = Math.max(end, b); }
  return [...all, ...gaps].map(([lo, hi, name]) => {
    const a = Math.max(0, Math.ceil((lo - v.start) / v.step)), b = Math.min(v.n - 1, Math.floor((hi - v.start) / v.step)), around = Math.max(1e6, hi - lo); if (b <= a) return null;
    const noise = noiseNear(v, lo - around, hi + around); let used = 0, top = a;
    for (let i = a; i <= b; i++) { if (v.levels[i] >= 100 * (noise + CLEAR)) used++; if (v.levels[i] > v.levels[top]) top = i; }
    return { lo, hi, name: name || "Other", share: used / (b - a + 1), top: v.levels[top] / 100, is: v.levels[top] >= 100 * (noise + CLEAR + 2) ? "used" : noise > v.noise + 4 ? "noisy" : "quiet" };
  }).filter(b => b && (b.is === "used" || b.name !== "Other")).sort((a, b) => a.lo - b.lo);
}
// Where one of two surveys has at least 10 dB more than the other has anywhere near. Two of the same air are never quite the
// same: frequencies are a point off now and then, and the level of a modulated signal changes from moment to moment.
function changesOf(v, o) {
  // through a wider filter, wide signals look stronger
  const need = 10 + Math.abs(10 * Math.log10(v.rbw / o.rbw)), out = [];
  for (const [x, y, now] of [[v, o, true], [o, v, false]]) {
    const step = x.step, first = Math.max(x.start, y.start, 20 * x.rbw), end = Math.min(x.start + (x.n - 1) * step, y.start + (y.n - 1) * y.step); let last = null;
    for (let i = Math.ceil((first - x.start) / step); x.start + i * step <= end; i++) {
      const l = x.levels[i] / 100; if (l < x.noise + need) continue;   // that's quick, and most points are noise
      const f = x.start + i * step, fm = f > 87.5e6 && f < 108.5e6, near = fm ? 100e3 : 5 * Math.max(step, y.step), other = y.levels[highestIn(y, f - near, f + near)] / 100;
      if (!(l - other >= need)) continue;
      // points that belong together. The wider it is, the wider the gaps in it can be
      if (last && f - last.hi <= Math.max(fm ? 200e3 : 60e3, (last.hi - last.lo) / 5)) { last.hi = f; if (l > last.level) Object.assign(last, { i, level: l, other }); }
      else out.push(last = { i, lo: f, hi: f, level: l, other, now, was: other >= y.noise + CLEAR });
    }
  }
  return out.map(c => ({ ...c, f: centerOf(c.now ? v : o, c.i, c.hi - c.lo > 1.5e6), kind: c.now ? c.was ? "Stronger" : "New" : c.was ? "Weaker" : "Gone", from: c.now ? c.other : c.level, to: c.now ? c.level : c.other, name: wideName(c.lo, c.hi) })).sort((a, b) => a.f - b.f);
}
const bandAt = f => ALLOC.find(a => f >= a[0] * 1e6 - 2e4 && f <= a[1] * 1e6 + 2e4), wideName = (lo, hi) => bandAt((lo + hi) / 2)?.[2] ?? "";
async function compareWith(name) {
  let v = past.survey; v.other = v.changes = null;
  if (name) try {
    const o = await readSurvey(name); if (past?.survey !== v) return;
    // the newer one is yellow, whichever was opened first
    if (o.began > v.began) { Object.assign(o, { views: v.views, other: v }); past.survey = o; past.at = o.began; v = o; } else v.other = o;
    v.changes = changesOf(v, v.other); v.fit = true;
  } catch (e) { log(e.message, true); }
  viewSurvey(); showWhen(); renderSurveys();
}
// in the plot: a stripe where something is different, yellow for more and blue for less than before
function paintChanges(c, g, xf) {
  for (const x of picture().changes ?? []) {
    const a = xf(x.lo), b = Math.max(xf(x.hi), a + 1), color = x.now ? LIVE : HOLD, mid = (a + b) / 2; if (b < g.x || a > g.x + g.w) continue;
    c.fillStyle = color + "2e"; c.fillRect(a - 1, g.y, b - a + 2, g.h);
    c.fillStyle = color; c.beginPath(); c.moveTo(mid, g.y + 9); c.lineTo(mid - 4, g.y + 2); c.lineTo(mid + 4, g.y + 2); c.fill();
  }
}

// ---------- the side panel ----------
async function listSurveys() { try { const j = await api("/api/surveys"); SV.list = j.list; SV.folder = j.folder; } catch (e) { log(e.message, true); } }
async function openSurveys() { await listSurveys(); renderSurveys(); followSurvey(); }
function renderSurveys() {
  if (!panelOpen("sv")) return;
  const v = past?.survey; if (v && !v.growing) renderSurvey(v); else if (SV.job.state === "running") renderProgress(); else renderStart();
}
const inCard = (...parts) => $("svcard").replaceChildren(...parts);
const htmlOf = text => { const d = el("div"); d.innerHTML = text; return d; };
function renderStart() {
  const box = htmlOf(`<p>EasyATE goes through the range in small pieces and joins them into one sharp picture. You can zoom in anywhere, and compare it with an earlier one to see what's new.</p>
    <div class="box do"><b class="lbl">New survey</b>
      <div class="row"><label for="sv-range">Range</label><select id="sv-range"><option value="all">Everything, 0 to ${maxHz() / 1e9} GHz</option><option value="view">What the plot shows now</option></select></div>
      <div class="row"><label for="sv-detail">Detail</label><select id="sv-detail">${Object.entries(DETAILS).map(([k, d]) => `<option value="${k}">${d[0]}</option>`).join("")}</select></div>
      <p class="hint" id="sv-time"></p><div class="btns"><button id="sv-start" class="primary">Start</button></div></div>
    <b class="lbl2">Your surveys</b><div class="files"></div><p class="hint">${SV.list.length ? "Click one to look at it." : "None yet."}</p>`);
  box.querySelector(".files").append(...SV.list.map(s => { const b = el("button", "sv"); b.append(el("b", "", titleOf(s)), el("span", "", `${s.detail}, ${rangeOf(s)}${s.whole ? "" : ", stopped early"}`)); if (plainName(s)) b.title = "From " + dayAndTime(s.began); b.onclick = () => openSurvey(s.name); return b; }));
  inCard(box); $("sv-range").value = SV.range; $("sv-detail").value = SV.detail;
  $("sv-range").onchange = $("sv-detail").onchange = () => { SV.range = $("sv-range").value; SV.detail = $("sv-detail").value; showTime(); };
  $("sv-start").onclick = startSurvey; showTime();
}
// how long it will take. The plot's range may change while the panel is open
function showTime() {
  const box = $("sv-time"); if (!box || !panelOpen("sv")) return;
  const [start, stop] = wantedRange(), [, piece, first, each] = DETAILS[SV.detail], small = stop - start < 1.5 * piece, s = first + Math.ceil((stop - start) / piece) * each;
  const time = s < 105 ? `${Math.round(s / 10) * 10} seconds` : `${Math.round(s / 60)} minutes`, fine = { quick: "30 kHz apart", normal: "15 kHz apart", fine: "7.5 kHz apart, and 2 dB less noise than Normal" }[SV.detail];
  const text = small ? `${stop > start ? `${fmtF(start)} to ${fmtF(stop)} fits` : "This fits"} into a single sweep, so the live picture shows just as much. Zoom out, or choose everything.`
    : `${SV.range === "all" ? "" : `${fmtF(start)} to ${fmtF(stop)}. `}Points ${fine}. Takes about ${time}, and the live picture waits until then.`;
  if (box.textContent !== text) box.textContent = text; $("sv-start").disabled = small;
}
function renderProgress() {
  const box = htmlOf(`<h3>${DETAILS[SV.job.detail][0]} survey of ${rangeOf(SV.job)}</h3><div class="meter"><div id="sv-bar"></div></div><p id="sv-state"></p><div class="btns"><button id="sv-stop">Stop and keep what's done</button>${past?.survey ? "" : `<button id="sv-show">Show it</button>`}</div>
    <p class="hint">The picture grows while you look. You can zoom in already. The analyzer gets its settings back at the end.</p>`);
  inCard(box); $("sv-stop").onclick = () => { $("sv-stop").disabled = true; api("/api/surveys", { do: "stop" }).catch(e => log(e.message, true)); };
  if ($("sv-show")) $("sv-show").onclick = showGrowing;
  showProgress();
}
function showProgress() {
  const j = SV.job, bar = $("sv-bar"); if (!bar) return;
  bar.style.width = 100 * j.share + "%";
  $("sv-state").textContent = j.share === 1 ? "Putting the settings back…" : j.left == null ? "Getting ready…" : `At ${fmtF(tidy(j.start + j.share * (j.stop - j.start), 5e6))}, about ${j.left < 90 ? j.left + " s" : Math.round(j.left / 60) + " min"} left`;
}
async function changeSurvey(ask) {
  let j; try { j = await api("/api/surveys", ask); } catch (e) { return log(e.message, true); }
  const v = past?.survey; await listSurveys();
  if (v?.name === ask.name) { if (j.name) v.name = j.name; else return leavePast(); }
  if (past) showWhen(); renderSurveys();
}
function renderSurvey(v) {
  const box = htmlOf(`<div class="btns"><button id="sv-all">← All surveys</button><button id="sv-live" title="Set the analyzer to what the plot shows">Look here live</button></div><div class="files"></div>
    <div class="row"><label for="sv-other">Compare</label><select id="sv-other"><option value="">with nothing</option></select></div><div id="sv-new"></div>
    <b class="lbl2">In use</b><div class="bands sv-bands"></div><b class="lbl2">Quiet</b><p class="names"></p>
    <div><b class="lbl2">Nothing but noise, though more of it than elsewhere</b><p class="names noisy"></p><p class="hint">That often comes from electronics nearby, such as chargers, LED lamps and computers.</p><div class="btns"><button id="sv-noise">Find out which</button></div></div>
    <p class="hint">Click a band to zoom in, Backspace leads back. The bar shows how much of the band is in use. The names follow the band plan of the US and the Americas.</p>`);
  const took = v.ended - v.began, about = [dayAndTime(v.began), rangeOf(v), `${v.detail} detail, ${fmtF(v.rbw)} RBW`, lasted(took)].slice(plainName(v) ? 0 : 1).join(" · ");
  const row = fileRow({ name: v.name, title: titleOf(v), cells: [], tip: "Show all of it", folder: "surveys", open: () => goTo(v.start, v.stop), change: changeSurvey });
  box.querySelector(".files").append(row, el("p", "hint", about + (v.whole ? "" : " · stopped early") + (v.uncal ? " · UNCAL: levels may be off" : "") + (v.ruler ? "" : " · frequencies not corrected, up to 1% of a piece off")
    + (unsure(v) ? ` · made with EasyATE ${v.program}, so parts of it can be 1 to 7 MHz too far to the right` : "")));
  box.querySelector("select").append(...SV.list.filter(s => s.name !== v.name && Math.min(s.stop, v.stop) - Math.max(s.start, v.start) > 1e6).map(s => new Option(`with ${titleOf(s)}, ${s.detail}`, s.name, false, s.name === v.other?.name)));
  for (const b of bandsOf(v)) {
    const e = el("button"), bar = el("i"), part = el("u"), at = `${mega(b.lo)}–${mega(b.hi)}`;
    e.onclick = () => { const more = (b.hi - b.lo) * .05; goTo(b.lo - more, b.hi + more); };
    if (b.is !== "used") { e.textContent = ALLOC.filter(a => a[2] === b.name).length > 1 ? `${b.name} ${mega(b.lo)}` : b.name; e.title = at + " MHz"; box.querySelector(b.is === "noisy" ? ".noisy" : ".names").append(e, " "); continue; }
    part.style.width = Math.max(3, 100 * b.share) + "%"; bar.append(part); bar.title = `${Math.round(100 * b.share)}% in use`;
    e.append(el("b", "", b.name), el("span", "", at), bar, el("em", "", fmtL(b.top, "dBm", 0))); box.querySelector(".bands").append(e);
  }
  box.querySelectorAll(".names").forEach(p => { if (!p.childElementCount) (p.matches(".noisy") ? p.parentNode : p).replaceChildren(p.matches(".noisy") ? "" : "None."); });
  inCard(box); if (v.other) renderChanges(v); if ($("sv-noise")) $("sv-noise").onclick = () => showPanel("nf");
  $("sv-all").onclick = () => { leavePast(); }; $("sv-live").onclick = lookLive; $("sv-other").onchange = () => compareWith($("sv-other").value);
}
function renderChanges(v) {
  const box = $("sv-new"), keys = el("p", "hint"); keys.append(el("i", "key now"), titleOf(v), el("i", "key hold"), titleOf(v.other)); box.append(keys);
  if (!v.changes.length) return box.append(el("p", "", "No differences of 10 dB or more."));
  for (const kind of ["New", "Stronger", "Weaker", "Gone"]) {
    const all = v.changes.filter(c => c.kind === kind); if (!all.length) continue;
    // where there are many in one band, one line says so
    const by = new Map(); for (const c of all) { const k = c.name || c.f; by.set(k, [...by.get(k) ?? [], c]); }
    const rows = [...by.values()].flatMap(l => l.length > 4 ? [{ lo: l[0].lo, hi: l.at(-1).hi, f: null, name: l[0].name, n: l.length, from: null, to: Math.max(...l.map(c => c.now ? c.to : c.from)) }] : l);
    box.append(el("b", "lbl2", `${kind} (${all.length})`), ...rows.map(c => {
      const b = el("button", "sig sv"), wide = c.hi - c.lo > 1e6; b.append(el("b", "", c.f && !wide ? +(c.f / 1e6).toFixed(3) + " MHz" : `${mega(c.lo)}–${mega(c.hi)}`), el("span", "", c.n ? `${c.name} (${c.n})` : c.name),
        el("i", "", c.n ? `up to ${fmtL(c.to, "dBm", 0)}` : kind === "New" ? fmtL(c.to, "dBm", 0) : kind === "Gone" ? "was " + fmtL(c.from, "dBm", 0) : `${fmtL(c.from, "", 0)}→ ${fmtL(c.to, "dBm", 0)}`));
      b.onclick = () => { const more = Math.max(1e6, 2 * (c.hi - c.lo)); goTo(c.lo - more, c.hi + more); if (c.f) setMark({ f: c.f }); }; return b;
    }));
  }
  const old = [v, v.other].find(unsure);
  if (old) box.append(el("p", "hint", `“${titleOf(old)}” was made with EasyATE ${old.program}. Parts of it can be 1 to 7 MHz too far to the right, and then the same signals are both new and gone.`));
  box.append(el("p", "hint", "Short transmissions are often missed, because a survey sees each frequency for a moment only. So one that's new may only have been silent before."));
}
