// Save and recall: all of the analyzer's settings, kept on this computer under a name. See src/saved.rs.
let saved = { list: [], before: false };
const nameOfSaved = s => s.name.replace(/\.json$/, "");
// what the page has to the present settings. The program only keeps it for us
const ofThisPage = () => ({ marks: past?.own?.marks ?? marks, hold: holdOn, avg: avgOn });
async function readSaved() { try { saved = await api("/api/saved"); } catch (e) { log(e.message, true); } }
readSaved();

const savedMenu = () => [
  ["Save these settings…", "", () => openSaved(true)], ["Saved settings…", "U", () => openSaved()], ["Back to the settings before", "", () => recall({ do: "back" }), null, !saved.before], 0,
  ["Save in the analyzer…", "", () => showChannels(true)], ["Recall from the analyzer…", "", () => showChannels(false)], 0,
  ...(saved.list.length ? saved.list.slice(0, 25).map(s => [nameOfSaved(s), "", () => recall({ do: "recall", name: s.name })]) : [["Nothing saved yet", "", null, null, true]]),
];

// also where the front panel's window has only the analyzer's screen to say something
const tell = (text, err) => { log(text, err); if (frontOpen()) notice(text); };
const MISSED = { ...LABEL, unit: "unit", detector: "detector", trigger: "trigger", cal: "test signal", traces: "traces", offsets: "offsets", att: "attenuator, because of the input protection" };
async function recall(ask) {
  if (atWork()) return;
  leavePast(); if (S.explore?.listening || LS.id || NF.watch) await showPanel(null);
  showBusy("Setting up the analyzer…");
  let j; try { j = await api(ask.channel == null ? "/api/saved" : "/api/channels", { ...ask, page: ofThisPage() }); } catch (e) { return tell(sentence(e.message), true); } finally { showBusy(null); readSaved(); }
  if (j.busy) return tell(j.busy, true);
  const p = j.page ?? ofThisPage(), place = v => typeof v === "number" && isFinite(v);
  marks = (Array.isArray(p.marks) ? p.marks : []).flatMap(m => place(m?.f) ? [{ f: m.f }] : place(m?.t) ? [{ t: m.t }] : []).slice(0, 8); cur = 0;
  wish = null; setRel(false); resetHold(); setHold(p.hold === true); setAvg(p.avg === true); resetFront();
  await refreshSettings();
  if (S.trigger === "single") await singleSweep(); else if (!running) setRunning(true);   // the picture is new either way
  if (T) showMarks();
  const what = ask.do === "back" ? "The settings from before are back" : ask.name ? `“${nameOfSaved(ask)}” is set` : `Channel ${ask.channel} is set`;
  if (j.still) FP.menu = "TA";   // where WRITE A is
  if (j.missed.length) tell(`${what}, except for: ${j.missed.map(k => MISSED[k] ?? k).join(", ")}.`, true); else tell(what + (j.still ? ". Trace A stands still, as it was saved. WRITE A starts it again." : "."));
}

async function changeSaved(ask) {
  let j;
  try { j = await api("/api/saved", ask); } catch (e) {
    // when it's a name that's there already
    if (ask.do === "save" && !ask.replace && /^There already is/.test(e.message)) return await askYes(`Replace “${ask.name.trim()}” with the present settings?\n\nThere already is one with that name.`, "Replace", $("setdlg").ownerDocument.defaultView) ? changeSaved({ ...ask, replace: true }) : null;
    $("setmsg").textContent = e.message; return;
  }
  if (j.busy) { $("setmsg").textContent = j.busy; return; }
  if (ask.do !== "save") return fillSaved();
  $("setdlg").close(); await readSaved(); tell(`Saved as “${nameOfSaved(j)}”. To set it again: Save/Recall in the menu.`);
}
async function fillSaved() {
  await readSaved(); $("setmsg").textContent = "";
  $("setlist").replaceChildren(...saved.list.map(s => fileRow({ name: s.name, title: nameOfSaved(s), tip: "Set all of this again", folder: "settings", change: changeSaved,
    cells: [s.span > 0 ? `${fmtF(s.center)}, span ${fmtF(s.span)}` : fmtF(s.center) + ", zero span", "Ref " + fmtL(s.ref, s.unit, s.unit === "V" ? 3 : 0), dayAndTime(s.saved)],
    open: () => { $("setdlg").close(); recall({ do: "recall", name: s.name }); } })));
  $("setnone").hidden = saved.list.length > 0; $("setwhere").textContent = saved.folder; $("setback").disabled = !saved.before;
}
// `win`: the window it was asked for in, when the front panel has one of its own
async function openSaved(toSave, win = window) {
  if (picture()) leavePast();   // these are its settings, not the analyzer's
  const dlg = $("setdlg"), now = nowS(); if (dlg.open) return;
  if (dlg.ownerDocument !== win.document) win.document.body.append(dlg);
  $("setname").value = now.center == null ? "" : `${fmtF(now.center)}, ${now.span > 0 ? "span " + fmtF(now.span) : "zero span"}`;
  await fillSaved(); if (!dlg.open) dlg.showModal();
  if (toSave || !saved.list.length) { $("setname").focus(); $("setname").select(); } else $("setlist").querySelector("button").focus();
}
$("setdlg").addEventListener("close", () => { if ($("setdlg").ownerDocument !== document) document.body.append($("setdlg")); });
$("setsave").onclick = () => changeSaved({ do: "save", name: $("setname").value, page: ofThisPage() });
$("setname").onkeydown = e => { if (e.key === "Enter") $("setsave").click(); };
$("setback").onclick = () => { $("setdlg").close(); recall({ do: "back" }); };
