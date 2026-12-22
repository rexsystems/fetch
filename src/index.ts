import { OAuthProvider } from "@cloudflare/workers-oauth-provider";
import type { Env } from "./env";
import { front } from "./front";
import { userFromToken } from "./lib/auth";
import { runImports } from "./lib/github";
import { nightly } from "./lib/projects";
import { mcpHandler } from "./routes/mcp";

let provider: OAuthProvider<Env> | null = null;

/** MCP clients log in through OAuth. A token from Settings works in the same header. */
const getProvider = (env: Env) => (provider ??= new OAuthProvider<Env>({
  apiRoute: `${env.BASE_URL}/mcp`,
  apiHandler: mcpHandler as never,
  defaultHandler: { fetch: (req: Request, e: Env, ctx: ExecutionContext) => front(req, e, ctx) } as never,
  authorizeEndpoint: `${env.BASE_URL}/authorize`,
  tokenEndpoint: `${env.BASE_URL}/oauth/token`,
  clientRegistrationEndpoint: `${env.BASE_URL}/oauth/register`,
  scopesSupported: ["drafts"],
  accessTokenTTL: 3600,
  refreshTokenTTL: 90 * 86400,
  resourceMetadata: { resource: `${env.BASE_URL}/mcp`, resource_name: "Fetch" },
  resolveExternalToken: async ({ token, env: e }) => {
    const user = await userFromToken(e, token);
    return user && { props: { userId: user.id }, audience: `${e.BASE_URL}/mcp` };
  },
}));

export { Heavy } from "./heavy";

export default {
  fetch: (req, env, ctx) => getProvider(env).fetch(req, env, ctx),
  scheduled: (e, env, ctx) => ctx.waitUntil(e.cron === "17 3 * * *" ? nightly(env) : runImports(env, 3)),
} satisfies ExportedHandler<Env>;
