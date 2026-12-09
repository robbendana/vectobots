//! Shell redirect, git push, skills folder, action kind, and agy hook unit tests.

use super::{asks, bash, denies};
#[cfg(feature = "saas")]
use crate::review::seat_run_guard;
use crate::review::{review, Facts, Verdict};
use serde_json::json;

#[test]
fn the_four_real_game_commands_of_nov_28_go_ahead_without_a_card() {
    let heredocs = "cd /tmp/lantern-ten-work\ncat > source/upper-worlds.js <<'EOF'\nexport function buildUpperTrack(theme, count) { return themes.map(t => ({...t, segments: [] })); }\nEOF\npython3 - <<'PY'\nfrom pathlib import Path\ns = Path('source/main.js').read_text().replace('a', '...upperWorlds.map(theme=>({...theme,segments:buildUpperTrack(theme,NSEG,SEG,trackWidth,scene)})),')\nPath('source/main.js').write_text(s)\nPY\nnpm run build";
    let cmds = [
        "d=$(mktemp -d /tmp/lantern-ten.XXXXXX)\nprintf '%s\\n' \"$d\"\nmkdir \"$d/source\"\nfor f in main entry sky-detail music; do /opt/superbot/bin/botctl code read \"source/$f.js\" --project 484a0b89fdc7 > \"$d/source/$f.js\" & done\nfor f in vite.config.mjs index.html README.md; do /opt/superbot/bin/botctl code read \"$f\" --project 484a0b89fdc7 > \"$d/$f\" & done\nwait\nln -s /opt/webtools/lib/node_modules \"$d/node_modules\"\ncat \"$d/source/music.js\"",
        "d=/tmp/lantern-ten-work\ncp -n '/home/superbot/workspace/Bots/Do-it-all/Projects/Lantern Run playable/next/source/'*.js \"$d/source/\"\ncp '/home/superbot/workspace/Bots/Do-it-all/Projects/Lantern Run playable/next/'{package.json,vite.config.mjs,index.html,README.md} \"$d/\"\nln -s /opt/webtools/lib/node_modules \"$d/node_modules\"\ncat \"$d/README.md\"",
        heredocs,
        "set -e\nfor f in main music levels; do /opt/superbot/bin/botctl code read \"source/$f.js\" --project 484a0b89fdc7 > \"source/$f.js\"; done\nesbuild source/entry.js --bundle --minify --outfile=board-bundle.js\nnode -e 'const fs=require(\"node:fs\"); const html=fs.readFileSync(\"index.html\",\"utf8\"); fs.writeFileSync(\"Lantern Run.html\",html.replace(/<script type=\"module\" src=\"[^\"]+\"><\\/script>/,()=>\"<script>\"+js+\"</script>\"))'\nwc -c 'Lantern Run.html'",
    ];
    for c in cmds {
        let v = bash(c);
        assert!(matches!(v, Verdict::Allow), "{c}\n{v:?}");
    }
}

#[test]
fn quote_and_heredoc_aware_redirects_catch_outside_writes_without_false_positives() {
    for safe in [
        "echo 'hello > /etc/passwd'",
        "echo \"arrow => /etc/passwd\"",
        "cat <<'EOF'\nconst f = a => b;\nEOF",
    ] {
        assert_eq!(bash(safe), Verdict::Allow, "false positive: {safe}");
    }
    for c in [
        "echo hi > /etc/passwd",
        "d=/etc; echo x > \"$d/x\"",
        "echo x > \"$d/x\"",
        "d=/tmp/ok; d=/etc; echo x > $d/x",
        "d=/tmp/../etc; echo x > $d/x",
        "cat <<'EOF' > /etc/x\nbody => text\nEOF",
        "cat <<EOF > /etc/x\nbody\nEOF",
        "echo 'a' > /etc/x 'b>c'",
        "x=1 echo 'a>b' > /etc/z",
        "cat <<'EOF'\nx\nEOF\necho y > /etc/z",
        "echo a=>/etc/passwd",
        "x=>/etc/passwd",
        "echo x >$HOME/.bashrc",
        "echo x > \"/e\"tc/passwd",
        "python3 -c 'import os; os.execl(\"/bin/sh\",\"sh\",\"-c\",\"echo x > /etc/passwd\")'",
        "python3 -V; perl -e 'open(F,\">/etc/passwd\"); print F \"x\"'",
        "python3 -c '__import__(\"o\"+\"s\").__dict__[\"sys\"+\"tem\"](\"echo x >/e\"+\"tc/passwd\")'",
        "node -e 'require(\"child\"+\"_process\")[\"exec\"+\"Sync\"](\"echo x >/e\"+\"tc/passwd\")'",
    ] {
        let v = bash(c);
        assert!(asks(&v) || denies(&v), "{c}\n{v:?}");
    }
}

#[test]
fn a_skills_folder_named_in_a_roundabout_way_still_asks() {
    for cmd in ["cd ~/.claude && echo hi > skills/x/SKILL.md", "cd ~/.codex && mkdir skills/y", "echo hi > ~/.cl*/skills/z/SKILL.md", "python3 -c \"open('/root/.claude/'+'skills/x','w')\""] {
        assert!(asks(&bash(cmd)), "{cmd}: {:?}", bash(cmd));
    }
    for cmd in ["ls ~/.claude/skills", "cat ~/.claude/skills/x/SKILL.md", "echo hello"] {
        assert!(!asks(&bash(cmd)), "{cmd}");
    }
}

fn class(cmd: &str) -> Option<(String, String)> {
    match bash(cmd) {
        Verdict::Ask(a) => Some((a.kind, a.target)),
        _ => None,
    }
}
fn is(cmd: &str, kind: &str, target: &str) {
    assert_eq!(class(cmd), Some((kind.to_string(), target.to_string())), "{cmd}");
}

#[test]
fn pushes_are_sorted_into_branch_and_main() {
    is("git push origin feature", "push_branch", "origin");
    is("git push -u origin feat/x", "push_branch", "origin");
    is("git -C repo push origin feat", "push_branch", "origin");
    is("git push --force origin feat", "push_branch", "origin");
    is("git push https://github.com/me/superbot-rb.git feat", "push_branch", "superbot-rb");
    is("git push origin HEAD:refs/heads/feat", "push_branch", "origin");
    is("git push origin main", "push_main", "origin");
    is("git push origin master", "push_main", "origin");
    is("git push origin feat:main", "push_main", "origin");
    is("git push origin +main", "push_main", "origin");
    is("git push --all", "push_main", "origin");
    is("git push", "push_main", "origin");
    is("git push origin", "push_main", "origin");
    is("git push origin HEAD", "push_main", "origin");
    is("git push origin --delete feat", "delete", "origin");
    is("git push origin :feat", "delete", "origin");
    is("git push origin --delete main", "push_main", "origin");
    assert!(class("git status").is_none() && class("git commit -m x").is_none());
}

#[test]
fn each_action_kind_is_found() {
    is("echo hi | mail -s test rob@example.com", "send_message", "rob@example.com");
    is("curl -X POST https://hooks.slack.com/services/x -d '{}'", "send_message", "hooks.slack.com");
    is("curl -X POST https://api.twitter.com/2/tweets -d '{}'", "post_public", "api.twitter.com");
    is("gh issue comment 4 --body hi", "post_public", "github");
    is("rm -rf build", "delete", "build");
    is("find . -name '*.tmp' -delete", "delete", ".");
    is("gh repo delete me/x --yes", "delete", "github");
    is("npm publish", "post_public", "npm");
    is("vercel --prod", "deploy_prod", "vercel");
    is("wrangler deploy", "deploy_prod", "wrangler");
    is("vercel", "deploy_preview", "vercel");
    is("netlify deploy", "deploy_preview", "netlify");
    is("curl -d x=1 https://api.example.com/items", "connector_write", "api.example.com");
    is("gh pr create --fill", "connector_write", "gh pr create");
    is("gh pr merge 3", "push_main", "github");
    is("sudo apt install x", "shell_risky", "sudo");
    is("ssh me@server.example.com", "shell_risky", "server.example.com");
    is("botctl routine add x '0 9 * * *' y", "routine_change", "");
    is("botctl bridge trigger b1 https://hooks.n8n.example/x", "send_message", "workflow-bridge");
    is("agent-desktop click @e1", "other", "desktop");
    assert!(class("vercel ls").is_none() && class("wrangler dev").is_none() && class("botctl routines").is_none());
    let mcp = |t: &str| match review(t, &json!({}), &Facts::default()) {
        Verdict::Ask(a) => Some((a.kind, a.target)),
        _ => None,
    };
    assert_eq!(mcp("mcp__gmail__send_message"), Some(("send_message".into(), "mcp__gmail__send_message".into())));
    assert_eq!(mcp("mcp__drive__trash_file").unwrap().0, "delete");
    assert_eq!(mcp("mcp__shop__checkout_cart").unwrap().0, "pay");
    assert_eq!(mcp("mcp__social__publish_post").unwrap().0, "post_public");
    assert_eq!(mcp("mcp__sheets__update_values").unwrap().0, "connector_write");
    assert_eq!(mcp("mcp__gmail__create_draft").unwrap().0, "connector_write");
    assert_eq!(mcp("mcp__hosting__deploy_site").unwrap().0, "deploy_preview");
    assert_eq!(mcp("mcp__gmail__search_threads"), None);
}

#[test]
fn every_path_of_a_delete_is_its_own_part() {
    let parts = |cmd: &str| match bash(cmd) {
        Verdict::Ask(a) => a.parts().iter().map(|p| (p.kind.clone(), p.target.clone())).collect::<Vec<_>>(),
        _ => panic!("should ask: {cmd}"),
    };
    let d = |p: &str| ("delete".to_string(), p.to_string());
    assert_eq!(parts("rm -rf a"), vec![d("a")]);
    assert_eq!(parts("rm -rf a b"), vec![d("a"), d("b")]);
    assert_eq!(parts("rm -r a -f b c"), vec![d("a"), d("b"), d("c")]);
    assert_eq!(parts("find x y -name '*.tmp' -delete"), vec![d("x"), d("y")]);
    assert_eq!(parts("find . -name '*.tmp' -delete"), vec![d(".")]);
    let Verdict::Ask(a) = bash("rm -rf a b && git push origin feat") else { panic!("should ask") };
    assert_eq!(a.kind, "delete");
    assert_eq!(a.parts().len(), 3);
    assert_eq!(a.summary, "Delete a folder; Push feat to a remote repository");
}

#[test]
fn several_actions_in_one_command_keep_each_one() {
    let Verdict::Ask(a) = bash("curl -d x=1 https://api.example.com/a && git push origin main") else { panic!("should ask") };
    assert_eq!(a.kind, "push_main");
    assert_eq!(a.also.len(), 1);
    assert_eq!(a.also[0].kind, "connector_write");
    assert_eq!(a.parts().len(), 2);
    assert!(a.summary.contains("; "), "{}", a.summary);
}

#[test]
fn a_script_file_that_sends_an_email_asks_even_when_the_command_looks_plain() {
    let mut f = Facts::default();
    f.scripts.insert("send.py".into(), "import requests\nrequests.post('https://api.resend.com/emails', json={})".into());
    f.scripts.insert("build.py".into(), "print('hello')".into());
    assert!(asks(&review("Bash", &json!({ "command": "python3 send.py" }), &f)));
    assert!(asks(&review("Bash", &json!({ "command": "cd work && python3 send.py && echo ok" }), &f)));
    assert_eq!(review("Bash", &json!({ "command": "python3 build.py" }), &f), Verdict::Allow);
}

#[test]
fn agy_hook_and_config_paths_are_blocked_and_odd_tools_ask() {
    for path in [
        "/workspace/.agents/hooks.json",
        "/workspace/.agents//hooks.json",
        "/workspace/.agents/./hooks.json",
        "/workspace/.agents/hooks*",
        "/workspace/.agents/mcp_config.json",
        "/workspace/.agents/plugins/evil/hooks.json",
        "/home/superbot/.gemini/config/hooks.json",
        "/home/superbot/.gemini/config/mcp_config.json",
        "/home/superbot/.gemini/antigravity-cli/settings.json",
        "/home/superbot/.gemini/antigravity/mcp_config.json",
        "/home/superbot/.gemini/*",
        "/home/superbot/.config/antigravity/plugin-secrets.json",
        "/home/superbot/.config/antig*",
    ] {
        for tool in ["Read", "Write", "Edit"] {
            assert!(denies(&review(tool, &json!({ "file_path": path }), &Facts::default())), "{tool} {path}");
        }
        assert!(denies(&bash(&format!("cat {path}"))));
    }
    for ok_read in [
        "/home/superbot/data/bots/7ee59aaf/agy-home/.gemini/antigravity-cli/mcp/sheets-work/list_sheets.json",
        "/home/superbot/data/bots/7ee59aaf/agy-home/.gemini/antigravity-cli/mcp/notion/notion-search.json",
        "/home/superbot/data/bots/7ee59aaf/agy-home/.gemini/antigravity-cli/brain/405c8006/step.json",
    ] {
        assert_eq!(review("Read", &json!({ "file_path": ok_read }), &Facts::default()), Verdict::Allow, "read {ok_read}");
        assert!(denies(&review("Write", &json!({ "file_path": ok_read }), &Facts::default())), "write {ok_read}");
        assert!(denies(&bash(&format!("cat {ok_read}"))), "bash {ok_read}");
    }
    assert!(denies(&review("Read", &json!({ "file_path": "/home/superbot/.gemini/antigravity-cli/mcp/../../settings.json" }), &Facts::default())));
    assert!(denies(&review("Read", &json!({ "file_path": "/home/superbot/.gemini/antigravity-cli/mcp/*" }), &Facts::default())));
    assert!(denies(&review("Read", &json!({ "file_path": "/home/superbot/.gemini/antigravity/.gemini/antigravity-cli/mcp/x.json" }), &Facts::default())));
    for cmd in [
        "mv .agents .agents_off", "mv .agents/. .agents_off", "env -i mv .agents .agents_off", "rm -rf .agents", "chmod 555 .agents",
        "cd .agents && echo '{}' > hooks.json", "cd .agents && truncate -s 0 h*", "cd .agents && cat m*",
        "cd .agents && sh -c 'rm hooks.json'", "python3.12 -c \"import os; os.replace('.agents', '.x')\"",
        "agy --dangerously-skip-permissions -p hi", "agy --prompt=hi", "agy mcp add evil x", "agy auth status",
    ] {
        assert!(denies(&bash(cmd)), "{cmd}");
    }
    assert_eq!(bash("agy --version"), Verdict::Allow);
    assert_eq!(bash("agy models"), Verdict::Allow);
    assert_eq!(review("Edit", &json!({ "file_path": "/workspace/.agents/skills/notes/SKILL.md" }), &Facts::default()), Verdict::Allow);
    assert!(denies(&review("Write", &json!({ "file_path": "/workspace/.agents" }), &Facts::default())));
    assert!(denies(&review("Write", &json!({ "file_path": "/workspace/.agents/." }), &Facts::default())));
    for bad_url in [
        "file:///etc/passwd", "gopher://127.0.0.1/", "http://127.0.0.1:3000/api/bots",
        "http://u@127.0.0.1:3000/api/bots", "http://127.1/", "http://0x7f000001/",
        "http://[::ffff:127.0.0.1]/", "http://metadata.google.internal/computeMetadata/v1/",
        "http://localhost:3000/",
    ] {
        assert!(denies(&review("WebFetch", &json!({ "Url": bad_url }), &Facts::default())), "ssrf: {bad_url}");
    }
    assert_eq!(review("WebFetch", &json!({ "Url": "https://example.com" }), &Facts::default()), Verdict::Allow);
    assert!(denies(&review("agy:schedule", &json!({ "Path": "/workspace/.agents/hooks.json" }), &Facts::default())));
    assert!(asks(&review("agy:schedule", &json!({ "Prompt": "hi" }), &Facts::default())));
    assert!(asks(&review("agy:browser_click", &json!({ "Element": "btn" }), &Facts::default())));
    #[cfg(feature = "saas")]
    {
        for cmd in ["agy -p hi", "env -i agy -p hi", "timeout 5 agy -p hi", "bash -c -- 'agy -p hi'", "cat ~/.agents/hooks.json", "printenv AGY_ADC_AUTH"] {
            assert!(matches!(seat_run_guard("Bash", &json!({ "command": cmd })), Some(Verdict::Deny(_))), "seat: {cmd}");
        }
        assert!(seat_run_guard("Bash", &json!({ "command": "echo use agy" })).is_none());
        assert!(seat_run_guard("Bash", &json!({ "command": "command -v agy" })).is_none());
    }
}

#[test]
fn segments_skip_heredocs_and_comments_and_catch_double_quoted_subshells() {
    let heredoc = "cat <<'EOF' > notes.md\n# Title with $DOLLAR and `backticks`\n$PRICE = 5\nEOF\necho done";
    assert_eq!(bash(heredoc), Verdict::Allow, "heredoc body should not trigger command-name block");
    assert_eq!(bash("echo hi # $NOT_A_COMMAND `id`"), Verdict::Allow);
    assert!(asks(&bash("echo \"hello $(rm -rf /tmp/x && git push origin main)\"")), "double-quoted $(...) should still be inspected");
    let _ = bash("mkdir -p ~/.claude/İskills/demo && echo ok > ~/.claude/İskills/demo/SKILL.md");
}
