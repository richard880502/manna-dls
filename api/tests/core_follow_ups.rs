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

/// Saves one focus whose cells are `cells` (question → `{ answer, status }`); `focus` is the id of
/// the focus to edit, or `None` to start a new one. Returns the focus id.
async fn save_draft(
    app: &common::TestApp,
    token: &str,
    unit: i64,
    cells: Value,
    focus: Option<i64>,
) -> i64 {
    let mut saved = json!({ "position": 1, "big_idea": "倒裝句", "responses": cells });
    if let Some(focus) = focus {
        saved["id"] = json!(focus);
    }
    let (s, draft) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(token),
            json!({ "focuses": [saved] }),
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

/// The `core_assist_logs` row of one assist call.
async fn assist_log(db: &sqlx::PgPool, interaction: i64) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT id FROM core_assist_logs WHERE ai_interaction_id = $1")
        .bind(interaction)
        .fetch_one(db)
        .await
        .expect("the assist log")
}

/// The `event_id` of every level-3 `help_layer` row of one cell, oldest first.
async fn level_three_help_layers(db: &sqlx::PgPool, focus: i64) -> Vec<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT event_id::int8 FROM research.core_cell_events
          WHERE core_focus_id = $1 AND event = 'help_layer' AND level = 3
          ORDER BY event_id",
    )
    .bind(focus)
    .fetch_all(db)
    .await
    .expect("the research view")
}

/// A unit whose pre-teaching CoRe has one focus with these answers and is completed.
async fn pre_unit(app: &common::TestApp, t: &str, title: &str, answers: &[(&str, &str)]) -> i64 {
    let unit = app.create_unit(t, title).await;
    let responses: serde_json::Map<String, Value> = answers
        .iter()
        .map(|(q, a)| {
            (
                q.to_string(),
                json!({ "answer": a, "status": "filled", "content_source": "self" }),
            )
        })
        .collect();
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(t),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": responses }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/complete"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    unit
}

/// Starts the post-teaching revision of `unit`; the response names that version and its focuses.
async fn start(app: &common::TestApp, t: &str, unit: i64) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/revision"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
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
        None,
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一題還沒有內容，寫了之後 Manna 才會問你問題。"),
        "{}",
        err_message(&v)
    );

    // Saving again edits the same focus, so every save below stays on this one cell.
    let edited = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "", "status": "no_idea" } }),
        Some(focus),
    )
    .await;
    assert_eq!(edited, focus, "saving again edits the same focus");
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一題還沒有內容，寫了之後 Manna 才會問你問題。"),
        "{}",
        err_message(&v)
    );

    // A written cell gets one question, and offering it again returns the same one.
    let edited = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
        Some(focus),
    )
    .await;
    assert_eq!(edited, focus, "the cell keeps its id");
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

    // A changed answer is a new version of the same cell, so Manna asks again.
    let edited = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": {
            "answer": "學生能用倒裝句描述三個優點，並舉出自己的例子",
            "status": "filled" } }),
        Some(focus),
    )
    .await;
    assert_eq!(edited, focus, "the changed answer is still the same cell");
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
        None,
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

    // A changed answer is a new version of the same cell: Manna asks again, and this one may be
    // ignored.
    let edited = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": {
            "answer": "學生能用倒裝句描述三個優點，並舉出自己的例子",
            "status": "filled" } }),
        Some(focus),
    )
    .await;
    assert_eq!(edited, focus, "the changed answer is still the same cell");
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
        None,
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

    // Nor is another teacher's level-3 question about her own cell.
    let other = app.teacher("T-FU-011", "general").await;
    let other_unit = app.create_unit(&other, "Unit Follow Up").await;
    let other_focus = save_draft(
        &app,
        &other,
        other_unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
        None,
    )
    .await;
    let (interaction, _) = assist(&app, &other, other_unit, other_focus, "Q1", 3).await;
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
        None,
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
        None,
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
        None,
    )
    .await;

    // The first version of the cell, then a help layer asked about it, then a changed answer.
    assist(&app, &t, unit, focus, "Q1", 1).await;
    let edited = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": {
            "answer": "學生能用倒裝句描述三個優點，並舉出自己的例子",
            "status": "filled" } }),
        Some(focus),
    )
    .await;
    assert_eq!(edited, focus, "the changed answer is still the same cell");

    // The question Manna offers for that second version, opened and answered.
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
    let saved: Vec<Option<i64>> = rows
        .iter()
        .filter(|(event, _)| *event == "answer_saved")
        .map(|(_, version)| *version)
        .collect();
    assert_eq!(saved, vec![Some(1), Some(2)], "the two saves: {rows:?}");
    for (event, version) in &rows {
        // The saves are already checked above: version 1 is the first answer, version 2 the
        // changed one, so each names the version that was on screen when it was written.
        if *event == "answer_saved" {
            continue;
        }
        let expected = if *event == "help_layer" {
            Some(1)
        } else {
            Some(2)
        };
        assert_eq!(
            *version, expected,
            "{event} names the answer version that was on screen: {rows:?}"
        );
    }
}

#[tokio::test]
async fn a_layer_three_call_without_a_follow_up_stays_in_research() {
    let app = test_app!();
    let t = app.teacher("T-FU-008", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
        None,
    )
    .await;

    // A level-3 call no follow-up was ever opened with: research still sees it as a help layer of
    // this cell, so the event is not lost.
    let (first, _) = assist(&app, &t, unit, focus, "Q1", 3).await;
    let first_log = assist_log(&app.db, first).await;
    assert_eq!(
        level_three_help_layers(&app.db, focus).await,
        vec![first_log],
        "the call is listed as a help layer of this cell"
    );

    // A follow-up opened with a new level-3 call: that call belongs to the question, not to the
    // help layers, and the first call is still listed.
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");
    let (second, _) = assist(&app, &t, unit, focus, "Q1", 3).await;
    let (s, v) = open(&app, &t, id, Some(second)).await;
    assert_eq!(s, StatusCode::OK, "{v}");

    assert_eq!(
        level_three_help_layers(&app.db, focus).await,
        vec![first_log],
        "only the call no follow-up used is a help layer"
    );
    let opened: Vec<i64> = sqlx::query_scalar::<_, i64>(
        "SELECT follow_up_id::int8 FROM research.core_cell_events
          WHERE core_focus_id = $1 AND event = 'follow_up_opened'",
    )
    .bind(focus)
    .fetch_all(&app.db)
    .await
    .expect("the research view");
    assert_eq!(
        opened,
        vec![id],
        "the new call shows up as the opened question"
    );
}

#[tokio::test]
async fn an_answer_over_2000_characters_is_refused() {
    let app = test_app!();
    let t = app.teacher("T-FU-009", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
        None,
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");
    let (interaction, _) = assist(&app, &t, unit, focus, "Q1", 3).await;
    let (s, v) = open(&app, &t, id, Some(interaction)).await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // One character too many is refused, and nothing is written.
    let (s, v) = answer(&app, &t, id, &"回".repeat(2001)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("回答最多 2000 字。"),
        "{}",
        err_message(&v)
    );

    // Exactly 2000 characters is the longest answer that fits.
    let (s, v) = answer(&app, &t, id, &"回".repeat(2000)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v["answer"].as_str().expect("the answer").chars().count(),
        2000,
        "the whole answer is kept"
    );
}

#[tokio::test]
async fn an_opened_follow_up_without_a_question_cannot_be_answered() {
    let app = test_app!();
    let t = app.teacher("T-FU-010", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({ "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" } }),
        None,
    )
    .await;
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["id"].as_i64().expect("the follow-up id");

    // Opened without an interaction: Manna wrote no question, so there is nothing to answer yet.
    let (s, v) = open(&app, &t, id, None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(!v["opened_at"].is_null(), "opening stamps the time");
    assert!(v["question"].is_null(), "Manna wrote no question: {v}");

    let (s, v) = answer(&app, &t, id, "我會用課文裡的夜市情境讓學生練習。").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("請先打開 Manna 的問題。"),
        "{}",
        err_message(&v)
    );
    assert!(
        !unopened(&app.db, id).await,
        "the question is opened, it just has no question yet"
    );
}

#[tokio::test]
async fn a_dismissed_follow_up_cannot_be_opened_or_answered() {
    let app = test_app!();
    let t = app.teacher("T-FU-012", "general").await;
    let unit = app.create_unit(&t, "Unit Follow Up").await;
    let focus = save_draft(
        &app,
        &t,
        unit,
        json!({
            "Q1": { "answer": "學生能用倒裝句描述兩個優點", "status": "filled" },
            "Q2": { "answer": "學生能說明為什麼要學這個重點", "status": "filled" }
        }),
        None,
    )
    .await;

    // A question the teacher never opened: dismissing it closes it, and opening it again is
    // refused, so the row stays unopened.
    let (s, v) = offer(&app, &t, unit, focus, "Q1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let closed = v["id"].as_i64().expect("the follow-up id");
    let (s, v) = dismiss(&app, &t, closed).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        !v["dismissed_at"].is_null(),
        "the question is dismissed: {v}"
    );

    let (s, v) = open(&app, &t, closed, None).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這個問題已經關掉了。"),
        "{}",
        err_message(&v)
    );
    assert!(
        unopened(&app.db, closed).await,
        "a dismissed question stays closed"
    );

    // A question that was opened with Manna's question and then dismissed takes no answer.
    let (s, v) = offer(&app, &t, unit, focus, "Q2").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let opened = v["id"].as_i64().expect("the follow-up id");
    let (interaction, _) = assist(&app, &t, unit, focus, "Q2", 3).await;
    let (s, v) = open(&app, &t, opened, Some(interaction)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(!v["opened_at"].is_null(), "opening stamps the time");

    let (s, v) = dismiss(&app, &t, opened).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        !v["dismissed_at"].is_null(),
        "an opened question may still be dismissed: {v}"
    );

    let (s, v) = answer(&app, &t, opened, "我會用課文裡的夜市情境讓學生練習。").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這個問題已經關掉了。"),
        "{}",
        err_message(&v)
    );
    let stored: Option<String> =
        sqlx::query_scalar("SELECT answer FROM core_follow_ups WHERE id = $1")
            .bind(opened)
            .fetch_one(&app.db)
            .await
            .expect("the follow-up row");
    assert!(
        stored.is_none(),
        "a dismissed question stores no answer: {stored:?}"
    );
}

#[tokio::test]
async fn a_post_teaching_focus_gets_no_follow_up() {
    let app = test_app!();
    let t = app.teacher("T-FU-013", "general").await;
    let unit = pre_unit(
        &app,
        &t,
        "Unit Follow Up",
        &[("Q1", "學生能用倒裝句描述兩個優點")],
    )
    .await;

    // Manna asks about what the teacher wrote before teaching, so a focus of the post-teaching
    // revision is not one she can offer a question for.
    let r = start(&app, &t, unit).await;
    assert_eq!(r["version"]["phase"], "post", "{r}");
    let post_focus = r["version"]["focuses"][0]["id"]
        .as_i64()
        .expect("the focus of the revision");

    let (s, v) = offer(&app, &t, unit, post_focus, "Q1").await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(
        err_message(&v).contains("找不到這個重要概念。"),
        "{}",
        err_message(&v)
    );
}
