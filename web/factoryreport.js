// The report about the factory's own tests, on one sheet: what passed, how close it is to the limits, and what helps if something failed.
// See factorytests.js for what it says and draws.
function allTestsTable(v) {
  return tableOf("points tests", ["", "Test", "Measured", "Limit", "Worst case", "Manual"], testsIn(v).map(t => {
    const { value, limit, at } = shortOf(t), cls = t.pass ? "pass" : "fail", most = worstOf(t), rest = t.id === "readout" ? t.rows.filter(r => r !== most) : [];
    return [el("td", cls, SAID[cls]), FACTORY[t.id].name, value, limit, at + (rest.length ? ` (${rest.map(r => `${valueText(t.id, r)} in ${fmtF(r.of)}`).join(", ")})` : ""), right(FACTORY[t.id].of)];
  }));
}
// all filters next to each other, the three for quasi-peak in a table of their own
function filtersTable(v) {
  const of = id => testOf(v, id)?.rows ?? [], offBy = r => r.value == null ? "–" : plus((100 * (r.value / r.of - 1)).toFixed(1)) + "%", cell = (r, say) => r ? el("td", r.pass ? "" : "fail", say(r)) : "", box = el("div", "steps filters");
  const line = (name, rows, all, say) => [name, ...all.map(({ of }) => cell(rows.find(r => r.of === of), say))], wide = r => r.value == null ? "–" : threeDigits(r.value), table = (name, all, ...lines) => tableOf("", [name, ...all.map(r => fmtF(r.of))], lines);
  if (of("width").length) box.append(table("Filter", of("width"), line("Width", of("width"), of("width"), wide), line("Off by", of("width"), of("width"), offBy), line("Level, dB", of("level"), of("width"), r => plus(r.value.toFixed(2))), line("Steepness", of("steep"), of("width"), r => r.value.toFixed(1))));
  if (of("quasi").length) box.append(table("Quasi-peak", of("quasi"), line("Width", of("quasi"), of("quasi"), wide), line("Off by", of("quasi"), of("quasi"), offBy))); return box;
}
// what it takes to make the failed ones pass. Several can need the same
function helpFor(v) {
  const all = new Map(); for (const t of testsIn(v).filter(t => !t.pass)) { const { name, fix } = FACTORY[t.id]; all.set(fix, [...all.get(fix) ?? [], name]); }
  return [...all].map(([fix, names]) => paragraph("", el("b", "", names.join(", ") + ": "), fix));
}
// lines that stand out although nothing is connected, but that don't count
function strangersOf(v) {
  const t = testOf(v, "false"), list = t?.rows.filter(r => r.kind !== "own") ?? []; if (!list.length) return [];
  return ["outside", "gone", "unclear"].map(k => [k, list.filter(r => r.kind === k)]).filter(([, l]) => l.length).map(([k, l]) => paragraph("", `${{ outside: "From outside", gone: "Gone at the second look", unclear: "Not clear" }[k]}: ${l.slice(0, 6).map(r => `${fmtF(roundTo(r.of, 1e4))} with ${fmtL(r.value)}`).join(", ")}${l.length > 6 ? ` and ${l.length - 6} more` : ""}. ${FROM_SAID[k]}`));
}
// two rows of charts, or with `few`, only one. Then those of the tests that failed go first
function chartsOf(v, high, few) {
  const all = ["sideband", "drift", "steep", "noise", "false", "leak"].filter(id => testOf(v, id)), some = [...all].sort((a, b) => testOf(v, a).pass - testOf(v, b).pass).slice(0, 3), half = Math.ceil(all.length / 2);
  return (few ? [some] : [all.slice(0, half), all.slice(half)]).filter(l => l.length).map(list => {
    const row = el("div", list.length > 2 ? "three" : "pair"), wide = list.length > 2 ? (INSIDE - 44) / 3 : (INSIDE - 26) / 2; row.append(...list.map(id => testChart(testOf(v, id), { title: FACTORY[id].name, wide, high, inks: INKS })).filter(Boolean)); return row;
  });
}
function testsBlocks(v, scale, few) {
  const [cls, head] = verdictOfTests(v), verdict = el("p", "verdict " + cls), doubts = doubtsOf(v), help = helpFor(v), px = Math.round(118 * scale), bad = v.tests.some(t => !t.pass), rows = chartsOf(v, px, few).length; verdict.append(signOf(cls), head + ".");
  const said = [bad ? "" : "Your analyzer still does what its factory promised, as far as it can test itself.", notTested(v)].filter(Boolean).join(" "), note = [givenTests(v), v.notes.text].filter(Boolean).join(": ");
  return [block(() => headOf("Factory tests", `Advantest ${v.model}`, sentence([v.warm === false ? "not warmed up" : v.warm ? "warmed up" : "", v.corrected ? "corrections on" : "corrections off", calibratedText(v)].filter(Boolean).join(", ")), [shownDay(v.at), `EasyATE ${v.version}`])),
    block(() => section("", verdict.cloneNode(true), ...said ? [paragraph("", said)] : [], ...doubts.length ? [paragraph("", el("b", "", "Keep in mind: "), doubts.join(" "))] : [], ...note ? [paragraph("", el("b", "", "Note: "), note)] : [])),
    block(() => section("", allTestsTable(v))), ...help.length ? [block(() => section("What helps", ...help.map(p => p.cloneNode(true))))] : [],
    ...Array.from({ length: rows }, (_, i) => block(more => section("", chartsOf(v, px + more, few)[i]), 90)),
    block(() => { const s = section("All filters", filtersTable(v)); s.firstChild.append(el("span", "", "level compared with the 300 kHz filter, steepness as the width at −60 dB divided by the one at −3 dB")); return s; }),
    block(() => { const s = section("", el("div", "notes")); s.firstChild.append(...strangersOf(v), paragraph("", "These are the performance tests of the operating manual that need no other instruments, with its limits. The analyzer tests itself here: levels rely on its own test signal, and frequencies on its own crystal. Whether these two are right, and how it does at other frequencies and with strong signals, only other instruments can tell.")); return s; })];
}
function reportOfTests(v) {
  const title = `Factory tests: ${givenTests(v) || "Advantest " + v.model}`, as = { title, day: shownDay(v.at) }; document.title = title;
  return layOut(scale => testsBlocks(v, scale), { ...as, most: 1 }) || layOut(scale => testsBlocks(v, scale, true), { ...as, most: 1 }) || layOut(scale => testsBlocks(v, scale), as);
}
