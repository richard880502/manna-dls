//! 請 Manna 配合新課文調整 (docs/COMMUNITY.md): a composed worksheet whose blocks are `pending`
//! is revised one block at a time through the 「改這一區」 proposals and each result is applied by
//! the server. Part C (compose) is not needed here: the `pending` rows are written by hand and
//! `begin` is called as compose does; the page's poll (GET) starts the work.
#[macro_use]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use manna_api::config::Config;
use manna_api::queue;
use manna_api::worksheet::ai::adapt;
use serde_json::{json, Value};

use common::db::usage;
use common::fixtures::passage;

fn queued(c: &mut Config) {
    c.ai_queue_enabled = true;
}

/// Steps the queue (when it is on) until nothing is queued or running any more.
async fn drain_queue(app: &common::TestApp) {
    for _ in 0..1500 {
        queue::dispatcher::dispatch_ready(&app.state).await;
        let open: i64 =
            sqlx::query_scalar("SELECT count(*) FROM ai_jobs WHERE status IN ('queued','running')")
                .fetch_one(&app.db)
                .await
                .unwrap();
        if open == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the queue did not drain");
}

/// A generated worksheet and the ids of its first `n` blocks that have questions.
async fn generated(app: &common::TestApp, t: &str, n: usize) -> (i64, Vec<String>) {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({"material": {"title": "The Umbrella Stand", "text": passage("")}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    if app.state.config.ai_queue_enabled {
        drain_queue(app).await;
    }
    let st = app.wait_worksheet(t, id).await;
    let ids: Vec<String> = st["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| !b["items"].as_array().unwrap().is_empty())
        .map(|b| b["id"].as_str().unwrap().to_string())
        .take(n)
        .collect();
    assert_eq!(ids.len(), n, "blocks with questions");
    (id, ids)
}

async fn new_passage(app: &common::TestApp, t: &str, id: i64, marker: &str) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/material"),
            Some(t),
            json!({"title": "A New Text", "text": passage(marker)}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

/// What compose leaves behind for `mode: adapt`: one `pending` row per block, then `begin`.
async fn begin(app: &common::TestApp, ws: i64, teacher: i64, blocks: &[String]) {
    for (k, b) in blocks.iter().enumerate() {
        sqlx::query(
            "INSERT INTO worksheet_compose_blocks
               (worksheet_id, block_id, position, source_id, source_block_id, adapt)
             VALUES ($1, $2, $3, $1, $2, 'pending')",
        )
        .bind(ws)
        .bind(b)
        .bind(k as i32)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let mut tx = app.db.begin().await.unwrap();
    adapt::begin(&mut tx, ws, teacher, "general", blocks.len() as i32)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

async fn adaptation(app: &common::TestApp, t: &str, ws: i64) -> Value {
    let (s, v) = app
        .get(&format!("/api/worksheets/{ws}/compose-adaptation"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn until_ended(app: &common::TestApp, t: &str, ws: i64) -> Value {
    for _ in 0..1500 {
        if app.state.config.ai_queue_enabled {
            queue::dispatcher::dispatch_ready(&app.state).await;
        }
        let v = adaptation(app, t, ws).await;
        if v["finished"] == true {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the adaptation did not end");
}

async fn state(app: &common::TestApp, t: &str, ws: i64) -> Value {
    let (s, v) = app.get(&format!("/api/worksheets/{ws}"), Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn block<'a>(st: &'a Value, id: &str) -> &'a Value {
    st["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == id)
        .unwrap()
}

async fn versions(app: &common::TestApp, ws: i64) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM worksheet_versions WHERE worksheet_id = $1")
        .bind(ws)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

async fn adapt_states(app: &common::TestApp, ws: i64) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT block_id, adapt FROM worksheet_compose_blocks WHERE worksheet_id = $1
          ORDER BY position",
    )
    .bind(ws)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

// ---------------------------------------------------------------- the happy path

async fn every_block_is_revised_in_turn_and_applied(app: common::TestApp) {
    let (t, tid) = app.teacher_with_id("T-AD-OK", "general").await;
    let (ws, blocks) = generated(&app, &t, 3).await;
    let before = state(&app, &t, ws).await;
    let versions_before = versions(&app, ws).await;
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;

    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["total"], 3);
    assert_eq!(done["adjusted"], 3, "{done}");
    assert_eq!(done["failed"], 0);
    assert_eq!(done["pending"], 0);
    assert!(done["running_block_id"].is_null());

    // Each block was written as its own new version, and its questions changed.
    assert_eq!(versions(&app, ws).await, versions_before + 3);
    let after = state(&app, &t, ws).await;
    for b in &blocks {
        assert_ne!(block(&before, b)["items"], block(&after, b)["items"], "{b}");
    }
    assert!(adapt_states(&app, ws)
        .await
        .iter()
        .all(|(_, a)| a == "started"));

    // One at a time, in the compose order, every one by the adaptation and accepted.
    let rows: Vec<(String, String, String, bool, bool)> = sqlx::query_as(
        "SELECT block_id, origin, status, whole_block, finished_at IS NOT NULL
           FROM worksheet_block_proposals WHERE worksheet_id = $1 ORDER BY id",
    )
    .bind(ws)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 3);
    for (row, b) in rows.iter().zip(&blocks) {
        assert_eq!(
            (row.0.as_str(), row.1.as_str(), row.2.as_str(), row.3, row.4),
            (b.as_str(), "compose_adapt", "accepted", true, true)
        );
    }
    let overlaps: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worksheet_block_proposals a JOIN worksheet_block_proposals b
           ON a.worksheet_id = b.worksheet_id AND a.id < b.id AND b.created_at < a.finished_at
          WHERE a.worksheet_id = $1",
    )
    .bind(ws)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(overlaps, 0, "two blocks were revised at once");

    // The research log: accepted by the server, with the origin, and numbers only.
    let accepted = usage(&app, "worksheet_block_revise_accepted").await;
    assert_eq!(accepted.len(), 3);
    for e in &accepted {
        assert_eq!(
            (&e["origin"], &e["auto"]),
            (&json!("compose_adapt"), &json!(true))
        );
    }
    let started = usage(&app, "worksheet_block_revise_started").await;
    assert!(started
        .iter()
        .all(|e| e["origin"] == "compose_adapt" && e["instruction"] == true && e["comments"] == 0));
    let finished = usage(&app, "community_compose_adapt_finished").await;
    assert_eq!(finished.len(), 1);
    assert_eq!(
        finished[0],
        json!({"worksheet_id": ws, "total": 3, "proposed": 3, "applied": 3,
               "failed": 0, "skipped": 0, "cancelled": false})
    );
    for event in [accepted.as_slice(), started.as_slice(), finished.as_slice()] {
        let text = serde_json::to_string(event).unwrap();
        assert!(
            !text.contains("新課文"),
            "the instruction is in an event: {text}"
        );
        assert!(!text.contains("Umbrella"), "text in an event: {text}");
    }
    // She chose nothing: the research record of teacher decisions has no row for these.
    let decisions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM teacher_decisions d
           JOIN worksheet_block_proposals p ON p.interaction_id = d.ai_interaction_id
          WHERE p.worksheet_id = $1",
    )
    .bind(ws)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(decisions, 0, "an automatic 採用 recorded as her decision");
    // Calling it again after the end changes nothing and logs nothing more.
    adapt::advance(&app.state, ws).await;
    assert_eq!(
        usage(&app, "community_compose_adapt_finished").await.len(),
        1
    );
    assert_eq!(versions(&app, ws).await, versions_before + 3);

    // The teacher can still take one back (復原), like any adopted proposal.
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/undo", blocks[2]),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    // And the suggestion cards the page lists are not left open for the teacher to press.
    let (_, open) = app
        .get(&format!("/api/worksheets/{ws}/proposals"), Some(&t))
        .await;
    assert!(open.as_array().unwrap().is_empty(), "{open}");
}

#[tokio::test]
async fn blocks_are_revised_in_turn_and_applied_without_the_queue() {
    every_block_is_revised_in_turn_and_applied(test_app!()).await;
}

#[tokio::test]
async fn blocks_are_revised_in_turn_and_applied_through_the_queue() {
    every_block_is_revised_in_turn_and_applied(test_app!(queued)).await;
}

// ---------------------------------------------------------------- failures

#[tokio::test]
async fn a_text_the_model_cannot_use_fails_every_block_and_changes_nothing() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-AD-NOTHING", "general").await;
    let (ws, blocks) = generated(&app, &t, 2).await;
    let before = state(&app, &t, ws).await;
    let versions_before = versions(&app, ws).await;
    new_passage(&app, &t, ws, "FAKE_REVISE_NOTHING").await;
    begin(&app, ws, tid, &blocks).await;

    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["adjusted"], 0);
    assert_eq!(done["failed"], 2);
    assert_eq!(done["failed_block_ids"], json!(blocks));
    assert_eq!(versions(&app, ws).await, versions_before);
    let after = state(&app, &t, ws).await;
    for b in &blocks {
        assert_eq!(block(&before, b), block(&after, b));
    }
    // The failure stays on the block as the usual failed suggestion (「改這一區」再試).
    let (_, open) = app
        .get(&format!("/api/worksheets/{ws}/proposals"), Some(&t))
        .await;
    let open = open.as_array().unwrap();
    assert_eq!(open.len(), 2, "{open:?}");
    assert!(open
        .iter()
        .all(|p| p["status"] == "failed" && p["origin"] == "compose_adapt"));
    assert!(usage(&app, "worksheet_block_revise_accepted")
        .await
        .is_empty());
    let finished = usage(&app, "community_compose_adapt_finished").await;
    assert_eq!(finished[0]["failed"], 2);
    assert_eq!(finished[0]["applied"], 0);
    // A teacher's own try afterwards is allowed again.
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/revise", blocks[0]),
            Some(&t),
            json!({"instruction": "make it easier"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    assert_eq!(v["origin"], "teacher");
}

#[tokio::test]
async fn a_provider_error_fails_that_block_and_the_next_one_still_runs() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-AD-ERR", "general").await;
    let (ws, blocks) = generated(&app, &t, 2).await;
    new_passage(&app, &t, ws, "FAKE_ERROR").await;
    begin(&app, ws, tid, &blocks).await;
    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        (done["failed"].as_i64(), done["adjusted"].as_i64()),
        (Some(2), Some(0))
    );
}

#[tokio::test]
async fn a_timeout_fails_that_block_and_the_next_one_still_runs() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-AD-TIMEOUT", "general").await;
    let (ws, blocks) = generated(&app, &t, 2).await;
    new_passage(&app, &t, ws, "FAKE_TIMEOUT").await;
    begin(&app, ws, tid, &blocks).await;
    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["failed"], 2);
}

#[tokio::test]
async fn a_block_taken_out_meanwhile_is_skipped() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-AD-GONE", "general").await;
    let (ws, blocks) = generated(&app, &t, 3).await;
    // The teacher deletes the second block before Manna reaches it.
    let st = state(&app, &t, ws).await;
    let mut content = st["content"].clone();
    content["blocks"]
        .as_array_mut()
        .unwrap()
        .retain(|b| b["id"] != blocks[1].as_str());
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}"),
            Some(&t),
            json!({"content": content, "base_version_no": st["version_no"]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;
    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        (done["adjusted"].as_i64(), done["skipped"].as_i64()),
        (Some(2), Some(1))
    );
    let rows = adapt_states(&app, ws).await;
    assert_eq!(rows[1], (blocks[1].clone(), "skipped".to_string()));
}

// ---------------------------------------------------------------- stop, guards, owners

#[tokio::test]
async fn stopping_keeps_the_block_in_flight_and_leaves_the_rest() {
    let app = test_app!(queued);
    let (t, tid) = app.teacher_with_id("T-AD-STOP", "general").await;
    let (ws, blocks) = generated(&app, &t, 3).await;
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;
    // The first block waits in the queue (nothing dispatches it yet).
    let v = adaptation(&app, &t, ws).await;
    assert_eq!(v["status"], "running");
    assert_eq!(v["running_block_id"], blocks[0].as_str());
    assert_eq!(v["pending"], 2);

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/compose-adaptation/cancel"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["cancelled"], true);
    let v = adaptation(&app, &t, ws).await;
    assert_eq!(v["status"], "cancelled");
    assert_eq!(v["running_block_id"], blocks[0].as_str());
    assert_eq!(v["skipped"], 2);
    // Still guarded until the block has landed.
    assert!(adapt::is_adapting(&app.db, ws).await.unwrap());

    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "cancelled", "{done}");
    assert_eq!(
        (done["adjusted"].as_i64(), done["skipped"].as_i64()),
        (Some(1), Some(2))
    );
    assert!(!adapt::is_adapting(&app.db, ws).await.unwrap());
    let finished = usage(&app, "community_compose_adapt_finished").await;
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0]["cancelled"], true);
    assert_eq!(
        (&finished[0]["applied"], &finished[0]["skipped"]),
        (&json!(1), &json!(2))
    );
    // Stopping again is harmless.
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/compose-adaptation/cancel"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!((s, &v["cancelled"]), (StatusCode::OK, &json!(false)));
}

#[tokio::test]
async fn the_teachers_own_changes_wait_while_manna_adapts() {
    let app = test_app!(queued);
    let (t, tid) = app.teacher_with_id("T-AD-GUARD", "general").await;
    let (ws, blocks) = generated(&app, &t, 2).await;
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;
    adaptation(&app, &t, ws).await; // starts the first block

    let wait = "Manna 正在配合新課文調整這份學習單，完成或停止後再試。";
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/revise", blocks[1]),
            Some(&t),
            json!({"instruction": "easier"}),
        )
        .await;
    assert_eq!(
        (s, common::err_message(&v)),
        (StatusCode::CONFLICT, wait),
        "{v}"
    );
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/generate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(
        (s, common::err_message(&v)),
        (StatusCode::CONFLICT, wait),
        "{v}"
    );
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/regenerate", blocks[1]),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(
        (s, common::err_message(&v)),
        (StatusCode::CONFLICT, wait),
        "{v}"
    );
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}/material"),
            Some(&t),
            json!({"title": "Other", "text": passage("")}),
        )
        .await;
    assert_eq!(
        (s, common::err_message(&v)),
        (StatusCode::CONFLICT, wait),
        "{v}"
    );
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}/material-selection"),
            Some(&t),
            json!({"paragraph_ids": null}),
        )
        .await;
    assert_eq!(
        (s, common::err_message(&v)),
        (StatusCode::CONFLICT, wait),
        "{v}"
    );

    // Deciding on a finished suggestion is not blocked; and once it ends everything is open.
    until_ended(&app, &t, ws).await;
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/revise", blocks[1]),
            Some(&t),
            json!({"instruction": "easier"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
}

#[tokio::test]
async fn only_the_owner_sees_or_stops_it_and_other_worksheets_have_none() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-AD-OWN", "general").await;
    let other = app.teacher("T-AD-OTHER", "general").await;
    let (ws, blocks) = generated(&app, &t, 1).await;
    // Not composed to be adapted: `null`.
    assert!(adaptation(&app, &t, ws).await.is_null());
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;

    let (s, _) = app
        .get(
            &format!("/api/worksheets/{ws}/compose-adaptation"),
            Some(&other),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .post(
            &format!("/api/worksheets/{ws}/compose-adaptation/cancel"),
            Some(&other),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // The other teacher's attempts changed nothing.
    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["adjusted"], 1, "{done}");
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/compose-adaptation"), None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_proposal_of_the_teacher_is_untouched_by_the_engine() {
    let app = test_app!();
    let (t, _) = app.teacher_with_id("T-AD-OWNREV", "general").await;
    let (ws, blocks) = generated(&app, &t, 1).await;
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/blocks/{}/revise", blocks[0]),
            Some(&t),
            json!({"instruction": "make it easier"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let pid = v["id"].as_i64().unwrap();
    let p = app
        .poll_until(
            &format!("/api/worksheets/{ws}/proposals/{pid}"),
            &t,
            |v| v["status"] != "running",
            "proposal",
        )
        .await;
    // It waits for her 採用 as always: nothing applied it.
    assert_eq!(
        (p["status"].as_str(), p["origin"].as_str()),
        (Some("proposed"), Some("teacher"))
    );
    assert!(usage(&app, "worksheet_block_revise_accepted")
        .await
        .is_empty());
}

/// A proposal the adaptation did not record for its block (one a step started while 停止 ended
/// the adaptation) is never applied by the server and does not keep the adaptation open: it is
/// an ordinary suggestion she can take or leave.
#[tokio::test]
async fn a_proposal_the_adaptation_did_not_record_is_left_to_her() {
    let app = test_app!(queued);
    let (t, tid) = app.teacher_with_id("T-AD-ORPHAN", "general").await;
    let (ws, blocks) = generated(&app, &t, 2).await;
    new_passage(&app, &t, ws, "").await;
    begin(&app, ws, tid, &blocks).await;
    let v = adaptation(&app, &t, ws).await;
    assert_eq!(v["running_block_id"], blocks[0].as_str());
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{ws}/compose-adaptation/cancel"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    // As if the step that started it had not recorded it.
    sqlx::query(
        "UPDATE worksheet_compose_blocks SET adapt_proposal_id = NULL
          WHERE worksheet_id = $1 AND block_id = $2",
    )
    .bind(ws)
    .bind(&blocks[0])
    .execute(&app.db)
    .await
    .unwrap();
    let before = state(&app, &t, ws).await;

    let done = until_ended(&app, &t, ws).await;
    assert_eq!(done["status"], "cancelled", "{done}");
    assert!(!adapt::is_adapting(&app.db, ws).await.unwrap());
    let status: String = sqlx::query_scalar(
        "SELECT status FROM worksheet_block_proposals WHERE worksheet_id = $1 AND block_id = $2",
    )
    .bind(ws)
    .bind(&blocks[0])
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(status, "proposed", "applied by the server");
    let after = state(&app, &t, ws).await;
    assert_eq!(block(&before, &blocks[0]), block(&after, &blocks[0]));
}
