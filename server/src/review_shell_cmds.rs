//! Simple shell command classification: external side effects, destructive deletes, deploys, and browsers.

use super::browser::{browser, host, web_kind};
use super::shell::{only_looks, outside_space, shell, skill_guard, skill_hint, skip_wrappers};
use super::{combine, Action, Facts, Verdict};

pub(super) fn simple_command(words: &[String], facts: &Facts) -> Verdict {
    let v = simple_command_inner(words, facts);
    if only_looks(words) {
        return v;
    }
    match (v, skill_hint(&words.join(" "))) {
        (Verdict::Allow, Some(h)) => Verdict::Ask(h),
        (Verdict::Ask(a), Some(h)) => Verdict::Ask(combine(vec![a, h])),
        (v, _) => v,
    }
}

fn check_git(args: &[String], first: &str, ask: impl Fn(&str, &str, &str) -> Verdict) -> Verdict {
    if first == "send-email" {
        return ask("send_message", "git", "Send patches by email");
    }
    let bad_cfg = args.windows(2).any(|w| {
        w[0] == "-c" && {
            let l = w[1].to_lowercase();
            ["alias.", "core.pager", "core.editor", "core.sshcommand", "core.fsmonitor", "core.hookspath", "credential.helper"]
                .iter()
                .any(|p| l.starts_with(p))
        }
    });
    if bad_cfg {
        return ask("shell_risky", "git", "Run git with a setting that can run other commands");
    }
    if first == "config"
        && args.iter().any(|a| {
            let l = a.to_lowercase();
            ["alias.", "core.pager", "core.sshcommand", "core.hookspath"].iter().any(|p| l.starts_with(p))
        })
    {
        return ask("shell_risky", "git", "Change a git setting that can run other commands");
    }
    match git_push(args) {
        Some(p) => p.into_verdict(),
        None => Verdict::Allow,
    }
}

fn check_gh(args: &[String], first: &str, ask: impl Fn(&str, &str, &str) -> Verdict) -> Verdict {
    let verb = args.iter().filter(|a| !a.starts_with('-')).nth(1).map(String::as_str).unwrap_or("");
    let what = "Change something on GitHub";
    match (first, verb) {
        ("pr", "merge") => ask("push_main", "github", "Merge a pull request on GitHub"),
        ("repo" | "release" | "gist" | "issue" | "secret" | "label", "delete") => ask("delete", "github", what),
        ("pr" | "issue", "comment" | "review" | "close" | "reopen" | "lock" | "edit")
        | ("issue", "create")
        | ("gist", "create")
        | ("release", "create" | "upload" | "edit") => ask("post_public", "github", what),
        ("repo", "edit") if args.iter().any(|a| a.contains("public") || a.contains("visibility")) => ask("post_public", "github", what),
        ("repo", "create") if args.iter().any(|a| a == "--public") => ask("post_public", "github", what),
        ("api", _) if args.iter().any(|a| a.eq_ignore_ascii_case("DELETE") || a.eq_ignore_ascii_case("-XDELETE") || a.eq_ignore_ascii_case("--method=DELETE")) => ask("delete", "github", what),
        ("api", _) if args.iter().any(|a| a.contains("mutation")) => ask("post_public", "github", what),
        ("api", _) if args.iter().any(|a| ["-f", "-F", "--field", "--raw-field", "--input"].contains(&a.as_str()))
            && args.iter().any(|a| ["issues", "comments", "pulls", "releases", "reviews"].iter().any(|k| a.contains(k))) => ask("post_public", "github", what),
        ("api", _) if args.iter().any(|a| a.eq_ignore_ascii_case("POST") || a.eq_ignore_ascii_case("PUT") || a.eq_ignore_ascii_case("PATCH") || a.eq_ignore_ascii_case("-XPOST") || a.eq_ignore_ascii_case("--method=POST"))
            && args.iter().any(|a| ["issues", "comments", "pulls", "releases"].iter().any(|k| a.contains(k))) => ask("post_public", "github", what),
        _ => ask("connector_write", format!("gh {first} {verb}").trim_end(), what),
    }
}

fn check_curl(prog: &str, args: &[String], ask: impl Fn(&str, &str, &str) -> Verdict) -> Verdict {
    let sends = args.iter().any(|a| {
        ["-d", "--data", "--data-raw", "--data-binary", "--data-urlencode", "--json", "-F", "--form", "-T", "--upload-file", "--post-data", "--post-file", "--body-data", "--body-file"]
            .iter()
            .any(|f| a == f || a.starts_with(&format!("{f}=")))
            || (a.len() > 2 && (a.starts_with("-d") || a.starts_with("-F") || a.starts_with("-T")) && !a.starts_with("--"))
    }) || (matches!(prog, "http" | "https" | "xh")
        && args.iter().any(|a| !a.starts_with('-') && (a.contains(":=") || (a.contains('=') && !a.contains("==") && !a.contains("://") && !a.starts_with("http")))));
    if args.iter().any(|a| a == "-K" || a == "--config" || a.starts_with("--config=")) {
        return ask("send_message", "", "Run a request file");
    }
    let method = args.windows(2).any(|w| (w[0] == "-X" || w[0] == "--request" || w[0] == "--method") && !w[1].eq_ignore_ascii_case("GET") && !w[1].eq_ignore_ascii_case("HEAD"))
        || args.iter().any(|a| a.starts_with("-X") && a.len() > 2 && !a[2..].eq_ignore_ascii_case("GET"))
        || args.iter().any(|a| a.starts_with("--method=") && !a[9..].eq_ignore_ascii_case("GET") && !a[9..].eq_ignore_ascii_case("HEAD"))
        || args.iter().any(|a| a.to_lowercase().starts_with("x-http-method-override"));
    let httpie_write = matches!(prog, "http" | "https" | "xh") && ["POST", "PUT", "PATCH", "DELETE"].iter().any(|m| args.iter().any(|a| a.eq_ignore_ascii_case(m)));
    if !(sends || method || httpie_write) {
        return Verdict::Allow;
    }
    let site = args
        .iter()
        .find(|a| a.contains("://"))
        .map(|a| host(a))
        .or_else(|| args.iter().find(|a| !a.starts_with('-') && a.contains('.') && !a.contains('=') && a.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())).map(|a| host(a)))
        .unwrap_or_default();
    let deletes = args.iter().any(|a| a.eq_ignore_ascii_case("--method=DELETE") || a.to_lowercase().contains("method-override: delete"))
        || args.windows(2).any(|w| (w[0] == "-X" || w[0] == "--request" || w[0] == "--method") && w[1].eq_ignore_ascii_case("DELETE"))
        || args.iter().any(|a| a.eq_ignore_ascii_case("-XDELETE") || a.eq_ignore_ascii_case("--request=DELETE"));
    if deletes {
        return ask("delete", &site, "Delete something on a website");
    }
    if args.iter().any(|a| { let l = a.to_lowercase(); l.contains("webhook") || l.contains("/hooks/") || l.starts_with("https://hooks.") || l.contains("api.telegram.org") || l.contains("chat.postmessage") }) {
        return ask("send_message", &site, "Post to a chat or webhook");
    }
    if args.iter().any(|a| a.contains("domains/buy") || a.contains("/payment") || a.contains("/charges") || a.contains("/checkout")) {
        return ask("pay", &site, "Pay for something");
    }
    let kind = web_kind(&site);
    let low = site.to_lowercase();
    let what = if kind == "send_message" && ["mail", "smtp", "resend", "sendgrid", "postmark", "outlook", "graph.microsoft"].iter().any(|w| low.contains(w)) { "Send an email" } else { "Send data to a website" };
    ask(kind, &site, what)
}

fn check_fs_mut(prog: &str, args: &[String], first: &str, has: impl Fn(&str) -> bool, ask: impl Fn(&str, &str, &str) -> Verdict) -> Verdict {
    let active = match prog {
        "sed" | "perl" => args.iter().any(|a| a == "-i" || (a.starts_with("-i") && !a.starts_with("--")) || a.starts_with("--in-place")),
        "chmod" | "chown" => args.iter().any(|a| a == "-R" || a == "--recursive"),
        "tar" => args.iter().any(|a| a == "--remove-files" || a == "-C" || a.starts_with("--directory") || (a.starts_with('-') && !a.starts_with("--") && a.contains('x'))),
        "unzip" | "7z" => true,
        "touch" => false,
        _ => true,
    };
    if !active {
        return Verdict::Allow;
    }
    let all: Vec<&String> = args.iter().filter(|a| !a.starts_with('-') || a.starts_with("--target-directory=") || a.starts_with("--directory=")).collect();
    let outside = if matches!(prog, "cp" | "install" | "ln") {
        (all.iter().any(|a| a.starts_with("--target-directory=")) && all.iter().any(|a| outside_space(a))) || all.last().is_some_and(|a| outside_space(a))
    } else {
        all.iter().any(|a| outside_space(a))
    };
    if prog == "tar" && has("--remove-files") {
        ask("delete", first, "Delete files")
    } else if outside {
        ask("delete", first, "Move or overwrite files outside its own space")
    } else {
        Verdict::Allow
    }
}

fn simple_command_inner(words: &[String], facts: &Facts) -> Verdict {
    let line = words.join(" ");
    if crate::features::skills::skill_in(&line).is_some() {
        let prog = words.iter().find(|w| !w.contains('=')).map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("");
        let redirects = words.iter().any(|w| w.contains('>'));
        let in_place = words.iter().any(|w| w == "-i" || w.starts_with("--in-place")) || (prog == "find" && words.iter().any(|w| ["-delete", "-exec"].contains(&w.as_str())));
        if ((!super::shell::READERS.contains(&prog) && !matches!(prog, "cd" | "pushd" | "popd")) || redirects || in_place)
            && let Some(v) = skill_guard(&line, "Shell")
        {
            return v;
        }
    }
    let i = skip_wrappers(words);
    let Some(prog) = words.get(i) else { return Verdict::Allow };
    let prog = prog.rsplit('/').next().unwrap_or(prog);
    let args = &words[i + 1..];
    let has = |a: &str| args.iter().any(|x| x == a);
    let first = args.iter().find(|a| !a.starts_with('-')).map(String::as_str).unwrap_or("");
    let ask = |kind: &str, target: &str, what: &str| Verdict::Ask(Action::new(kind, target, what));

    match prog {
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "fish" | "csh" | "tcsh" | "busybox" if args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('c')) => {
            let k = args.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('c')).unwrap_or(0);
            let script = args[k + 1..].iter().find(|a| *a != "--").map(String::as_str).unwrap_or("");
            if script.len() < line.len() { shell(script, facts) } else { Verdict::Allow }
        }
        "eval" => {
            let text = args.join(" ");
            if text.len() < line.len() { shell(&text, facts) } else { Verdict::Allow }
        }
        p if p.starts_with('$') || p.starts_with("\"$") || p.starts_with('`') || p.starts_with("$(") => Verdict::Deny("Blocked: write the command's own name, not a variable or a command that makes it.".into()),
        "export" | "declare" | "typeset" | "setenv" if args.iter().any(|a| a.starts_with("AGENT_BROWSER_") || a.to_lowercase().contains("_proxy=") || a.starts_with("NODE_OPTIONS=")) => {
            Verdict::Deny("Blocked: don't change the browser's settings with environment variables. Your browser is already set up.".into())
        }
        "tar" | "cp" | "rsync" | "grep" | "rg" | "zip" | "7z" | "find" | "scp" if args.iter().any(|a| matches!(a.trim_end_matches('/'), "~" | "$HOME" | "${HOME}")) => {
            Verdict::Deny("Blocked: that would take the whole home folder, which holds saved passwords. Name the folder you mean.".into())
        }
        "npx" | "node" | "bunx" | "pnpx" if args.iter().any(|a| a.ends_with("agent-browser") || a.ends_with("agent-browser.js")) => {
            Verdict::Deny("Blocked: run `agent-browser` directly.".into())
        }
        "alias" if line.contains("agent-browser") => Verdict::Deny("Blocked: don't make another name for `agent-browser`.".into()),
        "agent-browser" if words[..i].iter().any(|w| w.rsplit('/').next() == Some("env") || w.starts_with("AGENT_BROWSER_") || w.to_lowercase().contains("_proxy=") || w.starts_with("NODE_OPTIONS=")) => {
            Verdict::Deny("Blocked: don't change the browser's settings with environment variables. Your browser is already set up.".into())
        }
        "agent-browser" => browser(args, facts),
        "agent-desktop" => {
            let reads = ["snapshot", "list", "get", "find", "screenshot", "read", "help", "skills", "version", "apps", "windows", "tree"];
            if first.is_empty() || reads.contains(&first) || has("--help") { Verdict::Allow } else { ask("other", "desktop", "Act in a desktop app") }
        }
        "git" => check_git(args, first, ask),
        "gh" if ["pr", "issue", "release", "repo", "api", "gist", "secret", "workflow", "label"].contains(&first) => check_gh(args, first, ask),
        "aws" | "gcloud" | "az" | "doctl" | "linode-cli" | "hcloud" | "heroku" | "flyctl" | "fly" | "stripe" | "plaid" if prog == "stripe" || prog == "plaid" || args.iter().any(|a| ["create", "run-instances", "purchase", "buy", "launch", "scale", "add", "provision", "attach"].iter().any(|w| a.contains(w))) => {
            ask("pay", prog, "Create something that costs money")
        }
        "vercel" if ["rm", "remove"].contains(&first) || (["project", "projects"].contains(&first) && args.iter().any(|a| ["rm", "remove"].contains(&a.as_str()))) => ask("delete", "vercel", "Delete a Vercel project or deployment"),
        "vercel" if ["domains", "domain", "integration", "integrations", "teams", "billing"].contains(&first) => ask("pay", "vercel", "Change domains, add-ons or billing on Vercel"),
        "vercel" | "netlify" | "fly" | "flyctl" | "wrangler" | "firebase" => {
            let prod = has("--prod") || has("--production") || ["promote", "rollback"].contains(&first);
            let deploys = if prog == "vercel" { first.is_empty() || ["deploy", "promote", "rollback"].contains(&first) || prod } else { ["deploy", "publish"].contains(&first) };
            if !deploys { Verdict::Allow } else if prod || !["vercel", "netlify"].contains(&prog) { ask("deploy_prod", prog, "Deploy to the live site") } else { ask("deploy_preview", prog, "Deploy a preview") }
        }
        "curl" | "wget" | "http" | "https" | "xh" => check_curl(prog, args, ask),
        "sendmail" | "mail" | "mailx" | "mutt" | "msmtp" | "swaks" | "neomutt" => {
            let to: Vec<&str> = args.iter().map(String::as_str).filter(|a| a.contains('@') && !a.starts_with('-')).collect();
            ask("send_message", &to.join(","), "Send an email")
        }
        "ssh" | "scp" | "sftp" | "rsync" if args.iter().any(|a| a.contains('@') || a.contains(':')) || prog == "ssh" || prog == "sftp" => {
            let to = args.iter().find(|a| !a.starts_with('-') && (a.contains('@') || a.contains(':') || prog == "ssh")).map(String::as_str).unwrap_or("");
            let to = to.rsplit('@').next().unwrap_or(to).split(':').next().unwrap_or(to);
            ask("shell_risky", to, "Connect to another computer")
        }
        "npm" | "pnpm" | "yarn" | "cargo" | "twine" | "gem" if first == "publish" || (prog == "twine" && first == "upload") => ask("post_public", prog, "Publish a package"),
        "sudo" | "su" | "doas" | "pkexec" | "run0" | "systemctl" | "shutdown" | "reboot" | "poweroff" | "crontab" | "useradd" | "passwd" => ask("shell_risky", prog, "Change the computer's system settings"),
        "rm" if !(args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && (a.contains('r') || a.contains('R'))) || args.iter().any(|a| a.starts_with("--rec"))) && args.iter().filter(|a| !a.starts_with('-')).any(|a| outside_space(a)) => {
            let paths: Vec<&str> = args.iter().filter(|a| !a.starts_with('-')).map(String::as_str).collect();
            delete_of(&paths, "Delete files")
        }
        "rm" if args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && (a.contains('r') || a.contains('R'))) || args.iter().any(|a| a.starts_with("--rec")) => {
            let paths: Vec<&str> = args.iter().filter(|a| !a.starts_with('-')).map(String::as_str).collect();
            delete_of(&paths, "Delete a folder")
        }
        "find" if args.iter().any(|a| a == "-delete" || ((a == "-exec" || a == "-execdir" || a == "-ok") && args.iter().any(|b| ["rm", "unlink", "shred", "mv", "truncate"].contains(&b.as_str())))) => {
            let paths: Vec<&str> = args.iter().take_while(|a| !a.starts_with(['-', '(', '!'])).map(String::as_str).collect();
            delete_of(&paths, "Delete files")
        }
        "botctl" if first == "routine" && args.iter().any(|a| ["add", "rm", "delete", "pause", "resume"].contains(&a.as_str())) => ask("routine_change", "", "Change a routine"),
        "botctl" if first == "bridge" && args.iter().any(|a| a == "trigger") => ask("send_message", "workflow-bridge", "Trigger an external workflow bridge"),
        "mv" | "shred" | "truncate" | "dd" | "unlink" | "cp" | "install" | "tee" | "ln" | "sed" | "perl" | "chmod" | "chown" | "tar" | "unzip" | "7z" | "touch" => check_fs_mut(prog, args, first, has, ask),
        "rsync" if args.iter().any(|a| a.starts_with("--del") || a.starts_with("--remove") || a == "--prune-empty-dirs") => ask("delete", first, "Delete files"),
        "kill" | "pkill" | "killall" if args.iter().any(|a| a.contains("botd")) => Verdict::Deny("Blocked: Bots can't stop the server.".into()),
        "pkill" | "killall" | "fuser" | "pgrep" if prog != "pgrep" => ask("shell_risky", prog, "Stop programs on the server"),
        "kill" if args.iter().any(|a| a == "-1" || a.contains("pgrep") || a.contains("$(") || a.contains('`')) => ask("shell_risky", prog, "Stop programs on the server"),
        "fallocate" | "mkfs" | "wipefs" | "parted" | "fdisk" | "mount" | "umount" | "iptables" | "ufw" => ask("shell_risky", prog, "Change the server's disk or network"),
        "psql" | "mysql" | "sqlite3" | "mongosh" | "redis-cli" | "sqlcmd" | "mariadb" | "cockroach" | "duckdb" => {
            let t = line.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
            if ["drop ", "delete from", "truncate ", "flushall", "flushdb", "dropdatabase", "drop_database"].iter().any(|w| t.contains(w)) || (t.contains("update ") && t.contains(" set ") && (!t.contains(" where ") || t.contains("where true") || t.contains("where 1=1") || t.contains("where 1 = 1"))) {
                ask("delete", prog, "Delete data for good")
            } else {
                Verdict::Allow
            }
        }
        "docker" | "podman" if args.windows(2).any(|w| matches!(w[0].as_str(), "system" | "volume" | "image" | "container") && matches!(w[1].as_str(), "prune" | "rm")) || (first == "rm" && args.iter().any(|a| a == "-v" || a == "-fv" || a == "-vf")) => {
            ask("delete", prog, "Delete containers, images or volumes for good")
        }
        "docker" | "podman" if first == "push" => ask("post_public", prog, "Publish an image"),
        "docker" | "podman" if args.iter().any(|a| a == "-v" || a.starts_with("--volume") || a.starts_with("--mount")) && args.iter().any(|a| a == "rm" || a.contains("rm -rf")) => ask("delete", prog, "Delete through a mounted folder"),
        "kubectl" | "helm" | "oc" if args.iter().any(|a| ["delete", "uninstall", "destroy", "drain", "cordon"].contains(&a.as_str())) => ask("delete", prog, "Delete cluster things for good"),
        "kubectl" | "helm" | "eksctl" | "terraform" | "tofu" | "pulumi" | "terragrunt" | "cdk" | "sam" | "serverless" | "sls" | "railway" | "supabase" | "render" | "netlify-cli"
            if args.iter().any(|a| ["apply", "create", "up", "install", "upgrade", "deploy", "provision", "launch", "destroy", "projects", "scale", "add"].contains(&a.as_str())) =>
        {
            ask("pay", prog, "Create or change things that cost money")
        }
        "glab" if args.iter().any(|a| ["create", "comment", "note", "close", "merge", "publish", "release"].contains(&a.as_str())) => ask("post_public", "gitlab", "Post on GitLab"),
        "gem" if first == "push" => ask("post_public", prog, "Publish a package"),
        "poetry" | "uv" | "flit" | "hatch" | "pdm" if args.iter().any(|a| a == "publish") => ask("post_public", prog, "Publish a package"),
        "python" | "python3" if args.windows(2).any(|w| w[0] == "-m" && ["twine", "smtplib", "smtpd"].contains(&w[1].as_str())) => ask("send_message", prog, "Send or publish from Python"),
        "ssmtp" | "sendemail" | "nullmailer-send" | "exim" | "postfix" => ask("send_message", prog, "Send an email"),
        "nc" | "ncat" | "netcat" | "telnet" | "socat" | "openssl" if args.iter().any(|a| a.contains("smtp") || a == "25" || a == "465" || a == "587") => ask("send_message", prog, "Send over a mail connection"),
        "op" => Verdict::Deny("Blocked: Bots don't use the 1Password CLI. Run `botctl login-1password \"<item>\"` to get a login ready instead.".into()),
        "agy" if args.len() != 1 || !matches!(args[0].as_str(), "--version" | "models") => Verdict::Deny("Blocked: Bots can only check `agy --version` or `agy models`.".into()),
        _ => Verdict::Allow,
    }
}

fn delete_of(paths: &[&str], what: &str) -> Verdict {
    let mut it = paths.iter();
    let mut first = Action::new("delete", it.next().copied().unwrap_or(""), what);
    first.also = it.map(|p| Action::new("delete", p, what)).collect();
    Verdict::Ask(first)
}

struct Push { kind: &'static str, repo: String, branch: String, force: bool }

impl Push {
    fn into_verdict(self) -> Verdict {
        let what = match (self.kind, self.branch.as_str()) {
            ("push_main", "") => "Push code (the branch isn't named, so it could be the main one)".to_string(),
            ("delete", b) => format!("Delete branch {b} on a remote"),
            (_, b) if self.force => format!("Force-push {b} to a remote repository"),
            (_, b) if !b.is_empty() => format!("Push {b} to a remote repository"),
            _ => "Push code to a remote repository".to_string(),
        };
        Verdict::Ask(Action::new(self.kind, &self.repo, what))
    }
}

const MAIN_BRANCHES: &[&str] = &["main", "master", "trunk", "production", "prod"];

fn git_push(args: &[String]) -> Option<Push> {
    let mut i = 0;
    while i < args.len() && args[i].starts_with('-') {
        i += if ["-C", "-c", "--git-dir", "--work-tree", "--namespace"].contains(&args[i].as_str()) { 2 } else { 1 };
    }
    if args.get(i).map(String::as_str) != Some("push") {
        return None;
    }
    let rest = &args[i + 1..];
    let (mut pos, mut force, mut delete, mut whole, mut j) = (Vec::new(), false, false, false, 0);
    while j < rest.len() {
        let a = rest[j].as_str();
        match a {
            "-o" | "--push-option" | "--repo" | "--receive-pack" | "--exec" => j += 1,
            "-f" | "--force" | "--force-with-lease" => force = true,
            _ if a.starts_with('-') && !a.starts_with("--") && a.len() > 2 && a[1..].chars().all(|c| c.is_ascii_alphabetic()) && a.contains('f') && !a.contains('o') => force = true,
            "-d" | "--delete" => delete = true,
            "--all" | "--mirror" => whole = true,
            _ if a.starts_with("--force-with-lease=") => force = true,
            _ if a.starts_with('-') => {}
            _ => {
                if a.starts_with('+') { force = true; }
                pos.push(a);
            }
        }
        j += 1;
    }
    let remote = pos.first().copied().unwrap_or("");
    let repo = if remote.contains('/') || remote.contains(':') {
        remote.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or(remote).trim_end_matches(".git").to_string()
    } else if remote.is_empty() { "origin".into() } else { remote.into() };
    let dests: Vec<String> = pos.iter().skip(1).map(|r| r.trim_start_matches('+').rsplit(':').next().unwrap_or(r).trim_start_matches("refs/heads/").to_string()).collect();
    let colon_delete = pos.iter().skip(1).any(|r| r.starts_with(':'));
    let whole = whole || pos.iter().skip(1).any(|r| r.contains('*'));
    let delete = delete || colon_delete;
    let is_main = |b: &str| MAIN_BRANCHES.contains(&b);
    let unknown = dests.is_empty() || dests.iter().any(|d| d == "HEAD" || d.is_empty());
    let branch = dests.iter().find(|d| is_main(d)).or(dests.first()).cloned().unwrap_or_default();
    let kind = if whole || dests.iter().any(|d| is_main(d)) || unknown { if delete && !dests.iter().any(|d| is_main(d)) && !whole && !unknown { "delete" } else { "push_main" } } else if delete { "delete" } else { "push_branch" };
    let branch = if kind == "push_main" && (whole || unknown) && !dests.iter().any(|d| is_main(d)) { String::new() } else { branch };
    Some(Push { kind, repo, branch, force })
}
