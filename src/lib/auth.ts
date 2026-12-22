import type { Context, MiddlewareHandler } from "hono";
import { getCookie, setCookie, deleteCookie } from "hono/cookie";
import type { AppEnv, Env, User } from "../env";
import { UserError, hex, randomId, safeEqual, sha256, unhex } from "./util";

const ITERATIONS = 100_000; // the most Workers allows
const SESSION_DAYS = 60;
export const USER_COLS = "id, username, bio, avatar_key, role, trusted, banned, modrinth_user, created_at";
const RESERVED = new Set(["admin", "administrator", "moderator", "mod", "staff", "support", "system", "official", "root", "api", "mojang", "minecraft", "rexsystems", "rex", "null", "undefined"]);

async function derive(password: string, salt: Uint8Array<ArrayBuffer>, iterations: number): Promise<string> {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(password), "PBKDF2", false, ["deriveBits"]);
  return hex(await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt, iterations }, key, 256));
}

export async function hashPassword(password: string): Promise<string> {
  const salt = crypto.getRandomValues(new Uint8Array(16));
  return `pbkdf2$${ITERATIONS}$${hex(salt)}$${await derive(password, salt, ITERATIONS)}`;
}

export async function verifyPassword(password: string, stored: string): Promise<boolean> {
  const [, iter, salt, want] = stored.split("$");
  if (!iter || !salt || !want) return false;
  return safeEqual(await derive(password, unhex(salt), Number(iter)), want);
}

/** Verified against when the username doesn't exist, so both cases take as long. */
const DUMMY = `pbkdf2$${ITERATIONS}$${"00".repeat(16)}$${"00".repeat(32)}`;

const isSecure = (env: Env) => env.BASE_URL.startsWith("https:");
const cookieName = (env: Env) => (isSecure(env) ? "__Host-fetch" : "fetch_session");

export function checkPassword(p: string) {
  if (p.length < 10) throw new UserError("Use a password with at least 10 characters.");
  if (p.length > 200) throw new UserError("Passwords can be up to 200 characters.");
}

const newRecoveryCode = () => [1, 2, 3, 4].map(() => randomId(5).toLowerCase()).join("-");

export async function signUp(env: Env, username: string, password: string) {
  if (!/^[A-Za-z0-9_-]{3,24}$/.test(username)) throw new UserError("Usernames are 3 to 24 letters, numbers, dashes or underscores.");
  if (RESERVED.has(username.toLowerCase())) throw new UserError("That username is reserved. Pick another one.");
  checkPassword(password);
  if (await env.DB.prepare("SELECT 1 FROM users WHERE username = ?").bind(username).first()) throw new UserError("That username is taken.", 409);
  const id = randomId();
  const recovery = newRecoveryCode();
  try {
    await env.DB.prepare("INSERT INTO users (id, username, password_hash, recovery_hash, created_at) VALUES (?,?,?,?,?)")
      .bind(id, username, await hashPassword(password), await sha256(recovery), Date.now()).run();
  } catch (e) {
    if (String(e).includes("UNIQUE")) throw new UserError("That username is taken.", 409);
    throw e;
  }
  return { id, recovery };
}

export async function logIn(env: Env, username: string, password: string): Promise<string> {
  const row = await env.DB.prepare("SELECT id, password_hash, banned FROM users WHERE username = ?").bind(username)
    .first<{ id: string; password_hash: string; banned: number }>();
  const ok = await verifyPassword(password, row?.password_hash ?? DUMMY);
  if (!row || !ok) throw new UserError("Wrong username or password.", 401);
  if (row.banned) throw new UserError("This account is suspended.", 403);
  return row.id;
}

export async function recover(env: Env, username: string, code: string, password: string) {
  checkPassword(password);
  const row = await env.DB.prepare("SELECT id, recovery_hash FROM users WHERE username = ? AND banned = 0").bind(username)
    .first<{ id: string; recovery_hash: string }>();
  const given = await sha256(code.trim().toLowerCase());
  if (!row || !safeEqual(given, row.recovery_hash)) throw new UserError("That username and recovery code don't match.", 401);
  const recovery = newRecoveryCode();
  await env.DB.batch([
    env.DB.prepare("UPDATE users SET password_hash = ?, recovery_hash = ? WHERE id = ?").bind(await hashPassword(password), await sha256(recovery), row.id),
    env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(row.id),
    env.DB.prepare("DELETE FROM tokens WHERE user_id = ?").bind(row.id),
  ]);
  return { id: row.id, recovery };
}

export async function startSession(c: Context<AppEnv>, userId: string) {
  const token = randomId(40);
  const expires = Date.now() + SESSION_DAYS * 86400_000;
  await c.env.DB.prepare("INSERT INTO sessions (id_hash, user_id, expires_at) VALUES (?,?,?)").bind(await sha256(token), userId, expires).run();
  setCookie(c, cookieName(c.env), token, { httpOnly: true, secure: isSecure(c.env), sameSite: "Lax", path: "/", maxAge: SESSION_DAYS * 86400 });
}

export async function endSession(c: Context<AppEnv>) {
  const token = getCookie(c, cookieName(c.env));
  if (token) await c.env.DB.prepare("DELETE FROM sessions WHERE id_hash = ?").bind(await sha256(token)).run();
  deleteCookie(c, cookieName(c.env), { path: "/", secure: isSecure(c.env) });
}

export const loadUser: MiddlewareHandler<AppEnv> = async (c, next) => {
  const token = getCookie(c, cookieName(c.env));
  let user: User | null = null;
  if (token) {
    user = await c.env.DB.prepare(`SELECT ${USER_COLS.split(", ").map((x) => "u." + x).join(", ")} FROM sessions s JOIN users u ON u.id = s.user_id
      WHERE s.id_hash = ? AND s.expires_at > ? AND u.banned = 0`).bind(await sha256(token), Date.now()).first<User>();
  }
  c.set("user", user);
  const theme = getCookie(c, "theme");
  c.set("theme", theme === "light" || theme === "dark" ? theme : "auto");
  await next();
};

/** Browsers always send Origin on these requests, so a mismatch or a missing one is not our own page. */
export const sameOrigin: MiddlewareHandler<AppEnv> = async (c, next) => {
  if (!["GET", "HEAD", "OPTIONS"].includes(c.req.method) && c.req.header("Origin") !== new URL(c.env.BASE_URL).origin) {
    throw new UserError("That request didn't come from this site. Reload the page and try again.", 403);
  }
  await next();
};

export function needUser(c: Context<AppEnv>): User {
  const u = c.get("user");
  if (!u) throw new UserError("Log in first.", 401);
  return u;
}

export const isMod = (u: User | null) => !!u && u.role !== "user";

export const clientIp = (c: Context<AppEnv>) => c.req.header("CF-Connecting-IP") ?? "local";

export async function limitAuth(c: Context<AppEnv>) {
  if (!(await c.env.RL_AUTH.limit({ key: clientIp(c) })).success) throw new UserError("Too many tries. Wait a minute, then try again.", 429);
}
export async function limitWrite(env: Env, userId: string) {
  if (!(await env.RL_WRITE.limit({ key: userId })).success) throw new UserError("Too many changes at once. Wait a minute, then try again.", 429);
}

export async function createToken(env: Env, userId: string, name: string): Promise<string> {
  const n = await env.DB.prepare("SELECT count(*) n FROM tokens WHERE user_id = ?").bind(userId).first<number>("n");
  if ((n ?? 0) >= 20) throw new UserError("You have 20 tokens already. Delete one first.");
  const token = `fetch_${randomId(40)}`;
  await env.DB.prepare("INSERT INTO tokens (id, user_id, name, token_hash, hint, created_at) VALUES (?,?,?,?,?,?)")
    .bind(randomId(), userId, name.trim().slice(0, 60) || "Token", await sha256(token), token.slice(-4), Date.now()).run();
  return token;
}

export async function userFromToken(env: Env, token: string): Promise<User | null> {
  if (!/^fetch_[A-Za-z0-9]{40}$/.test(token)) return null;
  const hash = await sha256(token);
  const user = await env.DB.prepare(`SELECT ${USER_COLS.split(", ").map((x) => "u." + x).join(", ")} FROM tokens t JOIN users u ON u.id = t.user_id
    WHERE t.token_hash = ? AND u.banned = 0`).bind(hash).first<User>();
  if (user) await env.DB.prepare("UPDATE tokens SET last_used_at = ? WHERE token_hash = ?").bind(Date.now(), hash).run();
  return user;
}

export const getUserById = (env: Env, id: string) =>
  env.DB.prepare(`SELECT ${USER_COLS} FROM users WHERE id = ? AND banned = 0`).bind(id).first<User>();
