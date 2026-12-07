//! Tests for Free and Pro in the app. A child of `membership`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use axum::http::StatusCode;
use std::path::PathBuf;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    lead: crate::db::Bot,
    mila: crate::db::Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("member-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    lic::ensure_install(&dir.join("data"), now(), false);
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"),
            workspace: dir.clone(),
            user_name: "Tester".into(),
            bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5),
            default_harness: "claude".into(),
        },
        None,
    );
    let lead = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let mila = app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    W { app, dir, lead, mila }
}

/// The trial is over: Free.
fn end_trial(w: &W) {
    lic::update_install(&w.dir.join("data"), now(), |i| i.first_seen = now() - 20 * lic::DAY);
}

fn msg(w: &W, bot: &str) -> Message {
    w.app.db.add_message(bot, "user", "hi", None, false, Some("queued"))
}

#[test]
fn during_the_trial_every_bot_runs() {
    let w = world();
    assert!(is_pro(&w.app));
    assert!(!F.veto_run(&w.app, &msg(&w, &w.mila.id)));
    assert!(!asleep(&w.app, &w.mila.id));
}

#[test]
fn on_free_only_the_awake_bot_runs_and_the_others_wait_with_one_calm_line() {
    let w = world();
    end_trial(&w);
    assert!(!is_pro(&w.app));
    assert_eq!(awake_bot(&w.app), Some(w.lead.id.clone()), "the main Bot by default");
    assert!(!F.veto_run(&w.app, &msg(&w, &w.lead.id)));
    let (a, b) = (msg(&w, &w.mila.id), msg(&w, &w.mila.id));
    assert!(F.veto_run(&w.app, &a) && F.veto_run(&w.app, &b));
    assert_eq!(w.app.db.message(a.id).unwrap().status.as_deref(), Some("paused"), "saved, not deleted");
    let stops: Vec<_> = w.app.db.messages(&w.mila.id, 50).into_iter().filter(|m| m.role == "bot" && m.error).collect();
    assert_eq!(stops.len(), 1, "one line only");
    assert!(stops[0].stopped, "a calm stop, never a failure");
    assert_eq!(w.app.db.messages(&w.mila.id, 50).iter().filter(|m| m.role == "user").count(), 2, "nothing deleted");
}

#[test]
fn the_owner_picks_the_awake_bot_and_a_gone_bot_falls_back_to_the_main_one() {
    let w = world();
    end_trial(&w);
    set_awake(&w.app, &w.mila.id);
    assert!(!asleep(&w.app, &w.mila.id) && asleep(&w.app, &w.lead.id));
    set_awake(&w.app, "no-such-bot");
    assert_eq!(awake_bot(&w.app), Some(w.lead.id.clone()));
}

#[tokio::test]
async fn waiting_messages_start_when_the_team_wakes() {
    let w = world();
    end_trial(&w);
    let m = msg(&w, &w.mila.id);
    assert!(F.veto_run(&w.app, &m));
    release(&w.app);
    assert_eq!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"), "still asleep");
    // A membership: a good pass for this server and key.
    let dir = w.dir.join("data");
    let i = lic::install(&dir);
    lic::save_key(&dir, "K-1234567890").unwrap();
    let p = lic::sign_pass(
        &ed25519_dalek::SigningKey::from_bytes(&lic::TEST_SEED),
        &lic::Pass { key_hash: lic::key_hash("K-1234567890"), install_id: i.install_id, plan: "monthly".into(), issued_at: now(), expires_at: now() + 14 * lic::DAY },
    );
    lic::save_pass(&dir, &p).unwrap();
    assert!(is_pro(&w.app));
    release(&w.app);
    assert_ne!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
    assert_eq!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM license_waiting", [], |r| r.get::<_, i64>(0)).unwrap()), 0);
}

#[tokio::test]
async fn only_the_owner_may_change_anything_and_a_bot_token_may_only_read() {
    let w = world();
    let s = || State(w.app.clone());
    let bot = || Extension(Caller::Bot);
    let user = || Extension(Caller::User);
    let denied = |r: Result<Json<Value>, ApiError>| assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
    denied(key_api(s(), bot(), Json(json!({ "key": "K-1234567890" }))).await);
    denied(remove_key_api(s(), bot()).await);
    denied(awake_api(s(), bot(), Json(json!({ "botId": w.mila.id }))).await);
    denied(move_api(s(), bot()).await);
    denied(invite_api(s(), bot()).await);
    denied(redeem_api(s(), bot(), Json(json!({ "code": "V-ABCDEFGH" }))).await);
    // A Bot reads the plan, and the key and the owner's invite code are never in it.
    lic::save_key(&w.dir.join("data"), "K-SECRET-1234567890").unwrap();
    let v = status_api(s(), bot()).await.0;
    assert_eq!(v["pro"], true);
    assert!(!v.to_string().contains("K-SECRET"), "{v}");
    assert_eq!(v["keyLast4"], "7890");
    // The owner's calls work; a bad key is refused before anything is saved.
    let e = key_api(s(), user(), Json(json!({ "key": "bad key!" }))).await.err().unwrap();
    assert_eq!(e.0, StatusCode::BAD_REQUEST);
    assert!(awake_api(s(), user(), Json(json!({ "botId": w.mila.id }))).await.is_ok());
    assert!(awake_api(s(), user(), Json(json!({ "botId": "nope" }))).await.is_err());
    // Invites are closed with the switch off.
    assert_eq!(invite_api(s(), user()).await.err().unwrap().0, StatusCode::NOT_FOUND);
    assert_eq!(redeem_api(s(), user(), Json(json!({ "code": "V-ABCDEFGH" }))).await.err().unwrap().0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_invite_switch_gives_a_friend_thirty_days_once() {
    let w = world();
    std::fs::create_dir_all(w.dir.join("data/license")).unwrap();
    std::fs::write(w.dir.join("data/license/switches.json"), br#"{"invites": true}"#).unwrap();
    let s = || State(w.app.clone());
    let c1 = invite_api(s(), Extension(Caller::User)).await.unwrap().0["code"].as_str().unwrap().to_string();
    let c2 = invite_api(s(), Extension(Caller::User)).await.unwrap().0["code"].as_str().unwrap().to_string();
    assert_eq!(c1, c2, "one invite link per person");
    assert!(redeem_api(s(), Extension(Caller::User), Json(json!({ "code": c1 }))).await.is_err(), "not your own code");
    assert!(redeem_api(s(), Extension(Caller::User), Json(json!({ "code": "V-ABCDEFGH" }))).await.is_ok());
    assert_eq!(lic::install(&w.dir.join("data")).trial_days, 30);
    assert!(redeem_api(s(), Extension(Caller::User), Json(json!({ "code": "V-ZZZZZZZZ" }))).await.is_err(), "once");
}
