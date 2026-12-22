import { z } from "zod";
import type { Env, User } from "../env";
import { AI_LEVELS, CATEGORIES, CHANNELS, FALLBACK_GAME_VERSIONS, LICENSES, LOADERS, MAX_FILE, MAX_GALLERY, MAX_IMAGE, TYPES, TYPE_LABEL, type AiLevel, type ProjectType } from "./catalog";
import { scanFile, type Finding, type ScanResult } from "./scan";
import { DAY, notify, notifyFollowers } from "./social";
import { UserError, formatSize, hex, parseJson, randomId, sha256, slugify } from "./util";
import { memorySource, r2Source } from "./zip";

export type Via = "web" | "mcp" | "import";
export type Status = "draft" | "review" | "published" | "rejected";

export interface Project {
  id: string; slug: string; owner_id: string; type: ProjectType; title: string; summary: string; body: string;
  icon_key: string | null; ai: AiLevel; ai_stated: number; ai_note: string; license: string; links: string; status: Status; review_note: string;
  pending: string | null; created_via: Via; downloads: number; follows: number; created_at: number; updated_at: number;
  published_at: number | null; owner: string;
}
export interface Version {
  id: string; project_id: string; number: string; channel: "release" | "beta" | "alpha"; changelog: string; loaders: string;
  game_versions: string; depends: string; status: Status; created_via: Via; downloads: number; created_at: number; published_at: number | null;
  file_id: string | null; file_name: string | null; file_size: number | null; sha512: string | null; r2_key: string | null;
  scan: "pending" | "clean" | "review" | "blocked" | null; scan_report: string | null;
}
export interface Links { source?: string; issues?: string; wiki?: string; discord?: string }

// ---------------------------------------------------------------- input rules

const url = z.string().trim().max(300).refine((s) => s === "" || /^https:\/\/[^\s"'<>]+$/.test(s), "Links have to start with https://");
export const linksSchema = z.object({
  source: url.optional().describe("Source code"), issues: url.optional().describe("Issue tracker"),
  wiki: url.optional().describe("Wiki or docs"), discord: url.optional().describe("Discord invite"),
});
export const projectFields = {
  title: z.string().trim().min(3, "Titles need at least 3 characters.").max(64, "Titles can be up to 64 characters."),
  summary: z.string().trim().min(10, "Write a summary of at least 10 characters.").max(200, "Summaries can be up to 200 characters."),
  body: z.string().max(60_000, "Descriptions can be up to 60,000 characters."),
  categories: z.array(z.string()).max(4, "Pick up to 4 categories."),
  license: z.enum(Object.keys(LICENSES) as [string, ...string[]]),
  links: linksSchema,
  ai: z.enum(AI_LEVELS),
  ai_note: z.string().trim().max(300, "The AI note can be up to 300 characters."),
};
export const createSchema = z.object({
  type: z.enum(TYPES), title: projectFields.title, summary: projectFields.summary, body: projectFields.body.default(""),
  slug: z.string().trim().optional(), categories: projectFields.categories.default([]), license: projectFields.license.default("ARR"),
  links: projectFields.links.default({}), ai: projectFields.ai, ai_note: projectFields.ai_note.default(""),
});
export const patchSchema = z.object(projectFields).partial();
export type ProjectPatch = z.infer<typeof patchSchema>;
export const versionFields = {
  number: z.string().trim().min(1, "Give the version a number, like 1.0.0.").max(32).regex(/^[\w.+\-]+$/, "Version numbers can use letters, numbers, dots, dashes, plus signs and underscores."),
  channel: z.enum(CHANNELS), changelog: z.string().max(30_000), loaders: z.array(z.string()).max(12), game_versions: z.array(z.string()).max(120),
};
export const versionSchema = z.object({
  number: versionFields.number, channel: versionFields.channel.default("release"), changelog: versionFields.changelog.default(""),
  loaders: versionFields.loaders.default([]), game_versions: versionFields.game_versions.min(1, "Pick at least one Minecraft version."),
});
export const versionPatchSchema = z.object(versionFields).partial();

export function parseInput<S extends z.ZodType>(schema: S, value: unknown): z.output<S> {
  const r = schema.safeParse(value);
  if (!r.success) {
    const i = r.error.issues[0];
    throw new UserError(i ? (/^[A-Z].*\.$/.test(i.message) ? i.message : `${i.path.join(".") || "Input"}: ${i.message}`) : "Something in the form isn't valid.");
  }
  return r.data;
}

const checkCategories = (type: ProjectType, list: string[]) => {
  const bad = list.find((c) => !(c in CATEGORIES[type]));
  if (bad) throw new UserError(`"${bad}" isn't a category for ${TYPE_LABEL[type].many.toLowerCase()}. Use: ${Object.keys(CATEGORIES[type]).join(", ")}.`);
};

// ---------------------------------------------------------------- settings

let gameCache: { at: number; list: string[] } | null = null;
export async function gameVersions(env: Env): Promise<string[]> {
  if (gameCache && Date.now() - gameCache.at < 3600_000) return gameCache.list;
  const v = await env.DB.prepare("SELECT value FROM settings WHERE key = 'game_versions'").first<string>("value");
  gameCache = { at: Date.now(), list: parseJson(v, FALLBACK_GAME_VERSIONS) };
  return gameCache.list;
}

export async function refreshGameVersions(env: Env) {
  const res = await fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json");
  if (!res.ok) throw new Error(`Mojang manifest: HTTP ${res.status}`);
  const j = (await res.json()) as { versions: { id: string; type: string }[] };
  const list = j.versions.filter((v) => v.type === "release").map((v) => v.id);
  const cut = list.indexOf("1.8");
  if (list.length < 40) throw new Error("Mojang manifest looks incomplete");
  await env.DB.prepare("INSERT INTO settings (key, value) VALUES ('game_versions', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
    .bind(JSON.stringify(cut > 0 ? list.slice(0, cut + 1) : list)).run();
}

// ---------------------------------------------------------------- reading

const P = "SELECT p.*, u.username AS owner FROM projects p JOIN users u ON u.id = p.owner_id";
const V = `SELECT v.*, f.id AS file_id, f.name AS file_name, f.size AS file_size, f.sha512, f.r2_key, f.scan, f.scan_report
  FROM versions v LEFT JOIN files f ON f.version_id = v.id`;

/** The official jar from Maven Central, to compare a bundled library with. */
export async function mavenLibrary(path: string, version: string): Promise<Uint8Array | null> {
  const res = await fetch(`https://repo1.maven.org/maven2/${path}/${version}/${path.split("/").pop()}-${version}.jar`);
  if (!res.ok || Number(res.headers.get("Content-Length")) > 30 * 1024 * 1024) return null;
  return new Uint8Array(await res.arrayBuffer());
}

export const canEdit = (p: Project, u: User | null) => !!u && (u.id === p.owner_id || u.role !== "user");
export const canSee = (p: Project, u: User | null) => p.status === "published" || canEdit(p, u);

export async function getProject(env: Env, ref: string, user: User | null): Promise<Project> {
  const p = await env.DB.prepare(`${P} WHERE p.slug = ?1 OR p.id = ?1 LIMIT 1`).bind(ref).first<Project>();
  if (!p || !canSee(p, user)) throw new UserError("There's no project here.", 404);
  return p;
}

/** For changing something. Moderators act through review, not by editing other people's work. */
export async function getOwnProject(env: Env, ref: string, user: User): Promise<Project> {
  const p = await getProject(env, ref, user);
  if (p.owner_id !== user.id) throw new UserError("Only the owner can change this project.", 403);
  return p;
}

export async function getVersions(env: Env, p: Project, user: User | null): Promise<Version[]> {
  const all = canEdit(p, user);
  return (await env.DB.prepare(`${V} WHERE v.project_id = ? ${all ? "" : "AND v.status = 'published'"} ORDER BY COALESCE(v.published_at, v.created_at) DESC, v.created_at DESC LIMIT 200`)
    .bind(p.id).all<Version>()).results;
}

export async function getVersion(env: Env, id: string): Promise<Version> {
  const v = await env.DB.prepare(`${V} WHERE v.id = ?`).bind(id).first<Version>();
  if (!v) throw new UserError("There's no version here.", 404);
  return v;
}

export async function getOwnVersion(env: Env, id: string, user: User): Promise<{ project: Project; version: Version }> {
  const version = await getVersion(env, id);
  return { version, project: await getOwnProject(env, version.project_id, user) };
}

export async function getTags(env: Env, ids: string[]): Promise<Map<string, { category: string[]; loader: string[]; game: string[] }>> {
  const out = new Map(ids.map((id) => [id, { category: [] as string[], loader: [] as string[], game: [] as string[] }]));
  if (!ids.length) return out;
  const rows = await env.DB.prepare(`SELECT project_id, kind, value FROM project_tags WHERE project_id IN (${ids.map(() => "?").join(",")})`)
    .bind(...ids).all<{ project_id: string; kind: "category" | "loader" | "game"; value: string }>();
  for (const r of rows.results) out.get(r.project_id)![r.kind].push(r.value);
  return out;
}

export const getGallery = async (env: Env, projectId: string) =>
  (await env.DB.prepare("SELECT id, r2_key, title FROM gallery WHERE project_id = ? ORDER BY created_at").bind(projectId)
    .all<{ id: string; r2_key: string; title: string }>()).results;

export const projectsOf = async (env: Env, userId: string, all: boolean) =>
  (await env.DB.prepare(`${P} WHERE p.owner_id = ? ${all ? "" : "AND p.status = 'published'"} ORDER BY p.updated_at DESC LIMIT 200`).bind(userId).all<Project>()).results;

export interface SearchParams {
  q?: string; type?: string; categories?: string[]; loaders?: string[]; games?: string[]; ai?: string; sort?: string; page?: number; limit?: number;
}
export const SORTS: Record<string, string> = { relevance: "Best match", downloads: "Downloads", follows: "Followers", newest: "Newest", updated: "Recently updated" };

export async function search(env: Env, s: SearchParams): Promise<{ hits: Project[]; total: number; page: number; pages: number }> {
  const where = ["p.status = 'published'"];
  const args: unknown[] = [];
  let from = "projects p JOIN users u ON u.id = p.owner_id";
  const terms = (s.q ?? "").normalize("NFKC").match(/[\p{L}\p{N}]+/gu)?.slice(0, 8) ?? [];
  if (s.q?.trim() && !terms.length) return { hits: [], total: 0, page: 1, pages: 1 };
  if (terms.length) {
    from = "projects_fts f JOIN projects p ON p.id = f.project_id JOIN users u ON u.id = p.owner_id";
    where.push("projects_fts MATCH ?");
    args.push(terms.map((t) => `"${t}"*`).join(" "));
  }
  if (s.type && (TYPES as readonly string[]).includes(s.type)) { where.push("p.type = ?"); args.push(s.type); }
  if (s.ai === "none") where.push("p.ai = 'none' AND p.ai_stated = 1");
  else if (s.ai === "not-generated") where.push("p.ai != 'generated'");
  else if (s.ai === "generated") where.push("p.ai = 'generated'");
  // Categories narrow the list; loaders and game versions mean "works on any of these".
  for (const c of (s.categories ?? []).slice(0, 6)) {
    where.push("EXISTS (SELECT 1 FROM project_tags t WHERE t.project_id = p.id AND t.kind = 'category' AND t.value = ?)");
    args.push(c);
  }
  for (const [kind, list] of [["loader", s.loaders], ["game", s.games]] as const) {
    const vals = (list ?? []).slice(0, 20);
    if (!vals.length) continue;
    where.push(`EXISTS (SELECT 1 FROM project_tags t WHERE t.project_id = p.id AND t.kind = '${kind}' AND t.value IN (${vals.map(() => "?").join(",")}))`);
    args.push(...vals);
  }
  const order: Record<string, string> = {
    relevance: terms.length ? "bm25(projects_fts, 0, 10, 3, 6) - ln(p.downloads + 2) / 4" : "p.downloads DESC",
    downloads: "p.downloads DESC", follows: "p.follows DESC", newest: "p.published_at DESC", updated: "p.updated_at DESC",
  };
  const limit = Math.min(Math.max(s.limit ?? 20, 1), 100);
  const w = where.join(" AND ");
  const total = (await env.DB.prepare(`SELECT count(*) n FROM ${from} WHERE ${w}`).bind(...args).first<number>("n")) ?? 0;
  const pages = Math.max(1, Math.ceil(total / limit));
  const page = Math.min(Math.max(Math.floor(s.page ?? 1) || 1, 1), pages);
  const hits = (await env.DB.prepare(`SELECT p.*, u.username AS owner FROM ${from} WHERE ${w} ORDER BY ${order[s.sort ?? "relevance"] ?? order.relevance}, p.id LIMIT ? OFFSET ?`)
    .bind(...args, limit, (page - 1) * limit).all<Project>()).results;
  return { hits, total, page, pages };
}

// ---------------------------------------------------------------- writing projects

const indexText = (env: Env, id: string) => [
  env.DB.prepare("DELETE FROM projects_fts WHERE project_id = ?").bind(id),
  env.DB.prepare("INSERT INTO projects_fts (project_id, title, summary, slug) SELECT id, title, summary, slug FROM projects WHERE id = ?").bind(id),
];
const setCategories = (env: Env, id: string, list: string[]) => [
  env.DB.prepare("DELETE FROM project_tags WHERE project_id = ? AND kind = 'category'").bind(id),
  ...[...new Set(list)].map((c) => env.DB.prepare("INSERT INTO project_tags (project_id, kind, value) VALUES (?, 'category', ?)").bind(id, c)),
];
const refreshVersionTags = (env: Env, id: string) => [
  env.DB.prepare("DELETE FROM project_tags WHERE project_id = ? AND kind IN ('loader','game')").bind(id),
  ...([["loader", "loaders"], ["game", "game_versions"]] as const).map(([kind, col]) =>
    env.DB.prepare(`INSERT OR IGNORE INTO project_tags (project_id, kind, value) SELECT v.project_id, '${kind}', j.value FROM versions v, json_each(v.${col}) j WHERE v.project_id = ? AND v.status = 'published'`).bind(id)),
];

const RESERVED_SLUGS = new Set(["new", "edit", "settings", "versions", "admin", "api", "mcp"]);

export async function createProject(env: Env, user: User, raw: unknown, via: Via): Promise<Project> {
  const d = parseInput(createSchema, raw);
  checkCategories(d.type, d.categories);
  const drafts = await env.DB.prepare("SELECT count(*) n FROM projects WHERE owner_id = ? AND status != 'published'").bind(user.id).first<number>("n");
  if ((drafts ?? 0) >= 100) throw new UserError("You have 100 unpublished projects. Publish or delete some first.");
  const base = slugify(d.slug || d.title);
  if (base.length < 3) throw new UserError("Pick an address with at least 3 letters or numbers.");
  let slug = base;
  for (let i = 2; RESERVED_SLUGS.has(slug) || (await env.DB.prepare("SELECT 1 FROM projects WHERE slug = ?").bind(slug).first()); i++) {
    if (d.slug && via === "web") throw new UserError(`The address "${slug}" is taken. Pick another one.`, 409);
    slug = i < 6 ? `${base}-${i}` : `${base}-${randomId(4).toLowerCase()}`;
  }
  const id = randomId();
  const now = Date.now();
  await env.DB.batch([
    env.DB.prepare(`INSERT INTO projects (id, slug, owner_id, type, title, summary, body, ai, ai_note, license, links, created_via, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)`)
      .bind(id, slug, user.id, d.type, d.title, d.summary, d.body, d.ai, d.ai_note, d.license, JSON.stringify(d.links), via, now, now),
    ...setCategories(env, id, d.categories),
    ...indexText(env, id),
  ]);
  return getProject(env, id, user);
}

/** Drafts change right away. Once a project is public or in review, an AI's changes wait for the owner. */
export async function updateProject(env: Env, user: User, p: Project, raw: unknown, via: Via): Promise<{ applied: boolean }> {
  const d = parseInput(patchSchema, raw);
  if (d.categories) checkCategories(p.type, d.categories);
  if (!Object.keys(d).length) throw new UserError("There's nothing to change.");
  if (via === "mcp" && (p.status === "published" || p.status === "review")) {
    const merged = { ...parseJson<ProjectPatch>(p.pending, {}), ...d };
    await env.DB.batch([
      env.DB.prepare("UPDATE projects SET pending = ? WHERE id = ?").bind(JSON.stringify(merged), p.id),
      ...(p.pending ? [] : [notify(env, p.owner_id, "suggestion", `Your AI wants to change ${p.title}`, "Read the changes, then accept or discard them.", `/manage/${p.id}`)]),
    ]);
    return { applied: false };
  }
  await writePatch(env, p, d);
  return { applied: true };
}

async function writePatch(env: Env, p: Project, d: ProjectPatch, clearPending = false) {
  const set: string[] = ["updated_at = ?"];
  const args: unknown[] = [Date.now()];
  for (const k of ["title", "summary", "body", "license", "ai", "ai_note"] as const) {
    if (d[k] !== undefined) { set.push(`${k} = ?`); args.push(d[k]); }
  }
  if (d.ai !== undefined) set.push("ai_stated = 1");
  if (d.links) { set.push("links = ?"); args.push(JSON.stringify(d.links)); }
  if (clearPending) set.push("pending = NULL");
  await env.DB.batch([
    env.DB.prepare(`UPDATE projects SET ${set.join(", ")} WHERE id = ?`).bind(...args, p.id),
    ...(d.categories ? setCategories(env, p.id, d.categories) : []),
    ...indexText(env, p.id),
  ]);
}

export async function resolvePending(env: Env, p: Project, apply: boolean) {
  if (!p.pending) throw new UserError("There are no suggested changes left.");
  if (apply) await writePatch(env, p, parseInput(patchSchema, parseJson(p.pending, {})), true);
  else await env.DB.prepare("UPDATE projects SET pending = NULL WHERE id = ?").bind(p.id).run();
}

export async function deleteProject(env: Env, p: Project) {
  const keys = (await env.DB.prepare("SELECT f.r2_key k FROM files f JOIN versions v ON v.id = f.version_id WHERE v.project_id = ?1 UNION SELECT r2_key FROM gallery WHERE project_id = ?1")
    .bind(p.id).all<{ k: string }>()).results.map((r) => r.k);
  if (p.icon_key) keys.push(p.icon_key);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM projects_fts WHERE project_id = ?").bind(p.id),
    env.DB.prepare("DELETE FROM projects WHERE id = ?").bind(p.id),
  ]);
  for (let i = 0; i < keys.length; i += 1000) await env.FILES.delete(keys.slice(i, i + 1000));
}

// ---------------------------------------------------------------- versions and files

const checkVersionLists = async (env: Env, type: ProjectType, d: { loaders?: string[]; game_versions?: string[] }) => {
  const badLoader = d.loaders?.find((l) => !(LOADERS as readonly string[]).includes(l));
  if (badLoader) throw new UserError(`"${badLoader}" isn't a server type we know. Use: ${LOADERS.join(", ")}.`);
  if (type !== "plugin" && d.loaders?.length) d.loaders = [];
  if (d.game_versions) {
    const known = await gameVersions(env);
    const bad = d.game_versions.find((g) => !known.includes(g));
    if (bad) throw new UserError(`"${bad}" isn't a Minecraft release we know. The newest is ${known[0]}.`);
  }
};

export async function createVersion(env: Env, p: Project, raw: unknown, via: Via): Promise<Version> {
  const d = parseInput(versionSchema, raw);
  await checkVersionLists(env, p.type, d);
  const id = randomId();
  try {
    await env.DB.prepare("INSERT INTO versions (id, project_id, number, channel, changelog, loaders, game_versions, created_via, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
      .bind(id, p.id, d.number, d.channel, d.changelog, JSON.stringify(d.loaders), JSON.stringify(d.game_versions), via, Date.now()).run();
  } catch (e) {
    if (String(e).includes("UNIQUE")) throw new UserError(`Version ${d.number} already exists.`, 409);
    throw e;
  }
  return getVersion(env, id);
}

const EDITABLE = "('draft','rejected')";
const isEditable = (v: Version) => v.status === "draft" || v.status === "rejected";

export async function updateVersion(env: Env, p: Project, v: Version, raw: unknown, via: Via) {
  const d = parseInput(versionPatchSchema, raw);
  await checkVersionLists(env, p.type, d);
  if (!isEditable(v)) {
    if (via === "mcp") throw new UserError("This version is already public or in review. Make a new version, or ask the owner to edit it on the site.");
    if (d.number && d.number !== v.number) throw new UserError("A published version keeps its number. Make a new version instead.");
  }
  const set: string[] = [], args: unknown[] = [];
  for (const k of ["number", "channel", "changelog"] as const) if (d[k] !== undefined) { set.push(`${k} = ?`); args.push(d[k]); }
  for (const k of ["loaders", "game_versions"] as const) if (d[k] !== undefined) { set.push(`${k} = ?`); args.push(JSON.stringify(d[k])); }
  if (!set.length) return;
  try {
    await env.DB.batch([env.DB.prepare(`UPDATE versions SET ${set.join(", ")} WHERE id = ?`).bind(...args, v.id), ...refreshVersionTags(env, p.id)]);
  } catch (e) {
    if (String(e).includes("UNIQUE")) throw new UserError(`Version ${d.number} already exists.`, 409);
    throw e;
  }
}

export async function deleteVersion(env: Env, p: Project, v: Version) {
  await env.DB.batch([env.DB.prepare("DELETE FROM versions WHERE id = ?").bind(v.id), ...refreshVersionTags(env, p.id)]);
  if (v.r2_key) await env.FILES.delete(v.r2_key);
}

export function cleanFileName(name: string, type: ProjectType): string {
  const ext = type === "plugin" ? ".jar" : ".zip";
  const base = name.split(/[\\/]/).pop()!.replace(/[^\w.+\-()\[\] ]/g, "_").replace(/^\.+/, "").slice(0, 100);
  if (!base.toLowerCase().endsWith(ext) || base.length <= ext.length) throw new UserError(`${TYPE_LABEL[type].many} are uploaded as a ${ext} file.`);
  return base;
}

export async function storeFile(env: Env, p: Project, v: Version, name: string, body: ReadableStream<Uint8Array>, size: number): Promise<ScanResult> {
  if (!isEditable(v)) throw new UserError("A version's file can't change once it's public or in review. Make a new version instead.");
  const fileName = cleanFileName(name, p.type);
  if (!Number.isInteger(size) || size <= 0) throw new UserError("The file is empty.");
  if (size > MAX_FILE[p.type]) throw new UserError(`The file is ${formatSize(size)}. The limit is ${formatSize(MAX_FILE[p.type])}.`, 413);
  const key = `files/${v.id}/${randomId(12)}`;
  const [a, b] = body.tee();
  const fixed = new FixedLengthStream(size);
  const digest = new crypto.DigestStream("SHA-512");
  try {
    await Promise.all([a.pipeTo(fixed.writable), b.pipeTo(digest), env.FILES.put(key, fixed.readable, { httpMetadata: { contentType: "application/octet-stream" } })]);
  } catch (e) {
    await env.FILES.delete(key);
    console.error("upload failed", e);
    throw new UserError("The upload didn't finish. Try again.");
  }
  const sha512 = hex(await digest.digest);
  let result: ScanResult;
  try {
    const src = p.type === "plugin"
      ? memorySource(new Uint8Array(await (await env.FILES.get(key))!.arrayBuffer()))
      : r2Source(env.FILES, key, size);
    result = await scanFile(p.type, src, mavenLibrary);
  } catch (e) {
    console.error("scan failed", e);
    result = { verdict: "review", findings: [{ level: "review", text: "The automatic check couldn't finish" }], detected: {} };
  }
  // Checked again in SQL, so a file can't be swapped in while the version is being published.
  const saved = await env.DB.prepare(`INSERT INTO files (id, version_id, name, size, sha512, r2_key, scan, scan_report, created_at)
    SELECT ?, id, ?, ?, ?, ?, ?, ?, ? FROM versions WHERE id = ? AND status IN ${EDITABLE}
    ON CONFLICT(version_id) DO UPDATE SET id = excluded.id, name = excluded.name, size = excluded.size, sha512 = excluded.sha512, r2_key = excluded.r2_key, scan = excluded.scan, scan_report = excluded.scan_report, created_at = excluded.created_at`)
    .bind(randomId(), fileName, size, sha512, key, result.verdict, JSON.stringify(result.findings.slice(0, 40)), Date.now(), v.id).run();
  if (!saved.meta.changes) {
    await env.FILES.delete(key);
    throw new UserError("This version changed while the file was uploading. Reload and try again.", 409);
  }
  if (result.detected.depends) await env.DB.prepare("UPDATE versions SET depends = ? WHERE id = ?").bind(JSON.stringify(result.detected.depends), v.id).run();
  if (v.r2_key) await env.FILES.delete(v.r2_key);
  return result;
}

// ---------------------------------------------------------------- publishing (never reachable from an AI)

export function missingForPublish(p: Project, versions: Version[], categories: string[]): string[] {
  const out: string[] = [];
  if (p.body.trim().length < 40) out.push("Write a description of at least 40 characters");
  if (!categories.length) out.push("Pick at least one category");
  const open = versions.filter((v) => v.status !== "published");
  if (!versions.length) out.push("Add a version");
  else if (!open.some((v) => v.file_id) && !versions.some((v) => v.status === "published")) out.push("Upload a file to your version");
  for (const v of open) if (v.scan === "blocked") out.push(`Replace the file in version ${v.number}: ${parseJson<Finding[]>(v.scan_report, []).find((f) => f.level === "block")?.text ?? "it was blocked"}`);
  if (p.type === "plugin") for (const v of open) if (v.file_id && v.loaders === "[]") out.push(`Pick what version ${v.number} runs on`);
  return out;
}

const publishedEvent = (env: Env, projectId: string, now: number) => [
  env.DB.prepare("UPDATE projects SET updated_at = ? WHERE id = ?").bind(now, projectId),
  ...refreshVersionTags(env, projectId),
];

export async function submitProject(env: Env, user: User, p: Project): Promise<Status> {
  if (p.status === "published" || p.status === "review") throw new UserError(p.status === "review" ? "This project is already in review." : "This project is already public.");
  const versions = await getVersions(env, p, user);
  const tags = (await getTags(env, [p.id])).get(p.id)!;
  const missing = missingForPublish(p, versions, tags.category);
  if (missing.length) throw new UserError(`Before you publish: ${missing.join("; ")}.`);
  const ready = versions.filter((v) => isEditable(v) && v.file_id);
  const now = Date.now();
  const direct = !!user.trusted && ready.every((v) => v.scan === "clean");
  if (direct) {
    await env.DB.batch([
      env.DB.prepare(`UPDATE versions SET status = 'published', published_at = ? WHERE project_id = ? AND status IN ${EDITABLE} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan = 'clean')`).bind(now, p.id),
      env.DB.prepare("UPDATE projects SET status = 'published', published_at = COALESCE(published_at, ?), review_note = '' WHERE id = ?").bind(now, p.id),
      ...publishedEvent(env, p.id, now),
    ]);
    return "published";
  }
  await env.DB.batch([
    env.DB.prepare(`UPDATE versions SET status = 'review' WHERE project_id = ? AND status IN ${EDITABLE} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan != 'blocked')`).bind(p.id),
    env.DB.prepare("UPDATE projects SET status = 'review', review_note = '', updated_at = ? WHERE id = ?").bind(now, p.id),
  ]);
  return "review";
}

export async function submitVersion(env: Env, user: User, p: Project, v: Version): Promise<Status> {
  if (p.status !== "published") throw new UserError("Publish the project first. Its versions go out with it.");
  if (!isEditable(v)) throw new UserError("This version is already public or in review.");
  if (!v.file_id) throw new UserError("Upload a file to this version first.");
  if (v.scan === "blocked") throw new UserError("This file didn't pass the checks. Replace it first.");
  if (p.type === "plugin" && v.loaders === "[]") throw new UserError("Pick what this version runs on first.");
  const now = Date.now();
  if (user.trusted && v.scan === "clean") {
    await env.DB.batch([
      env.DB.prepare(`UPDATE versions SET status = 'published', published_at = ? WHERE id = ? AND status IN ${EDITABLE} AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.scan = 'clean')`).bind(now, v.id),
      ...publishedEvent(env, p.id, now),
      notifyFollowers(env, p, v.number),
    ]);
    return "published";
  }
  await env.DB.prepare(`UPDATE versions SET status = 'review' WHERE id = ? AND status IN ${EDITABLE}`).bind(v.id).run();
  return "review";
}

export async function withdraw(env: Env, p: Project) {
  if (p.status !== "published" && p.status !== "review") throw new UserError("This project isn't public.");
  await env.DB.batch([
    env.DB.prepare("UPDATE versions SET status = 'draft' WHERE project_id = ? AND status = 'review'").bind(p.id),
    env.DB.prepare("UPDATE projects SET status = 'draft' WHERE id = ?").bind(p.id),
  ]);
}

export async function reviewProject(env: Env, p: Project, approve: boolean, note: string) {
  const now = Date.now();
  const waiting = (await env.DB.prepare("SELECT number FROM versions WHERE project_id = ? AND status = 'review'").bind(p.id).all<{ number: string }>()).results;
  if (approve) {
    await env.DB.batch([
      notify(env, p.owner_id, "approved", `${p.title} is public`, waiting.length ? `Approved: ${waiting.map((v) => v.number).join(", ")}.` : "A moderator approved it.", `/${p.type}/${p.slug}`),
      ...(p.status === "published" ? waiting.map((v) => notifyFollowers(env, p, v.number)) : []),
      env.DB.prepare("UPDATE versions SET status = 'published', published_at = ? WHERE project_id = ? AND status = 'review'").bind(now, p.id),
      env.DB.prepare("UPDATE projects SET status = 'published', published_at = COALESCE(published_at, ?), review_note = '' WHERE id = ?").bind(now, p.id),
      env.DB.prepare("UPDATE users SET trusted = 1 WHERE id = ?").bind(p.owner_id),
      ...publishedEvent(env, p.id, now),
    ]);
    return;
  }
  if (!note.trim()) throw new UserError("Say what has to change, so the owner can fix it.");
  await env.DB.batch([
    notify(env, p.owner_id, "changes", `${p.title} needs changes`, note.trim(), `/manage/${p.id}`),
    env.DB.prepare("UPDATE versions SET status = 'rejected' WHERE project_id = ? AND status = 'review'").bind(p.id),
    // A new version that fails review doesn't take the whole project down.
    env.DB.prepare("UPDATE projects SET status = CASE WHEN status = 'review' THEN 'rejected' ELSE status END, review_note = ? WHERE id = ?").bind(note.trim().slice(0, 1000), p.id),
  ]);
}

export async function takeDown(env: Env, p: Project, note: string) {
  if (!note.trim()) throw new UserError("Say why, so the owner knows.");
  await env.DB.prepare("UPDATE projects SET status = 'rejected', review_note = ? WHERE id = ?").bind(note.trim().slice(0, 1000), p.id).run();
  await env.DB.batch([
    env.DB.prepare("UPDATE users SET trusted = 0 WHERE id = ?").bind(p.owner_id),
    notify(env, p.owner_id, "changes", `${p.title} was taken down`, note.trim(), `/manage/${p.id}`),
  ]);
}

// ---------------------------------------------------------------- images and upload links

export function imageType(b: Uint8Array): string | null {
  const s = String.fromCharCode(...b.subarray(0, 12));
  if (s.startsWith("\x89PNG\r\n\x1a\n")) return "png";
  if (s.startsWith("\xff\xd8\xff")) return "jpg";
  if (s.startsWith("GIF87a") || s.startsWith("GIF89a")) return "gif";
  if (s.startsWith("RIFF") && s.slice(8, 12) === "WEBP") return "webp";
  return null;
}
const IMAGE_MIME: Record<string, string> = { png: "image/png", jpg: "image/jpeg", gif: "image/gif", webp: "image/webp" };

async function storeImage(env: Env, data: Uint8Array): Promise<string> {
  if (data.length > MAX_IMAGE) throw new UserError(`Images can be up to ${formatSize(MAX_IMAGE)}.`, 413);
  const ext = imageType(data);
  if (!ext) throw new UserError("Use a PNG, JPG, WebP or GIF image.");
  const key = `media/${randomId(16)}.${ext}`;
  await env.FILES.put(key, data, { httpMetadata: { contentType: IMAGE_MIME[ext]!, cacheControl: "public, max-age=31536000, immutable" } });
  return key;
}

const imagesLocked = (p: Project, via: Via) => {
  if (via === "mcp" && p.status !== "draft" && p.status !== "rejected") throw new UserError("This project is public or in review, so its owner changes the images on the site.");
};

export async function setIcon(env: Env, p: Project, data: Uint8Array, via: Via) {
  imagesLocked(p, via);
  const key = await storeImage(env, data);
  await env.DB.prepare("UPDATE projects SET icon_key = ?, updated_at = ? WHERE id = ?").bind(key, Date.now(), p.id).run();
  if (p.icon_key) await env.FILES.delete(p.icon_key);
}

export async function addGalleryImage(env: Env, p: Project, data: Uint8Array, title: string, via: Via) {
  imagesLocked(p, via);
  const n = await env.DB.prepare("SELECT count(*) n FROM gallery WHERE project_id = ?").bind(p.id).first<number>("n");
  if ((n ?? 0) >= MAX_GALLERY) throw new UserError(`The gallery holds ${MAX_GALLERY} images. Delete one first.`);
  const key = await storeImage(env, data);
  await env.DB.prepare("INSERT INTO gallery (id, project_id, r2_key, title, created_at) VALUES (?,?,?,?,?)").bind(randomId(), p.id, key, title.trim().slice(0, 80), Date.now()).run();
}

export async function setAvatar(env: Env, user: User, data: Uint8Array) {
  const key = await storeImage(env, data);
  await env.DB.prepare("UPDATE users SET avatar_key = ? WHERE id = ?").bind(key, user.id).run();
  if (user.avatar_key) await env.FILES.delete(user.avatar_key);
}

/** A one-time link, so an AI with a shell can send a file without putting it through the chat. */
export async function createUploadLink(env: Env, user: User, kind: "file" | "icon" | "gallery", targetId: string): Promise<string> {
  const token = randomId(40);
  await env.DB.prepare("INSERT INTO uploads (token_hash, user_id, kind, target_id, expires_at) VALUES (?,?,?,?,?)")
    .bind(await sha256(token), user.id, kind, targetId, Date.now() + 30 * 60_000).run();
  return `${env.BASE_URL}/upload/${token}`;
}

export async function takeUploadLink(env: Env, token: string) {
  return env.DB.prepare("DELETE FROM uploads WHERE token_hash = ? AND expires_at > ? RETURNING user_id, kind, target_id")
    .bind(await sha256(token), Date.now()).first<{ user_id: string; kind: "file" | "icon" | "gallery"; target_id: string }>();
}

// ---------------------------------------------------------------- downloads and follows

export async function countDownload(env: Env, v: Version, ip: string) {
  const salt = await env.DB.prepare("SELECT value FROM settings WHERE key = 'ip_salt'").first<string>("value");
  const day = Math.floor(Date.now() / DAY);
  const who = (await sha256(`${salt}:${day}:${ip}`)).slice(0, 24);
  const r = await env.DB.prepare("INSERT OR IGNORE INTO download_log (file_id, who, day) VALUES (?,?,?)").bind(v.file_id, who, day).run();
  if (!r.meta.changes) return;
  await env.DB.batch([
    env.DB.prepare("UPDATE versions SET downloads = downloads + 1 WHERE id = ?").bind(v.id),
    env.DB.prepare("UPDATE projects SET downloads = downloads + 1 WHERE id = ?").bind(v.project_id),
    env.DB.prepare("INSERT INTO daily (project_id, day, downloads) VALUES (?, ?, 1) ON CONFLICT(project_id, day) DO UPDATE SET downloads = downloads + 1").bind(v.project_id, day),
  ]);
}

export async function setFollow(env: Env, user: User, p: Project, on: boolean) {
  if (p.status !== "published") throw new UserError("You can follow a project once it's public.");
  await env.DB.batch([
    on ? env.DB.prepare("INSERT OR IGNORE INTO follows (user_id, project_id) VALUES (?,?)").bind(user.id, p.id)
      : env.DB.prepare("DELETE FROM follows WHERE user_id = ? AND project_id = ?").bind(user.id, p.id),
    env.DB.prepare("UPDATE projects SET follows = (SELECT count(*) FROM follows WHERE project_id = ?1) WHERE id = ?1").bind(p.id),
  ]);
}

export async function nightly(env: Env) {
  const now = Date.now();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM sessions WHERE expires_at < ?").bind(now),
    env.DB.prepare("DELETE FROM uploads WHERE expires_at < ?").bind(now),
    env.DB.prepare("DELETE FROM download_log WHERE day < ?").bind(Math.floor(now / DAY) - 1),
    env.DB.prepare("DELETE FROM daily WHERE day < ?").bind(Math.floor(now / DAY) - 400),
    env.DB.prepare("DELETE FROM notifications WHERE created_at < ?").bind(now - 120 * DAY),
  ]);
  await refreshGameVersions(env);
}
