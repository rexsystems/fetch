//! The rules for what people and AIs may type in.
use crate::catalog::*;
use crate::model::{Links, NewProject, ProjectPatch, VersionPatch};
use crate::util::{cut, size};
use crate::{Fail, Res, bad};

fn sized(what: &str, v: &str, min: usize, max: usize) -> Res<String> {
    let v = v.trim();
    let n = v.chars().count();
    if n < min { return Err(bad(format!("{what} at least {min} characters."))) }
    if n > max { return Err(bad(format!("{what} at most {max} characters."))) }
    Ok(v.to_string())
}
fn link(v: &str) -> Res<String> {
    let v = v.trim();
    if v.is_empty() || (v.starts_with("https://") && v.len() > 8 && v.len() <= 300 && !v.contains(|c: char| c.is_whitespace() || "\"'<>".contains(c))) { Ok(v.into()) } else { Err(bad("Links have to start with https://")) }
}

pub fn categories(kind: Kind, list: &[String]) -> Res<Vec<String>> {
    if list.len() > 4 { return Err(bad("Pick up to 4 categories.")) }
    let mut out: Vec<String> = vec![];
    for c in list {
        if kind.category(c).is_none() { return Err(bad(format!("\"{c}\" isn't a category for {}. Use: {}.", kind.many().to_lowercase(), kind.categories().iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))) }
        if !out.contains(c) { out.push(c.clone()) }
    }
    Ok(out)
}

pub fn patch(kind: Kind, p: ProjectPatch) -> Res<ProjectPatch> {
    let one_of = |list: &[(&str, &str)], v: String, what: &str| if list.iter().any(|x| x.0 == v) { Ok(v) } else { Err(bad(format!("\"{v}\" isn't {what}. Use: {}.", list.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))) };
    Ok(ProjectPatch {
        title: p.title.map(|v| sized("A title needs", &v, 3, 64)).transpose()?,
        summary: p.summary.map(|v| sized("A summary needs", &v, 10, 200)).transpose()?,
        body: p.body.map(|v| if v.len() > 60_000 { Err(bad("Descriptions can be up to 60,000 characters.")) } else { Ok(v) }).transpose()?,
        categories: p.categories.map(|v| categories(kind, &v)).transpose()?,
        license: p.license.map(|v| one_of(LICENSES, v, "a license we know")).transpose()?,
        links: p.links.map(|l| Ok::<_, Fail>(Links { source: link(&l.source)?, issues: link(&l.issues)?, wiki: link(&l.wiki)?, discord: link(&l.discord)? })).transpose()?,
        ai: p.ai.map(|v| one_of(AI, v, "an AI label")).transpose()?,
        ai_note: p.ai_note.map(|v| sized("The AI note takes", &v, 0, 300)).transpose()?,
        side: p.side.map(|v| if kind != Kind::Mod { Err(bad("Only mods say where they have to be installed.")) } else if side(&v).is_some() { Ok(v) } else { Err(bad(format!("\"{v}\" isn't a side. Use: {}.", SIDES.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))) }).transpose()?,
    })
}

pub fn new_project(p: NewProject) -> Res<NewProject> {
    let page = patch(p.r#type, p.page)?;
    if page.title.is_none() { return Err(bad("Give it a title.")) }
    if page.summary.is_none() { return Err(bad("Write a summary of at least 10 characters.")) }
    if page.ai.is_none() { return Err(bad("Say if AI was used: none, assisted or generated.")) }
    Ok(NewProject { page, ..p })
}

pub fn version(kind: Kind, v: VersionPatch, known: &[String]) -> Res<VersionPatch> {
    if let Some(n) = &v.number && (n.is_empty() || n.len() > 32 || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))) {
        return Err(bad(if n.is_empty() { "Give the version a number, like 1.0.0." } else { "Version numbers can use letters, numbers, dots, dashes, plus signs and underscores, up to 32 characters." }))
    }
    if let Some(c) = &v.channel && !CHANNELS.iter().any(|x| x.0 == c) { return Err(bad("The channel is release, beta or alpha.")) }
    if v.changelog.as_ref().is_some_and(|c| c.len() > 30_000) { return Err(bad("Changelogs can be up to 30,000 characters.")) }
    let ok = kind.loaders();
    let loaders = v.loaders.map(|l| if ok.is_empty() { Ok(vec![]) } else {
        match l.iter().find(|x| !ok.contains(&x.as_str())) { Some(b) => Err(bad(format!("\"{b}\" isn't something a {} runs on. Use: {}.", kind.one().to_lowercase(), ok.join(", ")))), None => Ok(l) }
    }).transpose()?;
    if let Some(g) = &v.game_versions {
        if g.is_empty() { return Err(bad("Pick at least one Minecraft version.")) }
        if let Some(b) = g.iter().find(|x| !known.contains(x)) { return Err(bad(format!("\"{b}\" isn't a Minecraft release we know. The newest is {}.", known[0]))) }
    }
    Ok(VersionPatch { loaders, ..v })
}

pub fn file_name(kind: Kind, name: &str) -> Res<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let base: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || "_.+-()[] ".contains(c) { c } else { '_' }).collect();
    let base = cut(base.trim_start_matches('.'), 100);
    let ext = kind.ext();
    if base.len() <= ext.len() || !base.to_ascii_lowercase().ends_with(ext) { return Err(bad(format!("{} are uploaded as a {ext} file.", kind.many()))) }
    Ok(base.to_string())
}
pub fn file_size(kind: Kind, n: u64) -> Res<()> {
    if n == 0 { return Err(bad("The file is empty.")) }
    if n > kind.max_file() { return Err(Fail { status: 413, msg: format!("The file is {}. The limit is {}.", size(n as i64), size(kind.max_file() as i64)) }) }
    Ok(())
}

pub fn image(b: &[u8]) -> Res<(&'static str, &'static str)> {
    if b.len() > MAX_IMAGE { return Err(Fail { status: 413, msg: "Images can be up to 4 MB.".into() }) }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") { Ok(("png", "image/png")) } else if b.starts_with(b"\xff\xd8\xff") { Ok(("jpg", "image/jpeg")) }
    else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") { Ok(("gif", "image/gif")) } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") { Ok(("webp", "image/webp")) }
    else { Err(bad("Use a PNG, JPG, WebP or GIF image.")) }
}

const RESERVED: &[&str] = &["admin", "administrator", "moderator", "mod", "staff", "support", "system", "official", "root", "api", "mojang", "minecraft", "rexsystems", "rex", "null", "undefined"];
pub fn username(s: &str) -> Res<()> {
    if !(3..=24).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') { return Err(bad("Usernames are 3 to 24 letters, numbers, dashes or underscores.")) }
    if RESERVED.contains(&s.to_ascii_lowercase().as_str()) { return Err(bad("That username is reserved. Pick another one.")) }
    Ok(())
}
pub fn password(s: &str) -> Res<()> {
    match s.chars().count() { 0..10 => Err(bad("Use a password with at least 10 characters.")), 201.. => Err(bad("Passwords can be up to 200 characters.")), _ => Ok(()) }
}
pub fn email(s: &str) -> Res<String> {
    let s = s.trim();
    let ok = s.len() <= 200 && s.is_ascii() && !s.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'<>(),;:\\[]".contains(c));
    match s.split_once('@') {
        Some((a, d)) if ok && !a.is_empty() && !d.contains('@') && d.contains('.') && d.split('.').all(|p| !p.is_empty() && !p.starts_with('-') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) => Ok(format!("{a}@{}", d.to_ascii_lowercase())),
        _ => Err(bad("That doesn't look like an email address.")),
    }
}
pub fn list_name(s: &str) -> Res<String> { sized("List names take", s, 2, 60) }

/// Where to go after logging in. Only pages of our own.
pub fn next(s: &str) -> &str { if s.starts_with('/') && !s.starts_with("//") && !s.contains(|c: char| c == '\\' || c.is_whitespace() || c.is_control()) { s } else { "/manage" } }

/// The words to search for, ready for the full-text index.
pub fn search_terms(q: &str) -> Option<String> {
    let t: Vec<String> = q.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).take(8).map(|t| format!("\"{t}\"*")).collect();
    (!t.is_empty()).then(|| t.join(" "))
}
