// Makes a PDF of the report's sheets without any other software: everything that's laid out on them is painted once more, as text and lines
// and not as a picture. Its font is Helvetica, which every PDF reader brings along, and which the sheets use, too, or one of the same widths.
// It knows what the report needs: text, links, plain backgrounds and borders, and the SVG shapes of charts.js.

// how wide the characters 32 to 126 are, in thousandths of the size, normal and bold
const WIDTHS = ["278 278 355 556 556 889 667 191 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 278 278 584 584 584 556 1015 667 667 722 722 667 611 778 722 278 500 667 556 833 722 778 667 778 722 667 611 722 667 944 667 667 611 278 278 278 469 556 333 556 556 500 556 556 278 556 556 222 222 500 222 833 556 556 556 556 333 500 278 556 500 722 500 500 500 334 260 334 584",
  "278 333 474 556 556 889 722 238 333 333 389 584 278 333 278 278 556 556 556 556 556 556 556 556 556 556 333 333 584 584 584 611 975 722 722 722 722 667 611 778 722 278 556 722 611 833 722 778 667 778 722 667 611 722 667 944 667 667 611 333 278 333 584 556 333 556 611 556 611 556 333 611 611 278 278 556 278 889 611 611 611 611 389 556 333 611 556 778 556 556 500 389 280 389 584"].map(l => l.split(" ").map(Number));
// characters whose code isn't the same as in Unicode, and the widths of some more. The first three aren't in the usual table of PDF, so it's told about them
const GLYPHS = { "−": 0x81, "≤": 0x8d, "≥": 0x8f, "€": 0x80, "…": 0x85, "‘": 0x91, "’": 0x92, "“": 0x93, "”": 0x94, "•": 0x95, "–": 0x96, "—": 0x97, "™": 0x99 }, MORE = { "−": 584, "≤": 549, "≥": 549, "±": 584, "×": 584, "…": 1000, "·": 278, "°": 400, "µ": 556, "’": 222, "‘": 222, "“": 333, "”": 333, "—": 1000 };
const codeOf = c => { const u = c.codePointAt(0); return u >= 32 && u < 127 || u >= 160 && u < 256 ? u : GLYPHS[c]; }, thousandths = (text, bold) => [...text].reduce((n, c) => n + (WIDTHS[+bold][c.charCodeAt(0) - 32] ?? MORE[c] ?? 556), 0);
const pdfText = text => "(" + [...text].map(c => { const u = codeOf(c); return u > 126 ? "\\" + u.toString(8).padStart(3, "0") : c.replace(/[\\()]/, "\\$&"); }).join("") + ")";
const bytesOf = text => Uint8Array.from(text, c => c.charCodeAt(0));

// One sheet as {ops, links, images}. Everything on the page is in px from the top, and in a PDF it's in points from the bottom
function paintSheet(sheet) {
  const frame = sheet.getBoundingClientRect(), high = frame.height * .75, ops = [], links = [], images = [], n = v => String(+v.toFixed(2)), X = x => n((x - frame.left) * .75), Y = y => n(high - (y - frame.top) * .75), pen = document.createElement("canvas").getContext("2d");
  // nothing if it can't be seen
  const color = css => { const m = css.match(/rgba?\(([\d.]+),? ([\d.]+),? ([\d.]+)(?:,? ?\/? ?([\d.]+))?\)/); return m && m[4] !== "0" ? m.slice(1, 4).map(c => n((255 - (255 - c) * (m[4] ?? 1)) / 255)).join(" ") : null; };
  const fill = (css, x, y, w, h) => { const c = color(css); if (c && w > 0 && h > 0) ops.push(`${c} rg ${X(x)} ${Y(y + h)} ${n(w * .75)} ${n(h * .75)} re f`); };
  // one line of text. `left`, `wide` and `base` as the browser has laid it out, `halo`: how wide a white line around it is
  const write = (text, s, size, left, wide, base, halo = 0) => {
    const bold = +s.fontWeight >= 600, c = color(s.fill && halo !== null ? s.fill : s.color); if (!c || !text.trim()) return;
    if ([...text].some(ch => !codeOf(ch))) return images.push(drawText(text, s, c, left, wide, base, size));
    const own = thousandths(text, bold) * size / 1000, stretch = own ? 100 * wide / own : 100, place = `/F${bold ? 2 : 1} ${n(size * .75)} Tf ${Math.abs(stretch - 100) < .4 ? 100 : n(stretch)} Tz 1 0 0 1 ${X(left)} ${Y(base)} Tm`;
    if (halo) ops.push(`BT 1 Tr 1 1 1 RG 1 j ${n(halo * .75)} w ${place} ${pdfText(text)} Tj ET`); ops.push(`BT 0 Tr ${c} rg ${place} ${pdfText(text)} Tj ET`);
  };
  // letters that the font doesn't have, for example in the name of a radio, as a picture
  const drawText = (text, s, c, left, wide, base, size) => {
    const k = 4, canvas = document.createElement("canvas"), g = canvas.getContext("2d"); canvas.width = Math.ceil(wide * k) || 1; canvas.height = Math.ceil(size * 1.5 * k); g.fillStyle = "#fff"; g.fillRect(0, 0, canvas.width, canvas.height);
    g.fillStyle = `rgb(${c.split(" ").map(v => Math.round(v * 255)).join()})`; g.font = `${s.fontWeight} ${size * k}px ${s.fontFamily}`; g.fillText(text, 0, size * 1.1 * k); const id = "I" + images.length;
    ops.push(`q ${n(wide * .75)} 0 0 ${n(size * 1.125)} ${X(left)} ${Y(base + size * .4)} cm /${id} Do Q`); return { id, wide: canvas.width, high: canvas.height, data: atob(canvas.toDataURL("image/jpeg", .92).split(",")[1]) };
  };
  function words(node, s) {
    const size = parseFloat(s.fontSize); pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`; const m = pen.measureText("x"), rise = m.fontBoundingBoxAscent / (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent) || .8, range = document.createRange(); let run = null;
    const end = () => { if (run) write(run.text, s, size, run.left, run.right - run.left, run.top + rise * run.high, null); run = null; };
    const add = (from, to, gap) => {
      range.setStart(node, from); range.setEnd(node, to); const all = range.getClientRects(); if (all.length > 1 && to - from > 1) { for (let i = from; i < to; i++) add(i, i + 1, i === from && gap); return; }   // a long word on two lines
      const [r] = all; if (!r?.width) return; if (run && Math.abs(run.top - r.top) < 2) { run.text += (gap ? " " : "") + node.data.slice(from, to); run.right = r.right; } else { end(); run = { text: node.data.slice(from, to), left: r.left, right: r.right, top: r.top, high: r.height }; }
    };
    for (const w of node.data.matchAll(/\S+/g)) add(w.index, w.index + w[0].length, true); end();
  }
  function shapes(svg) {
    const at = svg.getScreenCTM(), k = at.a * .75, x = v => n((v * at.a + at.e - frame.left) * .75), y = v => n(high - (v * at.d + at.f - frame.top) * .75), num = (e, name) => +(e.getAttribute(name) ?? 0);
    const curve = (...p) => p.map((v, i) => i % 2 ? y(v) : x(v)).join(" ") + " c", round = (cx, cy, r) => { const q = .5523 * r; return [`${x(cx + r)} ${y(cy)} m`, curve(cx + r, cy + q, cx + q, cy + r, cx, cy + r), curve(cx - q, cy + r, cx - r, cy + q, cx - r, cy), curve(cx - r, cy - q, cx - q, cy - r, cx, cy - r), curve(cx + q, cy - r, cx + r, cy - q, cx + r, cy), "h"].join(" "); };
    // only M, L, H, V, C and Z, and all of them in absolute numbers
    const path = d => { let px = 0, py = 0; return [...d.matchAll(/([MLHVCZ])([^MLHVCZ]*)/g)].map(([, c, more]) => { const v = more.trim().split(/[\s,]+/).filter(Boolean).map(Number); if (c === "Z") return "h"; if (c === "C") { [px, py] = v.slice(4); return curve(...v); } if (c !== "V") px = v[0]; if (c !== "H") py = v.at(-1); return `${x(px)} ${y(py)} ${c === "M" ? "m" : "l"}`; }).join(" "); };
    const draw = e => {
      if (e.tagName === "g") return e.classList.contains("readout") || [...e.children].forEach(draw); const s = getComputedStyle(e); if (s.visibility === "hidden") return;
      if (e.tagName === "text") { const wide = e.getComputedTextLength(), left = num(e, "x") - ({ middle: .5, end: 1 }[s.textAnchor] ?? 0) * wide; return write(e.textContent, s, parseFloat(s.fontSize) * at.a, left * at.a + at.e, wide * at.a, num(e, "y") * at.d + at.f, /stroke/.test(s.paintOrder) && s.stroke !== "none" ? parseFloat(s.strokeWidth) * at.a : 0); }
      const [cx, cy, w, h] = ["x", "y", "width", "height"].map(a => num(e, a)), r = Math.min(num(e, "rx"), w / 2, h / 2), q = .4477 * r;
      const d = { line: () => `${x(num(e, "x1"))} ${y(num(e, "y1"))} m ${x(num(e, "x2"))} ${y(num(e, "y2"))} l`, circle: () => round(num(e, "cx"), num(e, "cy"), num(e, "r")), path: () => path(e.getAttribute("d")),
        rect: () => !r ? `${x(cx)} ${y(cy + h)} ${n(w * k)} ${n(h * k)} re` : path(`M${cx + r} ${cy}H${cx + w - r}C${cx + w - q} ${cy} ${cx + w} ${cy + q} ${cx + w} ${cy + r}V${cy + h - r}C${cx + w} ${cy + h - q} ${cx + w - q} ${cy + h} ${cx + w - r} ${cy + h}H${cx + r}C${cx + q} ${cy + h} ${cx} ${cy + h - q} ${cx} ${cy + h - r}V${cy + r}C${cx} ${cy + q} ${cx + q} ${cy} ${cx + r} ${cy}Z`) }[e.tagName]?.(); if (!d) return;
      const inside = e.tagName === "line" ? null : color(s.fill), edge = color(s.stroke), dash = s.strokeDasharray === "none" ? "" : s.strokeDasharray.replace(/px|,/g, "").trim().split(/\s+/).map(v => n(v * k)).join(" ");
      if (inside || edge) ops.push([inside && inside + " rg", edge && `${edge} RG ${n(parseFloat(s.strokeWidth) * k)} w ${s.strokeLinejoin === "round" ? 1 : 0} j [${dash}] 0 d`, d, inside && edge ? "B" : inside ? "f" : "S"].filter(Boolean).join(" "));
    }; [...svg.children].forEach(draw);
  }
  (function walk(e) {
    const s = getComputedStyle(e); if (s.display === "none") return; if (e.tagName === "svg") return shapes(e); const r = e.getBoundingClientRect();
    if (e !== sheet) { fill(s.backgroundColor, r.left, r.top, r.width, r.height); const [t, b, l, m] = ["Top", "Bottom", "Left", "Right"].map(side => s[`border${side}Style`] === "none" ? 0 : parseFloat(s[`border${side}Width`])); fill(s.borderTopColor, r.left, r.top, r.width, t); fill(s.borderBottomColor, r.left, r.bottom - b, r.width, b); fill(s.borderLeftColor, r.left, r.top, l, r.height); fill(s.borderRightColor, r.right - m, r.top, m, r.height); }
    if (e.tagName === "A" && e.href) for (const a of e.getClientRects()) links.push(`<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [${X(a.left)} ${Y(a.bottom)} ${X(a.right)} ${Y(a.top)}] /A << /S /URI /URI (${encodeURI(decodeURI(e.href)).replace(/[()\\]/g, "\\$&")}) >> >>`);
    for (const c of e.childNodes) if (c.nodeType === 3) words(c, s); else if (c.nodeType === 1) walk(c);
  })(sheet);
  return { ops: ops.join("\n"), links, images, size: [n(frame.width * .75), n(high)] };
}
const squeezed = async data => typeof CompressionStream === "undefined" ? null : new Uint8Array(await new Response(new Blob([data]).stream().pipeThrough(new CompressionStream("deflate"))).arrayBuffer());
// All sheets as a PDF. `about`: {title, author, made: a Date}
async function pdfOf(sheets, { title, by, made }) {
  const parts = [bytesOf("%PDF-1.5\n%\xe2\xe3\xcf\xd3\n")], starts = []; let at = parts[0].length; const put = (...list) => { for (const p of list) { const b = typeof p === "string" ? bytesOf(p) : p; parts.push(b); at += b.length; } };
  const object = (id, ...list) => { starts[id] = at; put(`${id} 0 obj\n`, ...list, "\nendobj\n"); }, wide = text => "<FEFF" + [...Array(text.length)].map((_, i) => text.charCodeAt(i).toString(16).padStart(4, "0")).join("") + ">", two = v => String(v).padStart(2, "0");
  const streamed = async (id, dict, data) => { const less = await squeezed(data), use = less ?? data; object(id, `<< ${dict}${less ? " /Filter /FlateDecode" : ""} /Length ${use.length} >>\nstream\n`, use, "\nendstream"); };
  let next = 6; const pages = [];
  for (const sheet of sheets) {
    const p = paintSheet(sheet), page = next++, content = next++; pages.push(page); await streamed(content, "", bytesOf(p.ops)); const images = p.images.map(i => { const id = next++; object(id, `<< /Type /XObject /Subtype /Image /Width ${i.wide} /Height ${i.high} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${i.data.length} >>\nstream\n`, i.data, "\nendstream"); return `/${i.id} ${id} 0 R`; });
    object(page, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${p.size.join(" ")}] /Contents ${content} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R >>${images.length ? ` /XObject << ${images.join(" ")} >>` : ""} >>${p.links.length ? ` /Annots [${p.links.join(" ")}]` : ""} >>`);
  }
  const off = -made.getTimezoneOffset(), zone = `${off < 0 ? "-" : "+"}${two(Math.floor(Math.abs(off) / 60))}'${two(Math.abs(off) % 60)}'`, coding = "/Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [129 /minus 141 /lessequal 143 /greaterequal] >>";
  object(1, "<< /Type /Catalog /Pages 2 0 R /Lang (en-US) /ViewerPreferences << /DisplayDocTitle true >> >>"); object(2, `<< /Type /Pages /Count ${pages.length} /Kids [${pages.map(p => p + " 0 R").join(" ")}] >>`);
  object(3, `<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica ${coding} >>`); object(4, `<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold ${coding} >>`);
  object(5, `<< /Title ${wide(title)} /Creator ${wide(by)} /Producer ${wide(by)} /CreationDate (D:${made.getFullYear()}${[made.getMonth() + 1, made.getDate(), made.getHours(), made.getMinutes(), made.getSeconds()].map(two).join("")}${zone}) >>`);
  const table = at; put(`xref\n0 ${next}\n0000000000 65535 f \n`, ...[...Array(next - 1)].map((_, i) => `${String(starts[i + 1]).padStart(10, "0")} 00000 n \n`), `trailer\n<< /Size ${next} /Root 1 0 R /Info 5 0 R >>\nstartxref\n${table}\n%%EOF\n`);
  return new Blob(parts, { type: "application/pdf" });
}
