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

/// (attempt, status, input_snapshot) of every call of a module, in order.
pub async fn calls(app: &TestApp, module: &str) -> Vec<(i32, String, Value)> {
    interactions(app, module)
        .await
        .into_iter()
        .map(|i| (i.attempt, i.status, i.input_snapshot))
        .collect()
}

/// T9: a generated 差異化學習單 stores its students' codes in a random order. Checks that the order
/// lists the three versions once, then fixes it to 基礎＝A, 一般＝B, 進階＝C so the rest of the test
/// can name the codes.
pub async fn fix_student_order(app: &TestApp, worksheet_id: i64) {
    let order: serde_json::Value = sqlx::query_scalar(
        "SELECT content->'student_order' FROM worksheet_versions
          WHERE worksheet_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let mut got: Vec<String> = order
        .as_array()
        .expect("a 差異化學習單 has a student_order")
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect();
    got.sort();
    assert_eq!(got, ["advanced", "basic", "standard"]);
    app.rewrite_history(
        sqlx::query(
            "UPDATE worksheet_versions
                SET content = jsonb_set(content, '{student_order}', '[\"basic\", \"standard\", \"advanced\"]')
              WHERE worksheet_id = $1",
        )
        .bind(worksheet_id),
    )
    .await;
}

/// Waits until a request of this test's database waits for a lock in a query like `query_like`
/// (`%` for any query).
pub async fn wait_for_lock(app: &TestApp, query_like: &str) {
    for _ in 0..800 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pg_stat_activity
              WHERE datname = current_database() AND wait_event_type = 'Lock' AND query ILIKE $1",
        )
        .bind(query_like)
        .fetch_one(&app.db)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no request waited for a database lock ({query_like})");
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
        wait_for_lock(app, "%").await;
        tx.commit().await.unwrap();
    };
    let (result, ()) = tokio::join!(request, commit);
    result
}
