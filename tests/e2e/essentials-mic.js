// Steps for the keep-list row "Mic on comment boxes" (see essentials.js for the kit `r`).
// Real clicks from the Library menu item to a file under review; no MB.* calls, no address changes, waits on conditions. Runs at both sizes.
// The test browser has no microphone, so a fake SpeechRecognition (a class that says "hello from the mic" when started) is put in before the
// page loads; the page is reloaded once for that, the way a person reloads.
const H = require("./helpers");

const FAKE_SR = `(() => {
  window.SpeechRecognition = class {
    start() { setTimeout(() => { this.onresult && this.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: "hello from the mic" }], { isFinal: true })] }); this.onend && this.onend(); }, 30); }
    stop() { setTimeout(() => this.onend && this.onend(), 5); }
    abort() { this.stop(); }
  };
  window.webkitSpeechRecognition = window.SpeechRecognition;
})();`;

module.exports = async function micOnCommentBoxes(r) {
  try { await steps(r); } catch (e) {
    throw new Error([...r.failures, String(e.message || e).split("\n")[0]].join("; "));
  }
};

async function steps(r) {
  const { page } = r;
  const stamp = `${Date.now() % 1000000}-${r.size}`;
  const title = `Mic review ${stamp}`;
  const local = `mic-${stamp}`;
  const min = r.phone ? 36 : 24;
  const doit = r.shared.doit;

  if (!/hand-in/.test(H.botctl(doit.id, "help").out)) { r.presence("Mic on comment boxes: this build has no hand-in, so no file could be put under review"); return; }
  await H.sendViaApi(doit.id, `!sh printf '# Mic check\\n\\nA plain page.\\n\\nAnother line.\\n' > ./${local}.txt && botctl hand-in ./${local}.txt --title "${title}" --note "For the mic check"`);
  await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).some((a) => a.title === title), { timeout: 30000, what: "the review item to be published" });
  const art = ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);

  try {
    // The fake microphone goes in before the page loads.
    await page.addInitScript(FAKE_SR);
    await page.reload({ waitUntil: "load" });
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 });
    await r.toLibrary();

    // Open the file under review from the Library.
    const card = await r.need(`the review card for ${title}`, page.locator(".mbf-gcard, .mbf-result .mbf-name, .mbf-review .mbf-tile-name", { hasText: title }).first(), { timeout: 20000 });
    await card.click();
    await page.locator("#rv-doc .rv-pre").waitFor({ state: "visible", timeout: 20000 }); // plain text: a Markdown file is an editable Doc and has no Comment button

    const speak = async (label, boxSel, micSel) => {
      const box = await r.need(`${label}: the box`, page.locator(boxSel));
      const mic = await r.need(`${label}: Voice typing`, page.locator(micSel));
      const b = await mic.boundingBox();
      if (b.width < min - 0.5 || b.height < min - 0.5) throw new Error(`${label}: the mic is ${Math.round(b.width)}x${Math.round(b.height)}, at least ${min} needed`);
      if ((await mic.getAttribute("aria-label")) !== "Voice typing") throw new Error(`${label}: the mic has no "Voice typing" name`);
      await box.fill("");
      await mic.click();
      await H.waitFor(async () => (await box.inputValue()) === "hello from the mic", { what: `${label}: the spoken words in the box` });
      await H.waitFor(async () => (await mic.getAttribute("aria-pressed")) === "false", { what: `${label}: the mic to stop` });
    };
    const commentOn = async () => {
      if (!(await page.locator("#rv-pins.on").count())) await (await r.need("the Comment button", page.locator("[data-cmt]"))).click();
    };

    // 1. A comment on the whole file.
    await commentOn();
    await (await r.need("Comment on the whole file", page.locator("[data-cwhole]"))).click();
    await speak("the whole-file box", "#rv-send #rv-pintext", "#rv-send .mb-mic");
    await (await r.need("Add", page.locator("[data-pok]"))).click();

    // 2. A pin on a spot.
    await commentOn();
    const layer = await r.need("the page to pin on", page.locator("#rv-pins"));
    const lb = await layer.boundingBox();
    await layer.click({ position: { x: lb.width * 0.4, y: Math.min(lb.height * 0.3, 200) } });
    await speak("the pin box", ".rv-pbub #rv-pintext", ".rv-pbub .mb-mic");
    await (await r.need("Add", page.locator("[data-pok]"))).click();
    await (await r.need("Send 2 comments", page.locator("[data-csend]", { hasText: "Send 2 comments" }))).click();
    await H.waitFor(async () => ((await H.api("GET", `/api/artifacts/${art.id}/comments`)).body || []).filter((c) => c.text === "hello from the mic").length === 2, { what: "both spoken comments to be saved" });

    // 3. Ask for changes.
    await (await r.need("Ask for changes", page.locator('[data-act="changes"]'))).click();
    await speak("the Ask for changes box", "#rv-asktext", ".rv-askbox .mb-mic");
    await (await r.need("Cancel", page.locator("[data-ask-no]"))).click();
  } finally {
    await H.api("DELETE", `/api/artifacts/${art.id}`).catch(() => {});
  }
}
