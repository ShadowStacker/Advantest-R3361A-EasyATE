// Learn: short lessons on the user's own analyzer, done with its keys or by the page.
// setup(): set up a view or a sound in one go. Explore uses it too.
async function setup(name, arg) {
  if (!running) setRunning(true);
  showBusy(name === "listen" ? "Tuning…" : "Setting up the analyzer…");
  let r; try { r = await act(name, arg); } finally { showBusy(null); }
  if (r) log("");
  marks = []; cur = 0; wish = null; resetHold(); setRel(false);
  return r;
}
const goView = arg => setup("prepare", arg);

const k = s => `<span class="cap">${s}</span>`;   // a key on the analyzer
const near = (a, b, tol) => a != null && Math.abs(a - b) <= tol;
const top_ = () => T ? T.levels.reduce((m, v, i) => freqAt(i) > (S.span > 1e9 ? 25e6 : 0) && v > m ? v : m, -999) : NaN;
const db = v => fmtL(v);
const to30 = async () => { if (near(S.center, 30e6, 2.4e6)) return false; await set("center", 30e6); return true; };
const CAL_VIEW = { start: 27.5e6, stop: 32.5e6, cal: true, detector: "sample" };
const typed = (x, unit) => [...String(x), unit].map(k).join(" ");   // digits one by one, then the unit key
// step: text, go (do it for me), ok (done?), keys (the same on the analyzer's own keys) and watch (what they change),
// live (numbers under the text), after (shown once done)
const LESSONS = [
  { id: "find", title: "Find a signal", mins: 4, need: "Nothing. It uses the analyzer's own test signal.", about: "What the screen shows, and the three keys you'll use most: center, span and reference level.",
    setup: { full: true, cal: true, ref: 0 }, steps: [
      { text: `The screen is a map of radio signals. <b>Left to right is frequency</b>, from 0 to 2.6 GHz. <b>Bottom to top is strength.</b> The fuzzy band along the bottom is noise, which is always there.<br><br>The tall spike at the far left isn't a signal. It's the analyzer hearing itself, and every analyzer like this has it.` },
      { text: `The analyzer is making a test signal at <b>30 MHz</b>. At this scale it's squashed against that spike. Put it in the middle: set the center frequency to 30 MHz.`, keys: `${k("CENTER FREQ")} ${typed(30, "MHz")}`, watch: ["center"],
        go: () => set("center", 30e6), ok: () => near(S.center, 30e6, 1e6), after: "The middle of the screen is now 30 MHz. The spike just left of it is still the analyzer hearing itself." },
      { text: `Now zoom in. <b>Span</b> is how much you see from the left edge to the right edge. Set it to 5 MHz.`, keys: `${k("FREQ SPAN")} ${typed(5, "MHz")}`, watch: ["span", "center"],
        go: async () => { await to30(); await set("span", 5e6); }, ok: () => near(S.span, 5e6, 1e6) && near(S.center, 30e6, 2.4e6), after: "There it is. One clean peak, all by itself." },
      { text: `Read it. Click the tip of the peak, and a <b>marker</b> shows its frequency and level.`, keys: k("PEAK"), watch: ["marker"],
        go: async () => { if (await to30() || !near(S.span, 5e6, 1e6)) { await set("span", 5e6); await settled(); } peak(); }, ok: () => markNow() != null && !isZero() && near(marks[cur].f, 30e6, 2e5) && (peak(), true),
        after: () => `It should read close to <b>−20 dBm</b>, and yours says <b>${db(top_())}</b>. dBm is strength on a scale where 0 is one milliwatt, and every 10 dB down is ten times less. So −20 dBm is a hundredth of a milliwatt.` },
    ], recap: "Center picks where you look, span picks how much you see, and the marker reads the answer. That's most of using a spectrum analyzer." },
  { id: "rbw", title: "See smaller signals", mins: 4, need: "Nothing. It uses the analyzer's own test signal.", about: "Resolution bandwidth (RBW), the setting that most often decides whether you see a weak signal.",
    setup: { ...CAL_VIEW, rbw: 300e3, ref: -15 }, steps: [
      { text: `The analyzer looks through a narrow window that slides across the screen. <b>RBW is the width of that window.</b> It's 300 kHz now. The peak looks that wide even though the real signal is far thinner.`, live: () => `Noise ${noiseText()} · one sweep ${fmtT(S.sweep)}` },
      { text: `Make the window ten times narrower: set RBW to 30 kHz. Watch the peak <b>and</b> the noise.`, keys: `${k("COUPLE")} <b>RBW</b> ${typed(30, "kHz")}`, watch: ["rbw"], before: () => ({ n: noise(), s: S.sweep }),
        go: () => set("rbw", 30e3), ok: () => near(S.rbw, 30e3, 100), live: () => `Noise ${noiseText()} · one sweep ${fmtT(S.sweep)}`,
        after: m => `The peak got thinner, but not lower. The noise went from ${noiseText(m.n)} to <b>${noiseText()}</b>. A window ten times narrower lets in ten times less noise, which is about 10 dB.` },
      { text: `So why not always go narrow? Try 3 kHz and watch how long each sweep takes.`, keys: `${k("COUPLE")} <b>RBW</b> ${typed(3, "kHz")}`, watch: ["rbw"], before: () => ({ s: S.sweep }),
        go: () => set("rbw", 3e3), ok: () => near(S.rbw, 3e3, 100), live: () => `One sweep ${fmtT(S.sweep)}`,
        after: m => `One sweep went from ${fmtT(m.s)} to <b>${fmtT(S.sweep)}</b>. That's the trade: narrow sees weaker signals, wide is faster. For signals that come and go, fast often wins.` },
      { text: `Most of the time you can let the analyzer choose. Set RBW back to automatic.`, keys: `${k("COUPLE")} <b>ALL AUTO</b>`, watch: ["rbw_auto"], go: () => set("rbw", "auto"), ok: () => S.rbw_auto, after: "Automatic picks a sensible RBW whenever you change the span." },
    ], recap: "Can't see a weak signal? Narrow the RBW. Too slow, or missing short bursts? Widen it." },
  { id: "level", title: "Get the level right", mins: 5, need: "Nothing. It uses the analyzer's own test signal.", about: "Reference level, scale and the attenuator: read levels accurately and keep the analyzer safe.",
    setup: { ...CAL_VIEW, rbw: 100e3, ref: 0 }, steps: [
      { text: `The top line of the screen is the <b>reference level</b>. It's 0 dBm now, and each line down is 10 dB less. The peak's tip is about two lines down, so it's near −20 dBm.` },
      { text: `Bring the peak closer to the top: set the reference level to −10 dBm.`, keys: `${k("REF LEVEL")} ${typed(10, "MHz")}<br>There's no minus key: the MHz key doubles as −dBm.`, watch: ["ref"], before: () => ({ p: top_() }), go: () => set("ref", -10), ok: () => near(S.ref, -10, .1),
        after: m => `The picture moved up but the reading barely changed: ${db(m.p)} before, <b>${db(top_())}</b> now. The reference level moves the picture, not the signal.<br><br>Keep every peak <b>below the top line</b>. Above it, the analyzer can't tell you how strong the signal is.` },
      { text: `Zoom in on the level: set the scale to 2 dB per division. Small differences become easy to see, which is handy for comparing antennas or cables.`, keys: `${k("REF LEVEL")} <b>X dB/div</b> ${typed(2, "GHz")}<br>The GHz key doubles as dB.`, watch: ["dbdiv"], go: () => set("dbdiv", 2), ok: () => near(S.dbdiv, 2, .01), after: "Same peak, five times the detail. The noise is far below the bottom of the screen now." },
      { text: `Go back to 10 dB per division to see everything again.`, keys: `${k("REF LEVEL")} <b>X dB/div</b> ${typed(10, "GHz")}`, watch: ["dbdiv"], go: () => set("dbdiv", 10), ok: () => near(S.dbdiv, 10, .01) },
      { text: `Last one: the <b>attenuator</b>. It weakens whatever comes in, to protect the delicate parts behind the INPUT connector. Set it to 30 dB and watch the noise.`, keys: `${k("COUPLE")} <b>ATT</b> ${typed(30, "GHz")}<br>The GHz key doubles as dB.`, watch: ["att"], before: () => ({ n: noise() }),
        go: () => set("att", 30), ok: () => near(S.att, 30, .1), live: () => `Peak ${db(top_())} · noise ${noiseText()}`,
        after: m => `The peak still reads right, because the analyzer corrects for its own attenuator. The noise rose from ${noiseText(m.n)} to <b>${noiseText()}</b>. So: more attenuation for strong signals, less for weak ones.` },
    ], recap: "Keep peaks below the top line, and use more attenuation when a signal might be strong. Never put a transmitter straight on INPUT: use “Connect a transmitter…” first." },
  { id: "air", title: "Hear a real signal", mins: 5, need: "An antenna on INPUT, and headphones or a small speaker for PHONE.", about: "Put it together: find an FM station, look at it closely, and listen to it.",
    setup: { start: 87.5e6, stop: 108.3e6, rbw: 100e3, sweep: 0.2 }, hold: true, steps: [
      { text: `This is the FM radio band, 88 to 108 MHz, coming in on your antenna. Every hump is a station. The yellow trace is now. The blue one keeps the highest level seen.` , live: () => { const s = strongest(); return s ? `Strongest so far: ${fmtF(s.f)} at ${db(s.level)}` : "No station found yet. Check the antenna."; } },
      { text: m => `Zoom in on the strongest station${m.st ? `, <b>${fmtF(m.st.f)}</b>` : ""}: put it in the center with a span of 1 MHz. Everything else goes back to automatic.`, before: () => ({ st: strongest() }),
        keys: m => m.st && `${k("COUPLE")} <b>ALL AUTO</b><br>${k("CENTER FREQ")} ${typed(+(m.st.f / 1e6).toFixed(1), "MHz")}<br>${k("FREQ SPAN")} ${typed(1, "MHz")}`, watch: ["center", "span"],
        go: async m => { if (!(m.st ??= strongest())) return noStation(); await act("all_auto"); await set("center", m.st.f); await set("span", 1e6); }, ok: m => m.st && near(S.center, m.st.f, 15e4) && near(S.span, 1e6, 2e5),
        after: `Watch the yellow trace wobble. <b>That's the music.</b> FM moves the signal's frequency along with the sound, so louder passages spread wider. The blue trace shows the full width, around 200 kHz.` },
      { text: `Now let's hear it. Plug headphones or a speaker into <b>PHONE</b>, but don't put headphones on yet. The analyzer will stop sweeping and stay on this one frequency.`, watch: ["span_mode"],
        keys: `${k("MENU")} <b>NEXT MENU</b> <b>SOUND</b> <b>FM</b> <b>VOLUME MIN</b><br>${k("COUPLE")} <b>RBW</b> ${typed(300, "kHz")}<br>${k("FREQ SPAN")} <b>ZERO SPAN</b>`,
        go: async () => { const st = LS.mem[1]?.st ?? strongest(); if (!st) return noStation(); await setup("listen", { freq: st.f, mode: "fm", rbw: 300e3, volume: "min" }); }, goLabel: "Play it quietly", ok: () => S.explore?.listening || S.span_mode === "zero",
        after: () => `You should hear the station. Too quiet? <span class="btns" style="margin-top:5px"><button data-vol="min">Quiet</button><button data-vol="mid">Medium</button><button data-vol="max">Loud</button></span><br>The plot changed as well: left to right is <b>time</b> now. This is called <b>zero span</b>, and it's how you watch one signal from moment to moment.` },
    ], recap: "You found a signal, measured it and listened to it. Explore has 15 more places to try. Aircraft and weather radio are good next stops." },
];
const strongest = () => hold && T && T.stop > T.start ? findSignals(hold, T.start, T.stop, BANDS.find(b => b.id === "fm"), S.rbw || 0).filter(s => !s.wide)[0] : null;
const noStation = () => log("No station found yet. Check the antenna, then try again.", true);
const blank = id => ({ id, i: 0, mem: [], done: [], after: [] });
let LS = blank(null), lessonBusy = false;
const lesson = () => LESSONS.find(l => l.id === LS.id), step = () => lesson()?.steps[LS.i];
const lessonsDone = () => JSON.parse(localStorage.getItem("easyate_lessons") || "[]");
const val = (x, m) => typeof x === "function" ? x(m) : x;

// Doing the steps with the analyzer's own keys. It locks them while a program talks to it, so meanwhile the live view
// stops, and we only ask now and then for the setting the step is about.
let hands = false, askN = 0;
const keysOf = () => step()?.keys && val(step().keys, LS.mem[LS.i]);
async function handOver() {
  const want = () => hands && panelOpen("learn") && !!keysOf() && !LS.done[LS.i] && !lessonBusy;
  if (want() === keysOut) return;
  if (keysOut) await api("/api/action", { name: "local" }).catch(() => {});   // tells the server we're done, for other open pages too
  keysOut = want(); showBusy(null);
}
async function glance() {
  const names = [...step().watch, "att"], name = names[askN++ % names.length];
  try {
    const r = await api("/api/glance?name=" + name); if (r.busy) return;
    Object.assign(S, r);
    if (r.marker > 0 && T.start <= r.marker && r.marker <= T.stop) setMark({ f: r.marker });
  } catch (e) { log(e.message, true); }
}

function renderLearn() {
  handOver();
  const les = lesson();
  if (!les) {
    const done = lessonsDone();
    $("learncard").innerHTML = `<p>Short lessons on your own analyzer. Do each step with its own keys, or let this page do it for you.</p>
      <div class="lessons">${LESSONS.map((l, i) => `<button data-les="${l.id}"><span>${l.mins} minutes</span><b>${done.includes(l.id) ? "✓ " : ""}${i + 1}. ${l.title}</b><small>${l.about}</small><small>You need: ${l.need}</small></button>`).join("")}</div>
      <p class="hint">Your present settings come back when you leave a lesson.</p>`;
    return;
  }
  if (LS.i >= les.steps.length) {
    const next = LESSONS[LESSONS.indexOf(les) + 1];
    $("learncard").innerHTML = `<h3>✓ ${les.title}: done</h3><div class="box see"><b class="lbl">Remember</b>${les.recap}</div>
      <div class="navrow"><button data-l="list">All lessons</button>${next ? `<button class="primary" data-les="${next.id}">Next: ${next.title} →</button>` : `<button class="primary" data-l="explore">Go exploring →</button>`}</div>`;
    return;
  }
  const s = step(), m = LS.mem[LS.i], ok = LS.done[LS.i], todo = !!s.ok && !ok, keys = todo && keysOf();
  $("learncard").innerHTML = `<h3>${les.title}</h3><div class="dots">${les.steps.map((_, i) => `<i class="${i < LS.i || LS.done[i] ? "d" : ""} ${i === LS.i ? "c" : ""}"></i>`).join("")}</div>
    <p class="big">${val(s.text, m)}</p>
    ${todo ? `<div class="box do"><b class="lbl">Your turn${keys && hands ? ", on the analyzer" : ""}</b>
      ${keys && hands ? `<div class="keys">${keys}</div><p class="hint">${/<b>/.test(keys) ? "Bold names are on the analyzer's screen: press the key beside them. " : ""}The lesson goes on when you've done it.</p>` : ""}
      <div class="btns" style="margin-top:5px"><button data-l="go" class="${hands ? "" : "primary"}">${s.goLabel || "Do it for me"}</button>${keys ? `<button data-l="hands">${hands ? "Back to the live picture" : "Use the analyzer's keys"}</button>` : ""}</div></div>` : ""}
    ${s.live ? `<div class="live" id="l-live"></div>` : ""}
    ${ok ? `<div class="box good"><b class="lbl">✓ Got it</b>${LS.after[LS.i]}</div>` : ""}
    <div class="navrow"><button data-l="back">${LS.i ? "← Back" : "All lessons"}</button><button data-l="next" class="${todo ? "" : "primary"}">${todo ? "Skip →" : "Next →"}</button></div>`;
  tickLesson();
}
function enterStep(i) {
  const les = lesson(), s = les.steps[i]; LS.i = i;
  if (s && !LS.mem[i]) LS.mem[i] = s.before ? s.before() : {};
  if (i >= les.steps.length) localStorage.setItem("easyate_lessons", JSON.stringify([...new Set([...lessonsDone(), les.id])]));
  renderLearn();
}
async function startLesson(id) {
  const les = LESSONS.find(l => l.id === id);
  const r = await goView({ ...les.setup, save: true }); if (!r) return;   // your settings come back when you leave
  LS = blank(id); setHold(!!les.hold); enterStep(0);
}
async function leaveLesson() { LS = blank(null); handOver(); setHold(false); await setup("put_back"); }
// until there's a trace entirely from the new setting, so that the numbers are right
async function settled() { const t = performance.now(); while (!(T.fresh && T.at > t + 400) && performance.now() - t < 12e3) await rest(100); }
async function tickLesson() {
  const at = LS, i = LS.i, s = step(), m = LS.mem[i]; if (!s || !T) return;
  const live = $("l-live"); if (live) live.textContent = s.live();
  if (!s.ok || LS.done[i] || lessonBusy || !s.ok(m)) return;
  lessonBusy = true; await handOver();
  try { await refreshSettings(); await settled(); } finally { lessonBusy = false; }
  if (LS === at && LS.i === i) { LS.done[i] = true; LS.after[i] = val(s.after, m) || "Well done."; renderLearn(); }
  handOver();
}
(async () => {
  for (;;) {
    await new Promise(r => setTimeout(r, keysOut ? 600 : 1000));
    await handOver();
    if (!panelOpen("learn") || !LS.id) continue;
    if (keysOut) await glance(); else await refreshSettings();
    tickLesson();
  }
})();
$("learncard").addEventListener("click", async e => {
  const b = e.target.closest("button"); if (!b) return;
  const at = LS, s = step(), l = b.dataset.l;
  if (b.dataset.vol) return act("sound", { volume: b.dataset.vol });
  if (b.dataset.les) return startLesson(b.dataset.les);
  if (l === "hands") { hands = !hands; return renderLearn(); }
  if (l === "go") { b.disabled = true; await s.go(LS.mem[LS.i]); b.disabled = false; return tickLesson(); }
  if (l === "next") {
    // the next step builds on this one: do what's being skipped
    if (s.ok && !LS.done[LS.i] && !lessonBusy && LS.i + 1 < lesson().steps.length) {
      b.disabled = lessonBusy = true; b.textContent = "One moment…"; handOver();
      try { await s.go(LS.mem[LS.i]); await settled(); } finally { lessonBusy = false; }
      if (LS !== at) return;
    }
    return enterStep(LS.i + 1);
  }
  if (l === "back" && LS.i) return enterStep(LS.i - 1);
  if (l === "explore") return showPanel("ex");
  if (l) { await leaveLesson(); renderLearn(); }
});
