<img src="public/favicon.svg" width="72" alt="">

# Fetch

A home for free Minecraft plugins, mods, resource packs, datapacks, shaders and modpacks. AI-made work is welcome, and always labelled.

**[fetch.rexsystems.me](https://fetch.rexsystems.me)**

- Search by type, category, Minecraft version, loader, license and how much AI was used, with results while you type
- Project pages with versions, changelogs, a gallery, what a plugin needs, and a download picker for your Minecraft version and server
- Lists for each of your servers, follows, and notifications when something has a new version
- Downloads per day for your own projects
- A built-in **MCP server**, so your AI can write the page, make versions and send the files
- Import from GitHub releases, or from Modrinth for projects on your own account
- Automatic file checks, and a moderation queue for new accounts and anything risky
- **Organizations**: projects that belong to a team, with owners and members
- Open plugins that others need, like Vault and LuckPerms, can be added with one press, and their authors claim them through GitHub
- New GitHub releases become versions by themselves, and new versions are announced on Discord, both off until you turn them on
- [A server check](https://fetch.rexsystems.me/check): pick your plugins or mods folder and see what has a newer version. The files are read in the browser and never sent
- Changes to many projects at once
- Members on a project, two-step login, and a list of the devices you're logged in on
- A **public API**, with keys that can only do what you allow, and a GitHub Action that releases each new version by itself
- Atom feeds and README badges for every project
- The server is Rust, compiled to WebAssembly. A page is rendered in well under a millisecond

## Connect your AI

```bash
claude mcp add --transport http fetch https://fetch.rexsystems.me/mcp
```

In Claude on the web or phone, add `https://fetch.rexsystems.me/mcp` as a custom connector. Other clients can use the same address, with OAuth or a token from Settings.

An AI can only make drafts. Publishing, deleting and accepting changes to a public project need a person logged in on the site, or an API key that was given that permission. There is no MCP tool for them.

## API

No key is needed to read public projects:

```bash
curl "https://fetch.rexsystems.me/api/v1/search?q=crates&loader=paper&version=1.21.4"
```

With a key from Settings, a build can release itself:

```bash
curl -T build/libs/my-plugin.jar \
  -H "Authorization: Bearer $FETCH_KEY" \
  "https://fetch.rexsystems.me/api/v1/project/my-plugin/release?number=1.2.0&publish=1"
```

Or let every GitHub release do it:

```yaml
- uses: rexsystems/fetch@main
  with:
    project: my-plugin
    file: build/libs/*.jar
    key: ${{ secrets.FETCH_KEY }}
```

[The guide](https://fetch.rexsystems.me/api) lists every endpoint, and there's an [OpenAPI file](https://fetch.rexsystems.me/api/v1/openapi.json).

## How files are checked

`core/src/scan.rs` reads every upload. Known malware and broken files are blocked. Risky code, such as starting programs or loading classes from the network, goes to a moderator. A clean file from an account with an approved project goes live right away. A release that comes in from GitHub takes the same road, as the person who turned it on. It's a filter, not an antivirus.

## Run it

Needs Node 22 or newer and [Rust](https://rustup.rs). The first build also installs `worker-build`.

```bash
npm install
rustup target add wasm32-unknown-unknown
npm run dev        # http://localhost:8787, with a local database and file storage
npm test           # Rust tests
npm run test:e2e   # the whole flow, against a running `npm run dev`
npm run test:mirrors   # plugins Fetch adds itself and claiming them, after a build, with stand-ins for Modrinth and GitHub
```

It runs on Cloudflare Workers, with D1 for data and R2 for files, or on any server with Docker: see [SELF-HOSTING.md](SELF-HOSTING.md). It fits the free plan: anything that needs more than 10 ms of CPU runs in a Durable Object (`src/heavy.rs`), and pages are cached for people who aren't logged in. To host your own copy, make those two, put their ids, your domain, `BASE_URL` and a [Turnstile](https://developers.cloudflare.com/turnstile/) sitekey in `wrangler.jsonc`, store the widget's secret with `npx wrangler secret put TURNSTILE_SECRET`, then run `npm run deploy`. Without that secret nobody can log in, which is on purpose. `UMAMI_SCRIPT` and `UMAMI_ID` count visits with your own [Umami](https://umami.is), so change or remove them. Your first admin is set by hand:

```bash
npx wrangler d1 execute DB --remote --command "UPDATE users SET role = 'admin' WHERE username = 'you'"
```

Three extras are off until their secrets are set on the Worker with `npx wrangler secret put NAME`:

| Extra | Secrets | Where they come from |
|---|---|---|
| Log in with GitHub | `GITHUB_ID`, `GITHUB_SECRET` | A GitHub OAuth app whose callback is `https://<your host>/login/github/back` |
| Log in with Discord | `DISCORD_ID`, `DISCORD_SECRET` | A Discord application with the redirect `https://<your host>/login/discord/back` |
| New passwords and news by email | `RESEND_KEY` | [Resend](https://resend.com), after adding the domain in `MAIL_FROM` (`wrangler.jsonc`) |

| Where | What |
|---|---|
| `core/` | Everything that doesn't touch the network: pages, file checks, zip, Markdown. Tested natively |
| `src/web.rs` | Every page and form |
| `src/api.rs`, `src/mcp.rs`, `src/oauth.rs` | The API, the MCP server and its login |
| `src/projects.rs`, `src/auth.rs` | Projects, versions, publishing and review. Accounts and Turnstile |
| `core/src/depends.rs`, `src/depends.rs` | What a version needs and where to get it. Coming from before 0007_depends.sql? Press "Read all files again" once, in the admin settings |
| `core/src/mirrors.rs`, `src/mirrors.rs` | Plugins Fetch adds itself, and handing them to their authors |
| `src/logins.rs`, `src/mail.rs` | Logging in with GitHub and Discord. Email |
| `src/remote.rs` | The GitHub and Modrinth imports |
| `web/` | The style and the script. The reasons behind the look are in [DESIGN.md](DESIGN.md) |
| `migrations/` | Database |
| `server/`, `deploy/` | Running it on your own server with Docker, and moving there from Cloudflare |
| `action.yml`, `scripts/release.sh` | The GitHub Action that releases a version |

## License

[AGPL-3.0](LICENSE). Not an official Minecraft product, and not approved by or associated with Mojang or Microsoft.
