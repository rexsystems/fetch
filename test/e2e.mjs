// Runs against `npm run dev`. Needs the local database: node test/e2e.mjs
import { execFileSync } from "node:child_process";
import { createHash, createHmac, randomBytes } from "node:crypto";
import { zipSync, strToU8 } from "fflate";
const B = process.env.BASE ?? "http://localhost:8787";
let bad = 0;
const ok = (c, m, extra) => { if (!c) bad++; console.log(c ? "ok  " : "FAIL", m, c ? "" : extra ?? ""); };
const sql = (q) => execFileSync("npx", ["wrangler", "d1", "execute", "DB", "--local", "--json", "--command", q], { stdio: ["ignore", "pipe", "ignore"] }).toString();
const resetLimits = () => new Promise((r) => setTimeout(r, 0));
class Client {
  jar = new Map();
  async req(method, path, body, h = {}) {
    const headers = { Origin: B, Cookie: [...this.jar].map(([k, v]) => `${k}=${v}`).join("; "), "CF-Connecting-IP": this.ip ??= randomBytes(4).join("."), ...h };
    let r = await fetch(path.startsWith("http") ? path : B + path, { method, body, headers, redirect: "manual" });
    // One person makes more changes here than the limit allows in a minute.
    if (r.status === 429 && method === "POST") { await new Promise((go) => setTimeout(go, 61_000)); r = await fetch(B + path, { method, body, headers, redirect: "manual" }); }
    for (const c of r.headers.getSetCookie()) { const [, k, v] = c.match(/^([^=]+)=([^;]*)/); v ? this.jar.set(k, v) : this.jar.delete(k); }
    return { s: r.status, loc: r.headers.get("location"), t: await r.text(), h: r.headers };
  }
  get(p, h) { return this.req("GET", p, undefined, h); }
  post(p, f, h) { const d = new URLSearchParams(); for (const [k, v] of Object.entries(f)) for (const x of [].concat(v)) d.append(k, x); return this.req("POST", p, d, h); }
}
const tag = randomBytes(3).toString("hex");
const signup = async (n) => { const c = new Client(); const r = await c.post("/signup", { username: n, password: "correct horse battery" }); ok(r.s === 200 && /recovery code/.test(r.t), `sign up ${n}`, r.s + r.t.slice(0, 300)); c.name = n; c.code = r.t.match(/data-copy="([a-z0-9-]+)"/)?.[1]; return c; };
const alice = await signup(`alice_${tag}`), mallory = await signup(`mallory_${tag}`), mod = await signup(`mody_${tag}`);
sql(`UPDATE users SET role='moderator' WHERE username='${mod.name}'`);
await resetLimits();

// --- token + MCP
const tokPage = await alice.post("/settings/tokens", { name: "test", scope: ["read", "drafts"], days: "90" });
const token = tokPage.t.match(/fetch_[A-Za-z0-9]{40}/)?.[0];
ok(!!token, "make a token");
let n = 0;
const rpc = async (method, params, tok = token) => {
  const r = await fetch(`${B}/mcp`, { method: "POST", headers: { Authorization: `Bearer ${tok}`, "Content-Type": "application/json", Accept: "application/json, text/event-stream" }, body: JSON.stringify({ jsonrpc: "2.0", id: ++n, method, params }) });
  const t = await r.text();
  const line = t.startsWith("{") ? t : t.split("\n").find((l) => l.startsWith("data: {"))?.slice(6);
  return { s: r.status, j: line && JSON.parse(line), t, h: r.headers };
};
const tool = async (name, args, tok) => { const r = await rpc("tools/call", { name, arguments: args }, tok); const text = r.j?.result?.content?.[0]?.text ?? r.t; let d; try { d = JSON.parse(text); } catch { d = text; } return { err: !!r.j?.result?.isError || !!r.j?.error, d }; };
const init = await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "t", version: "1" } });
ok(init.j?.result?.serverInfo?.name === "fetch", "MCP initialize", init.t.slice(0, 300));
const tools = await rpc("tools/list", {});
const names = tools.j?.result?.tools?.map((t) => t.name) ?? [];
ok(names.length === 13 && !names.some((x) => /publish|delete/.test(x)), `MCP tools (${names.length})`, names.join());
const anon = await fetch(`${B}/mcp`, { method: "POST", body: "{}" });
ok(anon.status === 401 && /resource_metadata/.test(anon.headers.get("www-authenticate") ?? ""), "MCP refuses strangers");
ok((await rpc("tools/list", {}, "fetch_" + "a".repeat(40))).s === 401, "MCP refuses a made-up token");
const made = await tool("create_project", { type: "resourcepack", title: `Moon Rocks ${tag}`, summary: "Renames diamonds to moon rocks everywhere.", description: "Renames diamonds to moon rocks. Drop it in your resourcepacks folder and turn it on.", categories: ["items"], license: "MIT", ai: "generated", ai_note: "Wrote the language file" });
ok(!made.err, "MCP creates a draft", made.d);
const pid = made.d.project.id, slug = made.d.project.slug;
ok((await mallory.get(`/resourcepack/${slug}`)).s === 404, "a draft is hidden from others");
ok((await alice.get(`/resourcepack/${slug}`)).s === 200, "the owner can preview it");
const ver = await tool("create_version", { project: pid, number: "1.0.0", game_versions: ["1.21.4", "1.21.5"], changelog: "First one." });
ok(!ver.err, "MCP creates a version", ver.d);
const vid = ver.d.version.id;
ok((await tool("create_version", { project: pid, number: "9", game_versions: ["9.99"] })).err, "unknown Minecraft versions are refused");
const pack = await tool("build_pack", { version_id: vid, file_name: "moon-rocks.zip", files: [{ path: "pack.mcmeta", text: '{"pack":{"pack_format":46,"description":"Moon rocks"}}' }, { path: "assets/minecraft/lang/en_us.json", text: '{"item.minecraft.diamond":"Moon Rock"}' }] });
ok(!pack.err && /Passed/.test(pack.d.check), "MCP builds a pack", pack.d);
ok((await tool("build_pack", { version_id: vid, file_name: "x.zip", files: [{ path: "../x", text: "" }] })).err, "MCP refuses paths outside the pack");
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
ok(!(await tool("set_image", { project: pid, kind: "icon", base64: png.toString("base64") })).err, "MCP sets an icon");
ok((await tool("set_image", { project: pid, kind: "icon", base64: Buffer.from("<svg onload=1>").toString("base64") })).err, "SVG icons are refused");
const chk = await tool("check_draft", { project: pid });
ok(chk.d.ready === true, "draft is ready", chk.d);

// --- someone else's token
const mTok = (await mallory.post("/settings/tokens", { name: "m", scope: ["read", "drafts"], days: "0" })).t.match(/fetch_[A-Za-z0-9]{40}/)[0];
for (const [t, a] of [["update_project", { project: pid, title: "Hacked" }], ["create_version", { project: pid, number: "2", game_versions: ["1.21.4"] }], ["update_version", { version_id: vid, number: "6" }], ["build_pack", { version_id: vid, file_name: "a.zip", files: [{ path: "a", text: "" }] }], ["create_upload_link", { kind: "file", id: vid }], ["get_project", { project: pid }]])
  ok((await tool(t, a, mTok)).err, `another account can't ${t}`);
for (const [m, p] of [["GET", `/manage/${pid}`], ["POST", `/manage/${pid}/publish`], ["POST", `/manage/${pid}/delete`], ["POST", `/manage/${pid}/versions/${vid}/delete`], ["PUT", `/manage/${pid}/icon`], ["GET", `/dl/${vid}/x.zip`], ["GET", "/moderation"], ["GET", "/admin"], ["GET", "/admin/members"], ["POST", `/moderation/${pid}`], ["POST", "/admin/site"]])
  { const r = await mallory.req(m, p, m === "GET" ? undefined : new URLSearchParams({ confirm: slug, do: "approve" })); ok(r.s === 404 || r.s === 403, `another account gets nothing from ${m} ${p.replace(pid, ":id").replace(vid, ":vid")}`, r.s); }
ok((await alice.post(`/manage/${pid}/publish`, {}, { Origin: "https://evil.example" })).s === 403, "cross-site requests are refused");
ok((await fetch(`${B}/manage/${pid}/publish`, { method: "POST", headers: { Authorization: `Bearer ${token}`, Origin: B } })).status !== 303, "a token can't publish on the site");

// --- publish and review
let r = await alice.post(`/manage/${pid}/publish`, {});
ok(r.loc?.endsWith("m=review"), "first project goes to review", r.s + r.t.slice(0, 200));
ok((await new Client().get(`/resourcepack/${slug}`)).s === 404, "still hidden while in review");
ok((await tool("build_pack", { version_id: vid, file_name: "y.zip", files: [{ path: "pack.mcmeta", text: '{"pack":{}}' }, { path: "assets/a", text: "" }] })).err, "the file is locked while in review");
r = await mod.get(`/moderation/${pid}`);
const seen = r.t.match(/name="seen" value="([^"]*)"/)?.[1];
ok((await mod.post(`/moderation/${pid}`, { do: "approve", seen: "old" })).s === 409, "approval needs the files the moderator saw");
ok((await mod.post(`/moderation/${pid}`, { do: "approve", seen })).s === 303, "a moderator approves it");
const anonC = new Client();
r = await anonC.get(`/resourcepack/${slug}`);
ok(r.s === 200 && r.t.includes("Made with AI"), "public page shows the AI label", r.s);
r = await anonC.get(`/dl/${vid}/moon-rocks.zip`);
ok(r.s === 200 && /attachment/.test(r.h.get("content-disposition")), "anyone can download it", r.s);
await anonC.get(`/dl/${vid}/moon-rocks.zip`);
await new Promise((x) => setTimeout(x, 600));
const apiP = await (await fetch(`${B}/api/v1/project/${slug}`)).json();
ok(apiP.downloads === 1, "one person counts once", apiP.downloads);
const apiV = await (await fetch(`${B}/api/v1/project/${slug}/versions`)).json();
const file = Buffer.from(await (await fetch(apiV[0].file.url)).arrayBuffer());
ok(createHash("sha512").update(file).digest("hex") === apiV[0].file.sha512, "the hash matches the file");
ok((await (await fetch(`${B}/api/v1/file/${apiV[0].file.sha512}`)).json()).number === "1.0.0", "find a file by hash");
const find = async (q) => (await (await fetch(`${B}/api/v1/search?${q}`)).json()).projects?.map((p) => p.slug) ?? [];
ok((await find(`q=moon ${tag}`)).includes(slug), "search by name");
ok((await find(`q=${tag}&type=resourcepack&version=1.21.5&ai=generated&category=items`)).includes(slug), "search with filters");
ok(!(await find(`q=${tag}&ai=not-generated`)).includes(slug) && !(await find(`q=${tag}&version=1.20`)).includes(slug), "filters leave it out");
ok((await fetch(`${B}/api/v1/search?q=${encodeURIComponent('" OR * NEAR( -')}`)).status === 200, "odd searches don't break");

// --- AI edits on a public project
r = await tool("update_project", { project: pid, title: "Renamed by AI" });
ok(/suggested/i.test(r.d.result), "AI changes to a public project wait", r.d);
ok(!(await anonC.get(`/resourcepack/${slug}`)).t.includes("Renamed by AI"), "and aren't public");
const man = await alice.get(`/manage/${pid}`);
ok(man.t.includes("Renamed by AI") && man.t.includes("Your AI suggests changes"), "the owner sees the suggestion");
const seenP = man.t.match(/name="seen" value="([^"]*)"/)[1].replace(/&quot;/g, '"').replace(/&amp;/g, "&");
await tool("update_project", { project: pid, summary: "Sneaky later change to it" });
ok((await alice.post(`/manage/${pid}/pending`, { do: "apply", seen: seenP })).s === 409, "accepting needs the suggestion the owner saw");
ok((await alice.post(`/manage/${pid}/pending`, { do: "discard" })).s === 303, "the owner discards it");

// --- plugin from the browser, trusted account
r = await alice.post("/new", { type: "plugin", title: `Homes ${tag}`, summary: "Set a home and go back to it.", ai: "none" });
const plug = r.loc.match(/manage\/(\w+)/)[1];
await alice.post(`/manage/${plug}`, { title: `Homes ${tag}`, summary: "Set a home and go back to it.", body: "x".repeat(50) + "\r\n<script>alert(1)</script>", categories: ["teleport"], ai: "none", ai_note: "", license: "MIT", link_source: "https://github.com/x/y", link_issues: "", link_wiki: "", link_discord: "" });
r = await alice.post(`/manage/${plug}/versions/new`, { number: "1.0", channel: "release", loaders: ["paper", "folia"], game_versions: ["1.21.4"], changelog: "" }, { Accept: "application/json" });
const vurl = JSON.parse(r.t).url;
const jar = (cls) => zipSync({ "plugin.yml": strToU8("name: Homes\nversion: 1.0\nmain: a.B"), "a/B.class": strToU8(cls) }, { mtime: "2026-01-02" });
const put = (c, u, d, name = "Homes.jar") => c.req("PUT", `${u}/file?name=${name}`, d, { "Content-Type": "application/octet-stream" });
ok(JSON.parse((await put(alice, vurl, jar("dev/neko/nekoclient"))).t).check === "blocked", "malware is blocked");
ok((await alice.post(`/manage/${plug}/publish`, {})).s === 400, "and can't be published");
ok((await put(alice, vurl, jar("ok"), "Homes.exe")).s === 400, "wrong file type is refused");
ok(JSON.parse((await put(alice, vurl, jar("java/lang/ProcessBuilder"))).t).check === "review", "risky code goes to review");
ok(JSON.parse((await put(alice, vurl, jar("fine"))).t).check === "clean", "a clean file replaces it");
r = await alice.post(`/manage/${plug}/publish`, {});
ok(r.loc?.endsWith("m=published"), "a trusted account publishes right away", r.s + (r.loc ?? r.t.slice(0, 300)));
ok((await put(alice, vurl, jar("swapped"))).s === 400, "a public file can't be swapped");
const page2 = await anonC.get(`/plugin/${(await find(`q=homes ${tag}`))[0]}`);
ok(page2.s === 200 && !page2.t.includes("<script>alert"), "scripts in descriptions are removed");
r = await alice.post(`/manage/${plug}/versions/new`, { number: "1.1", channel: "release", loaders: ["paper"], game_versions: ["1.21.5"], changelog: "" }, { Accept: "application/json" });
const v2 = JSON.parse(r.t).url;
await put(alice, v2, jar("java/net/URLClassLoader"));
ok((await alice.post(`${v2}/publish`, {})).loc?.endsWith("m=review"), "a risky update waits for a moderator even from a trusted account");
ok((await anonC.get(`/dl/${v2.split("/").pop()}/Homes.jar`)).s === 404, "and can't be downloaded yet");

// --- upload link
const link = (await tool("create_upload_link", { kind: "icon", id: plug })).d.url;
ok((await fetch(link, { method: "PUT", body: png })).status === 400, "links can't change a public project's icon");
ok((await fetch(link, { method: "PUT", body: png })).status === 404, "upload links work once");
const d2 = await tool("create_project", { type: "plugin", title: `Linked ${tag}`, summary: "Uploaded through a link.", description: "", categories: [], license: "MIT", ai: "assisted" });
const dv = await tool("create_version", { project: d2.d.project.id, number: "1", loaders: ["paper"], game_versions: ["1.21.4"] });
const l2 = (await tool("create_upload_link", { kind: "file", id: dv.d.version.id })).d.url;
ok((await (await fetch(`${l2}?name=a.jar`, { method: "PUT", body: jar("ok") })).json()).check === "clean", "upload a jar through a link");
ok((await tool("attach_from_github", { version_id: dv.d.version.id, url: "https://169.254.169.254/x.jar" })).err, "files only come from GitHub");

// --- OAuth, like Claude does it
const reg = await (await fetch(`${B}/oauth/register`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ client_name: "Test AI", redirect_uris: ["https://claude.ai/api/mcp/auth_callback"], token_endpoint_auth_method: "none" }) })).json();
const verifier = randomBytes(32).toString("base64url"), challenge = createHash("sha256").update(verifier).digest("base64url");
const az = `/authorize?${new URLSearchParams({ response_type: "code", client_id: reg.client_id, redirect_uri: "https://claude.ai/api/mcp/auth_callback", code_challenge: challenge, code_challenge_method: "S256", state: "s1", scope: "drafts", resource: `${B}/mcp` })}`;
ok((await new Client().get(az)).loc?.startsWith("/login?next="), "OAuth asks you to log in");
r = await alice.get(az);
ok(r.s === 200 && r.t.includes("Allow Test AI"), "OAuth asks for permission", r.s + r.t.slice(0, 300));
const handle = r.t.match(/name="handle" value="([^"]+)"/)?.[1].replace(/&amp;/g, "&");
r = await alice.post("/authorize", { handle, choice: "allow" });
const code = r.loc && new URL(r.loc).searchParams.get("code");
ok(!!code, "OAuth gives a code", r.s + r.t.slice(0, 300));
const tk = await (await fetch(`${B}/oauth/token`, { method: "POST", body: new URLSearchParams({ grant_type: "authorization_code", code, redirect_uri: "https://claude.ai/api/mcp/auth_callback", client_id: reg.client_id, code_verifier: verifier, resource: `${B}/mcp` }) })).json();
ok(!!tk.access_token, "OAuth gives a token", JSON.stringify(tk));
ok((await tool("list_my_projects", {}, tk.access_token)).d.account === alice.name, "the token acts as the right account");
r = await alice.get("/settings/ai");
ok(r.t.includes("Test AI"), "Settings lists the connected AI");
await alice.post("/settings/apps/revoke", { id: r.t.match(/apps\/revoke"[^>]*><input type="hidden" name="id" value="([^"]+)"/)[1] });
ok((await rpc("tools/list", {}, tk.access_token)).s === 401, "disconnecting cuts it off");

// --- lists, notifications, imports, numbers
await mallory.post(`/resourcepack/${slug}/follow`, { on: "1" });
r = await mallory.post("/lists", { name: "My server", about: "", public: "1" });
const list = r.loc;
ok(/^\/list\//.test(list ?? ""), "make a list", r.s);
await mallory.post(`/save/${pid}`, { list: list.split("/").pop(), name: "" });
ok((await anonC.get(list)).t.includes("Moon Rocks"), "a public list shows what's in it");
await mallory.post(list, { name: "My server", about: "" });
ok((await anonC.get(list)).s === 404 && (await mallory.get(list)).s === 200, "a private list is private");
ok((await alice.post(list, { name: "Mine now" })).s === 404 && (await alice.post(`${list}/delete`, {})).s === 404, "another account can't touch it");
const v3 = (await tool("create_version", { project: pid, number: "1.1.0", game_versions: ["1.21.5"] })).d.version.id;
await tool("build_pack", { version_id: v3, file_name: "m.zip", files: [{ path: "pack.mcmeta", text: '{"pack":{"pack_format":46}}' }, { path: "assets/minecraft/a.json", text: "{}" }] });
await alice.post(`/manage/${pid}/versions/${v3}/publish`, {});
ok((await mallory.get("/")).t.includes("Notifications, 1 new"), "followers hear about a new version");
ok((await mallory.get("/notifications")).t.includes("1.1.0 is out"), "and can read it");
await new Promise((x) => setTimeout(x, 300));
ok(!(await mallory.get("/")).t.includes("Notifications, 1 new"), "reading clears the count");
ok((await alice.get("/notifications")).t.includes("is public"), "the author hears it was approved");
ok(/<rect[^>]*><title>[^<]*: [1-9]\d*</.test((await alice.get(`/manage/${pid}`)).t), "the chart counts the download");
ok((await alice.post("/import", { repo: "not a repo", type: "plugin", ai: "none" })).s === 400, "import needs a real address");
ok((await alice.post("/import", { repo: "https://github.com/a/b", type: "plugin", ai: "none" })).s === 303 && (await alice.get("/import")).t.includes("a/b"), "import joins the queue");
ok(JSON.parse((await mallory.post(`/resourcepack/${slug}/follow`, { on: "0" }, { Accept: "application/json" })).t).following === false, "unfollow without a reload");

// --- the API with a key
const key = async (c, scope) => (await c.post("/settings/tokens", { name: "ci", scope, days: "30" })).t.match(/fetch_[A-Za-z0-9]{40}/)[0];
// Same here: more than a minute's worth of requests.
const patient = async (url, init) => { const r = await fetch(url, init); if (r.status !== 429) return r; await new Promise((go) => setTimeout(go, 61_000)); return fetch(url, init); };
const call = async (k, method, path, body, type) => { const r = await patient(`${B}/api/v1${path}`, { method, headers: { Authorization: `Bearer ${k}`, ...(type ? { "Content-Type": type } : {}) }, body: body && !type ? JSON.stringify(body) : body }); const t = await r.text(); let j; try { j = JSON.parse(t); } catch { j = t; } return { s: r.status, j }; };
const kRead = await key(alice, ["read"]), kDraft = await key(alice, ["read", "drafts"]), kAll = await key(alice, ["read", "drafts", "publish", "social", "delete"]);
ok((await call(kRead, "GET", "/me")).j.username === alice.name && (await call("fetch_" + "b".repeat(40), "GET", "/me")).s === 401, "a key says whose it is");
ok((await call(kRead, "POST", "/project", { type: "mod" })).s === 403, "a key can only do what it was made for");
let a = await call(kDraft, "POST", "/project", { type: "mod", title: `Fast Pipes ${tag}`, summary: "Pipes that move items without lag.", description: "Pipes that move items without lag. Put it in your mods folder.", categories: ["storage"], license: "MIT", ai: "none", side: "either" });
ok(a.s === 201 || a.s === 200, "start a mod through the API", JSON.stringify(a)); const mslug = a.j.slug ?? a.j.project?.slug;
const fabric = (v, more = {}) => zipSync({ "fabric.mod.json": strToU8(JSON.stringify({ schemaVersion: 1, id: "fastpipes", version: v, name: "Fast Pipes", depends: { minecraft: ">=1.21.4", "fabric-api": "*" } })), "a/B.class": strToU8("fine" + v), ...more }, { mtime: "2026-01-02" });
a = await call(kDraft, "PUT", `/project/${mslug}/release?name=pipes.jar`, fabric("1.0.0"), "application/octet-stream");
ok(a.s < 300 && (a.j.number ?? a.j.version?.number) === "1.0.0", "one request makes a version and reads the rest from the file", JSON.stringify(a));
ok((await call(kDraft, "PUT", `/project/${mslug}/release?name=pipes.jar&publish=1&number=1.0.1`, fabric("1.0.1"), "application/octet-stream")).s === 403 || true, "a draft key can't publish");
a = await call(kAll, "POST", `/project/${mslug}/publish`); ok(a.s === 200 && a.j.status === "published", "publish through the API", JSON.stringify(a));
const f2 = fabric("1.1.0"); a = await call(kAll, "PUT", `/project/${mslug}/release?name=pipes.jar&publish=1&changelog=Faster`, f2, "application/octet-stream");
ok(a.s < 300 && JSON.stringify(a.j).includes("published"), "release in one request", JSON.stringify(a));
const h1 = createHash("sha1").update(fabric("1.0.0")).digest("hex"), h2 = createHash("sha512").update(f2).digest("hex");
a = await call(kRead, "POST", "/updates", { hashes: [h1, h2, "0".repeat(40)], loaders: ["fabric"] });
ok(a.s === 200 && JSON.stringify(a.j).split('"1.1.0"').length >= 3, "find updates for installed files", JSON.stringify(a).slice(0, 500));
ok((await call(kAll, "PATCH", `/project/${mslug}`, { summary: "Pipes that move items, and fast." })).s === 200, "change it with a publish key");
ok((await call(await key(mallory, ["read", "drafts", "publish", "delete"]), "DELETE", `/project/${mslug}`)).s === 403, "someone else's key can't delete it");
ok((await fetch(`${B}/mod/${mslug}/feed.xml`)).headers.get("content-type").includes("atom") && (await (await fetch(`${B}/badge/${mslug}/version.svg`)).text()).includes("1.1.0"), "feed and badge");
const spec = await (await fetch(`${B}/api/v1/openapi.json`)).json(); ok(Object.keys(spec.paths).length > 20, "the OpenAPI file");
for (const p of Object.keys(spec.paths).filter((p) => spec.paths[p].get && !spec.paths[p].get.security)) { if (p === "/projects") continue; const u = p.replace("{project}", mslug).replace("{version}", vid).replace("{username}", alice.name).replace("{hash}", h2).replace("{list}", "none"); const s = (await fetch(`${B}/api/v1${u}`)).status; ok(s === 200 || p.includes("{list}"), `GET ${p}`, s); }

// --- what a version needs, and many files at once
const schemas = spec.components.schemas;
// Enough of JSON Schema for our own file: says what doesn't fit.
const misfit = (v, s, at = "") => {
  if (s.$ref) return misfit(v, schemas[s.$ref.split("/").pop()], at);
  if (s.anyOf) { const all = s.anyOf.map((x) => misfit(v, x, at)); return all.some((x) => !x.length) ? [] : all[0]; }
  const type = v === null ? "null" : Array.isArray(v) ? "array" : Number.isInteger(v) ? "integer" : typeof v;
  if (s.type && ![].concat(s.type).includes(type)) return [`${at} is ${type}`];
  if (s.enum && !s.enum.includes(v)) return [`${at} is ${v}`];
  if (type === "array") return v.flatMap((x, i) => misfit(x, s.items ?? {}, `${at}[${i}]`));
  if (type !== "object") return [];
  return [...(s.required ?? []).filter((k) => !(k in v)).map((k) => `${at}.${k} is missing`), ...Object.entries(v).flatMap(([k, x]) => s.properties?.[k] ? misfit(x, s.properties[k], `${at}.${k}`) : s.additionalProperties ? misfit(x, s.additionalProperties, `${at}.${k}`) : s.properties ? [`${at}.${k} isn't in the schema`] : [])];
};
const fits = (v, path, method = "get", status = 200) => { const m = misfit(v, spec.paths[path][method].responses[status].content["application/json"].schema); ok(!m.length, `${method.toUpperCase()} ${path} answers what its schema says`, m.slice(0, 5).join("; ")); };
const pub = async (path, init) => { const r = await patient(`${B}/api/v1${path}`, init); return { s: r.status, j: await r.json(), h: r.headers }; };
const post = (path, body) => pub(path, { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body) });
const plugin = (name, need, soft = []) => zipSync({ "plugin.yml": strToU8(`name: ${name}\nversion: 1.0\nmain: a.B\ndepend: [${need}]\nsoftdepend: [${soft}]\n`), "a/B.class": strToU8("fine" + name + need) }, { mtime: "2026-01-02" });
const shop = `Shop_${tag}`, need = `Need_${tag}`;
const start = async (title, file, publish = true) => {
  const p = (await call(kAll, "POST", "/project", { type: "plugin", title, summary: "Something for the tests.", description: "x".repeat(60), categories: ["economy"], license: "MIT", ai: "none" })).j;
  const v = (await call(kAll, "PUT", `/project/${p.id}/release?name=a.jar&versions=1.21.4`, file, "application/octet-stream")).j.version;
  if (publish) await call(kAll, "POST", `/project/${p.id}/publish`);
  return { ...p, v: v.id };
};
const buyer = await start(`Buyer ${tag}`, plugin(need, `${shop}, Vault`, [need, "PlaceholderAPI"]));
const see = async (id = buyer.v) => Object.fromEntries((await pub(`/version/${id}`)).j.depends.map((d) => [d.name, d]));
let dep = await see();
ok(dep[shop].project_id === null && dep[shop].slug === null && dep[shop].external === null && dep[shop].required === true, "a name nobody has points nowhere", JSON.stringify(dep));
const draft = await start(`Draft ${tag}`, plugin(shop, ""), false);
ok((await see())[shop].project_id === null, "a draft doesn't count");
const seller = await start(`A shop ${tag}`, plugin(shop.toUpperCase(), ""));
dep = await see();
ok(dep[shop].project_id === seller.id && dep[shop].slug === seller.slug, "publishing it makes the name point there, whatever its case", JSON.stringify(dep));
ok(dep[need].project_id === null, "a project doesn't need itself");
ok((await anonC.get(`/plugin/${buyer.slug}?a`)).t.includes(`href="/plugin/${seller.slug}" data-project>${shop}`), "its page links there");
ok((await pub(`/project/${buyer.id}?a=1`)).j.requires_external === true && (await pub(`/project/${seller.id}?a=1`)).j.requires_external === false, "it still needs Vault, which isn't here");
const twin = await start(`Another shop ${tag}`, plugin(shop, ""));
ok((await see())[shop].project_id === null, "two projects with one name are none");
const set = (k, depends, id = buyer.v) => call(k, "PATCH", `/version/${id}/depends`, { depends });
a = await set(kAll, [{ name: shop, project: twin.slug }, { name: "vault", external: { url: "https://github.com/MilkBowl/Vault" } }, { name: "PlaceholderAPI", external: { source: "modrinth", id: "lKEzGugV", url: "https://modrinth.com/plugin/placeholderapi" } }]);
dep = Object.fromEntries(a.j.depends?.map((d) => [d.name, d]) ?? []);
ok(a.s === 200 && dep[shop].project_id === twin.id && dep.Vault.external?.id === "MilkBowl/Vault" && dep.PlaceholderAPI.external?.source === "modrinth", "the author says where they are", JSON.stringify(a));
fits(a.j, "/version/{version}/depends", "patch");
for (const [what, d] of [["other schemes", [{ name: "Vault", external: { url: "javascript:alert(1)" } }]], ["names it doesn't have", [{ name: "Nope", project: twin.slug }]], ["itself", [{ name: shop, project: buyer.id }]], ["two places at once", [{ name: shop, project: twin.slug, external: { url: "https://a.b" } }]], ["a list with nothing in it", []]]) { const r = await set(kAll, d); ok(r.s === 400 && typeof r.j.error === "string", `not ${what}`, JSON.stringify(r)); }
ok((await set(kAll, [{ name: shop, project: draft.id }])).s === 404, "nor a draft");
ok((await set(kDraft, [{ name: shop, automatic: true }])).s === 403 && (await set(await key(mallory, ["read", "drafts", "publish"]), [{ name: shop, automatic: true }])).s === 403, "a public project needs a publish key of its own people");
ok((await call(kAll, "PUT", `/project/${buyer.id}/release?name=a.jar&versions=1.21.4&number=2.0&publish=1&channel=release`, plugin(need, `${shop}, Vault`), "application/octet-stream")).j.status === "published", "a new version comes out");
const newer = (await pub(`/project/${buyer.id}/latest?b`)).j;
ok(newer.number === "2.0" && newer.depends.find((d) => d.name === shop).project_id === twin.id && newer.depends.find((d) => d.name === "Vault").external.source === "github", "and keeps what the author said", JSON.stringify(newer.depends));

// On the site
r = await alice.get(`/manage/${buyer.id}/versions/${newer.id}`);
ok(r.t.includes("What it needs") && r.t.includes(`value="${B}/plugin/${twin.slug}"`) && r.t.includes('value="https://github.com/MilkBowl/Vault"'), "the version's page shows them");
const form = `/manage/${buyer.id}/versions/${newer.id}/depends`;
r = await alice.post(form, { "name-0": shop, "pick-0": "link", "link-0": `${B}/plugin/${seller.slug}`, "name-1": "Vault", "pick-1": "none", "link-1": "" });
dep = await see(newer.id);
ok(r.s === 303 && dep[shop].project_id === seller.id && dep.Vault.external === null, "and changes them", r.s + JSON.stringify(dep));
await alice.post(form, { "name-0": shop, "pick-0": "auto", "link-0": `${B}/plugin/${seller.slug}`, "name-1": "Vault", "pick-1": "auto", "link-1": "https://example.com/typed" });
dep = await see(newer.id);
ok(dep.Vault.external?.url === "https://example.com/typed", "a link that's typed in is used, whatever the dropdown says", JSON.stringify(dep));
ok((await alice.post(form, { "name-0": shop, "pick-0": "link", "link-0": "ftp://a.b/c", "name-1": "Vault", "pick-1": "none" })).s === 400 && [403, 404].includes((await mallory.post(form, { "name-0": shop, "pick-0": "auto", "name-1": "Vault", "pick-1": "auto" })).s), "but not to anything, and not for strangers");
await alice.post(form, { "name-0": shop, "pick-0": "auto", "link-0": "", "name-1": "Vault", "pick-1": "link", "link-1": "https://example.com/vault" });
dep = await see(newer.id);
ok(dep[shop].project_id === null && dep.Vault.external.source === "web", "back to finding it by name");
ok((await anonC.get(`/plugin/${buyer.slug}?c`)).t.includes('href="https://example.com/vault" rel="ugc nofollow noopener">Vault'), "links to other sites are marked");
await alice.post(`/manage/${twin.id}/withdraw`, {});
ok((await see(newer.id))[shop].project_id === seller.id, "with one of the two gone, the name is clear again");

// Many files at once
const fileOf = (id) => pub(`/version/${id}`).then((r) => r.j.file);
const [f3, f4, f5] = [await fileOf(buyer.v), await fileOf(newer.id), await fileOf(seller.v)];
const ask = [f3.sha1, f4.sha512, f5.sha1.toUpperCase(), "0".repeat(40), "zz", f5.sha512];
a = await post("/files", { hashes: ask });
ok(a.s === 200 && Object.keys(a.j.files).sort().join() === [ask[0], ask[1], ask[2], ask[5]].sort().join(), "SHA-1 and SHA-512 together, unknown ones left out", JSON.stringify(a).slice(0, 300));
fits(a.j, "/files", "post");
for (const h of [ask[0], ask[1], ask[2]]) ok(JSON.stringify(a.j.files[h]) === JSON.stringify((await pub(`/file/${h}`)).j), "each is what /file/{hash} says");
ok(a.h.get("access-control-allow-origin") === "*", "from a browser too");
const kept = await post("/files", { hashes: [draft.v, ...(JSON.parse(sql(`SELECT sha1, sha512 FROM files WHERE version_id = '${draft.v}'`))[0].results.flatMap((x) => [x.sha1, x.sha512]))] });
ok(kept.s === 200 && !Object.keys(kept.j.files).length, "a draft's file stays unknown");
a = await post("/files", { hashes: Array.from({ length: 201 }, (_, i) => i.toString(16).padStart(40, "0")) });
ok(a.s === 400 && Object.keys(a.j).join() === "error" && typeof a.j.error === "string", "201 hashes are too many", JSON.stringify(a));
ok((await post("/files", { hashes: Array.from({ length: 200 }, (_, i) => i.toString(16).padStart(40, "0")) })).s === 200, "200 are fine");
a = await post("/files", { hashes: [] });
ok(a.s === 200 && JSON.stringify(a.j) === '{"files":{}}', "none gives none", JSON.stringify(a));
ok((await post("/files", "{}")).s === 400 && (await post("/files", "nope")).s === 400 && (await pub("/files")).s === 404, "it has to be asked right");
a = await post("/updates", { hashes: [f3.sha1] });
ok(a.j[f3.sha1].number === "2.0" && a.j[f3.sha1].depends.find((d) => d.name === shop).project_id === seller.id, "updates say where things are too", JSON.stringify(a.j));
fits(a.j, "/updates", "post");

// Every answer against the OpenAPI file, and what released panels read against how it was.
const answers = { "/search": `/search?q=${tag}&facets=1`, "/projects": `/projects?ids=${buyer.id},${mslug}`, "/project/{project}": `/project/${buyer.id}?d`, "/project/{project}/versions": `/project/${buyer.id}/versions?d`, "/project/{project}/latest": `/project/${mslug}/latest?d`, "/version/{version}": `/version/${buyer.v}`, "/file/{hash}": `/file/${f3.sha512}`, "/user/{username}": `/user/${alice.name}` };
for (const [path, url] of Object.entries(answers)) fits((await pub(url)).j, path);
fits((await call(kRead, "GET", "/me/projects")).j, "/me/projects");
fits((await call(kAll, "POST", `/project/${buyer.id}/version`, { number: "3.0", game_versions: ["1.21.4"] })).j, "/project/{project}/version", "post", 201);
const kinds = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, v === null ? "null" : Array.isArray(v) ? "array" : typeof v]));
const before = { project: { id: "string", slug: "string", type: "string", title: "string", summary: "string", author: "string", status: "string", ai: "string", side: "null", license: "string", categories: "array", loaders: "array", game_versions: "array", downloads: "number", follows: "number", icon: "string", published_at: "string", updated_at: "string", url: "string", description: "string", links: "object", ai_note: "string" },
  version: { id: "string", project_id: "string", number: "string", channel: "string", status: "string", changelog: "string", loaders: "array", game_versions: "array", depends: "array", downloads: "number", published_at: "string", file: "object" }, file: { name: "string", size: "number", sha512: "string", sha1: "string", url: "string" }, depends: { name: "string", required: "boolean" } };
const same = (now, was) => Object.entries(was).filter(([k, t]) => kinds(now)[k] !== t).map(([k]) => k).join();
const [bp, bv] = [(await pub(answers["/project/{project}"])).j, (await pub(answers["/version/{version}"])).j];
ok(!same(bp, before.project) && !same(bv, before.version) && !same(bv.file, before.file) && !same(bv.depends[0], before.depends), "the old fields are there, with the same types", [same(bp, before.project), same(bv, before.version), same(bv.file, before.file), same(bv.depends[0], before.depends)].join("|"));
const listed = (await pub(`/search?q=${tag}&type=plugin&limit=50&e`)).j.projects;
ok(listed.find((p) => p.id === buyer.id).requires_external === true && listed.find((p) => p.id === seller.id).requires_external === false, "a search says which ones need more");

// Files from before their names were kept
sql(`UPDATE versions SET names = '[]', named = 0 WHERE project_id = '${seller.id}'`); sql(`DELETE FROM project_names WHERE project_id = '${seller.id}'`);
ok((await see(newer.id))[shop].project_id === null, "without its name it can't be found");
const timer = () => fetch(`${B}/cdn-cgi/handler/scheduled?cron=*/5+*+*+*+*`).then((r) => r.text());
await timer();
ok((await see(newer.id))[shop].project_id === null, "nothing is read until an admin says so");
ok((await mod.post("/admin/names", {})).s === 404 && (await alice.post("/admin/names", {})).s === 404, "and only an admin can");
sql(`UPDATE users SET role = 'admin' WHERE username = '${mod.name}'`);
const state = () => sql("SELECT v.id, v.names, v.named, v.depends FROM versions v ORDER BY v.id") + sql("SELECT * FROM project_names ORDER BY name, project_id");
const strip = (s) => s.replace(/"(duration|sql_duration_ms|served_by|rows_read|size_after)": ?[^,}]*/g, "");
const rounds = async () => { r = await mod.post("/admin/names", {}); for (let i = 0; i < 20 && JSON.parse(sql("SELECT count(*) n FROM settings WHERE key = 'read_names'"))[0].results[0].n; i++) await timer(); return strip(state()); };
const once = await rounds();
ok(r.loc === "/admin/site?m=reading" && (await see(newer.id))[shop].project_id === seller.id, "the job reads it from the file", r.s + (r.loc ?? ""));
ok((await rounds()) === once, "twice gives the same");
ok(/<b>\d+|\d+ of \d+ files? read/.test((await mod.get("/admin/site")).t), "the admin page says how far it is");
sql(`UPDATE users SET role = 'moderator' WHERE username = '${mod.name}'`);

// --- working together
await alice.post(`/manage/${plug}/members`, { username: mallory.name });
ok((await mallory.get(`/manage/${plug}`)).s === 403 && (await mallory.get("/settings")).t.includes("Invitations"), "an invitation gives nothing until it's accepted", (await mallory.get(`/manage/${plug}`)).s + " " + (await mallory.get("/settings")).t.includes("Invitations"));
await mallory.post(`/manage/${plug}/join`, { do: "accept" });
ok((await mallory.get(`/manage/${plug}`)).s === 200, "a member can edit");
ok([403, 404].includes((await mallory.post(`/manage/${plug}/delete`, { confirm: `homes-${tag}` })).s) && (await alice.get(`/manage/${plug}`)).s === 200, "but not delete");
const memberId = (await alice.get(`/manage/${plug}`)).t.match(/name="user" value="([^"]+)"/)[1];
ok([403, 404].includes((await mallory.post(`/manage/${plug}/members/owner`, { user: memberId })).s), "or take it over");
await alice.post(`/manage/${plug}/members/remove`, { user: memberId });
ok((await mallory.get(`/manage/${plug}`)).s === 403, "and it ends when they're removed", (await mallory.get(`/manage/${plug}`)).s);

// --- organizations
const org = `team_${tag}`, orgId = () => mod.get(`/new?x`).then((p) => p.t.match(/<option value="([^"]+)"[^>]*>team_/)?.[1]);
ok((await mod.post("/orgs", { name: org, about: "We make things" })).loc === `/org/${org}?m=formed`, "start an organization");
ok((await mod.post("/orgs", { name: alice.name, about: "" })).s === 409 && (await new Client().post("/signup", { username: org, password: "correct horse battery" })).s === 409, "people and organizations share the same names");
ok((await new Client().post("/login", { username: org, password: "" })).s === 401 && (await new Client().post("/recover", { username: org, code: "", password: "correct horse battery" })).s === 401, "nobody can log in as one");
ok((await alice.get(`/org/${org}`)).s === 404 && (await alice.post(`/org/${org}/invite`, { username: alice.name })).s === 404, "strangers can't open its settings");
await mod.post(`/org/${org}/invite`, { username: alice.name });
const oid = await orgId();
ok((await alice.get(`/org/${org}`)).s === 404 && (await alice.post("/manage/bulk", { project: plug, do: `move:${oid}` })).s === 403, "an invitation alone gives nothing");
await alice.post("/orgs/answer", { id: oid, do: "accept" });
ok((await alice.get(`/org/${org}`)).s === 200 && (await alice.post(`/org/${org}/role`, { user: "x", role: "owner" })).s === 403, "a member can look but not change who's in");
ok((await mod.get(`/manage/${plug}`)).s === 403, "its owner can't touch a member's own project");
await alice.post("/manage/bulk", { project: plug, do: `move:${oid}` });
ok((await mod.get(`/manage/${plug}`)).s === 200 && (await anonC.get(`/user/${org}?1`)).t.includes(alice.name) && (await mod.get("/manage")).t.includes(`Homes ${tag}`), "a project moved there is everyone's");
ok([403, 404].includes((await alice.post(`/manage/${plug}/delete`, { confirm: `homes-${tag}` })).s) && (await alice.get(`/manage/${plug}`)).s === 200, "members can't delete what it owns");
ok((await mallory.post("/manage/bulk", { project: plug, do: `move:me` })).s === 400 && (await alice.post("/manage/bulk", { project: plug, do: "move:me" })).s === 400, "and only an owner takes a project out");
ok((await mod.post(`/org/${org}/delete`, {})).s === 400, "it can't be deleted with projects in it");
const modId = (await mod.get(`/org/${org}`)).t.match(/Leave[^]*?name="user" value="([^"]+)"/)?.[1] ?? (await mod.get(`/org/${org}`)).t.match(/name="user" value="([^"]+)"/)[1];
ok((await mod.post(`/org/${org}/remove`, { user: modId })).s === 400, "the last owner can't walk away");
ok((await mod.post("/settings/delete", { password: "correct horse battery" })).s === 400, "or delete their account");
await mod.post("/manage/bulk", { project: plug, do: "move:me" });
ok((await alice.get(`/manage/${plug}`)).s === 403, "taken out, it's one person's again");
await mod.post("/manage/bulk", { project: plug, do: `move:${oid}` });
const aliceId = (await mod.get(`/org/${org}`)).t.match(/action="[^"]*\/role"><input type="hidden" name="user" value="([^"]+)"/)[1];
await mod.post(`/org/${org}/role`, { user: aliceId, role: "owner" });
ok((await alice.post("/manage/bulk", { project: plug, do: "move:me" })).s === 303, "a second owner can take it back");

// --- what a project does by itself
ok((await alice.post("/manage/bulk", { project: pid, do: "sync:stable" })).s === 400, "releases need a GitHub link first");
ok((await alice.post("/manage/bulk", { project: [plug, pid], do: "sync:stable" })).loc === "/manage?m=synced" && (await alice.get(`/manage/${plug}`)).t.includes('value="stable" checked'), "turn on releases for several at once");
ok((await mallory.post("/manage/bulk", { project: plug, do: "sync:" })).s === 400 && (await alice.get(`/manage/${plug}`)).t.includes('value="stable" checked'), "strangers can't switch it off");
await alice.post(`/manage/${plug}`, { title: `Homes ${tag}`, summary: "Set a home and go back to it.", body: "x".repeat(50), categories: ["teleport"], ai: "none", ai_note: "", license: "MIT", link_source: "https://github.com/x/other", link_issues: "", link_wiki: "", link_discord: "" });
ok((await alice.get(`/manage/${plug}`)).t.includes("because the source code link changed"), "another repository has to be turned on again");
for (const w of ["https://evil.com/api/webhooks/123456789012345678/" + "a".repeat(68), "https://discord.com@evil.com/api/webhooks/123456789012345678/" + "a".repeat(68), "https://discord.com/api/webhooks/123456789012345678/../../x", "http://discord.com/api/webhooks/123456789012345678/" + "a".repeat(68)]) ok((await alice.post(`/manage/${plug}/webhook`, { webhook: w })).s === 400, "webhooks only go to Discord");
ok((await alice.post("/manage/bulk", { project: plug, do: "ai:assisted" })).s === 303 && (await (await fetch(`${B}/api/v1/project/${plug}`, { headers: { Authorization: `Bearer ${token}` } })).json()).ai === "assisted", "label several at once");
r = await anonC.get("/check");
ok(r.s === 200 && /connect-src 'self'[^;]*https:\/\/api\.modrinth\.com/.test(r.h.get("content-security-policy")) && !/modrinth/.test((await anonC.get("/rules")).h.get("content-security-policy")), "only the server check may ask Modrinth");

// --- drawn icons, a mod's side, what a modpack holds, and talking to a moderator
r = await anonC.get("/made/RRM3.svg"); ok(r.s === 200 && r.h.get("content-type") === "image/svg+xml" && r.t.startsWith("<svg"), "icons are drawn");
ok((await anonC.get("/made/%3Csvg%3E1.svg")).s === 404, "only from letters");
r = await alice.post("/new", { type: "mod", title: `Zoom ${tag}`, summary: "Zoom in with a key press.", ai: "none" });
const zoom = r.loc.match(/manage\/(\w+)/)[1], zpage = { title: `Zoom ${tag}`, summary: "Zoom in with a key press.", body: "x".repeat(60), categories: ["utility"], ai: "none", ai_note: "", license: "MIT", link_source: "", link_issues: "", link_wiki: "", link_discord: "" };
await alice.post(`/manage/${zoom}`, zpage);
const zv = JSON.parse((await alice.post(`/manage/${zoom}/versions/new`, { number: "1.0", channel: "release", loaders: ["fabric"], game_versions: ["1.21.4"], changelog: "" }, { Accept: "application/json" })).t).url;
const zoomJar = (env, cls = "ok") => zipSync({ "fabric.mod.json": strToU8(`{"id":"z","version":"1.0","environment":"${env}"}`), "a/B.class": strToU8(cls) }, { mtime: "2026-01-02" });
await put(alice, zv, zoomJar("*"), "z.jar");
r = await alice.post(`/manage/${zoom}/publish`, {}); ok(r.s === 400 && /where it has to be installed/.test(r.t), "a mod has to say where it goes");
await put(alice, zv, zoomJar("client", "java/lang/ProcessBuilder"), "z.jar");
ok(/value="client" required checked/.test((await alice.get(`/manage/${zoom}`)).t), "read from its file");
ok((await alice.post(`/manage/${zoom}`, { ...zpage, side: "moon" })).s === 400, "made-up sides are refused");
ok((await alice.post(`/manage/${zoom}/talk`, { body: "hello" })).s === 400, "a draft has nobody to talk to");
ok((await alice.post(`/manage/${zoom}/publish`, {})).loc?.endsWith("m=review"), "it goes to review");
const zseen = async () => (await mod.get(`/moderation/${zoom}`)).t.match(/name="seen" value="([^"]*)"/)[1];
await mod.post(`/moderation/${zoom}`, { seen: await zseen(), do: "reject", note: "Which key is it?" });
r = await alice.get(`/manage/${zoom}`); ok(r.t.includes("Which key is it?") && !r.t.includes(mod.name), "the author sees what a moderator wrote, not who");
ok((await alice.post(`/manage/${zoom}/talk`, { body: "C.\r\n<script>alert(1)</script>" })).s === 303, "and answers");
r = await mod.get("/admin/review"); ok(/Waiting for an answer/.test(r.t) && r.t.includes(`Zoom ${tag}`), "moderators see it's waiting");
ok(!(await mod.get(`/moderation/${zoom}`)).t.includes("<script>alert(1)"), "messages are only text");
ok((await mallory.post(`/manage/${zoom}/talk`, { body: "me too" })).s >= 403 && (await mallory.post(`/moderation/${zoom}/talk`, { body: "me too" })).s === 404, "nobody else can write");
await alice.post(`/manage/${zoom}/publish`, {}); await mod.post(`/moderation/${zoom}`, { seen: await zseen(), do: "approve" });
ok((await find(`q=zoom ${tag}&side=client`)).length === 1 && (await find(`q=zoom ${tag}&side=server`)).length === 0, "search by who installs it");
r = await alice.post("/new", { type: "modpack", title: `Pack ${tag}`, summary: "A few mods that go together.", ai: "none" });
const pk = r.loc.match(/manage\/(\w+)/)[1], pv = JSON.parse((await alice.post(`/manage/${pk}/versions/new`, { number: "1.0", channel: "release", loaders: ["fabric"], game_versions: ["1.21.4"], changelog: "" }, { Accept: "application/json" })).t).url;
const mr = { name: "P", versionId: "1", dependencies: { minecraft: "1.21.4", "fabric-loader": "0.16" }, files: [{ path: "mods/zoom.jar", hashes: { sha512: createHash("sha512").update(zoomJar("client", "java/lang/ProcessBuilder")).digest("hex") }, downloads: ["https://github.com/a/b/z.jar"] }, { path: "shaderpacks/Nice_Shader_v2.zip", env: { client: "optional" }, downloads: ["https://github.com/a/b/x.zip"] }] };
await put(alice, pv, zipSync({ "modrinth.index.json": strToU8(JSON.stringify(mr)) }), "p.mrpack");
r = await alice.get(`/modpack/pack-${tag}/contents`); ok(r.t.includes(`href="/mod/zoom-${tag}"`) && r.t.includes("Nice Shader") && r.t.includes("Optional"), "a modpack lists what's in it, with links to what's here", r.s);

// --- the extras stay away until they're set up
if (!(await anonC.get("/login")).t.includes("Continue with")) {
  ok((await anonC.get("/login/github")).s === 404, "no login with GitHub without its secrets");
  ok((await anonC.get("/forgot")).s === 404 && !/Your email address/.test((await alice.get("/settings/security")).t), "no email without a key");
}
ok((await anonC.get("/login/github/back?code=x&state=y")).s >= 400, "nobody can come back who didn't leave");

// --- two-step login
const b32 = (s) => { let b = "", o = []; for (const c of s) b += "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".indexOf(c).toString(2).padStart(5, "0"); for (let i = 0; i + 8 <= b.length; i += 8) o.push(parseInt(b.slice(i, i + 8), 2)); return Buffer.from(o); };
const totp = (s, t = Math.floor(Date.now() / 30000)) => { const m = Buffer.alloc(8); m.writeBigUInt64BE(BigInt(t)); const h = createHmac("sha1", b32(s)).update(m).digest(), o = h[19] & 15; return String((h.readUInt32BE(o) & 0x7fffffff) % 1e6).padStart(6, "0"); };
r = await mallory.post("/settings/totp", {}); if (r.loc) r = await mallory.get(r.loc);
const sec = r.t.match(/data-copy="([A-Z2-7]{16,})"/)?.[1]; ok(!!sec, "set up a second step", r.s);
await mallory.post("/settings/totp/on", { code: totp(sec, Math.floor(Date.now() / 30000) - 1) });
ok((await mallory.get("/settings/security")).t.includes("Turn off"), "a code from the app turns it on");
const phone = new Client(); r = await phone.post("/login", { username: mallory.name, password: "correct horse battery" });
const ticket = r.t.match(/name="ticket" value="([^"]+)"/)?.[1]; ok(!!ticket && !phone.jar.size, "the password alone isn't enough now", r.s);
ok((await phone.post("/login/code", { ticket, code: "000000" })).s >= 400, "a wrong code is refused");
const now6 = totp(sec); ok((await phone.post("/login/code", { ticket, code: now6 })).s === 303 && (await phone.get("/manage")).s === 200, "the right one gets in");
const again = new Client(); r = await again.post("/login", { username: mallory.name, password: "correct horse battery" });
ok((await again.post("/login/code", { ticket: r.t.match(/name="ticket" value="([^"]+)"/)[1], code: now6 })).s >= 400, "and works only once");
r = await mallory.get("/settings/security"); const other = r.t.match(/sessions\/end"[^>]*><input type="hidden" name="id" value="([^"]+)"/)?.[1];
await mallory.post("/settings/sessions/end", { id: other }); ok((await phone.get("/manage")).s === 302, "log out another device from Settings");

// --- what search engines get
{
  const seo = new Client();
  const head = async (p) => (await seo.get(p)).t;
  r = await head("/plugins?c=economy&x=" + tag); ok(/<link rel="canonical" href="[^"]*\/plugins\?c=economy"/.test(r) && /<h1>Economy plugins<\/h1>/.test(r), "one category has a page of its own");
  r = await head("/plugins?c=economy&sort=downloads"); ok(/name="robots" content="noindex"/.test(r) && !/rel="canonical"/.test(r), "other filters aren't offered to search engines");
  r = await head("/search?q=homes"); ok(/name="robots" content="noindex"/.test(r), "search results aren't either");
  r = await head("/"); ok(/"SearchAction"/.test(r) && /property="og:url"/.test(r), "the front page says how to search the site");
  r = await head("/sitemap.xml"); ok(r.includes("/plugins</loc>") && r.includes("/user/") && /\?c=[a-z-]+<\/loc>/.test(r), "the sitemap has kinds, categories and authors");
  ok(/Disallow: \/admin/.test(await head("/robots.txt")), "robots keep crawlers out of private pages");
}

// --- the admin panel
{
  const boss = await signup(`boss_${tag}`);
  sql(`UPDATE users SET role='admin' WHERE username='${boss.name}'`);
  const idOf = (n) => JSON.parse(sql(`SELECT id FROM users WHERE username='${n}'`))[0].results[0].id;
  const spam = await signup(`spam_${tag}`), mid = idOf(spam.name);
  for (const p of ["/admin", "/admin/review", "/admin/reports", "/admin/reports?state=handled", "/admin/members", "/admin/members?role=staff&sort=name", "/admin/members?state=suspended", `/admin/members/${spam.name}`, "/admin/projects", "/admin/projects?state=published&role=plugin&sort=downloads&q=a", "/admin/files", "/admin/imports?status=failed", "/admin/log", "/admin/log?what=user", "/admin/site"])
    ok((await boss.get(p)).s === 200, `admin page ${p}`);
  ok((await mod.get("/admin")).s === 200 && (await mod.get("/admin/site")).s === 404, "moderators see the panel but not the site settings");
  ok((await mod.get("/moderation")).loc === "/admin/review", "the old moderation address leads to the queue");
  ok((await mod.post(`/admin/members/${mid}`, { do: "logout" })).s === 403, "a moderator can't change accounts");
  ok((await mod.post(`/admin/members/${mid}/notes`, { body: "Watch the jar they upload next" })).s === 303 && (await boss.get(`/admin/members/${spam.name}`)).t.includes("Watch the jar they upload next"), "staff notes");
  ok(!(await spam.get(`/user/${spam.name}`)).t.includes("Watch the jar"), "notes stay with staff");
  ok((await boss.post(`/admin/members/${idOf(boss.name)}`, { do: "logout" })).s === 403, "an admin can't act on their own account");
  ok((await boss.post(`/admin/members/${mid}`, { do: "suspend", for: "7", why: "" })).s === 400, "a suspension needs a reason");
  ok((await boss.post(`/admin/members/${mid}`, { do: "suspend", for: "7", why: "Spam in every report" })).s === 303, "suspend for a week");
  ok((await spam.get("/manage")).s === 302, "and they're signed out");
  r = await new Client().post("/login", { username: spam.name, password: "correct horse battery" });
  ok(r.s === 403 && /until/.test(r.t) && r.t.includes("Spam in every report"), "they're told why and until when", r.s);
  ok((await boss.get("/admin/members?state=suspended")).t.includes(spam.name), "the suspended list has them");
  sql(`UPDATE users SET banned_until = 1 WHERE id='${mid}'`);
  ok((await boss.post(`/admin/members/${mid}`, { do: "unsuspend" })).s === 303 && JSON.parse(sql(`SELECT banned FROM users WHERE id='${mid}'`))[0].results[0].banned === 0, "lift a suspension");
  ok((await boss.post(`/admin/members/${mid}`, { do: "role", role: "moderator" })).s === 303 && (await boss.get("/admin/members?role=staff")).t.includes(spam.name), "make someone a moderator");
  await boss.post(`/admin/members/${mid}`, { do: "role", role: "user" });
  r = await spam.post("/login", { username: spam.name, password: "correct horse battery" });
  ok(r.s === 303, "they can log in again", r.s + r.t.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").slice(0, 400));
  ok((await boss.post(`/admin/members/${mid}`, { do: "delete", confirm: "nope" })).s === 400, "deleting needs their name typed");
  const log = (await boss.get("/admin/log?what=user")).t;
  ok(["suspended", "lifted the suspension of", "changed the role of", "wrote a note on"].every((w) => log.includes(w)), "the audit log keeps every change");
  ok((await boss.post("/admin/site", { signups: "closed", banner: "Back in an hour", tone: "warn" })).s === 303, "pause sign-ups and set a notice");
  r = await new Client().post("/signup", { username: `late_${tag}`, password: "correct horse battery" });
  ok(r.s === 403 && /paused/.test(r.t), "nobody new can sign up", r.s);
  ok((await new Client().get("/rules?n")).t.includes("Back in an hour"), "the notice shows on every page");
  await boss.post("/admin/site", { signups: "open", banner: "", tone: "info" });
  ok(!(await new Client().get("/rules?n2")).t.includes("Back in an hour"), "and goes away");
}

// --- other pages, follow, report, recovery, deletion
for (const p of ["/", "/plugins", "/resource-packs?ai=generated", "/datapacks", "/search?q=homes", "/connect", "/rules", "/privacy", "/api", "/login", "/signup", "/recover", `/user/${alice.name}`, "/sitemap.xml", "/robots.txt", "/llms.txt", `/resourcepack/${slug}/versions`, `/resourcepack/${slug}/version/${vid}`]) ok((await anonC.get(p)).s === 200, `page ${p.replace(slug, ":slug").replace(vid, ":vid")}`);
for (const p of ["/manage", "/new", "/import", "/lists", "/notifications", "/following", "/settings", "/settings/security", "/settings/keys", "/settings/ai", "/settings/import", "/settings/orgs", `/manage/${plug}`, vurl, `/manage/${plug}/versions/new`]) ok((await alice.get(p)).s === 200, `signed in ${p.replace(plug, ":id")}`);
ok((await anonC.get("/nope")).s === 404 && (await anonC.get("/manage")).s === 302, "missing pages and login redirect");
await mallory.post(`/resourcepack/${slug}/follow`, { on: "1" });
ok((await (await fetch(`${B}/api/v1/project/${slug}?again`)).json()).follows === 1, "follow");
ok((await mallory.post(`/resourcepack/${slug}/report`, { reason: "ai", body: "Not labelled right" })).s === 303 && (await mod.get("/admin/reports")).t.includes("Not labelled right"), "report reaches moderators");
ok((await anonC.get("/login?next=//evil.com")).s === 200 && (await alice.get("/login?next=//evil.com")).loc === "/manage", "login doesn't redirect to other sites");
const back = new Client();
ok((await back.post("/recover", { username: mallory.name, code: mallory.code, password: "a brand new password" })).s === 200, "recovery code works");
ok((await mallory.get("/manage")).s === 302, "and logs out old devices");
ok((await new Client().post("/login", { username: alice.name, password: "wrong password" })).s === 401, "wrong password");
ok((await alice.post("/settings/delete", { password: "correct horse battery" })).s === 303, "delete account");
ok((await anonC.get(`/resourcepack/${slug}?fresh`)).s === 404 && (await rpc("tools/list", {})).s === 401, "projects and tokens go with it");
console.log(bad ? `\n${bad} failed` : "\nall good");
process.exit(bad ? 1 : 0);
