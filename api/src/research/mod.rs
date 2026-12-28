//! Research dashboard access. Queries use a separate view-only login. The application's
//! ordinary database connection authenticates the PI and appends access and export history.

pub(crate) mod blind;
mod blind_api;
mod core_export;
mod explanations;
mod export;
mod graph;

use std::path::PathBuf;
use std::time::Duration;

use axum::extract::{FromRequestParts, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, VARY};
use axum::http::{request::Parts, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

use crate::auth::{bearer_token, sha256_hex, AuthTeacher};
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::AppState;

const MAX_PAGE: i32 = 100;
const MAX_EXPORT: i32 = 500;
const REAUTH_HOURS: i32 = 12;
/// The graph view draws at most this many points; a larger scope must be narrowed first.
const MAX_GRAPH_NODES: i64 = 2_000;

/// Reject a writer login even if it was mistakenly supplied in the reader setting. A reader
/// also starts read-only transactions and cannot query teachers' identity or session tables.
pub async fn connect_reader(url: &str, writer: &PgPool) -> anyhow::Result<PgPool> {
    let (writer_db, writer_role): (String, String) =
        sqlx::query_as("SELECT current_database()::text, current_user::text")
            .fetch_one(writer)
            .await?;
    let reader = PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(Duration::from_secs(5))
        .after_connect(|db, _| {
            Box::pin(async move {
                sqlx::query("SET default_transaction_read_only = on")
                    .execute(&mut *db)
                    .await?;
                sqlx::query("SET statement_timeout = '10s'")
                    .execute(&mut *db)
                    .await?;
                Ok(())
            })
        })
        .connect(url)
        .await?;
    let (reader_db, reader_role, restricted): (String, String, bool) = sqlx::query_as(
        "SELECT current_database()::text, current_user::text,
           NOT EXISTS (
             SELECT 1 FROM pg_roles r WHERE pg_has_role(current_user, r.oid, 'MEMBER')
               AND (r.rolsuper OR r.rolcreatedb OR r.rolcreaterole OR r.rolreplication OR r.rolbypassrls)
           )
           AND NOT has_schema_privilege('public', 'CREATE')
           AND NOT has_schema_privilege('research', 'CREATE')
           AND has_schema_privilege('research', 'USAGE')
           AND NOT EXISTS (
             SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname NOT IN ('pg_catalog', 'information_schema', 'research')
                AND n.nspname NOT LIKE 'pg_temp_%' AND c.relkind IN ('r','p','v','m','f')
                AND has_table_privilege(c.oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER')
           )
           AND NOT EXISTS (
             SELECT 1 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname = 'research' AND c.relkind = 'v'
                AND (NOT has_table_privilege(c.oid, 'SELECT')
                     OR has_table_privilege(c.oid, 'INSERT, UPDATE, DELETE, TRUNCATE, REFERENCES, TRIGGER'))
           )",
    )
    .fetch_one(&reader)
    .await?;
    anyhow::ensure!(
        reader_db == writer_db && reader_role != writer_role && restricted,
        "research connection is not a restricted login for this database"
    );
    Ok(reader)
}

pub(super) struct Access {
    pub(super) actor: AuthTeacher,
    pub(super) reader: PgPool,
    expires_at: chrono::DateTime<chrono::Utc>,
}

impl FromRequestParts<AppState> for Access {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let actor = AuthTeacher::from_request_parts(parts, state).await?;
        actor.require_pi()?;
        let token = bearer_token(&parts.headers)
            .ok_or_else(|| AppError::Unauthorized("請先登入。".into()))?;
        let expires_at = sqlx::query_scalar(
            "SELECT LEAST(expires_at, created_at + make_interval(hours => $3))
               FROM sessions WHERE token_hash = $1 AND teacher_id = $2
                AND revoked_at IS NULL AND expires_at > now()
                AND created_at >= now() - make_interval(hours => $3)",
        )
        .bind(sha256_hex(token))
        .bind(actor.id())
        .bind(REAUTH_HOURS)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::Unauthorized("研究資料需要近期的登入。請重新登入。".into()))?;
        let reader = state
            .research_db
            .clone()
            .ok_or_else(|| AppError::Unavailable("研究資料的唯讀連線目前未啟用。".into()))?;
        Ok(Self {
            actor,
            reader,
            expires_at,
        })
    }
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/session", get(session))
        .route("/overview", get(overview))
        .route("/teachers", get(teachers))
        .route("/teachers/{teacher_id}", get(teacher))
        .route("/teachers/{teacher_id}/worksheets", get(worksheets))
        .route("/teachers/{teacher_id}/core-assists", get(core_assists))
        .route(
            "/teachers/{teacher_id}/core-assists/{event_id}",
            get(core_detail),
        )
        .route(
            "/teachers/{teacher_id}/core-export",
            get(core_export::download),
        )
        .route("/explanations", get(explanations::list))
        .route("/explanations/export", get(explanations::download))
        .route("/explanations/{id}", get(explanations::detail))
        .route("/graph", get(graph))
        .route("/graph/exports", post(graph_export))
        .route("/worksheets/{id}", get(worksheet))
        .route("/worksheets/{id}/timeline", get(timeline))
        .route("/worksheets/{id}/events/{kind}/{event_id}", get(event))
        .route("/worksheets/{id}/export", get(export::download))
        .route("/blind/rounds", get(blind_api::rounds))
        .route("/blind/rounds/{id}", get(blind_api::compare))
        .route(
            "/blind/rounds/{id}/models/{model_id}/comments",
            get(blind_api::comments),
        )
        .route("/blind/rounds/{id}/export", get(blind_api::export))
        .layer(middleware::map_response(private_response))
}

async fn private_response(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(VARY, "Authorization".parse().unwrap());
    headers.insert("x-content-type-options", "nosniff".parse().unwrap());
    headers.insert("referrer-policy", "no-referrer".parse().unwrap());
    response
}

pub(crate) async fn dashboard_shell(html_path: PathBuf) -> Response {
    let Ok(html) = tokio::fs::read(html_path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    private_response(
        (
            [
                (CONTENT_TYPE.as_str(), "text/html; charset=utf-8"),
                (
                    "content-security-policy",
                    concat!(
                        "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; ",
                        "img-src 'self' data:; connect-src 'self'; base-uri 'none'; object-src 'none'; ",
                        "frame-ancestors 'none'; form-action 'self'",
                    ),
                ),
                ("strict-transport-security", "max-age=31536000"),
                ("x-frame-options", "DENY"),
            ],
            html,
        )
            .into_response(),
    )
    .await
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    offset: i32,
    limit: Option<i32>,
}

impl Page {
    fn bounds(&self, default: i32, maximum: i32) -> AppResult<(i32, i32)> {
        let limit = self.limit.unwrap_or(default);
        if !(0..=1_000_000).contains(&self.offset) || !(1..=maximum).contains(&limit) {
            return Err(AppError::bad_request("分頁範圍不正確。"));
        }
        Ok((self.offset, limit))
    }
}

#[derive(Serialize)]
struct Paged<T> {
    items: Vec<T>,
    next_offset: Option<i32>,
}

fn paged<T>(mut items: Vec<T>, offset: i32, limit: i32) -> Json<Paged<T>> {
    let next_offset = (items.len() > limit as usize).then_some(offset + limit);
    items.truncate(limit as usize);
    Json(Paged { items, next_offset })
}

pub(super) async fn log_access(
    db: &PgPool,
    access: &Access,
    action: &str,
    scope: Value,
) -> AppResult<()> {
    sqlx::query("INSERT INTO research_access_logs (actor_id, action, scope) VALUES ($1, $2, $3)")
        .bind(access.actor.id())
        .bind(action)
        .bind(scope)
        .execute(db)
        .await?;
    Ok(())
}

async fn session(access: Access) -> Json<Value> {
    Json(json!({ "research_id": access.actor.0.research_id, "expires_at": access.expires_at }))
}

async fn overview(State(state): State<AppState>, access: Access) -> AppResult<Json<Value>> {
    let value = sqlx::query_scalar("SELECT to_jsonb(o) FROM research.overview o")
        .fetch_one(&access.reader)
        .await?;
    log_access(&state.db, &access, "overview", json!({})).await?;
    Ok(Json(value))
}

async fn teachers(
    State(state): State<AppState>,
    access: Access,
    ApiQuery(page): ApiQuery<Page>,
) -> AppResult<Json<Paged<Value>>> {
    let (offset, limit) = page.bounds(30, MAX_PAGE)?;
    let rows = sqlx::query_scalar(
        "SELECT to_jsonb(t) FROM research.teachers t ORDER BY research_id, id LIMIT $1 OFFSET $2",
    )
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    log_access(
        &state.db,
        &access,
        "teachers",
        json!({ "offset": offset, "limit": limit }),
    )
    .await?;
    Ok(paged(rows, offset, limit))
}

/// One teacher's row, as the list has it: the dashboard opens a teacher from its address.
async fn teacher(
    State(state): State<AppState>,
    access: Access,
    ApiPath(teacher_id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    let value: Option<Value> =
        sqlx::query_scalar("SELECT to_jsonb(t) FROM research.teachers t WHERE id = $1")
            .bind(teacher_id)
            .fetch_optional(&access.reader)
            .await?;
    let value = value.ok_or_else(|| AppError::not_found("找不到這位老師。"))?;
    log_access(
        &state.db,
        &access,
        "teacher",
        json!({ "teacher_id": teacher_id }),
    )
    .await?;
    Ok(Json(value))
}

/// One worksheet's row, as its teacher's list has it, with the teacher's research ID and whether
/// her data may be exported.
async fn worksheet(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    let value: Option<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(w) || jsonb_build_object('teacher_research_id', t.research_id,
                                                  'exportable', COALESCE(t.exportable, FALSE))
           FROM research.worksheets w LEFT JOIN research.teachers t ON t.id = w.teacher_id
          WHERE w.id = $1",
    )
    .bind(id)
    .fetch_optional(&access.reader)
    .await?;
    let value = value.ok_or_else(|| AppError::not_found("找不到這份學習單。"))?;
    log_access(
        &state.db,
        &access,
        "worksheet",
        json!({ "worksheet_id": id }),
    )
    .await?;
    Ok(Json(value))
}

async fn teacher_exists(db: &PgPool, teacher_id: i64) -> AppResult<()> {
    let found: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM research.teachers WHERE id = $1)")
            .bind(teacher_id)
            .fetch_one(db)
            .await?;
    if !found {
        return Err(AppError::not_found("找不到這位老師。"));
    }
    Ok(())
}

/// The decision an export rests on, written into every exported file; both empty until the first
/// 研究說明 is published.
#[derive(Debug, Serialize)]
struct Consent {
    consent_version: Option<i32>,
    consent_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Every export of one teacher's data asks here first: refused unless she agreed to research use.
async fn export_consent(db: &PgPool, teacher_id: i64) -> AppResult<Consent> {
    type Row = (
        bool,
        String,
        Option<i32>,
        Option<chrono::DateTime<chrono::Utc>>,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT exportable, consent, consent_version, consent_at FROM research.teachers WHERE id = $1",
    )
    .bind(teacher_id)
    .fetch_optional(db)
    .await?;
    let (exportable, status, consent_version, consent_at) =
        row.ok_or_else(|| AppError::not_found("找不到這位老師。"))?;
    if !exportable {
        let message = match status.as_str() {
            "declined" => "這位老師沒有同意把資料用於研究，所以不能匯出。",
            _ => "這位老師還沒有回答是否同意研究使用，所以不能匯出。",
        };
        return Err(AppError::Conflict(message.into()));
    }
    Ok(Consent {
        consent_version,
        consent_at,
    })
}

async fn worksheets(
    State(state): State<AppState>,
    access: Access,
    ApiPath(teacher_id): ApiPath<i64>,
    ApiQuery(page): ApiQuery<Page>,
) -> AppResult<Json<Paged<Value>>> {
    teacher_exists(&access.reader, teacher_id).await?;
    let (offset, limit) = page.bounds(30, MAX_PAGE)?;
    let rows = sqlx::query_scalar(
        "SELECT to_jsonb(w) FROM research.worksheets w WHERE teacher_id = $1
          ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3",
    )
    .bind(teacher_id)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    log_access(
        &state.db,
        &access,
        "worksheets",
        json!({ "teacher_id": teacher_id, "offset": offset, "limit": limit }),
    )
    .await?;
    Ok(paged(rows, offset, limit))
}

async fn core_assists(
    State(state): State<AppState>,
    access: Access,
    ApiPath(teacher_id): ApiPath<i64>,
    ApiQuery(page): ApiQuery<Page>,
) -> AppResult<Json<Paged<Value>>> {
    teacher_exists(&access.reader, teacher_id).await?;
    let (offset, limit) = page.bounds(30, MAX_PAGE)?;
    let rows = sqlx::query_scalar(
        "SELECT to_jsonb(c) FROM (
           SELECT id, unit_id, unit_title, core_version_id, question_id, level, continued, created_at, status
             FROM research.core_assists WHERE teacher_id = $1
            ORDER BY created_at, id LIMIT $2 OFFSET $3
         ) c",
    ).bind(teacher_id).bind(limit + 1).bind(offset).fetch_all(&access.reader).await?;
    log_access(
        &state.db,
        &access,
        "core_assists",
        json!({ "teacher_id": teacher_id, "offset": offset, "limit": limit }),
    )
    .await?;
    Ok(paged(rows, offset, limit))
}

async fn core_detail(
    State(state): State<AppState>,
    access: Access,
    ApiPath((teacher_id, event_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Value>> {
    let value = sqlx::query_scalar(
        "SELECT to_jsonb(c) FROM research.core_assists c WHERE teacher_id = $1 AND id = $2",
    )
    .bind(teacher_id)
    .bind(event_id)
    .fetch_optional(&access.reader)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這筆 CoRe 協助紀錄。"))?;
    log_access(
        &state.db,
        &access,
        "core_assist",
        json!({ "teacher_id": teacher_id, "event_id": event_id }),
    )
    .await?;
    Ok(Json(value))
}

/// The teacher a worksheet belongs to.
async fn worksheet_owner(db: &PgPool, id: i64) -> AppResult<i64> {
    sqlx::query_scalar("SELECT teacher_id FROM research.worksheets WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這份學習單。"))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct TimelineEntry {
    kind: String,
    event_id: i64,
    created_at: chrono::DateTime<chrono::Utc>,
    label: String,
    estimated: bool,
}

async fn timeline(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(page): ApiQuery<Page>,
) -> AppResult<Json<Paged<TimelineEntry>>> {
    worksheet_owner(&access.reader, id).await?;
    let (offset, limit) = page.bounds(50, MAX_PAGE)?;
    let rows = sqlx::query_as(
        "SELECT kind, event_id, created_at, label, estimated FROM research.timeline
          WHERE worksheet_id = $1 ORDER BY created_at, kind, event_id LIMIT $2 OFFSET $3",
    )
    .bind(id)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    log_access(
        &state.db,
        &access,
        "timeline",
        json!({ "worksheet_id": id, "offset": offset, "limit": limit }),
    )
    .await?;
    Ok(paged(rows, offset, limit))
}

async fn event(
    State(state): State<AppState>,
    access: Access,
    ApiPath((id, kind, event_id)): ApiPath<(i64, String, i64)>,
) -> AppResult<Json<Value>> {
    let value = sqlx::query_scalar(
        "SELECT to_jsonb(t) FROM research.timeline t
          WHERE worksheet_id = $1 AND kind = $2 AND event_id = $3",
    )
    .bind(id)
    .bind(&kind)
    .bind(event_id)
    .fetch_optional(&access.reader)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這筆製作歷程。"))?;
    log_access(
        &state.db,
        &access,
        "event",
        json!({ "worksheet_id": id, "kind": kind, "event_id": event_id }),
    )
    .await?;
    Ok(Json(value))
}

#[derive(Deserialize)]
struct GraphQuery {
    scope: Option<String>,
    id: Option<i64>,
}

/// Points of `research.graph_nodes` and the edges of `research.graph_edges` between them (#366):
/// everything (`scope=all`), one teacher and the points one edge away (`scope=teacher&id=`), or
/// one worksheet's line of remixes and what it uses and leads to (`scope=worksheet&id=`).
async fn graph(
    State(state): State<AppState>,
    access: Access,
    ApiQuery(query): ApiQuery<GraphQuery>,
) -> AppResult<Json<graph::Graph>> {
    let scope = graph_scope(query.scope.as_deref(), query.id)?;
    let nodes: Vec<graph::Node> = sqlx::query_as(
        "SELECT n.id, n.kind, n.label, n.teacher_id, n.created_at, n.deleted,
                COALESCE(t.exportable, n.teacher_id IS NULL) AS exportable
           FROM research.graph_nodes n LEFT JOIN research.teachers t ON t.id = n.teacher_id",
    )
    .fetch_all(&access.reader)
    .await?;
    let edges: Vec<graph::Edge> =
        sqlx::query_as("SELECT source, target, kind, created_at FROM research.graph_edges")
            .fetch_all(&access.reader)
            .await?;
    let graph = graph::scoped(nodes, edges, scope).ok_or_else(|| match scope {
        graph::Scope::Teacher(_) => AppError::not_found("找不到這位老師。"),
        _ => AppError::not_found("找不到這份學習單。"),
    })?;
    if graph.nodes.len() as i64 > MAX_GRAPH_NODES {
        return Err(AppError::bad_request(
            "圖上的點超過 2,000 個，請先選一位老師或一份學習單再看圖譜。",
        ));
    }
    log_access(&state.db, &access, "graph", scope_json(scope)).await?;
    Ok(Json(graph))
}

fn graph_scope(scope: Option<&str>, id: Option<i64>) -> AppResult<graph::Scope> {
    match (scope.unwrap_or("all"), id) {
        ("all", None) => Ok(graph::Scope::All),
        ("teacher", Some(id)) => Ok(graph::Scope::Teacher(id)),
        ("worksheet", Some(id)) => Ok(graph::Scope::Worksheet(id)),
        ("teacher" | "worksheet", None) => {
            Err(AppError::bad_request("請指定老師或學習單的編號（id）。"))
        }
        ("all", Some(_)) => Err(AppError::bad_request("全覽不需要編號（id）。")),
        _ => Err(AppError::bad_request(
            "圖譜範圍只能是全覽、一位老師或一份學習單（scope=all|teacher|worksheet）。",
        )),
    }
}

/// How the access and export logs name a graph scope.
fn scope_json(scope: graph::Scope) -> Value {
    match scope {
        graph::Scope::All => json!({ "scope": "all" }),
        graph::Scope::Teacher(id) => json!({ "scope": "teacher", "id": id }),
        graph::Scope::Worksheet(id) => json!({ "scope": "worksheet", "id": id }),
    }
}

/// Most bytes of the filters a graph download records.
const MAX_GRAPH_FILTERS: usize = 4_096;

#[derive(Deserialize)]
struct GraphExport {
    scope: Option<String>,
    id: Option<i64>,
    format: String,
    sha256: String,
    nodes: i32,
    edges: i32,
    #[serde(default)]
    filters: Value,
}

/// `POST /api/research/graph/exports`: the graph picture is drawn in the browser, which logs
/// each download here first and saves the file only once the log is written (#366, part 3).
async fn graph_export(
    State(state): State<AppState>,
    access: Access,
    ApiJson(body): ApiJson<GraphExport>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let scope = graph_scope(body.scope.as_deref(), body.id)?;
    if body.format != "svg" && body.format != "png" {
        return Err(AppError::bad_request("圖只能下載成 SVG 或 PNG。"));
    }
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    if body.sha256.len() != 64 || !body.sha256.chars().all(hex) {
        return Err(AppError::bad_request("檔案的 SHA-256 格式不正確。"));
    }
    if !(0..=MAX_GRAPH_NODES).contains(&i64::from(body.nodes)) || body.edges < 0 {
        return Err(AppError::bad_request("點或線的數量不正確。"));
    }
    if !(body.filters.is_object() || body.filters.is_null())
        || body.filters.to_string().len() > MAX_GRAPH_FILTERS
    {
        return Err(AppError::bad_request("篩選條件的格式不正確。"));
    }
    let focus = match scope {
        graph::Scope::All => None,
        graph::Scope::Teacher(id) => Some(format!("teacher:{id}")),
        graph::Scope::Worksheet(id) => Some(format!("worksheet:{id}")),
    };
    if let Some(focus) = focus {
        let owner: Option<i64> =
            sqlx::query_scalar("SELECT teacher_id FROM research.graph_nodes WHERE id = $1")
                .bind(&focus)
                .fetch_optional(&access.reader)
                .await?;
        let owner = owner.ok_or_else(|| match scope {
            graph::Scope::Teacher(_) => AppError::not_found("找不到這位老師。"),
            _ => AppError::not_found("找不到這份學習單。"),
        })?;
        export_consent(&access.reader, owner).await?;
    }
    let mut view = scope_json(scope);
    view["edges"] = json!(body.edges);
    view["filters"] = body.filters;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO research_export_logs
                (actor_id, subject, format, row_count, page_offset, sha256, graph_view)
         VALUES ($1, 'graph', $2, $3, 0, $4, $5) RETURNING id",
    )
    .bind(access.actor.id())
    .bind(&body.format)
    .bind(body.nodes)
    .bind(&body.sha256)
    .bind(view)
    .fetch_one(&state.db)
    .await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}
