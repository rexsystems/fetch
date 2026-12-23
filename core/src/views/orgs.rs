//! Organizations, and the page that checks a server's folder.
use super::icons::{i, icon};
use super::ui::*;
use crate::model::*;
use maud::{Markup, html};

/// Someone's organizations, in Settings.
#[inline(never)]
pub fn list(orgs: &[Org]) -> Markup {
    html! { ul.plain { @for o in orgs.iter().filter(|o| o.accepted == 1) { li { (avatar(&o.username, o.avatar_key.as_deref(), Pic::S)) div { a.strong href={ "/user/" (o.username) } { (o.username) }
        p.muted { (if o.boss() { "You own it" } else { "You're a member" }) ". " (o.projects) (if o.projects == 1 { " public project, " } else { " public projects, " }) (o.members) (if o.members == 1 { " person" } else { " people" }) } } a.btn href={ "/org/" (o.username) } { "Open" } } } } }
}

#[inline(never)]
pub fn edit(o: &Org, people: &[Member], me: &User) -> Markup {
    let at = format!("/org/{}", o.username);
    let boss = o.boss();
    html! {
        div.page-head.settings-head { div.wrap { (avatar(&o.username, o.avatar_key.as_deref(), Pic::M)) div { h1 { (o.username) } p { "Organization with " (o.members) (if o.members == 1 { " person" } else { " people" }) } } a.btn href={ "/user/" (o.username) } { "See its page" } } }
        div.wrap.sets {
            p { a.back href="/settings/orgs" { (icon("left", 10)) "Your organizations" } }
            @if boss { section.set id="about" { div.set-about { h2 { "About" } p { "Shown on its page and next to its projects." } } div.paper {
                div.drop.drop-round data-upload={ (at) "/picture" } data-accept="image/*" { (avatar(&o.username, o.avatar_key.as_deref(), Pic::L)) div { span { "Change picture" } p.hint { "Square looks best. Up to 4 MB." } } }
                form.stack method="post" action=(at) { (field("About", "bio", "", html! { textarea id="bio" name="bio" rows="2" maxlength="160" placeholder="What do you make together?" data-count { (o.bio) } })) button.btn.primary type="submit" { "Save" } }
            } } }
            section.set id="people" { div.set-about { h2 { "People" } p { "Everyone here can edit its projects and publish versions. Owners can also delete projects, move them and change who's in." } } div.paper {
                ul.plain { @for x in people { li { (avatar(&x.username, x.avatar_key.as_deref(), Pic::S)) div { strong { (x.username) } p.muted { (if x.accepted == 0 { "Hasn't answered yet" } else if x.role == "owner" { "Owner" } else { "Member" }) } }
                    @if boss && x.user_id != me.id { div.buttons {
                        @if x.accepted == 1 { form method="post" action={ (at) "/role" } { input type="hidden" name="user" value=(x.user_id); button.btn name="role" value=(if x.role == "owner" { "member" } else { "owner" }) type="submit" { (if x.role == "owner" { "Make member" } else { "Make owner" }) } } }
                        form method="post" action={ (at) "/remove" } data-gone="li" { input type="hidden" name="user" value=(x.user_id); button.btn type="submit" { "Remove" } }
                    } }
                    @else if x.user_id == me.id { form method="post" action={ (at) "/remove" } data-confirm={ "Leave " (o.username) "? Its projects stay with it." } { input type="hidden" name="user" value=(x.user_id); button.btn type="submit" { "Leave" } } } } } }
                @if boss { form.inline method="post" action={ (at) "/invite" } { input name="username" aria-label="Username to invite" placeholder="Their username" required maxlength="24" autocomplete="off" autocapitalize="none"; button.btn type="submit" { "Invite" } } }
            } }
            section.set id="projects" { div.set-about { h2 { "Projects" } p { "A project keeps its address, downloads and followers when it moves." } } div.paper { p { "Pick projects on " a href="/manage" { "Your projects" } ", then choose \"Move to " (o.username) "\". New ones can start here too." } a.btn href={ "/new?org=" (o.id) } { (i("plus")) "New project" } } }
            @if boss { section.set id="remove" { div.set-about { h2 { "Delete it" } p { "It has to be empty first, so no project is lost by accident." } } div.paper { form method="post" action={ (at) "/delete" } data-confirm={ "Delete " (o.username) "? The name becomes free for anyone." } { button.btn.bad type="submit" { "Delete organization" } } } } }
        }
    }
}

/// What someone can run, and every loader whose files work on it.
const RUNS: &[(&str, &str)] = &[("paper,purpur,spigot,bukkit", "Paper or Purpur"), ("folia", "Folia"), ("spigot,bukkit", "Spigot"), ("velocity", "Velocity"), ("bungeecord,waterfall", "BungeeCord or Waterfall"), ("fabric", "Fabric"), ("quilt,fabric", "Quilt"), ("neoforge", "NeoForge"), ("forge", "Forge")];

/// The work happens in web/check.js. Files are read in the browser and never sent.
#[inline(never)]
pub fn check_page(known: &[String]) -> Markup {
    html! {
        (page_head("shield", "What's outdated on your server?", html! { "Give us your plugins or mods folder and see what has a newer version." }, html! {}))
        div.wrap.checker data-check {
            div.panel.check-form {
                div.stack { (field("Your server runs", "runs", "", select("runs", "runs", RUNS.iter().copied(), RUNS[0].0))) (field("Minecraft version", "game", "", select("game", "game", known.iter().map(|v| (&v[..], &v[..])), ""))) }
                (check("modrinth", "1", true, html! { span { "Look on Modrinth too" } }))
                div.drop.drop-wide data-check-drop { (i("file")) span { "Drop the folder here" } }
                div.buttons { button.btn.primary type="button" data-check-pick="folder" { "Choose a folder" } button.btn type="button" data-check-pick="files" { "Choose files" } }
                p.hint { "Your files stay on your computer. Your browser works out a fingerprint of each one, and only that is looked up." }
                noscript { p { "This page needs JavaScript, because the files are read in your browser." } }
            }
            div data-check-out aria-live="polite" { (empty("Your list shows up here", html! { p { "What has a newer version comes first, with a link to it. Then what has nothing for your Minecraft version yet, and what we couldn't find." } })) }
        }
    }
}
