use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

#[tokio::test]
async fn a_teacher_or_worksheet_opens_on_its_own_and_each_read_is_logged() {
    let mut app = test_app!();
    let (token, teacher) = app.teacher_with_id("T-RECORD", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    app.with_research_reader().await;
    let sheet: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, title)
         VALUES ($1, '{}', '{}', '{}', '{}', 'Water cycle') RETURNING id",
    )
    .bind(teacher)
    .fetch_one(&app.db)
    .await
    .unwrap();

    let (status, body) = app
        .get(&format!("/api/research/teachers/{teacher}"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], json!(teacher));
    assert_eq!(body["research_id"], json!("T-RECORD"));
    assert_eq!(body["worksheet_count"], json!(1));

    let (status, body) = app
        .get(&format!("/api/research/worksheets/{sheet}"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], json!(sheet));
    assert_eq!(body["title"], json!("Water cycle"));
    assert_eq!(body["teacher_id"], json!(teacher));
    assert_eq!(body["teacher_research_id"], json!("T-RECORD"));
    assert_eq!(body["exportable"], json!(true));
    assert_eq!(body["version_count"], json!(0));

    // Missing records are 404 and leave no log row.
    for path in [
        "/api/research/teachers/999999".to_string(),
        "/api/research/worksheets/999999".to_string(),
    ] {
        let (status, body) = app.get(&path, Some(&pi)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
    // A teacher cannot read the research records, not even their own.
    let (status, _) = app
        .get(&format!("/api/research/teachers/{teacher}"), Some(&token))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = app
        .get(&format!("/api/research/worksheets/{sheet}"), Some(&token))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let logged: Vec<(String, Value)> = sqlx::query_as(
        "SELECT action, scope FROM research_access_logs
          WHERE actor_id = $1 AND action IN ('teacher', 'worksheet') ORDER BY id",
    )
    .bind(pi_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        logged,
        vec![
            ("teacher".to_string(), json!({ "teacher_id": teacher })),
            ("worksheet".to_string(), json!({ "worksheet_id": sheet })),
        ]
    );
}
