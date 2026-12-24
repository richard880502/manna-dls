//! 教完後修訂單元想法 (issue #259): copy of the pre-unit CoRe, character diff, the most changed
//! question, ticked bookmarks, the one-line headline, the home page's growth and the research view.

use crate::common;

use axum::http::StatusCode;
use manna_api::unit_core::revision::{growth_for_teacher, revised_units};
use serde_json::{json, Value};

use common::{db, TestApp};

/// question, pre answer, post answer, added, removed, headline, linked events, skipped flag
type ViewRow = (
    String,
    String,
    String,
    i32,
    i32,
    String,
    Vec<i64>,
    Option<bool>,
);

fn filled(answer: &str) -> Value {
    json!({ "answer": answer, "status": "filled", "content_source": "self" })
}

/// A unit whose pre-unit CoRe has one focus with these answers and is completed.
async fn pre_unit(app: &TestApp, t: &str, title: &str, answers: &[(&str, &str)]) -> i64 {
    let unit = app.create_unit(t, title).await;
    let responses: serde_json::Map<String, Value> = answers
        .iter()
        .map(|(q, a)| (q.to_string(), filled(a)))
        .collect();
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(t),
            json!({ "focuses": [{ "position": 1, "big_idea": "因果句", "responses": responses }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/complete"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    unit
}

fn rev(unit: i64) -> String {
    format!("/api/units/{unit}/core/revision")
}

async fn start(app: &TestApp, t: &str, unit: i64) -> Value {
    let (s, v) = app.post(&rev(unit), Some(t), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// Saves the revision draft: every focus of `r` is kept, `edits` = (focus index, question, text).
async fn edit(
    app: &TestApp,
    t: &str,
    unit: i64,
    r: &Value,
    edits: &[(usize, &str, &str)],
    links: Value,
) -> (StatusCode, Value) {
    let focuses: Vec<Value> = r["version"]["focuses"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let responses: serde_json::Map<String, Value> = edits
                .iter()
                .filter(|e| e.0 == i)
                .map(|e| (e.1.to_string(), filled(e.2)))
                .collect();
            json!({ "id": f["id"], "position": f["position"], "big_idea": f["big_idea"],
                    "responses": responses })
        })
        .collect();
    app.put(
        &format!("{}/draft", rev(unit)),
        Some(t),
        json!({ "focuses": focuses, "links": links }),
    )
    .await
}

async fn complete(app: &TestApp, t: &str, unit: i64, body: Value) -> (StatusCode, Value) {
    app.post(&format!("{}/complete", rev(unit)), Some(t), body)
        .await
}

/// A finished run of the unit's first lesson with one bookmark; returns (run id, event id).
async fn bookmark(app: &TestApp, t: &str, unit: i64, polarity: &str, note: &str) -> (i64, i64) {
    let lesson = app.create_lesson(t, unit, "第 1 節").await;
    let run: i64 = sqlx::query_scalar(
        "INSERT INTO lesson_runs (lesson_id, started_at, ended_at)
         VALUES ($1, '2026-11-25T02:00:00Z', '2026-11-25T02:45:00Z') RETURNING id",
    )
    .bind(lesson)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let event: i64 = sqlx::query_scalar(
        "INSERT INTO record_events (lesson_run_id, device_event_id, device_ts, polarity, note, device_type)
         VALUES ($1, 'ev-1', '2026-11-25T02:10:00Z', $2, $3, 'desktop') RETURNING id",
    )
    .bind(run)
    .bind(polarity)
    .bind(note)
    .fetch_one(&app.db)
    .await
    .unwrap();
    (run, event)
}

#[tokio::test]
async fn starting_copies_the_pre_version_once_and_leaves_it_alone() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-REV-1", "general").await;
    let unit = pre_unit(
        &app,
        &t,
        "因果句",
        &[("Q1", "學生分得清原因與結果"), ("Q4", "用圖表")],
    )
    .await;

    let first = start(&app, &t, unit).await;
    assert_eq!(first["status"], "draft");
    assert_eq!(first["version"]["phase"], "post");
    let focus = &first["version"]["focuses"][0];
    assert_eq!(focus["big_idea"], "因果句");
    assert_eq!(focus["responses"]["Q1"]["answer"], "學生分得清原因與結果");
    assert_eq!(focus["responses"]["Q4"]["answer"], "用圖表");
    assert_eq!(
        first["before"][focus["id"].to_string()]["Q1"],
        "學生分得清原因與結果"
    );

    // A second click continues the same revision.
    let again = start(&app, &t, unit).await;
    assert_eq!(again["version"]["id"], first["version"]["id"]);
    assert_eq!(
        db::count(
            &app,
            "SELECT COUNT(*) FROM core_versions WHERE phase = 'post'"
        )
        .await,
        1
    );
    let copied: Option<i64> =
        sqlx::query_scalar("SELECT copied_from_id FROM core_versions WHERE phase = 'post'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    let pre: i64 = sqlx::query_scalar("SELECT id FROM core_versions WHERE phase = 'pre'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(copied, Some(pre));
    assert_eq!(db::usage(&app, "core_revision_started").await.len(), 1);

    // Editing the revision never touches the pre-unit answers.
    let (s, _) = edit(
        &app,
        &t,
        unit,
        &first,
        &[(0, "Q1", "全新的答案")],
        json!([]),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, core) = app.get(&format!("/api/units/{unit}/core"), Some(&t)).await;
    assert_eq!(core["phase"], "pre");
    assert_eq!(
        core["focuses"][0]["responses"]["Q1"]["answer"],
        "學生分得清原因與結果"
    );
    assert!(!revised_units(&app.db, tid)
        .await
        .unwrap()
        .contains_key(&unit));
    assert!(growth_for_teacher(&app.db, tid).await.unwrap().is_none());
}

#[tokio::test]
async fn revising_needs_a_completed_pre_version_and_an_owned_unit() {
    let app = test_app!();
    let t = app.teacher("T-REV-2", "general").await;
    let other = app.teacher("T-REV-3", "general").await;
    let empty = app.create_unit(&t, "還沒寫").await;
    let (s, _) = app.post(&rev(empty), Some(&t), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT);

    let unit = pre_unit(&app, &t, "單元", &[("Q1", "甲")]).await;
    for (method, path) in [
        ("get", rev(unit)),
        ("post", rev(unit)),
        ("get", format!("/api/units/{unit}/core/changes")),
    ] {
        let (s, _) = match method {
            "get" => app.get(&path, Some(&other)).await,
            _ => app.post(&path, Some(&other), json!({})).await,
        };
        assert_eq!(s, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (s, _) = app.get(&rev(unit), Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    // Nothing to draft or complete before starting.
    let (s, _) = app
        .put(
            &format!("{}/draft", rev(unit)),
            Some(&t),
            json!({ "focuses": [] }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(
        complete(&app, &t, unit, json!({})).await.0,
        StatusCode::CONFLICT
    );
    let (_, none) = app.get(&rev(unit), Some(&t)).await;
    assert_eq!(none["status"], "none");
}

#[tokio::test]
async fn the_most_changed_question_wins_ties_go_to_the_lower_question() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-REV-4", "general").await;
    let unit = pre_unit(
        &app,
        &t,
        "因果句",
        &[
            ("Q1", "學生不太清楚主詞"),
            ("Q3", "先不教倒裝"),
            ("Q5", "看圖"),
        ],
    )
    .await;
    let r = start(&app, &t, unit).await;
    // Q5 and Q3 each gain 4 characters (a tie); Q1 gains 2.
    let (s, _) = edit(
        &app,
        &t,
        unit,
        &r,
        &[
            (0, "Q1", "學生不太清楚主詞啊啊"),
            (0, "Q3", "先不教倒裝的用法"),
            (0, "Q5", "看圖並且說"),
        ],
        json!([]),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, done) = complete(&app, &t, unit, json!({ "headline": "原來要先看主詞" })).await;
    assert_eq!(s, StatusCode::OK, "{done}");

    let growth = growth_for_teacher(&app.db, tid)
        .await
        .unwrap()
        .expect("growth");
    assert_eq!(growth.question_id, "Q3");
    assert_eq!(growth.unit_id, unit);
    assert_eq!(growth.headline, "原來要先看主詞");
    assert_eq!(growth.before, "先不教倒裝");
    assert_eq!(growth.other_changes, 2);
    let added: String = growth
        .after
        .iter()
        .filter(|s| serde_json::to_value(s.kind).unwrap() == "added")
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(added, "的用法");
    assert!(growth.link.is_none());

    let (s, changes) = app
        .get(&format!("/api/units/{unit}/core/changes"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK);
    let qs: Vec<&str> = changes["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["question_id"].as_str().unwrap())
        .collect();
    assert_eq!(qs, ["Q1", "Q3", "Q5"]);
    assert_eq!(changes["cells"][1]["after_segments"][1]["kind"], "added");
    assert!(revised_units(&app.db, tid)
        .await
        .unwrap()
        .contains_key(&unit));
}

#[tokio::test]
async fn nothing_changed_means_no_growth_card() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-REV-5", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "不變的答案")]).await;
    start(&app, &t, unit).await;
    let (s, _) = complete(&app, &t, unit, json!({ "skipped": true })).await;
    assert_eq!(s, StatusCode::OK);
    assert!(growth_for_teacher(&app.db, tid).await.unwrap().is_none());
    // The revise step is still done.
    assert!(revised_units(&app.db, tid)
        .await
        .unwrap()
        .contains_key(&unit));
}

#[tokio::test]
async fn ticked_bookmarks_must_be_the_teachers_own_stuck_events_and_unticking_is_kept() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-REV-6", "general").await;
    let other = app.teacher("T-REV-7", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let (run, stuck) = bookmark(&app, &t, unit, "stuck", "學生分不清 because").await;
    let other_unit = pre_unit(&app, &t, "另一個單元", &[("Q1", "舊")]).await;
    let (_, elsewhere) = bookmark(&app, &t, other_unit, "stuck", "別的單元").await;
    let foreign_unit = pre_unit(&app, &other, "別人的", &[("Q1", "舊")]).await;
    let (_, foreign) = bookmark(&app, &other, foreign_unit, "stuck", "別人的書籤").await;
    let good_unit = app.create_unit(&t, "順利").await;
    let (_, good) = bookmark(&app, &t, good_unit, "good", "順利").await;

    let r = start(&app, &t, unit).await;
    let focus = r["version"]["focuses"][0]["id"].as_i64().unwrap();
    assert_eq!(r["bookmarks"].as_array().unwrap().len(), 1);
    assert_eq!(r["bookmarks"][0]["note"], "學生分不清 because");
    assert_eq!(r["bookmarks"][0]["run_id"], run);
    let link =
        |event: i64| json!([{ "focus_id": focus, "question_id": "Q1", "record_event_id": event }]);

    for bad in [elsewhere, foreign, good, 99_999] {
        let (s, v) = edit(&app, &t, unit, &r, &[(0, "Q1", "新")], link(bad)).await;
        assert_eq!(s, StatusCode::OK, "event {bad}: {v}");
        assert_eq!(
            v["links"],
            json!([]),
            "event {bad} must be ignored, not stored"
        );
    }
    // A link to another version's focus is a bad request.
    let (s, _) = edit(
        &app,
        &t,
        unit,
        &r,
        &[],
        json!([{ "focus_id": focus + 1000, "question_id": "Q1", "record_event_id": stuck }]),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        db::count(&app, "SELECT COUNT(*) FROM core_revision_links").await,
        0
    );

    let (s, saved) = edit(
        &app,
        &t,
        unit,
        &r,
        &[(0, "Q1", "舊，要分辨 because 和 so")],
        link(stuck),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(saved["links"], link(stuck));
    // Saving the same tick again adds nothing.
    edit(&app, &t, unit, &r, &[], link(stuck)).await;
    assert_eq!(
        db::count(&app, "SELECT COUNT(*) FROM core_revision_links").await,
        1
    );
    complete(&app, &t, unit, json!({ "headline": "要分辨" })).await;
    let growth = growth_for_teacher(&app.db, tid).await.unwrap().unwrap();
    let l = growth.link.expect("ticked");
    assert_eq!((l.run_id, l.event_id), (run, stuck));
    assert_eq!(l.run_date.to_rfc3339(), "2026-11-25T02:00:00+00:00");
    assert_eq!(db::usage(&app, "core_revision_link_set").await.len(), 1);

    // Unticking on a second round keeps both actions.
    let r2 = start(&app, &t, unit).await;
    let focus2 = r2["version"]["focuses"][0]["id"].as_i64().unwrap();
    let tick2 = json!([{ "focus_id": focus2, "question_id": "Q1", "record_event_id": stuck }]);
    edit(
        &app,
        &t,
        unit,
        &r2,
        &[(0, "Q1", "更長更長更長更長更長的答案喔")],
        tick2,
    )
    .await;
    edit(&app, &t, unit, &r2, &[], json!([])).await;
    let rows: Vec<(bool,)> = sqlx::query_as(
        "SELECT removed_at IS NOT NULL FROM core_revision_links WHERE core_focus_id = $1",
    )
    .bind(focus2)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows, vec![(true,)]);
    assert_eq!(db::usage(&app, "core_revision_link_removed").await.len(), 1);
    complete(&app, &t, unit, json!({})).await;
    let growth = growth_for_teacher(&app.db, tid).await.unwrap().unwrap();
    assert!(growth.link.is_none(), "unticked: no way back to the lesson");
    assert_eq!(growth.headline, "你希望學生學會什麼？");
}

#[tokio::test]
async fn headline_is_written_or_skipped_and_completion_is_idempotent() {
    let app = test_app!();
    let t = app.teacher("T-REV-8", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let r = start(&app, &t, unit).await;
    edit(&app, &t, unit, &r, &[(0, "Q1", "新的")], json!([])).await;
    let (s, _) = complete(&app, &t, unit, json!({ "headline": "字".repeat(81) })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, done) = complete(&app, &t, unit, json!({ "headline": "  我想到了  " })).await;
    assert_eq!(s, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "completed");
    assert_eq!(done["version"]["headline"], "我想到了");
    assert_eq!(done["version"]["headline_skipped"], false);
    let at = done["version"]["completed_at"].clone();
    let (_, again) = complete(&app, &t, unit, json!({ "headline": "別的" })).await;
    assert_eq!(again["version"]["headline"], "我想到了");
    assert_eq!(again["version"]["completed_at"], at);
    let events = db::usage(&app, "core_revision_completed").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["headline_written"], true);
    assert_eq!(events[0]["changed_questions"], 1);
    assert_eq!(events[0]["linked_events"], 0);
    // A finished revision can no longer be edited, a new round starts a new version.
    let (s, _) = edit(&app, &t, unit, &r, &[], json!([])).await;
    assert_eq!(s, StatusCode::CONFLICT);

    let r2 = start(&app, &t, unit).await;
    assert_eq!(r2["version"]["version_no"], 2);
    assert_eq!(
        r2["version"]["focuses"][0]["responses"]["Q1"]["answer"],
        "新的"
    );
    let (_, skipped) = complete(
        &app,
        &t,
        unit,
        json!({ "skipped": true, "headline": "不算" }),
    )
    .await;
    assert_eq!(skipped["version"]["headline"], "");
    assert_eq!(skipped["version"]["headline_skipped"], true);
}

#[tokio::test]
async fn growth_is_the_latest_completed_revision_of_a_live_unit() {
    let app = test_app!();
    let (t, tid) = app.teacher_with_id("T-REV-9", "general").await;
    let a = pre_unit(&app, &t, "甲單元", &[("Q1", "舊")]).await;
    let b = pre_unit(&app, &t, "乙單元", &[("Q1", "舊")]).await;
    for (unit, text, line) in [(a, "甲的新答案", "甲"), (b, "乙的新答案", "乙")] {
        let r = start(&app, &t, unit).await;
        edit(&app, &t, unit, &r, &[(0, "Q1", text)], json!([])).await;
        complete(&app, &t, unit, json!({ "headline": line })).await;
    }
    // An unfinished revision of the first unit does not count.
    start(&app, &t, a).await;
    let growth = growth_for_teacher(&app.db, tid).await.unwrap().unwrap();
    assert_eq!((growth.unit_id, growth.unit_title.as_str()), (b, "乙單元"));
    assert_eq!(growth.headline, "乙");

    // A deleted unit drops out and the older one shows.
    let (s, _) = app.delete(&format!("/api/units/{b}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    let growth = growth_for_teacher(&app.db, tid).await.unwrap().unwrap();
    assert_eq!(growth.unit_id, a);
    // Nobody else sees it.
    let (_, other) = app.teacher_with_id("T-REV-10", "general").await;
    assert!(growth_for_teacher(&app.db, other).await.unwrap().is_none());
}

#[tokio::test]
async fn research_view_has_a_row_per_cell_with_counts_links_and_headline() {
    let app = test_app!();
    let t = app.teacher("T-REV-11", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊答案"), ("Q2", "不變")]).await;
    let (_, stuck) = bookmark(&app, &t, unit, "stuck", "卡住").await;
    let r = start(&app, &t, unit).await;
    let focus = r["version"]["focuses"][0]["id"].as_i64().unwrap();
    let links = json!([{ "focus_id": focus, "question_id": "Q1", "record_event_id": stuck }]);
    edit(&app, &t, unit, &r, &[(0, "Q1", "新答案加一些")], links).await;
    complete(&app, &t, unit, json!({ "headline": "想到了" })).await;

    let rows: Vec<ViewRow> = sqlx::query_as(
        "SELECT question_id, pre_answer, post_answer, added_chars, removed_chars, headline,
                linked_event_ids, headline_skipped
           FROM research.core_revisions ORDER BY question_id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!(
        rows[0],
        (
            "Q1".into(),
            "舊答案".into(),
            "新答案加一些".into(),
            4,
            1,
            "想到了".into(),
            vec![stuck],
            Some(false)
        )
    );
    assert_eq!((rows[1].3, rows[1].4, rows[1].6.len()), (0, 0, 0));
    assert_eq!(rows[1].1, "不變");
    assert_eq!(rows[1].1, rows[1].2);
}

#[tokio::test]
async fn opening_the_changes_from_home_is_logged_and_only_then() {
    let app = test_app!();
    let t = app.teacher("T-REV-12", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let r = start(&app, &t, unit).await;
    edit(&app, &t, unit, &r, &[(0, "Q1", "舊加新")], json!([])).await;
    complete(&app, &t, unit, json!({})).await;
    let path = format!("/api/units/{unit}/core/changes");
    assert_eq!(app.get(&path, Some(&t)).await.0, StatusCode::OK);
    assert!(db::usage(&app, "home_growth_opened").await.is_empty());
    assert_eq!(
        app.get(&format!("{path}?from=home"), Some(&t)).await.0,
        StatusCode::OK
    );
    let events = db::usage(&app, "home_growth_opened").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["unit_id"], unit);
}

#[tokio::test]
async fn a_dead_tick_is_dropped_and_does_not_lock_the_teacher_out() {
    let app = test_app!();
    let t = app.teacher("T-REV-13", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let (_, stuck) = bookmark(&app, &t, unit, "stuck", "卡住").await;
    let r = start(&app, &t, unit).await;
    let focus = r["version"]["focuses"][0]["id"].as_i64().unwrap();
    let links = json!([{ "focus_id": focus, "question_id": "Q1", "record_event_id": stuck }]);
    let (s, saved) = edit(&app, &t, unit, &r, &[(0, "Q1", "新")], links.clone()).await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(saved["links"], links);

    // The bookmark is deleted afterwards.
    sqlx::query("UPDATE record_events SET deleted_at = now() WHERE id = $1")
        .bind(stuck)
        .execute(&app.db)
        .await
        .unwrap();

    // GET no longer lists the dead tick.
    let (_, got) = app.get(&rev(unit), Some(&t)).await;
    assert_eq!(got["links"], json!([]));

    // Saving again with the dead tick still sent is fine, not a 404.
    let (s, _) = edit(&app, &t, unit, &r, &[(0, "Q1", "新")], links).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn changes_uses_the_newest_completed_revision() {
    let app = test_app!();
    let t = app.teacher("T-REV-14", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let r1 = start(&app, &t, unit).await;
    let v1 = r1["version"]["id"].as_i64().unwrap();
    edit(&app, &t, unit, &r1, &[(0, "Q1", "新")], json!([])).await;
    complete(&app, &t, unit, json!({ "headline": "第一輪" })).await;

    // Round 2 is in progress but not completed.
    let r2 = start(&app, &t, unit).await;
    assert_eq!(r2["version"]["version_no"], 2);

    let (s, changes) = app
        .get(&format!("/api/units/{unit}/core/changes"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{changes}");
    assert_eq!(changes["version_id"], v1);
    assert!(!changes["completed_at"].is_null());
}

#[tokio::test]
async fn changes_snapshots_the_before_text_at_completion() {
    let app = test_app!();
    let t = app.teacher("T-REV-15", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊答案")]).await;
    let r = start(&app, &t, unit).await;
    edit(&app, &t, unit, &r, &[(0, "Q1", "新答案")], json!([])).await;
    complete(&app, &t, unit, json!({ "headline": "想到了" })).await;

    // The pre-teaching version stays editable; change its answer directly.
    let pre_focus: i64 = sqlx::query_scalar(
        "SELECT copied_from_id FROM core_focuses
          WHERE core_version_id = (SELECT id FROM core_versions
                                    WHERE phase = 'post' ORDER BY version_no DESC LIMIT 1)",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE core_responses SET answer = '被改掉的舊答案'
          WHERE core_focus_id = $1 AND question_id = 'Q1'",
    )
    .bind(pre_focus)
    .execute(&app.db)
    .await
    .unwrap();

    let (s, changes) = app
        .get(&format!("/api/units/{unit}/core/changes"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{changes}");
    assert_eq!(changes["cells"][0]["before"], "舊答案");
}

#[tokio::test]
async fn completing_an_already_completed_revision_ignores_a_long_headline() {
    let app = test_app!();
    let t = app.teacher("T-REV-16", "general").await;
    let unit = pre_unit(&app, &t, "單元", &[("Q1", "舊")]).await;
    let r = start(&app, &t, unit).await;
    edit(&app, &t, unit, &r, &[(0, "Q1", "新")], json!([])).await;
    let (s, _) = complete(&app, &t, unit, json!({ "headline": "第一句" })).await;
    assert_eq!(s, StatusCode::OK);

    // A repeated complete with a >80-char headline does nothing, returns 200.
    let (s, done) = complete(&app, &t, unit, json!({ "headline": "字".repeat(100) })).await;
    assert_eq!(s, StatusCode::OK, "{done}");
    assert_eq!(done["version"]["headline"], "第一句");
}
