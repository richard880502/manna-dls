//! Issue #351 step 3: a teacher asks Manna about one part of a 課堂活動
//! (`POST …/turns/:turn_id/plan/ask`). Manna answers and proposes the part rewritten, nothing is
//! saved by asking, and the teacher adopts the proposal with the same `PUT …/plan`.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use common::db::usage;
use common::fixtures::passage;

const MARK: &str = "（Manna 改過）";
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

/// A teacher's session with one finished 課堂活動: `(session id, turn id, the stored plan)`.
async fn finished(app: &common::TestApp, t: &str) -> (i64, i64, Value) {
    let session = pasted(app, t, "activity", "").await;
    let id = sid(&session);
    let done = app.wait_session(t, id).await;
    let turn = last(&done);
    assert_eq!(turn["status"], "done", "{turn}");
    (id, turn["id"].as_i64().unwrap(), turn["result"].clone())
}

async fn send(
    app: &common::TestApp,
    method: Method,
    path: &str,
    t: &str,
    body: Value,
) -> (StatusCode, Value) {
    app.send(
        method,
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

/// The stored 複習與評量 part of a plan.
fn review_of(plan: &Value) -> Value {
    json!({ "review": plan["review"], "assessment": plan["assessment"] })
}

/// 「問 Manna」 about `part`; answers 200 with the answer.
async fn ask(app: &common::TestApp, id: i64, turn_id: i64, t: &str, body: Value) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns/{turn_id}/plan/ask"),
            Some(t),
            body,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

#[tokio::test]
async fn asking_proposes_and_adopting_saves() {
    let app = test_app!();
    let t = app.teacher("T-PREP-ASK", "general").await;
    let (id, turn_id, plan) = finished(&app, &t).await;
    let review = review_of(&plan);

    let answered = ask(
        &app,
        id,
        turn_id,
        &t,
        json!({ "part": "review", "request": "請把複習改成兩分鐘的同桌討論。" }),
    )
    .await;
    assert_eq!(answered["before"], review);
    assert!(
        !answered["reply"].as_str().unwrap().is_empty(),
        "{answered}"
    );
    assert!(answered["after"].is_object(), "{answered}");
    assert!(
        answered["after"]["review"]
            .as_str()
            .unwrap()
            .ends_with(MARK),
        "{answered}"
    );
    assert_eq!(answered["after"]["assessment"], plan["assessment"]);
    let interaction_id = answered["interaction_id"].as_i64().unwrap();
    assert!(interaction_id > 0, "{answered}");

    let (_, again) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(last(&again)["result"], plan);

    let (s, saved) = send(
        &app,
        Method::PUT,
        &format!("/api/prep-sessions/{id}/turns/{turn_id}/plan"),
        &t,
        json!({
            "part": "review",
            "before": review,
            "after": answered["after"],
            "from_ask": { "interaction_id": interaction_id, "edited": false },
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert!(
        saved["result"]["review"].as_str().unwrap().ends_with(MARK),
        "{saved}"
    );
    assert_eq!(saved["result"]["assessment"], plan["assessment"]);

    let decisions: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT decision, revised_content::text FROM teacher_decisions
          WHERE ai_interaction_id = $1 ORDER BY id",
    )
    .bind(interaction_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(decisions, vec![("adopt".to_string(), None)]);

    let logged = usage(&app, "prep_activity_part_asked").await;
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0]["turn_id"], turn_id);
    assert_eq!(logged[0]["session_id"], id);
    assert_eq!(logged[0]["part"], "review");
    assert_eq!(logged[0]["changed"], true);
}

#[tokio::test]
async fn a_question_without_a_change() {
    let app = test_app!();
    let t = app.teacher("T-PREP-ASK-2", "general").await;
    let (id, turn_id, plan) = finished(&app, &t).await;

    let answered = ask(
        &app,
        id,
        turn_id,
        &t,
        json!({ "part": "review", "request": "FAKE_NO_CHANGE 這樣寫可以嗎？" }),
    )
    .await;
    assert!(answered["after"].is_null(), "{answered}");
    assert!(
        !answered["reply"].as_str().unwrap().is_empty(),
        "{answered}"
    );

    let (_, again) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(last(&again)["result"], plan);
}

#[tokio::test]
async fn what_cannot_be_asked() {
    let app = test_app!();
    let t = app.teacher("T-PREP-ASK-3", "general").await;
    let other = app.teacher("T-PREP-ASK-4", "general").await;
    let (id, turn_id, plan) = finished(&app, &t).await;
    let review = review_of(&plan);
    let mut edited = review.clone();
    edited["review"] = json!(NEW_REVIEW);

    let (other_id, other_turn_id, _) = finished(&app, &other).await;
    let foreign = ask(
        &app,
        other_id,
        other_turn_id,
        &other,
        json!({ "part": "review", "request": "請把複習說清楚一點。" }),
    )
    .await["interaction_id"]
        .as_i64()
        .unwrap();

    let ask_url = format!("/api/prep-sessions/{id}/turns/{turn_id}/plan/ask");
    let plan_url = format!("/api/prep-sessions/{id}/turns/{turn_id}/plan");
    struct Case<'a> {
        name: &'a str,
        who: &'a str,
        method: Method,
        path: String,
        body: Value,
        want: StatusCode,
        message: Option<&'a str>,
    }
    let cases: Vec<Case> = vec![
        Case {
            name: "another teacher's session",
            who: &other,
            method: Method::POST,
            path: ask_url.clone(),
            body: json!({ "part": "review", "request": "請把複習說清楚一點。" }),
            want: StatusCode::NOT_FOUND,
            message: None,
        },
        Case {
            name: "an empty request",
            who: &t,
            method: Method::POST,
            path: ask_url.clone(),
            body: json!({ "part": "review", "request": "   " }),
            want: StatusCode::BAD_REQUEST,
            message: Some("請寫下想問或想請 Manna 改的地方。"),
        },
        Case {
            name: "a request that is too long",
            who: &t,
            method: Method::POST,
            path: ask_url.clone(),
            body: json!({ "part": "review", "request": "問".repeat(1001) }),
            want: StatusCode::BAD_REQUEST,
            message: Some("想問或想請 Manna 改的地方最多 1000 字。"),
        },
        Case {
            name: "a step index that is not there",
            who: &t,
            method: Method::POST,
            path: ask_url.clone(),
            body: json!({ "part": "step", "index": 99, "request": "請把這一步說清楚一點。" }),
            want: StatusCode::BAD_REQUEST,
            message: None,
        },
        Case {
            name: "another teacher's ask",
            who: &t,
            method: Method::PUT,
            path: plan_url.clone(),
            body: json!({
                "part": "review",
                "before": review,
                "after": edited,
                "from_ask": { "interaction_id": foreign, "edited": false },
            }),
            want: StatusCode::BAD_REQUEST,
            message: Some("找不到這個 Manna 的建議。"),
        },
        Case {
            name: "an interaction that is not there",
            who: &t,
            method: Method::PUT,
            path: plan_url,
            body: json!({
                "part": "review",
                "before": review,
                "after": edited,
                "from_ask": { "interaction_id": 999999, "edited": false },
            }),
            want: StatusCode::BAD_REQUEST,
            message: Some("找不到這個 Manna 的建議。"),
        },
    ];
    for Case {
        name,
        who,
        method,
        path,
        body,
        want,
        message,
    } in cases
    {
        let (s, v) = send(&app, method, &path, who, body).await;
        assert_eq!(s, want, "{name}: {v}");
        if let Some(message) = message {
            assert_eq!(v["error"]["message"], message, "{name}: {v}");
        }
    }
    let (_, again) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(last(&again)["result"], plan);
}
