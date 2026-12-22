import { Hono, type Context } from "hono";
import { getCookie } from "hono/cookie";
import { cors } from "hono/cors";
import type { AppEnv, Env, User } from "./env";
import {
  USER_COLS, checkPassword, createToken, endSession, getUserById, hashPassword, isMod, clientIp, limitAuth, limitWrite, loadUser, logIn, needUser, recover, sameOrigin, signUp, startSession, verifyPassword,
} from "./lib/auth";
import { AI_LABEL, MAX_IMAGE, TYPES, type ProjectType } from "./lib/catalog";
import { renderMarkdown } from "./lib/markdown";
import * as P from "./lib/projects";
import { importsOf, queueImport, runImports } from "./lib/github";
import { importModrinth, linkModrinth, listModrinth, modrinthCode } from "./lib/remote";
import * as S from "./lib/social";
import { UserError, parseJson, randomId } from "./lib/util";
import * as A from "./views/account";
import * as Pg from "./views/pages";
import * as St from "./views/studio";
import { Layout, media, projectUrl } from "./views/ui";

type C = Context<AppEnv>;
type LayoutExtra = { description?: string; path?: string; image?: string; noindex?: boolean; error?: string; current?: string; status?: number; home?: boolean };

const NOTICES: Record<string, string> = {
  saved: "Saved.", created: "Draft created. Add a version and a description next.", published: "Published. It's public now.", review: "Sent for review. A moderator will look at it.",
  withdrawn: "It's private again.", deleted: "Deleted.", reported: "Thanks. A moderator will read your report.", imported: "Imported as a draft.", linked: "Your Modrinth account is linked.",
  done: "Done.", discarded: "Suggestions discarded.", revoked: "Disconnected.", password: "Password changed.", listed: "Your lists are saved.", queued: "On it. This takes a few seconds.",
};

const page = async (c: C, title: string, body: unknown, x: LayoutExtra = {}) => {
  const key = c.req.query("m"), user = c.get("user");
  const unseen = user ? await S.unseenCount(c.env, user.id) : 0;
  return c.html(
    <Layout title={title} user={user} unseen={unseen} theme={c.get("theme")} base={c.env.BASE_URL} notice={key ? NOTICES[key] : undefined} {...x}>{body as never}</Layout>,
    (x.status ?? 200) as 200,
  );
};

const form = async (c: C) => {
  const f = await c.req.formData();
  return { get: (k: string) => { const v = f.get(k); return typeof v === "string" ? v : ""; }, all: (k: string) => f.getAll(k).filter((v): v is string => typeof v === "string") };
};
const safeNext = (n: string | undefined) => (n && /^\/(?![\/\\])[^\s\\]*$/.test(n) ? n : "/manage");

export const app = new Hono<AppEnv>();

app.use("*", async (c, next) => {
  await next();
  const h = c.res.headers;
  h.set("X-Content-Type-Options", "nosniff");
  h.set("Referrer-Policy", "strict-origin-when-cross-origin");
  h.set("Strict-Transport-Security", "max-age=31536000");
  if (h.get("Content-Type")?.startsWith("text/html")) {
    h.set("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' https: data:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'");
    h.set("X-Frame-Options", "DENY");
    if (!h.has("Cache-Control")) h.set("Cache-Control", "private, no-store");
  }
});

// ---------------------------------------------------------------- files (no session needed for public ones)

app.get("/media/:key{[A-Za-z0-9]+\\.(png|jpg|gif|webp)}", async (c) => {
  const obj = await c.env.FILES.get(`media/${c.req.param("key")}`);
  if (!obj) return c.text("Not found", 404);
  const h = new Headers();
  obj.writeHttpMetadata(h);
  h.set("ETag", obj.httpEtag);
  h.set("Cache-Control", "public, max-age=31536000, immutable");
  return new Response(obj.body, { headers: h });
});

/** One-time upload links made for an AI. The link itself is the permission, so there's no cookie or origin check. */
app.put("/upload/:token{[A-Za-z0-9]{40}}", async (c) => {
  const t = await P.takeUploadLink(c.env, c.req.param("token"));
  const user = t && (await getUserById(c.env, t.user_id));
  if (!t || !user) return c.json({ error: "This upload link has expired or was already used. Ask for a new one." }, 404);
  await limitWrite(c.env, user.id);
  if (t.kind === "file") {
    const { project, version } = await P.getOwnVersion(c.env, t.target_id, user);
    const r = await uploadBody(c, project, version);
    return c.json({ ok: r.verdict !== "blocked", check: r.verdict, findings: r.findings, detected: r.detected });
  }
  const project = await P.getOwnProject(c.env, t.target_id, user);
  const data = await imageBody(c);
  if (t.kind === "icon") await P.setIcon(c.env, project, data, "mcp");
  else await P.addGalleryImage(c.env, project, data, c.req.query("title") ?? "", "mcp");
  return c.json({ ok: true });
});

async function uploadBody(c: C, p: P.Project, v: P.Version) {
  const size = Number(c.req.header("Content-Length"));
  if (!c.req.raw.body || !size) throw new UserError("The upload has to say how big the file is. Send it as a plain file, not as a stream.");
  return P.storeFile(c.env, p, v, c.req.query("name") ?? "", c.req.raw.body as ReadableStream<Uint8Array>, size);
}
async function imageBody(c: C): Promise<Uint8Array> {
  if (Number(c.req.header("Content-Length") ?? 0) > MAX_IMAGE) throw new UserError("Images can be up to 4 MB.", 413);
  return new Uint8Array(await c.req.arrayBuffer());
}

// ---------------------------------------------------------------- public API

const api = new Hono<AppEnv>();
api.use("*", cors({ origin: "*", allowMethods: ["GET"] }));
const apiProject = (env: Env, p: P.Project, tags: { category: string[]; loader: string[]; game: string[] }, full = false) => ({
  id: p.id, slug: p.slug, type: p.type, title: p.title, summary: p.summary, ...(full ? { description: p.body, links: parseJson(p.links, {}), ai_note: p.ai_note } : {}),
  author: p.owner, ai: p.ai_stated ? p.ai : null, license: p.license, categories: tags.category, loaders: tags.loader, game_versions: tags.game, downloads: p.downloads, follows: p.follows,
  icon: p.icon_key ? env.BASE_URL + media(p.icon_key) : null, published_at: p.published_at && new Date(p.published_at).toISOString(), updated_at: new Date(p.updated_at).toISOString(), url: env.BASE_URL + projectUrl(p),
});
const apiVersion = (env: Env, v: P.Version) => ({
  id: v.id, project_id: v.project_id, number: v.number, channel: v.channel, changelog: v.changelog, loaders: parseJson(v.loaders, []), game_versions: parseJson(v.game_versions, []), depends: parseJson(v.depends, []), downloads: v.downloads,
  published_at: v.published_at && new Date(v.published_at).toISOString(), file: v.file_id && { name: v.file_name, size: v.file_size, sha512: v.sha512, url: env.BASE_URL + Pg.dlUrl(v) },
});
api.get("/search", async (c) => {
  const s = readSearch(c, c.req.query("type"));
  const r = await P.search(c.env, { ...s, categories: c.req.queries("category"), loaders: c.req.queries("loader"), games: c.req.queries("version"), limit: Number(c.req.query("limit")) || 20 });
  const tags = await P.getTags(c.env, r.hits.map((p) => p.id));
  return c.json({ total: r.total, page: r.page, pages: r.pages, projects: r.hits.map((p) => apiProject(c.env, p, tags.get(p.id)!)) });
});
api.get("/project/:ref", async (c) => {
  const p = await P.getProject(c.env, c.req.param("ref"), null);
  return c.json(apiProject(c.env, p, (await P.getTags(c.env, [p.id])).get(p.id)!, true));
});
api.get("/project/:ref/versions", async (c) => {
  const p = await P.getProject(c.env, c.req.param("ref"), null);
  return c.json((await P.getVersions(c.env, p, null)).map((v) => apiVersion(c.env, v)));
});
api.get("/file/:hash{[a-f0-9]{128}}", async (c) => {
  const id = await c.env.DB.prepare("SELECT v.id FROM files f JOIN versions v ON v.id = f.version_id JOIN projects p ON p.id = v.project_id WHERE f.sha512 = ? AND v.status = 'published' AND p.status = 'published' LIMIT 1").bind(c.req.param("hash")).first<string>("id");
  if (!id) throw new UserError("No public file has that hash.", 404);
  return c.json(apiVersion(c.env, await P.getVersion(c.env, id)));
});
app.route("/api/v1", api);

// ---------------------------------------------------------------- everything below knows who you are

app.use("*", sameOrigin, loadUser);

app.get("/dl/:vid/:name", async (c) => {
  const v = await P.getVersion(c.env, c.req.param("vid"));
  const user = c.get("user");
  const p = await P.getProject(c.env, v.project_id, user);
  if (!v.r2_key || (v.status !== "published" && !P.canEdit(p, user))) throw new UserError("There's no file here.", 404);
  const obj = await c.env.FILES.get(v.r2_key);
  if (!obj) throw new UserError("There's no file here.", 404);
  if (v.status === "published" && p.status === "published") c.executionCtx.waitUntil(P.countDownload(c.env, v, clientIp(c)));
  return new Response(obj.body, { headers: {
    "Content-Type": p.type === "plugin" ? "application/java-archive" : "application/zip", "Content-Length": String(obj.size),
    "Content-Disposition": `attachment; filename="${v.file_name!.replace(/"/g, "")}"`, "Cache-Control": "private, no-store", "Access-Control-Allow-Origin": "*",
  } });
});

const readSearch = (c: C, type?: string): P.SearchParams => ({
  type, q: c.req.query("q")?.slice(0, 100), categories: c.req.queries("c"), loaders: c.req.queries("l"), games: c.req.queries("v"), ai: c.req.query("ai") || undefined, sort: c.req.query("sort"), page: Number(c.req.query("page")) || 1,
});

app.get("/", async (c) => {
  const [a, b, known, counts] = await Promise.all([P.search(c.env, { sort: "downloads", limit: 7 }), P.search(c.env, { sort: "updated", limit: 7 }), P.gameVersions(c.env), S.siteCounts(c.env)]);
  const lead = a.hits[0] ?? null;
  const fresh = b.hits.filter((p) => p.id !== lead?.id).slice(0, 6), popular = a.hits.slice(1, 6);
  const [tags, versions] = await Promise.all([P.getTags(c.env, [...new Set([...a.hits, ...b.hits].map((p) => p.id))]), lead ? P.getVersions(c.env, lead, null) : []]);
  const leadVersion = versions.find((v) => v.channel === "release" && v.file_id) ?? versions.find((v) => v.file_id) ?? null;
  return page(c, "Fetch", <Pg.Home lead={lead} leadVersion={leadVersion} popular={popular} fresh={fresh} tags={tags} known={known} base={c.env.BASE_URL} user={c.get("user")} categories={counts.categories.slice(0, 18)} />, { path: "/", home: true });
});

const discover = (type: ProjectType | null, title: string) => async (c: C) => {
  const s = readSearch(c, type ?? undefined);
  const [r, known] = await Promise.all([P.search(c.env, s), P.gameVersions(c.env)]);
  const tags = await P.getTags(c.env, r.hits.map((p) => p.id));
  return page(c, title, <Pg.Discover type={type} s={s} {...r} tags={tags} known={known} cards={getCookie(c, "view") === "cards"} />, { current: type ?? undefined, noindex: !!new URL(c.req.url).search });
};
app.get("/plugins", discover("plugin", "Plugins"));
app.get("/resource-packs", discover("resourcepack", "Resource packs"));
app.get("/datapacks", discover("datapack", "Datapacks"));
app.get("/search", discover(null, "Search"));

for (const type of TYPES) {
  const show = (tab: "about" | "versions" | "changes" | "gallery" | "version") => async (c: C) => {
    const user = c.get("user");
    const p = await P.getProject(c.env, c.req.param("slug")!, user);
    if (p.type !== type || p.slug !== c.req.param("slug")) return c.redirect(projectUrl(p), 301);
    const [versions, gallery, tags, known, f] = await Promise.all([
      P.getVersions(c.env, p, user), P.getGallery(c.env, p.id), P.getTags(c.env, [p.id]), P.gameVersions(c.env),
      user ? c.env.DB.prepare("SELECT 1 FROM follows WHERE user_id = ? AND project_id = ?").bind(user.id, p.id).first() : null,
    ]);
    const version = tab === "version" ? versions.find((v) => v.id === c.req.param("vid")) : undefined;
    if (tab === "version" && !version) throw new UserError("There's no version here.", 404);
    if (tab === "gallery" && !gallery.length) return c.redirect(projectUrl(p), 302);
    const [lists, holding, others] = await Promise.all([
      user ? S.collectionsOf(c.env, user.id, true) : [], user ? S.listsHolding(c.env, user.id, p.id) : new Set<string>(),
      tab === "about" ? c.env.DB.prepare("SELECT p.*, u.username AS owner FROM projects p JOIN users u ON u.id = p.owner_id WHERE p.owner_id = ? AND p.id != ? AND p.status = 'published' ORDER BY p.downloads DESC, p.updated_at DESC LIMIT 4").bind(p.owner_id, p.id).all<P.Project>() : null,
    ]);
    return page(c, version ? `${p.title} ${version.number}` : p.title, <Pg.ProjectPage p={p} versions={versions} gallery={gallery} tags={tags.get(p.id)!} known={known} user={user} following={!!f} tab={tab} version={version} lists={lists.map((x) => ({ c: x, on: holding.has(x.id) }))} more={others?.results ?? []} />,
      { description: p.summary, path: projectUrl(p), image: p.icon_key ? media(p.icon_key) : undefined, noindex: p.status !== "published", current: type });
  };
  app.get(`/${type}/:slug`, show("about"));
  app.get(`/${type}/:slug/versions`, show("versions"));
  app.get(`/${type}/:slug/changes`, show("changes"));
  app.get(`/${type}/:slug/gallery`, show("gallery"));
  app.get(`/${type}/:slug/version/:vid`, show("version"));
  app.post(`/${type}/:slug/follow`, async (c) => {
    const user = needUser(c), f = await form(c);
    await limitWrite(c.env, user.id);
    const p = await P.getProject(c.env, c.req.param("slug"), user);
    await P.setFollow(c.env, user, p, f.get("on") === "1");
    if (c.req.header("Accept")?.includes("application/json")) return c.json({ following: f.get("on") === "1" });
    return c.redirect(projectUrl(p), 303);
  });
  app.post(`/${type}/:slug/report`, async (c) => {
    const user = needUser(c), f = await form(c);
    await limitWrite(c.env, user.id);
    const p = await P.getProject(c.env, c.req.param("slug"), user);
    const body = f.get("body").trim().slice(0, 1000), reason = f.get("reason");
    if (body.length < 10) throw new UserError("Say a bit more about what's wrong.");
    const n = await c.env.DB.prepare("SELECT count(*) n FROM reports WHERE user_id = ? AND created_at > ?").bind(user.id, Date.now() - 86400_000).first<number>("n");
    if ((n ?? 0) >= 10) throw new UserError("You've sent 10 reports today. Try again tomorrow.", 429);
    await c.env.DB.prepare("INSERT INTO reports (id, project_id, user_id, reason, body, created_at) VALUES (?,?,?,?,?,?)")
      .bind(randomId(), p.id, user.id, ["malware", "stolen", "ai"].includes(reason) ? reason : "other", body, Date.now()).run();
    return c.redirect(`${projectUrl(p)}?m=reported`, 303);
  });
}

app.get("/user/:name", async (c) => {
  const who = await c.env.DB.prepare(`SELECT ${USER_COLS} FROM users WHERE username = ? AND banned = 0`).bind(c.req.param("name")).first<User>();
  if (!who) throw new UserError("There's nobody here with that name.", 404);
  const self = c.get("user")?.id === who.id;
  const [projects, known, lists] = await Promise.all([P.projectsOf(c.env, who.id, false), P.gameVersions(c.env), S.collectionsOf(c.env, who.id, self)]);
  return page(c, who.username, <Pg.UserPage who={who} projects={projects} tags={await P.getTags(c.env, projects.slice(0, 90).map((p) => p.id))} known={known} self={self} lists={lists} />, { path: `/user/${who.username}` });
});
app.get("/connect", (c) => page(c, "Connect your AI", <Pg.Connect base={c.env.BASE_URL} user={c.get("user")} />, { path: "/connect", current: "connect" }));
app.get("/rules", (c) => page(c, "Rules", <Pg.Rules />, { path: "/rules" }));
app.get("/privacy", (c) => page(c, "Privacy", <Pg.Privacy />, { path: "/privacy" }));
app.get("/api", (c) => page(c, "API", <Pg.ApiDocs base={c.env.BASE_URL} />, { path: "/api" }));
app.get("/robots.txt", (c) => c.text(`User-agent: *\nDisallow: /manage\nDisallow: /settings\nDisallow: /dl/\nSitemap: ${c.env.BASE_URL}/sitemap.xml\n`));
app.get("/llms.txt", (c) => c.text(`# Fetch\n\n> Free Minecraft plugins, resource packs and datapacks. AI-made work is welcome and always labelled.\n\n- MCP server (search, and make drafts for a person to publish): ${c.env.BASE_URL}/mcp\n- JSON API: ${c.env.BASE_URL}/api\n- How to connect: ${c.env.BASE_URL}/connect\n- Rules: ${c.env.BASE_URL}/rules\n`));
app.get("/sitemap.xml", async (c) => {
  const r = await c.env.DB.prepare("SELECT type, slug, updated_at FROM projects WHERE status = 'published' ORDER BY updated_at DESC LIMIT 20000").all<{ type: ProjectType; slug: string; updated_at: number }>();
  const urls = ["/", "/plugins", "/resource-packs", "/datapacks", "/connect", "/rules"].map((u) => `<url><loc>${c.env.BASE_URL}${u}</loc></url>`)
    .concat(r.results.map((p) => `<url><loc>${c.env.BASE_URL}${projectUrl(p)}</loc><lastmod>${new Date(p.updated_at).toISOString()}</lastmod></url>`));
  return c.body(`<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls.join("")}</urlset>`, 200, { "Content-Type": "application/xml" });
});

// ---------------------------------------------------------------- accounts

for (const mode of ["login", "signup", "recover"] as const) {
  const title = { login: "Log in", signup: "Sign up", recover: "Set a new password" }[mode];
  app.get(`/${mode}`, (c) => c.get("user") ? c.redirect(safeNext(c.req.query("next"))) : page(c, title, <A.AuthPage mode={mode} next={c.req.query("next")} />, { noindex: true }));
  app.post(`/${mode}`, async (c) => {
    const f = await form(c);
    const username = f.get("username").trim();
    const next = safeNext(c.req.query("next"));
    try {
      await limitAuth(c);
      if (mode === "login") {
        await startSession(c, await logIn(c.env, username, f.get("password")));
        return c.redirect(next, 303);
      }
      const r = mode === "signup" ? await signUp(c.env, username, f.get("password")) : await recover(c.env, username, f.get("code"), f.get("password"));
      await startSession(c, r.id);
      c.set("user", await getUserById(c.env, r.id));
      return page(c, "Save your recovery code", <A.RecoveryPage code={r.recovery} next={next} />, { noindex: true });
    } catch (e) {
      if (!(e instanceof UserError)) throw e;
      return page(c, title, <A.AuthPage mode={mode} next={c.req.query("next")} username={username} />, { error: e.message, status: e.status, noindex: true });
    }
  });
}
app.post("/logout", async (c) => { await endSession(c); return c.redirect("/", 303); });

app.get("/authorize", async (c) => {
  const user = c.get("user");
  const u = new URL(c.req.url);
  if (!user) return c.redirect(`/login?next=${encodeURIComponent(u.pathname + u.search)}`);
  const req = await c.env.OAUTH_PROVIDER.parseAuthRequest(c.req.raw);
  const d = await c.env.OAUTH_PROVIDER.describeConsent(req);
  const t = await c.env.OAUTH_PROVIDER.beginConsent(req);
  t.headers.forEach((v, k) => c.header(k, v, { append: true }));
  return page(c, "Allow access", <A.Authorize clientName={d.clientName.slice(0, 60)} host={d.redirectHost} handle={t.handle} user={user} />, { noindex: true });
});
app.post("/authorize", async (c) => {
  const user = needUser(c), f = await form(c), o = c.env.OAUTH_PROVIDER;
  if (f.get("choice") !== "allow") {
    const r = await o.denyConsent(c.req.raw, f.get("handle"));
    r.headers.forEach((v, k) => c.header(k, v, { append: true }));
    return c.redirect(r.redirectTo, 303);
  }
  const { request, headers } = await o.approveConsent(c.req.raw, f.get("handle"));
  const client = await o.lookupClient(request.clientId);
  const { redirectTo } = await o.completeAuthorization({ request, userId: user.id, metadata: { name: (client?.clientName ?? "An app").slice(0, 60) }, scope: ["drafts"], props: { userId: user.id } });
  headers.forEach((v, k) => c.header(k, v, { append: true }));
  return c.redirect(redirectTo, 303);
});

// ---------------------------------------------------------------- your projects

const signedIn = async (c: C, next: () => Promise<void>) => {
  if (!c.get("user")) {
    if (c.req.method === "GET") return c.redirect(`/login?next=${encodeURIComponent(new URL(c.req.url).pathname)}`);
    needUser(c);
  }
  if (c.req.method !== "GET") await limitWrite(c.env, needUser(c).id);
  await next();
};
for (const path of ["/new", "/import", "/lists", "/notifications", "/ai-answer", "/save/*", "/manage", "/manage/*", "/settings", "/settings/*", "/following"]) app.use(path, signedIn);

app.get("/new", (c) => page(c, "New project", <St.NewProject type={c.req.query("type")} />));
app.post("/new", async (c) => {
  const f = await form(c);
  const p = await P.createProject(c.env, needUser(c), { type: f.get("type"), title: f.get("title"), summary: f.get("summary"), ai: f.get("ai"), ai_note: f.get("ai_note") }, "web");
  return c.redirect(`/manage/${p.id}?m=created`, 303);
});
app.get("/following", async (c) => {
  const [r, known] = await Promise.all([
    c.env.DB.prepare("SELECT p.*, u.username AS owner FROM follows f JOIN projects p ON p.id = f.project_id JOIN users u ON u.id = p.owner_id WHERE f.user_id = ? AND p.status = 'published' ORDER BY p.updated_at DESC LIMIT 90").bind(needUser(c).id).all<P.Project>(), P.gameVersions(c.env)]);
  return page(c, "Following", <Pg.Following projects={r.results} tags={await P.getTags(c.env, r.results.map((p) => p.id))} known={known} />);
});
app.get("/manage", async (c) => {
  const projects = await P.projectsOf(c.env, needUser(c).id, true);
  return page(c, "Your projects", <St.Dashboard projects={projects} days={await S.downloadsByDay(c.env, projects.slice(0, 90).map((p) => p.id))} />);
});

app.post("/ai-answer", async (c) => {
  const f = await form(c), ai = f.get("ai");
  if (!(ai in AI_LABEL)) throw new UserError("Pick one of the answers.");
  await c.env.DB.prepare("UPDATE projects SET ai = ?, ai_stated = 1 WHERE owner_id = ? AND ai_stated = 0").bind(ai, needUser(c).id).run();
  return c.redirect("/manage?m=saved", 303);
});

app.get("/import", async (c) => page(c, "Import from GitHub", <St.Import jobs={await importsOf(c.env, needUser(c).id)} />));
app.post("/import", async (c) => {
  const f = await form(c), ai = f.get("ai"), type = f.get("type");
  if (!(ai in AI_LABEL)) throw new UserError("Say if AI was used.");
  if (!(TYPES as readonly string[]).includes(type)) throw new UserError("Say what it is.");
  await queueImport(c.env, needUser(c), f.get("repo"), type as ProjectType, ai as "none");
  c.executionCtx.waitUntil(runImports(c.env, 1));
  return c.redirect("/import?m=queued", 303);
});
app.get("/notifications", async (c) => {
  const user = needUser(c), items = await S.listNotifications(c.env, user.id);
  c.executionCtx.waitUntil(c.env.DB.prepare("UPDATE notifications SET seen = 1 WHERE user_id = ? AND seen = 0 AND created_at <= ?").bind(user.id, items[0]?.created_at ?? 0).run());
  return page(c, "Notifications", <St.Notifications items={items} />);
});

app.get("/lists", async (c) => page(c, "Your lists", <St.Lists lists={await S.collectionsOf(c.env, needUser(c).id, true)} />));
app.post("/lists", async (c) => { const f = await form(c); return c.redirect(`/list/${await S.createCollection(c.env, needUser(c), f.get("name"), f.get("about"), f.get("public") === "1")}`, 303); });
app.post("/save/:pid", async (c) => {
  const user = needUser(c), f = await form(c), p = await P.getProject(c.env, c.req.param("pid"), user);
  const [mine, holding] = await Promise.all([S.collectionsOf(c.env, user.id, true), S.listsHolding(c.env, user.id, p.id)]);
  const want = new Set(f.all("list"));
  for (const l of mine) if (want.has(l.id) !== holding.has(l.id)) await S.setInCollection(c.env, l, p, want.has(l.id));
  if (f.get("name").trim()) await S.setInCollection(c.env, await S.getCollection(c.env, await S.createCollection(c.env, user, f.get("name")), user), p, true);
  return c.redirect(`${projectUrl(p)}?m=listed`, 303);
});
app.get("/list/:id", async (c) => {
  const user = c.get("user"), list = await S.getCollection(c.env, c.req.param("id"), user);
  const [projects, known] = await Promise.all([S.collectionProjects(c.env, list.id), P.gameVersions(c.env)]);
  return page(c, list.name, <Pg.ListPage c={list} projects={projects} tags={await P.getTags(c.env, projects.map((p) => p.id))} known={known} self={user?.id === list.owner_id} />, { path: `/list/${list.id}`, noindex: !list.public, description: list.about || undefined });
});
const ownList = async (c: C) => { const user = needUser(c); await limitWrite(c.env, user.id); return S.getOwnCollection(c.env, c.req.param("id")!, user); };
app.post("/list/:id", async (c) => { const l = await ownList(c), f = await form(c); await S.updateCollection(c.env, l, f.get("name"), f.get("about"), f.get("public") === "1"); return c.redirect(`/list/${l.id}?m=saved`, 303); });
app.post("/list/:id/delete", async (c) => { await S.deleteCollection(c.env, await ownList(c)); return c.redirect("/lists?m=deleted", 303); });
app.post("/list/:id/remove", async (c) => {
  const l = await ownList(c), f = await form(c);
  await c.env.DB.prepare("DELETE FROM collection_items WHERE collection_id = ? AND project_id = ?").bind(l.id, f.get("project")).run();
  return c.redirect(`/list/${l.id}`, 303);
});

const own = (c: C) => P.getOwnProject(c.env, c.req.param("id")!, needUser(c));
const ownVersion = async (c: C) => {
  const r = await P.getOwnVersion(c.env, c.req.param("vid")!, needUser(c));
  if (r.project.id !== c.req.param("id")) throw new UserError("There's no version here.", 404);
  return r;
};

app.get("/manage/:id", async (c) => {
  const p = await own(c), user = needUser(c);
  const [versions, gallery, tagMap, days] = await Promise.all([P.getVersions(c.env, p, user), P.getGallery(c.env, p.id), P.getTags(c.env, [p.id]), S.downloadsByDay(c.env, [p.id])]);
  const tags = tagMap.get(p.id)!;
  return page(c, `Edit ${p.title}`, <A.Manage p={p} days={days} versions={versions} gallery={gallery} tags={tags} missing={P.missingForPublish(p, versions, tags.category)} user={user} />);
});
app.post("/manage/:id", async (c) => {
  const p = await own(c), f = await form(c);
  await P.updateProject(c.env, needUser(c), p, {
    title: f.get("title"), summary: f.get("summary"), body: f.get("body").replace(/\r\n/g, "\n"), categories: f.all("categories"), ai: f.get("ai"), ai_note: f.get("ai_note"), license: f.get("license"),
    links: { source: f.get("link_source"), issues: f.get("link_issues"), wiki: f.get("link_wiki"), discord: f.get("link_discord") },
  }, "web");
  return c.redirect(`/manage/${p.id}?m=saved`, 303);
});
app.post("/manage/:id/pending", async (c) => {
  const p = await own(c), f = await form(c), apply = f.get("do") === "apply";
  // The AI may have changed its suggestion after this page was opened.
  if (apply && f.get("seen").replace(/\r\n/g, "\n") !== (p.pending ?? "").replace(/\r\n/g, "\n")) throw new UserError("The suggestion changed since you opened this page. Reload it and look again.", 409);
  await P.resolvePending(c.env, p, apply);
  return c.redirect(`/manage/${p.id}?m=${apply ? "saved" : "discarded"}`, 303);
});
app.post("/manage/:id/publish", async (c) => {
  const p = await own(c);
  return c.redirect(`/manage/${p.id}?m=${await P.submitProject(c.env, needUser(c), p)}`, 303);
});
app.post("/manage/:id/withdraw", async (c) => { const p = await own(c); await P.withdraw(c.env, p); return c.redirect(`/manage/${p.id}?m=withdrawn`, 303); });
app.post("/manage/:id/delete", async (c) => {
  const p = await own(c), f = await form(c);
  if (f.get("confirm").trim() !== p.slug) throw new UserError(`Type ${p.slug} to delete the project.`);
  await P.deleteProject(c.env, p);
  return c.redirect("/manage?m=deleted", 303);
});
app.put("/manage/:id/icon", async (c) => { await P.setIcon(c.env, await own(c), await imageBody(c), "web"); return c.json({ ok: true }); });
app.put("/manage/:id/gallery", async (c) => { await P.addGalleryImage(c.env, await own(c), await imageBody(c), c.req.query("title") ?? "", "web"); return c.json({ ok: true }); });
app.post("/manage/:id/gallery/:gid/delete", async (c) => {
  const p = await own(c);
  const key = await c.env.DB.prepare("DELETE FROM gallery WHERE id = ? AND project_id = ? RETURNING r2_key").bind(c.req.param("gid"), p.id).first<string>("r2_key");
  if (key) await c.env.FILES.delete(key);
  return c.redirect(`/manage/${p.id}?m=deleted`, 303);
});

const versionForm = async (c: C) => {
  const f = await form(c);
  return { number: f.get("number"), channel: f.get("channel"), changelog: f.get("changelog").replace(/\r\n/g, "\n"), loaders: f.all("loaders"), game_versions: f.all("game_versions") };
};
app.get("/manage/:id/versions/new", async (c) => { const p = await own(c); return page(c, "New version", <A.VersionForm p={p} known={await P.gameVersions(c.env)} />); });
app.post("/manage/:id/versions/new", async (c) => {
  const p = await own(c);
  const v = await P.createVersion(c.env, p, await versionForm(c), "web");
  const url = `/manage/${p.id}/versions/${v.id}`;
  return c.req.header("Accept")?.includes("application/json") ? c.json({ url }) : c.redirect(url, 303);
});
app.get("/manage/:id/versions/:vid", async (c) => { const { project, version } = await ownVersion(c); return page(c, `${project.title} ${version.number}`, <A.VersionForm p={project} v={version} known={await P.gameVersions(c.env)} />); });
app.post("/manage/:id/versions/:vid", async (c) => {
  const { project, version } = await ownVersion(c);
  const d = await versionForm(c);
  if (!d.game_versions.length) throw new UserError("Pick at least one Minecraft version.");
  await P.updateVersion(c.env, project, version, d, "web");
  return c.redirect(`/manage/${project.id}/versions/${version.id}?m=saved`, 303);
});
app.put("/manage/:id/versions/:vid/file", async (c) => {
  const { project, version } = await ownVersion(c);
  const r = await uploadBody(c, project, version);
  return c.json({ ok: true, check: r.verdict });
});
app.post("/manage/:id/versions/:vid/publish", async (c) => {
  const { project, version } = await ownVersion(c);
  return c.redirect(`/manage/${project.id}?m=${await P.submitVersion(c.env, needUser(c), project, version)}`, 303);
});
app.post("/manage/:id/versions/:vid/delete", async (c) => { const { project, version } = await ownVersion(c); await P.deleteVersion(c.env, project, version); return c.redirect(`/manage/${project.id}?m=deleted`, 303); });

app.post("/preview", async (c) => { await limitWrite(c.env, needUser(c).id); return c.html(renderMarkdown((await c.req.text()).slice(0, 60_000))); });

// ---------------------------------------------------------------- settings

const settings = async (c: C, newToken?: string) => {
  const user = needUser(c);
  const [tokens, grants, code] = await Promise.all([
    c.env.DB.prepare("SELECT id, name, hint, created_at, last_used_at FROM tokens WHERE user_id = ? ORDER BY created_at DESC").bind(user.id).all<A.TokenRow>(),
    c.env.OAUTH_PROVIDER.listUserGrants(user.id), modrinthCode(c.env, user),
  ]);
  let modrinth: Parameters<typeof A.Settings>[0]["modrinth"] = null, error: string | undefined;
  if (user.modrinth_user) {
    try {
      const list = await listModrinth(user);
      const mine = new Set((await P.projectsOf(c.env, user.id, true)).map((p) => p.title.toLowerCase()));
      modrinth = list.map((m) => ({ id: m.project.id, title: m.project.title, type: m.type, downloads: m.project.downloads, here: mine.has(m.project.title.slice(0, 64).toLowerCase()) }));
    } catch (e) {
      if (!(e instanceof UserError)) throw e;
      modrinth = []; error = e.message;
    }
  }
  const apps = grants.items.map((g) => ({ id: g.id, name: String((g.metadata as { name?: string } | null)?.name ?? "An app"), at: g.createdAt * 1000 }));
  return page(c, "Settings", <A.Settings user={user} tokens={tokens.results} apps={apps} newToken={newToken} code={code} modrinth={modrinth} />, { error });
};
app.get("/settings", (c) => settings(c));
app.post("/settings/profile", async (c) => { const f = await form(c); await c.env.DB.prepare("UPDATE users SET bio = ? WHERE id = ?").bind(f.get("bio").trim().slice(0, 160), needUser(c).id).run(); return c.redirect("/settings?m=saved", 303); });
app.put("/settings/avatar", async (c) => { await P.setAvatar(c.env, needUser(c), await imageBody(c)); return c.json({ ok: true }); });
app.post("/settings/tokens", async (c) => { const f = await form(c); return settings(c, await createToken(c.env, needUser(c).id, f.get("name"))); });
app.post("/settings/tokens/delete", async (c) => { const f = await form(c); await c.env.DB.prepare("DELETE FROM tokens WHERE id = ? AND user_id = ?").bind(f.get("id"), needUser(c).id).run(); return c.redirect("/settings?m=deleted#tokens", 303); });
app.post("/settings/apps/revoke", async (c) => { const f = await form(c); await c.env.OAUTH_PROVIDER.revokeGrant(f.get("id"), needUser(c).id); return c.redirect("/settings?m=revoked#apps", 303); });
app.post("/settings/modrinth", async (c) => { const f = await form(c); await linkModrinth(c.env, needUser(c), f.get("name").trim()); return c.redirect("/settings?m=linked#modrinth", 303); });
app.post("/settings/modrinth/import", async (c) => {
  const f = await form(c), ai = f.get("ai");
  if (!(ai in AI_LABEL)) throw new UserError("Say how AI was used first.");
  const p = await importModrinth(c.env, needUser(c), f.get("id"), ai as "none");
  return c.redirect(`/manage/${p.id}?m=imported`, 303);
});
const confirmPassword = async (c: C, given: string) => {
  await limitAuth(c);
  const h = await c.env.DB.prepare("SELECT password_hash FROM users WHERE id = ?").bind(needUser(c).id).first<string>("password_hash");
  if (!h || !(await verifyPassword(c.env, given, h))) throw new UserError("That isn't your current password.", 401);
};
app.post("/settings/password", async (c) => {
  const f = await form(c), user = needUser(c);
  await confirmPassword(c, f.get("old"));
  checkPassword(f.get("password"));
  await c.env.DB.batch([c.env.DB.prepare("UPDATE users SET password_hash = ? WHERE id = ?").bind(await hashPassword(c.env, f.get("password")), user.id), c.env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(user.id)]);
  await startSession(c, user.id);
  return c.redirect("/settings?m=password", 303);
});
app.post("/settings/delete", async (c) => {
  const f = await form(c), user = needUser(c);
  await confirmPassword(c, f.get("password"));
  for (const p of await P.projectsOf(c.env, user.id, true)) await P.deleteProject(c.env, p);
  for (const g of (await c.env.OAUTH_PROVIDER.listUserGrants(user.id)).items) await c.env.OAUTH_PROVIDER.revokeGrant(g.id, user.id);
  await endSession(c);
  await c.env.DB.prepare("DELETE FROM users WHERE id = ?").bind(user.id).run();
  if (user.avatar_key) await c.env.FILES.delete(user.avatar_key);
  return c.redirect("/?m=deleted", 303);
});

// ---------------------------------------------------------------- moderation

const modsOnly = async (c: C, next: () => Promise<void>) => { if (!isMod(c.get("user"))) throw new UserError("There's nothing here.", 404); await next(); };
app.use("/moderation", modsOnly);
app.use("/moderation/*", modsOnly);
app.get("/moderation", async (c) => {
  const [q, r] = await Promise.all([
    c.env.DB.prepare(`SELECT p.*, u.username AS owner, (SELECT count(*) FROM versions v WHERE v.project_id = p.id AND v.status = 'review') AS waiting FROM projects p JOIN users u ON u.id = p.owner_id
      WHERE p.status = 'review' OR EXISTS (SELECT 1 FROM versions v WHERE v.project_id = p.id AND v.status = 'review' AND p.status = 'published') ORDER BY p.updated_at LIMIT 100`).all<P.Project & { waiting: number }>(),
    c.env.DB.prepare("SELECT r.id, r.reason, r.body, r.created_at, p.title, p.slug, p.type, p.id AS project_id, u.username AS reporter FROM reports r JOIN projects p ON p.id = r.project_id JOIN users u ON u.id = r.user_id WHERE r.resolved = 0 ORDER BY r.created_at LIMIT 100").all<A.ReportRow>(),
  ]);
  return page(c, "Moderation", <A.Moderation queue={q.results} reports={r.results} />);
});
app.post("/moderation/reports/:id", async (c) => { await c.env.DB.prepare("UPDATE reports SET resolved = 1 WHERE id = ?").bind(c.req.param("id")).run(); return c.redirect("/moderation?m=done", 303); });
app.get("/moderation/:id", async (c) => {
  const p = await P.getProject(c.env, c.req.param("id"), c.get("user"));
  return page(c, `Review ${p.title}`, <A.ReviewPage p={p} versions={await P.getVersions(c.env, p, c.get("user"))} html={renderMarkdown(p.body)} />);
});
app.post("/moderation/:id", async (c) => {
  const p = await P.getProject(c.env, c.req.param("id"), c.get("user")), f = await form(c), action = f.get("do");
  if (action === "takedown") await P.takeDown(c.env, p, f.get("note"));
  else {
    const waiting = (await P.getVersions(c.env, p, c.get("user"))).filter((v) => v.status === "review");
    if (waiting.map((v) => v.sha512).join(",") !== f.get("seen")) throw new UserError("The files changed since you opened this page. Reload it and look again.", 409);
    if (p.status !== "review" && !waiting.length) throw new UserError("This isn't waiting for review anymore.", 409);
    await P.reviewProject(c.env, p, action === "approve", f.get("note"));
  }
  return c.redirect("/moderation?m=done", 303);
});

// ---------------------------------------------------------------- errors

const wantsJson = (c: C) => c.req.path.startsWith("/api/") || c.req.path.startsWith("/upload/") || c.req.method === "PUT" || !!c.req.header("Accept")?.includes("application/json");
const fail = (c: C, status: number, message: string) => {
  if (wantsJson(c)) return c.json({ error: message }, status as 400);
  if (status === 401 && c.req.method === "GET") return c.redirect(`/login?next=${encodeURIComponent(c.req.path)}`);
  if (!c.get("theme")) c.set("theme", "auto");
  return page(c, status === 404 ? "Not found" : "Error", <Pg.ErrorPage status={status} message={message} />, { status, noindex: true });
};
app.notFound((c) => fail(c, 404, "The page may have moved, or the link is wrong."));
app.onError((e, c) => {
  if (e instanceof UserError) return fail(c, e.status, e.message);
  console.error(c.req.method, c.req.path, e);
  return fail(c, 500, "It's our side, not yours. Try again in a moment.");
});
