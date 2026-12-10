// Voice fixes check (one-Bot call): the voice speaks as the Bot, reads the chat before it speaks, answers status from the chat,
// never starts work from a mis-heard foreign line or a bare "okay", and its filler never becomes a chat message.
// Starts its own dev server (with a pretend Google) and drives a real call in a real browser with a scripted Gemini socket.
// Usage: node tests/voice-fixes.js [laptop|phone]   (needs: cargo build done, playwright)
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const http = require("http");
const path = require("path");
const size = process.argv[2] || "phone";
const SZ = { laptop: { width: 1280, height: 633 }, phone: { width: 412, height: 915 } }[size];
const PORT = process.env.PORT || "3417", MOCK = 3418;
const root = path.resolve(__dirname, "..");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const check = (name, ok, extra = "") => { results.push(ok); console.log(ok ? "PASS" : "FAIL", name, ok ? "" : extra); };

async function api(method, p, body) {
  const res = await fetch(`http://127.0.0.1:${PORT}${p}`, { method, headers: { Authorization: AUTH, "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text(); try { return JSON.parse(text); } catch { return text; }
}
async function until(fn, what, ms = 15000) { const end = Date.now() + ms; while (Date.now() < end) { try { const v = await fn(); if (v) return v; } catch { /* retry */ } await sleep(200); } throw new Error("timed out: " + what); }

const FAKE_WS = `(() => {
  const RealWS = window.WebSocket; window.__sent = []; window.__ws = null;
  window.WebSocket = function (url, p) {
    if (!/googleapis|google|Bidi|access_token/.test(String(url))) return new RealWS(url, p);
    const ws = { readyState: 0, send(d) { try { const o = JSON.parse(d); window.__sent.push(o); if (o.setup) setTimeout(() => ws.onmessage && ws.onmessage({ data: JSON.stringify({ setupComplete: {} }) }), 20); } catch {} }, close() { ws.readyState = 3; ws.onclose && ws.onclose({ code: 1000, reason: "" }); } };
    window.__ws = ws; setTimeout(() => { ws.readyState = 1; ws.onopen && ws.onopen(); }, 20);
    return ws;
  };
  window.WebSocket.OPEN = 1; window.WebSocket.CONNECTING = 0; window.WebSocket.CLOSED = 3; window.WebSocket.CLOSING = 2;
  window.__gem = (o) => window.__ws.onmessage({ data: JSON.stringify(o) });
})();`;

(async () => {
  const mock = http.createServer((req, res) => { res.setHeader("content-type", "application/json"); res.end(req.url.includes("auth_tokens") ? JSON.stringify({ name: "tok-test" }) : "{}"); }).listen(MOCK);
  require("fs").writeFileSync("/tmp/work/vf-plugins.key", require("crypto").randomBytes(48).toString("base64"));
  const server = spawn(path.join(root, "scripts/dev-server.sh"), [], { env: { ...process.env, PORT, PLUGINS_KEY_FILE: "/tmp/work/vf-plugins.key", VOICE_GEMINI_HTTP: `http://127.0.0.1:${MOCK}` }, stdio: "ignore", detached: true });
  const done = async (code) => { try { process.kill(-server.pid, "SIGKILL"); } catch {} mock.close(); process.exit(code); };
  try {
    await until(async () => (await fetch(`http://127.0.0.1:${PORT}/healthz`, { headers: { Authorization: AUTH } })).ok, "server", 180000);
    await api("PUT", "/api/settings", { first_run_done: "1" });
    console.log("key:", JSON.stringify(await api("PUT", "/api/voice/key/gemini", { key: "AIza-test-key-not-real-0000000000000000" })).slice(0, 120));
    const bots = await api("GET", "/api/bots"); const anchor = bots.find((b) => b.primary) || bots[0];
    var b = await chromium.launch({ args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--use-file-for-fake-audio-capture=/tmp/work/silence.wav", "--autoplay-policy=no-user-gesture-required"] });
    const ctx = await b.newContext({ viewport: SZ, extraHTTPHeaders: { Authorization: AUTH }, permissions: ["microphone"], hasTouch: size === "phone" });
    await ctx.addInitScript(FAKE_WS);
    await ctx.addInitScript(() => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} });
    var page = await ctx.newPage(); const errs = []; page.on("pageerror", (e) => errs.push(e.message));
    await page.goto(`http://127.0.0.1:${PORT}/`);
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0);
    await page.evaluate((id) => MB.openBot(id), anchor.id); await sleep(800);
    await page.click("#call-btn"); await page.waitForSelector(".vc");
    await until(() => page.evaluate(() => window.__sent.some((o) => o.setup)), "setup sent");
    const setup = await page.evaluate(() => window.__sent.find((o) => o.setup).setup);
    const ins = setup.systemInstruction.parts[0].text;
    check("the voice is told it IS the Bot, in first person", /You ARE /.test(ins) && !/voice of/.test(ins) && /English or Spanish only/.test(ins), ins.slice(0, 120));
    await sleep(800);
    const msgs = async () => (await api("GET", `/api/bots/${anchor.id}/messages`));
    const toolResult = async (id) => page.evaluate((id) => { const r = window.__sent.find((o) => o.toolResponse && o.toolResponse.functionResponses[0].id === id); return r ? r.toolResponse.functionResponses[0].response.result : null; }, id);
    const tool = (id, request) => page.evaluate(([id, request]) => window.__gem({ toolCall: { functionCalls: [{ id, name: "ask_bot", args: { request } }] } }), [id, request]);
    const say = (role, text) => page.evaluate(([role, text]) => window.__gem({ serverContent: role === "user" ? { inputTranscription: { text } } : { outputTranscription: { text } } }), [role, text]);
    const turnEnd = () => page.evaluate(() => window.__gem({ serverContent: { turnComplete: true } }));

    // 1. A status question is answered from the chat: no new chat message, no run.
    const n0 = (await msgs()).length;
    await say("user", "So is this done yet?"); await tool("t1", "is it done");
    const r1 = await until(() => toolResult("t1"), "status answer");
    await page.evaluate(() => window.__gem({ serverContent: { modelTurn: { parts: [{ inlineData: { data: btoa(String.fromCharCode(...new Array(480).fill(1))), mimeType: "audio/pcm;rate=24000" } }] } } }));
    await say("bot", "Not yet, I'm still on it."); await turnEnd(); await sleep(800);
    console.log("msgs:", JSON.stringify((await msgs()).map((m) => [m.id, m.role, String(m.text).slice(0, 50)])));
    check("a status question is answered from the chat, with no new chat message and the voice's reading of it is not posted", /do not see anything new|latest thing I posted|still working/.test(r1) && (await msgs()).length === n0, `${r1} / ${(await msgs()).length} vs ${n0}`);

    // 1b. Spanish with accents is a status question too; a task that only mentions "progress" is real work.
    await tool("t1b", "¿Ya terminó?");
    const r1b = await until(() => toolResult("t1b"), "spanish status answer");
    check("a Spanish status question (with accents) is answered from the chat", /do not see anything new|latest thing I posted|still working/.test(r1b) && (await msgs()).length === n0, r1b);
    await say("user", "write a progress note for my client"); await tool("t1c", "write a progress note for my client");
    await until(async () => (await msgs()).some((m) => m.role === "user" && /progress note/.test(m.text)), "the task reaches the chat", 20000).then(() => check("a task that only mentions progress goes to the real run", true)).catch(() => check("a task that only mentions progress goes to the real run", false, "swallowed"));
    await until(() => toolResult("t1c"), "the run answer", 115000);
    const n0b = (await msgs()).length;

    // 2. A foreign-language mis-hearing starts no work and posts nothing.
    await say("user", "먹었어."); await tool("t2", "먹었어.");
    const r2 = await until(() => toolResult("t2"), "foreign answer");
    await say("bot", "Sorry, say that again?"); await turnEnd(); await sleep(800);
    const after2 = await msgs();
    check("a foreign-language line starts no work and is not posted", /did not catch/.test(r2) && after2.length === n0b && !after2.some((m) => /먹었어/.test(m.text)), r2);

    // 3. A bare "okay" is not posted, nor the short answer to it.
    await say("user", "Okay."); await say("bot", "You're welcome."); await turnEnd(); await sleep(1000);
    const after3 = await msgs();
    check("a bare okay (and the short reply to it) never becomes a chat message", !after3.some((m) => m.text === "Okay." || m.text === "You're welcome.") && after3.length === n0b);

    // 4. Real work: a request goes to the Bot, and the voice is handed what the Bot posted (and speaks it, without posting that speech again).
    const t4Start = Date.now();
    await say("user", "Please write me a short summary of the project plan"); await tool("t4", "write a short summary of the project plan");
    const r4 = await until(() => toolResult("t4"), "the real answer", 115000);
    const t4Ms = Date.now() - t4Start;
    check("a real request reaches the Bot's run and its answer comes back to the voice promptly", typeof r4 === "string" && r4.length > 3 && !/could not|couldn't start|The answer is not in the chat yet/.test(r4) && t4Ms < 20000, `${t4Ms}ms: ${r4}`);
    await say("bot", "Here is the summary: " + String(r4).slice(0, 40)); await turnEnd(); await sleep(800);

    // 5. A result that lands while the voice is idle is pushed to the voice as a note, not left unseen.
    const before = await page.evaluate(() => window.__sent.length);
    await api("POST", `/api/bots/${anchor.id}/messages`, { text: "Also tell me the weather in one line." });
    console.log("state:", await page.evaluate(() => { const c = document.querySelector(".vc"); return c ? c.className : "none"; }), JSON.stringify((await msgs()).slice(-4).map((m) => [m.id, m.role, String(m.text).slice(0, 50)])));
    const note = await until(() => page.evaluate((n) => { const s = window.__sent.slice(n).find((o) => o.realtimeInput && o.realtimeInput.text && /\[Chat note/.test(o.realtimeInput.text)); return s ? s.realtimeInput.text : null; }, before), "the chat note", 115000);
    check("a result that lands in the chat is handed to the voice to say", /first person/.test(note), note.slice(0, 100));
    await say("bot", "I have that result for you."); await turnEnd(); await sleep(800);
    const posted = await msgs();
    check("what the voice says about a chat result is not posted again", !posted.some((m) => m.text === "I have that result for you."));

    // B. A bare yes / sí / okay / no that ANSWERS a question the Bot just asked must reach the run.
    let bi = 0;
    for (const w of ["Yes.", "Sí.", "Okay.", "No."]) {
      bi++;
      const botBefore = (await msgs()).filter((m) => m.role === "bot").length;
      await api("POST", `/api/bots/${anchor.id}/messages`, { text: "Should I proceed?" });
      await until(async () => (await msgs()).filter((m) => m.role === "bot").length > botBefore, "the Bot's question", 115000);
      await sleep(1500);
      await say("user", w); await tool("tb" + bi, w);
      const reached = await until(async () => (await msgs()).some((m) => m.role === "user" && m.text === w), `${w} reaches the run`, 20000).then(() => true).catch(() => false);
      check(`a bare "${w}" answering the Bot's question reaches the Bot's run`, reached);
      await until(() => toolResult("tb" + bi), "the answer to " + w, 115000).catch(() => {});
      await say("bot", "Got it."); await turnEnd(); await sleep(500);
    }

    // B2. After a question from the Bot, "thanks" and "bye" are still only filler (they never answer it): not posted, no run.
    { const botBefore = (await msgs()).filter((m) => m.role === "bot").length;
      await api("POST", `/api/bots/${anchor.id}/messages`, { text: "Want me to draft it too?" });
      await until(async () => (await msgs()).filter((m) => m.role === "bot").length > botBefore, "the Bot's question", 115000); await sleep(1500);
      const nUser = (await msgs()).filter((m) => m.role === "user").length;
      await say("user", "Thanks."); await say("bot", "Anytime."); await turnEnd(); await sleep(1200);
      check("after a Bot question, a bare thanks/bye is still filler: not posted", (await msgs()).filter((m) => m.role === "user").length === nUser && !(await msgs()).some((m) => m.text === "Thanks."));
    }

    // C1. Two results landing while the voice is still speaking are each said once, never twice.
    const sentC1 = await page.evaluate(() => window.__sent.length);
    await page.evaluate(() => { const pcm = new Uint8Array(144000); let bin = ""; for (let i = 0; i < pcm.length; i += 8000) bin += String.fromCharCode(...pcm.subarray(i, i + 8000)); window.__gem({ serverContent: { modelTurn: { parts: [{ inlineData: { data: btoa(bin), mimeType: "audio/pcm;rate=24000" } }] } } }); });
    await api("POST", `/api/bots/${anchor.id}/messages`, { text: "alpha seven" });
    await api("POST", `/api/bots/${anchor.id}/messages`, { text: "beta eight" });
    await until(async () => { const m = await msgs(); return m.some((x) => /Echo: alpha seven/.test(x.text)) && m.some((x) => /Echo: beta eight/.test(x.text)); }, "both results", 115000);
    await sleep(6000);
    const notes = await page.evaluate((n) => window.__sent.slice(n).filter((o) => o.realtimeInput && /\[Chat note/.test(o.realtimeInput.text || "")).map((o) => o.realtimeInput.text), sentC1);
    const cnt = (re) => notes.filter((x) => re.test(x)).length;
    check("two results landing while the voice speaks are each handed over exactly once", cnt(/Echo: alpha seven/) === 1 && cnt(/Echo: beta eight/) === 1, `alpha ${cnt(/Echo: alpha seven/)}, beta ${cnt(/Echo: beta eight/)}`);

    // C2. Hang up while a run is going, call again: the call works and the result is offered at most once.
    await say("user", "please write a plan named gamma nine"); await tool("tc2", "write a plan named gamma nine");
    await sleep(300);
    await page.click('[data-vc="hang"]');
    await sleep(1500);
    await page.reload(); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0);
    await page.evaluate((id) => MB.openBot(id), anchor.id); await sleep(800);
    await page.click("#call-btn"); await page.waitForSelector(".vc");
    await until(() => page.evaluate(() => window.__sent.some((o) => o.setup)), "second call setup");
    await until(async () => (await msgs()).some((x) => /Echo: .*gamma nine/.test(x.text)), "the result of the cut-off call", 115000);
    await sleep(3500);
    const notes2 = await page.evaluate(() => window.__sent.filter((o) => o.realtimeInput && /\[Chat note/.test(o.realtimeInput.text || "")).map((o) => o.realtimeInput.text));
    check("hang up mid-run then call again: the call works and the result is offered at most once", notes2.filter((x) => /gamma nine/.test(x)).length <= 1, String(notes2.length));

    // C3. "Is it done?" when the newest result in the chat is old does not present it as new.
    await page.evaluate(() => { window.__vcAgeShift = 20 * 60000; });
    await say("user", "is it done?"); await tool("tc3", "is it done?");
    const r3 = await until(() => toolResult("tc3"), "old-result status");
    await page.evaluate(() => { window.__vcAgeShift = 0; });
    check("\"is it done?\" with only an old result in the chat says it is old, not new", /not new|ago/.test(r3), r3.slice(0, 120));

    // C4. Prior voice-only transcript ("Not yet, still working on it.") never hides the Bot's real chat answer on an update question.
    await api("POST", "/api/voice/transcript", { botId: anchor.id, turns: [{ role: "bot", text: "Not yet, still working on it." }] });
    await sleep(300);
    await say("user", "So, do you have the update?"); await tool("tc4", "Do you have the update?");
    const r4c = await until(() => toolResult("tc4"), "update skips voice transcript");
    check("update check returns the Bot's real chat answer instead of stale voice transcript", !/Not yet, still working on it/.test(r4c) && /gamma nine|Echo:/i.test(r4c), String(r4c).slice(0, 120));

    // 6. The timing of the turns is logged on the server.
    const traces = await api("GET", "/api/voice/trace");
    check("one-Bot turns log their timing", JSON.stringify(traces).includes('"kind":"one"'), JSON.stringify(traces).slice(0, 200));
    check("no page errors", errs.length === 0, errs.join(" | "));
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/voice-call-${size}.png` });
    await b.close();
  } catch (e) { console.log("ERROR", e.message); try { await page.screenshot({ path: "/tmp/work/vf-err.png" }); console.log("toast:", (await page.locator(".toast").allInnerTexts()).join(" | ")); } catch {} results.push(false); }
  console.log(results.every(Boolean) ? "ALL PASS" : "SOME FAILED");
  await done(results.every(Boolean) ? 0 : 1);
})();
