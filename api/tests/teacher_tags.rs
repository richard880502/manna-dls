#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

const TAGS: &str = "/api/me/tags";

fn labels(body: &Value) -> Vec<&str> {
    body["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["label"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn tags_start_empty_and_need_a_login() {
    let app = test_app!();
    let token = app.teacher("T-TAG-EMPTY", "general").await;
    let (status, body) = app.get(TAGS, Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "tags": [] }));
    let (status, _) = app.get(TAGS, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn put_trims_drops_empties_and_duplicates_and_keeps_order() {
    let app = test_app!();
    let token = app.teacher("T-TAG-CLEAN", "general").await;
    let (status, body) = app
        .put(
            TAGS,
            Some(&token),
            json!({ "tags": ["  高二英文 ", "", "   ", "高二英文", "學測作文"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(labels(&body), ["高二英文", "學測作文"]);
    let (_, again) = app.get(TAGS, Some(&token)).await;
    assert_eq!(labels(&again), ["高二英文", "學測作文"]);
}

#[tokio::test]
async fn at_most_four_tags_of_twelve_characters() {
    let app = test_app!();
    let token = app.teacher("T-TAG-LIMIT", "general").await;
    let (status, body) = app
        .put(
            TAGS,
            Some(&token),
            json!({ "tags": ["a", "b", "c", "d", "e"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(common::err_message(&body).contains("最多 4"), "{body}");

    let (status, body) = app
        .put(
            TAGS,
            Some(&token),
            json!({ "tags": ["一二三四五六七八九十一二三"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(common::err_message(&body).contains("12"), "{body}");

    // Nothing was saved by the refused requests; the exact limits are fine.
    let (status, body) = app
        .put(
            TAGS,
            Some(&token),
            json!({ "tags": ["一二三四五六七八九十一二", "b", "c", "d"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(labels(&body).len(), 4);
}

#[tokio::test]
async fn a_long_list_or_an_invisible_character_is_refused() {
    let app = test_app!();
    let token = app.teacher("T-TAG-REJECT", "general").await;

    // Far more labels than anyone could mean: refused before any of them is looked at.
    let many: Vec<String> = (0..41).map(|i| format!("t{i}")).collect();
    let (status, body) = app.put(TAGS, Some(&token), json!({ "tags": many })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // A zero-width space is refused with a clear message.
    let (status, body) = app
        .put(TAGS, Some(&token), json!({ "tags": ["高\u{200b}二"] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(common::err_message(&body).contains("控制字元"), "{body}");

    let (_, body) = app.get(TAGS, Some(&token)).await;
    assert_eq!(body, json!({ "tags": [] }));

    // A NUL never reaches Postgres: the JSON body loses it before the request is read.
    let (status, body) = app
        .put(TAGS, Some(&token), json!({ "tags": ["高\u{0}二"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["tags"][0]["label"], "高二", "{body}");
}

#[tokio::test]
async fn removing_is_soft_and_changes_are_logged_without_the_text() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-TAG-HISTORY", "general").await;
    app.put(TAGS, Some(&token), json!({ "tags": ["甲", "乙", "丙"] }))
        .await;
    let (_, body) = app
        .put(TAGS, Some(&token), json!({ "tags": ["丙", "甲", "丁"] }))
        .await;
    assert_eq!(labels(&body), ["丙", "甲", "丁"]);

    let rows: Vec<(String, bool)> = sqlx::query_as(
        "SELECT label, removed_at IS NOT NULL FROM teacher_tags WHERE teacher_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            ("甲".to_string(), false),
            ("乙".to_string(), true),
            ("丙".to_string(), false),
            ("丁".to_string(), false)
        ]
    );

    // Putting the same set again changes nothing and logs nothing.
    app.put(TAGS, Some(&token), json!({ "tags": ["丙", "甲", "丁"] }))
        .await;
    let events: Vec<(Value,)> = sqlx::query_as(
        "SELECT payload FROM usage_logs WHERE teacher_id = $1 AND event = 'teacher_tags_changed' ORDER BY id",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].0, json!({ "count": 3, "added": 3, "removed": 0 }));
    assert_eq!(events[1].0, json!({ "count": 3, "added": 1, "removed": 1 }));
    assert!(!events[1].0.to_string().contains('丁'));

    // A removed label can be added again as a new row.
    let (_, body) = app.put(TAGS, Some(&token), json!({ "tags": ["乙"] })).await;
    assert_eq!(labels(&body), ["乙"]);
}

#[tokio::test]
async fn tags_belong_to_their_teacher() {
    let app = test_app!();
    let a = app.teacher("T-TAG-A", "general").await;
    let b = app.teacher("T-TAG-B", "general").await;
    app.put(TAGS, Some(&a), json!({ "tags": ["同名", "只有A"] }))
        .await;
    let (_, body) = app.put(TAGS, Some(&b), json!({ "tags": ["同名"] })).await;
    assert_eq!(labels(&body), ["同名"]);
    let (_, mine) = app.get(TAGS, Some(&a)).await;
    assert_eq!(labels(&mine), ["同名", "只有A"]);
    let (_, theirs) = app.get(TAGS, Some(&b)).await;
    assert_eq!(labels(&theirs), ["同名"]);
}

#[tokio::test]
async fn concurrent_puts_never_leave_more_than_four_active() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-TAG-RACE", "general").await;
    let sets = [
        ["a", "b", "c", "d"],
        ["e", "f", "g", "h"],
        ["a", "e", "b", "f"],
    ];
    let calls = sets
        .iter()
        .map(|set| app.put(TAGS, Some(&token), json!({ "tags": set })));
    futures_util::future::join_all(calls).await;
    let (count,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM teacher_tags WHERE teacher_id = $1 AND removed_at IS NULL",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(count, 4);
}
