//! Exam papers among the platform materials (#676): the 平台教材 area that lists papers only,
//! the 大題 of a paper and the files about its exam, and the design screens made from one.
//!
//! Every text is invented.

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::lesson;
use common::Part;

/// A small paper, one paragraph per line, as most stored papers are.
const PAPER: [&str; 14] = [
    "第壹部分、選擇題（占62分）",
    "一、詞彙題（占2分）",
    "說明：第1題至第2題，每題選出一個最適當的選項。",
    "1. The lighthouse keeper ______ the lamp every evening. (A) lit (B) lay (C) led (D) let",
    "2. Fresh bread gives the street a warm ______. (A) smell (B) spell (C) shell (D) smile",
    "二、閱讀測驗（占4分）",
    "第3至4題為題組",
    "A village on the coast grows tomatoes in old boats. Visitors come every June to see them.",
    "3. Where do the tomatoes grow? (A) In boats (B) In pots (C) On roofs (D) In caves",
    "4. When do visitors come? (A) May (B) June (C) July (D) August",
    "第貳部分、非選擇題（占38分）",
    "一、中譯英（占8分）",
    "說明：請譯成英文。",
    "1. 我的祖父每天早上替花澆水。",
];
const VOCABULARY: &str = "詞彙題（第 1–2 題）";
const READING: &str = "閱讀測驗（第 3–4 題）";

async fn admin_upload(app: &common::TestApp, kb: &str, title: &str, category: &str) -> i64 {
    let text = if title.ends_with("試題") {
        PAPER.join("\n\n")
    } else if category == "課綱" {
        // It shows what questions may look like, and is no paper for that.
        "第1至2題為題組\n\n1. Who sells the kites?\n\n2. When is the fair?".to_string()
    } else {
        format!("This invented file stands for {title}.")
    };
    let (s, v) = app
        .post_multipart(
            "/api/admin/library",
            Some(kb),
            &[
                Part::Text("title", title),
                Part::Text("category", category),
                Part::Text("tags", ""),
                Part::Text("source_note", "測試用"),
                Part::Text("text", &text),
            ],
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["id"].as_i64().unwrap()
}

/// The platform library: a 學測 paper with its files, and a 統測 one.
struct Shelf {
    paper: i64,
    answers: i64,
    scoring: i64,
    guide: i64,
    tvet: i64,
    syllabus: i64,
}

async fn shelf(app: &common::TestApp) -> (String, Shelf) {
    let (kb, _) = app.account("KB-EXAM", "general", "kb_manager").await;
    let shelf = Shelf {
        paper: admin_upload(app, &kb, "115學測英文_試題", "學測英文").await,
        answers: admin_upload(app, &kb, "115學測英文_答案", "學測英文").await,
        scoring: admin_upload(app, &kb, "115學測英文_非選評分原則", "學測英文").await,
        guide: admin_upload(app, &kb, "115學年度起適用_學測英文考科考試說明", "考試說明").await,
        tvet: admin_upload(app, &kb, "115統測_英文_試題", "統測英文").await,
        syllabus: admin_upload(app, &kb, "外語群課程綱要_110年8月版", "課綱").await,
    };
    (kb, shelf)
}

async fn get(app: &common::TestApp, t: &str, path: &str) -> Value {
    let (s, v) = app.get(path, Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{path}: {v}");
    v
}

fn item_ids(page: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    ids.sort_unstable();
    ids
}

/// The paragraph ids of the 大題 titled `title`.
fn section_ids(exam: &Value, title: &str) -> Value {
    exam["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == title)
        .unwrap_or_else(|| panic!("no {title} in {exam}"))["paragraph_ids"]
        .clone()
}

fn reference_ids(exam: &Value) -> Vec<i64> {
    exam["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect()
}

/// 「115 學測英文」, percent-encoded.
const QUERY: &str = "q=115%20%E5%AD%B8%E6%B8%AC%E8%8B%B1%E6%96%87";

#[tokio::test]
async fn teachers_browse_papers_only_and_open_one_with_its_files() {
    let app = test_app!();
    let (kb, shelf) = shelf(&app).await;
    let t = app.teacher("T-EXAM-1", "general").await;

    let papers = get(
        &app,
        &t,
        &format!("/api/browse/materials?area=papers&{QUERY}"),
    )
    .await;
    assert_eq!(item_ids(&papers), [shelf.paper], "{papers}");
    assert_eq!(papers["items"][0]["exam_paper"], true);
    assert_eq!(
        (papers["total"].as_i64(), papers["facets"]["all"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(
        papers["facets"]["categories"],
        json!([{ "key": "學測英文", "count": 1 }])
    );
    let all = get(&app, &t, "/api/browse/materials?area=papers").await;
    assert_eq!(item_ids(&all), [shelf.paper, shelf.tvet], "{all}");

    // 知識庫 still lists everything, and says which are papers.
    let reference = get(&app, &t, "/api/browse/materials?area=reference").await;
    assert_eq!(reference["total"], 6, "{reference}");
    for card in reference["items"].as_array().unwrap() {
        let id = card["id"].as_i64().unwrap();
        assert_eq!(
            card["exam_paper"],
            id == shelf.paper || id == shelf.tvet,
            "{card}"
        );
    }
    let mine = get(&app, &t, "/api/browse/materials?area=mine").await;
    assert_eq!(mine["total"], 0);

    let path = format!("/api/materials/{}/exam", shelf.paper);
    let exam = get(&app, &t, &path).await;
    let labels: Vec<&str> = exam["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, [VOCABULARY, READING, "中譯英（第 1 題）"], "{exam}");
    assert_eq!(exam["sections"][1]["first"], 3);
    assert!(exam["sections"][1]["preview"]
        .as_str()
        .unwrap()
        .starts_with("第3至4題為題組"));
    assert_eq!(
        reference_ids(&exam),
        [shelf.scoring, shelf.guide, shelf.answers],
        "{exam}"
    );
    assert_eq!(
        exam["references"][1],
        json!({ "kind": "guide", "label": "考試說明", "id": shelf.guide,
                "title": "115學年度起適用_學測英文考科考試說明" })
    );
    // A file that is no paper has no files of its own.
    let other = get(&app, &t, &format!("/api/materials/{}/exam", shelf.syllabus)).await;
    assert_eq!(other, json!({ "sections": [], "references": [] }));

    // Renamed to another year, the answers leave this paper.
    let (s, v) = app
        .patch(
            &format!("/api/admin/library/{}", shelf.answers),
            Some(&kb),
            json!({ "title": "114學測英文_答案" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        reference_ids(&get(&app, &t, &path).await),
        [shelf.scoring, shelf.guide]
    );
    // So does one that is deleted.
    let (s, v) = app
        .delete(&format!("/api/admin/library/{}", shelf.scoring), Some(&kb))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(reference_ids(&get(&app, &t, &path).await), [shelf.guide]);

    // Another teacher's own material is not there.
    let own = app.paste_id(&t, "Notes", "A short note.").await;
    let stranger = app.teacher("T-EXAM-2", "general").await;
    let (s, _) = app
        .get(&format!("/api/materials/{own}/exam"), Some(&stranger))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn what_is_made_from_a_section_says_which_and_offers_the_files() {
    let app = test_app!();
    let (_, shelf) = shelf(&app).await;
    let t = app.teacher("T-EXAM-3", "general").await;
    let exam = get(&app, &t, &format!("/api/materials/{}/exam", shelf.paper)).await;
    let reading = section_ids(&exam, "閱讀測驗");
    let files = [shelf.scoring, shelf.guide, shelf.answers];
    let check = |v: &Value| {
        assert_eq!(v["material_exam"]["section"], READING, "{v}");
        assert_eq!(reference_ids(&v["material_exam"]), files, "{v}");
    };

    let session = app
        .create_prep_session(
            &t,
            json!({ "kind": "worksheet", "material_id": shelf.paper,
                    "options": { "paragraph_ids": reading } }),
        )
        .await;
    let id = session["id"].as_i64().unwrap();
    let session = app.wait_session(&t, id).await;
    check(&session);
    assert_eq!(session["title"], "115學測英文_試題 閱讀測驗");
    // Another 大題 renames it, until the teacher has named it.
    let choose = |title: &str| json!({ "paragraph_ids": section_ids(&exam, title) });
    let path = format!("/api/prep-sessions/{id}/material-selection");
    let (s, v) = app.put(&path, Some(&t), choose("詞彙題")).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["title"], "115學測英文_試題 詞彙題");
    assert_eq!(v["material_exam"]["section"], VOCABULARY);
    let (s, v) = app
        .patch(
            &format!("/api/prep-sessions/{id}"),
            Some(&t),
            json!({ "title": "週三第二節" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app.put(&path, Some(&t), choose("閱讀測驗")).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["title"], "週三第二節");

    let (s, ws) = app
        .post(
            "/api/worksheets",
            Some(&t),
            json!({ "material_id": shelf.paper, "paragraph_ids": reading }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ws}");
    check(&ws);
    assert_eq!(ws["material"]["source"]["section"], READING);
    assert_eq!(ws["title"], "115學測英文_試題 閱讀測驗: Worksheet");
    assert_eq!(ws["filename"], "115學測英文_試題 閱讀測驗 學習單");

    let (s, review) = app
        .post(
            "/api/draft-reviews",
            Some(&t),
            json!({ "material_id": shelf.paper, "paragraph_ids": reading,
                    "draft": { "title": "Boats", "text": "Students read about the boats." } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{review}");
    check(&get(&app, &t, &format!("/api/draft-reviews/{}", review["id"])).await);

    // ---- a step-by-step lesson
    let lesson = lesson(&app, &t).await;
    let path = format!("/api/lessons/{lesson}/sop/material");
    let (s, v) = app
        .put(
            &path,
            Some(&t),
            json!({ "material_id": shelf.paper, "paragraph_ids": ["p999"] }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, state) = app
        .put(
            &path,
            Some(&t),
            json!({ "material_id": shelf.paper, "paragraph_ids": reading }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{state}");
    check(&state);
    let material = &state["material"];
    assert_eq!(
        (
            material["selected"].as_i64(),
            material["total_paragraphs"].as_i64()
        ),
        (Some(4), Some(14))
    );
    assert_eq!(material["paragraphs"].as_array().unwrap().len(), 4);
    assert!(!material["text"].as_str().unwrap().contains("lighthouse"));

    // Saving the content, or what the page shows of the text, keeps the choice.
    let (s, v) = app
        .put(
            &format!("/api/lessons/{lesson}/sop"),
            Some(&t),
            json!({ "content": { "text_genre": "說明文" } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, same) = app
        .put(
            &path,
            Some(&t),
            json!({ "title": material["title"], "source_note": material["source_note"],
                    "text": material["text"] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{same}");
    assert_eq!(same["version_no"], v["version_no"]);
    check(&same);

    let (s, made) = app
        .post("/api/worksheets", Some(&t), json!({ "lesson_id": lesson }))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{made}");
    check(&made);
    assert_eq!(made["material"]["source"]["kind"], "lesson_sop");
    assert_eq!(made["material"]["paragraphs"].as_array().unwrap().len(), 4);

    // Another choice of the same paper is a new version; no choice is the whole of it.
    let (s, whole) = app
        .put(&path, Some(&t), json!({ "material_id": shelf.paper }))
        .await;
    assert_eq!(s, StatusCode::OK, "{whole}");
    assert_ne!(whole["version_no"], same["version_no"]);
    assert_eq!(whole["material"]["selected"], Value::Null);
    assert_eq!(whole["material_exam"]["section"], Value::Null);
    assert_eq!(
        whole["material"]["paragraphs"].as_array().unwrap().len(),
        14
    );

    // Pasting over it makes the teacher's own text; the paper stays as it was.
    let (s, own) = app
        .put(
            &path,
            Some(&t),
            json!({ "title": "Mine", "text": "My own words." }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{own}");
    assert_ne!(own["material"]["id"], shelf.paper);
    assert_eq!(own["material_exam"], Value::Null);
    let (s, v) = app
        .put(
            &path,
            Some(&t),
            json!({ "material_id": shelf.paper, "paragraph_ids": reading }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // The lesson is the teacher's: nobody else sees it on the paper.
    let paper = format!("/api/materials/{}", shelf.paper);
    assert_eq!(
        get(&app, &t, &paper).await["lessons"][0]["lesson_id"],
        lesson
    );
    let stranger = app.teacher("T-EXAM-4", "general").await;
    assert_eq!(get(&app, &stranger, &paper).await["lessons"], json!([]));
}
