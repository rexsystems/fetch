import type { ProjectType } from "./catalog";
import { listZip, memorySource, readEntry, type ByteSource, type ZipEntry } from "./zip";
import { UserError } from "./util";

export interface Finding { level: "block" | "review" | "info"; text: string; where?: string }
export interface Dependency { name: string; required: boolean }
export interface ScanResult {
  verdict: "clean" | "review" | "blocked";
  findings: Finding[];
  detected: { name?: string; version?: string; loaders?: string[]; description?: string; api?: string; depends?: Dependency[] };
}

/**
 * Text that shows up in a class file's constant pool. This is a filter for what a person should look at,
 * not an antivirus: "review" sends the file to a moderator, only known malware is blocked outright.
 */
const KNOWN_BAD: [RegExp, string][] = [
  [/dev\/neko\/nekoclient|85\.217\.144\.130|files-8ie\.pages\.dev/, "Matches the fractureiser malware"],
];
const SUSPICIOUS: [RegExp, string][] = [
  [/java\/lang\/ProcessBuilder|getRuntime[\s\S]{0,4000}?exec\b/, "Can start other programs on the machine"],
  [/defineClass|defineAnonymousClass|defineHiddenClass/, "Loads code that isn't in the file as plain classes"],
  [/java\/net\/URLClassLoader/, "Can load code from outside the file"],
  [/(?:discord(?:app)?\.com|canary\.discord\.com)\/api\/webhooks\/\d+/, "Contains a fixed Discord webhook"],
  [/pastebin\.com\/raw|hastebin\.com\/raw|paste\.ee\/r\/|transfer\.sh|ngrok\.io|trycloudflare\.com/, "Contacts a paste or tunnel address"],
  [/https?:\/\/\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}/, "Contacts a raw IP address"],
  [/\.minecraft\/launcher_accounts|launcher_profiles\.json|Local Storage\/leveldb|Login Data/, "Mentions files that hold logins"],
];

const PROGRAMS = /\.(exe|dll|so|dylib|bat|cmd|ps1|sh|vbs|scr|msi|com|lnk)$/i;
const MAX_TOTAL = 120 * 1024 * 1024;

/** Gets the official jar of a library, or null. Passed in, so the checks can run without a network. */
export type GetLibrary = (path: string, version: string) => Promise<Uint8Array | null>;

/** Libraries that a lot of plugins bundle, and that would be flagged every time. */
const LIBRARIES = [{ prefix: "org/sqlite/", maven: "org/xerial/sqlite-jdbc", version: ["META-INF/maven/org.xerial/sqlite-jdbc/pom.properties", "sqlite-jdbc.properties"] }];

export async function scanFile(type: ProjectType, src: ByteSource, getLibrary?: GetLibrary): Promise<ScanResult> {
  const findings: Finding[] = [];
  const seen = new Set<string>();
  const add = (level: Finding["level"], text: string, where?: string) => {
    if (seen.has(text)) return;
    seen.add(text);
    findings.push({ level, text, where });
  };
  let detected: ScanResult["detected"] = {};
  try {
    const entries = await listZip(src);
    let total = 0;
    for (const e of entries) {
      total += e.size;
      if (e.name.split(/[\\/]/).includes("..") || /^([a-z]:|[\\/])/i.test(e.name)) add("block", "Has a path that would unpack outside its folder", e.name);
      if (e.encrypted) add("block", "Has password-protected files", e.name);
    }
    if (total > 2 * 1024 * 1024 * 1024 || (total > 200 * 1024 * 1024 && total / src.size > 200)) add("block", "Unpacks to an unreasonable size");
    if (type === "plugin") detected = await scanPlugin(src, entries, add, getLibrary);
    else await scanPack(type, src, entries, add);
  } catch (e) {
    if (!(e instanceof UserError)) throw e;
    add("block", e.message);
  }
  const verdict = findings.some((f) => f.level === "block") ? "blocked" : findings.some((f) => f.level === "review") ? "review" : "clean";
  return { verdict, findings, detected };
}

type Add = (level: Finding["level"], text: string, where?: string) => void;
const text = (b: Uint8Array) => new TextDecoder().decode(b);
const yamlValue = (yml: string, key: string) =>
  yml.match(new RegExp(`^${key}\\s*:\\s*(?:"([^"\\n]*)"|'([^'\\n]*)'|([^#\\n]*))`, "m"))?.slice(1).find((x) => x !== undefined)?.trim();

/** Reads "depend: [A, B]" and the dashed form. */
function yamlList(yml: string, key: string): string[] {
  const inline = yml.match(new RegExp(`^${key}\\s*:\\s*\\[([^\\]]*)\\]`, "m"))?.[1];
  const block = yml.match(new RegExp(`^${key}\\s*:\\s*\\n((?:\\s*-\\s*.+\\n?)+)`, "m"))?.[1];
  const parts = inline !== undefined ? inline.split(",") : (block ?? "").split("\n").map((l) => l.replace(/^\s*-\s*/, ""));
  return parts.map((x) => x.replace(/#.*/, "").trim().replace(/^["']|["']$/g, "")).filter((x) => /^[\w .-]{1,40}$/.test(x)).slice(0, 20);
}

async function scanPlugin(src: ByteSource, entries: ZipEntry[], add: Add, getLibrary?: GetLibrary): Promise<ScanResult["detected"]> {
  const find = (n: string) => entries.find((e) => e.name === n);
  const detected: ScanResult["detected"] = {};
  const loaders = new Set<string>();
  const paper = find("paper-plugin.yml"), bukkit = find("plugin.yml"), bungee = find("bungee.yml"), velocity = find("velocity-plugin.json");
  for (const f of [paper, bukkit, bungee]) {
    if (!f) continue;
    const yml = text(await readEntry(src, f, 512 * 1024));
    detected.name ??= yamlValue(yml, "name");
    const v = yamlValue(yml, "version");
    if (v && !v.includes("$")) detected.version ??= v;
    detected.description ??= yamlValue(yml, "description");
    const api = yamlValue(yml, "api-version");
    if (api && /^\d+\.\d+(\.\d+)?$/.test(api)) detected.api ??= api;
    detected.depends ??= [...yamlList(yml, "depend").map((name) => ({ name, required: true })), ...yamlList(yml, "softdepend").map((name) => ({ name, required: false }))];
    if (/^folia-supported\s*:\s*true/m.test(yml)) loaders.add("folia");
  }
  if (velocity) {
    try {
      const j = JSON.parse(text(await readEntry(src, velocity, 512 * 1024))) as { name?: string; id?: string; version?: string };
      detected.name ??= j.name ?? j.id;
      detected.version ??= j.version;
    } catch { add("info", "velocity-plugin.json isn't valid JSON"); }
    loaders.add("velocity");
  }
  if (bukkit) ["paper", "spigot", "purpur"].forEach((l) => loaders.add(l));
  else if (paper) ["paper", "purpur"].forEach((l) => loaders.add(l));
  if (bungee) loaders.add("bungeecord");
  detected.loaders = [...loaders];
  if (!paper && !bukkit && !bungee && !velocity) add("block", "Not a plugin: there is no plugin.yml, paper-plugin.yml, bungee.yml or velocity-plugin.json at the top level");

  const latin = new TextDecoder("latin1");
  let read = 0;
  // A name proves nothing. A file only counts as the library when its bytes match the official release.
  const official = new Map<string, Promise<{ src: ByteSource; entries: Map<string, ZipEntry> } | null>>();
  const isOfficial = async (e: ZipEntry): Promise<boolean> => {
    const lib = getLibrary && LIBRARIES.find((l) => e.name.startsWith(l.prefix));
    if (!lib) return false;
    if (!official.has(lib.maven)) official.set(lib.maven, (async () => {
      const props = lib.version.map(find).find((x) => x !== undefined);
      const version = props && text(await readEntry(src, props, 64 * 1024)).match(/^version\s*=\s*([\w.-]{1,30})\s*$/m)?.[1];
      const data = version ? await getLibrary(lib.maven, version) : null;
      if (!data) return null;
      const s = memorySource(data);
      return { src: s, entries: new Map((await listZip(s)).map((x) => [x.name, x])) };
    })().catch((err) => { console.warn("library check", lib.maven, err); return null; }));
    const real = await official.get(lib.maven);
    const twin = real?.entries.get(e.name);
    if (!real || !twin || twin.size !== e.size) return false;
    const [a, b] = await Promise.all([readEntry(src, e), readEntry(real.src, twin)]);
    return a.length === b.length && a.every((x, i) => x === b[i]);
  };
  for (const e of entries) {
    if (/\.(jar|zip)$/i.test(e.name)) add("review", "Has another archive inside", e.name);
    if (PROGRAMS.test(e.name) && !(await isOfficial(e))) add("review", "Has native code or scripts inside", e.name);
    // A name ending in ".class/" is still loaded as a class by Java.
    if (!/\.class\/?$/.test(e.name)) continue;
    read += e.size;
    if (read > MAX_TOTAL || e.size > 8 * 1024 * 1024) { add("review", "Too much code to check automatically"); break; }
    const body = latin.decode(await readEntry(src, e));
    for (const [re, why] of KNOWN_BAD) if (re.test(body)) add("block", why, e.name);
    const risky = SUSPICIOUS.filter(([re]) => re.test(body));
    if (risky.length && !(await isOfficial(e))) for (const [, why] of risky) add("review", why, e.name);
  }
  return detected;
}

async function scanPack(type: ProjectType, src: ByteSource, entries: ZipEntry[], add: Add) {
  const meta = entries.find((e) => e.name === "pack.mcmeta");
  if (!meta) {
    const nested = entries.find((e) => /^[^/]+\/pack\.mcmeta$/.test(e.name));
    add("block", nested ? "pack.mcmeta is inside a folder. Zip the contents of the folder, not the folder itself" : "There is no pack.mcmeta at the top level", nested?.name);
  } else {
    try {
      const j = JSON.parse(text(await readEntry(src, meta, 512 * 1024)).replace(/^\uFEFF/, "")) as { pack?: unknown };
      if (!j.pack) add("block", "pack.mcmeta has no \"pack\" section");
    } catch { add("block", "pack.mcmeta isn't valid JSON"); }
  }
  const root = type === "resourcepack" ? "assets/" : "data/";
  if (!entries.some((e) => e.name.startsWith(root) || /^[^/]+\/(assets|data)\//.test(e.name))) add("block", `There is no ${root} folder`);
  for (const e of entries) {
    if (PROGRAMS.test(e.name) || /\.(class|jar)$/i.test(e.name)) add("block", "Has a program inside, which a pack never needs", e.name);
    else if (/\.(zip|rar|7z)$/i.test(e.name)) add("review", "Has another archive inside", e.name);
  }
}

export const scanBytes = (type: ProjectType, data: Uint8Array, getLibrary?: GetLibrary) => scanFile(type, memorySource(data), getLibrary);
