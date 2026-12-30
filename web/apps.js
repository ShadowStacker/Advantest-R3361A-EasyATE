// The Apps tab: tools and games that run on the analyzer's own screen. EasyATE loads them (src/apps.rs), and then leaves the analyzer alone
// until someone comes back here. The programs themselves are in apps/.
// `on`: null for the maze and the waterfall, which survive switching off, or else the place in the analyzer's own list (apps/apps.txt).
// `soft`: its softkey in the USER menu. `at`: its picture in apps.png. `keys`: [key, what it does]
const PROGRAMS = [
  { name: "Waterfall", on: null, soft: 2, at: 1, tool: true, line: "The band over time, line by line", about: "What was on the air in the last minutes, in the view that the analyzer has right now.", keys: [["Knob", "Brightness"], ["Softkeys", "Named on the screen"]] },
  { name: "Hopping watch", on: 0, at: 2, tool: true, line: "Four bands in turn", about: "Four waterfalls, one for each band. The analyzer tunes from one to the next all by itself.", keys: [["Knob", "Choose a band's place"], ["1, 2", "Another band for it"]] },
  { name: "Burst catcher", on: 1, at: 3, tool: true, line: "Lists every transmission", about: "Stands on the center frequency and lists each transmission: when, how long, how strong, and how long after the last one. Good for remote controls and LoRa packets.", keys: [["Knob", "How far above the noise a burst has to be"], ["1", "Clear the list"], ["2", "Hold it"]] },
  { name: "Logger", on: 2, at: 4, tool: true, line: "The strongest signal, for hours", about: "Notes the strongest signal of every interval, up to 4,800 times, without a PC. The list is gone when the analyzer is switched off.", keys: [["Knob", "Seconds per entry"], ["1", "Start and stop"], ["3", "Draw it anew"]] },
  { name: "Tuning helper", on: 3, at: 5, tool: true, line: "The level in huge digits", about: "Tune a filter or an antenna, and read the level from across the bench. A mark shows the best so far.", keys: [["1", "Forget the best"], ["2", "Look for the highest or the lowest"], ["3", "Only the center frequency"]] },
  { name: "Heat view", on: 4, at: 6, tool: true, line: "Rare signals behind steady ones", about: "How often each level occurs. What's there only now and then stays visible, even behind a steady signal.", keys: [["1", "Clear"], ["2", "Never fade"]] },
  { name: "Signal Invaders", on: 5, at: 7, line: "Real peaks come down", about: "The strongest signals on the air are the attackers. Shoot them before they land.", keys: [["Knob", "Move"], ["1 to 3, step keys", "Fire"]] },
  { name: "Spectrum Lander", on: 6, at: 8, line: "Land between the peaks", about: "The live spectrum is the ground. Set the lander down on the platform, gently.", keys: [["Knob", "Thrust"], ["1, 2", "Left, right"], ["3", "Full thrust"]] },
  { name: "Breakout", on: 7, at: 9, line: "A wall made of signals", about: "The spectrum builds the wall. Take it down brick by brick.", keys: [["Knob", "Move the paddle"]] },
  { name: "Snake", on: 8, at: 10, line: "Eats the strongest signals", about: "The food appears where the signals are. Don't bite yourself.", keys: [["Knob", "Turn left, right"], ["Step keys, 1, 2", "The same"]] },
  { name: "Falling Blocks", on: 9, at: 11, line: "Ten wide, twenty high", about: "Fill whole rows. You know this one.", keys: [["Knob", "Move"], ["1", "Turn"], ["2", "Drop"]] },
  { name: "Asteroids", on: 10, at: 12, line: "Turn, thrust, fire", about: "Break the rocks before one hits you.", keys: [["Knob", "Turn"], ["1", "Fire"], ["2", "Thrust"]] },
  { name: "Fox hunt", on: 11, at: 13, line: "Real signals hidden in a maze", about: "Three of the strongest signals are hidden in the maze. The bar grows as you get closer.", keys: [["Knob, 3, 4", "Turn"], ["1, 2, step keys", "Forward, back"]] },
  { name: "Interference", on: 12, at: 14, line: "A shooter in the maze", about: "Something is jamming the band. Find it and switch it off.", keys: [["1, 2", "Fire"], ["Step keys", "Walk"], ["Knob", "Turn"]] },
  { name: "Maze", on: null, soft: 1, at: 0, line: "Find the way out in 3D", about: "Walk through a maze in 3D on a spectrum analyzer from 1994. The exit is somewhere.", keys: [["Knob", "Turn"], ["Step keys, softkeys", "Walk"]] },
];
// `open`: the app whose details are shown, `now`: the one that's being used, `replace`: someone has agreed that what's there may go
const AP = { job: {}, following: false, trouble: "", open: null, now: null, replace: false };

async function askApps(ask) {
  if (atWork()) return; AP.trouble = ""; log("");
  try { if (ask.do === "open" && S.explore?.listening) await stopListen(); AP.job = await api("/api/apps", ask); } catch (e) { AP.trouble = sentence(e.message); if (ask.do === "back") AP.job = await api("/api/apps"); }
  renderApps(); followApps();
}
// Ask how it's getting on until it's done. Another page may have started it
async function followApps() {
  if (AP.following) return; AP.following = true;
  try {
    do {
      const was = AP.job; let j; try { j = await api("/api/apps"); } catch (e) { await rest(2000); continue; }
      if (AP.job !== was) continue;   // something was started meanwhile, and that answer is from before
      AP.job = j; if (was.doing && !j.doing && j.trouble) AP.trouble = sentence(j.trouble);
      if (!j.doing && was.doing === "load" && !j.trouble) log("The apps are loaded.");
      if (j.away) { $("prot").className = "off"; $("prot").textContent = "Protection rests"; }   // the next trace sets it right
      if (was.doing !== j.doing || was.away !== j.away) renderApps(); else showLoading(); if (j.doing || j.away) await rest(j.doing ? 400 : 1500);
    } while (AP.job.doing || AP.job.away);
  } finally { AP.following = false; }
}
async function openApps() { AP.trouble = ""; AP.replace = false; renderApps(); try { AP.job = await api("/api/apps"); } catch (e) { return log(e.message, true); } renderApps(); if (AP.job.doing || AP.job.away) return followApps(); if (!AP.job.behind) askApps({ do: "look" }); }

const appReady = p => AP.job.behind?.is === "ours" && (p.on == null || AP.job.loaded);
const appPicture = p => { const i = el("i", "shot"); i.style.backgroundPosition = `${p.at % 5 * 25}% ${Math.floor(p.at / 5) * 50}%`; return i; };
function appTile(p) {
  const b = el("button", "app"); b.append(appPicture(p), el("b", "", p.name), el("small", "", p.line)); b.onclick = () => { AP.open = p; renderApps(); $("appspane").scrollTop = 0; }; return b;
}
function keyTable(p) { const t = el("table", "res"); t.append(...[...p.keys, ["6", p.on == null ? "Back to the analyzer" : "Back to the list"]].map(([k, what]) => { const tr = el("tr"); tr.append(el("td", "", /^\d/.test(k) ? "Softkey " + k : k), el("td", "", what)); return tr; })); return t; }
function showLoading() {
  const j = AP.job, bar = $("ap-bar"); if (!bar) return; bar.style.width = (j.size ? Math.min(100, 100 * j.done / j.size) : 0) + "%";
  $("ap-state").textContent = !j.size || j.left == null ? "" : `${Math.round(100 * j.done / j.size)}%, about ${j.left < 90 ? Math.max(1, Math.round(j.left)) + " s" : Math.round(j.left / 60) + " min"} left`;
}
// what's in the analyzer, and what to do about it
function appsBox() {
  const j = AP.job, is = j.behind?.is, box = el("div", "box " + (is === "ours" && j.loaded ? "good" : "do")), btns = el("div", "btns"), say = (head, ...texts) => box.append(el("b", "", head), ...texts.map(t => el("p", "", t))), button = (text, run, primary) => { const b = el("button", primary ? "primary" : "", text); b.onclick = run; btns.append(b); return b; };
  if (j.doing) {
    say({ look: "Looking what's in the analyzer…", load: "Loading the apps…", remove: "Taking the apps out…" }[j.doing]);
    if (j.doing === "load") { const m = el("div", "meter"), bar = el("div"), state = el("p"); bar.id = "ap-bar"; state.id = "ap-state"; m.append(bar); box.append(m, state); button("Stop", e => { e.target.disabled = true; api("/api/apps", { do: "stop" }).catch(x => log(x.message, true)); }); box.append(btns); }
    return box;
  }
  if (!is) { say("What's in the analyzer?", "EasyATE has to look first."); button("Look", () => askApps({ do: "look" }), true); }
  else if (is === "ours" && j.loaded) { say("The apps are in the analyzer", "Its USER key opens them at any time, also without a PC. After switching off, load them again: only the maze and the waterfall stay."); button("Take them out", () => { if (confirm("Take all apps out of the analyzer?")) askApps({ do: "remove" }); }); }
  else if (is === "ours") { say("Thirteen of the fifteen are gone", "They live in working memory, which forgets everything when the analyzer is switched off. The maze and the waterfall are still there."); button("Load them again", () => askApps({ do: "load" }), true); button("Take them out", () => { if (confirm("Take all apps out of the analyzer?")) askApps({ do: "remove" }); }); }
  else {
    const mine = is === "theirs"; say(mine ? "Something of yours is in the way" : is === "older" ? "An earlier version is in the analyzer" : "Load the apps into the analyzer", mine ? `${[j.behind.keys && "the softkeys that you've chosen for USER", j.behind.traces && "the traces that are saved in channels 1 and 2"].filter(Boolean).join(", and ")} would be replaced. EasyATE keeps a copy of that memory in its backups folder first.`.replace(/^./, c => c.toUpperCase()) : is === "older" ? "The new one takes its place, and adds what's missing. EasyATE keeps a copy of the settings memory first." : "They go into free memory. The calibration isn't touched, and EasyATE keeps a copy of the settings memory first.");
    box.append(el("p", "hint", "From then on, don't SAVE to channel 1 or 2 with a trace: that overwrites the maze and the waterfall."));
    const go = button(is === "older" ? "Update" : "Load", () => askApps({ do: "load", replace: AP.replace }), true); if (mine) { const l = el("label", "check"), tick = el("input"); tick.type = "checkbox"; tick.checked = AP.replace; tick.onchange = () => { AP.replace = tick.checked; go.disabled = !AP.replace; }; l.append(tick, el("span", "", "It may be replaced")); box.append(l); go.disabled = !AP.replace; }
  }
  box.append(btns); return box;
}
// how to go on at the analyzer
function appSteps(p) {
  const list = el("ol"), step = t => list.append(el("li", "", t)); step("Press USER on the analyzer.");
  if (p?.on == null && p) step(`Press softkey ${p.soft}, next to “${p.name}”.`); else { step("Press softkey 3, next to “Apps”."); step(p ? `${p.name} is chosen already. Press softkey 1 to start.` : "Choose with the knob, and start with softkey 1."); } return list;
}
function renderApps() {
  if (!panelOpen("ap")) return; const box = $("apcard"), j = AP.job, p = AP.open, trouble = el("div", "box warn", AP.trouble.replace(/\w$/, "$&.")); trouble.hidden = !AP.trouble;
  if (/backup of the calibration/.test(AP.trouble)) { const b = el("button", "", "Open backups"), row = el("div", "btns"); b.onclick = openBackups; row.append(b); trouble.append(row); }
  if (j.away) {
    const now = el("div", "box see"), row = el("div", "btns"), back = el("button", "primary", "Done, back to the live picture"); back.onclick = () => { back.disabled = true; back.textContent = "One moment…"; askApps({ do: "back" }); };
    now.append(el("b", "", AP.now ? AP.now.name : "The analyzer is yours"), appSteps(AP.now)); row.append(back);
    return box.replaceChildren(trouble, now, ...AP.now ? [appPicture(AP.now), keyTable(AP.now)] : [], row, el("p", "hint", "Meanwhile, EasyATE keeps quiet, because an app ends as soon as anything comes over the cable. So the input protection rests, too. If the screen ever stands still, press PRESET."));
  }
  if (p) {
    const top = el("div", "btns"), back = el("button", "", "← All apps"), go = el("button", "primary", p.tool ? "Use it on the analyzer" : "Play it on the analyzer"); back.onclick = () => { AP.open = null; renderApps(); }; go.disabled = !appReady(p) || !!j.doing; go.onclick = () => { go.disabled = true; AP.now = p; askApps({ do: "open", app: p.on }); }; top.append(back, go);
    return box.replaceChildren(top, trouble, ...appReady(p) ? [] : [appsBox()], appPicture(p), el("h3", "", p.name), el("p", "", p.about), keyTable(p)), showLoading();
  }
  const grid = list => { const g = el("div", "apps"); g.append(...list.map(appTile)); return g; };
  box.replaceChildren(el("p", "", "Tools and games for the analyzer's own screen. They work on the real signals that it receives, with its knob and keys."), trouble, appsBox(), el("b", "lbl2", "Tools"), grid(PROGRAMS.filter(a => a.tool)), el("b", "lbl2", "Games"), grid(PROGRAMS.filter(a => !a.tool))); showLoading();
}
