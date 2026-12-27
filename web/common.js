// What the page and the transmitter report both use: numbers as text, and small helpers.
const clamp = (v, lo, hi) => Math.min(Math.max(v, lo), hi);
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

// ---------- numbers as text ----------
function fmtF(hz) {
  if (hz == null || isNaN(hz)) return "";
  const a = Math.abs(hz);
  if (a >= 1e9) return +(hz / 1e9).toFixed(6) + " GHz";
  if (a >= 1e6) return +(hz / 1e6).toFixed(6) + " MHz";
  if (a >= 1e3) return +(hz / 1e3).toFixed(3) + " kHz";
  return +hz.toFixed(1) + " Hz";
}
function fmtT(s) { return s >= 1 || !s ? +s.toFixed(3) + " s" : s >= 1e-3 ? +(s * 1e3).toFixed(3) + " ms" : +(s * 1e6).toFixed(1) + " µs"; }
function fmtL(v, unit = "dBm", digits = 1) { const t = v.toFixed(digits); return (+t === 0 ? t.replace("-", "") : t.replace("-", "−")) + " " + unit; }
// a real minus sign instead of a hyphen, and none for −0.00
const minus = s => String(s).replace(/(^|[\s(])-(?=0+(\.0+)?(?![\d.]))/g, "$1").replace(/(^|[\s(])-(?=\d)/g, "$1−");
const plus = v => (v > 0 ? "+" : "") + minus(v);
const sentence = s => s[0].toUpperCase() + minus(s).slice(1);
function watts(w) {
  const [by, unit] = [[1, "W"], [1e3, "mW"], [1e6, "µW"], [1e9, "nW"]].find(([by]) => w * by >= .995) ?? [1e12, "pW"];
  return `${by === 1 ? +w.toFixed(1) : +(w * by).toPrecision(2)} ${unit}`;
}
const wattsOf = dbm => watts(10 ** (dbm / 10 - 3));
// no more digits than a step of this size is worth
const roundTo = (f, step) => { const p = 10 ** Math.floor(Math.log10(step)); return +(Math.round(f / p) * p).toPrecision(12); };

// ---------- curves ----------
// the first one that isn't lower
function placeIn(f, x) { let a = 0, b = f.length; while (a < b) { const m = a + b >> 1; if (f[m] < x) a = m + 1; else b = m; } return a; }
// the level between two points. Nothing is known outside of them
function levelIn(f, levels, x) {
  if (!(x >= f[0] && x <= f.at(-1))) return NaN;
  const i = clamp(placeIn(f, x), 1, f.length - 1); return levels[i - 1] + (levels[i] - levels[i - 1]) * (x - f[i - 1]) / (f[i] - f[i - 1]);
}
