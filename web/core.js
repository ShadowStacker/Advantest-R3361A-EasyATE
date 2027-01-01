// What every part of the page uses: the analyzer's settings, talking to the server, the settings strip
// and input protection.
const docs = [document];    // this window, and those that parts of the page were moved to
const away = {};            // which parts those are, see app.js
const $ = id => { for (const d of docs) { const e = d.getElementById(id); if (e) return e; } return null; };
let S = {};                 // last settings
let T = null;               // last trace {start, stop, ref, dbdiv, ndiv, unit, levels}
let running = true;
let keysOut = false;        // someone is using the analyzer's own keys: they're locked while we talk to it, so keep quiet
let trouble = "";           // why the analyzer can't be read
let past = null;            // set while the plot shows a moment of the past, a survey or a comparison, see waterfall.js, survey.js, checks.js and filter.js. S and T are from then
const polling = () => running && !keysOut, live = () => polling() && !past;
const nowS = () => past?.S ?? S;   // the settings now, even while the plot shows the past
const maxHz = () => /D$/.test(nowS().model || "") ? 3.6e9 : 2.6e9;

let busyMsg = null;
function showBusy(msg) {
  busyMsg = msg || (keysOut ? "Paused, so that the analyzer's own keys work. Watch its screen for now." : null);
  if (busyMsg) { $("banner").replaceChildren(...(msg ? [el("span", "spin"), " "] : []), busyMsg); $("fps").textContent = ""; }
  showBanner(); if (T) draw(); paintFront();
}
// not over a result: there's no live picture to wait for
const showBanner = () => { $("banner").style.display = (busyMsg || lost?.marked) && !picture() ? "block" : "none"; };

// ---------- parsing ----------
// "2.4G", "50 ms", "−10". 98,5 is 98.5, and 1,300 is 1300. `name`: the setting it's for.
function parseNum(str, kind, name) {
  const m = String(str).trim().replace("−", "-").replace(/^(-?\d+),(\d\d?)(?!\d)/, "$1.$2").replace(/,/g, "").match(/^(-?[\d.]+)\s*([a-zµ ]*)$/i);
  if (!m) return NaN;
  const v = parseFloat(m[1]), u = m[2].trim().toLowerCase();
  if (kind === "level") return u === "" || u.startsWith("db") ? v : NaN;
  const k = u === "" ? unitFor(v, kind, name) : (kind === "freq" ? { hz: 1, k: 1e3, khz: 1e3, m: 1e6, mhz: 1e6, g: 1e9, ghz: 1e9 } : { s: 1, ms: 1e-3, m: 1e-3, us: 1e-6, "µs": 1e-6, u: 1e-6 })[u];
  return k ? v * k : NaN;
}
// A number without a unit has the unit shown, or the nearest one that makes sense: 30 typed over "1.3 GHz" is 30 MHz.
function unitFor(v, kind, name) {
  const units = kind === "freq" ? [1e9, 1e6, 1e3, 1] : [1, 1e-3, 1e-6], now = S[name] || (kind === "freq" ? 1e6 : 1e-3), i = units.findIndex(u => now >= u), [lo, hi] = limits(name, kind);
  return [...units.slice(i), ...units.slice(0, i).reverse()].find(u => v * u >= lo && v * u <= hi) ?? units[i];
}

// ---------- server ----------
function log(msg, err) { const l = $("log"); l.textContent = l.title = msg; l.className = err ? "err" : ""; }
// it goes away by itself once the analyzer can be read again. If that isn't at the next try, the picture is marked as an old one
let lost = null;   // since when there's no picture, and whether it's marked
function showTrouble(msg) {
  if (msg) log(msg, true); else if (trouble && $("log").textContent === trouble) log("");
  if (msg) lost = lost ? { ...lost, marked: true } : { at: Date.now() }; else if (lost) { const back = lost.marked; lost = null; showBanner(); if (back) refreshSettings(); }
  if (msg !== trouble) { trouble = msg; paintFront(); }
  markOld();
}
function markOld() {
  const on = !!lost?.marked; document.body.classList.toggle("lost", on); if (!on || busyMsg) return;
  $("banner").replaceChildren(el("b", "", `No live picture since ${new Date(lost.at).toLocaleTimeString()}`), el("p", "", trouble.replace(/\w$/, "$&."))); showBanner();
  $("fps").textContent = "no picture"; $("prot").className = "off"; $("prot").textContent = "Can't protect";
  $("gstat").textContent = "EasyATE can't reach the analyzer, so it can't watch the input or change the attenuator. Take care yourself of what's on INPUT.";
}
async function api(path, body) {
  const ask = () => fetch(path, body ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) } : {});
  // the browser loses a question when the computer's network changes, such as its Wi-Fi. A command isn't sent twice, though
  const r = await ask().catch(e => body ? Promise.reject(e) : new Promise(then => setTimeout(then, 500)).then(ask))
    .catch(() => { throw new Error("EasyATE isn't running. Start it again, then this page carries on by itself."); });
  const j = await r.json();
  if (j.error) throw new Error(sentence(j.error));
  return j;
}
let refreshing = null, slowTold = false;
// calls that arrive while one is waiting share it, so they can't pile up behind a slow analyzer
function refreshSettings() { return refreshing ??= readSettings().finally(() => { refreshing = null; }); }
async function readSettings() {
  try {
    const j = await api("/api/settings");
    if (j.busy) { if (!nowS().model) $("conn").textContent = j.survey ? "making a survey" : "busy"; else if ($("conn").className === "bad") { $("conn").textContent = `${nowS().model} · GPIB ${nowS().addr}`; $("conn").className = "ok"; } return; }
    const before = (past?.S ?? S).trigger; j.at = performance.now();
    if (past) past.S = j; else S = j;
    showGuard(j.guard); showTurbo(j.turbo); fill(); if (T) draw(); if (!running) followFront();
    // someone switched it with the analyzer's keys or a command: nothing moves until the next sweep is asked for
    if (j.trigger === "single" && before && before !== "single" && running) { setRunning(false); log("The analyzer is in single sweep. Click Run for a live picture."); }
    $("conn").textContent = `${j.model} · GPIB ${j.addr}`; $("conn").className = "ok"; $("conn").title = "Connected through " + j.port;
    if (j.delay_ms > 10) {
      $("conn").title += `. Its driver holds every answer back for ${Math.round(j.delay_ms)} ms, so the picture comes less often without Turbo. The guide "GPIB" tells how to change that ("Latency").`;
      if (!slowTold) { slowTold = true; log("The adapter's driver holds answers back, which slows the picture. Point at the port's name on the left to learn more."); }
    }
  } catch (e) { $("conn").textContent = "not connected"; $("conn").className = "bad"; log(e.message, true); }
}
async function set(name, value) {
  if (atWork()) return;
  try {
    leavePast(); if (["span", "start", "stop"].includes(name)) { if (S.explore?.listening) await stopListen(); await stopWatch(); }
    const r = await api("/api/set", { name, value });
    if (r.busy) return log(r.busy, true);
    log(`${LABEL[name] || name} → ${typeof value === "number" && SHOW[name] ? SHOW[name](value) : value}`); resetHold(); await refreshSettings();
  } catch (e) { log(e.message, true); await refreshSettings(); }
}
async function act(name, arg) {
  if (atWork(name)) return;
  leavePast(); if (name === "view" || name === "linear") await stopWatch();
  try {
    const r = await api("/api/action", { name, arg });
    if (r.busy) { log(r.busy, true); return; }
    await refreshSettings(); return r;
  } catch (e) { log(e.message, true); }
}
let polls = 0;   // during a band watch or a data log, the settings stay the same, and every question to the analyzer costs time
setInterval(() => polling() && polls++ % (tied() ? 5 : 1) === 0 && refreshSettings(), 4000);

// ---------- settings strip ----------
const SHOW = { center: fmtF, span: fmtF, start: fmtF, stop: fmtF, rbw: fmtF, vbw: fmtF, sweep: fmtT, ref: v => fmtL(v, S.unit), att: v => v + " dB", tg: v => fmtL(v, "dBm", 0) };
const LABEL = { center: "center", span: "span", start: "start", stop: "stop", ref: "reference level", rbw: "RBW", vbw: "VBW", sweep: "sweep time", att: "attenuator", tg: "generator", dbdiv: "dB per division" };
function fill() {
  for (const k in SHOW) if (document.activeElement !== $(k)) $(k).value = S[k] == null ? "" : SHOW[k](S[k]);
  $("dbdiv").value = String(S.dbdiv); $("detector").value = S.detector;
  for (const k of ["rbw", "vbw", "sweep", "att"]) document.querySelector(`[data-set=${k}]`).classList.toggle("on", !!S[k + "_auto"]);
  $("tgcell").hidden = document.querySelector("[data-panel=fc]").hidden = nowS().tg == null; $("tgcell").classList.toggle("on", !!S.tg_on); $("tgbtn").classList.toggle("on", !!S.tg_on); $("tgbtn").textContent = S.tg_on ? "on" : "off";
  showFlags();
}
// The analyzer shows UNCAL then. Its filters need time to follow (the rule is checked on a real one)
function tooFast() {
  if (past || !S.span || S.sweep_auto !== false || S.span_mode === "log") return false;
  return S.sweep < .99 * 2 * S.span / (S.rbw * Math.min(S.rbw, S.vbw));
}
// things that are easily forgotten: one click puts them right. And a backup, which takes long
$("uncal").onclick = async () => { for (const k of ["rbw", "vbw", "sweep"]) await set(k, "auto"); };
function showFlags() {
  const fast = tooFast(); $("uncal").hidden = !fast; $("sweep").classList.toggle("toofast", fast);
  const { running, chips, done, size } = BK.job;
  const flags = [S.cal && ["30 MHz test signal is on ×", "Switch it off", () => act("cal_off")],
    S.span === 0 && ["Zero span ×", "Back to a normal span", back], S.span_mode === "log" && ["Log span ×", "Back to a normal span", () => act("linear")],
    S.auto_local === false && ["Keys locked ×", "Release the analyzer's own keys after every request", () => act("auto_local", true)],
    HR.now?.state === "none" && ["Not calibrated", "The analyzer has no calibration results, so levels can be off by a few dB. Click to see more", () => openHealth()],
    running && [`Backing up the ${CHIPS[chips]}${size ? ` ${Math.floor(100 * done / size)}%` : "…"}`, "Show how far it is", openBackups]].filter(Boolean);
  const key = flags.map(f => f[0]).join();
  if ($("flags").dataset.key !== key) {
    $("flags").dataset.key = key;
    $("flags").replaceChildren(...flags.map(([text, tip, run]) => { const b = el("button", "", text); b.title = tip; b.onclick = run; return b; }));
  }
}
// one step up or down, like the analyzer's own step keys
function rung(v, d, of) {
  const e = Math.floor(Math.log10(v)), all = [e - 1, e, e + 1].flatMap(x => of.map(m => m * 10 ** x));
  return d > 0 ? all.find(r => r > v * 1.01) : all.findLast(r => r < v * .99);
}
const division = (v, d) => v + d * (S.span || S.rbw) / 10, within = (v, lo, hi) => clamp(v, Math.max(0, lo), Math.min(maxHz(), hi));
const STEP = { center: (v, d) => within(division(v, d), S.span / 2, maxHz() - S.span / 2), start: (v, d) => within(division(v, d), 0, S.stop - 1e3), stop: (v, d) => within(division(v, d), S.start + 1e3, 1e12),
  span: (v, d) => rung(v, d, [1, 2, 5]), sweep: (v, d) => rung(v, d, [1, 2, 5]), rbw: (v, d) => rung(v, d, [1, 3]), vbw: (v, d) => rung(v, d, [1]),
  ref: (v, d) => v + d * (S.dbdiv || 10), att: (v, d) => v + 10 * d, tg: (v, d) => v + 5 * d };
const RANGE = { span: [1e3, 3.6e9], sweep: [.03, 1000], rbw: [30, 1e6], vbw: [10, 1e6], ref: [-109.9, 40], att: [0, 50], tg: [-50, 0] };
const ABOVE_DBM = { dBmV: 47, dBuV: 107, "dBuV emf": 113, dBpW: 90 };   // how much higher numbers are in these units
const limits = (name, kind) => {
  const [lo, hi] = RANGE[name] || [0, 1e12], more = name === "ref" ? ABOVE_DBM[S.unit] ?? 0 : 0;
  return [lo + more, kind === "freq" ? Math.min(hi, maxHz()) : hi + more];
};
const waiting = {};
function stepSetting(name, d) {
  const inp = $(name), v = parseNum(inp.value, inp.dataset.kind, name); if (isNaN(v)) return;
  const to = +clamp(STEP[name](v, d), ...limits(name, inp.dataset.kind)).toPrecision(9);
  inp.value = SHOW[name](to);
  clearTimeout(waiting[name]); waiting[name] = setTimeout(() => apply(name, to), 200);   // several steps go out as one
}
// Send a typed or stepped value. There's nothing to see below 0 Hz or above the top, so a range that would reach there
// is made to fit: a new center makes the span smaller, a new span moves the center.
function apply(name, v) {
  if (picture() && name === "ref") return scalePicture({ ref: v });
  const inside = picture() && ["center", "span", "start", "stop"].includes(name);   // that only moves the picture
  if (!inside) { if (atWork()) return fill(); leavePast(); }
  const top = maxHz(), { start, stop, center = (start + stop) / 2, span = stop - start } = inside ? range() : S;
  let c = center, s = span;
  if (name === "center" && v > 0 && v < top) { c = v; s = Math.min(span, 2 * v, 2 * (top - v)); }
  else if (name === "span" && v > 0) { s = Math.min(v, top); c = clamp(center, s / 2, top - s / 2); }
  else if (name === "start" && v >= stop && v < top) { s = Math.min(span, top - v); c = v + s / 2; }
  else if (name === "stop" && v <= start && v > 0) { s = Math.min(span, v); c = v - s / 2; }
  if (inside) return s === span && c === center ? goTo(name === "start" ? v : start, name === "stop" ? v : stop) : goTo(c - s / 2, c + s / 2);
  S[name] = v;
  if (name === "center" ? s === span : name === "span" ? c === center : s === span && c === center) return set(name, v);
  log(`${LABEL[name]} → ${fmtF(v)}, ${name === "center" ? "span reduced to " + fmtF(s) : "center moved to " + fmtF(c)} to fit`);
  resetHold(); return act("view", { center: c, span: s });
}
function commit(inp) {
  const v = parseNum(inp.value, inp.dataset.kind, inp.id);
  if (isNaN(v)) { log(`Can't read “${inp.value}”. Try 100M, 2.4G, 30k, 50ms or −10.`, true); inp.select(); return false; }
  clearTimeout(waiting[inp.id]); apply(inp.id, v); return true;
}
$("strip").addEventListener("keydown", e => {
  const inp = e.target; if (!inp.dataset.kind) return;
  if (e.key === "Enter") { if (commit(inp)) inp.blur(); }
  else if (e.key === "Tab") { if (inp.value !== SHOW[inp.id](S[inp.id])) commit(inp); }
  else if (e.key === "Escape") inp.blur();
  else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); stepSetting(inp.id, e.key === "ArrowUp" ? 1 : -1); }
});
$("strip").addEventListener("focusin", e => { if (e.target.dataset.kind) { e.target.select(); showHint("Enter applies · ↑ ↓ step · Esc cancels"); } });
$("strip").addEventListener("focusout", () => { fill(); showHint(); });
document.querySelectorAll("#strip input").forEach(i => { i.autocomplete = "off"; i.spellcheck = false; });
document.querySelectorAll("[data-set]").forEach(b => b.onclick = () => set(b.dataset.set, b.dataset.val));
$("dbdiv").onchange = () => { const v = parseFloat($("dbdiv").value); if (picture()) scalePicture({ dbdiv: v }); else set("dbdiv", v); };
const fullSpan = () => picture() || onlyEnlarges() ? goTo(0, maxHz()) : set("span", "full");
$("detector").onchange = () => act("detector", $("detector").value);
const generator = () => act("tg", !S.tg_on);
$("tgbtn").onclick = generator;
const HINT = "Wheel zooms · drag moves · click sets a marker · ? shows all keys", FRONT_HINT = "Click the keys · turn the knob with the mouse or its wheel · type numbers · ? shows all keys";
function showHint(text = document.body.classList.contains("fronted") ? FRONT_HINT : HINT) { $("hint").textContent = text; }
showHint();

// ---------- running and pausing ----------
function showRun() {
  $("run").textContent = past ? "Back to live" : running ? "Pause" : "Run";
  $("run").title = past ? "Show what the analyzer sees now (Esc)" : "Pause or run the live picture (Space)." + (turbo.fast ? "" : " The analyzer's own keys only work while it's paused.");
}
function setRunning(on) {
  running = on; showRun(); $("fps").textContent = on ? "" : "paused";
  recordings({ do: on ? "run" : "pause" }).catch(() => {});   // while recording, the program reads the analyzer itself
}
async function toggleRun() {
  if (past) return backToLive(); setRunning(!running); log(!running && tied() ? `The picture stands still. The ${watching() ? "band watch" : "data log"} goes on.` : "");
  if (running && !tied()) { await act("continuous"); sendView(); }
}
async function singleSweep() {
  if (atWork()) return;
  leavePast(); setRunning(false); log("Single sweep…"); await sendView(true);
  const r = await act("single"); await grab(); log(r?.done ? "Single sweep done." : "The sweep didn't finish in time.", !r?.done);
}
$("run").onclick = toggleRun; $("single").onclick = singleSweep;

// ---------- Turbo ----------
// A small program in the analyzer's working memory that hands over every sweep as soon as it's done, see docs/TURBO.md
let turbo = {}, switching = false;   // {on, fast, ended}: `ended` tells why it went off by itself
const TURBO_ASK = `Switch Turbo on?

The live picture then comes three to four times as often, and the analyzer's own keys work meanwhile.

For this, EasyATE puts a small program into memory that the analyzer doesn't use. First it checks that this is an analyzer it knows, and that the memory is free. The calibration and your saved settings stay as they are. When you switch Turbo or the analyzer off, the program is gone.

Turbo is new, and only one analyzer has run it so far. If yours ever stops responding: pull the GPIB adapter off, switch the analyzer off and on, and plug the adapter in again.`;
const NO_COPY = `Make a backup first?

Turbo is a program of its own inside the analyzer. Before it goes there, EasyATE wants a copy of the factory's calibration on this computer, to be on the safe side. That takes a minute, and you need it only once.`;
function showTurbo(t) {
  if (!t || switching) return;
  if (turbo.on && t.ended) log(`Turbo is off now: ${t.ended}. Click Turbo to switch it on again.`, true);
  turbo = t; const b = $("turbo"); b.classList.toggle("on", t.on); b.classList.toggle("waits", t.on && !t.fast); b.setAttribute("aria-pressed", t.on);
  b.title = t.fast ? "Turbo is on: every sweep arrives as soon as it's done, and the analyzer's own keys work meanwhile (Q)"
    : t.on ? "Turbo is on, but right now the traces come the normal way. It needs trace A, a free-running sweep of 200 ms or less, and no max hold, average or list of the analyzer's own (Q)"
    : t.ended ? `Turbo went off by itself: ${t.ended}. Click to switch it on again (Q)` : "Get the live picture three to four times as often (Q)";
  showRun();
}
async function toggleTurbo() {
  // a data log or a band watch that began with Turbo can have it back, if it went off by itself. The program knows if this one did
  if (switching || !(tied() && turbo.ended && !turbo.on) && atWork("turbo")) return;
  const on = !turbo.on, copies = BK.job.list?.eeprom;
  if (on && copies && !copies.some(c => c.checksum_ok)) {
    if (await askYes(NO_COPY, "Make a backup")) { openBackups(); if (!BK.job.running) startBackup("eeprom"); }
    return;
  }
  if (on && !localStorage.getItem("easyate_turbo") && !await askYes(TURBO_ASK, "Switch it on")) return;
  switching = true; $("turbo").classList.add("busy"); if (on) log("Loading Turbo into the analyzer…");
  try {
    const r = await api("/api/action", { name: "turbo", arg: on }); if (r.busy) log(r.busy, true);
    else { log(on ? "Turbo is on." : "Turbo is off."); if (on) localStorage.setItem("easyate_turbo", "1"); }
  } catch (e) { log(e.message, true); }
  switching = false; $("turbo").classList.remove("busy"); turbo = {}; refreshSettings();
}
$("turbo").onclick = toggleTurbo;

// ---------- questions ----------
// In a box of the page's own: browsers inside other programs often show none and answer Cancel, and the others stop the live picture.
// What comes before an empty line is the heading. `yes`: what the button says. `win`: the window it was asked in.
let answer = null;   // where the answer goes, while there's a question
function question(text, yes, win, value, max) {
  answer?.(null);
  const box = $("askdlg"), field = $("asktext"), [head, ...more] = text.split("\n\n");
  $("askhead").textContent = head; $("askmore").textContent = more.join("\n\n"); $("askyes").textContent = yes;
  field.hidden = value == null; field.value = value ?? ""; if (max) field.maxLength = max;
  if (box.ownerDocument !== win.document) win.document.body.append(box);
  box.showModal(); if (!field.hidden) field.select();
  return new Promise(done => { answer = a => { answer = null; box.close(); if (box.ownerDocument !== document) document.body.append(box); done(a); }; });
}
const askYes = (text, yes, win = window) => question(text, yes, win).then(a => a != null);
const askText = (text, yes, value, max, win = window) => question(text, yes, win, value.slice(0, max), max);   // null: cancelled
$("askyes").onclick = () => answer?.($("asktext").value);
$("asktext").onkeydown = e => { if (e.key === "Enter" && !e.repeat) { e.preventDefault(); $("askyes").click(); } };
$("askdlg").addEventListener("close", () => { if (!$("askdlg").open) answer?.(null); });

// ---------- files ----------
// A line in a list of files, such as recordings. A click opens it, and it can be renamed, copied and deleted.
// `change`: tells the program to do one of these.
function fileRow({ name, title, cells = [], tip, folder, busy, open, change }) {
  const row = el("div", "filerow"), b = el("button", "open"), copy = el("a", "", "Save a copy");
  const small = (text, tip, run) => { const s = el("button", "", text); s.title = tip; s.disabled = !!busy; s.onclick = run; return s; };
  b.append(el("b", "", title), ...cells.map(c => el("span", "", c))); b.title = tip; b.onclick = open;
  copy.href = `/${folder}/${encodeURIComponent(name)}`; copy.download = name; copy.title = "For example to send it to someone";
  const rename = () => {
    const box = el("input"), done = () => { box.onblur = null; box.replaceWith(b); };
    box.value = title; box.title = "Enter saves the name"; b.replaceWith(box); box.select(); box.focus(); box.onblur = done;
    box.onkeydown = e => { if (e.key === "Enter") change({ do: "rename", name, to: box.value }); if (e.key === "Escape") { e.preventDefault(); done(); } };
  };
  const remove = async () => { if (await askYes(`Delete “${title}”${cells[0] ? ` (${cells[0]})` : ""}?\n\nThis can't be undone.`, "Delete", row.ownerDocument.defaultView)) change({ do: "delete", name }); };
  row.append(b, small("Rename", "Give it a name", rename), copy, small("Delete", "Delete it from the disk", remove));
  return row;
}
function download(blob, ext) {
  const a = document.createElement("a"); a.href = URL.createObjectURL(blob);
  const now = new Date(); a.download = `easyate-${new Date(now - now.getTimezoneOffset() * 6e4).toISOString().replace(/[:.]/g, "-").slice(0, 19)}.${ext}`; a.click();
}

// ---------- input protection ----------
let alarmed = "";
function showGuard(g) {
  if (!g) return;
  const why = g.alarm?.text ?? ""; if (why !== alarmed) { alarmed = why; if (why) refreshSettings(); }   // it has raised the attenuator
  const { att } = nowS(), limit = Math.min(25, (att ?? 10) - 5); if (g.tx !== TC.mode) { TC.mode = g.tx; renderTx(); }
  $("prot").className = g.tx ? "tx" : g.on ? "" : "off";
  $("prot").textContent = g.tx ? "Transmitter mode" : g.on ? "Input protected" : "Protection off";
  $("gstat").textContent = g.tx ? `Transmitter mode: the attenuator stays at ${g.floor} dB or more. Connect the external attenuator to INPUT first, then the radio. And don't press PRESET on the analyzer: that turns its attenuator down.`
    : g.on ? `The guard is on. At ${att ?? "?"} dB attenuation, keep INPUT below about ${plus(limit)} dBm.`
    : "The guard is OFF. Nothing stops the attenuator from being set too low.";
  $("guardbtn").textContent = g.on ? "Turn guard off" : "Turn guard on";
  $("guardbtn").disabled = g.tx; $("guardbtn").dataset.on = g.on ? "1" : "";
  $("txbtn").textContent = g.tx ? "End transmitter mode" : "Connect a transmitter…"; $("txbtn").dataset.tx = g.tx ? "1" : "";
  markOld();
  const al = $("alarm");
  al.style.display = g.alarm ? "flex" : "none";
  if (g.alarm) { al.className = g.alarm.danger ? "danger" : ""; al.firstElementChild.textContent = minus(g.alarm.text); $("findlvl").style.display = g.alarm.danger ? "none" : ""; }
}
$("guardbtn").onclick = async () => {
  const on = !!$("guardbtn").dataset.on;
  if (on && !await askYes("Turn off input protection?\n\nThe attenuator can then be set below 10 dB, and strong signals no longer raise it. Only do this for weak signals, with no transmitter nearby.", "Turn it off")) return;
  act("guard", !on);
};
$("ackalarm").onclick = () => act("guard_ack");
$("findlvl").onclick = async () => { log("Measuring with full attenuation…"); const r = await act("find_level"); if (r) log(`Strongest signal: ${fmtL(r.level)}`); };

// name, its highest power, and whether it sends short packets
const TXCHIPS = [["LoRa node, 22 dBm", 22, "dbm", true], ["LoRa node, 28 dBm", 28, "dbm", true], ["LoRa node, 1 W", 1, "w", true], ["LoRa node, 2 W", 2, "w", true], ["SDR that can send", 15, "dbm"], ["Handheld, 5 W", 5, "w"], ["Handheld, 10 W", 10, "w"], ["Mobile radio, 50 W", 50, "w"], ["HF radio, 100 W", 100, "w"]];
$("txchips").append(...TXCHIPS.map(([name, v, u]) => {
  const b = el("button", "", name); b.onclick = () => { $("txp").value = v; $("txu").value = u; planTx(); }; return b;
}));
function txArgs() {
  const p = parseFloat($("txp").value), f = $("txf").value.trim();
  return { tx_dbm: $("txu").value === "w" ? (p > 0 ? 10 * Math.log10(p * 1000) : NaN) : p, ext_db: parseFloat($("txa").value), rating_w: parseFloat($("txr").value), freq: f ? parseNum(f, "freq") : null };
}
// `cls`: good, care or bad
function showPlan(box, cls, title, items = [], chain = "") {
  box.className = "plan " + cls; box.replaceChildren();
  if (chain) box.append(el("div", "chain", chain));
  box.append(el("b", "", title));
  if (items.length) { const ul = el("ul"); ul.append(...items.map(x => el("li", "", minus(x)))); box.append(ul); }
}
const chainOf = (p, ext) => `radio ${watts(p.tx_watts)} (${plus(+p.tx_dbm.toFixed(1))}\u00a0dBm)${ext ? `  →  −${ext}\u00a0dB` : ""}  →  INPUT\u00a0${plus(+p.input_dbm.toFixed(1))}\u00a0dBm`;
// Whether it's safe to connect a transmitter like this, and why. Nothing if there's a newer question already.
let planSeq = 0;
async function planFor(box, a) {
  const seq = ++planSeq; let p;
  try { p = await api("/api/action", { name: "tx_prepare", arg: a }); } catch (e) { if (seq !== planSeq) return; showPlan(box, "bad", e.message); return false; }
  if (seq !== planSeq) return;
  if (p.busy) { showPlan(box, "care", p.busy); return false; }
  if (!p.ok) showPlan(box, "bad", "Don't connect it like this.", [...p.problems, `What you need: ${p.needed_db} dB or more, rated for ${watts(p.needed_w)} or more.`], chainOf(p, a.ext_db));
  else showPlan(box, p.cautions.length ? "care" : "good", p.cautions.length ? "OK, with care" : "Safe to connect", [...p.cautions, `The analyzer will be set to ${p.att} dB attenuation, reference level ${fmtL(p.ref, "dBm", 0)}.`], chainOf(p, a.ext_db));
  return p.ok;
}
async function planTx() {
  const a = txArgs(); $("txgo").disabled = true;
  if (Number.isNaN(a.freq)) return showPlan($("txplan"), "bad", "Can't read that frequency. Try 906.875M.");
  const ok = await planFor($("txplan"), a); if (ok != null) $("txgo").disabled = !ok;
}
["txp", "txu", "txa", "txr", "txf"].forEach(id => $(id).addEventListener("input", planTx));
async function transmitter() {
  if ($("txbtn").dataset.tx) {
    if (await askYes("Is the transmitter disconnected from the analyzer?\n\nEnding transmitter mode lets the attenuator go back down.", "Yes, it's disconnected")) await act("tx_end");
    return;
  }
  $("txdlg").showModal(); planTx();
}
$("txbtn").onclick = transmitter;
$("txgo").onclick = async () => {
  try {
    const p = await api("/api/action", { name: "tx_prepare", arg: { ...txArgs(), go: true } });
    if (p.busy || !p.ok) return planTx();
    $("txdlg").close(); resetHold(); await refreshSettings();
    log(`Ready: connect the attenuator first, then the radio. Expect about ${fmtL(p.input_dbm, "dBm", 0)}.`);
    if (!running) toggleRun();   // the guard watches the live trace
  } catch (e) { showPlan($("txplan"), "bad", e.message); $("txgo").disabled = true; }
};
