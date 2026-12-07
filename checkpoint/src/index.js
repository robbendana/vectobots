// Worker entry point. Builds the real providers from the environment.
import { createApp } from "./app.js";
import { configFromEnv } from "./config.js";
import { makeLogger } from "./log.js";
import { CloudflareDns } from "./providers/cloudflare-dns.js";
import { HttpMail } from "./providers/http-mail.js";
import { PolarLicenses } from "./providers/polar.js";
import { release_stale } from "./store.js";
import { publicKeyFromSeed } from "./token.js";

async function buildDeps(env) {
  const config = configFromEnv(env);
  config.publicKey = config.signingSeed ? await publicKeyFromSeed(config.signingSeed) : "";
  return {
    config,
    kv: env.STORE,
    dns: new CloudflareDns({ token: env.CF_DNS_TOKEN, zoneId: config.zoneId, domain: config.customerDomain }),
    licenses: new PolarLicenses({ apiBase: env.POLAR_API_BASE, orgId: env.POLAR_ORG_ID, token: env.POLAR_TOKEN }),
    mail: new HttpMail({ url: env.MAIL_API_URL, key: env.MAIL_API_KEY, from: env.MAIL_FROM }),
    now: () => Date.now(),
    randomBytes: (n) => crypto.getRandomValues(new Uint8Array(n)),
    log: makeLogger(),
  };
}

export default {
  async fetch(request, env, ctx) {
    const deps = await buildDeps(env);
    return createApp(deps).handle(request, ctx);
  },

  // Runs once a day (see wrangler.toml). Frees names silent for 90 days.
  async scheduled(_event, env, ctx) {
    const deps = await buildDeps(env);
    ctx.waitUntil(
      release_stale(deps, deps.config.staleDays, deps.config.maxReleasesPerRun, deps.config.quarantineDays).then((n) =>
        deps.log("stale_run", { released: n })),
    );
  },
};
