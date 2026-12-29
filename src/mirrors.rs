//! Plugins that Fetch brings here itself, so other projects can point to them, and handing them to their authors.
use crate::core::*;
use crate::projects::*;
use crate::remote::{self, MrProject, MrVersion, fetch_from, github_text, mr, mr_category, mr_kind};
use crate::{admin, auth, q};
use fetch_core::catalog::*;
use fetch_core::mirrors::*;
use fetch_core::model::*;
use fetch_core::util::*;
use fetch_core::{Fail, readme};
use worker::console_error;

const EVERY: i64 = 6 * 3_600_000;
/// Files for one run, which has to stay under the free plan's 50 requests and 50 queries. The rest come with the next one.
const FILES: usize = 2;
const COLS: &str = "m.id, m.source, m.ref, m.ext_id, m.repo, m.project_id, m.status, m.note, m.seen, m.tries, m.checked_at";

pub async fn list(c: &Core) -> Res<Vec<Mirror>> { q!(c, format!("SELECT {COLS}, p.title, p.slug, p.kind, p.status AS project_status FROM mirrors m LEFT JOIN projects p ON p.id = m.project_id ORDER BY m.status = 'claimed', m.created_at DESC, m.ref LIMIT 300")).all().await }
/// What visitors and authors may know about where a project comes from.
pub async fn of(c: &Core, project: &str) -> Res<Option<Mirror>> { q!(c, format!("SELECT {COLS} FROM mirrors m WHERE m.project_id = ? AND m.status IN ('on','running')"), project).one().await }

pub async fn add(c: &Core, me: &User, list: &[(&str, String)]) -> Res<i64> {
    let mut b = vec![];
    for (source, r) in list { b.push(q!(c, "INSERT OR IGNORE INTO mirrors (id, source, ref, created_at) VALUES (?,?,?,?)", new_id(), *source, r, now())) }
    b.push(admin::audit(c, me, "site.mirror", "site", "", &list.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(", "), "", "")?);
    c.batch(b).await?;
    Ok(list.len() as i64)
}
pub async fn again(c: &Core, id: &str) -> Res<()> { if q!(c, "UPDATE mirrors SET status = 'waiting', tries = 0, note = '' WHERE id = ? AND status IN ('failed','refused')", id).run().await? == 0 { stop(400, "There's nothing to try again.") } else { Ok(()) } }

/// The account these belong to until someone claims them. Nobody can log in to it.
async fn keeper(c: &Core) -> Res<User> {
    const KEY: &str = "mirror_owner";
    let have = async || -> Res<Option<User>> { let id: Option<String> = q!(c, "SELECT value FROM settings WHERE key = ?", KEY).value("value").await?; Ok(match id { Some(id) => auth::user_by_id(c, &id).await?, None => None }) };
    if let Some(u) = have().await? { return Ok(u) }
    let id = new_id();
    for name in ["Fetch".to_string(), "Fetch_mirror".into(), format!("Fetch_{}", random_id(6))] {
        if q!(c, "INSERT OR IGNORE INTO users (id, username, password_hash, recovery_hash, bio, trusted, created_at) VALUES (?,?,'',?,?,1,?)", &id, name, sha256(&random_id(40)), "Open plugins that others need, added by Fetch. Is one of them yours? Open its page and claim it.", now()).run().await? > 0 { break }
    }
    q!(c, "INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)", KEY, &id).run().await?;
    match have().await? { Some(u) => Ok(u), None => Err(Oops::Bug("no account for mirrors".into())) }
}

/// One step, inside the Durable Object: a new one, or a look for new versions. Says whether there was anything to do.
pub async fn step(c: &Core) -> Res<bool> {
    q!(c, "UPDATE mirrors SET status = CASE WHEN tries > 0 THEN 'waiting' ELSE 'on' END WHERE status = 'running' AND checked_at < ?", now() - 10 * 60_000).run().await?;
    let next = "SELECT m.id FROM mirrors m LEFT JOIN projects p ON p.id = m.project_id WHERE m.status = 'waiting' OR (m.status = 'on' AND m.source = 'modrinth' AND m.checked_at < ?2 AND p.status = 'published' AND p.mirror != '') ORDER BY m.status = 'on', m.checked_at, m.created_at LIMIT 1";
    // What it was before says what to do, so it's kept in tries: above 0 while it's still being added.
    let Some(m) = q!(c, format!("UPDATE mirrors AS m SET tries = CASE WHEN status = 'waiting' THEN tries + 1 ELSE 0 END, status = 'running', checked_at = ?1 WHERE id = ({next}) RETURNING id, source, ref, ext_id, repo, project_id, status, note, seen, tries, checked_at"), now(), now() - EVERY).one::<Mirror>().await? else { return Ok(false) };
    let new = m.tries > 0;
    let r = match (new, m.source.as_str()) { (true, "github") => from_github(c, &m).await, (true, _) => from_modrinth(c, &m).await, _ => look(c, &m).await };
    let (status, note) = match r {
        Ok(note) => ("on", note),
        Err(Oops::Said(Fail { msg, .. })) => (if new { "refused" } else { "on" }, msg),
        Err(e) => { console_error!("mirror {}: {e:?}", m.r#ref); (if !new { "on" } else if m.tries < 3 { "waiting" } else { "failed" }, "It didn't answer. ".to_string() + if new && m.tries >= 3 { "Try again later." } else { "We'll try again." }) }
    };
    q!(c, "UPDATE mirrors SET status = ?, note = ?, tries = CASE WHEN ?1 = 'on' THEN 0 ELSE tries END WHERE id = ? AND status = 'running'", status, note, &m.id).run().await?;
    Ok(true)
}

/// An earlier try was cut off halfway. Start clean.
async fn clear(c: &Core, m: &Mirror, u: &User) -> Res<()> {
    if let Some(id) = &m.project_id && let Ok(p) = own_project(c, id, u).await && p.open() { delete_project(c, &p).await? }
    q!(c, "UPDATE mirrors SET project_id = NULL, seen = '[]' WHERE id = ?", &m.id).run().await?;
    Ok(())
}
fn check_license(id: &str) -> Res<()> { if may_share(id) { Ok(()) } else { stop(400, "Its license doesn't let us share the file.") } }

/// Puts it out, unless its plugin name is already taken here: two of them would leave every dependency pointing nowhere.
async fn finish(c: &Core, m: &Mirror, u: &User, p: &Project, repo: &str, page: &str) -> Res<String> {
    let by = repo.split('/').next().unwrap_or("");
    c.batch(vec![
        q!(c, "UPDATE projects SET made_by = ?, mirror = ?, ai_stated = 0 WHERE id = ?", by, page, &p.id),
        q!(c, "UPDATE mirrors SET repo = ? WHERE id = ?", repo, &m.id),
        q!(c, "INSERT OR IGNORE INTO project_tags (project_id, kind, value) SELECT ?1, 'category', 'utility' WHERE NOT EXISTS (SELECT 1 FROM project_tags WHERE project_id = ?1 AND kind = 'category')", &p.id),
    ]).await?;
    let same: Option<String> = q!(c, "SELECT o.title FROM versions v, json_each(v.names) j JOIN project_names a ON a.name = j.value JOIN projects o ON o.id = a.project_id WHERE v.project_id = ?1 AND o.id != ?1 AND o.status = 'published' AND o.kind = ?2 LIMIT 1", &p.id, p.kind.id()).value("title").await?;
    if let Some(t) = same { return stop(409, format!("{t} is here already, and its file has the same plugin name.")) }
    Ok(if submit_project(c, u, &get_project(c, &p.id, Some(u)).await?).await? == "published" { "Public." } else { "Waiting for a moderator, because of something in its file." }.into())
}

async fn from_github(c: &Core, m: &Mirror) -> Res<String> {
    let u = keeper(c).await?;
    clear(c, m, &u).await?;
    let license = github_text(&format!("https://raw.githubusercontent.com/{}/HEAD/LICENSE", m.r#ref)).await?;
    let license = match license { Some(t) => Some(t), None => github_text(&format!("https://raw.githubusercontent.com/{}/HEAD/LICENSE.txt", m.r#ref)).await? };
    let license = readme::license(&license.unwrap_or_default());
    check_license(license)?;
    let (id, _) = remote::import_repo(c, &u, &Job { id: m.id.clone(), user_id: u.id.clone(), repo: m.r#ref.clone(), kind: Kind::Plugin, ai: None, categories: "[]".into(), publish: 0, status: String::new(), note: String::new(), tries: 1, project_id: None }).await?;
    c.batch(vec![q!(c, "UPDATE mirrors SET project_id = ? WHERE id = ?", &id, &m.id), q!(c, "UPDATE projects SET license = ? WHERE id = ?", license, &id)]).await?;
    let p = get_project(c, &id, Some(&u)).await?;
    match finish(c, m, &u, &p, &m.r#ref, &format!("https://github.com/{}", m.r#ref)).await {
        // Its releases come over like everyone else's.
        Ok(note) => { q!(c, "UPDATE projects SET sync = 'stable', sync_by = ?, sync_at = 0 WHERE id = ?", &u.id, &id).run().await?; Ok(note) }
        Err(e) => { clear(c, &Mirror { project_id: Some(id), ..m.clone() }, &u).await?; Err(e) }
    }
}

async fn from_modrinth(c: &Core, m: &Mirror) -> Res<String> {
    let u = keeper(c).await?;
    clear(c, m, &u).await?;
    let s: MrProject = mr(&format!("/project/{}", enc(&m.r#ref))).await?;
    if q!(c, "SELECT count(*) n FROM mirrors WHERE source = 'modrinth' AND ext_id = ? AND id != ?", &s.id, &m.id).count().await? > 0 { return stop(409, "It's in this list already, under another address.") }
    let Some(kind) = mr_kind(&s).filter(|k| *k == Kind::Plugin) else { return stop(400, "It isn't a plugin.") };
    let license = readme::license_id(s.license.as_ref().map_or("", |l| &l.id));
    check_license(license)?;
    let Ok(repo) = readme::parse_repo(s.source_url.as_deref().unwrap_or("")) else { return stop(400, "It has no repository on GitHub, so its author couldn't claim it.") };
    let by = repo.split('/').next().unwrap_or("").to_string();
    let page = format!("https://modrinth.com/plugin/{}", s.id);
    let body = format!("{}\n\n## About this page\n\nFetch added {} so that servers and other plugins can find it here. It's made by [{by}](https://github.com/{repo}), not by us, and its files are the ones from [its page on Modrinth]({page}), unchanged. The full description and help are there too.", s.description, s.title);
    let link = |l: &Option<String>| l.clone().filter(|l| l.starts_with("https://") && l.len() < 300 && !l.contains(|c: char| c.is_whitespace() || "\"'<>".contains(c))).unwrap_or_default();
    let mut cats: Vec<String> = s.categories.iter().filter_map(|x| mr_category(kind, x)).collect();
    cats.sort(); cats.dedup(); cats.truncate(4);
    let p = create_project(c, &u, NewProject { r#type: kind, slug: None, page: ProjectPatch {
        title: Some(cut(&s.title, 64).into()), summary: Some(format!("{:.<10}", cut(&s.description, 200))), body: Some(body), categories: Some(cats), license: Some(license.into()),
        links: Some(Links { source: format!("https://github.com/{repo}"), issues: link(&s.issues_url), wiki: link(&s.wiki_url), discord: link(&s.discord_url) }), ai: Some("none".into()), ai_note: None, side: None,
    } }, Via::Import).await?;
    q!(c, "UPDATE mirrors SET project_id = ?, ext_id = ? WHERE id = ?", &p.id, &s.id, &m.id).run().await?;
    let m = &Mirror { project_id: Some(p.id.clone()), ext_id: s.id.clone(), seen: "[]".into(), ..m.clone() };
    if let Some(i) = &s.icon_url && let Ok(d) = fetch_from(i, &["cdn.modrinth.com"], MAX_IMAGE as u64).await { let _ = set_icon(c, &p, d, Via::Import).await; }
    let rest = async { if bring(c, m, &p).await?.is_empty() { return stop(400, "None of its files could be used.") } finish(c, m, &u, &p, &repo, &page).await };
    match rest.await { Ok(note) => Ok(note), Err(e) => { clear(c, m, &u).await?; Err(e) } }
}

/// Adds the versions that aren't here yet, as drafts. The hash Modrinth gives has to fit the file.
async fn bring(c: &Core, m: &Mirror, p: &Project) -> Res<Vec<Version>> {
    let mine = Kind::Plugin.loaders();
    let mut all: Vec<MrVersion> = mr(&format!("/project/{}/version?include_changelog=false&loaders={}", m.ext_id, enc(&serde_json::to_string(mine)?))).await?;
    all.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    let known = games(c).await?;
    let sorted: Vec<(&str, Vec<&str>)> = all.iter().map(|v| (v.version_type.as_str(), v.loaders.iter().map(String::as_str).filter(|l| mine.contains(l)).collect())).collect();
    let mut seen = json_list(&m.seen);
    let mut out = vec![];
    let todo: Vec<&MrVersion> = newest(&sorted).into_iter().map(|n| &all[n]).filter(|v| !seen.contains(&v.id)).collect();
    let more = todo.len() > FILES;
    for v in todo.into_iter().take(FILES) {
        seen.push(v.id.clone());
        let one = async {
            let Some(f) = v.files.iter().find(|f| f.primary).or(v.files.first()) else { return stop(400, "It has no file.") };
            let on: Vec<String> = known.iter().filter(|g| v.game_versions.contains(g)).cloned().collect();
            if on.is_empty() { return stop(400, "It's for versions of Minecraft we don't have.") }
            let loaders: Vec<String> = v.loaders.iter().filter(|l| mine.contains(&l.as_str())).cloned().collect();
            let data = fetch_from(&f.url, &["cdn.modrinth.com"], p.kind.max_file()).await?;
            if !f.fits(&data) { return stop(400, "Its file isn't the one Modrinth describes.") }
            // Some use one number for every loader.
            let mut n = number(&v.version_number);
            if q!(c, "SELECT 1 n FROM versions WHERE project_id = ? AND number = ?", &p.id, &n).count().await? > 0 { n = number(&format!("{}-{}", cut(&n, 20), loaders[0])) }
            let made = create_version(c, p, VersionPatch { number: Some(n), channel: Some(v.version_type.clone()), changelog: Some(format!("[What changed, on Modrinth](https://modrinth.com/plugin/{}/version/{})", m.ext_id, v.id)), game_versions: Some(on), loaders: Some(loaders) }, Via::Import).await?;
            let size = data.len() as u64;
            match store_file(c, p, &made, &f.filename, Body::Bytes(data), size).await {
                Ok(r) if r.verdict != "blocked" => get_version(c, &made.id).await,
                r => { delete_version(c, p, &get_version(c, &made.id).await?).await?; match r { Err(e) => Err(e), Ok(_) => stop(400, "Its file didn't pass the checks.") } }
            }
        };
        match one.await { Ok(v) => out.push(v), Err(Oops::Said(f)) => worker::console_warn!("mirror {} {}: {}", m.r#ref, v.version_number, f.msg), Err(e) => return Err(e) }
    }
    // With more to get, it's the first in line again.
    q!(c, "UPDATE mirrors SET seen = ?, checked_at = CASE WHEN ? THEN 0 ELSE checked_at END WHERE id = ?", serde_json::to_string(&seen[seen.len().saturating_sub(60)..])?, more, &m.id).run().await?;
    Ok(out)
}

async fn look(c: &Core, m: &Mirror) -> Res<String> {
    let u = keeper(c).await?;
    let p = own_project(c, m.project_id.as_deref().unwrap_or(""), &u).await?;
    let mut note = format!("Up to date on {}.", short_date(today()));
    for v in bring(c, m, &p).await? { note = if submit_version(c, &u, &p, &v).await? == "published" { format!("Added {} on {}.", v.number, short_date(today())) } else { format!("{} is waiting for a moderator.", v.number) } }
    Ok(note)
}

// ---------------------------------------------------------------- handing it to the author

/// Different for each person and project, so finding someone else's code in a repository proves nothing.
pub fn code(p: &Project, u: &User) -> String { format!("fetch-claim-{}", &sha256(&format!("claim:{}:{}", p.id, u.id))[..24]) }
pub async fn claimable(c: &Core, r: &str) -> Res<(Project, Mirror)> {
    let p = get_project(c, r, None).await?;
    match of(c, &p.id).await? { Some(m) if !p.mirror.is_empty() && !m.repo.is_empty() => Ok((p, m)), _ => stop(404, "This project already belongs to its author.") }
}
pub async fn by_file(c: &Core, r: &str, u: &User) -> Res<Project> {
    let (p, m) = claimable(c, r).await?;
    let code = code(&p, u);
    for path in PROOF { if github_text(&format!("https://raw.githubusercontent.com/{}/HEAD/{path}", m.repo)).await?.is_some_and(|t| proves(&t, &code)) { return hand(c, p, u).await } }
    stop(400, format!("The code isn't in {} yet. GitHub can take five minutes to show a new file.", m.repo))
}
pub async fn by_account(c: &Core, r: &str, u: &User, w: &crate::logins::Who) -> Res<Project> {
    let (p, m) = claimable(c, r).await?;
    if crate::logins::runs(w, &m.repo).await? { hand(c, p, u).await } else { stop(403, format!("The GitHub account {} doesn't run {}. Use an account that's an admin there, or put the code in a file.", w.name, m.repo)) }
}
async fn hand(c: &Core, p: Project, u: &User) -> Res<Project> {
    let keeper = keeper(c).await?;
    // Only the first one gets it.
    if q!(c, "UPDATE projects SET owner_id = ?, made_by = '', mirror = '', sync = '', sync_note = '', updated_at = ? WHERE id = ? AND owner_id = ? AND mirror != ''", &u.id, now(), &p.id, &keeper.id).run().await? == 0 { return stop(409, "Someone just claimed it.") }
    c.batch(vec![
        q!(c, "UPDATE mirrors SET status = 'claimed', note = ? WHERE project_id = ?", format!("Claimed by {} on {}.", u.username, short_date(today())), &p.id),
        notify(c, &u.id, "invite", &format!("{} is yours now", p.title), "Read through its page, and add your next version here.", &format!("/manage/{}", p.id))?,
        q!(c, "INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) SELECT lower(hex(randomblob(8))), id, 'changes', ?, ?, ?, ? FROM users WHERE role = 'admin'", format!("{} claimed {}", u.username, p.title), "They showed that they run its repository on GitHub.", p.url(), now()),
    ]).await?;
    get_project(c, &p.id, Some(u)).await
}
