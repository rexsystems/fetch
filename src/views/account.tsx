import type { FC } from "hono/jsx";
import { raw } from "hono/html";
import type { User } from "../env";
import { AI_LABEL, CATEGORIES, CHANNELS, LICENSES, LOADERS, LOADER_LABEL, MAX_FILE, TYPES, TYPE_LABEL, type ProjectType } from "../lib/catalog";
import type { Links, Project, ProjectPatch, Version } from "../lib/projects";
import type { Finding } from "../lib/scan";
import { formatSize, parseJson, timeAgo } from "../lib/util";
import { AiTag, Avatar, Copy, Field, Icon, Notice, ProjectIcon, StatusTag, media, projectUrl, type Tags } from "./ui";

export const AuthPage: FC<{ mode: "login" | "signup" | "recover"; next?: string; username?: string }> = ({ mode, next, username }) => {
  const q = next ? `?next=${encodeURIComponent(next)}` : "";
  return (
    <div class="wrap slim">
      <h1>{{ login: "Log in", signup: "Sign up", recover: "Set a new password" }[mode]}</h1>
      {mode === "recover" && <p>Use the recovery code you got when you signed up. You'll get a new code after this.</p>}
      <form method="post" action={`/${mode}${q}`} class="stack">
        <Field label="Username" for="username" hint={mode === "signup" ? "This is public. 3 to 24 letters, numbers, dashes or underscores." : undefined}><input id="username" name="username" required autocomplete="username" value={username ?? ""} minlength={3} maxlength={24} /></Field>
        {mode === "recover" && <Field label="Recovery code" for="code"><input id="code" name="code" required autocomplete="off" /></Field>}
        <Field label={mode === "recover" ? "New password" : "Password"} for="password" hint={mode === "login" ? undefined : "At least 10 characters."}><input id="password" name="password" type="password" required minlength={mode === "login" ? 1 : 10} maxlength={200} autocomplete={mode === "login" ? "current-password" : "new-password"} /></Field>
        {mode === "signup" && <p class="hint">By signing up you agree to the <a href="/rules">rules</a>.</p>}
        <button class="btn primary" type="submit">{{ login: "Log in", signup: "Sign up", recover: "Save password" }[mode]}</button>
      </form>
      <p>{mode === "login" ? <><a href={`/signup${q}`}>Sign up</a> or <a href="/recover">use a recovery code</a></> : <a href={`/login${q}`}>Log in instead</a>}</p>
    </div>
  );
};

export const RecoveryPage: FC<{ code: string; next: string }> = ({ code, next }) => (
  <div class="wrap slim">
    <h1>Save your recovery code</h1>
    <p>We don't have your email, so this code is the only way back in if you forget your password. It's shown once.</p>
    <Copy text={code} />
    <a class="btn primary" href={next}>I've saved it</a>
  </div>
);

export const Authorize: FC<{ clientName: string; host: string; handle: string; user: User }> = ({ clientName, host, handle, user }) => (
  <div class="wrap slim">
    <h1>Allow {clientName} to use Fetch?</h1>
    <p>You're logged in as <strong>{user.username}</strong>. After this you'll go back to <strong>{host}</strong>.</p>
    <ul class="can"><li><Icon name="check" /> Search projects and read your drafts</li><li><Icon name="check" /> Create and edit drafts, and upload files to them</li><li><Icon name="check" /> Suggest changes to your public projects</li></ul>
    <p>It can't publish or delete anything. The name above is whatever the app calls itself, so only allow it if you just started this from your own assistant.</p>
    <form method="post" action="/authorize" class="buttons"><input type="hidden" name="handle" value={handle} />
      <button class="btn primary" name="choice" value="allow" type="submit">Allow</button><button class="btn" name="choice" value="deny" type="submit">Don't allow</button></form>
  </div>
);

const AiFields: FC<{ ai?: string; note?: string }> = ({ ai, note }) => (
  <>
    <fieldset class="field"><legend>Was AI used to make it?</legend>
      <p class="hint">Any answer is fine here. It just has to be true.</p>
      {([["none", "No", "A person made all of it."], ["assisted", "AI helped", "A person made it, with AI for some code, art or text."], ["generated", "Made with AI", "AI wrote most of the code or made most of the art."]] as const)
        .map(([v, l, d]) => <label class="check option"><input type="radio" name="ai" value={v} required checked={ai === v} /><span><strong>{l}</strong><br />{d}</span></label>)}
    </fieldset>
    <Field label="What did AI do? (optional)" for="ai_note"><input id="ai_note" name="ai_note" maxlength={300} value={note ?? ""} placeholder="Wrote the config parser and drew the icon" /></Field>
  </>
);

export const NewProject: FC<{ type?: string }> = ({ type }) => (
  <div class="wrap slim">
    <h1>New project</h1>
    <p>This makes a private draft. You add the description and files next. <a href="/settings#modrinth">Bring projects over from Modrinth</a> or <a href="/connect">let your AI do it</a>.</p>
    <form method="post" action="/new" class="stack">
      <fieldset class="field"><legend>What is it?</legend>{TYPES.map((t) => <label class="check option"><input type="radio" name="type" value={t} required checked={type === t} /><span><strong>{TYPE_LABEL[t].one}</strong></span></label>)}</fieldset>
      <Field label="Title" for="title"><input id="title" name="title" required minlength={3} maxlength={64} /></Field>
      <Field label="Summary" for="summary" hint="One sentence. People see this in search."><input id="summary" name="summary" required minlength={10} maxlength={200} /></Field>
      <AiFields />
      <button class="btn primary" type="submit">Create draft</button>
    </form>
  </div>
);

export const Dashboard: FC<{ projects: Project[] }> = ({ projects }) => (
  <div class="wrap narrow">
    <div class="head-row"><h1>Your projects</h1><a class="btn primary" href="/new"><Icon name="plus" /> New project</a></div>
    {projects.length ? <ul class="rows">{projects.map((p) => (
      <li class="row"><ProjectIcon p={p} /><div class="row-main"><h3><a href={`/manage/${p.id}`}>{p.title}</a></h3><p>{p.summary}</p>
        <div class="tags"><StatusTag status={p.status} /><span class="tag">{TYPE_LABEL[p.type].one}</span><AiTag ai={p.ai} />{p.pending && <span class="tag tag-review">Your AI suggests changes</span>}{p.created_via === "mcp" && p.status === "draft" && <span class="tag">Drafted by your AI</span>}</div></div>
        <p class="muted">{timeAgo(p.updated_at)}</p></li>
    ))}</ul> : <div class="empty"><h2>No projects yet</h2><p>Make one here, bring yours over from Modrinth, or have your AI set it up.</p><div class="buttons"><a class="btn primary" href="/new">New project</a><a class="btn" href="/settings#modrinth">Import from Modrinth</a><a class="btn" href="/connect">Connect AI</a></div></div>}
  </div>
);

export const Findings: FC<{ v: Version }> = ({ v }) => {
  const list = parseJson<Finding[]>(v.scan_report, []);
  if (!v.file_id) return null;
  return (
    <div class="scan">
      <p class={`scan-${v.scan}`}>{{ clean: "Passed the automatic checks.", review: "A moderator will look at this file before it goes public.", blocked: "This file can't be published.", pending: "Still being checked." }[v.scan ?? "pending"]}</p>
      {list.length > 0 && <ul>{list.map((f) => <li>{f.text}{f.where && <code>{f.where}</code>}</li>)}</ul>}
    </div>
  );
};

const PATCH_LABEL: Record<string, string> = { title: "Title", summary: "Summary", body: "Description", categories: "Categories", license: "License", links: "Links", ai: "AI label", ai_note: "AI note" };
const patchValue = (p: Project, tags: Tags, k: string): string => {
  if (k === "categories") return tags.category.join(", ");
  if (k === "links") return Object.entries(parseJson<Record<string, string>>(p.links, {})).filter(([, v]) => v).map(([a, b]) => `${a}: ${b}`).join("\n");
  return String((p as unknown as Record<string, unknown>)[k] ?? "");
};
const newValue = (v: unknown): string => Array.isArray(v) ? v.join(", ") : v && typeof v === "object" ? Object.entries(v).filter(([, x]) => x).map(([a, b]) => `${a}: ${b}`).join("\n") : String(v ?? "");

export const Manage: FC<{ p: Project; versions: Version[]; gallery: { id: string; r2_key: string; title: string }[]; tags: Tags; missing: string[]; user: User }> = ({ p, versions, gallery, tags, missing, user }) => {
  const links = parseJson<Links>(p.links, {});
  const at = `/manage/${p.id}`;
  const pending = parseJson<ProjectPatch | null>(p.pending, null);
  const open = p.status === "draft" || p.status === "rejected";
  return (
    <div class="wrap manage">
      <header class="project-head"><ProjectIcon p={p} size="l" /><div><h1>{p.title}</h1><div class="tags"><StatusTag status={p.status} /><span class="tag">{TYPE_LABEL[p.type].one}</span><AiTag ai={p.ai} /></div></div><div class="project-actions"><a class="btn" href={projectUrl(p)}>{p.status === "published" ? "View page" : "Preview page"}</a></div></header>
      {p.review_note && <Notice kind="bad"><strong>A moderator asked for changes.</strong> {p.review_note}</Notice>}
      {pending && (
        <section class="panel suggest"><h2>Your AI suggests changes</h2>
          {Object.entries(pending).map(([k, v]) => <details open={k !== "body"}><summary>{PATCH_LABEL[k] ?? k}</summary><div class="diff"><div><h3>Now</h3><pre>{patchValue(p, tags, k) || "(empty)"}</pre></div><div><h3>Suggested</h3><pre>{newValue(v) || "(empty)"}</pre></div></div></details>)}
          <form method="post" action={`${at}/pending`} class="buttons"><input type="hidden" name="seen" value={p.pending ?? ""} /><button class="btn primary" name="do" value="apply" type="submit">Accept changes</button><button class="btn" name="do" value="discard" type="submit">Discard</button></form>
        </section>
      )}
      {open && (
        <section class="panel"><h2>{missing.length ? "Before you publish" : "Ready to publish"}</h2>
          {missing.length ? <ul class="todo">{missing.map((m) => <li>{m}</li>)}</ul> : <p>{user.trusted ? "It goes public as soon as you publish, if the file passed its checks." : "A moderator reads your first project before it goes public. After that, yours go live right away."}</p>}
          <form method="post" action={`${at}/publish`}><button class="btn primary" type="submit" disabled={missing.length > 0}>Publish</button></form>
        </section>
      )}
      {p.status === "review" && <Notice>This project is waiting for a moderator. You can still edit the page.</Notice>}

      <section><div class="head-row"><h2>Versions</h2><a class="btn" href={`${at}/versions/new`}><Icon name="plus" /> New version</a></div>
        {versions.length ? <ul class="versions">{versions.map((v) => (
          <li><span class={`channel channel-${v.channel}`}>{v.channel[0]!.toUpperCase()}</span><div><a class="strong" href={`${at}/versions/${v.id}`}>{v.number}</a> <StatusTag status={v.status} /><p>{v.file_name ?? "No file yet"}</p></div><p class="muted">{timeAgo(v.published_at ?? v.created_at)}</p>
            {p.status === "published" && (v.status === "draft" || v.status === "rejected") && v.file_id && v.scan !== "blocked" && <form method="post" action={`${at}/versions/${v.id}/publish`}><button class="btn primary" type="submit">Publish</button></form>}</li>
        ))}</ul> : <p class="muted">Add a version to upload your file.</p>}
      </section>

      <section><h2>Images</h2>
        <div class="images">
          <div><h3>Icon</h3><div class="drop" data-upload={`${at}/icon`} data-accept="image/*"><ProjectIcon p={p} size="l" /><span>Choose an icon</span></div><p class="hint">Square, up to 4 MB.</p></div>
          <div><h3>Gallery</h3><div class="thumbs">{gallery.map((g) => <figure><img src={media(g.r2_key)} alt={g.title} loading="lazy" /><form method="post" action={`${at}/gallery/${g.id}/delete`}><button class="btn small" type="submit">Delete</button></form></figure>)}
            <div class="drop" data-upload={`${at}/gallery`} data-accept="image/*"><Icon name="plus" size={24} /><span>Add an image</span></div></div></div>
        </div>
      </section>

      <section><h2>Page</h2>
        <form method="post" action={at} class="stack">
          <Field label="Title" for="title"><input id="title" name="title" required minlength={3} maxlength={64} value={p.title} /></Field>
          <Field label="Summary" for="summary" hint="One sentence. People see this in search."><input id="summary" name="summary" required minlength={10} maxlength={200} value={p.summary} /></Field>
          <Field label="Description" for="body" hint="Markdown. Say what it does, how to install it, and list commands and permissions."><div class="editor" data-editor><textarea id="body" name="body" rows={18} maxlength={60000}>{p.body}</textarea></div></Field>
          <fieldset class="field"><legend>Categories</legend><p class="hint">Up to 4.</p><div class="check-grid">{Object.entries(CATEGORIES[p.type]).map(([v, l]) => <label class="check"><input type="checkbox" name="categories" value={v} checked={tags.category.includes(v)} /><span>{l}</span></label>)}</div></fieldset>
          <AiFields ai={p.ai} note={p.ai_note} />
          <Field label="License" for="license" hint="What others may do with your work."><select id="license" name="license">{Object.entries(LICENSES).map(([v, l]) => <option value={v} selected={p.license === v}>{l}</option>)}</select></Field>
          <div class="two">
            {([["source", "Source code"], ["issues", "Bug reports"], ["wiki", "Wiki"], ["discord", "Discord"]] as const).map(([k, l]) => <Field label={l} for={`link-${k}`}><input id={`link-${k}`} name={`link_${k}`} type="url" placeholder="https://" value={links[k] ?? ""} /></Field>)}
          </div>
          <button class="btn primary" type="submit">Save page</button>
        </form>
      </section>

      <section class="danger"><h2>Remove</h2>
        {(p.status === "published" || p.status === "review") && <form method="post" action={`${at}/withdraw`}><p>Make it a private draft again. People can't download it until you publish it again.</p><button class="btn" type="submit">Make private</button></form>}
        <form method="post" action={`${at}/delete`}><p>Delete the project, its files and its download count. This can't be undone. Type <code>{p.slug}</code> to confirm.</p><div class="inline"><input name="confirm" aria-label="Project address" autocomplete="off" required /><button class="btn bad" type="submit">Delete project</button></div></form>
      </section>
    </div>
  );
};

export const VersionForm: FC<{ p: Project; v?: Version; known: string[] }> = ({ p, v, known }) => {
  const at = `/manage/${p.id}/versions`;
  const games = parseJson<string[]>(v?.game_versions, []), loaders = parseJson<string[]>(v?.loaders, []);
  const open = !v || v.status === "draft" || v.status === "rejected";
  const ext = p.type === "plugin" ? ".jar" : ".zip";
  return (
    <div class="wrap slim">
      <p><a href={`/manage/${p.id}`}>{p.title}</a></p>
      <h1>{v ? `Version ${v.number}` : "New version"} {v && <StatusTag status={v.status} />}</h1>
      <form method="post" action={v ? `${at}/${v.id}` : `${at}/new`} class="stack" data-version-form={v ? undefined : at}>
        {!v && <Field label="File" for="file" hint={`A ${ext} file up to ${formatSize(MAX_FILE[p.type])}.`}><input id="file" type="file" accept={ext} data-file /></Field>}
        <Field label="Version number" for="number"><input id="number" name="number" required maxlength={32} pattern="[\w.+\-]+" placeholder="1.0.0" value={v?.number ?? ""} readonly={!open} /></Field>
        <Field label="Channel" for="channel"><select id="channel" name="channel">{CHANNELS.map((c) => <option value={c} selected={v?.channel === c}>{{ release: "Release", beta: "Beta", alpha: "Alpha" }[c]}</option>)}</select></Field>
        {p.type === "plugin" && <fieldset class="field"><legend>Runs on</legend><div class="check-grid">{LOADERS.map((l) => <label class="check"><input type="checkbox" name="loaders" value={l} checked={loaders.includes(l)} /><span>{LOADER_LABEL[l]}</span></label>)}</div></fieldset>}
        <fieldset class="field"><legend>Minecraft versions</legend><p class="hint">Only the ones you've tested. Shift-click picks a range.</p><div class="check-grid versions-grid" data-range>{known.map((g) => <label class="check"><input type="checkbox" name="game_versions" value={g} checked={games.includes(g)} /><span>{g}</span></label>)}</div></fieldset>
        <Field label="What changed" for="changelog" hint="Markdown."><textarea id="changelog" name="changelog" rows={8} maxlength={30000}>{v?.changelog ?? ""}</textarea></Field>
        <div class="progress" hidden data-progress><progress max={100} value={0}></progress><span></span></div>
        <button class="btn primary" type="submit">{v ? "Save version" : "Save draft"}</button>
      </form>
      {v && <section><h2>File</h2>{v.file_id ? <div class="filebox"><Icon name="file" size={24} /><div><strong>{v.file_name}</strong><p>{formatSize(v.file_size ?? 0)}</p></div><a class="btn" href={`/dl/${v.id}/${encodeURIComponent(v.file_name!)}`}>Download</a></div> : <p class="muted">No file yet.</p>}
        <Findings v={v} />
        {open && <div class="drop" data-upload={`${at}/${v.id}/file`} data-accept={ext}><Icon name="file" size={24} /><span>{v.file_id ? "Replace the file" : `Choose a ${ext} file`}</span></div>}
      </section>}
      {v && open && p.status === "published" && v.file_id && v.scan !== "blocked" && <form method="post" action={`${at}/${v.id}/publish`}><button class="btn primary" type="submit">Publish version</button></form>}
      {v && <section class="danger"><h2>Remove</h2><form method="post" action={`${at}/${v.id}/delete`} data-confirm={`Delete version ${v.number}? This can't be undone.`}><button class="btn bad" type="submit">Delete version</button></form></section>}
    </div>
  );
};

export interface TokenRow { id: string; name: string; hint: string; created_at: number; last_used_at: number | null }
export const Settings: FC<{ user: User; tokens: TokenRow[]; apps: { id: string; name: string; at: number }[]; newToken?: string; code: string; modrinth: { id: string; title: string; type: ProjectType; downloads: number; here: boolean }[] | null }> = ({ user, tokens, apps, newToken, code, modrinth }) => (
  <div class="wrap slim">
    <h1>Settings</h1>
    <section><h2>Profile</h2>
      <div class="drop drop-round" data-upload="/settings/avatar" data-accept="image/*"><Avatar u={user} size="l" /><span>Change picture</span></div>
      <form method="post" action="/settings/profile" class="stack"><Field label="Bio" for="bio"><input id="bio" name="bio" maxlength={160} value={user.bio} /></Field><button class="btn primary" type="submit">Save profile</button></form>
    </section>
    <section id="apps"><h2>Connected AI</h2>
      {apps.length ? <ul class="plain">{apps.map((a) => <li><div><strong>{a.name}</strong><p class="muted">Allowed {timeAgo(a.at)}</p></div><form method="post" action="/settings/apps/revoke"><input type="hidden" name="id" value={a.id} /><button class="btn" type="submit">Disconnect</button></form></li>)}</ul> : <p>Nothing is connected. <a href="/connect">Connect your AI</a></p>}
    </section>
    <section id="tokens"><h2>Tokens</h2>
      <p>For tools that can't open a login page. A token can do what a connected AI can: make drafts, never publish.</p>
      {newToken && <Notice kind="good"><p>Copy it now. It's shown once.</p><Copy text={newToken} /></Notice>}
      {tokens.length > 0 && <ul class="plain">{tokens.map((t) => <li><div><strong>{t.name}</strong><p class="muted">Ends in {t.hint}. {t.last_used_at ? `Used ${timeAgo(t.last_used_at)}` : "Never used"}</p></div><form method="post" action="/settings/tokens/delete"><input type="hidden" name="id" value={t.id} /><button class="btn" type="submit">Delete</button></form></li>)}</ul>}
      <form method="post" action="/settings/tokens" class="inline"><input name="name" aria-label="Token name" placeholder="My laptop" required maxlength={60} /><button class="btn" type="submit">Make a token</button></form>
    </section>
    <section id="modrinth"><h2>Bring projects from Modrinth</h2>
      {modrinth === null ? (
        <><ol><li>Put this code in your Modrinth bio: <Copy text={code} /></li><li>Save your profile on Modrinth.</li><li>Type your Modrinth username here. You can remove the code afterwards.</li></ol>
          <form method="post" action="/settings/modrinth" class="inline"><input name="name" aria-label="Modrinth username" required /><button class="btn" type="submit">Check my bio</button></form></>
      ) : modrinth.length ? (
        <><p>Each one becomes a draft here, with its icon and three newest versions. Say how AI was used, then import.</p><ul class="plain">{modrinth.map((m) => <li><div><strong>{m.title}</strong><p class="muted">{TYPE_LABEL[m.type].one}</p></div>{m.here ? <span class="muted">Already here</span> : <form method="post" action="/settings/modrinth/import" class="inline"><input type="hidden" name="id" value={m.id} /><select name="ai" aria-label={`AI use in ${m.title}`} required><option value="">AI use</option>{Object.entries(AI_LABEL).map(([v, l]) => <option value={v}>{l}</option>)}</select><button class="btn" type="submit">Import</button></form>}</li>)}</ul></>
      ) : <p>Your Modrinth account has no plugins, resource packs or datapacks.</p>}
    </section>
    <section><h2>Password</h2>
      <form method="post" action="/settings/password" class="stack"><Field label="Current password" for="old"><input id="old" name="old" type="password" required autocomplete="current-password" /></Field><Field label="New password" for="new" hint="At least 10 characters. Logs out your other devices."><input id="new" name="password" type="password" required minlength={10} autocomplete="new-password" /></Field><button class="btn" type="submit">Change password</button></form>
    </section>
    <section class="danger"><h2>Delete account</h2><form method="post" action="/settings/delete"><p>Deletes your account, every project and every file. This can't be undone. Enter your password to confirm.</p><div class="inline"><input name="password" type="password" aria-label="Password" required autocomplete="current-password" /><button class="btn bad" type="submit">Delete account</button></div></form></section>
  </div>
);

export interface ReportRow { id: string; reason: string; body: string; created_at: number; title: string; slug: string; type: ProjectType; project_id: string; reporter: string }
export const Moderation: FC<{ queue: (Project & { waiting: number })[]; reports: ReportRow[] }> = ({ queue, reports }) => (
  <div class="wrap narrow">
    <h1>Moderation</h1>
    <section><h2>Waiting for review</h2>{queue.length ? <ul class="rows">{queue.map((p) => <li class="row"><ProjectIcon p={p} /><div class="row-main"><h3><a href={`/moderation/${p.id}`}>{p.title}</a> <span class="by">by {p.owner}</span></h3><p>{p.summary}</p><div class="tags"><span class="tag">{TYPE_LABEL[p.type].one}</span><AiTag ai={p.ai} />{p.status === "published" && <span class="tag">New version of a public project</span>}</div></div><p class="muted">{timeAgo(p.updated_at)}</p></li>)}</ul> : <p class="muted">Nothing is waiting.</p>}</section>
    <section><h2>Reports</h2>{reports.length ? <ul class="plain">{reports.map((r) => <li><div><a class="strong" href={`/moderation/${r.project_id}`}>{r.title}</a><p>{{ malware: "Harmful", stolen: "Someone else's work", ai: "AI not labelled" }[r.reason] ?? "Other"}, from {r.reporter} {timeAgo(r.created_at)}</p><p>{r.body}</p></div><form method="post" action={`/moderation/reports/${r.id}`}><button class="btn" type="submit">Mark as handled</button></form></li>)}</ul> : <p class="muted">No open reports.</p>}</section>
  </div>
);

export const ReviewPage: FC<{ p: Project; versions: Version[]; html: string }> = ({ p, versions, html }) => {
  const waiting = versions.filter((v) => v.status === "review");
  return (
    <div class="wrap narrow">
      <p><a href="/moderation">Moderation</a></p>
      <header class="project-head"><ProjectIcon p={p} size="l" /><div><h1>{p.title}</h1><p>{p.summary}</p><div class="tags"><StatusTag status={p.status} /><span class="tag">{TYPE_LABEL[p.type].one}</span><span class="tag">{AI_LABEL[p.ai]}</span><span class="tag">{LICENSES[p.license]}</span></div></div></header>
      <p>By <a href={`/user/${p.owner}`}>{p.owner}</a>, {p.created_via === "mcp" ? "drafted by AI" : p.created_via === "import" ? "imported from Modrinth" : "made on the site"}. {p.ai_note}</p>
      <section><h2>{waiting.length ? "Files waiting" : "Files"}</h2>{(waiting.length ? waiting : versions).map((v) => <div class="panel"><h3>{v.number} <StatusTag status={v.status} /></h3>{v.file_id && <p><a href={`/dl/${v.id}/${encodeURIComponent(v.file_name!)}`}>{v.file_name}</a> ({formatSize(v.file_size ?? 0)})</p>}<Findings v={v} /></div>)}</section>
      <section><h2>Page</h2><div class="prose panel">{raw(html)}</div></section>
      <section class="panel"><h2>Decide</h2>
        <form method="post" action={`/moderation/${p.id}`} class="stack">
          <input type="hidden" name="seen" value={waiting.map((v) => v.sha512).join(",")} />
          <Field label="Note to the owner" for="note" hint="Needed when you ask for changes or take it down."><textarea id="note" name="note" rows={3} maxlength={1000}></textarea></Field>
          <div class="buttons">
            {(p.status === "review" || waiting.length > 0) && <><button class="btn primary" name="do" value="approve" type="submit">Approve</button><button class="btn" name="do" value="reject" type="submit">Ask for changes</button></>}
            {p.status === "published" && <button class="btn bad" name="do" value="takedown" type="submit">Take down</button>}
          </div>
        </form>
      </section>
    </div>
  );
};
