//! Editable Sheets: a Library Sheet (an artifact of kind `file`, format csv or tsv) that the user and the Bot both edit.
//! It works the way editable Docs do (see `artifacts_docs.rs`), with cells in place of passages:
//! - The newest version always holds the newest cells.
//! - A Bot edit sets one or more cells (`set_cells`) and records each as a "change" beside the new version (`v<n>.marks.json`).
//!   The user then keeps it (`keep`: the marks go) or puts it back (`put_back`: the old words return as a NEW version).
//! - The user's own typing is saved as a new version (`user_save`), so nothing is ever deleted.
//! - `xlsx` builds a plain .xlsx file from the cells (export only).
use super::docs::{dir, prior_path, publish, read_marks, settle, write_marks};
use super::*;

const FORMATS: &[&str] = &["csv", "tsv"];
/// Largest sheet the editor opens or saves.
pub const MAX_ROWS: usize = 5000;
pub const MAX_COLS: usize = 100;
/// Longest text in one cell, in characters.
pub const MAX_CELL: usize = 4000;
/// Most cells one request to a Bot may name, and most a Bot may set in one go.
pub const MAX_CELLS: usize = 400;
/// Largest file the editor opens (a save sends it back as JSON, which is bigger; see SAVE_BODY).
pub const MAX_EDIT_BYTES: i64 = 6 * 1024 * 1024;

pub type Grid = Vec<Vec<String>>;

fn sep(format: &str) -> char {
    if format == "tsv" { '\t' } else { ',' }
}

/// CSV and TSV text to rows. Quoted cells may hold the separator, quotes ("" is one quote) and line breaks.
/// Blank lines in the middle stay (the addresses must match what the screen shows); blank rows at the end go.
pub fn parse(src: &str, sep: char) -> Grid {
    let t = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut rows: Grid = vec![];
    let (mut row, mut cell, mut q, mut seen) = (vec![], String::new(), false, false);
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        seen = true;
        if q {
            if c == '"' {
                if it.peek() == Some(&'"') { cell.push('"'); it.next(); } else { q = false; }
            } else { cell.push(c); }
        } else if c == '"' && cell.is_empty() {
            q = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && it.peek() == Some(&'\n') { it.next(); }
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
            seen = false;
        } else { cell.push(c); }
    }
    if seen || !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    norm(rows)
}

/// Every row as wide as the widest, and no empty rows at the end.
pub fn norm(mut rows: Grid) -> Grid {
    while rows.last().is_some_and(|r| r.iter().all(|x| x.is_empty())) {
        rows.pop();
    }
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    for r in rows.iter_mut() {
        r.resize(w, String::new());
    }
    rows
}

pub fn serialize(rows: &Grid, sep: char) -> String {
    let q = |x: &str| -> String {
        if x.contains([sep, '"', '\n', '\r']) { format!("\"{}\"", x.replace('"', "\"\"")) } else { x.to_string() }
    };
    let mut out = String::new();
    for r in rows {
        out.push_str(&r.iter().map(|x| q(x)).collect::<Vec<_>>().join(&sep.to_string()));
        out.push('\n');
    }
    out
}

/// Column number to its letters: 0 is A, 26 is AA.
pub fn col_name(mut c: usize) -> String {
    let mut s = vec![];
    loop {
        s.push((b'A' + (c % 26) as u8) as char);
        if c < 26 { break; }
        c = c / 26 - 1;
    }
    s.iter().rev().collect()
}

/// "B3" to (row 2, column 1), both counted from 0.
pub fn parse_cell(a: &str) -> Option<(usize, usize)> {
    let a = a.trim();
    let letters: String = a.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits = &a[letters.len()..];
    if letters.is_empty() || letters.len() > 3 || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let col = letters.to_ascii_uppercase().bytes().fold(0usize, |n, b| n * 26 + (b - b'A') as usize + 1) - 1;
    let row = digits.parse::<usize>().ok()?.checked_sub(1)?;
    (row < MAX_ROWS && col < MAX_COLS).then_some((row, col))
}

/// "B2:C5" (or one cell) to (first row, first column, last row, last column).
pub fn parse_range(a: &str) -> Option<(usize, usize, usize, usize)> {
    let (x, y) = a.split_once(':').unwrap_or((a, a));
    let (r1, c1) = parse_cell(x)?;
    let (r2, c2) = parse_cell(y)?;
    Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

fn cell_at(g: &Grid, r: usize, c: usize) -> &str {
    g.get(r).and_then(|x| x.get(c)).map(|s| s.as_str()).unwrap_or("")
}

fn put(g: &mut Grid, r: usize, c: usize, v: &str) {
    if g.len() <= r { g.resize(r + 1, vec![]); }
    let w = g.iter().map(|x| x.len()).max().unwrap_or(0).max(c + 1);
    for x in g.iter_mut() { x.resize(w, String::new()); }
    g[r][c] = v.to_string();
}

/// The Sheet and its newest cells. Errors when it is not a csv or tsv file.
fn load(c: &Connection, data_dir: &FsPath, id: i64) -> Result<(Art, Ver, Grid), ApiError> {
    let a = get_art(c, id).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Sheet"))?;
    let v = get_ver(c, id, a.current_version).ok_or_else(|| not_found("Sheet"))?;
    if a.kind != "file" || !FORMATS.contains(&v.format.as_str()) {
        return Err(bad("Only CSV and TSV sheets can be edited."));
    }
    let bytes = std::fs::read(dir(data_dir, id).join(&v.file)).map_err(io_err)?;
    let text = String::from_utf8(bytes).map_err(|_| bad("That sheet is not text."))?;
    Ok((a, v.clone(), parse(&text, sep(&v.format))))
}

fn cell_json(r: usize, c: usize, old: &str, new: &str) -> Value {
    json!({ "cell": format!("{}{}", col_name(c), r + 1), "r": r, "c": c, "old": old, "new": new })
}

/// What the screen needs: the cells, the version, and the changes waiting for a decision.
pub fn state(c: &Connection, data_dir: &FsPath, id: i64) -> Result<Value, ApiError> {
    let (a, v, g) = load(c, data_dir, id)?;
    let editable = v.size <= MAX_EDIT_BYTES && g.len() <= MAX_ROWS && g.iter().all(|r| r.len() <= MAX_COLS && r.iter().all(|x| x.chars().count() <= MAX_CELL));
    let g = if editable { g } else { vec![] }; // a sheet too big to edit is not sent to the screen
    Ok(json!({ "id": id, "editable": editable, "botId": a.bot_id, "title": a.title, "format": v.format, "version": a.current_version, "rows": g, "marks": read_marks(data_dir, id, v.version), "style": read_style(data_dir, id) }))
}

/// How the Sheet looks (column widths, row heights, formats, colours, frozen lines, hidden lines, merges). It sits beside the CSV
/// in one small file, so the CSV stays plain for Bots. One file for all versions; the screen owns it.
pub const MAX_STYLE_BYTES: usize = 400 * 1024;
fn style_path(data_dir: &FsPath, id: i64) -> std::path::PathBuf { dir(data_dir, id).join("sheet-style.json") }
pub fn read_style(data_dir: &FsPath, id: i64) -> Value {
    std::fs::read(style_path(data_dir, id)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|v| v.is_object()).unwrap_or_else(|| json!({}))
}
pub fn write_style(data_dir: &FsPath, id: i64, style: &Value) -> Result<(), ApiError> {
    if !style.is_object() { return Err(bad("Send the look of the sheet.")); }
    // Colours are plain hex and sizes are numbers: nothing else can reach the page's style attributes.
    let hex = |v: &Value| v.as_str().is_some_and(|c| c.len() >= 4 && c.len() <= 9 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()));
    if let Some(cells) = style.get("cells") {
        let cells = cells.as_object().ok_or_else(|| bad("Send the look of the sheet."))?;
        for o in cells.values() {
            for k in ["col", "bg"] { if let Some(v) = o.get(k) { if !hex(v) { return Err(bad("Send the look of the sheet.")); } } }
        }
    }
    for k in ["cw", "rh"] { if let Some(m) = style.get(k) { let m = m.as_object().ok_or_else(|| bad("Send the look of the sheet."))?; if m.values().any(|v| !v.is_number()) { return Err(bad("Send the look of the sheet.")); } } }
    let bytes = serde_json::to_vec(style).map_err(|_| bad("Send the look of the sheet."))?;
    if bytes.len() > MAX_STYLE_BYTES { return Err(bad("The formatting of this sheet is too big to save.")); }
    let p = style_path(data_dir, id);
    let tmp = p.with_extension(format!("json.{}.tmp", std::process::id() as u64 ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0)));
    std::fs::write(&tmp, &bytes).map_err(io_err)?;
    std::fs::rename(&tmp, &p).map_err(io_err)?;
    Ok(())
}

fn change_path(data_dir: &FsPath, id: i64, version: i64) -> std::path::PathBuf {
    dir(data_dir, id).join(format!("v{version}.change.json"))
}

/// A Bot sets cells. `base` is the version the Bot read: a cell that differs between that version and now was edited since
/// (by the user or another change), so the Bot's old picture of it is wrong and that cell is left alone and named in `skipped`.
pub fn set_cells(c: &Connection, data_dir: &FsPath, bot_id: &str, id: i64, base: Option<i64>, sets: &[(String, String)], note: &str) -> Result<Value, ApiError> {
    let (a, v, mut g) = load(c, data_dir, id)?;
    if a.bot_id != bot_id {
        return Err(not_found("Sheet"));
    }
    if sets.is_empty() {
        return Err(bad("Give the cells to change with --set \"B3=new words\"."));
    }
    if sets.len() > MAX_CELLS {
        return Err(bad(&format!("Change at most {MAX_CELLS} cells at a time.")));
    }
    let seen: Option<Grid> = match base {
        Some(b) if b != a.current_version => {
            let bv = get_ver(c, id, b).ok_or_else(|| bad("That version of the sheet does not exist."))?;
            let bytes = std::fs::read(dir(data_dir, id).join(&bv.file)).map_err(io_err)?;
            Some(parse(&String::from_utf8_lossy(&bytes), sep(&bv.format)))
        }
        _ => None,
    };
    let mut marks = read_marks(data_dir, id, v.version);
    let mut made: Vec<Value> = vec![];
    let (mut skipped, mut same) = (vec![], 0);
    for (name, new) in sets {
        let (r, col) = parse_cell(name).ok_or_else(|| bad(&format!("\"{name}\" is not a cell. Use a letter and a number, like B3 (up to {} rows and {} columns).", MAX_ROWS, MAX_COLS)))?;
        if new.chars().count() > MAX_CELL {
            return Err(bad("One cell holds about 4000 characters at most."));
        }
        let old = cell_at(&g, r, col).to_string();
        if let Some(s) = &seen {
            if cell_at(s, r, col) != old {
                skipped.push(name.to_ascii_uppercase());
                continue;
            }
        }
        if old == *new {
            same += 1;
            continue;
        }
        put(&mut g, r, col, new);
        made.push(cell_json(r, col, &old, new));
        // A cell that already waits for an answer keeps its first old words, so Put back returns to what you had.
        if let Some(i) = marks.iter().position(|m| m["r"] == r && m["c"] == col) {
            let first = marks[i]["old"].as_str().unwrap_or("").to_string();
            if first == *new { marks.remove(i); } else { marks[i] = cell_json(r, col, &first, new); }
        } else {
            marks.push(cell_json(r, col, &old, new));
        }
    }
    if made.is_empty() {
        if !skipped.is_empty() {
            return Err(conflict(&format!("{} changed since you read the sheet. Read it again with `botctl sheet show --id {id}` and try again.", skipped.join(", "))));
        }
        return Err(bad("Those cells already say that. Nothing changed."));
    }
    if marks.is_empty() && !prior_path(data_dir, id).exists() { /* the Bot undid its own change: nothing waits */ }
    if read_marks(data_dir, id, v.version).is_empty() && !prior_path(data_dir, id).exists() {
        let _ = std::fs::write(prior_path(data_dir, id), &a.status);
    }
    let g = norm(g);
    let text = serialize(&g, sep(&v.format));
    let ver = publish(c, data_dir, &a, &v, &text, if note.trim().is_empty() { "Changed some cells" } else { note }, !marks.is_empty())?;
    write_marks(data_dir, id, ver, &marks)?;
    let _ = std::fs::write(change_path(data_dir, id, ver), serde_json::to_vec(&made).unwrap_or_default());
    settle(c, data_dir, id, marks.len());
    Ok(json!({ "id": id, "version": ver, "changed": made.len(), "unchanged": same, "skipped": skipped, "waiting": marks.len() }))
}

fn session_path(data_dir: &FsPath, id: i64, version: i64) -> std::path::PathBuf {
    dir(data_dir, id).join(format!("v{version}.session"))
}

/// Cells in the newest version that changed since `base`, carried into the user's grid. Each cell is compared with the base
/// version's own file: where the user left a cell as it was in `base` it takes the newest words (a Bot change, a Put back, typing
/// from another screen); where the user typed something else, theirs wins and the cell is counted in `skipped`.
fn merge_forward(c: &Connection, data_dir: &FsPath, id: i64, base: i64, current: &Grid, mine: &Grid) -> (Grid, usize) {
    let Some(bv) = get_ver(c, id, base) else { return (mine.clone(), 0) };
    let Ok(bytes) = std::fs::read(dir(data_dir, id).join(&bv.file)) else { return (mine.clone(), 0) };
    let old = parse(&String::from_utf8_lossy(&bytes), sep(&bv.format));
    let mut g = mine.clone();
    let mut skipped = 0;
    let rows = old.len().max(current.len());
    let cols = old.iter().chain(current.iter()).map(|r| r.len()).max().unwrap_or(0);
    for r in 0..rows {
        for col in 0..cols {
            let (was, now, my) = (cell_at(&old, r, col), cell_at(current, r, col), cell_at(&g, r, col));
            if now == was || my == now { continue; }
            if my == was { put(&mut g, r, col, now); } else { skipped += 1; }
        }
    }
    (g, skipped)
}

/// A Bot is about to read the sheet: the user's next save must start a new version, so a later `--base` check can see it.
pub fn end_session(data_dir: &FsPath, id: i64, version: i64) {
    let _ = std::fs::remove_file(session_path(data_dir, id, version));
}

/// The user's typing: the whole grid. Within one Edit session the first save makes a version and later saves rewrite that same
/// version. If the Bot changed cells meanwhile nothing the user typed is refused: its changes are carried into their cells where
/// they fit, and `skipped` says how many did not.
pub fn user_save(c: &Connection, data_dir: &FsPath, id: i64, rows: Grid, base: i64, session: &str) -> Result<Value, ApiError> {
    let (a, v, cur) = load(c, data_dir, id)?;
    if rows.len() > MAX_ROWS || rows.iter().any(|r| r.len() > MAX_COLS || r.iter().any(|x| x.chars().count() > MAX_CELL)) {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "That sheet is too big to save.".into()));
    }
    if base < 1 || base > a.current_version {
        return Err(bad("That version of the sheet does not exist. Open the sheet again."));
    }
    let rows = norm(rows);
    let (grid, skipped, merged) = if base != a.current_version { let (g, k) = merge_forward(c, data_dir, id, base, &cur, &rows); (norm(g), k, true) } else { (rows, 0, false) };
    if grid == cur {
        return Ok(json!({ "id": id, "version": v.version, "changed": false, "merged": merged, "skipped": skipped, "rows": grid, "marks": read_marks(data_dir, id, v.version) }));
    }
    // A change keeps waiting only while its cell still holds the Bot's words; typing over it answers it.
    let marks: Vec<Value> = read_marks(data_dir, id, v.version).into_iter().filter(|m| cell_at(&grid, m["r"].as_u64().unwrap_or(0) as usize, m["c"].as_u64().unwrap_or(0) as usize) == m["new"].as_str().unwrap_or("\u{0}")).collect();
    let text = serialize(&grid, sep(&v.format));
    let sp = session_path(data_dir, id, v.version);
    let own = !session.is_empty() && !merged && std::fs::read_to_string(&sp).ok().as_deref() == Some(session);
    let ver = if own {
        let target = dir(data_dir, id).join(&v.file);
        let tmp = target.with_extension("saving");
        std::fs::write(&tmp, text.as_bytes()).map_err(io_err)?;
        std::fs::rename(&tmp, &target).map_err(io_err)?; // never leave a cut-short file
        let facts = json!(measure(&v.format, text.as_bytes())).to_string();
        c.execute("UPDATE artifact_versions SET size = ?, checked = ? WHERE artifact_id = ? AND version = ?", params![text.len() as i64, facts, id, v.version]).map_err(io_err)?;
        c.execute("UPDATE artifacts SET updated_at = ? WHERE id = ?", params![now(), id]).map_err(io_err)?;
        super::super::preview::drop_artifact(data_dir, id);
        v.version
    } else {
        let n = publish(c, data_dir, &a, &v, &text, "You edited the sheet", !marks.is_empty())?;
        if !session.is_empty() {
            let _ = std::fs::write(session_path(data_dir, id, n), session);
        }
        n
    };
    write_marks(data_dir, id, ver, &marks)?;
    settle(c, data_dir, id, marks.len());
    Ok(json!({ "id": id, "version": ver, "changed": true, "merged": merged, "skipped": skipped, "rows": grid, "marks": marks }))
}

/// Keep: the marks go; the cells stay as they are.
pub fn keep(c: &Connection, data_dir: &FsPath, id: i64, index: Option<usize>) -> Result<Value, ApiError> {
    let (a, v, _) = load(c, data_dir, id)?;
    let mut marks = read_marks(data_dir, id, v.version);
    match index {
        Some(i) if i < marks.len() => { marks.remove(i); }
        Some(_) => return Err(bad("There is no such change.")),
        None => marks.clear(),
    }
    write_marks(data_dir, id, a.current_version, &marks)?;
    settle(c, data_dir, id, marks.len());
    Ok(json!({ "id": id, "version": a.current_version, "marks": marks }))
}

/// Put back: the old words return (all changes, or one), saved as a new version. A cell the user typed over since stays as typed.
pub fn put_back(c: &Connection, data_dir: &FsPath, id: i64, index: Option<usize>) -> Result<Value, ApiError> {
    let (a, v, mut g) = load(c, data_dir, id)?;
    let marks = read_marks(data_dir, id, v.version);
    if marks.is_empty() {
        return Err(conflict("There is nothing to put back."));
    }
    let pick: Vec<usize> = match index {
        Some(i) if i < marks.len() => vec![i],
        Some(_) => return Err(bad("There is no such change.")),
        None => (0..marks.len()).collect(),
    };
    let mut done = vec![];
    for &i in &pick {
        let (r, col) = (marks[i]["r"].as_u64().unwrap_or(0) as usize, marks[i]["c"].as_u64().unwrap_or(0) as usize);
        if cell_at(&g, r, col) == marks[i]["new"].as_str().unwrap_or("\u{0}") {
            put(&mut g, r, col, marks[i]["old"].as_str().unwrap_or(""));
            done.push(i);
        }
    }
    if done.is_empty() {
        return Err(conflict("That cell was edited since, so it can't be put back by itself. Use Versions to restore an older one."));
    }
    let rest: Vec<Value> = marks.iter().enumerate().filter(|(i, _)| !done.contains(i)).map(|(_, m)| m.clone()).collect();
    let g = norm(g);
    let ver = publish(c, data_dir, &a, &v, &serialize(&g, sep(&v.format)), "You put back a change", !rest.is_empty())?;
    write_marks(data_dir, id, ver, &rest)?;
    settle(c, data_dir, id, rest.len());
    Ok(json!({ "id": id, "version": ver, "rows": g, "marks": rest, "putBack": done.len(), "skipped": pick.len() - done.len() }))
}

/// The cells of a range, one per line with its address, for a Bot to read. Empty cells are left out.
pub fn describe(g: &Grid, r1: usize, c1: usize, r2: usize, c2: usize) -> String {
    let mut out = String::new();
    for r in r1..=r2.min(g.len().saturating_sub(1)) {
        for c in c1..=c2 {
            let v = cell_at(g, r, c);
            if !v.is_empty() {
                out.push_str(&format!("{}{}: {}\n", col_name(c), r + 1, v.replace('\n', "\\n")));
            }
        }
    }
    out
}

/// The message a Bot gets when the user selects cells and asks for a change.
pub fn change_text(user: &str, a: &Art, version: i64, range: &str, cells: &str, header: &str, instruction: &str) -> String {
    format!(
        "{user} asks you to change cells {range} of the Sheet \"{}\" (Sheet id {}, version {version}).\nThe cells (address: words; empty cells are left out):\n\"\"\"\n{cells}\"\"\"\n{}What to change: {}\nChange ONLY those cells, in place, with:\n  botctl sheet set --id {} --base {version} --set \"B3=new words\" --set \"B4=more words\" --note \"<what you changed, a few words>\"\nYou may also set a cell just outside them if the request needs it (a new row or column). Do not publish the Sheet again and do not touch other cells. To read more of it: botctl sheet show --id {} [--range A1:D20]. Then say in one line what you changed. If something is unclear, ask {user}.",
        a.title,
        a.id,
        if header.is_empty() { String::new() } else { format!("The first row, for context:\n\"\"\"\n{header}\"\"\"\n") },
        instruction.trim(),
        a.id,
        a.id,
    )
}

// ---- .xlsx export ---------------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// A zip file with every part stored (not squeezed). Plenty for a spreadsheet, and no new library.
fn zip_stored(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    let mut central: Vec<u8> = vec![];
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        let n = name.as_bytes();
        let mut head = vec![];
        head.extend(0x0403_4b50u32.to_le_bytes());
        head.extend(20u16.to_le_bytes()); // version needed
        head.extend(0u16.to_le_bytes()); // flags
        head.extend(0u16.to_le_bytes()); // stored
        head.extend(0u16.to_le_bytes()); // time
        head.extend(0x0021u16.to_le_bytes()); // date: 1980-01-01
        head.extend(crc.to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((n.len() as u16).to_le_bytes());
        head.extend(0u16.to_le_bytes());
        out.extend(&head);
        out.extend(n);
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes()); // made by
        central.extend(&head[4..30]);
        central.extend(0u16.to_le_bytes()); // comment
        central.extend(0u16.to_le_bytes()); // disk
        central.extend(0u16.to_le_bytes()); // internal attrs
        central.extend(0u32.to_le_bytes()); // external attrs
        central.extend(off.to_le_bytes());
        central.extend(n);
    }
    let cd_at = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(cd_at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn xml(s: &str) -> String {
    s.chars().filter(|c| matches!(c, '\t' | '\n' | '\r') || (*c >= ' ' && *c != '\u{fffe}' && *c != '\u{ffff}')).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A plain number (not a phone number or a code with a leading zero) is stored as a number, so it adds up in Excel.
fn as_number(s: &str) -> Option<&str> {
    let t = s.trim();
    let body = t.strip_prefix('-').unwrap_or(t);
    let (int, frac) = body.split_once('.').map_or((body, ""), |(a, b)| (a, b));
    let ok = !int.is_empty() && int.chars().all(|c| c.is_ascii_digit()) && (int == "0" || !int.starts_with('0')) && frac.chars().all(|c| c.is_ascii_digit()) && (body.contains('.') == !frac.is_empty());
    (ok && int.len() + frac.len() <= 11).then_some(t)
}

/// The cells as an .xlsx file: one sheet, the first row in bold and held in place, plain text and numbers (no formulas).
pub fn xlsx(title: &str, g: &Grid) -> Vec<u8> { xlsx_styled(title, g, &json!({})) }

/// The same file with the screen's column widths and frozen lines (the look file beside the CSV).
pub fn xlsx_styled(title: &str, g: &Grid, style: &Value) -> Vec<u8> {
    let fr = style["fr"].as_u64().unwrap_or(if style.get("fr").is_some() { 0 } else { 1 }).min(50);
    let fc = style["fc"].as_u64().unwrap_or(0).min(50);
    let pane = if fr == 0 && fc == 0 { String::new() } else {
        let tl = format!("{}{}", col_name(fc as usize), fr + 1);
        let active = if fr > 0 && fc > 0 { "bottomRight" } else if fr > 0 { "bottomLeft" } else { "topRight" };
        format!("<pane{}{} topLeftCell=\"{tl}\" activePane=\"{active}\" state=\"frozen\"/>", if fc > 0 { format!(" xSplit=\"{fc}\"") } else { String::new() }, if fr > 0 { format!(" ySplit=\"{fr}\"") } else { String::new() })
    };
    let mut sheet = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\">{pane}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");
    let w = g.iter().map(|r| r.len()).max().unwrap_or(0);
    if w > 0 {
        sheet.push_str("<cols>");
        for c in 0..w {
            let len = g.iter().map(|r| r.get(c).map_or(0, |x| x.chars().take(60).count())).max().unwrap_or(8);
            let w = style["cw"][c.to_string()].as_f64().map(|px| (px / 7.0).clamp(4.0, 120.0)).unwrap_or(((len + 2).clamp(8, 60)) as f64);
            sheet.push_str(&format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", c + 1, w));
        }
        sheet.push_str("</cols>");
    }
    sheet.push_str("<sheetData>");
    for (r, row) in g.iter().enumerate() {
        sheet.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, v) in row.iter().enumerate() {
            if v.is_empty() { continue; }
            let at = format!("{}{}", col_name(c), r + 1);
            let s = if r == 0 { " s=\"1\"" } else { "" };
            if let Some(f) = v.strip_prefix('=').filter(|f| f.chars().next().is_some_and(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '(' | '-' | '+' | '"' | '$' | '.'))) {
                sheet.push_str(&format!("<c r=\"{at}\"{s}><f>{}</f></c>", xml(f)));
                continue;
            }
            match as_number(v) {
                Some(n) if r > 0 => sheet.push_str(&format!("<c r=\"{at}\"{s}><v>{n}</v></c>")),
                _ => sheet.push_str(&format!("<c r=\"{at}\"{s} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml(v))),
            }
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let name: String = title.chars().filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':')).take(31).collect();
    let name = name.trim().trim_matches('\'').to_string();
    let name = if name.is_empty() || name.eq_ignore_ascii_case("history") { "Sheet1".to_string() } else { name };
    let workbook = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets><calcPr fullCalcOnLoad=\"1\"/></workbook>", xml(&name));
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let wrels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>";
    let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>";
    zip_stored(&[
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", wrels.as_bytes().to_vec()),
        ("xl/styles.xml", styles.as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml", sheet.into_bytes()),
    ])
}

// ---- routes ----

pub async fn sheet_state(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // Opening a Sheet is the user's answer to "ready to review": it leaves the queue, as a Doc does. A Sheet with changes waiting stays.
    let (s, left_queue) = app.db.with(|c| {
        let s = state(c, &app.cfg.data_dir, id)?;
        let mut left = false;
        if s["marks"].as_array().is_some_and(|m| m.is_empty()) {
            left = c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ? AND status = 'pending'", [id]).unwrap_or(0) > 0;
        }
        Ok::<_, ApiError>((s, left))
    })?;
    if left_queue {
        if let Some(a) = app.db.with(|c| get_art(c, id)) {
            set_card_status(&app, &a, "approved");
            docs::note_opened(&app, &a);
            if let Some(mid) = a.message_id {
                waiting::close_for_message(&app, mid, "Opened");
            }
        }
    }
    Ok(Json(s))
}

/// Biggest request body for a save (the server's usual 2 MB would refuse a sheet that is inside the limits).
pub const SAVE_BODY: usize = 12 * 1024 * 1024;

pub async fn sheet_save(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rows: Grid = serde_json::from_value(v["rows"].clone()).map_err(|_| bad("Send the rows."))?;
    let base = v["base"].as_i64().ok_or_else(|| bad("Say which version you started from."))?;
    let session = v["session"].as_str().unwrap_or("");
    Ok(Json(app.db.with(|c| user_save(c, &app.cfg.data_dir, id, rows, base, &session.chars().take(40).collect::<String>()))?))
}

pub async fn sheet_style(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    app.db.with(|c| load(c, &app.cfg.data_dir, id).map(|_| ()))?; // only a Sheet that exists and can be edited
    write_style(&app.cfg.data_dir, id, &v["style"])?;
    Ok(Json(json!({ "ok": true })))
}

/// One change picked on the screen names its cell and words, so a list that moved meanwhile never answers the wrong cell.
fn expect_mark(c: &Connection, data_dir: &FsPath, id: i64, v: &Value) -> Result<(), ApiError> {
    let (_, ver, _) = load(c, data_dir, id)?;
    let marks = read_marks(data_dir, id, ver.version);
    let Some(i) = v["index"].as_u64() else {
        // "all": the screen says how many it showed, so a change that arrived meanwhile is not answered unseen
        return match v["count"].as_u64() { Some(n) if n as usize != marks.len() => Err(conflict("The changes moved. Look at them again.")), _ => Ok(()) };
    };
    match marks.get(i as usize) {
        Some(m) if v["cell"].as_str().is_none_or(|x| x == m["cell"].as_str().unwrap_or("")) && v["new"].as_str().is_none_or(|x| x == m["new"].as_str().unwrap_or("")) => Ok(()),
        _ => Err(conflict("The changes moved. Look at them again.")),
    }
}

pub async fn sheet_keep(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(app.db.with(|c| { expect_mark(c, &app.cfg.data_dir, id, &v)?; keep(c, &app.cfg.data_dir, id, v["index"].as_u64().map(|i| i as usize)) })?))
}

pub async fn sheet_put_back(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(app.db.with(|c| { expect_mark(c, &app.cfg.data_dir, id, &v)?; put_back(c, &app.cfg.data_dir, id, v["index"].as_u64().map(|i| i as usize)) })?))
}

/// The user selected cells and said what to change. It goes to the Sheet's Bot as a message.
pub async fn sheet_change(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let range = v["range"].as_str().unwrap_or("").trim().to_ascii_uppercase();
    let instruction = v["instruction"].as_str().unwrap_or("").trim();
    let Some((r1, c1, r2, c2)) = parse_range(&range) else { return Err(bad("Select the cells to change first.")) };
    if instruction.is_empty() {
        return Err(bad("Select cells and say what should change."));
    }
    if instruction.chars().count() > 2000 || (r2 - r1 + 1) * (c2 - c1 + 1) > MAX_CELLS {
        return Err(bad("Select fewer cells (400 at most), or say it in fewer words."));
    }
    let (a, ver, g) = app.db.with(|c| { let r = load(c, &app.cfg.data_dir, id)?; end_session(&app.cfg.data_dir, id, r.1.version); Ok::<_, ApiError>(r) })?;
    let cells = describe(&g, r1, c1, r2, c2);
    let header = if r1 > 0 { describe(&g, 0, 0, 0, g.first().map_or(0, |r| r.len().saturating_sub(1)).min(MAX_COLS)) } else { String::new() };
    let msg_text = change_text(&user_name(&app), &a, ver.version, &range, if cells.is_empty() { "(all empty)\n" } else { &cells }, &header, instruction);
    let msg = app.db.add_message(&a.bot_id, "user", &msg_text, None, false, Some("queued"));
    app.push_message(&msg);
    app.enqueue(msg);
    Ok(Json(json!({ "ok": true, "botId": a.bot_id })))
}

pub async fn sheet_xlsx(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let (a, _, g) = app.db.with(|c| load(c, &app.cfg.data_dir, id))?;
    let style = read_style(&app.cfg.data_dir, id);
    let bytes = xlsx_styled(&a.title, &g, &style);
    let mut res = Response::new(Body::from(bytes));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"));
    if let Ok(d) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", download_name(&a.title, "xlsx"))) {
        h.insert(header::CONTENT_DISPOSITION, d);
    }
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(res)
}

fn sheet_id(v: &Value) -> Result<i64, ApiError> {
    v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Say which Sheet with --id."))
}

/// `botctl sheet set`: the Bot's edit of one or more cells.
pub async fn bot_set(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = sheet_id(&v)?;
    let base = v["base"].as_i64().or_else(|| v["base"].as_str().and_then(|s| s.trim().parse().ok()));
    if base.is_none() {
        return Err(bad("Say which version you read with --base <number>. `botctl sheet show` prints it."));
    }
    let sets: Vec<(String, String)> = v["sets"].as_array().map(|l| l.iter().filter_map(|s| Some((s["cell"].as_str()?.to_string(), s["value"].as_str()?.to_string()))).collect()).unwrap_or_default();
    let r = app.db.with(|c| set_cells(c, &app.cfg.data_dir, &bot.id, id, base, &sets, v["note"].as_str().unwrap_or("")))?;
    app.send(json!({ "type": "artifact" }));
    Ok(Json(r))
}

/// `botctl sheet show`: the cells a Bot may read, one per line with its address.
pub async fn bot_show(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = sheet_id(&v)?;
    let (a, ver, g) = app.db.with(|c| {
        let r = load(c, &app.cfg.data_dir, id)?;
        if r.0.bot_id == bot.id { end_session(&app.cfg.data_dir, id, r.1.version); }
        Ok::<_, ApiError>(r)
    })?;
    if a.bot_id != bot.id {
        return Err(not_found("Sheet"));
    }
    let w = g.first().map_or(0, |r| r.len());
    let (r1, c1, r2, c2) = match v["range"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(r) => parse_range(r.trim()).ok_or_else(|| bad("Give a range like A1:D20."))?,
        None => (0, 0, g.len().saturating_sub(1), w.saturating_sub(1)),
    };
    if (r2 - r1 + 1) * (c2 - c1 + 1) > 2000 {
        return Err(bad("Read at most 2000 cells at a time. Use --range."));
    }
    Ok(Json(json!({ "id": id, "version": ver.version, "rows": g.len(), "cols": w, "text": describe(&g, r1, c1, r2, c2) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, std::path::PathBuf, i64) {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE artifacts (id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT, title TEXT, type TEXT, kind TEXT, job_id TEXT, project_id TEXT, status TEXT, current_version INTEGER, message_id INTEGER, created_at INTEGER, updated_at INTEGER, deleted_at INTEGER, archived_at INTEGER);
CREATE TABLE artifact_versions (artifact_id INTEGER, version INTEGER, format TEXT, file TEXT, size INTEGER, note TEXT, created_at INTEGER, decision TEXT, comment TEXT, decided_at INTEGER, stage TEXT, preview TEXT, checked TEXT, height INTEGER, phone_height INTEGER, note_sent INTEGER NOT NULL DEFAULT 0);").unwrap();
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("sheets-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        let csv = "Name,Seats,Note\nAnna,200,\"likes \"\"red\"\", blue\"\nBen,50,\n";
        let p = publish_version(&c, &d, &NewVersion { bot_id: "a", id: None, title: Some("Invites"), typ: Some("other"), kind: Some("file"), job_id: None, project_id: None, note: "n", stage: "final", format: "csv", bytes: csv.as_bytes(), preview: None }).unwrap();
        (c, d, p.art.id)
    }
    fn set(c: &Connection, d: &std::path::Path, id: i64, base: Option<i64>, cell: &str, v: &str) -> Result<Value, ApiError> {
        set_cells(c, d, "a", id, base, &[(cell.to_string(), v.to_string())], "")
    }
    fn cell(c: &Connection, d: &std::path::Path, id: i64, r: usize, col: usize) -> String {
        cell_at(&load(c, d, id).unwrap().2, r, col).to_string()
    }

    #[test]
    fn csv_round_trips_quotes_commas_and_lines() {
        let g = parse("a,b\r\n\"x, \"\"y\"\"\",\"two\nlines\"\r\n,\r\n", ',');
        assert_eq!(g, vec![vec!["a", "b"], vec!["x, \"y\"", "two\nlines"]]);
        assert_eq!(parse(&serialize(&g, ','), ','), g);
        assert_eq!(parse("\u{feff}a\tb\n1\t2", '\t'), vec![vec!["a", "b"], vec!["1", "2"]]);
        assert!(parse("", ',').is_empty());
        // a blank row in the middle keeps its place, so addresses match the screen
        assert_eq!(parse("a\n\nb\n", ',').len(), 3);
    }

    #[test]
    fn cell_names() {
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(27), "AB");
        assert_eq!(parse_cell("B3"), Some((2, 1)));
        assert_eq!(parse_cell("aa10"), Some((9, 26)));
        assert_eq!(parse_cell("A0"), None);
        assert_eq!(parse_cell("3B"), None);
        assert_eq!(parse_range("C5:B2"), Some((1, 1, 4, 2)));
        assert_eq!(parse_range("B2"), Some((1, 1, 1, 1)));
        assert!(parse_cell("A99999").is_none());
    }

    #[test]
    fn bot_edit_then_keep_or_put_back() {
        let (c, d, id) = setup();
        let r = set(&c, &d, id, Some(1), "B2", "250").unwrap();
        assert_eq!(r["version"], 2);
        let s = state(&c, &d, id).unwrap();
        assert_eq!(s["rows"][1][1], "250");
        assert_eq!(s["marks"][0]["old"], "200");
        assert_eq!(s["marks"][0]["cell"], "B2");
        // typing elsewhere keeps the change waiting
        let mut rows: Grid = serde_json::from_value(s["rows"].clone()).unwrap();
        rows[0][0] = "Who".into();
        let r = user_save(&c, &d, id, rows, 2, "x").unwrap();
        assert_eq!(r["version"], 3);
        assert_eq!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().len(), 1);
        // putting back leaves the typing alone and adds a version
        let r = put_back(&c, &d, id, None).unwrap();
        assert_eq!(r["version"], 4);
        assert_eq!(cell(&c, &d, id, 1, 1), "200");
        assert_eq!(cell(&c, &d, id, 0, 0), "Who");
        assert!(get_ver(&c, id, 2).is_some(), "nothing is deleted");
        set(&c, &d, id, None, "B2", "60").unwrap();
        keep(&c, &d, id, None).unwrap();
        assert!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().is_empty());
        assert_eq!(cell(&c, &d, id, 1, 1), "60");
    }

    #[test]
    fn a_cell_changed_twice_puts_back_to_the_first_words() {
        let (c, d, id) = setup();
        set(&c, &d, id, None, "B2", "1").unwrap();
        set(&c, &d, id, None, "B2", "2").unwrap();
        assert_eq!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().len(), 1);
        put_back(&c, &d, id, None).unwrap();
        assert_eq!(cell(&c, &d, id, 1, 1), "200");
        // changing it back to what it was leaves nothing waiting
        set(&c, &d, id, None, "B3", "x").unwrap();
        set(&c, &d, id, None, "B3", "50").unwrap();
        assert!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_bot_can_grow_the_sheet_and_a_stale_picture_is_refused_cell_by_cell() {
        let (c, d, id) = setup();
        set(&c, &d, id, Some(1), "A4", "Cleo").unwrap();
        let g = load(&c, &d, id).unwrap().2;
        assert_eq!(g.len(), 4);
        assert_eq!(g[3], vec!["Cleo", "", ""]);
        // the user edits C2 (version 3); a Bot that read version 2 may not overwrite it
        let mut rows = g.clone();
        rows[1][2] = "mine".into();
        user_save(&c, &d, id, rows, 2, "s").unwrap();
        let r = set_cells(&c, &d, "a", id, Some(2), &[("C2".into(), "bot".into()), ("A2".into(), "Ann".into())], "").unwrap();
        assert_eq!(r["skipped"][0], "C2");
        assert_eq!(cell(&c, &d, id, 1, 2), "mine");
        assert_eq!(cell(&c, &d, id, 1, 0), "Ann");
        let e = set(&c, &d, id, Some(2), "C2", "bot");
        assert!(e.is_err(), "all cells skipped is an error the Bot reads");
    }

    #[test]
    fn replace_refuses_foreign_bad_and_too_much() {
        let (c, d, id) = setup();
        assert!(set_cells(&c, &d, "b", id, None, &[("A1".into(), "x".into())], "").is_err());
        assert!(set(&c, &d, id, None, "ZZZZ1", "x").is_err());
        assert!(set(&c, &d, id, None, "A1", "Name").is_err(), "no change is not a change");
        assert!(set_cells(&c, &d, "a", id, None, &[], "").is_err());
    }

    #[test]
    fn typing_never_sends_an_approved_sheet_back_to_review_and_a_session_is_one_version() {
        let (c, d, id) = setup();
        c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ?", [id]).unwrap();
        let g = |t: &str| -> Grid { vec![vec![t.into(), "".into()]] };
        assert_eq!(user_save(&c, &d, id, g("one"), 1, "sess").unwrap()["version"], 2);
        assert_eq!(user_save(&c, &d, id, g("one two"), 2, "sess").unwrap()["version"], 2, "same session rewrites the same version");
        assert_eq!(user_save(&c, &d, id, g("one two three"), 2, "other").unwrap()["version"], 3);
        let st: String = c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, "approved");
        set(&c, &d, id, None, "A1", "ONE").unwrap();
        let st: String = c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, "pending");
        keep(&c, &d, id, None).unwrap();
        let st: String = c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, "approved", "answering the changes ends the wait");
    }

    #[test]
    fn a_stale_save_is_merged_never_refused() {
        let (c, d, id) = setup();
        set(&c, &d, id, None, "B2", "250").unwrap(); // version 2
        // the user started at version 1 and typed in another cell
        let mut mine = load(&c, &d, id).unwrap().2;
        mine[1][1] = "200".into();
        mine[0][2] = "Comment".into();
        let r = user_save(&c, &d, id, mine, 1, "s").unwrap();
        assert_eq!(r["merged"], true);
        assert_eq!(r["skipped"], 0);
        assert_eq!(r["rows"][1][1], "250");
        assert_eq!(r["rows"][0][2], "Comment");
        assert_eq!(r["marks"].as_array().unwrap().len(), 1);
        // when they typed in the very cell the Bot changed, theirs wins and it is said
        let mut mine = load(&c, &d, id).unwrap().2;
        mine[2][1] = "51".into();
        set(&c, &d, id, None, "B3", "99").unwrap();
        let r = user_save(&c, &d, id, mine, r["version"].as_i64().unwrap(), "s2").unwrap();
        assert_eq!(r["skipped"], 1);
        assert_eq!(r["rows"][2][1], "51");
        // typing over a changed cell answers that change
        let mut mine = load(&c, &d, id).unwrap().2;
        mine[1][1] = "300".into();
        let v = load(&c, &d, id).unwrap().1.version;
        let r = user_save(&c, &d, id, mine, v, "s3").unwrap();
        assert!(r["marks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_session_ends_when_a_bot_reads_so_base_sees_later_typing() {
        let (c, d, id) = setup();
        let mut g = load(&c, &d, id).unwrap().2;
        g[1][2] = "one".into();
        assert_eq!(user_save(&c, &d, id, g.clone(), 1, "s").unwrap()["version"], 2);
        end_session(&d, id, 2); // the Bot runs `sheet show` and reads version 2
        g[1][2] = "two".into();
        assert_eq!(user_save(&c, &d, id, g, 2, "s").unwrap()["version"], 3, "typing after the read is a new version");
        let r = set_cells(&c, &d, "a", id, Some(2), &[("C2".into(), "bot".into())], "");
        assert!(r.is_err(), "the Bot read version 2, so C2 (typed since) is left alone");
        assert_eq!(cell(&c, &d, id, 1, 2), "two");
    }

    #[test]
    fn a_stale_save_does_not_undo_a_put_back() {
        let (c, d, id) = setup();
        set(&c, &d, id, None, "B2", "250").unwrap(); // v2
        let mut mine = load(&c, &d, id).unwrap().2; // the user's copy, started at v2
        put_back(&c, &d, id, None).unwrap(); // v3: B2 is 200 again
        mine[0][0] = "Who".into();
        let r = user_save(&c, &d, id, mine, 2, "s").unwrap();
        assert_eq!(r["rows"][1][1], "200", "the put back stays");
        assert_eq!(r["rows"][0][0], "Who");
        assert!(user_save(&c, &d, id, vec![vec!["x".into()]], 99, "s").is_err(), "a made-up base is refused");
    }

    #[test]
    fn put_back_does_not_undo_what_you_typed_over() {
        let (c, d, id) = setup();
        set(&c, &d, id, None, "B2", "250").unwrap();
        set(&c, &d, id, None, "B3", "99").unwrap();
        let mut mine = load(&c, &d, id).unwrap().2;
        mine[2][1] = "typed".into();
        user_save(&c, &d, id, mine, 3, "s").unwrap();
        let r = put_back(&c, &d, id, None).unwrap();
        assert_eq!(r["putBack"], 1);
        assert_eq!(cell(&c, &d, id, 2, 1), "typed");
        assert_eq!(cell(&c, &d, id, 1, 1), "200");
    }

    #[test]
    fn xlsx_is_a_real_zip_with_numbers_and_safe_text() {
        let g: Grid = vec![vec!["Name".into(), "Seats".into()], vec!["= 1+1 <b>&".into(), "200".into()], vec!["007".into(), "1.5".into()], vec!["=B2*2".into(), "".into()]];
        let z = xlsx("'Plan: 2026'", &g);
        assert_eq!(&z[..4], &[0x50, 0x4b, 3, 4]);
        let s = String::from_utf8_lossy(&z);
        assert!(s.contains("<c r=\"B2\"><v>200</v></c>"), "numbers are numbers");
        assert!(s.contains("t=\"inlineStr\"><is><t xml:space=\"preserve\">= 1+1 &lt;b&gt;&amp;</t>"), "a formula-looking cell is text");
        assert!(s.contains("<c r=\"A4\"><f>B2*2</f></c>"), "a real formula is exported as a formula");
        assert!(s.contains(">007</t>"), "leading zeros stay text");
        assert!(s.contains("name=\"Plan 2026\""));
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
