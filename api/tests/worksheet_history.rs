//! #131 (製作歷程): every model call and every logged step of a worksheet names it, the worksheet
//! says where it was started, and the history tables keep every row (migration 0064).

#[macro_use]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{json, Value};

const TEXT: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.\n\n\
Her neighbors laughed at the idea. They were sure that every umbrella would be gone.\n\n\
In the first month, twelve of the thirty umbrellas did disappear.\n\n\
Today the stand holds more umbrellas than it did at the start.";

async fn direct(app: &common::TestApp, t: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({ "material": { "title": "The Umbrella Stand", "text": TEXT } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

async fn wait(app: &common::TestApp, t: &str, id: i64) {
    for _ in 0..600 {
        let (s, v) = app
            .get(&format!("/api/worksheets/{id}/jobs"), Some(t))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        if v["running"] == false {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("worksheet {id} did not finish generating");
}

async fn events(app: &common::TestApp, worksheet_id: i64) -> Vec<(String, Value)> {
    sqlx::query_as("SELECT event, payload FROM usage_logs WHERE worksheet_id = $1 ORDER BY id")
        .bind(worksheet_id)
        .fetch_all(&app.db)
        .await
        .unwrap()
}

async fn teacher_id(app: &common::TestApp, research_id: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = $1")
        .bind(research_id)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn every_call_and_step_of_a_worksheet_names_it() {
    let app = test_app!();
    let t = app.teacher("T-HISTORY", "general").await;
    let id = direct(&app, &t).await;
    let entry: Option<String> = sqlx::query_scalar("SELECT entry FROM worksheets WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(entry.as_deref(), Some("direct"));

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    wait(&app, &t, id).await;

    // Every model call of the generation names the worksheet; the steps also name their job.
    let calls: Vec<(String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT module, worksheet_id, worksheet_job_id FROM ai_interactions
          WHERE module LIKE 'worksheet\\_%' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(!calls.is_empty());
    for (module, worksheet, _) in &calls {
        assert_eq!(*worksheet, Some(id), "{module}");
    }
    let tasks: Vec<_> = calls.iter().filter(|c| c.0 == "worksheet_tasks").collect();
    assert!(!tasks.is_empty(), "{calls:?}");
    assert!(tasks.iter().all(|c| c.2.is_some()), "{calls:?}");
    let exact_prompt: Value = sqlx::query_scalar(
        "SELECT raw.prompt FROM ai_interactions a JOIN research_model_payloads raw ON raw.interaction_id = a.id
          WHERE a.worksheet_id = $1 AND a.module = 'worksheet_tasks' LIMIT 1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(exact_prompt["system"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));
    assert!(exact_prompt["user"]
        .as_str()
        .is_some_and(|text| !text.is_empty()));

    let logged: Vec<String> = events(&app, id).await.into_iter().map(|e| e.0).collect();
    for event in [
        "worksheet_created",
        "worksheet_generated",
        "worksheet_run_finished",
    ] {
        assert!(logged.iter().any(|e| e == event), "{event} in {logged:?}");
    }
    let (_, created) = events(&app, id)
        .await
        .into_iter()
        .find(|e| e.0 == "worksheet_created")
        .unwrap();
    assert_eq!(created["entry"], "direct");
    let (_, run) = events(&app, id)
        .await
        .into_iter()
        .find(|e| e.0 == "worksheet_run_finished")
        .unwrap();
    assert_eq!(run["failed"], false, "{run}");
    assert!(!run["steps"].as_array().unwrap().is_empty(), "{run}");

    // A save says what it changed; saving the same again is not a step.
    for _ in 0..2 {
        let (s, v) = app
            .put(
                &format!("/api/worksheets/{id}"),
                Some(&t),
                json!({ "title": "Trust" }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let saved: Vec<Value> = events(&app, id)
        .await
        .into_iter()
        .filter(|e| e.0 == "worksheet_saved")
        .map(|e| e.1)
        .collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(saved[0]["changed"], json!(["title"]));
    assert_eq!(saved[0]["version_no"], Value::Null);

    // Deleting the source clears the new raw research copy and retains the event.
    let material_id: i64 = sqlx::query_scalar(
        "SELECT (material #>> '{source,material_id}')::bigint FROM worksheets WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let (status, output) = app
        .delete(&format!("/api/materials/{material_id}"), Some(&t))
        .await;
    assert_eq!(status, StatusCode::OK, "{output}");
    let removed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM research_model_payloads raw JOIN ai_interactions a ON a.id = raw.interaction_id
          WHERE a.worksheet_id = $1 AND $2 = ANY(raw.material_ids)
            AND raw.prompt IS NULL AND raw.purged_at IS NOT NULL",
    ).bind(id).bind(material_id).fetch_one(&app.db).await.unwrap();
    assert!(removed > 0);

    // Deleting hides the worksheet and is a step of its history too.
    let (s, v) = app.delete(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let last = events(&app, id).await.pop().unwrap();
    assert_eq!(last.0, "worksheet_deleted");
}

#[tokio::test]
async fn the_history_tables_keep_every_row() {
    let app = test_app!();
    let t = app.teacher("T-KEEP", "general").await;
    let teacher = teacher_id(&app, "T-KEEP").await;
    let id = direct(&app, &t).await;
    let call: i64 = sqlx::query_scalar(
        "INSERT INTO ai_interactions (teacher_id, module, input_snapshot, provider, model, status,
                                      worksheet_id)
         VALUES ($1, 'worksheet_tasks', '{}', 'fake', 'fake-model', 'pending', $2) RETURNING id",
    )
    .bind(teacher)
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();

    let refused = [
        "DELETE FROM usage_logs",
        "TRUNCATE usage_logs",
        "UPDATE usage_logs SET event = 'something_else'",
        "DELETE FROM worksheet_versions",
        "UPDATE worksheet_versions SET content = '{}'::jsonb",
        "DELETE FROM ai_interactions",
        "UPDATE ai_interactions SET input_snapshot = '{\"edited\": true}'::jsonb",
        "UPDATE ai_interactions SET worksheet_id = NULL",
    ];
    for sql in refused {
        let err = sqlx::query(sql).execute(&app.db).await.unwrap_err();
        assert!(err.to_string().contains("research history"), "{sql}: {err}");
    }

    // What the API fills in after the insert can still be written.
    sqlx::query(
        "UPDATE ai_interactions SET status = 'shown', output = '{}', latency_ms = 5 WHERE id = $1",
    )
    .bind(call)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query("UPDATE worksheet_versions SET pictures = '{}'::jsonb WHERE worksheet_id = $1")
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();

    // A deliberate correction says so.
    let removed = app
        .rewrite_history(
            sqlx::query(
                "DELETE FROM usage_logs WHERE event = 'worksheet_created' AND worksheet_id = $1",
            )
            .bind(id),
        )
        .await;
    assert_eq!(removed, 1);
}

#[tokio::test]
async fn older_calls_and_events_get_the_worksheet_their_records_name() {
    let seed = |db: sqlx::PgPool| async move {
        sqlx::raw_sql(
            r#"
            INSERT INTO teachers (id, research_id, school_track) VALUES (801, 'T-OLD', 'general');
            INSERT INTO prep_sessions (id, teacher_id, title) VALUES (701, 801, 'Chat');
            INSERT INTO worksheets (id, teacher_id, title, material, settings, suggested, brief,
                                    prep_session_id) VALUES
              (901, 801, 'Direct', '{}', '{}', '{}', '{}', NULL),
              (902, 801, 'In a chat', '{}', '{}', '{}', '{}', 701),
              (903, 801, 'No event', '{}', '{}', '{}', '{}', NULL);
            INSERT INTO prep_turns (id, session_id, seq, kind, request, status, worksheet_id) VALUES
              (601, 701, 1, 'chat', 'Make it shorter', 'done', 902);
            INSERT INTO ai_interactions (id, teacher_id, module, input_snapshot, provider, model, status) VALUES
              (1001, 801, 'worksheet_tasks', '{"worksheet": {"id": 901, "run_no": 1}}', 'fake', 'fake-model', 'shown'),
              (1002, 801, 'prep_chat', '{"prep": {"session_id": 701, "turn_id": 601, "worksheet_id": 902}}', 'fake', 'fake-model', 'shown'),
              (1003, 801, 'sop_analysis', '{"inputs": {}}', 'fake', 'fake-model', 'shown'),
              (1004, 801, 'worksheet_tasks', '{"worksheet": {"id": "901"}}', 'fake', 'fake-model', 'shown'),
              (1005, 801, 'worksheet_tasks', '{"worksheet": {"id": 99999}}', 'fake', 'fake-model', 'shown');
            INSERT INTO usage_logs (teacher_id, event, payload) VALUES
              (801, 'worksheet_created', '{"worksheet_id": 901, "lesson_id": null}'),
              (801, 'prep_session_created', '{"session_id": 701, "entry": "home"}'),
              (801, 'lesson_deleted', '{"worksheet_ids": [901]}');
            SELECT setval('teachers_id_seq', 900);
            SELECT setval('worksheets_id_seq', 1000);
            SELECT setval('prep_sessions_id_seq', 800);
            SELECT setval('prep_turns_id_seq', 700);
            SELECT setval('ai_interactions_id_seq', 2000);
            "#,
        )
        .execute(&db)
        .await
        .expect("older rows");
    };
    let Some(app) = common::TestApp::new_seeded(|_| {}, Some(62), seed).await else {
        return;
    };

    let calls: Vec<(i64, Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT id, worksheet_id, prep_turn_id FROM ai_interactions WHERE teacher_id = 801 ORDER BY id")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(
        calls,
        vec![
            (1001, Some(901), None),
            (1002, Some(902), Some(601)),
            (1003, None, None),
            (1004, None, None),
            (1005, None, None),
        ]
    );
    let events: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT event, worksheet_id FROM usage_logs WHERE teacher_id = 801 ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        events,
        vec![
            ("worksheet_created".to_string(), Some(901)),
            ("prep_session_created".to_string(), None),
            ("lesson_deleted".to_string(), None),
        ]
    );
    let entries: Vec<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, entry FROM worksheets ORDER BY id")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(
        entries,
        vec![
            (901, Some("direct".to_string())),
            (902, Some("prep".to_string())),
            (903, Some("direct".to_string())),
        ]
    );
    let session: Option<String> =
        sqlx::query_scalar("SELECT entry FROM prep_sessions WHERE id = 701")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(session.as_deref(), Some("home"));
}
