//! Which plugins Fetch brings here itself, and what it may take. The author can claim every one of them.
use crate::catalog::LICENSES;
use crate::{Res, bad, readme};

/// The ones most other plugins ask for. VaultUnlocked isn't here because its file calls itself Vault too.
pub const POPULAR: &[(&str, &str)] = &[
    ("github", "MilkBowl/Vault"), ("modrinth", "placeholderapi"), ("modrinth", "luckperms"), ("modrinth", "essentialsx"), ("modrinth", "worldedit"), ("modrinth", "worldguard"), ("modrinth", "tab-was-taken"), ("modrinth", "discordsrv"),
    ("modrinth", "viaversion"), ("modrinth", "viabackwards"), ("modrinth", "geyser"), ("modrinth", "chunky"), ("modrinth", "multiverse-core"), ("modrinth", "packetevents"), ("modrinth", "decentholograms"), ("modrinth", "skinsrestorer"), ("modrinth", "bentobox"),
];
/// Only licenses that let anyone pass the file on, for any purpose.
pub fn may_share(license: &str) -> bool { license != "ARR" && !license.contains("-NC") && LICENSES.iter().any(|l| l.0 == license) }

/// Reads a link to Modrinth or GitHub.
pub fn source(link: &str) -> Res<(&'static str, String)> {
    let link = link.trim();
    let bare = link.strip_prefix("https://").unwrap_or(link).trim_start_matches("www.");
    if let Some(path) = bare.strip_prefix("modrinth.com/") {
        let slug = path.split(['?', '#']).next().unwrap_or("").split('/').nth(1).unwrap_or("");
        return if (1..=64).contains(&slug.len()) && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) { Ok(("modrinth", slug.to_lowercase())) } else { Err(bad("That isn't a link to a project on Modrinth.")) };
    }
    if !bare.starts_with("github.com/") { return Err(bad("Paste a link to a project on modrinth.com or github.com.")) }
    Ok(("github", readme::parse_repo(link)?))
}

/// The newest version for each loader, oldest first. Releases when there are any. `list` has the newest first: its channel and loaders.
pub fn newest(list: &[(&str, Vec<&str>)]) -> Vec<usize> {
    let stable = list.iter().any(|v| v.0 == "release");
    let (mut have, mut out): (Vec<&str>, Vec<usize>) = (vec![], vec![]);
    for (n, (channel, loaders)) in list.iter().enumerate() {
        if stable && *channel != "release" { continue }
        if loaders.iter().any(|l| !have.contains(l)) { out.push(n); have.extend(loaders.iter().filter(|l| !have.contains(l)).copied().collect::<Vec<_>>()) }
    }
    out.reverse();
    out
}
/// A version number the way Fetch takes them.
pub fn number(s: &str) -> String { s.trim().chars().map(|c| if c.is_ascii_alphanumeric() || "_.+-".contains(c) { c } else { '-' }).take(32).collect() }

/// Where the code to claim a project can be, in the repository's main branch.
pub const PROOF: &[&str] = &[".github/fetch.txt", "fetch.txt"];
pub fn proves(file: &str, code: &str) -> bool { code.len() > 20 && file.split_whitespace().any(|w| w == code) }
