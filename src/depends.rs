//! What versions need: where the author says it is, what the API adds to its answers, and reading older files for their names.
use crate::core::*;
use crate::{q, remote};
use fetch_core::catalog::Kind;
use fetch_core::depends::{self, FORGET_NAMES, KEEP_NAMES, NAMED, NEWEST, Pick, TARGETS, UNREAD, needed};
use fetch_core::model::*;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use worker::console_error;

/// Saves the author's choices for some of a version's dependencies. They count for the whole project, so later versions have them too.
pub async fn pick(c: &Core, p: &Project, v: &Version, list: Vec<Pick>) -> Res<()> {
    depends::check(&list, v)?;
    let now = needed(v);
    let mut b = vec![];
    for x in list {
        // Written the way the file has it.
        let Some(d) = now.iter().find(|d| d.name.eq_ignore_ascii_case(&x.name)) else { continue };
        b.push(q!(c, "DELETE FROM targets WHERE project_id = ? AND name = ?", &p.id, &d.name));
        if x.automatic { continue }
        let target = match x.project.as_deref().map(str::trim) {
            Some(r) => match q!(c, "SELECT id FROM projects WHERE (slug = ?1 OR id = ?1) AND status = 'published'", r).value::<String>("id").await? {
                Some(id) if id == p.id => return stop(400, format!("{} can't be this project itself.", d.name)),
                Some(id) => Some(id),
                None => return stop(404, format!("There's no public project called \"{r}\" here, so {} can't point to it.", d.name)),
            },
            None => None,
        };
        let there = match x.external {
            Some(e) => {
                let given = e.id.as_ref().is_some_and(|i| !i.trim().is_empty());
                let mut e = depends::external(e)?;
                // Modrinth's addresses have a slug, which its owner can change. The id stays.
                if e.source == "modrinth" && !given {
                    let Some(slug) = e.id.take() else { return stop(400, format!("Add the Modrinth project's id for {}, or link to its page on modrinth.com.", d.name)) };
                    e.id = Some(match &d.external { Some(old) if old.url == e.url && old.id.is_some() => old.id.clone().unwrap_or_default(), _ => remote::modrinth_id(&slug).await? });
                }
                Some(e)
            }
            None => None,
        };
        let (source, id, url) = there.map_or((None, None, None), |e| (Some(e.source), e.id, Some(e.url)));
        b.push(q!(c, "INSERT INTO targets (project_id, name, target_id, source, ext_id, url) VALUES (?,?,?,?,?,?)", &p.id, &d.name, target, source, id, url));
    }
    c.batch(b).await?;
    Ok(())
}

#[derive(Deserialize)] struct Row { id: String, targets: String }
/// Adds the targets to versions that were read without them.
pub async fn with_targets(c: &Core, list: &mut [&mut Version]) -> Res<()> {
    let ids: HashSet<&str> = list.iter().map(|v| &v.id[..]).collect();
    if ids.is_empty() { return Ok(()) }
    let mut rows: HashMap<String, String> = q!(c, format!("SELECT v.id, {TARGETS} AS targets FROM versions v WHERE v.id IN (SELECT value FROM json_each(?))"), serde_json::to_string(&ids)?).all::<Row>().await?.into_iter().map(|r| (r.id, r.targets)).collect();
    for v in list { v.targets = rows.remove(&v.id).unwrap_or_default() }
    Ok(())
}
/// Which of these projects need something that isn't here, going by the newest version of each.
pub async fn outside(c: &Core, list: &[Project]) -> Res<HashSet<String>> {
    if list.is_empty() { return Ok(HashSet::new()) }
    let newest: Vec<Version> = q!(c, format!("SELECT v.id, v.project_id, v.number, v.channel, v.loaders, v.game_versions, v.depends, v.status, v.downloads, v.created_at, {TARGETS} AS targets FROM versions v WHERE v.id IN {NEWEST} AND v.depends != '[]'"), serde_json::to_string(&list.iter().map(|p| &p.id).collect::<Vec<_>>())?).all().await?;
    Ok(newest.into_iter().filter(depends::requires_external).map(|v| v.project_id).collect())
}

// ---------------------------------------------------------------- files from before their names were kept

/// The job is on while this row is in the settings.
pub const JOB: &str = "read_names";
/// One run stays under the free plan's 50 queries. Each one gets its own object, and so its own limits.
const AT_ONCE: i64 = 8;

/// Goes on with the job, if an admin started it. A file is always read whole and written in one go, so it can stop or start over anywhere.
pub async fn work(c: &Core) -> Res<()> {
    if q!(c, "SELECT count(*) n FROM settings WHERE key = ?", JOB).count().await? == 0 { return Ok(()) }
    for n in 0..4 { if c.ask::<i64>(&format!("names-{n}"), "names", &"").await? == 0 { q!(c, "DELETE FROM settings WHERE key = ?", JOB).run().await?; break } }
    Ok(())
}
/// Reads the next few files, inside the Durable Object. Says how many it took, so nothing left is 0.
pub async fn read_some(c: &Core) -> Res<i64> {
    #[derive(Deserialize)] struct F { id: String, project_id: String, kind: Kind, file_id: String, r2_key: String, size: i64 }
    let list: Vec<F> = q!(c, UNREAD, AT_ONCE).all().await?;
    let n = list.len() as i64;
    for f in list {
        match crate::heavy::describe(c, f.kind, &f.r2_key, f.size as u64).await {
            Ok(d) => { c.batch(vec![q!(c, NAMED, serde_json::to_string(&d.names)?, serde_json::to_string(&d.depends)?, &f.id, &f.file_id), q!(c, FORGET_NAMES, &f.project_id), q!(c, KEEP_NAMES, &f.project_id)]).await?; }
            Err(e) => { console_error!("names {}: {e:?}", f.id); q!(c, "UPDATE versions SET named = named - 1 WHERE id = ?", &f.id).run().await?; }
        }
    }
    Ok(n)
}
