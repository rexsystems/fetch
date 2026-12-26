//! Every page, as plain functions from data to HTML. Nothing in here waits for anything.
pub mod account;
pub mod admin;
pub mod docs;
pub mod icons;
pub mod mail;
pub mod manage;
pub mod orgs;
pub mod pages;
pub mod project;
pub mod ui;

/// Draws one of each common page and throws it away. A server does this while it starts, so the code is ready before anyone asks for it.
pub fn warm_up() {
    use crate::{catalog::*, markdown, model::*};
    use serde_json::json;
    let list: Vec<Project> = (0..2).filter_map(|n| serde_json::from_value(json!({ "id": "a", "slug": "a", "owner_id": "a", "kind": "plugin", "title": "Aa", "summary": "Aa", "body": "", "body_html": markdown::render("# A\n\n- `a` **b** [c](https://d.e)\n\n|a|b|\n|-|-|\n|c|d|"), "icon_key": (n == 0).then_some("media/a.png"),
        "ai": "assisted", "ai_stated": 1, "license": "MIT", "links": "{\"source\":\"https://a.b\"}", "status": "published", "downloads": 1, "follows": 0, "created_at": 0, "updated_at": 0, "published_at": 0, "owner": "a" })).ok()).collect();
    let known: Vec<String> = GAME_VERSIONS.iter().map(|s| s.to_string()).collect();
    let tags = TagMap::from([("a".to_string(), Tags { category: vec!["fun".into()], loader: vec!["paper".into()], game: known[..4].to_vec() })]);
    let look = ui::Look::default();
    let draw = |body| { std::hint::black_box(ui::layout(&look, ui::Meta { title: "A", path: "/", about: "A", ..Default::default() }, body)); };
    let Some(p) = list.first() else { return };
    draw(pages::home(pages::Home { lead: Some(p), download: None, fresh: &list, popular: &list, chest: &list, trending: &list, tags: &tags, known: &known, counts: &[], signed_in: false, base: "" }));
    draw(pages::discover(&Search { kind: Some(Kind::Plugin), ..Default::default() }, &Hits { list: list.clone(), total: 2, page: 1, pages: 2, facets: Default::default() }, &tags, &known, true));
    draw(project::page(project::Page { p, versions: &[], shots: &[], tags: &tags["a"], known: &known, user: None, following: false, tab: project::Tab::About, version: None, lists: &[], more: &list, alike: &list, members: &[], needs: &[], notes: &[], parts: &[] }));
    draw(account::auth(account::Auth::Login, "", "", "a", &[], false));
    draw(pages::error_page(404, "a"));
}
