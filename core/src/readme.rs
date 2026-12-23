//! Turns a GitHub repository into a project page.
use crate::catalog::LICENSES;
use crate::util::{cut, dec};
use crate::{Res, bad};
use regex_lite::{Captures, Regex};

fn re(s: &str) -> Regex { Regex::new(s).expect("pattern") }

pub fn parse_repo(input: &str) -> Res<String> {
    let s = input.trim();
    let s = s.strip_prefix("https://").or(s.strip_prefix("http://")).unwrap_or(s);
    let s = s.strip_prefix("www.").unwrap_or(s);
    let s = s.strip_prefix("github.com/").unwrap_or(s).trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s);
    let ok = |p: &str, max, dot| !p.is_empty() && p.len() <= max && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || (dot && (b == b'_' || b == b'.')));
    match s.split_once('/') { Some((a, b)) if ok(a, 39, false) && ok(b, 100, true) => Ok(s.into()), _ => Err(bad("Paste a GitHub address, like github.com/you/your-plugin.")) }
}

pub fn unescape(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&") }

/// Drops the parts of a README that the project page already shows, and points relative links at GitHub.
pub fn clean(md: &str, repo: &str) -> String {
    let raw = format!("https://raw.githubusercontent.com/{repo}/HEAD/");
    let blob = format!("https://github.com/{repo}/blob/HEAD/");
    let outside = re(r"(?i)^([a-z]+:|#|//)");
    let fix = |base: &str, p: &str| if outside.is_match(p) { p.to_string() } else { format!("{base}{}", p.trim_start_matches("./").trim_start_matches('/')) };
    let mut s = md.replace("\r\n", "\n");
    for p in [r"(?i)<img[^>]*(?:shields\.io|badge)[^>]*>", r"(?i)\[!\[[^\]]*\]\([^)]*(?:shields\.io|badge)[^)]*\)\]\([^)]*\)", r"(?i)!\[[^\]]*\]\([^)]*(?:shields\.io|badge)[^)]*\)"] { s = re(p).replace_all(&s, "").into_owned() }
    s = re(r#"(?i)<img[^>]*src="[^"]*(?:icon|logo)\.\w+"[^>]*>"#).replace(&s, "").into_owned();
    for _ in 0..2 { for t in ["a", "p", "div", "h1", "center"] { s = re(&format!(r"(?i)<{t}\b[^>]*>\s*</{t}>")).replace_all(&s, "").into_owned() } }
    s = re(r"^\s*(?:#\s+[^\n]+|<h1[^>]*>[\s\S]*?</h1>)\n").replace(&s, "").into_owned();
    s = re(r"(!\[[^\]]*\]\()([^)\s]+)").replace_all(&s, |c: &Captures| format!("{}{}", &c[1], fix(&raw, &c[2]))).into_owned();
    s = re(r#"(?i)(<img[^>]*src=")([^"]+)"#).replace_all(&s, |c: &Captures| format!("{}{}", &c[1], fix(&raw, &c[2]))).into_owned();
    s = re(r"(^|[^!])(\[[^\]]*\]\()([^)\s]+)").replace_all(&s, |c: &Captures| format!("{}{}{}", &c[1], &c[2], fix(&blob, &c[3]))).into_owned();
    re(r"\n{3,}").replace_all(&s, "\n\n").trim().to_string()
}

pub fn summary(readme: &str) -> String {
    // Tags go, but <player> inside `code` is a word people need.
    let plain = re(r"`[^`\n]+`|<[^>]+>").replace_all(readme, |c: &Captures| if c[0].starts_with('`') { c[0].to_string() } else { String::new() }).into_owned();
    let skip = re(r"^(#|<|!\[|\||```|[-*] |\d+\. |>)");
    let para = plain.split("\n\n").map(str::trim).find(|p| p.len() >= 20 && !skip.is_match(p)).unwrap_or("");
    let s = re(r"\[([^\]]*)\]\([^)]*\)").replace_all(para, "$1").replace(['*', '_', '`'], "");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= 200 { return s }
    let c = cut(&s, 200);
    match c.rfind(". ").max(c.rfind("! ")) {
        Some(end) if end > 40 => c[..=end].to_string(),
        _ => format!("{}...", cut(c, 196).rsplit_once(' ').map_or(c, |x| x.0).trim_end_matches([',', ';', ':'])),
    }
}

pub fn license(text: &str) -> &'static str {
    let head = cut(text, 700).to_uppercase();
    let has = |n: &str| head.contains(n);
    if has("AFFERO GENERAL PUBLIC") { "AGPL-3.0-only" } else if has("LESSER GENERAL PUBLIC") { "LGPL-3.0-only" } else if has("GNU GENERAL PUBLIC") && has("VERSION 3") { "GPL-3.0-only" }
    else if has("MIT LICENSE") || has("PERMISSION IS HEREBY GRANTED, FREE OF CHARGE") { "MIT" } else if has("APACHE LICENSE") { "Apache-2.0" } else if has("MOZILLA PUBLIC LICENSE") { "MPL-2.0" } else if has("CC0") { "CC0-1.0" } else { "ARR" }
}
pub fn license_id(id: &str) -> &'static str { LICENSES.iter().find(|l| l.0.eq_ignore_ascii_case(id)).map_or("ARR", |l| l.0) }

pub struct Release { pub tag: String, pub notes: String }
pub fn releases(atom: &str) -> Vec<Release> {
    atom.split("<entry>").skip(1).filter_map(|e| {
        let tag = dec(&e.split_once("/releases/tag/")?.1.split(['"', '<']).next()?.replace('+', "%2B"));
        let notes = e.split_once("<content").and_then(|c| c.1.split_once('>')).and_then(|c| c.1.split_once("</content>")).map(|c| unescape(c.0)).unwrap_or_default();
        (!tag.is_empty()).then(|| Release { tag, notes: if notes == "No content." { String::new() } else { notes } })
    }).collect()
}
/// The file people would download: not the sources, docs or a build without its libraries.
pub fn asset(html: &str, ext: &str) -> Option<String> {
    let skip = re(r"(?i)-(sources|javadoc|api|original|dev)\.\w+$");
    html.split("href=\"").skip(1).filter_map(|h| h.split('"').next()).map(unescape).find(|p| p.contains("/releases/download/") && p.to_lowercase().ends_with(ext) && !skip.is_match(p))
}
pub fn number_from(file: &str, tag: &str) -> String {
    let n = re(r"[-_]v?(\d[\w.+-]*)\.\w+$").captures(file).map(|c| c[1].to_string()).unwrap_or_else(|| tag.trim_start_matches(['v', 'V']).to_string());
    let n: String = n.chars().map(|c| if c.is_ascii_alphanumeric() || "_.+-".contains(c) { c } else { '-' }).collect();
    cut(&n, 32).to_string()
}
pub fn channel_from(s: &str) -> &'static str {
    let s = s.to_lowercase();
    if s.contains("alpha") { "alpha" } else if ["nightly", "beta", "snapshot", "pre"].iter().any(|w| s.contains(w)) || re(r"rc\d").is_match(&s) { "beta" } else { "release" }
}
/// "1.21+" in the README is the author's own claim.
pub fn floor_from(readme: &str) -> Option<String> { re(r"(?i)Minecraft[^\n]{0,14}?(\d+\.\d+(?:\.\d+)?)\s*(?:%2B|\+)").captures(readme).map(|c| c[1].to_string()) }
pub fn mentions(readme: &str, word: &str) -> bool { re(&format!(r"(?i)\b{word}\b")).is_match(readme) }
