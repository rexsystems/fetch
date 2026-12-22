import { zipSync, strToU8 } from "fflate";
import { describe, expect, it } from "vitest";
import { renderMarkdown } from "../src/lib/markdown";
import { cleanReadme, parseRepo, summaryFrom } from "../src/lib/github";
import { scanBytes } from "../src/lib/scan";
import { compactVersions, slugify } from "../src/lib/util";
import { buildZip } from "../src/routes/mcp";
import { nearby } from "../src/views/pages";

const zip = (f: Record<string, string>) => zipSync(Object.fromEntries(Object.entries(f).map(([k, v]) => [k, strToU8(v)])));
const yml = "name: Homes\nversion: '1.2.0' # x\nmain: a.B\nfolia-supported: true\n";

describe("file checks", () => {
  it("accepts a plain plugin and reads its details", async () => {
    const r = await scanBytes("plugin", zip({ "plugin.yml": yml, "a/B.class": "java/lang/Object" }));
    expect(r.verdict).toBe("clean");
    expect(r.detected).toMatchObject({ name: "Homes", version: "1.2.0" });
    expect(r.detected.loaders).toContain("folia");
  });
  it("sends risky code to a person", async () => {
    for (const s of ["java/lang/ProcessBuilder", "java/lang/Runtime getRuntime x exec ", "https://discord.com/api/webhooks/123/abc", "defineClass"])
      expect((await scanBytes("plugin", zip({ "plugin.yml": yml, "a/B.class": s }))).verdict, s).toBe("review");
    // Java still loads a class from an entry whose name ends in a slash.
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, "a/B.class/": "java/lang/ProcessBuilder" }))).verdict).toBe("review");
  });
  it("blocks known malware and things that aren't plugins", async () => {
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, "x.class": "dev/neko/nekoclient" }))).verdict).toBe("blocked");
    expect((await scanBytes("plugin", zip({ "readme.txt": "hi" }))).verdict).toBe("blocked");
    expect((await scanBytes("plugin", strToU8("not a zip, but long enough to look at"))).verdict).toBe("blocked");
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, "../../evil.sh": "x" }))).verdict).toBe("blocked");
  });
  it("only trusts a bundled library when it matches the official one", async () => {
    const lib = { "org/sqlite/util/ProcessRunner.class": "java/lang/ProcessBuilder", "org/sqlite/native/a.dll": "MZ native" };
    const props = { "META-INF/maven/org.xerial/sqlite-jdbc/pom.properties": "version=3.46.1.3\n" };
    const asked: string[] = [];
    const get = async (_: string, v: string) => { asked.push(v); return zip(lib); };
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, ...lib, ...props }), get)).verdict).toBe("clean");
    expect(asked).toEqual(["3.46.1.3"]);
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, ...lib, ...props }))).verdict).toBe("review");
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, ...props, ...lib, "org/sqlite/native/a.dll": "MZ nativf" }), get)).verdict).toBe("review");
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, ...lib, ...props, "org/sqlite/Evil.class": "java/lang/ProcessBuilder" }), get)).verdict).toBe("review");
    expect((await scanBytes("plugin", zip({ "plugin.yml": yml, ...lib }), get)).verdict).toBe("review");
  });
  it("checks packs", async () => {
    const meta = '{"pack":{"pack_format":46,"description":"x"}}';
    expect((await scanBytes("resourcepack", zip({ "pack.mcmeta": meta, "assets/minecraft/lang/en_us.json": "{}" }))).verdict).toBe("clean");
    expect((await scanBytes("datapack", zip({ "pack.mcmeta": meta, "data/x/function/a.mcfunction": "say hi" }))).verdict).toBe("clean");
    expect((await scanBytes("datapack", zip({ "pack.mcmeta": meta, "assets/x": "" }))).verdict).toBe("blocked");
    expect((await scanBytes("resourcepack", zip({ "pack.mcmeta": meta, "assets/a.exe": "MZ" }))).verdict).toBe("blocked");
    const nested = await scanBytes("resourcepack", zip({ "My Pack/pack.mcmeta": meta, "My Pack/assets/a.json": "{}" }));
    expect(nested.findings[0]!.text).toMatch(/inside a folder/);
  });
});

describe("markdown", () => {
  it("drops anything that could run", () => {
    const out = renderMarkdown(`<script>alert(1)</script><img src=x onerror=alert(1)><a href="javascript:alert(1)">a</a>[b](javascript:alert(1)) <a href="java&#115;cript:alert(1)">c</a><iframe src="https://x"></iframe><svg onload=alert(1)><p style="position:fixed">x</p>`);
    expect(out).not.toMatch(/<script|onerror|onload|<iframe|<svg|style=|href="\s*java/i);
  });
  it("keeps normal pages working", () => {
    const out = renderMarkdown('# Hi\n\n<center><img src="https://a.b/c.png" width="50%"></center>\n\n[x](https://e.com?a=1&b=2)\n\n```java\nint a;\n```');
    expect(out).toContain('width="50%"');
    expect(out).toContain('href="https://e.com?a=1&amp;b=2"');
    expect(out).toContain("language-java");
  });
});

describe("helpers", () => {
  it("shortens version lists", () => expect(compactVersions(["1.21.2", "1.21", "1.21.1", "1.19"], ["1.21.2", "1.21.1", "1.21", "1.20", "1.19"])).toEqual(["1.21–1.21.2", "1.19"]));
  it("makes addresses", () => { expect(slugify("RexHomes: Țară & Co")).toBe("rex-homes-tara-co"); });
  it("refuses paths that leave the pack", () => { for (const path of ["../a", "a/../b", "a//b", "a/", ""]) expect(() => buildZip([{ path, text: "" }]), path).toThrow(); });
});

describe("GitHub import", () => {
  const md = '<p align="center">\n  <img src=".github/icon.png" alt="X logo" width="128">\n</p>\n\n# X\n\nHomes for Paper. Set one, go back.\n\n<p>\n  <img src="https://img.shields.io/badge/a-b" alt="a">\n</p>\n\n![shot](docs/a.png) [guide](docs/g.md) [site](https://x.y)\n';
  it("keeps only what the page needs", () => {
    const out = cleanReadme(md, "o/r");
    expect(out.startsWith("Homes for Paper.")).toBe(true);
    expect(out).not.toMatch(/shields|icon\.png|# X/);
    expect(out).toContain("https://raw.githubusercontent.com/o/r/HEAD/docs/a.png");
    expect(out).toContain("(https://github.com/o/r/blob/HEAD/docs/g.md)");
    expect(out).toContain("(https://x.y)");
    expect(summaryFrom(out)).toBe("Homes for Paper. Set one, go back.");
  });
  it("reads addresses", () => {
    for (const a of ["https://github.com/o/r", "github.com/o/r.git", "o/r", "https://github.com/o/r/"]) expect(parseRepo(a)).toBe("o/r");
    for (const a of ["https://evil.com/o/r", "o", "o/r/../x", "http://127.0.0.1/a/b"]) expect(() => parseRepo(a), a).toThrow();
  });
  it("finds what a plugin needs", async () => {
    const r = await scanBytes("plugin", zip({ "plugin.yml": "name: A\napi-version: '1.21'\ndepend: [Vault]\nsoftdepend:\n  - PlaceholderAPI\n  - LuckPerms\n" }));
    expect(r.detected).toMatchObject({ api: "1.21", depends: [{ name: "Vault", required: true }, { name: "PlaceholderAPI", required: false }, { name: "LuckPerms", required: false }] });
  });
});

describe("page numbers", () => {
  it("shows the ends and the neighbours, with 0 for a gap", () => {
    expect(nearby(1, 3)).toEqual([1, 2, 3]);
    expect(nearby(5, 9)).toEqual([1, 0, 4, 5, 6, 0, 9]);
    expect(nearby(1, 9)).toEqual([1, 2, 0, 9]);
    expect(nearby(3, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(nearby(4, 9)).toEqual([1, 2, 3, 4, 5, 0, 9]);
  });
});
