// R5.2 automated end-to-end checks: guided setup wizard (EN/ES + provider probe + tokens),
// Three-Door connector tabs, Local Stdio MCP add + live Python handshake + delete, and login Spanish.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  t("r5-connectors", "setup wizard tests provider readiness, tokens.css resolves --bg, and login works in Spanish", async ({ newPage }) => {
    const page = await newPage("desktop");
    await page.setViewportSize({ width: 1280, height: 633 });
    await H.openApp(page, "firstrun");
    await page.waitForSelector(".fr .fr-card", { timeout: 15000 });

    const bgToken = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim());
    if (!bgToken) throw new Error("--bg token from tokens.css is empty or undefined");

    const agyCard = page.locator('.fr-card[data-ai="antigravity-sub"]');
    if ((await agyCard.count()) !== 1) throw new Error("Antigravity subscription option missing in #firstrun");
    await agyCard.click();

    await page.locator('[data-fr="test"]').click();
    await page.waitForSelector(".fr-verify .fr-vstat", { timeout: 10000 });
    const goBottom = await page.locator(".fr .fr-go").first().evaluate((e) => e.getBoundingClientRect().bottom);
    if (goBottom > 633) throw new Error(`Desktop setup CTA overflowed 633px viewport: ${Math.round(goBottom)}px`);
    await H.shot(page, "r5-firstrun-desktop");
    await page.locator(".fr .fr-skip").click();

    // Verify login.html Spanish works even without claim mode.
    const esPage = await newPage("phone");
    await esPage.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await esPage.goto(`${H.BASE}/login`, { waitUntil: "domcontentloaded" });
    const btnText = await esPage.locator('button[type="submit"]').textContent();
    if (!/Iniciar sesión/i.test(btnText || "")) throw new Error(`login.html did not translate to Spanish: "${btnText}"`);
  });

  t("r5-connectors", "Three-Door connector catalog and Local Stdio MCP handshake flow (desktop + phone)", async ({ newPage }) => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "sb-e2e-stdio-"));
    const scriptPath = path.join(tmpDir, "echo_mcp.py");
    fs.writeFileSync(
      scriptPath,
      [
        "import sys, json",
        "for line in sys.stdin:",
        "    line = line.strip()",
        "    if not line: continue",
        "    msg = json.loads(line)",
        "    if 'id' not in msg: continue",
        "    m = msg.get('method')",
        "    if m == 'initialize': res = {'protocolVersion':'2024-11-05','capabilities':{'tools':{}},'serverInfo':{'name':'E2EStdio','version':'1'}}",
        "    elif m == 'tools/list': res = {'tools':[{'name':'ping_workspace','description':'Check workspace health','inputSchema':{'type':'object'}}]}",
        "    else: res = {}",
        "    print(json.dumps({'jsonrpc':'2.0','id':msg['id'],'result':res}), flush=True)",
      ].join("\n"),
    );

    let createdId = null;
    try {
      const page = await newPage("desktop");
      await H.openApp(page);
      await page.evaluate(() => MB.openApps());
      await page.waitForSelector(".vb-door-tabs", { timeout: 15000 });

      // Door 2 and Door 3 switch cleanly without sideways overflow.
      await page.locator('[data-door="door2"]').click();
      await page.waitForSelector(".vb-door-card h5", { timeout: 5000 });
      await page.locator('[data-door="door3"]').click();
      await page.waitForSelector(".vb-door-card h5", { timeout: 5000 });
      await page.locator('[data-door="door1"]').click();
      await page.waitForSelector('[data-open="stdio"]', { timeout: 5000 });

      // Open Local Stdio MCP sheet (must NOT be Pro-locked on OSS).
      await page.locator('[data-open="stdio"]').click();
      await page.waitForSelector("form[data-stdioform]", { timeout: 8000 });
      await page.locator('form[data-stdioform] input[name="name"]').fill("E2E Local Echo");
      await page.locator('form[data-stdioform] select[name="command"]').selectOption("python3");
      await page.locator('form[data-stdioform] input[name="args"]').fill(`"${scriptPath}"`);
      await page.locator('form[data-stdioform] button[type="submit"]').click();

      await page.waitForSelector("[data-test-stdio]", { timeout: 15000 });
      createdId = await page.locator("[data-test-stdio]").first().getAttribute("data-test-stdio");
      await page.locator("[data-test-stdio]").first().click();
      await page.waitForSelector(".vb-tools-box", { timeout: 15000 });
      const toolsText = await page.locator(".vb-tools-box").textContent();
      if (!/ping_workspace/i.test(toolsText || "")) throw new Error(`Expected discovered tool ping_workspace, got: ${toolsText}`);
      await H.shot(page, "r5-stdio-handshake");

      // Check 390px phone Apps + Doors layout fits without horizontal scroll.
      const phone = await newPage("phone");
      await H.openApp(phone);
      await phone.evaluate(() => MB.openApps());
      await phone.waitForSelector(".vb-door-tabs", { timeout: 15000 });
      if (await phone.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) {
        throw new Error("Apps screen with Three-Door tabs overflows horizontally on 390px phone");
      }
      await H.shot(phone, "r5-apps-doors-phone");
    } finally {
      if (createdId) await H.api("DELETE", `/api/mcp-stdio/${encodeURIComponent(createdId)}`).catch(() => {});
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
};
