// Library: the filter bar (one aligned row on a laptop, a Filters sheet on a phone), video and sound tiles, and the Library coming back after a board.
const path = require("path");

const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
// A one-second, 96 by 64 picture, a few KB: enough for the browser to draw a frame.
const TINY_MP4 = Buffer.from("AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAAIZnJlZQAABQxtZGF0AAACsAYF//+s3EXpvebZSLeWLNgg2SPu73gyNjQgLSBjb3JlIDE2NCByMzEwOCAzMWUxOWY5IC0gSC4yNjQvTVBFRy00IEFWQyBjb2RlYyAtIENvcHlsZWZ0IDIwMDMtMjAyMyAtIGh0dHA6Ly93d3cudmlkZW9sYW4ub3JnL3gyNjQuaHRtbCAtIG9wdGlvbnM6IGNhYmFjPTEgcmVmPTE2IGRlYmxvY2s9MTowOjAgYW5hbHlzZT0weDM6MHgxMzMgbWU9dW1oIHN1Ym1lPTEwIHBzeT0xIHBzeV9yZD0xLjAwOjAuMDAgbWl4ZWRfcmVmPTEgbWVfcmFuZ2U9MjQgY2hyb21hX21lPTEgdHJlbGxpcz0yIDh4OGRjdD0xIGNxbT0wIGRlYWR6b25lPTIxLDExIGZhc3RfcHNraXA9MSBjaHJvbWFfcXBfb2Zmc2V0PS0yIHRocmVhZHM9MiBsb29rYWhlYWRfdGhyZWFkcz0xIHNsaWNlZF90aHJlYWRzPTAgbnI9MCBkZWNpbWF0ZT0xIGludGVybGFjZWQ9MCBibHVyYXlfY29tcGF0PTAgY29uc3RyYWluZWRfaW50cmE9MCBiZnJhbWVzPTggYl9weXJhbWlkPTIgYl9hZGFwdD0yIGJfYmlhcz0wIGRpcmVjdD0zIHdlaWdodGI9MSBvcGVuX2dvcD0wIHdlaWdodHA9MiBrZXlpbnQ9MjUwIGtleWludF9taW49MTAgc2NlbmVjdXQ9NDAgaW50cmFfcmVmcmVzaD0wIHJjX2xvb2thaGVhZD02MCByYz1jcmYgbWJ0cmVlPTEgY3JmPTQwLjAgcWNvbXA9MC42MCBxcG1pbj0wIHFwbWF4PTY5IHFwc3RlcD00IGlwX3JhdGlvPTEuNDAgYXE9MToxLjAwAIAAAAGvZYiBAC/RKHeie4/fQYdCew0ZWAKDU2BN0Dx6p0vh4KeSXx8fNH3aJwblfjZxmJqTZJEt+4jEIiErIE12/sxc/nCNHIieEluEa5N8Q5+Abl9Lt/1iCVgIAYMq4ykJoLpiFQtYzJO9vBJ7+mOUlsKs9O0h1oKvj4eRSPKoLBthizTm4iIb0wxGW5pdQbDaayMZyB7tn5+NL06R/lGJPrC/QFsUYHsPTvpQxwe9zHNJ9hJC4JNQn2SSbsQORkfz0Y+z0122daN7M3VjXSn9EbEopiiRZFo0MBHHBfPHKBQzg6Om8Pd6N3kxsTBT0zrHuxFJwYL6LLnfl4FKyHP7jz/8LHH5sFyX/5xef4BhVvhORvAklvxyn7kAhUVzQCsQfqYZehiqhUhftk4k7i17aWOJb+0HwYh5GZyTu7jJN3rD94vruzX3q23KBbDJkpYElMalnCMqsTIMYGHB6IonpIEk7yUs8wyKk3Q+VREym8ZmwhVjYujxmJN3k1M2DNQTAN7UBBIQH8zKDOhMMe5FzPeAASwSFLwmlr57f5KPfHc5apOtkejrXFBvdNsjdJOVEdsAAAAtQZoJLYjvYlcwHvVPUEiudenYwlODeatH8fbNgXi0rrmeDfzvn9ut+zcSw0ReAAAADEGeEIcTf5oY4B0+QQAAAAkBnhgmiO+goeAAAAAJAZ4YRojvoKHhAAAACQGeGGaI76Ch4QAAAAgBnhitSO9/gQAAAAkBnhjNSO+isREAAAAKAZ4Y7UjvqCQe0AAAAAoBnhkNSO+oJB7QAAADjW1vb3YAAABsbXZoZAAAAAAAAAAAAAAAAAAAA+gAAAPoAAEAAAEAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAAK3dHJhawAAAFx0a2hkAAAAAwAAAAAAAAAAAAAAAQAAAAAAAAPoAAAAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAABgAAAAQAAAAAAAJGVkdHMAAAAcZWxzdAAAAAAAAAABAAAD6AAACAAAAQAAAAACL21kaWEAAAAgbWRoZAAAAAAAAAAAAAAAAAAAKAAAACgAVcQAAAAAAC1oZGxyAAAAAAAAAAB2aWRlAAAAAAAAAAAAAAAAVmlkZW9IYW5kbGVyAAAAAdptaW5mAAAAFHZtaGQAAAABAAAAAAAAAAAAAAAkZGluZgAAABxkcmVmAAAAAAAAAAEAAAAMdXJsIAAAAAEAAAGac3RibAAAAMJzdHNkAAAAAAAAAAEAAACyYXZjMQAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAABgAEAASAAAAEgAAAAAAAAAARVMYXZjNjAuMzEuMTAyIGxpYngyNjQAAAAAAAAAAAAAABj//wAAADhhdmNDAWQACv/hABpnZAAKrHIERibARAAAAwAEAAADAFA8SJYRgAEAB2joQ4OSyLD9+PgAAAAAEHBhc3AAAAABAAAAAQAAABRidHJ0AAAAAAAAKCAAACggAAAAGHN0dHMAAAAAAAAAAQAAAAoAAAQAAAAAFHN0c3MAAAAAAAAAAQAAAAEAAAA4Y3R0cwAAAAAAAAAFAAAAAQAACAAAAAABAAAoAAAAAAEAABAAAAAAAwAAAAAAAAAEAAAEAAAAABxzdHNjAAAAAAAAAAEAAAABAAAACgAAAAEAAAA8c3RzegAAAAAAAAAAAAAACgAABGcAAAAxAAAAEAAAAA0AAAANAAAADQAAAAwAAAANAAAADgAAAA4AAAAUc3RjbwAAAAAAAAABAAAAMAAAAGJ1ZHRhAAAAWm1ldGEAAAAAAAAAIWhkbHIAAAAAAAAAAG1kaXJhcHBsAAAAAAAAAAAAAAAALWlsc3QAAAAlqXRvbwAAAB1kYXRhAAAAAQAAAABMYXZmNjAuMTYuMTAw", "base64");

module.exports = (t, H) => {
  async function upload(botId, name, body) {
    const res = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body });
    if (res.status !== 201) throw new Error(`Could not upload ${name}: ${res.status}`);
  }
  const toLibrary = async (page) => {
    await H.openApp(page, "view=library");
    await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
  };

  t("library-bar", "the bar is one aligned row on a laptop and fits the screen on a phone", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    await upload(anchor.id, "bar-note.md", "# A note\n");
    for (const size of ["laptop", "phone"]) {
      const page = await newPage(size);
      await toLibrary(page);
      await page.locator(".mbf-tile").first().waitFor({ state: "visible", timeout: 15000 });
      const boxes = await page.evaluate(() => [...document.querySelectorAll(".mbf-toolbar > *, .mbf-toolbar .mbf-filters > *")].filter((e) => e.offsetParent).map((e) => { const r = e.getBoundingClientRect(); return { c: e.className.split(" ").slice(0, 2).join("."), top: Math.round(r.top), h: Math.round(r.height), right: Math.round(r.right) }; }));
      const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
      if (wide) throw new Error(`[${size}] the Library runs off the side of the screen`);
      if (size === "laptop") {
        const tops = new Set(boxes.map((b) => b.top)), heights = new Set(boxes.map((b) => b.h));
        if (tops.size > 1 || heights.size > 1) throw new Error(`[laptop] the filter bar is not one aligned row: ${JSON.stringify(boxes)}`);
        if (await page.locator("[data-filters]").isVisible()) throw new Error("[laptop] the Filters button shows on a laptop");
      } else {
        if (!(await page.locator("[data-filters]").isVisible())) throw new Error("[phone] there is no Filters button");
        if (await page.locator("#mbf-kind").isVisible()) throw new Error("[phone] the three filter lists show on the bar");
        const over = boxes.filter((b) => b.right > 390);
        if (over.length) throw new Error(`[phone] the bar goes past the edge: ${JSON.stringify(over)}`);
        await page.locator("[data-filters]").click();
        await page.locator("#mbf-f-kind").selectOption({ label: "Doc" });
        await page.locator(".k-dialog [data-a]", { hasText: "Show files" }).click();
        const n = await page.locator("[data-filters] .n").innerText();
        if (n !== "1") throw new Error(`[phone] the Filters button shows "${n}" after one filter`);
        const kinds = await page.locator(".mbf-tile .mbf-type").allInnerTexts();
        if (!kinds.length || kinds.some((k) => k !== "Doc")) throw new Error(`[phone] the Doc filter shows: ${kinds.join(", ")}`);
      }
      await H.shot(page, "library-bar");
    }
  });

  t("library-bar", "a video shows a frame of itself, a sound shows a sound tile, and a video that cannot be drawn falls back to its type", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const stamp = Date.now() % 100000;
    await upload(anchor.id, `cover-${stamp}.mp4`, TINY_MP4);
    await upload(anchor.id, `bad-${stamp}.mp4`, Buffer.from("this is not a video"));
    await upload(anchor.id, `tone-${stamp}.mp3`, Buffer.from("ID3"));
    const page = await newPage("laptop");
    await toLibrary(page);
    const tile = (name) => page.locator(".mbf-tile", { hasText: name });
    await tile(`cover-${stamp}.mp4`).waitFor({ state: "visible", timeout: 15000 });
    await H.waitFor(async () => page.evaluate((n) => { const t = [...document.querySelectorAll(".mbf-tile")].find((x) => x.textContent.includes(n)); const v = t?.querySelector("video.mbf-vid"); return !!v && v.readyState >= 2 && v.videoWidth > 0; }, `cover-${stamp}.mp4`), { timeout: 15000, what: "the video tile to draw a frame" });
    if (!(await tile(`cover-${stamp}.mp4`).locator(".mbf-type").innerText()).includes("Video")) throw new Error("the video tile is not labelled Video");
    if (!(await tile(`tone-${stamp}.mp3`).locator(".mbf-type").innerText()).includes("Audio")) throw new Error("the sound tile is not labelled Audio");
    await H.waitFor(async () => (await tile(`bad-${stamp}.mp4`).locator(".mbf-cover.failed").count()) === 1 || (await tile(`bad-${stamp}.mp4`).locator("video[data-src]").count()) === 0, { timeout: 15000, what: "the broken video to settle" });
    if (!(await tile(`bad-${stamp}.mp4`).locator(".mbf-fallback").isVisible())) throw new Error("a video that cannot be drawn shows no type word");
    // The type list finds them.
    await page.locator("#mbf-kind").selectOption({ label: "Video" });
    const names = await page.locator(".mbf-tile .mbf-tile-name").allInnerTexts();
    if (!names.length || names.some((n) => !/\.mp4$/.test(n))) throw new Error(`the Video filter shows: ${names.join(", ")}`);
    // The server answers a byte range (Safari draws and plays a video only then).
    const files = (await H.api("GET", "/api/files")).body;
    const id = files.find((f) => f.name === `cover-${stamp}.mp4`).id;
    const r = await fetch(`${H.BASE}/api/files/${id}`, { headers: { Authorization: BASIC, Range: "bytes=0-99" } });
    if (r.status !== 206 || !/^bytes 0-99\//.test(r.headers.get("content-range") || "") || (await r.arrayBuffer()).byteLength !== 100) throw new Error(`a range request answered ${r.status}`);
    const whole = await fetch(`${H.BASE}/api/files/${id}`, { headers: { Authorization: BASIC } });
    if (whole.status !== 200 || (await whole.arrayBuffer()).byteLength !== TINY_MP4.length) throw new Error("the whole file is not sent without a range");
    const bad = await fetch(`${H.BASE}/api/files/${id}`, { headers: { Authorization: BASIC, Range: "bytes=999999-" } });
    if (bad.status !== 416) throw new Error(`a range past the end answered ${bad.status}, not 416`);
    await H.shot(page, "library-video-covers");
  });

  t("library-bar", "the Library opens again after a board was open (it used to stay on the board)", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const title = `Stuck check ${Date.now() % 100000}`, local = `stuck-${Date.now() % 100000}`;
    await H.sendViaApi(anchor.id, `!sh cp "${path.join(H.ROOT, "docs", "examples", "artifacts", "dashboard-practice.html")}" ./${local}.html && botctl artifact publish --file ./${local}.html --title "${title}" --type dashboard --note "x"`);
    await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).some((a) => a.title === title), { timeout: 30000, what: "the board to be published" });
    const id = ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title).id;
    try {
    for (const size of ["laptop", "phone"]) {
      const page = await newPage(size);
      await toLibrary(page);
      await page.locator(".mbf-lib .mbf-tile, .mbf-lib .mb-row").first().waitFor({ state: "visible", timeout: 15000 });
      for (let round = 0; round < 3; round++) {
        // Open the board, then the Library through its own menu item: the Library must show again, every time.
        await page.evaluate((a) => { location.hash = `view=review&a=${a}`; }, id);
        await page.locator(".rv-page").first().waitFor({ state: "visible", timeout: 15000 });
        await H.sleep(300 + round * 700);
        await page.evaluate(() => { const b = document.querySelector('.mb-nav-item[data-view="library"], [data-place="library"], .tab[data-view="library"], [data-tab="library"]'); if (b) b.click(); else location.hash = "view=library"; });
        await page.locator(".mbf-lib").waitFor({ state: "visible", timeout: 8000 }).catch(() => { throw new Error(`[${size}] round ${round}: the Library did not open, the board is still on screen`); });
        if (await page.locator(".rv-page").count()) throw new Error(`[${size}] round ${round}: the board is still in the page under the Library`);
      }
      // The same stale-page trap with Today and Costs (Rob's recording showed Today's page under a highlighted Library).
      for (const hash of ["view=waiting", "view=activity", "view=make"]) {
        await page.evaluate((h) => { location.hash = h; }, hash);
        await H.sleep(700);
        await page.evaluate(() => { location.hash = "view=library"; });
        await page.locator(".mbf-lib").waitFor({ state: "visible", timeout: 8000 }).catch(() => { throw new Error(`[${size}] the Library did not open after ${hash}`); });
        if (await page.locator(".wt-today, .wd-figs, .mk, .rv-page").count()) throw new Error(`[${size}] another page is still in the page under the Library after ${hash}`);
      }
    }
    } finally { await H.api("DELETE", `/api/artifacts/${id}`).catch(() => {}); } // the board waits for a review otherwise, and every later check sees "Review needed: ..." on Anchor
  });
};
