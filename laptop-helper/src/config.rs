//! The helper's settings file. It holds the pairing token, so it is private to the user account.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub token: String,
    /// The user chose to let Bots see everything on screen, including passwords, banking and sign-in windows.
    #[serde(default)]
    pub see_all: bool,
    /// Which built-in app list this file has already been given. A user who removes an entry keeps it removed.
    #[serde(default)]
    pub apps_version: u32,
    /// Extra protected words or program names, on top of the built-in list.
    #[serde(default)]
    pub protected: Vec<String>,
    /// Apps a Bot may open: name -> program or document to start.
    #[serde(default = "default_apps")]
    pub apps: BTreeMap<String, String>,
}

const APPS_VERSION: u32 = 1;

fn default_apps() -> BTreeMap<String, String> {
    [
        ("notepad", "notepad.exe"),
        ("calculator", "calc.exe"),
        ("paint", "mspaint.exe"),
        // The two chat apps open through the address Windows registered for them.
        ("claude desktop", "claude://"),
        ("chatgpt desktop", "chatgpt://"),
    ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("laptop-helper").join("config.json")
}

pub fn load() -> Config {
    let mut c: Config = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| Config { apps: default_apps(), apps_version: APPS_VERSION, ..Default::default() });
    // Built-in apps added in a later version show up for an older settings file too. The user's own entries win.
    if c.apps_version < APPS_VERSION {
        for (k, v) in default_apps() {
            c.apps.entry(k).or_insert(v);
        }
        c.apps_version = APPS_VERSION;
    }
    c
}

pub fn save(c: &Config) -> Result<(), String> {
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(c).unwrap()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Finds the program of an installed app: the folder `<programs>/<name>` (the per-user install folder on Windows),
/// then an .exe whose name matches the folder, else the only .exe in it.
pub fn find_app(programs: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let dir = std::fs::read_dir(programs)
        .map_err(|e| format!("Can't read {}: {e}", programs.display()))?
        .flatten()
        .find(|d| norm(&d.file_name().to_string_lossy()) == norm(name) && d.path().is_dir())
        .ok_or_else(|| format!("No folder called {name} in {}.", programs.display()))?
        .path();
    let exes: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|d| d.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))
        .collect();
    let bad = |p: &PathBuf| p.file_stem().is_some_and(|s| ["unins", "uninstall", "update", "setup"].iter().any(|w| s.to_string_lossy().to_lowercase().starts_with(w)));
    let exes: Vec<PathBuf> = exes.into_iter().filter(|p| !bad(p)).collect();
    let named = exes.iter().find(|p| p.file_stem().is_some_and(|s| norm(&s.to_string_lossy()) == norm(name)));
    match (named, exes.as_slice()) {
        (Some(p), _) => Ok(p.clone()),
        (None, [only]) => Ok(only.clone()),
        _ => Err(format!("Couldn't tell which program to start in {}. Found: {}.", dir.display(), exes.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).collect::<Vec<_>>().join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_program_of_an_installed_app() {
        let root = std::env::temp_dir().join(format!("lh-test-{}", std::process::id()));
        let app = root.join("Some App");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("Some App.exe"), b"").unwrap();
        std::fs::write(app.join("Uninstall Some App.exe"), b"").unwrap();
        assert!(find_app(&root, "some app").unwrap().ends_with("Some App.exe"));
        assert!(find_app(&root, "other").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
