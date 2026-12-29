//! Reads every file someone uploads. This is a filter for what a person should look at, not an antivirus:
//! "review" sends the file to a moderator, only known malware and broken files are blocked outright.
use crate::catalog::Kind;
use crate::zip::{self, Entry, Source};
use crate::{Fail, Res};
use memchr::memmem;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level { Block, Review, Info }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding { pub level: Level, pub text: String, #[serde(default, skip_serializing_if = "Option::is_none")] pub r#where: Option<String> }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dependency { pub name: String, pub required: bool }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Detected {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<String>,
    /// The lowest Minecraft version it says it supports.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub api: Option<String>,
    #[serde(default)] pub loaders: Vec<String>,
    #[serde(default)] pub depends: Vec<Dependency>,
    /// What other files call it when they need it: the plugin's name, or the ids of the mods in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub names: Vec<String>,
    /// Where a mod says it has to be installed, when it says so.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub side: Option<String>,
    /// What a modpack is made of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub contents: Vec<Part>,
}
/// One mod, resource pack or shader in a modpack.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String, pub file: String, pub kind: String,
    /// Its page, here or on Modrinth.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub url: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub optional: bool,
    /// The file is in the pack itself instead of being downloaded from its author.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub bundled: bool,
    /// Only used to find the name and the page.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub modrinth: String, #[serde(default, skip_serializing_if = "String::is_empty")] pub sha512: String,
}
pub const MAX_PARTS: usize = 600;
/// "sodium-fabric-0.5.8+mc1.20.jar" is Sodium, until something better is known.
fn plain_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |f| f.0);
    let version = |w: &str| w.trim_start_matches(['v', 'V']).starts_with(|c: char| c.is_ascii_digit()) || ["fabric", "forge", "neoforge", "quilt"].contains(&w.to_ascii_lowercase().as_str()) || w.to_ascii_lowercase().strip_prefix("mc").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let words: Vec<&str> = stem.split(['-', '_', '+', ' ']).filter(|w| !w.is_empty()).take_while(|w| !version(w)).collect();
    let name = if words.is_empty() { stem.to_string() } else { words.join(" ") };
    let mut c = name.chars();
    c.next().map(|a| a.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
fn part(path: &str) -> Option<Part> {
    let (folder, file) = path.split_once('/')?;
    let kind = match folder { "mods" => "mod", "resourcepacks" => "resourcepack", "shaderpacks" => "shader", "datapacks" => "datapack", _ => return None };
    // Shaders keep their settings in a text file next to them. Mods that are switched off end in ".disabled".
    if file.is_empty() || file.contains('/') || !matches!(ext(file).as_str(), "jar" | "zip") { return None }
    Some(Part { name: plain_name(file), file: file.into(), kind: kind.into(), ..Default::default() })
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report { pub verdict: String, pub findings: Vec<Finding>, pub detected: Detected }

/// Gets the official jar of a library, or nothing. Passed in, so the checks can run without a network.
pub trait Library { fn get(&self, path: &str, version: &str) -> impl Future<Output = Option<Vec<u8>>>; }
pub struct NoLibrary;
impl Library for NoLibrary { async fn get(&self, _: &str, _: &str) -> Option<Vec<u8>> { None } }

/// Libraries that a lot of plugins bundle, and that would be flagged every time.
const LIBRARIES: &[(&str, &str, &[&str])] = &[("org/sqlite/", "org/xerial/sqlite-jdbc", &["META-INF/maven/org.xerial/sqlite-jdbc/pom.properties", "sqlite-jdbc.properties"])];
const PROGRAMS: &[&str] = &["exe", "dll", "so", "dylib", "bat", "cmd", "ps1", "sh", "vbs", "scr", "msi", "com", "lnk"];
const MAX_TOTAL: u64 = 120 << 20;
const MAX_ENTRY: u64 = 8 << 20;

struct Found { list: Vec<Finding> }
impl Found {
    fn add(&mut self, level: Level, text: impl Into<String>, at: Option<&str>) {
        let text = text.into();
        if !self.list.iter().any(|f| f.text == text) { self.list.push(Finding { level, text, r#where: at.map(str::to_string) }) }
    }
}

pub async fn scan<S: Source + ?Sized>(kind: Kind, src: &S, lib: &impl Library) -> Report {
    let mut f = Found { list: vec![] };
    let mut detected = Detected::default();
    if let Err(e) = run(kind, src, lib, &mut f, &mut detected).await { f.add(Level::Block, e.msg, None) }
    let has = |l| f.list.iter().any(|x| x.level == l);
    let verdict = if has(Level::Block) { "blocked" } else if has(Level::Review) { "review" } else { "clean" };
    Report { verdict: verdict.into(), findings: f.list, detected }
}

async fn run<S: Source + ?Sized>(kind: Kind, src: &S, lib: &impl Library, f: &mut Found, d: &mut Detected) -> Result<(), Fail> {
    let entries = zip::list(src).await?;
    let mut total = 0;
    for e in &entries {
        total += e.size;
        let n = e.name.as_bytes();
        if e.name.split(['/', '\\']).any(|s| s == "..") || matches!(n.first(), Some(b'/' | b'\\')) || (n.len() > 1 && n[0].is_ascii_alphabetic() && n[1] == b':') {
            f.add(Level::Block, "Has a path that would unpack outside its folder", Some(&e.name));
        }
        if e.encrypted { f.add(Level::Block, "Has password-protected files", Some(&e.name)) }
    }
    if total > 2 << 30 || (total > 200 << 20 && total / src.size().max(1) > 200) { f.add(Level::Block, "Unpacks to an unreasonable size", None) }
    match kind {
        Kind::Plugin => { read_plugin(src, &entries, f, d).await?; code(src, &entries, lib, f).await }
        Kind::Mod => { read_mod(src, &entries, f, d).await?; code(src, &entries, lib, f).await }
        Kind::Modpack => read_modpack(src, &entries, f, d).await,
        _ => read_pack(kind, src, &entries, f).await,
    }
}

fn ext(name: &str) -> String { name.rsplit('/').next().unwrap_or("").rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default() }
fn text(b: Vec<u8>) -> String { String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string() }
fn find<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> { entries.iter().find(|e| e.name == name) }
fn is_mc(v: &str) -> bool { v.contains('.') && v.len() < 12 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) }
/// The first Minecraft version mentioned in a range like ">=1.21" or "[1.21,)".
fn first_mc(s: &str) -> Option<String> { s.split(|c: char| !c.is_ascii_digit() && c != '.').map(|p| p.trim_matches('.')).find(|p| is_mc(p)).map(str::to_string) }

// ---------------------------------------------------------------- what the author says about it

/// One top-level value from a YAML file. Enough for plugin.yml, which is flat.
fn yaml<'a>(yml: &'a str, key: &str) -> Option<&'a str> {
    let v = yml.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix(':'))?.trim();
    let v = match v.as_bytes().first() {
        Some(q @ (b'"' | b'\'')) => v[1..].split(*q as char).next()?,
        _ => v.split(" #").next()?.trim(),
    };
    (!v.is_empty() && !v.starts_with('#')).then_some(v)
}
/// Reads "depend: [A, B]" and the dashed form.
fn yaml_list(yml: &str, key: &str) -> Vec<String> {
    let mut lines = yml.lines().skip_while(|l| l.strip_prefix(key).is_none_or(|r| !r.trim_start().starts_with(':')));
    let Some(first) = lines.next() else { return vec![] };
    let rest = first.split_once(':').unwrap().1.trim();
    let items: Vec<&str> = if let Some(x) = rest.strip_prefix('[') { x.split(']').next().unwrap_or("").split(',').collect() }
        else { lines.map_while(|l| l.trim_start().strip_prefix('-')).collect() };
    items.into_iter().map(|x| x.split('#').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_string())
        .filter(|x| (1..=40).contains(&x.len()) && x.chars().all(|c| c.is_ascii_alphanumeric() || "_ .-".contains(c))).take(20).collect()
}
/// Reads the "dependencies" of a paper-plugin.yml: names under "server" and "bootstrap", required unless they say otherwise.
fn paper_deps(yml: &str) -> Vec<Dependency> {
    let mut out: Vec<Dependency> = vec![];
    let mut above: Vec<usize> = vec![];
    let lines = yml.lines().skip_while(|l| l.split('#').next().unwrap_or("").trim_end() != "dependencies:").skip(1).filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).take_while(|l| l.starts_with([' ', '\t']));
    for l in lines {
        let deep = l.len() - l.trim_start().len();
        while above.last().is_some_and(|d| *d >= deep) { above.pop(); }
        above.push(deep);
        let Some((key, value)) = l.trim().split_once(':') else { continue };
        let no = |v: &str| v.split(['#', ',', '}']).next().unwrap_or("").trim() == "false";
        match above.len() {
            2 => {
                let name = key.trim().trim_matches(['"', '\'']).to_string();
                let required = !value.split_once("required:").is_some_and(|r| no(r.1));
                if (1..=40).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "_ .-".contains(c)) && out.len() < 40 { out.push(Dependency { name, required }) }
            }
            3 if key == "required" && no(value) => if let Some(d) = out.last_mut() { d.required = false },
            _ => {}
        }
    }
    // Both lists can have the same plugin.
    let mut one: Vec<Dependency> = vec![];
    for d in out { match one.iter_mut().find(|x| x.name == d.name) { Some(x) => x.required |= d.required, None => one.push(d) } }
    one
}
fn deps(names: Vec<String>, required: bool) -> impl Iterator<Item = Dependency> { names.into_iter().map(move |name| Dependency { name, required }) }

async fn read_plugin<S: Source + ?Sized>(src: &S, entries: &[Entry], f: &mut Found, d: &mut Detected) -> Res<()> {
    let (paper, bukkit, bungee, velocity) = (find(entries, "paper-plugin.yml"), find(entries, "plugin.yml"), find(entries, "bungee.yml"), find(entries, "velocity-plugin.json"));
    let mut folia = false;
    for e in [paper, bukkit, bungee].into_iter().flatten() {
        let yml = text(zip::read(src, e, 512 << 10).await?);
        let own = |k| yaml(&yml, k).map(str::to_string);
        d.names.extend(own("name"));
        d.name = d.name.take().or_else(|| own("name"));
        d.version = d.version.take().or_else(|| own("version").filter(|v| !v.contains('$')));
        d.description = d.description.take().or_else(|| own("description"));
        d.api = d.api.take().or_else(|| own("api-version").filter(|v| is_mc(v)));
        if d.depends.is_empty() { d.depends = deps(yaml_list(&yml, "depend"), true).chain(deps(yaml_list(&yml, "softdepend"), false)).collect() }
        // Paper's own file and BungeeCord's write them differently.
        if d.depends.is_empty() { d.depends = match e.name.as_str() { "paper-plugin.yml" => paper_deps(&yml), "bungee.yml" => deps(yaml_list(&yml, "depends"), true).chain(deps(yaml_list(&yml, "softDepends"), false)).collect(), _ => vec![] } }
        folia |= yaml(&yml, "folia-supported") == Some("true");
    }
    if let Some(e) = velocity {
        match serde_json::from_slice::<serde_json::Value>(&zip::read(src, e, 512 << 10).await?) {
            Ok(j) => {
                let get = |k: &str| j[k].as_str().map(str::to_string);
                d.name = d.name.take().or_else(|| get("name")).or_else(|| get("id"));
                d.version = d.version.take().or_else(|| get("version"));
                d.names.extend(get("id"));
                if d.depends.is_empty() { d.depends = j["dependencies"].as_array().into_iter().flatten().filter_map(|x| Some(Dependency { name: x["id"].as_str()?.to_string(), required: x["optional"] != true })).take(40).collect() }
            }
            Err(_) => f.add(Level::Info, "velocity-plugin.json isn't valid JSON", None),
        }
    }
    let mut add = |on: bool, list: &[&str]| if on { d.loaders.extend(list.iter().map(|s| s.to_string())) };
    add(folia, &["folia"]);
    add(velocity.is_some(), &["velocity"]);
    add(bukkit.is_some(), &["paper", "spigot", "purpur"]);
    add(bukkit.is_none() && paper.is_some(), &["paper", "purpur"]);
    add(bungee.is_some(), &["bungeecord"]);
    tidy(&mut d.names);
    if d.loaders.is_empty() { f.add(Level::Block, "Not a plugin: there is no plugin.yml, paper-plugin.yml, bungee.yml or velocity-plugin.json at the top level", None) }
    Ok(())
}

/// Names once each, whatever their case, without the ones a build forgot to fill in.
fn tidy(names: &mut Vec<String>) {
    let mut seen: Vec<String> = vec![];
    names.retain(|n| { let l = n.to_ascii_lowercase(); let ok = !n.contains('$') && (1..=64).contains(&n.len()) && !seen.contains(&l); if ok { seen.push(l) } ok });
    names.truncate(20);
}
/// Only what the author's own files say, without a look at the code. For files that were checked before.
pub async fn describe<S: Source + ?Sized>(kind: Kind, src: &S) -> Res<Detected> {
    let entries = zip::list(src).await?;
    let (mut f, mut d) = (Found { list: vec![] }, Detected::default());
    match kind { Kind::Plugin => read_plugin(src, &entries, &mut f, &mut d).await?, Kind::Mod => read_mod(src, &entries, &mut f, &mut d).await?, _ => {} }
    Ok(d)
}

async fn read_mod<S: Source + ?Sized>(src: &S, entries: &[Entry], f: &mut Found, d: &mut Detected) -> Res<()> {
    if let Some(e) = find(entries, "fabric.mod.json") {
        d.loaders.push("fabric".into());
        match serde_json::from_slice::<serde_json::Value>(&zip::read(src, e, 512 << 10).await?) {
            Ok(j) => {
                let get = |k: &str| j[k].as_str().filter(|v| !v.contains('$')).map(str::to_string);
                (d.name, d.version, d.description) = (get("name").or_else(|| get("id")), get("version"), get("description"));
                d.names.extend(get("id"));
                d.api = first_mc(&j["depends"]["minecraft"].to_string());
                // "*" is what the template comes with, so it says nothing.
                d.side = j["environment"].as_str().filter(|e| matches!(*e, "client" | "server")).map(str::to_string);
                for (key, required) in [("depends", true), ("recommends", false)] {
                    let names = j[key].as_object().into_iter().flatten().map(|(k, _)| k.clone()).filter(|k| !matches!(k.as_str(), "minecraft" | "java" | "fabricloader"));
                    d.depends.extend(deps(names.take(20).collect(), required));
                }
            }
            Err(_) => f.add(Level::Info, "fabric.mod.json isn't valid JSON", None),
        }
    }
    if find(entries, "quilt.mod.json").is_some() { d.loaders.push("quilt".into()) }
    for (file, loader) in [("META-INF/neoforge.mods.toml", "neoforge"), ("META-INF/mods.toml", "forge")] {
        let Some(e) = find(entries, file) else { continue };
        d.loaders.push(loader.into());
        let toml = text(zip::read(src, e, 512 << 10).await?);
        let value = |block: &str, k: &str| block.lines().find_map(|l| l.trim().strip_prefix(k)?.trim_start().strip_prefix('=')).and_then(|v| v.trim().trim_matches(['"', '\'']).split(['"', '\'']).next().map(str::to_string)).filter(|v| !v.contains('$') && !v.is_empty());
        d.name = d.name.take().or_else(|| value(&toml, "displayName")).or_else(|| value(&toml, "modId"));
        d.version = d.version.take().or_else(|| value(&toml, "version"));
        d.names.extend(toml.split("[[mods]]").skip(1).filter_map(|b| value(b.split("[[").next()?, "modId")));
        if d.side.is_none() {
            let sides: Vec<String> = toml.split("[[dependencies").skip(1).filter_map(|b| value(b, "side")).collect();
            if value(&toml, "clientSideOnly").as_deref() == Some("true") || (!sides.is_empty() && sides.iter().all(|s| s.eq_ignore_ascii_case("client"))) { d.side = Some("client".into()) }
            else if value(&toml, "displayTest").as_deref() == Some("IGNORE_SERVER_VERSION") { d.side = Some("server".into()) }
        }
        for block in toml.split("[[dependencies").skip(1) {
            let Some(id) = value(block, "modId") else { continue };
            if id == "minecraft" { d.api = d.api.take().or_else(|| first_mc(&value(block, "versionRange").unwrap_or_default())) }
            else if !matches!(id.as_str(), "forge" | "neoforge" | "java") && !d.depends.iter().any(|x| x.name == id) {
                let optional = block.contains("mandatory=false") || block.contains("mandatory = false") || value(block, "type").is_some_and(|t| t != "required");
                d.depends.push(Dependency { name: id, required: !optional });
            }
        }
    }
    tidy(&mut d.names);
    if d.loaders.is_empty() { f.add(Level::Block, "Not a mod: there is no fabric.mod.json, quilt.mod.json, mods.toml or neoforge.mods.toml", None) }
    Ok(())
}

async fn read_modpack<S: Source + ?Sized>(src: &S, entries: &[Entry], f: &mut Found, d: &mut Detected) -> Res<()> {
    /// The hosts launchers accept for .mrpack downloads.
    const HOSTS: &[&str] = &["https://cdn.modrinth.com/", "https://github.com/", "https://raw.githubusercontent.com/", "https://gitlab.com/"];
    match find(entries, "modrinth.index.json") {
        None => f.add(Level::Block, "There is no modrinth.index.json. Export the pack as .mrpack from your launcher", None),
        Some(e) => match serde_json::from_slice::<serde_json::Value>(&zip::read(src, e, 8 << 20).await?) {
            Err(_) => f.add(Level::Block, "modrinth.index.json isn't valid JSON", None),
            Ok(j) => {
                (d.name, d.version) = (j["name"].as_str().map(str::to_string), j["versionId"].as_str().map(str::to_string));
                d.api = j["dependencies"]["minecraft"].as_str().map(str::to_string);
                for (key, l) in [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("neoforge", "neoforge"), ("forge", "forge")] { if j["dependencies"][key].is_string() { d.loaders.push(l.into()) } }
                for file in j["files"].as_array().into_iter().flatten() {
                    let path = file["path"].as_str().unwrap_or("");
                    if let Some(mut p) = part(path) {
                        p.optional = file["env"]["client"] == "optional" || file["env"]["server"] == "optional";
                        p.sha512 = file["hashes"]["sha512"].as_str().unwrap_or("").to_lowercase();
                        p.modrinth = file["downloads"].as_array().into_iter().flatten().filter_map(|u| u.as_str()?.strip_prefix("https://cdn.modrinth.com/data/")?.split('/').next()).next().filter(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or("").into();
                        d.contents.push(p);
                    }
                    if path.is_empty() || path.contains("..") || path.starts_with('/') || path.contains(':') { f.add(Level::Block, "Lists a file that would land outside the game folder", Some(path)) }
                    for u in file["downloads"].as_array().into_iter().flatten().filter_map(|u| u.as_str()) {
                        if !HOSTS.iter().any(|h| u.starts_with(h)) { f.add(Level::Block, "Downloads from a site launchers don't allow", Some(u)) }
                    }
                }
            }
        },
    }
    for e in entries {
        if let Some(p) = ["overrides/", "client-overrides/", "server-overrides/"].iter().find_map(|o| part(e.name.strip_prefix(o)?)) { d.contents.push(Part { bundled: true, ..p }) }
        let x = ext(&e.name);
        if PROGRAMS.contains(&x.as_str()) { f.add(Level::Block, "Has a program inside, which a modpack never needs", Some(&e.name)) }
        else if x == "jar" { f.add(Level::Review, "Bundles a mod instead of linking to it", Some(&e.name)) }
    }
    d.contents.truncate(MAX_PARTS);
    Ok(())
}

async fn read_pack<S: Source + ?Sized>(kind: Kind, src: &S, entries: &[Entry], f: &mut Found) -> Res<()> {
    let one_down = |n: &str, what: &str| n.split_once('/').is_some_and(|(_, r)| r == what || (what.ends_with('/') && r.starts_with(what)));
    if kind != Kind::Shader {
        match find(entries, "pack.mcmeta") {
            None => match entries.iter().find(|e| one_down(&e.name, "pack.mcmeta")) {
                Some(e) => f.add(Level::Block, "pack.mcmeta is inside a folder. Zip the contents of the folder, not the folder itself", Some(&e.name)),
                None => f.add(Level::Block, "There is no pack.mcmeta at the top level", None),
            },
            Some(e) => match serde_json::from_str::<serde_json::Value>(&text(zip::read(src, e, 512 << 10).await?)) {
                Ok(j) if j["pack"].is_object() => {}
                Ok(_) => f.add(Level::Block, "pack.mcmeta has no \"pack\" section", None),
                Err(_) => f.add(Level::Block, "pack.mcmeta isn't valid JSON", None),
            },
        }
    }
    let root = match kind { Kind::ResourcePack => "assets/", Kind::Shader => "shaders/", _ => "data/" };
    if !entries.iter().any(|e| e.name.starts_with(root) || (kind != Kind::Shader && (one_down(&e.name, "assets/") || one_down(&e.name, "data/")))) { f.add(Level::Block, format!("There is no {root} folder"), None) }
    for e in entries {
        let x = ext(&e.name);
        if PROGRAMS.contains(&x.as_str()) || x == "class" || x == "jar" { f.add(Level::Block, "Has a program inside, which a pack never needs", Some(&e.name)) }
        else if matches!(x.as_str(), "zip" | "rar" | "7z") { f.add(Level::Review, "Has another archive inside", Some(&e.name)) }
    }
    Ok(())
}

// ---------------------------------------------------------------- what the code can do

const KNOWN_BAD: &[&[u8]] = &[b"dev/neko/nekoclient", b"85.217.144.130", b"files-8ie.pages.dev"];

/// Text that shows up in a class file's constant pool.
fn risky(b: &[u8]) -> Vec<&'static str> {
    let has = |n: &[u8]| memmem::find(b, n).is_some();
    let mut out = vec![];
    let runs = || memmem::find_iter(b, b"getRuntime").any(|i| {
        let rest = &b[i..b.len().min(i + 4014)];
        memmem::find_iter(rest, b"exec").any(|j| rest.get(j + 4).is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_'))
    });
    if has(b"java/lang/ProcessBuilder") || runs() { out.push("Can start other programs on the machine") }
    if has(b"defineClass") || has(b"defineAnonymousClass") || has(b"defineHiddenClass") { out.push("Loads code that isn't in the file as plain classes") }
    if has(b"java/net/URLClassLoader") { out.push("Can load code from outside the file") }
    if memmem::find_iter(b, b"/api/webhooks/").any(|i| (b[..i].ends_with(b"discord.com") || b[..i].ends_with(b"discordapp.com")) && b.get(i + 14).is_some_and(u8::is_ascii_digit)) { out.push("Contains a fixed Discord webhook") }
    if [&b"pastebin.com/raw"[..], b"hastebin.com/raw", b"paste.ee/r/", b"transfer.sh", b"ngrok.io", b"trycloudflare.com"].iter().any(|n| has(n)) { out.push("Contacts a paste or tunnel address") }
    if memmem::find_iter(b, b"http").any(|i| {
        let r = &b[i + 4..];
        let Some(r) = r.strip_prefix(b"s").unwrap_or(r).strip_prefix(b"://") else { return false };
        let host: Vec<&[u8]> = r[..r.len().min(15)].split(|c| *c == b'.').collect();
        host.len() >= 4 && host[..3].iter().all(|p| (1..=3).contains(&p.len()) && p.iter().all(u8::is_ascii_digit)) && host[3].first().is_some_and(u8::is_ascii_digit) && !matches!(host[0], b"127" | b"0")
    }) { out.push("Contacts a raw IP address") }
    if [&b".minecraft/launcher_accounts"[..], b"launcher_profiles.json", b"Local Storage/leveldb", b"Login Data"].iter().any(|n| has(n)) { out.push("Mentions files that hold logins") }
    out
}

/// A name proves nothing. A file only counts as the library when its bytes match the official release.
struct Official<'a, S: ?Sized, L> { src: &'a S, entries: &'a [Entry], lib: &'a L, got: HashMap<&'static str, Option<(Vec<u8>, HashMap<String, Entry>)>> }
impl<S: Source + ?Sized, L: Library> Official<'_, S, L> {
    async fn matches(&mut self, e: &Entry) -> bool {
        let Some((_, maven, props)) = LIBRARIES.iter().find(|l| e.name.starts_with(l.0)) else { return false };
        if !self.got.contains_key(maven) { let r = self.fetch(maven, props).await; self.got.insert(maven, r); }
        let Some(Some((data, list))) = self.got.get(maven) else { return false };
        let Some(twin) = list.get(&e.name).filter(|t| t.size == e.size) else { return false };
        let (a, b) = (zip::read(self.src, e, MAX_ENTRY).await, zip::read(data, twin, MAX_ENTRY).await);
        a.is_ok() && a == b
    }
    async fn fetch(&self, maven: &str, props: &[&str]) -> Option<(Vec<u8>, HashMap<String, Entry>)> {
        let p = props.iter().find_map(|n| find(self.entries, n))?;
        let t = text(zip::read(self.src, p, 64 << 10).await.ok()?);
        let version = t.lines().find_map(|l| l.strip_prefix("version")?.trim_start().strip_prefix('='))?.trim().to_string();
        if version.is_empty() || version.len() > 30 || !version.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) { return None }
        let data = self.lib.get(maven, &version).await?;
        let list = zip::list(&data).await.ok()?.into_iter().map(|e| (e.name.clone(), e)).collect();
        Some((data, list))
    }
}

async fn code<S: Source + ?Sized>(src: &S, entries: &[Entry], lib: &impl Library, f: &mut Found) -> Res<()> {
    let mut official = Official { src, entries, lib, got: HashMap::new() };
    let mut read = 0;
    for e in entries {
        let x = ext(&e.name);
        // Mod loaders load jars from META-INF/jars themselves, and their authors list them. Those still get a look.
        if x == "jar" || x == "zip" { f.add(Level::Review, "Has another archive inside", Some(&e.name)) }
        if PROGRAMS.contains(&x.as_str()) && !official.matches(e).await { f.add(Level::Review, "Has native code or scripts inside", Some(&e.name)) }
        // A name ending in ".class/" is still loaded as a class by Java.
        if !e.name.trim_end_matches('/').ends_with(".class") { continue }
        read += e.size;
        if read > MAX_TOTAL || e.size > MAX_ENTRY { f.add(Level::Review, "Too much code to check automatically", Some(&e.name)); break }
        let body = zip::read(src, e, MAX_ENTRY).await?;
        if KNOWN_BAD.iter().any(|n| memmem::find(&body, n).is_some()) { f.add(Level::Block, "Matches the fractureiser malware", Some(&e.name)) }
        let why = risky(&body);
        if !why.is_empty() && !official.matches(e).await { for w in why { f.add(Level::Review, w, Some(&e.name)) } }
    }
    Ok(())
}
