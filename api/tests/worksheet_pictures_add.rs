//! 「加一張圖」 (issue #355 part 1): adding a NEW picture slot to a worksheet block — either a
//! picture Manna draws or the teacher's own upload. Covers the new slot at the end of the
//! block's `image_slots` and its picture row, the 修改歷程 entry 「加了一張圖」 and 復原上一版
//! taking the picture away again, the checks on the description and the caption, the block's
//! two-slot limit, the cap on Manna's pictures, pictures off, and 重畫 of an uploaded picture
//! that was added without a caption.

#[macro_use]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use manna_api::worksheet::images::ImageConfig;
use manna_api::AppState;
use serde_json::{json, Value};

use common::err_message;
use common::fixtures::passage;
use common::fixtures::png;
use common::storage::{fake_images, TempDir};
use common::Part;

// ---------------------------------------------------------------- harness

async fn direct(app: &common::TestApp, t: &str, text: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({ "material": { "title": "The Umbrella Stand", "text": text } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

async fn generate(app: &common::TestApp, t: &str, id: i64) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(t, id).await
}

/// Once no picture job of `state` holds a row any more.
async fn wait_released(state: &AppState) {
    for _ in 0..800 {
        if state.images.live_ids().is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("picture jobs still hold rows {:?}", state.images.live_ids());
}

/// One slot of a `WorksheetImages`: either `GET /api/worksheets/:id/images` itself, or the
/// `images` of a `WorksheetState` (`state["images"]`).
fn slot<'a>(images: &'a Value, slot_id: &str) -> &'a Value {
    images["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["slot_id"] == slot_id)
        .unwrap_or_else(|| panic!("no slot {slot_id} in {images}"))
}

/// Every slot of the content, in order: (block id, slot).
fn slots_of(state: &Value) -> Vec<(String, Value)> {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| {
            let id = b["id"].as_str().unwrap().to_string();
            b["image_slots"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(move |s| (id.clone(), s))
        })
        .collect()
}

async fn sheet(app: &common::TestApp, t: &str, id: i64, audience: &str) -> Value {
    let (s, v) = app
        .get(
            &format!("/api/worksheets/{id}/sheet?audience={audience}"),
            Some(t),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// The pictures a sheet prints, in order.
fn printed_images(sheet: &Value) -> Vec<Value> {
    sheet["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["images"].as_array().cloned().unwrap_or_default())
        .collect()
}

/// One block of the content.
fn block_of(state: &Value, block_id: &str) -> Value {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == block_id)
        .cloned()
        .unwrap_or_else(|| panic!("no block {block_id} in {state}"))
}

/// The slots of one block, in order.
fn block_slots(block: &Value) -> Vec<Value> {
    block["image_slots"].as_array().cloned().unwrap_or_default()
}

/// The first block that still has room for a picture (at most two per block).
fn block_with_room(state: &Value) -> String {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| block_slots(b).len() < 2)
        .map(|b| b["id"].as_str().unwrap().to_string())
        .expect("every block already has 2 slots")
}

/// How many pictures Manna already drew for this worksheet.
fn generated_pictures(state: &Value) -> usize {
    state["images"]["slots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["source"] == "generated" && s["status"] != "skipped")
        .count()
}

// ---------------------------------------------------------------- 請 Manna 畫

#[tokio::test]
async fn manna_draws_a_picture_in_a_new_slot_and_undo_takes_it_away() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::fake()), None));
    let t = app.teacher("T-PIC-ADD-1", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let state = generate(&app, &t, id).await;
    let block_id = block_with_room(&state);
    let before = block_slots(&block_of(&state, &block_id));
    let description = "兩位學生在教室裡看地圖";

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/pictures"),
            Some(&t),
            json!({ "description": description, "caption": "Look at the map." }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let after = block_slots(&block_of(&v, &block_id));
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    let added = after.last().unwrap();
    let new_id = added["id"].as_str().unwrap().to_string();
    assert_eq!(added["kind"], "scene");
    assert_eq!(added["purpose_zh"], description);
    assert_eq!(added["prompt_en"], description);
    assert_eq!(added["caption"], "Look at the map.");
    assert!(
        slots_of(&v)
            .iter()
            .any(|(b, s)| b == &block_id && s["id"] == new_id.as_str()),
        "the new slot is in the content"
    );
    let status = slot(&v["images"], &new_id)["status"].as_str().unwrap();
    assert!(
        ["queued", "running", "done"].contains(&status),
        "{status} in {v}"
    );

    // Made in the background like any generated picture.
    wait_released(&app.state).await;
    let (s, images) = app
        .get(&format!("/api/worksheets/{id}/images"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{images}");
    let done = slot(&images, &new_id);
    assert_eq!(done["status"], "done", "{images}");
    assert_eq!(done["source"], "generated");
    assert_eq!(done["block_id"], block_id.as_str());

    // 修改歷程 says what happened, and 復原上一版 takes the picture away again.
    let (s, history) = app
        .get(
            &format!("/api/worksheets/{id}/blocks/{block_id}/history"),
            Some(&t),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{history}");
    let text = history.to_string();
    assert!(text.contains("pictures"), "{text}");
    assert!(text.contains("加了一張圖"), "{text}");

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/undo"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let back = block_slots(&block_of(&v, &block_id));
    assert_eq!(back.len(), before.len(), "{back:?}");
    assert!(
        back.iter().all(|s| s["id"] != new_id.as_str()),
        "the slot is gone"
    );
}

// ---------------------------------------------------------------- 上傳我的圖

#[tokio::test]
async fn the_teachers_own_picture_goes_into_a_new_slot() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::fake()), None));
    let t = app.teacher("T-PIC-ADD-2", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let state = generate(&app, &t, id).await;
    let block_id = block_with_room(&state);
    let before = block_slots(&block_of(&state, &block_id));

    let (s, v) = app
        .post_multipart(
            &format!("/api/worksheets/{id}/blocks/{block_id}/pictures/upload"),
            Some(&t),
            &[
                Part::File("file", "map.png", &png(40, 30)),
                Part::Text("caption", "My map"),
            ],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let after = block_slots(&block_of(&v, &block_id));
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    let added = after.last().unwrap();
    let new_id = added["id"].as_str().unwrap().to_string();
    assert_eq!(added["kind"], "scene");
    assert_eq!(added["purpose_zh"], "老師上傳的圖");
    assert_eq!(added["prompt_en"], "My map");
    assert_eq!(added["caption"], "My map");
    let picture = slot(&v["images"], &new_id);
    assert_eq!(
        (picture["status"].as_str(), picture["source"].as_str()),
        (Some("done"), Some("upload"))
    );

    // Printed under the block, and not labelled as AI-made.
    let teacher = sheet(&app, &t, id, "teacher").await;
    let printed = printed_images(&teacher);
    let mine = printed
        .iter()
        .find(|i| i["slot_id"] == new_id.as_str())
        .unwrap_or_else(|| panic!("no picture for {new_id} in {printed:?}"));
    assert_eq!(mine["status"], "done");
    assert_eq!(mine["ai_generated"], false);
}

// ---------------------------------------------------------------- the checks

#[tokio::test]
async fn adding_a_picture_is_checked() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::fake()), None));
    let t = app.teacher("T-PIC-ADD-3", "general").await;
    let other = app.teacher("T-PIC-ADD-3B", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let state = generate(&app, &t, id).await;
    let block_id = block_with_room(&state);
    let before = block_slots(&block_of(&state, &block_id)).len();
    let path = format!("/api/worksheets/{id}/blocks/{block_id}/pictures");

    // Someone else's worksheet: 404 for both.
    let (s, _) = app
        .post(
            &path,
            Some(&other),
            json!({ "description": "兩位學生在教室裡看地圖" }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .post_multipart(
            &format!("{path}/upload"),
            Some(&other),
            &[Part::File("file", "mine.png", &png(20, 20))],
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // An unknown block.
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/nope/pictures"),
            Some(&t),
            json!({ "description": "兩位學生在教室裡看地圖" }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(err_message(&v), "找不到這個區塊。");

    // The description and the caption.
    let (s, v) = app
        .post(&path, Some(&t), json!({ "description": "   " }))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), "請寫一句要畫什麼。");
    let (s, v) = app
        .post(
            &path,
            Some(&t),
            json!({ "description": "like https://example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("網址"), "{v}");
    let (s, v) = app
        .post(
            &path,
            Some(&t),
            json!({ "description": "兩位學生在教室裡看地圖", "caption": "x".repeat(81) }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("圖說"), "{v}");

    // Only pictures, by upload.
    let (s, v) = app
        .post_multipart(
            &format!("{path}/upload"),
            Some(&t),
            &[Part::File("file", "notes.txt", b"a note")],
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(err_message(&v).contains("只能上傳圖片"), "{v}");

    // Two slots is the most a block can have.
    for _ in before..2 {
        let (s, v) = app
            .post_multipart(
                &format!("{path}/upload"),
                Some(&t),
                &[Part::File("file", "mine.png", &png(20, 20))],
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (s, v) = app
        .post_multipart(
            &format!("{path}/upload"),
            Some(&t),
            &[Part::File("file", "again.png", &png(20, 20))],
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一區已經有 2 個圖片位置了"),
        "{v}"
    );
    let (s, v) = app
        .post(
            &path,
            Some(&t),
            json!({ "description": "兩位學生在教室裡看地圖" }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).contains("這一區已經有 2 個圖片位置了"),
        "{v}"
    );
}

// ---------------------------------------------------------------- pictures off

#[tokio::test]
async fn with_pictures_off_only_an_upload_can_be_added() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::disabled()), None));
    let t = app.teacher("T-PIC-ADD-4", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let (s, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    let mut content = state["content"].clone();
    content["blocks"] = json!([{
        "id": "b1", "kind": "activity", "title": "Look", "instructions": "Look at it.",
    }]);
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let block_id = block_with_room(&v);
    assert_eq!(block_id, "b1");

    // Manna cannot draw here, but the teacher's own picture goes in.
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/pictures"),
            Some(&t),
            json!({ "description": "兩位學生在教室裡看地圖" }),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");
    assert_eq!(
        err_message(&v),
        "這個環境沒有開啟 AI 產圖；請上傳自己的圖。"
    );
    let (s, v) = app
        .post_multipart(
            &format!("/api/worksheets/{id}/blocks/{block_id}/pictures/upload"),
            Some(&t),
            &[Part::File("file", "mine.png", &png(30, 20))],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let slots = block_slots(&block_of(&v, &block_id));
    assert_eq!(slots.len(), 1, "{slots:?}");
    let added = slot(&v["images"], slots[0]["id"].as_str().unwrap());
    assert_eq!(
        (added["status"].as_str(), added["source"].as_str()),
        (Some("done"), Some("upload"))
    );
}

// ---------------------------------------------------------------- the cap

#[tokio::test]
async fn manna_stops_drawing_new_pictures_at_the_cap() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(fake_images(|c| c.max_per_worksheet = 1)), None));
    let t = app.teacher("T-PIC-ADD-5", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let state = generate(&app, &t, id).await;
    let used = generated_pictures(&state);

    // A block of its own, with room for a picture.
    let mut content = state["content"].clone();
    content["blocks"] = json!([{
        "id": "b1", "kind": "activity", "title": "Look", "instructions": "Look at it.",
    }]);
    let (s, state) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{state}");
    let block_id = block_with_room(&state);
    let path = format!("/api/worksheets/{id}/blocks/{block_id}/pictures");

    // If the generated worksheet drew nothing, Manna's first picture fills the cap.
    if used == 0 {
        let (s, v) = app
            .post(
                &path,
                Some(&t),
                json!({ "description": "兩位學生在教室裡看地圖" }),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        app.wait_images(&t, id).await;
    }

    let (s, v) = app
        .post(
            &path,
            Some(&t),
            json!({ "description": "兩位學生在教室裡看地圖" }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(
        err_message(&v).starts_with("這份學習單自動產生的圖已經到上限"),
        "{v}"
    );
    // 上傳自己的圖 is still allowed.
    let (s, v) = app
        .post_multipart(
            &format!("{path}/upload"),
            Some(&t),
            &[Part::File("file", "mine.png", &png(20, 20))],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(block_slots(&block_of(&v, &block_id)).len(), 1);
}

// ---------------------------------------------------------------- 重畫 without a description

#[tokio::test]
async fn redrawing_an_uploaded_picture_without_a_caption_needs_a_note() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::fake()), None));
    let t = app.teacher("T-PIC-ADD-6", "general").await;
    let id = direct(&app, &t, &passage("")).await;
    let state = generate(&app, &t, id).await;
    let block_id = block_with_room(&state);

    let (s, v) = app
        .post_multipart(
            &format!("/api/worksheets/{id}/blocks/{block_id}/pictures/upload"),
            Some(&t),
            &[Part::File("file", "mine.png", &png(30, 20))],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let slots = block_slots(&block_of(&v, &block_id));
    let added = slots.last().unwrap();
    let slot_id = added["id"].as_str().unwrap().to_string();
    assert_eq!(
        added["prompt_en"], "",
        "no description came with the picture"
    );

    let base = format!("/api/worksheets/{id}/image-slots/{slot_id}");
    let (s, v) = app
        .post(&format!("{base}/regenerate"), Some(&t), json!({}))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(
        err_message(&v),
        "這張圖沒有畫面描述；重畫時請寫一句要畫什麼。"
    );
    let (s, v) = app
        .post(
            &format!("{base}/regenerate"),
            Some(&t),
            json!({ "hint": "a sunny park" }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let status = slot(&v, &slot_id)["status"].as_str().unwrap();
    assert!(
        ["queued", "running", "done"].contains(&status),
        "{status} in {v}"
    );
}
