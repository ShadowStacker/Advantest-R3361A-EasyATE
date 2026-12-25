// The terminal: everything sent to and received from the analyzer, explained, and a line to type commands.
// [code, what it does, kind, extra]   kind: f frequency, l level, t time, n number, "" no value
const CODES = [
  ["CF", "center frequency", "f"], ["SP", "span", "f"], ["FA", "start frequency", "f"], ["FB", "stop frequency", "f"], ["CS", "center step size", "f"],
  ["RE", "reference level", "l"], ["RL", "reference level", "l"], ["DD", "scale per division", "l", { q: ["10 dB/div", "5 dB/div", "2 dB/div", "1 dB/div", "0.5 dB/div", "0.2 dB/div", "0.1 dB/div"] }],
  ["AT", "input attenuator", "l"], ["AA", "input attenuator automatic", "", { q: ["manual", "automatic"] }],
  ["RB", "resolution bandwidth", "f"], ["BA", "RBW automatic", "", { q: ["manual", "automatic"] }],
  ["VB", "video bandwidth", "f"], ["VA", "VBW automatic", "", { q: ["manual", "automatic"] }],
  ["SW", "sweep time", "t"], ["AS", "sweep time automatic", "", { q: ["manual", "automatic"] }], ["AL", "everything automatic", ""], ["AC", "automatic: RBW, VBW, sweep time or attenuator, whichever was chosen last", ""],
  ["LS", "linear span", ""], ["FS", "full span", ""], ["ZS", "zero span (time view)", ""], ["LG", "log span", ""], ["SPM", "span mode", "?", { q: ["linear", "full", "log", "zero"] }],
  ["FR", "free run", ""], ["SI", "single sweep mode", ""], ["SR", "start a sweep", ""], ["SN", "normal sweep", ""], ["SM", "manual sweep: sweeps stop until you send SN", ""], ["SWM", "sweep mode", "?", { q: ["normal", "manual", "Δ marker", "window"] }],
  ["TM", "trigger", "?", { q: ["free run", "line", "video", "TV", "external", "single"] }],
  ["DTN", "detector: normal", ""], ["DTP", "detector: positive peak", ""], ["DTG", "detector: negative peak", ""], ["DTS", "detector: sample", ""], ["DM", "detector", "?", { q: ["normal", "positive peak", "negative peak", "sample"] }],
  ["PS", "peak search", ""], ["NXP", "next peak", ""], ["MC", "marker to center", ""], ["MFL", "marker frequency and level", "?"], ["MF", "marker frequency", "?f"], ["ML", "marker level", "?l"],
  ["SON", "sound on (PHONE jack)", ""], ["SOF", "sound off", ""], ["SAM", "sound: AM", ""], ["SFM", "sound: FM", ""], ["VX", "sound volume: loud", ""], ["VD", "sound volume: medium", ""], ["VN", "sound volume: quiet", ""],
  ["CLN", "30 MHz CAL signal on", "l"], ["CLF", "CAL signal off", ""], ["CL", "CAL signal", "?", { q: ["off", "on"] }],
  ["CLA", "run CAL ALL (takes minutes)", ""], ["CCN", "CAL CORR on", ""], ["CCF", "CAL CORR off", ""], ["CC", "CAL CORR", "?", { q: ["off", "on"] }], ["FCN", "FREQ CORR on", ""], ["FCF", "FREQ CORR off", ""], ["FC", "FREQ CORR", "?", { q: ["off", "on"] }],
  ["TGL", "tracking generator level", "l"], ["TGF", "tracking generator off", ""], ["TGA", "tracking generator frequency cal", ""], ["TG", "tracking generator on", "", { q: ["off", "on"] }],
  ["TBA", "read trace A (binary)", "?"], ["TBB", "read trace B (binary)", "?"], ["TAA", "read trace A (text)", "?"],
  ["IP", "preset to factory defaults", ""], ["TYP", "model", "?"], ["VER", "model, as a number", "?"], ["UN", "level unit", "?", { q: ["dBm", "dBmV", "dBµV", "dBµV emf", "dBpW", "dB", "V"] }], ["DV", "screen divisions", "?", { q: ["8", "12", "10"] }],
  ["FON", "frequency offset", "f"], ["RON", "level offset", "l"], ["DLN", "display line", "l"], ["PUN", "pause at the marker", "t"], ["AG", "average trace A", "n"], ["BG", "average trace B", "n"],
  ["MN", "marker on", "f", { q: ["off", "one", "two"] }], ["MO", "markers off", ""], ["MPM", "marker step size", "f"], ["XDB", "x dB down", "l"], ["XDL", "x dB down, left side", "l"], ["XDR", "x dB down, right side", "l"],
  ["NIM", "noise at the marker, in dBm for this bandwidth", "f"], ["NIU", "noise at the marker, in dBµV for this bandwidth", "f"], ["OBW", "occupied bandwidth, percentage", "n"],
  ["DX", "peak search: width", "n"], ["DY", "peak search: height", "n"], ["DV0", "8 divisions", ""], ["DV1", "12 divisions", ""],
  ["WN", "measuring window on", "", { q: ["off", "on"] }], ["WLX", "window: position", "f"], ["WLY", "window: height on the screen", "l"], ["WDX", "window: width", "f"], ["WDY", "window: height", "l"], ["WTF", "window: left edge", "f"], ["WPF", "window: right edge", "f"], ["WUL", "window: top", "l"], ["WLL", "window: bottom", "l"],
  ["TA", "trace A", "", { q: ["write", "view", "blank", "normalized", "A − display line", "A − B", "B − A"] }], ["TB", "trace B", "", { q: ["write", "view", "blank", "normalized", "B − display line"] }],
  ["CU", "knob right", ""], ["CD", "knob left", ""], ["FU", "knob right, fine", ""], ["FD", "knob left, fine", ""], ["UP", "one step up", ""], ["DN", "one step down", ""], ...[1, 2, 3, 4, 5, 6].map(n => ["SF" + n, "softkey " + n, ""]),
  ["RC", "recall: only from the front panel, which checks the analyzer's memory first", ""], ["RF", "recall, fast: writes to the calibration memory, so it isn't sent", ""], ["RN", "recall, normal: writes to the calibration memory, so it isn't sent", ""], ["SHRC", "save: only from the front panel, which checks the analyzer's memory first", ""], ...[1, 2, 3, 4, 5, 6].map(n => ["UR" + n, "USER softkey " + n, ""]), ["LOF", "no title", ""],
  ["GPL", "text on the screen", "?"], ["G0", "marker, place on the screen", "?"], ["G1", "second marker, place on the screen", "?"], ["G2", "display line, place on the screen", "?"],
  ["PRT", "the screen as dots, for a printer: the Screenshot button shows it", ""], ["PLT", "the screen as lines, for a pen plotter: the Screenshot button shows it", ""],
  ["DL4", "end replies with LF + EOI", ""], ["HD0", "no headers in replies", ""], ["S0", "service requests on", ""], ["S1", "service requests off", ""], ["S2", "clear status byte", ""],
];
for (const code in KEYNAMES) if (!CODES.some(c => c[0] === code)) CODES.push([code, KEYNAMES[code], ""]);   // the other keys of the front panel
const BYLEN = [...CODES].sort((a, b) => b[0].length - a[0].length);
const MULT = { GZ: 1e9, MZ: 1e6, KZ: 1e3, HZ: 1, SC: 1, MS: 1e-3, US: 1e-6 };
const FLAGS = ["UNCAL", "cal done", "sweep done", "average done", "", "syntax error", "service request", ""];
function explain(tx, rx) {
  if (tx === "++loc") return "front panel back to local";
  if (tx === "++spoll") { const b = parseInt(rx); return "status byte" + (isNaN(b) ? "" : b ? ": " + FLAGS.filter((x, i) => x && b >> i & 1).join(", ") : ": nothing to report"); }
  const place = tx.match(/^\$\s*RM[A-Z]*H([0-9A-F]+)$/i); if (place) { const at = parseInt(place[1], 16); return `read ${at < 0x100000 ? "firmware" : { 0x60: "settings memory", 0x68: "calibration memory" }[at >> 14] ?? "memory"}`; }
  const title = tx.match(/^LON\/(.*)\/$/i); if (title) return "title: " + title[1];
  const list = tx.match(/^(SH )?RC (\d) (GZ SF4)?/); if (list) return list[3] ? `protect channel ${list[2]}, or end that` : `${list[1] ? "save in" : "recall"} channel ${list[2]}`;
  const all = tx.split(/\s+/).map(w => {
    if (/^-?[\d.]+([A-Z]{2})?$/i.test(w)) return w;
    const u = w.toUpperCase(), c = BYLEN.find(c => u.startsWith(c[0])); if (!c) return u.endsWith("?") ? "" : "?";
    const [code, what, kind, x] = c, rest = u.slice(code.length);
    if (rest === "?") {
      if (code === "SM") return "careful: this switches manual sweep on. Send SN to undo";
      if (rx == null) return "ask: " + what;
      if (/^T[AB]$/.test(code)) return `${what}: ${x.q[rx[0]] ?? rx}${["", ", max hold", ", average"][rx[1]] ?? ""}`;
      const n = parseFloat(rx.replace(/\s/g, "")), v = x?.q ? x.q[n] : /f$/.test(kind) ? fmtF(n) : kind === "t" ? fmtT(n) : /l$/.test(kind) ? `${n} ${code === "AT" ? "dB" : "dBm"}` : null;
      if (code === "MFL") { const [f, l] = rx.split(",").map(s => parseFloat(s.replace(/\s/g, ""))); return `marker: ${fmtF(f)}, ${l} dBm`; }
      return what.replace(/ (automatic|on)$/, "") + (v != null ? ": " + v : "");
    }
    const m = rest.match(/^(-?[\d.]+)([A-Z]*)$/); if (!m) return what;
    const v = parseFloat(m[1]) * (MULT[m[2]] || 1);
    return `${what} → ${kind === "f" ? fmtF(v) : kind === "t" ? fmtT(v) : kind === "n" ? m[1] : v + (["RE", "CLN", "TGL", "DLN"].includes(code) ? " dBm" : " dB")}`;
  });
  return all.filter((t, i) => t !== all[i - 1]).map((t, i, list) => { const n = all.filter(x => x === t).length; return n > 1 && all.length - n + 1 === list.length ? `${t} × ${n}` : t; }).join("; ");
}
let tEntries = [], tLast = 0, tTimer = null, hist = JSON.parse(localStorage.getItem("easyate_hist") || "[]"), hpos = hist.length;
const clock = t => { const d = new Date(t); return d.toTimeString().slice(0, 8) + "." + String(d.getMilliseconds()).padStart(3, "0"); };
const meaning = e => e.mean ?? explain(e.tx, e.rx);
function tline(e) {
  const d = el("div", "tl"), out = el("span");
  if (e.err) out.append(el("span", "er", "✗ " + e.err)); else if (e.rx != null) out.append(el("span", "rx", "← " + (e.rx || "(no reply)")));
  const m = $("tmean").checked && !e.err && meaning(e);
  if (m) out.append(el("span", "mean", (out.childNodes.length ? "   " : "") + minus(m)));
  if (e.ms > 500) out.append(el("span", "mean", `   (${(e.ms / 1000).toFixed(1)} s)`));
  d.append(el("span", "tm", clock(e.t)), el("span", "src " + e.src, e.src), el("span", "tx", e.tx), out); return d;
}
function tadd(list) {
  if (!list.length) return;
  const box = $("tlines"), stick = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  tEntries.push(...list); box.append(...list.map(tline));
  if (tEntries.length > 3000) { const cut = tEntries.length - 2500; tEntries.splice(0, cut); for (let i = 0; i < cut; i++) box.firstChild.remove(); }
  if (stick) box.scrollTop = box.scrollHeight;
}
const termOpen = () => !$("term").hidden;
async function tpoll() {
  clearTimeout(tTimer);
  if (!termOpen()) return;
  try {
    const j = await fetch(`/api/console?since=${tLast}&all=${$("tall").checked ? 1 : 0}`).then(r => r.json());
    if (j.last < tLast) tLast = 0;   // the program was restarted
    else if (j.last > tLast) { tLast = j.last; tadd(j.entries); }
  } catch (e) { /* server down: keep what we have */ }
  clearTimeout(tTimer); tTimer = setTimeout(tpoll, 400);
}
function setTerm(on) {
  if (!on) putBack("term");
  $("term").hidden = !on; $("termbtn").classList.toggle("on", on); localStorage.setItem("easyate_term", on ? "1" : "");
  if (on) { tpoll(); suggest(); $("tlines").scrollTop = 1e9; $("raw").focus(); }
}
$("termbtn").onclick = () => setTerm(!termOpen()); $("termclose").onclick = () => setTerm(false);
$("tmean").onchange = () => { $("tlines").replaceChildren(...tEntries.map(tline)); $("tlines").scrollTop = 1e9; };
$("tall").onchange = tpoll;
$("tclear").onclick = () => { tEntries = []; $("tlines").replaceChildren(); };
async function saveLog() {
  const list = termOpen() ? tEntries : (await fetch("/api/console?since=0&all=0").then(r => r.json())).entries;
  download(new Blob([list.map(e => [new Date(e.t).toISOString(), e.src, e.tx, e.err ? "ERROR " + e.err : e.rx ?? "", meaning(e)].join("\t")).join("\n") + "\n"], { type: "text/plain" }), "log.txt");
}
$("tsave").onclick = saveLog;
$("thelp").onclick = () => tadd(CODES.map(([c, what, kind]) => ({
  t: Date.now(), src: "help", tx: c + (kind[0] === "?" ? "?" : kind === "f" ? "100MZ" : kind === "l" ? "-10DB" : kind === "t" ? "50MS" : kind === "n" ? "5GZ" : ""),
  mean: what + (kind[0] !== "?" && (kind || CODES.find(x => x[0] === c)[3]) ? `   (${c}? asks)` : "") })));
const matches = () => { const w = $("raw").value.toUpperCase().split(/\s+/).pop().replace("?", ""); return CODES.filter(c => c[0].startsWith(w) || w.length > 2 && c[1].toUpperCase().includes(w)); };
function suggest() {
  const text = $("raw").value.trim(), box = $("sugg"); box.replaceChildren();
  if (!text) { box.textContent = "Type a code, or a word like “span”. Commands end with a unit (GZ MZ KZ HZ, DB, SC MS US). Queries end with ?"; return; }
  if (/[\d?]/.test(text)) { box.textContent = minus(explain(text, null)); return; }
  matches().slice(0, 7).forEach((c, i) => box.append(i ? "   " : "", el("b", "", c[0]), " " + c[1]));
}
$("raw").addEventListener("input", suggest);
$("raw").addEventListener("keydown", async e => {
  const inp = $("raw");
  if (e.key === "Tab" && inp.value.trim() && !/[\d?]/.test(inp.value)) {
    const m = matches()[0]; if (m) { e.preventDefault(); inp.value = inp.value.replace(/\S*$/, m[0] + (m[2][0] === "?" ? "?" : "")); suggest(); } return;
  }
  if (e.key === "ArrowUp" || e.key === "ArrowDown") {
    e.preventDefault(); hpos = Math.max(0, Math.min(hist.length, hpos + (e.key === "ArrowUp" ? -1 : 1))); inp.value = hist[hpos] ?? ""; suggest(); return;
  }
  if (e.key !== "Enter") return;
  const text = inp.value.trim(); if (!text) return;
  hist = [...hist.filter(h => h !== text), text].slice(-100); hpos = hist.length; localStorage.setItem("easyate_hist", JSON.stringify(hist));
  inp.value = ""; suggest();
  try {
    const r = await api("/api/raw", { text });
    if (r.busy) { inp.value = text; return log(r.busy, true); }
    log(r.reply != null ? `${text} → ${r.reply}` : `sent ${text}`); tpoll(); refreshSettings();
  } catch (err) { log(err.message, true); tpoll(); }
});
