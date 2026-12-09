//! 貼紙 (docs/COMMUNITY.md「貼紙」): one preset sticker per teacher per shared worksheet; the
//! author sees counts only, never who gave them.
#[macro_use]
mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::{count, teacher_id, usage};
use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};
use common::TestApp;

const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];

async fn app_on() -> Option<TestApp> {
    let app = TestApp::new(|_| {}).await?;
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    Some(app)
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

fn path(id: i64) -> String {
    format!("/api/community/worksheets/{id}/sticker")
}

async fn give(app: &TestApp, t: &str, id: i64, sticker: &str) -> (StatusCode, Value) {
    app.put(&path(id), Some(t), json!({"sticker": sticker}))
        .await
}

#[tokio::test]
async fn give_change_and_take_back_one_sticker() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-ST-OWNER", "general").await;
    let a = app.teacher("T-ST-A", "general").await;
    let b = app.teacher("T-ST-B", "general").await;
    let (ws, post) = shared_worksheet(&app, &owner, "name").await;

    let (s, v) = give(&app, &a, ws, "perfect_for_class").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({"id": ws, "my_sticker": "perfect_for_class", "stickers": 1})
    );
    // Same sticker again: nothing changes, nothing more is logged.
    let (s, v) = give(&app, &a, ws, "perfect_for_class").await;
    assert_eq!((s, v["stickers"].as_i64()), (StatusCode::OK, Some(1)));
    assert_eq!(usage(&app, "community_sticker_given").await.len(), 1);

    // Another teacher: a second sticker. The first one's change replaces, not adds.
    let (s, v) = give(&app, &b, ws, "thank_you").await;
    assert_eq!((s, v["stickers"].as_i64()), (StatusCode::OK, Some(2)));
    let (s, v) = give(&app, &a, ws, "so_useful").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["my_sticker"], "so_useful");
    assert_eq!(v["stickers"], 2);
    assert_eq!(
        count(
            &app,
            &format!("SELECT COUNT(*) FROM community_stickers WHERE post_id = {post}")
        )
        .await,
        2
    );

    // Cards, the preview and the author's list carry counts; the viewer's own sticker is hers.
    let (_, page) = app.get("/api/community/worksheets", Some(&a)).await;
    let card = &page["items"][0];
    assert_eq!(
        (card["stickers"].as_i64(), &card["my_sticker"]),
        (Some(2), &json!("so_useful"))
    );
    let (_, page) = app.get("/api/community/worksheets", Some(&b)).await;
    assert_eq!(page["items"][0]["my_sticker"], "thank_you");
    let (s, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&a))
        .await;
    assert_eq!(s, StatusCode::OK, "{pv}");
    assert_eq!(
        (pv["stickers"].as_i64(), &pv["my_sticker"]),
        (Some(2), &json!("so_useful"))
    );
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["stickers"], 2);
    let (_, saves) = app.get("/api/community/saves", Some(&a)).await;
    assert_eq!(saves["items"].as_array().unwrap().len(), 0);

    // Take back; again is harmless.
    let (s, v) = app.delete(&path(ws), Some(&a)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, json!({"id": ws, "my_sticker": null, "stickers": 1}));
    let (s, _) = app.delete(&path(ws), Some(&a)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(usage(&app, "community_sticker_removed").await.len(), 1);

    // Research events: post, key, no giver beyond the actor's own teacher id.
    let events = usage(&app, "community_sticker_given").await;
    assert_eq!(events.len(), 3);
    let first = &events[0];
    assert_eq!(first["post_id"], post);
    assert_eq!(first["sticker"], "perfect_for_class");
}

#[tokio::test]
async fn rules_own_work_unshared_hidden_unknown_and_switch() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-ST-OWN2", "general").await;
    let a = app.teacher("T-ST-A2", "general").await;
    let pi = app.pi_token().await;
    let (ws, post) = shared_worksheet(&app, &owner, "anonymous").await;

    // Not on your own work.
    let (s, _) = give(&app, &owner, ws, "thank_you").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Preset keys only.
    let (s, _) = give(&app, &a, ws, "free text here").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .put(
            &path(ws),
            Some(&a),
            json!({"sticker": "thank_you", "note": "hi"}),
        )
        .await;
    assert!(s.is_client_error());
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM community_stickers").await,
        0
    );

    // Hidden by the PI.
    let (s, v) = app
        .put(
            &format!("/api/admin/community/posts/{post}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        give(&app, &a, ws, "thank_you").await.0,
        StatusCode::NOT_FOUND
    );
    app.put(
        &format!("/api/admin/community/posts/{post}/hidden"),
        Some(&pi),
        json!({"hidden": false}),
    )
    .await;

    // Withdrawn.
    app.put(
        &format!("/api/worksheets/{ws}/share"),
        Some(&owner),
        json!({"shared": false}),
    )
    .await;
    assert_eq!(
        give(&app, &a, ws, "thank_you").await.0,
        StatusCode::NOT_FOUND
    );
    // A worksheet that does not exist.
    assert_eq!(
        give(&app, &a, 999_999, "thank_you").await.0,
        StatusCode::NOT_FOUND
    );

    // Community off: 503 for both verbs.
    app.put(
        "/api/admin/community-settings",
        Some(&pi),
        json!({"enabled": false}),
    )
    .await;
    assert_eq!(
        give(&app, &a, ws, "thank_you").await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        app.delete(&path(ws), Some(&a)).await.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn the_author_never_learns_who_gave_a_sticker() {
    let Some(app) = app_on().await else { return };
    let (owner, _) = app.teacher_with_id("T-ST-OWN3", "general").await;
    let a = app.teacher("T-ST-GIVER-ALPHA", "general").await;
    let a_id = teacher_id(&app.db, "T-ST-GIVER-ALPHA").await;
    let (ws, _) = shared_worksheet(&app, &owner, "name").await;
    let (s, v) = give(&app, &a, ws, "students_loved_it").await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // The wall cards and the preview name neither the giver nor a sticker key.
    for p in [
        "/api/community/worksheets".to_string(),
        format!("/api/community/worksheets/{ws}"),
    ] {
        let (s, v) = app.get(&p, Some(&owner)).await;
        assert_eq!(s, StatusCode::OK, "{p}");
        let text = v.to_string();
        assert!(!text.contains("GIVER-ALPHA"), "{p}");
        assert!(
            !text.contains("students_loved_it"),
            "{p}: key leaked to the author"
        );
        assert!(
            !text.contains(&format!("\"teacher_id\":{a_id}")) && !text.contains("giver"),
            "{p}"
        );
        assert!(
            v.to_string().contains("\"stickers\""),
            "{p}: the count is there"
        );
    }
    // 我的分享 and the share dialog name the kinds the worksheet has, never the giver.
    for p in [
        "/api/community/mine".to_string(),
        format!("/api/worksheets/{ws}/share"),
    ] {
        let (s, v) = app.get(&p, Some(&owner)).await;
        assert_eq!(s, StatusCode::OK, "{p}");
        let text = v.to_string();
        assert!(text.contains("students_loved_it"), "{p}");
        assert!(
            !text.contains("GIVER-ALPHA") && !text.contains("giver"),
            "{p}"
        );
    }
    // The author's own preview shows no personal sticker.
    let (_, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&owner))
        .await;
    assert!(pv["my_sticker"].is_null());
}

#[tokio::test]
async fn the_author_sees_which_stickers_her_worksheet_has() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-ST-OWN6", "general").await;
    let a = app.teacher("T-ST-A6", "general").await;
    let b = app.teacher("T-ST-B6", "general").await;
    let c = app.teacher("T-ST-C6", "general").await;
    let (ws, _) = shared_worksheet(&app, &owner, "name").await;
    for (t, sticker) in [
        (&a, "perfect_for_class"),
        (&b, "thank_you"),
        (&c, "perfect_for_class"),
    ] {
        assert_eq!(give(&app, t, ws, sticker).await.0, StatusCode::OK);
    }
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    let item = &mine["items"][0];
    assert_eq!(
        item["sticker_kinds"],
        json!([{"sticker": "perfect_for_class", "count": 2},
               {"sticker": "thank_you", "count": 1}])
    );
    assert_eq!(
        item["sticker_kinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["count"].as_i64().unwrap())
            .sum::<i64>(),
        item["stickers"].as_i64().unwrap()
    );
    // Withdrawn: the kinds follow the wall, like the count.
    app.put(
        &format!("/api/worksheets/{ws}/share"),
        Some(&owner),
        json!({"shared": false}),
    )
    .await;
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["sticker_kinds"], json!([]));
}

#[tokio::test]
async fn the_total_received_counts_every_post_of_the_author() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-ST-OWN4", "general").await;
    let owner_id = teacher_id(&app.db, "T-ST-OWN4").await;
    let a = app.teacher("T-ST-A4", "general").await;
    let b = app.teacher("T-ST-B4", "general").await;
    let (w1, _) = shared_worksheet(&app, &owner, "name").await;
    let (w2, _) = shared_worksheet(&app, &owner, "name").await;
    for (t, w) in [(&a, w1), (&b, w1), (&a, w2)] {
        assert_eq!(give(&app, t, w, "thank_you").await.0, StatusCode::OK);
    }
    let total = manna_api::community::stickers::stickers_received(&app.db, owner_id)
        .await
        .unwrap();
    assert_eq!(total, 3);
    // The summary behind 我的分享 carries it, and it follows the wall: withdrawn, not counted.
    let (_, sum) = app.get("/api/community/mine/summary", Some(&owner)).await;
    assert_eq!(sum["stickers"], 3);
    app.put(
        &format!("/api/worksheets/{w2}/share"),
        Some(&owner),
        json!({"shared": false}),
    )
    .await;
    let (_, sum) = app.get("/api/community/mine/summary", Some(&owner)).await;
    assert_eq!(sum["stickers"], 2);
    let (_, none) = app.get("/api/community/mine/summary", Some(&a)).await;
    assert_eq!(none["stickers"], 0);
}

#[tokio::test]
async fn taking_a_sticker_back_after_the_post_left_the_wall_counts_zero() {
    let Some(app) = app_on().await else { return };
    let owner = app.teacher("T-ST-OWN5", "general").await;
    let a = app.teacher("T-ST-A5", "general").await;
    let (ws, _) = shared_worksheet(&app, &owner, "name").await;
    assert_eq!(give(&app, &a, ws, "thank_you").await.0, StatusCode::OK);

    // The author withdrew the worksheet: the sticker stays in the table, the wall shows none.
    app.put(
        &format!("/api/worksheets/{ws}/share"),
        Some(&owner),
        json!({"shared": false}),
    )
    .await;
    let (s, v) = app.delete(&path(ws), Some(&a)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, json!({"id": ws, "my_sticker": null, "stickers": 0}));
}
