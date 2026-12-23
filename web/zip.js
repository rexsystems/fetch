// Reads a few small files out of a jar or zip in the browser, to fill in the version form before anything is uploaded.
export async function peek(file, names) {
  const read = async (a, b) => new DataView(await file.slice(a, b).arrayBuffer());
  const from = Math.max(0, file.size - 65_557), tail = await read(from, file.size);
  let end = tail.byteLength - 22;
  while (end >= 0 && tail.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) return {};
  const size = tail.getUint32(end + 12, true), at = from + end - size, cd = await read(at, at + size), text = new TextDecoder(), out = {};
  for (let p = 0; p + 46 <= cd.byteLength && cd.getUint32(p, true) === 0x02014b50;) {
    const n = cd.getUint16(p + 28, true), name = text.decode(new Uint8Array(cd.buffer, p + 46, n));
    if (names.includes(name)) {
      const start = cd.getUint32(p + 42, true) + at - tail.getUint32(end + 16, true), packed = cd.getUint32(p + 20, true), head = await read(start, start + 30), body = start + 30 + head.getUint16(26, true) + head.getUint16(28, true);
      const blob = file.slice(body, body + packed);
      if (packed < 2 ** 20) out[name] = await (cd.getUint16(p + 10, true) === 8 ? new Response(blob.stream().pipeThrough(new DecompressionStream("deflate-raw"))) : new Response(blob)).text();
    }
    p += 46 + n + cd.getUint16(p + 30, true) + cd.getUint16(p + 32, true);
  }
  return out;
}

const yaml = (t, k) => t?.match(new RegExp(`^${k}\\s*:\\s*["']?([^"'#\\n]+)`, "m"))?.[1].trim();
const toml = (t, k) => t?.match(new RegExp(`^\\s*${k}\\s*=\\s*["']([^"']+)`, "m"))?.[1];
const json = (t) => { try { return JSON.parse(t); } catch { return null; } };
/** What the file says about itself: its version, what it runs on, and the lowest Minecraft version. */
export async function about(file) {
  const f = await peek(file, ["plugin.yml", "paper-plugin.yml", "bungee.yml", "velocity-plugin.json", "fabric.mod.json", "quilt.mod.json", "META-INF/mods.toml", "META-INF/neoforge.mods.toml", "modrinth.index.json"]);
  const yml = f["paper-plugin.yml"] ?? f["plugin.yml"] ?? f["bungee.yml"], fabric = json(f["fabric.mod.json"]), pack = json(f["modrinth.index.json"]), forge = f["META-INF/neoforge.mods.toml"] ?? f["META-INF/mods.toml"], vel = json(f["velocity-plugin.json"]);
  const on = new Set();
  if (f["plugin.yml"]) for (const l of ["paper", "spigot", "purpur"]) on.add(l);
  if (f["paper-plugin.yml"]) for (const l of ["paper", "purpur"]) on.add(l);
  if (yaml(yml, "folia-supported") === "true") on.add("folia");
  if (f["bungee.yml"]) on.add("bungeecord");
  if (vel) on.add("velocity");
  if (fabric) on.add("fabric");
  if (f["quilt.mod.json"]) on.add("quilt");
  if (f["META-INF/neoforge.mods.toml"]) on.add("neoforge");
  if (f["META-INF/mods.toml"]) on.add("forge");
  for (const [k, l] of [["fabric-loader", "fabric"], ["quilt-loader", "quilt"], ["neoforge", "neoforge"], ["forge", "forge"]]) if (pack?.dependencies?.[k]) on.add(l);
  const real = (v) => (v && !v.includes("$") ? String(v) : undefined);
  return { name: real(yaml(yml, "name")) ?? real(fabric?.name) ?? real(toml(forge, "displayName")) ?? real(vel?.name), number: real(yaml(yml, "version")) ?? real(fabric?.version) ?? real(toml(forge, "version")) ?? real(pack?.versionId) ?? real(vel?.version), loaders: [...on], from: yaml(yml, "api-version") ?? JSON.stringify(fabric?.depends?.minecraft ?? "").match(/\d+\.\d+(\.\d+)?/)?.[0] ?? pack?.dependencies?.minecraft };
}
