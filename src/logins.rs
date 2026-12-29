//! Logging in with an account from GitHub or Discord. We ask who someone is and nothing more, and throw the pass away after that.
use crate::auth::*;
use crate::core::*;
use crate::projects::notify;
use crate::q;
use fetch_core::catalog::{PROVIDERS, provider};
use fetch_core::input;
use fetch_core::model::{Params, User};
use fetch_core::util::*;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use worker::*;

fn setting(c: &Core, id: &str, what: &str) -> Option<String> { c.env.var(&format!("{}_{what}", id.to_uppercase())).ok().map(|v| v.to_string()).filter(|v| !v.is_empty()) }
/// The ones that are set up here. Without an app's id and secret there's no button for it.
pub fn on(c: &Core) -> Vec<&'static str> { PROVIDERS.iter().map(|p| p.0).filter(|p| setting(c, p, "ID").is_some() && setting(c, p, "SECRET").is_some()).collect() }
fn ready(c: &Core, id: &str) -> Res<&'static str> { match on(c).into_iter().find(|p| *p == id) { Some(p) => Ok(p), None => stop(404, "There's nothing here.") } }
fn back_to(c: &Core, id: &str) -> String { format!("{}/login/{id}/back", c.base) }
/// Proves to GitHub that the one who comes back is the one who left. Made from the secret, so it doesn't have to be kept anywhere.
fn verifier(secret: &str, state: &str) -> String { sha256(&format!("{secret}:{state}")) }

pub fn start(c: &Core, id: &str, state: &str) -> Res<String> {
    let id = ready(c, id)?;
    let (app, secret) = (setting(c, id, "ID").unwrap_or_default(), setting(c, id, "SECRET").unwrap_or_default());
    let (to, scope, more) = match id {
        "github" => ("https://github.com/login/oauth/authorize", "", format!("&code_challenge={}&code_challenge_method=S256", base64url(&Sha256::digest(verifier(&secret, state).as_bytes())))),
        _ => ("https://discord.com/oauth2/authorize", "identify", String::new()),
    };
    Ok(format!("{to}?response_type=code&client_id={}&redirect_uri={}&scope={scope}&state={state}{more}", enc(&app), enc(&back_to(c, id))))
}

/// The account they came back with: a number that never changes, and a name that can.
/// The token is only for asking what they came for, and is gone after the request.
pub struct Who { pub provider: &'static str, pub account: String, pub name: String, token: String }
/// True when a GitHub account owns a repository, or is an admin or maintainer of it.
pub async fn runs(w: &Who, repo: &str) -> Res<bool> {
    if w.provider != "github" { return Ok(false) }
    let mut r = get(&format!("https://api.github.com/repos/{repo}"), &[("Authorization", &format!("Bearer {}", w.token)), ("Accept", "application/vnd.github+json")]).await?;
    if r.status_code() != 200 { return stop(400, format!("GitHub didn't show us {repo}. Put the code in a file instead.")) }
    let v: Value = r.json().await?;
    Ok(v["owner"]["id"].as_u64().is_some_and(|n| n.to_string() == w.account) || v["permissions"]["admin"] == true || v["permissions"]["maintain"] == true)
}
pub async fn who(c: &Core, id: &str, code: &str, state: &str) -> Res<Who> {
    let id = ready(c, id)?;
    let label = provider(id);
    let (app, secret) = (setting(c, id, "ID").unwrap_or_default(), setting(c, id, "SECRET").unwrap_or_default());
    let (token_at, me_at) = if id == "github" { ("https://github.com/login/oauth/access_token", "https://api.github.com/user") } else { ("https://discord.com/api/oauth2/token", "https://discord.com/api/users/@me") };
    let mut form = format!("grant_type=authorization_code&client_id={}&client_secret={}&code={}&redirect_uri={}", enc(&app), enc(&secret), enc(code), enc(&back_to(c, id)));
    if id == "github" { form += &format!("&code_verifier={}", verifier(&secret, state)) }
    let h = Headers::new();
    for (k, v) in [("Content-Type", "application/x-www-form-urlencoded"), ("Accept", "application/json"), ("User-Agent", "rexsystems/fetch (https://fetch.rexsystems.me)")] { h.set(k, v)? }
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_headers(h).with_redirect(RequestRedirect::Manual).with_body(Some(form.into()));
    let mut r = Fetch::Request(Request::new_with_init(token_at, &init)?).send().await?;
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let Some(token) = v["access_token"].as_str().map(str::to_string) else {
        console_warn!("{id} login: HTTP {} {}", r.status_code(), v["error"]); // the reason, never the code or the secret
        return stop(400, format!("{label} didn't confirm that login. Try again."));
    };
    let mut r = get(me_at, &[("Authorization", &format!("Bearer {token}")), ("Accept", "application/json")]).await?;
    let v: Value = if r.status_code() == 200 { r.json().await? } else { Value::Null };
    let account = v["id"].as_str().map(str::to_string).or_else(|| v["id"].as_u64().map(|n| n.to_string())).unwrap_or_default();
    let name = v[if id == "github" { "login" } else { "username" }].as_str().unwrap_or("");
    if account.is_empty() || account.len() > 30 || !account.bytes().all(|b| b.is_ascii_digit()) { return stop(400, format!("{label} didn't say who you are. Try again.")) }
    Ok(Who { provider: id, account, name: cut(name, 60).into(), token })
}

pub enum Found { In(LogIn), New { ticket: String, name: String } }
pub async fn log_in_with(c: &Core, w: &Who) -> Res<Found> {
    #[derive(Deserialize)] struct Row { id: String, banned: i64, totp_on: i64 }
    let row: Option<Row> = q!(c, "SELECT u.id, u.banned, u.totp_on FROM logins l JOIN users u ON u.id = l.user_id WHERE l.provider = ? AND l.account = ?", w.provider, &w.account).one().await?;
    if let Some(r) = row { return Ok(Found::In(let_in(c, r.id, r.banned, r.totp_on).await?)) }
    let ticket = random_id(40);
    q!(c, "INSERT INTO newcomers (ticket_hash, provider, account, name, expires_at) VALUES (?,?,?,?,?)", sha256(&ticket), w.provider, &w.account, &w.name, minutes(30)).run().await?;
    // Their name there, as far as it fits here.
    let name: String = w.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(24).collect();
    let free = input::username(&name).is_ok() && q!(c, "SELECT 1 n FROM users WHERE username = ?", &name).count().await? == 0;
    Ok(Found::New { ticket, name: if free { name } else { String::new() } })
}
/// The first visit ends with a username. There's no password until they set one.
pub async fn finish(c: &Core, ticket: &str, name: &str) -> Res<(String, String)> {
    #[derive(Deserialize)] struct Row { provider: String, account: String, name: String }
    let t = sha256(ticket);
    let Some(r) = q!(c, "SELECT provider, account, name FROM newcomers WHERE ticket_hash = ? AND expires_at > ?", &t, now()).one::<Row>().await? else { return stop(401, "That took too long. Start again from the login page.") };
    input::username(name)?;
    let (id, code) = (new_id(), new_recovery());
    c.batch(vec![
        q!(c, "INSERT INTO users (id, username, password_hash, recovery_hash, created_at) VALUES (?,?,'',?,?)", &id, name, sha256(&code), now()),
        q!(c, "INSERT INTO logins (provider, account, user_id, name, created_at) VALUES (?,?,?,?,?)", &r.provider, &r.account, &id, &r.name, now()),
        q!(c, "DELETE FROM newcomers WHERE ticket_hash = ?", &t),
    ]).await.map_err(|e| taken(e, "That username is taken."))?;
    Ok((id, code))
}

pub async fn connect(c: &Core, u: &User, w: &Who) -> Res<()> {
    let label = provider(w.provider);
    let whose: Option<String> = q!(c, "SELECT user_id FROM logins WHERE provider = ? AND account = ?", w.provider, &w.account).value("user_id").await?;
    if whose.is_some_and(|x| x != u.id) { return stop(409, format!("That {label} account already logs in to another account here.")) }
    c.batch(vec![
        q!(c, "DELETE FROM logins WHERE user_id = ? AND provider = ?", &u.id, w.provider),
        q!(c, "INSERT INTO logins (provider, account, user_id, name, created_at) VALUES (?,?,?,?,?)", w.provider, &w.account, &u.id, &w.name, now()),
        notify(c, &u.id, "login", &format!("{label} can log in to your account now"), &format!("It's the {label} account {}. If this wasn't you, disconnect it and change your password.", w.name), "/settings/security")?,
    ]).await.map_err(|e| taken(e, "That account was just connected somewhere else."))?;
    Ok(())
}
/// Never the last way in.
pub async fn disconnect(c: &Core, u: &User, id: &str) -> Res<()> {
    let n = q!(c, "DELETE FROM logins WHERE user_id = ?1 AND provider = ?2 AND (EXISTS (SELECT 1 FROM users WHERE id = ?1 AND password_hash != '') OR EXISTS (SELECT 1 FROM logins WHERE user_id = ?1 AND provider != ?2))", &u.id, id).run().await?;
    if n == 0 { stop(400, "Set a password first, or you couldn't get back in.") } else { Ok(()) }
}
pub fn mine_query(c: &Core, user: &str) -> Res<Query> { Ok(q!(c, "SELECT provider, name, created_at FROM logins WHERE user_id = ? ORDER BY created_at", user)) }
/// What was put in the cookie when they left: the state, what they wanted, and where to go after.
pub struct Trip { pub state: String, pub why: String, pub next: String }
impl Trip {
    pub fn new(why: &str, next: &str) -> Trip { Trip { state: random_id(32), why: why.into(), next: next.into() } }
    pub fn pack(&self) -> String { format!("{}.{}.{}", self.state, self.why, enc(&self.next)) }
    pub fn check(cookie: &str, q: &Params) -> Res<Trip> {
        let mut p = cookie.splitn(3, '.');
        let t = Trip { state: p.next().unwrap_or("").into(), why: p.next().unwrap_or("").into(), next: dec(p.next().unwrap_or("")) };
        if t.state.len() == 32 && safe_eq(&t.state, q.get("state")) { Ok(t) } else { stop(400, "That login took too long or started somewhere else. Try again.") }
    }
}
