//! The database, the file store, and a way to hand heavy work to a Durable Object.
use fetch_core::Fail;
use fetch_core::util::{now, set_now};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::JsValue;
use worker::*;

/// Either something the person can fix, or a bug that only gets logged.
#[derive(Debug)]
pub enum Oops { Said(Fail), Bug(String) }
pub type Res<T> = std::result::Result<T, Oops>;
impl From<Fail> for Oops { fn from(f: Fail) -> Self { Oops::Said(f) } }
impl From<worker::Error> for Oops { fn from(e: worker::Error) -> Self { Oops::Bug(e.to_string()) } }
impl From<serde_json::Error> for Oops { fn from(e: serde_json::Error) -> Self { Oops::Bug(e.to_string()) } }
pub fn stop<T>(status: u16, msg: impl Into<String>) -> Res<T> { Err(Oops::Said(Fail { status, msg: msg.into() })) }

/// One value for a query.
#[derive(Clone)]
pub struct Arg(JsValue);
impl From<&str> for Arg { fn from(s: &str) -> Self { Arg(JsValue::from_str(s)) } }
impl From<&&str> for Arg { fn from(s: &&str) -> Self { Arg(JsValue::from_str(s)) } }
impl From<&String> for Arg { fn from(s: &String) -> Self { Arg(JsValue::from_str(s)) } }
impl From<String> for Arg { fn from(s: String) -> Self { Arg(JsValue::from_str(&s)) } }
impl From<i64> for Arg { fn from(n: i64) -> Self { Arg(JsValue::from_f64(n as f64)) } }
impl From<bool> for Arg { fn from(b: bool) -> Self { Arg(JsValue::from_f64(b as i64 as f64)) } }
impl<T: Into<Arg>> From<Option<T>> for Arg { fn from(o: Option<T>) -> Self { o.map_or(Arg(JsValue::NULL), Into::into) } }

pub struct Query { stmt: D1PreparedStatement }
impl Query {
    pub fn new(db: &D1Database, sql: &str, args: Vec<Arg>) -> Res<Query> {
        let stmt = db.prepare(sql);
        Ok(Query { stmt: if args.is_empty() { stmt } else { stmt.bind(&args.into_iter().map(|a| a.0).collect::<Vec<_>>())? } })
    }
    pub async fn one<T: DeserializeOwned>(self) -> Res<Option<T>> { Ok(self.stmt.first::<T>(None).await?) }
    pub async fn all<T: DeserializeOwned>(self) -> Res<Vec<T>> { Ok(self.stmt.all().await?.results()?) }
    /// How many rows it changed.
    pub async fn run(self) -> Res<i64> { changed(&self.stmt.run().await?) }
    /// The first column of the first row.
    pub async fn value<T: DeserializeOwned>(self, column: &str) -> Res<Option<T>> { Ok(self.stmt.first::<T>(Some(column)).await?) }
    pub async fn count(self) -> Res<i64> { Ok(self.value::<i64>("n").await?.unwrap_or(0)) }
}
pub fn changed(r: &D1Result) -> Res<i64> { Ok(r.meta()?.and_then(|m| m.changes).unwrap_or(0) as i64) }
#[macro_export]
macro_rules! q { ($c:expr, $sql:expr $(, $a:expr)* $(,)?) => { $crate::core::Query::new(&$c.db, $sql.as_ref(), vec![$($crate::core::Arg::from($a)),*])? } }

#[derive(Clone)]
pub struct Core { pub env: Env, pub db: std::rc::Rc<D1Database>, pub base: String }
impl Core {
    pub fn new(env: Env) -> Res<Core> {
        set_now(Date::now().as_millis() as i64);
        Ok(Core { db: std::rc::Rc::new(env.d1("DB")?), base: env.var("BASE_URL")?.to_string(), env })
    }
    pub fn files(&self) -> Res<Bucket> { Ok(self.env.bucket("FILES")?) }
    pub fn local(&self) -> bool { self.base.starts_with("http://localhost") }

    /// One trip to the database for several queries, all or nothing.
    pub async fn batch(&self, list: Vec<Query>) -> Res<Vec<D1Result>> { Ok(self.db.batch(list.into_iter().map(|q| q.stmt).collect()).await?) }

    /// A Worker on the free plan gets 10 ms of CPU for a request, a Durable Object gets 30 seconds. It keeps no state, so any instance will do.
    pub async fn heavy(&self, name: &str, path: &str, init: RequestInit) -> Res<Response> {
        let stub = self.env.durable_object("HEAVY")?.get_by_name(name)?;
        Ok(stub.fetch_with_request(Request::new_with_init(&format!("https://heavy/{path}"), &init)?).await?)
    }
    pub async fn ask<T: DeserializeOwned>(&self, name: &str, path: &str, body: &impl Serialize) -> Res<T> {
        let mut init = RequestInit::new();
        init.with_method(Method::Post).with_body(Some(JsValue::from_str(&serde_json::to_string(body)?)));
        let mut r = self.heavy(name, path, init).await?;
        match r.status_code() { 200 => Ok(r.json().await?), 500.. => Err(Oops::Bug(r.text().await?)), s => stop(s, r.text().await?) }
    }

    pub async fn limit(&self, binding: &str, key: &str) -> Res<bool> { Ok(self.env.rate_limiter(binding)?.limit(key.into()).await?.success) }
    pub async fn limit_write(&self, user: &str) -> Res<()> { if self.limit("RL_WRITE", user).await? { Ok(()) } else { stop(429, "Too many changes at once. Wait a minute, then try again.") } }
}

pub async fn get(url: &str, headers: &[(&str, &str)]) -> Res<Response> {
    let mut init = RequestInit::new();
    init.with_redirect(RequestRedirect::Manual);
    let h = Headers::new();
    h.set("User-Agent", "rexsystems/fetch (https://fetch.rexsystems.me)")?;
    for (k, v) in headers { h.set(k, v)? }
    init.with_headers(h);
    Ok(Fetch::Request(Request::new_with_init(url, &init)?).send().await?)
}
pub fn minutes(n: i64) -> i64 { now() + n * 60_000 }
