#[macro_use]
mod common;

use axum::http::StatusCode;
use chrono::{TimeDelta, Utc};
use serde_json::{json, Value};

const STATS: &str = "/api/home-stats";
const ACTIVITY: &str = "/api/home-stats/worksheet-activity";

async fn teacher_id(app: &common::TestApp, token: &str) -> i64 {
    let (status, person) = app.get("/api/me", Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{person}");
    person["id"].as_i64().unwrap()
}

#[tokio::test]
async fn statistics_use_provider_totals_rank_teacher_actions_and_respect_the_selected_dates() {
    let app = test_app!();
    let token = app.teacher("T-STATS", "general").await;
    let other = app.teacher("T-STATS-OTHER", "general").await;
    let id = teacher_id(&app, &token).await;
    let other_id = teacher_id(&app, &other).await;
    let now = Utc::now();
    let old = now - TimeDelta::days(60);

    for (owner, at, status, usage) in [
        (
            id,
            now,
            "shown",
            json!({ "prompt_tokens": 40, "completion_tokens": 20, "cached_tokens": 10, "reasoning_tokens": 5 }),
        ),
        (
            id,
            now,
            "blocked",
            json!({ "prompt_tokens": 10, "completion_tokens": 3 }),
        ),
        (id, now, "error", Value::Null),
        (
            id,
            now,
            "pending",
            json!({ "prompt_tokens": 1000, "completion_tokens": 1000 }),
        ),
        (
            id,
            old,
            "shown",
            json!({ "prompt_tokens": 100, "completion_tokens": 90 }),
        ),
        (
            other_id,
            now,
            "shown",
            json!({ "prompt_tokens": 9999, "completion_tokens": 9999 }),
        ),
    ] {
        sqlx::query(
            "INSERT INTO ai_interactions (teacher_id,module,input_snapshot,provider,model,status,usage,created_at)
             VALUES ($1,'test','{}','fake','fake',$2,$3,$4)",
        )
        .bind(owner)
        .bind(status)
        .bind(usage)
        .bind(at)
        .execute(&app.db)
        .await
        .unwrap();
    }

    for (owner, at, event, payload) in [
        (
            id,
            now,
            "prep_turn_created",
            json!({ "kind": "worksheet", "template_id": 4 }),
        ),
        (
            id,
            now,
            "prep_turn_created",
            json!({ "kind": "worksheet", "template_id": 4 }),
        ),
        (
            id,
            now,
            "worksheet_created",
            json!({ "output": "worksheet", "prep_session_id": 2 }),
        ),
        (
            id,
            now,
            "worksheet_created",
            json!({ "output": "comprehension" }),
        ),
        (id, now, "worksheet_exported", json!({})),
        (id, now, "worksheet_bundle_exported", json!({})),
        (id, old, "worksheet_bundle_exported", json!({})),
        (other_id, now, "draft_review_check_started", json!({})),
    ] {
        sqlx::query(
            "INSERT INTO usage_logs (teacher_id,event,payload,created_at) VALUES ($1,$2,$3,$4)",
        )
        .bind(owner)
        .bind(event)
        .bind(payload)
        .bind(at)
        .execute(&app.db)
        .await
        .unwrap();
    }

    let (status, sheet) = app.post("/api/worksheets", Some(&token), json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{sheet}");
    let worksheet_id = sheet["id"].as_i64().unwrap();
    sqlx::query("UPDATE worksheets SET generated = true, created_at = $2 WHERE id = $1")
        .bind(worksheet_id)
        .bind(old)
        .execute(&app.db)
        .await
        .unwrap();
    // Created a while ago, generated once this period; another generation does not add to the count.
    sqlx::query(
        "INSERT INTO worksheet_versions (worksheet_id,version_no,content,cause,created_at)
         VALUES ($1,2,'{}','generate',$2), ($1,3,'{}','generate',$2)",
    )
    .bind(worksheet_id)
    .bind(now)
    .execute(&app.db)
    .await
    .unwrap();
    let (_, draft) = app.post("/api/worksheets", Some(&token), json!({})).await;
    assert_eq!(draft["generated"], false);

    assert_eq!(app.get(STATS, None).await.0, StatusCode::UNAUTHORIZED);
    let (status, recent) = app.get(STATS, Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{recent}");
    assert_eq!(recent["prompt_tokens"], 50);
    assert_eq!(recent["completion_tokens"], 23);
    assert_eq!(recent["reported_calls"], 2);
    assert_eq!(recent["total_calls"], 3);
    assert_eq!(recent["worksheet_count"], 1);
    assert_eq!(recent["active_seconds"], 0);
    assert_eq!(
        recent["features"],
        json!([
            { "kind": "export", "count": 2 },
            { "kind": "mimic", "count": 2 },
            { "kind": "worksheet", "count": 2 },
        ])
    );

    let (status, all) = app.get(&format!("{STATS}?period=all"), Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["prompt_tokens"], 150);
    assert_eq!(all["completion_tokens"], 113);
    assert_eq!(all["features"][0], json!({ "kind": "export", "count": 3 }));
    let (_, other_stats) = app.get(STATS, Some(&other)).await;
    assert_eq!(other_stats["worksheet_count"], 0);
    assert_eq!(
        other_stats["features"],
        json!([{ "kind": "draft_review", "count": 1 }])
    );
    assert_eq!(other_stats["reported_calls"], 1);
    assert_eq!(other_stats["prompt_tokens"], 9999);
}

#[tokio::test]
async fn overlapping_activity_and_exact_retries_count_once_per_teacher() {
    let app = test_app!();
    let token = app.teacher("T-STATS-TIME", "general").await;
    let other = app.teacher("T-STATS-TIME-OTHER", "general").await;
    let base = Utc::now() - TimeDelta::seconds(110);
    let interval = |start, end| {
        json!({
            "started_at": base + TimeDelta::seconds(start),
            "ended_at": base + TimeDelta::seconds(end),
        })
    };
    assert_eq!(
        app.post(ACTIVITY, None, interval(0, 20)).await.0,
        StatusCode::UNAUTHORIZED
    );
    for (start, end) in [(0, 20), (10, 30), (0, 20), (60, 65)] {
        let (status, body) = app.post(ACTIVITY, Some(&token), interval(start, end)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    for (start, end) in [(0, 31), (20, 10), (-310, -300), (190, 200)] {
        assert_eq!(
            app.post(ACTIVITY, Some(&token), interval(start, end))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
    let (status, stats) = app.get(STATS, Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["active_seconds"], 35);
    assert_eq!(app.get(STATS, Some(&other)).await.1["active_seconds"], 0);
}
