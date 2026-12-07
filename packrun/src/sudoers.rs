//! The one sudoers file. It lists every exact command the app user may run, with its arguments,
//! and nothing else: no wildcards, so no extra argument can ride along. It is written from the
//! shipped packs at install time, by the same binary that is being installed.

use crate::engine::BIN_PATH;
use crate::pack::Risk;

/// Every command line (after the program path) the app user may run through sudo.
pub fn allowed_commands() -> Result<Vec<String>, String> {
    let mut v = vec!["list".to_string()];
    for p in crate::all_packs()? {
        v.push(format!("status {}", p.id));
        for s in &p.steps {
            let n = s.number;
            let id = &p.id;
            v.push(format!("{id} {n} check"));
            if s.risk == Risk::NeverAutomatic {
                v.push(format!("{id} {n} skip"));
                continue;
            }
            v.push(format!("{id} {n} run"));
            v.push(format!("{id} {n} undo"));
            if !s.kind.repeatable() {
                v.push(format!("{id} {n} skip"));
            }
            if s.risk == Risk::NeedsOk {
                v.push(format!("approve {id} {n} run"));
            }
            v.push(format!("approve {id} {n} undo"));
            if s.confirm_within.is_some() {
                v.push(format!("confirm {id} {n}"));
            }
        }
    }
    Ok(v)
}

fn valid_user(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 32
        && u.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// The text of /etc/sudoers.d/vectobots-packs for the given app user.
pub fn sudoers(user: &str) -> Result<String, String> {
    if !valid_user(user) {
        return Err(format!("'{user}' is not a plain user name."));
    }
    let cmds: Vec<String> = allowed_commands()?.iter().map(|c| format!("    {BIN_PATH} {c}")).collect();
    Ok(format!(
        "# Managed by deploy/install-packrun.sh. Do not edit by hand.\n\
         # The app user may run exactly these packrun commands, as root, with exactly these\n\
         # arguments. No wildcards: nothing else can be added to a command.\n\
         Defaults:{user} env_reset\n\
         Cmnd_Alias VECTOBOTS_PACKS = \\\n{}\n\
         {user} ALL=(root) NOPASSWD: VECTOBOTS_PACKS\n",
        cmds.join(", \\\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_wildcards_and_only_packrun() {
        let s = sudoers("superbot").unwrap();
        assert!(!s.contains('*'));
        for l in s.lines().filter(|l| l.trim_start().starts_with(BIN_PATH)) {
            assert!(l.trim_start().starts_with(&format!("{BIN_PATH} ")), "{l}");
        }
        assert!(s.contains("packrun server-basics 4 run"));
        assert!(s.contains("packrun approve server-basics 4 run"));
        assert!(s.contains("packrun confirm server-basics 4"));
        assert!(s.ends_with("superbot ALL=(root) NOPASSWD: VECTOBOTS_PACKS\n"));
    }

    #[test]
    fn never_automatic_steps_cannot_be_run_or_approved() {
        let cmds = allowed_commands().unwrap();
        let p = crate::find("server-basics").unwrap();
        let never = p.steps.iter().find(|s| s.risk == Risk::NeverAutomatic).unwrap().number;
        assert!(!cmds.contains(&format!("server-basics {never} run")));
        assert!(!cmds.contains(&format!("approve server-basics {never} run")));
        assert!(cmds.contains(&format!("server-basics {never} check")));
    }

    #[test]
    fn bad_user_names_are_refused() {
        for u in ["", "Root", "a b", "a;b", "a,b", "-x", "a\nb", "ALL"] {
            assert!(sudoers(u).is_err(), "{u}");
        }
    }
}
