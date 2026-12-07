//! Import from Notion (brain leftover N4). The owner exports their workspace from Notion ("Export all workspace content",
//! Markdown and CSV), then uploads the .zip (or one .md page) on the Notes page, "Import". No Notion sign-in, no API key, nothing
//! leaves the server.
//!
//! What it does: keeps page titles and the folder structure under `Areas/Notion/`; turns Notion's "Name 0123abc...32 hex" file and
//! folder names into clean names; turns links between pages into [[wikilinks]]; skips images and other files with a plain count;
//! holds back a page that looks like it holds a password, key or card number; never overwrites a note (a page already there with
//! the same text is skipped, a different one at the same name gets "(2)"). A first look (`dry=1`) writes nothing and returns the
//! same summary, so the owner confirms before anything is written.
//!
//! The zip is read by the small reader in this file (stored and deflate, no new dependency), with limits against zip bombs.

use super::{notes, user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct F;

/// The upload, in bytes.
const MAX_UPLOAD: usize = 100 * 1024 * 1024;
/// All pages together, after unzipping.
const MAX_UNZIPPED: usize = 400 * 1024 * 1024;
const MAX_ENTRIES: usize = 30_000;
const MAX_PAGE: usize = 8 * 1024 * 1024;
const ROOT: &str = "Areas/Notion";
/// A long page is split into parts of about this size, so each stays under the note limit.
const PART: usize = 56 * 1024;

impl Feature for F {
    fn name(&self) -> &'static str {
        "notion_import"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch("CREATE TABLE IF NOT EXISTS notion_imports (id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, name TEXT NOT NULL, result TEXT NOT NULL);").unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/vault/import/notion", post(import_route).layer(DefaultBodyLimit::max(MAX_UPLOAD + 64 * 1024))).route("/vault/import/history", get(history_route))
    }
}

// ---------------------------------------------------------------- names

/// Notion adds a space and 32 hex digits to every page and folder name. `Plan 0123456789abcdef0123456789abcdef` becomes `Plan`.
/// Also tidies characters a file name cannot carry. Pure.
pub fn clean_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if let Some(stem) = s.strip_suffix(".md") {
        s = stem.to_string();
    }
    let s = s.trim();
    let b = s.as_bytes();
    let mut end = s.len();
    if b.len() >= 32 && b[b.len() - 32..].iter().all(|c| c.is_ascii_hexdigit()) && (b.len() == 32 || b[b.len() - 33] == b' ') {
        end = b.len() - 32;
    }
    let t: String = s[..end]
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|#^[]".contains(c) { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let t = t.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let t: String = t.chars().take(70).collect();
    let t = t.trim().to_string();
    if t.is_empty() { "Untitled".into() } else { t }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------------------------------------------------------- reading a zip

fn u16le(d: &[u8], i: usize) -> usize {
    u16::from_le_bytes([d[i], d[i + 1]]) as usize
}
fn u32le(d: &[u8], i: usize) -> usize {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u32,
}
impl Bits<'_> {
    fn need(&mut self, n: u32) -> Result<u32, String> {
        while self.cnt < n {
            let Some(&b) = self.d.get(self.pos) else { return Err("The zip is damaged (it ends too early).".into()) };
            self.pos += 1;
            self.buf |= (b as u32) << self.cnt;
            self.cnt += 8;
        }
        let v = if n == 0 { 0 } else { self.buf & ((1u32 << n) - 1) };
        self.buf = if n >= 32 { 0 } else { self.buf >> n };
        self.cnt -= n;
        Ok(v)
    }
}

struct Huff {
    count: [u16; 16],
    symbol: Vec<u16>,
}
impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        let mut offs = [0u16; 16];
        for i in 1..15 {
            offs[i + 1] = offs[i] + count[i];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, symbol }
    }
    fn decode(&self, b: &mut Bits) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.need(1)? as i32;
            let count = self.count[len] as i32;
            if code - count < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("The zip is damaged.".into())
    }
}

const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Raw deflate (RFC 1951), with a limit on the size of the answer.
pub fn inflate(data: &[u8], max_out: usize) -> Result<Vec<u8>, String> {
    let mut b = Bits { d: data, pos: 0, buf: 0, cnt: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.need(1)?;
        match b.need(2)? {
            0 => {
                b.buf = 0;
                b.cnt = 0;
                if b.pos + 4 > data.len() {
                    return Err("The zip is damaged.".into());
                }
                let len = u16le(data, b.pos);
                let nlen = u16le(data, b.pos + 2);
                if len != (!nlen & 0xFFFF) {
                    return Err("The zip is damaged.".into());
                }
                b.pos += 4;
                if b.pos + len > data.len() || out.len() + len > max_out {
                    return Err("The zip is damaged or too large.".into());
                }
                out.extend_from_slice(&data[b.pos..b.pos + len]);
                b.pos += len;
            }
            t @ (1 | 2) => {
                let (lit, dist) = if t == 1 {
                    let mut l = [0u8; 288];
                    for (i, v) in l.iter_mut().enumerate() {
                        *v = if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 };
                    }
                    (Huff::new(&l), Huff::new(&[5u8; 30]))
                } else {
                    let nlen = b.need(5)? as usize + 257;
                    let ndist = b.need(5)? as usize + 1;
                    let ncode = b.need(4)? as usize + 4;
                    if nlen > 286 || ndist > 30 {
                        return Err("The zip is damaged.".into());
                    }
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &o in ORDER.iter().take(ncode) {
                        cl[o] = b.need(3)? as u8;
                    }
                    let clh = Huff::new(&cl);
                    let mut lengths = vec![0u8; nlen + ndist];
                    let mut i = 0;
                    while i < nlen + ndist {
                        let sym = clh.decode(&mut b)?;
                        if sym < 16 {
                            lengths[i] = sym as u8;
                            i += 1;
                        } else {
                            let (prev, rep) = match sym {
                                16 => {
                                    if i == 0 {
                                        return Err("The zip is damaged.".into());
                                    }
                                    (lengths[i - 1], 3 + b.need(2)? as usize)
                                }
                                17 => (0, 3 + b.need(3)? as usize),
                                _ => (0, 11 + b.need(7)? as usize),
                            };
                            if i + rep > nlen + ndist {
                                return Err("The zip is damaged.".into());
                            }
                            for _ in 0..rep {
                                lengths[i] = prev;
                                i += 1;
                            }
                        }
                    }
                    (Huff::new(&lengths[..nlen]), Huff::new(&lengths[nlen..]))
                };
                loop {
                    let sym = lit.decode(&mut b)? as usize;
                    if sym < 256 {
                        if out.len() >= max_out {
                            return Err("The zip is damaged or too large.".into());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let s = sym - 257;
                        if s >= 29 {
                            return Err("The zip is damaged.".into());
                        }
                        let len = LBASE[s] as usize + b.need(LEXT[s] as u32)? as usize;
                        let ds = dist.decode(&mut b)? as usize;
                        if ds >= 30 {
                            return Err("The zip is damaged.".into());
                        }
                        let d = DBASE[ds] as usize + b.need(DEXT[ds] as u32)? as usize;
                        if d > out.len() || out.len() + len > max_out {
                            return Err("The zip is damaged or too large.".into());
                        }
                        for _ in 0..len {
                            let v = out[out.len() - d];
                            out.push(v);
                        }
                    }
                }
            }
            _ => return Err("The zip is damaged.".into()),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

/// The files in a zip as (name, bytes). Folders are left out. Stops with a plain reason when the zip is too big or not readable.
pub fn read_zip(data: &[u8], budget: &mut usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let from = data.len().saturating_sub(66_000);
    let eocd = (from..data.len().saturating_sub(21)).rev().find(|&i| data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or("That file is not a zip.")?;
    let total = u16le(data, eocd + 10);
    let cd_size = u32le(data, eocd + 12);
    let cd_off = u32le(data, eocd + 16);
    if total == 0xFFFF || cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
        return Err("This zip is too big for the simple format (it needs Zip64). In Notion, export again and pick \"Include subpages\" in smaller parts, or export one section at a time.".into());
    }
    if total > MAX_ENTRIES {
        return Err("This zip has too many files. Export one section at a time.".into());
    }
    let mut out = Vec::new();
    let mut p = cd_off;
    for _ in 0..total {
        if p + 46 > data.len() || data[p..p + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err("The zip is damaged.".into());
        }
        let flags = u16le(data, p + 8);
        let method = u16le(data, p + 10);
        let csize = u32le(data, p + 20);
        let usize_ = u32le(data, p + 24);
        let nlen = u16le(data, p + 28);
        let elen = u16le(data, p + 30);
        let clen = u16le(data, p + 32);
        let loff = u32le(data, p + 42);
        if p + 46 + nlen > data.len() {
            return Err("The zip is damaged.".into());
        }
        let name = String::from_utf8_lossy(&data[p + 46..p + 46 + nlen]).to_string();
        p += 46 + nlen + elen + clen;
        if name.ends_with('/') || name.contains("__MACOSX/") {
            continue;
        }
        if flags & 1 != 0 {
            return Err("This zip has a password. Export it again without one.".into());
        }
        if usize_ > *budget {
            return Err("This export is too large to import in one go. Export one section at a time.".into());
        }
        if loff + 30 > data.len() || data[loff..loff + 4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err("The zip is damaged.".into());
        }
        let start = loff + 30 + u16le(data, loff + 26) + u16le(data, loff + 28);
        if start + csize > data.len() {
            return Err("The zip is damaged.".into());
        }
        let raw = &data[start..start + csize];
        // Pictures and other big files are not read at all: only their names matter (they are counted and skipped).
        let wanted = name.to_lowercase().ends_with(".md") || name.to_lowercase().ends_with(".zip");
        if !wanted {
            out.push((name, Vec::new()));
            continue;
        }
        let bytes = match method {
            // Stored: the real size must match the declared size and fit what is left, or many entries pointing at the same bytes could fill memory.
            0 => {
                if csize != usize_ || csize > *budget {
                    return Err("This export is too large to import in one go. Export one section at a time.".into());
                }
                raw.to_vec()
            }
            // Deflated: the output can never pass the declared size or what is left of the budget.
            8 => inflate(raw, usize_.min(*budget).max(1))?,
            _ => return Err("This zip uses a packing method that cannot be read here.".into()),
        };
        *budget = budget.saturating_sub(bytes.len());
        out.push((name, bytes));
    }
    Ok(out)
}

// ---------------------------------------------------------------- converting pages

/// Everything the converter needs to know about the pages being imported.
struct Plan {
    /// Source path (with Notion's ids, forward slashes) to its destination note path.
    dest: HashMap<String, String>,
}

/// Resolves `a/b/../c` against a base folder; returns None if it leaves the export.
fn join_rel(base: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = if base.is_empty() { Vec::new() } else { base.split('/').collect() };
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            x => parts.push(x),
        }
    }
    Some(parts.join("/"))
}

/// Notion page Markdown to a note body: images are replaced by a plain line, links between pages become [[wikilinks]].
/// Returns (text, images skipped). `src` is the page's own path in the export.
fn convert(md: &str, src: &str, plan: &Plan) -> (String, usize) {
    let dir = src.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut out = String::with_capacity(md.len());
    let mut images = 0usize;
    let chars: Vec<char> = md.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let image = chars[i] == '!' && chars.get(i + 1) == Some(&'[');
        if chars[i] == '[' || image {
            let open = if image { i + 1 } else { i };
            // [label](target)
            if let Some(close) = (open + 1..chars.len().min(open + 400)).find(|&j| chars[j] == ']' || chars[j] == '\n')
                && chars[close] == ']'
                && chars.get(close + 1) == Some(&'(')
                && let Some(end) = (close + 2..chars.len().min(close + 1200)).find(|&j| chars[j] == ')' || chars[j] == '\n')
                && chars[end] == ')'
            {
                let label: String = chars[open + 1..close].iter().collect();
                let target: String = chars[close + 2..end].iter().collect();
                let decoded = percent_decode(target.trim());
                let lower = decoded.to_lowercase();
                if image {
                    images += 1;
                    out.push_str("*(An image was here. Images are not imported.)*");
                } else if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
                    out.extend(chars[i..=end].iter());
                } else if lower.ends_with(".md") {
                    match join_rel(dir, &decoded).and_then(|p| plan.dest.get(&p)) {
                        Some(d) => {
                            let l = label.trim();
                            let name = d.trim_end_matches(".md");
                            let stem = name.rsplit('/').next().unwrap_or("");
                            if l.is_empty() || l == stem { out.push_str(&format!("[[{name}]]")) } else { out.push_str(&format!("[[{name}|{}]]", l.replace(['|', ']'], " "))) }
                        }
                        None => out.push_str(label.trim()),
                    }
                } else {
                    // A link to a picture, a table or another file that is not imported: the words stay, the link goes.
                    if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".gif") || lower.ends_with(".webp") || lower.ends_with(".svg") {
                        images += 1;
                    }
                    out.push_str(label.trim());
                }
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // A raw <img> tag is also a picture.
    let mut cleaned = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(p) = rest.find("<img") {
        cleaned.push_str(&rest[..p]);
        match rest[p..].find('>') {
            Some(e) => {
                images += 1;
                cleaned.push_str("*(An image was here. Images are not imported.)*");
                rest = &rest[p + e + 1..];
            }
            None => {
                rest = &rest[p..];
                break;
            }
        }
    }
    cleaned.push_str(rest);
    (cleaned, images)
}

/// Splits a long body at blank lines into parts under `PART` bytes.
/// The text of part `k` as it is written: a title if it has none, and the links between the parts.
fn part_text(parts: &[String], k: usize, rel: &str) -> String {
    let np = parts.len();
    let title = rel.rsplit('/').next().unwrap_or("Untitled").trim_end_matches(".md");
    let mut text = parts[k].clone();
    if !text.trim_start().starts_with("# ") && k == 0 {
        text = format!("# {title}\n\n{text}");
    }
    if np > 1 {
        let next = format!("{} (part {})", rel.trim_end_matches(".md"), k + 2);
        if k + 1 < np {
            text.push_str(&format!("\n\nContinues in [[{next}]]."));
        }
        if k > 0 {
            text = format!("Continued from [[{}]].\n\n{text}", rel.trim_end_matches(".md"));
        }
    }
    text
}

fn split_parts(body: &str) -> Vec<String> {
    if body.len() <= PART {
        return vec![body.to_string()];
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    for para in body.split("\n\n") {
        // A single huge paragraph is cut at a character edge.
        let mut para = para;
        while para.len() > PART {
            let mut cut = PART;
            while !para.is_char_boundary(cut) {
                cut -= 1;
            }
            if !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
            parts.push(para[..cut].to_string());
            para = &para[cut..];
        }
        if cur.len() + para.len() + 2 > PART && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push_str("\n\n");
        }
        cur.push_str(para);
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts
}

// ---------------------------------------------------------------- the import

#[derive(Default)]
struct Report {
    pages: usize,
    folders: BTreeMap<String, usize>,
    images: usize,
    /// Pictures named inside pages. The same picture is usually also a file, so the two are not added together.
    image_refs: usize,
    other_files: usize,
    already: usize,
    renamed: usize,
    held_back: Vec<String>,
    no_room: usize,
    unreadable: usize,
}

/// Collects the .md pages of an upload: a .zip (also a zip inside the zip, as Notion makes for big exports) or one .md file.
fn collect(name: &str, data: &[u8], rep: &mut Report) -> Result<Vec<(String, String)>, String> {
    let mut budget = MAX_UNZIPPED;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if name.to_lowercase().ends_with(".md") {
        files.push((name.to_string(), data.to_vec()));
    } else {
        for (n, b) in read_zip(data, &mut budget)? {
            if n.to_lowercase().ends_with(".zip") {
                if b.is_empty() {
                    continue;
                }
                for inner in read_zip(&b, &mut budget)? {
                    files.push(inner);
                }
            } else {
                files.push((n, b));
            }
        }
    }
    let mut pages: Vec<(String, String)> = Vec::new();
    for (n, b) in files {
        let n = n.replace('\\', "/");
        let low = n.to_lowercase();
        if low.ends_with(".md") {
            if b.len() > MAX_PAGE {
                rep.unreadable += 1;
                continue;
            }
            match String::from_utf8(b) {
                Ok(t) => pages.push((n, t)),
                Err(_) => rep.unreadable += 1,
            }
        } else if [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".heic", ".bmp"].iter().any(|e| low.ends_with(e)) {
            rep.images += 1;
        } else {
            rep.other_files += 1;
        }
    }
    // Newer exports wrap everything in one "Export-..." folder: it is not part of the structure.
    let tops: HashSet<&str> = pages.iter().map(|(n, _)| n.split('/').next().unwrap_or("")).collect();
    if tops.len() == 1 && pages.iter().all(|(n, _)| n.contains('/')) && tops.iter().next().is_some_and(|t| t.starts_with("Export-")) {
        for (n, _) in pages.iter_mut() {
            *n = n.split_once('/').map(|(_, r)| r.to_string()).unwrap_or_default();
        }
    }
    Ok(pages)
}

fn dest_for(src: &str) -> String {
    let parts: Vec<&str> = src.split('/').filter(|p| !p.is_empty()).collect();
    let mut out: Vec<String> = vec![ROOT.to_string()];
    for (i, p) in parts.iter().enumerate() {
        let c = clean_name(p);
        if i + 1 == parts.len() { out.push(format!("{c}.md")) } else { out.push(c) }
    }
    let mut s = out.join("/");
    // A path over the vault's limit loses the end of the file name, never a folder.
    while s.len() > notes::MAX_REL - 10 {
        let (dir, file) = s.rsplit_once('/').unwrap_or(("", &s));
        let stem = file.trim_end_matches(".md");
        if stem.chars().count() <= 12 {
            break;
        }
        let shorter: String = stem.chars().take(stem.chars().count() - 8).collect();
        s = format!("{dir}/{}.md", shorter.trim());
    }
    s
}

/// Does the import (or only the first look when `dry`). `bots_use` false marks the notes stale: kept and readable, never recalled.
pub fn run_import(app: &App, name: &str, data: &[u8], dry: bool, bots_use: bool) -> Result<Value, String> {
    let mut rep = Report::default();
    let pages = collect(name, data, &mut rep)?;
    if pages.is_empty() {
        return Err("I found no pages in that file. In Notion, use Settings, then \"Export all workspace content\", and pick Markdown & CSV.".into());
    }
    // Where every page will go. Two pages with the same clean name in one folder get "(2)".
    let mut plan = Plan { dest: HashMap::new() };
    let mut used: HashSet<String> = HashSet::new();
    let mut order: Vec<usize> = (0..pages.len()).collect();
    order.sort_by(|a, b| pages[*a].0.cmp(&pages[*b].0));
    for &ix in &order {
        let mut d = dest_for(&pages[ix].0);
        let mut n = 1;
        while used.contains(&d.to_lowercase()) {
            n += 1;
            d = format!("{} ({n}).md", d.trim_end_matches(".md"));
        }
        used.insert(d.to_lowercase());
        plan.dest.insert(pages[ix].0.clone(), d);
    }
    let root = notes::vault_dir(app);
    let mut count_now = if dry { 0 } else { notes::dir_stats(&root).0 };
    let mut bytes_now = if dry { 0 } else { notes::dir_stats(&root).1 };
    for &ix in &order {
        let (src, md) = &pages[ix];
        let mut rel = plan.dest[src].clone();
        let (body, imgs) = convert(md, src, &plan);
        rep.image_refs += imgs;
        if super::recall::looks_secret(&body) {
            rep.held_back.push(clean_name(src.rsplit('/').next().unwrap_or(src)));
            continue;
        }
        let folder = rel.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        let body = body.trim().to_string();
        // Never overwrite: the same text already there is skipped; a different note at that name keeps its place and this one is renamed.
        let base = rel.trim_end_matches(".md").to_string();
        let mut existing_same = false;
        let mut n = 1;
        let parts = split_parts(&body);
        loop {
            let Ok(p) = notes::real_path(app, &rel) else { break };
            let Ok(old) = std::fs::read_to_string(&p) else { break };
            if notes::split_front(&old).1.trim() == part_text(&parts, 0, &rel).trim() {
                existing_same = true;
                break;
            }
            n += 1;
            if n > 200 {
                break;
            }
            rel = format!("{base} ({n}).md");
        }
        if !existing_same && n > 1 {
            rep.renamed += 1;
        }
        if existing_same {
            rep.already += 1;
            continue;
        }
        rep.pages += 1;
        *rep.folders.entry(folder).or_default() += 1;
        if dry {
            continue;
        }
        if count_now >= notes::MAX_NOTES || bytes_now >= notes::MAX_VAULT_BYTES {
            rep.no_room += 1;
            rep.pages -= 1;
            continue;
        }
        let stamp = notes::iso_now(app);
        for k in 0..parts.len() {
            let this_rel = if k == 0 { rel.clone() } else { format!("{} (part {}).md", rel.trim_end_matches(".md"), k + 1) };
            let mut fm = vec![
                format!("id: {}", &super::recall::hash_of(&this_rel)[..12]),
                "bot: Notion import".to_string(),
                "scope: shared".to_string(),
                "kind: note".to_string(),
                format!("created: {stamp}"),
                format!("updated: {stamp}"),
                "source: notion".to_string(),
            ];
            if !bots_use {
                fm.push("status: stale".into());
                fm.push("bots: off".into());
            }
            let text = part_text(&parts, k, &rel);
            let content = notes::join_note(&fm, &format!("{text}\n"));
            let Ok(path) = notes::real_path(app, &this_rel) else { continue };
            let _g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if path.exists() {
                continue; // never overwrite, even by a race
            }
            if notes::write_atomic(&path, &content).is_err() {
                rep.unreadable += 1;
                continue;
            }
            drop(_g);
            count_now += 1;
            bytes_now += content.len() as u64;
            notes::index_rel(app, &this_rel, &content);
        }
    }
    let mut folders: Vec<(String, usize)> = rep.folders.iter().map(|(k, v)| (k.clone(), *v)).collect();
    folders.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let folder_count = folders.len();
    folders.truncate(40);
    let held: Vec<String> = rep.held_back.iter().take(20).cloned().collect();
    let result = json!({
        "dry": dry,
        "name": name,
        "root": ROOT,
        "pages": rep.pages,
        "folderCount": folder_count,
        "folders": folders.iter().map(|(f, n)| json!({ "folder": f, "pages": n })).collect::<Vec<_>>(),
        "images": rep.images.max(rep.image_refs),
        "otherFiles": rep.other_files,
        "alreadyThere": rep.already,
        "renamed": rep.renamed,
        "heldBack": rep.held_back.len(),
        "heldBackNames": held,
        "noRoom": rep.no_room,
        "unreadable": rep.unreadable,
        "botsUse": bots_use,
    });
    if !dry && rep.pages > 0 {
        app.db.with(|c| c.execute("INSERT INTO notion_imports (at, name, result) VALUES (?, ?, ?)", rusqlite::params![now(), name, result.to_string()]).ok());
        notes::rebuild_home(app);
        app.send(json!({ "type": "notes" }));
    }
    Ok(result)
}

// ---------------------------------------------------------------- routes

async fn import_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap, body: axum::body::Bytes) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if body.is_empty() {
        return Err(bad("That file is empty."));
    }
    let raw = headers.get("x-filename").and_then(|v| v.to_str().ok()).unwrap_or("export.zip");
    let name: String = percent_decode(raw).chars().filter(|c| !c.is_control() && *c != '/' && *c != '\\').take(120).collect();
    let dry = q.get("dry").is_some_and(|v| v == "1");
    let bots_use = q.get("bots").is_some_and(|v| v == "1");
    let r = tokio::task::spawn_blocking(move || run_import(&app, &name, &body, dry, bots_use)).await.map_err(|_| bad("That did not work."))?;
    r.map(Json).map_err(bad)
}

async fn history_route(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let list: Vec<Value> = app.db.with(|c| {
        c.prepare("SELECT id, at, name, result FROM notion_imports ORDER BY id DESC LIMIT 20")
            .and_then(|mut s| {
                s.query_map([], |r| {
                    let res: String = r.get(3)?;
                    Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "result": serde_json::from_str::<Value>(&res).unwrap_or(Value::Null) }))
                })?
                .collect()
            })
            .unwrap_or_default()
    });
    Ok(Json(json!({ "imports": list })))
}

#[cfg(test)]
#[path = "notion_import_tests.rs"]
mod notion_import_tests;
