//! Trial mode (`BOTD_TRIAL=1`) is what the Install button uses to try a new version on a copy of the data. The new app must open the
//! data, run its database step and answer /healthz, and do nothing else: queued messages must not run and due routines must not fire,
//! or Bot work would happen twice. A control run without trial mode proves this test can see such work.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn health_body(port: u16) -> Option<String> {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.write_all(b"GET /healthz HTTP/1.0\r\n\r\n");
    let mut b = String::new();
    let _ = s.read_to_string(&mut b);
    let body = b.split_once("\r\n\r\n").or_else(|| b.split_once("\n\n")).map(|x| x.1)?;
    Some(body.to_string())
}

fn health(port: u16) -> bool {
    health_body(port).is_some_and(|b| b.contains("\"ok\":true"))
}

struct World {
    dir: PathBuf,
    bin: PathBuf,
}

impl World {
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("trial-mode-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/fake-claude");
        std::os::unix::fs::symlink(fake.canonicalize().unwrap(), dir.join("bin/claude")).unwrap();
        World { bin: dir.join("bin"), dir }
    }

    fn start(&self, data: &Path, trial: bool) -> (Child, u16) {
        let port = free_port();
        std::fs::create_dir_all(self.dir.join("work")).unwrap();
        let mut c = Command::new(env!("CARGO_BIN_EXE_botd"));
        c.env_clear()
            .env("PATH", format!("{}:{}", self.bin.display(), std::env::var("PATH").unwrap_or_default()))
            .env("HOME", &self.dir)
            .env("HOST", "127.0.0.1")
            .env("PORT", port.to_string())
            .env("AUTH_PASSWORD", "t")
            .env("DATA_DIR", data)
            .env("WORKSPACE_DIR", self.dir.join("work"))
            .env("SCREENS", "off")
            .env("TZ", "UTC")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if trial {
            c.env("BOTD_TRIAL", "1");
        }
        let child = c.spawn().unwrap();
        let t0 = Instant::now();
        while !health(port) {
            assert!(t0.elapsed() < Duration::from_secs(30), "the app did not start");
            std::thread::sleep(Duration::from_millis(200));
        }
        (child, port)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stop(mut c: Child) {
    let _ = c.kill();
    let _ = c.wait();
}

/// (queued message status, routine last_run_at) after `wait` seconds.
fn watch(data: &Path, wait: u64) -> (String, Option<i64>) {
    std::thread::sleep(Duration::from_secs(wait));
    let c = rusqlite::Connection::open_with_flags(data.join("app.sqlite"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let status: String = c.query_row("SELECT status FROM messages WHERE text = 'queued before the trial'", [], |r| r.get(0)).unwrap();
    let ran: Option<i64> = c.query_row("SELECT last_run_at FROM routines WHERE name = 'due now'", [], |r| r.get(0)).unwrap();
    (status, ran)
}

/// A data folder with one Bot, one queued message and one routine that is due every minute.
fn seeded(w: &World) -> PathBuf {
    let data = w.dir.join("seed");
    std::fs::create_dir_all(&data).unwrap();
    let (c, _) = w.start(&data, false);
    stop(c);
    let db = rusqlite::Connection::open(data.join("app.sqlite")).unwrap();
    let bot: String = db.query_row("SELECT id FROM bots LIMIT 1", [], |r| r.get(0)).unwrap();
    db.execute("INSERT INTO messages (bot_id, role, text, status, created_at) VALUES (?, 'user', 'queued before the trial', 'queued', 1)", [&bot]).unwrap();
    db.execute("INSERT INTO routines (id, bot_id, name, cron, instruction, enabled, created_at) VALUES ('r1', ?, 'due now', '* * * * *', 'do it', 1, 1)", [&bot]).unwrap();
    drop(db);
    data
}

fn copy_of(w: &World, seed: &Path, name: &str) -> PathBuf {
    let to = w.dir.join(name);
    std::fs::create_dir_all(&to).unwrap();
    std::fs::copy(seed.join("app.sqlite"), to.join("app.sqlite")).unwrap();
    to
}

#[test]
fn without_trial_mode_queued_work_and_due_routines_run() {
    let w = World::new("control");
    let seed = seeded(&w);
    let data = copy_of(&w, &seed, "live");
    let (c, _) = w.start(&data, false);
    let (status, ran) = watch(&data, 20);
    stop(c);
    assert_ne!(status, "queued", "the queued message should have started");
    assert!(ran.is_some(), "the routine that is due should have fired");
}

#[test]
fn in_trial_mode_the_app_answers_but_runs_no_queued_work_and_no_routines() {
    let w = World::new("trial");
    let seed = seeded(&w);
    let data = copy_of(&w, &seed, "copy");
    let (c, port) = w.start(&data, true);
    let body = health_body(port).expect("/healthz body");
    let v: serde_json::Value = serde_json::from_str(&body).expect("valid /healthz JSON");
    assert_eq!(v["ok"], true);
    let commit = v["commit"].as_str().expect("commit in /healthz");
    assert!(commit.len() == 40 && commit.bytes().all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x)), "invalid commit in /healthz: {commit}");
    let (status, ran) = watch(&data, 20);
    stop(c);
    assert_eq!(status, "queued", "a queued message must not run in trial mode");
    assert_eq!(ran, None, "a due routine must not fire in trial mode");
}
