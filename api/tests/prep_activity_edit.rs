//! Issue #351: a teacher saves one edited part of a 課堂活動 (`PUT …/turns/:turn_id/plan`): the
//! part is written into the turn's `result` and the rest of the plan stays, the edit is recorded
//! for the research log, and what cannot be saved is refused.

#[macro_use]
mod common;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use common::db::usage;
use common::fixtures::passage;

const NEW_TITLE: &str = "Rainy day: talking about the umbrella stand";
const NEW_REVIEW: &str = "兩分鐘的同桌討論";

async fn create(app: &common::TestApp, t: &str, body: Value) -> Value {
    let (s, v) = app.post("/api/prep-sessions", Some(t), body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v
}

/// A session from pasted material, first turn `kind`.
async fn pasted(app: &common::TestApp, t: &str, kind: &str, marker: &str) -> Value {
    create(
        app,
        t,
        json!({ "kind": kind, "material": { "title": "The Umbrella Stand", "text": passage(marker) } }),
    )
    .await
}

async fn put(app: &common::TestApp, path: &str, t: &str, body: Value) -> (StatusCode, Value) {
    app.send(
        Method::PUT,
        path,
        Some(t),
        Some("application/json"),
        body.to_string().into_bytes(),
    )
    .await
}

fn last(session: &Value) -> Value {
    session["turns"].as_array().unwrap().last().unwrap().clone()
}

fn sid(session: &Value) -> i64 {
    session["id"].as_i64().unwrap()
}

/// A copy of the stored `step` with another `title`.
fn with_title(step: &Value, title: &str) -> Value {
    let mut step = step.clone();
    step["title"] = json!(title);
    step
}

#[tokio::test]
async fn a_part_is_saved_and_recorded() {
    let app = test_app!();
    let t = app.teacher("T-PREP-EDIT", "general").await;
    let session = pasted(&app, &t, "activity", "").await;
    let id = sid(&session);
    let done = app.wait_session(&t, id).await;
    let turn = last(&done);
    assert_eq!(turn["status"], "done", "{turn}");
    let turn_id = turn["id"].as_i64().unwrap();
    let interaction_id = turn["interaction_id"].as_i64().unwrap();
    let url = format!("/api/prep-sessions/{id}/turns/{turn_id}/plan");
    let plan = turn["result"].clone();
    assert!(turn.get("plan_edited_at").is_none(), "{turn}");

    let mut step = plan["steps"][0].clone();
    step["title"] = json!(NEW_TITLE);
    step["minutes"] = json!(15);
    let (s, answered) = put(
        &app,
        &url,
        &t,
        json!({ "part": "step", "index": 0, "before": plan["steps"][0], "after": step }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{answered}");
    assert_eq!(answered["result"]["steps"][0]["title"], NEW_TITLE);
    assert_eq!(answered["result"]["steps"][0]["minutes"], 15);
    assert!(answered["plan_edited_at"].is_string());
    assert_eq!(answered["result"]["goals"], plan["goals"]);
    assert_eq!(
        answered["result"]["steps"].as_array().unwrap()[1..],
        plan["steps"].as_array().unwrap()[1..]
    );

    let review = json!({ "review": plan["review"], "assessment": plan["assessment"] });
    let mut edited_review = review.clone();
    edited_review["review"] = json!(NEW_REVIEW);
    let (s, answered) = put(
        &app,
        &url,
        &t,
        json!({ "part": "review", "before": review, "after": edited_review }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{answered}");
    assert_eq!(answered["result"]["review"], NEW_REVIEW);
    assert_eq!(answered["result"]["assessment"], plan["assessment"]);
    assert_eq!(answered["result"]["steps"][0]["title"], NEW_TITLE);

    let decisions: Vec<(String, String)> = sqlx::query_as(
        "SELECT decision, revised_content::text FROM teacher_decisions
          WHERE ai_interaction_id = $1 ORDER BY id",
    )
    .bind(interaction_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(decisions.len(), 2);
    assert!(decisions.iter().all(|(d, _)| d == "revise"));
    assert!(decisions[0].1.contains("step"), "{}", decisions[0].1);
    assert!(decisions[1].1.contains("review"), "{}", decisions[1].1);

    let logged = usage(&app, "prep_activity_part_edited").await;
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[0]["turn_id"], turn_id);
    assert_eq!(logged[0]["session_id"], id);
    assert_eq!(logged[0]["part"], "step");
    assert_eq!(logged[0]["index"], 0);
    assert_eq!(logged[0]["kind"], "activity");
    assert_eq!(logged[1]["part"], "review");

    let (s, _) = app
        .get(
            &format!("/api/prep-sessions/{id}/turns/{turn_id}/activity?format=docx"),
            Some(&t),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn what_cannot_be_saved() {
    let app = test_app!();
    let t = app.teacher("T-PREP-EDIT-2", "general").await;
    let other = app.teacher("T-PREP-EDIT-3", "general").await;
    let session = pasted(&app, &t, "activity", "").await;
    let id = sid(&session);
    let done = app.wait_session(&t, id).await;
    let turn = last(&done);
    let turn_id = turn["id"].as_i64().unwrap();
    let url = format!("/api/prep-sessions/{id}/turns/{turn_id}/plan");
    let plan = turn["result"].clone();
    let step = plan["steps"][0].clone();

    let cases: Vec<(&str, &str, Value, StatusCode, Option<&str>)> = vec![
        (
            "another teacher's session",
            &other,
            json!({ "part": "step", "index": 0, "before": step, "after": with_title(&step, NEW_TITLE) }),
            StatusCode::NOT_FOUND,
            None,
        ),
        (
            "a before that is not the current part",
            &t,
            json!({ "part": "step", "index": 0, "before": with_title(&step, "舊標題"), "after": with_title(&step, NEW_TITLE) }),
            StatusCode::CONFLICT,
            None,
        ),
        (
            "a step without a title",
            &t,
            json!({ "part": "step", "index": 0, "before": step, "after": with_title(&step, "") }),
            StatusCode::BAD_REQUEST,
            Some("步驟要有名稱。"),
        ),
        (
            "a step index that is not there",
            &t,
            json!({ "part": "step", "index": 99, "before": step, "after": step }),
            StatusCode::BAD_REQUEST,
            None,
        ),
        (
            "an unknown part",
            &t,
            json!({ "part": "nonsense", "before": step, "after": step }),
            StatusCode::BAD_REQUEST,
            None,
        ),
    ];
    for (name, who, body, want, message) in cases {
        let (s, v) = put(&app, &url, who, body).await;
        assert_eq!(s, want, "{name}: {v}");
        if let Some(message) = message {
            assert_eq!(v["error"]["message"], message, "{name}: {v}");
        }
    }
    let (_, again) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(last(&again)["result"], plan);
}
