// What a series tells about a radio: its power with every setting, across the band, and while it keeps sending. See src/transmitter/series.rs.
// Like in limits.js, `v` is the file of a check, and levels are as the radio sends them.
const SERIES = [["power", "Power settings"], ["band", "Across the band"], ["steady", "A minute without a break"]];
const runOf = (v, name) => { const p = v.series?.[name]; return p?.points?.length ? p : null; };
const dB = (n, digits = 1) => `${Math.abs(n).toFixed(digits)} dB`, isNumber = x => typeof x === "number";
// As {points: [[setting, dBm]], best, enough, own, named}. `best`: the point with the most power. `enough`: the lowest setting from which
// on nothing is more than half a dB below that. `own`: the setting that a node had before, and `was` if that's more than it could have here.
// `tried`: its firmware would allow more. `named`: someone has set it, and typed in names. `typed`: these are numbers, so only `unit` is left of them
function powerCurve(v) {
  const p = runOf(v, "power"); if (!p) return null; const sent = p.points.map(([set, dbm]) => [set, sentAt(v, p.f, dbm)]), typed = typedSettings(sent, p.of), points = typed?.points ?? sent, best = points.reduce((a, b) => b[1] > a[1] ? b : a), named = !points.every(([set]) => isNumber(set));
  let enough = points.length - 1; while (enough > 0 && points[enough - 1][1] >= best[1] - .5) enough--; const node = v.notes.node, own = node?.own?.power, last = points.at(-1)[0];
  return { points, best, enough: points[enough], named, typed: !!typed, unit: typed?.unit ?? "", by: p.by, own: isNumber(own) ? points.find(([set]) => set === own) ?? null : null, was: own > last ? own : null, tried: node?.limit < node?.most };
}
// What someone has typed in for an SDR is often a number: “-30, -20, -10”, or “10 %, 20 %”. From five on, a curve says more about them than names
// do. But only if a higher number means more power, and not that more of it is taken off
function typedSettings(points, of = points.length) {
  const all = points.map(([set]) => isNumber(set) ? null : String(set).replace("−", "-").match(/^([+-]?\d+(?:\.\d+)?)\s*(\D{0,4})$/)); if (of < 5 || !all.every((m, i) => m && m[2] === all[0][2] && all.findIndex(n => +n[1] === +m[1]) === i)) return null;
  const sorted = points.map(([, dbm], i) => [+all[i][1], dbm]).sort((a, b) => a[0] - b[0]); return sorted.at(-1)[1] < sorted[0][1] ? null : { points: sorted, unit: all[0][2] };
}
function bandCurve(v) {
  const p = runOf(v, "band"); if (!p) return null; const points = p.points.map(([f, dbm]) => [f, sentAt(v, f, dbm)]).sort((a, b) => a[0] - b[0]);
  return { points, best: points.reduce((a, b) => b[1] > a[1] ? b : a), least: points.reduce((a, b) => b[1] < a[1] ? b : a), by: p.by };
}
// `change`: how much stronger or weaker it is at the end than at the start, from a tenth of the points each
function steadyCurve(v) {
  const p = runOf(v, "steady"); if (!p) return null; const points = p.points.map(([t, dbm]) => [t, sentAt(v, v.result.f, dbm)]), n = Math.max(1, Math.round(points.length / 10)), mean = l => l.reduce((a, b) => a + b[1], 0) / l.length;
  return { points, change: mean(points.slice(-n)) - mean(points.slice(0, n)), secs: points.at(-1)[0] + points[0][0], share: p.share, by: p.by };
}
// each of them in a sentence
const settingText = (set, unit) => !isNumber(set) ? `“${set}”` : unit ? `${minus(set)} ${unit}` : minus(set);
function saidOfPower({ points, best, enough, named, unit, own, was, tried }) {
  const [last] = points.at(-1), say = set => settingText(set, unit), top = `${wattsOf(best[1])} (${fmtL(best[1])})`; if (points.length < 2) return `With ${say(points[0][0])}, it sends ${top}.`;
  if (named) return `The most is ${top}, with ${say(best[0])}. ${points.filter(p => p !== best).map(([set, dbm]) => `With ${say(set)}, it's ${dB(best[1] - dbm)} less`).join(". ")}.`;
  const more = enough[0] === last ? tried ? `It gets stronger up to ${minus(last)}, and higher settings weren't tried.` : `It gets stronger up to its highest setting, ${say(last)}.` : `From ${say(enough[0])} on, more doesn't help: up to ${say(last)}, everything is within half a dB.`;
  return `The most is ${top}. ${more}${own ? ` It was set to ${minus(own[0])}, and that's ${wattsOf(own[1])}.` : isNumber(was) ? ` It was set to ${minus(was)}. If that's too much for its module, turn it down in its app.` : ""}`;
}
const saidOfBand = ({ points, best, least }) => { const by = best[1] - least[1]; return points.length < 2 ? `At ${fmtF(best[0])}, it sends ${wattsOf(best[1])} (${fmtL(best[1])}).` : `From ${fmtF(points[0][0])} to ${fmtF(points.at(-1)[0])}, its power stays within ${dB(by)}. ${by < .3 ? "" : `The most is ${wattsOf(best[1])} at ${fmtF(best[0])}, the least ${wattsOf(least[1])} at ${fmtF(least[0])}.`}`.trim(); };
function saidOfSteady({ change, secs, share, by }) {
  const long = `${Math.round(secs)} s`, air = by === "node" && share < .97 ? `, on the air for ${Math.round(100 * share)}% of the time` : "";
  return Math.abs(change) < .15 ? `It keeps its power: after ${long}${air}, it's as strong as at the start.` : `After ${long}${air}, it's ${dB(change)} ${change < 0 ? "weaker" : "stronger"} than at the start.${change < -1 ? " It gets warm, and then it does less." : ""}`;
}
const curveOf = { power: powerCurve, band: bandCurve, steady: steadyCurve }, saidOf = { power: saidOfPower, band: saidOfBand, steady: saidOfSteady };
// why a part is empty, even though it was asked for
const whyEmpty = (v, part) => v.series?.[part]?.why === "repeats" ? "This node passes on what others send. With another frequency, it would lose that setting, so EasyATE leaves it where it is."
  : v.series?.[part]?.why === "rating" ? "The attenuator gets about as much power as it's made for. For a whole minute, that would be too much, so EasyATE leaves this out." : "";
// the chart for a part, for a page of the report or for the narrow panel
function partChart(part, c, { title, wide, high, hover = true }) {
  if (part === "power") return c.named ? barChart({ title, wide, rows: c.points.map(([set, dbm]) => ({ name: String(set), value: 10 ** (dbm / 10), text: `${wattsOf(dbm)}, ${fmtL(dbm)}` })), left: Math.min(150, wide * .3, 14 + 7 * Math.max(...c.points.map(([set]) => String(set).length))), room: 104 })
    : curveChart({ title, wide, high, curves: [{ points: c.points }], most: wide / 34, whole: true, dots: true, hover, sayX: v => minus(v), marks: [...c.enough[0] !== c.points.at(-1)[0] ? [[c.enough[0], `enough: ${minus(c.enough[0])}`]] : [], ...c.own && c.own[0] !== c.enough[0] ? [[c.own[0], `was set to ${minus(c.own[0])}`]] : []] });
  if (part === "band") return curveChart({ title, wide, high, curves: [{ points: c.points }], dots: true, hover, sayX: fmtF });
  return curveChart({ title, wide, high, curves: [{ points: c.points }], hover, sayX: s => `${+s.toFixed(1)} s` });
}
