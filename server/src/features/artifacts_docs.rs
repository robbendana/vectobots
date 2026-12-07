//! Editable Docs: a Library Doc (an artifact of kind `file`, format md) that the user and the Bot both edit.
//! - The newest version always holds the newest text.
//! - A Bot edit swaps ONE passage (`replace`) and records it as a "change" beside the new version (`v<n>.marks.json`).
//!   The user then keeps it (`keep`: the marks go) or puts it back (`put_back`: the old words return as a NEW version).
//! - The user's own typing is saved as a new version (`user_save`), so nothing is ever deleted.
use super::*;

const DOC_FORMATS: &[&str] = &["md", "markdown", "txt"];
/// Longest passage a change may name, in characters.
pub const MAX_PASSAGE: usize = 4000;

pub(super) fn dir(data_dir: &FsPath, id: i64) -> std::path::PathBuf {
    data_dir.join("artifacts").join(id.to_string())
}

pub fn read_marks(data_dir: &FsPath, id: i64, version: i64) -> Vec<Value> {
    std::fs::read(dir(data_dir, id).join(format!("v{version}.marks.json"))).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default()
}

pub(super) fn write_marks(data_dir: &FsPath, id: i64, version: i64, marks: &[Value]) -> Result<(), ApiError> {
    let p = dir(data_dir, id).join(format!("v{version}.marks.json"));
    if marks.is_empty() {
        let _ = std::fs::remove_file(p);
        return Ok(());
    }
    std::fs::write(p, serde_json::to_vec(marks).unwrap_or_default()).map_err(io_err)
}

/// The Doc and its newest text. Errors when it is not a text Doc.
fn load(c: &Connection, data_dir: &FsPath, id: i64) -> Result<(Art, Ver, String), ApiError> {
    let a = get_art(c, id).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Doc"))?;
    let v = get_ver(c, id, a.current_version).ok_or_else(|| not_found("Doc"))?;
    if a.kind != "file" || !DOC_FORMATS.contains(&v.format.as_str()) {
        return Err(bad("Only Markdown and text Docs can be edited."));
    }
    let bytes = std::fs::read(dir(data_dir, id).join(&v.file)).map_err(io_err)?;
    let text = String::from_utf8(bytes).map_err(|_| bad("That Doc is not text."))?;
    Ok((a, v, text))
}

pub(super) fn prior_path(data_dir: &FsPath, id: i64) -> std::path::PathBuf {
    dir(data_dir, id).join("prior_status")
}

/// When no change from the Bot is waiting any more, the Doc goes back to the status it had before the first one
/// (an approved Doc is approved again), so answering the changes ends the wait.
pub(super) fn settle(c: &Connection, data_dir: &FsPath, id: i64, marks_left: usize) {
    if marks_left > 0 {
        return;
    }
    if let Ok(prev) = std::fs::read_to_string(prior_path(data_dir, id)) {
        let _ = c.execute("UPDATE artifacts SET status = ? WHERE id = ?", params![prev.trim(), id]);
        let _ = std::fs::remove_file(prior_path(data_dir, id));
    }
}

/// Saves a new version. A Doc waits for the user only while changes from its Bot are unanswered: when `waiting` is false the
/// status and the archive mark stay as they were (typing in an approved Doc must not send it back to review).
pub(super) fn publish(c: &Connection, data_dir: &FsPath, a: &Art, v: &Ver, text: &str, note: &str, waiting: bool) -> Result<i64, ApiError> {
    let archived: Option<i64> = c.query_row("SELECT archived_at FROM artifacts WHERE id = ?", [a.id], |r| r.get(0)).ok().flatten();
    let p = publish_version(
        c,
        data_dir,
        &NewVersion { bot_id: &a.bot_id, id: Some(a.id), title: None, typ: None, kind: None, job_id: None, project_id: None, note, stage: "final", format: &v.format, bytes: text.as_bytes(), preview: None },
    )?;
    if !waiting {
        let _ = c.execute("UPDATE artifacts SET status = ?, archived_at = ? WHERE id = ?", params![a.status, archived, a.id]);
    }
    Ok(p.version)
}

/// What the screen needs: the text, the version, and the changes waiting for a decision.
pub fn state(c: &Connection, data_dir: &FsPath, id: i64) -> Result<Value, ApiError> {
    let (a, v, text) = load(c, data_dir, id)?;
    Ok(json!({ "id": id, "botId": a.bot_id, "title": a.title, "version": a.current_version, "text": text, "marks": read_marks(data_dir, id, v.version) }))
}

/// A Bot reads its Doc: the newest text, the version and how many changes still wait for you.
pub fn bot_read_doc(c: &Connection, data_dir: &FsPath, bot_id: &str, id: i64) -> Result<Value, ApiError> {
    let (a, _, _) = load(c, data_dir, id)?;
    if a.bot_id != bot_id {
        return Err(not_found("Doc"));
    }
    let s = state(c, data_dir, id)?;
    Ok(json!({ "id": id, "title": s["title"], "version": s["version"], "text": s["text"], "waiting": s["marks"].as_array().map_or(0, |m| m.len()) }))
}

/// A Bot adds words after a passage (or at the end when `after` is empty). It is one change you can Keep or Put back,
/// like a swap: the paragraph it lands after is the "before", the same paragraph with the new words under it is the "now".
pub fn insert(c: &Connection, data_dir: &FsPath, bot_id: &str, id: i64, after: &str, add: &str, note: &str) -> Result<Value, ApiError> {
    let (a, _, text) = load(c, data_dir, id)?;
    if a.bot_id != bot_id {
        return Err(not_found("Doc"));
    }
    let add = add.trim();
    if add.is_empty() {
        return Err(bad("Say what to add with --text."));
    }
    let (ls, le) = if after.trim().is_empty() {
        // The end of the Doc: its last paragraph. If those words appear elsewhere too, take more lines above until it is only once.
        let t = text.trim_end_matches('\n');
        let starts: Vec<usize> = std::iter::once(0).chain(t.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let mut k = starts.len() - 1;
        while k > 0 && (text.matches(&t[starts[k]..]).count() > 1 || t[starts[k]..].trim().is_empty()) {
            k -= 1;
        }
        (starts[k], t.len())
    } else {
        match text.matches(after).count() {
            0 => return Err(bad("I can't find that passage in the Doc now. Read the Doc again and quote the words you want to add after.")),
            1 => {}
            n => return Err(bad(&format!("That passage appears {n} times. Quote a longer piece so it is only once."))),
        }
        let pos = text.find(after).unwrap_or(0);
        let end = pos + after.len();
        (text[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0), text[end..].find('\n').map(|i| end + i).unwrap_or(text.len()))
    };
    let line = &text[ls..le];
    if line.trim().is_empty() {
        return Err(bad("There is nothing to add after in an empty Doc. Use `botctl artifact publish` for a new Doc."));
    }
    replace(c, data_dir, bot_id, id, line, &format!("{line}\n\n{add}"), note)
}

/// A Bot swaps one passage for new words. The passage must appear exactly once.
pub fn replace(c: &Connection, data_dir: &FsPath, bot_id: &str, id: i64, old: &str, new: &str, note: &str) -> Result<Value, ApiError> {
    let (a, v, text) = load(c, data_dir, id)?;
    if a.bot_id != bot_id {
        return Err(not_found("Doc"));
    }
    if old.trim().is_empty() {
        return Err(bad("Give the passage to change with --old."));
    }
    if old.chars().count() > MAX_PASSAGE || new.chars().count() > MAX_PASSAGE {
        return Err(bad("Change a shorter passage at a time (about 4000 characters at most)."));
    }
    match text.matches(old).count() {
        0 => return Err(bad("I can't find that passage in the Doc now. It may have been edited. Read the Doc again and quote the passage exactly.")),
        1 => {}
        n => return Err(bad(&format!("That passage appears {n} times. Quote a longer piece so it is only once."))),
    }
    let at = text.find(old).unwrap_or(0);
    let next = text.replacen(old, new, 1);
    let mut marks = read_marks(data_dir, id, v.version);
    if marks.is_empty() && !prior_path(data_dir, id).exists() {
        let _ = std::fs::write(prior_path(data_dir, id), &a.status);
    }
    let before: String = { let mut x: Vec<char> = next[..at].chars().rev().take(24).collect(); x.reverse(); x.into_iter().collect() };
    let after: String = next[at + new.len()..].chars().take(24).collect();
    let mark = json!({ "old": old, "new": new, "before": before, "after": after });
    marks.push(mark.clone());
    let ver = publish(c, data_dir, &a, &v, &next, if note.trim().is_empty() { "Changed one passage" } else { note }, true)?;
    write_marks(data_dir, id, ver, &marks)?;
    let _ = std::fs::write(dir(data_dir, id).join(format!("v{ver}.change.json")), serde_json::to_vec(&mark).unwrap_or_default());
    Ok(json!({ "id": id, "version": ver, "changes": marks.len() }))
}

/// Where a change's new words sit in `text`: the one place they appear, else the place whose neighbours match, else None.
fn find_mark(text: &str, m: &Value) -> Option<(usize, usize)> {
    let (new, before, after) = (m["new"].as_str().unwrap_or(""), m["before"].as_str().unwrap_or(""), m["after"].as_str().unwrap_or(""));
    if new.is_empty() {
        let key = format!("{before}{after}");
        if key.is_empty() || text.matches(&key).count() != 1 {
            return None;
        }
        let p = text.find(&key)? + before.len();
        return Some((p, p));
    }
    let hits: Vec<usize> = text.match_indices(new).map(|x| x.0).collect();
    match hits.len() {
        0 => None,
        1 => Some((hits[0], hits[0] + new.len())),
        _ => {
            let good: Vec<usize> = hits.into_iter().filter(|&h| text[..h].ends_with(before) && text[h + new.len()..].starts_with(after)).collect();
            if good.len() == 1 { Some((good[0], good[0] + new.len())) } else { None }
        }
    }
}

fn session_path(data_dir: &FsPath, id: i64, version: i64) -> std::path::PathBuf {
    dir(data_dir, id).join(format!("v{version}.session"))
}

/// The Bot changed the Doc after the user started typing (`base` is behind). Their words win: each change the Bot made since
/// `base` (read from its own record, never rebuilt from a diff) is carried into their text where its old words sit, checked by
/// the words around them, and skipped otherwise. Versions the user saved themselves are ignored. Returns (text, skipped).
fn merge_forward(data_dir: &FsPath, id: i64, base: i64, current: i64, mine: &str) -> (String, usize) {
    let mut text = mine.to_string();
    let mut skipped = 0;
    for n in base + 1..=current {
        let Some(m) = std::fs::read(dir(data_dir, id).join(format!("v{n}.change.json"))).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
        let (old, new, before, after) = (m["old"].as_str().unwrap_or(""), m["new"].as_str().unwrap_or(""), m["before"].as_str().unwrap_or(""), m["after"].as_str().unwrap_or(""));
        // Already there (an earlier save carried it): nothing to do.
        if find_mark(&text, &m).is_some() && !new.is_empty() {
            continue;
        }
        let ctx = format!("{before}{old}{after}");
        if !old.is_empty() && text.matches(&ctx).count() == 1 {
            let at = text.find(&ctx).unwrap_or(0) + before.len();
            text.replace_range(at..at + old.len(), new);
        } else if !old.is_empty() && text.matches(old).count() == 1 {
            text = text.replacen(old, new, 1);
        } else {
            skipped += 1;
        }
    }
    (text, skipped)
}

/// The user's typing. Within one Edit session (`session`) the first save makes a version and later saves rewrite that same
/// version, so ten minutes of typing is one entry. If the Bot changed the Doc meanwhile, nothing the user typed is refused:
/// the Bot's changes are carried into their text where they fit, and `skipped` says how many did not.
pub fn user_save(c: &Connection, data_dir: &FsPath, id: i64, text: &str, base: i64, session: &str) -> Result<Value, ApiError> {
    let (a, v, cur) = load(c, data_dir, id)?;
    if text.len() > 2_000_000 {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "That Doc is too long to save.".into()));
    }
    let (text, skipped, merged) = if base != a.current_version { let (t, k) = merge_forward(data_dir, id, base, a.current_version, text); (t, k, true) } else { (text.to_string(), 0, false) };
    if text == cur {
        return Ok(json!({ "id": id, "version": v.version, "changed": false, "merged": merged, "skipped": skipped, "text": text }));
    }
    let marks: Vec<Value> = read_marks(data_dir, id, v.version).into_iter().filter(|m| find_mark(&text, m).is_some()).collect();
    let sp = session_path(data_dir, id, v.version);
    let own = !session.is_empty() && !merged && std::fs::read_to_string(&sp).ok().as_deref() == Some(session);
    let ver = if own {
        // Same Edit session: rewrite this version's file (temp file, then swap, so a crash never leaves it cut short).
        let target = dir(data_dir, id).join(&v.file);
        let tmp = target.with_extension("saving");
        std::fs::write(&tmp, text.as_bytes()).map_err(io_err)?;
        std::fs::rename(&tmp, &target).map_err(io_err)?;
        let facts = json!(measure(&v.format, text.as_bytes())).to_string();
        c.execute("UPDATE artifact_versions SET size = ?, checked = ? WHERE artifact_id = ? AND version = ?", params![text.len() as i64, facts, id, v.version]).map_err(io_err)?;
        c.execute("UPDATE artifacts SET updated_at = ? WHERE id = ?", params![now(), id]).map_err(io_err)?;
        super::super::preview::drop_artifact(data_dir, id);
        v.version
    } else {
        let n = publish(c, data_dir, &a, &v, &text, "You edited the Doc", !marks.is_empty())?;
        if !session.is_empty() {
            let _ = std::fs::write(session_path(data_dir, id, n), session);
        }
        n
    };
    write_marks(data_dir, id, ver, &marks)?;
    settle(c, data_dir, id, marks.len());
    Ok(json!({ "id": id, "version": ver, "changed": true, "merged": merged, "skipped": skipped, "text": text, "marks": marks }))
}

/// Keep: the marks go; the text stays as it is.
pub fn keep(c: &Connection, data_dir: &FsPath, id: i64, index: Option<usize>) -> Result<Value, ApiError> {
    let (a, v, _) = load(c, data_dir, id)?;
    let mut marks = read_marks(data_dir, id, v.version);
    match index {
        Some(i) if i < marks.len() => {
            marks.remove(i);
        }
        Some(_) => return Err(bad("There is no such change.")),
        None => marks.clear(),
    }
    write_marks(data_dir, id, a.current_version, &marks)?;
    settle(c, data_dir, id, marks.len());
    Ok(json!({ "id": id, "version": a.current_version, "marks": marks }))
}

/// Put back: the old words return (all changes, or one), saved as a new version.
pub fn put_back(c: &Connection, data_dir: &FsPath, id: i64, index: Option<usize>) -> Result<Value, ApiError> {
    let (a, v, mut text) = load(c, data_dir, id)?;
    let marks = read_marks(data_dir, id, v.version);
    if marks.is_empty() {
        return Err(conflict("There is nothing to put back."));
    }
    let pick: Vec<usize> = match index {
        Some(i) if i < marks.len() => vec![i],
        Some(_) => return Err(bad("There is no such change.")),
        None => (0..marks.len()).rev().collect(),
    };
    let mut done = vec![];
    for &i in &pick {
        let old = marks[i]["old"].as_str().unwrap_or("");
        if let Some((a0, b0)) = find_mark(&text, &marks[i]) {
            text.replace_range(a0..b0, old);
            done.push(i);
        }
    }
    if done.is_empty() {
        return Err(conflict("That part was edited since, so it can't be put back by itself. Use Versions to restore an older one."));
    }
    let rest: Vec<Value> = marks.iter().enumerate().filter(|(i, _)| !done.contains(i)).map(|(_, m)| m.clone()).collect();
    let ver = publish(c, data_dir, &a, &v, &text, "You put back a change", !rest.is_empty())?;
    write_marks(data_dir, id, ver, &rest)?;
    settle(c, data_dir, id, rest.len());
    Ok(json!({ "id": id, "version": ver, "text": text, "marks": rest, "putBack": done.len(), "skipped": pick.len() - done.len() }))
}

/// The message a Bot gets when the user selects a passage and asks for a change.
pub fn change_text(user: &str, a: &Art, version: i64, quote: &str, instruction: &str, around: &str) -> String {
    format!(
        "{user} asks you to change one passage of the Doc \"{}\" (Doc id {}, version {version}).\nThe passage:\n\"\"\"\n{quote}\n\"\"\"\nWhat to change: {}\n{}Edit ONLY that passage, in place, with:\n  botctl doc replace --id {} --old \"<the passage exactly as above>\" --new \"<your new words>\" --note \"<what you changed, a few words>\"\nDo not publish the Doc again and do not touch other parts. Then say in one line what you changed. If the passage is gone, tell {user}.",
        a.title,
        a.id,
        instruction.trim(),
        if around.is_empty() { String::new() } else { format!("The text around it, for context only:\n\"\"\"\n{around}\n\"\"\"\n") },
        a.id,
    )
}

/// The message a Bot gets when the user asks about the whole Doc, with nothing selected.
pub fn whole_text(user: &str, a: &Art, version: i64, instruction: &str) -> String {
    format!(
        "{user} asks you to work on the Doc \"{}\" (Doc id {}, version {version}).\nWhat they want: {}\nRead the newest text first, because {user} may have typed in it:\n  botctl doc read --id {}\nThen add or change only what is needed, in place:\n  botctl doc insert --id {} --after \"<a passage of the Doc>\" --text \"<new words>\" --note \"<what you added>\"   (leave out --after to add at the end)\n  botctl doc replace --id {} --old \"<passage exactly as it is>\" --new \"<new words>\" --note \"<what you changed>\"\nOne change at a time. Do not publish the Doc again and do not rewrite what you were not asked to. Then say in one line what you did.",
        a.title, a.id, instruction.trim(), a.id, a.id, a.id,
    )
}

/// Which source characters the screen does not show: emphasis marks, quotes, line breaks, heading, quote and list markers
/// at the start of a line, and link syntax (`[`, `]` and the `(url)` after it).
fn hidden_mask(text: &str, inline_only: bool) -> Vec<bool> {
    let b: Vec<(usize, char)> = text.char_indices().collect();
    let mut hide = vec![false; b.len()];
    let mut line_start = true;
    let mut i = 0;
    while i < b.len() {
        let c = b[i].1;
        if line_start && !inline_only && !matches!(c, '\n') {
            // leading spaces, then # / > / - / * / + / 1. markers (and the space after them)
            let mut k = i;
            while k < b.len() && b[k].1 == ' ' { hide[k] = true; k += 1; }
            let mut m = k;
            while m < b.len() && matches!(b[m].1, '#' | '>') { m += 1; }
            if m == k && m < b.len() && matches!(b[m].1, '-' | '*' | '+') && b.get(m + 1).is_some_and(|x| x.1 == ' ') { m += 1; }
            if m == k { let mut d = m; while d < b.len() && b[d].1.is_ascii_digit() { d += 1; } if d > m && d < b.len() && matches!(b[d].1, '.' | ')') && b.get(d + 1).is_some_and(|x| x.1 == ' ') { m = d + 1; } }
            for x in hide.iter_mut().take(m).skip(k) { *x = true; }
            i = m.max(k);
            line_start = false;
            continue;
        }
        line_start = c == '\n';
        if matches!(c, '*' | '_' | '`' | '\u{201c}' | '\u{201d}' | '"' | '[' | '\n' | '\r') || c.is_whitespace() {
            hide[i] = true;
        } else if c == ']' {
            hide[i] = true;
            if b.get(i + 1).is_some_and(|x| x.1 == '(') {
                let mut k = i + 1;
                while k < b.len() && b[k].1 != ')' && b[k].1 != '\n' { hide[k] = true; k += 1; }
                if k < b.len() && b[k].1 == ')' { hide[k] = true; k += 1; }
                i = k;
                continue;
            }
        }
        i += 1;
    }
    hide
}

/// How many separate runs of `mark` the text holds (`**a**` has two).
fn runs(t: &str, mark: char) -> usize {
    let mut n = 0;
    let mut prev = false;
    for c in t.chars() {
        let m = c == mark;
        if m && !prev { n += 1; }
        prev = m;
    }
    n
}

/// Finds the words the user selected on the screen in the Markdown source. The match ignores what the screen does not show
/// (see `hidden_mask`) and the exact spacing, and then takes in emphasis marks that would be left unpaired.
/// Returns the exact piece of the source, or None when it is not there exactly once.
pub fn locate(text: &str, quote: &str) -> Option<String> {
    let q = quote.trim().trim_end_matches('…').trim();
    if q.is_empty() {
        return None;
    }
    if text.matches(q).count() == 1 {
        return Some(q.to_string());
    }
    let want: Vec<char> = {
        let h = hidden_mask(q, true);
        q.chars().zip(h).filter(|(_, hid)| !hid).map(|(c, _)| c).collect()
    };
    if want.is_empty() {
        return None;
    }
    let mask = hidden_mask(text, false);
    let src: Vec<(usize, char)> = text.char_indices().zip(mask).filter(|(_, hid)| !hid).map(|(x, _)| x).collect();
    let mut hits = vec![];
    for i in 0..src.len().saturating_sub(want.len() - 1) {
        if src[i..i + want.len()].iter().map(|x| x.1).eq(want.iter().copied()) {
            hits.push(i);
        }
    }
    if hits.len() != 1 {
        return None;
    }
    let mut start = src[hits[0]].0;
    let (li, lc) = src[hits[0] + want.len() - 1];
    let mut end = li + lc.len_utf8();
    // Take in emphasis marks that touch an end when the piece has an odd number of them, so `**` stays paired.
    for mark in ['*', '_', '`'] {
        if runs(&text[start..end], mark) % 2 == 1 {
            let tail = text[end..].chars().take_while(|c| *c == mark).count();
            let head = text[..start].chars().rev().take_while(|c| *c == mark).count();
            if tail > 0 { end += tail; } else if head > 0 { start -= head; }
        }
    }
    Some(text[start..end].to_string())
}

fn around(text: &str, quote: &str) -> String {
    let Some(p) = text.find(quote) else { return String::new() };
    let start = text[..p].char_indices().rev().nth(300).map(|(i, _)| i).unwrap_or(0);
    let end_from = p + quote.len();
    let end = text[end_from..].char_indices().nth(300).map(|(i, _)| end_from + i).unwrap_or(text.len());
    text[start..end].to_string()
}

// ---- routes ----

pub async fn doc_state(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // Opening a Doc is the user's answer to "ready to review": it leaves the queue. A Doc with changes waiting stays until they are answered.
    let (s, left_queue) = app.db.with(|c| {
        let s = state(c, &app.cfg.data_dir, id)?;
        let mut left = false;
        if s["marks"].as_array().is_some_and(|m| m.is_empty()) {
            left = c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ? AND status = 'pending'", [id]).unwrap_or(0) > 0;
        }
        Ok::<_, ApiError>((s, left))
    })?;
    if left_queue {
        // The card in the chat and the item on Today follow, or the Bot would say "Needs you" for a Doc that has no Approve button.
        // The Bot is told with a quiet note: it is kept in the chat for its next run and starts no run.
        if let Some(a) = app.db.with(|c| get_art(c, id)) {
            set_card_status(&app, &a, "approved");
            note_opened(&app, &a);
            if let Some(mid) = a.message_id {
                waiting::close_for_message(&app, mid, "Opened");
            }
        }
    }
    Ok(Json(s))
}

/// Tells the Bot its Doc left review because its owner opened it. Saved as a finished message, so no run starts and no cost is added.
pub(super) fn note_opened(app: &App, a: &Art) {
    let text = format!("{} opened artifact {} \"{}\" v{}, so it is out of review. No reply is needed.", user_name(app), a.id, a.title, a.current_version);
    let msg = app.db.add_message_plain(&a.bot_id, "user", &format!("You opened \u{201c}{}\u{201d}", a.title), &text, Some("info"), Some("done"));
    app.push_message(&msg);
}

pub async fn doc_save(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let text = v["text"].as_str().ok_or_else(|| bad("Send the text."))?;
    let base = v["base"].as_i64().ok_or_else(|| bad("Say which version you started from."))?;
    let session = v["session"].as_str().unwrap_or("");
    Ok(Json(app.db.with(|c| user_save(c, &app.cfg.data_dir, id, text, base, &session.chars().take(40).collect::<String>()))?))
}

/// Keep and Put back name the change they were shown: if the list moved meanwhile, nothing is answered unseen.
fn expect_mark(c: &Connection, data_dir: &FsPath, id: i64, v: &Value) -> Result<(), ApiError> {
    let (_, ver, _) = load(c, data_dir, id)?;
    let marks = read_marks(data_dir, id, ver.version);
    let Some(i) = v["index"].as_u64() else {
        return match v["count"].as_u64() { Some(n) if n as usize != marks.len() => Err(conflict("The changes moved. Look at them again.")), _ => Ok(()) };
    };
    match marks.get(i as usize) {
        Some(m) if v["new"].as_str().is_none_or(|x| x == m["new"].as_str().unwrap_or("")) && v["old"].as_str().is_none_or(|x| x == m["old"].as_str().unwrap_or("")) => Ok(()),
        _ => Err(conflict("The changes moved. Look at them again.")),
    }
}

pub async fn doc_keep(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(app.db.with(|c| { expect_mark(c, &app.cfg.data_dir, id, &v)?; keep(c, &app.cfg.data_dir, id, v["index"].as_u64().map(|i| i as usize)) })?))
}

pub async fn doc_put_back(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(app.db.with(|c| { expect_mark(c, &app.cfg.data_dir, id, &v)?; put_back(c, &app.cfg.data_dir, id, v["index"].as_u64().map(|i| i as usize)) })?))
}

/// The user selected a passage and said what to change. It goes to the Doc's Bot as a message.
pub async fn doc_change(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let quote = v["quote"].as_str().unwrap_or("").trim();
    let instruction = v["instruction"].as_str().unwrap_or("").trim();
    if instruction.is_empty() {
        return Err(bad("Say what should change."));
    }
    if quote.chars().count() > MAX_PASSAGE || instruction.chars().count() > 2000 {
        return Err(bad("Select a shorter passage, or say it in fewer words."));
    }
    let (a, ver, text) = app.db.with(|c| load(c, &app.cfg.data_dir, id))?;
    if quote.is_empty() {
        // Nothing selected: the request is about the whole Doc. The Bot reads it and adds or changes what it needs to.
        let msg_text = whole_text(&user_name(&app), &a, ver.version, instruction);
        let msg = app.db.add_message(&a.bot_id, "user", &msg_text, None, false, Some("queued"));
        app.push_message(&msg);
        app.enqueue(msg);
        return Ok(Json(json!({ "ok": true, "botId": a.bot_id })));
    }
    let Some(exact) = locate(&text, quote) else {
        return Err(conflict("I can't find that exact passage in the Doc. Select it again, a little shorter."));
    };
    let quote = exact.as_str();
    let msg_text = change_text(&user_name(&app), &a, ver.version, quote, instruction, &around(&text, quote));
    let shown = format!("You asked for a change in \u{201c}{}\u{201d}\n\u{201c}{}\u{201d}\n{}", a.title, quote, instruction);
    let msg = app.db.add_message_plain(&a.bot_id, "user", &shown, &msg_text, Some("change"), Some("queued"));
    app.push_message(&msg);
    app.enqueue(msg);
    Ok(Json(json!({ "ok": true, "botId": a.bot_id })))
}

pub async fn bot_read(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Say which Doc with --id."))?;
    Ok(Json(app.db.with(|c| bot_read_doc(c, &app.cfg.data_dir, &bot.id, id))?))
}

pub async fn bot_insert(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Say which Doc with --id."))?;
    let r = app.db.with(|c| insert(c, &app.cfg.data_dir, &bot.id, id, v["after"].as_str().unwrap_or(""), v["text"].as_str().unwrap_or(""), v["note"].as_str().unwrap_or("")))?;
    Ok(Json(r))
}

/// `botctl doc replace`: the Bot's edit of one passage.
pub async fn bot_replace(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Say which Doc with --id."))?;
    let r = app.db.with(|c| replace(c, &app.cfg.data_dir, &bot.id, id, v["old"].as_str().unwrap_or(""), v["new"].as_str().unwrap_or(""), v["note"].as_str().unwrap_or("")))?;
    Ok(Json(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Connection, std::path::PathBuf, i64) {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE artifacts (id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT, title TEXT, type TEXT, kind TEXT, job_id TEXT, project_id TEXT, status TEXT, current_version INTEGER, message_id INTEGER, created_at INTEGER, updated_at INTEGER, deleted_at INTEGER, archived_at INTEGER);
CREATE TABLE artifact_versions (artifact_id INTEGER, version INTEGER, format TEXT, file TEXT, size INTEGER, note TEXT, created_at INTEGER, decision TEXT, comment TEXT, decided_at INTEGER, stage TEXT, preview TEXT, checked TEXT, height INTEGER, phone_height INTEGER, note_sent INTEGER NOT NULL DEFAULT 0);").unwrap();
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("docs-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        let p = publish_version(&c, &d, &NewVersion { bot_id: "a", id: None, title: Some("Plan"), typ: Some("document"), kind: Some("file"), job_id: None, project_id: None, note: "n", stage: "final", format: "md", bytes: b"# Plan\n\nWe invite 200 people. Then we watch cost.\n", preview: None }).unwrap();
        (c, d, p.art.id)
    }

    #[test]
    fn a_bot_reads_and_adds_words_after_a_passage_and_you_can_put_them_back() {
        let (c, d, id) = setup();
        let r = bot_read_doc(&c, &d, "a", id).unwrap();
        assert_eq!(r["version"], 1);
        assert!(bot_read_doc(&c, &d, "other", id).is_err());
        insert(&c, &d, "a", id, "200 people", "A new paragraph about cost.", "adds cost").unwrap();
        let s = state(&c, &d, id).unwrap();
        assert!(s["text"].as_str().unwrap().contains("watch cost.\n\nA new paragraph about cost."), "{s}");
        assert_eq!(s["marks"].as_array().unwrap().len(), 1);
        put_back(&c, &d, id, Some(0)).unwrap();
        let s = state(&c, &d, id).unwrap();
        assert!(!s["text"].as_str().unwrap().contains("A new paragraph"), "{s}");
        // at the end, and a passage that is not there
        insert(&c, &d, "a", id, "", "The end.", "").unwrap();
        insert(&c, &d, "a", id, "", "The end.", "").unwrap(); // the last line now repeats: still finds one place
        assert!(state(&c, &d, id).unwrap()["text"].as_str().unwrap().trim_end().ends_with("The end."));
        assert!(insert(&c, &d, "a", id, "not in the doc", "x", "").is_err());
    }

    #[test]
    fn bot_edit_then_keep_or_put_back() {
        let (c, d, id) = setup();
        let r = replace(&c, &d, "a", id, "200 people", "50 people", "Smaller start").unwrap();
        assert_eq!(r["version"], 2);
        let s = state(&c, &d, id).unwrap();
        assert!(s["text"].as_str().unwrap().contains("50 people"), "{s}");
        assert_eq!(s["marks"].as_array().unwrap().len(), 1);
        // typing elsewhere keeps the change waiting
        let t = s["text"].as_str().unwrap().replace("# Plan", "# Launch plan");
        let r = user_save(&c, &d, id, &t, 2, "x").unwrap();
        assert_eq!(r["version"], 3);
        assert_eq!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().len(), 1);
        // putting back leaves the typing alone and adds a version
        let r = put_back(&c, &d, id, None).unwrap();
        assert_eq!(r["version"], 4);
        let t = r["text"].as_str().unwrap();
        assert!(t.contains("200 people") && t.contains("# Launch plan"));
        assert!(get_ver(&c, id, 2).is_some(), "nothing is deleted");
        // keep clears marks
        replace(&c, &d, "a", id, "200 people", "60 people", "").unwrap();
        keep(&c, &d, id, None).unwrap();
        assert!(state(&c, &d, id).unwrap()["marks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn selected_words_are_found_in_the_source() {
        let t = "# Plan\n\nWe **invite 200 people** to the\nfirst week. Next: price.\n";
        assert_eq!(locate(t, "We invite 200 people to the first week.").unwrap(), "We **invite 200 people** to the\nfirst week.");
        // starting inside bold: the opening marks come along so they stay paired
        assert_eq!(locate(t, "invite 200 people to the first…").unwrap(), "**invite 200 people** to the\nfirst");
        assert!(locate(t, "not here").is_none());
        assert!(locate("a a", "a").is_none(), "twice is not found");
        // across list items and a link
        let l = "Checks:\n- How many [finished setup](https://x.test/a) in 15 minutes.\n- What each person costs.\n1. Third item\n";
        assert_eq!(locate(l, "How many finished setup in 15 minutes. What each person costs.").unwrap(), "How many [finished setup](https://x.test/a) in 15 minutes.\n- What each person costs.");
        assert_eq!(locate(l, "costs. Third item").unwrap(), "costs.\n1. Third item");
    }

    #[test]
    fn put_back_finds_a_repeated_or_deleted_passage() {
        let (c, d, id) = setup();
        user_save(&c, &d, id, "# Plan\n\nwe go. Then we go. Then rest.\n", 1, "s").unwrap();
        // the Bot changes the SECOND "we go" place; the same words also appear first
        replace(&c, &d, "a", id, "Then we go.", "Then we run.", "").unwrap();
        replace(&c, &d, "a", id, " Then rest.", "", "cut").unwrap(); // a deletion
        let r = put_back(&c, &d, id, None).unwrap();
        assert_eq!(r["text"], "# Plan\n\nwe go. Then we go. Then rest.\n");
    }

    #[test]
    fn typing_never_sends_an_approved_doc_back_to_review_and_a_session_is_one_version() {
        let (c, d, id) = setup();
        c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ?", [id]).unwrap();
        let r = user_save(&c, &d, id, "# Plan\n\none\n", 1, "sess").unwrap();
        assert_eq!(r["version"], 2);
        let r = user_save(&c, &d, id, "# Plan\n\none two\n", 2, "sess").unwrap();
        assert_eq!(r["version"], 2, "same session rewrites the same version");
        let r = user_save(&c, &d, id, "# Plan\n\none two three\n", 2, "other").unwrap();
        assert_eq!(r["version"], 3, "a new session is a new version");
        let st: String = c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, "approved");
        // a Bot change does wait for the user
        replace(&c, &d, "a", id, "one two", "ONE", "").unwrap();
        let st: String = c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, "pending");
    }

    #[test]
    fn answering_the_changes_restores_the_status() {
        let (c, d, id) = setup();
        c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ?", [id]).unwrap();
        let status = |c: &Connection| -> String { c.query_row("SELECT status FROM artifacts WHERE id = ?", [id], |r| r.get(0)).unwrap() };
        replace(&c, &d, "a", id, "200 people", "50 people", "").unwrap();
        replace(&c, &d, "a", id, "Then we watch cost.", "Then we watch it.", "").unwrap();
        assert_eq!(status(&c), "pending");
        keep(&c, &d, id, Some(0)).unwrap();
        assert_eq!(status(&c), "pending", "one change is still waiting");
        put_back(&c, &d, id, Some(0)).unwrap();
        assert_eq!(status(&c), "approved", "the last answer ends the wait");
        replace(&c, &d, "a", id, "50 people", "10 people", "").unwrap();
        keep(&c, &d, id, None).unwrap();
        assert_eq!(status(&c), "approved");
    }

    #[test]
    fn a_merge_carries_the_bots_exact_words_not_a_diff() {
        let (c, d, id) = setup();
        // the Doc has another "2" in it; the Bot changes 200 to 300
        user_save(&c, &d, id, "# Plan\n\nWe invite 200 people on day 2. Then we watch cost.\n", 1, "s").unwrap();
        replace(&c, &d, "a", id, "200 people", "300 people", "").unwrap();
        let r = user_save(&c, &d, id, "# Plan\n\nWe invite 200 people on day 2. Then we watch cost. Extra.\n", 2, "s2").unwrap();
        assert_eq!(r["text"], "# Plan\n\nWe invite 300 people on day 2. Then we watch cost. Extra.\n");
        // saving the same stale text again does not apply it twice or lose it
        let r = user_save(&c, &d, id, "# Plan\n\nWe invite 200 people on day 2. Then we watch cost. Extra!\n", 2, "s2").unwrap();
        assert_eq!(r["text"], "# Plan\n\nWe invite 300 people on day 2. Then we watch cost. Extra!\n");
    }

    #[test]
    fn a_stale_save_is_merged_never_refused() {
        let (c, d, id) = setup();
        // the user started at version 1; the Bot changes a passage meanwhile
        replace(&c, &d, "a", id, "200 people", "50 people", "").unwrap();
        let r = user_save(&c, &d, id, "# My plan\n\nWe invite 200 people. Then we watch cost.\n", 1, "s").unwrap();
        assert_eq!(r["merged"], true);
        assert_eq!(r["skipped"], 0);
        assert_eq!(r["text"], "# My plan\n\nWe invite 50 people. Then we watch cost.\n");
        // when they rewrote the very words, the Bot's change is skipped and said so
        let r = user_save(&c, &d, id, "# Plan\n\nEverybody comes.\n", 1, "s2").unwrap();
        assert_eq!(r["skipped"], 1);
    }

    #[test]
    fn replace_refuses_missing_repeated_and_foreign() {
        let (c, d, id) = setup();
        assert!(replace(&c, &d, "a", id, "nope", "x", "").is_err());
        assert!(replace(&c, &d, "b", id, "200 people", "x", "").is_err());
        let two = user_save(&c, &d, id, "a a", 1, "x").unwrap();
        assert_eq!(two["version"], 2);
        assert!(replace(&c, &d, "a", id, "a", "b", "").is_err());
    }
}
