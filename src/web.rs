//! Every address on the site, and the cache in front of it.
use crate::auth::*;
use crate::core::*;
use crate::projects::*;
use crate::{admin, api, auto, depends, logins, mirrors, mail, oauth, orgs, q, remote};
use fetch_core::catalog::*;
use fetch_core::depends::{Pick, needed, typed};
use fetch_core::model::*;
use fetch_core::util::*;
use fetch_core::views::account::{self, Auth};
use fetch_core::views::ui::{Look, Meta, layout};
use fetch_core::views::{docs, manage, pages, project};
use fetch_core::views::orgs as teams;
use fetch_core::{Fail, input, markdown};
use maud::Markup;
use serde::Deserialize;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use worker::*;

const CSS: &str = env!("FETCH_CSS");
const JS: &str = env!("FETCH_JS");
/// How long a page for everyone counts as new, and how long it may still be shown while a newer one is made.
const FRESH: i64 = 45_000;
const STALE: i64 = 600_000;

/// One request, and who sent it.
pub struct Cx { pub core: Core, pub ctx: Option<Rc<Context>>, pub method: Method, pub path: String, pub raw_query: String, pub query: Params, headers: Headers, pub ip: String, user: Option<User>, cookies: RefCell<Vec<String>> }
impl Cx {
    pub fn header(&self, k: &str) -> String { self.headers.get(k).ok().flatten().unwrap_or_default() }
    pub fn seg(&self) -> Vec<&str> { self.path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect() }
    fn cookie(&self, name: &str) -> String { self.header("Cookie").split(';').filter_map(|c| c.trim().split_once('=')).find(|c| c.0 == name).map(|c| c.1.to_string()).unwrap_or_default() }
    fn session_cookie(&self) -> &'static str { if self.core.local() { "fetch_session" } else { "__Host-fetch" } }
    fn set_session(&self, token: &str, days: i64) { self.cookies.borrow_mut().push(format!("{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}", self.session_cookie(), days * 86_400, if self.core.local() { "" } else { "; Secure" })) }
    /// Remembers for ten minutes what someone wanted when they went off to log in somewhere else.
    fn trip_cookie(&self) -> &'static str { if self.core.local() { "fetch_trip" } else { "__Host-trip" } }
    fn set_trip(&self, v: &str) { self.cookies.borrow_mut().push(format!("{}={v}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}", self.trip_cookie(), if v.is_empty() { 0 } else { 600 }, if self.core.local() { "" } else { "; Secure" })) }
    /// Where visits are counted: the Umami script, its site id, and its origin for the security policy.
    fn stats(&self) -> Option<fetch_core::views::ui::Stats> {
        let get = |k: &str| self.core.env.var(k).map(|v| v.to_string()).ok().filter(|v| !v.is_empty());
        let (script, id) = (get("UMAMI_SCRIPT")?, get("UMAMI_ID")?);
        let origin = script.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        Some(fetch_core::views::ui::Stats { script, id, origin })
    }
    fn look(&self) -> Look { let t = self.cookie("theme"); Look { user: self.user.clone(), theme: if t == "dark" || t == "light" { t } else { "auto".into() }, base: self.core.base.clone(), sitekey: if self.core.local() { String::new() } else { self.core.env.var("TURNSTILE_SITEKEY").map(|v| v.to_string()).unwrap_or_default() }, css: CSS, js: JS, stats: if self.core.local() { None } else { self.stats() }, banner: crate::admin::site().banner, banner_tone: crate::admin::site().tone } }
    fn me(&self) -> Res<&User> { match &self.user { Some(u) => Ok(u), None => stop(401, "Log in first.") } }
    /// Someone who isn't logged in gets the same page as everyone else.
    fn everyone(&self) -> bool { self.method == Method::Get && self.cookie(self.session_cookie()).is_empty() && self.header("Authorization").is_empty() }
    fn later(&self, f: impl Future<Output = Res<()>> + 'static) { if let Some(c) = &self.ctx { c.wait_until(async move { if let Err(e) = f.await { console_error!("later: {e:?}") } }) } }
    /// app.js sends forms itself, so a mistake can be shown next to the form instead of on a new page.
    fn wants_json(&self) -> bool { self.path.starts_with("/api/") || self.path.starts_with("/upload/") || self.method == Method::Put || self.header("Accept").contains("application/json") || !self.header("X-Fetch").is_empty() }
}

pub fn content_length(cx: &Cx) -> Res<u64> { match cx.header("Content-Length").parse() { Ok(n) => Ok(n), Err(_) => stop(411, "The upload has to say how big the file is. Send it as a plain file, not as a stream.") } }
pub async fn body_bytes(cx: &Cx, req: &mut Request) -> Res<Vec<u8>> { if content_length(cx)? > MAX_IMAGE as u64 { return stop(413, "Images can be up to 4 MB.") } Ok(req.bytes().await?) }

/// The names differ: short on the site, spelled out in the API. The rest are the same in both.
pub fn read_search(q: &Params, kind: &str, [c, l, v, nc]: [&str; 4]) -> Search {
    let yes = |k: &str| matches!(q.get(k), "1" | "true" | "on");
    Search { q: cut(q.get("q"), 100).into(), kind: Kind::parse(kind), categories: q.all(c), loaders: q.all(l), games: q.all(v), license: q.get("license").into(), ai: q.get("ai").into(), side: q.get("side").into(), sort: q.get("sort").into(), page: q.get("page").parse::<i64>().unwrap_or(1).clamp(1, 10_000), limit: 0,
        without: q.all(nc), updated: q.get("updated").into(), stable: yes("stable"), source: yes("source"), typed: false }
}

// ---------------------------------------------------------------- answers

fn send(body: String, mime: &str, status: u16, more: &[(&str, &str)]) -> Res<Response> {
    let h = Headers::new();
    h.set("Content-Type", mime)?;
    for (k, v) in more { h.set(k, v)? }
    Ok(Response::ok(body)?.with_headers(h).with_status(status))
}
fn contents(o: &Object) -> Res<ResponseBody> { match o.body() { Some(b) => Ok(b.response_body()?), None => stop(404, "There's no file here.") } }
fn go(to: impl AsRef<str>, status: u16) -> Res<Response> { let h = Headers::new(); h.set("Location", to.as_ref())?; Ok(Response::empty()?.with_headers(h).with_status(status)) }
fn done(to: String) -> Res<Response> { go(to, 303) }
fn notice(m: &str) -> &'static str {
    match m {
        "saved" => "Saved.", "mirroring" => "On it. They come in over the next few minutes, two at a time.", "claimed" => "It's yours now.", "reading" => "On it. The files are read over the next few minutes.", "created" => "Draft created. Add a version and a description next.", "published" => "Published. It's public now.", "review" => "Sent for review. A moderator will look at it.", "withdrawn" => "It's private again.", "deleted" => "Deleted.",
        "reported" => "Thanks. A moderator will read your report.", "imported" => "Imported as a draft.", "linked" => "Your Modrinth account is linked.", "done" => "Done.", "discarded" => "Suggestions discarded.", "revoked" => "Disconnected.", "password" => "Password changed.", "listed" => "Your lists are saved.",
        "queued" => "On it. This takes a few seconds.", "invited" => "Invited. They'll see it in their notifications.", "joined" => "You're on the project now.", "left" => "Done. They're off the project.", "totp" => "Two-step login is on.", "nototp" => "Two-step login is off.", "handed" => "Handed over.", "formed" => "Your organization is ready. Invite someone, or move projects into it.", "inorg" => "You're in. Its projects are on this page now.", "synced" => "Saved. We look at GitHub within the hour.", "hooked" => "Connected. There's a test message in your channel.", "moved" => "Moved.", "sent" => "Sent.", "connected" => "Connected. You can log in with it now.", "mailsent" => "Sent. Press the link in that email within a day.", "mailok" => "Your email is confirmed.", "mailoff" => "Your address is removed.", "newpass" => "Your new password is saved. Log in with it.", _ => "",
    }
}
#[inline(never)]
fn page(cx: &Cx, status: u16, mut m: Meta, body: Markup) -> Res<Response> {
    if m.notice.is_empty() { m.notice = notice(cx.query.get("m")) }
    let mut look = cx.look();
    if m.secret { look.stats = None } // its address is a key, so nobody else gets to see it
    // Login pages take Turnstile and nothing else. Every other page may count the visit.
    let (script, more) = if m.turnstile { (" https://challenges.cloudflare.com".to_string(), "; frame-src https://challenges.cloudflare.com".to_string()) } else { look.stats.as_ref().map(|s| (format!(" {}", s.origin), String::new())).unwrap_or_default() };
    let connect = if m.turnstile { String::new() } else if m.asks.is_empty() { script.clone() } else { format!("{script} {}", m.asks) };
    let csp = format!("default-src 'none'; script-src 'self'{script}{more}; style-src 'self'; font-src 'self'; img-src 'self' https: data:; connect-src 'self'{connect}; manifest-src 'self'; base-uri 'none'; frame-ancestors 'none'");
    send(layout(&look, m, body), "text/html; charset=utf-8", status, &[("Content-Security-Policy", &csp), ("X-Frame-Options", "DENY"), ("Vary", "Cookie")])
}
fn failed(cx: &Cx, e: Oops) -> Res<Response> {
    let (status, msg) = match e { Oops::Said(Fail { status, msg }) => (status, msg), Oops::Bug(m) => { console_error!("{} {}: {m}", cx.method.to_string(), cx.path); (500, "It's our side, not yours. Try again in a moment.".into()) } };
    if cx.wants_json() { return send(json!({ "error": msg }).to_string(), "application/json", status, if status == 429 { &[("Retry-After", "60")] } else { &[] }) }
    if status == 401 && cx.method == Method::Get { return go(format!("/login?next={}", enc(&cx.path)), 302) }
    page(cx, status, Meta { title: if status == 404 { "Not found" } else { "Error" }, hidden: true, ..Default::default() }, pages::error_page(status, &msg))
}

// ---------------------------------------------------------------- the front door

pub async fn serve(mut req: Request, env: Env, ctx: Context) -> Result<Response> {
    let core = match Core::new(env) { Ok(c) => c, Err(e) => { console_error!("{e:?}"); return Response::error("Fetch isn't set up right.", 500) } };
    let url = req.url()?;
    let raw_query = url.query().unwrap_or("").to_string();
    let mut cx = Cx { core, ctx: Some(Rc::new(ctx)), method: req.method(), path: url.path().to_string(), query: Params::parse(&raw_query), raw_query, headers: req.headers().clone(), ip: req.headers().get("CF-Connecting-IP")?.unwrap_or("local".into()), user: None, cookies: RefCell::default() };
    let r = match cached(&mut cx, &mut req).await { Ok(r) => Ok(r), Err(e) => failed(&cx, e) };
    let mut r = match r { Ok(r) => r, Err(e) => { console_error!("{e:?}"); return Response::error("Something broke. Try again in a moment.", 500) } };
    let html = r.headers().get("Content-Type")?.is_some_and(|t| t.starts_with("text/html"));
    let h = r.headers_mut();
    for (k, v) in [("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "strict-origin-when-cross-origin"), ("Strict-Transport-Security", "max-age=31536000")] { h.set(k, v)? }
    if html { h.set("Cache-Control", "private, no-cache")? }
    if cx.path.starts_with("/api/v1") || cx.path.starts_with("/oauth/") || cx.path.starts_with("/.well-known/") || cx.path == "/mcp" { h.set("Access-Control-Allow-Origin", "*")?; h.set("Access-Control-Expose-Headers", "WWW-Authenticate, Retry-After")? }
    for c in cx.cookies.borrow().iter() { h.append("Set-Cookie", c)? }
    Ok(r)
}

/// Pages for everyone come out of the cache. One that's getting old is still sent at once, and a new one is made behind it.
async fn cached(cx: &mut Cx, req: &mut Request) -> Res<Response> {
    let first = cx.seg().first().map(|s| s.to_string()).unwrap_or_default();
    let is_api = cx.path.starts_with("/api/v1");
    let skip = matches!(first.as_str(), "login" | "signup" | "recover" | "forgot" | "mail" | "list" | "dl" | "media" | "made" | "upload" | "mcp" | "oauth" | "authorize" | "manage" | "settings" | "new" | "org" | "moderation" | "admin" | "notifications" | ".well-known") || cx.query.has("m") || (is_api && !matches!(cx.seg().get(2), Some(&"search" | &"project" | &"tags" | &"stats" | &"openapi.json")));
    if skip || !cx.everyone() { return apart(route(cx, Some(req))).await }
    if is_api && !cx.core.limit("RL_API", &cx.ip).await? { return stop(429, "Too many requests. Wait a minute, then go slower. A key raises the limit.") }
    let (theme, view) = (cx.cookie("theme"), cx.cookie("view"));
    let look = if is_api { String::new() } else { format!("{}{}{CSS}{JS}", if theme == "dark" || theme == "light" { &theme } else { "" }, if view == "list" { "list" } else { "" }) };
    let key = format!("{}{}?{}&__look={}", cx.core.base, cx.path, cx.raw_query, enc(&look));
    let cache = Cache::default();
    if let Some(mut hit) = cache.get(key.as_str(), false).await? {
        let born: i64 = hit.headers().get("X-Born")?.and_then(|b| b.parse().ok()).unwrap_or(0);
        if now() - born < STALE {
            if now() - born > FRESH && let Some(ctx) = &cx.ctx {
                let mut again = Cx { core: cx.core.clone(), ctx: None, method: Method::Get, path: cx.path.clone(), raw_query: cx.raw_query.clone(), query: cx.query.clone(), headers: Headers::new(), ip: "local".into(), user: None, cookies: RefCell::default() };
                again.headers.set("Cookie", &format!("theme={theme}; view={view}"))?;
                ctx.wait_until(async move { match apart(route(&mut again, None)).await { Ok(r) => { if let Err(e) = keep(&key, r).await { console_error!("cache: {e:?}") } } Err(Oops::Said(_)) => { let _ = Cache::default().delete(key.as_str(), false).await; } Err(e) => console_error!("again: {e:?}") } });
            }
            let h = Headers::new();
            for (k, v) in hit.headers().entries() { if !matches!(k.as_str(), "x-born" | "cache-control" | "age" | "cf-cache-status") { h.set(&k, &v)? } }
            h.set("X-Cache", "hit")?;
            return Ok(Response::from_bytes(hit.bytes().await?)?.with_headers(h));
        }
    }
    let mut r = apart(route(cx, Some(req))).await?;
    if r.status_code() == 200 { let copy = r.cloned()?; cx.later(async move { keep(&key, copy).await }) }
    Ok(r)
}
async fn keep(key: &str, r: Response) -> Res<()> {
    if r.status_code() != 200 { return Ok(()) }
    let mut r = r;
    let h = Headers::new();
    for (k, v) in r.headers().entries() { h.set(&k, &v)? }
    h.set("Cache-Control", &format!("public, max-age={}", STALE / 1000))?;
    h.set("X-Born", &now().to_string())?;
    h.delete("Vary")?;
    let body = r.bytes().await?;
    Cache::default().put(key, Response::from_bytes(body)?.with_headers(h)).await?;
    Ok(())
}

// ---------------------------------------------------------------- addresses

/// Keeps a page's code in a function of its own. Without this the compiler folds the whole site into one enormous function, and a
/// server that has just started has to compile all of it to answer the first request.
#[inline(never)]
pub fn apart<'a>(f: impl Future<Output = Res<Response>> + 'a) -> std::pin::Pin<Box<dyn Future<Output = Res<Response>> + 'a>> { std::hint::black_box(Box::pin(f)) }

async fn route(cx: &mut Cx, req: Option<&mut Request>) -> Res<Response> {
    let get = matches!(cx.method, Method::Get | Method::Head);
    let path = cx.path.clone();
    let seg: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let c = cx.core.clone();
    let mut blank = Request::new("https://fetch/", Method::Get)?;
    let req = req.unwrap_or(&mut blank);

    // Addresses for programs. They don't know about cookies.
    if cx.method == Method::Options { return send(String::new(), "text/plain", 204, &[("Access-Control-Allow-Methods", "GET, POST, PUT, PATCH, DELETE"), ("Access-Control-Allow-Headers", "Authorization, Content-Type, Accept, MCP-Protocol-Version, Mcp-Session-Id, Last-Event-ID"), ("Access-Control-Max-Age", "86400")]) }
    match seg.as_slice() {
        ["api", "v1", ..] => return apart(api::handle(cx, req)).await,
        ["mcp"] => return apart(mcp(cx, req)).await,
        [".well-known", "oauth-protected-resource", ..] => return api::json(200, &oauth::resource_info(&c.base)),
        [".well-known", "oauth-authorization-server", ..] | [".well-known", "openid-configuration"] => return api::json(200, &oauth::server_info(&c.base)),
        ["oauth", what] if cx.method == Method::Post => {
            if !c.limit("RL_AUTH", &format!("oauth:{}", cx.ip)).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
            let body = req.text().await?;
            let r = match *what { "register" => match serde_json::from_str(&body) { Ok(v) => oauth::register(&c, &v).await?, Err(_) => Err(oauth::Refused(400, "invalid_client_metadata", "Send JSON")) }, "token" => oauth::token(&c, &Params::parse(&body)).await?, "revoke" => { oauth::revoke(&c, Params::parse(&body).get("token")).await?; Ok(json!({})) } _ => return stop(404, "There's nothing here.") };
            return match r { Ok(v) => { let r = api::json(if *what == "register" { 201 } else { 200 }, &v)?; r.headers().set("Cache-Control", "no-store")?; Ok(r) } Err(oauth::Refused(s, e, d)) => api::json(s, &json!({ "error": e, "error_description": d })) };
        }
        ["media", key] if get && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') => {
            let Some(o) = c.files()?.get(format!("media/{key}")).execute().await? else { return send("Not found".into(), "text/plain", 404, &[]) };
            let h = Headers::new();
            h.set("Content-Type", &o.http_metadata().content_type.unwrap_or("application/octet-stream".into()))?;
            h.set("ETag", &o.http_etag())?;
            h.set("Cache-Control", "public, max-age=31536000, immutable")?;
            h.set("Access-Control-Allow-Origin", "*")?;
            return Ok(Response::from_body(contents(&o)?)?.with_headers(h));
        }
        ["made", name] if get => return match fetch_core::made::draw(name) { Some(s) => send(s, "image/svg+xml", 200, &[("Cache-Control", "public, max-age=31536000, immutable"), ("Access-Control-Allow-Origin", "*")]), None => send("Not found".into(), "text/plain", 404, &[]) },
        ["upload", token] if cx.method == Method::Put => return apart(upload_link(cx, req, token)).await,
        ["badge", slug, what] if get => return apart(badge(&c, slug, what.trim_end_matches(".svg"))).await,
        ["robots.txt"] => return send(format!("User-agent: *\nAllow: /\n{}\nSitemap: {}/sitemap.xml\n", ["/manage", "/settings", "/admin", "/moderation", "/new", "/claim", "/import", "/lists", "/following", "/notifications", "/org/", "/dl/", "/upload/", "/api/v1/", "/mcp", "/oauth/", "/authorize", "/search?", "/*?*sort=", "/*?*page="].iter().map(|p| format!("Disallow: {p}")).collect::<Vec<_>>().join("\n"), c.base), "text/plain", 200, &[]),
        ["llms.txt"] => return send(format!("# Fetch\n\n> Free Minecraft plugins, mods, modpacks, resource packs, datapacks and shaders. AI-made work is welcome and always labelled.\n\n- MCP server (search, and make drafts for a person to publish): {0}/mcp\n- JSON API: {0}/api, as OpenAPI: {0}/api/v1/openapi.json\n- How to connect: {0}/connect\n- Rules: {0}/rules\n", c.base), "text/plain; charset=utf-8", 200, &[]),
        ["opensearch.xml"] => return send(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><OpenSearchDescription xmlns=\"http://a9.com/-/spec/opensearch/1.1/\"><ShortName>Fetch</ShortName><Description>Free Minecraft plugins, mods and packs</Description><Image height=\"16\" width=\"16\" type=\"image/svg+xml\">{0}/favicon.svg</Image><Url type=\"text/html\" template=\"{0}/search?q={{searchTerms}}\"/></OpenSearchDescription>", c.base), "application/opensearchdescription+xml", 200, &[]),
        ["sitemap.xml"] => return apart(sitemap(&c)).await,
        [k, slug, "feed.xml"] if get && Kind::parse(k).is_some() => return apart(feed(&c, slug)).await,
        _ => {}
    }

    // Everything below is for people. Browsers always send Origin with these requests, so a mismatch or a missing one is not our own page.
    // Mail programs press "unsubscribe" themselves, from their own servers. The key in the address is the permission.
    if let ["mail", "stop", id, key] = seg.as_slice() && cx.method == Method::Post { if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") } mail::stop_news(&c, id, key).await?; return page(cx, 200, Meta { title: "Emails are off", hidden: true, secret: true, ..Default::default() }, account::mailed("stopped", "")) }
    if !get && cx.header("Origin") != c.base { return stop(403, "That request didn't come from this site. Reload the page and try again.") }
    let token = cx.cookie(cx.session_cookie());
    if !token.is_empty() { cx.user = from_session(&c, &token).await? }
    admin::refresh(&c).await?;
    if get { return apart(people(cx, &seg)).await }
    if !matches!(seg.first(), Some(&"login" | &"signup" | &"recover" | &"forgot" | &"mail")) { c.limit_write(&cx.me()?.id).await? }
    if cx.method == Method::Put { return apart(put(cx, req, &seg)).await }
    if seg == ["preview"] { return send(markdown::render(cut(&req.text().await?, 60_000)), "text/html; charset=utf-8", 200, &[]) }
    let form = Params::parse(&req.text().await?);
    apart(post(cx, &seg, &form)).await
}

async fn mcp(cx: &Cx, req: &mut Request) -> Res<Response> {
    let c = &cx.core;
    let auth = cx.header("Authorization");
    let who = from_key(c, auth.strip_prefix("Bearer ").unwrap_or("")).await?.filter(|k| k.may("drafts"));
    let Some(who) = who else {
        let r = api::json(401, &json!({ "error": "invalid_token", "error_description": "Log in to use this server" }))?;
        r.headers().set("WWW-Authenticate", &format!("Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\", scope=\"drafts\"{}", c.base, if auth.is_empty() { "" } else { ", error=\"invalid_token\"" }))?;
        return Ok(r);
    };
    if cx.method != Method::Post { return send(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32000, "message": "This server only answers POST" } }).to_string(), "application/json", 405, &[("Allow", "POST")]) }
    if content_length(cx).unwrap_or(0) > 14 << 20 { return stop(413, "That's over 14 MB. Use create_upload_link.") }
    let mut init = RequestInit::new();
    let h = Headers::new();
    h.set("X-User", &who.user.id)?;
    init.with_method(Method::Post).with_headers(h).with_body(Some(js_sys::Uint8Array::from(&req.bytes().await?[..]).into()));
    let mut r = c.heavy(&format!("mcp-{}", who.user.id), "mcp", init).await?;
    let (status, body) = (r.status_code(), r.text().await?);
    if status >= 500 { return Err(Oops::Bug(body)) }
    send(body, "application/json", status, &[])
}

/// One-time upload links made for an AI. The link itself is the permission, so there's no cookie or origin check.
async fn upload_link(cx: &Cx, req: &mut Request, token: &str) -> Res<Response> {
    let c = &cx.core;
    let gone = "This upload link has expired or was already used. Ask for a new one.";
    let Some(t) = take_upload(c, token).await? else { return stop(404, gone) };
    let Some(u) = user_by_id(c, &t.user_id).await? else { return stop(404, gone) };
    c.limit_write(&u.id).await?;
    if t.kind == "file" {
        let (p, v) = own_version(c, &t.target_id, &u).await?;
        let r = api::upload(cx, req, &p, &v, cx.query.get("name")).await?;
        return api::json(200, &json!({ "ok": r.verdict != "blocked", "check": r.verdict, "findings": r.findings, "detected": r.detected }));
    }
    let p = own_project(c, &t.target_id, &u).await?;
    let data = body_bytes(cx, req).await?;
    if t.kind == "icon" { set_icon(c, &p, data, Via::Mcp).await? } else { add_shot(c, &p, data, cx.query.get("title"), Via::Mcp).await? }
    api::json(200, &json!({ "ok": true }))
}

async fn badge(c: &Core, slug: &str, what: &str) -> Res<Response> {
    let p = get_project(c, slug, None).await?;
    let (label, value) = match what {
        "downloads" => ("downloads", count(p.downloads)), "follows" => ("followers", count(p.follows)),
        "version" => ("version", versions(c, &p, None).await?.first().map_or("none yet".into(), |v| v.number.clone())),
        "game" => ("minecraft", compact(&tags_of(c, &p).await?.game, &games(c).await?).join(", ")),
        _ => return stop(404, "Badges are downloads, follows, version and game."),
    };
    send(manage::badge(label, &value), "image/svg+xml", 200, &[("Cache-Control", "public, max-age=600"), ("Access-Control-Allow-Origin", "*")])
}
async fn feed(c: &Core, slug: &str) -> Res<Response> {
    let p = get_project(c, slug, None).await?;
    let at = format!("{}{}", c.base, p.url());
    let items: String = versions(c, &p, None).await?.iter().take(30).map(|v| format!("<entry><id>{at}/version/{0}</id><title>{1} {2}</title><updated>{3}</updated><link href=\"{at}/version/{0}\"/><content type=\"html\">{4}</content></entry>", v.id, xml(&p.title), xml(&v.number), iso(v.when()), xml(&markdown::render(&v.changelog)))).collect();
    send(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><feed xmlns=\"http://www.w3.org/2005/Atom\"><id>{at}</id><title>{}</title><updated>{}</updated><author><name>{}</name></author><link href=\"{at}\"/><link rel=\"self\" href=\"{at}/feed.xml\"/>{items}</feed>", xml(&p.title), iso(p.updated_at), xml(if p.mirror.is_empty() { &p.owner } else { &p.made_by })), "application/atom+xml; charset=utf-8", 200, &[])
}
async fn sitemap(c: &Core) -> Res<Response> {
    #[derive(Deserialize)] struct P { kind: Kind, slug: String, updated_at: i64 }
    #[derive(Deserialize)] struct U { username: String, updated_at: i64 }
    #[derive(Deserialize)] struct L { id: String, updated_at: i64 }
    #[derive(Deserialize)] struct T { kind: Kind, value: String, updated_at: i64 }
    let r = c.batch(vec![
        q!(c, "SELECT kind, slug, updated_at FROM projects WHERE status = 'published' ORDER BY updated_at DESC LIMIT 30000"),
        q!(c, "SELECT u.username, max(p.updated_at) AS updated_at FROM users u JOIN projects p ON p.owner_id = u.id AND p.status = 'published' WHERE u.banned = 0 GROUP BY u.id ORDER BY updated_at DESC LIMIT 10000"),
        q!(c, "SELECT c.id, c.updated_at FROM collections c WHERE c.public = 1 AND EXISTS (SELECT 1 FROM collection_items i JOIN projects p ON p.id = i.project_id AND p.status = 'published' WHERE i.collection_id = c.id) LIMIT 5000"),
        q!(c, "SELECT p.kind, t.kind || ':' || t.value AS value, max(p.updated_at) AS updated_at FROM project_tags t JOIN projects p ON p.id = t.project_id AND p.status = 'published' WHERE t.kind IN ('category', 'loader') GROUP BY p.kind, t.kind, t.value"),
    ]).await?;
    let (projects, people, lists, tags): (Vec<P>, Vec<U>, Vec<L>, Vec<T>) = (r[0].results()?, r[1].results()?, r[2].results()?, r[3].results()?);
    let url = |loc: &str, when: Option<i64>, pri: &str| format!("<url><loc>{}{}</loc>{}<priority>{pri}</priority></url>", c.base, loc.replace('&', "&amp;"), when.map(|t| format!("<lastmod>{}</lastmod>", iso(t))).unwrap_or_default());
    let newest = |k: Kind| projects.iter().filter(|p| p.kind == k).map(|p| p.updated_at).max();
    let mut out = String::new();
    out += &url("/", projects.first().map(|p| p.updated_at), "1.0");
    for k in KINDS { out += &url(k.path(), newest(k), "0.9") }
    for t in &tags {
        let (what, id) = t.value.split_once(':').unwrap_or(("", ""));
        let ok = if what == "category" { t.kind.category(id).is_some() } else { t.kind.loaders().contains(&id) };
        if ok { out += &url(&format!("{}?{}={}", t.kind.path(), if what == "category" { "c" } else { "l" }, enc(id)), Some(t.updated_at), "0.7") }
    }
    for p in &projects { out += &url(&format!("/{}/{}", p.kind.id(), p.slug), Some(p.updated_at), "0.8") }
    for u in &people { out += &url(&format!("/user/{}", enc(&u.username)), Some(u.updated_at), "0.5") }
    for l in &lists { out += &url(&format!("/list/{}", l.id), Some(l.updated_at), "0.4") }
    for x in ["/check", "/connect", "/api", "/rules", "/privacy"] { out += &url(x, None, "0.5") }
    send(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{out}</urlset>"), "application/xml", 200, &[("Cache-Control", "public, max-age=3600")])
}

const HOME_ABOUT: &str = "Free Minecraft plugins, mods, modpacks, resource packs, datapacks and shaders. Search by version and loader, check your server for updates, and see where AI was used.";

/// Home, then each step to this page, for search results that show where a page sits.
fn crumbs(trail: &[(&str, String)]) -> serde_json::Value {
    json!({ "@type": "BreadcrumbList", "itemListElement": trail.iter().enumerate().map(|(n, (name, url))| json!({ "@type": "ListItem", "position": n + 1, "name": name, "item": url })).collect::<Vec<_>>() })
}
/// A project's title, description and canonical address. The title says what it is and what it runs on, because that's what people search for.
fn seo(p: &Project, version: Option<&Version>, t: &Tags, known: &[String], tab: project::Tab) -> (String, String, String) {
    let kind = p.kind.one().to_lowercase();
    let newest = compact(&t.game, known).into_iter().next().map(|g| g.split('–').next_back().unwrap_or(&g).to_string());
    let on: Vec<String> = t.loader.iter().take(1).map(|l| loader(l).to_string()).chain(newest).collect();
    let mut title = match version { Some(v) => format!("{} {}", p.title, v.number), None if on.is_empty() => format!("{}: Minecraft {kind}", p.title), None => format!("{}: Minecraft {kind} for {}", p.title, on.join(" ")) };
    if title.chars().count() > 62 && version.is_none() { title = format!("{}: Minecraft {kind}", p.title) }
    let works = fetch_core::views::ui::works_text(&t.loader, &t.game, known, 3);
    let mut about = p.summary.trim().to_string();
    if !about.ends_with(['.', '!', '?']) && !about.is_empty() { about.push('.') }
    if let Some(v) = version { about = format!("{} {} for Minecraft. {about}", p.title, v.number) }
    if about.chars().count() < 120 && !works.is_empty() { about = format!("{about} A free Minecraft {kind} for {works}.").trim().to_string() }
    let path = match (tab, version) { (project::Tab::One, Some(v)) => format!("{}/version/{}", p.url(), v.id), _ => p.url() };
    (title, about, path)
}

// ---------------------------------------------------------------- pages

async fn people(cx: &mut Cx, seg: &[&str]) -> Res<Response> {
    let c = cx.core.clone();
    let user = cx.user.clone();
    let u = user.as_ref();
    let q = cx.query.clone();
    let private = matches!(seg.first(), Some(&"new" | &"claim" | &"import" | &"lists" | &"notifications" | &"manage" | &"settings" | &"following" | &"org"));
    if private && u.is_none() { return go(format!("/login?next={}", enc(&cx.path)), 302) }
    if matches!(seg.first(), Some(&"moderation" | &"admin")) && !u.is_some_and(User::is_mod) { return stop(404, "There's nothing here.") }

    match seg {
        [] => apart(home(cx)).await,
        [k] if Kind::from_path(&cx.path).is_some() || *k == "search" => apart(async {
            let kind = Kind::from_path(&cx.path);
            let mut s = read_search(&q, kind.map_or(q.get("type"), |k| k.id()), ["c", "l", "v", "nc"]);
            s.typed = kind.is_none() && s.kind.is_some();
            let (hits, known) = (search(&c, &s, true).await?, games(&c).await?);
            let t = tags(&c, &hits.list).await?;
            // The plain page of a kind, and the page of one category or loader, are for search engines. Any other filter or a search isn't.
            let f = pages::focus(&s);
            let plain = cx.raw_query.is_empty() && kind.is_some();
            let (title, about, path) = match (&f, kind) {
                (Some(f), _) => (f.title.clone(), f.about.clone(), f.path.clone()),
                (None, Some(k)) if plain => (format!("Minecraft {}", k.many().to_lowercase()), format!("Free Minecraft {}. {}", k.many().to_lowercase(), k.about()), cx.path.clone()),
                (None, Some(k)) => (k.many().to_string(), k.about().to_string(), String::new()),
                (None, None) => ("Search".into(), String::new(), String::new()),
            };
            let data = (!path.is_empty()).then(|| {
                let k = kind.unwrap_or(Kind::Plugin);
                let mut trail = vec![("Fetch", format!("{}/", c.base)), (k.many(), format!("{}{}", c.base, k.path()))];
                if let Some(f) = &f { trail.push((&f.heading, format!("{}{}", c.base, f.path))) }
                json!({ "@context": "https://schema.org", "@graph": [
                    { "@type": "CollectionPage", "name": f.as_ref().map_or(k.many(), |f| &f.heading), "description": about, "url": format!("{}{}", c.base, path), "isPartOf": { "@id": format!("{}/#site", c.base) },
                      "mainEntity": { "@type": "ItemList", "numberOfItems": hits.total, "itemListElement": hits.list.iter().take(20).enumerate().map(|(n, p)| json!({ "@type": "ListItem", "position": n + 1, "url": format!("{}{}", c.base, p.url()), "name": p.title })).collect::<Vec<_>>() } },
                    crumbs(&trail),
                ] }).to_string()
            });
            page(cx, 200, Meta { title: &title, about: &about, current: kind.map_or("", |k| k.id()), path: &path, hidden: hits.total == 0, data, ..Default::default() }, pages::discover(&s, &hits, &t, &known, cx.cookie("view") != "list"))
        }).await,
        [k, slug, rest @ ..] if Kind::parse(k).is_some() => apart(show_project(cx, k, slug, rest)).await,
        ["user", name] => apart(async {
            let Some(w) = user_row(&c, "u.username = ? AND u.banned = 0", name)?.one::<User>().await? else { return stop(404, "There's nobody here with that name.") };
            // For an organization: who's in it. For a person: what they're in.
            let (people, groups): (Vec<Member>, Vec<Org>) = if w.org == 1 { (orgs::people_query(&c, &w.id)?.all().await?, vec![]) } else { (vec![], orgs::mine(&c, &w.id).await?) };
            let me = u.is_some_and(|u| u.id == w.id || people.iter().any(|m| m.user_id == u.id && m.accepted == 1));
            let list = projects_of(&c, &w.id, false).await?;
            let (t, lists, known) = (tags(&c, &list).await?, lists_query(&c, &w.id, me, "")?.all().await?, games(&c).await?);
            let public: Vec<&Project> = list.iter().filter(|p| p.public()).collect();
            let about = if !w.bio.is_empty() { cut(&w.bio, 300).to_string() } else if public.is_empty() { format!("{} on Fetch.", w.username) } else {
                format!("Minecraft projects by {}: {}{}.", w.username, public.iter().take(5).map(|p| p.title.as_str()).collect::<Vec<_>>().join(", "), if public.len() > 5 { format!(" and {} more", public.len() - 5) } else { String::new() })
            };
            let data = json!({ "@context": "https://schema.org", "@type": "ProfilePage", "url": format!("{}{}", c.base, cx.path), "mainEntity": {
                "@type": if w.org == 1 { "Organization" } else { "Person" }, "name": w.username, "url": format!("{}{}", c.base, cx.path), "description": about,
                "image": w.avatar_key.as_ref().map(|k| format!("{}/{k}", c.base)), "interactionStatistic": { "@type": "InteractionCounter", "interactionType": "https://schema.org/WriteAction", "userInteractionCount": public.len() } } }).to_string();
            // Someone with nothing public yet isn't worth a search result.
            page(cx, 200, Meta { title: &format!("{}: Minecraft projects", w.username), path: &cx.path, about: &about, hidden: public.is_empty(), og: "profile", image: w.avatar_key.as_ref().map(|k| format!("/{k}")), data: Some(data), ..Default::default() }, pages::user_page(&w, &list, &lists, &t, &known, &people, &groups, me))
        }).await,
        ["list", id] => apart(async {
            let l = get_list(&c, id, u).await?;
            let list = list_projects(&c, &l.id).await?;
            let (t, known) = (tags(&c, &list).await?, games(&c).await?);
            let about = if l.about.is_empty() { format!("A list of {} Minecraft projects by {}.", list.len(), l.owner) } else { l.about.clone() };
            page(cx, 200, Meta { title: &l.name, about: &about, path: &cx.path, hidden: l.public == 0 || list.is_empty(), ..Default::default() }, pages::list_page(&l, &list, &t, &known, u.is_some_and(|u| u.id == l.owner_id)))
        }).await,
        ["check"] => page(cx, 200, Meta { title: "What's outdated on your server?", about: "Drop your Minecraft server's plugins or mods folder and see which files have a newer version. The files never leave your computer.", path: "/check", asks: "https://api.modrinth.com", ..Default::default() }, teams::check_page(&games(&c).await?)),
        ["org", name] => apart(async {
            let me = cx.me()?;
            let o = orgs::get(&c, name, me).await?;
            page(cx, 200, Meta { title: &o.username, hidden: true, ..Default::default() }, teams::edit(&o, &orgs::people_query(&c, &o.id)?.all::<Member>().await?, me))
        }).await,
        ["connect"] => page(cx, 200, Meta { title: "Connect your AI", path: "/connect", current: "connect", ..Default::default() }, docs::connect(&c.base, u)),
        ["rules"] => page(cx, 200, Meta { title: "Rules", path: "/rules", ..Default::default() }, docs::rules()),
        ["privacy"] => page(cx, 200, Meta { title: "Privacy", path: "/privacy", ..Default::default() }, docs::privacy(cx.core.env.var("SELF_HOSTED").is_ok())),
        ["api"] => page(cx, 200, Meta { title: "API", path: "/api", about: "A free JSON API for Minecraft plugins, mods and packs. Search, check files for updates, and release from your own scripts.", ..Default::default() }, docs::api(&c.base, u.is_some())),

        [m @ ("login" | "signup" | "recover")] => apart(async {
            if u.is_some() { return go(input::next(q.get("next")), 302) }
            auth_page(cx, mode(m), "", "", 200)
        }).await,
        ["login", id] => {
            if u.is_some() { return go(input::next(q.get("next")), 302) }
            let t = logins::Trip::new("in", input::next(q.get("next")));
            let to = logins::start(&c, id, &t.state)?;
            cx.set_trip(&t.pack());
            go(to, 302)
        }
        ["login", id, "back"] => match apart(came_back(cx, id)).await { Err(Oops::Said(e)) if u.is_none() => auth_page(cx, Auth::Login, "", &e.msg, e.status), r => r },
        ["forgot"] if mail::on(&c) => page(cx, 200, Meta { title: "Forgot your password?", hidden: true, turnstile: !c.local(), ..Default::default() }, account::forgot(&cx.look().sitekey, q.get("m") == "sent")),
        ["mail", "stop", _, _] => page(cx, 200, Meta { title: "Turn off emails?", hidden: true, secret: true, ..Default::default() }, account::mailed("stop", "")),
        ["mail", kind @ ("confirm" | "reset"), token] => apart(async { let l = mail::look(&c, kind, token).await?; mail_page(cx, kind, &l, "", 200) }).await,
        ["authorize"] => apart(async {
            let Some(u) = u else { return go(format!("/login?next={}", enc(&format!("/authorize?{}", cx.raw_query))), 302) };
            let a = oauth::ask(&c, &cx.raw_query).await?;
            page(cx, 200, Meta { title: "Allow access", hidden: true, ..Default::default() }, account::authorize(&a.name, &a.host(), &cx.raw_query, u))
        }).await,

        ["new"] => page(cx, 200, Meta { title: "New project", ..Default::default() }, manage::new_project(Kind::parse(q.get("type")), &orgs::mine(&c, &cx.me()?.id).await?, q.get("org"))),
        ["claim", id] => apart(async {
            let (p, m) = mirrors::claimable(&c, id).await?;
            page(cx, 200, Meta { title: &format!("Claim {}", p.title), hidden: true, ..Default::default() }, manage::claim(&p, &m.repo, &mirrors::code(&p, cx.me()?), logins::on(&c).contains(&"github")))
        }).await,
        ["import"] => page(cx, 200, Meta { title: "Import from GitHub", ..Default::default() }, manage::import(&remote::jobs(&c, &cx.me()?.id).await?)),
        ["lists"] => page(cx, 200, Meta { title: "Your lists", ..Default::default() }, pages::lists(&lists_query(&c, &cx.me()?.id, true, "")?.all::<Collection>().await?)),
        ["following"] => apart(async {
            let list: Vec<Project> = q!(c, format!("SELECT {CARD} FROM follows f JOIN projects p ON p.id = f.project_id JOIN users u ON u.id = p.owner_id WHERE f.user_id = ? AND p.status = 'published' ORDER BY p.updated_at DESC LIMIT 90"), &cx.me()?.id).all().await?;
            let (t, known) = (tags(&c, &list).await?, games(&c).await?);
            page(cx, 200, Meta { title: "Following", ..Default::default() }, pages::following(&list, &t, &known))
        }).await,
        ["notifications"] => apart(async {
            let me = cx.me()?.id.clone();
            let list = notes(&c, &me).await?;
            let (newest, core) = (list.first().map_or(0, |n| n.created_at), c.clone());
            cx.later(async move { q!(core, "UPDATE notifications SET seen = 1 WHERE user_id = ? AND seen = 0 AND created_at <= ?", me, newest).run().await?; Ok(()) });
            page(cx, 200, Meta { title: "Notifications", ..Default::default() }, pages::notifications(&list))
        }).await,
        ["settings"] => apart(settings(cx, "", None, None)).await,
        ["settings", "tokens"] => go("/settings/keys", 302),
        ["settings", "totp"] => go("/settings/security", 302),
        ["settings", tab] if !tab.is_empty() => apart(settings(cx, tab, None, None)).await,

        ["manage"] => apart(async {
            let me = cx.me()?;
            let list = projects_of(&c, &me.id, true).await?;
            let ids = serde_json::to_string(&list.iter().map(|p| &p.id).collect::<Vec<_>>())?;
            let days = fill_days(days_query(&c, "IN (SELECT value FROM json_each(?))", &ids)?.all().await?);
            page(cx, 200, Meta { title: "Your projects", ..Default::default() }, manage::dashboard(&list, &days, &orgs::mine(&c, &me.id).await?, me))
        }).await,
        ["manage", id] => apart(async {
            let me = cx.me()?;
            let p = own_project(&c, id, me).await?;
            let r = c.batch(vec![versions_query(&c, &p.id, true)?, shots_query(&c, &p.id)?, tags_query(&c, &[&p.id])?, days_query(&c, "= ?", &p.id)?, members_query(&c, &p.id)?, auto::auto_query(&c, &p.id)?, messages_query(&c, &p.id)?]).await?;
            let own = r[5].results::<Auto>()?.into_iter().next().unwrap_or_default();
            let t = tag_map(r[2].results()?).remove(&p.id).unwrap_or_default();
            page(cx, 200, Meta { title: &format!("Edit {}", p.title), ..Default::default() }, manage::manage(manage::Manage { p: &p, versions: &r[0].results::<Version>()?, shots: &r[1].results::<Shot>()?, tags: &t, days: &fill_days(r[3].results()?), members: &r[4].results::<Member>()?, auto: &own, messages: &in_order(r[6].results()?), user: me, base: &c.base }))
        }).await,
        ["manage", id, "versions", "new"] => apart(async { let p = own_project(&c, id, cx.me()?).await?; page(cx, 200, Meta { title: "New version", ..Default::default() }, manage::version_form(&p, None, &games(&c).await?, &c.base)) }).await,
        ["manage", id, "versions", vid] => apart(async { let (p, v) = in_project(cx, id, vid).await?; page(cx, 200, Meta { title: &format!("{} {}", p.title, v.number), ..Default::default() }, manage::version_form(&p, Some(&v), &games(&c).await?, &c.base)) }).await,

        ["moderation"] => go("/admin/review", 302),
        ["admin", rest @ ..] => apart(async {
            match admin::view(&c, cx.me()?, &q, rest).await? {
                admin::Shown::Page(title, body) => page(cx, 200, Meta { title: &title, hidden: true, ..Default::default() }, body),
                admin::Shown::Go(to) => go(to, 302),
            }
        }).await,
        ["moderation", id] => apart(async {
            let p = with_html(&c, get_project(&c, id, u).await?).await?;
            let v = versions(&c, &p, u).await?;
            let Some(owner) = user_row(&c, "u.id = ?", &p.owner_id)?.one::<User>().await? else { return stop(404, "The author is gone.") };
            let me = cx.me()?;
            let body = account::review(&p, &v, &in_order(messages_query(&c, &p.id)?.all().await?), p.body_html.as_deref().unwrap_or(""), &owner, me.role == "admin");
            page(cx, 200, Meta { title: &format!("Review {}", p.title), hidden: true, ..Default::default() }, admin::framed(&c, me, "review", body).await?)
        }).await,
        ["dl", vid, _] => apart(async {
            let v = get_version(&c, vid).await?;
            let p = get_project(&c, &v.project_id, u).await?;
            let Some(key) = v.r2_key.as_ref().filter(|_| v.public() || can_edit(&p, u)) else { return stop(404, "There's no file here.") };
            let Some(o) = c.files()?.get(key).execute().await? else { return stop(404, "There's no file here.") };
            if v.public() && p.public() { let (core, v, ip) = (c.clone(), v.clone(), cx.ip.clone()); cx.later(async move { count_download(&core, &v, &ip).await }) }
            let h = Headers::new();
            for (k, x) in [("Content-Type", if p.kind.is_jar() { "application/java-archive" } else { "application/zip" }), ("Content-Length", &o.size().to_string()), ("ETag", &o.http_etag()), ("Content-Disposition", &format!("attachment; filename=\"{}\"", v.file_name.as_deref().unwrap_or("file").replace('"', ""))), ("Cache-Control", "private, no-store"), ("Access-Control-Allow-Origin", "*")] { h.set(k, x)? }
            Ok(Response::from_body(contents(&o)?)?.with_headers(h))
        }).await,
        _ => stop(404, "The page may have moved, or the link is wrong."),
    }
}

async fn home(cx: &Cx) -> Res<Response> {
    let c = &cx.core;
    let list = |order: &str, n: u8| Ok::<_, Oops>(q!(c, format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.status = 'published' {order} LIMIT {n}")));
    let r = c.batch(vec![list("ORDER BY p.downloads DESC, p.id", 9)?, list("ORDER BY p.updated_at DESC", 7)?, list("AND p.trend > 0 ORDER BY p.trend DESC, p.downloads DESC", 4)?, list("ORDER BY p.downloads DESC, p.updated_at DESC", 23)?]).await?;
    let (top, new, trending): (Vec<Project>, Vec<Project>, Vec<Project>) = (r[0].results()?, r[1].results()?, r[2].results()?);
    let chest: Vec<Project> = r[3].results()?;
    let (known, n) = (games(c).await?, counts(c).await?);
    let lead = top.first();
    let ids: Vec<&str> = top.iter().chain(&trending).map(|p| &p.id[..]).collect();
    let r = c.batch(vec![tags_query(c, &ids)?, versions_query(c, lead.map_or("", |p| &p.id), false)?]).await?;
    let v: Vec<Version> = r[1].results()?;
    let fresh: Vec<Project> = new.iter().filter(|p| lead.is_none_or(|l| l.id != p.id)).take(6).cloned().collect();
    let data = json!({ "@context": "https://schema.org", "@graph": [
        { "@type": "WebSite", "@id": format!("{}/#site", c.base), "url": format!("{}/", c.base), "name": "Fetch", "description": HOME_ABOUT, "inLanguage": "en", "publisher": { "@id": format!("{}/#org", c.base) },
          "potentialAction": { "@type": "SearchAction", "target": { "@type": "EntryPoint", "urlTemplate": format!("{}/search?q={{search_term_string}}", c.base) }, "query-input": "required name=search_term_string" } },
        { "@type": "Organization", "@id": format!("{}/#org", c.base), "name": "Fetch", "url": format!("{}/", c.base), "logo": format!("{}/favicon.svg", c.base), "sameAs": ["https://github.com/rexsystems/fetch"], "parentOrganization": { "@type": "Organization", "name": "RexSystems", "url": "https://rexsystems.me" } },
    ] }).to_string();
    page(cx, 200, Meta { title: "Fetch", path: "/", home: true, about: HOME_ABOUT, data: Some(data), ..Default::default() }, pages::home(pages::Home { lead, download: v.iter().find(|v| v.channel == "release" && v.file_id.is_some()).or(v.iter().find(|v| v.file_id.is_some())), fresh: &fresh, chest: &chest, popular: top.get(1..).unwrap_or(&[]), trending: &trending, tags: &tag_map(r[0].results()?), known: &known, counts: &n, signed_in: cx.user.is_some(), base: &c.base }))
}

async fn show_project(cx: &Cx, kind: &str, slug: &str, rest: &[&str]) -> Res<Response> {
    use project::Tab;
    let c = &cx.core;
    let u = cx.user.as_ref();
    let p = get_project(c, slug, u).await?;
    if p.kind.id() != kind || p.slug != slug { return go(p.url(), 301) }
    let p = with_html(c, p).await?;
    let tab = match rest { [] => Tab::About, ["versions"] => Tab::Versions, ["changes"] => Tab::Changes, ["gallery"] => Tab::Gallery, ["contents"] => Tab::Contents, ["version", _] => Tab::One, _ => return stop(404, "The page may have moved, or the link is wrong.") };
    let me = u.map_or("", |u| &u.id);
    let about = tab == Tab::About;
    let other = |w: &str, args: Vec<Arg>| Query::new(&c.db, &format!("SELECT {CARD} {w}"), args);
    let r = c.batch(vec![
        versions_query(c, &p.id, can_edit(&p, u))?, shots_query(c, &p.id)?, tags_query(c, &[&p.id])?, members_query(c, &p.id)?, lists_query(c, me, true, &p.id)?, q!(c, "SELECT count(*) n FROM follows WHERE user_id = ? AND project_id = ?", me, &p.id),
        other(&format!("FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.owner_id = ? AND p.id != ? AND p.status = 'published' ORDER BY p.downloads DESC, p.updated_at DESC LIMIT {}", if about { 4 } else { 0 }), vec![(&p.owner_id).into(), (&p.id).into()])?,
        other(&format!("FROM project_tags a JOIN project_tags b ON b.kind = 'category' AND b.value = a.value AND b.project_id != a.project_id JOIN projects p ON p.id = b.project_id JOIN users u ON u.id = p.owner_id WHERE a.project_id = ? AND a.kind = 'category' AND p.status = 'published' AND p.kind = ? AND p.owner_id != ? GROUP BY p.id ORDER BY count(*) DESC, p.downloads DESC LIMIT {}", if about { 4 } else { 0 }), vec![(&p.id).into(), p.kind.id().into(), (&p.owner_id).into()])?,
    ]).await?;
    #[derive(Deserialize)] struct N { n: i64 }
    let (list, shots): (Vec<Version>, Vec<Shot>) = (r[0].results()?, r[1].results()?);
    let holder = project::holder(&list).filter(|v| v.holds > 0);
    if (tab == Tab::Gallery && shots.is_empty()) || (tab == Tab::Contents && holder.is_none()) { return go(p.url(), 302) }
    let parts = match holder { Some(v) if tab == Tab::Contents => parts(c, &v.id).await?, _ => vec![] };
    let version = match rest { ["version", id] => match list.iter().find(|v| v.id == *id) { Some(v) => Some(v), None => return stop(404, "There's no version here.") }, _ => None };
    let names: Vec<String> = version.or(list.first()).map(|v| v.depends()).unwrap_or_default().into_iter().flat_map(|d| [d.name.to_lowercase(), slugify(&d.name)]).collect();
    let needs: Vec<Need> = if names.is_empty() { vec![] } else { q!(c, "SELECT title, slug, kind FROM projects WHERE status = 'published' AND slug IN (SELECT value FROM json_each(?))", serde_json::to_string(&names)?).all().await? };
    let html: Vec<(String, String)> = match tab { Tab::Changes => list.iter().take(30).map(|v| (v.id.clone(), markdown::render(&v.changelog))).collect(), Tab::One => version.iter().map(|v| (v.id.clone(), markdown::render(&v.changelog))).collect(), _ => vec![] };
    let known = games(c).await?;
    let tags = tag_map(r[2].results()?).remove(&p.id).unwrap_or_default();
    let (title, about, path) = seo(&p, version, &tags, &known, tab);
    let latest = list.iter().find(|v| v.public());
    let data = p.public().then(|| {
        let at = format!("{}{}", c.base, p.url());
        let mut trail = vec![("Fetch", format!("{}/", c.base)), (p.kind.many(), format!("{}{}", c.base, p.kind.path())), (p.title.as_str(), at.clone())];
        if let Some(v) = version { trail.push((&v.number, format!("{}{}", c.base, path))) }
        let mut app = json!({ "@type": "SoftwareApplication", "@id": format!("{at}#project"), "name": p.title, "description": p.summary, "url": at, "applicationCategory": "GameApplication", "applicationSubCategory": format!("Minecraft {}", p.kind.one().to_lowercase()),
            "operatingSystem": "Minecraft", "author": if p.mirror.is_empty() { json!({ "@type": if p.owner_org == 1 { "Organization" } else { "Person" }, "name": p.owner, "url": format!("{}/user/{}", c.base, p.owner) }) } else { json!({ "@type": "Organization", "name": p.made_by, "url": p.links().source }) },
            "offers": { "@type": "Offer", "price": 0, "priceCurrency": "USD" }, "dateModified": iso(p.updated_at), "keywords": tags.category.iter().filter_map(|x| p.kind.category(x)).chain(tags.loader.iter().map(|l| loader(l))).collect::<Vec<_>>().join(", "),
            "interactionStatistic": { "@type": "InteractionCounter", "interactionType": "https://schema.org/DownloadAction", "userInteractionCount": p.downloads }, "isAccessibleForFree": true });
        if let Some(t) = p.published_at { app["datePublished"] = json!(iso(t)) }
        if let Some(k) = &p.icon_key { app["image"] = json!(format!("{}/{k}", c.base)) }
        if !shots.is_empty() { app["screenshot"] = json!(shots.iter().take(6).map(|s| format!("{}/{}", c.base, s.r2_key)).collect::<Vec<_>>()) }
        if let Some(v) = version.or(latest) { app["softwareVersion"] = json!(v.number); if !v.games().is_empty() { app["softwareRequirements"] = json!(format!("Minecraft {}", compact(&v.games(), &known).join(", "))) } }
        if p.license != "ARR" && !p.license.is_empty() { app["license"] = json!(format!("https://spdx.org/licenses/{}.html", p.license)) }
        json!({ "@context": "https://schema.org", "@graph": [app, crumbs(&trail)] }).to_string()
    });
    page(cx, 200, Meta { title: &title, about: &about, path: &path, image: p.icon_key.as_ref().map(|k| format!("/{k}")), hidden: !p.public(), current: p.kind.id(), feed: Some(format!("{}/feed.xml", p.url())), data, ..Default::default() }, project::page(project::Page {
        p: &p, versions: &list, shots: &shots, tags: &tags, known: &known, user: u, following: r[5].results::<N>()?.first().is_some_and(|n| n.n > 0), tab, version, lists: &r[4].results::<Collection>()?, more: &r[6].results::<Project>()?, alike: &r[7].results::<Project>()?, members: &r[3].results::<Member>()?, needs: &needs, notes: &html, parts: &parts,
    }))
}

fn mode(s: &str) -> Auth { match s { "signup" => Auth::Signup, "recover" => Auth::Recover, _ => Auth::Login } }
fn auth_page(cx: &Cx, m: Auth, name: &str, error: &str, status: u16) -> Res<Response> { page(cx, status, Meta { title: m.title(), hidden: true, error, turnstile: !cx.core.local(), ..Default::default() }, account::auth(m, cx.query.get("next"), name, &cx.look().sitekey, &logins::on(&cx.core), mail::on(&cx.core))) }
fn mail_page(cx: &Cx, kind: &str, l: &mail::Link, error: &str, status: u16) -> Res<Response> { page(cx, status, Meta { title: if kind == "reset" { "Set a new password" } else { "Confirm your email" }, hidden: true, secret: true, error, ..Default::default() }, account::mailed(kind, if kind == "reset" { &l.username } else { &l.email })) }

/// Someone is back from GitHub or Discord: to log in, to sign up, or to connect that account to theirs.
async fn came_back(cx: &Cx, id: &str) -> Res<Response> {
    let c = &cx.core;
    let packed = cx.cookie(cx.trip_cookie());
    cx.set_trip("");
    if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
    let trip = logins::Trip::check(&packed, &cx.query)?;
    if cx.query.has("error") || cx.query.get("code").is_empty() { return if trip.why == "in" { stop(400, format!("You didn't let {} log you in. Try again, or use a password.", provider(id))) } else { done(if trip.next.starts_with("/claim/") { trip.next } else { "/settings/security".into() }) } }
    let who = logins::who(c, id, cx.query.get("code"), &trip.state).await?;
    if trip.why != "in" {
        let u = cx.me()?;
        if u.id != trip.why { return stop(403, "You're logged in as someone else now. Go back to Settings and try again.") }
        // They came to show that a project is theirs, not to log in with it.
        if let Some(p) = trip.next.strip_prefix("/claim/") { let p = mirrors::by_account(c, p, u, &who).await?; return done(format!("/manage/{}?m=claimed", p.id)) }
        logins::connect(c, u, &who).await?;
        return done("/settings/security?m=connected".into());
    }
    let next = input::next(&trip.next).to_string();
    match logins::log_in_with(c, &who).await? {
        logins::Found::In(LogIn::In(id)) => { cx.set_session(&start_session(c, &id, &cx.header("User-Agent")).await?, SESSION_DAYS); go(next, 303) }
        logins::Found::In(LogIn::NeedsCode(t)) => page(cx, 200, Meta { title: "Enter your code", hidden: true, ..Default::default() }, account::second_step(&t, &next)),
        logins::Found::New { ticket, name } => page(cx, 200, Meta { title: "Pick a username", hidden: true, ..Default::default() }, account::newcomer(&ticket, &name, &next)),
    }
}

async fn settings(cx: &Cx, tab: &str, new_key: Option<&str>, setup: Option<&str>) -> Res<Response> {
    use account::{Setting, TABS};
    let c = &cx.core;
    let u = cx.me()?;
    let Some((_, _, title)) = TABS.iter().find(|t| t.0 == tab) else { return stop(404, "The page may have moved, or the link is wrong.") };
    let show = |error: &str, s: Setting| page(cx, if error.is_empty() { 200 } else { 400 }, Meta { title: &format!("{title}, Settings"), hidden: true, error, ..Default::default() }, account::settings(u, s));
    match tab {
        "" => {
            let invites: Vec<Project> = q!(c, format!("SELECT {CARD} FROM project_members m JOIN projects p ON p.id = m.project_id JOIN users u ON u.id = p.owner_id WHERE m.user_id = ? AND m.accepted = 0"), &u.id).all().await?;
            show("", Setting::Profile { invites: &invites, orgs: &orgs::mine(c, &u.id).await?, theme: &cx.look().theme, list: cx.cookie("view") == "list" })
        }
        "security" => {
            let sessions: Vec<Session> = q!(c, "SELECT id, agent, created_at, (id_hash = ?) AS here FROM sessions WHERE user_id = ? AND expires_at > ? ORDER BY here DESC, created_at DESC LIMIT 20", sha256(&cx.cookie(cx.session_cookie())), &u.id, now()).all().await?;
            let r = c.batch(vec![access_query(c, &u.id)?, logins::mine_query(c, &u.id)?]).await?;
            let access = r[0].results::<Access>()?.into_iter().next().unwrap_or_default();
            show("", Setting::Security { sessions: &sessions, setup, access: &access, logins: &r[1].results::<Login>()?, with: &logins::on(c), mails: mail::on(c) })
        }
        "orgs" => show("", Setting::Orgs { orgs: &orgs::mine(c, &u.id).await? }),
        "keys" => {
            let keys: Vec<Key> = q!(c, "SELECT id, name, hint, scopes, created_at, last_used_at, expires_at FROM tokens WHERE user_id = ? ORDER BY created_at DESC", &u.id).all().await?;
            show("", Setting::Keys { keys: &keys, new_key })
        }
        "ai" => show("", Setting::Ai { apps: &q!(c, "SELECT id, name, created_at FROM oauth_grants WHERE user_id = ? ORDER BY created_at DESC", &u.id).all::<App>().await?, base: &c.base }),
        _ => {
            if u.modrinth_user.is_none() { return show("", Setting::Import { code: &remote::modrinth_code(c, u).await?, modrinth: None }) }
            let mine: Vec<String> = projects_of(c, &u.id, true).await?.into_iter().map(|p| p.title.to_lowercase()).collect();
            let (error, list) = match remote::list_modrinth(u).await { Ok(l) => (String::new(), l), Err(Oops::Said(f)) => (f.msg, vec![]), Err(e) => return Err(e) };
            let offers: Vec<Offer> = list.into_iter().map(|(p, kind)| Offer { here: mine.contains(&cut(&p.title, 64).to_lowercase()), id: p.id, title: p.title, kind }).collect();
            show(&error, Setting::Import { code: "", modrinth: Some(&offers) })
        }
    }
}

async fn in_project(cx: &Cx, id: &str, vid: &str) -> Res<(Project, Version)> { let r = own_version(&cx.core, vid, cx.me()?).await?; if r.0.id == id { Ok(r) } else { stop(404, "There's no version here.") } }

// ---------------------------------------------------------------- changes

async fn put(cx: &Cx, req: &mut Request, seg: &[&str]) -> Res<Response> {
    let (c, u) = (&cx.core, cx.me()?);
    match seg {
        ["org", name, "picture"] => orgs::picture(c, name, u, body_bytes(cx, req).await?).await?,
        ["settings", "avatar"] => set_avatar(c, u, body_bytes(cx, req).await?).await?,
        ["manage", id, "icon"] => { let p = own_project(c, id, u).await?; set_icon(c, &p, body_bytes(cx, req).await?, Via::Web).await? }
        ["manage", id, "gallery"] => { let p = own_project(c, id, u).await?; add_shot(c, &p, body_bytes(cx, req).await?, cx.query.get("title"), Via::Web).await? }
        ["manage", id, "versions", vid, "file"] => {
            let (p, v) = in_project(cx, id, vid).await?;
            let r = api::upload(cx, req, &p, &v, cx.query.get("name")).await?;
            return api::json(200, &json!({ "ok": true, "check": r.verdict, "detected": r.detected }));
        }
        _ => return stop(404, "There's nothing here."),
    }
    api::json(200, &json!({ "ok": true }))
}

async fn try_auth(cx: &mut Cx, m: Auth, f: &Params) -> Res<Response> {
    let c = cx.core.clone();
    let name = f.get("username").trim().to_string();
    let next = input::next(cx.query.get("next")).to_string();
    if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
    human(&c, f.get("cf-turnstile-response"), m.id(), &cx.ip).await?;
    let ua = cx.header("User-Agent");
    let (id, code) = match m {
        Auth::Login => match log_in(&c, &name, f.get("password")).await? {
            LogIn::In(id) => { cx.set_session(&start_session(&c, &id, &ua).await?, SESSION_DAYS); return go(next, 303) }
            LogIn::NeedsCode(t) => return page(cx, 200, Meta { title: "Enter your code", hidden: true, ..Default::default() }, account::second_step(&t, &next)),
        },
        Auth::Signup => { if !admin::site().signups { return stop(403, "New accounts are paused for now. Try again later.") } sign_up(&c, &name, f.get("password")).await? }
        Auth::Recover => recover(&c, &name, f.get("code"), f.get("password")).await?,
    };
    cx.set_session(&start_session(&c, &id, &ua).await?, SESSION_DAYS);
    cx.user = user_by_id(&c, &id).await?;
    page(cx, 200, Meta { title: "Save your recovery code", hidden: true, ..Default::default() }, account::recovery(&code, &next))
}

/// Confirms it's really them before something that can't be undone.
async fn sure(cx: &Cx, password: &str) -> Res<()> {
    let c = &cx.core;
    if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
    let h: Option<String> = q!(c, "SELECT password_hash FROM users WHERE id = ?", &cx.me()?.id).value("password_hash").await?;
    if h.as_deref() == Some("") {
        let since: Option<i64> = q!(c, "SELECT created_at FROM sessions WHERE id_hash = ?", sha256(&cx.cookie(cx.session_cookie()))).value("created_at").await?;
        return if since.is_some_and(|t| now() - t < 15 * 60_000) { Ok(()) } else { stop(403, "You don't have a password, so log out and in again first. After that you have 15 minutes to do this.") };
    }
    if matches(c, password, h.as_deref()).await? { Ok(()) } else { stop(403, "That isn't your current password.") }
}

fn version_form(f: &Params) -> VersionPatch { VersionPatch { number: Some(f.get("number").trim().into()), channel: Some(f.get("channel").into()), changelog: Some(f.text("changelog")), loaders: Some(f.all("loaders")), game_versions: Some(f.all("game_versions")) } }

async fn post(cx: &mut Cx, seg: &[&str], f: &Params) -> Res<Response> {
    let c = cx.core.clone();
    match seg {
        [m @ ("login" | "signup" | "recover")] => {
            let m = mode(m);
            return match apart(try_auth(cx, m, f)).await { Err(Oops::Said(e)) => auth_page(cx, m, f.get("username").trim(), &e.msg, e.status), r => r };
        }
        ["signup", "finish"] => {
            if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
            if !admin::site().signups { return stop(403, "New accounts are paused for now. Try again later.") }
            let next = input::next(cx.query.get("next")).to_string();
            let name = f.get("username").trim();
            return match logins::finish(&c, f.get("ticket"), name).await {
                Ok((id, code)) => { cx.set_session(&start_session(&c, &id, &cx.header("User-Agent")).await?, SESSION_DAYS); cx.user = user_by_id(&c, &id).await?; page(cx, 200, Meta { title: "Save your recovery code", hidden: true, ..Default::default() }, account::recovery(&code, &next)) }
                Err(Oops::Said(e)) => page(cx, e.status, Meta { title: "Pick a username", hidden: true, error: &e.msg, ..Default::default() }, account::newcomer(f.get("ticket"), name, &next)),
                Err(e) => Err(e),
            };
        }
        ["forgot"] if mail::on(&c) => {
            if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
            human(&c, f.get("cf-turnstile-response"), "forgot", &cx.ip).await?;
            let (core, name) = (c.clone(), cut(f.get("username").trim(), 40).to_string());
            cx.later(async move { mail::forgot(&core, &name).await });
            return done("/forgot?m=sent".into());
        }
        ["mail", kind @ ("confirm" | "reset"), token] => {
            if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
            if *kind == "confirm" { mail::confirm(&c, token).await?; return done(if cx.user.is_some() { "/settings/security?m=mailok".into() } else { "/?m=mailok".into() }) }
            let l = mail::look(&c, kind, token).await?;
            return match mail::reset(&c, token, f.get("password")).await { Ok(()) => { cx.set_session("", 0); done("/login?m=newpass".into()) } Err(Oops::Said(e)) => mail_page(cx, kind, &l, &e.msg, e.status), Err(e) => Err(e) };
        }
        ["login", "code"] => {
            if !c.limit("RL_AUTH", &cx.ip).await? { return stop(429, "Too many tries. Wait a minute, then try again.") }
            let next = input::next(cx.query.get("next")).to_string();
            return match log_in_code(&c, f.get("ticket"), f.get("code")).await {
                Ok(id) => { cx.set_session(&start_session(&c, &id, &cx.header("User-Agent")).await?, SESSION_DAYS); go(next, 303) }
                Err(Oops::Said(e)) => page(cx, e.status, Meta { title: "Enter your code", hidden: true, error: &e.msg, ..Default::default() }, account::second_step(f.get("ticket"), &next)),
                Err(e) => Err(e),
            };
        }
        _ => {}
    }
    let user = cx.me()?.clone();
    let u = &user;
    let own = |id: &str| { let (c, id, u) = (c.clone(), id.to_string(), user.clone()); async move { own_project(&c, &id, &u).await } };
    let at = |p: &Project, m: &str| done(format!("/manage/{}?m={m}", p.id));
    match seg {
        ["logout"] => apart(async {
            q!(c, "DELETE FROM sessions WHERE id_hash = ?", sha256(&cx.cookie(cx.session_cookie()))).run().await?;
            cx.set_session("", 0);
            let r = go("/", 303)?;
            r.headers().set("Clear-Site-Data", "\"cache\"")?; // so the back button doesn't show their pages to the next person
            Ok(r)
        }).await,
        ["authorize"] => apart(async {
            let a = oauth::ask(&c, f.get("handle")).await?;
            if f.get("choice") != "allow" { return go(a.back(&c.base, "error", "access_denied"), 303) }
            let code = oauth::allow(&c, &a, &u.id).await?;
            go(a.back(&c.base, "code", &code), 303)
        }).await,

        [k, slug, "follow"] if Kind::parse(k).is_some() => apart(async {
            let (p, on) = (get_project(&c, slug, Some(u)).await?, f.get("on") == "1");
            set_follow(&c, u, &p, on).await?;
            if cx.wants_json() { api::json(200, &json!({ "following": on })) } else { done(p.url()) }
        }).await,
        [k, slug, "report"] if Kind::parse(k).is_some() => apart(async {
            let p = get_project(&c, slug, Some(u)).await?;
            let body = f.get("body").trim();
            if body.chars().count() < 10 { return stop(400, "Say a bit more about what's wrong.") }
            if q!(c, "SELECT count(*) n FROM reports WHERE user_id = ? AND created_at > ?", &u.id, now() - DAY).count().await? >= 10 { return stop(429, "You've sent 10 reports today. Try again tomorrow.") }
            let why = REPORTS.iter().map(|r| r.0).find(|r| *r == f.get("reason")).unwrap_or("other");
            q!(c, "INSERT INTO reports (id, project_id, user_id, reason, body, created_at) VALUES (?,?,?,?,?,?)", new_id(), &p.id, &u.id, why, cut(body, 1000), now()).run().await?;
            done(format!("{}?m=reported", p.url()))
        }).await,
        ["new"] => apart(async {
            let Some(kind) = Kind::parse(f.get("type")) else { return stop(400, "Say what it is.") };
            let s = |k| Some(f.get(k).to_string());
            let p = create_project(&c, u, NewProject { r#type: kind, slug: None, page: ProjectPatch { title: s("title"), summary: s("summary"), ai: s("ai"), ai_note: s("ai_note"), ..Default::default() } }, Via::Web).await?;
            if !f.get("org").is_empty() { orgs::move_projects(&c, u, std::slice::from_ref(&p.id), f.get("org")).await?; }
            at(&p, "created")
        }).await,
        ["ai-answer"] => apart(async {
            if !AI.iter().any(|a| a.0 == f.get("ai")) { return stop(400, "Pick one of the answers.") }
            q!(c, "UPDATE projects SET ai = ?, ai_stated = 1 WHERE owner_id = ? AND ai_stated = 0", f.get("ai"), &u.id).run().await?;
            done("/manage?m=saved".into())
        }).await,
        ["claim", id] => apart(async { let p = mirrors::by_file(&c, id, cx.me()?).await?; done(format!("/manage/{}?m=claimed", p.id)) }).await,
        ["claim", id, "github"] => apart(async {
            let (p, _) = mirrors::claimable(&c, id).await?;
            let t = logins::Trip::new(&cx.me()?.id, &format!("/claim/{}", p.id));
            let to = logins::start(&c, "github", &t.state)?;
            cx.set_trip(&t.pack());
            done(to)
        }).await,
        ["import"] => apart(async {
            let Some(kind) = Kind::parse(f.get("type")) else { return stop(400, "Say what it is.") };
            if !AI.iter().any(|a| a.0 == f.get("ai")) { return stop(400, "Say if AI was used.") }
            remote::queue_import(&c, u, f.get("repo"), kind, f.get("ai")).await?;
            let core = c.clone();
            cx.later(async move { remote::run_imports(&core, 1).await });
            done("/import?m=queued".into())
        }).await,

        ["lists"] => done(format!("/list/{}", new_list(&c, u, f.get("name"), f.get("about"), f.get("public") == "1").await?)),
        ["save", pid] => apart(async {
            let p = get_project(&c, pid, Some(u)).await?;
            let want = f.all("list");
            for l in lists_query(&c, &u.id, true, &p.id)?.all::<Collection>().await? { if want.contains(&l.id) != (l.holds == 1) { put_in_list(&c, &l, &p, want.contains(&l.id)).await? } }
            if !f.get("name").trim().is_empty() { let id = new_list(&c, u, f.get("name"), "", true).await?; put_in_list(&c, &get_list(&c, &id, Some(u)).await?, &p, true).await? }
            done(format!("{}?m=listed", p.url()))
        }).await,
        ["list", id, rest @ ..] => apart(async {
            let l = own_list(&c, id, u).await?;
            match rest {
                [] => { q!(c, "UPDATE collections SET name = ?, about = ?, public = ?, updated_at = ? WHERE id = ?", input::list_name(f.get("name"))?, cut(f.get("about").trim(), 300), f.get("public") == "1", now(), &l.id).run().await?; done(format!("/list/{id}?m=saved")) }
                ["delete"] => { q!(c, "DELETE FROM collections WHERE id = ?", &l.id).run().await?; done("/lists?m=deleted".into()) }
                ["remove"] => { q!(c, "DELETE FROM collection_items WHERE collection_id = ? AND project_id = ?", &l.id, f.get("project")).run().await?; done(format!("/list/{id}")) }
                _ => stop(404, "There's nothing here."),
            }
        }).await,

        ["orgs"] => apart(async { let name = orgs::create(&c, u, f.get("name"), f.get("about")).await?; done(format!("/org/{name}?m=formed")) }).await,
        ["orgs", "answer"] => apart(async { let yes = f.get("do") == "accept"; orgs::answer(&c, f.get("id"), u, yes).await?; done(if yes { "/manage?m=inorg".into() } else { "/settings?m=done".into() }) }).await,
        ["org", name, rest @ ..] => apart(async {
            let back = |m: &str| done(format!("/org/{name}?m={m}"));
            match rest {
                [] => { orgs::save(&c, name, u, f.get("bio")).await?; back("saved") }
                ["invite"] => { orgs::invite(&c, name, u, f.get("username")).await?; back("invited") }
                ["role"] => { orgs::role(&c, name, u, f.get("user"), f.get("role") == "owner").await?; back("saved") }
                ["remove"] => { orgs::remove(&c, name, u, f.get("user")).await?; if f.get("user") == u.id { done("/settings/orgs?m=done".into()) } else { back("done") } }
                ["delete"] => { orgs::delete(&c, name, u).await?; done("/settings/orgs?m=deleted".into()) }
                _ => stop(404, "There's nothing here."),
            }
        }).await,

        ["manage", "bulk"] => apart(async {
            let ids = f.all("project");
            if ids.is_empty() { return stop(400, "Pick at least one project.") }
            let (what, arg) = f.get("do").split_once(':').unwrap_or((f.get("do"), ""));
            let m = match what {
                "sync" => { auto::set_sync(&c, u, &ids, arg).await?; if arg.is_empty() { "saved" } else { "synced" } }
                "hook" if f.get("webhook").trim().is_empty() => return stop(400, "Paste the webhook's address first."),
                "hook" => { auto::set_webhook(&c, u, &ids, f.get("webhook")).await?; "hooked" }
                "nohook" => { auto::set_webhook(&c, u, &ids, "").await?; "saved" }
                "ai" if AI.iter().any(|a| a.0 == arg) => { q!(c, format!("UPDATE projects AS p SET ai = ?1, ai_stated = 1 WHERE p.id IN (SELECT value FROM json_each(?3)) AND {MINE}"), arg, &u.id, serde_json::to_string(&ids)?).run().await?; "saved" }
                "move" => { orgs::move_projects(&c, u, &ids, if arg == "me" { &u.id } else { arg }).await?; "moved" }
                _ => return stop(400, "Pick what should change."),
            };
            done(format!("/manage?m={m}"))
        }).await,
        ["manage", id, "sync"] => apart(async {
            let p = own(id).await?;
            auto::set_sync(&c, u, std::slice::from_ref(&p.id), f.get("mode")).await?;
            // It can take a few seconds, so the page comes first and looks again on its own.
            if !f.get("mode").is_empty() && p.public() { let (core, id) = (c.clone(), p.id.clone()); cx.later(async move { core.ask::<bool>("sync", "sync", &id).await.map(|_| ()) }) }
            done(format!("/manage/{}", p.id))
        }).await,
        ["manage", id, "webhook"] => apart(async { let p = own(id).await?; auto::set_webhook(&c, u, std::slice::from_ref(&p.id), f.get("webhook")).await?; at(&p, if f.get("webhook").is_empty() { "saved" } else { "hooked" }) }).await,
        ["manage", id] => apart(async {
            let p = own(id).await?;
            let s = |k: &str| Some(f.text(k));
            let link = |k: &str| f.get(k).to_string();
            update_project(&c, &p, ProjectPatch { title: s("title"), summary: s("summary"), body: s("body"), categories: Some(f.all("categories")), ai: Some(f.get("ai").to_string()).filter(|a| !a.is_empty()), ai_note: s("ai_note"), side: Some(f.get("side").to_string()).filter(|s| !s.is_empty()), license: s("license"), links: Some(Links { source: link("link_source"), issues: link("link_issues"), wiki: link("link_wiki"), discord: link("link_discord") }) }, Via::Web).await?;
            at(&p, "saved")
        }).await,
        ["manage", id, "join"] => apart(async { let yes = f.get("do") == "accept"; answer_invite(&c, id, u, yes).await?; done(if yes { format!("/manage/{id}?m=joined") } else { "/settings?m=done".into() }) }).await,
        ["manage", id, "pending"] => apart(async {
            let (p, apply) = (own(id).await?, f.get("do") == "apply");
            // The AI may have changed its suggestion after this page was opened.
            if apply && f.text("seen") != p.pending.as_deref().unwrap_or("").replace("\r\n", "\n") { return stop(409, "The suggestion changed since you opened this page. Reload it and look again.") }
            resolve_pending(&c, &p, apply).await?;
            at(&p, if apply { "saved" } else { "discarded" })
        }).await,
        ["manage", id, "talk"] => apart(async { let p = own(id).await?; talk(&c, u, &p, false, &f.text("body")).await?; done(format!("/manage/{}?m=sent#talk", p.id)) }).await,
        ["manage", id, "publish"] => apart(async { let p = own(id).await?; let r = submit_project(&c, u, &p).await?; at(&p, r) }).await,
        ["manage", id, "withdraw"] => apart(async { let p = own(id).await?; withdraw(&c, &p).await?; at(&p, "withdrawn") }).await,
        ["manage", id, "delete"] => apart(async { let p = own(id).await?; owner_only(&p, u)?; if f.get("confirm").trim() != p.slug { return stop(400, format!("Type {} to delete the project.", p.slug)) } delete_project(&c, &p).await?; done("/manage?m=deleted".into()) }).await,
        ["manage", id, "members"] => apart(async { let p = own(id).await?; invite(&c, &p, u, f.get("username")).await?; at(&p, "invited") }).await,
        ["manage", id, "members", "remove"] => apart(async { let p = own(id).await?; let who = f.get("user"); remove_member(&c, &p, u, who).await?; if who == u.id { done("/manage?m=done".into()) } else { at(&p, "left") } }).await,
        ["manage", id, "members", "owner"] => apart(async { let p = own(id).await?; hand_over(&c, &p, u, f.get("user")).await?; at(&p, "handed") }).await,
        ["manage", id, "gallery", gid, "delete"] => apart(async {
            let p = own(id).await?;
            let key: Option<String> = q!(c, "DELETE FROM gallery WHERE id = ? AND project_id = ? RETURNING r2_key", gid, &p.id).value("r2_key").await?;
            if let Some(k) = key { c.files()?.delete(k).await? }
            at(&p, "deleted")
        }).await,
        ["manage", id, "versions", "new"] => apart(async {
            let p = own(id).await?;
            let v = create_version(&c, &p, version_form(f), Via::Web).await?;
            let url = format!("/manage/{}/versions/{}", p.id, v.id);
            if cx.wants_json() { api::json(200, &json!({ "url": url })) } else { done(url) }
        }).await,
        ["manage", id, "versions", vid] => apart(async { let (p, v) = in_project(cx, id, vid).await?; update_version(&c, &p, &v, version_form(f), Via::Web).await?; done(format!("/manage/{}/versions/{}?m=saved", p.id, v.id)) }).await,
        ["manage", id, "versions", vid, "depends"] => apart(async {
            let (p, v) = in_project(cx, id, vid).await?;
            let mut list = vec![];
            for (n, d) in needed(&v).iter().enumerate() {
                if f.get(&format!("name-{n}")) != d.name { return stop(409, "The file changed while you were here. Reload the page and try again.") }
                let link = f.get(&format!("link-{n}")).trim();
                // A new link says enough, also when the choice next to it was left alone.
                match match f.get(&format!("pick-{n}")) { "auto" if !link.is_empty() && link != d.link(&c.base) => "link", x => x } {
                    "link" if link.is_empty() => return stop(400, format!("Paste the link to {}, or let us find it by name.", d.name)),
                    "link" => list.push(typed(&d.name, link, &c.base)),
                    "none" => list.push(Pick { name: d.name.clone(), ..Default::default() }),
                    _ if d.manual => list.push(Pick { name: d.name.clone(), automatic: true, ..Default::default() }),
                    _ => {}
                }
            }
            if !list.is_empty() { depends::pick(&c, &p, &v, list).await? }
            done(format!("/manage/{}/versions/{}?m=saved#depends", p.id, v.id))
        }).await,
        ["manage", id, "versions", vid, "publish"] => apart(async { let (p, v) = in_project(cx, id, vid).await?; let r = submit_version(&c, u, &p, &v).await?; at(&p, r) }).await,
        ["manage", id, "versions", vid, "delete"] => apart(async { let (p, v) = in_project(cx, id, vid).await?; delete_version(&c, &p, &v).await?; at(&p, "deleted") }).await,

        ["settings", "profile"] => apart(async { q!(c, "UPDATE users SET bio = ? WHERE id = ?", cut(f.get("bio").trim(), 160), &u.id).run().await?; done("/settings?m=saved".into()) }).await,
        ["settings", "tokens"] => apart(async { let key = new_key(&c, &u.id, f.get("name"), &f.all("scope"), f.get("days").parse().unwrap_or(0)).await?; settings(cx, "keys", Some(&key), None).await }).await,
        ["settings", "tokens", "delete"] => apart(async { q!(c, "DELETE FROM tokens WHERE id = ? AND user_id = ?", f.get("id"), &u.id).run().await?; done("/settings/keys?m=deleted".into()) }).await,
        ["settings", "apps", "revoke"] => apart(async { q!(c, "DELETE FROM oauth_grants WHERE id = ? AND user_id = ?", f.get("id"), &u.id).run().await?; done("/settings/ai?m=revoked".into()) }).await,
        ["settings", "sessions", "end"] => apart(async {
            if f.get("id") == "others" { q!(c, "DELETE FROM sessions WHERE user_id = ? AND id_hash != ?", &u.id, sha256(&cx.cookie(cx.session_cookie()))).run().await?; } else { q!(c, "DELETE FROM sessions WHERE id = ? AND user_id = ?", f.get("id"), &u.id).run().await?; }
            done("/settings/security?m=done".into())
        }).await,
        ["settings", "modrinth"] => apart(async { remote::link_modrinth(&c, u, f.get("name").trim()).await?; done("/settings/import?m=linked".into()) }).await,
        ["settings", "modrinth", "import"] => apart(async { if !AI.iter().any(|a| a.0 == f.get("ai")) { return stop(400, "Say how AI was used first.") } let p = remote::import_modrinth(&c, u, f.get("id"), f.get("ai")).await?; at(&p, "imported") }).await,
        ["settings", "totp"] => apart(async {
            if u.totp_on == 1 { return stop(400, "Two-step login is already on.") }
            let s = fetch_core::totp::new_secret();
            q!(c, "UPDATE users SET totp = ?, totp_last = 0 WHERE id = ? AND totp_on = 0", &s, &u.id).run().await?;
            settings(cx, "security", None, Some(&s)).await
        }).await,
        ["settings", "totp", "on"] => apart(async {
            if !use_code(&c, &u.id, f.get("code")).await? { return stop(400, "That code isn't right. Wait for the next one and try again.") }
            q!(c, "UPDATE users SET totp_on = 1 WHERE id = ? AND totp IS NOT NULL", &u.id).run().await?;
            done("/settings/security?m=totp".into())
        }).await,
        ["settings", "totp", "off"] => apart(async { sure(cx, f.get("password")).await?; q!(c, "UPDATE users SET totp = NULL, totp_on = 0 WHERE id = ?", &u.id).run().await?; done("/settings/security?m=nototp".into()) }).await,
        ["settings", "logins", id] => apart(async {
            sure(cx, f.get("password")).await?;
            let t = logins::Trip::new(&u.id, "");
            let to = logins::start(&c, id, &t.state)?;
            cx.set_trip(&t.pack());
            // The page can't follow a redirect to another site by itself, so it's told where to go.
            if cx.wants_json() { api::json(200, &json!({ "go": to })) } else { done(to) }
        }).await,
        ["settings", "logins", id, "remove"] => apart(async { logins::disconnect(&c, u, id).await?; done("/settings/security?m=done".into()) }).await,
        ["settings", "email"] => apart(async { sure(cx, f.get("password")).await?; mail::set_email(&c, u, f.get("email")).await?; done("/settings/security?m=mailsent".into()) }).await,
        ["settings", "email", "news"] => apart(async { let on: Vec<&str> = MAIL.iter().map(|m| m.0).filter(|m| f.all("mail").iter().any(|x| x == m)).collect(); q!(c, "UPDATE users SET mail = ? WHERE id = ?", on.join(" "), &u.id).run().await?; done("/settings/security?m=saved".into()) }).await,
        ["settings", "email", "remove"] => apart(async { c.batch(vec![q!(c, "UPDATE users SET email = '' WHERE id = ?", &u.id), q!(c, "DELETE FROM mail_links WHERE user_id = ?", &u.id)]).await?; done("/settings/security?m=mailoff".into()) }).await,
        ["settings", "password"] => apart(async { sure(cx, f.get("old")).await?; change_password(&c, &u.id, f.get("password")).await?; cx.set_session(&start_session(&c, &u.id, &cx.header("User-Agent")).await?, SESSION_DAYS); done("/settings/security?m=password".into()) }).await,
        ["settings", "delete"] => apart(async {
            sure(cx, f.get("password")).await?;
            if f.has("confirm") && !f.get("confirm").trim().eq_ignore_ascii_case(&u.username) { return stop(400, format!("Type {} to delete the account.", u.username)) }
            if let Some(o) = orgs::only_owner_of(&c, &u.id).await? { return stop(400, format!("You're the only owner of {o}. Make someone else an owner, or delete it first.")) }
            for p in projects_of(&c, &u.id, true).await? { if p.owner_id == u.id { delete_project(&c, &p).await? } }
            q!(c, "DELETE FROM users WHERE id = ?", &u.id).run().await?;
            if let Some(k) = u.avatar_key.as_ref().filter(|k| k.starts_with("media/")) { c.files()?.delete(k).await? }
            cx.set_session("", 0);
            done("/?m=deleted".into())
        }).await,

        ["admin", rest @ ..] if u.is_mod() => { let to = admin::act(&c, u, f, rest).await?; done(to) }
        ["moderation", rest @ ..] if u.is_mod() => match rest {
            ["reports", id] => { let to = admin::act(&c, u, f, &["reports", id]).await?; done(to) }
            ["users", id] if u.role == "admin" => {
                let name = q!(c, "SELECT username FROM users WHERE id = ? AND role = 'user'", *id).value::<String>("username").await?.unwrap_or_default();
                if name.is_empty() { return stop(404, "There's nobody here with that name.") }
                let (set, action) = match f.get("do") { "trust" => ("trusted = 1", "user.trust"), "untrust" => ("trusted = 0", "user.untrust"), "ban" => ("banned = 1, trusted = 0, banned_at = ?2, banned_note = 'Suspended from a project review.'", "user.suspend"), "unban" => ("banned = 0, banned_note = '', banned_at = NULL, banned_until = NULL", "user.unsuspend"), _ => return stop(400, "Pick what to do.") };
                let mut list = vec![q!(c, format!("UPDATE users SET {set} WHERE id = ?1 AND role = 'user'"), *id, now()), admin::audit(&c, u, action, "user", id, &name, id, "")?];
                if f.get("do") == "ban" { list.push(q!(c, "DELETE FROM sessions WHERE user_id = ?", *id)); list.push(q!(c, "UPDATE projects SET status = 'rejected', review_note = 'The account is suspended.' WHERE owner_id = ? AND status IN ('published','review')", *id)); }
                c.batch(list).await?;
                done("/admin/review?m=done".into())
            }
            [id, "talk"] => { let p = get_project(&c, id, Some(u)).await?; talk(&c, u, &p, true, &f.text("body")).await?; done(format!("/moderation/{}?m=sent#talk", p.id)) }
            [id] => {
                let p = get_project(&c, id, Some(u)).await?;
                if f.get("do") == "takedown" { take_down(&c, u, &p, f.get("note")).await?; admin::audit(&c, u, "takedown", "project", &p.id, &p.title, &p.owner_id, f.get("note"))?.run().await?; return done("/admin/review?m=done".into()) }
                let waiting: Vec<String> = versions(&c, &p, Some(u)).await?.into_iter().filter(|v| v.status == "review").map(|v| v.sha512.unwrap_or_default()).collect();
                if waiting.join(",") != f.get("seen") { return stop(409, "The files changed since you opened this page. Reload it and look again.") }
                if p.status != "review" && waiting.is_empty() { return stop(409, "This isn't waiting for review anymore.") }
                review(&c, u, &p, f.get("do") == "approve", f.get("note")).await?;
                admin::audit(&c, u, if f.get("do") == "approve" { "approve" } else { "reject" }, "project", &p.id, &p.title, &p.owner_id, f.get("note"))?.run().await?;
                done("/admin/review?m=done".into())
            }
            _ => stop(404, "There's nothing here."),
        },
        _ => stop(404, "There's nothing here."),
    }
}
