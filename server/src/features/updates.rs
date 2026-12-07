//! The Install button (the app's side). The app can only ASK: it shows what the helper (`botupdate`) found and drops a small
//! request file into the helper's inbox when the user taps. The helper checks everything again and does the install.
//! Only the user can ask (a Bot's token is refused). See docs/updates.md.

use super::{user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::update;
use axum::extract::State;
use axum::routing;
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

pub struct F;

impl Feature for F {
    fn name(&self) -> &'static str {
        "updates"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/update", routing::get(show))
            .merge(
                Router::new()
                    .route("/update/check", routing::post(check))
                    .route("/update/install", routing::post(install))
                    .route("/update/undo", routing::post(undo))
                    .layer(axum::middleware::from_fn(same_site_only)),
            )
    }
    /// Tells the open app whenever the helper changes its status file, so the steps move on screen.
    fn on_start(&self, app: &Arc<App>) {
        let app = app.clone();
        tokio::spawn(async move {
            let path = update::status_path(&update::dir_from_env());
            let mut last = None;
            loop {
                let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                if stamp != last {
                    if last.is_some() {
                        app.send(json!({ "type": "update" }));
                    }
                    last = stamp;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
}

/// What the app shows, from the helper's status file. `enabled` is false until the helper is set up on this server.
fn view(app: &App) -> Value {
    let dir = update::dir_from_env();
    let status = update::read_status(&dir);
    let enabled = status.is_some();
    let st = status.unwrap_or_else(update::Status::idle);
    // The running app knows its own version best. The helper's word is the fallback for a build made before this feature.
    let current = update::built_commit().map(str::to_string).or(st.current.clone());
    // Say "up to date" only when the approved version is the one running.
    let available = st.available.clone().filter(|a| Some(&a.commit) != current.as_ref());
    json!({
        "enabled": enabled,
        "state": st.state,
        "checkedAt": st.checked_at,
        "current": current.as_ref().map(|c| json!({ "commit": c, "short": update::short(c) })),
        "available": available.map(|a| json!({
            "commit": a.commit, "short": update::short(&a.commit), "title": a.title, "notes": a.notes, "notIncluded": a.not_included,
            "blocked": update::is_blocked(&a.commit),
            // What was reviewed (the commit the owner tapped Merge on), when it differs from what installs.
            "signed": a.signed.as_ref().map(|c| json!({ "commit": c, "short": update::short(c) })),
        })),
        "target": st.target.as_ref().map(|c| json!({ "commit": c, "short": update::short(c) })),
        "steps": st.steps,
        "message": st.message,
        "startedAt": st.started_at,
        "finishedAt": st.finished_at,
        "previous": st.previous.as_ref().map(|c| json!({ "commit": c, "short": update::short(c), "at": st.previous_at })),
        // How it ended, as a short id the page turns into a sentence; `message` is the English fallback.
        "code": st.code,
        // Seconds the last build took and the app was off, so the page tells the true time.
        "lastBuildSecs": st.last_build_secs,
        "lastOffSecs": st.last_off_secs,
        "usedToday": st.used_today,
        "canUndo": st.previous.is_some() && st.state != "installing",
        // How many Bots are working right now. An install restarts the app; the screen says so before the tap.
        "busyBots": app.running_count(),
    })
}

async fn show(State(app): State<AppState>) -> Json<Value> {
    Json(view(&app))
}

/// Drops the request for the helper. One at a time: a new one waits while an install runs.
fn ask(app: &App, r: &update::Request) -> Result<(), crate::ApiError> {
    let dir = update::dir_from_env();
    let st = update::read_status(&dir).ok_or_else(|| conflict("Updates from this app are not set up on this server yet."))?;
    if st.state == "installing" || st.state == "checking" {
        return Err(conflict("The app is busy updating. Wait until it is done."));
    }
    let inbox = update::inbox_dir(&dir);
    if !inbox.is_dir() {
        return Err(conflict("Updates from this app are not set up on this server yet."));
    }
    update::write_atomic(&update::request_path(&dir), update::request_json(r).as_bytes(), 0o640)
        .map_err(|_| conflict("The app could not pass the request on. Try again."))?;
    app.send(json!({ "type": "update" }));
    Ok(())
}

/// A tap must come from this app's own page. A request another site sent (the browser says so in `Sec-Fetch-Site`) is refused.
async fn same_site_only(req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use axum::response::IntoResponse;
    let site = req.headers().get("sec-fetch-site").and_then(|v| v.to_str().ok()).unwrap_or("same-origin");
    if !matches!(site, "same-origin" | "none") {
        return crate::ApiError(axum::http::StatusCode::FORBIDDEN, "This can only be asked from the app itself".into()).into_response();
    }
    next.run(req).await
}

fn conflict(msg: &str) -> crate::ApiError {
    crate::ApiError(axum::http::StatusCode::CONFLICT, msg.into())
}

/// `POST /api/update/check`: look at GitHub now.
async fn check(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<(axum::http::StatusCode, Json<Value>), crate::ApiError> {
    user_only(caller)?;
    ask(&app, &update::Request::Check)?;
    Ok((axum::http::StatusCode::ACCEPTED, Json(view(&app))))
}

/// `POST /api/update/install` with `{ "commit": "<full id>" }`: the tap. The id must be the version the app is showing.
async fn install(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<(axum::http::StatusCode, Json<Value>), crate::ApiError> {
    user_only(caller)?;
    let commit = v["commit"].as_str().unwrap_or_default().to_ascii_lowercase();
    if !update::valid_commit(&commit) {
        return Err(crate::bad("Say which version to install"));
    }
    if update::is_blocked(&commit) {
        return Err(crate::bad("That version is on the never-install list"));
    }
    let shown = update::read_status(&update::dir_from_env()).and_then(|s| s.available).map(|a| a.commit);
    if shown.as_deref() != Some(commit.as_str()) {
        return Err(conflict("A different version is ready now. Look at it again before you install."));
    }
    if update::built_commit() == Some(commit.as_str()) {
        return Err(conflict("That version is already running."));
    }
    ask(&app, &update::Request::Install(commit))?;
    Ok((axum::http::StatusCode::ACCEPTED, Json(view(&app))))
}

/// `POST /api/update/undo`: put back the version from before the last install.
async fn undo(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<(axum::http::StatusCode, Json<Value>), crate::ApiError> {
    user_only(caller)?;
    let has = update::read_status(&update::dir_from_env()).is_some_and(|s| s.previous.is_some());
    if !has {
        return Err(conflict("There is no earlier version to go back to."));
    }
    ask(&app, &update::Request::Undo)?;
    Ok((axum::http::StatusCode::ACCEPTED, Json(view(&app))))
}

#[cfg(test)]
#[allow(clippy::await_holding_lock)] // the lock only keeps these tests from sharing UPDATE_DIR
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;

    const GOOD: &str = "feeba6753f6a69181cf6b2c8f18e664197341225";

    struct W {
        app: Arc<App>,
        dir: std::path::PathBuf,
    }
    impl Drop for W {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    // UPDATE_DIR is process-wide, so these tests run one at a time.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn world(setup: bool) -> (W, std::sync::MutexGuard<'static, ()>) {
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("updates-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into(),
            },
            None,
        );
        let up = dir.join("update");
        if setup {
            std::fs::create_dir_all(up.join("inbox")).unwrap();
            let mut s = update::Status::idle();
            s.current = Some("1".repeat(40));
            s.available = Some(update::Available { commit: GOOD.into(), title: "Tidy pass".into(), notes: vec!["Tidier screens".into()], not_included: vec!["Voice".into()], ..Default::default() });
            update::write_status(&up, &s).unwrap();
        }
        unsafe { std::env::set_var("UPDATE_DIR", &up) };
        (W { app, dir }, guard)
    }

    fn inbox_file(w: &W) -> Option<Value> {
        std::fs::read(update::request_path(&w.dir.join("update"))).ok().and_then(|b| serde_json::from_slice(&b).ok())
    }

    async fn status_of(r: Result<(axum::http::StatusCode, Json<Value>), crate::ApiError>) -> u16 {
        match r {
            Ok((c, _)) => c.as_u16(),
            Err(e) => e.0.as_u16(),
        }
    }

    #[tokio::test]
    async fn before_the_helper_is_set_up_the_app_says_so_and_asks_for_nothing() {
        let (w, _g) = world(false);
        let v = view(&w.app);
        assert_eq!(v["enabled"], false);
        assert_eq!(status_of(check(State(w.app.clone()), Extension(Caller::User)).await).await, 409);
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": GOOD }))).await).await, 409);
    }

    #[tokio::test]
    async fn the_ready_version_shows_and_a_tap_drops_one_request_for_exactly_that_version() {
        let (w, _g) = world(true);
        let v = view(&w.app);
        assert_eq!(v["enabled"], true);
        assert_eq!(v["available"]["short"], "feeba67");
        assert_eq!(v["available"]["notes"][0], "Tidier screens");
        assert_eq!(v["available"]["notIncluded"][0], "Voice");
        assert_eq!(v["canUndo"], false);
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": GOOD }))).await).await, 202);
        let f = inbox_file(&w).expect("a request is waiting");
        assert_eq!(f["action"], "install");
        assert_eq!(f["commit"], GOOD);
    }

    #[tokio::test]
    async fn a_bot_cannot_ask_for_anything() {
        let (w, _g) = world(true);
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "commit": GOOD }))).await).await, 403);
        assert_eq!(status_of(check(State(w.app.clone()), Extension(Caller::Bot)).await).await, 403);
        assert_eq!(status_of(undo(State(w.app.clone()), Extension(Caller::Bot)).await).await, 403);
        assert!(inbox_file(&w).is_none());
    }

    #[tokio::test]
    async fn a_version_that_is_not_the_one_shown_or_is_on_the_never_list_is_refused() {
        let (w, _g) = world(true);
        let other = "2".repeat(40);
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": other }))).await).await, 409);
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": "main" }))).await).await, 400);
        let blocked = format!("4904148{}", "0".repeat(33));
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": blocked }))).await).await, 400);
        assert!(inbox_file(&w).is_none());
    }

    #[tokio::test]
    async fn nothing_new_is_asked_while_an_install_runs() {
        let (w, _g) = world(true);
        let up = w.dir.join("update");
        let mut s = update::read_status(&up).unwrap();
        s.state = "installing".into();
        update::write_status(&up, &s).unwrap();
        assert_eq!(status_of(install(State(w.app.clone()), Extension(Caller::User), Json(json!({ "commit": GOOD }))).await).await, 409);
        assert_eq!(status_of(undo(State(w.app.clone()), Extension(Caller::User)).await).await, 409);
        assert!(inbox_file(&w).is_none());
    }

    #[tokio::test]
    async fn undo_is_only_offered_when_there_is_an_earlier_version() {
        let (w, _g) = world(true);
        assert_eq!(status_of(undo(State(w.app.clone()), Extension(Caller::User)).await).await, 409);
        let up = w.dir.join("update");
        let mut s = update::read_status(&up).unwrap();
        s.previous = Some("3".repeat(40));
        update::write_status(&up, &s).unwrap();
        assert_eq!(view(&w.app)["canUndo"], true);
        assert_eq!(status_of(undo(State(w.app.clone()), Extension(Caller::User)).await).await, 202);
        assert_eq!(inbox_file(&w).unwrap()["action"], "undo");
    }

    #[tokio::test]
    async fn the_version_that_already_runs_is_not_shown_as_an_update() {
        let (w, _g) = world(true);
        let up = w.dir.join("update");
        let mut s = update::read_status(&up).unwrap();
        s.current = Some(GOOD.into());
        update::write_status(&up, &s).unwrap();
        // The test binary has no built-in version, so the helper's word is used.
        assert!(view(&w.app)["available"].is_null());
    }
}
