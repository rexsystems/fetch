// The site's own dropdown. The real <select> stays in the page and keeps the value, so forms and labels work as always;
// this only draws the list. Arrow keys, Home, End, typing a name, Enter and Escape do what they do in any other list.
import { $$, el, icon } from "./dom.js";

let open = null;
export const closePick = (focus) => { if (!open) return; const o = open; open = null; o.pop.remove(); o.button.setAttribute("aria-expanded", "false"); o.off.abort(); if (focus) o.button.focus(); };

function show(sel, button) {
  if (open) { const mine = open.button === button; closePick(true); if (mine) return; }
  const opts = [...sel.options], id = `${sel.id || sel.name}-pop`, long = opts.length > 10;
  const list = el("ul", { role: "listbox", id, "aria-label": button.getAttribute("aria-label") ?? "" });
  const find = !long ? null : el("input", { type: "text", placeholder: "Type to find", "aria-label": "Find in the list", autocomplete: "off", role: "combobox", "aria-expanded": "true", "aria-controls": id });
  const pop = el("div.pop", { popover: "manual" }, find && el("div.pop-find", {}, icon("search"), find), list, el("p.pop-none", { hidden: true }, "Nothing by that name."));
  const items = opts.map((o, i) => { const li = el("li", { role: "option", id: `${id}-${i}`, "aria-selected": String(o.selected) }, el("span", {}, o.textContent), icon("check")); list.append(li); return li; });
  let at = Math.max(sel.selectedIndex, 0);
  const shown = () => items.filter((i) => !i.hidden);
  const focusOn = find || button;
  const move = (li, scroll = true) => { if (!li) return; for (const i of items) i.classList.toggle("on", i === li); at = items.indexOf(li); focusOn.setAttribute("aria-activedescendant", li.id); if (scroll) li.scrollIntoView({ block: "nearest" }); };
  const choose = (li) => { if (!li) return; const i = items.indexOf(li), changed = sel.selectedIndex !== i; sel.selectedIndex = i; closePick(true); if (changed) { sel.dispatchEvent(new Event("input", { bubbles: true })); sel.dispatchEvent(new Event("change", { bubbles: true })); } };
  const off = new AbortController(), on = (t, k, f, o = {}) => t.addEventListener(k, f, { signal: off.signal, ...o });
  button.parentNode.append(pop);
  pop.showPopover?.();
  const place = () => {
    const r = button.getBoundingClientRect(), vh = innerHeight, below = vh - r.bottom - 12, above = r.top - 12, up = below < 220 && above > below;
    pop.style.minWidth = `${r.width}px`;
    pop.style.maxHeight = `${Math.min(up ? above : below, 420)}px`;
    pop.style.left = `${Math.max(8, Math.min(r.left, innerWidth - pop.offsetWidth - 8))}px`;
    pop.style.top = up ? "auto" : `${r.bottom + 6}px`;
    pop.style.bottom = up ? `${vh - r.top + 6}px` : "auto";
  };
  place();
  button.setAttribute("aria-expanded", "true");
  button.setAttribute("aria-controls", id);
  open = { pop, button, off };
  move(items[at]);
  find?.focus({ preventScroll: true });
  on(list, "pointermove", (e) => { const li = e.target.closest("li"); if (li && !li.classList.contains("on")) move(li, false); });
  on(list, "click", (e) => choose(e.target.closest("li")));
  on(document, "pointerdown", (e) => { if (!pop.contains(e.target) && !button.contains(e.target)) closePick(); }, { capture: true });
  on(window, "resize", place);
  on(window, "scroll", (e) => { if (!pop.contains(e.target)) place(); }, { capture: true, passive: true });
  if (find) on(find, "input", () => { const q = find.value.trim().toLowerCase(); for (const i of items) i.hidden = !!q && !i.textContent.toLowerCase().includes(q); pop.querySelector(".pop-none").hidden = shown().length > 0; move(shown()[0]); });
  let typed = "", timer;
  on(focusOn, "keydown", (e) => {
    const s = shown(), n = s.indexOf(items[at]);
    const to = { ArrowDown: s[Math.min(n + 1, s.length - 1)], ArrowUp: s[Math.max(n - 1, 0)], Home: !find && s[0], End: !find && s.at(-1), PageDown: s[Math.min(n + 8, s.length - 1)], PageUp: s[Math.max(n - 8, 0)] }[e.key];
    if (to) { e.preventDefault(); e.stopPropagation(); move(to); }
    else if (e.key === "Enter" || (e.key === " " && !find && !typed)) { e.preventDefault(); e.stopPropagation(); choose(items[at]?.hidden ? null : items[at]); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closePick(true); }
    else if (e.key === "Tab") closePick();
    else if (!find && e.key.length === 1) { clearTimeout(timer); typed += e.key.toLowerCase(); timer = setTimeout(() => (typed = ""), 600); move(s.find((i) => i.textContent.toLowerCase().startsWith(typed))); }
  });
}

export function picks(root) {
  for (const w of $$(".pick:not(.ready)", root)) {
    const sel = w.querySelector("select"), label = sel.labels?.[0]?.textContent;
    const b = el("button", { type: "button", "aria-haspopup": "listbox", "aria-expanded": "false", role: "combobox" });
    const name = () => b.setAttribute("aria-label", `${label ?? sel.getAttribute("aria-label") ?? "Pick one"}: ${sel.selectedOptions[0]?.textContent ?? ""}`);
    name();
    sel.addEventListener("change", name);
    sel.tabIndex = -1;
    sel.setAttribute("aria-hidden", "true");
    sel.addEventListener("focus", () => b.focus()); // pressing its label lands here
    b.addEventListener("click", () => show(sel, b));
    b.addEventListener("keydown", (e) => { if (!open && ["ArrowDown", "ArrowUp"].includes(e.key)) { e.preventDefault(); show(sel, b); } });
    w.append(b);
    w.classList.add("ready");
  }
}
