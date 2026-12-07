// Library files open in the app: Word, Excel and PowerPoint as pages (the server draws them, as for the Review page), and a web page (.html)
// as the page itself in the Board's sandboxed frame, with "View source" for the text. Fixtures are built here; nothing is committed.
const zlib = require("zlib");

const PHONE = { width: 412, height: 915 };
const crcTable = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = (buf) => { let c = 0xFFFFFFFF; for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 255] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; };
function zip(entries) {
  const files = [], cd = []; let off = 0;
  for (const e of entries) {
    const name = Buffer.from(e.name), data = Buffer.from(e.data), body = zlib.deflateRawSync(data);
    const lh = Buffer.alloc(30); lh.writeUInt32LE(0x04034b50, 0); lh.writeUInt16LE(20, 4); lh.writeUInt16LE(8, 8); lh.writeUInt32LE(crc32(data), 14); lh.writeUInt32LE(body.length, 18); lh.writeUInt32LE(data.length, 22); lh.writeUInt16LE(name.length, 26);
    files.push(lh, name, body);
    const ch = Buffer.alloc(46); ch.writeUInt32LE(0x02014b50, 0); ch.writeUInt16LE(20, 4); ch.writeUInt16LE(20, 6); ch.writeUInt16LE(8, 10); ch.writeUInt32LE(crc32(data), 16); ch.writeUInt32LE(body.length, 20); ch.writeUInt32LE(data.length, 24); ch.writeUInt16LE(name.length, 28); ch.writeUInt32LE(off, 42);
    cd.push(ch, name); off += 30 + name.length + body.length;
  }
  const cdBuf = Buffer.concat(cd), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(entries.length, 8); end.writeUInt16LE(entries.length, 10); end.writeUInt32LE(cdBuf.length, 12); end.writeUInt32LE(off, 16);
  return Buffer.concat([...files, cdBuf, end]);
}
const docx = (text) => zip([
  { name: "[Content_Types].xml", data: '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>' },
  { name: "_rels/.rels", data: '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>' },
  { name: "word/document.xml", data: `<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>${text}</w:t></w:r></w:p></w:body></w:document>` },
]);
const PAGE = '<!doctype html><html><head><title>Library page</title><style>body{background:#fde;font-family:sans-serif}h1{color:#a03}</style></head><body><h1 id="hi">Rendered page</h1><script>try{parent.document.title="escaped"}catch(e){document.body.setAttribute("data-blocked","1")}try{localStorage.x=1}catch(e){document.body.setAttribute("data-nostore","1")}</script></body></html>';

module.exports = (t, H) => {
  const stamp = Date.now() % 1000000;
  let made = null;
  async function upload(botId, name, body) {
    const res = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body });
    if (res.status !== 201) throw new Error(`Could not upload ${name}: ${res.status}`);
  }
  async function fixtures() {
    if (made) return made;
    const support = (await H.api("GET", "/api/files/preview-support")).body;
    const anchor = await H.botByName("Anchor");
    const n = (x) => `lo${stamp}-${x}`;
    made = { office: !!support.office, docx: n("plan.docx"), bad: n("broken.docx"), html: n("page.html") };
    await upload(anchor.id, made.docx, docx("Quarterly plan for the library"));
    await upload(anchor.id, made.bad, Buffer.from("PK\x03\x04 not really a document"));
    await upload(anchor.id, made.html, PAGE);
    const list = (await H.api("GET", "/api/files")).body;
    made.ids = Object.fromEntries(["docx", "bad", "html"].map((k) => [k, list.find((f) => f.name === made[k])?.id]));
    return made;
  }
  const open = async (page, name, lang) => {
    await page.addInitScript((l) => { try { localStorage.setItem("mb-lang", l); } catch {} }, lang || "en");
    await H.openApp(page, "view=library");
    await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
    await page.fill("#mbf-q", name);
    const link = page.locator("a.mbf-tile-name", { hasText: name });
    await link.waitFor({ state: "visible", timeout: 15000 });
    const downloads = []; page.on("download", (d) => downloads.push(d.suggestedFilename()));
    await link.click();
    await page.locator("#mbf-pv").waitFor({ state: "visible", timeout: 10000 });
    return downloads;
  };
  const errorsOf = (page) => page.errors.filter((e) => !/serviceWorker/.test(e));

  for (const [size, extra] of [["phone", { viewport: PHONE }], ["laptop", {}]]) {
    t("library-office", `[${size}] a Word file opens as pages in the app, not as a download, with Download as the other button`, async ({ newPage }) => {
      const f = await fixtures();
      if (!f.office) H.skip("this machine has no LibreOffice / poppler: the pages cannot be made");
      const page = await newPage(size, extra);
      const downloads = await open(page, f.docx);
      await page.locator("#mbf-pv .rv-pg img").first().waitFor({ state: "visible", timeout: 90000 });
      await page.waitForFunction(() => document.querySelector("#mbf-pv .rv-pg img")?.naturalWidth > 100);
      if (downloads.length) throw new Error(`it downloaded: ${downloads}`);
      const names = await page.locator("#mbf-pv .mbf-pv-h .mb-btn").allTextContents();
      if (!names.map((x) => x.trim()).includes("Download")) throw new Error(`no Download button: ${names}`);
      if (!/Page 1 of 1/.test(await page.locator("#mbf-pv .rv-pgno").first().textContent())) throw new Error("no page caption");
      if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("the page scrolls sideways");
      if (errorsOf(page).length) throw new Error(errorsOf(page).join("; "));
    });
    t("library-office", `[${size}] a Word file the server cannot read says so plainly and keeps Download`, async ({ newPage }) => {
      const f = await fixtures();
      if (!f.office) H.skip("this machine has no LibreOffice / poppler");
      const page = await newPage(size, extra);
      const downloads = await open(page, f.bad);
      const note = page.locator("#mbf-pv .mbf-pv-note");
      await note.waitFor({ state: "visible", timeout: 90000 });
      if (downloads.length) throw new Error(`it downloaded: ${downloads}`);
      const text = (await note.textContent()).trim();
      if (!/can't be shown here/.test(text) || /\b(soffice|LibreOffice|error|failed|format)\b/i.test(text)) throw new Error(`message is not plain: ${text}`);
      if (!(await page.locator("#mbf-pv a.mb-btn[download]").count())) throw new Error("Download is gone");
    });
    t("library-office", `[${size}] a web page opens as the page in the Board's sandboxed frame; View source shows the text and back`, async ({ newPage }) => {
      const f = await fixtures();
      const page = await newPage(size, extra);
      const downloads = await open(page, f.html);
      const frame = page.locator("#mbf-pv iframe");
      await frame.waitFor({ state: "attached", timeout: 10000 });
      const sb = await frame.getAttribute("sandbox"), src = await frame.getAttribute("src");
      const rule = await page.evaluate(() => MB.frameRules);
      if (sb !== rule.sandbox || /allow-same-origin/.test(sb)) throw new Error(`sandbox is not the Board's: ${sb}`);
      if (src !== `/api/files/${f.ids.html}/page${rule.paint}`) throw new Error(`frame address: ${src}`);
      const inner = page.frameLocator("#mbf-pv iframe");
      await inner.locator("h1#hi").waitFor({ timeout: 10000 });
      await page.waitForFunction(() => document.querySelector("#mbf-pv .rv-stage.site")?.classList.contains("ready"), null, { timeout: 5000 });
      if (await page.evaluate(() => getComputedStyle(document.querySelector("#mbf-pv iframe")).visibility) !== "visible") throw new Error("the frame is not shown when ready");
      const st = await page.evaluate(() => { const s = document.querySelector("#mbf-pv .rv-stage.site"), i = s.querySelector("iframe"); return { op: getComputedStyle(i).opacity, tr: getComputedStyle(i).transitionDuration, rad: getComputedStyle(s).borderRadius, sh: getComputedStyle(s).boxShadow }; });
      if (st.op !== "1" || /[1-9]/.test(st.tr.replace(/0(\.0+)?s/g, "")) || parseFloat(st.rad) !== 0) throw new Error(`Board frame rules broken: ${JSON.stringify(st)}`);
      if (await inner.locator("body[data-blocked]").count() !== 1) throw new Error("the page reached the app (parent.document was readable)");
      if (await inner.locator("body[data-nostore]").count() !== 1) throw new Error("the page could use the app's storage");
      if (await page.evaluate(() => document.title) === "escaped") throw new Error("the page changed the app's title");
      // The raw route sends the sandbox CSP, as an artifact's does.
      const res = await fetch(`${H.BASE}/api/files/${f.ids.html}/page`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
      const csp = res.headers.get("content-security-policy") || "";
      if (!/^sandbox allow-scripts/.test(csp) || !/connect-src 'none'/.test(csp) || /allow-same-origin/.test(csp) || !/text\/html/.test(res.headers.get("content-type"))) throw new Error(`CSP/type wrong: ${csp} ${res.headers.get("content-type")}`);
      // View source and back.
      const tog = page.locator("#mbf-pv .mbf-pv-h button", { hasText: "View source" });
      await tog.click();
      await page.locator("#mbf-pv pre.mbf-pv-pre", { hasText: '<h1 id="hi">' }).waitFor({ timeout: 5000 });
      if (await page.locator("#mbf-pv iframe").count()) throw new Error("the frame stays under the source");
      await page.locator("#mbf-pv .mbf-pv-h button", { hasText: "View page" }).click();
      await page.frameLocator("#mbf-pv iframe").locator("h1#hi").waitFor({ timeout: 10000 });
      if (downloads.length) throw new Error(`it downloaded: ${downloads}`);
      if (errorsOf(page).length) throw new Error(errorsOf(page).join("; "));
    });
  }
  t("library-office", "in Spanish the web page and Word viewers use Spanish words", async ({ newPage }) => {
    const f = await fixtures();
    const page = await newPage("laptop");
    await open(page, f.html, "es");
    await page.locator("#mbf-pv .mbf-pv-h button", { hasText: "Ver el código" }).waitFor({ timeout: 5000 });
    await page.keyboard.press("Escape");
    await page.locator("#mbf-pv").waitFor({ state: "detached", timeout: 5000 });
    if (!f.office) return;
    await page.fill("#mbf-q", f.docx);
    await page.locator("a.mbf-tile-name", { hasText: f.docx }).click();
    await page.locator("#mbf-pv .rv-pgno", { hasText: "Página 1 de 1" }).waitFor({ timeout: 90000 });
  });
};
