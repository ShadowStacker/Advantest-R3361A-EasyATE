// What a radio may send, and whether it keeps to that: for the transmitter check and its report. `v` is the file of a check, see
// src/transmitter.rs. Its levels are as they arrived at INPUT. Here, what's in between is added, so they're as the radio sends them.

// ---------- the rules ----------
// `most(p, f0, f, own)`: the highest level in dBm that's allowed at f, for a radio with p dBm at f0. Nothing if there's no limit.
// `bands`, in MHz: where such a radio may send.
const CFR = "https://www.law.cornell.edu/cfr/text/47/", BROADCAST = [[47, 74], [87.5, 118], [174, 230], [470, 790]];
const among = (bands, f) => bands.find(([lo, hi]) => f >= lo * 1e6 && f <= hi * 1e6);
const RULES = {
  ham: { name: "Ham radio, USA", of: "47 CFR 97.307", url: CFR + "97.307",
    bands: [[1.8, 2], [3.5, 4], [5.3, 5.41], [7, 7.3], [10.1, 10.15], [14, 14.35], [18.068, 18.168], [21, 21.45], [24.89, 24.99], [28, 29.7], [50, 54], [144, 148], [222, 225], [420, 450], [902, 928], [1240, 1300], [2300, 2310], [2390, 2450]],
    most: (p, f0) => f0 < 30e6 ? p - 43 : p > 44 ? p - 60 : Math.max(Math.min(p - 40, -16), -20),
    text: (p, f0) => f0 < 30e6 ? "Below 30 MHz, everything else has to be at least 43 dB weaker than the signal."
      : (p > 44 ? "With more than 25 W, everything else has to be at least 60 dB weaker than the signal." : "Up to 25 W, everything else has to be at least 40 dB weaker than the signal and no more than 25 µW, but 10 µW are always fine.")
        + (f0 > 225e6 ? " That's for 30 to 225 MHz. Above, the rules have no number, so here it's a guide." : "") },
  ism: { name: "No license, 902–928 MHz, USA", of: "47 CFR 15.247", url: CFR + "15.247", bands: [[902, 928]], top: 30,
    most: (p, f0, f) => among([[902, 928]], f) ? null : p - 20,
    text: () => "Outside of 902 to 928 MHz, everything has to be at least 20 dB weaker than the signal. Some protected ranges have stricter limits, and these aren't checked." },
  land: { name: "GMRS, MURS, business, USA", of: "47 CFR 90.210", url: CFR + "90.210", most: () => -13,
    text: () => "Away from the channel, nothing may be stronger than 50 µW (−13 dBm). Next to it, there are more limits, and these aren't checked." },
  eu: { name: "No license, Europe, below 1 GHz", of: "ETSI EN 300 220-1", url: "https://www.etsi.org/deliver/etsi_en/300200_300299/30022001/03.01.01_60/en_30022001v030101p.pdf", bands: [[433.05, 434.79], [863, 870]],
    most: (p, f0, f) => f > 1e9 ? -30 : among(BROADCAST, f) ? -54 : -36,
    text: () => "Everything else has to be below 1 µW (−30 dBm) above 1 GHz and below 0.25 µW (−36 dBm) under it. Where radio and TV stations are, it's 4 nW (−54 dBm)." },
  own: { name: "A limit of my own", most: (p, f0, f, own) => p - own, text: () => "" },
  none: { name: "No limit, only measure", most: () => null, text: () => "" },
};
// which one is most likely the right one
function ruleFor({ notes, result }) {
  const at = bands => among(bands, result.f); if (notes.trial || notes.air) return "none";
  if (notes.packets && at(RULES.ism.bands)) return "ism"; if (notes.packets && at(RULES.eu.bands)) return "eu";
  if (at([[462.54, 462.74], [467.54, 467.74], [151.81, 151.95], [154.56, 154.61]])) return "land"; return at(RULES.ham.bands) ? "ham" : "own";
}
const ruleIn = v => v.notes.rule in RULES ? v.notes.rule : ruleFor(v), ruleOf = v => RULES[ruleIn(v)], ownLimit = v => v.notes.below ?? 40;
const ruleText = v => ruleIn(v) === "own" ? `Everything else should be at least ${ownLimit(v)} dB weaker than the signal.` : ruleOf(v).text(powerOf(v), v.result.f);

// ---------- levels at the radio ----------
// how much weaker a signal gets on its way to INPUT: always the same, or by the curve that the filter check has measured
const between = ({ notes }, f) => notes.loss ? -levelIn(notes.loss.f, notes.loss.db, clamp(f, notes.loss.f[0], notes.loss.f.at(-1))) : notes.ext_db || 0;
const sentAt = (v, f, dbm) => dbm + between(v, f), powerOf = v => sentAt(v, v.result.f, v.result.dbm);
// how wide it is, also while someone talks
const widthOf = ({ result: r, talk }) => talk ? talk.to - talk.from : r.narrow ? 0 : r.to - r.from;
// next to the signal itself, other rules hold
const nextTo = (v, f) => Math.abs(f - v.result.f) < Math.max(5e4, 2.5 * widthOf(v));
const limitAt = (v, f) => nextTo(v, f) ? null : ruleOf(v).most(powerOf(v), v.result.f, f, ownLimit(v));
// what it should be, if someone has told
const wantedOf = ({ notes: n }) => { const [dbm, f] = [n.want_dbm ?? n.tx_dbm, n.want_f ?? n.freq]; return { dbm: Number.isFinite(dbm) ? dbm : null, f: f > 0 ? f : null }; };
// A picture of short packets has notches, as no sweep meets all of one. If these are no wider than two filters, they get filled. That
// moves no edges
function picturedLevels(v, { start, stop, rbw, levels }) {
  const by = (stop - start) / (levels.length - 1), reach = v.notes.packets ? Math.round(rbw / by) : 0, of = (l, pick) => l.map((_, i) => pick(...l.slice(Math.max(0, i - reach), i + reach + 1)));
  return (reach ? of(of(levels, Math.max), Math.min) : levels).map((l, i) => sentAt(v, start + i * by, l));
}

// ---------- the points ----------
const givenTx = v => /^transmitter-[\d-]+\.json$/.test(v.name) ? "" : v.name.replace(/\.json$/, ""), nameOfTx = v => givenTx(v) || `${fmtF(roundTo(v.result.f, 1e4))}, no name`;
const nth = n => n + ({ 2: "nd", 3: "rd" }[n] ?? "th"), mhz = ([lo, hi]) => hi < 1000 ? `${lo}–${hi} MHz` : `${lo / 1000}–${hi / 1000} GHz`;
const LORA = { 62.5: "like MeshCore in the US", 125: "like LoRaWAN", 250: "like Meshtastic's Long Fast", 500: "like Meshtastic's Turbo presets" };
// The analyzer's own signal at 0 Hz covers everything up to this frequency in a wide picture
function ownUpTo(p) {
  const usual = [...p.levels].sort((a, b) => a - b)[p.levels.length >> 1], n = Math.max(2, p.levels.findIndex(l => l < usual + 5)); return p.start + n * (p.stop - p.start) / (p.levels.length - 1);
}
// how the levels are far away from everything that's known: the highest one, compared with the limit there
function theRest(v) {
  const { result: r } = v, { all, low } = r.pictures, known = [r, ...r.multiples, ...r.others]; let worst = null;
  for (const [p, from] of [[low, 0], [all, low?.stop ?? 0]]) {
    if (!p) continue; const by = (p.stop - p.start) / (p.levels.length - 1), own = Math.max(from, ownUpTo(p));
    picturedLevels(v, p).forEach((dbm, i) => {
      const f = p.start + i * by; if (f < own || f > r.max - by || known.some(k => Math.abs(k.f - f) < 3.6 * by)) return;
      const most = limitAt(v, f), spare = most == null ? null : most - dbm;
      if (!worst || (spare ?? 1e9 - dbm) < (worst.spare ?? 1e9 - worst.dbm)) worst = { f, dbm, most, spare };
    });
  }
  return worst;
}
// Everything that's checked, as {id, name, value, limit, verdict, text, hint, f}. The verdict is "pass", "fail", "open" if it can't be
// told, or "" if there's nothing to compare with. The hint is for the panel only, not for the report.
const coarse = f => fmtF(+f.toPrecision(2)), point = (id, name, value, limit, f, [verdict, text, hint = ""]) => ({ id, name, value, limit, f, verdict, text, hint });
// a power the way people give it: 22 dBm or 5 W
const powerText = dbm => dbm < 30 ? minus(+dbm.toFixed(1)) + " dBm" : wattsOf(dbm);
function powerPoint(v) {
  const { result: r } = v, p = powerOf(v), { dbm } = wantedOf(v), { top } = ruleOf(v), should = dbm == null ? "" : powerText(dbm), by = p - dbm;
  const fell = r.end != null && r.dbm - r.end > .7 ? ` It fell by ${(r.dbm - r.end).toFixed(1)} dB while it was sending.` : "";
  const [verdict, text, hint] = p > top + 1.5 ? ["fail", `More than the ${powerText(top)} that's allowed here.`] : !should ? ["", "", "Type in below what it should be."]
    : by < -3 ? ["fail", `Only ${+(100 * 10 ** (by / 10)).toPrecision(1)}% of the ${wattsOf(dbm)} that it should have. Was it set to full power?${by < -15 ? " And do all plugs fit? SMA and RP-SMA go together, but then the pin in the middle can be missing." : ""}`] : by > 3 ? ["open", `${by.toFixed(1)} dB more than it should have. ${v.notes?.packets ? "Does the node have an amplifier? Then it puts out more than its app says. If not, is" : "Is"} the attenuation in between right?`] : ["pass", Math.abs(by) < .1 ? "Just what it should have." : `${Math.abs(by).toFixed(1)} dB ${by < 0 ? "less" : "more"} than it should have.`];
  return point("power", "Power", `${wattsOf(p)} (${fmtL(p)})`, should && should + " ±3 dB", r.f, [verdict, (text + fell).trim(), hint]);
}
function frequencyPoint(v) {
  const { result: r } = v, { f } = wantedOf(v), off = r.f - f, by = Math.abs(off), sure = "±" + coarse(r.doubt), wide = r.to - r.from;
  // how far off it can be until others don't understand it any more. LoRa is fine with a quarter of its width, but both sides can be off
  const fine = wide > 3e4 ? wide / 10 : r.f < 3e7 ? 200 : 1500, how = `${fmtF(roundTo(by, Math.max(by / 100, r.doubt / 10)))} too ${off > 0 ? "high" : "low"}`;
  const told = !f ? ["", `Accurate to ${sure}.`, "Type in below what it should be."] : by <= Math.min(r.doubt, fine) ? ["pass", `Right, as far as the analyzer can tell (${sure}).`] : by <= fine ? ["pass", `${how}. Up to ${coarse(fine)} is fine.`]
    : by <= fine + r.doubt ? ["open", `${how}. More than ${coarse(fine)} is too much, but this can be off by ${coarse(r.doubt)} itself.`] : ["fail", `${how}. ${by > 20 * fine ? "Is that the right channel?" : `More than ${coarse(fine)} is too much.`}`];
  return point("f", "Frequency", fmtF(roundTo(r.f, r.doubt / 3)), f ? `${fmtF(f)} ±${coarse(fine)}` : "", r.f, told);
}
function bandPoint(v) {
  const { bands } = ruleOf(v), { f } = v.result, half = widthOf(v) / 2, away = b => Math.min(...b.map(edge => Math.abs(edge * 1e6 - f))), at = among(bands, f), near = at ?? bands.reduce((a, b) => away(b) < away(a) ? b : a);
  const all = at && f - half >= at[0] * 1e6 && f + half <= at[1] * 1e6, edge = coarse(Math.abs(away(near) - half));
  return point("band", "Band", all ? "inside" : at ? "partly outside" : "outside", mhz(near), f, all ? ["pass", `The nearest edge is ${edge} away.`] : ["fail", at ? "A part of the signal is outside." : `It sends ${edge} away from ${bands.length > 1 ? "the nearest band" : "the band"} for this.`]);
}
// The rules allow 11.25 kHz in channels of 12.5 kHz, but that's for 99% of the power. 26 dB down, it's a bit more: a radio with a
// deviation of 2.5 kHz comes out at 10 to 11.3 kHz, and one with 5 kHz at 16
function widthPoint(v) {
  const { result: r, notes: n, talk } = v, wide = widthOf(v), lora = !talk && [62.5, 125, 250, 500].find(k => Math.abs(wide / 1e3 / k - 1) < .2), voice = !lora && !n.packets && wide > 0 && wide < 6e4, more = "While someone talks, it's wider.";
  const told = lora ? ["", `LoRa with ${lora} kHz, ${LORA[lora]}.`] : !wide ? ["", `Only the carrier. ${n.trial || r.f < 3e7 ? "" : more}`.trim()] : !voice ? ["", ""] : wide <= 2e4 && !talk ? ["", more]
    : wide <= 12e3 ? ["pass", "It fits into channels of 12.5 kHz."] : wide <= 2e4 ? ["pass", "It fits into channels of 25 kHz, but not of 12.5 kHz."] : ["fail", "Too wide, even for channels of 25 kHz."];
  return point("width", talk ? "Width while talking" : "Width", wide ? coarse(wide) : `under ${coarse(3.6 * r.rbw)}`, voice && (talk || wide > 2e4) ? "20 kHz" : "", r.f, told);
}
// something else that it sends: a multiple of its frequency or not
function strayPoint(v, id, name, t) {
  const { result: r } = v, p = powerOf(v), at = sentAt(v, t.f, t.dbm), sure = t.seen && !t.own, most = limitAt(v, t.f), spare = most - at, weaker = `${sure ? "" : "At least "}${Math.round(p - at)} dB weaker than the signal`;
  // With less in between, it can hear more. But INPUT has to stay below +10 dBm, and that's of use only if its own attenuator can go down
  const less = 10 * Math.min(Math.ceil(-spare / 10), Math.floor((10 - r.dbm) / 10), Math.floor(between(v, r.f) / 10)), help = r.att <= 30 && less >= 10 ? `With ${less} dB less in between, it can be told.` : "This analyzer can't tell.";
  const told = t.off ? ["", "It's there without the radio, too, so it comes from somewhere else."] : most == null ? ["", `${weaker}.${ruleIn(v) === "none" ? "" : " There's no limit here."}`]
    : spare >= 0 ? ["pass", `${weaker}, ${spare < 1 ? "right at" : `${Math.floor(spare)} dB below`} the limit.`] : sure ? ["fail", `${weaker}, ${spare > -1 ? "just" : `${Math.round(-spare)} dB`} above the limit.`, t.n ? "A low-pass filter behind the radio would help." : ""] : ["open", `${weaker}, but the limit is ${Math.ceil(-spare)} dB lower. ${help}`];
  return point(id, name, `${sure ? "" : "under "}${fmtL(at, "dBm", 0)}`, most == null ? "" : fmtL(most, "dBm", 0), t.f, told);
}
function restPoint(v, { f, dbm, most, spare }) {
  const told = spare == null ? ["", "Nothing else stands out from the analyzer's own noise."] : spare >= 0 ? ["pass", `Nothing else stands out. The analyzer's own noise is ${spare < 1 ? "right at" : `${Math.floor(spare)} dB below`} the limit.`]
    : ["open", `Nothing else stands out. But around ${coarse(f)}, the analyzer's own noise is above the limit.`];
  return point("rest", "Everything else", "under " + fmtL(Math.ceil(dbm), "dBm", 0), most == null ? "" : fmtL(most, "dBm", 0), f, told);
}
function checkedOf(v) {
  const { result: r, notes: n } = v, rest = theRest(v);
  return [...n.air ? [] : [powerPoint(v)], frequencyPoint(v), ...ruleOf(v).bands ? [bandPoint(v)] : [], widthPoint(v), ...r.multiples.map(t => strayPoint(v, "n" + t.n, nth(t.n) + " harmonic", t)),
    ...r.others.map((t, i) => strayPoint(v, "o" + i, fmtF(roundTo(t.f, t.f < 3e7 ? 1e4 : 1e5)), t)), ...rest ? [restPoint(v, rest)] : []];
}
// Which picture shows the most: of a shortwave radio, everything of interest is close to 0 Hz
const mainLook = ({ result: r }) => r.pictures.low && r.f < 2e7 ? "low" : "all";
const inARow = names => names.length < 2 ? names.join() : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
function verdictOf(v, points = checkedOf(v)) {
  const of = kind => points.filter(p => p.verdict === kind).map(p => p.name.replace(/^[A-Z](?=[a-z])/, a => a.toLowerCase())), bad = of("fail"), open = of("open");
  if (bad.length) return ["fail", `It doesn't pass: ${inARow(bad)}`]; if (open.length) return ["", `It passes, except for what can't be told: ${inARow(open)}`];
  return v.notes.air ? ["", "Measured through the air: only frequency and width"] : ruleIn(v) === "none" ? ["", "Measured, without a limit"] : ["pass", "It passes every point"];
}
// The highest level in a picture, without what's close to 0 Hz: that's the analyzer's own
const highestOf = (v, p, levels) => p.start > 0 ? Math.max(...levels) : Math.max(powerOf(v), ...v.result.others.map(t => sentAt(v, t.f, t.dbm)));
// what the list doesn't say
function beyond({ result: r, notes }) { if (notes.trial) return "The analyzer makes this signal from 10 MHz. So a little is left at other multiples of 10 MHz, too."; const n = Math.floor(r.max / r.f) + 1; return notes.air || n > 5 ? "" : `The ${nth(n)} harmonic${n < 5 ? " and all others after it are" : " is"} above ${fmtF(r.max)}, and the analyzer can't see that.`; }
const wayOf = ({ notes: n, result: r }) => n.trial ? "The analyzer's own test signal" : n.air ? "Through the air, from antenna to antenna" : ["Radio", ...(db => db ? [`−${db} dB`] : [])(+between({ notes: n }, r.f).toFixed(1)), "INPUT"].join(" → ");
