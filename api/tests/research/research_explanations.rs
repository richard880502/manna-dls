//! 採用與說明 (#713; docs/api/worksheets.md「採用與說明」): who had an explanation to open, who
//! opened it, and what happened to the 大題 afterwards. The rows are written with SQL.
use std::io::{Cursor, Read};

use crate::common;

use axum::http::StatusCode;
use manna_api::auth::sha256_hex;
use serde_json::{json, Value};

use common::{err_message, TestApp};

const API: &str = "/api/research/explanations";
const OPENED: &str = "2026-12-10T08:00:00Z";

async fn insert(app: &TestApp, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&app.db)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

async fn sheet(app: &TestApp, teacher: i64, title: &str) -> i64 {
    insert(
        app,
        &format!(
            "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, title)
             VALUES ({teacher}, '{{}}', '{{}}', '{{}}', '{{}}', '{title}') RETURNING id"
        ),
    )
    .await
}

/// One version of a copy; `blocks` are (id, title, prompt of its one question).
async fn version(app: &TestApp, id: i64, no: i32, at: &str, blocks: &[(&str, &str, &str)]) {
    let blocks: Vec<Value> = blocks
        .iter()
        .map(|(id, title, prompt)| json!({"id": id, "title": title, "items": [{"prompt": prompt}]}))
        .collect();
    sqlx::query(
        "INSERT INTO worksheet_versions (worksheet_id, version_no, content, cause, created_at)
         VALUES ($1, $2, $3, CASE WHEN $2 = 1 THEN 'created' ELSE 'edit' END, $4::timestamptz)",
    )
    .bind(id)
    .bind(no)
    .bind(json!({ "blocks": blocks }))
    .bind(at.parse::<chrono::DateTime<chrono::Utc>>().unwrap())
    .execute(&app.db)
    .await
    .unwrap();
}

/// What the author shared: her answer about the whole worksheet and about two blocks, and a reply
/// of Manna. Returns the process version and the two items.
async fn process(app: &TestApp, source: i64) -> (i64, i64, i64) {
    let process = insert(
        app,
        &format!(
            "INSERT INTO community_process_versions (worksheet_id, version_no)
             VALUES ({source}, 1) RETURNING id"
        ),
    )
    .await;
    let mut items = Vec::new();
    for (position, own, label, parts) in [
        (
            1,
            true,
            "5. 學生可能怎麼想或誤解？",
            json!([
                {"block_id": null, "heading": null, "text": "Her reason for the sheet"},
                {"block_id": "b7", "heading": "B. Because of", "text": "Her reason for this part"},
                {"block_id": "b8", "heading": "C. Other", "text": "About another part"},
            ]),
        ),
        (
            2,
            false,
            "第 2 則｜Manna 的回應",
            json!([{"block_id": "b7", "heading": null, "text": "Reply of Manna"}]),
        ),
    ] {
        items.push(
            sqlx::query_scalar(
                "INSERT INTO community_process_items
                        (process_id, position, ref, kind, group_label, label, own, parts)
                 VALUES ($1, $2, 'ref:' || $2, $3, '單元想法｜因果', $4, $5, $6) RETURNING id",
            )
            .bind(process)
            .bind(position)
            .bind(if own { "core" } else { "chat" })
            .bind(label)
            .bind(own)
            .bind(parts)
            .fetch_one(&app.db)
            .await
            .unwrap(),
        );
    }
    (process, items[0], items[1])
}

/// `teacher` adopts block b7 of `source` as block b1 of a new copy, with what could be opened.
/// Returns the adoption and the copy.
async fn adopt(
    app: &TestApp,
    teacher: i64,
    source: i64,
    shared: Option<(i64, &[i64], bool)>,
) -> (i64, i64) {
    let copy = sheet(app, teacher, "Copy").await;
    version(
        app,
        copy,
        1,
        "2026-12-08T08:00:00Z",
        &[("b1", "Because of", "word bank"), ("b2", "Other", "one")],
    )
    .await;
    let (process, items, explained) = match shared {
        Some((process, items, explained)) => (Some(process), items, explained),
        None => (None, &[][..], false),
    };
    let id = sqlx::query_scalar(
        "INSERT INTO community_adoptions (teacher_id, copy_id, block_id, source_id, source_version_no,
                                          source_block_id, process_id, item_ids, explained)
         VALUES ($1, $2, 'b1', $3, 4, 'b7', $4, $5, $6) RETURNING id",
    )
    .bind(teacher)
    .bind(copy)
    .bind(source)
    .bind(process)
    .bind(items)
    .bind(explained)
    .fetch_one(&app.db)
    .await
    .unwrap();
    (id, copy)
}

async fn open(app: &TestApp, adoption: i64) {
    let done = sqlx::query(&format!(
        "UPDATE community_adoptions SET first_opened_at = '{OPENED}' WHERE id = {adoption}"
    ))
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(done.rows_affected(), 1);
}

async fn read(app: &TestApp, pi: &str, path: &str) -> Value {
    let (s, v) = app.get(&format!("{API}{path}"), Some(pi)).await;
    assert_eq!(s, StatusCode::OK, "{path}: {v}");
    v
}

fn ids(page: &Value) -> Vec<i64> {
    let items = page["items"].as_array().unwrap();
    items.iter().map(|i| i["id"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn the_open_rate_counts_only_adoptions_with_an_explanation() {
    let mut app = test_app!();
    let pi = app.pi_token().await;
    app.with_research_reader().await;
    let (_, author) = app.teacher_with_id("T-EX-A", "general").await;
    let (_, first) = app.teacher_with_id("T-EX-B", "general").await;
    let (_, second) = app.teacher_with_id("T-EX-C", "general").await;
    let source = sheet(&app, author, "Because of").await;
    let summary = |page: &Value| page["summary"].clone();

    let page = read(&app, &pi, "").await;
    assert_eq!(
        summary(&page),
        json!({"adoptions": 0, "none": 0, "unopened": 0, "opened": 0, "open_rate": null})
    );
    // Shared with nothing, or only with what is not her own words: nothing to open.
    let (process, own, reply) = process(&app, source).await;
    let (bare, _) = adopt(&app, first, source, None).await;
    let (replies, _) = adopt(&app, first, source, Some((process, &[reply], false))).await;
    let page = read(&app, &pi, "").await;
    assert_eq!(
        summary(&page),
        json!({"adoptions": 2, "none": 2, "unopened": 0, "opened": 0, "open_rate": null})
    );

    // Two teachers adopt the same 大題; one opening is hers alone.
    let shared = Some((process, &[own, reply][..], true));
    let (opened, copy) = adopt(&app, first, source, shared).await;
    let (unopened, _) = adopt(&app, second, source, shared).await;
    assert_eq!(read(&app, &pi, "").await["summary"]["open_rate"], 0.0);
    open(&app, opened).await;
    let page = read(&app, &pi, "").await;
    let counted = json!({"adoptions": 4, "none": 2, "unopened": 1, "opened": 1, "open_rate": 0.5});
    assert_eq!(summary(&page), counted);
    assert_eq!(ids(&page), [unopened, opened, replies, bare]);
    let row = &page["items"][1];
    assert_eq!(row["state"], "opened");
    assert_eq!(row["adopter_research_id"], "T-EX-B");
    assert_eq!(row["author_research_id"], "T-EX-A");
    assert_eq!(row["copy_id"], copy);
    assert_eq!(row["block_title"], "Because of");
    assert_eq!(row["source_title"], "Because of");
    assert_eq!(row["source_version_no"], 4);
    assert_eq!(row["process_version_no"], 1);
    assert_eq!(
        (&row["items_available"], &row["own_items_available"]),
        (&json!(2), &json!(1))
    );
    assert!(row["first_opened_at"]
        .as_str()
        .unwrap()
        .starts_with("2026-12-10T08:00"));
    assert_eq!(page["items"][0]["state"], "unopened");
    assert_eq!(page["items"][0]["first_opened_at"], Value::Null);

    // The numbers are over every row, whatever the page shows.
    let page = read(&app, &pi, "?state=none&limit=1").await;
    assert_eq!(ids(&page), [replies]);
    assert_eq!(page["next_offset"], 1);
    assert_eq!(summary(&page), counted);
    assert_eq!(ids(&read(&app, &pi, "?state=opened").await), [opened]);
    let (s, _) = app.get(&format!("{API}?state=read"), Some(&pi)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let scopes: Vec<Value> = sqlx::query_scalar(
        "SELECT scope FROM research_access_logs WHERE action = 'explanations' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(scopes.len(), 6);
    assert_eq!(scopes[4], json!({"state": "none", "offset": 0, "limit": 1}));
}

#[tokio::test]
async fn one_adoption_shows_the_later_edits_and_words_of_its_own_block() {
    let mut app = test_app!();
    let pi = app.pi_token().await;
    app.with_research_reader().await;
    let (_, author) = app.teacher_with_id("T-EX-A", "general").await;
    let (_, adopter) = app.teacher_with_id("T-EX-B", "general").await;
    let source = sheet(&app, author, "Because of").await;
    let (process, own, reply) = process(&app, source).await;
    let (id, copy) = adopt(&app, adopter, source, Some((process, &[own, reply], true))).await;
    version(
        &app,
        copy,
        2,
        "2026-12-09T08:00:00Z",
        &[("b1", "Because of", "no word bank"), ("b2", "Other", "one")],
    )
    .await;
    // Only the other block changed, then this one again.
    version(
        &app,
        copy,
        3,
        "2026-12-11T08:00:00Z",
        &[("b1", "Because of", "no word bank"), ("b2", "Other", "two")],
    )
    .await;
    version(
        &app,
        copy,
        4,
        "2026-12-12T08:00:00Z",
        &[("b1", "Because of", "hint card"), ("b2", "Other", "two")],
    )
    .await;
    version(
        &app,
        copy,
        5,
        "2026-12-13T08:00:00Z",
        &[("b2", "Other", "two")],
    )
    .await;

    for (block, note, at) in [
        ("b1", "Before I opened it", "2026-12-09T09:00:00Z"),
        (
            "b1",
            "Students still build the phrase",
            "2026-12-12T09:00:00Z",
        ),
        ("b2", "About the other part", "2026-12-12T10:00:00Z"),
        ("b1", " ", "2026-12-12T11:00:00Z"),
    ] {
        insert(
            &app,
            &format!(
                "INSERT INTO worksheet_comments (worksheet_id, teacher_id, block_id, field, note, created_at)
                 VALUES ({copy}, {adopter}, '{block}', 'block', '{note}', '{at}') RETURNING id"
            ),
        )
        .await;
    }
    let interaction = insert(
        &app,
        &format!(
            "INSERT INTO ai_interactions (teacher_id, worksheet_id, module, input_snapshot, provider, model, status)
             VALUES ({adopter}, {copy}, 'worksheet_block_revise', '{{}}', 'fake', 'fixture', 'shown') RETURNING id"
        ),
    )
    .await;
    for (origin, instruction) in [
        ("teacher", "Use a hint card"),
        ("compose_adapt", "Server text"),
    ] {
        insert(
            &app,
            &format!(
                "INSERT INTO worksheet_block_proposals (worksheet_id, teacher_id, block_id, base_version_no,
                        base_block, instruction, status, interaction_id, origin, created_at)
                 VALUES ({copy}, {adopter}, 'b1', 3, '{{}}', '{instruction}', 'accepted', {interaction},
                         '{origin}', '2026-12-12T07:00:00Z') RETURNING id"
            ),
        )
        .await;
    }
    // The server's own note on the decision is not what the teacher wrote.
    for (reason, note) in [
        ("NULL", "'學習單：採用逐區修改'"),
        ("'better_idea'", "'My class needs less help'"),
    ] {
        insert(
            &app,
            &format!(
                "INSERT INTO teacher_decisions (ai_interaction_id, teacher_id, decision, reason, reason_note, created_at)
                 VALUES ({interaction}, {adopter}, 'adopt', {reason}, {note}, '2026-12-12T08:30:00Z') RETURNING id"
            ),
        )
        .await;
    }
    insert(
        &app,
        &format!(
            "WITH s AS (INSERT INTO prep_sessions (teacher_id, title) VALUES ({adopter}, 'S') RETURNING id)
             INSERT INTO prep_turns (session_id, seq, kind, request, status, chat_worksheet_id, created_at)
             SELECT id, 1, 'chat', 'Make it shorter', 'done', {copy}, '2026-12-13T09:00:00Z' FROM s RETURNING id"
        ),
    )
    .await;

    // Never opened: nothing is before or after an opening.
    let row = read(&app, &pi, &format!("/{id}")).await;
    assert_eq!(row["reason_reuse"], "不適用");
    for list in ["edits", "words"] {
        let entries = row[list].as_array().unwrap();
        assert!(!entries.is_empty());
        assert!(
            entries.iter().all(|e| e["after_opening"].is_null()),
            "{row}"
        );
    }

    open(&app, id).await;
    let row = read(&app, &pi, &format!("/{id}")).await;
    assert_eq!(row["state"], "opened");
    // Opening alone never says that the reason was followed.
    assert_eq!(row["reason_reuse"], "待判讀");
    let texts: Vec<Vec<&str>> = row["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let parts = item["parts"].as_array().unwrap();
            parts.iter().map(|p| p["text"].as_str().unwrap()).collect()
        })
        .collect();
    assert_eq!(
        texts,
        [
            vec!["Her reason for the sheet", "Her reason for this part"],
            vec!["Reply of Manna"]
        ]
    );
    let prompt = |block: &Value| block["items"][0]["prompt"].clone();
    let edits: Vec<Value> = row["edits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            json!([
                e["version_no"],
                e["cause"],
                prompt(&e["before"]),
                prompt(&e["after"]),
                e["after_opening"],
                e["automatic"]
            ])
        })
        .collect();
    assert_eq!(
        json!(edits),
        json!([
            [2, "edit", "word bank", "no word bank", false, false],
            [4, "edit", "no word bank", "hint card", true, false],
            [5, "edit", "hint card", null, true, false],
        ])
    );
    let words: Vec<Value> = row["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            json!([
                w["source"],
                w["reason"],
                w["text"],
                w["whole_worksheet"],
                w["after_opening"]
            ])
        })
        .collect();
    assert_eq!(
        json!(words),
        json!([
            ["comment", null, "Before I opened it", false, false],
            ["block_request", null, "Use a hint card", false, true],
            [
                "decision",
                "better_idea",
                "My class needs less help",
                false,
                true
            ],
            [
                "comment",
                null,
                "Students still build the phrase",
                false,
                true
            ],
            ["chat", null, "Make it shorter", true, true],
        ])
    );

    let (s, _) = app.get(&format!("{API}/999999"), Some(&pi)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let logged: Vec<Value> = sqlx::query_scalar(
        "SELECT scope FROM research_access_logs WHERE action = 'explanation' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(logged, vec![json!({"adoption_id": id}); 2]);
}

/// The rows of a CSV export as JSON objects by column.
fn csv_rows(body: &[u8]) -> Vec<Value> {
    let mut reader = csv::Reader::from_reader(&body[3..]);
    let header = reader.headers().unwrap().clone();
    let row = |record: csv::StringRecord| {
        header
            .iter()
            .zip(record.iter())
            .map(|(key, value)| (key.to_string(), json!(value)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    reader.records().map(|r| row(r.unwrap())).collect()
}

#[tokio::test]
async fn the_export_follows_both_teachers_consent() {
    let mut app = test_app!();
    let pi = app.pi_token().await;
    app.with_research_reader().await;
    let (author_token, author) = app.teacher_with_id("T-EX-A", "general").await;
    let (quiet_token, quiet) = app.teacher_with_id("T-EX-Q", "general").await;
    let (yes, yes_id) = app.teacher_with_id("T-EX-B", "general").await;
    let (no, no_id) = app.teacher_with_id("T-EX-C", "general").await;
    let export = |query: &str| format!("{API}/export?{query}");

    let (s, v) = app.get(&export("format=csv"), Some(&pi)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let source = sheet(&app, author, "Because of").await;
    let (process_a, own_a, reply_a) = process(&app, source).await;
    let hidden = sheet(&app, quiet, "Quiet sheet").await;
    let (process_q, own_q, _) = process(&app, hidden).await;
    let (opened, copy) = adopt(
        &app,
        yes_id,
        source,
        Some((process_a, &[own_a, reply_a], true)),
    )
    .await;
    open(&app, opened).await;
    version(
        &app,
        copy,
        2,
        "2026-12-11T08:00:00Z",
        &[("b1", "Because of", "hint card")],
    )
    .await;
    let (withheld, _) = adopt(&app, yes_id, hidden, Some((process_q, &[own_q], true))).await;
    adopt(&app, no_id, source, Some((process_a, &[own_a], true))).await;

    // A statement is out and nobody has agreed yet.
    app.publish_statement(&pi, "研究說明").await;
    let (s, v) = app.get(&export("format=csv"), Some(&pi)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(
        err_message(&v),
        "接手教師都沒有同意把資料用於研究，或還沒有回答，所以不能匯出。"
    );
    app.research_consent(&author_token, 1, true).await;
    app.research_consent(&quiet_token, 1, false).await;
    app.research_consent(&yes, 1, true).await;
    app.research_consent(&no, 1, false).await;
    // The dashboard still shows everyone.
    assert_eq!(read(&app, &pi, "").await["summary"]["adoptions"], 3);

    let mut checksums = Vec::new();
    let raw = app.get_raw(&export("format=jsonl"), &pi).await;
    assert_eq!(raw.status, StatusCode::OK);
    assert_eq!(raw.header("x-content-sha256"), sha256_hex(&raw.body));
    checksums.push(sha256_hex(&raw.body));
    let text = String::from_utf8(raw.body).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[0]["export"]["exported_by"], "PI-001");
    assert_eq!(lines.len(), 3);
    let row = &lines[1];
    assert_eq!(row["id"], opened);
    assert_eq!(row["state_label"], "已開啟");
    assert_eq!(row["reason_reuse"], "待判讀");
    assert_eq!(row["author_withheld"], false);
    assert_eq!(row["source_id"], source);
    assert_eq!(row["consent_version"], 1);
    assert_eq!(row["own_items"].as_array().unwrap().len(), 1);
    assert_eq!(row["other_items"][0]["parts"][0]["text"], "Reply of Manna");
    assert_eq!(row["edits"][0]["after"]["items"][0]["prompt"], "hint card");
    // The author did not agree: the row stays without who she is and what she wrote.
    let row = &lines[2];
    assert_eq!(row["id"], withheld);
    assert_eq!(row["author_withheld"], true);
    assert_eq!(row["state"], "unopened");
    assert_eq!(row["reason_reuse"], "不適用");
    assert_eq!(row["own_items_available"], 1);
    for key in [
        "author_research_id",
        "source_id",
        "source_block_id",
        "source_title",
    ] {
        assert!(row[key].is_null(), "{key}: {row}");
    }
    assert_eq!(row["own_items"], json!([]));
    assert!(!row.to_string().contains("Her reason"));
    for hidden in ["T-EX-C", "T-EX-Q", "Quiet sheet", "author_id", "adopter_id"] {
        assert!(!text.contains(hidden), "{hidden}");
    }

    let raw = app.get_raw(&export("format=csv&limit=1"), &pi).await;
    assert_eq!(raw.header("x-next-offset"), "1");
    checksums.push(sha256_hex(&raw.body));
    let rows = csv_rows(&raw.body);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["adopter_research_id"], "T-EX-B");
    let own = rows[0]["own_items"].as_str().unwrap();
    assert!(own.contains("5. 學生可能怎麼想或誤解？") && own.contains("Her reason for this part"));
    assert!(!own.contains("About another part"));
    assert!(rows[0]["edits"]
        .as_str()
        .unwrap()
        .starts_with("第 2 版｜edit｜"));
    assert!(rows[0]["edits"].as_str().unwrap().ends_with("｜開啟說明後"));
    let raw = app.get_raw(&export("format=csv&offset=1"), &pi).await;
    checksums.push(sha256_hex(&raw.body));
    let rows = csv_rows(&raw.body);
    assert_eq!(rows[0]["author_withheld"], "true");
    assert_eq!(
        (&rows[0]["source_id"], &rows[0]["own_items"]),
        (&json!(""), &json!(""))
    );

    let raw = app.get_raw(&export("format=xlsx"), &pi).await;
    checksums.push(sha256_hex(&raw.body));
    let mut cells = String::new();
    zip::ZipArchive::new(Cursor::new(&raw.body))
        .unwrap()
        .by_name("xl/worksheets/sheet1.xml")
        .unwrap()
        .read_to_string(&mut cells)
        .unwrap();
    assert!(cells.contains("T-EX-B") && cells.contains("Her reason for this part"));
    assert!(!cells.contains("T-EX-Q") && !cells.contains("T-EX-C"));

    // Every file is logged with its checksum; the refused ones are not.
    let logs: Vec<(String, i32, String, Option<i64>)> = sqlx::query_as(
        "SELECT format, row_count, sha256, worksheet_id FROM research_export_logs
          WHERE subject = 'explanations' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    let expected: Vec<_> = [("jsonl", 2), ("csv", 1), ("csv", 1), ("xlsx", 2)]
        .into_iter()
        .zip(checksums)
        .map(|((format, rows), sum)| (format.to_string(), rows, sum, None))
        .collect();
    assert_eq!(logs, expected);
}
