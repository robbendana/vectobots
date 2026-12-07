// Each Bot has its own server token. The real "A cannot post as B" proof is the Rust test
// (a_bots_token_cannot_act_as_another_bot); this file checks what a running server shows:
// the dev token (set only by the dev server) still lets botctl act as any Bot, only the user can rotate a token,
// and a Bot cannot rotate its own.
module.exports = (t, H) => {
  t("bottokens", "the dev token still works for botctl, and rotating a Bot's token is for the user only", async () => {
    const bots = (await H.api("GET", "/api/bots")).body;
    if (!bots || bots.length < 2) H.skip("needs two Bots");
    const [a, b] = bots;
    // The dev token (tests only) acts as any Bot, as before.
    for (const bot of [a, b]) {
      const r = H.botctl(bot.id, "bots");
      if (r.code !== 0) throw new Error(`botctl as ${bot.name} failed: ${r.out}`);
    }
    // A Bot (the dev token is a Bot caller) cannot rotate a token.
    const asBot = await fetch(`${H.BASE}/api/bots/${a.id}/rotate-token`, { method: "POST", headers: { Authorization: "Bearer dev-bot-token-0123456789" } });
    if (asBot.status !== 403) throw new Error(`a Bot rotating a token got ${asBot.status}, wanted 403`);
    // The user can; an unknown Bot is not found.
    const ok = await H.api("POST", `/api/bots/${a.id}/rotate-token`, {});
    if (ok.status !== 200) throw new Error(`the user rotating got ${ok.status}`);
    const missing = await H.api("POST", "/api/bots/nope/rotate-token", {});
    if (missing.status !== 404) throw new Error(`an unknown Bot got ${missing.status}, wanted 404`);
    // Nobody signed in cannot.
    const anon = await fetch(`${H.BASE}/api/bots/${a.id}/rotate-token`, { method: "POST", redirect: "manual" });
    if (anon.status === 200) throw new Error("rotating with no sign-in worked");
  });
};
