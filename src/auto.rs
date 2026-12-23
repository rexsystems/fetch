//! What happens without anyone pressing a button: releases that come in from GitHub, and messages that go out to Discord.
use crate::auth::user_by_id;
use crate::core::*;
use crate::projects::*;
use crate::q;
use crate::remote::{github_file, github_text};
use fetch_core::catalog::*;
use fetch_core::model::*;
use fetch_core::util::*;
use fetch_core::{Fail, readme};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use worker::*;

const EVERY: i64 = 30 * 60_000;
/// One run stays under the free plan's 50 requests and 50 queries.
const AT_ONCE: i64 = 4;

pub fn auto_query(c: &Core, id: &str) -> Res<Query> { Ok(q!(c, "SELECT sync, sync_at, sync_note, webhook != '' AS hooked FROM projects WHERE id = ?", id)) }

pub async fn set_sync(c: &Core, u: &User, ids: &[String], mode: &str) -> Res<i64> {
    if !["", "stable", "all"].contains(&mode) { return stop(400, "Pick which releases to bring over.") }
    let n = q!(c, format!("UPDATE projects AS p SET sync = ?1, sync_by = ?2, sync_at = 0, sync_note = '' WHERE p.id IN (SELECT value FROM json_each(?3)) AND {MINE} AND (?1 = '' OR lower(json_extract(p.links, '$.source')) LIKE 'https://github.com/%')"), mode, &u.id, serde_json::to_string(ids)?).run().await?;
    if n == 0 { return stop(400, "Add the project's GitHub link under Page first, as its source code.") }
    Ok(n)
}

#[derive(Deserialize)] struct Due { id: String, sync: String, sync_by: String, sync_seen: String }
enum Found { Same(String), New(String, String), Off(String) }

/// Runs inside the Durable Object. `only` is one project, or empty for the ones that have waited longest.
pub async fn sync(c: &Core, only: &str) -> Res<()> {
    let list: Vec<Due> = q!(c, "SELECT id, sync, sync_by, sync_seen FROM projects WHERE sync != '' AND status = 'published' AND ((?1 = '' AND sync_at < ?2) OR id = ?1) ORDER BY sync_at LIMIT ?3", only, now() - EVERY, AT_ONCE).all().await?;
    for d in list {
        // Marked before the work, so one that crashes doesn't block the others.
        q!(c, "UPDATE projects SET sync_at = ? WHERE id = ?", now(), &d.id).run().await?;
        let r = match one(c, &d).await { Ok(r) => r, Err(Oops::Said(Fail { msg, .. })) => Found::Same(msg), Err(e) => { console_error!("sync {}: {e:?}", d.id); Found::Same("GitHub didn't answer. We'll try again.".into()) } };
        match r {
            Found::Same(note) => { q!(c, "UPDATE projects SET sync_note = ? WHERE id = ? AND sync_note != ?", &note, &d.id, &note).run().await?; }
            Found::Off(note) => { q!(c, "UPDATE projects SET sync = '', sync_note = ? WHERE id = ?", note, &d.id).run().await?; }
            // A download is most of what one run can do. The rest have their turn in five minutes.
            Found::New(tag, note) => { q!(c, "UPDATE projects SET sync_note = ?, sync_seen = ? WHERE id = ?", note, tag, &d.id).run().await?; break }
        }
    }
    Ok(())
}

async fn one(c: &Core, d: &Due) -> Res<Found> {
    let Some(u) = user_by_id(c, &d.sync_by).await? else { return Ok(Found::Off("Off, because the person who turned it on is gone.".into())) };
    let Ok(p) = own_project(c, &d.id, &u).await else { return Ok(Found::Off(format!("Off, because {} isn't on this project anymore.", u.username))) };
    let repo = readme::parse_repo(&p.links().source)?;
    let Some(atom) = github_text(&format!("https://github.com/{repo}/releases.atom")).await? else { return Ok(Found::Same("We can't see the repository. It has to be public.".into())) };
    let Some(r) = readme::releases(&atom).into_iter().find(|r| d.sync == "all" || readme::channel_from(&r.tag) == "release") else { return Ok(Found::Same(if d.sync == "all" { "There's no release on GitHub yet." } else { "There's no stable release on GitHub yet." }.into())) };
    let same = format!("Up to date with {}.", r.tag);
    if r.tag == d.sync_seen { return Ok(Found::Same(same)) }
    let html = github_text(&format!("https://github.com/{repo}/releases/expanded_assets/{}", enc(&r.tag))).await?.unwrap_or_default();
    let Some(path) = readme::asset(&html, p.kind.ext()) else { return Ok(Found::Same(format!("{} has no {} file yet.", r.tag, p.kind.ext()))) };
    let name = dec(path.rsplit('/').next().unwrap_or(""));
    let number = readme::number_from(&name, &r.tag);
    if q!(c, "SELECT 1 n FROM versions WHERE project_id = ? AND number = ?", &p.id, &number).count().await? > 0 { return Ok(Found::New(r.tag, same)) }

    let (file, data) = github_file(&format!("https://github.com{path}"), p.kind.max_file()).await?;
    let known = games(c).await?;
    // The last public version says how far back it goes. A plugin keeps working on newer versions of the game, a mod doesn't.
    let last = versions_query(c, &p.id, false)?.all::<Version>().await?.into_iter().next();
    let (old_games, old_loaders) = last.map(|v| (v.games(), v.loaders())).unwrap_or_default();
    let v = create_version(c, &p, VersionPatch { number: Some(number.clone()), channel: Some(readme::channel_from(&format!("{number}{}", r.tag)).into()), changelog: Some(cut(&r.notes, 28_000).into()), game_versions: Some(if old_games.is_empty() { vec![known[0].clone()] } else { old_games.clone() }), loaders: Some(old_loaders.clone()) }, Via::Import).await?;
    let rest = async {
        let size = data.len() as u64;
        let found = store_file(c, &p, &v, &file, Body::Bytes(data), size).await?.detected;
        let at = |g: &String| known.iter().position(|k| k == g);
        let games = if p.kind == Kind::Plugin { match (found.api.as_ref().and_then(at), old_games.iter().filter_map(at).max()) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }.map(|i| known[..=i].to_vec()) } else { found.api.as_ref().and_then(at).map(|i| vec![known[i].clone()]) };
        let loaders = old_loaders.is_empty().then(|| found.loaders.into_iter().filter(|l| p.kind.loaders().contains(&l.as_str())).collect::<Vec<_>>());
        if games.is_some() || loaders.is_some() { update_version(c, &p, &v, VersionPatch { game_versions: games, loaders, ..Default::default() }, Via::Import).await? }
        submit_version(c, &u, &p, &get_version(c, &v.id).await?).await
    };
    match rest.await {
        Ok("published") => Ok(Found::New(r.tag, format!("Added {number} on {}.", short_date(today())))),
        Ok(_) => { notify_owner(c, &p, "changes", &format!("{} {number} is waiting for a moderator", p.title), "It came in from GitHub. A person looks at the file before it goes public.", &format!("/manage/{}", p.id))?.run().await?; Ok(Found::New(r.tag, format!("{number} is waiting for a moderator."))) }
        Err(Oops::Said(f)) => {
            delete_version(c, &p, &get_version(c, &v.id).await?).await?;
            notify_owner(c, &p, "changes", &format!("{} {number} couldn't be added", p.title), &f.msg, &format!("/manage/{}", p.id))?.run().await?;
            Ok(Found::New(r.tag, format!("{number} wasn't added: {}", f.msg)))
        }
        Err(e) => { delete_version(c, &p, &get_version(c, &v.id).await?).await?; Err(e) }
    }
}

// ---------------------------------------------------------------- Discord

/// Only a real webhook address on discord.com, rebuilt from its two parts so nothing else gets through.
fn webhook(s: &str) -> Option<String> {
    let s = s.trim();
    let rest = ["https://discord.com/", "https://discordapp.com/", "https://ptb.discord.com/", "https://canary.discord.com/"].iter().find_map(|h| s.strip_prefix(h))?.strip_prefix("api/")?;
    let mut p = rest.strip_prefix("webhooks/")?.trim_end_matches('/').split('/');
    let (id, token) = (p.next()?, p.next()?);
    (p.next().is_none() && (15..=25).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) && (40..=120).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| format!("https://discord.com/api/webhooks/{id}/{token}"))
}
/// Says if Discord took it.
async fn say(to: &str, body: &Value) -> Res<u16> {
    let h = Headers::new();
    h.set("Content-Type", "application/json")?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_headers(h).with_redirect(RequestRedirect::Manual).with_body(Some(JsValue::from_str(&body.to_string())));
    Ok(Fetch::Request(Request::new_with_init(to, &init)?).send().await?.status_code())
}
pub async fn set_webhook(c: &Core, u: &User, ids: &[String], url: &str) -> Res<i64> {
    let url = if url.trim().is_empty() { String::new() } else { match webhook(url) { Some(w) => w, None => return stop(400, "That isn't a Discord webhook. Copy it from Server settings, Integrations, Webhooks.") } };
    if !url.is_empty() {
        let what = if let [id] = ids { get_project(c, id, Some(u)).await?.title } else { format!("{} projects", ids.len()) };
        let hello = json!({ "username": "Fetch", "content": format!("New versions of {what} will show up here."), "allowed_mentions": { "parse": [] } });
        if !(200..300).contains(&say(&url, &hello).await?) { return stop(400, "Discord didn't take our message. Check that the webhook still exists.") }
    }
    Ok(q!(c, format!("UPDATE projects AS p SET webhook = ?1 WHERE p.id IN (SELECT value FROM json_each(?3)) AND {MINE}"), url, &u.id, serde_json::to_string(ids)?).run().await?)
}
/// Tells the project's Discord channel. It never holds up or breaks a release.
pub async fn announce(c: &Core, p: &Project, version: &str) { if let Err(e) = tell(c, p, version).await { console_error!("discord {}: {e:?}", p.id) } }
async fn tell(c: &Core, p: &Project, version: &str) -> Res<()> {
    let to: Option<String> = q!(c, "SELECT webhook FROM projects WHERE id = ?", &p.id).value("webhook").await?;
    let Some(to) = to.filter(|t| !t.is_empty()) else { return Ok(()) };
    let v = get_version(c, version).await?;
    if !v.public() { return Ok(()) }
    let text = fetch_core::markdown::plain(&v.changelog);
    let short = cut(&text, 900);
    let mut embed = json!({ "title": cut(&format!("{} {}", p.title, v.number), 250), "url": format!("{}{}/version/{}", c.base, p.url(), v.id), "description": if short.len() < text.len() { format!("{short}...") } else { text.clone() }, "color": 0xf7ce2e, "timestamp": iso(v.when()),
        "fields": [{ "name": "Minecraft", "value": cut(&compact(&v.games(), &games(c).await?).join(", "), 1000), "inline": true }] });
    if !v.loaders().is_empty() { embed["fields"].as_array_mut().map(|f| f.push(json!({ "name": "Runs on", "value": v.loaders().iter().map(|l| loader(l)).collect::<Vec<_>>().join(", "), "inline": true }))); }
    if let Some(k) = &p.icon_key { embed["thumbnail"] = json!({ "url": format!("{}/{k}", c.base) }) }
    let status = say(&to, &json!({ "username": "Fetch", "embeds": [embed], "allowed_mentions": { "parse": [] } })).await?;
    // The webhook was deleted on Discord's side.
    if status == 404 || status == 401 { q!(c, "UPDATE projects SET webhook = '' WHERE id = ? AND webhook = ?", &p.id, &to).run().await?; }
    Ok(())
}
