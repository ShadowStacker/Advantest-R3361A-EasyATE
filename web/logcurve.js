// What a part of a data log says, as numbers and as curves. The chart below the plot and the report both use this, see logchart.js.
// `data` is what the program tells about that part, see `view` in src/datalog.rs: columns of `step` ms, beginning at `from`.

// The signals keep their colors, and people who see colors in another way can tell them apart in this order, too
const LOG_INKS = ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"];
const nameOfSignal = s => s.name || fmtF(roundTo(s.f, s.half / 20));
const nameOfLog = name => /^log-[\d-]+\.datalog$/.test(name) ? "Data log" : name.replace(/\.datalog$/, "");
const averageOf = list => list.reduce((a, b) => a + b, 0) / list.length;
// a hundredth of a point of the sweep: a frequency isn't known any better
const fineOf = d => Math.max(1, (d.settings.stop - d.settings.start) / 700 / 100);
// `over`: the signal was off the top of the screen, so it was stronger than that
const overSign = over => over ? "> " : "", levelSaid = (v, over, digits = 2) => overSign(over) + fmtL(v, "dBm", digits);
// how far a frequency has moved
const movedF = hz => (hz > 0 ? "+" : "") + minus(fmtF(hz));

// ---------- the time ----------
const TIME_STEPS = [.1, .2, .5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400, 172800, 604800].map(s => s * 1e3);
const exactTime = (t, digits = 1) => hms(t) + (digits ? "." + String(Math.floor((t % 1000 + 1000) % 1000 / 10 ** (3 - digits))).padStart(digits, "0") : "");
// marks for an axis, as [ms, text], no more than `most`. A new day has its date
function timeMarks(from, to, most) {
  const by = TIME_STEPS.find(s => (to - from) / s <= most) ?? Math.ceil((to - from) / most / 6048e5) * 6048e5, zone = new Date(from).getTimezoneOffset() * 6e4, all = [];
  for (let t = Math.ceil((from - zone) / by) * by + zone; t <= to; t += by) all.push([t, hms(t) === "00:00:00" && by >= 1e3 ? dayOf(t) : by < 1e3 ? exactTime(t) : by < 6e4 ? hms(t) : hms(t).slice(0, 5)]);
  return all;
}
// how long, with no more digits than someone needs
const longTime = ms => ms < 1e3 ? Math.round(ms) + " ms" : ms < 1e4 ? +(ms / 1e3).toFixed(1) + " s" : ms < 1728e5 ? lasted(ms) : `${Math.floor(ms / 864e5)} d ${Math.round(ms % 864e5 / 36e5)} h`;

// ---------- rows of the chart ----------
const LOG_ROWS = { level: { name: "Level", part: 3 }, hz: { name: "Frequency", part: 2.2 }, width: { name: "Width", part: 1.6 } };
// A row with one curve for each signal that has something in it. What a curve shows is (value − off) × by. `change`: levels are what has
// changed since the start. `ppm`: so do frequencies, in millionths. `only`: just this signal
function logRow(data, kind, { only = null, change = false, ppm = false, noise = false, hidden = [] } = {}) {
  const curves = [], { settings: { start, stop } } = data;
  data.signals.forEach((s, i) => {
    if (only != null && only !== i || hidden.includes(i) || !s[kind].all) return;
    const off = kind === "hz" ? s.start.hz ?? 0 : kind === "level" && change ? s.start.level ?? s.level.all.mean : 0;
    curves.push({ i, name: nameOfSignal(s), off, by: kind === "hz" && ppm ? 1e6 / s.f : 1, ...s[kind], limit: kind === "level" ? s.limit : null });
  });
  if (kind === "level" && noise && !change && data.noise.all) curves.push({ i: -1, name: "Noise", off: 0, by: 1, ...data.noise });
  if (!curves.length) return null;
  // Levels go from the lowest to the highest. Single frequencies can be far off, so there, the scale leaves out the rarest ones
  let lo = Infinity, hi = -Infinity;
  for (const c of curves) {
    const at = v => (v - c.off) * c.by, all = list => list.filter(v => v != null).sort((a, b) => a - b), rare = kind === "level" ? 0 : .02, low = all(c.lowest), high = all(c.highest), mean = all(c.mean), pick = (l, x) => l[Math.round(x * (l.length - 1))];
    lo = Math.min(lo, at(pick(low, rare)), at(pick(mean, rare / 4))); hi = Math.max(hi, at(pick(high, 1 - rare)), at(pick(mean, 1 - rare / 4)));
  }
  // a limit, if it's near enough
  for (const c of curves) if (c.limit != null) { const l = c.limit - c.off, near = Math.max(6, .6 * (hi - lo)); if (l > lo - near && l < hi + near) { lo = Math.min(lo, l); hi = Math.max(hi, l); } }
  // what's smaller than this is only noise
  const f = Math.max(...data.signals.map(s => s.f)), least = kind === "level" ? .5 : (stop - start) / 700 / (kind === "hz" ? 15 : 4) * (kind === "hz" && ppm ? 1e6 / f : 1), more = Math.max((least - (hi - lo)) / 2, .07 * (hi - lo));
  lo -= more; hi += more; if (kind === "width") lo = Math.max(0, lo);
  const unit = kind === "level" ? change ? "dB" : "dBm" : ppm && kind === "hz" ? "ppm" : "", signed = kind === "hz" || kind === "level" && change;
  const say = (v, digits = 2) => { const x = +v.toFixed(digits), t = unit ? minus(x) : fmtF(v); return (signed && x > 0 ? "+" : "") + (unit ? t : minus(t)); };
  return { kind, curves, lo, hi, unit, signed, say, title: kind === "level" ? change ? "Change of the level, dB" : "Level, dBm" : kind === "hz" ? `Change of the frequency${ppm ? ", ppm" : ""}` : "Width" };
}
// The numbers at its axis, as [value, text]. One or two alone wouldn't tell how much the curve moves, so then they're closer together
function marksOf(row, most) {
  let all = roundOnes(row.lo, row.hi, most); if (all.length < 3) all = roundOnes(row.lo, row.hi, 1.7 * most, [1, 2, 2.5, 5, 10]);
  const digits = [0, 1, 2].find(n => all.every(v => Math.abs(v.toFixed(n) - v) < 1e-6)) ?? 3;
  return all.map(v => [v, row.unit ? (row.signed && v > 0 ? "+" : "") + minus(v.toFixed(digits)) : (row.signed && v > 0 ? "+" : "") + minus(fmtF(v))]);
}
// Collects the same calls as a canvas' path, for an SVG
class PathText { d = ""; moveTo(x, y) { this.d += `M${x.toFixed(1)} ${y.toFixed(1)}`; } lineTo(x, y) { this.d += `L${x.toFixed(1)} ${y.toFixed(1)}`; } closePath() { this.d += "Z"; } }
// The columns with something in them, in pieces: between two pieces there's a break, or the signal was gone. `a`, `b`: from which column to which one
function piecesOf({ mean }, data, a = 0, b = data.sweeps.length - 1) {
  const pieces = []; let last = -Infinity; const far = Math.max(data.reach / data.step, 1.01);
  for (let k = a; k <= b; k++) { if (mean[k] == null) continue; if (k - last > far || emptyBetween(data, last, k)) pieces.push([]); pieces.at(-1).push(k); last = k; }
  return pieces;
}
// When a signal was there, as [column, column, how much of the time], with a sweep counting until the next one. `share`: of the sweeps
function runsOf({ share }, data, a = 0, b = share.length - 1) {
  const runs = [], far = Math.max(1, data.reach / data.step), full = []; for (let k = a; k <= b; k++) if (share[k] != null) full.push(k);
  full.forEach((k, n) => { if (!share[k]) return; const much = Math.ceil(share[k] * 8) / 8, end = full[n + 1] - k <= far ? full[n + 1] : k + 1, was = runs.at(-1); if (was && was[1] === k && was[2] === much) was[1] = end; else runs.push([k, end, much]); }); return runs;
}
// Was there a sweep in between that didn't show it?
function emptyBetween(data, a, b) { for (let k = a + 1; k < b; k++) if (data.sweeps[k]) return true; return false; }
// Draw one piece: a line through the means, and a band from the lowest to the highest. `X(k)`: where column k is, `Y(v)`: where a value is
function drawPiece(piece, { mean, lowest, highest }, X, Y, line, band) {
  const [from, to] = [X(piece[0]), X(piece.at(-1))];
  if (to - from < 2.5) {   // a small diamond, or nobody would see it
    const x = (from + to) / 2, of = v => piece.map(k => Y(v[k])), y = averageOf(of(mean)), a = Math.min(...of(highest)), b = Math.max(...of(lowest)); line.moveTo(x - 1.2, y); line.lineTo(x, y - 1.2); line.lineTo(x + 1.2, y); line.lineTo(x, y + 1.2); line.closePath();
    band.moveTo(x - 1, a); band.lineTo(x + 1, a); band.lineTo(x + 1, b); band.lineTo(x - 1, b); return band.closePath();
  }
  piece.forEach((k, n) => n ? line.lineTo(X(k), Y(mean[k])) : line.moveTo(X(k), Y(mean[k])));
  piece.forEach((k, n) => n ? band.lineTo(X(k), Y(highest[k])) : band.moveTo(X(k), Y(highest[k])));
  for (let n = piece.length - 1; n >= 0; n--) band.lineTo(X(piece[n]), Y(lowest[piece[n]]));
  band.closePath();
}

// ---------- what became of it ----------
// How a level or a frequency went from the start of this part to its end: {change, hourly, clear, soon}. `clear`: whether it's more than
// what comes and goes by chance. `soon`: after so many ms, it stayed within a tenth of the change of where it ended. That needs a change of `least`
function courseOf({ mean }, data, least) {
  const at = []; mean.forEach((v, k) => { if (v != null) at.push([k, v]); }); if (at.length < 6) return null;
  // how much one column differs from the next one
  const v = at.map(p => p[1]), chance = Math.sqrt(averageOf(v.slice(1).map((x, i) => (x - v[i]) ** 2)) / 2);
  // averages of no more columns than it takes, because someone who has just been switched on is quick
  let n = 0, first, last, change; do { n++; first = averageOf(v.slice(0, n)); last = averageOf(v.slice(-n)); change = last - first; } while (n < v.length / 40 && chance / Math.sqrt(n) > .02 * Math.abs(change));
  const clear = Math.abs(change) > 4 * chance / Math.sqrt(n);
  const k0 = averageOf(at.map(p => p[0])), v0 = averageOf(v), slope = at.reduce((s, [k, x]) => s + (k - k0) * (x - v0), 0) / at.reduce((s, [k]) => s + (k - k0) ** 2, 0);
  let soon = null; if (clear && Math.abs(change) > least && at.length > 40 && chance < .05 * Math.abs(change)) { const far = v.findLastIndex(x => Math.abs(x - last) > .1 * Math.abs(change)); if (far >= 0 && far < .8 * v.length) soon = (at[far][0] + 1 - at[0][0]) * data.step; }
  return { change, hourly: slope / data.step * 36e5, clear, soon };
}
const levelCourse = (s, d) => s.level.all && courseOf(s.level, d, .2), hzCourse = (s, d) => s.hz.all && courseOf(s.hz, d, 5 * fineOf(d));
// The analyzer's own test signal, from the first look at it to the last one: {n, level, hz}. The looks right before and after this part count, too
function ownDrift(data) {
  const all = data.checks.filter(c => c.check.level != null), { first, last } = data.in_view, a = all.findLastIndex(c => c.t <= first), b = all.findIndex(c => c.t >= last), seen = all.slice(Math.max(a, 0), b < 0 ? all.length : b + 1).map(c => c.check); if (seen.length < 2) return null; const [from, to] = [seen[0], seen.at(-1)];
  return { n: seen.length, level: to.level - from.level, hz: from.f != null && to.f != null ? to.f - from.f : null };
}

// ---------- in words ----------
// what the two courses say about warming up
function settledText(hz, level) {
  const done = [[hz, "frequency"], [level, "level"]].filter(([c]) => c?.soon).map(([c, what], n) => `the ${what} ${n ? "" : "settled "}after ${longTime(c.soon)}`).join(", ");
  return done && sentence(done) + ": less than a tenth of the change came later.";
}
// The middle of a signal and its width are only known if all of it is in its window
function outText(s) {
  const n = s.level.all?.n, known = s.hz.all?.n ?? 0; if (!n || s.raw || known > .9 * n) return "";
  return known ? `In ${percent(1 - known / n)} of the sweeps, it went beyond its window. Its frequency and its width are about the others.` : "It goes beyond its window, so only its level is known.";
}
const overText = s => s.over ? `It ran off the top of the screen in ${percent(s.over.all)} of the sweeps, so nobody knows how strong it was then.` : "";
// A signal that's narrower than the analyzer's filter looks as wide as the filter: about twice the RBW, 10 dB below the top
function widthText(w, rbw) {
  const [mean, a, b] = [w.mean, w.lowest, w.highest].map(v => fmtF(+v.toPrecision(3)));
  return w.mean < 2.3 * rbw ? `It's narrower than the analyzer's filter (RBW ${fmtF(rbw)}).` : `Width, 10 dB below the top: ${mean}${a === b ? "" : `, from ${a} to ${b}`}.`;
}
function driftText(d) {
  const own = ownDrift(d); return own ? `Meanwhile, the analyzer's own test signal changed by ${plus(own.level.toFixed(2))} dB${own.hz == null ? "" : ` and ${movedF(roundTo(own.hz, fineOf(d)))}`} (${own.n} looks). That much can come from the analyzer itself.` : "";
}
