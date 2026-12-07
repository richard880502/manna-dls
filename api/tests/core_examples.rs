//! CoRe example library (#286): the back office and the example a teacher sees.

#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::err_message;

/// The ten CSV headers, in the order the research team writes them.
const HEADERS: &str =
    "範例編號,出處單元,教材,單元類型,可以遷移到新情境的重要概念,題號,題目,範例文字,版本,修改日期\n";

/// A CSV file: [`HEADERS`] followed by `rows`.
fn csv_text(rows: &[&str]) -> String {
    let mut text = String::from(HEADERS);
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    text
}

/// The listed example with `code`, if the back office lists one.
fn listed<'a>(examples: &'a Value, code: &str) -> Option<&'a Value> {
    examples
        .as_array()
        .into_iter()
        .flatten()
        .find(|example| example["code"].as_str() == Some(code))
}

/// How many `core_example_views` rows record `example_id` for `unit_id`.
async fn views_of(db: &sqlx::PgPool, teacher_id: i64, unit_id: i64, example_id: i64) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM core_example_views
          WHERE teacher_id = $1 AND unit_id = $2 AND core_example_id = $3",
    )
    .bind(teacher_id)
    .bind(unit_id)
    .bind(example_id)
    .fetch_one(db)
    .await
    .expect("count the recorded views")
}

/// The `core_example_views` rows of `unit_id`: focus, question, unit type and version shown.
async fn view_rows(
    db: &sqlx::PgPool,
    unit_id: i64,
) -> Vec<(Option<i64>, String, Option<String>, i64)> {
    sqlx::query_as(
        "SELECT core_focus_id, question_id, unit_type, core_example_id
           FROM core_example_views WHERE unit_id = $1",
    )
    .bind(unit_id)
    .fetch_all(db)
    .await
    .expect("the recorded views")
}

/// The `unit_type_changed` payloads logged for `unit_id`.
async fn unit_type_events(db: &sqlx::PgPool, unit_id: i64) -> Vec<Value> {
    let payloads: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text FROM usage_logs
          WHERE event = 'unit_type_changed' AND payload->>'unit_id' = $1",
    )
    .bind(unit_id.to_string())
    .fetch_all(db)
    .await
    .expect("the unit type events");
    payloads
        .iter()
        .map(|payload| serde_json::from_str(payload).expect("the payload is JSON"))
        .collect()
}

#[tokio::test]
async fn admin_examples_need_the_pi() {
    let app = test_app!();
    let teacher = app.teacher("T-EX-001", "general").await;
    let (s, v) = app.get("/api/admin/core-examples", Some(&teacher)).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");

    // Every way into the back office is closed to a teacher, whatever the body.
    // The body is parsed before the role check, so it has to be a complete example.
    let body = json!({
        "code": "A-Q1",
        "source_unit": "Unit Alpha Speaking",
        "textbook": "New Headway 5 L2",
        "unit_type": "oral",
        "big_idea": "澄清立場",
        "question_id": "Q1",
        "question_prompt": "你希望學生學會什麼？",
        "body": "範例文字",
        "version_label": "研究版",
        "revised_on": null,
    });
    let (s, v) = app
        .post("/api/admin/core-examples", Some(&teacher), body.clone())
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    let (s, v) = app
        .put("/api/admin/core-examples/A-Q1", Some(&teacher), body)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    let (s, v) = app
        .delete("/api/admin/core-examples/A-Q1", Some(&teacher))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    let (s, v) = app
        .post_csv(
            "/api/admin/core-examples/import",
            Some(&teacher),
            &csv_text(&[
                "A-Q1,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q1,你希望學生學會什麼？,範例文字,研究版,",
            ]),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");

    let pi = app.pi_token().await;
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v.is_array(), "{v}");
}

#[tokio::test]
async fn import_creates_versions_and_is_idempotent() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let csv = csv_text(&[
        "A-Q1,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q1,你希望學生學會什麼？,範例文字一,研究版,2026-12-06",
        "A-Q2,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q2,為什麼要學這個重點？,範例文字二,研究版,",
        "C-Q1,Unit Gamma Reading,Longman 3 L1,文本讀寫,遷移,Q1,還有哪些相關內容？,範例文字三,版本一,",
    ]);

    // A dry run counts the rows and writes nothing.
    let (s, v) = app
        .post_csv(
            "/api/admin/core-examples/import?dry_run=true",
            Some(&pi),
            &csv,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["rows"], 3);
    assert_eq!(v["inserted"], 3);
    assert_eq!(v["updated"], 0);
    assert_eq!(v["unchanged"], 0);
    assert_eq!(v["sha256"].as_str().unwrap().len(), 64);
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    for code in ["A-Q1", "A-Q2", "C-Q1"] {
        assert!(listed(&v, code).is_none(), "a dry run writes {code}");
    }

    // The same file inserts the three rows, each at version 1.
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 3);
    assert_eq!(v["updated"], 0);
    assert_eq!(v["unchanged"], 0);
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    for code in ["A-Q1", "A-Q2", "C-Q1"] {
        let example = listed(&v, code).unwrap_or_else(|| panic!("{code} is not listed"));
        assert_eq!(example["version"], 1);
    }
    assert_eq!(listed(&v, "A-Q1").unwrap()["unit_type"], "oral");
    assert_eq!(listed(&v, "C-Q1").unwrap()["unit_type"], "text_literacy");
    assert_eq!(
        listed(&v, "A-Q1").unwrap()["source_unit"],
        "Unit Alpha Speaking"
    );

    // The same file again leaves every row alone.
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 0);
    assert_eq!(v["updated"], 0);
    assert_eq!(v["unchanged"], 3);

    // A changed 範例文字 is a new version of that one row.
    let changed = csv.replace("範例文字一", "範例文字一改過");
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &changed)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 0);
    assert_eq!(v["updated"], 1);
    assert_eq!(v["unchanged"], 2);
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(listed(&v, "A-Q1").unwrap()["version"], 2);
    assert_eq!(listed(&v, "A-Q1").unwrap()["body"], "範例文字一改過");
    assert_eq!(listed(&v, "A-Q2").unwrap()["version"], 1);

    // The version-1 row is still in the database, retired.
    let rows: Vec<(i32, bool)> = sqlx::query_as(
        "SELECT version, retired_at IS NULL FROM core_examples
          WHERE code = 'A-Q1' ORDER BY version",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], (1, false), "the old version is retired");
    assert_eq!(rows[1], (2, true), "the new version is active");
}

#[tokio::test]
async fn import_rejects_bad_rows() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let csv = csv_text(&[
        "BAD-Q1,Unit Echo Speaking,Longman 5 L1,詩歌,遷移,Q2,為什麼要學這個重點？,範例文字二,研究版,",
        "OK-Q1,Unit Echo Speaking,Longman 5 L1,口語表達,澄清立場,Q1,你希望學生學會什麼？,範例文字一,研究版,",
    ]);
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let message = err_message(&v);
    assert!(message.contains("第 2 列"), "{message}");
    assert!(message.contains("詩歌"), "{message}");

    let written: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM core_examples WHERE code IN ('BAD-Q1', 'OK-Q1')")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(written, 0, "a rejected file writes nothing");
}

#[tokio::test]
async fn create_update_retire() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let body = json!({
        "code": "B-Q3",
        "source_unit": "Unit Bravo Writing",
        "textbook": "Longman 4 L2",
        "unit_type": "language_form",
        "big_idea": "遷移",
        "question_id": "Q3",
        "question_prompt": "你準備怎麼教？為什麼？",
        "body": "範例文字",
        "version_label": "研究版",
        "revised_on": null,
    });

    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 1);
    assert_eq!(v["code"], "B-Q3");
    let first_id = v["id"].as_i64().unwrap();

    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body.clone())
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("範例編號 B-Q3 已經有了"),
        "{}",
        err_message(&v)
    );

    let mut changed = body.clone();
    changed["body"] = json!("範例文字改過");
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3", Some(&pi), changed.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 2);
    assert_eq!(v["body"], "範例文字改過");
    let second_id = v["id"].as_i64().unwrap();
    assert_ne!(second_id, first_id, "an edit is a new row");

    // The same content again leaves the row alone.
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3", Some(&pi), changed.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 2);
    assert_eq!(v["id"].as_i64().unwrap(), second_id);

    // A version the back office no longer holds is refused, and nothing is written.
    let mut stale = changed.clone();
    stale["body"] = json!("範例文字過期改過");
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3?version=1", Some(&pi), stale)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這則範例剛被別人改過，請重新整理再試。"),
        "{}",
        err_message(&v)
    );
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let example = listed(&v, "B-Q3").unwrap_or_else(|| panic!("B-Q3 is not listed"));
    assert_eq!(example["version"], 2);
    assert_eq!(example["body"], "範例文字改過");

    // The version the back office holds goes through.
    let mut third = changed.clone();
    third["body"] = json!("範例文字三版");
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3?version=2", Some(&pi), third)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 3);

    // The code cannot change.
    let mut renamed = changed.clone();
    renamed["code"] = json!("B-Q4");
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3", Some(&pi), renamed)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("範例編號不能修改。"));

    let (s, v) = app.delete("/api/admin/core-examples/B-Q3", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true);

    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        listed(&v, "B-Q3").is_none(),
        "a retired example is not listed"
    );

    let (s, v) = app.delete("/api/admin/core-examples/B-Q3", Some(&pi)).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(err_message(&v).contains("找不到這則範例。"));

    // A retired code can be added again, and its version follows the retired one.
    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 4);

    // An import of a retired code continues its versions too.
    let (s, v) = app.delete("/api/admin/core-examples/B-Q3", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let csv = csv_text(&[
        "B-Q3,Unit Bravo Writing,Longman 4 L2,語言形式,遷移,Q3,你準備怎麼教？為什麼？,範例文字,研究版,",
    ]);
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 1);
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(listed(&v, "B-Q3").unwrap()["version"], 5);
}

#[tokio::test]
async fn codes_use_safe_characters() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let mut body = json!({
        "code": "A Q1",
        "source_unit": "Unit Alpha Speaking",
        "textbook": "New Headway 5 L2",
        "unit_type": "oral",
        "big_idea": "澄清立場",
        "question_id": "Q1",
        "question_prompt": "你希望學生學會什麼？",
        "body": "範例文字",
        "version_label": "研究版",
        "revised_on": null,
    });

    // A space is not a safe character.
    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body.clone())
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("範例編號只能用英文字母、數字、- 和 _。"),
        "{}",
        err_message(&v)
    );

    // Neither is a code that would leave the path it is written in.
    body["code"] = json!("..");
    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(
        err_message(&v).contains("範例編號只能用英文字母、數字、- 和 _。"),
        "{}",
        err_message(&v)
    );

    let written: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM core_examples WHERE code IN ('A Q1', '..')")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(written, 0, "a refused code writes nothing");
}

#[tokio::test]
async fn a_teacher_sees_another_units_example_of_the_same_type() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let (teacher, teacher_id) = app.teacher_with_id("T-EX-005", "general").await;
    let (other, _) = app.teacher_with_id("T-EX-006", "general").await;

    let csv = csv_text(&[
        "E-Q1,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q1,你希望學生學會什麼？,Alpha Q1,研究版,",
        "E-Q2,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q2,為什麼要學這個重點？,Alpha Q2,研究版,",
        "F-Q1,Unit Gamma Reading,Longman 3 L1,文本讀寫,遷移,Q1,還有哪些相關內容？,Gamma Q1,研究版,",
        "F-Q2,Unit Gamma Reading,Longman 3 L1,文本讀寫,遷移,Q2,這個重點哪裡難教？,Gamma Q2,研究版,",
        "G-Q1,Unit Delta Reading,Longman 4 L2,文本讀寫,遷移,Q1,還有哪些相關內容？,Delta Q1,研究版,",
        "G-Q2,Unit Delta Reading,Longman 4 L2,文本讀寫,遷移,Q2,這個重點哪裡難教？,Delta Q2,研究版,",
    ]);
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 6);

    // The teacher's own unit is a 文本讀寫 unit.
    let unit_id = app.create_unit(&teacher, "Unit Gamma Reading").await;

    // Before the teacher picks a unit type the example still shows, from another unit.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit_id}/core/example?question_id=Q1"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["unit_type"].is_null(), "{v}");
    assert!(v["example"].is_object(), "{v}");
    assert_ne!(v["example"]["source_unit"], "Unit Gamma Reading", "{v}");
    let shown_first = v["example"]["id"].as_i64().unwrap();

    let (s, v) = app
        .put(
            &format!("/api/units/{unit_id}"),
            Some(&teacher),
            json!({ "unit_type": "text_literacy" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let unit_type: Option<String> = sqlx::query_scalar("SELECT unit_type FROM units WHERE id = $1")
        .bind(unit_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(unit_type.as_deref(), Some("text_literacy"));

    // Q1 shows an example of another unit of the same type, never the teacher's own.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit_id}/core/example?question_id=Q1"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["unit_type"], "text_literacy");
    assert_eq!(v["example"]["source_unit"], "Unit Delta Reading");
    assert_eq!(v["example"]["unit_type"], "text_literacy");
    assert_eq!(v["example"]["question_id"], "Q1");
    let shown = v["example"]["id"].as_i64().unwrap();
    // The first GET recorded a view of this version too, when it showed the same one.
    let seen_before = i64::from(shown == shown_first);
    assert_eq!(
        views_of(&app.db, teacher_id, unit_id, shown).await,
        seen_before + 1,
        "the version shown is recorded"
    );

    // Q2 comes from the same example unit.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit_id}/core/example?question_id=Q2"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["example"]["source_unit"], "Unit Delta Reading");
    assert_eq!(v["example"]["question_id"], "Q2");
    let shown = v["example"]["id"].as_i64().unwrap();
    assert_eq!(
        views_of(&app.db, teacher_id, unit_id, shown).await,
        1,
        "the version shown is recorded"
    );

    // A unit type that is not one of the three.
    let (s, v) = app
        .put(
            &format!("/api/units/{unit_id}"),
            Some(&teacher),
            json!({ "unit_type": "poetry" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("單元類型必須是語言形式、文本讀寫或口語表達。"));

    // A question the core does not have.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit_id}/core/example?question_id=Q9"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("題號不正確。"));

    // Someone else's unit.
    let other_unit = app.create_unit(&other, "Unit Delta Reading").await;
    let (s, v) = app
        .get(
            &format!("/api/units/{other_unit}/core/example?question_id=Q1"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    // No example covers Q8, so there is nothing to show.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit_id}/core/example?question_id=Q8"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["example"].is_null(), "{v}");
}

#[tokio::test]
async fn views_record_the_version_focus_and_unit_type() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let teacher = app.teacher("T-EX-007", "general").await;
    let other = app.teacher("T-EX-008", "general").await;

    let csv = csv_text(&[
        "H-Q1,Unit Omega Speaking,New Headway 5 L2,口語表達,澄清立場,Q1,你希望學生學會什麼？,Omega Q1,研究版,",
        "H-Q2,Unit Omega Speaking,New Headway 5 L2,口語表達,澄清立場,Q2,為什麼要學這個重點？,Omega Q2,研究版,",
    ]);
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["inserted"], 2);

    let unit = app.create_unit(&teacher, "Unit Zeta Writing").await;

    // A draft with one focus, saved the way the AI call log tests save one.
    let (s, draft) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(&teacher),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": {
                "Q1": { "answer": "學生能用倒裝句描述兩個優點",
                        "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{draft}");
    let focus = draft["focuses"][0]["id"].as_i64().unwrap();

    // The one view row records the version shown, the question and the focus.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit}/core/example?question_id=Q1&focus_id={focus}"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let shown = v["example"]["id"].as_i64().unwrap();
    let rows = view_rows(&app.db, unit).await;
    assert_eq!(rows.len(), 1, "one view row per GET");
    assert_eq!(rows[0], (Some(focus), "Q1".to_string(), None, shown));

    // A focus of another teacher is not recorded.
    let other_unit = app.create_unit(&other, "Unit Zeta Writing").await;
    let (s, draft) = app
        .put(
            &format!("/api/units/{other_unit}/core/draft"),
            Some(&other),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": {
                "Q1": { "answer": "學生能用倒裝句描述兩個優點",
                        "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{draft}");
    let other_focus = draft["focuses"][0]["id"].as_i64().unwrap();
    let (s, v) = app
        .get(
            &format!("/api/units/{unit}/core/example?question_id=Q1&focus_id={other_focus}"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let rows = view_rows(&app.db, unit).await;
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter().any(|row| row.0.is_none() && row.3 == shown),
        "another teacher's focus is not recorded: {rows:?}"
    );

    // Picking the unit type logs one event, and the same type again logs nothing.
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}"),
            Some(&teacher),
            json!({ "unit_type": "oral" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        unit_type_events(&app.db, unit).await,
        vec![json!({ "unit_id": unit, "from": null, "to": "oral" })]
    );
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}"),
            Some(&teacher),
            json!({ "unit_type": "oral" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(unit_type_events(&app.db, unit).await.len(), 1);

    // The next view records the unit type.
    let (s, v) = app
        .get(
            &format!("/api/units/{unit}/core/example?question_id=Q1"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let rows = view_rows(&app.db, unit).await;
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter().any(|row| row.2.as_deref() == Some("oral")),
        "the view records the unit type: {rows:?}"
    );

    // An edit by the PI is a new version, and the next view records that version.
    let (s, v) = app
        .put(
            "/api/admin/core-examples/H-Q1",
            Some(&pi),
            json!({
                "code": "H-Q1",
                "source_unit": "Unit Omega Speaking",
                "textbook": "New Headway 5 L2",
                "unit_type": "oral",
                "big_idea": "澄清立場",
                "question_id": "Q1",
                "question_prompt": "你希望學生學會什麼？",
                "body": "Omega Q1 改過",
                "version_label": "研究版",
                "revised_on": null,
            }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 2);
    let version_two = v["id"].as_i64().unwrap();
    assert_ne!(version_two, shown, "an edit is a new row");

    let (s, v) = app
        .get(
            &format!("/api/units/{unit}/core/example?question_id=Q1"),
            Some(&teacher),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["example"]["id"], version_two);
    let rows = view_rows(&app.db, unit).await;
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter().any(|row| row.3 == version_two),
        "the view records the new version: {rows:?}"
    );
}

#[tokio::test]
async fn import_reads_excel_dates_and_lowercase_question_ids() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let csv = csv_text(&[
        "D-Q1,Unit Delta Speaking,New Headway 5 L2,口語表達,澄清立場,q1,你希望學生學會什麼？,範例文字,研究版,2026/12/6",
    ]);

    let (s, v) = app
        .post_csv(
            "/api/admin/core-examples/import?dry_run=true",
            Some(&pi),
            &csv,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["rows"], 1);

    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let example = listed(&v, "D-Q1").unwrap_or_else(|| panic!("D-Q1 is not listed"));
    assert_eq!(example["question_id"], "Q1");
    assert_eq!(example["revised_on"], "2026-12-06");
}

#[tokio::test]
async fn the_code_import_is_refused() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let csv = csv_text(&[
        "import,Unit Alpha Speaking,New Headway 5 L2,口語表達,澄清立場,Q1,你希望學生學會什麼？,範例文字,研究版,",
    ]);
    let (s, v) = app
        .post_csv("/api/admin/core-examples/import", Some(&pi), &csv)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("範例編號不能是 import。"));

    let written: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM core_examples WHERE code = 'import'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(written, 0, "a refused file writes nothing");
}
