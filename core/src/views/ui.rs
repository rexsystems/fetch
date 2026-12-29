//! The parts pages are made of.
use super::icons::{ball, i, icon, symbols};
use crate::catalog::*;
use crate::model::*;
use crate::util::*;
use maud::{DOCTYPE, Markup, PreEscaped, html};

fn tone(s: &str) -> u32 { s.encode_utf16().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32)) % 4 }
#[derive(Clone, Copy)] pub enum Pic { S, M, L, Xl }
impl Pic {
    fn px(self) -> u32 { match self { Pic::S => 40, Pic::M => 72, Pic::L => 120, Pic::Xl => 176 } }
    fn id(self) -> &'static str { match self { Pic::S => "s", Pic::M => "m", Pic::L => "l", Pic::Xl => "xl" } }
}
pub fn media(key: &str) -> String { format!("/{key}") }

#[inline(never)]
pub fn project_icon(p: &Project, size: Pic, eager: bool) -> Markup {
    let (px, id) = (size.px(), size.id());
    match p.icon() {
        Some(k) => html! { img class={ "pic pic-" (id) } src=(media(&k)) alt="" width=(px) height=(px) loading=[(!eager).then_some("lazy")] decoding="async"; },
        None => html! { span class={ "pic pic-" (id) " pic-blank tone-" (tone(&p.title)) } aria-hidden="true" { (icon(p.kind.id(), (px as f32 / 20.).round() as u32 * 10)) } },
    }
}
/// The project's own icon again, blown up until its pixels show. It colors a card or a page with something that belongs to that project.
#[inline(never)]
pub fn art(p: &Project, eager: bool) -> Markup {
    html! { span class={ "art tone-" (tone(&p.title)) } aria-hidden="true" {
        @if let Some(k) = p.icon() { img src=(media(&k)) alt="" width="256" height="256" loading=[(!eager).then_some("lazy")] decoding="async"; } @else { (icon(p.kind.id(), 200)) }
    } }
}
#[inline(never)]
pub fn avatar(name: &str, key: Option<&str>, size: Pic) -> Markup {
    let (px, id) = (size.px(), size.id());
    match key {
        Some(k) => html! { img class={ "pic round pic-" (id) } src=(media(k)) alt="" width=(px) height=(px); },
        None => html! { span class={ "pic round pic-" (id) " pic-blank tone-" (tone(name)) } aria-hidden="true" { b { (name[..1].to_uppercase()) } } },
    }
}

pub fn ai_tag(p: &Project) -> Markup { html! { @if p.ai_stated == 1 && p.ai != "none" { span class={ "tag tag-ai-" (p.ai) } { (ai(&p.ai)) } } } }
/// Players look for this before anything else on a mod, so it stands next to the AI label.
pub fn side_tag(p: &Project) -> Markup { html! { @if let Some(s) = side(&p.side) { span.tag.tag-side { (icon(side_icon(&p.side), 10)) (s) } } } }
pub fn side_icon(s: &str) -> &'static str { match s { "client" => "user", "server" => "management", _ => "link" } }
#[inline(never)]
pub fn status_tag(s: &str) -> Markup {
    html! { span class={ "tag tag-" (s) } { (match s { "draft" => "Draft", "review" => "In review", "published" => "Public", _ => "Needs changes" }) } }
}
#[inline(never)]
pub fn channel_mark(v: &Version) -> Markup {
    let c = channel(&v.channel);
    html! { span class={ "channel channel-" (v.channel) } data-tip=(c) { span aria-hidden="true" { (&c[..1]) } span.sr { (c) } } }
}
pub fn stat(ic: &str, label: &str, v: &str) -> Markup { html! { div { dt { (i(ic)) span.sr { (label) } } dd { (v) } } } }
pub fn stats(p: &Project) -> Markup { html! { dl.stats { (stat("down", "Downloads", &count(p.downloads))) (stat("heart", "Followers", &count(p.follows))) (stat("clock", "Updated", &ago(p.updated_at))) } } }

#[inline(never)]
pub fn works_text(loaders: &[String], games: &[String], known: &[String], max: usize) -> String {
    let g = compact(games, known);
    let mut s = loaders.iter().map(|l| loader(l)).collect::<Vec<_>>().join(", ");
    if !g.is_empty() {
        if !s.is_empty() { s += " on " }
        s += &g[..g.len().min(max)].join(", ");
        if g.len() > max { s += &format!(" and {} more", g.len() - max) }
    }
    s
}
#[inline(never)]
pub fn works(t: Option<&Tags>, known: &[String], max: usize) -> Markup {
    // The Minecraft version comes first, because a narrow card cuts off the end.
    let (g, l) = t.map(|t| (works_text(&[], &t.game, known, max), works_text(&t.loader, &[], known, max))).unwrap_or_default();
    html! { @if !g.is_empty() || !l.is_empty() { p.works { @if !g.is_empty() { b { (g) } " " } (l) } } }
}
pub fn category_tag(k: Kind, c: &str) -> Markup { html! { (icon(c, 10)) (k.category(c).unwrap_or(c)) } }

/// `whose` is the owner a card leaves out, because the page already says it.
pub struct Row<'a> { pub tags: Option<&'a Tags>, pub known: &'a [String], pub show_kind: bool, pub h2: bool, pub whose: &'a str, pub action: Option<Markup> }
#[inline(never)]
pub fn project_row(p: &Project, r: Row) -> Markup {
    let title = html! { a.cover href=(p.url()) data-project { (p.title) } };
    html! { li.row {
        (art(p, false)) (project_icon(p, Pic::M, false))
        div.row-main {
            @if r.h2 { h2 { (title) } } @else { h3 { (title) } }
            @let by = r.whose != p.owner_id;
            p.by { @if r.show_kind || !by { (icon(p.kind.id(), 20)) @if by { span.sr { (p.kind.one()) " " } } @else { (p.kind.one()) } } @if by { "by " @if p.mirror.is_empty() { a href={ "/user/" (p.owner) } { (p.owner) } } @else { (p.made_by) } } }
            p.sum { (p.summary) }
            div.tags {
                (ai_tag(p)) (side_tag(p))
                @for c in r.tags.map(|t| &t.category[..]).unwrap_or(&[]) { span.tag { (category_tag(p.kind, c)) } }
            }
            (works(r.tags, r.known, 2))
        }
        div.row-end { (stats(p)) @if let Some(a) = r.action { (a) } }
    } }
}
#[inline(never)]
pub fn rows(list: &[Project], tags: &TagMap, known: &[String], cards: bool, show_kind: bool, h2: bool, whose: &str) -> Markup {
    html! { ul class=(if cards { "rows cards" } else { "rows" }) data-rows { @for p in list { (project_row(p, Row { tags: tags.get(&p.id), known, show_kind, h2, whose, action: None })) } } }
}

pub fn copy(text: &str) -> Markup { html! { span.copy { code { (text) } button.btn.small type="button" data-copy=(text) { (i("copy")) span aria-live="polite" { "Copy" } } } } }
#[inline(never)]
pub fn field(label: &str, id: &str, hint: &str, control: Markup) -> Markup {
    html! { div.field { label for=(id) { (label) } @if !hint.is_empty() { p.hint id={ (id) "-h" } { (hint) } } (control) } }
}
pub fn notice(kind: &str, body: Markup) -> Markup { html! { div class={ "notice notice-" (kind) } role=(if kind == "bad" { "alert" } else { "status" }) { (body) } } }
/// A dropdown. It is a plain select until app.js puts the site's own menu on it, so it works either way.
#[inline(never)]
pub fn select<'a>(id: &str, name: &str, options: impl IntoIterator<Item = (&'a str, &'a str)>, on: &str) -> Markup {
    html! { span.pick { select id=(id) name=(name) { @for (v, l) in options { option value=(v) selected[v == on] { (l) } } } } }
}
pub fn check(name: &str, value: &str, on: bool, body: Markup) -> Markup { html! { label.check { input type="checkbox" name=(name) value=(value) checked[on]; (body) } } }
pub fn radio(name: &str, value: &str, on: bool, body: Markup) -> Markup { html! { label.check { input type="radio" name=(name) value=(value) checked[on] required; (body) } } }

/// Six by four slots, like the chest you'd open in the game, with real projects in them. Typing in the search next to it
/// lights up the ones that fit (web/chest.js).
#[inline(never)]
pub fn chest(list: &[Project], total: i64) -> Markup {
    let shown = list.len().min(23);
    html! { div.chest data-chest {
        p.chest-name aria-hidden="true" data-say { b { "Chest" } span { (plural(total, "project")) } }
        ul.slots aria-label="Projects in the chest" {
            @for p in &list[..shown] { li { a.slot href=(p.url()) data-project data-name=(p.title) data-about=(p.summary) aria-label=(p.title) { (project_icon(p, Pic::M, true)) } } }
            @for _ in shown..23 { li aria-hidden="true" { span.slot {} } }
            li { a.slot.slot-add href="/new" data-name="Yours" data-about="Put something of your own in here." aria-label="Add your own project" { (icon("plus", 30)) } }
        }
    } }
}
/// What a page shows when there's nothing on it: an empty row of the chest, and what to do about it.
#[inline(never)]
pub fn empty(title: &str, body: Markup) -> Markup { html! { div.empty { (no_slots()) div { h2 { (title) } (body) } } } }
pub fn no_slots() -> Markup { html! { div.slots.slots-none aria-hidden="true" { @for _ in 0..3 { span.slot {} } } } }
/// What the author and the moderators wrote to each other. An author sees "Moderator", not who it was.
#[inline(never)]
pub fn talk(list: &[Message], to: &str, staff: bool) -> Markup {
    html! {
        @if !list.is_empty() { ol.talk { @for m in list { @let own = (m.staff == 1) == staff; li class=[own.then_some("own")] {
            p.talk-by { b { @if m.staff == 1 && !staff { "Moderator" } @else { (m.name.as_deref().unwrap_or("Someone who left")) } } @if m.staff == 1 && staff { " (moderator)" } " " time datetime=(iso(m.created_at)) { (ago(m.created_at)) } }
            p.talk-text { (m.body) }
        } } } }
        form.stack method="post" action=(to) { (field(if staff { "Write to the author" } else { "Write to the moderators" }, "say", "", html! { textarea id="say" name="body" rows="3" required maxlength="2000" {} })) button.btn type="submit" { "Send" } }
    }
}
/// A small card: the picture, the name and when it changed.
#[inline(never)]
pub fn mini(p: &Project) -> Markup { html! { li.mini { (project_icon(p, Pic::M, false)) div { a.cover href=(p.url()) data-project { (p.title) } p { (ago(p.updated_at)) } } } } }
#[inline(never)]
pub fn dialog(id: &str, title: &str, body: Markup) -> Markup {
    html! { dialog id=(id) aria-labelledby={ (id) "-t" } {
        div.dialog-head { h2 id={ (id) "-t" } { (title) } form method="dialog" { button.btn.square.ghost type="submit" aria-label="Close" { (i("close")) } } }
        (body)
    } }
}
#[inline(never)]
pub fn page_head(ic: &str, title: &str, lead: Markup, end: Markup) -> Markup {
    html! { div.page-head { div.wrap { (icon(ic, 70)) div { h1 { (title) } p { (lead) } } (end) } } }
}
#[inline(never)]
pub fn search_box(id: &str, placeholder: &str) -> Markup {
    html! { div.suggest-wrap data-suggest {
        input id=(id) name="q" type="search" placeholder=(placeholder) autocomplete="off" role="combobox" aria-expanded="false" aria-autocomplete="list" aria-controls={ (id) "-list" };
        div.suggest id={ (id) "-list" } role="listbox" aria-label="Matching projects" hidden {}
    } }
}

/// Who is looking, and from where.
#[derive(Clone, Default)]
pub struct Look { pub user: Option<User>, pub theme: String, pub base: String, pub sitekey: String, pub css: &'static str, pub js: &'static str, pub stats: Option<Stats>,
    /// A line from the admins on every page, and "info" or "warn".
    pub banner: String, pub banner_tone: String }
/// Umami, which counts visits without cookies.
#[derive(Clone)]
pub struct Stats { pub script: String, pub id: String, pub origin: String }
#[derive(Default)]
pub struct Meta<'a> {
    pub title: &'a str, pub about: &'a str, pub path: &'a str, pub image: Option<String>, pub hidden: bool, pub notice: &'a str, pub error: &'a str, pub current: &'a str, pub home: bool, pub turnstile: bool, pub secret: bool,
    pub feed: Option<String>, pub data: Option<String>,
    /// What Open Graph calls the page: "website" when empty, or "profile".
    pub og: &'a str,
    /// Another site this page may ask something, for the security policy.
    pub asks: &'a str,
}

const NAV: [(&str, &str, &str); 7] = [
    ("plugin", "/plugins", "Plugins"), ("mod", "/mods", "Mods"), ("resourcepack", "/resource-packs", "Resource packs"), ("datapack", "/datapacks", "Datapacks"), ("shader", "/shaders", "Shaders"), ("modpack", "/modpacks", "Modpacks"),
    ("connect", "/connect", "Connect AI"),
];

#[inline(never)]
pub fn layout(l: &Look, m: Meta, body: Markup) -> String {
    let user = l.user.as_ref();
    let current = |k| (m.current == k).then_some("page");
    html! {
        (DOCTYPE)
        html lang="en" data-theme=[(l.theme != "auto").then_some(&l.theme)] {
            head {
                meta charset="utf-8"; meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content";
                title { @if m.title == "Fetch" { "Fetch: free Minecraft plugins, mods, packs and shaders" } @else { (m.title) " on Fetch" } }
                meta name="description" content=(if m.about.is_empty() { "Free Minecraft plugins, mods, resource packs, datapacks and shaders. Search by version and loader, and see where AI was used." } else { m.about });
                // A page is only offered to search engines when it says where it lives. Private pages, filtered lists and errors don't.
                @if m.hidden || m.path.is_empty() { meta name="robots" content="noindex"; } @else { meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1"; }
                @if !m.path.is_empty() { link rel="canonical" href={ (l.base) (m.path) }; meta property="og:url" content={ (l.base) (m.path) }; }
                meta property="og:type" content=(if m.og.is_empty() { "website" } else { m.og }); meta property="og:locale" content="en_US";
                meta property="og:title" content=(m.title); meta property="og:site_name" content="Fetch"; meta name="twitter:title" content=(m.title);
                @if !m.about.is_empty() { meta property="og:description" content=(m.about); meta name="twitter:description" content=(m.about); }
                meta property="og:image" content={ (l.base) (m.image.as_deref().unwrap_or("/img/og.jpg")) }; meta name="twitter:card" content=(if m.image.is_some() { "summary" } else { "summary_large_image" });
                meta name="theme-color" content="#0e1430"; meta name="color-scheme" content="light dark";
                link rel="icon" href="/favicon.svg" type="image/svg+xml"; link rel="search" type="application/opensearchdescription+xml" title="Fetch" href="/opensearch.xml";
                @if let Some(f) = &m.feed { link rel="alternate" type="application/atom+xml" title="New versions" href=(f); }
                link rel="preload" href="/fonts/gabarito-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin;
                link rel="preload" href="/fonts/atkinson-hyperlegible-next-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin;
                link rel="stylesheet" href=(l.css);
                script type="module" src=(l.js) {}
                @if m.turnstile { script src="https://challenges.cloudflare.com/turnstile/v0/api.js" async defer {} }
                @if let Some(s) = l.stats.as_ref().filter(|_| !m.turnstile && !m.secret) { script defer src=(s.script) data-website-id=(s.id) data-exclude-search="true" data-exclude-hash="true" data-before-send="countable" {} }
                @if let Some(d) = &m.data { script type="application/ld+json" { (PreEscaped(d.replace('<', "\\u003c"))) } }
            }
            body class=[m.home.then_some("is-home")] data-user=[user.map(|u| &u.username)] {
                a.skip href="#main" { "Skip to content" }
                div.loadbar aria-hidden="true" {}
                header.top { div.wrap.top-in {
                    a.logo href="/" { (ball(28)) "Fetch" }
                    nav.top-nav aria-label="Main" { @for (k, href, label) in NAV { a href=(href) aria-current=[current(k)] { (label) } } }
                    @if !m.home { form.top-search action="/search" role="search" { label.sr for="tq" { "Search every project" } (i("search")) (search_box("tq", "Search")) kbd aria-hidden="true" { "/" } } }
                    div.top-end {
                        @if !m.home { button.btn.ghost.square.find type="button" data-palette aria-label="Search" { (i("search")) } }
                        button.btn.ghost.square.wide-only type="button" data-theme-toggle aria-label="Switch between light and dark" { (i("moon")) }
                        @if let Some(u) = user {
                            a.btn.ghost.square.bell href="/notifications" aria-label=(if u.unseen > 0 { format!("Notifications, {} new", u.unseen) } else { "Notifications".into() }) { (i("bell")) @if u.unseen > 0 { b { (if u.unseen > 9 { "9+".into() } else { u.unseen.to_string() }) } } }
                            details.menu {
                                summary aria-label="Your account" { (avatar(&u.username, u.avatar_key.as_deref(), Pic::S)) }
                                div.menu-list {
                                    p { (u.username) }
                                    a href="/new" { (i("plus")) "New project" } a href="/manage" { (i("chart")) "Your projects" } a href="/lists" { (i("save")) "Your lists" } a href="/following" { (i("heart")) "Following" }
                                    a href="/check" { (i("shield")) "Check your server" } a href={ "/user/" (u.username) } { (i("user")) "Your profile" } a href="/settings" { (i("gear")) "Settings" }
                                    @if u.is_mod() { a href="/admin" { (i("admin")) "Admin" } }
                                    form method="post" action="/logout" data-hard { button type="submit" { (i("right")) "Log out" } }
                                }
                            }
                        } @else { a.btn.ghost.small.wide-only href="/login" data-hard { "Log in" } a.btn.small.ball-btn.wide-only href="/signup" data-hard { "Sign up" } }
                        button.btn.ghost.square.burger type="button" data-dialog="nav" aria-label="Open the menu" { (i("menu")) }
                    }
                } }
                (dialog("nav", "Menu", html! { nav.sheet aria-label="Menu" {
                    @for (k, href, label) in NAV { a href=(href) aria-current=[current(k)] { (i(if k == "connect" { "link" } else { k })) (label) } }
                    a href="/check" { (i("shield")) "Check your server" }
                    @if user.is_some() { a href="/new" { (i("plus")) "New project" } } @else { a href="/login" data-hard { (i("user")) "Log in" } a href="/signup" data-hard { (i("plus")) "Sign up" } }
                    button type="button" data-theme-toggle { (i("moon")) "Light or dark" }
                } }))
                @if !l.banner.is_empty() { div class={ "site-notice tone-" (l.banner_tone) } role="status" { div.wrap { (i(if l.banner_tone == "warn" { "bell" } else { "flag" })) p { (l.banner) } } } }
                main id="main" tabindex="-1" {
                    @if !m.error.is_empty() { div.wrap.flash { (notice("bad", html! { (m.error) })) } } @else if !m.notice.is_empty() { div.wrap.flash data-flash { (notice("good", html! { (m.notice) })) } }
                    (body)
                }
                footer.bottom { div.wrap.bottom-in {
                    a.logo href="/" { (ball(42)) "Fetch" }
                    nav.foot aria-label="Footer" {
                        div { h2 { "Find" } ul { @for k in KINDS { li { a href=(k.path()) { (k.many()) } } } } }
                        div { h2 { "Publish" } ul { li { a href="/new" { "Start a project" } } li { a href="/import" { "Import from GitHub" } } li { a href="/connect" { "Connect your AI" } } li { a href="/api" { "API" } } } }
                        div { h2 { "Fetch" } ul { li { a href="/check" { "Check your server" } } li { a href="/rules" { "Rules" } } li { a href="/privacy" { "Privacy" } } li { a href="https://github.com/rexsystems/fetch" { "Source code" } } } }
                    }
                    p.legal { "Made by " a href="https://rexsystems.me" { "RexSystems" } ". Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." }
                } }
                (symbols(&["check", "close", "search", "left", "right", "link", "list"]))
            }
        }
    }.into_string()
}
