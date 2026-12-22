//! OAuth 2.1 for AI apps: register, ask the person, swap the code for a token. Only public clients with PKCE.
use crate::core::*;
use crate::q;
use fetch_core::model::Params;
use fetch_core::util::*;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub fn server_info(base: &str) -> Value {
    json!({ "issuer": base, "authorization_endpoint": format!("{base}/authorize"), "token_endpoint": format!("{base}/oauth/token"), "registration_endpoint": format!("{base}/oauth/register"), "revocation_endpoint": format!("{base}/oauth/revoke"),
        "response_types_supported": ["code"], "grant_types_supported": ["authorization_code", "refresh_token"], "code_challenge_methods_supported": ["S256"], "token_endpoint_auth_methods_supported": ["none"], "scopes_supported": ["drafts"] })
}
pub fn resource_info(base: &str) -> Value { json!({ "resource": format!("{base}/mcp"), "resource_name": "Fetch", "authorization_servers": [base], "scopes_supported": ["drafts"], "bearer_methods_supported": ["header"] }) }

/// What went wrong, in the words the standard asks for.
pub struct Refused(pub u16, pub &'static str, pub &'static str);

fn host(uri: &str) -> &str { uri.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or("") }
fn is_loopback(uri: &str) -> bool { uri.starts_with("http://") && matches!(host(uri).rsplit_once(':').map_or(host(uri), |x| x.0), "localhost" | "127.0.0.1" | "[::1]") }
fn usable(uri: &str) -> bool {
    let scheme = uri.split(':').next().unwrap_or("");
    let named = scheme.len() > 1 && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)) && !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "javascript" | "data" | "file" | "blob" | "vbscript" | "about");
    uri.len() <= 500 && !uri.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'<>\\#".contains(c)) && uri.contains("://")
        && ((uri.starts_with("https://") && !host(uri).is_empty() && !host(uri).contains('@')) || is_loopback(uri) || named)
}
/// Apps on your own computer pick a new port each time, which the standard allows.
fn same(known: &str, given: &str) -> bool {
    let no_port = |u: &str| { let h = host(u); u.replacen(h, h.rsplit_once(':').filter(|x| x.1.bytes().all(|b| b.is_ascii_digit())).map_or(h, |x| x.0), 1) };
    known == given || (is_loopback(known) && is_loopback(given) && no_port(known) == no_port(given))
}

pub async fn register(c: &Core, body: &Value) -> Res<std::result::Result<Value, Refused>> {
    let uris: Vec<String> = body["redirect_uris"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(str::to_string)).collect();
    if uris.is_empty() || uris.len() > 10 || !uris.iter().all(|u| usable(u)) { return Ok(Err(Refused(400, "invalid_redirect_uri", "Each redirect_uri has to be https, a local address, or the app's own scheme"))) }
    let name = cut(body["client_name"].as_str().unwrap_or("An app").trim(), 60).to_string();
    let id = random_id(24);
    q!(c, "INSERT INTO oauth_clients (id, name, redirects, created_at) VALUES (?,?,?,?)", &id, if name.is_empty() { "An app" } else { &name }, serde_json::to_string(&uris)?, now()).run().await?;
    Ok(Ok(json!({ "client_id": id, "client_id_issued_at": now() / 1000, "client_name": name, "redirect_uris": uris, "token_endpoint_auth_method": "none", "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"] })))
}

pub struct Ask { pub client: String, pub name: String, pub redirect: String, pub challenge: String, pub state: String }
/// Reads and checks what the app asked for. The form sends the same text back, so this runs again before anything is given out.
pub async fn ask(c: &Core, query: &str) -> Res<Ask> {
    let p = Params::parse(query);
    #[derive(Deserialize)] struct Row { name: String, redirects: String }
    let Some(r) = q!(c, "SELECT name, redirects FROM oauth_clients WHERE id = ?", p.get("client_id")).one::<Row>().await? else { return stop(400, "This app isn't registered here. Remove the connection in the app and add it again.") };
    let redirect = p.get("redirect_uri").to_string();
    if !json_list(&r.redirects).iter().any(|k| same(k, &redirect)) { return stop(400, "The app asked to go back to an address it didn't register. Don't continue, and tell its makers.") }
    if p.get("response_type") != "code" || p.get("code_challenge_method") != "S256" || p.get("code_challenge").len() != 43 { return stop(400, "The app's login request is out of date or incomplete. Update the app, then try again.") }
    let res = p.get("resource").trim_end_matches('/');
    if !res.is_empty() && res != c.base && res != format!("{}/mcp", c.base) { return stop(400, "The app asked for access to a different site.") }
    Ok(Ask { client: p.get("client_id").into(), name: r.name, redirect, challenge: p.get("code_challenge").into(), state: p.get("state").into() })
}
impl Ask {
    pub fn host(&self) -> String { let h = host(&self.redirect); if self.redirect.starts_with("http") { h.into() } else { format!("the {} app", self.redirect.split(':').next().unwrap_or("")) } }
    pub fn back(&self, base: &str, key: &str, value: &str) -> String {
        let mut u = format!("{}{}{key}={}&iss={}", self.redirect, if self.redirect.contains('?') { '&' } else { '?' }, enc(value), enc(base));
        if !self.state.is_empty() { u += &format!("&state={}", enc(&self.state)) }
        u
    }
}
pub async fn allow(c: &Core, a: &Ask, user: &str) -> Res<String> {
    let (grant, code) = (new_id(), random_id(40));
    c.batch(vec![
        q!(c, "INSERT INTO oauth_grants (id, user_id, client_id, name, created_at) VALUES (?,?,?,?,?)", &grant, user, &a.client, &a.name, now()),
        q!(c, "INSERT INTO oauth_codes (code_hash, grant_id, redirect_uri, challenge, expires_at) VALUES (?,?,?,?,?)", sha256(&code), &grant, &a.redirect, &a.challenge, minutes(5)),
    ]).await?;
    Ok(code)
}

async fn give(c: &Core, grant: &str) -> Res<Value> {
    let (access, refresh) = (random_id(43), random_id(48));
    c.batch(vec![
        q!(c, "INSERT INTO oauth_tokens (token_hash, grant_id, kind, expires_at) VALUES (?,?,'access',?)", sha256(&access), grant, minutes(60)),
        q!(c, "INSERT INTO oauth_tokens (token_hash, grant_id, kind, expires_at) VALUES (?,?,'refresh',?)", sha256(&refresh), grant, now() + 90 * DAY),
    ]).await?;
    Ok(json!({ "access_token": access, "token_type": "Bearer", "expires_in": 3600, "refresh_token": refresh, "scope": "drafts" }))
}

pub async fn token(c: &Core, f: &Params) -> Res<std::result::Result<Value, Refused>> {
    #[derive(Deserialize)] struct Row { grant_id: String, client_id: String, #[serde(default)] redirect_uri: String, #[serde(default)] challenge: String, #[serde(default)] used: i64, expires_at: i64 }
    let no = |m| Ok(Err(Refused(400, "invalid_grant", m)));
    match f.get("grant_type") {
        "authorization_code" => {
            let h = sha256(f.get("code"));
            let Some(r) = q!(c, "SELECT k.*, g.client_id FROM oauth_codes k JOIN oauth_grants g ON g.id = k.grant_id WHERE k.code_hash = ?", &h).one::<Row>().await? else { return no("Unknown code") };
            // A code that shows up twice was stolen, so the whole connection goes.
            if r.used == 1 || q!(c, "UPDATE oauth_codes SET used = 1 WHERE code_hash = ? AND used = 0", &h).run().await? == 0 { q!(c, "DELETE FROM oauth_grants WHERE id = ?", &r.grant_id).run().await?; return no("The code was already used") }
            if r.expires_at < now() || r.client_id != f.get("client_id") || r.redirect_uri != f.get("redirect_uri") { return no("The code is expired or belongs to something else") }
            if !safe_eq(&base64url(&Sha256::digest(f.get("code_verifier").as_bytes())), &r.challenge) { return no("The code_verifier doesn't match") }
            Ok(Ok(give(c, &r.grant_id).await?))
        }
        "refresh_token" => {
            let h = sha256(f.get("refresh_token"));
            let Some(r) = q!(c, "SELECT t.grant_id, t.expires_at, g.client_id FROM oauth_tokens t JOIN oauth_grants g ON g.id = t.grant_id WHERE t.token_hash = ? AND t.kind = 'refresh'", &h).one::<Row>().await? else { return no("Unknown refresh token") };
            if r.expires_at < now() || r.client_id != f.get("client_id") { return no("The refresh token is expired") }
            // Kept for a minute, in case the app didn't get the answer and asks again.
            q!(c, "UPDATE oauth_tokens SET expires_at = MIN(expires_at, ?) WHERE token_hash = ?", minutes(1), &h).run().await?;
            Ok(Ok(give(c, &r.grant_id).await?))
        }
        _ => Ok(Err(Refused(400, "unsupported_grant_type", "Use authorization_code or refresh_token"))),
    }
}
pub async fn revoke(c: &Core, token: &str) -> Res<()> { q!(c, "DELETE FROM oauth_grants WHERE id = (SELECT grant_id FROM oauth_tokens WHERE token_hash = ?)", sha256(token)).run().await?; Ok(()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redirects() {
        for u in ["https://claude.ai/api/mcp/auth_callback", "http://localhost:3000/cb", "http://127.0.0.1/cb", "cursor://anysphere.cursor/cb"] { assert!(usable(u), "{u}") }
        for u in ["http://evil.com/cb", "javascript://x", "data://x", "https://a@b.com", "https://x/#a", "http://localhost.evil.com/cb", "x", "https://"] { assert!(!usable(u), "{u}") }
        assert!(same("http://localhost/cb", "http://localhost:52341/cb") && same("http://127.0.0.1:1/cb", "http://127.0.0.1:2/cb"));
        for (a, b) in [("http://localhost/cb", "http://localhost:1/other"), ("https://a.com/cb", "https://a.com:444/cb"), ("https://a.com/cb", "https://a.com/cb2"), ("http://localhost/cb", "http://127.0.0.1/cb")] { assert!(!same(a, b), "{a} {b}") }
    }
}
