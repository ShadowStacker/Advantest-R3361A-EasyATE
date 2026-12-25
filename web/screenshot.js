// The analyzer's own screen as a picture, see src/screenshot.rs. It takes its time to send that, and here the picture grows meanwhile.
const SHOT = { lines: localStorage.getItem("easyate_shotlines") === "1", n: 0 };   // as lines, or every dot. `n` keeps the browser from showing an old one
const shotUrl = () => `/screenshot.svg?look=${$("shotlook").value}&n=${++SHOT.n}`;

// `win`: the window it was asked for in, when the front panel has one of its own
function openShot(win) {
  const dlg = $("shotdlg"); if (dlg.open) return;
  if (dlg.ownerDocument !== win.document) win.document.body.append(dlg);
  dlg.showModal();
}
async function takeShot(lines = SHOT.lines, win = window) {
  if (CK.job.state === "running" && CK.job.what === "screen") { openShot(win); return renderShot(); }   // one is on its way
  if (atWork()) return;
  openShot(win); await startCheck({ do: "screen", lines });
}
const another = lines => { SHOT.lines = lines; localStorage.setItem("easyate_shotlines", lines ? "1" : ""); takeShot(lines); };
function renderShot() {
  if (!$("shotdlg").open) return;
  const runs = CK.job.state === "running", trouble = !runs && CK.about === "screen" && CK.trouble;
  for (const id of ["shotdots", "shotdraw", "shotsvg", "shotpng"]) $(id).disabled = runs;
  $("shotimg").src = shotUrl(); $("shotmsg").classList.toggle("bad", !!trouble);
  $("shotmsg").textContent = trouble ? trouble.replace(/\w$/, "$&.") : "The names of the softkeys at the right edge are missing: the analyzer doesn't send those.";
  if (runs) showShot();
}
// while it comes
function showShot() {
  if (!$("shotdlg").open || CK.job.what !== "screen") return;
  if ($("shotimg").complete) $("shotimg").src = shotUrl();
  $("shotmsg").textContent = "The analyzer is sending its screen. It doesn't measure meanwhile." + (CK.job.left == null ? "" : ` About ${Math.max(1, CK.job.left)} s left.`);
}
function saveShot() {
  const img = new Image();
  img.onload = () => {
    const c = document.createElement("canvas"); c.width = 2 * img.width; c.height = 2 * img.height;   // 2 × 3 pixels for every dot of the screen
    c.getContext("2d").drawImage(img, 0, 0, c.width, c.height); c.toBlob(b => download(b, "png"));
  };
  img.src = shotUrl();
}
$("shotlook").value = localStorage.getItem("easyate_shotlook") ?? "screen";
$("shotlook").onchange = () => { localStorage.setItem("easyate_shotlook", $("shotlook").value); renderShot(); };
$("shotdlg").addEventListener("close", () => { if ($("shotdlg").ownerDocument !== document) document.body.append($("shotdlg")); });
$("shotbtn").onclick = () => takeShot(); $("shotdots").onclick = () => another(false); $("shotdraw").onclick = () => another(true);
$("shotpng").onclick = saveShot; $("shotsvg").onclick = async () => download(await (await fetch(shotUrl())).blob(), "svg");
