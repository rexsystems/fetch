//! Email. It's optional for everyone: a way back in when a password is forgotten, and news for people who want it there.
//! It goes out through Resend. Without RESEND_KEY nothing on the site mentions email.
use crate::auth::*;
use crate::core::*;
use crate::q;
use fetch_core::input;
use fetch_core::model::User;
use fetch_core::util::*;
use fetch_core::views::mail::{Letter, letter};
use serde::Deserialize;
use serde_json::json;
use worker::*;

fn setting(c: &Core, k: &str) -> Option<String> { c.env.var(k).ok().map(|v| v.to_string()).filter(|v| !v.is_empty()) }
pub fn on(c: &Core) -> bool { setting(c, "RESEND_KEY").is_some() && setting(c, "MAIL_FROM").is_some() }

/// The free plan sends 100 a day. News stops earlier, so there's always room for someone who can't log in.
#[derive(PartialEq, Clone, Copy)] enum Kind { Needed, News }
async fn room(c: &Core, kind: Kind) -> Res<bool> {
    let day: i64 = setting(c, "MAIL_A_DAY").and_then(|n| n.parse().ok()).unwrap_or(100);
    let max = if kind == Kind::News { day * 7 / 10 } else { day };
    Ok(q!(c, "INSERT INTO settings (key, value) VALUES (?1, '1') ON CONFLICT(key) DO UPDATE SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) WHERE CAST(value AS INTEGER) < ?2", format!("mail:{}", today()), max).run().await? > 0)
}
async fn deliver(c: &Core, kind: Kind, to: &str, l: Letter<'_>) -> Res<bool> {
    let (Some(key), Some(from)) = (setting(c, "RESEND_KEY"), setting(c, "MAIL_FROM")) else { return Ok(false) };
    if !room(c, kind).await? { console_error!("mail: today's limit is used up"); return Ok(false) }
    let stop = l.stop.map(str::to_string);
    let (html, text) = letter(&l, &c.base);
    let mut body = json!({ "from": from, "to": [to], "subject": l.title, "html": html, "text": text });
    if let Some(s) = stop { body["headers"] = json!({ "List-Unsubscribe": format!("<{s}>"), "List-Unsubscribe-Post": "List-Unsubscribe=One-Click" }) }
    let h = Headers::new();
    h.set("Authorization", &format!("Bearer {key}"))?;
    h.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_headers(h).with_redirect(RequestRedirect::Manual).with_body(Some(body.to_string().into()));
    let mut r = Fetch::Request(Request::new_with_init("https://api.resend.com/emails", &init)?).send().await?;
    if (200..300).contains(&r.status_code()) { return Ok(true) }
    console_error!("mail: HTTP {} {}", r.status_code(), cut(&r.text().await?, 300));
    Ok(false)
}

async fn link(c: &Core, user: &str, kind: &str, email: &str, good_for: i64) -> Res<String> {
    let token = random_id(40);
    c.batch(vec![q!(c, "DELETE FROM mail_links WHERE user_id = ? AND kind = ? AND created_at < ?", user, kind, now() - DAY),
        q!(c, "INSERT INTO mail_links (token_hash, user_id, kind, email, created_at, expires_at) VALUES (?,?,?,?,?,?)", sha256(&token), user, kind, email, now(), now() + good_for)]).await?;
    Ok(format!("{}/mail/{kind}/{token}", c.base))
}
async fn sent_today(c: &Core, user: &str, kind: &str) -> Res<i64> { q!(c, "SELECT count(*) n FROM mail_links WHERE user_id = ? AND kind = ? AND created_at > ?", user, kind, now() - DAY).count().await }

/// An address only counts after its owner has pressed the link in it.
pub async fn set_email(c: &Core, u: &User, email: &str) -> Res<()> {
    if !on(c) { return stop(404, "There's nothing here.") }
    let email = input::email(email)?;
    if sent_today(c, &u.id, "confirm").await? >= 4 { return stop(429, "We've sent four of those today. Look in your spam folder, or try again tomorrow.") }
    let to = link(c, &u.id, "confirm", &email, DAY).await?;
    let ok = deliver(c, Kind::Needed, &email, Letter { title: "Confirm your email for Fetch", lines: &[&format!("Someone, hopefully you, wants to use this address for the account {} on Fetch.", u.username), "If it wasn't you, ignore this and nothing happens. The link works for a day."], button: Some(("Confirm this address", &to)), items: &[], stop: None }).await?;
    if ok { return Ok(()) }
    q!(c, "DELETE FROM mail_links WHERE user_id = ? AND kind = 'confirm' AND email = ?", &u.id, &email).run().await?;
    stop(503, "We couldn't send that email. Check the address, or try again later.")
}
#[derive(Deserialize)] pub struct Link { pub user_id: String, pub email: String, pub username: String }
pub async fn look(c: &Core, kind: &str, token: &str) -> Res<Link> {
    match q!(c, "SELECT m.user_id, m.email, u.username FROM mail_links m JOIN users u ON u.id = m.user_id WHERE m.token_hash = ? AND m.kind = ? AND m.expires_at > ? AND u.banned = 0", sha256(token), kind, now()).one().await? { Some(l) => Ok(l), None => stop(404, "This link has expired or was already used. Ask for a new one.") }
}
pub async fn confirm(c: &Core, token: &str) -> Res<()> {
    let l = look(c, "confirm", token).await?;
    let old: Option<String> = q!(c, "SELECT email FROM users WHERE id = ?", &l.user_id).value("email").await?;
    c.batch(vec![q!(c, "UPDATE users SET email = ?, mail_key = CASE WHEN mail_key = '' THEN ? ELSE mail_key END WHERE id = ?", &l.email, random_id(24), &l.user_id), q!(c, "DELETE FROM mail_links WHERE user_id = ?", &l.user_id)]).await?;
    if let Some(old) = old.filter(|o| !o.is_empty() && *o != l.email) {
        deliver(c, Kind::Needed, &old, Letter { title: "Your email on Fetch was changed", lines: &[&format!("The account {} uses another address now.", l.username), "If this wasn't you, log in and change your password, or use your recovery code."], button: Some(("Open Settings", &format!("{}/settings/security", c.base))), items: &[], stop: None }).await?;
    }
    Ok(())
}

/// Says nothing about whether the account exists or has an address. The page before this can't tell either.
pub async fn forgot(c: &Core, name: &str) -> Res<()> {
    #[derive(Deserialize)] struct Row { id: String, email: String, username: String }
    let Some(r) = q!(c, "SELECT id, email, username FROM users WHERE username = ? AND org = 0 AND banned = 0 AND email != ''", name).one::<Row>().await? else { return Ok(()) };
    if sent_today(c, &r.id, "reset").await? >= 4 { return Ok(()) }
    let to = link(c, &r.id, "reset", &r.email, 3_600_000).await?;
    deliver(c, Kind::Needed, &r.email, Letter { title: "Set a new password on Fetch", lines: &[&format!("Someone asked for a new password for {}.", r.username), "If it wasn't you, ignore this. Your password stays as it is. The link works for an hour, once."], button: Some(("Set a new password", &to)), items: &[], stop: None }).await?;
    Ok(())
}
pub async fn reset(c: &Core, token: &str, password: &str) -> Res<()> {
    let l = look(c, "reset", token).await?;
    let h = new_hash(c, password).await?;
    // Used up first, so two requests at the same moment can't both set one.
    if q!(c, "DELETE FROM mail_links WHERE token_hash = ?", sha256(token)).run().await? == 0 { return stop(404, "This link was already used. Ask for a new one.") }
    c.batch(vec![
        q!(c, "UPDATE users SET password_hash = ? WHERE id = ?", h, &l.user_id), q!(c, "DELETE FROM mail_links WHERE user_id = ?", &l.user_id),
        q!(c, "DELETE FROM sessions WHERE user_id = ?", &l.user_id), q!(c, "DELETE FROM tokens WHERE user_id = ?", &l.user_id), q!(c, "DELETE FROM oauth_grants WHERE user_id = ?", &l.user_id),
    ]).await?;
    deliver(c, Kind::Needed, &l.email, Letter { title: "Your password on Fetch was changed", lines: &[&format!("The account {} has a new password, and every device was logged out.", l.username), "If this wasn't you, someone else can read your email. Change that password first, then this one."], button: None, items: &[], stop: None }).await?;
    Ok(())
}
/// From the link at the bottom of every piece of news. Works without logging in.
pub async fn stop_news(c: &Core, user: &str, key: &str) -> Res<()> { if key.is_empty() || q!(c, "UPDATE users SET mail = '' WHERE id = ? AND mail_key = ?", user, key).run().await? == 0 { stop(404, "This link doesn't work anymore. You can turn emails off in Settings.") } else { Ok(()) } }

/// Every five minutes: whatever someone hasn't seen on the site yet, in one email. New versions wait for the evening, so an
/// author who releases all day doesn't fill anyone's inbox.
pub async fn news(c: &Core) -> Res<()> {
    if !on(c) { return Ok(()) }
    #[derive(Deserialize)] struct Row { id: String, user_id: String, title: String, body: String, url: String, email: String, mail_key: String }
    let evening = (now() / 3_600_000) % 24 == 17;
    let list: Vec<Row> = q!(c, "SELECT n.id, n.user_id, n.title, n.body, n.url, u.email, u.mail_key FROM notifications n JOIN users u ON u.id = n.user_id WHERE n.mailed = 0 AND n.seen = 0 AND n.created_at > ?1 AND n.created_at < ?2 AND u.email != '' AND u.banned = 0
        AND CASE WHEN n.kind = 'version' THEN ?3 = 1 AND instr(u.mail, 'updates') > 0 ELSE instr(u.mail, 'work') > 0 END ORDER BY n.user_id, n.created_at LIMIT 200", now() - 26 * 3_600_000, now() - 3 * 60_000, evening).all().await?;
    let mut people: Vec<Vec<&Row>> = vec![];
    for r in &list { match people.last_mut() { Some(p) if p[0].user_id == r.user_id => p.push(r), _ => people.push(vec![r]) } }
    for p in people.into_iter().take(6) {
        // Marked before it goes out. Missing one email is better than getting it twelve times an hour.
        q!(c, "UPDATE notifications SET mailed = 1 WHERE id IN (SELECT value FROM json_each(?))", serde_json::to_string(&p.iter().map(|r| &r.id).collect::<Vec<_>>())?).run().await?;
        let urls: Vec<String> = p.iter().take(12).map(|r| format!("{}{}", c.base, r.url)).collect();
        let stop = format!("{}/mail/stop/{}/{}", c.base, p[0].user_id, p[0].mail_key);
        let left = format!("And {} more on the site.", p.len().saturating_sub(12));
        let l = if let [r] = p[..] { Letter { title: &r.title, lines: &[&r.body], button: Some(("Open it on Fetch", &urls[0])), items: &[], stop: Some(&stop) } }
            else { Letter { title: &format!("{} things happened on Fetch", p.len()), lines: if p.len() > 12 { &[&left] } else { &[] }, button: None, items: &p.iter().zip(&urls).map(|(r, u)| (&r.title[..], &r.body[..], &u[..])).collect::<Vec<_>>(), stop: Some(&stop) } };
        deliver(c, Kind::News, &p[0].email, l).await?;
    }
    Ok(())
}
