// BUTTON-STYLE.md, "How to apply" 3: no round or pill corner and no corner above 14px in web/ outside the round list.
// It reads every CSS rule (selector, then each declaration), so a long selector list or a longhand cannot hide a pill:
//   - any border-radius or border-*-radius that is 50% or more, 999px or any value of 100px or more, an alias token that holds one (--r-full), or a value above 14px
//   - any line in web/*.js or *.html that sets such a radius in a string
// The round list below holds EXACT selectors, one by one. A rule passes only when every selector in its list is on the list for that file.
// Usage: node tests/layout/no-pills-grep.js      (exit 1, with file:line and selector, on any hit that is not on the list)
const fs = require("fs");
const path = require("path");
const WEB = path.join(__dirname, "..", "..", "web");
const SKIP_FILES = /^$/; // Group chat and Huddle are included
const SKIP_DIRS = /^(vendor|kit|fonts|icons)\//;

// [file, exact selector, why it may stay round (or above 14px)]
const ROUND = [
  ["features/code-hood.css", ".ch-sw i::after", "switch knob"], ["features/code-parts.css", ".cp-sw i::after", "switch knob"],
  ["features/code.css", ".vx-dot", "status dot"], ["features/code-parts.css", ".kx-dot", "status dot"], ["features/code.css", ".vx-radio", "radio mark, not a button"], ["features/code.css", ".vx-opt[aria-checked=\"true\"] .vx-radio::after", "radio mark, not a button"], ["features/code.css", ".vx-noface", "a Bot's picture"],
  ["features/code.css", ".vx-stdot", "step number mark, not tapped"], ["features/proactive.css", ".pa-dot", "radio mark, not a button"], ["features/updates.css", ".up-mark", "status mark, not tapped"],
  ["features/rules.css", ".rl-mode-dot", "radio mark, not a button"], ["features/rules.css", ".rl-mode.on .rl-mode-dot::after", "radio mark, not a button"],
  ["styles.css", ".pm-dot", "radio mark, not a button"], ["styles.css", ".pm-opt.on .pm-dot::after", "radio mark, not a button"],
  ["seat.css", ".sp-face", "a person's picture"], ["setup/setup.css", ".dot", "status dot"],
  ["styles.css", ":root", "tokens: --r-full is the one pill token, used only by the round list"],
  ["styles.css", ".live-dot", "status dot"], ["styles.css", ".spin", "spinner"], ["styles.css", ".wk-dot", "status dot"],
  ["styles.css", ".cell .un-dot", "unread dot"], ["styles.css", ".switch", "the one round control"], ["styles.css", ".switch::after", "the knob of the switch"],
  ["styles.css", ".snav .dot", "status dot"], ["styles.css", ".who-btn .s::before", "status dot"], ["styles.css", ".watch .tile::after", "status dot"],
  ["styles.css", ".you-face", "Rob's picture"], ["styles.css", ".me:has(.you-face)", "Rob's picture"],
  ["styles.css", ".burst-check", "check mark on a finished card, not tapped"], ["styles.css", ".fc-badge", "check mark on a finished card, not tapped"],
  ["styles.css", ".d-cap-bar", "meter"], ["styles.css", ".sk-av", "loading placeholder of a face"], ["styles.css", ".wd-meter", "meter"],
  ["styles.css", ".wd-key .sw", "legend swatch of a chart, not tapped"], 
  ["features/shell.css", ".rl-dot", "status dot"], ["features/shell.css", ".rl-it.on .rl-sprint", "progress ring of a Sprint"], ["features/shell.css", ".rl-fi.on .rl-sprint", "progress ring of a Sprint"],
  ["features/voice.css", ".w-spin", "spinner"], ["features/voice.css", ".w-tick", "status tick, not tapped"],
  ["sober.css", ".me", "Rob's picture"], ["sober.css", ".hd-tick", "status tick"],
  ["faces.css", ".fw.working::before", "ring of a Bot face"], ["faces.css", ".fw .dot", "status dot on a face"], ["faces.css", ".fw .dot::after", "status dot on a face"],
  ["standard.css", ".rv-pin", "map-style pin on a review"],
  ["controls.css", ".k-pin", "map-style pin on a review"],
  ["features/artifacts.css", ".rv-pin", "map-style pin on a review"], ["features/artifacts.css", ".rv-cn", "number of a review pin"],
  ["features/artifacts.css", ".rv-warn", "status mark"], ["features/artifacts.css", ".rv-spin", "spinner"],
  ["features/artifacts.css", ".rv-stage.phone", "the drawn phone frame around a preview, not a control"],
  ["features/quote.css", ".q-sw", "switch (30 x 18, the same switch)"], ["features/quote.css", ".q-sw::after", "knob of the switch"],
  ["features/polish.css", ".composer-mic.recording::after", "recording dot"], ["features/polish.css", ".mb-mic.recording::after", "recording dot"],
  ["features/jobs.css", ".jb-dot", "status dot"], ["features/boardview.css", ".bv-st.warn::before", "status dot"],
  ["features/shell.css", ".cell.in-call .fw::after", "dot on a face"], ["features/shell.css", ".menu-strip .show-dot", "dot"],
  ["features/places.css", ".more-me .me", "Rob's picture"],
  ["features/activity.css", ".wd-mark", "status mark"], ["features/activity.css", ".wd-ubar", "meter"], ["features/activity.css", ".wd-bar", "meter"],
  ["features/files.css", ".mbf-state", "status mark on a file tile, not tapped"], ["features/files.css", ".mbf-state.review::after", "status dot"],
  ["features/frame.css", ".rm-side > .rm-label[data-need]::after", "dot"], ["features/tidy.css", ".sb-label[data-need]::after", "dot"],
  ["features/voice.css", ".vc::before", "glow behind the call"], ["features/voice.css", ".vc-live i", "status dot"], ["features/voice.css", ".vc-dots span::before", "three waiting dots"],
  ["features/voice.css", ".vc-ring", "ring around a face"], ["features/voice.css", ".vc-ring::before", "ring around a face"], ["features/voice.css", ".vc-ring::after", "ring around a face"], ["features/voice.css", ".vt-ring", "ring around a face"],
  ["features/rooms.css", ".rm-me", "Rob's picture"], ["features/rooms.css", ".rm-unread", "unread dot"],
  ["features/feed.css", ".fd-stackf img", "logo of a source, not tapped"], ["features/feed.css", ".fd-steps i", "status dot"], ["features/feed.css", ".fd-skc", "loading placeholder of a face"],
  ["features/feed.css", "html .fd-start .wt-face", "Bot face"],
  ["features/groups.css", ".gc-noface", "face placeholder"], ["features/huddles.css", ".hd-dot", "status dot"], ["features/huddles.css", ".hd-wtick", "status tick"],
  ["features/github.css", ".gh-n", "step number, not tapped"],
];
const OK = new Map(); for (const [f, s] of ROUND) { if (!OK.has(f)) OK.set(f, new Set()); OK.get(f).add(s); }

// 14px is the highest corner anywhere. Returns why a radius value is a fault, or "".
function badRadius(prop, val) {
  const v = val.replace(/!important/g, "").trim();
  if (/--r-full/.test(v)) return "uses --r-full";
  const toPx = (n, u) => (u === "px" ? n : u === "rem" || u === "em" ? n * 16 : u === "%" ? n * 0 : u === "vh" || u === "vw" || u === "dvh" ? 999 : 0);
  for (const m of v.matchAll(/(-?[\d.]+)(px|rem|em|%|vh|vw|dvh)?/g)) {
    const n = parseFloat(m[1]); const u = m[2] || "px";
    if (u === "%" && n >= 50) return `${n}% (round)`;
    if (u !== "%" && toPx(n, u) > 14) return `${m[0]} (above 14px)`;
  }
  return "";
}
function stripComments(s) { return s.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " ")); }

const bad = []; let seen = 0;
(function walk(dir) {
  for (const n of fs.readdirSync(dir)) {
    const p = path.join(dir, n), rel = path.relative(WEB, p).split(path.sep).join("/");
    if (fs.statSync(p).isDirectory()) { if (!SKIP_DIRS.test(rel + "/")) walk(p); continue; }
    if (!/\.(css|js|html)$/.test(n) || /\.min\.js$/.test(n) || rel === "sw.js") continue;
    if (!process.env.NOPILL_ALL && SKIP_FILES.test(rel)) continue;
    const text = fs.readFileSync(p, "utf8");
    if (n.endsWith(".css")) {
      const src = stripComments(text);
      const lineAt = (i) => src.slice(0, i).split("\n").length;
      for (const m of src.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        const sels = m[1].replace(/\s+/g, " ").trim().replace(/^@[^{]*$/, "").split(/\s*,\s*/).map((x) => x.trim()).filter(Boolean);
        for (const d of m[2].split(";")) {
          const k = d.indexOf(":"); if (k < 0) continue;
          const prop = d.slice(0, k).trim(), val = d.slice(k + 1).trim();
          const isRad = /^border(-[a-z]+)*-radius$/.test(prop), isTok = /^--r-[a-z]+$/.test(prop);
          if (!isRad && !isTok) continue;
          const why = isTok ? (prop === "--r-full" || /^--r-(xl|lg|md|sm|c|f|p|s)$/.test(prop) ? badRadius(prop, val) : "") : badRadius(prop, val);
          if (!why) continue;
          seen++;
          const ok = OK.get(rel);
          const off = sels.filter((s) => !(ok && ok.has(s)));
          // a :root token line is judged by the token: --r-full may be defined once
          if (isTok && ok && ok.has(":root") && prop === "--r-full") continue;
          if (off.length) bad.push(`${rel}:${lineAt(m.index + m[1].length)}  ${off.join(", ").slice(0, 110)} { ${prop}: ${val.slice(0, 40)} }  <- ${why}`);
        }
      }
    } else {
      text.split("\n").forEach((line, i) => { if (/border-?[Rr]adius['"]?\s*[:=]\s*['"]?[^;'"]*(50%|999)/.test(line) && !/var\(--r-c\)/.test(line)) { seen++; bad.push(`${rel}:${i + 1}  ${line.trim().slice(0, 120)}  <- radius set in a string`); } });
    }
  }
})(WEB);

if (bad.length) { console.error(`no-pills-grep: ${bad.length} hit(s) outside the round list:\n` + bad.join("\n")); process.exit(1); }
console.log(`no-pills-grep: ${seen} round or oversize radius(es) in web/, every one on the exact-selector round list.`);
