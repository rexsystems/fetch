//! Projects, versions and files: finding, writing, checking and publishing them.
use crate::auth::{USER, taken};
use crate::auto::announce;
use crate::core::*;
use crate::q;
use fetch_core::catalog::*;
use fetch_core::depends::{FORGET_NAMES, KEEP_NAMES, TARGETS};
use fetch_core::model::*;
use fetch_core::scan::{Part, Report};
use fetch_core::util::*;
use fetch_core::views::manage::missing;
use fetch_core::{input, markdown};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use worker::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Via { Web, Mcp, Import, Api }
impl Via { fn id(self) -> &'static str { match self { Via::Web => "web", Via::Mcp => "mcp", Via::Import => "import", Via::Api => "api" } } }

/// What a card needs. The description stays out, since it can be 60 KB.
pub const CARD: &str = "p.id, p.slug, p.owner_id, p.kind, p.title, p.summary, p.icon_key, p.ai, p.ai_stated, p.ai_note, p.license, p.status, p.downloads, p.follows, p.created_at, p.updated_at, p.published_at, p.side, p.made_by, p.mirror, u.username AS owner, u.org AS owner_org";
const FROM: &str = "FROM projects p JOIN users u ON u.id = p.owner_id";
const COLUMNS: &str = "v.id, v.project_id, v.number, v.channel, v.changelog, v.loaders, v.game_versions, v.depends, v.status, v.downloads, v.created_at, v.published_at, f.id AS file_id, f.name AS file_name, f.size AS file_size, f.sha512, f.sha1, f.r2_key, f.scan, f.scan_report, json_array_length(v.contents) AS holds";
fn version_sql() -> String { format!("SELECT {COLUMNS}, {TARGETS} AS targets FROM versions v LEFT JOIN files f ON f.version_id = v.id") }
const OPEN: &str = "('draft','rejected')";
/// Who may edit a project, and who may also delete it or give it away. The project is p and the person is ?2.
pub const MINE: &str = "(p.owner_id = ?2 OR EXISTS (SELECT 1 FROM project_members m WHERE m.project_id = p.id AND m.user_id = ?2 AND m.accepted = 1) OR EXISTS (SELECT 1 FROM org_members o WHERE o.org_id = p.owner_id AND o.user_id = ?2 AND o.accepted = 1))";
pub const BOSS: &str = "(p.owner_id = ?2 OR EXISTS (SELECT 1 FROM org_members o WHERE o.org_id = p.owner_id AND o.user_id = ?2 AND o.accepted = 1 AND o.role = 'owner'))";
/// The people behind an owner: the person, or the owners of the organization.
const BEHIND: &str = "(id = ?1 AND org = 0 OR id IN (SELECT user_id FROM org_members WHERE org_id = ?1 AND role = 'owner' AND accepted = 1))";

// ---------------------------------------------------------------- the list of Minecraft versions

thread_local!(static GAMES: RefCell<Option<(i64, Vec<String>)>> = const { RefCell::new(None) });
/// Kept in memory for an hour, since every page needs it.
pub async fn games(c: &Core) -> Res<Vec<String>> {
    if let Some(l) = GAMES.with_borrow(|g| g.as_ref().filter(|g| now() - g.0 < 3_600_000).map(|g| g.1.clone())) { return Ok(l) }
    let v: Option<String> = q!(c, "SELECT value FROM settings WHERE key = 'game_versions'").value("value").await?;
    let list = v.map(|v| json_list(&v)).filter(|l| !l.is_empty()).unwrap_or_else(|| GAME_VERSIONS.iter().map(|s| s.to_string()).collect());
    GAMES.set(Some((now(), list.clone())));
    Ok(list)
}
async fn refresh_games(c: &Core) -> Res<()> {
    #[derive(Deserialize)] struct V { id: String, r#type: String }
    #[derive(Deserialize)] struct M { versions: Vec<V> }
    let mut r = get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json", &[]).await?;
    if r.status_code() != 200 { return Err(Oops::Bug(format!("Mojang manifest: HTTP {}", r.status_code()))) }
    let mut list: Vec<String> = r.json::<M>().await?.versions.into_iter().filter(|v| v.r#type == "release").map(|v| v.id).collect();
    if list.len() < 40 { return Err(Oops::Bug("Mojang manifest looks incomplete".into())) }
    if let Some(i) = list.iter().position(|v| v == "1.8") { list.truncate(i + 1) }
    q!(c, "INSERT INTO settings (key, value) VALUES ('game_versions', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", serde_json::to_string(&list)?).run().await?;
    Ok(())
}

// ---------------------------------------------------------------- reading

pub fn can_edit(p: &Project, u: Option<&User>) -> bool { p.mine == 1 || u.is_some_and(|u| u.is_mod()) }

/// A project and everything about it, if this person may see it.
pub async fn get_project(c: &Core, r: &str, u: Option<&User>) -> Res<Project> {
    let me = u.map_or("", |u| &u.id);
    let p: Option<Project> = q!(c, format!("SELECT {CARD}, p.body, p.body_html, p.links, p.review_note, p.pending, p.created_via, p.sync,
        {MINE} AS mine, {BOSS} AS boss {FROM} WHERE p.slug = ?1 OR p.id = ?1 LIMIT 1"), r, me).one().await?;
    match p { Some(p) if p.public() || can_edit(&p, u) => Ok(p), _ => stop(404, "There's no project here.") }
}
/// For changing something. Moderators act through review, not by editing other people's work.
pub async fn own_project(c: &Core, r: &str, u: &User) -> Res<Project> {
    let p = get_project(c, r, Some(u)).await?;
    if p.mine == 1 { Ok(p) } else { stop(403, "Only the people on this project can change it.") }
}
pub fn owner_only(p: &Project, u: &User) -> Res<()> { if p.boss == 1 || p.owner_id == u.id { Ok(()) } else { stop(403, "Only the owner can do that.") } }

/// The description as HTML. Made once when it's saved, and here for projects from before that.
pub async fn with_html(c: &Core, mut p: Project) -> Res<Project> {
    if p.body_html.is_none() {
        let html = markdown::render(&p.body);
        q!(c, "UPDATE projects SET body_html = ? WHERE id = ? AND body = ?", &html, &p.id, &p.body).run().await?;
        p.body_html = Some(html);
    }
    Ok(p)
}

pub fn versions_query(c: &Core, id: &str, all: bool) -> Res<Query> {
    Ok(q!(c, format!("{} WHERE v.project_id = ? {} ORDER BY COALESCE(v.published_at, v.created_at) DESC, v.created_at DESC LIMIT 200", version_sql(), if all { "" } else { "AND v.status = 'published'" }), id))
}
pub async fn versions(c: &Core, p: &Project, u: Option<&User>) -> Res<Vec<Version>> { versions_query(c, &p.id, can_edit(p, u))?.all().await }
pub async fn get_version(c: &Core, id: &str) -> Res<Version> { match q!(c, format!("{} WHERE v.id = ?", version_sql()), id).one().await? { Some(v) => Ok(v), None => stop(404, "There's no version here.") } }
/// The public versions these hashes belong to, by the hash in lowercase, in one query.
pub async fn versions_by_hash(c: &Core, hashes: &[String]) -> Res<HashMap<String, Version>> {
    #[derive(Deserialize)] struct Hit { hash: String, #[serde(flatten)] v: Version }
    let list: HashSet<String> = hashes.iter().map(|h| h.to_lowercase()).filter(|h| matches!(h.len(), 40 | 128)).collect();
    if list.is_empty() { return Ok(HashMap::new()) }
    let hits: Vec<Hit> = q!(c, format!("SELECT j.value AS hash, {COLUMNS}, {TARGETS} AS targets FROM json_each(?) j JOIN files f ON f.sha512 = j.value OR f.sha1 = j.value JOIN versions v ON v.id = f.version_id JOIN projects p ON p.id = v.project_id WHERE v.status = 'published' AND p.status = 'published' ORDER BY f.rowid"), serde_json::to_string(&list)?).all().await?;
    let mut out = HashMap::new();
    for h in hits { out.entry(h.hash).or_insert(h.v); }
    Ok(out)
}
pub async fn parts(c: &Core, version: &str) -> Res<Vec<Part>> { let s: Option<String> = q!(c, "SELECT contents FROM versions WHERE id = ?", version).value("contents").await?; Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()) }
pub async fn own_version(c: &Core, id: &str, u: &User) -> Res<(Project, Version)> { let v = get_version(c, id).await?; Ok((own_project(c, &v.project_id, u).await?, v)) }

pub fn tags_query(c: &Core, ids: &[&str]) -> Res<Query> { Ok(q!(c, "SELECT project_id, kind, value FROM project_tags WHERE project_id IN (SELECT value FROM json_each(?))", serde_json::to_string(ids)?)) }
pub async fn tags(c: &Core, list: &[Project]) -> Res<TagMap> { if list.is_empty() { return Ok(TagMap::new()) } Ok(tag_map(tags_query(c, &list.iter().map(|p| &p.id[..]).collect::<Vec<_>>())?.all().await?)) }
pub async fn tags_of(c: &Core, p: &Project) -> Res<Tags> { Ok(tags(c, std::slice::from_ref(p)).await?.remove(&p.id).unwrap_or_default()) }
pub fn shots_query(c: &Core, id: &str) -> Res<Query> { Ok(q!(c, "SELECT id, r2_key, title FROM gallery WHERE project_id = ? ORDER BY created_at", id)) }
pub fn members_query(c: &Core, id: &str) -> Res<Query> { Ok(q!(c, "SELECT m.user_id, u.username, u.avatar_key, m.accepted, 'member' AS role FROM project_members m JOIN users u ON u.id = m.user_id WHERE m.project_id = ? ORDER BY m.created_at", id)) }

pub async fn projects_of(c: &Core, user: &str, all: bool) -> Res<Vec<Project>> {
    let cols = "p.pending IS NOT NULL AS has_pending, CASE WHEN p.pending IS NULL THEN NULL ELSE '1' END AS pending, p.created_via, p.review_note, p.sync";
    let w = if all { "p.owner_id = ?1 OR p.id IN (SELECT project_id FROM project_members WHERE user_id = ?1 AND accepted = 1) OR p.owner_id IN (SELECT org_id FROM org_members WHERE user_id = ?1 AND accepted = 1)" } else { "p.status = 'published' AND (p.owner_id = ?1 OR p.id IN (SELECT project_id FROM project_members WHERE user_id = ?1 AND accepted = 1))" };
    q!(c, format!("SELECT {CARD}, {cols} {FROM} WHERE {w} ORDER BY p.updated_at DESC LIMIT 300"), user).all().await
}

/// The WHERE part of a search. `skip` leaves out one filter, so its choices can be counted as if it were changed.
struct Filter { from: &'static str, w: Vec<String>, args: Vec<String>, ranked: bool }
fn filter(s: &Search, skip: &str) -> Option<Filter> {
    let mut w = vec!["p.status = 'published'".to_string()];
    let mut args: Vec<String> = vec![];
    let terms = input::search_terms(&s.q);
    if terms.is_none() && !s.q.trim().is_empty() { return None }
    let from = if terms.is_some() { "FROM projects_fts f JOIN projects p ON p.id = f.project_id JOIN users u ON u.id = p.owner_id" } else { FROM };
    if let Some(t) = &terms { w.push("projects_fts MATCH ?".into()); args.push(t.clone()) }
    if let Some(k) = s.kind.filter(|_| skip != "kind") { w.push("p.kind = ?".into()); args.push(k.id().into()) }
    if !s.license.is_empty() && skip != "license" { w.push("p.license = ?".into()); args.push(s.license.clone()) }
    match s.ai.as_str() { "none" => w.push("p.ai = 'none' AND p.ai_stated = 1".into()), "not-generated" => w.push("p.ai != 'generated'".into()), "generated" => w.push("p.ai = 'generated'".into()), _ => {} }
    match s.side.as_str() { "client" | "server" => { w.push("p.side IN (?, 'either')".into()); args.push(s.side.clone()) } "both" => w.push("p.side = 'both'".into()), _ => {} }
    if let Some(days) = updated_days(&s.updated) { w.push(format!("p.updated_at >= {}", now() - days * DAY)) }
    if s.stable { w.push("EXISTS (SELECT 1 FROM versions v WHERE v.project_id = p.id AND v.status = 'published' AND v.channel = 'release')".into()) }
    if s.source { w.push("COALESCE(json_extract(p.links, '$.source'), '') != ''".into()) }
    // Categories narrow the list; loaders and game versions mean "works on any of these".
    for x in s.categories.iter().take(6) { w.push("EXISTS (SELECT 1 FROM project_tags t WHERE t.project_id = p.id AND t.kind = 'category' AND t.value = ?)".into()); args.push(x.clone()) }
    let without: Vec<&String> = s.without.iter().filter(|x| !s.categories.contains(x)).take(10).collect();
    if !without.is_empty() { w.push("NOT EXISTS (SELECT 1 FROM project_tags t WHERE t.project_id = p.id AND t.kind = 'category' AND t.value IN (SELECT value FROM json_each(?)))".into()); args.push(serde_json::to_string(&without).ok()?) }
    for (kind, list) in [("loader", &s.loaders), ("game", &s.games)] {
        if list.is_empty() || skip == kind { continue }
        w.push(format!("EXISTS (SELECT 1 FROM project_tags t WHERE t.project_id = p.id AND t.kind = '{kind}' AND t.value IN (SELECT value FROM json_each(?)))"));
        args.push(serde_json::to_string(&list[..list.len().min(30)]).ok()?);
    }
    Some(Filter { from, w, args, ranked: terms.is_some() })
}
fn to_args(list: &[String], more: &[i64]) -> Vec<Arg> { list.iter().map(Arg::from).chain(more.iter().map(|n| Arg::from(*n))).collect() }

/// The queries for one page of results: how many there are, and the page itself.
pub fn search_queries(c: &Core, s: &Search) -> Res<Option<(Query, Query)>> {
    let Some(f) = filter(s, "") else { return Ok(None) };
    let order = match s.sort.as_str() {
        "downloads" => "p.downloads DESC", "follows" => "p.follows DESC", "newest" => "p.published_at DESC", "updated" => "p.updated_at DESC", "trending" => "p.trend DESC, p.downloads DESC", "name" => "p.title COLLATE NOCASE",
        _ if f.ranked => "bm25(projects_fts, 0, 10, 3, 6) - ln(p.downloads + 2) / 4", _ => "p.downloads DESC",
    };
    let (w, from, limit) = (f.w.join(" AND "), f.from, if s.limit > 0 { s.limit.min(100) } else { 24 });
    Ok(Some((Query::new(&c.db, &format!("SELECT count(*) n {from} WHERE {w}"), to_args(&f.args, &[]))?, Query::new(&c.db, &format!("SELECT {CARD} {from} WHERE {w} ORDER BY {order}, p.id LIMIT ? OFFSET ?"), to_args(&f.args, &[limit, (s.page.max(1) - 1) * limit]))?)))
}

/// One count per choice, for the filters next to the results.
fn facet_queries(c: &Core, s: &Search) -> Res<Vec<(&'static str, Query)>> {
    let mut out = vec![];
    let tag = |kind: &'static str| -> Res<Option<(&'static str, Query)>> {
        let Some(f) = filter(s, kind) else { return Ok(None) };
        let sql = format!("SELECT x.value AS v, count(*) AS n {} JOIN project_tags x ON x.project_id = p.id AND x.kind = '{kind}' WHERE {} GROUP BY x.value", f.from, f.w.join(" AND "));
        Ok(Some((kind, Query::new(&c.db, &sql, to_args(&f.args, &[]))?)))
    };
    if s.kind.is_some() { out.extend(tag("category")?); if s.kind.is_some_and(|k| !k.loaders().is_empty()) { out.extend(tag("loader")?) } }
    out.extend(tag("game")?);
    if s.kind.is_none() || s.typed { if let Some(f) = filter(s, "kind") { out.push(("kind", Query::new(&c.db, &format!("SELECT p.kind AS v, count(*) AS n {} WHERE {} GROUP BY p.kind", f.from, f.w.join(" AND ")), to_args(&f.args, &[]))?)) } }
    if let Some(f) = filter(s, "license") { out.push(("license", Query::new(&c.db, &format!("SELECT p.license AS v, count(*) AS n {} WHERE {} GROUP BY p.license", f.from, f.w.join(" AND ")), to_args(&f.args, &[]))?)) }
    Ok(out)
}

pub async fn search(c: &Core, s: &Search, facets: bool) -> Res<Hits> {
    let limit = if s.limit > 0 { s.limit.min(100) } else { 24 };
    let Some((n, list)) = search_queries(c, s)? else { return Ok(Hits { list: vec![], total: 0, page: 1, pages: 1, facets: Facets::default() }) };
    let more = if facets { facet_queries(c, s)? } else { vec![] };
    let names: Vec<&str> = more.iter().map(|m| m.0).collect();
    let r = c.batch([n, list].into_iter().chain(more.into_iter().map(|m| m.1)).collect()).await?;
    #[derive(Deserialize)] struct N { n: i64 }
    #[derive(Deserialize)] struct Count { v: String, n: i64 }
    let total = r[0].results::<N>()?.first().map_or(0, |n| n.n);
    let mut f = Facets::default();
    for (name, res) in names.iter().zip(&r[2..]) {
        let into = match *name { "kind" => &mut f.kind, "category" => &mut f.category, "loader" => &mut f.loader, "game" => &mut f.game, _ => &mut f.license };
        for x in res.results::<Count>()? { into.insert(x.v, x.n); }
    }
    Ok(Hits { list: r[1].results()?, total, page: s.page.max(1), pages: ((total + limit - 1) / limit).max(1), facets: f })
}

// ---------------------------------------------------------------- writing projects

fn index(c: &Core, id: &str) -> Res<Vec<Query>> {
    Ok(vec![q!(c, "DELETE FROM projects_fts WHERE project_id = ?", id), q!(c, "INSERT INTO projects_fts (project_id, title, summary, slug) SELECT id, title, summary, slug FROM projects WHERE id = ?", id)])
}
fn set_categories(c: &Core, id: &str, list: &[String]) -> Res<Vec<Query>> {
    Ok(vec![q!(c, "DELETE FROM project_tags WHERE project_id = ? AND kind = 'category'", id), q!(c, "INSERT INTO project_tags (project_id, kind, value) SELECT ?, 'category', value FROM json_each(?)", id, serde_json::to_string(list)?)])
}
fn version_tags(c: &Core, id: &str) -> Res<Vec<Query>> {
    let add = |kind: &str, col: &str| Ok::<_, Oops>(q!(c, format!("INSERT OR IGNORE INTO project_tags (project_id, kind, value) SELECT v.project_id, '{kind}', j.value FROM versions v, json_each(v.{col}) j WHERE v.project_id = ? AND v.status = 'published'"), id));
    Ok(vec![q!(c, "DELETE FROM project_tags WHERE project_id = ? AND kind IN ('loader','game')", id), add("loader", "loaders")?, add("game", "game_versions")?, q!(c, FORGET_NAMES, id), q!(c, KEEP_NAMES, id)])
}

pub async fn create_project(c: &Core, u: &User, new: NewProject, via: Via) -> Res<Project> {
    let d = input::new_project(new)?;
    let p = d.page;
    if q!(c, "SELECT count(*) n FROM projects WHERE owner_id = ? AND status != 'published'", &u.id).count().await? >= 100 { return stop(400, "You have 100 unpublished projects. Publish or delete some first.") }
    let title = p.title.unwrap_or_default();
    let wanted = d.slug.filter(|s| !s.trim().is_empty());
    let base = slugify(wanted.as_deref().unwrap_or(&title));
    if base.len() < 3 { return stop(400, "Pick an address with at least 3 letters or numbers.") }
    let mut slug = base.clone();
    for i in 2.. {
        if !["new", "edit", "settings", "versions", "admin", "api", "mcp"].contains(&&slug[..]) && q!(c, "SELECT 1 n FROM projects WHERE slug = ?", &slug).count().await? == 0 { break }
        if wanted.is_some() && matches!(via, Via::Web | Via::Api) { return stop(409, format!("The address \"{slug}\" is taken. Pick another one.")) }
        slug = if i < 6 { format!("{base}-{i}") } else { format!("{base}-{}", random_id(4).to_lowercase()) };
    }
    let id = new_id();
    let body = p.body.unwrap_or_default();
    let mut list = vec![q!(c, "INSERT INTO projects (id, slug, owner_id, type, kind, title, summary, body, body_html, ai, ai_note, license, links, side, created_via, created_at, updated_at) VALUES (?,?,?,'plugin',?,?,?,?,?,?,?,?,?,?,?,?,?)",
        &id, &slug, &u.id, d.r#type.id(), title, p.summary.unwrap_or_default(), &body, markdown::render(&body), p.ai.unwrap_or_default(), p.ai_note.unwrap_or_default(), p.license.unwrap_or_else(|| "ARR".into()), serde_json::to_string(&p.links.unwrap_or_default())?, p.side.unwrap_or_default(), via.id(), now(), now())];
    list.extend(set_categories(c, &id, &p.categories.unwrap_or_default())?);
    list.extend(index(c, &id)?);
    c.batch(list).await?;
    get_project(c, &id, Some(u)).await
}

/// Drafts change right away. Once a project is public or in review, an AI's changes wait for the owner. Says whether it was applied.
pub async fn update_project(c: &Core, p: &Project, patch: ProjectPatch, via: Via) -> Res<bool> {
    let d = input::patch(p.kind, patch)?;
    if serde_json::to_string(&d)? == "{}" { return stop(400, "There's nothing to change.") }
    if via == Via::Mcp && !p.open() {
        let mut all = serde_json::to_value(p.pending().unwrap_or_default())?;
        for (k, v) in serde_json::to_value(&d)?.as_object().into_iter().flatten() { all[k] = v.clone() }
        let mut list = vec![q!(c, "UPDATE projects SET pending = ? WHERE id = ?", all.to_string(), &p.id)];
        if p.pending.is_none() { list.push(notify_owner(c, p, "suggestion", &format!("Your AI wants to change {}", p.title), "Read the changes, then accept or discard them.", &format!("/manage/{}", p.id))?) }
        c.batch(list).await?;
        return Ok(false);
    }
    write_patch(c, p, d, false).await?;
    Ok(true)
}

async fn write_patch(c: &Core, p: &Project, d: ProjectPatch, clear: bool) -> Res<()> {
    let mut set = vec!["updated_at = ?".to_string()];
    // Whoever turned the releases on trusted that repository, not whichever one comes next.
    if !p.sync.is_empty() && d.links.as_ref().is_some_and(|l| l.source != p.links().source) { set.push("sync = '', sync_note = 'Off, because the source code link changed.'".into()) }
    let mut args = vec![Arg::from(now())];
    if d.ai.is_some() { set.push("ai_stated = 1".into()) }
    if clear { set.push("pending = NULL".into()) }
    if let Some(b) = &d.body { set.push("body_html = ?".into()); args.push(markdown::render(b).into()) }
    for (k, v) in [("title", d.title), ("summary", d.summary), ("body", d.body), ("license", d.license), ("ai", d.ai), ("ai_note", d.ai_note), ("side", d.side), ("links", d.links.map(|l| serde_json::to_string(&l)).transpose()?)] {
        if let Some(v) = v { set.push(format!("{k} = ?")); args.push(v.into()) }
    }
    args.push((&p.id).into());
    let mut list = vec![Query::new(&c.db, &format!("UPDATE projects SET {} WHERE id = ?", set.join(", ")), args)?];
    if let Some(x) = &d.categories { list.extend(set_categories(c, &p.id, x)?) }
    list.extend(index(c, &p.id)?);
    c.batch(list).await?;
    Ok(())
}

pub async fn resolve_pending(c: &Core, p: &Project, apply: bool) -> Res<()> {
    let Some(d) = p.pending() else { return stop(400, "There are no suggested changes left.") };
    if apply { return write_patch(c, p, input::patch(p.kind, d)?, true).await }
    q!(c, "UPDATE projects SET pending = NULL WHERE id = ?", &p.id).run().await?;
    Ok(())
}

pub async fn delete_project(c: &Core, p: &Project) -> Res<()> {
    #[derive(Deserialize)] struct K { k: String }
    let mut keys: Vec<String> = q!(c, "SELECT f.r2_key k FROM files f JOIN versions v ON v.id = f.version_id WHERE v.project_id = ?1 UNION SELECT r2_key FROM gallery WHERE project_id = ?1", &p.id).all::<K>().await?.into_iter().map(|k| k.k).collect();
    keys.extend(p.icon_key.clone());
    c.batch(vec![q!(c, "DELETE FROM projects_fts WHERE project_id = ?", &p.id), q!(c, "DELETE FROM projects WHERE id = ?", &p.id)]).await?;
    for part in keys.chunks(1000) { c.files()?.delete_multiple(part.to_vec()).await? }
    Ok(())
}

// ---------------------------------------------------------------- people on a project

pub async fn invite(c: &Core, p: &Project, u: &User, name: &str) -> Res<()> {
    owner_only(p, u)?;
    let who: Option<String> = q!(c, "SELECT id FROM users WHERE username = ? AND banned = 0 AND org = 0", name.trim()).value("id").await?;
    let Some(who) = who.filter(|w| *w != u.id) else { return stop(404, "There's nobody here with that name.") };
    if q!(c, "SELECT count(*) n FROM project_members WHERE project_id = ?", &p.id).count().await? >= 20 { return stop(400, "A project holds 20 members.") }
    if q!(c, "INSERT OR IGNORE INTO project_members (project_id, user_id, created_at) VALUES (?,?,?)", &p.id, &who, now()).run().await? == 0 { return stop(409, "They're already on this project.") }
    notify(c, &who, "invite", &format!("{} invited you to {}", u.username, p.title), "Accept or decline in Settings.", "/settings")?.run().await?;
    Ok(())
}
pub async fn answer_invite(c: &Core, project: &str, u: &User, yes: bool) -> Res<()> {
    let r = if yes { q!(c, "UPDATE project_members SET accepted = 1 WHERE project_id = ? AND user_id = ? AND accepted = 0", project, &u.id) } else { q!(c, "DELETE FROM project_members WHERE project_id = ? AND user_id = ? AND accepted = 0", project, &u.id) };
    if r.run().await? == 0 { stop(404, "That invitation isn't open anymore.") } else { Ok(()) }
}
pub async fn remove_member(c: &Core, p: &Project, u: &User, who: &str) -> Res<()> {
    if who != u.id { owner_only(p, u)? }
    q!(c, "DELETE FROM project_members WHERE project_id = ? AND user_id = ?", &p.id, who).run().await?;
    Ok(())
}
pub async fn hand_over(c: &Core, p: &Project, u: &User, who: &str) -> Res<()> {
    owner_only(p, u)?;
    if q!(c, "SELECT 1 n FROM project_members WHERE project_id = ? AND user_id = ? AND accepted = 1", &p.id, who).count().await? == 0 { return stop(400, "They have to accept your invitation first.") }
    c.batch(vec![q!(c, "UPDATE projects SET owner_id = ? WHERE id = ?", who, &p.id), q!(c, "DELETE FROM project_members WHERE project_id = ? AND user_id = ?", &p.id, who),
        q!(c, "INSERT OR IGNORE INTO project_members (project_id, user_id, accepted, created_at) VALUES (?,?,1,?)", &p.id, &u.id, now()), notify(c, who, "invite", &format!("You own {} now", p.title), &format!("{} handed it over to you.", u.username), &format!("/manage/{}", p.id))?]).await?;
    Ok(())
}

// ---------------------------------------------------------------- versions and files

pub async fn create_version(c: &Core, p: &Project, v: VersionPatch, via: Via) -> Res<Version> {
    let d = input::version(p.kind, VersionPatch { number: Some(v.number.unwrap_or_default().trim().into()), game_versions: Some(v.game_versions.unwrap_or_default()), ..v }, &games(c).await?)?;
    let (id, number) = (new_id(), d.number.unwrap_or_default());
    q!(c, "INSERT INTO versions (id, project_id, number, channel, changelog, loaders, game_versions, created_via, created_at) VALUES (?,?,?,?,?,?,?,?,?)", &id, &p.id, &number, d.channel.unwrap_or_else(|| "release".into()), d.changelog.unwrap_or_default(),
        serde_json::to_string(&d.loaders.unwrap_or_default())?, serde_json::to_string(&d.game_versions)?, via.id(), now()).run().await.map_err(|e| taken(e, &format!("Version {number} already exists.")))?;
    get_version(c, &id).await
}

pub async fn update_version(c: &Core, p: &Project, v: &Version, patch: VersionPatch, via: Via) -> Res<()> {
    let d = input::version(p.kind, patch, &games(c).await?)?;
    if !v.open() {
        if via == Via::Mcp { return stop(400, "This version is already public or in review. Make a new version, or ask the owner to edit it on the site.") }
        if d.number.as_ref().is_some_and(|n| *n != v.number) { return stop(400, "A published version keeps its number. Make a new version instead.") }
    }
    let (mut set, mut args) = (vec![], vec![]);
    let list = |l: Option<Vec<String>>| l.map(|l| serde_json::to_string(&l)).transpose();
    let number = d.number.clone();
    for (k, x) in [("number", d.number), ("channel", d.channel), ("changelog", d.changelog), ("loaders", list(d.loaders)?), ("game_versions", list(d.game_versions)?)] { if let Some(x) = x { set.push(format!("{k} = ?")); args.push(Arg::from(x)) } }
    if set.is_empty() { return Ok(()) }
    args.push((&v.id).into());
    let mut b = vec![Query::new(&c.db, &format!("UPDATE versions SET {} WHERE id = ?", set.join(", ")), args)?];
    b.extend(version_tags(c, &p.id)?);
    c.batch(b).await.map_err(|e| taken(e, &format!("Version {} already exists.", number.unwrap_or_default())))?;
    Ok(())
}

pub async fn delete_version(c: &Core, p: &Project, v: &Version) -> Res<()> {
    let mut b = vec![q!(c, "DELETE FROM versions WHERE id = ?", &v.id)];
    b.extend(version_tags(c, &p.id)?);
    c.batch(b).await?;
    if let Some(k) = &v.r2_key { c.files()?.delete(k).await? }
    Ok(())
}

#[derive(serde::Serialize, Deserialize)]
pub struct Scanned { pub sha512: String, pub sha1: String, pub report: Report }

/// Where a file comes from: straight from the request, or already in memory.
pub enum Body { Stream(web_sys::ReadableStream), Bytes(Vec<u8>) }

/// Keeps a file and checks it. The check happens before anyone can point at the file, and what it found decides who gets to see it.
pub async fn store_file(c: &Core, p: &Project, v: &Version, name: &str, body: Body, size: u64) -> Res<Report> {
    if !v.open() { return stop(400, "A version's file can't change once it's public or in review. Make a new version instead.") }
    let name = input::file_name(p.kind, name)?;
    input::file_size(p.kind, size)?;
    let key = format!("files/{}/{}", v.id, random_id(12));
    let files = c.files()?;
    let data = match body { Body::Stream(s) => Data::ReadableStream(s), Body::Bytes(b) => Data::Bytes(b) };
    let put = files.put(&key, data).http_metadata(HttpMetadata { content_type: Some("application/octet-stream".into()), ..Default::default() }).execute().await;
    if !matches!(&put, Ok(Some(o)) if o.size() == size) {
        console_error!("upload failed: {:?}", put.map(|o| o.map(|o| o.size())));
        files.delete(&key).await?;
        return stop(400, "The upload didn't finish. Try again.");
    }
    let mut r: Scanned = match c.ask(&format!("scan-{}", v.id), "scan", &(p.kind, &key, size)).await {
        Ok(r) => r,
        Err(e) => { // Without a check there's no file: nothing unchecked is ever kept.
            console_error!("check failed: {e:?}");
            files.delete(&key).await?;
            return stop(400, "We couldn't check that file. Try again, or make it smaller.");
        }
    };
    let found = &r.report.findings[..r.report.findings.len().min(40)];
    // Checked again in SQL, so a file can't be swapped in while the version is being published.
    let saved = q!(c, format!("INSERT INTO files (id, version_id, name, size, sha512, sha1, r2_key, scan, scan_report, created_at) SELECT ?, id, ?, ?, ?, ?, ?, ?, ?, ? FROM versions WHERE id = ? AND status IN {OPEN}
        ON CONFLICT(version_id) DO UPDATE SET id = excluded.id, name = excluded.name, size = excluded.size, sha512 = excluded.sha512, sha1 = excluded.sha1, r2_key = excluded.r2_key, scan = excluded.scan, scan_report = excluded.scan_report, created_at = excluded.created_at"),
        new_id(), name, size as i64, &r.sha512, &r.sha1, &key, &r.report.verdict, serde_json::to_string(found)?, now(), &v.id).run().await?;
    if saved == 0 { files.delete(&key).await?; return stop(409, "This version changed while the file was uploading. Reload and try again.") }
    let mut more = vec![q!(c, "UPDATE versions SET depends = ?, names = ?, named = 1, contents = ? WHERE id = ?", serde_json::to_string(&r.report.detected.depends)?, serde_json::to_string(&r.report.detected.names)?, serde_json::to_string(&std::mem::take(&mut r.report.detected.contents))?, &v.id)];
    // What the file says is a first answer. The author's own always wins.
    if let Some(s) = r.report.detected.side.as_ref().filter(|_| p.kind == Kind::Mod) { more.push(q!(c, "UPDATE projects SET side = ? WHERE id = ? AND side = ''", s, &p.id)) }
    c.batch(more).await?;
    if let Some(k) = &v.r2_key { files.delete(k).await? }
    Ok(r.report)
}

// ---------------------------------------------------------------- publishing (never reachable from an AI)

fn went_out(c: &Core, id: &str) -> Res<Vec<Query>> { let mut l = vec![q!(c, "UPDATE projects SET updated_at = ? WHERE id = ?", now(), id)]; l.extend(version_tags(c, id)?); Ok(l) }

pub async fn submit_project(c: &Core, u: &User, p: &Project) -> Res<&'static str> {
    if !p.open() { return stop(400, if p.status == "review" { "This project is already in review." } else { "This project is already public." }) }
    let list = versions(c, p, Some(u)).await?;
    let todo = missing(p, &list, &tags_of(c, p).await?.category);
    if !todo.is_empty() { return stop(400, format!("Before you publish: {}.", todo.join("; "))) }
    let direct = u.trusted == 1 && list.iter().filter(|v| v.open() && v.file_id.is_some()).all(|v| v.scan.as_deref() == Some("clean"));
    if direct {
        let mut b = vec![
            q!(c, format!("UPDATE versions SET status = 'published', published_at = ? WHERE project_id = ? AND status IN {OPEN} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan = 'clean')"), now(), &p.id),
            q!(c, "UPDATE projects SET status = 'published', published_at = COALESCE(published_at, ?), review_note = '' WHERE id = ?", now(), &p.id),
        ];
        b.extend(went_out(c, &p.id)?);
        c.batch(b).await?;
        if let Some(v) = list.iter().find(|v| v.open() && v.file_id.is_some()) { announce(c, p, &v.id).await }
        return Ok("published");
    }
    c.batch(vec![
        q!(c, format!("UPDATE versions SET status = 'review' WHERE project_id = ? AND status IN {OPEN} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan != 'blocked')"), &p.id),
        q!(c, "UPDATE projects SET status = 'review', review_note = '', updated_at = ? WHERE id = ?", now(), &p.id),
    ]).await?;
    Ok("review")
}

pub async fn submit_version(c: &Core, u: &User, p: &Project, v: &Version) -> Res<&'static str> {
    if !p.public() { return stop(400, "Publish the project first. Its versions go out with it.") }
    if !v.open() { return stop(400, "This version is already public or in review.") }
    if v.file_id.is_none() { return stop(400, "Upload a file to this version first.") }
    if v.blocked() { return stop(400, "This file didn't pass the checks. Replace it first.") }
    if !p.kind.loaders().is_empty() && v.loaders().is_empty() { return stop(400, "Pick what this version runs on first.") }
    if u.trusted == 1 && v.scan.as_deref() == Some("clean") {
        let mut b = vec![q!(c, format!("UPDATE versions SET status = 'published', published_at = ? WHERE id = ? AND status IN {OPEN} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan = 'clean')"), now(), &v.id)];
        b.extend(went_out(c, &p.id)?);
        b.push(notify_followers(c, p, &v.number)?);
        c.batch(b).await?;
        announce(c, p, &v.id).await;
        return Ok("published");
    }
    q!(c, format!("UPDATE versions SET status = 'review' WHERE id = ? AND status IN {OPEN}"), &v.id).run().await?;
    Ok("review")
}

pub async fn withdraw(c: &Core, p: &Project) -> Res<()> {
    if p.open() { return stop(400, "This project isn't public.") }
    c.batch(vec![q!(c, "UPDATE versions SET status = 'draft' WHERE project_id = ? AND status = 'review'", &p.id), q!(c, "UPDATE projects SET status = 'draft' WHERE id = ?", &p.id)]).await?;
    Ok(())
}

// ---------------------------------------------------------------- talking to the moderators

pub fn messages_query(c: &Core, id: &str) -> Res<Query> { Ok(q!(c, "SELECT m.staff, u.username AS name, m.body, m.created_at FROM messages m LEFT JOIN users u ON u.id = m.user_id WHERE m.project_id = ? ORDER BY m.created_at DESC LIMIT 100", id)) }
/// Newest first out of the database, oldest first on the page.
pub fn in_order(mut m: Vec<Message>) -> Vec<Message> { m.reverse(); m }
fn message(c: &Core, u: &User, p: &Project, staff: bool, body: &str) -> Res<Query> { Ok(q!(c, "INSERT INTO messages (id, project_id, user_id, staff, body, created_at) VALUES (?,?,?,?,?,?)", new_id(), &p.id, &u.id, staff, body, now())) }

pub async fn talk(c: &Core, u: &User, p: &Project, staff: bool, body: &str) -> Res<()> {
    let body = body.trim();
    if body.is_empty() { return stop(400, "Write something first.") }
    if body.chars().count() > 2000 { return stop(400, "Messages can be up to 2,000 characters.") }
    if staff {
        c.batch(vec![message(c, u, p, true, body)?, q!(c, "UPDATE projects SET asked = 0 WHERE id = ?", &p.id), notify_owner(c, p, "talk", &format!("A moderator wrote about {}", p.title), body, &format!("/manage/{}#talk", p.id))?]).await?;
        return Ok(());
    }
    if q!(c, "SELECT count(*) n FROM messages WHERE project_id = ?1", &p.id).count().await? == 0 && p.status == "draft" { return stop(400, "Send the project for review first. Then there's someone to talk to.") }
    if q!(c, "SELECT count(*) n FROM messages WHERE project_id = ?1 AND staff = 0 AND created_at > COALESCE((SELECT max(created_at) FROM messages WHERE project_id = ?1 AND staff = 1), 0)", &p.id).count().await? >= 8 { return stop(429, "You've sent 8 messages without an answer. A moderator will read them all, so give them a moment.") }
    c.batch(vec![
        // One notification until someone answers, not one for each message.
        q!(c, "INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) SELECT lower(hex(randomblob(8))), id, 'talk', ?1, ?2, ?3, ?4 FROM users WHERE role != 'user' AND banned = 0 AND id != ?5 AND (SELECT asked FROM projects WHERE id = ?6) = 0",
            cut(&format!("{} wrote about {}", u.username, p.title), 120), cut(body, 300), format!("/moderation/{}#talk", p.id), now(), &u.id, &p.id),
        message(c, u, p, false, body)?, q!(c, "UPDATE projects SET asked = 1 WHERE id = ?", &p.id),
    ]).await?;
    Ok(())
}

pub async fn review(c: &Core, u: &User, p: &Project, approve: bool, note: &str) -> Res<()> {
    let note = cut(note.trim(), 1000);
    if !approve {
        if note.is_empty() { return stop(400, "Say what has to change, so the owner can fix it.") }
        c.batch(vec![
            notify_owner(c, p, "changes", &format!("{} needs changes", p.title), note, &format!("/manage/{}", p.id))?,
            q!(c, "UPDATE versions SET status = 'rejected' WHERE project_id = ? AND status = 'review'", &p.id),
            // A new version that fails review doesn't take the whole project down.
            q!(c, "UPDATE projects SET status = CASE WHEN status = 'review' THEN 'rejected' ELSE status END, review_note = ?, asked = 0 WHERE id = ?", note, &p.id),
            message(c, u, p, true, note)?,
        ]).await?;
        return Ok(());
    }
    let list: Vec<Version> = versions_query(c, &p.id, true)?.all::<Version>().await?.into_iter().filter(|v| v.status == "review").collect();
    let waiting: Vec<&str> = list.iter().map(|v| &v.number[..]).collect();
    let mut b = vec![notify_owner(c, p, "approved", &format!("{} is public", p.title), &if !note.is_empty() { note.to_string() } else if waiting.is_empty() { "A moderator approved it.".into() } else { format!("Approved: {}.", waiting.join(", ")) }, &p.url())?];
    if p.public() { for n in &waiting { b.push(notify_followers(c, p, n)?) } }
    b.push(q!(c, "UPDATE versions SET status = 'published', published_at = ? WHERE project_id = ? AND status = 'review'", now(), &p.id));
    b.push(q!(c, "UPDATE projects SET status = 'published', published_at = COALESCE(published_at, ?), review_note = '', asked = 0 WHERE id = ?", now(), &p.id));
    if !note.is_empty() { b.push(message(c, u, p, true, note)?) }
    b.push(q!(c, format!("UPDATE users SET trusted = 1 WHERE {BEHIND}"), &p.owner_id));
    b.extend(went_out(c, &p.id)?);
    c.batch(b).await?;
    for v in list.iter().take(3) { announce(c, p, &v.id).await }
    Ok(())
}

pub async fn take_down(c: &Core, u: &User, p: &Project, note: &str) -> Res<()> {
    let note = cut(note.trim(), 1000);
    if note.is_empty() { return stop(400, "Say why, so the owner knows.") }
    c.batch(vec![q!(c, "UPDATE projects SET status = 'rejected', review_note = ?, asked = 0 WHERE id = ?", note, &p.id), message(c, u, p, true, note)?, q!(c, format!("UPDATE users SET trusted = 0 WHERE {BEHIND}"), &p.owner_id),
        notify_owner(c, p, "changes", &format!("{} was taken down", p.title), note, &format!("/manage/{}", p.id))?]).await?;
    Ok(())
}

// ---------------------------------------------------------------- images and upload links

async fn store_image(c: &Core, data: Vec<u8>) -> Res<String> {
    let (ext, mime) = input::image(&data)?;
    let key = format!("media/{}.{ext}", random_id(16));
    c.files()?.put(&key, data).http_metadata(HttpMetadata { content_type: Some(mime.into()), cache_control: Some("public, max-age=31536000, immutable".into()), ..Default::default() }).execute().await?;
    Ok(key)
}
fn images_locked(p: &Project, via: Via) -> Res<()> { if via == Via::Mcp && !p.open() { stop(400, "This project is public or in review, so its owner changes the images on the site.") } else { Ok(()) } }

pub async fn set_icon(c: &Core, p: &Project, data: Vec<u8>, via: Via) -> Res<()> {
    images_locked(p, via)?;
    let key = store_image(c, data).await?;
    q!(c, "UPDATE projects SET icon_key = ?, updated_at = ? WHERE id = ?", key, now(), &p.id).run().await?;
    if let Some(k) = &p.icon_key { c.files()?.delete(k).await? }
    Ok(())
}
pub async fn add_shot(c: &Core, p: &Project, data: Vec<u8>, title: &str, via: Via) -> Res<()> {
    images_locked(p, via)?;
    if q!(c, "SELECT count(*) n FROM gallery WHERE project_id = ?", &p.id).count().await? >= MAX_GALLERY { return stop(400, format!("The gallery holds {MAX_GALLERY} images. Delete one first.")) }
    let key = store_image(c, data).await?;
    q!(c, "INSERT INTO gallery (id, project_id, r2_key, title, created_at) VALUES (?,?,?,?,?)", new_id(), &p.id, key, cut(title.trim(), 80), now()).run().await?;
    Ok(())
}
pub async fn set_avatar(c: &Core, u: &User, data: Vec<u8>) -> Res<()> {
    let key = store_image(c, data).await?;
    q!(c, "UPDATE users SET avatar_key = ? WHERE id = ?", key, &u.id).run().await?;
    if let Some(k) = u.avatar_key.as_ref().filter(|k| k.starts_with("media/")) { c.files()?.delete(k).await? }
    Ok(())
}

/// A one-time link, so an AI with a shell can send a file without putting it through the chat.
pub async fn upload_link(c: &Core, u: &User, kind: &str, target: &str) -> Res<String> {
    let token = random_id(40);
    q!(c, "INSERT INTO uploads (token_hash, user_id, kind, target_id, expires_at) VALUES (?,?,?,?,?)", sha256(&token), &u.id, kind, target, minutes(30)).run().await?;
    Ok(format!("{}/upload/{token}", c.base))
}
#[derive(Deserialize)] pub struct Upload { pub user_id: String, pub kind: String, pub target_id: String }
pub async fn take_upload(c: &Core, token: &str) -> Res<Option<Upload>> { q!(c, "DELETE FROM uploads WHERE token_hash = ? AND expires_at > ? RETURNING user_id, kind, target_id", sha256(token), now()).one().await }

// ---------------------------------------------------------------- downloads, follows, notifications

pub async fn count_download(c: &Core, v: &Version, ip: &str) -> Res<()> {
    let salt: Option<String> = q!(c, "SELECT value FROM settings WHERE key = 'ip_salt'").value("value").await?;
    let who = sha256(&format!("{}:{}:{ip}", salt.unwrap_or_default(), today()));
    if q!(c, "INSERT OR IGNORE INTO download_log (file_id, who, day) VALUES (?,?,?)", v.file_id.as_ref(), &who[..24], today()).run().await? == 0 { return Ok(()) }
    c.batch(vec![q!(c, "UPDATE versions SET downloads = downloads + 1 WHERE id = ?", &v.id), q!(c, "UPDATE projects SET downloads = downloads + 1 WHERE id = ?", &v.project_id),
        q!(c, "INSERT INTO daily (project_id, day, downloads) VALUES (?, ?, 1) ON CONFLICT(project_id, day) DO UPDATE SET downloads = downloads + 1", &v.project_id, today())]).await?;
    Ok(())
}

pub async fn set_follow(c: &Core, u: &User, p: &Project, on: bool) -> Res<()> {
    if !p.public() { return stop(400, "You can follow a project once it's public.") }
    c.batch(vec![if on { q!(c, "INSERT OR IGNORE INTO follows (user_id, project_id) VALUES (?,?)", &u.id, &p.id) } else { q!(c, "DELETE FROM follows WHERE user_id = ? AND project_id = ?", &u.id, &p.id) },
        q!(c, "UPDATE projects SET follows = (SELECT count(*) FROM follows WHERE project_id = ?1) WHERE id = ?1", &p.id)]).await?;
    Ok(())
}

pub fn notify(c: &Core, user: &str, kind: &str, title: &str, body: &str, url: &str) -> Res<Query> {
    Ok(q!(c, "INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) VALUES (?,?,?,?,?,?,?)", new_id(), user, kind, cut(title, 120), cut(body, 300), url, now()))
}
/// News about a project goes to its owner, or to everyone in the organization that owns it.
pub fn notify_owner(c: &Core, p: &Project, kind: &str, title: &str, body: &str, url: &str) -> Res<Query> {
    Ok(q!(c, "INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) SELECT lower(hex(randomblob(8))), id, ?2, ?3, ?4, ?5, ?6 FROM users WHERE id = ?1 AND org = 0 OR id IN (SELECT user_id FROM org_members WHERE org_id = ?1 AND accepted = 1)", &p.owner_id, kind, cut(title, 120), cut(body, 300), url, now()))
}
/// One row for each follower, made in SQL so a popular project doesn't need a loop.
fn notify_followers(c: &Core, p: &Project, number: &str) -> Res<Query> {
    Ok(q!(c, "INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) SELECT lower(hex(randomblob(8))), user_id, 'version', ?, ?, ?, ? FROM follows WHERE project_id = ?", format!("{} {number} is out", p.title), "You follow this project.", format!("{}/versions", p.url()), now(), &p.id))
}
pub async fn notes(c: &Core, user: &str) -> Res<Vec<Note>> { q!(c, "SELECT kind, title, body, url, seen, created_at FROM notifications WHERE user_id = ? ORDER BY created_at DESC LIMIT 60", user).all().await }

pub fn days_query(c: &Core, w: &str, arg: &str) -> Res<Query> { Ok(q!(c, format!("SELECT day, sum(downloads) downloads FROM daily WHERE project_id {w} AND day > ? GROUP BY day"), arg, today() - 30)) }
pub fn fill_days(rows: Vec<Day>) -> Vec<Day> { (today() - 29..=today()).map(|day| Day { day, downloads: rows.iter().find(|r| r.day == day).map_or(0, |r| r.downloads) }).collect() }

thread_local!(static COUNTS: RefCell<Option<(i64, Vec<Counted>)>> = const { RefCell::new(None) });
/// How many projects each kind and category has. Real counts, a minute old at most. An empty value is the whole kind.
pub async fn counts(c: &Core) -> Res<Vec<Counted>> {
    if let Some(l) = COUNTS.with_borrow(|g| g.as_ref().filter(|g| now() - g.0 < 60_000).map(|g| g.1.clone())) { return Ok(l) }
    let l: Vec<Counted> = q!(c, "SELECT kind, '' AS value, count(*) n FROM projects WHERE status = 'published' GROUP BY kind UNION ALL SELECT p.kind, t.value, count(*) n FROM project_tags t JOIN projects p ON p.id = t.project_id WHERE t.kind = 'category' AND p.status = 'published' GROUP BY p.kind, t.value ORDER BY n DESC").all().await?;
    COUNTS.set(Some((now(), l.clone())));
    Ok(l)
}

// ---------------------------------------------------------------- lists people make

const LIST: &str = "SELECT c.id, c.owner_id, c.name, c.about, c.public, u.username AS owner, (SELECT count(*) FROM collection_items i JOIN projects p ON p.id = i.project_id WHERE i.collection_id = c.id AND p.status = 'published') AS items,
  EXISTS (SELECT 1 FROM collection_items i WHERE i.collection_id = c.id AND i.project_id = ?2) AS holds FROM collections c JOIN users u ON u.id = c.owner_id";
/// Someone's lists, and whether each one holds this project.
pub fn lists_query(c: &Core, user: &str, all: bool, project: &str) -> Res<Query> { Ok(q!(c, format!("{LIST} WHERE c.owner_id = ?1 {} ORDER BY c.updated_at DESC LIMIT 100", if all { "" } else { "AND c.public = 1" }), user, project)) }
pub async fn get_list(c: &Core, id: &str, u: Option<&User>) -> Res<Collection> {
    match q!(c, format!("{LIST} WHERE c.id = ?1"), id, "").one::<Collection>().await? { Some(l) if l.public == 1 || u.is_some_and(|u| u.id == l.owner_id) => Ok(l), _ => stop(404, "There's no list here.") }
}
pub async fn own_list(c: &Core, id: &str, u: &User) -> Res<Collection> { let l = get_list(c, id, Some(u)).await?; if l.owner_id == u.id { Ok(l) } else { stop(403, "Only the owner can change this list.") } }
pub async fn list_projects(c: &Core, id: &str) -> Res<Vec<Project>> { q!(c, format!("SELECT {CARD} FROM collection_items i JOIN projects p ON p.id = i.project_id JOIN users u ON u.id = p.owner_id WHERE i.collection_id = ? AND p.status = 'published' ORDER BY i.added_at DESC LIMIT 90"), id).all().await }
pub async fn new_list(c: &Core, u: &User, name: &str, about: &str, public: bool) -> Res<String> {
    let name = input::list_name(name)?;
    if q!(c, "SELECT count(*) n FROM collections WHERE owner_id = ?", &u.id).count().await? >= 50 { return stop(400, "You have 50 lists. Delete one first.") }
    let id = new_id();
    q!(c, "INSERT INTO collections (id, owner_id, name, about, public, updated_at) VALUES (?,?,?,?,?,?)", &id, &u.id, name, cut(about.trim(), 300), public, now()).run().await?;
    Ok(id)
}
pub async fn put_in_list(c: &Core, l: &Collection, p: &Project, on: bool) -> Res<()> {
    if on && !p.public() { return stop(400, "Only public projects fit in a list.") }
    if on && l.items >= 90 { return stop(400, "A list holds 90 projects.") }
    c.batch(vec![if on { q!(c, "INSERT OR IGNORE INTO collection_items (collection_id, project_id, added_at) VALUES (?,?,?)", &l.id, &p.id, now()) } else { q!(c, "DELETE FROM collection_items WHERE collection_id = ? AND project_id = ?", &l.id, &p.id) },
        q!(c, "UPDATE collections SET updated_at = ? WHERE id = ?", now(), &l.id)]).await?;
    Ok(())
}

// ---------------------------------------------------------------- what runs by itself

pub async fn nightly(c: &Core) -> Res<()> {
    c.batch(vec![
        q!(c, "DELETE FROM sessions WHERE expires_at < ?", now()), q!(c, "DELETE FROM uploads WHERE expires_at < ?", now()), q!(c, "DELETE FROM login_tickets WHERE expires_at < ?", now()), q!(c, "DELETE FROM newcomers WHERE expires_at < ?", now()), q!(c, "DELETE FROM mail_links WHERE expires_at < ?", now()), q!(c, "DELETE FROM settings WHERE key LIKE 'mail:%' AND key != ?", format!("mail:{}", today())), q!(c, "DELETE FROM oauth_codes WHERE expires_at < ?", now() - DAY), q!(c, "DELETE FROM oauth_tokens WHERE expires_at < ?", now()),
        q!(c, "DELETE FROM oauth_grants WHERE created_at < ? AND NOT EXISTS (SELECT 1 FROM oauth_tokens t WHERE t.grant_id = oauth_grants.id)", now() - DAY),
        q!(c, "DELETE FROM oauth_clients WHERE created_at < ? AND NOT EXISTS (SELECT 1 FROM oauth_grants g WHERE g.client_id = oauth_clients.id)", now() - 7 * DAY),
        q!(c, "DELETE FROM download_log WHERE day < ?", today() - 1), q!(c, "DELETE FROM daily WHERE day < ?", today() - 400), q!(c, "DELETE FROM notifications WHERE created_at < ?", now() - 120 * DAY),
    ]).await?;
    refresh_games(c).await
}
/// Trending is downloads in the last seven days. Only rows that changed are written.
pub async fn trends(c: &Core) -> Res<()> {
    q!(c, "UPDATE projects SET trend = t.n FROM (SELECT p.id, COALESCE((SELECT sum(downloads) FROM daily d WHERE d.project_id = p.id AND d.day > ?), 0) n FROM projects p WHERE p.status = 'published') t WHERE t.id = projects.id AND projects.trend != t.n", today() - 7).run().await?;
    Ok(())
}
/// Files from before SHA-1 was kept get theirs, a few at a time.
pub async fn missing_hashes(c: &Core) -> Res<()> {
    #[derive(Deserialize)] struct F { id: String, r2_key: String, size: i64 }
    for f in q!(c, "SELECT id, r2_key, size FROM files WHERE sha1 IS NULL LIMIT 6").all::<F>().await? {
        let (_, sha1): (String, String) = c.ask(&format!("hash-{}", f.id), "hash", &(&f.r2_key, f.size)).await?;
        q!(c, "UPDATE files SET sha1 = ? WHERE id = ?", sha1, &f.id).run().await?;
    }
    Ok(())
}
pub fn user_row(c: &Core, w: &str, arg: &str) -> Res<Query> { Ok(q!(c, format!("SELECT {USER} FROM users u WHERE {w}"), arg)) }
