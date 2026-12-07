//! Keeping the helper current by itself: ask the server which helper version it has, and when it is newer than this one,
//! download it, check it, swap it in and restart. Only a helper that runs from its own install folder updates itself
//! (a copy someone runs by hand from Downloads never replaces anything).

use crate::config::Config;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Put in the program's bytes so the server can read which version a helper file is without running it.
/// Keep the format: the server looks for `VECTOBOTS-HELPER-VERSION=<x.y.z>;`.
pub static VERSION_MARKER: &str = concat!("VECTOBOTS-HELPER-VERSION=", env!("CARGO_PKG_VERSION"), ";");

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// "0.7.0" -> (0, 7, 0). Anything else is not a version.
pub fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.');
    let t = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    it.next().is_none().then_some(t)
}

/// Is `latest` a higher version than `mine`?
pub fn newer(latest: &str, mine: &str) -> bool {
    matches!((parse(latest), parse(mine)), (Some(l), Some(m)) if l > m)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// What the server offers: (version, sha256) of the helper file it holds, if it holds one.
pub fn offered(cfg: &Config) -> Result<Option<(String, String)>, String> {
    let r = http().get(format!("{}/laptop/helper/latest", cfg.server.trim_end_matches('/'))).bearer_auth(&cfg.token).send().map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("The server answered {}.", r.status()));
    }
    let v: Value = r.json().map_err(|e| e.to_string())?;
    Ok(match (v["version"].as_str(), v["sha256"].as_str()) {
        (Some(a), Some(b)) => Some((a.to_string(), b.to_string())),
        _ => None,
    })
}

/// Downloads the helper file and checks it against the hash the server gave and the version it says it is.
pub fn fetch(cfg: &Config, version: &str, sha: &str) -> Result<Vec<u8>, String> {
    let r = http().get(format!("{}/laptop/helper/download", cfg.server.trim_end_matches('/'))).bearer_auth(&cfg.token).send().map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("The server answered {}.", r.status()));
    }
    let bytes = r.bytes().map_err(|e| e.to_string())?.to_vec();
    check(&bytes, version, sha)?;
    Ok(bytes)
}

/// The file must hash to what the server promised and carry the version marker it promised.
pub fn check(bytes: &[u8], version: &str, sha: &str) -> Result<(), String> {
    if bytes.len() < 100_000 {
        return Err("The downloaded helper is too small.".into());
    }
    if !sha256_hex(bytes).eq_ignore_ascii_case(sha) {
        return Err("The downloaded helper does not match what the server promised.".into());
    }
    let marker = format!("VECTOBOTS-HELPER-VERSION={version};");
    if !bytes.windows(marker.len()).any(|w| w == marker.as_bytes()) {
        return Err("The downloaded helper is not the version the server said.".into());
    }
    Ok(())
}

/// Checks now and then, in the background, and swaps in a newer helper when no Bot is using the computer.
#[cfg(windows)]
pub fn spawn(cfg: Config, shared: std::sync::Arc<crate::client::Shared>) {
    if !crate::install::is_installed_copy() {
        return;
    }
    let _ = std::fs::remove_file(crate::install::exe_path().with_extension("old"));
    let _ = std::fs::remove_file(crate::install::exe_path().with_extension("new"));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        loop {
            let idle = shared.active.lock().map(|a| a.is_none()).unwrap_or(false);
            if idle {
                if let Ok(Some((v, sha))) = offered(&cfg) {
                    if newer(&v, current()) {
                        if let Ok(bytes) = fetch(&cfg, &v, &sha) {
                            let _ = crate::install::swap_and_restart(&bytes);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(30 * 60));
        }
    });
}

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).build().expect("http client")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.7.0", "0.6.0"));
        assert!(newer("0.10.0", "0.9.5"));
        assert!(!newer("0.6.0", "0.6.0"));
        assert!(!newer("0.5.9", "0.6.0"));
        assert!(!newer("garbage", "0.6.0"));
        assert!(!newer("0.7", "0.6.0"));
    }

    #[test]
    fn a_download_must_match_hash_and_version() {
        let mut f = vec![0u8; 200_000];
        let m = b"VECTOBOTS-HELPER-VERSION=0.7.0;";
        f[1000..1000 + m.len()].copy_from_slice(m);
        let sha = sha256_hex(&f);
        assert!(check(&f, "0.7.0", &sha).is_ok());
        assert!(check(&f, "0.8.0", &sha).is_err());
        assert!(check(&f, "0.7.0", &sha256_hex(b"other")).is_err());
        assert!(check(&f[..500], "0.7.0", &sha).is_err());
    }

    #[test]
    fn the_marker_names_this_version() {
        assert_eq!(VERSION_MARKER, format!("VECTOBOTS-HELPER-VERSION={};", current()));
    }
}
