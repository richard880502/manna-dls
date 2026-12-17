//! Phase 1.1 (docs/API.md「初次使用設定與備課菜單」): preferences, prep routes, platform
//! settings, lesson/step fields and AI context.

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::err_code;

fn answers(start_from: Value, hardest: Value, detail: Value, class_profile: &str) -> Value {
    json!({
        "experience": "3-9", "start_from": start_from, "hardest": hardest,
        "ai_experience": "sometimes", "detail": detail, "class_profile": class_profile
    })
}

async fn set_prefs(app: &common::TestApp, t: &str, answers: Value) -> Value {
    let (s, v) = app
        .put(
            "/api/me/preferences",
            Some(t),
            json!({ "answers": answers, "skipped": false, "source": "settings" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn labels(r: &Value) -> Vec<&str> {
    r["context"]
        .as_array()
        .unwrap_or_else(|| panic!("no context: {r}"))
        .iter()
        .map(|c| c["label"].as_str().unwrap())
        .collect()
}

fn context_preview<'a>(r: &'a Value, label: &str) -> &'a str {
    r["context"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap_or_else(|| panic!("no {label} in {}", r["context"]))["preview"]
        .as_str()
        .unwrap()
}

async fn snapshot(app: &common::TestApp, interaction_id: &Value) -> Value {
    sqlx::query_scalar("SELECT input_snapshot FROM ai_interactions WHERE id = $1")
        .bind(interaction_id.as_i64().unwrap())
        .fetch_one(&app.db)
        .await
        .unwrap()
}

// ---------------------------------------------------------------- preferences

#[tokio::test]
async fn preferences_versioning_and_skip() {
    let app = test_app!();
    let t = app.teacher("T-P1", "general").await;

    let (s, q) = app.get("/api/preferences/questions", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(q["question_set_version"], 2);
    let now = manna_api::preferences::current_academic_year();
    assert_eq!(q["current_academic_year"], now);
    let qs = q["questions"].as_array().unwrap();
    assert_eq!(qs.len(), 6);
    assert_eq!(qs[0]["prompt"], "你從哪一學年度開始擔任教師？");
    assert_eq!(qs[0]["options"], json!([]));
    assert_eq!(qs[1]["id"], "P2");
    assert_eq!(qs[1]["prompt"], "你通常從哪裡開始備課？");
    assert_eq!(
        qs[1]["options"][0],
        json!({ "value": "material", "label": "課文或教材" })
    );
    assert_eq!(qs[2]["multi"], true);
    assert_eq!(qs[2]["options"].as_array().unwrap().len(), 9);
    assert_eq!(
        qs[2]["options"][8],
        json!({ "value": "other", "label": "其它" })
    );
    assert_eq!(qs[5]["options"], json!([]));

    let (s, v) = app.get("/api/me/preferences", Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, Value::Null, "no onboarding yet");
    let (s, _) = app.get("/api/me/preferences", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Skipping the wizard still records a version.
    let empty = json!({ "experience": null, "teaching_start_year": null, "teaching_break_years": 0,
                        "start_from": null, "hardest": [], "hardest_other": "",
                        "ai_experience": null, "detail": null, "class_profile": "" });
    let (s, v1) = app
        .put(
            "/api/me/preferences",
            Some(&t),
            json!({ "answers": empty, "skipped": true, "source": "onboarding" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v1}");
    assert_eq!(v1["version_no"], 1);
    assert_eq!(v1["skipped"], true);
    assert_eq!(v1["source"], "onboarding");
    assert_eq!(v1["question_set_version"], 2);
    assert_eq!(v1["answers"], empty);
    assert!(v1["created_at"].is_string());

    let full = answers(
        json!("student"),
        json!(["differentiation", "goal", "differentiation"]),
        json!("concise"),
        "  高一普通班，程度落差大  ",
    );
    let v2 = set_prefs(&app, &t, full).await;
    assert_eq!(v2["version_no"], 2);
    assert_eq!(v2["skipped"], false);
    assert_eq!(v2["answers"]["hardest"], json!(["differentiation", "goal"]));
    assert_eq!(v2["answers"]["class_profile"], "高一普通班，程度落差大");
    let (_, latest) = app.get("/api/me/preferences", Some(&t)).await;
    assert_eq!(latest, v2);

    // Invalid values → 400, nothing stored.
    for bad in [
        json!({ "answers": { "start_from": "textbook" }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "hardest": ["time"] }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "detail": "long" }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "experience": "5" }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "colour": "red" }, "skipped": false, "source": "settings" }),
        json!({ "answers": {}, "skipped": false, "source": "admin" }),
        json!({ "answers": {}, "source": "settings" }),
        json!({ "answers": { "class_profile": "字".repeat(2001) }, "skipped": false, "source": "settings" }),
        // #287: 民國 60 up to this academic year; the break fits inside the years since.
        json!({ "answers": { "teaching_start_year": 59 }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "teaching_start_year": now + 1 }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "teaching_start_year": now - 3, "teaching_break_years": 4 }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "teaching_start_year": now - 3, "teaching_break_years": -1 }, "skipped": false, "source": "settings" }),
        json!({ "answers": { "teaching_start_year": "105" }, "skipped": false, "source": "settings" }),
        // #282: 其它 is at most 100 characters.
        json!({ "answers": { "hardest": ["other"], "hardest_other": "字".repeat(101) }, "skipped": false, "source": "settings" }),
    ] {
        let (s, v) = app.put("/api/me/preferences", Some(&t), bad.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad} → {v}");
        assert_eq!(err_code(&v), "bad_request");
    }

    // Append-only: both versions are kept unchanged.
    let rows: Vec<(i32, bool, String, Value)> = sqlx::query_as(
        "SELECT version_no, skipped, source, answers FROM teacher_preferences ORDER BY version_no",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, 1);
    assert!(rows[0].1);
    assert_eq!(rows[0].3, empty);
    assert_eq!(rows[1].2, "settings");

    // Preferences are per teacher.
    let other = app.teacher("T-P2", "general").await;
    let (_, v) = app.get("/api/me/preferences", Some(&other)).await;
    assert_eq!(v, Value::Null);

    // Preference-driven scaffold events are accepted.
    let (s, v) = app
        .post(
            "/api/scaffold-events",
            Some(&t),
            json!({ "scaffold_code": "SC-PREF", "action": "show",
                    "trigger": "preference:hardest=differentiation" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    for code in ["SC-MATERIAL", "SC-CONTEXT"] {
        let (s, _) = app
            .post(
                "/api/scaffold-events",
                Some(&t),
                json!({ "scaffold_code": code, "action": "expand" }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{code}");
    }
    let categories: Vec<(String, String)> = sqlx::query_as(
        "SELECT scaffold_code, category FROM scaffolds
          WHERE scaffold_code IN ('SC-MATERIAL', 'SC-PREF', 'SC-CONTEXT') ORDER BY scaffold_code",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        categories,
        vec![
            ("SC-CONTEXT".into(), "teacher_control_fading".into()),
            ("SC-MATERIAL".into(), "content_design_support".into()),
            ("SC-PREF".into(), "teacher_control_fading".into()),
        ]
    );
}

// ---------------------------------------------------------------- units

#[tokio::test]
async fn unit_defaults_follow_preferences() {
    let app = test_app!();
    let t = app.teacher("T-U1", "general").await;

    let (s, u) = app
        .post("/api/units", Some(&t), json!({ "title": "No prefs" }))
        .await;
    assert_eq!(s, StatusCode::OK, "{u}");
    assert_eq!(u["prep_route"], "goal");
    assert_eq!(u["class_profile"], "");

    set_prefs(
        &app,
        &t,
        answers(
            json!("material"),
            json!([]),
            json!(null),
            "高二普通班，程度中等",
        ),
    )
    .await;
    let (_, u) = app
        .post("/api/units", Some(&t), json!({ "title": "From prefs" }))
        .await;
    assert_eq!(u["prep_route"], "material");
    assert_eq!(u["class_profile"], "高二普通班，程度中等");

    // Explicit values win over preferences (an explicit empty profile too).
    let (_, u) = app
        .post(
            "/api/units",
            Some(&t),
            json!({ "title": "Explicit", "prep_route": "activity", "class_profile": "" }),
        )
        .await;
    assert_eq!(u["prep_route"], "activity");
    assert_eq!(u["class_profile"], "");

    let (s, v) = app
        .post(
            "/api/units",
            Some(&t),
            json!({ "title": "Bad", "prep_route": "textbook" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (_, list) = app.get("/api/units", Some(&t)).await;
    let routes: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["prep_route"].as_str().unwrap())
        .collect();
    assert_eq!(routes, vec!["activity", "material", "goal"]);
}

// ---------------------------------------------------------------- class profile carry-over (R3)

async fn create_unit_with(app: &common::TestApp, t: &str, body: Value) -> Value {
    let (s, u) = app.post("/api/units", Some(t), body).await;
    assert_eq!(s, StatusCode::OK, "{u}");
    u
}

async fn stored_source(app: &common::TestApp, unit_id: &Value) -> (Option<String>, Option<i64>) {
    sqlx::query_as(
        "SELECT class_profile_source, class_profile_source_unit_id FROM units WHERE id = $1",
    )
    .bind(unit_id.as_i64().unwrap())
    .fetch_one(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn first_unit_class_profile_falls_back_to_the_preference() {
    let app = test_app!();

    // No preference, no unit: nothing to carry over.
    let t = app.teacher("T-CP0", "general").await;
    let u = create_unit_with(&app, &t, json!({ "title": "Nothing yet" })).await;
    assert_eq!(u["class_profile"], "");
    assert_eq!(u["class_profile_source"], "none");
    assert_eq!(
        stored_source(&app, &u["id"]).await,
        (Some("none".into()), None)
    );

    // First unit with a preference answer: P6 is the default.
    let t = app.teacher("T-CP1", "general").await;
    set_prefs(
        &app,
        &t,
        answers(json!("goal"), json!([]), json!(null), "問卷：高一普通班"),
    )
    .await;
    let u = create_unit_with(&app, &t, json!({ "title": "First" })).await;
    assert_eq!(u["class_profile"], "問卷：高一普通班");
    assert_eq!(u["class_profile_source"], "preference");
    assert_eq!(
        stored_source(&app, &u["id"]).await,
        (Some("preference".into()), None)
    );
}

#[tokio::test]
async fn new_unit_class_profile_carries_over_from_the_previous_unit() {
    let app = test_app!();
    let t = app.teacher("T-CP2", "general").await;
    set_prefs(
        &app,
        &t,
        answers(json!("goal"), json!([]), json!(null), "問卷：高一普通班"),
    )
    .await;
    let first = create_unit_with(&app, &t, json!({ "title": "L2 分詞構句" })).await;
    assert_eq!(first["class_profile"], "問卷：高一普通班");
    // The teacher rewrites the profile on the first unit (persona B in docs/UX_REVIEW.md F4).
    let path = format!("/api/units/{}", first["id"]);
    let (s, _) = app
        .put(
            &path,
            Some(&t),
            json!({ "class_profile": "高二 207 普通班 34 人，用計時與角色卡比較順" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    // Second unit: the previous unit's profile, not the stale survey answer.
    let second = create_unit_with(&app, &t, json!({ "title": "L3 倒裝句" })).await;
    assert_eq!(
        second["class_profile"],
        "高二 207 普通班 34 人，用計時與角色卡比較順"
    );
    assert_eq!(second["class_profile_source"], "previous_unit");
    assert_eq!(
        stored_source(&app, &second["id"]).await,
        (Some("previous_unit".into()), first["id"].as_i64())
    );

    // Most recent wins; a later unit with an empty profile is skipped.
    let (s, _) = app
        .put(
            &format!("/api/units/{}", second["id"]),
            Some(&t),
            json!({ "class_profile": "第二單元改寫過的描述" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let blank = create_unit_with(
        &app,
        &t,
        json!({ "title": "Blank on purpose", "class_profile": "" }),
    )
    .await;
    assert_eq!(blank["class_profile"], "");
    let third = create_unit_with(&app, &t, json!({ "title": "L4 假設語氣" })).await;
    assert_eq!(third["class_profile"], "第二單元改寫過的描述");
    assert_eq!(
        stored_source(&app, &third["id"]).await,
        (Some("previous_unit".into()), second["id"].as_i64())
    );

    // Another teacher's units never leak in.
    let other = app.teacher("T-CP3", "general").await;
    create_unit_with(
        &app,
        &other,
        json!({ "title": "Other", "class_profile": "別人的班級" }),
    )
    .await;
    let fourth = create_unit_with(&app, &t, json!({ "title": "L5 關係子句" })).await;
    assert_eq!(fourth["class_profile"], "第二單元改寫過的描述");
    assert_eq!(
        stored_source(&app, &fourth["id"]).await,
        (Some("previous_unit".into()), third["id"].as_i64())
    );
}

#[tokio::test]
async fn explicit_class_profile_wins_over_the_carried_over_one() {
    let app = test_app!();
    let t = app.teacher("T-CP4", "general").await;
    create_unit_with(
        &app,
        &t,
        json!({ "title": "Earlier", "class_profile": "高一普通班 32 人" }),
    )
    .await;

    let u = create_unit_with(
        &app,
        &t,
        json!({ "title": "Edited", "class_profile": "  今年只有半班  " }),
    )
    .await;
    assert_eq!(u["class_profile"], "今年只有半班");
    assert_eq!(u["class_profile_source"], "teacher");
    assert_eq!(
        stored_source(&app, &u["id"]).await,
        (Some("teacher".into()), None)
    );

    // An explicit empty string is the teacher's choice too.
    let u = create_unit_with(&app, &t, json!({ "title": "Cleared", "class_profile": "" })).await;
    assert_eq!(u["class_profile"], "");
    assert_eq!(u["class_profile_source"], "teacher");

    let (s, v) = app
        .post(
            "/api/units",
            Some(&t),
            json!({ "title": "Too long", "class_profile": "字".repeat(2001) }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test]
async fn deleted_units_are_ignored_for_the_class_profile_default() {
    let app = test_app!();
    let t = app.teacher("T-CP5", "general").await;
    set_prefs(
        &app,
        &t,
        answers(json!("goal"), json!([]), json!(null), "問卷：高三選修"),
    )
    .await;
    let older = create_unit_with(
        &app,
        &t,
        json!({ "title": "Older", "class_profile": "較舊的單元描述" }),
    )
    .await;
    let newer = create_unit_with(
        &app,
        &t,
        json!({ "title": "Newer", "class_profile": "較新的單元描述" }),
    )
    .await;
    let soft_delete = |id: &Value| {
        sqlx::query("UPDATE units SET deleted_at = now() WHERE id = $1")
            .bind(id.as_i64().unwrap())
            .execute(&app.db)
    };

    soft_delete(&newer["id"]).await.unwrap();
    let u = create_unit_with(&app, &t, json!({ "title": "After delete" })).await;
    assert_eq!(u["class_profile"], "較舊的單元描述");
    assert_eq!(
        stored_source(&app, &u["id"]).await,
        (Some("previous_unit".into()), older["id"].as_i64())
    );

    // With every unit that had a profile deleted, the preference is the fallback again.
    soft_delete(&older["id"]).await.unwrap();
    soft_delete(&u["id"]).await.unwrap();
    let u = create_unit_with(&app, &t, json!({ "title": "Fresh start" })).await;
    assert_eq!(u["class_profile"], "問卷：高三選修");
    assert_eq!(u["class_profile_source"], "preference");
    assert_eq!(
        stored_source(&app, &u["id"]).await,
        (Some("preference".into()), None)
    );
}

#[tokio::test]
async fn prep_route_changes_are_logged_and_locked_when_disabled() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let t = app.teacher("T-U2", "general").await;
    let unit = app.create_unit(&t, "Unit route").await;
    let path = format!("/api/units/{unit}");

    let (s, u) = app
        .put(&path, Some(&t), json!({ "prep_route": "student" }))
        .await;
    assert_eq!(s, StatusCode::OK, "{u}");
    assert_eq!(u["prep_route"], "student");
    assert_eq!(u["title"], "Unit route", "absent fields are unchanged");
    // Re-sending the current route is not a change.
    let (s, _) = app
        .put(
            &path,
            Some(&t),
            json!({ "prep_route": "student", "title": "改名" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let logs: Vec<(String, Value)> =
        sqlx::query_as("SELECT event, payload FROM usage_logs WHERE event = 'prep_route_changed'")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(
        logs,
        vec![(
            "prep_route_changed".to_string(),
            json!({ "unit_id": unit, "from": "goal", "to": "student" })
        )]
    );

    let (s, u) = app
        .put(
            &path,
            Some(&t),
            json!({ "class_profile": "  三十人，口說較弱 " }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(u["class_profile"], "三十人，口說較弱");
    assert_eq!(u["title"], "改名");
    let (s, _) = app.put(&path, Some(&t), json!({ "title": " " })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .put(&path, Some(&t), json!({ "prep_route": "nope" }))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let other = app.teacher("T-U3", "general").await;
    let (s, _) = app
        .put(&path, Some(&other), json!({ "prep_route": "goal" }))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Admin settings: PI only.
    let (s, v) = app.get("/api/admin/settings", Some(&t)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(err_code(&v), "forbidden");
    let (s, _) = app
        .put(
            "/api/admin/settings",
            Some(&t),
            json!({ "route_choice_enabled": false }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.get("/api/admin/settings", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, v) = app.get("/api/admin/settings", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        v,
        json!({ "route_choice_enabled": true, "registration_open": true })
    );
    let (s, v) = app
        .put(
            "/api/admin/settings",
            Some(&pi),
            json!({ "route_choice_enabled": false }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({ "route_choice_enabled": false, "registration_open": true })
    );
    let (_, cfg) = app.get("/api/config", None).await;
    assert_eq!(cfg["route_choice_enabled"], false);
    let (s, _) = app
        .put(
            "/api/admin/settings",
            Some(&pi),
            json!({ "route_choice_enabled": "no" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let setting_logs: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM usage_logs WHERE event = 'setting_changed'")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(
        setting_logs,
        vec![json!({ "key": "route_choice_enabled", "from": true, "to": false })]
    );

    // Disabled: changing the route → 409; the same route and other fields still save.
    let (s, v) = app
        .put(&path, Some(&t), json!({ "prep_route": "activity" }))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_code(&v), "conflict");
    let (_, u) = app.get(&path, Some(&t)).await;
    assert_eq!(u["prep_route"], "student");
    let (s, u) = app
        .put(
            &path,
            Some(&t),
            json!({ "prep_route": "student", "class_profile": "改過" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{u}");
    assert_eq!(u["class_profile"], "改過");
    let n: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM usage_logs WHERE event = 'prep_route_changed'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(n, 1, "refused changes are not logged");

    // New units are always goal-first while disabled, whatever was asked or preferred.
    set_prefs(
        &app,
        &t,
        answers(json!("material"), json!([]), json!(null), ""),
    )
    .await;
    let (_, u) = app
        .post(
            "/api/units",
            Some(&t),
            json!({ "title": "Locked", "prep_route": "activity" }),
        )
        .await;
    assert_eq!(u["prep_route"], "goal");
    let (_, u) = app
        .post("/api/units", Some(&t), json!({ "title": "Locked 2" }))
        .await;
    assert_eq!(u["prep_route"], "goal");

    // Re-enabled.
    app.put(
        "/api/admin/settings",
        Some(&pi),
        json!({ "route_choice_enabled": true }),
    )
    .await;
    let (s, u) = app
        .put(&path, Some(&t), json!({ "prep_route": "activity" }))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(u["prep_route"], "activity");
}

// ---------------------------------------------------------------- lessons

#[tokio::test]
async fn lesson_update_step_fields_and_effective_class_profile() {
    let app = test_app!();
    let t = app.teacher("T-L1", "general").await;
    let (_, unit) = app
        .post(
            "/api/units",
            Some(&t),
            json!({ "title": "Unit L", "class_profile": "高二普通班，程度中等" }),
        )
        .await;
    let unit_id = unit["id"].as_i64().unwrap();
    let lid = app.create_lesson(&t, unit_id, "L1").await;
    let path = format!("/api/lessons/{lid}");

    let (_, d) = app.get(&path, Some(&t)).await;
    assert_eq!(d["effective_class_profile"], "高二普通班，程度中等");
    assert_eq!(d["my_example"], "");
    assert_eq!(d["class_description"], "");

    let (s, d) = app
        .put(
            &path,
            Some(&t),
            json!({ "class_description": "今天只有半班", "my_example": "我的舊學習單：Not only 句型重組" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{d}");
    assert_eq!(
        d["class_description"], "今天只有半班",
        "the stored value is kept"
    );
    assert_eq!(
        d["effective_class_profile"], "高二普通班，程度中等",
        "a lesson description no longer overrides (it is not shown to teachers)"
    );
    assert_eq!(d["my_example"], "我的舊學習單：Not only 句型重組");
    assert_eq!(d["title"], "L1");
    assert!(
        d.get("versions_count").is_some(),
        "PUT returns LessonDetail"
    );

    let (_, d) = app
        .put(
            &path,
            Some(&t),
            json!({ "lesson_date": "2026-12-01", "title": "L1 改" }),
        )
        .await;
    assert_eq!(d["lesson_date"], "2026-12-01");
    assert_eq!(d["title"], "L1 改");
    assert_eq!(
        d["my_example"], "我的舊學習單：Not only 句型重組",
        "absent → unchanged"
    );
    let (_, d) = app
        .put(&path, Some(&t), json!({ "title": "L1 再改" }))
        .await;
    assert_eq!(d["lesson_date"], "2026-12-01", "absent date is kept");
    let (_, d) = app
        .put(&path, Some(&t), json!({ "lesson_date": null }))
        .await;
    assert_eq!(d["lesson_date"], Value::Null, "null clears the date");
    for bad in [
        json!({ "title": "" }),
        json!({ "lesson_date": "2026/12/01" }),
    ] {
        let (s, _) = app.put(&path, Some(&t), bad.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }

    // The unit's profile follows unit edits.
    let (_, d) = app
        .put(&path, Some(&t), json!({ "class_description": "" }))
        .await;
    assert_eq!(d["effective_class_profile"], "高二普通班，程度中等");
    app.put(
        &format!("/api/units/{unit_id}"),
        Some(&t),
        json!({ "class_profile": "高二技藝班" }),
    )
    .await;
    let (_, d) = app.get(&path, Some(&t)).await;
    assert_eq!(d["effective_class_profile"], "高二技藝班");

    // 我的範例 is overwritten in place: clearing it leaves nothing in the database.
    let (_, d) = app.put(&path, Some(&t), json!({ "my_example": "" })).await;
    assert_eq!(d["my_example"], "");
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM lessons WHERE my_example LIKE '%舊學習單%'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(left, 0);

    // Step fields round-trip.
    let (s, v) = app
        .post(
            &format!("{path}/versions"),
            Some(&t),
            json!({ "objective": "學生能用倒裝句", "steps": [
                { "position": 1, "activity_type": "全班講解", "icap_level": "passive", "content": "說明句型",
                  "duration_min": 10, "support_note": "提供句型框架", "extension_note": "改寫成正式語氣" },
                { "position": 2, "activity_type": "配對討論", "icap_level": null, "content": "兩兩造句" }
            ] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["steps"][0]["duration_min"], 10);
    assert_eq!(v["steps"][1]["duration_min"], Value::Null);
    assert_eq!(v["steps"][1]["support_note"], "");
    let (_, d) = app.get(&path, Some(&t)).await;
    let step = &d["latest_version"]["steps"][0];
    assert_eq!(step["duration_min"], 10);
    assert_eq!(step["support_note"], "提供句型框架");
    assert_eq!(step["extension_note"], "改寫成正式語氣");
    assert_eq!(d["latest_version"]["steps"][1]["extension_note"], "");
    for d in [-1, 601] {
        let (s, _) = app
            .post(
                &format!("{path}/versions"),
                Some(&t),
                json!({ "objective": "o", "steps": [{ "position": 1, "icap_level": null, "duration_min": d }] }),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "duration {d}");
    }

    let (_, list) = app
        .get(&format!("/api/units/{unit_id}/lessons"), Some(&t))
        .await;
    assert!(list[0].get("my_example").is_some());
    let other = app.teacher("T-L2", "general").await;
    let (s, _) = app.put(&path, Some(&other), json!({ "title": "x" })).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------- AI behaviour

#[tokio::test]
async fn start_year_replaces_the_old_bracket_which_stays_in_history() {
    let app = test_app!();
    let t = app.teacher("T-P1-YEAR", "general").await;
    let now = manna_api::preferences::current_academic_year();
    // Saved under question set 1: the bracket is carried while no start year is given.
    let v1 = set_prefs(&app, &t, json!({ "experience": "0-2" })).await;
    assert_eq!(v1["answers"]["experience"], "0-2");
    let v2 = set_prefs(
        &app,
        &t,
        json!({ "experience": "0-2", "teaching_break_years": 3, "detail": "concise" }),
    )
    .await;
    assert_eq!(v2["answers"]["experience"], "0-2");
    assert_eq!(
        v2["answers"]["teaching_break_years"], 0,
        "break years only count with a start year"
    );
    let v3 = set_prefs(
        &app,
        &t,
        json!({ "experience": "0-2", "teaching_start_year": now, "hardest": ["timing", "other"],
                "hardest_other": "  寫教案  " }),
    )
    .await;
    assert_eq!(v3["answers"]["experience"], Value::Null);
    assert_eq!(v3["answers"]["teaching_start_year"], now);
    assert_eq!(v3["answers"]["hardest_other"], "寫教案");
    let v4 = set_prefs(
        &app,
        &t,
        json!({ "teaching_start_year": now, "hardest": ["timing"], "hardest_other": "寫教案" }),
    )
    .await;
    assert_eq!(
        v4["answers"]["hardest_other"], "",
        "其它 text goes with the option"
    );
    let kept: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT p.answers ->> 'experience' FROM teacher_preferences p
           JOIN teachers t ON t.id = p.teacher_id
          WHERE t.research_id = 'T-P1-YEAR' ORDER BY p.version_no",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(kept, [Some("0-2".into()), Some("0-2".into()), None, None]);
}

#[tokio::test]
async fn core_assist_uses_class_profile_and_goal_emphasis() {
    let app = test_app!();
    let t = app.teacher("T-C1", "general").await;
    set_prefs(
        &app,
        &t,
        answers(
            json!("goal"),
            json!(["goal"]),
            json!("medium"),
            "高三升學班",
        ),
    )
    .await;
    let unit = app.create_unit(&t, "Unit goal").await;
    let (_, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(&t),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句的語氣", "responses": {
                "Q1": { "answer": "學生能用倒裝句", "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    let focus = core["focuses"][0]["id"].as_i64().unwrap();
    let assist = |level: u8| json!({ "unit_id": unit, "focus_id": focus, "question_id": "Q1", "level": level });

    let (_, r) = app.post("/api/core/assist", Some(&t), assist(2)).await;
    assert_eq!(r["status"], "shown", "{r}");
    assert!(r["output"]["text"]
        .as_str()
        .unwrap()
        .contains("選這篇課文或教材的理由"));
    assert_eq!(context_preview(&r, "班級特性"), "高三升學班");
    // Layer 2 sends nothing of this unit (#286).
    let ls = labels(&r);
    assert!(!ls.contains(&"可以遷移到新情境的重要概念"), "{ls:?}");
    assert!(!ls.contains(&"Q1 目前寫的內容"), "{ls:?}");
    assert!(context_preview(&r, "你的備課偏好").contains("選文理由"));
    let snap = snapshot(&app, &r["interaction_id"]).await;
    assert_eq!(snap["prompt"]["key"], "core_assist_l2");
    assert_eq!(snap["preferences"]["hardest"], json!(["goal"]));
    // #287: no start year yet, so AI keeps the old P1 bracket.
    assert_eq!(snap["preferences"]["experience_band"], "3-9");
    assert_eq!(snap["preferences"]["experience_from"], "legacy");
    let latest: (i32,) = sqlx::query_as(
        "SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'core_assist_l2'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(snap["prompt"]["version_no"], latest.0);
    let system = snap["prompt"]["system"].as_str().unwrap();
    assert!(system.contains("選這篇課文或教材的理由"));
    assert!(system.contains("語言以外的內容目標"));
    assert!(system.contains("三句以內"));
    assert!(snap["prompt"]["user"]
        .as_str()
        .unwrap()
        .contains("班級特性：高三升學班"));
    assert!(
        !snap["prompt"]["user"]
            .as_str()
            .unwrap()
            .contains("倒裝句的語氣"),
        "layer 2 gets nothing of the unit"
    );

    // Levels 1 and 3: class profile and length are in the prompt.
    for level in [1u8, 3] {
        let (_, r) = app.post("/api/core/assist", Some(&t), assist(level)).await;
        assert_eq!(r["status"], "shown", "{r}");
        assert!(labels(&r).contains(&"班級特性"));
        let snap = snapshot(&app, &r["interaction_id"]).await;
        let latest: (i32,) =
            sqlx::query_as("SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = $1")
                .bind(format!("core_assist_l{level}"))
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(snap["prompt"]["version_no"], latest.0);
        let user = snap["prompt"]["user"].as_str().unwrap();
        assert!(user.contains("班級特性：高三升學班"), "{user}");
        let system = snap["prompt"]["system"].as_str().unwrap();
        assert!(
            system.contains("回覆長度：適中") || user.contains("回覆長度：適中"),
            "{system}\n{user}"
        );
        assert!(!user.contains("選這篇課文"), "emphasis is level 2 only");
    }

    // Without 學習目標 in P3, level 2 is not steered.
    set_prefs(
        &app,
        &t,
        answers(json!("goal"), json!(["worksheet"]), json!(null), ""),
    )
    .await;
    let (_, r) = app.post("/api/core/assist", Some(&t), assist(2)).await;
    assert_eq!(r["status"], "shown", "{r}");
    assert!(!r["output"]["text"].as_str().unwrap().contains("選這篇課文"));
    let snap = snapshot(&app, &r["interaction_id"]).await;
    assert!(!snap["prompt"]["system"]
        .as_str()
        .unwrap()
        .contains("選這篇課文或教材的理由"));
}

#[tokio::test]
async fn core_help_layers_send_nothing_of_the_unit() {
    let app = test_app!();
    let t = app.teacher("T-C2", "general").await;
    let unit = app.create_unit(&t, "Malala Unit").await;
    let (_, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(&t),
            json!({ "focuses": [{ "position": 1, "big_idea": "Malala 為教育發聲", "responses": {
                "Q1": { "answer": "學生能說出 Malala 的主張", "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    let focus = core["focuses"][0]["id"].as_i64().unwrap();
    let assist = |level: u8| json!({ "unit_id": unit, "focus_id": focus, "question_id": "Q1", "level": level });

    // Layers 1 and 2 (#286): the question only, nothing of this unit.
    for level in [1u8, 2] {
        let (_, r) = app.post("/api/core/assist", Some(&t), assist(level)).await;
        assert_eq!(r["status"], "shown", "{r}");
        let snap = snapshot(&app, &r["interaction_id"]).await;
        for part in ["user", "system"] {
            let text = snap["prompt"][part].as_str().unwrap();
            assert!(!text.contains("Malala"), "level {level} {part}: {text}");
        }
        let ls = labels(&r);
        for label in [
            "可以遷移到新情境的重要概念",
            "Q1 目前寫的內容",
            "同一個概念的其他題",
        ] {
            assert!(!ls.contains(&label), "{ls:?}");
        }
        assert_eq!(ls.last(), Some(&"你的備課偏好"), "{ls:?}");
    }

    // Level 3 is a follow-up on the teacher's own text, so the unit comes back.
    let (_, r) = app.post("/api/core/assist", Some(&t), assist(3)).await;
    assert_eq!(r["status"], "shown", "{r}");
    assert_eq!(
        context_preview(&r, "可以遷移到新情境的重要概念"),
        "Malala 為教育發聲"
    );
}
