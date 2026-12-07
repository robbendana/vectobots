//! Small system facts, read without any extra crates.

use std::io::Read;

/// True when the text of /proc/self/status says the real and effective user is root.
pub fn is_root_from_status(status: &str) -> bool {
    status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .is_some_and(|rest| {
            let ids: Vec<&str> = rest.split_whitespace().collect();
            ids.len() >= 2 && ids[0] == "0" && ids[1] == "0"
        })
}

pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status").map(|s| is_root_from_status(&s)).unwrap_or(false)
}

/// Supported systems only: Ubuntu 22.04 and 24.04.
pub fn os_supported(os_release: &str) -> Result<(), String> {
    let get = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
            .map(|v| v.trim().trim_matches('"').to_string())
            .unwrap_or_default()
    };
    let (id, ver) = (get("ID"), get("VERSION_ID"));
    if id == "ubuntu" && (ver == "22.04" || ver == "24.04") {
        Ok(())
    } else {
        Err(format!(
            "This server is not a system the packs were tested on (found '{id} {ver}'). Packs support Ubuntu 22.04 and 24.04 only."
        ))
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` for a Unix time.
pub fn iso(epoch: u64) -> String {
    let days = (epoch / 86400) as i64;
    let secs = epoch % 86400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A one-time code from the system's random source: 12 letters and digits without look-alikes.
pub fn random_code() -> Result<String, String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut buf = [0u8; 12];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| format!("cannot read the system's random source: {e}"))?;
    Ok(buf.iter().map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char).collect())
}

/// Escape text for a JSON string.
pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_detection() {
        assert!(is_root_from_status("Name:\tx\nUid:\t0\t0\t0\t0\n"));
        assert!(!is_root_from_status("Uid:\t1000\t1000\t1000\t1000\n"));
        assert!(!is_root_from_status("Uid:\t1000\t0\t0\t0\n"));
        assert!(!is_root_from_status("Uid:\t0\t1000\t0\t0\n"));
        assert!(!is_root_from_status(""));
    }

    #[test]
    fn supported_systems() {
        assert!(os_supported("ID=ubuntu\nVERSION_ID=\"24.04\"\n").is_ok());
        assert!(os_supported("ID=ubuntu\nVERSION_ID=\"22.04\"\n").is_ok());
        assert!(os_supported("ID=ubuntu\nVERSION_ID=\"20.04\"\n").is_err());
        assert!(os_supported("ID=debian\nVERSION_ID=\"12\"\n").is_err());
        assert!(os_supported("").is_err());
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(iso(1_795_392_000), "2026-11-23T00:00:00Z");
    }

    #[test]
    fn codes_are_random_and_plain() {
        let a = random_code().unwrap();
        assert_eq!(a.len(), 12);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, random_code().unwrap());
    }
}
