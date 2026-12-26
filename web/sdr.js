// The SDR as a partner: an SDR program on this computer tunes to a signal that's clicked here, and plays or decodes it with an
// antenna of its own, while the analyzer goes on sweeping. What talks to the program is in src/sdr.rs, and the guide in docs/SDR.md.
// `on`: clicks in Explore go to the SDR, and not to the PHONE jack. `at`: where the program is, {program, freq, mode}. `to`: where
// it was sent, {f, from, mode, chosen, sure, note}: `from` is the frequency as the plot shows it, `chosen` tells whether someone has
// picked the mode here, and `sure` whether that's the channel. `sent`: how often it was sent somewhere. `wish`: what to do once a
// program answers, {text, go}. `later`: a signal to look at again when it's back on the air. `scan`: it follows the band watch, and `heard` is when its channel was last in use
const SDR = { on: localStorage.getItem("easyate_ear") === "sdr", at: null, to: null, doing: "", trouble: "", wish: null, later: null, sent: 0, scan: false, heard: 0 };
const SDR_MODES = [["WFM", "FM radio stations"], ["FM", "Voice radio, weather radio"], ["AM", "Aircraft, AM radio, shortwave, CB"], ["USB", "Ham radio voice above 10 MHz"], ["LSB", "Ham radio voice below 10 MHz"]];
const NONE = "No SDR program answers";   // what the server says
// The channels around a frequency: the middle of one, and how far it is to the next. A TV station fills 6 MHz
function channelsAt(f) { if (f >= 470e6 && f <= 608e6) return [473e6, 6e6]; const b = usedAt(f); return b?.step && [b.base, b.step]; }
// how far one turn of the dial goes
const turnAt = f => channelsAt(f)?.[1] || placeAt(f, b => b.turn)?.turn || (/SB$/.test(soundAt(f)) ? 1e3 : 25e3);
// How the sound is sent there. null if there's none to be had: then the program stays in the mode it's in, for example a decoder's
function soundAt(f) {
  const b = usedAt(f); return b ? b.sdr ?? b.mode.toUpperCase() : placeAt(f) ? null : f < 30e6 ? "AM" : "FM";
}

// ---------- tuning it ----------
// `off`: how far off the frequency can be, in Hz. If that's too much to tell the channel, the analyzer zooms in for a moment. That's no use
// for something `wide`, or for `bursts`, which are over by then. `tries`: how often it has done that already. `scan`: it's the scanner
// who wants that
async function sendSdr(f, how = {}) {
  if (SDR.doing) return; if (!how.scan) SDR.scan = false;
  const { off = 0, from = f, wide, bursts } = how, was = SDR.to, chosen = how.mode ? how.chosen : was?.chosen && Math.abs(was.f - f) < 1e6, mode = how.mode ?? (chosen ? was.mode : soundAt(f));
  const grid = channelsAt(f), near = grid ? grid[1] / 2 : 5e3, snap = v => grid ? grid[0] + Math.round((v - grid[0]) / grid[1]) * grid[1] : Math.round(v);
  const named = !grid && off < 3e5 && KNOWN.find(k => Math.abs(k[0] * 1e6 - f) <= off), known = exactAt(from) ?? (named ? named[0] * 1e6 : null);
  const to = { f: known ?? snap(f), from, mode, chosen, sure: known != null || off <= near, note: "" };
  if (!to.sure && !wide && off > 1.5e6) return log(`In such a wide view, the frequency can be off by ${fmtF(+off.toPrecision(1))}. Zoom in, or open a band in Explore.`, true);
  const tune = async () => { SDR.at = await api("/api/sdr", { freq: to.f, mode }); SDR.to = to; };
  SDR.sent++; SDR.doing = "Tuning…"; SDR.trouble = ""; SDR.wish = SDR.later = null; showSdr();
  try {
    await tune(); localStorage.setItem("easyate_sdr", "1");
    if (!to.sure && !wide) {
      const r = how.scan || bursts ? { why: `${how.scan ? "Here" : "In this view"}, it can be off by ${fmtF(+off.toPrecision(1))}.${how.scan ? "" : " The band watch finds the exact channel."}` } : await lookCloser(f, off, near);
      if (r.freq != null) {
        if (r.found) { to.f = snap(r.freq); to.sure = r.off <= near; await tune(); }
        const again = !to.sure && sdrCardOpen() && (how.tries ?? 0) < 3;
        if (to.sure) EXACT[viewNow() + from] = to.f; else to.note = `The signal stopped too soon, so this can be off by ${fmtF(+r.off.toPrecision(1))}.${again ? " The analyzer looks again when it's back." : ""}`;
        if (again) SDR.later = { to, f, how, view: viewNow() };
      } else to.note = r.why;
    }
    log(`${SDR.at.program} → ${to.sure ? "" : "≈ "}${fmtF(to.f)}. ${sdrNotes()}`, elsewhere());
  } catch (e) { SDR.trouble = e.message; SDR.scan = false; SDR.wish = { text: "Tune it to " + fmtF(to.f), go: () => how.scan ? setScan(true) : sendSdr(f, how) }; openSdr(); }
  SDR.doing = ""; showSdr();
}
// The exact frequency of a signal. The analyzer has the same settings afterwards, and the picture goes on
async function lookCloser(f, off, near) {
  if (watching() || SV.job.state === "running" || CK.job.state === "running") return { why: "The analyzer is measuring, so it can't look for the exact frequency." };
  SDR.doing = "Finding the exact frequency…"; showSdr(); showBusy(SDR.doing);
  try { const r = await api("/api/action", { name: "exact", arg: { freq: f, off, near } }); return r.busy ? { why: r.busy } : r; }
  catch (e) { return { why: e.message }; } finally { showBusy(null); }
}
// it's back on the air
function lookAgain() {
  const l = SDR.later; if (!l || SDR.doing || past || !T.fresh) return;
  if (SDR.to !== l.to || !sdrCardOpen() || viewNow() !== l.view) SDR.later = null;
  else if (findSignals(T.levels, T.start, T.stop, band, S.rbw || 0).some(s => Math.abs(s.f - l.f) < 2 * (band.step || (T.stop - T.start) / LAST))) sendSdr(l.f, { ...l.how, tries: (l.how.tries ?? 0) + 1 });
}
// what's to say about it
const elsewhere = () => SDR.at.freq != null && Math.abs(SDR.at.freq - SDR.to.f) > 1e3;
function sdrNotes() {
  const { at, to } = SDR, stays = elsewhere() && `${at.program} stayed at ${fmtF(at.freq)}. ${at.program === "SDR++" ? "Tick Tuning in its Rigctl Server menu." : "Can your SDR go there?"}`;
  return [stays || to.mode && !at.mode && `${at.program} is decoding something and keeps its mode. For the sound, choose its General receiver.`, to.note].filter(Boolean).join(" ");
}
// Where is it now? If someone has tuned it by hand, that's what counts from now on
let asking = null;   // the question that's on its way
const readSdr = () => asking ??= askSdr().finally(() => { asking = null; });
async function askSdr() {
  const was = SDR.at, { sent } = SDR;
  try {
    const at = await api("/api/sdr"); if (sent !== SDR.sent) return at;   // it's somewhere else by now
    SDR.at = at; SDR.trouble = at.trouble ? sentence(at.trouble) : "";
    if (at.freq && (at.freq !== was?.freq || at.mode !== was.mode)) SDR.to = { f: at.freq, from: at.freq, mode: at.mode, chosen: false, sure: true, note: "" };
  } catch (e) { SDR.at = null; SDR.trouble = e.message; }
  showSdr(); return SDR.at?.program && !SDR.trouble ? SDR.at : null;
}
const sdrCardOpen = () => SDR.on && panelOpen("ex") && !!band && !band.full;
setInterval(() => { if (!document.hidden && !SDR.doing && ($("sdrdlg").open || sdrCardOpen() || SDR.scan)) readSdr(); }, 1500);
// a line in the plot where it is
function paintSdr(c, g, xf) {
  if (!SDR.at?.program || SDR.trouble || !SDR.to || past) return;
  const x = Math.round(xf(elsewhere() ? SDR.at.freq : SDR.to.f)) + .5, end = x > g.x + g.w - 32; if (x < g.x || x > g.x + g.w) return;
  c.strokeStyle = c.fillStyle = "#5ccb97"; c.lineWidth = 1; c.setLineDash([2, 3]); c.beginPath(); c.moveTo(x, g.y); c.lineTo(x, g.y + g.h); c.stroke(); c.setLineDash([]);
  c.font = "11px system-ui, sans-serif"; c.textBaseline = "top"; c.textAlign = end ? "right" : "left"; c.fillText("SDR", x + (end ? -4 : 4), g.y + 3);
}

// ---------- in Explore ----------
// `sdr`: whether a click on a signal goes there
async function chooseEar(sdr) {
  if (sdr) await stopListen();
  SDR.on = sdr; localStorage.setItem("easyate_ear", sdr ? "sdr" : "phone"); renderBand();
  if (sdr && !await readSdr()) openSdr();
}
const sendFound = s => sendSdr(s.f, { off: offHere(), wide: s.wide || odd(s), bursts: !!WATCHES.find(w => w.id === band.id)?.bursts });
function sdrCard() {
  const { at, to, doing, trouble } = SDR, name = at?.program;
  if (!to || !name || trouble) return `<div class="radio"><div class="ear"><span>${doing || (trouble ? trouble + "." : at ? NONE + " yet." : "Looking for your SDR program…")}</span><button data-sdr="setup">Set up…</button></div></div>`;
  const mode = at.mode?.split("_")[0], here = found.length ? "" : "disabled";   // there's a WFM_ST as well
  return `<div class="radio"><div class="ear"><span>${doing || `${name} is at`}</span><button data-sdr="setup">Set up…</button></div>
    <div class="dial"><button data-sdr="down" title="One channel down">◀</button><div><b>${to.sure ? "" : "≈ "}${fmtF(to.f)}</b><span>${nameOf(to.f) || "&nbsp;"}</span></div><button data-sdr="up" title="One channel up">▶</button></div>
    <div class="btns">${SDR_MODES.map(([m, tip]) => `<button data-sdrmode="${m}" title="${tip}" class="${m === mode ? "on" : ""}">${m}</button>`).join("")}</div>
    <div class="btns"><button data-sdr="prev" ${here}>Previous found</button><button data-sdr="next" ${here}>Next found</button></div>
    <p class="hint">${[sdrNotes(), name === "OnAir" && "If nothing happens there, press Start in OnAir."].filter(Boolean).join(" ")}</p></div>`;
}
$("excard").addEventListener("click", async e => {
  const ear = e.target.closest("[data-ear]"), b = e.target.closest("[data-sdr],[data-sdrmode]"); if (ear) return chooseEar(ear.dataset.ear === "sdr"); if (!b) return;
  if (b.dataset.sdr === "setup") return openSdr(); const to = SDR.to; if (!to) return;
  if (b.dataset.sdrmode) return sendSdr(to.f, { from: to.from, mode: b.dataset.sdrmode, chosen: true });
  const by = { up: 1, down: -1 }[b.dataset.sdr]; if (by) return sendSdr(to.f + by * turnAt(to.f), { mode: to.mode, chosen: to.chosen });
  const list = found.filter(s => !odd(s)); if (!list.length) return;
  sendFound(b.dataset.sdr === "next" ? list.find(s => s.f > to.from + 1) ?? list[0] : list.findLast(s => s.f < to.from - 1) ?? list.at(-1));
});

// ---------- the marker ----------
async function markerToSdr() {
  if (!T || isZero()) return log("Set a marker on a signal first.", true); if (markNow() == null) peak();
  const f = marks[cur]?.f; if (f == null) return;
  const s = panelOpen("ex") && band && found.find(s => s.f === f); await (s ? sendFound(s) : sendSdr(f, { off: errorAt(f) }));
}
// something that was heard there can be measured here
async function markerFromSdr() {
  const at = await readSdr(); if (!at) return openSdr(); if (!T) return;
  if (!(at.freq < maxHz())) return log(`${at.program} is at ${fmtF(at.freq)}, and the analyzer goes to ${fmtF(maxHz())}.`, true);
  leavePast(); const R = range(), span = isZero() ? 1e7 : R.stop - R.start;
  if ((isZero() || at.freq < R.start || at.freq > R.stop) && !await act("view", { center: clamp(at.freq, span / 2, maxHz() - span / 2), span })) return;
  setMark({ f: at.freq }); log(`${at.program} is at ${fmtF(at.freq)}.`);
}

// ---------- the scanner ----------
const offWatched = () => watchError(BW.data.stop - BW.data.start, BW.data.watch?.ruler);
// Where a place is heard. If its channel isn't known, what's on the air now tells it better: a place can have a neighbor's signals in it too
const heardAt = p => p.sure ? p.fine : BW.data.log.find(e => e.on && BW.data.places[e.place] === p)?.f ?? p.fine;
// what to say if the watch is too wide to tell the channels apart
function scanNote() {
  const d = BW.data, by = !d.watch?.raster && channelsAt((d.start + d.stop) / 2)?.[1], off = offWatched(); if (!by || off <= by / 2) return "";
  const most = by / 2 / watchError(1, true), digit = 10 ** Math.floor(Math.log10(most));
  return `Channels are ${fmtF(by)} apart here, and this watch tells frequencies only to ${fmtF(+off.toPrecision(1))}. So the SDR can land one channel off. A watch of ${fmtF(Math.floor(most / digit) * digit)} or less gets the right one.`;
}
// The analyzer sees all of a band several times a second, and the SDR goes to whoever transmits. Something that's on the air most of the
// time doesn't count, such as recorded weather. After a transmission it stays a little, because the answer often comes there.
const STAYS = 3000, sdrAt = p => !!SDR.at?.program && !!SDR.to && Math.abs(SDR.to.from - heardAt(p)) < (p.sure ? 1 : offWatched());
function scanSdr() {
  const d = BW.data, now = clockNow(); if (!SDR.scan || SDR.doing || !watching() || tape || !d) return;
  const on = d.places.filter(p => isOn(p) && p.busy < .7).sort((a, b) => b.level - a.level), here = on.find(sdrAt); if (here) SDR.heard = now;
  const go = p => sendSdr(heardAt(p), { off: p.sure ? 0 : offWatched(), scan: true });
  // the longer it lasts, the better its frequency is known. Then it can turn out to be the next channel
  if (here) { const by = !here.sure && channelsAt(SDR.to.f)?.[1]; if (by && Math.abs(heardAt(here) - SDR.to.f) > .65 * by) go(here); }
  else if (on.length && now - SDR.heard > STAYS) { SDR.heard = now; go(on[0]); }
}
async function setScan(on) {
  SDR.scan = on; SDR.heard = 0; showSdr(); if (!on) return;
  if (await readSdr()) return scanSdr(); SDR.scan = false; SDR.wish = { text: "Start the scanner", go: () => setScan(true) }; openSdr();
}

// ---------- setting it up ----------
function openSdr() { const box = $("sdrdlg"); if (!box.open) box.showModal(); fillSdr(); readSdr(); }
function fillSdr() {
  const { at, wish } = SDR, trouble = SDR.trouble === NONE ? "" : SDR.trouble, ready = at?.program && !SDR.trouble, box = $("sdrstate");
  box.className = "box " + (ready ? "good" : trouble ? "warn" : "do");
  box.textContent = ready ? `${at.program} answers.${at.freq ? ` It's at ${fmtF(at.freq)}${at.mode ? ", " + at.mode : ""}.` : ""}` : trouble ? trouble + "." : NONE + " yet. This window notices when one does.";
  $("sdrgo").hidden = !ready || !wish; if (wish) $("sdrgo").textContent = wish.text;
}
$("sdrgo").onclick = () => { const { go } = SDR.wish; SDR.wish = null; $("sdrdlg").close(); go(); };
$("sdrdlg").addEventListener("close", () => { SDR.wish = null; });
$("mk2sdr").onclick = markerToSdr; $("sdr2mk").onclick = markerFromSdr;
// wherever it shows, if there's something new
let toldSdr = "";
function showSdr() {
  if ($("ex-listen")?.matches(":active")) return setTimeout(showSdr, 200);   // not under a finger that's clicking
  const now = JSON.stringify([SDR, $("sdrdlg").open, sdrCardOpen()]); if (now === toldSdr) return; toldSdr = now;
  if ($("sdrdlg").open) fillSdr();
  for (const id of ["mk2sdr", "sdr2mk", "sdrsep"]) $(id).hidden = !localStorage.getItem("easyate_sdr");
  if (sdrCardOpen()) { renderListen(); renderFound(); } draw();
  const b = $("bw-scan"); if (b) b.checked = SDR.scan;
}
document.addEventListener("DOMContentLoaded", showSdr);
