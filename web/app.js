// Starts everything. The site works without this file too, only slower and plainer.
import { $, $$, cookie, el, icon, toast } from "./dom.js";
import { busy, check, clearErrors, forms, send } from "./forms.js";
import { forget, refresh, start, visit } from "./nav.js";
import { closePick, picks } from "./pick.js";
import { chest } from "./chest.js";
import { palette, seen, suggests } from "./search.js";

/** Runs for the first page and again for each one after it. */
function page(root) {
  closePick();
  picks(root);
  forms(root);
  suggests(root);
  uploads(root);
  versionForm(root);
  editors(root);
  games(root);
  downloads(root);
  versionFilter(root);
  versionFinder(root);
  gallery(root);
  tryApi(root);
  bulk(root);
  // On a phone the admin sidebar is a row you scroll, so the page you're on is brought into it.
  const here = $(".admin-side [aria-current]", root);
  if (here && matchMedia("(max-width: 62rem)").matches) here.scrollIntoView({ inline: "center", block: "nearest" });
  if ($("[data-check]", root)) import("./check.js").then((m) => { if ($("[data-check]")) m.checker($("#main")); }).catch(() => toast("Part of this page didn't load. Reload it.", true));
  seen();
  const flash = $("[data-flash]", root);
  if (flash) { toast(flash.textContent.trim()); flash.remove(); const u = new URL(location.href); if (u.searchParams.has("m")) { u.searchParams.delete("m"); history.replaceState(history.state, "", u); } }
  const narrow = $(".filters", root);
  // The filters start closed, so a phone doesn't jump when the page loads. A wide screen shows them anyway, and older browsers that can't are opened here.
  if (narrow && !matchMedia("(max-width: 58rem)").matches && !CSS.supports("selector(::details-content)")) narrow.open = true;
  clearTimeout(page.poll);
  if ($("[data-poll]", root)) page.poll = setTimeout(refresh, Number($("[data-poll]", root).dataset.poll) * 1000);
  chest(root);
  find(root);
  for (const i of $$("img.pic, .gallery img, .thumbs img", root)) if (!i.complete) { i.classList.add("loading-img"); const ok = () => i.classList.remove("loading-img"); i.addEventListener("load", ok, { once: true }); i.addEventListener("error", ok, { once: true }); }
}

/** Umami asks this before it counts anything. Pages only you can see are none of its business. */
const PRIVATE = /^\/(manage|settings|org|moderation|notifications|following|lists?|import|new|save|authorize|login|signup|recover|forgot|mail)(\/|$)/, path = (u) => { try { return new URL(u, location.origin).pathname; } catch { return ""; } };
globalThis.countable = (type, p) => (!p || PRIVATE.test(path(p.url)) ? null : PRIVATE.test(path(p.referrer)) ? { ...p, referrer: "" } : p);

// ---------------------------------------------------------------- things that work the same everywhere

addEventListener("click", async (e) => {
  const t = e.target.closest?.("[data-theme-toggle], [data-copy], [data-dialog], [data-view], [data-palette], [data-reveal], [data-all], [data-older], [data-step], [data-dl]") ?? null;
  for (const m of $$("details.menu[open]")) if (!m.contains(e.target) || e.target.closest("a")) m.open = false;
  if (e.target.matches?.("dialog[open]") && !e.target.matches(".palette")) { const r = e.target.getBoundingClientRect(); if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) e.target.close(); }
  if (!t) return;
  const d = t.dataset;
  if (d.themeToggle !== undefined) {
    const h = document.documentElement, dark = h.dataset.theme ? h.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
    h.dataset.theme = dark ? "light" : "dark";
    cookie("theme", h.dataset.theme);
  } else if (d.copy !== undefined) {
    const s = $("span", t), old = (t.dataset.was ??= s.textContent);
    try { await navigator.clipboard.writeText(d.copy); s.textContent = "Copied"; t.classList.add("done"); if (t.matches(".idcopy")) toast("Copied."); } catch { s.textContent = "Select it by hand"; }
    setTimeout(() => { s.textContent = old; t.classList.remove("done"); }, 1600);
  } else if (d.dialog) document.getElementById(d.dialog)?.showModal();
  else if (d.view) { $("[data-rows]")?.classList.toggle("cards", d.view === "cards"); for (const o of $$("[data-view]")) o.setAttribute("aria-pressed", String(o === t)); cookie("view", d.view); }
  else if (d.palette !== undefined) palette();
  else if (d.reveal) { const i = document.getElementById(d.reveal), on = i.type === "password"; i.type = on ? "text" : "password"; t.textContent = on ? "Hide" : "Show"; t.setAttribute("aria-pressed", String(on)); }
  else if (d.dl !== undefined) { toast("Your download is starting."); globalThis.umami?.track("download", { file: decodeURIComponent(t.pathname.split("/").pop()) }); }
});
addEventListener("keydown", (e) => {
  const typing = e.target.matches?.("input, textarea, select, [contenteditable]");
  if ((e.key === "k" && (e.metaKey || e.ctrlKey)) || (e.key === "/" && !typing && !e.metaKey && !e.ctrlKey)) { e.preventDefault(); palette(); }
  if (e.key === "Escape") for (const m of $$("details.menu[open]")) { m.open = false; $("summary", m).focus(); }
  // Chips and cards that are really checkboxes answer to Enter as well as Space.
  if (e.key === "Enter" && e.target.matches?.("input[type=checkbox], input[type=radio]") && !e.target.closest("[data-filters]")) { e.preventDefault(); e.target.click(); }
});
/** Settings: colors and lists change on the spot, and are remembered on this device. */
addEventListener("change", (e) => {
  const k = e.target.dataset?.set, v = e.target.value;
  if (!k) return;
  if (k === "theme") { if (v === "auto") delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = v; }
  cookie(k, v);
  forget();
});
/** A choice that saves itself. */
addEventListener("change", (e) => { if (e.target.dataset?.now !== undefined) e.target.form.requestSubmit(); });
/** Filters apply as soon as one changes. */
addEventListener("change", (e) => {
  const f = e.target.closest?.("[data-filters]");
  if (!f || !e.target.name || e.target.name === "q") return;
  // A category is either wanted or hidden, never both.
  if ((e.target.name === "c" || e.target.name === "nc") && e.target.checked) { const other = f.querySelector(`[name="${e.target.name === "c" ? "nc" : "c"}"][value="${CSS.escape(e.target.value)}"]`); if (other) other.checked = false; }
  // Categories and loaders belong to one type, so a new type starts without them.
  if (e.target.name === "type") for (const x of f.querySelectorAll('[name="c"], [name="nc"], [name="l"], [name="side"]')) x.checked = x.name === "side" && x.value === "";
  f.requestSubmit();
});

// ---------------------------------------------------------------- sending files

function put(url, file, onProgress) {
  return new Promise((ok, no) => {
    const x = new XMLHttpRequest();
    x.open("PUT", `${url}?name=${encodeURIComponent(file.name)}`);
    x.setRequestHeader("Accept", "application/json");
    x.setRequestHeader("Content-Type", "application/octet-stream");
    x.upload.onprogress = (e) => e.lengthComputable && onProgress(Math.round((e.loaded / e.total) * 100));
    x.onload = () => { let r = {}; try { r = JSON.parse(x.responseText); } catch { /* not ours */ } if (x.status < 300) ok(r); else no(new Error(r.error ?? "The upload didn't work. Try again.")); };
    x.onerror = () => no(new Error("The connection dropped. Try again."));
    x.send(file);
  });
}
const over = (box) => { for (const [k, on] of [["dragover", true], ["dragleave", false], ["drop", false]]) box.addEventListener(k, () => box.classList.toggle("over", on)); };

function uploads(root) {
  for (const box of $$("[data-upload]", root)) {
    const label = $("span:last-of-type", box), text = label.textContent, input = el("input", { type: "file", accept: box.dataset.accept, "aria-label": text });
    box.append(input);
    over(box);
    input.addEventListener("change", async () => {
      const file = input.files[0];
      if (!file) return;
      box.classList.remove("fail");
      // The picture you chose shows up before it's sent.
      const pic = $(".pic", box), url = file.type.startsWith("image/") && URL.createObjectURL(file);
      if (url && pic) pic.replaceWith(el("img", { class: pic.className.replace(/pic-blank|tone-\d/g, ""), src: url, alt: "", width: "120", height: "120" }));
      const bar = el("span.bar-in", {}, el("i"));
      box.append(bar);
      try { await put(box.dataset.upload, file, (p) => { label.textContent = p < 100 ? `Uploading ${p}%` : "Checking the file"; bar.firstChild.style.width = `${p}%`; }); refresh(); }
      catch (e) { label.textContent = e.message; box.classList.add("fail"); bar.remove(); input.value = ""; }
    });
  }
}

function versionForm(root) {
  const f = $("[data-version-form]", root);
  if (!f) return;
  const file = $("[data-file]", f), box = file.closest(".drop"), label = $("[data-file-label]", f);
  over(box);
  file.addEventListener("change", async () => {
    const x = file.files[0];
    if (!x) return;
    label.textContent = `${x.name}, ${x.size < 1048576 ? `${Math.ceil(x.size / 1024)} KB` : `${(x.size / 1048576).toFixed(1)} MB`}`;
    box.classList.add("has");
    try {
      const a = await (await import("./zip.js")).about(x), filled = [];
      const n = f.elements.number;
      if (a.number && !n.value) { n.value = a.number.replace(/[^\w.+-]/g, "-").slice(0, 32); filled.push("version"); }
      const c = /alpha/i.test(a.number ?? "") ? "alpha" : /beta|snapshot|rc\d|pre|nightly/i.test(a.number ?? "") ? "beta" : "release";
      for (const r of $$("[name=channel]", f)) r.checked = r.value === c;
      const on = $$("[name=loaders]", f);
      if (!on.some((b) => b.checked)) { for (const b of on) b.checked = a.loaders.includes(b.value); if (a.loaders.length) filled.push("what it runs on"); }
      const g = $$("[name=game_versions]", f), i = g.findIndex((b) => b.value === a.from);
      if (i >= 0 && !g.some((b) => b.checked)) { g.slice(f.dataset.versionForm === "plugin" ? 0 : i, i + 1).forEach((b) => (b.checked = true)); filled.push("Minecraft versions"); }
      clearErrors(f);
      if (filled.length) toast(`Read the ${filled.join(", ").replace(/, ([^,]*)$/, " and $1")} from the file. Check that it's right.`);
    } catch { /* the server reads it again anyway */ }
  });
  f.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!check(f)) return;
    const btn = $("button[type=submit]", f), bar = $("[data-progress]", f), fill = $(".bar span", bar), text = $("p", bar), x = file.files[0];
    busy(btn, true);
    let made;
    try {
      made = await send(f.action, new URLSearchParams(new FormData(f)));
      if (x) { bar.hidden = false; await put(`${made.url}/file`, x, (p) => { fill.style.width = `${p}%`; text.textContent = p < 100 ? `Uploading ${p}%` : "Checking the file"; }); }
      visit(made.url);
    } catch (err) {
      if (made) { toast(`The draft is saved, but the file isn't: ${err.message}`, true); visit(made.url); return; }
      toast(err.message, true);
      busy(btn, false);
    }
  });
}

// ---------------------------------------------------------------- single pages

/** Your projects: the list gets shorter as you type. */
function find(root) {
  const input = $("[data-find]", root);
  input?.addEventListener("input", () => {
    const q = input.value.trim().toLowerCase();
    for (const s of $$(".picks", root)) { for (const r of s.children) r.hidden = !r.textContent.toLowerCase().includes(q); s.closest("section").hidden = [...s.children].every((r) => r.hidden); }
  });
}
/** Your projects: pick some, change them together. Shift picks everything in between. */
function bulk(root) {
  const form = $("#bulk", root), boxes = $$("[data-pick]", root);
  if (!form) return;
  let last = null;
  const mark = () => { const n = boxes.filter((b) => b.checked).length; $("[data-picked]", form).textContent = `${n} picked`; form.classList.toggle("open", n > 0); };
  for (const b of boxes) b.addEventListener("click", (e) => { const i = boxes.indexOf(b); if (e.shiftKey && last !== null) for (const x of boxes.slice(Math.min(i, last), Math.max(i, last) + 1)) x.checked = b.checked; last = i; mark(); });
  $("[data-pick-all]", form).addEventListener("click", () => { for (const b of boxes) b.checked = !b.closest(".row").hidden; mark(); });
  $("[data-pick-none]", form).addEventListener("click", () => { for (const b of boxes) b.checked = false; mark(); });
  mark();
}

function editors(root) {
  for (const ed of $$("[data-editor]", root)) {
    const area = $("textarea", ed), out = el("div.prose", { hidden: true });
    const mk = (t, f) => el("button", { type: "button", role: "tab", onclick: f }, t);
    const see = (on) => { out.hidden = !on; area.hidden = on; w.setAttribute("aria-selected", String(!on)); p.setAttribute("aria-selected", String(on)); };
    const wrap = (a, b = a, ph = "text") => () => { const { selectionStart: s, selectionEnd: e, value: v } = area, t = v.slice(s, e) || ph; area.focus(); if (!document.execCommand("insertText", false, a + t + b)) area.setRangeText(a + t + b, s, e, "end"); area.setSelectionRange(s + a.length, s + a.length + t.length); };
    const w = mk("Write", () => see(false)), p = mk("Preview", async () => {
      see(true);
      out.replaceChildren(...["100%", "92%", "70%"].map((x) => { const b = el("span.bone"); b.style.width = x; b.style.height = "1em"; return el("p", {}, b); }));
      const r = await fetch("/preview", { method: "POST", body: area.value, headers: { "X-Fetch": "form" } }).catch(() => null);
      if (r?.ok) out.innerHTML = await r.text(); else out.textContent = "The preview didn't load. Try again.";
      if (!out.textContent.trim() && !$("img", out)) out.textContent = "Nothing written yet.";
    });
    const tool = (label, text, f) => el("button", { type: "button", "aria-label": label, "data-tip": label, onclick: f }, text);
    ed.prepend(el("div.editor-top", {}, el("div.segments", { role: "tablist" }, w, p), el("div.editor-tools", {}, tool("Heading", "H", wrap("\n## ", "\n", "Heading")), tool("Bold", "B", wrap("**")), tool("Italic", "I", wrap("*")), tool("Code", "<>", wrap("`", "`", "code")), tool("Link", icon("link"), wrap("[", "](https://)", "words")), tool("List", icon("list"), wrap("\n- ", "\n", "item")))));
    ed.append(out);
    see(false);
    const grow = () => { area.style.height = "auto"; area.style.height = `${Math.min(area.scrollHeight + 4, innerHeight * 0.75)}px`; };
    area.addEventListener("input", grow);
    grow();
  }
}

function games(root) {
  for (const g of $$("[data-range]", root)) {
    const boxes = $$("input", g);
    let last = null;
    g.addEventListener("click", (e) => {
      if (e.target.dataset.all !== undefined) { const own = $$("input", e.target.closest(".vgroup")), on = !own.every((b) => b.checked); for (const b of own) b.checked = on; mark(); return; }
      if (e.target.dataset.older !== undefined) { for (const v of $$(".vgroup[hidden]", g)) v.hidden = false; e.target.remove(); return; }
      if (e.target.tagName !== "INPUT") return;
      const i = boxes.indexOf(e.target);
      if (e.shiftKey && last !== null) for (const b of boxes.slice(Math.min(i, last), Math.max(i, last) + 1)) b.checked = e.target.checked;
      last = i;
      mark();
    });
    const mark = () => { for (const v of $$(".vgroup", g)) { const own = $$("input", v), n = own.filter((b) => b.checked).length; $(".vall", v).setAttribute("aria-pressed", n === own.length ? "true" : n ? "mixed" : "false"); } };
    g.closest("form")?.addEventListener("change", mark);
    mark();
    if (!$(".vgroup[hidden]", g)) $("[data-older]", g)?.remove();
  }
}

/** The newest file that fits the picked version and loader. What you pick is remembered for the next project. */
function downloads(root) {
  for (const f of $$("[data-get]", root)) {
    const all = JSON.parse(f.dataset.get), out = $("[data-got]", f), first = out.cloneNode(true), word = { release: "Release", beta: "Beta", alpha: "Alpha" };
    const upd = () => {
      const g = f.elements.g?.value, l = f.elements.l?.value, fit = all.filter((v) => (!g || v.g.includes(g)) && (!l || v.l.includes(l))), v = fit.find((x) => x.c === "release") ?? fit[0];
      if (!v) return out.replaceChildren(el("div", {}, el("strong", {}, "No version fits both"), el("p", {}, "Pick another Minecraft version or loader.")));
      out.replaceChildren(...first.cloneNode(true).childNodes);
      $("strong", out).textContent = v.n; $("p", out).textContent = `${word[v.c]}, ${v.s}`; $("a", out).href = v.u;
    };
    for (const k of ["g", "l"]) { const s = f.elements[k], was = sessionStorage.getItem(`get-${k}`); if (s && was && [...s.options].some((o) => o.value === was)) { s.value = was; s.dispatchEvent(new Event("change")); } }
    f.addEventListener("change", (e) => { if (e.target.name) sessionStorage.setItem(`get-${e.target.name}`, e.target.value); upd(); });
    f.addEventListener("submit", (e) => e.preventDefault());
    upd();
  }
}

/** Typing in "Find a version" narrows the Minecraft versions under it. What was typed stays when the results change. */
let finding = { path: "", text: "" };
function versionFinder(root) {
  const input = $("[data-vfind]", root);
  if (!input) return;
  const box = input.closest("[data-versions]"), more = $(".vmore", box), none = $(".vnone", box);
  const apply = () => {
    const q = input.value.trim().toLowerCase().replace(/^v/, "");
    finding = { path: location.pathname, text: input.value };
    let shown = 0;
    for (const r of $$(".vrow", box)) { const on = !q || r.dataset.v.startsWith(q); r.hidden = !on; if (on) shown++; }
    if (more) { more.classList.toggle("finding", !!q); if (q) more.open = true; }
    none.hidden = shown > 0;
  };
  if (finding.path === location.pathname && finding.text) { input.value = finding.text; apply(); }
  input.addEventListener("input", apply);
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); const first = $$(".vrow", box).find((r) => !r.hidden); if (first) $("input", first).click(); } if (e.key === "Escape" && input.value) { e.preventDefault(); input.value = ""; apply(); } });
}

function versionFilter(root) {
  const f = $("[data-vfilter]", root);
  if (!f) return;
  const rows = $$(".versions > li", root), none = $("[data-vnone]", root);
  f.addEventListener("change", () => {
    const [g, l, c] = ["vg", "vl", "vc"].map((i) => document.getElementById(i)?.value ?? "");
    for (const r of rows) r.hidden = !((!g || r.dataset.g.split(" ").includes(g)) && (!l || r.dataset.l.split(" ").includes(l)) && (!c || r.dataset.c === c));
    none.hidden = rows.some((r) => !r.hidden);
  });
}

function gallery(root) {
  const shot = $("#shot", root);
  if (!shot) return;
  const links = $$("[data-shot]", root), img = $("img", shot);
  let at = 0;
  const see = (i) => { at = (i + links.length) % links.length; img.src = links[at].href; img.alt = $("img", links[at]).alt; new Image().src = links[(at + 1) % links.length].href; };
  links.forEach((a, i) => a.addEventListener("click", (e) => { e.preventDefault(); see(i); shot.showModal(); }));
  for (const b of $$("[data-step]", shot)) { b.hidden = links.length < 2; b.addEventListener("click", () => see(at + Number(b.dataset.step))); }
  shot.addEventListener("keydown", (e) => { if (e.key === "ArrowLeft") see(at - 1); if (e.key === "ArrowRight") see(at + 1); });
}

function tryApi(root) {
  const t = $("[data-try]", root);
  if (!t) return;
  const input = $("input", t), b = $("button", t), out = $("pre", t);
  const go = async () => {
    busy(b, true);
    out.hidden = false;
    const at = performance.now();
    try { const r = await fetch(`/api/v1/${input.value.trim().replace(/^\/*(api\/v1\/)?/, "")}`), text = await r.text(); let j = text; try { j = JSON.stringify(JSON.parse(text), null, 2); } catch { /* not JSON */ } out.textContent = `${r.status}, ${Math.round(performance.now() - at)} ms\n\n${j.slice(0, 20_000)}`; } catch { out.textContent = "That didn't go through. Try again."; }
    busy(b, false);
  };
  b.addEventListener("click", go);
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); go(); } });
}

start(page);
page(document);
document.documentElement.classList.add("js");

