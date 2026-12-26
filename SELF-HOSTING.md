# Running Fetch on your own server

Fetch runs the same way on a VPS as on Cloudflare: the Rust code is built to WebAssembly and runs in **workerd**, Cloudflare's open-source runtime, through **Miniflare**. The database is SQLite and the files sit on the disk, all in one Docker volume. Nothing about the site changes, and the same commit can run in both places.

You get three containers:

| Container | What it does |
|---|---|
| `fetch` | The site, on port 8787 inside Docker |
| `caddy` | HTTPS on ports 80 and 443, with a free certificate that renews itself |
| `updater` | Looks for a new image every minute. Before switching it backs up the database, and if the new version isn't healthy within two minutes it goes back to the old one |

Every push to `main` builds a new image (`.github/workflows/docker.yml`) at `ghcr.io/rexsystems/fetch:latest`, so a push reaches the server within a few minutes, like `wrangler deploy` did. A tag like `v1.2.0` also gets its own image tag.

## What you need

- A Linux server with Docker and the Compose plugin. 1 GB of memory is enough to start, plus disk for the uploads.
- A domain whose DNS points at the server.
- A [Turnstile](https://dash.cloudflare.com/?to=/:account/turnstile) widget for that domain (free). Without its secret nobody can log in, which is on purpose.

## Set it up

```bash
mkdir fetch && cd fetch
curl -fsSLO https://raw.githubusercontent.com/rexsystems/fetch/main/deploy/docker-compose.yml
curl -fsSLO https://raw.githubusercontent.com/rexsystems/fetch/main/deploy/Caddyfile
curl -fsSLO https://raw.githubusercontent.com/rexsystems/fetch/main/deploy/updater.sh
curl -fsSL https://raw.githubusercontent.com/rexsystems/fetch/main/deploy/.env.example -o .env
nano .env            # the domain, BASE_URL and the Turnstile keys at least
docker compose up -d
```

Open the domain. Sign up, then make yourself the admin:

```bash
docker compose exec fetch node server/sql.mjs "UPDATE users SET role = 'admin' WHERE username = ?" YOUR_NAME
```

If the image can't be pulled, the package on GitHub is private: make it public under the repository's **Packages**, or run `docker login ghcr.io` on the server with a token that may read packages.

## Moving from Cloudflare

`server/import.mjs` copies every row of the D1 database and every file in R2 to the server. `wrangler d1 export` can't do this, because it stops at the search index.

1. Make a Cloudflare API token with **D1 Read** and **Workers R2 Storage Read** (My Profile, API Tokens).
2. On the server, before anyone uses the new copy:

```bash
docker compose run --rm -e CLOUDFLARE_API_TOKEN=... -e CLOUDFLARE_ACCOUNT_ID=... fetch node server/import.mjs
docker compose up -d
```

It can run again: rows are replaced and files already there are skipped. To switch with nothing lost, run it once ahead of time, then again right before you point the DNS at the server.

## Updates

Nothing to do: the updater checks every `UPDATE_EVERY` seconds (60 by default). To see what it did, `docker compose logs updater`. A version that failed once isn't tried again; the next push brings a new one.

To stay on one version, set `FETCH_IMAGE=ghcr.io/rexsystems/fetch:1.2.0` in `.env`. To update Caddy and the updater itself now and then: `docker compose pull caddy updater && docker compose up -d`.

## Backups

The updater makes one before every update and every night at 03:00 UTC, in `./backups`, and keeps the last `KEEP_BACKUPS` (14). Each one has a copy of every database and `files.tar.gz` with the uploads. Copy that folder somewhere else too, for example with `rclone` to another provider.

To restore one:

```bash
docker compose stop fetch
docker run --rm -v fetch_data:/data -v "$PWD/backups/20270101-030000:/b:ro" alpine sh -c \
  'cd /data && tar -xzf /b/files.tar.gz && cp -r /b/d1 /b/do /b/r2 /data/ 2>/dev/null; chown -R 1000:1000 /data'
docker compose start fetch
```

## Behind Cloudflare's proxy

You can keep Cloudflare in front of the server for free: turn on the orange cloud for the DNS record, and set `TRUSTED_PROXIES` in `.env` to Cloudflare's ranges (the list is in `.env.example`). Visitors then reach Cloudflare's network first, which caches files and keeps attacks off your server, and Fetch still sees each visitor's own address.

## Running it without Docker

Build with `sh scripts/build.sh && node server/options.mjs`, then start `node server/serve.mjs` with the same settings as environment variables and `DATA` set to a folder. It listens on `PORT` (8787).
