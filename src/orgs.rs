//! Organizations: projects that belong to a team instead of one person.
use crate::auth::{USER, taken};
use crate::core::*;
use crate::projects::*;
use crate::q;
use fetch_core::input;
use fetch_core::model::*;
use fetch_core::util::*;

const ORG: &str = "SELECT u.id, u.username, u.bio, u.avatar_key, m.role, m.accepted, (SELECT count(*) FROM projects p WHERE p.owner_id = u.id AND p.status = 'published') AS projects,
  (SELECT count(*) FROM org_members x WHERE x.org_id = u.id AND x.accepted = 1) AS members FROM org_members m JOIN users u ON u.id = m.org_id";

pub fn mine_query(c: &Core, user: &str) -> Res<Query> { Ok(q!(c, format!("{ORG} WHERE m.user_id = ? AND u.banned = 0 ORDER BY m.accepted, u.username"), user)) }
pub async fn mine(c: &Core, user: &str) -> Res<Vec<Org>> { mine_query(c, user)?.all().await }
pub fn people_query(c: &Core, org: &str) -> Res<Query> { Ok(q!(c, "SELECT m.user_id, u.username, u.avatar_key, m.accepted, m.role FROM org_members m JOIN users u ON u.id = m.user_id WHERE m.org_id = ? ORDER BY m.role DESC, m.created_at", org)) }

/// An organization, for someone who's in it.
pub async fn get(c: &Core, name: &str, u: &User) -> Res<Org> {
    match q!(c, format!("{ORG} WHERE m.user_id = ? AND u.username = ? AND m.accepted = 1"), &u.id, name).one().await? { Some(o) => Ok(o), None => stop(404, "There's no organization of yours with that name.") }
}
async fn boss(c: &Core, name: &str, u: &User) -> Res<Org> { let o = get(c, name, u).await?; if o.role == "owner" { Ok(o) } else { stop(403, "Only an owner of the organization can do that.") } }

pub async fn create(c: &Core, u: &User, name: &str, about: &str) -> Res<String> {
    let name = name.trim();
    input::username(name)?;
    if q!(c, "SELECT count(*) n FROM org_members WHERE user_id = ? AND role = 'owner'", &u.id).count().await? >= 10 { return stop(400, "You own 10 organizations already.") }
    let id = new_id();
    c.batch(vec![q!(c, "INSERT INTO users (id, username, password_hash, recovery_hash, bio, org, created_at) VALUES (?,?,'','',?,1,?)", &id, name, cut(about.trim(), 160), now()),
        q!(c, "INSERT INTO org_members (org_id, user_id, role, accepted, created_at) VALUES (?,?,'owner',1,?)", &id, &u.id, now())]).await.map_err(|e| taken(e, "That name is taken. People and organizations share the same names."))?;
    Ok(name.into())
}
pub async fn save(c: &Core, name: &str, u: &User, about: &str) -> Res<()> { let o = boss(c, name, u).await?; q!(c, "UPDATE users SET bio = ? WHERE id = ?", cut(about.trim(), 160), &o.id).run().await?; Ok(()) }
pub async fn picture(c: &Core, name: &str, u: &User, data: Vec<u8>) -> Res<()> {
    let o = boss(c, name, u).await?;
    match q!(c, format!("SELECT {USER} FROM users u WHERE u.id = ?"), &o.id).one::<User>().await? { Some(w) => set_avatar(c, &w, data).await, None => stop(404, "The organization is gone.") }
}

pub async fn invite(c: &Core, name: &str, u: &User, who: &str) -> Res<()> {
    let o = boss(c, name, u).await?;
    let id: Option<String> = q!(c, "SELECT id FROM users WHERE username = ? AND banned = 0 AND org = 0", who.trim()).value("id").await?;
    let Some(id) = id else { return stop(404, "There's nobody here with that name.") };
    if q!(c, "SELECT count(*) n FROM org_members WHERE org_id = ?", &o.id).count().await? >= 50 { return stop(400, "An organization holds 50 people.") }
    if q!(c, "INSERT OR IGNORE INTO org_members (org_id, user_id, created_at) VALUES (?,?,?)", &o.id, &id, now()).run().await? == 0 { return stop(409, "They're already in it, or haven't answered yet.") }
    notify(c, &id, "invite", &format!("{} invited you to {}", u.username, o.username), "Accept or decline in Settings.", "/settings")?.run().await?;
    Ok(())
}
pub async fn answer(c: &Core, org: &str, u: &User, yes: bool) -> Res<()> {
    let r = if yes { q!(c, "UPDATE org_members SET accepted = 1 WHERE org_id = ? AND user_id = ? AND accepted = 0", org, &u.id) } else { q!(c, "DELETE FROM org_members WHERE org_id = ? AND user_id = ? AND accepted = 0", org, &u.id) };
    if r.run().await? == 0 { stop(404, "That invitation isn't open anymore.") } else { Ok(()) }
}
/// There's always at least one owner. The check is part of the write, so two people can't step down at the same moment.
const NOT_LAST: &str = "(role = 'member' OR EXISTS (SELECT 1 FROM org_members x WHERE x.org_id = org_members.org_id AND x.user_id != org_members.user_id AND x.role = 'owner' AND x.accepted = 1))";
pub async fn remove(c: &Core, name: &str, u: &User, who: &str) -> Res<()> {
    let o = if who == u.id { get(c, name, u).await? } else { boss(c, name, u).await? };
    if q!(c, format!("DELETE FROM org_members WHERE org_id = ? AND user_id = ? AND {NOT_LAST}"), &o.id, who).run().await? == 0 { return stop(400, "Make someone else an owner first.") }
    // What they switched on for the team's projects stops with them.
    q!(c, "UPDATE projects SET sync = '', sync_note = 'Off, because the person who turned it on left.' WHERE owner_id = ? AND sync_by = ? AND sync != ''", &o.id, who).run().await?;
    Ok(())
}
pub async fn role(c: &Core, name: &str, u: &User, who: &str, owner: bool) -> Res<()> {
    let o = boss(c, name, u).await?;
    let n = if owner { q!(c, "UPDATE org_members SET role = 'owner' WHERE org_id = ? AND user_id = ? AND accepted = 1", &o.id, who) } else { q!(c, format!("UPDATE org_members SET role = 'member' WHERE org_id = ? AND user_id = ? AND {NOT_LAST}"), &o.id, who) };
    if n.run().await? == 0 { return stop(400, if owner { "They have to accept the invitation first." } else { "Make someone else an owner first." }) }
    Ok(())
}
pub async fn delete(c: &Core, name: &str, u: &User) -> Res<()> {
    let o = boss(c, name, u).await?;
    // Deleting it must never take projects with it.
    if q!(c, "DELETE FROM users WHERE id = ?1 AND org = 1 AND NOT EXISTS (SELECT 1 FROM projects WHERE owner_id = ?1)", &o.id).run().await? == 0 { return stop(400, "Move or delete its projects first.") }
    if let Some(k) = o.avatar_key.filter(|k| k.starts_with("media/")) { c.files()?.delete(k).await? }
    Ok(())
}
/// Organizations that would be left without an owner if this person went away.
pub async fn only_owner_of(c: &Core, user: &str) -> Res<Option<String>> {
    q!(c, "SELECT u.username FROM org_members m JOIN users u ON u.id = m.org_id WHERE m.user_id = ?1 AND m.role = 'owner' AND m.accepted = 1 AND NOT EXISTS (SELECT 1 FROM org_members x WHERE x.org_id = m.org_id AND x.user_id != ?1 AND x.role = 'owner' AND x.accepted = 1) LIMIT 1", user).value("username").await
}

/// Hands projects to an organization you're in, or takes them back. Only moves the ones you own.
pub async fn move_projects(c: &Core, u: &User, ids: &[String], to: &str) -> Res<i64> {
    if to != u.id && !mine(c, &u.id).await?.iter().any(|o| o.id == to && o.accepted == 1) { return stop(403, "You're not in that organization.") }
    let ids = serde_json::to_string(ids)?;
    let n = q!(c, format!("UPDATE projects AS p SET owner_id = ?1 WHERE p.owner_id != ?1 AND p.id IN (SELECT value FROM json_each(?3)) AND {BOSS}"), to, &u.id, &ids).run().await?;
    if n == 0 { return stop(400, "Nothing moved. You have to own a project to move it.") }
    q!(c, "DELETE FROM project_members WHERE user_id = ? AND project_id IN (SELECT value FROM json_each(?))", to, &ids).run().await?;
    Ok(n)
}
