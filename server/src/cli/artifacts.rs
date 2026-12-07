//! `botctl artifact` commands: show visual work to the user for approval.

use super::Api;

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Showing work for review (dashboards, pages, boards, plans, mockups, logos, documents, presentations):
  botctl artifact publish --file <path> --title "<title>" [--type dashboard] [--note "<what is in it / what changed>"] [--id <artifact id>] [--preview <png/jpg/webp>] [--job <job id>]
                                                   Show a file (html, svg, md, png, jpg, webp, gif; 5 MB) to the user. Returns at once;
                                                   the decision arrives later as a new message. Use --id to publish a new version.
  botctl artifact publish ... --kind file|page|design|dashboard|whiteboard|canvas [--job <job id>] [--project <sprint id>]
                                                   What kind of result it is (default: from --type). `--kind file` takes any file type.
  botctl artifact publish ... --stage wireframe    A quick grey layout sketch first, for big or new work. Then publish the polished
                                                   version with --id <id> --stage final (the default stage).
  botctl artifact publish ... --height <px> [--phone-height <px>]
                                                   The page's full height at laptop (1280) and phone (390) width, from
                                                   page-shot. The app draws the frame that tall, so the user's comment
                                                   pins stay on their spot.
  botctl artifact publish ... --preview <file>     A picture of the page (png, jpg or webp, 2 MB at most), e.g. shot-1280.png from
                                                   `page-shot page.html shot`. The user sees it on their Today page.
  botctl hand-in <file> [--title "<title>"] [--note "<what it is>"] [--id <artifact id>] [--job <job id>]
                                                   Hand in a file (any type, 25 MB at most) that needs the user's taste or a decision.
                                                   It waits in their Library "To review". Same as `artifact publish --kind file`.
  botctl doc replace --id <doc id> --old "<passage exactly as it is now>" --new "<new words>" [--note "<what you changed>"]
                                                   Edit ONE passage of a Doc the user asked you to change. The user sees it as a change
                                                   they can keep or put back. Use this, not a new publish, when asked to change a passage.
  botctl sheet show --id <sheet id> [--range A1:D20]
                                                   Read the cells of a Sheet (csv or tsv), one per line with its address, like B3: words.
  botctl sheet set --id <sheet id> --base <version you read> --set "B3=new words" [--set "B4=more words" ...] [--note "<what you changed>"]
                                                   Change cells of a Sheet the user asked you to change. The user sees each as a change they
                                                   can keep or put back. --base is required (`sheet show` prints it). A cell edited since that version is left alone and named.
  botctl doc read --id <doc id>                    The Doc's newest text, its version, and how many of your changes still wait for the user.
                                                   Read it first when the user may have typed in it since you last looked.
  botctl doc insert --id <doc id> [--after "<passage>"] --text "<new words>" [--note "<what you added>"]
                                                   Add new words under the paragraph holding <passage> (no --after: at the end). The user can keep or put back.
  botctl artifact kit                              Offline design kit: Tailwind, Chart.js, Lucide icons, Inter font (URLs to use in pages)
  botctl artifact template <name> [--out <path>]   Copy a starting file into your folder: dashboard, live-dashboard, landing-page, kanban, slides,
                                                   logo, wireframe, components, whiteboard, canvas
  botctl artifact publish --kind whiteboard --file flow.json --title "<title>" [--id <id>]
                                                   A diagram (boxes and arrows) the user can comment on and edit. The file is a small JSON
                                                   scene; `botctl artifact guide whiteboard` has the format.
  botctl artifact publish --kind canvas --file design.json --title "<title>" [--id <id>]
                                                   Screens and graphics as artboards on one canvas (phone, laptop, any size) the user can
                                                   comment on and edit by hand. A small JSON scene; `botctl artifact guide canvas` has the format.
  botctl artifact scene <id> [--version N]         Read the newest scene of your whiteboard or design as JSON (it holds the user's edits), or an older version.
  botctl artifact list                             Your artifacts and their status
  botctl artifact guide [type]                     Design rules (types: dashboard, landing-page, website, kanban, project-plan,
                                                   mockup, logo, document, presentation, whiteboard, canvas; "all" for everything)"#;

/// Starting files: (name, file extension, contents). The same files are the samples in docs/examples/artifacts/.
const TEMPLATES: &[(&str, &str, &str)] = &[
    ("dashboard", "html", include_str!("../../../docs/examples/artifacts/dashboard-practice.html")),
    ("live-dashboard", "html", include_str!("../../../docs/examples/artifacts/live-dashboard.html")),
    ("landing-page", "html", include_str!("../../../docs/examples/artifacts/landing-coaching.html")),
    ("kanban", "html", include_str!("../../../docs/examples/artifacts/kanban-relaunch.html")),
    ("slides", "html", include_str!("../../../docs/examples/artifacts/slides-deck.html")),
    ("logo", "svg", include_str!("../../../docs/examples/artifacts/logo-options.svg")),
    ("wireframe", "html", include_str!("../../../docs/examples/artifacts/wireframe.html")),
    ("components", "html", include_str!("../../../web/kit/components.html")),
    ("whiteboard", "json", include_str!("../../../docs/examples/artifacts/whiteboard-flow.json")),
    ("canvas", "json", include_str!("../../../docs/examples/artifacts/design-canvas.json")),
];

/// The design kit, served by botd without a login. Use these URLs in pages (they start with a slash).
pub const KIT: &str = "Design kit (works offline, served by the app; use these exact paths in your page):
  <link rel=\"stylesheet\" href=\"/kit/inter.css\">                  Inter font (variable, all weights)
  <script src=\"/kit/tailwind-3.4.17.js\"></script>                  Tailwind CSS (put tailwind.config in a script right after it)
  <script src=\"/kit/chart-4.4.1.umd.min.js\"></script>              Chart.js
  <script src=\"/kit/lucide-0.468.0.min.js\"></script>               Lucide icons: <i data-lucide=\"calendar\"></i> then lucide.createIcons()
  <script src=\"/kit/live.js\"></script>                            Live data: MB.live(function (data) { draw(data) }). See botctl help.
  /kit/components.html                                              Reference of ready-made blocks (buttons, cards, KPI tile, table, tabs,
                                                                    badge, navbar, hero, pricing, kanban column, timeline row, slide frame)
Templates (botctl artifact template <name>): dashboard, live-dashboard, landing-page, kanban, slides, logo, wireframe, components, whiteboard, canvas.
Use /kit first. The CDNs cdn.tailwindcss.com, cdn.jsdelivr.net, cdnjs.cloudflare.com and unpkg.com also work if you need something else.";

const GUIDE: &str = include_str!("../features/artifacts_guide.md");

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The value after `--flag`, if given.
fn flag<'a>(args: &[&'a str], name: &str) -> Option<&'a str> {
    args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).copied()
}

/// `scene <id> [--version N]`: the whiteboard number and an optional version. Anything else (a misspelt flag, `--version` with no number) is refused in plain words.
fn scene_args(id: &str, more: &[&str]) -> Result<(i64, Option<i64>), String> {
    const USAGE: &str = "Usage: botctl artifact scene <whiteboard or design id> [--version N]";
    let id = id.trim().parse::<i64>().map_err(|_| format!("The whiteboard or design needs its number. {USAGE}"))?;
    match more {
        [] => Ok((id, None)),
        ["--version", n] => match n.trim().parse::<i64>() {
            Ok(v) if v >= 1 => Ok((id, Some(v))),
            _ => Err(format!("`--version` needs a version number such as 2, not \"{n}\". {USAGE}")),
        },
        ["--version"] => Err(format!("`--version` needs a version number such as 2. {USAGE}")),
        [other, ..] => Err(format!("I do not know \"{other}\". {USAGE}")),
    }
}

/// The starting file for a template name: (extension, contents).
pub fn template_for(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.trim().to_lowercase().replace([' ', '_'], "-");
    let n = match n.as_str() {
        "website" | "landing" => "landing-page",
        "project-plan" | "board" => "kanban",
        "deck" | "presentation" => "slides",
        o => o,
    };
    TEMPLATES.iter().find(|(t, _, _)| *t == n).map(|(_, e, c)| (*e, *c))
}

pub fn template_names() -> Vec<&'static str> {
    TEMPLATES.iter().map(|(n, _, _)| *n).collect()
}

const USAGE: &str = "Usage: botctl artifact publish --file <path> --title \"<title>\" [--type dashboard] [--note \"<what changed>\"] [--id <artifact id>] [--preview <png/jpg/webp file>]";

/// Builds the request body for `artifact publish`. `abs` turns the path into an absolute one
/// (relative paths are relative to where the Bot is working). Pure, so it can be tested.
pub fn publish_body(bot: &str, args: &[&str], abs: &dyn Fn(&str) -> String) -> Result<String, String> {
    let file = flag(args, "--file").filter(|f| !f.trim().is_empty()).ok_or("Add --file <path> (an html, svg, md, png, jpg, webp or gif file).")?;
    let id = flag(args, "--id").map(str::trim).filter(|i| !i.is_empty());
    if let Some(i) = id
        && i.parse::<u64>().is_err()
    {
        return Err(format!("--id must be the artifact's number, like 12. {USAGE}"));
    }
    let title = flag(args, "--title").map(str::trim).filter(|t| !t.is_empty());
    if title.is_none() && id.is_none() {
        return Err(format!("Add --title \"<title>\". {USAGE}"));
    }
    let mut body = format!("{{\"from\":{},\"path\":{}", json_str(bot), json_str(&abs(file)));
    if let Some(t) = title {
        body += &format!(",\"title\":{}", json_str(t));
    }
    if let Some(t) = flag(args, "--type") {
        body += &format!(",\"type\":{}", json_str(t));
    }
    for (f, key) in [("--kind", "kind"), ("--job", "job"), ("--project", "project")] {
        if let Some(t) = flag(args, f) {
            body += &format!(",\"{key}\":{}", json_str(t));
        }
    }
    if let Some(t) = flag(args, "--stage") {
        body += &format!(",\"stage\":{}", json_str(t));
    }
    if args.contains(&"--preview") {
        let p = flag(args, "--preview").filter(|p| !p.trim().is_empty() && !p.starts_with("--"));
        let p = p.ok_or_else(|| format!("--preview needs a picture file (png, jpg or webp). {USAGE}"))?;
        body += &format!(",\"preview\":{}", json_str(&abs(p)));
    }
    for (name, key) in [("--height", "height"), ("--phone-height", "phoneHeight")] {
        if let Some(h) = flag(args, name) {
            let n: i64 = h.trim().trim_end_matches("px").parse().map_err(|_| format!("{name} needs the page height in px, like {name} 2400."))?;
            body += &format!(",\"{key}\":{n}");
        }
    }
    if let Some(j) = flag(args, "--job") {
        body += &format!(",\"job\":{}", json_str(j));
    }
    if let Some(p) = flag(args, "--project") {
        body += &format!(",\"project\":{}", json_str(p));
    }
    if let Some(n) = flag(args, "--note") {
        body += &format!(",\"note\":{}", json_str(n));
    }
    if let Some(i) = id {
        body += &format!(",\"id\":{i}");
    }
    body.push('}');
    Ok(body)
}

/// Builds the body for `botctl hand-in <file> ...`: a `file` result, any file type. The title defaults
/// to the file's name without its extension.
pub fn hand_in_body(bot: &str, file: &str, args: &[&str], abs: &dyn Fn(&str) -> String) -> Result<String, String> {
    if file.starts_with("--") || file.trim().is_empty() {
        return Err("Usage: botctl hand-in <file> [--title \"<title>\"] [--note \"<what it is>\"] [--id <artifact id>] [--job <job id>]".into());
    }
    let stem = std::path::Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut a: Vec<&str> = vec!["--file", file, "--kind", "file"];
    if flag(args, "--title").is_none() && flag(args, "--id").is_none() {
        a.extend(["--title", &stem]);
    }
    for f in ["--title", "--note", "--id", "--job", "--project"] {
        if let Some(v) = flag(args, f) {
            a.extend([f, v]);
        }
    }
    publish_body(bot, &a, abs)
}

/// The design guide: the general rules plus one type's notes (or all of them).
pub fn guide_text(guide: &str, typ: Option<&str>) -> Result<String, String> {
    // Sections start with "## name, name2". The text before the first one is the intro.
    let mut intro = String::new();
    let mut sections: Vec<(Vec<String>, String)> = Vec::new();
    for line in guide.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            sections.push((h.split(',').map(|n| n.trim().to_lowercase()).collect(), String::new()));
        } else if let Some((_, body)) = sections.last_mut() {
            body.push_str(line);
            body.push('\n');
        } else {
            intro.push_str(line);
            intro.push('\n');
        }
    }
    let section = |name: &str| sections.iter().find(|(n, _)| n.iter().any(|x| x == name));
    let fmt = |(names, body): &(Vec<String>, String)| format!("## {}\n{}", names.join(", "), body.trim_end());
    let general = section("general").map(fmt).unwrap_or_default();
    let types: Vec<String> = sections.iter().filter(|(n, _)| n[0] != "general").flat_map(|(n, _)| n.clone()).collect();
    match typ.map(|t| t.trim().to_lowercase().replace([' ', '_'], "-")) {
        None => Ok(format!("{}\n{general}\n\nPer-type notes: botctl artifact guide <type>. Types: {}. Use \"all\" for everything.", intro.trim_end(), types.join(", "))),
        Some(t) if t == "all" => Ok(guide.trim_end().to_string()),
        Some(t) => match section(&t) {
            Some(s) => Ok(format!("{}\n{general}\n\n{}", intro.trim_end(), fmt(s))),
            None => Err(format!("No guide for \"{t}\". Types: {}.", types.join(", "))),
        },
    }
}

fn absolute(p: &str) -> String {
    let full = std::path::Path::new(p);
    if full.is_absolute() { p.to_string() } else { std::env::current_dir().map(|d| d.join(full)).unwrap_or_else(|_| full.to_path_buf()).to_string_lossy().into_owned() }
}

fn write_template(name: &str, out: Option<&str>) -> Result<String, String> {
    let Some((ext, content)) = template_for(name) else {
        return Err(format!("No template \"{name}\". Templates: {}.", template_names().join(", ")));
    };
    let target = absolute(out.unwrap_or(&format!("{}.{ext}", name.trim().to_lowercase().replace([' ', '_'], "-"))));
    if std::path::Path::new(&target).exists() {
        return Err(format!("{target} already exists. Pick another name with --out <path>."));
    }
    std::fs::write(&target, content).map_err(|e| format!("Can't write {target}: {e}"))?;
    if ext == "json" && name.trim().eq_ignore_ascii_case("canvas") {
        return Ok(format!("Wrote {target}. Change the words, colors and sizes to fit the job, then publish it with `botctl artifact publish --kind canvas --file {target} --title \"<title>\"`."));
    }
    if ext == "json" {
        return Ok(format!("Wrote {target}. Change the words and arrows to fit the job, then publish it with `botctl artifact publish --kind whiteboard --file {target} --title \"<title>\"`."));
    }
    Ok(format!("Wrote {target}. Change the words, colors and data to fit the job, then publish it with `botctl artifact publish --file {target} --title \"<title>\"`."))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    if let ["hand-in", file, more @ ..] = args {
        return Some(hand_in_body(bot, file, more, &absolute).and_then(|b| api("POST", "/api/artifact/publish", Some(b))));
    }
    if let ["hand-in"] = args {
        return Some(hand_in_body(bot, "", &[], &absolute).map(|_| String::new()));
    }
    if let ["doc", "read", more @ ..] = args {
        let Some(Ok(id)) = flag(more, "--id").map(|i| i.trim().parse::<i64>()) else { return Some(Err("Usage: botctl doc read --id <doc id>".into())) };
        return Some(api("POST", "/api/artifact/doc", Some(format!("{{\"from\":{},\"id\":{id}}}", json_str(bot)))).map(|raw| {
            // Plain words for the Bot: the version, how many of its changes wait, then the Doc.
            match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(v) => format!("Doc \"{}\", version {}, {} of your changes waiting for the user.\n\n{}", v["title"].as_str().unwrap_or(""), v["version"], v["waiting"], v["text"].as_str().unwrap_or("")),
                Err(_) => raw,
            }
        }));
    }
    if let ["doc", "insert", more @ ..] = args {
        let (Some(Ok(id)), Some(text)) = (flag(more, "--id").map(|i| i.trim().parse::<i64>()), flag(more, "--text")) else {
            return Some(Err("Usage: botctl doc insert --id <doc id> [--after \"<passage>\"] --text \"<new words>\" [--note \"<what you added>\"]".into()));
        };
        let body = format!("{{\"from\":{},\"id\":{id},\"after\":{},\"text\":{},\"note\":{}}}", json_str(bot), json_str(flag(more, "--after").unwrap_or("")), json_str(text), json_str(flag(more, "--note").unwrap_or("")));
        return Some(api("POST", "/api/artifact/insert", Some(body)));
    }
    if let ["doc", "replace", more @ ..] = args {
        let (Some(id), Some(old), Some(new)) = (flag(more, "--id"), flag(more, "--old"), flag(more, "--new")) else {
            return Some(Err("Usage: botctl doc replace --id <doc id> --old \"<passage>\" --new \"<new words>\" [--note \"<what changed>\"]".into()));
        };
        let Ok(id) = id.trim().parse::<i64>() else { return Some(Err("--id must be the Doc's number.".into())) };
        let body = format!("{{\"from\":{},\"id\":{id},\"old\":{},\"new\":{},\"note\":{}}}", json_str(bot), json_str(old), json_str(new), json_str(flag(more, "--note").unwrap_or("")));
        return Some(api("POST", "/api/artifact/replace", Some(body)));
    }
    if let ["sheet", "show", more @ ..] = args {
        let Some(id) = flag(more, "--id").and_then(|i| i.trim().parse::<i64>().ok()) else {
            return Some(Err("Usage: botctl sheet show --id <sheet id> [--range A1:D20]".into()));
        };
        let body = format!("{{\"from\":{},\"id\":{id},\"range\":{}}}", json_str(bot), json_str(flag(more, "--range").unwrap_or("")));
        return Some(api("POST", "/api/artifact/sheet/show", Some(body)).map(|r| match serde_json::from_str::<serde_json::Value>(&r) {
            Ok(v) => format!("Sheet {id}, version {}, {} rows, {} columns.\n{}", v["version"], v["rows"], v["cols"], v["text"].as_str().unwrap_or("")),
            Err(_) => r,
        }));
    }
    if let ["sheet", "set", more @ ..] = args {
        let usage = "Usage: botctl sheet set --id <sheet id> --base <version> --set \"B3=new words\" [--set \"B4=...\"] [--note \"<what changed>\"]";
        let Some(id) = flag(more, "--id").and_then(|i| i.trim().parse::<i64>().ok()) else { return Some(Err(usage.into())) };
        let mut sets = vec![];
        for (i, a) in more.iter().enumerate() {
            if *a != "--set" { continue; }
            let Some((cell, value)) = more.get(i + 1).and_then(|x| x.split_once('=')) else { return Some(Err(format!("--set needs CELL=words, like B3=50. {usage}"))) };
            sets.push(format!("{{\"cell\":{},\"value\":{}}}", json_str(cell.trim()), json_str(value)));
        }
        if sets.is_empty() {
            return Some(Err(usage.into()));
        }
        let base = flag(more, "--base").and_then(|b| b.trim().parse::<i64>().ok()).map(|b| b.to_string()).unwrap_or_else(|| "null".into());
        let body = format!("{{\"from\":{},\"id\":{id},\"base\":{base},\"sets\":[{}],\"note\":{}}}", json_str(bot), sets.join(","), json_str(flag(more, "--note").unwrap_or("")));
        return Some(api("POST", "/api/artifact/sheet/set", Some(body)));
    }
    let ["artifact", rest @ ..] = args else { return None };
    Some(match rest {
        ["publish", more @ ..] => publish_body(bot, more, &absolute).and_then(|b| api("POST", "/api/artifact/publish", Some(b))),
        ["kit"] => Ok(KIT.to_string()),
        ["template", name, more @ ..] => write_template(name, flag(more, "--out")),
        ["scene", id, more @ ..] => scene_args(id, more).and_then(|(id, v)| {
            let body = match v {
                None => format!("{{\"from\":{},\"id\":{id}}}", json_str(bot)),
                Some(v) => format!("{{\"from\":{},\"id\":{id},\"version\":{v}}}", json_str(bot)),
            };
            api("POST", "/api/artifact/scene", Some(body))
        }),
        ["list"] => api("POST", "/api/artifact/list", Some(format!("{{\"from\":{}}}", json_str(bot)))),
        ["guide"] => guide_text(GUIDE, None),
        ["guide", t] => guide_text(GUIDE, Some(t)),
        _ => Err(format!("Use `botctl artifact publish ...`, `list`, `scene <id>`, `guide [type]`, `kit` or `template <name>`. {USAGE}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(p: &str) -> String {
        format!("/work/{p}")
    }

    #[test]
    fn builds_a_new_artifact_body() {
        let b = publish_body("bot1", &["--file", "out/dash.html", "--title", "Q4 \"dash\"", "--type", "dashboard", "--note", "First\ncut"], &same).unwrap();
        assert_eq!(b, "{\"from\":\"bot1\",\"path\":\"/work/out/dash.html\",\"title\":\"Q4 \\\"dash\\\"\",\"type\":\"dashboard\",\"note\":\"First\\ncut\"}");
    }

    #[test]
    fn a_new_version_needs_no_title() {
        let b = publish_body("b", &["--file", "a.html", "--id", "12", "--note", "Bigger numbers"], &same).unwrap();
        assert!(b.contains("\"id\":12") && !b.contains("\"title\""));
        assert!(publish_body("b", &["--file", "a.html"], &same).unwrap_err().contains("--title"));
    }

    #[test]
    fn refuses_bad_input() {
        assert!(publish_body("b", &["--title", "T"], &same).unwrap_err().contains("--file"));
        assert!(publish_body("b", &["--file", " ", "--title", "T"], &same).is_err());
        assert!(publish_body("b", &["--file", "a.html", "--title", "T", "--id", "abc"], &same).unwrap_err().contains("--id"));
        assert!(publish_body("b", &["--file", "a.html", "--title", "T", "--id", "1; drop"], &same).is_err());
    }

    #[test]
    fn guide_has_general_and_each_type() {
        let g = guide_text(GUIDE, None).unwrap();
        assert!(g.contains("## general") && g.contains("No network calls at runtime") && g.contains("dashboard"));
        for t in ["dashboard", "landing-page", "website", "kanban", "project-plan", "mockup", "logo", "document", "presentation"] {
            let s = guide_text(GUIDE, Some(t)).unwrap();
            assert!(s.contains("No network calls at runtime"), "{t} includes the general rules");
        }
        let d = guide_text(GUIDE, Some("Dashboard")).unwrap();
        assert!(d.contains("As of") || d.contains("\"As of\" date") || d.contains("As of"));
        assert!(d.contains("sortable table") && d.contains("/kit/live.js") && d.contains("MB.live") && d.contains("--budget"));
        assert!(guide_text(GUIDE, Some("kanban")).unwrap().contains("count in each column"));
        let w = guide_text(GUIDE, Some("wireframe")).unwrap();
        assert!(w.contains("--stage wireframe") && w.contains("--stage final") && w.contains("/kit/tailwind-3.4.17.js"));
        assert!(guide_text(GUIDE, Some("website")).unwrap().contains("hero"));
        assert!(guide_text(GUIDE, Some("presentation")).unwrap().contains("Left and Right arrow"));
        assert!(guide_text(GUIDE, Some("project plan")).unwrap().contains("Gantt"));
        assert!(guide_text(GUIDE, Some("all")).unwrap().contains("## logo"));
        assert!(guide_text(GUIDE, Some("spaceship")).unwrap_err().contains("Types:"));
    }

    #[test]
    fn hand_in_makes_a_file_result() {
        let b = hand_in_body("b", "out/Plan v2.docx", &["--note", "Draft", "--job", "j7"], &same).unwrap();
        assert!(b.contains("\"path\":\"/work/out/Plan v2.docx\"") && b.contains("\"kind\":\"file\"") && b.contains("\"title\":\"Plan v2\""));
        assert!(b.contains("\"note\":\"Draft\"") && b.contains("\"job\":\"j7\""));
        let v = hand_in_body("b", "a.pdf", &["--id", "4"], &same).unwrap();
        assert!(v.contains("\"id\":4") && !v.contains("\"title\""), "a new version needs no title");
        assert!(hand_in_body("b", "a.pdf", &["--title", "Mine"], &same).unwrap().contains("\"title\":\"Mine\""));
        assert!(hand_in_body("b", "--title", &[], &same).is_err());
        let api = |m: &str, p: &str, _: Option<String>| Ok(format!("{m} {p}"));
        assert_eq!(run("b", &["hand-in", "/x/a.docx"], &api).unwrap().unwrap(), "POST /api/artifact/publish");
        assert!(run("b", &["hand-in"], &api).unwrap().is_err());
        let k = publish_body("b", &["--file", "a.html", "--title", "T", "--kind", "design", "--job", "5", "--project", "p1"], &same).unwrap();
        assert!(k.contains("\"kind\":\"design\"") && k.contains("\"job\":\"5\"") && k.contains("\"project\":\"p1\""));
    }

    #[test]
    fn stage_is_passed_on() {
        let b = publish_body("b", &["--file", "a.html", "--title", "T", "--stage", "wireframe"], &same).unwrap();
        assert!(b.contains("\"stage\":\"wireframe\""));
        assert!(!publish_body("b", &["--file", "a.html", "--title", "T"], &same).unwrap().contains("stage"));
    }

    #[test]
    fn preview_is_passed_on() {
        let b = publish_body("b", &["--file", "a.html", "--title", "T", "--preview", "shot-1280.png"], &same).unwrap();
        assert!(b.contains("\"preview\":\"/work/shot-1280.png\""));
        assert!(!publish_body("b", &["--file", "a.html", "--title", "T"], &same).unwrap().contains("preview"));
        assert!(publish_body("b", &["--file", "a.html", "--title", "T", "--preview"], &same).unwrap_err().contains("--preview"));
        assert!(publish_body("b", &["--file", "a.html", "--title", "T", "--preview", "--note", "x"], &same).is_err());
    }

    #[test]
    fn templates_and_kit() {
        for n in ["dashboard", "landing-page", "kanban", "slides", "logo", "wireframe", "components"] {
            let (ext, c) = template_for(n).unwrap_or_else(|| panic!("template {n}"));
            assert!(c.len() > 500, "{n}");
            if ext == "html" {
                assert!(c.contains("/kit/tailwind-3.4.17.js"), "{n} should use the kit first");
                assert!(!c.contains("cdn.tailwindcss.com\"></script>"), "{n}");
            } else {
                assert!(c.contains("<svg"));
            }
        }
        assert_eq!(template_for("Project Plan").unwrap().0, "html");
        assert!(template_for("deck").is_some() && template_for("nope").is_none());
        assert!(template_for("wireframe").unwrap().1.contains("--stage wireframe"));
        assert!(KIT.contains("/kit/inter.css") && KIT.contains("/kit/tailwind-3.4.17.js") && KIT.contains("/kit/lucide-0.468.0.min.js"));
        let dir = std::env::temp_dir().join(format!("mb-tpl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("wf.html");
        let r = write_template("wireframe", Some(out.to_str().unwrap())).unwrap();
        assert!(r.contains("Wrote") && out.is_file());
        assert!(write_template("wireframe", Some(out.to_str().unwrap())).unwrap_err().contains("already exists"));
        assert!(write_template("zzz", None).unwrap_err().contains("Templates:"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_routes_commands() {
        let api = |m: &str, p: &str, _: Option<String>| Ok(format!("{m} {p}"));
        assert!(run("b", &["memory"], &api).is_none());
        assert_eq!(run("b", &["artifact", "list"], &api).unwrap().unwrap(), "POST /api/artifact/list");
        assert!(run("b", &["artifact", "guide", "logo"], &api).unwrap().unwrap().contains("## logo"));
        assert!(run("b", &["artifact", "kit"], &api).unwrap().unwrap().contains("/kit/"));
        assert!(run("b", &["artifact"], &api).unwrap().is_err());
        assert_eq!(run("b", &["artifact", "publish", "--file", "/x/a.html", "--title", "T"], &api).unwrap().unwrap(), "POST /api/artifact/publish");
        assert_eq!(run("b", &["artifact", "scene", "7"], &api).unwrap().unwrap(), "POST /api/artifact/scene");
        assert!(run("b", &["artifact", "scene", "x"], &api).unwrap().is_err());
        assert_eq!(run("b", &["artifact", "scene", "7", "--version", "2"], &api).unwrap().unwrap(), "POST /api/artifact/scene");
        assert!(run("b", &["artifact", "scene", "7", "--version", "two"], &api).unwrap().is_err());
        for bad in [&["--versoin", "2"][..], &["--version"][..], &["--version", "0"][..], &["--version", "2", "--x"][..], &["2"][..]] {
            let mut args = vec!["artifact", "scene", "7"];
            args.extend_from_slice(bad);
            let e = run("b", &args, &api).unwrap().unwrap_err();
            assert!(e.contains("Usage: botctl artifact scene"), "{bad:?}: {e}");
        }
    }

    #[test]
    fn whiteboard_guide_and_template() {
        let g = guide_text(GUIDE, Some("whiteboard")).unwrap();
        assert!(g.contains("one idea per box") && g.contains("botctl artifact scene") && g.contains("--kind whiteboard"));
        let (ext, c) = template_for("whiteboard").unwrap();
        assert_eq!(ext, "json");
        assert!(c.contains("\"nodes\"") && c.contains("\"edges\""));
        let b = publish_body("b", &["--file", "flow.json", "--title", "T", "--kind", "whiteboard"], &same).unwrap();
        assert!(b.contains("\"kind\":\"whiteboard\"") && b.contains("flow.json"));
    }

    #[test]
    fn canvas_guide_and_template() {
        let g = guide_text(GUIDE, Some("canvas")).unwrap();
        assert!(g.contains("artboards") && g.contains("botctl artifact scene") && g.contains("--kind canvas") && g.contains("src"));
        assert_eq!(guide_text(GUIDE, Some("design")).unwrap(), g, "design is another name for the same notes");
        let (ext, c) = template_for("canvas").unwrap();
        assert_eq!(ext, "json");
        assert!(c.contains("\"artboards\"") && c.contains("\"layers\""));
        assert!(template_names().contains(&"canvas"));
        let b = publish_body("b", &["--file", "design.json", "--title", "T", "--kind", "canvas"], &same).unwrap();
        assert!(b.contains("\"kind\":\"canvas\"") && b.contains("design.json"));
        assert!(HELP.contains("--kind canvas") && HELP.contains("guide canvas"));
    }
}
