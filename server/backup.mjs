// A consistent copy of every SQLite database under DATA, made while Fetch runs: node server/backup.mjs <folder>
// The updater (deploy/updater.sh) runs it before each new version and once a day, and packs the stored files next to it.
import { DatabaseSync } from "node:sqlite";
import { mkdirSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";

const data = resolve(process.env.DATA ?? "/data"), out = resolve(process.argv[2] ?? join(data, "backup"));
// Cached pages and traces come back by themselves.
const SKIP = ["cache", "observability", "backups"];
const found = [];
const walk = (d) => { for (const f of readdirSync(d)) { const p = join(d, f); if (statSync(p).isDirectory()) { if (p !== out && !SKIP.includes(f)) walk(p); } else if (f.endsWith(".sqlite")) found.push(p); } };
walk(data);
let bad = 0;
for (const f of found) {
  const to = join(out, relative(data, f));
  mkdirSync(dirname(to), { recursive: true });
  let ok = false;
  // Fetch may be writing at the same moment; a copy that doesn't check out is made again.
  for (let tries = 0; tries < 3 && !ok; tries++) {
    try {
      const db = new DatabaseSync(f, { readOnly: true });
      db.exec(`VACUUM INTO '${to.replaceAll("'", "''")}'`);
      db.close();
      const copy = new DatabaseSync(to, { readOnly: true });
      ok = copy.prepare("PRAGMA quick_check").get().quick_check === "ok";
      copy.close();
    } catch (e) { if (tries === 2) console.error(`${f}: ${e.message}`); }
    if (!ok) await new Promise((go) => setTimeout(go, 500));
  }
  if (!ok) bad++;
}
console.log(`${found.length - bad} of ${found.length} databases copied to ${out}`);
process.exit(bad ? 1 : 0);
