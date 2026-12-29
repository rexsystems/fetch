//! Where a dependency can be had: a project here, a page somewhere else, or nowhere we know of.
//! The queries are here too, so the tests can run them on a real database.
use crate::catalog::Kind;
use crate::model::Version;
use crate::util::{cut, dec};
use crate::{Fail, Res, bad};
use serde::{Deserialize, Serialize};

/// The answer for each dependency of a version v, as JSON. The author's choice comes first. Without one it's the only public
/// project of the same kind whose files have that name; two of them could be anything, so that's nothing.
pub const TARGETS: &str = "(SELECT json_group_array(json_object('name', t.name, 'id', p.id, 'slug', p.slug, 'kind', p.kind, 'source', t.source, 'ext', t.ext_id, 'url', t.url, 'manual', t.manual, 'own', t.own)) FROM (
    SELECT d.name, m.source, m.ext_id, m.url, m.name IS NOT NULL AS manual, d.own, CASE WHEN m.name IS NOT NULL THEN m.target_id WHEN d.own THEN NULL ELSE
      (SELECT CASE WHEN count(*) = 1 THEN min(a.project_id) END FROM project_names a JOIN projects c ON c.id = a.project_id WHERE a.name = d.name AND c.status = 'published' AND c.kind = (SELECT kind FROM projects WHERE id = v.project_id)) END AS target
    FROM (SELECT json_extract(j.value, '$.name') AS name, EXISTS (SELECT 1 FROM project_names o WHERE o.name = json_extract(j.value, '$.name') AND o.project_id = v.project_id) OR EXISTS (SELECT 1 FROM json_each(v.names) o WHERE o.value = json_extract(j.value, '$.name') COLLATE NOCASE) AS own FROM json_each(v.depends) j) d
    LEFT JOIN targets m ON m.project_id = v.project_id AND m.name = d.name
  ) t LEFT JOIN projects p ON p.id = t.target AND p.status = 'published')";

/// The names of a project follow its public versions. Both take the project's id.
pub const FORGET_NAMES: &str = "DELETE FROM project_names WHERE project_id = ?";
pub const KEEP_NAMES: &str = "INSERT OR IGNORE INTO project_names (name, project_id) SELECT j.value, v.project_id FROM versions v, json_each(v.names) j WHERE v.project_id = ? AND v.status = 'published'";

/// Starts the job that reads older files over. What they gave before stays until each one is read again.
pub const READ_AGAIN: &str = "UPDATE versions SET named = 0 WHERE EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id) AND project_id IN (SELECT id FROM projects WHERE kind IN ('plugin','mod'))";
/// The files that still have to be read. One that can't be is left alone after three tries.
pub const UNREAD: &str = "SELECT v.id, v.project_id, p.kind, f.id AS file_id, f.r2_key, f.size FROM versions v JOIN files f ON f.version_id = v.id JOIN projects p ON p.id = v.project_id WHERE v.named < 1 AND v.named > -3 AND p.kind IN ('plugin','mod') ORDER BY v.named DESC, v.created_at LIMIT ?";
/// Takes the names, the dependencies, the version and the file they came from. Dependencies that are already there stay as they are.
pub const NAMED: &str = "UPDATE versions SET named = 1, names = ?1, depends = CASE WHEN depends = '[]' THEN ?2 ELSE depends END WHERE id = ?3 AND EXISTS (SELECT 1 FROM files f WHERE f.version_id = versions.id AND f.id = ?4)";
/// The version that stands for each project in a list of ids: the newest on the release channel, or else the newest.
pub const NEWEST: &str = "(SELECT (SELECT w.id FROM versions w WHERE w.project_id = j.value AND w.status = 'published' ORDER BY w.channel = 'release' DESC, w.published_at DESC LIMIT 1) FROM json_each(?) j)";

/// One line of what TARGETS answers.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Target {
    pub name: String, pub id: Option<String>, pub slug: Option<String>, pub kind: Option<Kind>, pub source: Option<String>, pub ext: Option<String>, pub url: Option<String>,
    /// 1 when the author picked it, also when they picked nothing.
    #[serde(default)] pub manual: i64,
    /// 1 when a project names itself.
    #[serde(default)] pub own: i64,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct External { pub source: String, pub id: Option<String>, pub url: String }
/// A dependency and where to get it, the way the API gives it.
#[derive(Debug, Clone, Serialize)]
pub struct Needed {
    pub name: String, pub required: bool, pub project_id: Option<String>, pub slug: Option<String>, pub external: Option<External>,
    #[serde(skip)] pub kind: Option<Kind>, #[serde(skip)] pub manual: bool, #[serde(skip)] pub own: bool,
}
impl Needed {
    pub fn page(&self) -> Option<String> { Some(format!("/{}/{}", self.kind?.id(), self.slug.as_ref()?)) }
    /// The link the author gave, or nothing.
    pub fn link(&self, base: &str) -> String { self.external.as_ref().map(|e| e.url.clone()).or_else(|| self.page().filter(|_| self.manual).map(|p| format!("{base}{p}"))).unwrap_or_default() }
}

pub fn needed(v: &Version) -> Vec<Needed> {
    let list: Vec<Target> = serde_json::from_str(&v.targets).unwrap_or_default();
    v.depends().into_iter().map(|d| {
        let t = list.iter().find(|t| t.name == d.name).cloned().unwrap_or_default();
        let external = t.source.zip(t.url).map(|(source, url)| External { source, id: t.ext, url });
        Needed { name: d.name, required: d.required, project_id: t.id, slug: t.slug, external, kind: t.kind, manual: t.manual == 1, own: t.own == 1 }
    }).collect()
}
/// True when something it can't run without isn't a project here.
pub fn requires_external(v: &Version) -> bool { needed(v).iter().any(|n| n.required && n.project_id.is_none() && !n.own) }

/// What an author says about one dependency. With neither a project nor an external page, it points nowhere.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub name: String,
    /// The id or slug of a project here.
    #[serde(default, alias = "project_id")] pub project: Option<String>,
    #[serde(default)] pub external: Option<PickExternal>,
    /// Goes back to looking for the name.
    #[serde(default)] pub automatic: bool,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickExternal { pub url: String, #[serde(default)] pub source: Option<String>, #[serde(default)] pub id: Option<String> }

/// Reads the site and its id for the project from the address, where we know the site. "modrinth" comes with the slug at first.
fn known_site(host: &str, path: &str) -> Option<(&'static str, Option<String>)> {
    let p: Vec<String> = path.split(['?', '#']).next().unwrap_or("").split('/').filter(|s| !s.is_empty()).map(dec).collect();
    let two = || p.get(1).map(|b| format!("{}/{b}", p[0]));
    Some(match host.strip_prefix("www.").unwrap_or(host) {
        "modrinth.com" => ("modrinth", p.get(1).cloned()),
        "hangar.papermc.io" => ("hangar", two()),
        "github.com" => ("github", two()),
        "spigotmc.org" => ("spigot", p.get(1).filter(|_| p[0] == "resources").and_then(|r| r.rsplit('.').next()).filter(|n| n.bytes().all(|b| b.is_ascii_digit())).map(str::to_string)),
        "curseforge.com" => ("curseforge", None),
        _ => return None,
    })
}
/// Only a plain web address gets through: no other schemes, no login in it, nothing that could end an attribute.
pub fn external(e: PickExternal) -> Res<External> {
    let url = e.url.trim();
    let no = || bad("A link has to start with https:// or http://");
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).ok_or_else(no)?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    if url.len() > 300 || !host.contains('.') || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b)) || url.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'<>\\`".contains(c)) { return Err(bad("That link doesn't look right. Copy it from your browser.")) }
    let site = known_site(&host.to_ascii_lowercase(), path);
    let source = e.source.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    if let Some(s) = &source {
        if s.len() > 20 || !s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') { return Err(bad("A source is a short name, like modrinth or github.")) }
        if let Some((k, _)) = site.as_ref().filter(|k| k.0 != s) { return Err(bad(format!("That link goes to {k}, not to {s}."))) }
    }
    let (source, found) = match (source, site) { (_, Some((s, id))) => (s.to_string(), id), (Some(s), None) => (s, None), (None, None) => ("web".into(), None) };
    let id = e.id.map(|i| i.trim().to_string()).filter(|i| !i.is_empty());
    if id.as_ref().is_some_and(|i| i.len() > 100 || i.contains(|c: char| c.is_whitespace() || c.is_control())) { return Err(bad("That id doesn't look right.")) }
    Ok(External { source, id: id.or(found), url: url.into() })
}
/// What someone typed in the form: a project here by its address or link, or a page somewhere else.
pub fn typed(name: &str, text: &str, base: &str) -> Pick {
    let text = text.trim();
    let here = text.strip_prefix(base).filter(|r| r.starts_with('/')).or((!text.contains("://")).then_some(text));
    match here {
        Some(path) => { let p: Vec<&str> = path.split(['?', '#']).next().unwrap_or("").split('/').filter(|s| !s.is_empty()).collect(); Pick { name: name.into(), project: Some(cut(p.get(1).or(p.first()).unwrap_or(&""), 64).into()), ..Default::default() } }
        None => Pick { name: name.into(), external: Some(PickExternal { url: text.into(), ..Default::default() }), ..Default::default() },
    }
}
pub fn check(list: &[Pick], v: &Version) -> Res<()> {
    if list.is_empty() || list.len() > 60 { return Err(bad("Send 1 to 60 dependencies.")) }
    let has = v.depends();
    for p in list {
        if !has.iter().any(|d| d.name.eq_ignore_ascii_case(&p.name)) { return Err(Fail { status: 400, msg: format!("This version doesn't need \"{}\". It needs: {}.", cut(&p.name, 40), if has.is_empty() { "nothing".into() } else { has.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ") }) }) }
        if p.automatic as u8 + p.project.is_some() as u8 + p.external.is_some() as u8 > 1 { return Err(bad(format!("Pick one place for {}: a project, an external page, or automatic.", p.name))) }
    }
    Ok(())
}
