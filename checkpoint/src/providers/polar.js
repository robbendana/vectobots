// License provider: Polar. PLACEHOLDER. The two calls and the answer shapes below are
// written from memory of Polar's public API and have NOT been checked against the
// real service (no account exists yet). Check them first. See README, "Polar".
// Interface used by the rest of the code:
//   licenses.emailFor(key) -> the buyer's email, or null. Never throws.
export class PolarLicenses {
  constructor({ apiBase, orgId, token, fetchFn = fetch }) {
    Object.assign(this, { apiBase, orgId, token, fetchFn });
  }

  async emailFor(key) {
    try {
      if (typeof key !== "string" || key.length < 8 || key.length > 200) return null;
      // 1. Ask Polar whether the key is valid and who owns it (assumed shape).
      const v = await this.fetchFn(`${this.apiBase}/v1/customer-portal/license-keys/validate`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ key, organization_id: this.orgId }),
      });
      if (!v.ok) return null;
      const lic = await v.json();
      if (lic.status && lic.status !== "granted") return null;
      if (lic.customer && lic.customer.email) return String(lic.customer.email);
      if (!lic.customer_id) return null;
      // 2. Read the customer (needs the read token).
      const c = await this.fetchFn(`${this.apiBase}/v1/customers/${encodeURIComponent(lic.customer_id)}`, {
        headers: { authorization: `Bearer ${this.token}` },
      });
      if (!c.ok) return null;
      const cust = await c.json();
      return cust.email ? String(cust.email) : null;
    } catch {
      return null;
    }
  }
}
