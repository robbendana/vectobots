//! `botd license ...`: the owner's tools for the license key pair and test passes. Never needs the server running.
//!
//!   botd license keygen                       makes a key pair; the PRIVATE half goes only in the license server's secrets
//!   botd license sign <private-hex or -> <install-id> <key> <plan> [days]
//!                                             makes a signed pass file (pass.json) for testing without a license server
//!   botd license show [data-dir]              what this server thinks of its own plan (no secrets printed)

use crate::license as lic;
use ed25519_dalek::SigningKey;

/// Runs when the first argument is `license`. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("keygen") => {
            let seed: [u8; 32] = crate::random_bytes(32).try_into().unwrap();
            let sk = SigningKey::from_bytes(&seed);
            println!("PRIVATE (secret, license server only): {}", lic::hex(&seed));
            println!("PUBLIC  (build with VECTOBOTS_LICENSE_PUBKEY=...): {}", lic::hex(sk.verifying_key().as_bytes()));
            0
        }
        Some("sign") if args.len() >= 5 => {
            // "-" reads the private key from standard input, so it never sits in shell history or `ps`.
            let private = if args[1] == "-" { let mut t = String::new(); let _ = std::io::stdin().read_line(&mut t); t.trim().to_string() } else { args[1].clone() };
            let Some(seed) = hex_seed(&private) else {
                eprintln!("The private key must be 64 hex characters.");
                return 1;
            };
            let sk = SigningKey::from_bytes(&seed);
            let days: i64 = args.get(5).and_then(|d| d.parse().ok()).unwrap_or(lic::PASS_DAYS);
            let now = crate::db::now();
            let plan = args[4].as_str();
            let p = lic::Pass { key_hash: lic::key_hash(&args[3]), install_id: args[2].clone(), plan: plan.into(), issued_at: now, expires_at: if plan == "final" { 0 } else { now + days * lic::DAY } };
            println!("{}", serde_json::to_string(&lic::sign_pass(&sk, &p)).unwrap());
            0
        }
        Some("show") => {
            let dir = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into())));
            let s = lic::status(&dir, crate::db::now());
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "status": s, "install": lic::install(&dir).install_id.chars().take(8).collect::<String>(), "publicKeyInThisBuild": lic::pubkey_set() })).unwrap());
            0
        }
        _ => {
            eprintln!("Usage: botd license keygen | sign - <install-id> <key> <plan> [days] | show [data-dir]");
            2
        }
    }
}

fn hex_seed(s: &str) -> Option<[u8; 32]> {
    let b: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect::<Option<_>>()?;
    b.try_into().ok()
}
