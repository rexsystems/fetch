//! Dependencies, on a real database made from the migrations. The queries are the ones the site runs.
use fetch_core::catalog::Kind;
use fetch_core::depends::*;
use fetch_core::model::Version;
use fetch_core::scan::{Dependency, NoLibrary, describe, scan};
use fetch_core::{views::docs, zip};
use futures::executor::block_on;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

struct Db(Connection);
impl Db {
    fn new() -> Db {
        let c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", true).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../migrations")).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        for f in files { c.execute_batch(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", f.display())) }
        c.execute("INSERT INTO users (id, username, password_hash, recovery_hash, created_at) VALUES ('u', 'me', '', '', 0)", []).unwrap();
        Db(c)
    }
    fn project(&self, id: &str, kind: &str, status: &str) { self.0.execute("INSERT INTO projects (id, slug, owner_id, type, kind, title, summary, status, created_at, updated_at) VALUES (?1, 'slug-' || ?1, 'u', 'plugin', ?2, 'A title that says nothing', '', ?3, 0, 0)", params![id, kind, status]).unwrap(); }
    /// A public version whose file has these names and needs these things.
    fn version(&self, id: &str, project: &str, at: i64, names: &[&str], needs: &[(&str, bool)]) {
        let d: Vec<Value> = needs.iter().map(|(n, r)| json!({ "name": n, "required": r })).collect();
        self.0.execute("INSERT INTO versions (id, project_id, number, channel, status, created_at, published_at, names, named, depends) VALUES (?1, ?2, ?1, 'beta', 'published', ?3, ?3, ?4, 1, ?5)", params![id, project, at, serde_json::to_string(names).unwrap(), serde_json::to_string(&d).unwrap()]).unwrap();
        self.names(project);
    }
    fn names(&self, project: &str) { self.0.execute(FORGET_NAMES, [project]).unwrap(); self.0.execute(KEEP_NAMES, [project]).unwrap(); }
    /// A public project in one go.
    fn public(&self, id: &str, names: &[&str]) { self.project(id, "plugin", "published"); self.version(&format!("v-{id}"), id, 1, names, &[]) }
    fn read(&self, version: &str) -> Version {
        let s: String = self.0.query_row(&format!("SELECT json_object('id', v.id, 'project_id', v.project_id, 'number', v.number, 'channel', v.channel, 'loaders', v.loaders, 'game_versions', v.game_versions, 'depends', v.depends, 'status', v.status, 'downloads', 0, 'created_at', 0, 'targets', {TARGETS}) FROM versions v WHERE v.id = ?"), [version], |r| r.get(0)).unwrap();
        serde_json::from_str(&s).unwrap()
    }
    fn target(&self, version: &str) -> Option<String> { needed(&self.read(version)).remove(0).project_id }
}
/// A project that needs one thing, called "RexShop".
fn wants(db: &Db) { db.project("me", "plugin", "published"); db.version("v", "me", 5, &["Mine"], &[("RexShop", true)]) }

#[test]
fn points_to_the_project_whose_file_has_the_name() {
    let db = Db::new();
    wants(&db);
    assert_eq!(db.target("v"), None, "nobody has it");
    assert!(requires_external(&db.read("v")));
    // Publishing it later is enough.
    db.public("shop", &["RexShop"]);
    let n = needed(&db.read("v")).remove(0);
    assert_eq!((n.project_id.as_deref(), n.slug.as_deref(), n.page().as_deref()), (Some("shop"), Some("slug-shop"), Some("/plugin/slug-shop")));
    assert!(!requires_external(&db.read("v")));
    assert_eq!(serde_json::to_value(&n).unwrap(), json!({ "name": "RexShop", "required": true, "project_id": "shop", "slug": "slug-shop", "external": null }));
}

#[test]
fn case_does_not_matter() {
    let db = Db::new();
    wants(&db);
    db.public("shop", &["rexSHOP"]);
    assert_eq!(db.target("v").as_deref(), Some("shop"));
}

#[test]
fn two_candidates_are_none() {
    let db = Db::new();
    wants(&db);
    db.public("a", &["RexShop"]);
    db.public("b", &["rexshop"]);
    assert_eq!(db.target("v"), None);
    // Several versions with the same name are still one project.
    let db = Db::new();
    wants(&db);
    db.public("a", &["RexShop"]);
    db.version("a2", "a", 9, &["RexShop"], &[]);
    assert_eq!(db.target("v").as_deref(), Some("a"));
}

#[test]
fn drafts_titles_and_other_kinds_do_not_count() {
    let db = Db::new();
    wants(&db);
    for (id, status) in [("d", "draft"), ("r", "review"), ("x", "rejected")] { db.project(id, "plugin", status); db.version(&format!("v-{id}"), id, 1, &["RexShop"], &[]) }
    assert_eq!(db.target("v"), None, "a project that isn't public");
    db.public("t", &["SomethingElse"]);
    db.0.execute("UPDATE projects SET title = 'RexShop' WHERE id = 't'", []).unwrap();
    assert_eq!(db.target("v"), None, "a title proves nothing");
    db.project("m", "mod", "published");
    db.version("v-m", "m", 1, &["rexshop"], &[]);
    assert_eq!(db.target("v"), None, "a mod isn't a plugin");
    // A draft version of a public project doesn't lend its name either.
    db.0.execute("INSERT INTO versions (id, project_id, number, status, created_at, names) VALUES ('t2', 't', '2', 'draft', 0, '[\"RexShop\"]')", []).unwrap();
    db.names("t");
    assert_eq!(db.target("v"), None);
    // Taken down, it's gone. Public again, it's back.
    db.0.execute("UPDATE projects SET status = 'published' WHERE id = 'd'", []).unwrap();
    assert_eq!(db.target("v").as_deref(), Some("d"));
    db.0.execute("UPDATE projects SET status = 'rejected' WHERE id = 'd'", []).unwrap();
    assert_eq!(db.target("v"), None);
}

#[test]
fn a_project_does_not_need_itself() {
    let db = Db::new();
    db.project("me", "plugin", "published");
    db.version("v", "me", 1, &["Mine"], &[("mine", true)]);
    assert_eq!(db.target("v"), None);
    assert!(!requires_external(&db.read("v")), "and isn't missing");
    // Someone else with the same name isn't what it means.
    db.public("fork", &["Mine"]);
    assert_eq!(db.target("v"), None);
}

#[test]
fn what_the_author_says_wins_and_stays() {
    let db = Db::new();
    wants(&db);
    db.public("shop", &["RexShop"]);
    db.public("other", &["OtherShop"]);
    let set = |target: Option<&str>, url: Option<&str>| db.0.execute("INSERT OR REPLACE INTO targets (project_id, name, target_id, source, ext_id, url) VALUES ('me', 'RexShop', ?1, ?2, NULL, ?3)", params![target, url.map(|_| "web"), url]).unwrap();
    set(Some("other"), None);
    assert_eq!(db.target("v").as_deref(), Some("other"));
    db.version("new", "me", 9, &["Mine"], &[("Vault", false), ("rexshop", true)]);
    let n = needed(&db.read("new"));
    assert_eq!((n[0].project_id.as_deref(), n[1].project_id.as_deref(), n[1].manual), (None, Some("other"), true), "a later version keeps it");
    set(None, Some("https://example.com/shop"));
    let n = needed(&db.read("new")).remove(1);
    assert_eq!(serde_json::to_value(&n).unwrap(), json!({ "name": "rexshop", "required": true, "project_id": null, "slug": null, "external": { "source": "web", "id": null, "url": "https://example.com/shop" } }));
    set(None, None);
    assert_eq!(db.target("v"), None, "nowhere, on purpose");
    // A picked project that stops being public isn't shown, and one that's deleted doesn't bring the name back.
    set(Some("other"), None);
    db.0.execute("UPDATE projects SET status = 'draft' WHERE id = 'other'", []).unwrap();
    assert_eq!(db.target("v"), None);
    db.0.execute("DELETE FROM projects WHERE id = 'other'", []).unwrap();
    assert_eq!(db.target("v"), None);
}

#[test]
fn the_newest_release_speaks_for_a_project() {
    let db = Db::new();
    db.project("p", "plugin", "published");
    db.project("empty", "plugin", "published");
    db.version("old", "p", 1, &[], &[]);
    db.version("beta", "p", 9, &[], &[]);
    let newest = || -> Vec<String> { db.0.prepare(&format!("SELECT v.id FROM versions v WHERE v.id IN {NEWEST}")).unwrap().query_map(["[\"p\",\"empty\"]"], |r| r.get(0)).unwrap().map(Result::unwrap).collect() };
    assert_eq!(newest(), ["beta"], "with no release, the newest");
    db.0.execute("UPDATE versions SET channel = 'release' WHERE id = 'old'", []).unwrap();
    assert_eq!(newest(), ["old"]);
}

#[test]
fn reading_old_files_twice_gives_the_same() {
    let db = Db::new();
    let jar = |yml: &str| zip::pack(&[("plugin.yml".to_string(), yml.as_bytes())]);
    let files = [("shop", jar("name: RexShop\nsoftdepend: [Vault]\n"), "[]"), ("me", jar("name: Mine\ndepend: [RexShop]\n"), "[{\"name\":\"RexShop\",\"required\":true}]"), ("broken", b"not a jar at all".to_vec(), "[]")];
    for (id, _, depends) in &files {
        db.project(id, "plugin", "published");
        db.0.execute("INSERT INTO versions (id, project_id, number, status, created_at, published_at, depends) VALUES (?1, ?1, '1', 'published', 0, 0, ?2)", params![id, depends]).unwrap();
        db.0.execute("INSERT INTO files (id, version_id, name, size, sha512, r2_key, created_at) VALUES ('f-' || ?1, ?1, 'a.jar', 1, '', ?1, 0)", [id]).unwrap();
    }
    db.project("pack", "resourcepack", "published");
    // The same steps as read_some in src/depends.rs, until nothing is left.
    let run = || { let mut read = 0; loop {
        let list: Vec<(String, String, String)> = db.0.prepare(UNREAD).unwrap().query_map([2], |r| Ok((r.get("id")?, r.get("project_id")?, r.get("file_id")?))).unwrap().map(Result::unwrap).collect();
        if list.is_empty() { return read }
        for (v, p, f) in list { match block_on(describe(Kind::Plugin, &files.iter().find(|x| x.0 == v).unwrap().1)) {
            Ok(d) => { read += db.0.execute(NAMED, params![serde_json::to_string(&d.names).unwrap(), serde_json::to_string(&d.depends).unwrap(), v, f]).unwrap(); db.names(&p) }
            Err(_) => { db.0.execute("UPDATE versions SET named = named - 1 WHERE id = ?", [v]).unwrap(); }
        } }
    } };
    let all = || -> Vec<String> { ["SELECT id || names || named || depends FROM versions ORDER BY id", "SELECT name || project_id FROM project_names ORDER BY 1"].iter().flat_map(|q| db.0.prepare(q).unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect::<Vec<String>>()).collect() };
    assert_eq!(db.target("me"), None);
    assert_eq!(run(), 2);
    let once = all();
    assert_eq!(db.target("me").as_deref(), Some("shop"));
    assert_eq!(db.read("shop").depends(), [Dependency { name: "Vault".into(), required: false }], "an empty list is filled in");
    assert_eq!(run(), 0, "nothing left to do");
    assert_eq!(all(), once);
    db.0.execute(READ_AGAIN, []).unwrap();
    assert_eq!(db.target("me").as_deref(), Some("shop"), "still there while it runs again");
    assert_eq!(run(), 2);
    assert_eq!(all(), once);
    // A file that was swapped in the meantime isn't written over.
    assert_eq!(db.0.execute(NAMED, params!["[\"X\"]", "[]", "shop", "another-file"]).unwrap(), 0);
}

#[test]
fn reads_names_and_needs_from_every_kind_of_file() {
    let read = |kind, files: &[(&str, &str)]| { let z = zip::pack(&files.iter().map(|(a, b)| (a.to_string(), b.as_bytes())).collect::<Vec<_>>()); let d = block_on(describe(kind, &z)).unwrap(); assert_eq!(d, block_on(scan(kind, &z, &NoLibrary)).detected); (d.names, d.depends.into_iter().map(|d| (d.name, d.required)).collect::<Vec<_>>()) };
    let n = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let d = |s: &[(&str, bool)]| s.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
    assert_eq!(read(Kind::Plugin, &[("plugin.yml", "name: Homes\r\ndepend: [Vault]\r\n"), ("bungee.yml", "name: HomesProxy\ndepends: [X]\n")]), (n(&["Homes", "HomesProxy"]), d(&[("Vault", true)])));
    assert_eq!(read(Kind::Plugin, &[("bungee.yml", "name: P\ndepends: [A]\nsoftDepends:\n  - B\n")]), (n(&["P"]), d(&[("A", true), ("B", false)])));
    assert_eq!(read(Kind::Plugin, &[("velocity-plugin.json", r#"{"id":"rextokenx","name":"Rex Token X","dependencies":[{"id":"luckperms","optional":true},{"id":"b"}]}"#)]), (n(&["rextokenx"]), d(&[("luckperms", false), ("b", true)])));
    let paper = "name: Far\n# x\ndependencies:\n  bootstrap:\n    Early:\n      load: BEFORE\n\n  server:\n    # why\n    Vault:\n      load: BEFORE\n      required: false\n    'RexShop':\n      required: true\n    Quick: { load: BEFORE, required: false }\n    Early: {required: false}\npermissions:\n  far.admin:\n    default: op\n";
    assert_eq!(read(Kind::Plugin, &[("paper-plugin.yml", paper)]), (n(&["Far"]), d(&[("Early", true), ("Vault", false), ("RexShop", true), ("Quick", false)])));
    assert_eq!(read(Kind::Plugin, &[("paper-plugin.yml", "name: Far\npermissions:\n  dependencies:\n    a: b\n")]), (n(&["Far"]), vec![]));
    assert_eq!(read(Kind::Mod, &[("fabric.mod.json", r#"{"id":"moon","name":"The Moon","depends":{"fabric-api":"*"}}"#), ("META-INF/mods.toml", "[[mods]]\nmodId=\"moon\"\n[[mods]]\nmodId = \"moonlib\"\n[[dependencies.moon]]\nmodId=\"jei\"\nmandatory=false\n")]), (n(&["moon", "moonlib"]), d(&[("fabric-api", true), ("jei", false)])));
    assert_eq!(read(Kind::Mod, &[("fabric.mod.json", r#"{"id":"${mod_id}"}"#)]).0, n(&[]));
}

#[test]
fn only_web_links_get_out() {
    let go = |url: &str| external(PickExternal { url: url.into(), ..Default::default() });
    for bad in ["javascript:alert(1)", "ftp://a.b/c", "//a.b/c", "a.b/c", "https://", "https://nodots/x", "https://user:pw@evil.com/x", "https://a.b/\"onclick=x", "https://a.b/ x", "data:text/html,x", "HTTPS://a.b", "file:///etc/passwd", ""] { assert!(go(bad).is_err(), "{bad}") }
    let is = |url: &str, source: &str, id: Option<&str>| assert_eq!(go(url).unwrap(), External { source: source.into(), id: id.map(str::to_string), url: url.into() });
    is("https://modrinth.com/plugin/placeholderapi", "modrinth", Some("placeholderapi"));
    is("https://hangar.papermc.io/HelpChat/PlaceholderAPI", "hangar", Some("HelpChat/PlaceholderAPI"));
    is("https://www.spigotmc.org/resources/placeholderapi.6245/", "spigot", Some("6245"));
    is("https://github.com/MilkBowl/Vault/releases?x=1", "github", Some("MilkBowl/Vault"));
    is("http://example.com", "web", None);
    let with = |url: &str, source: &str, id: &str| external(PickExternal { url: url.into(), source: Some(source.into()), id: Some(id.into()) });
    assert_eq!(with("https://modrinth.com/plugin/placeholderapi", "modrinth", "lKEzGugV").unwrap().id.as_deref(), Some("lKEzGugV"));
    assert_eq!(with("https://polymart.org/r/1", "polymart", "1").unwrap().source, "polymart");
    assert!(with("https://github.com/a/b", "modrinth", "x").is_err() && with("https://a.b/c", "no spaces", "x").is_err() && with("https://a.b/c", "web", "a b").is_err());
    let t = |s: &str| { let p = typed("X", s, "https://fetch.example"); (p.project, p.external.map(|e| e.url)) };
    assert_eq!(t("rex-shop"), (Some("rex-shop".into()), None));
    assert_eq!(t(" https://fetch.example/plugin/rex-shop/versions?a=1 "), (Some("rex-shop".into()), None));
    assert_eq!(t("https://fetch.example.evil.com/plugin/x"), (None, Some("https://fetch.example.evil.com/plugin/x".into())));
}

#[test]
fn the_openapi_file_describes_the_answers() {
    let spec = docs::openapi("https://x");
    let s = &spec["components"]["schemas"];
    // Every reference leads somewhere.
    let text = spec.to_string();
    for r in text.split("\"#/components/schemas/").skip(1) { let n = r.split('"').next().unwrap(); assert!(s[n].is_object(), "{n}") }
    assert_eq!(spec["paths"]["/files"]["post"]["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["files"]["additionalProperties"]["$ref"], "#/components/schemas/Version");
    assert!(spec["paths"]["/version/{version}/depends"]["patch"]["requestBody"].is_object());
    // A dependency has exactly the fields the schema says, and can be null where it says so.
    let db = Db::new();
    wants(&db);
    let one = serde_json::to_value(&needed(&db.read("v"))[0]).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&one), keys(&s["Dependency"]["properties"]));
    assert_eq!(s["Dependency"]["properties"]["slug"]["type"], json!(["string", "null"]));
}
