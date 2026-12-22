//! Reads zip archives in pieces, so a 90 MB pack can be checked without loading it.
use crate::{Fail, Res, bad};
use std::borrow::Cow;

pub trait Source {
    fn size(&self) -> u64;
    fn read(&self, offset: u64, len: u64) -> impl Future<Output = Res<Cow<'_, [u8]>>>;
}

impl Source for [u8] {
    fn size(&self) -> u64 { self.len() as u64 }
    async fn read(&self, offset: u64, len: u64) -> Res<Cow<'_, [u8]>> {
        let (a, b) = (offset as usize, (offset.saturating_add(len) as usize).min(self.len()));
        self.get(a..b).map(Cow::Borrowed).ok_or_else(broken)
    }
}
impl Source for Vec<u8> {
    fn size(&self) -> u64 { self.len() as u64 }
    async fn read(&self, offset: u64, len: u64) -> Res<Cow<'_, [u8]>> { self.as_slice().read(offset, len).await }
}

#[derive(Debug, Clone)]
pub struct Entry { pub name: String, pub method: u16, pub packed: u64, pub size: u64, pub offset: u64, pub encrypted: bool }

fn broken() -> Fail { bad("This file isn't a zip archive we can read. Repack it and upload it again.") }
fn u16_at(b: &[u8], i: usize) -> Res<u64> { b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u64).ok_or_else(broken) }
fn u32_at(b: &[u8], i: usize) -> Res<u64> { b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64).ok_or_else(broken) }

pub async fn list<S: Source + ?Sized>(src: &S) -> Res<Vec<Entry>> {
    let tail_len = src.size().min(65_557);
    if tail_len < 22 { return Err(broken()) }
    let tail = src.read(src.size() - tail_len, tail_len).await?;
    let end = memchr::memmem::rfind(&tail[..tail.len() - 18], b"PK\x05\x06").ok_or_else(broken)?;
    let (count, cd_size, cd_offset) = (u16_at(&tail, end + 10)?, u32_at(&tail, end + 12)?, u32_at(&tail, end + 16)?);
    if count == 0xffff || cd_offset == 0xffff_ffff { return Err(bad("Zip64 archives aren't supported. Repack it with fewer than 65,535 files.")) }
    let cd_start = (src.size() - tail_len + end as u64).checked_sub(cd_size).ok_or_else(broken)?;
    let shift = cd_start.checked_sub(cd_offset).ok_or_else(broken)?; // bytes put in front of the archive
    if cd_size > 16 * 1024 * 1024 { return Err(broken()) }
    let cd = src.read(cd_start, cd_size).await?;
    let mut out = Vec::with_capacity(count as usize);
    let mut p = 0;
    for _ in 0..count {
        if u32_at(&cd, p)? != 0x0201_4b50 { return Err(broken()) }
        let (n, x, k) = (u16_at(&cd, p + 28)? as usize, u16_at(&cd, p + 30)? as usize, u16_at(&cd, p + 32)? as usize);
        out.push(Entry {
            name: String::from_utf8_lossy(cd.get(p + 46..p + 46 + n).ok_or_else(broken)?).into_owned(),
            encrypted: u16_at(&cd, p + 8)? & 1 == 1,
            method: u16_at(&cd, p + 10)? as u16,
            packed: u32_at(&cd, p + 20)?,
            size: u32_at(&cd, p + 24)?,
            offset: u32_at(&cd, p + 42)? + shift,
        });
        p += 46 + n + x + k;
    }
    Ok(out)
}

pub async fn read<S: Source + ?Sized>(src: &S, e: &Entry, max: u64) -> Res<Vec<u8>> {
    if e.size > max { return Err(bad(format!("{} is too large to check.", e.name))) }
    let head = src.read(e.offset, 30).await?;
    if head.len() < 30 || u32_at(&head, 0)? != 0x0403_4b50 { return Err(broken()) }
    let start = e.offset + 30 + u16_at(&head, 26)? + u16_at(&head, 28)?;
    let data = src.read(start, e.packed).await?;
    match e.method {
        0 => Ok(data.into_owned()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&data, e.size as usize).map_err(|_| broken()),
        _ => Err(bad(format!("{} uses a compression type we can't check.", e.name))),
    }
}

/// Packs files the AI wrote.
pub fn build(files: &[(String, Vec<u8>)]) -> Res<Vec<u8>> {
    let mut list = Vec::with_capacity(files.len());
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    for (raw, data) in files {
        let path = raw.replace('\\', "/");
        let path = path.strip_prefix("./").unwrap_or(&path).trim_start_matches('/');
        if path.len() > 200 || path.split('/').any(|s| matches!(s, "" | "." | "..")) { return Err(bad(format!("\"{raw}\" isn't a usable path."))) }
        if !seen.insert(path.to_string()) { return Err(bad(format!("\"{path}\" is in the list twice."))) }
        total += data.len();
        if total > 8 * 1024 * 1024 { return Err(Fail { status: 413, msg: "That's over 8 MB. Build the zip yourself and use create_upload_link.".into() }) }
        list.push((path.to_string(), &data[..]));
    }
    Ok(pack(&list))
}

/// The archive itself, with no questions asked about the names.
pub fn pack(files: &[(String, &[u8])]) -> Vec<u8> {
    let (mut out, mut cd) = (Vec::new(), Vec::new());
    for (path, data) in files {
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let mut meta = Vec::with_capacity(26);
        for v in [20u16, 0x0800, 8, 0, 0x21] { meta.extend(v.to_le_bytes()) } // 0x21: 1 January 1980, so the same files give the same zip
        for v in [crc32(data), packed.len() as u32, data.len() as u32] { meta.extend(v.to_le_bytes()) }
        for v in [path.len() as u16, 0] { meta.extend(v.to_le_bytes()) }
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&meta);
        out.extend(path.as_bytes());
        out.extend(packed);
        cd.extend(b"PK\x01\x02\x14\x00");
        cd.extend(&meta);
        cd.extend([0; 10]);
        cd.extend(at.to_le_bytes());
        cd.extend(path.as_bytes());
    }
    let (n, at) = (files.len() as u16, out.len() as u32);
    out.extend(&cd);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend((cd.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut k) = (i as u32, 0);
            while k < 8 { c = if c & 1 == 1 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 }; k += 1 }
            t[i] = c;
            i += 1;
        }
        t
    };
    !data.iter().fold(!0, |c, b| TABLE[((c ^ *b as u32) & 255) as usize] ^ c >> 8)
}
