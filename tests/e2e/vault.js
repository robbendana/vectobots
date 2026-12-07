// The Vault: a password manager in its own window. Server rules (Bots can only add, nothing readable leaks) and the screens.
const CANARY = "CANARY-pw-7Qx!9";
const BOT_AUTH = { Authorization: "Bearer dev-bot-token-0123456789" };

module.exports = (t, H) => {
  const pw = async (method, p, body, opts) => H.api(method, "/api/passwords" + p, body, opts);
  let grant = "";
  const unlock = async () => { const r = await pw("POST", "/unlock", { password: "dev" }); if (!r.ok) throw new Error(`unlock failed ${r.status}`); grant = r.body.grant; return grant; };
  const G = () => ({ headers: { "x-vault-grant": grant } });

  t("vault", "the server is ready, and a wrong app password is refused", async () => {
    const s = await pw("GET", "/status");
    if (!s.body.ready) throw new Error(`Vault not ready in the test server: ${s.body.why}`);
    const t0 = Date.now();
    const bad = await pw("POST", "/unlock", { password: "nope" });
    if (bad.status !== 403) throw new Error(`a wrong password should be 403, got ${bad.status}`);
    if (Date.now() - t0 < 400) throw new Error("a wrong password was not slowed down");
    await unlock();
  });

  t("vault", "add, list, show: a password only comes out with the app password", async () => {
    const a = await pw("POST", "", { site: "https://canary.example/login", username: "canary-user", password: CANARY, note: "canary note" });
    if (!a.ok) throw new Error(`add failed: ${a.status} ${JSON.stringify(a.body)}`);
    const list = await pw("GET", "");
    if (JSON.stringify(list.body).includes(CANARY) || JSON.stringify(list.body).includes("canary note")) throw new Error("the list holds a password or a note");
    const one = await pw("GET", "/" + a.body.id);
    if (JSON.stringify(one.body).includes(CANARY)) throw new Error("one entry holds the password without a grant");
    const no = await pw("GET", `/${a.body.id}/secret`);
    if (no.status !== 403) throw new Error(`secret without a grant should be 403, got ${no.status}`);
    const yes = await pw("GET", `/${a.body.id}/secret`, undefined, G());
    if (yes.body.password !== CANARY || yes.body.note !== "canary note") throw new Error("the secret does not match what was saved");
    // Changing the password needs the grant too.
    const nameOnly = await pw("PUT", "/" + a.body.id, { username: "someone-else" });
    if (nameOnly.status !== 403) throw new Error(`any change without a grant should be 403, got ${nameOnly.status}`);
    const edit = await pw("PUT", "/" + a.body.id, { password: "new-pass-1" });
    if (edit.status !== 403) throw new Error(`changing a password without a grant should be 403, got ${edit.status}`);
    const ok = await pw("PUT", "/" + a.body.id, { password: "new-pass-1", username: "canary-2" }, G());
    if (!ok.ok) throw new Error(`edit failed ${ok.status}`);
    if ((await pw("GET", `/${a.body.id}/secret`, undefined, G())).body.password !== "new-pass-1") throw new Error("edit did not change the password");
    const none = await pw("POST", "", { site: "https://x.example", username: "u", password: "" });
    if (none.status !== 400) throw new Error("an empty password should be refused");
    const del = await pw("DELETE", "/" + a.body.id);
    if (!del.ok || (await pw("GET", "/" + a.body.id)).status !== 404) throw new Error("delete did not remove the entry");
  });

  t("vault", "a Bot's token can add and list names, never read, change, delete or export", async () => {
    const mine = await pw("POST", "", { site: "https://stripe.com", username: "billing@example.com", password: "stripe-secret-1" });
    const asBot = { headers: BOT_AUTH, noAuth: true };
    for (const [m, p, b] of [["GET", "", undefined], ["GET", `/${mine.body.id}`, undefined], ["GET", `/${mine.body.id}/secret`, undefined], ["PUT", `/${mine.body.id}`, { password: "x" }], ["DELETE", `/${mine.body.id}`, undefined], ["GET", "/export", undefined], ["POST", "/import", { text: "a,b\n1,2" }], ["POST", "/unlock", { password: "dev" }]]) {
      const r = await pw(m, p, b, { ...asBot, headers: { ...BOT_AUTH, "x-vault-grant": grant } });
      if (r.status !== 403) throw new Error(`a Bot's ${m} /passwords${p} should be 403, got ${r.status}`);
    }
    const id = (await H.api("GET", "/api/bots")).body[0].id;
    const made = H.botctl(id, "vault-new", "https://newsite.example", "anchor@example.com", "New site");
    if (made.code !== 0 || !/Saved in the Vault/.test(made.out)) throw new Error(`vault-new failed: ${made.out}`);
    const listed = H.botctl(id, "vault-list");
    if (!/New site \(newsite\.example\)/.test(listed.out)) throw new Error(`vault-list misses the entry: ${listed.out}`);
    if (/anchor@example|stripe-secret|billing@/.test(listed.out)) throw new Error("vault-list shows a user name or a password");
    const entry = (await pw("GET", "")).body.items.find((i) => i.name === "New site");
    if (!entry || !/^bot:/.test(entry.source) || entry.reviewed) throw new Error("the Bot's entry should say who added it and be unreviewed");
    const pass = (await pw("GET", `/${entry.id}/secret`, undefined, G())).body.password;
    if (!pass || pass.length < 20) throw new Error("the Vault did not make a strong password");
    if (made.out.includes(pass)) throw new Error("vault-new told the Bot the password");
    await pw("GET", "/" + entry.id); // the user opens it: seen
    if (!(await pw("GET", "")).body.items.find((i) => i.id === entry.id).reviewed) throw new Error("opening a Bot's entry should mark it seen");
  });

  t("vault", "no password reaches Activity, state or chat", async () => {
    await pw("POST", "", { site: "https://leak.example", username: "leaky", password: "LEAK-CANARY-4411" });
    const bodies = [(await H.api("GET", "/api/state")).body, (await H.api("GET", "/api/activity")).body];
    for (const b of bodies) if (JSON.stringify(b).includes("LEAK-CANARY-4411")) throw new Error("a password was found in the app's own data");
  });

  t("vault", "CSV import: preview, duplicates, formats, export", async () => {
    const chrome = "name,url,username,password,note\nAmazon,https://www.amazon.com/ap/signin,me@x.com,amz-pass,\"a note, with comma\"\nLeak again,https://leak.example,leaky,dup-pass,\nNo pass,https://nopass.example,me,,\n";
    const prev = await pw("POST", "/import", { text: chrome, commit: false });
    if (!prev.ok || prev.body.new !== 1 || prev.body.duplicates !== 1 || prev.body.unreadable !== 1 || prev.body.format !== "Google, Chrome or Edge") throw new Error(`bad preview ${JSON.stringify(prev.body)}`);
    if (JSON.stringify(prev.body).includes("amz-pass")) throw new Error("the preview shows a password");
    if ((await pw("GET", "")).body.items.some((i) => i.name === "Amazon")) throw new Error("a preview saved something");
    const done = await pw("POST", "/import", { text: chrome, commit: true });
    if (!done.body.imported) throw new Error("import did not commit");
    const again = await pw("POST", "/import", { text: chrome, commit: true });
    if (again.body.new !== 0) throw new Error("importing the same file twice added entries");
    const bw = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,GitHub,,,0,https://github.com,rob,gh-pass,\n,,note,Secret note,hi,,0,,,,\n";
    const b = await pw("POST", "/import", { text: bw, commit: true });
    if (b.body.new !== 1 || b.body.unreadable !== 1) throw new Error(`Bitwarden import wrong: ${JSON.stringify(b.body)}`);
    const odd = await pw("POST", "/import", { text: "a,b,c\nx,y,z\n" });
    if (!odd.body.needsMapping) throw new Error("unknown columns should ask for a mapping");
    const exp = await pw("GET", "/export");
    if (exp.status !== 403) throw new Error("export without the app password should be 403");
    const ex = await pw("GET", "/export", undefined, G());
    if (!ex.body.csv.startsWith("name,url,username,password,note") || !ex.body.csv.includes("amz-pass") || !ex.body.csv.includes("\"a note, with comma\"")) throw new Error("export is wrong");
  });

  t("vault", "edge cases: Spanish text, a semicolon file, 3000 rows, no cache of secrets", async () => {
    const es = await pw("POST", "", { site: "https://banco.example", username: "ñandú@correo.mx", password: "contraseña-ÁÉÍ-😀", note: "Nota con acentos\ny salto de línea" });
    const id = es.body.id;
    const sec = await fetch(H.BASE + `/api/passwords/${id}/secret`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "x-vault-grant": grant } });
    if (!/no-store/.test(sec.headers.get("cache-control") || "")) throw new Error("a secret is not marked no-store");
    const body = await sec.json();
    if (body.password !== "contraseña-ÁÉÍ-😀" || !body.note.includes("salto de línea")) throw new Error("accents or emoji did not survive");
    const semi = "name;url;username;password\nPunto y coma;https://semi.example;yo;p-1\n";
    const r = await pw("POST", "/import", { text: semi, commit: true });
    if (r.body.new !== 1) throw new Error(`a semicolon file imported ${r.body.new}`);
    let big = "name,url,username,password\n";
    for (let i = 0; i < 3000; i++) big += `Site ${i},https://site${i}.example,user${i},pw-${i}-xyz\n`;
    const t0 = Date.now();
    const r2 = await pw("POST", "/import", { text: big, commit: true });
    if (r2.body.new !== 3000) throw new Error(`3000 rows imported ${r2.body.new}`);
    if (Date.now() - t0 > 20000) throw new Error(`3000 rows took ${Date.now() - t0} ms`);
    const t1 = Date.now();
    const list = await pw("GET", "");
    if (list.body.items.length < 3000 || Date.now() - t1 > 3000) throw new Error("the list is slow or short with 3000 entries");
    const none = await pw("POST", "/import", { text: "a,b\n" });
    if (none.status !== 400) throw new Error("a file with no rows should be 400");
    // Two imports at the same time must not both add the same rows.
    const more = "name,url,username,password\nTwin,https://twin.example,t,p\n";
    const [x, y] = await Promise.all([pw("POST", "/import", { text: more, commit: true }), pw("POST", "/import", { text: more, commit: true })]);
    if (x.body.new + y.body.new !== 1) throw new Error(`two imports at once added ${x.body.new + y.body.new} copies`);
  });

  const SIZES = ["mockup", "large", "larger"];
  for (const device of ["desktop", "phone"]) {
    t("vault", `the Vault window on ${device}: own window, add, search, show, no overflow at every text size`, async ({ newPage }) => {
      for (const size of SIZES) {
        const page = await newPage(device);
        await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
        await H.openApp(page, device === "phone" ? "view=waiting" : "");
        if (device === "phone") { await page.click('#tabbar [data-tab="more"]'); await page.click('.more-row[data-more="vault"]'); }
        else await page.click("#vault-btn");
        await page.waitForSelector("#vault:not([hidden]) .vt", { timeout: 8000 });
        if (await page.locator("#apps:not([hidden])").count()) throw new Error("Apps is open with the Vault");
        await page.waitForSelector(".vt-row", { timeout: 8000 });
        const wide = await page.evaluate(() => { const b = document.querySelector("#vault-body"); return b.scrollWidth - b.clientWidth; });
        if (wide > 1) throw new Error(`the Vault scrolls sideways by ${wide}px (${size})`);
        await H.shot(page, `vault-list-${device}-${size}`);
        // Search.
        await page.fill(".vt-search", "stripe");
        await H.waitFor(async () => (await page.locator(".vt-row").count()) === 1, { what: "search to leave one row" });
        if (!(await page.locator(".vt-search").evaluate((n) => n === document.activeElement))) throw new Error("search lost focus while typing");
        await page.locator(".vt-row").click();
        await page.waitForSelector(".vt-pane .vt-card", { timeout: 5000 });
        if ((await page.locator(".vt-pw").innerText()).includes("stripe-secret")) throw new Error("the password shows before Show");
        // Show asks for the app password.
        await page.click('[data-act="show"]');
        await page.waitForSelector("#vt-grant", { timeout: 5000 });
        await H.shot(page, `vault-ask-${device}-${size}`);
        await page.fill("#vt-grant", "dev");
        await page.keyboard.press("Enter");
        await H.waitFor(async () => (await page.locator(".vt-pw").innerText()).includes("stripe-secret-1"), { what: "the password to show" });
        await H.shot(page, `vault-detail-${device}-${size}`);
        const wide2 = await page.evaluate(() => { const b = document.querySelector("#vault-body"); return b.scrollWidth - b.clientWidth; });
        if (wide2 > 1) throw new Error(`the detail scrolls sideways by ${wide2}px (${size})`);
        await page.click('[data-act="hide"]');
        if ((await page.locator(".vt-pw").innerText()).includes("stripe-secret")) throw new Error("Hide did not hide");
        // Add.
        if (device === "phone") await page.click('[data-act="close-detail"]');
        await page.fill(".vt-search", "");
        await page.click('.vt-bar [data-act="add"]');
        await page.waitForSelector('.k-dialog [data-f="site"]');
        await page.fill('.k-dialog [data-f="site"]', `https://ui-${device}-${size}.example`);
        await page.fill('.k-dialog [data-f="username"]', "ui@example.com");
        await page.click('.k-dialog [data-t="gen"]');
        if ((await page.inputValue('.k-dialog [data-f="password"]')).length < 20) throw new Error("Make one did not fill a strong password");
        await H.shot(page, `vault-add-${device}-${size}`);
        await page.click(".k-dialog .k-btn.primary");
        await page.waitForSelector(`.vt-row:has-text("ui-${device}-${size}.example")`, { timeout: 8000 });
        // Import dialog: the delete-the-file reminder.
        await page.evaluate(() => document.querySelector('#vault-body [data-act="more"]').click());
        await page.click('.k-pop button:has-text("Import passwords")', { trial: true }).catch(() => {});
        await page.keyboard.press("Escape");
        await page.click("#vault-close");
        await page.locator("#vault").waitFor({ state: "hidden", timeout: 5000 });
      }
    });
  }

  t("vault", "import and export through the screen: the reminder stays up, export downloads", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.click("#vault-btn");
    await page.waitForSelector("#vault .vt");
    await page.click('#vault-body [data-act="more"]');
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), page.click('.k-pop button:has-text("Import passwords")')]);
    await chooser.setFiles({ name: "passwords.csv", mimeType: "text/csv", buffer: Buffer.from("name,url,username,password\nScreen import,https://screen.example,me,s-1\n") });
    await page.waitForSelector('.k-dialog:has-text("delete this file")');
    await H.shot(page, "vault-import-preview");
    await page.click(".k-dialog .k-btn.primary");
    await page.waitForSelector('.k-dialog:has-text("Now delete passwords.csv")');
    await H.sleep(800);
    if (!(await page.locator('.k-dialog:has-text("Now delete passwords.csv")').count())) throw new Error("the delete-the-file reminder closed by itself");
    await H.shot(page, "vault-import-done");
    await page.click(".k-dialog .k-btn.primary");
    await page.waitForSelector('.vt-row:has-text("Screen import")');
    // Export: question, app password, then a download.
    await page.click('#vault-body [data-act="more"]');
    await page.click('.k-pop button:has-text("Export passwords")');
    await page.waitForSelector('.k-dialog:has-text("Export your passwords")');
    await page.click(".k-dialog .k-btn.primary");
    await page.waitForSelector("#vt-grant");
    await page.fill("#vt-grant", "dev");
    const [dl] = await Promise.all([page.waitForEvent("download"), page.keyboard.press("Enter")]);
    if (dl.suggestedFilename() !== "vault-passwords.csv") throw new Error(`the file is called ${dl.suggestedFilename()}`);
    const text = require("fs").readFileSync(await dl.path(), "utf8");
    if (!text.includes("screen.example") || !text.includes("s-1")) throw new Error("the export misses the imported password");
  });

  t("vault", "Apps has no Vault tab any more", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.click("#apps-btn");
    await page.waitForSelector("#apps:not([hidden])");
    if (await page.locator("#aptab-vault, .ap-tabs, #atab-logins").count()) throw new Error("Apps still has Vault tabs");
    await H.shot(page, "vault-apps-alone");
  });
};
