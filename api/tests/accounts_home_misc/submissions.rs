//! A creating request sent again with the same `Idempotency-Key` gets the first answer instead
//! of making a second copy (docs/api/foundation.md「送出編號」).
use crate::common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;

use common::TestApp;

async fn create(
    app: &TestApp,
    token: &str,
    key: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let bearer = format!("Bearer {token}");
    let res = app
        .send_raw(
            Method::POST,
            path,
            &[
                ("authorization", &bearer),
                ("content-type", "application/json"),
                ("idempotency-key", key),
            ],
            body.to_string().into_bytes(),
        )
        .await;
    let value = serde_json::from_slice(&res.body).unwrap_or(Value::Null);
    (res.status, value)
}

async fn count(app: &TestApp, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(&app.db)
        .await
        .unwrap()
}

fn unit() -> Value {
    json!({ "title": "Morning markets" })
}

#[tokio::test]
async fn the_same_id_twice_makes_one_unit() {
    let app = test_app!();
    let t = app.teacher("T-ONCE", "general").await;

    let first = create(&app, &t, "a1", "/api/units", unit()).await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    let again = create(&app, &t, "a1", "/api/units", unit()).await;
    assert_eq!(again, first);
    assert_eq!(count(&app, "units").await, 1);

    let (s, other) = create(&app, &t, "a2", "/api/units", unit()).await;
    assert_eq!(s, StatusCode::OK, "{other}");
    assert_ne!(other["id"], first.1["id"]);
    assert_eq!(count(&app, "units").await, 2);

    for _ in 0..2 {
        let (s, v) = app.post("/api/units", Some(&t), unit()).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    assert_eq!(count(&app, "units").await, 4);
}

#[tokio::test]
async fn two_requests_at_the_same_moment_make_one_unit() {
    let app = test_app!();
    let t = app.teacher("T-ONCE", "general").await;

    let (one, two) = tokio::join!(
        create(&app, &t, "b1", "/api/units", unit()),
        create(&app, &t, "b1", "/api/units", unit())
    );
    assert_eq!(one.0, StatusCode::OK, "{}", one.1);
    assert_eq!(one, two);
    assert_eq!(count(&app, "units").await, 1);
}

#[tokio::test]
async fn a_refused_submission_is_not_remembered() {
    let app = test_app!();
    let t = app.teacher("T-ONCE", "general").await;

    let (s, v) = create(&app, &t, "c1", "/api/units", json!({ "title": "" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, v) = create(&app, &t, "c1", "/api/units", unit()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(count(&app, "submissions").await, 1);
}

#[tokio::test]
async fn another_teacher_with_the_same_id_gets_her_own_unit() {
    let app = test_app!();
    let one = app.teacher("T-ONCE", "general").await;
    let two = app.teacher("T-TWICE", "general").await;

    let first = create(&app, &one, "d1", "/api/units", unit()).await;
    let second = create(&app, &two, "d1", "/api/units", unit()).await;
    assert_eq!(second.0, StatusCode::OK, "{}", second.1);
    assert_ne!(first.1["id"], second.1["id"]);
    assert_eq!(count(&app, "units").await, 2);
}

/// The connection goes while the unit is being stored: the work is finished all the same, and the
/// retry gets its answer.
#[tokio::test]
async fn a_dropped_connection_still_makes_one_unit() {
    let app = test_app!();
    let t = app.teacher("T-ONCE", "general").await;
    // Storing the unit waits for this lock, so the request is dropped in the middle of its work.
    let mut hold = app.db.begin().await.unwrap();
    sqlx::query("LOCK TABLE units IN EXCLUSIVE MODE")
        .execute(&mut *hold)
        .await
        .unwrap();
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/units")
        .header("authorization", format!("Bearer {t}"))
        .header("content-type", "application/json")
        .header("idempotency-key", "e1")
        .body(Body::from(unit().to_string()))
        .unwrap();
    let sent = tokio::spawn(app.app.clone().oneshot(request));
    while count(&app, "submissions").await == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    sent.abort();
    assert!(sent.await.unwrap_err().is_cancelled());
    assert_eq!(count(&app, "units").await, 0);

    let (_, (s, v)) = tokio::join!(
        async { hold.commit().await.unwrap() },
        create(&app, &t, "e1", "/api/units", unit())
    );
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(count(&app, "units").await, 1);
}

#[tokio::test]
async fn an_unfinished_claim_is_taken_over() {
    let app = test_app!();
    let t = app.teacher("T-ONCE", "general").await;
    sqlx::query(
        "INSERT INTO submissions (teacher_id, path, key, started_at)
         SELECT id, '/units', 'f1', now() - interval '3 minutes'
           FROM teachers WHERE research_id = 'T-ONCE'",
    )
    .execute(&app.db)
    .await
    .unwrap();

    let (s, v) = create(&app, &t, "f1", "/api/units", unit()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(count(&app, "units").await, 1);
}
