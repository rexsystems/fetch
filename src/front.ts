import { app } from "./app";
import { heavy, type Env } from "./env";

/** Answers that aren't a rendered page, or that need the OAuth helpers, which only exist in the Worker. */
const DIRECT = /^\/(api\/v1|dl|media|upload|settings|authorize|robots\.txt|llms\.txt)(\/|$)/;
const KEEP = 60;

const cookie = (req: Request, name: string) => (req.headers.get("Cookie") ?? "").match(new RegExp(`(?:^|;\\s*)${name}=([^;]*)`))?.[1];

/** Someone who isn't logged in gets the same page as everyone else for a minute. Lists can turn private, so they're always fresh. */
function cacheKey(req: Request): Request | null {
  const url = new URL(req.url);
  if (req.method !== "GET" || url.searchParams.has("m") || /^\/(login|signup|recover|list\/.*)$/.test(url.pathname)) return null;
  if (cookie(req, "__Host-fetch") || cookie(req, "fetch_session")) return null;
  const theme = cookie(req, "theme"), view = cookie(req, "view");
  url.searchParams.set("__look", `${theme === "dark" || theme === "light" ? theme : "auto"}-${view === "cards" ? "cards" : "list"}`);
  return new Request(url);
}

export async function front(req: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
  const { pathname } = new URL(req.url);
  if (DIRECT.test(pathname) || (req.method !== "GET" && pathname !== "/preview")) return app.fetch(req, env, ctx);
  const key = cacheKey(req);
  const hit = key && (await caches.default.match(key));
  if (hit) {
    const h = new Headers(hit.headers);
    h.set("Cache-Control", "private, no-store");
    return new Response(hit.body, { status: hit.status, headers: h });
  }
  const res = await heavy(env, `page-${Math.floor(Math.random() * 4)}`).fetch(req);
  if (key && res.status === 200 && !res.headers.has("Set-Cookie")) {
    const copy = res.clone();
    const h = new Headers(copy.headers);
    h.set("Cache-Control", `public, max-age=${KEEP}`);
    ctx.waitUntil(caches.default.put(key, new Response(copy.body, { status: 200, headers: h })));
  }
  return res;
}
