// The Apps tab: a menu of the tools and games for the analyzer's own screen (applist.js). Tick the ones that you want, and EasyATE loads them
// (src/apps.rs). While someone uses one, it leaves the analyzer alone until they come back here.
// `want`: the ticked ones, `open`: the app whose page is shown, `now`: the one that's being used, `replace`: someone has agreed that what's
// there may go, `last`: what was loaded the last time, for after switching off, `was`: what the last look has found, `starts`: see `appsLost`
const AP = { job: {}, following: false, trouble: "", want: null, open: null, now: null, replace: false, last: null };
const appInside = p => !!AP.job.inside?.includes(p.id), chosenApps = () => PROGRAMS.filter(p => AP.want?.has(p.id));
try { AP.last = JSON.parse(localStorage.getItem("easyate_apps")); } catch (e) { /* there's none yet */ }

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
      AP.job = j; if (was.doing && !j.doing) appsDone(was.doing);
      if (j.away) { $("prot").className = "off"; $("prot").textContent = "Protection rests"; }   // the next trace sets it right
      if (was.doing !== j.doing || was.away !== j.away) renderApps(); else showLoading(); if (j.doing || j.away) await rest(j.doing ? 400 : 1500);
    } while (AP.job.doing || AP.job.away);
  } finally { AP.following = false; }
}
function appsDone(what) {
  const j = AP.job; if (j.trouble) AP.trouble = sentence(j.trouble);
  if (what !== "look" && !j.trouble) { AP.last = j.inside || []; localStorage.setItem("easyate_apps", JSON.stringify(AP.last)); AP.replace = false; log(AP.last.length ? "The apps are loaded." : "The apps are out of the analyzer."); if (AP.last.length) AP.want = new Set(AP.last); }
  const lost = what === "look" && AP.was?.some(id => !j.inside?.includes(id)); if (j.behind && (!AP.want || lost)) firstChoice(); if (j.behind) AP.was = j.inside;
  if (what === "look" && j.inside?.length) { AP.last = j.inside; localStorage.setItem("easyate_apps", JSON.stringify(AP.last)); }   // another page may have loaded them
}
// What's ticked at first: what's in there. After switching off, what was in there before. And if there's nothing to go by, all of them
function firstChoice() {
  const inside = AP.job.inside || [], known = (AP.last || []).filter(id => PROGRAMS.some(p => p.id === id));
  AP.want = new Set(inside.length ? inside : known.length ? known : PROGRAMS.map(p => p.id));
}
async function openApps() {
  AP.trouble = ""; AP.replace = false; renderApps(); try { AP.job = await api("/api/apps"); } catch (e) { return log(e.message, true); }
  if (!AP.want && AP.job.behind) firstChoice(); renderApps(); if (AP.job.doing || AP.job.away) return followApps();
  try { AP.job = await api("/api/apps", { do: "look" }); } catch (e) { return AP.job.behind ? null : log(e.message, true); } followApps();   // it may have been switched off since the last time
}

// The live picture tells how often the analyzer has started anew. After that, none of them is in there any more: look again, if this tab is open
function appsLost(starts) {
  const was = AP.starts; AP.starts = starts; if (was === undefined || was === starts) return;
  AP.job = { ...AP.job, behind: null, inside: null }; if (panelOpen("ap")) openApps();
}

// ---- how long it takes: measured with a BEIMING on the real analyzer, 1,200 bytes a second. What's written is read back, too
function loadSeconds(add) {
  const parts = AP.job.parts; if (!parts) return 0; const need = new Set(add.flatMap(p => [p.id, parts[p.id].needs || p.id]));
  const run = PROGRAMS.filter(appInside); if (need.size && !run.length) need.add("core"); for (const p of run) need.delete(parts[p.id].needs);
  if (add.length && AP.job.behind?.is !== "ours") need.add("guard");
  return ([...need].reduce((sum, id) => sum + 2 * parts[id].size, 0) + (need.has("guard") ? 16384 : 0)) / 1200;
}
const inWords = s => s < 90 ? Math.max(1, Math.round(s)) + " s" : Math.round(s / 60) + " min";

// ---- the pieces of the page
const appPicture = (p, small) => { const i = el("img", "shot"); i.src = `/apps/${p.id}${small ? "-small" : ""}.png`; i.alt = small ? "" : `${p.name} on the analyzer's screen`; return i; };
const appButton = (text, run, primary) => { const b = el("button", primary ? "primary" : "", text); b.onclick = run; return b; };
function showApp(p) { AP.open = p; renderApps(); $("appspane").scrollTop = 0; }
function appTick(p, text) {
  const l = el("label", "check"), t = el("input"); t.type = "checkbox"; t.checked = AP.want.has(p.id); t.disabled = !!AP.job.doing; t.onchange = () => { AP.want[t.checked ? "add" : "delete"](p.id); renderApps(); document.querySelector(`#apcard [data-app=${p.id}] input`)?.focus({ preventScroll: true }); };
  l.append(t); if (text) l.append(el("span", "", text)); else t.setAttribute("aria-label", p.name); l.dataset.app = p.id; return l;
}
function appRow(p) {
  const row = el("div", "app" + (AP.open === p ? " on" : "")), b = el("button"), text = el("span"); text.append(el("b", "", p.name), el("small", "", p.line)); b.append(appPicture(p, true), text); b.onclick = () => showApp(p);
  row.append(appTick(p), b); if (appInside(p)) { const i = el("i", "in", "loaded"); i.title = "It's in the analyzer"; b.append(i); } return row;
}
function appGroup(name, list) {
  const head = el("div", "grouphead"), set = (text, on) => { const b = el("button", "", text); b.disabled = !!AP.job.doing; b.title = `${on ? "Tick" : "Untick"} all ${name.toLowerCase()}`; b.onclick = () => { for (const p of list) AP.want[on ? "add" : "delete"](p.id); renderApps(); }; return b; };
  head.append(el("b", "", name), el("span", "", `${list.filter(p => AP.want.has(p.id)).length} of ${list.length}`), set("All", true), set("None", false)); return [head, ...list.map(appRow)];
}
function keyTable(p) { const t = el("table", "res"); t.append(...[...p.keys, ["6", "Back to the list"]].map(([k, what]) => { const tr = el("tr"); tr.append(el("td", "", /^\d/.test(k) ? "Softkey " + k : k), el("td", "", what)); return tr; })); return t; }
const listOf = lines => { const l = el("ol"); l.append(...lines.map(t => el("li", "", t))); return l; };
// how to get there at the analyzer. `chosen`: EasyATE has put the bar on it already
const appSteps = (p, chosen) => listOf(["Press USER on the analyzer.", "Press softkey 1, next to “Apps”.", ...!p ? ["Choose with the knob, and start with softkey 1."] : [chosen ? `${p.name} is chosen already. Press softkey 1 again to start.` : `Choose “${p.name}” with the knob, and start with softkey 1.`]]);
function showLoading() {
  const j = AP.job, bar = $("ap-bar"); if (!bar) return; bar.style.width = (j.size ? Math.min(100, 100 * j.done / j.size) : 0) + "%";
  $("ap-state").textContent = !j.size || j.left == null ? "" : `${Math.round(100 * j.done / j.size)}%, about ${inWords(j.left)} left`;
}
// What there is to know about the analyzer before anything's loaded
function appsState() {
  const j = AP.job, inside = PROGRAMS.filter(appInside), box = el("p", "hint");
  const gone = !j.doing && j.behind?.is === "ours" && !inside.length && AP.last?.length;
  box.textContent = !j.behind ? "EasyATE looks what's in the analyzer." : j.behind.is === "older" ? "An earlier version of the apps is in the analyzer. It closes by itself after two seconds if the live picture runs. The new one doesn't, so load it: it takes the old one's place." : gone ? "The analyzer was switched off, so the apps are gone: they live in memory that forgets. Those from the last time are ticked. Load them again."
    : inside.length ? `${inside.length === 1 ? "One of them is" : inside.length + " of them are"} in the analyzer. Its USER key opens them at any time, also without a PC.` : "None of them is in the analyzer yet. Tick the ones that you want.";
  return box;
}
// The bar at the bottom: what's ticked, how long it takes, and the button
function appsBar() {
  const j = AP.job, box = el("div", "loadbar"), row = el("div", "btns"), text = el("span"); if (!j.behind && !j.doing) { row.append(text, appButton("Look what's in the analyzer", () => askApps({ do: "look" }), true)); box.append(row); return box; }
  if (j.doing) {
    text.textContent = { look: "Looking what's in the analyzer…", load: "Loading…", remove: "Taking the apps out…" }[j.doing];
    if (j.doing === "load") { const m = el("div", "meter"), bar = el("div"), state = el("span"), stop = appButton("Stop", e => { e.target.disabled = true; api("/api/apps", { do: "stop" }).catch(x => log(x.message, true)); }); bar.id = "ap-bar"; state.id = "ap-state"; m.append(bar); box.append(m); row.append(text, state, stop); } else row.append(text);
    box.append(row); return box;
  }
  const want = chosenApps(), add = want.filter(p => !appInside(p)), out = PROGRAMS.filter(p => appInside(p) && !AP.want.has(p.id)), older = j.behind.is === "older";
  if (!want.length && (out.length || older)) { text.textContent = "Nothing is ticked."; row.append(text, appButton("Take them all out", () => { if (confirm("Take all apps out of the analyzer?")) askApps({ do: "remove" }); }, true)); box.append(row); return box; }
  const go = appButton(add.length ? `Load ${add.length}` + (out.length ? `, take out ${out.length}` : "") : out.length ? `Take out ${out.length}` : "Load", () => askApps({ do: "load", apps: want.map(p => p.id), replace: AP.replace }), true);
  text.textContent = !want.length ? "Nothing is ticked." : !add.length && !out.length ? "Everything that's ticked is loaded." : `${want.length} ticked` + (add.length ? `, about ${inWords(loadSeconds(add))}` : ""); go.disabled = !add.length && !out.length;
  if (j.behind.keys && add.length) {
    const l = el("label", "check"), tick = el("input"); tick.type = "checkbox"; tick.checked = AP.replace; tick.onchange = () => { AP.replace = tick.checked; go.disabled = !AP.replace; }; l.append(tick, el("span", "", "It may be replaced")); go.disabled = !AP.replace;
    box.append(el("p", "", "You've chosen something of your own for softkey 1 of USER. The apps need that one. EasyATE keeps a copy of that memory in its backups folder first."), l);
  }
  row.append(text, go); box.append(row); return box;
}
// One app: its picture, what it is, and how to use it
function appPage(p) {
  const top = el("div", "btns"), at = PROGRAMS.indexOf(p), go = appButton(p.tool ? "Use it on the analyzer" : "Play it on the analyzer", () => { go.disabled = true; AP.now = p; askApps({ do: "open", app: p.id }); }, true), all = appButton("← All apps", () => { AP.open = null; renderApps(); });
  all.className = "back"; top.append(all, appButton("‹", () => showApp(PROGRAMS.at(at - 1))), appButton("›", () => showApp(PROGRAMS[(at + 1) % PROGRAMS.length]))); top.children[1].title = "The one before"; top.children[2].title = "The next one"; go.disabled = !appInside(p) || !!AP.job.doing;
  const run = el("div", "btns"); run.append(go, appTick(p, appInside(p) ? "Keep it loaded" : "Load this one"));
  return [top, el("h3", "", p.name), appPicture(p), el("p", "", p.about), run, ...appInside(p) || AP.job.doing ? [] : [el("p", "hint", "Tick it and load it first, with the button at the bottom.")], el("b", "lbl2", "How to use it"), listOf(p.how), el("b", "lbl2", "Keys"), keyTable(p), ...p.tip ? [el("p", "hint", p.tip)] : [], el("b", "lbl2", "Without this page"), appSteps(p), el("p", "hint", "While the live picture runs, that needs Turbo. Otherwise, click Pause first.")];
}
function renderApps() {
  if (!panelOpen("ap")) return; const box = $("apcard"), j = AP.job, trouble = el("div", "box warn", AP.trouble.replace(/\w$/, "$&.")); trouble.hidden = !AP.trouble;
  if (/backup of the calibration/.test(AP.trouble)) { const row = el("div", "btns"); row.append(appButton("Open backups", openBackups)); trouble.append(row); }
  if (j.away) {
    const now = el("div", "box see"), row = el("div", "btns"), back = appButton(j.there ? "Close it, back to the live picture" : "Done, back to the live picture", () => { back.disabled = true; back.textContent = "One moment…"; askApps({ do: "back" }); }, true), p = j.there ? null : AP.now;
    if (j.there) now.append(el("b", "", "An app is open on the analyzer"), el("p", "", "The live picture comes back by itself when you leave it there: softkey 6, “Quit”, in the list. Or close it from here.")); else now.append(el("b", "", p ? p.name : "The analyzer is yours"), appSteps(p, true)); row.append(back);
    return box.replaceChildren(trouble, now, row, ...p ? [appPicture(p), el("b", "lbl2", "How to use it"), listOf(p.how), el("b", "lbl2", "Keys"), keyTable(p)] : [], el("p", "hint", "Meanwhile, EasyATE keeps quiet, because an app ends as soon as anything comes over the cable. So the input protection rests, too. If the screen ever stands still, press PRESET. If its grid or trace is missing then: USER, and PRESET once more."));
  }
  // Someone may have opened an app by hand before this tab was ever open. Then the live picture has found out what's in there, and nothing's ticked yet
  if (!AP.want && j.behind) firstChoice();
  if (!AP.want) return box.replaceChildren(trouble, appsState(), appsBar());
  const list = el("div", "applist"), page = el("div", "apppage"), two = el("div", "two-apps" + (AP.open ? " one" : "")), scroll = $("appspane").scrollTop;
  list.append(el("p", "", "Tools and games for the analyzer's own screen. They work on the real signals that it receives, with its knob and keys."), appsState(), ...appGroup("Tools", PROGRAMS.filter(a => a.tool)), ...appGroup("Games", PROGRAMS.filter(a => !a.tool)));
  page.append(...appPage(AP.open || PROGRAMS[0])); two.append(list, page); box.replaceChildren(trouble, two, appsBar()); showLoading(); $("appspane").scrollTop = scroll;
}
