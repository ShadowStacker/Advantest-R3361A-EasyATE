// The calibration wizard: self-calibration, then checks against the factory specs.
const WARM_MIN = 30;
const WSTEPS = [
  {
    id: "begin", short: "1 Prep", title: "Get ready",
    why: `This wizard runs the analyzer's own self-calibration, then checks it against the factory specs using the internal
          30 MHz reference and your tracking generator. First it remembers your current settings so it can put them back at the end.`,
    before: [`The analyzer should be <b>warmed up for at least ${WARM_MIN} minutes</b> (an hour is better). If you just switched it on, use the timer above.`,
             `Have the <b>N-type to N-type cable</b> ready. You'll need it in step 4, not yet.`,
             `<b>Disconnect anything from INPUT</b> for now.`],
    ticks: [["nothing", "Nothing is connected to the analyzer's INPUT"]],
    see: `Nothing changes on the analyzer screen yet. The <b>REMOTE</b> lamp next to ${k("LCL")} may flash while settings are read.`,
    run: "Save my settings and start", est: "a few seconds",
  },
  {
    id: "selfcal", short: "2 Self-cal", title: "Self-calibration (CAL ALL)",
    why: `The analyzer measures and corrects its own errors with its internal 30 MHz reference: reference level,
          resolution-bandwidth filter switching, log-scale linearity, IF gain steps and input attenuator steps.
          The results are kept inside the analyzer. <b>This does not change the calibration EEPROM</b> you backed up.`,
    before: [`INPUT still disconnected.`, `Don't touch the analyzer's keys or knob while it runs.`],
    ticks: [["nothing", "Nothing is connected to INPUT"]],
    see: `The <b>REMOTE</b> lamp lights. Over the next few minutes the analyzer works through its calibration items by itself.
          The trace, scale and readouts on its screen will change on their own. That's normal.
          When it's done, the screen goes back to a normal display.`,
    byhand: `Press ${k("SHIFT")} ${k("7")} (CALIBRATION), then the <b>CAL ALL</b> softkey beside the screen.
             When it finishes, check that the <b>CAL CORR</b> and <b>FREQ CORR</b> softkeys show ON.`,
    run: "Run CAL ALL", est: "about 2–10 minutes", warm: true,
  },
  {
    id: "calsignal", short: "3 Verify", title: "Check level accuracy and RBW switching",
    why: `Confirms the self-cal worked. The internal 30 MHz −20 dBm reference should read <b>−20.0 dBm ± 0.3 dB</b>.
          It should stay within <b>± 0.3 dB</b> while the resolution bandwidth is switched from 1 MHz down to 300 Hz.`,
    before: [`INPUT still disconnected. The reference signal is switched in internally.`],
    ticks: [["nothing", "Nothing is connected to INPUT"]],
    see: `A single peak in the middle of the screen at 30 MHz. The scale switches to 1 dB/div, so the peak top sits near mid-screen.
          Then the span gets narrower and the peak sharper with each RBW. The last few settings sweep visibly slower.`,
    byhand: `${k("SHIFT")} ${k("7")}, then <b>CAL SIG</b> ON (−20 dBm). ${k("CENTER FREQ")} ${k("3")}${k("0")} ${k("MHz")},
             ${k("FREQ SPAN")} ${k("1")} ${k("MHz")}, then ${k("COUPLE")}, <b>RBW</b> 300 kHz. Then ${k("PEAK")}: the marker reading is the level.`,
    run: "Run the check", est: "about half a minute",
  },
  {
    id: "tglevel", short: "4 TG level", title: "Connect the tracking generator",
    why: `The tracking generator (TG) is a signal source that follows the analyzer's sweep. With the TG looped straight into the input
          at 30 MHz, the analyzer should read <b>−10 dBm ± 0.8 dB</b> (TG ± 0.5 dB plus analyzer ± 0.3 dB).`,
    before: [`Connect your <b>N–N cable from TG OUTPUT to INPUT</b> on the front panel. Hand-tight is enough.`,
             `The wizard sets the TG to −10 dBm. That's the level its specs are given at, and it's safe for both connectors.`],
    ticks: [["cable", "The cable is connected from TG OUTPUT to INPUT"]],
    see: `The TG lamp/indicator comes on. Instead of a peak you'll see a <b>flat horizontal line</b> across the screen near −10 dBm.
          The TG is always at the frequency being measured, so every point reads the same level.`,
    byhand: `Turn on the TG (TG key / menu), set <b>LEVEL</b> −10 dBm. ${k("CENTER FREQ")} 30 ${k("MHz")}, ${k("FREQ SPAN")} 1 ${k("MHz")},
             ${k("REF LEVEL")} 0 dBm, and read the line's level with the marker.`,
    run: "Measure the TG level", est: "about 15 seconds",
  },
  {
    id: "flatness", short: "5 Flatness", title: "Flatness from 100 kHz to 2.6 GHz",
    why: `One sweep across the whole range with the TG looped back. This shows the combined response of the TG, the cable and the analyzer.
          Specs added together: within <b>± 1.2 dB</b> up to 1 GHz and <b>± 2.5 dB</b> up to 2.6 GHz, relative to the level at 30 MHz,
          with some extra allowance below for the cable's loss rising with frequency.`,
    before: [`Leave the cable connected TG OUTPUT → INPUT.`],
    ticks: [["cable", "The cable is still connected"]],
    see: `The analyzer sweeps 100 kHz – 2.6 GHz at 2 dB/div. You should see a <b>nearly flat line that droops a little toward the right</b> (cable loss).
          A <b>spike at the far left edge</b> (around 0–15 MHz) is normal: it's the analyzer's own "LO feedthrough", not the TG.
          The wizard checks that region separately with a short, narrow-RBW sweep of 100 kHz – 20 MHz. Then it does the full sweep again,
          and the main plot here shows it with the spec limits as green dashed lines.`,
    byhand: `${k("START")} 100 ${k("kHz")}, ${k("STOP")} 2.6 ${k("GHz")}, ${k("REF LEVEL")} −4 dBm at 2 dB/div, TG on at −10 dBm.`,
    run: "Run the flatness sweep", est: "about 10 seconds",
    note: `This can't tell whether an error comes from the TG or the analyzer, since both are in the loop. A smooth line within limits means both are healthy.
           Sharp dips, steps or notches usually point to a cable or connector problem first, so try reseating or swapping the cable.`,
  },
  {
    id: "finish", short: "6 Finish", title: "Finish and restore",
    why: `Turns off the tracking generator and the CAL signal, and puts back the settings you had before the wizard started.`,
    before: [`You can disconnect the cable afterwards, or leave it in to measure filters and amplifiers (see the tip below).`],
    ticks: [],
    see: `The analyzer returns to the display you had before step 1. The REMOTE lamp goes off.`,
    run: "Restore my settings", est: "a few seconds",
  },
];

let wiz = { cur: 0, st: null, ticks: {}, polling: false };

function warmState() {
  const v = localStorage.getItem("r3361_warm");
  if (v === "ok") return { ok: true };
  if (!v) return { unknown: true };
  const left = WARM_MIN * 60 - (Date.now() - +v) / 1000;
  return left <= 0 ? { ok: true } : { left };
}
function stepPass(res) {
  if (!res) return null;
  const c = res.checks.filter(x => x.pass !== null && x.pass !== undefined);
  return c.every(x => x.pass);
}
function fmtVal(c) {
  if (c.text && c.value == null) return c.text;
  if (c.value == null) return "";
  const n = c.value.toFixed(2), v = (c.unit === "dB" && +n > 0 ? "+" : "") + minus(n) + " " + c.unit;
  return c.text ? `${v}<br><span class="hint">${c.text}</span>` : v;
}
function fmtLim(c) {
  if (c.lo != null && c.hi != null) {
    const half = (c.hi - c.lo) / 2, mid = (c.hi + c.lo) / 2;
    return `${minus(+mid.toFixed(2))} ± ${+half.toFixed(2)} ${c.unit}`;
  }
  if (c.hi != null) return `≤ ${plus(+c.hi.toFixed(2))} ${c.unit}`;
  if (c.lo != null) return `≥ ${minus(+c.lo.toFixed(2))} ${c.unit}`;
  return "";
}
function resTable(res) {
  if (!res) return "";
  const rows = res.checks.map(c => {
    const b = c.pass === true ? `<span class="badge pass">PASS</span>` : c.pass === false ? `<span class="badge fail">FAIL</span>` : `<span class="badge info">INFO</span>`;
    return `<tr><td>${c.name}</td><td class="num">${fmtVal(c)}</td><td class="num hint">${fmtLim(c)}</td><td>${b}</td></tr>`;
  }).join("");
  return `<table class="res"><tr><th>Check</th><th>Measured</th><th>Spec</th><th></th></tr>${rows}</table>`;
}

function renderWizard() {
  const st = wiz.st || { results: {}, log: [] };
  $("wsteps").innerHTML = WSTEPS.map((s, i) => {
    const p = stepPass(st.results[s.id]);
    const cls = [i === wiz.cur ? "cur" : "", p === true ? "pass" : p === false ? "fail" : ""].join(" ");
    return `<button class="${cls}" data-i="${i}" title="${s.title}">${p === true ? "✓ " : p === false ? "✗ " : ""}${s.short}</button>`;
  }).join("");
  $("wsteps").querySelectorAll("button").forEach(b => b.onclick = () => { wiz.cur = +b.dataset.i; renderWizard(); });

  const s = WSTEPS[wiz.cur], res = st.results[s.id];
  const running = st.state === "running", mine = running && st.step === s.id;
  const ticks = wiz.ticks[s.id] || {};
  const allTicked = s.ticks.every(([id]) => ticks[id]);
  let h = `<h3>Step ${wiz.cur + 1} of ${WSTEPS.length}: ${s.title}</h3><p>${s.why}</p>`;

  if (s.id === "begin") {
    const w = warmState();
    const warmTxt = w.ok ? `<span class="badge pass">READY</span> Warmed up.`
      : w.left ? `<span class="badge info">WARMING</span> ${Math.floor(w.left / 60)}:${String(Math.floor(w.left % 60)).padStart(2, "0")} left. You can start step 1 now; wait for the timer before step 2.`
      : `When did you switch the analyzer on?`;
    h += `<div class="box do"><b class="lbl">Warm-up</b>${warmTxt}
          <div class="btns" style="margin-top:5px"><button id="w-now">Just now: start ${WARM_MIN}-min timer</button>
          <button id="w-ok">More than ${WARM_MIN} min ago</button></div></div>`;
    const bk = (st.backups || [])[0];
    h += `<div class="box ${bk ? "" : "warn"}"><b class="lbl">Calibration EEPROM backup</b>` +
      (st.backing_up === "eeprom" ? `<span class="spin"></span> Backing up…` :
        bk ? `<span class="badge ${bk.checksum_ok ? "pass" : "fail"}">${bk.checksum_ok ? "OK" : "CHECK"}</span> Latest backup: ${bk.file}.
               The wizard doesn't write to the EEPROM, but it's good to have this.`
           : `No backup yet. Make one before calibrating, just in case. <div class="btns" style="margin-top:5px"><button id="w-bk" ${st.backing_up ? "disabled" : ""}>Back up EEPROM now</button></div>`) +
      `</div>`;
  }
  h += `<div class="box do"><b class="lbl">Before you start</b><ul>${s.before.map(x => `<li>${x}</li>`).join("")}</ul>` +
    s.ticks.map(([id, label]) => `<label class="check"><input type="checkbox" data-tick="${id}" ${ticks[id] ? "checked" : ""}> ${label}</label>`).join("") + `</div>`;
  h += `<div class="box see"><b class="lbl">What you'll see on the analyzer</b>${s.see}</div>`;
  if (s.byhand) h += `<details class="box"><summary>Doing this step from the front panel instead</summary><p style="margin:8px 0 0">Click <b>Pause</b> first: the analyzer's keys are locked while this page is live.</p><p style="margin:8px 0 0">${s.byhand}</p></details>`;
  if (s.warm && !warmState().ok) {
    const w = warmState();
    h += `<div class="box warn"><b class="lbl">${w.left ? "Still warming up" : "Warm-up not confirmed"}</b>` +
      (w.left ? `${Math.ceil(w.left / 60)} min left on the warm-up timer. ` : `Set the warm-up in step 1 if you know when the analyzer was switched on. `) +
      `Calibrating a cold analyzer gives results that drift as it warms. You can run it anyway and repeat it later.</div>`;
  }

  h += `<div class="runrow">`;
  if (mine) h += `<button class="primary" disabled><span class="spin"></span> Running… ${Math.round(st.elapsed || 0)} s</button><button id="w-stop">Stop</button>`;
  else h += `<button class="primary" id="w-run" ${running || !allTicked || st.backing_up ? "disabled" : ""}>${res ? "Run again" : s.run}</button>
             <span class="hint">${running ? "Another step is running…" : st.backing_up ? "Wait until the backup is done." : !allTicked ? "Tick the box above first." : "Takes " + s.est + "."}</span>`;
  h += `</div>`;

  if ((mine || (st.step === s.id && st.log.length)) && st.log.length)
    h += `<div class="wlog" id="wlog">${st.log.map(l => `${l.t.toFixed(1).padStart(5)} s  ${minus(l.msg)}`).join("\n")}</div>`;
  if (st.step === s.id && st.state === "error")
    h += `<div class="box warn"><b class="lbl">Couldn't finish this step</b>${st.error}</div>`;

  if (res) {
    const p = stepPass(res);
    h += `<div class="verdict ${p === false ? "fail" : "pass"}">${p === false ? "✗ Something is out of spec, see below" : "✓ All checks passed"}</div>`;
    h += resTable(res);
    if (s.note) h += `<p class="hint">${s.note}</p>`;
    if (s.id === "selfcal") h += healthLine();
    if (s.id === "calsignal" && p === false && !st.results.selfcal)
      h += `<div class="box warn">You haven't run step 2 (CAL ALL) in this session. Run it, then repeat this check.</div>`;
  }
  if (s.id === "finish" && res) h += summaryHtml(st);

  h += `<div class="navrow"><button id="w-back" ${wiz.cur === 0 ? "disabled" : ""}>← Back</button>
        ${wiz.cur < WSTEPS.length - 1 ? `<button id="w-next" class="${res ? "primary" : ""}">${res ? "Next step →" : "Skip →"}</button>` : `<button id="w-done">Close wizard</button>`}</div>`;
  $("wcard").innerHTML = h;

  const on = (id, fn) => { const e = $(id); if (e) e.onclick = fn; };
  $("wcard").querySelectorAll("[data-tick]").forEach(c => c.onchange = () => {
    (wiz.ticks[s.id] = wiz.ticks[s.id] || {})[c.dataset.tick] = c.checked; renderWizard();
  });
  on("w-now", () => { localStorage.setItem("r3361_warm", Date.now()); renderWizard(); });
  on("w-ok", () => { localStorage.setItem("r3361_warm", "ok"); renderWizard(); });
  on("w-bk", async () => { await startBackup("eeprom"); pollWizard(); });
  on("w-run", async () => {
    // carry ticks forward: same physical setup in consecutive steps
    try { const w = warmState(); await api("/api/cal/run", { step: s.id, warm: w.ok ? true : w.left ? false : null }); } catch (e) { log(e.message, true); }
    pollWizard();
  });
  on("w-stop", () => api("/api/cal/stop", {}));
  on("w-back", () => { wiz.cur--; renderWizard(); });
  on("w-next", () => { wiz.cur++; inheritTicks(); renderWizard(); });
  on("w-done", () => showPanel(null)); on("w-health", () => openHealth($("wcard").ownerDocument.defaultView));
  const wl = $("wlog"); if (wl) wl.scrollTop = wl.scrollHeight;
}
function inheritTicks() {
  const s = WSTEPS[wiz.cur], prev = WSTEPS[wiz.cur - 1];
  if (!prev || wiz.ticks[s.id]) return;
  const pt = wiz.ticks[prev.id] || {};
  wiz.ticks[s.id] = Object.fromEntries(s.ticks.map(([id]) => [id, !!pt[id]]));
}

function summaryHtml(st) {
  const done = WSTEPS.filter(s => s.id !== "begin" && s.id !== "finish" && st.results[s.id]);
  const all = done.every(s => stepPass(st.results[s.id]) !== false);
  let h = `<div class="box ${all ? "" : "warn"}"><b class="lbl">Summary</b>` +
    WSTEPS.filter(s => s.id !== "finish").map(s => {
      const p = stepPass(st.results[s.id]);
      return `<div>${p === true ? "✓" : p === false ? "✗" : "–"} ${s.title}${st.results[s.id] ? "" : ` <span class="hint">(not run)</span>`}</div>`;
    }).join("") + `<div class="btns" style="margin-top:8px"><button id="w-report">Download report</button><button id="w-health">Health record</button><button id="w-reset">Start over</button></div></div>`;
  h += `<div class="box"><b class="lbl">Tip: measuring a filter, amplifier or cable</b>
        With the cable connected TG OUTPUT → INPUT, switch the <b>Generator</b> on, set the frequency range you want and click
        <b>Store reference</b> above the plot. Then put your device in between. The plot reads its gain or loss directly in dB.</div>`;
  setTimeout(() => {
    const r = $("w-report"); if (r) r.onclick = () => downloadReport(st);
    const z = $("w-reset"); if (z) z.onclick = async () => { await api("/api/cal/reset", {}); wiz = { cur: 0, st: null, ticks: {}, polling: false }; overlay = null; pollWizard(); };
  });
  return h;
}
function downloadReport(st) {
  const lines = [`Advantest R3361A EasyATE calibration report  ${new Date().toLocaleString()}`, `Analyzer: ${(st.info || {}).model || S.model || "?"}`, ""];
  for (const s of WSTEPS) {
    const r = st.results[s.id];
    lines.push(`== ${s.title} ==${r ? "  (" + r.time + ")" : "  not run"}`);
    if (r) for (const c of r.checks) {
      const v = c.value != null ? `${(+c.value.toFixed(3) || 0).toFixed(3)} ${c.unit}` : (c.text || "");
      const lim = fmtLim(c).replace(/±/g, "+/-").replace(/≤/g, "<=").replace(/≥/g, ">=").replace(/−/g, "-");
      lines.push(`  ${c.pass === true ? "PASS" : c.pass === false ? "FAIL" : "INFO"}  ${c.name}: ${v}${lim ? "   (spec " + lim + ")" : ""}`);
    }
    lines.push("");
  }
  const fr = st.results.flatness;
  if (fr && fr.trace) {
    lines.push("== Flatness trace (TG -> cable -> INPUT) ==", "freq_hz,level_dbm");
    const [a, b] = fr.trace.freqs;
    fr.trace.levels.forEach((v, i) => lines.push(`${Math.round(a + (b - a) * i / 700)},${v}`));
  }
  download(new Blob([lines.join("\n")], { type: "text/plain" }), "txt");
}

async function pollWizard() {
  try {
    const prev = wiz.st;
    wiz.st = await fetch("/api/cal").then(r => r.json());
    const fr = wiz.st.results.flatness;
    if (fr && fr.trace && overlay !== fr.trace && (!overlay || overlay.ref30 !== fr.trace.ref30)) { overlay = fr.trace; draw(); }
    // a step just finished: refresh the live view and settings
    if (prev && prev.state === "running" && wiz.st.state !== "running") {
      showBusy(null); if (!running) setRunning(true);
      refreshSettings(); await readHealth();
    }
  } catch (e) { /* server down: keep last state */ }
  // don't rebuild the card under a finger that's clicking, and keep the "by hand" part open
  if (panelOpen("wiz") && !$("wcard").matches(":active")) {
    const open = $("wcard").querySelector("details[open]"), at = $("wizard").scrollTop;
    renderWizard();
    if (open) { const d = $("wcard").querySelector("details"); if (d) d.open = true; }
    $("wizard").scrollTop = at;
  }
  const busyNow = wiz.st && (wiz.st.state === "running" || wiz.st.backing_up);
  clearTimeout(wiz.timer);
  if (panelOpen("wiz") || busyNow) wiz.timer = setTimeout(pollWizard, busyNow ? 800 : 3000);
}
