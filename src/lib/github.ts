import { heavy, type Env, type User } from "../env";
import { getUserById } from "./auth";
import { CATEGORIES, LICENSES, MAX_IMAGE, type AiLevel, type ProjectType } from "./catalog";
import { createProject, createVersion, deleteProject, gameVersions, getProject, getVersion, setIcon, storeFile, submitProject, updateVersion } from "./projects";
import { fetchGithubFile, fetchGithubText } from "./remote";
import { UserError, parseJson, randomId } from "./util";

export interface ImportJob {
  id: string; user_id: string; repo: string; type: ProjectType; ai: AiLevel | null; categories: string; publish: number;
  status: "waiting" | "running" | "done" | "failed"; note: string; tries: number; project_id: string | null; created_at: number; updated_at: number;
}

export function parseRepo(input: string): string {
  const m = input.trim().match(/^(?:https?:\/\/)?(?:www\.)?(?:github\.com\/)?([\w-]{1,39}\/[\w.-]{1,100}?)(?:\.git)?\/?$/);
  if (!m) throw new UserError("Paste a GitHub address, like github.com/you/your-plugin.");
  return m[1]!;
}

export async function queueImport(env: Env, user: User, repoInput: string, type: ProjectType, ai: AiLevel): Promise<string> {
  const repo = parseRepo(repoInput);
  const busy = await env.DB.prepare("SELECT count(*) n FROM imports WHERE user_id = ? AND status IN ('waiting','running')").bind(user.id).first<number>("n");
  if ((busy ?? 0) >= 10) throw new UserError("You have 10 imports running. Wait for those to finish.");
  const id = randomId(), now = Date.now();
  await env.DB.prepare("INSERT INTO imports (id, user_id, repo, type, ai, created_at, updated_at) VALUES (?,?,?,?,?,?,?)").bind(id, user.id, repo, type, ai, now, now).run();
  return id;
}

export const importsOf = async (env: Env, userId: string) =>
  (await env.DB.prepare("SELECT * FROM imports WHERE user_id = ? ORDER BY created_at DESC LIMIT 20").bind(userId).all<ImportJob>()).results;

/** Takes a few waiting imports. Runs right after someone asks for one, and from the timer in case that was cut off. */
export async function runImports(env: Env, max: number) {
  const now = Date.now();
  await env.DB.prepare("UPDATE imports SET status = 'waiting' WHERE status = 'running' AND updated_at < ?").bind(now - 5 * 60_000).run();
  for (let i = 0; i < max; i++) {
    const job = await env.DB.prepare(`UPDATE imports SET status = 'running', tries = tries + 1, updated_at = ?
      WHERE id = (SELECT id FROM imports WHERE status = 'waiting' ORDER BY created_at LIMIT 1) RETURNING *`).bind(Date.now()).first<ImportJob>();
    if (!job) return;
    try {
      const { projectId, note } = await heavy(env, `import-${job.id}`).import(job);
      await finish(env, job.id, projectId ? "done" : "failed", note, projectId || null);
    } catch (e) {
      console.error("import", job.repo, e);
      await finish(env, job.id, job.tries < 3 ? "waiting" : "failed", "GitHub didn't answer. Try again later.", null);
    }
  }
}
/** The part that runs inside Heavy. What went wrong comes back as a note, since errors lose their type on the way out. */
export async function importJob(env: Env, job: ImportJob): Promise<{ projectId: string; note: string }> {
  const user = await getUserById(env, job.user_id);
  if (!user) return { projectId: "", note: "The account is gone." };
  try { return await importRepo(env, user, job); } catch (e) {
    if (e instanceof UserError) return { projectId: "", note: e.message };
    throw e;
  }
}

const finish = (env: Env, id: string, status: string, note: string, projectId: string | null) =>
  env.DB.prepare("UPDATE imports SET status = ?, note = ?, project_id = COALESCE(?, project_id), updated_at = ? WHERE id = ?").bind(status, note, projectId, Date.now(), id).run();

const unescape = (s: string) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");

/** Drops the parts of a README that the project page already shows, and points relative images at GitHub. */
export function cleanReadme(md: string, repo: string): string {
  const raw = `https://raw.githubusercontent.com/${repo}/HEAD/`;
  const file = (path: string) => (/^([a-z]+:|#|\/\/)/i.test(path) ? path : raw + path.replace(/^\.?\//, ""));
  const page = (path: string) => (/^([a-z]+:|#|\/\/)/i.test(path) ? path : `https://github.com/${repo}/blob/HEAD/${path.replace(/^\.?\//, "")}`);
  return md.replace(/\r\n/g, "\n")
    .replace(/<img[^>]*(?:shields\.io|badge)[^>]*>/gi, "").replace(/\[?!\[[^\]]*\]\([^)]*(?:shields\.io|badge)[^)]*\)(?:\]\([^)]*\))?/gi, "")
    .replace(/<img[^>]*src="[^"]*(?:icon|logo)\.\w+"[^>]*>/i, "")
    .replace(/<(p|div|a|h1|center)\b[^>]*>\s*<\/\1>/gi, "").replace(/<(p|div|a|h1|center)\b[^>]*>\s*<\/\1>/gi, "")
    .replace(/^\s*(?:#\s+[^\n]+|<h1[^>]*>[\s\S]*?<\/h1>)\n/, "")
    .replace(/(!\[[^\]]*\]\()([^)\s]+)/g, (_, a: string, p: string) => a + file(p))
    .replace(/(<img[^>]*src=")([^"]+)/gi, (_, a: string, p: string) => a + file(p))
    .replace(/(^|[^!])(\[[^\]]*\]\()([^)\s]+)/g, (_, b: string, a: string, p: string) => b + a + page(p))
    .replace(/\n{3,}/g, "\n\n").trim();
}

export function summaryFrom(readme: string): string {
  const para = readme.replace(/<[^>]+>/g, "").split(/\n\s*\n/).map((p) => p.trim()).find((p) => p.length >= 20 && !/^(#|<|!\[|\||```|[-*] |\d+\. |>)/.test(p)) ?? "";
  const plain = para.replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[*_`]/g, "").replace(/\s+/g, " ").trim();
  if (plain.length <= 200) return plain;
  const cut = plain.slice(0, 200);
  const end = Math.max(cut.lastIndexOf(". "), cut.lastIndexOf("! "));
  return end > 40 ? cut.slice(0, end + 1) : cut.slice(0, cut.lastIndexOf(" ", 196)).replace(/[,;:]$/, "") + "...";
}

const licenseFrom = (t: string): string => {
  const head = t.slice(0, 700);
  const found = ([[/AFFERO GENERAL PUBLIC/i, "AGPL-3.0-only"], [/LESSER GENERAL PUBLIC/i, "LGPL-3.0-only"], [/GNU GENERAL PUBLIC[\s\S]{0,60}Version 3/i, "GPL-3.0-only"], [/MIT License|Permission is hereby granted, free of charge/i, "MIT"],
    [/Apache License/i, "Apache-2.0"], [/Mozilla Public License/i, "MPL-2.0"], [/CC0/i, "CC0-1.0"]] as const).find(([re]) => re.test(head))?.[1];
  return found && found in LICENSES ? found : "ARR";
};

interface Release { tag: string; notes: string }
const releasesFrom = (atom: string): Release[] => [...atom.matchAll(/<entry>([\s\S]*?)<\/entry>/g)].map(([, e]) => ({
  tag: decodeURIComponent(e!.match(/\/releases\/tag\/([^"<]+)"/)?.[1] ?? ""), notes: unescape(e!.match(/<content[^>]*>([\s\S]*?)<\/content>/)?.[1] ?? "").replace(/^No content\.$/, ""),
})).filter((r) => r.tag);

async function importRepo(env: Env, user: User, job: ImportJob): Promise<{ projectId: string; note: string }> {
  const { repo, type } = job;
  if (job.project_id) {
    // An earlier try was cut off halfway. Start clean.
    const half = await getProject(env, job.project_id, user).catch(() => null);
    if (half?.status === "draft") await deleteProject(env, half);
  }
  const ext = type === "plugin" ? "jar" : "zip";
  const raw = `https://raw.githubusercontent.com/${repo}/HEAD/`;
  const [readmeRaw, license, atom, known] = await Promise.all([
    fetchGithubText(`${raw}README.md`), fetchGithubText(`${raw}LICENSE`), fetchGithubText(`https://github.com/${repo}/releases.atom`), gameVersions(env),
  ]);
  if (atom === null) throw new UserError("We couldn't find that repository. It has to be public.");
  const releases = releasesFrom(atom);

  let picked: { release: Release; url: string } | null = null;
  for (const release of releases.slice(0, 3)) {
    const html = (await fetchGithubText(`https://github.com/${repo}/releases/expanded_assets/${encodeURIComponent(release.tag)}`)) ?? "";
    const path = [...html.matchAll(/href="(\/[^"]+\/releases\/download\/[^"]+)"/g)].map((m) => unescape(m[1]!))
      .find((p) => p.toLowerCase().endsWith(`.${ext}`) && !/-(sources|javadoc|api|original)\.\w+$/i.test(p));
    if (path) { picked = { release, url: `https://github.com${path}` }; break; }
  }
  if (!picked) throw new UserError(`None of its newest releases has a .${ext} file.`);

  const readme = cleanReadme(readmeRaw ?? "", repo);
  const name = repo.split("/")[1]!;
  const summary = summaryFrom(readme);
  const categories = parseJson<string[]>(job.categories, []).filter((c) => c in CATEGORIES[type]);
  const project = await createProject(env, user, {
    type, title: name.slice(0, 64).padEnd(3, "-"), slug: name, summary: summary.length >= 10 ? summary : `Imported from github.com/${repo}`.slice(0, 200), body: readme.slice(0, 60_000), categories,
    license: licenseFrom(license ?? ""), links: { source: `https://github.com/${repo}`, issues: `https://github.com/${repo}/issues` }, ai: job.ai ?? "none",
  }, "import");
  await env.DB.prepare("UPDATE imports SET project_id = ? WHERE id = ?").bind(project.id, job.id).run();
  try {
    if (!job.ai) await env.DB.prepare("UPDATE projects SET ai_stated = 0 WHERE id = ?").bind(project.id).run();
    const file = await fetchGithubFile(picked.url, type);
    const number = (file.name.match(/[-_]v?(\d[\w.+-]*)\.\w+$/)?.[1] ?? picked.release.tag.replace(/^v/i, "")).replace(/[^\w.+\-]/g, "-").slice(0, 32);
    const channel = /alpha/i.test(number + picked.release.tag) ? "alpha" : /nightly|beta|snapshot|rc\d|pre/i.test(number + picked.release.tag) ? "beta" : "release";
    const version = await createVersion(env, project, { number, channel, changelog: picked.release.notes.slice(0, 30_000), game_versions: [known[0]!], loaders: [] }, "import");
    const scan = await storeFile(env, project, version, file.name, file.body, file.size);
    if (type === "plugin") {
      // "1.21+" in the README is the author's own claim. The api-version in the file is the floor when there's none.
      const from = (readmeRaw ?? "").match(/Minecraft[^\n]{0,14}?(\d+\.\d+(?:\.\d+)?)\s*(?:%2B|\+)/i)?.[1] ?? scan.detected.api;
      const at = from ? known.indexOf(from) : -1;
      const mentions = (l: string) => new RegExp(`\\b${l}\\b`, "i").test(readmeRaw ?? "");
      const loaders = (scan.detected.loaders ?? []).filter((l) => l === "folia" || l === "paper" || mentions(l));
      await updateVersion(env, project, await getVersion(env, version.id), { loaders, ...(at >= 0 ? { game_versions: known.slice(0, at + 1) } : {}) }, "web");
    }
    for (const path of [".github/icon.png", "icon.png", "logo.png"]) {
      const icon = await fetchGithubFile(raw + path, type, MAX_IMAGE).catch(() => null);
      if (!icon) continue;
      await setIcon(env, project, new Uint8Array(await new Response(icon.body).arrayBuffer()), "import");
      break;
    }
    if (!job.publish) return { projectId: project.id, note: "It's a draft. Check it, then publish." };
    const status = await submitProject(env, user, await getProject(env, project.id, user));
    return { projectId: project.id, note: status === "published" ? "Public." : "Waiting for a moderator." };
  } catch (e) {
    await deleteProject(env, await getProject(env, project.id, user));
    throw e;
  }
}

