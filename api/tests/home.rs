//! 首頁 (`GET /api/home`): the sidebar counts, the checklist of the unit touched last, 回顧, and the
//! teacher's 稱呼. Each test gets its own database.

#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::TestApp;

async fn home(app: &TestApp, token: &str) -> Value {
    let (s, v) = app.get("/api/home", Some(token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn step<'a>(home: &'a Value, key: &str) -> &'a Value {
    home["recent_unit"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("no step {key}: {home}"))
}

async fn complete_core(app: &TestApp, unit: i64) {
    sqlx::query(
        "INSERT INTO core_versions (unit_id, phase, version_no, completed_at)
         VALUES ($1, 'pre', 1, now())",
    )
    .bind(unit)
    .execute(&app.db)
    .await
    .unwrap();
}

/// A run of `lesson`; `ended` and `reviewed` say how far it got.
async fn run(app: &TestApp, lesson: i64, ended: bool, reviewed: bool, marks: i32) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO lesson_runs (lesson_id, started_at, ended_at, review_completed_at)
         VALUES ($1, now() - interval '1 hour',
                 CASE WHEN $2 THEN now() END, CASE WHEN $3 THEN now() END) RETURNING id",
    )
    .bind(lesson)
    .bind(ended)
    .bind(reviewed)
    .fetch_one(&app.db)
    .await
    .unwrap();
    for i in 0..marks {
        sqlx::query(
            "INSERT INTO record_events (lesson_run_id, device_event_id, device_ts, polarity, device_type)
             VALUES ($1, $2, now(), 'stuck', 'desktop')",
        )
        .bind(id)
        .bind(format!("e{i}"))
        .execute(&app.db)
        .await
        .unwrap();
    }
    id
}

async fn touch(app: &TestApp, unit: i64) {
    sqlx::query("UPDATE units SET created_at = created_at - interval '2 days' WHERE id = $1")
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_new_teacher_has_empty_counts_and_nothing_to_look_back_on() {
    let app = test_app!();
    let t = app.teacher("T-HOME-0", "general").await;
    let h = home(&app, &t).await;
    assert_eq!(
        h["nav"],
        json!({"prep_count": 0, "run_count": 0, "reflections_pending": 0})
    );
    assert_eq!(h["recent_unit"], Value::Null);
    assert_eq!(h["other_units_in_progress"], 0);
    assert_eq!(h["growth"], Value::Null);
    assert_eq!(h["lookback"], Value::Null);
    let (s, _) = app.get("/api/home", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_checklist_follows_what_exists_for_the_unit() {
    let app = test_app!();
    let t = app.teacher("T-HOME-1", "general").await;
    let unit = app.create_unit(&t, "Baseball Unit").await;

    // Nothing yet: the first step is next.
    let h = home(&app, &t).await;
    let recent = &h["recent_unit"];
    assert_eq!(
        (&recent["id"], &recent["title"], &recent["done"]),
        (&json!(unit), &json!("Baseball Unit"), &json!(0))
    );
    assert_eq!(recent["steps"].as_array().unwrap().len(), 5);
    assert_eq!(recent["next"]["key"], "core");

    complete_core(&app, unit).await;
    let lesson = app.create_lesson(&t, unit, "Lesson 1").await;
    let h = home(&app, &t).await;
    assert_eq!(h["recent_unit"]["done"], 2, "{h}");
    assert!(step(&h, "core")["at"].is_string());
    assert!(step(&h, "plan")["done"].as_bool().unwrap());
    assert_eq!(h["recent_unit"]["next"]["key"], "record");

    // A run still going is not a record yet.
    let open = run(&app, lesson, false, false, 2).await;
    let h = home(&app, &t).await;
    assert!(!step(&h, "record")["done"].as_bool().unwrap());

    sqlx::query("UPDATE lesson_runs SET ended_at = now() WHERE id = $1")
        .bind(open)
        .execute(&app.db)
        .await
        .unwrap();
    let h = home(&app, &t).await;
    assert!(step(&h, "record")["done"].as_bool().unwrap());
    assert_eq!(step(&h, "record")["note"], "2 個標記");
    assert!(!step(&h, "reflect")["done"].as_bool().unwrap());
    assert_eq!(h["recent_unit"]["next"]["key"], "reflect");

    sqlx::query("UPDATE lesson_runs SET review_completed_at = now() WHERE id = $1")
        .bind(open)
        .execute(&app.db)
        .await
        .unwrap();
    let h = home(&app, &t).await;
    assert_eq!(h["recent_unit"]["done"], 4);
    // No revision completed yet: it is the next step, with its hint.
    assert!(!step(&h, "revise")["done"].as_bool().unwrap());
    assert_eq!(h["recent_unit"]["next"]["key"], "revise");
    assert_eq!(h["recent_unit"]["next"]["hint"], "教完後 3–7 天");
}

#[tokio::test]
async fn a_conversation_or_draft_review_of_the_unit_counts_as_planning() {
    let app = test_app!();
    let t = app.teacher("T-HOME-PLAN", "general").await;
    let unit = app.create_unit(&t, "Planned By Chat").await;
    let h = home(&app, &t).await;
    assert!(!step(&h, "plan")["done"].as_bool().unwrap());
    let teacher_id: i64 =
        sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = 'T-HOME-PLAN'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    sqlx::query("INSERT INTO prep_sessions (teacher_id, title, unit_id) VALUES ($1, 'chat', $2)")
        .bind(teacher_id)
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();
    let h = home(&app, &t).await;
    assert!(step(&h, "plan")["done"].as_bool().unwrap());
    assert_eq!(h["nav"]["prep_count"], 1);
}

#[tokio::test]
async fn the_unit_touched_last_is_shown_and_the_others_with_work_are_counted() {
    let app = test_app!();
    let t = app.teacher("T-HOME-2", "general").await;
    let other = app.teacher("T-HOME-2B", "general").await;
    let a = app.create_unit(&t, "Unit A").await;
    let b = app.create_unit(&t, "Unit B").await;
    let c = app.create_unit(&t, "Unit C untouched").await;
    let _theirs = app.create_unit(&other, "Not Mine").await;
    touch(&app, a).await;
    touch(&app, b).await;
    app.create_lesson(&t, a, "A1").await;
    app.create_lesson(&t, b, "B1").await;
    // B got its lesson last.
    app.create_lesson(&t, b, "B2").await;
    let h = home(&app, &t).await;
    assert_eq!(h["recent_unit"]["id"], b);
    // A has work; C was only created, so it is not "in progress".
    assert_eq!(h["other_units_in_progress"], 1, "{h}");
    let _ = c;
    // Another teacher's view is her own.
    let h = home(&app, &other).await;
    assert_eq!(h["recent_unit"]["title"], "Not Mine");
    assert_eq!(h["other_units_in_progress"], 0);
}

#[tokio::test]
async fn nav_counts_ended_runs_and_the_reflections_still_to_write() {
    let app = test_app!();
    let t = app.teacher("T-HOME-3", "general").await;
    let unit = app.create_unit(&t, "Counted").await;
    let lesson = app.create_lesson(&t, unit, "L").await;
    run(&app, lesson, true, true, 0).await;
    run(&app, lesson, true, false, 1).await;
    run(&app, lesson, true, false, 0).await;
    // The run in progress counts as neither.
    run(&app, lesson, false, false, 0).await;
    let nav = home(&app, &t).await["nav"].clone();
    assert_eq!(
        (&nav["run_count"], &nav["reflections_pending"]),
        (&json!(3), &json!(2))
    );

    // A deleted lesson's runs are gone from the counts.
    sqlx::query("UPDATE lessons SET deleted_at = now() WHERE id = $1")
        .bind(lesson)
        .execute(&app.db)
        .await
        .unwrap();
    let nav = home(&app, &t).await["nav"].clone();
    assert_eq!(
        (&nav["run_count"], &nav["reflections_pending"]),
        (&json!(0), &json!(0))
    );
}

#[tokio::test]
async fn nav_prep_count_matches_the_rows_of_my_work() {
    let app = test_app!();
    let t = app.teacher("T-HOME-4", "general").await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = 'T-HOME-4'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    for title in ["one", "two"] {
        sqlx::query("INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, $2)")
            .bind(id)
            .bind(title)
            .execute(&app.db)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO prep_sessions (teacher_id, title, deleted_at) VALUES ($1, 'gone', now())",
    )
    .bind(id)
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(home(&app, &t).await["nav"]["prep_count"], 2);
}

#[tokio::test]
async fn lookback_is_the_unit_started_on_this_day_in_an_earlier_year() {
    let app = test_app!();
    let t = app.teacher("T-HOME-5", "general").await;
    let recent = app.create_unit(&t, "Started Today").await;
    let older = app.create_unit(&t, "A Year Ago").await;
    // Today does not count: it is not an earlier year. (Four years back keeps a Feb 29 valid.)
    assert_eq!(home(&app, &t).await["lookback"], Value::Null);
    sqlx::query(
        "UPDATE units SET created_at =
           ((now() AT TIME ZONE 'Asia/Taipei') - interval '4 years') AT TIME ZONE 'Asia/Taipei'
          WHERE id = $1",
    )
    .bind(older)
    .execute(&app.db)
    .await
    .unwrap();
    let h = home(&app, &t).await;
    assert_eq!(h["lookback"]["unit_id"], older);
    assert_eq!(h["lookback"]["title"], "A Year Ago");
    assert!(h["lookback"]["started_on"].as_str().unwrap().len() == 10);
    let _ = recent;
}

#[tokio::test]
async fn lookback_falls_back_to_the_unit_closest_to_three_months_ago() {
    let app = test_app!();
    let t = app.teacher("T-HOME-6", "general").await;
    let near = app.create_unit(&t, "About Three Months").await;
    let far = app.create_unit(&t, "Last Week").await;
    let farther = app.create_unit(&t, "Long Ago").await;
    for (id, days) in [(near, 95), (far, 7), (farther, 400)] {
        sqlx::query(
            "UPDATE units SET created_at = now() - make_interval(days => $2) WHERE id = $1",
        )
        .bind(id)
        .bind(days)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let h = home(&app, &t).await;
    assert_eq!(h["lookback"]["unit_id"], near, "{h}");
}

#[tokio::test]
async fn the_display_name_is_set_trimmed_cleared_and_checked() {
    let app = test_app!();
    let t = app.teacher("T-HOME-7", "general").await;
    // Leaving the field out is a mistake, not a clear.
    let (s, v) = app.put("/api/me/display-name", Some(&t), json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (_, me) = app.get("/api/me", Some(&t)).await;
    assert_eq!(me["display_name"], Value::Null);

    let (s, v) = app
        .put(
            "/api/me/display-name",
            Some(&t),
            json!({"display_name": "  林老師 "}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["display_name"], "林老師");
    let (_, me) = app.get("/api/me", Some(&t)).await;
    assert_eq!(me["display_name"], "林老師");

    for bad in [
        json!("字".repeat(21)),
        json!("兩行\n字"),
        json!("林\u{200b}老師"),
        json!("a\u{202e}b"),
    ] {
        let (s, v) = app
            .put(
                "/api/me/display-name",
                Some(&t),
                json!({"display_name": bad}),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    }
    let (_, me) = app.get("/api/me", Some(&t)).await;
    assert_eq!(
        me["display_name"], "林老師",
        "a refused name changes nothing"
    );

    // Blank or null clears.
    for clear in [json!("   "), Value::Null] {
        app.put(
            "/api/me/display-name",
            Some(&t),
            json!({"display_name": "X"}),
        )
        .await;
        let (s, v) = app
            .put(
                "/api/me/display-name",
                Some(&t),
                json!({"display_name": clear}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["display_name"], Value::Null);
        let (_, me) = app.get("/api/me", Some(&t)).await;
        assert_eq!(me["display_name"], Value::Null);
    }
    let (s, _) = app
        .put("/api/me/display-name", None, json!({"display_name": "x"}))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_display_name_stays_private_and_its_change_is_logged_without_it() {
    let app = test_app!();
    let t = app.teacher("T-HOME-8", "general").await;
    let secret = "SECRET-NAME-OTTER";
    app.put(
        "/api/me/display-name",
        Some(&t),
        json!({"display_name": secret}),
    )
    .await;

    let logged: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM usage_logs WHERE event = 'display_name_changed'")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(logged, vec![json!({"set": true})]);
    let everywhere: String =
        sqlx::query_scalar("SELECT COALESCE(string_agg(payload::text, ' '), '') FROM usage_logs")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(!everywhere.contains(secret));

    // Not a column of any research view.
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
          WHERE table_schema = 'research' AND column_name = 'display_name'",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(columns.is_empty());
    let (_, home) = app.get("/api/home", Some(&t)).await;
    assert!(!home.to_string().contains(secret));
}

#[tokio::test]
async fn research_teacher_usage_has_a_row_per_teacher_with_tokens_and_active_seconds() {
    let app = test_app!();
    let (_, id) = app.teacher_with_id("T-HOME-9", "general").await;
    let (_, quiet) = app.teacher_with_id("T-HOME-9B", "general").await;
    for (status, usage) in [
        (
            "shown",
            json!({"prompt_tokens": 40, "completion_tokens": 20}),
        ),
        (
            "pending",
            json!({"prompt_tokens": 1000, "completion_tokens": 1000}),
        ),
    ] {
        sqlx::query(
            "INSERT INTO ai_interactions (teacher_id, module, input_snapshot, provider, model, status, usage)
             VALUES ($1, 'test', '{}', 'fake', 'fake', $2, $3)",
        )
        .bind(id)
        .bind(status)
        .bind(usage)
        .execute(&app.db)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO worksheet_activity_days (teacher_id, day, active_periods)
         VALUES ($1, current_date, tstzmultirange(tstzrange(now() - interval '1 hour',
                                                             now() - interval '1 hour' + interval '90 seconds')))",
    )
    .bind(id)
    .execute(&app.db)
    .await
    .unwrap();
    let row: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT prompt_tokens, completion_tokens, model_calls, active_seconds
           FROM research.teacher_usage WHERE teacher_id = $1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(row, (40, 20, 1, 90));
    let none: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT prompt_tokens, completion_tokens, model_calls, active_seconds
           FROM research.teacher_usage WHERE teacher_id = $1",
    )
    .bind(quiet)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(none, (0, 0, 0, 0));
}

#[tokio::test]
async fn a_prep_conversation_tied_to_a_unit_makes_it_the_recent_one() {
    let app = test_app!();
    let t = app.teacher("T-HOME-RECENT", "general").await;
    let first = app.create_unit(&t, "Older Unit").await;
    let second = app.create_unit(&t, "Newer Unit").await;
    assert_eq!(home(&app, &t).await["recent_unit"]["id"], second);
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title, unit_id, updated_at)
         VALUES ((SELECT teacher_id FROM units WHERE id = $1), 'Chat', $1, now() + interval '1 hour')
         RETURNING id",
    )
    .bind(first)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(id > 0);
    assert_eq!(home(&app, &t).await["recent_unit"]["id"], first);
}

/// A unit whose CoRe has one answered question, completed through the API.
async fn core_unit(app: &TestApp, t: &str, title: &str, q1: &str) -> i64 {
    let unit = app.create_unit(t, title).await;
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(t),
            json!({ "focuses": [{ "position": 1, "big_idea": "因果句", "responses": {
                "Q1": { "answer": q1, "status": "filled", "content_source": "self" } } }] }),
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

/// Starts a revision of `unit`, writes `q1` and completes it with `headline`.
async fn revise(app: &TestApp, t: &str, unit: i64, q1: &str, headline: &str) {
    let path = format!("/api/units/{unit}/core/revision");
    let (s, r) = app.post(&path, Some(t), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let focus = &r["version"]["focuses"][0];
    let (s, v) = app
        .put(
            &format!("{path}/draft"),
            Some(t),
            json!({ "focuses": [{ "id": focus["id"], "position": 1, "big_idea": "因果句", "responses": {
                "Q1": { "answer": q1, "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("{path}/complete"),
            Some(t),
            json!({ "headline": headline }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn a_completed_revision_fills_the_growth_card_and_turns_the_revise_step_done() {
    let app = test_app!();
    let t = app.teacher("T-HOME-REV", "general").await;
    let a = core_unit(&app, &t, "Unit A", "舊答案").await;
    app.create_lesson(&t, a, "A1").await;
    let h = home(&app, &t).await;
    assert_eq!(h["growth"], Value::Null);
    assert!(!step(&h, "revise")["done"].as_bool().unwrap());

    revise(&app, &t, a, "舊答案再加上新想法", "原來要補這句").await;
    let h = home(&app, &t).await;
    let g = &h["growth"];
    assert_eq!(
        (&g["unit_id"], &g["unit_title"]),
        (&json!(a), &json!("Unit A"))
    );
    assert_eq!(g["headline"], "原來要補這句");
    assert_eq!(g["question_id"], "Q1");
    assert_eq!(g["before"], "舊答案");
    assert_eq!(g["link"], Value::Null);
    let added: Vec<&str> = g["after"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "added")
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(added.concat(), "再加上新想法");

    // The unit is the recent one; its revise step is done and dated, and N/5 counts it.
    assert_eq!(h["recent_unit"]["id"], a);
    assert!(step(&h, "revise")["done"].as_bool().unwrap());
    assert!(step(&h, "revise")["at"].is_string());
    assert_eq!(h["recent_unit"]["done"], 3, "{h}");
}

#[tokio::test]
async fn units_with_a_completed_revision_are_not_counted_as_in_progress() {
    let app = test_app!();
    let t = app.teacher("T-HOME-REV2", "general").await;
    let revised = core_unit(&app, &t, "Revised", "舊").await;
    let waiting = core_unit(&app, &t, "Waiting", "舊").await;
    app.create_lesson(&t, revised, "R1").await;
    app.create_lesson(&t, waiting, "W1").await;
    revise(&app, &t, revised, "舊的新版本", "").await;
    // The most recently touched unit is the one shown; make it a third one.
    let recent = app.create_unit(&t, "Recent").await;
    app.create_lesson(&t, recent, "X1").await;
    touch(&app, recent).await;
    let h = home(&app, &t).await;
    assert_eq!(h["recent_unit"]["id"], recent);
    // Only the unit still waiting for its revision is "in progress".
    assert_eq!(h["other_units_in_progress"], 1, "{h}");
    // No headline written: the card falls back to the question's prompt.
    assert_eq!(h["growth"]["headline"], "你希望學生學會什麼？");
}
