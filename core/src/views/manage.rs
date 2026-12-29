//! Pages for making and changing your own projects.
use super::icons::{i, icon};
use super::pages;
use super::ui::*;
use crate::catalog::*;
use crate::depends::needed;
use crate::model::*;
use crate::scan::Level;
use crate::util::*;
use maud::{Markup, PreEscaped, html};

#[inline(never)]
fn ai_fields(on: &str, note: &str) -> Markup {
    html! {
        fieldset.field { legend { "Was AI used to make it?" } p.hint { "Any answer is fine here. It just has to be true." }
            @for (v, l, d) in [("none", "No", "A person made all of it."), ("assisted", "AI helped", "A person made it, with AI for some code, art or text."), ("generated", "Made with AI", "AI wrote most of the code or made most of the art.")] { label.check.option { input type="radio" name="ai" value=(v) required checked[on == v]; span { strong { (l) } (d) } } }
        }
        (field("What did AI do? (optional)", "ai_note", "", html! { input id="ai_note" name="ai_note" maxlength="300" value=(note) placeholder="Wrote the config parser and drew the icon"; }))
    }
}

#[inline(never)]
pub fn findings(v: &Version) -> Markup {
    let scan = v.scan.as_deref().unwrap_or("pending");
    html! { @if v.file_id.is_some() { div.scan {
        p class={ "scan-" (scan) } { (match scan { "clean" => "Passed the automatic checks.", "review" => "A moderator will look at this file before it goes public.", "blocked" => "This file can't be published.", _ => "Still being checked." }) }
        @let list = v.findings(); @if !list.is_empty() { ul { @for f in list { li { (f.text) @if let Some(w) = f.r#where { code { (w) } } } } } }
    } } }
}

/// What a project still needs before it can go public.
pub fn missing(p: &Project, versions: &[Version], categories: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if p.body.trim().chars().count() < 40 { out.push("Write a description of at least 40 characters".into()) }
    if categories.is_empty() { out.push("Pick at least one category".into()) }
    if p.kind == Kind::Mod && p.side.is_empty() { out.push("Say where it has to be installed".into()) }
    let open = || versions.iter().filter(|v| !v.public());
    if versions.is_empty() { out.push("Add a version".into()) } else if !open().any(|v| v.file_id.is_some()) && !versions.iter().any(Version::public) { out.push("Upload a file to your version".into()) }
    for v in open() {
        if v.blocked() { out.push(format!("Replace the file in version {}: {}", v.number, v.findings().into_iter().find(|f| f.level == Level::Block).map_or("it was blocked".into(), |f| f.text))) }
        if !p.kind.loaders().is_empty() && v.file_id.is_some() && v.loaders().is_empty() { out.push(format!("Pick what version {} runs on", v.number)) }
    }
    out
}

fn list_links(l: &Links) -> String { l.all().iter().filter(|x| !x.3.is_empty()).map(|x| format!("{}: {}", x.0, x.3)).collect::<Vec<_>>().join("\n") }
fn changes(p: &Project, tags: &Tags, d: &ProjectPatch) -> Vec<(&'static str, String, String)> {
    let mut out = vec![];
    let mut add = |l, a: &str, b: &Option<String>| if let Some(b) = b { out.push((l, a.to_string(), b.clone())) };
    add("Title", &p.title, &d.title);
    add("Summary", &p.summary, &d.summary);
    add("Categories", &tags.category.join(", "), &d.categories.as_ref().map(|c| c.join(", ")));
    add("License", license(&p.license), &d.license.as_deref().map(|l| license(l).into()));
    add("Links", &list_links(&p.links()), &d.links.as_ref().map(list_links));
    add("AI label", ai(&p.ai), &d.ai.as_deref().map(|a| ai(a).into()));
    add("AI note", &p.ai_note, &d.ai_note);
    add("Installed on", side(&p.side).unwrap_or(""), &d.side.as_deref().map(|s| side(s).unwrap_or(s).into()));
    add("Description", &p.body, &d.body);
    out
}

pub struct Manage<'a> { pub p: &'a Project, pub versions: &'a [Version], pub shots: &'a [Shot], pub tags: &'a Tags, pub days: &'a [Day], pub members: &'a [Member], pub auto: &'a Auto, pub messages: &'a [Message], pub user: &'a User, pub base: &'a str }

#[inline(never)]
pub fn manage(m: Manage) -> Markup {
    let p = m.p;
    let at = format!("/manage/{}", p.id);
    let owner = p.boss == 1;
    let todo = missing(p, m.versions, &m.tags.category);
    let links = p.links();
    let talks = !m.messages.is_empty() || p.status == "review" || p.status == "rejected" || m.versions.iter().any(|v| v.status == "review" || v.status == "rejected");
    html! {
        div.project-band { (art(p, true)) header.wrap.project-head { (project_icon(p, Pic::L, true)) div { h1 { (p.title) } div.tags { (status_tag(&p.status)) span.tag { (p.kind.one()) } (ai_tag(p)) (side_tag(p)) } } div.project-actions { a.btn href=(p.url()) { (if p.public() { "View page" } else { "Preview page" }) } } } }
        div.wrap.manage {
            nav.side aria-label="On this page" { @if p.open() { a href="#publish" { "Publish" } } @if talks { a href="#talk" { "Moderators" } } @for (id, t) in [("versions", "Versions"), ("auto", "Automatic"), ("images", "Images"), ("page", "Page"), ("people", "People"), ("numbers", "Downloads"), ("share", "Share"), ("remove", "Remove")] { a href={ "#" (id) } { (t) } } }
            div.manage-main {
                @if !p.review_note.is_empty() { (notice("bad", html! { strong { "A moderator asked for changes." } " " (p.review_note) " " a href="#talk" { "Answer them" } })) }
                @if p.ai_stated == 0 { (notice("info", html! { strong { "Say if AI was used." } " Visitors see \"The author hasn't said yet\" until you pick an answer " a href="#ai" { "below" } " and save the page." })) }
                @if let Some(d) = p.pending() { section.panel.suggest-panel { h2 { "Your AI suggests changes" }
                    @for (label, a, b) in changes(p, m.tags, &d) { details open[label != "Description"] { summary { (label) } div.diff { div { h3 { "Now" } pre { (if a.is_empty() { "(empty)" } else { &a }) } } div { h3 { "Suggested" } pre { (if b.is_empty() { "(empty)" } else { &b }) } } } } }
                    form.buttons method="post" action={ (at) "/pending" } { input type="hidden" name="seen" value=(p.pending.as_deref().unwrap_or("")); button.btn.primary name="do" value="apply" type="submit" { "Accept changes" } button.btn name="do" value="discard" type="submit" { "Discard" } }
                } }
                @if p.open() { section.panel id="publish" { h2 { (if todo.is_empty() { "Ready to publish" } else { "Before you publish" }) }
                    @if todo.is_empty() { p { (if m.user.trusted == 1 { "It goes public as soon as you publish, if the file passed its checks." } else { "A moderator reads your first project before it goes public. After that, yours go live right away." }) } } @else { ul.todo { @for t in &todo { li { (t) } } } }
                    form method="post" action={ (at) "/publish" } { button.btn.primary type="submit" disabled[!todo.is_empty()] { "Publish" } }
                } }
                @if p.status == "review" { (notice("info", html! { "This project is waiting for a moderator. You can still edit the page." })) }

                @if talks { section id="talk" { h2 { "Moderators" } p { "Only you, the people on this project and the moderators see this." } (super::ui::talk(m.messages, &format!("{at}/talk"), false)) } }
                section id="versions" { div.head-row { h2 { "Versions" } a.btn href={ (at) "/versions/new" } { (i("plus")) "New version" } }
                    @if m.versions.is_empty() { p.muted { "Add a version to upload your file." } } @else { ul.versions { @for v in m.versions { li { (channel_mark(v)) div { a.strong href={ (at) "/versions/" (v.id) } { (v.number) } " " (status_tag(&v.status)) p { (v.file_name.as_deref().unwrap_or("No file yet")) } } p.muted { (ago(v.when())) }
                        @if p.public() && v.open() && v.file_id.is_some() && !v.blocked() { form method="post" action={ (at) "/versions/" (v.id) "/publish" } { button.btn.primary type="submit" { "Publish" } } } } } } }
                }
                (automatic(p, m.auto, &at))
                section id="images" { h2 { "Images" } div.images {
                    div { h3 { "Icon" } div.drop data-upload={ (at) "/icon" } data-accept="image/*" { (project_icon(p, Pic::L, false)) span { "Choose an icon" } } p.hint { "Square, up to 4 MB." } }
                    div { h3 { "Gallery" } div.thumbs { @for g in m.shots { figure { img src=(media(&g.r2_key)) alt=(if g.title.is_empty() { "Gallery image" } else { &g.title }) width="176" height="99" loading="lazy"; form method="post" action={ (at) "/gallery/" (g.id) "/delete" } data-gone="figure" { button.btn.small type="submit" { "Delete" } } } } div.drop data-upload={ (at) "/gallery" } data-accept="image/*" { (i("plus")) span { "Add an image" } } } }
                } }
                section id="page" { h2 { "Page" } form.stack method="post" action=(at) data-stay {
                    (field("Title", "title", "", html! { input id="title" name="title" required minlength="3" maxlength="64" value=(p.title); }))
                    (field("Summary", "summary", "One sentence. People see this in search.", html! { input id="summary" name="summary" required minlength="10" maxlength="200" value=(p.summary) data-count; }))
                    (field("Description", "body", "Markdown. Say what it does, how to install it, and list commands and permissions.", html! { div.editor data-editor { textarea id="body" name="body" rows="18" maxlength="60000" { (p.body) } } }))
                    fieldset.field data-max="4" { legend { "Categories" } p.hint { "Up to 4." } div.check-grid { @for (v, l) in p.kind.categories() { (check("categories", v, m.tags.category.iter().any(|c| c == v), html! { (i(v)) span { (l) } })) } } }
                    @if p.kind == Kind::Mod { fieldset.field { legend { "Where does it have to be installed?" } @for (v, l, d) in SIDES { label.check.option { input type="radio" name="side" value=(v) required checked[p.side == *v]; span { strong { (l) } (d) } } } } }
                    div.stack id="ai" { (ai_fields(if p.ai_stated == 1 { &p.ai } else { "" }, &p.ai_note)) }
                    (field("License", "license", "What others may do with your work.", select("license", "license", LICENSES.iter().copied(), &p.license)))
                    div.two { @for (k, _, l, v) in links.all() { (field(if k == "issues" { "Bug reports" } else { l }, &format!("link-{k}"), "", html! { input id={ "link-" (k) } name={ "link_" (k) } type="url" placeholder="https://" value=(v); })) } }
                    button.btn.primary type="submit" { "Save page" }
                } }
                section id="people" { h2 { "People" } p { "Members can edit the page and publish versions. Only the owner can delete the project or change who's on it." }
                    ul.plain { li { div { strong { (p.owner) } p.muted { @if p.owner_org == 1 { "Owner. " a href={ "/user/" (p.owner) } { "Everyone in the organization" } " can work on it too." } @else { "Owner" } } } }
                        @for x in m.members { li { div { strong { (x.username) } p.muted { (if x.accepted == 1 { "Member" } else { "Hasn't answered yet" }) } }
                            @if owner { div.buttons { @if x.accepted == 1 { form method="post" action={ (at) "/members/owner" } data-confirm={ "Make " (x.username) " the owner? You stay on as a member." } { input type="hidden" name="user" value=(x.user_id); button.btn type="submit" { "Make owner" } } } form method="post" action={ (at) "/members/remove" } data-gone="li" { input type="hidden" name="user" value=(x.user_id); button.btn type="submit" { "Remove" } } } }
                            @else if x.user_id == m.user.id { form method="post" action={ (at) "/members/remove" } data-confirm="Leave this project?" { input type="hidden" name="user" value=(x.user_id); button.btn type="submit" { "Leave" } } } } } }
                    @if owner { form.inline method="post" action={ (at) "/members" } { input name="username" aria-label="Username to invite" placeholder="Their username" required maxlength="24" autocomplete="off"; button.btn type="submit" { "Invite" } } }
                }
                section id="numbers" { h2 { "Downloads" } (day_chart(m.days)) }
                section id="share" { h2 { "Share" } p { "A badge for your README, kept up to date:" }
                    @if p.public() { p.badges { @for b in ["downloads", "version", "game"] { img src={ "/badge/" (p.slug) "/" (b) ".svg" } alt={ (b) " badge" } height="28"; } } }
                    (copy(&format!("[![Downloads]({0}/badge/{1}/downloads.svg)]({0}{2})", m.base, p.slug, p.url())))
                    p { "Release every GitHub release here by itself. Save an " a href="/settings/keys" { "API key" } " as the secret FETCH_KEY, and add this step after your build:" }
                    pre.code tabindex="0" { "- uses: rexsystems/fetch@main\n  with:\n    project: " (p.slug) "\n    file: " (if p.kind.is_jar() { "build/libs/*.jar".to_string() } else { format!("dist/*{}", p.kind.ext()) }) "\n    key: ${{ secrets.FETCH_KEY }}" @if !m.base.starts_with("https://fetch.rexsystems.me") { "\n    url: " (m.base) } }
                    p { a.go href="/api#ci" { "The whole workflow, and other CI" } }
                }
                section.danger id="remove" { h2 { "Remove" }
                    @if !p.open() { form method="post" action={ (at) "/withdraw" } { p { "Make it a private draft again. People can't download it until you publish it again." } button.btn type="submit" { "Make private" } } }
                    @if owner { form method="post" action={ (at) "/delete" } { p { "Delete the project, its files and its download count. This can't be undone. Type " code { (p.slug) } " to confirm." } div.inline { input name="confirm" aria-label="Project address" autocomplete="off" required; button.btn.bad type="submit" { "Delete project" } } } }
                }
            }
        }
    }
}

/// What happens without the owner: releases that come in, and messages that go out.
#[inline(never)]
fn automatic(p: &Project, a: &Auto, at: &str) -> Markup {
    let github = p.links().source.to_lowercase().starts_with("https://github.com/");
    let waiting = a.sync_at == 0 && !a.sync.is_empty() && p.public();
    html! { section id="auto" { h2 { "Automatic" }
        h3 { "New releases from GitHub" }
        @if !github { p { "Add your GitHub repository as the source code link " a href="#page" { "under Page" } ", and new releases can come over by themselves." } @if !a.sync_note.is_empty() { p.muted { (a.sync_note) } } }
        @else {
            form method="post" action={ (at) "/sync" } { fieldset.field { legend.sr { "Which releases to bring over" } div.segments { @for (v, l) in [("", "Off"), ("stable", "Stable releases"), ("all", "Every release")] { label { input type="radio" name="mode" value=(v) checked[a.sync == v] data-now; span { (l) } } } } } noscript { button.btn type="submit" { "Save" } } }
            @if !a.sync.is_empty() { p.muted data-poll=[waiting.then_some("3")] { @if !p.public() { "This starts once the project is public." } @else if waiting { "Looking at GitHub now." } @else { (a.sync_note) " Checked " (ago(a.sync_at)) "." } } @if p.public() && !waiting { form method="post" action={ (at) "/sync" } { input type="hidden" name="mode" value=(a.sync); button.btn.small type="submit" { "Check now" } } } }
            @else if !a.sync_note.is_empty() { p.muted { (a.sync_note) } }
            p.hint { "We look about once an hour. A new file is checked like any other, and what it runs on is read from it. If you make a build for every change, pick stable releases." }
        }
        h3 { "Messages on Discord" }
        @if a.hooked == 1 { form.inline method="post" action={ (at) "/webhook" } { p.state { (i("chat")) strong { "New versions are announced in your channel." } } input type="hidden" name="webhook" value=""; button.btn type="submit" { "Stop" } } }
        @else { form.stack method="post" action={ (at) "/webhook" } { (field("Webhook address", "webhook", "In Discord: Server settings, Integrations, Webhooks. We send a test message right away and never show the address again.", html! { div.inline { input id="webhook" name="webhook" type="url" required placeholder="https://discord.com/api/webhooks/" autocomplete="off"; button.btn type="submit" { "Connect" } } })) } }
    } }
}

/// Versions of the game, with each big release as a group you can pick in one go.
#[inline(never)]
fn game_picker(known: &[String], on: &[String]) -> Markup {
    let base = |v: &str| v.split('.').take(2).collect::<Vec<_>>().join(".");
    let mut groups: Vec<(String, Vec<&String>)> = vec![];
    for v in known { let b = base(v); match groups.last_mut() { Some(g) if g.0 == b => g.1.push(v), _ => groups.push((b, vec![v])) } }
    html! { div.vgroups data-range { @for (n, (b, list)) in groups.iter().enumerate() { div.vgroup hidden[n > 11 && !list.iter().any(|v| on.contains(v))] {
        button.vall type="button" data-all aria-label={ "Every " (b) " version" } { (b) }
        div { @for v in list { label.chip { input type="checkbox" name="game_versions" value=(v) checked[on.contains(v)]; span { (v) } } } }
    } } button.btn.small type="button" data-older { "Show older versions" } } }
}

#[inline(never)]
pub fn version_form(p: &Project, v: Option<&Version>, known: &[String], base: &str) -> Markup {
    let at = format!("/manage/{}/versions", p.id);
    let games = v.map(|v| v.games()).unwrap_or_default();
    let loaders = v.map(|v| v.loaders()).unwrap_or_default();
    let open = v.is_none_or(Version::open);
    let ext = p.kind.ext();
    html! { div.wrap.slim {
        p { a.back href={ "/manage/" (p.id) } { (icon("left", 10)) (p.title) } }
        h1 { @if let Some(v) = v { "Version " (v.number) " " (status_tag(&v.status)) } @else { "New version" } }
        form.stack method="post" action=(v.map_or(format!("{at}/new"), |v| format!("{at}/{}", v.id))) data-version-form=[v.is_none().then_some(p.kind.id())] {
            @if v.is_none() { div.field { label for="file" { "File" } p.hint { "A " (ext) " file up to " (size(p.kind.max_file() as i64)) ". We read the version and what it runs on from it." } div.drop.drop-wide { (i("file")) span data-file-label { "Choose a " (ext) " file, or drop it here" } input id="file" type="file" accept=(ext) data-file; } } }
            (field("Version number", "number", "", html! { input id="number" name="number" required maxlength="32" pattern="[\\w.+\\-]+" placeholder="1.0.0" value=(v.map_or("", |v| &v.number)) readonly[!open]; }))
            fieldset.field { legend { "Channel" } div.segments { @for (c, l) in CHANNELS { label { input type="radio" name="channel" value=(c) checked[v.map_or(*c == "release", |v| v.channel == *c)]; span { (l) } } } } }
            @if !p.kind.loaders().is_empty() { fieldset.field { legend { "Runs on" } div.chips-in { @for l in p.kind.loaders() { label.chip { input type="checkbox" name="loaders" value=(l) checked[loaders.iter().any(|x| x == l)]; span { (loader(l)) } } } } } }
            fieldset.field { legend { "Minecraft versions" } p.hint { "Only the ones you've tested. Press a number like 1.21 to pick all of it, or shift-click for a range." } (game_picker(known, &games)) }
            (field("What changed", "changelog", "Markdown.", html! { div.editor data-editor { textarea id="changelog" name="changelog" rows="8" maxlength="30000" { (v.map_or("", |v| &v.changelog)) } } }))
            div.progress hidden data-progress { div.bar { span {} } p {} }
            button.btn.primary type="submit" { (if v.is_some() { "Save version" } else { "Save draft" }) }
        }
        @if let Some(v) = v {
            section { h2 { "File" } @if v.file_id.is_some() { div.filebox { (i("file")) div { strong { (v.file_name.as_deref().unwrap_or("")) } p { (size(v.file_size.unwrap_or(0))) } } a.btn href=(v.dl()) download data-dl { "Download" } } } @else { p.muted { "No file yet." } }
                (findings(v)) @if open { div.drop data-upload={ (at) "/" (v.id) "/file" } data-accept=(ext) { (i("file")) span { @if v.file_id.is_some() { "Replace the file" } @else { "Choose a " (ext) " file" } } } } }
            (needs(v, &format!("{at}/{}/depends", v.id), base))
            @if open && p.public() && v.file_id.is_some() && !v.blocked() { form method="post" action={ (at) "/" (v.id) "/publish" } { button.btn.primary type="submit" { "Publish version" } } }
            section.danger { h2 { "Remove" } form method="post" action={ (at) "/" (v.id) "/delete" } data-confirm={ "Delete version " (v.number) "? This can't be undone." } { button.btn.bad type="submit" { "Delete version" } } }
        }
    } }
}

/// Where each thing in the file's list of dependencies can be had. Found by name when it's here, and set by hand when it isn't.
#[inline(never)]
fn needs(v: &Version, to: &str, base: &str) -> Markup {
    let list = needed(v);
    html! { @if !list.is_empty() { section id="depends" { h2 { "What it needs" }
        p { "The file asks for these. Say where to get the ones we can't find, so people and server panels know. Your choice counts for every version of this project." }
        form.stack method="post" action=(to) { @for (n, d) in list.iter().enumerate() {
            @let link = d.link(base);
            @let on = if !d.manual { "auto" } else if link.is_empty() { "none" } else { "link" };
            fieldset.field { legend { (d.name) " " span.tag { (if d.required { "Required" } else { "Optional" }) } }
                p.hint { @if d.own { "That's this project itself." } @else if let Some(to) = d.page() { (if d.manual { "You picked " } else { "Found by its name: " }) a href=(to) { (d.slug.as_deref().unwrap_or("")) } } @else if d.manual && link.is_empty() { "You said it points nowhere." } @else if d.external.is_some() { "You linked to it." } @else { "No single project on Fetch has this name." } }
                input type="hidden" name={ "name-" (n) } value=(d.name);
                div.two { (select(&format!("pick-{n}"), &format!("pick-{n}"), [("auto", "Find it by name"), ("link", "Use my link"), ("none", "Point nowhere")], on))
                    input name={ "link-" (n) } aria-label={ "Link to " (d.name) } value=(link) maxlength="300" placeholder="A project here, or https://" autocomplete="off" autocapitalize="none" spellcheck="false"; } }
        } button.btn type="submit" { "Save links" } }
    } } }
}

/// How an author shows that a project Fetch added is theirs.
#[inline(never)]
pub fn claim(p: &Project, repo: &str, code: &str, github: bool) -> Markup {
    let to = format!("/claim/{}", p.id);
    html! { div.wrap.slim { h1 { "Claim " (p.title) }
        p { "Show that you run " a href={ "https://github.com/" (repo) } rel="noopener" { "github.com/" (repo) } ", and the project moves to your account with its versions and downloads. After that only you change it, and you can delete it too." }
        @if github { section { h2 { "With your GitHub account" } p { "For the owner of the repository, and its admins and maintainers. We ask GitHub who you are, and nothing else." } form method="post" action={ (to) "/github" } { button.btn.primary type="submit" { (i("code")) "Check with GitHub" } } } }
        section { h2 { "With a file" } p { "Add a file called " code { "fetch.txt" } " to the main branch, or to its .github folder, with this in it:" }
            pre.code tabindex="0" { (code) }
            form method="post" action=(to) { button.btn.{ (if github { "ghost" } else { "primary" }) } type="submit" { "I added it, check now" } }
            p.muted { "GitHub can take five minutes to show a new file. You can delete it once the project is yours." } }
        p.muted { "Not yours, but it shouldn't be here? Report it on " a href=(p.url()) { "its page" } "." }
    } }
}

#[inline(never)]
pub fn new_project(kind: Option<Kind>, orgs: &[Org], org: &str) -> Markup {
    html! { div.wrap.slim { h1 { "New project" }
        ul.ways { @for (href, ic, t, d) in [("/import", "code", "From GitHub", "We read your README and newest release."), ("/settings/import", "down", "From Modrinth", "Bring over projects from your own account."), ("/connect", "link", "With your AI", "It writes the draft, you check it.")] { li { a href=(href) { (icon(ic, 40)) span { b { (t) } (d) } } } } }
        h2 { "Or start from scratch" }
        form.stack method="post" action="/new" {
            fieldset.field { legend { "What is it?" } div.type-pick { @for k in KINDS { label { input type="radio" name="type" value=(k.id()) required checked[kind == Some(k)]; (icon(k.id(), 40)) span { (k.one()) } } } } }
            (field("Title", "title", "", html! { input id="title" name="title" required minlength="3" maxlength="64"; }))
            @if orgs.iter().any(|o| o.accepted == 1) { (field("Owner", "org", "", select("org", "org", std::iter::once(("", "You")).chain(orgs.iter().filter(|o| o.accepted == 1).map(|o| (&o.id[..], &o.username[..]))), org))) }
            (field("Summary", "summary", "One sentence. People see this in search.", html! { input id="summary" name="summary" required minlength="10" maxlength="200" data-count; }))
            (ai_fields("", ""))
            button.btn.primary type="submit" { "Create draft" } p.hint { "Only you can see a draft." }
        }
    } }
}

#[inline(never)]
pub fn import(jobs: &[Job]) -> Markup {
    let word = |s: &str| match s { "waiting" => "Waiting", "running" => "Fetching", "done" => "Done", _ => "Didn't work" };
    let busy = jobs.iter().any(|j| j.status == "waiting" || j.status == "running");
    html! { div.wrap.slim { h1 { "Import from GitHub" } p { "We make a draft from the README, icon, license and newest release. The repository has to be public, and yours to share." }
        form.stack method="post" action="/import" {
            (field("Repository", "repo", "", html! { input id="repo" name="repo" required placeholder="github.com/you/your-plugin" autocapitalize="none" spellcheck="false"; }))
            (field("What is it?", "itype", "", select("itype", "type", KINDS.iter().map(|k| (k.id(), k.one())), "plugin")))
            fieldset.field { legend { "Was AI used to make it?" } @for (v, l) in [("none", "No"), ("assisted", "AI helped"), ("generated", "Made with AI")] { (radio("ai", v, false, html! { span { (l) } })) } }
            button.btn.primary type="submit" { "Import" }
        }
        @if !jobs.is_empty() { section { h2 { "Your imports" } ul.plain data-poll=[busy.then_some("4")] { @for j in jobs { li { div { strong { (j.repo) } p class=(if j.status == "failed" { "scan-blocked" } else { "muted" }) { (word(&j.status)) @if !j.note.is_empty() { ". " (j.note) } } } @if let Some(p) = &j.project_id { a.btn href={ "/manage/" (p) } { "Open it" } } } } } } }
    } }
}

/// Answers one question: how many people downloaded this each day?
#[inline(never)]
pub fn day_chart(days: &[Day]) -> Markup {
    let (top, sum) = (days.iter().map(|d| d.downloads).max().unwrap_or(0), days.iter().map(|d| d.downloads).sum::<i64>());
    if sum == 0 { return html! { div.chart-empty { (icon("chart", 40)) p { "No downloads in the last " (days.len()) " days. The chart starts with the first one." } } } }
    let bars: String = days.iter().enumerate().map(|(n, d)| {
        let h = if d.downloads > 0 { (d.downloads * 116 / top).max(4) } else { 1 };
        format!(r#"<rect x="{}" y="{}" width="16" height="{h}"><title>{}: {}</title></rect>"#, n * 20 + 2, 120 - h, short_date(d.day), d.downloads)
    }).collect();
    html! { figure.chart { figcaption { "Downloads per day, last " (days.len()) " days. " b { (thousands(sum)) } " in total, " b { (thousands(top)) } " on the best day." }
        svg viewBox={ "0 0 " (days.len() * 20) " 120" } role="img" aria-label={ "Downloads per day. " (sum) " in total, " (top) " on the best day." } preserveAspectRatio="none" { (PreEscaped(bars)) }
        div.axis aria-hidden="true" { span { (short_date(days[0].day)) } span { (short_date(days[days.len() - 1].day)) } } } }
}

#[inline(never)]
fn mine(list: &[&Project], me: &str) -> Markup {
    html! { ul.rows.cards.picks { @for p in list { li.row {
        (art(p, false)) (project_icon(p, Pic::M, false))
        label.row-pick { input type="checkbox" name="project" value=(p.id) form="bulk" data-pick; span.sr { "Pick " (p.title) } }
        div.row-main { h3 { a.cover href={ "/manage/" (p.id) } data-project { (p.title) } } p.by { (icon(p.kind.id(), 20)) (p.kind.one()) @if p.owner_id != me { " by " (p.owner) } } p.sum { (p.summary) }
            div.tags { @if !p.public() { (status_tag(&p.status)) } @if p.pending.is_some() { span.tag.tag-review { "Your AI suggests changes" } } @if p.created_via == "mcp" && p.status == "draft" { span.tag { "Drafted by your AI" } } @if p.ai_stated == 0 { span.tag.tag-review { "Say if AI was used" } } (ai_tag(p)) @if !p.sync.is_empty() { span.tag { (icon("code", 10)) "From GitHub" } } } }
        div.row-end { (stats(p)) }
    } } } }
}

#[inline(never)]
pub fn dashboard(projects: &[Project], days: &[Day], orgs: &[Org], me: &User) -> Markup {
    let (live, open): (Vec<&Project>, Vec<&Project>) = projects.iter().partition(|p| p.public() && p.pending.is_none() && p.ai_stated == 1);
    let unstated = projects.iter().filter(|p| p.ai_stated == 0 && p.owner_id == me.id).count();
    html! { div.wrap.band {
        div.head-row { h1 { "Your projects" } div.buttons { a.btn href="/import" { "Import from GitHub" } a.btn.primary href="/new" { (i("plus")) "New project" } } }
        @if projects.is_empty() { (empty("No projects yet", html! { p { "Start one, bring yours over from GitHub or Modrinth, or have your AI set it up." } div.buttons { a.btn.primary href="/new" { "New project" } a.btn href="/connect" { "Connect your AI" } } })) }
        @else {
            @if unstated > 1 { form.panel.suggest-panel method="post" action="/ai-answer" { fieldset { legend { (unstated) " of your projects don't say if AI was used" } p.hint { "Answer for all of them at once. You can change any of them later on its own page." } div.buttons { @for (v, l) in [("none", "No AI in any"), ("assisted", "AI helped with them"), ("generated", "They're made with AI")] { button.btn name="ai" value=(v) type="submit" { (l) } } } } } }
            @if projects.len() > 8 { div.searchbar.narrow-search { label.sr for="mine" { "Find one of your projects" } (i("search")) input id="mine" type="search" placeholder="Find one of yours" autocomplete="off" data-find; } }
            @if !open.is_empty() { section { h2 { "Needs you" } (mine(&open, &me.id)) } }
            @if !live.is_empty() { section { h2 { "Public" } (mine(&live, &me.id)) } }
            (bulk(orgs))
            section { h2 { "Downloads" } (day_chart(days)) }
        }
    } }
}

/// One change for many projects. It shows up once something is picked.
#[inline(never)]
fn bulk(orgs: &[Org]) -> Markup {
    let moves: Vec<(String, String)> = orgs.iter().filter(|o| o.accepted == 1).map(|o| (format!("move:{}", o.id), format!("Move to {}", o.username))).collect();
    let fixed = [("", "What should change?"), ("sync:stable", "Bring over stable GitHub releases"), ("sync:all", "Bring over every GitHub release"), ("sync:", "Stop bringing over releases"), ("hook", "Announce versions on Discord"), ("nohook", "Stop announcing on Discord"), ("ai:none", "Say no AI was used"), ("ai:assisted", "Say AI helped"), ("ai:generated", "Say they're made with AI")];
    html! { form.bulk id="bulk" method="post" action="/manage/bulk" aria-label="Change the picked projects" {
        p { b data-picked { "Picked" } button.linkish type="button" data-pick-all { "Pick all" } button.linkish type="button" data-pick-none { "Clear" } }
        (select("bulk-do", "do", fixed.into_iter().chain(moves.iter().map(|m| (&m.0[..], &m.1[..]))).chain((!moves.is_empty()).then_some(("move:me", "Move back to yourself"))), ""))
        input.bulk-hook name="webhook" type="url" aria-label="Discord webhook address" placeholder="https://discord.com/api/webhooks/" autocomplete="off";
        button.btn.primary type="submit" { "Change them" }
    } }
}

/// A README badge in Fetch's own look.
#[inline(never)]
pub fn badge(label: &str, value: &str) -> String {
    let w = |s: &str| (s.chars().count() as f64 * 7.4).ceil() as i64 + 20;
    let (a, b) = (w(label), w(value));
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="28" role="img" aria-label="{l}: {v}"><path fill="#0e1430" d="M4 0h{a}v28H4v-4H0V4h4z"/><path fill="#f7ce2e" d="M{a} 0h{c}v4h4v20h-4v4H{a}z"/><g font-family="Gabarito,Verdana,sans-serif" font-size="13" font-weight="700" text-anchor="middle"><text x="{x}" y="19" fill="#fff">{l}</text><text x="{y}" y="19" fill="#18213f">{v}</text></g></svg>"##,
        a + b, c = b - 4, x = a / 2 + 2, y = a + b / 2 - 1, l = xml(label), v = xml(value))
}
pub use pages::pager;
