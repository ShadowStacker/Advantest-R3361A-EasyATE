// Sheets of paper for the report. Blocks go onto them one after the other, and none is ever cut. A block is {make(more), grow}: `make`
// draws it `more` px higher than it has to be, up to `grow`. So what would stay empty at the end of a sheet goes to its charts.
const LETTER = /-(US|CA|MX|PH|CL|CO|VE|GT|CR|PA)\b/i.test(navigator.language), PAPER = LETTER ? [816, 1056] : [794, 1123], INSIDE = 704, SIDE = (PAPER[0] - INSIDE) / 2;
// from the top to the footer, without and with a line that repeats the title
const ROOM = PAPER[1] - 40 - 46, RUN = 32;
document.head.append(el("style", "", `@page { size: ${PAPER[0] / 96}in ${PAPER[1] / 96}in; margin: 0; } .sheet { width: ${PAPER[0]}px; height: ${PAPER[1]}px; padding-left: ${SIDE}px; padding-right: ${SIDE}px; } .foot { left: ${SIDE}px; right: ${SIDE}px; } #probe { height: auto; }`));
const block = (make, grow = 0) => ({ make, grow });
const section = (title, ...parts) => { const s = el("section"); if (title) s.append(el("h2", "", title)); s.append(...parts); return s; };
const paragraph = (cls, ...parts) => { const p = el("p", cls); p.append(...parts); return p; };
const tableOf = (cls, head, rows) => { const t = el("table", cls), line = (tag, cells) => { const tr = el("tr"); tr.append(...cells.map(c => { if (c instanceof Node) return c; return el(tag, "", c); })); return tr; }; if (head) t.append(line("th", head)); t.append(...rows.map(r => line("td", r))); return t; };
// which block goes onto which sheet: [{blocks, free}]
function spread(blocks) {
  const all = [{ blocks: [], free: ROOM }];
  for (const b of blocks) { if (b.high > all.at(-1).free && all.at(-1).blocks.length) all.push({ blocks: [], free: ROOM - RUN }); all.at(-1).blocks.push(b); all.at(-1).free -= b.high; } return all;
}
// `blocksFor(scale, loose)`: the blocks with charts of that size. It takes the one with the fewest sheets, and of these the one that fills them
// best. `loose`: things that belong together may come one after the other, on two sheets, if that fills them much better
// `most`: nothing is drawn if it takes more sheets than that
function layOut(blocksFor, { title, day, most = Infinity }) {
  const pages = document.getElementById("pages"), probe = el("div", "sheet"); probe.id = "probe"; pages.replaceChildren(probe); let best = null, waste = 0;
  // what stays empty before the last sheet, even with the largest charts
  const empty = sheets => sheets.slice(0, -1).reduce((n, { blocks, free }) => n + Math.max(0, free - blocks.reduce((a, b) => a + b.grow, 0)), 0);
  for (const loose of blocksFor.length > 1 ? [false, true] : [false]) for (const scale of [1.4, 1.2, 1, .87, .75, .65]) {
    const blocks = blocksFor(scale, loose); probe.replaceChildren(...blocks.map(b => b.make(0))); [...probe.children].forEach((e, i) => blocks[i].high = e.getBoundingClientRect().height);
    const sheets = spread(blocks), lost = empty(sheets); if (!best || sheets.length < best.length || sheets.length === best.length && lost < waste - (loose ? 120 : 20)) [best, waste] = [sheets, lost];
  }
  probe.remove(); if (best.length > most) return null;
  best.forEach(({ blocks, free }, i) => {
    // (a sheet with little on it at the end isn't filled with large charts)
    const sheet = el("div", "sheet"), last = i === best.length - 1, sum = blocks.reduce((a, b) => a + b.grow, 0), use = last && i && free > .6 * ROOM ? Math.min(free, .5 * sum) : free, foot = el("div", "foot"), run = el("div", "run"); let left = free;
    const made = blocks.map(b => { const more = sum ? Math.min(b.grow, Math.floor(use * b.grow / sum)) : 0; left -= more; return b.make(more); });
    if (!last && left < 170) sheet.className += " full"; run.append(el("span", "", title), el("span", "", day)); foot.append(el("span", "", "Measured with EasyATE. This isn't a certified test."), el("span", "", `Page ${i + 1} of ${best.length}`));
    // the last block's distance to the next one isn't needed at the end
    sheet.append(...i ? [run] : [], ...made, foot); if (!last) made.at(-1).style.paddingBottom = 0; pages.append(sheet);
  }); return [...pages.children];
}
