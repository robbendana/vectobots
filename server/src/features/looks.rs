//! The colour and shape of new Bots (faces thread, spec 0.22.5). Used by "Build my team" in lanes.rs.

// Pick colour + shape for new Bots so every face looks deliberate (faces thread, Nov 17).
// Pure function: no randomness, same input -> same output. Call it ONCE when the lead Bot's
// proposal card is built, store the looks in the proposal, and create the Bots from the stored
// looks on approval (do not recompute), so the card shows exactly the face each Bot gets.

/// Blocks palette in preference order. Leaves out orange #e8702e and amber #e9a23b
/// (amber means "needs you"). Neutrals last.
pub const BLOCKS_COLORS: [&str; 12] = ["#3b82f6", "#4cc06a", "#8b5cf6", "#e64a9c", "#4fb5a5", "#2bb3d9", "#6b5cf0", "#e5484d", "#9a6b3f", "#c9d43b", "#f5f5f5", "#7a7a7a"];
pub const BLOCKS_SHAPES: [&str; 10] = ["visor", "sunrise", "corner", "split", "arch", "slope", "ring", "bars", "wave", "steps"];

/// Old shape ids map to Blocks shapes exactly like Faces.LEGACY in web/faces.js.
fn blocks_shape(s: &str) -> &str {
    match s {
        "waddle" | "peanut" | "round" => "visor", "square" | "wide" => "bars",
        "gear" | "star" | "flower" | "scallop" => "ring", "heart" | "bean" => "split",
        "drop" | "jelly" | "egg" => "arch", "cloud" | "hexagon" => "sunrise",
        "onigiri" | "gem" | "triangle" | "pentagon" => "slope", "pebble" | "splat" | "blob" => "corner",
        s if BLOCKS_SHAPES.contains(&s) => s, _ => "visor",
    }
}

/// wall: (color, shape) of every Bot that exists now (all of them, any team).
/// team: (color, shape) of the Bots in the team the new ones join (the proposing lead Bot and its team).
/// n: how many new Bots (2..=4 on the "Build my team" card).
/// Rule: colour = least used on the wall, ties by palette order (so unused colours first).
///       shape  = least used in the team (incl. new ones), then least used on the wall, then shape order.
///       Never the same colour AND shape as an existing Bot while another choice exists (falls out of the rule).
pub fn next_looks(wall: &[(String, String)], team: &[(String, String)], n: usize) -> Vec<(&'static str, &'static str)> {
    let mut wall_c: Vec<usize> = BLOCKS_COLORS.iter().map(|c| wall.iter().filter(|(w, _)| w.eq_ignore_ascii_case(c)).count()).collect();
    let mut wall_s: Vec<usize> = BLOCKS_SHAPES.iter().map(|s| wall.iter().filter(|(_, w)| blocks_shape(w) == *s).count()).collect();
    let mut team_s: Vec<usize> = BLOCKS_SHAPES.iter().map(|s| team.iter().filter(|(_, w)| blocks_shape(w) == *s).count()).collect();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let ci = (0..BLOCKS_COLORS.len()).min_by_key(|&i| (wall_c[i], i)).unwrap();
        let si = (0..BLOCKS_SHAPES.len()).min_by_key(|&i| (team_s[i], wall_s[i], i)).unwrap();
        wall_c[ci] += 1; wall_s[si] += 1; team_s[si] += 1;
        out.push((BLOCKS_COLORS[ci], BLOCKS_SHAPES[si]));
    }
    out
}

/// A colour the owner may give a Bot ("any colour", round 4): one of the swatches, or any "#rrggbb" that is not amber or
/// orange (saturation above 0.25 with a hue of 18 to 58 degrees: amber means "needs you") and has a lightness from 0.35 to
/// 0.92. The same rule as `Faces.colorOk` in web/faces.js.
pub fn color_ok(c: &str) -> bool {
    if BLOCKS_COLORS.iter().any(|x| x.eq_ignore_ascii_case(c)) {
        return true;
    }
    if c.len() != 7 || !c.starts_with('#') || !c[1..].chars().all(|x| x.is_ascii_hexdigit()) {
        return false;
    }
    let ch = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
    let (r, g, b) = (ch(1), ch(3), ch(5));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let amber = s > 0.25 && (18.0..=58.0).contains(&h);
    !amber && (0.35..=0.92).contains(&l)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(c: &str, s: &str) -> (String, String) { (c.into(), s.into()) }
    #[test]
    fn empty_wall_gets_first_colours_and_distinct_shapes() {
        assert_eq!(next_looks(&[], &[], 3), vec![("#3b82f6", "visor"), ("#4cc06a", "sunrise"), ("#8b5cf6", "corner")]);
    }
    #[test]
    fn skips_used_colours_and_team_shapes_and_maps_old_ids() {
        let anchor = b("#3B82F6", "waddle"); // old id -> visor
        let wall = vec![anchor.clone(), b("#4cc06a", "ring"), b("#e8702e", "gear")]; // orange is ignored
        let got = next_looks(&wall, &[anchor], 4);
        assert_eq!(got.iter().map(|l| l.0).collect::<Vec<_>>(), ["#8b5cf6", "#e64a9c", "#4fb5a5", "#2bb3d9"]);
        let shapes: Vec<_> = got.iter().map(|l| l.1).collect();
        assert!(!shapes.contains(&"visor") && !shapes.contains(&"ring"), "{shapes:?}");
        let mut d = shapes.clone(); d.sort(); d.dedup(); assert_eq!(d.len(), 4);
    }
    #[test]
    fn full_wall_reuses_least_used_never_amber() {
        let wall: Vec<_> = BLOCKS_COLORS.iter().zip(BLOCKS_SHAPES.iter().cycle()).map(|(c, s)| b(c, s)).collect();
        let got = next_looks(&wall, &[], 2);
        assert_eq!(got[0].0, "#3b82f6"); assert_ne!(got[1].0, got[0].0);
        assert!(got.iter().all(|l| l.0 != "#e9a23b" && l.0 != "#e8702e"));
        assert_ne!(got[0].1, got[1].1);
    }
    #[test]
    fn any_colour_keeps_amber_for_needs_you() {
        assert!(BLOCKS_COLORS.iter().all(|c| color_ok(c)), "every swatch is allowed");
        assert!(color_ok("#22c3a0") && color_ok("#5A7BFF"), "a hue off the swatches is allowed");
        assert!(!color_ok("#e9a23b") && !color_ok("#e8702e"), "amber and orange are refused");
        assert!(!color_ok("#101010") && !color_ok("#fdfdfd"), "too dark or too light is refused");
        assert!(!color_ok("blue") && !color_ok("#12345") && !color_ok("#gg0000"), "not #rrggbb");
    }
    #[test]
    fn same_input_same_output() {
        let w = vec![b("#8b5cf6", "arch")];
        assert_eq!(next_looks(&w, &w, 3), next_looks(&w, &w, 3));
    }
}
