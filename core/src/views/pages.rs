//! Pages for finding things.
use super::icons::{i, icon};
use super::ui::*;
use crate::catalog::*;
use crate::model::*;
use crate::util::*;
use maud::{Markup, html};
use std::collections::BTreeMap;

pub struct Home<'a> { pub lead: Option<&'a Project>, pub download: Option<&'a Version>, pub fresh: &'a [Project], pub popular: &'a [Project], pub chest: &'a [Project], pub trending: &'a [Project], pub tags: &'a TagMap, pub known: &'a [String], pub counts: &'a [Counted], pub signed_in: bool, pub base: &'a str }

#[inline(never)]
pub fn home(h: Home) -> Markup {
    let kinds: Vec<(Kind, i64)> = KINDS.iter().map(|k| (*k, h.counts.iter().filter(|c| c.kind == *k && c.value.is_empty()).map(|c| c.n).sum())).collect();
    let cats: Vec<&Counted> = h.counts.iter().filter(|c| !c.value.is_empty()).take(18).collect();
    html! {
        section.hero {
            div.wrap.hero-in {
                div.hero-copy {
                    h1 { "What should we fetch?" }
                    p { "Free plugins, mods, packs and shaders for Minecraft. Every one says if AI helped make it." }
                    form.big-search action="/search" role="search" {
                        label.sr for="q" { "Search every project" }
                        (i("search")) (search_box("q", "homes, crates, death graves"))
                        button type="submit" { "Search" }
                    }
                    @if cats.len() > 1 { ul.quick aria-label="Popular categories" { @for c in cats.iter().take(4) { li { a href={ (c.kind.path()) "?c=" (c.value) } { (icon(&c.value, 20)) (c.kind.category(&c.value).unwrap_or(&c.value)) } } } } }
                }
                (chest(h.chest, kinds.iter().map(|k| k.1).sum()))
            }
        }
        @if let Some(p) = h.lead {
            section.wrap.kinds aria-label="Kinds of project" { ul { @for (k, n) in &kinds { li { a href=(k.path()) { (icon(k.id(), 40)) span { b { (k.many()) } (if *n == 0 { "Be the first".into() } else { plural(*n, "project") }) } } } } } }
            section.wrap.lead {
                div.lead-main { (art(p, true)) (project_icon(p, Pic::Xl, true))
                    div.lead-text {
                        h2 { a href=(p.url()) data-project { (p.title) } }
                        p.lead-sum { (p.summary) }
                        (works(h.tags.get(&p.id), h.known, 3))
                        (stats(p))
                        div.buttons { @if let Some(v) = h.download { a.btn.primary.big href=(v.dl()) download data-dl { (i("down")) "Download " (if v.number.len() > 14 { "it" } else { &v.number }) } } a.btn.big href=(p.url()) data-project { "Read about it" } }
                    }
                }
                div.lead-side {
                    div.head-row { h2 { "Just updated" } a href="/search?sort=updated" { "All updates" } }
                    ul.minis { @for p in h.fresh { (mini(p)) } }
                }
            }
            @if h.trending.len() >= 4 { section.wrap.band { div.head-row { h2 { "Picking up this week" } a href="/search?sort=trending" { "All trending" } } (rows(h.trending, h.tags, h.known, true, true, false, "")) } }
            section.wall { div.wrap {
                div.head-row { h2 { "What does your server need?" } a.btn href="/check" { (i("shield")) "Check what's outdated" } }
                ul { @for c in &cats { li { a href={ (c.kind.path()) "?c=" (c.value) } { (icon(&c.value, 40)) span { (c.kind.category(&c.value).unwrap_or(&c.value)) } b { (c.n) span.sr { (if c.n == 1 { " project" } else { " projects" }) } } } } } }
            } }
            section.wrap.band { div.head-row { h2 { (if h.popular.first().is_some_and(|p| p.downloads > 0) { "Most downloaded" } else { "More on the shelf" }) } a href="/search?sort=downloads" { "All projects" } } (rows(h.popular, h.tags, h.known, true, true, false, "")) }
        } @else {
            section.wrap.band { (empty("Nothing to fetch yet", html! { p { "The first project on here could be yours." } a.btn.primary href=(if h.signed_in { "/new" } else { "/signup" }) data-hard { (if h.signed_in { "Create a project" } else { "Sign up and publish" }) } })) }
        }
        section.ai-band { div.wrap.ai-in {
            div {
                h2 { "Your AI does the paperwork. You press publish." }
                p { "Fetch speaks MCP, so Claude and other assistants can set up a project for you: the page, the version, the file. Everything lands as a private draft." }
                (copy(&format!("{}/mcp", h.base)))
                a.btn href="/connect" { "How to connect it" }
            }
            figure {
                blockquote { "Put my newest GitHub release on Fetch." }
                ol {
                    @for (t, d) in [("create_project", "writes the page from your README"), ("create_version", "fills in the versions it runs on"), ("attach_from_github", "copies the file and checks it"), ("check_draft", "lists what's missing")] { li { code { (t) } span { (d) } } }
                    li.you { strong { "You" } span { "read it, then publish or throw it away" } }
                }
                figcaption { "What one request turns into, tool by tool." }
            }
        } }
        section.wrap.band.checks {
            h2 { "Every file gets checked first" }
            dl.check-cards {
                @for (ic, t, d) in [("close", "Known malware", "Blocked. It can't be published at all."), ("shield", "Risky code", "Starting programs, loading outside code, fixed webhooks. A moderator reads it before anyone can download it."),
                    ("user", "A new author", "The first project is always read by a person."), ("check", "Clean file, known author", "Goes public right away.")] { div { dt { (icon(ic, 30)) (t) } dd { (d) } } }
            }
            p { "It catches a lot, not everything. " a.go href="/rules#checks" { "What it looks for" } }
        }
    }
}

// ---------------------------------------------------------------- search

/// A page for one category or one loader of a kind, like "Economy plugins" or "Mods for Fabric". Search engines get these as pages of their own.
pub struct Focus { pub heading: String, pub title: String, pub about: String, pub path: String }
pub fn focus(s: &Search) -> Option<Focus> {
    let k = s.kind.filter(|_| !s.typed)?;
    let plain = s.q.is_empty() && s.games.is_empty() && s.license.is_empty() && s.ai.is_empty() && s.side.is_empty() && s.sort.is_empty() && s.page <= 1 && s.without.is_empty() && s.updated.is_empty() && !s.stable && !s.source;
    if !plain || s.categories.len() + s.loaders.len() != 1 { return None }
    let noun = k.many().to_lowercase();
    let (heading, key, id) = if let Some(c) = s.categories.first() {
        let label = k.category(c)?;
        (if k == Kind::Shader { format!("Shaders: {}", label.to_lowercase()) } else { format!("{label} {noun}") }, "c", c)
    } else {
        let l = s.loaders.first()?;
        if !k.loaders().contains(&l.as_str()) { return None }
        (format!("{} for {}", k.many(), loader(l)), "l", l)
    };
    let title = if heading.starts_with(k.many()) { format!("Minecraft {}{}", noun, &heading[k.many().len()..]) } else { format!("Minecraft {}", heading.to_lowercase()) };
    let about = format!("Free {title}, with the Minecraft versions each one runs on and whether AI was used. Download in one click, or check your server for updates.");
    Some(Focus { path: format!("{}?{key}={}", k.path(), enc(id)), heading, title, about })
}

/// The address of this search with something changed.
#[inline(never)]
pub fn query(s: &Search, page: i64) -> String {
    let mut out = String::from("?");
    let mut add = |k: &str, v: &str| if !v.is_empty() { if out.len() > 1 { out.push('&') } out += k; out.push('='); out += &enc(v) };
    add("q", &s.q);
    if s.typed { if let Some(k) = s.kind { add("type", k.id()) } }
    for (k, list) in [("c", &s.categories), ("l", &s.loaders), ("v", &s.games)] { for v in list { add(k, v) } }
    for v in &s.without { add("nc", v) }
    add("license", &s.license);
    add("ai", &s.ai);
    add("side", &s.side);
    add("updated", &s.updated);
    if s.stable { add("stable", "1") }
    if s.source { add("source", "1") }
    if s.sort != "relevance" { add("sort", &s.sort) }
    if page > 1 { add("page", &page.to_string()) }
    out
}

/// A count next to a choice. Nothing while the counts aren't known, so a page without them looks as it did.
fn tally(f: &BTreeMap<String, i64>, v: &str, shown: bool) -> Markup {
    html! { @if shown { span.n { (thousands(f.get(v).copied().unwrap_or(0))) } } }
}

#[inline(never)]
pub fn discover(s: &Search, hits: &Hits, tags: &TagMap, known: &[String], cards: bool) -> Markup {
    let at = if s.typed { "/search" } else { s.kind.map_or("/search", |k| k.path()) };
    let noun = s.kind.map_or("projects".into(), |k| k.many().to_lowercase());
    let without = |f: fn(&mut Search) -> &mut Vec<String>, v: &str| { let mut n = s.clone(); f(&mut n).retain(|x| x != v); query(&n, 1) };
    let untyped = || { let mut n = s.clone(); n.kind = None; n.typed = false; n.categories.clear(); n.without.clear(); n.loaders.clear(); n.side.clear(); query(&n, 1) };
    let clear = |f: fn(&mut Search) -> &mut String| { let mut n = s.clone(); f(&mut n).clear(); query(&n, 1) };
    let off = |f: fn(&mut Search) -> &mut bool| { let mut n = s.clone(); *f(&mut n) = false; query(&n, 1) };
    let cat = |c: &str| -> String { s.kind.and_then(|k| k.category(c)).unwrap_or(c).into() };
    let mut chips: Vec<(String, String)> = vec![];
    if !s.q.is_empty() { chips.push((format!("\"{}\"", s.q), clear(|n| &mut n.q))) }
    if let Some(k) = s.kind.filter(|_| s.typed) { chips.push((k.many().into(), untyped())) }
    for c in &s.categories { chips.push((cat(c), without(|n| &mut n.categories, c))) }
    for c in s.without.iter().filter(|c| !s.categories.contains(c)) { chips.push((format!("Not {}", cat(c).to_lowercase()), without(|n| &mut n.without, c))) }
    for l in &s.loaders { chips.push((loader(l).into(), without(|n| &mut n.loaders, l))) }
    for g in &s.games { chips.push((g.clone(), without(|n| &mut n.games, g))) }
    if !s.license.is_empty() { chips.push((license(&s.license).into(), clear(|n| &mut n.license))) }
    if let Some(a) = AI_FILTERS.iter().find(|a| a.0 == s.ai) { chips.push((a.1.into(), clear(|n| &mut n.ai))) }
    if let Some(a) = SIDE_FILTERS.iter().find(|a| a.0 == s.side) { chips.push((a.1.into(), clear(|n| &mut n.side))) }
    if let Some(u) = UPDATED_FILTERS.iter().find(|u| u.0 == s.updated) { chips.push((format!("Updated in the {}", u.1.to_lowercase()), clear(|n| &mut n.updated))) }
    if s.stable { chips.push(("Stable release".into(), off(|n| &mut n.stable))) }
    if s.source { chips.push(("Open source".into(), off(|n| &mut n.source))) }
    let loaders = s.kind.map(|k| k.loaders().to_vec()).unwrap_or_default();
    let ai_options = std::iter::once(("", "Show everything")).chain(AI_FILTERS.iter().copied());
    let f = &hits.facets;
    let counted = !f.is_empty();
    // Versions that have something first; the rest, and the ones nothing is made for yet, behind "More versions".
    let (first, rest): (Vec<&String>, Vec<&String>) = if counted {
        let mut first: Vec<&String> = known.iter().filter(|v| s.games.contains(v) || f.game.get(*v).is_some_and(|n| *n > 0)).take(8).collect();
        if first.is_empty() { first = known.iter().take(8).collect() }
        let rest = known.iter().filter(|v| !first.contains(v)).collect();
        (first, rest)
    } else { (known.iter().take(8).collect(), known.iter().skip(8).collect()) };
    let mut licenses: Vec<(String, String)> = vec![(String::new(), "Any license".into())];
    licenses.extend(LICENSES.iter().filter(|(v, _)| !counted || *v == s.license || f.license.get(*v).is_some_and(|n| *n > 0)).map(|(v, l)| (v.to_string(), if counted { format!("{l} ({})", thousands(f.license.get(*v).copied().unwrap_or(0))) } else { l.to_string() })));
    let vrow = |v: &String| html! { label.check.vrow.none[counted && !s.games.contains(v) && f.game.get(v).copied().unwrap_or(0) == 0] data-v=(v) { input type="checkbox" name="v" value=(v) checked[s.games.contains(v)]; span { (v) } (tally(&f.game, v, counted)) } };
    html! { form action=(at) data-filters {
        @if let Some(k) = s.kind.filter(|_| !s.typed) { @let f = focus(s); (page_head(k.id(), f.as_ref().map_or(k.many(), |f| &f.heading), html! { (k.about()) }, html! { @if k.is_jar() { a.btn href="/check" { (i("shield")) "Check your server" } } })) } @else {
            div.page-head { div.wrap { div { h1 { @if s.q.is_empty() { "Every project" } @else { "Results for \"" (s.q) "\"" } } p { "Plugins, mods, packs and shaders in one list." } } } }
        }
        div.wrap.discover {
            details.filters {
                summary.btn { (i("filter")) "Filters" @if !chips.is_empty() { " (" (chips.len()) ")" } }
                div.filters-in {
                    @if !chips.is_empty() { div.filters-top { span { (chips.len()) " in use" } a href=(at) { "Clear all" } } }
                    @if s.kind.is_none() || s.typed { fieldset { legend { "Type" }
                        label.check { input type="radio" name="type" value="" checked[s.kind.is_none()]; span { "Everything" } (tally(&f.kind, "", false)) }
                        @for k in KINDS { label.check.none[counted && s.kind != Some(k) && f.kind.get(k.id()).copied().unwrap_or(0) == 0] { input type="radio" name="type" value=(k.id()) checked[s.kind == Some(k)]; (i(k.id())) span { (k.many()) } (tally(&f.kind, k.id(), counted)) } }
                    } }
                    @if let Some(k) = s.kind { fieldset.cats { legend { "Category" }
                        @for (v, l) in k.categories() {
                            @let (on, not) = (s.categories.iter().any(|c| c == v), s.without.iter().any(|c| c == v) && !s.categories.iter().any(|c| c == v));
                            @let none = counted && !on && f.category.get(*v).copied().unwrap_or(0) == 0;
                            div.cat.none[none].not[not] {
                                label.check { input type="checkbox" name="c" value=(v) checked[on]; (i(v)) span { (l) } (tally(&f.category, v, counted && !not)) }
                                label.hide data-tip={ "Hide " (l.to_lowercase()) } { input type="checkbox" name="nc" value=(v) checked[not] aria-label={ "Hide " (l.to_lowercase()) }; (icon("not", 14)) }
                            }
                        }
                    } }
                    @if !loaders.is_empty() { fieldset { legend { (if s.kind == Some(Kind::Shader) { "Shader loader" } else { "Runs on" }) } @for l in &loaders { @let on = s.loaders.iter().any(|x| x == l); label.check.none[counted && !on && f.loader.get(*l).copied().unwrap_or(0) == 0] { input type="checkbox" name="l" value=(l) checked[on]; span { (loader(l)) } (tally(&f.loader, l, counted)) } } } }
                    @if s.kind == Some(Kind::Mod) { fieldset { legend { "Who installs it" } @for (v, l) in std::iter::once(("", "Doesn't matter")).chain(SIDE_FILTERS.iter().copied()) { label.check { input type="radio" name="side" value=(v) checked[s.side == v]; span { (l) } } } } }
                    fieldset.versions-pick data-versions { legend { "Minecraft version" }
                        div.vfind { label.sr for="vfind" { "Find a Minecraft version" } (i("search")) input id="vfind" type="search" placeholder="Find a version" autocomplete="off" inputmode="decimal" data-vfind; }
                        div.vlist { @for v in &first { (vrow(v)) } }
                        @if !rest.is_empty() { details.vmore open[rest.iter().any(|v| s.games.contains(v))] { summary { "More versions" } div.scroll.vlist { @for v in &rest { (vrow(v)) } } } }
                        p.vnone hidden { "No version like that." }
                    }
                    fieldset { legend { "Last updated" } @for (v, l) in std::iter::once(("", "Any time")).chain(UPDATED_FILTERS.iter().map(|u| (u.0, u.1))) { label.check { input type="radio" name="updated" value=(v) checked[s.updated == v]; span { (l) } } } }
                    fieldset { legend { "Only show" }
                        (check("stable", "1", s.stable, html! { span { "Has a stable release" } }))
                        (check("source", "1", s.source, html! { span { "Open source" } }))
                    }
                    div.field { label for="flicense" { "License" } (select("flicense", "license", licenses.iter().map(|(v, l)| (v.as_str(), l.as_str())), &s.license)) }
                    fieldset { legend { "AI" } @for (v, l) in ai_options { label.check { input type="radio" name="ai" value=(v) checked[s.ai == v]; span { (l) } } } }
                    noscript { button.btn.primary type="submit" { "Apply filters" } }
                }
            }
            section aria-label="Results" data-results {
                div.searchbar { label.sr for="q" { "Search " (noun) } (i("search")) input id="q" name="q" type="search" value=(s.q) placeholder={ "Search " (noun) } autocomplete="off"; button.btn.primary type="submit" { "Search" } }
                @if !chips.is_empty() { ul.chips aria-label="Filters in use" { @for (label, href) in &chips { li { a href={ (at) (href) } aria-label={ "Remove " (label) } { (label) (icon("close", 10)) } } } li { a.clear href=(at) { "Clear all" } } } }
                div.listhead {
                    p role="status" { (thousands(hits.total)) " " (if hits.total == 1 { "project" } else { &noun }) }
                    div { label for="sort" { "Sort by" } (select("sort", "sort", SORTS.iter().copied(), if s.sort.is_empty() { "relevance" } else { &s.sort }))
                        span.view role="group" aria-label="View" { @for (v, l, ic) in [("cards", "Cards", "grid"), ("list", "List", "list")] { button.btn.square type="button" data-view=(v) aria-pressed=(if (v == "cards") == cards { "true" } else { "false" }) aria-label=(l) data-tip=(l) { (i(ic)) } } } }
                }
                @if !hits.list.is_empty() { (rows(&hits.list, tags, known, cards, s.kind.is_none(), true, "")) }
                @else if !chips.is_empty() { (empty("Nothing matches", html! { p { "No " (noun) " match all of that. Take off a filter, or try a shorter word." } a.btn href=(at) { "Clear all filters" } })) }
                @else { (empty(&format!("No {noun} yet"), html! { p { "Got one? Publish it here, or let your AI build a first draft with you." } div.buttons { a.btn.primary href=(s.kind.map_or("/new".into(), |k| format!("/new?type={}", k.id()))) { "Create a project" } a.btn href="/connect" { "Connect your AI" } } })) }
                (pager(hits.page, hits.pages, |n| format!("{at}{}", query(s, n))))
            }
        }
    } }
}

#[inline(never)]
pub fn pager(page: i64, pages: i64, href: impl Fn(i64) -> String) -> Markup {
    html! { @if pages > 1 { nav.pager aria-label="Pages" { div.hotbar {
        @if page > 1 { a href=(href(page - 1)) rel="prev" aria-label="Previous page" { (i("left")) } }
        @for n in nearby(page, pages) { @if n == 0 { span aria-hidden="true" { "..." } } @else { a href=(href(n)) aria-label={ "Page " (n) } aria-current=[(n == page).then_some("page")] { (n) } } }
        @if page < pages { a href=(href(page + 1)) rel="next" aria-label="Next page" { (i("right")) } }
    } } } }
}

// ---------------------------------------------------------------- people and lists

#[inline(never)]
pub fn collection_links(lists: &[Collection]) -> Markup {
    html! { ul.lists { @for c in lists { li { a href={ "/list/" (c.id) } { (icon("save", 30)) span { b { (c.name) } (plural(c.items, "project")) (if c.public == 1 { "" } else { ", only you can see it" }) } } } } } }
}

#[inline(never)]
pub fn user_page(who: &User, projects: &[Project], lists: &[Collection], tags: &TagMap, known: &[String], people: &[Member], orgs: &[Org], me: bool) -> Markup {
    let d = projects.iter().map(|p| p.downloads).sum::<i64>();
    html! {
        div.page-head { div.wrap { (avatar(&who.username, who.avatar_key.as_deref(), Pic::L)) div { h1 { (who.username) } p { @if !who.bio.is_empty() { (who.bio) } @else if me { (if who.org == 1 { "There's nothing written about it yet." } else { "You haven't written a bio yet." }) } @else { (if who.org == 1 { "Started " } else { "Joined " }) (ago(who.created_at)) "." } }
            p.figures { b { (projects.len()) } (if projects.len() == 1 { " project" } else { " projects" }) b { (count(d)) } (if d == 1 { " download" } else { " downloads" }) } } @if me { a.btn href=(if who.org == 1 { format!("/org/{}", who.username) } else { "/settings".into() }) { (if who.org == 1 { "Edit" } else { "Edit profile" }) } } } }
        div.wrap.band {
            @if !people.is_empty() { section { h2 { "People" } ul.faces { @for x in people.iter().filter(|x| x.accepted == 1) { li { a href={ "/user/" (x.username) } { (avatar(&x.username, x.avatar_key.as_deref(), Pic::S)) span { (x.username) } } } } } } }
            @if orgs.iter().any(|o| o.accepted == 1) { section { h2 { "Organizations" } ul.faces { @for x in orgs.iter().filter(|x| x.accepted == 1) { li { a href={ "/user/" (x.username) } { (avatar(&x.username, x.avatar_key.as_deref(), Pic::S)) span { (x.username) } } } } } } }
            @if !lists.is_empty() { section { h2 { "Lists" } (collection_links(lists)) } }
            section { h2 { "Projects" } @if projects.is_empty() { p.muted { "No public projects yet." } } @else { (rows(projects, tags, known, true, true, false, &who.id)) } }
        }
    }
}

#[inline(never)]
pub fn list_page(c: &Collection, projects: &[Project], tags: &TagMap, known: &[String], me: bool) -> Markup {
    html! {
        (page_head("save", &c.name, html! { (if c.about.is_empty() { "A list" } else { &c.about }) " by " a href={ "/user/" (c.owner) } { (c.owner) } (if c.public == 1 { "" } else { ". Only you can see it." }) }, html! { @if me { button.btn type="button" data-dialog="edit-list" { "Edit list" } } }))
        div.wrap.band {
            @if projects.is_empty() { (empty("This list is empty", html! { p { (if me { "Open a project and press the bookmark to add it." } else { "Nothing has been added yet." }) } a.btn href="/plugins" { "Look at plugins" } })) }
            @else { ul.rows.cards data-rows { @for p in projects { (project_row(p, Row { tags: tags.get(&p.id), known, show_kind: true, h2: true, whose: "", action: me.then(|| html! { form method="post" action={ "/list/" (c.id) "/remove" } data-gone="li" { input type="hidden" name="project" value=(p.id); button.btn.small type="submit" { "Take off" } } }) })) } } }
        }
        @if me { (dialog("edit-list", "Edit list", html! {
            form.stack method="post" action={ "/list/" (c.id) } { (field("Name", "ln", "", html! { input id="ln" name="name" required minlength="2" maxlength="60" value=(c.name); })) (field("What it's for", "la", "", html! { textarea id="la" name="about" rows="3" maxlength="300" { (c.about) } })) (check("public", "1", c.public == 1, html! { span { "Anyone can see it" } })) button.btn.primary type="submit" { "Save list" } }
            form method="post" action={ "/list/" (c.id) "/delete" } data-confirm={ "Delete the list \"" (c.name) "\"? The projects in it stay." } { button.btn.bad type="submit" { "Delete list" } }
        })) }
    }
}

#[inline(never)]
pub fn following(projects: &[Project], tags: &TagMap, known: &[String]) -> Markup {
    html! { (page_head("heart", "Following", html! { "You get a notification when one of these has a new version." }, html! {}))
        div.wrap.band { @if projects.is_empty() { (empty("You aren't following anything", html! { p { "Press Follow on a project to hear about new versions." } a.btn href="/plugins" { "Look at plugins" } })) } @else { (rows(projects, tags, known, true, true, true, "")) } } }
}

#[inline(never)]
pub fn lists(lists: &[Collection]) -> Markup {
    html! { (page_head("save", "Your lists", html! { "Keep the plugins for a server together, or share a set with friends." }, html! { button.btn.primary type="button" data-dialog="new-list-d" { (i("plus")) "New list" } }))
        div.wrap.band { @if lists.is_empty() { (empty("No lists yet", html! { p { "Make one here, or press the bookmark on any project." } })) } @else { (collection_links(lists)) } }
        (dialog("new-list-d", "New list", html! { form.stack method="post" action="/lists" { (field("Name", "nl", "", html! { input id="nl" name="name" required minlength="2" maxlength="60" placeholder="For my survival server"; })) (field("What it's for (optional)", "nla", "", html! { textarea id="nla" name="about" rows="3" maxlength="300" {} })) (check("public", "1", true, html! { span { "Anyone can see it" } })) button.btn.primary type="submit" { "Create list" } } }))
    }
}

#[inline(never)]
pub fn notifications(items: &[Note]) -> Markup {
    let ic = |k: &str| match k { "version" => "down", "approved" => "check", "changes" => "flag", "suggestion" => "link", "invite" => "team", "talk" => "chat", "login" => "key", _ => "bell" };
    html! { (page_head("bell", "Notifications", html! { "New versions of what you follow, and news about your own projects." }, html! {}))
        div.wrap.band { @if items.is_empty() { (empty("Nothing new", html! { p { "Follow a few projects and their updates show up here." } a.btn href="/plugins" { "Look at plugins" } })) }
            @else { ul.news { @for n in items { li class=[(n.seen == 0).then_some("fresh")] { a href=(n.url) { (icon(ic(&n.kind), 30)) span { b { (n.title) } (n.body) } time datetime=(iso(n.created_at)) { (ago(n.created_at)) } } } } } } } }
}

#[inline(never)]
pub fn error_page(status: u16, msg: &str) -> Markup {
    let title = match status { 404 => "This slot is empty", 500.. => "Something broke", _ => "That didn't work" };
    html! { div.wrap.band.error-page { div.empty { (no_slots()) div { h1 { (title) } p { (msg) } div.buttons { a.btn.primary href="/" { "Go to the front page" } a.btn href="/search" { "Search instead" } } } } } }
}
