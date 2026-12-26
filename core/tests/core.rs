use fetch_core::catalog::*;
use fetch_core::model::*;
use fetch_core::scan::{Dependency, Library, NoLibrary, Report, scan};
use fetch_core::{input, markdown, readme, util::*, views, zip};
use futures::executor::block_on;
use std::cell::RefCell;

const YML: &str = "name: Homes\nversion: '1.2.0' # x\nmain: a.B\nfolia-supported: true\n";
fn pack(files: &[(&str, &str)]) -> Vec<u8> { zip::pack(&files.iter().map(|(a, b)| (a.to_string(), b.as_bytes())).collect::<Vec<_>>()) }
fn check(kind: Kind, files: &[(&str, &str)]) -> Report { block_on(scan(kind, &pack(files), &NoLibrary)) }

#[test]
fn accepts_a_plain_plugin_and_reads_its_details() {
    let r = check(Kind::Plugin, &[("plugin.yml", YML), ("a/B.class", "java/lang/Object")]);
    assert_eq!(r.verdict, "clean", "{:?}", r.findings);
    assert_eq!((r.detected.name.as_deref(), r.detected.version.as_deref()), (Some("Homes"), Some("1.2.0")));
    assert!(r.detected.loaders.contains(&"folia".into()) && r.detected.loaders.contains(&"paper".into()));
}

#[test]
fn sends_risky_code_to_a_person() {
    for s in ["java/lang/ProcessBuilder", "java/lang/Runtime getRuntime x exec ", "https://discord.com/api/webhooks/123/abc", "defineClass", "http://12.34.56.78/x", "java/net/URLClassLoader", "pastebin.com/raw"] {
        assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), ("a/B.class", s)]).verdict, "review", "{s}");
    }
    for s in ["getRuntime then executor", "http://1.2.3/x", "https://discord.com/api/webhooks/", "http://example.com"] {
        assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), ("a/B.class", s)]).verdict, "clean", "{s}");
    }
    // Java still loads a class from an entry whose name ends in a slash.
    assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), ("a/B.class/", "java/lang/ProcessBuilder")]).verdict, "review");
}

#[test]
fn blocks_malware_and_things_that_are_not_plugins() {
    assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), ("x.class", "dev/neko/nekoclient")]).verdict, "blocked");
    assert_eq!(check(Kind::Plugin, &[("readme.txt", "hi")]).verdict, "blocked");
    assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), ("../../evil.txt", "x")]).verdict, "blocked");
    assert_eq!(block_on(scan(Kind::Plugin, &b"not a zip, but long enough to look at".to_vec(), &NoLibrary)).verdict, "blocked");
    let good = pack(&[("plugin.yml", YML), ("a/B.class", "x")]);
    for cut in 0..good.len() { assert_eq!(block_on(scan(Kind::Plugin, &good[..cut].to_vec(), &NoLibrary)).verdict, "blocked", "cut at {cut}") }
    for i in 0..good.len() { let mut b = good.clone(); b[i] ^= 0xff; block_on(scan(Kind::Plugin, &b, &NoLibrary)); } // must not crash
}

#[test]
fn only_trusts_a_bundled_library_when_it_matches_the_official_one() {
    struct Maven(Vec<u8>, RefCell<Vec<String>>);
    impl Library for Maven { async fn get(&self, _: &str, v: &str) -> Option<Vec<u8>> { self.1.borrow_mut().push(v.into()); Some(self.0.clone()) } }
    let lib = [("org/sqlite/util/ProcessRunner.class", "java/lang/ProcessBuilder"), ("org/sqlite/native/a.dll", "MZ native")];
    let props = ("META-INF/maven/org.xerial/sqlite-jdbc/pom.properties", "version=3.46.1.3\n");
    let maven = Maven(pack(&lib), RefCell::default());
    let with = |extra: &[(&str, &str)]| block_on(scan(Kind::Plugin, &pack(&[&[("plugin.yml", YML)], extra].concat()), &maven)).verdict;
    assert_eq!(with(&[lib[0], lib[1], props]), "clean");
    assert_eq!(*maven.1.borrow(), ["3.46.1.3"], "asked once");
    assert_eq!(check(Kind::Plugin, &[("plugin.yml", YML), lib[0], lib[1], props]).verdict, "review");
    assert_eq!(with(&[lib[0], ("org/sqlite/native/a.dll", "MZ nativf"), props]), "review");
    assert_eq!(with(&[lib[0], lib[1], props, ("org/sqlite/Evil.class", "java/lang/ProcessBuilder")]), "review");
    assert_eq!(with(&[lib[0], lib[1]]), "review");
}

#[test]
fn checks_packs() {
    let meta = ("pack.mcmeta", r#"{"pack":{"pack_format":46,"description":"x"}}"#);
    assert_eq!(check(Kind::ResourcePack, &[meta, ("assets/minecraft/lang/en_us.json", "{}")]).verdict, "clean");
    assert_eq!(check(Kind::Datapack, &[meta, ("data/x/function/a.mcfunction", "say hi")]).verdict, "clean");
    assert_eq!(check(Kind::Datapack, &[meta, ("other/x", "")]).verdict, "blocked");
    assert_eq!(check(Kind::ResourcePack, &[meta, ("assets/a.exe", "MZ")]).verdict, "blocked");
    assert_eq!(check(Kind::Shader, &[("shaders/final.fsh", "void main(){}")]).verdict, "clean");
    assert_eq!(check(Kind::Shader, &[("readme.txt", "")]).verdict, "blocked");
    let nested = check(Kind::ResourcePack, &[("My Pack/pack.mcmeta", meta.1), ("My Pack/assets/a.json", "{}")]);
    assert!(nested.findings[0].text.contains("inside a folder"), "{:?}", nested.findings);
}

#[test]
fn reads_mods_and_modpacks() {
    let r = check(Kind::Mod, &[("fabric.mod.json", r#"{"id":"moon","name":"Moon","version":"2.0","depends":{"minecraft":">=1.21.4","fabric-api":"*","java":">=21"}}"#), ("a.class", "x")]);
    assert_eq!((r.verdict.as_str(), r.detected.name.as_deref(), r.detected.api.as_deref()), ("clean", Some("Moon"), Some("1.21.4")));
    assert_eq!(r.detected.depends, [Dependency { name: "fabric-api".into(), required: true }]);
    let r = check(Kind::Mod, &[("META-INF/neoforge.mods.toml", "[[mods]]\nmodId=\"moon\"\nversion=\"1.0\"\ndisplayName=\"Moon\"\n[[dependencies.moon]]\nmodId=\"minecraft\"\nversionRange=\"[1.21,1.22)\"\n[[dependencies.moon]]\nmodId=\"jei\"\ntype=\"optional\"\n")]);
    assert_eq!((r.detected.loaders.as_slice(), r.detected.api.as_deref()), (&["neoforge".to_string()][..], Some("1.21")));
    assert_eq!(r.detected.depends, [Dependency { name: "jei".into(), required: false }]);
    assert_eq!(check(Kind::Mod, &[("plugin.yml", YML)]).verdict, "blocked");
    let index = |url: &str, path: &str| format!(r#"{{"name":"P","versionId":"1","dependencies":{{"minecraft":"1.21.4","fabric-loader":"0.16"}},"files":[{{"path":"{path}","downloads":["{url}"]}}]}}"#);
    let run = |url, path, more: &[(&str, &str)]| check(Kind::Modpack, &[&[("modrinth.index.json", index(url, path).as_str())], more].concat()).verdict;
    assert_eq!(run("https://cdn.modrinth.com/a.jar", "mods/a.jar", &[]), "clean");
    assert_eq!(run("https://evil.example/a.jar", "mods/a.jar", &[]), "blocked");
    assert_eq!(run("https://cdn.modrinth.com/a.jar", "../a.jar", &[]), "blocked");
    assert_eq!(run("https://cdn.modrinth.com/a.jar", "mods/a.jar", &[("overrides/mods/b.jar", "PK")]), "review");
}

#[test]
fn finds_what_a_plugin_needs() {
    let r = check(Kind::Plugin, &[("plugin.yml", "name: A\napi-version: '1.21'\ndepend: [Vault]\nsoftdepend:\n  - PlaceholderAPI\n  - LuckPerms\nother: x\n")]);
    let d = |n: &str, required| Dependency { name: n.into(), required };
    assert_eq!(r.detected.api.as_deref(), Some("1.21"));
    assert_eq!(r.detected.depends, [d("Vault", true), d("PlaceholderAPI", false), d("LuckPerms", false)]);
}

#[test]
fn markdown_drops_anything_that_could_run() {
    let out = markdown::render(r##"<script>alert(1)</script><img src=x onerror=alert(1)><a href="javascript:alert(1)">a</a>[b](javascript:alert(1)) <a href="java&#115;cript:alert(1)">c</a><iframe src="https://x"></iframe><svg onload=alert(1)></svg><p style="position:fixed" class="btn">x</p><form action="/logout"><button>x</button></form>"##).to_lowercase();
    for bad in ["<script", "onerror", "onload", "<iframe", "<svg", "style=", "href=\"javascript", "class=", "<form", "<button", "<script>alert"] { assert!(!out.contains(bad), "{bad} in {out}") }
}

#[test]
fn markdown_keeps_normal_pages_working() {
    let out = markdown::render("# Hi\n\n<center><img src=\"https://a.b/c.png\" width=\"50%\"></center>\n\n[x](https://e.com?a=1&b=2)\n\n```java\nint a;\n```\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n");
    for good in ["width=\"50%\"", "href=\"https://e.com?a=1&amp;b=2\"", "language-java", "nofollow", "loading=\"lazy\"", "tabindex=\"0\"", "align=\"center\"", "<h1>Hi</h1>"] { assert!(out.contains(good), "{good} not in {out}") }
}

#[test]
fn helpers() {
    let v = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
    assert_eq!(compact(&v("1.21.2 1.21 1.21.1 1.19"), &v("1.21.2 1.21.1 1.21 1.20 1.19")), ["1.21–1.21.2", "1.19"]);
    assert_eq!(slugify("RexHomes: Țară & Co"), "rex-homes-tara-co");
    assert_eq!((nearby(1, 3), nearby(5, 9), nearby(1, 9), nearby(4, 9)), (vec![1, 2, 3], vec![1, 0, 4, 5, 6, 0, 9], vec![1, 2, 0, 9], vec![1, 2, 3, 4, 5, 0, 9]));
    for p in ["../a", "a/../b", "a//b", "a/", ""] { assert!(zip::build(&[(p.into(), vec![])]).is_err(), "{p}") }
    assert_eq!(iso(1_797_964_683_636), "2026-12-22T18:38:03Z");
    assert_eq!((count(999), count(1500), count(12_345), count(2_000_000)), ("999".into(), "1.5k".into(), "12k".into(), "2M".into()));
    for s in ["", "a", "ab", "abc", "\u{ff}x"] { assert_eq!(unbase64(&base64url(s.as_bytes())).unwrap(), s.as_bytes()) }
    assert_eq!(dec(&enc("a b/ț&=%")), "a b/ț&=%");
    assert_eq!(dec("100%"), "100%");
    assert_eq!((input::next("//evil.com"), input::next("/\\evil"), input::next("/lists?a=1")), ("/manage", "/manage", "/lists?a=1"));
    assert_eq!(input::search_terms("\" OR * NEAR( -").unwrap(), "\"OR\"* \"NEAR\"*");
    assert_eq!(unhex(&hex(&[0, 255, 16])), [0, 255, 16]);
}

#[test]
fn github_import() {
    let md = "<p align=\"center\">\n  <img src=\".github/icon.png\" alt=\"X logo\" width=\"128\">\n</p>\n\n# X\n\nHomes for Paper. Set one, go back.\n\n<p>\n  <img src=\"https://img.shields.io/badge/a-b\" alt=\"a\">\n</p>\n\n![shot](docs/a.png) [guide](docs/g.md) [site](https://x.y)\n";
    let out = readme::clean(md, "o/r");
    assert!(out.starts_with("Homes for Paper."), "{out}");
    assert!(!out.contains("shields") && !out.contains("icon.png") && !out.contains("# X"));
    for s in ["https://raw.githubusercontent.com/o/r/HEAD/docs/a.png", "(https://github.com/o/r/blob/HEAD/docs/g.md)", "(https://x.y)"] { assert!(out.contains(s), "{s} not in {out}") }
    assert_eq!(readme::summary(&out), "Homes for Paper. Set one, go back.");
    for a in ["https://github.com/o/r", "github.com/o/r.git", "o/r", "https://github.com/o/r/"] { assert_eq!(readme::parse_repo(a).unwrap(), "o/r") }
    for a in ["https://evil.com/o/r", "o", "o/r/../x", "http://127.0.0.1/a/b"] { assert!(readme::parse_repo(a).is_err(), "{a}") }
    assert_eq!(readme::number_from("Homes-1.2.0-nightly.1+abc.jar", "v9"), "1.2.0-nightly.1+abc");
    assert_eq!((readme::number_from("Homes.jar", "v9.1"), readme::channel_from("1.0-rc1"), readme::channel_from("1.0")), ("9.1".into(), "beta", "release"));
}

#[test]
fn every_category_and_kind_has_an_icon() {
    for k in KINDS { assert!(views::icons::has(k.id()), "{}", k.id()); for (c, _) in k.categories() { assert!(views::icons::has(c), "{c}") } }
    for (n, a) in views::icons::ART { assert!(a.split('/').count() == 10 && a.split('/').all(|r| r.len() == 10), "{n}") }
}

fn project(n: i64) -> Project {
    serde_json::from_value(serde_json::json!({ "id": format!("p{n}"), "slug": format!("thing-{n}"), "owner_id": "u", "kind": "plugin", "title": format!("Thing <{n}>"), "summary": "Does \"things\" & more.", "body_html": "<p>Hi</p>", "icon_key": null, "ai": "none", "ai_stated": 1,
        "license": "MIT", "links": "{}", "status": "published", "downloads": n, "follows": 0, "created_at": 0, "updated_at": 0, "published_at": 0, "owner": "me" })).unwrap()
}

#[test]
fn a_full_page_is_escaped_and_quick() {
    let list: Vec<Project> = (0..24).map(project).collect();
    let known: Vec<String> = GAME_VERSIONS.iter().map(|s| s.to_string()).collect();
    let s = Search { kind: Some(Kind::Plugin), ..Default::default() };
    let hits = Hits { list, total: 200, page: 2, pages: 9, facets: Default::default() };
    let look = views::ui::Look { base: "https://x".into(), ..Default::default() };
    let draw = || views::ui::layout(&look, views::ui::Meta { title: "Plugins", ..Default::default() }, views::pages::discover(&s, &hits, &TagMap::new(), &known, true));
    let html = draw();
    assert!(html.contains("Thing &lt;3&gt;") && !html.contains("Thing <3>"));
    assert_eq!(html.matches("<symbol id=\"i-down\"").count(), 1, "each icon is written once");
    let t = std::time::Instant::now();
    for _ in 0..100 { std::hint::black_box(draw()); }
    println!("{} KB, {:?} for each page", html.len() / 1024, t.elapsed() / 100);
}

#[test]
fn warming_up_draws_real_pages() {
    assert_eq!(Kind::Plugin, project(1).kind);
    views::warm_up();
}

#[test]
fn readme_words_survive() {
    use fetch_core::{markdown, readme};
    assert_eq!(readme::summary("# RexDuels\n\nChallenge a player with `/duel <player>`, pick a kit and <b>fight</b> in an arena."), "Challenge a player with /duel <player>, pick a kit and fight in an arena.");
    // Release notes reach Discord as plain lines, whether they were Markdown or GitHub's HTML.
    assert_eq!(markdown::plain("## New\n\n- Faster & smaller\n- `/duel <player>`\n\n<script>x</script>\n\nDone **now**."), "New\n- Faster & smaller\n- /duel <player>\nDone now.");
    assert_eq!(markdown::plain("<h2>New</h2><ul><li>One</li><li>Two</li></ul>"), "New\n- One\n- Two");
}

#[test]
fn draws_an_icon_for_every_title() {
    for (t, l) in [("RexRankMenu", "RRM"), ("RexAFKZone", "RAZ"), ("RexTrade", "RTR"), ("RexEnvoys", "REN"), ("Lootify", "LT"), ("Tomb of the King", "TKN"), ("A", "A"), ("The Of", "TOF"), ("Simple Voice Chat Plus", "SVC")] {
        assert_eq!(fetch_core::made::letters(t).as_deref(), Some(l), "{t}");
        let key = fetch_core::made::key(t).unwrap();
        assert!(fetch_core::made::draw(key.strip_prefix("made/").unwrap()).unwrap().starts_with("<svg "), "{key}");
    }
    for t in ["日本語", "", "!!!", "Дом 2"] { assert_eq!(fetch_core::made::key(t), None, "{t}") }
    for bad in ["", "A", "A9.svg", "a1.svg", "ABCD1.svg", "é1.svg", "1.svg", "<>1.svg", "AB1", ".svg", "é.svg"] { assert_eq!(fetch_core::made::draw(bad), None, "{bad}") }
}

#[test]
fn reads_where_a_mod_goes_and_what_a_modpack_holds() {
    let side = |file: &str, body: &str| check(Kind::Mod, &[(file, body)]).detected.side;
    assert_eq!(side("fabric.mod.json", r#"{"id":"a","environment":"client"}"#).as_deref(), Some("client"));
    assert_eq!(side("fabric.mod.json", r#"{"id":"a","environment":"*"}"#), None);
    assert_eq!(side("META-INF/mods.toml", "clientSideOnly=true\n[[mods]]\nmodId=\"a\"").as_deref(), Some("client"));
    assert_eq!(side("META-INF/neoforge.mods.toml", "[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"minecraft\"\nside=\"BOTH\"\n[[dependencies.a]]\nmodId=\"b\"\nside=\"CLIENT\""), None);
    let index = r#"{"name":"P","versionId":"1","dependencies":{"minecraft":"1.21.4","fabric-loader":"0.16"},"files":[
        {"path":"mods/sodium-fabric-0.5.8+mc1.20.jar","hashes":{"sha512":"AB"},"env":{"client":"required","server":"unsupported"},"downloads":["https://cdn.modrinth.com/data/AANobbMI/versions/x/s.jar"]},
        {"path":"shaderpacks/Nice_Shader_v2.zip","env":{"client":"optional"},"downloads":["https://github.com/a/b/x.zip"]},
        {"path":"config/x.json","downloads":["https://github.com/a/b/x.json"]}, {"path":"mods/../../x.jar","downloads":[]}, {"path":7}]}"#;
    let c = check(Kind::Modpack, &[("modrinth.index.json", index), ("overrides/mods/own-mod.jar", "x"), ("overrides/config/a.txt", "x")]).detected.contents;
    let short: Vec<_> = c.iter().map(|p| (p.name.as_str(), p.kind.as_str(), p.optional, p.bundled)).collect();
    assert_eq!(short, [("Sodium", "mod", false, false), ("Nice Shader", "shader", true, false), ("Own mod", "mod", false, true)]);
    assert_eq!((c[0].modrinth.as_str(), c[0].sha512.as_str(), c[1].modrinth.as_str()), ("AANobbMI", "ab", ""));
}

#[test]
fn checks_email_addresses_and_writes_emails_safely() {
    for ok in ["a@b.co", " Some.One+x@Mail.Example.COM "] { assert!(input::email(ok).is_ok(), "{ok}") }
    assert_eq!(input::email("A.b@EXAMPLE.com").unwrap(), "A.b@example.com");
    for bad in ["", "a", "a@b", "@b.co", "a@b..co", "a@b.co, c@d.ee", "a b@c.de", "a@b.co\nBcc: x@y.zz", "<a@b.co>", "a@@b.co", "a@-b.co"] { assert!(input::email(bad).is_err(), "{bad}") }
    let (html, text) = views::mail::letter(&views::mail::Letter { title: "<script>x</script>", lines: &["a & b"], button: Some(("Go", "https://x.y/?a=1&b=2")), items: &[("T<i>", "body", "https://x.y")], stop: Some("https://x.y/stop") }, "https://x.y");
    assert!(!html.contains("<script>") && !html.contains("<i>") && html.contains("a &amp; b") && text.contains("https://x.y/?a=1&b=2") && text.contains("https://x.y/stop"));
}

#[test]
fn filters_show_counts_and_keep_every_choice_in_the_address() {
    let known: Vec<String> = GAME_VERSIONS.iter().map(|s| s.to_string()).collect();
    let s = Search { kind: Some(Kind::Plugin), categories: vec!["chat".into()], without: vec!["economy".into()], updated: "month".into(), stable: true, source: true, ..Default::default() };
    let q = views::pages::query(&s, 2);
    for part in ["c=chat", "nc=economy", "updated=month", "stable=1", "source=1", "page=2"] { assert!(q.contains(part), "{part} in {q}") }
    let mut facets = fetch_core::model::Facets::default();
    facets.category.insert("chat".into(), 7);
    facets.game.insert(known[3].clone(), 4);
    let hits = Hits { list: vec![project(1)], total: 1, page: 1, pages: 1, facets };
    let html = views::pages::discover(&s, &hits, &TagMap::new(), &known, true).into_string();
    assert!(html.contains("Not economy") && html.contains("Updated in the past month") && html.contains("Stable release") && html.contains("Open source"));
    assert!(html.contains(r#"<span class="n">7</span>"#), "the count next to a category");
    assert!(html.contains(&format!(r#"data-v="{}""#, known[3])), "a version with projects is listed first");
    // On the page for every project, the type is a filter too and stays in the address.
    let all = Search { kind: Some(Kind::Mod), typed: true, ..Default::default() };
    assert!(views::pages::query(&all, 1).contains("type=mod"));
    assert!(views::pages::discover(&all, &hits, &TagMap::new(), &known, true).into_string().contains(r#"action="/search""#));
}
