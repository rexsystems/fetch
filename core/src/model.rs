//! What comes out of the database.
use crate::catalog::Kind;
use crate::scan::{Dependency, Finding};
use crate::util::{enc, json_list};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Deserialize)]
pub struct User {
    pub id: String, pub username: String, #[serde(default)] pub bio: String, pub avatar_key: Option<String>, pub role: String, pub trusted: i64, pub banned: i64,
    pub modrinth_user: Option<String>, pub created_at: i64, #[serde(default)] pub totp_on: i64, #[serde(default)] pub unseen: i64,
    /// 1 for an organization: a name that owns projects, and that nobody can log in to.
    #[serde(default)] pub org: i64,
}
impl User { pub fn is_mod(&self) -> bool { self.role != "user" } }

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String, pub slug: String, pub owner_id: String, pub kind: Kind, pub title: String, pub summary: String, #[serde(default)] pub body: String, #[serde(default)] pub body_html: Option<String>,
    pub icon_key: Option<String>, pub ai: String, pub ai_stated: i64, #[serde(default)] pub ai_note: String, pub license: String, #[serde(default)] pub links: String, pub status: String,
    #[serde(default)] pub review_note: String, #[serde(default)] pub pending: Option<String>, #[serde(default)] pub created_via: String, pub downloads: i64, pub follows: i64,
    pub created_at: i64, pub updated_at: i64, pub published_at: Option<i64>, pub owner: String,
    /// 1 when the person asking may edit it: the owner, or a member who accepted.
    #[serde(default)] pub mine: i64, #[serde(default)] pub waiting: i64,
    /// 1 when they may also delete it or give it away.
    #[serde(default)] pub boss: i64, #[serde(default)] pub owner_org: i64, #[serde(default)] pub sync: String,
    /// Where a mod has to be installed. Empty when the author hasn't said.
    #[serde(default)] pub side: String,
    /// Who made it and the page it comes from, when Fetch brought it here and nobody claimed it yet.
    #[serde(default)] pub made_by: String, #[serde(default)] pub mirror: String,
}
impl Project {
    pub fn url(&self) -> String { format!("/{}/{}", self.kind.id(), self.slug) }
    /// Where its icon is: the one the author uploaded, or one made from the title.
    pub fn icon(&self) -> Option<String> { self.icon_key.clone().or_else(|| crate::made::key(&self.title)) }
    pub fn public(&self) -> bool { self.status == "published" }
    pub fn open(&self) -> bool { self.status == "draft" || self.status == "rejected" }
    pub fn links(&self) -> Links { serde_json::from_str(&self.links).unwrap_or_default() }
    pub fn pending(&self) -> Option<ProjectPatch> { serde_json::from_str(self.pending.as_deref()?).ok() }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Links {
    #[serde(default, skip_serializing_if = "String::is_empty")] pub source: String, #[serde(default, skip_serializing_if = "String::is_empty")] pub issues: String,
    #[serde(default, skip_serializing_if = "String::is_empty")] pub wiki: String, #[serde(default, skip_serializing_if = "String::is_empty")] pub discord: String,
}
impl Links {
    pub fn all(&self) -> [(&'static str, &'static str, &'static str, &str); 4] {
        [("source", "code", "Source code", &self.source), ("issues", "bug", "Report a bug", &self.issues), ("wiki", "book", "Wiki", &self.wiki), ("discord", "chat", "Discord", &self.discord)]
    }
}

/// A change to a project. Fields that are left out stay as they are.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub summary: Option<String>,
    #[serde(default, alias = "description", skip_serializing_if = "Option::is_none")] pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub categories: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub links: Option<Links>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ai: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ai_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub side: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct NewProject { pub r#type: Kind, #[serde(default)] pub slug: Option<String>, #[serde(flatten)] pub page: ProjectPatch }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionPatch {
    #[serde(default)] pub number: Option<String>, #[serde(default)] pub channel: Option<String>, #[serde(default)] pub changelog: Option<String>,
    #[serde(default)] pub loaders: Option<Vec<String>>, #[serde(default)] pub game_versions: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: String, pub project_id: String, pub number: String, pub channel: String, #[serde(default)] pub changelog: String, pub loaders: String, pub game_versions: String, #[serde(default)] pub depends: String,
    pub status: String, pub downloads: i64, pub created_at: i64, pub published_at: Option<i64>, pub file_id: Option<String>, pub file_name: Option<String>, pub file_size: Option<i64>,
    pub sha512: Option<String>, pub sha1: Option<String>, pub r2_key: Option<String>, pub scan: Option<String>, pub scan_report: Option<String>,
    /// How many things a modpack has in it.
    #[serde(default)] pub holds: i64,
    /// Where its dependencies can be had, as depends::TARGETS answers it.
    #[serde(default)] pub targets: String,
}
impl Version {
    pub fn loaders(&self) -> Vec<String> { json_list(&self.loaders) }
    pub fn games(&self) -> Vec<String> { json_list(&self.game_versions) }
    pub fn depends(&self) -> Vec<Dependency> { serde_json::from_str(&self.depends).unwrap_or_default() }
    pub fn findings(&self) -> Vec<Finding> { self.scan_report.as_deref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default() }
    pub fn dl(&self) -> String { format!("/dl/{}/{}", self.id, enc(self.file_name.as_deref().unwrap_or("file"))) }
    pub fn open(&self) -> bool { self.status == "draft" || self.status == "rejected" }
    pub fn public(&self) -> bool { self.status == "published" }
    pub fn when(&self) -> i64 { self.published_at.unwrap_or(self.created_at) }
    pub fn blocked(&self) -> bool { self.scan.as_deref() == Some("blocked") }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags { pub category: Vec<String>, pub loader: Vec<String>, pub game: Vec<String> }
pub type TagMap = HashMap<String, Tags>;
#[derive(Debug, Deserialize)]
pub struct TagRow { pub project_id: String, pub kind: String, pub value: String }
pub fn tag_map(rows: Vec<TagRow>) -> TagMap {
    let mut m = TagMap::new();
    for r in rows {
        let t = m.entry(r.project_id).or_default();
        match r.kind.as_str() { "category" => &mut t.category, "loader" => &mut t.loader, _ => &mut t.game }.push(r.value);
    }
    m
}

/// One line of the conversation between a project's people and the moderators.
#[derive(Debug, Clone, Deserialize)] pub struct Message { pub staff: i64, pub name: Option<String>, pub body: String, pub created_at: i64 }
/// How someone gets into their account, apart from the password.
#[derive(Debug, Clone, Default, Deserialize)] pub struct Access { pub has_pass: i64, pub email: String, pub mail: String, #[serde(default)] pub pending: Option<String> }
#[derive(Debug, Clone, Deserialize)] pub struct Login { pub provider: String, pub name: String, pub created_at: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Shot { pub id: String, pub r2_key: String, pub title: String }
#[derive(Debug, Clone, Deserialize)] pub struct Member { pub user_id: String, pub username: String, pub avatar_key: Option<String>, pub accepted: i64, #[serde(default)] pub role: String }
#[derive(Debug, Clone, Deserialize)] pub struct Org { pub id: String, pub username: String, #[serde(default)] pub bio: String, pub avatar_key: Option<String>, pub role: String, pub accepted: i64, pub projects: i64, pub members: i64 }
impl Org { pub fn boss(&self) -> bool { self.role == "owner" } }
/// What a project does by itself.
#[derive(Debug, Clone, Default, Deserialize)] pub struct Auto { pub sync: String, pub sync_at: i64, pub sync_note: String, pub hooked: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Note { pub kind: String, pub title: String, pub body: String, pub url: String, pub seen: i64, pub created_at: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Collection { pub id: String, pub owner_id: String, pub owner: String, pub name: String, pub about: String, pub public: i64, pub items: i64, #[serde(default)] pub holds: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Job { pub id: String, pub user_id: String, pub repo: String, pub kind: Kind, pub ai: Option<String>, pub categories: String, pub publish: i64, pub status: String, pub note: String, pub tries: i64, pub project_id: Option<String> }
/// A project Fetch brings here itself, and where from.
#[derive(Debug, Clone, Deserialize)]
pub struct Mirror {
    pub id: String, pub source: String, pub r#ref: String, #[serde(default)] pub ext_id: String, #[serde(default)] pub repo: String, pub project_id: Option<String>, pub status: String, #[serde(default)] pub note: String, #[serde(default)] pub seen: String, pub tries: i64, pub checked_at: i64,
    #[serde(default)] pub title: Option<String>, #[serde(default)] pub slug: Option<String>, #[serde(default)] pub kind: Option<Kind>, #[serde(default)] pub project_status: Option<String>,
}
#[derive(Debug, Clone, Deserialize)] pub struct Key { pub id: String, pub name: String, pub hint: String, pub scopes: String, pub created_at: i64, pub last_used_at: Option<i64>, pub expires_at: Option<i64> }
#[derive(Debug, Clone, Deserialize)] pub struct App { pub id: String, pub name: String, pub created_at: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Session { pub id: String, pub agent: String, pub created_at: i64, #[serde(default)] pub here: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct ReportRow { pub id: String, pub reason: String, pub body: String, pub created_at: i64, pub title: String, pub project_id: String, pub reporter: String }
#[derive(Debug, Clone, Deserialize)] pub struct Day { pub day: i64, pub downloads: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Counted { pub kind: Kind, pub value: String, pub n: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Need { pub title: String, pub slug: String, pub kind: Kind }
pub struct Offer { pub id: String, pub title: String, pub kind: Kind, pub here: bool }

// ---------------------------------------------------------------- the admin panel
/// Someone in the list of members.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Person {
    pub id: String, pub username: String, pub avatar_key: Option<String>, pub role: String, pub trusted: i64, pub banned: i64, pub created_at: i64, pub totp_on: i64, pub org: i64,
    #[serde(default)] pub has_email: i64, #[serde(default)] pub projects: i64, #[serde(default)] pub downloads: i64, #[serde(default)] pub seen: Option<i64>, #[serde(default)] pub banned_until: Option<i64>,
}
/// Everything about one account that staff may see.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Profile {
    pub id: String, pub username: String, pub bio: String, pub avatar_key: Option<String>, pub role: String, pub trusted: i64, pub banned: i64, pub banned_note: String, pub banned_at: Option<i64>, pub banned_until: Option<i64>,
    pub created_at: i64, pub totp_on: i64, pub org: i64, pub email: String, pub modrinth_user: Option<String>,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Numbers { pub projects: i64, pub public: i64, pub versions: i64, pub downloads: i64, pub follows: i64, pub following: i64, pub reported: i64, pub reports: i64, pub lists: i64, pub last_login: Option<i64> }
#[derive(Debug, Clone, Deserialize)] pub struct InOrg { pub username: String, pub role: String }
#[derive(Debug, Clone, Deserialize)]
pub struct Report { pub id: String, pub reason: String, pub body: String, pub created_at: i64, pub title: String, pub project_id: String, pub reporter: Option<String>, pub owner: String, pub resolved: i64, pub handled_by: String, pub handled_at: Option<i64> }
#[derive(Debug, Clone, Deserialize)]
pub struct Audit { pub actor: String, pub action: String, pub target_kind: String, pub target_id: String, pub target: String, pub note: String, pub created_at: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct StaffNote { pub id: String, pub author: String, pub body: String, pub created_at: i64 }
#[derive(Debug, Clone, Deserialize)] pub struct Release { pub number: String, pub status: String, pub created_at: i64, pub title: String, pub project_id: String }
#[derive(Debug, Clone, Deserialize)] pub struct ImportRow { pub repo: String, pub status: String, pub note: String, pub tries: i64, pub updated_at: i64, pub owner: String }
#[derive(Debug, Clone, Deserialize)] pub struct Flagged { pub name: String, pub size: i64, pub scan: String, pub scan_report: String, pub created_at: i64, pub number: String, pub title: String, pub project_id: String, pub owner: String }
/// The whole site in numbers.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Overview {
    pub users: i64, pub users_week: i64, pub orgs: i64, pub staff: i64, pub banned: i64, pub two_step: i64, pub with_email: i64,
    pub projects: i64, pub public: i64, pub drafts: i64, pub rejected: i64, pub versions: i64, pub files: i64, pub bytes: i64, pub downloads: i64, pub downloads_week: i64, pub follows: i64, pub lists: i64,
}
/// How far the job that reads names out of older files is.
#[derive(Debug, Clone, Default, Deserialize)] pub struct NamesRead { pub files: i64, pub read: i64, pub busy: i64 }
/// The counts next to the sidebar's links: what waits on staff.
#[derive(Debug, Clone, Default, Deserialize)] pub struct Waiting { pub queue: i64, pub asked: i64, pub reports: i64, pub flagged: i64, pub failed: i64 }

/// What someone is looking for. The same words work on the site, in the API and through the MCP server.
#[derive(Debug, Clone, Default)]
pub struct Search {
    pub q: String, pub kind: Option<Kind>, pub categories: Vec<String>, pub loaders: Vec<String>, pub games: Vec<String>, pub license: String, pub ai: String, pub side: String, pub sort: String, pub page: i64, pub limit: i64,
    /// Categories to leave out.
    pub without: Vec<String>,
    /// Updated in the last "week", "month", "quarter" or "year".
    pub updated: String,
    /// Only projects with a version on the release channel.
    pub stable: bool,
    /// Only projects that link their source code.
    pub source: bool,
    /// The type was picked on the page for every project, not by being on its own page.
    pub typed: bool,
}
/// How many results each choice would give. For loaders, versions and the license, that counts as if that one choice were swapped in;
/// for categories, as if it were added, because categories narrow the list.
#[derive(Debug, Clone, Default)]
pub struct Facets { pub kind: BTreeMap<String, i64>, pub category: BTreeMap<String, i64>, pub loader: BTreeMap<String, i64>, pub game: BTreeMap<String, i64>, pub license: BTreeMap<String, i64> }
impl Facets {
    pub fn is_empty(&self) -> bool { self.kind.is_empty() && self.category.is_empty() && self.loader.is_empty() && self.game.is_empty() && self.license.is_empty() }
}
pub struct Hits { pub list: Vec<Project>, pub total: i64, pub page: i64, pub pages: i64, pub facets: Facets }

/// Key and value pairs in the order they came, from a query or a form.
#[derive(Debug, Clone, Default)]
pub struct Params(pub Vec<(String, String)>);
impl Params {
    pub fn parse(s: &str) -> Params { Params(s.split('&').filter(|p| !p.is_empty()).map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (crate::util::dec(k), crate::util::dec(v)) }).collect()) }
    pub fn get(&self, k: &str) -> &str { self.0.iter().find(|p| p.0 == k).map_or("", |p| &p.1) }
    pub fn has(&self, k: &str) -> bool { self.0.iter().any(|p| p.0 == k) }
    /// Every value of a key. "a,b" counts as two.
    pub fn all(&self, k: &str) -> Vec<String> { self.0.iter().filter(|p| p.0 == k).flat_map(|p| p.1.split(',')).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect() }
    pub fn text(&self, k: &str) -> String { self.get(k).replace("\r\n", "\n") }
}
pub type Labels = BTreeMap<String, String>;
