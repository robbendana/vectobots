use std::process::Command;

fn git_path(arg: &str) -> Option<String> {
    let out = Command::new("git").args(["rev-parse", "--git-path", arg]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

fn main() {
    println!("cargo:rerun-if-env-changed=BOTD_COMMIT");
    println!("cargo:rerun-if-env-changed=BOTD_BUILD_COMMIT");
    let head_path = git_path("HEAD").unwrap_or_else(|| "../.git/HEAD".to_string());
    println!("cargo:rerun-if-changed={head_path}");
    if let Ok(head) = std::fs::read_to_string(&head_path) {
        if let Some(rel) = head.trim().strip_prefix("ref: ") {
            let ref_path = git_path(rel).unwrap_or_else(|| format!("../.git/{rel}"));
            println!("cargo:rerun-if-changed={ref_path}");
        }
        let packed = git_path("packed-refs").unwrap_or_else(|| "../.git/packed-refs".to_string());
        println!("cargo:rerun-if-changed={packed}");
    }
    if let Ok(out) = Command::new("git").args(["rev-parse", "HEAD"]).output() {
        if out.status.success() {
            let sha = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
            if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                println!("cargo:rustc-env=BOTD_BUILD_COMMIT={sha}");
            }
        }
    }
}
