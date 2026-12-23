// Finding things while you type: under every search box, and in the window that opens with Ctrl K or the slash key.
import { $, $$, el, icon, store } from "./dom.js";
import { visit, warm } from "./nav.js";

const known = new Map(); // what was typed -> projects
async function look(q, signal) {
  const k = q.toLowerCase();
  if (known.has(k)) return known.get(k);
  const r = await fetch(`/api/v1/search?limit=7&q=${encodeURIComponent(q)}`, { signal });
  if (!r.ok) throw new Error();
  const { projects } = await r.json();
  known.set(k, projects);
  if (known.size > 80) known.delete(known.keys().next().value);
  return projects;
}
/** What we already have that still fits, to show while the real answer is on its way. */
function guess(q) {
  const k = q.toLowerCase();
  for (let n = k.length - 1; n > 0; n--) { const l = known.get(k.slice(0, n)); if (l) return l.filter((p) => p.title.toLowerCase().includes(k)); }
  return [];
}
const hit = (p, i, id) => (document.getElementById(`i-${p.type}`) || p.icon || spare(), el("a", { href: new URL(p.url).pathname, id: `${id}-${i}`, role: "option", "aria-selected": "false", tabindex: "-1", "data-project": "" },
  p.icon ? el("img.pic.pic-s", { src: new URL(p.icon).pathname, alt: "", width: "40", height: "40" }) : el("span.pic.pic-s.pic-blank.tone-1", {}, icon(p.type)), el("b", {}, p.title), el("small", {}, p.summary)));

function results(input, box, extra = () => []) {
  let sel = -1, timer, abort;
  const opts = () => $$("[role=option]", box);
  const pick = (i) => { const o = opts(); if (!o.length) return; sel = (i + o.length) % o.length; o.forEach((x, n) => x.setAttribute("aria-selected", String(n === sel))); input.setAttribute("aria-activedescendant", o[sel].id); o[sel].scrollIntoView({ block: "nearest" }); if (o[sel].href) warm(new URL(o[sel].href).pathname); };
  const open = (on) => { box.hidden = !on; input.setAttribute("aria-expanded", String(on)); if (!on) { sel = -1; input.removeAttribute("aria-activedescendant"); } };
  const draw = (list, q, waiting) => {
    const rows = [...extra(q), ...list.map((p, i) => hit(p, i, box.id))];
    if (waiting && list.length < 3) for (let i = list.length; i < 3; i++) rows.push(el("div.ghost-hit", {}, el("span.pic.pic-s.bone"), el("span.bone"), el("span.bone")));
    if (!rows.length && q.length > 1) rows.push(el("p", {}, `Nothing called "${q}". Press Enter to search the descriptions too.`));
    box.replaceChildren(...rows);
    sel = -1;
    open(rows.length > 0);
  };
  const load = async () => {
    const q = input.value.trim();
    abort?.abort();
    if (q.length < 2) return draw([], q);
    if (!known.has(q.toLowerCase())) draw(guess(q), q, true);
    abort = new AbortController();
    try { const l = await look(q, abort.signal); if (input.value.trim() === q) draw(l, q); } catch (e) { if (e.name !== "AbortError") { box.replaceChildren(el("p", {}, "Search didn't answer. Press Enter to try the full page.")); open(true); } }
  };
  input.addEventListener("input", () => { clearTimeout(timer); const q = input.value.trim(); if (known.has(q.toLowerCase())) load(); else { if (q.length > 1) draw(guess(q), q, true); timer = setTimeout(load, 90); } });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !box.hidden && !input.closest("dialog")) { e.preventDefault(); open(false); }
    else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !box.hidden) { e.preventDefault(); pick(e.key === "ArrowDown" ? sel + 1 : sel < 0 ? -1 : sel - 1); }
    else if (e.key === "Enter" && sel >= 0) { e.preventDefault(); e.stopPropagation(); opts()[sel].click(); open(false); }
  });
  return { load, open };
}

export function suggests(root) {
  for (const wrap of $$("[data-suggest]:not(.ready)", root)) {
    wrap.classList.add("ready");
    const input = $("input", wrap), r = results(input, $(".suggest", wrap));
    wrap.addEventListener("focusout", (e) => { if (!wrap.contains(e.relatedTarget)) setTimeout(() => r.open(false), 150); });
    input.addEventListener("focus", () => { if (input.value.trim().length > 1) r.load(); });
  }
}

const PLACES = [["Plugins", "/plugins", "plugin"], ["Mods", "/mods", "mod"], ["Resource packs", "/resource-packs", "resourcepack"], ["Datapacks", "/datapacks", "datapack"], ["Shaders", "/shaders", "shader"], ["Modpacks", "/modpacks", "modpack"], ["Trending this week", "/search?sort=trending", "trending"], ["Check your server for updates", "/check", "shield"], ["Connect your AI", "/connect", "link"], ["API", "/api", "code"], ["Rules", "/rules", "shield"]];
const MINE = [["New project", "/new", "plus"], ["Your projects", "/manage", "chart"], ["Your lists", "/lists", "save"], ["Following", "/following", "heart"], ["Notifications", "/notifications", "bell"], ["Settings", "/settings", "gear"], ["Your organizations", "/settings/orgs", "team"]];

export function palette() {
  if ($("dialog.palette")) return;
  const box = el("div.suggest", { id: "pal-list", role: "listbox", "aria-label": "Results" });
  const input = el("input", { id: "pal", type: "search", placeholder: "Find a project or a page", autocomplete: "off", role: "combobox", "aria-expanded": "true", "aria-controls": "pal-list", "aria-label": "Find a project or a page" });
  const d = el("dialog.palette", { "aria-label": "Search" }, el("form", { method: "dialog", onsubmit: (e) => { e.preventDefault(); const q = input.value.trim(); d.close(); visit(`/search${q ? `?q=${encodeURIComponent(q)}` : ""}`); } }, icon("search"), input, el("kbd", {}, "Esc")), box);
  const places = (q) => {
    const all = [...(document.body.dataset.user ? MINE : []), ...PLACES], k = q.toLowerCase(), list = q ? all.filter((p) => p[0].toLowerCase().includes(k)).slice(0, 3) : [];
    const row = ([t, href, ic], i) => el("a.place", { href, id: `pal-p${i}`, role: "option", "aria-selected": "false", tabindex: "-1" }, icon(ic), el("b", {}, t));
    if (q) return list.map(row);
    const seen = store.get("seen") ?? [];
    return [...(seen.length ? [el("p.pop-title", {}, "Seen lately"), ...seen.slice(0, 5).map((p, i) => hit(p, `s${i}`, "pal"))] : []), el("p.pop-title", {}, "Go to"), ...all.map(row)];
  };
  d.addEventListener("close", () => d.remove());
  d.addEventListener("click", (e) => { if (e.target === d || e.target.closest("a")) d.close(); });
  document.body.append(d);
  for (const n of ["plus", "chart", "save", "heart", "bell", "gear", "trending", "link", "code", "shield", "plugin", "mod", "resourcepack", "datapack", "shader", "modpack"]) if (!document.getElementById(`i-${n}`)) d.dataset.missing = "";
  if (d.dataset.missing !== undefined) spare();
  d.showModal();
  const r = results(input, box, places);
  r.load();
  input.focus();
}
/** Icons this page didn't come with. They're in the menu of every page that has one. */
let extra;
async function spare() {
  extra ??= fetch("/icons.svg").then((r) => r.text()).catch(() => "<svg/>");
  const doc = new DOMParser().parseFromString(await extra, "image/svg+xml"), have = $("#icons");
  for (const s of doc.querySelectorAll("symbol")) if (!document.getElementById(s.id)) have.append(document.adoptNode(s));
}

/** Remembers the last projects you opened, on this device only. */
export function seen() {
  const h = $(".project-band h1"), at = location.pathname;
  if (!h || !/^\/(plugin|mod|resourcepack|datapack|shader|modpack)\/[^/]+$/.test(at)) return;
  const img = $(".project-head img.pic"), p = { url: location.origin + at, title: h.textContent, summary: $(".project-head .lead-sum")?.textContent ?? "", icon: img?.src ?? null, type: at.split("/")[1] };
  store.set("seen", [p, ...(store.get("seen") ?? []).filter((x) => x.url !== p.url)].slice(0, 8));
}
