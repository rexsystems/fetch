//! Getting things from GitHub, Modrinth and Maven Central.
use crate::core::*;
use crate::projects::*;
use crate::q;
use fetch_core::catalog::*;
use fetch_core::model::*;
use fetch_core::scan::{Library, Part};
use fetch_core::util::*;
use fetch_core::{Fail, readme};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha512};
use worker::*;

/// Fetches only from the hosts given, redirects included.
pub async fn fetch_from(start: &str, hosts: &[&str], max: u64) -> Res<Vec<u8>> {
    let mut url = Url::parse(start).map_err(|_| Oops::Said(fetch_core::bad("That isn't a valid link.")))?;
    for _ in 0..5 {
        if url.scheme() != "https" || url.port().is_some() || !hosts.contains(&url.host_str().unwrap_or("")) { return stop(400, format!("Files can only be fetched from {}.", hosts[..hosts.len().min(2)].join(" or "))) }
        let mut r = get(url.as_str(), &[]).await?;
        let status = r.status_code();
        if (300..400).contains(&status) && let Some(next) = r.headers().get("Location")? { url = url.join(&next).map_err(|e| Oops::Bug(e.to_string()))?; continue }
        if status != 200 { return stop(400, format!("The link answered with an error ({status}).")) }
        let (mut out, mut s) = (Vec::new(), r.stream()?);
        while let Some(part) = s.next().await {
            out.extend(part?);
            if out.len() as u64 > max { return stop(413, "That file is over the size limit.") }
        }
        return Ok(out);
    }
    stop(400, "That link redirects too many times.")
}
const GITHUB: &[&str] = &["github.com", "raw.githubusercontent.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];
/// Nothing when GitHub has no such page.
pub async fn github_text(url: &str) -> Res<Option<String>> {
    let mut init = RequestInit::new();
    let h = Headers::new();
    h.set("User-Agent", "rexsystems/fetch (https://fetch.rexsystems.me)")?;
    init.with_headers(h);
    let mut r = Fetch::Request(Request::new_with_init(url, &init)?).send().await?;
    match r.status_code() { 200 => Ok(Some(cut(&r.text().await?, 400_000).to_string())), 404 => Ok(None), s => Err(Oops::Bug(format!("{url}: HTTP {s}"))) }
}
pub async fn github_file(url: &str, max: u64) -> Res<(String, Vec<u8>)> {
    let name = dec(url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or(""));
    Ok((name, fetch_from(url, GITHUB, max).await?))
}

/// The official jar from Maven Central, to compare a bundled library with.
pub struct Maven;
impl Library for Maven {
    async fn get(&self, path: &str, version: &str) -> Option<Vec<u8>> {
        let name = path.rsplit('/').next()?;
        fetch_from(&format!("https://repo1.maven.org/maven2/{path}/{version}/{name}-{version}.jar"), &["repo1.maven.org"], 30 << 20).await.map_err(|e| console_warn!("maven {path} {version}: {e:?}")).ok()
    }
}

// ---------------------------------------------------------------- GitHub import

const JOB: &str = "id, user_id, repo, type AS kind, ai, categories, publish, status, note, tries, project_id";
pub async fn jobs(c: &Core, user: &str) -> Res<Vec<Job>> { q!(c, format!("SELECT {JOB} FROM imports WHERE user_id = ? ORDER BY created_at DESC LIMIT 20"), user).all().await }
pub async fn queue_import(c: &Core, u: &User, repo: &str, kind: Kind, ai: &str) -> Res<()> {
    let repo = readme::parse_repo(repo)?;
    if q!(c, "SELECT count(*) n FROM imports WHERE user_id = ? AND status IN ('waiting','running')", &u.id).count().await? >= 10 { return stop(400, "You have 10 imports running. Wait for those to finish.") }
    q!(c, "INSERT INTO imports (id, user_id, repo, type, ai, created_at, updated_at) VALUES (?,?,?,?,?,?,?)", new_id(), &u.id, repo, kind.id(), ai, now(), now()).run().await?;
    Ok(())
}

/// Takes a few waiting imports. Runs right after someone asks for one, and from the timer in case that was cut off.
pub async fn run_imports(c: &Core, max: usize) -> Res<()> {
    q!(c, "UPDATE imports SET status = 'waiting' WHERE status = 'running' AND updated_at < ?", now() - 5 * 60_000).run().await?;
    for _ in 0..max {
        let Some(job) = q!(c, format!("UPDATE imports SET status = 'running', tries = tries + 1, updated_at = ? WHERE id = (SELECT id FROM imports WHERE status = 'waiting' ORDER BY created_at LIMIT 1) RETURNING {JOB}"), now()).one::<Job>().await? else { break };
        let (status, note, project) = match c.ask::<(Option<String>, String)>(&format!("import-{}", job.id), "import", &job.id).await {
            Ok((p, note)) => (if p.is_some() { "done" } else { "failed" }, note, p),
            Err(e) => { console_error!("import {}: {e:?}", job.repo); (if job.tries < 3 { "waiting" } else { "failed" }, "GitHub didn't answer. Try again later.".into(), None) }
        };
        q!(c, "UPDATE imports SET status = ?, note = ?, project_id = COALESCE(?, project_id), updated_at = ? WHERE id = ?", status, note, project, now(), &job.id).run().await?;
    }
    Ok(())
}

/// The part that runs inside the Durable Object.
pub async fn import(c: &Core, id: &str) -> Res<(Option<String>, String)> {
    let Some(job) = q!(c, format!("SELECT {JOB} FROM imports WHERE id = ?"), id).one::<Job>().await? else { return Ok((None, "The import is gone.".into())) };
    let Some(u) = crate::auth::user_by_id(c, &job.user_id).await? else { return Ok((None, "The account is gone.".into())) };
    match import_repo(c, &u, &job).await { Ok((id, note)) => Ok((Some(id), note)), Err(Oops::Said(Fail { msg, .. })) => Ok((None, msg)), Err(e) => Err(e) }
}

pub async fn import_repo(c: &Core, u: &User, job: &Job) -> Res<(String, String)> {
    let (repo, kind) = (&job.repo, job.kind);
    // An earlier try was cut off halfway. Start clean.
    if let Some(id) = &job.project_id && let Ok(p) = own_project(c, id, u).await && p.status == "draft" { delete_project(c, &p).await? }
    let raw = format!("https://raw.githubusercontent.com/{repo}/HEAD/");
    let (readme_url, license_url, atom_url) = (format!("{raw}README.md"), format!("{raw}LICENSE"), format!("https://github.com/{repo}/releases.atom"));
    let (md, license, atom) = futures_util::join!(github_text(&readme_url), github_text(&license_url), github_text(&atom_url));
    let Some(atom) = atom? else { return stop(400, "We couldn't find that repository. It has to be public.") };
    let md = md?.unwrap_or_default();
    let mut picked = None;
    for r in readme::releases(&atom).into_iter().take(3) {
        let html = github_text(&format!("https://github.com/{repo}/releases/expanded_assets/{}", enc(&r.tag))).await?.unwrap_or_default();
        if let Some(path) = readme::asset(&html, kind.ext()) { picked = Some((r, format!("https://github.com{path}"))); break }
    }
    let Some((release, url)) = picked else { return stop(400, format!("None of its newest releases has a {} file.", kind.ext())) };
    let body = readme::clean(&md, repo);
    let name = repo.split('/').nth(1).unwrap_or(repo);
    let summary = Some(readme::summary(&body)).filter(|s| s.chars().count() >= 10).unwrap_or_else(|| cut(&format!("Imported from github.com/{repo}"), 200).into());
    let p = create_project(c, u, NewProject { r#type: kind, slug: Some(name.into()), page: ProjectPatch {
        title: Some(format!("{:-<3}", cut(name, 64))), summary: Some(summary), body: Some(cut(&body, 50_000).into()), categories: Some(json_list(&job.categories).into_iter().filter(|x| kind.category(x).is_some()).collect()),
        license: Some(readme::license(&license?.unwrap_or_default()).into()), links: Some(Links { source: format!("https://github.com/{repo}"), issues: format!("https://github.com/{repo}/issues"), ..Default::default() }), ai: Some(job.ai.clone().unwrap_or("none".into())), side: None, ai_note: None,
    } }, Via::Import).await?;
    q!(c, "UPDATE imports SET project_id = ? WHERE id = ?", &p.id, &job.id).run().await?;
    let rest = async {
        if job.ai.is_none() { q!(c, "UPDATE projects SET ai_stated = 0 WHERE id = ?", &p.id).run().await?; }
        let known = games(c).await?;
        let (file, data) = github_file(&url, kind.max_file()).await?;
        let number = readme::number_from(&file, &release.tag);
        let channel = readme::channel_from(&format!("{number}{}", release.tag));
        let v = create_version(c, &p, VersionPatch { number: Some(number), channel: Some(channel.into()), changelog: Some(cut(&release.notes, 28_000).into()), game_versions: Some(vec![known[0].clone()]), loaders: None }, Via::Import).await?;
        let size = data.len() as u64;
        let r = store_file(c, &p, &v, &file, Body::Bytes(data), size).await?;
        let from = readme::floor_from(&md).or(r.detected.api).and_then(|f| known.iter().position(|k| *k == f));
        let loaders = r.detected.loaders.into_iter().filter(|l| kind != Kind::Plugin || l == "folia" || l == "paper" || readme::mentions(&md, l)).collect();
        update_version(c, &p, &get_version(c, &v.id).await?, VersionPatch { loaders: Some(loaders), game_versions: from.map(|i| known[..=i].to_vec()), ..Default::default() }, Via::Import).await?;
        for path in [".github/icon.png", "icon.png", "logo.png"] { if let Ok((_, data)) = github_file(&format!("{raw}{path}"), MAX_IMAGE as u64).await { set_icon(c, &p, data, Via::Import).await?; break } }
        if job.publish == 0 { return Ok("It's a draft. Check it, then publish.") }
        Ok(if submit_project(c, u, &get_project(c, &p.id, Some(u)).await?).await? == "published" { "Public." } else { "Waiting for a moderator." })
    };
    match rest.await { Ok(note) => Ok((p.id, note.into())), Err(e) => { delete_project(c, &get_project(c, &p.id, Some(u)).await?).await?; Err(e) } }
}

// ---------------------------------------------------------------- Modrinth import

#[derive(Deserialize)] pub struct MrLicense { pub id: String }
#[derive(Deserialize)]
pub struct MrProject {
    pub id: String, slug: String, project_type: String, pub title: String, pub description: String, #[serde(default)] body: String, #[serde(default)] pub categories: Vec<String>, #[serde(default)] loaders: Vec<String>, pub icon_url: Option<String>, pub license: Option<MrLicense>,
    pub source_url: Option<String>, pub issues_url: Option<String>, pub wiki_url: Option<String>, pub discord_url: Option<String>, downloads: i64, #[serde(default)] client_side: String, #[serde(default)] server_side: String,
}
#[derive(Deserialize, Default)] pub struct MrHashes { #[serde(default)] sha512: String }
#[derive(Deserialize)] pub struct MrFile { pub url: String, pub filename: String, pub primary: bool, #[serde(default)] hashes: MrHashes }
impl MrFile { pub fn fits(&self, data: &[u8]) -> bool { !self.hashes.sha512.is_empty() && hex(&Sha512::digest(data)) == self.hashes.sha512.to_lowercase() } }
#[derive(Deserialize)] pub struct MrVersion { pub id: String, pub version_number: String, pub version_type: String, #[serde(default)] changelog: Option<String>, pub game_versions: Vec<String>, pub loaders: Vec<String>, pub date_published: String, pub files: Vec<MrFile> }

pub async fn mr<T: serde::de::DeserializeOwned>(path: &str) -> Res<T> {
    let mut r = get(&format!("https://api.modrinth.com/v2{path}"), &[]).await?;
    match r.status_code() { 200 => Ok(r.json().await?), 404 => stop(404, "Modrinth doesn't know that name."), _ => stop(400, "Modrinth isn't answering right now. Try again in a minute.") }
}
/// The id that stays the same when a project changes its address.
pub async fn modrinth_id(slug: &str) -> Res<String> { #[derive(Deserialize)] struct P { id: String } Ok(mr::<P>(&format!("/project/{}", enc(slug))).await?.id) }
/// Proof of ownership: this code has to be in the Modrinth profile's bio.
/// Gives the things in a modpack their real names and pages. Whatever stays unknown keeps the name of its file.
pub async fn name_parts(c: &Core, list: &mut [Part]) {
    #[derive(Deserialize)] struct Ours { sha512: String, title: String, slug: String, kind: Kind }
    #[derive(Deserialize)] struct Theirs { id: String, slug: String, title: String, project_type: String }
    let ours = async { q!(c, "SELECT f.sha512, p.title, p.slug, p.kind FROM files f JOIN versions v ON v.id = f.version_id JOIN projects p ON p.id = v.project_id WHERE v.status = 'published' AND p.status = 'published' AND f.sha512 IN (SELECT value FROM json_each(?))", serde_json::to_string(&list.iter().map(|x| &x.sha512).filter(|h| !h.is_empty()).collect::<Vec<_>>())?).all::<Ours>().await };
    let ours = ours.await.unwrap_or_else(|e| { console_error!("parts: {e:?}"); vec![] });
    let mut ids: Vec<String> = list.iter().map(|x| x.modrinth.clone()).filter(|x| !x.is_empty()).collect();
    ids.sort(); ids.dedup();
    let mut theirs: Vec<Theirs> = vec![];
    for some in ids.chunks(150).take(4) { match mr::<Vec<Theirs>>(&format!("/projects?ids={}", enc(&serde_json::to_string(some).unwrap_or_default()))).await { Ok(l) => theirs.extend(l), Err(e) => console_warn!("parts: {e:?}") } }
    for x in list.iter_mut() {
        if let Some(p) = ours.iter().find(|p| p.sha512 == x.sha512) { x.name = p.title.clone(); x.url = format!("/{}/{}", p.kind.id(), p.slug) }
        else if let Some(p) = theirs.iter().find(|p| p.id == x.modrinth) { x.name = cut(&p.title, 80).into(); if p.slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.!@$()`+,".contains(&b)) && p.project_type.bytes().all(|b| b.is_ascii_lowercase()) { x.url = format!("https://modrinth.com/{}/{}", p.project_type, p.slug) } }
        x.modrinth.clear(); x.sha512.clear();
    }
}
pub async fn modrinth_code(c: &Core, u: &User) -> Res<String> {
    let salt: Option<String> = q!(c, "SELECT value FROM settings WHERE key = 'ip_salt'").value("value").await?;
    Ok(format!("fetch-{}", &sha256(&format!("modrinth:{}:{}", salt.unwrap_or_default(), u.id))[..12]))
}
pub async fn link_modrinth(c: &Core, u: &User, name: &str) -> Res<()> {
    #[derive(Deserialize)] struct Who { id: String, username: String, bio: Option<String> }
    if name.is_empty() || name.len() > 64 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') { return stop(400, "That isn't a Modrinth username.") }
    let w: Who = mr(&format!("/user/{name}")).await?;
    if !w.bio.unwrap_or_default().contains(&modrinth_code(c, u).await?) { return stop(400, format!("The code isn't in {}'s Modrinth bio yet. Save your profile there, then try again.", w.username)) }
    q!(c, "UPDATE users SET modrinth_user = ? WHERE id = ?", w.id, &u.id).run().await?;
    Ok(())
}
fn mr_side(client: &str, server: &str) -> Option<String> {
    Some(match (client, server) { ("required" | "optional", "unsupported") => "client", ("unsupported", "required" | "optional") => "server", ("required", "optional") => "client", ("optional", "required") => "server", ("required", "required") => "both", ("optional", "optional") => "either", _ => return None }.into())
}
pub fn mr_kind(p: &MrProject) -> Option<Kind> {
    let any = |k: Kind| p.loaders.iter().any(|l| k.loaders().contains(&l.as_str()));
    match p.project_type.as_str() { "resourcepack" => Some(Kind::ResourcePack), "shader" => Some(Kind::Shader), "modpack" => Some(Kind::Modpack), _ if any(Kind::Plugin) => Some(Kind::Plugin), _ if any(Kind::Mod) => Some(Kind::Mod), _ if p.loaders.iter().any(|l| l == "datapack") => Some(Kind::Datapack), _ => None }
}
pub async fn list_modrinth(u: &User) -> Res<Vec<(MrProject, Kind)>> {
    let Some(id) = &u.modrinth_user else { return Ok(vec![]) };
    let mut l: Vec<_> = mr::<Vec<MrProject>>(&format!("/user/{id}/projects")).await?.into_iter().filter_map(|p| mr_kind(&p).map(|k| (p, k))).collect();
    l.sort_by_key(|x| -x.0.downloads);
    Ok(l)
}
pub fn mr_category(kind: Kind, c: &str) -> Option<String> {
    let c = match c { "game-mechanics" | "minigame" => "games", "decoration" => "cosmetic", "cursed" => "fun", "transportation" => if kind == Kind::Plugin { "teleport" } else { "transport" }, "worldgen" if kind == Kind::Plugin => "world", "storage" if kind == Kind::Plugin => "utility", "management" if kind == Kind::Mod => "utility", "multiplayer" => "social",
        "low" | "screenshot" => "optimization", "high" => "heavy", "semi-realistic" => "realistic", c => c };
    kind.category(c).map(|_| c.to_string())
}

pub async fn import_modrinth(c: &Core, u: &User, id: &str, ai: &str) -> Res<Project> {
    let Some((_, kind)) = list_modrinth(u).await?.into_iter().find(|x| x.0.id == id) else { return stop(403, "That project isn't on your Modrinth account.") };
    let s: MrProject = mr(&format!("/project/{id}")).await?;
    let link = |l: Option<String>| l.filter(|l| l.starts_with("https://") && l.len() < 300 && !l.contains(|c: char| c.is_whitespace() || "\"'<>".contains(c))).unwrap_or_default();
    let mut cats: Vec<String> = s.categories.iter().filter_map(|x| mr_category(kind, x)).collect();
    cats.sort(); cats.dedup(); cats.truncate(4);
    let p = create_project(c, u, NewProject { r#type: kind, slug: None, page: ProjectPatch {
        title: Some(cut(&s.title, 64).into()), summary: Some(format!("{:.<10}", cut(&s.description, 200))), body: Some(cut(&s.body, 50_000).into()), categories: Some(cats), license: Some(readme::license_id(&s.license.map(|l| l.id).unwrap_or_default()).into()),
        links: Some(Links { source: link(s.source_url), issues: link(s.issues_url), wiki: link(s.wiki_url), discord: link(s.discord_url) }), ai: Some(ai.into()), ai_note: None, side: if kind == Kind::Mod { mr_side(&s.client_side, &s.server_side) } else { None },
    } }, Via::Import).await?;
    let _ = s.slug;
    if let Some(i) = &s.icon_url { match fetch_from(i, &["cdn.modrinth.com"], MAX_IMAGE as u64).await { Ok(d) => { let _ = set_icon(c, &p, d, Via::Import).await; } Err(e) => console_warn!("icon import: {e:?}") } }
    let known = games(c).await?;
    let mut list: Vec<MrVersion> = mr(&format!("/project/{id}/version")).await?;
    list.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    for v in list.into_iter().take(3).collect::<Vec<_>>().into_iter().rev() {
        let g: Vec<String> = v.game_versions.into_iter().filter(|g| known.contains(g)).collect();
        let Some(f) = v.files.iter().find(|f| f.primary).or(v.files.first()) else { continue };
        if g.is_empty() { continue }
        let one = async {
            let number: String = v.version_number.chars().map(|c| if c.is_ascii_alphanumeric() || "_.+-".contains(c) { c } else { '-' }).take(32).collect();
            let made = create_version(c, &p, VersionPatch { number: Some(number), channel: Some(v.version_type), changelog: v.changelog.map(|t| cut(&t, 28_000).into()), game_versions: Some(g), loaders: Some(v.loaders.into_iter().filter(|l| kind.loaders().contains(&l.as_str())).collect()) }, Via::Import).await?;
            let data = fetch_from(&f.url, &["cdn.modrinth.com"], kind.max_file()).await?;
            let size = data.len() as u64;
            store_file(c, &p, &made, &f.filename, Body::Bytes(data), size).await
        };
        if let Err(e) = one.await { console_warn!("version import: {e:?}") }
    }
    Ok(p)
}
