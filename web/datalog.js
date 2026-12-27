// The data log: how strong a few signals are, where, and how wide, with every sweep, for minutes or for days. The program does the
// logging, see src/datalog.rs. What's wanted and what came of it are in the side panel, and the chart is below the plot, see logchart.js.
// `run`: the log that's running, as the program tells it with every trace. `open`: the name of the one that's shown. `form`: what the next
// one is about. `note`: the one that someone is writing, {id, t}. `ended`: the one that was stopped here, as an answer from before can come later.
// `seen`: what was there in the last seconds
const LG = { run: null, open: "", list: [], folder: "", trouble: "", ended: "", drawn: "", filled: 0, note: {}, seen: null, form: { signals: [], only: false, follow: true, check: "30", hours: "0", add: "", name: "" } };
try { Object.assign(LG.form, JSON.parse(localStorage.getItem("easyate_logform"))); } catch (e) { /* there's none yet */ }
const LOG_RUNS = "The data log is running. Stop it before you change the settings.";
const logging = () => !!LG.run, tied = () => watching() || logging();   // the settings have to stay as they are
const keepLogForm = () => localStorage.setItem("easyate_logform", JSON.stringify({ ...LG.form, signals: LG.form.signals.map(({ f, half, name, limit, below }) => ({ f, half, name, limit, below })) }));

// ---------- the one that's running ----------
function showLogRun(run) {
  const trouble = run?.error ?? "", was = LG.run; if (trouble && trouble !== LG.trouble) log(trouble, true);
  LG.trouble = trouble; LG.run = run = trouble || run?.name === LG.ended ? null : run; if (was && run && was.changed !== run.changed) refreshSettings();
  if (run && !was) { if (!LG.open) { openLog(run.name, localStorage.getItem("easyate_logchart") !== ""); } renderLogs(); } else if (was && !run) logOver(was);
  keepSeen(); logClock(); if (performance.now() - LG.filled > 250) { fillLog(); fillForm(); }
}
function logClock() {
  const r = LG.run, now = clockNow(); $("logbar").hidden = !r; if (!r) return;
  const still = now - Math.max(r.last ?? 0, r.began) > 5000 + 3000 * (nowS().sweep || 0), t = stopwatch(now - r.began); $("logbar").classList.toggle("still", still); $("logtime").textContent = still ? "log waits" : "Log " + t;
  $("logbar").title = `The data log${still ? " is waiting for new sweeps" : ""}: ${t}, ${megabytes(r.bytes)}${r.events ? `, ${some(r.events, "event")}` : ""}. Click to see it.`;
}
// while the page is paused, it doesn't get any traces
setInterval(() => { if (!LG.run) return; if (polling()) logClock(); else api("/api/logging").then(j => showLogRun(j.log)).catch(() => {}); }, 1000);
$("logbar").onclick = () => { openLog(LG.run.name); showPanel("dl"); };

async function startLog() {
  if (atWork()) return; const F = LG.form; $("lg-go").disabled = true;
  try {
    await goWherePlotIs(); LG.ended = "";
    const { name } = await api("/api/logs", { do: "start", name: F.name, signals: F.signals, only_events: F.only, follow: F.follow, check: +F.check, hours: +F.hours, add: addNow() });
    F.name = ""; keepLogForm(); clearMarks();
    // it may begin with a look at the test signal, and until that's over, nothing else tells the page that it's running
    const { log: run } = await api("/api/logging"); if (run?.name === name) LG.run = run; openLog(name); if (!running) setRunning(true);
    log("The log goes on when you close this page, until you stop it or quit EasyATE. Make sure that the computer doesn't go to sleep.");
  } catch (e) { log(e.message, true); }
  fillForm();
}
async function stopLog() {
  const was = LG.run; if (!was) return;
  try { await api("/api/logs", { do: "stop" }); } catch (e) { log(e.message, true); }
  LG.ended = was.name; showLogRun(null); log("");
}
// it was stopped here or on another page, or its time is over
async function logOver(was) {
  await listLogs(); const kept = LG.list.find(l => l.name === was.name);
  if (LG.open === was.name) { if (kept) readLogAgain(); else closeLog(); } renderLogs(true); refreshSettings();
  if (kept) saveLogPdf(was.name).catch(e => log(e.message, true));
  log(kept ? `Saved: ${lasted(kept.total.last - kept.total.first)}, ${some(kept.total.sweeps, "sweep")}.` : "Nothing was logged: no new sweep came in.");
}

// ---------- the ones there are ----------
async function listLogs() { try { const { list, folder } = await api("/api/logs"); Object.assign(LG, { list, folder }); } catch (e) { log(e.message, true); } }
async function openLogs() { await listLogs(); renderLogs(true); followCheck(); followChart(); }
function openLog(name, chart = true) {
  if (LG.open !== name) { Object.assign(LG, { open: name, note: {} }); Object.assign(LC, { view: { last: 0 }, data: null, had: "", only: null, picFor: "" }); }
  if (chart) showChart(true); renderLogs(true);
}
// `kept`: it's shown with its first picture, like a recording. If no page was open when it ended, it gets its PDF now
async function openKept(l) { openLog(l.name); await showLogMoment(l.total.first); if (!l.pdf) saveLogPdf(l.name).catch(e => log(e.message, true)); log(`${nameOfLog(l.name)}: ${lasted(l.total.last - l.total.first)}. Click anywhere in the chart to see the analyzer's screen of that moment.`); }
function closeLog() { LG.open = ""; LC.data = null; showChart(false); if (past?.pair?.log) leavePast(); return openLogs(); }
async function changeLogs(body) {
  try {
    const had = LG.list.find(l => l.name === body.name)?.pdf, { name } = await api("/api/logs", body); if (body.do === "delete") return await closeLog();
    if (past?.pair?.log === body.name) leavePast(); LG.open = name; await listLogs(); showChartBar(); readLogAgain(); renderLogs(true); if (had) await saveLogPdf(name);
  } catch (e) { log(e.message, true); }
}
// something about the one that's shown
const tellLog = to => api("/api/logs", { do: "change", name: LG.open, to }).then(() => { readLogAgain(); renewLogPdf(); }, e => log(e.message, true));

// ---------- its report as a PDF ----------
// Next to the file of a log, there's one with its report. It's made at the end, and again after a change
async function saveLogPdf(name) {
  const data = await base64Of(await pdfFrom("/report?log=" + encodeURIComponent(name))), { pdf } = await api("/api/logs", { do: "pdf", name, data }), one = LG.list.find(l => l.name === name); if (one) one.pdf = true; return pdf;
}
const renewLogPdf = (name = LG.open) => { if (LG.list.find(l => l.name === name)?.pdf) saveLogPdf(name).catch(e => log(e.message, true)); };
// while a log is still running, the report isn't kept
async function getLogPdf(name) {
  if (LG.run?.name === name) return download(await pdfFrom("/report?log=" + encodeURIComponent(name)), "pdf"); const pdf = await saveLogPdf(name), a = el("a"); a.href = "/logs/" + encodeURIComponent(pdf); a.download = pdf; a.click();
}

// ---------- the side panel ----------
// Only drawn again if it has to be: someone may be typing there
function renderLogs(again) {
  if (!panelOpen("dl")) return; const busy = CK.job.state === "running", key = [busy, LG.open, LG.run?.name].join("|"); if (!again && key === LG.drawn && $("dlcard").firstChild) return; LG.drawn = key;
  if (busy) { $("dlcard").replaceChildren(progressBox("Another measurement is running…")); return showCheck(); }
  $("dlcard").replaceChildren(...LG.open ? logParts() : setupParts()); if (LG.open) fillLog(); else { showSignals(); fillForm(); }
}

// ---------- what the next one is about ----------
const addNow = () => { const n = parseFloat(String(LG.form.add).replace(",", ".")); return n > 0 ? Math.min(n, 200) : 0; };
const inDbm = v => v - (ABOVE_DBM[T.unit] ?? 0);
// what counts as an event stays the same for the analyzer
function setAdd(text) { const was = addNow(), F = LG.form, field = $("lg-add"); F.add = String(text || ""); for (const s of F.signals) if (s.limit != null) s.limit = +(s.limit + addNow() - was).toFixed(2); if (field) field.value = addNow() || ""; changedSignals(); }
// Transmitter mode knows what's in front of the analyzer. When it's over, that's gone
function askTxMode() { const F = LG.form, ext = nowS().guard?.ext, had = F.told ?? 0; if (ext == null || ext === had) return; F.told = ext; if (ext || addNow() === had) setAdd(ext); else keepLogForm(); }
// a signal's window. Between two signals, each has half of the way, as in src/datalog.rs
function windowFor(s) {
  const others = LG.form.signals.map(o => o.f), half = f => (f + s.f) / 2;
  return { a: Math.max(s.f - s.half, ...others.filter(f => f < s.f).map(half)), b: Math.min(s.f + s.half, ...others.filter(f => f > s.f).map(half)) };
}
const limitOf = s => s.limit == null ? null : s.limit - addNow(), onScreen = s => !!T && !isZero() && s.f + s.half > T.start && s.f - s.half < T.stop;
// the highest level there in the last sweep, in dBm
function peakIn({ a, b }) { const i = Math.max(0, indexAt(a)), j = Math.min(last(), indexAt(b)); return i <= j ? inDbm(Math.max(...T.levels.slice(i, j + 1))) : null; }
// Whether the signal in a window goes on outside. Then the log can't tell where its middle is, see `ends` in src/datalog.rs
function goesBeyond({ a, b }, top) {
  const at = f => (f - T.start) / (T.stop - T.start) * last(); return top > inDbm(noise()) + 13 && [Math.ceil(at(a)) - 1, Math.floor(at(b)) + 1].some(i => T.levels[i] != null && inDbm(T.levels[i]) > top - 10);
}
function addSignal(f, width = 0) {
  const all = LG.form.signals; if (all.length >= LOG_INKS.length) return log(`${LOG_INKS.length} signals are the most.`, true);
  all.push({ f, half: +Math.max(.75 * width, 3 * (S.rbw || 0), 5 * (T.stop - T.start) / last()).toPrecision(2), name: "", limit: null, below: false }); return all.at(-1);
}
// The highest level of every point in the last seconds, and the next highest. A single sweep shows only a part of a radio station, which moves
// to and fro, and mostly none of the short packets that a node sends. Old ones sink by 3 dB a second
function keepSeen() {
  if (!panelOpen("dl") || LG.open || past || !T?.fresh || isZero()) return LG.seen = null;
  const at = performance.now(), key = [T.start, T.stop, T.ref, T.dbdiv, T.unit, S.rbw, T.levels.length].join(), had = LG.seen, L = T.levels; if (had?.key !== key) return LG.seen = { key, at, once: [...L], twice: L.map(() => Math.min(...L)), n: 1 };
  const less = 3 * (at - had.at) / 1e3; had.at = at; had.n++; L.forEach((v, i) => { const a = had.once[i] - less; had.once[i] = Math.max(a, v); had.twice[i] = Math.max(had.twice[i] - less, Math.min(a, v)); });
}
// What was there at least twice. The lines that a packet leaves where it begins or ends are narrower than the analyzer's filter, so they're no
// signals. And a gap that's narrower than two filters doesn't part two of them: they'd share a window anyway
const around = (L, k, of) => k ? L.map((v, i) => of(...L.slice(Math.max(0, i - k), i + k + 1))) : L;
function seenNow(L = LG.seen?.n > 1 ? LG.seen.twice : T.levels) {
  const filter = (S.rbw || 0) / (T.stop - T.start) * last(), a = Math.floor(filter / 4), b = Math.round(filter); return around(around(around(around(L, a, Math.min), a, Math.max), b, Math.max), b, Math.min);
}
const foundNow = (L = seenNow()) => findSignals(L, T.start, T.stop, {}, S.rbw || 0, 40).filter(s => s.f >= range().start && s.f <= range().stop);
function addAll() {
  if (!T || past || isZero()) return; const all = LG.form.signals, held = f => all.some(s => { const w = windowFor(s); return f > w.a && f < w.b; });
  // the flank of a strong one isn't another signal: between two of them, there has to be a valley of 10 dB
  let L = seenNow(), found = foundNow(L); if (!found.length) found = foundNow(L = seenNow(LG.seen?.once));
  const taken = [], clear = s => taken.every(o => Math.min(...L.slice(Math.min(s.i, o.i), Math.max(s.i, o.i) + 1)) < s.level - 10);
  const had = all.length; for (const s of found) if (all.length < LOG_INKS.length && clear(s)) { taken.push(s); if (!held(s.f)) addSignal(s.f, s.width); }
  all.push(...all.splice(had).sort((a, b) => a.f - b.f)); if (all.length === had) log(all.length < LOG_INKS.length ? "Nothing else stands out from the noise." : `${LOG_INKS.length} signals are the most.`); changedSignals();
}
function changedSignals() { keepLogForm(); showSignals(); fillForm(); draw(); }
// A click in the plot adds what's there. Explore listens to clicks as well
const clickedBefore = onPlotClick;
onPlotClick = (i, more) => {
  if (more || !panelOpen("dl") || LG.open || LG.run || past || isZero() || CK.job.state === "running") return clickedBefore(i, more);
  const f = exactly(i), all = LG.form.signals, n = all.findIndex(s => { const w = windowFor(s); return f > w.a && f < w.b; }), of = found => found.find(s => Math.abs(s.f - f) < Math.max(s.width, (T.stop - T.start) / 100)), near = of(foundNow()) ?? of(foundNow(seenNow(LG.seen?.once)));
  if (n < 0) { addSignal(near?.f ?? f, near?.width); changedSignals(); } $("lg-signals").children[n < 0 ? all.length - 1 : n]?.querySelector("input").focus(); return true;
};
function setupParts() {
  const F = LG.form, box = htmlOf(`<p>How strong a few signals are, where, and how wide: noted with every sweep, for minutes or for days. The chart shows how they drift while something warms up, and what happened while you were away.</p>
    <div class="box good" id="lg-runs"><b class="lbl">A log is running</b><span></span><div class="btns"><button id="lg-show">Show it</button></div></div>
    <div id="lg-form"><div class="box do" id="lg-turbo"><b class="lbl">Turbo first</b>It brings two to three times as many sweeps, and tells if one gets lost. Once the log is running, it can't be switched on.<div class="btns"><button id="lg-fast">Switch Turbo on</button></div></div>
    <div class="box do"><b class="lbl">1. Which signals?</b>Click them in the plot. A log can have up to ${LOG_INKS.length}.<div id="lg-signals"></div><div class="btns"><button id="lg-all" title="Everything that's clear of the noise in the plot, the strongest first">Add all that stand out</button><button id="lg-none">Remove all</button></div></div>
    <div class="box"><b class="lbl">2. How?</b>
      <label class="check" title="When a signal drifts, its window goes along with it"><input type="checkbox" id="lg-follow">Follow signals that drift</label>
      <label class="check" title="Keeps a long log small: the sweeps from 3 s before an event until 3 s after it, and one every 10 s in between"><input type="checkbox" id="lg-only">Keep only what's near an event</label>
      <div class="row"><label for="lg-check">Test signal</label><select id="lg-check" title="The analyzer drifts a little by itself. Its own test signal shows how much. Each look at it takes 5 to 8 s, and INPUT is cut off meanwhile"><option value="0">never look at it</option><option value="5">every 5 minutes</option><option value="10">every 10 minutes</option><option value="30">every 30 minutes</option><option value="60">every hour</option><option value="240">every 4 hours</option></select></div>
      <div class="row"><label for="lg-hours">Ends</label><select id="lg-hours"><option value="0">when I stop it</option>${[1, 2, 4, 8, 12, 24, 48, 168].map(h => `<option value="${h}">after ${h < 48 ? some(h, "hour") : h / 24 + " days"}</option>`).join("")}</select></div>
      <div class="row"><label for="lg-add">Attenuator</label><div class="two"><input id="lg-add" placeholder="0" title="In front of the analyzer"><span>dB, added to all levels</span></div></div>
      <div class="row"><label for="lg-name">Name</label><input id="lg-name" maxlength="80" placeholder="for example: radio warming up"></div></div>
    <p class="hint" id="lg-plan"></p><div class="btns"><button id="lg-go" class="primary">Start the log</button></div></div>
    <b class="lbl2" id="lg-kept">Your logs</b><div class="files" id="lg-files"></div>`);
  // (only before these parts move to the page. What happens later needs a name here)
  const q = id => box.querySelector("#lg-" + id), name = q("name"), add = q("add");
  q("runs").hidden = !LG.run; q("form").hidden = !!LG.run; if (LG.run) q("runs").children[1].textContent = `${nameOfLog(LG.run.name)}, for ${lasted(clockNow() - LG.run.began)}. Stop it before you start another one.`; q("show").onclick = () => openLog(LG.run.name);
  q("fast").onclick = toggleTurbo; q("all").onclick = addAll; q("none").onclick = () => { F.signals = []; changedSignals(); }; q("go").onclick = startLog;
  for (const id of ["follow", "only"]) { const e = q(id); e.checked = F[id]; e.onchange = () => { F[id] = e.checked; keepLogForm(); fillForm(); }; } for (const id of ["check", "hours"]) { const e = q(id); e.value = F[id]; e.onchange = () => { F[id] = e.value; keepLogForm(); }; }
  for (const [id, e] of [["name", name], ["add", add]]) { e.value = F[id]; e.autocomplete = "off"; e.spellcheck = false; }
  name.oninput = () => { F.name = name.value; keepLogForm(); };
  add.onchange = () => setAdd(add.value);
  q("kept").hidden = !LG.list.length; q("files").append(...LG.list.map(l => {
    const b = el("button", "sv part"); b.append(el("b", "", nameOfLog(l.name)), el("span", l.running ? "ok" : "", l.running ? "running" : lasted(l.total.last - l.total.first)), el("small", "", [dayAndTime(l.began), l.signals.length > 1 ? some(l.signals.length, "signal") : nameOfSignal(l.signals[0]), l.total.events ? some(l.total.events, "event") : "", megabytes(l.bytes)].filter(Boolean).join(" · ")));
    b.title = "Show it"; b.onclick = () => l.running ? openLog(l.name) : openKept(l); return b;
  })); return [...box.childNodes];
}
// one line for its name and its level, and one for its window and its limit
function showSignals() {
  const list = $("lg-signals"), all = LG.form.signals; if (!list) return; $("lg-none").hidden = all.length < 2;
  list.replaceChildren(...all.map((s, i) => {
    const row = htmlOf(`<div class="logsig"><i></i><input aria-label="Name" maxlength="40"><b></b><button title="Take it out of the list">×</button><div><span>±</span><input aria-label="How far its window reaches to both sides" title="How far to look to both sides of it"><select aria-label="Events"><option value="">no events</option><option value="above">event above</option><option value="below">event below</option></select><input aria-label="The level that makes an event"><span>dBm</span></div></div>`).firstChild;
    const [name, half, level] = row.querySelectorAll("input"), side = row.querySelector("select"); row.querySelector("i").style.background = LOG_INKS[i]; for (const e of [name, half, level]) { e.autocomplete = "off"; e.spellcheck = false; }
    name.value = s.name; name.placeholder = nameOfSignal({ ...s, name: "" }); name.oninput = () => { s.name = name.value; keepLogForm(); draw(); }; half.value = fmtF(s.half);
    half.onchange = () => { const t = half.value.trim(), n = parseNum(/[a-z]$/i.test(t) ? t : t + fmtF(s.half).split(" ")[1], "freq"); if (n > 0 && n < 1e9) s.half = n; else log(`Can't read “${half.value}”. Try 200 kHz.`, true); half.value = fmtF(s.half); changedSignals(); };
    side.value = s.limit == null ? "" : s.below ? "below" : "above"; level.hidden = level.nextSibling.hidden = s.limit == null; level.value = s.limit == null ? "" : minus(s.limit);
    side.onchange = () => { s.below = side.value === "below"; s.limit = side.value ? usualLimit(s) : null; changedSignals(); };
    level.onchange = () => { const n = parseFloat(level.value.replace("−", "-").replace(",", ".")); if (n > -200 && n < 100) s.limit = n; else log(`Can't read “${level.value}”. Try −50.`, true); changedSignals(); };
    row.querySelector("button").onclick = () => { all.splice(i, 1); changedSignals(); };
    for (const e of [name, half, level]) e.onkeydown = k => { if (k.key === "Enter") e.blur(); }; return row;
  }));
}
// Above: whenever something is there, so it's clear of the noise. Below: when it has got weaker by 6 dB, or when what comes and goes is gone
function usualLimit(s) {
  const low = inDbm(noise()), { lo = low, hi = low } = s, seen = hi > low + 12, steady = hi - lo < 10;
  return Math.round((s.below ? seen ? Math.max(steady ? lo - 6 : (hi + low) / 2, low + 9) : low + 10 : seen ? Math.max(Math.min((hi + low) / 2, low + 15), low + 9) : low + 15) + addNow());
}
// what's different with every sweep
function fillForm() {
  if (!panelOpen("dl") || LG.open || !$("lg-go")) return; LG.filled = performance.now(); askTxMode(); const F = LG.form, top = T && inDbm(T.ref + Math.max(.3, T.dbdiv * T.ndiv / 80)), high = [], out = [], there = T && !past && !isZero(), rate = frames.length / 3;
  $("lg-turbo").hidden = !!turbo.on || S.sweep > .2;
  F.signals.forEach((s, i) => { const row = $("lg-signals").children[i], w = windowFor(s), l = there && onScreen(s) ? peakIn(w) : null; if (l != null) { s.lo = Math.min(s.lo ?? l, l); s.hi = Math.max(s.hi ?? l, l); if (l >= top) high.push(nameOfSignal(s)); s.out = .8 * (s.out ?? 0) + (goesBeyond(w, l) ? .2 : 0); if (s.out > .5) out.push(nameOfSignal(s)); } if (row) { put(row.children[2], l != null ? levelSaid(l + addNow(), l >= top, 1) : there ? "not in the picture" : ""); row.classList.toggle("off", there && l == null); } });
  const away = F.signals.find(s => !onScreen(s)), n = F.signals.length, day = rate * 864e2 * (8 + 8 * n), slow = 1e3 / rate;
  const wrong = LG.run ? " " : !n ? "Click a signal in the plot first." : isZero() ? "The log needs a normal span." : away ? `${nameOfSignal(away)} isn't in the picture. Go there, or take it out of the list.` : F.only && F.signals.every(s => s.limit == null) ? "To keep only what's near an event, tell for one of the signals what makes one." : "";
  $("lg-go").disabled = !!wrong; put($("lg-plan"), wrong || (high.length ? `${high[0]} runs off the top of the screen, so nobody knows how strong it is. Raise the reference level first. ` : "") + (out.length ? `${out[0]} goes beyond its window, so the log would only know its level. Make the window wider, or the RBW smaller. ` : "") + (rate ? `${rate.toFixed(1)} sweeps a second now, so nothing slips through that lasts ${longTime(slow)} or longer. ${F.only ? "About 3 MB a day, and more for every event." : `About ${megabytes(day + 24e5)} a day.`}${S.span > 2e6 ? " For small drifts, zoom in to 2 MHz or less: the analyzer's own frequency is much steadier there." : ""}` : ""));
}

// ---------- what a log says ----------
function logParts() {
  const live = growing(), box = htmlOf(`<div class="btns"><button id="lg-stop" class="primary">Stop the log</button><button id="lg-back">← All logs</button><button id="lg-chart">Show the chart</button><button id="lg-again" title="A new log of the same signals, in the same range">Log it again</button></div>
    <h3 id="lg-title"></h3><p class="hint" id="lg-what"></p>
    <div class="box warn" id="lg-lost" hidden><b class="lbl"></b><span></span><div class="btns"><button id="lg-undo"></button></div></div>
    <div class="chans" id="lg-list"></div><p class="hint" id="lg-part"></p><p class="hint" id="lg-own"></p>
    <div id="lg-events"><b class="lbl2"></b><div id="lg-heard"></div></div>
    <b class="lbl2">Notes</b><div id="lg-noted"></div><div class="two" id="lg-write"><input id="lg-note" maxlength="500" aria-label="Note" placeholder="What just happened?"><button id="lg-keep">Add</button><button id="lg-drop">Remove</button></div><p class="hint" id="lg-when"></p>
    <b class="lbl2">Keep and share</b><div class="btns"><button id="lg-report" title="What's in the chart, on a page of its own, to look at or to print">Report</button><button id="lg-pdf" title="The report about all of it">Save as PDF</button></div>
    <div class="row"><label for="lg-table">CSV</label><div class="two"><select id="lg-table"><option value="0">every sweep</option><option value="1000">one line a second</option><option value="60000">one line a minute</option><option value="3600000">one line an hour</option><option value="events">the events</option></select><button id="lg-csv" title="A table for a spreadsheet">Save</button></div></div>
    <div class="row"><label for="lg-front">Attenuator</label><div class="two"><input id="lg-front" placeholder="0" title="In front of the analyzer"><span>dB, added to all levels</span></div></div><div class="files" id="lg-file"></div>`);
  const q = id => box.querySelector("#lg-" + id), note = q("note"), front = q("front"), kept = LG.list.find(l => l.name === LG.open && !l.running), name = LG.open;
  q("stop").hidden = !live; q("again").hidden = !!LG.run; q("stop").onclick = e => { e.target.disabled = true; stopLog(); }; q("back").onclick = closeLog; q("chart").onclick = () => showChart(true); q("again").onclick = logAgain; q("undo").onclick = undoLog;
  q("report").onclick = () => window.open(`/report?log=${encodeURIComponent(name)}${LC.view.last === 0 ? "" : `&from=${logView().from}&to=${logView().to}`}`, "_blank"); q("pdf").onclick = async e => { e.target.disabled = true; try { await getLogPdf(name); } catch (x) { log(x.message, true); } e.target.disabled = false; };
  q("table").value = localStorage.getItem("easyate_logtable") ?? "1000"; if (!q("table").value) q("table").value = "1000"; q("table").onchange = () => localStorage.setItem("easyate_logtable", $("lg-table").value);
  q("csv").onclick = () => { const a = el("a"), how = $("lg-table"); a.href = `/logs/${encodeURIComponent(name)}?table=${how.value}`; a.download = `${name.replace(/\.datalog$/, "")}${how.value === "events" ? " events" : ""}.csv`; a.click(); };
  // its time is when someone begins to write, unless it's about a moment in the plot
  note.autocomplete = "off"; note.value = LG.note.text ?? ""; note.oninput = () => { if (LG.note.t == null && note.value) LG.note.t = past?.pair?.log === name ? past.at : growing() ? clockNow() : logEnds().last; LG.note.text = note.value; if (!note.value && LG.note.id == null) LG.note = {}; showNoteTime(); };
  note.onkeydown = e => { if (e.key === "Enter") keepNote(note.value); if (e.key === "Escape") { LG.note = {}; note.value = ""; note.blur(); showNoteTime(); } }; q("keep").onclick = () => keepNote(note.value); q("drop").onclick = () => keepNote("");
  front.autocomplete = "off"; front.onchange = () => { const n = parseFloat(front.value.replace(",", ".") || 0); if (n >= 0 && n <= 200) tellLog({ add: n }); else log(`Can't read “${front.value}”. Try 30.`, true); };
  if (kept) q("file").append(fileRow({ name, title: nameOfLog(name), cells: [], tip: "Show its first moment", folder: "logs", open: () => showLogMoment(kept.total.first), change: changeLogs })); else q("file").hidden = true; if (LG.folder) q("file").title = LG.folder; return [...box.childNodes];
}
function makeLogRow() {
  const box = el("div", "logsum"), b = el("button", "chan"), more = el("div", "more"), table = el("table", "res nums"); b.append(el("i"), el("b"), el("span"), el("em")); more.append(table, el("p", "hint"), el("div", "btns")); box.append(b, more); b.title = "Show it alone";
  for (const name of ["", "Mean", "Lowest", "Highest", "Scatter", "Change", "Drift"]) { const tr = el("tr"); tr.append(el(name ? "td" : "th", "", name), el(name ? "td" : "th", "num", name ? "" : "Level"), el(name ? "td" : "th", "num", name ? "" : "Frequency")); table.append(tr); }
  b.onclick = () => { if ((LC.data?.signals.length ?? 0) > 1) pickSignalOf(box.item); }; const rename = el("button", "", "Give it a name"); more.lastChild.append(rename);
  rename.onclick = () => {
    const field = el("input"), s = LC.data?.signals[box.item]; if (!s) return; field.maxLength = 40; field.value = s.name; field.placeholder = "Name"; rename.replaceWith(field); field.focus(); field.onblur = () => field.replaceWith(rename);
    field.onkeydown = e => { if (e.key === "Enter") tellLog({ names: LC.data.signals.map((o, i) => i === box.item ? field.value : o.name) }); if (e.key === "Enter" || e.key === "Escape") { e.preventDefault(); field.blur(); } };
  }; return box;
}
function fillLogRow(box, i) {
  const d = LC.data, run = growing(), s = d?.signals[i] ?? run.signals[i], now = run?.signals[i].now, [chip, name, freq, level] = box.firstChild.children, more = box.lastChild, open = !!d && (LC.only === i || d.signals.length === 1); chip.style.background = LOG_INKS[i];
  const by = d ? fineOf(d) : 1e3, all = s.level?.all, hz = s.hz?.all, at = v => fmtF(roundTo(s.f + v, by)); put(name, nameOfSignal(s)); box.firstChild.classList.toggle("on", LC.only === i); box.firstChild.classList.toggle("now", !!run?.signals[i].event); more.hidden = !open;
  put(freq, now ? now.there && now.f ? fmtF(roundTo(now.f, by)) : "" : run ? "" : hz ? at(hz.mean) : ""); put(level, now ? now.there ? levelSaid(now.level, now.over) : "not there now" : run ? run.sweeps ? "not in this view" : "" : all ? levelSaid(all.mean, s.over) : "never there"); if (!open) return;
  const long = d.in_view.last - d.in_view.first, [unit, per] = long > 12e5 ? ["/h", 1] : ["/min", 60], lc = levelCourse(s, d), fc = hzCourse(s, d), whole = t => t.replace(/ /g, "\u00a0"), ppm = v => ", " + whole(`${plus(+(v / s.f * 1e6).toFixed(2))} ppm`), three = v => +v.toPrecision(3), cells = table => [...table.rows].slice(1).map(r => [r.children[1], r.children[2]]);
  const level3 = all ? [levelSaid(all.mean, s.over), levelSaid(all.lowest, s.over?.all === 1), levelSaid(all.highest, s.over), `±${all.spread.toFixed(2)} dB`, lc ? lc.clear ? plus(lc.change.toFixed(2)) + " dB" : "steady" : "", lc?.clear ? plus(three(lc.hourly / per)) + " dB" + unit : ""] : [], hz3 = hz ? [at(hz.mean), at(hz.lowest), at(hz.highest), `±${fmtF(roundTo(hz.spread, by))}`, fc ? fc.clear ? whole(movedF(roundTo(fc.change, by))) + ppm(fc.change) : "steady" : "", fc?.clear ? movedF(three(fc.hourly / per)) + unit : ""] : [];
  cells(more.firstChild).forEach(([a, b], n) => { put(a, level3[n] ?? ""); put(b, hz3[n] ?? ""); }); more.firstChild.rows[6].hidden = !lc?.clear && !fc?.clear;
  const w = s.width.all, each = d.events.each[i], share = s.there.all;
  put(more.children[1], [overText(s), outText(s), settledText(fc, lc), w ? widthText(w, d.settings.rbw) : "", s.raw ? "It never stood out from the noise, so these are the highest levels in its window." : share < .999 ? `It was there in ${percent(share)} of the sweeps, and the numbers are about these.` : "", s.limit != null ? each.count ? `${some(each.count, "event")} ${s.below ? "below" : "above"} ${fmtL(s.limit, "dBm", 1)}, ${longTime(each.time)} in all, the longest ${longTime(each.longest)}.` : `No event ${s.below ? "below" : "above"} ${fmtL(s.limit, "dBm", 1)}.` : ""].filter(Boolean).join(" "));
  put(more.lastChild.firstChild, s.name ? "Rename it" : "Give it a name");
}
// Someone has used the analyzer's keys, or it was off for a moment. Then Turbo is gone as well, and this log may have begun with it
const lostTurbo = run => !!run?.counted && !!turbo.ended && !turbo.on;
function showLost(run) {
  const box = $("lg-lost"), gone = lostTurbo(run), [title, text] = box.children; box.hidden = !run?.changed && !gone; if (box.hidden) return;
  put(title, run.changed ? "The analyzer's settings have changed" : "Turbo has ended"); put(text, run.changed ? `The log goes on with what it finds in its windows.${gone ? " Turbo has ended, too." : ""}` : "The log goes on with fewer sweeps, and nobody knows if some are missed.");
  put($("lg-undo"), run.changed ? "Back to the log's settings" : "Turbo on again");
}
async function undoLog(e) { e.target.disabled = true; if (lostTurbo(LG.run)) log("Loading Turbo into the analyzer…"); if (await act("watch_again")) log(""); e.target.disabled = false; }
function fillLog() {
  if (!panelOpen("dl") || !LG.open || !$("lg-title")) return; LG.filled = performance.now(); const d = LC.data, run = growing(), all = d?.total, n = run?.sweeps ?? all?.sweeps ?? 0;
  put($("lg-title"), nameOfLog(LG.open)); $("lg-chart").hidden = chartOpen(); showLost(run); if (!d && !run) return;
  const { first, last } = logEnds(), counted = run ? run.counted : all.counted, missed = run ? run.missed : all.missed, time = run ? `Since ${today(run.began) ? hourMin(run.began) : dayAndTime(run.began)}, for ${longTime(last - run.began)}` : `${fromTo(first, last)}, ${longTime(last - first)}`;
  put($("lg-what"), `${time}. ${some(n, "sweep")}${run?.rate ? `, ${run.rate.toFixed(1)} a second` : ""}, ${megabytes(run?.bytes ?? d.bytes)}. ${!n ? "" : counted > .9 * (n - 20) ? missed ? `${some(missed, "sweep")} (${percent(missed / (n + missed))}) ${missed === 1 ? "was" : "were"} missed.` : "None was missed." : "Without Turbo, nobody knows if some were missed."}`);
  rowsIn($("lg-list"), (d ?? run).signals.map((s, i) => i), makeLogRow, fillLogRow);
  const part = d && LC.view.last !== 0, own = d ? driftText(d) : ""; $("lg-events").hidden = !d?.signals.some(s => s.limit != null); if (!$("lg-front").matches(":focus")) $("lg-front").value = d?.add || "";
  put($("lg-part"), part && d.in_view.last ? `These numbers are about what's in the chart: ${dayOf(first) === dayOf(last) ? `${hms(d.in_view.first)} to ${hms(d.in_view.last)}` : fromTo(d.in_view.first, d.in_view.last)}.` : d && d.signals.length > 1 && LC.only == null ? "Click a signal for its numbers." : ""); $("lg-part").hidden = !$("lg-part").textContent;
  put($("lg-own"), own); $("lg-own").hidden = !own; if (!d) return;
  // events and notes, the newest first
  const events = d.events.list, days = list => withDays(list, e => e.from ?? e.t, dayOf(first) === dayOf(last) ? dayOf(last) : ""), row = (b, { day }) => { b.disabled = !!day; b.classList.toggle("day", !!day); if (day) for (const e of b.children) { put(e, ""); e.style.boxShadow = ""; } if (day) put(b.firstChild, day); return !day; }; put($("lg-events").firstChild, `Events (${d.events.count}${part ? " in the chart" : ""})${events.length < d.events.count ? `, the last ${events.length}` : ""}`);
  rowsIn($("lg-heard"), days(events), () => { const b = el("button", "sig heard"); b.append(el("b"), el("span"), el("i"), el("em")); b.title = "Show it in the chart, and what the screen looked like"; b.onclick = () => goToEvent(b.item); return b; }, (b, e) => {
    if (!row(b, e)) return b.classList.remove("now"); const [time, name, long, level] = b.children, s = d.signals[e.signal]; put(time, hms(e.from)); put(name, nameOfSignal(s)); put(long, e.to > e.from ? longTime(e.to - e.from) : "one sweep"); put(level, levelSaid(e.level, e.over, 1)); b.classList.toggle("now", !!e.open && !!run); name.style.boxShadow = `inset 2px 0 ${LOG_INKS[e.signal]}`;
  });
  rowsIn($("lg-noted"), days([...d.notes].sort((a, b) => b.t - a.t)), () => { const b = el("button", "sig noted"); b.append(el("b"), el("span")); b.title = "Show that moment, or change the note"; b.onclick = () => { changeNote(b.item); goToMoment(b.item.t); }; return b; }, (b, n) => { b.classList.toggle("on", n.note != null && LG.note.id === n.note); if (row(b, n)) { put(b.children[0], hms(n.t)); put(b.children[1], n.text); } });
  showNoteTime();
}
// so that it's in the chart, with something around it
function goToMoment(t, long = 0) { const { from, to } = logView(); if (long || t < from || t > to) { const half = Math.max(long * 2, long ? 5e3 : (to - from) / 2); lookAtLog(t - half, t + half); } showLogMoment(t); }
const goToEvent = e => goToMoment(e.at, Math.max(e.to - e.from, 1e3));
function showNoteTime() {
  if (!$("lg-when")) return; const { id, t } = LG.note, d = LC.data, last = logEnds().last; $("lg-drop").hidden = id == null; put($("lg-keep"), id == null ? "Add" : "Save");
  put($("lg-when"), t != null ? `For ${dayOf(t) === dayOf(last) ? hms(t) : dayAndTime(t)}. Enter keeps it.` : past?.pair?.log === LG.open ? `A new one belongs to the moment in the plot, ${hms(past.at)}.` : growing() ? "A new one gets the time when you begin to write." : d ? "Click the moment in the chart first." : "");
}
async function addNote() { await showPanel("dl"); LG.note = {}; const field = $("lg-note"); if (!field) return; field.value = ""; if (past?.pair?.log !== LG.open && growing()) LG.note.t = clockNow(); showNoteTime(); field.focus(); }
async function changeNote({ note, t, text }) { await showPanel("dl"); LG.note = { id: note, t, text }; const field = $("lg-note"); if (!field) return; field.value = text; fillLog(); field.focus(); }
async function keepNote(text) {
  const { id, t } = LG.note; if (t == null || !text.trim() && id == null) return;
  try { await api("/api/logs", { do: "note", name: LG.open, note: id, t, text }); LG.note = {}; $("lg-note").value = ""; $("lg-note").blur(); readLogAgain(); renewLogPdf(); } catch (e) { log(e.message, true); } showNoteTime();
}
// the same signals in the same range, for example to see whether it's the same another time
async function logAgain() {
  const d = LC.data; if (!d) return; Object.assign(LG.form, { signals: d.signals.map(({ name, f, half, limit, below }) => ({ name, f, half, limit, below })), only: d.only_events, check: String(d.check), add: String(d.add || "") }); keepLogForm();
  const { start, stop } = d.settings; await closeLog(); if (S.start !== start || S.stop !== stop) await act("view", { center: (start + stop) / 2, span: stop - start }); fillForm(); draw();
}
