// "What's outdated on your server?" Reads the files here, in the browser, and only looks up their fingerprints.
import { $, $$, el, icon, toast } from "./dom.js";
import { about } from "./zip.js";

const HELD = 400, hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const parts = (l, n) => Array.from({ length: Math.ceil(l.length / n) }, (_, i) => l.slice(i * n, i * n + n));

/** The jars right inside a dropped folder. A server keeps old and unpacked copies further down, and those don't run. */
async function dropped(items) {
  const out = [], file = (e) => new Promise((ok, no) => e.file(ok, no));
  const inside = async (d) => { const r = d.createReader(), all = []; for (;;) { const l = await new Promise((ok, no) => r.readEntries(ok, no)); if (!l.length) return all; all.push(...l); } };
  // Entries have to be taken before the first wait, or the browser empties the list.
  for (const e of [...items].map((i) => i.webkitGetAsEntry?.()).filter(Boolean)) {
    if (e.isFile) { out.push(await file(e)); continue; }
    const list = await inside(e), own = list.find((x) => x.isDirectory && /^(plugins|mods)$/.test(x.name));
    // A whole server folder: go to the one that counts.
    for (const x of !list.some((x) => x.isFile && /\.jar$/i.test(x.name)) && own ? await inside(own) : list) if (x.isFile) out.push(await file(x));
  }
  return out;
}

const ask = async (url, body) => { const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }); if (!r.ok) throw new Error(String(r.status)); return r.json(); };
async function onFetch(files, loaders, game) {
  for (const part of parts(files, 200)) {
    const hashes = part.map((f) => f.sha1), [any, fits] = await Promise.all([ask("/api/v1/updates", { hashes }), ask("/api/v1/updates", { hashes, loaders, game_versions: [game] })]);
    for (const f of part) if (any[f.sha1]) f.found = { at: "Fetch", next: fits[f.sha1] && { number: fits[f.sha1].number, url: `/plugin/${fits[f.sha1].project_id}`, same: fits[f.sha1].file?.sha1 === f.sha1 } };
  }
}
async function onModrinth(files, loaders, game) {
  for (const part of parts(files, 200)) {
    const q = { hashes: part.map((f) => f.sha1), algorithm: "sha1" }, api = "https://api.modrinth.com/v2/version_files";
    const [any, fits] = await Promise.all([ask(api, q), ask(`${api}/update`, { ...q, loaders, game_versions: [game] })]);
    for (const f of part) {
      const now = any[f.sha1], next = fits[f.sha1];
      if (now) f.found = { at: "Modrinth", number: now.version_number, next: next && { number: next.version_number, url: `https://modrinth.com/project/${encodeURIComponent(next.project_id)}/version/${encodeURIComponent(next.id)}`, same: next.id === now.id || next.files.some((x) => x.hashes.sha1 === f.sha1) } };
    }
  }
}

const many = (n, one, more) => `${n} ${n === 1 ? one : more}`;
function draw(out, files, { game, failed }) {
  const old = files.filter((f) => f.found?.next && !f.found.next.same), fine = files.filter((f) => f.found?.next?.same), stuck = files.filter((f) => f.found && !f.found.next), odd = files.filter((f) => !f.found);
  const row = (f, text, end) => el("li", {}, el("div", {}, el("strong", {}, f.title), el("p.muted", {}, text)), end);
  const have = (f) => (f.found?.number ?? f.number ? `You have ${f.found?.number ?? f.number}. ` : "");
  const set = (title, list, make) => list.length > 0 && el("section", {}, el("h2", {}, title), el("ul.plain", {}, list.map(make)));
  out.replaceChildren(...[
    el("p.check-sum", {}, el("b", {}, old.length ? many(old.length, "file has a newer version", "files have a newer version") : fine.length ? "Nothing here is outdated" : "We don't know these files"), ` out of ${many(files.length, "file", "files")}.`),
    failed.length > 0 && el("p.notice.notice-bad", { role: "alert" }, `${failed.join(" and ")} didn't answer, so this list isn't complete. Try again in a moment.`),
    set("Newer version out", old, (f) => row(f, `${have(f)}${f.found.next.number} is out for ${game}.`, el("a.btn.primary", f.found.at === "Fetch" ? { href: f.found.next.url } : { href: f.found.next.url, target: "_blank", rel: "noopener" }, f.found.at === "Fetch" ? "Get it" : "Get it on Modrinth"))),
    set(`Nothing for ${game}`, stuck, (f) => row(f, `${have(f)}Its author hasn't put out a version for ${game} on ${f.found.at}. It may still work.`)),
    set("Not found", odd, (f) => row(f, `${have(f)}Its author may publish it somewhere else, or you built it yourself.`, el("a.btn", { href: `/search?q=${encodeURIComponent(f.title)}` }, "Search by name"))),
    set("Up to date", fine, (f) => row(f, `${f.found.next.number}, from ${f.found.at}.`, icon("check"))),
  ].filter(Boolean));
  if (out.getBoundingClientRect().top > innerHeight * 0.6) out.scrollIntoView({ block: "start", behavior: "smooth" });
}

export function checker(root) {
  const box = $("[data-check-drop]", root), out = $("[data-check-out]", root), text = $("span", box), before = text.textContent;
  let held = [], turn = 0;
  const look = async () => {
    if (!held.length) return;
    const mine = ++turn, loaders = $("#runs", root).value.split(","), game = $("#game", root).value, failed = [];
    for (const f of held) f.found = null;
    out.setAttribute("aria-busy", "true");
    text.textContent = "Looking them up";
    await onFetch(held, loaders, game).catch(() => failed.push("Fetch"));
    const rest = held.filter((f) => !f.found);
    if (rest.length && $("[name=modrinth]", root).checked) await onModrinth(rest, loaders, game).catch(() => failed.push("Modrinth"));
    if (mine !== turn) return;
    out.removeAttribute("aria-busy");
    text.textContent = before;
    draw(out, held, { game, failed });
  };
  const take = async (list) => {
    const jars = list.filter((f) => /\.jar$/i.test(f.name)).slice(0, HELD), mine = ++turn;
    if (!jars.length) { toast("There are no .jar files in there. Pick the plugins or mods folder itself.", true); return; }
    box.classList.add("has");
    const read = [];
    for (const [n, f] of jars.entries()) {
      if (mine !== turn) return;
      text.textContent = `Reading ${n + 1} of ${jars.length}`;
      try { const [sha1, a] = [hex(await crypto.subtle.digest("SHA-1", await f.arrayBuffer())), await about(f).catch(() => ({}))]; read.push({ sha1, number: a.number, title: a.name || f.name.replace(/\.jar$/i, "") }); } catch { /* a file that went away or can't be opened */ }
    }
    held = read.sort((a, b) => a.title.localeCompare(b.title));
    if (!held.length) { text.textContent = before; toast("Your browser couldn't open those files.", true); return; }
    await look();
  };
  for (const [k, on] of [["dragover", true], ["dragleave", false], ["drop", false]]) box.addEventListener(k, (e) => { e.preventDefault(); box.classList.toggle("over", on); });
  box.addEventListener("drop", (e) => { dropped(e.dataTransfer.items).then(take, () => toast("Your browser couldn't open that folder. Use the button instead.", true)); });
  // Missing the box by a bit shouldn't make the browser open the file.
  root.querySelector(".checker").addEventListener("dragover", (e) => e.preventDefault());
  root.querySelector(".checker").addEventListener("drop", (e) => e.preventDefault());
  for (const b of $$("[data-check-pick]", root)) {
    const folder = b.dataset.checkPick === "folder", input = el("input", { type: "file", multiple: true, hidden: true, "aria-hidden": "true", tabindex: "-1" });
    if (folder) input.setAttribute("webkitdirectory", ""); else input.accept = ".jar";
    b.after(input);
    b.addEventListener("click", () => input.click());
    input.addEventListener("change", () => {
      const all = [...input.files], depth = (f) => (f.webkitRelativePath || f.name).split("/").length;
      const top = all.filter((f) => depth(f) <= 2 && /\.jar$/i.test(f.name)), own = all.filter((f) => /^[^/]+\/(plugins|mods)\/[^/]+\.jar$/i.test(f.webkitRelativePath));
      take(folder && own.length ? own : top);
      input.value = "";
    });
  }
  root.querySelector(".checker").addEventListener("change", (e) => { if (e.target.matches("select, [name=modrinth]")) look(); });
}
