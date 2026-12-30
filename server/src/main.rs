//! The coordination page: who works on what in every project, and what goes into each release.
//! Two listeners on loopback. `PUBLIC` is what the web server passes on.
//! `GATE` is reached only through a sign-in proxy (OAuth2 Proxy), which vouches for the owner.
mod guest;
mod kinds;
mod log;
mod mcp;
mod nudge;
mod preview;
mod store;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{collections::HashMap, env, sync::Arc};
use store::Store;

const COOKIE: &str = "__Host-coordination";
const SESSION: f64 = 30. * 86400.;
const SHARE: f64 = 86400.;

pub struct App {
    pub store: Store,
    owner: String,
    site: String,
    gate: String,
    page: String,
    guest: String,
}
type Shared = State<Arc<App>>;
pub type Fault = Box<dyn std::error::Error + Send + Sync>;

/// A database that is away is the only failure a caller cannot cause.
pub struct Down(Fault);
impl<E: Into<Fault>> From<E> for Down {
    fn from(e: E) -> Self {
        Down(e.into())
    }
}
impl IntoResponse for Down {
    fn into_response(self) -> Response {
        eprintln!("{:?}", self.0);
        (StatusCode::SERVICE_UNAVAILABLE, "Storage is not answering").into_response()
    }
}

pub fn secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("no randomness");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    let all = headers.get(header::COOKIE)?.to_str().ok()?;
    all.split("; ").find_map(|c| c.strip_prefix(COOKIE)?.strip_prefix('='))
}

async fn signed_in(app: &App, headers: &HeaderMap) -> Result<bool, Fault> {
    match cookie(headers) {
        Some(token) => app.store.pass("session", token).await,
        None => Ok(false),
    }
}

async fn page(State(app): Shared, headers: HeaderMap) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        // Whoever draws the preview of a link in a message would see only the way to the sign-in.
        let agent = headers.get(header::USER_AGENT).and_then(|a| a.to_str().ok()).unwrap_or("").to_lowercase();
        if ["facebookexternalhit", "bot", "whatsapp", "preview"].iter().any(|w| agent.contains(w)) {
            return Ok(Html(format!("<!doctype html><meta charset=utf-8><title>Coordination</title>{}", head(&format!("{}/preview.png?v=2", app.site), "Coordination", WHAT))).into_response());
        }
        return Ok(Redirect::to(&app.gate).into_response());
    }
    Ok(([(header::CACHE_CONTROL, "no-store")], Html(app.page.clone())).into_response())
}

/// Everything the page draws. It asks every few seconds and mostly hears "nothing new".
async fn state(State(app): Shared, headers: HeaderMap) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let tag = app.store.tag();
    if headers.get(header::IF_NONE_MATCH).is_some_and(|t| t.as_bytes() == tag.as_bytes()) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let body = app.store.state().await?;
    Ok(([(header::ETAG, tag), (header::CACHE_CONTROL, "no-cache".into())], Json(body)).into_response())
}

/// What happened and when: ?project=orchard&thing=A12&before=ID, a hundred at a time.
async fn history(State(app): Shared, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let word = |name| q.get(name).map(String::as_str).filter(|s| !s.is_empty());
    let list = app.store.log(word("project"), word("thing"), word("before").and_then(|b| b.parse().ok()), 100).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(list)).into_response())
}

/// On the gate only. OAuth2 Proxy has checked the Google account and names it here.
async fn enter(State(app): Shared, headers: HeaderMap) -> Result<Response, Down> {
    let who = headers.get("x-forwarded-email").and_then(|h| h.to_str().ok());
    if who != Some(app.owner.as_str()) {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    let code = secret();
    app.store.issue("code", &code, 60.).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Redirect::to(&format!("{}/enter?code={code}", app.site))).into_response())
}

/// Trades the one-time code for a cookie of this host alone.
async fn arrive(State(app): Shared, Query(q): Query<HashMap<String, String>>) -> Result<Response, Down> {
    if !app.store.spend(q.get("code").map_or("", |c| c)).await? {
        return Ok(Redirect::to(&app.gate).into_response());
    }
    let token = secret();
    app.store.issue("session", &token, SESSION).await?;
    let set = format!("{COOKIE}={token}; Path=/; Max-Age={SESSION}; HttpOnly; Secure; SameSite=Lax");
    Ok(([(header::SET_COOKIE, set), (header::CACHE_CONTROL, "no-store".into())], Redirect::to("/")).into_response())
}

async fn leave(State(app): Shared, headers: HeaderMap) -> Result<Response, Down> {
    if let Some(token) = cookie(&headers) {
        app.store.revoke(token).await?;
    }
    let clear = format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax");
    Ok(([(header::SET_COOKIE, clear)], Html("<!doctype html><meta name=viewport content='width=device-width'><meta name=color-scheme content='dark'><body style='font:1.1rem system-ui;padding:3rem 1.5rem'>Signed out. <a href='/'>Sign in again</a>")).into_response())
}

/// Makes a link to one project for somebody else. A page of another site cannot ask for it: the cookie is Lax and the body is JSON.
async fn share(State(app): Shared, headers: HeaderMap, Json(body): Json<Value>) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let token = &secret()[..40];
    if !app.store.share(body["project"].as_str().unwrap_or(""), token, SHARE).await? {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(json!({"path": format!("/s/{token}")}))).into_response())
}

/// Ends every link to a project.
async fn unshare(State(app): Shared, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    app.store.unshare(q.get("project").map_or("", |p| p)).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Asks about "picked" pieces of work or "branches" that nobody is on, or with "working" for an update on all of these, or about a stuck "agent", or puts away what was heard ("seen"). Only the page itself can, as with links.
async fn nudge(State(app): Shared, headers: HeaderMap, Json(body): Json<Value>) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    if let Some(id) = body["seen"].as_i64() {
        app.store.seen(id).await?;
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    if let Some(n) = body["agent"].as_i64() {
        let id = app.store.stuck(body["project"].as_str().unwrap_or(""), n).await?;
        return Ok(id.map_or_else(|| StatusCode::NOT_FOUND.into_response(), |id| Json(json!({"id": id})).into_response()));
    }
    let older = body["older"].as_i64().unwrap_or(0).clamp(0, 999) as i32;
    Ok(match app.store.nudge(body["project"].as_str().unwrap_or(""), &body["branches"], &body["working"], &body["picked"], older).await? {
        Some(id) => Json(json!({"id": id})).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

/// Takes it back, as long as nobody has heard it.
async fn unnudge(State(app): Shared, headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Down> {
    if !signed_in(&app, &headers).await? {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    }
    let undone = app.store.unnudge(q.get("id").and_then(|i| i.parse().ok()).unwrap_or(0)).await?;
    Ok(if undone { StatusCode::NO_CONTENT } else { StatusCode::CONFLICT }.into_response())
}

/// The same page for whoever has a link. The three below take nothing but the link, and all they can do is read.
async fn guest_page(State(app): Shared, Path(token): Path<String>) -> Result<Response, Down> {
    let Some((project, _)) = app.store.shared(&token).await? else {
        return Ok((StatusCode::GONE, [(header::CACHE_CONTROL, "no-store")], Html(ENDED)).into_response());
    };
    let head = head(&format!("{}/s/{token}/preview.png", app.site), project["name"].as_str().unwrap_or("Coordination"), &format!("{WHAT} This link works for one day."));
    Ok(([(header::CACHE_CONTROL, "no-store")], Html(app.guest.replace("{{preview}}", &head))).into_response())
}

/// What a messenger shows of the link: this project's name and the icons of its agents.
async fn guest_preview(State(app): Shared, Path(token): Path<String>) -> Result<Response, Down> {
    let Some((project, _)) = app.store.shared(&token).await? else {
        return Ok(StatusCode::GONE.into_response());
    };
    let who = preview::who(&app.store.state().await?, &project["key"]);
    let name = project["name"].as_str().unwrap_or("").to_string();
    let png = tokio::task::spawn_blocking(move || preview::png(&name, &who)).await.ok().flatten();
    Ok(png.map(|p| ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=300")], p)).ok_or(StatusCode::NOT_FOUND).into_response())
}

async fn guest_state(State(app): Shared, Path(token): Path<String>, headers: HeaderMap) -> Result<Response, Down> {
    let Some((project, until)) = app.store.shared(&token).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let tag = app.store.tag();
    if headers.get(header::IF_NONE_MATCH).is_some_and(|t| t.as_bytes() == tag.as_bytes()) {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let body = guest::state(&app.store.state().await?, &project, until);
    Ok(([(header::ETAG, tag), (header::CACHE_CONTROL, "no-cache".into())], Json(body)).into_response())
}

async fn guest_log(State(app): Shared, Path(token): Path<String>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Down> {
    let Some((project, _)) = app.store.shared(&token).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let word = |name| q.get(name).map(String::as_str).filter(|s| !s.is_empty());
    let list = app.store.log_of(project["key"].as_str().unwrap_or(""), word("thing"), word("before").and_then(|b| b.parse().ok()), 100).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(guest::log(&list))).into_response())
}

async fn machine(app: &App, headers: &HeaderMap) -> Result<Option<String>, Fault> {
    let key = headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).and_then(|h| h.strip_prefix("Bearer "));
    match key {
        Some(key) => app.store.machine(key).await,
        None => Ok(None),
    }
}

/// What the watcher on each computer sees by itself: threads, load and, on the release host, git.
async fn watch(State(app): Shared, headers: HeaderMap, body: Bytes) -> Result<Response, Down> {
    let Some(machine) = machine(&app, &headers).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let Ok(seen) = serde_json::from_slice::<Value>(&body) else {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };
    app.store.watch(&machine, &seen).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn rpc(State(app): Shared, headers: HeaderMap, body: Bytes) -> Result<Response, Down> {
    // No page of any site has business here.
    if headers.contains_key(header::ORIGIN) {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    let Some(machine) = machine(&app, &headers).await? else {
        return Ok((StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"))]).into_response());
    };
    let text = |name| headers.get(name).and_then(|h| h.to_str().ok()).filter(|s| !s.is_empty());
    let Ok(message) = serde_json::from_slice::<Value>(&body) else {
        let e = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Not JSON"}});
        return Ok((StatusCode::BAD_REQUEST, Json(e)).into_response());
    };
    let who = mcp::Caller { machine: &machine, agent: text("x-agent"), project: text("x-project") };
    let (status, answer) = mcp::answer(&app.store, &app.site, &who, text("mcp-protocol-version"), &message).await?;
    let status = StatusCode::from_u16(status)?;
    Ok(match answer {
        Some(a) => (status, Json(a)).into_response(),
        None => status.into_response(),
    })
}

fn asset(kind: &'static str, body: impl IntoResponse) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], body)
}

const WHAT: &str = "Who is working on what, and what ships next.";
/// What messengers show of a link. A project's name comes from T3, so it is made harmless here.
fn head(picture: &str, title: &str, text: &str) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let of = |key: &str, value: &str| format!("<meta property=\"og:{key}\" content=\"{}\">", safe(value));
    [of("type", "website"), of("site_name", "Coordination"), of("title", title), of("description", text), of("image", picture), of("image:width", "1200"), of("image:height", "630"),
        "<meta name=\"twitter:card\" content=\"summary_large_image\"><link rel=\"apple-touch-icon\" href=\"/icon.png\">".into()].concat()
}

const HTML: &str = include_str!("../../web/index.html");
const ENDED: &str = "<!doctype html><html lang=en><meta charset=utf-8><title>This link has ended</title><meta name=viewport content='width=device-width'><meta name=color-scheme content=dark><link rel=stylesheet href=/app.css><body class=ended><h1>This link has ended</h1><p>Links work for one day. Ask whoever sent it for a new one.</p></html>";
const CSS: &str = include_str!("../../web/app.css");
const JS: &str = include_str!("../../web/app.js");
const ICON: &str = include_str!("../../web/icon.svg");

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Fault> {
    let var = |name: &str, or: &str| env::var(name).unwrap_or_else(|_| or.into());
    let store = Store::open(&var("DATABASE", "host=/var/run/postgresql user=coordination dbname=coordination")).await?;
    // coordination key mini "Mac mini" mini    adds that computer, or gives it a new key and ends the old one. Prints it once.
    let args: Vec<_> = env::args().skip(1).collect();
    let word = |i: usize| args.get(i).map(String::as_str);
    match (word(0), word(1)) {
        (None, _) => {}
        (Some("key"), Some(id)) => {
            let key = format!("coord_{}", secret());
            store.set_key(id, word(2), word(3), &key).await?;
            println!("{key}");
            return Ok(());
        }
        _ => return Err("Usage: coordination [key COMPUTER [NAME [mini|laptop|tower]]]".into()),
    }
    let stamp = &store::hex(&store::hash(&format!("{CSS}{JS}{ICON}")))[..12];
    let home = var("HOME_URL", "");
    // Between these two marks stands what only the owner gets.
    let guest: String = HTML.split("<!--owner-->").enumerate().map(|(i, s)| if i == 0 { s } else { s.split_once("<!--/owner-->").map_or("", |(_, rest)| rest) }).collect();
    let site = var("SITE", "http://127.0.0.1:8799");
    let app = Arc::new(App {
        store,
        owner: var("OWNER", "nobody"),
        site: site.clone(),
        gate: var("GATE_URL", "http://127.0.0.1:8800/coordination/enter"),
        guest: guest.replace("{{v}}", stamp).replace("<body>", "<body data-guest>"),
        page: HTML.replace("{{v}}", stamp).replace("{{preview}}", &head(&format!("{site}/preview.png?v=2"), "Coordination", WHAT)).replace("{{home}}", &if home.is_empty() { String::new() } else { format!("<a href=\"{home}\">Infra</a>") }),
    });
    let public = Router::new()
        .route("/", get(page))
        .route("/enter", get(arrive))
        .route("/sign-out", post(leave))
        .route("/api/state", get(state))
        .route("/api/log", get(history))
        .route("/api/share", post(share).delete(unshare))
        .route("/api/nudge", post(nudge).delete(unnudge))
        .route("/s/{token}", get(guest_page))
        .route("/s/{token}/preview.png", get(guest_preview))
        .route("/s/{token}/api/state", get(guest_state))
        .route("/s/{token}/api/log", get(guest_log))
        .route("/api/watch", post(watch))
        .route("/mcp", post(rpc))
        .route("/app.css", get(|| async { asset("text/css", CSS) }))
        .route("/app.js", get(|| async { asset("text/javascript", JS) }))
        .route("/icon.svg", get(|| async { asset("image/svg+xml", ICON) }))
        .route("/i/{name}", get(|Path(name): Path<String>| async move { kinds::picture(&name).map(|p| asset("image/svg+xml", p)).ok_or(StatusCode::NOT_FOUND) }))
        .route("/icon.png", get(|| async { asset("image/png", include_bytes!("../../web/icon.png").as_slice()) }))
        .route("/preview.png", get(|| async { asset("image/png", preview::ALL.as_slice()) }))
        .route("/healthz", get(|State(app): Shared| async move { app.store.ping().await.map(|_| "ok").map_err(Down) }))
        .layer(DefaultBodyLimit::max(512 * 1024))
        .with_state(app.clone());
    let gate = Router::new().route("/coordination/enter", get(enter)).with_state(app);
    let at = var("PUBLIC", "127.0.0.1:8799");
    let public = axum::serve(tokio::net::TcpListener::bind(&at).await?, public);
    let gate = axum::serve(tokio::net::TcpListener::bind(var("GATE", "127.0.0.1:8800")).await?, gate);
    println!("Listening on {at}");
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        r = async { public.await } => r?,
        r = async { gate.await } => r?,
        _ = term.recv() => {}
    }
    Ok(())
}
