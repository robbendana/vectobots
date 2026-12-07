//! Tests for Undo on dreams. A child of `dream_undo`. The model is a tiny fake HTTP server (as in dream_tests.rs).

use super::*;
use crate::db::Db;
use crate::features::dream;
use crate::runner::Config;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The fake endpoint is chosen through one environment variable (the same one dream_tests uses), so every test that sets it takes turns.
use crate::features::dream::TURN;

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
    let dir = std::env::temp_dir().join(format!("undo-test-{}-{}", std::process::id(), crate::short_id()));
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

async fn fake(answer: String) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = l.accept().await else { break };
            let answer = answer.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 200_000];
                let mut n = 0;
                loop {
                    let k = sock.read(&mut buf[n..]).await.unwrap_or(0);
                    if k == 0 {
                        break;
                    }
                    n += k;
                    let t = String::from_utf8_lossy(&buf[..n]).to_string();
                    if let Some(i) = t.find("\r\n\r\n") {
                        let len = t[..i].to_lowercase().split("content-length:").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                        if n >= i + 4 + len {
                            break;
                        }
                    }
                }
                let body = json!({ "content": [{ "type": "text", "text": answer }], "usage": { "input_tokens": 1000, "output_tokens": 400 } }).to_string();
                let _ = sock.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            });
        }
    });
    addr
}

fn answer(word: &str) -> String {
    format!("## Connections\nThe pricing idea in [[Projects/Launch/Pricing]] and the date in [[Projects/Launch/Plan]] belong together, says the {word} dream.\n\n## Suggested next moves\n1. Decide the founding price this week.")
}

fn feed_count(w: &W) -> i64 {
    w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM feed_items WHERE kind = 'dream'", [], |r| r.get(0)).unwrap())
}

fn dream_path(w: &W) -> PathBuf {
    notes::vault_dir(&w.app).join(format!("Daily/{} What I thought about overnight.md", notes::today(&w.app)))
}

async fn dream_with(w: &W, word: &str) {
    let url = fake(answer(word)).await;
    unsafe { std::env::set_var("MB_DREAM_URL", &url) };
    dream::run(&w.app).await;
    unsafe { std::env::remove_var("MB_DREAM_URL") };
}

fn last_id(w: &W) -> i64 {
    w.app.db.with(|c| c.query_row("SELECT id FROM dream_runs ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap())
}

fn seed(w: &W) {
    notes::append(&w.app, &w.bot, "Projects/Launch/Pricing", "The founding price is ninety nine dollars a year for the first fifty buyers, decided on Friday.", false).unwrap();
    notes::append(&w.app, &w.bot, "Projects/Launch/Plan", "The launch is planned for March, after the build in public starts on Monday.", false).unwrap();
}

#[tokio::test]
async fn dreaming_is_off_by_default_and_undo_has_nothing_to_do_before_any_dream() {
    let w = world();
    assert!(!dream::is_on(&w.app));
    assert!(latest(&w.app).is_none());
    assert!(undo(&w.app, 1).is_err());
}

#[tokio::test]
async fn undoing_a_first_dream_moves_its_note_to_the_archive_and_clears_the_today_item() {
    let _turn = TURN.lock().await;
    let w = world();
    seed(&w);
    dream_with(&w, "first").await;
    let id = last_id(&w);
    assert!(dream_path(&w).exists());
    assert_eq!(feed_count(&w), 1);
    assert_eq!(latest(&w.app).unwrap()["dreamId"], id);
    let rel = format!("Daily/{} What I thought about overnight.md", notes::today(&w.app));
    let kinds: Vec<String> = w.app.db.with(|c| c.prepare("SELECT kind FROM dream_changes WHERE dream_id = ? ORDER BY id").unwrap().query_map([id], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect());
    assert_eq!(kinds, vec!["note", "feed"], "every change is written down");

    let msg = undo(&w.app, id).unwrap();
    assert!(msg.contains("Archive"), "{msg}");
    assert!(!dream_path(&w).exists());
    let kept = std::fs::read_to_string(notes::vault_dir(&w.app).join(format!("Archive/{rel}"))).unwrap();
    assert!(kept.contains("first dream"), "nothing is deleted, the note can be restored");
    assert_eq!(feed_count(&w), 0);
    assert!(latest(&w.app).is_none());
    assert!(undo(&w.app, id).is_err(), "a second undo has nothing left");
    assert!(!dream::is_on(&w.app), "undo never turns dreaming on");
}

#[tokio::test]
async fn undoing_a_second_dream_the_same_night_puts_the_first_text_and_card_back() {
    let _turn = TURN.lock().await;
    let w = world();
    seed(&w);
    dream_with(&w, "first").await;
    let first = std::fs::read_to_string(dream_path(&w)).unwrap();
    dream_with(&w, "second").await;
    let id2 = last_id(&w);
    let second = std::fs::read_to_string(dream_path(&w)).unwrap();
    assert!(second.contains("second dream") && !second.contains("first dream"));
    undo(&w.app, id2).unwrap();
    assert_eq!(std::fs::read_to_string(dream_path(&w)).unwrap(), first, "the previous text is back, exactly");
    assert_eq!(feed_count(&w), 1, "the earlier Today item is back");
    let item: String = w.app.db.with(|c| c.query_row("SELECT body FROM feed_items WHERE kind = 'dream'", [], |r| r.get(0)).unwrap());
    assert!(item.contains("\"dream\":1") || item.contains("\"dream\": 1"), "{item}");
}

#[tokio::test]
async fn undo_refuses_when_the_note_changed_afterwards_and_touches_nothing() {
    let _turn = TURN.lock().await;
    let w = world();
    seed(&w);
    dream_with(&w, "first").await;
    let id = last_id(&w);
    std::fs::write(dream_path(&w), "I edited this note by hand after the dream wrote it.").unwrap();
    let e = undo(&w.app, id).unwrap_err();
    assert!(e.contains("changed after the dream"), "{e}");
    assert_eq!(std::fs::read_to_string(dream_path(&w)).unwrap(), "I edited this note by hand after the dream wrote it.");
    assert_eq!(feed_count(&w), 1, "nothing was touched");
}

#[tokio::test]
async fn a_change_to_a_memory_card_is_recorded_and_undone_the_same_way() {
    let w = world();
    seed(&w);
    let (id, text): (i64, String) = w.app.db.with(|c| c.query_row("SELECT id, text FROM mem_cards ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
    let edited = format!("{text} (edited by a dream)");
    w.app.db.with(|c| c.execute("UPDATE mem_cards SET text = ? WHERE id = ?", params![edited, id]).unwrap());
    record_card(&w.app, 77, id, &text, &edited);
    w.app.db.with(|c| c.execute("INSERT INTO dream_runs (id, day, started_at, outcome) VALUES (77, '2026-11-22', ?, 'done')", [now()]).unwrap());
    undo(&w.app, 77).unwrap();
    let now_text: String = w.app.db.with(|c| c.query_row("SELECT text FROM mem_cards WHERE id = ?", [id], |r| r.get(0)).unwrap());
    assert_eq!(now_text, text);
}

#[tokio::test]
async fn undo_closes_after_thirty_days() {
    let w = world();
    record(&w.app, 5, "feed", "dream", None, None);
    w.app.db.with(|c| c.execute("UPDATE dream_changes SET at = ?", [now() - 31 * DAY_MS]).unwrap());
    assert!(undo(&w.app, 5).is_err());
    assert!(latest(&w.app).is_none());
}

#[tokio::test]
async fn only_the_latest_dream_can_be_undone() {
    let _turn = TURN.lock().await;
    let w = world();
    seed(&w);
    dream_with(&w, "first").await;
    let id1 = last_id(&w);
    dream_with(&w, "second").await;
    let id2 = last_id(&w);
    let route = |id: i64| undo_route(State(w.app.clone()), Extension(Caller::User), Json(json!({ "id": id })));
    let refused = route(id1).await.err().expect("an older dream is refused");
    assert!(refused.1.contains("latest"), "{}", refused.1);
    assert_eq!(feed_count(&w), 1, "the newest Today item is still there");
    assert!(route(id2).await.is_ok());
}

#[tokio::test]
async fn the_undo_record_holds_the_exact_text_the_dream_wrote() {
    let _turn = TURN.lock().await;
    let w = world();
    seed(&w);
    dream_with(&w, "first").await;
    let after: Option<String> = w.app.db.with(|c| c.query_row("SELECT after FROM dream_changes WHERE kind = 'note'", [], |r| r.get(0)).unwrap());
    assert_eq!(after.as_deref(), Some(std::fs::read_to_string(dream_path(&w)).unwrap().as_str()));
}
