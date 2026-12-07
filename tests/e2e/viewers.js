// In-app viewers (web/features/viewers.js): pictures with zoom, CSV, ODS, EPUB, video and sound open in the file sheet, never in a new tab.
// Fixtures are built here in Node (a PNG, a tiny zip writer for .ods and .epub), so nothing is committed.
const fs = require("fs");
const path = require("path");
const zlib = require("zlib");

const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
const PHONE = { width: 412, height: 915 };

// ---------- fixture builders ----------
const crcTable = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = (buf) => { let c = 0xFFFFFFFF; for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; };
function png(w, h) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    raw[y * (w * 3 + 1)] = 0;
    for (let x = 0; x < w; x++) {
      const o = y * (w * 3 + 1) + 1 + x * 3, grid = (x % 100 < 3 || y % 100 < 3);
      raw[o] = grid ? 255 : Math.round(60 + 160 * x / w); raw[o + 1] = grid ? 255 : Math.round(80 + 120 * y / h); raw[o + 2] = grid ? 255 : 170;
    }
  }
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}
// entries: [{ name, data: Buffer, store?: true, lieUsize?: number }]
function zip(entries) {
  const files = [], cd = []; let off = 0;
  for (const e of entries) {
    const name = Buffer.from(e.name), data = Buffer.isBuffer(e.data) ? e.data : Buffer.from(e.data);
    const body = e.store ? data : zlib.deflateRawSync(data), usize = e.lieUsize ?? data.length;
    const lh = Buffer.alloc(30); lh.writeUInt32LE(0x04034b50, 0); lh.writeUInt16LE(20, 4); lh.writeUInt16LE(e.store ? 0 : 8, 8); lh.writeUInt32LE(crc32(data), 14); lh.writeUInt32LE(body.length, 18); lh.writeUInt32LE(usize, 22); lh.writeUInt16LE(name.length, 26);
    files.push(lh, name, body);
    const ch = Buffer.alloc(46); ch.writeUInt32LE(0x02014b50, 0); ch.writeUInt16LE(20, 4); ch.writeUInt16LE(20, 6); ch.writeUInt16LE(e.store ? 0 : 8, 10); ch.writeUInt32LE(crc32(data), 16); ch.writeUInt32LE(body.length, 20); ch.writeUInt32LE(usize, 24); ch.writeUInt16LE(name.length, 28); ch.writeUInt32LE(off, 42);
    cd.push(ch, name); off += 30 + name.length + body.length;
  }
  const cdBuf = Buffer.concat(cd), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(entries.length, 8); end.writeUInt16LE(entries.length, 10); end.writeUInt32LE(cdBuf.length, 12); end.writeUInt32LE(off, 16);
  return Buffer.concat([...files, cdBuf, end]);
}
const ODS_NS = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"';
const cell = (t, extra = "") => (t === "" ? `<table:table-cell ${extra}/>` : `<table:table-cell office:value-type="string" ${extra}><text:p>${t}</text:p></table:table-cell>`);
const odsFile = () => zip([
  { name: "mimetype", data: "application/vnd.oasis.opendocument.spreadsheet", store: true },
  { name: "META-INF/manifest.xml", data: '<?xml version="1.0"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>' },
  { name: "content.xml", data: `<?xml version="1.0" encoding="UTF-8"?><office:document-content ${ODS_NS}><office:body><office:spreadsheet>
    <table:table table:name="Sales">
      <table:table-row>${cell("Item")}${cell("Qty")}${cell("Note")}</table:table-row>
      <table:table-row>${cell("Apples")}${cell("3")}<table:table-cell office:value-type="string"><text:p>first line</text:p><text:p>second line</text:p></table:table-cell></table:table-row>
      <table:table-row>${cell("Pears")}${cell("x", 'table:number-columns-repeated="3"')}</table:table-row>
      <table:table-row table:number-rows-repeated="1048576">${cell("", 'table:number-columns-repeated="1024"')}</table:table-row>
    </table:table>
    <table:table table:name="Notes"><table:table-row>${cell("Heading B")}</table:table-row><table:table-row>${cell("Only note")}</table:table-row></table:table>
  </office:spreadsheet></office:body></office:document-content>` },
]);
const odsBomb = () => zip([{ name: "content.xml", data: Buffer.alloc(60 * 1024 * 1024) }]);            // really 60 MB once unpacked
const odsLie = () => zip([{ name: "content.xml", data: Buffer.alloc(5 * 1024 * 1024), lieUsize: 1000 }]); // says 1000 bytes, is 5 MB
const XH = (body) => `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>t</title><style>body{display:none}</style></head><body>${body}</body></html>`;
const epubFile = (broken) => zip([
  { name: "mimetype", data: "application/epub+zip", store: true },
  { name: "META-INF/container.xml", data: '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>' },
  { name: "OEBPS/content.opf", data: `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
    <item id="pic" href="img/pic.png" media-type="image/png"/>${broken ? '<item id="c3" href="text/ch3.xhtml" media-type="application/xhtml+xml"/>' : ""}</manifest><spine><itemref idref="c1"/><itemref idref="c2"/>${broken ? '<itemref idref="c3"/>' : ""}</spine></package>` },
  { name: "OEBPS/nav.xhtml", data: XH('<nav epub:type="toc"><ol><li><a href="text/ch1.xhtml">The Beginning</a></li><li><a href="text/ch2.xhtml">The Hostile Chapter</a></li></ol></nav>') },
  { name: "OEBPS/text/ch1.xhtml", data: XH('<h1>The Beginning</h1><p>Chapter one text lives here.</p><p><a href="ch2.xhtml#end">Go to the second chapter</a> and <a href="https://example.com/out">an outside link</a></p><p><img src="../img/pic.png" alt="a picture"/></p>') },
  { name: "OEBPS/text/ch2.xhtml", data: XH(`<h1>The Hostile Chapter</h1><p id="toast" onclick="window.__pwn=2">Second chapter text.</p>
    <script>window.__pwn=1</script><iframe src="https://example.com"></iframe><form action="x"><input name="q"/></form>
    <img src="http://127.0.0.1:1/track.png" onerror="window.__pwn=3" alt="remote"/>
    <p><a href="javascript:window.__pwn=4">js link</a> <a href="data:text/html,&lt;script&gt;window.__pwn=5&lt;/script&gt;">data link</a> <a href="java&#x09;script:window.__pwn=6">tab link</a></p>
    <svg xmlns="http://www.w3.org/2000/svg"><script>window.__pwn=7</script></svg><p style="position:fixed;inset:0">styled</p><span id="end">The end.</span>`) },
  { name: "OEBPS/img/pic.png", data: png(40, 30), store: true },
  ...(broken ? [{ name: "OEBPS/text/ch3.xhtml", data: XH("<p>" + "x".repeat(5000) + "</p>"), lieUsize: 10 }] : []), // says 10 bytes, is far more: this chapter cannot be read
]);
// One chapter with 100 tags for the same ~49 MB (unpacked) picture, and a second chapter with one more: re-reading it would blow the 50 MB budget.
const epubManyPics = () => zip([
  { name: "mimetype", data: "application/epub+zip", store: true },
  { name: "META-INF/container.xml", data: '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>' },
  { name: "OEBPS/content.opf", data: '<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/><item id="z" href="z.png" media-type="image/png"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>' },
  { name: "OEBPS/c1.xhtml", data: XH("<p>Many pictures here.</p>" + '<img src="z.png" alt="zed"/>'.repeat(100)) },
  { name: "OEBPS/c2.xhtml", data: XH('<p>Second chapter.</p><img src="z.png" alt="zed"/>') },
  { name: "OEBPS/z.png", data: Buffer.alloc(49 * 1024 * 1024) },
]);
const wav = () => { const n = 1600, b = Buffer.alloc(44 + n); b.write("RIFF", 0); b.writeUInt32LE(36 + n, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(8000, 28); b.writeUInt16LE(1, 32); b.writeUInt16LE(8, 34); b.write("data", 36); b.writeUInt32LE(n, 40); b.fill(128, 44); return b; };
const tinyMp4 = () => { const src = fs.readFileSync(path.join(__dirname, "library-bar.js"), "utf8"); const m = /TINY_MP4 = Buffer\.from\("([A-Za-z0-9+/=]+)"/.exec(src); if (!m) throw new Error("no sample video found in library-bar.js"); return Buffer.from(m[1], "base64"); };
const csvRows = (n) => "a\n".repeat(n);                                             // one column, n rows
const csvCols = (n) => Array.from({ length: n }, (_, i) => i).join(",") + "\n1\n"; // n columns
const csvFile = () => {
  const cols = Array.from({ length: 30 }, (_, i) => `col${i}`);
  const rows = [["name", "note", "qty", ...cols].join(","), `"Smith, John","He said ""hi""\nsecond line",3,${cols.map(() => "x").join(",")}`];
  for (let i = 1; i < 1200 - 0; i++) rows.push([`row${i}`, "n", String(i), ...cols.map(() => "v")].join(","));
  return rows.join("\r\n") + "\r\n";
};

module.exports = (t, H) => {
  const stamp = Date.now() % 1000000;
  let made = null;
  async function upload(botId, name, body) {
    const res = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body });
    if (res.status !== 201) throw new Error(`Could not upload ${name}: ${res.status}`);
  }
  async function fixtures() {
    if (made) return made;
    const anchor = await H.botByName("Anchor");
    const n = (x) => `vw${stamp}-${x}`;
    made = { pic: n("pic.png"), svg: n("vector.svg"), csv: n("table.csv"), ods: n("sheet.ods"), bomb: n("bomb.ods"), lie: n("lie.ods"), epub: n("book.epub"), longEpub: n("A-very-long-book-title-that-goes-on-and-on-for-too-many-words.epub"), bigRows: n("too-many-rows.csv"), bigCols: n("too-many-cols.csv"), sheetsCsv: n("sheets.csv"), sheetsOds: n("sheets.ods"), mp4: n("clip.mp4"), wav: n("tone.wav"), mov: n("movie.mov"), manyPics: n("many-pictures.epub"), txt: n("notes.txt"), md: n("notes.md") };
    await upload(anchor.id, made.pic, png(1200, 800));
    await upload(anchor.id, made.svg, '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" onload="window.__svgran=1"><script>window.__svgran=2</script><rect width="300" height="200" fill="#36c"/><circle cx="150" cy="100" r="60" fill="#fc3"/></svg>');
    await upload(anchor.id, made.csv, csvFile());
    await upload(anchor.id, made.ods, odsFile());
    await upload(anchor.id, made.bomb, odsBomb());
    await upload(anchor.id, made.lie, odsLie());
    await upload(anchor.id, made.epub, epubFile());
    await upload(anchor.id, made.longEpub, epubFile(true));
    await upload(anchor.id, made.bigRows, csvRows(100100));
    await upload(anchor.id, made.bigCols, csvCols(1100));
    await upload(anchor.id, made.sheetsCsv, "h1,h2\n1,2\n");
    await upload(anchor.id, made.sheetsOds, odsFile());
    await upload(anchor.id, made.mp4, tinyMp4());
    await upload(anchor.id, made.wav, wav());
    await upload(anchor.id, made.manyPics, epubManyPics());
    await upload(anchor.id, made.txt, "plain words\n");
    await upload(anchor.id, made.md, "# Heading\n\nsome text\n");
    await upload(anchor.id, made.mov, Buffer.from("this is not a movie at all, just words"));
    return made;
  }
  const open = async (page, name, size) => {
    await H.openApp(page, "view=library");
    await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
    if (size === "larger") await page.evaluate(() => document.documentElement.setAttribute("data-text", "larger"));
    await page.evaluate(() => document.documentElement.setAttribute("data-theme", "light"));
    await page.fill("#mbf-q", name);
    const link = page.locator("a.mbf-tile-name", { hasText: name });
    await link.waitFor({ state: "visible", timeout: 15000 });
    await link.click();
    await page.locator("#mbf-pv").waitFor({ state: "visible", timeout: 10000 });
  };
  const trackTabs = (page) => { const seen = []; page.on("popup", (p) => seen.push(p.url())); page.context().on("page", (p) => { if (p !== page) seen.push(p.url()); }); return seen; };
  const noEscape = async (page, seen, url0, what) => {
    if (seen.length) throw new Error(`${what}: a new tab opened: ${seen.join(", ")}`);
    if (page.url() !== url0) throw new Error(`${what}: the app left its page (${url0} to ${page.url()})`);
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error(`${what}: the page scrolls sideways`);
  };
  const closeSheet = async (page) => { await page.keyboard.press("Escape"); await page.locator("#mbf-pv").waitFor({ state: "detached", timeout: 5000 }); };
  // The file name shows once in the sheet (the header), not again under it.
  const nameOnce = async (page, name) => {
    const n = await page.evaluate((nm) => [...document.querySelectorAll("#mbf-pv *")].filter((e) => !e.children.length && e.offsetParent !== null && (e.textContent || "").includes(nm)).length, name);
    if (n !== 1) throw new Error(`the file name "${name}" shows ${n} times, expected once`);
  };
  // One header row: every part on the same line, the name cut with an ellipsis, the X at the top right.
  const checkHeader = async (page, what) => {
    const r = await page.evaluate(() => {
      const hd = document.querySelector("#mbf-pv .mbf-pv-h"), hr = hd.getBoundingClientRect(), cs = getComputedStyle(hd), kids = [...hd.children].map((e) => e.getBoundingClientRect());
      const x = hd.querySelector("[data-pv-close]"), xr = x.getBoundingClientRect(), nm = hd.querySelector(".mbf-pv-t"), ncs = getComputedStyle(nm);
      const btn = Math.max(...kids.map((k) => k.height));
      return { h: hr.height, pad: parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) + 1, btn, tops: Math.max(...kids.map((k) => k.top)) - Math.min(...kids.map((k) => k.top)), gap: hr.right - parseFloat(cs.paddingRight) - xr.right, xText: x.textContent.trim(), xLabel: x.getAttribute("aria-label"), ell: ncs.textOverflow === "ellipsis" && ncs.whiteSpace === "nowrap", cut: nm.scrollWidth > nm.clientWidth, names: [...hd.querySelectorAll(".mb-btn")].map((e) => e.textContent.trim()), out: kids.some((k) => k.right > hr.right + 1) };
    });
    if (r.h > r.btn + r.pad + 1) throw new Error(`${what}: the header is more than one row (${r.h}px high, a button row is ${r.btn + r.pad}px)`);
    if (r.tops > r.btn / 2) throw new Error(`${what}: header parts are on different lines (tops differ by ${r.tops}px)`);
    if (Math.abs(r.gap) > 2) throw new Error(`${what}: the close button is not at the top right (${r.gap}px from the edge)`);
    if (r.xText !== "" || r.xLabel !== "Close") throw new Error(`${what}: close is not an X with a Close label (${JSON.stringify([r.xText, r.xLabel])})`);
    if (!r.ell) throw new Error(`${what}: the name is not cut with an ellipsis`);
    if (r.out) throw new Error(`${what}: a header part runs outside the sheet`);
    return r;
  };
  const sizes = [["phone", { viewport: PHONE }], ["laptop", {}]];
  // Every visible control inside the sheet is a 44px target (the button itself may be smaller: an unseen strip makes up the rest) and stays inside the window.
  const checkControls = async (page, what) => {
    const bad = await page.evaluate(() => {
      const win = document.querySelector("#mbf-pv .mbf-pv-win").getBoundingClientRect(), out = [];
      for (const e of document.querySelectorAll("#mbf-pv .mb-btn, #mbf-pv select")) {
        const r = e.getBoundingClientRect(); if (!r.width || e.hidden) continue;
        if (e.matches("select")) { // a select takes its strip on its wrapper, above and below it, and its own box stays free for its list
          const w = e.parentElement, wr = w.getBoundingClientRect(), cx = r.left + r.width / 2;
          if (r.right > win.right + 1 || r.left < win.left - 1) out.push("the chooser runs outside the window");
          if (document.elementFromPoint(cx, r.top + r.height / 2) !== e) out.push("the chooser's own box is covered");
          if (innerWidth <= 760 && r.height < 43) {
            if (Math.abs(wr.height - r.height) > 1) out.push(`the chooser wrapper is ${wr.height}px, the chooser ${r.height}px`);
            const g = (44 - r.height) / 4; // the middle of each strip
            for (const y of [r.top - g, r.bottom + g]) { const hit = document.elementFromPoint(cx, y); if (hit !== w) out.push("the chooser has no 44px tap area"); }
          }
          continue;
        }
        if (r.right > win.right + 1 || r.left < win.left - 1) out.push(`${e.textContent.trim() || e.getAttribute("aria-label")} runs outside the window`);
        if (innerWidth <= 760 && r.height < 44 && e.matches(".mb-btn")) { const y = r.top - (44 - r.height) / 2 + 2, hit = document.elementFromPoint(r.left + r.width / 2, y); if (!(hit && (hit === e || e.contains(hit)))) out.push(`${e.textContent.trim() || e.getAttribute("aria-label")} has no 44px tap area`); }
      }
      return out;
    });
    if (bad.length) throw new Error(`${what}: ${bad.join("; ")}`);
  };

  for (const [size, extra] of sizes) {
    t("viewers", `[${size}] a picture opens in the sheet with zoom, pan, keys, double tap, and no new tab`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await open(page, f.pic);
      const url0 = page.url();
      const img = page.locator("#mbf-pv .vw-img");
      await img.waitFor({ state: "visible" });
      await page.waitForFunction(() => document.querySelector("#mbf-pv .vw-img")?.naturalWidth > 0);
      const width = async () => (await img.boundingBox()).width, left = async () => (await img.boundingBox()).x;
      await H.shot(page, "viewers-image-fit");
      const w0 = await width();
      await page.getByRole("button", { name: "Zoom in" }).click();
      const w1 = await width(); if (!(w1 > w0 * 1.3)) throw new Error(`Zoom in did not grow the picture (${w0} to ${w1})`);
      await page.getByRole("button", { name: "Zoom out" }).click();
      const w2 = await width(); if (!(w2 < w1 * 0.8)) throw new Error(`Zoom out did not shrink it (${w1} to ${w2})`);
      await page.getByRole("button", { name: "Actual size" }).click();
      const w100 = await width(); if (Math.abs(w100 - 1200) > 2) throw new Error(`100% is not the real size: ${w100}`);
      // Pan with the mouse (a finger uses the same pointer events).
      const st = await page.locator("#mbf-pv .vw-stage").boundingBox(), cx = st.x + st.width / 2, cy = st.y + st.height / 2;
      const x0 = await left();
      const y0 = (await img.boundingBox()).y;
      await page.mouse.move(cx, cy); await page.mouse.down(); await page.mouse.move(cx - 120, cy - 120, { steps: 6 }); await page.mouse.up();
      const x1 = await left(), y1 = (await img.boundingBox()).y; if (!((x0 - x1) + (y0 - y1) > 60)) throw new Error(`dragging did not pan the zoomed picture (${x0},${y0} to ${x1},${y1})`);
      await H.shot(page, "viewers-image-zoomed");
      const b1 = await img.boundingBox(); await page.keyboard.press("ArrowDown"); await page.keyboard.press("ArrowRight"); const b2 = await img.boundingBox(); if (!(b2.x < b1.x || b2.y < b1.y)) throw new Error("the arrow key did not pan");
      await page.keyboard.press("0"); const wFit = await width(); if (!(wFit < 1200 * 0.95)) throw new Error("0 did not fit the picture");
      await page.keyboard.press("+"); if (!((await width()) > wFit)) throw new Error("+ did not zoom in");
      await page.keyboard.press("-"); if (Math.abs((await width()) - wFit) > 2) throw new Error("- did not zoom back out");
      await page.mouse.move(cx, cy); await page.mouse.wheel(0, -500);
      const wWheel = await width(); if (!(wWheel > wFit * 1.5)) throw new Error(`the mouse wheel did not zoom (${wFit} to ${wWheel})`);
      await page.keyboard.press("0");
      if (size === "laptop") { await page.locator("#mbf-pv .vw-stage").dblclick(); } else { await page.touchscreen.tap(cx, cy); await page.waitForTimeout(80); await page.touchscreen.tap(cx, cy); }
      await page.waitForFunction((w) => document.querySelector("#mbf-pv .vw-img").getBoundingClientRect().width > w * 1.5, wFit);
      await page.waitForTimeout(500); // a second double tap inside half a second is read as the same one
      if (size === "laptop") await page.locator("#mbf-pv .vw-stage").dblclick(); else { await page.touchscreen.tap(cx, cy); await page.waitForTimeout(80); await page.touchscreen.tap(cx, cy); }
      await page.waitForFunction((w) => Math.abs(document.querySelector("#mbf-pv .vw-img").getBoundingClientRect().width - w) < 3, wFit);
      if (size === "phone") { // two fingers pinch
        const cdp = await page.context().newCDPSession(page);
        const pts = (d) => [{ x: cx - d, y: cy, id: 1 }, { x: cx + d, y: cy, id: 2 }];
        await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: pts(30) });
        for (const d of [50, 80, 110, 140]) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: pts(d) });
        await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        const wp = await width(); if (!(wp > wFit * 1.5)) throw new Error(`pinch did not zoom (${wFit} to ${wp})`);
      }
      await checkControls(page, "picture viewer");
      await noEscape(page, seen, url0, "picture");
      await closeSheet(page);
      if (await page.locator("#mbf-pv").count()) throw new Error("the sheet is still there after Escape");
      await noEscape(page, seen, url0, "picture after close");
    });

    t("viewers", `[${size}] a picture also opens from its menu and from MB.files.openViewer; an SVG is only ever an image`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await H.openApp(page, "view=library");
      await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
      await page.fill("#mbf-q", f.pic);
      const tile = page.locator(".mbf-tile", { hasText: f.pic });
      await tile.waitFor({ state: "visible", timeout: 15000 });
      await tile.locator(".mbf-more").click();
      await page.getByText("Open", { exact: true }).first().click();
      await page.locator("#mbf-pv .vw-img").waitFor({ state: "visible", timeout: 10000 });
      await closeSheet(page);
      const url0 = page.url();
      const list = (await H.api("GET", "/api/files")).body, svgFile = list.find((x) => x.name === f.svg);
      await page.evaluate(([h, n]) => MB.files.openViewer(h, n, null, null), [`/api/files/${svgFile.id}`, f.svg]);
      await page.locator("#mbf-pv img.vw-img").waitFor({ state: "visible", timeout: 10000 });
      await page.waitForFunction(() => document.querySelector("#mbf-pv .vw-img")?.naturalWidth > 0);
      if (await page.locator("#mbf-pv .mbf-pv-b svg, #mbf-pv script").count()) throw new Error("SVG markup was put into the page");
      if (await page.evaluate(() => window.__svgran)) throw new Error("a script inside an SVG ran");
      // The picture's own address must have no origin (a data: link): a blob: link of the app could run the SVG's script as the app in a new tab.
      const svgSrc = await page.locator("#mbf-pv img").first().getAttribute("src");
      if (!/^data:image\/svg\+xml/.test(svgSrc || "")) throw new Error(`an SVG must be shown from a data: link, not ${String(svgSrc).slice(0, 30)}`);
      await noEscape(page, seen, url0, "svg");
    });

    t("viewers", `[${size}] CSV: quoted commas and line breaks, sticky header and first column, side scroll inside the sheet, Show more`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await open(page, f.csv);
      const url0 = page.url();
      const grid = page.locator("#mbf-pv .vw-grid");
      await grid.locator("tbody tr").first().waitFor({ state: "visible" });
      const first = await grid.locator("tbody tr").first().locator("td").allInnerTexts();
      if (first[0] !== "Smith, John") throw new Error(`a quoted comma split the cell: ${JSON.stringify(first.slice(0, 3))}`);
      if (first[1] !== 'He said "hi"\nsecond line') throw new Error(`a quoted quote or line break is wrong: ${JSON.stringify(first[1])}`);
      if ((await grid.locator("thead th").first().innerText()) !== "name") throw new Error("the header row is not the first line");
      const cols = await grid.locator("thead th").count(); if (cols !== 33) throw new Error(`expected 33 columns, saw ${cols}`);
      const count = page.locator("#mbf-pv .vw-count");
      if ((await count.innerText()) !== "Showing the first 500 of 1,200 rows.") throw new Error(`count says "${await count.innerText()}"`);
      if ((await grid.locator("tbody tr").count()) !== 500) throw new Error("did not start with 500 rows");
      await page.getByRole("button", { name: "Show more" }).click();
      if ((await count.innerText()) !== "Showing the first 1,000 of 1,200 rows.") throw new Error(`after Show more: "${await count.innerText()}"`);
      await page.getByRole("button", { name: "Show more" }).click();
      if ((await count.innerText()) !== "1,200 rows") throw new Error(`at the end: "${await count.innerText()}"`);
      if (await page.getByRole("button", { name: "Show more" }).isVisible()) throw new Error("Show more stays after every row is shown");
      // Side scroll lives in the grid, not the page. Header and first column stay in place.
      const wide = await grid.evaluate((g) => g.scrollWidth > g.clientWidth + 20);
      if (!wide) throw new Error("the grid does not scroll sideways inside the sheet");
      await grid.evaluate((g) => { g.scrollLeft = 400; g.scrollTop = 300; });
      const stuck = await page.evaluate(() => {
        const g = document.querySelector("#mbf-pv .vw-grid"), gr = g.getBoundingClientRect(), th = g.querySelector("thead th:nth-child(5)").getBoundingClientRect(), td = g.querySelector("tbody tr:nth-child(40) td:first-child").getBoundingClientRect();
        const cs = getComputedStyle(g.querySelector("thead th")), cs2 = getComputedStyle(g.querySelector("tbody td:first-child"));
        return { headTop: Math.abs(th.top - gr.top) < 2, firstLeft: Math.abs(td.left - gr.left) < 2, sticky: cs.position === "sticky" && cs2.position === "sticky" };
      });
      if (!stuck.sticky || !stuck.headTop || !stuck.firstLeft) throw new Error(`sticky header/first column broken: ${JSON.stringify(stuck)}`);
      await grid.evaluate((g) => { g.scrollLeft = 0; g.scrollTop = 0; });
      await checkControls(page, "csv viewer");
      await noEscape(page, seen, url0, "csv");
      await H.shot(page, "viewers-csv");
      const parsed = await page.evaluate(() => [MB.viewers.parseCsv('a,b\r\n"x,""y""",z\r\n\r\nlast,"", \n', ","), MB.viewers.parseCsv('p\tq\n"1\n2"\t3', "\t"), MB.viewers.parseCsv('a,\n', ",")]);
      if (JSON.stringify(parsed) !== JSON.stringify([[["a", "b"], ['x,"y"', "z"], ["last", "", " "]], [["p", "q"], ["1\n2", "3"]], [["a", ""]]])) throw new Error(`parser edge cases: ${JSON.stringify(parsed)}`);
    });

    t("viewers", `[${size}] ODS: cells, repeats, two sheets as tabs, no runaway rows, and a zip bomb is refused`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await open(page, f.ods);
      const url0 = page.url();
      const grid = page.locator("#mbf-pv .vw-grid");
      await grid.locator("tbody tr").first().waitFor({ state: "visible", timeout: 10000 });
      const rows = await grid.locator("tr").evaluateAll((trs) => trs.map((r) => [...r.children].map((c) => c.textContent)));
      if (JSON.stringify(rows[0]) !== JSON.stringify(["Item", "Qty", "Note", "", ""].slice(0, rows[0].length)) || rows[0][0] !== "Item") throw new Error(`header row: ${JSON.stringify(rows[0])}`);
      if (rows[1][0] !== "Apples" || rows[1][1] !== "3" || rows[1][2] !== "first line\nsecond line") throw new Error(`row 1: ${JSON.stringify(rows[1])}`);
      if (rows[2].slice(0, 4).join("|") !== "Pears|x|x|x") throw new Error(`a repeated cell did not repeat: ${JSON.stringify(rows[2])}`);
      if (rows.length !== 3) throw new Error(`empty repeated rows made ${rows.length - 3} extra rows`);
      if ((await page.locator("#mbf-pv .vw-count").innerText()) !== "2 rows") throw new Error(`count: ${await page.locator("#mbf-pv .vw-count").innerText()}`);
      const tabs = await page.locator("#mbf-pv .vw-tabs button").allInnerTexts(); if (tabs.join() !== "Sales,Notes") throw new Error(`sheet tabs: ${tabs}`);
      await page.locator("#mbf-pv .vw-tabs button", { hasText: "Notes" }).click();
      if ((await grid.locator("thead th").first().innerText()) !== "Heading B" || !(await grid.getByText("Only note").isVisible())) throw new Error("the second sheet did not show");
      await checkControls(page, "ods viewer");
      await noEscape(page, seen, url0, "ods");
      await H.shot(page, "viewers-ods");
      await closeSheet(page);
      for (const bad of [f.bomb, f.lie]) {
        await page.fill("#mbf-q", bad);
        await page.locator("a.mbf-tile-name", { hasText: bad }).click();
        await page.locator("#mbf-pv .vw-msg").waitFor({ state: "visible", timeout: 15000 });
        if (await page.locator("#mbf-pv table").count()) throw new Error(`${bad} drew a table`);
        await closeSheet(page);
      }
    });

    t("viewers", `[${size}] EPUB: chapter 1, Next to chapter 2, links, and hostile markup is removed`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await open(page, f.epub);
      const url0 = page.url();
      const chap = page.locator("#mbf-pv .vw-chapter");
      await chap.getByText("Chapter one text lives here.").waitFor({ state: "visible", timeout: 10000 });
      if ((await page.locator("#mbf-pv .vw-read").innerText()) !== "Chapter 1 of 2") throw new Error(`position: ${await page.locator("#mbf-pv .vw-read").innerText()}`);
      const opts = await page.locator("#mbf-pv .vw-pick option").allInnerTexts(); if (opts.join("|") !== "The Beginning|The Hostile Chapter") throw new Error(`chapter picker: ${opts}`);
      if (await page.getByRole("button", { name: "Previous" }).isEnabled()) throw new Error("Previous works on the first chapter");
      await page.waitForFunction(() => { const i = document.querySelector("#mbf-pv .vw-ch img"); return i && i.src.startsWith("blob:") && i.naturalWidth > 0; }, null, { timeout: 10000 });
      const blob = await page.evaluate(() => { window.__revoked = []; const o = URL.revokeObjectURL.bind(URL); URL.revokeObjectURL = (u) => { window.__revoked.push(u); o(u); }; return document.querySelector("#mbf-pv .vw-ch img").src; });
      if (!(await page.locator("#mbf-pv .mb-listen").count())) throw new Error("no Listen button");
      const ext = await chap.locator("a[href]").evaluateAll((as) => as.map((a) => [a.getAttribute("href"), a.target, a.rel]));
      if (JSON.stringify(ext) !== JSON.stringify([["https://example.com/out", "_blank", "noopener noreferrer"]])) throw new Error(`links in chapter 1: ${JSON.stringify(ext)}`);
      const hdr = await checkHeader(page, "epub header");
      if (hdr.names.join() !== "Listen,Download") throw new Error(`header buttons: ${hdr.names}`);
      const hts = await page.evaluate(() => { const b = (s) => document.querySelector(s).getBoundingClientRect().height; return { pick: b("#mbf-pv .vw-pick"), prev: [...document.querySelectorAll("#mbf-pv .vw-bar button")].find((x) => x.textContent === "Previous").getBoundingClientRect().height }; });
      if (Math.abs(hts.pick - hts.prev) > 1) throw new Error(`the chapter chooser is ${hts.pick}px high, Previous is ${hts.prev}px`);
      await H.shot(page, "viewers-epub");
      await chap.getByText("Go to the second chapter").click();
      await chap.getByText("Second chapter text.").waitFor({ state: "visible" });
      if ((await page.locator("#mbf-pv .vw-read").innerText()) !== "Chapter 2 of 2") throw new Error("the chapter link did not switch chapters");
      await page.getByRole("button", { name: "Previous" }).click();
      await chap.getByText("Chapter one text lives here.").waitFor({ state: "visible" });
      await page.getByRole("button", { name: "Next" }).click();
      await chap.getByText("Second chapter text.").waitFor({ state: "visible" });
      if (await page.getByRole("button", { name: "Next" }).isEnabled()) throw new Error("Next works on the last chapter");
      // The hostile chapter: nothing ran, and nothing dangerous is left.
      await chap.getByText("Second chapter text.").click();
      for (const a of await chap.locator("a").all()) await a.click({ timeout: 2000 }).catch(() => {});
      await page.waitForTimeout(300);
      const state = await page.evaluate(() => ({
        pwn: window.__pwn, bad: document.querySelectorAll("#mbf-pv .vw-chapter script, #mbf-pv .vw-chapter iframe, #mbf-pv .vw-chapter style, #mbf-pv .vw-chapter form, #mbf-pv .vw-chapter input, #mbf-pv .vw-chapter svg").length,
        handlers: [...document.querySelectorAll("#mbf-pv .vw-chapter *")].filter((e) => [...e.attributes].some((a) => /^on/i.test(a.name) || a.name === "style" || a.name === "id")).length,
        hrefs: [...document.querySelectorAll("#mbf-pv .vw-chapter a[href]")].map((a) => a.getAttribute("href")), imgs: [...document.querySelectorAll("#mbf-pv .vw-chapter img")].map((i) => i.getAttribute("src")),
        toast: document.querySelectorAll("#toast").length, inChap: !!document.querySelector("#mbf-pv .vw-chapter #toast"),
      }));
      if (state.pwn !== undefined) throw new Error(`hostile chapter ran code: __pwn = ${state.pwn}`);
      if (state.bad) throw new Error(`${state.bad} dangerous elements remain`);
      if (state.handlers) throw new Error(`${state.handlers} elements kept on*, style or id attributes`);
      if (state.hrefs.length) throw new Error(`links kept: ${state.hrefs}`);
      if (state.imgs.some((s) => s && !s.startsWith("blob:") && !s.startsWith("data:image/"))) throw new Error(`an outside picture is loaded: ${state.imgs}`);
      if (state.inChap || state.toast > 1) throw new Error("an id from the book took over an id in the app");
      if (await page.locator("#mbf-pv .vw-chapter").getByText("styled").count() !== 1) throw new Error("text of a stripped element was lost");
      await checkControls(page, "epub viewer");
      await noEscape(page, seen, url0, "epub");
      await closeSheet(page);
      const freed = await page.evaluate((u) => window.__revoked.includes(u), blob);
      if (!freed) throw new Error("the picture's blob URL was not released on close");
    });

    t("viewers", `[${size}] EPUB with a long file name: one header row, X at the top right; a chapter that cannot be read says so and stays put`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra);
      await open(page, f.longEpub);
      await page.locator("#mbf-pv .vw-chapter").getByText("Chapter one text lives here.").waitFor({ state: "visible", timeout: 10000 });
      const r = await checkHeader(page, "long-title epub header");
      if (size === "phone" && !r.cut) throw new Error("the long name was not cut at phone width");
      await nameOnce(page, f.longEpub.slice(0, 30));
      await page.locator("#mbf-pv .vw-pick").selectOption("2");
      const warn = page.locator("#mbf-pv .vw-warn"); await warn.waitFor({ state: "visible", timeout: 10000 });
      if (!/too big|can't be opened/.test(await warn.innerText())) throw new Error(`failed chapter message: ${await warn.innerText()}`);
      if ((await page.locator("#mbf-pv .vw-read").innerText()) !== "Chapter 1 of 3") throw new Error("the chapter number moved although the read failed");
      if ((await page.locator("#mbf-pv .vw-pick").inputValue()) !== "0") throw new Error("the chooser did not go back");
      if (!(await page.locator("#mbf-pv .vw-chapter").getByText("Chapter one text lives here.").isVisible())) throw new Error("the open chapter was lost");
      await page.getByRole("button", { name: "Next" }).click();
      await page.locator("#mbf-pv .vw-chapter").getByText("Second chapter text.").waitFor({ state: "visible" });
      if (await warn.isVisible()) throw new Error("the failed-chapter message stays after a chapter opened");
      await checkHeader(page, "header after chapter change");
      await H.shot(page, "viewers-epub-v2");
      await closeSheet(page);
    });

    t("viewers", `[${size}] a file over a cap says "This file is too big to open here. Use Download." (rows, columns)`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra);
      for (const name of [f.bigRows, f.bigCols]) {
        await open(page, name);
        const msg = page.locator("#mbf-pv .vw-msg"); await msg.waitFor({ state: "visible", timeout: 20000 });
        if ((await msg.innerText()) !== "This file is too big to open here. Use Download.") throw new Error(`${name}: ${await msg.innerText()}`);
        if (await page.locator("#mbf-pv table").count()) throw new Error(`${name} drew a table`);
        if (!(await page.locator("#mbf-pv a[download]", { hasText: "Download" }).isVisible())) throw new Error("Download is missing");
        await closeSheet(page);
      }
    });

    t("viewers", `[${size}] a CSV opens in Sheets when MB.sheets.openFile exists, and in the grid when it does not; an ODS always uses the grid`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra);
      await open(page, f.sheetsCsv); // no Sheets in this build: the viewer grid
      await page.locator("#mbf-pv .vw-grid tbody tr").first().waitFor({ state: "visible", timeout: 10000 });
      await closeSheet(page);
      await page.evaluate(() => { window.__sheetsCalls = []; MB.sheets = { openFile: (...a) => { window.__sheetsCalls.push(a.slice(0, 2)); } }; });
      await page.fill("#mbf-q", f.sheetsCsv);
      await page.locator("a.mbf-tile-name", { hasText: f.sheetsCsv }).click();
      await page.waitForFunction(() => window.__sheetsCalls.length === 1, null, { timeout: 10000 });
      const call = await page.evaluate(() => window.__sheetsCalls[0]);
      if (call[1] !== f.sheetsCsv || !/^\/api\/files\//.test(call[0])) throw new Error(`openFile got ${JSON.stringify(call)}`);
      await page.locator("#mbf-pv").waitFor({ state: "detached", timeout: 5000 });
      await page.fill("#mbf-q", f.sheetsOds);
      await page.locator("a.mbf-tile-name", { hasText: f.sheetsOds }).click();
      await page.locator("#mbf-pv .vw-grid tbody tr").first().waitFor({ state: "visible", timeout: 10000 });
      if ((await page.evaluate(() => window.__sheetsCalls.length)) !== 1) throw new Error("an ODS was handed to Sheets");
      await closeSheet(page);
      await page.evaluate(() => { delete MB.sheets; });
    });

    t("viewers", `[${size}] video and sound sit inside the sheet with their name, stop on close, and an unplayable file says so`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra), seen = trackTabs(page);
      await open(page, f.mp4);
      const url0 = page.url();
      const v = page.locator("#mbf-pv video[controls]"); await v.waitFor({ state: "visible" });
      if ((await v.getAttribute("playsinline")) === null) throw new Error("the video is missing playsinline");
      await nameOnce(page, f.mp4);
      await page.waitForFunction(() => document.querySelector("#mbf-pv video").readyState >= 1, null, { timeout: 15000 });
      const fits = await page.evaluate(() => { const w = document.querySelector("#mbf-pv .mbf-pv-win").getBoundingClientRect(), r = document.querySelector("#mbf-pv video").getBoundingClientRect(); return r.left >= w.left - 1 && r.right <= w.right + 1 && r.bottom <= w.bottom + 1 && r.top >= w.top; });
      if (!fits) throw new Error("the video does not fit the sheet");
      await page.evaluate(() => { const m = document.querySelector("#mbf-pv video"); window.__vid = m; m.muted = true; return m.play().catch(() => {}); });
      await page.waitForFunction(() => !window.__vid.paused || window.__vid.ended, null, { timeout: 5000 }).catch(() => {});
      await H.shot(page, "viewers-video");
      await checkControls(page, "video viewer");
      await closeSheet(page);
      const stopped = await page.evaluate(() => ({ paused: window.__vid.paused, src: window.__vid.getAttribute("src") }));
      if (!stopped.paused || stopped.src) throw new Error(`the video kept going after the sheet closed: ${JSON.stringify(stopped)}`);
      // sound
      await page.fill("#mbf-q", f.wav);
      await page.locator("a.mbf-tile-name", { hasText: f.wav }).click();
      const a = page.locator("#mbf-pv audio[controls]"); await a.waitFor({ state: "visible" });
      await nameOnce(page, f.wav);
      await page.evaluate(() => { const m = document.querySelector("#mbf-pv audio"); window.__aud = m; return m.play().catch(() => {}); });
      await closeSheet(page);
      const s2 = await page.evaluate(() => ({ paused: window.__aud.paused, src: window.__aud.getAttribute("src") }));
      if (!s2.paused || s2.src) throw new Error(`the sound kept going after the sheet closed: ${JSON.stringify(s2)}`);
      // a file the browser cannot play: a message, and Download is still there
      await page.fill("#mbf-q", f.mov);
      await page.locator("a.mbf-tile-name", { hasText: f.mov }).click();
      const note = page.locator("#mbf-pv .vw-note"); await note.waitFor({ state: "visible", timeout: 15000 });
      if (!/can't play/.test(await note.innerText())) throw new Error(`message: ${await note.innerText()}`);
      if (!(await page.locator("#mbf-pv a[download]", { hasText: "Download" }).isVisible())) throw new Error("Download is missing");
      await nameOnce(page, f.mov);
      await noEscape(page, seen, url0, "media");
      await H.shot(page, "viewers-unplayable");
    });
  }

  t("viewers", "an EPUB that repeats one huge picture 100 times unpacks it once; the book never passes the 50 MB total", async ({ newPage }) => {
    const f = await fixtures();
    const page = await newPage("laptop", {});
    const t0 = Date.now();
    await open(page, f.manyPics);
    await page.locator("#mbf-pv .vw-chapter").getByText("Many pictures here.").waitFor({ state: "visible", timeout: 20000 });
    await page.waitForFunction(() => { const i = [...document.querySelectorAll("#mbf-pv .vw-chapter img")]; return i.length === 100 && i.every((x) => x.getAttribute("src")); }, null, { timeout: 30000 });
    const st = await page.evaluate(() => ({ ...MB.viewers._stats(), srcs: new Set([...document.querySelectorAll("#mbf-pv .vw-chapter img")].map((x) => x.src)).size }));
    if (st.unpacked > 50 * 1024 * 1024) throw new Error(`unpacked ${st.unpacked} bytes, over the 50 MB total`);
    if (st.reads > 6) throw new Error(`${st.reads} zip reads for one chapter (the picture should be read once)`);
    if (st.srcs !== 1) throw new Error(`${st.srcs} different picture links for one picture`);
    if (Date.now() - t0 > 20000) throw new Error("the chapter took too long");
    // Each chapter has its own budget: chapter 2's picture loads, and turning back to chapter 1 loads its picture again.
    await page.getByRole("button", { name: "Next" }).click();
    await page.locator("#mbf-pv .vw-chapter").getByText("Second chapter.").waitFor({ state: "visible", timeout: 10000 });
    await page.waitForFunction(() => { const i = [...document.querySelectorAll("#mbf-pv .vw-chapter img")]; return i.length >= 1 && i.every((x) => x.getAttribute("src")); }, null, { timeout: 20000 });
    if (await page.locator("#mbf-pv .vw-chapter").getByText("[zed]").count()) throw new Error("chapter 2's picture should load under its own budget");
    const st2 = await page.evaluate(() => MB.viewers._stats());
    if (st2.unpacked > 50 * 1024 * 1024) throw new Error(`one chapter unpacked ${st2.unpacked} bytes, over the cap`);
    await closeSheet(page);
  });

  for (const [size, extra] of sizes) {
    t("viewers", `[${size}] PDF-less sheets (text, Markdown) use the same X close button as the viewers`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra);
      for (const name of [f.txt, f.md]) {
        await open(page, name);
        await page.locator("#mbf-pv .mbf-pv-b").getByText(/plain words|some text/).waitFor({ state: "visible", timeout: 10000 });
        const x = await page.evaluate(() => { const c = document.querySelector("#mbf-pv [data-pv-close]"); return { text: c.textContent.trim(), label: c.getAttribute("aria-label"), svg: !!c.querySelector("svg") }; });
        if (x.text !== "" || x.label !== "Close" || !x.svg) throw new Error(`${name}: close is not an X (${JSON.stringify(x)})`);
        await page.locator("#mbf-pv [data-pv-close]").click();
        await page.locator("#mbf-pv").waitFor({ state: "detached", timeout: 5000 });
      }
    });
  }

  t("viewers", "Larger text and dark mode: the sheet still fits and reads", async ({ newPage }) => {
    const f = await fixtures();
    for (const [size, extra] of sizes) {
      const page = await newPage(size, { ...extra, colorScheme: "dark" });
      await open(page, f.csv, "larger");
      await page.evaluate(() => document.documentElement.removeAttribute("data-theme"));
      await page.locator("#mbf-pv .vw-grid tbody tr").first().waitFor({ state: "visible" });
      await checkControls(page, `[${size}] larger text`);
      const dark = await page.evaluate(() => { const td = document.querySelector("#mbf-pv .vw-grid td"), cs = getComputedStyle(td); return { text: cs.color, bg: cs.backgroundColor }; });
      if (dark.text === dark.bg) throw new Error(`[${size}] dark mode: text and background are the same ${dark.bg}`);
      await H.shot(page, "viewers-csv-dark-larger");
      await page.evaluate(() => document.documentElement.setAttribute("data-theme", "light"));
      await H.shot(page, "viewers-csv-larger");
      await closeSheet(page);
      await open(page, f.epub, "larger");
      await page.locator("#mbf-pv .vw-chapter").getByText("Chapter one text lives here.").waitFor({ state: "visible", timeout: 10000 });
      await checkControls(page, `[${size}] epub, larger text`);
      await H.shot(page, "viewers-epub-larger");
      await closeSheet(page);
      await open(page, f.pic, "larger");
      await page.locator("#mbf-pv .vw-img").waitFor({ state: "visible" });
      await checkControls(page, `[${size}] picture, larger text`);
      await H.shot(page, "viewers-image-larger");
    }
  });
  // The files made above stay on Anchor's list (Today, Activity, the Library) for every check after this one, and the Spanish checks read all of that as English on screen. Put them in the Trash.
  t("viewers", "clean up: the files made for these checks are moved to the Trash", async () => {
    for (const f of (await H.api("GET", "/api/files")).body || []) if (/^vw\d+-/.test(f.name)) await H.api("DELETE", `/api/files/${f.id}`);
  });
};
