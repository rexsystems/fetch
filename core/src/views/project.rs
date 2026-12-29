//! One project, as visitors see it.
use super::icons::{i, icon};
use super::ui::*;
use crate::catalog::*;
use crate::depends::needed;
use crate::model::*;
use crate::scan::Part;
use crate::util::*;
use maud::{Markup, PreEscaped, html};
use serde_json::json;

#[derive(Clone, Copy, PartialEq)] pub enum Tab { About, Versions, Changes, Gallery, One, Contents }
pub struct Page<'a> {
    pub p: &'a Project, pub versions: &'a [Version], pub shots: &'a [Shot], pub tags: &'a Tags, pub known: &'a [String], pub user: Option<&'a User>, pub following: bool, pub tab: Tab, pub version: Option<&'a Version>,
    pub lists: &'a [Collection], pub more: &'a [Project], pub alike: &'a [Project], pub members: &'a [Member], pub needs: &'a [Need], pub notes: &'a [(String, String)],
    /// What the newest version of a modpack is made of, on its own tab.
    pub parts: &'a [Part],
}

#[inline(never)]
fn version_list(d: &Page) -> Markup {
    let p = d.p;
    let loaders: Vec<String> = p.kind.loaders().iter().filter(|l| d.versions.iter().any(|v| v.loaders().iter().any(|x| x == *l))).map(|s| s.to_string()).collect();
    let games: Vec<&String> = d.known.iter().filter(|g| d.versions.iter().any(|v| v.games().contains(g))).collect();
    html! {
        @if d.versions.len() > 3 { div.vfilter data-vfilter {
            @if games.len() > 1 { (select("vg", "", std::iter::once(("", "Any Minecraft version")).chain(games.iter().map(|g| (g.as_str(), g.as_str()))), "")) }
            @if loaders.len() > 1 { (select("vl", "", std::iter::once(("", "Any loader")).chain(loaders.iter().map(|l| (l.as_str(), loader(l)))), "")) }
            (select("vc", "", std::iter::once(("", "Every channel")).chain(CHANNELS.iter().copied()), ""))
        } }
        ul.versions { @for v in d.versions { li data-g=(v.games().join(" ")) data-l=(v.loaders().join(" ")) data-c=(v.channel) {
            (channel_mark(v))
            div { a.strong href={ (p.url()) "/version/" (v.id) } { (v.number) } @if !v.public() { " " (status_tag(&v.status)) } p { (works_text(&v.loaders(), &v.games(), d.known, 9)) } }
            p.muted { (ago(v.when())) br; (plural(v.downloads, "download")) }
            @if v.file_id.is_some() { a.btn.square href=(v.dl()) download data-dl aria-label={ "Download " (v.number) } data-tip="Download" { (i("down")) } }
        } } }
        p.muted data-vnone hidden { "No version fits that. Take off a filter." }
    }
}

/// The version whose contents a modpack shows: the newest stable one with a file.
pub fn holder(versions: &[Version]) -> Option<&Version> { let v = || versions.iter().filter(|v| v.file_id.is_some() && !v.blocked()); v().find(|v| v.public() && v.channel == "release").or(v().find(|v| v.public())).or(v().next()) }

#[inline(never)]
fn contents(d: &Page) -> Markup {
    html! {
        @if let Some(v) = holder(d.versions) { p.parts-from { "What's in version " a href={ (d.p.url()) "/version/" (v.id) } { (v.number) } ", read from its file. Your launcher downloads it all for you." } }
        @if d.parts.len() > 12 { div.searchbar.narrow-search { label.sr for="part" { "Find something in this pack" } (i("search")) input id="part" type="search" placeholder="Find something in this pack" autocomplete="off" data-find; } }
        @for (kind, title) in [("mod", "Mods"), ("resourcepack", "Resource packs"), ("shader", "Shaders"), ("datapack", "Datapacks")] {
            @let list: Vec<&Part> = d.parts.iter().filter(|x| x.kind == kind).collect();
            @if !list.is_empty() { section { h2 { (title) " " span.muted { (list.len()) } } ul.parts.picks { @for x in list { li {
                (i(kind)) div { @if x.url.starts_with('/') { a.cover href=(x.url) data-project { (x.name) } } @else if !x.url.is_empty() { a.cover href=(x.url) rel="nofollow noopener" { (x.name) } } @else { strong { (x.name) } }
                    p { (x.file) } @if x.optional || x.bundled { div.tags { @if x.optional { span.tag { "Optional" } } @if x.bundled { span.tag { "Inside the pack" } } } } }
            } } } } }
        }
    }
}

#[inline(never)]
pub fn page(d: Page) -> Markup {
    let p = d.p;
    let url = p.url();
    let owner = p.mine == 1;
    let public: Vec<&Version> = d.versions.iter().filter(|v| v.public() && v.file_id.is_some()).collect();
    let latest = public.iter().find(|v| v.channel == "release").or(public.first()).copied();
    let shown = d.version.or(latest);
    let depends = shown.map(needed).unwrap_or_default();
    let login = format!("/login?next={}", enc(&url));
    let slot = |to: String, on: bool, ic: &str, label: &str, n: usize| html! { a href=(to) aria-current=[on.then_some("page")] data-tab { (i(ic)) span { (label) } @if n > 0 { b { (n) } } } };
    // Many descriptions open by repeating the summary, which is already at the top of the page.
    let body = p.body_html.as_deref().unwrap_or("").trim();
    let body = body.strip_prefix(&format!("<p>{}</p>", html! { (p.summary) }.into_string())).unwrap_or(body).trim();
    let note = |v: &Version| d.notes.iter().find(|n| n.0 == v.id).map(|n| n.1.as_str()).unwrap_or("");
    let need = |name: &str| d.needs.iter().find(|n| n.title.eq_ignore_ascii_case(name) || n.slug == slugify(name) || n.slug == name.to_lowercase());
    html! {
        div.project-band { (art(p, true))
            div.wrap.project-head {
                (project_icon(p, Pic::Xl, true))
                div.project-name {
                    h1 { (p.title) }
                    p.by { "by " @if p.mirror.is_empty() { a href={ "/user/" (p.owner) } { (p.owner) } } @else { (p.made_by) ", added by " a href={ "/user/" (p.owner) } { (p.owner) } } @for m in d.members.iter().filter(|m| m.accepted == 1) { ", " a href={ "/user/" (m.username) } { (m.username) } } }
                    p.lead-sum { (p.summary) }
                    div.tags { @if !p.public() { (status_tag(&p.status)) } (ai_tag(p)) (side_tag(p)) @for c in &d.tags.category { a.tag href={ (p.kind.path()) "?c=" (c) } { (category_tag(p.kind, c)) } } }
                }
                div.project-actions {
                    @if let Some(v) = latest { button.btn.ball-btn.big type="button" data-dialog="get" { (icon("down", 30)) span { "Download" small { (v.number) } } } } @else { span { "Nothing to download yet" } }
                    div.buttons {
                        @if p.public() {
                            @if d.user.is_some() {
                                form method="post" action={ (url) "/follow" } data-follow { input type="hidden" name="on" value=(if d.following { "0" } else { "1" }); button.btn type="submit" aria-pressed=(if d.following { "true" } else { "false" }) { (i("heart")) span { (if d.following { "Following" } else { "Follow" }) } } }
                                button.btn.square type="button" data-dialog="save" aria-label="Save to a list" data-tip="Save to a list" { (i("save")) }
                            } @else { a.btn href=(login) data-hard { (i("heart")) "Follow" } a.btn.square href=(login) data-hard aria-label="Save to a list" data-tip="Save to a list" { (i("save")) } }
                        }
                        @if p.mine == 1 { a.btn href={ "/manage/" (p.id) } { "Edit" } }
                    }
                    (stats(p))
                }
            }
        }
        nav.wrap.tabs aria-label="Project" { div.hotbar {
            (slot(url.clone(), d.tab == Tab::About, "book", "About", 0)) @if let Some(v) = holder(d.versions).filter(|v| v.holds > 0) { (slot(format!("{url}/contents"), d.tab == Tab::Contents, "mod", "Contents", v.holds as usize)) } (slot(format!("{url}/versions"), matches!(d.tab, Tab::Versions | Tab::One), "file", "Versions", d.versions.len()))
            (slot(format!("{url}/changes"), d.tab == Tab::Changes, "clock", "Changes", 0)) @if !d.shots.is_empty() { (slot(format!("{url}/gallery"), d.tab == Tab::Gallery, "image", "Gallery", d.shots.len())) }
        } }
        div.wrap.project-body {
            div.paper { @match d.tab {
                Tab::About => { @if body.is_empty() { p.muted { "There's no description yet." } } @else { article.prose { (PreEscaped(body)) } } }
                Tab::Versions => { @if d.versions.is_empty() { p.muted { "There are no versions yet." } } @else { (version_list(&d)) } }
                Tab::Changes => { @if d.versions.is_empty() { p.muted { "There are no versions yet." } } @else { ol.changes { @for v in d.versions.iter().take(30) { li { (channel_mark(v)) div { h2 { a href={ (url) "/version/" (v.id) } { (v.number) } } p.muted { (ago(v.when())) } @if note(v).is_empty() { p.muted { "The author didn't write what changed." } } @else { div.prose { (PreEscaped(note(v))) } } } } } } } }
                Tab::Contents => { (contents(&d)) }
                Tab::Gallery => { div.gallery data-gallery { @for (n, g) in d.shots.iter().enumerate() { figure { a href=(media(&g.r2_key)) data-shot=(n) { img src=(media(&g.r2_key)) alt=(if g.title.is_empty() { format!("Screenshot {} of {}", n + 1, p.title) } else { g.title.clone() }) width="640" height="360" loading="lazy" decoding="async"; } @if !g.title.is_empty() { figcaption { (g.title) } } } } } }
                Tab::One => { @if let Some(v) = d.version { article {
                    h2 { (v.number) } p.muted { (channel(&v.channel)) ", " (ago(v.when())) ", " (plural(v.downloads, "download")) }
                    @if v.file_id.is_some() { div.filebox { (icon("file", 40)) div { strong { (v.file_name.as_deref().unwrap_or("")) } p.hash { (size(v.file_size.unwrap_or(0))) ". SHA-512 " code { (v.sha512.as_deref().unwrap_or("")) } } } a.btn.primary href=(v.dl()) download data-dl { (i("down")) "Download" } } }
                    h3 { "What changed" } @if note(v).is_empty() { p.muted { "The author didn't write what changed." } } @else { div.prose { (PreEscaped(note(v))) } }
                    h3 { "Works with" } p { (works_text(&v.loaders(), &v.games(), d.known, 20)) }
                } } }
            } }
            aside.facts {
                @if !p.mirror.is_empty() { section id="unclaimed" { h2 { "Is this yours?" } p { "Fetch added this page, not " (p.made_by) ". The files come from " a href=(p.mirror) rel="nofollow noopener" { (if p.mirror.contains("//github.com/") { "GitHub" } else { "Modrinth" }) } ", unchanged. If you make it, take it over." } a.btn.small href={ "/claim/" (p.id) } data-hard { "Claim it" } } }
                section { h2 { "Works with" }
                    @if let Some(s) = SIDES.iter().find(|s| s.0 == p.side) { p.side-note { (i(side_icon(s.0))) span { strong { (s.1) } (s.2) } } }
                    @if !d.tags.loader.is_empty() { p.tags { @for l in &d.tags.loader { a.tag.tag-line href={ (p.kind.path()) "?l=" (l) } { (loader(l)) } } } }
                    p.tags { @if d.tags.game.is_empty() { span.muted { "No public version yet" } } @for g in compact(&d.tags.game, d.known) { span.tag.tag-line { (g) } } }
                }
                @if !depends.is_empty() { section { h2 { "Needs" } ul.needs { @for x in &depends { li { @if let Some(to) = x.page() { a href=(to) data-project { (x.name) } } @else if let Some(e) = &x.external { a href=(e.url) rel="ugc nofollow noopener" { (x.name) } } @else if let Some(n) = need(&x.name).filter(|_| !x.manual) { a href={ "/" (n.kind.id()) "/" (n.slug) } data-project { (x.name) } } @else { (x.name) } span { (if x.required { "Required" } else { "Optional" }) } } } } } }
                @if p.links().all().iter().any(|l| !l.3.is_empty()) { section { h2 { "Links" } ul.links { @for (_, ic, label, to) in p.links().all() { @if !to.is_empty() { li { a rel="ugc nofollow noopener" href=(to) { (i(ic)) (label) } } } } } } }
                section { h2 { "Where AI helped" } p { @if p.ai_stated == 0 { (if p.mirror.is_empty() { "The author hasn't said yet." } else { "We don't know. The author isn't here yet." }) } @else if p.ai == "none" { "The author says no AI was used." } @else { (ai(&p.ai)) ". " (p.ai_note) } } }
                section { h2 { "Details" } dl {
                    div { dt { "License" } dd { (license(&p.license)) } } @if let Some(t) = p.published_at { div { dt { "Published" } dd { (ago(t)) } } } div { dt { "Updated" } dd { (ago(p.updated_at)) } } div { dt { "Project ID" } dd { button.idcopy type="button" data-copy=(p.id) { code { (p.id) } span.sr aria-live="polite" { "Copy" } } } }
                } }
                @if p.public() { a.btn.ghost.small href={ (url) "/feed.xml" } data-hard { (i("rss")) "Feed of new versions" } }
                @if !owner && p.public() { @if d.user.is_some() { button.btn.ghost.small type="button" data-dialog="report" { (i("flag")) "Report this project" } } @else { a.btn.ghost.small href=(login) data-hard { (i("flag")) "Report this project" } } }
            }
        }
        @if d.tab == Tab::About {
            @if !d.alike.is_empty() { section.wrap.band { h2 { "Does something similar" } (rows(d.alike, &TagMap::new(), d.known, true, false, false, "")) } }
            @if !d.more.is_empty() { section.wrap.band { h2 { "More from " (p.owner) } (rows(d.more, &TagMap::new(), d.known, true, false, false, &p.owner_id)) } }
        }
        @if let Some(v) = latest { (get_dialog(&d, &public, v)) }
        @if d.user.is_some() && p.public() {
            (dialog("save", "Save to a list", html! { form.stack method="post" action={ "/save/" (p.id) } {
                @if !d.lists.is_empty() { fieldset.field { legend { "Your lists" } @for c in d.lists { (check("list", &c.id, c.holds == 1, html! { span { (c.name) } })) } } }
                (field(if d.lists.is_empty() { "Name your first list" } else { "Or start a new one" }, "new-list", "", html! { input id="new-list" name="name" maxlength="60" placeholder="For my survival server"; }))
                button.btn.primary type="submit" { "Save" }
            } }))
            @if !owner { (dialog("report", "Report this project", html! { form.stack method="post" action={ (url) "/report" } {
                (field("What's wrong?", "reason", "", select("reason", "reason", REPORTS.iter().copied(), "malware")))
                (field("Details", "rbody", "", html! { textarea id="rbody" name="body" rows="4" required minlength="10" maxlength="1000" {} }))
                button.btn.primary type="submit" { "Send report" }
            } })) }
        }
        @if d.tab == Tab::Gallery { dialog.shot id="shot" aria-label="Screenshot" { form method="dialog" { button.btn.square type="submit" aria-label="Close" { (i("close")) } } button.btn.square.prev type="button" data-step="-1" aria-label="Previous" { (i("left")) } img src=(media(&d.shots[0].r2_key)) alt="" width="1280" height="720"; button.btn.square.next type="button" data-step="1" aria-label="Next" { (i("right")) } } }
    }
}

#[inline(never)]
fn get_dialog(d: &Page, public: &[&Version], latest: &Version) -> Markup {
    let p = d.p;
    let data: Vec<_> = public.iter().map(|v| json!({ "n": v.number, "c": v.channel, "l": v.loaders(), "g": v.games(), "u": v.dl(), "s": size(v.file_size.unwrap_or(0)) })).collect();
    let games: Vec<&str> = d.known.iter().filter(|g| public.iter().any(|v| v.games().contains(g))).map(|g| g.as_str()).collect();
    let need: Vec<String> = latest.depends().into_iter().filter(|x| x.required).map(|x| x.name).collect();
    dialog("get", &format!("Download {}", p.title), html! { form.stack data-get=(serde_json::to_string(&data).unwrap_or_default()) {
        @if !games.is_empty() { (field("Your Minecraft version", "get-g", "", select("get-g", "g", std::iter::once(("", "Any version")).chain(games.iter().map(|g| (*g, *g))), ""))) }
        @if d.tags.loader.len() > 1 { (field(if p.kind == Kind::Plugin { "Your server runs" } else { "Your loader" }, "get-l", "", select("get-l", "l", std::iter::once(("", "Anything")).chain(d.tags.loader.iter().map(|l| (l.as_str(), loader(l)))), ""))) }
        div.got aria-live="polite" data-got { div { strong { (latest.number) } p { (channel(&latest.channel)) ", " (size(latest.file_size.unwrap_or(0))) } } a.btn.primary href=(latest.dl()) download data-dl { (i("down")) "Download" } }
        @if !need.is_empty() { p.hint { "You also need " (need.join(", ")) "." } }
        a href={ (p.url()) "/versions" } { "See every version" }
    } })
}
