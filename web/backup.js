// Copies of the analyzer's memory chips: the EEPROM with the factory's calibration, and the EPROMs with the firmware.
// The program makes them, see src/backup.rs. It goes on when this page is closed.
const BK = { job: {}, following: false, trouble: {} };   // `trouble`: why one didn't start
const CHIPS = { eeprom: "calibration", firmware: "firmware" };
const kilobytes = n => Math.round(n / 1024);

async function startBackup(chips) {
  BK.trouble = {};
  try { await api("/api/backup", { do: "start", chips }); BK.job = { ...BK.job, running: true, chips, done: 0, size: null, left: null, stopped: false, trouble: null }; } catch (e) { BK.trouble = { [chips]: e.message }; log(e.message, true); }
  showBackups(); followBackup();
}
const stopBackup = () => api("/api/backup", { do: "stop" }).catch(e => log(e.message, true));
async function followBackup() {
  if (BK.following) return; BK.following = true;
  try {
    do {
      const was = BK.job; let j; try { j = await api("/api/backup"); } catch (e) { await rest(2000); continue; }
      if (BK.job !== was) continue;   // one was started meanwhile, and that answer is from before
      BK.job = j; if (was.running && !j.running) log(j.trouble ? sentence(j.trouble) : `The ${CHIPS[j.chips]} is saved: ${j.report.file}`, !!j.trouble && !j.stopped);
      showBackups(); if (j.running) await rest(500);
    } while (BK.job.running);
  } finally { BK.following = false; }
}
function showBackups() {
  const j = BK.job; $("bkwhere").textContent = j.folder ?? ""; showFlags();
  for (const chips in CHIPS) {
    const box = $("bk-" + chips), b = box.querySelector("button"), now = j.running && j.chips === chips, [last, before] = j.list?.[chips] ?? [], refused = BK.trouble[chips], trouble = refused ?? (j.chips === chips && j.trouble ? sentence(j.trouble) + "." : "");
    b.textContent = now ? "Stop" : "Back up"; b.disabled = !!j.running && (!now || j.stopped); b.classList.toggle("primary", !j.running && !last);
    box.querySelector(".meter").hidden = !now; box.querySelector(".meter div").style.width = (j.size ? 100 * j.done / j.size : 0) + "%";
    box.querySelector(".state").textContent = !now ? trouble : !j.done ? "Starting…" : j.size == null ? `Finding out how large it is… ${kilobytes(j.done)} KB so far`
      : `${kilobytes(j.done)} of ${kilobytes(j.size)} KB` + (j.left == null ? "" : j.left < 90 ? `, about ${Math.max(1, Math.round(j.left))} s left` : `, about ${Math.round(j.left / 60)} min left`);
    box.querySelector(".state").classList.toggle("bad", !now && (!!refused || !!trouble && !j.stopped));
    const line = box.querySelector(".last"); if (line.dataset.file !== (last?.file ?? "")) { line.dataset.file = last?.file ?? ""; line.replaceChildren(...lastBackup(chips, last, before)); }   // not while someone clicks a link
  }
}
function lastBackup(chips, last, before) {
  if (!last) return ["No backup yet."];
  const [, y, m, d, h, min] = last.time.match(/^(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)/) ?? [], changed = !!before && before.sha256 !== last.sha256, fine = !changed && (chips === "firmware" || last.checksum_ok);
  const link = (name, text, tip) => { const a = el("a", "", text); a.href = "/backups/" + name; a.download = name; a.title = tip; return a; };
  const badge = el("span", "badge " + (fine ? "pass" : "fail"), fine ? "OK" : "CHECK");
  if (changed) badge.title = chips === "firmware" ? "Firmware doesn't change by itself. Make another backup: if that's different again, a chip may be failing." : "Something has written to this chip since then. The two reports may tell what it was.";
  return [badge, ` ${y ? `${new Date(y, m - 1, d).toLocaleDateString("en-US", { dateStyle: "medium" })}, ${h}:${min}` : last.time}, `,
    chips === "firmware" ? last.version ? "version " + last.version : "unknown version" : last.checksum_ok ? "its checksum is right" : "its checksum is wrong", !before ? "" : changed ? ", but it's not the same as the backup before" : ", same as the backup before", " · ",
    link(last.file, "Save a copy", "For example on a USB stick"), " · ", link(last.file.replace(/\.bin$/, ".json"), "Report", "What's in it, and its SHA-256")];
}
function openBackups() { if (!$("bkdlg").open) $("bkdlg").showModal(); showBackups(); followBackup(); }
for (const chips in CHIPS) $("bk-" + chips).querySelector("button").onclick = e => { if (e.target.textContent === "Stop") { e.target.disabled = true; stopBackup(); } else startBackup(chips); };
