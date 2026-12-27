//! The JSON API under `/api/v1`, for Rust-DOS and other clients.

use super::auth::Actor;
use super::recommend;
use super::error::{Error, Result};
use super::service::{games, images, moderation, reports, users};
use super::state::AppState;
use crate::model::*;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, Request, State};
use axum::http::{HeaderValue, Method, header, request::Parts};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use tower_http::cors::{Any, CorsLayer};

pub fn router(state: AppState) -> Router<AppState> {
    // Any site may read and submit anonymously; credentials are never
    // allowed cross-origin, so staff cookies can't be borrowed this way.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);
    Router::new()
        .route("/schema", get(schema))
        .route("/games", get(search).post(create_game))
        .route("/games/lookup", post(lookup))
        .route("/games/{slug}", get(game).patch(update_game))
        .route("/games/{slug}/reports", get(game_reports))
        .route("/games/{slug}/config", get(config))
        .route("/games/{slug}/versions", post(add_version))
        .route("/games/{slug}/blessing", axum::routing::delete(unbless))
        .route("/games/{slug}/images", post(add_image).layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES)))
        .route("/images/{id}", patch(update_image).delete(delete_image))
        .route("/versions/{id}", patch(update_version))
        .route("/reports", post(create_report))
        .route("/reports/{id}", get(report).patch(update_report))
        .route("/reports/{id}/bless", post(bless))
        .route("/moderation/reports", get(mod_reports))
        .route("/moderation/hide-source", post(hide_source))
        .route("/moderation/images", get(mod_images))
        .route("/moderation/log", get(mod_log))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/users", get(list_users).post(create_user))
        .route("/users/{id}", patch(update_user))
        .layer(middleware::from_fn_with_state(state, read_limit))
        .layer(cors)
}

/// Every API request spends from the address's read budget; staff are exempt.
/// Whether the client is a Rust-DOS before 1.11.0, which reads the
/// Windows settings only under their old names
/// (`settings_schema::wants_old_names`), from its `User-Agent`.
struct OldNames(bool);

impl<S: Send + Sync> FromRequestParts<S> for OldNames {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> std::result::Result<Self, Self::Rejection> {
        let agent = parts.headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
        Ok(OldNames(crate::settings_schema::wants_old_names(agent)))
    }
}

/// Whether the client is a Rust-DOS that needs the hardware named
/// (`settings_schema::wants_hardware`), from its `User-Agent`.
struct NameHardware(bool);

impl<S: Send + Sync> FromRequestParts<S> for NameHardware {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> std::result::Result<Self, Self::Rejection> {
        let agent = parts.headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
        Ok(NameHardware(crate::settings_schema::wants_hardware(agent)))
    }
}

/// `report` as the client reads it.
fn for_client(mut report: ReportInfo, old: &OldNames) -> ReportInfo {
    if old.0 {
        recommend::report_for_old_client(&mut report);
    }
    report
}

async fn read_limit(State(state): State<AppState>, actor: Actor, req: Request, next: Next) -> Response {
    if !actor.is_staff()
        && let Err(e) = state.limits().read(actor.key)
    {
        return e.into_response();
    }
    next.run(req).await
}

async fn schema() -> Json<SchemaInfo> {
    Json(schema_info())
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: u64,
    /// `all` (the default), `dos` or `windows`.
    #[serde(default)]
    platform: String,
}

async fn search(State(s): State<AppState>, actor: Actor, Query(q): Query<SearchQuery>) -> Result<Json<Vec<GameSummary>>> {
    let platform = PlatformFilter::parse(&q.platform).ok_or_else(|| Error::invalid("platform must be all, dos or windows"))?;
    Ok(Json(games::search(&s.db, &actor, &q.q, platform, q.page).await?))
}

async fn create_game(State(s): State<AppState>, actor: Actor, Json(input): Json<NewGame>) -> Result<Json<GameDetail>> {
    Ok(Json(games::create(&s, &actor, input).await?))
}

async fn lookup(State(s): State<AppState>, actor: Actor, Json(req): Json<LookupRequest>) -> Result<Json<Vec<LookupMatch>>> {
    Ok(Json(games::lookup(&s.db, &actor, req).await?))
}

async fn game(State(s): State<AppState>, actor: Actor, Path(slug): Path<String>) -> Result<Json<GameDetail>> {
    Ok(Json(games::get(&s.db, &actor, &slug).await?))
}

async fn update_game(State(s): State<AppState>, actor: Actor, Path(slug): Path<String>, Json(p): Json<GamePatch>) -> Result<Json<GameDetail>> {
    Ok(Json(games::update(&s, &actor, &slug, p).await?))
}

async fn game_reports(State(s): State<AppState>, actor: Actor, old: OldNames, Path(slug): Path<String>) -> Result<Json<Vec<ReportInfo>>> {
    let reports = reports::for_game(&s.db, &actor, &slug).await?;
    Ok(Json(reports.into_iter().map(|r| for_client(r, &old)).collect()))
}

#[derive(Deserialize)]
struct ConfigQuery {
    version: Option<i64>,
    #[serde(default)]
    format: Option<String>,
}

/// The recommended settings, as JSON or (`format=ini`) as a config fragment.
/// It depends on the client's `User-Agent`, so no cache may keep it.
async fn config(
    State(s): State<AppState>,
    actor: Actor,
    old: OldNames,
    hardware: NameHardware,
    Path(slug): Path<String>,
    Query(q): Query<ConfigQuery>,
) -> Result<Response> {
    let mut rec = reports::recommendation(&s.db, &actor, &slug, q.version).await?;
    if hardware.0 {
        recommend::name_hardware(&mut rec);
    }
    if old.0 {
        recommend::for_old_client(&mut rec);
    }
    let mut res = match q.format.as_deref() {
        None | Some("json") => Json(rec).into_response(),
        Some("ini") => {
            let mut res = rec.ini.into_response();
            res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            res
        }
        Some(_) => return Err(Error::invalid("format is json or ini")),
    };
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res.headers_mut().insert(header::VARY, HeaderValue::from_static("user-agent"));
    Ok(res)
}

async fn add_version(State(s): State<AppState>, actor: Actor, Path(slug): Path<String>, Json(v): Json<NewVersion>) -> Result<Json<VersionInfo>> {
    Ok(Json(games::add_version(&s, &actor, &slug, v).await?))
}

#[derive(Deserialize)]
struct VersionQuery {
    version: Option<i64>,
}

async fn unbless(State(s): State<AppState>, actor: Actor, Path(slug): Path<String>, Query(q): Query<VersionQuery>) -> Result<Json<serde_json::Value>> {
    reports::unbless(&s, &actor, &slug, q.version).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ImageQuery {
    #[serde(default)]
    kind: String,
}

/// The body is the picture's file.
async fn add_image(State(s): State<AppState>, actor: Actor, Path(slug): Path<String>, Query(q): Query<ImageQuery>, body: Bytes) -> Result<Json<ImageInfo>> {
    let kind = ImageKind::parse(&q.kind).ok_or_else(|| Error::invalid("kind must be box or screenshot"))?;
    Ok(Json(images::add(&s, &actor, &slug, kind, body.to_vec()).await?))
}

#[derive(Deserialize)]
struct ImagePatch {
    approved: bool,
}

async fn update_image(State(s): State<AppState>, actor: Actor, Path(id): Path<i64>, Json(p): Json<ImagePatch>) -> Result<Json<ImageInfo>> {
    Ok(Json(images::set_approved(&s, &actor, id, p.approved).await?))
}

async fn delete_image(State(s): State<AppState>, actor: Actor, Path(id): Path<i64>) -> Result<Json<serde_json::Value>> {
    images::delete(&s, &actor, id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn mod_images(State(s): State<AppState>, actor: Actor) -> Result<Json<Vec<ModImage>>> {
    Ok(Json(images::waiting(&s.db, &actor).await?))
}

async fn update_version(State(s): State<AppState>, actor: Actor, Path(id): Path<i64>, Json(p): Json<VersionPatch>) -> Result<Json<VersionInfo>> {
    Ok(Json(games::update_version(&s, &actor, id, p).await?))
}

async fn create_report(State(s): State<AppState>, actor: Actor, old: OldNames, Json(r): Json<NewReport>) -> Result<Json<ReportSaved>> {
    let saved = reports::create(&s, &actor, r).await?;
    Ok(Json(ReportSaved { report: for_client(saved.report, &old), ..saved }))
}

async fn report(State(s): State<AppState>, actor: Actor, old: OldNames, Path(id): Path<i64>) -> Result<Json<ReportInfo>> {
    Ok(Json(for_client(reports::get(&s.db, &actor, id).await?, &old)))
}

async fn update_report(State(s): State<AppState>, actor: Actor, old: OldNames, Path(id): Path<i64>, Json(p): Json<ReportPatch>) -> Result<Json<ReportInfo>> {
    Ok(Json(for_client(reports::update(&s, &actor, id, p).await?, &old)))
}

async fn bless(State(s): State<AppState>, actor: Actor, old: OldNames, Path(id): Path<i64>) -> Result<Json<ReportInfo>> {
    Ok(Json(for_client(reports::bless(&s, &actor, id).await?, &old)))
}

#[derive(Deserialize)]
struct ModQuery {
    #[serde(default)]
    hidden: bool,
    source: Option<String>,
    #[serde(default)]
    page: u64,
}

async fn mod_reports(State(s): State<AppState>, actor: Actor, old: OldNames, Query(q): Query<ModQuery>) -> Result<Json<Vec<ModReport>>> {
    let reports = moderation::reports(&s.db, &actor, q.hidden, q.source.as_deref(), q.page).await?;
    Ok(Json(reports.into_iter().map(|m| ModReport { report: for_client(m.report, &old), ..m }).collect()))
}

#[derive(Deserialize)]
struct HideSource {
    source: String,
}

async fn hide_source(State(s): State<AppState>, actor: Actor, Json(b): Json<HideSource>) -> Result<Json<serde_json::Value>> {
    let hidden = moderation::hide_source(&s, &actor, &b.source).await?;
    Ok(Json(serde_json::json!({ "hidden": hidden })))
}

#[derive(Deserialize)]
struct PageQuery {
    #[serde(default)]
    page: u64,
}

async fn mod_log(State(s): State<AppState>, actor: Actor, Query(q): Query<PageQuery>) -> Result<Json<Vec<ModLogEntry>>> {
    Ok(Json(moderation::log(&s.db, &actor, q.page).await?))
}

#[derive(Deserialize)]
struct Login {
    username: String,
    password: String,
}

/// Returns a bearer token for `Authorization: Bearer <token>`.
async fn login(State(s): State<AppState>, actor: Actor, Json(b): Json<Login>) -> Result<Json<serde_json::Value>> {
    let (token, user) = users::login(&s, &actor, &b.username, &b.password).await?;
    Ok(Json(serde_json::json!({ "token": token, "user": user })))
}

async fn logout(State(s): State<AppState>, actor: Actor) -> Result<Json<serde_json::Value>> {
    users::logout(&s, &actor).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn me(actor: Actor) -> Json<Option<UserInfo>> {
    Json(actor.user)
}

async fn list_users(State(s): State<AppState>, actor: Actor) -> Result<Json<Vec<UserAdminInfo>>> {
    Ok(Json(users::list(&s.db, &actor).await?))
}

#[derive(Deserialize)]
struct NewUser {
    username: String,
    password: String,
    role: Role,
}

async fn create_user(State(s): State<AppState>, actor: Actor, Json(b): Json<NewUser>) -> Result<Json<UserAdminInfo>> {
    Ok(Json(users::create(&s, &actor, &b.username, &b.password, b.role).await?))
}

#[derive(Deserialize)]
struct UserPatch {
    role: Option<Role>,
    disabled: Option<bool>,
    password: Option<String>,
}

async fn update_user(State(s): State<AppState>, actor: Actor, Path(id): Path<i64>, Json(b): Json<UserPatch>) -> Result<Json<UserAdminInfo>> {
    Ok(Json(users::update(&s, &actor, id, b.role, b.disabled, b.password).await?))
}
