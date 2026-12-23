//! Emails, once as HTML and once as plain text. No pictures and nothing that tells us if it was opened.
use crate::util::cut;
use maud::{DOCTYPE, html};

pub struct Letter<'a> {
    pub title: &'a str, pub lines: &'a [&'a str], pub button: Option<(&'a str, &'a str)>,
    /// Title, text and address of each piece of news.
    pub items: &'a [(&'a str, &'a str, &'a str)],
    /// Where they can turn these off. Only news has one.
    pub stop: Option<&'a str>,
}
const P: &str = "margin:0 0 16px;font-size:16px;line-height:1.5";
pub fn letter(l: &Letter, base: &str) -> (String, String) {
    let html = html! { (DOCTYPE) html lang="en" { head { meta charset="utf-8"; meta name="viewport" content="width=device-width"; title { (l.title) } }
        body style="margin:0;padding:24px;background:#edf0fc;color:#18213f;font-family:Verdana,Arial,sans-serif" {
            div style="max-width:520px;margin:0 auto;padding:28px;background:#ffffff;border:4px solid #18213f" {
                p style="margin:0 0 20px;font-size:15px;font-weight:bold" { a href=(base) style="color:#18213f;text-decoration:none" { "Fetch" } }
                h1 style="margin:0 0 16px;font-size:23px;line-height:1.25" { (l.title) }
                @for (t, b, u) in l.items { div style="padding:14px 0;border-top:2px solid #d5dcf5" { a href=(u) style="color:#2a4fd0;font-size:17px;font-weight:bold" { (t) } @if !b.is_empty() { p style="margin:6px 0 0;font-size:15px;line-height:1.5" { (cut(b, 300)) } } } }
                @for t in l.lines { @if !t.is_empty() { p style=(P) { (t) } } }
                @if let Some((t, u)) = l.button { p style="margin:24px 0" { a href=(u) style="display:inline-block;padding:14px 22px;background:#f7ce2e;color:#18213f;font-size:16px;font-weight:bold;text-decoration:none" { (t) } } p style="margin:0;font-size:13px;line-height:1.5;color:#55608a;word-break:break-all" { "If the button doesn't work, open this address: " (u) } }
            }
            @if let Some(s) = l.stop { p style="max-width:520px;margin:16px auto 0;font-size:13px;color:#55608a" { "You get this because you asked for it in your settings on Fetch. " a href=(s) style="color:#2a4fd0" { "Turn these emails off" } } }
        }
    } }.into_string();
    let mut text = format!("{}\n\n", l.title);
    for (t, b, u) in l.items { text += &format!("{t}\n{}{u}\n\n", if b.is_empty() { String::new() } else { format!("{}\n", cut(b, 300)) }) }
    for t in l.lines.iter().filter(|t| !t.is_empty()) { text += &format!("{t}\n\n") }
    if let Some((t, u)) = l.button { text += &format!("{t}: {u}\n\n") }
    if let Some(s) = l.stop { text += &format!("Turn these emails off: {s}\n") }
    (html, text)
}
