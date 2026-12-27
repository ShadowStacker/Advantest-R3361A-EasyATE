// The report about a data log, on sheets like those of a transmitter check: what became of the signals, how it went, what happened
// meanwhile, and how it was measured. `d` is what the program tells about the log or a part of it, see `view` in src/datalog.rs.

// the colors of compare.js, in the same order as those on the dark page
const paperInk = i => i < 0 ? "#8a8a8a" : INKS[i % INKS.length];
// what's left of a color when it's mostly transparent. The PDF doesn't know that
const paler = (hex, much) => `rgb(${[1, 3, 5].map(i => Math.round(255 - (255 - parseInt(hex.slice(i, i + 2), 16)) * much)).join(", ")})`;
const spanOf = d => [d.in_view.first, Math.max(d.in_view.last, d.in_view.first + 1000)], several = d => d.signals.length > 1, wholeLog = d => d.in_view.sweeps === d.total.sweeps, LOG_LEFT = 54;
// how much room the names at the ends of the curves take
const sideOf = d => several(d) ? 22 + Math.max(...d.signals.map(s => shortName(nameOfSignal(s), 130)[1])) : 0;

// ---------- charts ----------
// One row of the chart as a picture of its own. All have the same axis of time, one below the other
function rowChart(d, row, high, flags = false) {
  const title = wholeLog(d) ? row.title : row.title.replace(/^Change of the \w+/, "$& since the log began"), f = chartFrame({ title, wide: INSIDE, high, x: spanOf(d), y: [row.lo, row.hi], xs: timeMarks(...spanOf(d), 8), ys: marksOf(row, (high - 36) / 24), side: sideOf(d), left: LOG_LEFT }), { svg, X, Y } = f, put = (tag, more, text) => svg.append(drawn(tag, more, text));
  const at = k => clamp(X(d.from + (k + .5) * d.step), f.left, f.right), of = q => v => Y((v - q.off) * q.by);
  for (const [a, b] of d.breaks) { const [p, q] = [a, b].map(t => clamp(X(t), f.left, f.right)); if (q - p < 1) continue; put("rect", { x: p, y: f.top, width: q - p, height: f.bottom - f.top, fill: "#f3f3f3" }); if (q - p > 90) put("text", { x: (p + q) / 2, y: f.bottom - 6, "text-anchor": "middle" }, "Nothing measured"); }
  const drawnOnes = row.curves.map(q => { const pieces = piecesOf(q, d), line = new PathText(), band = new PathText(); for (const p of pieces) drawPiece(p, q, at, of(q), line, band); return { q, pieces, line, band }; });
  for (const { q, band } of drawnOnes) put("path", { d: band.d, fill: paler(paperInk(q.i), .3) });
  for (const { q, line } of drawnOnes) put("path", { d: line.d, fill: "none", stroke: paperInk(q.i), "stroke-width": 1.4, "stroke-linejoin": "round" });
  for (const { q } of drawnOnes) if (q.limit != null && q.limit - q.off > row.lo && q.limit - q.off < row.hi) put("line", { x1: f.left, x2: f.right, y1: of(q)(q.limit), y2: of(q)(q.limit), stroke: paperInk(q.i), "stroke-dasharray": "5 4" });
  if (several(d)) for (const n of endNames(drawnOnes.map(({ q, pieces }) => ({ text: shortName(q.name, 130)[0], y: of(q)(q.mean[pieces.at(-1).at(-1)]), color: paperInk(q.i) })), f.top, f.bottom)) { put("line", { x1: f.right + 5, x2: f.right + 13, y1: n.y, y2: n.y, stroke: n.color, "stroke-width": 3 }); put("text", { x: f.right + 17, y: n.y + 3.5, class: "end" }, n.text); }
  if (flags) notesOfLog(d).forEach(n => { const x = X(n.t); if (x < f.left || x > f.right) return; put("line", { x1: x, x2: x, y1: f.top - 4, y2: f.bottom, stroke: "var(--dim)", "stroke-dasharray": "2 3" }); put("text", { x, y: f.top - 7, "text-anchor": "middle", class: "name" }, String(n.no)); });
  return figureOf(title, svg);
}
// when signals were there, and when they were beyond their limit
function laneChart(d) {
  const lanes = [...d.signals.map((s, i) => ({ s, i, kind: "On the air" })).filter(({ s }) => !s.raw && s.there.all < .999), ...d.signals.map((s, i) => ({ s, i, kind: "Events" })).filter(({ s }) => s.limit != null)]; if (!lanes.length) return null;
  const each = 15, svg = drawn("svg", { viewBox: `0 0 ${INSIDE} ${each * lanes.length}`, role: "img", "aria-label": "When they were there" }), right = INSIDE - 4 - sideOf(d), [t0, t1] = spanOf(d), X = t => clamp(LOG_LEFT + (t - t0) / (t1 - t0) * (right - LOG_LEFT), LOG_LEFT, right);
  lanes.forEach(({ s, i, kind }, n) => {
    const y = each * n + 4, bar = (a, b, fill) => svg.append(drawn("rect", { x: X(a), y, width: Math.max(1, X(b) - X(a)), height: 7, fill })); bar(t0, t1, "#f0f0f0"); if (lanes[n - 1]?.kind !== kind) svg.append(drawn("text", { x: LOG_LEFT - 5, y: y + 7, "text-anchor": "end" }, kind));
    if (kind === "Events") for (const [a, b] of d.events.bars[i]) bar(a, b, paperInk(i)); else for (const [a, b, much] of runsOf(s.there, d)) bar(d.from + a * d.step, d.from + b * d.step, paler(paperInk(i), .25 + .75 * much));
    if (several(d)) svg.append(drawn("line", { x1: right + 5, x2: right + 13, y1: y + 3.5, y2: y + 3.5, stroke: paperInk(i), "stroke-width": 3 }), drawn("text", { x: right + 17, y: y + 7, class: "end" }, shortName(nameOfSignal(s), 130)[0]));
  }); return svg;
}

// ---------- numbers ----------
const notesOfLog = d => d.notes.filter(n => wholeLog(d) || n.t >= d.from && n.t <= d.in_view.last).sort((a, b) => a.t - b.t).map((n, i) => ({ ...n, no: i + 1 }));
// what counts for one signal, each as [what it is, number, what to know about it]
function tilesOfLog(d, s, i) {
  const l = s.level.all, h = s.hz.all, lc = levelCourse(s, d), fc = hzCourse(s, d), by = fineOf(d), all = [], when = c => c.soon ? `settled after ${longTime(c.soon)}` : "from start to end";
  if (l) all.push([s.raw ? "Highest level there" : "Level", levelSaid(l.mean, s.over), `${minus(l.lowest.toFixed(1))} to ${overSign(s.over) + minus(l.highest.toFixed(1))}`]); if (lc) all.push(["Its change", lc.clear ? plus(lc.change.toFixed(2)) + " dB" : "none", lc.clear ? when(lc) : "it stayed steady"]);
  if (h) all.push(["Frequency", fmtF(roundTo(s.f + h.mean, by)), "on average"]); if (fc) all.push(["Its change", fc.clear ? movedF(roundTo(fc.change, by)) : "none", fc.clear ? `${plus(+(fc.change / s.f * 1e6).toFixed(2))} ppm${fc.soon ? ", " + when(fc) : ""}` : "it stayed steady"]);
  if (!s.raw && s.there.all < .999) all.push(["On the air", percent(s.there.all), "of the sweeps"]); if (s.limit != null) all.push(["Events", String(d.events.each[i].count), `${s.below ? "below" : "above"} ${fmtL(s.limit, "dBm", 0)}`]); return all;
}
function signalsTable(d) {
  const by = fineOf(d), gone = d.signals.some(s => !s.raw && s.there.all < .999), limits = d.signals.some(s => s.limit != null), num = text => el("th", "num", text);
  return tableOf("list", ["", num("Level, dBm"), num("Lowest, highest"), num("Change"), num("Frequency"), num("Change"), ...gone ? [num("On the air")] : [], ...limits ? [num("Events")] : []], d.signals.map((s, i) => {
    const l = s.level.all, h = s.hz.all, lc = levelCourse(s, d), fc = hzCourse(s, d), name = el("td"), key = el("i"); key.style.background = paperInk(i); name.append(key, nameOfSignal(s));
    return [name, right(l ? overSign(s.over) + minus(l.mean.toFixed(2)) : "–"), right(l ? `${minus(l.lowest.toFixed(1))}, ${overSign(s.over) + minus(l.highest.toFixed(1))}` : ""), right(lc ? lc.clear ? plus(lc.change.toFixed(2)) + " dB" : "steady" : ""), right(h ? fmtF(roundTo(s.f + h.mean, by)) : "–"), right(fc ? fc.clear ? `${movedF(roundTo(fc.change, by))}, ${plus(+(fc.change / s.f * 1e6).toFixed(1))} ppm` : "steady" : ""),
      ...gone ? [right(s.raw ? "never" : percent(s.there.all))] : [], ...limits ? [right(s.limit == null ? "" : String(d.events.each[i].count))] : []];
  }));
}
// what became of them, in a few sentences
function saidOfLog(d) {
  return [...d.signals.map((s, i) => {
    const fc = hzCourse(s, d), lc = levelCourse(s, d), done = several(d) ? settledText(fc, lc) : fc?.soon || lc?.soon ? "“Settled” means that less than a tenth of the change came later." : "", each = d.events.each[i], name = several(d) ? nameOfSignal(s) + ": " : "";
    const parts = [overText(s), outText(s), done, s.raw ? "It never stood out from the noise, so its level is the highest one in its window." : "", several(d) || !s.width.all ? "" : widthText(s.width.all, d.settings.rbw).replace(/^It's/, "The signal is"), s.limit != null && each.count ? `${some(each.count, "event")} ${s.below ? "below" : "above"} ${fmtL(s.limit, "dBm", 1)}, ${longTime(each.time)} in all, the longest ${longTime(each.longest)}.` : ""].filter(Boolean);
    return parts.length ? name + parts.join(" ") : "";
  }), driftText(d)].filter(Boolean);
}
// Tables of up to 10 lines, two next to each other, so that no sheet has to stay half empty
function eventTables(d) {
  const list = d.events.list.slice(0, 80).reverse(), day = dayOf(d.in_view.first) === dayOf(d.in_view.last) ? dayOf(d.in_view.first) : "", all = [];
  const th = (text, wide, cls = "num") => Object.assign(el("th", cls, text), { style: `width: ${wide}px` }), first = (text, columns = 1) => Object.assign(el("td", "", text), { colSpan: columns, style: columns > 1 ? "" : "font-weight: 400; white-space: nowrap" });
  const line = e => e.day ? [first(e.day, several(d) ? 5 : 4)] : [first(hms(e.from)), ...several(d) ? [shortName(nameOfSignal(d.signals[e.signal]), 84)[0]] : [], right(e.to > e.from ? longTime(e.to - e.from) : "one sweep"), right(overSign(e.over) + minus(e.level.toFixed(1))), right(e.f == null ? "" : fmtF(roundTo(e.f, fineOf(d) * 10)))];
  const half = part => tableOf("list", [th("When", 50, ""), ...several(d) ? ["Signal"] : [], th("How long", 50), th("dBm", 32), th("Frequency", 78)], withDays(part, e => e.from, day).map(line));
  for (let i = 0; i < list.length; i += 20) { const part = list.slice(i, i + 20), n = Math.ceil(part.length / 2), both = el("div", "pair"); both.append(half(part.slice(0, n)), ...part.length > n ? [half(part.slice(n))] : []); all.push(both); } return all;
}
function noteTables(d) {
  const same = dayOf(d.in_view.first) === dayOf(d.in_view.last), cell = (text, style) => Object.assign(el("td", "", text), { style }), rows = notesOfLog(d).map(n => [cell(String(n.no), "width: 22px"), cell(same ? hms(n.t) : `${dayOf(n.t)}, ${hms(n.t)}`, `width: ${same ? 62 : 104}px`), cell(n.text, "white-space: normal; overflow-wrap: anywhere")]), all = [];
  for (let i = 0; i < rows.length; i += 6) all.push(tableOf("list", null, rows.slice(i, i + 6))); return all;
}
const DETECTORS = { posi: "positive peak", nega: "negative peak", samp: "sample", norm: "normal" };
function measuredTable(d) {
  const s = d.settings, halves = [...new Set(d.signals.map(x => fmtF(x.half)))], { sweeps, missed, counted } = d.in_view, long = (d.in_view.last - d.in_view.first) / 1e3, pair = el("div", "pair");
  pair.append(tableOf("facts", null, [["Range", `${fmtF(s.start)} to ${fmtF(s.stop)}`], ["Filters", `RBW ${fmtF(s.rbw)}, VBW ${fmtF(s.vbw)}`], ["Sweep", `${fmtT(s.sweep)}, detector ${DETECTORS[s.detector] ?? s.detector}`], ["Levels", `reference ${fmtL(s.ref, s.unit, 0)}, ${s.dbdiv} dB per division, attenuator ${s.att} dB`], ...d.add ? [["In front", `${d.add} dB, added to all levels`]] : []]),
    tableOf("facts", null, [["Sweeps", `${sweeps}${long > 5 ? `, ${(sweeps / long).toFixed(1)} a second` : ""}${d.only_events ? " kept, all of them near an event" : ""}`], ["Missed", counted > .9 * (sweeps - 20) ? missed ? `${some(missed, "sweep")}, ${percent(missed / (sweeps + missed))}` : "none" : "unknown: without Turbo, nobody counts them"], ["Windows", `±${halves.slice(0, 3).join(", ±")}${d.follow ? ", moving along with the signals" : ""}`], ["Test signal", d.check ? `a look at it every ${longTime(d.check * 6e4)}` : "no look at it"], ...d.changes.length > 1 ? [["Settings", `changed ${d.changes.length > 2 ? `${d.changes.length - 1} times` : "once"} meanwhile`]] : []])); return pair;
}
function worthOfLog(d) {
  const { start, stop } = d.settings, box = el("div", "notes"), rate = d.in_view.sweeps / Math.max(1, d.in_view.last - d.in_view.first) * 1e3;
  box.append(paragraph("", `Levels are right to about ±1.5 dB${d.add ? ", plus what the attenuation in front is off" : ""}, and frequencies to ±${fmtF(+scaleError(stop - start).toPrecision(1))}, because the analyzer's scale isn't more accurate in this view. What has changed is known much better.${ownDrift(d) ? " How much of that came from the analyzer itself, its own test signal shows." : " Some of it can come from the analyzer itself, above all in its first hour: looks at its test signal would show how much."}`));
  if (!d.only_events && rate > 0) box.append(paragraph("", `A sweep passes a signal only once. So what's shorter than ${longTime(1e3 / rate)} can slip through. Where there are more sweeps than fit into the charts, the line is their average, and the area around it goes from the lowest to the highest.`)); return box;
}

// ---------- all of it ----------
function logBlocks(d, scale) {
  const px = h => Math.round(h * scale), [a, b] = spanOf(d), blocks = [], name = nameOfLog(d.name), lanes = laneChart(d), said = saidOfLog(d), events = d.events.count ? eventTables(d) : [];
  // how a few levels that are far apart have changed can only be seen without where they are
  const moved = several(d) && d.signals.some(s => levelCourse(s, d)?.clear), wide = d.signals.some(s => s.width.all?.mean > 2.3 * d.settings.rbw), rows = [logRow(d, "level"), moved && logRow(d, "level", { change: true }), logRow(d, "hz"), wide && logRow(d, "width")].filter(Boolean);
  blocks.push(block(() => headOf("Data log", name === "Data log" ? d.signals.slice(0, 3).map(nameOfSignal).join(", ") : name, `${wholeLog(d) ? "" : "A part of it: "}${fromTo(a, b)}, ${longTime(b - a)}${d.running ? ". It's still running" : ""}`, [shownDay(d.began), `Advantest ${d.model}, EasyATE ${d.program}`])));
  blocks.push(block(() => section("", several(d) ? signalsTable(d) : tilesOf(tilesOfLog(d, d.signals[0], 0)), ...said.map((t, i) => Object.assign(paragraph("", t), { style: `margin: ${i ? 0 : 9}px 0 3px` })))));
  const last = rows.length - 1; rows.forEach((r, i) => blocks.push(block(more => section("", rowChart(d, r, px(i ? 150 : 185) + more, !i), ...i === last && lanes ? [lanes.cloneNode(true)] : []), 140))); if (!rows.length && lanes) blocks.push(block(() => section("", lanes.cloneNode(true))));
  noteTables(d).forEach((t, i) => blocks.push(block(() => section(i ? "" : "Notes", t.cloneNode(true)))));
  events.forEach((t, i) => blocks.push(block(() => { const s = section(i ? "" : "Events", t.cloneNode(true)); if (!i && d.events.count > 80) s.firstChild.append(el("span", "", `the last 80 of ${d.events.count}. The CSV has all of them`)); return s; })));
  blocks.push(block(() => section("How it was measured", measuredTable(d))), block(() => section("What the numbers are worth", worthOfLog(d)))); return blocks;
}
async function reportOfLog(name, from, to) {
  const r = await fetch(`/api/log?name=${encodeURIComponent(name)}&columns=640${from && to ? `&from=${from}&to=${to}` : ""}`), d = await r.json(); if (!r.ok || d.error) throw new Error(d.error ?? "That log isn't there any more."); if (!d.in_view.sweeps) throw new Error("There are no sweeps in this part of the log.");
  const title = `Data log: ${nameOfLog(name)}`; document.title = title; return layOut(scale => logBlocks(d, scale), { title, day: shownDay(d.began) });
}
