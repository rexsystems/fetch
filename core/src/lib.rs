//! Everything about Fetch that doesn't need Cloudflare. It builds and tests on any machine.
pub mod catalog;
pub mod depends;
pub mod input;
pub mod made;
pub mod markdown;
pub mod mirrors;
pub mod model;
pub mod readme;
pub mod scan;
pub mod totp;
pub mod util;
pub mod views;
pub mod zip;

/// Something the person can fix, in words meant for them. Anything else is a bug and only gets logged.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail { pub status: u16, pub msg: String }
pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(status: u16, msg: impl Into<String>) -> Res<T> { Err(Fail { status, msg: msg.into() }) }
pub fn bad(msg: impl Into<String>) -> Fail { Fail { status: 400, msg: msg.into() } }
pub fn missing(msg: impl Into<String>) -> Fail { Fail { status: 404, msg: msg.into() } }
