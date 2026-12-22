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
    html! { span.reveal { input id=(id) name=(name) type="password" aria-label=[matches!(id, "dp" | "tp").then_some("Your password")] required minlength=(if new { "10" } else { "1" }) maxlength="200" autocomplete=(if new { "new-password" } else { "current-password" }); button type="button" data-reveal=(id) aria-pressed="false" { "Show" } } }
}

#[inline(never)]
pub fn auth(mode: Auth, next: &str, username: &str, sitekey: &str) -> Markup {
    let q = if next.is_empty() { String::new() } else { format!("?next={}", enc(next)) };
    html! { div.wrap.auth {
        div.auth-form {
            h1 { (mode.title()) }
            @if mode == Auth::Recover { p { "Use the recovery code you got when you signed up. You'll get a new code after this, and two-step login turns off." } }
            form.stack method="post" action={ "/" (mode.id()) (q) } data-hard {
                (field("Username", "username", if mode == Auth::Signup { "This is public. 3 to 24 letters, numbers, dashes or underscores." } else { "" }, html! { input id="username" name="username" required autocomplete="username" autocapitalize="none" spellcheck="false" value=(username) minlength="3" maxlength="24"; }))
                @if mode == Auth::Recover { (field("Recovery code", "code", "", html! { input id="code" name="code" required autocomplete="off" autocapitalize="none"; })) }
                (field(if mode == Auth::Recover { "New password" } else { "Password" }, "password", if mode == Auth::Login { "" } else { "At least 10 characters." }, secret("password", "password", mode != Auth::Login)))
                @if mode == Auth::Signup { p.hint { "By signing up you agree to the " a href="/rules" { "rules" } "." } }
                (turnstile(sitekey, mode.id()))
                button.btn.primary type="submit" { (if mode == Auth::Recover { "Save password" } else { mode.title() }) }
            }
            p { @if mode == Auth::Login { a href={ "/signup" (q) } data-hard { "Sign up" } " or " a href="/recover" data-hard { "use a recovery code" } } @else { a href={ "/login" (q) } data-hard { "Log in instead" } } }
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
    html! { div.wrap.slim { h1 { "Save your recovery code" } p { "We don't have your email, so this code is the only way back in if you forget your password. It's shown once." } (copy(code)) a.btn.primary href=(next) data-hard { "I've saved it" } } }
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

/// What Settings needs to know.
pub struct Settings<'a> {
    pub user: &'a User, pub keys: &'a [Key], pub apps: &'a [App], pub sessions: &'a [Session], pub new_key: Option<&'a str>, pub code: &'a str, pub modrinth: Option<&'a [Offer]>,
    /// The secret of a second step that is being set up.
    pub setup: Option<&'a str>, pub invites: &'a [Project],
}

#[inline(never)]
pub fn settings(s: Settings) -> Markup {
    let u = s.user;
    html! { div.wrap.manage {
        nav.side aria-label="On this page" { @for (id, t) in [("profile", "Profile"), ("keys", "API keys"), ("apps", "Connected AI"), ("modrinth", "Modrinth"), ("security", "Security"), ("remove", "Delete account")] { a href={ "#" (id) } { (t) } } }
        div.manage-main {
            h1 { "Settings" }
            @if !s.invites.is_empty() { section { h2 { "Invitations" } ul.plain { @for p in s.invites { li { div { strong { (p.title) } p.muted { (p.owner) " wants you to work on it together." } } form.buttons method="post" action={ "/manage/" (p.id) "/join" } { button.btn.primary name="do" value="accept" type="submit" { "Accept" } button.btn name="do" value="decline" type="submit" { "No thanks" } } } } } } }
            section id="profile" { h2 { "Profile" }
                div.drop.drop-round data-upload="/settings/avatar" data-accept="image/*" { (avatar(&u.username, u.avatar_key.as_deref(), Pic::L)) span { "Change picture" } }
                form.stack method="post" action="/settings/profile" { (field("Bio", "bio", "", html! { input id="bio" name="bio" maxlength="160" value=(u.bio) data-count; })) button.btn.primary type="submit" { "Save profile" } }
            }
            section id="keys" { h2 { "API keys" }
                p { "For scripts, CI and tools that can't open a login page. " a href="/api" { "Read the API guide" } }
                @if let Some(k) = s.new_key { (notice("good", html! { p { "Copy it now. It's shown once." } (copy(k)) })) }
                @if !s.keys.is_empty() { ul.plain { @for k in s.keys { li { div { strong { (k.name) } p.muted { "Ends in " (k.hint) ". " @if let Some(t) = k.last_used_at { "Used " (ago(t)) } @else { "Never used" } @if let Some(t) = k.expires_at { (if t < now() { ". Expired" } else { ". Works until " }) @if t >= now() { (short_date(t / DAY)) } } }
                    p.tags { @for sc in SCOPES.iter().filter(|x| k.scopes.split(' ').any(|y| y == x.0)) { span.tag { (sc.1) } } } } form method="post" action="/settings/tokens/delete" data-gone="li" data-confirm={ "Delete the key \"" (k.name) "\"? Whatever uses it stops working." } { input type="hidden" name="id" value=(k.id); button.btn type="submit" { "Delete" } } } } } }
                details.panel open[s.keys.is_empty() && s.new_key.is_none()] { summary { "Make a key" } form.stack method="post" action="/settings/tokens" {
                    (field("Name", "kname", "What will use it?", html! { input id="kname" name="name" placeholder="GitHub Actions" required maxlength="60"; }))
                    fieldset.field { legend { "What it may do" } @for (id, l, d) in SCOPES { label.check.option { input type="checkbox" name="scope" value=(id) checked[*id == "read" || *id == "drafts"]; span { strong { (l) } (d) } } } }
                    (field("Stops working after", "kdays", "", select("kdays", "days", [("0", "Never"), ("30", "30 days"), ("90", "90 days"), ("365", "A year")], "90")))
                    button.btn.primary type="submit" { "Make a key" }
                } }
            }
            section id="apps" { h2 { "Connected AI" }
                @if s.apps.is_empty() { p { "Nothing is connected. " a href="/connect" { "Connect your AI" } } } @else { ul.plain { @for a in s.apps { li { div { strong { (a.name) } p.muted { "Allowed " (ago(a.created_at)) } } form method="post" action="/settings/apps/revoke" data-gone="li" { input type="hidden" name="id" value=(a.id); button.btn type="submit" { "Disconnect" } } } } } }
            }
            section id="modrinth" { h2 { "Bring projects from Modrinth" }
                @match s.modrinth {
                    None => { ol { li { "Put this code in your Modrinth bio: " (copy(s.code)) } li { "Save your profile on Modrinth." } li { "Type your Modrinth username here. You can remove the code afterwards." } }
                        form.inline method="post" action="/settings/modrinth" { input name="name" aria-label="Modrinth username" required; button.btn type="submit" { "Check my bio" } } }
                    Some([]) => { p { "Your Modrinth account has no projects that fit here." } }
                    Some(list) => { p { "Each one becomes a draft here, with its icon and three newest versions. Say how AI was used, then import." }
                        ul.plain { @for m in list { li { div { strong { (m.title) } p.muted { (m.kind.one()) } } @if m.here { span.muted { "Already here" } } @else { form.inline method="post" action="/settings/modrinth/import" { input type="hidden" name="id" value=(m.id); (select(&format!("ai-{}", m.id), "ai", std::iter::once(("", "AI use")).chain(AI.iter().copied()), "")) button.btn type="submit" { "Import" } } } } } } }
                }
            }
            section id="security" { h2 { "Security" }
                h3 { "Two-step login" }
                @if u.totp_on == 1 { p { "On. Logging in asks for a code from your phone." } form.inline method="post" action="/settings/totp/off" { (secret("tp", "password", false)) button.btn type="submit" { "Turn off" } } }
                @else if let Some(sec) = s.setup {
                    @let (n, d) = crate::totp::qr(&crate::totp::uri(sec, &u.username));
                    div.qr { svg viewBox={ "-2 -2 " (n + 4) " " (n + 4) } role="img" aria-label="QR code for your authenticator app" shape-rendering="crispEdges" { rect x="-2" y="-2" width=(n + 4) height=(n + 4) fill="#fff" {} path d=(d) fill="#0e1430" {} }
                        div { p { "Scan it with an authenticator app, then type the code it shows. If you can't scan, enter this by hand:" } (copy(sec)) form.inline method="post" action="/settings/totp/on" { input.code name="code" aria-label="Code from the app" required inputmode="numeric" autocomplete="one-time-code" maxlength="7"; button.btn.primary type="submit" { "Turn on" } } } }
                } @else { p { "Ask for a code from your phone when someone logs in, so a stolen password isn't enough." } form method="post" action="/settings/totp" { button.btn type="submit" { (i("phone")) "Set it up" } } }
                h3 { "Where you're logged in" }
                ul.plain { @for x in s.sessions { li { div { strong { (x.agent) } p.muted { (if x.here == 1 { "This one" } else { "Logged in" }) " " (ago(x.created_at)) } } @if x.here == 0 { form method="post" action="/settings/sessions/end" data-gone="li" { input type="hidden" name="id" value=(x.id); button.btn type="submit" { "Log out" } } } } } }
                h3 { "Password" }
                form.stack method="post" action="/settings/password" { (field("Current password", "old", "", secret("old", "old", false))) (field("New password", "new", "At least 10 characters. Logs out your other devices.", secret("new", "password", true))) button.btn type="submit" { "Change password" } }
            }
            section.danger id="remove" { h2 { "Delete account" } form method="post" action="/settings/delete" data-hard { p { "Deletes your account, every project and every file. This can't be undone. Enter your password to confirm." } div.inline { (secret("dp", "password", false)) button.btn.bad type="submit" { "Delete account" } } } }
        }
    } }
}

// ---------------------------------------------------------------- moderation

#[inline(never)]
pub fn moderation(queue: &[Project], reports: &[ReportRow]) -> Markup {
    let why = |r: &str| match r { "malware" => "Harmful", "stolen" => "Someone else's work", "ai" => "AI not labelled", _ => "Other" };
    html! { div.wrap.narrow { h1 { "Moderation" }
        section { h2 { "Waiting for review" } @if queue.is_empty() { p.muted { "Nothing is waiting." } } @else { ul.rows { @for p in queue { li.row { (project_icon(p, Pic::M, false)) div.row-main { h3 { a.cover href={ "/moderation/" (p.id) } { (p.title) } } p.by { "by " (p.owner) } p.sum { (p.summary) } div.tags { span.tag { (p.kind.one()) } (ai_tag(p)) @if p.public() { span.tag { "New version of a public project" } } } } p.muted { (ago(p.updated_at)) } } } } } }
        section { h2 { "Reports" } @if reports.is_empty() { p.muted { "No open reports." } } @else { ul.plain { @for r in reports { li { div { a.strong href={ "/moderation/" (r.project_id) } { (r.title) } p { (why(&r.reason)) ", from " (r.reporter) " " (ago(r.created_at)) } p { (r.body) } } form method="post" action={ "/moderation/reports/" (r.id) } data-gone="li" { button.btn type="submit" { "Mark as handled" } } } } } } }
    } }
}

#[inline(never)]
pub fn review(p: &Project, versions: &[Version], body: &str, owner: &User, admin: bool) -> Markup {
    let waiting: Vec<&Version> = versions.iter().filter(|v| v.status == "review").collect();
    let seen = waiting.iter().map(|v| v.sha512.as_deref().unwrap_or("")).collect::<Vec<_>>().join(",");
    let show: Vec<&Version> = if waiting.is_empty() { versions.iter().take(20).collect() } else { waiting.clone() };
    html! { div.wrap.narrow {
        p { a.back href="/moderation" { (icon("left", 10)) "Moderation" } }
        header.project-head { (project_icon(p, Pic::L, true)) div { h1 { (p.title) } p { (p.summary) } div.tags { (status_tag(&p.status)) span.tag { (p.kind.one()) } span.tag { (if p.ai_stated == 1 { ai(&p.ai) } else { "AI use not stated" }) } span.tag { (license(&p.license)) } } } }
        p { "By " a href={ "/user/" (p.owner) } { (p.owner) } ", " (match p.created_via.as_str() { "mcp" => "drafted by AI", "import" => "imported", "api" => "made through the API", _ => "made on the site" }) ". " (p.ai_note) }
        section { h2 { (if waiting.is_empty() { "Files" } else { "Files waiting" }) } @for v in show { div.panel { h3 { (v.number) " " (status_tag(&v.status)) } @if v.file_id.is_some() { p { a href=(v.dl()) download data-dl { (v.file_name.as_deref().unwrap_or("")) } " (" (size(v.file_size.unwrap_or(0))) ")" } } (findings(v)) } } }
        section { h2 { "Page" } div.prose.panel { (PreEscaped(body)) } }
        section.panel { h2 { "Decide" } form.stack method="post" action={ "/moderation/" (p.id) } {
            input type="hidden" name="seen" value=(seen);
            (field("Note to the owner", "note", "Needed when you ask for changes or take it down.", html! { textarea id="note" name="note" rows="3" maxlength="1000" {} }))
            div.buttons { @if p.status == "review" || !waiting.is_empty() { button.btn.primary name="do" value="approve" type="submit" { "Approve" } button.btn name="do" value="reject" type="submit" { "Ask for changes" } } @if p.public() { button.btn.bad name="do" value="takedown" type="submit" { "Take down" } } }
        } }
        @if admin && owner.role == "user" { section { h2 { "The author" } p { (owner.username) (if owner.trusted == 1 { " is trusted: clean files go public without review." } else { " isn't trusted yet: everything gets reviewed." }) }
            form.buttons method="post" action={ "/moderation/users/" (owner.id) } { button.btn name="do" value=(if owner.trusted == 1 { "untrust" } else { "trust" }) type="submit" { (if owner.trusted == 1 { "Stop trusting" } else { "Trust" }) } button.btn.bad name="do" value=(if owner.banned == 1 { "unban" } else { "ban" }) type="submit" { (if owner.banned == 1 { "Lift the suspension" } else { "Suspend the account" }) } } } }
    } }
}
