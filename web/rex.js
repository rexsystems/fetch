// Rex. He greets you, then sits still until you do something: move the pointer, type, throw the ball or pet him.
// The layers come from tools/rex.py. Without this script, or with reduced motion, the still picture stays.
import { warm } from "./nav.js";

const PARTS = {"eyes":[[46,36],[76,37]],"head":[0,0,83,93,23,5],"body":[84,0,102,89,16,63],"earr0":[187,0,22,47,89,16],"earr1":[210,0,27,46,89,15],"earl0":[238,0,24,43,19,17],"tail0":[263,0,28,41,98,101],"earl1":[292,0,27,40,15,17],"tail1":[0,94,35,37,98,105],"tail2":[36,94,39,33,99,109],"jaw2":[76,94,18,19,48,82],"ball":[95,94,19,19,47,76],"jaw1":[115,94,17,14,49,83],"tag":[133,94,13,13,60,93],"open":[147,94,39,7,42,33],"half":[187,94,39,7,42,33],"shut":[227,94,41,7,41,33],"happy":[269,94,41,7,41,33]};
const W = 144, H = 152, AIR = 26; // AIR: room above his head for hearts
const HEART = ["0110110", "1211111", "1111111", "0111110", "0011100", "0001000"];
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const sheet = new Image();
sheet.src = "/img/rex-parts.png";

function wake(el, off) {
  const on = (t, k, f, o = {}) => t.addEventListener(k, f, { signal: off, ...o });
  const cv = document.createElement("canvas"), g = cv.getContext("2d"), top = document.createElement("canvas"), f = top.getContext("2d");
  cv.width = top.width = W; cv.height = top.height = H + AIR;
  cv.setAttribute("aria-hidden", "true");
  el.append(cv);
  const lost = el.dataset.rex === "lost";
  const s = { until: 0, wag: 0, ears: 0, twitch: 0, happy: 0, ball: false, look: [0, 0], turn: 0, turnTo: 0, blink: 0, hearts: [] };
  let running = false, seen = true, last = 0, drawn = "";
  const now = () => performance.now();
  const put = (c, k, x = 0, y = 0) => { const p = PARTS[k]; c.drawImage(sheet, p[0], p[1], p[2], p[3], p[4] + x, p[5] + AIR + y, p[2], p[3]); };

  function draw(t) {
    const happy = t < s.happy, wag = t < s.wag, bob = t < s.until && Math.sin(t / 420) > .2 ? 1 : 0;
    const beat = Math.floor(t / (happy ? 70 : 100));
    const tail = wag || happy ? [0, 1, 2, 1][beat % 4] : 0;
    const since = t - s.blink, eyes = happy ? "happy" : since > 0 && since < 230 ? (since < 70 || since > 160 ? "half" : "shut") : "open";
    const ears = happy || t < s.ears ? 1 : 0, left = ears || (t < s.twitch && beat % 2) ? 1 : 0;
    const jaw = s.ball ? "" : happy ? (Math.floor(t / 210) % 2 ? "jaw2" : "jaw1") : "";
    const [lx, ly] = s.look, dx = Math.sign(lx) * (Math.abs(lx) > 1 ? 1 : 0), dy = bob + (happy ? -1 : 0);
    const key = [tail, eyes, ears, left, jaw, lx, ly, dx, dy, s.turn, s.ball, s.hearts.length ? t : ""].join();
    if (key === drawn) return;
    drawn = key;

    f.setTransform(1, 0, 0, 1, 0, 0);
    f.clearRect(0, 0, W, H + AIR);
    put(f, "head");
    if (jaw) put(f, jaw);
    put(f, `earl${left}`); put(f, `earr${ears}`);
    put(f, eyes);
    if (eyes === "open" || eyes === "half") for (const [x, y] of PARTS.eyes) {
      const px = x + lx, py = y + AIR + (eyes === "half" ? 1 : Math.min(ly, 0));
      f.fillStyle = "#090810"; f.fillRect(px - 1, py - 1, 3, eyes === "half" ? 2 : 3);
      if (eyes === "open") { f.fillStyle = "#fff"; f.fillRect(px - 1, py - 1, 1, 1); }
    }
    if (s.ball) put(f, "ball");

    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, W, H + AIR);
    g.imageSmoothingEnabled = false;
    put(g, `tail${tail}`); put(g, "body"); put(g, "tag", 0, s.turn ? 0 : bob);
    g.translate(60 + dx, 90 + AIR + dy); g.rotate((s.turn * Math.PI) / 180); g.translate(-60, -90 - AIR);
    g.drawImage(top, 0, 0);
    g.setTransform(1, 0, 0, 1, 0, 0);
    for (const h of s.hearts) {
      const a = (t - h.t) / 1100;
      if (a < 0 || a >= 1) continue;
      const x = Math.round(h.x + Math.sin(a * 7 + h.x) * 3), y = Math.round(h.y - a * 34);
      HEART.forEach((r, j) => [...r].forEach((c, i) => { if (+c && !(a > .75 && (i + j) % 2)) { g.fillStyle = c === "2" ? "#ffe1e4" : "#ff7385"; g.fillRect(x + i, y + j, 1, 1); } }));
    }
  }

  function tick(t) {
    if (!running) return;
    if (t - last > 66) {
      last = t;
      if (s.turn !== s.turnTo) s.turn += Math.sign(s.turnTo - s.turn) * 3;
      if (t > s.blink + 230 && t < s.until) s.blink = t + 1400 + Math.random() * 2200;
      s.hearts = s.hearts.filter((h) => t - h.t < 1100);
      if (t > s.until && !s.hearts.length && s.turn === s.turnTo) { running = false; s.look = [0, 0]; s.turn = s.turnTo; draw(t); return; }
      draw(t);
    }
    requestAnimationFrame(tick);
  }
  const stay = (ms) => {
    if (calm.matches || !seen) return;
    s.until = Math.max(s.until, now() + ms);
    if (!running) { running = true; if (s.blink < now()) s.blink = now() + 700; requestAnimationFrame(tick); }
  };
  const act = {
    el,
    look(x, y, ms = 1600) {
      const r = cv.getBoundingClientRect(), k = r.width / W, ex = r.left + 65 * k, ey = r.top + (AIR + 38) * k, dx = (x - ex) / (r.width || 1), dy = (y - ey) / (r.width || 1);
      s.look = [Math.abs(dx) < .12 ? 0 : Math.sign(dx) * (Math.abs(dx) > .4 ? 2 : 1), dy < -.2 ? -1 : 0];
      stay(ms);
    },
    tilt(deg, ms = 1600) { if (calm.matches) return; s.turnTo = deg; clearTimeout(act.back); act.back = setTimeout(() => { s.turnTo = 0; stay(500); }, ms); stay(ms + 200); },
    wag(ms = 1800) { s.wag = now() + ms; stay(ms); },
    perk(ms = 700) { s.ears = now() + ms; stay(ms); },
    pet() {
      if (calm.matches) return;
      const t = now();
      s.happy = t + 1900; s.turnTo = 0;
      s.hearts = [[18, 20, 0], [104, 16, 160], [60, 4, 320], [88, 6, 620], [30, 8, 760]].map(([x, y, d]) => ({ x, y: y + AIR, t: t + d }));
      stay(2100);
    },
    ball(on) { s.ball = on; if (on) { s.wag = now() + 1600; s.turnTo = 0; } stay(on ? 1600 : 300); },
    mouth() { const r = cv.getBoundingClientRect(), k = r.width / W; return [r.left + 56 * k, r.top + (AIR + 85) * k]; },
    get scale() { return cv.getBoundingClientRect().width / W; },
  };

  draw(now());
  el.classList.add("awake");
  const eye = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (!seen) running = false; });
  eye.observe(el);
  off.addEventListener("abort", () => { running = seen = false; eye.disconnect(); });
  on(document, "visibilitychange", () => { if (document.hidden) running = false; });
  on(window, "pointermove", (e) => { if (e.pointerType !== "touch" && now() > s.happy) act.look(e.clientX, e.clientY); }, { passive: true });
  el.addEventListener("pointerenter", () => act.perk());
  el.addEventListener("click", () => act.pet());

  if (lost) { act.tilt(9, 2600); setTimeout(() => { s.look = [-2, 0]; }, 700); setTimeout(() => { s.look = [2, 0]; }, 1700); }
  else { act.perk(500); act.wag(2400); s.twitch = now() + 1500; stay(4200); }
  return act;
}

function hero(rex, visit) {
  const form = document.querySelector("[data-throw]"), ball = form?.querySelector(".throw-ball"), input = form?.querySelector("input");
  if (!form || !ball) return;
  // The ball flies in an arc and lands in his mouth, wherever he sits on this screen.
  const fly = async (back) => {
    const from = ball.firstElementChild.getBoundingClientRect(), [mx, my] = rex.mouth(), size = (19 * rex.scale) / from.width;
    const x = mx - from.left - from.width / 2, y = my - from.top - from.height / 2, up = Math.min(y, 0) - Math.min(170, 60 + Math.abs(x) * .25);
    const steps = Array.from({ length: 13 }, (_, i) => { const a = i / 12, q = 1 - a, c = 2 * up - y / 2; return { transform: `translate(${x * a}px, ${2 * q * a * c + a * a * y}px) rotate(${a * 540}deg) scale(${1 + (size - 1) * a})` }; });
    rex.look(from.left, from.top, 900);
    await ball.animate(back ? steps.reverse() : steps, { duration: back ? 420 : 520, easing: "linear" }).finished;
  };
  let busy = false;
  form.addEventListener("submit", async (e) => {
    if (calm.matches) return;
    e.preventDefault();
    e.stopPropagation();
    if (busy) return;
    busy = true;
    const q = input.value.trim(), to = `/search${q ? `?q=${encodeURIComponent(q)}` : ""}`;
    warm(to); // the results are on their way while the ball is
    await fly(false);
    ball.style.visibility = "hidden";
    rex.ball(true);
    setTimeout(() => visit(to), 180);
  });
  ball.addEventListener("click", async () => {
    if (calm.matches || busy) return;
    busy = true;
    await fly(false);
    ball.style.visibility = "hidden";
    rex.ball(true);
    await new Promise((r) => setTimeout(r, 1100));
    ball.style.visibility = "";
    rex.ball(false);
    await fly(true);
    busy = false;
  });
  input.addEventListener("input", () => { const r = input.getBoundingClientRect(); rex.look(r.left + 40, r.top, 1500); rex.tilt(input.value.length % 8 < 4 ? -6 : 6, 1200); });
  input.addEventListener("focus", () => rex.perk());
}

/** Wakes every Rex on the page. Gives back a way to put them to sleep when the page changes. */
export function start(root, visit) {
  const off = new AbortController();
  sheet.decode().then(() => { if (!off.signal.aborted) for (const el of root.querySelectorAll("[data-rex]")) { const rex = wake(el, off.signal); if (el.dataset.rex === "hero") hero(rex, visit); } }).catch(() => {});
  return { stop: () => off.abort() };
}
