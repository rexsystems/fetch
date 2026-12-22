const $$ = (s, r = document) => [...r.querySelectorAll(s)];

for (const b of $$("[data-theme-toggle]")) b.addEventListener("click", () => {
  const root = document.documentElement;
  const dark = root.dataset.theme ? root.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  root.dataset.theme = dark ? "light" : "dark";
  document.cookie = `theme=${root.dataset.theme}; path=/; max-age=31536000; samesite=lax`;
});

for (const b of $$("[data-copy]")) b.addEventListener("click", async () => {
  const label = b.querySelector("span");
  const old = label.textContent;
  try { await navigator.clipboard.writeText(b.dataset.copy); label.textContent = "Copied"; } catch { label.textContent = "Select it by hand"; }
  setTimeout(() => (label.textContent = old), 1800);
});

document.addEventListener("click", (e) => { for (const m of $$("details.menu[open]")) if (!m.contains(e.target)) m.open = false; });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") for (const m of $$("details.menu[open]")) { m.open = false; m.querySelector("summary").focus(); } });

for (const f of $$("[data-confirm]")) f.addEventListener("submit", (e) => { if (!confirm(f.dataset.confirm)) e.preventDefault(); });

// Front page: the ball leaves the search box, then the results load.
const throwForm = document.querySelector("[data-throw]");
throwForm?.addEventListener("submit", (e) => {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || throwForm.classList.contains("thrown")) return;
  e.preventDefault();
  throwForm.classList.add("thrown");
  setTimeout(() => throwForm.submit(), 480);
});
addEventListener("pageshow", () => throwForm?.classList.remove("thrown"));

// Search filters apply as soon as one changes. Empty fields stay out of the address.
const filters = document.querySelector("[data-filters]");
if (filters) {
  const panel = filters.querySelector(".filters");
  if (matchMedia("(max-width: 62rem)").matches) panel.open = false;
  const go = () => {
    const q = new URLSearchParams();
    for (const [k, v] of new FormData(filters)) if (v && !(k === "sort" && v === "relevance")) q.append(k, v);
    location.href = filters.action.split("?")[0] + (q.size ? `?${q}` : "");
  };
  filters.addEventListener("change", (e) => { if (e.target.name !== "q") go(); });
  filters.addEventListener("submit", (e) => { e.preventDefault(); go(); });
}

function send(url, file, onProgress) {
  return new Promise((ok, no) => {
    const x = new XMLHttpRequest();
    x.open("PUT", `${url}?name=${encodeURIComponent(file.name)}`);
    x.setRequestHeader("Accept", "application/json");
    x.setRequestHeader("Content-Type", "application/octet-stream");
    x.upload.onprogress = (e) => e.lengthComputable && onProgress(Math.round((e.loaded / e.total) * 100));
    x.onload = () => { let r = {}; try { r = JSON.parse(x.responseText); } catch {} x.status < 300 ? ok(r) : no(new Error(r.error ?? "The upload didn't work. Try again.")); };
    x.onerror = () => no(new Error("The connection dropped. Try again."));
    x.send(file);
  });
}

for (const box of $$("[data-upload]")) {
  const label = box.querySelector("span:last-of-type");
  const input = Object.assign(document.createElement("input"), { type: "file", accept: box.dataset.accept });
  input.setAttribute("aria-label", label.textContent);
  box.append(input);
  const run = async (file) => {
    if (!file) return;
    box.classList.remove("fail");
    try {
      await send(box.dataset.upload, file, (p) => (label.textContent = p < 100 ? `Uploading ${p}%` : "Checking the file"));
      location.reload();
    } catch (e) { label.textContent = e.message; box.classList.add("fail"); input.value = ""; }
  };
  input.addEventListener("change", () => run(input.files[0]));
  box.addEventListener("dragover", () => box.classList.add("over"));
  box.addEventListener("dragleave", () => box.classList.remove("over"));
  box.addEventListener("drop", () => box.classList.remove("over"));
}

const vf = document.querySelector("[data-version-form]");
vf?.addEventListener("submit", async (e) => {
  const file = vf.querySelector("[data-file]")?.files[0];
  if (!file) return;
  e.preventDefault();
  const bar = vf.querySelector("[data-progress]"), text = bar.querySelector("span"), btn = vf.querySelector("button[type=submit]");
  btn.disabled = true;
  bar.hidden = false;
  const say = (p) => { bar.firstElementChild.value = p; text.textContent = p < 100 ? `Uploading ${p}%` : "Checking the file"; };
  let made;
  try {
    const r = await fetch(vf.action, { method: "POST", body: new FormData(vf), headers: { Accept: "application/json" } });
    made = await r.json();
    if (!r.ok) throw new Error(made.error);
    say(0);
    await send(`${made.url}/file`, file, say);
    location.href = made.url;
  } catch (err) {
    text.textContent = err.message;
    btn.disabled = false;
    if (made?.url) { const a = Object.assign(document.createElement("a"), { href: made.url, textContent: " Open the draft and try the file again" }); text.append(a); btn.disabled = true; }
  }
});

// Shift-click fills in every Minecraft version between two boxes.
for (const grid of $$("[data-range]")) {
  let last = null;
  grid.addEventListener("click", (e) => {
    if (e.target.tagName !== "INPUT") return;
    const boxes = $$("input", grid), i = boxes.indexOf(e.target);
    if (e.shiftKey && last !== null) for (const b of boxes.slice(Math.min(i, last), Math.max(i, last) + 1)) b.checked = e.target.checked;
    last = i;
  });
}

for (const ed of $$("[data-editor]")) {
  const area = ed.querySelector("textarea"), out = Object.assign(document.createElement("div"), { className: "prose", hidden: true });
  const tabs = Object.assign(document.createElement("div"), { className: "editor-tabs" });
  const mk = (t) => Object.assign(document.createElement("button"), { type: "button", className: "btn small", textContent: t });
  const write = mk("Write"), look = mk("Preview");
  const show = (preview) => { out.hidden = !preview; area.hidden = preview; write.setAttribute("aria-pressed", String(!preview)); look.setAttribute("aria-pressed", String(preview)); };
  write.onclick = () => show(false);
  look.onclick = async () => {
    const r = await fetch("/preview", { method: "POST", body: area.value });
    if (r.ok) out.innerHTML = await r.text(); else out.textContent = "The preview didn't load. Try again.";
    show(true);
  };
  tabs.append(write, look);
  ed.prepend(tabs);
  ed.append(out);
  show(false);
}

// A thin bar while the next page loads.
addEventListener("beforeunload", () => document.documentElement.classList.add("loading"));
addEventListener("pageshow", () => document.documentElement.classList.remove("loading"));

for (const b of $$("[data-dialog]")) b.addEventListener("click", () => document.getElementById(b.dataset.dialog)?.showModal());
for (const d of $$("dialog")) d.addEventListener("click", (e) => { if (e.target === d) d.close(); });

for (const b of $$("[data-view]")) b.addEventListener("click", () => {
  document.querySelector("[data-rows]")?.classList.toggle("cards", b.dataset.view === "cards");
  for (const o of $$("[data-view]")) o.setAttribute("aria-pressed", String(o === b));
  document.cookie = `view=${b.dataset.view}; path=/; max-age=31536000; samesite=lax`;
});

for (const f of $$("[data-follow]")) f.addEventListener("submit", async (e) => {
  e.preventDefault();
  const on = f.elements.on, b = f.querySelector("button");
  b.disabled = true;
  try {
    const r = await fetch(f.action, { method: "POST", body: new FormData(f), headers: { Accept: "application/json" } });
    if (!r.ok) throw new Error();
    const { following } = await r.json();
    b.setAttribute("aria-pressed", String(following));
    b.querySelector("span").textContent = following ? "Following" : "Follow";
    on.value = following ? "0" : "1";
  } catch { f.submit(); } finally { b.disabled = false; }
});

// Download dialog: the newest file that fits the picked version and server.
for (const f of $$("[data-get]")) {
  const all = JSON.parse(f.dataset.get), out = f.querySelector("[data-got]"), first = out.innerHTML;
  const word = { release: "Release", beta: "Beta", alpha: "Alpha" };
  f.addEventListener("change", () => {
    const g = f.elements.g?.value, l = f.elements.l?.value;
    if (!g && !l) { out.innerHTML = first; return; }
    const fit = all.filter((v) => (!g || v.g.includes(g)) && (!l || v.l.includes(l)));
    const v = fit.find((x) => x.c === "release") ?? fit[0];
    if (!v) { out.innerHTML = "<div><strong>No version fits both</strong><p>Pick another Minecraft version or server.</p></div>"; return; }
    out.innerHTML = first;
    out.querySelector("strong").textContent = v.n;
    out.querySelector("p").textContent = `${word[v.c]}, ${v.s}`;
    out.querySelector("a").href = v.u;
  });
  f.addEventListener("submit", (e) => e.preventDefault());
}

const shot = document.getElementById("shot");
if (shot) {
  const links = $$("[data-shot]"), img = shot.querySelector("img");
  let at = 0;
  const show = (i) => { at = (i + links.length) % links.length; img.src = links[at].href; img.alt = links[at].querySelector("img").alt; };
  links.forEach((a, i) => a.addEventListener("click", (e) => { e.preventDefault(); show(i); shot.showModal(); }));
  for (const b of $$("[data-step]", shot)) { b.hidden = links.length < 2; b.addEventListener("click", () => show(at + Number(b.dataset.step))); }
  shot.addEventListener("keydown", (e) => { if (e.key === "ArrowLeft") show(at - 1); if (e.key === "ArrowRight") show(at + 1); });
}

// Matching projects while you type. Arrow keys move, Enter opens, Escape closes.
for (const wrap of $$("[data-suggest]")) {
  const input = wrap.querySelector("input"), box = wrap.querySelector(".suggest");
  let timer, ask = 0, sel = -1;
  const close = () => { box.hidden = true; sel = -1; input.setAttribute("aria-expanded", "false"); input.removeAttribute("aria-activedescendant"); };
  const open = () => { box.hidden = false; input.setAttribute("aria-expanded", "true"); };
  const say = (t) => { box.replaceChildren(Object.assign(document.createElement("p"), { textContent: t })); open(); };
  const pick = (i) => {
    const opts = $$("a", box);
    if (!opts.length) return;
    sel = (i + opts.length) % opts.length;
    opts.forEach((o, n) => o.setAttribute("aria-selected", String(n === sel)));
    input.setAttribute("aria-activedescendant", opts[sel].id);
  };
  const load = async () => {
    const q = input.value.trim(), mine = ++ask;
    if (q.length < 2) return close();
    if (box.hidden) say("Looking");
    try {
      const r = await fetch(`/api/v1/search?limit=6&q=${encodeURIComponent(q)}`);
      if (!r.ok) throw new Error();
      const { projects } = await r.json();
      if (mine !== ask) return;
      if (!projects.length) return say(`Nothing called "${q}". Press Enter to search anyway.`);
      box.replaceChildren(...projects.map((p, i) => {
        const a = Object.assign(document.createElement("a"), { href: new URL(p.url).pathname, id: `${box.id}-${i}` });
        a.setAttribute("role", "option");
        a.setAttribute("aria-selected", "false");
        a.tabIndex = -1;
        const pic = p.icon ? Object.assign(document.createElement("img"), { src: new URL(p.icon).pathname, alt: "", width: 40, height: 40 }) : document.createElement("span");
        pic.className = p.icon ? "pic pic-s" : "pic pic-s pic-blank tone-1";
        a.append(pic, Object.assign(document.createElement("b"), { textContent: p.title }), Object.assign(document.createElement("small"), { textContent: p.summary }));
        return a;
      }));
      sel = -1;
      open();
    } catch { if (mine === ask) say("Search didn't answer. Press Enter to try the full page."); }
  };
  input.addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(load, 160); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !box.hidden) { e.preventDefault(); close(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") { if (!box.hidden) { e.preventDefault(); pick(e.key === "ArrowDown" ? sel + 1 : sel - 1 < 0 && sel < 0 ? -1 : sel - 1); } }
    else if (e.key === "Enter" && sel >= 0) { e.preventDefault(); $$("a", box)[sel].click(); }
  });
  wrap.addEventListener("focusout", (e) => { if (!wrap.contains(e.relatedTarget)) setTimeout(close, 150); });
}

for (const i of $$("[data-count]")) {
  const out = Object.assign(document.createElement("p"), { className: "counter" });
  const show = () => (out.textContent = `${i.value.length} of ${i.maxLength} characters`);
  i.after(out);
  i.addEventListener("input", show);
  show();
}

const poll = document.querySelector("[data-poll]");
if (poll) setTimeout(() => location.replace(location.pathname), Number(poll.dataset.poll) * 1000);
