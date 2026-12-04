#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::Value;
use sqlx::PgPool;

async fn worksheet(db: &PgPool, teacher: i64, title: &str, deleted: bool) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, title, material, settings, suggested, brief, deleted_at)
         VALUES ($1, $2, '{}', '{}', '{}', '{}', CASE WHEN $3 THEN now() END) RETURNING id",
    )
    .bind(teacher)
    .bind(title)
    .bind(deleted)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn session(
    db: &PgPool,
    teacher: i64,
    title: &str,
    topic: Option<&str>,
    deleted: bool,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title, topic, deleted_at)
         VALUES ($1, $2, $3, CASE WHEN $4 THEN now() END) RETURNING id",
    )
    .bind(teacher)
    .bind(title)
    .bind(topic)
    .bind(deleted)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn material(db: &PgPool, teacher: i64, title: &str, text: &str, scope: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO materials (teacher_id, kind, origin, title, text_status, text, scope)
         VALUES ($1, 'text', 'paste', $2, 'ready', $3, $4) RETURNING id",
    )
    .bind(teacher)
    .bind(title)
    .bind(text)
    .bind(scope)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn template(db: &PgPool, teacher: i64, title: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO worksheet_templates (teacher_id, title, status) VALUES ($1, $2, 'ready') RETURNING id",
    )
    .bind(teacher)
    .bind(title)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn find(app: &common::TestApp, token: &str, q: &str) -> Vec<Value> {
    let (status, body) = app
        .get(&format!("/api/search?q={}", urlencode(q)), Some(token))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| format!("%{b:02X}")).collect()
}

fn kinds_and_ids(items: &[Value]) -> Vec<(String, i64)> {
    items
        .iter()
        .map(|i| {
            (
                i["kind"].as_str().unwrap().to_string(),
                i["id"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn finds_each_kind_of_own_item_with_its_page() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-SEARCH-KINDS", "general").await;
    let unit = app.create_unit(&token, "因果句寫作單元").await;
    let ws = worksheet(&app.db, id, "因果句練習單", false).await;
    let ps = session(&app.db, id, "備課對話", Some("因果句"), false).await;
    let mat = material(
        &app.db,
        id,
        "報紙短文",
        "這篇文章談因果關係與句型。",
        "personal",
    )
    .await;
    let tpl = template(&app.db, id, "因果句版型").await;

    let items = find(&app, &token, "因果句").await;
    let got = kinds_and_ids(&items);
    for want in [
        ("unit", unit),
        ("worksheet", ws),
        ("prep_session", ps),
        ("template", tpl),
    ] {
        assert!(
            got.contains(&(want.0.to_string(), want.1)),
            "{want:?} in {got:?}"
        );
    }
    // 「因果關係」 does not contain 「因果句」 as a whole, so the material is found by its own word.
    let items = find(&app, &token, "因果關係").await;
    assert_eq!(kinds_and_ids(&items), vec![("material".to_string(), mat)]);
    assert!(items[0]["snippet"].as_str().unwrap().contains("因果關係"));
    assert_eq!(items[0]["url"], format!("/materials?open={mat}"));

    let items = find(&app, &token, "因果句").await;
    let by_kind = |k: &str| items.iter().find(|i| i["kind"] == k).unwrap().clone();
    assert_eq!(by_kind("unit")["url"], format!("/units/{unit}"));
    assert_eq!(by_kind("worksheet")["url"], format!("/worksheets/{ws}"));
    assert_eq!(by_kind("prep_session")["url"], format!("/prep/{ps}"));
    assert_eq!(by_kind("template")["url"], format!("/templates/{tpl}"));
    assert!(by_kind("unit")["updated_at"].is_string());
}

#[tokio::test]
async fn only_own_and_not_deleted_items() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-SEARCH-OWN", "general").await;
    let (other, other_id) = app.teacher_with_id("T-SEARCH-OTHER", "general").await;
    worksheet(&app.db, other_id, "鸚鵡 別人的學習單", false).await;
    session(&app.db, other_id, "鸚鵡 別人的備課", None, false).await;
    app.create_unit(&other, "鸚鵡 別人的單元").await;
    material(&app.db, other_id, "鸚鵡", "鸚鵡", "personal").await;
    // A platform material of an admin is not "mine" even when the owner column is the teacher.
    material(&app.db, id, "鸚鵡 平台", "鸚鵡", "platform").await;
    worksheet(&app.db, id, "鸚鵡 已刪除", true).await;
    session(&app.db, id, "鸚鵡 已刪除對話", None, true).await;
    let unit = app.create_unit(&token, "鸚鵡 已刪除單元").await;
    let (status, _) = app
        .delete(&format!("/api/units/{unit}"), Some(&token))
        .await;
    assert!(status.is_success());
    let kept = worksheet(&app.db, id, "鸚鵡 留著", false).await;

    let items = find(&app, &token, "鸚鵡").await;
    assert_eq!(kinds_and_ids(&items), vec![("worksheet".to_string(), kept)]);
    assert!(find(&app, &other, "鸚鵡").await.len() >= 4);
}

#[tokio::test]
async fn ranks_by_score_then_newest_and_follows_the_shared_rules() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-SEARCH-RANK", "general").await;
    // Title (5) outranks the full text (1).
    let in_text = material(&app.db, id, "別的標題", "內容談到氣候變遷。", "personal").await;
    let in_title = worksheet(&app.db, id, "氣候變遷學習單", false).await;
    let items = find(&app, &token, "氣候變遷").await;
    assert_eq!(
        kinds_and_ids(&items),
        vec![
            ("worksheet".to_string(), in_title),
            ("material".to_string(), in_text)
        ]
    );

    // Every term must occur; an English word stands whole (「ai」 is not in 「daily」).
    worksheet(&app.db, id, "daily English", false).await;
    let ai = worksheet(&app.db, id, "AI 工具", false).await;
    assert_eq!(
        kinds_and_ids(&find(&app, &token, "ai").await),
        vec![("worksheet".to_string(), ai)]
    );
    assert!(find(&app, &token, "ai 氣候").await.is_empty());

    // Same score: the newer one first.
    let older = worksheet(&app.db, id, "同分 一", false).await;
    let newer = worksheet(&app.db, id, "同分 二", false).await;
    sqlx::query("UPDATE worksheets SET updated_at = now() - interval '1 day' WHERE id = $1")
        .bind(older)
        .execute(&app.db)
        .await
        .unwrap();
    let items = find(&app, &token, "同分").await;
    assert_eq!(
        kinds_and_ids(&items),
        vec![
            ("worksheet".to_string(), newer),
            ("worksheet".to_string(), older)
        ]
    );
}

#[tokio::test]
async fn empty_search_and_limit() {
    let app = test_app!();
    let (token, id) = app.teacher_with_id("T-SEARCH-LIMIT", "general").await;
    for i in 0..5 {
        worksheet(&app.db, id, &format!("字彙 {i}"), false).await;
    }
    assert!(find(&app, &token, "").await.is_empty());
    assert!(find(&app, &token, "   ").await.is_empty());
    let (_, body) = app
        .get("/api/search?q=%E5%AD%97%E5%BD%99&limit=3", Some(&token))
        .await;
    assert_eq!(body["items"].as_array().unwrap().len(), 3);
    let (status, _) = app.get("/api/search?q=x", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
