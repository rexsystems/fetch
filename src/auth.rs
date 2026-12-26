//! Accounts, sessions, keys and who is allowed to do what.
use crate::core::*;
use crate::q;
use fetch_core::model::User;
use fetch_core::util::*;
use fetch_core::{input, totp};
use js_sys::{Array, Object, Reflect, Uint8Array};
use serde::Deserialize;
use wasm_bindgen::prelude::*;
use worker::*;

const ROUNDS: u32 = 100_000; // the most Workers allows
pub const SESSION_DAYS: i64 = 60;
pub const USER: &str = "u.id, u.username, u.bio, u.avatar_key, u.role, u.trusted, u.banned, u.modrinth_user, u.created_at, u.totp_on, u.org";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["crypto", "subtle"], js_name = importKey, catch)]
    async fn import_key(format: &str, key: &Uint8Array, algorithm: &str, extractable: bool, usages: &Array) -> std::result::Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["crypto", "subtle"], js_name = deriveBits, catch)]
    async fn derive_bits(algorithm: &Object, key: &JsValue, bits: u32) -> std::result::Result<JsValue, JsValue>;
}

/// Runs inside the Durable Object, since it takes longer than a Worker may.
pub async fn derive(password: &str, salt: &str, rounds: u32) -> Res<String> {
    let js = |e: JsValue| Oops::Bug(format!("{e:?}"));
    let key = import_key("raw", &Uint8Array::from(password.as_bytes()), "PBKDF2", false, &Array::of1(&"deriveBits".into())).await.map_err(js)?;
    let a = Object::new();
    for (k, v) in [("name", "PBKDF2".into()), ("hash", "SHA-256".into()), ("salt", JsValue::from(Uint8Array::from(&unhex(salt)[..]))), ("iterations", rounds.into())] { Reflect::set(&a, &k.into(), &v).map_err(js)?; }
    Ok(hex(&Uint8Array::new(&derive_bits(&a, &key, 256).await.map_err(js)?).to_vec()))
}
async fn scramble(c: &Core, password: &str, salt: &str, rounds: u32) -> Res<String> { c.ask(&format!("password-{}", &salt[..2]), "derive", &(password, salt, rounds)).await }
/// A new password, checked and scrambled.
pub async fn new_hash(c: &Core, password: &str) -> Res<String> { input::password(password)?; hash(c, password).await }
async fn hash(c: &Core, password: &str) -> Res<String> {
    let salt = hex(&random_bytes::<16>());
    Ok(format!("pbkdf2${ROUNDS}${salt}${}", scramble(c, password, &salt, ROUNDS).await?))
}
pub async fn matches(c: &Core, password: &str, stored: Option<&str>) -> Res<bool> {
    // When there's no such account the work is done anyway, so both cases take as long.
    let mut parts = stored.unwrap_or("").split('$').skip(1);
    let (Some(rounds), Some(salt), Some(want)) = (parts.next().and_then(|r| r.parse().ok()), parts.next(), parts.next()) else { scramble(c, password, &"00".repeat(16), ROUNDS).await?; return Ok(false) };
    Ok(safe_eq(&scramble(c, password, salt, rounds).await?, want))
}

pub fn new_recovery() -> String { (0..4).map(|_| random_id(5).to_lowercase()).collect::<Vec<_>>().join("-") }

pub async fn sign_up(c: &Core, name: &str, password: &str) -> Res<(String, String)> {
    input::username(name)?;
    input::password(password)?;
    if q!(c, "SELECT 1 n FROM users WHERE username = ?", name).count().await? > 0 { return stop(409, "That username is taken.") }
    let (id, code) = (new_id(), new_recovery());
    q!(c, "INSERT INTO users (id, username, password_hash, recovery_hash, created_at) VALUES (?,?,?,?,?)", &id, name, hash(c, password).await?, sha256(&code), now()).run().await.map_err(|e| taken(e, "That username is taken."))?;
    Ok((id, code))
}
pub fn taken(e: Oops, msg: &str) -> Oops { match e { Oops::Bug(m) if m.contains("UNIQUE") => Oops::Said(fetch_core::Fail { status: 409, msg: msg.into() }), e => e } }

pub enum LogIn { In(String), NeedsCode(String) }
pub async fn log_in(c: &Core, name: &str, password: &str) -> Res<LogIn> {
    #[derive(Deserialize)] struct Row { id: String, password_hash: String, banned: i64, totp_on: i64 }
    let row: Option<Row> = q!(c, "SELECT id, password_hash, banned, totp_on FROM users WHERE username = ? AND org = 0", name).one().await?;
    let ok = matches(c, password, row.as_ref().map(|r| r.password_hash.as_str())).await?;
    let Some(r) = row.filter(|_| ok) else { return stop(401, "Wrong username or password.") };
    let_in(c, r.id, r.banned, r.totp_on).await
}
/// However they proved who they are, a suspended account stays out and two-step login still asks for its code.
pub async fn let_in(c: &Core, id: String, banned: i64, totp_on: i64) -> Res<LogIn> {
    if banned == 1 {
        #[derive(Deserialize)] struct Why { banned_note: String, banned_until: Option<i64> }
        let w = q!(c, "SELECT banned_note, banned_until FROM users WHERE id = ?", &id).one::<Why>().await?;
        let mut msg = "This account is suspended".to_string();
        if let Some(u) = w.as_ref().and_then(|w| w.banned_until) { msg += &format!(" until {}", fetch_core::util::short_date(u.div_euclid(fetch_core::util::DAY))) }
        msg += ".";
        if let Some(n) = w.map(|w| w.banned_note).filter(|n| !n.is_empty()) { msg += &format!(" The reason: {n}") }
        return stop(403, msg)
    }
    if totp_on == 0 { return Ok(LogIn::In(id)) }
    let ticket = random_id(40);
    q!(c, "INSERT INTO login_tickets (ticket_hash, user_id, expires_at) VALUES (?,?,?)", sha256(&ticket), id, minutes(10)).run().await?;
    Ok(LogIn::NeedsCode(ticket))
}

/// The second step. Five wrong codes and you start over.
pub async fn log_in_code(c: &Core, ticket: &str, code: &str) -> Res<String> {
    let t = sha256(ticket);
    let id: Option<String> = q!(c, "UPDATE login_tickets SET tries = tries + 1 WHERE ticket_hash = ? AND expires_at > ? AND tries < 5 RETURNING user_id", &t, now()).value("user_id").await?;
    let Some(id) = id else { return stop(401, "That took too long, or too many tries. Log in again.") };
    if !use_code(c, &id, code).await? { return stop(401, "That code isn't right. Check that your phone's clock is right, then try the next one.") }
    q!(c, "DELETE FROM login_tickets WHERE ticket_hash = ?", &t).run().await?;
    Ok(id)
}
/// Checks a code and burns it, so it can't be used a second time.
pub async fn use_code(c: &Core, user: &str, code: &str) -> Res<bool> {
    #[derive(Deserialize)] struct Row { totp: Option<String>, totp_last: i64 }
    let Some(Row { totp: Some(secret), totp_last }) = q!(c, "SELECT totp, totp_last FROM users WHERE id = ?", user).one().await? else { return Ok(false) };
    let Some(step) = totp::check(&secret, code, now(), totp_last) else { return Ok(false) };
    Ok(q!(c, "UPDATE users SET totp_last = ?1 WHERE id = ?2 AND totp_last < ?1", step, user).run().await? > 0)
}

pub async fn recover(c: &Core, name: &str, code: &str, password: &str) -> Res<(String, String)> {
    input::password(password)?;
    #[derive(Deserialize)] struct Row { id: String, recovery_hash: String }
    let row: Option<Row> = q!(c, "SELECT id, recovery_hash FROM users WHERE username = ? AND banned = 0 AND org = 0", name).one().await?;
    let given = sha256(&code.trim().to_lowercase());
    let Some(r) = row.filter(|r| safe_eq(&given, &r.recovery_hash)) else { return stop(401, "That username and recovery code don't match.") };
    let fresh = new_recovery();
    let h = hash(c, password).await?;
    c.batch(vec![
        q!(c, "UPDATE users SET password_hash = ?, recovery_hash = ?, totp = NULL, totp_on = 0 WHERE id = ?", h, sha256(&fresh), &r.id),
        q!(c, "DELETE FROM sessions WHERE user_id = ?", &r.id), q!(c, "DELETE FROM tokens WHERE user_id = ?", &r.id), q!(c, "DELETE FROM oauth_grants WHERE user_id = ?", &r.id), q!(c, "DELETE FROM logins WHERE user_id = ?", &r.id),
    ]).await?;
    Ok((r.id, fresh))
}

pub async fn change_password(c: &Core, user: &str, password: &str) -> Res<()> {
    let h = new_hash(c, password).await?;
    c.batch(vec![q!(c, "UPDATE users SET password_hash = ? WHERE id = ?", h, user), q!(c, "DELETE FROM sessions WHERE user_id = ?", user)]).await?;
    Ok(())
}

fn agent(ua: &str) -> String {
    let has = |s: &str| ua.contains(s);
    let b = if has("Edg/") { "Edge" } else if has("OPR/") { "Opera" } else if has("Firefox/") { "Firefox" } else if has("Chrome/") { "Chrome" } else if has("Safari/") { "Safari" } else { "A browser" };
    let o = if has("Android") { " on Android" } else if has("iPhone") { " on iPhone" } else if has("iPad") { " on iPad" } else if has("Windows") { " on Windows" } else if has("Mac OS") { " on Mac" } else if has("Linux") { " on Linux" } else { "" };
    format!("{b}{o}")
}
pub async fn start_session(c: &Core, user: &str, ua: &str) -> Res<String> {
    let token = random_id(40);
    q!(c, "INSERT INTO sessions (id_hash, id, user_id, agent, created_at, expires_at) VALUES (?,?,?,?,?,?)", sha256(&token), new_id(), user, agent(ua), now(), now() + SESSION_DAYS * DAY).run().await?;
    Ok(token)
}
/// Who this cookie belongs to, and how much they haven't seen yet, in one query.
pub async fn from_session(c: &Core, token: &str) -> Res<Option<User>> {
    q!(c, format!("SELECT {USER}, (SELECT count(*) FROM (SELECT 1 FROM notifications n WHERE n.user_id = u.id AND n.seen = 0 LIMIT 10)) AS unseen FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.id_hash = ? AND s.expires_at > ? AND u.banned = 0"), sha256(token), now()).one().await
}
pub fn access_query(c: &Core, user: &str) -> Res<Query> { Ok(q!(c, "SELECT password_hash != '' AS has_pass, email, mail, (SELECT m.email FROM mail_links m WHERE m.user_id = users.id AND m.kind = 'confirm' AND m.expires_at > ?2 ORDER BY m.created_at DESC LIMIT 1) AS pending FROM users WHERE id = ?1", user, now())) }
pub async fn user_by_id(c: &Core, id: &str) -> Res<Option<User>> { q!(c, format!("SELECT {USER} FROM users u WHERE u.id = ? AND u.banned = 0 AND u.org = 0"), id).one().await }

pub async fn new_key(c: &Core, user: &str, name: &str, scopes: &[String], days: i64) -> Res<String> {
    if q!(c, "SELECT count(*) n FROM tokens WHERE user_id = ?", user).count().await? >= 20 { return stop(400, "You have 20 keys already. Delete one first.") }
    let ok: Vec<&str> = fetch_core::catalog::SCOPES.iter().map(|s| s.0).filter(|s| scopes.iter().any(|x| x == s)).collect();
    if ok.is_empty() { return stop(400, "Pick at least one thing the key may do.") }
    let key = format!("fetch_{}", random_id(40));
    let name = cut(name.trim(), 60);
    q!(c, "INSERT INTO tokens (id, user_id, name, token_hash, hint, scopes, expires_at, created_at) VALUES (?,?,?,?,?,?,?,?)", new_id(), user, if name.is_empty() { "Key" } else { name }, sha256(&key), &key[key.len() - 4..], ok.join(" "),
        (days > 0).then(|| now() + days * DAY), now()).run().await?;
    Ok(key)
}

/// Someone who came with a key, or through an app they allowed.
pub struct Caller { pub user: User, pub scopes: String }
impl Caller { pub fn may(&self, scope: &str) -> bool { self.scopes.split(' ').any(|s| s == scope) } }

pub async fn from_key(c: &Core, token: &str) -> Res<Option<Caller>> {
    #[derive(Deserialize)] struct Row { #[serde(flatten)] user: User, scopes: String, last_used_at: Option<i64> }
    let h = sha256(token);
    if token.starts_with("fetch_") && token.len() == 46 {
        let r: Option<Row> = q!(c, format!("SELECT {USER}, t.scopes, t.last_used_at FROM tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ? AND u.banned = 0 AND (t.expires_at IS NULL OR t.expires_at > ?)"), &h, now()).one().await?;
        // Written once a minute at most, so a busy script doesn't fill the database with "last used".
        if let Some(r) = &r && r.last_used_at.is_none_or(|t| now() - t > 60_000) { q!(c, "UPDATE tokens SET last_used_at = ? WHERE token_hash = ?", now(), &h).run().await?; }
        return Ok(r.map(|r| Caller { user: r.user, scopes: r.scopes }));
    }
    let user: Option<User> = q!(c, format!("SELECT {USER} FROM oauth_tokens t JOIN oauth_grants g ON g.id = t.grant_id JOIN users u ON u.id = g.user_id WHERE t.token_hash = ? AND t.kind = 'access' AND t.expires_at > ? AND u.banned = 0"), &h, now()).one().await?;
    Ok(user.map(|user| Caller { user, scopes: "drafts mcp".into() }))
}

/// Asks Cloudflare whether a person filled in this form. Anything unclear counts as no.
pub async fn human(c: &Core, token: &str, action: &str, ip: &str) -> Res<()> {
    if c.local() { return Ok(()) }
    let said = "We couldn't check that you're a person. Reload the page and try again.";
    let secret = c.env.secret("TURNSTILE_SECRET")?.to_string();
    if token.is_empty() || token.len() > 2048 { return stop(403, said) }
    let mut init = RequestInit::new();
    let h = Headers::new();
    h.set("Content-Type", "application/x-www-form-urlencoded")?;
    init.with_method(Method::Post).with_headers(h).with_body(Some(format!("secret={}&response={}&remoteip={}", enc(&secret), enc(token), enc(ip)).into()));
    let mut r = Fetch::Request(Request::new_with_init("https://challenges.cloudflare.com/turnstile/v0/siteverify", &init)?).send().await?;
    let v: serde_json::Value = if r.status_code() == 200 { r.json().await? } else { serde_json::Value::Null };
    let host = c.base.trim_start_matches("https://");
    if v["success"] == true && v["action"] == action && v["hostname"] == host { Ok(()) } else { console_warn!("turnstile said no: {} {} {}", v["error-codes"], v["action"], v["hostname"]); stop(403, said) }
}
