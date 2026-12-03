//! 單元想法 (CoRe) progress and latest activity in the units list, which the home page shows.
//! Each test gets its own database.

#[macro_use]
mod common;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use common::TestApp;

fn filled(answer: &str) -> Value {
    json!({ "answer": answer, "status": "filled", "content_source": "self" })
}

async fn save(app: &TestApp, token: &str, unit: i64, focuses: Value) -> Value {
    let (s, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(token),
            json!({ "focuses": focuses }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{core}");
    core
}

async fn listed(app: &TestApp, token: &str, unit: i64) -> Value {
    let (s, list) = app.get("/api/units", Some(token)).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    list.as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == unit)
        .cloned()
        .unwrap_or_else(|| panic!("unit {unit} not listed: {list}"))
}

fn time(unit: &Value, field: &str) -> DateTime<Utc> {
    unit[field].as_str().unwrap().parse().unwrap()
}

async fn core_versions(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM core_versions")
        .fetch_one(&app.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn listing_units_counts_nothing_and_writes_nothing() {
    let app = test_app!();
    let t = app.teacher("T-IDEA-0", "general").await;
    let unit = app.create_unit(&t, "Unit 1").await;

    let u = listed(&app, &t, unit).await;
    assert_eq!(u["core_filled"], 0);
    assert_eq!(u["core_status"], "none");
    assert_eq!(time(&u, "last_activity_at"), time(&u, "created_at"));
    let (_, one) = app.get(&format!("/api/units/{unit}"), Some(&t)).await;
    assert_eq!(one["core_filled"], 0);
    assert_eq!(
        core_versions(&app).await,
        0,
        "reading units creates no CoRe"
    );
}

#[tokio::test]
async fn filled_count_is_the_first_focus_of_the_unit() {
    let app = test_app!();
    let a = app.teacher("T-IDEA-A", "general").await;
    let b = app.teacher("T-IDEA-B", "general").await;
    let unit = app.create_unit(&a, "Unit 1").await;
    let other = app.create_unit(&a, "Unit 2").await;

    let core = save(
        &app,
        &a,
        unit,
        json!([
            { "position": 1, "big_idea": "倒裝句的語氣", "responses": {
                "Q1": filled("學生能用倒裝句"),
                "Q2": filled("寫作常用到"),
                "Q3": { "answer": "", "status": "no_idea" },
                // Only white space, full width included: saved as blank.
                "Q4": filled(" \u{3000}\n\t"),
                "Q5": { "answer": "", "status": "blank" }
            }},
            { "position": 2, "big_idea": "關係子句", "responses": {
                "Q1": filled("一"), "Q2": filled("二"), "Q3": filled("三"),
                "Q4": filled("四"), "Q5": filled("五")
            }}
        ]),
    )
    .await;
    let first = core["focuses"][0]["id"].as_i64().unwrap();
    let second = core["focuses"][1]["id"].as_i64().unwrap();
    assert_eq!(listed(&app, &a, unit).await["core_filled"], 2);
    assert_eq!(listed(&app, &a, other).await["core_filled"], 0);

    // The count follows whichever focus comes first, as the unit page does.
    save(
        &app,
        &a,
        unit,
        json!([
            { "id": second, "position": 1, "big_idea": "關係子句" },
            { "id": first, "position": 2, "big_idea": "倒裝句的語氣" }
        ]),
    )
    .await;
    assert_eq!(listed(&app, &a, unit).await["core_filled"], 5);

    // A removed focus no longer counts.
    save(
        &app,
        &a,
        unit,
        json!([{ "id": first, "position": 1, "big_idea": "倒裝句的語氣" }]),
    )
    .await;
    assert_eq!(listed(&app, &a, unit).await["core_filled"], 2);

    // All eight.
    let all: serde_json::Map<String, Value> =
        (1..=8).map(|n| (format!("Q{n}"), filled("寫了"))).collect();
    save(
        &app,
        &a,
        unit,
        json!([{ "id": first, "position": 1, "big_idea": "倒裝句的語氣", "responses": all }]),
    )
    .await;
    assert_eq!(listed(&app, &a, unit).await["core_filled"], 8);

    // The class page's units carry the same fields; another teacher sees none of them.
    let (s, class) = app
        .post("/api/classes", Some(&a), json!({ "name": "高一 3 班" }))
        .await;
    assert_eq!(s, StatusCode::OK, "{class}");
    let (s, detail) = app
        .post(
            &format!("/api/classes/{}/units", class["id"]),
            Some(&a),
            json!({ "unit_id": unit }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{detail}");
    assert_eq!(detail["units"][0]["unit"]["core_filled"], 8);
    let (_, list_b) = app.get("/api/units", Some(&b)).await;
    assert_eq!(list_b, json!([]));
}

#[tokio::test]
async fn last_activity_follows_work_on_the_unit() {
    let app = test_app!();
    let t = app.teacher("T-IDEA-C", "general").await;
    let older = app.create_unit(&t, "Unit 1").await;
    let newer = app.create_unit(&t, "Unit 2").await;
    let activity = |u: &Value| time(u, "last_activity_at");
    assert!(activity(&listed(&app, &t, newer).await) > activity(&listed(&app, &t, older).await));

    // A CoRe answer.
    let core = save(
        &app,
        &t,
        older,
        json!([{ "position": 1, "big_idea": "", "responses": { "Q1": filled("學生能讀懂") } }]),
    )
    .await;
    let after_idea = listed(&app, &t, older).await;
    assert!(activity(&after_idea) > activity(&listed(&app, &t, newer).await));

    // Editing the 學習重點 alone, or 完成, is not activity.
    let focus = core["focuses"][0]["id"].as_i64().unwrap();
    save(
        &app,
        &t,
        older,
        json!([{ "id": focus, "position": 1, "big_idea": "改了名稱" }]),
    )
    .await;
    let (s, v) = app
        .post(
            &format!("/api/units/{older}/core/complete"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        activity(&listed(&app, &t, older).await),
        activity(&after_idea)
    );

    // The answers of a removed 學習重點 no longer count.
    save(&app, &t, older, json!([])).await;
    let gone = listed(&app, &t, older).await;
    assert_eq!(activity(&gone), time(&gone, "created_at"));

    // A lesson in the other unit.
    let lesson = app.create_lesson(&t, newer, "L1").await;
    let after_lesson = listed(&app, &t, newer).await;
    assert!(activity(&after_lesson) > activity(&after_idea));

    // A saved lesson plan.
    let (s, v) = app
        .post(
            &format!("/api/lessons/{lesson}/versions"),
            Some(&t),
            json!({ "objective": "讀懂主旨", "steps": [] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(activity(&listed(&app, &t, newer).await) > activity(&after_lesson));

    // A deleted lesson no longer counts.
    let (s, v) = app
        .delete(&format!("/api/lessons/{lesson}"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let back = listed(&app, &t, newer).await;
    assert_eq!(activity(&back), time(&back, "created_at"));
}
