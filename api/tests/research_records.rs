#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::ConnectOptions;

/// Points the app at a read-only login on this test's database, as the dashboard has in production.
async fn with_reader(app: &mut common::TestApp) {
    let db_name: String = sqlx::query_scalar("SELECT current_database()::text")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let role = format!("reader_{db_name}");
    for statement in [
        format!("CREATE ROLE {role} LOGIN PASSWORD 'test-only-dashboard'"),
        format!("GRANT USAGE ON SCHEMA research TO {role}"),
        format!("GRANT SELECT ON ALL TABLES IN SCHEMA research TO {role}"),
    ] {
        sqlx::query(&statement).execute(&app.db).await.unwrap();
    }
    let reader_url = app
        .db
        .connect_options()
        .as_ref()
        .clone()
        .username(&role)
        .password("test-only-dashboard")
        .to_url_lossy();
    let reader = manna_api::research::connect_reader(reader_url.as_str(), &app.db)
        .await
        .unwrap();
    let mut state = app.state.clone();
    state.research_db = Some(reader);
    app.app = manna_api::build_app(state);
}

#[tokio::test]
async fn a_teacher_or_worksheet_opens_on_its_own_and_each_read_is_logged() {
    let mut app = test_app!();
    let (token, teacher) = app.teacher_with_id("T-RECORD", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    with_reader(&mut app).await;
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
