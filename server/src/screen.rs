//! Each Bot's screen: a virtual display (Xvfb) with a desktop (`bot-desktop`: wallpaper,
//! icons, a taskbar with a Start menu, a file manager; plain Openbox if it isn't installed)
//! and its own D-Bus session (agent-desktop reads apps through it), streamed to the web
//! app by voxl. Started on first use, stopped when idle. Off when Xvfb isn't installed.
//! A screen is a work surface, not a security boundary: every Bot runs as one user.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

pub struct Screens {
    max: u16,
    idle: Duration,
    /// Display numbers are base+slot; voxl ports are 6800+base+slot (6901, 6902, ...).
    base: u16,
    size: String,
    run_dir: PathBuf,
    /// Bots' private data (`DATA_DIR/bots`): each desktop keeps its settings and Trash there.
    bots_dir: PathBuf,
    /// The folder all Bots share (`WORKSPACE_DIR`). Each Bot's own folder is in `Bots/<name>`.
    workspace: PathBuf,
    live: Mutex<HashMap<String, Screen>>,
}

struct Screen {
    slot: u16,
    display_num: u16,
    orientation: String,
    size: String,
    token: String,
    used: Instant,
    home: PathBuf,
    procs: Vec<Child>,
}

/// Why a Bot screen request did not return a live display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenErr {
    AllBusy,
    StartFailed(String),
}

/// What a Bot run and the web app need to reach a screen.
pub struct Info {
    pub display: String,
    pub bus: String,
    pub port: u16,
    pub token: String,
    pub orientation: String,
    pub size: String,
    /// The Bot's own folder: Desktop, Downloads, Documents, Projects.
    pub home: PathBuf,
}

/// A Bot's own folder in the shared workspace, named after it so it is easy to find.
pub fn bot_home(workspace: &Path, name: &str) -> PathBuf {
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).collect();
    let clean = clean.trim().trim_start_matches('.');
    workspace.join("Bots").join(if clean.is_empty() { "Bot" } else { clean })
}

/// Creates the Bot's folders. The browser saves downloads into `Downloads`.
pub fn make_home(home: &Path) {
    for d in ["Desktop", "Downloads", "Documents", "Projects"] {
        let _ = std::fs::create_dir_all(home.join(d));
    }
}

pub fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

fn spawn(cmd: &mut Command) -> std::io::Result<Child> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).spawn()
}

/// The agent-browser session that belongs to a Bot.
pub fn browser_session(bot_id: &str) -> String {
    format!("bot-{bot_id}")
}

impl Screens {
    pub fn from_env(data_dir: &Path, workspace: &Path) -> Option<Screens> {
        let run_dir = data_dir.join("screens");
        let num = |k: &str, d: u64| crate::env(k, &d.to_string()).parse::<u64>().unwrap_or(d);
        if crate::env("SCREENS", "on") == "off" || !on_path("Xvfb") || !on_path("openbox") {
            return None;
        }
        std::fs::create_dir_all(&run_dir).ok()?;
        Some(Screens {
            max: num("MAX_SCREENS", 10).clamp(1, 50) as u16,
            idle: Duration::from_secs(60 * num("SCREEN_IDLE_MINUTES", 10)),
            base: num("SCREEN_BASE", 100).clamp(1, 1000) as u16,
            size: crate::env("SCREEN_SIZE", "1280x800"),
            run_dir,
            bots_dir: data_dir.join("bots"),
            workspace: workspace.to_path_buf(),
            live: Mutex::default(),
        })
    }

    fn info(&self, s: &Screen) -> Info {
        let n = s.display_num;
        Info {
            display: format!(":{n}"),
            bus: format!("unix:path={}", self.run_dir.join(format!("bus-{n}")).display()),
            port: 6800 + n,
            token: s.token.clone(),
            orientation: s.orientation.clone(),
            size: s.size.clone(),
            home: s.home.clone(),
        }
    }

    fn size_for(&self, orientation: &str) -> String {
        if orientation == "portrait" {
            let (w, h) = self.size.split_once('x').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((1280, 800));
            let long = w.max(h).clamp(960, 1600);
            let short = (((long * 9) / 16) & !1).clamp(480, 900);
            format!("{short}x{long}")
        } else {
            self.size.clone()
        }
    }

    /// The Bot's screen, started if needed. Preserves its active orientation when already running.
    pub async fn ensure(&self, bot_id: &str, name: &str, busy: impl Fn(&str) -> bool) -> Option<Info> {
        self.ensure_oriented(bot_id, name, None, false, busy).await.ok()
    }

    /// The Bot's screen in the requested orientation (`"portrait"` or `"landscape"`).
    /// When `force_reorient` is false, any running display for this Bot is kept as-is.
    pub async fn ensure_oriented(&self, bot_id: &str, name: &str, orientation: Option<&str>, force_reorient: bool, busy: impl Fn(&str) -> bool) -> Result<Info, ScreenErr> {
        let want = match orientation.map(str::trim) {
            Some("portrait") => Some("portrait"),
            Some("landscape") => Some("landscape"),
            _ => None,
        };
        let (crashed, reorient, evicted, missing_slot) = {
            let mut live = self.live.lock().await;
            let mut crashed = None;
            let mut reorient = None;
            if let Some(s) = live.get_mut(bot_id) {
                if s.procs.iter_mut().all(|c| matches!(c.try_wait(), Ok(None))) {
                    if !force_reorient || want.is_none_or(|o| o == s.orientation) {
                        s.used = Instant::now();
                        return Ok(self.info(s));
                    }
                    reorient = live.remove(bot_id);
                } else {
                    crashed = live.remove(bot_id); // something crashed: start over
                }
            }
            let mut evicted = None;
            let mut no_slot = false;
            if crashed.is_none() && reorient.is_none() && live.len() >= self.max as usize {
                if let Some(victim) = live.iter().filter(|(id, _)| !busy(id)).min_by_key(|(_, s)| s.used).map(|(id, _)| id.clone()) {
                    evicted = live.remove(&victim).map(|s| (victim, s));
                } else {
                    no_slot = true;
                }
            }
            (crashed, reorient, evicted, no_slot)
        };
        if let Some(s) = crashed {
            stop(bot_id, s).await;
        }
        if let Some(s) = reorient {
            stop(bot_id, s).await;
        }
        if let Some((victim, s)) = evicted {
            stop(&victim, s).await;
        }
        if missing_slot {
            return Err(ScreenErr::AllBusy);
        }

        let orient = want.unwrap_or("landscape");
        let (slot, used_displays) = {
            let mut live = self.live.lock().await;
            if let Some(s) = live.get_mut(bot_id) {
                if s.procs.iter_mut().all(|c| matches!(c.try_wait(), Ok(None))) && (!force_reorient || s.orientation == orient) {
                    s.used = Instant::now();
                    return Ok(self.info(s));
                }
            }
            if live.len() >= self.max as usize {
                return Err(ScreenErr::AllBusy);
            }
            let slot = (1..=self.max).find(|n| live.values().all(|s| s.slot != *n)).ok_or(ScreenErr::AllBusy)?;
            let used: Vec<u16> = live.values().map(|s| s.display_num).collect();
            (slot, used)
        };

        match self.start(slot, &used_displays, bot_id, name, orient).await {
            Ok(s) => {
                let mut live = self.live.lock().await;
                if let Some(existing) = live.get(bot_id) {
                    let info = self.info(existing);
                    drop(live);
                    stop(bot_id, s).await;
                    return Ok(info);
                }
                let info = self.info(&s);
                live.insert(bot_id.to_string(), s);
                Ok(info)
            }
            Err(e) => {
                eprintln!("Screen {slot} failed to start: {e}");
                Err(ScreenErr::StartFailed(e.to_string()))
            }
        }
    }

    async fn start(&self, slot: u16, used_displays: &[u16], bot_id: &str, name: &str, orientation: &str) -> std::io::Result<Screen> {
        let token: String = crate::random_bytes(16).iter().map(|x| format!("{x:02x}")).collect();
        let home = bot_home(&self.workspace, name);
        make_home(&home);
        let size = self.size_for(orientation);

        let mut picked: Option<(u16, Child)> = None;
        let mut last_err = "No free X display available".to_string();
        for off in 0..40u16 {
            let cand = self.base + slot + off;
            if used_displays.contains(&cand) || !clear_x11_files(cand) {
                last_err = format!("Display :{cand} locked by another process");
                continue;
            }
            let disp = format!(":{cand}");
            let sock = PathBuf::from(format!("/tmp/.X11-unix/X{cand}"));
            let mut xvfb = match spawn(Command::new("Xvfb").args([&disp, "-screen", "0", &format!("{size}x24"), "-nolisten", "tcp"])) {
                Ok(c) => c,
                Err(e) => {
                    last_err = format!("Failed to spawn Xvfb :{cand}: {e}");
                    continue;
                }
            };
            let mut ready = false;
            for _ in 0..50 {
                if matches!(xvfb.try_wait(), Ok(Some(_))) {
                    break;
                }
                if sock.exists() {
                    ready = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if ready && sock.exists() {
                picked = Some((cand, xvfb));
                break;
            }
            let _ = xvfb.kill().await;
            let _ = xvfb.wait().await;
            let _ = std::fs::remove_file(format!("/tmp/.X{cand}-lock"));
            let _ = std::fs::remove_file(&sock);
            last_err = format!("Xvfb :{cand} could not open its display");
        }
        let (n, xvfb) = picked.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::AddrInUse, last_err))?;
        let mut s = Screen { slot, display_num: n, orientation: orientation.to_string(), size: size.clone(), token, used: Instant::now(), home: home.clone(), procs: vec![xvfb] };
        let info = self.info(&s);
        let Info { display, bus, port, .. } = self.info(&s);

        let bus_path = self.run_dir.join(format!("bus-{n}"));
        let _ = std::fs::remove_file(&bus_path);
        s.procs.push(spawn(Command::new("dbus-daemon").args(["--session", "--nofork", &format!("--address={bus}")]))?);
        if on_path("bot-desktop") {
            // A desktop like a laptop's: wallpaper, folder icons, a taskbar with a Start menu, a
            // file manager. It carries the Bot's browser settings, so "Web browser" opens its Chrome.
            let bot_dir = self.bots_dir.join(bot_id);
            s.procs.push(spawn(
                Command::new("bot-desktop")
                    .envs(bot_env(&info, bot_id, &bot_dir))
                    .env("BOT_NAME", name)
                    .env("BOT_HOME", &home)
                    .env("BOT_SHARED", &self.workspace)
                    .env("DESKTOP_CONF", bot_dir.join("desktop")),
            )?);
        } else {
            s.procs.push(spawn(Command::new("openbox").env("DISPLAY", &display).env("DBUS_SESSION_BUS_ADDRESS", &bus))?);
        }
        // Older installs: a small taskbar (open windows and a clock), so the user can switch windows.
        if !on_path("bot-desktop") && on_path("tint2") {
            let mut panel = Command::new("tint2");
            let cfg = crate::env("SCREEN_PANEL_CONFIG", "/opt/computer/share/tint2rc");
            if Path::new(&cfg).is_file() {
                panel.args(["-c", &cfg]);
            }
            s.procs.push(spawn(panel.env("DISPLAY", &display).env("DBUS_SESSION_BUS_ADDRESS", &bus))?);
        }
        if on_path("voxl") {
            // voxl's own token login guards the stream; the proxy in front adds HTTPS.
            s.procs.push(spawn(
                Command::new("voxl")
                    .args(["--addr", "127.0.0.1", "--port", &port.to_string(), "--allowed-hosts", "*"])
                    .args(["--audio-enabled", "false", "--file-transfers", "none", "--enable-clipboard", "true"])
                    .env("DISPLAY", &display)
                    .env("VOXL_PASSWORD", &s.token),
            )?);
        }
        Ok(s)
    }

    /// The Bot's screen if it is running. Never starts one.
    pub async fn current(&self, bot_id: &str) -> Option<Info> {
        self.live.lock().await.get(bot_id).map(|s| self.info(s))
    }

    /// Stops screens that nobody used for a while.
    pub async fn reap(&self, busy: impl Fn(&str) -> bool) {
        let victims: Vec<(String, Screen)> = {
            let mut live = self.live.lock().await;
            let idle: Vec<String> = live.iter().filter(|(id, s)| !busy(id) && s.used.elapsed() > self.idle).map(|(id, _)| id.clone()).collect();
            idle.into_iter().filter_map(|id| live.remove(&id).map(|s| (id, s))).collect()
        };
        for (id, s) in victims {
            stop(&id, s).await;
        }
    }

    pub async fn remove(&self, bot_id: &str) {
        let s = self.live.lock().await.remove(bot_id);
        if let Some(s) = s {
            stop(bot_id, s).await;
        }
    }
}

/// Removes stale Xvfb lock/socket files we own; returns false if a foreign user still owns them.
fn clear_x11_files(n: u16) -> bool {
    for path in [PathBuf::from(format!("/tmp/.X{n}-lock")), PathBuf::from(format!("/tmp/.X11-unix/X{n}"))] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    true
}

/// Closes the Bot's browser cleanly (so its profile saves), then kills the screen.
async fn stop(bot_id: &str, s: Screen) {
    if on_path("agent-browser") {
        let close = Command::new("agent-browser").args(["--session", &browser_session(bot_id), "close"]).stdin(Stdio::null()).output();
        let _ = tokio::time::timeout(Duration::from_secs(10), close).await;
    }
    drop(s); // kill_on_drop stops Xvfb, D-Bus, Openbox, and voxl
}

/// Google Chrome, if installed from Google's repository (install-computer.sh does).
pub fn chrome_path() -> Option<String> {
    ["/usr/bin/google-chrome-stable", "/opt/google/chrome/chrome"].iter().find(|p| Path::new(p).is_file()).map(|p| p.to_string())
}

/// Environment for a Bot's harness, so its tools draw on its own screen and keep
/// their own browser profile (sign-ins persist).
pub fn bot_env(info: &Info, bot_id: &str, bot_dir: &Path) -> HashMap<String, String> {
    let profile = bot_dir.join("browser");
    let mut env = HashMap::from([
        ("DISPLAY".into(), info.display.clone()),
        ("DBUS_SESSION_BUS_ADDRESS".into(), info.bus.clone()),
        ("AGENT_BROWSER_SESSION".into(), browser_session(bot_id)),
        ("AGENT_BROWSER_PROFILE".into(), profile.display().to_string()),
        ("AGENT_BROWSER_HEADED".into(), "1".into()),
        ("AGENT_BROWSER_NO_XVFB".into(), "1".into()),
        // One password store for every Chrome, so saved cookies stay readable if the browser changes.
        ("AGENT_BROWSER_ARGS".into(), "--start-maximized,--password-store=basic,--hide-crash-restore-bubble".into()),
        // Downloads land where the user can see them: the Bot's Downloads folder.
        ("AGENT_BROWSER_DOWNLOAD_PATH".into(), info.home.join("Downloads").display().to_string()),
        // Lets agent-desktop read GTK, Qt, and Chromium apps on this screen.
        ("QT_ACCESSIBILITY".into(), "1".into()),
        ("ACCESSIBILITY_ENABLED".into(), "1".into()),
    ]);
    // Regular Google Chrome when installed, not Chrome for Testing (which shows a warning banner).
    if let Some(chrome) = chrome_path() {
        env.insert("AGENT_BROWSER_EXECUTABLE_PATH".into(), chrome);
    }
    env
}

#[cfg(test)]
mod tests {
    use super::{ScreenErr, Screens};
    use std::path::PathBuf;
    use std::time::Duration;
    use tokio::sync::Mutex;

    #[test]
    fn portrait_size_is_9_16_for_default_desktop() {
        let screens = Screens {
            max: 10,
            idle: Duration::from_secs(60),
            base: 100,
            size: "1280x800".into(),
            run_dir: PathBuf::from("/tmp"),
            bots_dir: PathBuf::from("/tmp"),
            workspace: PathBuf::from("/tmp"),
            live: Mutex::default(),
        };
        assert_eq!(screens.size_for("portrait"), "720x1280");
        assert_eq!(screens.size_for("landscape"), "1280x800");
        assert_ne!(ScreenErr::AllBusy, ScreenErr::StartFailed("x".into()));
    }
}
