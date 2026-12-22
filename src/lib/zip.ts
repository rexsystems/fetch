import { inflateSync } from "fflate";
import { UserError } from "./util";

/** Random access to a file, so a 90 MB pack can be checked without loading it. */
export interface ByteSource {
  size: number;
  read(offset: number, length: number): Promise<Uint8Array>;
}

export const memorySource = (data: Uint8Array): ByteSource => ({
  size: data.length,
  read: async (o, l) => data.subarray(o, o + l),
});

export const r2Source = (bucket: R2Bucket, key: string, size: number): ByteSource => ({
  size,
  async read(offset, length) {
    const obj = await bucket.get(key, { range: { offset, length: Math.min(length, size - offset) } });
    if (!obj) throw new UserError("The uploaded file is missing. Upload it again.");
    return new Uint8Array(await obj.arrayBuffer());
  },
});

export interface ZipEntry {
  name: string;
  method: number;
  packed: number;
  size: number;
  offset: number;
  encrypted: boolean;
}

const BAD_ZIP = "This file isn't a zip archive we can read. Repack it and upload it again.";

export async function listZip(src: ByteSource): Promise<ZipEntry[]> {
  const tailLen = Math.min(src.size, 65557);
  if (tailLen < 22) throw new UserError(BAD_ZIP);
  const tail = await src.read(src.size - tailLen, tailLen);
  const tv = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
  let end = -1;
  for (let i = tail.length - 22; i >= 0; i--) {
    if (tv.getUint32(i, true) === 0x06054b50) { end = i; break; }
  }
  if (end < 0) throw new UserError(BAD_ZIP);
  const count = tv.getUint16(end + 10, true);
  const cdSize = tv.getUint32(end + 12, true);
  const cdOffset = tv.getUint32(end + 16, true);
  if (count === 0xffff || cdOffset === 0xffffffff) throw new UserError("Zip64 archives aren't supported. Repack it with fewer than 65,535 files.");
  const cdStart = src.size - tailLen + end - cdSize;
  const shift = cdStart - cdOffset; // bytes put in front of the archive
  if (cdStart < 0 || shift < 0 || cdSize > 16 * 1024 * 1024) throw new UserError(BAD_ZIP);
  const cd = await src.read(cdStart, cdSize);
  const v = new DataView(cd.buffer, cd.byteOffset, cd.byteLength);
  const dec = new TextDecoder();
  const out: ZipEntry[] = [];
  let p = 0;
  for (let i = 0; i < count; i++) {
    if (p + 46 > cd.length || v.getUint32(p, true) !== 0x02014b50) throw new UserError(BAD_ZIP);
    const n = v.getUint16(p + 28, true), x = v.getUint16(p + 30, true), k = v.getUint16(p + 32, true);
    out.push({
      name: dec.decode(cd.subarray(p + 46, p + 46 + n)),
      encrypted: (v.getUint16(p + 8, true) & 1) === 1,
      method: v.getUint16(p + 10, true),
      packed: v.getUint32(p + 20, true),
      size: v.getUint32(p + 24, true),
      offset: v.getUint32(p + 42, true) + shift,
    });
    p += 46 + n + x + k;
  }
  return out;
}

export async function readEntry(src: ByteSource, e: ZipEntry, max = 8 * 1024 * 1024): Promise<Uint8Array> {
  if (e.size > max) throw new UserError(`${e.name} is too large to check.`);
  const head = await src.read(e.offset, 30);
  const v = new DataView(head.buffer, head.byteOffset, head.byteLength);
  if (head.length < 30 || v.getUint32(0, true) !== 0x04034b50) throw new UserError(BAD_ZIP);
  const data = await src.read(e.offset + 30 + v.getUint16(26, true) + v.getUint16(28, true), e.packed);
  if (e.method === 0) return data;
  if (e.method !== 8) throw new UserError(`${e.name} uses a compression type we can't check.`);
  try {
    return inflateSync(data, { out: new Uint8Array(e.size) });
  } catch {
    throw new UserError(BAD_ZIP);
  }
}
