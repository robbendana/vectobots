//! Tests for code_templates.rs: the starter files, who may start a project from one, and the host setup files.

use super::super::code_hood::tests::*;
use super::*;
use axum::extract::State;

fn git_out(dir: &std::path::Path, args: &[&str]) -> String {
    let o = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}
async fn start_as(w: &W, c: Extension<Caller>, tid: &str, body: Value) -> Result<Json<Value>, ApiError> {
    start(State(w.app.clone()), c, UrlPath(tid.to_string()), Json(body)).await
}
async fn prepare_as(w: &W, c: Extension<Caller>, id: &str, host: &str) -> Result<Json<Value>, ApiError> {
    prepare(State(w.app.clone()), c, UrlPath((id.to_string(), host.to_string())), Json(json!({}))).await
}
async fn decisions(w: &W, id: &str) -> Vec<Value> {
    code::decisions_get(State(w.app.clone()), user(), pid(id), q(&[])).await.unwrap().0["decisions"].as_array().unwrap().clone()
}
fn project_count(w: &W) -> usize {
    code::project_exists(&w.app, "none");
    let c = rusqlite::Connection::open(w.app.cfg.data_dir.join("vectocode.sqlite")).unwrap();
    c.query_row("SELECT count(*) FROM vc_projects", [], |r| r.get::<_, i64>(0)).unwrap() as usize
}

#[test]
fn every_starter_is_five_plain_files_with_no_outside_calls() {
    assert_eq!(TEMPLATES.iter().map(|t| t.id).collect::<Vec<_>>(), ["crm", "tracker", "books", "kpi"]);
    for t in &TEMPLATES {
        let files = files_of(t);
        assert_eq!(files.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["index.html", "styles.css", "core.js", "app.js", "README.md"], "{}", t.id);
        for (p, text) in &files {
            assert!(!text.contains('\0') && text.len() < 100_000, "{} {p}", t.id);
            if !p.ends_with(".md") {
                for bad in ["http://", "https://", "fetch(", "XMLHttpRequest", "WebSocket", "eval(", "new Function", "document.write", "999px", "border-radius: 50%", "<link rel=\"stylesheet\" href=\"//"] {
                    assert!(!text.contains(bad), "{} {p} has {bad}", t.id);
                }
            }
        }
        let by = |n: &str| files.iter().find(|(p, _)| p == n).unwrap().1.clone();
        assert!(by("index.html").contains("<script src=\"core.js\">") && by("index.html").contains("styles.css"), "{}", t.id);
        // Marked sample data, and Spanish inside the file.
        assert!(by("app.js").contains("sample: true") && by("app.js").contains("setDict") && by("app.js").contains("Guardar"), "{}", t.id);
        // Everything typed is escaped on the way into the page.
        assert!(by("app.js").contains("esc("), "{}", t.id);
        // Honest about what this is.
        let read = by("README.md");
        assert!(read.contains("keeps your data in the browser") && read.contains("not a finished product") && read.contains("Builder Bot") && read.contains("sign-in and a database"), "{}", t.id);
        assert!(read.contains("Cómo usarlo"), "{}", t.id);
        // Light and dark.
        assert!(by("styles.css").contains("prefers-color-scheme: dark") && by("styles.css").contains("#f6f4ef") && by("styles.css").contains("#141518"));
    }
    // The money one says it is not tax advice, in the page, in the README and in Spanish.
    let books = files_of(template("books").unwrap());
    for (p, text) in &books {
        if p == "index.html" || p == "README.md" {
            assert!(text.to_lowercase().contains("not tax or accounting advice"), "{p}");
        }
    }
    assert!(books.iter().find(|(p, _)| p == "app.js").unwrap().1.contains("no asesoría fiscal ni contable"));
}

#[test]
fn the_host_files_are_fixed_and_hold_nothing_that_came_from_a_person() {
    for h in &HOSTS {
        for dir in [".", "dist", "docs", "public"] {
            let t = host_text(h, dir);
            assert!(!t.contains("token") && !t.contains("secret") && !t.to_lowercase().contains("key"), "{}", h.id);
            // Nothing that could stop a site from building: no framework, no build or start command.
            for bad in ["framework", "buildCommand", "startCommand", "installCommand"] {
                assert!(!t.contains(bad), "{}: {bad}", h.id);
            }
        }
    }
    assert!(host("vercel").is_none(), "Vercel has the real Deploy, so no setup-file card");
    assert!(host_text(host("netlify").unwrap(), "dist").contains("publish = \"dist\""));
    assert!(host_text(host("netlify").unwrap(), ".").contains("not been tried on Netlify"));
    serde_json::from_str::<Value>(&host_text(host("railway").unwrap(), "dist")).unwrap();
}

#[tokio::test]
async fn a_bots_token_gets_403_on_every_route_and_nothing_is_made() {
    let (w, id, repo) = world("tplbot", true).await;
    let before = project_count(&w);
    assert_eq!(code_of(list(bot()).await), 403);
    assert_eq!(code_of(start_as(&w, bot(), "crm", json!({ "name": "X" })).await), 403);
    assert_eq!(code_of(plans(State(w.app.clone()), bot(), pid(&id)).await), 403);
    assert_eq!(code_of(prepare_as(&w, bot(), &id, "netlify").await), 403);
    assert_eq!(code_of(code::reject(State(w.app.clone()), bot(), UrlPath("abc".into()), axum::body::Bytes::new()).await), 403);
    assert_eq!(project_count(&w), before, "no project was made");
    assert!(!repo.join("netlify.toml").exists(), "no file was written");
    assert!(decisions(&w, &id).await.is_empty());
    // The person's own call works, so the 403 above is about who calls.
    assert_eq!(code_of(list(user()).await), 200);
    cleanup(&w);
}

#[tokio::test]
async fn the_person_starts_a_project_from_a_template_and_the_files_land_on_the_working_branch() {
    let (w, _p1, _) = world("tplstart", false).await;
    let r = start_as(&w, user(), "crm", json!({ "name": "My clients" })).await.unwrap().0;
    let id = r["project"]["id"].as_str().unwrap().to_string();
    assert_eq!((r["project"]["name"].clone(), r["branch"].clone()), (json!("My clients"), json!("vectocode-work")));
    let (dir, main) = local_copy(&w.app, &id).expect("a local working copy");
    assert_eq!(main, "main");
    for f in ["index.html", "styles.css", "core.js", "app.js", "README.md"] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    // Never on the main line: main holds only the empty start, the files are on the working branch, nothing is waiting unsaved.
    assert_eq!(git_out(&dir, &["rev-parse", "--abbrev-ref", "HEAD"]), "vectocode-work");
    assert_eq!(git_out(&dir, &["ls-tree", "-r", "--name-only", "main"]), "");
    assert_eq!(git_out(&dir, &["status", "--porcelain"]), "");
    assert_eq!(git_out(&dir, &["ls-tree", "-r", "--name-only", "vectocode-work"]).lines().count(), 5);
    // A Change card waits in To decide, with the five files.
    let d = decisions(&w, &id).await;
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!((d[0]["kind"].clone(), d[0]["status"].clone(), d[0]["title"].clone()), (json!("change"), json!("pending"), json!("Starter files: Client CRM")));
    assert_eq!(d[0]["files"].as_array().unwrap().len(), 5);
    // Changes and Preview read the same copy.
    let ch = code::changes_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(ch["files"].as_array().unwrap().len(), 5, "{ch}");
    let pv = code::preview_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(pv["kind"], "static");
    let f = code::preview_file(State(w.app.clone()), user(), UrlPath((id.clone(), "app.js".into()))).await.unwrap();
    assert_eq!(f.status(), 200);
    // The runs list says it was you, with no cost.
    let rows = hood::runs_usage(State(w.app.clone()), ru(), pid(&id)).await.unwrap().0;
    assert!(rows.as_array().unwrap().iter().any(|r| r["bot"] == "You" && r["change"] == "commit" && r["cost"] == 0.0), "{rows}");
    // Two projects from the same template do not touch each other.
    let r2 = start_as(&w, user(), "crm", json!({})).await.unwrap().0;
    assert_ne!(r2["project"]["id"], json!(id));
    assert_eq!(r2["project"]["name"], "Client CRM");
    cleanup(&w);
}

#[tokio::test]
async fn an_unknown_template_or_a_bad_name_makes_nothing() {
    let (w, _id, _) = world("tplbad", false).await;
    let before = project_count(&w);
    assert_eq!(code_of(start_as(&w, user(), "shop", json!({ "name": "X" })).await), 404);
    assert_eq!(code_of(start_as(&w, user(), "crm", json!({ "name": "x".repeat(200) })).await), 400);
    assert_eq!(project_count(&w), before);
    cleanup(&w);
}

#[tokio::test]
async fn a_host_file_is_prepared_as_a_change_and_nothing_is_sent() {
    let (w, id, repo) = world("tplhost", true).await;
    let main_before = git_out(&repo, &["rev-parse", "main"]);
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["live"].clone(), r["file"].clone(), r["branch"].clone()), (json!(true), json!(false), json!("netlify.toml"), json!("vectocode-work")));
    assert!(r["status"].as_str().unwrap().contains("not built"));
    assert!(!r.to_string().contains("Bot adds"));
    assert_eq!(std::fs::read_to_string(repo.join("netlify.toml")).unwrap(), host_text(host("netlify").unwrap(), "."));
    assert_eq!(git_out(&repo, &["rev-parse", "main"]), main_before, "the main line never moves");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    let d = decisions(&w, &id).await;
    assert_eq!((d.len(), d[0]["title"].clone(), d[0]["kind"].clone(), d[0]["status"].clone()), (1, json!("Prepare for Netlify"), json!("change"), json!("pending")));
    // The second tap does not write again.
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409);
    assert_eq!(decisions(&w, &id).await.len(), 1);
    // A different file that is already there is never overwritten.
    std::fs::write(repo.join("railway.json"), "{\"mine\": true}\n").unwrap();
    git_out(&repo, &["add", "railway.json"]);
    git_out(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "mine"]);
    assert_eq!(code_of(prepare_as(&w, user(), &id, "railway").await), 409);
    assert_eq!(std::fs::read_to_string(repo.join("railway.json")).unwrap(), "{\"mine\": true}\n");
    // Vercel has the real Deploy, so Prepare is not a way for it.
    assert_eq!(code_of(prepare_as(&w, user(), &id, "vercel").await), 400);
    assert_eq!(code_of(prepare_as(&w, user(), &id, "ftp").await), 400);
    // The cards say the truth.
    let p = plans(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    let hosts = p["hosts"].as_array().unwrap();
    assert_eq!(hosts.iter().map(|h| h["id"].as_str().unwrap()).collect::<Vec<_>>(), ["netlify", "railway"]);
    for h in hosts {
        assert_eq!(h["status"], NOT_BUILT);
        let cost = h["cost"].as_str().unwrap();
        assert!(cost.contains("The host sets its prices") && cost.contains("Some hosts have free plans") && cost.contains("will approve any amount in dollars"), "{cost}");
        assert!(!cost.chars().any(|c| c.is_ascii_digit() || c == '$'), "no price is invented: {cost}");
        // No sentence credits a Bot with doing this, and each card says it has not been tried on its host.
        let will = h["will_prepare"].as_str().unwrap();
        assert!(!will.contains("Bot") && will.contains("has not been tried on"), "{will}");
    }
    assert_eq!((hosts[0]["prepared"].clone(), hosts[0]["can_prepare"].clone()), (json!(true), json!(false)));
    cleanup(&w);
}

#[tokio::test]
async fn a_project_with_no_working_copy_says_so_instead_of_writing() {
    let (w, id, _) = world("tplnocopy", false).await;
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409);
    let p = plans(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert!(p["hosts"].as_array().unwrap().iter().all(|h| h["can_prepare"] == false && !h["why"].as_str().unwrap().is_empty()));
    cleanup(&w);
}

#[tokio::test]
async fn nothing_goes_to_a_host_from_the_deploy_button() {
    let (w, id, _) = world("tpldeploy", true).await;
    // The places are Vercel, Railway and Render (Netlify is no longer one: it is not a place to pick at all).
    for t in ["vercel", "railway", "render"] {
        let e = code_env::do_deploy(&w.app, &id, t).await;
        assert_eq!(code_of(e), 409, "{t}");
    }
    assert_eq!(code_of(code_env::do_deploy(&w.app, &id, "netlify").await), 400);
    // Vercel is refused for its own reasons (not connected here), never with the "not built yet" sentence that Railway and Render get.
    assert!(!words(code_env::do_deploy(&w.app, &id, "vercel").await).contains("not built yet"));
    for t in ["railway", "render"] {
        let e = words(code_env::do_deploy(&w.app, &id, t).await);
        assert!(e.contains("not built yet") && e.contains("Nothing was sent"), "{t}: {e}");
    }
    cleanup(&w);
}

#[tokio::test]
async fn a_file_already_staged_by_hand_is_not_swept_into_the_commit() {
    let (w, id, repo) = world("tplstaged", true).await;
    std::fs::write(repo.join(".env.local-notes"), "SECRET_THING=abc\n").unwrap();
    std::fs::write(repo.join("other.txt"), "mine\n").unwrap();
    // The copy is on main and clean enough for the first write: stage by hand after it moves to the work branch.
    git_out(&repo, &["checkout", "-q", "-b", "vectocode-work"]);
    git_out(&repo, &["add", "other.txt"]);
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 200);
    let shown = git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(shown, "netlify.toml", "only the written file is in the commit: {shown}");
    assert!(git_out(&repo, &["diff", "--cached", "--name-only"]).contains("other.txt"), "the hand-staged file is still waiting");
    cleanup(&w);
}

#[tokio::test]
async fn a_link_where_the_file_goes_is_refused() {
    let (w, id, repo) = world("tpllink", true).await;
    std::os::unix::fs::symlink("/etc/hostname", repo.join("netlify.toml")).unwrap();
    git_out(&repo, &["add", "."]);
    git_out(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "a link"]);
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 400);
    assert!(decisions(&w, &id).await.is_empty());
    cleanup(&w);
}

#[tokio::test]
async fn a_project_with_a_build_is_not_offered_a_setup_file() {
    let (w, id, repo) = world("tplbuild", true).await;
    std::fs::write(repo.join("package.json"), "{\"name\":\"x\",\"dependencies\":{\"next\":\"15\"}}\n").unwrap();
    git_out(&repo, &["add", "."]);
    git_out(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "pkg"]);
    for h in ["netlify", "railway"] {
        assert_eq!(code_of(prepare_as(&w, user(), &id, h).await), 409, "{h}");
    }
    assert!(!repo.join("netlify.toml").exists());
    let p = plans(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert!(p["hosts"].as_array().unwrap().iter().all(|h| h["can_prepare"] == false && h["why"].as_str().unwrap().contains("build setup")));
    cleanup(&w);
}

#[tokio::test]
async fn a_failed_start_leaves_no_project_and_no_folder() {
    let (w, _id, _) = world("tplfail", false).await;
    let before = project_count(&w);
    // A file where the "code" folder should be: the copy cannot be made.
    std::fs::write(w.app.cfg.data_dir.join("code"), "in the way").unwrap();
    assert_eq!(code_of(start_as(&w, user(), "crm", json!({ "name": "X" })).await), 409);
    assert_eq!(project_count(&w), before, "the half-made project is removed");
    cleanup(&w);
}

#[test]
fn clearing_kpi_sample_data_keeps_the_persons_own_numbers() {
    let js = files_of(template("kpi").unwrap()).into_iter().find(|(p, _)| p == "app.js").unwrap().1;
    // A measure that holds a number the person added is no longer a sample, and its numbers are never deleted by the clear.
    assert!(js.contains("real[m.id]") && js.contains("m.sample = false"), "the clear keeps real points");
}

// ---------------------------------------------------------------- Reject means nothing changed

fn commit_all(repo: &std::path::Path, msg: &str) {
    git_out(repo, &["add", "."]);
    git_out(repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg]);
}
async fn reject_card(w: &W, did: &str) -> Result<Json<Value>, ApiError> {
    code::reject(State(w.app.clone()), user(), UrlPath(did.to_string()), axum::body::Bytes::new()).await
}
async fn approve_card(w: &W, did: &str) -> Result<Json<Value>, ApiError> {
    code::approve(State(w.app.clone()), user(), UrlPath(did.to_string()), axum::body::Bytes::new()).await
}

#[tokio::test]
async fn reject_puts_the_file_back_and_approve_keeps_it() {
    let (w, id, repo) = world("tplreject", true).await;
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    let did = r["decision"]["id"].as_str().unwrap().to_string();
    assert!(repo.join("netlify.toml").is_file(), "saved first, so Preview and Changes can show it");
    let rj = reject_card(&w, &did).await.unwrap().0;
    assert_eq!(rj["status"], "rejected");
    assert!(!repo.join("netlify.toml").exists(), "Reject took the file back out");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    // A second reject on the same card is refused and changes nothing more.
    assert_eq!(code_of(reject_card(&w, &did).await), 409);
    // The file can be prepared again after a Reject.
    let r2 = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    let did2 = r2["decision"]["id"].as_str().unwrap().to_string();
    assert_eq!(approve_card(&w, &did2).await.unwrap().0["status"], "approved");
    assert!(repo.join("netlify.toml").is_file(), "Approve keeps it");
    cleanup(&w);
}

#[tokio::test]
async fn reject_after_later_work_on_other_files_keeps_that_work() {
    let (w, id, repo) = world("tplreject2", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    // A later Builder commit on another file, and a later edit that is not saved yet.
    std::fs::write(repo.join("later.txt"), "later work\n").unwrap();
    commit_all(&repo, "later builder work");
    std::fs::write(repo.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
    commit_all(&repo, "more later work");
    assert_eq!(reject_card(&w, &did).await.unwrap().0["status"], "rejected");
    assert!(!repo.join("netlify.toml").exists());
    assert_eq!(std::fs::read_to_string(repo.join("later.txt")).unwrap(), "later work\n", "later work stays");
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\nthree\n", "later work stays");
    cleanup(&w);
}

#[tokio::test]
async fn reject_when_later_work_changed_the_same_file_changes_nothing_and_says_so() {
    let (w, id, repo) = world("tplreject3", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    std::fs::write(repo.join("netlify.toml"), "# edited later by the Builder\n[build]\n  publish = \"public\"\n").unwrap();
    commit_all(&repo, "builder edits netlify.toml");
    let e = words(reject_card(&w, &did).await);
    assert!(e.contains("Reject did not go through") && e.contains("still waiting"), "{e}");
    assert!(std::fs::read_to_string(repo.join("netlify.toml")).unwrap().contains("edited later"), "later work is not undone");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    let d = decisions(&w, &id).await;
    assert_eq!(d[0]["status"], "pending", "the card is still waiting");
    cleanup(&w);
}

#[tokio::test]
async fn reject_when_the_file_is_already_gone_just_marks_the_card() {
    let (w, id, repo) = world("tplreject4", true).await;
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    let did = r["decision"]["id"].as_str().unwrap().to_string();
    // Taken out by hand in History (Undo) first.
    git_out(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "revert", "--no-edit", "HEAD"]);
    assert!(!repo.join("netlify.toml").exists());
    assert_eq!(reject_card(&w, &did).await.unwrap().0["status"], "rejected");
    cleanup(&w);
}

#[tokio::test]
async fn rejecting_the_starter_leaves_an_empty_project_and_a_bots_card_is_never_touched() {
    let (w, _p, _) = world("tplreject5", false).await;
    let r = start_as(&w, user(), "kpi", json!({})).await.unwrap().0;
    let id = r["project"]["id"].as_str().unwrap().to_string();
    let (dir, _) = local_copy(&w.app, &id).unwrap();
    let did = r["decision"]["id"].as_str().unwrap().to_string();
    assert!(dir.join("app.js").is_file());
    reject_card(&w, &did).await.unwrap();
    assert!(!dir.join("app.js").exists() && !dir.join("index.html").exists());
    assert_eq!(git_out(&dir, &["status", "--porcelain"]), "");
    // A card that did not come from here has no saved commit, so Reject only marks it.
    let other = code::decision_create(State(w.app.clone()), user(), pid(&id), Json(json!({ "kind": "change", "title": "Prepare for Netlify", "files": [{ "path": "index.html", "added": 1, "removed": 0 }] }))).await.unwrap().0;
    std::fs::write(dir.join("index.html"), "<p>mine</p>\n").unwrap();
    commit_all(&dir, "mine");
    reject_card(&w, other["id"].as_str().unwrap()).await.unwrap();
    assert!(dir.join("index.html").is_file(), "nothing was reverted for a card that saved nothing");
    cleanup(&w);
}

// ---------------------------------------------------------------- Which projects are offered a file

fn plans_for(w: &W, id: &str) -> impl std::future::Future<Output = Value> {
    let (app, id) = (w.app.clone(), id.to_string());
    async move { plans(State(app), user(), pid(&id)).await.unwrap().0 }
}

#[tokio::test]
async fn hugo_jekyll_and_other_sites_are_not_offered_a_file_and_neither_is_a_project_with_no_page() {
    for (tag, f) in [("hugo", "hugo.toml"), ("config", "config.toml"), ("jekyll", "_config.yml"), ("mk", "mkdocs.yml"), ("py", "pyproject.toml"), ("deno", "deno.json"), ("proc", "Procfile")] {
        let (w, id, repo) = world(&format!("tpl{tag}"), true).await;
        std::fs::write(repo.join(f), "x\n").unwrap();
        commit_all(&repo, "site");
        assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409, "{f}");
        assert!(!repo.join("netlify.toml").exists(), "{f}");
        cleanup(&w);
    }
    let (w, id, repo) = world("tplnopage", true).await;
    git_out(&repo, &["rm", "-q", "index.html"]);
    commit_all(&repo, "no page");
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409);
    let p = plans_for(&w, &id).await;
    assert!(p["hosts"].as_array().unwrap().iter().all(|h| h["can_prepare"] == false && h["why"].as_str().unwrap().contains("no plain page")));
    cleanup(&w);
}

#[tokio::test]
async fn railway_is_offered_only_when_the_page_is_in_the_top_folder() {
    let (w, id, repo) = world("tplrail", true).await;
    git_out(&repo, &["mv", "index.html", "docs_index.tmp"]);
    std::fs::create_dir_all(repo.join("dist")).unwrap();
    std::fs::rename(repo.join("docs_index.tmp"), repo.join("dist").join("index.html")).unwrap();
    commit_all(&repo, "page in dist");
    let p = plans_for(&w, &id).await;
    let h = p["hosts"].as_array().unwrap();
    assert_eq!((h[0]["id"].clone(), h[0]["can_prepare"].clone()), (json!("netlify"), json!(true)));
    assert_eq!((h[1]["id"].clone(), h[1]["can_prepare"].clone()), (json!("railway"), json!(false)));
    assert_eq!(code_of(prepare_as(&w, user(), &id, "railway").await), 409);
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 200);
    assert!(std::fs::read_to_string(repo.join("netlify.toml")).unwrap().contains("publish = \"dist\""));
    cleanup(&w);
}

#[tokio::test]
async fn a_failed_git_add_leaves_no_file_behind() {
    let (w, id, repo) = world("tpladdfail", true).await;
    // A .gitignore that lists the file makes `git add` refuse it.
    std::fs::write(repo.join(".gitignore"), "netlify.toml\n").unwrap();
    commit_all(&repo, "ignore it");
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409);
    assert!(!repo.join("netlify.toml").exists(), "the file was cleaned up");
    assert!(decisions(&w, &id).await.is_empty());
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    // The second tap behaves the same, not "already prepared".
    assert_eq!(code_of(prepare_as(&w, user(), &id, "netlify").await), 409);
    cleanup(&w);
}

#[tokio::test]
async fn a_template_project_is_told_it_cannot_go_online_and_is_not_sent_to_connect_github() {
    let (w, _p, _) = world("tplonline", false).await;
    let id = start_as(&w, user(), "crm", json!({})).await.unwrap().0["project"]["id"].as_str().unwrap().to_string();
    let p = plans_for(&w, &id).await;
    assert_eq!(p["online"], ONLINE);
    assert!(!ONLINE.contains("connect GitHub"), "no promise that connecting GitHub helps");
    assert!(p["hosts"].as_array().unwrap().iter().all(|h| h["can_prepare"] == true), "the setup file can still be prepared");
    // The Deploy sheet's GitHub row says so and does not offer "Connect in Apps".
    let t = code_env::deploy_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0["targets"].as_array().unwrap().clone();
    let gh = t.iter().find(|x| x["id"] == "github").unwrap();
    assert_eq!(gh["can_connect"], false);
    assert!(gh["note"].as_str().unwrap().contains("not on GitHub yet") && !gh["note"].as_str().unwrap().contains("template"));
    let vz = t.iter().find(|x| x["id"] == "vercel").unwrap();
    assert!(vz["can_connect"] == false && !vz["note"].as_str().unwrap().contains("Connect it first"), "the Vercel row does not say to connect it first");
    // A project that has a GitHub repo is not told that, and may connect.
    let (w2, id2, _) = world("tplonline2", true).await;
    assert!(plans_for(&w2, &id2).await["online"].is_null());
    let t2 = code_env::deploy_get(State(w2.app.clone()), user(), pid(&id2)).await.unwrap().0["targets"].as_array().unwrap().clone();
    assert_eq!(t2.iter().find(|x| x["id"] == "github").unwrap()["can_connect"], true);
    cleanup(&w);
    cleanup(&w2);
}

#[tokio::test]
async fn the_top_folder_wins_and_the_card_names_the_folder() {
    let (w, id, repo) = world("tpltop", true).await;
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs").join("index.html"), "<h1>Docs</h1>\n").unwrap();
    commit_all(&repo, "docs too");
    let p = plans_for(&w, &id).await;
    let h = p["hosts"].as_array().unwrap();
    assert_eq!((h[0]["folder"].clone(), h[1]["folder"].clone()), (json!("."), json!(".")));
    assert_eq!(h[1]["can_prepare"], true, "Railway: the page is in the top folder, so it is offered");
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    assert!(std::fs::read_to_string(repo.join("netlify.toml")).unwrap().contains("publish = \".\""));
    assert!(r["decision"]["summary"].as_str().unwrap().contains("will publish the top folder"));
    cleanup(&w);
    // With no top page, one other folder is named on the card.
    let (w, id, repo) = world("tpldocs", true).await;
    git_out(&repo, &["rm", "-q", "index.html"]);
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    std::fs::write(repo.join("docs").join("index.html"), "<h1>Docs</h1>\n").unwrap();
    commit_all(&repo, "docs only");
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    assert!(r["decision"]["summary"].as_str().unwrap().contains("will publish the docs folder"));
    // Railway is refused with a reason that is true: the page is in docs, not the top folder.
    let e = prepare_as(&w, user(), &id, "railway").await.unwrap_err();
    assert!(e.1.contains("page is in the docs folder"), "{}", e.1);
    cleanup(&w);
}

#[tokio::test]
async fn two_folders_with_a_page_and_none_in_the_top_folder_is_refused_not_guessed() {
    let (w, id, repo) = world("tplmany", true).await;
    git_out(&repo, &["rm", "-q", "index.html"]);
    for d in ["docs", "public"] {
        std::fs::create_dir_all(repo.join(d)).unwrap();
        std::fs::write(repo.join(d).join("index.html"), "<h1>x</h1>\n").unwrap();
    }
    commit_all(&repo, "two pages");
    let e = prepare_as(&w, user(), &id, "netlify").await.unwrap_err();
    assert_eq!(e.0.as_u16(), 409);
    assert!(e.1.contains("More than one folder has a page (docs, public)"), "{}", e.1);
    assert!(!repo.join("netlify.toml").exists());
    let p = plans_for(&w, &id).await;
    assert!(p["hosts"].as_array().unwrap().iter().all(|h| h["can_prepare"] == false && h["why_es"].as_str().unwrap().contains("Más de una carpeta")));
    cleanup(&w);
}

#[tokio::test]
async fn a_file_the_project_already_had_is_not_called_prepared_by_us() {
    let (w, id, repo) = world("tplown", true).await;
    std::fs::write(repo.join("netlify.toml"), "[build]\n  publish = \"site\"\n").unwrap();
    commit_all(&repo, "own file");
    let h = plans_for(&w, &id).await["hosts"][0].clone();
    assert_eq!((h["state"].clone(), h["can_prepare"].clone()), (json!("own"), json!(false)));
    cleanup(&w);
    // Our own card: pending while it waits, kept once approved.
    let (w, id, _repo) = world("tplown2", true).await;
    let r = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    assert_eq!(plans_for(&w, &id).await["hosts"][0]["state"], "pending");
    approve_card(&w, r["decision"]["id"].as_str().unwrap()).await.unwrap();
    assert_eq!(plans_for(&w, &id).await["hosts"][0]["state"], "kept");
    cleanup(&w);
}

#[tokio::test]
async fn errors_for_the_person_have_no_builder_words_and_no_git_text() {
    // The copy is on main with unsaved changes (a repo that is not a starter): the old text said "Ask the person".
    let (w, id, repo) = world("tplwords", true).await;
    std::fs::write(repo.join("keep.txt"), "changed\n").unwrap();
    let e = prepare_as(&w, user(), &id, "netlify").await.unwrap_err();
    assert!(!e.1.contains("Ask the person") && !e.1.contains("the Builder") && e.1.contains("not saved yet"), "{}", e.1);
    cleanup(&w);
    // A .gitignore that lists the file: git's own hint stays out of the answer.
    let (w, id, repo) = world("tplgit", true).await;
    std::fs::write(repo.join(".gitignore"), "netlify.toml\n").unwrap();
    commit_all(&repo, "ignore it");
    let e = prepare_as(&w, user(), &id, "netlify").await.unwrap_err();
    for bad in ["Git said", "hint", "-f", "ignored"] {
        assert!(!e.1.contains(bad), "{bad} in {}", e.1);
    }
    cleanup(&w);
}

#[tokio::test]
async fn the_cards_are_in_spanish_when_asked() {
    let (w, _p, _) = world("tples", false).await;
    let r = start_as(&w, user(), "books", json!({ "lang": "es" })).await.unwrap().0;
    assert_eq!(r["project"]["name"], "Ingresos y gastos");
    let d = &r["decision"];
    assert_eq!(d["title"], "Archivos iniciales: Ingresos y gastos");
    assert!(d["summary"].as_str().unwrap().contains("Rechazar los quita"));
    let id = r["project"]["id"].as_str().unwrap().to_string();
    approve_card(&w, d["id"].as_str().unwrap()).await.unwrap();
    let r = prepare(State(w.app.clone()), user(), UrlPath((id, "netlify".into())), Json(json!({ "lang": "es" }))).await.unwrap().0;
    assert_eq!(r["decision"]["title"], "Preparar para Netlify");
    assert!(r["decision"]["summary"].as_str().unwrap().contains("publicará la carpeta principal"));
    cleanup(&w);
}

#[tokio::test]
async fn reject_refuses_when_a_later_card_owns_the_same_file_even_with_the_same_text() {
    let (w, id, repo) = world("tplsame", true).await;
    // 1. Prepare (card 1). 2. Undo it in History. 3. Prepare again (card 2, the same fixed text). 4. Reject card 1.
    let c1 = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    let did1 = c1["decision"]["id"].as_str().unwrap().to_string();
    git_out(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "revert", "--no-edit", "HEAD"]);
    assert!(!repo.join("netlify.toml").exists());
    let c2 = prepare_as(&w, user(), &id, "netlify").await.unwrap().0;
    let did2 = c2["decision"]["id"].as_str().unwrap().to_string();
    let e = words(reject_card(&w, &did1).await);
    assert!(e.contains("Reject did not go through") && e.contains("Later work touched this file") && e.contains("still waiting"), "{e}");
    assert!(repo.join("netlify.toml").is_file(), "the file card 2 owns is still there");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    assert_eq!(approve_card(&w, &did2).await.unwrap().0["status"], "approved");
    assert!(repo.join("netlify.toml").is_file());
    cleanup(&w);
}

#[tokio::test]
async fn a_bad_reject_request_changes_nothing() {
    let (w, id, repo) = world("tplbadbody", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    let rej = |b: String| code::reject(State(w.app.clone()), user(), UrlPath(did.clone()), axum::body::Bytes::from(b));
    assert_eq!(code_of(rej("{not json".into()).await), 400);
    assert_eq!(code_of(rej(json!({ "note": "x".repeat(5000) }).to_string()).await), 400);
    assert!(repo.join("netlify.toml").is_file(), "the file is still there");
    assert_eq!(decisions(&w, &id).await[0]["status"], "pending", "the card is still waiting");
    // The same card, rejected properly, goes through.
    assert_eq!(code_of(rej("{}".into()).await), 200);
    assert!(!repo.join("netlify.toml").exists());
    cleanup(&w);
}

#[tokio::test]
async fn reject_is_refused_on_the_main_line_and_with_unsaved_edits_in_plain_words() {
    let (w, id, repo) = world("tplmain", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    // Unsaved edit to the same file: git's own text is not shown.
    std::fs::write(repo.join("netlify.toml"), "# my unsaved edit\n").unwrap();
    let e = words(reject_card(&w, &did).await);
    assert!(e.contains("unsaved changes") && !e.to_lowercase().contains("overwritten") && e.contains("still waiting"), "{e}");
    assert_eq!(std::fs::read_to_string(repo.join("netlify.toml")).unwrap(), "# my unsaved edit\n", "the edit is untouched");
    git_out(&repo, &["checkout", "-q", "--", "netlify.toml"]);
    // The copy moved onto the main line in the terminal, with the card's commit on it.
    git_out(&repo, &["checkout", "-q", "main"]);
    git_out(&repo, &["merge", "-q", "--ff-only", "vectocode-work"]);
    let main_before = git_out(&repo, &["rev-parse", "main"]);
    let e = words(reject_card(&w, &did).await);
    assert!(e.contains("main line") && e.contains("still waiting"), "{e}");
    assert_eq!(git_out(&repo, &["rev-parse", "main"]), main_before, "nothing was committed on main");
    assert!(repo.join("netlify.toml").is_file());
    cleanup(&w);
}

#[tokio::test]
async fn a_file_deleted_on_disk_but_not_saved_is_still_taken_back_out_of_the_saved_copy() {
    let (w, id, repo) = world("tplunsaveddel", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    std::fs::remove_file(repo.join("netlify.toml")).unwrap();
    // HEAD still holds the file, so Reject does not just mark the card: it takes the file out of the saved copy too.
    assert_eq!(code_of(reject_card(&w, &did).await), 200);
    assert!(git_out(&repo, &["ls-tree", "-r", "--name-only", "HEAD"]).lines().all(|l| l != "netlify.toml"), "the saved copy no longer holds it");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    cleanup(&w);
}

#[tokio::test]
async fn approve_and_a_second_reject_wait_while_a_card_is_being_decided() {
    let (w, id, _repo) = world("tplclaim", true).await;
    let did = prepare_as(&w, user(), &id, "netlify").await.unwrap().0["decision"]["id"].as_str().unwrap().to_string();
    let held = claim(&did).unwrap();
    assert_eq!(code_of(approve_card(&w, &did).await), 409);
    assert_eq!(code_of(reject_card(&w, &did).await), 409);
    drop(held);
    assert_eq!(approve_card(&w, &did).await.unwrap().0["status"], "approved");
    // Reject after Approve is refused and takes nothing out.
    assert_eq!(code_of(reject_card(&w, &did).await), 409);
    cleanup(&w);
}

// ---------------------------------------------------------------- "Put it on GitHub" checks the key values first

#[tokio::test]
async fn putting_a_starter_on_github_checks_the_key_values_first_and_the_owner_may_send_anyway() {
    let (w, _p1, _) = world("tplkeys", false).await;
    let id = start_as(&w, user(), "crm", json!({})).await.unwrap().0["project"]["id"].as_str().unwrap().to_string();
    let (dir, _) = local_copy(&w.app, &id).unwrap();
    // A key saved the way the store holds it (sealed with the test vault key); its value is in a file on the work branch.
    let _ = code_env::secret_names(&w.app, &id);
    let secret = "fish-secret-value-1";
    let sealed = crate::features::passwords::seal(&[7u8; 32], &format!("vc:{id}:FISH_AUDIO_API_KEY"), secret.as_bytes());
    rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT INTO secrets (project_id, name, sealed, updated) VALUES (?, 'FISH_AUDIO_API_KEY', ?, 1)", rusqlite::params![id, sealed]).unwrap();
    std::fs::write(dir.join("notes.txt"), format!("key={secret}\n")).unwrap();
    commit_all(&dir, "notes");
    let go = |body: Value| create_repo(State(w.app.clone()), user(), pid(&id), Json(body));
    let e = go(json!({ "confirm": "create" })).await.unwrap_err();
    assert_eq!(e.0.as_u16(), 409);
    assert_eq!(crate::error_text(&e), "Nothing was sent. Your Fish Audio key is written in notes.txt. Take it out, or send anyway.");
    assert!(!e.1.contains(secret));
    // Send anyway, for exactly that key: the check passes and the next step (the GitHub sign-in) is what speaks.
    let said = |r: Result<Json<Value>, ApiError>| r.map(|_| String::new()).unwrap_or_else(|e| crate::error_text(&e).to_string());
    assert_eq!(said(go(json!({ "confirm": "create", "allow_keys": ["OTHER_KEY"] })).await), crate::error_text(&e));
    let next = go(json!({ "confirm": "create", "allow_keys": ["FISH_AUDIO_API_KEY"] })).await.unwrap_err();
    assert!(!next.1.contains("keys_found") && !crate::error_text(&next).contains("Nothing was sent"), "{}", next.1);
    // A Bot never gets this far.
    assert_eq!(code_of(create_repo(State(w.app.clone()), bot(), pid(&id), Json(json!({ "confirm": "create", "allow_keys": ["FISH_AUDIO_API_KEY"] }))).await), 403);
    cleanup(&w);
}

// ---------------------------------------------------------------- A blank project gets an empty working copy on demand

fn fake_disk_mb(w: &W, mb: u64) {
    let mut g = code_env::FAKE_DISK.lock().unwrap();
    g.retain(|(d, _)| d != &w.app.cfg.data_dir);
    g.push((w.app.cfg.data_dir.clone(), mb));
}

#[tokio::test]
async fn a_blank_project_gets_one_healthy_empty_copy_even_when_many_ask_at_once() {
    let (w, id, _) = blank_world("blankrace").await;
    assert!(local_copy(&w.app, &id).is_none());
    // Eight first calls at the same moment: one copy is made, the others wait and see it.
    let calls: Vec<_> = (0..8)
        .map(|_| {
            let (app, id) = (w.app.clone(), id.clone());
            tokio::spawn(async move { ensure_local_copy(&app, &id).await })
        })
        .collect();
    for c in calls {
        c.await.unwrap().unwrap();
    }
    let (dir, main) = local_copy(&w.app, &id).expect("the copy is there");
    assert_eq!(main, "main");
    assert_eq!(git_out(&dir, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&dir, &["rev-list", "--count", "HEAD"]), "1", "one empty first commit");
    assert_eq!(git_out(&dir, &["status", "--porcelain"]), "");
    assert!(std::process::Command::new("git").args(["fsck", "--strict"]).current_dir(&dir).status().unwrap().success(), "the copy is healthy");
    let left: Vec<String> = std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(left, vec!["repo".to_string()], "no half-made folder is left beside it: {left:?}");
    // The settings of the copy are the plain ones git writes, so VectoCode runs git in it.
    assert!(hood::ctx(&w.app, &id).is_ok());
    // Again is a no-op: the same commit.
    let head = git_out(&dir, &["rev-parse", "HEAD"]);
    ensure_local_copy(&w.app, &id).await.unwrap();
    assert_eq!(git_out(&dir, &["rev-parse", "HEAD"]), head);
    cleanup(&w);
}

#[tokio::test]
async fn the_disk_guard_stops_a_new_copy_with_its_own_sentence_and_makes_nothing() {
    let (w, id, _) = blank_world("blankdisk").await;
    fake_disk_mb(&w, 500);
    let m = words(ensure_local_copy(&w.app, &id).await);
    assert!(m.starts_with("The server is low on space"), "{m}");
    assert_eq!(code_of(ensure_local_copy(&w.app, &id).await), 409);
    assert!(!w.dir.join("data").join("code").exists(), "nothing was made");
    // The same sentence reaches an action.
    assert_eq!(words(hood::ctx_make(&w.app, &id).await.map(|_| ())), m);
    // Room again: it is made.
    fake_disk_mb(&w, 50_000);
    hood::ctx_make(&w.app, &id).await.unwrap();
    assert!(local_copy(&w.app, &id).is_some());
    cleanup(&w);
}

#[tokio::test]
async fn plain_reads_of_a_blank_project_show_empty_and_make_nothing() {
    let (w, id, _) = blank_world("blankread").await;
    let t = files_tree_for_test(&w, &id).await;
    assert_eq!((t["entries"].as_array().unwrap().len(), t["truncated"].clone()), (0, json!(false)), "{t}");
    let b = hood::git_branches(State(w.app.clone()), ru(), pid(&id)).await.unwrap().0;
    assert_eq!((b["branches"].as_array().unwrap().len(), b["current"].clone()), (0, json!("main")), "{b}");
    let l = hood::git_log(State(w.app.clone()), ru(), pid(&id), q(&[])).await.unwrap().0;
    assert_eq!(l["commits"].as_array().unwrap().len(), 0, "{l}");
    let ch = code::changes_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(ch["files"].as_array().unwrap().len(), 0);
    assert!(!w.dir.join("data").join("code").exists(), "a read never makes a copy");
    // The project record itself (no repo) is read without making a copy. A Bot's look at where it writes is tested in code_build_tests.rs.
    let none = code::project(&w.app, &id).unwrap();
    assert!(none.repo.is_empty() && local_copy(&w.app, &id).is_none());
    cleanup(&w);
}

#[tokio::test]
async fn a_project_with_a_repo_whose_copy_is_not_ready_keeps_its_old_answer_and_gets_no_empty_copy() {
    let (w, _id, _) = blank_world("blankrepo").await;
    let c = rusqlite::Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
    c.execute("INSERT INTO vc_projects (id, name, color, repo, group_id, where_runs, roles_confirmed, created) VALUES ('c0ffee', 'Linked', '#7c5cff', 'rob/site', '', 'server', 1, 3)", []).unwrap();
    assert_eq!(words(hood::ctx_make(&w.app, "c0ffee").await.map(|_| ())), "The copy of the repository is not ready yet.");
    assert!(!w.dir.join("data").join("code").exists());
    cleanup(&w);
}

#[tokio::test]
async fn starter_files_their_reject_and_an_undo_are_made_as_the_owner_when_signed_in() {
    let owner = "acme-test|4242+acme-test@users.noreply.github.com|acme-test|4242+acme-test@users.noreply.github.com";
    let who = |dir: &std::path::Path| git_out(dir, &["log", "-1", "--format=%an|%ae|%cn|%ce"]);
    // The sign-in is sealed with the vault key, and the key file is the process's own setting: one test at a time.
    let _g = super::super::github::PRETEND_GITHUB.lock().await;
    let key_in = |w: &W| {
        std::fs::write(w.dir.join("vault_key"), "k".repeat(48)).unwrap();
        unsafe { std::env::set_var("VAULT_KEY_FILE", w.dir.join("vault_key")) };
    };
    // A starter project: the empty start and the starter files.
    let (w, _p1, _) = world("tplowner", false).await;
    key_in(&w);
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    let r = start_as(&w, user(), "crm", json!({})).await.unwrap().0;
    let id = r["project"]["id"].as_str().unwrap().to_string();
    let (dir, _) = local_copy(&w.app, &id).unwrap();
    assert_eq!(who(&dir), owner, "the starter files");
    assert_eq!(git_out(&dir, &["log", "-1", "--format=%an|%ae|%cn|%ce", "main"]), owner, "the empty start");
    // A host file on a project with a repo copy, then Reject takes it back out (a new commit).
    let (w2, id2, repo) = world("tplowner2", true).await;
    key_in(&w2);
    super::super::github::test_sign_in(&w2.app, "acme-test", Some(4242));
    let r = prepare_as(&w2, user(), &id2, "netlify").await.unwrap().0;
    assert_eq!(who(&repo), owner, "the setup file");
    let did = r["decision"]["id"].as_str().unwrap().to_string();
    reject_card(&w2, &did).await.unwrap();
    assert!(git_out(&repo, &["log", "-1", "--format=%s"]).starts_with("Revert"));
    assert_eq!(who(&repo), owner, "Reject's undo");
    // The owner's own Undo.
    std::fs::write(repo.join("extra.txt"), "x\n").unwrap();
    commit_all(&repo, "extra");
    let sha = git_out(&repo, &["rev-parse", "HEAD"]);
    hood::do_revert(&w2.app, &id2, &sha).await.unwrap();
    assert_eq!(who(&repo), owner, "Undo");
    // Not signed in: as before.
    let (w3, id3, repo3) = world("tplowner3", true).await;
    key_in(&w3);
    let r = prepare_as(&w3, user(), &id3, "netlify").await.unwrap().0;
    assert_eq!(who(&repo3), "VectoCode|vectocode@localhost|VectoCode|vectocode@localhost");
    let _ = r;
    cleanup(&w);
    cleanup(&w2);
    cleanup(&w3);
}
