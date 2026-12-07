// A fake of the five voice, music and media services, for pictures and hand checks. Never reaches a real service.
// Usage: node tests/media-fake.js [port]   then start botd with
//   VECTOBOTS_TEST_BASE_ELEVENLABS=http://127.0.0.1:<port> (and the same for FISHAUDIO, LYRIA, HIGGSFIELD, SEEDANCE)
// (a release build of botd ignores those variables).
const http = require("http");
const port = Number(process.argv[2] || 3199);
const send = (res, code, body, type = "application/json") => { res.writeHead(code, { "content-type": type }); res.end(typeof body === "string" || Buffer.isBuffer(body) ? body : JSON.stringify(body)); };
http.createServer((req, res) => {
  let body = "";
  req.on("data", (c) => (body += c));
  req.on("end", () => {
    const me = `http://${req.headers.host}`;
    const u = req.url.split("?")[0];
    console.log(req.method, u);
    if (u === "/v1/voices") return send(res, 200, { voices: [{ voice_id: "voiceidAAAAAAAAAAAAAAA", name: "Rachel" }] });
    if (u === "/v1beta/models") return send(res, 200, { models: [] });
    if (u.startsWith("/v1/text-to-speech/") || u === "/v1/tts") return send(res, 200, Buffer.from("ID3fake-audio"), "audio/mpeg");
    if (u === "/v1beta/interactions") return send(res, 200, { steps: [{ type: "model_output", content: [{ type: "audio", mime_type: "audio/mpeg", data: Buffer.from("ID3fake-music").toString("base64") }] }] });
    if (u === "/api/v3/contents/generations/tasks") return send(res, 200, { id: "task-1" });
    if (u.startsWith("/api/v3/contents/generations/tasks/")) return send(res, 200, { status: "succeeded", content: { video_url: `${me}/files/video.mp4` } });
    if (u.startsWith("/requests/")) return send(res, 200, { status: "completed", video: { url: `${me}/files/video.mp4` } });
    if (req.method === "POST") return send(res, 200, { status: "queued", request_id: "req-1" });
    if (u === "/files/video.mp4") return send(res, 200, Buffer.from("fake-video"), "video/mp4");
    send(res, 404, "no");
  });
}).listen(port, "127.0.0.1", () => console.log("fake media services on", port));
