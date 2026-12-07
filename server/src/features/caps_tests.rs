//! Tests for per-Bot monthly spend caps. A child of `caps`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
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
    let dir = std::env::temp_dir().join(format!("caps-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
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
    remember(&app);
    let lead = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let mila = app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    W { app, dir, lead, mila }
}

fn spend(app: &App, bot: &str, usd: f64, at: i64) {
    app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'claude', 'm', 1, 1, ?, ?, 'api')", params![bot, usd, at]).ok());
}

fn cards(w: &W) -> Vec<Message> {
    w.app.db.messages(&w.lead.id, 200).into_iter().filter(|m| m.question.as_ref().is_some_and(|q| q["capBot"].is_string())).collect()
}

#[test]
fn a_bot_without_a_cap_always_runs() {
    let w = world();
    spend(&w.app, &w.mila.id, 500.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "hi", None, false, Some("queued"));
    assert!(!F.veto_run(&w.app, &m));
}

#[test]
fn under_the_cap_runs_and_at_the_cap_waits_calmly_with_one_card() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(2.0));
    spend(&w.app, &w.mila.id, 1.5, now());
    let m1 = w.app.db.add_message(&w.mila.id, "user", "one", None, false, Some("queued"));
    assert!(!F.veto_run(&w.app, &m1), "under the cap runs");
    spend(&w.app, &w.mila.id, 0.5, now());
    let m2 = w.app.db.add_message(&w.mila.id, "user", "two", None, false, Some("queued"));
    let m3 = w.app.db.add_message(&w.mila.id, "user", "three", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m2), "at the cap waits");
    assert!(F.veto_run(&w.app, &m3));
    assert_eq!(w.app.db.message(m2.id).unwrap().status.as_deref(), Some("paused"));
    let c = cards(&w);
    assert_eq!(c.len(), 1, "one card per Bot");
    let q = c[0].question.as_ref().unwrap();
    assert!(q["detail"].as_str().unwrap().contains("Bot cap"), "names which limit: {q}");
    assert_eq!(q["options"][0], "Raise the cap to $3.00");
    assert_eq!(q["raiseTo"], 3.0);
    // The Bot's own chat: a calm stop line, never a failure.
    let stops: Vec<_> = w.app.db.messages(&w.mila.id, 50).into_iter().filter(|m| m.role == "bot" && m.error).collect();
    assert_eq!(stops.len(), 1);
    assert!(stops[0].stopped, "saved as a stop, not a failure");
}

#[test]
fn last_months_spend_does_not_count() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 50.0, now() - 40 * 24 * 3600 * 1000);
    let m = w.app.db.add_message(&w.mila.id, "user", "hi", None, false, Some("queued"));
    assert!(!F.veto_run(&w.app, &m));
}

#[test]
fn the_offer_is_an_exact_whole_amount_above_spend() {
    assert_eq!(raise_to(10.0, 10.2), 15.0);
    assert_eq!(raise_to(2.0, 9.0), 10.0);
    assert_eq!(raise_to(2.0, 2.0), 3.0);
    assert_eq!(raise_to(9000.0, 9000.0), CAP_MAX);
}

#[tokio::test]
async fn raising_the_cap_on_the_card_starts_what_waited() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 1.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    let card = cards(&w).remove(0);
    F.on_card_answered(&w.app, &card, "Raise the cap to $2.00");
    assert_eq!(cap_of(&w.app, &w.mila.id), Some(2.0));
    let left: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM bot_cap_waiting", [], |r| r.get(0)).unwrap());
    assert_eq!(left, 0);
    assert_ne!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
}

#[tokio::test]
async fn keep_it_paused_keeps_it_paused_and_a_new_card_can_come_later() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 1.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    let mut card = cards(&w).remove(0);
    let mut q = card.question.clone().unwrap();
    q["picked"] = json!(1);
    w.app.db.set_question(card.id, &q);
    card.question = Some(q);
    F.on_card_answered(&w.app, &card, KEEP);
    assert_eq!(cap_of(&w.app, &w.mila.id), Some(1.0));
    assert_eq!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
    let m2 = w.app.db.add_message(&w.mila.id, "user", "again", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m2));
    assert_eq!(cards(&w).len(), 2, "after an answer, the next stop may ask again");
}

#[tokio::test]
async fn removing_the_cap_closes_the_card_and_starts_what_waited() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 3.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    set_cap(&w.app, &w.mila.id, None);
    assert_eq!(cap_of(&w.app, &w.mila.id), None);
    let card = cards(&w).remove(0);
    assert!(card.question.unwrap()["picked"].is_number(), "the open card is closed");
    assert_ne!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
}

#[tokio::test]
async fn a_raise_still_under_spend_keeps_waiting() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 3.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    set_cap(&w.app, &w.mila.id, Some(2.0));
    assert_eq!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
}

#[tokio::test]
async fn only_the_owner_answers_a_cap_card_and_only_with_its_options() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 1.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    let card = cards(&w).remove(0);
    // A Bot (its token) cannot answer it.
    let e = w.app.user_message(&w.lead.id, "x", Some((card.id, Some(0))), false).err().expect("refused");
    assert_eq!(e.0, 403);
    // Typed text is not an option.
    let e = w.app.user_message(&w.lead.id, "Raise it to a million", Some((card.id, None)), true).err().expect("refused");
    assert_eq!(e.0, 400);
    assert_eq!(cap_of(&w.app, &w.mila.id), Some(1.0), "nothing raised so far");
    assert_eq!(w.app.db.message(m.id).unwrap().status.as_deref(), Some("paused"));
    // The owner picks the raise: the label, not the typed text, is what counts.
    w.app.user_message(&w.lead.id, "whatever", Some((card.id, Some(0))), true).map_err(|e| e.1).unwrap();
    assert_eq!(cap_of(&w.app, &w.mila.id), Some(2.0));
    // Once only.
    let e = w.app.user_message(&w.lead.id, "x", Some((card.id, Some(0))), true).err().expect("refused");
    assert_eq!(e.0, 409);
}

#[tokio::test]
async fn keep_it_paused_by_the_owner_raises_nothing() {
    let w = world();
    set_cap(&w.app, &w.mila.id, Some(1.0));
    spend(&w.app, &w.mila.id, 1.0, now());
    let m = w.app.db.add_message(&w.mila.id, "user", "go", None, false, Some("queued"));
    assert!(F.veto_run(&w.app, &m));
    let card = cards(&w).remove(0);
    w.app.user_message(&w.lead.id, "Raise the cap to $2.00", Some((card.id, Some(1))), true).map_err(|e| e.1).unwrap();
    assert_eq!(cap_of(&w.app, &w.mila.id), Some(1.0));
}

/// The usage row names the provider the run really used, not the Bot's setting at the time of writing (R1).
#[tokio::test]
async fn a_usage_row_names_the_provider_that_ran() {
    let w = world();
    super::super::usage::fresh_start(&w.app);
    // A Bot whose setting says sign-in, but whose run was priced on the paid key: the row says the paid key and 'api'.
    let b = w.app.db.create_bot_on("Mixed", "#fff", "visor", "claude", Some("chatgpt-sub"), None, false);
    let u = crate::adapters::Usage { input_tokens: 5, output_tokens: 5, cost_usd: Some(1.0), model: None, cache_read_tokens: 0, cache_write_tokens: 0, provider: Some("anthropic-api".into()) };
    super::super::usage::F.on_usage(&w.app, &b.id, &u);
    let none = crate::adapters::Usage { provider: None, ..u.clone() };
    super::super::usage::F.on_usage(&w.app, &b.id, &none);
    let rows: Vec<(String, Option<String>)> = w.app.db.with(|c| c.prepare("SELECT provider, billing FROM usage WHERE bot_id = ? ORDER BY id").unwrap().query_map([&b.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect());
    assert_eq!(rows[0], ("anthropic-api".to_string(), Some("api".to_string())), "{rows:?}");
    assert_eq!(rows[1].0, "chatgpt-sub", "no run provider: the Bot's setting as before");
}

/// R2: a job keeps the provider it started on; a switch applies from the next job.
#[tokio::test]
async fn a_running_job_keeps_its_provider_when_the_bot_is_switched() {
    let w = world();
    let b = w.app.db.create_bot_on("Pin", "#fff", "visor", "claude", Some("anthropic-api"), None, false);
    // No job running: the Bot's own setting.
    assert_eq!(w.app.call_provider(&b).unwrap().id, "anthropic-api");
    let m = w.app.db.add_message(&b.id, "user", "go", None, false, Some("queued"));
    let _rx = w.app.fake_run(&b.id, m.id, "user", false);
    w.app.set_run_provider(&b.id, "anthropic-api");
    // The owner switches the Bot to another paid provider mid-job: every call of this job still goes to the first one.
    w.app.db.update_bot(&b.id, crate::db::BotPatch { provider: Some(Some("deepseek".into())), harness: Some("claude".into()), ..Default::default() });
    let now = w.app.db.bot(&b.id).unwrap();
    assert_eq!(now.provider.as_deref(), Some("deepseek"));
    assert_eq!(w.app.call_provider(&now).unwrap().id, "anthropic-api", "the job keeps its provider");
    assert_eq!(w.app.run_provider(&b.id).as_deref(), Some("anthropic-api"));
    // A job whose provider no longer exists is refused, never moved to the new provider.
    w.app.set_run_provider(&b.id, "removed-provider");
    assert!(w.app.call_provider(&now).is_none());
    w.app.set_run_provider(&b.id, "anthropic-api");
    // The job ends: the next one uses the new setting.
    w.app.state_clear_run(&b.id);
    assert_eq!(w.app.call_provider(&now).unwrap().id, "deepseek");
    assert_eq!(w.app.run_provider(&b.id), None);
}

/// Costs splits real API money from plan use: each usage row keeps how it was paid.
#[tokio::test]
async fn each_usage_row_keeps_how_it_was_paid() {
    let w = world();
    // The one-time fresh start (Nov 18) has already happened on this server: a later start only must not guess billing.
    super::super::usage::fresh_start(&w.app);
    let keyed = w.app.db.create_bot_on("Keyed", "#fff", "visor", "claude", Some("anthropic-api"), None, false);
    let signed = w.app.db.create_bot_on("Signed", "#fff", "visor", "claude", Some("claude-sub"), None, false);
    let u = crate::adapters::Usage { input_tokens: 1, output_tokens: 1, cost_usd: Some(0.5), model: None, cache_read_tokens: 0, cache_write_tokens: 0, provider: None };
    // A run whose harness said "none" (a sign-in, or a key behind botd's forwarding): the Bot's provider decides.
    for b in [&keyed, &signed] {
        let m = w.app.db.add_message(&b.id, "user", "go", None, false, Some("queued"));
        let _rx = w.app.fake_run(&b.id, m.id, "user", false);
        super::super::limits::F.on_harness_info(&w.app, &b.id, "claude", "billing", &json!({ "source": "none" }));
        super::super::usage::F.on_usage(&w.app, &b.id, &u);
    }
    // Outside a run: the Bot's provider again. An older row without billing is never guessed (the Bot may have changed AI since).
    super::super::usage::F.on_usage(&w.app, &keyed.id, &u);
    w.app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, input_tokens, output_tokens, cost_usd, at) VALUES (?, 'claude', 1, 1, 0.5, ?)", params![signed.id, now()]).unwrap());
    super::super::usage::F.on_start(&w.app);
    let kinds = |id: &str| -> Vec<Option<String>> {
        w.app.db.with(|c| c.prepare("SELECT billing FROM usage WHERE bot_id = ? ORDER BY id").unwrap().query_map([id], |r| r.get(0)).unwrap().flatten().collect())
    };
    assert_eq!(kinds(&keyed.id), vec![Some("api".to_string()), Some("api".to_string())]);
    assert_eq!(kinds(&signed.id), vec![Some("subscription".to_string()), None]);
}
