import { marked } from "marked";
import { FilterXSS } from "xss";

const site = ["class"];
const filter = new FilterXSS({
  whiteList: {
    a: ["href", "title"], img: ["src", "alt", "title", "width", "height"], p: ["align"], div: ["align"], center: [], span: [],
    h1: ["align"], h2: ["align"], h3: ["align"], h4: ["align"], h5: [], h6: [], ul: [], ol: ["start"], li: [], blockquote: [], pre: [], code: site,
    strong: [], b: [], em: [], i: [], u: [], s: [], del: [], sub: [], sup: [], kbd: [], br: [], hr: [],
    table: [], thead: [], tbody: [], tr: [], th: ["align"], td: ["align"], details: ["open"], summary: [],
  },
  stripIgnoreTag: true,
  stripIgnoreTagBody: ["script", "style", "iframe", "object", "svg", "math"],
  safeAttrValue(tag, name, value) {
    if (name === "href") return /^(https?:\/\/|mailto:|#)/i.test(value.trim()) ? esc(value.trim()) : "";
    if (name === "src") return /^https:\/\//i.test(value.trim()) || /^\/media\//.test(value) ? esc(value.trim()) : "";
    if (name === "align") return /^(left|center|right)$/i.test(value) ? value : "";
    if (name === "width" || name === "height") return /^\d{1,4}%?$/.test(value) ? value : "";
    if (tag === "code" && name === "class") return /^language-[\w-]{1,20}$/.test(value) ? value : "";
    return esc(value);
  },
});

const esc = (s: string) => s.replace(/&(?!(?:[a-z]+|#\d+|#x[\da-f]+);)/gi, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function renderMarkdown(src: string): string {
  const html = filter.process(marked.parse(src, { async: false, gfm: true, breaks: false }));
  return html.replace(/<a href="http/g, '<a rel="ugc nofollow noopener" href="http').replace(/<img /g, '<img loading="lazy" ').replace(/<(pre|table)>/g, '<$1 tabindex="0">');
}
