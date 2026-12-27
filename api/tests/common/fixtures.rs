use std::io::{Cursor, Write};

use axum::http::StatusCode;
use manna_api::AppState;
use serde_json::{json, Value};

use super::{Part, TestApp};

pub const UMBRELLA_1: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday. A sign said, “Take one if you need it.”";
pub const UMBRELLA_2: &str = "Her neighbors laughed at the idea. They were sure that every umbrella would be gone within a week.";
pub const UMBRELLA_3: &str = "In the first month, twelve of the thirty umbrellas did disappear. However, something unexpected followed.";
pub const UMBRELLA_4: &str = "Today the stand holds more umbrellas than it did at the start. Mrs. Lin says trust is like an umbrella.";

pub const UMBRELLA: [&str; 4] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_3, UMBRELLA_4];

pub fn passage(marker: &str) -> String {
    let mut text = UMBRELLA.join("\n\n");
    if !marker.is_empty() {
        text.push(' ');
        text.push_str(marker);
    }
    text
}

pub fn short_passage() -> String {
    UMBRELLA[..3].join("\n\n")
}

pub fn png_signature(extra: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(bytes.len() + extra, 0);
    bytes
}

/// A real PNG of the given size (a gradient: nothing to read, the fake does not look).
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8])
    });
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// A minimal DOCX: a zip with `word/document.xml` holding the given paragraphs.
pub fn docx(paragraphs: &[&str]) -> Vec<u8> {
    let body: String = paragraphs
        .iter()
        .map(|p| {
            let escaped = p.replace('&', "&amp;").replace('<', "&lt;");
            format!("<w:p><w:r><w:t xml:space=\"preserve\">{escaped}</w:t></w:r></w:p>")
        })
        .collect();
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:body>{body}</w:body></w:document>"
    );
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("[Content_Types].xml", options).unwrap();
    zip.write_all(b"<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>")
        .unwrap();
    zip.start_file("word/document.xml", options).unwrap();
    zip.write_all(document.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

/// The text of `word/document.xml` in a DOCX.
pub fn docx_xml(bytes: Vec<u8>) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip");
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    xml
}

/// A minimal text PDF: one page per entry, each a list of paragraphs, each a list of lines
/// (Helvetica 12pt; a blank line's worth of space between paragraphs). An empty page has no
/// text operators at all, like a scanned page.
pub fn pdf(pages: &[Vec<Vec<&str>>]) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    let page_count = pages.len();
    // 1: catalog, 2: pages, 3: font, then (page, content) pairs.
    let kids: Vec<String> = (0..page_count)
        .map(|i| format!("{} 0 R", 4 + i * 2))
        .collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
        kids.join(" ")
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    for (i, page) in pages.iter().enumerate() {
        let mut stream = String::new();
        if !page.is_empty() {
            stream.push_str("BT\n/F1 12 Tf\n14 TL\n72 720 Td\n");
            for (n, paragraph) in page.iter().enumerate() {
                if n > 0 {
                    stream.push_str("0 -28 Td\n");
                }
                for (k, line) in paragraph.iter().enumerate() {
                    let escaped = line
                        .replace('\\', "\\\\")
                        .replace('(', "\\(")
                        .replace(')', "\\)");
                    if k > 0 {
                        stream.push_str("T*\n");
                    }
                    stream.push_str(&format!("({escaped}) Tj\n"));
                }
            }
            stream.push_str("ET\n");
        }
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + i * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    pdf_file(&objects)
}

/// The PDF file of these objects, numbered from 1 (the first is the catalog), with its
/// cross-reference table.
pub fn pdf_file(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// `POST /api/materials/upload` of one file (200): the teacher's new material.
pub async fn upload(app: &TestApp, t: &str, filename: &str, data: &[u8]) -> Value {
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

/// A page with a single paragraph of lines, or with no text at all.
pub fn pdf_lines(pages: &[Vec<&str>]) -> Vec<u8> {
    let paragraphs: Vec<_> = pages
        .iter()
        .map(|lines| {
            if lines.is_empty() {
                vec![]
            } else {
                vec![lines.clone()]
            }
        })
        .collect();
    pdf(&paragraphs)
}

/// Once no picture job of `state` holds a row any more. A job writes its row's final status and
/// lets go of the row only after logging it, so a row [`TestApp::wait_images`] already saw closed
/// can still count as held for a moment, and `images::expire_stale` leaves a held row open.
pub async fn wait_images_released(state: &AppState) {
    for _ in 0..800 {
        if state.images.live.ids().is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("picture jobs still hold rows {:?}", state.images.live.ids());
}

/// One slot of a `WorksheetImages`: either `GET /api/worksheets/:id/images` itself, or the
/// `images` of a `WorksheetState` (`state["images"]`).
pub fn slot<'a>(images: &'a Value, slot_id: &str) -> &'a Value {
    images["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["slot_id"] == slot_id)
        .unwrap_or_else(|| panic!("no slot {slot_id} in {images}"))
}

/// The block `id` of a `WorksheetState`.
pub fn block<'a>(state: &'a Value, id: &str) -> &'a Value {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == id)
        .unwrap_or_else(|| panic!("no block {id} in {state}"))
}

/// Every slot of the content, in order: (block id, slot).
pub fn slots_of(state: &Value) -> Vec<(String, Value)> {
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

/// A new unit with one lesson; returns the lesson id.
pub async fn lesson(app: &TestApp, t: &str) -> i64 {
    let unit = app.create_unit(t, "L3 The Umbrella Stand").await;
    app.create_lesson(t, unit, "第 2 節 精讀與提問").await
}

pub fn last_turn(session: &Value) -> Value {
    session["turns"].as_array().unwrap().last().unwrap().clone()
}

pub fn session_id(session: &Value) -> i64 {
    session["id"].as_i64().unwrap()
}

impl TestApp {
    /// The PI publishes a 研究說明; its version number.
    pub async fn publish_statement(&self, pi: &str, body: &str) -> i64 {
        let (s, v) = self
            .post(
                "/api/admin/research-statements",
                Some(pi),
                json!({ "body": body }),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        v["version_no"].as_i64().unwrap()
    }

    /// Answers the 研究同意 question in 個人設定; her state after it.
    pub async fn research_consent(&self, token: &str, version_no: i64, agreed: bool) -> Value {
        let (s, v) = self
            .put(
                "/api/me/research-consent",
                Some(token),
                json!({ "agreed": agreed, "version_no": version_no, "source": "settings" }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// A session from pasted material, first turn `kind`.
    pub async fn pasted_session(&self, token: &str, kind: &str, marker: &str) -> Value {
        self.create_prep_session(
            token,
            json!({ "kind": kind, "material": { "title": "The Umbrella Stand", "text": passage(marker) } }),
        )
        .await
    }

    pub async fn paste(&self, token: &str, title: &str, text: &str) -> Value {
        self.paste_with_note(token, title, text, "").await
    }

    pub async fn paste_with_note(&self, token: &str, title: &str, text: &str, note: &str) -> Value {
        let (status, body) = self
            .post(
                "/api/materials",
                Some(token),
                json!({"kind": "text", "title": title, "text": text, "source_note": note}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    pub async fn paste_id(&self, token: &str, title: &str, text: &str) -> i64 {
        self.paste(token, title, text).await["id"]
            .as_i64()
            .expect("pasted material id")
    }

    /// A ready template extracted from a pasted two-section worksheet.
    pub async fn ready_template(&self, t: &str) -> i64 {
        let m = self
            .paste_id(
                t,
                "L2 Reading Worksheet",
                "Name: ____\n\n## Warm-up: [主題]\nWhat do you know?\n\n## Reading: [主題]\n1. Why?",
            )
            .await;
        let (s, v) = self
            .post(
                "/api/worksheet-templates",
                Some(t),
                json!({ "material_id": m }),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        let id = v["id"].as_i64().unwrap();
        let template = self.wait_template(t, id).await;
        assert_eq!(template["status"], "ready", "{template}");
        id
    }

    pub async fn session_with_worksheet(&self, token: &str) -> i64 {
        let body = self
            .create_prep_session(
                token,
                json!({"kind": "worksheet", "material": {"title": "The Umbrella Stand", "text": passage("")}}),
            )
            .await;
        let id = body["id"].as_i64().expect("prep session id");
        let session = self.wait_session(token, id).await;
        let worksheet = session["turns"][0]["worksheet"]["id"]
            .as_i64()
            .expect("the worksheet was made");
        self.wait_images(token, worksheet).await;
        worksheet
    }
}
