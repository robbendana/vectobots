//! Integration & security tests for two-way signed workflow bridges (`workflow_bridge.rs`).

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn test_world() -> (Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("bridge-test-{}-{}", std::process::id(), crate::short_id()));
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
async fn bot_caller_rbac_prevents_management_and_cross_bot_trigger() {
    let (app, dir) = test_world();
    let lead = app.db.create_bot_on("Lead", "#3b82f6", "visor", "claude", None, None, true);
    let other = app.db.create_bot_on("Other", "#10b981", "visor", "claude", None, None, false);
    assert!(list_bridges(State(app.clone()), Extension(Caller::Bot), Query(HashMap::new())).await.is_err());
    assert!(create_bridge(State(app.clone()), Extension(Caller::Bot), Json(json!({ "name": "n8n", "platform": "n8n", "bot_id": lead.id }))).await.is_err());
    let (_, Json(created)) = create_bridge(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "name": "n8n", "platform": "n8n", "bot_id": lead.id })),
    ).await.unwrap();
    let bid = created["id"].as_str().unwrap().to_string();
    assert!(delete_bridge(State(app.clone()), Extension(Caller::Bot), Path(bid.clone())).await.is_err());
    assert!(trigger_outbound(State(app.clone()), Extension(Caller::Bot), Path(bid.clone()), Json(json!({ "from": other.id, "url": "https://example.com" }))).await.is_err());
    let mut q = HashMap::new();
    q.insert("bot_id".into(), lead.id.clone());
    let Json(own_list) = list_bridges(State(app.clone()), Extension(Caller::Bot), Query(q)).await.unwrap();
    assert_eq!(own_list["bridges"].as_array().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn callback_ssrf_blocks_metadata_private_userinfo_local_and_non_https() {
    assert!(validate_callback_url("http://169.254.169.254/latest/meta-data", "").is_err());
    assert!(validate_callback_url("https://10.0.0.5/hook", "").is_err());
    assert!(validate_callback_url("https://192.168.1.10/hook", "").is_err());
    assert!(validate_callback_url("https://0.1.2.3/hook", "").is_err());
    assert!(validate_callback_url("https://user:pass@example.com/hook", "").is_err());
    assert!(validate_callback_url("https://printer.local/hook", "").is_err());
    assert!(validate_callback_url("file:///etc/passwd", "").is_err());
    assert!(validate_callback_url("https://evil.example.com/hook", "hooks.make.com").is_err());
    assert!(validate_callback_url("https://us1.make.com/hook", "https://make.com/extra").is_ok());
}

async fn poll_run_status(app: &Arc<App>, expected: &str) {
    let mut st = String::new();
    for _ in 0..50 {
        let Json(r) = list_runs(State(app.clone()), Extension(Caller::User), Query(HashMap::new())).await.unwrap();
        st = r["runs"][0]["status"].as_str().unwrap_or("").to_string();
        if st == expected { return; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(st, expected);
}

#[tokio::test]
async fn hmac_replay_paused_no_oracle_and_approve_deny_callbacks() {
    let (app, dir) = test_world();
    let bot = app.db.create_bot_on("Ops", "#3b82f6", "visor", "claude", None, None, true);
    let (_, Json(created)) = create_bridge(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "name": "Invoice Flow", "platform": "n8n", "bot_id": bot.id, "require_approval": true })),
    ).await.unwrap();
    let bid = created["id"].as_str().unwrap().to_string();
    let secret = created["secret"].as_str().unwrap().to_string();
    let Json(listed) = list_bridges(State(app.clone()), Extension(Caller::User), Query(HashMap::new())).await.unwrap();
    assert!(!listed.to_string().contains(&secret));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recv_two = tokio::spawn(async move {
        let mut out = Vec::new();
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            out.push(String::from_utf8_lossy(&buf[..n]).to_string());
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
        }
        out
    });

    let ts = chrono::Utc::now().timestamp();
    let mk_payload = |ext: &str| serde_json::to_vec(&json!({
        "external_run_id": ext, "title": "Approve n8n step", "summary": "Send summary",
        "callback_url": format!("http://127.0.0.1:{}/resume", addr.port()), "risky": true,
    })).unwrap();

    // Paused bridge + bad signature must still return 401 (no pause-state oracle).
    update_bridge(State(app.clone()), Extension(Caller::User), Path(bid.clone()), Json(json!({ "enabled": false }))).await.unwrap();
    let mut bad_h = HeaderMap::new();
    bad_h.insert("x-superbot-timestamp", i64::MIN.to_string().parse().unwrap());
    bad_h.insert("x-superbot-nonce", "nonce_valid_0001".parse().unwrap());
    bad_h.insert("x-superbot-signature", ("sha256=".to_string() + &"0".repeat(64)).parse().unwrap());
    let (st_bad, _) = inbound_hook(State(app.clone()), Path(bid.clone()), bad_h, Bytes::from(mk_payload("e1"))).await;
    assert_eq!(st_bad, StatusCode::UNAUTHORIZED);
    update_bridge(State(app.clone()), Extension(Caller::User), Path(bid.clone()), Json(json!({ "enabled": true }))).await.unwrap();

    // Approve run -> completed + signed approved callback.
    let p1 = mk_payload("exec-1");
    let mut h1 = HeaderMap::new();
    h1.insert("x-superbot-timestamp", ts.to_string().parse().unwrap());
    h1.insert("x-superbot-nonce", "nonce_approve_01".parse().unwrap());
    h1.insert("x-superbot-signature", sign_payload(&secret, ts, Some("nonce_approve_01"), &p1).parse().unwrap());
    let (st1, Json(a1)) = inbound_hook(State(app.clone()), Path(bid.clone()), h1.clone(), Bytes::from(p1.clone())).await;
    assert_eq!(st1, StatusCode::ACCEPTED);
    assert_eq!(inbound_hook(State(app.clone()), Path(bid.clone()), h1, Bytes::from(p1)).await.0, StatusCode::UNAUTHORIZED);
    let m1 = a1["waiting_message_id"].as_i64().unwrap();
    assert_eq!(app.db.message(m1).unwrap().question.unwrap()["detached"], json!(true));
    app.user_message(&bot.id, "Approve", Some((m1, Some(0))), true).unwrap();
    poll_run_status(&app, "completed").await;

    // Deny run -> denied + signed halted callback.
    let p2 = mk_payload("exec-2");
    let mut h2 = HeaderMap::new();
    h2.insert("x-superbot-timestamp", ts.to_string().parse().unwrap());
    h2.insert("x-superbot-nonce", "nonce_deny_00002".parse().unwrap());
    h2.insert("x-superbot-signature", sign_payload(&secret, ts, Some("nonce_deny_00002"), &p2).parse().unwrap());
    let (st2, Json(a2)) = inbound_hook(State(app.clone()), Path(bid.clone()), h2, Bytes::from(p2)).await;
    assert_eq!(st2, StatusCode::ACCEPTED);
    app.user_message(&bot.id, "Deny", Some((a2["waiting_message_id"].as_i64().unwrap(), Some(1))), true).unwrap();
    poll_run_status(&app, "denied").await;

    let reqs = tokio::time::timeout(Duration::from_secs(5), recv_two).await.unwrap().unwrap();
    assert!(reqs[0].contains("\"decision\":\"approved\"") && reqs[0].contains("\"status\":\"resumed\""));
    assert!(reqs[1].contains("\"decision\":\"denied\"") && reqs[1].contains("\"status\":\"halted\""));

    // Deleting the bridge cleans up its workflow_runs cleanly.
    delete_bridge(State(app.clone()), Extension(Caller::User), Path(bid)).await.unwrap();
    let Json(left) = list_runs(State(app.clone()), Extension(Caller::User), Query(HashMap::new())).await.unwrap();
    assert!(left["runs"].as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn public_routes_merge_without_conflict() {
    let _ = crate::features::public_routes();
}
