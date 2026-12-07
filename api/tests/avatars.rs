//! 大頭貼 (#313, docs/COMMUNITY.md「大頭貼」): the preset or the picture a teacher wears on her
//! card and on the posts she shares under her name.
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
async fn a_preset_replaces_nothing_and_null_clears_it() {
    let app = test_app!();
    let t = app.teacher("T-AV-1", "general").await;

    let (s, v) = app
        .put("/api/me/avatar", Some(&t), json!({"preset": "leaf"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["avatar"], json!({"preset": "leaf"}));

    let (s, v) = app.get("/api/me", Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["avatar_preset"], json!("leaf"));
    assert!(v["avatar_image"].is_null());

    // A preset is a drawing, not a picture of her own.
    let auth = format!("Bearer {t}");
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            "/api/me/avatar",
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::NOT_FOUND);

    let (s, v) = app
        .put("/api/me/avatar", Some(&t), json!({"preset": "dragon"}))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = app
        .put("/api/me/avatar", Some(&t), json!({"preset": null}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["avatar"], json!(null));

    let (s, v) = app.get("/api/me", Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["avatar_preset"].is_null());
    assert!(v["avatar_image"].is_null());

    // The refused preset left no trace in the log.
    let events = usage(&app, "avatar_changed").await;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0], json!({"kind": "preset", "preset": "leaf"}));
    assert_eq!(events[1], json!({"kind": "none", "preset": null}));
}

#[tokio::test]
async fn an_upload_is_a_square_jpeg_that_replaces_the_preset() {
    // Uploads are stored: a temporary directory stands in for the object store.
    let dir = common::storage::TempDir::new();
    let app = match common::TestApp::new(dir.configure(None, None)).await {
        Some(app) => app,
        None => return,
    };
    let t = app.teacher("T-AV-2", "general").await;

    let (s, v) = app
        .put("/api/me/avatar", Some(&t), json!({"preset": "sun"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let (s, v) = app
        .post_multipart(
            "/api/me/avatar",
            Some(&t),
            &[common::Part::File(
                "file",
                "me.png",
                &common::fixtures::png(400, 200),
            )],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let version = v["avatar"]["image"]
        .as_str()
        .expect("the upload answers with the version of the stored picture");
    assert_eq!(version.len(), 16);
    assert!(version.chars().all(|c| c.is_ascii_hexdigit()));

    let (s, v) = app.get("/api/me", Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    // The picture took the preset's place.
    assert!(v["avatar_preset"].is_null());
    assert_eq!(v["avatar_image"], json!(version));

    let auth = format!("Bearer {t}");
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            "/api/me/avatar",
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::OK);
    assert_eq!(
        raw.headers
            .get("content-type")
            .and_then(|h| h.to_str().ok()),
        Some("image/jpeg")
    );
    // Whatever she sent, what comes back is the same square JPEG.
    let picture = image::load_from_memory(&raw.body).expect("the stored picture is a JPEG");
    assert_eq!((picture.width(), picture.height()), (256, 256));

    let (s, v) = app
        .post_multipart(
            "/api/me/avatar",
            Some(&t),
            &[common::Part::File("file", "a.txt", b"not a picture")],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A refused upload leaves the picture alone.
    let (s, v) = app.get("/api/me", Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["avatar_image"], json!(version));

    // Choosing a preset again drops the picture.
    let (s, v) = app
        .put("/api/me/avatar", Some(&t), json!({"preset": "moon"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["avatar"], json!({"preset": "moon"}));

    let raw = app
        .send_raw(
            axum::http::Method::GET,
            "/api/me/avatar",
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::NOT_FOUND);

    let events = usage(&app, "avatar_changed").await;
    assert_eq!(events.len(), 3);
    assert_eq!(events[0], json!({"kind": "preset", "preset": "sun"}));
    assert_eq!(events[1]["kind"], json!("image"));
    assert!(events[1]["bytes"].as_i64().unwrap() > 0);
    assert_eq!(events[2], json!({"kind": "preset", "preset": "moon"}));
}

#[tokio::test]
async fn others_see_it_on_named_posts_and_the_card_only() {
    // Uploads are stored: a temporary directory stands in for the object store.
    let dir = common::storage::TempDir::new();
    let app = match common::TestApp::new(dir.configure(None, None)).await {
        Some(app) => app,
        None => return,
    };
    let (owner, _) = app.teacher_with_id("T-AV-3", "general").await;
    let reader = app.teacher("T-AV-3R", "general").await;
    let pi = app.pi_token().await;
    switch(&app, true).await;

    let (s, v) = app
        .post_multipart(
            "/api/me/avatar",
            Some(&owner),
            &[common::Part::File(
                "file",
                "me.png",
                &common::fixtures::png(300, 300),
            )],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let version = v["avatar"]["image"].as_str().unwrap().to_string();

    let a = simple_worksheet(&app, &owner, "昆蟲的教案").await;
    let b = simple_worksheet(&app, &owner, "鳥類的教案").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &owner, b, "anonymous", true).await;

    let page = explore(&app, &reader, "").await;
    let items = page["items"].as_array().unwrap().clone();
    let named = items.iter().find(|i| i["id"].as_i64() == Some(a)).unwrap();
    let anon = items.iter().find(|i| i["id"].as_i64() == Some(b)).unwrap();
    assert_eq!(named["owner_avatar"], json!({"image": version}));
    assert!(anon["owner_avatar"].is_null());
    let key = named["owner_key"].as_str().unwrap().to_string();

    let (s, card) = app
        .get(&format!("/api/community/teachers/{key}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    assert_eq!(card["avatar"], json!({"image": version}));

    let auth = format!("Bearer {reader}");
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/community/teachers/{key}/avatar"),
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::OK);
    assert_eq!(
        raw.headers
            .get("content-type")
            .and_then(|h| h.to_str().ok()),
        Some("image/jpeg")
    );
    let picture = image::load_from_memory(&raw.body).expect("the stored picture is a JPEG");
    assert_eq!((picture.width(), picture.height()), (256, 256));

    // A picture is something to report, so the report goes through.
    let (s, v) = app
        .post(
            &format!("/api/community/teachers/{key}/report"),
            Some(&reader),
            json!({"note": "這張照片讓我有點困惑"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // Without a 公開名稱 there is no card to hang the picture on.
    let (s, v) = app
        .put(
            "/api/me/public-name",
            Some(&owner),
            json!({"public_name": null}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/community/teachers/{key}/avatar"),
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::NOT_FOUND);

    let (s, v) = app
        .put(
            "/api/me/public-name",
            Some(&owner),
            json!({"public_name": "小林老師"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/community/teachers/{key}/avatar"),
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::OK);

    // The PI may hide the picture as well as the words, and still see it herself.
    let (s, v) = app
        .put(
            &format!("/api/admin/community/cards/{key}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let raw = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/community/teachers/{key}/avatar"),
            &[("authorization", &auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::NOT_FOUND);

    let pi_auth = format!("Bearer {}", app.pi_token().await);
    let raw = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/community/teachers/{key}/avatar"),
            &[("authorization", &pi_auth)],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::OK);
}
