// The filter check: how much of a signal gets through a filter, a cable or an attenuator, see src/filter.rs. The plot shows one like
// a moment of the past, see waterfall.js: `past.filter` has all of its points, and S and T are made from them for the part in view.
// Levels are in dB, compared with the cables alone. The points are close together only where that matters, so T has a frequency for
// each of them (T.f), and the axis is logarithmic: 1 MHz and 1 GHz are both easy to see.
const FC = { cable: null, list: [], folder: "", last: "", name: "", use: "" };

// ---------- reading and showing one ----------
async function listFilters() { const { cable, list, folder, last } = await api("/api/filters"); Object.assign(FC, { cable, list, folder, last }); }
async function readFilter(name) {
  const about = FC.list.find(f => f.name === name), r = about && await fetch("/filters/" + encodeURIComponent(name)); if (!r?.ok) throw new Error("That one isn't there any more.");
  // where it's from, the names of the columns, then a line for every point
  const [, , ...rows] = (await r.text()).trim().split("\n"), v = { ...about, f: [], db: [], least: [], views: [] };
  for (const row of rows) { const [f, db, least] = row.split(",").map(Number); if (f > 0 && !isNaN(db)) { v.f.push(f); v.db.push(db); v.least.push(least); } }
  return v;
}
// the first one that isn't lower
function placeIn(f, x) { let a = 0, b = f.length; while (a < b) { const m = a + b >> 1; if (f[m] < x) a = m + 1; else b = m; } return a; }
const nearestIn = (f, x) => { const i = clamp(placeIn(f, x), 1, f.length - 1); return x - f[i - 1] < f[i] - x ? i - 1 : i; };
// the level between two points. Nothing is known outside of them
function levelIn(f, levels, x) {
  if (!(x >= f[0] && x <= f.at(-1))) return NaN;
  const i = clamp(placeIn(f, x), 1, f.length - 1); return levels[i - 1] + (levels[i] - levels[i - 1]) * (x - f[i - 1]) / (f[i] - f[i - 1]);
}
const throughAt = (v, f) => levelIn(v.f, v.db, f), leastAt = (v, f) => levelIn(v.f, v.least, f);
// what gets through most and least between two frequencies: {db, f, sure}. It's not sure where there's only noise: then it can be any less
function extremes(v, lo, hi) {
  const all = [lo, hi].map(f => ({ f, db: throughAt(v, f), least: leastAt(v, f) })).filter(p => !isNaN(p.db));
  for (let i = placeIn(v.f, lo); i < v.f.length && v.f[i] <= hi; i++) all.push({ f: v.f[i], db: v.db[i], least: v.least[i] });
  const known = all.map(p => ({ f: p.f, db: Math.max(p.db, p.least), sure: p.db > p.least })); if (!known.length) return null;
  return { most: known.reduce((a, b) => b.db > a.db ? b : a), least: known.reduce((a, b) => b.db < a.db ? b : a) };
}
const wholeOf = v => ({ start: v.f[0], stop: v.f.at(-1) });
// everything fits, with a line of the grid above 0 dB. What it's compared with has to fit as well
function scaleFor(v) {
  const low = Math.min(v.low.db, v.other?.low.db ?? 0), dbdiv = low > -7 ? 1 : low > -14 ? 2 : low > -40 ? 5 : 10;
  return { ref: dbdiv, dbdiv, ndiv: clamp(Math.ceil(-low / dbdiv) + 1, 8, 10) };
}
function showFilter(v) {
  if (!past?.filter) { leavePast(); holdLive(); past.own = { marks, cur }; }
  Object.assign(past, { filter: v, at: v.at, view: wholeOf(v) }); v.scale = scaleFor(v); marks = marksFor(v); cur = 0;
  viewFilter(); showWhen(); renderFilters();
}
async function openFilter(name) { try { showFilter(await readFilter(name)); log(""); } catch (e) { log(e.message, true); } }
function viewFilter() {
  const v = past.filter, o = v.other, R = past.view, all = o ? [...new Set([...v.f, ...o.f.filter(f => f > v.f[0] && f < v.f.at(-1))])].sort((a, b) => a - b) : v.f;
  // one more on both sides, so that the line goes on to the edges
  const f = all.slice(Math.max(0, placeIn(all, R.start) - 1), placeIn(all, R.stop) + 1), by = (R.stop - R.start) / 300, edges = { start: tidy(R.start, R.start / 300), stop: tidy(R.stop, R.stop / 300) };
  T = { ...R, f, levels: f.map(x => throughAt(v, x)), least: f.map(x => leastAt(v, x)), other: o && f.map(x => throughAt(o, x)), ...v.scale, unit: "dB", fresh: true, at: performance.now() };
  S = { ...thenS({ ...R, ...v.scale, unit: "dB", att: 10 }), ...edges, center: tidy((R.start + R.stop) / 2, by), span: tidy(R.stop - R.start, by) };
  $("back").disabled = !v.views.length; fill(); showMarks(); draw();
}
function goInFilter(start, stop) {
  const v = past.filter, all = wholeOf(v), L = Math.log, [a, b] = [L(all.start), L(all.stop)]; if (!(start > 0)) start = all.start;
  const width = clamp(L(stop / start), 0, b - a), mid = clamp(L(start * stop) / 2, a + width / 2, b - width / 2), R = { start: Math.exp(mid - width / 2), stop: Math.exp(mid + width / 2) };
  if (placeIn(v.f, R.stop) - placeIn(v.f, R.start) < 10) return log("That's as close as this measurement gets.");
  if (!sameMove) v.views.push({ view: past.view, scale: v.scale }); clearTimeout(sameMove); sameMove = setTimeout(() => { sameMove = 0; }, 700);
  past.view = R; viewFilter();
}
function backInFilter() {
  clearTimeout(sameMove); sameMove = 0; const was = past.filter.views.pop(); if (!was) return backToLive();
  past.view = was.view; past.filter.scale = was.scale; viewFilter();
}
function scaleFilter(change) { const v = past.filter; v.scale = { ...v.scale, ...change }; viewFilter(); }
function lookAtFilter({ start, stop, scale }) { clearTimeout(sameMove); sameMove = 0; goInFilter(start, stop); scaleFilter(scale ?? scaleFor(past.filter)); log(""); }
// Lines for 1, 2, 3 and so on up to 10, and numbers at 1, 2 and 5: like on paper for such curves
const decades = (R, of) => Array.from({ length: 7 }, (_, e) => of.map(n => n * 10 ** (e + 3))).flat().filter(f => f >= R.start && f <= R.stop);
// below this, the analyzer hears nothing but its own noise
function paintUnknown(c, g, xf, Y) {
  const v = past.filter, end = g.y + g.h + 2; c.fillStyle = "#98a4b11c"; c.beginPath(); c.moveTo(xf(v.f[0]), end);
  v.f.forEach((f, i) => c.lineTo(xf(f), Math.min(Y(v.least[i]), end))); c.lineTo(xf(v.f.at(-1)), end); c.fill();
}
const filterNote = () => { const { filter: v } = past; return v.other ? `   yellow: ${nameOfFilter(v)}   blue: ${nameOfFilter(v.other)}` : "   " + nameOfFilter(v); };
function saveFilterCsv() {
  const v = past.filter, o = v.other, text = (w, f) => isNaN(throughAt(w, f)) ? "" : throughAt(w, f).toFixed(2), quoted = w => `"${nameOfFilter(w).replace(/"/g, "'")}"`;
  if (!o) { const a = el("a"); a.href = "/filters/" + encodeURIComponent(v.name); a.download = v.name; return a.click(); }
  const all = [...new Set([...v.f, ...o.f])].sort((a, b) => a - b), rows = all.map(f => `${f},${text(v, f)},${text(o, f)}`);
  download(new Blob([[`# through, in dB, compared with the cables alone`, `freq_hz,${quoted(v)},${quoted(o)}`, ...rows].join("\n") + "\n"], { type: "text/csv" }), "csv");
}

// ---------- in words ----------
const neat = f => tidy(f, f * .005), fine = f => tidy(f, f * .001);   // three digits or so, and four
// how exact the edges of a range are worth telling
const stepOf = (lo, hi) => Math.min(lo * .001, (hi - lo) / 30);
function rangeText(lo, hi, by = stepOf(lo, hi)) {
  const x = tidy(lo, by), y = tidy(hi, hi > 3 * lo ? by * hi / lo : by), [a, b] = [x, y].map(f => fmtF(f).split(" ")); if (a[1] === b[1]) return `${a[0]}–${b.join(" ")}`;
  return hi < 30 * lo ? `${a[0]}–${+(y * a[0] / x).toPrecision(8)} ${a[1]}` : `${a.join(" ")} to ${b.join(" ")}`;   // 950–1256 MHz
}
const lossText = db => `${Math.max(0, -db).toFixed(1)} dB`, atF = f => fmtF(neat(f)), lossAt = p => p.sure ? lossText(p.db) : `over ${Math.floor(-p.db)} dB`;
const middleOf = b => (b.lo + b.hi) / 2, centerText = b => fmtF(tidy(middleOf(b), (b.hi - b.lo) / 25));
const isNotch = v => v.gap.hi < 1.06 * v.gap.lo;   // narrow enough to say only one frequency
function briefly(v) {
  const b = v.bands[0], at = f => fmtF(tidy(f, f * .002));
  return { lowpass: () => "Low-pass, up to " + at(b.hi), highpass: () => `High-pass, from ${at(b.lo)} on`, bandpass: () => "Band-pass, " + rangeText(b.lo, b.hi), bandstop: () => isNotch(v) ? "Notch at " + at(v.gap.f) : "Band-stop, " + rangeText(v.gap.lo, v.gap.hi),
    attenuator: () => `Attenuator, ${Math.round(-v.plain)} dB`, cable: () => "Like a cable", straight: () => "Everything gets through", uneven: () => "Uneven", several: () => `Lets ${v.bands.length} ranges through`, nothing: () => "Hardly anything gets through" }[v.kind]();
}
// without a name, it's called after what it does
const givenName = v => /^filter-[\d-]+\.csv$/.test(v.name) ? "" : v.name.replace(/\.csv$/, ""), nameOfFilter = v => givenName(v) || briefly(v);

// where it holds back so many dB, next to what it lets through: [from, to, whether that goes on to the end]
function held(v, by, up) {
  const all = v.stops.find(s => s[0] === by)?.[1] ?? [], b = v.bands[0], next = wide => up ? all.find(r => r[0] >= b.hi && wide(r)) : all.findLast(r => r[1] <= b.lo && wide(r));
  // a narrow range only if there's nothing else, and if it isn't narrow compared with what gets through
  const r = next(r => r[1] > 1.1 * r[0]) ?? next(r => r[1] - r[0] > .25 * (b.hi - b.lo));
  return r && [...r, up ? r[1] > .97 * v.stop : r[0] < 5e6 && r[1] > 10 * r[0]];
}
const SIDES = { lowpass: [true], highpass: [false], bandpass: [false, true] };   // up?
const heldParts = (v, by) => SIDES[v.kind].map(up => [up, held(v, by, up)]).filter(p => p[1]).map(([up, [a, b, end]]) => end ? up ? "above " + atF(a) : "below " + atF(b) : rangeText(a, b, (up ? a : b) * .005));
const heldAll = (v, by) => v.stops.some(([n, all]) => n === by && all.some(r => r[0] <= v.bands[0].lo && r[1] >= v.bands.at(-1).hi));
// the most that it holds back up to the ends, and from where on. Best if that isn't far from what it lets through
function heldBest(v) {
  const b = v.bands[0], from = (by, x) => SIDES[v.kind].every(up => { const r = held(v, by, up); return r?.[2] && (up ? r[0] < x * b.hi : r[1] > b.lo / x); });
  const by = [2, 4, Infinity].flatMap(x => [70, 60, 50, 40, 30, 20].map(by => [by, x])).find(([by, x]) => from(by, x))?.[0]; if (by) return `${sentence(heldParts(v, by).join(" and "))}, it holds back ${by} dB or more.`;
  const some = heldParts(v, 20); return some.length ? `It holds back 20 dB or more ${some.map(s => /^\d/.test(s) ? "from " + s.replace("–", " to ") : s).join(" and ")}.` : "It never holds back as much as 20 dB.";
}
// more than any filter should take off where it lets signals through
const tooMuch = v => ["lowpass", "highpass", "bandpass", "bandstop", "several"].includes(v.kind) && v.bands.every(b => b.mid < -10);
// one number to sort them by: how much it takes off where that should be the least. For a cable, that depends on the frequency
const lossOf = v => ["cable", "uneven", "nothing"].includes(v.kind) ? "" : lossText(v.kind === "attenuator" ? v.plain : Math.max(...v.bands.map(b => b.mid)));
// what's easily missed: a bad contact, and that many filters get worse again far away from what they're made for
function careText(v) {
  if (tooMuch(v)) return "That's far too much: most filters take off 1 to 5 dB. Check the plugs first: are they screwed on all the way, and does a pin meet a hole in each of them? With RP-SMA parts, it can be two holes. If that changes nothing, the filter is broken, or not made for 50 Ω, like the ceramic ones from radios and TV sets.";
  const b = v.bands[0], again = (lo, hi) => { const { most } = extremes(v, lo, hi); return `at ${atF(most.f)}, it takes off ${most.db > -.15 ? "nothing at all" : "only " + lossText(most.db)}`; };
  if (v.kind === "highpass" && b.hi < .97 * v.stop) return `Above ${atF(b.hi)}, it lets less through again: ${lossText(extremes(v, b.hi, v.stop).least.db)} less at ${atF(extremes(v, b.hi, v.stop).least.f)}.`;
  const [low, high] = [false, true].map(up => SIDES[v.kind]?.includes(up) && held(v, 20, up));
  if (high && !high[2]) return `From ${atF(high[1])} on, it lets signals through again: ${again(high[1], v.stop)}. That's common for simple filters.`;
  if (low && !low[2]) return `Below ${atF(low[0])}, it lets signals through again: ${again(v.start, low[0])}.`;
  return "";
}
// how much a band-stop filter takes off below and above what it's for
function besideText(v, there) {
  const [a, b] = v.bands, from = a.lo > 1.1 * v.start && atF(a.lo), to = b.hi < .97 * v.stop && atF(b.hi);
  if (tooMuch(v) || Math.abs(a.mid - b.mid) > 1.5) return `It also takes off ${lossText(a.mid)} below that${to || from ? "," : " and"} ${lossText(b.mid)} above it${to ? `, and even more from ${to} on` : from ? `, and even more below ${from}` : ""}.`;
  return `It lets the rest through${to ? `, but only up to ${to}` : from ? `, but only from ${from} on` : ""}, ${there}.`;
}
function wordsFor(v) {
  const b = v.bands[0], end = atF(v.stop), low = v.low, there = b && (tooMuch(v) ? `but takes off ${lossText(b.mid)} even there` : b.mid > -.15 ? "and takes off next to nothing there" : `and takes off ${lossText(b.mid)} there`), good = tooMuch(v) ? "fail" : "pass";
  switch (v.kind) {
    case "lowpass": return [good, "Low-pass filter", `It lets everything up to ${fmtF(fine(b.hi))} through, ${there}. ${heldBest(v)}`];
    case "highpass": return [good, "High-pass filter", `It lets everything from ${fmtF(fine(b.lo))} on through, ${there}. ${heldBest(v)}`];
    case "bandpass": return [good, `Band-pass filter around ${centerText(b)}`, `It lets ${rangeText(b.lo, b.hi)} through, ${there}. ${heldBest(v)}`];
    case "bandstop": { const g = v.gap, most = fmtF(fine(g.f)); return [good, isNotch(v) ? `Notch filter for ${most}` : "Band-stop filter", `It takes out ${rangeText(g.lo, g.hi)}, and most of all ${most}: ${lossAt(g)} less there. ${besideText(v, there)}`]; }
    case "attenuator": { const far = v.flat > .97 * v.stop ? null : extremes(v, v.flat, v.stop); return ["pass", `Attenuator, about ${Math.round(-v.plain)} dB`, `It takes off ${lossText(v.plain)}, and that stays within 1 dB ${far ? `up to ${atF(v.flat)}. Farther up, it's between ${lossText(far.most.db).replace(" dB", "")} and ${lossText(far.least.db)}` : "all the way up to " + end}.`]; }
    case "cable": return ["pass", "A cable, or something that works like one", `The higher the frequency, the more gets lost: ${lossText(throughAt(v, 30e6))} at 30 MHz, ${lossText(throughAt(v, 1e9))} at 1 GHz and ${lossText(throughAt(v, v.stop))} at ${end}.`];
    case "straight": {
      const far = v.flat < .97 * v.stop && extremes(v, v.flat, v.stop).least, same = "there's no real difference to the cables alone";
      return ["", "Everything gets through", `${far && far.db < -1 ? `Up to ${atF(v.flat)}, ${same}. Farther up, it takes off up to ${lossText(far.db)}.` : `${sentence(same)}. For an adapter or a short cable, that's perfect.`} If this should be a filter: is it really in between?`];
    }
    case "uneven": return ["fail", "It lets everything through, but not evenly", `It takes off between ${lossText(v.best.db)} and ${lossText(low.db)}, up and down. That happens if something isn't made for 50 Ω, or if a plug is loose.`];
    case "several": return [tooMuch(v) ? "fail" : "", `It lets ${v.bands.length} ranges through`, "Between them, it holds signals back. Such parts split or join bands, for example for two radios on one antenna."];
    default: return ["fail", "Hardly anything gets through", `Even at its best, at ${atF(v.best.f)}, ${lossText(v.best.db)} are missing. Are all plugs screwed on, and does a pin meet a hole in each of them? If so, it's broken, or made for something above ${end}.`];
  }
}
// [what, its value or several, an explanation]
const PASS = "Where it takes off no more than 3 dB more than at its best";
function numbersOf(v) {
  const b = v.bands[0], some = (...f) => f.filter(f => f < v.stop).map(f => ["At " + fmtF(f), lossText(throughAt(v, f))]), or = (parts, none) => parts.length ? parts : none;
  const loss = b && ["Takes off", lossText(b.mid), "In the middle of what it lets through"], holds = of => [20, 40, 60].map(by => [`Holds back ${by} dB`, or(of(by), heldAll(v, by) ? "everywhere" : "nowhere")]);
  const width = g => [["Center", fmtF(tidy(middleOf(g), stepOf(g.lo, g.hi)))], ["Width", fmtF(tidy(g.hi - g.lo, (g.hi - g.lo) / 100))]];
  switch (v.kind) {
    case "lowpass": return [loss, ["Lets through", "up to " + fmtF(fine(b.hi)), PASS], ...holds(by => heldParts(v, by))];
    case "highpass": return [loss, ["Lets through", `from ${fmtF(fine(b.lo))} on`, PASS], ...holds(by => heldParts(v, by))];
    case "bandpass": return [loss, ["Lets through", rangeText(b.lo, b.hi), PASS], ...width(b), ...holds(by => heldParts(v, by))];
    case "bandstop": { const g = v.gap, off = "How much it takes off there"; return [["Takes out", rangeText(g.lo, g.hi), "Where it takes off 3 dB more than next to that"], ...width(g), ["Most of all", `${lossAt(g)} at ${fmtF(fine(g.f))}`], ...holds(by => v.stops.find(s => s[0] === by)[1].filter(([a, b]) => a <= g.f && b >= g.f).map(r => rangeText(...r))), ["Below that", lossText(b.mid), off], ["Above that", lossText(v.bands[1].mid), off]]; }
    case "attenuator": return [["Takes off", lossText(v.plain)], ["Within 1 dB", "up to " + atF(v.flat)], ...some(435e6, 915e6, 1575e6, 2450e6)];
    case "several": return v.bands.slice(0, 8).map(b => [rangeText(b.lo, b.hi), lossText(b.mid), "How much it takes off there"]);
    case "cable": case "straight": return some(10e6, 30e6, 145e6, 435e6, 915e6, 1575e6, 2450e6);
    default: return [["At its best", `${lossText(v.best.db)} at ${atF(v.best.f)}`], ["At its worst", `${lossAt(v.low)} at ${atF(v.low.f)}`]];
  }
}
// parts of it that are worth a closer look: how steep it is, and how much it takes off where it should take off nothing
function closerOf(v) {
  const b = v.bands[0], all = wholeOf(v), more = (lo, hi, by) => { const r = Math.max(hi / lo, 1.002) ** by; return { start: lo / r, stop: hi * r }; }, flat = db => ({ ref: Math.min(1, Math.ceil(db) + 1), dbdiv: 1, ndiv: 8 });
  const [edges, loss] = { lowpass: () => [{ start: b.hi / 3, stop: b.hi * 4 }, { start: all.start, stop: b.hi * 1.1 }], highpass: () => [{ start: b.lo / 4, stop: b.lo * 3 }, { start: b.lo / 1.1, stop: b.hi }],
    bandpass: () => [more(b.lo, b.hi, 2), more(b.lo, b.hi, .1)], bandstop: () => [more(v.gap.lo, v.gap.hi, 2), all] }[v.kind]?.() ?? []; if (!edges) return [];
  return [["All of it", all, "The whole range"], ["Edges", edges, "How steep it is"], ["What it takes off", { ...loss, scale: flat(b.db) }, "What it lets through, with 1 dB for every line"]];
}

// ---------- what it's needed for ----------
const usedFor = () => { const b = BANDS.find(b => b.id === FC.use); return b ? { name: b.name, lo: b.lo, hi: b.hi } : FC.use > 0 ? { name: "", lo: +FC.use, hi: +FC.use } : null; };
const reach = u => u.lo === u.hi ? fmtF(u.lo) : rangeText(u.lo, u.hi, 1e3);
// The markers: what it's needed for and twice and three times that, or what a filter of this kind is about
function marksFor(v) {
  const at = (f, note) => ({ f, note }), b = v.bands[0], u = usedFor(), edge = "Edge, 3 dB less than at its best", inside = m => m.f >= v.f[0] && m.f <= v.f.at(-1);
  if (u) return [at(middleOf(u), u.name || "What it's for"), at(2 * middleOf(u), "2nd harmonic"), at(3 * middleOf(u), "3rd harmonic")].filter(inside);
  const holds = up => { const r = [40, 20].map(by => [by, held(v, by, up)]).find(r => r[1]); return r ? [at(up ? r[1][0] : r[1][1], `Holds back ${r[0]} dB from here on`)] : []; };
  return ({ lowpass: () => [at(b.hi, edge), ...holds(true)], highpass: () => [at(b.lo, edge), ...holds(false)], bandpass: () => [at(middleOf(b), "Center"), at(b.lo, edge), at(b.hi, edge)],
    bandstop: () => [at(v.gap.f, "The least gets through"), ...[v.gap.lo, v.gap.hi].map(f => at(f, "Edge, 3 dB less than next to it"))], cable: () => [], attenuator: () => [], straight: () => [] }[v.kind]?.() ?? [at(v.best.f, "The most gets through"), at(v.low.f, "The least gets through")]).filter(inside);
}
// what else matters then: twice and three times that, and strong signals next to it, which can disturb a receiver
function restOf(v, u) {
  const near = ALLOC.map(([lo, hi, name]) => ({ lo: lo * 1e6, hi: hi * 1e6, name, tip: "At least so much less of it gets through" })), below = near.filter(n => n.hi <= u.lo).slice(-2), above = near.filter(n => n.lo >= u.hi).slice(0, 2);
  const twice = [[2, "2nd"], [3, "3rd"]].map(([n, th]) => ({ lo: n * u.lo, hi: n * u.hi, name: th + " harmonic", tip: `Transmitters also send a little at ${n} times their frequency` }));
  return [...twice, ...below, ...above].map(r => ({ ...r, most: r.lo < v.stop && extremes(v, r.lo, Math.min(r.hi, v.stop))?.most || null }));
}
function useRows(v, u) {
  const own = extremes(v, u.lo, u.hi), [a, b] = [own.most, own.least].map(p => lossText(p.db)), least = m => m ? `${m.sure ? "≥" : ">"} ${-m.db < 10 ? lossText(m.db) : Math.floor(-m.db) + " dB"}` : "too high to tell";
  return [[[u.name, reach(u)].filter(Boolean), a === b ? a : `${a.split(" ")[0]}–${b}`], ...restOf(v, u).map(r => [[r.name, reach(r)], least(r.most), r.tip])];
}
const little = db => db < .5 ? "next to nothing" : `no more than ${lossText(-db)}`;
function fitText(v, u) {
  const { most, least } = extremes(v, u.lo, u.hi), db = -least.db; if (db >= 9) return ["fail", `Doesn't fit: it takes off ${-most.db < 9 ? "up to " : ""}${lossText(least.db)} there.`];
  return db < 3.5 ? ["pass", `Fits: it takes off ${little(db)} there.`] : ["", `Only just fits: it takes off up to ${lossText(least.db)} there.`];
}
// the same for two of them: which one takes off less of it, and which one holds back more of the rest
function betterText(v, o, u) {
  const [a, b] = [v, o].map(w => ({ name: nameOfFilter(w), db: -extremes(w, u.lo, u.hi).least.db, rest: restOf(w, u) })).sort((a, b) => a.db - b.db);
  if (a.db >= 9) return ["fail", `Neither fits: they take off ${lossText(-a.db)} and more there.`]; if (b.db >= 9) return [a.db < 3.5 ? "pass" : "", `Only ${a.name} fits: it takes off ${little(a.db)} there.`];
  // where only noise is known of one, it can hold back even more. Then the other one is never ahead
  const ahead = (x, y) => x.rest.map((r, i) => [r.most, y.rest[i].most]).filter(([p, q]) => p && q && q.sure && q.db - p.db > 2).length, [na, nb] = [ahead(a, b), ahead(b, a)], more = na && !nb ? a : nb && !na ? b : null;
  if (b.db - a.db < .3) return ["pass", `Both take off ${b.db < .5 ? "next to nothing there" : "about the same there: up to " + lossText(-b.db)}.${more ? ` ${more.name} holds back more of the rest.` : ""}`];
  const both = `up to ${lossText(-a.db)} there, and ${b.name} up to ${lossText(-b.db)}.`;
  return ["pass", more === a ? `${a.name} is better: it takes off only ${both} It also holds back more of the rest.` : `${a.name} takes off less: ${both}${more ? ` But ${b.name} holds back more of the rest.` : ""}`];
}

// ---------- the side panel ----------
async function openFilters() { try { await listFilters(); } catch (e) { log(e.message, true); } renderFilters(); followCheck(); }
async function filterDone(j) {
  await listFilters(); if (j.state !== "done") return;
  if (j.what === "cable") return log("The cable is measured. Now put the filter in between.");
  FC.name = ""; await openFilter(FC.last);
}
const SENDING = { cable: "The analyzer sends its test signal through the cables and measures what arrives…", filter: "The analyzer sends its test signal through what's in between…" };
function renderFilters() {
  if (!panelOpen("fc")) return; const box = $("fccard");
  if (CK.job.state === "running") { box.replaceChildren(progressBox(SENDING[CK.job.what] ?? "Another measurement is running…")); return showCheck(); }
  box.replaceChildren(...past?.filter ? filterParts(past.filter) : stepParts());
}
const plug = (x, name) => `<circle cx="${x}" cy="15" r="10"/><circle cx="${x}" cy="15" r="3.5"/><text x="${x}" y="40">${name}</text>`;
const wiring = part => `<svg class="wiring" viewBox="0 0 300 46" role="img" aria-label="${part ? `The ${part} between the cables from TG OUTPUT and INPUT` : "A cable from TG OUTPUT to INPUT"}"><path d="M47 15C95 15 95 31 150 31S205 15 253 15"/>${plug(37, "TG OUTPUT")}${plug(263, "INPUT")}${part ? `<rect x="117" y="21" width="66" height="20" rx="3"/><text x="150" y="35">${part}</text>` : ""}</svg>`;
function stepParts() {
  const done = FC.cable, old = done && clockNow() - done > 2 * 3600e3, box = htmlOf(`<p>How much of a signal gets through a filter, a cable or an attenuator? The analyzer sends a test signal through it and measures what's left, up to ${maxHz() / 1e9} GHz.</p>
    ${done ? `<div class="box good"><b class="lbl">1. Cables measured ${old ? lasted(clockNow() - done) + " ago" : "at " + hms(done).slice(0, 5)}</b>${old ? "Better measure them again: the analyzer has changed a little since then." : "The filter is compared with this. If you change a cable or an adapter, measure them again."}<div class="btns"><button id="fc-cable">Measure them again</button></div></div>`
      : `<div class="box do"><b class="lbl">1. Connect TG OUTPUT to INPUT</b>${wiring()}Take the antenna off first. Join all cables and adapters that the filter needs, only without the filter.<div class="btns"><button id="fc-cable" class="primary">Measure the cables</button></div></div>`}
    ${done ? `<div class="box do"><b class="lbl">2. Put the filter in between</b>${wiring("filter")}<div class="row"><label for="fc-name">Name</label><input id="fc-name" maxlength="80" autocomplete="off" spellcheck="false" placeholder="For example: 915 MHz no. 1"></div><div class="btns"><button id="fc-go" class="primary">Measure the filter</button></div></div>`
      : `<div class="box"><b class="lbl">2. Put the filter in between</b>That comes next. Both steps together take a minute.</div>`}
    <p class="hint">For parts with 50 Ω that only weaken signals: filters, cables, adapters, attenuators, splitters. Not for amplifiers, and nothing that's connected to a transmitter.</p>`);
  box.querySelector("#fc-cable").onclick = () => startCheck({ do: "cable" });
  if (done) { const name = box.querySelector("#fc-name"), go = box.querySelector("#fc-go"); name.value = FC.name; name.oninput = () => { FC.name = name.value; }; name.onkeydown = e => { if (e.key === "Enter") go.click(); }; go.onclick = () => startCheck({ do: "filter", name: FC.name }); }
  if (S.model && S.tg == null) box.replaceChildren(el("p", "", "This needs a tracking generator, and this model has none."));
  const list = el("div", "files"); list.append(...FC.list.map(v => { const b = el("button", "sv part"); b.append(el("b", "", nameOfFilter(v)), el("span", tooMuch(v) ? "bad" : "", lossOf(v)), el("small", "", givenName(v) ? briefly(v) : dayAndTime(v.at))); b.title = "Checked on " + dayAndTime(v.at); b.onclick = () => openFilter(v.name); return b; }));
  const over = el("div", "over"); over.append(el("b", "lbl2", "Checked so far"), el("span", "", "takes off"));
  return [troubleBox("cable", "filter"), box, ...FC.list.length ? [over, list] : []];
}
// `others`: the same about what it's compared with
function numbersTable(rows, others) {
  // where a line is too short for all of it, it breaks between the parts only
  const t = el("table", "res nums"), cell = (value, cls) => { const td = el("td", cls); [value ?? "–"].flat().forEach((p, i, all) => td.append(el("span", "", p + (i < all.length - 1 ? "," : "")), " ")); return td; };
  for (const [name, value, tip] of rows) { const tr = el("tr"), first = cell(name); if (tip) first.title = tip; tr.append(first, cell(value, "num")); if (others) tr.append(cell(others.find(o => String(o[0]) === String(name))?.[1], "num")); t.append(tr); }
  return t;
}
// Other cables, measured like a filter: the next one has to be compared with them. Only as long as they're still connected
function cablesBox(v) {
  const box = htmlOf(`<div class="box do"><b class="lbl">Are these the cables for your next filter?</b>Leave them as they are, and measure them as the cables. Then the filter is compared with them.<div class="btns"><button id="fc-these">Measure the cables</button></div></div>`);
  box.querySelector("button").onclick = () => { leavePast(); startCheck({ do: "cable" }); }; box.hidden = !["straight", "cable"].includes(v.kind) || v.name !== FC.last || v.cable !== FC.cable; return box;
}
function filterParts(v) {
  const o = v.other, [cls, head, text] = wordsFor(v), care = careText(v), top = htmlOf(`<div class="btns"><button id="fc-more">← Check another one</button></div>`), look = el("div", "btns");
  top.querySelector("#fc-more").onclick = () => leavePast();
  look.append(...closerOf(v).map(([name, part, tip]) => { const b = el("button", "", name); b.title = tip; b.onclick = () => lookAtFilter(part); return b; }));
  const use = htmlOf(`<b class="lbl2">Use it for</b><div class="two"><select id="fc-use" aria-label="Use it for"><option value="">Choose what…</option><option value="f">Another frequency…</option></select><input id="fc-f" aria-label="Frequency" placeholder="for example 906.875M" autocomplete="off" spellcheck="false"></div><div id="fc-fit"></div>`);
  const sel = use.querySelector("select"), own = use.querySelector("input"), typed = FC.use !== "" && !isNaN(FC.use); sel.append(...BANDS.filter(b => b.lo).map(b => new Option(`${b.name}, ${rangeText(b.lo, b.hi, 1e3)}`, b.id)));
  sel.value = typed || FC.use === "f" ? "f" : FC.use; own.hidden = sel.value !== "f"; own.value = typed ? fmtF(+FC.use) : "";
  sel.onchange = () => { chooseUse(sel.value); if (sel.value === "f") $("fc-f").focus(); };
  own.onchange = () => { const f = parseNum(own.value, "freq"); if (f > 0 && f < v.stop) chooseUse(f); else log(`Can't read “${own.value}”. Try 906.875M or 1.09G.`, true); };
  const u = usedFor(); if (u) { const [cls, text] = o ? betterText(v, o, u) : fitText(v, u); use.querySelector("#fc-fit").append(el("p", "verdict " + cls, text), el("b", "lbl2", "How much less gets through"), numbersTable(useRows(v, u), o && useRows(o, u))); }
  const against = htmlOf(`<b class="lbl2">Compare it with</b><select aria-label="Compare it with"><option value="">nothing</option></select>`), others = against.querySelector("select");
  others.append(...FC.list.filter(f => f.name !== v.name).map(f => new Option(givenName(f) ? `${givenName(f)}: ${briefly(f)}` : `${briefly(f)}, ${dayAndTime(f.at)}`, f.name, false, f.name === o?.name))); others.onchange = () => compareFilter(others.value); against.hidden = FC.list.length < 2;
  const files = el("div", "files"); files.append(fileRow({ name: v.name, title: nameOfFilter(v), cells: [], tip: "Show all of it", folder: "filters", open: () => lookAtFilter(wholeOf(v)), change: changeFilter }), el("p", "hint", `Checked on ${dayAndTime(v.at)}${v.model ? ` with an ${v.model}` : ""}`));
  return [top, troubleBox("filter"), el("p", "verdict " + cls, o && givenName(v) ? `${givenName(v)}: ${head[0].toLowerCase() + head.slice(1)}` : head), el("p", "", text), ...care ? [el("p", "", care)] : [], cablesBox(v), ...o ? [pairKeys([nameOfFilter(v), nameOfFilter(o)])] : [], numbersTable(numbersOf(v), o && numbersOf(o)), look,
    el("p", "hint", "3 dB less is half the power, 10 dB less a tenth, 20 dB a hundredth, 40 dB a ten-thousandth. Where the plot is gray, the analyzer can't tell: there it hears only its own noise."), use, against, el("b", "lbl2", "Saved as"), files];
}
function chooseUse(what) { FC.use = String(what); marks = marksFor(past.filter); cur = 0; showMarks(); draw(); renderFilters(); }
async function compareFilter(name) {
  const v = past.filter; try { const o = name ? await readFilter(name) : null; if (past?.filter !== v) return; v.other = o; } catch (e) { log(e.message, true); }
  viewFilter(); showWhen(); renderFilters();
}
async function changeFilter(ask) {
  let j; try { j = await api("/api/filters", ask); await listFilters(); } catch (e) { return log(e.message, true); }
  const v = past?.filter; if (v?.name === ask.name) { if (j.name) v.name = j.name; else return leavePast(); }
  if (past) showWhen(); renderFilters();
}
