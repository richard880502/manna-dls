//! 首頁「完成設定」 (#313 B, docs/ONBOARDING.md §2): what a teacher has not set up yet is read from
//! her own data, and her 「不用了」 is kept on the account.
#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::usage;

async fn setup(app: &common::TestApp, t: &str) -> Value {
    let (s, v) = app.get("/api/me/setup", Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn ids(v: &Value) -> Vec<&str> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect()
}

fn done(v: &Value, id: &str) -> bool {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {v}"))["done"]
        .as_bool()
        .unwrap()
}

#[tokio::test]
async fn each_item_is_done_by_her_own_data_and_the_card_only_with_the_community() {
    let app = test_app!();
    let t = app.teacher("T-SETUP-1", "general").await;

    let v = setup(&app, &t).await;
    assert_eq!(v["dismissed"], false);
    // The community is off by default: no 我的名片 to set up.
    assert_eq!(ids(&v), vec!["about", "tags", "preferences", "habits"]);
    assert!(v["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["done"] == false));

    // 關於你 needs both the 稱呼 and the 開始任教學年度.
    app.put(
        "/api/me/display-name",
        Some(&t),
        json!({"display_name": "小林"}),
    )
    .await;
    assert!(!done(&setup(&app, &t).await, "about"));
    let year = manna_api::preferences::current_academic_year() - 2;
    let (s, v) = app
        .put(
            "/api/me/preferences",
            Some(&t),
            json!({"answers": {"teaching_start_year": year}, "skipped": false, "source": "onboarding"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = setup(&app, &t).await;
    assert!(done(&v, "about"));
    assert!(!done(&v, "preferences"), "P2–P5 are still open");

    let (s, v) = app
        .put("/api/me/tags", Some(&t), json!({"tags": ["高二英文"]}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(done(&setup(&app, &t).await, "tags"));

    let (s, v) = app
        .put(
            "/api/me/preferences",
            Some(&t),
            json!({"answers": {"teaching_start_year": year, "start_from": "goal",
                               "hardest": ["timing"], "ai_experience": "sometimes",
                               "detail": "concise"},
                   "skipped": false, "source": "settings"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(done(&setup(&app, &t).await, "preferences"));

    // With the community on, 我的名片 joins the list; opening it is not setting it up, saving is.
    let pi = app.pi_token().await;
    app.put(
        "/api/admin/community-settings",
        Some(&pi),
        json!({"enabled": true}),
    )
    .await;
    let v = setup(&app, &t).await;
    assert_eq!(
        ids(&v),
        vec!["about", "tags", "card", "preferences", "habits"]
    );
    assert!(!done(&v, "card"));
    let (s, _) = app.get("/api/community/my-card", Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!done(&setup(&app, &t).await, "card"));
    let (s, v) = app
        .put(
            "/api/community/my-card",
            Some(&t),
            json!({"intro": "", "show_intro": false, "stage": "", "show_stage": false,
                   "subject": "", "show_subject": false, "show_years": false, "card_tags": []}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let v = setup(&app, &t).await;
    assert!(done(&v, "card"));
    // 學習單設計習慣 come from confirmed memories only; none yet.
    assert!(!done(&v, "habits"));
}

#[tokio::test]
async fn not_needed_is_kept_on_the_account_and_can_be_taken_back() {
    let app = test_app!();
    let t = app.teacher("T-SETUP-2", "general").await;

    let (s, v) = app
        .put("/api/me/setup", Some(&t), json!({"dismissed": true}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["dismissed"], true);
    // Another device asks the server, so it is put away there too.
    assert_eq!(setup(&app, &t).await["dismissed"], true);
    // Saying it twice changes nothing and logs nothing new.
    app.put("/api/me/setup", Some(&t), json!({"dismissed": true}))
        .await;
    let logged = usage(&app, "setup_checklist_dismissed").await;
    assert_eq!(
        logged,
        vec![json!({"dismissed": true, "done": 0, "total": 4})]
    );

    let (s, v) = app
        .put("/api/me/setup", Some(&t), json!({"dismissed": false}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["dismissed"], false);
    assert_eq!(usage(&app, "setup_checklist_dismissed").await.len(), 2);

    // The body is checked like every other.
    let (s, _) = app
        .put(
            "/api/me/setup",
            Some(&t),
            json!({"dismissed": true, "x": 1}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app.get("/api/me/setup", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}
