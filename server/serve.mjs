// Fetch on your own server. The same build that runs on Cloudflare runs here, in workerd (Cloudflare's open-source runtime),
// through Miniflare: the database is SQLite and the files are stored on disk, all under DATA (default /data).
// Settings come from environment variables with the same names as in wrangler.jsonc and the Worker's secrets. See SELF-HOSTING.md.
import { data, migrate, open, options, settings } from "./runtime.mjs";

const env = process.env;
if (!settings().BASE_URL) { console.error("Set BASE_URL to the address people open, like https://fetch.example.com"); process.exit(1); }
const mf = open({ host: env.HOST ?? "0.0.0.0", port: Number(env.PORT ?? 8787) });
const ready = await mf.ready;
await migrate(mf);

// Timers, like Cloudflare's cron triggers, in UTC.
function due(cron, d) {
  const [min, hour, dom, mon, dow] = cron.trim().split(/\s+/);
  const fits = (part, v, lo) => part.split(",").some((p) => {
    const [range, step] = p.split("/"), every = Number(step ?? 1);
    if (range === "*") return (v - lo) % every === 0;
    const [a, b] = range.split("-").map(Number);
    if (b === undefined) return step ? v >= a && (v - a) % every === 0 : v === a;
    return v >= a && v <= b && (v - a) % every === 0;
  });
  return fits(min, d.getUTCMinutes(), 0) && fits(hour, d.getUTCHours(), 0) && fits(dom, d.getUTCDate(), 1) && fits(mon, d.getUTCMonth() + 1, 1) && fits(dow, d.getUTCDay(), 0);
}
const worker = await mf.getWorker();
let last = 0;
setInterval(() => {
  const now = new Date();
  now.setUTCSeconds(0, 0);
  if (now.getTime() === last) return;
  last = now.getTime();
  for (const cron of options.cronTriggers ?? []) if (due(cron, now)) worker.scheduled({ cron, scheduledTime: now }).then((r) => { if (r.outcome !== "ok" || env.LOG === "debug") console.log(`timer ${cron}: ${r.outcome}`); }, (e) => console.error(`timer ${cron}:`, e));
}, 10_000).unref();

console.log(`Fetch is running at ${ready.href}, for ${settings().BASE_URL}. Data is kept in ${data}.`);
for (const s of ["SIGTERM", "SIGINT"]) process.on(s, async () => { await mf.dispose(); process.exit(0); });
