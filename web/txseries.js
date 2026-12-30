// A series in the side panel: a LoRa node on USB that sends by itself, what someone with another radio has to do for it, and what it has
// brought. See series.js for what that means, and src/transmitter/series.rs. The PDF of a report is made from here, too.
const TS = { ports: null, node: null, seen: "", listed: false, began: null }, WHOLE = { power: [], band: [], steady: true };

// ---------- a node on USB ----------
// Look for ports that a node could be on. It takes the one of the last time, or the only one, and asks what's there
async function findNodes() {
  const F = TC.form; TS.ports = TS.node = null; showNode(); try { TS.ports = (await api("/api/nodes")).list; } catch (e) { TS.ports = []; log(e.message, true); }
  if (!TS.ports.some(p => p.port === F.port)) F.port = TS.ports.length === 1 ? TS.ports[0].port : ""; await lookAtNode();
}
async function lookAtNode() {
  const port = TC.form.port; TS.node = null; showNode(); if (!port) return; let node; try { node = { ...await api("/api/nodes", { port }), port }; } catch (e) { node = { port, trouble: sentence(e.message) }; }
  if (TC.form.port === port) { TS.node = node; showNode(); }
}
const nodeText = ({ maker, version, most, own }) => `MeshCore ${version} on ${maker}: ${fmtF(own.khz * 1e3)}, ${fmtF(own.width)}, SF${own.sf}, power ${minus(own.power)} of ${minus(most)}.`;
// what's missing before it can be used, or nothing
const nodeMissing = () => !TS.ports ? "Looking for the node…" : !TS.ports.length ? "Plug the node into USB, then look again." : !TC.form.port ? "Choose the port that the node is on." : !TS.node ? "Asking the node what it is…" : TS.node.trouble ? "The node has to answer first." : "";
// only this part of the form, as someone may be typing in another one
function showNode() {
  const box = $("tc-nodebox"); if (!box) return; const F = TC.form, { ports, node } = TS;
  const parts = htmlOf(`<div class="row"><label for="tc-port">On USB</label><div class="two"><select id="tc-port"></select><button id="tc-look">Look again</button></div></div><p class="hint"></p><div class="row" hidden><label for="tc-upto">Settings</label><div class="two"><span>up to</span><input id="tc-upto" autocomplete="off" title="No more than this power setting. Behind the chip, there can be an amplifier that breaks with all that the firmware allows"><span></span></div></div><p class="hint" id="tc-limit"></p><div class="row"><label for="tc-what">Measure</label><select id="tc-what"><option value="">everything, about 3 minutes</option><option value="1">only the check, 1 minute</option></select></div>`);
  const port = parts.querySelector("#tc-port"), what = parts.querySelector("#tc-what"), say = parts.querySelector(".hint"); port.append(...ports?.length ? [...F.port ? [] : [new Option("Choose", "")], ...ports.map(p => new Option(p.what, p.port))] : [new Option(ports ? "none found" : "…", "")]); port.value = F.port ?? ""; port.disabled = !ports?.length;
  port.onchange = () => { F.port = port.value; F.upto = ""; lookAtNode(); }; parts.querySelector("#tc-look").onclick = findNodes; what.value = F.only ? "1" : ""; what.title = "Everything: also every power setting, other frequencies, and a minute without a break"; what.onchange = () => { F.only = !!what.value; planForm(); };
  say.textContent = node?.trouble || (node ? `${nodeText(node)}${node.fixed ? " It passes on what others send, so its frequency stays as it is." : ""} It gets that back at the end.` : "For MeshCore nodes with the USB companion firmware. EasyATE lets it send packets without content, which nobody passes on."); if (node?.trouble) say.classList.add("bad");
  const limit = parts.querySelector("#tc-upto"); limit.oninput = () => { F.upto = limit.value.trim(); keepForm(); showLimit(); }; limit.onblur = showLimit; box.replaceChildren(...parts.childNodes); planForm();
}
// The highest power setting that it may have here. Behind the chip of a 2 W module, there's an amplifier that breaks with too much
function upTo() { const { most } = TS.node, n = parseInt(String(TC.form.upto ?? "").replace("−", "-"), 10); return clamp(Number.isNaN(n) ? isStrong() ? 8 : most : n, -9, most); }
const isStrong = () => readPower(TC.form.power) > 31.5;
// (not what someone is typing in there)
function showLimit() {
  const field = $("tc-upto"), { node } = TS; if (!field) return; field.closest(".row").hidden = !node?.own; const say = $("tc-limit"); say.textContent = ""; if (!node?.own) return;
  const n = upTo(), was = node.own.power; if (!field.matches(":focus")) field.value = minus(n); field.nextSibling.textContent = `of ${minus(node.most)}`;
  say.textContent = [isStrong() ? `${n > 9 ? "Careful: " : ""}2 W modules often break with more than 8 or 9, for example an E22-900M33S. Look up what yours can take.` : "", was > n ? `It's set to ${minus(was)} now, and it gets that back at the end. If that's too much for its module, turn it down in its app first.` : ""].filter(Boolean).join(" "); say.classList.toggle("bad", isStrong() && n > 9);
}
// where the node of an earlier check is now
async function portOfNode() { const { list } = await api("/api/nodes"); return (list.find(p => p.port === TC.form.port) ?? (list.length === 1 ? list[0] : null))?.port; }

// ---------- while it runs ----------
const beganWith = name => { TS.began = { name, last: TC.last, parts: partsIn(TC.last) }; TS.listed = false; TS.seen = ""; }, partsIn = name => Object.keys(TC.list.find(v => v.name === name)?.series ?? {}).length;
async function startSeries(v, series) {
  try { const port = v.notes.node ? await portOfNode() : null; if (v.notes.node && !port) return log("Plug the node into USB first.", true); beganWith(v.name); await startCheck({ do: "series", name: v.name, series, ...port ? { port, up_to: v.notes.set } : {} }); } catch (e) { log(e.message, true); }
}
// what to do for the next point
function sayOf(j) {
  const s = j.seen; if (j.note !== "set" || !s) return SAY[j.note] ?? SAY[""];
  return [s.part === "band" ? `Set it to ${fmtF(s.set)}` : `Set its power to “${s.set}”`, s.packets ? "Click the button when that's done." : "Then send again, and don't talk. You'll read here when you can let go."];
}
// the curve grows while it's measured
async function showSeen(j) {
  const box = $("tc-seen"), s = j.seen; if (!box) return; $("tc-set").hidden = !(j.note === "set" && s?.packets); const key = s ? `${s.part} ${s.points?.length}` : ""; if (key === TS.seen) return; TS.seen = key;
  if (s && !TS.listed) { TS.listed = true; try { await listTx(); } catch (e) { /* then without the curve */ } }
  const v = TC.list.find(v => v.name === (TS.began?.name || TC.last)); if (!v || !(s?.points?.length > 1)) return box.replaceChildren();
  const c = curveOf[s.part]({ ...v, series: { [s.part]: { ...s, f: v.result.f } } }); if (s.part === "power") Object.assign(c, { enough: c.points.at(-1), own: null }); // nobody knows that before the end
  box.replaceChildren(el("b", "lbl2", SERIES.find(p => p[0] === s.part)[1] + (s.part === "steady" ? "" : `: ${s.n} of ${s.of}`)), partChart(s.part, c, { title: "", wide: 250, high: 110, hover: false }));
}
// Whether something was kept, even though it didn't get to its end
const keptSome = () => TC.last && TS.began && (TC.last !== TS.began.last || partsIn(TC.last) !== TS.began.parts);

// ---------- what it has brought ----------
function seriesParts(v) {
  return SERIES.flatMap(([part, name]) => { const c = curveOf[part](v), why = whyEmpty(v, part); return c || why ? [el("b", "lbl2", name), el("p", "hint", c ? saidOf[part](c) : why), ...c ? [partChart(part, c, { title: "", wide: 250, high: part === "power" ? 124 : 92 })] : []] : []; });
}
const inMHz = text => parseNum(/[a-z]$/i.test(text.trim()) ? text : text + "M", "freq");
function moreBox(v) {
  const node = !!v.notes.node, box = htmlOf(`<div class="box do"><b class="lbl">Measure more</b><div class="row"><label for="tc-more">What</label><select id="tc-more"></select></div><div class="row" id="tc-sets"><label for="tc-names"></label><input id="tc-names" autocomplete="off" spellcheck="false"></div><p class="hint"></p><div class="btns"><button>Start</button></div></div>`).firstChild, what = box.querySelector("select"), names = box.querySelector("input"), say = box.querySelector(".hint");
  what.append(...node ? [new Option("everything, about 2 minutes", "")] : [], new Option(node ? "every power setting" : "its power settings", "power"), new Option("other frequencies", "band"), new Option("a minute without a break", "steady"));
  const ABOUT = { power: ["Settings", "low, mid, high", "All that it can be set to, with commas. One after the other, you set it and send."], band: ["At MHz", "144.1, 146, 147.9", "One after the other, you set it and send."], steady: ["", "", "Does it get weaker when it gets warm? Hold the key for a minute without talking, or let it send one long message after the other."] };
  const show = () => { const [label, like, about] = ABOUT[what.value] ?? []; box.querySelector("#tc-sets").hidden = node || !label; names.previousSibling.textContent = label ?? ""; names.placeholder = like ?? ""; names.value = ""; say.textContent = node ? "The node does it by itself." : about; }; what.onchange = show; show();
  box.querySelector("button").onclick = () => {
    const list = names.value.split(/[,;]/).map(t => t.trim()).filter(Boolean), ask = { "": WHOLE, power: { power: list }, band: { band: list.map(inMHz) }, steady: { steady: true } }[what.value], bad = what.value === "band" && list.find((t, i) => !(ask.band[i] > 0));
    if (!node && what.value !== "steady" && !list.length) return names.focus(); if (bad) return log(`Can't read “${bad}”. Try 146.52.`, true); startSeries(v, ask);
  }; names.onkeydown = e => { if (e.key === "Enter") box.querySelector("button").click(); }; return box;
}

// ---------- the report as a PDF ----------
// The report's own page makes it, in a frame that nobody sees
async function pdfFrom(address) {
  const frame = el("iframe", "unseen"); frame.src = address; frame.tabIndex = -1; frame.setAttribute("aria-hidden", "true");
  try { await new Promise(done => { frame.onload = done; document.body.append(frame); }); return await frame.contentWindow.makePdf(); } finally { frame.remove(); }
}
const base64Of = blob => new Promise(done => { const r = new FileReader(); r.onload = () => done(r.result.split(",")[1]); r.readAsDataURL(blob); });
// EasyATE keeps it next to the file that it's about, for example in "transmitters". `asks`: what the report's address calls that file
async function keepPdf(where, asks, name) { const data = await base64Of(await pdfFrom(`/report?${asks}=${encodeURIComponent(name)}`)); return (await api("/api/" + where, { do: "pdf", name, data })).pdf; }
const fetchFile = (folder, name) => { const a = el("a"); a.href = `/${folder}/${encodeURIComponent(name)}`; a.download = name; a.click(); };
async function savePdf(name) { const pdf = await keepPdf("transmitters", "name", name), one = TC.list.find(v => v.name === name); if (one) one.pdf = true; return pdf; }
const hasPdf = name => !!TC.list.find(v => v.name === name)?.pdf;
async function getPdf(v) { try { fetchFile("transmitters", await savePdf(v.name)); renderTx(); } catch (e) { log(e.message, true); } }
// after a change that makes the one from before wrong
const renewPdf = (name, had) => { if (had) savePdf(name).then(renderTx, e => log(e.message, true)); };
