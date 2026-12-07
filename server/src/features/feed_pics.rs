//! Pictures for the Today feed. For each link on a card the server fetches the page, finds its picture (og:image) and its small
//! icon, shrinks both, and keeps them in `data/feed-pics/`. The browser never loads a picture from another site: it asks the
//! server (`/api/feed/pic/<name>`).
//!
//! The fetch is careful, because the address comes from a Bot that read the web:
//! - only http and https, no user name in the address, no odd ports;
//! - every address the name resolves to must be public (no private, loopback, link-local, shared or documentation ranges);
//!   the connection is pinned to the address that was checked, so the name cannot change between the check and the call;
//! - redirects are followed by hand (at most 3), each one checked the same way;
//! - a time limit and a size limit on the page (600 KB read) and on a picture (3 MB), and the picture must decode as
//!   picture (JPEG, PNG, WebP, GIF or ICO) within a size limit before anything is kept. Nothing fetched is ever served as it came.

use image::{imageops::FilterType, ImageEncoder, ImageReader};
use reqwest::{redirect, Url};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

static DECODE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
const PAGE_MAX: usize = 600 * 1024;
const PIC_MAX: usize = 3 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(8);
const PIC_W: u32 = 480; // a card picture is at most this wide (about 5 times the size it is shown at)
const FAV_PX: u32 = 64;
const KEEP_DAYS: u64 = 14;

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("feed-pics")
}

/// A name we made ourselves: 16 hex digits and an extension. Anything else is refused by the route.
pub fn valid_name(n: &str) -> bool {
    let Some((h, e)) = n.split_once('.') else { return false };
    h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) && (e == "jpg" || e == "png")
}

fn v4_public(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_broadcast()
        || a.is_unspecified()
        || a.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (64..128).contains(&o[1])) // shared address space (carrier NAT, Tailscale)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || o[0] >= 224)
}

fn v6_public(a: Ipv6Addr) -> bool {
    if let Some(v4) = a.to_ipv4_mapped() {
        return v4_public(v4);
    }
    // Public only inside 2000::/3 (global unicast). That leaves out loopback, IPv4-compatible (::1.2.3.4), NAT64
    // (64:ff9b::/96, which reaches any IPv4 address), unique local, link local and multicast in one rule. Inside it,
    // documentation (2001:db8::/32), 6to4 (2002::/16) and Teredo (2001:0::/32) are also left out.
    let s = a.segments();
    (s[0] & 0xe000) == 0x2000 && !(s[0] == 0x2001 && (s[1] == 0x0db8 || s[1] == 0)) && s[0] != 0x2002
}

/// The IPv4 address hidden inside an IPv6 one: IPv4-mapped (::ffff:a.b.c.d), IPv4-compatible (::a.b.c.d),
/// NAT64 (64:ff9b::/96), 6to4 (2002::/16) and Teredo (2001:0::/32, the last 32 bits are inverted).
pub fn v6_embedded_v4(a: Ipv6Addr) -> Option<Ipv4Addr> {
    if let Some(v4) = a.to_ipv4_mapped() {
        return Some(v4);
    }
    let s = a.segments();
    let v4 = |hi: u16, lo: u16| Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
    if s[..6] == [0, 0, 0, 0, 0, 0] && (s[6] != 0 || s[7] > 1) {
        return Some(v4(s[6], s[7]));
    }
    if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return Some(v4(s[6], s[7]));
    }
    if s[0] == 0x2002 {
        return Some(v4(s[1], s[2]));
    }
    if s[0] == 0x2001 && s[1] == 0 {
        return Some(v4(!s[6], !s[7]));
    }
    None
}

pub fn ip_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4_public(a),
        IpAddr::V6(a) => v6_public(a),
    }
}

/// Parse and vet a web address before any request.
pub fn vet_url(raw: &str) -> Option<Url> {
    let u = Url::parse(raw.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    if let Some(p) = u.port() {
        if p != 80 && p != 443 {
            return None;
        }
    }
    let host = u.host_str()?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") || host.ends_with(".internal") || host.ends_with(".localhost") {
        return None;
    }
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if !ip_public(ip) {
            return None;
        }
    }
    Some(u)
}

/// One request, to an address that was checked. Returns the final body (capped) and its content type.
async fn get(url: &Url, max: usize) -> Option<(Vec<u8>, String, Url)> {
    let mut cur = vet_url(url.as_str())?;
    for _ in 0..4 {
        let host = cur.host_str()?.to_string();
        let port = cur.port_or_known_default()?;
        // Resolve ourselves, refuse unless every address is public, and connect to one of those.
        let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port)).await.ok()?.collect();
        if addrs.is_empty() || addrs.iter().any(|a| !ip_public(a.ip())) {
            return None;
        }
        let client = reqwest::Client::builder()
            .no_proxy() // a proxy variable on the server would make the pinned address meaningless
            .redirect(redirect::Policy::none())
            .timeout(TIMEOUT)
            .user_agent("Mozilla/5.0 (compatible; VectoBots feed)")
            .resolve(&host, addrs[0])
            .build()
            .ok()?;
        let mut res = client.get(cur.clone()).send().await.ok()?;
        if res.status().is_redirection() {
            let loc = res.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
            cur = vet_url(cur.join(loc).ok()?.as_str())?;
            continue;
        }
        if !res.status().is_success() {
            return None;
        }
        let ctype = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        if res.content_length().map(|n| n as usize > max * 4).unwrap_or(false) {
            return None;
        }
        let mut body: Vec<u8> = vec![];
        while let Some(chunk) = res.chunk().await.ok()? {
            body.extend_from_slice(&chunk);
            if body.len() >= max {
                body.truncate(max); // a page is read only as far as its head; a picture that is cut will not decode, and is dropped
                break;
            }
        }
        return Some((body, ctype, cur));
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || !low.as_bytes()[at - 1].is_ascii_alphanumeric() && low.as_bytes()[at - 1] != b'-';
        let rest = &tag[at + name.len()..];
        let r = rest.trim_start();
        if before_ok && r.starts_with('=') {
            let v = r[1..].trim_start();
            let (q, body) = match v.chars().next()? {
                c @ ('"' | '\'') => (c, &v[1..]),
                _ => (' ', v),
            };
            let end = body.find(|c: char| if q == ' ' { c.is_whitespace() || c == '>' } else { c == q })?;
            return Some(body[..end].replace("&amp;", "&"));
        }
        from = at + name.len();
    }
    None
}

/// The page's picture and icon addresses, from its head.
pub fn find_links(html: &str, base: &Url) -> (Option<Url>, Vec<Url>) {
    let (mut og, mut tw, mut icon, mut apple) = (None, None, None, None);
    let low = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(p) = low[i..].find('<') {
        let s = i + p;
        let Some(e) = low[s..].find('>') else { break };
        let tag = &html[s..s + e + 1];
        let tl = &low[s..s + e + 1];
        if tl.starts_with("<meta") {
            let key = attr(tag, "property").or_else(|| attr(tag, "name")).unwrap_or_default().to_ascii_lowercase();
            let content = attr(tag, "content");
            match (key.as_str(), content) {
                ("og:image" | "og:image:url" | "og:image:secure_url", Some(c)) if og.is_none() => og = Some(c),
                ("twitter:image" | "twitter:image:src", Some(c)) if tw.is_none() => tw = Some(c),
                _ => {}
            }
        } else if tl.starts_with("<link") {
            let rel = attr(tag, "rel").unwrap_or_default().to_ascii_lowercase();
            let href = attr(tag, "href");
            if let Some(h) = href {
                if rel.contains("apple-touch-icon") && apple.is_none() {
                    apple = Some(h);
                } else if (rel == "icon" || rel == "shortcut icon") && icon.is_none() && !h.ends_with(".svg") {
                    icon = Some(h);
                }
            }
        }
        i = s + e + 1;
        if i > 400_000 {
            break;
        }
    }
    let join = |s: Option<String>| s.and_then(|s| base.join(&s).ok()).filter(|u| vet_url(u.as_str()).is_some());
    let pic = join(og).or_else(|| join(tw));
    // Icons to try in order: the page's icon, its touch icon, then the plain favicon.ico.
    let favs: Vec<Url> = [join(icon), join(apple), base.join("/favicon.ico").ok()].into_iter().flatten().collect();
    (pic, favs)
}

fn short_hash(s: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(s.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Decode (bounded), shrink and re-encode. `width` is the widest result; `square` makes an icon.
fn shrink(bytes: &[u8], width: u32, icon: bool) -> Option<(Vec<u8>, &'static str)> {
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(48 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let (w, h) = (img.width(), img.height());
    if w < 16 || h < 16 {
        return None;
    }
    if icon {
        let out = img.resize(FAV_PX, FAV_PX, FilterType::Triangle).to_rgba8();
        let mut buf = vec![];
        image::codecs::png::PngEncoder::new(&mut buf).write_image(out.as_raw(), out.width(), out.height(), image::ExtendedColorType::Rgba8).ok()?;
        return Some((buf, "png"));
    }
    let img = if w > width { img.resize(width, u32::MAX, FilterType::Triangle) } else { img };
    // JPEG has no transparency: put the picture on white.
    let rgba = img.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as u32;
        let m = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([m(p[0]), m(p[1]), m(p[2])]));
    }
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80).write_image(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8).ok()?;
    Some((buf, "jpg"))
}

async fn keep(data_dir: &Path, from: &Url, icon: bool) -> Option<String> {
    let name_for = |ext: &str| format!("{}.{ext}", short_hash(&format!("{}:{}", if icon { "i" } else { "p" }, from)));
    for ext in ["jpg", "png"] {
        let n = name_for(ext);
        if tokio::fs::metadata(dir(data_dir).join(&n)).await.is_ok() {
            return Some(n);
        }
    }
    let (bytes, ctype, _) = get(from, PIC_MAX).await?;
    if !(ctype.is_empty() || ctype.starts_with("image/") || ctype.contains("octet-stream")) || ctype.contains("svg") {
        return None;
    }
    // One decode at a time on the whole server.
    let _one = DECODE.acquire().await.ok()?;
    let (out, ext) = tokio::task::spawn_blocking(move || shrink(&bytes, PIC_W, icon)).await.ok()??;
    let n = name_for(ext);
    tokio::fs::create_dir_all(dir(data_dir)).await.ok()?;
    tokio::fs::write(dir(data_dir).join(&n), out).await.ok()?;
    Some(n)
}

/// For one link: the picture's and the icon's file names, if found. Never errors; no picture is a normal answer.
pub async fn for_link(data_dir: &Path, link: &str) -> (Option<String>, Option<String>) {
    let Some(url) = vet_url(link) else { return (None, None) };
    let Some((html, ctype, base)) = get(&url, PAGE_MAX).await else { return (None, None) };
    // A link straight to a picture is its own picture.
    if ctype.starts_with("image/") && !ctype.contains("svg") {
        let img = keep(data_dir, &base, false).await;
        return (img, None);
    }
    let html = String::from_utf8_lossy(&html).into_owned();
    let (pic, fav) = find_links(&html, &base);
    let img = match pic {
        Some(u) => keep(data_dir, &u, false).await,
        None => None,
    };
    let mut icon = None;
    for u in fav.iter().take(3) {
        icon = keep(data_dir, u, true).await;
        if icon.is_some() {
            break;
        }
    }
    (img, icon)
}

/// Old pictures go (a card lasts about a day; two weeks is plenty).
pub async fn sweep(data_dir: &Path) {
    let Ok(mut rd) = tokio::fs::read_dir(dir(data_dir)).await else { return };
    while let Ok(Some(e)) = rd.next_entry().await {
        let old = e.metadata().await.ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).map(|d| d > Duration::from_secs(KEEP_DAYS * 86_400)).unwrap_or(false);
        if old {
            let _ = tokio::fs::remove_file(e.path()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_odd_addresses_are_refused() {
        for bad in ["http://localhost/x", "http://127.0.0.1/", "http://10.0.0.5/", "http://192.168.1.1/", "http://169.254.169.254/latest", "http://100.64.1.1/", "http://[::1]/", "http://[fd00::1]/", "http://[::ffff:10.0.0.1]/", "http://[::127.0.0.1]/", "http://[::10.0.0.1]/", "http://[64:ff9b::7f00:1]/", "http://[2001:db8::1]/", "http://[2002:7f00:1::1]/", "http://[2001:0:4136:e378::1]/", "http://[fe80::1]/", "http://[ff02::1]/", "ftp://example.com/", "https://user:pw@example.com/", "https://example.com:8080/", "http://printer.local/", "file:///etc/passwd", "http://0.0.0.0/"] {
            assert!(vet_url(bad).is_none(), "{bad} should be refused");
        }
        for ok in ["https://example.com/a", "http://93.184.216.34/", "https://news.example.org:443/x", "http://[2606:4700:4700::1111]/"] {
            assert!(vet_url(ok).is_some(), "{ok} should pass");
        }
    }

    #[test]
    fn a_page_head_gives_its_picture_and_icon() {
        let base = Url::parse("https://site.example/blog/post").unwrap();
        let html = r#"<html><head><meta property="og:image" content="/img/hero.jpg?a=1&amp;b=2"><link rel="shortcut icon" href="/fav.png"></head>"#;
        let (pic, fav) = find_links(html, &base);
        assert_eq!(pic.unwrap().as_str(), "https://site.example/img/hero.jpg?a=1&b=2");
        assert_eq!(fav[0].as_str(), "https://site.example/fav.png");
        let (p, f) = find_links("<head></head>", &base);
        assert!(p.is_none());
        assert_eq!(f[0].as_str(), "https://site.example/favicon.ico");
        // A picture or icon on a private address is dropped even if the page names it.
        let (p, _) = find_links(r#"<meta name="twitter:image" content="http://10.0.0.1/a.png">"#, &base);
        assert!(p.is_none());
    }

    #[test]
    fn names_are_ours_only() {
        assert!(valid_name("0123456789abcdef.jpg"));
        assert!(valid_name("0123456789abcdef.png"));
        for bad in ["../etc/passwd", "0123456789abcdef.svg", "0123456789ABCDEF.jpg", "abc.jpg", "0123456789abcdef.jpg/x", ".jpg"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn shrinking_keeps_proportions_and_rejects_junk() {
        let img = image::RgbImage::from_pixel(1200, 630, image::Rgb([10, 120, 200]));
        let mut png = vec![];
        image::codecs::png::PngEncoder::new(&mut png).write_image(img.as_raw(), 1200, 630, image::ExtendedColorType::Rgb8).unwrap();
        let (out, ext) = shrink(&png, 480, false).unwrap();
        assert_eq!(ext, "jpg");
        let d = image::load_from_memory(&out).unwrap();
        assert_eq!((d.width(), d.height()), (480, 252));
        let (icon, ext) = shrink(&png, 480, true).unwrap();
        assert_eq!(ext, "png");
        assert!(image::load_from_memory(&icon).unwrap().width() <= 64);
        assert!(shrink(b"<html>not a picture</html>", 480, false).is_none());
        assert!(shrink(&png[..100], 480, false).is_none());
    }

    /// Needs the internet: `cargo test live_fetch -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_fetch() {
        let d = std::env::temp_dir().join(format!("feedpics-{}", std::process::id()));
        for u in ["https://openai.com", "https://huggingface.co/blog", "https://www.nasa.gov", "https://127.0.0.1/", "https://169.254.169.254/"] {
            let (i, f) = for_link(&d, u).await;
            println!("{u} -> img {i:?} icon {f:?}");
            if u.contains("127.") || u.contains("169.") {
                assert!(i.is_none() && f.is_none());
            }
        }
        let n = std::fs::read_dir(dir(&d)).map(|r| r.count()).unwrap_or(0);
        println!("files kept: {n} in {}", dir(&d).display());
        assert!(n >= 2);
    }
}
