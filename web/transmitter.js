// The transmitter check: does a radio send what it should, and nothing else? See src/transmitter.rs, and limits.js for what's allowed.
// The plot shows the pictures of one like those of the ghost test, `past.pair`, and the whole file of the check is in `past.pair.tx`.
const TC = { list: [], folder: "", last: "", look: "all", mode: null, form: { kind: "", name: "", power: "", packets: false, usb: false, port: "", upto: "", only: false, freq: "", via: "", ext: "", rating: "", ready: "" }, curve: null, until: 0 };
try { Object.assign(TC.form, JSON.parse(localStorage.getItem("easyate_txform"))); } catch (e) { /* there's none yet */ }
const txOpen = () => past?.pair?.tx, inTxMode = () => !!nowS().guard?.tx;

// ---------- reading and showing one ----------
async function listTx() { const { list, folder, last } = await api("/api/transmitters"); Object.assign(TC, { list, folder, last }); }
async function readTx(name) { const r = await fetch("/transmitters/" + encodeURIComponent(name)); if (!r.ok) throw new Error("That one isn't there any more."); return { ...await r.json(), name }; }
async function openTx(name, look = "") { try { showTx(await readTx(name), look); log(""); } catch (e) { log(e.message, true); } }
const pictureOf = (v, look) => look === "talk" ? v.talk?.picture : v.result.pictures[look];
// what stands out in a picture, with a name for the plot, and one for the list of markers
function signsOf(v, look) {
  const { result: r, talk } = v, p = pictureOf(v, look), clear = t => Math.abs(t.f - r.f) > 3 * (p.stop - p.start) / (p.levels.length - 1), at = (f, text, note, id) => ({ f, text, note, id }), edges = (from, to) => [at(from, "", "Lower edge"), at(to, "", "Upper edge")], own = at(r.f, fmtF(roundTo(r.f, r.doubt / 3)), "The signal");
  if (look === "talk") return edges(talk.from, talk.to); if (look === "signal") return [own, ...r.narrow ? [] : edges(r.from, r.to)];
  return [own, ...look !== "close" ? r.multiples.filter(t => t.seen && !t.own).map(t => at(t.f, nth(t.n), nth(t.n) + " harmonic", "n" + t.n)) : [], ...r.others.map((t, i) => at(t.f, fmtF(roundTo(t.f, 1e5)), t.off ? "Not from the radio" : "Other signal", "o" + i)).filter(clear)];
}
const TINT = { pass: "#5ccb97", fail: "#ff7272" };
function showTx(v, look = TC.look, view = null) {
  if (!look) look = mainLook(v); const p = pictureOf(v, look) ?? pictureOf(v, look = "signal"), o = v.other && pictureOf(v.other, look), one = picturedLevels(v, p), by = (p.stop - p.start) / (one.length - 1), place = i => p.start + i * by;
  // the other one as far as it shows the same range
  const others = o && picturedLevels(v.other, o), two = o && one.map((_, i) => others[Math.round((place(i) - o.start) / (o.stop - o.start) * (others.length - 1))] ?? NaN);
  const top = Math.max(highestOf(v, p, one), o ? highestOf(v.other, o, others) : -Infinity), points = checkedOf(v), signs = signsOf(v, look).filter(s => s.f >= p.start && s.f <= p.stop);
  // with room for a name above the signal, and for the noise
  const ref = 10 * Math.ceil((top + 6) / 10), low = [...one].sort((a, b) => a - b)[one.length >> 3], ndiv = clamp(Math.ceil((ref - low + 5) / 10), 8, 12);
  const level = f => { const i = Math.round((f - p.start) / by); return Math.max(...one.slice(Math.max(0, i - 1), i + 2)); }; TC.look = look;
  showPair({ title: "Transmitter check: " + nameOfTx(v), at: v.at, start: p.start, stop: p.stop, rbw: p.rbw, vbw: p.rbw, sweep: null, ref, ndiv, att: v.result.att, one, two: two || null, names: [v, ...o ? [v.other] : []].map(nameOfTx),
    tags: signs.filter(s => s.text).map(s => ({ f: s.f, level: level(s.f), text: s.text, color: TINT[points.find(x => x.id === s.id)?.verdict] })), marks: signs.map(({ f, note }) => ({ f, note })), limit: f => limitAt(v, f), tx: v }, view);
  renderTx();
}
// the limit in the plot, with its number
function paintRule(c, g, xf, Y) {
  const { limit, tx } = past.pair, R = range(); let on = false, end = null; c.strokeStyle = DIM; c.lineWidth = 1.5; c.setLineDash([6, 4]); c.beginPath();
  for (let x = g.x; x <= g.x + g.w; x += 1) { const l = limit(R.start + (x - g.x) / g.w * (R.stop - R.start)); if (l == null) { on = false; continue; } if (on) c.lineTo(x, Y(l)); else c.moveTo(x, Y(l)); on = true; end = [x, l]; }
  c.stroke(); c.setLineDash([]); if (!end) return;
  c.fillStyle = DIM; c.font = "11px system-ui, sans-serif"; c.textAlign = "right"; c.textBaseline = "bottom"; c.fillText(`Limit ${fmtL(end[1], "dBm", 0)}`, end[0] - 6, Y(end[1]) - 3);
}
// one of the points in the plot: a multiple or another signal from close by, and the rest in the picture that tells the most
function showPoint(v, p) {
  if (p.id === "width" && v.talk) return showTx(v, "talk"); if (["f", "band", "width"].includes(p.id)) return showTx(v, "signal"); const { close, low } = v.result.pictures; if (p.id === "power") return showTx(v, ""); if (p.id === "rest") return showTx(v, low && p.f < low.stop ? "low" : "all");
  const near = p.id[0] === "o" && p.f > close.start && p.f < close.stop, from = low && p.f < low.stop ? "low" : "all"; showTx(v, near ? "close" : from, near || from === "low" ? null : { start: Math.max(0, p.f - 1e8), stop: Math.min(v.result.max, p.f + 1e8) });
  cur = Math.max(0, marks.findIndex(m => m.f === p.f)); showMarks(); draw();
}

// ---------- what someone tells about the radio ----------
const readPower = text => { const m = String(text).trim().replace("−", "-").replace(",", ".").match(/^(-?[\d.]+)\s*(dbm|mw|w|)$/i), n = m && parseFloat(m[1]); return !m ? NaN : m[2].toLowerCase() === "dbm" ? n : 10 * Math.log10(n * (m[2].toLowerCase() === "mw" ? 1 : 1000)); };
const keepForm = () => localStorage.setItem("easyate_txform", JSON.stringify(TC.form));
// how far away it has to be, so that INPUT gets no more than +5 dBm through the air
const awayFrom = (dbm, f) => Math.max(1, Math.ceil(299792458 / f / 4 / Math.PI * 10 ** ((dbm - 5) / 20)));
// A curve with as few points as it takes to be right within 0.1 dB. The file of the check keeps it
function thinned({ f, db }) {
  const keep = new Set([0, f.length - 1]), split = (a, b) => {
    let worst = 0, at = 0; for (let i = a + 1; i < b; i++) { const off = Math.abs(db[a] + (db[b] - db[a]) * (f[i] - f[a]) / (f[b] - f[a]) - db[i]); if (off > worst) { worst = off; at = i; } }
    if (worst > .1) { keep.add(at); split(a, at); split(at, b); }
  }; split(0, f.length - 1); const all = [...keep].sort((a, b) => a - b); return { f: all.map(i => f[i]), db: all.map(i => +db[i].toFixed(2)) };
}
// all of it as numbers, or what's missing. A node on USB tells its frequency by itself
function toldTx() {
  const F = TC.form, dbm = readPower(F.power), own = F.usb ? TS.node?.own : null, freq = own ? own.khz * 1e3 : F.freq.trim() && !F.usb ? parseNum(F.freq, "freq") : null, air = F.via === "air", loss = F.via.startsWith("f:") && TC.curve?.name === F.via.slice(2) ? TC.curve : null;
  if (!F.power.trim()) return { missing: "First type in the highest power that the radio can have, for example 5 W or 22 dBm." }; if (isNaN(dbm)) return { missing: `Can't read “${F.power}”. Try 5 W, 900 mW or 22 dBm.` };
  if (F.usb && nodeMissing()) return { missing: nodeMissing() };
  if (Number.isNaN(freq) || freq > maxHz()) return { missing: `Can't read “${F.freq}”. Try 906.875M.` }; if (air && !freq) return { missing: "Type in the frequency, too. How far away the radio has to be depends on that." };
  if (F.via.startsWith("f:") && !loss) return { missing: "Reading what the filter check has measured…" };
  // of a measured part, the frequency that it lets through best counts. The one that someone typed in could be wrong
  const ext = air ? 0 : loss ? -Math.max(...loss.db) : parseFloat(F.ext || 0);
  return { name: F.name.trim(), packets: F.packets || F.usb, tx_dbm: dbm, ext_db: +Math.max(0, ext).toFixed(2), rating_w: air ? null : (r => isNaN(r) ? 0 : 10 ** (r / 10 - 3))(readPower(F.rating)), freq, air, loss };
}
// what the analyzer was set up for. With anything else, it isn't ready
const planOf = told => JSON.stringify([told.tx_dbm, told.ext_db, told.rating_w, told.air, told.freq]), isReady = told => inTxMode() && !told.missing && TC.form.ready === planOf(told);
async function planForm() {
  const box = $("tc-plan"), go = $("tc-go"); if (!box) return; keepForm(); showLimit(); const told = toldTx(), plan = planOf(told);
  go.disabled = go.dataset.plan !== plan;   // Another name doesn't change the plan. If the button was off for a moment then, Tab would skip it
  if (told.missing) return showPlan(box, "", told.missing);
  if (told.air) { showPlan(box, "care", `Keep the radio at least ${awayFrom(told.tx_dbm, told.freq)} m away from the analyzer's antenna.`, ["Closer, it could be too strong for INPUT."], ""); go.disabled = false; return; }
  const ok = await planFor(box, told); if (ok != null && $("tc-plan") === box) { go.disabled = !ok; go.dataset.plan = ok ? plan : ""; }
}
async function readyTx() {
  const told = toldTx(); if (told.missing) return;
  try {
    leavePast(); await stopWatch();
    const p = await api("/api/action", { name: "tx_prepare", arg: { ...told.air ? { tx_dbm: 10, ext_db: 0, rating_w: 0 } : told, freq: null, go: true } });
    if (p.busy) return log(p.busy, true); if (!p.ok) return planForm();
    TC.form.ready = planOf(told); keepForm(); resetHold(); await refreshSettings(); if (!running) toggleRun();   // the guard watches the live trace
    log("The analyzer is ready."); renderTx();
  } catch (e) { log(e.message, true); }
}

// ---------- measuring ----------
const wholeTx = told => TC.form.usb && !TC.form.only && !told.air, startTx = () => { const told = toldTx(); if (!isReady(told)) return renderTx(); beganWith(""); startCheck({ do: "transmitter", notes: told, ...TC.form.usb ? { port: TS.node.port, up_to: upTo(), series: wholeTx(told) ? WHOLE : {} } : {} }); };
const tryTx = () => startCheck({ do: "transmitter", notes: { name: "Test signal", trial: true, tx_dbm: -20, ext_db: 0, freq: 30e6 } });
async function transmitterDone(j) {
  // something about the plan was wrong, so it has to be looked at again
  if (/protect the input/.test(j.trouble ?? "")) { TC.form.ready = ""; keepForm(); }
  await listTx(); if (j.state !== "done" && !keptSome()) return;
  // Someone may still hold the key, unless there was a last look without the radio. The line stays until the panel is drawn
  // again after that time. If it went by itself, everything below would move just when someone wants to click there
  TC.until = ["trial", "after", "node", "free"].includes(j.note) || j.state !== "done" ? 0 : Date.now() + 15000; const name = TC.last; await openTx(name, j.what === "talk" ? "talk" : "");
  if (j.note !== "trial") try { await savePdf(name); } catch (e) { log(e.message, true); }
}
// what to do now, and why
const SAY = {
  "": ["Getting ready…", "Don't send yet."],
  quiet: ["Don't send yet", "First a look at what's on the air without your radio."],
  press: ["Send now", "Hold the key, but don't talk. It takes about 20 seconds, and you'll read here when you can let go."],
  send: ["Let it send now", "Write a message, as long as your app allows. When it's out, the next one, and so on until this is done. In MeshCore's app, a tap on Advert sends one, too."],
  hold: ["Keep sending", "Don't talk. You'll read here when you can let go."],
  next: ["Got it. Go on like that", "One long message after the other, until this is done."],
  trial: ["Measuring the test signal…", "There's nothing for you to do."],
  again: ["The signal is gone. Send again", "Don't talk. You'll read here when you can let go."],
  release: ["You can let go now", "Then a last look without the radio, to tell what else is on the air."],
  after: ["A last look without the radio", "Don't send any more."],
  talk: ["Send, and talk", "Loudly and close to the microphone, or whistle. It takes about 20 seconds."],
  node: ["The node sends by itself", "There's nothing for you to do."],
  one: ["Now let it send one message", "As long as your app allows."],
  keep: ["Keep sending", "Don't talk. You'll read here when you can let go."],
  free: ["Got it. You can let go", "The next step comes when it's quiet."],
  long: ["Send for a minute", "Hold the key without talking, or let it send one long message after the other."],
};
function sayingParts() {
  const box = progressBox(""); box.firstChild.remove(); box.prepend(el("p", "say"), el("p", "")); box.id = "tc-now"; const set = el("button", "primary", "It's set"), curve = el("div"); set.id = "tc-set"; set.hidden = true; set.onclick = () => api("/api/check", { do: "go" }).catch(e => log(e.message, true)); curve.id = "tc-seen"; box.querySelector(".btns").prepend(set); box.append(curve); TS.seen = ""; return box;
}
function showSaying(j) {
  const box = $("tc-now"); if (!box) return; const [head, text] = sayOf(j), waits = j.note && (["set", "one"].includes(j.note) || !j.share && j.note !== "node"); showSeen(j);
  if (box.children[0].textContent !== head) box.children[0].textContent = head; box.children[1].textContent = text; box.classList.toggle("waits", ["press", "send", "again", "talk", "set", "one", "long"].includes(j.note));
  if (waits) $("ck-state").textContent = j.note === "quiet" ? "Listening…" : j.note === "set" && j.seen?.packets ? "Waiting for your click…" : "Waiting for the signal…"; else if (["send", "next"].includes(j.note) && j.share < 1) $("ck-state").textContent = `${Math.round(100 * j.share)}% done`;
}

// ---------- the side panel ----------
async function openChecked() {
  try { await Promise.all([listTx(), listFilters()]); await chooseVia(); } catch (e) { log(e.message, true); } renderTx(); followCheck();
}
// a measured attenuator tells how much gets lost at every frequency
async function chooseVia(via = TC.form.via) {
  TC.form.via = via; TC.curve = null; if (!via.startsWith("f:")) return;
  const name = via.slice(2); if (!FC.list.some(f => f.name === name)) { TC.form.via = ""; return; } const v = await readFilter(name); TC.curve = { name, ...thinned(v) };
}
function renderTx() {
  if (!panelOpen("tx")) return; const box = $("tccard"), j = CK.job, v = txOpen();
  if (j.state === "running") { box.replaceChildren(["transmitter", "series", "talk"].includes(j.what) ? sayingParts() : progressBox("Another measurement is running…")); return showCheck(); }
  box.replaceChildren(...v ? checkedParts(v) : beginParts()); if ($("tc-nodebox") && !TS.ports) findNodes(); else showNode(); planForm();
}
function txWiring(part, air, usb) {
  const what = usb ? "node" : "radio", label = air ? `The ${what}, some meters away from an antenna on INPUT` : `The ${what}, then ${part && part + ", then "}INPUT`, middle = air || !part ? "" : `<rect x="112" y="4" width="84" height="22" rx="3"/><text x="154" y="19">${part}</text>`;
  return `<svg class="wiring" viewBox="0 0 300 46" role="img" aria-label="${label}"><path d="M62 15H253"${air ? ' stroke-dasharray="1 9"' : ""}/><rect x="6" y="4" width="56" height="22" rx="3"/><text x="34" y="19">${what}</text>${middle}${plug(263, air ? "antenna" : "INPUT")}</svg>`;
}
function beginParts() {
  const told = toldTx(), ready = isReady(told), box = el("div");
  if (ready) box.append(...connectParts(told)); else box.append(...formParts());
  const list = el("div", "files"); list.append(...TC.list.map(checkedRow));
  const over = el("div", "over"), all = el("button", "", "Compare them"); over.append(el("b", "lbl2", "Checked so far"), ...TC.list.length > 1 ? [all] : []); all.title = "Next to each other on a page of their own, to print or as a PDF"; all.onclick = () => window.open("/report?compare=", "_blank");
  return [troubleBox("transmitter", "series", "talk"), box, ...TC.list.length ? [over, list] : [], ...inTxMode() && !ready ? [endBox(false, TC.form.usb)] : []];
}
function checkedRow(v) {
  const b = el("button", "sv part"), [cls, head] = verdictOf(v), p = v.notes.air || v.notes.trial ? "" : wattsOf(powerOf(v));
  b.append(el("b", "", nameOfTx(v)), el("span", cls === "fail" ? "bad" : cls === "pass" ? "ok" : "", cls === "fail" ? "failed" : cls === "pass" ? "passed" : ""), el("small", "", [fmtF(roundTo(v.result.f, 1e4)), p, dayAndTime(v.at)].filter(Boolean).join(" · ")));
  b.title = head; b.onclick = () => openTx(v.name); return b;
}
function formParts() {
  const F = TC.form, box = htmlOf(`<p>How strong is your radio's signal, is it where it should be, how wide is it, and what else does the radio send? For handhelds, LoRa nodes and SDRs, up to ${maxHz() / 1e9} GHz.</p>
    <div class="box do"><b class="lbl">1. What will you connect?</b>
      <div class="row"><label for="tc-kind">Radio</label><select id="tc-kind"><option value="">Choose, or type it in below</option></select></div>
      <div class="row"><label for="tc-power">Power</label><div class="two"><input id="tc-power" title="The highest power that it can have" placeholder="like 5 W"><select id="tc-sends" aria-label="How it sends"><option value="">while I hold its key</option><option value="1">in short packets</option><option value="usb">by itself, over USB</option></select></div></div><div id="tc-nodebox"></div>
      <div class="row"><label for="tc-freq">Frequency</label><input id="tc-freq" placeholder="if you know it, for example 146.52M"></div>
      <div class="row"><label for="tc-via">Through</label><select id="tc-via"><option value="">an attenuator</option><option value="air">the air, some meters away</option></select></div>
      <div class="row" id="tc-atten"><label for="tc-ext">Takes off</label><div class="two"><input id="tc-ext" placeholder="for example 30"><span>dB</span><input id="tc-rating" aria-label="The most power that the attenuator can take" placeholder="rated, like 2 W"></div></div>
      <div class="row"><label for="tc-name">Name</label><input id="tc-name" maxlength="80" placeholder="for example: handheld no. 1"></div>
      <div class="plan" id="tc-plan"></div><div class="btns"><button id="tc-go" class="primary" disabled>Set up the analyzer</button></div></div>
    <div class="box"><b class="lbl">2. Connect it and start</b>That comes next. Don't connect anything yet.</div>
    <div class="box"><b class="lbl">Just want to see how it works?</b>The analyzer can check its own test signal, without a radio. That takes half a minute.<div class="btns"><button id="tc-try">Try it</button></div></div>`);
  // (only before these parts move to the page. What happens later needs a name here)
  const q = id => box.querySelector("#tc-" + id), kind = q("kind"), via = q("via"), freq = q("freq"), sends = q("sends"), go = q("go"), F2 = { power: q("power"), freq, ext: q("ext"), rating: q("rating"), name: q("name") };
  kind.append(...TXCHIPS.map(([name], i) => new Option(name, i))); kind.value = F.kind;
  for (const [key, field] of Object.entries(F2)) { field.value = F[key]; field.autocomplete = "off"; field.spellcheck = false; field.oninput = () => { F[key] = field.value; if (key === "power") kind.value = F.kind = ""; planForm(); }; field.onkeydown = e => { if (e.key === "Enter" && !go.disabled) readyTx(); }; }
  kind.onchange = () => {
    F.kind = kind.value; const [, n, unit, packets] = TXCHIPS[kind.value] ?? [], name = F.name.trim(); if (n) { F.power = `${n} ${unit === "w" ? "W" : "dBm"}`; F.packets = !!packets; F.usb &&= !!packets; F.upto = ""; }
    // a name from the list belongs to the radio before this one, and so does the frequency
    if (name && TC.list.some(v => v.notes.name === name)) F.name = F.freq = ""; renderTx();
  };
  sends.value = F.usb ? "usb" : F.packets ? "1" : ""; sends.onchange = () => { F.usb = sends.value === "usb"; F.packets = !!sends.value; if (F.usb) TS.ports = null; renderTx(); }; freq.closest(".row").hidden = F.usb; if (!F.usb) q("nodebox").remove();
  // whatever the filter check has measured, attenuators first
  const parts = [...FC.list].sort((a, b) => (b.kind === "attenuator") - (a.kind === "attenuator")); if (parts.length) { const g = el("optgroup"); g.label = "measured by the filter check:"; g.append(...parts.map(f => new Option(givenName(f) ? `${givenName(f)}: ${briefly(f)}` : briefly(f), "f:" + f.name))); via.append(g); }
  via.value = F.via; via.onchange = async () => { try { await chooseVia(via.value); } catch (e) { log(e.message, true); } renderTx(); };
  q("atten").hidden = F.via === "air"; if (F.via.startsWith("f:")) q("ext").parentNode.replaceChildren(el("span", "", "what was measured"), q("rating"));
  go.onclick = readyTx; q("try").onclick = tryTx; return [...box.children];
}
const endBox = (air, usb) => { const box = htmlOf(`<div class="box"><b class="lbl">When you're done</b>${air ? "Switch the radio off." : usb ? "Unplug the node from USB, then disconnect it." : "Switch the radio off and disconnect it."}<div class="btns"><button>End transmitter mode</button></div></div>`).firstChild; box.querySelector("button").onclick = endTx; return box; };
async function endTx() { const v = txOpen(); await transmitter(); if (v && !inTxMode()) showTx(v); }
function connectParts(told) {
  const ext = +told.ext_db.toFixed(1), part = ext ? `−${ext} dB` : "", steps = told.air ? [`Put an antenna for ${fmtF(told.freq)} on INPUT.`, `Take the radio at least ${awayFrom(told.tx_dbm, told.freq)} m away from it.`]
    : ["Take the antenna off INPUT.", ext ? told.loss ? "Screw what you have measured onto INPUT first. If something on it can be adjusted, it has to be as it was then." : `Screw the attenuator onto INPUT first. An adjustable one has to be set to ${ext} dB.` : "", `Then connect the ${TC.form.usb ? "node's antenna socket" : "radio"}${ext ? " to it" : " to INPUT"}${TC.form.usb ? ". Its USB cable stays in." : ", and switch it on. Don't send yet."}`].filter(Boolean);
  const box = htmlOf(`<div class="box good"><b class="lbl">1. The analyzer is ready</b><span></span><div class="btns"><button id="tc-edit">Change something</button></div></div>
    <div class="box do"><b class="lbl">2. Connect it and start</b>${txWiring(part, told.air, TC.form.usb)}<ol>${steps.map(s => `<li>${s}</li>`).join("")}</ol><div class="btns"><button id="tc-start" class="primary">Start the ${wholeTx(told) ? "series" : "check"}</button></div></div>
    <p class="hint">${TC.form.usb ? `The node does the rest by itself, in about ${wholeTx(told) ? "3 minutes" : "a minute"}. ${upTo() < TS.node.most ? `Its power setting never gets higher than ${minus(upTo())}. ` : ""}At the end, it gets its own settings back.` : told.packets ? "Then let it send one long message after the other. If each takes 2 seconds, that's about 10 of them, and with half a second about 25. In MeshCore's app, a tap on Advert (zero hop) sends one, too." : "Then you'll read here when to hold the key and when to let go. With a digital radio, choose a channel with analog FM."}</p>`);
  box.querySelector("span").textContent = `${told.name ? told.name + ": " : ""}${powerText(told.tx_dbm)}${told.air ? ` at ${fmtF(told.freq)}, through the air` : `${ext ? ` − ${ext} dB = ${fmtL(told.tx_dbm - ext, "dBm", 0)}` : ""} at INPUT. Until you're done, don't press PRESET on the analyzer: that would turn its own attenuator down.`}`;
  box.querySelector("#tc-edit").onclick = () => { TC.form.ready = ""; renderTx(); }; box.querySelector("#tc-start").onclick = startTx; return [...box.children, endBox(told.air, TC.form.usb)];
}

// ---------- the side panel with a result ----------
const MARK = { pass: "✓", fail: "✗", open: "?" }, LOOKS = [["all", "Everything", "All that the analyzer can see"], ["low", "Up to 62 MHz", "The first multiples of its frequency"], ["close", "Around it", "5 MHz, to see what's next to the signal"], ["signal", "The signal", "As close as it takes to see its shape"], ["talk", "Talking", "The highest levels while someone talked"]];
function pointRow(v, p, other) {
  const b = el("button", "pt " + p.verdict); b.append(el("i", "", MARK[p.verdict] ?? "–"), el("b", "", p.name), el("span", "", p.value), ...v.other ? [el("em", "", other?.value ?? "–")] : [], el("small", "", `${p.text} ${p.hint}`.trim()));
  b.title = "Show it in the plot"; b.onclick = () => showPoint(v, p); return b;
}
// the same point of the other one. Signals that aren't multiples have no number, so there the frequency tells
const samePoint = (p, all) => all?.find(x => p.id[0] === "o" ? x.id[0] === "o" && Math.abs(x.f - p.f) < 1e6 : x.id === p.id);
function checkedParts(v) {
  const o = v.other, points = checkedOf(v), theirs = o && checkedOf(o), [cls, head] = verdictOf(v, points), want = wantedOf(v), rule = ruleOf(v), end = beyond(v), latest = v.name === TC.last && inTxMode();
  const top = htmlOf(`<div class="btns"><button id="tc-back">← Check another one</button><button id="tc-report" class="primary" title="All of it on a page of its own, to look at or to print">Report</button><button id="tc-pdf" title="Save the report as a PDF">PDF</button></div>`);
  top.querySelector("#tc-back").onclick = () => leavePast(); top.querySelector("#tc-report").onclick = () => window.open("/report?name=" + encodeURIComponent(v.name), "_blank"); top.querySelector("#tc-pdf").onclick = () => getPdf(v);
  const list = el("div", "pts" + (o ? " both" : "")); list.append(...points.map(p => pointRow(v, p, samePoint(p, theirs))));
  const look = el("div", "btns"); look.append(...LOOKS.filter(([id]) => pictureOf(v, id)).map(([id, name, tip]) => { const b = el("button", TC.look === id ? "on" : "", name); b.title = tip; b.onclick = () => showTx(v, id); return b; }));
  const talk = htmlOf(`<div class="box do"><b class="lbl">How wide does it get while you talk?</b>Without a voice, there's only the carrier. Hold the key and talk for 20 seconds.<div class="btns"><button>${v.talk ? "Measure it again" : "Measure it"}</button></div></div>`); talk.querySelector("button").onclick = () => startCheck({ do: "talk", name: v.name });
  talk.hidden = !latest || v.notes.packets || v.notes.air || v.notes.trial || v.result.f < 25e6 || widthOf(v) > 6e4;
  const told = htmlOf(`<b class="lbl2">What it's compared with</b><div class="row"><label for="tc-rule">Rules</label><select id="tc-rule"></select></div><div class="row"><label for="tc-below">Limit</label><div class="two"><input id="tc-below"><span>dB below the signal</span></div></div>
    <div class="row"><label for="tc-want">Should be</label><div class="two"><input id="tc-want" aria-label="The power that it should have" placeholder="power" title="The power that it should have, for example 5 W"><input id="tc-wantf" aria-label="The frequency that it should have" placeholder="frequency" title="The frequency that it should have, for example 146.52M"></div></div><p class="hint"></p>`);
  const q = id => told.querySelector("#tc-" + id), below = q("below"), power = q("want"), freq = q("wantf"), sel = q("rule"); sel.append(...Object.entries(RULES).map(([id, r]) => new Option(r.name, id, false, id === ruleIn(v)))); sel.onchange = () => tellTx(v, { rule: sel.value });
  told.children[1].hidden = v.notes.air; below.closest(".row").hidden = ruleIn(v) !== "own"; below.value = ownLimit(v); below.onchange = () => { const n = parseFloat(below.value); if (n >= 0 && n <= 120) tellTx(v, { below: n }); else below.value = ownLimit(v); };
  power.hidden = v.notes.air; power.value = want.dbm == null ? "" : powerText(want.dbm); freq.value = want.f ? fmtF(want.f) : "";
  power.onchange = () => { const n = power.value.trim() ? readPower(power.value) : ""; if (Number.isNaN(n)) log(`Can't read “${power.value}”. Try 5 W, 900 mW or 22 dBm.`, true); else tellTx(v, { want_dbm: n }); };
  freq.onchange = () => { const f = freq.value.trim() ? parseNum(freq.value, "freq") : 0; if (Number.isNaN(f) || f > maxHz()) log(`Can't read “${freq.value}”. Try 906.875M.`, true); else tellTx(v, { want_f: f }); };
  told.lastChild.append(ruleText(v), ...rule.url ? [" ", Object.assign(el("a", "", rule.of), { href: rule.url, target: "_blank", rel: "noopener" })] : []); told.lastChild.hidden = !ruleText(v);
  const against = htmlOf(`<b class="lbl2">Compare it with</b><div class="two"><select aria-label="Compare it with"><option value="">nothing</option></select><button title="Next to each other on a page of their own, to print or as a PDF">${o ? "Side by side" : "All of them"}</button></div>`), others = against.querySelector("select");
  others.append(...TC.list.filter(t => t.name !== v.name).map(t => new Option(`${nameOfTx(t)}, ${dayAndTime(t.at)}`, t.name, false, t.name === o?.name))); others.onchange = () => compareTx(others.value); against.hidden = TC.list.length < 2; against.querySelector("button").onclick = () => window.open("/report?compare=" + (o ? `${encodeURIComponent(v.name)}&compare=${encodeURIComponent(o.name)}` : ""), "_blank");
  const files = el("div", "files"); files.append(fileRow({ name: v.name, title: givenTx(v) || nameOfTx(v), cells: [], tip: "Show all of it", folder: "transmitters", open: () => showTx(v, ""), change: changeTx }), el("p", "hint", `Checked on ${dayAndTime(v.at)} with an ${v.model}. ${wayOf(v)}.${hasPdf(v.name) ? " The report is next to that file, as a PDF." : ""}`)); if (TC.folder) files.lastChild.title = TC.folder;
  return [...latest && Date.now() < TC.until ? [el("p", "say", "That's it. You can stop sending.")] : [], top, troubleBox("transmitter", "series", "talk"), el("p", "verdict " + cls, head + "."), ...o ? [pairKeys([v, o].map(nameOfTx))] : [], list, ...end ? [el("p", "hint", end)] : [], look, ...seriesParts(v), ...latest && !v.notes.air && !v.notes.trial ? [moreBox(v)] : [], talk, told, against, el("b", "lbl2", "Saved as"), files, ...inTxMode() ? [endBox(v.notes.air, !!v.notes.node)] : []];
}
// the file keeps what someone tells about it
async function tellTx(v, more) {
  const had = hasPdf(v.name); try { await api("/api/transmitters", { do: "note", name: v.name, notes: more }); await listTx(); } catch (e) { return log(e.message, true); }
  Object.assign(v.notes, more); if (txOpen() === v) showTx(v, TC.look, wish); renewPdf(v.name, had);
}
async function compareTx(name) { const v = txOpen(); try { const o = name ? await readTx(name) : null; if (txOpen() !== v) return; v.other = o; } catch (e) { log(e.message, true); } showTx(v); }
async function changeTx(ask) {
  const had = hasPdf(ask.name); let j; try { j = await api("/api/transmitters", ask); await listTx(); } catch (e) { return log(e.message, true); } if (j.name) renewPdf(j.name, had);
  const v = txOpen(); if (v?.name === ask.name) { if (!j.name) return leavePast(); v.name = j.name; return showTx(v, TC.look, wish); } renderTx();
}
