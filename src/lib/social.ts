import type { Env, User } from "../env";
import type { Project } from "./projects";
import { UserError, randomId } from "./util";

// ---------------------------------------------------------------- notifications

export interface Notification { id: string; kind: string; title: string; body: string; url: string; seen: number; created_at: number }

export const notify = (env: Env, userId: string, kind: string, title: string, body: string, url: string) =>
  env.DB.prepare("INSERT INTO notifications (id, user_id, kind, title, body, url, created_at) VALUES (?,?,?,?,?,?,?)")
    .bind(randomId(), userId, kind, title.slice(0, 120), body.slice(0, 300), url, Date.now());

/** One row for each follower, made in SQL so a popular project doesn't need a loop. */
export const notifyFollowers = (env: Env, p: Project, number: string) =>
  env.DB.prepare(`INSERT INTO notifications (id, user_id, kind, title, body, url, created_at)
    SELECT lower(hex(randomblob(8))), user_id, 'version', ?, ?, ?, ? FROM follows WHERE project_id = ?`)
    .bind(`${p.title} ${number} is out`, "You follow this project.", `/${p.type}/${p.slug}/versions`, Date.now(), p.id);

export const unseenCount = async (env: Env, userId: string) =>
  (await env.DB.prepare("SELECT count(*) n FROM (SELECT 1 FROM notifications WHERE user_id = ? AND seen = 0 LIMIT 100)").bind(userId).first<number>("n")) ?? 0;

export const listNotifications = async (env: Env, userId: string) =>
  (await env.DB.prepare("SELECT id, kind, title, body, url, seen, created_at FROM notifications WHERE user_id = ? ORDER BY created_at DESC LIMIT 60").bind(userId).all<Notification>()).results;

// ---------------------------------------------------------------- lists people make

export interface Collection { id: string; owner_id: string; owner: string; name: string; about: string; public: number; updated_at: number; items: number }
const C = `SELECT c.*, u.username AS owner, (SELECT count(*) FROM collection_items i JOIN projects p ON p.id = i.project_id WHERE i.collection_id = c.id AND p.status = 'published') AS items
  FROM collections c JOIN users u ON u.id = c.owner_id`;

export const collectionsOf = async (env: Env, userId: string, all: boolean) =>
  (await env.DB.prepare(`${C} WHERE c.owner_id = ? ${all ? "" : "AND c.public = 1"} ORDER BY c.updated_at DESC LIMIT 100`).bind(userId).all<Collection>()).results;

export async function getCollection(env: Env, id: string, user: User | null): Promise<Collection> {
  const c = await env.DB.prepare(`${C} WHERE c.id = ?`).bind(id).first<Collection>();
  if (!c || (!c.public && c.owner_id !== user?.id)) throw new UserError("There's no list here.", 404);
  return c;
}
export async function getOwnCollection(env: Env, id: string, user: User): Promise<Collection> {
  const c = await getCollection(env, id, user);
  if (c.owner_id !== user.id) throw new UserError("Only the owner can change this list.", 403);
  return c;
}

export const collectionProjects = async (env: Env, id: string) =>
  (await env.DB.prepare(`SELECT p.*, u.username AS owner FROM collection_items i JOIN projects p ON p.id = i.project_id JOIN users u ON u.id = p.owner_id
    WHERE i.collection_id = ? AND p.status = 'published' ORDER BY i.added_at DESC LIMIT 90`).bind(id).all<Project>()).results;

const cleanName = (name: string) => {
  const n = name.trim();
  if (n.length < 2 || n.length > 60) throw new UserError("List names are 2 to 60 characters.");
  return n;
};
export async function createCollection(env: Env, user: User, name: string, about = "", isPublic = true): Promise<string> {
  const clean = cleanName(name);
  if (((await env.DB.prepare("SELECT count(*) n FROM collections WHERE owner_id = ?").bind(user.id).first<number>("n")) ?? 0) >= 50) throw new UserError("You have 50 lists. Delete one first.");
  const id = randomId();
  await env.DB.prepare("INSERT INTO collections (id, owner_id, name, about, public, updated_at) VALUES (?,?,?,?,?,?)").bind(id, user.id, clean, about.trim().slice(0, 300), isPublic ? 1 : 0, Date.now()).run();
  return id;
}
export const updateCollection = (env: Env, c: Collection, name: string, about: string, isPublic: boolean) =>
  env.DB.prepare("UPDATE collections SET name = ?, about = ?, public = ?, updated_at = ? WHERE id = ?").bind(cleanName(name), about.trim().slice(0, 300), isPublic ? 1 : 0, Date.now(), c.id).run();
export const deleteCollection = (env: Env, c: Collection) => env.DB.prepare("DELETE FROM collections WHERE id = ?").bind(c.id).run();

export async function setInCollection(env: Env, c: Collection, p: Project, on: boolean) {
  if (on && p.status !== "published") throw new UserError("Only public projects fit in a list.");
  if (on && c.items >= 90) throw new UserError("A list holds 90 projects.");
  await env.DB.batch([
    on ? env.DB.prepare("INSERT OR IGNORE INTO collection_items (collection_id, project_id, added_at) VALUES (?,?,?)").bind(c.id, p.id, Date.now())
      : env.DB.prepare("DELETE FROM collection_items WHERE collection_id = ? AND project_id = ?").bind(c.id, p.id),
    env.DB.prepare("UPDATE collections SET updated_at = ? WHERE id = ?").bind(Date.now(), c.id),
  ]);
}
export const listsHolding = async (env: Env, userId: string, projectId: string) =>
  new Set((await env.DB.prepare("SELECT i.collection_id id FROM collection_items i JOIN collections c ON c.id = i.collection_id WHERE c.owner_id = ? AND i.project_id = ?").bind(userId, projectId).all<{ id: string }>()).results.map((r) => r.id));

// ---------------------------------------------------------------- numbers

export const DAY = 86400_000;
export async function downloadsByDay(env: Env, projectIds: string[], days = 30): Promise<{ day: number; downloads: number }[]> {
  const today = Math.floor(Date.now() / DAY);
  const rows = projectIds.length ? (await env.DB.prepare(`SELECT day, sum(downloads) downloads FROM daily WHERE project_id IN (${projectIds.map(() => "?").join(",")}) AND day > ? GROUP BY day`)
    .bind(...projectIds, today - days).all<{ day: number; downloads: number }>()).results : [];
  const by = new Map(rows.map((r) => [r.day, r.downloads]));
  return Array.from({ length: days }, (_, i) => { const day = today - days + 1 + i; return { day, downloads: by.get(day) ?? 0 }; });
}

/** Real counts for the front page and the category wall. */
export async function siteCounts(env: Env) {
  const [types, cats] = await env.DB.batch<{ type: string; value: string; n: number; d: number }>([
    env.DB.prepare("SELECT type, count(*) n, sum(downloads) d FROM projects WHERE status = 'published' GROUP BY type"),
    env.DB.prepare("SELECT p.type, t.value, count(*) n FROM project_tags t JOIN projects p ON p.id = t.project_id WHERE t.kind = 'category' AND p.status = 'published' GROUP BY p.type, t.value ORDER BY n DESC"),
  ]);
  return { types: new Map(types!.results.map((r) => [r.type, r.n])), categories: cats!.results };
}
