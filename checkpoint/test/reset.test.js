import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, TEST_PUBLIC, TEST_SEED, DOMAIN } from "../testlib/fakes.js";
import { PURPOSE_RESET, signToken, verifyToken } from "../src/token.js";

const KEY = "LICENSE-KEY-GOOD-1234";

async function registered(w) {
  const id = w.installId();
  const r = await w.call("POST", "/v1/name", { body: { install_id: id }, ip: w.ipN(1) });
  return { id, ...r.json };
}

const tokenFrom = (text) => /#token=(vb1\.[A-Za-z0-9_.-]+)/.exec(text)[1];

// What the app on the server would do: offline, with only the public key, one use only.
function appVerify(token, installId, w, used) {
  return verifyToken(token, TEST_PUBLIC, {
    installId, purpose: PURPOSE_RESET, nowSec: Math.floor(w.clock.now() / 1000),
    isUsed: (j) => used.has(j), markUsed: (j) => used.add(j),
  });
}

test("reset by license: mail goes to the buyer, link points at that install's name", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  const r = await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  assert.equal(r.status, 202);
  assert.deepEqual(r.json, { ok: true });
  assert.equal(w.mail.sent.length, 1);
  const m = w.mail.sent[0];
  assert.equal(m.to, "buyer@example.test");
  assert.ok(m.text.includes(`https://${me.name}.${DOMAIN}/reset#token=vb1.`));
  assert.ok(m.text.includes("30 minutes"));
  assert.ok(!m.text.includes(KEY));
});

test("reset email can be Spanish", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, lang: "es", proof: { kind: "license", key: KEY } } });
  assert.match(w.mail.sent[0].subject, /Restablece/);
});

test("token: valid once, then replay is rejected by the app", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  const token = tokenFrom(w.mail.sent[0].text);
  const used = new Set();
  const first = await appVerify(token, me.id, w, used);
  assert.equal(first.ok, true);
  assert.equal(first.payload.sub, me.id);
  assert.equal(first.payload.exp - first.payload.iat, 1800);
  const again = await appVerify(token, me.id, w, used);
  assert.deepEqual(again, { ok: false, reason: "replayed" });
});

test("token: expires after 30 minutes", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  const token = tokenFrom(w.mail.sent[0].text);
  w.clock.advance(29 * 60 * 1000);
  assert.equal((await appVerify(token, me.id, w, new Set())).ok, true);
  w.clock.advance(61 * 1000);
  assert.deepEqual(await appVerify(token, me.id, w, new Set()), { ok: false, reason: "expired" });
});

test("token: bound to its install, wrong install is rejected", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  const other = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  const token = tokenFrom(w.mail.sent[0].text);
  assert.deepEqual(await appVerify(token, other.id, w, new Set()), { ok: false, reason: "wrong_install" });
});

test("token: tampered payload, wrong key, other purpose, junk are all rejected", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  const token = tokenFrom(w.mail.sent[0].text);
  const [p, body, sig] = token.split(".");
  const evil = Buffer.from(JSON.stringify({ ...JSON.parse(Buffer.from(body, "base64url")), exp: 9e12 })).toString("base64url");
  assert.equal((await appVerify(`${p}.${evil}.${sig}`, me.id, w, new Set())).reason, "bad_signature");
  const otherSeed = Buffer.alloc(32, 9).toString("base64url");
  const forged = await signToken({ p: PURPOSE_RESET, sub: me.id, jti: "x", iat: 1, exp: 9e12 }, otherSeed);
  assert.equal((await appVerify(forged, me.id, w, new Set())).reason, "bad_signature");
  const wrongPurpose = await signToken({ p: "rcv", sub: me.id, jti: "x", iat: 1, exp: 9e12 }, TEST_SEED);
  assert.equal((await appVerify(wrongPurpose, me.id, w, new Set())).reason, "wrong_purpose");
  for (const junk of ["", "abc", "vb1.x", "vb2.a.b", "vb1..", null, 5]) {
    assert.equal((await appVerify(junk, me.id, w, new Set())).ok, false);
  }
});

test("same answer for known and unknown: bad key, no email, unknown install, no mail sent", async () => {
  const w = await makeWorld({ limits: { resetPerInstallPerHour: 100 } });
  const me = await registered(w);
  const answers = [];
  answers.push(await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } }, ip: w.ipN(21) }));
  answers.push(await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: "NOT-A-REAL-KEY-0000" } }, ip: w.ipN(22) }));
  answers.push(await w.call("POST", "/v1/reset-email", { body: { install_id: "unknown-install-0000000", proof: { kind: "license", key: KEY } }, ip: w.ipN(23) }));
  answers.push(await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "recovery", token: "vb1.junk.junk" } }, ip: w.ipN(24) }));
  answers.push(await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "weird" } }, ip: w.ipN(25) }));
  for (const a of answers) {
    assert.equal(a.status, 202);
    assert.equal(a.text, answers[0].text);
  }
  assert.equal(w.mail.sent.length, 1); // only the first one was real
});

test("a mail service failure still gives the same answer", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  w.mail.fail = true;
  const r = await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  assert.equal(r.status, 202);
  assert.equal(r.text, '{"ok":true}');
});

test("rate limits count every ask, known or not (so 429 reveals nothing)", async () => {
  const w = await makeWorld({ limits: { resetPerInstallPerHour: 3 } });
  const me = await registered(w);
  const codes = [];
  for (let i = 0; i < 5; i++) {
    codes.push((await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: i % 2 ? KEY : "unknown-key-00000" } }, ip: w.ipN(30 + i) })).status);
  }
  assert.deepEqual(codes, [202, 202, 202, 429, 429]);
  assert.ok(w.mail.sent.length <= 3);
  // per ip
  const w2 = await makeWorld({ limits: { resetPerIpPerHour: 2 } });
  const codes2 = [];
  for (let i = 0; i < 4; i++) {
    codes2.push((await w2.call("POST", "/v1/reset-email", { body: { install_id: `unknown-install-00000${i}`, proof: { kind: "license", key: KEY } } })).status);
  }
  assert.deepEqual(codes2, [202, 202, 429, 429]);
});

test("bad shape is a 400 that does not depend on whether anything exists", async () => {
  const w = await makeWorld();
  assert.equal((await w.call("POST", "/v1/reset-email", { body: { install_id: "x" } })).status, 400);
  assert.equal((await w.call("POST", "/v1/reset-email", { body: { install_id: "unknown-install-0000000" } })).status, 400);
});

test("nothing about the email is stored", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } } });
  const dump = w.kv.dump();
  assert.ok(!dump.includes("buyer@example.test"));
  assert.ok(!dump.includes(KEY));
});

test("recovery email (Free user): code, proof, then reset mail to that address only", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  const email = "free.user@example.test";
  const s = await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email } });
  assert.equal(s.status, 202);
  const code = /Your code is (\d{6})/.exec(w.mail.sent[0].text)[1];
  assert.equal(w.mail.sent[0].to, email);
  // wrong code
  assert.equal((await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email, code: "000000" === code ? "111111" : "000000" } })).status, 400);
  // wrong install, wrong email
  const other = await registered(w);
  assert.equal((await w.call("POST", "/v1/recovery/verify", { body: { install_id: other.id, email, code } })).status, 400);
  assert.equal((await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email: "someone.else@example.test", code } })).status, 400);
  const v = await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email, code } });
  assert.equal(v.status, 200);
  assert.ok(v.json.proof.startsWith("vb1."));
  // reset with the proof goes to that address
  w.mail.sent.length = 0;
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "recovery", token: v.json.proof } } });
  assert.equal(w.mail.sent.length, 1);
  assert.equal(w.mail.sent[0].to, email);
  // the proof does not work for another install
  w.mail.sent.length = 0;
  await w.call("POST", "/v1/reset-email", { body: { install_id: other.id, proof: { kind: "recovery", token: v.json.proof } }, ip: w.ipN(60) });
  assert.equal(w.mail.sent.length, 0);
  // a reset token is not accepted as a recovery proof
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "license", key: KEY } }, ip: w.ipN(61) });
  const resetToken = tokenFrom(w.mail.sent[0].text);
  w.mail.sent.length = 0;
  await w.call("POST", "/v1/reset-email", { body: { install_id: me.id, proof: { kind: "recovery", token: resetToken } }, ip: w.ipN(62) });
  assert.equal(w.mail.sent.length, 0);
});

test("recovery code expires, and is rate limited", async () => {
  const w = await makeWorld({ limits: { recoveryVerifyPerInstallPerHour: 4, recoveryStartPerInstallPerDay: 2 } });
  const me = await registered(w);
  const email = "free.user@example.test";
  await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email } });
  const code = /(\d{6})/.exec(w.mail.sent[0].text)[1];
  w.clock.advance(25 * 60 * 1000);
  assert.equal((await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email, code } })).status, 400);
  // guessing is capped
  for (let i = 0; i < 3; i++) await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email, code: "12345" + i } });
  assert.equal((await w.call("POST", "/v1/recovery/verify", { body: { install_id: me.id, email, code } })).status, 429);
  // start is capped per install per day: the third ask is refused
  assert.equal((await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email } })).status, 202);
  assert.equal((await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email } })).status, 429);
});

test("recovery start gives the same answer for an unknown install and sends nothing", async () => {
  const w = await makeWorld();
  const me = await registered(w);
  const a = await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email: "a@example.test" }, ip: w.ipN(70) });
  const b = await w.call("POST", "/v1/recovery/start", { body: { install_id: "unknown-install-0000000", email: "a@example.test" }, ip: w.ipN(71) });
  assert.equal(a.text, b.text);
  assert.equal(w.mail.sent.length, 1);
  assert.equal((await w.call("POST", "/v1/recovery/start", { body: { install_id: me.id, email: "not-an-email" } })).status, 400);
});
