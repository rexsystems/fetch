const $$ = (s, r = document) => [...r.querySelectorAll(s)];

document.querySelector("[data-theme-toggle]")?.addEventListener("click", () => {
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
  setTimeout(() => throwForm.submit(), 420);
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
