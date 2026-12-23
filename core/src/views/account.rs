//! Logging in, settings and moderation.
use super::icons::{i, icon};
use super::ui::*;
use crate::catalog::*;
use crate::model::*;
use crate::util::*;
use crate::views::manage::findings;
use maud::{Markup, PreEscaped, html};

#[derive(Clone, Copy, PartialEq)] pub enum Auth { Login, Signup, Recover }
impl Auth {
    pub fn title(self) -> &'static str { match self { Auth::Login => "Log in", Auth::Signup => "Sign up", Auth::Recover => "Set a new password" } }
    pub fn id(self) -> &'static str { match self { Auth::Login => "login", Auth::Signup => "signup", Auth::Recover => "recover" } }
}

/// Cloudflare Turnstile: checks that a person is there, usually without asking anything.
fn turnstile(sitekey: &str, action: &str) -> Markup { html! { @if !sitekey.is_empty() { div.cf-turnstile data-sitekey=(sitekey) data-action=(action) data-theme="auto" data-size="flexible" {} } } }
#[inline(never)]
fn secret(id: &str, name: &str, new: bool) -> Markup {
    let bare = matches!(id, "dp" | "tp") || id.starts_with("lp-"); // the ones without a label above them
    html! { span.reveal { input id=(id) name=(name) type="password" aria-label=[bare.then_some("Your password")] placeholder=[bare.then_some("Your password")] required minlength=(if new { "10" } else { "1" }) maxlength="200" autocomplete=(if new { "new-password" } else { "current-password" }); button type="button" data-reveal=(id) aria-pressed="false" { "Show" } } }
}

/// Buttons for the accounts people already have. The mark is ours, the name is theirs.
#[inline(never)]
fn doors(with: &[&str], q: &str) -> Markup {
    html! { @if !with.is_empty() { div.doors { @for id in with { a.btn href={ "/login/" (id) (q) } data-hard { (i(door_icon(id))) "Continue with " (provider(id)) } } } p.or { span { "or" } } } }
}
fn door_icon(id: &str) -> &'static str { if id == "github" { "code" } else { "chat" } }

/// `with` are the other places to log in from, `mails` is on when we can send a new password by email.
#[inline(never)]
pub fn auth(mode: Auth, next: &str, username: &str, sitekey: &str, with: &[&str], mails: bool) -> Markup {
    let q = if next.is_empty() { String::new() } else { format!("?next={}", enc(next)) };
    html! { div.wrap.auth {
        div.auth-form {
            h1 { (mode.title()) }
            @if mode == Auth::Recover { p { "Use the recovery code you got when you signed up. You'll get a new code after this. Two-step login turns off, and accounts you log in with, like GitHub, are disconnected." } } @else { (doors(with, &q)) }
            form.stack method="post" action={ "/" (mode.id()) (q) } data-hard {
                (field("Username", "username", if mode == Auth::Signup { "This is public. 3 to 24 letters, numbers, dashes or underscores." } else { "" }, html! { input id="username" name="username" required autocomplete="username" autocapitalize="none" spellcheck="false" value=(username) minlength="3" maxlength="24"; }))
                @if mode == Auth::Recover { (field("Recovery code", "code", "", html! { input id="code" name="code" required autocomplete="off" autocapitalize="none"; })) }
                (field(if mode == Auth::Recover { "New password" } else { "Password" }, "password", if mode == Auth::Login { "" } else { "At least 10 characters." }, secret("password", "password", mode != Auth::Login)))
                @if mode == Auth::Signup { p.hint { "By signing up you agree to the " a href="/rules" { "rules" } "." } }
                (turnstile(sitekey, mode.id()))
                button.btn.primary type="submit" { (if mode == Auth::Recover { "Save password" } else { mode.title() }) }
            }
            p { @if mode == Auth::Login { a href={ "/signup" (q) } data-hard { "Sign up" } " or " @if mails { a href="/forgot" data-hard { "get a new password" } } @else { a href="/recover" data-hard { "use a recovery code" } } } @else { a href={ "/login" (q) } data-hard { "Log in instead" } } }
        }
        aside.auth-side { h2 { "With an account you can" } ul {
            @for (ic, t) in [("up", "Publish plugins, mods, packs and shaders"), ("link", "Let your AI set up the drafts"), ("bell", "Hear when something you follow is updated"), ("save", "Keep a list for each of your servers"), ("key", "Release from your own scripts with an API key")] { li { (i(ic)) (t) } }
        } }
    } }
}

#[inline(never)]
pub fn second_step(ticket: &str, next: &str) -> Markup {
    html! { div.wrap.slim { h1 { "Enter your code" } p { "Open your authenticator app and type the six digits it shows for Fetch." }
        form.stack method="post" action={ "/login/code?next=" (enc(next)) } data-hard { input type="hidden" name="ticket" value=(ticket); (field("Code", "code", "", html! { input.code id="code" name="code" required inputmode="numeric" autocomplete="one-time-code" pattern="[0-9 ]{6,7}" maxlength="7" autofocus; })) button.btn.primary type="submit" { "Log in" } }
        p { "Lost your phone? " a href="/recover" data-hard { "Use your recovery code" } }
    } }
}

#[inline(never)]
pub fn recovery(code: &str, next: &str) -> Markup {
    html! { div.wrap.slim { h1 { "Save your recovery code" } p { "It gets you back in if you forget your password or lose the account you log in with. We show it once, and nobody can look it up for you later." } (copy(code)) a.btn.primary href=(next) data-hard { "I've saved it" } } }
}

/// The first time someone comes in through another account.
#[inline(never)]
pub fn newcomer(ticket: &str, name: &str, next: &str) -> Markup {
    html! { div.wrap.slim { h1 { "Pick a username" } p { "That's all that's missing. It's public, and it goes next to everything you publish." }
        form.stack method="post" action={ "/signup/finish?next=" (enc(next)) } data-hard { input type="hidden" name="ticket" value=(ticket);
            (field("Username", "username", "3 to 24 letters, numbers, dashes or underscores.", html! { input id="username" name="username" required minlength="3" maxlength="24" autocomplete="username" autocapitalize="none" spellcheck="false" value=(name); }))
            p.hint { "By signing up you agree to the " a href="/rules" { "rules" } "." } button.btn.primary type="submit" { "Create account" } }
        p { "Already have an account here? " a href="/login?next=/settings/security" data-hard { "Log in to it" } " and connect this one under Security." }
    } }
}
#[inline(never)]
pub fn forgot(sitekey: &str, sent: bool) -> Markup {
    html! { div.wrap.slim { @if sent {
        h1 { "Look in your email" } p { "If that account has an email address, there's a link on its way. It works for an hour." } p { "Nothing there? The account may have no address, or the email is in your spam folder. A " a href="/recover" data-hard { "recovery code" } " always works." }
    } @else {
        h1 { "Forgot your password?" } p { "Type your username and we'll send a link to the email address on that account." }
        form.stack method="post" action="/forgot" data-hard { (field("Username", "username", "", html! { input id="username" name="username" required autocomplete="username" autocapitalize="none" spellcheck="false" maxlength="24"; })) (turnstile(sitekey, "forgot")) button.btn.primary type="submit" { "Send me a link" } }
        p { "No email on your account? " a href="/recover" data-hard { "Use your recovery code" } "." }
    } } }
}
/// What a link in an email opens. Pressing the button does it, because mail programs open links by themselves to check them.
#[inline(never)]
pub fn mailed(kind: &str, who: &str) -> Markup {
    html! { div.wrap.slim { @match kind {
        "confirm" => { h1 { "Confirm your email" } p { "Use " strong { (who) } " for your account?" } form method="post" data-hard { button.btn.primary type="submit" { "Yes, that's mine" } } }
        "reset" => { h1 { "Set a new password" } p { "For " strong { (who) } ". Every device gets logged out, and API keys and connected AIs stop working." } form.stack method="post" data-hard { input type="hidden" name="username" autocomplete="username" value=(who); (field("New password", "password", "At least 10 characters.", secret("password", "password", true))) button.btn.primary type="submit" { "Save password" } } }
        "stopped" => { h1 { "You won't get those anymore" } p { "News still shows up on the site, under the bell. You can turn emails back on in " a href="/settings/security" { "Settings" } "." } }
        _ => { h1 { "Turn off emails?" } p { "We'll stop sending you news. An email you ask for yourself, like a new password, still comes." } form method="post" data-hard { button.btn.primary type="submit" { "Turn them off" } } }
    } } }
}

#[inline(never)]
pub fn authorize(app: &str, host: &str, handle: &str, user: &User) -> Markup {
    html! { div.wrap.slim {
        h1 { "Allow " (app) " to use Fetch?" }
        p { "You're logged in as " strong { (user.username) } ". After this you'll go back to " strong { (host) } "." }
        ul.can { @for t in ["Search projects and read your drafts", "Create and edit drafts, and upload files to them", "Suggest changes to your public projects"] { li { (i("check")) (t) } } }
        p { "It can't publish or delete anything. The name above is whatever the app calls itself, so only allow it if you just started this from your own assistant." }
        form.buttons method="post" action="/authorize" data-hard { input type="hidden" name="handle" value=(handle); button.btn.primary name="choice" value="allow" type="submit" { "Allow" } button.btn name="choice" value="deny" type="submit" { "Don't allow" } }
    } }
}

/// The pages of Settings: address, icon, short name for the slot.
pub const TABS: &[(&str, &str, &str)] = &[("", "user", "Profile"), ("security", "protection", "Security"), ("orgs", "team", "Orgs"), ("keys", "key", "Keys"), ("ai", "link", "AI"), ("import", "down", "Import")];

/// One page of Settings, and what it needs to know.
pub enum Setting<'a> {
    Profile { invites: &'a [Project], orgs: &'a [Org], theme: &'a str, list: bool },
    /// `setup` is the secret of a second step that is being set up.
    Security { sessions: &'a [Session], setup: Option<&'a str>, access: &'a Access, logins: &'a [Login], with: &'a [&'a str], mails: bool },
    Orgs { orgs: &'a [Org] },
    Keys { keys: &'a [Key], new_key: Option<&'a str> },
    Ai { apps: &'a [App], base: &'a str },
    Import { code: &'a str, modrinth: Option<&'a [Offer]> },
}

/// What it is on the left, what you can do about it on the right.
fn group(id: &str, title: &str, about: Markup, body: Markup) -> Markup {
    html! { section.set id=(id) { div.set-about { h2 { (title) } (about) } div.paper { (body) } } }
}

#[inline(never)]
pub fn settings(u: &User, s: Setting) -> Markup {
    let at = match &s { Setting::Profile { .. } => "", Setting::Security { .. } => "security", Setting::Orgs { .. } => "orgs", Setting::Keys { .. } => "keys", Setting::Ai { .. } => "ai", Setting::Import { .. } => "import" };
    html! {
        div.page-head.settings-head { div.wrap { (avatar(&u.username, u.avatar_key.as_deref(), Pic::M)) div { h1 { "Settings" } p { (u.username) ", here since " (short_date(u.created_at / DAY)) } } a.btn href={ "/user/" (u.username) } { "See your profile" } } }
        nav.wrap.tabs aria-label="Settings" { div.hotbar { @for (to, ic, t) in TABS { a href=(if to.is_empty() { "/settings".into() } else { format!("/settings/{to}") }) aria-current=[(*to == at).then_some("page")] data-tab { (i(ic)) span { (t) } } } } }
        div.wrap.sets { @match s {
            Setting::Profile { invites, orgs, theme, list } => (profile(u, invites, orgs, theme, list)),
            Setting::Orgs { orgs } => {
                @if orgs.iter().any(|o| o.accepted == 1) { (group("orgs", "Your organizations", html! { p { "Projects that belong to a group instead of one person." } }, super::orgs::list(orgs))) }
                (group("new-org", "Start one", html! { p { "It gets its own page and name. Everyone you invite can work on its projects." } }, html! { form.stack method="post" action="/orgs" {
                    (field("Name", "oname", "Public, like a username. 3 to 24 letters, numbers, dashes or underscores.", html! { input id="oname" name="name" required minlength="3" maxlength="24" autocomplete="off" autocapitalize="none" spellcheck="false"; }))
                    (field("About", "oabout", "", html! { input id="oabout" name="about" maxlength="160" placeholder="What do you make together?"; }))
                    button.btn.primary type="submit" { "Create organization" }
                } }))
            },
            Setting::Security { sessions, setup, access, logins, with, mails } => (security(u, sessions, setup, access, logins, with, mails)),
            Setting::Keys { keys, new_key } => (api_keys(keys, new_key)),
            Setting::Ai { apps, base } => (group("apps", "Connected AI", html! { p { "Assistants you let in. They can write drafts and suggest changes. They can't publish or delete." } }, html! {
                @if apps.is_empty() { p { "Nothing is connected yet. Add this address to your assistant as a custom connector:" } (copy(&format!("{base}/mcp"))) p { a.go href="/connect" { "How to connect it, step by step" } } }
                @else { ul.plain { @for a in apps { li { div { strong { (a.name) } p.muted { "Allowed " (ago(a.created_at)) } } form method="post" action="/settings/apps/revoke" data-gone="li" data-confirm={ "Disconnect " (a.name) "? It has to ask you again before it can do anything." } { input type="hidden" name="id" value=(a.id); button.btn type="submit" { "Disconnect" } } } } } p { "To add another one: " a href="/connect" { "connect your AI" } } }
            })),
            Setting::Import { code, modrinth } => (import(code, modrinth)),
        } }
    }
}

#[inline(never)]
fn profile(u: &User, invites: &[Project], orgs: &[Org], theme: &str, list: bool) -> Markup {
    html! {
        @let asked: Vec<&Org> = orgs.iter().filter(|o| o.accepted == 0).collect();
        @if !invites.is_empty() || !asked.is_empty() { (group("invites", "Invitations", html! { p { "People who want to work on something with you." } }, html! { ul.plain {
            @for o in asked { li { (avatar(&o.username, o.avatar_key.as_deref(), Pic::S)) div { strong { (o.username) } p.muted { "An organization with " (o.members) (if o.members == 1 { " person" } else { " people" }) } } form.buttons method="post" action="/orgs/answer" { input type="hidden" name="id" value=(o.id); button.btn.primary name="do" value="accept" type="submit" { "Join" } button.btn name="do" value="decline" type="submit" { "No thanks" } } } }
            @for p in invites { li { (project_icon(p, Pic::S, true)) div { strong { (p.title) } p.muted { "From " (p.owner) } } form.buttons method="post" action={ "/manage/" (p.id) "/join" } { button.btn.primary name="do" value="accept" type="submit" { "Accept" } button.btn name="do" value="decline" type="submit" { "No thanks" } } } } } })) }
        (group("profile", "Your profile", html! { p { "Everyone can see this on your page and next to your projects." } }, html! {
            div.drop.drop-round data-upload="/settings/avatar" data-accept="image/*" { (avatar(&u.username, u.avatar_key.as_deref(), Pic::L)) div { span { "Change picture" } p.hint { "Square looks best. Up to 4 MB." } } }
            form.stack method="post" action="/settings/profile" { (field("Bio", "bio", "", html! { textarea id="bio" name="bio" rows="2" maxlength="160" placeholder="What do you make?" data-count { (u.bio) } })) button.btn.primary type="submit" { "Save profile" } }
        }))
        (group("looks", "How Fetch looks", html! { p { "Only on this device. It changes as soon as you press." } }, html! {
            fieldset.field { legend { "Colors" } div.segments { @for (v, t) in [("auto", "Like my device"), ("light", "Light"), ("dark", "Dark")] { label { input type="radio" name="theme" value=(v) checked[theme == v] data-set="theme"; span { (t) } } } } }
            fieldset.field { legend { "Project lists" } div.segments { @for (v, t) in [("cards", "Cards"), ("list", "Rows")] { label { input type="radio" name="view" value=(v) checked[(v == "list") == list] data-set="view"; span { (t) } } } } }
        }))
    }
}

#[inline(never)]
fn security(u: &User, sessions: &[Session], setup: Option<&str>, a: &Access, logins: &[Login], with: &[&str], mails: bool) -> Markup {
    let others = sessions.iter().filter(|x| x.here == 0).count();
    let pass = a.has_pass == 1;
    // Someone without a password proves it's them by having logged in a moment ago.
    let own = |id: &str| html! { @if pass { (secret(id, "password", false)) } };
    html! {
        (group("two-step", "Two-step login", html! { p { "Asks for a code from your phone, so a stolen password isn't enough." } }, html! {
            @if u.totp_on == 1 { p.state { (i("check")) strong { "It's on." } } @if pass { p { "Type your password to turn it off." } } form.inline method="post" action="/settings/totp/off" { (own("tp")) button.btn type="submit" { "Turn off" } } }
            @else if let Some(sec) = setup {
                @let (n, d) = crate::totp::qr(&crate::totp::uri(sec, &u.username));
                div.qr data-see { svg viewBox={ "-2 -2 " (n + 4) " " (n + 4) } role="img" aria-label="QR code for your authenticator app" shape-rendering="crispEdges" { rect x="-2" y="-2" width=(n + 4) height=(n + 4) fill="#fff" {} path d=(d) fill="#0e1430" {} }
                    ol { li { "Scan this with an authenticator app. Can't scan? Type this in instead: " (copy(sec)) } li { "Type the six digits the app shows." form.inline method="post" action="/settings/totp/on" { input.code name="code" aria-label="Code from the app" required inputmode="numeric" autocomplete="one-time-code" maxlength="7"; button.btn.primary type="submit" { "Turn on" } } } } }
            } @else { p.state { (i("phone")) strong { "It's off." } } form method="post" action="/settings/totp" { button.btn.primary type="submit" { "Set it up" } } }
        }))
        @if !with.is_empty() || !logins.is_empty() { (group("logins", "Other ways to log in", html! { p { "Use an account you already have instead of typing a password. We only learn its name and number there." } }, html! { ul.plain {
            @for l in logins { li { div { strong { (provider(&l.provider)) } p.muted { (l.name) ", connected " (ago(l.created_at)) } } form method="post" action={ "/settings/logins/" (l.provider) "/remove" } data-confirm={ "Disconnect " (provider(&l.provider)) "? You can't log in with it after this." } { button.btn type="submit" { "Disconnect" } } } }
            @for id in with.iter().filter(|w| !logins.iter().any(|l| l.provider == **w)) { li { div { strong { (provider(id)) } p.muted { "Not connected" } } form.inline method="post" action={ "/settings/logins/" (id) } { (own(&format!("lp-{id}"))) button.btn type="submit" { "Connect" } } } }
        } })) }
        @if mails || !a.email.is_empty() { (group("email", "Email", html! { p { "You don't have to give us one. With it you can get a new password, and news without opening the site. Nobody else sees it." } }, html! {
            @if !a.email.is_empty() { p.state { (i("check")) strong { (a.email) } }
                form.stack method="post" action="/settings/email/news" { fieldset.field { legend { "Email me about" } @for (v, l, d) in MAIL { label.check.option { input type="checkbox" name="mail" value=(v) checked[a.mail.split(' ').any(|m| m == *v)]; span { strong { (l) } (d) } } } } button.btn type="submit" { "Save" } } }
            @if let Some(p) = a.pending.as_ref().filter(|p| **p != a.email) { p { "We sent a link to " strong { (p) } ". Press it to finish. Nothing there? Look in your spam folder, or send it again." } }
            @if mails { form.stack method="post" action="/settings/email" { (field(if a.email.is_empty() { "Your email address" } else { "Use another address" }, "email", "", html! { input id="email" name="email" type="email" required maxlength="200" autocomplete="email" value=(a.pending.as_deref().unwrap_or("")); }))
                @if pass { (field("Your password", "ep", "", secret("ep", "password", false))) } button.btn.primary[a.email.is_empty()] type="submit" { "Send me a link" } } }
            @if !a.email.is_empty() { form method="post" action="/settings/email/remove" data-confirm="Remove your email address? You can't get a new password by email after this." { button.btn type="submit" { "Remove my address" } } }
        })) }
        (group("password", "Password", html! { @if pass { p { "Changing it logs out your other devices. If you forget it, the recovery code you saved when you signed up gets you back in." } } @else { p { "You don't have one yet. With one you can log in even if you lose the account you use now." } } }, html! {
            form.stack method="post" action="/settings/password" { @if pass { (field("Current password", "old", "", secret("old", "old", false))) } (field("New password", "new", "At least 10 characters.", secret("new", "password", true))) button.btn.primary type="submit" { (if pass { "Change password" } else { "Set a password" }) } }
        }))
        (group("devices", "Where you're logged in", html! { p { "Something here you don't recognise? Log it out, then change your password." } }, html! {
            ul.plain { @for x in sessions { li { div { strong { (x.agent) } p.muted { "Since " (ago(x.created_at)) } } @if x.here == 1 { span.tag.tag-published { "This device" } } @else { form method="post" action="/settings/sessions/end" data-gone="li" { input type="hidden" name="id" value=(x.id); button.btn type="submit" { "Log out" } } } } } }
            @if others > 1 { form method="post" action="/settings/sessions/end" data-confirm="Log out everywhere except here?" { input type="hidden" name="id" value="others"; button.btn type="submit" { "Log out everywhere else" } } }
        }))
        (group("remove", "Delete account", html! { p { "Deletes your account, every project you own and every file. This can't be undone." } }, html! {
            form method="post" action="/settings/delete" data-hard { @if pass { p { "Type your password to confirm." } } @else { p { "Type your username to confirm." } } div.inline { @if pass { (secret("dp", "password", false)) } @else { input name="confirm" aria-label="Your username" required autocomplete="off" autocapitalize="none" spellcheck="false"; } button.btn.bad type="submit" { "Delete account" } } }
        }))
    }
}

#[inline(never)]
fn api_keys(keys: &[Key], new_key: Option<&str>) -> Markup {
    html! {
        @if let Some(k) = new_key { div data-see { (notice("good", html! { p { strong { "Your new key." } " Copy it now, because it's shown only once." } (copy(k)) })) } }
        @if !keys.is_empty() { (group("keys", "Your keys", html! { p { "Delete a key and whatever uses it stops working at once." } }, html! { ul.plain { @for k in keys { @let dead = k.expires_at.is_some_and(|t| t < now()); li {
            div { strong { (k.name) } @if dead { " " span.tag.tag-rejected { "Expired" } }
                p.muted { "Ends in " code { (k.hint) } ". " @if let Some(t) = k.last_used_at { "Used " (ago(t)) "." } @else { "Never used." } @if let Some(t) = k.expires_at { @if !dead { " Works until " (short_date(t / DAY)) "." } } }
                p.tags { @for sc in SCOPES.iter().filter(|x| k.scopes.split(' ').any(|y| y == x.0)) { span.tag { (sc.1) } } } }
            form method="post" action="/settings/tokens/delete" data-gone="li" data-confirm={ "Delete the key \"" (k.name) "\"? Whatever uses it stops working." } { input type="hidden" name="id" value=(k.id); button.btn type="submit" { "Delete" } }
        } } } })) }
        (group("new-key", if keys.is_empty() { "Make a key" } else { "Make another key" }, html! { p { "For scripts, CI and tools that can't open a login page. Give it only what it needs." } p { a.go href="/api" { "Read the API guide" } } }, html! { form.stack method="post" action="/settings/tokens" {
            (field("Name", "kname", "What will use it?", html! { input id="kname" name="name" placeholder="GitHub Actions" required maxlength="60"; }))
            fieldset.field { legend { "What it may do" } @for (id, l, d) in SCOPES { label.check.option { input type="checkbox" name="scope" value=(id) checked[*id == "read" || *id == "drafts"]; span { strong { (l) } (d) } } } }
            (field("Stops working after", "kdays", "", select("kdays", "days", [("30", "30 days"), ("90", "90 days"), ("365", "A year"), ("0", "Never")], "90")))
            button.btn.primary type="submit" { "Make a key" }
        } }))
    }
}

#[inline(never)]
fn import(code: &str, modrinth: Option<&[Offer]>) -> Markup {
    html! {
        (group("github", "From GitHub", html! { p { "Any public repository that's yours to share." } }, html! { p { "We read the README, icon, license and newest release, and make a draft from them." } a.btn.primary href="/import" { "Import a repository" } }))
        (group("modrinth", "From Modrinth", html! { p { (match modrinth { None => "First show us that the Modrinth account is yours.", Some(_) => "Each one becomes a draft, with its icon and three newest versions." }) } }, html! { @match modrinth {
            None => { ol.steps { li { "Put this code in your Modrinth bio: " (copy(code)) } li { "Save your profile on Modrinth." } li { "Type your Modrinth username here. You can remove the code afterwards."
                form.inline method="post" action="/settings/modrinth" { input name="name" aria-label="Modrinth username" autocapitalize="none" spellcheck="false" required; button.btn.primary type="submit" { "Check my bio" } } } } }
            Some([]) => { p { "Your Modrinth account has no projects that fit here." } }
            Some(list) => { ul.plain { @for m in list { li { div { strong { (m.title) } p.muted { (m.kind.one()) } } @if m.here { span.muted { "Already here" } } @else { form.inline method="post" action="/settings/modrinth/import" { input type="hidden" name="id" value=(m.id); (select(&format!("ai-{}", m.id), "ai", std::iter::once(("", "Was AI used?")).chain(AI.iter().copied()), "")) button.btn type="submit" { "Import" } } } } } } }
        } }))
    }
}

// ---------------------------------------------------------------- moderation

#[inline(never)]
pub fn moderation(queue: &[Project], asked: &[Project], reports: &[ReportRow]) -> Markup {
    let why = |r: &str| match r { "malware" => "Harmful", "stolen" => "Someone else's work", "ai" => "AI not labelled", _ => "Other" };
    html! { div.wrap.band { h1 { "Moderation" }
        section { h2 { "Waiting for review" } @if queue.is_empty() { p.muted { "Nothing is waiting." } } @else { ul.rows.cards { @for p in queue { li.row { (art(p, false)) (project_icon(p, Pic::M, false)) div.row-main { h3 { a.cover href={ "/moderation/" (p.id) } { (p.title) } } p.by { (p.kind.one()) " by " (p.owner) } p.sum { (p.summary) } div.tags { (ai_tag(p)) @if p.public() { span.tag { "New version of a public project" } } } } div.row-end { p.muted { "Changed " (ago(p.updated_at)) } } } } } } }
        @if !asked.is_empty() { section { h2 { "Waiting for an answer" } ul.minis { @for p in asked { li.mini { (project_icon(p, Pic::M, false)) div { a.cover href={ "/moderation/" (p.id) "#talk" } { (p.title) } p { "From " (p.owner) } } } } } } }
        section { h2 { "Reports" } @if reports.is_empty() { p.muted { "No open reports." } } @else { ul.plain { @for r in reports { li { div { a.strong href={ "/moderation/" (r.project_id) } { (r.title) } p { (why(&r.reason)) ", from " (r.reporter) " " (ago(r.created_at)) } p { (r.body) } } form method="post" action={ "/moderation/reports/" (r.id) } data-gone="li" { button.btn type="submit" { "Mark as handled" } } } } } } }
    } }
}

#[inline(never)]
pub fn review(p: &Project, versions: &[Version], messages: &[Message], body: &str, owner: &User, admin: bool) -> Markup {
    let waiting: Vec<&Version> = versions.iter().filter(|v| v.status == "review").collect();
    let seen = waiting.iter().map(|v| v.sha512.as_deref().unwrap_or("")).collect::<Vec<_>>().join(",");
    let show: Vec<&Version> = if waiting.is_empty() { versions.iter().take(20).collect() } else { waiting.clone() };
    html! { div.wrap.narrow {
        p { a.back href="/moderation" { (icon("left", 10)) "Moderation" } }
        header.project-head { (project_icon(p, Pic::L, true)) div { h1 { (p.title) } p { (p.summary) } div.tags { (status_tag(&p.status)) span.tag { (p.kind.one()) } span.tag { (if p.ai_stated == 1 { ai(&p.ai) } else { "AI use not stated" }) } (side_tag(p)) span.tag { (license(&p.license)) } } } }
        p { "By " a href={ "/user/" (p.owner) } { (p.owner) } ", " (match p.created_via.as_str() { "mcp" => "drafted by AI", "import" => "imported", "api" => "made through the API", _ => "made on the site" }) ". " (p.ai_note) }
        section { h2 { (if waiting.is_empty() { "Files" } else { "Files waiting" }) } @for v in show { div.panel { h3 { (v.number) " " (status_tag(&v.status)) } @if v.file_id.is_some() { p { a href=(v.dl()) download data-dl { (v.file_name.as_deref().unwrap_or("")) } " (" (size(v.file_size.unwrap_or(0))) ")" } } (findings(v)) } } }
        section { h2 { "Page" } div.prose.panel { (PreEscaped(body)) } }
        section id="talk" { h2 { "Conversation" } (talk(messages, &format!("/moderation/{}/talk", p.id), true)) }
        section.panel { h2 { "Decide" } form.stack method="post" action={ "/moderation/" (p.id) } {
            input type="hidden" name="seen" value=(seen);
            (field("Note to the owner", "note", "Needed when you ask for changes or take it down. It goes into the conversation too.", html! { textarea id="note" name="note" rows="3" maxlength="1000" {} }))
            div.buttons { @if p.status == "review" || !waiting.is_empty() { button.btn.primary name="do" value="approve" type="submit" { "Approve" } button.btn name="do" value="reject" type="submit" { "Ask for changes" } } @if p.public() { button.btn.bad name="do" value="takedown" type="submit" { "Take down" } } }
        } }
        @if admin && owner.role == "user" { section { h2 { "The author" } p { (owner.username) (if owner.trusted == 1 { " is trusted: clean files go public without review." } else { " isn't trusted yet: everything gets reviewed." }) }
            form.buttons method="post" action={ "/moderation/users/" (owner.id) } { button.btn name="do" value=(if owner.trusted == 1 { "untrust" } else { "trust" }) type="submit" { (if owner.trusted == 1 { "Stop trusting" } else { "Trust" }) } button.btn.bad name="do" value=(if owner.banned == 1 { "unban" } else { "ban" }) type="submit" { (if owner.banned == 1 { "Lift the suspension" } else { "Suspend the account" }) } } } }
    } }
}
