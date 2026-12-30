// The factory's own tests: what the results of src/factory.rs mean, in words, as numbers and as charts. The side panel and the report both
// use this. A test is {id, pass, rows}, some with curves. In a row, `of` is the filter, the span or the frequency that `value` is for, and
// `lo` and `hi` are its limits. `pass` is null if that can't be told.
const spanText = r => `in a span of ${fmtF(r.of)}`, filterText = r => fmtF(r.of) + " filter", upToText = (hi, unit, digits = 0) => "≤ " + fmtL(hi, unit, digits), threeDigits = hz => fmtF(+hz.toPrecision(3));
const AGED = "These filters age slowly. They can be adjusted inside the analyzer, which takes its service manual.";
// `of`: where the operating manual describes it. `at`: what a value is for. `head`, `cells`: a table of all values, if there are several
const FACTORY = {
  readout: {
    name: "Marker frequency", group: "Frequency", of: "3.6", head: ["Span", "Off by", "Allowed"], cells: r => [fmtF(r.of)], value: r => movedF(r.value), limit: r => "±" + fmtF(r.hi), at: spanText,
    about: "The marker sits on the analyzer's own 30 MHz signal. How far off is the frequency that it reads? In a wide span, that may be more.",
    fix: "Run CAL ALL in the calibration wizard, leave FREQ CORR on, and repeat the tests.",
  },
  counter: {
    name: "Frequency counter", group: "Frequency", of: "3.7", value: r => movedF(r.value), limit: () => "±1 Hz", at: () => "at 30 MHz",
    about: "The counter reads the same signal to 1 Hz. Both get their clock from the same crystal. So this tells whether it counts right, but not whether the crystal is right.",
    fix: "Repeat the tests. If it's wrong again, the counter has a fault.",
  },
  drift: {
    name: "Drift in a minute", group: "Frequency", of: "3.2", value: r => `${Math.round(r.value)} Hz`, limit: r => "≤ " + fmtF(r.hi), at: () => "in one minute",
    about: "How far the analyzer's oscillator wanders within a minute. The line that it leaves at 0 Hz shows that.",
    fix: "Let the analyzer warm up for an hour, away from drafts, and repeat the tests.",
  },
  sideband: {
    name: "Noise beside a signal", group: "Frequency", of: "3.1", value: r => fmtL(r.value, "dBc/Hz"), limit: r => upToText(r.hi, "dBc/Hz"), at: r => fmtF(r.of) + " away from it",
    about: "Every oscillator is a little restless, and that puts noise on both sides of a signal. Next to a strong one, weak ones drown in it. The number is for a bandwidth of 1 Hz, compared with the signal (dBc/Hz).",
    fix: "Move away what shakes or hums, like a fan or a power supply, and repeat the tests. If it stays, an oscillator inside or its supply needs a repair. In an analyzer of this age, dried-out capacitors are the first suspects.",
  },
  width: {
    name: "Filter widths", group: "Filters", of: "3.3", head: ["Filter", "Width", "Off by", "Allowed"], cells: r => [fmtF(r.of), r.value == null ? "–" : threeDigits(r.value)], value: r => plus((100 * (r.value / r.of - 1)).toFixed(1)) + "%", limit: () => "±20%", at: r => filterText(r) + (r.value == null ? "" : `: ${threeDigits(r.value)} wide`),
    about: "How wide each RBW filter really is, 3 dB below its top.", fix: AGED,
  },
  level: {
    name: "Filter levels", group: "Filters", of: "3.10", head: ["Filter", "Reads", "Allowed"], cells: r => [fmtF(r.of)], value: r => plus(r.value.toFixed(2)) + " dB", limit: r => `±${r.hi} dB`, at: r => filterText(r) + ", compared with 300 kHz",
    about: "A signal should read the same with every filter. Here, all of them are compared with the one of 300 kHz.",
    fix: "Run CAL ALL in the calibration wizard, leave CAL CORR on, and repeat the tests. CAL ALL corrects exactly this.",
  },
  steep: {
    name: "Filter steepness", group: "Filters", of: "3.4", head: ["Filter", "Wider", "Allowed"], cells: r => [fmtF(r.of)], value: r => r.value.toFixed(1) + " times", limit: r => `≤ ${r.hi} times`, at: filterText,
    about: "How much wider a filter is 60 dB below its top than 3 dB below it. The less, the better a weak signal shows up next to a strong one.", fix: AGED,
  },
  quasi: {
    name: "Quasi-peak filters", group: "Filters", of: "3.5", head: ["Filter", "Width", "Allowed"], cells: r => [fmtF(r.of)], value: r => threeDigits(r.value), limit: r => `${fmtF(r.lo).replace(/ .*/, "")} to ${fmtF(r.hi)}`, at: filterText,
    about: "Three more filters, for measuring interference by the international rules (CISPR). How wide they are, 6 dB below their top.", fix: AGED,
  },
  noise: {
    name: "Own noise", group: "Weak signals", of: "3.8", value: r => fmtL(r.value), limit: r => upToText(r.hi, "dBm", 1), at: r => `at ${fmtF(r.of)}, in a 300 Hz filter`,
    about: "The analyzer's own noise in a 300 Hz filter, without attenuation. It can't show anything that's weaker than that.",
    fix: "If there's too much noise everywhere although the level check of the calibration wizard passes, the analyzer's input has lost strength. Too strong a signal can do that. CAL ALL makes up for it in the levels, but not in the noise.",
  },
  false: {
    name: "False signals", group: "Weak signals", of: "3.9", head: ["Frequency", "Level", "Comes from"], value: r => fmtL(r.value), limit: () => upToText(-100, "dBm"), at: r => "at " + fmtF(roundTo(r.of, 1e4)),
    about: "Lines that the analyzer shows although nothing comes in. Its own clocks can make them.",
    fix: "Close INPUT with a 50-ohm terminator and repeat the tests. If the lines stay, look for a loose cable or cover inside.",
  },
  leak: {
    name: "Generator leakage", group: "Weak signals", of: "4.15", value: r => fmtL(r.value), limit: r => upToText(r.hi, "dBm"), at: r => "at " + fmtF(roundTo(r.of, 1e7)),
    about: "How much of the tracking generator's signal the analyzer sees without a cable between them. The filter check can't look any deeper.",
    fix: "Are the connectors tight, and all screws of the covers in? Then repeat the tests.",
  },
};
// where a line comes from that stands out although nothing is connected
const FROM = { own: "the analyzer itself", outside: "outside", gone: "nobody knows, it's gone", unclear: "not clear" };
const FROM_SAID = {
  outside: "Lines from outside are no fault. They get in through INPUT, even if nothing is connected there.", gone: "What's there only for a moment isn't one of the analyzer's own lines, because these stay.", unclear: "What's not clear changed by itself, or something else was in the way. Repeat the tests with a 50-ohm terminator on INPUT: a line that's gone then came from outside.",
};

// ---------- what came out ----------
const testOf = (v, id) => v.tests.find(t => t.id === id), testsIn = v => Object.keys(FACTORY).map(id => testOf(v, id)).filter(Boolean), hasGenerator = v => v.model.startsWith("R3361"), testsFor = v => Object.keys(FACTORY).filter(id => id !== "leak" || hasGenerator(v)), testsLeft = v => testsFor(v).filter(id => !testOf(v, id));
const notTested = v => testsLeft(v).length ? `Not tested: ${testsLeft(v).map(id => FACTORY[id].name.toLowerCase()).join(" and ")}.` : "";
const givenTests = v => /^factory-tests-[\d-]+\.json$/.test(v.name) ? "" : v.name.replace(/\.json$/, "");
// how close to its limit a value is, to find the one that counts
const usedUp = r => r.value == null ? Infinity : r.lo != null ? Math.abs(2 * r.value - r.hi - r.lo) / (r.hi - r.lo) : r.value - r.hi;
const worstOf = t => t.rows.filter(r => !r.kind || r.kind === "own").sort((a, b) => usedUp(b) - usedUp(a))[0], valueText = (id, r) => r.value == null ? "not measurable" : FACTORY[id].value(r);
// a test in one line: {value, limit, at}
function shortOf(t) {
  const { limit, at } = FACTORY[t.id], r = worstOf(t); if (!r) return { value: "none", limit: limit(), at: "from 500 kHz up" };
  const own = t.rows.filter(r => r.kind === "own").length; return { value: valueText(t.id, r), limit: limit(r), at: at(r) + (own > 1 ? `, the strongest of ${own}` : "") };
}
function verdictOfTests(v) {
  const bad = v.tests.filter(t => !t.pass).length, n = v.tests.length;
  return bad ? ["fail", `${bad} of ${n} tests failed`] : ["pass", testsLeft(v).length ? `The first ${n} tests passed` : `All ${n} tests passed`];
}
const calibratedText = v => v.calibrated ? `CAL ALL ${v.calibrated.found ? "before" : "on"} ${dateOf(v.calibrated.at)}` : "nobody knows when CAL ALL ran";
// what can make the results worse than the analyzer is
function doubtsOf(v) {
  return [v.warm === false && "It hadn't warmed up for half an hour yet. Until then, frequencies and levels move.", !v.corrected && "Its corrections were off (CAL CORR, FREQ CORR). The factory's limits are meant with them."].filter(Boolean);
}
async function readTests(name) { const r = await fetch("/factory-tests/" + encodeURIComponent(name)); if (!r.ok) throw new Error("That file isn't there any more."); return { ...await r.json(), name }; }

// ---------- charts ----------
// Curves of [x, y] with a limit. `x`, `y`: [from, to]. `limits`: pieces of its line. `named`: [x, y, text], the text goes above that point.
// With "under" or "beside" as the fourth, it goes there
function limitChart({ title, name, wide, high, x, y, sayX, unit, sayY = v => fmtL(v, unit), curves, limits, named, dots }) {
  const f = chartFrame({ title: name, wide, high, x, y, xs: roundOnes(...x, wide / 62).map(v => [v, sayX(v)]), ys: roundOnes(...y, high / 26).map(v => [v, minus(v)]), unit }), { svg, X, Y } = f, line = p => linePath(p.map(([a, b]) => [X(a), Y(b)]));
  svg.append(drawn("path", { d: limits.map(line).join(""), fill: "none", stroke: "var(--dim)", "stroke-width": 1.5, "stroke-dasharray": "5 4" }));
  for (const { points, color = "var(--trace)" } of curves) {
    svg.append(drawn("path", { d: line(points), fill: "none", stroke: color, "stroke-width": 1.4, "stroke-linejoin": "round" })); if (dots) svg.append(...points.map(([a, b]) => drawn("circle", { cx: X(a).toFixed(1), cy: Y(b).toFixed(1), r: 1.9, fill: color })));
  }
  const taken = []; for (const [a, b, text, where] of named) {
    const half = 2.6 * text.length, at = clamp(X(a) + (where === "beside" ? half + 5 : 0), f.left + half, f.right - half), y = Y(b) + ({ under: 12, beside: 3.5 }[where] ?? -4); if (taken.some(([p, q, h]) => Math.abs(p - at) < half + h + 3 && Math.abs(q - y) < 11)) continue;
    taken.push([at, y, half]); svg.append(drawn("text", { x: at, y, "text-anchor": "middle", class: "halo" }, text));
  }
  // (what's under the mouse shows in the same line, and tells the name, too)
  if (curves.length > 1) { const names = drawn("g", { class: "names" }), y1 = f.top - 11; let x1 = f.left + 2; for (const c of curves) { names.append(drawn("line", { x1, x2: x1 + 8, y1, y2: y1, stroke: c.color, "stroke-width": 3 }), drawn("text", { x: x1 + 12, y: f.top - 8, class: "end" }, c.name)); x1 += 20 + 5.6 * c.name.length; } svg.append(names); }
  readOut(f, at => { let hit = null; for (const c of curves) for (const [a, b] of c.points) if (!hit || Math.abs(a - at) < Math.abs(hit[0] - at)) hit = [a, b, `${c.name ? c.name + ", " : ""}${sayX(a)}: ${sayY(b)}`, c.color]; return hit; });
  return title ? figureOf(title, svg) : svg;
}
const curvePoints = ({ start, stop, levels }, from = 0) => levels.map((l, i) => [start + i * (stop - start) / (levels.length - 1), l]).slice(from);
// No more points than someone can see. The highest one of each group stays, like on the analyzer's own screen
function fewer(points, most) { const n = Math.ceil(points.length / most), out = []; for (let i = 0; i < points.length; i += n) out.push(points.slice(i, i + n).reduce((a, b) => b[1] > a[1] ? b : a)); return out; }
const sayGHz = f => f ? fmtF(roundTo(f, 1e6)) : "0", topIn = points => Math.max(...points.map(p => p[1])), bottomIn = points => Math.min(...points.map(p => p[1]));
const TEST_CHARTS = {
  sideband(t, asked) {
    const points = fewer(curvePoints(t.curve).map(([f, l]) => [f / 1e3, l]), asked.wide), { hi, pass } = t.rows[0], text = `Limit ${minus(hi)}`; // only the ends count, 20 kHz away
    return limitChart({ ...asked, x: [-20, 20], y: [10 * Math.floor(Math.min(bottomIn(points), hi - 8) / 10), hi + 50], sayX: v => minus(+v.toFixed(1)) + " kHz", unit: "dBc/Hz", curves: [{ points }], limits: [[[-20, hi], [-17, hi]], [[17, hi], [20, hi]]], named: [pass ? [20, Math.max(hi, topIn(points.filter(p => p[0] > 9))), text] : [-17, hi, text, "beside"]] });
  },
  noise(t, asked) {
    const points = t.rows.map(r => [r.of, r.value]), limit = t.rows.map(r => [r.of, r.hi]), [first, last] = [points[0][0], points.at(-1)[0]];
    return limitChart({ ...asked, x: [0, last + first], y: [Math.floor(bottomIn(points)) - 2, Math.max(topIn(limit), topIn(points)) + 3], sayX: sayGHz, unit: "dBm", curves: [{ points }], limits: [limit], named: [[last, limit.at(-1)[1], "Limit", points.at(-1)[1] > limit.at(-1)[1] && "under"]], dots: true });
  },
  drift(t, asked) {
    const middle = (topIn(t.moves) + bottomIn(t.moves)) / 2, points = t.moves.map(([s, hz]) => [s, hz - middle]), half = t.rows[0].hi / 2, most = 1.25 * Math.max(half, topIn(points)), end = points.at(-1)[0], up = points.at(-1)[1] > points[0][1];
    return limitChart({ ...asked, x: [0, end], y: [-most, most], sayX: s => `${+s.toFixed(1)} s`, sayY: movedF, unit: "Hz", curves: [{ points }], limits: [half, -half].map(l => [[0, l], [end, l]]), named: [[up ? 0 : end, half, `Limit: ${fmtF(2 * half)} in all`]] });
  },
  // each as wide as its own filter, so that they can be compared
  steep(t, { inks, ...asked }) {
    const curves = t.shapes.filter(s => s.width).map((s, i) => { const points = curvePoints(s), top = topIn(points), middle = averageOf(points.filter(p => p[1] > top - 3).map(p => p[0])); return { name: fmtF(s.of), color: inks[i], points: points.map(([f, l]) => [(f - middle) / s.width, l - top]).filter(([x]) => Math.abs(x) <= 10) }; }), half = t.rows[0].hi / 2;
    return curves.length ? limitChart({ ...asked, x: [-10, 10], y: [-80, 0], sayX: v => minus(+v.toFixed(1)) + (Math.abs(v) === 10 ? " widths" : ""), unit: "dB", curves, limits: [[[-half, -60], [half, -60]]], named: [[half, -60, "Limit"]] }) : null;
  },
  false(t, asked) {
    const points = t.curves.flatMap(c => fewer(curvePoints(c), Math.ceil(asked.wide / t.curves.length))), stop = roundTo(points.at(-1)[0], 1e8), over = t.rows.filter(r => r.value > r.hi).sort((a, b) => (b.kind === "own") - (a.kind === "own")), hi = Math.max(-80, 10 * Math.ceil((topIn(points) + 8) / 10));
    return limitChart({ ...asked, x: [0, stop], y: [-110, hi], sayX: sayGHz, unit: "dBm", curves: [{ points }], limits: [[[0, -100], [stop, -100]]], named: [[stop, -100, "Limit −100"], ...over.map(r => [r.of, topIn([[r.of, r.value], ...points.filter(p => Math.abs(p[0] - r.of) < .006 * stop)]), r.kind])] });
  },
  leak(t, asked) {
    const all = curvePoints(t.curve, t.from), points = fewer(all, asked.wide), stop = all.at(-1)[0], [low, high] = t.rows.map(r => r.hi), limits = high == null ? [[[0, low], [stop, low]]] : [[[0, low], [3e9, low]], [[3e9, high], [stop, high]]];
    return limitChart({ ...asked, x: [0, stop], y: [10 * Math.floor(bottomIn(points) / 10), Math.max(high ?? low, topIn(points)) + 8], sayX: sayGHz, unit: "dBm", curves: [{ points }], limits, named: [[stop, high ?? low, `Limit ${minus(high ?? low)}`]] });
  },
};
// `inks`: colors for several curves. Null for a test that has no chart
const testChart = (t, asked) => TEST_CHARTS[t.id]?.(t, { name: FACTORY[t.id].name, ...asked }) ?? null;
