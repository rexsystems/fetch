//! Reading pages.
use super::icons::i;
use super::ui::*;
use crate::catalog::*;
use crate::model::User;
use maud::{Markup, html};

fn doc(ic: &str, title: &str, lead: &str, body: Markup) -> Markup { html! { (page_head(ic, title, html! { (lead) }, html! {})) div.wrap.doc { (body) } } }

#[inline(never)]
pub fn connect(base: &str, user: Option<&User>) -> Markup {
    doc("link", "Connect your AI", "It can search projects, write your page, make versions and send files. Everything it makes is a private draft until you publish it.", html! {
        (copy(&format!("{base}/mcp")))
        div.doc-two {
            section { h2 { "Claude on the web, desktop or phone" } ol { li { "Open Settings, then Connectors, and add a custom connector." } li { "Paste the address above." } li { "Log in to Fetch when it asks, and allow the connection." } } }
            section { h2 { "Claude Code" } (copy(&format!("claude mcp add --transport http fetch {base}/mcp"))) p { "Then run " code { "/mcp" } " inside Claude Code to log in." } }
            section { h2 { "Anything else that speaks MCP" } p { "Use the same address with \"Streamable HTTP\". If your app can't open a login page, " @if user.is_some() { a href="/settings/keys" { "make a key in Settings" } } @else { "sign up and make a key in Settings" } " and send it as " code { "Authorization: Bearer" } "." } }
            section { h2 { "What it can't do" } p { "It can't publish, delete, or replace the file of a public version. To change a public project it leaves you a suggestion, and you accept or discard it." } }
        }
        h2 { "Things to ask it" }
        ul.asks { li { "Put my newest GitHub release on Fetch and write the changelog from the commits." } li { "Make a resource pack that renames diamonds to moon rocks in English and Romanian, and save it as a draft." } li { "Find me a homes plugin for Paper 1.21 that wasn't made with AI." } }
        h2 { "The tools it gets" }
        (table(&["Tool", "What it does"], &[("search_projects, get_project", "Look through public projects"), ("list_my_projects, check_draft", "See your drafts and what they still need"), ("create_project, update_project", "Write or change a draft page"), ("create_version, update_version", "Set up a version"),
            ("build_pack", "Zip a resource pack or datapack from files it writes"), ("attach_from_github, create_upload_link", "Add a file from GitHub or your computer"), ("set_image", "Add an icon or a screenshot"), ("get_options", "Look up valid categories, licenses and versions")]))
    })
}
fn table(head: &[&str; 2], rows: &[(&str, &str)]) -> Markup { html! { div.table tabindex="0" { table { thead { tr { @for h in head { th scope="col" { (h) } } } } tbody { @for (a, b) in rows { tr { td { code { (a) } } td { (b) } } } } } } } }

#[inline(never)]
pub fn rules() -> Markup {
    doc("shield", "Rules", "Short, because there are only a few.", html! {
        h2 { "Share what's yours" } p { "Upload things you made, or that you clearly have the right to share. Leaked or cracked paid work gets removed, and so does the account." }
        h2 { "AI is welcome, and labelled" } p { "You can publish work made with AI, even all of it. Say so with the right label: \"AI-assisted\" when AI helped you, \"Made with AI\" when it did most of the work. Hiding it gets the project taken down until it's fixed." }
        h2 { "It has to work" } p { "Test it before you publish. You're responsible for what your AI wrote, the same as if you had typed it." }
        h2 { "No harm" } p { "No backdoors, stealers, hidden admin access, secret downloads or data collection you don't mention. If it phones home, the page has to say what it sends and how to turn it off." }
        h2 { "Everything is free" } p { "Files on Fetch are complete and free. You can link to a donation page. You can't sell the download, or ship a demo that asks for money." }
        h2 { "Keep it decent" } p { "No hate, sexual content, harassment or anything illegal, in files or on pages." }
        h2 id="checks" { "How files are checked" } p { "Every file is unpacked and read. These send it to a moderator before it goes public:" }
        ul { li { "Code that starts other programs on the machine" } li { "Code that loads classes from outside the file, or builds them while running" } li { "Fixed Discord webhooks, paste sites, tunnels and raw IP addresses" } li { "Native libraries, scripts or other archives inside" } li { "Anything that mentions the files where launchers and browsers keep logins" } }
        p { "Known malware is blocked, and so are packs with programs in them and modpacks that download from places launchers don't allow. A person also reads everyone's first project. This catches a lot, not everything. Only run things from people you trust, and keep backups." }
    })
}

#[inline(never)]
/// `own_server` is true when Fetch runs on its own machine instead of Cloudflare's.
pub fn privacy(own_server: bool) -> Markup {
    doc("protection", "What we keep about you", "Not much. We don't ask for your real name, and an email address is up to you.", html! {
        h2 { "Your account" } p { "Your username, a scrambled version of your password, what you publish, follow and put in lists, and any reports you send. For each device you're logged in on we keep its browser and system name, so you can recognise it in Settings." }
        h2 { "Email" } p { "If you add an address, we use it to send you a new password when you ask for one, and the news you ticked in Settings. Nobody else on Fetch sees it. Our emails go out through " a href="https://resend.com" { "Resend" } ", which gets your address and what the email says. They don't tell us if you opened them. Remove the address in Settings and we forget it." }
        h2 { "Logging in with GitHub or Discord" } p { "We ask them for your username and your account number there, and keep those two so we know you next time. We don't get your password, your email or your repositories. Disconnect them in Settings whenever you like." }
        h2 { "Talking to moderators" } p { "Messages about a project can be read by the people on it and by our moderators. They're deleted with the project." }
        h2 { "Counting downloads" } p { "To count each person once a day, we store a scrambled code made from the IP address. The codes change daily and are deleted within two days. Projects keep a plain count for each day." }
        h2 { "Cookies" } p { "One keeps you logged in, one remembers light or dark mode, one remembers cards or list view. While you log in with GitHub or Discord there's a fourth, for ten minutes at most. There are no ads." }
        h2 { "Counting visits" } p { "We count visits to public pages with " a href="https://umami.is" { "Umami" } ", on our own server. It uses no cookies and doesn't follow you to other sites. It gets the page's address without what you searched for, the site you came from, your browser, system, screen size and language, and the country your IP address is in. Logging in, settings, notifications, your lists and the pages where you edit projects aren't counted." }
        h2 { "Checking your server" } p { "The files you pick on " a href="/check" { "the server check" } " are read by your browser and never sent. It works out a fingerprint of each one and asks us which project it belongs to. We don't keep the list. If you leave \"Look on Modrinth too\" ticked, Modrinth gets the fingerprints we didn't know, your IP address, and which server and Minecraft version you picked." }
        h2 { "GitHub and Discord" } p { "If you turn it on for a project, we look at its public releases on GitHub about once an hour, and send news of its versions to the Discord webhook you gave us. We keep that webhook's address until you press Stop, and don't show it to anyone, you included." }
        h2 { "Where it runs" } p { (if own_server { "Fetch runs on our own server, which keeps short-lived technical logs." } else { "Fetch runs on Cloudflare, which handles every request and keeps short-lived technical logs." }) " The login and sign-up pages use Cloudflare Turnstile to keep bots out, which looks at your browser and IP address. Images in project descriptions can load from other sites, and those sites then see your IP address." }
        h2 { "Deleting things" } p { "You can delete a project from its edit page and your account from Settings. Files go with it." }
    })
}

/// Every endpoint, once. The guide, the OpenAPI file and the tests all read this list.
pub struct Endpoint { pub group: &'static str, pub method: &'static str, pub path: &'static str, pub scope: &'static str, pub what: &'static str, pub note: &'static str }
const fn e(group: &'static str, method: &'static str, path: &'static str, scope: &'static str, what: &'static str, note: &'static str) -> Endpoint { Endpoint { group, method, path, scope, what, note } }
pub const ENDPOINTS: &[Endpoint] = &[
    e("Find", "GET", "/search", "", "Search projects", "q, type, category, not_category, loader, version, license, ai (none, not-generated, generated), side (client, server, both; for mods), updated (week, month, quarter, year), stable=1 for projects with a release-channel version, source=1 for open source ones, sort (relevance, trending, downloads, follows, newest, updated, name), page, limit up to 100. Repeat a parameter or use commas for several values. Every category must match, any loader or version may. Add facets=1 to also get how many projects each category, loader, version and license would give."),
    e("Find", "GET", "/projects", "", "Several projects at once", "ids: up to 100 ids or slugs, with commas."),
    e("Find", "GET", "/project/{project}", "", "One project", "By slug or id."),
    e("Find", "GET", "/project/{project}/versions", "", "Its versions", "Newest first. Narrow it with loader, version and channel."),
    e("Find", "GET", "/project/{project}/latest", "", "Its newest version that fits", "Takes the same loader, version and channel as the list. A 404 means nothing fits."),
    e("Find", "GET", "/project/{project}/gallery", "", "Its gallery images", ""),
    e("Find", "GET", "/project/{project}/members", "", "Who makes it", "The owner first, then the members."),
    e("Find", "GET", "/version/{version}", "", "One version", ""),
    e("Find", "GET", "/version/{version}/contents", "", "What a modpack is made of", "The mods, resource packs and shaders in this version, with their pages when we know them."),
    e("Find", "GET", "/user/{username}", "", "A person and their public projects", ""),
    e("Find", "GET", "/list/{list}", "", "A public list and what's in it", ""),
    e("Find", "GET", "/tags", "", "Every type, category, loader, license and Minecraft version", ""),
    e("Find", "GET", "/stats", "", "How much there is", ""),
    e("Update installed files", "GET", "/file/{hash}", "", "Which version a file is", "SHA-512 or SHA-1 of the file."),
    e("Update installed files", "POST", "/updates", "", "The newest version for each file you have", "Send {\"hashes\": [...], \"loaders\": [...], \"game_versions\": [...]}, up to 200 hashes. You get the newest version that fits for each hash we know."),
    e("You", "GET", "/me", "read", "Whose key this is", ""),
    e("You", "GET", "/me/projects", "read", "Your projects, drafts included", ""),
    e("You", "GET", "/me/notifications", "read", "Your notifications", ""),
    e("You", "PUT", "/project/{project}/follow", "social", "Follow a project", "DELETE stops following."),
    e("Publish", "PUT", "/project/{project}/release", "drafts", "Upload a new version in one request", "The body is the file. See the example above."),
    e("Publish", "POST", "/project", "drafts", "Start a draft project", "Send type, title, summary and ai. Optional: slug, description, categories, license, links, ai_note, and side for a mod (client, server, both or either)."),
    e("Publish", "PATCH", "/project/{project}", "drafts", "Change a project", "Only the fields you send change. A public project also needs the publish permission."),
    e("Publish", "PUT", "/project/{project}/icon", "drafts", "Set the icon", "The body is a PNG, JPG, WebP or GIF up to 4 MB."),
    e("Publish", "PUT", "/project/{project}/gallery", "drafts", "Add a gallery image", "The caption goes in title."),
    e("Publish", "POST", "/project/{project}/version", "drafts", "Start a draft version", "Send number and game_versions. Optional: channel, changelog, loaders."),
    e("Publish", "PATCH", "/version/{version}", "drafts", "Change a version", ""),
    e("Publish", "PUT", "/version/{version}/file", "drafts", "Upload a version's file", "The body is the file, its name goes in name."),
    e("Publish", "POST", "/project/{project}/publish", "publish", "Publish a draft project", "The answer says published or review."),
    e("Publish", "POST", "/version/{version}/publish", "publish", "Publish a draft version", ""),
    e("Publish", "GET", "/project/{project}/downloads", "read", "Downloads for each of the last 30 days", "Only for your own projects."),
    e("Remove", "DELETE", "/version/{version}", "delete", "Delete a version", ""),
    e("Remove", "DELETE", "/project/{project}", "delete", "Delete a project and its files", ""),
];

#[inline(never)]
pub fn api(base: &str, signed_in: bool) -> Markup {
    let groups = ENDPOINTS.iter().fold(vec![], |mut g: Vec<&str>, e| { if !g.contains(&e.group) { g.push(e.group) } g });
    doc("code", "API", "Reading public projects needs no key. Everything answers in JSON, and works from the browser.", html! {
        (copy(&format!("{base}/api/v1")))
        div.try data-try { label for="try" { "Try it" } div.inline { code { "GET /api/v1" } input id="try" value="/search?q=crates&limit=2" spellcheck="false" autocapitalize="none"; button.btn.primary type="button" { "Send" } } pre.code tabindex="0" aria-live="polite" hidden {} }
        div.doc-two {
            section { h2 { "Keys" } p { @if signed_in { a href="/settings/keys" { "Make a key in Settings" } } @else { "Sign up and make a key in Settings" } ", and pick what it may do. Send it with every request:" } pre.code tabindex="0" { "Authorization: Bearer fetch_..." } }
            section { h2 { "Limits" } p { "120 requests a minute for each address without a key, 600 a minute for each key. Over that you get a 429, and " code { "Retry-After" } " says how long to wait. Please send a " code { "User-Agent" } " that says who you are." } }
        }
        section id="ci" { h2 { "Release from CI" }
            p { "Every tag or GitHub release can become a version here by itself. Make a key in Settings with " strong { "Write drafts" } " and " strong { "Publish" } ", and save it in your repository's secrets as " code { "FETCH_KEY" } ". Then add this workflow:" }
            pre.code tabindex="0" { "# .github/workflows/fetch.yml\nname: Release to Fetch\non:\n  release:\n    types: [published]\njobs:\n  fetch:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: actions/setup-java@v4\n        with: { distribution: temurin, java-version: 21 }\n      - run: ./gradlew build\n      - uses: rexsystems/fetch@main\n        with:\n          project: my-plugin\n          file: build/libs/*.jar\n          key: ${{ secrets.FETCH_KEY }}" }
            p { "The version number comes from the tag, the changelog from the release's text, and a pre-release becomes beta. The loaders and Minecraft versions are read from the file. Any of them can be set by hand:" }
            (table(&["Input", "What it does"], &[("number, channel, changelog", "Set the version number, release, beta or alpha, and what changed"), ("loaders, game-versions", "With commas, like paper,folia and 1.21.4,1.21.5"), ("name", "The file name people download"), ("publish", "false leaves a draft to check first"), ("url", "Another Fetch site, if you run your own")]))
            p { "After it runs, " code { "status" } ", " code { "check" } " and " code { "version-id" } " are there for the next step." }
            h3 { "Any other CI" }
            p { "One request uploads the file, checks it and makes the version:" }
            pre.code tabindex="0" { "curl -fT build/libs/my-plugin.jar \\\n  -H \"Authorization: Bearer $FETCH_KEY\" \\\n  \"" (base) "/api/v1/project/my-plugin/release?number=1.2.0&channel=release&publish=1\"" }
            p { "Leave out " code { "number" } ", " code { "loaders" } " or " code { "versions" } " and we read them from the file. Add " code { "changelog" } " to say what changed. Without " code { "publish=1" } " it stays a draft, and a key without the publish permission can only make drafts. In GitLab, for example, that's a job with " code { "rules: [{ if: $CI_COMMIT_TAG }]" } " and " code { "number=${CI_COMMIT_TAG#v}" } "." }
            p { "No CI at all? Turn on GitHub releases in your project's settings, and new releases come over by themselves about once an hour." }
        }
        @for g in groups { h2 { (g) } div.endpoints { @for e in ENDPOINTS.iter().filter(|e| e.group == g) { details.endpoint { summary { span class={ "verb verb-" (e.method.to_lowercase()) } { (e.method) } code { (e.path) } span { (e.what) } }
            @if !e.note.is_empty() { p { (e.note) } } p { @if e.scope.is_empty() { "No key needed." } @else { "Needs a key with " strong { (SCOPES.iter().find(|s| s.0 == e.scope).map_or(e.scope, |s| s.1)) } "." } } @if e.method == "GET" && e.scope.is_empty() { (copy(&format!("curl {base}/api/v1{}", e.path))) } } } } }
        h2 { "When something goes wrong" } p { "The answer is " code { "{\"error\": \"what to do about it\"}" } " with a fitting status: 400 for a mistake in the request, 401 for a bad key, 403 for a missing permission, 404, 409 when it already exists, 429 when you're too fast." }
        h2 { "For tools" } p { "The whole API as an OpenAPI file: " a href="/api/v1/openapi.json" data-hard { "openapi.json" } ". For an AI, the " a href="/connect" { "MCP server" } " is easier." }
        p.muted { (i("rss")) " Every public project also has a feed of new versions at " code { "/plugin/{slug}/feed.xml" } "." }
    })
}

pub fn openapi(base: &str) -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let mut paths = Map::new();
    for e in ENDPOINTS {
        let params: Vec<Value> = e.path.split('{').skip(1).filter_map(|p| p.split('}').next()).map(|n| json!({ "name": n, "in": "path", "required": true, "schema": { "type": "string" } })).collect();
        let mut op = json!({ "summary": e.what, "tags": [e.group], "responses": { "200": { "description": "OK" }, "default": { "description": "What went wrong", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/Error" } } } } } });
        if !e.note.is_empty() { op["description"] = json!(e.note) }
        if e.path == "/search" { op["parameters"] = ["q", "type", "category", "not_category", "loader", "version", "license", "ai", "side", "updated", "stable", "source", "sort", "page", "limit", "facets"].iter().map(|n| json!({ "name": n, "in": "query", "schema": { "type": "string" } })).collect() } else if !params.is_empty() { op["parameters"] = json!(params) }
        if !e.scope.is_empty() { op["security"] = json!([{ "key": [] }]) }
        paths.entry(e.path).or_insert_with(|| json!({}))[e.method.to_lowercase()] = op;
    }
    json!({ "openapi": "3.1.0", "info": { "title": "Fetch", "version": "1", "description": "Free Minecraft plugins, mods, packs and shaders.", "license": { "name": "AGPL-3.0-only" } }, "servers": [{ "url": format!("{base}/api/v1") }], "paths": paths,
        "components": { "securitySchemes": { "key": { "type": "http", "scheme": "bearer" } }, "schemas": { "Error": { "type": "object", "properties": { "error": { "type": "string" } } } } } })
}
