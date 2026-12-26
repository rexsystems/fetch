// Run once when the image is built: turns wrangler.jsonc into the settings server/serve.mjs starts Fetch with,
// so the running server needs only Miniflare and not all of Wrangler.
import { writeFileSync } from "node:fs";
import { relative, resolve } from "node:path";
import { unstable_getMiniflareWorkerOptions } from "wrangler";

const root = resolve(import.meta.dirname, "..");
const { workerOptions: w, main } = unstable_getMiniflareWorkerOptions(resolve(root, "wrangler.jsonc"), undefined, { remoteBindingsEnabled: false });
const keep = {
  compatibilityDate: w.compatibilityDate, compatibilityFlags: w.compatibilityFlags, modulesRules: w.modulesRules, cronTriggers: w.cronTriggers,
  bindings: w.bindings, r2Buckets: w.r2Buckets, d1Databases: w.d1Databases, durableObjects: w.durableObjects, ratelimits: w.ratelimits,
  assets: w.assets && { ...w.assets, directory: relative(root, w.assets.directory) },
  main: relative(root, main),
};
writeFileSync(resolve(import.meta.dirname, "options.json"), JSON.stringify(keep, null, 2) + "\n");
console.log("server/options.json written");
