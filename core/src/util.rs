use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::fmt::Write;
use unicode_normalization::UnicodeNormalization;

thread_local!(static NOW: Cell<i64> = const { Cell::new(0) });
/// The clock is set once per request, so everything on a page agrees on what time it is.
pub fn set_now(ms: i64) { NOW.set(ms) }
pub fn now() -> i64 { NOW.get() }
pub const DAY: i64 = 86_400_000;
pub fn today() -> i64 { now().div_euclid(DAY) }

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("no randomness");
    b
}

pub fn random_id(len: usize) -> String {
    const ABC: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut out = String::with_capacity(len);
    while out.len() < len {
        for b in random_bytes::<64>() { if b < 248 && out.len() < len { out.push(ABC[b as usize % 62] as char) } }
    }
    out
}
pub fn new_id() -> String { random_id(10) }

pub fn hex(b: &[u8]) -> String {
    b.iter().fold(String::with_capacity(b.len() * 2), |mut s, x| { let _ = write!(s, "{x:02x}"); s })
}
pub fn unhex(s: &str) -> Vec<u8> { s.as_bytes().chunks_exact(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect() }
pub fn sha256(s: &str) -> String { hex(&Sha256::digest(s.as_bytes())) }

pub fn safe_eq(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// Reads base64 in either alphabet, with or without padding or a data: prefix.
pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    let s = if s.starts_with("data:") { s.split_once(',')?.1 } else { s };
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for b in s.bytes().filter(|b| !b.is_ascii_whitespace()) {
        let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => continue, _ => return None };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1 }
    }
    Some(out)
}
pub fn base64url(b: &[u8]) -> String {
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() { out.push(match B64[(n >> (18 - 6 * i) & 63) as usize] { b'+' => '-', b'/' => '_', x => x as char }) }
    }
    out
}

/// Percent-encodes everything but the plain characters.
pub fn enc(s: &str) -> String {
    s.bytes().fold(String::with_capacity(s.len()), |mut o, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { let _ = write!(o, "%{b:02X}"); }
        o
    })
}
pub fn dec(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && let Some(x) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) => { out.push(x); i += 3; continue }
            b'+' => out.push(b' '),
            x => out.push(x),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev = ' ';
    for c in s.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && prev.is_ascii_lowercase() { out.push('-') }
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') { out.push('-') }
        prev = c;
    }
    out.truncate(48);
    out.trim_matches('-').to_string()
}

/// Cuts at a character, never inside one.
pub fn cut(s: &str, chars: usize) -> &str { s.char_indices().nth(chars).map_or(s, |(i, _)| &s[..i]) }

fn trim1(n: f64) -> String { let s = format!("{n:.1}"); s.strip_suffix(".0").map(str::to_string).unwrap_or(s) }
pub fn count(n: i64) -> String {
    match n { 0..1000 => n.to_string(), 1000..10_000 => trim1(n as f64 / 1e3) + "k", 10_000..1_000_000 => format!("{}k", n / 1000), _ => trim1(n as f64 / 1e6) + "M" }
}
pub fn thousands(n: i64) -> String {
    let s = n.to_string();
    s.char_indices().fold(String::new(), |mut o, (i, c)| { if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') } o.push(c); o })
}
pub fn size(n: i64) -> String {
    if n < 1024 { format!("{n} B") } else if n < 1_048_576 { format!("{} KB", (n + 512) / 1024) } else { format!("{:.1} MB", n as f64 / 1_048_576.).replace(".0 ", " ") }
}
pub fn plural(n: i64, word: &str) -> String { format!("{} {word}{}", thousands(n), if n == 1 { "" } else { "s" }) }

pub fn ago(ms: i64) -> String {
    let s = ((now() - ms) / 1000).max(0);
    for (unit, name) in [(31_536_000, "year"), (2_592_000, "month"), (604_800, "week"), (86_400, "day"), (3600, "hour"), (60, "minute")] {
        if s >= unit { return format!("{} ago", plural(s / unit, name)) }
    }
    "just now".into()
}

/// Year, month and day of a day number since 1970 (Howard Hinnant's method).
pub fn civil(day: i64) -> (i64, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
pub fn iso(ms: i64) -> String {
    let (y, m, d) = civil(ms.div_euclid(DAY));
    let s = ms.rem_euclid(DAY) / 1000;
    format!("{y}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}
pub fn short_date(day: i64) -> String {
    let (_, m, d) = civil(day);
    format!("{} {d}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1])
}

/// "1.21.1, 1.21.2, 1.21.3" becomes "1.21.1–1.21.3", using the order of the known releases, newest first.
pub fn compact(list: &[String], known: &[String]) -> Vec<String> {
    let mut idx: Vec<usize> = list.iter().filter_map(|v| known.iter().position(|k| k == v)).collect();
    idx.sort_unstable();
    let mut out = vec![];
    let mut i = 0;
    while i < idx.len() {
        let mut j = i;
        while j + 1 < idx.len() && idx[j + 1] == idx[j] + 1 { j += 1 }
        out.push(if i == j { known[idx[i]].clone() } else { format!("{}–{}", known[idx[j]], known[idx[i]]) });
        i = j + 1;
    }
    out.extend(list.iter().filter(|v| !known.contains(v)).cloned());
    out
}

/// First, last and the pages around this one. 0 stands for a gap.
pub fn nearby(page: i64, pages: i64) -> Vec<i64> {
    let mut keep: Vec<i64> = [1, page - 1, page, page + 1, pages].into_iter().filter(|n| (1..=pages).contains(n)).collect();
    keep.sort_unstable();
    keep.dedup();
    let mut out: Vec<i64> = vec![];
    for n in keep {
        match out.last() { Some(&l) if n - l == 2 => out.push(n - 1), Some(&l) if n - l > 2 => out.push(0), _ => {} }
        out.push(n);
    }
    out
}

pub fn json_list(s: &str) -> Vec<String> { serde_json::from_str(s).unwrap_or_default() }

pub fn xml(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
