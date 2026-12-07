// Read aloud sends a long reply to the voice in short pieces and keeps two ahead of the one playing,
// so a slow spell on a busy server doesn't leave silence between pieces. Stop cancels the rest.
module.exports = (t, H) => {
  const LONG = Array.from({ length: 14 }, (_, i) => `This is sentence number ${i + 1} of a long reply, and it has a few words in it so the pieces add up.`).join(" ");

  t("read aloud", "a long reply goes out in short pieces, two ahead, and Stop cancels the rest", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const sent = [];
    page.on("request", (r) => { if (r.url().endsWith("/api/speech") && r.method() === "POST") sent.push(JSON.parse(r.postData() || "{}").text || ""); });
    await page.locator("body").click({ position: { x: 5, y: 5 } }); // a real click lets the page play audio
    await page.evaluate((text) => { MB.speech.toggle("pieces-test", text); }, LONG);
    const deadline = Date.now() + 8000;
    while (sent.length < 3 && Date.now() < deadline) await page.waitForTimeout(100);
    const bad = [];
    if (sent.length < 3) bad.push(`only ${sent.length} pieces were asked for; expected the first and two ahead`);
    if (sent.length > 3) bad.push(`${sent.length} pieces were asked for at once; expected at most the first and two ahead`);
    if (sent[0] && sent[0].length > 135) bad.push(`the first piece has ${sent[0].length} characters; expected a short one`);
    for (const [i, s] of sent.entries()) if (s.length > 175) bad.push(`piece ${i + 1} has ${s.length} characters; expected at most 175`);
    // Stop: nothing more is asked for afterwards.
    await page.evaluate((text) => { MB.speech.toggle("pieces-test", text); }, LONG);
    const n = sent.length;
    await page.waitForTimeout(1500);
    if (sent.length !== n) bad.push(`${sent.length - n} more pieces were asked for after Stop`);
    if (bad.length) throw new Error(bad.join("; "));
  });
};
