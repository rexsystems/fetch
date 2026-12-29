//! Fetch, as a Cloudflare Worker. The parts that don't need Cloudflare are in core/.
mod admin;
mod api;
mod auth;
mod auto;
mod core;
mod depends;
mod heavy;
mod logins;
mod mail;
mod mcp;
mod mirrors;
mod oauth;
mod orgs;
mod projects;
mod remote;
mod web;

use crate::core::{Core, Oops};
pub use heavy::Heavy;
use worker::*;

#[event(start)]
fn start() { fetch_core::views::warm_up() }

#[event(fetch)]
async fn fetch(req: Request, env: Env, ctx: Context) -> Result<Response> { web::serve(req, env, ctx).await }

#[event(scheduled)]
async fn scheduled(e: ScheduledEvent, env: Env, _: ScheduleContext) {
    let log = |what: &str, r: core::Res<()>| if let Err(e) = r { console_error!("{what}: {e:?}") };
    let c = match Core::new(env) { Ok(c) => c, Err(Oops::Bug(m)) => return console_error!("timer: {m}"), Err(_) => return };
    if e.cron() == "17 3 * * *" { return log("nightly", projects::nightly(&c).await) }
    log("mail", mail::news(&c).await);
    log("imports", remote::run_imports(&c, 3).await);
    // Its own object, because reading releases and files takes longer than a timer gets.
    log("releases", c.ask::<bool>("sync", "sync", &"").await.map(|_| ()));
    log("trends", projects::trends(&c).await);
    log("hashes", projects::missing_hashes(&c).await);
    log("names", depends::work(&c).await);
    for _ in 0..2 { match c.ask::<bool>("mirror", "mirror", &"").await { Ok(true) => {} Ok(false) => break, r => { log("mirrors", r.map(|_| ())); break } } }
    log("suspensions", admin::lift_ended(&c).await);
}
