use ammonia::{Builder, UrlRelative};
use pulldown_cmark::{Options, Parser, html};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

fn relative(u: &str) -> Option<Cow<'_, str>> { (u.starts_with('#') || u.starts_with("/media/")).then_some(Cow::Borrowed(u)) }

/// Descriptions are written by strangers, so only plain formatting gets through.
static CLEAN: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let set = |s: &'static str| s.split(' ').collect::<HashSet<_>>();
    let mut b = Builder::empty();
    b.tags(set("a img p div center span h1 h2 h3 h4 h5 h6 ul ol li blockquote pre code strong b em i u s del sub sup kbd br hr table thead tbody tr th td details summary"))
        .clean_content_tags(set("script style iframe object svg math"))
        .url_schemes(set("http https mailto"))
        .url_relative(UrlRelative::Custom(Box::new(relative)))
        .link_rel(Some("ugc nofollow noopener"))
        .tag_attributes(HashMap::from([
            ("a", set("href title")), ("img", set("src alt title width height loading")), ("p", set("align")), ("div", set("align")), ("h1", set("align")), ("h2", set("align")), ("h3", set("align")), ("h4", set("align")),
            ("ol", set("start")), ("code", set("class")), ("th", set("align style")), ("td", set("align style")), ("details", set("open")), ("pre", set("tabindex")), ("table", set("tabindex")),
        ]))
        .set_tag_attribute_value("img", "loading", "lazy").set_tag_attribute_value("pre", "tabindex", "0").set_tag_attribute_value("table", "tabindex", "0")
        .attribute_filter(|tag, name, value| {
            let ok = match name {
                "src" => value.starts_with("https://") || value.starts_with("/media/"),
                "align" => matches!(value.to_ascii_lowercase().as_str(), "left" | "center" | "right"),
                "width" | "height" => { let n = value.strip_suffix('%').unwrap_or(value); (1..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) }
                "class" => value.strip_prefix("language-").is_some_and(|l| (1..=20).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')),
                "style" => false,
                _ => !(tag == "a" && name == "href" && value.trim().is_empty()),
            };
            ok.then_some(Cow::Borrowed(value))
        });
    b
});

pub fn render(src: &str) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut out = String::with_capacity(src.len() * 3 / 2);
    html::push_html(&mut out, Parser::new_ext(src, opts));
    // The aligned cells of a table come as style="", which would need a hole in the page's security policy.
    for side in ["left", "center", "right"] { if out.contains("text-align") { out = out.replace(&format!(" style=\"text-align: {side}\""), &format!(" align=\"{side}\"")) } }
    CLEAN.clean(&out).to_string()
}

/// The words without the formatting, for places that show plain text.
pub fn plain(src: &str) -> String {
    let mut s = render(src);
    for (a, b) in [("<li>", "- "), ("<br>", "\n"), ("</li>", "\n"), ("</p>", "\n"), ("</pre>", "\n"), ("</tr>", "\n"), ("</td>", " ")] { s = s.replace(a, b) }
    for n in 1..=6 { s = s.replace(&format!("</h{n}>"), "\n") }
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() { match c { '<' => inside = true, '>' if inside => inside = false, c if !inside => out.push(c), _ => {} } }
    let lines: Vec<String> = crate::readme::unescape(&out).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l != "-").collect();
    lines.join("\n")
}
