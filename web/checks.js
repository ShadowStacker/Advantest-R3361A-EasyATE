// Short measurements that the program makes by itself: the ghost test (here, and in src/ghosts.rs), the noise finder with the mains test
// (noise.js), the filter check (filter.js), the transmitter check (transmitter.js), and the factory's own tests (factory.js). The plot shows
// what most of them bring like a moment of the past, see waterfall.js: `past.pair` has two traces of the same range, {title, at, start, stop, rbw, vbw, sweep, ref, att, one, two, names, tags, changes, marks, limit}, or only one.
// A picture of the analyzer's screen (screenshot.js) keeps it busy in the same way, and is followed from here as well.
const CK = { job: { state: "idle" }, following: false, trouble: "", about: "", ghosts: null };
const CHECK_RUNS = "Wait until the measurement is done or stop it first.";
// Whether the program is measuring by itself. It says so when someone wants something else meanwhile. Some things don't disturb a band watch or a data log
const HARMLESS = ["guard", "guard_ack", "local", "auto_local", "watch_again"];
const atWork = action => surveying() || CK.job.state === "running" && (log(CK.job.what === "screen" ? "Wait until the analyzer has sent its screen." : CHECK_RUNS, true), true) || tied() && !HARMLESS.includes(action) && (log(watching() ? WATCH_RUNS : LOG_RUNS, true), true);
// what's in the plot instead of the live picture, if that isn't a moment of the past: it has no time to move in
const picture = () => past?.survey || past?.pair || past?.filter;
const scalePicture = change => { if (past.survey) return scaleSurvey(change); if (past.filter) return scaleFilter(change); Object.assign(S, change); Object.assign(T, change); fill(); draw(); };

// ---------- doing one ----------
async function startCheck(ask) {
  if (atWork()) return; CK.trouble = ""; CK.about = ask.do;
  try { if (S.explore?.listening && ask.do !== "screen") await stopListen(); CK.job = await api("/api/check", ask); } catch (e) { CK.trouble = e.message; log(e.message, true); return renderCheck(); }
  log(""); renderCheck(); followCheck();
}
const stopCheck = () => api("/api/check", { do: "stop" }).catch(e => log(e.message, true));
// Ask how it's getting on until it's done. Another page may have started it, or this one before it was loaded again.
async function followCheck() {
  if (CK.following) return; CK.following = true;
  try {
    do {
      const was = CK.job; let j; try { j = await api("/api/check"); } catch (e) { await rest(2000); continue; }
      if (CK.job !== was) continue;   // one was started meanwhile, and that answer is from before
      CK.job = j;
      if (j.state === "running") { if (was.state !== "running") renderCheck(); showCheck(); await rest(200); } else if (was.state === "running") await checkDone(j);
    } while (CK.job.state === "running");
  } finally { CK.following = false; }
}
async function checkDone(j) {
  if (!nowS().model) await refreshSettings();   // a page that was loaded meanwhile knows nothing yet
  CK.about = j.what; if (j.state === "error") { CK.trouble = sentence(j.trouble); log(CK.trouble, true); } else if (j.state === "stopped") log("Stopped.");
  try {
    if (j.what === "watch") { if (j.state === "done") await watchBegun(); } else if (j.what === "ghosts") { if (j.state === "done") { CK.ghosts = await api("/api/ghosts"); showGhosts(); } } else if (j.what === "cable" || j.what === "filter") await filterDone(j); else if (["transmitter", "series", "talk"].includes(j.what)) await transmitterDone(j); else if (j.what === "factory") await factoryDone(j); else if (j.what !== "screen") await noiseDone(j);
  } catch (e) { log(e.message, true); }
  renderCheck();
}
const renderCheck = () => { renderGhosts(); renderNoise(); renderFilters(); renderTx(); renderBandWatch(); renderLogs(); renderShot(); renderFactory(); };
// what went wrong, in the panel that it's about
const troubleBox = (...of) => { const d = el("div", "box warn", CK.trouble.replace(/\w$/, "$&.")); d.hidden = !CK.trouble || !of.includes(CK.about); return d; };
function progressBox(what) {
  const box = htmlOf(`<div class="meter"><div id="ck-bar"></div></div><p id="ck-state"></p><div class="btns"><button id="ck-stop">Stop</button></div>`);
  const screen = CK.job.what === "screen"; box.querySelector("#ck-stop").hidden = screen;   // it sends all of it, no matter what
  box.prepend(el("p", "", screen ? "The analyzer is sending its screen…" : what)); box.querySelector("#ck-stop").onclick = e => { e.target.disabled = true; stopCheck(); }; return box;
}
function showCheck() {
  showShot();
  const j = CK.job, bar = $("ck-bar"); if (!bar) return;
  bar.style.width = 100 * j.share + "%"; $("ck-state").textContent = j.share === 1 ? "Putting your settings back…" : j.left == null ? "Getting ready…" : `About ${j.left > 90 ? Math.round(j.left / 60) + " min" : Math.max(1, j.left) + " s"} left`; showSaying(j); showTesting(j);
}

// ---------- showing two traces ----------
function showPair(pair, view = null) {
  if (!past?.pair) { leavePast(); holdLive(); } if (pair.marks) { past.own ??= { marks, cur }; marks = pair.marks; cur = 0; }
  const { ref, dbdiv = 10, ndiv = 8, unit = "dBm", detector = "posi" } = pair, scale = { ref, dbdiv, ndiv, unit }; past.pair = pair; past.at = pair.at;
  T = { start: pair.start, stop: pair.stop, levels: pair.one, ...scale, fresh: true, at: performance.now() }; S = thenS({ ...pair, ...scale, detector });
  wish = view && { start: Math.max(pair.start, view.start), stop: Math.min(pair.stop, view.stop) };
  fill(); showMarks(); showWhen(); draw();
}
// zoom in on something in it, with at least 30 points of the trace
function lookAround(lo, hi) { const more = Math.max(15 * (T.stop - T.start) / last(), .7 * (hi - lo)); goTo(lo - more, hi + more); log(""); }
function savePairCsv() {
  const p = past.pair, rows = [`# ${nowS().model}  ${p.title}, ${new Date(p.at).toLocaleString()}  RBW ${p.rbw} VBW ${p.vbw}${p.sweep ? ` sweep ${p.sweep}` : ""} ref ${p.ref} ${T.unit} detector ${S.detector}`, ["freq_hz", ...p.names.map(n => n.replace(/\W+/g, "_") + "_" + T.unit.toLowerCase().replace(/\W+/g, "_"))].join()];
  p.one.forEach((v, i) => rows.push([Math.round(freqAt(i)), v.toFixed(2), ...p.two ? [isNaN(p.two[i]) ? "" : p.two[i].toFixed(2)] : []].join()));
  download(new Blob([rows.join("\n") + "\n"], { type: "text/csv" }), "csv");
}
const pairNote = () => { const [a, b] = past.pair.names; return b ? `   yellow: ${a}   blue: ${b}` : "   " + a; };
const pairKeys = names => { const p = el("p", "hint keyline"); p.append(el("i", "key now"), names[0], el("i", "key hold"), names[1]); return p; };

// ---------- ghost test ----------
// how they're called in the plot, their color there, and what the list says about them
const KINDS = {
  ghost: ["ghost", "#ff7272", "Ghosts", "They get weaker when the analyzer gets less, so nobody sends them: something strong overloads the analyzer, and it makes them up."],
  own: ["own", DIM, "Made by the analyzer", "They get stronger with more attenuation, like the analyzer's own noise. They don't come in through INPUT."],
  unclear: ["?", DIM, "Not clear", "Their level changed by itself, or it's off the top of the screen. Test again, or raise the reference level."],
  real: ["✓", "#5ccb97", "Real", "Their level stayed the same, so they come in through INPUT."],
  weak: ["?", DIM, "Too weak to tell", "With more attenuation, noise covers them. Click one to test it again from closer up, where there's less noise."],
};
const ghostAt = s => tidy(s.f, (CK.ghosts.stop - CK.ghosts.start) / 1400), ghostsShown = () => !!past?.pair?.signals;
async function openGhosts() {
  if (!CK.ghosts) try { const g = await api("/api/ghosts"); if (g.signals) CK.ghosts = g; } catch (e) { log(e.message, true); }
  renderGhosts(); followCheck();
}
// It tests what the plot shows. If that isn't the live picture, the analyzer has to go there first. `again`: the same as the last time.
async function ghostTest(again) {
  await showPanel("gt"); if (atWork()) return;
  if (!again || !ghostsShown()) await goWherePlotIs();
  await startCheck({ do: "ghosts" });
}
async function goWherePlotIs() {
  if (!wish && (!past || ghostsShown())) return; if (past?.filter) return leavePast();   // that says nothing about the live picture
  const R = range(); clearTimeout(viewTimer); leavePast();
  if (R.start !== S.start || R.stop !== S.stop) { wish = R; await sendView(true); }
}
// around one signal: a tenth of the span has less noise in it, if the analyzer chooses the RBW
async function testCloser(f) {
  const g = CK.ghosts, half = Math.max((g.stop - g.start) / 20, 5e4); if (atWork()) return;
  clearMarks(); await set("rbw", "auto"); await act("view", { center: Math.max(f, half), span: 2 * half }); await startCheck({ do: "ghosts" });
}
function showGhosts() {
  const g = CK.ghosts, at = f => Math.round((f - g.start) / (g.stop - g.start) * (g.plain.length - 1));
  // above both lines
  const top = s => Math.max(...[g.plain, g.with].flatMap(l => l.slice(at(s.f - s.width / 2), at(s.f + s.width / 2) + 1)));
  const tags = g.signals.map(s => ({ f: s.f, level: top(s), text: `${+(ghostAt(s) / 1e6).toFixed(3)} ${KINDS[s.kind][0]}`, color: KINDS[s.kind][1] }));
  showPair({ ...g, title: "Ghost test", one: g.plain, two: g.with, names: [`${g.att} dB attenuation`, `${g.more} dB`], tags }); renderGhosts();
}
function ghostVerdict(g) {
  const n = kind => g.signals.filter(s => s.kind === kind).length, all = g.signals.length, real = n("real"), ghosts = n("ghost"), open = n("weak") + n("unclear");
  if (!all) return ["", "No signal stands out from the noise here."];
  if (ghosts) return ["fail", all === 1 ? "This signal is a ghost." : ghosts === all ? `All ${all} signals are ghosts.` : `${ghosts} of ${all} signals ${ghosts === 1 ? "is a ghost" : "are ghosts"}.`];
  if (open === all) return ["", all === 1 ? "This signal can't be told yet." : "These signals can't be told yet."];
  return ["pass", `No ghosts. ${real ? `${real} ${real === 1 ? "signal is" : "signals are"} real.` : "The analyzer itself makes what stands out here."}${open ? ` ${open} can't be told yet.` : ""}`];
}
function ghostRows(kind) {
  const [, , title, about] = KINDS[kind], list = CK.ghosts.signals.filter(s => s.kind === kind).sort((a, b) => a.f - b.f); if (!list.length) return [];
  const rows = list.map(s => {
    const b = el("button", "sig gt"), wide = s.width > 1.5e6 ? fmtF(+s.width.toPrecision(2)) + " wide" : "";
    b.append(el("b", "", fmtF(ghostAt(s))), el("span", "", [wide, nameOf(s.f, true)].filter(Boolean).join(" · ")), el("i", "", fmtL(s.level, "dBm", 0)), el("em", "", kind === "weak" ? "closer" : s.gone ? "gone" : plus(s.change.toFixed(1)) + " dB"));
    b.title = kind === "weak" ? "Zoom in on it and test again" : "Show it";
    b.onclick = () => { if (kind === "weak") return testCloser(s.f); if (!ghostsShown()) showGhosts(); lookAround(s.f - s.width / 2, s.f + s.width / 2); setMark({ f: s.f }); }; return b;
  });
  return [el("b", "lbl2", `${title} (${list.length})`), ...rows, el("p", "hint", about)];
}
function renderGhosts() {
  if (!panelOpen("gt")) return;
  const g = CK.ghosts, box = $("gtcard");
  if (CK.job.state === "running") return box.replaceChildren(progressBox(CK.job.what === "ghosts" ? "Measuring in turns, with and without 10 dB more attenuation…" : "Another measurement is running…")), showCheck();
  const shown = ghostsShown(), start = htmlOf(`<p>A strong signal can overload the analyzer. Then it shows signals that nobody sends: ghosts. This test measures again with 10 dB more attenuation. Real signals keep their level, and ghosts fall.</p>
    <div class="btns"><button id="gt-go" class="primary">${shown ? "Test again" : "Test the signals in the plot"}</button></div>`);
  start.querySelector("#gt-go").onclick = () => ghostTest(true);
  if (g) start.firstChild.remove(); else start.append(el("p", "hint", "Takes a few seconds. If a transmitter is connected, keep transmitting until it's done. Your settings stay as they are."));
  box.replaceChildren(start, troubleBox("ghosts")); if (!g) return;
  const [cls, text] = ghostVerdict(g), by = (g.stop - g.start) / 500, show = el("button", "", "Show the last test"); show.onclick = showGhosts; show.hidden = shown; start.querySelector(".btns").append(show);
  box.append(el("p", "verdict " + cls, text), shown ? pairKeys(past.pair.names) : el("p", "hint", `Tested at ${hms(g.at).slice(0, 5)}, from ${fmtF(tidy(g.start, by))} to ${fmtF(tidy(g.stop, by))}`));
  if (g.signals.some(s => s.kind === "ghost")) {
    const more = g.more < 50, tip = el("div", "box do"), b = el("button", "", `Use ${g.more} dB attenuation`); b.onclick = () => set("att", g.more);
    tip.append(el("b", "lbl", "What helps"), more ? "With more attenuation, ghosts disappear first. " : "The attenuator is at its end. Put another one, or a filter, in front of INPUT. ", "The strong signal that makes them can be outside the picture.");
    if (more) { const row = el("div", "btns"); row.append(b); tip.append(row); } box.append(tip);
  }
  for (const kind of ["ghost", "own", "unclear", "real", "weak"]) box.append(...ghostRows(kind));
  // at the bottom line, nobody knows how far below it the noise is
  const rise = g.noise[1] - g.noise[0]; if (g.noise[0] < g.ref - 77) return;
  box.append(el("b", "lbl2", "The noise"), el("p", "", rise >= 8 ? `It rose by ${rise.toFixed(0)} dB with the attenuation, so it's the analyzer's own.` : `It rose by only ${Math.max(0, rise).toFixed(0)} dB, so ${rise <= 5 ? "most" : "a part"} of it comes in through INPUT.`));
  if (rise <= 5) { const b = el("button", "", "Find out what makes it"); b.onclick = () => showPanel("nf"); box.append(b); }
}
$("ghostbtn").onclick = () => ghostTest();
