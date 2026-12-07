//! Design canvas: a Bot lays out screens and graphics as artboards (phone, laptop, free size) holding layers
//! (text, boxes, circles, lines, pictures) as a small JSON "scene". The server checks the scene and stores it as a small HTML page
//! (so pins, versions and the four buttons work like on any board); the kit (`/kit/design-1.js`) draws it. The owner can edit it by hand;
//! every save is a NEW version, never an overwrite.
//!
//! - `botctl artifact publish --kind canvas --file design.json` (Bot): handled in `artifacts::publish`, which calls `validate_scene` and `scene_page`.
//! - `GET /api/artifacts/{id}/canvas` and `POST /api/artifacts/{id}/canvas` (user only): read the newest scene, save an edit.
//! - `POST /api/artifact/scene` (Bot, `botctl artifact scene <id>`) is shared with whiteboards (see `board::bot_scene`).
use super::board::{EDITED_NOTE, SaveError, Saved, mark_owner_edit, scene_of};
use super::*;
use std::collections::HashSet;

pub const MAX_ARTBOARDS: usize = 12;
pub const MAX_LAYERS: usize = 150;
pub const MAX_TEXT: usize = 400;
pub const MAX_SCENE: usize = 512 * 1024;
const MAX_COORD: f64 = 100_000.0;
const SPLIT: &str = "Split it into two designs.";
const ARTBOARD_KEYS: &[&str] = &["id", "name", "x", "y", "w", "h", "fill", "layers"];
const LAYER_KEYS: &[&str] = &["id", "type", "name", "x", "y", "w", "h", "text", "fill", "stroke", "strokeWidth", "color", "size", "weight", "align", "radius", "opacity", "src"];
const LAYER_TYPES: &[&str] = &["text", "rect", "ellipse", "line", "image"];
const WEIGHTS: &[&str] = &["normal", "bold"];
const ALIGNS: &[&str] = &["left", "center", "right"];

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn unknown(o: &serde_json::Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    match o.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{what}: I don't know the field \"{k}\". Use only: {}.", allowed.join(", "))),
        None => Ok(()),
    }
}

fn number(o: &serde_json::Map<String, Value>, key: &str, what: &str, lo: f64, hi: f64) -> Result<Option<Value>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if f.is_finite() && f >= lo && f <= hi => Ok(Some(Value::Number(n.clone()))),
            _ => Err(format!("{what}: \"{key}\" must be a number from {lo} to {hi}.")),
        },
        Some(_) => Err(format!("{what}: \"{key}\" must be a number.")),
    }
}

/// A colour is `#rgb`, `#rrggbb` or `none` (written in lower case).
fn colour(o: &serde_json::Map<String, Value>, key: &str, what: &str) -> Result<Option<Value>, String> {
    let bad_colour = || format!("{what}: \"{key}\" must be a colour like #1a1a1a, #fff or none.");
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let t = s.trim().to_lowercase();
            let hex = t.strip_prefix('#').is_some_and(|h| (h.len() == 3 || h.len() == 6) && h.chars().all(|c| c.is_ascii_hexdigit()));
            if t == "none" || hex { Ok(Some(json!(t))) } else { Err(bad_colour()) }
        }
        Some(_) => Err(bad_colour()),
    }
}

fn word(o: &serde_json::Map<String, Value>, key: &str, what: &str, allowed: &[&str]) -> Result<Option<Value>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if allowed.contains(&s.as_str()) => Ok(Some(json!(s))),
        Some(_) => Err(format!("{what}: \"{key}\" must be one of: {}.", allowed.join(", "))),
    }
}

fn short_name(o: &serde_json::Map<String, Value>, what: &str) -> Result<Option<String>, String> {
    match o.get("name") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let t = s.trim().to_string();
            if t.chars().count() > 60 { Err(format!("{what}: \"name\" is over 60 characters. Say it shorter.")) } else { Ok(Some(t)) }
        }
        Some(_) => Err(format!("{what}: \"name\" must be words in quotes.")),
    }
}

/// Checks a scene and returns it in one normal shape: every artboard has `id`, `name`, `x`, `y`, `w`, `h`, `fill`, `layers`; every layer has
/// `id`, `type`, `x`, `y`, `w`, `h` (a text layer also `text`); the other fields stay only when given. Errors are plain words for the Bot (or the app).
pub fn validate_scene(v: &Value) -> Result<Value, String> {
    let o = v.as_object().ok_or("A scene is a JSON object with \"artboards\".")?;
    if v.to_string().len() > MAX_SCENE {
        return Err(format!("That scene is over {} KB. {SPLIT}", MAX_SCENE / 1024));
    }
    unknown(o, &["v", "artboards"], "Scene")?;
    match o.get("v") {
        None | Some(Value::Null) => {}
        Some(n) if n.as_i64() == Some(1) => {}
        Some(_) => return Err("Scene: \"v\" must be 1.".into()),
    }
    let boards_in = match o.get("artboards") {
        None | Some(Value::Null) => &Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("Scene: \"artboards\" must be a list.".into()),
    };
    if boards_in.len() > MAX_ARTBOARDS {
        return Err(format!("That design has {} artboards. The most is {MAX_ARTBOARDS}. {SPLIT}", boards_in.len()));
    }
    let mut bids: HashSet<String> = HashSet::new();
    let mut boards = Vec::with_capacity(boards_in.len());
    let mut next_x = 0.0f64;
    for (i, b) in boards_in.iter().enumerate() {
        let b = b.as_object().ok_or_else(|| format!("Artboard {}: it must be an object.", i + 1))?;
        let id = match b.get("id") {
            Some(Value::String(s)) if id_ok(s) => s.clone(),
            _ => return Err(format!("Artboard {}: \"id\" must be 1 to 40 letters, numbers, - or _.", i + 1)),
        };
        let what = format!("Artboard \"{id}\"");
        unknown(b, ARTBOARD_KEYS, &what)?;
        if !bids.insert(id.clone()) {
            return Err(format!("{what}: that id is used twice."));
        }
        let (x, y) = (number(b, "x", &what, -MAX_COORD, MAX_COORD)?, number(b, "y", &what, -MAX_COORD, MAX_COORD)?);
        let (w, h) = (number(b, "w", &what, 120.0, 4000.0)?, number(b, "h", &what, 120.0, 4000.0)?);
        let w = w.unwrap_or(json!(1280));
        let h = h.unwrap_or(json!(800));
        let x = x.unwrap_or(json!(next_x));
        let y = y.unwrap_or(json!(0));
        next_x = x.as_f64().unwrap_or(0.0) + w.as_f64().unwrap_or(0.0) + 80.0;
        let layers_in = match b.get("layers") {
            None | Some(Value::Null) => &Vec::new(),
            Some(Value::Array(a)) => a,
            Some(_) => return Err(format!("{what}: \"layers\" must be a list.")),
        };
        if layers_in.len() > MAX_LAYERS {
            return Err(format!("{what} has {} layers. The most is {MAX_LAYERS}. {SPLIT}", layers_in.len()));
        }
        let mut lids: HashSet<String> = HashSet::new();
        let mut layers = Vec::with_capacity(layers_in.len());
        for (j, l) in layers_in.iter().enumerate() {
            let l = l.as_object().ok_or_else(|| format!("{what}, layer {}: it must be an object.", j + 1))?;
            let lid = match l.get("id") {
                Some(Value::String(s)) if id_ok(s) => s.clone(),
                _ => return Err(format!("{what}, layer {}: \"id\" must be 1 to 40 letters, numbers, - or _.", j + 1)),
            };
            let lw = format!("{what}, layer \"{lid}\"");
            unknown(l, LAYER_KEYS, &lw)?;
            if !lids.insert(lid.clone()) {
                return Err(format!("{lw}: that id is used twice."));
            }
            let typ = match l.get("type") {
                Some(Value::String(s)) if LAYER_TYPES.contains(&s.as_str()) => s.as_str(),
                None | Some(Value::Null) => return Err(format!("{lw}: \"type\" is needed: {}.", LAYER_TYPES.join(", "))),
                Some(_) => return Err(format!("{lw}: \"type\" must be one of: {}.", LAYER_TYPES.join(", "))),
            };
            let mut out = serde_json::Map::new();
            out.insert("id".into(), json!(lid));
            out.insert("type".into(), json!(typ));
            if let Some(n) = short_name(l, &lw)? {
                out.insert("name".into(), json!(n));
            }
            for k in ["x", "y"] {
                out.insert(k.into(), number(l, k, &lw, -MAX_COORD, MAX_COORD)?.unwrap_or(json!(0)));
            }
            out.insert("w".into(), number(l, "w", &lw, 8.0, 4000.0)?.unwrap_or(json!(100)));
            out.insert("h".into(), number(l, "h", &lw, 8.0, 4000.0)?.unwrap_or(json!(40)));
            match l.get("text") {
                None | Some(Value::Null) => {
                    if typ == "text" {
                        out.insert("text".into(), json!(""));
                    }
                }
                Some(Value::String(s)) => {
                    if typ != "text" {
                        return Err(format!("{lw}: only a text layer has \"text\"."));
                    }
                    let t = s.trim().to_string();
                    if t.chars().count() > MAX_TEXT {
                        return Err(format!("{lw}: the text is over {MAX_TEXT} characters. Say it shorter."));
                    }
                    out.insert("text".into(), json!(t));
                }
                Some(_) => return Err(format!("{lw}: \"text\" must be words in quotes.")),
            }
            for k in ["fill", "stroke", "color"] {
                if let Some(c) = colour(l, k, &lw)? {
                    out.insert(k.into(), c);
                }
            }
            for (k, lo, hi) in [("strokeWidth", 0.0, 40.0), ("size", 8.0, 200.0), ("radius", 0.0, 500.0), ("opacity", 0.0, 1.0)] {
                if let Some(n) = number(l, k, &lw, lo, hi)? {
                    out.insert(k.into(), n);
                }
            }
            if let Some(w) = word(l, "weight", &lw, WEIGHTS)? {
                out.insert("weight".into(), w);
            }
            if let Some(a) = word(l, "align", &lw, ALIGNS)? {
                out.insert("align".into(), a);
            }
            match l.get("src") {
                None | Some(Value::Null) => {}
                Some(s) => {
                    if typ != "image" {
                        return Err(format!("{lw}: only an image layer has \"src\"."));
                    }
                    let n = s.as_i64().map(|n| n.to_string()).or_else(|| s.as_str().map(|t| t.trim().to_string())).filter(|t| !t.is_empty() && t.len() <= 12 && t.chars().all(|c| c.is_ascii_digit()));
                    out.insert("src".into(), json!(n.ok_or_else(|| format!("{lw}: \"src\" must be the number of a file in the Library, such as \"12\"."))?));
                }
            }
            layers.push(Value::Object(out));
        }
        let mut ab = serde_json::Map::new();
        ab.insert("id".into(), json!(id));
        ab.insert("name".into(), json!(short_name(b, &what)?.filter(|n| !n.is_empty()).unwrap_or_else(|| "Artboard".into())));
        ab.insert("x".into(), x);
        ab.insert("y".into(), y);
        ab.insert("w".into(), w);
        ab.insert("h".into(), h);
        ab.insert("fill".into(), colour(b, "fill", &what)?.unwrap_or(json!("#ffffff")));
        ab.insert("layers".into(), Value::Array(layers));
        boards.push(Value::Object(ab));
    }
    Ok(json!({ "v": 1, "artboards": boards }))
}

const OPEN: &str = "<script type=\"application/json\" id=\"scene\">";

/// The page that is stored for a scene. The scene sits in a JSON script (every `<` written as `<`, so nothing in a label can close it);
/// the kit draws it. The title is escaped.
pub fn scene_page(title: &str, scene: &Value) -> String {
    let json = serde_json::to_string(scene).unwrap_or_else(|_| "{}".into()).replace('<', "\\u003c");
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\">\n<title>{}</title>\n<style>html,body{{margin:0}}</style></head>\n<body><div id=\"dc\"></div>\n{OPEN}{json}</script>\n<script src=\"/kit/design-1.js\"></script>\n</body></html>\n",
        html_escape(title)
    )
}

/// The newest scene of a design canvas: (artifact, version, scene).
fn load(c: &Connection, data_dir: &FsPath, id: i64) -> Result<(Art, i64, Value), ApiError> {
    let a = get_art(c, id).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Design"))?;
    if a.kind != "canvas" {
        return Err(bad("That is not a design canvas."));
    }
    let v = get_ver(c, id, a.current_version).ok_or_else(|| not_found("Design"))?;
    let bytes = std::fs::read(data_dir.join("artifacts").join(id.to_string()).join(&v.file)).map_err(io_err)?;
    let scene = scene_of(&bytes).ok_or_else(|| bad("I can't read the scene of that design."))?;
    Ok((a, v.version, scene))
}

/// Added to the Bot's publish reply when it published over the owner's edit. A save starts no run, so this is where the Bot learns of it.
pub fn edited_first_note(user: &str, id: i64, version: i64) -> String {
    format!(
        " Heads up: {user} had edited version {version} of this design by hand, and it was the newest one. If your file did not start from it, read it with `botctl artifact scene {id} --version {version}`, put their changes into your file, and publish again with --id {id}."
    )
}

/// Artboards and their layers in one list: (key, the artboard, the layer or null).
fn flat(scene: &Value) -> Vec<(String, Value, Value)> {
    let mut out = Vec::new();
    for b in scene["artboards"].as_array().cloned().unwrap_or_default() {
        let bid = b["id"].as_str().unwrap_or("").to_string();
        out.push((format!("a:{bid}"), b.clone(), Value::Null));
        for l in b["layers"].as_array().cloned().unwrap_or_default() {
            out.push((format!("l:{bid}/{}", l["id"].as_str().unwrap_or("")), b.clone(), l));
        }
    }
    out
}

/// What the owner changed, in plain words, from two scenes: "2 moved, 1 resized, 1 text edited". Empty when nothing a Bot cares about differs.
pub fn describe_changes(old: &Value, new: &Value) -> String {
    let (of, nf) = (flat(old), flat(new));
    let (mut added, mut moved, mut resized, mut texted, mut recoloured, mut other) = (0, 0, 0, 0, 0, 0);
    let near = |a: &Value, b: &Value| (a["v"].as_f64().unwrap_or(0.0) - b["v"].as_f64().unwrap_or(0.0)).abs() <= 0.5;
    let at = |o: &Value, k: &str| json!({ "v": o[k].clone() });
    for (k, nb, nl) in &nf {
        match of.iter().find(|(ok, _, _)| ok == k) {
            None => added += 1,
            Some((_, ob, ol)) => {
                let (o, n) = if nl.is_null() { (ob, nb) } else { (ol, nl) };
                if !near(&at(o, "x"), &at(n, "x")) || !near(&at(o, "y"), &at(n, "y")) {
                    moved += 1;
                }
                if !near(&at(o, "w"), &at(n, "w")) || !near(&at(o, "h"), &at(n, "h")) {
                    resized += 1;
                }
                if o["text"] != n["text"] {
                    texted += 1;
                }
                if ["fill", "stroke", "color"].iter().any(|f| o[*f] != n[*f]) {
                    recoloured += 1;
                }
                let others: &[&str] = if nl.is_null() { &["name"] } else { &["strokeWidth", "size", "weight", "align", "radius", "opacity", "src", "name"] };
                if others.iter().any(|f| o[*f] != n[*f]) {
                    other += 1;
                }
            }
        }
    }
    let removed = of.iter().filter(|(k, _, _)| !nf.iter().any(|(nk, _, _)| nk == k)).count();
    let one = |n: usize, s: &str| (n > 0).then(|| format!("{n} {s}"));
    [one(added, "added"), one(removed, "removed"), one(moved, "moved"), one(resized, "resized"), one(texted, "text edited"), one(recoloured, "recoloured"), one(other, "restyled")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// The one short line in the Bot's chat after the owner saves an edit. No counts: the Heads-up on its next publish says what to read.
pub fn edit_text(title: &str) -> String {
    format!("You edited '{title}'.")
}

/// The owner's save. `Err(Conflict(current))` when the design moved on and `force` is not set. The archive mark stays as it was.
pub fn user_save(c: &Connection, data_dir: &FsPath, id: i64, scene: &Value, base: Option<i64>, force: bool) -> Result<Saved, SaveError> {
    let new = validate_scene(scene).map_err(|e| SaveError::Api(bad(e)))?;
    let (a, cur, old) = load(c, data_dir, id)?;
    if !force && base != Some(cur) {
        return Err(SaveError::Conflict(cur));
    }
    if old == new {
        return Ok(Saved { art: a, version: cur, summary: String::new(), changed: false });
    }
    let archived: Option<i64> = c.query_row("SELECT archived_at FROM artifacts WHERE id = ?", [id], |r| r.get(0)).ok().flatten();
    let page = scene_page(&a.title, &new);
    let p = publish_version(
        c,
        data_dir,
        &NewVersion { bot_id: &a.bot_id, id: Some(id), title: None, typ: None, kind: None, job_id: None, project_id: None, note: EDITED_NOTE, stage: "final", format: "html", bytes: page.as_bytes(), preview: None },
    )?;
    let _ = c.execute("UPDATE artifacts SET archived_at = ? WHERE id = ?", params![archived, id]);
    super::super::preview::drop_artifact(data_dir, id);
    mark_owner_edit(data_dir, id, p.version);
    Ok(Saved { art: p.art, version: p.version, summary: describe_changes(&old, &new), changed: true })
}

// ---- Handlers ----

/// User: `GET /api/artifacts/{id}/canvas` -> `{ id, version, botId, title, status, scene }`.
pub async fn get_scene(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (a, version, scene) = app.db.with(|c| load(c, &app.cfg.data_dir, id))?;
    Ok(Json(json!({ "id": id, "version": version, "botId": a.bot_id, "title": a.title, "status": a.status, "scene": scene })))
}

/// User: `POST /api/artifacts/{id}/canvas` with `{ scene, baseVersion, force? }`. A new version "Edited by you", waiting for a verdict.
/// If the design has a newer version than `baseVersion` the answer is 409 `{ error, currentVersion }` unless `force` is true.
pub async fn save_scene(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Response, ApiError> {
    use axum::response::IntoResponse;
    user_only(caller)?;
    if v["scene"].is_null() {
        return Err(bad("Send the scene."));
    }
    let force = v["force"].as_bool().unwrap_or(false);
    let r = app.db.with(|c| user_save(c, &app.cfg.data_dir, id, &v["scene"], v["baseVersion"].as_i64(), force));
    let s = match r {
        Ok(s) => s,
        Err(SaveError::Api(e)) => return Err(e),
        Err(SaveError::Conflict(cur)) => {
            return Ok((StatusCode::CONFLICT, Json(json!({ "error": "The Bot sent a newer version while you were editing.", "currentVersion": cur }))).into_response());
        }
    };
    if s.changed {
        let msg = app.db.add_message(&s.art.bot_id, "user", &edit_text(&s.art.title), None, false, None);
        app.push_message(&msg);
        activity::log(&app, Some(&s.art.bot_id), "artifact", &format!("You edited \"{}\" v{}", s.art.title, s.version), None, Some(&id.to_string()));
        changed(&app, &s.art);
    }
    Ok(Json(json!({ "version": s.version, "changed": s.changed })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::path::PathBuf;
    use std::time::Duration;

    fn design() -> Value {
        json!({ "artboards": [
            { "id": "p", "name": " Phone ", "w": 390, "h": 844, "layers": [
                { "id": "t", "type": "text", "text": " Hello ", "x": 10, "y": 20, "w": 200, "h": 40, "color": "#ABC", "size": 24, "weight": "bold" },
                { "id": "r", "type": "rect", "fill": "#112233", "radius": 8 },
                { "id": "i", "type": "image", "src": 12 } ] },
            { "id": "l", "layers": [] } ] })
    }

    fn bad_scene(v: Value, needle: &str) {
        let e = validate_scene(&v).unwrap_err();
        assert!(e.contains(needle), "{e} should mention {needle}");
    }

    #[test]
    fn canvas_chat_note_is_one_short_line() {
        let n = edit_text("Landing page");
        assert_eq!(n, "You edited 'Landing page'.");
        assert!(!n.contains('\n') && !n.contains("moved"), "no per-save counts: {n}");
    }

    #[test]
    fn canvas_scene_is_normalised() {
        let s = validate_scene(&design()).unwrap();
        assert_eq!(s["v"], 1);
        assert_eq!(s["artboards"][0]["name"], "Phone");
        assert_eq!(s["artboards"][0]["fill"], "#ffffff");
        assert_eq!(s["artboards"][1]["w"], 1280);
        assert_eq!(s["artboards"][1]["name"], "Artboard");
        assert_eq!(s["artboards"][1]["x"].as_f64(), Some(470.0), "placed after the first, 80 apart");
        assert_eq!(s["artboards"][0]["layers"][0]["text"], "Hello");
        assert_eq!(s["artboards"][0]["layers"][0]["color"], "#abc");
        assert_eq!((s["artboards"][0]["layers"][1]["w"].clone(), s["artboards"][0]["layers"][1]["h"].clone()), (json!(100), json!(40)));
        assert_eq!(s["artboards"][0]["layers"][2]["src"], "12", "a Library number is kept as words");
        assert_eq!(validate_scene(&s).unwrap(), s, "a normal scene stays as it is");
        assert!(validate_scene(&json!({})).is_ok(), "an empty design is fine");
        let t = validate_scene(&json!({ "artboards": [{ "id": "a", "layers": [{ "id": "t", "type": "text" }] }] })).unwrap();
        assert_eq!(t["artboards"][0]["layers"][0]["text"], "", "a text layer always has text");
    }

    #[test]
    fn canvas_example_file_is_a_valid_scene() {
        let ex: Value = serde_json::from_str(include_str!("../../../docs/examples/artifacts/design-canvas.json")).unwrap();
        let s = validate_scene(&ex).unwrap();
        assert_eq!(s["artboards"].as_array().unwrap().len(), 2);
        assert_eq!(validate_scene(&s).unwrap(), s);
    }

    #[test]
    fn canvas_limits_and_errors_are_plain() {
        let ab = |l: Value| json!({ "artboards": [{ "id": "a", "layers": [l] }] });
        bad_scene(json!([]), "JSON object");
        bad_scene(json!({ "colour": 1 }), "colour");
        bad_scene(json!({ "v": 2 }), "\"v\"");
        bad_scene(json!({ "artboards": 3 }), "list");
        bad_scene(json!({ "artboards": [1] }), "object");
        bad_scene(json!({ "artboards": [{ "id": "a b" }] }), "id");
        bad_scene(json!({ "artboards": [{ "id": "a" }, { "id": "a" }] }), "twice");
        bad_scene(json!({ "artboards": [{ "id": "a", "color": "red" }] }), "color");
        bad_scene(json!({ "artboards": [{ "id": "a", "w": 119 }] }), "\"w\"");
        bad_scene(json!({ "artboards": [{ "id": "a", "h": 4001 }] }), "\"h\"");
        bad_scene(json!({ "artboards": [{ "id": "a", "x": 100001 }] }), "\"x\"");
        bad_scene(json!({ "artboards": [{ "id": "a", "fill": "red" }] }), "colour");
        bad_scene(json!({ "artboards": [{ "id": "a", "name": "x".repeat(61) }] }), "60");
        bad_scene(ab(json!({ "id": "x" })), "\"type\"");
        bad_scene(ab(json!({ "id": "x", "type": "star" })), "type");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "text": "no" })), "text layer");
        bad_scene(ab(json!({ "id": "x", "type": "text", "text": "x".repeat(401) })), "400");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "fill": "javascript:1" })), "colour");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "stroke": "#12" })), "colour");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "strokeWidth": 41 })), "strokeWidth");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "radius": 501 })), "radius");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "opacity": 2 })), "opacity");
        bad_scene(ab(json!({ "id": "x", "type": "text", "size": 7 })), "size");
        bad_scene(ab(json!({ "id": "x", "type": "text", "weight": "heavy" })), "weight");
        bad_scene(ab(json!({ "id": "x", "type": "text", "align": "top" })), "align");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "w": 7 })), "\"w\"");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "w": "wide" })), "number");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "src": "1" })), "image layer");
        bad_scene(ab(json!({ "id": "x", "type": "image", "src": "https://evil.example/a.png" })), "Library");
        bad_scene(ab(json!({ "id": "x", "type": "image", "src": "../1" })), "Library");
        bad_scene(ab(json!({ "id": "x", "type": "rect", "arrow": 1 })), "arrow");
        bad_scene(json!({ "artboards": [{ "id": "a", "layers": [{ "id": "x", "type": "rect" }, { "id": "x", "type": "rect" }] }] }), "twice");
        // the limits: 12 artboards and 150 layers are fine, one more is refused with "split"
        let boards = |n: usize| (0..n).map(|i| json!({ "id": format!("a{i}") })).collect::<Vec<_>>();
        assert!(validate_scene(&json!({ "artboards": boards(12) })).is_ok());
        bad_scene(json!({ "artboards": boards(13) }), "two designs");
        let layers = |n: usize| (0..n).map(|i| json!({ "id": format!("l{i}"), "type": "rect" })).collect::<Vec<_>>();
        assert!(validate_scene(&json!({ "artboards": [{ "id": "a", "layers": layers(150) }] })).is_ok());
        bad_scene(json!({ "artboards": [{ "id": "a", "layers": layers(151) }] }), "two designs");
        bad_scene(json!({ "artboards": [], "junk": "x".repeat(MAX_SCENE) }), "512 KB");
    }

    #[test]
    fn canvas_page_round_trips_even_with_a_closing_script_in_a_label() {
        let nasty = "</script><script>alert(1)</script> <!-- & \"quotes\" \u{2028}";
        let scene = validate_scene(&json!({ "artboards": [{ "id": "a", "layers": [{ "id": "t", "type": "text", "text": nasty }] }] })).unwrap();
        let page = scene_page("Q4 </title><b>", &scene);
        assert!(page.starts_with("<!doctype html>") && page.contains("<meta name=\"color-scheme\" content=\"light dark\">") && page.contains("<meta name=\"viewport\""));
        assert!(page.contains("<div id=\"dc\"></div>") && page.contains("<script src=\"/kit/design-1.js\"></script>"));
        assert!(page.contains("<title>Q4 &lt;/title&gt;&lt;b&gt;</title>"), "the title is escaped");
        assert_eq!(page.matches("</script>").count(), 2, "only our own two scripts close: {page}");
        assert!(!page.contains("alert(1)</script>"));
        assert_eq!(scene_of(page.as_bytes()), Some(scene));
    }

    #[test]
    fn canvas_changes_are_counted_in_plain_words() {
        let old = validate_scene(&json!({ "artboards": [{ "id": "a", "x": 0, "y": 0, "layers": [
            { "id": "t", "type": "text", "text": "One", "x": 0, "y": 0, "color": "#000" },
            { "id": "r", "type": "rect", "x": 0, "y": 0, "w": 100, "h": 100, "fill": "#111" },
            { "id": "g", "type": "rect" } ] }] })).unwrap();
        assert_eq!(describe_changes(&old, &old), "");
        let new = validate_scene(&json!({ "artboards": [{ "id": "a", "x": 0, "y": 0, "layers": [
            { "id": "t", "type": "text", "text": "Two", "x": 30, "y": 0, "color": "#000" },
            { "id": "r", "type": "rect", "x": 0, "y": 0, "w": 160, "h": 100, "fill": "#222" },
            { "id": "n", "type": "ellipse" } ] }] })).unwrap();
        assert_eq!(describe_changes(&old, &new), "1 added, 1 removed, 1 moved, 1 resized, 1 text edited, 1 recoloured");
    }

    // ---- HTTP: publish, save, who may call what ----

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mb-dc-{name}-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    }

    fn test_app() -> (Arc<App>, PathBuf) {
        let dir = tmp("app");
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.join("ws"), user_name: "Rob".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into() },
            None,
        );
        std::fs::create_dir_all(dir.join("ws")).unwrap();
        (app, dir)
    }

    async fn serve(app: Arc<App>) -> String {
        async fn who(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
            let c = if req.headers().get("x-test-caller").is_some_and(|v| v == "bot") { Caller::Bot } else { Caller::User };
            req.extensions_mut().insert(c);
            next.run(req).await
        }
        let router = Router::new().nest("/api", F.routes()).layer(axum::middleware::from_fn(who)).with_state(app);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{addr}")
    }

    async fn bot_post(http: &reqwest::Client, base: &str, dir: &FsPath, bot: &str, file: &str, content: &str, extra: Value) -> reqwest::Response {
        let f = dir.join("ws").join(file);
        std::fs::write(&f, content).unwrap();
        let mut body = json!({ "from": bot, "path": f.to_str().unwrap() });
        for (k, v) in extra.as_object().unwrap() {
            body[k] = v.clone();
        }
        http.post(format!("{base}/api/artifact/publish")).header("x-test-caller", "bot").json(&body).send().await.unwrap()
    }

    fn page_of(app: &App, id: i64, version: i64) -> Value {
        let v = app.db.with(|c| get_ver(c, id, version)).unwrap();
        scene_of(&std::fs::read(app.cfg.data_dir.join("artifacts").join(id.to_string()).join(v.file)).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn canvas_publish_wraps_the_scene_and_keeps_the_rules() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "canvas", "title": "Landing" })).await;
        assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
        let a = app.db.with(|c| get_art(c, 1)).unwrap();
        assert_eq!((a.kind.as_str(), a.typ.as_str(), a.status.as_str(), a.current_version), ("canvas", "canvas", "pending", 1));
        let v = app.db.with(|c| get_ver(c, 1, 1)).unwrap();
        assert_eq!(v.format, "html");
        let stored = std::fs::read_to_string(app.cfg.data_dir.join("artifacts/1").join(&v.file)).unwrap();
        assert!(stored.contains("<title>Landing</title>") && stored.contains("/kit/design-1.js"));
        assert_eq!(page_of(&app, 1, 1)["artboards"][0]["layers"][0]["text"], "Hello");
        // a new version with --id keeps the kind and the title
        let r = bot_post(&http, &base, &dir, &bot, "d2.json", &json!({ "artboards": [{ "id": "z" }] }).to_string(), json!({ "id": 1 })).await;
        assert_eq!(r.status(), 200);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 2);
        assert!(std::fs::read_to_string(app.cfg.data_dir.join("artifacts/1/v2.html")).unwrap().contains("<title>Landing</title>"));
        // --type canvas alone makes one too
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d3.json", "{}", json!({ "type": "canvas", "title": "Empty" })).await.status(), 200);
        assert_eq!(app.db.with(|c| get_art(c, 2)).unwrap().kind, "canvas");
        // a bad scene is refused in plain words, nothing is stored
        let r = bot_post(&http, &base, &dir, &bot, "bad.json", &json!({ "artboards": [{ "id": "a", "layers": [{ "id": "x", "type": "star" }] }] }).to_string(), json!({ "kind": "canvas", "title": "Bad" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("type"));
        assert_eq!(bot_post(&http, &base, &dir, &bot, "broken.json", "{nope", json!({ "kind": "canvas", "title": "Bad" })).await.status(), 400);
        let r = bot_post(&http, &base, &dir, &bot, "page.html", "<h1>x</h1>", json!({ "kind": "canvas", "title": "Bad" })).await;
        assert_eq!(r.status(), 400);
        let t = r.text().await.unwrap();
        assert!(t.contains(".json") && t.contains("guide canvas"), "{t}");
        assert_eq!(app.db.with(|c| c.query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap(), 2);
        // a canvas stays a canvas; a design page and a whiteboard cannot become one (and the other way round)
        let r = bot_post(&http, &base, &dir, &bot, "x.html", "<h1>x</h1>", json!({ "kind": "design", "id": 1 })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("a design stays one"));
        assert_eq!(bot_post(&http, &base, &dir, &bot, "p.html", "<h1>p</h1>", json!({ "type": "mockup", "title": "Page" })).await.status(), 200);
        let r = bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "canvas", "id": 3 })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("cannot become one"));
        assert_eq!(bot_post(&http, &base, &dir, &bot, "w.json", &json!({ "nodes": [{ "id": "a" }] }).to_string(), json!({ "kind": "whiteboard", "title": "WB" })).await.status(), 200);
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "canvas", "id": 4 })).await.status(), 400);
        assert_eq!(bot_post(&http, &base, &dir, &bot, "w.json", &json!({ "nodes": [] }).to_string(), json!({ "kind": "whiteboard", "id": 1 })).await.status(), 400);
        // kind and type that disagree are refused
        let r = bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "canvas", "type": "mockup", "title": "Mixed" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("do not mix"));
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "design", "type": "canvas", "title": "Mixed" })).await.status(), 400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn canvas_save_makes_a_version_tells_the_bot_and_asks_on_a_clash() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d.json", &design().to_string(), json!({ "kind": "canvas", "title": "Landing" })).await.status(), 200);
        app.db.with(|c| c.execute("UPDATE artifacts SET status = 'approved', archived_at = 777 WHERE id = 1", [])).unwrap();
        let url = format!("{base}/api/artifacts/1/canvas");
        let g: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
        assert_eq!((g["id"].clone(), g["version"].clone(), g["botId"].clone(), g["title"].clone(), g["status"].clone()), (json!(1), json!(1), json!(bot), json!("Landing"), json!("approved")));
        let mut edit = g["scene"].clone();
        edit["artboards"][0]["layers"][0]["text"] = json!("Hola");
        edit["artboards"][0]["layers"][1]["fill"] = json!("#ff0000");
        let r: Value = http.post(&url).json(&json!({ "scene": edit, "baseVersion": 1 })).send().await.unwrap().json().await.unwrap();
        assert_eq!((r["version"].clone(), r["changed"].clone()), (json!(2), json!(true)));
        let a = app.db.with(|c| get_art(c, 1)).unwrap();
        assert_eq!((a.status.as_str(), a.current_version), ("pending", 2));
        let archived: Option<i64> = app.db.with(|c| c.query_row("SELECT archived_at FROM artifacts WHERE id = 1", [], |r| r.get(0))).unwrap();
        assert_eq!(archived, Some(777), "the archive mark stays");
        assert_eq!(app.db.with(|c| get_ver(c, 1, 2)).unwrap().note, "Edited by you");
        assert_eq!(page_of(&app, 1, 2)["artboards"][0]["layers"][0]["text"], "Hola");
        assert_eq!(page_of(&app, 1, 1)["artboards"][0]["layers"][0]["text"], "Hello", "version 1 is untouched");
        let text: String = app.db.with(|c| c.query_row("SELECT COALESCE(MAX(text), '') FROM messages WHERE bot_id = ? AND role = 'user'", [&bot], |r| r.get(0))).unwrap();
        assert_eq!(text, "You edited 'Landing'.");
        let same: Value = http.post(&url).json(&json!({ "scene": edit, "baseVersion": 2 })).send().await.unwrap().json().await.unwrap();
        assert_eq!((same["version"].clone(), same["changed"].clone()), (json!(2), json!(false)));
        // the Bot publishes version 3 while the owner edits from 2: 409; "keep mine" resends with force
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d3.json", &json!({ "artboards": [{ "id": "q" }] }).to_string(), json!({ "id": 1 })).await.status(), 200);
        let mut mine = edit.clone();
        mine["artboards"][0]["layers"][0]["text"] = json!("Mine");
        let r = http.post(&url).json(&json!({ "scene": mine, "baseVersion": 2 })).send().await.unwrap();
        assert_eq!(r.status(), 409);
        assert_eq!(r.json::<Value>().await.unwrap()["currentVersion"], 3);
        let r = http.post(&url).json(&json!({ "scene": mine, "baseVersion": 2, "force": true })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(page_of(&app, 1, 4)["artboards"][0]["layers"][0]["text"], "Mine");
        assert_eq!(http.post(&url).json(&json!({ "scene": { "artboards": [{ "id": "a", "layers": [{ "id": "x", "type": "star" }] }] }, "baseVersion": 4 })).send().await.unwrap().status(), 400);
        assert_eq!(http.post(&url).json(&json!({ "baseVersion": 4 })).send().await.unwrap().status(), 400);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 4);
        // the Bot's next publish over the owner's edit is told to read it
        let (app2, dir2) = test_app();
        let bot2 = app2.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let base2 = serve(app2.clone()).await;
        assert_eq!(bot_post(&http, &base2, &dir2, &bot2, "d.json", &design().to_string(), json!({ "kind": "canvas", "title": "L" })).await.status(), 200);
        let mut e = design();
        e["artboards"][0]["layers"][0]["text"] = json!("Edited");
        assert_eq!(http.post(format!("{base2}/api/artifacts/1/canvas")).json(&json!({ "scene": e, "baseVersion": 1 })).send().await.unwrap().status(), 200);
        let t = bot_post(&http, &base2, &dir2, &bot2, "d2.json", &design().to_string(), json!({ "id": 1 })).await.text().await.unwrap();
        assert!(t.contains("Heads up") && t.contains("this design") && t.contains("botctl artifact scene 1 --version 2"), "{t}");
        let t = bot_post(&http, &base2, &dir2, &bot2, "d3.json", &design().to_string(), json!({ "id": 1 })).await.text().await.unwrap();
        assert!(!t.contains("Heads up"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    #[tokio::test]
    async fn canvas_routes_refuse_the_wrong_caller_and_kind_and_the_bot_can_read_it() {
        let (app, dir) = test_app();
        let mine = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let other = app.db.create_bot("Other", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        assert_eq!(bot_post(&http, &base, &dir, &mine, "d.json", &design().to_string(), json!({ "kind": "canvas", "title": "Landing" })).await.status(), 200);
        assert_eq!(bot_post(&http, &base, &dir, &mine, "w.json", &json!({ "nodes": [{ "id": "a" }] }).to_string(), json!({ "kind": "whiteboard", "title": "WB" })).await.status(), 200);
        let url = format!("{base}/api/artifacts/1/canvas");
        assert_eq!(http.get(&url).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(http.post(&url).header("x-test-caller", "bot").json(&json!({ "scene": {}, "baseVersion": 1 })).send().await.unwrap().status(), 403);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 1);
        // a whiteboard is not a design canvas, and the whiteboard route does not open a canvas
        assert_eq!(http.get(format!("{base}/api/artifacts/2/canvas")).send().await.unwrap().status(), 400);
        assert_eq!(http.get(format!("{base}/api/artifacts/1/whiteboard")).send().await.unwrap().status(), 400);
        assert_eq!(http.get(format!("{base}/api/artifacts/99/canvas")).send().await.unwrap().status(), 404);
        // the Bot door reads a canvas: only the maker, only a Bot
        let door = format!("{base}/api/artifact/scene");
        let ask = |bot: &str, id: i64, caller: &str| http.post(&door).header("x-test-caller", caller).json(&json!({ "from": bot, "id": id })).send();
        let r = ask(&mine, 1, "bot").await.unwrap();
        assert_eq!(r.status(), 200);
        let s: Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
        assert_eq!(s["artboards"][0]["layers"][0]["id"], "t");
        assert_eq!(ask(&other, 1, "bot").await.unwrap().status(), 404);
        assert_eq!(ask(&mine, 1, "user").await.unwrap().status(), 403);
        // the Bot reads the owner's edit
        let mut e = s.clone();
        e["artboards"][0]["layers"][0]["text"] = json!("Edited");
        assert_eq!(http.post(&url).json(&json!({ "scene": e, "baseVersion": 1 })).send().await.unwrap().status(), 200);
        let s: Value = serde_json::from_str(&ask(&mine, 1, "bot").await.unwrap().text().await.unwrap()).unwrap();
        assert_eq!(s["artboards"][0]["layers"][0]["text"], "Edited");
        assert!(kit_names().contains(&"design-1.js"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
