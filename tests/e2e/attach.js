// Attach a file in a group chat, a Huddle and a Sprint (one shared paperclip, chips and send), at laptop and phone size.
// The file is kept when picked, shows as a chip, and goes out with the message. Also checks that every chat box has the same shape
// (the 1:1 box, group chat, Huddle, Sprint): one .composer with a paperclip, a mic and Send, buttons the shared size.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  const SURFACES = [
    { name: "group chat", api: "groups", view: "group", text: "#gc-text", form: "#gc-form", lead: true },
    { name: "Huddle", api: "huddles", view: "huddle", text: "#hd-text", form: "#hd-form", lead: true },
    { name: "Sprint", api: "rooms", view: "room", text: ".rm-tell textarea", form: ".rm-tell", lead: false },
  ];
  async function make(s) {
    for (const n of ["Scout", "Muse"]) if (!(await H.botByName(n))) await H.api("POST", "/api/bots", { name: n });
    const [anchor, scout] = await Promise.all(["Anchor", "Scout"].map((n) => H.botByName(n)));
    const name = `Attach ${s.api} ${Date.now() % 100000}`;
    const body = { name, lead: anchor.id, members: [anchor.id, scout.id] };
    if (s.api === "rooms") Object.assign(body, { goal: "Check attach", budgetUsd: 3 });
    const r = await H.api("POST", `/api/${s.api}`, body);
    if (!r.ok) throw new Error(`Creating the ${s.name} failed: ${r.status} ${JSON.stringify(r.body)}`);
    return r.body.id;
  }
  for (const size of ["laptop", "phone"]) {
    for (const s of SURFACES) {
      t("attach", `${s.name}: pick a file, see the chip, send it with the message (${size})`, async ({ newPage }) => {
        const id = await make(s);
        const p = await newPage(size);
        await H.openApp(p, `view=${s.view}&id=${id}`);
        await p.waitForSelector(s.text, { state: "visible", timeout: 15000 });
        // One shape everywhere: a .composer with a paperclip, a mic and Send, all the shared button height.
        const box = p.locator(`${s.form}`).first();
        const shape = await box.evaluate((f) => ({ cls: f.classList.contains("composer"), clip: !!f.querySelector("[data-att-add]"), mic: !!f.querySelector(".composer-mic"), send: !!f.querySelector(".send"),
          h: ["[data-att-add]", ".composer-mic", ".send"].map((q) => Math.round(f.querySelector(q).getBoundingClientRect().height)) }));
        if (!shape.cls || !shape.clip || !shape.mic || !shape.send) throw new Error(`The ${s.name} box is not the shared box: ${JSON.stringify(shape)}`);
        const want = size === "phone" ? 40 : 32;
        if (shape.h.some((h) => h < want - 2 || h > 48)) throw new Error(`${s.name} buttons are ${shape.h} px high, expected about ${want}`);
        const file = path.join(os.tmpdir(), `attach-${H.PORT}-${size}.txt`);
        fs.writeFileSync(file, "hello from the attach check");
        const [chooser] = await Promise.all([p.waitForEvent("filechooser", { timeout: 5000 }).catch(() => null), p.locator(`${s.form} [data-att-add]`).first().click()]);
        if (!chooser) throw new Error("The paperclip did not open a file picker");
        await chooser.setFiles(file);
        await p.waitForSelector(".att-chip:not(.att-busy)", { timeout: 10000 });
        await H.shot(p, `attach-${s.api}-chip`);
        await p.fill(s.text, "Please read this");
        await p.locator(`${s.form} .send`).first().click();
        // The message carries the path, the chips are gone, and the file is in the Library.
        await H.waitFor(async () => (await p.locator(".att-chip").count()) === 0, { what: "the chips to clear" });
        const files = (await H.api("GET", "/api/files")).body || [];
        const mine = files.find((f) => f.path.startsWith(`inbox/${s.view === "room" ? "sprint" : s.view}-${id}/`));
        if (!mine) throw new Error("The file is not in the Library");
        // The sent file shows as a file card in the chat (the Library's own chip once the files are known), and the raw line is gone.
        if (s.view === "room") { await p.locator('[data-rm="sub"][data-sub="chat"]').click(); if (await p.locator("body").innerText().then((x) => x.includes("[Attached"))) throw new Error("The raw attached line shows on the sprint page"); }
        await p.waitForSelector(".mbf-chip, .att-card", { timeout: 15000 });
        const shown = await p.locator("body").innerText();
        if (shown.includes("[Attached")) throw new Error("The raw attached line shows in the chat");
        // Drag and drop: a dropped file lands in the same box as a chip.
        if (size === "laptop") {
          await p.evaluate(() => { const dt = new DataTransfer(); dt.items.add(new File(["dropped"], "dropped.txt", { type: "text/plain" })); const t = document.querySelector("form[data-att-form]"); t.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: dt })); t.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt })); });
          await p.waitForSelector(".att-chip:not(.att-busy)", { timeout: 10000 });
        }
        // No place in the app prints the raw line: the chat, the side list, an older Huddle question.
        const flat = await p.evaluate(() => document.body.innerText + [...document.querySelectorAll("[title],[aria-label]")].map((e) => e.title + e.getAttribute("aria-label")).join(" "));
        if (flat.includes("[Attached")) throw new Error("The raw attached line shows somewhere in the app");
        if (s.view === "huddle") {
          // A second question collapses the first into a row: it must show the words, not the path line.
          await H.waitFor(async () => ((await H.api("GET", `/api/huddles/${id}`)).body.asks || []).some((a) => a.state === "ready"), { timeout: 40000, what: "the first answer" });
          await H.api("POST", `/api/huddles/${id}/ask`, { text: "A second question" });
          await H.openApp(p, `view=huddle&id=${id}`);
          await p.waitForSelector(".hd-oldt", { timeout: 15000 });
          const old = await p.locator(".hd-oldt").allInnerTexts();
          if (old.some((t) => t.includes("[Attached"))) throw new Error(`An older question shows the raw line: ${old}`);
        }
        if (s.view === "group") {
          await H.waitFor(async () => ((await H.api("GET", `/api/groups/${id}`)).body.messages || []).some((m) => m.text.includes(mine.path)), { what: "the group message to name the file" });
        }
        await H.api("PATCH", `/api/${s.api}/${id}`, { status: s.api === "rooms" ? "done" : "archived" }).catch(() => {});
      });
    }
  }
  t("attach", "a file alone can be sent in a group chat; a chat's file is refused in another chat", async () => {
    const [g1, g2] = [await make(SURFACES[0]), await make(SURFACES[0])];
    const up = await fetch(`${H.BASE}/api/groups/${g1}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": "a.txt" }, body: "abc" });
    const f = await up.json();
    if (up.status !== 201) throw new Error(`upload ${up.status}`);
    const bad = await H.api("POST", `/api/groups/${g2}/messages`, { text: "x", files: [f.id] });
    if (bad.status !== 400) throw new Error(`a file of another chat was accepted (${bad.status})`);
    const ok = await H.api("POST", `/api/groups/${g1}/messages`, { text: "", files: [f.id] });
    if (!ok.ok) throw new Error(`a file alone was refused: ${JSON.stringify(ok.body)}`);
  });

  // A long paste in a box that asks for it (VectoCode chat) becomes a text file with all of the text; a short paste stays in the box.
  t("attach", "a long paste becomes a whole text file, a short one stays typed", async ({ newPage }) => {
    const id = await make(SURFACES[0]);
    const p = await newPage("laptop");
    await H.openApp(p, `view=group&id=${id}`);
    await p.waitForSelector("#gc-text", { state: "visible", timeout: 15000 });
    await p.evaluate(() => document.querySelector("#gc-form").setAttribute("data-att-paste", ""));
    const paste = (text) => p.evaluate((txt) => { const dt = new DataTransfer(); dt.setData("text/plain", txt); const ta = document.querySelector("#gc-text"); ta.focus(); ta.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); }, text);
    await paste("short note");
    if ((await p.locator(".att-chip").count()) !== 0) throw new Error("A short paste became a file");
    const long = Array.from({ length: 800 }, (_, i) => `line ${i} of a long paste`).join("\n");
    await paste(long);
    await p.waitForSelector(".att-chip:not(.att-busy)", { timeout: 10000 });
    const name = await p.locator(".att-chip .att-name").first().innerText();
    if (!/^pasted-\d{8}-\d{6}\.txt$/.test(name)) throw new Error(`Unexpected name ${name}`);
    if ((await p.inputValue("#gc-text")).length > 20) throw new Error("The long paste also landed in the box");
    const files = (await H.api("GET", "/api/files")).body || [];
    const mine = files.find((f) => f.name === name);
    if (!mine) throw new Error("The pasted file is not in the Library");
    const got = await p.evaluate(async (fid) => (await fetch(`/api/files/${fid}`)).text(), mine.id);
    if (got !== long) throw new Error(`The file is not the whole paste (${got.length} of ${long.length})`);
  });
};
