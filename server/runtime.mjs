// Starts Fetch's Worker in workerd through Miniflare, with everything stored under DATA. Used by serve.mjs and import.mjs.
import { readFileSync, readdirSync, mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { Log, LogLevel, Miniflare, convertV4MiniflareOptions } from "miniflare";

export const root = resolve(import.meta.dirname, "..");
export const options = JSON.parse(readFileSync(resolve(import.meta.dirname, "options.json"), "utf8"));
const env = process.env;
export const data = resolve(env.DATA ?? "/data");

// Every setting the code reads. Ones that aren't set keep the value from wrangler.jsonc, or stay off.
const NAMES = ["BASE_URL", "TURNSTILE_SITEKEY", "TURNSTILE_SECRET", "RESEND_KEY", "MAIL_FROM", "MAIL_A_DAY", "UMAMI_SCRIPT", "UMAMI_ID", "GITHUB_ID", "GITHUB_SECRET", "DISCORD_ID", "DISCORD_SECRET"];
export function settings() {
  const b = { ...options.bindings };
  for (const n of NAMES) if (env[n] !== undefined) { if (env[n] === "") delete b[n]; else b[n] = env[n]; }
  // Tells the privacy page that this isn't Cloudflare.
  b.SELF_HOSTED = "1";
  return b;
}

// `more` is for the tests, which stand in for the sites Fetch talks to.
export function open({ host = "127.0.0.1", port = 0, more = {} } = {}) {
  mkdirSync(data, { recursive: true });
  const o = options, dir = resolve(root, o.main, "..");
  // Written in Miniflare's older, flat form, which it still takes through convertV4MiniflareOptions.
  return new Miniflare(convertV4MiniflareOptions({
    host, port,
    log: new Log(env.LOG === "debug" ? LogLevel.DEBUG : LogLevel.INFO),
    resourcePersistencePath: data,
    // Cloudflare fills in request.cf with the visitor's country and so on. Fetch doesn't read it, so a placeholder is enough.
    cf: false,
    workers: [{
      name: "fetch",
      // The build is one JavaScript file and the WebAssembly it loads.
      modulesRoot: dir, modules: [{ type: "ESModule", path: resolve(root, o.main) }, ...readdirSync(dir).filter((f) => f.endsWith(".wasm")).map((f) => ({ type: "CompiledWasm", path: resolve(dir, f) }))],
      compatibilityDate: o.compatibilityDate, compatibilityFlags: o.compatibilityFlags,
      bindings: settings(), r2Buckets: o.r2Buckets, d1Databases: o.d1Databases, durableObjects: o.durableObjects, ratelimits: o.ratelimits,
      assets: o.assets && { ...o.assets, directory: resolve(root, o.assets.directory) },
      ...more,
    }],
  }));
}

/** Splits a migration into statements. Ours have no triggers and no semicolons inside strings. */
export function statements(sql) {
  return sql.split("\n").map((l) => l.replace(/--.*$/, "")).join("\n").split(/;\s*(?:\n|$)/).map((s) => s.trim()).filter(Boolean);
}

/** The database changes that come with a new version. The list is kept in the same table Wrangler uses, so the two agree. */
export async function migrate(mf) {
  const db = await mf.getD1Database("DB");
  await db.prepare("CREATE TABLE IF NOT EXISTS d1_migrations (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT UNIQUE, applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP NOT NULL)").run();
  const done = new Set((await db.prepare("SELECT name FROM d1_migrations").all()).results.map((r) => r.name));
  const dir = resolve(root, "migrations");
  for (const name of readdirSync(dir).filter((f) => f.endsWith(".sql")).sort()) {
    if (done.has(name)) continue;
    const list = statements(readFileSync(resolve(dir, name), "utf8"));
    await db.batch([...list.map((s) => db.prepare(s)), db.prepare("INSERT INTO d1_migrations (name) VALUES (?)").bind(name)]);
    console.log(`database: applied ${name}`);
  }
  return db;
}
