//! 回報 (docs/COMMUNITY.md「回報」): a teacher reports a post on the wall, the PI decides. What
//! is never exposed: reports to the author or other teachers, the note to anyone but the PI,
//! the note's words to the research log.
#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::{count, usage};
use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};
use common::TestApp;

const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];
const SECRET_NOTE: &str = "SECRET-REPORT-NOTE-HERON 連結點開是別的網站";

async fn app_on() -> Option<TestApp> {
    let app = TestApp::new(|_| {}).await?;
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": true, "resources_enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    Some(app)
}

async fn switches(app: &TestApp, body: Value) {
    let pi = app.pi_token().await;
    let (s, v) = app
        .put("/api/admin/community-settings", Some(&pi), body)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn resource(app: &TestApp, t: &str, name: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/community/resources",
            Some(t),
            json!({"title": "資源", "body": "說明", "name": name, "shared": true}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

/// A generated worksheet shared on the wall; returns (worksheet id, post id).
async fn shared_worksheet(app: &TestApp, t: &str, name: &str) -> (i64, i64) {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({"material": {"title": "Sheet", "text": P.join("\n\n")}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet_jobs(t, id).await;
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": true, "name": name}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    (id, v["post_id"].as_i64().unwrap())
}

fn report_path(kind: &str, id: i64) -> String {
    format!("/api/community/{kind}/{id}/report")
}

#[tokio::test]
async fn a_report_is_stored_once_and_the_author_learns_nothing() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-RP-OWNER", "general").await;
    let a = app.teacher("T-RP-A", "general").await;
    let b = app.teacher("T-RP-B", "general").await;
    let pi = app.pi_token().await;
    let r = resource(&app, &owner, "anonymous").await;
    let (ws, ws_post) = shared_worksheet(&app, &owner, "anonymous").await;

    let before_detail = app
        .get(&format!("/api/community/resources/{r}"), Some(&owner))
        .await;
    let before_other = app
        .get(&format!("/api/community/resources/{r}"), Some(&b))
        .await;
    let before_preview = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&b))
        .await;
    let before_mine = app.get("/api/community/resources/mine", Some(&owner)).await;
    let before_ws_mine = app.get("/api/community/mine", Some(&owner)).await;

    // The note is optional; a first report answers {reported, already: false}.
    let (s, v) = app
        .post(
            &report_path("resources", r),
            Some(&a),
            json!({"reason": "broken_link", "note": SECRET_NOTE}),
        )
        .await;
    assert_eq!(
        (s, v),
        (StatusCode::OK, json!({"reported": true, "already": false}))
    );
    let (s, v) = app
        .post(
            &report_path("worksheets", ws),
            Some(&a),
            json!({"reason": "copyright"}),
        )
        .await;
    assert_eq!(
        (s, v),
        (StatusCode::OK, json!({"reported": true, "already": false}))
    );
    // Again, even with another reason: nothing stored, nothing logged, same answer shape.
    let (s, v) = app
        .post(
            &report_path("resources", r),
            Some(&a),
            json!({"reason": "inappropriate", "note": "again"}),
        )
        .await;
    assert_eq!(
        (s, v),
        (StatusCode::OK, json!({"reported": true, "already": true}))
    );
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM community_reports").await,
        2
    );
    assert_eq!(usage(&app, "community_report").await.len(), 2);

    // Nothing a teacher can read has changed, for the author or for anybody else.
    for (before, path, t) in [
        (
            &before_detail,
            format!("/api/community/resources/{r}"),
            &owner,
        ),
        (&before_other, format!("/api/community/resources/{r}"), &b),
        (
            &before_preview,
            format!("/api/community/worksheets/{ws}"),
            &b,
        ),
        (
            &before_mine,
            "/api/community/resources/mine".to_string(),
            &owner,
        ),
        (&before_ws_mine, "/api/community/mine".to_string(), &owner),
    ] {
        let after = app.get(&path, Some(t)).await;
        assert_eq!(after.0, StatusCode::OK);
        let text = after.1.to_string();
        assert!(
            !text.contains("report") && !text.contains("SECRET-REPORT"),
            "{path}"
        );
        // Same keys as before (view counters may differ in value, not in shape).
        let keys = |v: &Value| -> Vec<String> {
            v.as_object()
                .map_or(vec![], |o| o.keys().cloned().collect())
        };
        assert_eq!(keys(&before.1), keys(&after.1), "{path}");
    }

    // The PI sees counts by reason, the reporter's research id and the note.
    let (s, list) = app
        .get("/api/admin/community/posts?reported=true", Some(&pi))
        .await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let res = items.iter().find(|i| i["post_id"] == r).unwrap();
    assert_eq!(res["reports_open"], 1);
    assert!(res["worksheet_id"].is_null());
    let sheet = items.iter().find(|i| i["post_id"] == ws_post).unwrap();
    assert_eq!(sheet["worksheet_id"], ws);
    assert_eq!(
        res["report_reasons"],
        json!({"broken_link": 1, "inappropriate": 0, "copyright": 0})
    );
    assert!(res["last_reported_at"].is_string());
    let (s, rs) = app
        .get(
            &format!("/api/admin/community/posts/{r}/reports"),
            Some(&pi),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{rs}");
    let first = &rs["items"][0];
    assert_eq!(
        (
            first["reason"].as_str(),
            first["research_id"].as_str(),
            first["status"].as_str(),
            first["note"].as_str()
        ),
        (
            Some("broken_link"),
            Some("T-RP-A"),
            Some("open"),
            Some(SECRET_NOTE)
        )
    );
    // A post nobody reported has zeros and a null date, and the filter leaves it out.
    let other = resource(&app, &owner, "name").await;
    let (_, all) = app.get("/api/admin/community/posts", Some(&pi)).await;
    let quiet = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["post_id"] == other)
        .unwrap();
    assert_eq!(quiet["reports_open"], 0);
    assert!(quiet["last_reported_at"].is_null());
    let (_, only) = app
        .get("/api/admin/community/posts?reported=true", Some(&pi))
        .await;
    assert!(only["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["post_id"] != other));
}

#[tokio::test]
async fn who_may_report_what() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-RW-OWNER", "general").await;
    let other = app.teacher("T-RW-OTHER", "general").await;
    let r = resource(&app, &owner, "name").await;
    let (ws, ws_post) = shared_worksheet(&app, &owner, "name").await;
    let body = json!({"reason": "inappropriate"});

    // Not your own.
    for path in [report_path("resources", r), report_path("worksheets", ws)] {
        let (s, v) = app.post(&path, Some(&owner), body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    }
    // Reasons are fixed; the note is at most 300 characters; no other fields.
    for bad in [
        json!({"reason": "spam"}),
        json!({}),
        json!({"reason": "copyright", "text": "x"}),
    ] {
        let (s, v) = app
            .post(&report_path("resources", r), Some(&other), bad)
            .await;
        assert!(s.is_client_error() && s != StatusCode::NOT_FOUND, "{s} {v}");
    }
    let (s, _) = app
        .post(
            &report_path("resources", r),
            Some(&other),
            json!({"reason": "copyright", "note": "字".repeat(301)}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .post(
            &report_path("resources", r),
            Some(&other),
            json!({"reason": "copyright", "note": "字".repeat(300)}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM community_reports").await,
        1
    );

    // A worksheet's post is not a resource; unknown ids are 404.
    for path in [
        report_path("resources", ws_post),
        report_path("resources", 999_999),
        report_path("worksheets", 999_999),
    ] {
        let (s, _) = app.post(&path, Some(&other), body.clone()).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    let (s, _) = app
        .post(&report_path("resources", r), None, body.clone())
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Off the wall: withdrawn, hidden by the PI, or deleted. Same 404 as for a stranger.
    let gone = resource(&app, &owner, "name").await;
    let hidden = resource(&app, &owner, "name").await;
    let (s, _) = app
        .put(
            &format!("/api/community/resources/{gone}"),
            Some(&owner),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let pi = app.pi_token().await;
    let (s, _) = app
        .put(
            &format!("/api/admin/community/posts/{hidden}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    for id in [gone, hidden] {
        let (s, _) = app
            .post(&report_path("resources", id), Some(&other), body.clone())
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{ws}/share"),
            Some(&owner),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .post(&report_path("worksheets", ws), Some(&other), body)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_switches_and_the_daily_limit() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-RL-OWNER", "general").await;
    let me = app.teacher("T-RL-ME", "general").await;
    let mut posts = Vec::new();
    for _ in 0..11 {
        posts.push(resource(&app, &owner, "name").await);
    }
    let body = json!({"reason": "broken_link"});

    // Second switch off: resources are refused, worksheets still work.
    let (ws, _) = shared_worksheet(&app, &owner, "name").await;
    switches(&app, json!({"resources_enabled": false})).await;
    let (s, _) = app
        .post(&report_path("resources", posts[0]), Some(&me), body.clone())
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .post(&report_path("worksheets", ws), Some(&me), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK);
    switches(&app, json!({"enabled": false})).await;
    let (s, _) = app
        .post(&report_path("worksheets", ws), Some(&me), body.clone())
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    switches(&app, json!({"enabled": true, "resources_enabled": true})).await;

    // Ten a day (the worksheet above counts); the eleventh is a 409, a repeat is still answered.
    for id in &posts[..9] {
        let (s, v) = app
            .post(&report_path("resources", *id), Some(&me), body.clone())
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (s, v) = app
        .post(&report_path("resources", posts[9]), Some(&me), body.clone())
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        v["error"]["message"].as_str().unwrap().contains("10"),
        "{v}"
    );
    let (s, v) = app
        .post(&report_path("resources", posts[0]), Some(&me), body.clone())
        .await;
    assert_eq!((s, v["already"].as_bool()), (StatusCode::OK, Some(true)));
    // Reports older than a day stop counting.
    sqlx::query("UPDATE community_reports SET created_at = now() - interval '25 hours'")
        .execute(&app.db)
        .await
        .unwrap();
    let (s, v) = app
        .post(&report_path("resources", posts[9]), Some(&me), body)
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn the_pi_hides_or_dismisses_and_both_close_the_reports() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-RH-OWNER", "general").await;
    let a = app.teacher("T-RH-A", "general").await;
    let b = app.teacher("T-RH-B", "general").await;
    let pi = app.pi_token().await;
    let r1 = resource(&app, &owner, "name").await;
    let r2 = resource(&app, &owner, "name").await;
    for t in [&a, &b] {
        let (s, _) = app
            .post(
                &report_path("resources", r1),
                Some(t),
                json!({"reason": "copyright", "note": SECRET_NOTE}),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }
    let (s, _) = app
        .post(
            &report_path("resources", r2),
            Some(&a),
            json!({"reason": "broken_link"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let reports = |post: i64| format!("/api/admin/community/posts/{post}/reports");

    // Only the PI; a missing post is 404; an unknown action is refused.
    let (s, _) = app.get(&reports(r1), Some(&owner)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app
        .put(&reports(r1), Some(&a), json!({"action": "dismiss"}))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.get(&reports(999_999), Some(&pi)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .put(&reports(999_999), Some(&pi), json!({"action": "dismiss"}))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .put(&reports(r1), Some(&pi), json!({"action": "hide"}))
        .await;
    assert!(s.is_client_error());

    // Hiding closes the open reports in the same step; restoring does not reopen them.
    let (s, _) = app
        .put(
            &format!("/api/admin/community/posts/{r1}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, rs) = app.get(&reports(r1), Some(&pi)).await;
    let statuses: Vec<&str> = rs["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["hidden", "hidden"]);
    app.put(
        &format!("/api/admin/community/posts/{r1}/hidden"),
        Some(&pi),
        json!({"hidden": false}),
    )
    .await;
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM community_reports WHERE status = 'open'"
        )
        .await,
        1
    );

    // Dismissing closes what is open and says how many; again it is zero and logs nothing.
    let (s, v) = app
        .put(&reports(r2), Some(&pi), json!({"action": "dismiss"}))
        .await;
    assert_eq!((s, v), (StatusCode::OK, json!({"id": r2, "dismissed": 1})));
    let (_, v) = app
        .put(&reports(r2), Some(&pi), json!({"action": "dismiss"}))
        .await;
    assert_eq!(v["dismissed"], 0);
    let (_, list) = app
        .get("/api/admin/community/posts?reported=true", Some(&pi))
        .await;
    assert!(list["items"].as_array().unwrap().is_empty());
    assert_eq!(list["total"], 0);
    // A closed report still blocks a second report by the same teacher.
    let (_, v) = app
        .post(
            &report_path("resources", r2),
            Some(&a),
            json!({"reason": "broken_link"}),
        )
        .await;
    assert_eq!(v["already"], true);

    let resolved = usage(&app, "community_report_resolved").await;
    assert_eq!(
        resolved,
        [
            json!({"post_id": r1, "kind": "resource", "action": "hidden", "reports": 2}),
            json!({"post_id": r2, "kind": "resource", "action": "dismissed", "reports": 1}),
        ]
    );
}

#[tokio::test]
async fn research_events_have_ids_and_labels_never_the_note() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-RE-OWNER", "general").await;
    let a = app.teacher("T-RE-A", "general").await;
    let b = app.teacher("T-RE-B", "general").await;
    let r = resource(&app, &owner, "name").await;
    let (ws, ws_post) = shared_worksheet(&app, &owner, "name").await;
    app.post(
        &report_path("resources", r),
        Some(&a),
        json!({"reason": "copyright", "note": SECRET_NOTE}),
    )
    .await;
    app.post(
        &report_path("worksheets", ws),
        Some(&b),
        json!({"reason": "broken_link"}),
    )
    .await;
    let logged = usage(&app, "community_report").await;
    assert_eq!(
        logged,
        [
            json!({"post_id": r, "kind": "resource", "reason": "copyright", "has_note": true}),
            json!({"post_id": ws_post, "kind": "worksheet", "reason": "broken_link", "has_note": false}),
        ]
    );
    let everything = count(
        &app,
        "SELECT COUNT(*) FROM usage_logs WHERE payload::text LIKE '%SECRET-REPORT%'",
    )
    .await;
    assert_eq!(everything, 0);
}

/// The PI looking at a post (to decide on a report) is moderation, not a teacher's use of the
/// wall: no view is logged for her, while a teacher's look still is.
#[tokio::test]
async fn the_pis_look_at_a_post_is_not_logged_as_a_view() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-PV-OWNER", "general").await;
    let reader = app.teacher("T-PV-READER", "general").await;
    let pi = app.pi_token().await;
    let r = resource(&app, &owner, "name").await;
    let (ws, _) = shared_worksheet(&app, &owner, "name").await;
    for t in [&pi, &reader] {
        let (s, v) = app
            .get(&format!("/api/community/resources/{r}"), Some(t))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let (s, v) = app
            .get(&format!("/api/community/worksheets/{ws}"), Some(t))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    assert_eq!(usage(&app, "community_resource_view").await.len(), 1);
    assert_eq!(usage(&app, "community_view").await.len(), 1);
    let pis: i64 = count(
        &app,
        "SELECT count(*) FROM usage_logs u JOIN teachers t ON t.id = u.teacher_id
          WHERE t.role = 'pi' AND u.event IN ('community_view', 'community_resource_view')",
    )
    .await;
    assert_eq!(pis, 0);
}
