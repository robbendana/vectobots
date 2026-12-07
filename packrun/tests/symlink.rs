//! A pack step must not follow a link that the app user planted in the app's own folder.
//! Needs root, `runuser` and the `nobody` user. Elsewhere it says so and passes.

use std::process::Command;

fn sh(cmd: &str) -> (bool, String) {
    let o = Command::new("/bin/bash")
        .args(["-c", cmd])
        .env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
        .unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

fn owner(path: &str) -> String {
    sh(&format!("stat -c %U '{path}'")).1.trim().to_string()
}

#[test]
fn memory_lite_does_not_follow_a_link_planted_in_the_app_folder() {
    let is_root = sh("test \"$(id -u)\" = 0").0;
    if !is_root || !sh("command -v runuser >/dev/null && id nobody >/dev/null").0 {
        eprintln!("skipped: needs root, runuser and the nobody user");
        return;
    }
    let t = format!("/tmp/packrun-link-test-{}", std::process::id());
    let data = format!("{t}/data");
    let secret = format!("{t}/rootonly");
    let setup = format!(
        "rm -rf '{t}' && mkdir -p '{data}' '{secret}' && chmod 0755 '{t}' '{secret}' && chown nobody '{data}' && echo precious > '{secret}/file' && chmod 0600 '{secret}/file'"
    );
    assert!(sh(&setup).0);

    // The shipped steps, pointed at the test folder and at the `nobody` user.
    let p = packrun::find("memory-lite").unwrap();
    let fix = |s: String| s.replace("/home/superbot/data", &data).replace("superbot", "nobody");
    let run = |n: usize| fix(p.steps[n].run.clone().unwrap());
    let (ok, out) = sh(&run(0));
    assert!(ok, "step 1: {out}");

    // The app user (a Bot would be the same user) plants a link where the welcome note goes,
    // pointing at a file that only root can write.
    let note = format!("{data}/vault/Welcome.md");
    assert!(sh(&format!("runuser -u nobody -- ln -s '{secret}/file' '{note}'")).0);
    // Step 2 must not change that file or its owner. (It may stop without writing: the note
    // already "exists" through the link.)
    let _ = sh(&run(1));
    assert_eq!(owner(&format!("{secret}/file")), "root", "step 2 changed who owns the target");
    assert_eq!(std::fs::read_to_string(format!("{secret}/file")).unwrap(), "precious\n");

    // A dangling link into a folder only root can write: the write is refused, not followed.
    assert!(sh(&format!("rm -f '{note}'; runuser -u nobody -- ln -s '{secret}/new' '{note}'")).0);
    let _ = sh(&run(1));
    assert!(!std::path::Path::new(&format!("{secret}/new")).exists(), "step 2 wrote through the link");

    // The undo must not delete or touch the target either.
    let _ = sh(&fix(p.steps[1].undo.clone().unwrap()));
    assert_eq!(std::fs::read_to_string(format!("{secret}/file")).unwrap(), "precious\n");

    // For contrast: the old way (root writes, then chowns) follows the link.
    assert!(sh(&format!("rm -f '{note}'; ln -s '{secret}/file' '{note}'; chown nobody '{note}'")).0);
    assert_eq!(owner(&format!("{secret}/file")), "nobody", "the old way should have followed the link");
    let _ = sh(&format!("rm -rf '{t}'"));
}
