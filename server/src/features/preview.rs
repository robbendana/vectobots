//! Office files and PDFs as pages, for the Library file review (artifacts of kind `file`).
//!
//! Nothing is installed or bundled. At start-up botd looks for tools that are already on the machine
//! (`soffice`/`libreoffice`, `pdftoppm` or `pdftocairo` from poppler, `pdftotext`, `pandoc`). Each
//! conversion is on only when its tool exists. Without them the review shows its "Can't preview this
//! file" card, exactly as before.
//!
//! - `GET /api/files/preview-support` (user only): which conversions are on (booleans only, no paths).
//! - `GET /api/artifacts/{id}/v/{n}/pages` (user only): converts on first use, then `{ state: "ready", kind: "pages", count }`,
//!   `{ state: "ready", kind: "html" }` (epub) or `{ state: "unavailable", reason }`.
//! - `GET /api/artifacts/{id}/v/{n}/pages/{n}.png` and `.../pages/page.html`: the page pictures / the epub page, under the artifact CSP.
//! - `GET /api/artifacts/{id}/v/{n}/changes`: "What changed", a line diff of the text against the version before.
//!
//! Safety: a file is converted by a child process with a cleared environment, no network (`unshare -n` when
//! it works here), a wall-clock timeout, memory, CPU and output-size limits, macros off and links not
//! updated (LibreOffice with a fresh throwaway profile), inside a throwaway folder that is deleted
//! afterwards. Files over 50 MB are not converted. Results are cached under `<data_dir>/preview-cache`,
//! never in a Bot's workspace. See docs/artifacts.md.

use super::artifacts::{get_art, get_ver, Ver, CSP};
use super::{user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::{not_found, ApiError};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue};
use axum::response::Response;
use axum::{routing, Extension, Json, Router};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path as FsPath, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub struct F;

/// Biggest file that is converted.
pub const MAX_INPUT: u64 = 50 * 1024 * 1024;
/// Most pages drawn.
pub const MAX_PAGES: usize = 60;
/// Picture resolution of a page.
/// The long side of a page picture, in pixels. Letter, A4 and 16:9 slides come out near the old 110 DPI size; a huge page is cut down to it.
pub const SCALE_TO: u32 = 1300;
/// Wall-clock budget for one conversion (all its steps together).
pub const TIMEOUT: Duration = Duration::from_secs(60);
pub(crate) const MEM_OFFICE_KB: u64 = 4 * 1024 * 1024;
pub(crate) const MEM_SMALL_KB: u64 = 2 * 1024 * 1024;
/// Biggest file a step may write, in 512-byte blocks (128 MB).
const OUT_BLOCKS: u64 = 262_144;
/// A failed conversion is not tried again for this long.
const RETRY_AFTER_MS: i64 = 10 * 60 * 1000;
/// Cache folders not touched for this long are removed.
const CACHE_DAYS: u64 = 30;
/// Biggest page of epub text kept.
const MAX_HTML: u64 = 12 * 1024 * 1024;

/// The formats that can be shown as pages (or, for epub, as one web page).
pub const FORMATS: &[&str] = &["pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "doc", "xls", "ppt", "epub"];
const OFFICE: &[&str] = &["docx", "xlsx", "pptx", "odt", "ods", "odp", "doc", "xls", "ppt"];

pub fn is_previewable(format: &str) -> bool {
    FORMATS.contains(&format)
}
/// "What changed" works for these: the text comes out of the converted PDF.
pub fn is_diffable(format: &str) -> bool {
    format == "pdf" || OFFICE.contains(&format)
}

// ---- Tools found on this machine ----

/// The tools that are on this machine and may be used. Found once at start-up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tools {
    pub soffice: Option<PathBuf>,
    /// `pdftoppm` or else `pdftocairo` (poppler), with its name.
    pub raster: Option<(PathBuf, &'static str)>,
    pub pdftotext: Option<PathBuf>,
    pub pandoc: Option<PathBuf>,
    /// The words that cut a child off from the network, e.g. `["unshare", "-n"]`, when that works here.
    pub netcut: Option<Vec<String>>,
    /// The PATH children get.
    pub path: String,
}

/// What is switched on, from the tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    pub pdf: bool,
    pub office: bool,
    pub epub: bool,
    pub diff: bool,
}

/// A file named `name` that can be run, in one of the folders of `path`.
pub fn find_on_path(name: &str, path: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    path.split(':').filter(|d| !d.is_empty()).map(|d| FsPath::new(d).join(name)).find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

impl Tools {
    /// Looks for the tools in `path`. `only` limits them (a comma list such as "pdftoppm,pandoc"; "off" turns all off).
    /// Network isolation is not probed here (see `probe_netcut`).
    pub fn find(path: &str, only: Option<&str>) -> Tools {
        let allowed = |n: &str| match only.map(str::trim).filter(|o| !o.is_empty()) {
            None => true,
            Some("off" | "none" | "0" | "false") => false,
            Some(o) => o.split(',').any(|x| x.trim() == n),
        };
        let pick = |names: &[&str]| names.iter().find(|n| allowed(n)).and_then(|n| find_on_path(n, path));
        let soffice = ["soffice", "libreoffice"].iter().filter(|n| allowed(n)).find_map(|n| find_on_path(n, path));
        let raster = ["pdftoppm", "pdftocairo"].iter().filter(|n| allowed(n)).find_map(|n| find_on_path(n, path).map(|p| (p, *n)));
        Tools { soffice, raster, pdftotext: pick(&["pdftotext"]), pandoc: pick(&["pandoc"]), netcut: None, path: path.to_string() }
    }
    pub fn none() -> Tools {
        Tools::default()
    }
    pub fn support(&self) -> Support {
        let pdf = self.raster.is_some();
        Support { pdf, office: pdf && self.soffice.is_some(), epub: self.pandoc.is_some(), diff: pdf && self.pdftotext.is_some() }
    }
    /// Can this format be shown as pages with the tools found?
    pub fn supports(&self, format: &str) -> bool {
        let s = self.support();
        match format {
            "pdf" => s.pdf,
            "epub" => s.epub,
            f if OFFICE.contains(&f) => s.office,
            _ => false,
        }
    }
    /// What the status route says: booleans only.
    pub fn status(&self) -> Value {
        let s = self.support();
        json!({
            "pdf": s.pdf, "office": s.office, "epub": s.epub, "diff": s.diff,
            "formats": FORMATS.iter().filter(|f| self.supports(f)).collect::<Vec<_>>(),
            "tools": { "soffice": self.soffice.is_some(), "pdftoppm": self.raster.is_some(), "pdftotext": self.pdftotext.is_some(), "pandoc": self.pandoc.is_some(), "isolation": self.netcut.is_some() },
        })
    }
}

/// Tries `unshare -n true` (then `unshare -rn true`): the words that run a child with no network, if they work here.
pub fn probe_netcut(path: &str) -> Option<Vec<String>> {
    let unshare = find_on_path("unshare", path)?;
    for flag in ["-n", "-rn"] {
        let ok = Command::new(&unshare).arg(flag).arg("true").env_clear().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if ok {
            return Some(vec![unshare.to_string_lossy().into_owned(), flag.to_string()]);
        }
    }
    None
}

static TOOLS: OnceLock<Tools> = OnceLock::new();
static NONE: OnceLock<Tools> = OnceLock::new();

/// The tools of this machine (found on first use; `on_start` does it at start-up).
/// `MEGABOTS_PREVIEW_TOOLS=off` (or a list such as `pdftoppm,pandoc`) limits them.
pub fn tools() -> &'static Tools {
    TOOLS.get_or_init(|| {
        let path = std::env::var("PATH").unwrap_or_default();
        let mut t = Tools::find(&path, std::env::var("MEGABOTS_PREVIEW_TOOLS").ok().as_deref());
        if t.soffice.is_some() || t.raster.is_some() || t.pandoc.is_some() {
            t.netcut = probe_netcut(&path);
        }
        t
    })
}

/// The tools in use now: none when the owner turned previews off (setting `preview_tools` = `off`).
pub fn current(app: &App) -> &'static Tools {
    if super::settings::get(app, "preview_tools").is_some_and(|v| v.trim().eq_ignore_ascii_case("off")) {
        return NONE.get_or_init(Tools::none);
    }
    tools()
}

// ---- Running a child safely ----

/// A throwaway folder, deleted when dropped.
pub struct Work(pub PathBuf);
impl Work {
    pub fn new(base: &FsPath) -> std::io::Result<Work> {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = base.join(format!("w{}-{t}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(Work(dir))
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One child to run.
pub struct Run<'a> {
    pub prog: &'a FsPath,
    pub args: Vec<OsString>,
    pub cwd: &'a FsPath,
    /// HOME and TMPDIR of the child (inside the throwaway folder).
    pub home: &'a FsPath,
    pub deadline: Instant,
    pub mem_kb: u64,
    /// Where its output goes (None: thrown away).
    pub stdout: Option<&'a FsPath>,
}

/// Runs a child with the safety limits. Err says in short why it did not finish well.
pub fn run_limited(tools: &Tools, r: &Run) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    // `sh` sets the limits (virtual memory, CPU seconds, biggest file written) and then becomes the program.
    // `mem_kb` 0 means no address-space limit: a browser reserves far more address space than it uses and cannot start under one.
    let vlimit = if r.mem_kb == 0 { String::new() } else { format!("ulimit -v {} || exit 125; ", r.mem_kb) };
    let script = format!("{vlimit}ulimit -t 120; ulimit -f {OUT_BLOCKS}; ulimit -c 0; exec \"$0\" \"$@\"");
    let mut cmd = match &tools.netcut {
        Some(cut) => {
            let mut c = Command::new(&cut[0]);
            c.args(&cut[1..]).arg("sh");
            c
        }
        None => Command::new("sh"),
    };
    cmd.arg("-c").arg(script).arg(r.prog).args(&r.args);
    cmd.current_dir(r.cwd).env_clear().env("PATH", &tools.path).env("HOME", r.home).env("TMPDIR", r.home).env("LANG", "C.UTF-8").env("LC_ALL", "C.UTF-8");
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    match r.stdout {
        Some(p) => cmd.stdout(Stdio::from(std::fs::File::create(p).map_err(|e| e.to_string())?)),
        None => cmd.stdout(Stdio::null()),
    };
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("could not start: {e}"))?;
    let pid = child.id();
    let killall = |pid: u32| {
        let _ = Command::new("sh").arg("-c").arg(format!("kill -KILL -- -{pid} 2>/dev/null")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    };
    let result = loop {
        match child.try_wait() {
            Ok(Some(st)) => break if st.success() { Ok(()) } else { Err(format!("stopped with {st}")) },
            Ok(None) => {}
            Err(e) => break Err(e.to_string()),
        }
        if Instant::now() >= r.deadline {
            killall(pid);
            let _ = child.kill();
            let _ = child.wait();
            break Err("took too long".to_string());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    killall(pid); // anything the program left behind (LibreOffice starts a second process)
    result
}

pub(crate) fn left(deadline: Instant) -> Result<Instant, String> {
    if Instant::now() >= deadline { Err("took too long".into()) } else { Ok(deadline) }
}

// ---- Checks ----

/// A zip file as far as can be told cheaply: the zip start and an end-of-directory record at the end.
pub fn looks_like_zip(b: &[u8]) -> bool {
    if !b.starts_with(b"PK\x03\x04") {
        return false;
    }
    let tail = &b[b.len().saturating_sub(65_557)..];
    tail.windows(4).any(|w| w == b"PK\x05\x06")
}

/// Is this file plausibly what its format says? A cheap check before a tool is started on it.
pub fn sniff(format: &str, b: &[u8]) -> bool {
    match format {
        "pdf" => b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-"),
        // The old Word, Excel and PowerPoint files are not zips: they start with the OLE signature.
        "doc" | "xls" | "ppt" => b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) || looks_like_zip(b),
        f if OFFICE.contains(&f) || f == "epub" => looks_like_zip(b),
        _ => false,
    }
}

// ---- The conversion ----

/// What a finished conversion left in its cache folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    /// `pages` (`1.png` ...), `html` (`page.html`) or `failed`.
    pub state: String,
    pub count: usize,
    pub capped: bool,
    pub reason: String,
    pub at: i64,
}

impl Meta {
    fn json(&self) -> Value {
        json!({ "state": self.state, "count": self.count, "capped": self.capped, "reason": self.reason, "at": self.at })
    }
    fn parse(s: &str) -> Option<Meta> {
        let v: Value = serde_json::from_str(s).ok()?;
        Some(Meta { state: v["state"].as_str()?.to_string(), count: v["count"].as_u64().unwrap_or(0) as usize, capped: v["capped"].as_bool().unwrap_or(false), reason: v["reason"].as_str().unwrap_or("").to_string(), at: v["at"].as_i64().unwrap_or(0) })
    }
}

pub(crate) const XCU: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
</oor:items>
"#;

pub(crate) fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Office file to PDF, in `work`. Returns the PDF.
fn office_to_pdf(tools: &Tools, work: &FsPath, input: &FsPath, deadline: Instant) -> Result<PathBuf, String> {
    let soffice = tools.soffice.as_ref().ok_or("no LibreOffice")?;
    let (profile, out) = (work.join("profile"), work.join("out"));
    std::fs::create_dir_all(profile.join("user")).map_err(io)?;
    std::fs::create_dir_all(&out).map_err(io)?;
    // A fresh profile for every file: macros off, links never updated.
    std::fs::write(profile.join("user").join("registrymodifications.xcu"), XCU).map_err(io)?;
    let args: Vec<OsString> = vec![
        "--headless".into(),
        "--norestore".into(),
        "--nolockcheck".into(),
        "--nodefault".into(),
        "--nologo".into(),
        "--nofirststartwizard".into(),
        format!("-env:UserInstallation=file://{}", profile.display()).into(),
        "--convert-to".into(),
        "pdf".into(),
        "--outdir".into(),
        out.clone().into(),
        input.into(),
    ];
    run_limited(tools, &Run { prog: soffice, args, cwd: work, home: work, deadline: left(deadline)?, mem_kb: MEM_OFFICE_KB, stdout: None })?;
    let pdf = out.join("in.pdf");
    let head = std::fs::read(&pdf).map(|b| b.starts_with(b"%PDF")).unwrap_or(false);
    if head { Ok(pdf) } else { Err("LibreOffice made no PDF".into()) }
}

/// PDF to `1.png`, `2.png` ... in `dest` (at most `MAX_PAGES`). Returns how many.
fn pdf_to_pages(tools: &Tools, work: &FsPath, pdf: &FsPath, dest: &FsPath, deadline: Instant) -> Result<usize, String> {
    let (raster, _) = tools.raster.as_ref().ok_or("no poppler")?;
    let img = work.join("img");
    std::fs::create_dir_all(&img).map_err(io)?;
    let args: Vec<OsString> = vec!["-scale-to".into(), SCALE_TO.to_string().into(), "-png".into(), "-f".into(), "1".into(), "-l".into(), MAX_PAGES.to_string().into(), pdf.into(), img.join("p").into()];
    run_limited(tools, &Run { prog: raster, args, cwd: work, home: work, deadline: left(deadline)?, mem_kb: MEM_SMALL_KB, stdout: None })?;
    // poppler names pages p-1.png or p-01.png ...; order them by number.
    let mut pages: Vec<(usize, PathBuf)> = std::fs::read_dir(&img)
        .map_err(io)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: usize = name.strip_prefix("p-")?.strip_suffix(".png")?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    pages.sort();
    pages.truncate(MAX_PAGES);
    if pages.is_empty() {
        return Err("no pages came out".into());
    }
    for (i, (_, p)) in pages.iter().enumerate() {
        std::fs::rename(p, dest.join(format!("{}.png", i + 1))).map_err(io)?;
    }
    Ok(pages.len())
}

/// epub to one web page (`page.html`) with its pictures inside it, read only, no files written but the page.
fn epub_to_html(tools: &Tools, work: &FsPath, input: &FsPath, dest: &FsPath, deadline: Instant) -> Result<(), String> {
    let pandoc = tools.pandoc.as_ref().ok_or("no pandoc")?;
    let args: Vec<OsString> = ["--sandbox", "-f", "epub", "-t", "html5-raw_html", "-s", "--embed-resources", "-M", "pagetitle=Book"].iter().map(OsString::from).chain(std::iter::once(input.into())).collect();
    run_limited(tools, &Run { prog: pandoc, args, cwd: work, home: work, deadline: left(deadline)?, mem_kb: MEM_SMALL_KB, stdout: Some(dest) })?;
    let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    if len == 0 || len > MAX_HTML { Err("the book came out empty or too big".into()) } else { Ok(()) }
}

/// Converts `src` (a file of `format`) into a new folder `dest`. Blocking: call it from a worker thread.
pub fn build(tools: &Tools, tmp_base: &FsPath, format: &str, src: &FsPath, dest: &FsPath, now_ms: i64) -> Result<Meta, String> {
    if !tools.supports(format) {
        return Err("tools".into());
    }
    let deadline = Instant::now() + TIMEOUT;
    std::fs::create_dir_all(tmp_base).map_err(io)?;
    let work = Work::new(tmp_base).map_err(io)?;
    let input = work.0.join(format!("in.{format}"));
    std::fs::copy(src, &input).map_err(io)?;
    let result = work.0.join("result");
    std::fs::create_dir_all(&result).map_err(io)?;
    let meta = if format == "epub" {
        epub_to_html(tools, &work.0, &input, &result.join("page.html"), deadline)?;
        Meta { state: "html".into(), count: 1, capped: false, reason: String::new(), at: now_ms }
    } else {
        let pdf = if format == "pdf" {
            input.clone()
        } else {
            let p = office_to_pdf(tools, &work.0, &input, deadline)?;
            std::fs::copy(&p, result.join("doc.pdf")).map_err(io)?; // kept: "What changed" reads its text
            p
        };
        let count = pdf_to_pages(tools, &work.0, &pdf, &result, deadline)?;
        Meta { state: "pages".into(), count, capped: count >= MAX_PAGES, reason: String::new(), at: now_ms }
    };
    std::fs::write(result.join("meta.json"), meta.json().to_string()).map_err(io)?;
    let _ = std::fs::remove_dir_all(dest);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::rename(&result, dest).map_err(io)?;
    Ok(meta)
}

/// The text of a PDF, for "What changed".
pub fn pdf_text(tools: &Tools, tmp_base: &FsPath, pdf: &FsPath) -> Result<String, String> {
    let bin = tools.pdftotext.as_ref().ok_or("no pdftotext")?;
    std::fs::create_dir_all(tmp_base).map_err(io)?;
    let work = Work::new(tmp_base).map_err(io)?;
    let input = work.0.join("in.pdf");
    std::fs::copy(pdf, &input).map_err(io)?;
    let out = work.0.join("out.txt");
    let args: Vec<OsString> = vec!["-enc".into(), "UTF-8".into(), "-l".into(), "300".into(), (&input).into(), (&out).into()];
    run_limited(tools, &Run { prog: bin, args, cwd: &work.0, home: &work.0, deadline: Instant::now() + TIMEOUT, mem_kb: MEM_SMALL_KB, stdout: None })?;
    let bytes = std::fs::read(&out).map_err(io)?;
    Ok(String::from_utf8_lossy(&bytes[..bytes.len().min(6 * 1024 * 1024)]).into_owned())
}

// ---- "What changed" ----

/// The lines that differ between two texts: `(op, text)` with op `+` or `-`, in reading order.
#[derive(Debug, PartialEq)]
pub struct Diff {
    pub lines: Vec<(char, String)>,
    pub added: usize,
    pub removed: usize,
    /// The comparison was too big to do in full.
    pub rough: bool,
}

fn clean_lines(t: &str) -> Vec<String> {
    t.replace('\u{c}', "\n").lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty() && !only_a_list_mark(l)).collect()
}

/// A line that is only a bullet or a number ("•", "-", "1.", "a)"): pdftotext puts list marks on their own line, and they are not changes.
fn only_a_list_mark(l: &str) -> bool {
    let n = l.chars().count();
    if n == 1 && "•◦▪‣∙·-*–—■□●○".contains(l) {
        return true;
    }
    // "1." "12)" "a." "b)": one to three digits or exactly one letter, then a dot or a bracket. Words like "No." or "Yes." are text.
    let Some(body) = l.strip_suffix('.').or_else(|| l.strip_suffix(')')) else { return false };
    let c = body.chars().count();
    (c == 1 && body.chars().all(|x| x.is_ascii_alphanumeric())) || ((2..=3).contains(&c) && body.chars().all(|x| x.is_ascii_digit()))
}

/// A plain line diff: the common start and end are cut off, the middle is compared with a longest-common-subsequence table.
pub fn line_diff(old: &str, new: &str) -> Diff {
    let (a, b) = (clean_lines(old), clean_lines(new));
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let mut lines: Vec<(char, String)> = Vec::new();
    let mut rough = false;
    if am.len().saturating_mul(bm.len()) > 4_000_000 {
        rough = true;
        lines.extend(am.iter().map(|l| ('-', l.clone())));
        lines.extend(bm.iter().map(|l| ('+', l.clone())));
    } else {
        let (n, m) = (am.len(), bm.len());
        let mut t = vec![0u16; (n + 1) * (m + 1)];
        let at = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[at(i, j)] = if am[i] == bm[j] { t[at(i + 1, j + 1)].saturating_add(1) } else { t[at(i + 1, j)].max(t[at(i, j + 1)]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && am[i] == bm[j] {
                i += 1;
                j += 1;
            } else if j < m && (i == n || t[at(i, j + 1)] > t[at(i + 1, j)]) {
                lines.push(('+', bm[j].clone()));
                j += 1;
            } else {
                lines.push(('-', am[i].clone()));
                i += 1;
            }
        }
    }
    let added = lines.iter().filter(|l| l.0 == '+').count();
    Diff { removed: lines.len() - added, added, lines, rough }
}

// ---- Cache ----

fn cache_root(data_dir: &FsPath) -> PathBuf {
    data_dir.join("preview-cache")
}
pub(crate) fn tmp_root(data_dir: &FsPath) -> PathBuf {
    data_dir.join("preview-tmp")
}

/// Removes everything cached for an artifact (when it is gone for good).
pub fn drop_artifact(data_dir: &FsPath, id: i64) {
    let prefix = format!("{id}-");
    if let Ok(rd) = std::fs::read_dir(cache_root(data_dir)) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// Removes cache folders nobody has opened for `CACHE_DAYS` days, and any throwaway folder a crash left.
pub fn tidy(data_dir: &FsPath) {
    let _ = std::fs::remove_dir_all(tmp_root(data_dir));
    let old = Duration::from_secs(CACHE_DAYS * 86_400);
    if let Ok(rd) = std::fs::read_dir(cache_root(data_dir)) {
        for e in rd.flatten() {
            let stale = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > old);
            if stale {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

static KEYS: OnceLock<Mutex<HashMap<(i64, i64), String>>> = OnceLock::new();
pub(crate) static CONVERTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) fn source_path(app: &App, v: &Ver) -> PathBuf {
    // A Library file (negative id): a link to the file, made by `library_ver`.
    if v.artifact_id < 0 {
        return app.cfg.data_dir.join("preview-src").join((-v.artifact_id).to_string()).join(&v.file);
    }
    app.cfg.data_dir.join("artifacts").join(v.artifact_id.to_string()).join(&v.file)
}

/// The cache folder of a version: `<id>-<version>-<first 16 hex of the file's SHA-256>`.
/// The hash is read once per version and remembered.
pub(crate) fn cache_dir(app: &App, v: &Ver) -> Result<PathBuf, String> {
    let keys = KEYS.get_or_init(Default::default);
    let id = (v.artifact_id, v.version);
    let known = keys.lock().unwrap().get(&id).cloned();
    let key = match known {
        Some(k) => k,
        None => {
            let bytes = std::fs::read(source_path(app, v)).map_err(|_| "gone".to_string())?;
            let hex: String = Sha256::digest(&bytes).iter().take(8).map(|b| format!("{b:02x}")).collect();
            let k = format!("{}-{}-{hex}", v.artifact_id, v.version);
            keys.lock().unwrap().insert(id, k.clone());
            k
        }
    };
    Ok(cache_root(&app.cfg.data_dir).join(key))
}

fn read_meta(dir: &FsPath) -> Option<Meta> {
    Meta::parse(&std::fs::read_to_string(dir.join("meta.json")).ok()?)
}

/// Makes sure a version is converted. Ok gives its cache folder and what is in it; Err is a short reason word:
/// `tools`, `type`, `size`, `format` (not the kind of file it says), `failed`.
async fn ensure(app: &Arc<App>, tools: &'static Tools, v: &Ver) -> Result<(PathBuf, Meta), &'static str> {
    if !is_previewable(&v.format) {
        return Err("type");
    }
    if !tools.supports(&v.format) {
        return Err("tools");
    }
    if v.size as u64 > MAX_INPUT {
        return Err("size");
    }
    let (a, vv) = (app.clone(), v.clone());
    // The hash and the quick check of the file, off the async threads.
    let (dir, ok) = tokio::task::spawn_blocking(move || {
        let dir = cache_dir(&a, &vv).map_err(|_| "failed")?;
        if read_meta(&dir).is_some() {
            return Ok((dir, true));
        }
        let head = std::fs::read(source_path(&a, &vv)).map_err(|_| "failed")?;
        Ok::<_, &'static str>((dir, sniff(&vv.format, &head)))
    })
    .await
    .map_err(|_| "failed")?
    .map_err(|_| "failed")?;
    let fresh = |m: &Meta| m.state != "failed" || crate::db::now() - m.at < RETRY_AFTER_MS;
    if let Some(m) = read_meta(&dir).filter(fresh) {
        return if m.state == "failed" { Err("failed") } else { Ok((dir, m)) };
    }
    if !ok {
        return Err("format");
    }
    let _one_at_a_time = CONVERTING.lock().await;
    if let Some(m) = read_meta(&dir).filter(fresh) {
        return if m.state == "failed" { Err("failed") } else { Ok((dir, m)) };
    }
    let (data, src, fmt, d2) = (app.cfg.data_dir.clone(), source_path(app, v), v.format.clone(), dir.clone());
    let done = tokio::task::spawn_blocking(move || build(tools, &tmp_root(&data), &fmt, &src, &d2, crate::db::now())).await;
    match done {
        Ok(Ok(m)) => Ok((dir, m)),
        other => {
            let why = match other {
                Ok(Err(e)) => e,
                _ => "the conversion stopped".into(),
            };
            eprintln!("Preview of artifact {} v{} failed: {why}", v.artifact_id, v.version);
            // Remembered for a while, so the same file is not tried again at once.
            let m = Meta { state: "failed".into(), count: 0, capped: false, reason: why, at: crate::db::now() };
            let _ = std::fs::remove_dir_all(&dir);
            if std::fs::create_dir_all(&dir).is_ok() {
                let _ = std::fs::write(dir.join("meta.json"), m.json().to_string());
            }
            Err("failed")
        }
    }
}

/// The text of a version: from its PDF (the file itself, or the one LibreOffice made), kept as `text.txt`.
async fn text_of(app: &Arc<App>, tools: &'static Tools, v: &Ver) -> Result<String, &'static str> {
    if !is_diffable(&v.format) || !tools.support().diff {
        return Err("tools");
    }
    let (dir, _) = ensure(app, tools, v).await?;
    let (src, data, is_pdf) = (source_path(app, v), app.cfg.data_dir.clone(), v.format == "pdf");
    tokio::task::spawn_blocking(move || {
        let cached = dir.join("text.txt");
        if let Ok(t) = std::fs::read_to_string(&cached) {
            return Ok(t);
        }
        let pdf = if is_pdf { src } else { dir.join("doc.pdf") };
        let t = pdf_text(tools, &tmp_root(&data), &pdf).map_err(|e| {
            eprintln!("Reading the text failed: {e}");
            "failed"
        })?;
        let _ = std::fs::write(&cached, &t);
        Ok(t)
    })
    .await
    .map_err(|_| "failed")?
}

// ---- Handlers ----

pub(crate) fn live_ver(app: &App, id: i64, n: i64) -> Result<Ver, ApiError> {
    app.db.with(|c| get_art(c, id).filter(|a| a.deleted_at.is_none()).and_then(|_| get_ver(c, id, n))).ok_or_else(|| not_found("Artifact"))
}

fn unavailable(reason: &str) -> Json<Value> {
    Json(json!({ "state": "unavailable", "reason": reason }))
}

/// `GET /api/files/preview-support`: which conversions are on.
pub async fn support_route(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(current(&app).status()))
}

/// `GET /api/artifacts/{id}/v/{n}/pages`.
async fn pages(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n)): Path<(i64, i64)>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let v = live_ver(&app, id, n)?;
    pages_of(&app, &v).await
}

/// A Library file as a version the converter can use. The version number is the file's modified time (seconds), so a changed file is converted again.
fn library_ver(app: &App, id: i64) -> Result<Ver, ApiError> {
    let (real, name, size) = super::files::live_file(app, id)?;
    let format = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    if !is_previewable(&format) || format == "pdf" || format == "epub" {
        return Err(not_found("Page"));
    }
    let mtime = std::fs::metadata(&real).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(1).max(1);
    let file = format!("{mtime}.{format}");
    let link = app.cfg.data_dir.join("preview-src").join(id.to_string()).join(&file);
    // Several page requests can arrive at once. The link is made under a temporary name and moved into place, and nothing is ever copied
    // onto a path that may already be a link to the real file (that would write through it and empty the owner's file).
    if std::fs::symlink_metadata(&link).is_err() {
        let dir = link.parent().unwrap();
        std::fs::create_dir_all(dir).map_err(|_| not_found("Page"))?;
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n != file && !n.starts_with('.') {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let tmp = dir.join(format!(".{file}.{}.{nanos}", std::process::id()));
        let made = std::os::unix::fs::symlink(&real, &tmp).is_ok() || std::fs::copy(&real, &tmp).is_ok();
        if !made {
            return Err(not_found("Page"));
        }
        if std::fs::rename(&tmp, &link).is_err() {
            let _ = std::fs::remove_file(&tmp); // another request got there first
        }
        if std::fs::symlink_metadata(&link).is_err() {
            return Err(not_found("Page"));
        }
    }
    Ok(Ver { artifact_id: -id, version: mtime, format, file, size: size as i64, note: String::new(), created_at: 0, decision: None, comment: None, decided_at: None, stage: String::new(), preview: None, checked: None })
}

/// `GET /api/files/{id}/pages`: the same as an artifact's pages, for a file in the Library (Word, Excel, PowerPoint and the like).
async fn file_pages(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let v = library_ver(&app, id)?;
    pages_of(&app, &v).await
}

/// `GET /api/files/{id}/pages/{file}`: a page picture of a Library file.
async fn file_page_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, file)): Path<(i64, String)>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let v = library_ver(&app, id)?;
    page_of(&app, &v, &file).await
}

async fn pages_of(app: &AppState, v: &Ver) -> Result<Json<Value>, ApiError> {
    let v = v.clone();
    let tools = current(&app);
    match ensure(app, tools, &v).await {
        Ok((_, m)) if m.state == "html" => Ok(Json(json!({ "state": "ready", "kind": "html", "count": 1, "diff": false }))),
        Ok((_, m)) => Ok(Json(json!({ "state": "ready", "kind": "pages", "count": m.count, "capped": m.capped, "diff": is_diffable(&v.format) && tools.support().diff }))),
        Err(why) => Ok(unavailable(why)),
    }
}

fn file_response(ct: &'static str, body: Vec<u8>, cache: &'static str) -> Response {
    let mut res = Response::new(Body::from(body));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    res
}

/// `GET /api/artifacts/{id}/v/{n}/pages/{file}`: `3.png` (page 3) or `page.html` (an epub).
async fn page_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n, file)): Path<(i64, i64, String)>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let v = live_ver(&app, id, n)?;
    page_of(&app, &v, &file).await
}

async fn page_of(app: &AppState, v: &Ver, file: &str) -> Result<Response, ApiError> {
    let (name, ct, cache) = if file == "page.html" {
        ("page.html".to_string(), "text/html; charset=utf-8", "private, no-store")
    } else {
        let num = file.strip_suffix(".png").filter(|d| !d.is_empty() && d.len() <= 3 && d.bytes().all(|b| b.is_ascii_digit())).and_then(|d| d.parse::<usize>().ok()).filter(|p| (1..=MAX_PAGES).contains(p));
        (format!("{}.png", num.ok_or_else(|| not_found("Page"))?), "image/png", "private, max-age=3600")
    };
    let (dir, _) = ensure(app, current(app), v).await.map_err(|_| not_found("Page"))?;
    let path = dir.join(name);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("Page"))?;
    Ok(file_response(ct, bytes, cache))
}

/// `GET /api/artifacts/{id}/v/{n}/changes?against=<version>`: the lines added and removed since the version before (or `against`).
async fn changes(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n)): Path<(i64, i64)>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let v = live_ver(&app, id, n)?;
    let tools = current(&app);
    let against = q.get("against").and_then(|a| a.parse::<i64>().ok()).unwrap_or(n - 1);
    if against < 1 || against >= n {
        return Ok(Json(json!({ "available": false, "reason": "first" })));
    }
    let old = app.db.with(|c| get_ver(c, id, against)).ok_or_else(|| not_found("Version"))?;
    let no = |why: &str| Json(json!({ "available": false, "reason": why }));
    if !is_diffable(&v.format) || !is_diffable(&old.format) {
        return Ok(no("type"));
    }
    let (new_text, old_text) = match (text_of(&app, tools, &v).await, text_of(&app, tools, &old).await) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Ok(no(e)),
    };
    let d = tokio::task::spawn_blocking(move || line_diff(&old_text, &new_text)).await.map_err(|_| crate::bad("Couldn't compare them."))?;
    const SHOWN: usize = 300;
    let clip = |s: &str| -> String { s.chars().take(300).collect() };
    Ok(Json(json!({
        "available": true, "against": against, "added": d.added, "removed": d.removed, "rough": d.rough,
        "truncated": d.lines.len() > SHOWN,
        "lines": d.lines.iter().take(SHOWN).map(|(op, t)| json!({ "op": op.to_string(), "text": clip(t) })).collect::<Vec<_>>(),
    })))
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "preview"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/files/preview-support", routing::get(support_route))
            .route("/artifacts/{id}/v/{n}/pages", routing::get(pages))
            .route("/artifacts/{id}/v/{n}/pages/{file}", routing::get(page_file))
            .route("/files/{id}/pages", routing::get(file_pages))
            .route("/files/{id}/pages/{file}", routing::get(file_page_file))
            .route("/artifacts/{id}/v/{n}/changes", routing::get(changes))
    }
    fn on_start(&self, app: &Arc<App>) {
        let data = app.cfg.data_dir.clone();
        tokio::task::spawn_blocking(move || {
            let t = tools();
            let s = t.support();
            let yn = |b: bool| if b { "on" } else { "off" };
            println!("Previews: PDF {}, Office files {}, epub {}, What changed {}{}", yn(s.pdf), yn(s.office), yn(s.epub), yn(s.diff), if t.netcut.is_some() { "" } else { " (no network isolation here)" });
            tidy(&data);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("megabots-preview-{name}-{}-{}", std::process::id(), crate::db::now()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// A folder with fake tools (empty executable files) named `names`.
    fn fake_path(dir: &FsPath, names: &[&str]) -> String {
        use std::os::unix::fs::PermissionsExt;
        for n in names {
            let p = dir.join(n);
            std::fs::write(&p, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir.to_string_lossy().into_owned()
    }

    #[test]
    fn nothing_is_on_without_tools() {
        let d = tmp("none");
        let t = Tools::find(&d.to_string_lossy(), None);
        assert_eq!(t, Tools { path: d.to_string_lossy().into_owned(), ..Tools::default() });
        let s = t.support();
        assert_eq!((s.pdf, s.office, s.epub, s.diff), (false, false, false, false));
        for f in FORMATS {
            assert!(!t.supports(f), "{f}");
        }
        assert_eq!(t.status()["formats"], json!([]));
        assert!(!Tools::none().supports("pdf"));
    }

    #[test]
    fn each_conversion_needs_its_own_tool() {
        let d = tmp("some");
        // poppler alone: PDF pages, but no Office files.
        let t = Tools::find(&fake_path(&d, &["pdftoppm"]), None);
        assert!(t.supports("pdf") && !t.supports("docx") && !t.supports("epub"));
        assert!(!t.support().diff, "the diff needs pdftotext too");
        // LibreOffice without poppler: nothing, a PDF can't be drawn into pages.
        let d2 = tmp("some2");
        let t = Tools::find(&fake_path(&d2, &["soffice"]), None);
        assert!(!t.supports("docx") && !t.supports("pdf"));
        // both, and pdftocairo instead of pdftoppm
        let d3 = tmp("some3");
        let t = Tools::find(&fake_path(&d3, &["libreoffice", "pdftocairo", "pdftotext", "pandoc"]), None);
        assert_eq!(t.raster.as_ref().unwrap().1, "pdftocairo");
        for f in FORMATS {
            assert!(t.supports(f), "{f}");
        }
        assert!(t.support().diff);
        assert!(!t.supports("zip") && !t.supports("txt"));
        // The switch: a list keeps only the named tools, "off" turns all off.
        let only = Tools::find(&t.path, Some("pandoc"));
        assert!(only.supports("epub") && !only.supports("pdf"));
        let off = Tools::find(&t.path, Some("off"));
        assert!(FORMATS.iter().all(|f| !off.supports(f)));
    }

    #[test]
    fn list_marks_on_their_own_line_are_not_changes() {
        let old = "One\n•\na\n1.\nfirst\n";
        let new = "One\n•\na\n•\nadded line\n1.\nfirst\n";
        let d = line_diff(old, new);
        assert_eq!((d.added, d.removed), (1, 0));
        assert_eq!(d.lines, vec![('+', "added line".to_string())]);
        // Real text that looks a little like a mark is kept.
        assert_eq!(clean_lines("A.\nNote.\nok\n12)\n"), vec!["Note.".to_string(), "ok".to_string()]);
        // A one-word answer that changed is a change.
        let d = line_diff("Will the client pay a deposit?\nYes.\n", "Will the client pay a deposit?\nNo.\n");
        assert_eq!((d.added, d.removed), (1, 1));
    }

    #[test]
    fn a_file_must_be_executable_to_count() {
        let d = tmp("exec");
        std::fs::write(d.join("pandoc"), "x").unwrap(); // not executable
        assert!(find_on_path("pandoc", &d.to_string_lossy()).is_none());
        assert!(find_on_path("pandoc", "").is_none());
    }

    #[test]
    fn files_are_sniffed_before_a_tool_sees_them() {
        assert!(!looks_like_zip(b"PK\x03\x04 not really a zip"));
        assert!(looks_like_zip(b"PK\x03\x04 data PK\x05\x06 tail"));
        assert!(!looks_like_zip(b"hello"));
        assert!(sniff("pdf", b"%PDF-1.4\n"));
        assert!(!sniff("pdf", b"<html>"));
        assert!(sniff("docx", b"PK\x03\x04..PK\x05\x06"));
        assert!(!sniff("docx", b"%PDF-1.4"));
        assert!(!sniff("png", b"\x89PNG"));
        // The old Word, Excel and PowerPoint files are not zips.
        assert!(sniff("doc", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1]));
        assert!(!sniff("xls", b"%PDF-1.4"));
        assert!(!sniff("docx", &[0xD0, 0xCF, 0x11, 0xE0]));
    }

    #[test]
    fn formats_and_diffable() {
        assert!(is_previewable("epub") && is_previewable("odp") && is_previewable("doc") && is_previewable("xls") && is_previewable("ppt") && !is_previewable("rtf") && !is_previewable("md"));
        assert!(is_diffable("docx") && is_diffable("pdf") && !is_diffable("epub"));
    }

    #[test]
    fn a_diff_lists_added_and_removed_lines() {
        let d = line_diff("Title\nOne\nTwo\nThree\n", "Title\nOne\nTwo changed\nThree\nFour\n");
        assert_eq!(d.lines, vec![('-', "Two".to_string()), ('+', "Two changed".to_string()), ('+', "Four".to_string())]);
        assert_eq!((d.added, d.removed, d.rough), (2, 1, false));
        let same = line_diff("a\nb\n", "a  \n\nb\n");
        assert!(same.lines.is_empty(), "spaces and blank lines don't count");
        let from_nothing = line_diff("", "x\ny");
        assert_eq!((from_nothing.added, from_nothing.removed), (2, 0));
        // a move shows as a removal and an addition
        let moved = line_diff("a\nb\nc\n", "b\nc\na\n");
        assert_eq!((moved.added, moved.removed), (1, 1));
    }

    #[test]
    fn a_huge_diff_is_rough_not_slow() {
        let a: String = (0..3000).map(|i| format!("old {i}\n")).collect();
        let b: String = (0..3000).map(|i| format!("new {i}\n")).collect();
        let d = line_diff(&a, &b);
        assert!(d.rough);
        assert_eq!((d.added, d.removed), (3000, 3000));
    }

    #[test]
    fn meta_round_trips() {
        let m = Meta { state: "pages".into(), count: 7, capped: false, reason: String::new(), at: 5 };
        assert_eq!(Meta::parse(&m.json().to_string()), Some(m));
        assert_eq!(Meta::parse("nope"), None);
    }

    #[test]
    fn a_child_is_stopped_at_the_deadline_and_its_group_goes_too() {
        let d = tmp("run");
        let t = Tools { path: "/usr/bin:/bin".into(), ..Tools::default() };
        let sleep = find_on_path("sleep", "/usr/bin:/bin").expect("sleep");
        let t0 = Instant::now();
        let r = run_limited(&t, &Run { prog: &sleep, args: vec!["30".into()], cwd: &d, home: &d, deadline: Instant::now() + Duration::from_millis(400), mem_kb: 1 << 20, stdout: None });
        assert_eq!(r, Err("took too long".to_string()));
        assert!(t0.elapsed() < Duration::from_secs(5));
        let ok = run_limited(&t, &Run { prog: &sleep, args: vec!["0".into()], cwd: &d, home: &d, deadline: Instant::now() + Duration::from_secs(10), mem_kb: 1 << 20, stdout: None });
        assert!(ok.is_ok());
        let bad = run_limited(&t, &Run { prog: &sleep, args: vec!["x".into()], cwd: &d, home: &d, deadline: Instant::now() + Duration::from_secs(10), mem_kb: 1 << 20, stdout: None });
        assert!(bad.is_err());
    }

    #[test]
    fn a_child_gets_a_clean_environment_and_a_memory_limit() {
        let d = tmp("env");
        let t = Tools { path: "/usr/bin:/bin".into(), ..Tools::default() };
        let out = d.join("env.txt");
        let env = find_on_path("env", "/usr/bin:/bin").expect("env");
        run_limited(&t, &Run { prog: &env, args: vec![], cwd: &d, home: &d, deadline: Instant::now() + Duration::from_secs(10), mem_kb: 1 << 20, stdout: Some(&out) }).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        for line in text.lines() {
            let key = line.split('=').next().unwrap();
            assert!(["PATH", "HOME", "TMPDIR", "LANG", "LC_ALL", "PWD", "OLDPWD", "SHLVL", "_"].contains(&key), "unexpected variable {key}");
        }
        assert!(text.contains(&format!("HOME={}", d.display())));
        // A limit too small to start anything is a failure, not a hang.
        let tiny = run_limited(&t, &Run { prog: &env, args: vec![], cwd: &d, home: &d, deadline: Instant::now() + Duration::from_secs(10), mem_kb: 64, stdout: None });
        assert!(tiny.is_err());
    }

    #[test]
    fn the_throwaway_folder_is_deleted() {
        let base = tmp("work");
        let p = {
            let w = Work::new(&base).unwrap();
            std::fs::write(w.0.join("x"), "1").unwrap();
            w.0.clone()
        };
        assert!(!p.exists());
    }

    #[test]
    fn build_refuses_without_tools_and_leaves_nothing() {
        let base = tmp("build");
        let src = base.join("a.docx");
        std::fs::write(&src, b"PK\x03\x04..PK\x05\x06").unwrap();
        let dest = base.join("cache").join("1-1-x");
        let r = build(&Tools::none(), &base.join("tmp"), "docx", &src, &dest, 1);
        assert_eq!(r, Err("tools".to_string()));
        assert!(!dest.exists());
        assert!(!base.join("tmp").exists(), "no throwaway folder when nothing ran");
    }

    #[test]
    fn tidy_and_drop() {
        let data = tmp("tidy");
        let c = cache_root(&data);
        std::fs::create_dir_all(c.join("7-1-aa")).unwrap();
        std::fs::create_dir_all(c.join("70-1-bb")).unwrap();
        std::fs::create_dir_all(tmp_root(&data).join("w1")).unwrap();
        drop_artifact(&data, 7);
        assert!(!c.join("7-1-aa").exists() && c.join("70-1-bb").exists(), "7- must not match 70-");
        tidy(&data);
        assert!(!tmp_root(&data).exists());
        assert!(c.join("70-1-bb").exists(), "fresh cache stays");
    }

    /// With poppler on this machine, a real PDF becomes page pictures.
    #[test]
    fn a_pdf_becomes_pages_when_poppler_is_here() {
        let t = tools();
        if !t.supports("pdf") {
            return;
        }
        let base = tmp("pdf");
        let pdf = base.join("a.pdf");
        std::fs::write(&pdf, "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n4 0 obj<</Length 44>>stream\nBT /F1 18 Tf 20 100 Td (Hello pages) Tj ET\nendstream endobj\n5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\ntrailer<</Root 1 0 R/Size 6>>\n%%EOF\n").unwrap();
        let dest = base.join("cache").join("1-1-k");
        let m = build(t, &base.join("tmp"), "pdf", &pdf, &dest, 9).unwrap();
        assert_eq!((m.state.as_str(), m.count, m.capped), ("pages", 1, false));
        let png = std::fs::read(dest.join("1.png")).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert_eq!(read_meta(&dest).unwrap(), m);
        assert!(!base.join("tmp").read_dir().map(|mut d| d.next().is_some()).unwrap_or(false), "the throwaway folder is gone");
        if t.pdftotext.is_some() {
            assert!(pdf_text(t, &base.join("tmp"), &pdf).unwrap().contains("Hello pages"));
        }
    }

    // ---- HTTP ----

    fn test_app() -> Arc<App> {
        let dir = tmp("app");
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.with(crate::features::migrate);
        App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.join("ws"), user_name: "Rob".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into() },
            None,
        )
    }

    async fn serve(app: Arc<App>) -> String {
        async fn who(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
            let c = if req.headers().get("x-test-caller").is_some_and(|v| v == "bot") { Caller::Bot } else { Caller::User };
            req.extensions_mut().insert(c);
            next.run(req).await
        }
        let router = Router::new().nest("/api", F.routes()).layer(axum::middleware::from_fn(who)).with_state(app);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{addr}")
    }

    fn hand_in(app: &App, name: &str, format: &str, bytes: &[u8]) -> i64 {
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let nv = super::super::artifacts::NewVersion { bot_id: &bot, id: None, title: Some(name), typ: None, kind: Some("file"), job_id: None, project_id: None, note: "", stage: "final", format, bytes, preview: None };
        app.db.with(|c| super::super::artifacts::publish_version(c, &app.cfg.data_dir, &nv)).unwrap().art.id
    }

    #[tokio::test]
    async fn with_previews_off_every_file_falls_back_and_the_routes_stay_user_only() {
        let app = test_app();
        super::super::settings::set(&app, "preview_tools", "off");
        let id = hand_in(&app, "Plan", "docx", b"PK\x03\x04 not really a zip");
        let md = hand_in(&app, "Notes", "md", b"# hi");
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let j: Value = http.get(format!("{base}/api/files/preview-support")).send().await.unwrap().json().await.unwrap();
        assert_eq!((j["pdf"].as_bool(), j["office"].as_bool(), j["epub"].as_bool(), j["diff"].as_bool()), (Some(false), Some(false), Some(false), Some(false)));
        assert_eq!(j["formats"], json!([]));
        let j: Value = http.get(format!("{base}/api/artifacts/{id}/v/1/pages")).send().await.unwrap().json().await.unwrap();
        assert_eq!(j, json!({ "state": "unavailable", "reason": "tools" }));
        // not a previewable type at all
        let j: Value = http.get(format!("{base}/api/artifacts/{md}/v/1/pages")).send().await.unwrap().json().await.unwrap();
        assert_eq!(j, json!({ "state": "unavailable", "reason": "type" }));
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/pages/1.png")).send().await.unwrap().status(), 404);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/pages/page.html")).send().await.unwrap().status(), 404);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/pages/../../x.png")).send().await.unwrap().status(), 404);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/pages/0.png")).send().await.unwrap().status(), 404);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/9/pages")).send().await.unwrap().status(), 404);
        let j: Value = http.get(format!("{base}/api/artifacts/{id}/v/1/changes")).send().await.unwrap().json().await.unwrap();
        assert_eq!(j, json!({ "available": false, "reason": "first" }));
        for p in ["pages", "pages/1.png", "changes"] {
            assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/{p}")).header("x-test-caller", "bot").send().await.unwrap().status(), 403, "{p}");
        }
        assert_eq!(http.get(format!("{base}/api/files/preview-support")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        // Nothing was started or stored.
        assert!(!cache_root(&app.cfg.data_dir).exists());
    }

    #[tokio::test]
    async fn a_file_that_is_not_what_it_says_falls_back_without_starting_a_tool() {
        if !tools().supports("docx") {
            return; // without tools this is the test above
        }
        let app = test_app();
        let id = hand_in(&app, "Fake", "docx", b"PK\x03\x04 not really a zip");
        let base = serve(app.clone()).await;
        let j: Value = reqwest::get(format!("{base}/api/artifacts/{id}/v/1/pages")).await.unwrap().json().await.unwrap();
        assert_eq!(j, json!({ "state": "unavailable", "reason": "format" }));
    }
}
