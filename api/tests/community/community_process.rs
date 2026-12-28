//! 分享學習單時可選教師歷程 (issue #713): what an author can tick, what a copy may open beside each
//! block, and how the first opening is kept.
use crate::common;
use crate::community_compose::{composed, edit, hide, make};

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use common::community::{share, simple_worksheet, switch, unshare};
use common::core::filled;
use common::db::{count, usage, wait_for_lock};
use common::{err_message, TestApp};

const NOT_SHARED: &str = "原作者已經不再分享這段說明。";
const Q1: &str = "看得出一件事為什麼發生";
const Q5: &str = "以為先發生的事就是原因";
const ASKED: &str = "多放一題要學生說明理由的題目";

// ---------------------------------------------------------------- helpers

/// Links the worksheet to a lesson of a new unit whose 單元想法 has two answers. Returns
/// (unit, focus, lesson).
async fn with_core(app: &TestApp, t: &str, worksheet: i64) -> (i64, i64, i64) {
    let unit = app.create_unit(t, "雨傘架").await;
    let focus = app
        .save_focus(t, unit, "找出原因", &[("Q1", Q1), ("Q5", Q5)])
        .await;
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/complete"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let lesson = app.create_lesson(t, unit, "第 1 節").await;
    sqlx::query("UPDATE worksheets SET lesson_id = $2 WHERE id = $1")
        .bind(worksheet)
        .bind(lesson)
        .execute(&app.db)
        .await
        .unwrap();
    (unit, focus, lesson)
}

async fn candidates(app: &TestApp, t: &str, id: i64) -> Vec<Value> {
    let (s, v) = app
        .get(&format!("/api/worksheets/{id}/share/process"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["items"].as_array().unwrap().clone()
}

/// The candidate `reference`, which must be there.
fn item<'a>(all: &'a [Value], reference: &str) -> &'a Value {
    all.iter()
        .find(|i| i["ref"] == reference)
        .unwrap_or_else(|| panic!("no {reference} in {all:#?}"))
}

fn refs(all: &[Value], keep: impl Fn(&Value) -> bool) -> Vec<String> {
    all.iter()
        .filter(|i| keep(i))
        .map(|i| i["ref"].as_str().unwrap().to_string())
        .collect()
}

/// Every text of the items, in order.
fn texts(items: &Value) -> Vec<&str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|i| i["parts"].as_array().unwrap())
        .map(|p| p["text"].as_str().unwrap())
        .collect()
}

async fn put_process(
    app: &TestApp,
    t: &str,
    id: i64,
    refs: &[impl AsRef<str>],
) -> (StatusCode, Value) {
    let refs: Vec<&str> = refs.iter().map(AsRef::as_ref).collect();
    app.put(
        &format!("/api/worksheets/{id}/share"),
        Some(t),
        json!({"shared": true, "name": "anonymous", "process": refs}),
    )
    .await
}

async fn share_process(app: &TestApp, t: &str, id: i64, refs: &[impl AsRef<str>]) {
    let (s, v) = put_process(app, t, id, refs).await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn remix(app: &TestApp, t: &str, id: i64) -> i64 {
    let (s, v) = app
        .post(
            &format!("/api/community/worksheets/{id}/remix"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["worksheet_id"].as_i64().unwrap()
}

async fn explanation(app: &TestApp, t: &str, copy: i64, block: &str) -> (StatusCode, Value) {
    app.get(
        &format!("/api/worksheets/{copy}/blocks/{block}/explanation"),
        Some(t),
    )
    .await
}

/// The items one block can open (200).
async fn read(app: &TestApp, t: &str, copy: i64, block: &str) -> Value {
    let (s, v) = explanation(app, t, copy, block).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["items"].clone()
}

async fn opened(app: &TestApp, t: &str, copy: i64, block: &str) -> (StatusCode, Value) {
    app.post(
        &format!("/api/worksheets/{copy}/blocks/{block}/explanation/opened"),
        Some(t),
        json!({}),
    )
    .await
}

/// Nothing can be read or opened about this block, asked for directly.
async fn assert_closed(app: &TestApp, t: &str, copy: i64, block: &str) {
    for (s, v) in [
        explanation(app, t, copy, block).await,
        opened(app, t, copy, block).await,
    ] {
        assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
        assert_eq!(err_message(&v), NOT_SHARED);
    }
    let state = app.worksheet(t, copy).await;
    assert!(
        !state["explanations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["block_id"] == block),
        "{}",
        state["explanations"]
    );
}

#[derive(Debug, sqlx::FromRow)]
struct Adoption {
    block_id: String,
    source_id: i64,
    source_block_id: String,
    source_version_no: i32,
    process_id: Option<i64>,
    item_ids: Vec<i64>,
    explained: bool,
    first_opened_at: Option<DateTime<Utc>>,
}

async fn adoptions(app: &TestApp, copy: i64) -> Vec<Adoption> {
    sqlx::query_as("SELECT * FROM community_adoptions WHERE copy_id = $1 ORDER BY id")
        .bind(copy)
        .fetch_all(&app.db)
        .await
        .unwrap()
}

async fn latest_version(app: &TestApp, id: i64) -> i32 {
    sqlx::query_scalar("SELECT MAX(version_no) FROM worksheet_versions WHERE worksheet_id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

/// Asks Manna to change one block and accepts it; returns the proposal's id.
async fn revise(app: &TestApp, t: &str, id: i64, block: &str, instruction: &str) -> i64 {
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block}/revise"),
            Some(t),
            json!({ "instruction": instruction }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let proposal = v["id"].as_i64().unwrap();
    let path = format!("/api/worksheets/{id}/proposals/{proposal}");
    app.poll_until(&path, t, |v| v["status"] != "running", "block proposal")
        .await;
    let (s, v) = app
        .post(&format!("{path}/accept"), Some(t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    proposal
}

// ---------------------------------------------------------------- adopting

#[tokio::test]
async fn a_worksheet_shared_alone_has_nothing_to_open() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A1", "general").await;
    let reader = app.teacher("T-PR-B1", "general").await;
    let id = simple_worksheet(&app, &author, "Umbrellas").await;
    share(&app, &author, id, "anonymous", true).await;
    // Nothing ticked is nothing to write down.
    share_process(&app, &author, id, &[] as &[&str]).await;
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM community_process_versions").await,
        0
    );

    let copy = remix(&app, &reader, id).await;
    let state = app.worksheet(&reader, copy).await;
    let source_version = latest_version(&app, id).await;
    assert_eq!(state["remixed_from"]["version_no"], source_version);
    assert_eq!(state["explanations"], json!([]));
    let rows = adoptions(&app, copy).await;
    let enabled: Vec<&str> = state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["enabled"] == true)
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert!(!enabled.is_empty());
    let got: Vec<&str> = rows.iter().map(|r| r.block_id.as_str()).collect();
    assert_eq!(got, enabled);
    for r in &rows {
        assert_eq!((r.source_id, &r.source_block_id), (id, &r.block_id));
        assert_eq!(r.source_version_no, source_version);
        assert_eq!((r.process_id, r.explained), (None, false), "{r:?}");
        assert!(r.item_ids.is_empty() && r.first_opened_at.is_none());
    }
    assert_closed(&app, &reader, copy, "r1b1").await;
}

#[tokio::test]
async fn each_teacher_has_a_row_of_their_own() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A2", "general").await;
    let id = app.session_with_worksheet(&author).await;
    let session = app.worksheet(&author, id).await["prep_session_id"]
        .as_i64()
        .unwrap();
    app.add_turn(
        &author,
        session,
        json!({ "kind": "chat", "request": ASKED }),
    )
    .await;
    with_core(&app, &author, id).await;
    let all = candidates(&app, &author, id).await;
    share_process(&app, &author, id, &refs(&all, |_| true)).await;
    let logged = usage(&app, "community_share").await;
    assert_eq!(logged[0]["process"], all.len());

    let one = app.teacher("T-PR-B2", "general").await;
    let two = app.teacher("T-PR-C2", "general").await;
    let first = remix(&app, &one, id).await;
    let second = remix(&app, &two, id).await;

    // Reading the worksheet or the explanation is not opening it.
    let state = app.worksheet(&one, first).await;
    let listed = state["explanations"].as_array().unwrap();
    assert_eq!(listed.len(), adoptions(&app, first).await.len());
    assert!(listed.iter().all(|e| e["own"] == true), "{listed:?}");
    let (s, v) = explanation(&app, &one, first, "r1b1").await;
    assert_eq!((s, &v["own"]), (StatusCode::OK, &json!(true)), "{v}");
    let shown = texts(&v["items"]);
    for text in [Q1, Q5, ASKED] {
        assert!(shown.contains(&text), "{text} not in {shown:?}");
    }
    for copy in [first, second] {
        for r in adoptions(&app, copy).await {
            assert!(r.explained && r.first_opened_at.is_none(), "{r:?}");
        }
    }

    let (s, v) = opened(&app, &one, first, "r1b1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    for r in adoptions(&app, first).await {
        assert_eq!(r.first_opened_at.is_some(), r.block_id == "r1b1", "{r:?}");
    }
    for r in adoptions(&app, second).await {
        assert_eq!(r.first_opened_at, None, "{r:?}");
    }

    // Another teacher's copy is not found, whatever is shared about it.
    for (s, v) in [
        explanation(&app, &two, first, "r1b1").await,
        opened(&app, &two, first, "r1b1").await,
        explanation(&app, &author, first, "r1b1").await,
    ] {
        assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
        assert_eq!(err_message(&v), "找不到這份學習單。");
    }

    // The author's words are not in the copy, and sharing the copy shares none of them.
    assert!(!state["content"].to_string().contains(Q1));
    share(&app, &one, first, "anonymous", true).await;
    let third = remix(&app, &two, first).await;
    for r in adoptions(&app, third).await {
        assert_eq!((r.source_id, r.explained), (first, false), "{r:?}");
    }
    assert_closed(&app, &two, third, "r1b1").await;

    // A block taken out of the copy is not listed any more.
    edit(&app, &one, first, |c| {
        c["blocks"]
            .as_array_mut()
            .unwrap()
            .retain(|b| b["id"] != "r1b1")
    })
    .await;
    let state = app.worksheet(&one, first).await;
    let listed = state["explanations"].as_array().unwrap();
    assert!(!listed.is_empty());
    assert!(listed.iter().all(|e| e["block_id"] != "r1b1"), "{listed:?}");
}

#[tokio::test]
async fn the_first_opening_stays() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A3", "general").await;
    let reader = app.teacher("T-PR-B3", "general").await;
    let id = simple_worksheet(&app, &author, "Umbrellas").await;
    let (_, focus, _) = with_core(&app, &author, id).await;
    share_process(&app, &author, id, &[format!("core:{focus}:Q1")]).await;
    let copy = remix(&app, &reader, id).await;

    let (s, v) = opened(&app, &reader, copy, "r1b1").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, again) = opened(&app, &reader, copy, "r1b1").await;
    assert_eq!((s, &again), (StatusCode::OK, &v));

    // Days later it still answers the first time.
    let long_ago: DateTime<Utc> = sqlx::query_scalar(
        "UPDATE community_adoptions SET first_opened_at = first_opened_at - interval '3 days'
          WHERE copy_id = $1 AND block_id = 'r1b1' RETURNING first_opened_at",
    )
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let (s, later) = opened(&app, &reader, copy, "r1b1").await;
    assert_eq!(
        (s, &later["first_opened_at"]),
        (StatusCode::OK, &json!(long_ago))
    );

    let adoption: i64 = sqlx::query_scalar(
        "SELECT id FROM community_adoptions WHERE copy_id = $1 AND block_id = 'r1b1'",
    )
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(
        usage(&app, "community_explanation_opened").await,
        [json!({"worksheet_id": copy, "block_id": "r1b1", "adoption_id": adoption})]
    );
}

#[tokio::test]
async fn a_copy_keeps_what_was_shared_when_it_was_made() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A4", "general").await;
    let reader = app.teacher("T-PR-B4", "general").await;
    let later = app.teacher("T-PR-C4", "general").await;
    let id = simple_worksheet(&app, &author, "Umbrellas").await;
    let (unit, focus, _) = with_core(&app, &author, id).await;
    let (one, five) = (format!("core:{focus}:Q1"), format!("core:{focus}:Q5"));
    share_process(&app, &author, id, &[&one, &five]).await;
    let old = remix(&app, &reader, id).await;
    let version = latest_version(&app, id).await;

    // The author changes an answer: nothing is shared again until the share is saved.
    let changed = "說得出原因和結果的差別";
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(&author),
            json!({ "focuses": [{ "id": focus, "position": 1, "big_idea": "找出原因",
                                  "responses": { "Q1": filled(changed) } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    edit(&app, &author, id, |c| {
        c["blocks"][0]["title"] = json!("Look first")
    })
    .await;
    let all = candidates(&app, &author, id).await;
    assert_eq!(item(&all, &one)["parts"][0]["text"], changed);
    assert_eq!(item(&all, &one)["shared"], true);

    // Without `process` the choice stays; the same choice again writes no version, the changed
    // text one.
    let versions = "SELECT COUNT(*) FROM community_process_versions";
    share(&app, &author, id, "anonymous", true).await;
    assert_eq!(count(&app, versions).await, 1);
    assert_eq!(usage(&app, "community_share").await[1]["process"], 2);
    share_process(&app, &author, id, &[&one, &five]).await;
    share_process(&app, &author, id, &[&five, &one, &one]).await;
    assert_eq!(count(&app, versions).await, 2);

    let new = remix(&app, &later, id).await;
    assert_eq!(texts(&read(&app, &reader, old, "r1b1").await), [Q1, Q5]);
    assert_eq!(texts(&read(&app, &later, new, "r1b1").await), [changed, Q5]);
    let state = app.worksheet(&reader, old).await;
    assert_eq!(state["remixed_from"]["version_no"], version);
    let state = app.worksheet(&later, new).await;
    assert_eq!(state["remixed_from"]["version_no"], version + 1);

    // One item unticked: exactly that one is gone, for the earlier copy too.
    share_process(&app, &author, id, &[&five]).await;
    assert_eq!(texts(&read(&app, &reader, old, "r1b1").await), [Q5]);
    assert_eq!(texts(&read(&app, &later, new, "r1b1").await), [Q5]);

    // Every way the worksheet leaves the wall closes it; the rows stay.
    unshare(&app, &author, id).await;
    assert_closed(&app, &reader, old, "r1b1").await;
    share_process(&app, &author, id, &[&five]).await;
    assert_eq!(texts(&read(&app, &reader, old, "r1b1").await), [Q5]);
    hide(&app, id, true).await;
    assert_closed(&app, &reader, old, "r1b1").await;
    hide(&app, id, false).await;
    switch(&app, false).await;
    assert_closed(&app, &reader, old, "r1b1").await;
    let (s, _) = app
        .get(
            &format!("/api/worksheets/{id}/share/process"),
            Some(&author),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    switch(&app, true).await;
    assert_eq!(texts(&read(&app, &reader, old, "r1b1").await), [Q5]);
    share_process(&app, &author, id, &[] as &[&str]).await;
    assert_closed(&app, &reader, old, "r1b1").await;
    share_process(&app, &author, id, &[&five]).await;
    assert_eq!(texts(&read(&app, &reader, old, "r1b1").await), [Q5]);
    let (s, _) = app
        .delete(&format!("/api/worksheets/{id}"), Some(&author))
        .await;
    assert!(s.is_success());
    assert_closed(&app, &reader, old, "r1b1").await;
    for r in adoptions(&app, old).await {
        assert!(r.explained && r.item_ids.len() == 2, "{r:?}");
    }
}

#[tokio::test]
async fn sharing_again_does_not_bring_back_what_was_withdrawn() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A9", "general").await;
    let reader = app.teacher("T-PR-B9", "general").await;
    let id = simple_worksheet(&app, &author, "Umbrellas").await;
    let (_, focus, _) = with_core(&app, &author, id).await;
    let one = format!("core:{focus}:Q1");
    share_process(&app, &author, id, &[&one]).await;
    let copy = remix(&app, &reader, id).await;
    unshare(&app, &author, id).await;

    // Shared again by a request that says nothing about the process: only the worksheet.
    share(&app, &author, id, "anonymous", true).await;
    assert_closed(&app, &reader, copy, "r1b1").await;
    let all = candidates(&app, &author, id).await;
    assert!(all.iter().all(|i| i["shared"] == false), "{all:#?}");
    assert_eq!(usage(&app, "community_share").await[1]["process"], 0);
    // Once more with nothing left to take back writes nothing.
    let versions = "SELECT COUNT(*) FROM community_process_versions";
    assert_eq!(count(&app, versions).await, 2);
    unshare(&app, &author, id).await;
    share(&app, &author, id, "anonymous", true).await;
    assert_eq!(count(&app, versions).await, 2);

    // Ticked again, the earlier copy opens it again.
    share_process(&app, &author, id, &[&one]).await;
    assert_eq!(texts(&read(&app, &reader, copy, "r1b1").await), [Q1]);
}

#[tokio::test]
async fn the_recorded_version_is_the_one_that_was_copied() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A8", "general").await;
    let reader = app.teacher("T-PR-B8", "general").await;
    let id = simple_worksheet(&app, &author, "Umbrellas").await;
    share(&app, &author, id, "anonymous", true).await;
    let version = latest_version(&app, id).await;

    // The author saves a version after the copy read the worksheet and before it is written.
    let mut tx = app.db.begin().await.unwrap();
    sqlx::query("SELECT id FROM worksheets WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let save = async {
        wait_for_lock(&app, "%").await;
        sqlx::query(
            "INSERT INTO worksheet_versions (worksheet_id, version_no, content, cause)
             SELECT worksheet_id, version_no + 1,
                    jsonb_set(content, '{blocks,0,title}', '\"Saved meanwhile\"'), 'edit'
               FROM worksheet_versions WHERE worksheet_id = $1 AND version_no = $2",
        )
        .bind(id)
        .bind(version)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    };
    let (copy, ()) = tokio::join!(remix(&app, &reader, id), save);
    let title = &app.worksheet(&reader, copy).await["content"]["blocks"][0]["title"];
    let copied = if title == "Saved meanwhile" {
        version + 1
    } else {
        version
    };
    for r in adoptions(&app, copy).await {
        assert_eq!(r.source_version_no, copied, "{title}");
    }
}

#[tokio::test]
async fn a_composed_block_opens_its_own_source() {
    let app = test_app!();
    switch(&app, true).await;
    let ann = app.teacher("T-PR-A5", "general").await;
    let ben = app.teacher("T-PR-B5", "general").await;
    let me = app.teacher("T-PR-C5", "general").await;
    let a = make(&app, &ann, "Sheet A").await;
    let b = make(&app, &ben, "Sheet B").await;
    let mine = make(&app, &me, "Sheet C").await;
    let (_, focus, _) = with_core(&app, &ann, a).await;
    let core = format!("core:{focus}:Q1");
    let instruction = "這一區的題目換成比較短的句子";
    let proposal = revise(&app, &ben, b, "r1b2", instruction).await;
    let ask = format!("block:{proposal}:ask");
    share_process(&app, &ann, a, &[&core]).await;
    share_process(&app, &ben, b, &[&ask]).await;

    let copy = composed(
        &app,
        &me,
        &[(a, &["r1b2"]), (b, &["r1b1", "r1b2"]), (mine, &["r1b1"])],
    )
    .await;
    let rows: Vec<(String, i64, String, bool)> = adoptions(&app, copy)
        .await
        .into_iter()
        .map(|r| (r.block_id, r.source_id, r.source_block_id, r.explained))
        .collect();
    let row = |block: &str, source: i64, from: &str, explained: bool| {
        (block.to_string(), source, from.to_string(), explained)
    };
    // `b4` is the composing teacher's own block.
    assert_eq!(
        rows,
        [
            row("b1", a, "r1b2", true),
            row("b2", b, "r1b1", false),
            row("b3", b, "r1b2", true),
        ]
    );
    let state = app.worksheet(&me, copy).await;
    assert_eq!(
        state["explanations"],
        json!([{"block_id": "b1", "own": true}, {"block_id": "b3", "own": true}])
    );
    let versions: Vec<&Value> = state["composed_from"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["version_no"])
        .collect();
    assert_eq!(
        versions,
        [
            &json!(latest_version(&app, a).await),
            &json!(latest_version(&app, b).await)
        ]
    );
    assert_eq!(texts(&read(&app, &me, copy, "b1").await), [Q1]);
    let beside = read(&app, &me, copy, "b3").await;
    assert_eq!(texts(&beside), [instruction]);
    // The part names the block as the copy does.
    assert_eq!(beside[0]["parts"][0]["block_id"], "b3");
    for block in ["b2", "b4"] {
        assert_closed(&app, &me, copy, block).await;
    }
}

#[tokio::test]
async fn versions_and_replies_are_no_explanation() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A6", "general").await;
    let reader = app.teacher("T-PR-B6", "general").await;
    let id = app.session_with_worksheet(&author).await;
    let all = candidates(&app, &author, id).await;
    let not_own = refs(&all, |i| i["own"] == false);
    for kind in ["version:", ":reply"] {
        assert!(not_own.iter().any(|r| r.contains(kind)), "{not_own:?}");
    }
    share_process(&app, &author, id, &not_own).await;
    let copy = remix(&app, &reader, id).await;
    for r in adoptions(&app, copy).await {
        assert!(!r.explained && !r.item_ids.is_empty(), "{r:?}");
    }
    let state = app.worksheet(&reader, copy).await;
    let listed = state["explanations"].as_array().unwrap();
    assert!(!listed.is_empty());
    assert!(listed.iter().all(|e| e["own"] == false), "{listed:?}");

    let (s, v) = explanation(&app, &reader, copy, "r1b1").await;
    assert_eq!((s, &v["own"]), (StatusCode::OK, &json!(false)), "{v}");
    // Of a version only the part about this block.
    let version = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "version")
        .unwrap();
    assert_eq!(version["parts"].as_array().unwrap().len(), 1, "{version}");
    let (s, v) = opened(&app, &reader, copy, "r1b1").await;
    assert_eq!((s, err_message(&v)), (StatusCode::NOT_FOUND, NOT_SHARED));
    assert!(usage(&app, "community_explanation_opened").await.is_empty());
}

// ---------------------------------------------------------------- what can be ticked

#[tokio::test]
async fn every_kind_of_record_can_be_ticked() {
    let app = test_app!();
    switch(&app, true).await;
    let author = app.teacher("T-PR-A7", "general").await;
    let other = app.teacher("T-PR-B7", "general").await;
    let id = app.session_with_worksheet(&author).await;
    let session = app.worksheet(&author, id).await["prep_session_id"]
        .as_i64()
        .unwrap();
    let (unit, focus, lesson) = with_core(&app, &author, id).await;
    app.add_turn(
        &author,
        session,
        json!({ "kind": "chat", "request": ASKED }),
    )
    .await;
    // Two saves in a row, with what only the teacher's sheet prints.
    edit(&app, &author, id, |c| {
        for b in c["blocks"].as_array_mut().unwrap() {
            b["teacher_notes"] = json!("SECRET-NOTE");
            for i in b["items"].as_array_mut().unwrap() {
                if i["options"].as_array().is_none_or(Vec::is_empty) {
                    i["answer"] = json!("SECRET-ANSWER");
                    i["evidence"] = json!("SECRET-EVIDENCE");
                }
            }
        }
    })
    .await;
    let run_starts = latest_version(&app, id).await;
    edit(&app, &author, id, |c| {
        c["blocks"][0]["instructions"] = json!("Read it once and underline a reason.")
    })
    .await;
    let proposal = revise(&app, &author, id, "r1b1", "題目短一點").await;
    let run: i64 = sqlx::query_scalar(
        "INSERT INTO lesson_runs (lesson_id, started_at) VALUES ($1, '2026-11-02T23:30:00Z')
         RETURNING id",
    )
    .bind(lesson)
    .fetch_one(&app.db)
    .await
    .unwrap();
    // 07:30 on 3 November in Taipei; the second one has no words, the third is another day.
    let events: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO record_events (lesson_run_id, device_event_id, device_ts, polarity, note,
                                    device_type, followup_text, handling)
         VALUES ($1, 'e1', '2026-11-02T23:30:00Z', 'stuck', '第二題卡住', 'phone', '改用圖來說',
                 're_explain'),
                ($1, 'e2', '2026-11-02T23:40:00Z', 'good', ' ', 'phone', NULL, NULL),
                ($1, 'e3', '2026-11-04T01:00:00Z', 'good', '有人舉了自己的例子', 'phone', ' ', NULL)
         RETURNING id",
    )
    .bind(run)
    .fetch_all(&app.db)
    .await
    .unwrap();
    let revision = format!("/api/units/{unit}/core/revision");
    let (s, v) = app.post(&revision, Some(&author), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let mut post_focus = v["version"]["focuses"][0].clone();
    let q5 = "把先後順序當成因果，要多舉反例";
    post_focus["responses"] = json!({ "Q5": filled(q5) });
    for (method, body) in [
        ("draft", json!({ "focuses": [post_focus], "links": [] })),
        ("complete", json!({ "headline": "學生需要反例" })),
    ] {
        let path = format!("{revision}/{method}");
        let (s, v) = if method == "draft" {
            app.put(&path, Some(&author), body).await
        } else {
            app.post(&path, Some(&author), body).await
        };
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (post_version, post_focus): (i64, i64) =
        sqlx::query_as("SELECT core_version_id, core_focus_id FROM core_revision_cells")
            .fetch_one(&app.db)
            .await
            .unwrap();

    let all = candidates(&app, &author, id).await;
    for i in &all {
        for key in ["ref", "kind", "group", "label"] {
            assert!(!i[key].as_str().unwrap().trim().is_empty(), "{i}");
        }
        assert_eq!(i["shared"], false);
        let parts = i["parts"].as_array().unwrap();
        assert!(!parts.is_empty(), "{i}");
        for p in parts {
            assert!(!p["text"].as_str().unwrap().trim().is_empty(), "{i}");
        }
    }
    let mut kinds: Vec<&str> = all.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    kinds.dedup();
    assert_eq!(
        kinds,
        [
            "core",
            "chat",
            "version",
            "bookmark",
            "followup",
            "reflection"
        ]
    );
    let whole = |text: &str| json!([{"block_id": null, "heading": null, "text": text}]);
    let expect = |reference: String, group: &str, label: &str, text: &str| {
        let i = item(&all, &reference);
        assert_eq!((&i["group"], &i["label"]), (&json!(group), &json!(label)));
        assert_eq!((&i["own"], &i["parts"]), (&json!(true), &whole(text)));
    };
    expect(
        format!("core:{focus}:Q1"),
        "單元想法｜找出原因",
        "1. 你希望學生學會什麼？",
        Q1,
    );
    expect(
        format!("bookmark:{}", events[0]),
        "課堂書籤",
        "有問題｜11 月 3 日",
        "第二題卡住",
    );
    expect(
        format!("bookmark:{}", events[2]),
        "課堂書籤",
        "有好事｜11 月 4 日",
        "有人舉了自己的例子",
    );
    expect(
        format!("followup:{}", events[0]),
        "課後補寫",
        "有問題｜11 月 3 日",
        "重新解釋：改用圖來說",
    );
    expect(
        format!("reflection:{post_version}"),
        "課後反思",
        "第 1 次修訂｜這次你多想到了什麼？",
        "學生需要反例",
    );
    expect(
        format!("reflection:{post_version}:{post_focus}:Q5"),
        "課後反思",
        "第 1 次修訂｜找出原因｜5. 學生可能怎麼想或誤解？",
        q5,
    );
    assert_eq!(refs(&all, |i| i["kind"] == "bookmark").len(), 2);
    assert_eq!(refs(&all, |i| i["kind"] == "followup").len(), 1);

    // The conversation: what made the worksheet, the chat turn, the request about one block.
    let chat: Vec<&Value> = all.iter().filter(|i| i["kind"] == "chat").collect();
    for (n, i) in chat.iter().enumerate() {
        let who = if i["own"] == true {
            "老師的要求"
        } else {
            "Manna 的回應"
        };
        assert_eq!(i["label"], format!("第 {} 則｜{who}", n + 1));
        assert_eq!(i["group"], "備課對話");
    }
    // She pressed 做學習單 without typing: Manna's answer is there, a request of hers is not.
    assert_eq!(chat[0]["parts"], whole("做了一份學習單"));
    assert_eq!(chat[0]["own"], false);
    assert!(chat
        .iter()
        .any(|i| i["own"] == true && i["parts"] == whole(ASKED)));
    let ask = item(&all, &format!("block:{proposal}:ask"));
    assert_eq!(ask["parts"][0]["block_id"], "r1b1");
    assert_eq!(ask["parts"][0]["text"], "題目短一點");
    let heading = ask["parts"][0]["heading"].as_str().unwrap();
    assert!(heading.contains(". "), "{heading}");

    // The versions: the students' sheet only, consecutive saves together.
    let versions: Vec<&Value> = all.iter().filter(|i| i["kind"] == "version").collect();
    assert_eq!(versions[0]["label"], "第 1 版｜Manna 產生");
    let edited = item(&all, &format!("version:{run_starts}"));
    assert_eq!(
        edited["label"],
        format!("第 {run_starts}–{} 版｜手動編輯", run_starts + 1)
    );
    let parts = edited["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 1, "only the changed block: {parts:?}");
    assert!(parts[0]["text"]
        .as_str()
        .unwrap()
        .starts_with("Read it once and underline a reason."));
    let last = versions.last().unwrap();
    assert_eq!(
        last["label"],
        format!("第 {} 版｜Manna 修改一區", run_starts + 2)
    );
    let stored = app.worksheet(&author, id).await["content"].to_string();
    let listed = json!(all).to_string();
    for secret in ["SECRET-NOTE", "SECRET-ANSWER", "SECRET-EVIDENCE"] {
        assert!(stored.contains(secret), "{secret} is not in the worksheet");
        assert!(!listed.contains(secret), "{secret}");
    }

    // Reading twice gives the same refs; nobody else gets them.
    let same = candidates(&app, &author, id).await;
    assert_eq!(refs(&same, |_| true), refs(&all, |_| true));
    let (s, _) = app
        .get(&format!("/api/worksheets/{id}/share/process"), Some(&other))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // An unknown ref changes nothing, not even the share itself.
    let bookmark = format!("bookmark:{}", events[0]);
    let (s, v) = put_process(&app, &author, id, &[bookmark.as_str(), "bookmark:0"]).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        err_message(&v),
        "有幾筆歷程已經不在了，請重新打開分享視窗再選一次。"
    );
    assert_eq!(count(&app, "SELECT COUNT(*) FROM community_posts").await, 0);

    // A shared bookmark that is deleted afterwards is still listed, and can be kept or unticked.
    let both = [bookmark.clone(), format!("core:{focus}:Q1")];
    share_process(&app, &author, id, &both).await;
    sqlx::query("UPDATE record_events SET deleted_at = now() WHERE id = $1")
        .bind(events[0])
        .execute(&app.db)
        .await
        .unwrap();
    let now = candidates(&app, &author, id).await;
    assert_eq!(item(&now, &bookmark)["shared"], true);
    assert_eq!(item(&now, &bookmark)["parts"], whole("第二題卡住"));
    let shared = refs(&now, |i| i["shared"] == true);
    assert_eq!(shared.len(), 2, "{shared:?}");
    share_process(&app, &author, id, &both).await;
    let versions = "SELECT COUNT(*) FROM community_process_versions";
    assert_eq!(count(&app, versions).await, 1);
    share_process(&app, &author, id, &both[1..]).await;
    assert_eq!(count(&app, versions).await, 2);
    let now = candidates(&app, &author, id).await;
    assert!(now.iter().all(|i| i["ref"] != bookmark));
    // Withdrawing ignores `process`.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(&author),
            json!({"shared": false, "process": ["bookmark:0"]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(count(&app, versions).await, 2);
}
