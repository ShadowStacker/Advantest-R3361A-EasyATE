// The health record: what the analyzer's own calibration had to correct, every time it ran, so that a part that's getting worse
// shows. The program reads it from the analyzer's memory, see src/health.rs.
const HR = { now: null, trouble: null, parts: [], entries: [], others: 0, at: null, against: null, key: "gain" };   // `at`, `against`: names of the two that are compared, `key`: the chosen part
const LEVEL_SPEC = .3;   // dB: how exact levels are after a calibration, says the manual
const LEVEL_SCATTER = .12;   // dB: calibrations of an R3361A that followed each other at once were up to 0.1 apart
const LEVEL_DAMAGE = 2;   // dB: more than parts change by getting older

// Name, what it is, what the numbers under its picture are, and what a change means
const HEALTH = {
  gain: ["Overall level", "The whole way through the analyzer, checked with its own −20 dBm test signal.", "", "A slow change over the years is the aging of its amplifiers. A sudden one of many dB means damage near the input, for example from a signal that was too strong."],
  att: ["Input attenuator", "Its six settings, compared with 10 dB.", "attenuation, dB", "It switches with contacts, and they wear out. Then one setting moves away while the others stay where they are."],
  amp1: ["IF amplifier 1", "It amplifies the signal in steps of 10 dB, depending on the reference level. Compared with its second step.", "gain, dB", "One setting that moves away from the others is a weak spot in the part that switches it."],
  amp2: ["IF amplifier 2", "The next amplifier, for low reference levels.", "gain, dB", "One setting that moves away from the others is a weak spot in the part that switches it."],
  fine: ["IF fine steps", "Steps of 1 dB, for everything between those of 10 dB.", "step, dB", "One step that moves away from the others is a weak spot in the part that switches it."],
  level: ["Filters: level", "How much lower each RBW filter comes out, compared with 300 kHz. QP are the three for quasi-peak.", "width of the filter, Hz", "The narrow ones change a little with the temperature. So compare calibrations of a warm analyzer."],
  middle: ["Filters: center", "How far the center of each filter is off, as a share of its width. The analyzer shifts the picture by that much.", "width of the filter, Hz", "Filters age. As long as CAL ALL can correct it, that does no harm."],
  log: ["Log amplifier", "It turns the signal into dB. Waves of a few tenths are normal: several stages take turns.", "level below the top line, dB", "If the lower end drops further and further, weak signals read too low without a calibration."],
  scale: ["Scales", "The settings for dB per division, compared with 1 dB. 120 dB is the one with 12 divisions, and the last one is for volts.", "dB per division", "They scatter more than the rest: up to 0.1 dB from one calibration to the next."],
  tg: ["Generator tuning", "How far the tracking generator had to be tuned to meet the middle of the narrowest filters.", "width of the filter, Hz", "Slow changes are the aging of its oscillator and of the filters."],
};
const FILTER_HZ = [1e6, 3e5, 1e5, 3e4, 1e4, 3e3, 1e3, 300, 100, 30, 12e4, 9e3, 200];
const hrTitle = p => HEALTH[p.key]?.[0] ?? p.key;
const hrStep = (p, i) => p.key === "log" ? (i ? `−${i} dB` : "top") : p.steps[i];
// the picture shows how far a filter's center is off as a share of its width. In Hz, the wide ones would hide all others
const hrShare = (p, v, i) => p.unit === "Hz" ? 100 * v / FILTER_HZ[i] : v;
const hrNumber = (p, v, digits = 2) => { const k = p.unit === "Hz" && Math.abs(v) >= 1e3; return plus(k ? +(v / 1e3).toFixed(2) : p.unit === "Hz" ? +v.toFixed(1) : v.toFixed(p.unit === "dB" ? digits : 0)) + (k ? " kHz" : " " + p.unit); };
// one step in the middle of a sentence
const hrPhrase = (p, i) => { const at = hrStep(p, i); return { gain: "the overall level", att: "the input attenuator at " + at, fine: "the IF fine step of " + at, level: `the level of the ${at} filter`, log: "the log amplifier at " + at, scale: i === 5 ? "the linear scale" : "the scale of " + at }[p.key] ?? hrTitle(p) + " at " + at; };
const hrOf = (e, p) => e?.values?.[HR.parts.indexOf(p)] ?? null;
const hrDate = e => `${new Date(e.time).toLocaleDateString("en-US", { dateStyle: "medium" })}, ${hms(e.time).slice(0, 5)}`;
const hrWhen = e => (e.found ? "before " : "") + hrDate(e);
// where the largest one is, or the largest change since `b`
function hrMost(p, a, b) {
  const v = hrOf(a, p), w = b && hrOf(b, p); if (!v || b && !w) return null;
  const d = v.map((x, i) => x - (w ? w[i] : 0)), far = d.map((x, i) => Math.abs(hrShare(p, x, i))), i = far.indexOf(Math.max(...far));
  return { i, v: d[i], far: far[i] };
}
const hrParts = () => HR.parts.filter(p => HR.entries.some(e => hrOf(e, p)?.some(v => v)));   // without what this analyzer doesn't have
// the largest change in dB between two of them, and in which part
const hrWorst = (a, b) => hrParts().filter(p => p.unit === "dB").map(p => ({ p, ...hrMost(p, a, b) })).filter(m => m.far != null).sort((x, y) => y.far - x.far)[0];
const hrCold = e => e?.warm === false;
// what one is compared with, unless another is chosen: the one before, but not one that a cold analyzer has made
const hrBefore = e => { const older = HR.entries.slice(0, HR.entries.indexOf(e)); return older.findLast(x => !hrCold(x)) ?? older.at(-1); };

async function readHealth() {
  let j; try { j = await api("/api/health"); } catch (e) { HR.trouble = e.message; return; }
  Object.assign(HR, j); showFlags();
}

// ---------- what to say about it ----------
// [fine or not, headline, sentences, what a button would do]
function healthVerdict() {
  const { now, trouble, entries } = HR, last = entries.at(-1), text = [];
  if (!now) return [null, trouble ? "The analyzer can't be asked right now" : "Looking…", [trouble ?? ""]];
  if (now.state === "running") return [null, "The analyzer is calibrating itself right now", ["Look here again when it's done."]];
  if (now.state === "none") {
    const off = last && hrOf(last, HR.parts[0])?.[0];
    return [false, "The analyzer has no calibration results", [last ? `It had some on ${hrDate(last)}. A battery holds them while it's switched off, so that one may be empty.` : "Until CAL ALL has run, it can't correct its own errors.",
      off ? `Without them, its levels are off by about ${Math.abs(off).toFixed(1)} dB.` : ""], "wizard"];
  }
  if (now.state === "damaged") return [false, "The calibration results in the analyzer are damaged", ["Their checksum is wrong, so the analyzer will drop them at the next start. Run CAL ALL again. If this comes back, its battery may be weak."], "wizard"];
  if (now.state === "other") {
    text.push(`This analyzer has another firmware${now.firmware ? `, ${now.firmware}` : ""}. EasyATE can only read what version F00 has corrected. So the record keeps what the calibration wizard checks.`);
    return last ? [true, "Calibrated " + hrWhen(last), text] : [null, "No calibration in the record yet", text, "wizard"];
  }
  const before = last && hrBefore(last), worst = before && hrWorst(last, before), fine = hrCold(last) ? null : !worst || worst.far <= LEVEL_SPEC;
  if (!now.in_use) text.push("The analyzer isn't using the results: CAL CORR is off.");
  if (hrCold(last)) text.push("The analyzer hadn't warmed up yet. Calibrate it again after half an hour, so that the results fit and can be compared.");
  else if (!worst) text.push("The next calibration will show what has changed.");
  else {
    const part = hrPhrase(worst.p, worst.i), by = hrNumber(worst.p, worst.v);
    text.push(worst.far <= LEVEL_SCATTER ? `Since ${hrDate(before)}, nothing has changed by more than ${Math.max(.01, worst.far).toFixed(2)} dB. Up to 0.1 dB is normal, even between two calibrations in a row.`
      : fine ? `Since ${hrDate(before)}, ${part} has changed the most: ${by}. That's within the ±${LEVEL_SPEC} dB that the manual promises after a calibration.`
      : `${sentence(part)} has changed by ${by} since ${hrDate(before)}. ` + (worst.far > LEVEL_DAMAGE ? "That's more than parts do by getting older. If nothing was repaired, something may be broken." : `The manual promises levels to ±${LEVEL_SPEC} dB after a calibration, so this one was due.`));
    const first = entries.find(e => !hrCold(e)), most = first !== before && hrWorst(last, first);
    if (most && most.far > LEVEL_SCATTER) text.push(`Since the first one, ` + (worst.far > LEVEL_SCATTER && most.p === worst.p && most.i === worst.i ? `it's ${hrNumber(most.p, most.v)}.` : `${hrPhrase(most.p, most.i)} has moved the most: ${hrNumber(most.p, most.v)}.`));
  }
  return [now.in_use ? fine : false, "Calibrated " + hrWhen(last), text, now.in_use ? "" : "use"];
}
// for the calibration wizard, once CAL ALL has run
function healthLine() {
  const last = HR.entries.at(-1); if (!last || HR.now?.state !== "fine") return "";
  return `<div class="box ${healthVerdict()[0] ? "good" : "warn"}"><b class="lbl">Health record</b>${healthVerdict()[2].join(" ")}<div class="btns" style="margin-top:6px"><button id="w-health">Show it</button></div></div>`;
}

// ---------- pictures ----------
const hrEsc = s => String(s).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`);
function hrTicks(lo, hi) {
  const raw = (hi - lo) / 4, mag = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 2.5, 5, 10].map(m => m * mag).find(s => s >= raw), out = [];
  for (let v = Math.ceil(lo / step - 1e-9) * step; v <= hi + step * 1e-9; v += step) out.push(+v.toFixed(9));
  return out;
}
const hrAxis = (ticks, y, W, unit) => ticks.map((v, i) => `<path class="grid${v ? "" : " zero"}" d="M48 ${y(v)}H${W}"/><text x="43" y="${y(v) + 3.5}" text-anchor="end">${plus(v)}${i === ticks.length - 1 ? " " + unit : ""}</text>`).join("");
const hrUnit = p => p.unit === "Hz" ? "%" : p.unit === "dB" ? "dB" : "";
const hrShort = s => s.replace("QP ", "").replace(" MHz", "M").replace(" kHz", "k").replace(/ Hz| dB(\/div)?$|\/div/g, "").replace(" dB", "");

// every step of a part: a bar, and a line across it for what it was in the other calibration. The log amplifier is a curve
function hrSteps(p, a, b, W) {
  const now = hrOf(a, p)?.map((v, i) => hrShare(p, v, i)), then = hrOf(b, p)?.map((v, i) => hrShare(p, v, i)), H = 168, low = H - 34;
  if (!now) return "";
  const all = [...now, ...(then ?? []), 0], least = p.unit === "dB" ? .2 : p.unit === "Hz" ? 2 : 10, mid = (Math.max(...all) + Math.min(...all)) / 2, half = Math.max(least, Math.max(...all) - Math.min(...all)) / 2 * 1.12;
  const [lo, hi] = [mid - half, mid + half], y = v => +(8 + (hi - v) / (hi - lo) * (low - 8)).toFixed(1), slot = (W - 58) / now.length, x = i => +(52 + slot * (i + .5)).toFixed(1);
  let s = hrAxis(hrTicks(lo, hi), y, W, hrUnit(p));
  if (p.key === "log") {
    const line = (v, cls) => v ? `<path class="${cls}" d="M${v.map((d, i) => `${x(i)} ${y(d)}`).join("L")}"/>` : "";
    s += line(then, "then") + line(now, "now") + now.map((_, i) => i % 10 ? "" : `<text x="${x(i)}" y="${low + 14}" text-anchor="middle">${i}</text>`).join("");
  } else {
    const w = Math.min(12, slot * .55), quasi = p.steps.findIndex(t => t.startsWith("QP"));
    s += now.map((v, i) => `<rect class="now" x="${x(i) - w / 2}" y="${Math.min(y(v), y(0))}" width="${w}" height="${Math.max(1, Math.abs(y(v) - y(0)))}" rx="1.5"/>` + (then ? `<path class="then" d="M${x(i) - w} ${y(then[i])}H${x(i) + w}"/>` : "")
      + `<text x="${x(i)}" y="${low + 14}" text-anchor="middle">${hrShort(p.steps[i])}</text>`).join("");
    if (quasi >= 0) s += `<path class="grid" d="M${x(quasi) - slot * .45} ${low + 18}H${x(p.steps.length - 1) + slot * .45}"/><text x="${x(quasi + 1)}" y="${low + 29}" text-anchor="middle">QP</text>`;
  }
  return `<svg width="${W}" height="${H}" data-from="52" data-slot="${slot}" role="img" aria-label="${hrTitle(p)}: every setting">${s}<text x="${(48 + (p.steps.some(t => t.startsWith("QP")) ? W * .74 : W)) / 2}" y="${H - 3}" text-anchor="middle">${HEALTH[p.key]?.[2] ?? ""}</text></svg>`;
}
// how far every step has moved since the first calibration that measured it. The one that moved most stands out
const hrScale = p => p.unit === "dB" ? LEVEL_SPEC : p.unit === "Hz" ? 10 : 40;
function hrMoves(p) {
  const all = HR.entries.filter(e => hrOf(e, p)), warm = all.filter(e => !hrCold(e)), list = warm.length > 1 ? warm : all, first = hrOf(list[0], p);
  return { list, moves: first?.map((v, i) => list.map(e => hrShare(p, hrOf(e, p)[i] - v, i))) ?? [] };
}
function hrOverTime(p, W) {
  const { list, moves } = hrMoves(p); if (list.length < 2) return "";
  const far = moves.map(m => Math.max(...m.map(Math.abs))), top = Math.max(hrScale(p) * 1.15, ...far), most = far.indexOf(Math.max(...far)), H = p.steps.length === 1 ? 240 : 118, low = H - 18;
  const t0 = list[0].time, t1 = list.at(-1).time, y = v => +(8 + (top - v) / (2 * top) * (low - 8)).toFixed(1), x = t => +(56 + (t - t0) / (t1 - t0) * (W - 66)).toFixed(1);
  const path = m => "M" + m.map((v, k) => `${x(list[k].time)} ${y(v)}`).join("L"), days = t1 - t0 > 864e5, name = e => days ? new Date(e.time).toLocaleDateString("en-US", { dateStyle: "medium" }) : hms(e.time).slice(0, 5);
  const s = hrAxis(hrTicks(-top, top), y, W, hrUnit(p)) + (p.unit === "dB" ? [1, -1].map(k => `<path class="limit" d="M48 ${y(k * LEVEL_SPEC)}H${W}"/>`).join("") : "")
    + moves.map((m, i) => i === most ? "" : `<path class="others" d="${path(m)}"/>`).join("") + `<path class="now" d="${path(moves[most])}"/>` + moves[most].map((v, k) => `<circle class="now" cx="${x(list[k].time)}" cy="${y(v)}" r="2.5"><title>${hrDate(list[k])}: ${plus(v.toFixed(p.unit === "steps" ? 0 : 2))} ${hrUnit(p)}</title></circle>`).join("");
  return `<svg width="${W}" height="${H}" role="img" aria-label="Change over time">${s}<text x="54" y="${H - 4}">${name(list[0])}</text><text x="${W - 2}" y="${H - 4}" text-anchor="end">${name(list.at(-1))}</text></svg>`;
}
// the same in one line of the table
function hrSpark(p) {
  const { list, moves } = hrMoves(p); if (list.length < 2) return "";
  const far = list.map((_, k) => Math.max(...moves.map(m => Math.abs(m[k])))), top = Math.max(hrScale(p), ...far), t0 = list[0].time, t1 = list.at(-1).time;
  const at = far.map((v, k) => `${(2 + 86 * (list[k].time - t0) / (t1 - t0)).toFixed(1)} ${(14.5 - 12 * v / top).toFixed(1)}`);
  return `<svg width="90" height="17" aria-hidden="true"><path class="grid" d="M0 15.5H90"/><path class="${far.at(-1) > hrScale(p) ? "bad" : "now"}" d="M${at.join("L")}"/></svg>`;
}

// ---------- the window ----------
function showHealth() {
  const [fine, head, text, todo] = healthVerdict(), { entries } = HR, some = entries.length > 0;
  $("hrhead").replaceChildren(el("span", "badge " + (fine == null ? "info" : fine ? "pass" : "fail"), fine == null ? "?" : fine ? "OK" : "CHECK"), " ", el("b", "", head));
  $("hrtext").textContent = [...text, HR.now && HR.trouble && "The analyzer can't be asked right now, so this is how it was before."].filter(Boolean).join(" ");
  $("hruse").hidden = todo !== "use"; $("hrwizard").classList.toggle("primary", todo === "wizard");
  $("hrbody").hidden = !some; $("hrcsv").disabled = !some; $("hrwhere").textContent = HR.folder ?? "";
  $("hrothers").textContent = HR.others ? ` There ${HR.others === 1 ? "is one calibration" : `are ${HR.others} calibrations`} of another analyzer, too.` : "";
  if (!some) return;
  const at = entries.find(e => e.name === HR.at) ?? entries.at(-1), older = entries.slice(0, entries.indexOf(at)), b = older.find(e => e.name === HR.against) ?? hrBefore(at);
  const options = list => list.map(e => new Option(hrWhen(e) + (hrCold(e) ? ", not warmed up" : "") + (e.note ? ` (${e.note.slice(0, 30)})` : ""), e.name)).reverse();
  $("hrat").replaceChildren(...options(entries)); $("hrat").value = at.name;
  $("hragainst").replaceChildren(...older.length ? options(older) : [new Option("nothing older", "")]); $("hragainst").value = b?.name ?? ""; $("hragainst").disabled = !older.length;
  if (document.activeElement !== $("hrnote")) $("hrnote").value = at.note;
  const held = HR.now?.state === "fine" && HR.now.entry === at.name; $("hrdelete").disabled = held; $("hrdelete").title = held ? "These results are still in the analyzer, so they would come back" : "Delete this calibration from the record";
  showHealthParts(at, b); showHealthChecks(at, b);
}
function showHealthParts(at, b) {
  const parts = hrParts(), chosen = parts.find(p => p.key === HR.key) ?? parts[0];
  $("hrcols").hidden = !parts.length; if (!parts.length) return;
  $("hrparts").replaceChildren(...parts.map(p => {
    const row = el("tr", p === chosen ? "cur" : ""), most = hrMost(p, at), change = hrMost(p, at, b), one = p.steps.length === 1;
    const cell = (m, cls = "") => { const c = el("td", "num " + cls); if (m) c.append(hrNumber(p, m.v), el("span", "", one || /^0(\.0+)? /.test(hrNumber(p, m.v)) ? "" : hrStep(p, m.i))); return c; };
    const time = el("td"); time.innerHTML = hrSpark(p);
    row.append(el("td", "", hrTitle(p)), cell(most), cell(change, change && p.unit === "dB" && change.far > LEVEL_SPEC ? "bad" : ""), time);
    row.tabIndex = 0; row.onclick = () => { HR.key = p.key; showHealthParts(at, b); }; row.onkeydown = e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); row.click(); $("hrparts").querySelector(".cur").focus(); } };
    return row;
  }));
  const p = chosen, box = $("hrpart"), W = Math.max(260, Math.floor(box.clientWidth) || 400), [, what, , change] = HEALTH[p.key] ?? [], v = hrOf(at, p), w = hrOf(b, p), one = p.steps.length === 1;
  const keys = b ? `<p class="keyline"><i class="key now"></i>${hrEsc(hrDate(at))}<i class="key hold"></i>${hrEsc(hrDate(b))}<span id="hrread"></span></p>` : `<p class="keyline"><i class="key now"></i>${hrEsc(hrDate(at))}<span id="hrread"></span></p>`;
  box.innerHTML = `<h3>${hrTitle(p)}</h3><p>${what ?? ""}</p>` + (!v ? `<p class="hint">This calibration hasn't measured it.</p>` : one ? `<div class="nowlevel"><b>${hrNumber(p, v[0])}</b><span>${w ? "before: " + hrNumber(p, w[0]) : "added to every reading"}</span></div>` : keys + hrSteps(p, at, b, W))
    + (hrOverTime(p, W) ? `<p class="lbl2">Change since the first calibration${one ? "" : `, ${hrEsc(hrStep(p, hrFarthest(p)))} the most`}${p.unit === "dB" ? `<span>dashed: ±${LEVEL_SPEC} dB</span>` : ""}</p>` + hrOverTime(p, W) : "") + `<p class="hint">${change ?? ""}</p>`;
  const picture = box.querySelector("svg[data-slot]");
  if (picture) picture.onpointermove = picture.onpointerdown = e => {
    const i = clamp(Math.floor((e.offsetX - picture.dataset.from) / picture.dataset.slot), 0, v.length - 1), share = p.unit === "Hz" ? ` (${plus(hrShare(p, v[i], i).toFixed(1))}% of its width)` : "";
    $("hrread").textContent = `${hrStep(p, i)}: ${hrNumber(p, v[i], 3)}${share}${w ? `, was ${hrNumber(p, w[i], 3)}` : ""}`;
  };
}
const hrFarthest = p => { const far = hrMoves(p).moves.map(m => Math.max(...m.map(Math.abs))); return far.indexOf(Math.max(...far)); };
// what the wizard has checked with it, against the specs
const HR_STEPS = { calsignal: "Test signal and filters", tglevel: "Tracking generator", flatness: "Flatness, with the cable from TG OUTPUT to INPUT" };
function showHealthChecks(at, b) {
  const rows = Object.entries(HR_STEPS).filter(([step]) => at.checks[step]).flatMap(([step, title]) => [`<tr><th colspan="5">${title}</th></tr>`, ...at.checks[step].checks.map(c => {
    const was = b?.checks[step]?.checks.find(x => x.name === c.name), mark = c.pass === true ? ["pass", "PASS"] : c.pass === false ? ["fail", "FAIL"] : ["info", "INFO"];
    return `<tr><td>${hrEsc(c.name)}</td><td class="num">${fmtVal(c)}</td><td class="num hint">${was ? fmtVal({ ...was, text: was.value == null ? was.text : null }) : ""}</td><td class="num hint">${fmtLim(c)}</td><td><span class="badge ${mark[0]}">${mark[1]}</span></td></tr>`;
  })]);
  $("hrchecks").innerHTML = rows.length ? `<table class="res"><tr><th>Checked by the calibration wizard</th><th>Measured</th><th>${b ? "Before" : ""}</th><th>Spec</th><th></th></tr>${rows.join("")}</table>`
    : `<p class="hint">Steps 3 to 5 of the calibration wizard compare the analyzer with its specs. What they find is kept here, too, with the calibration it belongs to.</p>`;
}
// `win`: the window it was asked for in, when the side panel has one of its own
async function openHealth(win = window) {
  const dlg = $("healthdlg"); if (dlg.open) return;
  if (dlg.ownerDocument !== win.document) win.document.body.append(dlg);
  HR.at = HR.against = null; dlg.showModal(); showHealth(); await readHealth();
  // it starts with the part that has changed most, if one has
  const last = HR.entries.at(-1), warm = HR.entries.filter(e => !hrCold(e)), most = [warm.at(-2), warm[0]].filter(e => e && e !== last && !hrCold(last)).map(e => hrWorst(last, e)).find(m => m?.far > LEVEL_SCATTER);
  if (most) HR.key = most.p.key;
  showHealth();
}
async function changeHealth(ask) {
  const e = HR.entries.find(e => e.name === $("hrat").value); if (!e) return;
  try { await api("/api/health", { name: e.name, ...ask }); $("hrmsg").textContent = ""; } catch (x) { $("hrmsg").textContent = x.message; }
  await readHealth(); showHealth();
}
$("healthdlg").addEventListener("close", () => { if ($("healthdlg").ownerDocument !== document) document.body.append($("healthdlg")); });
$("hrat").onchange = () => { HR.at = $("hrat").value; showHealth(); };
$("hragainst").onchange = () => { HR.against = $("hragainst").value; showHealth(); };
$("hrnote").onchange = () => changeHealth({ do: "note", text: $("hrnote").value });
$("hrnote").onkeydown = e => { if (e.key === "Enter") $("hrnote").blur(); };
$("hrdelete").onclick = async () => {
  const e = HR.entries.find(e => e.name === $("hrat").value);
  if (e && await askYes(`Delete the calibration ${e.found ? "from before" : "of"} ${hrDate(e)} from the record?\n\nThis can't be undone.`, "Delete", $("healthdlg").ownerDocument.defaultView)) changeHealth({ do: "delete" });
};
$("hruse").onclick = async () => { try { await api("/api/raw", { text: "CCN" }); } catch (e) { $("hrmsg").textContent = e.message; } await readHealth(); showHealth(); };
$("hrwizard").onclick = () => { $("healthdlg").close(); showPanel("wiz"); };
$("hrcsv").onclick = () => {
  const { entries } = HR, quoted = s => /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s, line = cells => cells.map(c => quoted(String(c ?? ""))).join(",");
  const rows = [["Part", "Setting", "Unit", ...entries.map(hrWhen)], ["Note", "", "", ...entries.map(e => e.note)]];
  for (const p of hrParts()) for (const [i] of (hrOf(entries.findLast(e => hrOf(e, p)), p)).entries()) rows.push([hrTitle(p), hrStep(p, i).replace("−", "-"), p.unit, ...entries.map(e => hrOf(e, p)?.[i])]);
  for (const step in HR_STEPS) for (const name of new Set(entries.flatMap(e => e.checks[step]?.checks ?? []).filter(c => c.value != null).map(c => c.name)))
    rows.push([HR_STEPS[step], name, entries.flatMap(e => e.checks[step]?.checks ?? []).find(c => c.name === name).unit, ...entries.map(e => e.checks[step]?.checks.find(c => c.name === name)?.value)]);
  download(new Blob([rows.map(line).join("\n") + "\n"], { type: "text/csv" }), "csv");
};
