//! Phase 2.10 (docs/API.md「掃描檔與 OCR」) with the fake OCR provider: images and scanned or
//! broken PDFs are read in the background after the upload; progress; a failed page; the manual
//! re-run and its refusals; the 409s while a file is being read; the 照我的學習單做 turn that
//! waits for its sample's OCR; and the restart recovery.
//!
//! Every image and PDF here is generated in the test. Rendering PDFs needs `pdftoppm`
//! (poppler-utils): the tests that do are skipped with a message when it is missing locally,
//! and fail in CI (which installs it).

use crate::common;

use std::time::Duration;

use axum::http::StatusCode;
use manna_api::config::Config;
use manna_api::embedding::EmbeddingConfig;
use manna_api::material_embeddings::{embed_text, similar, Similar};
use manna_api::materials::ocr::{self, OcrConfig};
use manna_api::materials::pictures;
use manna_api::storage::StorageConfig;
use serde_json::{json, Value};

use common::db::{material_ocr_interactions, Interaction};
use common::err_message;
use common::fixtures::{pdf_lines as pdf, png};
use common::storage::TempDir;
use common::Part;

// ---------------------------------------------------------------- harness

/// Whether PDF pages can be rendered here. Missing locally: the test is skipped (it runs in
/// CI); missing in CI: a failure.
fn poppler() -> bool {
    let has = |bin: &str| std::process::Command::new(bin).arg("-v").output().is_ok();
    if has("pdftoppm") && has("pdfinfo") {
        return true;
    }
    if std::env::var_os("CI").is_some() {
        panic!("pdftoppm and pdfinfo (poppler-utils) must be installed for the OCR tests in CI");
    }
    eprintln!("skipping: pdftoppm (poppler-utils) is not installed here; this test runs in CI");
    false
}

/// A page of ordinary text: enough for a clean text layer.
const LINES: [&str; 6] = [
    "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.",
    "A sign said: take one if you need it, and bring it back later.",
    "Her neighbors laughed at the idea and were sure of the result.",
    "In the first month, twelve of the thirty umbrellas disappeared.",
    "However, something unexpected followed in the second month.",
    "Today the stand holds more umbrellas than it did at the start.",
];

async fn upload(app: &common::TestApp, t: &str, filename: &str, data: &[u8]) -> Value {
    let (s, v) = app
        .post_multipart(
            "/api/materials/upload",
            Some(t),
            &[Part::File("file", filename, data)],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn material(app: &common::TestApp, t: &str, id: i64) -> Value {
    let (s, v) = app.get(&format!("/api/materials/{id}"), Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// Polls the material until its OCR run is over; returns it.
async fn finished_ocr(app: &common::TestApp, t: &str, id: i64) -> Value {
    app.poll_until(
        &format!("/api/materials/{id}"),
        t,
        |v| !matches!(v["ocr"]["status"].as_str(), Some("queued" | "running")),
        "material OCR",
    )
    .await
}

fn id_of(v: &Value) -> i64 {
    v["id"].as_i64().unwrap()
}

fn texts(v: &Value) -> Vec<String> {
    v["paragraphs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap().to_string())
        .collect()
}

fn pages(v: &Value) -> Vec<i64> {
    v["paragraphs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["page"].as_i64().unwrap_or(0))
        .collect()
}

/// The fake's three paragraphs of page `n` (Section-Header, two Text blocks; the Picture and
/// the Page-Footer are left out).
fn fake_page(n: i64, marker: &str) -> Vec<String> {
    vec![
        format!("Page {n}"),
        format!("Scanned text on page {n}{marker}."),
        format!("第 {n} 頁的第二段：Tom & Jerry <ran>."),
    ]
}

async fn stored_pages(app: &common::TestApp, id: i64) -> Value {
    sqlx::query_scalar::<_, Option<Value>>("SELECT ocr_pages FROM materials WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap()
        .unwrap_or(Value::Null)
}

// ---------------------------------------------------------------- images

#[tokio::test]
async fn an_image_is_read_by_ocr_after_the_upload() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-1", "general").await;
    let photo = png(320, 200);

    // The upload answers at once: OCR is queued, the text status is what it was.
    let up = upload(&app, &t, "board OCRMARK1.png", &photo).await;
    let id = id_of(&up);
    assert_eq!(up["kind"], "image");
    assert_eq!(up["text_status"], "not_applicable");
    assert_eq!(up["text_source"], "file");
    assert_eq!(
        up["ocr"],
        json!({ "status": "queued", "done_pages": 0, "total_pages": 1, "error": null })
    );

    let done = finished_ocr(&app, &t, id).await;
    assert_eq!(
        done["ocr"],
        json!({ "status": "done", "done_pages": 1, "total_pages": 1, "error": null })
    );
    assert_eq!(done["text_status"], "ready");
    assert_eq!(done["text_source"], "ocr");
    assert_eq!(texts(&done), fake_page(1, " OCRMARK1"));
    assert_eq!(pages(&done), [1, 1, 1]);
    assert_eq!(done["paragraphs"][0]["id"], "p1");
    assert_eq!(done["text"], fake_page(1, " OCRMARK1").join("\n\n"));
    assert_eq!(done["revision"], up["revision"].as_i64().unwrap() + 1);
    assert_eq!(done["text_truncated"], false);
    assert_eq!(done["looks_like_worksheet"], false);
    // The list says the same.
    let (_, list) = app.get("/api/materials", Some(&t)).await;
    assert_eq!(list["materials"][0]["ocr"]["status"], "done");
    assert_eq!(list["materials"][0]["text_source"], "ocr");

    // The raw blocks are kept, every label with its box; pictures are counted.
    let raw = stored_pages(&app, id).await;
    assert_eq!(raw[0]["page"], 1);
    assert_eq!(raw[0]["pictures"], 1);
    let labels: Vec<&str> = raw[0]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        ["Section-Header", "Text", "Text", "Picture", "Page-Footer"]
    );
    assert_eq!(raw[0]["blocks"][0]["bbox"], json!([60, 40, 940, 90]));

    // One logged call: page, image size and hash, output length. Never the image or the text.
    let calls = material_ocr_interactions(&app, id).await;
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!((call.status.as_str(), call.attempt), ("shown", 1));
    assert_eq!(call.provider, "fake");
    assert_eq!(call.input_snapshot["page"], 1);
    assert_eq!(call.input_snapshot["image"]["bytes"], photo.len());
    assert_eq!(
        call.input_snapshot["image"]["sha256"],
        manna_api::auth::sha256_hex(&photo)
    );
    let output = call.output.clone().unwrap();
    assert!(output["chars"].as_u64().unwrap() > 100, "{output}");
    assert_eq!(output.as_object().unwrap().len(), 1, "{output}");
    let logged = format!("{} {}", call.input_snapshot, output);
    assert!(
        !logged.contains("Scanned") && !logged.contains("base64"),
        "{logged}"
    );
    let finished: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'material_ocr_finished' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0]["status"], "done");

    // DOCX, TXT and a PDF with a good text layer are never read by OCR.
    let txt = upload(&app, &t, "notes.txt", b"First line.\n\nSecond line.").await;
    assert_eq!(txt["ocr"]["status"], "none");
    let clean = upload(&app, &t, "handout.pdf", &pdf(&[LINES.to_vec()])).await;
    assert_eq!(clean["text_status"], "ready", "{clean}");
    assert_eq!(clean["ocr"]["status"], "none");
    assert_eq!(clean["text_source"], "file");
}

#[tokio::test]
async fn progress_and_a_run_where_nothing_can_be_read() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-2", "general").await;

    // Progress: queued in the answer, then running at 0 of 1, then done at 1 of 1.
    let up = upload(&app, &t, "slow FAKE_OCR_SLOW.png", &png(64, 64)).await;
    let id = id_of(&up);
    assert_eq!(up["ocr"]["status"], "queued");
    let mut seen_running = false;
    for _ in 0..200 {
        let v = material(&app, &t, id).await;
        if v["ocr"]["status"] == "running" {
            assert_eq!(v["ocr"]["done_pages"], 0);
            assert_eq!(v["ocr"]["total_pages"], 1);
            assert_eq!(
                v["text_status"], "not_applicable",
                "unchanged while it runs"
            );
            seen_running = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(seen_running, "the run is seen running");
    let done = finished_ocr(&app, &t, id).await;
    assert_eq!(
        (
            done["ocr"]["done_pages"].as_i64(),
            done["ocr"]["total_pages"].as_i64()
        ),
        (Some(1), Some(1))
    );

    // Every page fails (twice: a 5xx is retried once): the run fails, the text stays.
    let down = upload(&app, &t, "broken FAKE_OCR_DOWN.png", &png(48, 48)).await;
    let down_id = id_of(&down);
    let failed = finished_ocr(&app, &t, down_id).await;
    assert_eq!(failed["ocr"]["status"], "failed");
    let error = failed["ocr"]["error"].as_str().unwrap();
    assert!(error.contains("沒有一頁辨識成功"), "{error}");
    assert_eq!(failed["text_status"], "not_applicable");
    assert_eq!(failed["text_source"], "file");
    let calls = material_ocr_interactions(&app, down_id).await;
    assert_eq!(calls.len(), 2, "one retry");
    assert_eq!(
        calls
            .iter()
            .map(|c| (c.status.as_str(), c.attempt))
            .collect::<Vec<_>>(),
        [("error", 1), ("error", 2)]
    );
    assert_eq!(calls[1].retry_of, Some(calls[0].id));
}

// ---------------------------------------------------------------- manual re-run, refusals

#[tokio::test]
async fn ocr_can_be_run_again_by_hand() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-3", "general").await;
    let other = app.teacher("T-OCR-3B", "general").await;

    let up = upload(&app, &t, "page.png", &png(100, 80)).await;
    let id = id_of(&up);
    let first = finished_ocr(&app, &t, id).await;
    assert_eq!(first["ocr"]["status"], "done");

    let (s, again) = app
        .post(&format!("/api/materials/{id}/ocr"), Some(&t), json!({}))
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{again}");
    assert_eq!(
        again["ocr"],
        json!({ "status": "queued", "done_pages": 0, "total_pages": 1, "error": null })
    );
    assert_eq!(
        again["text_status"], "ready",
        "the old text stays meanwhile"
    );
    let second = finished_ocr(&app, &t, id).await;
    assert_eq!(second["ocr"]["status"], "done");
    // The same text: the paragraphs keep their ids and the revision stays.
    assert_eq!(second["paragraphs"], first["paragraphs"]);
    assert_eq!(second["revision"], first["revision"]);
    assert_eq!(material_ocr_interactions(&app, id).await.len(), 2);

    // Only the owner, only uploaded PDFs and images.
    let (s, _) = app
        .post(&format!("/api/materials/{id}/ocr"), Some(&other), json!({}))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, pasted) = app
        .post(
            "/api/materials",
            Some(&t),
            json!({ "kind": "text", "title": "Pasted", "text": "Only text." }),
        )
        .await;
    let (_, link) = app
        .post(
            "/api/materials",
            Some(&t),
            json!({ "kind": "link", "title": "Talk", "url": "https://example.org/talk" }),
        )
        .await;
    let txt = upload(&app, &t, "notes.txt", b"Plain text file.").await;
    for m in [&pasted, &link, &txt] {
        let (s, v) = app
            .post(
                &format!("/api/materials/{}/ocr", m["id"]),
                Some(&t),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(
            err_message(&v),
            "只有上傳的 PDF 與圖片可以用 OCR 重新讀取。"
        );
    }

    // A run already open: 409.
    let slow = upload(&app, &t, "slow FAKE_OCR_SLOW.png", &png(60, 60)).await;
    let (s, v) = app
        .post(
            &format!("/api/materials/{}/ocr", slow["id"]),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(
        err_message(&v),
        "這份檔案正在辨識文字（第 1／1 頁），完成後再試一次。"
    );
    finished_ocr(&app, &t, id_of(&slow)).await;

    // An environment without OCR says so.
    let off_dir = TempDir::new();
    let off =
        test_app!(|c: &mut Config| c.storage = StorageConfig::fs(off_dir.path().to_path_buf()));
    let t2 = off.teacher("T-OCR-3C", "general").await;
    let image = upload(&off, &t2, "photo.png", &png(30, 30)).await;
    assert_eq!(image["ocr"]["status"], "none", "OCR off: nothing queued");
    let (s, v) = off
        .post(
            &format!("/api/materials/{}/ocr", image["id"]),
            Some(&t2),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");
}

#[tokio::test]
async fn a_file_being_read_is_refused_with_409() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-4", "general").await;
    let up = upload(&app, &t, "worksheet FAKE_OCR_SLOW.png", &png(90, 120)).await;
    let id = id_of(&up);
    let busy = "這份檔案正在辨識文字（第 1／1 頁），完成後再試一次。";

    let (s, v) = app
        .post("/api/worksheets", Some(&t), json!({ "material_id": id }))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_message(&v), busy);
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({ "kind": "worksheet", "material_id": id }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_message(&v), busy);
    let (s, v) = app
        .post(
            "/api/worksheet-templates",
            Some(&t),
            json!({ "material_id": id }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_message(&v), busy);

    // Once it is read, the same requests go through.
    let done = finished_ocr(&app, &t, id).await;
    assert_eq!(done["text_status"], "ready");
    let (s, v) = app
        .post(
            "/api/worksheet-templates",
            Some(&t),
            json!({ "material_id": id }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let (s, v) = app
        .post("/api/worksheets", Some(&t), json!({ "material_id": id }))
        .await;
    assert!(s.is_success(), "{s} {v}");
}

// ---------------------------------------------------------------- 照我的學習單做 waits

const PASSAGE: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.\n\n\
    Her neighbors laughed at the idea. They were sure every umbrella would be gone.\n\n\
    In the first month, twelve of the thirty umbrellas did disappear.";

#[tokio::test]
async fn a_scanned_sample_is_read_before_its_template() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-5", "general").await;
    let sample = upload(&app, &t, "my worksheet FAKE_OCR_SLOW.png", &png(200, 280)).await;
    let sample_id = id_of(&sample);

    let (s, started) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({
                "kind": "worksheet",
                "material": { "title": "The Umbrella Stand", "text": PASSAGE },
                "template_material_id": sample_id,
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{started}");
    let turn = started["turns"][0].clone();
    assert_eq!(turn["status"], "running");
    assert_eq!(turn["phase"], "ocr", "{turn}");
    assert_eq!(turn["ocr"], json!({ "done_pages": 0, "total_pages": 1 }));
    assert_eq!(turn["template"]["status"], "extracting");
    assert_eq!(turn["worksheet"], Value::Null);

    let done = app.wait_session(&t, id_of(&started)).await;
    let turn = done["turns"][0].clone();
    assert_eq!(turn["status"], "done", "{turn}");
    assert!(turn.get("phase").is_none(), "{turn}");
    assert!(turn.get("ocr").is_none(), "{turn}");
    assert_eq!(turn["template"]["status"], "ready");
    assert!(turn["worksheet"]["id"].is_i64(), "{turn}");
    let read = material(&app, &t, sample_id).await;
    assert_eq!(read["text_source"], "ocr");

    // A sample whose OCR fails: the template fails, and so does the turn.
    let bad = upload(
        &app,
        &t,
        "bad FAKE_OCR_SLOW FAKE_OCR_DOWN.png",
        &png(70, 70),
    )
    .await;
    let (s, started) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({
                "kind": "worksheet",
                "material": { "title": "Again", "text": PASSAGE },
                "template_material_id": bad["id"],
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{started}");
    assert_eq!(started["turns"][0]["phase"], "ocr");
    let failed = app.wait_session(&t, id_of(&started)).await;
    let turn = failed["turns"][0].clone();
    assert_eq!(turn["status"], "failed", "{turn}");
    assert!(
        turn["error"]
            .as_str()
            .unwrap()
            .contains("文字辨識（OCR）沒有成功"),
        "{turn}"
    );
    assert_eq!(turn["template"]["status"], "failed");
}

// ---------------------------------------------------------------- restarts

#[tokio::test]
async fn open_runs_are_resumed_or_failed_after_a_restart() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let t = app.teacher("T-OCR-6", "general").await;
    let up = upload(&app, &t, "page.png", &png(50, 50)).await;
    let id = id_of(&up);
    finished_ocr(&app, &t, id).await;
    let interrupt = |minutes: i32| {
        sqlx::query(
            "UPDATE materials SET ocr_status = 'running', ocr_done_pages = 0, ocr_pages = NULL,
                    ocr_error = NULL, ocr_started_at = now() - make_interval(mins => $2)
              WHERE id = $1",
        )
        .bind(id)
        .bind(minutes)
    };

    // A run nobody holds, long past `OCR_TIMEOUT_SECS × pages + 120`: reported as failed.
    interrupt(60).execute(&app.db).await.unwrap();
    let stale = material(&app, &t, id).await;
    assert_eq!(stale["ocr"]["status"], "failed");
    assert!(stale["ocr"]["error"].as_str().unwrap().contains("中斷"));
    // A recent one is left alone (its job may still be running elsewhere).
    interrupt(1).execute(&app.db).await.unwrap();
    assert_eq!(material(&app, &t, id).await["ocr"]["status"], "running");

    // At startup a new process takes it over and finishes it.
    let restarted = dir.state(&app.db, None, Some(OcrConfig::fake()));
    assert_eq!(ocr::recover(&restarted).await.unwrap(), 1);
    let resumed = finished_ocr(&app, &t, id).await;
    assert_eq!(resumed["ocr"]["status"], "done");
    assert_eq!(texts(&resumed), fake_page(1, ""));

    // Without OCR after the restart, the run cannot go on: failed.
    interrupt(1).execute(&app.db).await.unwrap();
    let without = dir.state(&app.db, None, Some(OcrConfig::disabled()));
    assert_eq!(ocr::recover(&without).await.unwrap(), 0);
    let v = material(&app, &t, id).await;
    assert_eq!(v["ocr"]["status"], "failed");
    assert!(v["ocr"]["error"].as_str().unwrap().contains("系統更新後"));
}

#[tokio::test]
async fn knowledge_base_files_never_read_are_started_at_startup() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    let kb = app.account("KB-OCR-1", "general", "kb_manager").await.0;
    let t = app.teacher("T-OCR-7", "general").await;

    // A knowledge-base image and a teacher's own image, both read after their uploads.
    let (s, card) = app
        .post_multipart(
            "/api/admin/library",
            Some(&kb),
            &[
                Part::Text("category", "學測英文"),
                Part::File("file", "kb.png", &png(40, 40)),
            ],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{card}");
    let platform = id_of(&card);
    finished_ocr(&app, &t, platform).await;
    let own = id_of(&upload(&app, &t, "own.png", &png(40, 40)).await);
    finished_ocr(&app, &t, own).await;

    // As if both had been uploaded before OCR existed.
    sqlx::query(
        "UPDATE materials SET ocr_status = 'none', ocr_pages = NULL, ocr_error = NULL,
                text = '', paragraphs = '[]', text_status = 'not_applicable', text_source = 'file'
          WHERE id = ANY($1)",
    )
    .bind(vec![platform, own])
    .execute(&app.db)
    .await
    .unwrap();

    // Without OCR nothing starts; with it, only the knowledge-base file, once.
    let without = dir.state(&app.db, None, Some(OcrConfig::disabled()));
    assert_eq!(ocr::backfill_platform(&without).await.unwrap(), 0);
    let restarted = dir.state(&app.db, None, Some(OcrConfig::fake()));
    assert_eq!(ocr::backfill_platform(&restarted).await.unwrap(), 1);
    let read = finished_ocr(&app, &t, platform).await;
    assert_eq!(read["ocr"]["status"], "done");
    assert_eq!(texts(&read), fake_page(1, ""));
    assert_eq!(material(&app, &t, own).await["ocr"]["status"], "none");
    assert_eq!(ocr::backfill_platform(&restarted).await.unwrap(), 0);
}

// ---------------------------------------------------------------- PDFs (need pdftoppm)

#[tokio::test]
async fn a_scanned_pdf_is_read_page_by_page() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    if !poppler() {
        return;
    }
    let t = app.teacher("T-OCR-7", "general").await;

    // No text layer, three pages, page 2 fails (twice).
    let scan = pdf(&[vec![], vec![], vec![]]);
    let up = upload(&app, &t, "scan LESSON9 FAKE_OCR_FAIL.pdf", &scan).await;
    let id = id_of(&up);
    assert_eq!(up["text_status"], "no_text");
    assert_eq!(up["page_count"], 3);
    assert_eq!(
        up["ocr"],
        json!({ "status": "queued", "done_pages": 0, "total_pages": 3, "error": null })
    );
    let mut last_done = 0;
    let done = loop {
        let v = material(&app, &t, id).await;
        let n = v["ocr"]["done_pages"].as_i64().unwrap();
        assert!(n >= last_done && n <= 3, "progress only goes up: {v}");
        last_done = n;
        if !matches!(v["ocr"]["status"].as_str(), Some("queued" | "running")) {
            break v;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(
        done["ocr"],
        json!({ "status": "done", "done_pages": 3, "total_pages": 3,
                "error": "第 2 頁沒有辨識成功。" })
    );
    assert_eq!(done["text_status"], "ready");
    let mut expected = fake_page(1, " LESSON9");
    expected.extend(fake_page(3, " LESSON9"));
    assert_eq!(texts(&done), expected);
    assert_eq!(pages(&done), [1, 1, 1, 3, 3, 3]);
    let calls = material_ocr_interactions(&app, id).await;
    let page_two: Vec<&Interaction> = calls
        .iter()
        .filter(|c| c.input_snapshot["page"] == 2)
        .collect();
    assert_eq!(page_two.len(), 2, "page 2 was tried twice");
    assert!(page_two.iter().all(|c| c.status == "error"));
    assert_eq!(calls.len(), 4);
    let raw = stored_pages(&app, id).await;
    assert_eq!(raw.as_array().unwrap().len(), 3);
    assert!(raw[1]["error"].is_string(), "{raw}");
    let rendered = &calls
        .iter()
        .find(|c| c.status == "shown")
        .unwrap()
        .input_snapshot;
    assert_eq!(rendered["image"]["content_type"], "image/png");

    // A text layer that is there but broken (a few characters a page) is read again.
    let poor = upload(&app, &t, "thin.pdf", &pdf(&[vec!["Hi"], vec!["p. 2"]])).await;
    assert_eq!(poor["text_status"], "ready", "{poor}");
    assert_eq!(poor["ocr"]["status"], "queued");
    let read = finished_ocr(&app, &t, id_of(&poor)).await;
    assert_eq!(read["text_source"], "ocr");
    assert_eq!(pages(&read), [1, 1, 1, 2, 2, 2]);

    // By hand, on a PDF with a good text layer.
    let clean = upload(&app, &t, "handout.pdf", &pdf(&[LINES.to_vec()])).await;
    assert_eq!(clean["ocr"]["status"], "none");
    let (s, v) = app
        .post(
            &format!("/api/materials/{}/ocr", clean["id"]),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let reread = finished_ocr(&app, &t, id_of(&clean)).await;
    assert_eq!(reread["text_source"], "ocr");
    assert_eq!(texts(&reread), fake_page(1, ""));
}

#[tokio::test]
async fn long_pdfs_are_cut_at_the_page_limit_and_runs_resume_where_they_stopped() {
    let dir = TempDir::new();
    let app = test_app!(|c: &mut Config| {
        dir.configure(None, Some(OcrConfig::fake()))(c);
        c.ocr.max_pages = 2;
    });
    if !poppler() {
        return;
    }
    let t = app.teacher("T-OCR-8", "general").await;
    let up = upload(&app, &t, "long.pdf", &pdf(&[vec![], vec![], vec![]])).await;
    let id = id_of(&up);
    assert_eq!(up["ocr"]["total_pages"], 2);
    let done = finished_ocr(&app, &t, id).await;
    assert_eq!(done["ocr"]["error"], "這份檔案有 3 頁，只辨識了前 2 頁。");
    assert_eq!(done["text_truncated"], true);
    assert_eq!(pages(&done), [1, 1, 1, 2, 2, 2]);

    // Interrupted after page 1: the resumed run reads page 2 only.
    let page_one = json!([{ "page": 1, "pictures": 0,
        "blocks": [{ "label": "Text", "text": "Kept from before the restart.", "bbox": null }] }]);
    sqlx::query(
        "UPDATE materials SET ocr_status = 'running', ocr_done_pages = 1, ocr_pages = $2,
                ocr_started_at = now() - interval '1 minute'
          WHERE id = $1",
    )
    .bind(id)
    .bind(&page_one)
    .execute(&app.db)
    .await
    .unwrap();
    let before = material_ocr_interactions(&app, id).await.len();
    let mut config = OcrConfig::fake();
    config.max_pages = 2;
    assert_eq!(
        ocr::recover(&dir.state(&app.db, None, Some(config)))
            .await
            .unwrap(),
        1
    );
    let resumed = finished_ocr(&app, &t, id).await;
    let mut expected = vec!["Kept from before the restart.".to_string()];
    expected.extend(fake_page(2, ""));
    assert_eq!(texts(&resumed), expected);
    let calls = material_ocr_interactions(&app, id).await;
    assert_eq!(calls.len(), before + 1, "only page 2 was read again");
    assert_eq!(calls.last().unwrap().input_snapshot["page"], 2);
}

// ---------------------------------------------------------------- 初稿檢核: a PDF draft (pdftoppm)

/// The text layer of a made-up one-page worksheet (the fake's `FAKE_WORKSHEET`) that lost its
/// lines: one line in drawing order, the reading order lost, words glued where lines met, answer
/// lines and bullets turned into dots and stars.
const DRAFT_LAYER: &str = "1.2.a. cage*b. stable*rabbit horse Pet Place Q2. Why does Kim get up \
    early?2. Write about your ideal pet on p.40~41.Name:........Class:....No.:....Unit 2 Owners \
    at HomeMy Ideal PetLearn and Write Sentence Check - Find out who feeds the pets.Q1. Where \
    does Ben live?Circle, Match & Say!***Content Objective: I can name five pets and say what \
    owners do at home.1. Watch the video at https://example.org/pets-video and look at thepets \
    in it.";

/// Text the layer has and OCR does not read (a fifth of the letters).
const UNREAD: &str = " Language Objective: I can say which pet I want and tell my partner why \
    I like that pet very much.";

/// The blocks of that worksheet: the header part, then one per task, in reading order, with
/// OCR's slips (earIy, vide0, 4O) spelled as in the text layer.
const DRAFT_BLOCKS: [&str; 4] = [
    "My Ideal Pet\nName: ________ Class: ____ No.: ____\nContent Objective: I can name five pets and say what owners do at home.",
    "❶ Sentence Check — Find out who feeds the pets.\nQ1. Where does Ben live?\nQ2. Why does Kim get up early?",
    "❷ Circle, Match & Say!\nPet | Place\n1. rabbit | a. cage\n2. horse | b. stable",
    "Learn and Write\n1. Watch the video at https://example.org/pets-video and look at the pets in it.\n2. Write about your ideal pet on p.40~41.",
];

/// An upload from the 初稿檢核 form: `read_layout=true`.
async fn upload_draft(app: &common::TestApp, t: &str, filename: &str, data: &[u8]) -> Value {
    let (s, v) = app
        .post_multipart(
            "/api/materials/upload",
            Some(t),
            &[
                Part::Text("read_layout", "true"),
                Part::File("file", filename, data),
            ],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn open_review(id: i64) -> Value {
    json!({
        "source_material_id": id,
        "material": { "title": "Lesson text", "text": PASSAGE },
    })
}

/// A draft review of the uploaded draft: its detail, and what `draft_review_created` logged.
async fn review(app: &common::TestApp, t: &str, id: i64) -> (Value, Value) {
    let (s, created) = app
        .post("/api/draft-reviews", Some(t), open_review(id))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let (s, detail) = app
        .get(&format!("/api/draft-reviews/{}", created["id"]), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{detail}");
    let logged: Value = sqlx::query_scalar(
        "SELECT payload FROM usage_logs
          WHERE event = 'draft_review_created' AND payload->>'review_id' = $1",
    )
    .bind(created["id"].to_string())
    .fetch_one(&app.db)
    .await
    .unwrap();
    (detail, logged)
}

fn block_texts(detail: &Value) -> Vec<String> {
    detail["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["text"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn a_draft_pdf_is_read_by_ocr_cut_by_its_layout_and_checked_against_its_text_layer() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, Some(OcrConfig::fake())));
    if !poppler() {
        return;
    }
    let t = app.teacher("T-OCR-DRAFT", "general").await;

    // Its text layer looks fine to the library's rules, but from the draft form it is read by OCR
    // anyway. While it is read, the review waits for it (no new upload needed).
    let layer = pdf(&[vec![DRAFT_LAYER]]);
    let library = upload(
        &app,
        &t,
        "ideal pets.pdf",
        &pdf(&[vec![&format!("{DRAFT_LAYER} ")]]),
    )
    .await;
    assert_eq!(library["ocr"]["status"], "none", "{library}");
    let up = upload_draft(
        &app,
        &t,
        "ideal pets FAKE_OCR_WORKSHEET FAKE_OCR_SLOW.pdf",
        &layer,
    )
    .await;
    assert_eq!(up["text_status"], "ready");
    assert_eq!(up["ocr"]["status"], "queued", "{up}");
    let id = id_of(&up);
    let (s, v) = app
        .post("/api/draft-reviews", Some(&t), open_review(id))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(err_message(&v).contains("正在辨識文字"), "{v}");
    let read = finished_ocr(&app, &t, id).await;
    assert_eq!(read["text_source"], "ocr");
    let (detail, logged) = review(&app, &t, id).await;
    assert_eq!(block_texts(&detail), DRAFT_BLOCKS);
    assert!(detail["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b["page"] == 1));
    assert!(detail.get("notice").is_none(), "{detail}");
    assert_eq!(logged["read_by"], "ocr");
    assert_eq!(logged["coverage"], 100);
    assert!(
        !logged.to_string().contains("Ideal"),
        "numbers only: {logged}"
    );
    // The same file again from the draft form: the material already read is used.
    let again = upload_draft(
        &app,
        &t,
        "ideal pets FAKE_OCR_WORKSHEET FAKE_OCR_SLOW.pdf",
        &layer,
    )
    .await;
    assert_eq!(
        (again["id"].as_i64(), again["reused"].as_bool()),
        (Some(id), Some(true))
    );
    assert_eq!(again["ocr"]["status"], "done");

    // A text layer with a line OCR did not read: the review says something may be missing. This
    // one has lost its lines (one line of 449 letters), so even the library reads it by OCR.
    let longer = pdf(&[vec![&format!("{DRAFT_LAYER}{UNREAD}")]]);
    let up = upload(&app, &t, "partial FAKE_OCR_WORKSHEET.pdf", &longer).await;
    assert_eq!(up["ocr"]["status"], "queued", "{up}");
    finished_ocr(&app, &t, id_of(&up)).await;
    let (detail, logged) = review(&app, &t, id_of(&up)).await;
    assert_eq!(block_texts(&detail), DRAFT_BLOCKS);
    assert_eq!(
        detail["notice"],
        "Manna 讀這份檔案時可能漏了一些文字，請對照原檔檢查。"
    );
    assert_eq!(logged["read_by"], "ocr");
    let coverage = logged["coverage"].as_i64().unwrap();
    assert!((60..90).contains(&coverage), "{logged}");
    // Once she has edited it, the draft shown is hers: the note stays with version 1.
    let path = format!("/api/draft-reviews/{}", detail["id"]);
    let mut blocks: Vec<Value> = block_texts(&detail)
        .iter()
        .enumerate()
        .map(|(i, text)| json!({ "text": text, "from": i }))
        .collect();
    blocks[0] = json!({ "text": "My Ideal Pet\nName: ________", "from": 0 });
    let (s, v) = app
        .post(
            &format!("{path}/versions"),
            Some(&t),
            json!({ "version_no": 1, "blocks": blocks }),
        )
        .await;
    assert_eq!(
        (s, v["version_no"].as_i64()),
        (StatusCode::OK, Some(2)),
        "{v}"
    );
    let (_, edited) = app.get(&path, Some(&t)).await;
    assert_eq!(edited["version_no"], 2);
    assert!(edited.get("notice").is_none(), "{edited}");
    let (_, first) = app.get(&format!("{path}?version_no=1"), Some(&t)).await;
    assert_eq!(first["notice"], detail["notice"]);

    // OCR read something else than the file holds: the draft is cut from its text layer.
    let other = pdf(&[LINES.to_vec()]);
    let up = upload_draft(&app, &t, "story FAKE_OCR_WORKSHEET.pdf", &other).await;
    finished_ocr(&app, &t, id_of(&up)).await;
    let (detail, logged) = review(&app, &t, id_of(&up)).await;
    assert_eq!(logged["read_by"], "text");
    assert!(logged["coverage"].as_i64().unwrap() < 60, "{logged}");
    assert!(detail["notice"]
        .as_str()
        .unwrap()
        .contains("改用檔案裡的文字"));
    let texts = block_texts(&detail).join("\n");
    assert!(
        texts.starts_with("Mrs. Lin put an umbrella stand"),
        "{texts}"
    );
    assert!(!texts.contains("Ideal"), "{texts}");
}

#[tokio::test]
async fn a_draft_pdf_ocr_would_cut_short_or_change_under_other_work_is_cut_from_its_text() {
    let dir = TempDir::new();
    let app = test_app!(|c: &mut Config| {
        dir.configure(None, Some(OcrConfig::fake()))(c);
        c.ocr.max_pages = 2;
    });
    let t = app.teacher("T-OCR-DRAFT-TEXT", "general").await;

    // More pages than OCR reads: it would keep the first two and the review refuse the draft as
    // cut short. The text layer has all of it, so the draft is cut from that, as before.
    let deck = pdf(&[LINES.to_vec(), LINES.to_vec(), LINES.to_vec()]);
    let up = upload_draft(&app, &t, "pet deck.pdf", &deck).await;
    assert_eq!(up["ocr"]["status"], "none", "{up}");
    assert_eq!(up["draft_note"]["reason"], "too_many_pages");
    assert_eq!(
        up["draft_note"]["message"],
        "這份 PDF 有 3 頁，文字辨識最多讀 2 頁，所以這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。"
    );
    let (detail, logged) = review(&app, &t, id_of(&up)).await;
    assert_eq!(logged["read_by"], "text");
    let blocks = detail["blocks"].as_array().unwrap();
    assert_eq!(blocks.last().unwrap()["page"], 3, "{detail}");

    // Longer than a review takes: said at once, OCR not started, refused when sent. (A Word
    // draft is told the same.)
    let line = "Ben feeds the rabbit and walks to school with his sister every morning.";
    let long = pdf(&[vec![line; 120], vec![line; 120]]);
    let up = upload_draft(&app, &t, "long draft.pdf", &long).await;
    assert_eq!(up["ocr"]["status"], "none", "{up}");
    assert_eq!(up["draft_note"]["reason"], "too_long");
    let message = up["draft_note"]["message"].as_str().unwrap();
    assert!(message.contains("檢核最多 16,000 字"), "{message}");
    let (s, v) = app
        .post("/api/draft-reviews", Some(&t), open_review(id_of(&up)))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), message);

    // The same file again, already in her library with a note on it: OCR would replace the
    // paragraphs the note is on, so it is not read again; the draft is cut from its text.
    let story = pdf(&[LINES.to_vec()]);
    let library = upload(&app, &t, "story.pdf", &story).await;
    assert_eq!(library["ocr"]["status"], "none");
    let id = id_of(&library);
    let (s, v) = app
        .post(
            &format!("/api/materials/{id}/annotations"),
            Some(&t),
            json!({ "paragraph_id": library["paragraphs"][0]["id"], "start": 0, "end": 8,
                    "note": "先問學生" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let again = upload_draft(&app, &t, "story.pdf", &story).await;
    assert_eq!(
        (again["id"].as_i64(), again["reused"].as_bool()),
        (Some(id), Some(true))
    );
    assert_eq!(again["ocr"]["status"], "none", "{again}");
    assert_eq!(again["draft_note"]["reason"], "in_use");
    let (_, logged) = review(&app, &t, id).await;
    assert_eq!(logged["read_by"], "text");
    let now = material(&app, &t, id).await;
    assert_eq!(now["paragraphs"], library["paragraphs"]);
    assert_eq!(now["revision"], library["revision"]);

    // Nothing on it: read as any draft PDF.
    let free = pdf(&[LINES[..3].to_vec()]);
    let library = upload(&app, &t, "free.pdf", &free).await;
    let again = upload_draft(&app, &t, "free.pdf", &free).await;
    assert_eq!(again["id"], library["id"]);
    assert_eq!(again["ocr"]["status"], "queued", "{again}");
    assert!(again.get("draft_note").is_none(), "{again}");
    if poppler() {
        finished_ocr(&app, &t, id_of(&again)).await;
    }
}

#[tokio::test]
async fn a_library_pdf_without_lines_is_read_by_ocr_only_when_ocr_reads_all_its_pages() {
    let dir = TempDir::new();
    let app = test_app!(|c: &mut Config| {
        dir.configure(None, Some(OcrConfig::fake()))(c);
        c.ocr.max_pages = 2;
    });
    let t = app.teacher("T-OCR-UNBROKEN", "general").await;
    let page = format!("{DRAFT_LAYER}{UNREAD}");
    let one = upload(&app, &t, "glued.pdf", &pdf(&[vec![page.as_str()]])).await;
    assert_eq!(one["ocr"]["status"], "queued", "{one}");
    // Three such pages: OCR would keep two of them, the text layer has all three.
    let three = upload(
        &app,
        &t,
        "glued book.pdf",
        &pdf(&vec![vec![page.as_str()]; 3]),
    )
    .await;
    assert_eq!(three["ocr"]["status"], "none", "{three}");
    assert_eq!(three["text_status"], "ready");
    assert_eq!(three["page_count"], 3);
    if poppler() {
        finished_ocr(&app, &t, id_of(&one)).await;
    }
}

/// docs/SEARCH.md「圖片內容」: what the pictures of a PDF show is a passage of the index.
#[tokio::test]
async fn a_pdf_is_found_by_what_its_pictures_show() {
    if !poppler() {
        return;
    }
    let dir = TempDir::new();
    let Some(app) = picture_app(&dir).await else {
        return;
    };
    let (t, teacher_id) = app.teacher_with_id("T-OCR-1", "general").await;
    let two_pages = pdf(&[LINES.to_vec(), LINES.to_vec()]);
    let one_page = pdf(&[LINES.to_vec()]);
    let turtle = id_of(&upload(&app, &t, "FAKE_PICTURE.pdf", &two_pages).await);
    let down = id_of(&upload(&app, &t, "FAKE_OCR_DOWN.pdf", &one_page).await);
    // The second run changes nothing: a page is asked about once.
    for tries in 1..=2 {
        pictures::describe_new(&app.state).await.unwrap();
        for (id, expected) in [
            (
                turtle,
                json!([{ "page": 1, "text": "照片：一隻海龜。\nPhoto: a turtle." }]),
            ),
            // The provider was down: left for the next run.
            (down, Value::Null),
        ] {
            assert_eq!(stored_pictures(&app, id).await, expected);
        }
        let down_tries: i32 =
            sqlx::query_scalar("SELECT pictures_tries FROM materials WHERE id = $1")
                .bind(down)
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(down_tries, tries);
    }
    assert_eq!(pictures_asked(&app, turtle).await, [1, 2]);

    let picture = "第 1 頁的圖：照片：一隻海龜。\nPhoto: a turtle.";
    let query = embed_text("FAKE_PICTURE", "其他", picture);
    let hits = indexed_hits(&app, &query, teacher_id, 2).await;
    assert_eq!((hits[0].id, hits[0].passage.as_str()), (turtle, picture));
}

/// The app with OCR, embeddings and the file storage in `dir`, all fake.
async fn picture_app(dir: &TempDir) -> Option<common::TestApp> {
    common::TestApp::new(|c: &mut Config| {
        dir.configure(None, Some(OcrConfig::fake()))(c);
        c.embedding = EmbeddingConfig::fake();
    })
    .await
}

async fn stored_pictures(app: &common::TestApp, id: i64) -> Value {
    sqlx::query_scalar::<_, Option<Value>>("SELECT pictures FROM materials WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap()
        .unwrap_or_default()
}

/// The numbers of the pages or pictures the picture model was asked about.
async fn pictures_asked(app: &common::TestApp, id: i64) -> Vec<i32> {
    sqlx::query_scalar(
        "SELECT (input_snapshot->>'page')::int FROM ai_interactions
          WHERE module = 'material_pictures' AND input_snapshot->>'material_id' = $1
          ORDER BY id",
    )
    .bind(id.to_string())
    .fetch_all(&app.db)
    .await
    .unwrap()
}

/// Runs the index and waits until `count` of the teacher's materials are near `query`.
async fn indexed_hits(
    app: &common::TestApp,
    query: &str,
    teacher_id: i64,
    count: usize,
) -> Vec<Similar> {
    manna_api::kb_embeddings::spawn_sync(&app.state, "manual", None, false);
    let mut hits = Vec::new();
    for _ in 0..100 {
        hits = similar(&app.db, &app.state.embedder, query, Some(teacher_id))
            .await
            .unwrap_or_default();
        if hits.len() == count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    hits
}

/// The teacher's material is found by `passage`, in the index and in the list; another teacher
/// finds nothing with it.
async fn found_only_by_its_owner(
    app: &common::TestApp,
    (t, teacher_id): (&str, i64),
    id: i64,
    passage: &str,
    title: &str,
) {
    let (other, other_id) = app.teacher_with_id("T-OCR-2", "general").await;
    let query = embed_text(title, "其他", passage);
    let hits = indexed_hits(app, &query, teacher_id, 1).await;
    assert_eq!((hits[0].id, hits[0].passage.as_str()), (id, passage));
    assert!(
        similar(&app.db, &app.state.embedder, &query, Some(other_id))
            .await
            .is_none()
    );

    // No word of this is in the file: it is in the list by its picture alone.
    let encoded: String = passage.bytes().map(|b| format!("%{b:02X}")).collect();
    let path = format!("/api/browse/materials?area=mine&q={encoded}");
    let (s, v) = app.get(&path, Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], 1, "{v}");
    let card = &v["items"][0];
    assert_eq!(card["id"], id);
    let snippet = passage.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(
        card["match"],
        json!({ "fields": ["similar"], "snippet": snippet })
    );
    assert_eq!(
        (&card["excerpt"], &card["word_count"]),
        (&json!(""), &json!(0))
    );
    let (s, v) = app.get(&path, Some(&other)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["total"], 0, "{v}");
}

/// A DOCX without text whose body shows `shown` (indexes into `media`), in that order.
fn docx_of_pictures(media: &[Vec<u8>], shown: &[usize]) -> Vec<u8> {
    let body: String = shown
        .iter()
        .map(|i| format!("<w:p><w:r><w:drawing><a:blip r:embed=\"r{i}\"/></w:drawing></w:r></w:p>"))
        .collect();
    let rels: String = (0..media.len())
        .map(|i| format!("<Relationship Id=\"r{i}\" Target=\"media/image{i}.png\"/>"))
        .collect();
    let document = format!(
        "<w:document xmlns:w=\"w\" xmlns:a=\"a\" xmlns:r=\"r\"><w:body>{body}</w:body></w:document>"
    );
    let mut parts = vec![
        ("[Content_Types].xml".to_string(), b"<Types/>".to_vec()),
        ("word/document.xml".to_string(), document.into_bytes()),
        (
            "word/_rels/document.xml.rels".to_string(),
            format!("<Relationships>{rels}</Relationships>").into_bytes(),
        ),
    ];
    for (i, bytes) in media.iter().enumerate() {
        parts.push((format!("word/media/image{i}.png"), bytes.clone()));
    }
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, &bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[tokio::test]
async fn a_word_file_is_found_by_what_its_pictures_show() {
    let dir = TempDir::new();
    let Some(app) = picture_app(&dir).await else {
        return;
    };
    let (t, teacher_id) = app.teacher_with_id("T-OCR-1", "general").await;
    // A tiny icon, a picture shown twice and another picture.
    let media = [png(16, 16), png(320, 200), png(200, 150)];
    let file = docx_of_pictures(&media, &[0, 1, 1, 2]);
    let id = id_of(&upload(&app, &t, "FAKE_PICTURE.docx", &file).await);
    let plain = common::fixtures::docx(&LINES);
    let without = id_of(&upload(&app, &t, "plain.docx", &plain).await);

    for _ in 0..2 {
        pictures::describe_new(&app.state).await.unwrap();
    }
    assert_eq!(
        stored_pictures(&app, id).await,
        json!([{ "page": 1, "text": "照片：一隻海龜。\nPhoto: a turtle." }])
    );
    assert_eq!(pictures_asked(&app, id).await, [1, 2]);
    assert_eq!(stored_pictures(&app, without).await, json!([]));
    assert!(pictures_asked(&app, without).await.is_empty());

    // Away again, so that the list below has one material to find.
    let (s, v) = app
        .delete(&format!("/api/materials/{without}"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let passage = "第 1 張圖：照片：一隻海龜。\nPhoto: a turtle.";
    found_only_by_its_owner(&app, (&t, teacher_id), id, passage, "FAKE_PICTURE").await;
}

#[tokio::test]
async fn an_image_without_text_is_found_by_what_it_shows() {
    let dir = TempDir::new();
    let Some(app) = picture_app(&dir).await else {
        return;
    };
    let (t, teacher_id) = app.teacher_with_id("T-OCR-1", "general").await;
    let name = "FAKE_PICTURE FAKE_OCR_BLANK.png";
    let id = id_of(&upload(&app, &t, name, &png(320, 200)).await);
    let read = finished_ocr(&app, &t, id).await;
    assert_eq!(
        (&read["ocr"]["status"], &read["text"]),
        (&json!("done"), &json!(""))
    );

    pictures::describe_new(&app.state).await.unwrap();
    assert_eq!(pictures_asked(&app, id).await, [1]);
    let passage = "圖片內容：照片：一隻海龜。\nPhoto: a turtle.";
    let title = "FAKE_PICTURE FAKE_OCR_BLANK";
    found_only_by_its_owner(&app, (&t, teacher_id), id, passage, title).await;
}
