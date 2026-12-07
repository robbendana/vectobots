// One chat experience: the 1:1 chat, a group chat, a Huddle and a Sprint look and behave alike. Takes pictures of all four at laptop and phone
// (normal and Larger text) and compares the parts that must match.
module.exports = (t, H) => {
  async function four() {
    for (const n of ["Scout"]) if (!(await H.botByName(n))) await H.api("POST", "/api/bots", { name: n });
    const [anchor, scout] = await Promise.all(["Anchor", "Scout"].map((n) => H.botByName(n)));
    const mk = async (api, extra) => { const r = await H.api("POST", `/api/${api}`, { name: `Parity ${api} ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id], ...extra }); if (!r.ok) throw new Error(`${api}: ${r.status}`); return r.body.id; };
    const g = await mk("groups"), h = await mk("huddles"), r = await mk("rooms", { goal: "Parity", budgetUsd: 3 });
    await H.api("POST", `/api/bots/${anchor.id}/messages`, { text: "Hello from the 1:1 chat. A second line to show wrapping across the bubble width on every screen size." });
    await H.api("POST", `/api/groups/${g}/messages`, { text: "Hello from the group chat. A second line to show wrapping across the bubble width on every screen size." });
    await H.api("POST", `/api/huddles/${h}/ask`, { text: "Hello from the Huddle. A second line to show wrapping across the bubble width on every screen size?" });
    await H.api("POST", `/api/rooms/${r}/tell`, { text: "Hello from the Sprint. A second line to show wrapping across the bubble width on every screen size." });
    await H.sleep(1500);
    return { anchor, g, h, r };
  }
  const PAGES = (c) => [["chat", () => `view=bot&id=${c.anchor.id}`], ["group", () => `view=group&id=${c.g}`], ["huddle", () => `view=huddle&id=${c.h}`], ["room", () => `view=room&id=${c.r}`]];
  for (const size of ["laptop", "phone"]) for (const scale of ["", "larger"]) {
    t("parity", `pictures of every chat type (${size}${scale ? ", Larger text" : ""})`, async ({ newPage }) => {
      const c = await four();
      const p = await newPage(size);
      for (const [name, hash] of PAGES(c)) {
        await H.openApp(p, hash());
        if (scale) await p.evaluate(() => MB.setTextSize("larger"));
        await H.sleep(500);
        await H.shot(p, `parity-${name}${scale ? "-larger" : ""}`);
      }
    });
  }
};
