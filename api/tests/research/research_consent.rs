//! Research exports follow each teacher's 研究同意 (docs/API.md「學習單製作歷程（研究儀表板）」):
//! only teachers who agreed are in the files, and looking at the dashboard stays as it was.
use std::io::{Cursor, Read};

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::{err_message, RawResponse, TestApp};

const PENDING: &str = "這位老師還沒有回答是否同意研究使用，所以不能匯出。";
const DECLINED: &str = "這位老師沒有同意把資料用於研究，所以不能匯出。";

/// A teacher with one worksheet that has a history and one written CoRe cell.
struct Author {
    token: String,
    id: i64,
    sheet: i64,
}

async fn author(app: &TestApp, research_id: &str) -> Author {
    let (token, id) = app.teacher_with_id(research_id, "general").await;
    let sheet = app.create_worksheet(&token, json!({})).await;
    sqlx::query(
        "INSERT INTO usage_logs (teacher_id, worksheet_id, event) VALUES ($1, $2, 'worksheet_exported')",
    )
    .bind(id)
    .bind(sheet)
    .execute(&app.db)
    .await
    .unwrap();
    let unit = app.create_unit(&token, "植物的光合作用").await;
    app.save_focus(&token, unit, "光合作用", &[("Q1", "先讓學生分享經驗。")])
        .await;
    Author { token, id, sheet }
}

fn downloads(author: &Author) -> Vec<String> {
    let sheet = format!("/api/research/worksheets/{}/export", author.sheet);
    let core = format!("/api/research/teachers/{}/core-export", author.id);
    vec![
        format!("{sheet}?format=csv"),
        format!("{sheet}?format=xlsx"),
        format!("{sheet}?format=jsonl"),
        format!("{core}?format=csv"),
        format!("{core}?format=jsonl"),
    ]
}

/// Logs a picture of one scope, as the browser does before it saves the file.
async fn picture(app: &TestApp, pi: &str, scope: &str, id: Option<i64>) -> (StatusCode, Value) {
    let mut body = json!({
        "scope": scope, "format": "svg", "sha256": "ab".repeat(32), "nodes": 1, "edges": 0
    });
    if let Some(id) = id {
        body["id"] = json!(id);
    }
    app.post("/api/research/graph/exports", Some(pi), body)
        .await
}

async fn logged_exports(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM research_export_logs")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

/// Every export of this teacher is refused with `message`, and none is logged as made.
async fn assert_refused(app: &TestApp, pi: &str, author: &Author, message: &str) {
    let before = logged_exports(app).await;
    for path in downloads(author) {
        let (s, v) = app.get(&path, Some(pi)).await;
        assert_eq!(s, StatusCode::CONFLICT, "{path}: {v}");
        assert_eq!(err_message(&v), message, "{path}");
    }
    for (scope, id) in [("teacher", author.id), ("worksheet", author.sheet)] {
        let (s, v) = picture(app, pi, scope, Some(id)).await;
        assert_eq!(s, StatusCode::CONFLICT, "{scope}: {v}");
        assert_eq!(err_message(&v), message, "{scope}");
    }
    assert_eq!(logged_exports(app).await, before);
}

fn last_two(raw: &RawResponse) -> (Vec<String>, Vec<Vec<String>>) {
    let mut reader = csv::Reader::from_reader(&raw.body[3..]);
    let ends = |record: &csv::StringRecord| -> Vec<String> {
        record
            .iter()
            .skip(record.len() - 2)
            .map(str::to_owned)
            .collect()
    };
    let header = ends(reader.headers().unwrap());
    let rows = reader.records().map(|r| ends(&r.unwrap())).collect();
    (header, rows)
}

/// Every export of this teacher works and carries the decision it rests on.
async fn assert_exported(app: &TestApp, pi: &str, author: &Author, version: Option<i64>) {
    let (_, row) = app
        .get(&format!("/api/research/teachers/{}", author.id), Some(pi))
        .await;
    assert_eq!(row["consent_version"], json!(version));
    let decided = |text: &str| match row["consent_at"].as_str() {
        None => text.is_empty(),
        Some(at) => {
            let parse = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap();
            parse(text) == parse(at)
        }
    };
    let version_text = version.map(|v| v.to_string()).unwrap_or_default();
    for path in downloads(author) {
        let raw = app.get_raw(&path, pi).await;
        assert_eq!(raw.status, StatusCode::OK, "{path}");
        if path.ends_with("csv") {
            let (header, rows) = last_two(&raw);
            assert_eq!(header, ["consent_version", "consent_at"], "{path}");
            assert!(!rows.is_empty(), "{path}");
            for row in rows {
                assert_eq!(row[0], version_text, "{path}");
                assert!(decided(&row[1]), "{path}: {row:?}");
            }
        } else if path.ends_with("jsonl") {
            let text = String::from_utf8(raw.body).unwrap();
            let meta: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
            assert_eq!(meta["export"]["consent_version"], json!(version), "{path}");
            let at = meta["export"]["consent_at"].as_str().unwrap_or_default();
            assert!(decided(at), "{path}: {meta}");
        } else {
            let mut sheet = String::new();
            zip::ZipArchive::new(Cursor::new(&raw.body))
                .unwrap()
                .by_name("xl/worksheets/sheet1.xml")
                .unwrap()
                .read_to_string(&mut sheet)
                .unwrap();
            assert!(sheet.contains(">consent_version<"), "{path}");
            assert!(sheet.contains(">consent_at<"), "{path}");
        }
    }
    for (scope, id) in [("teacher", author.id), ("worksheet", author.sheet)] {
        let (s, v) = picture(app, pi, scope, Some(id)).await;
        assert_eq!(s, StatusCode::CREATED, "{scope}: {v}");
    }
}

/// What the dashboard says about her: her row's state, and `exportable` wherever it is given.
async fn assert_shown(app: &TestApp, pi: &str, author: &Author, consent: &str, exportable: bool) {
    let get = |path: String| async move {
        let (s, v) = app.get(&path, Some(pi)).await;
        assert_eq!(s, StatusCode::OK, "{path}: {v}");
        v
    };
    let row = get(format!("/api/research/teachers/{}", author.id)).await;
    assert_eq!(row["consent"], consent);
    assert_eq!(row["exportable"], exportable);
    let sheet = get(format!("/api/research/worksheets/{}", author.sheet)).await;
    assert_eq!(sheet["exportable"], exportable);
    // Looking is the same whatever she answered.
    let history = get(format!(
        "/api/research/worksheets/{}/timeline",
        author.sheet
    ))
    .await;
    assert!(!history["items"].as_array().unwrap().is_empty());
    let graph = get("/api/research/graph".into()).await;
    let nodes = graph["nodes"].as_array().unwrap();
    let hers: Vec<&Value> = nodes
        .iter()
        .filter(|n| n["teacher_id"] == author.id)
        .collect();
    assert!(hers.len() >= 3, "{graph}");
    assert!(
        hers.iter().all(|n| n["exportable"] == exportable),
        "{graph}"
    );
    let nobodys: Vec<&Value> = nodes.iter().filter(|n| n["teacher_id"].is_null()).collect();
    assert!(!nobodys.is_empty(), "{graph}");
    assert!(nobodys.iter().all(|n| n["exportable"] == true), "{graph}");
}

#[tokio::test]
async fn exports_follow_each_teachers_newest_answer() {
    let mut app = test_app!();
    let pi = app.pi_token().await;
    app.with_research_reader().await;
    let author_a = author(&app, "T-RC-A").await;
    let author_b = author(&app, "T-RC-B").await;
    // A platform material in use: a point of the graph without a teacher.
    sqlx::query(
        "WITH m AS (
           INSERT INTO materials (teacher_id, kind, origin, text_status, scope, title)
           VALUES ($1, 'text', 'paste', 'ready', 'platform', 'Platform text') RETURNING id)
         INSERT INTO material_links (material_id, target_kind, target_id)
         SELECT id, 'worksheet', $2 FROM m",
    )
    .bind(author_a.id)
    .bind(author_a.sheet)
    .execute(&app.db)
    .await
    .unwrap();

    // Nothing published: nobody could have been asked, so exports are as they were.
    assert_shown(&app, &pi, &author_a, "pending", true).await;
    assert_exported(&app, &pi, &author_a, None).await;

    // Published: no answer, no export.
    app.publish_statement(&pi, "研究說明").await;
    assert_shown(&app, &pi, &author_a, "pending", false).await;
    assert_refused(&app, &pi, &author_a, PENDING).await;
    let (s, v) = picture(&app, &pi, "all", None).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");

    // One teacher's answer is hers alone.
    app.research_consent(&author_a.token, 1, true).await;
    app.research_consent(&author_b.token, 1, false).await;
    assert_shown(&app, &pi, &author_a, "agreed", true).await;
    assert_exported(&app, &pi, &author_a, Some(1)).await;
    assert_shown(&app, &pi, &author_b, "declined", false).await;
    assert_refused(&app, &pi, &author_b, DECLINED).await;

    // Withdrawing stops the next export; a new version changes nobody's answer.
    app.publish_statement(&pi, "研究說明第二版").await;
    assert_exported(&app, &pi, &author_a, Some(1)).await;
    app.research_consent(&author_a.token, 2, false).await;
    assert_refused(&app, &pi, &author_a, DECLINED).await;
    app.research_consent(&author_a.token, 2, true).await;
    assert_exported(&app, &pi, &author_a, Some(2)).await;

    // Missing records are still 404.
    for path in [
        "/api/research/worksheets/999999/export?format=csv",
        "/api/research/teachers/999999/core-export?format=csv",
    ] {
        assert_eq!(
            app.get(path, Some(&pi)).await.0,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}

/// One rated result of a new session of `teacher` on `model`.
async fn rated_result(app: &TestApp, round: i64, model: i64, teacher: i64, comment: &str) {
    let session: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'S') RETURNING id",
    )
    .bind(teacher)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(session)
    .bind(round)
    .bind(model)
    .bind(teacher)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "WITH turn AS (
           INSERT INTO prep_turns (session_id, seq, kind, request, status, finished_at, blind_model_id)
           VALUES ($1, 1, 'worksheet', 'r', 'done', now(), $2) RETURNING id)
         INSERT INTO prep_turn_ratings (turn_id, teacher_id, score, reasons, comment, shown_at, rated_at)
         SELECT id, $3, 5, '{}', $4, now(), now() FROM turn",
    )
    .bind(session)
    .bind(model)
    .bind(teacher)
    .bind(comment)
    .execute(&app.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn the_blind_csv_leaves_out_teachers_who_have_not_agreed() {
    let mut app = test_app!();
    let pi = app.pi_token().await;
    app.with_research_reader().await;
    let (round, model, _) = crate::research_blind::round_with_two_models(&app).await;
    let (yes, yes_id) = app.teacher_with_id("T-RC-YES", "general").await;
    let (no, no_id) = app.teacher_with_id("T-RC-NO", "general").await;
    let (_, later_id) = app.teacher_with_id("T-RC-LATER", "vocational").await;
    let pi_id = common::db::teacher_id(&app.db, "PI-001").await;
    for (id, comment) in [
        (yes_id, "yes-comment"),
        (no_id, "no-comment"),
        (later_id, "later-comment"),
        (pi_id, "pi-comment"),
    ] {
        rated_result(&app, round, model, id, comment).await;
    }

    let base = format!("/api/research/blind/rounds/{round}");
    // (rows compared, rows left out of the CSV, research ids in the CSV)
    let read = |filters: &'static str| {
        let (app, pi, base) = (&app, &pi, &base);
        async move {
            let (s, v) = app.get(&format!("{base}?{filters}"), Some(pi)).await;
            assert_eq!(s, StatusCode::OK, "{v}");
            let raw = app
                .get_raw(&format!("{base}/export?comments=true&{filters}"), pi)
                .await;
            assert_eq!(raw.status, StatusCode::OK);
            let mut reader = csv::Reader::from_reader(&raw.body[3..]);
            let header = reader.headers().unwrap().clone();
            let tail: Vec<&str> = header.iter().skip(header.len() - 3).collect();
            assert_eq!(tail, ["consent_version", "consent_at", "comment"]);
            let mut ids: Vec<String> = reader
                .records()
                .map(|r| r.unwrap()[2].to_string())
                .collect();
            ids.sort();
            (
                v["models"][0]["results"].as_i64().unwrap(),
                v["not_exported"].as_i64().unwrap(),
                ids,
            )
        }
    };
    let ids = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();

    // Nothing published: every counted row, as before.
    assert_eq!(
        read("").await,
        (3, 0, ids(&["T-RC-LATER", "T-RC-NO", "T-RC-YES"]))
    );

    app.publish_statement(&pi, "研究說明").await;
    app.research_consent(&yes, 1, true).await;
    app.research_consent(&no, 1, false).await;
    // The comparison itself still counts everyone.
    assert_eq!(read("").await, (3, 2, ids(&["T-RC-YES"])));
    assert_eq!(read("school_track=vocational").await, (1, 1, ids(&[])));
    assert_eq!(read("include_staff=true").await, (4, 3, ids(&["T-RC-YES"])));

    let raw = app
        .get_raw(&format!("{base}/export?comments=true"), &pi)
        .await;
    let text = String::from_utf8(raw.body).unwrap();
    assert!(text.contains("yes-comment"));
    assert!(!text.contains("no-comment") && !text.contains("later-comment"));

    app.research_consent(&yes, 1, false).await;
    assert_eq!(read("").await, (3, 3, ids(&[])));
}
