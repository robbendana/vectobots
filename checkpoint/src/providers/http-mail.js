// Email provider: a generic "POST JSON with a bearer key" sender. PLACEHOLDER.
// Most transactional email services work like this, but the exact URL and body
// differ. Adjust the body to the service Rob picks. NOT yet run against a real service.
// Interface used by the rest of the code:
//   mail.send({to, subject, text})  throws if the service refuses
export class HttpMail {
  constructor({ url, key, from, fetchFn = fetch }) {
    Object.assign(this, { url, key, from, fetchFn });
  }

  async send({ to, subject, text }) {
    const res = await this.fetchFn(this.url, {
      method: "POST",
      headers: { authorization: `Bearer ${this.key}`, "content-type": "application/json" },
      body: JSON.stringify({ from: this.from, to, subject, text }),
    });
    if (!res.ok) throw new Error(`mail_api_${res.status}`);
  }
}
