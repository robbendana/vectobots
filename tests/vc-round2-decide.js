// Round 2: the To decide list with action cards from Bots (merge, undo, go back, deploy, plain change, one it does not know).
// The real app from a running dev server (SHOTS_PORT, default 3177) with the pretend VectoCode routes.
//   node tests/vc-round2-decide.js [outdir]     (env SIZES=mockup,large,larger, SKIPSHOTS=1)
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const vcMock = require("./fixtures/vc-mock"), hoodMock = require("./fixtures/vc-hood-mock");
const PORT = process.env.SHOTS_PORT || "3177", BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/round2";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const SIZES = process.env.SIZES ? process.env.SIZES.split(",") : ["mockup", "large", "larger"];

function cards(builder, now) {
  const base = { project_id: "p1", summary: "", built_by: builder, files: [], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 600000 };
  return [
    { ...base, id: "am", kind: "merge", title: "Merge the Book a call button", summary: "Checks pass and the Reviewer read it.", action: { type: "merge", args: { n: 12, method: "squash" } } },
    { ...base, id: "ar", kind: "revert", title: "Undo the darker hero", summary: "People found it hard to read.", action: { type: "revert", args: { sha: "a1b2c3d4e5f6a7b8" } } },
    { ...base, id: "ag", kind: "rollback", title: "Go back to Friday's version", summary: "The new header broke the booking link.", action: { type: "rollback", args: { history_id: "h2" } } },
    { ...base, id: "ad", kind: "deploy", title: "Send the site out", summary: "Everything you approved is in.", action: { type: "deploy", args: { target: "github" } } },
    { ...base, id: "af", kind: "merge", title: "Merge the footer fix", action: { type: "merge", args: { n: 8, method: "rebase" } } },
    { ...base, id: "ax", kind: "change", title: "Add the Book a call button", summary: "The button, its look and a small New icon.", files: [{ path: "index.html", added: 2, removed: 1 }], action: null },
    // A command a Bot asked to run: the card is drawn from the server's facts (the exact command, the keys by plain name), the reason is the Bot's.
    { ...base, id: "ac", kind: "run", title: "Run: npm run voice -- --intro", action: { type: "run", args: { cmd: "npm run voice -- --intro", keys: ["FISH_AUDIO_API_KEY"], why: "To make the intro voice for the Book a call page.", bot: builder } } },
    // A command that uses a key for the code home: the server says once_only, so the card offers only "Just this once".
    { ...base, id: "ao", kind: "run", title: "Run: git push origin main", action: { type: "run", args: { cmd: "git push origin main", keys: ["GITHUB_TOKEN"], why: "To publish the page.", bot: builder } } },
    { ...base, id: "au", kind: "deploy", title: "Wipe the server", summary: "Free up some room.", action: { type: "force-push", args: { branch: "main" } } },
  ];
}

async function open(browser, size, text, theme, lang) {
  const vp = size === "phone" ? { width: 412, height: 915 } : size === "tall" ? { width: 1280, height: 900 } : { width: 1280, height: 633 };
  const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: +process.env.DSF || 1, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => { errors.push(e.message); console.log("PAGE ERROR", e.message); });
  await page.addInitScript(([t, th, lg]) => { try { if (!sessionStorage.getItem("seeded")) { localStorage.clear(); localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); if (lg) localStorage.setItem("mb-lang", lg); sessionStorage.setItem("seeded", "1"); } } catch {} }, [text, theme, lang || ""]);
  await page.goto(BASE + "/");
  await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
  const bots = (await (await page.request.get(BASE + "/api/bots")).json()).map((b) => ({ id: b.id, name: b.name, color: b.color, shape: b.shape }));
  const m = await vcMock.install(page, { bots });
  m.state.decisions = [...cards(m.state.roles.builder[0], Date.now()), ...m.state.decisions.filter((d) => d.status !== "pending")];
  // Approving "af" fails the way the server would: the card stays pending and the sentence says why.
  await page.route(/\/api\/vc\/decisions\/af\/approve$/, (r) => r.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ error: "Checks are failing: tests." }) }));
  await hoodMock.install(page, {});
  await page.goto(BASE + "/#view=code&id=p1"); await page.reload();
  await page.waitForSelector(".vx-top", { timeout: 15000 });
  if (await page.locator(".fr-skip").count()) { await page.click(".fr-skip"); await page.waitForTimeout(500); }
  if (size === "phone") await page.click('.vx-sw[data-pane="art"]').catch(() => {});
  await page.waitForSelector(".vx-dec");
  if (text !== "mockup") await page.evaluate((t) => document.documentElement.setAttribute("data-text", t), text);
  await page.waitForTimeout(500);
  return { ctx, page, m, errors };
}
// Anything off the scale, too small to tap, cut or scrolling sideways, inside the Artifacts pane.
async function audit(page, label) {
  const bad = await page.evaluate(() => {
    const out = [], rem = parseFloat(getComputedStyle(document.documentElement).fontSize), sc = [12, 13, 14, 16, 18, 20, 24, 30].map((x) => x / 16);
    const host = document.querySelector(".vx-abody");
    if (document.documentElement.scrollWidth > innerWidth + 1) out.push("page scrolls sideways");
    host.querySelectorAll("*").forEach((e) => {
      const cs = getComputedStyle(e);
      if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) {
        const r = parseFloat(cs.fontSize) / rem; if (!/code|mono/i.test(cs.fontFamily) && !sc.some((x) => Math.abs(x - r) < .006)) out.push(`size ${r.toFixed(3)} ${e.className || e.tagName}`);
        if (![400, 600, 700].includes(+cs.fontWeight)) out.push(`weight ${cs.fontWeight} ${e.className}`);
      }
      if (e.matches("button, input, textarea, a") ) { const b = e.getBoundingClientRect(), min = innerWidth <= 760 ? 47.5 : 43.5; if (b.width && Math.max(b.height, parseFloat(getComputedStyle(e, "::after").height) || 0) < min) out.push(`tap ${Math.round(b.height)} ${e.className || e.tagName}: ${(e.textContent || "").trim().slice(0, 16)}`); }
      if (e.matches(".mb-btn") && e.scrollWidth > e.clientWidth + 1) out.push("button cut: " + e.textContent.trim());
      if (e.matches(".mb-btn") && e.getBoundingClientRect().height > 80) out.push("button wraps: " + e.textContent.trim());
      const b = e.getBoundingClientRect(), hb = host.getBoundingClientRect(); if (b.width && (b.right > hb.right + 1 || b.left < hb.left - 1)) out.push(`outside the pane ${e.tagName}.${e.className} ${(e.textContent || "").trim().slice(0, 12)}`);
    });
    return [...new Set(out)];
  });
  if (bad.length) console.log(`  ISSUES ${label}: ${bad.join(" | ")}`);
  return bad.length;
}
const shoot = async (page, name) => page.screenshot({ path: path.join(OUT, `${name}.png`) });
const cardShot = async (page, id, name) => { await page.locator(`.vx-dec[data-did="${id}"]`).scrollIntoViewIfNeeded(); await page.waitForTimeout(150); await shoot(page, name); };

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  let issues = 0;
  if (!process.env.SKIPSHOTS && !process.env.RUNONLY) for (const size of ["phone", "laptop"]) for (const text of SIZES) for (const theme of ["light", "dark"]) {
    if (theme === "dark" && text !== "larger") continue;
    const { ctx, page } = await open(browser, size, text, theme);
    const tag = `${size}-${text}-${theme}`;
    issues += await audit(page, `decide ${tag}`);
    await page.locator(".vx-abody").evaluate((e) => (e.scrollTop = 0)); await shoot(page, `decide-list-${tag}`);
    await page.click('[data-vc="approve"][data-did="am"]'); await page.waitForSelector(".vx-confirm");
    issues += await audit(page, `decide-confirm ${tag}`); await cardShot(page, "am", `decide-confirm-${tag}`);
    await page.click('[data-vc="approve-no"]');
    await page.click('[data-vc="approve"][data-did="af"]'); await page.click('[data-vc="approve-yes"][data-did="af"]'); await page.waitForSelector('.vx-dec[data-did="af"] .vx-err');
    issues += await audit(page, `decide-error ${tag}`); await cardShot(page, "af", `decide-error-${tag}`);
    await page.locator('.vx-dec[data-did="au"]').scrollIntoViewIfNeeded(); await shoot(page, `decide-unknown-${tag}`);
    await page.close(); await ctx.close();
  }

  // ---- the Run card with its three choices: phone light, laptop light, phone Spanish (env RUNONLY=1 takes just these)
  if (!process.env.SKIPSHOTS) for (const [size, lang] of [["phone", ""], ["tall", ""], ["phone", "es"]]) {
    let o; for (let i = 0; i < 3 && !o; i++) o = await open(browser, size, "mockup", "light", lang).catch((e) => { console.log("  retry:", String(e.message).split("\n")[0]); return null; });   // the dev server is sometimes slow to answer
    const { ctx, page } = o;
    await page.waitForSelector('.vx-dec[data-did="ac"] .vx-cmd');
    issues += await audit(page, `run card ${size} ${lang || "en"}`);
    await cardShot(page, "ac", `run-card-${size === "tall" ? "laptop" : size}-light${lang ? "-" + lang : ""}`);
    // The card for a command that uses a code-home key: one choice only.
    await page.waitForSelector('.vx-dec[data-did="ao"] .vx-cmd');
    issues += await audit(page, `run card host key ${size} ${lang || "en"}`);
    await cardShot(page, "ao", `run-card-host-key-${size === "tall" ? "laptop" : size}-light${lang ? "-" + lang : ""}`);
    await ctx.close();
  }

  // ---- behaviour (laptop, normal text)
  const { ctx, page, m, errors } = await open(browser, "laptop", "mockup", "light");
  const will = async (id) => (await page.locator(`.vx-dec[data-did="${id}"] .vx-willt`).innerText());
  ok(/Merge proposal #12 into the main line, as one step\./.test(await will("am")), `merge card says what it does (${await will("am")})`);
  ok(/Undo the change a1b2c3d by adding a new step/.test(await will("ar")), "undo card names the short change id");
  ok(/Go back to the GitHub version from/.test(await will("ag")), `go back card names the version (${(await will("ag")).slice(0, 60)})`);
  ok(/new branch on GitHub/.test(await will("ad")), "deploy card says GitHub branch");
  ok((await page.locator('.vx-dec[data-did="ax"] .vx-will').count()) === 0, "a plain change card has no action block");
  ok((await page.locator('.vx-dec[data-did="am"] .vx-rs').first().innerText()).includes("Merge"), "the meta line names the kind");
  ok((await page.locator('.vx-dec[data-did="am"]').innerText()).includes("Proposed by"), "the card names which Bot proposed it");
  ok(await page.locator('[data-vc="approve"][data-did="au"]').isDisabled(), "an action this screen does not know cannot be approved");
  ok(/does not know how to do/.test(await will("au")), "the unknown action says so plainly");
  // one tap opens a confirm that names the action; nothing is sent until the second tap
  const before = m.calls.filter((c) => /approve/.test(c[1])).length;
  await page.click('[data-vc="approve"][data-did="am"]');
  const cf = await page.locator(".vx-confirm").innerText();
  ok(/Merge proposal #12\?/.test(cf) && /Yes, merge #12/.test(cf), "approve opens a confirm that names the merge");
  ok(m.calls.filter((c) => /approve/.test(c[1])).length === before, "nothing was sent by the first tap");
  await page.click('[data-vc="approve-no"]'); ok((await page.locator(".vx-confirm").count()) === 0, "Cancel closes the confirm");
  await page.click('[data-vc="approve"][data-did="ar"]');
  ok(/Yes, undo a1b2c3d/.test(await page.locator(".vx-confirm").innerText()), "undo confirm names the change");
  await page.click('[data-vc="approve"][data-did="ag"]');
  ok((await page.locator(".vx-confirm").count()) === 1 && /Yes, go back/.test(await page.locator(".vx-confirm").innerText()), "only one confirm is open at a time");
  await page.click('[data-vc="approve-yes"][data-did="ag"]'); await page.waitForTimeout(500);
  ok(m.calls.some((c) => c[0] === "POST" && c[1] === "decisions/ag/approve"), "the second tap approves");
  ok((await page.locator('.vx-dec[data-did="ag"]').count()) === 0, "an approved card leaves the list");
  await page.click('[data-vc="approve"][data-did="af"]'); await page.click('[data-vc="approve-yes"][data-did="af"]'); await page.waitForSelector('.vx-dec[data-did="af"] .vx-err');
  ok(/Checks are failing: tests\./.test(await page.locator('.vx-dec[data-did="af"] .vx-err').innerText()), "a refused approve shows the sentence");
  ok((await page.locator('.vx-dec[data-did="af"]').count()) === 1 && (await page.locator('[data-vc="approve"][data-did="af"]').count()) === 1, "the refused card stays pending");
  // a plain change still approves in one tap, with no confirm
  await page.click('[data-vc="approve"][data-did="ax"]'); await page.waitForTimeout(400);
  ok(m.calls.some((c) => c[1] === "decisions/ax/approve") && (await page.locator(".vx-confirm").count()) === 0, "a plain change still approves in one tap");
  // Ask for changes and Reject still work on an action card
  await page.click('[data-vc="ask"][data-did="ad"]');
  ok((await page.locator("textarea.vx-note").count()) === 1 && (await page.locator('.vx-confirm').count()) === 0, "Ask for changes works on an action card");
  // the Run card: the server's facts, three choices with Today as the one main button, and Reject
  const rc = page.locator('.vx-dec[data-did="ac"]');
  const rtext = await rc.innerText();
  ok(/npm run voice -- --intro/.test(await rc.locator("pre.vx-cmd").innerText()), "the exact command is in a code block");
  ok(/your Fish Audio key/.test(rtext) && /Asked by/.test(rtext), "the keys are named in plain words and who asked is shown");
  ok(/says/.test(rtext) && /To make the intro voice/.test(rtext), "the Bot's reason is shown as the Bot's words");
  ok(!/FISH_AUDIO_API_KEY|secret|variable|environment|shell|repo\b/i.test(rtext), "no developer words on the card");
  ok((await rc.locator(".mb-btn").allInnerTexts()).join("|") === "Just this once|Today|Always for this project|Reject", `three choices and Reject (${(await rc.locator(".mb-btn").allInnerTexts()).join("|")})`);
  ok((await rc.locator(".mb-btn.primary").count()) === 1 && /Today/.test(await rc.locator(".mb-btn.primary").innerText()), "Today is the one main button");
  ok((await rc.locator('[data-vc="approve"]').count()) === 0, "there is no plain Approve on a run card");
  await page.click('[data-vc="approve-run"][data-did="ac"][data-mode="today"]'); await page.waitForTimeout(500);
  // the card says what the Bot sees, in the server's wording (EN), and a host key gets one choice only
  ok(/Keys are hidden in what it prints\. Allow only commands you trust\./.test(rtext) && !/every key hidden/.test(rtext), "the card does not claim every key is hidden");
  const oc = page.locator('.vx-dec[data-did="ao"]');
  ok((await oc.locator(".mb-btn").allInnerTexts()).join("|") === "Just this once|Reject", `a code-home key offers only Just this once (${(await oc.locator(".mb-btn").allInnerTexts()).join("|")})`);
  ok(/only be allowed just this once/.test(await oc.innerText()) && (await oc.locator('[data-mode="today"], [data-mode="always"]').count()) === 0, "and says why in plain words");
  const sent = m.calls.find((c) => c[1] === "decisions/ac/approve");
  ok(sent && sent[2].mode === "today" && Number.isInteger(sent[2].offset), `Today is sent as mode and the owner's offset (${JSON.stringify(sent && sent[2])})`);
  ok((await page.locator('.vx-dec[data-did="ac"]').count()) === 0, "an approved run card leaves the list");
  ok(errors.length === 0, "no page errors");
  await ctx.close();
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all behaviour checks passed", "| screens with issues:", issues);
  process.exit(fails ? 1 : 0);
})();
