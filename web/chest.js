// The chest on the front page. Pointing at a slot says what's in it, and typing in the search shows which ones fit.
import { $, $$, el } from "./dom.js";

export function chest(root) {
  const box = $("[data-chest]", root), input = $("#q", root);
  if (!box) return;
  const label = $("[data-say]", box), slots = $$("a.slot[data-name]:not(.slot-add)", box), rest = [...label.childNodes];
  let words = null;
  const say = (a, b) => label.replaceChildren(el("b", {}, a), el("span", {}, b));
  const calm = () => (words ? say(...words) : label.replaceChildren(...rest));
  const over = (e) => { const s = e.target.closest("a.slot"); if (s) say(s.dataset.name, s.dataset.about); else calm(); };
  box.addEventListener("pointerover", over);
  box.addEventListener("pointerleave", calm);
  box.addEventListener("focusin", over);
  box.addEventListener("focusout", calm);
  const match = () => {
    const q = input.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    let n = 0;
    for (const s of slots) { const fits = q.every((w) => `${s.dataset.name} ${s.dataset.about}`.toLowerCase().includes(w)); s.classList.toggle("dim", !fits); n += fits; }
    words = q.length ? [n ? `${n} of these ${n === 1 ? "fits" : "fit"}` : "None of these fit", "Press Enter to search everything."] : null;
    calm();
  };
  input?.addEventListener("input", match);
  if (input?.value) match();
}
