// The analyzer's front panel: its screen, live, and its keys to click. It's drawn after a photo of a real one, and
// positions are in that photo's pixels. What the keys and softkeys do is in panelkeys.js.
const FP = {
  menu: null, shift: false, typed: "", minus: false,
  fn: null, fnName: "",       // the function that takes a number now, and what the analyzer calls it
  picked: false,              // the last key chose one
  last: { "GN/GF": 0 },       // what was chosen last where the analyzer can't be asked: the number of the part
  now: {},                    // the last answer of /api/screen
  mute: false,                // the analyzer doesn't tell the text on its screen
  counts: {}, shownAs: {},    // traces A and B, and what they were (write, view, …) when they were read
  scale: null,                // start, stop, ref, dbdiv and ndiv of the last one
  queue: [], sending: false, at: 0, after: 0,   // keys on their way, when the last one was pressed, and a timer
  looping: false, angle: 0, note: "", noteTimer: 0,
  list: null, channel: null,  // the list of RECALL and SAVE, see channels.js, and the channel that was used last
};
const frontOpen = () => !$("front").hidden;

// ---------- drawing the panel ----------
const say = (x, y, text, size, cls = "", more = "") => `<text x="${x}" y="${y}" font-size="${size}" class="${cls}" ${more}>${text}</text>`;
const fitted = w => `textLength="${w}" lengthAdjust="spacingAndGlyphs"`;
const plate = (x, y, w, h) => `<rect class="frame" x="${x}" y="${y}" width="${w}" height="${h}" rx="7"/>`;
const part = (id, inner) => `<g class="part" data-k="${id}">${inner}</g>`;
// a key: [id, x, y, width, height, color, width of its text, or 0 for none]
const CAPS = [
  ["CF", 1178, 121, 130, 58, "tan", 102], ["SP", 1178, 201, 130, 58, "tan", 90], ["RE", 1178, 349, 130, 58, "tan", 86],
  ["FA", 1158, 282, 76, 45, "tan", 48], ["FB", 1251, 282, 76, 45, "tan", 41], ["CO", 1350, 282, 76, 45, "tan", 54], ["ME", 1350, 356, 76, 45, "tan", 46],
  ["TA", 1463, 141, 76, 45, "tan lamp", 16], ["TB", 1568, 141, 76, 45, "tan lamp", 14], ["LC", 1766, 141, 54, 45, "tan", 27],
  ["UR", 1463, 248, 76, 45, "tan", 42], ["RC", 1556, 248, 76, 45, "tan", 58], ["SH", 1650, 248, 76, 45, "blue lamp", 45], ["IP", 1766, 248, 54, 45, "gray", 0],
  ["MN", 1463, 356, 76, 45, "tan", 21], ["PS", 1556, 356, 76, 45, "tan", 42], ["MG", 1650, 356, 76, 45, "tan", 52], ["MO", 1743, 356, 76, 45, "tan", 27],
  ["DN", 1193, 689, 76, 45, "gray", 0], ["UP", 1302, 689, 76, 45, "gray", 0], ["TG", 376, 869, 77, 45, "gray lamp", 22],
  ..."789456123".split("").map((d, i) => [d, 1462 + 77 * (i % 3), 460 + 76.4 * Math.floor(i / 3), 54, 45, "gray", 14]),
  ["0", 1462, 689, 54, 45, "gray", 15], [".", 1539, 689, 54, 45, "gray", 5], ["BS", 1616, 689, 54, 45, "gray", 0],
  ["GZ", 1692, 460, 76, 45, "gray", 26], ["MZ", 1692, 536.4, 76, 45, "gray", 28], ["KZ", 1692, 612.8, 76, 45, "gray", 25], ["HZ", 1692, 689, 76, 45, "gray", 23],
];
const ARROW = "M0 -11 11 0H5V9H-5V0H-11Z";
function capSvg([id, x, y, w, h, look, textWidth]) {
  const color = look.split(" ")[0], cx = x + w / 2, cy = y + h / 2 - 2, big = h > 50, lamp = look.includes("lamp");
  const inner = textWidth ? say(cx + (lamp ? 6 : 0), cy + (lamp ? 10 : 7), FACE[id][0], /^[\d.]$/.test(id) ? 23 : 21, "legend " + color, fitted(textWidth))
    : id === "DN" || id === "UP" ? `<path class="arrow" transform="translate(${cx} ${cy + 1})${id === "DN" ? " rotate(180)" : ""}" d="${ARROW}"/>` : "";
  return `<g class="k" data-k="${id}"><rect class="hole" x="${x}" y="${y}" width="${w}" height="${h}" rx="3"/><g class="cap">
    <rect x="${x + 3}" y="${y + 3}" width="${w - 7}" height="${h - 7}" rx="3" fill="url(#fp-${color}-side)"/><rect x="${x + 5}" y="${y + 4}" width="${w - 11}" height="${h - (big ? 16 : 14)}" rx="3" fill="url(#fp-${color})"/>
    ${lamp ? `<rect class="led" x="${x + 9}" y="${y + 7}" width="15" height="7" rx="1"/>` : ""}${inner}</g></g>`;
}
const softSvg = n => {
  const y = 238 + 66.8 * n;
  return `<g class="k soft" data-k="S${n}"><rect class="hit" x="838" y="${y - 4}" width="108" height="66"/><g class="cap"><rect x="950" y="${y}" width="150" height="59" rx="3" fill="url(#fp-soft)"/>
    <path d="M1050 ${y}v59" stroke="#c9b06f"/><path d="M1054 ${y + 14}v32m9-32v32m9-32v32m9-32v32" stroke="#bfa564" stroke-width="2.5"/><path d="M951 ${y + 1.2}h148" stroke="#fff8dc" stroke-width="1.6"/></g></g>`;
};
const gradient = (id, a, b, more = "") => `<linearGradient id="fp-${id}" x1="0" y1="0" x2="0" y2="1" ${more}><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`;
const round = (id, ...stops) => `<radialGradient id="fp-${id}" cx=".4" cy=".34" r=".75">${stops.map(([at, c]) => `<stop offset="${at}" stop-color="${c}"/>`).join("")}</radialGradient>`;
const socket = (id, x, y) => part(id, `<circle cx="${x - 5}" cy="${y - 5}" r="52" fill="#131416"/><circle cx="${x}" cy="${y}" r="49" fill="url(#fp-metal)"/><circle cx="${x}" cy="${y}" r="47" fill="none" stroke="#77705f" stroke-width="3" stroke-dasharray="2.5 4"/>
  <circle cx="${x}" cy="${y}" r="38" fill="url(#fp-metal2)"/><circle cx="${x}" cy="${y}" r="27" fill="#24211c"/><circle cx="${x}" cy="${y}" r="13" fill="none" stroke="#a98d4b" stroke-width="4"/><circle cx="${x}" cy="${y}" r="4.5" fill="#d9ba6a"/>`);
const screw = (x, y) => `<circle cx="${x}" cy="${y}" r="17" fill="#26241f"/><circle cx="${x}" cy="${y}" r="13" fill="#4a4740"/><path d="M${x - 8} ${y - 5}l16 10M${x + 5} ${y - 8}l-10 16" stroke="#1b1915" stroke-width="4"/>`;
function faceSvg() {
  const blue = Object.entries({ TA: [1503, 127], TB: [1607, 127], LC: [1795, 127], UR: [1503, 234], RC: [1596, 234], 7: [1489, 451], 8: [1566, 451], 9: [1643, 451], 4: [1489, 527], 6: [1643, 527], 1: [1489, 604], 0: [1489, 680] });
  const units = [["+dBm", "dB"], ["−dBm", "sec"], ["mV", "ms"], ["µs"]];
  return `<svg viewBox="86 50 1824 956" aria-label="Front panel"><defs>
    ${gradient("case", "#f1f3f4", "#dfe2e4")}${gradient("rail", "#d9dcdd", "#c1c5c7")}${gradient("bezel", "#f1e0ac", "#e4cf92")}${gradient("recess", "#d9c483", "#efdda6")}${gradient("soft", "#f3e3b1", "#e2cc8d")}
    ${gradient("tan", "#dcc6a5", "#cdb48f")}${gradient("tan-side", "#e9d8bd", "#9f8762")}${gradient("gray", "#958781", "#7c6f69")}${gradient("gray-side", "#aa9d97", "#574c47")}${gradient("blue", "#237d9d", "#126384")}${gradient("blue-side", "#3f97b5", "#0a3f55")}
    ${round("metal", [0, "#fbf8f0"], [.55, "#b9b2a2"], [1, "#6d6759"])}${round("metal2", [0, "#8d8778"], [1, "#dcd6c6"])}${round("knob", [0, "#fcefc0"], [.75, "#efdb9c"], [1, "#d8c07a"])}${round("dimple", [0, "#d9c17c"], [1, "#fbf0c8"])}
    </defs>
    <rect x="90" y="55" width="1812" height="946" rx="14" fill="url(#fp-rail)"/><rect x="144" y="62" width="1704" height="936" rx="5" fill="url(#fp-case)" stroke="#aeb3b6"/>
    ${say(202, 112, "DRIVE", 15)}${part("drive", '<rect x="188" y="134" width="28" height="18" rx="3" fill="#6c7074"/><rect class="led" x="193" y="138" width="18" height="10" rx="2"/>')}
    ${say(201, 200, "MEMORY", 15)}${say(201, 217, "CARD", 15)}
    ${part("card", '<rect x="166" y="226" width="71" height="426" rx="3" fill="url(#fp-bezel)" stroke="#c5ae70"/><rect x="188" y="240" width="24" height="308" rx="2" fill="#17181b"/><rect x="186" y="560" width="25" height="70" rx="2" fill="#23252a"/>')}
    <rect x="263" y="90" width="867" height="655" rx="7" fill="url(#fp-bezel)" stroke="#c5ae70"/>
    <rect x="300" y="104" width="158" height="29" fill="#5b1c33"/>${say(379, 126, "ADVANTEST", 20, "maker", fitted(140))}
    <text id="fpmodel" x="476" y="129" font-size="25" class="left"></text>
    <rect x="318" y="147" width="650" height="543" rx="20" fill="url(#fp-recess)"/><rect x="984" y="232" width="123" height="407" rx="3" fill="#1a1813"/>${screw(1078, 139)}${screw(1078, 694)}
    <rect x="352" y="181" width="596" height="474" rx="17" fill="#0a0a0d"/>
    ${plate(1145, 90, 295, 327)}${say(1301, 110, "FUNCTION", 19)}${plate(1451, 90, 207, 107)}${say(1554, 110, "TRACE", 19)}${plate(1668, 90, 163, 107)}${say(1750, 110, "GP-IB", 19)}
    ${plate(1451, 205, 380, 102)}${plate(1451, 315, 380, 102)}${say(1645, 336, "MARKER", 19)}${plate(1145, 425, 686, 320)}${say(1418, 446, "DATA", 19)}
    ${say(1389, 144, "SWEEP", 15)}${part("sweep", '<circle cx="1389" cy="165" r="10" fill="#c9cccd"/><circle class="led" cx="1389" cy="165" r="7.5"/>')}
    ${say(1716, 144, "REMOTE", 15)}${part("remote", '<circle cx="1716" cy="165" r="10" fill="#c9cccd"/><circle class="led red" cx="1716" cy="165" r="7"/>')}
    ${say(1793, 240, "PRESET", 16)}${say(1643, 680, "BK SP", 16)}${say(1730, 680, "ENTER", 16)}
    ${blue.map(([id, [x, y]]) => say(x, y, FACE[id][2], 16, "blue", `data-blue="${id}"`)).join("")}
    ${units.map((u, i) => `<rect x="1768" y="${462 + 76.4 * i}" width="54" height="40" fill="#ddd3c6"/>` + u.map((t, j) => say(1773, 478 + 76.4 * i + 16 * j, t, 14.5, "left unit")).join("")).join("")}
    ${CAPS.map(capSvg).join("")}${[0, 1, 2, 3, 4, 5].map(softSvg).join("")}
    <g class="k" data-k="knob"><circle cx="1285" cy="558" r="97" fill="#0001"/><circle cx="1288" cy="553" r="95" fill="#d2bb78"/><circle cx="1288" cy="553" r="92" fill="none" stroke="#b69c59" stroke-width="5" stroke-dasharray="2 4.42"/><circle cx="1288" cy="551" r="89" fill="url(#fp-knob)"/>
      <g id="fpdial"><circle cx="1346" cy="548" r="28" fill="url(#fp-dimple)" stroke="#d2ba74"/></g></g>
    ${say(255, 832, "POWER", 18)}${say(223, 854, "OFF", 14)}${say(291, 854, "ON", 14)}
    ${part("power", '<rect x="198" y="861" width="114" height="80" rx="4" fill="#26282c"/><rect x="211" y="873" width="88" height="56" rx="2" fill="#0e1013"/><path d="M211 875q44 12 88 0v52q-44-9-88 0z" fill="#1b2027"/><path d="M212 875q44 12 86 0" stroke="#4b535e" fill="none" stroke-width="2"/>')}
    <path class="frame" d="M440 801H363a7 7 0 0 0-7 7V967a7 7 0 0 0 7 7H703a7 7 0 0 0 7-7V808a7 7 0 0 0-7-7H632"/>${say(536, 808, "TG OUTPUT 50Ω", 18)}${socket("tgout", 611, 897)}
    ${say(839, 829, "INTENSITY", 15)}${part("intensity", '<circle cx="839" cy="891" r="30" fill="#26241f"/><circle cx="839" cy="891" r="26" fill="none" stroke="#d9c078" stroke-width="7" stroke-dasharray="7 3"/><circle cx="839" cy="891" r="20" fill="#3a322b"/>')}
    ${say(1026, 829, "PROBE", 15)}${say(1026, 846, "POWER", 15)}${part("probe", '<circle cx="1024" cy="891" r="32" fill="#34363a"/><circle cx="1026" cy="892" r="25" fill="#0e0f11" stroke="#c3c7cb" stroke-width="5"/><circle cx="1020" cy="886" r="3.6" fill="#c5a75c"/><circle cx="1033" cy="886" r="3.6" fill="#c5a75c"/><path d="M1016 899h20" stroke="#3b3e43" stroke-width="5"/>')}
    ${say(1176, 829, "PHONE", 15)}${part("phone", '<circle cx="1174" cy="891" r="26" fill="#2d2f33"/><circle cx="1175" cy="892" r="16" fill="#0d0e10" stroke="#a9adb1" stroke-width="6"/><circle cx="1175" cy="892" r="5" fill="#3f4247"/>')}
    <path class="frame" d="M1622 802h-88a7 7 0 0 0-7 7V968a7 7 0 0 0 7 7h286a7 7 0 0 0 7-7V809a7 7 0 0 0-7-7h-64"/>${say(1689, 809, "INPUT 50Ω", 18)}${socket("input", 1704, 897)}
    ${say(1540, 951, "+25dBm MAX", 16, "left red")}${say(1540, 967, "±50VDC MAX", 16, "left red")}
  </svg>`;
}

// ---------- drawing its screen ----------
const TUBE = "#16161c", AMBER = "#ffae1f", BEAM = "#ffd23a", ETCHED = "#b86d24";
const letterX = c => 16.7 + 8.63 * c, lineY = r => 41.6 + 16.87 * r, ENTRYWIDTH = 20;   // the function that takes a number has 20 letters in lines 5 and 6
const FIELD = { x: 106.3, y: 76, w: 376.4, h: 337.5 };   // where the traces are
let frontQueued = false;
function paintFront() {
  if (frontQueued || !frontOpen()) return; frontQueued = true;
  $("fpscreen").ownerDocument.defaultView.requestAnimationFrame(() => {
    frontQueued = false; const cv = $("fpscreen"), r = cv.getBoundingClientRect(), d = cv.ownerDocument.defaultView.devicePixelRatio || 1, w = Math.round(r.width * d), h = Math.round(r.height * d);
    if (!w || !h) return;
    if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
    const c = cv.getContext("2d"); c.setTransform(w / 590, 0, 0, h / 468, 0, 0); paintTube(c); showLamps();
  });
}
const visible = t => !!FP.now.text && !new RegExp(t + "_blank").test(FP.now.text[1]);
function paintTube(c) {
  const F = FIELD, N = nowS().ndiv || 8, X = i => F.x + F.w * i / LAST, Y = v => F.y + F.h * (1 - v / 400);
  c.fillStyle = TUBE; c.fillRect(0, 0, 590, 468); c.lineWidth = 1;
  if (!FP.last["GN/GF"]) {
    c.strokeStyle = ETCHED; c.setLineDash([1.5, 1.5]); c.beginPath();
    for (let i = 1; i < 10; i++) { c.moveTo(F.x + F.w * i / 10, F.y); c.lineTo(F.x + F.w * i / 10, F.y + F.h); }
    for (let i = 1; i < N; i++) { c.moveTo(F.x, F.y + F.h * i / N); c.lineTo(F.x + F.w, F.y + F.h * i / N); }
    c.stroke(); c.setLineDash([]);
  }
  c.strokeStyle = AMBER; c.strokeRect(F.x, F.y, F.w, F.h);
  c.save(); c.beginPath(); c.rect(F.x, F.y - 8, F.w, F.h + 9); c.clip(); c.lineJoin = "round"; c.strokeStyle = BEAM; c.lineWidth = 1.1;
  for (const t of "BA") if (visible(t) && FP.counts[t]) { c.beginPath(); FP.counts[t].forEach((v, i) => c.lineTo(X(i), Y(v))); c.stroke(); }
  const W = FP.now.window, s = FP.scale;   // the measuring window
  if (W && s?.dbdiv) {
    const at = f => X(LAST * (nowS().span_mode === "log" ? Math.log(f / s.start) / Math.log(s.stop / s.start) : (f - s.start) / (s.stop - s.start))), high = v => Y(400 + 400 * (v - s.ref) / (s.dbdiv * s.ndiv));
    c.strokeRect(at(W[0]), high(W[2]), at(W[1]) - at(W[0]), high(W[3]) - high(W[2]));
  }
  if (FP.now.line != null) { c.beginPath(); c.moveTo(F.x, Y(FP.now.line)); c.lineTo(F.x + F.w, Y(FP.now.line)); c.stroke(); }
  c.restore(); c.save(); c.beginPath(); c.rect(F.x, F.y - 8, F.w, F.h + 15); c.clip(); c.strokeStyle = BEAM; c.lineWidth = 1.1;   // a marker on the bottom line is whole
  (FP.now.marks || []).forEach(([x, y], i) => { c.beginPath(); c.moveTo(X(x), Y(y) - 6); c.lineTo(X(x) + 5, Y(y)); c.lineTo(X(x), Y(y) + 6); c.lineTo(X(x) - 5, Y(y)); c.closePath(); c.save(); c.strokeStyle = TUBE; c.lineWidth = 5; c.stroke(); c.restore(); c.fillStyle = i ? TUBE : BEAM; c.fill(); c.stroke(); });   // the dark edge sets it off from noise
  c.restore();

  c.font = '600 14.4px ui-monospace, "Cascadia Mono", Menlo, Consolas, "DejaVu Sans Mono", monospace'; c.textAlign = "center"; c.textBaseline = "middle";
  // `reverse`: for what's chosen. Text covers the grid and the traces, as on the analyzer's own screen
  const write = (row, col, text, reverse, color = AMBER) => {
    const x = letterX(col), y = lineY(row), w = 8.63 * text.length;
    if (reverse || row > 1 && row < 23 && col > 9 && col < 54) { c.fillStyle = reverse ? AMBER : TUBE; c.globalAlpha = reverse ? 1 : .82; c.fillRect(x - 1, y - 8, w + 2, 15.5); c.globalAlpha = 1; }
    c.fillStyle = reverse ? TUBE : color;
    [...text].forEach((ch, i) => ch !== " " && c.fillText(ch, x + 8.63 * (i + .5), y + .5));
  };
  const entry = entryText(), rows = FP.now.text || [];
  rows.forEach((text, row) => {
    if ((entry || listing()) && (row === 5 || row === 6)) text = " ".repeat(ENTRYWIDTH) + text.slice(ENTRYWIDTH);
    text = text.replace(/([AB]-(?:A|B|DL)) ([AB])(?!\S)/, "$1→$2").replace("V/ Hz", "V/√Hz");   // they have no letter for these
    for (const m of text.matchAll(/\S+( \S+)*/g)) write(row, m.index, m[0]);
    if (row !== 1 && row < 17) return;
    for (const m of text.matchAll(/\b(ATT|RBW|VBW|SWP)\b/g)) {   // underlined when it's set by hand, as on the analyzer
      if (nowS()[{ ATT: "att", RBW: "rbw", VBW: "vbw", SWP: "sweep" }[m[1]] + "_auto"] !== false) continue;
      const k = c.getTransform().d, whole = v => Math.max(1, Math.round(v * k)) / k;   // on whole pixels, or it's blurred
      c.fillStyle = AMBER; c.fillRect(letterX(m.index), whole(lineY(row) + 7.3), 8.63 * 3, whole(1.2));
    }
  });
  if (entry) { write(5, 2, entry[0]); write(6, 2, entry[1]); }

  const menu = SOFT[FP.menu]; if (menu) write(0, 55, menu[0]);
  menu?.[1].forEach((s, n) => {
    if (!s) return;
    const on = chosen(s), lines = s[0].split("|"), mine = s[2].split(/[ >]/)[0] === FP.fn;
    let k = 0;
    lines.forEach((line, j) => {
      const row = 2 + 4 * n + j;
      if (typeof on !== "number" || !line.includes("/")) {
        if (byHandNow(s)) c.strokeRect(letterX(55) - 2.5, lineY(row) - 9.5, 8.63 * line.length + 5, 18.5);
        return write(row, 55, line, on === true || mine && typeof on !== "number");
      }
      let col = 55;   // of ON/OFF, only the one that's true
      line.split("/").forEach((word, i) => { if (i) write(row, col++, "/"); if (word) write(row, col, word, k++ === on); col += word.length; });
    });
  });
  if (listing()) paintList(c, write);
  const box = FP.note || busyMsg || trouble;
  if (box) {   // over the list, it covers whole lines
    const over = listing(), [col, wide] = over ? LISTAT : [8, 40], lines = box.split("\n").flatMap(t => wrap(t, Math.floor(wide) - 3)), end = lineY(3 + lines.length), y = over ? LISTTOP : lineY(3) - 12;
    paintWindow(c, col, wide, y, over ? Math.max(lineY(7), end + 9) : end + 14);
    lines.forEach((t, i) => write(4 + i, Math.round(col + (wide - t.length) / 2), t));
  }
}
function paintWindow(c, col, wide, top, end) {
  const of = [letterX(col), top, 8.63 * wide]; c.lineWidth = 1.2;
  c.fillStyle = TUBE; c.fillRect(...of, end - top); c.strokeStyle = c.fillStyle = AMBER; c.strokeRect(...of, end - top); c.fillRect(...of, 7);
}
const wrap = (text, wide) => text.split(" ").reduce((all, w) => { const last = all[all.length - 1]; if (last && (last + " " + w).length <= wide) all[all.length - 1] += " " + w; else all.push(w); return all; }, []);
// a number that's being typed, and what it's for
function entryText() {
  if (!FP.typed && !FP.minus) return null;
  return [FP.fnName || "", "  " + (FP.minus ? "-" : "") + FP.typed + "_"];
}
function showLamps() {
  const s = nowS(), on = { TA: visible("A"), TB: visible("B"), SH: FP.shift, TG: FP.now.state?.TG ? FP.now.state.TG === "1" : s.tg_on, sweep: !trouble && !!s.trigger && s.trigger !== "single", remote: polling() && !turbo.fast || s.auto_local === false };
  for (const k in on) keyEl(k)?.classList.toggle("on", !!on[k]);
  $("front").classList.toggle("shifted", FP.shift); $("front").classList.toggle("listing", listing());
  const name = `${s.model || "R3361"} SPECTRUM ANALYZER`; if ($("fpmodel").dataset.for !== name) { $("fpmodel").dataset.for = name; $("fpmodel").innerHTML = `${name} <tspan font-size="18" dx="6">9kHz-${maxHz() / 1e9}GHz</tspan>`; }
}
const keyEl = id => $("front").querySelector(`[data-k="${id}"]`);

// ---------- which softkeys are chosen ----------
// yes or no, or for softkeys that take turns the number of the part that's true. null: the analyzer can't be asked
function chosen([, , cmd, state]) {
  const codes = codesOf(cmd), turns = codes.includes("/");
  if (!state) return turns ? FP.last[codes] ?? null : null;
  const [, not, name, at, want] = state.match(/^([!#]?)(\w+?)(?::(\d))?(?:=(\d))?$/), answer = FP.now.state?.[name];
  if (answer == null || not === "#") return null;
  const v = parseInt(at || /^T[AB]$/.test(name) ? answer[at || 0] : answer);
  if (want == null) return not ? 1 - v : v;
  return turns ? +(v !== +want) : v === +want;
}
const byHandNow = ([, , , state]) => state?.[0] === "#" && parseInt(FP.now.state?.[state.slice(1)]) === 0;
const asks = () => [...new Set([...(SOFT[FP.menu]?.[1] || []).filter(s => s && s[3]).map(s => s[3].match(/[A-Z]+/)[0]), ...(FP.mute ? ["TA", "TB"] : [])])].join();

// ---------- pressing keys ----------
// Keys go out one after the other. What the screen shows afterwards is read after the last one.
const STEPS = ["UP", "DN", "CU", "CD", "FU", "FD"];
function sendKeys(code) {
  if (atWork()) return notice($("log").textContent);
  leavePast(); FP.at = performance.now(); FP.queue.push(code); if (!FP.sending) pumpKeys();
}
async function pumpKeys() {
  FP.sending = true;
  for (let n = 0; FP.queue.length; n++) {
    const keys = FP.queue.shift(), before = n ? null : FP.now.marks;
    try {
      if (S.explore?.listening && !/^(V[XDN]|SON|SOF|SAM|SFM)$/.test(keys)) await stopListen();
      const r = await api("/api/key", FP.queue.length ? { keys } : { keys, ask: asks() });
      if (r.busy) throw new Error(r.busy);
      if (r.state) gotScreen(r, keys, before);
    } catch (e) { FP.queue = []; notice(e.message); }   // what was pressed after it was meant for what it does
    if (termOpen()) tpoll();
  }
  FP.sending = false; paintFront();
  clearTimeout(FP.after); FP.after = setTimeout(async () => { if (FP.sending) return; await refreshSettings(); if (!running) grab().catch(() => {}); }, 250);
}
// `keys`: what was just pressed, if this is the answer to that. `before`: where the markers were then
function gotScreen(r, keys, before) {
  FP.mute = !r.text; if (FP.mute) r.text = ownText(r.state);
  FP.now = r; paintFront();
  if (FP.queue.length) return;   // another key was pressed since then, and what that one chose counts
  // What takes a number now: the analyzer's own word counts. If that's one I don't know, it's what was clicked
  const name = (r.text?.[5] || "").slice(0, ENTRYWIDTH).trim(), codes = ENTRY[name.split("(")[0]]?.split(" ");
  if (codes) { if (!codes.includes(FP.fn)) FP.fn = codes[0]; } else if (name !== FP.fnName && !(keys && FP.picked)) FP.fn = null;
  FP.fnName = name; const why = keys && nothingDone(keys, before); if (why) notice(why);
}
// The analyzer often keeps quiet when a key can't do anything
function nothingDone(keys, before) {
  if (/^(CF|SP|FA|FB)(?![A-Z])/.test(keys) && !FP.fnName) return parseInt(FP.now.state.SPM) === 3 ? "In zero span, the span is always 0. To change it, choose LINEAR SPAN first." : "Full span always shows everything. To change the range, click FREQ SPAN, then LINEAR SPAN.";
  const sweep = parseInt(FP.now.state.SWM);
  if (sweep === 1 && /^(SDM|SDW|PUN)$/.test(keys)) return "Not in manual sweep. Choose NORMAL SWEEP first.";
  if (sweep === 0 && keys === "SDM" || /^(DS|M1|M3|ADJ|ADG)$/.test(keys) && !(FP.now.marks?.length > 1)) return "That needs two markers. Click ON under MARKER, then the softkey ∆ MKR.";
  const peak = { NXP: "lower peak", NXR: "peak on the right", NXL: "peak on the left", NXM: "dip" }[keys];
  if (peak && before?.length && FP.now.marks?.[0]?.[0] === before[0][0]) return `There's no other ${peak}. How far one must stand out to count is set with ∆X/∆Y (PEAK, NEXT MENU).`;
}
// the same text put together from the settings, for analyzers that don't tell theirs
function ownText(state) {
  const S = nowS(); if (S.att == null) return [];
  const rows = Array(24).fill(""), put = (row, col, text) => { rows[row] = rows[row].padEnd(col) + text; }, as = t => ["write", "view", "blank"][state["T" + t]?.[0] ?? (t === "B" ? 2 : 0)] ?? "write";
  put(1, 2, `REF ${SHOW.ref(S.ref ?? 0)}`); put(1, 26, `ATT ${S.att} dB`); put(1, 39, `A_${as("A")} B_${as("B")}`); put(2, 2, `${S.dbdiv ?? 10}dB/`);
  const names = { CENTER: "center", SPAN: "span", START: "start", STOP: "stop", RBW: "rbw", VBW: "vbw", SWP: "sweep", ATT: "att" }, name = Object.keys(names).find(n => ENTRY[n] === FP.fn);
  if (name) { put(5, 2, name); put(6, 3, SHOW[names[name]](S[names[name]])); }
  ["RBW", "VBW", "SWP"].forEach((n, i) => { put(17 + 2 * i, 2, n); put(18 + 2 * i, 3, SHOW[names[n]](S[names[n]])); });
  const ends = /^F[AB]$/.test(FP.fn); put(23, 10, ends ? "START " + fmtF(S.start) : "CENTER " + fmtF(S.center)); put(23, 39, ends ? "STOP " + fmtF(S.stop) : "SPAN " + fmtF(S.span));
  return rows;
}
// Something to tell, in a window on the screen like the analyzer's own warnings
function notice(text) {
  clearTimeout(FP.noteTimer); FP.note = text; if (text) FP.noteTimer = setTimeout(() => { FP.note = ""; paintFront(); }, 7000); paintFront();
}
const kindOf = code => CODES.find(c => c[0] === code)?.[2] || "";   // f, l, t, n: what kind of number it takes
const MARKING = ["MK", "MT", "MN", "PS", "NXP", "NXR", "NXL", "NMM", "MIS", "NXM"];
function choose(code) {
  FP.picked = MARKING.includes(code) || "fltn".includes(kindOf(code) || "-");
  if (FP.picked) { FP.fn = MARKING.includes(code) ? "MN" : code; FP.fnName = Object.keys(ENTRY).find(n => ENTRY[n].split(" ").includes(FP.fn)) ?? ""; }
  FP.typed = ""; FP.minus = false; sendKeys(code);
}
function pressKey(id) {
  notice("");
  if (/^S\d$/.test(id)) return pressSoft(SOFT[FP.menu]?.[1][id[1]]);
  if (id === "SH") { FP.shift = !FP.shift; return paintFront(); }
  if (listing() && (FP.shift || !/^[\d.]$/.test(id) && ![...UNITKEYS, ...STEPS, "BS"].includes(id))) FP.menu = null;   // any other key closes the list
  if (FP.shift) { FP.shift = false; return FACE[id][2] ? SHIFTED[id]() : notice("There's no blue function on this key."); }
  if (/^[\d.]$/.test(id)) return typeKey(id);
  if (UNITKEYS.includes(id)) return endNumber(id);
  if (id === "BS") { if (FP.typed) FP.typed = FP.typed.slice(0, -1); else FP.minus = false; return paintFront(); }
  if (STEPS.includes(id)) return turnBy(id, 1);
  if (id === "LC") return lockOut();
  if (id === "IP") return preset(windowOf());
  if (id === "TG" && S.model && S.tg == null) return notice("This analyzer has no tracking generator.");
  if (id === "RC") return openList(false);
  if (id === "UR") return byHand("USER");
  FP.menu = id === "MO" ? null : id; choose(id);
}
function pressSoft(s) {
  if (!s) return;
  const [, , cmd] = s;
  if (cmd.startsWith("!")) return SPECIAL[cmd.slice(1)](s);
  const codes = codesOf(cmd), to = cmd.split(">")[1];
  if (codes) {
    const all = codes.split("/"), now = all.length > 1 ? chosen(s) : null, i = now == null ? 0 : (now + 1) % all.length;
    if (all.length > 1) FP.last[codes] = i;
    choose(all[i]);
  }
  if (to) FP.menu = to;
  paintFront();
}
const windowOf = () => $("front").ownerDocument.defaultView;
const SHIFTED = {
  TA: () => choose("AI"), TB: () => choose("BI"), LC: () => notice(`The GPIB address is ${S.addr}. Changing it would cut this connection.`),
  UR: () => byHand("DEFINE"), RC: () => openList(true), 4: () => byHand("MEM CD"), 8: () => notice("Plots need this cable for the plotter. Use File, Save picture instead."),
  0: () => { FP.menu = "SH0"; choose("WN"); }, 1: () => showMenu("SH1"), 6: () => showMenu("SH6"), 7: () => showMenu("SH7"),
  9: async () => {
    const text = await askText("A title for the top line of the screen\n\n49 letters at most. Empty: no title.", "Show it", (FP.now.text?.[0] ?? "").trim(), 49, windowOf());
    if (text != null) sendKeys(text.trim() ? `LON/${text.replace(/[/?]/g, " ").trim()}/` : "LOF");
  },
};
const SPECIAL = {
  sign: () => { FP.minus = !FP.minus; paintFront(); },
  auto: () => { FP.picked = false; sendKeys({ RB: "BA", VB: "VA", SW: "AS", AT: "AA" }[FP.fn] ?? "AC"); },
  run: () => { if (running) sendKeys("FR"); else toggleRun(); },
  single: () => { FP.fn = null; singleSweep(); }, wizard: () => showPanel("wiz"), hand: s => byHand(keyText(s[0])),
  recall: () => recallChannel(), save: () => saveChannel(), protect: () => protectChannel(), stored: () => openSaved(FP.list.save, windowOf()),
};
const showMenu = id => { FP.menu = id; FP.typed = ""; FP.minus = false; paintFront(); };
// While a window is open on the analyzer, it takes no commands, and the next one can make it hang
const byHand = name => notice(`${name} works with the analyzer's own keys only. Click LCL here first, then use them. If that opens a window on the analyzer, close it there before you go on here.`);
function lockOut() {
  if (running) toggleRun().then(() => log("Paused, so that the analyzer's own keys work. Click Run to carry on."));
  else log("The analyzer's own keys work now. Click Run to carry on.");
}
const resetFront = () => Object.assign(FP, { menu: null, fn: null, typed: "", minus: false, last: { "GN/GF": 0 } });   // after a preset

// ---------- numbers and the knob ----------
const UNITKEYS = ["GZ", "MZ", "KZ", "HZ"];
const ENDS = { f: { GZ: "GZ", MZ: "MZ", KZ: "KZ", HZ: "HZ" }, l: { GZ: "DB", MZ: "-DB", KZ: "MV" }, t: { MZ: "SC", KZ: "MS", HZ: "US" }, n: { GZ: "GZ", MZ: "GZ", KZ: "GZ", HZ: "GZ" } };
function typeKey(d) {
  if (listing()) return d === "." ? null : chooseChannel(+d);
  if (!FP.fn) notice("Choose what the number is for first, for example CENTER FREQ.");
  else if (FP.typed.length < 12 && !(d === "." && FP.typed.includes("."))) FP.typed += d;
  paintFront();
}
const entryKind = () => nowS().span === 0 && FP.fn === "MN" ? "t" : kindOf(FP.fn);
function endNumber(unit) {
  if (!FP.typed || !FP.fn) return;
  const end = ENDS[entryKind()]?.[unit]; if (!end) return notice(`${FACE[unit][0]} doesn't fit ${FP.fnName || "this"}.`);
  const minus = FP.minus !== end.startsWith("-"), number = (minus ? "-" : "") + FP.typed + end.replace("-", "");
  FP.typed = ""; FP.minus = false;
  // AG16GZ would be AG1 and 6GZ, because AG1 is a code as well. OBW measures with another percentage only when it's pressed again
  sendKeys(/^[AB]G$/.test(FP.fn) ? `${FP.fn} ${number}` : FP.fn === "OBW" ? `OBW${number} OBW` : FP.fn + number);
}
function turnBy(step, n) {
  if (listing()) return chooseChannel(FP.list.at + (["UP", "CD", "FD"].includes(step) ? -n : n));   // the knob to the right goes down the list
  if (!FP.fn && !FP.fnName) return notice("Choose what to change first, for example CENTER FREQ.");
  FP.typed = ""; FP.minus = false;
  // the function goes first, in case something else was set in the meantime
  const lead = FP.fn ? [FP.fn] : [], steps = Array(n).fill(step), last = FP.queue[FP.queue.length - 1]?.split(" ") ?? [];
  const follows = STEPS.includes(last[last.length - 1]) && last.filter(w => !STEPS.includes(w)).join() === lead.join();
  if (!follows) sendKeys([...lead, ...steps].join(" "));
  else if (last.length < 13) FP.queue[FP.queue.length - 1] = [...last, ...steps].join(" ");   // no more than it can follow
}

// ---------- reading its screen ----------
async function readFront() {
  if (FP.sending) return;
  const r = await api("/api/screen?ask=" + asks());
  if (r.busy || FP.sending) return;
  gotScreen(r);
  // the plot reads one trace all the time. Get the other one as well if the analyzer shows it
  for (const t of "AB") {
    const as = r.text?.[1]?.match(new RegExp(t + "_(\\w+)"))?.[1];
    if (!visible(t) || t === $("which").value && running || as === "view" && FP.shownAs[t] === as) continue;
    const j = await api("/api/trace?which=" + t); if (j.counts) { frontTrace(t, j); FP.shownAs[t] = as; }
  }
}
// while the picture is paused, only when something has changed
const followFront = () => { if (frontOpen()) readFront().catch(() => {}); };
function frontTrace(t, j) { FP.counts[t] = j.counts; FP.shownAs[t] = null; FP.scale = j; if (frontOpen()) paintFront(); }
async function frontLoop() {
  if (FP.looping) return; FP.looping = true;
  for (let first = true; frontOpen(); first = false) {
    if (first || polling()) try { await readFront(); } catch (e) { /* the plot says what's wrong */ }
    await rest(FP.now.marks?.length || performance.now() - FP.at < 5000 ? 300 : 900);   // the text rarely changes by itself, but the marker's level does
  }
  FP.looping = false;
}
function showFront(on) {
  if (!on) { putBack("front"); if (listing()) FP.menu = null; }
  $("front").hidden = !on; $("frontbtn").classList.toggle("on", on); localStorage.setItem("easyate_front", on ? "1" : ""); placeFront();
  if (on) { paintFront(); frontLoop(); } else draw();
}
// it takes the plot's place, unless it's in its own window
function placeFront() { document.body.classList.toggle("fronted", frontOpen() && !away.front); showHint(); paintFront(); }
// For everything that happens in the plot: brings it back. If it's something to switch on that is on already, that's all
const inPlot = (run, on) => () => { const hidden = frontOpen() && !away.front; if (hidden) showFront(false); if (!hidden || !on?.()) return run(); };

// ---------- mouse, wheel and tooltips ----------
$("fpface").insertAdjacentHTML("afterbegin", faceSvg());
new ResizeObserver(paintFront).observe($("fpscreen"));
$("frontbtn").onclick = () => showFront(!frontOpen()); $("frontclose").onclick = () => showFront(false);
{
  const face = $("fpface"), idAt = e => e.target.closest?.("[data-k]")?.dataset.k, center = () => { const r = keyEl("knob").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
  let grip = null, wheel = 0, tipTimer = 0;
  const angleOf = e => { const [x, y] = center(); return Math.atan2(e.clientY - y, e.clientX - x) * 180 / Math.PI; };
  const turned = deg => { FP.angle += deg; $("fpdial").setAttribute("transform", `rotate(${FP.angle} 1288 551)`); };
  face.addEventListener("click", e => { const id = idAt(e); if (FACE[id] || /^S\d$/.test(id)) pressKey(id); });
  face.addEventListener("pointerdown", e => { if (idAt(e) !== "knob" || e.button) return; hideTip(); face.setPointerCapture(e.pointerId); grip = { at: angleOf(e), rest: 0 }; });
  face.addEventListener("pointermove", e => {
    if (!grip) return;
    const a = angleOf(e), by = (a - grip.at + 540) % 360 - 180; grip.at = a; grip.rest += by; turned(by);
    const n = Math.trunc(grip.rest / 15); if (n) { grip.rest -= 15 * n; turnBy((e.shiftKey ? "F" : "C") + (n > 0 ? "U" : "D"), Math.abs(n)); }
  });
  for (const end of ["pointerup", "pointercancel"]) face.addEventListener(end, () => { grip = null; });
  face.addEventListener("wheel", e => {
    if (idAt(e) !== "knob") return; e.preventDefault();
    wheel -= (e.deltaY || e.deltaX) * (e.deltaMode ? 33 : 1); const n = Math.trunc(wheel / 50); if (!n) return;   // Shift makes some browsers scroll sideways
    wheel -= 50 * n; hideTip(); turned(15 * Math.sign(n)); turnBy((e.shiftKey ? "F" : "C") + (n > 0 ? "U" : "D"), 1);
  }, { passive: false });
  // tooltips: after a moment on the first key, at once on the next ones
  const tip = $("fptip"), hideTip = () => { clearTimeout(tipTimer); tip.hidden = true; };
  let over = null;
  face.addEventListener("pointerover", e => {
    const id = idAt(e); if (id === over || e.pointerType === "touch") return;
    over = id; clearTimeout(tipTimer); if (!id) { tipTimer = setTimeout(hideTip, 80); return; }
    tipTimer = setTimeout(() => showTip(id), tip.hidden ? 450 : 60);
  });
  face.addEventListener("pointerleave", () => { over = null; hideTip(); });
  face.addEventListener("pointerdown", hideTip);
}
function tipText(id) {
  if (/^S\d$/.test(id)) {
    const s = SOFT[FP.menu]?.[1][id[1]]; if (!s) return ["Softkey", "Does what the screen shows beside it. That's nothing right now."];
    const codes = codesOf(s[2]); return [keyText(s[0]), s[1], codes.includes(" ") ? "" : codes.replace(/\//g, " / ")];
  }
  if (PARTS[id]) return PARTS[id];
  const [name, text, blue, blueText] = FACE[id], digit = /^[\d.]$/.test(id);
  return [name, text || "Type a number, then click a unit.", digit || id === "LC" ? "" : id, blue, blueText];
}
function showTip(id) {
  const [name, text, code, blue, blueText] = tipText(id), tip = $("fptip"), head = el("b", "", name); if (code) head.append(el("code", "", code));
  tip.replaceChildren(head, el("p", "", text)); if (blue) { const p = el("p", "blue"); p.append(el("b", "", "SHIFT, " + blue), " " + blueText); tip.append(p); }
  tip.hidden = false;
  const box = $("fpface").parentNode.getBoundingClientRect(), k = keyEl(id).querySelector(".cap, circle, rect").getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight;
  const below = k.bottom + 8 + h <= box.bottom;
  tip.style.left = clamp(k.left + k.width / 2 - w / 2, box.left + 4, box.right - w - 4) - box.left + "px"; tip.style.top = (below ? k.bottom + 8 : Math.max(box.top + 4, k.top - h - 8)) - box.top + "px";
}

// ---------- keyboard ----------
// While the panel is open, a number can be typed as well. Returns whether it used the key.
function frontKeyboard(e) {
  if (!frontOpen()) return false;
  const k = e.key, number = FP.typed || FP.minus, knob = { ArrowLeft: "CD", ArrowRight: "CU", ArrowUp: "UP", ArrowDown: "DN" }[k], unit = { g: "GZ", m: "MZ", k: "KZ", h: "HZ" }[k.toLowerCase()];
  if (listing() && k === "Enter") pressKey("S0");
  else if (listing() && k === "Escape" && !FP.shift) { FP.menu = null; notice(""); }
  else if (/^[\d.]$/.test(k) || k === ",") typeKey(k === "," ? "." : k);
  else if (k === "-" && FP.fn) SPECIAL.sign();
  else if (k === "Backspace" && (number || listing())) pressKey("BS");
  else if (k === "Escape" && (number || FP.shift)) { Object.assign(FP, { typed: "", minus: false, shift: false }); paintFront(); }
  else if (knob && (FP.fn || listing())) turnBy(knob, 1);
  else if (number && unit) endNumber(unit);
  else if (number && k === "Enter") {
    const kind = entryKind(); if (!FP.typed) return true;
    const by = kind === "f" ? unitFor(+FP.typed, "freq", { CF: "center", SP: "span", RB: "rbw", VB: "vbw", FA: "start", FB: "stop" }[FP.fn] ?? "center") : kind === "t" ? unitFor(+FP.typed, "time", "sweep") : 0;
    endNumber(kind === "f" ? { 1e9: "GZ", 1e6: "MZ", 1e3: "KZ", 1: "HZ" }[by] : kind === "t" ? { 1: "MZ", 1e-3: "KZ", 1e-6: "HZ" }[by] : "GZ");
  } else return false;
  return true;
}
