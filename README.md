<img src="public/favicon.svg" width="72" alt="">

# Fetch

A home for free Minecraft plugins, resource packs and datapacks. AI-made work is welcome, and always labelled.

**[fetch.rexsystems.me](https://fetch.rexsystems.me)**

- Search by type, category, Minecraft version, server software and how much AI was used
- Project pages with versions, changelogs, a gallery, what a plugin needs, and a download picker for your Minecraft version and server
- Lists for each of your servers, follows, and notifications when something has a new version
- Downloads per day for your own projects
- A built-in **MCP server**, so your AI can write the page, make versions and send the files
- Import from GitHub releases, or from Modrinth for projects on your own account
- Automatic file checks, and a moderation queue for new accounts and anything risky
- A public JSON API

## Connect your AI

```bash
claude mcp add --transport http fetch https://fetch.rexsystems.me/mcp
```

In Claude on the web or phone, add `https://fetch.rexsystems.me/mcp` as a custom connector. Other clients can use the same address, with OAuth or a token from Settings.

An AI can only make drafts. Publishing, deleting and accepting changes to a public project need a person logged in on the site. There is no MCP tool for them, and the site's own actions don't accept MCP tokens.

## How files are checked

`src/lib/scan.ts` reads every upload. Known malware and broken files are blocked. Risky code, such as starting programs or loading classes from the network, goes to a moderator. A clean file from an account with an approved project goes live right away. It's a filter, not an antivirus.

## Run it

Needs Node 22 or newer.

```bash
npm install
npm run dev        # http://localhost:8787, with a local database and file storage
npm test           # unit tests
npm run check      # types
node test/e2e.mjs  # the whole flow, against a running `npm run dev`
```

It runs on Cloudflare Workers, with D1 for data, R2 for files and KV for OAuth. It fits the free plan: anything that needs more than 10 ms of CPU runs in a Durable Object (`src/heavy.ts`), and pages are cached for a minute for people who aren't logged in. To host your own copy, make those three, put their ids, your domain and `BASE_URL` in `wrangler.jsonc`, then run `npm run deploy`. Your first admin is set by hand:

```bash
npx wrangler d1 execute DB --remote --command "UPDATE users SET role = 'admin' WHERE username = 'you'"
```

| Where | What |
|---|---|
| `src/app.tsx` | Every page and route |
| `src/routes/mcp.ts` | The MCP tools |
| `src/lib/projects.ts` | Projects, versions, files, publishing and review |
| `src/lib/github.ts`, `src/lib/remote.ts` | The GitHub and Modrinth imports |
| `src/lib/social.ts` | Lists, notifications and download counts |
| `src/views/` | HTML. The reasons behind the look are in [DESIGN.md](DESIGN.md) |
| `migrations/` | Database |

## License

[AGPL-3.0](LICENSE). Not an official Minecraft product, and not approved by or associated with Mojang or Microsoft.
