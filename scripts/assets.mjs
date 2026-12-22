// Shrinks the style and script and names them after their contents, so browsers can keep them for good.
import { build } from "esbuild";
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

rmSync("dist", { recursive: true, force: true });
mkdirSync("dist/site", { recursive: true });
cpSync("public", "dist/site", { recursive: true });
const r = await build({ entryPoints: ["web/app.js", "web/style.css"], outdir: "dist/site/a", bundle: true, splitting: true, format: "esm", minify: true, target: ["es2022", "chrome111", "firefox114", "safari16.4"], external: ["/fonts/*", "/img/*"], entryNames: "[name]-[hash]", chunkNames: "[name]-[hash]", metafile: true, logLevel: "warning" });
const out = Object.entries(r.metafile.outputs), find = (e) => "/" + out.find(([, o]) => o.entryPoint === e)[0].replace("dist/site/", "");
const names = { css: find("web/style.css"), js: find("web/app.js") };
writeFileSync("dist/names.json", JSON.stringify(names));

// The icons, for the search window, which can need ones the page didn't come with.
const art = [...readFileSync("core/src/views/icons.rs", "utf8").matchAll(/^ {4}\("([\w-]+)", "([.#+/]+)"\),$/gm)];
const trace = (a, ch) => a.split("/").map((row, y) => [...row.matchAll(new RegExp(`\\${ch}+`, "g"))].map((m) => `M${m.index} ${y}h${m[0].length}v1h-${m[0].length}z`).join("")).join("");
writeFileSync("dist/site/icons.svg", `<svg xmlns="http://www.w3.org/2000/svg">${art.map(([, n, a]) => `<symbol id="i-${n}" viewBox="0 0 10 10"><path d="${trace(a, "#")}"/>${a.includes("+") ? `<path d="${trace(a, "+")}" opacity=".32"/>` : ""}</symbol>`).join("")}</svg>`);

const year = "  Cache-Control: public, max-age=31536000, immutable\n", day = "  Cache-Control: public, max-age=86400, stale-while-revalidate=604800\n";
writeFileSync("dist/site/_headers", `/a/*\n${year}/fonts/*\n${year}/img/*\n${day}/favicon.svg\n${day}/favicon.ico\n${day}/icons.svg\n${day}`);
console.log(names, Object.fromEntries(out.map(([f, o]) => [f.split("/").pop(), `${(o.bytes / 1024).toFixed(1)} KB`])));
