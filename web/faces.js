// Bot faces: "Blocks". A square tile built from simple shapes, like a small poster.
// Tile = a deep shade of the Bot's colour; parts = the Bot's colour; eyes = white with dark pupils and a tiny glimmer.
// Call: Faces.svg(shape, color, size, { state, seed }).
// The face has three layers: f-body (tile and parts), f-eyes (the expression), f-fx (small marks
// outside the eyes, such as thinking dots or a spark). CSS animates them per state.
(function () {
  const DARK = "#141518", WHITE = "#ffffff";
  const r = (x, y, w, h, rx, f) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${rx}" fill="${f}"/>`;
  const c = (cx, cy, rr, f) => `<circle cx="${cx}" cy="${cy}" r="${rr}" fill="${f}"/>`;
  const p = (d, f) => `<path d="${d}" fill="${f}"/>`;
  const ln = (d, w = 2.4, col = WHITE) => `<path d="${d}" fill="none" stroke="${col}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
  const mix = (hex, to, t) => {
    const a = parseInt(hex.slice(1), 16), b = parseInt(to.slice(1), 16);
    const ch = (s) => Math.round(((a >> s) & 255) * (1 - t) + ((b >> s) & 255) * t);
    return `rgb(${ch(16)},${ch(8)},${ch(0)})`;
  };
  let uid = 0;

  // Each shape: parts(k) draws the poster; eyes are anchors {x, y, h: half size, sq: square?}.
  const C = (x, y, h = 4.2) => ({ x, y, h, sq: false }), S = (x, y, h = 3.75) => ({ x, y, h, sq: true });
  const SHAPES = {
    visor: { parts: (k) => r(0, 17, 48, 14, 0, k), eyes: [C(17, 24), C(31, 24)] },
    sunrise: { parts: (k) => p("M9 43a15 15 0 0 1 30 0z", k), eyes: [S(16, 17), S(32, 17)] },
    corner: { parts: (k) => p("M5 5H29A24 24 0 0 1 5 29Z", k), eyes: [C(17.5, 32, 3.6), C(31, 26, 5.6)] },
    split: { parts: (k) => r(0, 0, 24, 48, 0, k) + r(27, 33, 10, 3.2, 1.6, k), eyes: [C(17, 22), C(31, 22)] },
    arch: { parts: (k) => p("M11 43V25a13 13 0 0 1 26 0v18z", k), eyes: [C(19, 27, 3.8), C(29, 27, 3.8)] },
    slope: { parts: (k) => p("M43 9V43H9Z", k), eyes: [S(15, 17, 3.5), S(27, 17, 3.5)] },
    ring: { parts: (k) => `<circle cx="24" cy="24" r="15.5" fill="none" stroke="${k}" stroke-width="2.6"/>` + `<g class="f-bead"><circle cx="13" cy="13" r="3.1" fill="${WHITE}" stroke="${DARK}" stroke-width="1.2"/></g>`, eyes: [C(19, 24.5, 3.5), C(29, 24.5, 3.5)] },
    bars: { parts: (k) => r(0, 8, 48, 5, 0, k) + r(0, 35, 48, 5, 0, k), eyes: [S(17, 24, 4), S(31, 24, 4)] },
    wave: { parts: (k) => p("M0 31C8 24 16 24 24 31S40 38 48 31V48H0Z", k), eyes: [C(17, 19), C(31, 19)] },
    steps: { parts: (k) => p("M5 43V36H17V28H29V20H43V43Z", k), eyes: [C(15, 16, 3.8), C(27, 16, 3.8)] },
  };

  // ---------- Eye pieces ----------
  const white = (e, sx = 1, sy = 1, dy = 0) => e.sq
    ? r(e.x - e.h * sx, e.y - e.h * sy + dy, e.h * 2 * sx, e.h * 2 * sy, Math.min(1.2, e.h * sy), WHITE)
    : `<ellipse cx="${e.x}" cy="${e.y + dy}" rx="${e.h * sx}" ry="${e.h * sy}" fill="${WHITE}"/>`;
  const pupil = (e, dx = 0.3, dy = 0.3, k = 0.5) => {
    const x = e.x + dx * e.h * 0.45, y = e.y + dy * e.h * 0.45, s = e.h * k;
    const ball = e.sq ? r(x - s, y - s, s * 2, s * 2, 0.6, DARK) : c(x, y, s, DARK);
    return ball + c(x - s * 0.38, y - s * 0.38, Math.max(0.45, s * 0.26), WHITE); // a hint of a glimmer
  };
  const open = (e, o = {}) => `<g class="eye">${white(e, o.s || 1, o.s || 1)}<g class="pupil">${pupil(e, o.dx ?? 0.3, o.dy ?? 0.3, o.k || 0.5)}</g>${o.glint ? c(e.x - e.h * 0.25, e.y - e.h * 0.3, e.h * 0.22, WHITE) : ""}</g>`;
  // Focused: the top lid comes down, so only the lower part of the eye shows.
  const focused = (e) => `<g class="eye">${white(e, 1, 0.55, e.h * 0.45)}${pupil(e, 0, 1.15, 0.42)}</g>`;
  const happy = (e) => ln(`M${e.x - e.h} ${e.y + e.h * 0.35}Q${e.x} ${e.y - e.h * 1.3} ${e.x + e.h} ${e.y + e.h * 0.35}`, Math.max(2.2, e.h * 0.6));
  const shut = (e) => ln(`M${e.x - e.h} ${e.y + 0.5}Q${e.x} ${e.y + e.h * 0.8} ${e.x + e.h} ${e.y + 0.5}`, Math.max(2, e.h * 0.5));
  const cross = (e) => { const h = e.h * 0.85; return ln(`M${e.x - h} ${e.y - h}L${e.x + h} ${e.y + h}M${e.x + h} ${e.y - h}L${e.x - h} ${e.y + h}`, Math.max(2.2, e.h * 0.55)); };
  // Brows sit just above an eye. tilt > 0 lifts the inner end (worried), tilt < 0 drops it (cross), lift raises both.
  const brow = (e, inner, tilt = 0, lift = 0) => {
    const y = e.y - e.h - 2.6 - lift, w = e.h * 0.95, inX = e.x + inner * w, outX = e.x - inner * w;
    return ln(`M${outX} ${y}L${inX} ${y - tilt}`, 2);
  };

  // ---------- States ----------
  // eyes(a, b): a is the left eye, b the right. fx: small marks drawn outside the eyes, top-right of the tile.
  const STATES = {
    idle: { label: "Idle", eyes: (a, b) => open(a) + open(b) },
    listening: {
      label: "Listening", eyes: (a, b) => open(a, { s: 1.15, dx: 0, dy: 0, glint: true }) + open(b, { s: 1.15, dx: 0, dy: 0, glint: true }),
      fx: () => `<g class="f-waves">${ln("M40 9a4 4 0 0 0 0-6", 2)}${ln("M44 11a7 7 0 0 0 0-10", 2)}</g>`,
    },
    thinking: {
      label: "Thinking", eyes: (a, b) => open(a, { dx: 0.7, dy: -0.75 }) + open(b, { dx: 0.7, dy: -0.75 }) + brow(b, -1, -1.6, 2),
      fx: () => `<g class="f-dots">${c(36, 4.5, 1.9, WHITE)}${c(41, 4.5, 1.9, WHITE)}${c(46, 4.5, 1.9, WHITE)}</g>`,
    },
    working: { label: "Working", eyes: (a, b) => focused(a) + focused(b) },
    eureka: {
      label: "Eureka", eyes: (a, b) => open(a, { s: 1.25, dx: 0, dy: 0, k: 0.36, glint: true }) + open(b, { s: 1.25, dx: 0, dy: 0, k: 0.36, glint: true }) + brow(a, 1, 0, 2.4) + brow(b, -1, 0, 2.4),
      fx: (k) => `<g class="f-rays">${ln("M41 7L45.5 2.5M43 12H48M36 2V-2.5", 2.4, mix(k, "#ffffff", 0.35))}</g>`,
    },
    success: {
      label: "Success", eyes: (a, b) => happy(a) + happy(b),
      fx: () => `<g class="f-spark">${p("M42 0.5L43.4 4.6L47.5 6L43.4 7.4L42 11.5L40.6 7.4L36.5 6L40.6 4.6Z", WHITE)}</g>`,
    },
    fail: {
      label: "Failed", eyes: (a, b) => cross(a) + cross(b),
      fx: () => `<g class="f-drop">${p("M42 1.5c2.2 3 3.6 5 3.6 6.6a3.6 3.6 0 0 1-7.2 0c0-1.6 1.4-3.6 3.6-6.6z", "#9ec5ff")}</g>`,
    },
    stuck: {
      label: "Stuck", eyes: (a, b) => open(a, { dx: -0.1, dy: 0.5 }) + open(b, { dx: -0.1, dy: 0.5 }) + brow(a, 1, 2.4) + brow(b, -1, 2.4),
      fx: () => `<g class="f-scribble">${ln("M36 7c2-5 4 3 6-1s3 2 5-2", 2)}</g>`,
    },
    needs: { label: "Needs you", eyes: (a, b) => open(a, { s: 1.08, dx: 0, dy: 0 }) + open(b, { s: 1.08, dx: 0, dy: 0 }) + brow(a, 1, 0, 1.4) + brow(b, -1, 0, 1.4) },
    asleep: {
      label: "Asleep", eyes: (a, b) => shut(a) + shut(b),
      fx: () => `<g class="f-z"><text x="38" y="8" font-family="Inter, system-ui, sans-serif" font-weight="800" font-size="9" fill="${WHITE}">z</text></g>`,
    },
  };

  const hash = (s) => [...s].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) >>> 0, 7);
  function svg(shape, color, size = 48, o = {}) {
    const s = SHAPES[shapeFor(shape)], st = STATES[o.state] ? o.state : "idle", def = STATES[st];
    const id = `fb${++uid}`, h = hash(o.seed || shape + color), tile = mix(color, "#000000", 0.62);
    const [a, b] = s.eyes;
    const style = `width:${size}px;height:${size}px;--blink:${6 + (h % 5)}s;--blink-delay:-${h % 7}s`;
    return `<svg class="face" data-state="${st}" viewBox="0 0 48 48" width="${size}" height="${size}" style="${style}" aria-label="${def.label}">` +
      `<defs><clipPath id="${id}"><rect x="5" y="5" width="38" height="38" rx="9"/></clipPath></defs>` +
      `<g class="f-body">${r(5, 5, 38, 38, 9, tile)}<g clip-path="url(#${id})">${s.parts(color)}</g></g>` +
      `<g class="f-eyes">${def.eyes(a, b)}</g>${def.fx ? `<g class="f-fx">${def.fx(color)}</g>` : ""}</svg>`;
  }

  // Bots saved before Blocks keep their stored shape id; this maps every old id to a Blocks shape.
  // Order of lookup: a Blocks name as is, then the old robot names, then the even older names.
  const LEGACY = {
    waddle: "visor", square: "bars", gear: "ring", heart: "split", drop: "arch", cloud: "sunrise",
    onigiri: "slope", pebble: "corner", bean: "split", jelly: "arch", gem: "slope", peanut: "visor",
    round: "visor", star: "ring", flower: "ring", scallop: "ring", splat: "corner", blob: "corner",
    egg: "arch", wide: "bars", triangle: "slope", pentagon: "slope", hexagon: "sunrise",
  };
  const shapeFor = (stored) => (SHAPES[stored] ? stored : LEGACY[stored] || "visor");

  // A2: a Bot's mood from its jobs, so the face and the job list never disagree. This is the only copy of these rules.
  // jobs: [{ status, stopReason?, planning?, lastProgressAt? (or progressAt), finishedAt? }]
  //   status: "working" | "needs" (or "needs_you") | "review" | "done" | "failed" | "stopped" | "queued"
  //   Only a failed run is a failure: "failed", or "stopped" with stopReason "error". A stop by the owner,
  //   the budget or the notes limit (or with no reason) is calm and adds no mood, so the Bot shows idle or asleep.
  // A Bot with several jobs shows the most urgent mood, in PRIORITY order.
  const PRIORITY = ["needs", "fail", "stuck", "working", "thinking", "eureka", "listening", "success", "asleep", "idle"];
  function jobMood(j, now, stuckMs, successMs) {
    switch (j.status) {
      case "needs": case "needs_you": return "needs";
      case "failed": return "fail";
      case "stopped": return j.stopReason === "error" ? "fail" : null;
      case "working": {
        if (j.planning) return "thinking";
        const progress = j.lastProgressAt ?? j.progressAt;
        return progress != null && now - progress > stuckMs ? "stuck" : "working";
      }
      case "review": return "eureka";
      case "done": return j.finishedAt != null && now - j.finishedAt < successMs ? "success" : null;
      default: return null; // queued, or anything unknown: no mood
    }
  }
  function moodOf(jobs = [], o = {}) {
    const now = o.now ?? Date.now(), stuckMs = o.stuckAfterMs ?? 10 * 60e3, successMs = o.successMs ?? 8e3, asleepMs = o.asleepAfterMs ?? 12 * 3600e3;
    const moods = jobs.map((j) => jobMood(j, now, stuckMs, successMs)).filter(Boolean);
    if (o.typing) moods.push("listening");
    if (!moods.length && o.lastActivityAt != null && now - o.lastActivityAt > asleepMs) moods.push("asleep");
    return PRIORITY.find((m) => moods.includes(m)) || "idle";
  }

  // Colours a person may pick. The 12 swatches, plus "any colour" from a hue slider at fixed saturation and lightness.
  // Amber and orange hues are refused everywhere: amber means "needs you". Too dark or too grey colours are refused too,
  // because the face's tile is the colour mixed 62% toward black and would vanish. The server runs the same rule.
  const SWATCHES = ["#3b82f6", "#4cc06a", "#8b5cf6", "#e64a9c", "#4fb5a5", "#e5484d", "#9a6b3f", "#f5f5f5", "#7a7a7a", "#2bb3d9", "#c9d43b", "#6b5cf0"];
  const AMBER_HUES = [18, 58]; // degrees, inclusive
  const hsl = (hex) => {
    const n = parseInt(hex.slice(1), 16), R = ((n >> 16) & 255) / 255, G = ((n >> 8) & 255) / 255, B = (n & 255) / 255;
    const mx = Math.max(R, G, B), mn = Math.min(R, G, B), l = (mx + mn) / 2, d = mx - mn;
    if (!d) return { h: 0, s: 0, l };
    const s = d / (1 - Math.abs(2 * l - 1));
    const h = mx === R ? ((G - B) / d + 6) % 6 : mx === G ? (B - R) / d + 2 : (R - G) / d + 4;
    return { h: h * 60, s, l };
  };
  function colorOk(hex) {
    if (!/^#[0-9a-f]{6}$/i.test(hex || "")) return false;
    if (SWATCHES.includes(hex.toLowerCase())) return true;
    const { h, s, l } = hsl(hex);
    if (s > 0.25 && h >= AMBER_HUES[0] && h <= AMBER_HUES[1]) return false;
    return l >= 0.35 && l <= 0.92;
  }
  // The slider: hue 0..359 to a colour at fixed saturation 70% and lightness 58%; amber hues are skipped (null).
  function hueColor(deg) {
    const h = ((Math.round(deg) % 360) + 360) % 360;
    if (h >= AMBER_HUES[0] && h <= AMBER_HUES[1]) return null;
    const s = 0.7, l = 0.58, k = (n) => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
    const f = (n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
    return "#" + [f(0), f(8), f(4)].map((x) => x.toString(16).padStart(2, "0")).join("");
  }

  window.Faces = { SHAPES, STATES, LEGACY, PRIORITY, SWATCHES, shapeFor, moodOf, svg, colorOk, hueColor };
})();
