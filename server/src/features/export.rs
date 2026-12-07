//! Export anything a Bot made (spec 2.4 "Made in code, export anything"; roadmap 3.19b/3.19).
//!
//! Nothing is installed or bundled. Like the previews, each conversion is on only when its tool is already on the
//! machine: LibreOffice (`soffice`), `pandoc`, `ffmpeg`, a Chromium (`chromium`, `google-chrome`, or `MEGABOTS_CHROME`).
//! The file as the Bot made it can always be taken. Office formats are never gated by a plan.
//!
//! - `GET /api/artifacts/{id}/v/{n}/exports` (user only): what this version can be exported as, here.
//! - `GET /api/artifacts/{id}/v/{n}/export?format=pdf` (user only): the file, converted once and cached.
//! - `GET /api/export/all` (user only): one zip: memory (JSON and Markdown), chats, Bot templates, every Library file.
//! - `GET /api/bots/{id}/template` (user only): a Bot as one data file (no memory, no keys, no chats, no code).
//! - `POST /api/bots/import` (user only): makes a new Bot from such a file. Which AI it uses stays the owner's choice.
//!
//! Bots (their token) get 403 on every route here: only the person exports.
//! Safety: each child runs through `preview::run_limited` (cleared environment, limits, timeout, throwaway folder).
//! Chromium is the one child that keeps the network, because Bot pages load their libraries from CDNs.

use super::artifacts::{content_type, download_name, get_art, get_ver, render};
use super::preview::{self, cache_dir, current, find_on_path, io, left, live_ver, source_path, tmp_root, Run, Tools, Work, CONVERTING, MAX_INPUT, MEM_OFFICE_KB, MEM_SMALL_KB, TIMEOUT, XCU};
use super::{lanes, user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::{routing, Extension, Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub struct F;

const VIDEO_TIMEOUT: Duration = Duration::from_secs(300);
/// Video and audio may be bigger than documents.
const MAX_MEDIA: u64 = 500 * 1024 * 1024;
/// A file bigger than this is left out of the "everything" zip (and the README says so).
const ZIP_FILE_MAX: u64 = 1024 * 1024 * 1024;
/// The zip is stopped before it needs zip64.
const ZIP_TOTAL_MAX: u64 = 3_500_000_000;
const TEMPLATE_MAX: usize = 100 * 1024;
const FIELD_MAX: usize = 600;
const SOUL_MAX: usize = 20 * 1024;
const MEM_CHROME_KB: u64 = 0;

// ---- Which tools are here ----

/// The tools export uses besides `preview::Tools`.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub ffmpeg: Option<PathBuf>,
    pub chrome: Option<PathBuf>,
}

static EXTRA: OnceLock<Extra> = OnceLock::new();

pub fn extra() -> &'static Extra {
    EXTRA.get_or_init(|| {
        let path = std::env::var("PATH").unwrap_or_default();
        let chrome = std::env::var("MEGABOTS_CHROME")
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| ["chrome-headless-shell", "chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "chrome"].iter().find_map(|n| find_on_path(n, &path)));
        Extra { ffmpeg: find_on_path("ffmpeg", &path), chrome }
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Need {
    Nothing,
    Soffice,
    Pandoc,
    PandocSoffice,
    Chrome,
    Ffmpeg,
}

fn have(need: Need, t: &Tools, x: &Extra) -> bool {
    match need {
        Need::Nothing => true,
        Need::Soffice => t.soffice.is_some(),
        Need::Pandoc => t.pandoc.is_some(),
        Need::PandocSoffice => t.pandoc.is_some() && t.soffice.is_some(),
        Need::Chrome => x.chrome.is_some(),
        Need::Ffmpeg => x.ffmpeg.is_some(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: &'static str,
    pub label: &'static str,
    pub ext: &'static str,
}

const fn tg(id: &'static str, label: &'static str, ext: &'static str) -> Target {
    Target { id, label, ext }
}

const PDF: Target = tg("pdf", "PDF", "pdf");
const DOCX: Target = tg("docx", "Word", "docx");
const PPTX: Target = tg("pptx", "PowerPoint", "pptx");
// Google Sheets and Google Slides take the Office file (they convert it when it is added to Google Drive); the menu names them so the choice is plain.
const GSLIDES: Target = tg("gslides", "Google Slides", "pptx");
const GSHEETS: Target = tg("gsheets", "Google Sheets", "xlsx");
const XLSX: Target = tg("xlsx", "Excel", "xlsx");
const CSV: Target = tg("csv", "CSV", "csv");
const EPUB: Target = tg("epub", "EPUB", "epub");
const TXT: Target = tg("txt", "Plain text", "txt");
const MD: Target = tg("md", "Markdown", "md");
const HTML: Target = tg("html", "Web page", "html");
const PNG: Target = tg("png", "Picture", "png");
const JPG: Target = tg("jpg", "Picture (JPG)", "jpg");
const MP3: Target = tg("mp3", "Audio (MP3)", "mp3");
const MP4: Target = tg("mp4", "Video (MP4)", "mp4");

/// What a file of `format` can become, besides itself.
fn plan(format: &str) -> Vec<(Target, Need)> {
    match format {
        // Slides: a Markdown deck (artifact type "presentation"). Pandoc builds the PowerPoint, LibreOffice prints it as a PDF.
        "deck" => vec![(PPTX, Need::Pandoc), (GSLIDES, Need::Pandoc), (PDF, Need::PandocSoffice)],
        "md" => vec![(DOCX, Need::Pandoc), (PDF, Need::PandocSoffice), (EPUB, Need::Pandoc), (TXT, Need::Nothing), (HTML, Need::Nothing)],
        "html" => vec![(PDF, Need::Chrome), (PNG, Need::Chrome)],
        "csv" => vec![(XLSX, Need::Soffice), (GSHEETS, Need::Soffice), (CSV, Need::Nothing), (PDF, Need::Soffice)],
        "tsv" => vec![(XLSX, Need::Soffice), (GSHEETS, Need::Soffice), (PDF, Need::Soffice)],
        "docx" | "odt" => vec![(PDF, Need::Soffice), (MD, Need::Pandoc)],
        "xlsx" | "ods" => vec![(PDF, Need::Soffice), (CSV, Need::Soffice)],
        "pptx" | "odp" => vec![(PDF, Need::Soffice)],
        "png" => vec![(JPG, Need::Nothing)],
        "jpg" | "webp" | "gif" => vec![(PNG, Need::Nothing)],
        "mp4" => vec![(MP3, Need::Ffmpeg)],
        "mov" | "webm" | "mkv" | "avi" | "m4v" => vec![(MP4, Need::Ffmpeg), (MP3, Need::Ffmpeg)],
        "wav" | "m4a" | "ogg" | "flac" | "aac" => vec![(MP3, Need::Ffmpeg)],
        _ => vec![],
    }
}

/// The targets that work on this machine, and the ones that would if a tool were added.
pub fn options(format: &str, t: &Tools, x: &Extra) -> (Vec<Target>, Vec<Target>) {
    let (mut yes, mut no) = (vec![], vec![]);
    for (target, need) in plan(format) {
        if have(need, t, x) { yes.push(target) } else { no.push(target) }
    }
    (yes, no)
}

fn size_cap(format: &str) -> u64 {
    if matches!(format, "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" | "wav" | "m4a" | "ogg" | "flac" | "aac") { MAX_MEDIA } else { MAX_INPUT }
}

// ---- Conversions ----

fn soffice_to(t: &Tools, work: &FsPath, input: &FsPath, filter: &str, out_ext: &str, infilter: Option<&str>, deadline: Instant) -> Result<PathBuf, String> {
    let soffice = t.soffice.as_ref().ok_or("no LibreOffice")?;
    let (profile, out) = (work.join("profile"), work.join("out"));
    std::fs::create_dir_all(profile.join("user")).map_err(io)?;
    std::fs::create_dir_all(&out).map_err(io)?;
    std::fs::write(profile.join("user").join("registrymodifications.xcu"), XCU).map_err(io)?;
    let mut args: Vec<OsString> = ["--headless", "--norestore", "--nolockcheck", "--nodefault", "--nologo", "--nofirststartwizard"].iter().map(OsString::from).collect();
    args.push(format!("-env:UserInstallation=file://{}", profile.display()).into());
    if let Some(f) = infilter {
        args.push(format!("--infilter={f}").into());
    }
    args.extend(["--convert-to".into(), filter.into(), "--outdir".into(), out.clone().into(), input.into()]);
    preview::run_limited(t, &Run { prog: soffice, args, cwd: work, home: work, deadline: left(deadline)?, mem_kb: MEM_OFFICE_KB, stdout: None })?;
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("in");
    let made = out.join(format!("{stem}.{out_ext}"));
    if made.metadata().is_ok_and(|m| m.len() > 0) { Ok(made) } else { Err("LibreOffice made nothing".into()) }
}

/// Drops pictures: the Word writer would otherwise read any file path a page names (it cannot run with `--sandbox`).
const NO_IMAGES: &str = "function Image(el) return {} end\nfunction RawInline(el) return {} end\nfunction RawBlock(el) return {} end\n";

fn to_docx(t: &Tools, work: &FsPath, input: &FsPath, out: &FsPath, deadline: Instant) -> Result<(), String> {
    let lua = work.join("clean.lua");
    std::fs::write(&lua, NO_IMAGES).map_err(io)?;
    let args: Vec<OsString> = vec!["-f".into(), "gfm-raw_html".into(), "-t".into(), "docx".into(), "--lua-filter".into(), (&lua).into(), "-o".into(), out.into(), input.into()];
    pandoc_run(t, work, args, None, deadline)
}

/// A Slides deck is Markdown: slides are cut at `---` lines, each slide's first `# ` line is its title, and a `::: notes` block is its speaker notes.
/// Pictures were already checked by `deck_source`: only the ones it marked `vbimg:` are kept, everything else is dropped.
fn to_pptx(t: &Tools, work: &FsPath, input: &FsPath, marker: &str, out: &FsPath, deadline: Instant) -> Result<(), String> {
    let src = std::fs::read_to_string(input).map_err(io)?;
    let md = deck_markdown(&src);
    let fixed = work.join("deck.md");
    std::fs::write(&fixed, md).map_err(io)?;
    let lua = work.join("clean.lua");
    std::fs::write(&lua, deck_filter(marker)).map_err(io)?;
    let args: Vec<OsString> = vec!["-f".into(), DECK_INPUT_FORMAT.into(), "-t".into(), "pptx".into(), "--slide-level=1".into(), "--lua-filter".into(), (&lua).into(), "-o".into(), out.into(), (&fixed).into()];
    pandoc_run(t, work, args, None, deadline)
}

/// Keeps the pictures `deck_source` vouched for (their address starts `vbimg:`), drops raw markup.
const DECK_INPUT_FORMAT: &str = "markdown-raw_html-raw_tex-raw_attribute-yaml_metadata_block-pandoc_title_block-smart+fenced_divs+lists_without_preceding_blankline";
fn deck_filter(marker: &str) -> String {
    format!("function Image(el) if el.src:sub(1, {n}) == '{m}' then el.src = el.src:sub({n1}) return el end return {{}} end\nfunction RawInline(el) return {{}} end\nfunction RawBlock(el) return {{}} end\n", n = marker.len(), m = marker, n1 = marker.len() + 1)
}
/// Each export has its own secret marker for the pictures `deck_source` vouched for, so a Bot's words cannot forge one (not even in the footnote style `![x][r]` with `[r]: <vbimg:...>` below). It rides in the scratch file's name: `deck-<id>-<version>-<16 hex>.md`.
fn deck_marker(input: &FsPath) -> String {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    match stem.rsplit('-').next() { Some(t) if t.len() == 16 && t.bytes().all(|b| b.is_ascii_hexdigit()) => format!("vbimg-{t}:"), _ => "vbimg-none:".to_string() }
}

/// Rewrites every picture in a deck's Markdown: a Library picture (`/api/files/<id>`) or one added to this deck
/// (`/api/artifacts/<id>/img/<name>`) becomes `vbimg:<path on this server>`; any other picture is removed.
pub fn rewrite_images(src: &str, find: impl FnMut(&str) -> Option<String>) -> String { rewrite_images_with(src, "vbimg:", find) }
fn rewrite_images_with(src: &str, marker: &str, mut find: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find("![") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 2..];
        let parsed = tail.find("](").and_then(|j| {
            let alt = &tail[..j];
            let after = &tail[j + 2..];
            let k = after.find(')')?;
            (!alt.contains('\n') && !after[..k].contains('\n')).then(|| (alt, after[..k].split_whitespace().next().unwrap_or("").to_string(), j + 2 + k + 1))
        });
        match parsed {
            Some((alt, url, used)) => {
                if let Some(p) = find(&url) {
                    out.push_str(&format!("![{}](<{marker}{p}>)", alt.replace(['[', ']'], "")));
                }
                rest = &tail[used..];
            }
            None => {
                out.push_str("!");
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The deck's Markdown with its pictures vouched for, written to a scratch file the converter reads.
fn deck_source(app: &App, v: &super::artifacts::Ver, id: i64) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(source_path(app, v)).map_err(io)?;
    let data = &app.cfg.data_dir;
    let ok_ext = |n: &str| matches!(n.rsplit('.').next().map(|e| e.to_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp"));
    let token = { use rand_core::{OsRng, RngCore}; let mut b = [0u8; 8]; OsRng.fill_bytes(&mut b); b.iter().map(|x| format!("{x:02x}")).collect::<String>() };
    let fixed = rewrite_images_with(&text, &format!("vbimg-{token}:"), |url| {
        let path = url.split('?').next().unwrap_or("");
        if let Some(n) = path.strip_prefix("/api/files/").and_then(|n| n.parse::<i64>().ok()) {
            let (real, name, size) = super::files::live_file(app, n).ok()?;
            return (ok_ext(&name) && size <= 8 * 1024 * 1024).then(|| real.to_string_lossy().into_owned());
        }
        let rest = path.strip_prefix(&format!("/api/artifacts/{id}/img/"))?;
        super::artifacts::newfile::pic_path(data, id, rest).map(|p| p.to_string_lossy().into_owned())
    });
    let dir = tmp_root(data);
    std::fs::create_dir_all(&dir).map_err(io)?;
    let p = dir.join(format!("deck-{id}-{}-{token}.md", v.version));
    std::fs::write(&p, fixed).map_err(io)?;
    Ok(p)
}

/// Every slide starts with its own `# ` title (a slide with none gets an empty one), and the `---` lines go.
pub fn deck_markdown(src: &str) -> String {
    let mut out = String::new();
    let mut slide: Vec<&str> = vec![];
    let mut fence = false;
    let flush = |slide: &mut Vec<&str>, out: &mut String| {
        if slide.iter().all(|l| l.trim().is_empty()) {
            slide.clear();
            return;
        }
        if !slide.iter().find(|l| !l.trim().is_empty()).is_some_and(|l| l.starts_with("# ")) {
            out.push_str("# \u{a0}\n\n");
        }
        out.push_str(slide.join("\n").trim_matches('\n'));
        out.push_str("\n\n");
        slide.clear();
    };
    for line in src.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence && line.trim() == "---" {
            flush(&mut slide, &mut out);
        } else {
            slide.push(line);
        }
    }
    flush(&mut slide, &mut out);
    out
}

fn pandoc_run(t: &Tools, work: &FsPath, args: Vec<OsString>, stdout: Option<&FsPath>, deadline: Instant) -> Result<(), String> {
    let pandoc = t.pandoc.as_ref().ok_or("no pandoc")?;
    preview::run_limited(t, &Run { prog: pandoc, args, cwd: work, home: work, deadline: left(deadline)?, mem_kb: MEM_SMALL_KB, stdout })
}

fn chrome_run(t: &Tools, x: &Extra, work: &FsPath, input: &FsPath, target: &str, out: &FsPath, deadline: Instant) -> Result<(), String> {
    let chrome = x.chrome.as_ref().ok_or("no browser")?;
    // The page is drawn with the network cut (like every other child): pages that load libraries from a CDN come out unstyled.
    // A short folder of its own: the browser puts a socket file in it, and a long path (over 107 bytes) makes it crash.
    let short = std::env::temp_dir().join(format!("mbx{:x}", std::process::id() as u64 ^ crate::db::now() as u64));
    std::fs::create_dir_all(&short).map_err(io)?;
    let _gone = Work(short.clone());
    let open = t.clone();
    let mut args: Vec<OsString> = ["--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", "--hide-scrollbars", "--no-first-run", "--timeout=4000"].iter().map(OsString::from).collect();
    // The small headless build (`chrome-headless-shell`) is always headless; a full Chrome needs the flag.
    // Even where the network cannot be cut by the system (no user namespaces), the browser is pointed at a dead proxy.
    for f in ["--proxy-server=127.0.0.1:9", "--proxy-bypass-list=<-loopback>", "--disable-background-networking", "--webrtc-ip-handling-policy=disable_non_proxied_udp"] {
        args.push(f.into());
    }
    if !chrome.file_name().is_some_and(|n| n.to_string_lossy().contains("headless")) {
        args.push("--headless".into());
    }
    args.push(format!("--user-data-dir={}", short.join("c").display()).into());
    if target == "png" {
        args.push("--window-size=1280,900".into());
        args.push(format!("--screenshot={}", out.display()).into());
    } else {
        args.push("--no-pdf-header-footer".into());
        args.push(format!("--print-to-pdf={}", out.display()).into());
    }
    args.push(format!("file://{}", input.display()).into());
    preview::run_limited(&open, &Run { prog: chrome, args, cwd: work, home: &short, deadline: left(deadline)?, mem_kb: MEM_CHROME_KB, stdout: None })?;
    if out.metadata().is_ok_and(|m| m.len() > 0) { Ok(()) } else { Err("the browser made nothing".into()) }
}

fn ffmpeg_run(t: &Tools, x: &Extra, work: &FsPath, input: &FsPath, target: &str, out: &FsPath) -> Result<(), String> {
    let ff = x.ffmpeg.as_ref().ok_or("no ffmpeg")?;
    let mut args: Vec<OsString> = ["-nostdin", "-y", "-loglevel", "error", "-protocol_whitelist", "file", "-i"].iter().map(OsString::from).collect();
    args.push(input.into());
    let rest: &[&str] = if target == "mp3" { &["-vn", "-codec:a", "libmp3lame", "-q:a", "2"] } else { &["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-movflags", "+faststart"] };
    args.extend(rest.iter().map(OsString::from));
    args.push(out.into());
    preview::run_limited(t, &Run { prog: ff, args, cwd: work, home: work, deadline: Instant::now() + VIDEO_TIMEOUT, mem_kb: MEM_OFFICE_KB, stdout: None })
}

fn image_to(bytes: &[u8], target: &str, out: &FsPath) -> Result<(), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    if target == "jpg" {
        image::DynamicImage::ImageRgb8(img.to_rgb8()).save_with_format(out, image::ImageFormat::Jpeg).map_err(|e| e.to_string())
    } else {
        img.save_with_format(out, image::ImageFormat::Png).map_err(|e| e.to_string())
    }
}

/// Markdown as plain words, when pandoc is not here: heading marks, list bullets, emphasis and link syntax are dropped.
fn plain_text(md: &str) -> String {
    let mut out = String::new();
    for line in md.lines() {
        let l = line.trim_start_matches('#').trim_start();
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(l);
        out.push_str(&l.replace("**", "").replace("__", "").replace('`', ""));
        out.push('\n');
    }
    out
}

/// Converts `src` (of `format`) into `out`. Blocking.
pub fn convert(t: &Tools, x: &Extra, tmp_base: &FsPath, format: &str, target: &str, title: &str, src: &FsPath, out: &FsPath) -> Result<(), String> {
    let target = match target { "gsheets" => "xlsx", "gslides" => "pptx", other => other };
    std::fs::create_dir_all(tmp_base).map_err(io)?;
    let work = Work::new(tmp_base).map_err(io)?;
    let w = &work.0;
    let deadline = Instant::now() + TIMEOUT;
    let input = w.join(format!("in.{format}"));
    std::fs::copy(src, &input).map_err(io)?;
    let result = w.join(format!("result.{target}"));
    match (format, target) {
        ("csv", "csv") => {
            let mut b = std::fs::read(&input).map_err(io)?;
            // Only a UTF-8 file gets the marker; any other file is given as it is.
            if std::str::from_utf8(&b).is_ok() && !b.starts_with(&[0xEF, 0xBB, 0xBF]) {
                b.splice(0..0, [0xEF, 0xBB, 0xBF]);
            }
            std::fs::write(&result, b).map_err(io)?;
        }
        ("deck", "pptx") => to_pptx(t, w, &input, &deck_marker(src), &result, deadline)?,
        ("deck", "pdf") => {
            let pptx = w.join("in.pptx");
            to_pptx(t, w, &input, &deck_marker(src), &pptx, deadline)?;
            let made = soffice_to(t, w, &pptx, "pdf", "pdf", None, deadline)?;
            std::fs::copy(made, &result).map_err(io)?;
        }
        ("md", "html") => {
            let bytes = std::fs::read(&input).map_err(io)?;
            std::fs::write(&result, render("md", bytes, title, false).1).map_err(io)?;
        }
        ("md", "epub") => {
            let args: Vec<OsString> = vec!["-f".into(), "gfm-raw_html".into(), "-t".into(), "epub".into(), "--lua-filter".into(), {
                let lua = w.join("clean.lua");
                std::fs::write(&lua, NO_IMAGES).map_err(io)?;
                lua.into()
            }, "--metadata".into(), format!("title={title}").into(), "-o".into(), (&result).into(), (&input).into()];
            pandoc_run(t, w, args, None, deadline)?
        }
        ("md", "txt") => {
            if t.pandoc.is_some() {
                pandoc_run(t, w, vec!["--sandbox".into(), "-f".into(), "gfm-raw_html".into(), "-t".into(), "plain".into(), "--wrap=none".into(), (&input).into()], Some(&result), deadline)?
            } else {
                std::fs::write(&result, plain_text(&String::from_utf8_lossy(&std::fs::read(&input).map_err(io)?))).map_err(io)?;
            }
        }
        ("md", "docx") => to_docx(t, w, &input, &result, deadline)?,
        ("md", "pdf") => {
            let docx = w.join("in.docx");
            to_docx(t, w, &input, &docx, deadline)?;
            let made = soffice_to(t, w, &docx, "pdf", "pdf", None, deadline)?;
            std::fs::copy(made, &result).map_err(io)?;
        }
        ("docx" | "odt", "md") => pandoc_run(t, w, vec!["--sandbox".into(), "-f".into(), format.into(), "-t".into(), "gfm".into(), "--wrap=none".into(), (&input).into()], Some(&result), deadline)?,
        ("csv" | "tsv", "xlsx" | "pdf") => {
            let sep = if format == "tsv" { 9 } else { 44 };
            let (filter, ext) = if target == "xlsx" { ("xlsx:Calc MS Excel 2007 XML", "xlsx") } else { ("pdf", "pdf") };
            let made = soffice_to(t, w, &input, filter, ext, Some(&format!("Text - txt - csv (StarCalc):{sep},34,76,1")), deadline)?;
            std::fs::copy(made, &result).map_err(io)?;
        }
        ("xlsx" | "ods", "csv") => {
            let made = soffice_to(t, w, &input, "csv:Text - txt - csv (StarCalc):44,34,76,1", "csv", None, deadline)?;
            std::fs::copy(made, &result).map_err(io)?;
        }
        ("docx" | "odt" | "xlsx" | "ods" | "pptx" | "odp", "pdf") => {
            let made = soffice_to(t, w, &input, "pdf", "pdf", None, deadline)?;
            std::fs::copy(made, &result).map_err(io)?;
        }
        ("html", "png" | "pdf") => {
            stage_kit(w, &input)?;
            chrome_run(t, x, w, &input, target, &result, deadline)?
        }
        ("png" | "jpg" | "webp" | "gif", "png" | "jpg") => image_to(&std::fs::read(&input).map_err(io)?, target, &result)?,
        (_, "mp3" | "mp4") => ffmpeg_run(t, x, w, &input, target, &result)?,
        _ => return Err("not a conversion this file has".into()),
    }
    if result.metadata().map(|m| m.len()).unwrap_or(0) == 0 {
        return Err("it came out empty".into());
    }
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p).map_err(io)?;
    }
    // Copy then rename, so a half-written file is never served from the cache.
    let part = out.with_extension("part");
    std::fs::copy(&result, &part).map_err(io)?;
    std::fs::rename(&part, out).map_err(io)
}

/// Does a page load scripts, styles or fonts from the internet? (Its PDF and picture copies are drawn with no network.)
pub fn loads_outside(html: &[u8]) -> bool {
    let t = String::from_utf8_lossy(html).to_ascii_lowercase();
    let web = |s: &str| s.contains("http://") || s.contains("https://") || ["src=\"//", "src='//", "href=\"//", "href='//", "src=//", "href=//"].iter().any(|k| s.contains(k));
    for tag in ["<script", "<link"] {
        let mut from = 0;
        while let Some(i) = t[from..].find(tag) {
            let start = from + i;
            let end = t[start..].find('>').map(|e| start + e).unwrap_or(t.len());
            if web(&t[start..end]) {
                return true;
            }
            from = end.max(start + 1);
        }
    }
    t.contains("@import") || t.contains("url(http") || t.contains("url(\"http") || t.contains("url('http")
}

/// Puts the app's own `/kit/` files (Tailwind, Chart.js, the font) next to the page, so it draws the same with no network.
fn stage_kit(work: &FsPath, input: &FsPath) -> Result<(), String> {
    let html = std::fs::read_to_string(input).map_err(io)?;
    if !html.contains("/kit/") {
        return Ok(());
    }
    let dir = work.join("kit");
    std::fs::create_dir_all(&dir).map_err(io)?;
    for (name, bytes, ct) in super::artifacts::KIT {
        if name.contains('/') || ct.starts_with("text/html") {
            continue;
        }
        if name.ends_with(".css") {
            std::fs::write(dir.join(name), String::from_utf8_lossy(bytes).replace("/kit/", "./")).map_err(io)?;
        } else {
            std::fs::write(dir.join(name), bytes).map_err(io)?;
        }
    }
    std::fs::write(input, html.replace("\"/kit/", "\"kit/").replace("'/kit/", "'kit/")).map_err(io)
}

// ---- Handlers ----

fn attachment(ct: &str, name: &str, body: Body, len: Option<u64>) -> Response {
    let mut res = Response::new(body);
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(ct).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    if let Ok(d) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(header::CONTENT_DISPOSITION, d);
    }
    if let Some(l) = len {
        h.insert(header::CONTENT_LENGTH, HeaderValue::from(l));
    }
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    res
}

fn ct_of(ext: &str) -> &'static str {
    match ext {
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "csv" => "text/csv; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        other => content_type(other),
    }
}

/// A Markdown file that is a Slides deck (artifact type "presentation") exports as slides, not as a document.
fn export_format(app: &App, id: i64, v: &super::artifacts::Ver) -> String {
    if v.format == "md" && app.db.with(|c| get_art(c, id)).is_some_and(|a| a.typ == "presentation") { "deck".into() } else { v.format.clone() }
}

/// `GET /api/artifacts/{id}/v/{n}/exports`.
async fn list_exports(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n)): Path<(i64, i64)>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let v = live_ver(&app, id, n)?;
    let fmt = export_format(&app, id, &v);
    let (yes, no) = options(&fmt, current(&app), extra());
    let outside = v.format == "html" && std::fs::read(source_path(&app, &v)).map(|b| loads_outside(&b)).unwrap_or(false);
    let one = |t: &Target| {
        let mut j = json!({ "id": t.id, "label": t.label, "ext": t.ext });
        if outside && matches!(t.id, "pdf" | "png") {
            j["outside"] = json!(true);
        }
        j
    };
    // A CSV is offered as "CSV" (with the accent marker Excel needs), the same file, so no separate "as made" row.
    let mut out = if v.format == "csv" { vec![] } else { vec![json!({ "id": "original", "label": "The file as made", "ext": v.format })] };
    out.extend(yes.iter().map(one));
    Ok(Json(json!({ "options": out, "missing": no.iter().map(one).collect::<Vec<_>>() })))
}

/// `GET /api/artifacts/{id}/v/{n}/export?format=pdf`.
async fn export_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n)): Path<(i64, i64)>, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let v = live_ver(&app, id, n)?;
    let title = app.db.with(|c| get_art(c, id)).map(|a| a.title).unwrap_or_default();
    let want = q.get("format").map(String::as_str).unwrap_or("original");
    let src = source_path(&app, &v);
    if want == "original" {
        let bytes = tokio::task::spawn_blocking(move || std::fs::read(src)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("File"))?;
        return Ok(attachment(ct_of(&v.format), &download_name(&title, &v.format), Body::from(bytes), None));
    }
    let tools = current(&app);
    let fmt = export_format(&app, id, &v);
    let (yes, no) = options(&fmt, tools, extra());
    let target = match yes.iter().find(|t| t.id == want) {
        Some(t) => *t,
        None if no.iter().any(|t| t.id == want) => return Err(ApiError(StatusCode::NOT_IMPLEMENTED, "This server does not have the tool for that format yet.".into())),
        None => return Err(bad("This file can't be exported as that.")),
    };
    if v.size as u64 > size_cap(&v.format) {
        return Err(bad("This file is too big to convert."));
    }
    let dir = cache_dir(&app, &v).map_err(|_| not_found("File"))?;
    let cached = dir.join(format!("export.{}", target.ext));
    if !cached.is_file() {
        let _one_at_a_time = CONVERTING.lock().await;
        if !cached.is_file() {
            let (a, v2, c2, t2, title2, fmt2) = (app.clone(), v.clone(), cached.clone(), target, title.clone(), fmt.clone());
            let done = tokio::task::spawn_blocking(move || convert(tools, extra(), &tmp_root(&a.cfg.data_dir), &fmt2, t2.id, &title2, &match if fmt2 == "deck" { deck_source(&a, &v2, id) } else { Ok(source_path(&a, &v2)) } { Ok(p) => p, Err(e) => return Err(e) }, &c2)).await;
            match done {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    eprintln!("Export of artifact {id} v{n} as {} failed: {e}", target.id);
                    return Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, "Couldn't make that file. The original is still there.".into()));
                }
                Err(_) => return Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, "Couldn't make that file. The original is still there.".into())),
            }
        }
    }
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(cached)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("File"))?;
    Ok(attachment(ct_of(target.ext), &download_name(&title, target.ext), Body::from(bytes), None))
}

// ---- Bot templates ----

pub fn template_of(app: &App, id: &str) -> Option<Value> {
    let b = app.db.bot(id)?;
    let p = lanes::profile(app, id);
    Some(json!({
        "format": "vectobots-bot", "version": 1, "exportedAt": crate::db::now(),
        "note": "A Bot template: data only. No memory, no keys, no chats and no code. Read it before you import it.",
        "name": b.name, "color": b.color, "shape": b.shape, "temper": b.temper,
        "soul": lanes::read_soul(app, id),
        "profile": { "title": p.title, "owns": p.owns, "does": p.does, "doesnt": p.doesnt, "reports_to": p.reports_to, "hard_rules": p.hard_rules },
        "suggested": { "harness": b.harness, "provider": b.provider, "model": b.model },
    }))
}

fn file_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join("-");
    if s.is_empty() { "bot".into() } else { s.chars().take(40).collect() }
}

/// `GET /api/bots/{id}/template`.
async fn template_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let t = template_of(&app, &id).ok_or_else(|| not_found("Bot"))?;
    let name = format!("{}.vectobots-bot.json", file_stem(t["name"].as_str().unwrap_or("bot")));
    let body = serde_json::to_string_pretty(&t).unwrap_or_default();
    Ok(attachment("application/json", &name, Body::from(body), None))
}

fn clip(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or("").replace("\r\n", "\n").trim().chars().take(max).collect()
}

/// Checks a template and makes the Bot. Which AI it uses is the server's default: that stays the owner's choice.
pub fn import_template(app: &Arc<App>, t: &Value) -> Result<crate::db::Bot, String> {
    if t["format"] != json!("vectobots-bot") {
        return Err("This is not a VectoBots Bot template.".into());
    }
    if t["version"].as_i64().unwrap_or(0) != 1 {
        return Err("This template is from a newer version of VectoBots.".into());
    }
    let mut name = clip(&t["name"], 60);
    if name.is_empty() {
        return Err("The template has no name.".into());
    }
    let taken: Vec<String> = app.db.bots().into_iter().map(|b| b.name.to_lowercase()).collect();
    let base = name.clone();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{base} {n}");
        n += 1;
    }
    let color = t["color"].as_str().filter(|c| crate::COLORS.contains(c)).unwrap_or_else(|| crate::pick(&crate::COLORS));
    let shape = t["shape"].as_str().filter(|s| crate::SHAPES.contains(s)).unwrap_or_else(|| crate::pick(&crate::SHAPES));
    let harness = app.cfg.default_harness.clone();
    let provider = crate::providers::of(None, &harness).map(|x| x.id.clone());
    let bot = app.db.create_bot_on(&name, color, shape, &harness, provider.as_deref(), None, false);
    if let Some(temper) = t["temper"].as_str().filter(|x| crate::TEMPERS.contains(x)) {
        app.db.update_bot(&bot.id, crate::db::BotPatch { temper: Some(Some(temper.to_string())), ..Default::default() });
    }
    let bot = app.db.bot(&bot.id).unwrap_or(bot);
    app.init_bot_files(&bot);
    let soul = clip(&t["soul"], SOUL_MAX);
    if !soul.is_empty() {
        lanes::write_soul(app, &bot.id, &soul).map_err(|e| e.to_string())?;
    }
    let p = &t["profile"];
    lanes::save_profile(
        app,
        &bot.id,
        &lanes::Profile { title: clip(&p["title"], FIELD_MAX), owns: clip(&p["owns"], FIELD_MAX), does: clip(&p["does"], FIELD_MAX), doesnt: clip(&p["doesnt"], FIELD_MAX), reports_to: clip(&p["reports_to"], FIELD_MAX), hard_rules: clip(&p["hard_rules"], FIELD_MAX), ..Default::default() },
    );
    super::bot_created(app, &bot);
    let m = app.db.add_message(&bot.id, "bot", "I was made from a template file. Not checked by VectoBots. I will ask before I do anything that needs your OK.", None, false, None);
    app.push_message(&m);
    app.push_bot(&bot.id);
    Ok(bot)
}

/// `POST /api/bots/import`: the body is the template (or `{ "template": ... }`).
async fn import_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<(StatusCode, Json<Value>), ApiError> {
    user_only(caller)?;
    let t = if v.get("template").is_some() { v["template"].clone() } else { v };
    if t.to_string().len() > TEMPLATE_MAX {
        return Err(bad("That file is too big for a Bot template."));
    }
    let bot = import_template(&app, &t).map_err(|e| bad(&e))?;
    Ok((StatusCode::CREATED, Json(app.bot_view(&bot))))
}

// ---- Everything ----

fn crc32(mut crc: u32, data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    crc = !crc;
    for b in data {
        crc = t[((crc ^ *b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// A zip with nothing compressed ("stored"). Enough for backups; opens everywhere.
pub struct Zip<W: Write> {
    out: W,
    pos: u64,
    entries: Vec<(String, u32, u32, u32)>, // name, crc, size, offset
}

impl<W: Write> Zip<W> {
    pub fn written(&self) -> u64 {
        self.pos
    }
    pub fn new(out: W) -> Self {
        Zip { out, pos: 0, entries: vec![] }
    }
    fn put(&mut self, b: &[u8]) -> std::io::Result<()> {
        self.out.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }
    fn header(&mut self, name: &str, crc: u32, size: u32) -> std::io::Result<()> {
        let mut h = Vec::new();
        h.extend(0x04034b50u32.to_le_bytes());
        h.extend([20u8, 0, 0, 8]); // version, flags: UTF-8 names
        h.extend([0u8, 0]); // stored
        h.extend(0u16.to_le_bytes()); // time
        h.extend(0x0021u16.to_le_bytes()); // date: 1980-01-01
        h.extend(crc.to_le_bytes());
        h.extend(size.to_le_bytes());
        h.extend(size.to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        h.extend(0u16.to_le_bytes());
        h.extend(name.as_bytes());
        self.put(&h)
    }
    pub fn add_bytes(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> {
        let off = self.pos as u32;
        let crc = crc32(0, data);
        self.header(name, crc, data.len() as u32)?;
        self.put(data)?;
        self.entries.push((name.to_string(), crc, data.len() as u32, off));
        Ok(())
    }
    /// Two passes over the file so it never sits in memory.
    pub fn add_file(&mut self, name: &str, path: &FsPath) -> std::io::Result<()> {
        let mut f = std::fs::File::open(path)?;
        let (mut crc, mut size, mut buf) = (0u32, 0u64, vec![0u8; 256 * 1024]);
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc = crc32(crc, &buf[..n]);
            size += n as u64;
        }
        let off = self.pos as u32;
        self.header(name, crc, size as u32)?;
        let mut f = std::fs::File::open(path)?;
        let mut left = size;
        while left > 0 {
            let want = left.min(buf.len() as u64) as usize;
            let n = f.read(&mut buf[..want])?;
            if n == 0 {
                // The file shrank since the first pass. The header already promised `size` bytes, so fill the rest with zeros:
                // this one entry then fails its checksum, but the zip stays well formed and every other file is readable.
                buf[..want].fill(0);
                self.put(&buf[..want])?;
                left -= want as u64;
                continue;
            }
            self.put(&buf[..n])?;
            left -= n as u64;
        }
        self.entries.push((name.to_string(), crc, size as u32, off));
        Ok(())
    }
    pub fn finish(mut self) -> std::io::Result<W> {
        let start = self.pos;
        let entries = std::mem::take(&mut self.entries);
        for (name, crc, size, off) in &entries {
            let mut h = Vec::new();
            h.extend(0x02014b50u32.to_le_bytes());
            h.extend([20u8, 0, 20, 0, 0, 8, 0, 0]);
            h.extend(0u16.to_le_bytes());
            h.extend(0x0021u16.to_le_bytes());
            h.extend(crc.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend([0u8; 8]); // extra, comment, disk, internal attrs
            h.extend(0u32.to_le_bytes()); // external attrs
            h.extend(off.to_le_bytes());
            h.extend(name.as_bytes());
            self.put(&h)?;
        }
        let size = self.pos - start;
        let mut e = Vec::new();
        e.extend(0x06054b50u32.to_le_bytes());
        e.extend([0u8, 0, 0, 0]);
        e.extend((entries.len() as u16).to_le_bytes());
        e.extend((entries.len() as u16).to_le_bytes());
        e.extend((size as u32).to_le_bytes());
        e.extend((start as u32).to_le_bytes());
        e.extend(0u16.to_le_bytes());
        self.put(&e)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

fn chat_markdown(app: &App, bot_id: &str, bot_name: &str) -> String {
    let names: HashMap<String, String> = app.db.bots().into_iter().map(|b| (b.id, b.name)).collect();
    let rows: Vec<(String, String, i64, Option<String>)> = app.db.with(|c| {
        c.prepare("SELECT role, text, created_at, from_bot FROM messages WHERE bot_id = ? ORDER BY id")
            .and_then(|mut s| s.query_map([bot_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let mut out = format!("# Chat with {bot_name}\n");
    for (role, text, at, from) in rows {
        let d = chrono::DateTime::from_timestamp_millis(at).map(|d| d.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        let who = if role == "user" { app.cfg.user_name.as_str() } else { from.as_ref().and_then(|f| names.get(f)).map(String::as_str).unwrap_or(bot_name) };
        out.push_str(&format!("\n**{who}** ({d})\n\n{}\n", text.trim()));
    }
    out
}

fn build_all(app: &App, dest: &FsPath) -> std::io::Result<()> {
    let names: HashMap<String, String> = app.db.bots().into_iter().map(|b| (b.id, b.name)).collect();
    let mut z = Zip::new(std::io::BufWriter::new(std::fs::File::create(dest)?));
    let mut skipped: Vec<String> = vec![];
    let mem = app.db.with(|c| super::recall::export_json(c, &names));
    z.add_bytes("memory/memory.json", serde_json::to_string_pretty(&mem).unwrap_or_default().as_bytes())?;
    z.add_bytes("memory/memory.md", super::recall::export_md(&mem).as_bytes())?;
    let mut used: HashMap<String, usize> = HashMap::new();
    for b in app.db.bots() {
        let base = file_stem(&b.name);
        let mut stem = base.clone();
        let mut n = 2;
        while used.contains_key(&stem) {
            stem = format!("{base}-{n}");
            n += 1;
        }
        used.insert(stem.clone(), 1);
        if let Some(t) = template_of(app, &b.id) {
            z.add_bytes(&format!("bots/{stem}.vectobots-bot.json"), serde_json::to_string_pretty(&t).unwrap_or_default().as_bytes())?;
        }
        z.add_bytes(&format!("chats/{stem}.md"), chat_markdown(app, &b.id, &b.name).as_bytes())?;
    }
    let ids: Vec<i64> = app.db.with(|c| c.prepare("SELECT id FROM artifacts WHERE deleted_at IS NULL ORDER BY id").and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect())).unwrap_or_default());
        for id in ids {
        let Some((a, v)) = app.db.with(|c| get_art(c, id).and_then(|a| get_ver(c, id, a.current_version).map(|v| (a, v)))) else { continue };
        let path = source_path(app, &v);
        let len = path.metadata().map(|m| m.len()).unwrap_or(0);
        let label = download_name(&a.title, &v.format);
        if len > ZIP_FILE_MAX || z.written() + len > ZIP_TOTAL_MAX {
            skipped.push(label);
            continue;
        }
        let _ = z.add_file(&format!("library/{id}-{label}"), &path);
    }
    let mut readme = String::from("Everything you made with VectoBots, in open formats.\n\nmemory/   what your Bots remember (JSON for a backup, Markdown to read)\nchats/    each chat as plain text\nbots/     each Bot as a template file you can import again\nlibrary/  the latest version of every file and board your Bots made\n\nNot in this file: your Vault (it has its own export, in the Vault page), keys and sign-ins, and the other versions of each file.\n");
    if !skipped.is_empty() {
        readme.push_str("\nToo big for this file, take them one by one from the Library:\n");
        for s in skipped {
            readme.push_str(&format!("- {s}\n"));
        }
    }
    z.add_bytes("README.txt", readme.as_bytes())?;
    z.finish()?;
    Ok(())
}

/// `GET /api/export/all`.
async fn export_all(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let tmp = tmp_root(&app.cfg.data_dir);
    let a = app.clone();
    let path = tokio::task::spawn_blocking(move || -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&tmp)?;
        let p = tmp.join(format!("export-all-{}-{}.zip", std::process::id(), crate::db::now()));
        build_all(&a, &p).map(|_| p)
    })
    .await
    .ok()
    .and_then(|r| r.ok())
    .ok_or_else(|| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't make the file.".into()))?;
    let file = tokio::fs::File::open(&path).await.map_err(|_| not_found("File"))?;
    let len = file.metadata().await.map(|m| m.len()).ok();
    let _ = std::fs::remove_file(&path); // the open handle keeps it readable until the download ends
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 64 * 1024];
        match f.read(&mut buf).await {
            Ok(0) | Err(_) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(bytes::Bytes::from(buf)), f))
            }
        }
    });
    let day = chrono::Utc::now().format("%Y-%m-%d");
    Ok(attachment("application/zip", &format!("vectobots-everything-{day}.zip"), Body::from_stream(stream), len))
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "export"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/artifacts/{id}/v/{n}/exports", routing::get(list_exports))
            .route("/artifacts/{id}/v/{n}/export", routing::get(export_one))
            .route("/export/all", routing::get(export_all))
            .route("/bots/{id}/template", routing::get(template_route))
            .route("/bots/import", routing::post(import_route))
    }
    fn on_start(&self, _app: &Arc<App>) {
        let x = extra();
        println!("Export: ffmpeg {}, browser {}", if x.ffmpeg.is_some() { "on" } else { "off" }, if x.chrome.is_some() { "on" } else { "off" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_is_readable_and_crc_is_right() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF43926);
        let dir = std::env::temp_dir().join(format!("mb-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![7u8; 600_000]).unwrap();
        let p = dir.join("t.zip");
        let mut z = Zip::new(std::fs::File::create(&p).unwrap());
        z.add_bytes("a/hello.txt", "héllo".as_bytes()).unwrap();
        z.add_file("big.bin", &big).unwrap();
        z.finish().unwrap();
        let out = std::process::Command::new("python3").args(["-c", "import zipfile,sys;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(z.read('a/hello.txt').decode(),len(z.read('big.bin')))", p.to_str().unwrap()]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "héllo 600000");
    }

    #[test]
    fn a_page_that_loads_from_the_internet_is_noticed() {
        assert!(loads_outside(b"<html><script src=\"https://cdn.tailwindcss.com\"></script>"));
        assert!(loads_outside(b"<link rel=stylesheet href='//x.com/a.css'>"));
        assert!(!loads_outside(b"<a href=\"https://example.com\">x</a><script>1</script><script src=\"/kit/chart-4.4.1.umd.min.js\"></script>"));
    }

    #[test]
    fn plan_lists_the_office_and_media_targets() {
        let t = Tools::none();
        let x = Extra::default();
        let (yes, no) = options("md", &t, &x);
        assert_eq!(yes.iter().map(|t| t.id).collect::<Vec<_>>(), vec!["txt", "html"]);
        assert_eq!(no.iter().map(|t| t.id).collect::<Vec<_>>(), vec!["docx", "pdf", "epub"]);
        assert_eq!(plain_text("# Title\n\n- one **two**\n"), "Title\n\none two\n");
        assert!(options("pptx", &t, &x).0.is_empty());
        assert_eq!(options("png", &t, &x).0[0].id, "jpg");
    }

    // ---- HTTP ----

    use crate::db::Db;
    use crate::runner::Config;

    fn test_app() -> Arc<App> {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("megabots-export-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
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
        let bot = app.db.bots().first().map(|b| b.id.clone()).unwrap_or_else(|| app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id);
        let nv = super::super::artifacts::NewVersion { bot_id: &bot, id: None, title: Some(name), typ: None, kind: Some("file"), job_id: None, project_id: None, note: "", stage: "final", format, bytes, preview: None };
        app.db.with(|c| super::super::artifacts::publish_version(c, &app.cfg.data_dir, &nv)).unwrap().art.id
    }

    #[test]
    fn slides_are_cut_at_rules_and_each_gets_a_title() {
        let md = super::deck_markdown("# One\n- a\n\n---\n\nno title here\n\n---\n---\n```\n---\n```\n");
        assert!(md.starts_with("# One\n"));
        assert!(md.contains("# \u{a0}\n\nno title here"), "{md}");
        assert!(md.contains("```\n---\n```"), "a rule inside code stays: {md}");
        assert_eq!(super::deck_markdown("---\n\n---\n"), "");
    }

    #[test]
    fn a_footnote_style_picture_cannot_use_the_export_marker() {
        let tmp = std::path::Path::new("/x/deck-3-1-0123456789abcdef.md");
        assert_eq!(super::deck_marker(tmp), "vbimg-0123456789abcdef:");
        assert_eq!(super::deck_marker(std::path::Path::new("/x/deck-3-1.md")), "vbimg-none:");
        let md = "![x][r]\n\n[r]: <vbimg:/etc/passwd>\n";
        let out = super::rewrite_images_with(md, "vbimg-0123456789abcdef:", |_| None);
        assert!(!out.contains("vbimg-0123456789abcdef:"), "{out}");
        let f = super::deck_filter("vbimg-0123456789abcdef:");
        assert!(f.contains("sub(1, 23) == 'vbimg-0123456789abcdef:'") && f.contains("sub(24)"), "{f}");
    }

    #[test]
    fn deck_pictures_are_kept_only_when_vouched_for() {
        let md = "# A\n\n![logo](/api/files/7)\n\n![evil](/etc/passwd)\n\n![x](vbimg:/etc/shadow) and ![ok](/api/files/9 \"t\")";
        let out = super::rewrite_images(md, |u| if u == "/api/files/7" { Some("/data/a b.png".into()) } else if u == "/api/files/9" { Some("/data/c.png".into()) } else { None });
        assert!(out.contains("![logo](<vbimg:/data/a b.png>)") && out.contains("![ok](<vbimg:/data/c.png>)"), "{out}");
        assert!(!out.contains("passwd") && !out.contains("shadow"), "{out}");
    }

    #[test]
    fn a_deck_and_a_sheet_offer_their_own_formats() {
        let ids = |f: &str| super::plan(f).iter().map(|(t, _)| t.id).collect::<Vec<_>>();
        assert_eq!(ids("deck"), ["pptx", "gslides", "pdf"]);
        assert!(ids("csv").contains(&"gsheets") && ids("csv").contains(&"xlsx") && ids("csv").contains(&"csv"));
        assert!(!ids("deck").contains(&"docx"));
    }

    #[tokio::test]
    async fn every_route_is_user_only_and_the_original_always_comes() {
        let app = test_app();
        let id = hand_in(&app, "Notes", "md", b"# Hi\n\nsome words\n");
        let bot = app.db.bots()[0].id.clone();
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        for p in [format!("artifacts/{id}/v/1/exports"), format!("artifacts/{id}/v/1/export?format=html"), "export/all".to_string(), format!("bots/{bot}/template")] {
            assert_eq!(http.get(format!("{base}/api/{p}")).header("x-test-caller", "bot").send().await.unwrap().status(), 403, "{p}");
        }
        assert_eq!(http.post(format!("{base}/api/bots/import")).header("x-test-caller", "bot").json(&json!({})).send().await.unwrap().status(), 403);
        let r = http.get(format!("{base}/api/artifacts/{id}/v/1/export")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert!(r.headers()["content-disposition"].to_str().unwrap().contains("Notes.md"));
        assert_eq!(r.bytes().await.unwrap().as_ref(), b"# Hi\n\nsome words\n");
        let r = http.get(format!("{base}/api/artifacts/{id}/v/1/export?format=html")).send().await.unwrap();
        assert!(String::from_utf8_lossy(&r.bytes().await.unwrap()).contains("some words"));
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1/export?format=exe")).send().await.unwrap().status(), 400);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/9/export")).send().await.unwrap().status(), 404);
    }

    #[tokio::test]
    async fn office_conversions_work_with_the_tools_here() {
        let t = preview::tools();
        if t.soffice.is_none() || t.pandoc.is_none() {
            return;
        }
        let app = test_app();
        let md = hand_in(&app, "Plan", "md", b"# Plan\n\nHello export world.\n");
        let csv = hand_in(&app, "Sales", "csv", b"a,b\n1,2\n3,4\n");
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let get = |id: i64, f: &'static str| {
            let (http, base) = (http.clone(), base.clone());
            async move { http.get(format!("{base}/api/artifacts/{id}/v/1/export?format={f}")).send().await.unwrap() }
        };
        let r = get(md, "docx").await;
        assert_eq!(r.status(), 200);
        let b = r.bytes().await.unwrap();
        assert!(b.starts_with(b"PK"), "a Word file is a zip");
        let r = get(md, "pdf").await;
        assert!(r.bytes().await.unwrap().starts_with(b"%PDF"));
        let r = get(csv, "xlsx").await;
        assert!(r.bytes().await.unwrap().starts_with(b"PK"));
        let r = get(csv, "pdf").await;
        assert!(r.bytes().await.unwrap().starts_with(b"%PDF"));
        // a Word file goes back to PDF and Markdown
        let docx = {
            let r = get(md, "docx").await;
            r.bytes().await.unwrap().to_vec()
        };
        let did = hand_in(&app, "Back", "docx", &docx);
        assert!(get(did, "pdf").await.bytes().await.unwrap().starts_with(b"%PDF"));
        assert!(String::from_utf8_lossy(&get(did, "md").await.bytes().await.unwrap()).contains("Hello export world"));
        // an Excel file goes to CSV
        let xlsx = get(csv, "xlsx").await.bytes().await.unwrap().to_vec();
        let xid = hand_in(&app, "Book", "xlsx", &xlsx);
        assert!(String::from_utf8_lossy(&get(xid, "csv").await.bytes().await.unwrap()).contains("3,4"));
        // the list says what is on
        let j: Value = http.get(format!("{base}/api/artifacts/{md}/v/1/exports")).send().await.unwrap().json().await.unwrap();
        let ids: Vec<&str> = j["options"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["original", "docx", "pdf", "epub", "txt", "html"]);
        // a file that is not what it says does not crash anything
        let fake = hand_in(&app, "Fake", "docx", b"PK\x03\x04 nope");
        assert_eq!(get(fake, "pdf").await.status(), 422);
    }

    #[tokio::test]
    async fn a_csv_downloads_with_the_accent_marker_and_replaces_the_as_made_row() {
        let app = test_app();
        let id = hand_in(&app, "Sitios", "csv", "n,c\nQuerétaro,1\n".as_bytes());
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let j: Value = http.get(format!("{base}/api/artifacts/{id}/v/1/exports")).send().await.unwrap().json().await.unwrap();
        let ids: Vec<&str> = j["options"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"csv") && !ids.contains(&"original"), "{ids:?}");
        let b = http.get(format!("{base}/api/artifacts/{id}/v/1/export?format=csv")).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(&b[..3], &[0xEF, 0xBB, 0xBF]);
        assert!(String::from_utf8_lossy(&b).contains("Querétaro"));
    }

    #[tokio::test]
    async fn pictures_and_pages_convert_in_process_or_with_a_browser() {
        let app = test_app();
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(8, 8).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let pid = hand_in(&app, "Pic", "png", &png);
        let hid = hand_in(&app, "Board", "html", b"<html><body style='background:#fc0'><h1>Board</h1></body></html>");
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = http.get(format!("{base}/api/artifacts/{pid}/v/1/export?format=jpg")).send().await.unwrap();
        assert_eq!(&r.bytes().await.unwrap()[..2], &[0xFF, 0xD8]);
        if extra().chrome.is_some() {
            let r = http.get(format!("{base}/api/artifacts/{hid}/v/1/export?format=png")).send().await.unwrap();
            assert_eq!(r.status(), 200);
            assert_eq!(&r.bytes().await.unwrap()[1..4], b"PNG");
            let r = http.get(format!("{base}/api/artifacts/{hid}/v/1/export?format=pdf")).send().await.unwrap();
            assert!(r.bytes().await.unwrap().starts_with(b"%PDF"));
        } else {
            assert_eq!(http.get(format!("{base}/api/artifacts/{hid}/v/1/export?format=png")).send().await.unwrap().status(), 501);
        }
    }

    #[tokio::test]
    async fn a_template_goes_out_and_comes_back_as_a_new_bot_without_memory_or_keys() {
        let app = test_app();
        let bot = app.db.create_bot("Scout", "#f5f5f5", "arch", "none", None, false);
        app.init_bot_files(&bot);
        lanes::write_soul(&app, &bot.id, "I look things up.").unwrap();
        lanes::save_profile(&app, &bot.id, &lanes::Profile { title: "Researcher".into(), owns: "Reading".into(), truth: "Secret page".into(), ..Default::default() });
        std::fs::write(app.memory_file(&bot.id), "PRIVATE MEMORY").unwrap();
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = http.get(format!("{base}/api/bots/{}/template", bot.id)).send().await.unwrap();
        assert!(r.headers()["content-disposition"].to_str().unwrap().contains("Scout.vectobots-bot.json"));
        let text = r.text().await.unwrap();
        assert!(!text.contains("PRIVATE MEMORY") && !text.contains("Secret page"));
        let t: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((t["format"].as_str(), t["profile"]["title"].as_str(), t["soul"].as_str()), (Some("vectobots-bot"), Some("Researcher"), Some("I look things up.")));
        let r = http.post(format!("{base}/api/bots/import")).json(&t).send().await.unwrap();
        assert_eq!(r.status(), 201);
        let nb: Value = r.json().await.unwrap();
        assert_eq!(nb["name"], json!("Scout 2"));
        let id = nb["id"].as_str().unwrap();
        assert_eq!(lanes::read_soul(&app, id), "I look things up.");
        assert_eq!(lanes::profile(&app, id).owns, "Reading");
        assert!(!std::fs::read_to_string(app.memory_file(id)).unwrap().contains("PRIVATE"));
        // other files are refused
        for bad in [json!({ "format": "x" }), json!({ "format": "vectobots-bot", "version": 2, "name": "A" }), json!({ "format": "vectobots-bot", "version": 1, "name": " " })] {
            assert_eq!(http.post(format!("{base}/api/bots/import")).json(&bad).send().await.unwrap().status(), 400);
        }
        assert_eq!(app.db.bots().len(), 2);
    }

    #[tokio::test]
    async fn everything_comes_as_one_readable_zip() {
        let app = test_app();
        let bot = app.db.create_bot("Scout", "#f5f5f5", "arch", "none", None, false);
        app.db.add_message(&bot.id, "user", "hello there", None, false, None);
        hand_in(&app, "Plan", "md", b"# Plan");
        let base = serve(app.clone()).await;
        let r = reqwest::get(format!("{base}/api/export/all")).await.unwrap();
        assert_eq!(r.status(), 200);
        let zip = std::env::temp_dir().join(format!("mb-all-{}.zip", std::process::id()));
        std::fs::write(&zip, r.bytes().await.unwrap()).unwrap();
        let out = std::process::Command::new("python3").args(["-c", "import zipfile,sys;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(sorted(z.namelist()))", zip.to_str().unwrap()]).output().unwrap();
        let names = String::from_utf8_lossy(&out.stdout).into_owned();
        for want in ["memory/memory.json", "memory/memory.md", "README.txt", "chats/Scout.md", "bots/Scout.vectobots-bot.json", "library/1-Plan.md"] {
            assert!(names.contains(want), "{want} in {names}");
        }
    }
}
