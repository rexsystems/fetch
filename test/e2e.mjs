// Runs against `npm run dev`. Needs the local database: node test/e2e.mjs
import { execFileSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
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
    const r = await fetch(path.startsWith("http") ? path : B + path, { method, body, headers, redirect: "manual" });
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
const tokPage = await alice.post("/settings/tokens", { name: "test" });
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
const mTok = (await mallory.post("/settings/tokens", { name: "m" })).t.match(/fetch_[A-Za-z0-9]{40}/)[0];
for (const [t, a] of [["update_project", { project: pid, title: "Hacked" }], ["create_version", { project: pid, number: "2", game_versions: ["1.21.4"] }], ["update_version", { version_id: vid, number: "6" }], ["build_pack", { version_id: vid, file_name: "a.zip", files: [{ path: "a", text: "" }] }], ["create_upload_link", { kind: "file", id: vid }], ["get_project", { project: pid }]])
  ok((await tool(t, a, mTok)).err, `another account can't ${t}`);
for (const [m, p] of [["GET", `/manage/${pid}`], ["POST", `/manage/${pid}/publish`], ["POST", `/manage/${pid}/delete`], ["POST", `/manage/${pid}/versions/${vid}/delete`], ["PUT", `/manage/${pid}/icon`], ["GET", `/dl/${vid}/x.zip`], ["GET", "/moderation"], ["POST", `/moderation/${pid}`]])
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
const jar = (cls) => zipSync({ "plugin.yml": strToU8("name: Homes\nversion: 1.0\nmain: a.B"), "a/B.class": strToU8(cls) });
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
const handle = r.t.match(/name="handle" value="([^"]+)"/)?.[1];
r = await alice.post("/authorize", { handle, choice: "allow" });
const code = r.loc && new URL(r.loc).searchParams.get("code");
ok(!!code, "OAuth gives a code", r.s + r.t.slice(0, 300));
const tk = await (await fetch(`${B}/oauth/token`, { method: "POST", body: new URLSearchParams({ grant_type: "authorization_code", code, redirect_uri: "https://claude.ai/api/mcp/auth_callback", client_id: reg.client_id, code_verifier: verifier, resource: `${B}/mcp` }) })).json();
ok(!!tk.access_token, "OAuth gives a token", JSON.stringify(tk));
ok((await tool("list_my_projects", {}, tk.access_token)).d.account === alice.name, "the token acts as the right account");
r = await alice.get("/settings");
ok(r.t.includes("Test AI"), "Settings lists the connected AI");
await alice.post("/settings/apps/revoke", { id: r.t.match(/apps\/revoke"><input type="hidden" name="id" value="([^"]+)"/)[1] });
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

// --- other pages, follow, report, recovery, deletion
for (const p of ["/", "/plugins", "/resource-packs?ai=generated", "/datapacks", "/search?q=homes", "/connect", "/rules", "/privacy", "/api", "/login", "/signup", "/recover", `/user/${alice.name}`, "/sitemap.xml", "/robots.txt", "/llms.txt", `/resourcepack/${slug}/versions`, `/resourcepack/${slug}/version/${vid}`]) ok((await anonC.get(p)).s === 200, `page ${p.replace(slug, ":slug").replace(vid, ":vid")}`);
for (const p of ["/manage", "/new", "/import", "/lists", "/notifications", "/following", "/settings", `/manage/${plug}`, vurl, `/manage/${plug}/versions/new`]) ok((await alice.get(p)).s === 200, `signed in ${p.replace(plug, ":id")}`);
ok((await anonC.get("/nope")).s === 404 && (await anonC.get("/manage")).s === 302, "missing pages and login redirect");
await mallory.post(`/resourcepack/${slug}/follow`, { on: "1" });
ok((await (await fetch(`${B}/api/v1/project/${slug}`)).json()).follows === 1, "follow");
ok((await mallory.post(`/resourcepack/${slug}/report`, { reason: "ai", body: "Not labelled right" })).s === 303 && (await mod.get("/moderation")).t.includes("Not labelled right"), "report reaches moderators");
ok((await anonC.get("/login?next=//evil.com")).s === 200 && (await alice.get("/login?next=//evil.com")).loc === "/manage", "login doesn't redirect to other sites");
const back = new Client();
ok((await back.post("/recover", { username: mallory.name, code: mallory.code, password: "a brand new password" })).s === 200, "recovery code works");
ok((await mallory.get("/manage")).s === 302, "and logs out old devices");
ok((await new Client().post("/login", { username: alice.name, password: "wrong password" })).s === 401, "wrong password");
ok((await alice.post("/settings/delete", { password: "correct horse battery" })).s === 303, "delete account");
ok((await anonC.get(`/resourcepack/${slug}?fresh`)).s === 404 && (await rpc("tools/list", {})).s === 401, "projects and tokens go with it");
console.log(bad ? `\n${bad} failed` : "\nall good");
process.exit(bad ? 1 : 0);
