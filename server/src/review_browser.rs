//! Browser (`agent-browser`) and WebFetch SSRF / password-guard review rules.

use super::{is_financial, Action, Facts, Verdict};

/// Button and link words that usually mean the action leaves the computer or can't be undone.
const RISKY_WORDS: &[&str] = &[
    "send", "submit", "post", "publish", "pay", "buy", "purchase", "order", "checkout", "check out", "delete", "remove",
    "confirm", "transfer", "tweet", "reply", "share", "book", "subscribe", "sign up", "register", "donate", "accept",
    "approve", "invite", "comment", "apply", "upload", "enviar", "publicar", "pagar", "comprar", "pedido", "eliminar",
    "borrar", "confirmar", "transferir", "responder", "compartir", "reservar", "suscribir", "aceptar", "aprobar",
    "invitar", "comentar", "solicitar", "registrar", "trial", "upgrade", "membership", "enviar", "suscribirse", "registrarse", "contratar",
    "prueba", "mejorar", "continuar con el pago", "place order", "pay now", "activate",
];

pub(super) fn is_blocked_web_fetch(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw.trim()) else {
        return true;
    };
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return true;
    }
    let bad_v4 = |ip: std::net::Ipv4Addr| {
        let o = ip.octets();
        o[0] == 0
            || ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_multicast()
            || ip.is_broadcast()
            || (o[0] == 100 && (o[1] & 0xc0) == 64)
            || (o[0] == 192 && o[1] == 0 && o[2] == 0)
            || (o[0] == 198 && (o[1] & 0xfe) == 18)
            || o[0] >= 240
    };
    match u.host() {
        Some(url::Host::Ipv4(ip)) => bad_v4(ip),
        Some(url::Host::Ipv6(ip)) => {
            let seg = ip.segments();
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || (seg[0] & 0xffc0) == 0xfec0
                || (seg[0] == 0x0064 && seg[1] == 0xff9b)
                || seg[0] == 0x2002
                || (seg[0] == 0x2001 && seg[1] == 0)
                || ip.to_ipv4_mapped().is_some_and(bad_v4)
                || ip.to_ipv4().is_some_and(bad_v4)
        }
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            d == "localhost"
                || d.ends_with(".localhost")
                || d == "local"
                || d.ends_with(".local")
                || d == "metadata.google.internal"
                || d.ends_with(".internal")
        }
        None => true,
    }
}

/// Where a web request goes decides its kind: messaging and social sites are never auto-approved.
pub(super) fn web_kind(site: &str) -> &'static str {
    let s = site.to_lowercase();
    if ["slack.com", "discord", "telegram", "sendgrid", "mailgun", "twilio", "postmark", "mailchimp", "resend.com", "smtp", "gmail.googleapis.com", "graph.microsoft.com", "outlook", "whatsapp", "wa.me", "sms"].iter().any(|w| s.contains(w)) {
        "send_message"
    } else if ["twitter.com", "x.com", "linkedin.com", "facebook.com", "instagram.com", "threads.net", "bsky.app", "bsky.social", "mastodon.social"].iter().any(|w| s == *w || s.ends_with(&format!(".{w}"))) {
        "post_public"
    } else {
        "connector_write"
    }
}

pub(super) fn browser(args: &[String], facts: &Facts) -> Verdict {
    let takes_value = ["--session", "--profile", "--config", "--confirm-actions", "--action-policy", "--allowed-domains", "--max-output", "--engine", "--provider", "--cdp", "--timeout"];
    const LAUNCH_FLAGS: &[&str] = &[
        "--cdp", "--proxy", "--proxy-bypass", "--init-script", "--extension", "--executable-path", "--args", "--config", "--provider", "-p", "--engine", "--profile",
        "--user-data-dir", "--auto-connect", "--ca-cert", "--ignore-https-errors", "--state", "--allow-file-access", "--enable", "--namespace", "--session", "--headers",
    ];
    if args.iter().any(|a| LAUNCH_FLAGS.contains(&a.split('=').next().unwrap_or(""))) {
        return Verdict::Deny("Blocked: that option sends the browser somewhere else. Your browser is already set up; just use the commands.".into());
    }
    let mut i = 0;
    while i < args.len() && args[i].starts_with('-') {
        i += if takes_value.contains(&args[i].as_str()) && !args[i].contains('=') { 2 } else { 1 };
    }
    let Some(sub) = args.get(i).map(String::as_str) else { return Verdict::Allow };
    let rest = &args[(i + 1).min(args.len())..];
    let target = rest.iter().find(|a| !a.starts_with('-')).map(String::as_str).unwrap_or("");
    let site_host = facts.url.as_deref().map(host).unwrap_or_default();
    let site = if site_host.is_empty() { String::new() } else { format!(" on {site_host}") };
    let ask = |kind: &str, what: String| Verdict::Ask(Action::new(kind, &site_host, what));
    if is_financial(&site_host)
        && ["click", "dblclick", "tap", "fill", "type", "press", "keyboard", "keydown", "keyup", "check", "uncheck", "select", "upload", "eval", "evalhandle", "addscript", "batch", "flow", "chat", "drag", "paste", "find", "setcontent", "expose", "set"].contains(&sub)
    {
        return Verdict::Deny("Blocked: this is a financial app. Look only: read what you need and tell the user in one line what you wanted to do.".into());
    }

    match sub {
        "click" | "dblclick" | "tap" => {
            let label = facts.labels.get(target).map(String::as_str).unwrap_or("");
            let words = format!("{label} {}", if target.starts_with('@') { "" } else { target });
            if words.trim().is_empty() {
                ask("browser_submit", format!("Click an element it couldn't read ({target}){site}"))
            } else if risky(&words) {
                ask(button_kind(&words), format!("Click \"{}\"{site}", short(words.trim(), 80)))
            } else {
                Verdict::Allow
            }
        }
        "find" => {
            let acts = rest.iter().any(|a| ["click", "dblclick", "tap", "press", "check"].contains(&a.as_str()));
            let words = rest.join(" ");
            if acts && risky(&words) {
                ask(button_kind(&words), format!("{}{site}", short(&format!("agent-browser find {words}"), 200)))
            } else {
                Verdict::Allow
            }
        }
        "press" | "keyboard" | "keydown" => {
            let enter = rest.iter().any(|a| {
                let a = a.to_lowercase();
                a == "enter" || a == "return" || a.ends_with("+enter") || a.contains("\\n")
            });
            if !enter {
                return Verdict::Allow;
            }
            let f = facts.focused.as_deref().unwrap_or("").to_lowercase();
            let search = ["search", "buscar", "query", "searchbox"].iter().any(|w| f.contains(w)) || f.split('|').any(|p| p == "q");
            if search { Verdict::Allow } else { ask("browser_submit", format!("Press Enter (this can send or submit){site}")) }
        }
        "eval" | "evalhandle" | "addscript" | "addinitscript" | "expose" | "setcontent" => ask("browser_submit", format!("Run its own script on the page{site}")),
        "upload" => ask("browser_submit", format!("Upload a file{site}")),
        "auth" => {
            let plain = i == 0 && !rest.iter().any(|a| a.starts_with('-'));
            let list = plain && rest.len() == 1 && rest[0] == "list";
            let login = plain && rest.len() == 2 && rest[0] == "login" && !rest[1].is_empty() && crate::vault::slug(&rest[1]) == rest[1] && !rest[1].starts_with("vl-");
            if list || login {
                Verdict::Allow
            } else {
                Verdict::Deny("Blocked: a Bot may run `agent-browser auth list` and `agent-browser auth login <name>`, with the login's name and no other options. To sign in with a Vault password, run `botctl vault-login`.".into())
            }
        }
        "get" if {
            let pos: Vec<&String> = rest.iter().filter(|a| !a.starts_with('-')).collect();
            pos.first().is_some_and(|w| *w == "value") || (pos.first().is_some_and(|w| *w == "attr") && pos.get(2).is_some_and(|w| w.eq_ignore_ascii_case("value")))
        } =>
        {
            let pos: Vec<&String> = rest.iter().filter(|a| !a.starts_with('-')).collect();
            let sel = pos.get(1).map(|s| s.as_str()).unwrap_or("");
            let lower = sel.to_lowercase();
            let wordy = ["pass", "pwd", "contrase", "secret", "senha"].iter().any(|w| lower.contains(w));
            match facts.types.get(sel) {
                Some(t) if !wordy && !t.eq_ignore_ascii_case("password") => Verdict::Allow,
                _ => Verdict::Deny("Blocked: this could show a password. Use `agent-browser snapshot` or `get text` instead.".into()),
            }
        }
        "connect" | "stream" | "dashboard" | "inspect" | "plugin" | "mcp" => Verdict::Deny("Blocked: that gives another program control of the browser. Use the normal browser commands.".into()),
        "get" if rest.first().is_some_and(|w| w == "cdp-url") => Verdict::Deny("Blocked: that gives another program control of the browser.".into()),
        "network" if !(rest.first().is_some_and(|w| w == "requests") && !args.iter().any(|a| a.starts_with("--json") || a == "-j") && rest.iter().filter(|a| a.starts_with('-')).all(|a| matches!(a.as_str(), "--clear" | "--filter" | "--type" | "--method" | "--status"))) => {
            Verdict::Deny("Blocked: a network recording, a rerouted page or the details of a request could hold what is typed into sign-in forms. `agent-browser network requests` (the plain list) is open.".into())
        }
        "back" | "forward" | "reload" | "vitals" if facts.typed_in_browser => Verdict::Deny("Blocked: a login was typed in this browser a few minutes ago, so back, forward, reload and vitals are off for 10 minutes (they would send the password again). Open the address you want with `agent-browser open <address>` instead.".into()),
        "batch" | "flow" | "chat" => ask("browser_submit", format!("Run several browser steps at once{site}")),
        _ => Verdict::Allow,
    }
}

fn button_kind(words: &str) -> &'static str {
    let t = format!(" {} ", words.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " "));
    let any = |list: &[&str]| list.iter().any(|w| t.contains(&format!(" {w} ")) || t.contains(&format!(" {w}s ")));
    if any(&["pay", "buy", "purchase", "order", "checkout", "check out", "donate", "pagar", "comprar", "pedido", "transfer", "transferir", "subscribe", "subscribirse", "suscribirse", "suscribir", "trial", "upgrade", "membership", "contratar", "prueba", "activate", "place order", "pay now"]) {
        "pay"
    } else if any(&["send", "reply", "invite", "comment", "share", "enviar", "responder", "compartir", "invitar", "comentar"]) {
        "send_message"
    } else if any(&["post", "publish", "tweet", "publicar"]) {
        "post_public"
    } else if any(&["delete", "remove", "eliminar", "borrar"]) {
        "delete"
    } else {
        "browser_submit"
    }
}

fn risky(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase().replace(|c: char| !c.is_alphanumeric(), " "));
    RISKY_WORDS.iter().any(|w| t.contains(&format!(" {w} ")) || t.contains(&format!(" {w}s ")) || t.contains(&format!(" {w}ed ")))
}

pub(super) fn host(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("").to_string()
}

fn short(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}
