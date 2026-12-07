// The Bot settings menu: "Delete" really deletes a (test) Bot. The rebase once passed the click as the id (`onClick: deleteBot`) and nothing noticed.
module.exports = (t, H) => {
  for (const size of ["desktop", "phone"]) {
    t("botdelete", `Bot settings menu: Delete asks, then deletes the Bot (${size})`, async ({ newPage }) => {
      const name = `Doomed ${String(Date.now() % 1000000)}`;
      const made = await H.api("POST", "/api/bots", { name, color: "#3f8f6b", shape: "bars" });
      if (!made.ok) throw new Error(`Could not make the test Bot: ${made.status}`);
      const id = made.body.id;
      try {
        const p = await newPage(size);
        await H.openApp(p);
        await H.openChat(p, name);
        await p.evaluate(() => document.getElementById("details-btn").click());
        await p.locator("#d-menu").waitFor({ state: "visible", timeout: 8000 });
        await H.botMenuItem(p, /^Delete$/);
        const d = p.getByRole("dialog");
        await d.waitFor({ state: "visible", timeout: 8000 });
        if (!(await d.innerText()).includes(`Delete ${name}?`)) throw new Error("The question should name the Bot");
        // Cancel keeps it.
        await d.getByRole("button", { name: "Cancel" }).click();
        await H.sleep(300);
        if (!(await H.api("GET", "/api/bots")).body.some((b) => b.id === id)) throw new Error("Cancel deleted the Bot");
        await H.botMenuItem(p, /^Delete$/);
        await d.waitFor({ state: "visible", timeout: 8000 });
        await d.getByRole("button", { name: "Delete" }).click();
        await H.waitFor(async () => !(await H.api("GET", "/api/bots")).body.some((b) => b.id === id), { what: "the Bot to be deleted" });
      } finally { await H.api("DELETE", `/api/bots/${id}`).catch(() => {}); }
    });
  }
};
