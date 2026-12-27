// Several transmitters next to each other, on sheets like those of a report. Which ones, someone chooses above them. The colors differ for
// people who see them in another way, too, in this order. A transmitter keeps its color, whatever else is chosen.
const INKS = ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"], CMP = { files: new Map(), tints: new Map() };
const tintOf = name => { if (!CMP.tints.has(name)) CMP.tints.set(name, INKS.find(c => ![...CMP.tints.values()].includes(c)) ?? "#666"); return CMP.tints.get(name); };
const inColor = (v, ...more) => { const td = el("td"), key = el("i"); key.style.background = tintOf(v.name); td.append(key, nameOfTx(v), ...more); return td; };
const right = text => el("td", "num", text), curvesOf = (all, of) => all.map(v => ({ name: nameOfTx(v), color: tintOf(v.name), c: of(v) })).filter(x => x.c);
function figuresTable(all) {
  const t = tableOf("list", ["", ...["Power", "dBm", "Should be", "Frequency", "Off by", "Width", "Strongest unwanted"].map(n => el("th", "num", n)), ""], all.map(v => {
    const { result: r, notes: n } = v, want = wantedOf(v), stray = strongestStray(v), wide = widthOf(v), [cls] = verdictOf(v), by = r.f - want.f, p = powerOf(v);
    return [inColor(v), right(n.air ? "–" : wattsOf(p)), right(n.air ? "–" : minus(p.toFixed(1))), right(want.dbm == null || n.air ? "–" : powerText(want.dbm)), right(fmtF(roundTo(r.f, Math.max(100, r.doubt / 3)))), right(!want.f ? "–" : Math.abs(by) < r.doubt ? `under ${coarse(r.doubt)}` : plus(coarse(by))),
      right(wide ? coarse(wide) : `under ${coarse(3.6 * r.rbw)}`), right(!stray || n.air ? "–" : `${stray.sure ? "" : "under "}−${Math.round(stray.by)} dB${stray.n ? `, ${nth(stray.n)}` : ""}`), el("td", cls, SAID[cls] ?? "–")];
  })); return t;
}
// what differs, in a sentence or two
function saidOfAll(all) {
  const strong = all.filter(v => !v.notes.air).map(v => [v, powerOf(v)]).sort((a, b) => b[1] - a[1]), same = new Set(strong.map(([v]) => between(v, v.result.f).toFixed(1))).size === 1, at = strong.map(([v]) => v.result.f), near = Math.max(...at) < 1.1 * Math.min(...at), say = [];
  if (strong.length > 1) say.push(`${nameOfTx(strong[0][0])} is the strongest with ${wattsOf(strong[0][1])}, ${dB(strong[0][1] - strong[1][1])} more than ${nameOfTx(strong[1][0])}${strong.length > 2 ? ` and ${dB(strong[0][1] - strong.at(-1)[1])} more than ${nameOfTx(strong.at(-1)[0])}` : ""}.`);
  if (strong.length > 1) say.push(same ? `All were measured through the same attenuation${near ? "" : ", but at frequencies that are far apart"}. So the differences between them are right to about ${near ? "half a dB" : "1.5 dB"}, even if the attenuation is a bit off.` : "They were measured through different attenuations. So if one of these is off, the differences are off by as much."); return say.join(" ");
}
// one row for each setting, one column for each transmitter
function settingsTable(curves) {
  const sets = [...new Set(curves.flatMap(x => x.c.points.map(p => p[0])))].sort((a, b) => a - b), rows = sets.map(s => [minus(s), ...curves.map(x => { const p = x.c.points.find(p => p[0] === s); return p ? minus(p[1].toFixed(1)) : ""; })]), half = Math.ceil(rows.length / 2), box = el("div", "steps");
  for (const some of [rows.slice(0, half), rows.slice(half)]) if (some.length) box.append(tableOf("", ["Setting", ...curves.map(x => { const th = el("th"), key = el("i"); key.style.cssText = `display:inline-block;width:18px;height:3px;margin-bottom:3px;background:${x.color}`; th.append(key); return th; })], some)); return box;
}
// curves of bands that are far apart don't fit into one chart: [those of the band that most of them share, the rest]
function sharedBand(curves) {
  const ends = x => { const f = x.c.points.map(p => p[0]); return [Math.min(...f), Math.max(...f)]; }, near = (a, b) => { const [p, q] = [ends(a), ends(b)]; return a === b || p[1] < 1.2 * q[0] && q[1] < 1.2 * p[0]; };
  const most = curves.map(a => curves.filter(b => near(a, b))).sort((a, b) => b.length - a.length)[0] ?? []; return [most, curves.filter(x => !most.includes(x))];
}
function comparisonOf(all, scale, loose) {
  const px = h => Math.round(h * scale), half = (INSIDE - 26) / 2, days = all.map(v => v.at), first = Math.min(...days), last = Math.max(...days), day = at => new Date(at).toLocaleDateString("en-US", { dateStyle: "long" }), lines = curves => curves.map(({ name, color, c }) => ({ name, color, points: c.points }));
  const powers = curvesOf(all, powerCurve), other = powers.filter(x => x.c.named || x.c.typed), power = powers.filter(x => !other.includes(x)), [band, elsewhere] = sharedBand(curvesOf(all, bandCurve)), steady = curvesOf(all, steadyCurve).map(x => ({ ...x, c: { ...x.c, points: x.c.points.map(([t, l]) => [t, l - x.c.points[0][1]]) } })), strong = all.filter(v => !v.notes.air);
  const blocks = [block(() => headOf("Transmitter comparison", all.length === 2 ? all.map(nameOfTx).join(" and ") : `${all.length} transmitters`, day(first) === day(last) ? `Checked on ${day(last)}` : `Checked from ${day(first)} to ${day(last)}`, [shownDay(Date.now()), `Advantest ${all[0].model}`])), block(() => section("", figuresTable(all), Object.assign(paragraph("", saidOfAll(all)), { style: "margin: 8px 0 0" })))];
  if (strong.length > 1) blocks.push(block(() => section("", barChart({ title: "Power", rows: strong.map(v => ({ name: nameOfTx(v), value: 10 ** (powerOf(v) / 10), text: `${wattsOf(powerOf(v))}, ${fmtL(powerOf(v))}`, color: tintOf(v.name) })) }))));
  if (power.length) blocks.push(block(more => section("How strong they are with every setting", paragraph("", power.map(x => `${x.name}: ${x.c.enough[0] === x.c.points.at(-1)[0] ? `stronger up to ${minus(x.c.enough[0])}` : `from ${minus(x.c.enough[0])} on, more doesn't help`}`).join(". ") + "."), curveChart({ title: "", name: "Power settings", high: px(190) + more, curves: lines(power), most: 32, whole: true, dots: true }), ...power.length < 7 && !loose ? [settingsTable(power)] : [], ...other.length ? [Object.assign(paragraph("notes", `${other.map(x => x.name).join(" and ")} ${other.length > 1 ? "have settings of another kind, so they aren't" : "has settings of another kind, so it isn't"} in this chart.`), { style: "margin: 9px 0 0" })] : []), 120));
  if (loose && power.length && power.length < 7) blocks.push(block(() => section("The same as numbers, in dBm", settingsTable(power))));
  const missing = elsewhere.length ? [paragraph("notes", `${elsewhere.map(x => x.name).join(" and ")} ${elsewhere.length > 1 ? "were measured on other bands, so they aren't" : "was measured on another band, so it isn't"} in the chart “Across the band”.`)] : [];
  const across = (more, wide) => curveChart({ title: "Across the band", wide, high: px(140) + more, curves: lines(band), dots: true, sayX: fmtF, names: true }), on = (more, wide) => curveChart({ title: "Without a break: how it changes", wide, high: px(140) + more, curves: lines(steady), sayX: s => `${+s.toFixed(1)} s`, unit: "dB", least: 2, names: true });
  if (band.length && steady.length) blocks.push(block(more => { const d = el("div", "pair"); d.append(across(more, half), on(more, half)); return section("", d, ...missing); }, 90)); else if (band.length || steady.length) blocks.push(block(more => section("", band.length ? across(more, INSIDE) : on(more, INSIDE), ...missing), 90));
  all.forEach((v, i) => blocks.push(block(more => {
    const { result: r } = v, main = r.pictures[mainLook(v)] ?? r.pictures.close, d = el("div", "pair"), signs = [[r.f, fmtF(roundTo(r.f, r.doubt / 3))], ...r.multiples.filter(t => t.seen && !t.own).map(t => [t.f, nth(t.n)])]; d.style.setProperty("--trace", tintOf(v.name));
    d.append(pictureChart(v, main, { title: `${nameOfTx(v)}: up to ${fmtF(main.stop)}`, high: px(118) + more, wide: half, signs }), pictureChart(v, r.pictures.signal, { title: `The signal, ${widthOf({ ...v, talk: null }) ? coarse(r.to - r.from) + " wide" : "only a carrier"}`, high: px(118) + more, wide: half, around: r.f, edges: r.narrow ? [] : [r.from, r.to], limit: false })); return section("", d);
  }, 60))); return blocks;
}
async function compareAll(names) {
  const { list } = await (await fetch("/api/transmitters")).json(), known = list.map(v => v.name), some = names.filter(n => known.includes(n)), chosen = new Set(some.length ? some : list.filter(v => !v.notes.trial).slice(0, INKS.length).map(v => v.name)); if (!list.length) throw new Error("Nothing has been checked yet.");
  const box = el("div"); box.id = "which"; button("tools").prepend(box, el("span"));
  const show = async () => {
    for (const n of chosen) if (!CMP.files.has(n)) CMP.files.set(n, await readOne(n)); for (const n of [...CMP.tints.keys()]) if (!chosen.has(n)) CMP.tints.delete(n); known.filter(n => chosen.has(n)).forEach(tintOf);
    const all = known.filter(n => chosen.has(n)).map(n => CMP.files.get(n)), title = `Transmitter comparison: ${all.map(nameOfTx).join(", ")}`.slice(0, 120); document.title = title; history.replaceState(null, "", "/report?" + all.map(v => "compare=" + encodeURIComponent(v.name)).join("&"));
    for (const l of box.children) l.firstChild.disabled = l.firstChild.checked ? chosen.size < 2 : chosen.size >= INKS.length; return layOut((scale, loose) => comparisonOf(all, scale, loose), { title: "Transmitter comparison", day: shownDay(Date.now()) });
  };
  box.append(...list.map(v => { const l = el("label"), c = el("input"); c.type = "checkbox"; c.checked = chosen.has(v.name); c.onchange = () => { if (c.checked) chosen.add(v.name); else chosen.delete(v.name); show(); }; l.append(c, nameOfTx(v)); return l; })); return show();
}
