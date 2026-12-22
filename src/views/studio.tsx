import type { FC } from "hono/jsx";
import { raw } from "hono/html"; // JSX would move an SVG <title> into the page head
import { TYPES, TYPE_LABEL } from "../lib/catalog";
import type { ImportJob } from "../lib/github";
import type { Project } from "../lib/projects";
import type { Collection, Notification } from "../lib/social";
import { formatCount, timeAgo } from "../lib/util";
import { AiFields } from "./account";
import { CollectionLinks } from "./pages";
import { AiTag, Dialog, Field, Icon, Lost, ProjectIcon, StatusTag } from "./ui";

export const NewProject: FC<{ type?: string }> = ({ type }) => (
  <div class="wrap slim">
    <h1>New project</h1>
    <ul class="ways">
      <li><a href="/import"><Icon name="code" size={40} /><span><b>From GitHub</b>We read your README and newest release.</span></a></li>
      <li><a href="/settings#modrinth"><Icon name="down" size={40} /><span><b>From Modrinth</b>Bring over projects from your own account.</span></a></li>
      <li><a href="/connect"><Icon name="link" size={40} /><span><b>With your AI</b>It writes the draft, you check it.</span></a></li>
    </ul>
    <h2>Or start from scratch</h2>
    <form method="post" action="/new" class="stack">
      <fieldset class="field"><legend>What is it?</legend><div class="type-pick">{TYPES.map((t) => <label><input type="radio" name="type" value={t} required checked={type === t} /><Icon name={t} size={40} /><span>{TYPE_LABEL[t].one}</span></label>)}</div></fieldset>
      <Field label="Title" for="title"><input id="title" name="title" required minlength={3} maxlength={64} /></Field>
      <Field label="Summary" for="summary" hint="One sentence. People see this in search."><input id="summary" name="summary" required minlength={10} maxlength={200} data-count /></Field>
      <AiFields />
      <button class="btn primary" type="submit">Create draft</button>
      <p class="hint">Only you can see a draft.</p>
    </form>
  </div>
);

const JOB = { waiting: "Waiting", running: "Fetching", done: "Done", failed: "Didn't work" } as const;
export const Import: FC<{ jobs: ImportJob[] }> = ({ jobs }) => (
  <div class="wrap slim">
    <h1>Import from GitHub</h1>
    <p>We make a draft from the README, icon, license and newest release. The repository has to be public, and yours to share.</p>
    <form method="post" action="/import" class="stack">
      <Field label="Repository" for="repo"><input id="repo" name="repo" required placeholder="github.com/you/your-plugin" /></Field>
      <Field label="What is it?" for="itype"><select id="itype" name="type">{TYPES.map((t) => <option value={t}>{TYPE_LABEL[t].one}</option>)}</select></Field>
      <fieldset class="field"><legend>Was AI used to make it?</legend>{Object.entries({ none: "No", assisted: "AI helped", generated: "Made with AI" }).map(([v, l]) => <label class="check"><input type="radio" name="ai" value={v} required /><span>{l}</span></label>)}</fieldset>
      <button class="btn primary" type="submit">Import</button>
    </form>
    {jobs.length > 0 && <section><h2>Your imports</h2><ul class="plain" data-poll={jobs.some((j) => j.status === "waiting" || j.status === "running") ? "4" : undefined}>{jobs.map((j) => <li><div><strong>{j.repo}</strong><p class={j.status === "failed" ? "scan-blocked" : "muted"}>{JOB[j.status]}{j.note && `. ${j.note}`}</p></div>{j.project_id && <a class="btn" href={`/manage/${j.project_id}`}>Open it</a>}</li>)}</ul></section>}
  </div>
);

const KIND: Record<string, string> = { version: "down", approved: "check", changes: "flag", suggestion: "link" };
export const Notifications: FC<{ items: Notification[] }> = ({ items }) => (
  <><div class="page-head"><div class="wrap"><Icon name="bell" size={70} /><div><h1>Notifications</h1><p>New versions of what you follow, and news about your own projects.</p></div></div></div>
    <div class="wrap band">{items.length ? <ul class="news">{items.map((n) => <li class={n.seen ? undefined : "fresh"}><a href={n.url}><Icon name={KIND[n.kind] ?? "bell"} size={30} /><span><b>{n.title}</b>{n.body}</span><time datetime={new Date(n.created_at).toISOString()}>{timeAgo(n.created_at)}</time></a></li>)}</ul> : <Lost title="Nothing new"><p>Follow a few projects and their updates show up here.</p><a class="btn" href="/plugins">Look at plugins</a></Lost>}</div></>
);

export const Lists: FC<{ lists: Collection[] }> = ({ lists }) => (
  <><div class="page-head"><div class="wrap"><Icon name="save" size={70} /><div><h1>Your lists</h1><p>Keep the plugins for a server together, or share a set with friends.</p></div><button type="button" class="btn primary" data-dialog="new-list-d"><Icon name="plus" />New list</button></div></div>
    <div class="wrap band">{lists.length ? <CollectionLinks lists={lists} /> : <Lost title="No lists yet"><p>Make one here, or press the bookmark on any project.</p></Lost>}</div>
    <Dialog id="new-list-d" title="New list"><form method="post" action="/lists" class="stack"><Field label="Name" for="nl"><input id="nl" name="name" required minlength={2} maxlength={60} placeholder="For my survival server" /></Field><Field label="What it's for (optional)" for="nla"><textarea id="nla" name="about" rows={3} maxlength={300}></textarea></Field><label class="check"><input type="checkbox" name="public" value="1" checked /><span>Anyone can see it</span></label><button class="btn primary" type="submit">Create list</button></form></Dialog></>
);

/** Answers one question: how many people downloaded this each day? */
export const DayChart: FC<{ days: { day: number; downloads: number }[] }> = ({ days }) => {
  const top = Math.max(...days.map((d) => d.downloads)), sum = days.reduce((a, d) => a + d.downloads, 0);
  const date = (d: number) => new Date(d * 86400_000).toLocaleDateString("en", { month: "short", day: "numeric", timeZone: "UTC" });
  if (!sum) return <div class="chart-empty"><Icon name="chart" size={40} /><p>No downloads in the last {days.length} days. The chart starts with the first one.</p></div>;
  return (
    <figure class="chart"><figcaption>Downloads per day, last {days.length} days. <b>{sum.toLocaleString("en")}</b> in total, <b>{top.toLocaleString("en")}</b> on the best day.</figcaption>
      <svg viewBox={`0 0 ${days.length * 20} 120`} role="img" aria-label={`Downloads per day. ${sum} in total, ${top} on the best day.`} preserveAspectRatio="none">{raw(days.map((d, i) => { const h = d.downloads ? Math.max(4, Math.round((d.downloads / top) * 116)) : 1; return `<rect x="${i * 20 + 2}" y="${120 - h}" width="16" height="${h}"><title>${date(d.day)}: ${d.downloads}</title></rect>`; }).join(""))}</svg>
      <div class="axis" aria-hidden="true"><span>{date(days[0]!.day)}</span><span>{date(days.at(-1)!.day)}</span></div></figure>
  );
};

const Mine: FC<{ of: Project[] }> = ({ of }) => (
  <ul class="rows">{of.map((p) => (
    <li class="row"><ProjectIcon p={p} /><div class="row-main"><h3><a href={`/manage/${p.id}`}>{p.title}</a></h3><p class="sum">{p.summary}</p>
      <div class="tags"><StatusTag status={p.status} />{p.pending && <span class="tag tag-review">Your AI suggests changes</span>}{p.created_via === "mcp" && p.status === "draft" && <span class="tag">Drafted by your AI</span>}{!p.ai_stated && <span class="tag tag-review">Say if AI was used</span>}<AiTag p={p} /></div></div>
      <div class="row-end"><dl class="stats"><div><dt><Icon name="down" /><span class="sr">Downloads</span></dt><dd>{formatCount(p.downloads)}</dd></div><div><dt><Icon name="clock" /><span class="sr">Updated</span></dt><dd>{timeAgo(p.updated_at)}</dd></div></dl></div></li>))}</ul>
);
export const Dashboard: FC<{ projects: Project[]; days: { day: number; downloads: number }[] }> = ({ projects, days }) => {
  const live = projects.filter((p) => p.status === "published" && !p.pending && p.ai_stated), open = projects.filter((p) => !live.includes(p)), unstated = projects.filter((p) => !p.ai_stated).length;
  return (
    <div class="wrap band">
      <div class="head-row"><h1>Your projects</h1><div class="buttons"><a class="btn" href="/import">Import from GitHub</a><a class="btn primary" href="/new"><Icon name="plus" />New project</a></div></div>
      {!projects.length ? <Lost title="No projects yet"><p>Start one, bring yours over from GitHub or Modrinth, or have your AI set it up.</p><div class="buttons"><a class="btn primary" href="/new">New project</a><a class="btn" href="/connect">Connect your AI</a></div></Lost> : <>
        {unstated > 1 && <form method="post" action="/ai-answer" class="panel suggest-panel">
          <fieldset><legend>{unstated} of your projects don't say if AI was used</legend><p class="hint">Answer for all of them at once. You can change any of them later on its own page.</p>
            <div class="buttons">{([["none", "No AI in any"], ["assisted", "AI helped with them"], ["generated", "They're made with AI"]] as const).map(([v, l]) => <button class="btn" name="ai" value={v} type="submit">{l}</button>)}</div></fieldset>
        </form>}
        <section><h2>Downloads</h2><DayChart days={days} /></section>
        {open.length > 0 && <section><h2>Needs you</h2><Mine of={open} /></section>}
        {live.length > 0 && <section><h2>Public</h2><Mine of={live} /></section>}
      </>}
    </div>
  );
};
