//! CoRe follow-ups (#286, items 5 and 6): 「Manna 有個問題想問你」 under a cell the teacher has
//! written, and the research view that lists everything that happened in one cell.
//!
//! The question itself comes from the unchanged `POST /api/core/assist` at level 3; the
//! `core_follow_ups` rows only record that it was offered, opened, answered or dismissed.

#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::err_message;

/// Saves one focus whose cells are `cells` (question → `{ answer, status }`); returns the focus id.
async fn save_draft(app: &common::TestApp, token: &str, unit: i64, cells: Value) -> i64 {
    let (s, draft) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(token),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": cells }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{draft}");
    draft["focuses"][0]["id"].as_i64().expect("the focus id")
}

/// Offers Manna's question for one written cell.
async fn offer(
    app: &common::TestApp,
    token: &str,
    unit: i64,
    focus: i64,
    question: &str,
) -> (StatusCode, Value) {
    app.post(
        &format!("/api/units/{unit}/core/follow-ups"),
        Some(token),
        json!({ "focus_id": focus, "question_id": question }),
    )
    .await
}

/// Opens an offered question, tying it to the assist call that wrote it (when there is one).
async fn open(
    app: &common::TestApp,
    token: &str,
    id: i64,
    interaction: Option<i64>,
) -> (StatusCode, Value) {
    app.post(
        &format!("/api/core/follow-ups/{id}/open"),
        Some(token),
        json!({ "ai_interaction_id": interaction }),
    )
    .await
}

/// Answers an opened question.
async fn answer(app: &common::TestApp, token: &str, id: i64, text: &str) -> (StatusCode, Value) {
    app.put(
        &format!("/api/core/follow-ups/{id}"),
        Some(token),
        json!({ "answer": text }),
    )
    .await
}

/// Ignores a question.
async fn dismiss(app: &common::TestApp, token: &str, id: i64) -> (StatusCode, Value) {
    app.post(
        &format!("/api/core/follow-ups/{id}/dismiss"),
        Some(token),
        json!({}),
    )
    .await
}

/// Asks Manna for help on one cell; returns the interaction id and the text she wrote.
async fn assist(
    app: &common::TestApp,
    token: &str,
    unit: i64,
    focus: i64,
    question: &str,
    level: u8,
) -> (i64, String) {
    let (s, v) = app
        .post(
            "/api/core/assist",
            Some(token),
            json!({ "unit_id": unit, "focus_id": focus, "question_id": question, "level": level }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "shown", "{v}");
    let interaction = v["interaction_id"].as_i64().expect("the interaction id");
    // The question the teacher sees is what the call stored, so read it back from there.
    let text = sqlx::query_scalar::<_, String>(
        "SELECT output->>'text' FROM ai_interactions WHERE id = $1",
    )
    .bind(interaction)
    .fetch_one(&app.db)
    .await
    .expect("the stored output");
    (interaction, text)
}

/// Whether `id` is still unopened.
async fn unopened(db: &sqlx::PgPool, id: i64) -> bool {
    sqlx::query_scalar::<_, bool>("SELECT opened_at IS NULL FROM core_follow_ups WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
        .expect("the follow-up row")
}

#[tokio::test]
async fn a_written_cell_is_offered_once_per_answer() {
    let app = test_app!();
    let t = app.teacher("T-FU-001", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;

    // A cell nobody has written in, and one that says 「目前沒有想法」: nothing to ask about yet.
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "", "status": "blank" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一題還沒有內容，寫了之後 Manna 才會問你問題。"),
        "{}",
        err_message(&v)
    );

    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "", "status": "no_idea" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一題還沒有內容，寫了之後 Manna 才會問你問題。"),
        "{}",
        err_message(&v)
    );

    // A written cell gets one question, and offering it again returns the same one.
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["focus_id"], focus);
    assert_eq!(v["question_id"], "Q1");
    assert!(v["opened_at"].is_null(), "the hint is only offered");
    assert!(v["question"].is_null());
    let first = v["id"].as_i64().expect("the follow-up id");

    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v["id"].as_i64().expect("the follow-up id"),
        first,
        "the same answer is asked about once"
    );

    // A changed answer is a new version of the cell, so Manna asks again.
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": {
            "answer": "學生能用倒裝句描述三個優點，並舉出自己的例子",
            "status": "filled" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_ne!(
        v["id"].as_i64().expect("the follow-up id"),
        first,
        "a changed answer is asked about again"
    );
}

#[tokio::test]
async fn opening_answering_and_dismissing() {
    let app = test_app!();
    let t = app.teacher("T-FU-002", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
    )
    .await;

    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");

    // Manna's one question, asked through the unchanged assist endpoint.
    let (interaction, text) = assist(&app, &t, unit, focus, "Q1", 3).await;
    assert!(!text.is_empty(), "the fake provider asks one question");

    let (s, v) = open(&app, &t, id, Some(interaction)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v["question"],
        text.as_str(),
        "the question is what Manna wrote"
    );
    assert!(!v["opened_at"].is_null(), "opening stamps the time");

    // An empty answer is refused, and the answer is kept once.
    let (s, v) = answer(&app, &t, id, "  ").await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("回答是空的。"),
        "{}",
        err_message(&v)
    );

    let (s, v) = answer(&app, &t, id, "我會用課文裡的夜市情境讓學生練習。").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["answer"], "我會用課文裡的夜市情境讓學生練習。");
    assert!(!v["answered_at"].is_null(), "answering stamps the time");

    let (s, v) = answer(&app, &t, id, "再回答一次").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這個問題已經回答過了。"),
        "{}",
        err_message(&v)
    );

    // An answered question is not dismissed: the teacher answered it.
    let (s, v) = dismiss(&app, &t, id).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        v["dismissed_at"].is_null(),
        "an answered question stays answered: {v}"
    );

    // A changed answer is a new version: Manna asks again, and this one may be ignored.
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": {
            "answer": "學生能用倒裝句描述三個優點，並舉出自己的例子",
            "status": "filled" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let second = v["id"].as_i64().expect("the follow-up id");
    assert_ne!(second, id, "a changed answer is asked about again");

    let (s, v) = answer(&app, &t, second, "還沒打開就回答").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("請先打開 Manna 的問題。"),
        "{}",
        err_message(&v)
    );

    let (s, v) = dismiss(&app, &t, second).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        !v["dismissed_at"].is_null(),
        "a question the teacher ignores is dismissed: {v}"
    );
}

#[tokio::test]
async fn an_interaction_of_another_cell_is_refused() {
    let app = test_app!();
    let t = app.teacher("T-FU-003", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({
            "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" },
            "Q2": { "answer": "學生能說明為什麼要學這個重點", "status": "filled" }
        }),
    )
    .await;

    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");

    // A level-1 call is the 「需要協助」 panel, not Manna's question.
    let (interaction, _) = assist(&app, &t, unit, focus, "Q1", 1).await;
    let (s, v) = open(&app, &t, id, Some(interaction)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("這個問題對不上這一格。"),
        "{}",
        err_message(&v)
    );

    // Neither is a level-3 question about another cell.
    let (interaction, _) = assist(&app, &t, unit, focus, "Q2", 3).await;
    let (s, v) = open(&app, &t, id, Some(interaction)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("這個問題對不上這一格。"),
        "{}",
        err_message(&v)
    );

    assert!(unopened(&app.db, id).await, "a refused open writes nothing");
}

#[tokio::test]
async fn follow_ups_are_private() {
    let app = test_app!();
    let t = app.teacher("T-FU-004", "general").await;
    let other = app.teacher("T-FU-005", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");

    // Another teacher's unit is not hers, so the offer is not found.
    let (s, v) = offer(&app, &other, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    let (s, v) = open(&app, &other, id, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    let (s, v) = answer(&app, &other, id, "別人的回答").await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    let (s, v) = dismiss(&app, &other, id).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    assert!(
        unopened(&app.db, id).await,
        "another teacher changes nothing"
    );
}

#[tokio::test]
async fn layer_three_does_not_continue_layer_two() {
    let app = test_app!();
    let t = app.teacher("T-FU-006", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
    )
    .await;

    for level in [1u8, 2, 3] {
        assist(&app, &t, unit, focus, "Q1", level).await;
    }

    let rows: Vec<(i32, Option<bool>)> = sqlx::query_as(
        "SELECT level::int4, continued FROM core_assist_logs
          WHERE core_focus_id = $1 AND question_id = 'Q1' ORDER BY level",
    )
    .bind(focus)
    .fetch_all(&app.db)
    .await
    .expect("the assist logs");
    assert_eq!(rows.len(), 3, "one log row per layer: {rows:?}");
    assert_eq!(rows[0], (1, Some(true)), "level 1 continues into level 2");
    assert_eq!(
        rows[1],
        (2, None),
        "only level 2 continues level 1, so level 3 leaves continued NULL"
    );
}

#[tokio::test]
async fn the_research_view_lists_a_cells_events() {
    let app = test_app!();
    let t = app.teacher("T-FU-007", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
    )
    .await;

    // A help layer, then the question Manna offers, opened and answered.
    assist(&app, &t, unit, focus, "Q1", 1).await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");
    let (interaction, _) = assist(&app, &t, unit, focus, "Q1", 3).await;
    let (s, v) = open(&app, &t, id, Some(interaction)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = answer(&app, &t, id, "我會用課文裡的夜市情境讓學生練習。").await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let rows: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT event, answer_version::int8 FROM research.core_cell_events
          WHERE core_focus_id = $1 ORDER BY at, event",
    )
    .bind(focus)
    .fetch_all(&app.db)
    .await
    .expect("the research view");
    let events: Vec<&str> = rows.iter().map(|(event, _)| event.as_str()).collect();
    for event in [
        "answer_saved",
        "help_layer",
        "follow_up_offered",
        "follow_up_opened",
        "follow_up_answered",
    ] {
        assert!(events.contains(&event), "{event} is missing: {events:?}");
    }
    for (_, version) in &rows {
        assert_eq!(
            *version,
            Some(1),
            "every event names the answer version: {rows:?}"
        );
    }
}
