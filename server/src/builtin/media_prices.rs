//! The price table of the voice, music and media services. ONE FILE, so it is easy to update.
//!
//! Every number is what the service's own public pricing page said on `WRITTEN`. Prices change: when one
//! does, change it here and move `WRITTEN`. A number marked `UNVERIFIED` could not be confirmed from the
//! service's own page (see the notes on each line); the card still shows it, and the user
//! always sees the price BEFORE anything is made. If a price is not in this table at all the card says so
//! and still asks.
//!
//! A price marked `UNVERIFIED` is shown as "about $X (unconfirmed price ...)" and `Quote::estimate` is true.
//!
//! Money is dollars (USD) as `f64`; the daily counter keeps whole millionths of a dollar.

/// The day this table was written (from the services' public pricing pages).
pub const WRITTEN: &str = "2026-11-22";

pub struct Quote {
    /// Dollars, when known. None = not in the table.
    pub usd: Option<f64>,
    /// The plain-words line shown on the approval card.
    pub words: String,
    /// True for a price marked UNVERIFIED in this file: the card then says "about" and "unconfirmed".
    #[allow(dead_code)]
    pub estimate: bool,
    /// The price as the approval card's title says it, after "Price: ": "$0.07 for 887 characters", or
    /// "about $1.16 for 5 seconds of video (not confirmed)".
    pub short: String,
    /// Which price list it came from and its date, for the card's details: "ElevenLabs price list, Nov 22, 2026".
    pub list: String,
}

/// "Nov 22, 2026" from "2026-11-22" (never the numbers-only form on screen).
pub fn date_words(iso: &str) -> String {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").map(|d| d.format("%b %-d, %Y").to_string()).unwrap_or_else(|_| iso.to_string())
}

/// 1000 -> "1,000".
pub fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Services whose prices in this table are estimates (see the UNVERIFIED notes below). The day's total says "about" when any of them spent today.
pub fn is_estimated_service(id: &str) -> bool {
    matches!(id, "higgsfield" | "seedance")
}

/// Services not yet tried against the real service (their prices and answers come from the service's documents only).
pub fn is_tried(id: &str) -> bool {
    !matches!(id, "lyria" | "higgsfield" | "seedance")
}

/// "$0.30", "$0.04", "less than $0.01".
pub fn usd_words(usd: f64) -> String {
    if usd < 0.005 {
        "less than $0.01".into()
    } else {
        format!("${usd:.2}")
    }
}

pub fn service_name(id: &str) -> &'static str {
    match id {
        "elevenlabs" => "ElevenLabs",
        "fishaudio" => "Fish Audio",
        "higgsfield" => "Higgsfield",
        "seedance" => "Seedance",
        "lyria" => "Lyria",
        _ => "this service",
    }
}

fn unknown(service: &str, what: &str) -> Quote {
    Quote {
        usd: None,
        estimate: false,
        words: format!("price not known by VectoBots, check your {} account{what}", service_name(service)),
        short: format!("not known by VectoBots (check your {} account)", service_name(service)),
        list: String::new(),
    }
}

fn known(service: &str, usd: f64, what: &str) -> Quote {
    let list = format!("{} price list, {}", service_name(service), date_words(WRITTEN));
    Quote { usd: Some(usd), estimate: false, words: format!("{} ({what}), from the {} price list of {}", usd_words(usd), service_name(service), date_words(WRITTEN)), short: format!("{} for {what}", usd_words(usd)), list }
}

/// A price marked UNVERIFIED above: said as an estimate, in plain words, so an OK on it is not taken for an exact amount.
fn estimated(service: &str, usd: f64, what: &str) -> Quote {
    Quote {
        usd: Some(usd),
        estimate: true,
        words: format!("about {} (unconfirmed price; {what}), from the {} price list of {}, which may not match what is charged", usd_words(usd), service_name(service), date_words(WRITTEN)),
        short: format!("about {} for {what} (not confirmed)", usd_words(usd)),
        list: format!("{} price list, {}", service_name(service), date_words(WRITTEN)),
    }
}

/// ElevenLabs text to speech, per 1,000 characters of the text sent.
/// Source: elevenlabs.io/pricing/api (2026-11-22): $0.08 per 1,000 characters for Multilingual v2 and v3,
/// $0.04 for Flash / Turbo. Verified from the page text.
pub fn elevenlabs_per_1000_chars(model: &str) -> Option<f64> {
    match model {
        "eleven_multilingual_v2" | "eleven_v3" => Some(0.08),
        "eleven_flash_v2_5" | "eleven_flash_v2" | "eleven_turbo_v2_5" => Some(0.04),
        _ => None,
    }
}

/// Fish Audio text to speech, per million UTF-8 BYTES of the text (not characters).
/// Source: docs.fish.audio pricing page (2026-11-22): s2-pro and s2.1-pro $15.00 per million bytes,
/// s2.1-pro-free $0 (fair use, until 2026-11-30), drama-3 $50.00 (launch price $10.00 until 2026-11-30).
/// Verified from the page text.
pub fn fish_per_million_bytes(model: &str) -> Option<f64> {
    match model {
        "s2-pro" | "s2.1-pro" => Some(15.0),
        "s2.1-pro-free" => Some(0.0),
        "drama-3" => Some(50.0),
        _ => None,
    }
}

/// Lyria on the Gemini API, per song (not per second).
/// Source: Gemini API pricing page (2026-11-22): Lyria 3 Clip (30 seconds) $0.04, Lyria 3.5 (full song) $0.08.
/// Verified from the page text.
pub fn lyria_per_song(model: &str) -> Option<f64> {
    match model {
        "lyria-3-clip-preview" => Some(0.04),
        "lyria-3.5" | "lyria-3-pro-preview" => Some(0.08),
        _ => None,
    }
}

/// Seedance 2.5 on BytePlus ModelArk, per second of video, by resolution.
/// Source: docs.byteplus.com/en/docs/modelark/model-pricing (2026-11-22) lists $0.103, $0.231, $0.569 and
/// $0.914 per second for a 5 second video in four size columns whose headings were lost when the page was
/// read. UNVERIFIED: the mapping 480p, 720p, 1080p, 2K to those four columns is a guess in the order the
/// page lists them. Check it on the page before trusting the card.
pub fn seedance_per_second(resolution: &str) -> Option<f64> {
    match resolution {
        "480p" => Some(0.103),
        "720p" => Some(0.231),
        "1080p" => Some(0.569),
        _ => None,
    }
}

/// Higgsfield video, per second, by model path.
/// Source: open.higgsfield.ai/pricing and higgsfield.ai/higgsfield-api (2026-11-22): Seedance 2.5 text to
/// video $0.118 per second (list price; the resolution it applies to is UNVERIFIED), Seedance 2.0 $0.080.
pub fn higgsfield_video_per_second(model: &str) -> Option<f64> {
    match model {
        "bytedance/seedance-2.5/text-to-video" => Some(0.118),
        "bytedance/seedance-2.0/text-to-video" => Some(0.080),
        _ => None,
    }
}

/// Higgsfield image, per image, by model path.
/// UNVERIFIED: the page lists "Soul 2" at $0.0032 per image and "Soul Standard" at $0.0938 per image and
/// does not say which one the endpoint `higgsfield-ai/soul/v2/standard` is. The higher number is used so
/// the card never shows less than it may cost.
pub fn higgsfield_image_each(model: &str) -> Option<f64> {
    match model {
        "higgsfield-ai/soul/v2/standard" => Some(0.0938),
        _ => None,
    }
}

// ---- The quotes shown on the approval card ----

pub fn speak_quote(service: &str, model: &str, text: &str) -> Quote {
    let chars = text.chars().count();
    let bytes = text.len();
    match service {
        "elevenlabs" => match elevenlabs_per_1000_chars(model) {
            Some(p) => known(service, p * chars as f64 / 1000.0, &format!("{} characters", commas(chars))),
            None => unknown(service, ""),
        },
        "fishaudio" => match fish_per_million_bytes(model) {
            Some(p) => known(service, p * bytes as f64 / 1_000_000.0, &format!("{} characters", commas(chars))),
            None => unknown(service, ""),
        },
        _ => unknown(service, ""),
    }
}

pub fn music_quote(model: &str) -> Quote {
    match lyria_per_song(model) {
        Some(p) => known("lyria", p, "one song"),
        None => unknown("lyria", ""),
    }
}

pub fn image_quote(service: &str, model: &str) -> Quote {
    match (service, higgsfield_image_each(model)) {
        ("higgsfield", Some(p)) => estimated(service, p, "one image"),
        _ => unknown(service, ""),
    }
}

pub fn video_quote(service: &str, model: &str, seconds: u32, resolution: &str) -> Quote {
    let per = match service {
        "seedance" => seedance_per_second(resolution),
        "higgsfield" => higgsfield_video_per_second(model),
        _ => None,
    };
    match per {
        Some(p) => estimated(service, p * seconds as f64, &format!("{seconds} seconds of video")),
        None => unknown(service, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sane() {
        // Dated, and every per-unit price is positive (free models are the one zero).
        assert_eq!(WRITTEN.len(), 10);
        for m in ["eleven_multilingual_v2", "eleven_v3", "eleven_flash_v2_5", "eleven_flash_v2", "eleven_turbo_v2_5"] {
            let p = elevenlabs_per_1000_chars(m).unwrap();
            assert!(p > 0.0 && p < 1.0, "{m}");
        }
        assert!(elevenlabs_per_1000_chars("nope").is_none());
        assert_eq!(fish_per_million_bytes("s2-pro"), Some(15.0));
        assert_eq!(fish_per_million_bytes("s2.1-pro-free"), Some(0.0));
        assert!(lyria_per_song("lyria-3-clip-preview").unwrap() < lyria_per_song("lyria-3.5").unwrap());
        // Bigger videos cost more.
        assert!(seedance_per_second("480p").unwrap() < seedance_per_second("720p").unwrap());
        assert!(seedance_per_second("720p").unwrap() < seedance_per_second("1080p").unwrap());
        assert!(seedance_per_second("8k").is_none());
        assert!(higgsfield_video_per_second("bytedance/seedance-2.5/text-to-video").is_some());
        assert!(higgsfield_image_each("higgsfield-ai/soul/v2/standard").is_some());
    }

    #[test]
    fn quotes_say_about_and_the_date_and_unknown_says_so() {
        let q = speak_quote("elevenlabs", "eleven_multilingual_v2", &"a".repeat(1000));
        assert_eq!(q.usd, Some(0.08));
        assert!(q.words.starts_with("$0.08 (1,000 characters)"), "{}", q.words);
        assert!(q.words.contains("Nov 22, 2026") && !q.words.contains(WRITTEN) && q.words.contains("ElevenLabs"));
        assert_eq!(q.short, "$0.08 for 1,000 characters");
        assert_eq!(q.list, "ElevenLabs price list, Nov 22, 2026");
        assert_eq!(speak_quote("elevenlabs", "eleven_multilingual_v2", &"a".repeat(887)).short, "$0.07 for 887 characters");
        assert_eq!(commas(1_234_567), "1,234,567");
        assert_eq!(commas(12), "12");
        assert_eq!(date_words("2026-11-22"), "Nov 22, 2026");
        assert_eq!(date_words("2026-03-05"), "Mar 5, 2026");
        // Fish bills bytes: a Spanish accent is two bytes, so the price follows the bytes.
        let q = speak_quote("fishaudio", "s2-pro", &"é".repeat(1000));
        assert!((q.usd.unwrap() - 0.03).abs() < 1e-9);
        let q = speak_quote("elevenlabs", "some_new_model", "hi");
        assert_eq!(q.usd, None);
        assert_eq!(q.words, "price not known by VectoBots, check your ElevenLabs account");
        assert_eq!(video_quote("higgsfield", "bytedance/seedance-2.5/text-to-video", 10, "720p").short, "about $1.18 for 10 seconds of video (not confirmed)");
        assert!(is_estimated_service("seedance") && !is_estimated_service("elevenlabs"));
        assert!(!is_tried("lyria") && !is_tried("higgsfield") && !is_tried("seedance") && is_tried("elevenlabs") && is_tried("fishaudio"));
        assert_eq!(video_quote("seedance", "x", 5, "720p").usd.map(|u| (u * 1000.0).round()), Some(1155.0));
        assert!(video_quote("higgsfield", "other/model", 5, "720p").usd.is_none());
        // The three UNVERIFIED prices say so in plain words; confirmed ones stay exact.
        for q in [video_quote("seedance", "x", 5, "720p"), video_quote("higgsfield", "bytedance/seedance-2.5/text-to-video", 5, "720p"), image_quote("higgsfield", "higgsfield-ai/soul/v2/standard")] {
            assert!(q.estimate && q.words.starts_with("about $") && q.words.contains("unconfirmed price"), "{}", q.words);
        }
        assert!(!speak_quote("elevenlabs", "eleven_v3", "hi").estimate && !music_quote("lyria-3.5").estimate);
        assert_eq!(usd_words(0.001), "less than $0.01");
        assert_eq!(usd_words(0.3), "$0.30");
    }
}
