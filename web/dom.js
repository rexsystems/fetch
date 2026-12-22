// Small helpers the other files share.
export const $ = (s, r = document) => r.querySelector(s);
export const $$ = (s, r = document) => [...r.querySelectorAll(s)];
export const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** el("button.btn", { type: "button" }, "Text", child) */
export function el(spec, props = {}, ...kids) {
  const [tag, ...cls] = spec.split(".");
  const n = document.createElement(tag || "div");
  if (cls.length) n.className = cls.join(" ");
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith("on")) n.addEventListener(k.slice(2), v);
    else if (k in n && !k.includes("-") && typeof v !== "string") n[k] = v;
    else n.setAttribute(k, v === true ? "" : v);
  }
  n.append(...kids.flat().filter((x) => x !== null && x !== undefined && x !== false));
  return n;
}
export function icon(name, size = 20) {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg"), u = document.createElementNS("http://www.w3.org/2000/svg", "use");
  s.setAttribute("class", "px"); s.setAttribute("width", size); s.setAttribute("height", size); s.setAttribute("aria-hidden", "true");
  u.setAttribute("href", `#i-${name}`);
  s.append(u);
  return s;
}
export const cookie = (k, v) => { document.cookie = `${k}=${v}; path=/; max-age=31536000; samesite=lax`; };
export const store = { get(k) { try { return JSON.parse(localStorage.getItem(k)); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private window */ } } };

let shelf;
/** A message in the corner. Bad news stays until it's closed. */
export function toast(text, bad = false) {
  if (!shelf?.isConnected) { shelf = el("div.toasts", { role: "status", "aria-live": "polite", popover: "manual" }); document.documentElement.append(shelf); }
  // Taken out and put back in, so it also shows above an open dialog.
  if (shelf.matches(":popover-open")) shelf.hidePopover?.();
  shelf.showPopover?.();
  const t = el(`div.toast${bad ? ".bad" : ""}`, {}, icon(bad ? "close" : "check"), el("p", {}, text), el("button", { type: "button", "aria-label": "Close", onclick: () => gone() }, icon("close", 10)));
  const gone = () => { t.classList.add("out"); setTimeout(() => t.remove(), calm.matches ? 0 : 160); };
  shelf.append(t);
  while (shelf.children.length > 3) shelf.firstChild.remove();
  if (!bad) setTimeout(gone, 4200);
}

/** Asks before something that can't be undone. */
export function ask(text, yes = "Yes, do it") {
  return new Promise((ok) => {
    const d = el("dialog.ask", { "aria-label": "Are you sure?" }, el("p", {}, text), el("form.buttons", { method: "dialog" }, el("button.btn.bad", { value: "yes" }, yes), el("button.btn", { value: "", autofocus: true }, "Keep it")));
    d.addEventListener("close", () => { ok(d.returnValue === "yes"); d.remove(); });
    document.body.append(d);
    d.showModal();
  });
}
