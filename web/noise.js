// The noise finder: which gadget makes radio noise? It compares the spectrum with the gadget on and off, see src/noise.rs. The
// mains test tells whether noise comes from something that runs on mains power, see src/mains.rs.
const NF = { tests: [], mains: null, test: null, name: "", range: "all", part: 0, view: "", watch: null };

const nameOfTest = t => t.name || "Gadget " + t.id;
const spot = (lo, hi, by) => hi - lo > 2.5 * by ? `${mega(lo)}–${mega(hi)} MHz` : fmtF(tidy((lo + hi) / 2, by / 2));
// what it's in the way of: the bands in a range, the first few of them
function bandsIn(lo, hi) {
  const names = [...new Set(ALLOC.filter(a => a[1] * 1e6 > lo && a[0] * 1e6 < hi).map(a => a[2]))];
  return names.slice(0, 3).join(", ") + (names.length > 3 ? " and more" : "");
}
// what's from the gadget, as far as that's known
const gains = t => t.changes.filter(c => c.by > 0 && c.back !== false);
const howMuch = l => `up to ${Math.max(...l.map(c => c.by)).toFixed(0)} dB in ${l.length === 1 ? "one range" : l.length + " ranges"}`;
const summary = t => t.have < 2 ? "only measured with it on" : gains(t).length ? howMuch(gains(t)) : "no noise found";
const noiseShown = () => !!past?.pair?.test && past.pair.test === NF.test?.id;
const partName = p => p.stop > 1e9 ? `${+(p.start / 1e9).toFixed(2)}–${+(p.stop / 1e9).toFixed(2)} GHz` : `${mega(p.start)}–${mega(p.stop)} MHz`;

// ---------- measuring ----------
async function openNoise() { try { await readNoise(); } catch (e) { log(e.message, true); } renderNoise(); followCheck(); }
async function readNoise() { const j = await api("/api/noise"); NF.tests = j.tests; NF.mains = j.mains; }
// `state`: 0 with the gadget on, 1 with it off, 2 with it on again
function measureGadget(state) {
  const { start, stop } = range();
  return startCheck(state ? { do: "noise", state, id: NF.test.id } : { do: "noise", state, name: NF.name, ...(NF.range === "view" ? { start, stop } : {}) });
}
async function noiseDone(j) {
  await readNoise();
  if (j.what !== "mains") await openTest(j.id); else if (j.state === "done") NF.view = "mains";
}
async function openTest(id) {
  NF.view = ""; NF.test = NF.tests.some(t => t.id === id) ? await api("/api/noise?id=" + id) : null;
  if (NF.test?.have > 1) { const most = Math.max(...NF.test.changes.map(c => Math.abs(c.by))); showNoise(NF.test.changes.find(c => Math.abs(c.by) === most)?.part ?? Math.min(1, NF.test.parts.length - 1)); }
  renderNoise();
}
function showNoise(n) {
  const t = NF.test, p = t.parts[n], by = (p.stop - p.start) / (p.on.length - 1); NF.part = n;
  showPair({ ...p, test: t.id, title: "Noise finder: " + nameOfTest(t), at: t.at, one: p.on, two: p.off, names: ["on", "off"], changes: t.changes.filter(c => c.part === n).map(c => ({ lo: c.lo - by / 2, hi: c.hi + by / 2, now: c.by > 0 })) });
}
function nextGadget() { if (noiseShown()) leavePast(); Object.assign(NF, { test: null, name: "", view: "" }); renderNoise(); }
async function changeTest(ask) { try { await api("/api/check", ask); await readNoise(); } catch (e) { log(e.message, true); } }
async function renameTest(t, name) { t.name = name.trim(); await changeTest({ do: "rename", id: t.id, name }); if (noiseShown()) { past.pair.title = "Noise finder: " + nameOfTest(t); showWhen(); } }
async function forgetTest(t) { await changeTest({ do: "forget", id: t.id }); nextGadget(); }

// ---------- the side panel ----------
const inNoise = (...parts) => $("nfcard").replaceChildren(...parts);
function renderNoise() {
  if (!panelOpen("nf")) return;
  const j = CK.job, t = NF.test;
  if (j.state === "running") {
    const what = j.what === "mains" ? "Looking for noise that goes up and down with the mains…" : j.what === "noise" ? `Measuring with the gadget ${["on", "off", "on again"][j.step]}. Leave everything else as it is, the antenna too.` : "Another measurement is running…";
    inNoise(progressBox(what)); return showCheck();
  }
  if (NF.watch) return renderWatch();
  if (NF.view === "mains" && NF.mains) return renderMains(NF.mains);
  if (t) renderTest(t); else renderFirst();
}
function renderFirst() {
  const box = htmlOf(`<p>Chargers, LED lamps, screens and other electronics make radio noise that covers weak signals. This finds out which ones do: it measures with a gadget on and off, and shows the difference.</p>
    <div class="box do"><b class="lbl">1. Switch a gadget on</b>It should be in the same room as the antenna.
      <div class="row"><label for="nf-name">Gadget</label><input id="nf-name" placeholder="Its name, for example desk lamp"></div>
      <div class="row"><label for="nf-range">Range</label><select id="nf-range"><option value="all">Everything, 0 to ${maxHz() / 1e9} GHz</option><option value="view">What the plot shows now</option></select></div>
      <p class="hint">Takes about 20 seconds. Then you switch it off, and it measures again.</p><div class="btns"><button id="nf-go" class="primary">Measure with it on</button></div></div>
    <div class="box see"><b class="lbl">Don't know where to begin?</b>Much of the noise at home goes up and down with the mains. The analyzer can tell if yours does. Takes about 25 seconds.
      <div class="btns" style="margin-top:6px"><button id="nf-mains">Test for mains noise</button>${NF.mains ? `<button id="nf-last">Last result</button>` : ""}</div></div>
    <div id="nf-tested"><b class="lbl2">Tested so far</b><div class="files"></div><p class="hint">Kept until EasyATE is closed.</p></div>`);
  box.querySelector(".files").append(...NF.tests.map(t => { const b = el("button", "sv"); b.append(el("b", "", nameOfTest(t)), el("span", "", summary(t))); b.onclick = () => openTest(t.id).catch(e => log(e.message, true)); return b; }));
  inNoise(box, troubleBox("noise", "mains")); $("nf-tested").hidden = !NF.tests.length;
  const name = $("nf-name"), which = $("nf-range"); name.value = NF.name; which.value = NF.range;
  name.oninput = () => { NF.name = name.value; }; which.onchange = () => { NF.range = which.value; };
  $("nf-go").onclick = () => measureGadget(0); $("nf-mains").onclick = () => startCheck({ do: "mains" });
  if ($("nf-last")) $("nf-last").onclick = () => { NF.view = "mains"; renderNoise(); };
}
function stepBox(title, text, button, state) {
  const d = el("div", "box do"), b = el("button", "primary", button), row = el("div", "btns"); d.append(el("b", "lbl", title), text, row); row.append(b); b.onclick = () => measureGadget(state); return d;
}
// one line for every range. Some gadgets make so many of them that the strongest ones have to do
const FEW = 12;
function noiseRows(t, list, all) {
  const few = all ? list : [...list].sort((a, b) => Math.abs(b.by) - Math.abs(a.by)).slice(0, FEW), rows = list.filter(c => few.includes(c)).map(c => {
    const p = t.parts[c.part], by = (p.stop - p.start) / (p.on.length - 1), b = el("button", "sig nf"), bands = bandsIn(c.lo, c.hi);
    b.append(el("b", "", spot(c.lo, c.hi, by)), el("span", "", bands), el("i", "", plus(c.by.toFixed(0)) + " dB"), el("em", c.back ? "" : "gone", c.back == null ? "" : c.back ? "✓ came back" : "didn't"));
    b.title = "Show it" + (bands ? ": " + bands : ""); b.onclick = () => { showNoise(c.part); lookAround(c.lo, c.hi); renderNoise(); }; return b;
  });
  if (few.length < list.length) { const b = el("button", "", `Show all ${list.length}`); b.onclick = () => { rows.forEach(r => r.remove()); b.replaceWith(...noiseRows(t, list, true)); }; rows.push(b); }
  return rows;
}
function renderTest(t) {
  const head = htmlOf(`<div class="btns"><button id="nf-next">${t.have > 1 ? "← Another gadget" : "← Start over"}</button><button id="nf-forget" title="Take it off the list">Forget this one</button></div><div class="row"><label for="nf-is">Gadget</label><input id="nf-is"></div>`), is = head.querySelector("#nf-is");
  is.value = t.name; is.placeholder = nameOfTest(t); is.onchange = () => renameTest(t, is.value); is.onkeydown = e => { if (e.key === "Enter") is.blur(); };
  inNoise(head, troubleBox("noise", "mains")); $("nf-next").onclick = nextGadget; $("nf-forget").onclick = () => forgetTest(t); $("nf-forget").hidden = t.have < 2; const box = $("nfcard");
  if (t.have < 2) return box.append(el("div", "box good", "✓ Measured with it on."), stepBox("2. Switch it off", "Best pull its plug, because many gadgets make noise in standby as well. Move nothing else.", "Measure with it off", 1));
  const more = t.changes.filter(c => c.by > 0), less = t.changes.filter(c => c.by < 0), from = gains(t), sure = t.have > 2;
  const [cls, text] = !more.length ? ["pass", "No difference: the antenna picks up no noise from it."] : !sure ? ["fail", `More noise with it on: ${howMuch(more)}.`] : from.length ? ["fail", `It makes noise: ${howMuch(from)}.`] : ["pass", "It didn't come back, so it was something else."];
  box.append(el("p", "verdict " + cls, text));
  if (more.length && !sure) box.append(stepBox("3. To be sure, switch it on again", "Radios come and go by themselves. What's from the gadget comes back with it.", "Measure once more", 2));
  if (!more.length) box.append(el("p", "hint", "If you expected some, bring the antenna closer and test it again."));
  // the plot
  const shown = noiseShown(), tabs = el("div", "btns"), keys = pairKeys(["on", "off"]), here = el("button", "", "Look here live"); here.title = "Set the analyzer to what the plot shows"; here.onclick = lookLive;
  tabs.append(...t.parts.map((p, n) => { const b = el("button", shown && NF.part === n ? "on" : "", partName(p)); b.onclick = () => { showNoise(n); renderNoise(); }; return b; }));
  if (shown) keys.append(here); box.append(el("b", "lbl2", shown ? "In the plot" : "Show it in the plot"), tabs, keys);
  if (more.length) box.append(el("b", "lbl2", "More noise with it on"), ...noiseRows(t, more), el("p", "hint", "As a rule of thumb, 6 dB more noise halves the distance from which a radio can be heard."));
  if (less.length) box.append(el("b", "lbl2", "More with it off"), ...noiseRows(t, less), el("p", "hint", "Something else came on meanwhile, such as a radio."));
  if (sure && from.length) { const tip = el("div", "box see"); tip.append(el("b", "lbl", "What helps"), "Move it away from the antenna, clip a ferrite core onto its cable, or replace it. Then test it again to see what that brought."); box.append(tip); }
}

// ---------- mains noise ----------
function renderMains(m) {
  const on = m.spots.filter(s => s.pulses), top = on.reduce((a, b) => !a || b.level + b.swing > a.level + a.swing ? b : a, null);
  const box = htmlOf(`<div class="btns"><button id="nf-back">← Noise finder</button><button id="nf-again">Test again</button></div>`); inNoise(box, troubleBox("noise", "mains"));
  $("nf-back").onclick = () => { NF.view = ""; renderNoise(); }; $("nf-again").onclick = () => startCheck({ do: "mains" });
  const card = $("nfcard"), where = on.length > 1 ? `${mega(on[0].f)}–${mega(on.at(-1).f)} MHz` : fmtF(tidy(top?.f ?? 0, 1e5));
  card.append(el("p", "verdict " + (top ? "fail" : "pass"), top ? `Yes, there's mains noise at ${where}.` : "No mains noise."), el("p", "", top ? `The noise there goes up and down in step with the ${m.hz} Hz of the mains. So something that runs on mains power makes it: here, at a neighbor's, or on a power line.` : "The noise doesn't go up and down with the mains, at any of these frequencies."));
  if (top) {
    const go = el("button", "primary", "Watch it live"); go.onclick = () => watchPulses(top.f);
    const how = htmlOf(`<b class="lbl">How to find it</b><ol><li>Watch it live, and unplug one thing after the other. When it's the right one, the humps shrink. The analyzer's own screen shows them too, so you can switch this one off as well.</li><li>Nothing helps? Switch off the breakers one by one, but not the one for the analyzer and this computer.</li><li>Still there? Then it comes from outside. A battery radio, set to AM, buzzes loudest near the source.</li></ol><div class="btns"></div>`);
    how.className = "box do"; how.querySelector(".btns").append(go); card.append(el("b", "lbl2", `Two cycles of the mains at ${fmtF(tidy(top.f, 1e5))}`), pulseShape(top.shape), how);
  }
  const list = el("div", "bands sv-bands pulse"); list.append(...m.spots.map(s => {
    const b = el("button", s.pulses ? "" : "still"), bar = el("i"), part = el("u"); part.style.width = clamp(10 * s.swing, 2, 100) + "%"; bar.append(part);
    b.append(el("b", "", fmtF(tidy(s.f, 1e5))), el("span", "", fmtL(s.level, "dBm", 0)), bar, el("em", "", s.swing.toFixed(1) + " dB")); b.title = "Watch it live"; b.onclick = () => watchPulses(s.f); return b;
  }));
  card.append(el("b", "lbl2", "How much it goes up and down, between the signals"), list, el("p", "hint", `A yellow bar means it's in step with the mains. Even the analyzer's own noise changes by half a dB. Click one to watch it live. Tested at ${hms(m.at).slice(0, 5)}.`));
}
// how the level changes during a cycle, drawn twice, because it never ends
function pulseShape(shape) {
  const v = [...shape, ...shape, shape[0]], lo = Math.min(...v), hi = Math.max(...v), at = v.map((y, i) => `${(i / (v.length - 1) * 300).toFixed(1)},${(52 - (y - lo) / Math.max(1, hi - lo) * 44).toFixed(1)}`).join(" ");
  const d = htmlOf(`<svg viewBox="0 0 300 60" preserveAspectRatio="none" role="img" aria-label="Level over two cycles of the mains, ${(hi - lo).toFixed(1)} dB from the lowest to the highest"><path d="M150 0v60" stroke="${GRID}" vector-effect="non-scaling-stroke"/><polyline points="${at}" fill="none" stroke="${LIVE}" stroke-width="1.5" vector-effect="non-scaling-stroke"/></svg>`);
  d.className = "pulses"; return d;
}
// The noise at one frequency, live. Each sweep begins at the same moment of the mains cycle, so the humps stand still.
async function watchPulses(f) {
  if (atWork()) return;
  const r = await goView({ start: f - 5e5, stop: f + 5e5, rbw: 1e5, ref: -20, pulse: true, save: true }); if (!r) return;
  NF.watch = { f, levels: [], first: null, seen: false }; renderNoise();
}
async function stopWatch() { if (!NF.watch) return; NF.watch = null; await setup("put_back"); renderNoise(); }
function renderWatch() {
  const box = htmlOf(`<h3 id="nf-at">${fmtF(tidy(NF.watch.f, 1e5))}, in step with the mains</h3><p>The plot shows the noise during ${NF.mains?.hz === 50 ? "two and a half" : "three"} cycles of the mains. Unplug one thing after the other. When it's the right one, the humps shrink and the level falls.</p>
    <div class="box see"><b class="lbl">Noise now</b><div class="nowlevel"><b id="nf-now">…</b><span id="nf-by"></span></div><div class="meter"><div id="nf-bar"></div></div></div>
    <div class="btns"><button id="nf-stop" class="primary">Stop watching</button><button id="nf-zero" title="Compare with the level it has now">Compare from here</button></div><p class="hint">Your settings come back when you stop.</p>`);
  inNoise(box); $("nf-stop").onclick = stopWatch; $("nf-zero").onclick = () => { NF.watch.first = null; NF.watch.levels = []; };
}
// after every new trace
function showWatch() {
  const w = NF.watch, now = $("nf-now"); if (!w || !now || past) return;
  // someone has set a span with the analyzer's keys, so that's what they want to see now
  if (!isZero()) { if (w.seen) { NF.watch = null; act("put_back", { keep: true }); renderNoise(); } return; }
  w.seen = true; if (!T.fresh) return;
  if (w.f !== T.start) { Object.assign(w, { f: T.start, levels: [], first: null }); $("nf-at").textContent = fmtF(tidy(w.f, 1e5)) + ", in step with the mains"; }
  w.levels = [...w.levels.slice(-7), T.levels.reduce((a, b) => a + b) / T.levels.length]; if (w.levels.length < 4) return;
  const level = w.levels.reduce((a, b) => a + b) / w.levels.length; w.first ??= level; const by = level - w.first;
  now.textContent = fmtL(level, "dBm", 0); $("nf-bar").style.width = clamp((level + 90) / 50 * 100, 1, 100) + "%";
  $("nf-by").textContent = Math.abs(by) < 1 ? "as at the start" : `${Math.abs(by).toFixed(0)} dB ${by < 0 ? "less" : "more"} than at the start`; $("nf-by").className = by <= -3 ? "less" : "";
}
