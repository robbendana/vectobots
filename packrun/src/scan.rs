//! Small text helpers the checker uses to look inside a pack's command text.
//! These are guard rails for pack authors. The real limit is that packs are fixed text that
//! ships inside the root-owned binary and is reviewed by people.

/// Collapse all runs of whitespace into single spaces.
pub fn norm_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The non-empty, non-comment lines of a command text, whitespace normalised.
pub fn lines(text: &str) -> Vec<String> {
    text.lines().map(norm_ws).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}

fn is_sep(c: char) -> bool {
    c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '{' | '}' | '`' | '"' | '\'' | '<' | '>' | '=')
}

/// True when `needle` (words separated by single spaces) appears in `hay` as whole words.
pub fn has_cmd(hay: &str, needle: &str) -> bool {
    let hay = norm_ws(hay);
    let mut from = 0;
    while let Some(i) = hay[from..].find(needle) {
        let s = from + i;
        let e = s + needle.len();
        let before_ok = s == 0 || hay[..s].chars().next_back().is_some_and(is_sep);
        let after_ok = e == hay.len() || hay[e..].chars().next().is_some_and(is_sep);
        if before_ok && after_ok {
            return true;
        }
        from = s + needle.len().max(1);
        if from >= hay.len() {
            break;
        }
    }
    false
}

/// Every absolute path (starts with `/`) named in the text. A path starts after whitespace,
/// a quote, `=`, `(`, `<`, `>`, `;`, `|`, `&` or `:` and runs to the next separator.
pub fn abs_paths(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i] == '/'
            && (i == 0 || chars[i - 1].is_whitespace() || "\"'=(<>;|&:".contains(chars[i - 1]));
        if starts {
            let mut j = i;
            while j < chars.len() && !(chars[j].is_whitespace() || "\"';|&)<>`".contains(chars[j])) {
                j += 1;
            }
            let p: String = chars[i..j].iter().collect();
            out.push(p);
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Lexically clean a path: drops `//` and `.`; returns None if it has a `..`.
pub fn clean_path(p: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => return None,
            c => parts.push(c),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// True when `path` is `base` or inside it (both already clean).
pub fn is_under(path: &str, base: &str) -> bool {
    path == base || path.strip_prefix(base).is_some_and(|r| base == "/" || r.starts_with('/'))
}

/// Text of single-quoted segments (awk and sed programs live there), and the text without them.
pub fn split_single_quotes(line: &str) -> (String, Vec<String>) {
    let mut outside = String::new();
    let mut quoted = Vec::new();
    let mut cur: Option<String> = None;
    for c in line.chars() {
        match (&mut cur, c) {
            (None, '\'') => cur = Some(String::new()),
            (Some(_), '\'') => quoted.push(cur.take().unwrap_or_default()),
            (Some(s), c) => s.push(c),
            (None, c) => outside.push(c),
        }
    }
    if let Some(s) = cur {
        quoted.push(s);
    }
    (outside, quoted)
}

/// Targets of output redirections (`>` and `>>`) outside single quotes. `2>&1` and `>&2`
/// give "&1" style targets.
pub fn redirect_targets(line: &str) -> Vec<String> {
    let (outside, _) = split_single_quotes(line);
    let c: Vec<char> = outside.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '>' {
            let mut j = i + 1;
            if j < c.len() && c[j] == '>' {
                j += 1;
            }
            while j < c.len() && c[j] == ' ' {
                j += 1;
            }
            let mut k = j;
            while k < c.len() && !(c[k].is_whitespace() || ";|)".contains(c[k])) {
                k += 1;
            }
            out.push(c[j..k].iter().collect::<String>());
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_paths() {
        let p = abs_paths("find /tmp -path \"/var/log/x/*\" > /dev/null; cp a /etc/b");
        assert_eq!(p, vec!["/tmp", "/var/log/x/*", "/dev/null", "/etc/b"]);
        assert!(abs_paths("echo a/b c").is_empty());
    }

    #[test]
    fn whole_words() {
        assert!(has_cmd("x && ufw  allow 22", "ufw allow"));
        assert!(!has_cmd("echo xufw allow", "ufw allow"));
        assert!(has_cmd("rm -rf /", "rm -rf /"));
    }

    #[test]
    fn redirects_ignore_quoted_awk() {
        assert!(redirect_targets("awk '$1 > 5' f").is_empty());
        assert_eq!(redirect_targets("echo x > /etc/a 2>&1"), vec!["/etc/a", "&1"]);
    }

    #[test]
    fn clean_and_under() {
        assert_eq!(clean_path("/a//b/./c").as_deref(), Some("/a/b/c"));
        assert_eq!(clean_path("/a/../b"), None);
        assert!(is_under("/tmp/x", "/tmp"));
        assert!(!is_under("/tmpx", "/tmp"));
    }
}
