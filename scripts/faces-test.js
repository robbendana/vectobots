const assert = require('assert'); global.window = {}; require(require("path").join(__dirname, "../web/faces.js")); const { moodOf, svg, shapeFor } = window.Faces;
const now = 1e9, j = (status, x = {}) => ({ status, ...x });
assert.equal(moodOf([], { now }), 'idle');
assert.equal(moodOf([], { now, lastActivityAt: now - 13 * 3600e3 }), 'asleep');
assert.equal(moodOf([j('working')], { now }), 'working');
assert.equal(moodOf([j('working', { planning: true })], { now }), 'thinking');
assert.equal(moodOf([j('working', { lastProgressAt: now - 11 * 60e3 })], { now }), 'stuck');
assert.equal(moodOf([j('review')], { now }), 'eureka');
assert.equal(moodOf([j('done', { finishedAt: now - 3e3 })], { now }), 'success');
assert.equal(moodOf([j('done', { finishedAt: now - 9e3 })], { now }), 'idle');
assert.equal(moodOf([j('stopped')], { now }), 'idle');
assert.equal(moodOf([j('stopped', { stopReason: 'error' })], { now }), 'fail');
for (const r of ['owner', 'budget', 'notes']) assert.equal(moodOf([j('stopped', { stopReason: r })], { now }), 'idle');
assert.equal(moodOf([j('stopped', { stopReason: 'owner' })], { now, lastActivityAt: now - 13 * 3600e3 }), 'asleep');
assert.equal(moodOf([j('stopped', { stopReason: 'owner' }), j('working')], { now }), 'working');
assert.equal(moodOf([j('failed')], { now }), 'fail');
assert.equal(moodOf([j('needs_you')], { now }), 'needs');
assert.equal(moodOf([j('queued')], { now }), 'idle');
assert.equal(moodOf([j('working', { progressAt: now - 11 * 60e3 })], { now }), 'stuck');
assert.equal(moodOf([j('working'), j('needs'), j('failed')], { now }), 'needs');
assert.equal(moodOf([j('working'), j('failed')], { now }), 'fail');
assert.equal(moodOf([j('review')], { now, typing: true }), 'eureka');
assert.equal(moodOf([], { now, typing: true, lastActivityAt: 0 }), 'listening');
for (const s of ['idle','listening','thinking','working','eureka','success','fail','stuck','needs','asleep']) assert.ok(svg('waddle', '#3b82f6', 24, { state: s }).includes(`data-state="${s}"`));
assert.equal(shapeFor('gear'), 'ring');
console.log('faces: all checks passed');

// Round 4: 10 shapes, the colour rule and the hue slider.
{
  const F = global.window.Faces;
  const assert = require("assert");
  assert.deepStrictEqual(Object.keys(F.SHAPES).slice(-2), ["wave", "steps"]);
  assert.strictEqual(Object.keys(F.SHAPES).length, 10);
  for (const c of F.SWATCHES) assert.ok(F.colorOk(c), `swatch ${c} must be allowed`);
  for (const c of ["#e9a23b", "#e8702e", "#f2a93b", "#ffbf00"]) assert.ok(!F.colorOk(c), `${c} is amber/orange and must be refused`);
  for (const c of ["#111111", "#2a0a0a", "nope", "#fff"]) assert.ok(!F.colorOk(c), `${c} must be refused`);
  for (let h = 0; h < 360; h++) { const c = F.hueColor(h); if (c) assert.ok(F.colorOk(c), `slider hue ${h} gives ${c}, which the rule refuses`); }
  assert.strictEqual(F.hueColor(40), null);
  for (const sh of ["wave", "steps"]) for (const st of Object.keys(F.STATES)) assert.ok(F.svg(sh, "#3b82f6", 48, { state: st }).includes(`data-state="${st}"`));
  console.log("faces round 4: all checks passed");
}
