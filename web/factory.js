// The factory's own tests in the side panel: getting ready, how far they are, and what came out. See src/factory.rs, and factorytests.js
// for what the results mean.
// `now`: the results that are shown, `open`: the test whose details are shown. `nothing`: someone has ticked that nothing is connected.
// `add`: the file that gets the tests which are running, if it has some already
const FT = { list: [], folder: "", last: "", now: null, open: null, nothing: false, add: null, seen: "", timer: 0 };

async function listTests() { const { list, folder, last } = await api("/api/factory"); Object.assign(FT, { list, folder, last }); }
async function openFactory() { FT.nothing = false; try { await Promise.all([listTests(), readHealth()]); } catch (e) { log(e.message, true); } renderFactory(); followCheck(); }
async function showTests(name) { try { FT.now = await readTests(name); FT.open = testsIn(FT.now).find(t => !t.pass)?.id ?? null; log(""); } catch (e) { log(e.message, true); } renderFactory(); }

// ---------- doing them ----------
const warmNow = () => { const w = warmState(); return w.ok ? true : w.left ? false : null; };
// `add`: the results that get the two for which nothing may be connected. Without it, all of them are done, or those that are possible
function startTests(add = null) { FT.add = add; startCheck({ do: "factory", warm: warmNow(), ...add ? { name: add.name } : { nothing: FT.nothing } }); }
async function factoryDone(j) {
  const was = FT.last; await listTests(); FT.nothing = false; if (j.state !== "done" && FT.last === was) return;
  // the first ones are kept even if something went wrong with the others
  await showTests(FT.last); try { await saveTestsPdf(FT.last); } catch (e) { log(e.message, true); }
}
function testingParts() {
  const box = progressBox(""), done = el("div", "pts"); box.firstChild.remove(); box.prepend(el("p", "say"), el("p")); box.id = "ft-now"; done.id = "ft-done"; done.hidden = true; FT.seen = ""; return [box, done];
}
function showTesting(j) {
  const box = $("ft-now"); if (!box) return; const now = FACTORY[j.note], head = now ? j.note === "width" ? "Filter widths and levels" : now.name : "Factory tests"; if (box.children[0].textContent !== head) { box.children[0].textContent = head; box.children[1].textContent = now?.about ?? ""; }
  const done = [...FT.add?.tests ?? [], ...j.seen ?? []], key = done.map(t => t.id).join(); if (key === FT.seen) return; FT.seen = key; $("ft-done").replaceChildren(...done.map(t => testRow(t))); $("ft-done").hidden = !done.length;
}

// ---------- keeping them ----------
async function saveTestsPdf(name) { const pdf = await keepPdf("factory", "factory", name), one = FT.list.find(v => v.name === name); if (one) one.pdf = true; return pdf; }
async function changeTests(ask) {
  const had = FT.list.find(v => v.name === ask.name)?.pdf; let j; try { j = await api("/api/factory", ask); await listTests(); } catch (e) { return log(e.message, true); }
  if (ask.do === "delete") FT.now = null; else { if (j.name) FT.now.name = j.name; if (had) saveTestsPdf(FT.now.name).then(renderFactory, e => log(e.message, true)); } renderFactory();
}

// ---------- the side panel ----------
function renderFactory() {
  if (!panelOpen("ft")) return; const box = $("ftcard"), j = CK.job; clearTimeout(FT.timer);
  if (j.state === "running") { box.replaceChildren(...j.what === "factory" ? testingParts() : [progressBox("Another measurement is running…")]); return showCheck(); }
  box.replaceChildren(...FT.now ? resultParts(FT.now) : readyParts());
}
// what's connected, and the button that starts it. `add`: only the two for which nothing may be connected
function connectBox(add) {
  const gen = hasGenerator({ model: add?.model ?? nowS().model ?? "R3361" }), left = add ? testsLeft(add) : [], box = htmlOf(`<div class="box do"><b class="lbl"></b><p></p><label class="check"><input type="checkbox"><span>Nothing is connected to INPUT${gen ? " and TG OUTPUT" : ""}</span></label><p class="hint"></p><div class="btns"><button class="primary">Start</button></div></div>`).firstChild, tick = box.querySelector("input"), go = box.querySelector("button");
  box.querySelector("b").textContent = !add ? "2. What's connected?" : left.length > 1 ? `${left.length} more tests` : "One more test";
  box.querySelector("p").textContent = add ? `Is it free of ${left.map(id => FACTORY[id].name.toLowerCase()).join(" and ")}? For that, INPUT${gen ? " and TG OUTPUT have" : " has"} to be open. It takes about 3 minutes.` : ""; box.querySelector("p").hidden = !add;
  const show = () => { FT.nothing = tick.checked; go.disabled = !!add && !FT.nothing; box.querySelector(".hint").textContent = add ? "" : FT.nothing ? `All ${gen ? 11 : 10} tests, about 6 minutes. Leave everything open until they're done.` : `9 tests, about 3 minutes. An antenna can stay on, because the analyzer disconnects INPUT by itself for these. ${gen ? "The other two" : "The last one"} can follow later.`; };
  tick.checked = FT.nothing; tick.onchange = show; go.onclick = () => startTests(add); show(); return box;
}
function readyParts() {
  const w = warmState(), last = HR.entries.at(-1), lost = ["none", "damaged"].includes(HR.now?.state), intro = el("p", "", "Does your analyzer still do what its factory promised? EasyATE tests it the way the operating manual describes, with the same limits. No other instruments are needed, and you get a report on one page.");
  const ready = htmlOf(`<div class="box do"><b class="lbl">1. Is it ready?</b><p><i></i> <span></span></p><div class="btns"><button>Just switched on</button><button>On for more than ${WARM_MIN} min</button></div><p><i></i> <span></span></p><div class="btns"><button title="Its second step is CAL ALL">Calibration wizard</button></div><p class="hint">The limits are meant for an analyzer that has been on for half an hour, and has done CAL ALL after that. The tests also run without.</p></div>`).firstChild, [warm, cal] = ready.querySelectorAll("p:not(.hint)"), [now, before, all] = ready.querySelectorAll("button");
  const say = (p, fine, text) => { p.firstChild.textContent = fine ? "✓" : "•"; p.className = fine ? "fine" : ""; p.lastChild.textContent = text; };
  say(warm, w.ok, w.ok ? "It has warmed up." : w.left ? `It's still warming up for ${Math.ceil(w.left / 60)} min.` : "How long has it been on?"); say(cal, last && !lost, lost ? "The analyzer has no calibration results. Without them, some tests will fail." : last ? `CAL ALL ran ${hrWhen(last)}.` : "Nobody knows when CAL ALL ran."); if (w.left) FT.timer = setTimeout(renderFactory, 15000);
  const tell = v => { localStorage.setItem("r3361_warm", v); renderFactory(); }; now.onclick = () => tell(Date.now()); before.onclick = () => tell("ok"); now.hidden = !!w.left; before.hidden = !!w.ok; if (w.ok) now.textContent = "No, just switched on"; all.onclick = () => showPanel("wiz");
  const list = el("div", "files"); list.append(...FT.list.map(testedRow)); return [troubleBox("factory"), intro, ready, connectBox(), ...FT.list.length ? [el("b", "lbl2", "Tested so far"), list] : []];
}
function testedRow(v) {
  const [cls] = verdictOfTests(v), bad = v.tests.filter(t => !t.pass).length, b = el("button", "sv part"), name = givenTests(v);
  b.append(el("b", "", name || dateAndTime(v.at)), el("span", cls === "fail" ? "bad" : "ok", bad ? `${bad} failed` : "passed"), el("small", "", [name && dateAndTime(v.at), v.model, some(v.tests.length, "test"), v.notes.text].filter(Boolean).join(" · "))); b.onclick = () => showTests(v.name); return b;
}

// ---------- the side panel with results ----------
// one test in a line. `choose`: what a click does
function testRow(t, choose) {
  const { value, limit, at } = shortOf(t), b = el(choose ? "button" : "div", "pt " + (t.pass ? "pass" : "fail")); b.append(el("i", "", t.pass ? "✓" : "✗"), el("b", "", FACTORY[t.id].name), el("span", "", value), el("small", "", `Limit ${limit.replace("≤ ", "")}, ${at}`)); if (choose) { b.title = "What that means, and all values"; b.onclick = choose; } return b;
}
function valuesTable(t) {
  const F = FACTORY[t.id], table = el("table", "res nums"), line = (tag, cells, cls) => { const tr = el("tr", cls); tr.append(...cells.map((c, i) => el(tag, i ? "num" : "", c))); return tr; }; table.append(line("th", F.head));
  table.append(...t.rows.map(r => line("td", t.id === "false" ? [fmtF(roundTo(r.of, 1e4)), valueText(t.id, r), FROM[r.kind]] : [...F.cells(r), valueText(t.id, r), F.limit(r)], r.pass === false ? "bad" : ""))); return table;
}
function detailsOf(t) {
  const F = FACTORY[t.id], box = el("div", "more"), chart = testChart(t, { wide: 290, high: 124, inks: LOG_INKS }), kinds = [...new Set(t.rows.map(r => r.kind))].map(k => FROM_SAID[k]).filter(Boolean); box.append(el("p", "", F.about)); if (!t.pass) { const help = el("div", "box warn"); help.append(el("b", "lbl", "What helps"), F.fix); box.append(help); }
  if (F.head && t.rows.length) box.append(valuesTable(t)); box.append(...kinds.map(k => el("p", "hint", k)), ...t.more ? [el("p", "hint", `${some(t.more, "weaker line")} got no closer look.`)] : [], ...chart ? [chart] : [], el("p", "hint", `Operating manual, performance test ${F.of}`)); return box;
}
function resultParts(v) {
  // (the last two still belong to the others on the same day, and of course only if it's the same analyzer)
  const [cls, head] = verdictOfTests(v), left = testsLeft(v), later = left.length && v.model === nowS().model && Date.now() - v.at < 864e5, doubts = doubtsOf(v), top = htmlOf(`<div class="btns"><button id="ft-back">← Back</button><button id="ft-report" class="primary" title="All of it on one page, to look at or to print">Report</button><button id="ft-pdf" title="Save the report as a PDF">PDF</button></div>`).firstChild, [back, report, pdf] = top.children;
  back.onclick = () => { FT.now = null; FT.nothing = false; renderFactory(); }; report.onclick = () => window.open("/report?factory=" + encodeURIComponent(v.name), "_blank"); pdf.onclick = async () => { pdf.disabled = true; try { fetchFile("factory-tests", await saveTestsPdf(v.name)); } catch (e) { log(e.message, true); } pdf.disabled = false; };
  const groups = [...new Set(Object.values(FACTORY).map(F => F.group))].flatMap(g => {
    const list = el("div", "pts"), its = testsIn(v).filter(t => FACTORY[t.id].group === g); for (const t of its) { const row = testRow(t, () => { FT.open = FT.open === t.id ? null : t.id; renderFactory(); }); list.append(row, ...FT.open === t.id ? [detailsOf(t)] : []); } return its.length ? [el("b", "lbl2", g), list] : [];
  });
  const care = el("div", "box warn"), note = htmlOf(`<div class="row"><label for="ft-note">Note</label><input id="ft-note" maxlength="200" autocomplete="off" placeholder="for example: after the repair"></div>`).firstChild, field = note.lastChild; care.append(el("b", "lbl", "Keep in mind"), ...doubts.map(d => el("div", "", d))); field.value = v.notes.text ?? ""; field.onkeydown = e => { if (e.key === "Enter") field.blur(); }; field.onchange = () => { v.notes.text = field.value.trim(); changeTests({ do: "note", name: v.name, notes: { text: v.notes.text } }); };
  const files = el("div", "files"); files.append(fileRow({ name: v.name, title: givenTests(v) || "Factory tests", cells: [], tip: "Close the details", folder: "factory-tests", open: () => { FT.open = null; renderFactory(); }, change: changeTests })); if (FT.folder) files.title = FT.folder;
  return [top, troubleBox("factory"), el("p", "verdict " + cls, head + "."), el("p", "hint", [dateAndTime(v.at), v.model, v.warm && "warmed up", calibratedText(v)].filter(Boolean).join(" · ")), ...doubts.length ? [care] : [], ...groups, ...later ? [connectBox(v)] : left.length ? [el("p", "hint", notTested(v))] : [], note, files];
}
