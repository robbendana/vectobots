// Pretend /api/vc/projects/{id}/... routes for code-parts.js, shaped exactly like docs/vectocode-build-contract.md.
// install(page, opts) answers requests to http://vc.test/api/vc/**; resolves to { state, log } (log holds method, path, body of every call).
// Secret values are kept out of the log on purpose.
// The keys routes are shaped like the real ones (server/src/features/code_keys.rs, docs/vectocode-env.md "Keys"): GET /keys, POST /keys/detect,
// PUT /secrets/NAME { value?, scope?, service? } -> { name, set, scope, status, service, service_name, tested_at }. The statuses here are pretend:
// a value holding "nope" is refused, a service with a test is "working", the rest is "saved". The real server decides this with a real test.
const L = (en, es) => ({ en, es: es || en });
const KINDS = {
  google: { name: "GEMINI_API_KEY", label: L("Google (Gemini, Lyria)"), icon: "music", brand: "Google", test: true, start: "AIza", aka: ["google", "gemini", "lyria"] },
  openai: { name: "OPENAI_API_KEY", label: L("OpenAI (AI)", "OpenAI (IA)"), icon: "key", brand: "OpenAI", test: true, start: "sk-proj-", aka: ["openai"] },
  "fish-audio": { name: "FISH_AUDIO_API_KEY", label: L("Fish Audio (voice)", "Fish Audio (voz)"), icon: "voice", brand: "Fish Audio", test: true, start: "", aka: ["fish", "fishaudio"] },
  stripe: { name: "STRIPE_SECRET_KEY", label: L("Stripe (payments)", "Stripe (pagos)"), icon: "coin", brand: "Stripe", test: false, start: "sk_live_", aka: ["stripe"] },
  perplexity: { name: "PERPLEXITY_API_KEY", label: L("Perplexity (AI)", "Perplexity (IA)"), icon: "key", brand: "Perplexity", test: false, start: "pplx-", aka: ["perplexity"] },
};
const kindOf = (id) => KINDS[id];
const kindByName = (n) => Object.entries(KINDS).find(([, k]) => k.name === n);
function makeState(o = {}) {
  return {
    settings: { general: { name: "My coaching site", description: "A place where my clients can book a session with me.", color: "#7c5cff" }, memory: { notes: "", use_my_memory: true },
      environment: { network: "limited", allow: ["github.com", "registry.npmjs.org"], setup_script: "npm install", vars: [{ name: "SITE_NAME", value: "My coaching site", scope: "both" }, { name: "BOOKING_URL", scope: "preview", value: "cal.example.com/acme-test-with-a-long-name" }], secrets: [{ name: "CALENDAR_LINK_KEY", set: true, scope: "live" }, ...(o.noLyria ? [] : [{ name: "GEMINI_API_KEY", set: true, scope: "both", service: "google", status: "working", tested_at: 1764000000000 }]), ...(o.stripe ? [{ name: "STRIPE_SECRET_KEY", set: true, scope: "both", service: "stripe", status: "saved" }] : []), ...(o.mixed ? [{ name: "STRIPE_SECRET_KEY", set: true, scope: "both", service: "stripe", status: "saved" }, { name: "FISH_AUDIO_API_KEY", set: true, scope: "both", service: "fish-audio", status: "refused", tested_at: 1764000000000 }] : [])] }, advanced: {} },
    usage: { today: 1.1, total: 18.42, by_bot: [{ botId: "b1", name: "Anchor", spent: 6.2 }, { botId: "b2", name: "Pixel", spent: 7.1 }, { botId: "b3", name: "Forge", spent: 5.12 }] },
    deploy: { host_connected: !!o.vercelOn, targets: [{ id: "github", name: "GitHub", connected: true, can_connect: true, note: o.way === "copy" ? "Sends your work to a new branch on GitHub. You merge it yourself." : "Puts your work on GitHub's main line." }, o.vercelOn ? { id: "vercel", name: "Vercel", connected: true, can_deploy: !o.vercelNoGit, environments: ["preview", "production"], can_connect: true, note: o.vercelNoGit ? "Vercel builds from your GitHub repo. Sign in with GitHub in Apps first." : "Sends a preview to Vercel from a new GitHub branch. It is not live on your main address until you promote it." } : { id: "vercel", name: "Vercel", connected: false, can_connect: true, note: "Not connected yet. Connect it first in Apps." }, { id: "railway", name: "Railway", connected: false, can_deploy: false, not_yet: true }, { id: "render", name: "Render", connected: false, can_deploy: false, not_yet: true }], chosen: o.vercelOn ? "vercel" : "github", way: o.way || "main", card_way: o.way || "main", history: [{ id: "h1", target: "github", status: "done", url: "https://github.com/acme-test/coaching-site/tree/vectocode/update-nov-20", branch: "vectocode/update-nov-20", error: "", created: 1795168800000, live: false, proposal_url: "https://github.com/acme-test/coaching-site/compare/vectocode/update-nov-20?expand=1", state: "waiting", merged: false }], needs: o.needs || [] },
    runs: { where: "server", computer: { connected: !!o.computer, name: "Rob's laptop" }, server: { free_disk_mb: 18200, space: { used_mb: o.spaceMb == null ? 1300 : o.spaceMb, limit_mb: 5120, state: (o.spaceMb || 1300) >= 5120 ? "over" : (o.spaceMb || 1300) * 100 >= 5120 * 80 ? "near" : "ok" } } },
    context: [{ id: "c1", kind: "repo", name: "acme-test/coaching-site", ref: "", size: 0, added: "" }, { id: "c2", kind: "drive", name: "Coaching materials", ref: "x", size: 0, added: "" }, { id: "c3", kind: "md", name: "brand-voice.md", ref: "", size: 4200, added: "" }, { id: "c4", kind: "photo", name: "logo.png", ref: "", size: 88000, added: "" }],
    max: { on: true, helpers: 3, cap_usd: 8 }, maxRuns: [{ id: "r1", helpers: 4, cap_usd: 8, started: "Nov 21", status: "stopped" }], diskMb: o.diskMb || 18200,
    // Apps the server lists (GitHub and Vercel always; the others only once joined), and, for the next slice (not built: an ask from a Bot), keys still needed.
    keyApps: [
      { id: "github", kind: "app", icon: "code", connected: true, coming: false, status: "connected", label: { en: "Code home (GitHub)", es: "Casa del código (GitHub)" } },
      { id: "vercel", kind: "app", icon: "cloud", connected: true, coming: false, status: "connected", label: { en: "A place to put it online (Vercel)", es: "Un lugar para publicarlo en línea (Vercel)" } },
    ],
    // An open ask is shaped like the server's (keys_get): ask:true, ask_id, the server's own link for a known service (link_own) or a Bot's (host shown, "A Bot suggested this link").
    keyAsks: o.asks ? [
      { id: "ask:voice", ask_id: "voice", ask: true, kind: "key", icon: "voice", name: "FISH_AUDIO_API_KEY", service: "fish-audio", service_name: "Fish Audio", get_url: "https://fish.audio/app/api-keys/", get_host: "fish.audio", link_own: true, why: "To read the lessons aloud.", by: "Bea", status: "needed", label: L("A voice key (Fish Audio)", "Una clave de voz (Fish Audio)") },
      ...(o.asks === "two" ? [{ id: "ask:maps", ask_id: "maps", ask: true, kind: "key", icon: "key", name: "ACME_MAPS_API_KEY", service: "custom", service_name: "Acme Maps", get_url: "https://acme-maps.dev/account/keys", get_host: "acme-maps.dev", link_own: false, why: "To show the studio on a map.", by: "Bea", status: "needed", label: L("A map key (Acme Maps)", "Una clave de mapas (Acme Maps)") }] : []),
    ] : [],
    // Commands the owner allowed the team to run (GET /team/commands), shaped like the server's: the keys by plain name, mode today or always.
    cmds: o.cmds ? [{ id: "c1", cmd: "npm run voice -- --intro", keys: [{ name: "FISH_AUDIO_API_KEY", plain: { en: "your Fish Audio key", es: "tu clave de Fish Audio" } }], mode: o.cmds === "always" ? "always" : "today", approved_at: 1764000000000, expires_at: o.cmds === "always" ? null : 1764086400000 }] : [],
    empty: !!o.empty, noRepo: !!o.noRepo, unconfirmed: !!o.unconfirmed, vercelOn: !!o.vercelOn, vercelNoGit: !!o.vercelNoGit, noApps: !!o.noApps, fail: o.fail || null, slow: o.slow || 0,
  };
}
function install(page, o = {}) {
  const state = makeState(o), log = [];
  const j = (route, status, body) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  return page.route("http://vc.test/api/vc/**", async (route) => {
    const req = route.request(), u = new URL(req.url()), p = u.pathname.replace(/^\/api\/vc\/projects\/[^/]+/, ""), m = req.method();
    let body = null; try { body = req.postDataJSON(); } catch {}
    const shown = body && ("value" in body || "key" in body) ? { ...body, ...("value" in body ? { value: "<hidden>" } : {}), ...("key" in body ? { key: "<hidden>" } : {}) } : body;
    log.push({ method: m, path: p + u.search, body: shown });
    if (state.fail && state.fail.test(p)) return j(route, 500, { error: "The server could not do that. Try again." });
    if (state.slow) await new Promise((r) => setTimeout(r, state.slow));
    const E = state.settings.environment;
    // The project itself (Ready to build? reads "confirmed" and "repo" from it, as the real GET /vc/projects/{id} gives them).
    if (p === "" && m === "GET") return j(route, 200, { id: "p1", name: state.settings.general.name, repo: state.noRepo ? null : "acme-test/coaching-site", confirmed: !state.unconfirmed, roles_confirmed: !state.unconfirmed });
    if (p === "/settings" && m === "GET") { const s = JSON.parse(JSON.stringify(state.settings)); if (state.empty) s.environment = { network: "none", allow: [], setup_script: "", vars: [], secrets: [] }; return j(route, 200, s); }
    if (p === "/settings" && m === "PATCH") { for (const k of Object.keys(body)) Object.assign(state.settings[k], body[k]); return j(route, 200, state.settings); }
    if (/^\/secrets\//.test(p) && m === "PUT") {
      const n = decodeURIComponent(p.split("/")[2]), cur = E.secrets.find((x) => x.name === n), hit = kindByName(n), svc = hit ? hit[0] : cur && cur.service || (body.service ? "custom" : "");
      if (!("value" in body) && !cur) return j(route, 400, { error: "Type the secret. It can be up to 8 KB." });
      const row = cur || { name: n, set: true, scope: "both" };
      if (!cur) E.secrets.push(row);
      if (body.scope) row.scope = body.scope;
      if ("value" in body) {
        const k = kindOf(svc);
        Object.assign(row, { service: svc, status: k && k.test ? (/nope/i.test(String(body.value)) ? "refused" : "working") : "saved", tested_at: k && k.test ? 1764000000000 : null });
        if (svc === "custom" && body.service) row.label = String(body.service);
      }
      const k = kindOf(row.service);
      return j(route, 200, { name: n, set: true, scope: row.scope, status: row.status || "saved", service: row.service || "", service_name: k ? k.brand : row.label || "", tested_at: row.tested_at || null });
    }
    // The saved keys the app knows what they are for, then the apps, then (next slice) the asks still waiting for a key.
    if (p === "/keys" && m === "GET") {
      const rows = E.secrets.filter((x) => kindOf(x.service) || x.service === "custom").map((x) => {
        const k = kindOf(x.service);
        return { id: x.name, kind: "key", name: x.name, label: k ? k.label : L(x.label), icon: k ? k.icon : "key", service: x.service, service_name: k ? k.brand : x.label, host: "", status: x.status || "saved", tested_at: x.tested_at || null, scope: x.scope, used_in: ["terminal", "commands"] };
      });
      const asks = state.keyAsks.filter((a) => !E.secrets.some((x) => x.name === a.name));
      return j(route, 200, { asks: [...rows, ...asks, ...state.keyApps], team_can: false, why: "Your keys are used in your terminal, and in commands you allow." });
    }
    // Names the service from the key alone (no network), or from a service the person typed. Never echoes the key.
    if (p === "/keys/detect" && m === "POST") {
      const key = String(body.key || ""), say = (id) => { const k = kindOf(id); return { name: k.name, label: k.label, icon: k.icon, service: id, service_name: k.brand, testable: k.test }; };
      if (body.service) {
        const t = String(body.service).toLowerCase().replace(/[^a-z0-9]/g, ""), id = Object.keys(KINDS).find((i) => KINDS[i].aka.includes(t));
        if (id) return j(route, 200, say(id));
        const text = String(body.service).trim();
        return j(route, 200, { name: text.toUpperCase().replace(/[^A-Z0-9]+/g, "_").replace(/^_|_$/g, "") + "_API_KEY", label: L(text), icon: "key", service: "custom", service_name: text, testable: false });
      }
      const id = Object.keys(KINDS).find((i) => KINDS[i].start && key.startsWith(KINDS[i].start));
      return j(route, 200, id ? say(id) : { unknown: true, choices: state.keyAsks.filter((a) => a.status === "needed").map((a) => ({ id: a.ask_id, name: a.name, label: a.label, icon: a.icon, service_name: a.service_name })) });
    }
    if (p === "/team/commands" && m === "GET") return j(route, 200, { commands: state.cmds });
    if (/^\/team\/commands\//.test(p) && m === "DELETE") { const id = decodeURIComponent(p.split("/")[3]); state.cmds = state.cmds.filter((c) => c.id !== id); return j(route, 200, { ok: true }); }
    if (/^\/keys\/asks\//.test(p) && m === "DELETE") { const id = decodeURIComponent(p.split("/")[3]); state.keyAsks = state.keyAsks.filter((a) => a.ask_id !== id); return j(route, 200, { ok: true }); }
    if (/^\/secrets\//.test(p) && m === "DELETE") { const n = decodeURIComponent(p.split("/")[2]); E.secrets = E.secrets.filter((s) => s.name !== n); return j(route, 200, { ok: true }); }
    if (p === "/needs-apps") return j(route, 200, { apps: state.noApps ? [] : [
      { id: "supabase", title: "Saved data and sign-in", why: "Keeps what visitors enter and lets people sign in.", connected: !!state.vercelOn && false, coming: false },
      { id: "posthog", title: "Visitors", why: "Shows how many people visit and what they do.", connected: false, coming: false },
      { id: "linear", title: "Task list", why: "Keeps the list of jobs for the team.", connected: false, coming: false },
      { id: "vercel", title: "Live address", why: "Gives the finished site its own web address.", connected: !!state.vercelOn, coming: false }] });
    if (p === "/usage") return j(route, 200, state.empty ? { today: 0, total: 0, by_bot: [] } : state.usage);
    if (p === "/deploy" && m === "GET") return j(route, 200, state.deploy);
    if (p === "/deploy/target") { state.deploy.chosen = body.target; return j(route, 200, { ok: true }); }
    if (p === "/deploy" && m === "POST" && o.keyFound && !(body.allow_keys || []).length) {
      const here = o.keyFound === "step" ? { name: "FISH_AUDIO_API_KEY", label: "Fish Audio", file: "", where: "step" } : { name: "FISH_AUDIO_API_KEY", label: "Fish Audio", file: "run.sh", where: "files" };
      const sentence = here.where === "files" ? "Your Fish Audio key is written in run.sh. Take it out, or send anyway." : "An earlier saved step still holds your Fish Audio key (a step of your work). Sending now would send that step too.";
      return j(route, 409, { error: "Nothing was sent. " + sentence, code: "keys_found", keys: [here] });
    }
    if (p === "/deploy/way" && m === "PUT") { state.deploy.way = body.way; state.deploy.card_way = body.way; return j(route, 200, { way: body.way }); }
    // GitHub's main line moved on (o.githubMoved: "moved" can be brought in, "clash" cannot, "refused" is GitHub saying no): nothing is sent until the person chooses.
    if (p === "/deploy" && m === "POST" && o.githubMoved && body.way !== "copy" && !body.bring_in) {
      const said = { moved: "GitHub's main line has changes that your copy does not have yet. Nothing was sent.", clash: "GitHub's main line and your work changed the same places, so they cannot be joined here. Nothing was sent.", refused: "GitHub did not accept it on the main line. Nothing was sent." };
      return j(route, 409, { error: said[o.githubMoved], code: { moved: "main_moved", clash: "main_clash", refused: "main_refused" }[o.githubMoved] });
    }
    if (p === "/deploy" && m === "POST" && o.githubMoved && body.way === "copy") return j(route, 200, { id: "c1", target: "github", status: "done", branch: "vectocode/site-1", proposal_url: "https://github.com/acme/site/compare/vectocode/site-1?expand=1", live: false });
    if (p === "/deploy" && m === "POST" && (o.githubMoved || o.landing) && !state.deploy.needs.length) { const url = "https://github.com/acme/site/commit/" + "a".repeat(40); state.deploy.history.unshift({ id: "h" + log.length, target: body.target, status: "done", url, landed: true, created: "Today" }); return j(route, 200, { id: "l1", target: "github", status: "done", way: "main", landed: true, url, live: false }); }
    if (p === "/deploy" && m === "POST") { if (state.deploy.needs.length) return j(route, 409, { error: "Not ready to deploy yet." }); state.deploy.history.unshift({ id: "h" + log.length, target: body.target, status: "done", url: "", created: "Today" }); return j(route, 200, { ok: true }); }
    if (p === "/runs-on" && m === "GET") return j(route, 200, state.runs);
    if (p === "/runs-on" && m === "PUT") { if (body.where === "computer" && !state.runs.computer.connected) return j(route, 409, { error: "Your computer is not connected. Open the laptop helper first." }); state.runs.where = body.where; return j(route, 200, state.runs); }
    if (p === "/context" && m === "GET") return j(route, 200, { items: state.empty ? [] : state.context });
    if (p === "/context" && m === "POST") { state.context.push({ id: "n" + log.length, kind: body.kind, name: body.name || body.ref, ref: body.ref || "", size: 100, added: "" }); return j(route, 200, { ok: true }); }
    if (/^\/context\//.test(p) && m === "DELETE") { const id = p.split("/")[2]; state.context = state.context.filter((c) => c.id !== id); return j(route, 200, { ok: true }); }
    if (p === "/max" && m === "GET") return j(route, 200, state.max);
    if (p === "/max" && m === "PUT") { state.max = { on: !!body.on, helpers: Math.min(4, body.helpers), cap_usd: body.cap_usd }; return j(route, 200, state.max); }
    if (p === "/max/estimate") { const n = +u.searchParams.get("helpers") || 1; return j(route, 200, { estimate_usd_low: n * 1.5, estimate_usd_high: n * 4, free_disk_mb: state.diskMb, disk_ok: state.diskMb >= 2048, helpers: n, cap_usd: state.max.cap_usd }); }
    if (p === "/max/runs") return j(route, 200, { runs: state.maxRuns });
    if (p === "/max/start") { state.maxRuns.unshift({ id: "r" + log.length, helpers: state.max.helpers, cap_usd: state.max.cap_usd, started: "Now", status: "running" }); return j(route, 200, state.maxRuns[0]); }
    if (p === "/max/stop-all") { state.maxRuns.forEach((r) => (r.status = "stopped")); return j(route, 200, { ok: true }); }
    return j(route, 404, { error: "No such route" });
  }).then(() => ({ state, log }));
}
module.exports = { install, makeState };
