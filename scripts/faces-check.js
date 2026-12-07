// Browser check for web/faces.js + web/faces.css on their own (before they are wired into app.js).
// Renders every mood at laptop (1280x633) and phone (390x844) size, with motion on and with reduced motion,
// and fails on a script error, a missing face, sideways scrolling, motion under reduced motion, or a missing amber dot.
// Run: node scripts/faces-check.js [outDir]   (outDir gets faces-laptop.png and faces-phone.png)
const { chromium } = require('playwright');
const fs = require('fs'), os = require('os'), path = require('path');
const web = path.join(__dirname, '../web'), out = process.argv[2] || os.tmpdir();
const html = `<!doctype html><html><head><meta charset="utf-8"><link rel="stylesheet" href="file://${web}/faces.css">
<style>svg{stroke:currentColor;stroke-width:1.6;fill:none}body{color:#fff;background:#08090a;margin:0}.g{display:flex;flex-wrap:wrap;gap:14px;padding:16px}</style></head><body><div class="g" id="g"></div>
<script src="file://${web}/faces.js"></script><script>
const S = Object.keys(Faces.STATES), SH = Object.keys(Faces.SHAPES), T = ["steady","calm","eager","curious","playful","precise","sleepy","punctual"];
const size = innerWidth < 500 ? 48 : 44;
document.getElementById("g").innerHTML = S.map((s, i) => '<span class="fw ' + s + (i % 2 ? ' in-list' : '') + '" data-temper="' + T[i % 8] + '" style="--c:#3b82f6">' +
  Faces.svg(SH[i % 8], "#3b82f6", size, { state: s, seed: s }) + (s === "needs" ? '<i class="dot"></i>' : '') + '</span>').join("") +
  '<span class="fw idle" id="old">' + Faces.svg("waddle", "#4cc06a", 24) + '</span>';
</script></body></html>`;
const page = path.join(os.tmpdir(), 'faces-check.html'); fs.writeFileSync(page, html);
(async () => {
  const b = await chromium.launch(); const fails = [];
  for (const [name, vp, ds] of [['laptop', { width: 1280, height: 633 }, 1.5], ['phone', { width: 390, height: 844 }, 2]]) {
    for (const rm of ['no-preference', 'reduce']) {
      const p = await b.newPage({ viewport: vp, deviceScaleFactor: ds, reducedMotion: rm }); const errs = [];
      p.on('pageerror', (e) => errs.push(e.message));
      await p.goto('file://' + page); await p.waitForTimeout(400);
      const r = await p.evaluate(() => {
        const fws = [...document.querySelectorAll('.fw')];
        const dot = document.querySelector('.fw.needs .dot');
        return {
          faces: document.querySelectorAll('svg.face').length,
          moving: fws.filter((f) => getComputedStyle(f.querySelector('.face')).animationName !== 'none').length,
          tiny: fws.filter((f) => f.querySelector('svg').getBoundingClientRect().width < 20).length,
          sideways: document.documentElement.scrollWidth > innerWidth,
          dot: dot ? getComputedStyle(dot).backgroundColor : 'none',
          old: document.querySelector('#old svg').innerHTML.length > 100,
          // The page above strokes every svg, like an icon rule in the app: no filled shape of a face may get an outline.
          outlined: [...document.querySelectorAll('svg.face :is(rect, circle, ellipse, path, polygon)')].filter((el) => !el.hasAttribute('stroke') && getComputedStyle(el).stroke !== 'none').length,
        };
      });
      const tag = `${name}/${rm}`;
      if (errs.length) fails.push(`${tag}: script errors ${errs}`);
      if (r.faces !== 11) fails.push(`${tag}: ${r.faces} faces, expected 11`);
      if (r.tiny) fails.push(`${tag}: ${r.tiny} faces under 20 px`);
      if (r.sideways) fails.push(`${tag}: page scrolls sideways`);
      if (r.dot !== 'rgb(242, 169, 59)') fails.push(`${tag}: amber dot is ${r.dot}`);
      if (!r.old) fails.push(`${tag}: an old shape id drew nothing`);
      if (r.outlined) fails.push(`${tag}: ${r.outlined} filled face shapes get an outline from a page svg rule`);
      if (rm === 'reduce' && r.moving) fails.push(`${tag}: ${r.moving} faces still move under reduced motion`);
      if (rm !== 'reduce' && r.moving !== 11) fails.push(`${tag}: only ${r.moving} of 11 faces move`);
      if (rm !== 'reduce') await p.screenshot({ path: path.join(out, `faces-${name}.png`) });
      await p.close();
    }
  }
  await b.close();
  if (fails.length) { console.error(fails.join('\n')); process.exit(1); }
  console.log('faces-check: laptop and phone, motion on and reduced: all checks passed');
})();
