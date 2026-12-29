//! The admin panel: what waits on staff, every member and project, and a record of what staff did.
use super::icons::{i, icon};
use super::pages::pager;
use super::ui::*;
use crate::model::*;
use crate::util::*;
use maud::{Markup, PreEscaped, html};

/// What the sidebar needs on every page.
pub struct Shell<'a> { pub at: &'a str, pub me: &'a User, pub waiting: &'a Waiting }

const ROLES: [(&str, &str); 3] = [("user", "Member"), ("moderator", "Moderator"), ("admin", "Admin")];
fn role_name(r: &str) -> &'static str { ROLES.iter().find(|x| x.0 == r).map_or("Member", |x| x.1) }
fn date(ms: i64) -> String { let (y, _, _) = civil(ms.div_euclid(DAY)); format!("{}, {y}", short_date(ms.div_euclid(DAY))) }
fn when(ms: i64) -> Markup { html! { time datetime=(iso(ms)) title=(date(ms)) { (ago(ms)) } } }
fn why(r: &str) -> &'static str { match r { "malware" => "Harmful", "stolen" => "Someone else's work", "ai" => "AI not labelled", _ => "Other" } }
fn badge(n: i64) -> Markup { html! { @if n > 0 { b.count { (if n > 99 { "99+".into() } else { n.to_string() }) } } } }

/// The sidebar and the page next to it.
#[inline(never)]
pub fn shell(s: &Shell, body: Markup) -> Markup {
    let w = s.waiting;
    let admin = s.me.role == "admin";
    let groups: Vec<(&str, Vec<(&str, &str, &str, i64)>)> = vec![
        ("Today", vec![("overview", "/admin", "chart", 0), ("review", "/admin/review", "shield", w.queue + w.asked), ("reports", "/admin/reports", "flag", w.reports)]),
        ("People", vec![("members", "/admin/members", "user", 0), ("staff", "/admin/members?role=staff", "team", 0), ("suspended", "/admin/members?state=suspended", "not", 0)]),
        ("Content", vec![("projects", "/admin/projects", "grid", 0), ("files", "/admin/files", "file", w.flagged), ("imports", "/admin/imports", "rss", w.failed), ("mirrors", "/admin/mirrors", "down", 0)]),
        ("Records", vec![("log", "/admin/log", "book", 0)]),
    ];
    let names = |k: &str| match k { "overview" => "Overview", "review" => "Review queue", "reports" => "Reports", "members" => "Members", "staff" => "Staff", "suspended" => "Suspended", "projects" => "Projects", "files" => "Flagged files", "imports" => "Imports", "mirrors" => "Added by Fetch", "log" => "Audit log", _ => "Settings" };
    html! { div.wrap.admin {
        nav.admin-side aria-label="Admin" {
            div.admin-who { (avatar(&s.me.username, s.me.avatar_key.as_deref(), Pic::S)) div { b { (s.me.username) } span { (role_name(&s.me.role)) } } }
            @for (g, links) in &groups { div.admin-group { p { (g) } @for (k, href, ic, n) in links { a href=(href) aria-current=[(*k == s.at).then_some("page")] { (i(ic)) span { (names(k)) } (badge(*n)) } } } }
            @if admin { div.admin-group { p { "Site" } a href="/admin/site" aria-current=[(s.at == "site").then_some("page")] { (i("gear")) span { "Settings" } } } }
        }
        div.admin-main { (body) }
    } }
}

fn head(title: &str, lead: &str, end: Markup) -> Markup {
    html! { div.admin-head { div { h1 { (title) } @if !lead.is_empty() { p.muted { (lead) } } } (end) } }
}
fn tile(href: &str, label: &str, value: &str, sub: &str) -> Markup {
    html! { a.tile href=(href) { span { (label) } b { (value) } @if !sub.is_empty() { small { (sub) } } } }
}
/// A bar for each of the last 30 days.
#[inline(never)]
pub fn bars(days: &[Day], what: &str, empty: &str) -> Markup {
    let (top, sum) = (days.iter().map(|d| d.downloads).max().unwrap_or(0), days.iter().map(|d| d.downloads).sum::<i64>());
    if sum == 0 { return html! { div.chart-empty { (icon("chart", 40)) p { (empty) } } } }
    let shown: String = days.iter().enumerate().map(|(n, d)| {
        let h = if d.downloads == 0 { 0. } else { (d.downloads as f64 / top as f64 * 112.).max(3.) };
        format!("<rect x=\"{}\" y=\"{:.1}\" width=\"16\" height=\"{h:.1}\"><title>{}: {}</title></rect>", n * 20 + 2, 120. - h, short_date(d.day), thousands(d.downloads))
    }).collect();
    html! { figure.chart { figcaption { b { (thousands(sum)) } " " (what) " in 30 days, " b { (thousands(top)) } " on the busiest day." }
        svg viewBox={ "0 0 " (days.len() * 20) " 120" } role="img" aria-label={ (sum) " " (what) " in 30 days" } preserveAspectRatio="none" { (PreEscaped(shown)) }
        div.axis aria-hidden="true" { span { (short_date(days[0].day)) } span { (short_date(days[days.len() - 1].day)) } } } }
}
fn person_tags(role: &str, banned: i64, banned_until: Option<i64>, trusted: i64, totp: i64, org: i64) -> Markup {
    html! {
        @if org == 1 { span.tag { (icon("team", 10)) "Organization" } }
        @if role != "user" { span.tag.tag-staff { (icon("shield", 10)) (role_name(role)) } }
        @if banned == 1 { span.tag.tag-rejected { (icon("not", 10)) @if let Some(u) = banned_until { "Suspended until " (short_date(u.div_euclid(DAY))) } @else { "Suspended" } } }
        @if trusted == 1 && banned == 0 { span.tag.tag-published { (icon("check", 10)) "Trusted" } }
        @if totp == 1 { span.tag { (icon("key", 10)) "Two-step" } }
    }
}
/// One line of the audit log, as a sentence.
fn said(a: &Audit) -> Markup {
    let target = || html! { @match a.target_kind.as_str() {
        "user" => a href={ "/admin/members/" (a.target) } { (a.target) },
        "project" => a href={ "/moderation/" (a.target_id) } { (a.target) },
        _ => b { (a.target) },
    } };
    let verb = match a.action.as_str() {
        "approve" => "approved", "reject" => "asked for changes on", "takedown" => "took down", "report.handle" => "handled a report on", "report.reopen" => "reopened a report on",
        "user.trust" => "started trusting", "user.untrust" => "stopped trusting", "user.role" => "changed the role of", "user.suspend" => "suspended", "user.unsuspend" => "lifted the suspension of",
        "user.logout" => "signed out", "user.session" => "ended a session of", "user.keys" => "revoked every API key of", "user.key" => "revoked an API key of", "user.apps" => "disconnected the apps of",
        "user.totp" => "turned off two-step login for", "user.delete" => "deleted the account", "user.note" => "wrote a note on", "site.settings" => "changed the site settings", "site.mirror" => "had Fetch add", "site.names" => "had every file read again for its names", _ => "changed",
    };
    html! { p { b { (a.actor) } " " (verb) " " @if a.target_kind != "site" { (target()) } @if !a.note.is_empty() { span.muted { ": " (a.note) } } } }
}
fn log_list(list: &[Audit], empty: &str) -> Markup {
    html! { @if list.is_empty() { p.muted { (empty) } } @else { ol.audit { @for a in list { li { span.audit-dot.{ "a-" (a.action.split('.').next_back().unwrap_or("")) } aria-hidden="true" {} div { (said(a)) (when(a.created_at)) } } } } } }
}

// ---------------------------------------------------------------- overview

pub struct Home<'a> { pub o: &'a Overview, pub w: &'a Waiting, pub joins: &'a [Day], pub downloads: &'a [Day], pub newest: &'a [Person], pub log: &'a [Audit], pub trending: &'a [Project] }

#[inline(never)]
pub fn overview(h: Home) -> Markup {
    let (o, w) = (h.o, h.w);
    let pct = |a: i64, b: i64| if b == 0 { "None".to_string() } else { format!("{}%", a * 100 / b) };
    let asks: Vec<(&str, &str, i64, &str)> = [("/admin/review", "shield", w.queue, "waiting for review"), ("/admin/review#asked", "chat", w.asked, "authors waiting for an answer"), ("/admin/reports", "flag", w.reports, "open reports"), ("/admin/files", "file", w.flagged, "flagged files"), ("/admin/imports?status=failed", "rss", w.failed, "failed imports")].into_iter().filter(|a| a.2 > 0).collect();
    html! {
        (head("Overview", "Everything on Fetch, counted just now.", html! {}))
        @if asks.is_empty() { div.calm { (icon("check", 30)) p { b { "Nothing is waiting on staff." } " The queue and the reports are empty." } } }
        @else { ul.waits { @for (href, ic, n, what) in &asks { li { a href=(href) { (icon(ic, 30)) b { (thousands(*n)) } span { (what) } } } } } }
        div.tiles {
            (tile("/admin/members", "Members", &thousands(o.users), &format!("{} new this week", thousands(o.users_week))))
            (tile("/admin/projects?status=published", "Public projects", &thousands(o.public), &format!("{}, {} need changes", plural(o.drafts, "draft"), thousands(o.rejected))))
            (tile("/admin/projects?sort=downloads", "Downloads", &count(o.downloads), &format!("{} this week", thousands(o.downloads_week))))
            (tile("/admin/files", "Files", &thousands(o.files), &format!("{} stored", size(o.bytes))))
            (tile("/admin/members?role=staff", "Staff", &thousands(o.staff), &format!("{} organizations", thousands(o.orgs))))
            (tile("/admin/members?state=suspended", "Suspended", &thousands(o.banned), &format!("{} use two-step login", pct(o.two_step, o.users))))
        }
        div.admin-two {
            section.admin-card { h2 { "New members" } (bars(h.joins, "sign-ups", "Nobody signed up in the last 30 days.")) }
            section.admin-card { h2 { "Downloads" } (bars(h.downloads, "downloads", "No downloads in the last 30 days.")) }
        }
        div.admin-two {
            section.admin-card { div.head-row { h2 { "Newest members" } a href="/admin/members" { "All members" } } (people_list(h.newest)) }
            section.admin-card { div.head-row { h2 { "What staff did" } a href="/admin/log" { "Audit log" } } (log_list(h.log, "Nothing yet. Every approval, report and suspension shows up here.")) }
        }
        @if !h.trending.is_empty() { section.admin-card { div.head-row { h2 { "Picking up this week" } a href="/admin/projects?sort=trending" { "All projects" } } (project_table(h.trending, true)) } }
    }
}
fn people_list(list: &[Person]) -> Markup {
    html! { @if list.is_empty() { p.muted { "Nobody yet." } } @else { ul.people { @for p in list { li { (avatar(&p.username, p.avatar_key.as_deref(), Pic::S)) div { a.strong href={ "/admin/members/" (p.username) } { (p.username) } p.muted { "Joined " (when(p.created_at)) } } div.tags { (person_tags(&p.role, p.banned, p.banned_until, p.trusted, 0, p.org)) } } } } } }
}

// ---------------------------------------------------------------- review and reports

#[inline(never)]
pub fn review_queue(queue: &[Project], asked: &[Project]) -> Markup {
    html! {
        (head("Review queue", "New projects and new versions from people who aren't trusted yet. Oldest first.", html! {}))
        section { @if queue.is_empty() { div.calm { (icon("check", 30)) p { b { "Nothing is waiting." } " New work shows up here before it goes public." } } } @else {
            ul.rows.cards { @for p in queue { li.row { (art(p, false)) (project_icon(p, Pic::M, false)) div.row-main { h3 { a.cover href={ "/moderation/" (p.id) } { (p.title) } } p.by { (p.kind.one()) " by " (p.owner) } p.sum { (p.summary) } div.tags { (ai_tag(p)) @if p.public() { span.tag { "New version of a public project" } } } } div.row-end { p.muted { "Waiting " (ago(p.updated_at).trim_end_matches(" ago")) } } } } }
        } }
        @if !asked.is_empty() { section id="asked" { h2 { "Waiting for an answer" } p.muted { "The author wrote last and nobody has answered." } ul.minis { @for p in asked { li.mini { (project_icon(p, Pic::M, false)) div { a.cover href={ "/moderation/" (p.id) "#talk" } { (p.title) } p { "From " (p.owner) ", " (ago(p.updated_at)) } } } } } } }
    }
}

#[inline(never)]
pub fn reports(list: &[Report], open: bool, counts: (i64, i64)) -> Markup {
    html! {
        (head("Reports", "What people flagged on a project page.", html! {}))
        nav.admin-tabs aria-label="Which reports" { a href="/admin/reports" aria-current=[open.then_some("page")] { "Open" (badge(counts.0)) } a href="/admin/reports?state=handled" aria-current=[(!open).then_some("page")] { "Handled" } }
        @if list.is_empty() { div.calm { (icon("check", 30)) p { b { (if open { "No open reports." } else { "Nothing handled yet." }) } } } }
        @else { ul.report-list { @for r in list { li.report {
            div.report-top { span.tag.{ "why-" (r.reason) } { (why(&r.reason)) } a.strong href={ "/moderation/" (r.project_id) } { (r.title) } span.muted { "by " a href={ "/admin/members/" (r.owner) } { (r.owner) } } }
            @if !r.body.is_empty() { blockquote { (r.body) } }
            div.report-end {
                p.muted { "From " @if let Some(w) = &r.reporter { a href={ "/admin/members/" (w) } { (w) } } @else { "someone who left" } ", " (when(r.created_at)) @if r.resolved == 1 && !r.handled_by.is_empty() { ". Handled by " (r.handled_by) @if let Some(t) = r.handled_at { " " (ago(t)) } } }
                div.buttons {
                    a.btn.small href={ "/moderation/" (r.project_id) } { "Open the project" }
                    form method="post" action={ "/admin/reports/" (r.id) } data-gone="li" { input type="hidden" name="do" value=(if open { "handle" } else { "reopen" }); button.btn.small.primary[open] type="submit" { (if open { "Mark as handled" } else { "Reopen" }) } }
                }
            }
        } } } }
    }
}

// ---------------------------------------------------------------- members

pub struct Filter<'a> { pub q: &'a str, pub role: &'a str, pub state: &'a str, pub sort: &'a str, pub page: i64, pub pages: i64, pub total: i64 }
impl Filter<'_> {
    fn href(&self, base: &str, page: i64) -> String {
        let mut q: Vec<String> = [("q", self.q), ("role", self.role), ("state", self.state), ("sort", self.sort)].iter().filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}={}", enc(v))).collect();
        if page > 1 { q.push(format!("page={page}")) }
        if q.is_empty() { base.into() } else { format!("{base}?{}", q.join("&")) }
    }
}

#[inline(never)]
pub fn members(list: &[Person], f: &Filter) -> Markup {
    let title = match (f.role, f.state) { ("staff", _) => "Staff", (_, "suspended") => "Suspended", _ => "Members" };
    html! {
        (head(title, &format!("{} found.", plural(f.total, "account")), html! {}))
        form.admin-filter method="get" action="/admin/members" {
            div.searchbar { label.sr for="mq" { "Find someone" } (i("search")) input id="mq" name="q" type="search" value=(f.q) placeholder="Name" autocomplete="off"; }
            (select("mrole", "role", [("", "Every role"), ("user", "Members"), ("staff", "Staff"), ("moderator", "Moderators"), ("admin", "Admins"), ("org", "Organizations")], f.role))
            (select("mstate", "state", [("", "Any state"), ("active", "Active"), ("suspended", "Suspended"), ("trusted", "Trusted"), ("untrusted", "Not trusted yet"), ("twostep", "Two-step on"), ("email", "Email confirmed")], f.state))
            (select("msort", "sort", [("", "Newest first"), ("oldest", "Oldest first"), ("name", "By name"), ("downloads", "Most downloads"), ("projects", "Most projects"), ("seen", "Last login")], f.sort))
            button.btn type="submit" { "Show" }
        }
        @if list.is_empty() { (empty("Nobody fits", html! { p { "Try another name, or fewer filters." } a.btn href="/admin/members" { "Every member" } })) }
        @else { div.table-wrap { table.admin-table { thead { tr { th { "Account" } th { "Joined" } th.num { "Projects" } th.num { "Downloads" } th { "Last login" } } }
            tbody { @for p in list { tr {
                td { div.who { (avatar(&p.username, p.avatar_key.as_deref(), Pic::S)) div { a.strong href={ "/admin/members/" (p.username) } { (p.username) } div.tags { (person_tags(&p.role, p.banned, p.banned_until, p.trusted, p.totp_on, p.org)) } } } }
                td { (when(p.created_at)) } td.num { (thousands(p.projects)) } td.num { (count(p.downloads)) }
                td { @if let Some(s) = p.seen { (when(s)) } @else { span.muted { "Not yet" } } }
            } } }
        } } }
        (pager(f.page, f.pages, |n| f.href("/admin/members", n)))
    }
}

pub struct Account<'a> {
    pub p: &'a Profile, pub n: &'a Numbers, pub projects: &'a [Project], pub releases: &'a [Release], pub days: &'a [Day], pub against: &'a [Report], pub filed: &'a [Report],
    pub log: &'a [Audit], pub notes: &'a [StaffNote], pub sessions: &'a [Session], pub keys: &'a [Key], pub logins: &'a [Login], pub apps: &'a [App], pub orgs: &'a [InOrg], pub imports: &'a [ImportRow],
    pub me: &'a User,
}

#[inline(never)]
pub fn account(a: Account) -> Markup {
    let (p, n) = (a.p, a.n);
    let admin = a.me.role == "admin";
    let at = format!("/admin/members/{}", p.id);
    let other = p.id != a.me.id && p.role != "admin";
    html! {
        p { a.back href="/admin/members" { (icon("left", 10)) "Members" } }
        header.person-head {
            (avatar(&p.username, p.avatar_key.as_deref(), Pic::L))
            div { h1 { (p.username) } div.tags { (person_tags(&p.role, p.banned, p.banned_until, p.trusted, p.totp_on, p.org)) } p.muted { "Joined " (date(p.created_at)) @if let Some(l) = n.last_login { ". Last login " (ago(l)) } "." } }
            div.buttons { a.btn href={ "/user/" (p.username) } { (i("user")) "Public profile" } }
        }
        @if p.banned == 1 { (notice("bad", html! { p { b { "Suspended" } @if let Some(t) = p.banned_at { " " (ago(t)) } @if let Some(u) = p.banned_until { ", until " (date(u)) } @else { ", until someone lifts it" } "." @if !p.banned_note.is_empty() { " Reason: " (p.banned_note) } } })) }
        @if !p.bio.is_empty() { p.person-bio { (p.bio) } }
        div.tiles.tiles-small {
            (tile("#projects", "Projects", &thousands(n.projects), &format!("{} public", thousands(n.public))))
            (tile("#projects", "Downloads", &count(n.downloads), &format!("{} versions", thousands(n.versions))))
            (tile("#projects", "Followers", &thousands(n.follows), &format!("Follows {}", thousands(n.following))))
            (tile("#reports", "Reports against", &thousands(n.reported), &format!("Sent {}", thousands(n.reports))))
        }
        div.person {
            div.person-main {
                section.admin-card { h2 { "Downloads" } (bars(a.days, "downloads", "None of their projects were downloaded in the last 30 days.")) }
                section.admin-card id="projects" { div.head-row { h2 { "Projects" } @if n.projects > 8 { a href={ "/admin/projects?q=" (enc(&p.username)) } { "All " (thousands(n.projects)) } } } @if a.projects.is_empty() { p.muted { "No projects." } } @else { (project_table(&a.projects[..a.projects.len().min(8)], false)) } }
                @if !a.releases.is_empty() { section.admin-card { h2 { "Latest versions" } ul.plain { @for r in a.releases { li { div { a.strong href={ "/moderation/" (r.project_id) } { (r.title) " " (r.number) } p.muted { (ago(r.created_at)) } } (status_tag(&r.status)) } } } } }
                section.admin-card id="reports" { h2 { "Reports" }
                    h3 { "Against their projects" } (small_reports(a.against, "Nobody reported their work."))
                    h3 { "Sent by them" } (small_reports(a.filed, "They haven't reported anything."))
                }
                @if !a.imports.is_empty() { section.admin-card { h2 { "Imports from GitHub" } ul.plain { @for j in a.imports { li { div { b { (j.repo) } p.muted { (ago(j.updated_at)) @if !j.note.is_empty() { ": " (j.note) } } } span.tag.{ "job-" (j.status) } { (j.status) } } } } } }
                section.admin-card { h2 { "History" } (log_list(a.log, "No staff action on this account yet.")) }
                section.admin-card id="notes" { h2 { "Staff notes" } p.muted { "Only staff see these." }
                    @if !a.notes.is_empty() { ol.notes { @for x in a.notes { li { p { (x.body) } p.muted { (x.author) ", " (when(x.created_at)) } form method="post" action={ "/admin/notes/" (x.id) "/delete" } data-gone="li" data-confirm="Delete this note?" { button.btn.ghost.small type="submit" aria-label="Delete the note" { (i("close")) } } } } } }
                    form.stack method="post" action={ (at) "/notes" } { label.sr for="note" { "New note" } textarea id="note" name="body" rows="3" maxlength="2000" required placeholder="What should the next person know?" {} button.btn type="submit" { "Add the note" } }
                }
            }
            aside.person-side {
                @if admin && other { section.admin-card.actions { h2 { "Actions" }
                    form.inline method="post" action=(at) { input type="hidden" name="do" value="role"; label.sr for="role" { "Role" } (select("role", "role", ROLES, &p.role)) button.btn type="submit" { "Set role" } }
                    form method="post" action=(at) { input type="hidden" name="do" value=(if p.trusted == 1 { "untrust" } else { "trust" }); button.btn.wide type="submit" { (i("check")) (if p.trusted == 1 { "Stop trusting" } else { "Trust: skip review" }) } }
                    form method="post" action=(at) data-confirm="Sign them out of every browser?" { input type="hidden" name="do" value="logout"; button.btn.wide type="submit" { (i("right")) "Sign out everywhere" } }
                    @if !a.keys.is_empty() { form method="post" action=(at) data-confirm="Revoke every API key? Programs using them stop working." { input type="hidden" name="do" value="keys"; button.btn.wide type="submit" { (i("key")) "Revoke all API keys" } } }
                    @if p.totp_on == 1 { form method="post" action=(at) data-confirm="Turn off two-step login? Only do this when you know it's really them." { input type="hidden" name="do" value="totp"; button.btn.wide type="submit" { (i("shield")) "Turn off two-step login" } } }
                    @if p.banned == 1 { form method="post" action=(at) { input type="hidden" name="do" value="unsuspend"; button.btn.wide.primary type="submit" { "Lift the suspension" } } }
                    @else { details.suspend { summary.btn.wide.bad { (i("not")) "Suspend" } form.stack method="post" action=(at) data-confirm="Suspend this account? They're signed out at once." {
                        input type="hidden" name="do" value="suspend";
                        (field("For how long", "for", "", select("for", "for", [("1", "1 day"), ("7", "7 days"), ("30", "30 days"), ("", "Until someone lifts it")], "7")))
                        (field("Reason", "why", "They see this when they try to log in.", html! { textarea id="why" name="why" rows="2" maxlength="300" required {} }))
                        (check("down", "1", false, html! { span { "Also take their public projects down" } }))
                        button.btn.bad type="submit" { "Suspend" }
                    } } }
                    details.suspend { summary.btn.wide.bad { (i("close")) "Delete the account" } form.stack method="post" action=(at) data-confirm="Delete this account and all its projects? This can't be undone." {
                        input type="hidden" name="do" value="delete";
                        (field("Type their name", "confirm", "Their projects, files and lists go with it.", html! { input id="confirm" name="confirm" autocomplete="off" required; }))
                        button.btn.bad type="submit" { "Delete for good" }
                    } }
                } }
                section.admin-card { h2 { "Account" } dl.facts-list {
                    @if admin { div { dt { "Email" } dd { @if p.email.is_empty() { span.muted { "None" } } @else { (p.email) } } } }
                    div { dt { "Logs in with" } dd { "Password" @for l in a.logins { ", " (match l.provider.as_str() { "github" => "GitHub", _ => "Discord" }) " (" (l.name) ")" } } }
                    @if let Some(m) = &p.modrinth_user { div { dt { "Modrinth" } dd { (m) } } }
                    @if !a.orgs.is_empty() { div { dt { "Organizations" } dd { @for (k, o) in a.orgs.iter().enumerate() { @if k > 0 { ", " } a href={ "/admin/members/" (o.username) } { (o.username) } @if o.role == "owner" { " (owner)" } } } } }
                    div { dt { "Lists" } dd { (thousands(n.lists)) } }
                    div { dt { "Account id" } dd { code { (p.id) } } }
                } }
                @if admin { section.admin-card { h2 { "Signed in" } @if a.sessions.is_empty() { p.muted { "Nowhere right now." } } @else { ul.plain.tight { @for s in a.sessions { li { div { b { (s.agent) } p.muted { "Since " (ago(s.created_at)) } } @if other { form method="post" action={ (at) "/sessions/" (s.id) } data-gone="li" { button.btn.small type="submit" { "End" } } } } } } } }
                section.admin-card { h2 { "API keys" } @if a.keys.is_empty() { p.muted { "No keys." } } @else { ul.plain.tight { @for k in a.keys { li { div { b { (k.name) } p.muted { code { (k.hint) } " · " (k.scopes) " · " @if let Some(u) = k.last_used_at { "used " (ago(u)) } @else { "never used" } } } @if other { form method="post" action={ (at) "/keys/" (k.id) } data-gone="li" data-confirm="Revoke this key?" { button.btn.small type="submit" { "Revoke" } } } } } } } }
                @if !a.apps.is_empty() { section.admin-card { h2 { "Connected apps" } ul.plain.tight { @for x in a.apps { li { div { b { (x.name) } p.muted { "Since " (ago(x.created_at)) } } } } } @if other { form method="post" action=(at) data-confirm="Disconnect every app from this account?" { input type="hidden" name="do" value="apps"; button.btn.small type="submit" { "Disconnect all" } } } } } }
            }
        }
    }
}
fn small_reports(list: &[Report], empty: &str) -> Markup {
    html! { @if list.is_empty() { p.muted { (empty) } } @else { ul.plain.tight { @for r in list { li { div { a.strong href={ "/moderation/" (r.project_id) } { (r.title) } p.muted { (why(&r.reason)) ", " (ago(r.created_at)) @if !r.body.is_empty() { ": " (cut(&r.body, 120)) } } } @if r.resolved == 1 { span.tag { "Handled" } } @else { span.tag.tag-review { "Open" } } } } } } }
}

// ---------------------------------------------------------------- projects, files, imports

fn project_table(list: &[Project], owner: bool) -> Markup {
    html! { div.table-wrap { table.admin-table { thead { tr { th { "Project" } th { "State" } th.num { "Downloads" } th { "Updated" } } }
        tbody { @for p in list { tr {
            td { div.who { (project_icon(p, Pic::S, false)) div { a.strong href={ "/moderation/" (p.id) } { (p.title) } p.muted { (p.kind.one()) @if owner { " by " a href={ "/admin/members/" (p.owner) } { (p.owner) } } } } } }
            td { (status_tag(&p.status)) } td.num { (count(p.downloads)) } td { (when(p.updated_at)) }
        } } }
    } } }
}

#[inline(never)]
pub fn projects(list: &[Project], f: &Filter, kinds: &[(&str, &str)]) -> Markup {
    html! {
        (head("Projects", &format!("{} found.", plural(f.total, "project")), html! {}))
        form.admin-filter method="get" action="/admin/projects" {
            div.searchbar { label.sr for="pq" { "Find a project" } (i("search")) input id="pq" name="q" type="search" value=(f.q) placeholder="Name or author" autocomplete="off"; }
            (select("pstate", "state", [("", "Any state"), ("published", "Public"), ("review", "In review"), ("draft", "Draft"), ("rejected", "Needs changes"), ("noai", "AI use not stated")], f.state))
            (select("pkind", "role", std::iter::once(("", "Every kind")).chain(kinds.iter().copied()), f.role))
            (select("psort", "sort", [("", "Recently changed"), ("new", "Newest"), ("downloads", "Most downloads"), ("trending", "Picking up"), ("follows", "Most followed"), ("name", "By name")], f.sort))
            button.btn type="submit" { "Show" }
        }
        @if list.is_empty() { (empty("No project fits", html! { p { "Try another name, or fewer filters." } a.btn href="/admin/projects" { "Every project" } })) } @else { (project_table(list, true)) }
        (pager(f.page, f.pages, |n| f.href("/admin/projects", n)))
    }
}

#[inline(never)]
pub fn files(list: &[Flagged], all: (i64, i64)) -> Markup {
    html! {
        (head("Flagged files", &format!("The scan stopped these. {} files, {} in all.", thousands(all.0), size(all.1)), html! {}))
        @if list.is_empty() { div.calm { (icon("check", 30)) p { b { "No flagged files." } " A file the scan doesn't like waits here for a person." } } }
        @else { ul.report-list { @for f in list {
            @let found: Vec<String> = serde_json::from_str::<Vec<crate::scan::Finding>>(&f.scan_report).unwrap_or_default().into_iter().map(|x| match x.r#where { Some(w) => format!("{} ({w})", x.text), None => x.text }).take(4).collect();
            li.report { div.report-top { span.tag.{ (if f.scan == "blocked" { "tag-rejected" } else { "tag-review" }) } { (if f.scan == "blocked" { "Blocked" } else { "Needs a look" }) } a.strong href={ "/moderation/" (f.project_id) } { (f.title) " " (f.number) } span.muted { "by " a href={ "/admin/members/" (f.owner) } { (f.owner) } } }
                p { code { (f.name) } " · " (size(f.size)) " · " (ago(f.created_at)) }
                @if !found.is_empty() { ul.found { @for x in &found { li { (x) } } } }
            }
        } } }
    }
}

#[inline(never)]
pub fn imports(list: &[ImportRow], status: &str) -> Markup {
    html! {
        (head("Imports", "Projects people bring over from GitHub. They run every five minutes.", html! {}))
        nav.admin-tabs aria-label="Which imports" { @for (v, l) in [("", "All"), ("waiting", "Waiting"), ("failed", "Failed"), ("done", "Done")] { a href=(if v.is_empty() { "/admin/imports".to_string() } else { format!("/admin/imports?status={v}") }) aria-current=[(v == status).then_some("page")] { (l) } } }
        @if list.is_empty() { p.muted { "Nothing here." } }
        @else { div.table-wrap { table.admin-table { thead { tr { th { "Repository" } th { "Who" } th { "State" } th { "Last change" } } }
            tbody { @for j in list { tr { td { b { (j.repo) } @if !j.note.is_empty() { p.muted { (j.note) } } } td { a href={ "/admin/members/" (j.owner) } { (j.owner) } } td { span.tag.{ "job-" (j.status) } { (j.status) @if j.tries > 1 { ", " (j.tries) " tries" } } } td { (when(j.updated_at)) } } } }
        } } }
    }
}

#[inline(never)]
pub fn mirrors(list: &[Mirror], admin: bool) -> Markup {
    let word = |m: &Mirror| match (m.status.as_str(), m.project_status.as_deref()) { ("waiting" | "running", _) if m.project_id.is_none() || m.tries > 0 => ("Waiting", "job-waiting"), ("refused", _) => ("Not added", "job-failed"), ("failed", _) => ("Failed", "job-failed"), ("claimed", _) => ("Claimed", "job-done"), (_, Some("published")) => ("Public", "job-done"), (_, Some("review")) => ("In review", "job-running"), (_, Some(_)) => ("Taken down", "job-failed"), _ => ("Deleted", "job-failed") };
    html! {
        (head("Added by Fetch", "Open plugins that others need, with their new versions. Each stays here until its author claims it.", html! {}))
        @if admin { div.admin-cards {
            section.admin-card { h2 { "Add one" } p { "A plugin on Modrinth, or a repository on GitHub with releases. Its license has to let us share the file." }
                form.stack method="post" action="/admin/mirrors" { (field("Link", "link", "", html! { input id="link" name="link" required maxlength="300" placeholder="https://modrinth.com/plugin/..." autocapitalize="none" spellcheck="false"; })) button.btn.primary type="submit" { "Add" } } }
            section.admin-card { h2 { "The popular ones" } p { "Vault, PlaceholderAPI, LuckPerms and " (crate::mirrors::POPULAR.len() - 3) " more that other plugins ask for. The ones that are in the list already are skipped." }
                form method="post" action="/admin/mirrors" { button.btn name="do" value="popular" type="submit" { "Add them" } } }
        } }
        @if list.is_empty() { p.muted { "Nothing here." } }
        @else { div.table-wrap { table.admin-table { thead { tr { th { "Project" } th { "From" } th { "State" } th { "Last look" } } }
            tbody { @for m in list { @let (label, tag) = word(m); tr {
                td { @if let (Some(t), Some(id)) = (&m.title, &m.project_id) { a.strong href={ "/moderation/" (id) } { (t) } } @else { b { (m.r#ref) } } @if !m.note.is_empty() { p.muted { (m.note) } } }
                td { a href=(if m.source == "github" { format!("https://github.com/{}", m.r#ref) } else { format!("https://modrinth.com/plugin/{}", m.r#ref) }) rel="noopener" { (if m.source == "github" { "GitHub" } else { "Modrinth" }) } }
                td { span.tag.{ (tag) } { (label) } @if admin && matches!(m.status.as_str(), "refused" | "failed") { form method="post" action={ "/admin/mirrors/" (m.id) } { button.btn.small type="submit" { "Try again" } } } }
                td { @if m.checked_at > 0 { (when(m.checked_at)) } @else { "Not yet" } }
            } } }
        } } }
    }
}

#[inline(never)]
pub fn log(list: &[Audit], page: i64, pages: i64, what: &str) -> Markup {
    html! {
        (head("Audit log", "Everything staff did, newest first. It can't be edited.", html! {}))
        nav.admin-tabs aria-label="Which actions" { @for (v, l) in [("", "Everything"), ("review", "Reviews"), ("report", "Reports"), ("user", "Accounts"), ("site", "Site")] { a href=(if v.is_empty() { "/admin/log".to_string() } else { format!("/admin/log?what={v}") }) aria-current=[(v == what).then_some("page")] { (l) } } }
        section.admin-card { (log_list(list, "Nothing here yet.")) }
        (pager(page, pages, |n| if what.is_empty() { format!("/admin/log?page={n}") } else { format!("/admin/log?what={what}&page={n}") }))
    }
}

// ---------------------------------------------------------------- site

pub struct Site<'a> { pub signups: bool, pub banner: &'a str, pub banner_tone: &'a str, pub setup: &'a [(&'a str, bool, &'a str)], pub staff: &'a [Person], pub tables: &'a [(&'a str, i64)], pub names: &'a NamesRead }

#[inline(never)]
pub fn site(s: Site) -> Markup {
    html! {
        (head("Settings", "Changes here reach every page within a few minutes.", html! {}))
        div.admin-two {
            section.admin-card { h2 { "Site" } form.stack method="post" action="/admin/site" {
                fieldset.field { legend { "New accounts" } (radio("signups", "open", s.signups, html! { span { strong { "Open" } "Anyone can sign up." } })) (radio("signups", "closed", !s.signups, html! { span { strong { "Paused" } "Nobody new can sign up. Everyone else logs in as usual." } })) }
                (field("Notice on every page", "banner", "Leave it empty for none. Plain text, up to 200 characters.", html! { input id="banner" name="banner" value=(s.banner) maxlength="200" autocomplete="off"; }))
                fieldset.field { legend { "How it looks" } div.buttons { @for (v, l) in [("info", "Information"), ("warn", "Warning")] { (radio("tone", v, s.banner_tone == v || (v == "info" && s.banner_tone != "warn"), html! { span { (l) } })) } } }
                button.btn.primary type="submit" { "Save" }
            } }
            section.admin-card { h2 { "Set up" } ul.plain.tight { @for (name, on, what) in s.setup { li { div { b { (name) } p.muted { (what) } } @if *on { span.tag.tag-published { "On" } } @else { span.tag { "Off" } } } } } }
        }
        div.admin-two {
            section.admin-card { div.head-row { h2 { "Staff" } a href="/admin/members?role=staff" { "In the member list" } } (people_list(s.staff)) }
            section.admin-card id="names" { h2 { "Dependencies" }
                p { "A dependency points to a project by the name in that project's file. Files from before Fetch kept those names have to be read once. It's safe to do it again." }
                p.muted { (thousands(s.names.read)) " of " (plural(s.names.files, "file")) " read." @if s.names.busy == 1 { " The rest follow within a few minutes." } }
                form method="post" action="/admin/names" { button.btn type="submit" { "Read all files again" } } }
            section.admin-card { h2 { "Database" } dl.facts-list { @for (t, n) in s.tables { div { dt { (t) } dd { (thousands(*n)) } } } } }
        }
    }
}
