//! Tests for archiving notes by score. A child of `notes_archive`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    bot: crate::db::Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("archive-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
        None,
    );
    let bot = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    W { app, dir, bot }
}

fn read(w: &W, rel: &str) -> Option<String> {
    std::fs::read_to_string(notes::vault_dir(&w.app).join(rel)).ok()
}

/// Makes a note look as old as `days`: its own `updated` line and its cards' dates.
fn age(w: &W, rel: &str, days: i64) {
    let p = notes::vault_dir(&w.app).join(rel);
    let text = std::fs::read_to_string(&p).unwrap();
    let old = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let fixed: Vec<String> = text.lines().map(|l| if l.starts_with("updated: ") { format!("updated: {old}") } else { l.to_string() }).collect();
    std::fs::write(&p, fixed.join("\n") + "\n").unwrap();
    w.app.db.with(|c| {
        for (id, _) in notes::note_cards(c, rel) {
            let _ = c.execute("UPDATE mem_cards SET created_at = ? WHERE id = ?", params![now() - days * DAY_MS, id]);
        }
    });
}

const OLD: &str = "An old plan nobody has used for a long time, about a workshop that was dropped.";

#[test]
fn the_score_follows_importance_use_and_idle_time() {
    let n = now();
    let (fresh, d0) = note_score(&[(3, 0, None)], n, n);
    assert!(fresh > 2.9 && d0 == 0);
    let (old, d) = note_score(&[(3, 0, None)], n - 200 * DAY_MS, n);
    assert!(old < LOW_SCORE && d == 200, "{old}");
    let (used, _) = note_score(&[(3, 20, Some(n - 5 * DAY_MS))], n - 200 * DAY_MS, n);
    assert!(used > LOW_SCORE, "a note that is still handed to Bots stays: {used}");
    let (none, _) = note_score(&[], n - 100 * DAY_MS, n);
    assert!(none < LOW_SCORE);
}

#[test]
fn only_old_unused_unlinked_unpinned_notes_are_suggested_and_nothing_moves_by_itself() {
    let w = world();
    notes::append(&w.app, &w.bot, "Projects/Old/Workshop", OLD, false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/Old/Linked", "An old plan that another note still points to, so it stays around.", false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/Old/Pinned", "An old plan that the owner pinned on purpose, so it stays around.", false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/Old/Used", "An old plan that a Bot still gets handed again and again by recall.", false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/New/Fresh", "A plan written today that nobody could have used yet at all.", false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/Hub", "The hub note points to [[Projects/Old/Linked]] and nothing else of note here.", false).unwrap();
    let pinned = notes::vault_dir(&w.app).join("Projects/Old/Pinned.md");
    let t = std::fs::read_to_string(&pinned).unwrap().replacen("kind: ", "pinned: true\nkind: ", 1);
    std::fs::write(&pinned, t).unwrap();
    for n in ["Projects/Old/Workshop.md", "Projects/Old/Linked.md", "Projects/Old/Pinned.md", "Projects/Old/Used.md"] {
        age(&w, n, 200);
    }
    w.app.db.with(|c| {
        for (id, _) in notes::note_cards(c, "Projects/Old/Used.md") {
            let _ = c.execute("UPDATE mem_cards SET use_count = 12, last_used_at = ? WHERE id = ?", params![now() - 3 * DAY_MS, id]);
        }
    });
    let list: Vec<String> = suggestions(&w.app).into_iter().map(|s| s.path).collect();
    assert_eq!(list, vec!["Projects/Old/Workshop.md".to_string()], "{list:?}");
    assert!(read(&w, "Projects/Old/Workshop.md").is_some(), "suggesting moves nothing");
}

#[test]
fn archiving_moves_the_note_keeps_its_text_drops_its_cards_and_restore_puts_it_back() {
    let w = world();
    notes::append(&w.app, &w.bot, "Projects/Old/Workshop", OLD, false).unwrap();
    let before = read(&w, "Projects/Old/Workshop.md").unwrap();
    let cards: usize = w.app.db.with(|c| notes::note_cards(c, "Projects/Old/Workshop.md").len());
    assert!(cards >= 1);
    let to = archive_one(&w.app, "Projects/Old/Workshop.md").unwrap();
    assert_eq!(to, "Archive/Projects/Old/Workshop.md");
    assert!(read(&w, "Projects/Old/Workshop.md").is_none());
    let moved = read(&w, &to).unwrap();
    assert!(moved.contains(OLD) && moved.contains("status: archived"), "nothing is deleted");
    assert_eq!(w.app.db.with(|c| notes::note_cards(c, "Projects/Old/Workshop.md").len()), 0, "an archived note is never recalled");
    assert!(archive_one(&w.app, &to).is_err(), "already archived");
    assert!(archive_one(&w.app, "Home.md").is_err());

    // A note appears at the old place: restore refuses and touches nothing.
    std::fs::write(notes::vault_dir(&w.app).join("Projects/Old/Workshop.md"), "A NEW NOTE").unwrap();
    assert!(restore_one(&w.app, &to).is_err());
    assert_eq!(read(&w, "Projects/Old/Workshop.md").unwrap(), "A NEW NOTE");
    assert!(read(&w, &to).is_some());
    std::fs::remove_file(notes::vault_dir(&w.app).join("Projects/Old/Workshop.md")).unwrap();

    let back = restore_one(&w.app, &to).unwrap();
    assert_eq!(back, "Projects/Old/Workshop.md");
    let restored = read(&w, &back).unwrap();
    assert!(restored.contains(OLD) && !restored.contains("archived"));
    assert!(read(&w, &to).is_none());
    assert!(w.app.db.with(|c| notes::note_cards(c, "Projects/Old/Workshop.md").len()) >= 1, "its memories are back");
    assert_eq!(before.lines().filter(|l| l.starts_with("id: ")).count(), restored.lines().filter(|l| l.starts_with("id: ")).count());
}

#[test]
fn a_kept_note_is_not_suggested_again_and_a_dream_note_never_is() {
    let w = world();
    notes::append(&w.app, &w.bot, "Projects/Old/Workshop", OLD, false).unwrap();
    age(&w, "Projects/Old/Workshop.md", 200);
    assert_eq!(suggestions(&w.app).len(), 1);
    w.app.db.with(|c| c.execute("INSERT INTO archive_kept (path, at) VALUES ('Projects/Old/Workshop.md', ?)", [now()]).unwrap());
    assert!(suggestions(&w.app).is_empty());
    let d = notes::vault_dir(&w.app).join("Daily");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("2020-01-01 What I thought about overnight.md"), "---\nkind: digest\nstatus: thinking\nupdated: 2020-01-01T03:00:00+00:00\n---\n# Old dream note with enough words\n").unwrap();
    assert!(suggestions(&w.app).is_empty());
}

#[test]
fn a_restored_note_keeps_what_its_cards_had_earned() {
    let w = world();
    notes::append(&w.app, &w.bot, "Projects/Old/Workshop", OLD, false).unwrap();
    let rel = "Projects/Old/Workshop.md";
    w.app.db.with(|c| {
        for (id, _) in notes::note_cards(c, rel) {
            c.execute("UPDATE mem_cards SET importance = 5, use_count = 7, last_used_at = 1234567 WHERE id = ?", [id]).unwrap();
        }
    });
    let to = archive_one(&w.app, rel).unwrap();
    assert!(!read(&w, &to).unwrap().is_empty());
    let back = restore_one(&w.app, &to).unwrap();
    assert!(!read(&w, &back).unwrap().contains("archived_cards"), "the bookkeeping line does not stay in the note");
    let got: Vec<(i64, i64, Option<i64>)> = w.app.db.with(|c| {
        notes::note_cards(c, rel).into_iter().map(|(id, _)| c.query_row("SELECT importance, use_count, last_used_at FROM mem_cards WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()).collect()
    });
    assert!(!got.is_empty());
    assert!(got.iter().all(|g| *g == (5, 7, Some(1234567))), "{got:?}");
}
