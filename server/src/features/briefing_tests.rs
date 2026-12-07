//! Tests for R7.2 Scheduled Morning Executive Briefing (`briefing.rs`).

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::time::Duration;

fn test_world() -> (Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("briefing-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(),
            bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5), default_harness: "claude".into(),
        },
        None,
    );
    (app, dir)
}

#[tokio::test]
async fn briefing_assembles_pending_cards_synthesizes_chunks_and_blocks_verbal_approval() {
    let (app, dir) = test_world();
    let bot = app.db.create_bot_on("Chief", "#3b82f6", "visor", "claude", None, None, true);
    let q = json!({ "approval": true, "title": "Approve Q4 budget memo", "options": ["Approve", "Deny"] });
    let m = app.db.add_bot_message(&bot.id, "Ready", Some(&q), false, None, None);
    crate::features::card_posted(&app, &m);
    let _ = app.db.add_routine(&bot.id, "Inbox sweep", "0 8 * * *", "Draft inbox replies.");

    let bad_hhmm = put_settings(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "enabled": true, "timeHhmm": "+8:00" })),
    ).await;
    assert!(bad_hhmm.is_err());

    let Json(saved) = put_settings(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "enabled": true, "timeHhmm": "00:00", "timezone": "UTC", "botId": bot.id })),
    ).await.unwrap();
    assert_eq!(saved["settings"]["enabled"], true);

    let scheduled = maybe_run_scheduled(&app).expect("00:00 schedule triggers once today");
    assert!(scheduled.script.contains("Approve Q4 budget memo"));
    assert!(maybe_run_scheduled(&app).is_none(), "same day must not fire twice");
    // Briefing activity must never self-pollute future briefings.
    let second = generate_and_store(&app, Some(&bot.id)).unwrap();
    assert!(!second.script.contains("Morning executive briefing prepared."));

    let Json(seg0) = briefing_audio(State(app.clone()), Extension(Caller::User), Path(scheduled.id.clone()), Query(AudioQuery { segment: Some(0) })).await.unwrap();
    assert_eq!(seg0["chunks"].as_array().unwrap().len(), 1);
    assert_eq!(seg0["total"], 5);

    let Json(audio) = briefing_audio(State(app.clone()), Extension(Caller::User), Path(scheduled.id.clone()), Query(AudioQuery { segment: None })).await.unwrap();
    assert_eq!(audio["sampleRate"], 24000);
    assert_eq!(audio["chunks"].as_array().unwrap().len(), 5);

    settings::set(&app, "ui_lang", "es");
    let es_rec = latest_or_generate(&app, Some(&bot.id)).unwrap();
    assert!(es_rec.script.contains("Buenos días"));

    let cal_segs = build_segments_with(&app, &["Board review 10:00".into()], &["Urgent: wire confirmation".into()]);
    assert!(cal_segs.iter().any(|s| s.text.contains("Board review 10:00")));
    assert!(cal_segs.iter().any(|s| s.text.contains("Urgent: wire confirmation")));

    assert!(dispatch_followup(State(app.clone()), Extension(Caller::User), Json(json!({ "botId": bot.id, "text": "approve the card" }))).await.is_err());
    assert!(dispatch_followup(State(app.clone()), Extension(Caller::User), Json(json!({ "botId": bot.id, "text": "Por favor aprueba la acción" }))).await.is_err());
    let Json(ok) = dispatch_followup(State(app.clone()), Extension(Caller::User), Json(json!({ "botId": bot.id, "text": "Summarize pending emails" }))).await.unwrap();
    assert_eq!(ok["ok"], true);
    let _ = std::fs::remove_dir_all(dir);
}
