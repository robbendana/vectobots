// Talking in a group chat, Huddle or Sprint: the words go only to the chat the talk began in, and what the owner was typing stays.
// The test browser has no microphone; a fake speech recognition (kept in window.__sr) lets the check say a sentence.
const FAKE = `(() => {
  window.__sr = null;
  window.SpeechRecognition = class { start() { window.__sr = this; } stop() { setTimeout(() => this.onend && this.onend(), 5); } abort() { this.stop(); } };
  window.webkitSpeechRecognition = window.SpeechRecognition;
  window.__say = (t) => window.__sr && window.__sr.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: t }], { isFinal: true })] });
  const syn = { speaking: false, pending: false, speak(u) { u.onstart && u.onstart(); setTimeout(() => u.onend && u.onend(), 200); }, cancel() {}, getVoices() { return []; }, addEventListener() {} };
  Object.defineProperty(window, "speechSynthesis", { value: syn });
  window.SpeechSynthesisUtterance = class { constructor(t) { this.text = t; } };
})();`;

module.exports = (t, H) => {
  const stamp = () => String(Date.now() % 1000000);
  async function pair() {
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    if (!anchor || !doit) throw new Error("Anchor and Do-it-all are needed");
    const mk = async (label) => {
      const r = await H.api("POST", "/api/groups", { name: `${label} ${stamp()}`, lead: anchor.id, members: [anchor.id, doit.id] });
      if (!r.ok) throw new Error(`group: ${r.status} ${JSON.stringify(r.body)}`);
      return r.body.id;
    };
    return { a: await mk("Talk A"), b: await mk("Talk B") };
  }
  const count = async (id) => ((await H.api("GET", `/api/groups/${id}`)).body.messages || []).length;
  const mentions = async (id, text) => JSON.stringify((await H.api("GET", `/api/groups/${id}`)).body).includes(text);

  for (const size of ["desktop", "phone"]) {
    t("voicetalk", `talk in one group chat, go to another group chat: nothing is sent there and the talk ends (${size})`, async ({ newPage }) => {
      const { a, b } = await pair();
      const page = await newPage(size);
      await page.addInitScript(FAKE);
      await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
      await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
      await page.click("#gc-form .vt-btn");
      await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
      await page.click('[data-vt="min"]');
      const before = await count(b);
      await page.evaluate((id) => { location.hash = `#view=group&id=${id}`; }, b);
      await H.waitFor(async () => (await page.locator(".vt").count()) === 0, { what: "the talk to end when the chat is left" });
      await page.evaluate(() => window.__say("Anchor, this must never reach chat B"));
      await H.sleep(1500);
      if ((await count(b)) !== before || (await mentions(b, "must never reach chat B"))) throw new Error("Spoken words reached another chat");
      const toast = (await page.locator(".toast").allInnerTexts()).join(" ");
      if (!/Talk ended because you left/.test(toast)) throw new Error(`Expected the "Talk ended" note, saw: ${toast}`);
    });
  }

  t("voicetalk", "talk with something typed in the box: the typed words stay", async ({ newPage }) => {
    const { a } = await pair();
    const page = await newPage("desktop");
    await page.addInitScript(FAKE);
    await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
    await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
    await page.fill("#gc-text", "my draft words");
    await page.click("#gc-form .vt-btn");
    await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
    await page.click('[data-vt="min"]');
    await page.evaluate(() => window.__say("Anchor, hello there"));
    await H.waitFor(async () => await mentions(a, "hello there"), { what: "the spoken words to arrive in the chat" });
    await H.waitFor(async () => (await page.inputValue("#gc-text")) === "my draft words", { what: "the typed draft to come back" });
  });

  // Phone fixes (Rob, Nov 26): spoken words never open the keyboard; Hang up on the small call bar ends the talk; the talk's captions can be switched off.
  for (const size of ["desktop", "phone"]) {
    t("voicetalk", `a spoken line does not put the cursor in the box (no keyboard in a call) (${size})`, async ({ newPage }) => {
      const { a } = await pair();
      const page = await newPage(size);
      await page.addInitScript(FAKE);
      await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
      await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
      await page.click("#gc-form .vt-btn");
      await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
      await page.waitForFunction(() => !!window.__sr, null, { timeout: 8000 }); // the pretend listener is on before anything is said
      await page.evaluate(() => window.__say("Anchor, keep the keyboard shut"));
      await H.waitFor(async () => await mentions(a, "keep the keyboard shut"), { what: "the spoken words to arrive" });
      await H.sleep(1200);
      const focused = await page.evaluate(() => document.activeElement && document.activeElement.id);
      if (focused === "gc-text") throw new Error("A spoken line put the cursor in the message box (the phone keyboard opens)");
    });
  }

  for (const size of ["desktop", "phone"]) {
    t("voicetalk", `Hang up on the small call bar ends the group talk (${size})`, async ({ newPage }) => {
      const { a } = await pair();
      const page = await newPage(size);
      await page.addInitScript(FAKE);
      await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
      await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
      await page.click("#gc-form .vt-btn");
      await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
      await page.click('[data-vt="min"]');
      await page.locator(".mc-end:visible").first().waitFor({ state: "visible", timeout: 8000 });
      await page.locator(".mc-end:visible").first().click();
      await H.waitFor(async () => (await page.locator(".vt").count()) === 0, { what: "the talk to end from the small call bar" });
      await H.waitFor(async () => (await page.locator(".mc-end:visible").count()) === 0, { what: "the small call bar to go" });
    });
  }

  t("voicetalk", "a Bot on the call that needs the owner's OK shows its card on the call, and Approve answers it there (phone)", async ({ newPage }) => {
    const { a } = await pair();
    const anchor = await H.botByName("Anchor");
    const item = { id: "w9", kind: "approval", botId: anchor.id, bot: "Anchor", title: "Run script: add-audio-key.sh", answerable: true, options: ["Approve", "Deny"], messageId: 99 };
    const posts = [];
    const page = await newPage("phone");
    await page.addInitScript(FAKE);
    await page.route("**/api/waiting", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ open: [item], others: [], parked: [], counts: { open: 1, others: 0, parked: 0 } }) }));
    await page.route(new RegExp(`/api/bots/${anchor.id}/messages$`), async (route) => { if (route.request().method() !== "POST") return route.fallback(); posts.push(JSON.parse(route.request().postData() || "{}")); await route.fulfill({ status: 200, contentType: "application/json", body: "{}" }); });
    await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
    await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
    await page.click("#gc-form .vt-btn");
    await page.locator('.vt [data-vt="wans"][data-k="0"]').waitFor({ state: "visible", timeout: 8000 });
    const box = await page.locator('.vt [data-vt="wans"][data-k="0"]').boundingBox();
    if (!box || box.height < 46) throw new Error(`Approve on the call is ${box && box.height}px tall (phone rule: 47)`);
    await page.click('.vt [data-vt="wans"][data-k="0"]');
    await H.waitFor(() => posts.find((p) => p.answer && p.answer.option === 0), { what: "the approval to be answered from the call" });
  });

  t("voicetalk", "the talk has a captions switch: off hides the words, and the choice is kept for the next talk", async ({ newPage }) => {
    const { a } = await pair();
    const page = await newPage("phone");
    await page.addInitScript(FAKE);
    await page.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
    await page.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
    await page.click("#gc-form .vt-btn");
    await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
    await page.waitForFunction(() => !!window.__sr, null, { timeout: 8000 });
    await page.evaluate(() => window.__say("Anchor, say something"));
    await page.locator(".vt .vc-cap .t").first().waitFor({ state: "visible", timeout: 8000 });
    await page.click('[data-vt="cc"]');
    if (await page.locator(".vt .vc-cap").isVisible()) throw new Error("The captions are still showing after Captions off");
    if ((await page.getAttribute('[data-vt="cc"]', "aria-pressed")) !== "false") throw new Error("The switch does not say it is off");
    await page.click('[data-vt="end"]');
    await H.waitFor(async () => (await page.locator(".vt").count()) === 0, { what: "the talk to end" });
    await page.click("#gc-form .vt-btn");
    await page.locator(".vt").waitFor({ state: "visible", timeout: 5000 });
    if (!(await page.locator(".vt.nocc").count())) throw new Error("The captions choice was not kept for the next talk");
    await page.click('[data-vt="cc"]'); // back on, so later checks start from the usual state
    await page.click('[data-vt="end"]');
  });

  // The call's hooks for the shell's call row exist, and the small always-on-top window is offered on a laptop only (never on a phone).
  for (const size of ["desktop", "phone"]) {
    t("voicetalk", `the call hooks exist and the pop-out is offered only on a laptop (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await page.goto(`${H.BASE}/`, { waitUntil: "load" });
      await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      const r = await page.evaluate(() => ({ hooks: ["onCallLevel", "bindCallLevel", "callMute", "callEnd", "callPopOut", "callPopped", "callBringBack", "callCanPopOut"].filter((k) => typeof MB[k] !== "function"), can: MB.callCanPopOut() }));
      if (r.hooks.length) throw new Error(`Missing call hooks: ${r.hooks.join(", ")}`);
      if (size === "phone" && r.can) throw new Error("The pop-out window is offered on a phone");
    });
  }

  // No call-bar label is cut ("..."), in English and Spanish, at normal and Larger text, before and after tapping the buttons: on the one-Bot call screen
  // (Mute, Captions, Hang up) and on the other call bar (group talk: Mute, Skip, Hang up). The state is shown by the icon and the pressed look, not by longer words.
  const labels = (page, root) => page.evaluate((r) => [...document.querySelectorAll(`${r} .vc-btn`)].map((b) => { const l = b.querySelector(".vc-lab"); return { lab: l.textContent, cut: l.scrollWidth > l.clientWidth, sw: l.scrollWidth, cw: l.clientWidth }; }), root);
  const noneCut = async (page, root, when) => {
    const bad = (await labels(page, root)).filter((x) => x.cut);
    if (bad.length) throw new Error(`${root} ${when}: cut label ${bad.map((x) => `"${x.lab}" ${x.sw}>${x.cw}`).join(", ")}`);
  };
  for (const lang of ["en", "es"]) for (const size of ["normal", "larger"]) {
    t("voicetalk", `no call-bar label is cut (${lang}, ${size} text, before and after tapping)`, async ({ newPage }) => {
      const init = ([l, z]) => { try { localStorage.setItem("mb-lang", l); if (z === "larger") localStorage.setItem("mb-text-size", "larger"); } catch {} };
      // The one-Bot call screen.
      const anchor = await H.botByName("Anchor");
      const p1 = await newPage("phone", { locale: lang === "es" ? "es-MX" : "en-US", permissions: ["microphone"] });
      await p1.addInitScript(init, [lang, size]);
      // The test browser has no microphone: a silent pretend one keeps the call screen open (without it the call ends and the bar is hidden).
      await p1.addInitScript(() => { navigator.mediaDevices.getUserMedia = async () => { const ac = new AudioContext(); return ac.createMediaStreamDestination().stream; }; });
      await p1.route("**/api/voice", async (route) => { const r = await route.fetch(); const j = await r.json(); for (const p of j.providers || []) if (p.id === j.provider) p.key = "app"; await route.fulfill({ response: r, json: j }); });
      await p1.route("**/api/voice/session", () => {}); // never answers: the screen stays on Connecting
      await H.openApp(p1);
      await p1.evaluate((id) => { MB.voice.call(id); }, anchor.id);
      await p1.locator(".vc-bar").waitFor({ timeout: 8000 });
      await H.sleep(500);
      await noneCut(p1, ".vc-bar", "call screen, before");
      await p1.locator('.vc-bar [data-vc="cc"]').click();
      await p1.locator('.vc-bar [data-vc="cc"][aria-pressed="false"]').waitFor({ timeout: 3000 });
      const cc = await p1.locator('.vc-bar [data-vc="cc"]').evaluate((b) => ({ lab: b.querySelector(".vc-lab").textContent, name: b.getAttribute("aria-label"), title: b.title }));
      if (cc.lab !== (lang === "es" ? "Subtítulos" : "Captions")) throw new Error(`the Captions label must stay "Captions" after a tap, it reads "${cc.lab}"`);
      if (!/off|desactivados/.test(cc.name) || !/off|desactivados/.test(cc.title)) throw new Error(`the full words belong in the hover name and the screen reader name: ${cc.name} / ${cc.title}`);
      await p1.locator('.vc-bar [data-vc="mute"]').click().catch(() => {});
      await H.sleep(300);
      await noneCut(p1, ".vc-bar", "call screen, after Captions and Mute");
      // The other call bar (group talk).
      const { a } = await pair();
      const p2 = await newPage("phone", { locale: lang === "es" ? "es-MX" : "en-US" });
      await p2.addInitScript(FAKE);
      await p2.addInitScript(init, [lang, size]);
      await p2.goto(`${H.BASE}/#view=group&id=${a}`, { waitUntil: "load" });
      await p2.locator("#gc-form .vt-btn:not([disabled])").waitFor({ state: "visible", timeout: 15000 });
      await p2.click("#gc-form .vt-btn");
      await p2.locator(".vt .vc-btn").first().waitFor({ state: "visible", timeout: 5000 });
      await noneCut(p2, ".vt", "talk bar, before");
      for (const k of ["mute", "stop"]) {
        const b = p2.locator(`.vt [data-vt="${k}"]`);
        if (await b.isEnabled()) await b.click();
        await H.sleep(200);
        await noneCut(p2, ".vt", `talk bar, after ${k}`);
      }
    });
  }
};
