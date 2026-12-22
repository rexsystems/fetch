import type { Child, FC, PropsWithChildren } from "hono/jsx";
import { raw } from "hono/html";
import type { User } from "../env";
import { AI_LABEL, CATEGORIES, LOADER_LABEL, TYPE_LABEL } from "../lib/catalog";
import type { Project, Status } from "../lib/projects";
import { compactVersions, formatCount, timeAgo } from "../lib/util";
import { ballSvg, hasIcon, iconSvg } from "./icons";

export const TYPE_PATH = { plugin: "/plugins", resourcepack: "/resource-packs", datapack: "/datapacks" } as const;
export const projectUrl = (p: Pick<Project, "type" | "slug">) => `/${p.type}/${p.slug}`;
export const media = (key: string) => `/${key}`;

export const Icon: FC<{ name: string; size?: number }> = ({ name, size = 20 }) => <>{raw(iconSvg(hasIcon(name) ? name : "file", size))}</>;
export const Ball: FC<{ size?: number; class?: string }> = ({ size = 28, class: cls }) => <>{raw(ballSvg(size, cls))}</>;

const tone = (s: string) => [...s].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % 4;
const PIC = { s: 40, m: 72, l: 120, xl: 176 } as const;
export const ProjectIcon: FC<{ p: Pick<Project, "icon_key" | "title" | "type">; size?: keyof typeof PIC; eager?: boolean }> = ({ p, size = "m", eager }) =>
  p.icon_key ? <img class={`pic pic-${size}`} src={media(p.icon_key)} alt="" width={PIC[size]} height={PIC[size]} loading={eager ? undefined : "lazy"} />
    : <span class={`pic pic-${size} pic-blank tone-${tone(p.title)}`} aria-hidden="true"><Icon name={p.type} size={Math.round(PIC[size] / 20) * 10} /></span>;

/** The project's own icon again, blown up until its pixels show. It colors a card or a page with something that belongs to that project. */
export const Art: FC<{ p: Pick<Project, "icon_key" | "title" | "type">; eager?: boolean }> = ({ p, eager }) => (
  <span class={`art tone-${tone(p.title)}`} aria-hidden="true">{p.icon_key ? <img src={media(p.icon_key)} alt="" width={256} height={256} loading={eager ? undefined : "lazy"} /> : <Icon name={p.type} size={200} />}</span>
);

export const Avatar: FC<{ u: Pick<User, "avatar_key" | "username">; size?: "s" | "m" | "l" }> = ({ u, size = "s" }) =>
  u.avatar_key ? <img class={`pic round pic-${size}`} src={media(u.avatar_key)} alt="" width={PIC[size]} height={PIC[size]} />
    : <span class={`pic round pic-${size} pic-blank tone-${tone(u.username)}`} aria-hidden="true"><b>{u.username[0]?.toUpperCase()}</b></span>;

export const AiTag: FC<{ p: Pick<Project, "ai" | "ai_stated"> }> = ({ p }) =>
  !p.ai_stated ? null : p.ai === "none" ? null : <span class={`tag tag-ai-${p.ai}`}>{AI_LABEL[p.ai]}</span>;

const STATUS: Record<Status, string> = { draft: "Draft", review: "In review", published: "Public", rejected: "Needs changes" };
export const StatusTag: FC<{ status: Status }> = ({ status }) => <span class={`tag tag-${status}`}>{STATUS[status]}</span>;

export interface Tags { category: string[]; loader: string[]; game: string[] }

export const Stats: FC<{ p: Project }> = ({ p }) => (
  <dl class="stats">
    <div><dt><Icon name="down" size={20} /><span class="sr">Downloads</span></dt><dd>{formatCount(p.downloads)}</dd></div>
    <div><dt><Icon name="heart" size={20} /><span class="sr">Followers</span></dt><dd>{formatCount(p.follows)}</dd></div>
    <div><dt><Icon name="clock" size={20} /><span class="sr">Updated</span></dt><dd>{timeAgo(p.updated_at)}</dd></div>
  </dl>
);

export const Works: FC<{ tags?: Tags; known: string[]; max?: number }> = ({ tags, known, max = 2 }) => {
  const games = compactVersions(tags?.game ?? [], known), loaders = tags?.loader ?? [];
  if (!games.length && !loaders.length) return null;
  return <p class="works">{[loaders.map((l) => LOADER_LABEL[l] ?? l).join(", "), games.slice(0, max).join(", ") + (games.length > max ? ` and ${games.length - max} more` : "")].filter(Boolean).join(" on ")}</p>;
};

export const ProjectRow: FC<{ p: Project; tags?: Tags; known: string[]; showType?: boolean; h?: "h2" | "h3"; action?: Child }> = ({ p, tags, known, showType, h: H = "h3", action }) => (
  <li class="row">
    <Art p={p} />
    <ProjectIcon p={p} />
    <div class="row-main">
      <H><a class="cover" href={projectUrl(p)}>{p.title}</a></H>
      <p class="by">by <a href={`/user/${p.owner}`}>{p.owner}</a></p>
      <p class="sum">{p.summary}</p>
      <div class="tags">
        <AiTag p={p} />
        {showType && <span class="tag"><Icon name={p.type} size={10} />{TYPE_LABEL[p.type].one}</span>}
        {(tags?.category ?? []).map((c) => <span class="tag"><Icon name={c} size={10} />{CATEGORIES[p.type][c] ?? c}</span>)}
      </div>
      <Works tags={tags} known={known} />
    </div>
    <div class="row-end"><Stats p={p} />{action}</div>
  </li>
);

export const Copy: FC<{ text: string; label?: string }> = ({ text, label = "Copy" }) => (
  <span class="copy"><code>{text}</code><button type="button" class="btn small" data-copy={text}><Icon name="copy" size={20} /><span aria-live="polite">{label}</span></button></span>
);

export const Field: FC<PropsWithChildren<{ label: string; hint?: Child; for?: string }>> = ({ label, hint, children, for: id }) => (
  <div class="field"><label for={id}>{label}</label>{hint && <p class="hint">{hint}</p>}{children}</div>
);

export const Notice: FC<PropsWithChildren<{ kind?: "info" | "bad" | "good" }>> = ({ kind = "info", children }) => (
  <div class={`notice notice-${kind}`} role={kind === "bad" ? "alert" : "status"}>{children}</div>
);

/** Rex himself. The picture sits still; public/rex.js wakes him up. */
export const Rex: FC<{ mood: "hero" | "lost" }> = ({ mood }) => (
  <button type="button" class="rex" data-rex={mood} aria-label="Rex, a big brown and white dog. Pet him"><img src="/img/rex.png" alt="" width={144} height={152} fetchpriority={mood === "hero" ? "high" : undefined} /></button>
);

/** Rex turns up when something can't be found. */
export const Lost: FC<PropsWithChildren<{ title: string; h?: "h1" | "h2" }>> = ({ title, h: H = "h2", children }) => (
  <div class="lost"><Rex mood="lost" /><div><H>{title}</H>{children}</div></div>
);

export const Dialog: FC<PropsWithChildren<{ id: string; title: string }>> = ({ id, title, children }) => (
  <dialog id={id} aria-labelledby={`${id}-t`}>
    <div class="dialog-head"><h2 id={`${id}-t`}>{title}</h2><form method="dialog"><button class="btn square ghost" type="submit" aria-label="Close"><Icon name="close" /></button></form></div>
    {children}
  </dialog>
);

export interface LayoutProps {
  title: string; user: User | null; theme: string; description?: string; path?: string; image?: string; base: string; noindex?: boolean; notice?: string; error?: string; current?: string; unseen?: number; home?: boolean; q?: string;
}

const NAV = [["plugin", "/plugins", "Plugins"], ["resourcepack", "/resource-packs", "Resource packs"], ["datapack", "/datapacks", "Datapacks"], ["connect", "/connect", "Connect AI"]] as const;

export const SearchBox: FC<{ id: string; value?: string; placeholder: string; name?: string }> = ({ id, value, placeholder }) => (
  <div class="suggest-wrap" data-suggest>
    <input id={id} name="q" type="search" value={value ?? ""} placeholder={placeholder} autocomplete="off" role="combobox" aria-expanded="false" aria-autocomplete="list" aria-controls={`${id}-list`} />
    <div class="suggest" id={`${id}-list`} role="listbox" aria-label="Matching projects" hidden></div>
  </div>
);

export const Layout: FC<PropsWithChildren<LayoutProps>> = ({ title, user, theme, description, path, image, base, noindex, notice, error, current, unseen, home, children }) => (
  <>
    {raw("<!doctype html>")}
    <html lang="en" data-theme={theme === "auto" ? undefined : theme}>
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{title === "Fetch" ? "Fetch: free Minecraft plugins, resource packs and datapacks" : `${title} on Fetch`}</title>
        <meta name="description" content={description ?? "Free Minecraft plugins, resource packs and datapacks. Search by version and server, and see where AI was used."} />
        {noindex && <meta name="robots" content="noindex" />}
        {path !== undefined && <link rel="canonical" href={base + path} />}
        <meta property="og:title" content={title} />
        <meta property="og:site_name" content="Fetch" />
        {description && <meta property="og:description" content={description} />}
        <meta property="og:image" content={base + (image ?? "/img/og.jpg")} />
        <meta name="twitter:card" content={image ? "summary" : "summary_large_image"} />
        <meta name="theme-color" content="#0e1430" />
        <meta name="color-scheme" content="light dark" />
        <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
        <link rel="preload" href="/fonts/gabarito-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin="" />
        <link rel="stylesheet" href="/style.css" />
        <script src="/app.js" defer></script>
      </head>
      <body class={home ? "is-home" : undefined}>
        <a class="skip" href="#main">Skip to content</a>
        <div class="loadbar" aria-hidden="true"></div>
        <header class="top">
          <div class="wrap top-in">
            <a class="logo" href="/"><Ball size={28} />Fetch</a>
            <nav class="top-nav" aria-label="Main">{NAV.map(([k, href, label]) => <a href={href} aria-current={current === k ? "page" : undefined}>{label}</a>)}</nav>
            {!home && <form class="top-search" action="/search" role="search"><label class="sr" for="tq">Search every project</label><Icon name="search" /><SearchBox id="tq" placeholder="Search" /></form>}
            <div class="top-end">
              {!home && <a class="btn ghost square find" href="/search" aria-label="Search"><Icon name="search" /></a>}
              <button type="button" class="btn ghost square wide-only" data-theme-toggle aria-label="Switch between light and dark"><Icon name="moon" /></button>
              {user ? (
                <>
                  <a class="btn ghost square bell" href="/notifications" aria-label={unseen ? `Notifications, ${unseen} new` : "Notifications"}><Icon name="bell" />{!!unseen && <b>{unseen > 9 ? "9+" : unseen}</b>}</a>
                  <details class="menu">
                    <summary aria-label="Your account"><Avatar u={user} /></summary>
                    <div class="menu-list">
                      <p>{user.username}</p>
                      <a href="/new"><Icon name="plus" />New project</a>
                      <a href="/manage"><Icon name="chart" />Your projects</a>
                      <a href="/lists"><Icon name="save" />Your lists</a>
                      <a href="/following"><Icon name="heart" />Following</a>
                      <a href={`/user/${user.username}`}><Icon name="user" />Your profile</a>
                      <a href="/settings"><Icon name="gear" />Settings</a>
                      {user.role !== "user" && <a href="/moderation"><Icon name="shield" />Moderation</a>}
                      <form method="post" action="/logout"><button type="submit"><Icon name="right" />Log out</button></form>
                    </div>
                  </details>
                </>
              ) : (
                <><a class="btn ghost small wide-only" href="/login">Log in</a><a class="btn small ball-btn wide-only" href="/signup">Sign up</a></>
              )}
              <button type="button" class="btn ghost square burger" data-dialog="nav" aria-label="Open the menu"><Icon name="menu" /></button>
            </div>
          </div>
        </header>
        <Dialog id="nav" title="Menu">
          <nav class="sheet" aria-label="Menu">
            {NAV.map(([k, href, label]) => <a href={href} aria-current={current === k ? "page" : undefined}><Icon name={k === "connect" ? "link" : k} size={20} />{label}</a>)}
            {user ? <a href="/new"><Icon name="plus" />New project</a> : <><a href="/login"><Icon name="user" />Log in</a><a href="/signup"><Icon name="plus" />Sign up</a></>}
            <button type="button" data-theme-toggle><Icon name="moon" />Light or dark</button>
          </nav>
        </Dialog>
        <main id="main">
          {(notice || error) && <div class="wrap flash">{error ? <Notice kind="bad">{error}</Notice> : <Notice kind="good">{notice}</Notice>}</div>}
          {children}
        </main>
        <footer class="bottom">
          <div class="wrap bottom-in">
            <a class="logo" href="/"><Ball size={42} />Fetch</a>
            <nav aria-label="Footer">
              <p>Find <a href="/plugins">plugins</a>, <a href="/resource-packs">resource packs</a> and <a href="/datapacks">datapacks</a>.</p>
              <p>Bring your own: <a href="/new">start a project</a>, <a href="/import">import from GitHub</a>, <a href="/connect">connect your AI</a> or <a href="/api">use the API</a>.</p>
              <p>Read <a href="/rules">the rules</a>, <a href="/privacy">what we keep about you</a> and <a href="https://github.com/rexsystems/fetch">the source code</a>.</p>
            </nav>
            <p class="legal">Made by <a href="https://rexsystems.me">RexSystems</a>. Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.</p>
          </div>
        </footer>
      </body>
    </html>
  </>
);
