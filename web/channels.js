// The ten channels in the analyzer's own memory. RECALL and SAVE on the front panel show them in a list on its screen, like the
// analyzer's own. Nothing is sent before one of them is chosen, and before its memory was checked. See src/channels.rs.
const CHANNELROW = 9, LISTAT = [10, 43.8], LISTTOP = lineY(2) + 2;   // on the screen: the line of channel 0, the first column and how many, and the upper edge
const listing = () => FP.menu === "RC" || FP.menu === "SHRC";
const channelNow = () => FP.list.all?.[FP.list.at];
const roughly = f => fmtF(+f.toPrecision(5));
const settingsOf = c => c.span_mode === "full" ? "full span" : c.span_mode === "log" ? `${roughly(c.start)} to ${roughly(c.stop)}` : roughly(c.center) + (c.span > 0 ? `, span ${roughly(c.span)}` : ", zero span");

async function openList(save) {
  if (atWork()) return notice($("log").textContent);
  leavePast();
  const L = { save, at: 0, all: null, label: "", why: "" };
  Object.assign(FP, { list: L, menu: save ? "SHRC" : "RC", fn: null, typed: "", minus: false }); paintFront();
  try {
    const j = await api("/api/channels"); if (j.busy) throw new Error(j.busy);
    // SAVE begins at one that's free, and leaves 1 and 2 to those who want to keep a trace
    const first = j.channels.findIndex(c => save ? c.channel > 2 && !c.saved : c.channel > 0 && c.saved);
    Object.assign(L, { all: j.channels, label: j.label, at: !save && j.channels[FP.channel]?.saved ? FP.channel : first >= 0 ? first : save ? 3 : 0 });
  } catch (e) { L.why = sentence(e.message); log(L.why, true); }
  paintFront();
}
function showChannels(save) { if (!frontOpen()) showFront(true); away.front?.win.focus(); openList(save); }
function chooseChannel(n) { if (FP.list.all) { FP.list.at = clamp(n, 0, FP.list.all.length - 1); paintFront(); } }

function paintList(c, write) {
  const L = FP.list, now = channelNow(), line = row => { c.fillStyle = AMBER; c.fillRect(letterX(LISTAT[0]), lineY(row) - .5, 8.63 * LISTAT[1], 1); };
  paintWindow(c, ...LISTAT, LISTTOP, lineY(21));
  if (L.why) { line(19); write(20, 11, `${L.save ? "SAVE" : "SAVED"} ON PC works all the same.`, false, ETCHED); }
  if (!now) return wrap(L.why || "Reading the analyzer's memory…", 41).forEach((t, i) => write(4 + i, 11, t));
  const about = now.saved ? settingsOf(now) + `, ref ${fmtL(now.ref, now.unit, 0)}` : "nothing saved";
  [["CHANNEL", String(now.channel)], ["TITLE", now.title], ["PROTECT", now.protected ? "ON" : "OFF"], ["SETTINGS", about.length > 32 ? settingsOf(now) : about]].forEach(([k, v], i) => write(3 + i, 11, `${k.padEnd(8)}: ${v}`));
  line(7); write(8, 11, "CHANNEL"); write(8, 19, "TITLE"); write(8, 46, "PROTECT"); line(19);
  for (const one of L.all) {
    const row = CHANNELROW + one.channel;
    if (one === now) write(row, 11, "→");
    write(row, 13, ` ${one.channel} `, one.saved);
    write(row, 19, one.title || (one.saved ? settingsOf(one) : "free"), false, one.title ? AMBER : ETCHED);
    if (one.saved) write(row, 50, one.protected ? "ON" : "OFF");
  }
  write(20, 11, L.save && !now.channel ? "What the analyzer started with. It stays." : L.save && now.trace ? "Channels 1 and 2 keep trace A as well." : `0-9, knob or click, then ${L.save ? "SAVE" : "RECALL"} EXECUTE`, false, ETCHED);
}

// ---------- what the softkeys do ----------
// the chosen channel, if there's nothing else going on
const toUse = () => atWork() ? notice($("log").textContent) : FP.list.doing ? null : channelNow();
async function recallChannel() {
  const L = FP.list, c = toUse(); if (!c) return;
  if (!c.saved) return notice(`Nothing is saved in channel ${c.channel}.`);
  L.doing = true; FP.channel = c.channel; await recall({ do: "recall", channel: c.channel }); L.doing = false;
}
async function saveChannel() {
  const L = FP.list, c = toUse(), n = c?.channel; if (!c) return;
  if (!n) return notice("Channel 0 has what the analyzer started with. Nothing else can be saved there.");
  if (c.protected) return notice(`Channel ${n} is protected. WRITE PROTECT ends that.`);
  const what = c.saved ? `Replace ${c.title ? `“${c.title}”` : settingsOf(c)} in channel ${n} with the present settings?` : `Save the present settings in channel ${n}`, yes = c.saved ? "Replace" : "Save";
  const title = c.title ? await askYes(what + "\n\nThe title stays the same.", yes, windowOf()) && c.title : await askText(what + "\n\nA title for the list, 30 letters at most:", yes, L.label.trim() || settingsOf(S), 30, windowOf());
  if (title === false || title == null) return;   // cancelled. An empty title is fine
  if (await changeChannel(L, n, { do: "save", title }, "Saving…")) { FP.channel = n; tell(`Saved in channel ${n}. To set it again without this computer: RECALL, ${n}, EXECUTE.`); }
}
async function protectChannel() {
  const L = FP.list, c = toUse(), n = c?.channel; if (!c) return;
  if (!n || !c.saved) return notice(n ? `Nothing is saved in channel ${n}.` : "Channel 0 is always protected.");
  const j = await changeChannel(L, n, { do: "protect", on: !c.protected }, "One moment…");
  if (j) tell(j.protected ? `Channel ${n} is protected. Nothing else can be saved there now.` : `Channel ${n} isn't protected any more.`);
}
async function changeChannel(L, channel, ask, doing) {
  L.doing = true; showBusy(doing);
  try {
    const j = await api("/api/channels", { ...ask, channel }); if (j.busy) throw new Error(j.busy);
    return L.all[j.channel] = j;
  } catch (e) { tell(sentence(e.message), true); } finally { showBusy(null); L.doing = false; }
}

{
  // The screen lets the mouse through, to the softkeys behind their texts. This is behind the ten lines. The screen begins at 355, 184
  $("fpface").querySelector("svg").insertAdjacentHTML("beforeend", `<rect id="fplist" class="hit" x="${355 + letterX(LISTAT[0])}" y="${184 + lineY(CHANNELROW - .5)}" width="${8.63 * LISTAT[1]}" height="${lineY(10) - lineY(0)}"/>`);
  const lines = $("fplist"); let rolled = 0;
  lines.addEventListener("click", e => { const r = lines.getBoundingClientRect(), n = Math.floor((e.clientY - r.top) / r.height * 10); if (FP.list.all?.[n]) { notice(""); chooseChannel(n); } });
  lines.addEventListener("wheel", e => {   // one line for every notch. Touchpads send many small steps
    e.preventDefault(); rolled += e.deltaY * (e.deltaMode ? 33 : 1); if (Math.abs(rolled) >= 50) { chooseChannel(FP.list.at + Math.sign(rolled)); rolled = 0; }
  }, { passive: false });
}
