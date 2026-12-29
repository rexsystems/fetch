//! The public API. What each endpoint is for is written once, in the docs page's list.
use crate::auth::{Caller, from_key};
use crate::core::*;
use crate::depends::{outside, pick, with_targets};
use crate::projects::*;
use crate::web::{Cx, apart, body_bytes, content_length, read_search};
use crate::{mcp, q};
use fetch_core::catalog::Kind;
use fetch_core::depends::{Pick, needed};
use fetch_core::model::*;
use fetch_core::util::*;
use fetch_core::views::docs;
use fetch_core::{Fail, input};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use worker::*;

pub fn json(status: u16, v: &Value) -> Res<Response> {
    let h = Headers::new();
    h.set("Content-Type", "application/json")?;
    Ok(Response::ok(v.to_string())?.with_headers(h).with_status(status))
}

fn project(c: &Core, p: &Project, t: Option<&Tags>, external: bool, full: bool) -> Value {
    let none = Tags::default();
    let t = t.unwrap_or(&none);
    let mut v = json!({ "id": p.id, "slug": p.slug, "type": p.kind, "title": p.title, "summary": p.summary, "author": p.owner, "status": p.status, "ai": (p.ai_stated == 1).then_some(&p.ai), "side": (!p.side.is_empty()).then_some(&p.side), "license": p.license, "categories": t.category, "loaders": t.loader, "game_versions": t.game, "requires_external": external, "mirror": (!p.mirror.is_empty()).then(|| json!({ "made_by": p.made_by, "url": p.mirror })),
        "downloads": p.downloads, "follows": p.follows, "icon": p.icon().map(|k| format!("{}/{k}", c.base)), "published_at": p.published_at.map(iso), "updated_at": iso(p.updated_at), "url": format!("{}{}", c.base, p.url()) });
    if full { v["description"] = json!(p.body); v["links"] = json!(p.links()); v["ai_note"] = json!(p.ai_note) }
    v
}
fn version(c: &Core, v: &Version) -> Value {
    json!({ "id": v.id, "project_id": v.project_id, "number": v.number, "channel": v.channel, "status": v.status, "changelog": v.changelog, "loaders": v.loaders(), "game_versions": v.games(), "depends": needed(v), "downloads": v.downloads, "published_at": v.published_at.map(iso),
        "file": v.file_id.as_ref().map(|_| json!({ "name": v.file_name, "size": v.file_size, "sha512": v.sha512, "sha1": v.sha1, "url": format!("{}{}", c.base, v.dl()) })) })
}
async fn many(c: &Core, list: &[Project]) -> Res<Vec<Value>> { let (t, o) = (tags(c, list).await?, outside(c, list).await?); Ok(list.iter().map(|p| project(c, p, t.get(&p.id), o.contains(&p.id), false)).collect()) }
async fn whole(c: &Core, p: &Project) -> Res<Value> { Ok(project(c, p, Some(&tags_of(c, p).await?), !outside(c, std::slice::from_ref(p)).await?.is_empty(), true)) }
async fn read<T: DeserializeOwned>(req: &mut Request) -> Res<T> {
    let t = req.text().await?;
    serde_json::from_str(&t).map_err(|e| Oops::Said(Fail { status: 400, msg: format!("The JSON in the request doesn't fit: {e}") }))
}

/// Checks the key and what it may do.
struct Gate(Option<Caller>);
impl Gate {
    fn need(&self, scope: &str) -> Res<&User> {
        match &self.0 {
            None => stop(401, "Send your key as \"Authorization: Bearer fetch_...\". You make one in Settings."),
            Some(k) if k.may("mcp") => stop(403, "This login is for the MCP server. Make an API key in Settings."),
            Some(k) if !k.may(scope) => stop(403, format!("This key doesn't have the \"{scope}\" permission. Make a new key in Settings.")),
            Some(k) => Ok(&k.user),
        }
    }
    fn who(&self) -> Option<&User> { self.0.as_ref().filter(|k| k.may("read") && !k.may("mcp")).map(|k| &k.user) }
}

pub async fn handle(cx: &Cx, req: &mut Request) -> Res<Response> {
    let c = &cx.core;
    let key = cx.header("Authorization");
    let gate = Gate(if key.is_empty() { None } else { match from_key(c, key.strip_prefix("Bearer ").unwrap_or("")).await? { Some(k) => Some(k), None => return stop(401, "That key isn't valid. It may be deleted or expired.") } });
    let free = match &gate.0 { Some(k) => c.limit("RL_KEY", &k.user.id).await?, None => c.limit("RL_API", &cx.ip).await? };
    if !free { return stop(429, "Too many requests. Wait a minute, then go slower. A key raises the limit.") }
    let write = !matches!(cx.method, Method::Get | Method::Head);
    let seg = cx.seg();
    let seg = &seg[2..];
    if write && seg != ["updates"] && seg != ["files"] { if let Some(k) = &gate.0 { c.limit_write(&k.user.id).await? } }
    let q = &cx.query;
    let get = !write;
    let ok = |v: Value| json(200, &v);

    match (cx.method.clone(), seg) {
        (_, []) if get => ok(json!({ "name": "Fetch", "docs": format!("{}/api", c.base), "openapi": format!("{}/api/v1/openapi.json", c.base) })),
        (_, ["openapi.json"]) if get => ok(docs::openapi(&c.base)),
        (_, ["search"]) if get => apart(async {
            let mut s = read_search(q, q.get("type"), ["category", "loader", "version", "not_category"]);
            s.limit = q.get("limit").parse().unwrap_or(20);
            let facets = matches!(q.get("facets"), "1" | "true");
            let r = search(c, &s, facets).await?;
            let mut out = json!({ "total": r.total, "page": r.page, "pages": r.pages, "projects": many(c, &r.list).await? });
            if facets { out["facets"] = json!({ "category": r.facets.category, "loader": r.facets.loader, "version": r.facets.game, "license": r.facets.license }) }
            ok(out)
        }).await,
        (_, ["projects"]) if get => apart(async {
            let ids = q.all("ids");
            if ids.is_empty() || ids.len() > 100 { return stop(400, "Send 1 to 100 ids or slugs in \"ids\".") }
            let list: Vec<Project> = q!(c, format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.status = 'published' AND (p.id IN (SELECT value FROM json_each(?1)) OR p.slug IN (SELECT value FROM json_each(?1)))"), serde_json::to_string(&ids)?).all().await?;
            ok(json!(many(c, &list).await?))
        }).await,
        (_, ["tags"]) if get => ok(mcp::options(&games(c).await?)),
        (_, ["stats"]) if get => apart(async {
            let n: Value = q!(c, "SELECT (SELECT count(*) FROM projects WHERE status = 'published') AS projects, (SELECT count(*) FROM versions WHERE status = 'published') AS versions, (SELECT COALESCE(sum(downloads), 0) FROM projects WHERE status = 'published') AS downloads, (SELECT count(DISTINCT owner_id) FROM projects WHERE status = 'published') AS authors").one().await?.unwrap_or(Value::Null);
            ok(n)
        }).await,
        (_, ["user", name]) if get => apart(async {
            let Some(w) = user_row(c, "u.username = ? AND u.banned = 0", name)?.one::<User>().await? else { return stop(404, "There's nobody here with that name.") };
            ok(json!({ "username": w.username, "bio": w.bio, "avatar": w.avatar_key.map(|k| format!("{}/{k}", c.base)), "joined_at": iso(w.created_at), "url": format!("{}/user/{}", c.base, w.username), "projects": many(c, &projects_of(c, &w.id, false).await?).await? }))
        }).await,
        (_, ["list", id]) if get => apart(async { let l = get_list(c, id, gate.who()).await?; ok(json!({ "id": l.id, "name": l.name, "about": l.about, "owner": l.owner, "projects": many(c, &list_projects(c, &l.id).await?).await? })) }).await,

        (_, ["file", hash]) if get => apart(async {
            if !matches!(hash.len(), 128 | 40) { return stop(400, "Send the SHA-512 or SHA-1 of the file, in hex.") }
            match versions_by_hash(c, &[hash.to_string()]).await?.values().next() { Some(v) => ok(version(c, v)), None => stop(404, "No public file has that hash.") }
        }).await,
        (Method::Post, ["files"]) => apart(async {
            #[derive(Deserialize)] struct A { hashes: Vec<String> }
            let a: A = read(req).await?;
            if a.hashes.len() > 200 { return stop(400, "Send up to 200 hashes.") }
            let found = versions_by_hash(c, &a.hashes).await?;
            let files: serde_json::Map<String, Value> = a.hashes.iter().filter_map(|h| Some((h.clone(), version(c, found.get(&h.to_lowercase())?)))).collect();
            ok(json!({ "files": files }))
        }).await,
        (Method::Post, ["updates"]) => apart(async {
            #[derive(Deserialize)] struct A { hashes: Vec<String>, #[serde(default)] loaders: Vec<String>, #[serde(default)] game_versions: Vec<String> }
            #[derive(Deserialize)] struct Hit { hash: String, project_id: String }
            let a: A = read(req).await?;
            if a.hashes.is_empty() || a.hashes.len() > 200 { return stop(400, "Send 1 to 200 hashes.") }
            let list = serde_json::to_string(&a.hashes.iter().map(|h| h.to_lowercase()).collect::<Vec<_>>())?;
            let hits: Vec<Hit> = q!(c, "SELECT j.value AS hash, v.project_id FROM json_each(?) j JOIN files f ON f.sha512 = j.value OR f.sha1 = j.value JOIN versions v ON v.id = f.version_id JOIN projects p ON p.id = v.project_id WHERE v.status = 'published' AND p.status = 'published'", list).all().await?;
            let ids = serde_json::to_string(&hits.iter().map(|h| &h.project_id).collect::<Vec<_>>())?;
            let fits = |v: &Version| (a.loaders.is_empty() || v.loaders().iter().any(|l| a.loaders.contains(l))) && (a.game_versions.is_empty() || v.games().iter().any(|g| a.game_versions.contains(g)));
            let all: Vec<Version> = q!(c, "SELECT v.id, v.project_id, v.number, v.channel, v.changelog, v.loaders, v.game_versions, v.depends, v.status, v.downloads, v.created_at, v.published_at, f.id AS file_id, f.name AS file_name, f.size AS file_size, f.sha512, f.sha1 FROM versions v JOIN files f ON f.version_id = v.id WHERE v.status = 'published' AND v.project_id IN (SELECT value FROM json_each(?)) ORDER BY v.published_at DESC", ids).all().await?;
            let mut newest: std::collections::HashMap<String, Version> = Default::default();
            for v in all { if !newest.contains_key(&v.project_id) && fits(&v) { newest.insert(v.project_id.clone(), v); } }
            with_targets(c, &mut newest.values_mut().collect::<Vec<_>>()).await?;
            let mut out = serde_json::Map::new();
            for h in hits { if let Some(v) = newest.get(&h.project_id) { out.insert(h.hash, version(c, v)); } }
            ok(Value::Object(out))
        }).await,

        (_, ["me"]) if get => apart(async { let u = gate.need("read")?; ok(json!({ "id": u.id, "username": u.username, "bio": u.bio, "scopes": gate.0.as_ref().map(|k| k.scopes.split(' ').collect::<Vec<_>>()) })) }).await,
        (_, ["me", "projects"]) if get => apart(async { let u = gate.need("read")?; ok(json!(many(c, &projects_of(c, &u.id, true).await?).await?)) }).await,
        (_, ["me", "notifications"]) if get => apart(async { let u = gate.need("read")?; ok(json!(notes(c, &u.id).await?.iter().map(|n| json!({ "kind": n.kind, "title": n.title, "body": n.body, "url": format!("{}{}", c.base, n.url), "seen": n.seen == 1, "created_at": iso(n.created_at) })).collect::<Vec<_>>())) }).await,

        (Method::Post, ["project"]) => apart(async { let u = gate.need("drafts")?; let p = create_project(c, u, read(req).await?, Via::Api).await?; json(201, &with_edit(c, &p, whole(c, &p).await?)) }).await,
        (_, ["project", r]) if get => apart(async { let p = get_project(c, r, gate.who()).await?; ok(whole(c, &p).await?) }).await,
        (Method::Patch, ["project", r]) => apart(async {
            let p = own_project(c, r, gate.need("drafts")?).await?;
            if !p.open() { gate.need("publish")?; }
            update_project(c, &p, read(req).await?, Via::Api).await?;
            let p = get_project(c, &p.id, gate.0.as_ref().map(|k| &k.user)).await?;
            ok(whole(c, &p).await?)
        }).await,
        (Method::Delete, ["project", r]) => apart(async { let u = gate.need("delete")?; let p = own_project(c, r, u).await?; owner_only(&p, u)?; delete_project(c, &p).await?; ok(json!({ "ok": true })) }).await,
        (Method::Put, ["project", r, "icon"]) => apart(async { let p = own_project(c, r, gate.need("drafts")?).await?; if !p.open() { gate.need("publish")?; } set_icon(c, &p, body_bytes(cx, req).await?, Via::Api).await?; ok(json!({ "ok": true })) }).await,
        (Method::Put, ["project", r, "gallery"]) => apart(async { let p = own_project(c, r, gate.need("drafts")?).await?; if !p.open() { gate.need("publish")?; } add_shot(c, &p, body_bytes(cx, req).await?, q.get("title"), Via::Api).await?; ok(json!({ "ok": true })) }).await,
        (Method::Post, ["project", r, "publish"]) => apart(async { let u = gate.need("publish")?; let p = own_project(c, r, u).await?; ok(json!({ "status": submit_project(c, u, &p).await? })) }).await,
        (Method::Put | Method::Delete, ["project", r, "follow"]) => apart(async { let u = gate.need("social")?; let on = cx.method == Method::Put; set_follow(c, u, &get_project(c, r, Some(u)).await?, on).await?; ok(json!({ "following": on })) }).await,
        (_, ["project", r, "downloads"]) if get => apart(async {
            let p = own_project(c, r, gate.need("read")?).await?;
            ok(json!(fill_days(days_query(c, "= ?", &p.id)?.all().await?).iter().map(|d| json!({ "day": &iso(d.day * DAY)[..10], "downloads": d.downloads })).collect::<Vec<_>>()))
        }).await,
        (_, ["project", r, "versions" | "latest"]) if get => apart(async {
            let p = get_project(c, r, gate.who()).await?;
            let (l, g, ch) = (q.all("loader"), q.all("version"), q.get("channel"));
            let list = versions(c, &p, gate.who()).await?;
            let mut fits = list.iter().filter(|v| (l.is_empty() || v.loaders().iter().any(|x| l.contains(x))) && (g.is_empty() || v.games().iter().any(|x| g.contains(x))) && (ch.is_empty() || v.channel == ch));
            if seg[2] == "versions" { return ok(json!(fits.map(|v| version(c, v)).collect::<Vec<_>>())) }
            match fits.find(|v| v.public()) { Some(v) => ok(version(c, v)), None => stop(404, "No public version fits that.") }
        }).await,
        (_, ["project", r, "gallery"]) if get => apart(async {
            let p = get_project(c, r, gate.who()).await?;
            let shots: Vec<Shot> = shots_query(c, &p.id)?.all().await?;
            ok(json!(shots.iter().map(|s| json!({ "id": s.id, "title": s.title, "url": format!("{}/{}", c.base, s.r2_key) })).collect::<Vec<_>>()))
        }).await,
        (_, ["project", r, "members"]) if get => apart(async {
            let p = get_project(c, r, gate.who()).await?;
            let people: Vec<Member> = members_query(c, &p.id)?.all().await?;
            let face = |name: &str, avatar: &Option<String>, role: &str| json!({ "username": name, "avatar": avatar.as_ref().map(|k| format!("{}/{k}", c.base)), "role": role, "url": format!("{}/user/{name}", c.base) });
            let owner = user_row(c, "u.id = ?", &p.owner_id)?.one::<User>().await?;
            let mut out: Vec<Value> = owner.iter().map(|o| face(&o.username, &o.avatar_key, if o.org == 1 { "organization" } else { "owner" })).collect();
            out.extend(people.iter().filter(|m| m.accepted == 1).map(|m| face(&m.username, &m.avatar_key, "member")));
            ok(json!(out))
        }).await,
        (Method::Post, ["project", r, "version"]) => apart(async { let p = own_project(c, r, gate.need("drafts")?).await?; json(201, &version(c, &create_version(c, &p, read(req).await?, Via::Api).await?)) }).await,
        (Method::Put | Method::Post, ["project", r, "release"]) => release(cx, req, &gate, r).await,

        (_, ["version", id]) if get => apart(async { let v = get_version(c, id).await?; let p = get_project(c, &v.project_id, gate.who()).await?; if !v.public() && !can_edit(&p, gate.who()) { return stop(404, "There's no version here.") } ok(version(c, &v)) }).await,
        (_, ["version", id, "contents"]) if get => apart(async { let v = get_version(c, id).await?; let p = get_project(c, &v.project_id, gate.who()).await?; if !v.public() && !can_edit(&p, gate.who()) { return stop(404, "There's no version here.") } ok(json!(parts(c, &v.id).await?.iter().map(|x| json!({ "name": x.name, "file": x.file, "type": x.kind, "url": (!x.url.is_empty()).then(|| if x.url.starts_with('/') { format!("{}{}", c.base, x.url) } else { x.url.clone() }), "optional": x.optional, "bundled": x.bundled })).collect::<Vec<_>>())) }).await,
        (Method::Patch, ["version", id]) => apart(async { let (p, v) = own_version(c, id, gate.need("drafts")?).await?; if !v.open() { gate.need("publish")?; } update_version(c, &p, &v, read(req).await?, Via::Api).await?; ok(version(c, &get_version(c, id).await?)) }).await,
        (Method::Patch, ["version", id, "depends"]) => apart(async {
            #[derive(Deserialize)] struct A { depends: Vec<Pick> }
            let (p, v) = own_version(c, id, gate.need("drafts")?).await?;
            // It counts for the project's public versions too.
            if !p.open() { gate.need("publish")?; }
            pick(c, &p, &v, read::<A>(req).await?.depends).await?;
            ok(version(c, &get_version(c, id).await?))
        }).await,
        (Method::Put, ["version", id, "file"]) => apart(async {
            let (p, v) = own_version(c, id, gate.need("drafts")?).await?;
            let r = upload(cx, req, &p, &v, q.get("name")).await?;
            ok(json!({ "check": r.verdict, "findings": r.findings, "detected": r.detected }))
        }).await,
        (Method::Post, ["version", id, "publish"]) => apart(async { let u = gate.need("publish")?; let (p, v) = own_version(c, id, u).await?; ok(json!({ "status": submit_version(c, u, &p, &v).await? })) }).await,
        (Method::Delete, ["version", id]) => apart(async { let (p, v) = own_version(c, id, gate.need("delete")?).await?; delete_version(c, &p, &v).await?; ok(json!({ "ok": true })) }).await,
        _ => stop(404, format!("There's nothing at this address. The guide is at {}/api", c.base)),
    }
}
fn with_edit(c: &Core, p: &Project, mut v: Value) -> Value { v["edit"] = json!(format!("{}/manage/{}", c.base, p.id)); v }

/// Streams the file from the request straight into storage.
pub async fn upload(cx: &Cx, req: &Request, p: &Project, v: &Version, name: &str) -> Res<fetch_core::scan::Report> {
    let size = content_length(cx)?;
    input::file_size(p.kind, size)?;
    let Some(s) = req.inner().body() else { return stop(400, "The request has no file in it.") };
    store_file(&cx.core, p, v, name, Body::Stream(s), size).await
}

/// One request from a build script: the file goes in, a version comes out. What isn't said is read from the file.
async fn release(cx: &Cx, req: &mut Request, gate: &Gate, r: &str) -> Res<Response> {
    let (c, q) = (&cx.core, &cx.query);
    let u = gate.need("drafts")?;
    let publish = matches!(q.get("publish"), "1" | "true");
    if publish { gate.need("publish")?; }
    let p = own_project(c, r, u).await?;
    let known = games(c).await?;
    let (g, l) = (q.all("versions"), q.all("loaders"));
    let named = !q.get("number").is_empty();
    // The real number may only be in the file, which needs a version to belong to first.
    let v = create_version(c, &p, VersionPatch { number: Some(if named { q.get("number").into() } else { format!("upload-{}", new_id()) }), channel: q.has("channel").then(|| q.get("channel").into()), changelog: q.has("changelog").then(|| q.text("changelog")), loaders: (!l.is_empty()).then(|| l.clone()), game_versions: Some(if g.is_empty() { vec![known[0].clone()] } else { g.clone() }) }, Via::Api).await?;
    let work = async {
        let name = if q.get("name").is_empty() { format!("{}-{}{}", p.slug, if named { &v.number } else { "build" }, p.kind.ext()) } else { q.get("name").into() };
        let report = upload(cx, req, &p, &v, &name).await?;
        let d = &report.detected;
        let mut fix = VersionPatch::default();
        if !named { fix.number = Some(match &d.version { Some(n) => cut(&n.chars().map(|c| if c.is_ascii_alphanumeric() || "_.+-".contains(c) { c } else { '-' }).collect::<String>(), 32).into(), None => return stop(400, "The file doesn't say its version. Add ?number=1.2.0 to the address.") }) }
        if l.is_empty() && !d.loaders.is_empty() { fix.loaders = Some(d.loaders.iter().filter(|x| p.kind.loaders().contains(&x.as_str())).cloned().collect()) }
        if g.is_empty() && let Some(i) = d.api.as_ref().and_then(|a| known.iter().position(|k| k == a)) { fix.game_versions = Some(if p.kind == Kind::Plugin { known[..=i].to_vec() } else { vec![known[i].clone()] }) }
        update_version(c, &p, &v, fix, Via::Api).await?;
        let v = get_version(c, &v.id).await?;
        let status = if publish { submit_version(c, u, &p, &v).await? } else { "draft" };
        Ok(json!({ "status": status, "check": report.verdict, "findings": report.findings, "version": version(c, &get_version(c, &v.id).await?), "edit": format!("{}/manage/{}/versions/{}", c.base, p.id, v.id) }))
    };
    match work.await { Ok(v) => json(201, &v), Err(e) => { if let Ok(v) = get_version(c, &v.id).await && v.open() { delete_version(c, &p, &v).await? } Err(e) } }
}
