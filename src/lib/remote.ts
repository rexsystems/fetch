import type { Env, User } from "../env";
import { CATEGORIES, LICENSES, LOADERS, MAX_FILE, MAX_IMAGE, type ProjectType } from "./catalog";
import { createProject, createVersion, gameVersions, setIcon, storeFile, type Project } from "./projects";
import { UserError, randomId, sha256 } from "./util";

const UA = "rexsystems/fetch (https://fetch.rexsystems.me)";

/** Fetches only from the hosts given, redirects included. */
async function fetchFrom(start: string, hosts: string[], max: number): Promise<{ body: ReadableStream<Uint8Array>; size: number }> {
  let url = start;
  for (let hop = 0; hop < 5; hop++) {
    let u: URL;
    try { u = new URL(url); } catch { throw new UserError("That isn't a valid link."); }
    if (u.protocol !== "https:" || u.port || !hosts.includes(u.hostname)) throw new UserError(`Files can only be fetched from ${hosts.slice(0, 2).join(" or ")}.`);
    const res = await fetch(u, { redirect: "manual", headers: { "User-Agent": UA } });
    if (res.status >= 300 && res.status < 400) {
      const next = res.headers.get("Location");
      if (!next) break;
      url = new URL(next, u).toString();
      continue;
    }
    if (!res.ok || !res.body) throw new UserError(`The link answered with an error (${res.status}).`);
    const size = Number(res.headers.get("Content-Length"));
    if (size > max) throw new UserError("That file is over the size limit.", 413);
    if (size > 0 && !res.headers.get("Content-Encoding")) return { body: res.body, size };
    return buffer(res.body, max);
  }
  throw new UserError("That link redirects too many times.");
}

async function buffer(body: ReadableStream<Uint8Array>, max: number) {
  const parts: Uint8Array[] = [];
  let size = 0;
  for await (const p of body as unknown as AsyncIterable<Uint8Array>) {
    size += p.length;
    if (size > max) throw new UserError("That file is over the size limit.", 413);
    parts.push(p);
  }
  const blob = new Blob(parts as unknown as ArrayBuffer[]);
  return { body: blob.stream() as ReadableStream<Uint8Array>, size };
}

const GITHUB = ["github.com", "raw.githubusercontent.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];

/** Null when GitHub has no such page. */
export async function fetchGithubText(url: string): Promise<string | null> {
  const res = await fetch(url, { headers: { "User-Agent": UA } });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return (await res.text()).slice(0, 400_000);
}

export async function fetchGithubFile(url: string, type: ProjectType, max = MAX_FILE[type]) {
  const f = await fetchFrom(url, GITHUB, max);
  return { ...f, name: decodeURIComponent(new URL(url).pathname.split("/").pop() ?? "") };
}

/** The official jar from Maven Central, to compare a bundled library with. */
export async function mavenLibrary(path: string, version: string): Promise<Uint8Array | null> {
  const res = await fetch(`https://repo1.maven.org/maven2/${path}/${version}/${path.split("/").pop()}-${version}.jar`);
  if (!res.ok || Number(res.headers.get("Content-Length")) > 30 * 1024 * 1024) return null;
  return new Uint8Array(await res.arrayBuffer());
}

// ---------------------------------------------------------------- Modrinth import

const API = "https://api.modrinth.com/v2";
interface MrProject {
  id: string; slug: string; project_type: string; title: string; description: string; body: string; categories: string[]; loaders: string[];
  icon_url: string | null; license: { id: string } | null; source_url: string | null; issues_url: string | null; wiki_url: string | null; discord_url: string | null; downloads: number;
}
interface MrVersion {
  id: string; version_number: string; version_type: "release" | "beta" | "alpha"; changelog: string | null; game_versions: string[]; loaders: string[]; date_published: string;
  files: { url: string; filename: string; primary: boolean; size: number }[];
}

async function mr<T>(path: string): Promise<T> {
  const res = await fetch(API + path, { headers: { "User-Agent": UA } });
  if (res.status === 404) throw new UserError("Modrinth doesn't know that name.", 404);
  if (!res.ok) throw new UserError("Modrinth isn't answering right now. Try again in a minute.");
  return (await res.json()) as T;
}

/** Proof of ownership: this code has to be in the Modrinth profile's bio. */
export const modrinthCode = async (env: Env, user: User) => {
  const salt = await env.DB.prepare("SELECT value FROM settings WHERE key = 'ip_salt'").first<string>("value");
  return `fetch-${(await sha256(`modrinth:${salt}:${user.id}`)).slice(0, 12)}`;
};

export async function linkModrinth(env: Env, user: User, name: string) {
  if (!/^[\w-]{1,64}$/.test(name)) throw new UserError("That isn't a Modrinth username.");
  const u = await mr<{ id: string; username: string; bio: string | null }>(`/user/${encodeURIComponent(name)}`);
  if (!(u.bio ?? "").includes(await modrinthCode(env, user))) throw new UserError(`The code isn't in ${u.username}'s Modrinth bio yet. Save your profile there, then try again.`);
  await env.DB.prepare("UPDATE users SET modrinth_user = ? WHERE id = ?").bind(u.id, user.id).run();
}

export function modrinthType(p: Pick<MrProject, "project_type" | "loaders">): ProjectType | null {
  if (p.project_type === "resourcepack") return "resourcepack";
  if (p.loaders.some((l) => (LOADERS as readonly string[]).includes(l))) return "plugin";
  if (p.loaders.includes("datapack")) return "datapack";
  return null;
}

export async function listModrinth(user: User) {
  if (!user.modrinth_user) return [];
  const list = await mr<MrProject[]>(`/user/${user.modrinth_user}/projects`);
  return list.map((p) => ({ project: p, type: modrinthType(p) })).filter((x): x is { project: MrProject; type: ProjectType } => x.type !== null)
    .sort((a, b) => b.project.downloads - a.project.downloads);
}

const CATEGORY_MAP: Record<string, string> = {
  adventure: "adventure", "game-mechanics": "games", minigame: "games", equipment: "equipment", magic: "magic", mobs: "mobs", technology: "technology",
  worldgen: "world", storage: "utility", transportation: "teleport", decoration: "cosmetic", cursed: "fun", food: "fun",
};

export async function importModrinth(env: Env, user: User, id: string, ai: "none" | "assisted" | "generated"): Promise<Project> {
  const found = (await listModrinth(user)).find((x) => x.project.id === id);
  if (!found) throw new UserError("That project isn't on your Modrinth account.", 403);
  const { type } = found;
  const src = await mr<MrProject>(`/project/${id}`);
  const known = await gameVersions(env);
  const link = (s: string | null) => (s && /^https:\/\/[^\s"'<>]+$/.test(s) ? s : "");
  const license = Object.keys(LICENSES).find((l) => l.toLowerCase() === src.license?.id.toLowerCase()) ?? "ARR";
  const project = await createProject(env, user, {
    type, title: src.title.slice(0, 64), slug: src.slug, summary: src.description.slice(0, 200).padEnd(10, "."), body: src.body.slice(0, 60_000),
    categories: [...new Set(src.categories.map((c) => (c in CATEGORIES[type] ? c : CATEGORY_MAP[c] ?? "")).filter((c) => c in CATEGORIES[type]))].slice(0, 4),
    license, links: { source: link(src.source_url), issues: link(src.issues_url), wiki: link(src.wiki_url), discord: link(src.discord_url) }, ai,
  }, "import");
  if (src.icon_url) {
    try {
      const icon = await fetchFrom(src.icon_url, ["cdn.modrinth.com"], MAX_IMAGE);
      await setIcon(env, project, new Uint8Array(await new Response(icon.body).arrayBuffer()), "import");
    } catch (e) { console.warn("icon import", e); }
  }
  const versions = (await mr<MrVersion[]>(`/project/${id}/version`)).sort((a, b) => a.date_published.localeCompare(b.date_published)).slice(-3);
  for (const v of versions) {
    const file = v.files.find((f) => f.primary) ?? v.files[0];
    const games = v.game_versions.filter((g) => known.includes(g));
    if (!file || !games.length) continue;
    try {
      const number = v.version_number.replace(/[^\w.+\-]/g, "-").slice(0, 32) || randomId(6);
      const made = await createVersion(env, project, {
        number, channel: v.version_type, changelog: (v.changelog ?? "").slice(0, 30_000), game_versions: games,
        loaders: type === "plugin" ? v.loaders.filter((l) => (LOADERS as readonly string[]).includes(l)) : [],
      }, "import");
      const f = await fetchFrom(file.url, ["cdn.modrinth.com"], MAX_FILE[type]);
      await storeFile(env, project, made, file.filename, f.body, f.size);
    } catch (e) {
      if (!(e instanceof UserError)) throw e;
      console.warn("version import", v.version_number, e.message);
    }
  }
  return project;
}
