use std::future::Future;
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::Value;

use super::TestApp;

pub async fn usage(app: &TestApp, event: &str) -> Vec<Value> {
    sqlx::query_scalar("SELECT payload FROM usage_logs WHERE event = $1 ORDER BY id")
        .bind(event)
        .fetch_all(&app.db)
        .await
        .unwrap()
}

pub async fn count(app: &TestApp, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&app.db).await.unwrap()
}

pub async fn teacher_id(db: &sqlx::PgPool, research_id: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = $1")
        .bind(research_id)
        .fetch_one(db)
        .await
        .unwrap()
}

#[derive(Debug, sqlx::FromRow)]
pub struct Interaction {
    pub id: i64,
    pub module: String,
    pub attempt: i32,
    pub retry_of: Option<i64>,
    pub status: String,
    pub input_snapshot: Value,
    pub output: Option<Value>,
    pub error_detail: Option<String>,
    pub provider: String,
    pub check_results: Option<Value>,
    pub prompt_key: Option<String>,
    pub scaffold_code: Option<String>,
}

const INTERACTION_FIELDS: &str =
    "SELECT i.id, i.module, i.attempt, i.retry_of, i.status, i.input_snapshot,
            i.output, i.error_detail, i.provider, i.check_results, p.prompt_key, s.scaffold_code
       FROM ai_interactions i
       LEFT JOIN prompt_versions p ON p.id = i.prompt_version_id
       LEFT JOIN scaffolds s ON s.id = i.scaffold_id";

pub async fn interactions(app: &TestApp, module: &str) -> Vec<Interaction> {
    sqlx::query_as(&format!(
        "{INTERACTION_FIELDS} WHERE i.module = $1 ORDER BY i.id"
    ))
    .bind(module)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

pub async fn lesson_interactions(app: &TestApp, lesson: i64) -> Vec<Interaction> {
    sqlx::query_as(&format!(
        "{INTERACTION_FIELDS} WHERE i.lesson_id = $1 ORDER BY i.id"
    ))
    .bind(lesson)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

pub async fn material_ocr_interactions(app: &TestApp, material: i64) -> Vec<Interaction> {
    sqlx::query_as(&format!(
        "{INTERACTION_FIELDS} WHERE i.module = 'material_ocr'
         AND (i.input_snapshot->>'material_id')::bigint = $1 ORDER BY i.id"
    ))
    .bind(material)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

/// Runs `request` while the owner's withdrawal of the shared worksheet `id` is under way: it holds
/// its locks the way `set_share` takes them (the worksheet row, then its post) and commits only
/// once the request waits for them, so the request first read the post as still shared.
pub async fn while_withdrawing<F>(app: &TestApp, id: i64, request: F) -> (StatusCode, Value)
where
    F: Future<Output = (StatusCode, Value)>,
{
    let mut tx = app.db.begin().await.unwrap();
    sqlx::query("SELECT id FROM worksheets WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE community_posts SET shared_at = NULL, share_name = NULL WHERE worksheet_id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .unwrap();
    let commit = async {
        let mut waited = false;
        for _ in 0..250 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pg_stat_activity
                  WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&app.db)
            .await
            .unwrap();
            if waiting > 0 {
                waited = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tx.commit().await.unwrap();
        waited
    };
    let (result, waited) = tokio::join!(request, commit);
    assert!(waited, "the request never waited for the withdrawal");
    result
}
