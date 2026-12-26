// Moves between pages without reloading. A page is fetched as soon as you point at its link, so it's usually here before
// you click. When it isn't, a skeleton in the shape of that page appears at once, with what the link already told us.
import { $, $$, calm, el, toast } from "./dom.js";

const got = new Map(); // address -> { at, page: Promise<{ url, html, status }> }
const KEEP = 30_000;
let mount = () => {}, run = 0;

// The server check may ask Modrinth, and that permission only comes with a page that is loaded the ordinary way.
const plain = (u) => u.origin === location.origin && !/^\/(dl|media|api\/v1|upload|badge|login|signup|recover|forgot|mail|authorize|img|check)(\/|$)/.test(u.pathname) && !/\.(xml|json|txt)$/.test(u.pathname);
const linkOf = (e) => {
  const a = e.target.closest?.("a[href]");
  if (!a || a.target || a.hasAttribute("download") || a.closest("[data-hard]") || a.dataset.shot) return null;
  const u = new URL(a.href);
  return plain(u) ? { a, u } : null;
};

async function fetchPage(url) {
  const r = await fetch(url, { headers: { Accept: "text/html" } });
  return { url: r.url, html: await r.text(), status: r.status };
}
export function warm(url) {
  const hit = got.get(url);
  if (hit && Date.now() - hit.at < KEEP) return hit.page;
  const page = fetchPage(url);
  page.catch(() => got.delete(url));
  got.set(url, { at: Date.now(), page });
  if (got.size > 40) got.delete(got.keys().next().value);
  return page;
}
/** After a change, nothing fetched before it can be trusted. */
export const forget = () => got.clear();

// ---------------------------------------------------------------- skeletons

const bone = (w, h = "1em", more = "") => el("span.bone", { style: undefined, "data-w": w, "data-h": h, class: `bone ${more}` });
const size = (root) => { for (const b of $$(".bone", root)) { b.style.width = b.dataset.w; b.style.height = b.dataset.h; } return root; };
// The waiting rows take the shape the person picked, cards or the list.
const cards = (n = 12, list = /(^|; )view=list/.test(document.cookie)) => el(list ? "ul.rows" : "ul.rows.cards", { "aria-hidden": "true" }, Array.from({ length: n }, (_, i) => el("li.row.ghost", {}, el("span.art.bone"), el("span.pic.pic-m.bone"), el("div.row-main", {}, el("h3", {}, bone(`${50 + (i * 17) % 40}%`)), el("p.by", {}, bone("6rem")), el("p.sum", {}, bone("100%"), bone("92%"), bone("60%"))), el("div.row-end", {}, bone("100%", "1.25em")))));
const lines = (list) => list.map((w) => el("p", {}, bone(w)));

function skeleton(u, a) {
  if (a?.hasAttribute("data-tab")) return null; // the slot moves at once, the page under it follows
  const [first, slug] = u.pathname.split("/").filter(Boolean);
  if (slug && /^(plugin|mod|resourcepack|datapack|shader|modpack)$/.test(first)) {
    // The card you pressed already has the name, the summary and the picture.
    const from = a?.closest(".row, .lead-main, .mini, .needs li, .chest li") ?? $(".project-band");
    const pic = from?.querySelector(".pic")?.cloneNode(true), art = from?.querySelector(".art")?.cloneNode(true), title = a?.dataset.name ? a.dataset.name : a?.textContent && a.hasAttribute("data-project") && a.textContent !== "Read about it" ? a.textContent : from?.querySelector("h2, h3")?.textContent;
    if (pic) { pic.className = pic.className.replace(/pic-(s|m|l)\b/, "pic-xl"); pic.removeAttribute("loading"); }
    return el("div.waiting", { "aria-hidden": "true" },
      el("div.project-band", {}, art ?? null, el("div.wrap.project-head", {}, pic ?? el("span.pic.pic-xl.bone"),
        el("div.project-name", {}, el("h1", {}, title || bone("14rem")), el("p.by", {}, from?.querySelector(".by")?.textContent || bone("7rem")), el("p.lead-sum", {}, from?.querySelector(".sum, .lead-sum")?.textContent || a?.dataset.about || bone("80%")), el("div.tags", {}, bone("5rem", "1.8em"), bone("4rem", "1.8em"))),
        el("div.project-actions", {}, bone("100%", "4.5rem"), bone("100%", "2.75rem")))),
      el("nav.wrap.tabs", {}, el("div.hotbar", {}, ["About", "Versions", "Changes"].map((t, i) => el("a", i ? {} : { "aria-current": "page" }, el("span", {}, t))))),
      el("div.wrap.project-body", {}, el("div.paper", {}, el("h2", {}, bone("40%")), lines(["100%", "94%", "97%", "60%"]), el("h2", {}, bone("30%")), lines(["96%", "88%", "45%"])), el("aside.facts", {}, lines(["50%", "90%", "40%", "80%", "60%"]))));
  }
  if (/^(plugins|mods|resource-packs|datapacks|shaders|modpacks|search)$/.test(first ?? "")) {
    // Same kind of page: the filters stay where they are, only the results are redrawn.
    if ($("[data-results]") && u.pathname === location.pathname) { const r = $("[data-results] [data-rows], [data-results] .empty"); if (r) { r.replaceWith(size(cards(r.children.length > 3 ? Math.min(r.children.length, 24) : 9))); return "partly"; } }
    return el("div.waiting", { "aria-hidden": "true" }, el("div.page-head", {}, el("div.wrap", {}, el("div", {}, el("h1", {}, a?.textContent?.length < 30 && a.closest("nav") ? a.textContent.trim() : bone("12rem")), el("p", {}, bone("60%"))))),
      el("div.wrap.discover", {}, el("div.filters", {}, lines(["60%", "80%", "70%", "75%", "65%", "80%", "60%", "72%"])), el("section", {}, bone("100%", "3.6rem"), el("div.listhead", {}, bone("7rem"), bone("14rem", "2.75rem")), cards())));
  }
  if (!first) return el("div.waiting", { "aria-hidden": "true" }, el("section.hero", {}, el("div.wrap.hero-in", {}, el("div.hero-copy", {}, el("h1", {}, "What should we fetch?")), el("div.chest", {}, el("p.chest-name", {}, el("b", {}, "Chest")), el("ul.slots", {}, Array.from({ length: 24 }, () => el("li", {}, el("span.slot"))))))), el("div.wrap.band", {}, cards(4, false)));
  return el("div.waiting", { "aria-hidden": "true" }, el("div.wrap.band", {}, el("h1", {}, a?.textContent?.trim().length < 40 ? a.textContent.trim() : bone("16rem")), lines(["70%", "64%", "68%", "40%"]), cards(4)));
}

// ---------------------------------------------------------------- changing the page

function put(html, url, { scroll, tab } = {}) {
  const doc = new DOMParser().parseFromString(html, "text/html"), main = $("#main", doc);
  const same = (s, k) => $(s, doc)?.getAttribute(k) === $(s)?.getAttribute(k);
  // A new release of the site, or something that isn't one of our pages: load it the ordinary way.
  if (!main || !same('script[type="module"]', "src") || !same('link[rel="stylesheet"]', "href") || $('script[src*="turnstile"]', doc) || ($("script[data-website-id]", doc) && !$("script[data-website-id]"))) { location.assign(url); return; }
  const change = () => {
    const typed = document.activeElement?.id === "tq" ? $("#tq") : null, text = typed?.value;
    document.title = doc.title;
    document.body.className = doc.body.className;
    const user = doc.body.dataset.user;
    if (user) document.body.dataset.user = user; else delete document.body.dataset.user;
    for (const s of ["header.top", "#nav", "#icons", "#main"]) { const a = $(s), b = $(s, doc); if (a && b) a.replaceWith(document.adoptNode(b)); }
    mount(document);
    if (typed && $("#tq")) { $("#tq").value = text; }
    const at = new URL(url).hash;
    if (typeof scroll === "number") scrollTo({ top: scroll, behavior: "instant" });
    else if (at.length > 1 && document.getElementById(at.slice(1))) document.getElementById(at.slice(1)).scrollIntoView();
    else if (tab) { const t = $(".tabs"); if (t && scrollY > t.offsetTop) scrollTo({ top: t.offsetTop - 72, behavior: "instant" }); }
    else scrollTo({ top: 0, behavior: "instant" });
  };
  if (tab && document.startViewTransition && !calm.matches) document.startViewTransition(change); else change();
}

const here = () => location.pathname + location.search;
const remember = () => history.replaceState({ ...history.state, y: scrollY }, "");

export async function visit(to, { a, replace, back, scroll, tab } = {}) {
  const url = new URL(to, location.href), mine = ++run, key = url.pathname + url.search;
  const page = warm(key);
  document.documentElement.classList.add("loading");
  a?.setAttribute("aria-busy", "true");
  if (!back) remember();
  const main = $("#main"), before = main && [...main.childNodes];
  let shown = false;
  const wait = setTimeout(() => {
    if (mine !== run) return;
    const s = skeleton(url, a);
    if (!s) return;
    if (s !== "partly") { main.replaceChildren(size(s)); if (!back) scrollTo({ top: 0, behavior: "instant" }); for (const l of $$(".top-nav a")) l.toggleAttribute("aria-current", l.pathname === url.pathname); document.body.classList.toggle("is-home", url.pathname === "/"); }
    shown = true;
  }, 40);
  try {
    const r = await page;
    clearTimeout(wait);
    if (mine !== run) return;
    const end = new URL(r.url);
    if (!end.hash) end.hash = url.hash;
    if (!plain(end)) { location.assign(end); return; }
    if (!back) history[replace || end.href === location.href ? "replaceState" : "pushState"]({ y: 0 }, "", end);
    put(r.html, end.href, { scroll, tab });
    if (!back && typeof scroll !== "number") $("#main")?.focus({ preventScroll: true });
  } catch {
    clearTimeout(wait);
    if (mine !== run) return;
    if (shown) main.replaceChildren(...before);
    toast("You seem to be offline. Try that again in a moment.", true);
  } finally { if (mine === run) document.documentElement.classList.remove("loading"); a?.removeAttribute("aria-busy"); }
}

/** Shows a page that came back from a form. */
export function show(r, keepAddress) {
  forget();
  const end = new URL(r.url), same = keepAddress || end.pathname === location.pathname;
  const y = scrollY;
  const m = end.searchParams.has("m");
  end.searchParams.delete("m");
  if (!plain(end)) return location.assign(r.url);
  if (!keepAddress) { remember(); history[same ? "replaceState" : "pushState"]({ y: same ? y : 0 }, "", end); }
  put(r.html, keepAddress ? location.href : end.href, same ? { scroll: y } : {});
  $("[data-see]")?.scrollIntoView({ block: "center" }); // what the form was for: a new key, a QR code
  return m;
}
/** The same page again, with what's new on it. */
export const refresh = () => { forget(); return visit(here(), { replace: true, back: true, scroll: scrollY }); };

export function start(onPage) {
  mount = onPage;
  history.scrollRestoration = "manual";
  if (history.state?.y) scrollTo(0, history.state.y);
  addEventListener("click", (e) => {
    if (e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const l = linkOf(e);
    if (!l) return;
    if (l.u.hash && l.u.pathname + l.u.search === here()) return; // a jump inside this page
    e.preventDefault();
    for (const d of $$("dialog[open]")) d.close();
    visit(l.u, { a: l.a, tab: l.a.hasAttribute("data-tab") });
  });
  let hover;
  addEventListener("pointerover", (e) => { clearTimeout(hover); if (e.pointerType === "touch" || navigator.connection?.saveData) return; const l = linkOf(e); if (l) hover = setTimeout(() => warm(l.u.pathname + l.u.search), 45); }, { passive: true });
  addEventListener("pointerdown", (e) => { const l = e.button === 0 && linkOf(e); if (l) warm(l.u.pathname + l.u.search); }, { passive: true });
  addEventListener("focusin", (e) => { const l = e.target.matches?.(":focus-visible") && linkOf(e); if (l) warm(l.u.pathname + l.u.search); });
  addEventListener("popstate", (e) => { if (here() === lastHere && location.hash) return; lastHere = here(); visit(location.href, { back: true, scroll: e.state?.y ?? 0 }); });
  addEventListener("pagehide", remember);
}
let lastHere = here();
const push = history.pushState.bind(history), swap = history.replaceState.bind(history);
history.pushState = (...x) => { push(...x); lastHere = here(); };
history.replaceState = (...x) => { swap(...x); lastHere = here(); };
