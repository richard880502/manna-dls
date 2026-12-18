//! 社群貼文 (docs/COMMUNITY.md「說明、連結、圖片」「資源」): the second switch, notes, links and
//! pictures on shared worksheets, 資源 posts, the PI's hiding, and what is never exposed.
use crate::common;

use std::io::Cursor;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use common::db::{count, usage};
use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};
use common::storage::TempDir;
use common::{Part, TestApp};

const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];
const NOTE: &str = "我在三年級試過，學生很喜歡 SECRET-NOTE-WORDS";
const LINK: &str = "https://example.org/watch?v=abc";

async fn put_settings(app: &TestApp, body: Value) -> (StatusCode, Value) {
    let pi = app.pi_token().await;
    app.put("/api/admin/community-settings", Some(&pi), body)
        .await
}

async fn community_on(app: &TestApp) {
    let (s, v) = put_settings(app, json!({"enabled": true})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn simple_worksheet(app: &TestApp, t: &str, title: &str) -> i64 {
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

fn jpeg() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        30,
        20,
        image::Rgb([200, 90, 10]),
    ))
    .write_to(&mut out, image::ImageFormat::Jpeg)
    .unwrap();
    out.into_inner()
}

/// A JPEG that carries an EXIF block with a made-up GPS note, as a phone photo does.
fn jpeg_with_exif() -> Vec<u8> {
    let plain = jpeg();
    let payload = b"Exif\0\0GPS-SECRET-LATLON-25.0330N-121.5654E";
    let mut out = plain[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&plain[2..]);
    out
}

fn png() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 8, image::Rgb([1, 2, 3])))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

async fn upload(
    app: &TestApp,
    path: &str,
    t: &str,
    name: &str,
    data: &[u8],
) -> (StatusCode, Value) {
    app.post_multipart(path, Some(t), &[Part::File("file", name, data)])
        .await
}

async fn image_status(app: &TestApp, t: &str, image: i64) -> StatusCode {
    app.send_raw(
        Method::GET,
        &format!("/api/community/post-images/{image}"),
        &[("authorization", &format!("Bearer {t}"))],
        Vec::new(),
    )
    .await
    .status
}

async fn resource(app: &TestApp, t: &str, body: Value) -> Value {
    let (s, v) = app.post("/api/community/resources", Some(t), body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v
}

fn ids(page: &Value) -> Vec<i64> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect()
}

async fn resources_app(dir: &TempDir) -> Option<TestApp> {
    let app = TestApp::new(dir.configure(None, None)).await?;
    community_on(&app).await;
    Some(app)
}

// ---------------------------------------------------------------- the second switch

#[tokio::test]
async fn the_second_switch_defaults_on_and_is_pi_only_and_logged() {
    let app = test_app!();
    let t = app.teacher("T-SW", "general").await;
    let (s, _) = app
        .put(
            "/api/admin/community-settings",
            Some(&t),
            json!({"resources_enabled": false}),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let pi = app.pi_token().await;
    let (_, v) = app.get("/api/admin/community-settings", Some(&pi)).await;
    assert_eq!(v, json!({"enabled": false, "resources_enabled": true}));
    // The config says false while the main switch is off, whatever the second one is.
    let (_, c) = app.get("/api/config", None).await;
    assert_eq!(c["community_resources_enabled"], false);
    community_on(&app).await;
    let (_, c) = app.get("/api/config", None).await;
    assert_eq!(c["community_resources_enabled"], true);

    let (s, v) = put_settings(&app, json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, v) = put_settings(&app, json!({"resources_enabled": false})).await;
    assert_eq!(
        (s, &v),
        (
            StatusCode::OK,
            &json!({"enabled": true, "resources_enabled": false})
        )
    );
    let (_, c) = app.get("/api/config", None).await;
    assert_eq!(c["community_resources_enabled"], false);
    let (s, v) = put_settings(&app, json!({"enabled": false, "resources_enabled": true})).await;
    assert_eq!(
        (s, &v),
        (
            StatusCode::OK,
            &json!({"enabled": false, "resources_enabled": true})
        )
    );
    let changes = usage(&app, "setting_changed").await;
    assert!(
        changes.contains(&json!({"key": "community_resources_enabled", "from": null, "to": false}))
            || changes
                .iter()
                .any(|c| c["key"] == "community_resources_enabled" && c["to"] == false)
    );
    assert!(changes
        .iter()
        .any(|c| c["key"] == "community_resources_enabled"
            && c["from"] == false
            && c["to"] == true));
}

#[tokio::test]
async fn with_the_second_switch_off_text_is_refused_and_nothing_stored_is_deleted() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let t = app.teacher("T-OFF", "general").await;
    let other = app.teacher("T-OFF2", "general").await;
    let ws = simple_worksheet(&app, &t, "Off Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");
    let (s, img) = upload(&app, &format!("{share}/images"), &t, "a.png", &png()).await;
    assert_eq!(s, StatusCode::CREATED, "{img}");
    let (s, v) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "note": NOTE,
                   "links": [{"url": LINK, "label": "影片", "kind": "video"}],
                   "images": [img["id"]]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let r = resource(
        &app,
        &t,
        json!({"title": "A 資源", "body": "x", "shared": false}),
    )
    .await;

    put_settings(&app, json!({"resources_enabled": false})).await;
    // Every 資源 and picture endpoint is 503.
    for path in [
        "/api/community/resources".to_string(),
        "/api/community/resources/saves".to_string(),
        "/api/community/resources/mine".to_string(),
        format!("/api/community/resources/{}", r["id"]),
        format!("/api/community/post-images/{}", img["id"]),
    ] {
        let (s, _) = app.get(&path, Some(&t)).await;
        assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{path}");
    }
    let (s, _) = app
        .post(
            "/api/community/resources",
            Some(&t),
            json!({"title": "x", "body": "y"}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = upload(&app, &format!("{share}/images"), &t, "a.png", &png()).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .delete(
            &format!("/api/community/post-images/{}", img["id"]),
            Some(&t),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    // A share with text is refused; one without text still works, and an empty note is a no-op.
    let (s, _) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "note": "新的"}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "links": [{"url": LINK}]}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "images": [img["id"]]}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, v) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "note": "", "links": [], "images": []}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (
            v["note"].as_str(),
            v["links"].as_array().map(Vec::len),
            v["images"].as_array().map(Vec::len)
        ),
        (Some(""), Some(0), Some(0))
    );
    // Worksheet responses carry nothing of it.
    let (_, page) = app.get("/api/community/worksheets", Some(&other)).await;
    assert_eq!(page["items"][0]["has_note"], false);
    let (_, preview) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&other))
        .await;
    assert_eq!(
        (&preview["note"], &preview["links"], &preview["images"]),
        (&json!(""), &json!([]), &json!([]))
    );
    let (_, mine) = app.get("/api/community/mine", Some(&t)).await;
    assert_eq!(mine["items"][0]["note"], "");
    // Nothing was deleted: back on, it is all there.
    put_settings(&app, json!({"resources_enabled": true})).await;
    let (_, preview) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&other))
        .await;
    assert_eq!(preview["note"], NOTE);
    assert_eq!(preview["links"][0]["url"], LINK);
    assert_eq!(preview["images"].as_array().unwrap().len(), 1);
    // The main switch off also closes the 資源.
    put_settings(&app, json!({"enabled": false})).await;
    let (s, _) = app.get("/api/community/resources", Some(&t)).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
}

// ---------------------------------------------------------------- notes, links, pictures on worksheets

#[tokio::test]
async fn a_shared_worksheet_carries_a_note_links_and_pictures() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-NOTE-OWNER", "general").await;
    let other = app.teacher("T-NOTE-OTHER", "general").await;
    let ws = simple_worksheet(&app, &owner, "Note Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");

    // A picture first: the post is made as a row that is not on the wall.
    let (s, img) = upload(&app, &format!("{share}/images"), &owner, "p.jpg", &jpeg()).await;
    assert_eq!(s, StatusCode::CREATED, "{img}");
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM community_posts WHERE shared_at IS NOT NULL"
        )
        .await,
        0
    );
    let image = img["id"].as_i64().unwrap();
    assert_eq!(image_status(&app, &owner, image).await, StatusCode::OK);
    assert_eq!(
        image_status(&app, &other, image).await,
        StatusCode::NOT_FOUND
    );
    // Not saved yet: not even the owner's lists show it (her dialog holds it).
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["images"], json!([]));
    assert_eq!(mine["items"][0]["shared"], false);

    let (s, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "name": "anonymous", "note": format!("  {NOTE}\r\n第二行 "),
                   "links": [{"url": LINK, "label": "示範影片", "kind": "video"},
                             {"url": "https://example.org/a"}],
                   "images": [image]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["post_id"].as_i64().is_some());
    assert_eq!(v["note"], format!("{NOTE}\n第二行"));
    assert_eq!(
        v["links"][1],
        json!({"url": "https://example.org/a", "label": "", "kind": "other"})
    );
    assert_eq!(
        v["images"],
        json!([{"id": image, "width": 30, "height": 20}])
    );
    assert_eq!(v["hidden"], false);

    // Others see it now; the owner is not named.
    assert_eq!(image_status(&app, &other, image).await, StatusCode::OK);
    let (_, page) = app.get("/api/community/worksheets", Some(&other)).await;
    assert_eq!(page["items"][0]["has_note"], true);
    let (_, preview) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&other))
        .await;
    assert_eq!(preview["note"], format!("{NOTE}\n第二行"));
    assert_eq!(preview["links"][0]["kind"], "video");
    assert_eq!(preview["owner_name"], "一位老師");
    assert!(!preview.to_string().contains("T-NOTE-OWNER"));

    // Absent = unchanged; a list replaces the whole list.
    let (_, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "allow_remix": false}),
        )
        .await;
    assert_eq!(v["note"], format!("{NOTE}\n第二行"));
    assert_eq!(v["links"].as_array().unwrap().len(), 2);
    assert_eq!(v["name"], "anonymous");
    let (_, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "links": [], "note": ""}),
        )
        .await;
    assert_eq!(
        (v["note"].as_str(), v["links"].as_array().map(Vec::len)),
        (Some(""), Some(0))
    );

    // Unsharing keeps the note and pictures; sharing again brings them back.
    app.put(&share, Some(&owner), json!({"shared": true, "note": NOTE}))
        .await;
    let (_, v) = app
        .put(&share, Some(&owner), json!({"shared": false}))
        .await;
    assert_eq!(
        (v["shared"].as_bool(), v["note"].as_str()),
        (Some(false), Some(NOTE))
    );
    assert_eq!(v["images"].as_array().unwrap().len(), 1);
    assert_eq!(
        image_status(&app, &other, image).await,
        StatusCode::NOT_FOUND
    );
    let (s, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "name": "name"}),
        )
        .await;
    assert_eq!((s, v["note"].as_str()), (StatusCode::OK, Some(NOTE)));

    // Only the owner uploads or deletes a picture.
    let (s, _) = upload(&app, &format!("{share}/images"), &other, "p.jpg", &jpeg()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .delete(&format!("/api/community/post-images/{image}"), Some(&other))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let key: String =
        sqlx::query_scalar("SELECT storage_key FROM community_post_images WHERE id = $1")
            .bind(image)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(key.starts_with("community/"), "{key}");
    assert_eq!(dir.files_under("community").len(), 1);
    // A published picture is removed by the save that leaves it out, not by DELETE.
    let (s, v) = app
        .delete(&format!("/api/community/post-images/{image}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let (s, v) = app
        .put(&share, Some(&owner), json!({"shared": true, "images": []}))
        .await;
    assert_eq!((s, &v["images"]), (StatusCode::OK, &json!([])), "{v}");
    assert!(dir.files_under("community").is_empty());
    assert_eq!(
        image_status(&app, &owner, image).await,
        StatusCode::NOT_FOUND
    );

    // A deleted worksheet takes its pictures off the wall.
    let (s, img) = upload(&app, &format!("{share}/images"), &owner, "p.jpg", &jpeg()).await;
    assert_eq!(s, StatusCode::CREATED, "{img}");
    let image = img["id"].as_i64().unwrap();
    app.put(
        &share,
        Some(&owner),
        json!({"shared": true, "images": [image]}),
    )
    .await;
    assert_eq!(image_status(&app, &other, image).await, StatusCode::OK);
    let (s, _) = app
        .delete(&format!("/api/worksheets/{ws}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        image_status(&app, &other, image).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn limits_and_validation_of_notes_links_and_pictures() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let t = app.teacher("T-LIM", "general").await;
    let ws = simple_worksheet(&app, &t, "Limits").await;
    let share = format!("/api/worksheets/{ws}/share");
    let put = |body: Value| {
        let (app, t, share) = (&app, &t, &share);
        async move { app.put(share, Some(t), body).await }
    };
    let base = json!({"shared": true, "name": "name"});
    let with = |k: &str, v: Value| {
        let mut b = base.clone();
        b[k] = v;
        b
    };
    let long = "字".repeat(2001);
    let (s, _) = put(with("note", json!(long))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = put(with("note", json!("字".repeat(2000)))).await;
    assert_eq!(s, StatusCode::OK);
    let link = |u: &str| json!({"url": u});
    for bad in [
        "javascript:alert(1)",
        "ftp://example.org/a",
        "example.org",
        "https://user:pw@example.org/",
        &format!("https://example.org/{}", "a".repeat(500)),
    ] {
        let (s, v) = put(with("links", json!([link(bad)]))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}: {v}");
    }
    let (s, _) = put(with(
        "links",
        json!([{"url": LINK, "label": "字".repeat(81)}]),
    ))
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = put(with("links", json!([{"url": LINK, "kind": "movie"}]))).await;
    assert_eq!(
        s,
        StatusCode::UNPROCESSABLE_ENTITY.min(StatusCode::BAD_REQUEST)
    );
    let six: Vec<Value> = (0..6)
        .map(|i| link(&format!("https://example.org/{i}")))
        .collect();
    let (s, _) = put(with("links", json!(six))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = put(with("links", json!(six[..5]))).await;
    assert_eq!(s, StatusCode::OK);

    // Pictures: type, size, count.
    let path = format!("{share}/images");
    let (s, _) = upload(&app, &path, &t, "a.gif", b"GIF89a").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = upload(&app, &path, &t, "a.png", b"not a picture").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = upload(&app, &path, &t, "a.png", &vec![0u8; 5 * 1024 * 1024 + 1]).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Uploads wait for the save: room for one dialog's four and as many left behind.
    let mut uploaded = Vec::new();
    for _ in 0..8 {
        let (s, v) = upload(&app, &path, &t, "a.png", &png()).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        uploaded.push(v["id"].as_i64().unwrap());
    }
    let (s, _) = upload(&app, &path, &t, "a.png", &png()).await;
    assert_eq!(s, StatusCode::CONFLICT);
    // Four on the wall at most; each once; only this post's.
    let (s, _) = put(with("images", json!(uploaded[..5]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = put(with("images", json!([uploaded[0], uploaded[0]]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let r = resource(&app, &t, json!({"title": "別的貼文"})).await;
    let (_, elsewhere) = upload(
        &app,
        &format!("/api/community/resources/{}/images", r["id"]),
        &t,
        "a.png",
        &png(),
    )
    .await;
    let (s, _) = put(with("images", json!([uploaded[0], elsewhere["id"]]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // The saved four are published in the order given; the four left out are gone.
    let (s, v) = put(with(
        "images",
        json!([uploaded[3], uploaded[0], uploaded[1], uploaded[2]]),
    ))
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let order: Vec<i64> = v["images"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(order, [uploaded[3], uploaded[0], uploaded[1], uploaded[2]]);
    assert_eq!(dir.files_under("community").len(), 4 + 1);
}

#[tokio::test]
async fn pictures_lose_their_metadata() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let t = app.teacher("T-EXIF", "general").await;
    let r = resource(&app, &t, json!({"title": "照片", "body": "x"})).await;
    let path = format!("/api/community/resources/{}/images", r["id"]);
    let original = jpeg_with_exif();
    assert!(original.windows(10).any(|w| w == b"GPS-SECRET"));
    let (s, v) = upload(&app, &path, &t, "phone.jpg", &original).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let files = dir.files_under("community");
    assert_eq!(files.len(), 1);
    let stored = std::fs::read(&files[0]).unwrap();
    assert!(stored.starts_with(b"\xFF\xD8\xFF"));
    for needle in [&b"GPS-SECRET"[..], b"Exif", b"LATLON"] {
        assert!(!stored.windows(needle.len()).any(|w| w == needle));
    }
    let res = app
        .send_raw(
            Method::GET,
            &format!("/api/community/post-images/{}", v["id"]),
            &[("authorization", &format!("Bearer {t}"))],
            Vec::new(),
        )
        .await;
    assert_eq!(
        (res.status, res.header("content-type")),
        (StatusCode::OK, "image/jpeg")
    );
}

fn image_ids(list: &Value) -> Vec<i64> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect()
}

async fn preview_images(app: &TestApp, t: &str, ws: i64) -> Vec<i64> {
    let (s, v) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    image_ids(&v["images"])
}

async fn get_image(app: &TestApp, t: &str, image: i64, etag: Option<&str>) -> common::RawResponse {
    let auth = format!("Bearer {t}");
    let mut headers = vec![("authorization", auth.as_str())];
    if let Some(etag) = etag {
        headers.push(("if-none-match", etag));
    }
    app.send_raw(
        Method::GET,
        &format!("/api/community/post-images/{image}"),
        &headers,
        Vec::new(),
    )
    .await
}

#[tokio::test]
async fn a_picture_is_seen_by_others_only_once_the_dialog_is_saved() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-PUB-OWNER", "general").await;
    let other = app.teacher("T-PUB-OTHER", "general").await;
    let ws = simple_worksheet(&app, &owner, "Publish Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");
    let pics = format!("{share}/images");
    let id_of = |v: &Value| v["id"].as_i64().unwrap();

    // On the wall with one picture.
    let (_, a) = upload(&app, &pics, &owner, "a.png", &png()).await;
    let a = id_of(&a);
    let (s, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "name": "name", "images": [a]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // The dialog is opened again and a picture is picked: it is on the server, but not on the
    // wall, while the post itself is shared.
    let (_, b) = upload(&app, &pics, &owner, "b.png", &png()).await;
    let b = id_of(&b);
    assert_eq!(image_status(&app, &other, b).await, StatusCode::NOT_FOUND);
    assert_eq!(image_status(&app, &owner, b).await, StatusCode::OK);
    assert_eq!(preview_images(&app, &other, ws).await, [a]);
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(image_ids(&mine["items"][0]["images"]), [a]);
    // Removing the old one in the dialog waits for the save: DELETE refuses a published picture.
    let (s, _) = app
        .delete(&format!("/api/community/post-images/{a}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(image_status(&app, &other, a).await, StatusCode::OK);

    // 取消: the dialog discards its own upload, and the wall is exactly as it was.
    let (s, _) = app
        .delete(&format!("/api/community/post-images/{b}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(image_status(&app, &owner, b).await, StatusCode::NOT_FOUND);
    assert_eq!(preview_images(&app, &other, ws).await, [a]);
    assert_eq!(dir.files_under("community").len(), 1);

    // Again, and saved this time: the new picture in place of the old one.
    let (_, c) = upload(&app, &pics, &owner, "c.png", &png()).await;
    let c = id_of(&c);
    let (s, v) = app
        .put(&share, Some(&owner), json!({"shared": true, "images": [c]}))
        .await;
    assert_eq!((s, image_ids(&v["images"])), (StatusCode::OK, vec![c]));
    assert_eq!(image_status(&app, &other, c).await, StatusCode::OK);
    assert_eq!(image_status(&app, &other, a).await, StatusCode::NOT_FOUND);
    assert_eq!(image_status(&app, &owner, a).await, StatusCode::NOT_FOUND);
    assert_eq!(preview_images(&app, &other, ws).await, [c]);
    assert_eq!(dir.files_under("community").len(), 1);

    // A dialog that was closed without saving and could not discard its upload: a day later the
    // owner's next upload or save sweeps it (a younger upload of another post stays).
    let r = resource(&app, &owner, json!({"title": "草稿"})).await;
    let (_, e) = upload(
        &app,
        &format!("/api/community/resources/{}/images", r["id"]),
        &owner,
        "e.png",
        &png(),
    )
    .await;
    let e = id_of(&e);
    let (_, d) = upload(&app, &pics, &owner, "d.png", &png()).await;
    let d = id_of(&d);
    sqlx::query(
        "UPDATE community_post_images SET created_at = now() - INTERVAL '2 days' WHERE id = $1",
    )
    .bind(d)
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(dir.files_under("community").len(), 3);
    let (s, _) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "allow_remix": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(image_status(&app, &owner, d).await, StatusCode::NOT_FOUND);
    assert_eq!(image_status(&app, &owner, e).await, StatusCode::OK);
    assert_eq!(dir.files_under("community").len(), 2);
    assert_eq!(preview_images(&app, &other, ws).await, [c]);

    // The share events count what went on the wall, never the uploads that did not.
    let counts: Vec<Value> = usage(&app, "community_share")
        .await
        .iter()
        .map(|e| e["images"].clone())
        .collect();
    assert_eq!(counts, [json!(1), json!(1), json!(1)]);
}

#[tokio::test]
async fn a_resource_picture_waits_for_the_save_too() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-RPUB-OWNER", "general").await;
    let other = app.teacher("T-RPUB-OTHER", "general").await;
    let r = resource(
        &app,
        &owner,
        json!({"title": "圖", "body": "b", "name": "name", "shared": true}),
    )
    .await;
    let path = format!("/api/community/resources/{}", r["id"]);
    let (_, p) = upload(&app, &format!("{path}/images"), &owner, "p.png", &png()).await;
    let p = p["id"].as_i64().unwrap();
    let (_, detail) = app.get(&path, Some(&other)).await;
    assert_eq!(detail["images"], json!([]));
    let (_, wall) = app.get("/api/community/resources", Some(&other)).await;
    assert_eq!(wall["items"][0]["images"], json!([]));
    assert_eq!(image_status(&app, &other, p).await, StatusCode::NOT_FOUND);

    let (s, v) = app.put(&path, Some(&owner), json!({"images": [p]})).await;
    assert_eq!((s, image_ids(&v["images"])), (StatusCode::OK, vec![p]));
    let (_, detail) = app.get(&path, Some(&other)).await;
    assert_eq!(image_ids(&detail["images"]), [p]);
    assert_eq!(image_status(&app, &other, p).await, StatusCode::OK);

    // A save without `images` leaves them as they are; the one that lists another replaces it.
    let (_, q) = upload(&app, &format!("{path}/images"), &owner, "q.png", &png()).await;
    let q = q["id"].as_i64().unwrap();
    app.put(&path, Some(&owner), json!({"title": "新標題"}))
        .await;
    assert_eq!(image_status(&app, &other, p).await, StatusCode::OK);
    assert_eq!(image_status(&app, &other, q).await, StatusCode::NOT_FOUND);
    let (s, v) = app.put(&path, Some(&owner), json!({"images": [q]})).await;
    assert_eq!((s, image_ids(&v["images"])), (StatusCode::OK, vec![q]));
    assert_eq!(image_status(&app, &other, p).await, StatusCode::NOT_FOUND);
    assert_eq!(image_status(&app, &other, q).await, StatusCode::OK);
    assert_eq!(dir.files_under("community").len(), 1);
    let counts: Vec<Value> = usage(&app, "community_resource_shared")
        .await
        .iter()
        .map(|e| e["images"].clone())
        .collect();
    assert_eq!(counts, [json!(0), json!(1), json!(1), json!(1)]);
}

#[tokio::test]
async fn post_pictures_are_checked_every_time_and_a_304_needs_access() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-ETAG-OWNER", "general").await;
    let other = app.teacher("T-ETAG-OTHER", "general").await;
    let ws = simple_worksheet(&app, &owner, "Etag Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");
    let (_, img) = upload(&app, &format!("{share}/images"), &owner, "a.png", &png()).await;
    let image = img["id"].as_i64().unwrap();
    app.put(
        &share,
        Some(&owner),
        json!({"shared": true, "name": "name", "images": [image]}),
    )
    .await;

    let res = get_image(&app, &other, image, None).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.header("cache-control"), "private, no-cache");
    let etag = res.header("etag").to_string();
    assert!(etag.starts_with('"'), "{etag}");
    let res = get_image(&app, &other, image, Some(&etag)).await;
    assert_eq!((res.status, res.body.len()), (StatusCode::NOT_MODIFIED, 0));

    // Withdrawn: the same question gets a 404, not a 304; the owner still gets her 304.
    app.put(&share, Some(&owner), json!({"shared": false}))
        .await;
    let res = get_image(&app, &other, image, Some(&etag)).await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    let res = get_image(&app, &owner, image, Some(&etag)).await;
    assert_eq!(res.status, StatusCode::NOT_MODIFIED);
}

// ---------------------------------------------------------------- 資源 posts

#[tokio::test]
async fn a_resource_is_created_edited_shared_and_deleted_by_its_owner() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-RES-OWNER", "general").await;
    let other = app.teacher("T-RES-OTHER", "general").await;

    // A draft may have only a title; sharing needs something to share and a name.
    let draft = resource(&app, &owner, json!({"title": "草稿"})).await;
    let id = draft["id"].as_i64().unwrap();
    assert_eq!(
        (draft["shared"].as_bool(), draft["shared_at"].clone()),
        (Some(false), Value::Null)
    );
    let path = format!("/api/community/resources/{id}");
    let (s, _) = app
        .put(&path, Some(&owner), json!({"shared": true, "name": "name"}))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "nothing to share");
    let (s, _) = app
        .put(&path, Some(&owner), json!({"shared": true, "body": "內容"}))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "no name");
    // A picture is enough to share, once the save publishes it.
    let (s, img) = upload(&app, &format!("{path}/images"), &owner, "a.png", &png()).await;
    assert_eq!(s, StatusCode::CREATED, "{img}");
    let (s, _) = app
        .put(
            &path,
            Some(&owner),
            json!({"shared": true, "name": "anonymous"}),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "an unsaved upload is not content"
    );
    let (s, v) = app
        .put(
            &path,
            Some(&owner),
            json!({"shared": true, "name": "anonymous", "images": [img["id"]]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["shared"].as_bool(), v["name"].as_str()),
        (Some(true), Some("anonymous"))
    );
    // The last picture of a picture-only shared post cannot go.
    let (s, _) = app.put(&path, Some(&owner), json!({"images": []})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .delete(
            &format!("/api/community/post-images/{}", img["id"]),
            Some(&owner),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(
        image_status(&app, &other, img["id"].as_i64().unwrap()).await,
        StatusCode::OK
    );

    // Validation.
    for body in [
        json!({"title": ""}),
        json!({"title": "字".repeat(81)}),
        json!({"title": "t", "body": "字".repeat(2001)}),
        json!({"title": "t", "links": [{"url": "javascript:x"}]}),
        json!({"title": "t", "shared": true, "body": "x"}),
        json!({"title": "t", "shared": true, "name": "name"}),
        json!({"title": "t", "who": 1}),
    ] {
        let (s, v) = app
            .post("/api/community/resources", Some(&owner), body.clone())
            .await;
        assert!(
            s == StatusCode::BAD_REQUEST || s == StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {s} {v}"
        );
    }

    // The detail and the card.
    let long_body = format!("{}{}", "一".repeat(139), "二二二");
    let (s, v) = app
        .put(
            &path,
            Some(&owner),
            json!({"title": "影片：天氣", "body": long_body,
                   "links": [{"url": LINK, "label": "天氣歌", "kind": "video"}]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, detail) = app.get(&path, Some(&other)).await;
    assert_eq!(detail["body"], long_body);
    assert_eq!(detail["excerpt"].as_str().unwrap().chars().count(), 140);
    assert_eq!(detail["owner_name"], "一位老師");
    assert_eq!(detail["is_mine"], false);
    assert!(
        detail.get("name").is_none(),
        "only the owner is told the name"
    );
    assert!(!detail.to_string().contains("T-RES-OWNER"));
    assert_eq!(detail["links"][0]["label"], "天氣歌");
    assert_eq!(detail["images"].as_array().unwrap().len(), 1);

    // Only the owner writes.
    for (m, body) in [("put", json!({"title": "偷改"})), ("delete", json!(null))] {
        let (s, _) = if m == "put" {
            app.put(&path, Some(&other), body).await
        } else {
            app.delete(&path, Some(&other)).await
        };
        assert_eq!(s, StatusCode::NOT_FOUND);
    }
    let (s, _) = upload(&app, &format!("{path}/images"), &other, "a.png", &png()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Lists: the wall, my own, my saves.
    let (_, wall) = app.get("/api/community/resources", Some(&other)).await;
    assert_eq!((ids(&wall), wall["total"].as_i64()), (vec![id], Some(1)));
    assert_eq!(wall["items"][0]["owner_name"], "一位老師");
    assert!(wall["items"][0].get("body").is_none());
    let (s, _) = app
        .post(&format!("{path}/save"), Some(&owner), json!({}))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "not one's own");
    let (s, v) = app
        .post(&format!("{path}/save"), Some(&other), json!({}))
        .await;
    assert_eq!((s, &v), (StatusCode::OK, &json!({"id": id, "saved": true})));
    let (_, saves) = app
        .get("/api/community/resources/saves", Some(&other))
        .await;
    assert_eq!(
        (ids(&saves), saves["unavailable"].as_i64()),
        (vec![id], Some(0))
    );
    let (_, wall) = app.get("/api/community/resources", Some(&owner)).await;
    assert_eq!(
        (
            wall["items"][0]["saves"].as_i64(),
            wall["items"][0]["is_mine"].as_bool()
        ),
        (Some(1), Some(true))
    );

    // Withdrawn: off the wall and out of the saves list (counted as unavailable), but the save
    // survives, and shared again it is back.
    let (_, v) = app.put(&path, Some(&owner), json!({"shared": false})).await;
    assert_eq!(v["shared"], false);
    let (s, _) = app.get(&path, Some(&other)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, saves) = app
        .get("/api/community/resources/saves", Some(&other))
        .await;
    assert_eq!(
        (ids(&saves).len(), saves["unavailable"].as_i64()),
        (0, Some(1))
    );
    let (_, mine) = app.get("/api/community/resources/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["shared"], false);
    assert_eq!(mine["items"][0]["body"], long_body);
    let (s, _) = app.get(&path, Some(&owner)).await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = app
        .put(&path, Some(&owner), json!({"shared": true, "name": "name"}))
        .await;
    assert_eq!(v["owner_name"], "T-RES-OWNER");
    let (_, saves) = app
        .get("/api/community/resources/saves", Some(&other))
        .await;
    assert_eq!(ids(&saves), vec![id]);
    let (s, v) = app.delete(&format!("{path}/save"), Some(&other)).await;
    assert_eq!(
        (s, &v),
        (StatusCode::OK, &json!({"id": id, "saved": false}))
    );

    // Deleting removes the post, its links, pictures (and the stored files) and saves.
    app.post(&format!("{path}/save"), Some(&other), json!({}))
        .await;
    assert_eq!(dir.files_under("community").len(), 1);
    let (s, _) = app.delete(&path, Some(&owner)).await;
    assert_eq!(s, StatusCode::OK);
    assert!(dir.files_under("community").is_empty());
    for table in [
        "community_posts",
        "community_post_links",
        "community_post_images",
        "community_saves",
    ] {
        assert_eq!(
            count(&app, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
    let (s, _) = app.get(&path, Some(&owner)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_resource_wall_searches_sorts_and_pages_like_the_worksheet_wall() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let a = app.teacher("T-WALL-A", "general").await;
    let b = app.teacher("T-WALL-B", "general").await;
    let make = |title: &'static str, body: &'static str, label: &'static str| {
        json!({"title": title, "body": body, "name": "name", "shared": true,
               "links": [{"url": LINK, "label": label}]})
    };
    let one = resource(
        &app,
        &a,
        make("Rain Song", "weather words for the rainy day", ""),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let two = resource(
        &app,
        &a,
        make("Volcano", "a long explanation of lava", "Rain video"),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let three = resource(
        &app,
        &a,
        make(
            "Pictures",
            "after the rain comes the sun and the rain stops",
            "",
        ),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    let draft = resource(&app, &a, json!({"title": "Rain draft", "body": "rain"})).await["id"]
        .as_i64()
        .unwrap();

    let get = |q: &'static str| {
        let (app, b) = (&app, &b);
        async move {
            let (s, v) = app
                .get(&format!("/api/community/resources{q}"), Some(b))
                .await;
            assert_eq!(s, StatusCode::OK, "{v}");
            v
        }
    };
    assert_eq!(
        ids(&get("").await),
        vec![three, two, one],
        "newest first, no draft"
    );
    let rain = get("?q=rain").await;
    assert_eq!(
        ids(&rain),
        vec![one, two, three],
        "title 5 > label 3 > body 1"
    );
    assert!(!ids(&rain).contains(&draft));
    assert_eq!(rain["items"][2]["match"]["fields"], json!(["body"]));
    assert!(rain["items"][2]["match"]["snippet"]
        .as_str()
        .unwrap()
        .contains("rain"));
    assert_eq!(rain["items"][1]["match"]["fields"], json!(["labels"]));
    assert_eq!(
        ids(&get("?q=rain&sort=newest").await),
        vec![three, two, one]
    );
    assert_eq!(ids(&get("?q=rain+lava").await), vec![two]);
    assert_eq!(ids(&get("?q=nothing").await), Vec::<i64>::new());
    assert!(get("").await["items"][0].get("match").is_none());
    // Paging: offset/limit in, total/limit/offset out; `cursor` reads as `offset`.
    let page = get("?limit=2&offset=1").await;
    assert_eq!(
        (
            ids(&page),
            page["total"].as_i64(),
            page["limit"].as_i64(),
            page["offset"].as_i64()
        ),
        (vec![two, one], Some(3), Some(2), Some(1))
    );
    assert_eq!(ids(&get("?limit=1&cursor=2").await), vec![one]);
    // saved sort, and `remixed` reads as newest.
    app.post(
        &format!("/api/community/resources/{one}/save"),
        Some(&b),
        json!({}),
    )
    .await;
    assert_eq!(ids(&get("?sort=saved").await)[0], one);
    assert_eq!(ids(&get("?sort=remixed").await), vec![three, two, one]);
    let (s, _) = app
        .get("/api/community/resources?sort=oldest", Some(&b))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .get(
            &format!("/api/community/resources?q={}", "字".repeat(101)),
            Some(&b),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------- the PI hides a post

#[tokio::test]
async fn the_pi_hides_a_post_and_the_owner_cannot_put_it_back() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let owner = app.teacher("T-HIDE-OWNER", "general").await;
    let other = app.teacher("T-HIDE-OTHER", "general").await;
    let pi = app.pi_token().await;
    let ws = simple_worksheet(&app, &owner, "Hide Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");
    let (_, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "name": "anonymous"}),
        )
        .await;
    let ws_post = v["post_id"].as_i64().unwrap();
    let r = resource(
        &app,
        &owner,
        json!({"title": "圖", "body": "b", "name": "name", "shared": true}),
    )
    .await;
    let rid = r["id"].as_i64().unwrap();
    let (s, img) = upload(
        &app,
        &format!("/api/community/resources/{rid}/images"),
        &owner,
        "a.png",
        &png(),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let image = img["id"].as_i64().unwrap();
    app.put(
        &format!("/api/community/resources/{rid}"),
        Some(&owner),
        json!({"images": [image]}),
    )
    .await;
    assert_eq!(image_status(&app, &other, image).await, StatusCode::OK);

    // Only the PI lists and hides; the list names the research id even of an anonymous post.
    let (s, _) = app.get("/api/admin/community/posts", Some(&owner)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = app.get("/api/admin/community/posts", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let ws_item = items.iter().find(|i| i["post_id"] == ws_post).unwrap();
    assert_eq!(
        (
            ws_item["kind"].as_str(),
            ws_item["title"].as_str(),
            ws_item["research_id"].as_str(),
            ws_item["hidden"].as_bool()
        ),
        (
            Some("worksheet"),
            Some("Hide Sheet"),
            Some("T-HIDE-OWNER"),
            Some(false)
        )
    );
    let hide = |post: i64, hidden: bool, token: String| {
        let app = &app;
        async move {
            app.put(
                &format!("/api/admin/community/posts/{post}/hidden"),
                Some(&token),
                json!({"hidden": hidden}),
            )
            .await
        }
    };
    let (s, _) = hide(rid, true, owner.clone()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = hide(999_999, true, pi.clone()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    for post in [ws_post, rid] {
        let (s, v) = hide(post, true, pi.clone()).await;
        assert_eq!(
            (s, v["hidden"].as_bool()),
            (StatusCode::OK, Some(true)),
            "{v}"
        );
    }
    // Off the wall for everybody, pictures included.
    let (_, wall) = app.get("/api/community/worksheets", Some(&other)).await;
    assert_eq!(wall["total"], 0);
    let (_, wall) = app.get("/api/community/resources", Some(&other)).await;
    assert_eq!(wall["total"], 0);
    let (s, _) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&other))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .get(&format!("/api/community/resources/{rid}"), Some(&other))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(
        image_status(&app, &other, image).await,
        StatusCode::NOT_FOUND
    );
    let (s, _) = app
        .post(
            &format!("/api/community/resources/{rid}/save"),
            Some(&other),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // The owner sees it, marked hidden; sharing and editing do not lift it.
    assert_eq!(image_status(&app, &owner, image).await, StatusCode::OK);
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["hidden"], true);
    let (_, mine) = app.get("/api/community/resources/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["hidden"], true);
    let (_, v) = app
        .put(
            &share,
            Some(&owner),
            json!({"shared": true, "name": "name", "note": "再試"}),
        )
        .await;
    assert_eq!(
        (v["shared"].as_bool(), v["hidden"].as_bool()),
        (Some(true), Some(true))
    );
    let (_, v) = app
        .put(
            &format!("/api/community/resources/{rid}"),
            Some(&owner),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(v["hidden"], true);
    app.put(
        &format!("/api/community/resources/{rid}"),
        Some(&owner),
        json!({"shared": true, "name": "name"}),
    )
    .await;
    let (_, wall) = app.get("/api/community/resources", Some(&other)).await;
    assert_eq!(wall["total"], 0);
    // The PI can still find and restore a post the owner withdrew.
    let (_, only) = app
        .get("/api/admin/community/posts?hidden=true", Some(&pi))
        .await;
    assert_eq!(only["items"].as_array().unwrap().len(), 2);
    let (_, none) = app
        .get("/api/admin/community/posts?hidden=false", Some(&pi))
        .await;
    assert_eq!(none["items"].as_array().unwrap().len(), 0);
    for post in [ws_post, rid] {
        let (s, _) = hide(post, false, pi.clone()).await;
        assert_eq!(s, StatusCode::OK);
    }
    let (_, wall) = app.get("/api/community/resources", Some(&other)).await;
    assert_eq!(wall["total"], 1);
    let (_, wall) = app.get("/api/community/worksheets", Some(&other)).await;
    assert_eq!(wall["total"], 1);
    // Logged once per change, with ids and labels only.
    let logged = usage(&app, "community_post_hidden").await;
    assert_eq!(logged.len(), 4);
    assert_eq!(
        logged[0],
        json!({"post_id": ws_post, "kind": "worksheet", "hidden": true})
    );
}

// ---------------------------------------------------------------- research log

#[tokio::test]
async fn research_events_carry_ids_counts_and_labels_never_free_text() {
    let dir = TempDir::new();
    let Some(app) = resources_app(&dir).await else {
        return;
    };
    let t = app.teacher("T-LOG", "general").await;
    let other = app.teacher("T-LOG2", "general").await;
    let ws = simple_worksheet(&app, &t, "Log Sheet").await;
    let share = format!("/api/worksheets/{ws}/share");
    let (_, img) = upload(&app, &format!("{share}/images"), &t, "a.png", &png()).await;
    // An upload that is not kept is not counted: `images` is what went on the wall.
    upload(&app, &format!("{share}/images"), &t, "b.png", &png()).await;
    let (_, v) = app
        .put(
            &share,
            Some(&t),
            json!({"shared": true, "name": "name", "note": NOTE, "images": [img["id"]],
                                      "links": [{"url": LINK, "label": "SECRET-LABEL-WORDS"}]}),
        )
        .await;
    let post = v["post_id"].as_i64().unwrap();
    app.put(&share, Some(&t), json!({"shared": false})).await;
    let r = resource(
        &app,
        &t,
        json!({"title": "SECRET-TITLE-WORDS", "body": NOTE, "name": "anonymous", "shared": true,
        "links": [{"url": LINK}]}),
    )
    .await;
    let rid = r["id"].as_i64().unwrap();
    app.put(
        &format!("/api/community/resources/{rid}"),
        Some(&t),
        json!({"body": "改過 SECRET-NOTE-WORDS"}),
    )
    .await;
    app.get(&format!("/api/community/resources/{rid}"), Some(&other))
        .await;
    app.get(&format!("/api/community/resources/{rid}"), Some(&t))
        .await;
    app.post(
        &format!("/api/community/resources/{rid}/save"),
        Some(&other),
        json!({}),
    )
    .await;
    app.delete(
        &format!("/api/community/resources/{rid}/save"),
        Some(&other),
    )
    .await;
    app.put(
        &format!("/api/community/resources/{rid}"),
        Some(&t),
        json!({"shared": false}),
    )
    .await;
    app.delete(&format!("/api/community/resources/{rid}"), Some(&t))
        .await;

    let shared = usage(&app, "community_share").await;
    assert_eq!(
        shared[0],
        json!({"worksheet_id": ws, "post_id": post, "name": "name", "allow_remix": true,
               "update": false, "note": true, "links": 1, "images": 1})
    );
    assert_eq!(
        usage(&app, "community_unshare").await[0],
        json!({"worksheet_id": ws, "post_id": post})
    );
    let rs = usage(&app, "community_resource_shared").await;
    assert_eq!(
        rs[0],
        json!({"post_id": rid, "name": "anonymous", "update": false, "body": true, "links": 1, "images": 0,
               "link": "none", "linked_lesson_id": null, "linked_worksheet_id": null})
    );
    assert_eq!(rs[1]["update"], true);
    assert_eq!(
        usage(&app, "community_resource_unshared").await,
        vec![json!({"post_id": rid})]
    );
    assert_eq!(
        usage(&app, "community_resource_deleted").await,
        vec![json!({"post_id": rid, "images": 0})]
    );
    assert_eq!(
        usage(&app, "community_resource_view").await,
        vec![
            json!({"post_id": rid, "own": false}),
            json!({"post_id": rid, "own": true})
        ]
    );
    assert_eq!(
        usage(&app, "community_resource_save").await,
        vec![json!({"post_id": rid})]
    );
    assert_eq!(
        usage(&app, "community_resource_unsave").await,
        vec![json!({"post_id": rid})]
    );
    let all: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event LIKE 'community%' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    let text = serde_json::to_string(&all).unwrap();
    for secret in ["SECRET-", "example.org", "T-LOG"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

// ---------------------------------------------------------------- the migration

#[tokio::test]
async fn the_migration_moves_share_state_into_posts_and_keeps_the_old_columns() {
    let seed = |db: sqlx::PgPool| async move {
        sqlx::raw_sql(
            r#"
            INSERT INTO teachers (id, research_id, school_track) VALUES
              (801, 'T-OLD-OWNER', 'general'), (802, 'T-OLD-SAVER', 'general');
            INSERT INTO worksheets (id, teacher_id, title, material, settings, suggested, brief,
                                    shared_at, share_name, share_allow_remix) VALUES
              (901, 801, 'Shared code', '{}', '{}', '{}', '{}', '2026-11-01 10:00:00+00', 'code', FALSE),
              (902, 801, 'Shared anon', '{}', '{}', '{}', '{}', '2026-11-02 10:00:00+00', 'anonymous', TRUE),
              (903, 801, 'Withdrawn but saved', '{}', '{}', '{}', '{}', NULL, NULL, FALSE),
              (904, 801, 'Private', '{}', '{}', '{}', '{}', NULL, NULL, TRUE);
            INSERT INTO worksheet_saves (teacher_id, worksheet_id, created_at) VALUES
              (802, 901, '2026-11-05 10:00:00+00'), (802, 903, '2026-11-06 10:00:00+00');
            "#,
        )
        .execute(&db)
        .await
        .expect("older rows");
    };
    let Some(app) = TestApp::new_seeded(|_| {}, Some(70), seed).await else {
        return;
    };
    type Post = (i64, String, Option<String>, bool, bool, String, String);
    let posts: Vec<Post> = sqlx::query_as(
        "SELECT worksheet_id, kind, share_name, allow_remix, shared_at IS NOT NULL, title, body
           FROM community_posts ORDER BY worksheet_id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        posts,
        vec![
            (
                // Shared under the research id, by an owner with no 公開名稱: anonymous since 0098.
                901,
                "worksheet".into(),
                Some("anonymous".into()),
                false,
                true,
                "".into(),
                "".into()
            ),
            (
                902,
                "worksheet".into(),
                Some("anonymous".into()),
                true,
                true,
                "".into(),
                "".into()
            ),
            (
                903,
                "worksheet".into(),
                None,
                false,
                false,
                "".into(),
                "".into()
            ),
        ]
    );
    let shared_at: String = sqlx::query_scalar(
        "SELECT to_char(shared_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') FROM community_posts WHERE worksheet_id = 901",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(shared_at, "2026-11-01 10:00");
    let saves: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT s.teacher_id, p.worksheet_id FROM community_saves s
           JOIN community_posts p ON p.id = s.post_id ORDER BY p.worksheet_id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(saves, vec![(802, 901), (802, 903)]);
    // The old columns and table are still there, untouched.
    assert_eq!(count(&app, "SELECT COUNT(*) FROM worksheet_saves").await, 2);
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM worksheets WHERE shared_at IS NOT NULL"
        )
        .await,
        2
    );

    // The migrations after the backfill (0073 組合學習單) ran over the same rows.
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM worksheet_compose_sources").await,
        0
    );

    // And the new code reads the backfilled state: the saver sees 901 only (903 is withdrawn).
    community_on(&app).await;
    let saver = app.teacher("T-OLD-SAVER", "general").await;
    let (s, v) = app.get("/api/community/saves", Some(&saver)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (
            v["items"].as_array().map(Vec::len),
            v["unavailable"].as_i64()
        ),
        (Some(0), Some(1))
    );
}

// ---------------------------------------------------------------- links to a lesson or worksheet

const PRIVATE_EXAMPLE: &str = "SECRET-LESSON-EXAMPLE-HERON";
const PRIVATE_CLASS_NOTE: &str = "SECRET-LESSON-CLASS-NOTE-BADGER";
const LESSON_NAME: &str = "第三課 動物園";
const UNIT_NAME: &str = "動物單元";

/// A lesson of `t` with private fields filled in; returns `(unit, lesson)`.
async fn lesson_of(app: &TestApp, t: &str) -> (i64, i64) {
    let unit = app.create_unit(t, UNIT_NAME).await;
    let lesson = app.create_lesson(t, unit, LESSON_NAME).await;
    let (s, v) = app
        .put(
            &format!("/api/lessons/{lesson}"),
            Some(t),
            json!({"my_example": PRIVATE_EXAMPLE, "class_description": PRIVATE_CLASS_NOTE}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    (unit, lesson)
}

async fn share_worksheet(app: &TestApp, t: &str, ws: i64, name: &str) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}/share"),
            Some(t),
            json!({"shared": true, "name": name}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn detail_of(app: &TestApp, t: &str, id: &Value) -> Value {
    let (s, v) = app
        .get(&format!("/api/community/resources/{id}"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

#[tokio::test]
async fn only_your_own_live_lesson_or_worksheet_can_be_linked() {
    let app = test_app!();
    community_on(&app).await;
    let t = app.teacher("T-LNK-V", "general").await;
    let other = app.teacher("T-LNK-V2", "general").await;
    let (_, others_lesson) = lesson_of(&app, &other).await;
    let others_ws = simple_worksheet(&app, &other, "Not Yours").await;
    let own_ws = simple_worksheet(&app, &t, "Mine").await;
    let (_, own_lesson) = lesson_of(&app, &t).await;

    for (link, message) in [
        (
            json!({"kind": "lesson", "id": others_lesson}),
            "找不到這個課例。",
        ),
        (
            json!({"kind": "lesson", "id": 987_654_321}),
            "找不到這個課例。",
        ),
        (
            json!({"kind": "worksheet", "id": others_ws}),
            "找不到這份學習單。",
        ),
    ] {
        let (s, v) = app
            .post(
                "/api/community/resources",
                Some(&t),
                json!({"title": "X", "body": "y", "link": link}),
            )
            .await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
        assert_eq!(v["error"]["message"], message, "{v}");
    }
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM community_posts WHERE kind = 'resource'"
        )
        .await,
        0
    );
    // Unknown fields and kinds are refused.
    for link in [
        json!({"kind": "unit", "id": 1}),
        json!({"kind": "lesson", "id": 1, "x": 1}),
    ] {
        let (s, _) = app
            .post(
                "/api/community/resources",
                Some(&t),
                json!({"title": "X", "body": "y", "link": link}),
            )
            .await;
        assert_eq!(
            s,
            StatusCode::UNPROCESSABLE_ENTITY
                .min(StatusCode::BAD_REQUEST)
                .max(s)
        );
        assert!(s.is_client_error());
    }

    let r = resource(
        &app,
        &t,
        json!({"title": "有關聯", "body": "y", "link": {"kind": "lesson", "id": own_lesson}}),
    )
    .await;
    assert_eq!(r["link"]["kind"], "lesson");
    let put = |body: Value| {
        let app = &app;
        let t = &t;
        let id = r["id"].clone();
        async move {
            app.put(&format!("/api/community/resources/{id}"), Some(t), body)
                .await
        }
    };
    // Absent: unchanged. Somebody else's: 404 and nothing changes. Another kind replaces it.
    let (s, v) = put(json!({"title": "改標題"})).await;
    assert_eq!(
        (s, v["link"]["id"].as_i64()),
        (StatusCode::OK, Some(own_lesson)),
        "{v}"
    );
    let (s, _) = put(json!({"link": {"kind": "worksheet", "id": others_ws}})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, v) = put(json!({"link": {"kind": "worksheet", "id": own_ws}})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["link"]["kind"].as_str(), v["link"]["id"].as_i64()),
        (Some("worksheet"), Some(own_ws))
    );
    let (s, v) = put(json!({"link": null})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v.get("link").is_none(), "{v}");
}

#[tokio::test]
async fn others_read_the_lesson_name_and_nothing_else_of_it() {
    let app = test_app!();
    community_on(&app).await;
    let owner = app.teacher("T-LNK-L1", "general").await;
    let reader = app.teacher("T-LNK-L2", "general").await;
    let (unit, lesson) = lesson_of(&app, &owner).await;
    let draft = resource(
        &app,
        &owner,
        json!({"title": "草稿", "body": "x", "link": {"kind": "lesson", "id": lesson}}),
    )
    .await;
    // Not on the wall yet: the owner is told nobody sees the link, the others find no post.
    assert_eq!(draft["link"]["shown_to_others"], false, "{draft}");
    assert_eq!(draft["related_lesson"], Value::Null);
    let (s, _) = app
        .get(
            &format!("/api/community/resources/{}", draft["id"]),
            Some(&reader),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    for name in ["name", "anonymous"] {
        let (s, v) = app
            .put(
                &format!("/api/community/resources/{}", draft["id"]),
                Some(&owner),
                json!({"shared": true, "name": name}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["link"]["shown_to_others"], true);
        assert_eq!(v["link"]["id"], lesson);
        assert_eq!(v["link"]["title"], LESSON_NAME);
        assert_eq!(v["link"]["unit_title"], UNIT_NAME);

        let seen = detail_of(&app, &reader, &draft["id"]).await;
        assert_eq!(
            seen["related_lesson"],
            json!({"title": LESSON_NAME, "unit_title": UNIT_NAME}),
            "{seen}"
        );
        let (_, wall) = app.get("/api/community/resources", Some(&reader)).await;
        assert_eq!(wall["items"][0]["related_lesson"]["title"], LESSON_NAME);
        // Everything the other teacher gets back, in any of the views.
        let (_, saves_resp) = app
            .post(
                &format!("/api/community/resources/{}/save", draft["id"]),
                Some(&reader),
                json!({}),
            )
            .await;
        let (_, saved) = app
            .get("/api/community/resources/saves", Some(&reader))
            .await;
        for body in [&seen, &wall, &saves_resp, &saved] {
            let text = body.to_string();
            for secret in [
                PRIVATE_EXAMPLE,
                PRIVATE_CLASS_NOTE,
                "linked_lesson",
                "\"link\"",
            ] {
                assert!(!text.contains(secret), "{secret} in {text}");
            }
            // No way to open the lesson or its unit.
            assert!(!text.contains(&format!("/lessons/{lesson}")));
            assert!(!text.contains(&format!("/units/{unit}")));
        }
        if name == "anonymous" {
            for body in [&seen, &wall, &saved] {
                assert!(!body.to_string().contains("T-LNK-L1"), "{body}");
            }
            assert_eq!(seen["owner_name"], "一位老師");
        } else {
            assert_eq!(seen["owner_name"], "T-LNK-L1");
        }
        let (s, _) = app
            .delete(
                &format!("/api/community/resources/{}/save", draft["id"]),
                Some(&reader),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }

    // Withdrawn: the name is gone with the post. Deleting the lesson drops the link.
    let id = draft["id"].clone();
    let (s, _) = app
        .put(
            &format!("/api/community/resources/{id}"),
            Some(&owner),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .put(
            &format!("/api/community/resources/{id}"),
            Some(&owner),
            json!({"shared": true, "name": "name"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = app
        .delete(&format!("/api/lessons/{lesson}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let seen = detail_of(&app, &reader, &id).await;
    assert_eq!(seen["related_lesson"], Value::Null, "{seen}");
    assert!(detail_of(&app, &owner, &id).await.get("link").is_none());
}

#[tokio::test]
async fn a_linked_worksheet_shows_only_under_the_same_name_on_the_wall() {
    let app = test_app!();
    community_on(&app).await;
    let owner = app.teacher("T-LNK-W1", "general").await;
    let reader = app.teacher("T-LNK-W2", "general").await;
    let ws = simple_worksheet(&app, &owner, "搭配的學習單").await;
    let r = resource(
        &app,
        &owner,
        json!({"title": "搭配資源", "body": "x", "shared": true, "name": "anonymous",
               "link": {"kind": "worksheet", "id": ws}}),
    )
    .await;
    let id = r["id"].clone();
    let related = |v: &Value| v["related_worksheet"].clone();

    // The worksheet is not shared: neither side shows it, the owner is told why not.
    assert_eq!(r["link"]["shown_to_others"], false);
    assert_eq!(r["link"]["title"], "搭配的學習單");
    assert_eq!(related(&detail_of(&app, &reader, &id).await), Value::Null);

    // Shared under a code while the resource is anonymous: still hidden (it would name her).
    share_worksheet(&app, &owner, ws, "name").await;
    let seen = detail_of(&app, &reader, &id).await;
    assert_eq!(related(&seen), Value::Null, "{seen}");
    assert!(!seen.to_string().contains("T-LNK-W1"));
    assert_eq!(
        detail_of(&app, &owner, &id).await["link"]["shown_to_others"],
        false
    );
    let (_, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    assert_eq!(pv["resources"], json!([]), "{pv}");

    // The same name: shown, in both directions.
    share_worksheet(&app, &owner, ws, "anonymous").await;
    let seen = detail_of(&app, &reader, &id).await;
    assert_eq!(
        related(&seen),
        json!({"id": ws, "title": "搭配的學習單"}),
        "{seen}"
    );
    assert_eq!(
        detail_of(&app, &owner, &id).await["link"]["shown_to_others"],
        true
    );
    let (_, wall) = app.get("/api/community/resources", Some(&reader)).await;
    assert_eq!(wall["items"][0]["related_worksheet"]["id"], ws);
    let (s, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        pv["resources"],
        json!([{"id": id, "title": "搭配資源"}]),
        "{pv}"
    );

    // A link to a worksheet never reaches the others' copy of the resource as an owner link.
    assert!(seen.get("link").is_none());

    // The PI takes the resource down: the preview stops listing it.
    let pi = app.pi_token().await;
    let post_id: i64 = sqlx::query_scalar("SELECT id FROM community_posts WHERE kind = 'resource'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let (s, v) = app
        .put(
            &format!("/api/admin/community/posts/{post_id}/hidden"),
            Some(&pi),
            json!({"hidden": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    assert_eq!(pv["resources"], json!([]));
    let (s, _) = app
        .put(
            &format!("/api/admin/community/posts/{post_id}/hidden"),
            Some(&pi),
            json!({"hidden": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    // The worksheet is withdrawn: the link is not shown any more.
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{ws}/share"),
            Some(&owner),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(related(&detail_of(&app, &reader, &id).await), Value::Null);

    // With the second switch off nothing of the resource side is served.
    put_settings(&app, json!({"resources_enabled": false})).await;
    share_worksheet(&app, &owner, ws, "anonymous").await;
    let (_, pv) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    assert_eq!(pv["resources"], json!([]));
}

#[tokio::test]
async fn the_shared_event_records_the_link_by_number_only() {
    let app = test_app!();
    community_on(&app).await;
    let t = app.teacher("T-LNK-E", "general").await;
    let (_, lesson) = lesson_of(&app, &t).await;
    let ws = simple_worksheet(&app, &t, "事件用").await;
    resource(
        &app,
        &t,
        json!({"title": "A", "body": "x", "shared": true, "name": "name"}),
    )
    .await;
    resource(
        &app,
        &t,
        json!({"title": "B", "body": "x", "shared": true, "name": "name",
               "link": {"kind": "lesson", "id": lesson}}),
    )
    .await;
    resource(
        &app,
        &t,
        json!({"title": "C", "body": "x", "shared": true, "name": "name",
               "link": {"kind": "worksheet", "id": ws}}),
    )
    .await;
    let events = usage(&app, "community_resource_shared").await;
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["link"], "none");
    assert_eq!(events[0]["linked_lesson_id"], Value::Null);
    assert_eq!(
        (
            events[1]["link"].as_str(),
            events[1]["linked_lesson_id"].as_i64()
        ),
        (Some("lesson"), Some(lesson))
    );
    assert_eq!(
        (
            events[2]["link"].as_str(),
            events[2]["linked_worksheet_id"].as_i64()
        ),
        (Some("worksheet"), Some(ws))
    );
    let text = serde_json::to_string(&events).unwrap();
    for word in [LESSON_NAME, UNIT_NAME, "事件用", PRIVATE_EXAMPLE] {
        assert!(!text.contains(word), "{word} in {text}");
    }
}

#[tokio::test]
async fn remix_saves_once_and_reads_only_live_public_links() {
    let app = test_app!();
    community_on(&app).await;
    let owner = app.teacher("T-ORIG", "general").await;
    let reader = app.teacher("T-REMIX", "general").await;
    let ws = simple_worksheet(&app, &owner, "影片學習單").await;
    let direct = json!({"url": LINK, "label": "暖身", "kind": "video"});
    let video = json!({"url": "https://youtu.be/abcdefghijk", "label": "影片", "kind": "video"});
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}/share"),
            Some(&owner),
            json!({"shared":true,"allow_remix":true,"name":"name","links":[direct]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let r = resource(
        &app,
        &owner,
        json!({"title":"教材","shared":true,"name":"name","links":[video],
        "link":{"kind":"worksheet","id":ws}}),
    )
    .await;
    let (_, preview) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    assert_eq!(preview["resources"][0]["links"][0], video);
    let mut copy = 0;
    for _ in 0..2 {
        let (s, v) = app
            .post(
                &format!("/api/community/worksheets/{ws}/remix"),
                Some(&reader),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        copy = v["worksheet_id"].as_i64().unwrap();
    }
    assert_eq!(usage(&app, "community_save").await.len(), 1);
    let path = format!("/api/worksheets/{copy}/resources");
    let (_, page) = app.get(&path, Some(&reader)).await;
    assert_eq!(page["original_links"], json!([direct, video]));
    let (s, v) = app
        .put(
            &format!("/api/community/resources/{}", r["id"]),
            Some(&owner),
            json!({"shared":false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, page) = app.get(&path, Some(&reader)).await;
    assert_eq!(page["original_links"], json!([direct]));
    app.put(
        &format!("/api/worksheets/{ws}/share"),
        Some(&owner),
        json!({"shared":false}),
    )
    .await;
    let (_, page) = app.get(&path, Some(&reader)).await;
    assert_eq!(page, json!({"items":[],"unavailable":0}));
}
