import type { Child, FC, PropsWithChildren } from "hono/jsx";
import { raw } from "hono/html";
import type { User } from "../env";
import { AI_LABEL, CATEGORIES, LOADER_LABEL, TYPE_LABEL, type AiLevel } from "../lib/catalog";
import type { Project, Status } from "../lib/projects";
import { compactVersions, formatCount, timeAgo } from "../lib/util";

export const TYPE_PATH = { plugin: "/plugins", resourcepack: "/resource-packs", datapack: "/datapacks" } as const;
export const projectUrl = (p: Pick<Project, "type" | "slug">) => `/${p.type}/${p.slug}`;
export const media = (key: string) => `/${key}`;

const PATHS: Record<string, string> = {
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 5 5"/>',
  down: '<path d="M12 4v11m0 0 4.5-4.5M12 15l-4.5-4.5M5 20h14"/>',
  heart: '<path d="M12 20s-7.5-4.6-7.5-10A4.3 4.3 0 0 1 12 7.2 4.3 4.3 0 0 1 19.5 10c0 5.4-7.5 10-7.5 10z"/>',
  clock: '<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  theme: '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor"/>',
  filter: '<path d="M4 7h16M7 12h10M10 17h4"/>',
  file: '<path d="M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 6 19V5a1.5 1.5 0 0 1 1-1.5z"/><path d="M13.5 3.5V8H18"/>',
};
export const Icon: FC<{ name: keyof typeof PATHS & string; size?: number }> = ({ name, size = 18 }) => (
  <svg class="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{raw(PATHS[name] ?? "")}</svg>
);

export const Ball: FC<{ size?: number; class?: string }> = ({ size = 26, class: cls }) => (
  <svg class={`ball ${cls ?? ""}`} width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
    <circle cx="16" cy="16" r="15" class="ball-fill" />
    <path d="M5 6.5c5.500 5 5.500 14 0 19M27 6.500c-5.500 5-5.500 14 0 19" class="ball-seam" fill="none" stroke-width="2.600" stroke-linecap="round" />
  </svg>
);

const initialsHue = (s: string) => [...s].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % 5;
export const ProjectIcon: FC<{ p: Pick<Project, "icon_key" | "title">; size?: "s" | "m" | "l" }> = ({ p, size = "m" }) =>
  p.icon_key ? <img class={`pic pic-${size}`} src={media(p.icon_key)} alt="" loading="lazy" />
    : <span class={`pic pic-${size} pic-letter tone-${initialsHue(p.title)}`} aria-hidden="true">{[...p.title][0]?.toUpperCase()}</span>;

export const Avatar: FC<{ u: Pick<User, "avatar_key" | "username">; size?: "s" | "m" | "l" }> = ({ u, size = "s" }) =>
  u.avatar_key ? <img class={`pic round pic-${size}`} src={media(u.avatar_key)} alt="" />
    : <span class={`pic round pic-${size} pic-letter tone-${initialsHue(u.username)}`} aria-hidden="true">{u.username[0]?.toUpperCase()}</span>;

export const AiTag: FC<{ ai: AiLevel }> = ({ ai }) => (ai === "none" ? null : <span class={`tag tag-ai-${ai}`}>{AI_LABEL[ai]}</span>);

const STATUS: Record<Status, string> = { draft: "Draft", review: "In review", published: "Public", rejected: "Needs changes" };
export const StatusTag: FC<{ status: Status }> = ({ status }) => <span class={`tag tag-${status}`}>{STATUS[status]}</span>;

export interface Tags { category: string[]; loader: string[]; game: string[] }

export const ProjectRow: FC<{ p: Project; tags?: Tags; known: string[]; showType?: boolean }> = ({ p, tags, known, showType }) => {
  const games = compactVersions(tags?.game ?? [], known);
  return (
    <li class="row">
      <ProjectIcon p={p} />
      <div class="row-main">
        <h3><a href={projectUrl(p)}>{p.title}</a> <span class="by">by <a href={`/user/${p.owner}`}>{p.owner}</a></span></h3>
        <p>{p.summary}</p>
        <div class="tags">
          <AiTag ai={p.ai} />
          {showType && <span class="tag">{TYPE_LABEL[p.type].one}</span>}
          {(tags?.category ?? []).map((c) => <span class="tag">{CATEGORIES[p.type][c] ?? c}</span>)}
          {(tags?.loader ?? []).slice(0, 4).map((l) => <span class="tag tag-line">{LOADER_LABEL[l] ?? l}</span>)}
          {games.length > 0 && <span class="tag tag-line">{games.slice(0, 2).join(", ")}{games.length > 2 ? ` +${games.length - 2}` : ""}</span>}
        </div>
      </div>
      <dl class="row-stats">
        <div><dt><Icon name="down" /><span class="sr">Downloads</span></dt><dd>{formatCount(p.downloads)}</dd></div>
        <div><dt><Icon name="heart" /><span class="sr">Followers</span></dt><dd>{formatCount(p.follows)}</dd></div>
        <div><dt><Icon name="clock" /><span class="sr">Updated</span></dt><dd>{timeAgo(p.updated_at)}</dd></div>
      </dl>
    </li>
  );
};

export const Copy: FC<{ text: string; label?: string }> = ({ text, label = "Copy" }) => (
  <span class="copy"><code>{text}</code><button type="button" class="btn small" data-copy={text}><Icon name="copy" size={16} /><span>{label}</span></button></span>
);

export const Field: FC<PropsWithChildren<{ label: string; hint?: Child; for?: string }>> = ({ label, hint, children, for: id }) => (
  <div class="field"><label for={id}>{label}</label>{hint && <p class="hint">{hint}</p>}{children}</div>
);

export const Notice: FC<PropsWithChildren<{ kind?: "info" | "bad" | "good" }>> = ({ kind = "info", children }) => (
  <div class={`notice notice-${kind}`} role={kind === "bad" ? "alert" : "status"}>{children}</div>
);

interface LayoutProps { title: string; user: User | null; theme: string; description?: string; path?: string; image?: string; base: string; wide?: boolean; noindex?: boolean; notice?: string; error?: string; current?: string }

export const Layout: FC<PropsWithChildren<LayoutProps>> = ({ title, user, theme, description, path, image, base, noindex, notice, error, current, children }) => (
  <>
    {raw("<!doctype html>")}
    <html lang="en" data-theme={theme === "auto" ? undefined : theme}>
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{title === "Fetch" ? "Fetch: free Minecraft plugins, resource packs and datapacks" : `${title} on Fetch`}</title>
        <meta name="description" content={description ?? "Free Minecraft plugins, resource packs and datapacks. AI-made work is welcome, and always labelled."} />
        {noindex && <meta name="robots" content="noindex" />}
        {path !== undefined && <link rel="canonical" href={base + path} />}
        <meta property="og:title" content={title} />
        <meta property="og:site_name" content="Fetch" />
        {description && <meta property="og:description" content={description} />}
        {image && <meta property="og:image" content={base + image} />}
        <meta name="color-scheme" content="light dark" />
        <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
        <link rel="preload" href="/fonts/gabarito-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin="" />
        <link rel="stylesheet" href="/style.css" />
        <script src="/app.js" defer></script>
      </head>
      <body>
        <a class="skip" href="#main">Skip to content</a>
        <header class="top">
          <div class="wrap top-in">
            <a class="logo" href="/"><Ball size={26} />Fetch</a>
            <nav aria-label="Main">
              {(["plugin", "resourcepack", "datapack"] as const).map((t) => <a href={TYPE_PATH[t]} aria-current={current === t ? "page" : undefined}>{TYPE_LABEL[t].many}</a>)}
              <a href="/connect" aria-current={current === "connect" ? "page" : undefined}>Connect AI</a>
            </nav>
            <div class="top-end">
              <button type="button" class="btn ghost square" data-theme-toggle aria-label="Switch between light and dark"><Icon name="theme" /></button>
              {user ? (
                <>
                  <a class="btn small" href="/new"><Icon name="plus" size={16} /><span class="wide-only">New project</span></a>
                  <details class="menu">
                    <summary aria-label="Your account"><Avatar u={user} /></summary>
                    <div class="menu-list">
                      <a href="/manage">Your projects</a>
                      <a href={`/user/${user.username}`}>Your profile</a>
                      <a href="/following">Following</a>
                      <a href="/settings">Settings</a>
                      {user.role !== "user" && <a href="/moderation">Moderation</a>}
                      <form method="post" action="/logout"><button type="submit">Log out</button></form>
                    </div>
                  </details>
                </>
              ) : (
                <><a class="btn ghost small" href="/login">Log in</a><a class="btn small primary" href="/signup">Sign up</a></>
              )}
            </div>
          </div>
        </header>
        <main id="main">
          {(notice || error) && <div class="wrap flash">{error ? <Notice kind="bad">{error}</Notice> : <Notice kind="good">{notice}</Notice>}</div>}
          {children}
        </main>
        <footer class="bottom">
          <div class="wrap bottom-in">
            <p>Fetch is made by <a href="https://rexsystems.me">RexSystems</a>. It isn't an official Minecraft product, and isn't approved by or associated with Mojang or Microsoft.</p>
            <nav aria-label="Footer"><a href="/rules">Rules</a><a href="/privacy">Privacy</a><a href="/api">API</a><a href="https://github.com/rexsystems/fetch">Source code</a></nav>
          </div>
        </footer>
      </body>
    </html>
  </>
);
