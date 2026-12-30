// Side panels, menus, keyboard shortcuts, and parts of the page in windows of their own. Starts everything.

// ---------- side panels ----------
const PANELS = { ex: "explore", sv: "survey", bw: "bandpane", dl: "logpane", gt: "ghostpane", nf: "noisepane", fc: "filterpane", tx: "txpane", learn: "learn", wiz: "wizard", ft: "factorypane", ap: "appspane" };
const panelOpen = id => !$(PANELS[id]).hidden;
async function showPanel(id) {
  const was = Object.keys(PANELS).find(panelOpen);
  if (was === id) return;
  if (was === "ex" && S.explore?.listening) await stopListen();
  if (was === "learn" && LS.id) await leaveLesson();
  if (was === "nf") await stopWatch();
  if (!id) putBack("dock"); else if (id !== "ex") inPlot(() => {})();   // these are about what's in the plot
  for (const p in PANELS) { $(PANELS[p]).hidden = p !== id; document.querySelector(`[data-panel=${p}]`).classList.toggle("on", p === id); }
  $("dock").hidden = !id; if (id) $(PANELS[id]).scrollTop = 0; draw();
  if (id === "ex") renderBands();
  if (id === "sv") openSurveys();
  if (id === "bw") openBandWatch();
  if (id === "dl") openLogs();
  if (id === "gt") openGhosts();
  if (id === "nf") openNoise();
  if (id === "fc") openFilters();
  if (id === "tx") openChecked();
  if (id === "learn") renderLearn();
  if (id === "wiz") { renderWizard(); pollWizard(); }
  if (id === "ft") openFactory();
  if (id === "ap") openApps();
}
const togglePanel = id => showPanel(panelOpen(id) ? null : id);
document.querySelectorAll("[data-panel]").forEach(b => b.onclick = () => togglePanel(b.dataset.panel));
document.querySelectorAll("[data-close]").forEach(b => b.onclick = () => showPanel(null));

// drag the edge of the side panel, the terminal, the waterfall or the chart of a data log to resize it
document.querySelectorAll("[data-grip]").forEach(g => {
  const what = g.dataset.grip, side = what === "dock", key = "easyate_" + what, apply = v => $(what).style.setProperty(side ? "--dockw" : "--high", v + "px");
  if (localStorage.getItem(key)) apply(localStorage.getItem(key));
  g.onpointerdown = e => { g.setPointerCapture(e.pointerId); g.classList.add("on"); };
  g.onpointermove = e => {
    if (!g.hasPointerCapture(e.pointerId)) return;
    const r = $(what).getBoundingClientRect(), v = Math.round(side ? clamp(r.right - e.clientX, 260, innerWidth * .6) : clamp(r.bottom - e.clientY, 90, innerHeight * .7));
    apply(v); localStorage.setItem(key, v);
  };
  g.onpointerup = () => g.classList.remove("on");
});

// ---------- windows ----------
// The plot, the side panel, the terminal and the front panel can move to a window of their own, for a second screen.
// The elements move, so everything about them keeps working.
const NAMES = { plotbox: "Plot", dock: "Side panel", term: "Terminal", front: "Front panel" };
function popOut(id) {
  if (away[id]) return away[id].win.focus();
  const r = $(id).getBoundingClientRect(), wide = r.width || Math.min(1400, screen.availWidth * .8), high = r.height || wide / 1.908 + 26;
  const win = open("/window", "", `popup,width=${Math.max(420, Math.round(wide))},height=${Math.max(320, Math.round(high))}`);
  if (!win) return log("The browser blocked the new window. Allow pop-ups for this page, then try again.", true);
  away[id] = { win };
}
// called by the new window as soon as it's there
function arrived(win) {
  const id = Object.keys(away).find(i => away[i].win === win); if (!id || away[id].home) return;
  const box = $(id), home = el("div", "away", `${NAMES[id]}: in its own window`), b = el("button", "", "Bring it back");
  home.style.gridArea = "plot"; home.hidden = id !== "plotbox"; home.append(b); b.onclick = () => putBack(id);
  away[id].home = home; box.replaceWith(home); win.document.body.append(box); win.document.title = "EasyATE · " + NAMES[id];
  docs.push(win.document); listen(win.document); win.addEventListener("resize", draw); draw(); placeFront();
  // closing the front panel's window closes the panel. Everything else comes back to this page
  win.addEventListener("pagehide", () => { if (!away[id]) return; putBack(id); if (id === "front") showFront(false); });
}
function putBack(id) {
  const a = away[id]; if (!a) return; delete away[id];
  if (a.home) {
    a.win.document.querySelectorAll("dialog").forEach(d => { d.close(); document.body.append(d); });
    a.home.replaceWith($(id)); docs.splice(docs.indexOf(a.win.document), 1);
  }
  a.win.close(); draw(); placeFront();
}
addEventListener("pagehide", () => Object.keys(away).forEach(putBack));
const POP = '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor"><path d="M5 1.5H1.5v9h9V7M7 1.5h3.5V5M10.5 1.5 5.5 6.5"/></svg>';
document.querySelectorAll("[data-pop]").forEach(b => { b.innerHTML = POP; b.title = "Move to its own window, for example on a second screen"; b.onclick = () => popOut(b.dataset.pop); });

// ---------- menus and shortcuts ----------
const toggleNames = () => { showNames = !showNames; localStorage.setItem("easyate_names", showNames ? "" : "off"); draw(); };
const preset = async (win = window) => {
  if (!await askYes("Preset the analyzer to its factory settings?\n\nCalibration data and saved settings aren't affected.", "Preset", win)) return;
  resetFront(); if (await act("preset", ofThisPage())) log("Preset. To undo it: Save/Recall, Back to the settings before."); resetHold(); readSaved();
};
const visit = file => window.open("https://github.com/ShadowStacker/Advantest-R3361A-EasyATE/blob/main/" + file, "_blank", "noopener");
// What it says, shortcut, what it does, for things that can be on: whether they are, and whether it can't be used now.
// 0 is a line.
const MENUS = {
  File: [
    ["Record the waterfall", "", toggleRecord, () => rec.on], ["Recordings…", "O", openRecordings], 0,
    ["Save picture", "", inPlot(savePicture)], ["Save picture of the data log", "", () => saveLogPicture()], ["Screenshot of the analyzer…", "D", () => takeShot()], ["Save trace as CSV", "", saveCsv], ["Save waterfall as CSV", "", saveFallCsv], ["Save command log", "", saveLog],
  ],
  Measure: [
    ["Explore signals", "E", () => togglePanel("ex"), () => panelOpen("ex")], ["Survey", "Y", () => togglePanel("sv"), () => panelOpen("sv")], ["Band watch", "K", () => togglePanel("bw"), () => panelOpen("bw")], ["Data log", "", () => togglePanel("dl"), () => panelOpen("dl")], ["Ghost test", "G", () => ghostTest()], ["Noise finder", "I", () => togglePanel("nf"), () => panelOpen("nf")], ["Filter check", "J", () => togglePanel("fc"), () => panelOpen("fc")], ["Transmitter check", "", () => togglePanel("tx"), () => panelOpen("tx")], ["Connect a transmitter…", "", transmitter], 0,
    ["Highest peak", "P", inPlot(peak)], ["Next peak", "N", inPlot(nextPeak)], ["Marker to center", "M", markerToCenter], ["Clear markers", "Delete", clearMarks], 0,
    ["Tune my SDR to the marker", "Z", inPlot(markerToSdr)], ["Marker to where my SDR is", "", inPlot(markerFromSdr)], ["My SDR program…", "", openSdr], 0,
    ["Max hold", "H", inPlot(() => setHold(!holdOn), () => holdOn), () => holdOn], ["Average", "A", inPlot(() => setAvg(!avgOn), () => avgOn), () => avgOn], ["Start both over", "X", startOver], 0,
    ["Store reference", "", inPlot(storeRef)], ["Show relative to it", "", inPlot(() => refTrace && setRel(!relOn), () => relOn), () => relOn],
  ],
  "Save/Recall": savedMenu,
  View: [
    ["Full span", "F", fullSpan], ["Zoom in", "+", () => zoom(.5)], ["Zoom out", "−", () => zoom(2)], ["Previous view", "Backspace", back], 0,
    ["Waterfall", "W", inPlot(toggleFall, fallOpen), fallOpen], ["Chart of the data log", "", inPlot(toggleChart, chartOpen), chartOpen], ["Band names", "", inPlot(toggleNames, () => showNames), () => showNames],
  ],
  Analyzer: [
    ["Live picture", "Space", toggleRun, () => running], ["Single sweep", "Enter", singleSweep], ["Turbo", "Q", toggleTurbo, () => turbo.on], 0,
    ["Everything automatic", "", () => act("all_auto")], ["30 MHz test signal", "", () => act(S.cal ? "cal_off" : "cal_on"), () => S.cal], ["Tracking generator", "", generator, () => S.tg_on], ["Preset…", "", preset], 0,
    ["Release its keys after every request", "", () => act("auto_local", S.auto_local === false), () => S.auto_local], ["Release its keys now", "", () => act("local")],
  ],
  Calibrate: [
    ["Calibration wizard", "", () => togglePanel("wiz"), () => panelOpen("wiz")], ["Factory tests", "", () => togglePanel("ft"), () => panelOpen("ft")], ["Health record…", "", () => openHealth()], ["Back up calibration and firmware…", "", openBackups],
  ],
  Window: [
    ["Front panel", "V", () => showFront(!frontOpen()), frontOpen], ["Explore", "", () => togglePanel("ex"), () => panelOpen("ex")], ["Survey", "", () => togglePanel("sv"), () => panelOpen("sv")], ["Band watch", "", () => togglePanel("bw"), () => panelOpen("bw")], ["Data log", "", () => togglePanel("dl"), () => panelOpen("dl")], ["Ghost test", "", () => togglePanel("gt"), () => panelOpen("gt")], ["Noise finder", "", () => togglePanel("nf"), () => panelOpen("nf")], ["Filter check", "", () => togglePanel("fc"), () => panelOpen("fc")], ["Transmitter check", "", () => togglePanel("tx"), () => panelOpen("tx")], ["Learn", "", () => togglePanel("learn"), () => panelOpen("learn")], ["Apps for its own screen", "", () => togglePanel("ap"), () => panelOpen("ap")], ["Terminal", "T", () => setTerm(!termOpen()), termOpen], 0,
    ["Front panel in its own window", "", () => { if (away.front) return putBack("front"); if (!frontOpen()) showFront(true); popOut("front"); }, () => !!away.front],
    ["Plot in its own window", "", () => away.plotbox ? putBack("plotbox") : popOut("plotbox"), () => !!away.plotbox],
    ["Terminal in its own window", "", () => { if (away.term) return putBack("term"); if (!termOpen()) setTerm(true); popOut("term"); }, () => !!away.term],
  ],
  Help: [
    ["Short lessons", "L", () => togglePanel("learn"), () => panelOpen("learn")], ["Keyboard and mouse", "?", help], 0,
    ["Guide: explore, listen, learn", "", () => visit("docs/EXPLORE.md")], ["Guide: your SDR as a partner", "", () => visit("docs/SDR.md")], ["Guide: survey", "", () => visit("docs/SURVEY.md")], ["Guide: band watch", "", () => visit("docs/BAND-WATCH.md")], ["Guide: data log", "", () => visit("docs/DATA-LOG.md")], ["Guide: ghost test", "", () => visit("docs/GHOST-TEST.md")], ["Guide: noise finder", "", () => visit("docs/NOISE-FINDER.md")], ["Guide: filter check", "", () => visit("docs/FILTER-CHECK.md")], ["Guide: transmitter check", "", () => visit("docs/TRANSMITTER-CHECK.md")], ["Guide: saved settings", "", () => visit("docs/SAVED-SETTINGS.md")], ["Guide: front panel", "", () => visit("docs/FRONT-PANEL.md")], ["Guide: screenshots", "", () => visit("docs/SCREENSHOT.md")], ["Guide: calibration", "", () => visit("docs/CALIBRATION.md")], ["Guide: factory tests", "", () => visit("docs/FACTORY-TESTS.md")], ["Guide: health record", "", () => visit("docs/HEALTH.md")], ["Guide: apps", "", () => visit("docs/APPS.md")], ["Guide: Turbo", "", () => visit("docs/TURBO.md")], ["Guide: backups", "", () => visit("docs/BACKUPS.md")], ["Guide: input protection", "", () => visit("docs/INPUT-PROTECTION.md")], 0,
    ["About EasyATE", "", () => { $("aboutver").textContent = "Version " + (S.version || "?"); $("aboutdlg").showModal(); }],
  ],
};
const inMenu = m => typeof m === "function" ? m() : m;
const KEYS = {};
for (const i of Object.values(MENUS).flatMap(inMenu)) if (i && i[1]) KEYS[i[1].toLowerCase()] ??= i[2];
const field = id => () => $(id).focus();
// a moment of the past, and not a survey, a comparison or a filter: these have no time
const wasThen = () => past && !picture();
Object.assign(KEYS, { " ": () => wasThen() ? play() : toggleRun(), escape: () => (past || topAt != null) && backToLive(), "-": KEYS["−"], "=": KEYS["+"], c: field("center"), s: field("span"), r: field("ref"), b: field("rbw"),
  arrowleft: () => move(-1), arrowright: () => move(1), arrowup: () => wasThen() ? stepLine(1) : stepSetting("ref", 1), arrowdown: () => wasThen() ? stepLine(-1) : stepSetting("ref", -1) });

function help() {
  const more = [["Type a center frequency", "C"], ["Type a span", "S"], ["Type a reference level", "R"], ["Type an RBW", "B"], ["Move left, right", "← →"], ["Reference level", "↑ ↓"],
    ["Zoom", "Wheel"], ["Reference level", "Wheel on the scale"], ["Move", "Drag"], ["Zoom into a range", "Shift + drag"], ["Set or move the marker", "Click"], ["Add a marker", "Shift + click"], ["Band names: who's there, go there", "Point, click"], ["Larger or smaller text", "Ctrl + or −"],
    ["Waterfall: show that moment", "Click"], ["Waterfall: scroll back", "Wheel, drag"], ["Data log: show that moment", "Click"], ["Data log: zoom, move", "Wheel, drag"], ["Data log: zoom into a part", "Shift + drag"], ["Data log: all of it", "Double-click"], ["In the past: play or pause", "Space"], ["In the past: a sweep newer or older", "↑ ↓"], ["Back to the live picture", "Esc"],
    ["Front panel: type a number", "0–9 . −"], ["Front panel: GHz, MHz, kHz, Hz", "G M K H"], ["Front panel: knob, step keys", "← →  ↑ ↓"], ["Front panel: a channel of RECALL or SAVE", "0–9  Enter"]];
  const keys = Object.values(MENUS).flatMap(inMenu).filter(i => i && i[1]).map(i => [i[0].replace("…", ""), i[1]]);
  $("helpcard").replaceChildren(...[...keys, ...more].map(([t, key]) => { const d = el("div"); d.append(el("span", "", t), el("b", "", key)); return d; }));
  $("helpdlg").showModal();
}

let dropped = null;   // the button whose menu is open
function drop(btn, box) {
  closeMenu(); box.hidden = false; dropped = btn; btn.classList.add("on");
  const r = btn.getBoundingClientRect(); box.style.top = r.bottom + 1 + "px"; box.style.left = clamp(r.left, 0, innerWidth - box.offsetWidth - 4) + "px";
}
function closeMenu() { $("menu").hidden = $("guardpop").hidden = true; dropped?.classList.remove("on"); dropped = null; }
function openMenu(btn, focus) {
  $("menu").replaceChildren(...inMenu(MENUS[btn.textContent]).map(i => {
    if (!i) return el("hr");
    const [text, key, run, on, off] = i, b = el("button"); b.append(el("span", "", text), el("kbd", "", key)); b.disabled = !!off;
    b.setAttribute("role", on ? "menuitemcheckbox" : "menuitem"); if (on) b.setAttribute("aria-checked", !!on());
    b.onclick = () => { closeMenu(); run(); }; return b;
  }));
  drop(btn, $("menu")); if (focus) $("menu").querySelector("button:not(:disabled)").focus();
}
// what's in this one can change on another page
async function openSavedMenu(btn, focus) {
  const was = JSON.stringify(saved); openMenu(btn, focus); await readSaved(); if (dropped === btn && JSON.stringify(saved) !== was) openMenu(btn, focus);
}
$("menus").append(...Object.keys(MENUS).map(name => {
  const b = el("button", "", name); b.setAttribute("role", "menuitem"); b.setAttribute("aria-haspopup", "true");
  const show = MENUS[name] === savedMenu ? openSavedMenu : openMenu;
  b.onclick = e => dropped === b ? closeMenu() : show(b, !e.detail);   // detail is 0 when it was opened with the keyboard
  b.onpointerenter = () => { if (dropped && dropped !== b && dropped.parentNode === b.parentNode) show(b); }; return b;
}));
$("prot").onclick = () => dropped === $("prot") ? closeMenu() : drop($("prot"), $("guardpop"));
$("guardpop").addEventListener("click", e => { if (e.target.closest("button")) closeMenu(); });

function menuKey(e) {
  const items = [...$("menu").querySelectorAll("button:not(:disabled)")], at = items.indexOf(document.activeElement), tops = [...$("menus").children], by = { ArrowDown: 1, ArrowUp: -1 }[e.key], side = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
  if (e.key === "Escape") { const b = dropped; closeMenu(); b.focus(); }
  else if (by && !$("menu").hidden) items[(at + by + items.length + (at < 0 && by < 0 ? 1 : 0)) % items.length].focus();
  else if (side && tops.includes(dropped)) tops[(tops.indexOf(dropped) + side + tops.length) % tops.length].click();
  else return;
  e.preventDefault();
}
function onKey(e) {
  if (dropped) return menuKey(e); if (NAMED.held && !["Tab", "Shift", "Enter", " "].includes(e.key)) { leaveBands(); if (e.key === "Escape") return; }
  const t = e.target, press = t.closest?.("button, a, summary, input[type=checkbox]") && (e.key === " " || e.key === "Enter");
  if (e.ctrlKey || e.altKey || e.metaKey || press || t.closest?.("input:not([type=checkbox]), select, textarea") || (t.ownerDocument ?? t).querySelector("dialog[open]")) return;
  if (frontKeyboard(e)) return e.preventDefault();
  const run = KEYS[e.key.toLowerCase()]; if (run) { e.preventDefault(); run(); }
}
// for every window that holds a part of the page
function listen(doc) {
  doc.addEventListener("keydown", onKey);
  // a click on a button leaves the keyboard alone, so that Space and Enter keep their meaning
  doc.addEventListener("mousedown", e => { if (e.target.closest("button") && !e.target.closest("dialog, #menu")) { e.preventDefault(); if (doc.activeElement?.matches("input, select")) doc.activeElement.blur(); } });
  let mouse = false;
  doc.addEventListener("pointerdown", () => { mouse = true; }, true); doc.addEventListener("keydown", () => { mouse = false; }, true);
  doc.addEventListener("change", e => { if (mouse && e.target.matches("select, input[type=checkbox]")) e.target.blur(); });
  doc.addEventListener("pointerdown", e => { if (dropped && !e.target.closest("#menu, #guardpop, #menus, #prot")) closeMenu(); if (NAMED.held && !e.target.closest("main")) leaveBands(); });
}
listen(document);
document.querySelectorAll("[data-dismiss]").forEach(b => b.onclick = () => b.closest("dialog").close());

// ---------- start ----------
if (localStorage.getItem("easyate_front")) showFront(true);
if (localStorage.getItem("easyate_term")) setTerm(true);
if (localStorage.getItem("easyate_fallopen")) showFall(true);
followBackup(); followSurvey(); followCheck();
refreshSettings().then(() => {
  readHealth();
  // analyzer left in single-sweep mode: start paused rather than re-reading a frozen trace
  setRunning(S.trigger !== "single"); if (!running) grab().catch(() => {});
  loop();
});
