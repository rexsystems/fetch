import type { FC, PropsWithChildren } from "hono/jsx";
import { raw } from "hono/html";
import type { User } from "../env";
import { AI_LABEL, CATEGORIES, LICENSES, LOADERS, LOADER_LABEL, TYPE_LABEL, type ProjectType } from "../lib/catalog";
import { SORTS, type Links, type Project, type SearchParams, type Version } from "../lib/projects";
import type { Dependency } from "../lib/scan";
import type { Collection } from "../lib/social";
import { renderMarkdown } from "../lib/markdown";
import { compactVersions, formatCount, formatSize, parseJson, timeAgo } from "../lib/util";
import { AiTag, Art, Avatar, Ball, Copy, Dialog, Field, Icon, Lost, ProjectIcon, ProjectRow, Rex, SearchBox, Stats, StatusTag, TYPE_PATH, Works, media, projectUrl, type Tags } from "./ui";

type TagMap = Map<string, Tags>;
export const dlUrl = (v: Version) => `/dl/${v.id}/${encodeURIComponent(v.file_name ?? "file")}`;
const Rows: FC<PropsWithChildren<{ cards?: boolean }>> = ({ cards = true, children }) => <ul class={cards ? "rows cards" : "rows"} data-rows>{children}</ul>;

// ---------------------------------------------------------------- front page

export const Home: FC<{ lead: Project | null; leadVersion: Version | null; fresh: Project[]; popular: Project[]; tags: TagMap; known: string[]; base: string; user: User | null; categories: { type: string; value: string; n: number }[] }> =
  ({ lead, leadVersion, fresh, popular, tags, known, base, user, categories }) => (
    <>
      <section class="hero">
        <div class="wrap hero-copy">
            <h1>What should we fetch?</h1>
            <p>Free plugins, resource packs and datapacks for Minecraft. Rex brings the file. You can see if AI helped make it.</p>
            <form action="/search" class="throw-form" role="search" data-throw>
              <label class="sr" for="q">Search every project</label>
              <button type="button" class="throw-ball" aria-label="Throw the ball to Rex"><Ball size={42} /></button>
              <SearchBox id="q" placeholder="homes, crates, death graves" />
              <button type="submit">Search</button>
            </form>
            {categories.length > 0 && <p class="hero-links">Or go straight to {categories.slice(0, 4).map((c, i, a) => <>{i > 0 && (i === a.length - 1 ? " or " : ", ")}<a href={`${TYPE_PATH[c.type as ProjectType]}?c=${c.value}`}>{(CATEGORIES[c.type as ProjectType][c.value] ?? c.value).toLowerCase()}</a></>)}.</p>}
        </div>
        <div class="hero-stage"><div class="wrap"><Rex mood="hero" /></div></div>
      </section>

      {!lead ? (
        <section class="wrap band"><Lost title="Nothing to fetch yet"><p>The first plugin, pack or datapack on here could be yours.</p><a class="btn primary" href={user ? "/new" : "/signup"}>{user ? "Create a project" : "Sign up and publish"}</a></Lost></section>
      ) : (
        <>
          <section class="wrap lead">
            <div class="lead-main">
              <ProjectIcon p={lead} size="xl" eager />
              <div>
                <h2><a href={projectUrl(lead)}>{lead.title}</a></h2>
                <p class="lead-sum">{lead.summary}</p>
                <Works tags={tags.get(lead.id)} known={known} max={3} />
                <div class="buttons">{leadVersion?.file_id && <a class="btn primary big" href={dlUrl(leadVersion)}><Icon name="down" />Download {leadVersion.number.length > 14 ? "it" : leadVersion.number}</a>}<a class="btn big" href={projectUrl(lead)}>Read about it</a></div>
                <Stats p={lead} />
              </div>
            </div>
            <div class="lead-side">
              <h2>Just updated</h2>
              <ol>{fresh.map((p) => <li><ProjectIcon p={p} size="s" /><a href={projectUrl(p)}>{p.title}</a><span>{timeAgo(p.updated_at)}</span></li>)}</ol>
              <a href="/search?sort=updated">See every update</a>
            </div>
          </section>

          <section class="wall">
            <div class="wrap">
              <h2>What does your server need?</h2>
              <ul>{categories.map((c) => <li><a href={`${TYPE_PATH[c.type as ProjectType]}?c=${c.value}`}><Icon name={c.value} size={40} /><span>{CATEGORIES[c.type as ProjectType][c.value] ?? c.value}</span><b>{c.n}<span class="sr"> {c.n === 1 ? "project" : "projects"}</span></b></a></li>)}</ul>
            </div>
          </section>

          <section class="wrap band">
            <div class="head-row"><h2>{popular[0]?.downloads ? "Most downloaded" : "More on the shelf"}</h2><a href="/search?sort=downloads">All projects</a></div>
            <Rows>{popular.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</Rows>
          </section>
        </>
      )}

      <section class="ai-band">
        <div class="wrap ai-in">
          <div>
            <h2>Your AI does the paperwork. You press publish.</h2>
            <p>Fetch speaks MCP, so Claude and other assistants can set up a project for you: the page, the version, the file. Everything lands as a private draft.</p>
            <Copy text={`${base}/mcp`} />
            <p><a href="/connect">How to connect it</a></p>
          </div>
          <figure>
            <blockquote>Put my newest GitHub release on Fetch.</blockquote>
            <ol>
              <li><code>create_project</code><span>writes the page from your README</span></li>
              <li><code>create_version</code><span>fills in the versions it runs on</span></li>
              <li><code>attach_from_github</code><span>copies the file and checks it</span></li>
              <li><code>check_draft</code><span>lists what's missing</span></li>
              <li class="you"><strong>You</strong><span>read it, then publish or throw it away</span></li>
            </ol>
            <figcaption>What one request turns into, tool by tool.</figcaption>
          </figure>
        </div>
      </section>

      <section class="wrap band checks">
        <h2>Every file gets sniffed first</h2>
        <dl>
          <div><dt><Icon name="close" size={30} />Known malware</dt><dd>Blocked. It can't be published at all.</dd></div>
          <div><dt><Icon name="shield" size={30} />Risky code</dt><dd>Starting programs, loading outside code, fixed webhooks. A moderator reads it before anyone can download it.</dd></div>
          <div><dt><Icon name="user" size={30} />A new author</dt><dd>The first project is always read by a person.</dd></div>
          <div><dt><Icon name="check" size={30} />Clean file, known author</dt><dd>Goes public right away.</dd></div>
        </dl>
        <p>It catches a lot, not everything. <a href="/rules#checks">What the check looks for</a></p>
      </section>
    </>
  );

// ---------------------------------------------------------------- search

const Checks: FC<{ name: string; options: [string, string, string?][]; on: string[]; type?: "checkbox" | "radio" }> = ({ name, options, on, type = "checkbox" }) => (
  <>{options.map(([v, label, icon]) => <label class="check"><input type={type} name={name} value={v} checked={on.includes(v)} />{icon && <Icon name={icon} />}<span>{label}</span></label>)}</>
);

const qs = (s: SearchParams, change: Partial<SearchParams> & { page?: number } = {}) => {
  const x = { ...s, page: 1, ...change }, u = new URLSearchParams();
  if (x.q) u.set("q", x.q);
  for (const c of x.categories ?? []) u.append("c", c);
  for (const l of x.loaders ?? []) u.append("l", l);
  for (const g of x.games ?? []) u.append("v", g);
  if (x.ai) u.set("ai", x.ai);
  if (x.sort && x.sort !== "relevance") u.set("sort", x.sort);
  if (x.page > 1) u.set("page", String(x.page));
  return `?${u}`;
};
/** First, last and the pages around this one. 0 stands for a gap. */
export const nearby = (page: number, pages: number): number[] => {
  const keep = [...new Set([1, page - 1, page, page + 1, pages])].filter((n) => n > 0 && n <= pages).sort((a, b) => a - b);
  return keep.flatMap((n, i) => (i && n - keep[i - 1]! === 2 ? [n - 1, n] : i && n - keep[i - 1]! > 2 ? [0, n] : [n]));
};
const AI_FILTER: Record<string, string> = { "not-generated": "Hide made with AI", none: "Only no AI", generated: "Only made with AI" };
const ABOUT: Record<ProjectType, string> = {
  plugin: "Drop the file into your server's plugins folder and restart. Players don't install anything.",
  resourcepack: "Change how the game looks and sounds. They work on any server.",
  datapack: "Change how a world plays, with no server software needed.",
};

export const Discover: FC<{ type: ProjectType | null; s: SearchParams; hits: Project[]; total: number; page: number; pages: number; tags: TagMap; known: string[]; cards: boolean }> = ({ type, s, hits, total, page, pages, tags, known, cards }) => {
  const picked = s.games ?? [], cats = s.categories ?? [], loaders = s.loaders ?? [];
  const recent = known.slice(0, 8), older = known.slice(8);
  const at = type ? TYPE_PATH[type] : "/search";
  const noun = type ? TYPE_LABEL[type].many.toLowerCase() : "projects";
  const without = (list: string[], v: string) => list.filter((x) => x !== v);
  const chips: [string, string][] = [
    ...(s.q ? [[`"${s.q}"`, qs(s, { q: "" })] as [string, string]] : []),
    ...cats.map((c): [string, string] => [type ? CATEGORIES[type][c] ?? c : c, qs(s, { categories: without(cats, c) })]),
    ...loaders.map((l): [string, string] => [LOADER_LABEL[l] ?? l, qs(s, { loaders: without(loaders, l) })]),
    ...picked.map((g): [string, string] => [g, qs(s, { games: without(picked, g) })]),
    ...(s.ai && AI_FILTER[s.ai] ? [[AI_FILTER[s.ai]!, qs(s, { ai: undefined })] as [string, string]] : []),
  ];
  return (
    <form action={at} data-filters>
      <div class="page-head"><div class="wrap">
        {type && <Icon name={type} size={70} />}
        <div><h1>{type ? TYPE_LABEL[type].many : s.q ? `Results for "${s.q}"` : "Every project"}</h1><p>{type ? ABOUT[type] : "Plugins, resource packs and datapacks in one list."}</p></div>
      </div></div>
      <div class="wrap discover">
        <details class="filters" open>
          <summary class="btn"><Icon name="filter" />Filters{chips.length > 0 && ` (${chips.length})`}</summary>
          <div class="filters-in">
            {type && <fieldset><legend>Category</legend><Checks name="c" on={cats} options={Object.entries(CATEGORIES[type]).map(([v, l]) => [v, l, v])} /></fieldset>}
            {type === "plugin" && <fieldset><legend>Runs on</legend><Checks name="l" on={loaders} options={LOADERS.map((l) => [l, LOADER_LABEL[l]!])} /></fieldset>}
            <fieldset><legend>Minecraft version</legend>
              <Checks name="v" on={picked} options={recent.map((v) => [v, v])} />
              <details open={older.some((v) => picked.includes(v))}><summary>Older versions</summary><Checks name="v" on={picked} options={older.map((v) => [v, v])} /></details>
            </fieldset>
            <fieldset><legend>AI</legend><Checks name="ai" type="radio" on={[s.ai ?? ""]} options={[["", "Show everything"], ...Object.entries(AI_FILTER) as [string, string][]]} /></fieldset>
            <noscript><button class="btn primary" type="submit">Apply filters</button></noscript>
          </div>
        </details>
        <section aria-label="Results">
          <div class="searchbar"><label class="sr" for="q">{`Search ${noun}`}</label><Icon name="search" /><input id="q" name="q" type="search" value={s.q ?? ""} placeholder={`Search ${noun}`} autocomplete="off" /><button class="btn primary" type="submit">Search</button></div>
          {chips.length > 0 && <ul class="chips" aria-label="Filters in use">{chips.map(([label, href]) => <li><a href={at + href} aria-label={`Remove ${label}`}>{label}<Icon name="close" size={10} /></a></li>)}<li><a class="clear" href={at}>Clear all</a></li></ul>}
          <div class="listhead">
            <p role="status">{total === 1 ? "1 project" : `${total.toLocaleString("en")} ${type ? noun : "projects"}`}</p>
            <div><label for="sort">Sort by</label><select id="sort" name="sort">{Object.entries(SORTS).map(([v, l]) => <option value={v} selected={(s.sort ?? "relevance") === v}>{l}</option>)}</select>
              <span class="view" role="group" aria-label="View"><button type="button" class="btn square" data-view="cards" aria-pressed={cards ? "true" : "false"} aria-label="Cards"><Icon name="grid" /></button><button type="button" class="btn square" data-view="list" aria-pressed={cards ? "false" : "true"} aria-label="List"><Icon name="list" /></button></span></div>
          </div>
          {hits.length ? <Rows cards={cards}>{hits.map((p) => <ProjectRow h="h2" p={p} tags={tags.get(p.id)} known={known} showType={!type} />)}</Rows> : chips.length ? (
            <Lost title="Rex came back with nothing"><p>No {noun} match all of that. Take off a filter, or try a shorter word.</p><a class="btn" href={at}>Clear all filters</a></Lost>
          ) : (
            <Lost title={`No ${noun} yet`}><p>Got one? Publish it here, or let your AI build a first draft with you.</p><div class="buttons"><a class="btn primary" href={type ? `/new?type=${type}` : "/new"}>Create a project</a><a class="btn" href="/connect">Connect your AI</a></div></Lost>
          )}
          {pages > 1 && <nav class="pager" aria-label="Pages"><div class="hotbar">
            {page > 1 && <a href={at + qs(s, { page: page - 1 })} rel="prev" aria-label="Previous page"><Icon name="left" /></a>}
            {nearby(page, pages).map((n) => n ? <a href={at + qs(s, { page: n })} aria-label={`Page ${n}`} aria-current={n === page ? "page" : undefined}>{n}</a> : <span aria-hidden="true">...</span>)}
            {page < pages && <a href={at + qs(s, { page: page + 1 })} rel="next" aria-label="Next page"><Icon name="right" /></a>}
          </div></nav>}
        </section>
      </div>
    </form>
  );
};

// ---------------------------------------------------------------- one project

const CHANNEL = { release: "Release", beta: "Beta", alpha: "Alpha" } as const;
export const Channel: FC<{ v: Version }> = ({ v }) => <span class={`channel channel-${v.channel}`} title={CHANNEL[v.channel]}><span aria-hidden="true">{v.channel[0]!.toUpperCase()}</span><span class="sr">{CHANNEL[v.channel]}</span></span>;

const VersionTable: FC<{ p: Project; versions: Version[]; known: string[] }> = ({ p, versions, known }) => (
  <ul class="versions">
    {versions.map((v) => (
      <li>
        <Channel v={v} />
        <div><a class="strong" href={`${projectUrl(p)}/version/${v.id}`}>{v.number}</a>{v.status !== "published" && <> <StatusTag status={v.status} /></>}
          <p>{[parseJson<string[]>(v.loaders, []).map((l) => LOADER_LABEL[l] ?? l).join(", "), compactVersions(parseJson(v.game_versions, []), known).join(", ")].filter(Boolean).join(" on ")}</p></div>
        <p class="muted">{timeAgo(v.published_at ?? v.created_at)}<br />{formatCount(v.downloads)} {v.downloads === 1 ? "download" : "downloads"}</p>
        {v.file_id && <a class="btn square" href={dlUrl(v)} aria-label={`Download ${v.number}`}><Icon name="down" /></a>}
      </li>
    ))}
  </ul>
);

export const ProjectPage: FC<{
  p: Project; versions: Version[]; gallery: { id: string; r2_key: string; title: string }[]; tags: Tags; known: string[]; user: User | null; following: boolean;
  tab: "about" | "versions" | "changes" | "gallery" | "version"; version?: Version; lists: { c: Collection; on: boolean }[]; more: Project[];
}> = ({ p, versions, gallery, tags, known, user, following, tab, version, lists, more }) => {
  const pub = versions.filter((v) => v.status === "published" && v.file_id);
  const latest = pub.find((v) => v.channel === "release") ?? pub[0];
  const links = parseJson<Links>(p.links, {});
  const url = projectUrl(p), owner = user?.id === p.owner_id;
  const depends = parseJson<Dependency[]>((version ?? latest)?.depends, []);
  const login = `/login?next=${encodeURIComponent(url)}`;
  const data = pub.map((v) => ({ n: v.number, c: v.channel, l: parseJson<string[]>(v.loaders, []), g: parseJson<string[]>(v.game_versions, []), u: dlUrl(v), s: formatSize(v.file_size ?? 0) }));
  const games = known.filter((g) => pub.some((v) => parseJson<string[]>(v.game_versions, []).includes(g)));
  const Slot: FC<{ to: string; on: boolean; icon: string; label: string; n?: number }> = ({ to, on, icon, label, n }) => <a href={to} aria-current={on ? "page" : undefined}><Icon name={icon} size={20} /><span>{label}</span>{!!n && <b>{n}</b>}</a>;
  // Many descriptions open by repeating the summary, which is already at the top of the page.
  const body = p.body.trim(), text = body.startsWith(p.summary) && /^\s*\n/.test(body.slice(p.summary.length)) ? body.slice(p.summary.length).trim() : body;
  return (
    <>
      <div class="project-band"><Art p={p} eager />
        <div class="wrap project-head">
          <ProjectIcon p={p} size="xl" eager />
          <div class="project-name">
            <h1>{p.title}</h1>
            <p class="by">by <a href={`/user/${p.owner}`}>{p.owner}</a></p>
            <p class="lead-sum">{p.summary}</p>
            <div class="tags">{p.status !== "published" && <StatusTag status={p.status} />}<AiTag p={p} />{tags.category.map((c) => <a class="tag" href={`${TYPE_PATH[p.type]}?c=${c}`}><Icon name={c} size={10} />{CATEGORIES[p.type][c] ?? c}</a>)}</div>
          </div>
          <div class="project-actions">
            {latest ? <button type="button" class="btn ball-btn big" data-dialog="get"><Icon name="down" size={30} /><span>Download<small>{latest.number}</small></span></button> : <span>Nothing to download yet</span>}
            <div class="buttons">
              {p.status === "published" && (user ? <form method="post" action={`${url}/follow`} data-follow><input type="hidden" name="on" value={following ? "0" : "1"} /><button class="btn" type="submit" aria-pressed={following ? "true" : "false"}><Icon name="heart" /><span>{following ? "Following" : "Follow"}</span></button></form> : <a class="btn" href={login}><Icon name="heart" />Follow</a>)}
              {p.status === "published" && (user ? <button type="button" class="btn square" data-dialog="save" aria-label="Save to a list"><Icon name="save" /></button> : <a class="btn square" href={login} aria-label="Save to a list"><Icon name="save" /></a>)}
              {owner && <a class="btn" href={`/manage/${p.id}`}>Edit</a>}
            </div>
            <Stats p={p} />
          </div>
        </div>
      </div>
      <nav class="wrap tabs" aria-label="Project"><div class="hotbar">
        <Slot to={url} on={tab === "about"} icon="book" label="About" />
        <Slot to={`${url}/versions`} on={tab === "versions" || tab === "version"} icon="file" label="Versions" n={versions.length} />
        <Slot to={`${url}/changes`} on={tab === "changes"} icon="clock" label="Changes" />
        {gallery.length > 0 && <Slot to={`${url}/gallery`} on={tab === "gallery"} icon="image" label="Gallery" n={gallery.length} />}
      </div></nav>
      <div class="wrap project-body">
        <div class="paper">
          {tab === "about" && (text ? <article class="prose">{raw(renderMarkdown(text))}</article> : <p class="muted">There's no description yet.</p>)}
          {tab === "versions" && (versions.length ? <VersionTable p={p} versions={versions} known={known} /> : <p class="muted">There are no versions yet.</p>)}
          {tab === "changes" && (versions.length ? <ol class="changes">{versions.slice(0, 30).map((v) => <li><Channel v={v} /><div><h2><a href={`${url}/version/${v.id}`}>{v.number}</a></h2><p class="muted">{timeAgo(v.published_at ?? v.created_at)}</p>{v.changelog.trim() ? <div class="prose">{raw(renderMarkdown(v.changelog))}</div> : <p class="muted">The author didn't write what changed.</p>}</div></li>)}</ol> : <p class="muted">There are no versions yet.</p>)}
          {tab === "gallery" && <div class="gallery" data-gallery>{gallery.map((g, i) => <figure><a href={media(g.r2_key)} data-shot={i}><img src={media(g.r2_key)} alt={g.title || `Screenshot ${i + 1} of ${p.title}`} width={640} height={360} loading="lazy" /></a>{g.title && <figcaption>{g.title}</figcaption>}</figure>)}</div>}
          {tab === "version" && version && (
            <article>
              <h2>{version.number}</h2>
              <p class="muted">{CHANNEL[version.channel]}, {timeAgo(version.published_at ?? version.created_at)}, {formatCount(version.downloads)} {version.downloads === 1 ? "download" : "downloads"}</p>
              {version.file_id && <div class="filebox"><Icon name="file" size={40} /><div><strong>{version.file_name}</strong><p class="hash">{formatSize(version.file_size ?? 0)}. SHA-512 <code>{version.sha512}</code></p></div><a class="btn primary" href={dlUrl(version)}><Icon name="down" />Download</a></div>}
              <h3>What changed</h3>
              {version.changelog.trim() ? <div class="prose">{raw(renderMarkdown(version.changelog))}</div> : <p class="muted">The author didn't write what changed.</p>}
              <h3>Works with</h3>
              <p>{[parseJson<string[]>(version.loaders, []).map((l) => LOADER_LABEL[l] ?? l).join(", "), compactVersions(parseJson(version.game_versions, []), known).join(", ")].filter(Boolean).join(" on ")}</p>
            </article>
          )}
        </div>
        <aside class="facts">
          <section><h2>Works with</h2>
            {tags.loader.length > 0 && <p class="tags">{tags.loader.map((l) => <a class="tag tag-line" href={`/plugins?l=${l}`}>{LOADER_LABEL[l] ?? l}</a>)}</p>}
            <p class="tags">{tags.game.length ? compactVersions(tags.game, known).map((g) => <span class="tag tag-line">{g}</span>) : <span class="muted">No public version yet</span>}</p>
          </section>
          {depends.length > 0 && <section><h2>Needs</h2><ul class="needs">{depends.map((d) => <li>{d.name}<span>{d.required ? "Required" : "Optional"}</span></li>)}</ul></section>}
          {Object.values(links).some(Boolean) && <section><h2>Links</h2><ul class="links">
            {([["source", "code", "Source code"], ["issues", "bug", "Report a bug"], ["wiki", "book", "Wiki"], ["discord", "chat", "Discord"]] as const).map(([k, icon, label]) => links[k] && <li><a rel="ugc nofollow noopener" href={links[k]}><Icon name={icon} />{label}</a></li>)}
          </ul></section>}
          <section><h2>Where AI helped</h2><p>{!p.ai_stated ? "The author hasn't said yet." : p.ai === "none" ? "The author says no AI was used." : `${AI_LABEL[p.ai]}. ${p.ai_note}`}</p></section>
          <section><h2>Details</h2>
            <dl>
              <div><dt>License</dt><dd>{LICENSES[p.license] ?? p.license}</dd></div>
              {p.published_at && <div><dt>Published</dt><dd>{timeAgo(p.published_at)}</dd></div>}
              <div><dt>Updated</dt><dd>{timeAgo(p.updated_at)}</dd></div>
            </dl>
          </section>
          {!owner && p.status === "published" && (user ? <button type="button" class="btn ghost small" data-dialog="report"><Icon name="flag" />Report this project</button> : <a class="btn ghost small" href={login}><Icon name="flag" />Report this project</a>)}
        </aside>
      </div>
      {more.length > 0 && tab === "about" && <section class="wrap band"><h2>More from {p.owner}</h2><Rows>{more.map((m) => <ProjectRow p={m} known={known} />)}</Rows></section>}

      {latest && <Dialog id="get" title={`Download ${p.title}`}>
        <form class="stack" data-get={JSON.stringify(data)}>
          {games.length > 0 && <Field label="Your Minecraft version" for="get-g"><select id="get-g" name="g"><option value="">Any version</option>{games.map((g) => <option value={g}>{g}</option>)}</select></Field>}
          {tags.loader.length > 0 && <Field label="Your server runs" for="get-l"><select id="get-l" name="l"><option value="">Anything</option>{tags.loader.map((l) => <option value={l}>{LOADER_LABEL[l] ?? l}</option>)}</select></Field>}
          <div class="got" aria-live="polite" data-got><div><strong>{latest.number}</strong><p>{CHANNEL[latest.channel]}, {formatSize(latest.file_size ?? 0)}</p></div><a class="btn primary" href={dlUrl(latest)}><Icon name="down" />Download</a></div>
          {depends.some((d) => d.required) && <p class="hint">You also need {depends.filter((d) => d.required).map((d) => d.name).join(", ")}.</p>}
          <a href={`${url}/versions`}>See every version</a>
        </form>
      </Dialog>}
      {user && p.status === "published" && <Dialog id="save" title="Save to a list">
        <form method="post" action={`/save/${p.id}`} class="stack">
          {lists.length > 0 && <fieldset class="field"><legend>Your lists</legend>{lists.map(({ c, on }) => <label class="check"><input type="checkbox" name="list" value={c.id} checked={on} /><span>{c.name}</span></label>)}</fieldset>}
          <Field label={lists.length ? "Or start a new one" : "Name your first list"} for="new-list"><input id="new-list" name="name" maxlength={60} placeholder="For my survival server" /></Field>
          <button class="btn primary" type="submit">Save</button>
        </form>
      </Dialog>}
      {user && !owner && p.status === "published" && <Dialog id="report" title="Report this project">
        <form method="post" action={`${url}/report`} class="stack">
          <Field label="What's wrong?" for="reason"><select id="reason" name="reason"><option value="malware">It's harmful to servers or players</option><option value="stolen">It's someone else's work</option><option value="ai">AI use isn't labelled</option><option value="other">Something else</option></select></Field>
          <Field label="Details" for="rbody"><textarea id="rbody" name="body" rows={4} required minlength={10} maxlength={1000}></textarea></Field>
          <button class="btn primary" type="submit">Send report</button>
        </form>
      </Dialog>}
      {tab === "gallery" && <dialog id="shot" class="shot" aria-label="Screenshot"><form method="dialog"><button class="btn square" type="submit" aria-label="Close"><Icon name="close" /></button></form><button type="button" class="btn square prev" data-step="-1" aria-label="Previous"><Icon name="left" /></button><img src={media(gallery[0]!.r2_key)} alt="" width={1280} height={720} /><button type="button" class="btn square next" data-step="1" aria-label="Next"><Icon name="right" /></button></dialog>}
    </>
  );
};

// ---------------------------------------------------------------- people and lists

export const CollectionLinks: FC<{ lists: Collection[] }> = ({ lists }) => (
  <ul class="lists">{lists.map((c) => <li><a href={`/list/${c.id}`}><Icon name="save" size={30} /><span><b>{c.name}</b>{c.items === 1 ? "1 project" : `${c.items} projects`}{c.public ? "" : ", only you can see it"}</span></a></li>)}</ul>
);

export const UserPage: FC<{ who: User; projects: Project[]; lists: Collection[]; tags: TagMap; known: string[]; self: boolean }> = ({ who, projects, lists, tags, known, self }) => {
  const downloads = projects.reduce((a, p) => a + p.downloads, 0);
  return (<>
    <div class="page-head"><div class="wrap"><Avatar u={who} size="l" /><div><h1>{who.username}</h1><p>{who.bio || (self ? "You haven't written a bio yet." : `Joined ${timeAgo(who.created_at)}.`)}</p>
      <p class="figures"><b>{projects.length}</b> {projects.length === 1 ? "project" : "projects"} <b>{formatCount(downloads)}</b> {downloads === 1 ? "download" : "downloads"}</p></div>{self && <a class="btn" href="/settings">Edit profile</a>}</div></div>
    <div class="wrap band">
      {lists.length > 0 && <section><h2>Lists</h2><CollectionLinks lists={lists} /></section>}
      <section><h2>Projects</h2>{projects.length ? <Rows>{projects.map((p) => <ProjectRow p={p} tags={tags.get(p.id)} known={known} showType />)}</Rows> : <p class="muted">No public projects yet.</p>}</section>
    </div>
  </>);
};

export const ListPage: FC<{ c: Collection; projects: Project[]; tags: TagMap; known: string[]; self: boolean }> = ({ c, projects, tags, known, self }) => (
  <>
    <div class="page-head"><div class="wrap"><Icon name="save" size={70} /><div><h1>{c.name}</h1><p>{c.about || "A list"} by <a href={`/user/${c.owner}`}>{c.owner}</a>{c.public ? "" : ". Only you can see it."}</p></div>{self && <button type="button" class="btn" data-dialog="edit-list">Edit list</button>}</div></div>
    <div class="wrap band">{projects.length ? <Rows>{projects.map((p) => <ProjectRow h="h2" p={p} tags={tags.get(p.id)} known={known} showType action={self ? <form method="post" action={`/list/${c.id}/remove`}><input type="hidden" name="project" value={p.id} /><button class="btn small" type="submit">Take off</button></form> : undefined} />)}</Rows> : <Lost title="This list is empty"><p>{self ? "Open a project and press the bookmark to add it." : "Nothing has been added yet."}</p><a class="btn" href="/plugins">Look at plugins</a></Lost>}</div>
    {self && <Dialog id="edit-list" title="Edit list"><form method="post" action={`/list/${c.id}`} class="stack"><Field label="Name" for="ln"><input id="ln" name="name" required minlength={2} maxlength={60} value={c.name} /></Field><Field label="What it's for" for="la"><textarea id="la" name="about" rows={3} maxlength={300}>{c.about}</textarea></Field><label class="check"><input type="checkbox" name="public" value="1" checked={!!c.public} /><span>Anyone can see it</span></label><button class="btn primary" type="submit">Save list</button></form>
      <form method="post" action={`/list/${c.id}/delete`} data-confirm={`Delete the list "${c.name}"? The projects in it stay.`}><button class="btn bad" type="submit">Delete list</button></form></Dialog>}
  </>
);

export const Following: FC<{ projects: Project[]; tags: TagMap; known: string[] }> = ({ projects, tags, known }) => (
  <><div class="page-head"><div class="wrap"><Icon name="heart" size={70} /><div><h1>Following</h1><p>You get a notification when one of these has a new version.</p></div></div></div>
    <div class="wrap band">{projects.length ? <Rows>{projects.map((p) => <ProjectRow h="h2" p={p} tags={tags.get(p.id)} known={known} showType />)}</Rows> : <Lost title="You aren't following anything"><p>Press Follow on a project to hear about new versions.</p><a class="btn" href="/plugins">Look at plugins</a></Lost>}</div></>
);

// ---------------------------------------------------------------- reading pages

const Doc: FC<PropsWithChildren<{ title: string; lead: string; icon: string }>> = ({ title, lead, icon, children }) => (
  <><div class="page-head"><div class="wrap"><Icon name={icon} size={70} /><div><h1>{title}</h1><p>{lead}</p></div></div></div><div class="wrap doc">{children}</div></>
);

export const Connect: FC<{ base: string; user: User | null }> = ({ base, user }) => (
  <Doc icon="link" title="Connect your AI" lead="It can search projects, write your page, make versions and send files. Everything it makes is a private draft until you publish it.">
    <Copy text={`${base}/mcp`} />
    <div class="doc-two">
      <section><h2>Claude on the web, desktop or phone</h2><ol><li>Open Settings, then Connectors, and add a custom connector.</li><li>Paste the address above.</li><li>Log in to Fetch when it asks, and allow the connection.</li></ol></section>
      <section><h2>Claude Code</h2><Copy text={`claude mcp add --transport http fetch ${base}/mcp`} /><p>Then run <code>/mcp</code> inside Claude Code to log in.</p></section>
      <section><h2>Anything else that speaks MCP</h2><p>Use the same address with "Streamable HTTP". If your app can't open a login page, {user ? <a href="/settings#tokens">make a token in Settings</a> : "sign up and make a token in Settings"} and send it as <code>Authorization: Bearer</code>.</p></section>
      <section><h2>What it can't do</h2><p>It can't publish, delete, or replace the file of a public version. To change a public project it leaves you a suggestion, and you accept or discard it.</p></section>
    </div>
    <h2>Things to ask it</h2>
    <ul class="asks">
      <li>Put my newest GitHub release on Fetch and write the changelog from the commits.</li>
      <li>Make a resource pack that renames diamonds to moon rocks in English and Romanian, and save it as a draft.</li>
      <li>Find me a homes plugin for Paper 1.21 that wasn't made with AI.</li>
    </ul>
    <h2>The tools it gets</h2>
    <div class="table"><table><thead><tr><th scope="col">Tool</th><th scope="col">What it does</th></tr></thead><tbody>
      {([["search_projects, get_project", "Look through public projects"], ["list_my_projects, check_draft", "See your drafts and what they still need"], ["create_project, update_project", "Write or change a draft page"], ["create_version, update_version", "Set up a version"],
        ["build_pack", "Zip a resource pack or datapack from files it writes"], ["attach_from_github, create_upload_link", "Add a file from GitHub or your computer"], ["set_image", "Add an icon or a screenshot"], ["get_options", "Look up valid categories, licenses and versions"]] as const).map(([a, b]) => <tr><td><code>{a}</code></td><td>{b}</td></tr>)}
    </tbody></table></div>
  </Doc>
);

export const Rules: FC = () => (
  <Doc icon="shield" title="Rules" lead="Short, because there are only a few.">
    <h2>Share what's yours</h2><p>Upload things you made, or that you clearly have the right to share. Leaked or cracked paid plugins get removed, and so does the account.</p>
    <h2>AI is welcome, and labelled</h2><p>You can publish work made with AI, even all of it. Say so with the right label: "AI-assisted" when AI helped you, "Made with AI" when it did most of the work. Hiding it gets the project taken down until it's fixed.</p>
    <h2>It has to work</h2><p>Test it before you publish. You're responsible for what your AI wrote, the same as if you had typed it.</p>
    <h2>No harm</h2><p>No backdoors, stealers, hidden admin access, secret downloads or data collection you don't mention. If a plugin phones home, the page has to say what it sends and how to turn it off.</p>
    <h2>Everything is free</h2><p>Files on Fetch are complete and free. You can link to a donation page. You can't sell the download, or ship a demo that asks for money.</p>
    <h2>Keep it decent</h2><p>No hate, sexual content, harassment or anything illegal, in files or on pages.</p>
    <h2 id="checks">How files are checked</h2>
    <p>Every file is unpacked and read. These send it to a moderator before it goes public:</p>
    <ul><li>Code that starts other programs on the machine</li><li>Code that loads classes from outside the file, or builds them while running</li><li>Fixed Discord webhooks, paste sites, tunnels and raw IP addresses</li><li>Native libraries, scripts or other archives inside</li><li>Anything that mentions the files where launchers and browsers keep logins</li></ul>
    <p>Many plugins bundle the SQLite library, which would trip two of those. If the file says which release it bundles, we compare it byte by byte with the official one, and only skip an exact match.</p>
    <p>Known malware is blocked, and so are packs with programs in them. A person also reads everyone's first project. This catches a lot, not everything. Only run plugins from people you trust, and keep backups.</p>
  </Doc>
);

export const Privacy: FC = () => (
  <Doc icon="protection" title="What we keep about you" lead="Not much. We don't ask for your email or real name.">
    <h2>Your account</h2><p>Your username, a scrambled version of your password, what you publish, follow and put in lists, and any reports you send.</p>
    <h2>Counting downloads</h2><p>To count each person once a day, we store a scrambled code made from the IP address. The codes change daily and are deleted within two days. Projects keep a plain count for each day.</p>
    <h2>Cookies</h2><p>One keeps you logged in, one remembers light or dark mode, one remembers list or grid view. There are no ads and no trackers.</p>
    <h2>Where it runs</h2><p>Fetch runs on Cloudflare, which handles every request and keeps short-lived technical logs. Images in project descriptions can load from other sites, and those sites then see your IP address.</p>
    <h2>Deleting things</h2><p>You can delete a project from its edit page and your account from Settings. Files go with it.</p>
  </Doc>
);

export const ApiDocs: FC<{ base: string }> = ({ base }) => (
  <Doc icon="code" title="API" lead="Reading public projects needs no key. Everything answers in JSON and works from the browser.">
    {([
      ["Search", "/api/v1/search?q=homes&type=plugin&loader=paper&version=1.21.4", "Also: category, ai (none, not-generated, generated), sort (relevance, downloads, follows, newest, updated), page, limit up to 100."],
      ["One project", "/api/v1/project/{slug}", "Takes a slug or an id."],
      ["Its versions", "/api/v1/project/{slug}/versions", "Newest first, with download links and hashes."],
      ["Find a file by its hash", "/api/v1/file/{sha512}", "Handy for checking whether an installed file has an update."],
    ] as const).map(([t, u, d]) => <><h2>{t}</h2><Copy text={base + u} /><p>{d}</p></>)}
    <h2>Making drafts from code</h2><p>Use the <a href="/connect">MCP server</a> with a token from Settings.</p>
  </Doc>
);

export const ErrorPage: FC<{ status: number; message: string }> = ({ status, message }) => (
  <div class="wrap band error-page"><Lost h="h1" title={status === 404 ? "Rex couldn't find that" : status >= 500 ? "Something broke" : "That didn't work"}><p>{message}</p><div class="buttons"><a class="btn primary" href="/">Go to the front page</a><a class="btn" href="/search">Search instead</a></div></Lost></div>
);
