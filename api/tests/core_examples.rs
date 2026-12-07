//! CoRe example library (#286): the back office and the example a teacher sees.

#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::err_message;

/// The ten CSV headers, in the order the research team writes them.
const HEADERS: &str = "範例編號,出處單元,教材,單元類型,可以遷移到新情境的重要概念,題號,題目,範例文字,版本,修改日期\n";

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

#[tokio::test]
async fn admin_examples_need_the_pi() {
    let app = test_app!();
    let teacher = app.teacher("T-EX-001", "general").await;
    let (s, v) = app
        .get("/api/admin/core-examples", Some(&teacher))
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

    let written: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM core_examples WHERE code IN ('BAD-Q1', 'OK-Q1')",
    )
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

    // The code cannot change.
    let mut renamed = changed.clone();
    renamed["code"] = json!("B-Q4");
    let (s, v) = app
        .put("/api/admin/core-examples/B-Q3", Some(&pi), renamed)
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("範例編號不能修改。"));

    let (s, v) = app
        .delete("/api/admin/core-examples/B-Q3", Some(&pi))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true);

    let (s, v) = app.get("/api/admin/core-examples", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(listed(&v, "B-Q3").is_none(), "a retired example is not listed");

    let (s, v) = app
        .delete("/api/admin/core-examples/B-Q3", Some(&pi))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(err_message(&v).contains("找不到這則範例。"));

    // A retired code can be added again, and its version follows the retired one.
    let (s, v) = app
        .post("/api/admin/core-examples", Some(&pi), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["version"], 3);

    // An import of a retired code continues its versions too.
    let (s, v) = app
        .delete("/api/admin/core-examples/B-Q3", Some(&pi))
        .await;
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
    assert_eq!(listed(&v, "B-Q3").unwrap()["version"], 4);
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
    assert_ne!(
        v["example"]["source_unit"],
        "Unit Gamma Reading",
        "{v}"
    );

    let (s, v) = app
        .put(
            &format!("/api/units/{unit_id}"),
            Some(&teacher),
            json!({ "unit_type": "text_literacy" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let unit_type: Option<String> =
        sqlx::query_scalar("SELECT unit_type FROM units WHERE id = $1")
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
    assert!(
        views_of(&app.db, teacher_id, unit_id, shown).await >= 1,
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
    assert!(
        views_of(&app.db, teacher_id, unit_id, shown).await >= 1,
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
