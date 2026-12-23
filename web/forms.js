// Forms. They're sent in the background: the button answers at once, a mistake shows up next to its field, and what you
// typed is never lost. Things you remove disappear right away and come back if the server says no.
import { $, $$, ask, el, icon, toast } from "./dom.js";
import { forget, show, visit } from "./nav.js";

function why(f) {
  const v = f.validity, n = (x) => Number(f.getAttribute(x));
  if (v.valueMissing) return f.type === "radio" ? "Pick one." : f.type === "checkbox" ? "Tick this to go on." : "Fill this in.";
  if (v.tooShort) return `At least ${n("minlength")} characters. You have ${f.value.length}.`;
  if (v.typeMismatch) return f.type === "url" ? "That isn't a full address. It starts with https://" : "That doesn't look right.";
  if (v.patternMismatch) return f.name === "number" ? "Letters, numbers, dots, dashes, plus signs and underscores." : "That doesn't fit the format.";
  return f.validationMessage || "Check this one.";
}
const holder = (f) => f.closest(".field, fieldset, .inline") ?? f.parentNode;
export function clearErrors(root) { for (const e of $$(".error", root)) e.remove(); for (const f of $$("[aria-invalid]", root)) f.removeAttribute("aria-invalid"); }
function complain(f, text) {
  const h = holder(f), id = `${f.id || f.name}-error`;
  $(".error", h)?.remove();
  h.append(el("p.error", { id }, icon("close", 10), text));
  f.setAttribute("aria-invalid", "true");
  f.setAttribute("aria-describedby", id);
}
export function check(form) {
  clearErrors(form);
  const seen = new Set(), bad = [...form.elements].filter((f) => f.willValidate && !f.validity.valid && !seen.has(f.name || f) && seen.add(f.name || f));
  for (const f of bad) complain(f, why(f));
  const first = bad[0];
  if (first) { first.focus({ preventScroll: true }); holder(first).scrollIntoView({ block: "center", behavior: "smooth" }); }
  return !first;
}

export const busy = (b, on) => { if (!b) return; if (on) { b.setAttribute("aria-busy", "true"); b.disabled = true; } else { b.removeAttribute("aria-busy"); b.disabled = false; } };

export async function send(url, data, headers = {}) {
  const r = await fetch(url, { method: "POST", body: data, headers: { "X-Fetch": "form", ...headers } });
  if ((r.headers.get("Content-Type") ?? "").includes("json")) { const j = await r.json(); if (!r.ok) throw Object.assign(new Error(j.error ?? "That didn't work. Try again."), { said: true }); return j; }
  return { url: r.url, html: await r.text(), status: r.status, moved: r.redirected };
}
const said = (e) => toast(e.said ? e.message : "The connection dropped. Nothing was lost, so try again.", true);

/** Changes straight away, and changes back if it didn't work. */
async function follow(form) {
  const on = form.elements.on, b = $("button", form), want = on.value === "1", n = $(".project-actions .stats div:nth-child(2) dd");
  const set = (v) => { b.setAttribute("aria-pressed", String(v)); $("span", b).textContent = v ? "Following" : "Follow"; on.value = v ? "0" : "1"; if (n && /^\d+$/.test(n.textContent)) n.textContent = String(Number(n.textContent) + (v ? 1 : -1)); };
  const data = new URLSearchParams(new FormData(form));
  set(want);
  if (want) { b.classList.remove("pop-in"); void b.offsetWidth; b.classList.add("pop-in"); }
  try { await send(form.action, data); forget(); } catch (e) { set(!want); said(e); }
}

addEventListener("submit", async (e) => {
  const form = e.target, by = e.submitter;
  if (e.defaultPrevented || form.method === "dialog" || form.closest("[data-hard]") || form.dataset.get !== undefined) {
    if (form.closest?.("[data-hard]")) { if (!check(form)) e.preventDefault(); else setTimeout(() => busy(by, true)); }
    return;
  }
  e.preventDefault();
  if (form.dataset.versionForm) return; // app.js sends the file along
  if (form.method === "get") {
    const q = new URLSearchParams();
    for (const [k, v] of new FormData(form)) if (v && !(k === "sort" && v === "relevance")) q.append(k, v);
    for (const d of $$("dialog[open]")) d.close();
    return visit(new URL(form.action).pathname + (q.size ? `?${q}` : ""), { scroll: form.dataset.filters !== undefined && location.pathname === new URL(form.action).pathname ? scrollY : undefined });
  }
  if (!check(form)) return;
  if (form.dataset.confirm && !(await ask(form.dataset.confirm))) return;
  if (form.dataset.follow !== undefined) return follow(form);
  const data = new URLSearchParams(new FormData(form, by));
  const item = form.dataset.gone && form.closest(form.dataset.gone);
  if (item) {
    const next = item.nextSibling, list = item.parentNode;
    item.remove();
    try { const r = await send(form.action, data); forget(); toast(note(r) || "Done."); } catch (err) { list.insertBefore(item, next); said(err); }
    return;
  }
  busy(by, true);
  try { const r = await send(form.action, data); if (r.go) return location.assign(r.go); show(r, !r.moved); } catch (err) { said(err); busy(by, false); }
});
const note = (r) => r.html && new DOMParser().parseFromString(r.html, "text/html").querySelector("[data-flash]")?.textContent;

addEventListener("input", (e) => { const f = e.target; if (f.getAttribute?.("aria-invalid") && f.validity.valid) { f.removeAttribute("aria-invalid"); $(".error", holder(f))?.remove(); } });

export function forms(root) {
  for (const f of $$("form", root)) f.noValidate = true;
  for (const i of $$("[data-count]", root)) {
    const out = el("p.counter"), show = () => { out.textContent = `${i.value.length} of ${i.maxLength}`; out.classList.toggle("near", i.value.length > i.maxLength * 0.9); };
    i.after(out);
    i.addEventListener("input", show);
    show();
  }
  // "Up to 4": the rest go quiet once you have that many.
  for (const g of $$("[data-max]", root)) { const boxes = $$("input", g), upd = () => { const full = boxes.filter((b) => b.checked).length >= Number(g.dataset.max); for (const b of boxes) b.disabled = full && !b.checked; }; g.addEventListener("change", upd); upd(); }
}
