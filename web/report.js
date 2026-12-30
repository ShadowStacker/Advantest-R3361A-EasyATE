// The report of a transmitter check, as sheets to print or to keep. See limits.js and series.js for what's in it, and sheets.js for how it
// gets onto them. With several names, it compares them, see compare.js. The same page shows the reports about a data log (logreport.js) and
// about the factory's own tests (factoryreport.js).
const SAID = { pass: "Pass", fail: "Fail", open: "?" };
const shownDay = at => `${new Date(at).toLocaleDateString("en-US", { dateStyle: "long" })}, ${new Date(at).toLocaleTimeString("en-US", { timeStyle: "short" })}`;
// A picture of the check. `signs`: names for what stands out, [frequency, text]. `around`: numbers at the axis are distances from it.
function pictureChart(v, p, { title, high, wide = INSIDE, signs = [], around = 0, edges = [], limit = true }) {
  const levels = picturedLevels(v, p), last = levels.length - 1, by = (p.stop - p.start) / last, hi = 10 * Math.ceil((highestOf(v, p, levels) + 2) / 10), lo = Math.max(hi - 110, 10 * Math.floor((Math.min(...levels) - 1) / 10)), rows = []; for (let l = 20 * Math.ceil(lo / 20); l <= hi; l += 20) rows.push([l, minus(l)]);
  const f = chartFrame({ title, wide, high, x: [p.start, p.stop], y: [lo, hi], ys: rows, unit: "dBm", xs: roundOnes(p.start - around, p.stop - around, wide / 68).map(x => [x + around, around && x ? plus(fmtF(x)) : around ? "center" : x ? fmtF(x) : "0"]) }), { svg, X, Y, left, right, top, bottom } = f;
  for (const at of edges) svg.append(drawn("line", { x1: X(at), x2: X(at), y1: top, y2: bottom, stroke: "var(--dim)", "stroke-dasharray": "2 3" }));
  if (limit) {
    let d = "", on = false, end = null; for (let i = 0; i <= 700; i++) { const f = p.start + i / 700 * (p.stop - p.start), l = limitAt(v, f); if (l != null) { d += `${on ? "L" : "M"}${X(f).toFixed(1)} ${Y(l).toFixed(1)}`; end = [f, l]; } on = l != null; }
    if (end) svg.append(drawn("path", { d, fill: "none", stroke: "var(--dim)", "stroke-width": 1.5, "stroke-dasharray": "6 4" }), drawn("text", { x: X(end[0]), y: Y(end[1]) - 5, "text-anchor": "end", class: "halo" }, `Limit ${fmtL(end[1], "dBm", 0)}`));
  }
  svg.append(drawn("path", { d: linePath(levels.map((l, i) => [X(p.start + i * by), Y(l)])), fill: "none", stroke: "var(--trace)", "stroke-width": wide > 500 ? 1.4 : 1.6, "stroke-linejoin": "round" }));
  // names next to the signal go to its side, not across it
  const taken = [], main = X(v.result.f); for (const [f, text] of signs) {
    const i = Math.round((f - p.start) / by); if (i < 0 || i > last) continue; const at = X(f), y = Y(Math.max(...levels.slice(Math.max(0, i - 1), i + 2))) - 5, half = 3.1 * text.length, side = f === v.result.f || Math.abs(at - main) > half + 4 ? 0 : Math.sign(at - main);
    const x = clamp(at + side * (half + 1), left + half, right - half); if (taken.some(([a, b, w]) => Math.abs(a - x) < w + half && Math.abs(b - y) < 12)) continue; taken.push([x, y, half]); svg.append(drawn("text", { x, y, "text-anchor": "middle", class: "name halo" }, text));
  }
  readOut(f, at => { const i = Math.round((at - p.start) / by), f = p.start + i * by, l = limit ? limitAt(v, f) : null; return [f, levels[i], `${fmtF(roundTo(f, by / 2))}: ${fmtL(levels[i])}${l == null ? "" : `, limit ${fmtL(l, "dBm", 0)}`}`]; });
  return figureOf(title, svg);
}

// ---------- its parts ----------
function headOf(kind, name, about, right) { const s = el("section"), top = el("div", "top"), left = el("div"); left.append(el("p", "kind", kind), el("h1", "", name), el("p", "", about)); top.append(left, paragraph("", ...right.flatMap((t, i) => i ? [el("br"), t] : [t]))); s.append(top); return s; }
const signOf = cls => { const s = drawn("svg", { viewBox: "0 0 20 20" }), c = `var(--${cls || "dim"})`; s.append(drawn("circle", { cx: 10, cy: 10, r: 10, fill: c })); if (cls) s.append(drawn("path", { d: cls === "pass" ? "M5.5 10.5L8.7 13.7L14.7 6.8" : "M6.5 6.5L13.5 13.5M13.5 6.5L6.5 13.5", fill: "none", stroke: "#fff", "stroke-width": 2.2 })); else s.append(drawn("rect", { x: 5.5, y: 9, width: 9, height: 2.2, fill: "#fff" })); return s; };
// the strongest of what it shouldn't send: a multiple, or something else that doesn't come from elsewhere
function strongestStray(v) {
  const p = powerOf(v), all = [...v.result.multiples.map(t => ({ ...t, name: `${nth(t.n)} harmonic` })), ...v.result.others.filter(t => !t.off).map(t => ({ ...t, name: `at ${fmtF(roundTo(t.f, 1e5))}` }))].map(t => ({ name: t.name, by: p - sentAt(v, t.f, t.dbm), sure: t.seen && !t.own, n: t.n }));
  return all.filter(t => t.sure).sort((a, b) => a.by - b.by)[0] ?? all.sort((a, b) => a.by - b.by)[0];
}
const loraOf = v => { const n = v.notes.node?.own; return n ? `${fmtF(n.width)}, SF${n.sf}, 4/${n.cr}` : ""; };
// the numbers that count, each as [what it is, number, what to know about it]
function figuresOf(v) {
  const { result: r, notes: n } = v, want = wantedOf(v), p = powerOf(v), all = [], stray = strongestStray(v), power = powerCurve(v), steady = steadyCurve(v), wide = widthOf(v), by = r.f - want.f;
  if (!n.air) all.push(["Power", wattsOf(p), want.dbm == null ? fmtL(p) : `${minus(p.toFixed(1))} of ${fmtL(want.dbm, "dBm", want.dbm % 1 ? 1 : 0)}`]);
  all.push(["Frequency", fmtF(roundTo(r.f, Math.max(100, r.doubt / 3))), want.f ? Math.abs(by) < r.doubt ? `right within ±${coarse(r.doubt)}` : `off by ${plus(coarse(by))}` : `±${coarse(r.doubt)}`], ["Width", wide ? coarse(wide) : `under ${coarse(3.6 * r.rbw)}`, v.talk ? "while talking" : loraOf(v) || (wide ? "" : "only the carrier")]);
  if (stray && !n.air) all.push([stray.n ? `${nth(stray.n)} harmonic` : "Something else", `−${Math.round(stray.by)} dB${stray.sure ? "" : " or less"}`, stray.n ? "compared with the signal" : stray.name]);
  if (power && !power.named) { const [set, end] = [power.enough, power.points.at(-1)].map(p => settingText(p[0], power.unit)); all.push(["Power setting", set === end ? `up to ${set}` : `${set} is enough`, set === end ? "every step helps" : `it goes up to ${end}`]); } if (steady) all.push([`After ${Math.round(steady.secs)} s`, `${plus(steady.change.toFixed(1))} dB`, "without a break"]); return all;
}
function tilesOf(all) { const d = el("div", "tiles"); d.append(...all.map(([what, number, more]) => { const t = el("div"); t.append(el("small", "", what), el("b", "", number), el("small", "", more)); return t; })); return d; }
function pointsTable(v, points) {
  const at = p => /^n\d|^rest$/.test(p.id) && p.f && p.id !== "rest" ? fmtF(roundTo(p.f, 1e5)) : "";
  return tableOf("points", ["", "", "Measured", "Limit", ""], points.map(p => { const name = el("td", "", p.name); if (at(p)) name.append(" ", el("small", "", at(p))); return [el("td", p.verdict, SAID[p.verdict] ?? "–"), name, p.value, p.limit || "–", p.text]; }));
}
// all settings with their power, in as many columns as fit
function stepsTable(c) {
  const n = c.points.length, columns = c.named ? 1 : n > 12 ? 4 : n > 6 ? 3 : 2, each = Math.ceil(n / columns), box = el("div", "steps");
  for (let i = 0; i < n; i += each) { const t = tableOf("", ["Setting", "dBm", "Power", "Step"], c.points.slice(i, i + each).map(([set, dbm], j) => { const before = c.points[i + j - 1]; return [settingText(set, c.unit), minus(dbm.toFixed(1)), wattsOf(dbm), before ? `${plus((dbm - before[1]).toFixed(1))} dB` : ""]; })); c.points.slice(i, i + each).forEach((p, j) => { if (!c.named && p === c.enough) t.rows[j + 1].className = "on"; }); box.append(t); } return box;
}
function bandTable(c) { const t = tableOf("", ["MHz", ...c.points.map(([f]) => String(+(f / 1e6).toFixed(3)))], [["dBm", ...c.points.map(([, l]) => minus(l.toFixed(1)))]]), box = el("div", "steps"); box.append(t); return box; }
// how it's connected, with the level at both ends
function wiringOf(v) {
  const { notes: n, result: r } = v, wide = INSIDE, high = 62, svg = drawn("svg", { viewBox: `0 0 ${wide} ${high}`, role: "img", "aria-label": "How it was connected" }), by = +between(v, r.f).toFixed(1), y = 14, h = 34;
  const box = (x, w, top, under) => svg.append(drawn("rect", { x, y, width: w, height: h, rx: 4, fill: "#f4f5f7", stroke: "var(--axis)" }), drawn("text", { x: x + w / 2, y: y + 14, "text-anchor": "middle", class: "name" }, top), drawn("text", { x: x + w / 2, y: y + 26, "text-anchor": "middle" }, under)), wire = (from, to, text, dash) => { svg.append(drawn("line", { x1: from, x2: to, y1: y + h / 2, y2: y + h / 2, stroke: "var(--dim)", "stroke-width": 1.75, ...dash ? { "stroke-dasharray": "1 5" } : {} })); if (text) svg.append(drawn("text", { x: (from + to) / 2, y: y + h / 2 - 6, "text-anchor": "middle", class: "end" }, text)); };
  const what = nameOfTx(v), name = what.length > 26 ? what.slice(0, 25) + "…" : what, right = wide - 168; if (n.trial) { box(0, 190, "Test signal", "the analyzer's own, 30 MHz"); wire(190, right, fmtL(powerOf(v))); box(right, 168, "The analyzer", "Advantest " + v.model); return svg; }
  box(0, 190, name, n.node ? "over USB, it sends by itself" : n.packets ? "it sends short packets" : "with its key held"); box(right, 168, "INPUT", `Advantest ${v.model}, ${r.att} dB inside`); if (n.air) { wire(190, right, "through the air", true); return svg; }
  const mid = (190 + right) / 2 - 66; if (!by) wire(190, right, fmtL(powerOf(v))); else { wire(190, mid, fmtL(powerOf(v))); box(mid, 132, `−${by} dB`, n.loss ? "as the filter check measured" : n.rating_w ? `attenuator, for up to ${watts(n.rating_w)}` : "attenuator"); wire(mid + 132, right, fmtL(r.dbm)); } return svg;
}
function factsOf(v) {
  const { notes: n, result: r, talk } = v, { all, low, close, signal } = r.pictures, want = wantedOf(v), node = n.node, wide = p => `${p.start ? fmtF(+(p.stop - p.start).toPrecision(2)) + " around it" : `up to ${fmtF(p.stop)}`}, with a filter of ${fmtF(p.rbw)}`;
  const radio = [["It should have", [want.dbm == null ? "" : powerText(want.dbm), want.f ? fmtF(want.f) : ""].filter(Boolean).join(" at ") || "not told"], ["It sends", node ? "raw packets without content, as EasyATE tells it over USB" : n.packets ? "short packets" : "as long as its key is held"], ...node ? [["Firmware", `MeshCore ${node.version} for ${node.maker}`], ["Its settings", `${loraOf(v)}, power ${minus(node.own.power)} of ${minus(node.most)}`]] : [], ...n.set != null ? [["Checked with", `power setting ${minus(n.set)}`]] : []];
  const analyzer = [["Everything", wide(all)], ...low ? [["Low end", wide(low)]] : [], ["Next to it", wide(close)], ["The signal", wide(signal)], ...talk ? [["Talking", wide(talk.picture)]] : [], ["Detector", "positive peak, the highest of several sweeps"]];
  const pair = el("div", "pair"); pair.append(tableOf("facts", null, n.trial ? [["It sends", "a steady carrier of 30 MHz with −20 dBm"]] : radio), tableOf("facts", null, analyzer)); return pair;
}
function notesOf(v, brief) {
  const { result: r, notes: n } = v, rule = ruleOf(v), said = ruleText(v), end = beyond(v), box = el("div", "notes"), main = r.pictures[mainLook(v)];
  if (said) box.append(paragraph("", said + " ", ...rule.url ? [Object.assign(el("a", "", rule.of), { href: rule.url })] : []));
  box.append(paragraph("", `${n.air ? "" : `Levels are right to about ±1.5 dB${n.trial || !between(v, r.f) ? "" : ", plus what the attenuation in between is off"}. Compared with each other, they're much more accurate. `}The frequency is right to ±${coarse(r.doubt)}.${brief ? ` Filters: ${[main && `${fmtF(main.rbw)} up to ${fmtF(main.stop)}`, `${fmtF(r.pictures.signal.rbw)} for the signal`].filter(Boolean).join(", ")}.` : ""}`));
  if (end || main) box.append(paragraph("", [end, r.pictures.all ? `The line at 0 Hz is the analyzer's own. Below ${coarse(ownUpTo(main))}, weak signals can hide behind it.` : ""].filter(Boolean).join(" "))); return box;
}

// ---------- all of it ----------
// `brief`: only what fits onto one sheet
function blocksOf(v, scale, brief) {
  const { result: r, talk, notes: n } = v, points = checkedOf(v), [cls, head] = verdictOf(v, points), { all, low, close, signal } = r.pictures, main = r.pictures[mainLook(v)], name = nameOfTx(v), px = h => Math.round(h * scale), count = kind => points.filter(p => p.verdict === kind).length;
  const signs = [[r.f, fmtF(roundTo(r.f, r.doubt / 3))], ...r.multiples.filter(t => t.seen && !t.own).map(t => [t.f, nth(t.n)]), ...r.others.map(t => [t.f, fmtF(roundTo(t.f, 1e5))])], clear = p => signs.filter(([f], i) => !i || Math.abs(f - r.f) > 3 * (p.stop - p.start) / (p.levels.length - 1)), wide = widthOf(v), half = (INSIDE - 26) / 2;
  const about = n.trial ? "The analyzer's own test signal" : n.node ? `LoRa node with MeshCore ${n.node.version}, ${n.node.maker}` : n.packets ? "A radio that sends short packets" : "", closer = high => pictureChart(v, signal, { title: r.narrow ? "The signal" : `The signal, ${coarse(r.to - r.from)} wide`, high, wide: half, around: r.f, edges: r.narrow ? [] : [r.from, r.to], limit: false });
  const beside = high => pictureChart(v, close, { title: "What's next to it", high, wide: half, around: r.f, signs: signs.slice(1) }), talking = high => pictureChart(v, talk.picture, { title: `While talking, ${coarse(wide)} wide`, high, wide: half, around: r.f, edges: [talk.from, talk.to], limit: false });
  const other = main === low ? all : low, wider = high => pictureChart(v, other, { title: `Everything up to ${fmtF(other.stop)}`, high, wide: half, signs: clear(other) });
  // the pictures from the most to the least important, two in a row. The brief one has only the first two
  const some = [closer, ...talk ? [talking] : [], ...main && main === low ? [wider, beside] : [beside, ...main && other ? [wider] : []]].slice(0, brief ? 2 : 4);
  const two = (...both) => { const d = el("div", "pair"); d.append(...both); return d; }, verdict = el("p", "verdict " + cls); verdict.append(signOf(cls), head + "."); const tally = [[count("pass"), "passed"], [count("fail"), "failed"], [count("open"), "can't be told"], [points.length - count("pass") - count("fail") - count("open"), "without a limit"]].filter(([n]) => n).map(p => p.join(" ")).join(", ");
  const blocks = [block(() => headOf("Transmitter report", name, about, [shownDay(v.at), `Advantest ${v.model}, EasyATE ${v.version}`])), block(() => section("", verdict.cloneNode(true), tilesOf(figuresOf(v)))), block(() => { const s = section("What was checked", pointsTable(v, points)); s.firstChild.append(el("span", "", tally)); return s; })];
  if (main) blocks.push(block(more => section("", pictureChart(v, main, { title: `Everything up to ${fmtF(main.stop)}`, high: px(200) + more, signs: clear(main) })), 150)); for (let i = 0; i < some.length; i += 2) blocks.push(block(more => section("", two(...some.slice(i, i + 2).map(draw => draw(px(160) + more)))), brief ? 110 : 150));
  const power = powerCurve(v), band = bandCurve(v), steady = steadyCurve(v), draw = (part, c, title, high, wide = INSIDE) => partChart(part, c, { title, wide, high });
  if (power) blocks.push(block(more => section("How strong it is with every setting", paragraph("", saidOfPower(power)), draw("power", power, "", px(170) + more), ...power.named ? [] : [stepsTable(power)]), power.named ? 0 : 130));
  // the other two next to each other, or why there's nothing to show
  const parts = [["band", "Across the band", band, saidOfBand], ["steady", "Without a break", steady, saidOfSteady]].map(([part, title, c, said]) => ({ title, c, text: c ? said(c) : whyEmpty(v, part), chart: (high, wide) => c ? [draw(part, c, "", high, wide)] : [] })).filter(p => p.text), numbers = () => band ? [bandTable(band)] : [];
  if (parts.length > 1) blocks.push(block(more => section("", two(...parts.map(p => { const d = el("div"); d.append(el("h2", "", p.title), paragraph("", p.text), ...p.chart(px(130) + more, half)); return d; })), ...numbers()), band || steady ? 90 : 0));
  else for (const p of parts) blocks.push(block(more => section(p.title, paragraph("", p.text), ...p.chart(px(125) + more), ...numbers()), p.c ? 100 : 0));
  blocks.push(...brief ? [block(() => section("How it was measured", wiringOf(v), notesOf(v, true)))] : [block(() => section("How it was measured", wiringOf(v), factsOf(v))), block(() => section("What the numbers are worth", notesOf(v)))]); return blocks;
}
function reportOf(v) { const title = `Transmitter report: ${nameOfTx(v)}`; document.title = title; const as = { title, day: shownDay(v.at) }, series = Object.keys(curveOf).some(part => runOf(v, part)); return !series && layOut(scale => blocksOf(v, scale, true), { ...as, most: 1 }) || layOut(scale => blocksOf(v, scale), as); }

// ---------- keeping it ----------
const fileTitle = () => document.title.replace(/[/\\:*?"<>|]+/g, " ").replace(/ +/g, " "), keepAs = (blob, name) => { const a = el("a"); a.href = URL.createObjectURL(blob); a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 60000); };
// (the first one is also for EasyATE's own page, see txseries.js)
window.makePdf = async () => { await drawnReport; return pdfNow(); }; const pdfNow = () => pdfOf([...document.querySelectorAll(".sheet")], { title: document.title, by: "EasyATE for the Advantest R3361", made: new Date() });
// everything in one file, without what only works here
function savePage() { const copy = document.documentElement.cloneNode(true); copy.querySelectorAll("script, #tools").forEach(e => e.remove()); keepAs(new Blob(["<!DOCTYPE html>\n" + copy.outerHTML], { type: "text/html" }), fileTitle() + ".html"); }
const button = id => document.getElementById(id); button("print").onclick = () => window.print(); button("save").onclick = savePage; button("pdf").onclick = async e => { const b = e.target; b.disabled = true; try { keepAs(await pdfNow(), fileTitle() + ".pdf"); } finally { b.disabled = false; } };
const readOne = async name => { const r = await fetch("/transmitters/" + encodeURIComponent(name)); if (!r.ok) throw new Error("That check isn't there any more."); return { ...await r.json(), name }; };
const drawnReport = (async () => {
  const asked = new URLSearchParams(location.search); try { if (asked.has("compare")) return await compareAll(asked.getAll("compare").filter(Boolean)); if (asked.has("log")) return await reportOfLog(asked.get("log"), +asked.get("from"), +asked.get("to")); if (asked.has("factory")) return reportOfTests(await readTests(asked.get("factory"))); return reportOf(await readOne(asked.get("name") ?? "")); }
  catch (e) { button("tools").remove(); const s = el("div", "sheet"); s.append(Object.assign(el("p", "", e instanceof TypeError && /fetch/i.test(e.message) ? "EasyATE isn't running. Start it again and load this page once more." : e.message), { id: "trouble" })); button("pages").replaceChildren(s); throw e; }
})(); drawnReport.catch(() => {});
