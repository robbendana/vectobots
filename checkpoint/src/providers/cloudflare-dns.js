// Real DNS provider: Cloudflare's DNS records API. NOT yet run against real Cloudflare.
// Interface used by the rest of the code:
//   dns.upsert(name, ip)  make exactly one A (or AAAA) record <name>.<domain> pointing at ip
//   dns.remove(name)      delete that record
// The token should be limited to "DNS edit" on the one zone (see README).
import { isValidLabel } from "../names.js";
import { recordType } from "../ip.js";

export class CloudflareDns {
  constructor({ token, zoneId, domain, fetchFn = fetch, base = "https://api.cloudflare.com/client/v4" }) {
    Object.assign(this, { token, zoneId, domain, fetchFn, base });
  }

  async #call(method, path, body) {
    const res = await this.fetchFn(`${this.base}/zones/${this.zoneId}/dns_records${path}`, {
      method,
      headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" },
      body: body ? JSON.stringify(body) : undefined,
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok || data.success === false) throw new Error(`dns_api_${res.status}`);
    return data.result;
  }

  async #existing(fqdn) {
    const rows = await this.#call("GET", `?name=${encodeURIComponent(fqdn)}&per_page=20`);
    return (rows || []).filter((r) => (r.type === "A" || r.type === "AAAA") && r.name === fqdn);
  }

  async upsert(name, ip) {
    if (!isValidLabel(name)) throw new Error("bad_name"); // the token can never be steered elsewhere
    const fqdn = `${name}.${this.domain}`;
    const type = recordType(ip);
    const rows = await this.#existing(fqdn);
    const same = rows.find((r) => r.type === type);
    for (const r of rows) if (r !== same) await this.#call("DELETE", `/${r.id}`);
    const record = { type, name: fqdn, content: ip, ttl: 120, proxied: false };
    if (same) await this.#call("PUT", `/${same.id}`, record);
    else await this.#call("POST", "", record);
  }

  async remove(name) {
    if (!isValidLabel(name)) throw new Error("bad_name");
    for (const r of await this.#existing(`${name}.${this.domain}`)) {
      await this.#call("DELETE", `/${r.id}`);
    }
  }
}
