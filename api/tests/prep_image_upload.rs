//! A picture attached in the prep chat: when the storage refuses the write, the teacher is told
//! the file did not save, not that no storage is set up.

#[macro_use]
mod common;

use std::io::Cursor;
use std::sync::Arc;

use axum::http::StatusCode;
use bytes::Bytes;
use manna_api::storage::{ByteRange, ByteStream, Storage, StorageConfig, StorageError};
use serde_json::json;

use common::Part;

/// A storage that reads nothing and refuses every write.
struct RefusesWrites;

#[async_trait::async_trait]
impl Storage for RefusesWrites {
    fn backend(&self) -> &'static str {
        "fs"
    }
    async fn put(&self, _: &str, _: &str, _: Bytes) -> Result<(), StorageError> {
        Err(StorageError::Other(anyhow::anyhow!("disk full")))
    }
    async fn get(&self, _: &str, _: Option<ByteRange>) -> Result<ByteStream, StorageError> {
        Err(StorageError::NotFound)
    }
    async fn delete(&self, _: &str) -> Result<(), StorageError> {
        Ok(())
    }
    async fn exists(&self, _: &str) -> Result<bool, StorageError> {
        Ok(false)
    }
}

fn png() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        20,
        20,
        image::Rgb([9, 90, 200]),
    ))
    .write_to(&mut out, image::ImageFormat::Png)
    .unwrap();
    out.into_inner()
}

#[tokio::test]
async fn a_failing_write_does_not_say_there_is_no_storage() {
    let dir = std::env::temp_dir().join(format!("manna-prep-img-{}", manna_api::auth::new_token()));
    let mut app = test_app!(|c: &mut manna_api::config::Config| {
        c.storage = StorageConfig::fs(dir.clone());
    });
    let t = app.teacher("T-PREP-IMG", "general").await;
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({ "kind": "worksheet",
                    "material": { "title": "The Umbrella Stand", "text": "Mrs. Lin put out a stand." } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let path = format!("/api/prep-sessions/{}/images", v["id"].as_i64().unwrap());

    let (s, ok) = app
        .post_multipart(&path, Some(&t), &[Part::File("file", "a.png", &png())])
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ok}");

    app.state.storage = Some(Arc::new(RefusesWrites));
    app.app = manna_api::build_app(app.state.clone());
    let (s, v) = app
        .post_multipart(&path, Some(&t), &[Part::File("file", "a.png", &png())])
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");
    let message = v.to_string();
    assert!(!message.contains("沒有設定"), "{message}");
    assert!(message.contains("檔案沒有存成功"), "{message}");
    let _ = std::fs::remove_dir_all(dir);
}
