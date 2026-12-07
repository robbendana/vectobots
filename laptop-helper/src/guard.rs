//! Protected windows: the helper never shows or touches them. Matching is by whole words in the
//! window title and by program name, so "otherwise" doesn't match "wise".

/// Whole-word phrases in a window title that mark it as private (lowercase).
const TITLE_PHRASES: &[&str] = &[
    "vault", "password", "passwords", "passkey", "passkeys", "credential", "credentials", "sign in", "log in", "login",
    "contraseña", "contraseñas", "iniciar sesión", "inicia sesión", "bank", "banking", "banco", "bbva", "santander", "banorte",
    "hsbc", "banamex", "citibanamex", "scotiabank", "inbursa", "paypal",
];

/// Program names (parts of the file name, lowercase) of password managers.
const PRIVATE_PROGRAMS: &[&str] = &["1password", "bitwarden", "keepass", "lastpass", "dashlane", "keeper", "nordpass", "enpass", "roboform"];

/// System prompts: they approve changes to the computer.
const SYSTEM_TITLES: &[&str] = &[
    "windows security", "user account control", "control de cuentas de usuario", "seguridad de windows",
    // The Bots' own web app can approve cards and change rules; the helper's settings file holds see-all and the token.
    // These stay protected even in see-all mode.
    "vectobots", "superbot", "laptop-helper", "config.json",
];

/// Program names that start or change other programs, or are Windows security screens. A Bot never needs them.
const SYSTEM_PROGRAMS: &[&str] = &[
    "credentialuibroker", "consent.exe", "logonui", "lockapp", "securityhealth",
    "startmenuexperiencehost", "searchhost", "searchapp", "shellexperiencehost", "cmd.exe", "powershell", "pwsh", "conhost",
    "windowsterminal", "wt.exe", "regedit", "mmc.exe", "taskmgr", "msiexec", "wscript", "cscript", "control.exe", "systemsettings",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn has_phrase(title: &[String], phrase: &str) -> bool {
    let p = words(phrase);
    !p.is_empty() && title.windows(p.len()).any(|w| w == p.as_slice())
}

/// Why this window is protected, in words, or None if it is not.
/// `extra` are the user's own additions. With `see_all` (the user chose it) only the system rules stay:
/// the taskbar, the Run box, shells and Windows security prompts. Passwords, banking, sign-in and the app itself are then visible.
pub fn why(title: &str, exe: &str, class: &str, extra: &[String], see_all: bool) -> Option<String> {
    let t = words(title);
    let exe_l = exe.to_lowercase();
    if exe_l == "explorer.exe" && matches!(t.as_slice(), [w] if w == "run" || w == "ejecutar") {
        return Some("the Run box".into());
    }
    if matches!(class, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland") {
        return Some(format!("the taskbar (window class {class})"));
    }
    if let Some(p) = SYSTEM_PROGRAMS.iter().find(|p| exe_l.contains(**p)) {
        return Some(format!("the program name contains \"{p}\""));
    }
    if let Some(p) = SYSTEM_TITLES.iter().find(|p| has_phrase(&t, p)) {
        return Some(format!("the window title has the words \"{p}\""));
    }
    let mine = extra.iter().find(|e| {
        let e = e.trim();
        !e.is_empty() && (has_phrase(&t, e) || exe_l.contains(&e.to_lowercase()))
    });
    if let Some(e) = mine {
        return Some(format!("your own protected list has \"{}\"", e.trim()));
    }
    if see_all {
        return None;
    }
    if let Some(p) = PRIVATE_PROGRAMS.iter().find(|p| exe_l.contains(**p)) {
        return Some(format!("the program name contains \"{p}\""));
    }
    if let Some(p) = TITLE_PHRASES.iter().find(|p| has_phrase(&t, p)) {
        return Some(format!("the window title has the word \"{p}\""));
    }
    None
}

/// Is this window protected?
pub fn protected(title: &str, exe: &str, class: &str, extra: &[String]) -> bool {
    why(title, exe, class, extra, false).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_the_vault_password_managers_banks_and_sign_in() {
        assert!(protected("VectoBots - Vault", "chrome.exe", "", &[]));
        assert!(protected("Mi cuenta", "1Password.exe", "", &[]));
        assert!(protected("Database", "KeePassXC.exe", "", &[]));
        assert!(protected("BBVA México | Banca en línea", "chrome.exe", "", &[]));
        assert!(protected("Sign in to your account", "msedge.exe", "", &[]));
        assert!(protected("Iniciar sesión - Google", "chrome.exe", "", &[]));
        assert!(protected("User Account Control", "consent.exe", "", &[]));
        // The web app itself, the taskbar, the Run box and shells.
        assert!(protected("VectoBots", "chrome.exe", "", &[]));
        assert!(protected("", "explorer.exe", "Shell_TrayWnd", &[]));
        // The desktop behind every window is an untitled explorer.exe window: not protected, or the whole screen goes black.
        assert!(!protected("", "explorer.exe", "WorkerW", &[]));
        assert!(!protected("Program Manager", "explorer.exe", "Progman", &[]));
        assert!(!protected("Raycast", "Raycast.exe", "", &[]));
        assert!(!protected("Claude", "claude.exe", "", &[]));
        assert!(protected("Run", "explorer.exe", "", &[]));
        assert!(protected("Windows PowerShell", "powershell.exe", "", &[]));
        assert!(!protected("Documents - File Explorer", "explorer.exe", "", &[]));
    }

    #[test]
    fn ordinary_windows_are_not_protected() {
        assert!(!protected("notes.txt - Notepad", "notepad.exe", "", &[]));
        assert!(!protected("Otherwise we agree", "word.exe", "", &[]));
        assert!(!protected("Inbox - Mail", "outlook.exe", "", &[]));
    }

    #[test]
    fn see_all_shows_private_windows_but_keeps_the_system_rules() {
        let sa = |t: &str, e: &str, c: &str| why(t, e, c, &[], true).is_some();
        assert!(!sa("BBVA | Banca en línea", "chrome.exe", ""));
        assert!(!sa("Sign in", "chrome.exe", ""));
        assert!(sa("VectoBots", "chrome.exe", ""), "the web app stays protected");
        assert!(sa("config.json - Notepad", "notepad.exe", ""));
        assert!(why("Payroll", "payroll.exe", "", &["payroll".to_string()], true).is_some(), "the user's own list survives see-all");
        assert!(!sa("Vault", "1Password.exe", ""));
        assert!(sa("", "explorer.exe", "Shell_TrayWnd"));
        assert!(sa("Windows PowerShell", "powershell.exe", ""));
        assert!(sa("User Account Control", "consent.exe", ""));
    }

    #[test]
    fn the_user_can_add_their_own() {
        let extra = vec!["tax portal".to_string(), "payroll.exe".to_string()];
        assert!(protected("SAT tax portal home", "chrome.exe", "", &extra));
        assert!(protected("Anything", "Payroll.exe", "", &extra));
        assert!(!protected("Anything", "chrome.exe", "", &[]));
    }
}
