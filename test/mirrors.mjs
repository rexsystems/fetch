// Plugins that Fetch adds itself, and authors claiming them. Runs the built Worker (npm run build first) with stand-ins for Modrinth and GitHub.
import { createHash, randomBytes } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { zipSync, strToU8 } from "fflate";
const PORT = 8799, B = `http://localhost:${PORT}`;
const dir = mkdtempSync(join(tmpdir(), "fetch-mirrors-"));
Object.assign(process.env, { DATA: dir, BASE_URL: B, GITHUB_ID: "app", GITHUB_SECRET: "secret" });
execFileSync("node", ["server/options.mjs"], { stdio: "inherit" });
const { open, migrate } = await import("../server/runtime.mjs");
let bad = 0;
const ok = (c, m, extra) => { if (!c) bad++; console.log(c ? "ok  " : "FAIL", m, c ? "" : extra ?? ""); };

// ---- Modrinth and GitHub, as far as Fetch asks them
const jar = (name, code = "") => zipSync({ "plugin.yml": strToU8(`name: ${name}\nversion: 1\nmain: a.B\napi-version: 1.21\n`), "a/B.class": strToU8("fine " + name + code) });
const files = new Map(), mrVersions = {}, repoFiles = new Map(), asked = [];
let down = false;
const version = (project, id, number, loaders, date, data, type = "release", hash) => {
  const url = `https://cdn.modrinth.com/data/${project}/${id}.jar`;
  files.set(url, data);
  (mrVersions[project] ??= []).push({ id, version_number: number, version_type: type, game_versions: ["1.21.4", "1.21.5", "24w01a"], loaders, date_published: date, files: [{ url, filename: `${id}.jar`, primary: true, hashes: { sha512: hash ?? createHash("sha512").update(data).digest("hex") } }] });
};
const mrProject = (id, slug, title, license, source_url, more = {}) => ({ id, slug, title, project_type: "mod", description: `${title} does something for servers.`, body: "The author's own long text", categories: ["management", "utility"], loaders: ["paper", "velocity"], icon_url: null, license: { id: license }, source_url, issues_url: null, wiki_url: null, discord_url: null, downloads: 5, client_side: "unsupported", server_side: "required", ...more });
const projects = {
  luckperms: mrProject("LPLPLPLP", "luckperms", "LuckPerms", "MIT", "https://github.com/LuckPerms/LuckPerms"),
  closed: mrProject("CLOSED00", "closed", "Closed", "LicenseRef-All-Rights-Reserved", "https://github.com/a/closed"),
  norepo: mrProject("NOREPO00", "norepo", "No repo", "MIT", null),
  swapped: mrProject("SWAPPED0", "swapped", "Swapped", "MIT", "https://github.com/a/swapped"),
  fakeperms: mrProject("FAKEPERM", "fakeperms", "Fake perms", "MIT", "https://github.com/a/fake"),
  amod: mrProject("AMOD0000", "amod", "A mod", "MIT", "https://github.com/a/mod", { loaders: ["fabric"] }),
};
version("LPLPLPLP", "v1bukkit", "5.5", ["bukkit", "paper", "folia"], "2026-01-01T00:00:01Z", jar("LuckPerms", 1));
version("LPLPLPLP", "v1bungee", "5.5", ["bungeecord"], "2026-01-01T00:00:02Z", jar("LuckPerms", 2));
version("LPLPLPLP", "v1velo", "5.5", ["velocity"], "2026-01-01T00:00:03Z", jar("LuckPerms", 3));
version("SWAPPED0", "sw", "1", ["paper"], "2026-01-01T00:00:01Z", jar("Swapped"), "release", "00".repeat(64));
version("FAKEPERM", "fk", "1", ["paper"], "2026-01-01T00:00:01Z", jar("LuckPerms", "fake"));
files.set("https://github.com/MilkBowl/Vault/releases/download/1.7.3/Vault.jar", jar("Vault"));
const accounts = { boss: { id: 11, login: "boss" }, stranger: { id: 12, login: "stranger" } };
const outbound = async (req) => {
  const u = new URL(req.url), text = (t, s = 200) => new Response(t, { status: s }), json = (j) => Response.json(j);
  asked.push(u.host + u.pathname);
  if (files.has(u.origin + u.pathname)) return new Response(files.get(u.origin + u.pathname));
  if (u.host === "api.modrinth.com") {
    if (down) return text("", 503);
    const [, , , id, what] = u.pathname.split("/"), p = projects[id] ?? Object.values(projects).find((x) => x.id === id);
    if (!p) return text("", 404);
    return json(what === "version" ? (mrVersions[p.id] ?? []).toReversed() : p);
  }
  if (u.host === "raw.githubusercontent.com") { const t = repoFiles.get(u.pathname); return t === undefined ? text("", 404) : text(t); }
  if (u.host === "github.com" && u.pathname === "/login/oauth/access_token") return json({ access_token: new URLSearchParams(await req.text()).get("code") });
  if (u.host === "github.com" && u.pathname.endsWith("/releases.atom")) return text(`<feed><entry><link href="https://github.com/MilkBowl/Vault/releases/tag/1.7.3"/><content type="html">Fixes</content></entry></feed>`);
  if (u.host === "github.com" && u.pathname.includes("/expanded_assets/")) return text(`<a href="/MilkBowl/Vault/releases/download/1.7.3/Vault.jar">Vault.jar</a>`);
  if (u.host === "api.github.com") {
    const who = accounts[req.headers.get("Authorization").slice(7)];
    if (u.pathname === "/user") return json(who);
    return json({ owner: { id: 99 }, permissions: { admin: who.login === "boss", push: true, pull: true } });
  }
  return text("", 404);
};
repoFiles.set("/MilkBowl/Vault/HEAD/license.txt", "GNU LESSER GENERAL PUBLIC LICENSE Version 3, 29 June 2007");
repoFiles.set("/MilkBowl/Vault/HEAD/README.md", "# Vault\n\nA permissions, chat and economy API to give plugins easy hooks into these systems. For Bukkit, Spigot and Paper servers.");

const mf = open({ port: PORT, more: { outboundService: outbound } });
await mf.ready;
await migrate(mf);
const db = await mf.getD1Database("DB");
const all = async (q, ...a) => (await db.prepare(q).bind(...a).all()).results;
const worker = await mf.getWorker();
const timer = () => worker.scheduled({ cron: "*/5 * * * *" });
class Client {
  jar = new Map(); ip = randomBytes(4).join(".");
  async req(method, path, body) {
    const r = await fetch(B + path, { method, body, redirect: "manual", headers: { Origin: B, Cookie: [...this.jar].map(([k, v]) => `${k}=${v}`).join("; "), "CF-Connecting-IP": this.ip } });
    for (const c of r.headers.getSetCookie()) { const [, k, v] = c.match(/^([^=]+)=([^;]*)/); v ? this.jar.set(k, v) : this.jar.delete(k); }
    return { s: r.status, loc: r.headers.get("location"), t: await r.text() };
  }
  get(p) { return this.req("GET", p); }
  post(p, f = {}) { return this.req("POST", p, new URLSearchParams(f)); }
}
const signup = async (n) => { const c = new Client(), r = await c.post("/signup", { username: n, password: "correct horse battery" }); ok(r.s === 200, `sign up ${n}`, r.s); c.name = n; return c; };
const [chief, author, thief] = [await signup("chief"), await signup("author"), await signup("thief")];
await db.prepare("UPDATE users SET role = 'admin' WHERE username = 'chief'").run();
const mirror = async (r) => (await all("SELECT m.*, p.slug, p.status AS pstatus FROM mirrors m LEFT JOIN projects p ON p.id = m.project_id WHERE m.ref = ?", r))[0];
const until = async (done, max = 12) => { for (let i = 0; i < max; i++) { if (await done()) return true; await timer(); } return done(); };
// Answers are cached for a short while, so every question is a new one.
let asks = 0;
const api = async (p, i) => (await fetch(`${B}/api/v1${p}${p.includes("?") ? "&" : "?"}_=${++asks}`, i)).json();

try {
  ok((await thief.post("/admin/mirrors", { do: "popular" })).s === 404, "only an admin adds them");
  ok((await chief.post("/admin/mirrors", { link: "https://evil.com/x" })).s === 400, "only from Modrinth and GitHub");
  for (const link of ["https://modrinth.com/plugin/luckperms", "https://github.com/MilkBowl/Vault"]) ok((await chief.post("/admin/mirrors", { link })).s === 303, `add ${link}`);
  await until(async () => (await all("SELECT count(*) n FROM versions v JOIN mirrors m ON m.project_id = v.project_id WHERE m.ref = 'luckperms' AND v.status = 'published'"))[0].n === 3 && (await mirror("MilkBowl/Vault")).status === "on");
  let m = await mirror("luckperms");
  ok(m.status === "on" && m.pstatus === "published", "LuckPerms is here", JSON.stringify(m));
  const lp = await api(`/project/${m.project_id}`);
  ok(lp.mirror?.made_by === "LuckPerms" && lp.mirror.url === "https://modrinth.com/plugin/LPLPLPLP" && lp.ai === null && lp.license === "MIT" && lp.author === "Fetch", "it says who made it and where it's from", JSON.stringify(lp));
  ok(!lp.description.includes("The author's own long text") && lp.description.includes("not by us"), "with our words, not a copy of the author's page");
  ok(lp.slug === "luckperms", "at the address people know", lp.slug);
  const vs = await api(`/project/${m.project_id}/versions`);
  ok(vs.length === 3 && new Set(vs.map((v) => v.number)).size === 3 && ["paper", "bungeecord", "velocity"].every((l) => vs.some((v) => v.loaders.includes(l))), "a version for every loader, also when they share a number", JSON.stringify(vs.map((v) => [v.number, v.loaders])));
  const vault = await mirror("MilkBowl/Vault");
  ok(vault.pstatus === "published" && (await api(`/project/${vault.project_id}`)).mirror.made_by === "MilkBowl", "Vault is here, from GitHub", JSON.stringify(vault));
  let r = await author.get(`/plugin/${m.slug}`);
  ok(r.t.includes("Is this yours?") && r.t.includes("added by") && r.t.includes(`/claim/${m.project_id}`), "its page offers it to the author");
  ok((await author.get("/plugins")).t.includes("by LuckPerms"), "and lists show who made it");

  for (const x of ["closed", "norepo", "swapped", "fakeperms", "amod", "nothere"]) await chief.post("/admin/mirrors", { link: `https://modrinth.com/plugin/${x}` });
  await until(async () => (await all("SELECT count(*) n FROM mirrors WHERE status IN ('waiting','running')"))[0].n === 0);
  for (const [x, why] of [["closed", "license"], ["norepo", "GitHub"], ["swapped", "None of its files"], ["fakeperms", "same plugin name"], ["amod", "isn't a plugin"], ["nothere", "doesn't know"]]) { const y = await mirror(x); ok(y.status === "refused" && y.note.includes(why) && !y.project_id, `${x} isn't added`, JSON.stringify(y)); }
  ok((await all("SELECT count(*) n FROM projects"))[0].n === 2, "and leaves nothing behind");
  r = await chief.get("/admin/mirrors");
  ok(r.t.includes("Not added") && r.t.includes("Try again") && r.t.includes("LuckPerms"), "the admin page shows how it went");

  // A dependency finds it
  await db.prepare("UPDATE versions SET depends = '[{\"name\":\"Vault\",\"required\":true}]' WHERE id = ?").bind(vs[0].id).run();
  ok((await api(`/version/${vs[0].id}`)).depends[0].project_id === vault.project_id, "a plugin that needs Vault points to it");

  // New versions
  version("LPLPLPLP", "v2bukkit", "5.6", ["bukkit", "paper", "folia"], "2026-02-01T00:00:01Z", jar("LuckPerms", 4));
  const count = async () => (await all("SELECT count(*) n FROM versions WHERE project_id = ?", m.project_id))[0].n;
  await timer();
  ok((await count()) === 3, "not looked at again right away");
  await db.prepare("UPDATE mirrors SET checked_at = 1 WHERE ref = 'luckperms'").run();
  await timer();
  ok((await count()) === 4 && (await api(`/project/${m.project_id}/latest?loader=paper`)).number === "5.6", "a new version comes over", await count());
  down = true;
  await db.prepare("UPDATE mirrors SET checked_at = 1 WHERE ref = 'luckperms'").run();
  await timer();
  m = await mirror("luckperms");
  ok(m.status === "on" && m.pstatus === "published" && (await count()) === 4, "Modrinth being down changes nothing", JSON.stringify(m));
  down = false;

  // Claiming with a file
  ok((await new Client().get(`/claim/${m.project_id}`)).s === 302, "claiming takes an account");
  const code = (await author.get(`/claim/${m.project_id}`)).t.match(/fetch-claim-[0-9a-f]{24}/)?.[0], other = (await thief.get(`/claim/${m.project_id}`)).t.match(/fetch-claim-[0-9a-f]{24}/)?.[0];
  ok(code && other && code !== other, "everyone has their own code");
  ok((await author.post(`/claim/${m.project_id}`)).s === 400, "not without the file");
  repoFiles.set("/LuckPerms/LuckPerms/HEAD/.github/fetch.txt", code + "\n");
  ok((await thief.post(`/claim/${m.project_id}`)).s === 400, "someone else's code is no use");
  r = await author.post(`/claim/${m.project_id}`);
  ok(r.s === 303 && r.loc.startsWith(`/manage/${m.project_id}`), "with it, the project is theirs", r.s + r.t.slice(0, 200));
  const now = await api(`/project/${m.project_id}`);
  ok(now.author === "author" && now.mirror === null && now.downloads === lp.downloads, "under their name", JSON.stringify(now));
  ok((await author.get(`/manage/${m.project_id}`)).s === 200 && (await thief.post(`/claim/${m.project_id}`)).s === 404, "and nobody else can claim it now");
  version("LPLPLPLP", "v3bukkit", "5.7", ["paper"], "2026-03-01T00:00:01Z", jar("LuckPerms", 5));
  await db.prepare("UPDATE mirrors SET checked_at = 1 WHERE ref = 'luckperms'").run();
  await timer();
  ok((await count()) === 4 && (await mirror("luckperms")).status === "claimed", "Fetch leaves it alone from then on");

  // Claiming with GitHub
  const trip = async (c, account) => { const go = await c.post(`/claim/${vault.project_id}/github`); const s = new URL(go.loc); ok(s.host === "github.com", "off to GitHub", go.loc); return c.get(`/login/github/back?code=${account}&state=${s.searchParams.get("state")}`); };
  r = await trip(thief, "stranger");
  ok(r.s === 403 && r.t.includes("doesn't run") && (await api(`/project/${vault.project_id}`)).author === "Fetch", "being able to push isn't enough", r.s);
  r = await trip(author, "boss");
  ok(r.s === 303 && (await api(`/project/${vault.project_id}`)).author === "author", "an admin of the repository gets it", r.s + (r.loc ?? ""));
  ok((await all("SELECT count(*) n FROM logins"))[0].n === 0, "and their GitHub account isn't kept");
  ok((await all("SELECT sync FROM projects WHERE id = ?", vault.project_id))[0].sync === "", "its releases stop coming over by themselves");
  ok((await all("SELECT count(*) n FROM notifications WHERE title LIKE 'author claimed%'"))[0].n === 2, "admins hear about it");
  ok((await new Client().post("/login", { username: "Fetch", password: "" })).s >= 400, "nobody logs in as Fetch");
  // Added again, they stay the author's.
  await chief.post("/admin/mirrors", { do: "popular" });
  ok((await mirror("luckperms")).status === "claimed" && (await all("SELECT count(*) n FROM mirrors WHERE status = 'waiting'"))[0].n > 10, "the popular ones are queued, claimed ones aren't taken back");
} finally { await mf.dispose(); rmSync(dir, { recursive: true, force: true }); }
console.log(bad ? `\n${bad} failed` : "\nall good");
process.exit(bad ? 1 : 0);
