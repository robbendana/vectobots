// Steps for the keep-list row "Read aloud under a Bot's reply" (docs/ui-redesign-spec.md 0.23), used by essentials.js at 1280 x 633 and
// 390 x 844. Real clicks only. The dev server runs a fake voice (scripts/fake-speech.py) that answers with three seconds of tone, so this
// checks the whole path: the button under the reply, the server making speech, the browser playing it, and a second tap stopping it.
module.exports = async function readAloud(r) {
  const { page } = r;
  await r.openChat("Do-it-all");
  // A fresh reply to read, sent the way a person sends one.
  const token = `read aloud ${Date.now() % 100000}`;
  await page.locator("#input").fill(token);
  await page.locator("#send").click();
  const reply = page.locator("#messages .msg-row.bot", { hasText: `Echo: ${token}` }).last();
  await reply.waitFor({ state: "visible", timeout: 20000 });
  await r.need("Copy (under the reply)", reply.locator('[data-act="copy"]'));
  const speak = await r.need("Read aloud (under the reply)", reply.locator('[data-act="speak"]'));
  if ((await speak.getAttribute("aria-label")) !== "Read aloud") throw new Error(`the speaker button says "${await speak.getAttribute("aria-label")}", not "Read aloud"`);

  // Tap: the server makes speech and the button turns into a stop button while it plays.
  const made = page.waitForResponse((res) => res.url().endsWith("/api/speech") && res.request().method() === "POST", { timeout: 20000 });
  await speak.click();
  const res = await made;
  if (res.status() !== 200) throw new Error(`the server could not make speech (${res.status()}): ${(await res.text()).slice(0, 120)}`);
  if (!/audio\/wav/.test(res.headers()["content-type"] || "")) throw new Error(`the server sent ${res.headers()["content-type"]}, not audio`);
  await page.waitForFunction((el) => el.classList.contains("playing") || el.classList.contains("loading"), await speak.elementHandle(), { timeout: 10000 })
    .catch(() => { throw new Error("the speaker button did not turn into a stop button after the tap"); });

  // A second tap stops it, and the button goes back to "Read aloud".
  await reply.locator('[data-act="speak"]').click();
  await page.waitForFunction(() => !document.querySelector('[data-act="speak"].playing, [data-act="speak"].loading'), null, { timeout: 10000 })
    .catch(() => { throw new Error("a second tap did not stop the reading"); });
  const label = await reply.locator('[data-act="speak"]').getAttribute("aria-label");
  if (label !== "Read aloud") throw new Error(`after stopping, the speaker button says "${label}", not "Read aloud"`);
};
