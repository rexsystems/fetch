// Runs one SQL statement on the database, for the odd job by hand:
//   docker compose exec fetch node server/sql.mjs "UPDATE users SET role = 'admin' WHERE username = ?" you
import { open } from "./runtime.mjs";

const [sql, ...args] = process.argv.slice(2);
if (!sql) { console.error('Usage: node server/sql.mjs "SQL" [values for each ?]'); process.exit(1); }
const mf = open();
try {
  const db = await mf.getD1Database("DB");
  const r = await db.prepare(sql).bind(...args).all();
  if (r.results?.length) console.table(r.results); else console.log(`${r.meta?.changes ?? 0} rows changed`);
} finally { await mf.dispose(); }
