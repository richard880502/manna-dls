//! Worksheet generation reads the 單元想法 (CoRe) of the worksheet's unit: the lesson's, the one
//! picked for the 備課對話, or the 對照單元 of the 初稿檢核 it came from. The prompts are read
//! back from the research record of the exact text each model call was given.

#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::passage;
use common::TestApp;

const MARKER: &str = "IDEA-UMBRELLA-71";
const LATER: &str = "IDEA-UMBRELLA-72";
const OTHERS: &str = "IDEA-OTHER-TEACHER-93";
const LABEL: &str = "單元想法（CoRe）：";
const FOUR_STEPS: [&str; 4] = [
    "worksheet_tasks",
    "worksheet_warmup",
    "worksheet_scaffolds",
    "worksheet_exit_ticket",
];

fn filled(answer: &str) -> Value {
    json!({ "answer": answer, "status": "filled", "content_source": "self" })
}

/// Saves one focus of the unit's CoRe (the first one again, when there is one) with `responses`.
async fn write_ideas(app: &TestApp, token: &str, unit: i64, responses: Value) {
    let path = format!("/api/units/{unit}/core");
    let (s, core) = app.get(&path, Some(token)).await;
    assert_eq!(s, StatusCode::OK, "{core}");
    let mut focus = json!({ "position": 1, "big_idea": "鄰居之間的信任", "responses": responses });
    if let Some(id) = core["focuses"][0]["id"].as_i64() {
        focus["id"] = json!(id);
    }
    let (s, v) = app
        .put(
            &format!("{path}/draft"),
            Some(token),
            json!({ "focuses": [focus] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

fn ideas(marker: &str) -> Value {
    json!({
        "Q1": filled("學生能說明鄰居為什麼幫忙"),
        "Q3": { "answer": "", "status": "no_idea" },
        "Q5": filled(&format!("{marker} 以為雨傘是店家賣的")),
        "Q8": { "answer": "", "status": "blank" }
    })
}

/// (interaction id, module, the user message exactly as sent) of the worksheet's model calls
/// after interaction `after`.
async fn sent(app: &TestApp, worksheet: i64, after: i64) -> Vec<(i64, String, String)> {
    sqlx::query_as(
        "SELECT a.id, a.module, raw.prompt ->> 'user'
           FROM ai_interactions a JOIN research_model_payloads raw ON raw.interaction_id = a.id
          WHERE a.worksheet_id = $1 AND a.id > $2 ORDER BY a.id",
    )
    .bind(worksheet)
    .bind(after)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

async fn last_interaction(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) FROM ai_interactions")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

fn of<'a>(calls: &'a [(i64, String, String)], module: &str) -> Vec<&'a str> {
    calls
        .iter()
        .filter(|c| c.1 == module)
        .map(|c| c.2.as_str())
        .collect()
}

async fn event(app: &TestApp, worksheet: i64, name: &str) -> Value {
    sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE worksheet_id = $1 AND event = $2
          ORDER BY id DESC LIMIT 1",
    )
    .bind(worksheet)
    .bind(name)
    .fetch_one(&app.db)
    .await
    .unwrap()
}

/// Everything recorded about the teacher's steps and calls, other than the research copy of the
/// exact prompts: usage events and the AI calls' input snapshots.
async fn records(app: &TestApp) -> String {
    sqlx::query_scalar(
        "SELECT concat(
            (SELECT string_agg(payload::text, ' ') FROM usage_logs),
            (SELECT string_agg(input_snapshot::text, ' ') FROM ai_interactions))",
    )
    .fetch_one(&app.db)
    .await
    .unwrap()
}

async fn job_context(app: &TestApp, worksheet: i64, step: &str) -> String {
    sqlx::query_scalar(
        "SELECT to_jsonb(j)::text FROM worksheet_jobs j
          WHERE worksheet_id = $1 AND step = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(worksheet)
    .bind(step)
    .fetch_one(&app.db)
    .await
    .unwrap()
}

async fn generate(app: &TestApp, token: &str, id: i64) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(token),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(token, id).await
}

/// Regenerates the first activity block; the calls made for it.
async fn regenerate(app: &TestApp, token: &str, id: i64) -> Vec<(i64, String, String)> {
    let (s, sheet) = app.get(&format!("/api/worksheets/{id}"), Some(token)).await;
    assert_eq!(s, StatusCode::OK, "{sheet}");
    let block = sheet["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["kind"] == "activity")
        .unwrap_or_else(|| panic!("no activity block: {sheet}"))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let before = last_interaction(app).await;
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block}/regenerate"),
            Some(token),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(token, id).await;
    let calls = sent(app, id, before).await;
    assert!(!of(&calls, "worksheet_tasks").is_empty(), "{calls:?}");
    calls
}

/// A 備課對話 that makes a worksheet from the passage; (session, worksheet).
async fn conversation(app: &TestApp, token: &str, extra: Value) -> (i64, i64) {
    let mut body = json!({
        "kind": "worksheet",
        "material": { "title": "The Umbrella Stand", "text": passage("") }
    });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let (s, v) = app.post("/api/prep-sessions", Some(token), body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = v["id"].as_i64().unwrap();
    let done = app.wait_session(token, session).await;
    let turn = &done["turns"][0];
    assert_eq!(turn["status"], "done", "{done}");
    let worksheet = turn["worksheet"]["id"].as_i64().unwrap();
    (session, worksheet)
}

async fn session_unit(app: &TestApp, session: i64) -> Option<i64> {
    sqlx::query_scalar("SELECT unit_id FROM prep_sessions WHERE id = $1")
        .bind(session)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_lesson_worksheet_reads_its_units_answers_when_there_are_any() {
    let app = test_app!();
    let t = app.teacher("T-CORE-GEN-1", "general").await;
    let unit = app.create_unit(&t, "Unit Trust").await;
    let lesson = app.create_lesson(&t, unit, "L1").await;
    let (s, ws) = app
        .post(
            "/api/worksheets",
            Some(&t),
            json!({ "lesson_id": lesson,
                    "material": { "title": "The Umbrella Stand", "text": passage("") } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ws}");
    let id = ws["id"].as_i64().unwrap();

    // A 學習重點 alone is no answer: nothing is added.
    write_ideas(&app, &t, unit, json!({})).await;
    generate(&app, &t, id).await;
    let calls = sent(&app, id, 0).await;
    for step in FOUR_STEPS {
        assert!(!of(&calls, step).is_empty(), "{step}: {calls:?}");
    }
    assert!(calls.iter().all(|c| !c.2.contains(LABEL)), "{calls:?}");
    assert_eq!(
        event(&app, id, "worksheet_generated").await["core_used"],
        false
    );
    assert!(!job_context(&app, id, "tasks").await.contains("單元想法"));

    // With answers, every step that designs the worksheet gets them, with their questions.
    write_ideas(&app, &t, unit, ideas(MARKER)).await;
    let before = last_interaction(&app).await;
    generate(&app, &t, id).await;
    let calls = sent(&app, id, before).await;
    for step in FOUR_STEPS {
        let texts = of(&calls, step);
        assert!(!texts.is_empty(), "{step}");
        for text in texts {
            assert!(text.contains(LABEL), "{step}: {text}");
            assert!(text.contains("學習重點 1：鄰居之間的信任"), "{step}");
            assert!(
                text.contains(&format!("Q5 學生可能怎麼想或誤解？{MARKER}")),
                "{step}: {text}"
            );
            assert!(text.contains("Q1 你希望學生學會什麼？"), "{step}");
            // Unanswered questions are left out.
            assert!(!text.contains("- Q3 ") && !text.contains("- Q8 "), "{step}");
        }
    }
    assert_eq!(
        event(&app, id, "worksheet_generated").await["core_used"],
        true
    );
    let context = job_context(&app, id, "tasks").await;
    assert!(context.contains("Unit Trust（2 則回答）"), "{context}");
    // Recorded as used, never with what was written.
    assert!(!records(&app).await.contains(MARKER));
    let used: bool = sqlx::query_scalar(
        "SELECT (input_snapshot -> 'worksheet' ->> 'core_used')::boolean FROM ai_interactions
          WHERE worksheet_id = $1 AND module = 'worksheet_tasks' ORDER BY id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(used);

    // 重新產生 reads the answers as they are now.
    write_ideas(&app, &t, unit, ideas(LATER)).await;
    let calls = regenerate(&app, &t, id).await;
    for text in of(&calls, "worksheet_tasks") {
        assert!(text.contains(LATER) && !text.contains(MARKER), "{text}");
    }
    assert_eq!(
        event(&app, id, "worksheet_block_regenerated").await["core_used"],
        true
    );
    assert!(!records(&app).await.contains(LATER));

    // A conversation opened for the worksheet is about the same unit.
    let (s, opened) = app
        .post(
            &format!("/api/worksheets/{id}/prep-session"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{opened}");
    let session = opened["session_id"].as_i64().unwrap();
    assert_eq!(session_unit(&app, session).await, Some(unit));
    assert_eq!(
        event(&app, id, "prep_session_created").await["unit_id"],
        unit
    );

    // The research copy of the calls holds what was sent, and deleting the unit leaves it.
    let copies = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM research_model_payloads r
               JOIN ai_interactions a ON a.id = r.interaction_id
              WHERE a.worksheet_id = $1 AND r.purged_at IS NULL
                AND strpos(r.prompt::text, $2) > 0",
        )
        .bind(id)
        .bind(LATER)
        .fetch_one(&app.db)
        .await
        .unwrap()
    };
    let held = copies().await;
    assert!(held > 0);
    let (s, v) = app.delete(&format!("/api/units/{unit}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(copies().await, held);
}

#[tokio::test]
async fn a_unit_picked_for_a_conversation_reaches_its_worksheets_and_nobody_elses() {
    let app = test_app!();
    let a = app.teacher("T-CORE-GEN-A", "general").await;
    let b = app.teacher("T-CORE-GEN-B", "general").await;
    let unit = app.create_unit(&a, "Unit A").await;
    let theirs = app.create_unit(&b, "Unit B").await;
    write_ideas(&app, &a, unit, ideas(MARKER)).await;
    write_ideas(&app, &b, theirs, ideas(OTHERS)).await;

    // Another teacher's unit cannot be picked, and none is created or read for it.
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&b),
            json!({ "kind": "worksheet", "unit_id": unit,
                    "material": { "title": "The Umbrella Stand", "text": passage("") } }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    // Without a unit nothing is added, although the teacher has one with answers.
    let (session, sheet) = conversation(&app, &b, json!({})).await;
    assert_eq!(session_unit(&app, session).await, None);
    let calls = sent(&app, sheet, 0).await;
    assert!(!calls.is_empty());
    assert!(
        calls
            .iter()
            .all(|c| !c.2.contains(LABEL) && !c.2.contains(OTHERS) && !c.2.contains(MARKER)),
        "{calls:?}"
    );

    let (session, sheet) = conversation(&app, &a, json!({ "unit_id": unit })).await;
    assert_eq!(session_unit(&app, session).await, Some(unit));
    let created: Value = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_session_created'
            AND (payload ->> 'session_id')::bigint = $1",
    )
    .bind(session)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(created["unit_id"], unit);
    let calls = sent(&app, sheet, 0).await;
    for step in FOUR_STEPS {
        let texts = of(&calls, step);
        assert!(!texts.is_empty(), "{step}");
        assert!(
            texts
                .iter()
                .all(|t| t.contains(MARKER) && !t.contains(OTHERS)),
            "{step}: {texts:?}"
        );
    }

    // The differentiated version made in the same conversation reads them too; the judge, who
    // only classifies the questions, does not.
    let before = last_interaction(&app).await;
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{session}/turns"),
            Some(&a),
            json!({ "kind": "tiered", "worksheet_id": sheet }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = app.wait_session(&a, session).await;
    let turn = done["turns"].as_array().unwrap().last().unwrap();
    assert_eq!(turn["status"], "done", "{turn}");
    let tiered = turn["worksheet"]["id"].as_i64().unwrap();
    let calls = sent(&app, tiered, before).await;
    let levels = of(&calls, "worksheet_tiered_level");
    assert!(!levels.is_empty(), "{calls:?}");
    assert!(levels.iter().all(|t| t.contains(MARKER)), "{levels:?}");
    let judge = of(&calls, "worksheet_bloom_check");
    assert!(!judge.is_empty(), "{calls:?}");
    assert!(
        judge
            .iter()
            .all(|t| !t.contains(LABEL) && !t.contains(MARKER)),
        "{judge:?}"
    );

    // Even a conversation that somehow named another teacher's unit reads nothing of it.
    sqlx::query("UPDATE prep_sessions SET unit_id = $2 WHERE id = $1")
        .bind(session)
        .bind(theirs)
        .execute(&app.db)
        .await
        .unwrap();
    let calls = regenerate(&app, &a, sheet).await;
    assert!(
        calls
            .iter()
            .all(|c| !c.2.contains(LABEL) && !c.2.contains(OTHERS)),
        "{calls:?}"
    );

    // Nor does a deleted unit's.
    sqlx::query("UPDATE prep_sessions SET unit_id = $2 WHERE id = $1")
        .bind(session)
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query("UPDATE units SET deleted_at = now() WHERE id = $1")
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();
    let calls = regenerate(&app, &a, sheet).await;
    assert!(calls.iter().all(|c| !c.2.contains(LABEL)), "{calls:?}");
    assert!(!records(&app).await.contains(MARKER));
}

#[tokio::test]
async fn a_worksheet_made_like_my_own_reads_the_picked_unit() {
    let app = test_app!();
    let t = app.teacher("T-CORE-GEN-TPL", "general").await;
    let unit = app.create_unit(&t, "Unit Template").await;
    write_ideas(&app, &t, unit, ideas(MARKER)).await;
    let sample = app
        .paste_id(
            &t,
            "L2 Reading Worksheet",
            "Name: ______ No: ______\n\nObjective: I can find details in each paragraph.\n\n\
             ## Warm-up: [主題]\nWhat do you know about the umbrella shop?\n\n\
             ## Paragraph [n]: Details\n1. What does she put outside? 2. Why?",
        )
        .await;
    let (s, v) = app
        .post(
            "/api/worksheet-templates",
            Some(&t),
            json!({ "material_id": sample }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let template = v["id"].as_i64().unwrap();
    let ready = app.wait_template(&t, template).await;
    assert_eq!(ready["status"], "ready", "{ready}");

    let (_, sheet) = conversation(
        &app,
        &t,
        json!({ "unit_id": unit, "template_id": template }),
    )
    .await;
    let calls = sent(&app, sheet, 0).await;
    let sections = of(&calls, "worksheet_template_section");
    assert!(!sections.is_empty(), "{calls:?}");
    assert!(
        sections
            .iter()
            .all(|t| t.contains(LABEL) && t.contains(MARKER)),
        "{sections:?}"
    );
}

#[tokio::test]
async fn a_converted_draft_reads_its_comparison_unit() {
    let app = test_app!();
    let t = app.teacher("T-CORE-GEN-DRAFT", "general").await;
    let unit = app.create_unit(&t, "Unit Draft").await;
    write_ideas(&app, &t, unit, ideas(MARKER)).await;
    let (s, review) = app
        .post(
            "/api/draft-reviews",
            Some(&t),
            json!({
                "unit_id": unit,
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "draft": { "title": "Umbrella worksheet",
                           "text": "Content objective\nStudents explain why the neighbors helped.\n\nRead the story." },
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{review}");
    let (s, converted) = app
        .post(
            &format!("/api/draft-reviews/{}/convert", review["id"]),
            Some(&t),
            json!({ "version_no": 1 }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{converted}");
    let id = converted["worksheet_id"].as_i64().unwrap();
    let calls = regenerate(&app, &t, id).await;
    assert!(
        of(&calls, "worksheet_tasks")
            .iter()
            .all(|text| text.contains(MARKER)),
        "{calls:?}"
    );
}
