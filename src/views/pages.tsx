import type { FC } from "hono/jsx";
import { raw } from "hono/html";
import type { User } from "../env";
import { AI_LABEL, CATEGORIES, LICENSES, LOADERS, LOADER_LABEL, TYPE_LABEL, type ProjectType } from "../lib/catalog";
import { SORTS, type Links, type Project, type SearchParams, type Version } from "../lib/projects";
import { renderMarkdown } from "../lib/markdown";
import { compactVersions, formatCount, formatSize, parseJson, timeAgo } from "../lib/util";
import { AiTag, Avatar, Ball, Copy, Field, Icon, ProjectIcon, ProjectRow, StatusTag, TYPE_PATH, media, projectUrl, type Tags } from "./ui";

type TagMap = Map<string, Tags>;

export const Home: FC<{ popular: Project[]; fresh: Project[]; tags: TagMap; known: string[]; base: string; user: User | null }> = ({ popular, fresh, tags, known, base, user }) => (
  <>
    <section class="hero">
      <div class="wrap hero-in">
        <svg class="bounce" viewBox="0 0 1100 420" preserveAspectRatio="none" aria-hidden="true">
          <path id="throw" d="M1100 30 C1020 0 940 150 900 418 C860 190 780 170 740 418 C715 300 670 290 645 418" />
        </svg>
        <h1>What should we fetch?</h1>
        <p>Free plugins, resource packs and datapacks for Minecraft. Made with AI or without, you can always tell which.</p>
        <form action="/search" class="throw-form" data-throw>
          <label class="sr" for="q">Search every project</label>
          <Ball size={30} class="throw-ball" />
          <input id="q" name="q" type="search" placeholder="chairs, teleport, medieval textures" autocomplete="off" />
          <button type="submit">Search</button>
        </form>
      </div>
    </section>
    <div class="wrap home">
      <div>
        {popular.length === 0 ? (
          <section class="empty">
            <h2>Nothing to fetch yet</h2>
            <p>The first plugin, pack or datapack on here could be yours.</p>
            <a class="btn primary" href={user ? "/new" : "/signup"}>{user ? "Create a project" : "Sign up and publish"}</a>
          </section>
        ) : (
          <>
            <section><h2>Popular</h2><ul class="rows">{popular.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</ul></section>
            <section><h2>Recently updated</h2><ul class="rows">{fresh.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</ul></section>
          </>
        )}
      </div>
      <aside class="aside-ai">
        <h2>Let your AI do the page</h2>
        <p>Connect Claude, or any assistant that speaks MCP. It writes the description, fills in the versions and uploads the file.</p>
        <p>It can only make drafts. You read them, and you press publish.</p>
        <Copy text={`${base}/mcp`} />
        <a href="/connect">How to connect it</a>
      </aside>
    </div>
  </>
);

const Checks: FC<{ name: string; options: [string, string][]; on: string[]; type?: "checkbox" | "radio" }> = ({ name, options, on, type = "checkbox" }) => (
  <>{options.map(([v, label]) => <label class="check"><input type={type} name={name} value={v} checked={on.includes(v)} /><span>{label}</span></label>)}</>
);

const qs = (s: SearchParams, page: number) => {
  const u = new URLSearchParams();
  if (s.q) u.set("q", s.q);
  for (const c of s.categories ?? []) u.append("c", c);
  for (const l of s.loaders ?? []) u.append("l", l);
  for (const g of s.games ?? []) u.append("v", g);
  if (s.ai) u.set("ai", s.ai);
  if (s.sort && s.sort !== "relevance") u.set("sort", s.sort);
  if (page > 1) u.set("page", String(page));
  const str = u.toString();
  return str ? `?${str}` : "?";
};

export const Discover: FC<{ type: ProjectType | null; s: SearchParams; hits: Project[]; total: number; page: number; pages: number; tags: TagMap; known: string[] }> = ({ type, s, hits, total, page, pages, tags, known }) => {
  const picked = s.games ?? [];
  const recent = known.slice(0, 12), older = known.slice(12);
  const filtered = !!(s.q || s.categories?.length || s.loaders?.length || picked.length || s.ai);
  const noun = type ? TYPE_LABEL[type].many.toLowerCase() : "projects";
  return (
    <form class="wrap discover" action={type ? TYPE_PATH[type] : "/search"} data-filters>
      <h1 class="sr">{type ? TYPE_LABEL[type].many : "All projects"}</h1>
      <details class="filters" open>
        <summary class="btn"><Icon name="filter" /> Filters</summary>
        <div class="filters-in">
          <fieldset><legend>AI</legend><Checks name="ai" type="radio" on={[s.ai ?? ""]} options={[["", "Show everything"], ["not-generated", "Hide made with AI"], ["none", "Only no AI"], ["generated", "Only made with AI"]]} /></fieldset>
          <fieldset class="tall"><legend>Minecraft version</legend>
            <Checks name="v" on={picked} options={recent.map((v) => [v, v])} />
            <details open={older.some((v) => picked.includes(v))}><summary>Older versions</summary><Checks name="v" on={picked} options={older.map((v) => [v, v])} /></details>
          </fieldset>
          {type === "plugin" && <fieldset><legend>Runs on</legend><Checks name="l" on={s.loaders ?? []} options={LOADERS.map((l) => [l, LOADER_LABEL[l]!])} /></fieldset>}
          {type && <fieldset><legend>Category</legend><Checks name="c" on={s.categories ?? []} options={Object.entries(CATEGORIES[type])} /></fieldset>}
          {filtered && <a href={type ? TYPE_PATH[type] : "/search"}>Clear filters</a>}
        </div>
      </details>
      <section>
        <div class="searchbar">
          <label class="sr" for="q">Search</label>
          <Ball size={22} />
          <input id="q" name="q" type="search" value={s.q ?? ""} placeholder={`Search ${noun}`} autocomplete="off" />
          <button class="btn primary" type="submit">Search</button>
        </div>
        <div class="listhead">
          <p>{total === 1 ? "1 project" : `${total.toLocaleString("en")} ${type ? noun : "projects"}`}</p>
          <label>Sort by <select name="sort">{Object.entries(SORTS).map(([v, l]) => <option value={v} selected={(s.sort ?? "relevance") === v}>{l}</option>)}</select></label>
        </div>
        {hits.length ? <ul class="rows">{hits.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType={!type} />)}</ul> : (
          <div class="empty">
            <h2>{filtered ? "Came back with nothing" : `No ${noun} yet`}</h2>
            <p>{filtered ? "Try fewer filters or a shorter search." : "Publish the first one."}</p>
            {filtered ? <a class="btn" href={type ? TYPE_PATH[type] : "/search"}>Clear filters</a> : <a class="btn primary" href="/new">Create a project</a>}
          </div>
        )}
        {pages > 1 && (
          <nav class="pager" aria-label="Pages">
            {page > 1 && <a class="btn" href={qs(s, page - 1)} rel="prev">Previous</a>}
            <span>Page {page} of {pages}</span>
            {page < pages && <a class="btn" href={qs(s, page + 1)} rel="next">Next</a>}
          </nav>
        )}
      </section>
    </form>
  );
};

export const dlUrl = (v: Version) => `/dl/${v.id}/${encodeURIComponent(v.file_name ?? "file")}`;

const VersionTable: FC<{ p: Project; versions: Version[]; known: string[] }> = ({ p, versions, known }) => (
  <ul class="versions">
    {versions.map((v) => (
      <li>
        <span class={`channel channel-${v.channel}`} title={v.channel}>{v.channel[0]!.toUpperCase()}</span>
        <div><a class="strong" href={`${projectUrl(p)}/version/${v.id}`}>{v.number}</a>{v.status !== "published" && <> <StatusTag status={v.status} /></>}
          <p>{[compactVersions(parseJson(v.game_versions, []), known).join(", "), parseJson<string[]>(v.loaders, []).map((l) => LOADER_LABEL[l] ?? l).join(", ")].filter(Boolean).join(" on ")}</p></div>
        <p class="muted">{timeAgo(v.published_at ?? v.created_at)}<br />{formatCount(v.downloads)} downloads</p>
        {v.file_id && <a class="btn" href={dlUrl(v)} aria-label={`Download ${v.number}`}><Icon name="down" /></a>}
      </li>
    ))}
  </ul>
);

export const ProjectPage: FC<{ p: Project; versions: Version[]; gallery: { id: string; r2_key: string; title: string }[]; tags: Tags; known: string[]; user: User | null; following: boolean; tab: "about" | "versions" | "gallery" | "version"; version?: Version }> =
  ({ p, versions, gallery, tags, known, user, following, tab, version }) => {
    const latest = versions.find((v) => v.status === "published" && v.channel === "release" && v.file_id) ?? versions.find((v) => v.file_id && v.status === "published");
    const links = parseJson<Links>(p.links, {});
    const url = projectUrl(p);
    const owner = user?.id === p.owner_id;
    return (
      <div class="wrap project">
        <header class="project-head">
          <ProjectIcon p={p} size="l" />
          <div>
            <h1>{p.title}</h1>
            <p>{p.summary}</p>
            <div class="tags">{p.status !== "published" && <StatusTag status={p.status} />}<AiTag ai={p.ai} />{tags.category.map((c) => <a class="tag" href={`${TYPE_PATH[p.type]}?c=${c}`}>{CATEGORIES[p.type][c] ?? c}</a>)}</div>
          </div>
          <div class="project-actions">
            {latest ? <a class="btn primary big" href={dlUrl(latest)}><Icon name="down" /> Download {latest.number}</a> : <span class="muted">No download yet</span>}
            <div>
              {p.status === "published" && (user ? <form method="post" action={`${url}/follow`}><input type="hidden" name="on" value={following ? "0" : "1"} /><button class="btn" type="submit"><Icon name="heart" /> {following ? "Following" : "Follow"}</button></form> : <a class="btn" href={`/login?next=${encodeURIComponent(url)}`}><Icon name="heart" /> Follow</a>)}
              {owner && <a class="btn" href={`/manage/${p.id}`}>Edit</a>}
            </div>
          </div>
        </header>
        <nav class="tabs" aria-label="Project">
          <a href={url} aria-current={tab === "about" ? "page" : undefined}>About</a>
          <a href={`${url}/versions`} aria-current={tab === "versions" || tab === "version" ? "page" : undefined}>Versions</a>
          {gallery.length > 0 && <a href={`${url}/gallery`} aria-current={tab === "gallery" ? "page" : undefined}>Gallery</a>}
        </nav>
        <div class="project-body">
          <div>
            {tab === "about" && (p.body.trim() ? <article class="prose">{raw(renderMarkdown(p.body))}</article> : <p class="muted">There's no description yet.</p>)}
            {tab === "versions" && (versions.length ? <VersionTable p={p} versions={versions} known={known} /> : <p class="muted">There are no versions yet.</p>)}
            {tab === "gallery" && <div class="gallery">{gallery.map((g) => <figure><a href={media(g.r2_key)}><img src={media(g.r2_key)} alt={g.title || `Screenshot of ${p.title}`} loading="lazy" /></a>{g.title && <figcaption>{g.title}</figcaption>}</figure>)}</div>}
            {tab === "version" && version && (
              <article>
                <h2>{p.title} {version.number}</h2>
                <p class="muted">{version.channel === "release" ? "Release" : version.channel === "beta" ? "Beta" : "Alpha"}, {timeAgo(version.published_at ?? version.created_at)}, {formatCount(version.downloads)} downloads</p>
                <h3>What changed</h3>
                {version.changelog.trim() ? <div class="prose">{raw(renderMarkdown(version.changelog))}</div> : <p class="muted">The author didn't write a changelog.</p>}
                {version.file_id && <><h3>File</h3><div class="filebox"><Icon name="file" size={24} /><div><strong>{version.file_name}</strong><p class="hash">{formatSize(version.file_size ?? 0)}. SHA-512: <code>{version.sha512}</code></p></div><a class="btn primary" href={dlUrl(version)}>Download</a></div></>}
              </article>
            )}
          </div>
          <aside class="facts">
            <section><h2>Works with</h2>
              {tags.loader.length > 0 && <p class="tags">{tags.loader.map((l) => <span class="tag tag-line">{LOADER_LABEL[l] ?? l}</span>)}</p>}
              <p class="tags">{tags.game.length ? compactVersions(tags.game, known).map((g) => <span class="tag tag-line">{g}</span>) : <span class="muted">No public version yet</span>}</p>
            </section>
            {(links.source || links.issues || links.wiki || links.discord) && <section><h2>Links</h2><ul>
              {links.source && <li><a rel="ugc nofollow noopener" href={links.source}>Source code</a></li>}
              {links.issues && <li><a rel="ugc nofollow noopener" href={links.issues}>Report a bug</a></li>}
              {links.wiki && <li><a rel="ugc nofollow noopener" href={links.wiki}>Wiki</a></li>}
              {links.discord && <li><a rel="ugc nofollow noopener" href={links.discord}>Discord</a></li>}
            </ul></section>}
            <section><h2>AI</h2><p>{p.ai === "none" ? "The author says no AI was used." : `${AI_LABEL[p.ai]}. ${p.ai_note}`}</p></section>
            <section><h2>Details</h2>
              <dl>
                <div><dt>Author</dt><dd><a href={`/user/${p.owner}`}>{p.owner}</a></dd></div>
                <div><dt>License</dt><dd>{LICENSES[p.license] ?? p.license}</dd></div>
                <div><dt>Downloads</dt><dd>{p.downloads.toLocaleString("en")}</dd></div>
                <div><dt>Followers</dt><dd>{p.follows.toLocaleString("en")}</dd></div>
                {p.published_at && <div><dt>Published</dt><dd>{timeAgo(p.published_at)}</dd></div>}
                <div><dt>Updated</dt><dd>{timeAgo(p.updated_at)}</dd></div>
              </dl>
            </section>
            {user && !owner && p.status === "published" && (
              <details class="report"><summary>Report this project</summary>
                <form method="post" action={`${url}/report`}>
                  <Field label="What's wrong?" for="reason"><select id="reason" name="reason"><option value="malware">It's harmful to servers or players</option><option value="stolen">It's someone else's work</option><option value="ai">AI use isn't labelled</option><option value="other">Something else</option></select></Field>
                  <Field label="Details" for="rbody"><textarea id="rbody" name="body" rows={4} required minlength={10} maxlength={1000}></textarea></Field>
                  <button class="btn" type="submit">Send report</button>
                </form>
              </details>
            )}
          </aside>
        </div>
      </div>
    );
  };

export const UserPage: FC<{ who: User; projects: Project[]; tags: TagMap; known: string[]; self: boolean }> = ({ who, projects, tags, known, self }) => (
  <div class="wrap narrow">
    <header class="profile"><Avatar u={who} size="l" /><div><h1>{who.username}</h1><p>{who.bio || <span class="muted">{self ? "You haven't written a bio yet." : "Makes things for Minecraft."}</span>}</p>
      <p class="muted">Joined {timeAgo(who.created_at)}. {formatCount(projects.reduce((a, p) => a + p.downloads, 0))} downloads in total.</p></div>{self && <a class="btn" href="/settings">Edit profile</a>}</header>
    {projects.length ? <ul class="rows">{projects.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</ul> : <p class="muted">No public projects yet.</p>}
  </div>
);

export const List: FC<{ title: string; projects: Project[]; tags: TagMap; known: string[]; empty: string }> = ({ title, projects, tags, known, empty }) => (
  <div class="wrap narrow"><h1>{title}</h1>{projects.length ? <ul class="rows">{projects.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</ul> : <p class="muted">{empty}</p>}</div>
);

export const Connect: FC<{ base: string; user: User | null }> = ({ base, user }) => (
  <div class="wrap narrow doc">
    <h1>Connect your AI</h1>
    <p class="lead">Fetch has a built-in MCP server. Your assistant can search projects, write your page, make versions and send the files. Everything it makes is a private draft until you publish it.</p>
    <Copy text={`${base}/mcp`} />
    <h2>Claude on the web, desktop or phone</h2>
    <ol><li>Open Settings, then Connectors, and add a custom connector.</li><li>Paste the address above.</li><li>Log in to Fetch when it asks, and allow the connection.</li></ol>
    <h2>Claude Code</h2>
    <Copy text={`claude mcp add --transport http fetch ${base}/mcp`} />
    <p>Then run <code>/mcp</code> inside Claude Code to log in.</p>
    <h2>Anything else that speaks MCP</h2>
    <p>Use the same address with "Streamable HTTP". If your app can't open a login page, {user ? <a href="/settings#tokens">make a token in Settings</a> : "sign up and make a token in Settings"} and send it as <code>Authorization: Bearer</code>.</p>
    <h2>Things to ask it</h2>
    <ul class="asks">
      <li>"Put my latest GitHub release on Fetch and write the changelog from the commits."</li>
      <li>"Make a resource pack that renames diamonds to moon rocks in English and Romanian, and save it as a draft."</li>
      <li>"Find me a homes plugin for Paper 1.21 with no AI in it."</li>
    </ul>
    <h2>What it can't do</h2>
    <p>It can't publish, delete, or replace the file of a public version. If it wants to change a project that's already public, you get its version as a suggestion to accept or discard.</p>
  </div>
);

export const Rules: FC = () => (
  <div class="wrap narrow doc">
    <h1>Rules</h1>
    <h2>Share what's yours</h2><p>Upload things you made, or that you clearly have the right to share. Leaked or cracked paid plugins get removed, and so does the account.</p>
    <h2>AI is welcome, and labelled</h2><p>You can publish work made with AI, even all of it. Say so with the right label: "AI-assisted" when AI helped you, "Made with AI" when it did most of the work. Hiding it gets the project taken down until it's fixed.</p>
    <h2>It has to work</h2><p>Test it before you publish. You're responsible for what your AI wrote, the same as if you had typed it.</p>
    <h2>No harm</h2><p>No backdoors, stealers, hidden admin access, secret downloads or data collection you don't mention. If a plugin phones home, the page has to say what it sends and how to turn it off.</p>
    <h2>Everything is free</h2><p>Files on Fetch are complete and free. You can link to a donation page. You can't sell the download, or ship a demo that asks for money.</p>
    <h2>Keep it decent</h2><p>No hate, sexual content, harassment or anything illegal, in files or on pages.</p>
    <h2>How files are checked</h2><p>Every file goes through an automatic check for known malware and risky code. Your first project is also read by a moderator, and so is any later file the check isn't sure about. This catches a lot, but no check catches everything. Only run plugins from people you trust, and keep backups.</p>
  </div>
);

export const Privacy: FC = () => (
  <div class="wrap narrow doc">
    <h1>Privacy</h1>
    <h2>What we keep</h2><p>Your username, a scrambled version of your password, what you publish, what you follow and any reports you send. We don't ask for your email or real name.</p>
    <h2>Counting downloads</h2><p>To count each person once a day, we store a scrambled code made from the IP address. The codes change daily and are deleted within two days.</p>
    <h2>Cookies</h2><p>One cookie keeps you logged in and one remembers light or dark mode. There are no ads and no trackers.</p>
    <h2>Where it runs</h2><p>Fetch runs on Cloudflare, which handles every request and keeps short-lived technical logs. Images in project descriptions can load from other sites, and those sites then see your IP address.</p>
    <h2>Deleting things</h2><p>You can delete a project from its edit page and your account from Settings. Files go with it.</p>
  </div>
);

export const ApiDocs: FC<{ base: string }> = ({ base }) => (
  <div class="wrap narrow doc">
    <h1>API</h1>
    <p class="lead">Reading public projects needs no key. Everything answers in JSON and works from the browser.</p>
    {([
      ["Search", "/api/v1/search?q=homes&type=plugin&loader=paper&version=1.21.4", "Also: category, ai (none, not-generated, generated), sort (relevance, downloads, follows, newest, updated), page, limit up to 100."],
      ["One project", "/api/v1/project/{slug}", "Takes a slug or an id."],
      ["Its versions", "/api/v1/project/{slug}/versions", "Newest first, with download links and hashes."],
      ["Find a file by its hash", "/api/v1/file/{sha512}", "Handy for checking whether an installed file has an update."],
    ] as const).map(([t, u, d]) => <><h2>{t}</h2><Copy text={base + u} /><p>{d}</p></>)}
    <h2>Making drafts from code</h2><p>Use the <a href="/connect">MCP server</a> with a token from Settings.</p>
  </div>
);

export const ErrorPage: FC<{ status: number; message: string }> = ({ status, message }) => (
  <div class="wrap narrow empty lost"><Ball size={64} /><h1>{status === 404 ? "Rex couldn't find that" : status >= 500 ? "Something broke" : "That didn't work"}</h1><p>{message}</p><a class="btn primary" href="/">Go to the front page</a></div>
);
