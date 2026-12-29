//! The admin panel: reading it, and what staff can change from it. Every change is written to the audit log.
use crate::core::*;
use crate::projects::*;
use crate::{logins, mail, orgs, q};
use fetch_core::catalog::*;
use fetch_core::model::*;
use fetch_core::util::*;
use fetch_core::views::admin::{self as view, Shell};
use maud::Markup;
use serde::Deserialize;
use std::cell::RefCell;

/// A page to draw, or somewhere else to go.
pub enum Shown { Page(String, Markup), Go(String) }

const PER: i64 = 40;
const REPORT: &str = "SELECT r.id, r.reason, r.body, r.created_at, r.resolved, r.handled_by, r.handled_at, p.title, p.id AS project_id, w.username AS reporter, o.username AS owner FROM reports r JOIN projects p ON p.id = r.project_id JOIN users o ON o.id = p.owner_id LEFT JOIN users w ON w.id = r.user_id";
const AUDIT: &str = "SELECT actor, action, target_kind, target_id, target, note, created_at FROM audit";
const PERSON: &str = "u.id, u.username, u.avatar_key, u.role, u.trusted, u.banned, u.banned_until, u.created_at, u.totp_on, u.org";
const FLAGGED: &str = "((f.scan = 'review' AND v.status = 'review') OR (f.scan = 'blocked' AND v.status != 'rejected'))";

/// One line for the audit log, to go in the same batch as the change it records.
#[allow(clippy::too_many_arguments)]
pub fn audit(c: &Core, me: &User, action: &str, kind: &str, id: &str, name: &str, about: &str, note: &str) -> Res<Query> {
    Ok(q!(c, "INSERT INTO audit (id, actor_id, actor, action, target_kind, target_id, target, about_user, note, created_at) VALUES (?,?,?,?,?,?,?,?,?,?)", new_id(), &me.id, &me.username, action, kind, id, name, about, cut(note, 300), now()))
}

// ---------------------------------------------------------------- site settings

#[derive(Clone)]
pub struct Site { pub signups: bool, pub banner: String, pub tone: String }
impl Default for Site { fn default() -> Self { Site { signups: true, banner: String::new(), tone: "info".into() } } }
thread_local!(static SITE: RefCell<Option<(i64, Site)>> = const { RefCell::new(None) });
/// The settings as of a minute ago at most. Read once a minute, not on every request.
pub async fn refresh(c: &Core) -> Res<()> {
    if SITE.with_borrow(|s| s.as_ref().is_some_and(|s| now() - s.0 < 60_000)) { return Ok(()) }
    #[derive(Deserialize)] struct Row { key: String, value: String }
    let rows: Vec<Row> = q!(c, "SELECT key, value FROM settings WHERE key IN ('signups', 'banner', 'banner_tone')").all().await?;
    let get = |k: &str| rows.iter().find(|r| r.key == k).map(|r| r.value.clone()).unwrap_or_default();
    let s = Site { signups: get("signups") != "closed", banner: get("banner"), tone: if get("banner_tone") == "warn" { "warn".into() } else { "info".into() } };
    SITE.set(Some((now(), s)));
    Ok(())
}
pub fn site() -> Site { SITE.with_borrow(|s| s.as_ref().map(|s| s.1.clone()).unwrap_or_default()) }

/// Suspensions with an end are lifted by the five-minute timer.
pub async fn lift_ended(c: &Core) -> Res<()> {
    q!(c, "UPDATE users SET banned = 0, banned_note = '', banned_at = NULL, banned_until = NULL WHERE banned = 1 AND banned_until IS NOT NULL AND banned_until < ?", now()).run().await?;
    Ok(())
}

// ---------------------------------------------------------------- pages

async fn waiting(c: &Core) -> Res<Waiting> {
    Ok(q!(c, format!("SELECT (SELECT count(*) FROM projects p WHERE p.status = 'review' OR (p.status = 'published' AND EXISTS (SELECT 1 FROM versions v WHERE v.project_id = p.id AND v.status = 'review'))) AS queue,
        (SELECT count(*) FROM projects WHERE asked = 1) AS asked, (SELECT count(*) FROM reports WHERE resolved = 0) AS reports,
        (SELECT count(*) FROM files f JOIN versions v ON v.id = f.version_id WHERE {FLAGGED}) AS flagged,
        (SELECT count(*) FROM imports WHERE status = 'failed' AND updated_at > ?) AS failed"), now() - 7 * DAY).one().await?.unwrap_or_default())
}
/// Puts a page from somewhere else into the panel, with its sidebar.
pub async fn framed(c: &Core, me: &User, at: &str, body: Markup) -> Res<Markup> {
    let w = waiting(c).await?;
    Ok(view::shell(&Shell { at, me, waiting: &w }, body))
}
fn pages(total: i64) -> i64 { ((total + PER - 1) / PER).max(1) }
fn days(rows: Vec<Day>) -> Vec<Day> { fill_days(rows) }
fn like(s: &str) -> String { format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")) }

pub async fn view(c: &Core, me: &User, q: &Params, rest: &[&str]) -> Res<Shown> {
    let w = waiting(c).await?;
    let admin = me.role == "admin";
    let page = q.get("page").parse::<i64>().unwrap_or(1).clamp(1, 10_000);
    let (title, at, body): (String, &str, Markup) = match rest {
        [] => {
            let r = c.batch(vec![
                q!(c, "SELECT (SELECT count(*) FROM users WHERE org = 0) AS users, (SELECT count(*) FROM users WHERE org = 0 AND created_at > ?1) AS users_week, (SELECT count(*) FROM users WHERE org = 1) AS orgs,
                    (SELECT count(*) FROM users WHERE role != 'user') AS staff, (SELECT count(*) FROM users WHERE banned = 1) AS banned, (SELECT count(*) FROM users WHERE totp_on = 1 AND org = 0) AS two_step, (SELECT count(*) FROM users WHERE email != '') AS with_email,
                    (SELECT count(*) FROM projects) AS projects, (SELECT count(*) FROM projects WHERE status = 'published') AS public, (SELECT count(*) FROM projects WHERE status = 'draft') AS drafts, (SELECT count(*) FROM projects WHERE status = 'rejected') AS rejected,
                    (SELECT count(*) FROM versions) AS versions, (SELECT count(*) FROM files) AS files, (SELECT coalesce(sum(size), 0) FROM files) AS bytes, (SELECT coalesce(sum(downloads), 0) FROM projects) AS downloads,
                    (SELECT coalesce(sum(downloads), 0) FROM daily WHERE day > ?2) AS downloads_week, (SELECT count(*) FROM follows) AS follows, (SELECT count(*) FROM collections) AS lists", now() - 7 * DAY, today() - 7),
                q!(c, "SELECT created_at / 86400000 AS day, count(*) AS downloads FROM users WHERE org = 0 AND created_at >= ? GROUP BY day", (today() - 29) * DAY),
                q!(c, "SELECT day, sum(downloads) AS downloads FROM daily WHERE day > ? GROUP BY day", today() - 30),
                q!(c, format!("SELECT {PERSON} FROM users u ORDER BY u.created_at DESC LIMIT 6")),
                q!(c, format!("{AUDIT} ORDER BY created_at DESC LIMIT 8")),
                q!(c, format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.status = 'published' AND p.trend > 0 ORDER BY p.trend DESC LIMIT 5")),
            ]).await?;
            let o: Overview = r[0].results()?.into_iter().next().unwrap_or_default();
            ("Overview".into(), "overview", view::overview(view::Home { o: &o, w: &w, joins: &days(r[1].results()?), downloads: &days(r[2].results()?), newest: &r[3].results()?, log: &r[4].results()?, trending: &r[5].results()? }))
        }
        ["review"] => {
            let r = c.batch(vec![
                q!(c, format!("SELECT {CARD}, (SELECT count(*) FROM versions v WHERE v.project_id = p.id AND v.status = 'review') AS waiting FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.status = 'review' OR (p.status = 'published' AND EXISTS (SELECT 1 FROM versions v WHERE v.project_id = p.id AND v.status = 'review')) ORDER BY p.updated_at LIMIT 100")),
                q!(c, format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.asked = 1 ORDER BY p.updated_at LIMIT 60")),
            ]).await?;
            ("Review queue".into(), "review", view::review_queue(&r[0].results()?, &r[1].results()?))
        }
        ["reports"] => {
            let open = q.get("state") != "handled";
            let list: Vec<Report> = q!(c, format!("{REPORT} WHERE r.resolved = ? ORDER BY r.created_at {} LIMIT 100", if open { "" } else { "DESC" }), if open { 0 } else { 1 }).all().await?;
            ("Reports".into(), "reports", view::reports(&list, open, (w.reports, 0)))
        }
        ["members"] => {
            let (role, state, sort, name) = (q.get("role"), q.get("state"), q.get("sort"), cut(q.get("q").trim(), 60));
            let mut w2: Vec<&str> = vec!["1 = 1"];
            let mut args: Vec<Arg> = vec![];
            if !name.is_empty() { w2.push("u.username LIKE ? ESCAPE '\\'"); args.push(like(name).into()) }
            w2.push(match role { "user" => "u.role = 'user' AND u.org = 0", "staff" => "u.role != 'user'", "moderator" => "u.role = 'moderator'", "admin" => "u.role = 'admin'", "org" => "u.org = 1", _ => "1 = 1" });
            w2.push(match state { "active" => "u.banned = 0", "suspended" => "u.banned = 1", "trusted" => "u.trusted = 1", "untrusted" => "u.trusted = 0 AND u.org = 0", "twostep" => "u.totp_on = 1", "email" => "u.email != ''", _ => "1 = 1" });
            let order = match sort { "oldest" => "u.created_at", "name" => "u.username COLLATE NOCASE", "downloads" => "downloads DESC", "projects" => "projects DESC", "seen" => "seen DESC NULLS LAST", _ => "u.created_at DESC" };
            let wh = w2.join(" AND ");
            let total = Query::new(&c.db, &format!("SELECT count(*) n FROM users u WHERE {wh}"), args.clone())?.count().await?;
            let mut a2: Vec<Arg> = args;
            a2.push((PER).into()); a2.push(((page - 1) * PER).into());
            let list: Vec<Person> = Query::new(&c.db, &format!("SELECT {PERSON}, u.email != '' AS has_email, (SELECT count(*) FROM projects p WHERE p.owner_id = u.id) AS projects, (SELECT coalesce(sum(downloads), 0) FROM projects p WHERE p.owner_id = u.id) AS downloads, (SELECT max(created_at) FROM sessions s WHERE s.user_id = u.id AND s.created_at > 0) AS seen FROM users u WHERE {wh} ORDER BY {order} LIMIT ? OFFSET ?"), a2)?.all().await?;
            let at = match (role, state) { ("staff", _) => "staff", (_, "suspended") => "suspended", _ => "members" };
            let f = view::Filter { q: name, role, state, sort, page, pages: pages(total), total };
            ("Members".into(), at, view::members(&list, &f))
        }
        ["members", who] => {
            let Some(p) = q!(c, "SELECT id, username, bio, avatar_key, role, trusted, banned, banned_note, banned_at, banned_until, created_at, totp_on, org, email, modrinth_user FROM users WHERE username = ?1 OR id = ?1", *who).one::<Profile>().await? else { return stop(404, "There's nobody here with that name.") };
            let id = p.id.as_str();
            let r = c.batch(vec![
                q!(c, "SELECT (SELECT count(*) FROM projects WHERE owner_id = ?1) AS projects, (SELECT count(*) FROM projects WHERE owner_id = ?1 AND status = 'published') AS public, (SELECT count(*) FROM versions v JOIN projects p ON p.id = v.project_id WHERE p.owner_id = ?1) AS versions,
                    (SELECT coalesce(sum(downloads), 0) FROM projects WHERE owner_id = ?1) AS downloads, (SELECT coalesce(sum(follows), 0) FROM projects WHERE owner_id = ?1) AS follows, (SELECT count(*) FROM follows WHERE user_id = ?1) AS following,
                    (SELECT count(*) FROM reports r JOIN projects p ON p.id = r.project_id WHERE p.owner_id = ?1) AS reported, (SELECT count(*) FROM reports WHERE user_id = ?1) AS reports, (SELECT count(*) FROM collections WHERE owner_id = ?1) AS lists,
                    (SELECT max(created_at) FROM sessions WHERE user_id = ?1 AND created_at > 0) AS last_login", id),
                q!(c, format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.owner_id = ? ORDER BY p.downloads DESC LIMIT 8"), id),
                q!(c, "SELECT v.number, v.status, v.created_at, p.title, p.id AS project_id FROM versions v JOIN projects p ON p.id = v.project_id WHERE p.owner_id = ? ORDER BY v.created_at DESC LIMIT 8", id),
                q!(c, "SELECT d.day, sum(d.downloads) AS downloads FROM daily d JOIN projects p ON p.id = d.project_id WHERE p.owner_id = ? AND d.day > ? GROUP BY d.day", id, today() - 30),
                q!(c, format!("{REPORT} WHERE p.owner_id = ? ORDER BY r.created_at DESC LIMIT 20"), id),
                q!(c, format!("{REPORT} WHERE r.user_id = ? ORDER BY r.created_at DESC LIMIT 20"), id),
                q!(c, format!("{AUDIT} WHERE about_user = ? ORDER BY created_at DESC LIMIT 30"), id),
                q!(c, "SELECT id, author, body, created_at FROM staff_notes WHERE user_id = ? ORDER BY created_at DESC", id),
                q!(c, "SELECT id, agent, created_at FROM sessions WHERE user_id = ? AND expires_at > ? ORDER BY created_at DESC LIMIT 30", id, now()),
                q!(c, "SELECT id, name, hint, scopes, created_at, last_used_at, expires_at FROM tokens WHERE user_id = ? ORDER BY created_at DESC", id),
                q!(c, "SELECT provider, name, created_at FROM logins WHERE user_id = ?", id),
                q!(c, "SELECT id, name, created_at FROM oauth_grants WHERE user_id = ? ORDER BY created_at DESC", id),
                q!(c, "SELECT o.username, m.role FROM org_members m JOIN users o ON o.id = m.org_id WHERE m.user_id = ? AND m.accepted = 1", id),
                q!(c, "SELECT i.repo, i.status, i.note, i.tries, i.updated_at, u.username AS owner FROM imports i JOIN users u ON u.id = i.user_id WHERE i.user_id = ? ORDER BY i.created_at DESC LIMIT 10", id),
            ]).await?;
            let n: Numbers = r[0].results()?.into_iter().next().unwrap_or_default();
            // Sessions, keys and apps are for admins: they show where and how someone works.
            let (sessions, keys, apps) = if admin { (r[8].results()?, r[9].results()?, r[11].results()?) } else { (vec![], vec![], vec![]) };
            (p.username.clone(), "members", view::account(view::Account { p: &p, n: &n, projects: &r[1].results()?, releases: &r[2].results()?, days: &days(r[3].results()?), against: &r[4].results()?, filed: &r[5].results()?,
                log: &r[6].results()?, notes: &r[7].results()?, sessions: &sessions, keys: &keys, logins: &r[10].results()?, apps: &apps, orgs: &r[12].results()?, imports: &r[13].results()?, me }))
        }
        ["projects"] => {
            let (state, kind, sort, name) = (q.get("state"), q.get("role"), q.get("sort"), cut(q.get("q").trim(), 60));
            let mut w2: Vec<&str> = vec!["1 = 1"];
            let mut args: Vec<Arg> = vec![];
            if !name.is_empty() { w2.push("(p.title LIKE ?1 ESCAPE '\\' OR u.username LIKE ?1 ESCAPE '\\' OR p.slug LIKE ?1 ESCAPE '\\')"); args.push(like(name).into()) }
            match state { "published" | "review" | "draft" | "rejected" => w2.push(match state { "published" => "p.status = 'published'", "review" => "p.status = 'review'", "draft" => "p.status = 'draft'", _ => "p.status = 'rejected'" }), "noai" => w2.push("p.ai_stated = 0"), _ => {} }
            let kinds: Vec<(&str, &str)> = KINDS.iter().map(|k| (k.id(), k.many())).collect();
            let kind = if kinds.iter().any(|k| k.0 == kind) { kind } else { "" };
            let kind_sql = format!("p.kind = '{kind}'"); // checked against the known kinds just above
            if !kind.is_empty() { w2.push(&kind_sql) }
            let order = match sort { "new" => "p.created_at DESC", "downloads" => "p.downloads DESC", "trending" => "p.trend DESC, p.downloads DESC", "follows" => "p.follows DESC", "name" => "p.title COLLATE NOCASE", _ => "p.updated_at DESC" };
            let wh = w2.join(" AND ");
            let total = Query::new(&c.db, &format!("SELECT count(*) n FROM projects p JOIN users u ON u.id = p.owner_id WHERE {wh}"), args.clone())?.count().await?;
            let n = args.len();
            let mut a2 = args;
            a2.push(PER.into()); a2.push(((page - 1) * PER).into());
            let list: Vec<Project> = Query::new(&c.db, &format!("SELECT {CARD} FROM projects p JOIN users u ON u.id = p.owner_id WHERE {wh} ORDER BY {order} LIMIT ?{} OFFSET ?{}", n + 1, n + 2), a2)?.all().await?;
            let f = view::Filter { q: name, role: kind, state, sort, page, pages: pages(total), total };
            ("Projects".into(), "projects", view::projects(&list, &f, &kinds))
        }
        ["files"] => {
            let r = c.batch(vec![
                q!(c, format!("SELECT f.name, f.size, f.scan, f.scan_report, f.created_at, v.number, p.title, p.id AS project_id, u.username AS owner FROM files f JOIN versions v ON v.id = f.version_id JOIN projects p ON p.id = v.project_id JOIN users u ON u.id = p.owner_id WHERE {FLAGGED} ORDER BY f.created_at DESC LIMIT 100")),
                q!(c, "SELECT count(*) AS n, coalesce(sum(size), 0) AS s FROM files"),
            ]).await?;
            #[derive(Deserialize)] struct All { n: i64, s: i64 }
            let all = r[1].results::<All>()?.into_iter().next().map_or((0, 0), |a| (a.n, a.s));
            ("Flagged files".into(), "files", view::files(&r[0].results()?, all))
        }
        ["imports"] => {
            let status = match q.get("status") { s @ ("waiting" | "failed" | "done") => s, _ => "" };
            let list: Vec<ImportRow> = if status.is_empty() { q!(c, "SELECT i.repo, i.status, i.note, i.tries, i.updated_at, u.username AS owner FROM imports i JOIN users u ON u.id = i.user_id ORDER BY i.updated_at DESC LIMIT 100").all().await? }
                else { q!(c, "SELECT i.repo, i.status, i.note, i.tries, i.updated_at, u.username AS owner FROM imports i JOIN users u ON u.id = i.user_id WHERE i.status = ? OR (? = 'waiting' AND i.status = 'running') ORDER BY i.updated_at DESC LIMIT 100", status, status).all().await? };
            ("Imports".into(), "imports", view::imports(&list, status))
        }
        ["mirrors"] => ("Added by Fetch".into(), "mirrors", view::mirrors(&crate::mirrors::list(c).await?, me.role == "admin")),
        ["log"] => {
            let what = match q.get("what") { s @ ("review" | "report" | "user" | "site") => s, _ => "" };
            let wh = match what { "review" => "action IN ('approve', 'reject', 'takedown')", "report" => "action LIKE 'report.%'", "user" => "action LIKE 'user.%'", "site" => "action LIKE 'site.%'", _ => "1 = 1" };
            let r = c.batch(vec![q!(c, format!("SELECT count(*) AS n FROM audit WHERE {wh}")), q!(c, format!("{AUDIT} WHERE {wh} ORDER BY created_at DESC LIMIT ? OFFSET ?"), PER, (page - 1) * PER)]).await?;
            #[derive(Deserialize)] struct N { n: i64 }
            let total = r[0].results::<N>()?.first().map_or(0, |x| x.n);
            ("Audit log".into(), "log", view::log(&r[1].results()?, page, pages(total), what))
        }
        ["site"] if admin => {
            refresh(c).await?;
            let s = site();
            let tables = ["users", "projects", "versions", "files", "reports", "sessions", "tokens", "notifications", "collections", "audit"];
            let mut list = vec![q!(c, format!("SELECT {PERSON} FROM users u WHERE u.role != 'user' ORDER BY u.role, u.username"))];
            list.push(q!(c, format!("SELECT {} ", tables.iter().map(|t| format!("(SELECT count(*) FROM {t}) AS {t}")).collect::<Vec<_>>().join(", "))));
            list.push(q!(c, "SELECT count(*) AS files, COALESCE(sum(v.named = 1), 0) AS read, EXISTS (SELECT 1 FROM settings WHERE key = ?) AS busy FROM versions v JOIN files f ON f.version_id = v.id JOIN projects p ON p.id = v.project_id WHERE p.kind IN ('plugin','mod')", crate::depends::JOB));
            let r = c.batch(list).await?;
            let names: NamesRead = r[2].results()?.into_iter().next().unwrap_or_default();
            let counts: serde_json::Value = r[1].results::<serde_json::Value>()?.into_iter().next().unwrap_or_default();
            let rows: Vec<(&str, i64)> = tables.iter().map(|t| (*t, counts.get(*t).and_then(|v| v.as_i64()).unwrap_or(0))).collect();
            let has = |k: &str| c.env.var(k).map(|v| !v.to_string().is_empty()).unwrap_or(false) || c.env.secret(k).map(|v| !v.to_string().is_empty()).unwrap_or(false);
            let with = logins::on(c);
            let setup = [
                ("Bot check", has("TURNSTILE_SECRET"), "Turnstile in front of log in and sign up"),
                ("Email", mail::on(c), "Confirmations, password resets and news, through Resend"),
                ("Log in with GitHub", with.contains(&"github"), "GITHUB_ID and GITHUB_SECRET"),
                ("Log in with Discord", with.contains(&"discord"), "DISCORD_ID and DISCORD_SECRET"),
                ("Visit counts", has("UMAMI_SCRIPT") && has("UMAMI_ID"), "Umami, without cookies"),
            ];
            ("Settings".into(), "site", view::site(view::Site { signups: s.signups, banner: &s.banner, banner_tone: &s.tone, setup: &setup, staff: &r[0].results()?, tables: &rows, names: &names }))
        }
        ["moderation"] => return Ok(Shown::Go("/admin/review".into())),
        _ => return stop(404, "There's nothing here."),
    };
    Ok(Shown::Page(title, view::shell(&Shell { at, me, waiting: &w }, body)))
}

// ---------------------------------------------------------------- changes

#[derive(Deserialize)] struct Target { id: String, username: String, role: String, avatar_key: Option<String> }

pub async fn act(c: &Core, me: &User, f: &Params, rest: &[&str]) -> Res<String> {
    let admin = me.role == "admin";
    match rest {
        ["reports", id] => {
            #[derive(Deserialize)] struct R { title: String, project_id: String, owner_id: String }
            let Some(r) = q!(c, "SELECT p.title, p.id AS project_id, p.owner_id FROM reports r JOIN projects p ON p.id = r.project_id WHERE r.id = ?", *id).one::<R>().await? else { return stop(404, "That report is gone.") };
            let open = f.get("do") == "reopen";
            c.batch(vec![
                if open { q!(c, "UPDATE reports SET resolved = 0, handled_by = '', handled_at = NULL WHERE id = ?", *id) } else { q!(c, "UPDATE reports SET resolved = 1, handled_by = ?, handled_at = ? WHERE id = ?", &me.username, now(), *id) },
                audit(c, me, if open { "report.reopen" } else { "report.handle" }, "project", &r.project_id, &r.title, &r.owner_id, "")?,
            ]).await?;
            Ok(if open { "/admin/reports?state=handled&m=done".into() } else { "/admin/reports?m=done".into() })
        }
        ["notes", id, "delete"] => {
            let n = if admin { q!(c, "DELETE FROM staff_notes WHERE id = ?", *id).run().await? } else { q!(c, "DELETE FROM staff_notes WHERE id = ? AND author_id = ?", *id, &me.id).run().await? };
            if n == 0 { return stop(403, "Only its author or an admin can delete a note.") }
            Ok("/admin?m=deleted".into())
        }
        ["site"] if admin => {
            let banner = cut(f.get("banner").trim(), 200).to_string();
            let set = |k: &str, v: &str| -> Res<Query> { Ok(q!(c, "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", k, v)) };
            let signups = if f.get("signups") == "closed" { "closed" } else { "open" };
            c.batch(vec![set("signups", signups)?, set("banner", &banner)?, set("banner_tone", if f.get("tone") == "warn" { "warn" } else { "info" })?,
                audit(c, me, "site.settings", "site", "", "", "", &format!("sign-ups {signups}{}", if banner.is_empty() { ", no notice".to_string() } else { format!(", notice \"{}\"", cut(&banner, 80)) }))?]).await?;
            SITE.set(None);
            Ok("/admin/site?m=saved".into())
        }
        ["mirrors"] if admin => {
            let list = if f.get("do") == "popular" { fetch_core::mirrors::POPULAR.iter().map(|(s, r)| (*s, r.to_string())).collect() } else { vec![fetch_core::mirrors::source(f.get("link"))?] };
            crate::mirrors::add(c, me, &list).await?;
            Ok("/admin/mirrors?m=mirroring".into())
        }
        ["mirrors", id] if admin => { crate::mirrors::again(c, id).await?; Ok("/admin/mirrors?m=mirroring".into()) }
        // Only marks the files. The five-minute timer reads them.
        ["names"] if admin => {
            c.batch(vec![q!(c, fetch_core::depends::READ_AGAIN), q!(c, "INSERT OR REPLACE INTO settings (key, value) VALUES (?, '1')", crate::depends::JOB), audit(c, me, "site.names", "site", "", "", "", "")?]).await?;
            Ok("/admin/site?m=reading".into())
        }
        ["members", id, rest @ ..] => {
            let Some(t) = q!(c, "SELECT id, username, role, avatar_key FROM users WHERE id = ?", *id).one::<Target>().await? else { return stop(404, "There's nobody here with that name.") };
            let back = format!("/admin/members/{}?m=done", enc(&t.username));
            if rest == ["notes"] {
                let body = f.text("body");
                let body = cut(body.trim(), 2000);
                if body.is_empty() { return stop(400, "Write the note first.") }
                c.batch(vec![q!(c, "INSERT INTO staff_notes (id, user_id, author_id, author, body, created_at) VALUES (?,?,?,?,?,?)", new_id(), &t.id, &me.id, &me.username, body, now()), audit(c, me, "user.note", "user", &t.id, &t.username, &t.id, "")?]).await?;
                return Ok(format!("/admin/members/{}?m=saved#notes", enc(&t.username)));
            }
            if !admin { return stop(403, "Only an admin can change accounts.") }
            if t.id == me.id { return stop(403, "Ask another admin to change your own account.") }
            let log = |action: &str, note: &str| audit(c, me, action, "user", &t.id, &t.username, &t.id, note);
            // An admin's account is only changed by taking the role away first.
            let guard = || if t.role == "admin" { stop(403, "Make them a moderator or a member first.") } else { Ok(()) };
            match rest {
                ["sessions", sid] => { guard()?; c.batch(vec![q!(c, "DELETE FROM sessions WHERE id = ? AND user_id = ?", *sid, &t.id), log("user.session", "")?]).await?; }
                ["keys", kid] => { guard()?; c.batch(vec![q!(c, "DELETE FROM tokens WHERE id = ? AND user_id = ?", *kid, &t.id), log("user.key", "")?]).await?; }
                [] => match f.get("do") {
                    "role" => {
                        let role = f.get("role");
                        if !ROLE_NAMES.contains(&role) { return stop(400, "Pick a role.") }
                        if role != "user" && q!(c, "SELECT org FROM users WHERE id = ?", &t.id).value::<i64>("org").await? == Some(1) { return stop(400, "An organization can't be staff.") }
                        c.batch(vec![q!(c, "UPDATE users SET role = ? WHERE id = ?", role, &t.id), log("user.role", &format!("{} to {}", t.role, role))?]).await?;
                    }
                    d @ ("trust" | "untrust") => { guard()?; c.batch(vec![q!(c, "UPDATE users SET trusted = ? WHERE id = ?", d == "trust", &t.id), log(&format!("user.{d}"), "")?]).await?; }
                    "suspend" => {
                        guard()?;
                        let why = f.text("why");
                        let why = cut(why.trim(), 300);
                        if why.is_empty() { return stop(400, "Say why. They see it when they try to log in.") }
                        let until: Option<i64> = match f.get("for") { "1" => Some(now() + DAY), "7" => Some(now() + 7 * DAY), "30" => Some(now() + 30 * DAY), _ => None };
                        let mut list = vec![q!(c, "UPDATE users SET banned = 1, trusted = 0, banned_note = ?, banned_at = ?, banned_until = ? WHERE id = ?", why, now(), until, &t.id), q!(c, "DELETE FROM sessions WHERE user_id = ?", &t.id)];
                        if f.has("down") { list.push(q!(c, "UPDATE projects SET status = 'rejected', review_note = 'The account is suspended.' WHERE owner_id = ? AND status IN ('published','review')", &t.id)) }
                        list.push(log("user.suspend", &format!("{}{}: {why}", until.map_or("until lifted".to_string(), |u| format!("until {}", short_date(u.div_euclid(DAY)))), if f.has("down") { ", projects taken down" } else { "" }))?);
                        c.batch(list).await?;
                    }
                    "unsuspend" => { c.batch(vec![q!(c, "UPDATE users SET banned = 0, banned_note = '', banned_at = NULL, banned_until = NULL WHERE id = ?", &t.id), log("user.unsuspend", "")?]).await?; }
                    "logout" => { guard()?; c.batch(vec![q!(c, "DELETE FROM sessions WHERE user_id = ?", &t.id), log("user.logout", "")?]).await?; }
                    "keys" => { guard()?; c.batch(vec![q!(c, "DELETE FROM tokens WHERE user_id = ?", &t.id), log("user.keys", "")?]).await?; }
                    "apps" => { guard()?; c.batch(vec![q!(c, "DELETE FROM oauth_grants WHERE user_id = ?", &t.id), log("user.apps", "")?]).await?; }
                    "totp" => { guard()?; c.batch(vec![q!(c, "UPDATE users SET totp = NULL, totp_on = 0, totp_last = 0 WHERE id = ?", &t.id), log("user.totp", "")?]).await?; }
                    "delete" => {
                        guard()?;
                        if !f.get("confirm").trim().eq_ignore_ascii_case(&t.username) { return stop(400, format!("Type {} to delete the account.", t.username)) }
                        if let Some(o) = orgs::only_owner_of(c, &t.id).await? { return stop(400, format!("They're the only owner of {o}. Make someone else an owner, or delete it first.")) }
                        for p in projects_of(c, &t.id, true).await? { if p.owner_id == t.id { delete_project(c, &p).await? } }
                        c.batch(vec![q!(c, "DELETE FROM users WHERE id = ?", &t.id), log("user.delete", "")?]).await?;
                        if let Some(k) = t.avatar_key.as_ref().filter(|k| k.starts_with("media/")) { c.files()?.delete(k).await? }
                        return Ok("/admin/members?m=deleted".into());
                    }
                    _ => return stop(400, "Pick what to do."),
                },
                _ => return stop(404, "There's nothing here."),
            }
            Ok(back)
        }
        _ => stop(404, "There's nothing here."),
    }
}
const ROLE_NAMES: [&str; 3] = ["user", "moderator", "admin"];
