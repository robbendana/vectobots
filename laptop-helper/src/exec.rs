//! Does one command from the server on the computer, with the safety checks.
//! Every refusal is a plain sentence the Bot (and the user) can read.

use crate::config::Config;
use crate::guard;
use crate::image::{base64, Frame};
use crate::keys;
use crate::platform::{Platform, Win};
use serde_json::{json, Value};
use std::cell::Cell;

/// Widest picture sent to the Bot. Smaller pictures cost the Bot less.
const MAX_WIDTH: u32 = 1280;

pub struct Exec<'a> {
    pub p: &'a dyn Platform,
    pub cfg: &'a Config,
    /// Screen pixels per picture pixel, from the last screenshot (0 until one is taken).
    scale: Cell<f64>,
}

impl<'a> Exec<'a> {
    pub fn new(p: &'a dyn Platform, cfg: &'a Config) -> Exec<'a> {
        Exec { p, cfg, scale: Cell::new(0.0) }
    }

    fn is_protected(&self, w: &Win) -> bool {
        guard::why(&w.title, &w.exe, &w.class, &self.cfg.protected, self.cfg.see_all).is_some()
    }

    /// Is any protected window under this screen point? Every window is checked, not only the top one, so an
    /// invisible overlay on top of a protected window doesn't hide it.
    fn protected_at(&self, wins: &[Win], x: i32, y: i32) -> bool {
        wins.iter().any(|w| x >= w.rect.0 && x < w.rect.2 && y >= w.rect.1 && y < w.rect.3 && self.is_protected(w))
    }

    /// Picture pixels to screen pixels, and a check that the point is not in a protected window.
    fn target(&self, x: i64, y: i64) -> Result<(i32, i32), String> {
        let s = self.scale.get();
        if s <= 0.0 {
            return Err("Take a screenshot first: x and y are pixels of the last screenshot.".into());
        }
        let (sx, sy) = ((x as f64 * s).round() as i32, (y as f64 * s).round() as i32);
        let wins = self.p.windows();
        if self.protected_at(&wins, sx, sy) {
            return Err("That window is protected (passwords, the Vault, banking or a sign-in). It was not touched. Ask the user to do that part.".into());
        }
        Ok((sx, sy))
    }

    /// Typing and keys go to the window in front.
    fn front_ok(&self) -> Result<(), String> {
        let wins = self.p.windows();
        if wins.iter().any(|w| w.foreground && self.is_protected(w)) {
            return Err("The window in front is protected (passwords, the Vault, banking or a sign-in). Nothing was typed. Ask the user to do that part.".into());
        }
        Ok(())
    }

    /// Runs one command. Ok is text for the Bot (plus optional picture fields); Err is a refusal or failure.
    pub fn run(&self, action: &str, a: &Value) -> Result<Value, String> {
        let n = |k: &str| a[k].as_i64().ok_or_else(|| format!("{k} is needed"));
        let text = |s: String| Ok(json!({ "text": s }));
        match action {
            "status" => {
                let f = self.p.capture().map(|f| (f.w, f.h)).unwrap_or((0, 0));
                text(format!("Connected. The screen is {} by {} pixels.", f.0, f.1))
            }
            "screenshot" => {
                // The list first: a window that closes while the picture is taken is still blacked out.
                let wins = self.p.windows();
                let mut f = self.p.capture()?;
                for w in wins.iter().filter(|w| self.is_protected(w)) {
                    f.black_out(w.rect.0, w.rect.1, w.rect.2, w.rect.3);
                }
                let small: Frame = f.shrink(MAX_WIDTH);
                self.scale.set(f.w as f64 / small.w as f64);
                let mut hidden: Vec<String> = wins.iter().filter(|w| self.is_protected(w)).map(|w| w.exe.clone()).collect();
                hidden.sort();
                hidden.dedup();
                let version = format!(" Helper {}, see-all {}.", env!("CARGO_PKG_VERSION"), if self.cfg.see_all { "on" } else { "off" });
                let note = if hidden.is_empty() { String::new() } else { format!(" Protected windows are blacked out (programs: {}).", hidden.join(", ")) };
                let note = format!("{note}{version}");
                Ok(json!({ "text": format!("The picture is {} by {} pixels.{note}", small.w, small.h), "png": base64(&small.png()?) }))
            }
            "windows" => {
                let list: Vec<String> = self
                    .p
                    .windows()
                    .iter()
                    .filter(|w| !w.title.trim().is_empty())
                    .map(|w| if self.is_protected(w) { "(protected window)".to_string() } else { format!("{} [{}]{}", w.title, w.exe, if w.foreground { " (in front)" } else { "" }) })
                    .collect();
                text(if list.is_empty() { "No windows are open.".into() } else { list.join("\n") })
            }
            "move" | "click" => {
                let (sx, sy) = self.target(n("x")?, n("y")?)?;
                if action == "move" {
                    self.p.move_to(sx, sy);
                    return text(format!("Moved to ({}, {}).", a["x"], a["y"]));
                }
                self.p.click(sx, sy, a["button"].as_str().unwrap_or("left"));
                text(format!("Clicked ({}, {}). Take a new screenshot to see the result.", a["x"], a["y"]))
            }
            "scroll" => {
                let (sx, sy) = self.target(n("x")?, n("y")?)?;
                self.p.scroll(sx, sy, n("amount")? as i32);
                text("Scrolled.".into())
            }
            "type" => {
                self.front_ok()?;
                let t = a["text"].as_str().ok_or("text is needed")?;
                if t.chars().count() > 500 || t.contains(['\n', '\r', '\t']) {
                    return Err("Text must be up to 500 characters with no new lines or tabs. Use the key action for enter and tab.".into());
                }
                self.p.type_text(t);
                text(format!("Typed {} characters.", t.chars().count()))
            }
            "key" => {
                self.front_ok()?;
                let combo = keys::parse(a["key"].as_str().ok_or("key is needed")?)?;
                self.p.key(&combo);
                text("Pressed.".into())
            }
            "open" => {
                let want = a["app"].as_str().ok_or("app is needed")?.trim().to_lowercase();
                let Some(cmd) = self.cfg.apps.iter().find(|(k, _)| k.to_lowercase() == want).map(|(_, v)| v.clone()) else {
                    let names: Vec<&str> = self.cfg.apps.keys().map(String::as_str).collect();
                    return Err(format!("{want} is not on the helper's app list. The list is: {}. The user can add apps in the helper's config file.", names.join(", ")));
                };
                self.p.open(&cmd)?;
                text(format!("Opened {want}. Take a screenshot to see it."))
            }
            _ => Err(format!("Unknown action \"{action}\".")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;

    fn win(title: &str, exe: &str, rect: (i32, i32, i32, i32), fg: bool) -> Win {
        Win { title: title.into(), exe: exe.into(), class: String::new(), rect, foreground: fg }
    }

    fn setup() -> (Fake, Config) {
        let wins = vec![
            win("Notes - Notepad", "notepad.exe", (0, 0, 1280, 1440), true),
            win("VectoBots - Vault", "chrome.exe", (1280, 0, 2560, 1440), false),
        ];
        (Fake::new(wins), Config { apps: [("notepad".to_string(), "notepad.exe".to_string())].into(), ..Default::default() })
    }

    #[test]
    fn click_needs_a_screenshot_first_and_maps_coordinates() {
        let (p, cfg) = setup();
        let e = Exec::new(&p, &cfg);
        assert!(e.run("click", &json!({ "x": 10, "y": 10 })).is_err());
        let shot = e.run("screenshot", &json!({})).unwrap();
        assert!(shot["png"].as_str().unwrap().len() > 100);
        // 2560 wide screen shown at 1280: picture (100, 50) is screen (200, 100).
        e.run("click", &json!({ "x": 100, "y": 50 })).unwrap();
        assert_eq!(p.calls(), vec!["click 200 100 left"]);
    }

    #[test]
    fn protected_windows_are_not_touched() {
        let (p, cfg) = setup();
        let e = Exec::new(&p, &cfg);
        e.run("screenshot", &json!({})).unwrap();
        // Picture x=900 is screen x=1800: inside the Vault window.
        let err = e.run("click", &json!({ "x": 900, "y": 100 })).unwrap_err();
        assert!(err.contains("protected"));
        assert!(p.calls().is_empty());
    }

    #[test]
    fn typing_is_refused_when_a_protected_window_is_in_front() {
        let wins = vec![win("Sign in", "chrome.exe", (0, 0, 100, 100), true)];
        let p = Fake::new(wins);
        let cfg = Config::default();
        let e = Exec::new(&p, &cfg);
        assert!(e.run("type", &json!({ "text": "hunter2" })).unwrap_err().contains("protected"));
        assert!(e.run("key", &json!({ "key": "enter" })).is_err());
        assert!(p.calls().is_empty());
    }

    #[test]
    fn open_only_what_is_on_the_list() {
        let (p, cfg) = setup();
        let e = Exec::new(&p, &cfg);
        assert!(e.run("open", &json!({ "app": "cmd.exe" })).is_err());
        e.run("open", &json!({ "app": "Notepad" })).unwrap();
        assert_eq!(p.calls(), vec!["open notepad.exe"]);
    }

    #[test]
    fn window_list_hides_protected_titles() {
        let (p, cfg) = setup();
        let e = Exec::new(&p, &cfg);
        let r = e.run("windows", &json!({})).unwrap();
        let t = r["text"].as_str().unwrap();
        assert!(t.contains("Notes - Notepad") && !t.contains("Vault"));
    }

    #[test]
    fn newlines_and_dangerous_keys_are_refused() {
        let wins = vec![win("New Tab", "chrome.exe", (0, 0, 100, 100), true)];
        let p = Fake::new(wins);
        let cfg = Config::default();
        let e = Exec::new(&p, &cfg);
        assert!(e.run("type", &json!({ "text": "bank.example\nuser" })).is_err());
        assert!(e.run("key", &json!({ "key": "win+r" })).is_err());
        assert!(p.calls().is_empty());
    }

    #[test]
    fn an_overlay_on_top_does_not_hide_a_protected_window() {
        let wins = vec![
            win("", "overlay.exe", (0, 0, 2560, 1440), false),
            win("VectoBots", "chrome.exe", (0, 0, 1280, 1440), false),
        ];
        let p = Fake::new(wins);
        let cfg = Config::default();
        let e = Exec::new(&p, &cfg);
        e.run("screenshot", &json!({})).unwrap();
        assert!(e.run("click", &json!({ "x": 100, "y": 100 })).unwrap_err().contains("protected"));
    }

    #[test]
    fn the_desktop_behind_everything_does_not_black_out_the_screen() {
        let mut desktop = win("", "explorer.exe", (0, 0, 2560, 1440), false);
        desktop.class = "WorkerW".into();
        let mut taskbar = win("", "explorer.exe", (0, 1400, 2560, 1440), false);
        taskbar.class = "Shell_TrayWnd".into();
        let p = Fake::new(vec![win("Notes - Notepad", "notepad.exe", (0, 0, 1280, 1000), true), taskbar, desktop]);
        let cfg = Config::default();
        let e = Exec::new(&p, &cfg);
        let r = e.run("screenshot", &json!({})).unwrap();
        assert!(r["text"].as_str().unwrap().contains("explorer.exe"), "only the taskbar is hidden");
        e.run("click", &json!({ "x": 100, "y": 100 })).unwrap(); // on the desktop and Notepad: allowed
        assert!(e.run("click", &json!({ "x": 100, "y": 710 })).is_err()); // on the taskbar (screen y 1420): refused
    }
}
