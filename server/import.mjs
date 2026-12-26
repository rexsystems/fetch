// Copies Fetch from Cloudflare to this server: every row of the D1 database and every file in the R2 bucket.
// Run it once, before the first start, with a Cloudflare API token that may read D1 and R2:
//   docker compose run --rm -e CLOUDFLARE_API_TOKEN=... -e CLOUDFLARE_ACCOUNT_ID=... fetch node server/import.mjs
// It can be run again: rows are replaced and files that are already here are skipped.
// (`wrangler d1 export` can't be used, because it stops at the search index, which is a virtual table.)
import { migrate, open, options } from "./runtime.mjs";

const env = process.env;
const token = env.CLOUDFLARE_API_TOKEN, account = env.CLOUDFLARE_ACCOUNT_ID;
if (!token || !account) { console.error("Set CLOUDFLARE_API_TOKEN (with D1 Read and Workers R2 Storage Read) and CLOUDFLARE_ACCOUNT_ID."); process.exit(1); }
const dbId = env.D1_ID ?? options.d1Databases.DB.id, bucketName = env.R2_BUCKET ?? options.r2Buckets.FILES.id;
const api = `${env.CLOUDFLARE_API_BASE ?? "https://api.cloudflare.com/client/v4"}/accounts/${account}`;
async function cf(path, init = {}) {
  for (let tries = 0; ; tries++) {
    const r = await fetch(api + path, { ...init, headers: { Authorization: `Bearer ${token}`, ...init.headers } });
    if (r.status === 429 || r.status >= 500) { if (tries < 5) { await new Promise((go) => setTimeout(go, 2000 * (tries + 1))); continue; } }
    if (!r.ok) throw new Error(`${init.method ?? "GET"} ${path}: ${r.status} ${(await r.text()).slice(0, 300)}`);
    return r;
  }
}
const remote = async (sql, params = []) => (await (await cf(`/d1/database/${dbId}/query`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ sql, params }) })).json()).result[0].results;

const mf = open();
await mf.ready;
const db = await migrate(mf);

// Both sides should have the same database changes, or the columns won't line up.
const theirs = (await remote("SELECT name FROM d1_migrations ORDER BY id")).map((r) => r.name);
const ours = (await db.prepare("SELECT name FROM d1_migrations ORDER BY id").all()).results.map((r) => r.name);
const missing = ours.filter((n) => !theirs.includes(n));
if (missing.length) console.warn(`Cloudflare's database doesn't have ${missing.join(", ")} yet. Columns added by those stay empty.`);

// Parents before children, so foreign keys hold at every step.
const tables = (await db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%' AND name != 'd1_migrations' AND name NOT LIKE 'projects_fts%'").all()).results.map((r) => r.name);
const parents = new Map();
for (const t of tables) parents.set(t, (await db.prepare(`SELECT DISTINCT "table" AS p FROM pragma_foreign_key_list(?)`).bind(t).all()).results.map((r) => r.p).filter((p) => p !== t));
const order = [], seen = new Set();
const visit = (t) => { if (seen.has(t)) return; seen.add(t); for (const p of parents.get(t) ?? []) visit(p); order.push(t); };
tables.forEach(visit);
const remoteTables = new Set((await remote("SELECT name FROM sqlite_master WHERE type = 'table'")).map((r) => r.name));

for (const t of order) {
  if (!remoteTables.has(t)) { console.log(`${t}: not on Cloudflare, skipped`); continue; }
  const cols = (await db.prepare("SELECT name FROM pragma_table_info(?)").bind(t).all()).results.map((r) => r.name);
  const theirCols = new Set((await remote(`SELECT name FROM pragma_table_info('${t}')`)).map((r) => r.name));
  const use = cols.filter((c) => theirCols.has(c)), list = use.map((c) => `"${c}"`).join(", ");
  const insert = `INSERT OR REPLACE INTO "${t}" (${list}) VALUES (${use.map(() => "?").join(", ")})`;
  let n = 0;
  for (let offset = 0; ; offset += 500) {
    const rows = await remote(`SELECT ${list} FROM "${t}" LIMIT 500 OFFSET ${offset}`);
    if (!rows.length) break;
    for (let i = 0; i < rows.length; i += 100) await db.batch(rows.slice(i, i + 100).map((r) => db.prepare(insert).bind(...use.map((c) => r[c] ?? null))));
    n += rows.length;
    if (rows.length < 500) break;
  }
  console.log(`${t}: ${n} rows`);
}
await db.batch([db.prepare("DELETE FROM projects_fts"), db.prepare("INSERT INTO projects_fts (project_id, title, summary, slug) SELECT id, title, summary, slug FROM projects")]);
console.log("search index rebuilt");

// Files: icons, gallery images, avatars and every uploaded version.
const bucket = await mf.getR2Bucket("FILES");
let copied = 0, skipped = 0, cursor = "";
do {
  const r = await (await cf(`/r2/buckets/${bucketName}/objects?per_page=1000${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ""}`)).json();
  const list = r.result ?? [];
  cursor = list.length && r.result_info?.is_truncated ? r.result_info.cursor ?? "" : "";
  for (let i = 0; i < list.length; i += 4) {
    await Promise.all(list.slice(i, i + 4).map(async (o) => {
      const have = await bucket.head(o.key);
      if (have && have.size === o.size) { skipped++; return; }
      const f = await cf(`/r2/buckets/${bucketName}/objects/${o.key.split("/").map(encodeURIComponent).join("/")}`);
      await bucket.put(o.key, new Uint8Array(await f.arrayBuffer()), { httpMetadata: { contentType: f.headers.get("Content-Type") ?? undefined } });
      copied++;
    }));
  }
  console.log(`files: ${copied} copied, ${skipped} already here`);
} while (cursor);

await mf.dispose();
console.log("Done. Start Fetch with: docker compose up -d");
