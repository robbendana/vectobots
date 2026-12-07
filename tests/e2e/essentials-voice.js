// Steps for the keep-list row "Voice typing on every box where the owner writes sentences" (see essentials.js for the kit `r`).
// Real clicks, both sizes. The test browser has no microphone, so a fake SpeechRecognition (says "hello from the mic" when started) goes in
// before the page loads; the page is reloaded once for that, the way a person reloads.
const H = require("./helpers");

const FAKE_SR = `(() => {
  window.SpeechRecognition = class {
    start() { setTimeout(() => { this.onresult && this.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: "hello from the mic" }], { isFinal: true })] }); this.onend && this.onend(); }, 30); }
    stop() { setTimeout(() => this.onend && this.onend(), 5); }
    abort() { this.stop(); }
  };
  window.webkitSpeechRecognition = window.SpeechRecognition;
})();`;

module.exports = async function voiceEverywhere(r) {
  try { await steps(r); } catch (e) {
    throw new Error([...r.failures, String(e.message || e).split("\n")[0]].join("; "));
  }
};

async function steps(r) {
  const { page } = r;
  const min = r.phone ? 36 : 24;
  await page.addInitScript(FAKE_SR);
  await page.reload({ waitUntil: "load" });
  await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 });

  const speak = async (label, boxSel, wrapSel) => {
    const box = await r.need(`${label}: the box`, page.locator(boxSel));
    const mic = await r.need(`${label}: Voice typing`, page.locator(`${boxSel}`).locator("xpath=..").locator(".mb-mic"));
    const b = await mic.boundingBox();
    if (b.width < min - 0.5 || b.height < min - 0.5) throw new Error(`${label}: the mic is ${Math.round(b.width)}x${Math.round(b.height)}, at least ${min} needed`);
    await box.fill("");
    await mic.click();
    await H.waitFor(async () => (await box.inputValue()) === "hello from the mic", { what: `${label}: the spoken words in the box` });
    await H.waitFor(async () => (await mic.getAttribute("aria-pressed")) === "false", { what: `${label}: the mic to stop` });
  };
  const noMic = async (label, sel) => {
    const el = page.locator(sel).first();
    await r.need(`${label}: the box`, el);
    if (await el.locator("xpath=..").locator(".mb-mic").count()) throw new Error(`${label} has a mic, it should not`);
  };

  // 1. The one box (top of the page, from Today).
  await r.check(async () => {
    await r.toToday();
    await (await r.need("the box on Today", page.locator(".wt-box"))).click();
    await page.locator(".pol-pal:not([hidden]) .pol-pal-input").waitFor({ state: "visible", timeout: 10000 });
    await speak("the one box", ".pol-pal-input");
    await page.keyboard.press("Escape");
  });

  // 2. New Bot: soul and starting memory; the Bot name has none.
  await r.check(async () => {
    await r.toBots();
    await (await r.need("New", page.locator("#new-btn"))).click(); await page.getByRole("menuitem", { name: "New Bot", exact: true }).click(); // the plus opens a menu; New Bot is one row
    await H.newBotByHand(page); // the short sheet; "More options" holds the job fields
    await noMic("the Bot name", "#nb-name");
    await (await r.need("More about this Bot", page.locator("#ln-nb-toggle"))).click();
    await speak("the soul", "#ln-nb-soul");
    await speak("the starting memory", "#ln-nb-memory");
    await page.keyboard.press("Escape");
  });

  // 3. New sprint: goal; the project name has none.
  await r.check(async () => {
    await r.toBots();
    await (await r.need("New sprint", page.getByRole("button", { name: "New sprint" }).first())).click();
    await noMic("the project name", "#rm-name");
    await speak("the project goal", "#rm-goal");
    await page.keyboard.press("Escape");
  });

  // 4. New routine: the instructions; its name and schedule have none.
  await r.check(async () => {
    await r.boxPlace("Routines", "Routines");
    await (await r.need("New routine", page.getByRole("button", { name: "New routine" }))).click();
    await noMic("the routine name", '.rt-form [name="name"]');
    await speak("the routine instructions", '.rt-form [name="what"]');
    await page.keyboard.press("Escape");
  });

  // 5. New rule: the note; the target has none.
  await r.check(async () => {
    await r.openSettings("What Bots may do");
    await (await r.need("New rule", page.locator('[data-r="new"]'))).click();
    await r.need("the new rule form", page.locator("#rl-form"));
    await noMic("the rule target", "#rl-target");
    await speak("the rule note", "#rl-note");
    await page.locator("#rl-form").getByRole("button", { name: /Cancel/ }).click();
  });
}
