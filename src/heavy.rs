//! Work that takes more than a moment: scrambling passwords, reading uploaded files, imports and the AI's tools.
use crate::core::*;
use crate::projects::Scanned;
use crate::remote::Maven;
use crate::{auth, auto, depends, mcp, mirrors, remote};
use fetch_core::catalog::Kind;
use fetch_core::scan::{self, Detected, Finding, Level, NoLibrary, Report, scan};
use fetch_core::util::hex;
use fetch_core::zip::Source;
use fetch_core::{Fail, bad};
use futures_util::StreamExt;
use serde::Serialize;
use sha1::Sha1;
use sha2::{Digest, Sha512};
use std::borrow::Cow;
use worker::*;

#[durable_object]
pub struct Heavy { env: Env }

impl DurableObject for Heavy {
    fn new(_: State, env: Env) -> Self { Heavy { env } }
    async fn fetch(&self, mut req: Request) -> Result<Response> {
        match run(&self.env, &mut req).await {
            Ok(r) => Ok(r),
            Err(Oops::Said(Fail { status, msg })) => Response::error(msg, status),
            Err(Oops::Bug(m)) => { console_error!("heavy {}: {m}", req.path()); Response::error(m, 500) }
        }
    }
}
fn json(v: &impl Serialize) -> Res<Response> { Ok(Response::from_json(v)?) }

async fn run(env: &Env, req: &mut Request) -> Res<Response> {
    let c = Core::new(env.clone())?;
    match req.path().as_str() {
        "/derive" => { let (p, s, n): (String, String, u32) = req.json().await?; json(&auth::derive(&p, &s, n).await?) }
        "/scan" => { let (kind, key, size): (Kind, String, u64) = req.json().await?; json(&check(&c, kind, &key, size).await?) }
        "/hash" => { let (key, size): (String, u64) = req.json().await?; let (a, b, _) = hashes(&c, &key, size, false).await?; json(&(a, b)) }
        "/mirror" => json(&mirrors::step(&c).await?),
        "/names" => json(&depends::read_some(&c).await?),
        "/import" => { let id: String = req.json().await?; json(&remote::import(&c, &id).await?) }
        "/sync" => { let only: String = req.json().await?; auto::sync(&c, &only).await?; json(&true) }
        "/mcp" => {
            let user = req.headers().get("X-User")?.unwrap_or_default();
            let Some(u) = auth::user_by_id(&c, &user).await? else { return stop(403, "This account isn't available.") };
            mcp::handle(&c, &u, &req.text().await?).await
        }
        p => Err(Oops::Bug(format!("nothing at {p}"))),
    }
}

/// Reads the file once for both hashes, and keeps it if the check needs all of it.
async fn hashes(c: &Core, key: &str, size: u64, keep: bool) -> Res<(String, String, Vec<u8>)> {
    let Some(o) = c.files()?.get(key).execute().await? else { return stop(404, "The uploaded file is missing. Upload it again.") };
    let (mut a, mut b, mut data) = (Sha512::new(), Sha1::new(), Vec::with_capacity(if keep { size as usize } else { 0 }));
    let Some(body) = o.body() else { return stop(404, "The uploaded file is missing. Upload it again.") };
    let mut s = body.stream()?;
    while let Some(part) = s.next().await { let part = part?; a.update(&part); b.update(&part); if keep { data.extend(part) } }
    Ok((hex(&a.finalize()), hex(&b.finalize()), data))
}

struct Stored { bucket: Bucket, key: String, size: u64 }
impl Source for Stored {
    fn size(&self) -> u64 { self.size }
    async fn read(&self, offset: u64, len: u64) -> fetch_core::Res<Cow<'_, [u8]>> {
        if len == 0 { return Ok(Cow::Borrowed(&[])) }
        let gone = || bad("The uploaded file is missing. Upload it again.");
        if offset >= self.size { return Err(bad("This file isn't a zip archive we can read. Repack it and upload it again.")) }
        let o = self.bucket.get(&self.key).range(Range::OffsetWithLength { offset, length: len.min(self.size - offset) }).execute().await.map_err(|_| gone())?.ok_or_else(gone)?;
        let b = o.body().ok_or_else(gone)?.bytes().await.map_err(|_| gone())?;
        Ok(Cow::Owned(b))
    }
}

/// Only what the file says about itself, read a piece at a time.
pub async fn describe(c: &Core, kind: Kind, key: &str, size: u64) -> Res<Detected> { Ok(scan::describe(kind, &Stored { bucket: c.files()?, key: key.into(), size }).await?) }

async fn check(c: &Core, kind: Kind, key: &str, size: u64) -> Res<Scanned> {
    let (sha512, sha1, data) = hashes(c, key, size, kind.is_jar()).await?;
    let mut report: Report = if kind.is_jar() { scan(kind, &data, &Maven).await } else { scan(kind, &Stored { bucket: c.files()?, key: key.into(), size }, &NoLibrary).await };
    if report.verdict != "blocked" && !report.detected.contents.is_empty() { remote::name_parts(c, &mut report.detected.contents).await }
    if report.verdict == "blocked" && report.findings.is_empty() { report.findings.push(Finding { level: Level::Block, text: "The automatic check couldn't finish".into(), r#where: None }) }
    Ok(Scanned { sha512, sha1, report })
}
