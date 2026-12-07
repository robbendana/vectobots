//! Whiteboards: a Bot draws a diagram as a small JSON "scene" (boxes, diamonds, notes, text, and arrows between them).
//! The server checks the scene, stores it as a small HTML page (so pins, versions and the four buttons work like on any board),
//! and the kit (`/kit/whiteboard-1.js`) draws it. The owner can edit it; every save is a NEW version, never an overwrite.
//!
//! - `botctl artifact publish --kind whiteboard --file flow.json` (Bot): handled in `artifacts::publish`, which calls `validate_scene` and `scene_page`.
//! - `GET /api/artifacts/{id}/whiteboard` and `POST /api/artifacts/{id}/whiteboard` (user only): read the newest scene, save an edit.
//! - `POST /api/artifact/scene` (Bot, `botctl artifact scene <id>`): the newest scene of the Bot's own whiteboard.
use super::*;
use std::collections::HashSet;

pub const MAX_NODES: usize = 60;
pub const MAX_EDGES: usize = 120;
pub const MAX_TEXT: usize = 200;
pub const MAX_SCENE: usize = 256 * 1024;
const MAX_COORD: f64 = 100_000.0;
const SPLIT: &str = "Split it into two boards.";
const NODE_KEYS: &[&str] = &["id", "type", "text", "x", "y", "w", "h", "status"];
const EDGE_KEYS: &[&str] = &["id", "from", "to", "text"];
const TYPES: &[&str] = &["box", "diamond", "note", "text"];
const STATUSES: &[&str] = &["none", "done", "waiting", "problem"];

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn unknown(o: &serde_json::Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    match o.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{what}: I don't know the field \"{k}\". Use only: {}.", allowed.join(", "))),
        None => Ok(()),
    }
}

fn text_of(o: &serde_json::Map<String, Value>, what: &str) -> Result<String, String> {
    let t = match o.get("text") {
        None | Some(Value::Null) => return Ok(String::new()),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(_) => return Err(format!("{what}: \"text\" must be words in quotes.")),
    };
    if t.chars().count() > MAX_TEXT {
        return Err(format!("{what}: the text is over {MAX_TEXT} characters. Say it shorter."));
    }
    Ok(t)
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

/// Checks a scene and returns it in one normal shape: every node has `id`, `type`, `text`, `status`; `x`, `y`, `w`, `h` stay only when given.
/// Errors are plain words for the Bot (or the app).
pub fn validate_scene(v: &Value) -> Result<Value, String> {
    let o = v.as_object().ok_or("A scene is a JSON object with \"nodes\" and \"edges\".")?;
    if v.to_string().len() > MAX_SCENE {
        return Err(format!("That scene is over {} KB. {SPLIT}", MAX_SCENE / 1024));
    }
    unknown(o, &["v", "dir", "nodes", "edges"], "Scene")?;
    match o.get("v") {
        None | Some(Value::Null) => {}
        Some(n) if n.as_i64() == Some(1) => {}
        Some(_) => return Err("Scene: \"v\" must be 1.".into()),
    }
    let dir = match o.get("dir") {
        None | Some(Value::Null) => "down",
        Some(Value::String(s)) if s == "down" || s == "right" => if s == "down" { "down" } else { "right" },
        Some(_) => return Err("Scene: \"dir\" must be \"down\" or \"right\".".into()),
    };
    let nodes_in = match o.get("nodes") {
        None | Some(Value::Null) => &Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("Scene: \"nodes\" must be a list.".into()),
    };
    let edges_in = match o.get("edges") {
        None | Some(Value::Null) => &Vec::new(),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("Scene: \"edges\" must be a list.".into()),
    };
    if nodes_in.len() > MAX_NODES {
        return Err(format!("That board has {} shapes. The most is {MAX_NODES}. {SPLIT}", nodes_in.len()));
    }
    if edges_in.len() > MAX_EDGES {
        return Err(format!("That board has {} arrows. The most is {MAX_EDGES}. {SPLIT}", edges_in.len()));
    }
    let mut ids: HashSet<String> = HashSet::new();
    let mut nodes = Vec::with_capacity(nodes_in.len());
    for (i, n) in nodes_in.iter().enumerate() {
        let n = n.as_object().ok_or_else(|| format!("Shape {}: it must be an object.", i + 1))?;
        let id = match n.get("id") {
            Some(Value::String(s)) if id_ok(s) => s.clone(),
            _ => return Err(format!("Shape {}: \"id\" must be 1 to 40 letters, numbers, - or _.", i + 1)),
        };
        let what = format!("Shape \"{id}\"");
        unknown(n, NODE_KEYS, &what)?;
        if !ids.insert(id.clone()) {
            return Err(format!("{what}: that id is used twice."));
        }
        let typ = match n.get("type") {
            None | Some(Value::Null) => "box",
            Some(Value::String(s)) if TYPES.contains(&s.as_str()) => TYPES.iter().find(|t| **t == s).copied().unwrap_or("box"),
            Some(_) => return Err(format!("{what}: \"type\" must be one of: {}.", TYPES.join(", "))),
        };
        let status = match n.get("status") {
            None | Some(Value::Null) => "none",
            Some(Value::String(s)) if STATUSES.contains(&s.as_str()) => STATUSES.iter().find(|t| **t == s).copied().unwrap_or("none"),
            Some(_) => return Err(format!("{what}: \"status\" must be one of: {}.", STATUSES.join(", "))),
        };
        let (x, y) = (number(n, "x", &what, -MAX_COORD, MAX_COORD)?, number(n, "y", &what, -MAX_COORD, MAX_COORD)?);
        if x.is_some() != y.is_some() {
            return Err(format!("{what}: give both \"x\" and \"y\", or neither."));
        }
        let (w, h) = (number(n, "w", &what, 24.0, 800.0)?, number(n, "h", &what, 24.0, 800.0)?);
        let mut out = serde_json::Map::new();
        out.insert("id".into(), json!(id));
        out.insert("type".into(), json!(typ));
        out.insert("text".into(), json!(text_of(n, &what)?));
        out.insert("status".into(), json!(status));
        for (k, val) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            if let Some(val) = val {
                out.insert(k.into(), val);
            }
        }
        nodes.push(Value::Object(out));
    }
    let mut eids: HashSet<String> = HashSet::new();
    for e in edges_in {
        if let Some(Value::String(s)) = e.get("id") {
            eids.insert(s.clone());
        }
    }
    let mut next = 1;
    let mut seen: HashSet<String> = HashSet::new();
    let mut edges = Vec::with_capacity(edges_in.len());
    for (i, e) in edges_in.iter().enumerate() {
        let e = e.as_object().ok_or_else(|| format!("Arrow {}: it must be an object.", i + 1))?;
        let what = format!("Arrow {}", i + 1);
        unknown(e, EDGE_KEYS, &what)?;
        let end = |key: &str| -> Result<String, String> {
            match e.get(key) {
                Some(Value::String(s)) if ids.contains(s) => Ok(s.clone()),
                Some(Value::String(s)) => Err(format!("{what}: \"{key}\" points at \"{s}\", but there is no shape with that id.")),
                _ => Err(format!("{what}: \"{key}\" must be the id of a shape.")),
            }
        };
        let (from, to) = (end("from")?, end("to")?);
        if from == to {
            return Err(format!("{what}: an arrow can't start and end on the same shape."));
        }
        let id = match e.get("id") {
            None | Some(Value::Null) => loop {
                let c = format!("e{next}");
                next += 1;
                if !eids.contains(&c) {
                    break c;
                }
            },
            Some(Value::String(s)) if id_ok(s) => s.clone(),
            Some(_) => return Err(format!("{what}: \"id\" must be 1 to 40 letters, numbers, - or _.")),
        };
        if !seen.insert(id.clone()) {
            return Err(format!("{what}: the id \"{id}\" is used twice."));
        }
        let mut out = serde_json::Map::new();
        out.insert("id".into(), json!(id));
        out.insert("from".into(), json!(from));
        out.insert("to".into(), json!(to));
        let t = text_of(e, &what)?;
        if !t.is_empty() {
            out.insert("text".into(), json!(t));
        }
        edges.push(Value::Object(out));
    }
    Ok(json!({ "v": 1, "dir": dir, "nodes": nodes, "edges": edges }))
}

const OPEN: &str = "<script type=\"application/json\" id=\"scene\">";

/// The page that is stored for a scene. The scene sits in a JSON script (every `<` written as `<`, so nothing in a label can close it);
/// the kit draws it. The title is escaped.
pub fn scene_page(title: &str, scene: &Value) -> String {
    let json = serde_json::to_string(scene).unwrap_or_else(|_| "{}".into()).replace('<', "\\u003c");
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"color-scheme\" content=\"light dark\">\n<title>{}</title>\n<style>html,body{{margin:0}}</style></head>\n<body><div id=\"wb\"></div>\n{OPEN}{json}</script>\n<script src=\"/kit/whiteboard-1.js\"></script>\n</body></html>\n",
        html_escape(title)
    )
}

/// The scene stored in a whiteboard page, or None if the bytes are not one of ours.
pub fn scene_of(html: &[u8]) -> Option<Value> {
    let s = std::str::from_utf8(html).ok()?;
    let start = s.find(OPEN)? + OPEN.len();
    let end = start + s[start..].find("</script>")?;
    serde_json::from_str(&s[start..end]).ok()
}

/// The newest scene of a whiteboard: (artifact, version, scene).
fn load(c: &Connection, data_dir: &FsPath, id: i64) -> Result<(Art, i64, Value), ApiError> {
    load_version(c, data_dir, id, None)
}

/// One version of a whiteboard (None: the newest).
fn load_version(c: &Connection, data_dir: &FsPath, id: i64, version: Option<i64>) -> Result<(Art, i64, Value), ApiError> {
    load_version_of(c, data_dir, id, version, &["whiteboard"])
}

/// Like `load_version`, for any of these kinds (the Bot door reads whiteboards and design canvases alike).
fn load_version_of(c: &Connection, data_dir: &FsPath, id: i64, version: Option<i64>, kinds: &[&str]) -> Result<(Art, i64, Value), ApiError> {
    let a = get_art(c, id).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Whiteboard"))?;
    if !kinds.contains(&a.kind.as_str()) {
        return Err(bad("That is not a whiteboard."));
    }
    let v = get_ver(c, id, version.unwrap_or(a.current_version)).ok_or_else(|| not_found("Whiteboard"))?;
    let bytes = std::fs::read(data_dir.join("artifacts").join(id.to_string()).join(&v.file)).map_err(io_err)?;
    let scene = scene_of(&bytes).ok_or_else(|| bad("I can't read the scene of that whiteboard."))?;
    Ok((a, v.version, scene))
}

/// The note on a version that the owner saved by hand. The app shows it through t().
pub const EDITED_NOTE: &str = "Edited by you";

/// A small file beside the versions that names the version the owner saved by hand. The server writes it only in `user_save`,
/// so a Bot cannot fake it with a note, and it needs no column.
const OWNER_MARK: &str = "owner-edit";

pub(crate) fn mark_owner_edit(data_dir: &FsPath, id: i64, version: i64) {
    let _ = std::fs::write(data_dir.join("artifacts").join(id.to_string()).join(OWNER_MARK), version.to_string());
}

/// `Some(version)` when the newest version of this Bot's whiteboard was saved by the owner (the user-save path wrote the mark for it).
pub fn newest_is_owner_edit(c: &Connection, data_dir: &FsPath, id: i64, bot_id: &str) -> Option<i64> {
    let a = get_art(c, id).filter(|a| (a.kind == "whiteboard" || a.kind == "canvas") && a.bot_id == bot_id && a.deleted_at.is_none())?;
    let marked: i64 = std::fs::read_to_string(data_dir.join("artifacts").join(id.to_string()).join(OWNER_MARK)).ok()?.trim().parse().ok()?;
    (marked == a.current_version).then_some(marked)
}

/// Added to the Bot's publish reply when it published over the owner's edit. A save starts no run, so this is where the Bot learns of it.
pub fn edited_first_note(user: &str, id: i64, version: i64) -> String {
    format!(
        " Heads up: {user} had edited version {version} of this whiteboard by hand, and it was the newest one. If your file did not start from it, read it with `botctl artifact scene {id} --version {version}`, put their changes into your file, and publish again with --id {id}."
    )
}

fn xy(n: &Value) -> Option<(f64, f64)> {
    Some((n["x"].as_f64()?, n["y"].as_f64()?))
}

/// What the owner changed, in plain words, from two scenes: "2 moved, 1 renamed". Empty when nothing a Bot cares about differs.
pub fn describe_changes(old: &Value, new: &Value) -> String {
    let list = |s: &Value, k: &str| s[k].as_array().cloned().unwrap_or_default();
    let (on, nn) = (list(old, "nodes"), list(new, "nodes"));
    let find = |l: &[Value], id: &Value| l.iter().find(|n| n["id"] == *id).cloned();
    let (mut added, mut removed, mut moved, mut renamed, mut changed) = (0, 0, 0, 0, 0);
    for n in &nn {
        match find(&on, &n["id"]) {
            None => added += 1,
            Some(o) => {
                if let (Some(a), Some(b)) = (xy(&o), xy(n))
                    && ((a.0 - b.0).abs() > 0.5 || (a.1 - b.1).abs() > 0.5)
                {
                    moved += 1;
                }
                if o["text"] != n["text"] {
                    renamed += 1;
                }
                if o["type"] != n["type"] || o["status"] != n["status"] {
                    changed += 1;
                }
            }
        }
    }
    removed += on.iter().filter(|o| find(&nn, &o["id"]).is_none()).count();
    let key = |e: &Value| format!("{}>{}", e["from"].as_str().unwrap_or(""), e["to"].as_str().unwrap_or(""));
    let (oe, ne) = (list(old, "edges"), list(new, "edges"));
    let (ok, nk): (HashSet<String>, HashSet<String>) = (oe.iter().map(key).collect(), ne.iter().map(key).collect());
    let (arrows_added, arrows_removed) = (nk.difference(&ok).count(), ok.difference(&nk).count());
    let words = ne.iter().filter(|e| oe.iter().any(|o| key(o) == key(e) && o["text"] != e["text"])).count();
    let one = |n: usize, s: &str| (n > 0).then(|| format!("{n} {s}"));
    [one(added, "added"), one(removed, "removed"), one(moved, "moved"), one(renamed, "renamed"), one(changed, "changed"), one(arrows_added, "arrows added"), one(arrows_removed, "arrows removed"), one(words, "arrow words changed")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// The one short line in the Bot's chat after the owner saves an edit. No counts: the Heads-up on its next publish says what to read.
pub fn edit_text(title: &str) -> String {
    format!("You edited '{title}'.")
}

pub struct Saved {
    pub art: Art,
    pub version: i64,
    pub summary: String,
    pub changed: bool,
}

/// The owner's save. `Err(Conflict(current))` when the board moved on and `force` is not set. The archive mark stays as it was.
pub enum SaveError {
    Conflict(i64),
    Api(ApiError),
}

impl From<ApiError> for SaveError {
    fn from(e: ApiError) -> Self {
        SaveError::Api(e)
    }
}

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

/// User: `GET /api/artifacts/{id}/whiteboard` -> `{ id, version, botId, title, status, scene }`.
pub async fn get_scene(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (a, version, scene) = app.db.with(|c| load(c, &app.cfg.data_dir, id))?;
    Ok(Json(json!({ "id": id, "version": version, "botId": a.bot_id, "title": a.title, "status": a.status, "scene": scene })))
}

/// User: `POST /api/artifacts/{id}/whiteboard` with `{ scene, baseVersion, force? }`. A new version "Edited by you", waiting for a verdict.
/// If the board has a newer version than `baseVersion` the answer is 409 `{ error, currentVersion }` unless `force` is true.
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

/// Bot: `POST /api/artifact/scene` with `{ from, id }` (`botctl artifact scene <id>`): the newest scene of the Bot's own whiteboard.
pub async fn bot_scene(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<String, ApiError> {
    if caller != Caller::Bot {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only a Bot can read a scene this way".into()));
    }
    let bot = from_bot(&app, &v)?;
    let id = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Say which whiteboard or design with its number."))?;
    let ver = match &v["version"] {
        Value::Null => None,
        x => Some(x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| *n >= 1).ok_or_else(|| bad("The version must be a number such as 2."))?),
    };
    let (a, _, scene) = app.db.with(|c| load_version_of(c, &app.cfg.data_dir, id, ver, &["whiteboard", "canvas"])).map_err(|e| if e.0 == StatusCode::BAD_REQUEST { not_found("Whiteboard") } else { e })?;
    if a.bot_id != bot.id {
        return Err(not_found("Whiteboard"));
    }
    Ok(serde_json::to_string_pretty(&scene).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::path::PathBuf;
    use std::time::Duration;

    fn flow() -> Value {
        json!({ "nodes": [{ "id": "a", "text": " Sign up " }, { "id": "b", "type": "diamond", "text": "Paid?", "status": "waiting", "x": 10, "y": 20, "w": 100, "h": 50 }], "edges": [{ "from": "a", "to": "b", "text": "yes" }] })
    }

    fn bad_scene(v: Value, needle: &str) {
        let e = validate_scene(&v).unwrap_err();
        assert!(e.contains(needle), "{e} should mention {needle}");
    }

    #[test]
    fn whiteboard_chat_note_is_one_short_line() {
        let n = edit_text("Client journey");
        assert_eq!(n, "You edited 'Client journey'.");
        assert!(!n.contains('\n') && !n.contains("added") && !n.contains("version"), "no per-save counts: {n}");
    }

    #[test]
    fn whiteboard_scene_is_normalised() {
        let s = validate_scene(&flow()).unwrap();
        assert_eq!(s["v"], 1);
        assert_eq!(s["dir"], "down");
        assert_eq!(s["nodes"][0], json!({ "id": "a", "type": "box", "text": "Sign up", "status": "none" }));
        assert_eq!(s["nodes"][1]["status"], "waiting");
        assert_eq!(s["nodes"][1]["w"], 100);
        assert_eq!(s["edges"][0]["id"], "e1");
        assert_eq!(validate_scene(&s).unwrap(), s, "a normal scene stays as it is");
        assert!(validate_scene(&json!({})).is_ok(), "an empty board is fine");
    }

    #[test]
    fn whiteboard_example_file_is_a_valid_scene() {
        let ex: Value = serde_json::from_str(include_str!("../../../docs/examples/artifacts/whiteboard-flow.json")).unwrap();
        let s = validate_scene(&ex).unwrap();
        assert!(s["nodes"].as_array().unwrap().len() <= 12, "the example follows its own 12 box rule");
    }

    #[test]
    fn whiteboard_limits_and_errors_are_plain() {
        bad_scene(json!([]), "JSON object");
        bad_scene(json!({ "colour": 1 }), "colour");
        bad_scene(json!({ "v": 2 }), "\"v\"");
        bad_scene(json!({ "dir": "up" }), "dir");
        bad_scene(json!({ "nodes": [{ "id": "a", "color": "red" }] }), "color");
        bad_scene(json!({ "nodes": [{ "id": "a", "type": "star" }] }), "type");
        bad_scene(json!({ "nodes": [{ "id": "a", "status": "late" }] }), "status");
        bad_scene(json!({ "nodes": [{ "id": "a b" }] }), "id");
        bad_scene(json!({ "nodes": [{ "id": "" }] }), "id");
        bad_scene(json!({ "nodes": [{ "id": "x".repeat(41) }] }), "id");
        bad_scene(json!({ "nodes": [{ "id": "a" }, { "id": "a" }] }), "twice");
        bad_scene(json!({ "nodes": [{ "id": "a", "text": "x".repeat(201) }] }), "200");
        bad_scene(json!({ "nodes": [{ "id": "a", "x": 1 }] }), "both");
        bad_scene(json!({ "nodes": [{ "id": "a", "x": 100001, "y": 0 }] }), "\"x\"");
        bad_scene(json!({ "nodes": [{ "id": "a", "w": 23 }] }), "\"w\"");
        bad_scene(json!({ "nodes": [{ "id": "a", "h": 801 }] }), "\"h\"");
        bad_scene(json!({ "nodes": [{ "id": "a", "w": "wide" }] }), "number");
        bad_scene(json!({ "nodes": [{ "id": "a" }], "edges": [{ "from": "a", "to": "a" }] }), "same shape");
        bad_scene(json!({ "nodes": [{ "id": "a" }], "edges": [{ "from": "a", "to": "zz" }] }), "zz");
        bad_scene(json!({ "nodes": [{ "id": "a" }, { "id": "b" }], "edges": [{ "from": "a", "to": "b", "arrowhead": 1 }] }), "arrowhead");
        bad_scene(json!({ "nodes": [{ "id": "a" }, { "id": "b" }], "edges": [{ "id": "e", "from": "a", "to": "b" }, { "id": "e", "from": "b", "to": "a" }] }), "twice");
        // the limits: 60 shapes and 120 arrows are fine, one more is refused with "split"
        let nodes = |n: usize| (0..n).map(|i| json!({ "id": format!("n{i}") })).collect::<Vec<_>>();
        assert!(validate_scene(&json!({ "nodes": nodes(60) })).is_ok());
        bad_scene(json!({ "nodes": nodes(61) }), "two boards");
        let edge = |n: usize| (0..n).map(|_| json!({ "from": "n0", "to": "n1" })).collect::<Vec<_>>();
        assert!(validate_scene(&json!({ "nodes": nodes(2), "edges": edge(120) })).is_ok());
        bad_scene(json!({ "nodes": nodes(2), "edges": edge(121) }), "two boards");
        bad_scene(json!({ "nodes": [], "junk": "x".repeat(MAX_SCENE) }), "256 KB");
        // missing arrow ids never clash with given ones
        let s = validate_scene(&json!({ "nodes": nodes(3), "edges": [{ "id": "e1", "from": "n0", "to": "n1" }, { "from": "n1", "to": "n2" }] })).unwrap();
        assert_eq!((s["edges"][0]["id"].clone(), s["edges"][1]["id"].clone()), (json!("e1"), json!("e2")));
    }

    #[test]
    fn whiteboard_page_round_trips_even_with_a_closing_script_in_a_label() {
        let nasty = "</script><script>alert(1)</script> <!-- & \"quotes\" \u{2028}";
        let scene = validate_scene(&json!({ "nodes": [{ "id": "a", "text": nasty }] })).unwrap();
        let page = scene_page("Q4 </title><b>", &scene);
        assert!(page.starts_with("<!doctype html>") && page.contains("<meta name=\"color-scheme\" content=\"light dark\">") && page.contains("<meta name=\"viewport\""));
        assert!(page.contains("<div id=\"wb\"></div>") && page.contains("<script src=\"/kit/whiteboard-1.js\"></script>"));
        assert!(page.contains("<title>Q4 &lt;/title&gt;&lt;b&gt;</title>"), "the title is escaped");
        assert_eq!(page.matches("</script>").count(), 2, "only our own two scripts close: {page}");
        assert!(!page.contains("alert(1)</script>"));
        assert_eq!(scene_of(page.as_bytes()), Some(scene));
        assert_eq!(scene_of(b"<html>nothing</html>"), None);
        assert_eq!(scene_of(&[0xff, 0xfe]), None);
    }

    #[test]
    fn whiteboard_changes_are_counted_in_plain_words() {
        let old = validate_scene(&json!({ "nodes": [{ "id": "a", "text": "One", "x": 0, "y": 0 }, { "id": "b", "text": "Two", "x": 0, "y": 100 }, { "id": "c", "text": "Three" }], "edges": [{ "from": "a", "to": "b" }, { "from": "b", "to": "c" }] })).unwrap();
        assert_eq!(describe_changes(&old, &old), "");
        let new = validate_scene(&json!({ "nodes": [{ "id": "a", "text": "One", "x": 40, "y": 0 }, { "id": "b", "text": "Second", "x": 0, "y": 160 }, { "id": "d", "text": "New" }], "edges": [{ "from": "a", "to": "b", "text": "go" }, { "from": "b", "to": "d" }] })).unwrap();
        assert_eq!(describe_changes(&old, &new), "1 added, 1 removed, 2 moved, 1 renamed, 1 arrows added, 1 arrows removed, 1 arrow words changed");
        // placing a shape for the first time (it had no x, y) is not a "move"
        let placed = validate_scene(&json!({ "nodes": [{ "id": "a", "text": "One", "x": 0, "y": 0 }, { "id": "b", "text": "Two", "x": 0, "y": 100 }, { "id": "c", "text": "Three", "x": 5, "y": 300 }], "edges": [{ "from": "a", "to": "b" }, { "from": "b", "to": "c" }] })).unwrap();
        assert_eq!(describe_changes(&old, &placed), "");
    }

    // ---- HTTP: publish, save, who may call what ----

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mb-wb-{name}-{}-{}", std::process::id(), crate::short_id()));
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

    /// The Bot publishes a file through the real door. Returns the response.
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
    async fn whiteboard_publish_wraps_the_scene_and_keeps_old_errors() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Planner", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = bot_post(&http, &base, &dir, &bot, "flow.json", &flow().to_string(), json!({ "kind": "whiteboard", "title": "Client journey" })).await;
        assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
        let a = app.db.with(|c| get_art(c, 1)).unwrap();
        assert_eq!((a.kind.as_str(), a.typ.as_str(), a.status.as_str(), a.current_version), ("whiteboard", "whiteboard", "pending", 1));
        let v = app.db.with(|c| get_ver(c, 1, 1)).unwrap();
        assert_eq!(v.format, "html");
        let stored = std::fs::read_to_string(app.cfg.data_dir.join("artifacts/1").join(&v.file)).unwrap();
        assert!(stored.contains("<title>Client journey</title>") && stored.contains("/kit/whiteboard-1.js"));
        assert_eq!(page_of(&app, 1, 1)["nodes"][0]["text"], "Sign up");
        // a new version with --id, no kind and no title: it keeps the kind and the title
        let r = bot_post(&http, &base, &dir, &bot, "flow2.json", &json!({ "nodes": [{ "id": "z", "text": "Only" }] }).to_string(), json!({ "id": 1 })).await;
        assert_eq!(r.status(), 200);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 2);
        assert!(std::fs::read_to_string(app.cfg.data_dir.join("artifacts/1/v2.html")).unwrap().contains("<title>Client journey</title>"));
        // --type whiteboard alone makes one too
        let r = bot_post(&http, &base, &dir, &bot, "flow3.json", "{}", json!({ "type": "whiteboard", "title": "Empty" })).await;
        assert_eq!(r.status(), 200);
        assert_eq!(app.db.with(|c| get_art(c, 2)).unwrap().kind, "whiteboard");
        // a bad scene is refused in plain words, and nothing is stored
        let r = bot_post(&http, &base, &dir, &bot, "bad.json", &json!({ "nodes": [{ "id": "a", "color": "red" }] }).to_string(), json!({ "kind": "whiteboard", "title": "Bad" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("color"));
        let r = bot_post(&http, &base, &dir, &bot, "broken.json", "{not json", json!({ "kind": "whiteboard", "title": "Bad" })).await;
        assert_eq!(r.status(), 400);
        assert_eq!(app.db.with(|c| c.query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap(), 2);
        // a whiteboard must be .json; and a .json for any other kind keeps the old error
        let r = bot_post(&http, &base, &dir, &bot, "page.html", "<h1>x</h1>", json!({ "kind": "whiteboard", "title": "Bad" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains(".json"));
        let r = bot_post(&http, &base, &dir, &bot, "data.json", "{}", json!({ "kind": "design", "title": "Data" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("Artifacts can be html"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn whiteboard_save_makes_a_version_tells_the_bot_and_asks_on_a_clash() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Planner", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let scene = json!({ "nodes": [{ "id": "a", "text": "One", "x": 0, "y": 0 }, { "id": "b", "text": "Two", "x": 0, "y": 100 }], "edges": [{ "from": "a", "to": "b" }] });
        assert_eq!(bot_post(&http, &base, &dir, &bot, "f.json", &scene.to_string(), json!({ "kind": "whiteboard", "title": "Flow" })).await.status(), 200);
        app.db.with(|c| c.execute("UPDATE artifacts SET status = 'approved', archived_at = 777 WHERE id = 1", [])).unwrap();
        let url = format!("{base}/api/artifacts/1/whiteboard");
        // reading
        let g: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
        assert_eq!((g["id"].clone(), g["version"].clone(), g["botId"].clone(), g["title"].clone(), g["status"].clone()), (json!(1), json!(1), json!(bot), json!("Flow"), json!("approved")));
        assert_eq!(g["scene"]["nodes"][0]["text"], "One");
        // the owner moves a box and renames the other
        let mut edit = g["scene"].clone();
        edit["nodes"][0]["x"] = json!(50);
        edit["nodes"][1]["text"] = json!("Second");
        let before = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages WHERE bot_id = ? AND role = 'user'", [&bot], |r| r.get::<_, i64>(0))).unwrap();
        let r = http.post(&url).json(&json!({ "scene": edit, "baseVersion": 1 })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let r: Value = r.json().await.unwrap();
        assert_eq!((r["version"].clone(), r["changed"].clone()), (json!(2), json!(true)));
        let a = app.db.with(|c| get_art(c, 1)).unwrap();
        assert_eq!((a.status.as_str(), a.current_version), ("pending", 2), "waiting for a verdict, not approved");
        let archived: Option<i64> = app.db.with(|c| c.query_row("SELECT archived_at FROM artifacts WHERE id = 1", [], |r| r.get(0))).unwrap();
        assert_eq!(archived, Some(777), "the archive mark stays");
        let v2 = app.db.with(|c| get_ver(c, 1, 2)).unwrap();
        assert_eq!(v2.note, "Edited by you");
        assert_eq!(page_of(&app, 1, 2)["nodes"][1]["text"], "Second");
        assert_eq!(page_of(&app, 1, 1)["nodes"][1]["text"], "Two", "version 1 is untouched");
        // ONE line in the maker Bot's chat, with the counts
        let (n, text): (i64, String) = app.db.with(|c| c.query_row("SELECT COUNT(*), COALESCE(MAX(text), '') FROM messages WHERE bot_id = ? AND role = 'user'", [&bot], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
        assert_eq!(n, before + 1);
        assert_eq!(text, "You edited 'Flow'.", "one short line, no counts");
        // saving the same scene again changes nothing
        let same: Value = http.post(&url).json(&json!({ "scene": edit, "baseVersion": 2 })).send().await.unwrap().json().await.unwrap();
        assert_eq!((same["version"].clone(), same["changed"].clone()), (json!(2), json!(false)));
        // the Bot sends version 3 while the owner still edits from version 2: 409, nothing saved
        let other = json!({ "nodes": [{ "id": "q", "text": "Bot's idea" }] });
        assert_eq!(bot_post(&http, &base, &dir, &bot, "f3.json", &other.to_string(), json!({ "id": 1 })).await.status(), 200);
        let mut mine = edit.clone();
        mine["nodes"][0]["text"] = json!("Mine");
        let r = http.post(&url).json(&json!({ "scene": mine, "baseVersion": 2 })).send().await.unwrap();
        assert_eq!(r.status(), 409);
        assert_eq!(r.json::<Value>().await.unwrap()["currentVersion"], 3);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 3);
        // "Keep mine as the newest" resends with force
        let r = http.post(&url).json(&json!({ "scene": mine, "baseVersion": 2, "force": true })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.json::<Value>().await.unwrap()["version"], 4);
        assert_eq!(page_of(&app, 1, 4)["nodes"][0]["text"], "Mine");
        // a bad scene is refused, a missing one too
        assert_eq!(http.post(&url).json(&json!({ "scene": { "nodes": [{ "id": "a", "type": "star" }] }, "baseVersion": 4 })).send().await.unwrap().status(), 400);
        assert_eq!(http.post(&url).json(&json!({ "baseVersion": 4 })).send().await.unwrap().status(), 400);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn whiteboard_routes_refuse_the_wrong_caller_and_the_wrong_kind() {
        let (app, dir) = test_app();
        let mine = app.db.create_bot("Planner", "#fff", "bean", "none", None, false).id;
        let other = app.db.create_bot("Other", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        assert_eq!(bot_post(&http, &base, &dir, &mine, "f.json", &flow().to_string(), json!({ "kind": "whiteboard", "title": "Flow" })).await.status(), 200);
        assert_eq!(bot_post(&http, &base, &dir, &mine, "d.html", "<h1>dash</h1>", json!({ "type": "dashboard", "title": "Dash" })).await.status(), 200);
        let wb = format!("{base}/api/artifacts/1/whiteboard");
        // a Bot is refused on the user routes
        assert_eq!(http.get(&wb).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(http.post(&wb).header("x-test-caller", "bot").json(&json!({ "scene": {}, "baseVersion": 1 })).send().await.unwrap().status(), 403);
        assert_eq!(app.db.with(|c| get_art(c, 1)).unwrap().current_version, 1, "the Bot's call saved nothing");
        // only a whiteboard has this: a dashboard and a missing board are refused
        assert_eq!(http.get(format!("{base}/api/artifacts/2/whiteboard")).send().await.unwrap().status(), 400);
        assert_eq!(http.post(format!("{base}/api/artifacts/2/whiteboard")).json(&json!({ "scene": {}, "baseVersion": 1 })).send().await.unwrap().status(), 400);
        assert_eq!(http.get(format!("{base}/api/artifacts/99/whiteboard")).send().await.unwrap().status(), 404);
        // the Bot door: only the maker, only a Bot, only a whiteboard
        let door = format!("{base}/api/artifact/scene");
        let ask = |bot: &str, id: i64, caller: &str| http.post(&door).header("x-test-caller", caller).json(&json!({ "from": bot, "id": id })).send();
        let r = ask(&mine, 1, "bot").await.unwrap();
        assert_eq!(r.status(), 200);
        let s: Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
        assert_eq!(s["nodes"][1]["id"], "b");
        assert_eq!(ask(&other, 1, "bot").await.unwrap().status(), 404, "another Bot's board looks missing");
        assert_eq!(ask(&mine, 2, "bot").await.unwrap().status(), 404, "a dashboard is not a whiteboard");
        assert_eq!(ask(&mine, 99, "bot").await.unwrap().status(), 404);
        assert_eq!(ask(&mine, 1, "user").await.unwrap().status(), 403, "the user does not use the Bot door");
        assert_eq!(http.post(&door).header("x-test-caller", "bot").json(&json!({ "from": "nobody", "id": 1 })).send().await.unwrap().status(), 400);
        // the Bot reads the owner's edit
        let mut e = s.clone();
        e["nodes"][0]["text"] = json!("Edited");
        assert_eq!(http.post(&wb).json(&json!({ "scene": e, "baseVersion": 1 })).send().await.unwrap().status(), 200);
        let s: Value = serde_json::from_str(&ask(&mine, 1, "bot").await.unwrap().text().await.unwrap()).unwrap();
        assert_eq!(s["nodes"][0]["text"], "Edited");
        // the kit file is served without a login
        assert!(kit_names().contains(&"whiteboard-1.js"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn whiteboard_is_known_by_kind_and_a_type_kind_mismatch_is_refused() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Planner", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        // --type whiteboard with another kind: refused in plain words, nothing is stored
        let r = bot_post(&http, &base, &dir, &bot, "x.html", "<h1>x</h1>", json!({ "type": "whiteboard", "kind": "design", "title": "Mixed" })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("do not mix"));
        let r = bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "type": "whiteboard", "kind": "file", "title": "Mixed" })).await;
        assert_eq!(r.status(), 400);
        // --kind whiteboard with another type: refused too
        let r = bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "type": "dashboard", "kind": "whiteboard", "title": "Mixed" })).await;
        assert_eq!(r.status(), 400);
        assert_eq!(app.db.with(|c| c.query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap(), 0);
        // --type whiteboard on a new version of a design board: refused, the design is untouched
        assert_eq!(bot_post(&http, &base, &dir, &bot, "d.html", "<h1>d</h1>", json!({ "type": "mockup", "title": "Design" })).await.status(), 200);
        let r = bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "type": "whiteboard", "id": 1 })).await;
        assert_eq!(r.status(), 400);
        let a = app.db.with(|c| get_art(c, 1)).unwrap();
        assert_eq!((a.kind.as_str(), a.typ.as_str(), a.current_version), ("design", "mockup", 1));
        // --kind whiteboard on a design board, and --kind design on a whiteboard: refused in plain words, both boards untouched
        let r = bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "kind": "whiteboard", "id": 1 })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("cannot become one"));
        assert_eq!(bot_post(&http, &base, &dir, &bot, "w.json", &flow().to_string(), json!({ "kind": "whiteboard", "title": "Flow" })).await.status(), 200);
        let r = bot_post(&http, &base, &dir, &bot, "x.html", "<h1>x</h1>", json!({ "kind": "design", "id": 2 })).await;
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("stays one"));
        let (d, w) = app.db.with(|c| (get_art(c, 1).unwrap(), get_art(c, 2).unwrap()));
        assert_eq!((d.kind.as_str(), d.current_version, w.kind.as_str(), w.current_version), ("design", 1, "whiteboard", 1));
        // the same kind is fine
        assert_eq!(bot_post(&http, &base, &dir, &bot, "w2.json", &flow().to_string(), json!({ "kind": "whiteboard", "id": 2 })).await.status(), 200);
        // the good forms still work and always give kind and type whiteboard
        assert_eq!(bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "kind": "whiteboard", "type": "whiteboard", "title": "A" })).await.status(), 200);
        let a = app.db.with(|c| get_art(c, 2)).unwrap();
        assert_eq!((a.kind.as_str(), a.typ.as_str()), ("whiteboard", "whiteboard"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn whiteboard_publish_reply_tells_the_bot_to_read_the_owners_edit() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Planner", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = bot_post(&http, &base, &dir, &bot, "f.json", &flow().to_string(), json!({ "kind": "whiteboard", "title": "Flow" })).await;
        assert!(!r.text().await.unwrap().contains("Heads up"), "nothing was edited yet");
        let wb = format!("{base}/api/artifacts/1/whiteboard");
        let mut e = flow();
        e["nodes"][0]["text"] = json!("Edited");
        assert_eq!(http.post(&wb).json(&json!({ "scene": e, "baseVersion": 1 })).send().await.unwrap().status(), 200);
        // the Bot publishes over the edit: its reply says so, and names the version to read
        let r = bot_post(&http, &base, &dir, &bot, "f2.json", &flow().to_string(), json!({ "id": 1 })).await;
        let t = r.text().await.unwrap();
        assert!(t.contains("Heads up") && t.contains("version 2") && t.contains("botctl artifact scene 1 --version 2"), "{t}");
        // the next publish is over the Bot's own version: no note
        let r = bot_post(&http, &base, &dir, &bot, "f3.json", &flow().to_string(), json!({ "id": 1 })).await;
        assert!(!r.text().await.unwrap().contains("Heads up"));
        // a Bot that only uses the same note is not the owner: no false heads up
        let r = bot_post(&http, &base, &dir, &bot, "f4.json", &flow().to_string(), json!({ "id": 1, "note": "Edited by you" })).await;
        assert!(!r.text().await.unwrap().contains("Heads up"));
        let r = bot_post(&http, &base, &dir, &bot, "f5.json", &flow().to_string(), json!({ "id": 1 })).await;
        assert!(!r.text().await.unwrap().contains("Heads up"), "the newest version was the Bot's, whatever its note said");
        // an older version can be read (the owner's edit), the default is the newest
        let door = format!("{base}/api/artifact/scene");
        let read = |v: Value| http.post(&door).header("x-test-caller", "bot").json(&v).send();
        let old: Value = serde_json::from_str(&read(json!({ "from": bot, "id": 1, "version": 2 })).await.unwrap().text().await.unwrap()).unwrap();
        assert_eq!(old["nodes"][0]["text"], "Edited");
        assert_eq!(read(json!({ "from": bot, "id": 1, "version": 9 })).await.unwrap().status(), 404);
        for v in [json!("abc"), json!(0), json!(-1), json!(true)] {
            assert_eq!(read(json!({ "from": bot, "id": 1, "version": v })).await.unwrap().status(), 400, "{v}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
