// Charts for the report and for the side panel, as plain SVG. The page tells their colors: --ink, --dim, --line, --axis, --trace, --paper.
const SVG = "http://www.w3.org/2000/svg";
const drawn = (tag, more, text) => { const e = document.createElementNS(SVG, tag); for (const k in more) e.setAttribute(k, more[k]); if (text != null) e.textContent = text; return e; };
// round numbers for an axis, no more than `most`
function roundOnes(lo, hi, most, steps = [1, 2, 5, 10]) {
  const raw = (hi - lo) / most, p = 10 ** Math.floor(Math.log10(raw)), step = p * steps.find(m => m * p >= raw * .999), all = [];
  for (let n = Math.ceil(lo / step - 1e-9); n * step <= hi + step * 1e-9; n++) all.push(+(n * step).toPrecision(12)); return all;
}
const linePath = points => points.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)}`).join("");
// An empty chart with its axes. `x`, `y`: [from, to]. `xs`, `ys`: the numbers on them, as [value, text]. X() and Y() say where something goes
function chartFrame({ title, wide, high, x, y, xs, ys, unit, side = 0, left = 34, top = 18, foot = 18 }) {
  const right = wide - 4 - side, bottom = high - foot, X = v => left + (v - x[0]) / (x[1] - x[0]) * (right - left), Y = v => top + (y[1] - clamp(v, ...y)) / (y[1] - y[0]) * (bottom - top);
  const svg = drawn("svg", { viewBox: `0 0 ${wide} ${high}`, role: "img", "aria-label": title });
  for (const [v, text] of ys) svg.append(drawn("line", { x1: left, x2: right, y1: Y(v), y2: Y(v), stroke: "var(--line)" }), drawn("text", { x: left - 5, y: Y(v) + 3.5, "text-anchor": "end" }, text));
  if (unit) svg.append(drawn("text", { x: 0, y: top - 8 }, unit));
  for (const [v, text] of xs) { const at = X(v), half = 2.9 * text.length; svg.append(drawn("line", { x1: at, x2: at, y1: bottom, y2: bottom + 4, stroke: "var(--axis)" }), drawn("text", { x: at, y: bottom + 15, "text-anchor": at > wide - half ? "end" : at < half ? "start" : "middle" }, text)); }
  svg.append(drawn("line", { x1: left, x2: right, y1: bottom, y2: bottom, stroke: "var(--axis)" }));
  return { svg, X, Y, x, left, right, top, bottom, wide };
}
// what's under the mouse. `near(x)` tells the closest point as [x, y, text, color], or nothing
function readOut({ svg, X, Y, x, left, right, top, bottom, wide }, near) {
  const line = drawn("line", { y1: top, y2: bottom, stroke: "var(--dim)" }), dot = drawn("circle", { r: 4, stroke: "var(--paper)", "stroke-width": 2 }), tip = drawn("text", { y: top - 8, class: "name" }), all = drawn("g", { visibility: "hidden", class: "readout" }); all.append(line, dot, tip); svg.append(all);
  svg.onpointermove = e => {
    const r = svg.getBoundingClientRect(), at = ((e.clientX - r.left) / r.width * wide - left) / (right - left), hit = at >= -.02 && at <= 1.02 && near(x[0] + clamp(at, 0, 1) * (x[1] - x[0])); if (!hit) return all.setAttribute("visibility", "hidden");
    const [vx, vy, text, color = "var(--trace)"] = hit, px = X(vx), half = px > wide / 2; line.setAttribute("x1", px); line.setAttribute("x2", px); dot.setAttribute("cx", px); dot.setAttribute("cy", Y(vy)); dot.setAttribute("fill", color);
    tip.setAttribute("x", half ? px - 6 : px + 6); tip.setAttribute("text-anchor", half ? "end" : "start"); tip.textContent = text; all.setAttribute("visibility", "visible");
  }; svg.onpointerleave = () => all.setAttribute("visibility", "hidden");
}
const figureOf = (title, ...parts) => { const f = document.createElement("figure"); f.append(...title ? [el("h2", "", title)] : [], ...parts); return f; };
// As much of a name as fits into so many pixels, and how many it takes
const nameInk = document.createElement("canvas").getContext("2d");
function shortName(name, most) {
  nameInk.font = "10.5px " + getComputedStyle(document.body).fontFamily; const wide = s => nameInk.measureText(s).width; let s = name; for (let n = name.length - 1; wide(s) > most && n > 0; n--) s = name.slice(0, n).trimEnd() + "…"; return [s, wide(s)];
}
// Names at the ends of curves, none on top of another
function endNames(names, top, bottom) { names.sort((a, b) => a.y - b.y); for (let i = 1; i < names.length; i++) names[i].y = Math.max(names[i].y, names[i - 1].y + 12); for (let i = names.length - 1, most = bottom; i >= 0; i--, most -= 12) names[i].y = clamp(names[i].y, top + 12 * i, most); return names; }
// Curves over a setting, a frequency or the time. `curves`: [{name, points: [[x, y]], color}]. `least`: how many dB it shows at least, and
// `dots` for something that has only a few steps. `marks`: [x, text], a line across the chart. `sayX`: a number of the x axis as text. `names`:
// whether the curves have to be told apart
function curveChart({ title, name = title, wide = 700, high, curves, sayX = minus, most = wide / 68, unit = "dBm", least = 4, dots = false, marks = [], hover = true, whole = false, names = curves.length > 1 }) {
  const all = curves.flatMap(c => c.points), xs = all.map(p => p[0]), ys = all.map(p => p[1]), x = [Math.min(...xs), Math.max(...xs)], many = names, tint = c => c.color ?? "var(--trace)", short = many ? curves.map(c => shortName(c.name, Math.min(170, .3 * wide))) : [];
  let [lo, hi] = [Math.min(...ys), Math.max(...ys)]; const more = Math.max(least - (hi - lo), .16 * (hi - lo)); lo -= more * .5; hi += more * .5; const step = roundOnes(lo, hi, high / 26), by = step.length > 1 ? step[1] - step[0] : 1;
  const f = chartFrame({ title: name, wide, high, x, y: [lo, hi], xs: (whole ? roundOnes(...x, Math.min(most, x[1] - x[0] || 1)) : roundOnes(...x, most)).map(v => [v, sayX(v)]), ys: step.map(v => [v, minus(by < 1 ? v.toFixed(1) : v)]), unit, side: many ? 20 + Math.max(...short.map(([, w]) => w)) : 0 }), { svg, X, Y } = f;
  svg.append(...marks.map(([at]) => drawn("line", { x1: X(at), x2: X(at), y1: f.top, y2: f.bottom, stroke: "var(--dim)", "stroke-dasharray": "2 3" })), ...marks.map(([at, text], i) => { const px = X(at), end = px > wide * .7; return drawn("text", { x: end ? px - 5 : px + 5, y: f.bottom - 6 - 13 * i, "text-anchor": end ? "end" : "start", class: "halo" }, text); }));
  for (const c of curves) {
    const p = c.points.map(([a, b]) => [X(a), Y(b)]); svg.append(drawn("path", { d: linePath(p), fill: "none", stroke: tint(c), "stroke-width": 1.75, "stroke-linejoin": "round" }));
    if (dots && wide > 40 * p.length ** .5) svg.append(...p.map(([a, b]) => drawn("circle", { cx: a.toFixed(1), cy: b.toFixed(1), r: many ? 1.9 : 2.6, fill: tint(c), ...many ? {} : { stroke: "var(--paper)", "stroke-width": 1 } })));
  }
  if (many) for (const n of endNames(curves.map((c, i) => ({ text: short[i][0], y: Y(c.points.at(-1)[1]), color: tint(c) })), f.top, f.bottom)) svg.append(drawn("line", { x1: f.right + 5, x2: f.right + 13, y1: n.y, y2: n.y, stroke: n.color, "stroke-width": 3 }), drawn("text", { x: f.right + 17, y: n.y + 3.5, class: "end" }, n.text));
  if (hover) readOut(f, v => { let hit = null; for (const c of curves) for (const [a, b] of c.points) if (!hit || Math.abs(a - v) < Math.abs(hit[0] - v) - 1e-9) hit = [a, b, `${many ? c.name + ", " : ""}${sayX(a)}: ${fmtL(b, unit, 1)}`, tint(c)]; return hit; });
  return title ? figureOf(title, svg) : svg;
}
// Bars from the left. `rows`: [{name, value, text, color}]
function barChart({ title, wide = 700, rows, left = 150, room = 120, each = 20 }) {
  const top = Math.max(...rows.map(r => r.value), 1e-12), svg = drawn("svg", { viewBox: `0 0 ${wide} ${each * rows.length + 4}`, role: "img", "aria-label": title });
  rows.forEach((r, i) => {
    const y = 2 + each * i, long = Math.max(2, r.value / top * (wide - left - room)), round = Math.min(3, long / 2), q = .4477 * round, h = each - 7, end = +(left + long).toFixed(1);
    svg.append(drawn("text", { x: left - 8, y: y + h / 2 + 3.7, "text-anchor": "end", class: "end" }, shortName(r.name, left - 10)[0]), drawn("path", { d: `M${left} ${y}H${end - round}C${end - q} ${y} ${end} ${y + q} ${end} ${y + round}V${y + h - round}C${end} ${y + h - q} ${end - q} ${y + h} ${end - round} ${y + h}H${left}Z`, fill: r.color ?? "var(--trace)" }), drawn("text", { x: left + long + 6, y: y + h / 2 + 3.7, class: "end" }, r.text));
  });
  return title ? figureOf(title, svg) : svg;
}
