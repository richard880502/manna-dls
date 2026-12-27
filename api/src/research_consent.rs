//! 研究說明與研究同意 (issue #710, docs/API.md「研究說明與研究同意」): what the PI publishes for
//! teachers to read before they decide, and what each account decided. Versions and decisions are
//! only ever added; an account's newest decision is the one that counts (the view
//! `teacher_research_consent`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::error::{AppError, AppResult};

const BODY_MAX_CHARS: usize = 10_000;

/// The version published now, as teachers read it.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Statement {
    pub version_no: i32,
    pub body: String,
    pub published_at: DateTime<Utc>,
}

/// A version as administrators see it.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AdminItem {
    pub version_no: i32,
    pub body: String,
    pub published_at: DateTime<Utc>,
    /// A research id.
    pub published_by: String,
}

/// How the accounts in use have decided.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Counts {
    pub agreed: i64,
    pub declined: i64,
    pub pending: i64,
}

/// One account's state, with the version there is to read now.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Mine {
    pub status: String,
    pub decided_at: Option<DateTime<Utc>>,
    /// The version she decided on.
    pub version_no: Option<i32>,
    #[sqlx(skip)]
    pub statement: Option<Statement>,
}

/// An answer, and the version she was shown.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub agreed: bool,
    pub version_no: i32,
}

/// Where a signed-in teacher answered.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Prompt,
    Settings,
}

fn clean_body(body: &str) -> AppResult<String> {
    let body = body.replace("\r\n", "\n");
    let body = body.trim();
    match body.chars().count() {
        0 => Err(AppError::bad_request("請填研究說明的內容。")),
        n if n > BODY_MAX_CHARS => Err(AppError::bad_request("研究說明最多 10000 個字。")),
        _ => Ok(body.to_string()),
    }
}

/// The newest version; none until the first one is published.
pub async fn current<'e, E: sqlx::PgExecutor<'e>>(db: E) -> sqlx::Result<Option<Statement>> {
    sqlx::query_as(
        "SELECT version_no, body, published_at FROM research_statements
          ORDER BY version_no DESC LIMIT 1",
    )
    .fetch_optional(db)
    .await
}

/// Every version, newest first.
pub async fn admin_list(db: &PgPool) -> AppResult<Vec<AdminItem>> {
    Ok(sqlx::query_as(
        "SELECT s.version_no, s.body, s.published_at, t.research_id AS published_by
           FROM research_statements s JOIN teachers t ON t.id = s.published_by
          ORDER BY s.version_no DESC",
    )
    .fetch_all(db)
    .await?)
}

/// Every account that is neither deleted nor disabled.
pub async fn counts(db: &PgPool) -> AppResult<Counts> {
    Ok(sqlx::query_as(
        "SELECT count(*) FILTER (WHERE c.status = 'agreed') AS agreed,
                count(*) FILTER (WHERE c.status = 'declined') AS declined,
                count(*) FILTER (WHERE c.status = 'pending') AS pending
           FROM teacher_research_consent c JOIN teachers t ON t.id = c.teacher_id
          WHERE t.deleted_at IS NULL AND t.disabled_at IS NULL",
    )
    .fetch_one(db)
    .await?)
}

/// Publishes `body` as the next version.
pub async fn publish(db: &PgPool, admin_id: i64, body: &str) -> AppResult<AdminItem> {
    let body = clean_body(body)?;
    let mut tx = db.begin().await?;
    // One publication at a time: the next one sees this version and takes the number after it.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('research_statements'))")
        .execute(&mut *tx)
        .await?;
    let last = current(&mut *tx).await?;
    if last.as_ref().is_some_and(|s| s.body == body) {
        return Err(AppError::Conflict(
            "內容和目前這一版相同，不用再發布。".to_string(),
        ));
    }
    let item = sqlx::query_as(
        "WITH s AS (
           INSERT INTO research_statements (version_no, body, published_by)
           VALUES ($1, $2, $3) RETURNING version_no, body, published_at, published_by)
         SELECT s.version_no, s.body, s.published_at, t.research_id AS published_by
           FROM s JOIN teachers t ON t.id = s.published_by",
    )
    .bind(last.map_or(1, |s| s.version_no + 1))
    .bind(body)
    .bind(admin_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(item)
}

async fn state(conn: &mut PgConnection, teacher_id: i64) -> AppResult<Mine> {
    let mut mine: Mine = sqlx::query_as(
        "SELECT status, decided_at, version_no FROM teacher_research_consent WHERE teacher_id = $1",
    )
    .bind(teacher_id)
    .fetch_one(&mut *conn)
    .await?;
    mine.statement = current(conn).await?;
    Ok(mine)
}

pub async fn mine(db: &PgPool, teacher_id: i64) -> AppResult<Mine> {
    let mut conn = db.acquire().await?;
    state(&mut conn, teacher_id).await
}

pub async fn decide(
    db: &PgPool,
    teacher_id: i64,
    decision: Decision,
    source: Source,
) -> AppResult<Mine> {
    let source = match source {
        Source::Prompt => "prompt",
        Source::Settings => "settings",
    };
    let mut tx = db.begin().await?;
    record(&mut tx, teacher_id, decision, source).await?;
    let mine = state(&mut tx, teacher_id).await?;
    tx.commit().await?;
    Ok(mine)
}

/// The answer given while registering, in the transaction that makes the account: an unknown
/// version leaves neither the account nor a used ticket.
pub async fn decide_at_registration(
    tx: &mut PgConnection,
    teacher_id: i64,
    decision: Decision,
) -> AppResult<()> {
    record(tx, teacher_id, decision, "register").await
}

/// Adds a decision, unless her newest one is the same answer on the same version.
async fn record(
    tx: &mut PgConnection,
    teacher_id: i64,
    decision: Decision,
    source: &str,
) -> AppResult<()> {
    let statement: Option<i64> =
        sqlx::query_scalar("SELECT id FROM research_statements WHERE version_no = $1")
            .bind(decision.version_no)
            .fetch_optional(&mut *tx)
            .await?;
    let statement = statement
        .ok_or_else(|| AppError::bad_request("找不到這一版研究說明，請重新整理頁面再選一次。"))?;
    // One answer of hers at a time, so a double click adds one row.
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR NO KEY UPDATE")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO research_consents (teacher_id, statement_id, agreed, source)
         SELECT $1, $2, $3, $4
          WHERE NOT EXISTS (
                SELECT 1 FROM (SELECT statement_id, agreed FROM research_consents
                                WHERE teacher_id = $1 ORDER BY id DESC LIMIT 1) last
                 WHERE last.statement_id = $2 AND last.agreed = $3)",
    )
    .bind(teacher_id)
    .bind(statement)
    .bind(decision.agreed)
    .bind(source)
    .execute(&mut *tx)
    .await?;
    Ok(())
}
