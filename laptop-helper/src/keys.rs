//! Key combos like "ctrl+l" or "alt+tab" turned into a list of keys.

#[derive(Clone, Debug, PartialEq)]
pub enum K {
    Ctrl,
    Shift,
    Alt,
    Win,
    Char(char),
    Named(&'static str),
}

const NAMED: &[(&str, &str)] = &[
    ("enter", "enter"), ("return", "enter"), ("tab", "tab"), ("esc", "esc"), ("escape", "esc"), ("space", "space"),
    ("backspace", "backspace"), ("delete", "delete"), ("del", "delete"), ("home", "home"), ("end", "end"),
    ("pageup", "pageup"), ("pagedown", "pagedown"), ("up", "up"), ("down", "down"), ("left", "left"), ("right", "right"),
    ("f1", "f1"), ("f2", "f2"), ("f3", "f3"), ("f4", "f4"), ("f5", "f5"), ("f6", "f6"), ("f7", "f7"), ("f8", "f8"),
    ("f9", "f9"), ("f10", "f10"), ("f11", "f11"), ("f12", "f12"),
];

/// "ctrl+shift+t" -> [Ctrl, Shift, Char('t')]. Modifiers first, one main key last.
pub fn parse(combo: &str) -> Result<Vec<K>, String> {
    let mut mods = Vec::new();
    let mut main = None;
    for part in combo.split('+').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()) {
        let k = match part.as_str() {
            "ctrl" | "control" => K::Ctrl,
            "shift" => K::Shift,
            "alt" => K::Alt,
            "win" | "meta" | "super" | "cmd" => K::Win,
            p if p.chars().count() == 1 => K::Char(p.chars().next().unwrap()),
            p => match NAMED.iter().find(|(n, _)| *n == p) {
                Some((_, v)) => K::Named(v),
                None => return Err(format!("Unknown key \"{p}\". Use names like enter, tab, esc, up, f5, or letters.")),
            },
        };
        match k {
            K::Ctrl | K::Shift | K::Alt | K::Win => mods.push(k),
            other => {
                if main.replace(other).is_some() {
                    return Err("Use one main key, with modifiers like ctrl+l.".into());
                }
            }
        }
    }
    let combo_keys = {
        let mut v = mods.clone();
        v.extend(main.clone());
        v
    };
    if combo_keys.is_empty() {
        return Err("No key given.".into());
    }
    refuse_dangerous(&combo_keys)?;
    Ok(combo_keys)
}

/// Keys that open the Start menu, Run, Task View, Task Manager or the security screen. A Bot never needs them,
/// and they would let it start any program or see protected windows.
fn refuse_dangerous(keys: &[K]) -> Result<(), String> {
    let has = |k: &K| keys.contains(k);
    let bad = has(&K::Win)
        || (has(&K::Ctrl) && has(&K::Named("esc")))
        || (has(&K::Ctrl) && has(&K::Alt))
        || (has(&K::Alt) && has(&K::Named("esc")))
        || (has(&K::Alt) && has(&K::Named("tab")))
        || (has(&K::Alt) && has(&K::Named("f4")));
    if bad { Err("That key combination is blocked (it can start programs or close windows).".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse("ctrl+shift+T").unwrap(), vec![K::Ctrl, K::Shift, K::Char('t')]);
        assert_eq!(parse("Enter").unwrap(), vec![K::Named("enter")]);
        assert_eq!(parse("ctrl+l").unwrap(), vec![K::Ctrl, K::Char('l')]);
        for blocked in ["win+r", "win", "ctrl+esc", "ctrl+alt+delete", "alt+tab", "alt+f4", "ctrl+shift+esc", "win+tab"] {
            assert!(parse(blocked).is_err(), "{blocked}");
        }
        assert!(parse("ctrl+a+b").is_err());
        assert!(parse("flurb").is_err());
        assert!(parse("").is_err());
    }
}
