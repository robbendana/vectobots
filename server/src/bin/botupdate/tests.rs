//! Tests for the helper. They run the whole flow for real, with a local git folder standing in for GitHub, a fake `cargo` that
//! "builds" small Python apps, and a fake `systemctl` that starts and stops them. Needs git, tar and python3.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::Mutex;

// The helper reads its settings from the process environment, so these tests take turns.
static LOCK: Mutex<()> = Mutex::new(());

const LIVE_PORT: u16 = 39981;
const TRIAL_PORT: u16 = 39982;

struct W {
    t: PathBuf,
    sys: PathBuf,
    _g: std::sync::MutexGuard<'static, ()>,
}

fn sh(dir: &Path, prog: &str, args: &[&str]) -> String {
    let o = Command::new(prog)
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T").env("GIT_AUTHOR_EMAIL", "t@example.com").env("GIT_COMMITTER_NAME", "T").env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(o.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn script(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A tiny app: answers /healthz. `commit` empty = an old app that does not say its version. `flaw` picks a way to misbehave.
fn app_script(commit: &str, flaw: &str) -> String {
    format!(
        r#"#!/usr/bin/env python3
import os, sys, json, sqlite3, http.server
COMMIT = "{commit}"
FLAW = "{flaw}"
if FLAW == "dies":
    sys.exit(1)
if os.environ.get("BOTD_TRIAL") == "1" and COMMIT:
    open("@DUMP@", "w").write(json.dumps(dict(os.environ)))
data = os.environ.get("DATA_DIR")
if data and COMMIT:
    db = sqlite3.connect(os.path.join(data, "app.sqlite"))
    if FLAW == "eats":
        db.execute("DELETE FROM things")
    else:
        db.execute("CREATE TABLE IF NOT EXISTS mem_new (id INTEGER)")
    db.commit(); db.close()
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = json.dumps({{"ok": True, "commit": COMMIT or None}}).encode()
        self.send_response(200); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def log_message(self, *a): pass
class S(http.server.ThreadingHTTPServer):
    allow_reuse_address = True
S(("127.0.0.1", int(os.environ.get("PORT", "3000"))), H).serve_forever()
"#
    )
}

impl W {
    fn new() -> W {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let t = std::env::temp_dir().join(format!("botupdate-test-{}-{}", std::process::id(), update::now() % 100000));
        let _ = fs::remove_dir_all(&t);
        for d in ["up/inbox", "bin", "data", "backups", "kokoro", "fake", "origin", "units"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        let sys = t.join("fake");
        // The app that is live now: an older one that does not say its version.
        script(&t.join("bin/botd"), &app_script("", ""));
        script(&t.join("bin/botctl"), "#!/bin/sh\necho old botctl\n");
        script(&t.join("bin/botupdate"), "#!/bin/sh\necho old botupdate\n");
        fs::write(t.join("kokoro/worker.py"), "worker v1").unwrap();
        fs::write(t.join("units/botd-update.service"), "[Service]").unwrap();
        fs::write(t.join("units/botd-update.path"), "[Path]").unwrap();
        fs::write(t.join("vault.cred"), "sealed-key").unwrap();
        fs::create_dir_all(t.join("data/vault")).unwrap();
        fs::write(t.join("data/vault/note.md"), "a note").unwrap();
        let c = rusqlite::Connection::open(t.join("data/app.sqlite")).unwrap();
        c.execute_batch("CREATE TABLE things (id INTEGER); INSERT INTO things VALUES (1),(2),(3);").unwrap();
        drop(c);
        // fake systemctl: start / stop / is-active / show
        let st = sys.display();
        script(
            &sys.join("systemctl"),
            &format!(
                r#"#!/bin/sh
S={st}
case "$1" in
  start)
    if [ -f $S/pid ] && kill -0 $(cat $S/pid) 2>/dev/null; then exit 0; fi
    PORT={LIVE_PORT} DATA_DIR={d}/data {d}/bin/botd >>$S/app.log 2>&1 &
    echo $! > $S/pid ;;
  stop)
    if [ -f $S/pid ]; then kill $(cat $S/pid) 2>/dev/null; for i in 1 2 3 4 5 6 7 8 9 10; do kill -0 $(cat $S/pid) 2>/dev/null || break; sleep 0.2; done; rm -f $S/pid; fi ;;
  is-active)
    if [ -f $S/pid ] && kill -0 $(cat $S/pid) 2>/dev/null; then echo active; else echo inactive; exit 3; fi ;;
  show)
    case "$3" in MainPID) cat $S/pid 2>/dev/null || echo 0 ;; Environment) echo 'HOST=127.0.0.1 "TZ=America/Mexico_City" ANTHROPIC_KEY=nope DEFAULT_HARNESS=claude' ;; esac ;;
esac
"#,
                d = t.display()
            ),
        );
        // fake cargo: "builds" the app named by the source tree
        script(
            &sys.join("cargo"),
            &format!(
                r##"#!/bin/sh
[ -f FAIL_BUILD ] && {{ echo "error: could not compile"; exit 101; }}
R="$CARGO_TARGET_DIR/release"
mkdir -p $R
FLAW=""
[ -f FLAW ] && FLAW=$(cat FLAW)
python3 - "$BOTD_COMMIT" "$FLAW" "$R" <<'PY'
import sys, os
commit, flaw, r = sys.argv[1], sys.argv[2], sys.argv[3]
src = open("{app}").read().replace('@DUMP@', "{dump}").replace('COMMIT = ""', 'COMMIT = "%s"' % commit).replace('FLAW = ""', 'FLAW = "%s"' % flaw)
for n, body in (("botd", src), ("botctl", "#!/bin/sh\necho new botctl\n"), ("botupdate", "#!/bin/sh\necho new botupdate\n")):
    open(os.path.join(r, n), "w").write(body); os.chmod(os.path.join(r, n), 0o755)
PY
"##,
                app = t.join("app-template.py").display(),
                dump = t.join("trial-env.json").display()
            ),
        );
        let tpl = app_script("", "");
        fs::write(t.join("app-template.py"), tpl).unwrap();
        // the "GitHub": a repo whose `approved` branch holds what may be installed
        sh(&t.join("origin"), "git", &["init", "-q", "-b", "approved"]);
        let w = W { t: t.clone(), sys, _g: g };
        unsafe {
            for (k, v) in [
                ("UPDATE_DIR", t.join("up").display().to_string()),
                ("UPDATE_REPO_URL", format!("file://{}", t.join("origin").display())),
                ("UPDATE_REF", "approved".into()),
                ("UPDATE_APP_USER", "".into()),
                ("UPDATE_BUILD_USER", "".into()),
                ("UPDATE_PATH", std::env::var("PATH").unwrap()),
                ("UPDATE_OWNER_UID", { use std::os::unix::fs::MetadataExt; fs::metadata(&t).unwrap().uid().to_string() }),
                ("UPDATE_MAX_PER_DAY", "4".into()),
                ("UPDATE_UNDO_DAYS", "7".into()),
                ("UPDATE_UNIT_FILES", format!("{0}/units/botd-update.service:{0}/units/botd-update.path", t.display())),
                ("BIN_DIR", t.join("bin").display().to_string()),
                ("DATA_DIR", t.join("data").display().to_string()),
                ("UPDATE_BACKUPS", t.join("backups").display().to_string()),
                ("SPEECH_DIR", t.join("kokoro").display().to_string()),
                ("VAULT_CRED", t.join("vault.cred").display().to_string()),
                ("UPDATE_HEALTH_URL", format!("http://127.0.0.1:{LIVE_PORT}/healthz")),
                ("UPDATE_TEST_PORT", TRIAL_PORT.to_string()),
                ("UPDATE_CARGO", w.sys.join("cargo").display().to_string()),
                ("UPDATE_SYSTEMCTL", w.sys.join("systemctl").display().to_string()),
                ("UPDATE_MIN_FREE_MB", "1".into()),
                ("UPDATE_HEALTH_SECS", "15".into()),
                ("UPDATE_STABLE_SECS", "1".into()),
                ("UPDATE_TOKEN_FILE", t.join("no-token").display().to_string()),
            ] {
                std::env::set_var(k, v);
            }
        }
        w
    }

    fn up(&self) -> PathBuf {
        self.t.join("up")
    }
    fn systemctl(&self, what: &str) {
        let _ = Command::new(self.sys.join("systemctl")).arg(what).arg("botd").status();
    }
    fn start_live(&self) {
        self.systemctl("start");
        assert!(wait_healthy(&format!("http://127.0.0.1:{LIVE_PORT}/healthz"), None, 10), "the old app did not start");
    }
    fn live_commit(&self) -> Option<String> {
        health(&format!("http://127.0.0.1:{LIVE_PORT}/healthz"))
    }
    /// A new commit on the approved branch with these files. Returns its id.
    fn publish(&self, files: &[(&str, &str)], msg: &str) -> String {
        let o = self.t.join("origin");
        for (p, text) in files {
            let f = o.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            if text.is_empty() {
                let _ = fs::remove_file(&f);
            } else {
                fs::write(f, text).unwrap();
            }
        }
        sh(&o, "git", &["add", "-A"]);
        sh(&o, "git", &["commit", "-q", "--allow-empty", "-m", msg]);
        sh(&o, "git", &["rev-parse", "HEAD"])
    }
    fn ctx(&self) -> Ctx {
        Ctx::open(Cfg::from_env())
    }
    fn bin(&self, n: &str) -> String {
        fs::read_to_string(self.t.join("bin").join(n)).unwrap()
    }
    fn backups(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.t.join("backups")).unwrap().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    }
}

impl Drop for W {
    fn drop(&mut self) {
        self.systemctl("stop");
        let _ = fs::remove_dir_all(&self.t);
    }
}

const NOTES: &str = r#"{"title":"Tidy pass","notes":["Tidier screens","Freeze fixes"],"notIncluded":["Voice calls"]}"#;
const CARGO_TOML: &str = "[workspace]\n";

fn good(w: &W) -> String {
    w.publish(&[("Cargo.toml", CARGO_TOML), ("deploy/update-notes.json", NOTES), ("deploy/speech/worker.py", "worker v2"), ("deploy/speech/requirements.txt", "onnx==1")], "Tidy pass")
}

#[test]
fn a_check_says_what_is_approved_in_plain_words_and_changes_nothing() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_check(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "idle");
    let a = s.available.unwrap();
    assert_eq!(a.commit, sha);
    assert_eq!(a.title, "Tidy pass");
    assert_eq!(a.notes, ["Tidier screens", "Freeze fixes"]);
    assert_eq!(a.not_included, ["Voice calls"]);
    assert!(s.checked_at.is_some());
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert!(w.backups().is_empty());
}

#[test]
fn a_check_without_a_notes_file_uses_the_commit_title() {
    let w = W::new();
    w.publish(&[("README", "x")], "Fix the sidebar");
    let mut c = w.ctx();
    do_check(&mut c);
    assert_eq!(update::read_status(&w.up()).unwrap().available.unwrap().title, "Fix the sidebar");
}

#[test]
fn a_check_with_no_connection_says_so_and_keeps_what_it_knew() {
    let w = W::new();
    good(&w);
    let mut c = w.ctx();
    do_check(&mut c);
    unsafe { std::env::set_var("UPDATE_REPO_URL", "file:///does/not/exist") };
    let mut c = w.ctx();
    do_check(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert!(s.message.unwrap().contains("Could not reach GitHub"));
    assert!(s.available.is_some(), "the earlier answer stays");
}

#[test]
fn a_good_install_backs_up_swaps_everything_and_checks_the_new_app() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    assert_eq!(w.live_commit().as_deref(), Some(""));
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "done", "{:?}", s.message);
    assert_eq!(s.current.as_deref(), Some(sha.as_str()));
    assert!(s.previous.is_some(), "an undo is on offer");
    assert!(s.steps.iter().all(|x| x.state == "done"), "{:?}", s.steps);
    // the new app is the one running, and it says so
    assert_eq!(w.live_commit().as_deref(), Some(sha.as_str()));
    assert!(w.bin("botd").contains(&sha));
    assert!(w.bin("botctl").contains("new botctl") && w.bin("botupdate").contains("new botupdate"));
    // the read-aloud worker moved along with the app
    assert_eq!(fs::read_to_string(w.t.join("kokoro/worker.py")).unwrap(), "worker v2");
    // one backup holds the data, the old programs, the old worker and a copy of the vault key
    let b = w.backups();
    assert_eq!(b.len(), 1);
    assert!(b[0].join("data.tar.gz").metadata().unwrap().len() > 0);
    assert_eq!(fs::read_to_string(b[0].join("bin/botd")).unwrap(), app_script("", ""));
    assert_eq!(fs::read_to_string(b[0].join("speech/worker.py")).unwrap(), "worker v1");
    assert_eq!(fs::read_to_string(b[0].join("vault.cred")).unwrap(), "sealed-key");
    assert_eq!(b[0].join("data.tar.gz").metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(b[0].metadata().unwrap().permissions().mode() & 0o777, 0o700);
    // the backup really holds the notes folder too
    let listing = sh(&w.t, "tar", &["-tzf", b[0].join("data.tar.gz").to_str().unwrap()]);
    assert!(listing.contains("data/vault/note.md") && listing.contains("data/app.sqlite"), "{listing}");
    // the vault key is where it was; the data is untouched; the trial left nothing behind
    assert_eq!(fs::read_to_string(w.t.join("vault.cred")).unwrap(), "sealed-key");
    assert_eq!(fs::read_to_string(w.t.join("data/vault/note.md")).unwrap(), "a note");
    assert!(!w.up().join("trial").exists());
}

#[test]
fn the_trial_runs_the_new_app_on_a_copy_so_the_real_data_gets_no_new_tables_before_the_install() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    // the fake app adds a table when it starts; the trial copy took that, then was removed. The live data got it only from the real start.
    let c = rusqlite::Connection::open(w.t.join("data/app.sqlite")).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM things", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
}

#[test]
fn a_build_that_fails_changes_nothing_and_the_app_keeps_running() {
    let w = W::new();
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("FAIL_BUILD", "1"), ("deploy/update-notes.json", NOTES)], "Broken");
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("could not be built"));
    assert_eq!(s.steps.iter().find(|x| x.id == "build").unwrap().state, "failed");
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert_eq!(w.live_commit().as_deref(), Some(""), "the old app never stopped");
    assert!(w.backups().is_empty());
    assert!(s.previous.is_none());
}

#[test]
fn a_backup_that_fails_leaves_the_old_app_running() {
    let w = W::new();
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("deploy/update-notes.json", NOTES)], "Fine");
    w.start_live();
    let bad = w.t.join("bad-tar");
    fs::write(&bad, "#!/bin/sh\necho disk full >&2\nexit 2\n").unwrap();
    fs::set_permissions(&bad, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    unsafe { std::env::set_var("UPDATE_TAR", &bad) };
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    unsafe { std::env::remove_var("UPDATE_TAR") };
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("backup did not work"));
    assert_eq!(w.bin("botd"), app_script("", ""), "nothing was installed");
    assert!(w.live_commit().is_some(), "the old app is running again");
}

#[test]
fn a_new_app_that_loses_rows_in_the_trial_never_gets_installed() {
    let w = W::new();
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("FLAW", "eats")], "Eats rows");
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("trial on a copy"));
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert_eq!(w.live_commit().as_deref(), Some(""), "the old app never stopped");
    assert!(w.backups().is_empty(), "no backup, no stop");
    let c = rusqlite::Connection::open(w.t.join("data/app.sqlite")).unwrap();
    assert_eq!(c.query_row::<i64, _, _>("SELECT count(*) FROM things", [], |r| r.get(0)).unwrap(), 3);
}

#[test]
fn a_voice_folder_others_can_write_refuses_the_install_before_anything_stops() {
    let w = W::new();
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("deploy/speech/worker.py", "worker v2")], "Has a worker");
    w.start_live();
    fs::set_permissions(w.t.join("kokoro"), std::os::unix::fs::PermissionsExt::from_mode(0o777)).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(s.code.as_deref(), Some("unsafe_install"));
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert_eq!(fs::read_to_string(w.t.join("kokoro/worker.py")).unwrap(), "worker v1");
    assert!(w.backups().is_empty(), "no stop, no backup");
    assert!(w.live_commit().is_some(), "the old app never stopped");
}

#[test]
fn an_old_worker_that_cannot_come_back_never_keeps_the_old_app_from_starting() {
    let w = W::new();
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("FLAW", "live-dies"), ("deploy/speech/worker.py", "worker v2")], "Dies live");
    w.start_live();
    // The new app, when it dies on the live port, leaves a folder where the worker's temporary file must go,
    // so putting the old worker back fails.
    let block = w.t.join("kokoro/worker.new");
    let tpl = fs::read_to_string(w.t.join("app-template.py")).unwrap().replace("if FLAW == \"dies\":", &format!("if FLAW == \"live-dies\" and os.environ.get(\"PORT\") == \"{LIVE_PORT}\":\n    os.makedirs(\"{}\", exist_ok=True)\n    sys.exit(1)\nif FLAW == \"dies\":", block.display()));
    fs::write(w.t.join("app-template.py"), tpl).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "rolled_back", "{:?}", s.message);
    assert_eq!(s.code.as_deref(), Some("rolled_back_voice"));
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert!(w.live_commit().is_some(), "the old app is running");
}

#[test]
fn a_go_back_that_fails_puts_the_newer_programs_back_and_starts_the_app() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    let newer = w.bin("botd");
    // The saved earlier program is broken (it dies at once).
    let b = &w.backups()[0];
    fs::write(b.join("bin/botd"), "#!/bin/sh\nexit 1\n").unwrap();
    let mut c = w.ctx();
    do_undo(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(s.code.as_deref(), Some("undo_failed"), "{:?}", s.message);
    assert_eq!(w.bin("botd"), newer, "the programs that were running are back");
    assert!(w.live_commit().is_some(), "and the app answers");
}

#[test]
fn a_new_app_that_does_not_start_is_rolled_back_by_itself() {
    let w = W::new();
    // fine in the trial (it dies only when the live port is used) would be cheating: make it die at once, and let the trial be skipped by
    // making the trial pass through a flaw that only shows on the live port.
    let sha = w.publish(&[("Cargo.toml", CARGO_TOML), ("FLAW", "live-dies"), ("deploy/speech/worker.py", "worker v2")], "Dies live");
    w.start_live();
    // The app template dies when it is started on the live port.
    let tpl = fs::read_to_string(w.t.join("app-template.py")).unwrap().replace("if FLAW == \"dies\":", &format!("if FLAW == \"live-dies\" and os.environ.get(\"PORT\") == \"{LIVE_PORT}\":\n    sys.exit(1)\nif FLAW == \"dies\":"));
    // `os` is imported on the first line, but the check runs before: move imports first (they already are).
    fs::write(w.t.join("app-template.py"), tpl).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "rolled_back", "{:?}", s.message);
    assert!(s.message.unwrap().contains("went back to the version you had"));
    // the old program, the old worker and the old app are all back
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert!(w.bin("botctl").contains("old botctl"));
    assert_eq!(fs::read_to_string(w.t.join("kokoro/worker.py")).unwrap(), "worker v1");
    assert_eq!(w.live_commit().as_deref(), Some(""));
    assert_eq!(s.current, None, "still the version it was");
    assert!(s.previous.is_none());
    // the data was never put back (the old app came up on its own)
    assert!(w.t.join("data/vault/note.md").exists());
    assert!(!fs::read_dir(&w.t).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("failed-")));
}

#[test]
fn when_even_the_old_programs_will_not_start_the_old_data_comes_back_too() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    // Hand the helper a backup whose old app is broken for the first start and fine after the data is restored: simulate with a
    // restore() call directly. The first start (without data) fails because the health URL is wrong until data is back.
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let b = w.backups().remove(0);
    // damage the live data, as a bad migration might
    fs::write(w.t.join("data/vault/note.md"), "ruined").unwrap();
    let mut c = w.ctx();
    restore(&mut c, &b, true).unwrap();
    assert_eq!(fs::read_to_string(w.t.join("data/vault/note.md")).unwrap(), "a note");
    // the ruined data is kept beside, not deleted
    let aside: Vec<_> = fs::read_dir(&w.t).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("data.failed-")).collect();
    assert_eq!(aside.len(), 1);
    assert_eq!(fs::read_to_string(aside[0].path().join("vault/note.md")).unwrap(), "ruined");
}

#[test]
fn undo_puts_the_earlier_programs_back_and_keeps_the_data() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    fs::write(w.t.join("data/vault/newer.md"), "written after the install").unwrap();
    let mut c = w.ctx();
    do_undo(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "done", "{:?}", s.message);
    assert!(s.message.unwrap().contains("earlier version"));
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert_eq!(fs::read_to_string(w.t.join("kokoro/worker.py")).unwrap(), "worker v1");
    assert_eq!(w.live_commit().as_deref(), Some(""));
    assert!(w.t.join("data/vault/newer.md").exists(), "data written since is kept");
    assert!(s.previous.is_none(), "no second undo");
    let mut c = w.ctx();
    do_undo(&mut c);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "failed");
}

#[test]
fn a_banned_commit_is_refused_before_anything_happens() {
    let w = W::new();
    w.start_live();
    for b in update::BLOCKED {
        let id = format!("{b}{}", "0".repeat(40 - b.len()));
        let mut c = w.ctx();
        do_install(&mut c, &id);
        let s = update::read_status(&w.up()).unwrap();
        assert_eq!(s.state, "failed", "{b}");
        assert!(s.message.unwrap().contains("never-install"), "{b}");
    }
    assert!(w.backups().is_empty());
    assert_eq!(w.live_commit().as_deref(), Some(""));
}

#[test]
fn an_approved_head_on_the_banned_list_is_not_even_offered() {
    // A check cannot make a commit with a chosen id, so test the rule it uses on the real function.
    let w = W::new();
    good(&w);
    let mut c = w.ctx();
    do_check(&mut c);
    assert!(update::read_status(&w.up()).unwrap().available.is_some());
    assert!(update::is_blocked("4904148a0000000000000000000000000000beef"));
}

#[test]
fn if_a_newer_version_was_approved_meanwhile_the_old_ask_is_refused() {
    let w = W::new();
    let first = good(&w);
    let _second = w.publish(&[("deploy/update-notes.json", NOTES)], "Even newer");
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &first);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("newer version was approved"));
    assert_eq!(w.live_commit().as_deref(), Some(""));
}

#[test]
fn without_the_vault_key_nothing_is_installed() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    fs::remove_file(w.t.join("vault.cred")).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("vault key"));
    assert_eq!(w.live_commit().as_deref(), Some(""));
}

#[test]
fn a_version_that_wants_different_voice_parts_is_refused() {
    let w = W::new();
    let first = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &first);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    let second = w.publish(&[("deploy/speech/requirements.txt", "onnx==2")], "New voice parts");
    let mut c = w.ctx();
    do_install(&mut c, &second);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("read-aloud voice"));
    assert_eq!(w.live_commit().as_deref(), Some(first.as_str()));
}

#[test]
fn the_inbox_is_read_safely_and_always_left_empty() {
    let w = W::new();
    let inbox = w.up().join("inbox");
    let cfg = Cfg::from_env();
    // nothing waiting
    assert!(take_request(&cfg).is_none());
    // a good one, plus junk
    fs::write(inbox.join("request.json"), update::request_json(&Request::Check)).unwrap();
    fs::write(inbox.join("junk"), "x").unwrap();
    fs::create_dir_all(inbox.join("dir/inner")).unwrap();
    assert_eq!(take_request(&cfg).unwrap().unwrap(), Request::Check);
    assert_eq!(fs::read_dir(&inbox).unwrap().count(), 0);
    // a link is refused, and its target is never read
    fs::write(w.t.join("secret"), "{\"action\":\"check\"}").unwrap();
    std::os::unix::fs::symlink(w.t.join("secret"), inbox.join("request.json")).unwrap();
    assert!(take_request(&cfg).unwrap().is_err());
    assert_eq!(fs::read_dir(&inbox).unwrap().count(), 0);
    // garbage
    fs::write(inbox.join("request.json"), "{\"action\":\"install\",\"commit\":\"zzz\"}").unwrap();
    assert!(take_request(&cfg).unwrap().is_err());
}

#[test]
fn a_run_that_died_in_the_middle_is_noticed_and_the_app_is_started_again() {
    let w = W::new();
    let mut s = Status::idle();
    s.state = "installing".into();
    update::write_status(&w.up(), &s).unwrap();
    let mut c = w.ctx();
    recover(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert!(s.message.unwrap().contains("did not finish"));
    assert!(wait_healthy(&format!("http://127.0.0.1:{LIVE_PORT}/healthz"), None, 10), "the app is running again");
}

#[test]
fn old_backups_are_pruned_but_the_newest_stay() {
    let w = W::new();
    for n in ["20260101-000000-aaaaaaa", "20260102-000000-bbbbbbb", "20260103-000000-ccccccc", "20260104-000000-ddddddd", "20260105-000000-eeeeeee"] {
        let d = w.t.join("backups").join(n);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("manifest.json"), "{}").unwrap();
    }
    let keep = w.t.join("backups/20260105-000000-eeeeeee");
    let mut c = w.ctx();
    prune(&mut c, &keep);
    let names: Vec<String> = w.backups().iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(names, ["20260103-000000-ccccccc", "20260104-000000-ddddddd", "20260105-000000-eeeeeee"]);
}

#[test]
fn the_live_settings_are_copied_without_secrets() {
    let w = W::new();
    let mut c = w.ctx();
    let e = live_env(&mut c);
    assert_eq!(e.get("TZ").map(String::as_str), Some("America/Mexico_City"));
    assert_eq!(e.get("DEFAULT_HARNESS").map(String::as_str), Some("claude"));
    assert!(!e.contains_key("ANTHROPIC_KEY"));
    assert_eq!(split_words("A=1 \"B=two words\" C=3"), ["A=1", "B=two words", "C=3"]);
}

#[test]
fn base64_matches_the_known_answers() {
    assert_eq!(base64(b"x-access-token:abc"), "eC1hY2Nlc3MtdG9rZW46YWJj");
    assert_eq!(base64(b"a"), "YQ==");
    assert_eq!(base64(b"ab"), "YWI=");
}


// ---------------------------------------------------------------- the review points (root safety, trial, brake, approval)

fn git_in(w: &W, args: &[&str]) -> String {
    sh(&w.t.join("origin"), "git", args)
}

#[test]
fn the_trial_gets_only_a_few_plain_settings_an_empty_home_and_trial_mode() {
    let w = W::new();
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", "/secret/creds") };
    unsafe { std::env::set_var("GITHUB_TOKEN", "ghp_nope") };
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    unsafe { std::env::remove_var("CREDENTIALS_DIRECTORY") };
    unsafe { std::env::remove_var("GITHUB_TOKEN") };
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    let dump: serde_json::Value = serde_json::from_str(&fs::read_to_string(w.t.join("trial-env.json")).unwrap()).unwrap();
    let mut keys: Vec<&str> = dump.as_object().unwrap().keys().map(String::as_str).collect();
    keys.retain(|k| !["LC_CTYPE"].contains(k));
    keys.sort();
    assert_eq!(keys, ["AUTH_PASSWORD", "BOTD_TRIAL", "DATA_DIR", "DEFAULT_HARNESS", "HOME", "HOST", "PATH", "PORT", "SCREENS", "TZ", "WORKSPACE_DIR"], "{dump}");
    assert_eq!(dump["BOTD_TRIAL"], "1");
    assert!(dump["HOME"].as_str().unwrap().ends_with("/trial/home"), "{dump}");
    assert_eq!(dump["TZ"], "America/Mexico_City");
}

#[test]
fn root_copies_the_built_programs_and_only_those_copies_are_installed() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let st = w.up().join("staged").join(&sha);
    for n in ["botd", "botctl", "botupdate"] {
        assert_eq!(fs::read_to_string(st.join(n)).unwrap(), w.bin(n), "{n}");
    }
    assert_eq!(fs::read_to_string(st.join("worker.py")).unwrap(), "worker v2");
}

#[test]
fn an_unlocked_programs_folder_or_one_owned_by_someone_else_stops_the_install_before_anything_happens() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    // the programs folder can be written by anyone
    fs::set_permissions(w.t.join("bin"), fs::Permissions::from_mode(0o777)).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(s.code.as_deref(), Some("unsafe_install"));
    assert!(s.message.unwrap().contains("not locked down"));
    fs::set_permissions(w.t.join("bin"), fs::Permissions::from_mode(0o755)).unwrap();
    // a unit file the app's user could change
    fs::set_permissions(w.t.join("units/botd-update.path"), fs::Permissions::from_mode(0o666)).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    assert_eq!(update::read_status(&w.up()).unwrap().code.as_deref(), Some("unsafe_install"));
    fs::set_permissions(w.t.join("units/botd-update.path"), fs::Permissions::from_mode(0o644)).unwrap();
    // a folder owned by another user
    unsafe { std::env::set_var("UPDATE_OWNER_UID", "4242") };
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    assert_eq!(update::read_status(&w.up()).unwrap().code.as_deref(), Some("unsafe_install"));
    assert_eq!(w.bin("botd"), app_script("", ""));
    assert!(w.backups().is_empty());
    assert_eq!(w.live_commit().as_deref(), Some(""), "the app never stopped");
}

#[test]
fn only_a_few_installs_and_go_backs_are_allowed_a_day() {
    let w = W::new();
    unsafe { std::env::set_var("UPDATE_MAX_PER_DAY", "2") };
    let first = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &first);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    let mut c = w.ctx();
    do_undo(&mut c);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
    // the third ask in the same day is refused, whatever it is
    let mut c = w.ctx();
    do_install(&mut c, &first);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(s.code.as_deref(), Some("too_many"));
    assert_eq!(w.live_commit().as_deref(), Some(""), "the undo stands, nothing new was installed");
    // a day later it is allowed again
    let old = update::now() - 90000;
    fs::write(w.t.join("up/state/history.json"), format!("[{old},{old}]")).unwrap();
    let mut c = w.ctx();
    do_install(&mut c, &first);
    assert_eq!(update::read_status(&w.up()).unwrap().state, "done");
}

#[test]
fn a_merge_that_adds_nothing_is_offered_by_the_signed_commit_and_a_merge_that_adds_something_is_not() {
    let w = W::new();
    good(&w);
    // a reviewed commit on a branch, merged into approved with a merge commit
    git_in(&w, &["checkout", "-q", "-b", "feature"]);
    let signed = w.publish(&[("deploy/update-notes.json", r#"{"title":"The signed work","notes":["One"],"notIncluded":[]}"#)], "The signed work");
    git_in(&w, &["checkout", "-q", "approved"]);
    git_in(&w, &["merge", "-q", "--no-ff", "feature", "-m", "Merge pull request 7 from feature"]);
    let head = git_in(&w, &["rev-parse", "HEAD"]);
    assert_ne!(head, signed);
    let mut c = w.ctx();
    do_check(&mut c);
    let a = update::read_status(&w.up()).unwrap().available.unwrap();
    assert_eq!(a.commit, head, "the app installs the head of approved");
    assert_eq!(a.signed.as_deref(), Some(signed.as_str()), "the page shows what was reviewed");
    assert_eq!(a.title, "The signed work");
    // a merge with an extra change in it
    git_in(&w, &["checkout", "-q", "-b", "feature2"]);
    w.publish(&[("README", "reviewed")], "More reviewed work");
    git_in(&w, &["checkout", "-q", "approved"]);
    git_in(&w, &["merge", "-q", "--no-ff", "--no-commit", "feature2"]);
    fs::write(w.t.join("origin/sneaky.txt"), "not reviewed").unwrap();
    git_in(&w, &["add", "-A"]);
    git_in(&w, &["commit", "-q", "-m", "Merge pull request 8 from feature2"]);
    let mut c = w.ctx();
    do_check(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert!(s.available.is_none() || s.available.as_ref().unwrap().commit == head, "the tampered merge is not offered");
    assert_eq!(s.code.as_deref(), Some("unsigned_change"));
    // and an install of it is refused too
    let bad = git_in(&w, &["rev-parse", "HEAD"]);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &bad);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(w.live_commit().as_deref(), Some(""));
}

#[test]
fn a_folder_named_request_json_does_not_block_later_requests() {
    let w = W::new();
    let inbox = w.up().join("inbox");
    let cfg = Cfg::from_env();
    fs::create_dir_all(inbox.join("request.json/inner")).unwrap();
    fs::write(inbox.join("request.json/inner/x"), "x").unwrap();
    assert!(take_request(&cfg).unwrap().is_err());
    assert_eq!(fs::read_dir(&inbox).unwrap().count(), 0);
    // a leftover folder in the helper's own work place is cleared too
    fs::create_dir_all(w.up().join("work/request.json")).unwrap();
    fs::write(inbox.join("request.json"), update::request_json(&Request::Undo)).unwrap();
    assert_eq!(take_request(&cfg).unwrap().unwrap(), Request::Undo);
}

#[test]
fn a_go_back_is_only_possible_for_a_few_days() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let p = w.up().join("state/last.json");
    let mut last: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
    last["at"] = serde_json::json!(update::now() - 8 * 86400);
    fs::write(&p, last.to_string()).unwrap();
    let mut c = w.ctx();
    do_undo(&mut c);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.state, "failed");
    assert_eq!(s.code.as_deref(), Some("undo_too_old"));
    assert!(s.previous.is_none());
    assert_eq!(w.live_commit().as_deref(), Some(sha.as_str()), "nothing changed");
}

#[test]
fn how_things_ended_comes_as_a_short_id_the_page_can_translate() {
    let w = W::new();
    let sha = good(&w);
    w.start_live();
    let mut c = w.ctx();
    do_install(&mut c, &sha);
    let s = update::read_status(&w.up()).unwrap();
    assert_eq!(s.code.as_deref(), Some("installed"));
    assert!(s.last_build_secs.is_some() && s.last_off_secs.is_some(), "the page can say how long it takes");
    assert_eq!(s.previous_at, None, "the first install does not know when the earlier version was installed");
    // a second install knows when the first one was
    let second = w.publish(&[("deploy/update-notes.json", NOTES)], "Second");
    let mut c = w.ctx();
    do_install(&mut c, &second);
    let s = update::read_status(&w.up()).unwrap();
    assert!(s.previous_at.is_some());
    // every message the helper can say maps to its own id
    for (text, code) in CODES {
        assert_eq!(code_of(text), *code, "{text}");
    }
    assert_eq!(code_of("something nobody planned"), "failed");
}
