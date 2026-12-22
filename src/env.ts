import type { Heavy } from "./heavy";
import type { OAuthHelpers } from "@cloudflare/workers-oauth-provider";

export interface RateLimit {
  limit(o: { key: string }): Promise<{ success: boolean }>;
}

export interface Env {
  DB: D1Database;
  FILES: R2Bucket;
  OAUTH_KV: KVNamespace;
  ASSETS: Fetcher;
  RL_AUTH: RateLimit;
  RL_WRITE: RateLimit;
  HEAVY: DurableObjectNamespace<Heavy>;
  BASE_URL: string;
  OAUTH_PROVIDER: OAuthHelpers;
}

export interface User {
  id: string;
  username: string;
  bio: string;
  avatar_key: string | null;
  role: "user" | "moderator" | "admin";
  trusted: number;
  banned: number;
  modrinth_user: string | null;
  created_at: number;
}

/** An instance for one piece of heavy work. Different names run side by side. */
export const heavy = (env: Env, name: string) => env.HEAVY.get(env.HEAVY.idFromName(name));

export type AppEnv = {
  Bindings: Env;
  Variables: { user: User | null; theme: "light" | "dark" | "auto" };
};
