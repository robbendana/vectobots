// The Blocks faces: the mood on a Bot's face comes from what the web knows (Faces.moodOf behind MB.moodOf), the same in every place
// the Bot appears, and small faces in lists carry "in-list".
module.exports = (t, H) => {
  const cell = (page, id) => page.locator(`#bot-list .bot-row[data-id="${id}"] .fw`).first();
  const hasState = (page, id, state) => cell(page, id).evaluate((el, s) => el.classList.contains(s), state).catch(() => false);

  t("faces", "the face mood follows the Bot: idle, needs you, working", async ({ newPage }) => {
    const made = await H.api("POST", "/api/bots", { name: "Mood check" });
    if (!made.ok) throw new Error(`Could not make a Bot: ${made.status}`);
    const id = made.body.id;
    try {
      const page = await newPage("desktop");
      await H.openApp(page);
      await H.waitFor(() => hasState(page, id, "idle"), { what: "an idle face for a Bot with nothing going on" });
      if (await page.evaluate((i) => MB.moodOf(MB.bot(i)), id) !== "idle") throw new Error("MB.moodOf should say idle");

      // An open approval card: needs.
      await H.sendViaApi(id, `!tool Bash ${JSON.stringify({ command: "git push origin mood-check" })}`);
      const card = await H.waitFor(async () => (await H.messages(id)).find((m) => m.question && m.question.picked == null), { what: "the approval card" });
      await H.waitFor(() => hasState(page, id, "needs"), { what: "a needs face while a card waits" });
      if (await page.evaluate((i) => MB.moodOf(MB.bot(i)), id) !== "needs") throw new Error("MB.moodOf should say needs");
      await H.api("POST", `/api/bots/${id}/messages`, { text: "Deny", answer: { messageId: card.id, option: 1 } });
      await H.waitFor(async () => !(await hasState(page, id, "needs")), { what: "the needs face to clear after the answer" });

      // A run that takes a few seconds: working.
      await H.sendViaApi(id, "!sh sleep 5");
      await H.waitFor(() => hasState(page, id, "working"), { timeout: 15000, what: "a working face during a run" });
      if (await page.evaluate((i) => MB.moodOf(MB.bot(i)), id) !== "working") throw new Error("MB.moodOf should say working");
    } finally {
      await H.sleep(6500); // let the run end before the Bot goes
      await H.api("DELETE", `/api/bots/${id}`);
    }
  });

  t("faces", "Faces.moodOf order and in-list faces", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => {
      const b = MB.bots()[0], now = Date.now();
      return {
        none: Faces.moodOf([], { now }),
        needs: Faces.moodOf([{ status: "working" }, { status: "needs" }], { now }),
        failBeatsWorking: Faces.moodOf([{ status: "working" }, { status: "failed" }], { now }),
        success: Faces.moodOf([{ status: "done", finishedAt: now - 3000 }], { now }),
        successOver: Faces.moodOf([{ status: "done", finishedAt: now - 9000 }], { now }),
        asleep: Faces.moodOf([], { now, lastActivityAt: now - 13 * 3600e3 }),
        small: MB.avatarP(b, 30, { state: "idle" }).includes("in-list"),
        big: MB.avatarP(b, 48, { state: "idle", big: true }).includes("in-list"),
      };
    });
    const want = { none: "idle", needs: "needs", failBeatsWorking: "fail", success: "success", successOver: "idle", asleep: "asleep", small: true, big: false };
    for (const [k, v] of Object.entries(want)) if (r[k] !== v) throw new Error(`${k}: expected ${v}, got ${r[k]}`);
  });
};
