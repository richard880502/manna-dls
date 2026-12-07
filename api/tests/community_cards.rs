//! 老師名片 (#313, docs/COMMUNITY.md「名片」): the name a shared post carries, the card behind
//! it, what its owner turns on, and what the PI may hide.
#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::usage;
use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};

/// Strings that only exist in the owner's private things: none may ever reach another teacher.
const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];

async fn simple_worksheet(app: &common::TestApp, t: &str, title: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({"material": {"title": title, "text": P.join("\n\n")}}),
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
            &format!("/api/worksheets/{id}"),
            Some(t),
            json!({"title": title}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    id
}

async fn switch(app: &common::TestApp, on: bool) {
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": on}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn share(app: &common::TestApp, t: &str, id: i64, name: &str, remix: bool) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": true, "name": name, "allow_remix": remix}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["shared"], true);
}

async fn explore(app: &common::TestApp, t: &str, query: &str) -> Value {
    let (s, v) = app
        .get(&format!("/api/community/worksheets{query}"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

#[tokio::test]
async fn a_named_post_links_to_its_card_and_an_anonymous_one_to_nothing() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-1", "general").await;
    let reader = app.teacher("T-CARD-1R", "general").await;
    switch(&app, true).await;

    let a = simple_worksheet(&app, &owner, "地形的教案").await;
    let b = simple_worksheet(&app, &owner, "水文的教案").await;
    share(&app, &owner, a, "code", true).await;
    share(&app, &owner, b, "anonymous", true).await;

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let on_wall = items.iter().find(|i| i["id"].as_i64() == Some(a)).unwrap();
    let anon = items.iter().find(|i| i["id"].as_i64() == Some(b)).unwrap();

    assert_eq!(on_wall["owner_name"], json!("T-CARD-1"));
    let key = on_wall["owner_key"]
        .as_str()
        .expect("a named post carries the key of its card");
    assert_eq!(key.len(), 32);
    assert!(key.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(anon["owner_key"].is_null());

    // The preview of the same worksheet points at the same card.
    let (s, v) = app
        .get(&format!("/api/community/worksheets/{a}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["owner_key"], json!(key));

    let (s, card) = app
        .get(&format!("/api/community/teachers/{key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert_eq!(card["key"], json!(key));
    assert_eq!(card["name"], json!("T-CARD-1"));
    assert_eq!(card["kind"], json!("code"));
    assert_eq!(card["is_mine"], json!(false));
    assert!(card["profile"].is_null());
    assert_eq!(card["worksheets"], json!(1));
    assert!(!card.to_string().contains("teacher_id"));

    let (s, list) = app
        .get(
            &format!("/api/community/teachers/{key}/worksheets"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{list}");
    assert_eq!(list["total"], json!(1));
    let ids: Vec<i64> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![a]);
    assert!(!list.to_string().contains("teacher_id"));

    // The owner sees the same card, marked as hers.
    let (s, mine) = app
        .get(&format!("/api/community/teachers/{key}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK, "{mine}");
    assert_eq!(mine["is_mine"], json!(true));

    let views = usage(&app, "community_card_view").await;
    assert_eq!(views.len(), 2);
    assert_eq!(views[0]["own"], json!(false));
    assert_eq!(views[1]["own"], json!(true));
    for payload in &views {
        assert!(payload["card_id"].is_i64());
        assert_eq!(payload["kind"], json!("code"));
        // The log names the card, never the teacher behind it.
        assert!(!payload.to_string().contains("T-CARD-1"));
    }

    let (s, v) = app
        .get(
            "/api/community/teachers/ffffffffffffffffffffffffffffffff",
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(v["error"]["message"], json!("找不到這張名片。"));
}

#[tokio::test]
async fn the_code_card_and_the_surname_card_never_meet() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-2", "general").await;
    let reader = app.teacher("T-CARD-2R", "general").await;
    switch(&app, true).await;

    let (s, v) = app
        .put("/api/me/surname", Some(&owner), json!({"surname": "王"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let a = simple_worksheet(&app, &owner, "板塊的教案").await;
    let b = simple_worksheet(&app, &owner, "海岸的教案").await;
    share(&app, &owner, a, "code", true).await;
    share(&app, &owner, b, "surname", true).await;

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let code_key = items.iter().find(|i| i["id"].as_i64() == Some(a)).unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();
    let surname_key = items.iter().find(|i| i["id"].as_i64() == Some(b)).unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(code_key, surname_key);

    let (s, code_card) = app
        .get(
            &format!("/api/community/teachers/{code_key}"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{code_card}");
    assert_eq!(code_card["name"], json!("T-CARD-2"));
    assert_eq!(code_card["kind"], json!("code"));
    let (s, code_list) = app
        .get(
            &format!("/api/community/teachers/{code_key}/worksheets"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{code_list}");
    assert_eq!(code_list["total"], json!(1));
    assert_eq!(code_list["items"][0]["id"], json!(a));

    let (s, sur_card) = app
        .get(
            &format!("/api/community/teachers/{surname_key}"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{sur_card}");
    assert_eq!(sur_card["name"], json!("王老師"));
    assert_eq!(sur_card["kind"], json!("surname"));
    let (s, sur_list) = app
        .get(
            &format!("/api/community/teachers/{surname_key}/worksheets"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{sur_list}");
    assert_eq!(sur_list["total"], json!(1));
    assert_eq!(sur_list["items"][0]["id"], json!(b));

    // One card never lists the other's works, and never leaks the other name or key.
    let surname_side = format!("{sur_card}{sur_list}");
    assert!(!surname_side.contains("T-CARD-2"));
    assert!(!surname_side.contains(&code_key));
    let code_side = format!("{code_card}{code_list}");
    assert!(!code_side.contains("王老師"));
    assert!(!code_side.contains(&surname_key));

    let (s, v) = app
        .put("/api/me/surname", Some(&owner), json!({"surname": null}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, v) = app
        .get(
            &format!("/api/community/teachers/{surname_key}"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(v["error"]["message"], json!("找不到這張名片。"));

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let b_now = items.iter().find(|i| i["id"].as_i64() == Some(b)).unwrap();
    assert!(b_now["owner_key"].is_null());
}

#[tokio::test]
async fn my_card_starts_private_and_shows_only_what_she_turns_on() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-3", "general").await;
    let reader = app.teacher("T-CARD-3R", "general").await;
    let pi = app.pi_token().await;
    switch(&app, true).await;

    let (s, v) = app.get("/api/community/my-card", Some(&owner)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["research_id"], json!("T-CARD-3"));
    assert_eq!(v["show_intro"], json!(false));
    assert_eq!(v["show_stage"], json!(false));
    assert_eq!(v["show_subject"], json!(false));
    assert_eq!(v["show_years"], json!(false));
    assert!(v["surname_key"].is_null());
    assert!(v["years"].is_null());
    assert_eq!(v["hidden"], json!(false));

    let (s, v) = app
        .put("/api/me/surname", Some(&owner), json!({"surname": "王"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, v) = app
        .put(
            "/api/me/tags",
            Some(&owner),
            json!({"tags": ["高二英文", "閱讀"]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let tags = v["tags"].as_array().unwrap().clone();
    assert_eq!(tags.len(), 2);
    let first_tag = tags[0]["id"].clone();
    let first_label = tags[0]["label"].as_str().unwrap().to_string();

    let year = manna_api::preferences::current_academic_year() - 5;
    let (s, v) = app
        .put(
            "/api/me/preferences",
            Some(&owner),
            json!({"answers": {"teaching_start_year": year}, "skipped": false, "source": "settings"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, v) = app.get("/api/community/my-card", Some(&owner)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["surname_key"].as_str().is_some());
    assert_eq!(v["years"], json!("4–7 年"));

    let sur_ws = simple_worksheet(&app, &owner, "繪本的教案").await;
    let code_ws = simple_worksheet(&app, &owner, "單字的教案").await;
    share(&app, &owner, sur_ws, "surname", true).await;
    share(&app, &owner, code_ws, "code", true).await;

    // The stage is typed but stays off the card; only the intro and the years go out.
    let body = json!({
        "intro": "喜歡用繪本帶閱讀",
        "show_intro": true,
        "stage": "國中",
        "show_stage": false,
        "subject": "英文",
        "show_subject": false,
        "show_years": true,
        "card_tags": [first_tag],
    });
    let (s, v) = app
        .put("/api/community/my-card", Some(&owner), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["years"], json!("4–7 年"));
    // Every tag is listed, each saying whether it is on the card.
    assert_eq!(v["tags"].as_array().unwrap().len(), 2);
    assert_eq!(v["tags"][0]["on_card"], json!(true));
    assert_eq!(v["tags"][1]["on_card"], json!(false));

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let sur_key = items
        .iter()
        .find(|i| i["id"].as_i64() == Some(sur_ws))
        .unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();
    let code_key = items
        .iter()
        .find(|i| i["id"].as_i64() == Some(code_ws))
        .unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();

    let (s, card) = app
        .get(&format!("/api/community/teachers/{sur_key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert_eq!(
        card["profile"],
        json!({
            "intro": "喜歡用繪本帶閱讀",
            "stage": null,
            "subject": null,
            "years": "4–7 年",
            "tags": [first_label],
        })
    );

    let (s, code_card) = app
        .get(
            &format!("/api/community/teachers/{code_key}"),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{code_card}");
    assert!(code_card["profile"].is_null());

    let logs = usage(&app, "community_card_settings_changed").await;
    assert_eq!(logs.len(), 1);
    assert!(!logs[0].to_string().contains("繪本"));

    // Saving the very same words again changes nothing others would see.
    let (s, v) = app.put("/api/community/my-card", Some(&owner), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        usage(&app, "community_card_settings_changed").await.len(),
        1
    );

    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"resources_enabled": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, card) = app
        .get(&format!("/api/community/teachers/{sur_key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert_eq!(
        card["profile"],
        json!({"intro": null, "stage": null, "subject": null, "years": "4–7 年", "tags": []})
    );

    let (s, v) = app.get("/api/community/my-card", Some(&owner)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["text_shown"], json!(false));
}

#[tokio::test]
async fn my_card_refuses_bad_words_and_tags_that_are_not_hers() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-4", "general").await;
    let (other, _) = app.teacher_with_id("T-CARD-4B", "general").await;
    switch(&app, true).await;

    let (s, v) = app
        .put("/api/me/tags", Some(&other), json!({"tags": ["國中數學"]}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let foreign_tag = v["tags"][0]["id"].clone();

    let (s, v) = app
        .put(
            "/api/community/my-card",
            Some(&owner),
            json!({"intro": "字".repeat(61), "show_intro": true, "stage": "", "show_stage": false, "subject": "", "show_subject": false, "show_years": false, "card_tags": []}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = app
        .put(
            "/api/community/my-card",
            Some(&owner),
            json!({"intro": "", "show_intro": false, "stage": "a\nb", "show_stage": true, "subject": "", "show_subject": false, "show_years": false, "card_tags": []}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = app
        .put(
            "/api/community/my-card",
            Some(&owner),
            json!({"intro": "", "show_intro": false, "stage": "", "show_stage": false, "subject": "", "show_subject": false, "show_years": false, "card_tags": [foreign_tag]}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A refused body stores nothing at all.
    let (s, v) = app.get("/api/community/my-card", Some(&owner)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["intro"].as_str().unwrap_or("").trim().is_empty());
    assert!(v["stage"].as_str().unwrap_or("").trim().is_empty());
    assert!(v["subject"].as_str().unwrap_or("").trim().is_empty());
    assert_eq!(v["show_intro"], json!(false));
    assert_eq!(v["show_stage"], json!(false));
    assert_eq!(v["show_subject"], json!(false));
    assert_eq!(v["tags"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn reports_reach_the_pi_who_can_hide_the_personal_part() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-5", "general").await;
    let reader = app.teacher("T-CARD-5R", "general").await;
    let pi = app.pi_token().await;
    switch(&app, true).await;

    let (s, v) = app
        .put("/api/me/surname", Some(&owner), json!({"surname": "王"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let sur_ws = simple_worksheet(&app, &owner, "洋流的教案").await;
    let code_ws = simple_worksheet(&app, &owner, "岩層的教案").await;
    share(&app, &owner, sur_ws, "surname", true).await;
    share(&app, &owner, code_ws, "code", true).await;

    let body = json!({
        "intro": "帶學生看海岸線",
        "show_intro": true,
        "stage": "",
        "show_stage": false,
        "subject": "",
        "show_subject": false,
        "show_years": false,
        "card_tags": [],
    });
    let (s, v) = app
        .put("/api/community/my-card", Some(&owner), body.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let sur_key = items
        .iter()
        .find(|i| i["id"].as_i64() == Some(sur_ws))
        .unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();
    let code_key = items
        .iter()
        .find(|i| i["id"].as_i64() == Some(code_ws))
        .unwrap()["owner_key"]
        .as_str()
        .unwrap()
        .to_string();

    let (s, v) = app
        .post(
            &format!("/api/community/teachers/{sur_key}/report"),
            Some(&reader),
            json!({"note": "這張名片讓我有點困惑"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["reported"], json!(true));
    assert_eq!(v["already"], json!(false));

    let (s, v) = app
        .post(
            &format!("/api/community/teachers/{sur_key}/report"),
            Some(&reader),
            json!({"note": "這張名片讓我有點困惑"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["already"], json!(true));

    let (s, v) = app
        .post(
            &format!("/api/community/teachers/{sur_key}/report"),
            Some(&owner),
            json!({"note": "我自己報的"}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A code card has no profile, so there is nothing to report.
    let (s, v) = app
        .post(
            &format!("/api/community/teachers/{code_key}/report"),
            Some(&reader),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    let (s, v) = app
        .get("/api/admin/community/cards?reported=true", Some(&reader))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");

    let (s, v) = app
        .get("/api/admin/community/cards?reported=true", Some(&pi))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], json!(1));
    let item = &v["items"][0];
    assert_eq!(item["research_id"], json!("T-CARD-5"));
    assert_eq!(item["reports_open"], json!(1));
    assert_eq!(item["reports"][0]["note"], json!("這張名片讓我有點困惑"));
    assert_eq!(item["reports"][0]["research_id"], json!("T-CARD-5R"));

    let (s, v) = app
        .put(
            &format!("/api/admin/community/cards/{sur_key}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, card) = app
        .get(&format!("/api/community/teachers/{sur_key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert!(card["profile"].is_null());

    // Editing the card afterwards does not undo the hide.
    let (s, v) = app.put("/api/community/my-card", Some(&owner), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["hidden"], json!(true));

    let (s, card) = app
        .get(&format!("/api/community/teachers/{sur_key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert!(card["profile"].is_null());

    // Hiding settled the report, so the card is listed with the hidden ones now.
    let (s, v) = app
        .get("/api/admin/community/cards?hidden=true", Some(&pi))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["items"][0]["reports_open"], json!(0));
    assert_eq!(v["items"][0]["reports"][0]["status"], json!("hidden"));

    let hidden = usage(&app, "community_card_hidden").await;
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0]["hidden"], json!(true));
    let resolved = usage(&app, "community_card_report_resolved").await;
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0]["action"], json!("hidden"));
}

#[tokio::test]
async fn the_switch_off_closes_every_card_endpoint() {
    let app = test_app!();
    let (owner, _) = app.teacher_with_id("T-CARD-6", "general").await;
    let reader = app.teacher("T-CARD-6R", "general").await;
    switch(&app, true).await;

    let ws = simple_worksheet(&app, &owner, "風的教案").await;
    share(&app, &owner, ws, "code", true).await;
    let page = explore(&app, &reader, "").await;
    let key = page["items"][0]["owner_key"].as_str().unwrap().to_string();

    switch(&app, false).await;

    let (s, v) = app
        .get(&format!("/api/community/teachers/{key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");

    let (s, v) = app.get("/api/community/my-card", Some(&owner)).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");

    let (s, v) = app
        .put(
            "/api/community/my-card",
            Some(&owner),
            json!({"intro": "", "show_intro": false, "stage": "", "show_stage": false, "subject": "", "show_subject": false, "show_years": false, "card_tags": []}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");
}
