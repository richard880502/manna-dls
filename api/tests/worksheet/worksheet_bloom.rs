//! Phase 2.7 (docs/API.md「Bloom 認知層次與閱讀理解題／分層練習」) and 差異化學習單, with the fake
//! provider: reading-comprehension questions and 差異化學習單 end to end (one call per Bloom
//! level, the judge, assembly, sheet and export; the three versions, the neutral codes, a
//! worksheet stored before the redesign), the judge's relabel notice, the evidence repair,
//! validation, regenerate / undo of one level's block, the teacher's request and objective in
//! the prompts, explicit per-level counts, the teacher's answer formats, and the full worksheet
//! (which now labels its items with a Bloom level).

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use common::fixtures::{passage, UMBRELLA_1 as P1, UMBRELLA_2 as P2, UMBRELLA_3 as P3};

const TITLES: [&str; 6] = [
    "Find the Facts",
    "Understand the Text",
    "Use It",
    "Look Closer",
    "What Do You Think?",
    "Make Something New",
];
const LEVELS: [&str; 6] = [
    "remember",
    "understand",
    "apply",
    "analyze",
    "evaluate",
    "create",
];

async fn create(app: &common::TestApp, t: &str, body: Value) -> (StatusCode, Value) {
    app.post("/api/worksheets", Some(t), body).await
}

/// A worksheet made directly from the passage, with the given partial settings and request.
async fn made(app: &common::TestApp, t: &str, marker: &str, settings: Value, request: &str) -> i64 {
    let (s, v) = create(
        app,
        t,
        json!({
            "material": { "title": "The Umbrella Stand", "text": passage(marker) },
            "settings": settings,
            "request": request,
        }),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

async fn sheet(app: &common::TestApp, t: &str, id: i64, level: &str, audience: &str) -> Value {
    let (s, v) = app
        .get(
            &format!("/api/worksheets/{id}/sheet?level={level}&audience={audience}"),
            Some(t),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// The document text of a DOCX export.
async fn docx(app: &common::TestApp, t: &str, id: i64, level: &str, audience: &str) -> String {
    let auth = format!("Bearer {t}");
    let r = app
        .send_raw(
            Method::GET,
            &format!("/api/worksheets/{id}/export?format=docx&level={level}&audience={audience}"),
            &[("authorization", auth.as_str())],
            Vec::new(),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(r.body)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml)
        .unwrap();
    xml
}

fn blocks(state: &Value) -> Vec<Value> {
    state["content"]["blocks"].as_array().cloned().unwrap()
}

fn items(block: &Value) -> Vec<Value> {
    block["items"].as_array().cloned().unwrap()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|x| x.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// (attempt, status, input_snapshot) of every call of a module, in order.
/// The instruction a level's block gets when the model wrote none (`Bloom::intro`, #533).
fn intro(level: &str) -> &'static str {
    match level {
        "remember" => "In this part, you will find facts that the text gives.",
        "understand" => "In this part, you will think about what the text means.",
        "apply" => "In this part, you will use ideas from the text in a new situation.",
        "analyze" => "In this part, you will look at how the ideas in the text connect.",
        "evaluate" => {
            "In this part, you will decide what you think about the text and give reasons."
        }
        "create" => "In this part, you will use ideas from the text to make something new.",
        other => panic!("unknown level {other}"),
    }
}

async fn calls(app: &common::TestApp, module: &str) -> Vec<(i32, String, Value)> {
    sqlx::query_as(
        "SELECT attempt, status, input_snapshot FROM ai_interactions WHERE module = $1 ORDER BY id",
    )
    .bind(module)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

fn error_message(v: &Value) -> String {
    v["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn comprehension_end_to_end() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-1", "general").await;
    let request = "題目多一點關於鄰居想法的改變";
    let (s, v) = create(
        &app,
        &t,
        json!({
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "settings": { "output": "comprehension" },
            "request": request,
        }),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["settings"]["output"], "comprehension");
    assert_eq!(v["settings"]["bloom"], json!([]));
    assert_eq!(v["settings"]["question_count"], Value::Null);
    assert_eq!(v["settings"]["bloom_counts"], Value::Null);
    assert_eq!(v["settings"]["objective"], Value::Null);
    assert_eq!(v["request"], request);
    // Today's suggestions are kept under the partial settings.
    assert_eq!(v["settings"]["material_types"], json!(["閱讀文本"]));
    let id = v["id"].as_i64().unwrap();

    let state = app.generate_and_wait(&t, id).await;
    let jobs = state["jobs"].as_array().unwrap();
    let steps: Vec<&str> = jobs.iter().map(|j| j["step"].as_str().unwrap()).collect();
    assert_eq!(steps, ["bloom", "bloom_check"]);
    for j in jobs {
        assert_eq!(j["status"], "done");
        assert_eq!(j["outcome"], "shown", "{j}");
    }
    assert!(jobs[1]["interaction_id"].is_i64());

    // One block per level, in Bloom order, 8 questions as 2, 2, 1, 1, 1, 1.
    let bs = blocks(&state);
    assert_eq!(bs.len(), 6);
    let titles: Vec<&str> = bs.iter().map(|b| b["title"].as_str().unwrap()).collect();
    assert_eq!(titles, TITLES);
    let counts: Vec<usize> = bs.iter().map(|b| items(b).len()).collect();
    assert_eq!(counts, [2, 2, 1, 1, 1, 1]);
    let tasks: Vec<Vec<String>> = bs.iter().map(|b| strs(&b["student_tasks"])).collect();
    assert_eq!(
        tasks,
        [
            vec!["理解內容"],
            vec!["理解內容"],
            vec!["字彙練習"],
            vec!["比較／分類", "推論／預測"],
            vec!["評估／提出理由"],
            vec!["寫作"],
        ]
    );
    let text = passage("");
    for (b, level) in bs.iter().zip(LEVELS) {
        assert_eq!(b["kind"], "activity");
        assert_eq!(b["bloom"], level);
        assert_eq!(b["origin"], "ai");
        // R5: the model's written steps (a procedural scaffold) and its worked example; the
        // instruction is the level's fixed introduction (#533: it was empty).
        let scaffolds = b["scaffolds"].as_array().unwrap();
        assert_eq!(scaffolds[0]["type"], "procedural");
        assert_eq!(scaffolds[0]["auto"], false);
        assert_eq!(scaffolds[0]["steps"][0], "Read the questions first.");
        assert_eq!(scaffolds[0]["levels"], json!(["standard"]));
        assert_eq!(scaffolds[1]["kind"], "作答示例");
        assert_eq!(b["message"], Value::Null);
        assert_eq!(b["instructions"], intro(level));
        assert!(!b["paragraph_ids"].as_array().unwrap().is_empty());
        for it in items(b) {
            assert_eq!(it["bloom"], level);
            assert_eq!(it["levels"], json!(["standard"]));
            assert_eq!(it["origin"], "ai");
            assert!(!it["hint"].as_str().unwrap().is_empty());
            let evidence = it["evidence"].as_str().unwrap();
            if level == "remember" || level == "understand" {
                assert!(text.contains(evidence) && !evidence.is_empty(), "{it}");
            } else {
                assert_eq!(evidence, "");
            }
        }
    }
    let chosen = &state["content"]["chosen"];
    assert_eq!(
        chosen["reasons"][0],
        "Bloom：記憶 2、理解 2、應用 1、分析 1、評鑑 1、創造 1"
    );
    assert_eq!(chosen["item_budget"], 8);
    assert_eq!(chosen["settings"]["output"], "comprehension");
    assert_eq!(chosen["settings"]["question_count"], 8);
    assert_eq!(chosen["settings"]["bloom"], json!(LEVELS));
    assert_eq!(state["content"]["levels"], json!(["standard"]));
    assert_eq!(state["content"]["notices"], json!([]));
    let (_, versions) = app
        .get(&format!("/api/worksheets/{id}/versions"), Some(&t))
        .await;
    assert_eq!(versions[0]["cause"], "generate");

    // Every call is logged; the material only as length and hash; the request reaches it.
    let level_calls = calls(&app, "worksheet_bloom_level").await;
    assert_eq!(level_calls.len(), 6);
    for (attempt, status, snap) in &level_calls {
        assert_eq!((*attempt, status.as_str()), (1, "shown"));
        assert_eq!(snap["inputs"]["teacher_request"], request);
        assert!(snap["prompt"]["user"]
            .as_str()
            .unwrap()
            .contains(&format!("教師的要求：{request}")));
        assert!(snap["inputs"]["passage_numbered"]
            .as_str()
            .unwrap()
            .starts_with("［學習單教材"));
        assert!(!snap.to_string().contains("umbrella stand outside her shop"));
        assert_eq!(snap["schema"], "worksheet_bloom_level");
    }
    let judge = calls(&app, "worksheet_bloom_check").await;
    assert_eq!(judge.len(), 1);
    assert_eq!(judge[0].2["inputs"]["question_count"], "8");

    // Teacher sheet: a Bloom tag on every question and a summary per block; student: neither.
    let teacher = sheet(&app, &t, id, "standard", "teacher").await;
    let first = &teacher["blocks"][0];
    assert_eq!(first["title"], "Find the Facts");
    assert_eq!(first["bloom_summary"], "Bloom：記憶 2");
    assert_eq!(first["items"][0]["bloom"], "remember");
    assert_eq!(teacher["blocks"][4]["items"][0]["bloom"], "evaluate");
    let student = sheet(&app, &t, id, "standard", "student").await;
    let s = student.to_string();
    assert!(!s.contains("\"bloom\"") && !s.contains("bloom_summary"));
    // One version (一般版): the hints print there, the lowest version the sheet has.
    assert!(student["blocks"][0]["items"][0]["hint"]
        .as_str()
        .is_some_and(|h| !h.is_empty()));
    // The steps print in the order students work; one version: no code to tell apart.
    assert_eq!(student["blocks"][0]["steps"].as_array().unwrap().len(), 3);
    assert_eq!(student["version_code"], Value::Null);
    assert!(student["blocks"][0]["supports"][0]["content"]
        .as_str()
        .unwrap()
        .starts_with("Q: "));
    let xml = docx(&app, &t, id, "standard", "teacher").await;
    assert!(xml.contains("〔Bloom：記憶 Remember〕") && xml.contains("〔Bloom：創造 Create〕"));
    assert!(xml.contains("Bloom：理解 2"));
    let xml = docx(&app, &t, id, "standard", "student").await;
    assert!(!xml.contains("Bloom"));
}

/// The raw response of an export (for its file name).
async fn export_raw(
    app: &common::TestApp,
    t: &str,
    id: i64,
    format: &str,
    level: &str,
    audience: &str,
) -> common::RawResponse {
    let auth = format!("Bearer {t}");
    let r = app
        .send_raw(
            Method::GET,
            &format!(
                "/api/worksheets/{id}/export?format={format}&level={level}&audience={audience}"
            ),
            &[("authorization", auth.as_str())],
            Vec::new(),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    r
}

/// The UTF-8 file name of a download.
fn file_name(r: &common::RawResponse) -> String {
    let cd = r.header("content-disposition");
    let encoded = cd.split("filename*=UTF-8''").nth(1).unwrap_or_default();
    let bytes: Vec<u8> = {
        let mut out = Vec::new();
        let b = encoded.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                out.push(u8::from_str_radix(&encoded[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        out
    };
    String::from_utf8(bytes).unwrap()
}

/// Every question of a sheet: (prompt, support kind or "", answer or "", scoring or "").
fn sheet_items(s: &Value) -> Vec<(String, String, String, String)> {
    s["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap().clone())
        .map(|it| {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
            (
                text(&it["prompt"]),
                text(&it["support"]["kind"]),
                text(&it["answer"]),
                text(&it["scoring"]),
            )
        })
        .collect()
}

const LEVEL_NAMES: [&str; 9] = [
    "基礎",
    "一般版",
    "進階",
    "Basic",
    "Standard",
    "Advanced",
    "basic",
    "standard",
    "advanced",
];

#[tokio::test]
async fn differentiated_worksheet_end_to_end() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-2", "general").await;
    // Versions are always all three; only open formats are used (選擇題 is ignored); the first
    // question's 基礎版 also tries to say where the answer is (FAKE_TIER_LOCATION).
    let id = made(
        &app,
        &t,
        "FAKE_TIER_LOCATION",
        json!({ "output": "tiered", "levels": ["standard"], "answer_formats": ["選擇題", "簡答題"] }),
        "",
    )
    .await;
    // The objectives the worksheet holds print at the top of every version (T1).
    let (_, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    let mut content = state["content"].clone();
    content["objectives"] = json!([
        { "id": "o1", "type": "content", "text": "學生能說明鄰居想法的改變", "student_facing_en": "I can explain how the neighbors changed their minds.", "origin": "teacher" },
        { "id": "o2", "type": "language", "text": "學生能用 because 說明原因", "student_facing_en": "I can use because to give a reason.", "origin": "teacher" }
    ]);
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let state = app.generate_and_wait(&t, id).await;
    assert_eq!(
        state["content"]["levels"],
        json!(["basic", "standard", "advanced"])
    );
    assert_eq!(state["content"]["show_objectives"], true);
    let bs = blocks(&state);
    let counts: Vec<usize> = bs.iter().map(|b| items(b).len()).collect();
    assert_eq!(counts, [1; 6], "6 questions by default, one per level");
    for (b, level) in bs.iter().zip(LEVELS) {
        // Every version reads the level's introduction (#533).
        assert_eq!(b["instructions"], intro(level));
        // R5: the model's written steps, for every version; linking words per version (T5).
        let scaffolds = b["scaffolds"].as_array().unwrap();
        assert_eq!(scaffolds[0]["type"], "procedural");
        assert_eq!(
            scaffolds[0]["levels"],
            json!(["basic", "standard", "advanced"])
        );
        assert!(scaffolds[0]["steps"].as_array().unwrap().len() >= 2);
        let example = scaffolds.iter().find(|s| s["kind"] == "作答示例").unwrap();
        assert_eq!(example["levels"], json!(["basic", "standard"]));
        for it in items(b) {
            assert_eq!(it["levels"], json!(["basic", "standard", "advanced"]), "T2");
            assert_eq!(it["answer_format"], "簡答題");
            assert_eq!(it["hint"], "");
            let tiers = it["tiers"].as_array().unwrap();
            let levels: Vec<&str> = tiers.iter().map(|x| x["level"].as_str().unwrap()).collect();
            assert_eq!(levels, ["basic", "standard", "advanced"]);
            for x in tiers {
                assert!(!x["answer"].as_str().unwrap().is_empty());
                assert!(!x["scoring"].as_str().unwrap().is_empty());
            }
        }
    }
    let linking = |level: &str| -> usize {
        bs[3]["scaffolds"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["kind"] == "字詞表" && s["levels"] == json!([level]))
            .map(|s| s["content"].as_str().unwrap().matches(", ").count() + 1)
            .sum()
    };
    assert!(linking("basic") < linking("standard") && linking("standard") < linking("advanced"));
    let reasons = strs(&state["content"]["chosen"]["reasons"]);
    assert_eq!(
        reasons[0],
        "Bloom：記憶 1、理解 1、應用 1、分析 1、評鑑 1、創造 1"
    );
    assert!(reasons
        .iter()
        .any(|r| r.starts_with("差異化學習單：三個版本")));
    // One call per level; the answer-location line (in every call) costs each a repair call,
    // and is then taken out by the server.
    let level_calls = calls(&app, "worksheet_tiered_level").await;
    assert_eq!(level_calls.len(), 12);
    let repairs = level_calls.iter().filter(|(a, _, _)| *a == 2).count();
    assert_eq!(repairs, 6);
    assert_eq!(level_calls[0].2["schema"], "worksheet_tiered_level");
    assert!(level_calls[0].2["prompt"]["user"]
        .as_str()
        .unwrap()
        .contains("I can explain how the neighbors changed their minds."));
    assert!(calls(&app, "worksheet_bloom_level").await.is_empty());
    let judge = calls(&app, "worksheet_bloom_check").await;
    assert_eq!(judge.len(), 1);
    assert_eq!(
        judge[0].2["inputs"]["question_count"], "6",
        "each question judged once"
    );

    fix_student_order(&app, id).await;
    // The three versions: the same objectives, questions and Bloom distribution (T1, T2) …
    let student: Vec<Value> = {
        let mut v = Vec::new();
        for level in ["basic", "standard", "advanced"] {
            v.push(sheet(&app, &t, id, level, "student").await);
        }
        v
    };
    for s in &student {
        assert_eq!(s["objectives"], student[0]["objectives"]);
        assert_eq!(s["objectives"].as_array().unwrap().len(), 2);
        let prompts: Vec<String> = sheet_items(s).into_iter().map(|x| x.0).collect();
        let first: Vec<String> = sheet_items(&student[0]).into_iter().map(|x| x.0).collect();
        assert_eq!(prompts, first);
    }
    let teacher: Vec<Value> = {
        let mut v = Vec::new();
        for level in ["basic", "standard", "advanced"] {
            v.push(sheet(&app, &t, id, level, "teacher").await);
        }
        v
    };
    let summaries: Vec<Vec<Value>> = teacher
        .iter()
        .map(|s| {
            s["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["bloom_summary"].clone())
                .collect()
        })
        .collect();
    assert!(summaries.iter().all(|x| *x == summaries[0]));
    // … differing only in support (T3): less and less, from fixed forms, never the answer's
    // location (the fake's 「Look at paragraph 1 again.」 is gone).
    let rank = |k: &str| match k {
        "cloze" => 4,
        "word_bank" => 3,
        "sentence_frame" => 2,
        "sentence_starter" => 1,
        _ => 0,
    };
    let kinds: Vec<Vec<String>> = student
        .iter()
        .map(|s| sheet_items(s).into_iter().map(|x| x.1).collect())
        .collect();
    for q in 0..kinds[0].len() {
        assert!(["cloze", "word_bank", "sentence_frame"].contains(&kinds[0][q].as_str()));
        assert!(rank(&kinds[0][q]) > rank(&kinds[1][q]) && rank(&kinds[1][q]) > rank(&kinds[2][q]));
        assert!(["", "sentence_starter"].contains(&kinds[2][q].as_str()));
    }
    for s in &student {
        let text = s.to_string();
        assert!(!text.contains("Look at paragraph"), "no answer location");
        assert!(!text.contains("\"answer\"") && !text.contains("\"scoring\""));
    }
    // T6: answers and scoring notes per version, only in the teacher's.
    let answers: Vec<Vec<String>> = teacher
        .iter()
        .map(|s| sheet_items(s).into_iter().map(|x| x.2).collect())
        .collect();
    for q in 0..answers[0].len() {
        assert_ne!(answers[0][q], answers[1][q]);
        assert_ne!(answers[1][q], answers[2][q]);
        assert!(answers[1][q].ends_with('.') && answers[2][q].ends_with('.'));
    }
    assert!(sheet_items(&teacher[0]).iter().all(|x| !x.3.is_empty()));

    // T9: students see A／B／C, never a level's name — preview, DOCX, PDF and file names.
    let codes: Vec<&str> = student
        .iter()
        .map(|s| s["version_code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["A", "B", "C"]);
    for (level, code) in [("basic", "A"), ("standard", "B"), ("advanced", "C")] {
        let xml = docx(&app, &t, id, level, "student").await;
        assert!(xml.contains(&format!("Version {code}")), "{level}");
        // Under 「Today I can …」, without its own "I can".
        assert!(xml.contains(">1. explain how the neighbors changed their minds.<"));
        for name in LEVEL_NAMES {
            assert!(!xml.contains(name), "{name} in the {level} student DOCX");
        }
        for format in ["docx", "pdf"] {
            let r = export_raw(&app, &t, id, format, level, "student").await;
            let name = file_name(&r);
            assert!(
                name.contains(&format!("_{code}版_學生版.{format}")),
                "{name}"
            );
            for level_name in LEVEL_NAMES {
                assert!(!name.contains(level_name), "{name}");
            }
        }
    }
    // Teachers keep the level names, with the code their students see.
    let xml = docx(&app, &t, id, "basic", "teacher").await;
    assert!(xml.contains("Basic version (students' sheet: Version A)"));
    assert!(xml.contains("Scoring: ") && xml.contains("差異化學習單：三個版本"));
    let r = export_raw(&app, &t, id, "docx", "advanced", "teacher").await;
    assert!(file_name(&r).ends_with("_進階版_教師參考版.docx"));
}

#[tokio::test]
async fn support_that_does_not_go_down_is_repaired() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-2B", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_TIER_FLAT",
        json!({ "output": "tiered", "bloom": ["understand"], "question_count": 3 }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let level_calls = calls(&app, "worksheet_tiered_level").await;
    let attempts: Vec<(i32, &str)> = level_calls
        .iter()
        .map(|(a, s, _)| (*a, s.as_str()))
        .collect();
    assert_eq!(attempts, [(1, "blocked"), (2, "shown")]);
    assert_eq!(
        items(&blocks(&state)[0]).len(),
        3,
        "the repair restored the question"
    );
}

#[tokio::test]
async fn a_tiered_worksheet_made_before_the_redesign_still_opens_and_exports() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-OLD", "general").await;
    let id = made(&app, &t, "", json!({ "output": "tiered" }), "").await;
    // As stored by 分層練習: questions split over the versions by Bloom level, a hint for
    // 基礎版, no `tiers`, the old reason.
    let item = |id: &str, bloom: &str, levels: Value| {
        json!({ "id": id, "answer_format": "簡答題", "prompt": format!("Old {bloom} question?"),
                "options": [], "answer": "Old answer.", "evidence": "", "purpose": null,
                "levels": levels, "origin": "ai", "bloom": bloom, "hint": "Look at paragraph 2." })
    };
    let content = json!({
        "objectives": [], "show_objectives": false, "levels": ["basic", "standard", "advanced"],
        "notices": [],
        "chosen": { "settings": { "output": "tiered" }, "auto": [], "item_budget": 3,
                    "reasons": ["基礎版：記憶＋理解＋應用（附提示）；一般版：理解到分析；進階版：理解、應用、分析到創造"] },
        "blocks": [
            { "id": "r1b1", "kind": "activity", "title": "Part A · Find the Facts", "bloom": "remember",
              "instructions": "Read the text again and answer the questions.",
              "items": [item("r1b1-i1", "remember", json!(["basic"]))] },
            { "id": "r1b2", "kind": "activity", "title": "Part B · Understand the Text", "bloom": "understand",
              "items": [item("r1b2-i1", "understand", json!(["basic", "standard", "advanced"]))] },
            { "id": "r1b3", "kind": "activity", "title": "Part C · Make Something New", "bloom": "create",
              "items": [item("r1b3-i1", "create", json!(["advanced"]))] },
        ],
    });
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(items(&blocks(&state)[0])[0]["tiers"], json!([]));
    // Each version as before: its own questions, the hint in 基礎版 only.
    let basic = sheet(&app, &t, id, "basic", "student").await;
    let prompts: Vec<String> = sheet_items(&basic).into_iter().map(|x| x.0).collect();
    assert_eq!(
        prompts,
        ["Old remember question?", "Old understand question?"]
    );
    assert_eq!(
        basic["blocks"][0]["items"][0]["hint"],
        "Look at paragraph 2."
    );
    assert_eq!(basic["version_code"], "A");
    let advanced = sheet(&app, &t, id, "advanced", "teacher").await;
    let prompts: Vec<String> = sheet_items(&advanced).into_iter().map(|x| x.0).collect();
    assert_eq!(
        prompts,
        ["Old understand question?", "Old create question?"]
    );
    assert_eq!(advanced["blocks"][0]["items"][0]["answer"], "Old answer.");
    assert!(
        advanced.get("tiering_note").is_none(),
        "no 差異化 note on old questions"
    );
    // Every export still works, with the neutral code for students.
    for level in ["basic", "standard", "advanced"] {
        for audience in ["student", "teacher"] {
            for format in ["docx", "pdf"] {
                let auth = format!("Bearer {t}");
                let r = app
                    .send_raw(
                        Method::GET,
                        &format!("/api/worksheets/{id}/export?format={format}&level={level}&audience={audience}"),
                        &[("authorization", auth.as_str())],
                        Vec::new(),
                    )
                    .await;
                // The teacher PDF needs a CJK font for the Bloom tags (409 without one).
                assert!(
                    r.status == StatusCode::OK
                        || (format == "pdf"
                            && audience == "teacher"
                            && r.status == StatusCode::CONFLICT),
                    "{level} {audience} {format}: {}",
                    r.status
                );
            }
        }
    }
    let xml = docx(&app, &t, id, "basic", "student").await;
    assert!(xml.contains("Version A") && xml.contains("Hint: ") && !xml.contains("Basic"));
}

#[tokio::test]
async fn the_judge_relabels_what_still_misses_with_a_notice() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-3", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_BLOOM_MISMATCH",
        json!({ "output": "comprehension" }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    assert_eq!(
        state["content"]["notices"],
        json!(["第 7 題原本要出『評鑑』，Manna 判斷是『理解』，已改標為『理解』。"])
    );
    let evaluate = &blocks(&state)[4];
    assert_eq!(evaluate["bloom"], "evaluate", "the block keeps its level");
    let item = &items(evaluate)[0];
    assert_eq!(item["bloom"], "understand");
    assert!(
        item["prompt"].as_str().unwrap().contains("redo"),
        "the question was written again once: {item}"
    );
    // The others keep their target.
    let others: Vec<Value> = blocks(&state)
        .iter()
        .filter(|b| b["bloom"] != "evaluate")
        .flat_map(items)
        .collect();
    assert!(others
        .iter()
        .all(|it| !it["prompt"].as_str().unwrap().contains("redo")));
    // 6 level calls + 1 redo; two judgements (all 8, then the 1 rewritten).
    assert_eq!(calls(&app, "worksheet_bloom_level").await.len(), 7);
    let judge = calls(&app, "worksheet_bloom_check").await;
    assert_eq!(judge.len(), 2);
    assert_eq!(judge[1].2["inputs"]["question_count"], "1");
    let redo = calls(&app, "worksheet_bloom_level").await;
    let redo_user = redo[6].2["prompt"]["user"].as_str().unwrap();
    assert!(redo_user.contains("【重新出題】") && redo_user.contains("審查判斷：理解"));
    // The teacher sheet tags it as judged.
    let teacher = sheet(&app, &t, id, "standard", "teacher").await;
    assert_eq!(teacher["blocks"][4]["items"][0]["bloom"], "understand");
    assert_eq!(teacher["blocks"][4]["bloom_summary"], "Bloom：理解 1");
}

#[tokio::test]
async fn remember_evidence_that_is_not_verbatim_is_repaired() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-4", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_BLOOM_NO_EVIDENCE",
        json!({ "output": "comprehension", "bloom": ["remember", "apply"], "question_count": 4 }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let bs = blocks(&state);
    assert_eq!(
        bs.iter()
            .map(|b| b["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Find the Facts", "Use It"]
    );
    let remember = items(&bs[0]);
    assert_eq!(remember.len(), 2);
    for it in &remember {
        assert!(
            P1.contains(it["evidence"].as_str().unwrap())
                || P2.contains(it["evidence"].as_str().unwrap()),
            "{it}"
        );
    }
    let rows: Vec<(i32, String, Value)> = calls(&app, "worksheet_bloom_level").await;
    let remember_calls: Vec<&(i32, String, Value)> = rows
        .iter()
        .filter(|(_, _, s)| s["inputs"]["bloom_id"] == "remember")
        .collect();
    assert_eq!(
        remember_calls
            .iter()
            .map(|(a, s, _)| (*a, s.as_str()))
            .collect::<Vec<_>>(),
        [(1, "blocked"), (2, "shown")]
    );
    let repair_note = remember_calls[1].2["repair_note"].as_str().unwrap();
    assert!(repair_note.contains("evidence"), "{repair_note}");
    let (status, report): (String, Value) = sqlx::query_as(
        "SELECT status, check_results FROM ai_interactions
          WHERE module = 'worksheet_bloom_level' AND attempt = 1
            AND input_snapshot -> 'inputs' ->> 'bloom_id' = 'remember'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(status, "blocked");
    assert!(report.to_string().contains("evidence_verbatim"));
    // Apply needs no evidence: one call, nothing quoted.
    let apply = items(&bs[1]);
    assert!(apply.iter().all(|it| it["evidence"] == ""));
}

#[tokio::test]
async fn invalid_bloom_settings_and_templates_with_other_outputs_are_400s() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-5", "general").await;
    let material = json!({ "title": "The Umbrella Stand", "text": passage("") });
    let bad_settings = [
        (json!({ "bloom": ["thinking"] }), "Bloom"),
        (json!({ "output": "quiz" }), "要做什麼"),
        (json!({ "question_count": 31 }), "題數"),
        (json!({ "question_count": 2 }), "題數"),
        (json!({ "bloom_counts": { "remember": 13 } }), "題數"),
        (
            json!({ "bloom_counts": { "remember": 1, "create": 1 } }),
            "題數",
        ),
        (json!({ "bloom_counts": { "synthesis": 3 } }), "Bloom"),
        (json!({ "content_objective": "o".repeat(301) }), "內容目標"),
        (json!({ "language_objective": "o".repeat(301) }), "語言目標"),
    ];
    for (settings, needle) in &bad_settings {
        let (s, v) = create(
            &app,
            &t,
            json!({ "material": material, "settings": settings }),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{settings}: {v}");
        assert!(error_message(&v).contains(needle), "{settings}: {v}");
    }
    let (s, v) = create(
        &app,
        &t,
        json!({ "material": material, "request": "要".repeat(2001) }),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(error_message(&v).contains("2000"));

    // The same on PUT, and a teacher edit with a Bloom label outside the set.
    let id = made(&app, &t, "", json!({ "output": "comprehension" }), "").await;
    for (settings, needle) in &bad_settings {
        let (s, v) = app
            .put(
                &format!("/api/worksheets/{id}"),
                Some(&t),
                json!({ "settings": settings }),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{settings}: {v}");
        assert!(error_message(&v).contains(needle), "{settings}: {v}");
    }
    let state = app.generate_and_wait(&t, id).await;
    let mut content = state["content"].clone();
    content["blocks"][0]["items"][0]["bloom"] = json!("synthesis");
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(error_message(&v).contains("Bloom"), "{v}");
    // A valid edit: relabel, clear a label, write a hint.
    let mut content = state["content"].clone();
    content["blocks"][0]["items"][0]["bloom"] = json!("understand");
    content["blocks"][0]["items"][1]["bloom"] = Value::Null;
    content["blocks"][0]["items"][1]["hint"] = json!("Start with: She put …");
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["content"]["blocks"][0]["items"][0]["bloom"], "understand");
    assert_eq!(v["content"]["blocks"][0]["items"][1]["bloom"], Value::Null);
    assert_eq!(
        v["content"]["blocks"][0]["items"][1]["hint"],
        "Start with: She put …"
    );
    // A partial PUT keeps the fields it does not name; null clears an optional one.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "question_count": 6, "content_objective": "  Students compare the two views.  " },
                    "request": "多一點選擇題" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["settings"]["output"], "comprehension");
    assert_eq!(v["settings"]["question_count"], 6);
    assert_eq!(
        v["settings"]["content_objective"],
        "Students compare the two views."
    );
    assert_eq!(v["settings"]["material_types"], json!(["閱讀文本"]));
    assert_eq!(v["request"], "多一點選擇題");
    let (_, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "question_count": null }, "request": null }),
        )
        .await;
    assert_eq!(v["settings"]["question_count"], Value::Null);
    assert_eq!(
        v["settings"]["content_objective"],
        "Students compare the two views."
    );
    assert_eq!(v["request"], "");

    // A template only makes the full worksheet.
    let template_id = ready_template(&app, &t).await;
    let (s, v) = create(
        &app,
        &t,
        json!({ "material": material, "template_id": template_id,
                "settings": { "output": "tiered" } }),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(error_message(&v), "版型只適用於完整學習單。");
    let (s, v) = create(
        &app,
        &t,
        json!({ "material": material, "template_id": template_id }),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let with_template = v["id"].as_i64().unwrap();
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{with_template}"),
            Some(&t),
            json!({ "settings": { "output": "comprehension" } }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(error_message(&v), "版型只適用於完整學習單。");
    // … unless the template is dropped in the same request.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{with_template}"),
            Some(&t),
            json!({ "settings": { "output": "comprehension" }, "template_id": null }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["template"], Value::Null);
    // Choosing a template for a comprehension worksheet is refused too.
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "template_id": template_id }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

pub(super) async fn ready_template(app: &common::TestApp, t: &str) -> i64 {
    let (s, m) = app
        .post(
            "/api/materials",
            Some(t),
            json!({ "kind": "text", "title": "L2 Reading Worksheet",
                    "text": "Name: ____\n\n## Warm-up: [主題]\nWhat do you know?\n\n## Reading: [主題]\n1. Why?" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{m}");
    let (s, v) = app
        .post(
            "/api/worksheet-templates",
            Some(t),
            json!({ "material_id": m["id"] }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let template = app.wait_template(t, id).await;
    assert_eq!(template["status"], "ready", "{template}");
    id
}

#[tokio::test]
async fn one_levels_block_is_regenerated_and_undone() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-6", "general").await;
    let id = made(&app, &t, "", json!({ "output": "comprehension" }), "").await;
    let before = app.generate_and_wait(&t, id).await;
    let target = blocks(&before)[3].clone();
    assert_eq!(target["bloom"], "analyze");
    let block_id = target["id"].as_str().unwrap().to_string();

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/regenerate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let after = app.wait_worksheet(&t, id).await;
    let jobs = after["jobs"].as_array().unwrap();
    assert_eq!(
        jobs.iter()
            .map(|j| (j["step"].as_str().unwrap(), j["block_id"].as_str().unwrap()))
            .collect::<Vec<_>>(),
        [
            ("bloom", block_id.as_str()),
            ("bloom_check", block_id.as_str())
        ]
    );
    assert!(jobs.iter().all(|j| j["outcome"] == "shown"), "{jobs:?}");
    let regenerated = blocks(&after)[3].clone();
    assert_eq!(regenerated["id"], target["id"]);
    assert_eq!(regenerated["title"], "Look Closer");
    assert_eq!(regenerated["bloom"], "analyze");
    let new_items = items(&regenerated);
    assert_eq!(new_items.len(), 1);
    assert_eq!(new_items[0]["bloom"], "analyze");
    assert!(new_items[0]["prompt"].as_str().unwrap().contains("v2"));
    assert_ne!(new_items[0]["prompt"], items(&target)[0]["prompt"]);
    // The other blocks are untouched.
    for (i, (a, b)) in blocks(&before).iter().zip(blocks(&after)).enumerate() {
        if i != 3 {
            assert_eq!(a, &b);
        }
    }
    assert!(strs(&after["undoable"]).contains(&block_id));
    // The level call saw the other blocks' questions; the judge only this block's one.
    let level_calls = calls(&app, "worksheet_bloom_level").await;
    let last = &level_calls.last().unwrap().2;
    assert_eq!(last["inputs"]["bloom_id"], "analyze");
    assert_eq!(last["inputs"]["question_count"], "1");
    let judge = calls(&app, "worksheet_bloom_check").await;
    assert_eq!(judge.last().unwrap().2["inputs"]["question_count"], "1");
    let (_, versions) = app
        .get(&format!("/api/worksheets/{id}/versions"), Some(&t))
        .await;
    assert_eq!(versions[0]["cause"], "regenerate");

    let (s, undone) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/undo"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{undone}");
    assert_eq!(blocks(&undone)[3], target);
    assert_eq!(undone["content"]["blocks"], before["content"]["blocks"]);
}

#[tokio::test]
async fn the_request_and_the_objective_reach_every_prompt() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-7", "general").await;
    let request = "請多用和臺灣學生生活有關的例子";
    let objective = "Students can explain why the neighbors changed their minds.";
    let language = "I can use however to show a change.";
    // Per Bloom level: version 1 of the prompt has `{{teacher_objective}}`, which gets both
    // fields in one line (the two variables are there for newer versions).
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "comprehension", "bloom": ["understand"], "question_count": 3,
                "content_objective": objective, "language_objective": language }),
        request,
    )
    .await;
    app.generate_and_wait(&t, id).await;
    let level = calls(&app, "worksheet_bloom_level").await;
    let user = level[0].2["prompt"]["user"].as_str().unwrap();
    let combined = format!("內容目標：{objective}｜語言目標：{language}");
    assert!(
        user.contains(&format!("學習目標（教師寫的）：{combined}")),
        "{user}"
    );
    assert!(user.contains(&format!("教師的要求：{request}")), "{user}");
    assert_eq!(level[0].2["inputs"]["teacher_objective"], combined.as_str());
    assert_eq!(level[0].2["inputs"]["teacher_content_objective"], objective);
    assert_eq!(level[0].2["inputs"]["teacher_language_objective"], language);

    // The full worksheet: the objectives are the worksheet's (O1, O2) in every step's prompt;
    // the request is in the shared block appended to it.
    let id = made(
        &app,
        &t,
        "",
        json!({ "content_objective": objective, "language_objective": language }),
        request,
    )
    .await;
    app.generate_and_wait(&t, id).await;
    for module in [
        "worksheet_tasks",
        "worksheet_warmup",
        "worksheet_scaffolds",
        "worksheet_exit_ticket",
    ] {
        let rows = calls(&app, module).await;
        assert!(!rows.is_empty(), "{module}");
        let snap = &rows.last().unwrap().2;
        let user = snap["prompt"]["user"].as_str().unwrap();
        assert!(
            user.contains(&format!("O1（內容目標）：{objective}"))
                && user.contains(&format!("O2（語言目標）：{language}"))
                && user.contains(&format!("教師的要求：{request}")),
            "{module}: {user}"
        );
        assert!(
            !user.contains("學習目標（教師寫的）"),
            "not twice: {module}"
        );
    }
    // 「Manna 已帶入的資訊」 lists them.
    let (_, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    let context = state["jobs"][0]["context"].to_string();
    assert!(context.contains("教師的要求") && context.contains("學習目標（教師寫的）"));
}

#[tokio::test]
async fn explicit_counts_override_levels_and_total() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-8", "general").await;
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "comprehension", "bloom": ["remember"], "question_count": 5,
                "bloom_counts": { "create": 2, "understand": 3, "analyze": 0 } }),
        "",
    )
    .await;
    let (_, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(
        state["settings"]["bloom_counts"],
        json!({ "understand": 3, "analyze": 0, "create": 2 }),
        "echoed, in Bloom order"
    );
    let state = app.generate_and_wait(&t, id).await;
    let bs = blocks(&state);
    assert_eq!(
        bs.iter()
            .map(|b| (b["title"].as_str().unwrap(), items(b).len()))
            .collect::<Vec<_>>(),
        [("Understand the Text", 3), ("Make Something New", 2)]
    );
    assert_eq!(
        state["content"]["chosen"]["reasons"][0],
        "Bloom：理解 3、創造 2"
    );
    assert_eq!(state["content"]["chosen"]["item_budget"], 5);
    // Clearing the counts goes back to bloom + question_count.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "bloom_counts": null } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let state = app.generate_and_wait(&t, id).await;
    let bs = blocks(&state);
    assert_eq!(bs.len(), 1);
    assert_eq!(items(&bs[0]).len(), 5);
    assert_eq!(bs[0]["bloom"], "remember");
}

#[tokio::test]
async fn the_teachers_answer_formats_are_respected() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-9", "general").await;
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "comprehension", "bloom": ["remember", "apply", "create"],
                "question_count": 6, "answer_formats": ["段落寫作", "選擇題"] }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let formats: Vec<Vec<String>> = blocks(&state)
        .iter()
        .map(|b| {
            items(b)
                .iter()
                .map(|i| i["answer_format"].as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    // remember ∩ selection = 選擇題; apply ∩ selection = ∅ → the selection; create = 段落寫作.
    assert_eq!(
        formats,
        [
            vec!["選擇題", "選擇題"],
            vec!["選擇題", "段落寫作"],
            vec!["段落寫作", "段落寫作"],
        ]
    );
    let level = calls(&app, "worksheet_bloom_level").await;
    let allowed: Vec<(String, String)> = level
        .iter()
        .map(|(_, _, s)| {
            (
                s["inputs"]["bloom_id"].as_str().unwrap().to_string(),
                s["inputs"]["answer_formats"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert!(allowed.contains(&("remember".into(), "選擇題".into())));
    assert!(allowed.contains(&("apply".into(), "選擇題、段落寫作".into())));
    assert!(allowed.contains(&("create".into(), "段落寫作".into())));
    // Nothing selected: every suitable format.
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "comprehension", "bloom": ["analyze"], "question_count": 4 }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let used: Vec<String> = items(&blocks(&state)[0])
        .iter()
        .map(|i| i["answer_format"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(used, ["表格整理", "圖像組織", "簡答題", "選擇題"]);
}

#[tokio::test]
async fn changing_the_material_keeps_what_to_make() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-13", "general").await;
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "tiered", "bloom": ["apply"], "content_objective": "Use the new words.",
                "language_objective": "I can say the new words." }),
        "多出應用題",
    )
    .await;
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/material"),
            Some(&t),
            json!({ "title": "Another text", "text": format!("{P2}\n\n{P3}") }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["settings"]["output"], "tiered");
    assert_eq!(v["settings"]["bloom"], json!(["apply"]));
    assert_eq!(v["settings"]["content_objective"], "Use the new words.");
    assert_eq!(
        v["settings"]["language_objective"],
        "I can say the new words."
    );
    assert_eq!(v["request"], "多出應用題");
}

/// 產生設定 is not offered for a 閱讀理解題: a word bank, a warm-up or sentence frames ticked
/// for the full worksheet (or by its defaults) are not made, and the generation does not claim
/// them; the teacher's settings keep them for the full worksheet.
#[tokio::test]
async fn a_comprehension_does_not_claim_a_word_bank_it_does_not_make() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-14", "general").await;
    let ticked = json!(["加入暖身活動", "顯示學習目標", "提供字詞表", "提供句型框架"]);
    let id = made(
        &app,
        &t,
        "",
        json!({ "output": "comprehension", "bloom": ["remember", "analyze"],
                "generation": ticked }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let bs = blocks(&state);
    assert_eq!(bs.len(), 2);
    let empty = |v: &Value| v.as_array().is_none_or(|a| a.is_empty());
    for b in &bs {
        assert_eq!(b["kind"], "activity");
        let kinds: Vec<&str> = b["scaffolds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["清楚的分步指示及完成順序", "作答示例"], "{b}");
        assert!(empty(&b["vocabulary"]), "{b}");
        for it in items(b) {
            assert!(it["frame"].as_str().unwrap_or_default().is_empty(), "{it}");
        }
    }
    assert_eq!(
        state["content"]["chosen"]["settings"]["generation"],
        json!(["顯示學習目標"])
    );
    assert_eq!(state["settings"]["generation"], ticked);
    let student = sheet(&app, &t, id, "standard", "student").await;
    assert!(empty(&student["end_words"]));
    for b in student["blocks"].as_array().unwrap() {
        assert!(empty(&b["vocabulary"]), "{b}");
        assert!(b["supports"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["kind"] != "字詞表"));
    }
}

#[tokio::test]
async fn the_full_worksheet_still_works_and_labels_its_items() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-10", "general").await;
    let (s, v) = create(
        &app,
        &t,
        json!({ "material": { "title": "The Umbrella Stand", "text": passage("") } }),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["settings"]["output"], "worksheet");
    assert_eq!(v["request"], "");
    let id = v["id"].as_i64().unwrap();
    let state = app.generate_and_wait(&t, id).await;
    let steps: Vec<&str> = state["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["step"].as_str().unwrap())
        .collect();
    assert_eq!(steps, ["tasks", "warmup", "scaffolds", "exit_ticket"]);
    let bs = blocks(&state);
    assert_eq!(bs.first().unwrap()["kind"], "warmup");
    assert_eq!(bs.last().unwrap()["kind"], "exit_ticket");
    for b in &bs {
        assert_eq!(b["bloom"], Value::Null);
        for it in items(b) {
            assert!(
                it["bloom"]
                    .as_str()
                    .and_then(manna_api::worksheet::Bloom::parse)
                    .is_some(),
                "{it}"
            );
            assert_eq!(it["hint"], "");
        }
    }
    // The tasks step uses the latest prompt version (version 2's Bloom label, SIOP Q4's stage,
    // the organizers of 0029_graphic_organizers.sql, the blank of 0030_fill_in_blanks.sql, the
    // frames of 0031_sentence_frames_apart.sql, the 是非題 of 0036_template_supports.sql, the
    // block introduction of 0050_per_question_frames.sql and the table headings of
    // 0051_table_organizer_headers.sql).
    let tasks = calls(&app, "worksheet_tasks").await;
    let (latest,): (i32,) = sqlx::query_as(
        "SELECT MAX(version_no) FROM prompt_versions WHERE prompt_key = 'worksheet_tasks'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(latest >= 9);
    assert_eq!(tasks[0].2["prompt"]["version_no"], latest);
    assert!(tasks[0].2["prompt"]["system"]
        .as_str()
        .unwrap()
        .contains("13. bloom："));
    let v1: String = sqlx::query_scalar(
        "SELECT system_text FROM prompt_versions WHERE prompt_key = 'worksheet_tasks' AND version_no = 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(!v1.contains("bloom"), "version 1 stays as it was");
    let teacher = sheet(&app, &t, id, "standard", "teacher").await;
    let activity = teacher["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["kind"] == "activity")
        .unwrap()
        .clone();
    assert!(activity["items"][0]["bloom"].is_string());
    assert!(activity["bloom_summary"]
        .as_str()
        .unwrap()
        .starts_with("Bloom："));
    // Regenerating an activity block of the full worksheet still runs tasks + scaffolds.
    let block_id = bs[1]["id"].as_str().unwrap().to_string();
    let (s, _) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/regenerate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let after = app.wait_worksheet(&t, id).await;
    let steps: Vec<&str> = after["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["step"].as_str().unwrap())
        .collect();
    assert_eq!(steps, ["tasks", "scaffolds"]);
}

#[tokio::test]
async fn another_teachers_worksheet_is_a_404() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-11", "general").await;
    let other = app.teacher("T-BLOOM-12", "general").await;
    let id = made(&app, &t, "", json!({ "output": "tiered" }), "x").await;
    let state = app.generate_and_wait(&t, id).await;
    let block_id = blocks(&state)[0]["id"].as_str().unwrap().to_string();
    for (method, path) in [
        ("get", format!("/api/worksheets/{id}")),
        ("post", format!("/api/worksheets/{id}/generate")),
        (
            "post",
            format!("/api/worksheets/{id}/blocks/{block_id}/regenerate"),
        ),
    ] {
        let (s, _) = if method == "get" {
            app.get(&path, Some(&other)).await
        } else {
            app.post(&path, Some(&other), json!({})).await
        };
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&other),
            json!({ "request": "改掉" }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

/// T9: a generated 差異化學習單 stores its students' codes in a random order. Checks that the order
/// lists the three versions once, then fixes it to 基礎＝A, 一般＝B, 進階＝C so the rest of the test
/// can name the codes.
async fn fix_student_order(app: &common::TestApp, worksheet_id: i64) {
    let order: serde_json::Value = sqlx::query_scalar(
        "SELECT content->'student_order' FROM worksheet_versions
          WHERE worksheet_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let mut got: Vec<String> = order
        .as_array()
        .expect("a 差異化學習單 has a student_order")
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect();
    got.sort();
    assert_eq!(got, ["advanced", "basic", "standard"]);
    app.rewrite_history(
        sqlx::query(
            "UPDATE worksheet_versions
                SET content = jsonb_set(content, '{student_order}', '[\"basic\", \"standard\", \"advanced\"]')
              WHERE worksheet_id = $1",
        )
        .bind(worksheet_id),
    )
    .await;
}

// ------------------------------------------------------- steps match the questions (#584)

/// The step the fake provider adds with `FAKE_STEPS_OFF_TASK`: no question mentions birds.
const BIRDS: &str = "Find the names of the birds.";

/// The procedural scaffolds of a block: the steps the students get, and `review`.
fn procedural(block: &Value) -> Vec<Value> {
    block["scaffolds"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| s["type"] == "procedural")
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a list of strings (a scaffold's `steps` or `review`) has `step`.
fn has_step(list: &Value, step: &str) -> bool {
    list.as_array().is_some_and(|a| a.iter().any(|s| s == step))
}

/// Without the check, students would be told to join two ideas with 「whereas」 although no
/// question asks them to compare.
#[tokio::test]
async fn a_step_that_compares_when_the_questions_do_not_is_rewritten() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-584A", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_STEPS_COMPARE",
        json!({ "output": "comprehension" }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let all = blocks(&state);
    let scaffolds: Vec<Value> = all.iter().flat_map(procedural).collect();
    assert!(!scaffolds.is_empty());
    assert!(
        scaffolds.iter().all(|s| !s["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|step| step.as_str().unwrap().contains("whereas"))),
        "the comparing step is gone from every scaffold: {scaffolds:?}"
    );
    // Every level was sent back once.
    let bloomed = all.iter().filter(|b| b["bloom"].is_string()).count();
    assert_eq!(
        calls(&app, "worksheet_bloom_level").await.len(),
        bloomed * 2
    );
    let check: Value = sqlx::query_scalar(
        "SELECT check_results FROM ai_interactions
          WHERE module = 'worksheet_bloom_level' ORDER BY id LIMIT 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    let steps_match = check["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "steps_match_questions")
        .expect("the first call records the check");
    assert_eq!(steps_match["passed"], false, "{steps_match}");
    // The rewrite fixed it: nothing is left for the teacher to confirm.
    assert_eq!(state["content"]["notices"], json!([]));
    assert!(
        scaffolds.iter().all(|s| s.get("review").is_none()),
        "{scaffolds:?}"
    );
}

/// Without the flag, a step about something no question asks (the birds of #584's rooftop
/// garden) would reach the students with no word to the teacher.
#[tokio::test]
async fn a_step_with_a_detail_the_questions_lack_is_left_for_the_teacher() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-584B", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_STEPS_OFF_TASK",
        json!({ "output": "comprehension" }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let all = blocks(&state);
    let flagged: Vec<&Value> = all
        .iter()
        .filter(|b| procedural(b).iter().any(|s| has_step(&s["review"], BIRDS)))
        .collect();
    assert!(!flagged.is_empty(), "the step is listed for the teacher");
    for block in &flagged {
        assert!(
            procedural(block)
                .iter()
                .any(|s| has_step(&s["steps"], BIRDS)),
            "the code does not remove it: {block}"
        );
    }
    let notices = state["content"]["notices"].as_array().unwrap();
    assert_eq!(notices.len(), flagged.len(), "{notices:?}");
    for notice in notices {
        assert!(
            notice
                .as_str()
                .unwrap()
                .contains(&format!("請確認：「{BIRDS}」")),
            "{notice}"
        );
    }
    let generated = common::db::usage(&app, "worksheet_generated").await;
    let last = generated.last().expect("the worksheet was generated");
    assert_eq!(last["steps_flagged"], flagged.len(), "{last}");
}

/// Without the clean-up on save, a teacher who rewrote the step would still be asked to confirm
/// it.
#[tokio::test]
async fn a_teacher_edit_clears_the_step_to_confirm() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-584C", "general").await;
    let id = made(
        &app,
        &t,
        "FAKE_STEPS_OFF_TASK",
        json!({ "output": "comprehension" }),
        "",
    )
    .await;
    let state = app.generate_and_wait(&t, id).await;
    let mut content = state["content"].clone();
    let (b, s) = blocks(&state)
        .iter()
        .enumerate()
        .find_map(|(b, block)| {
            block["scaffolds"]
                .as_array()?
                .iter()
                .position(|s| s["type"] == "procedural" && has_step(&s["review"], BIRDS))
                .map(|s| (b, s))
        })
        .expect("a flagged step to edit");
    // The editor changes the step and sends `review` back as it was.
    let steps = content["blocks"][b]["scaffolds"][s]["steps"]
        .as_array_mut()
        .unwrap();
    let k = steps.iter().position(|step| step == BIRDS).unwrap();
    steps[k] = json!("Find two things people do with the umbrellas.");
    let (status, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content, "base_version_no": state["version_no"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let (status, v) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let scaffold = &v["content"]["blocks"][b]["scaffolds"][s];
    assert!(
        scaffold.get("review").is_none(),
        "the stale entry is dropped: {scaffold}"
    );
    assert!(
        has_step(
            &scaffold["steps"],
            "Find two things people do with the umbrellas."
        ),
        "{scaffold}"
    );
}

/// #631: the level line of 新增備課 reaches the generation calls with what the level means.
#[tokio::test]
async fn the_stated_cefr_level_is_explained_to_the_generation_calls() {
    let app = test_app!();
    let t = app.teacher("T-BLOOM-CEFR", "general").await;
    let request = "學生：國一，英語程度 CEFR A2。";
    let guidance = "A2：用常見字和簡單句";
    // 閱讀理解題 takes the request as its own input; a full worksheet's steps take it with the notes.
    for (output, module, input) in [
        ("comprehension", "worksheet_bloom_level", "teacher_request"),
        ("worksheet", "worksheet_tasks", "teacher_notes_for_ai"),
    ] {
        let id = made(&app, &t, "", json!({ "output": output }), request).await;
        let state = app.generate_and_wait(&t, id).await;
        let made_calls = calls(&app, module).await;
        assert!(!made_calls.is_empty(), "{module}");
        for (_, _, snap) in &made_calls {
            let sent = snap["inputs"][input].as_str().unwrap();
            assert!(sent.contains(guidance), "{module}: {sent}");
            assert!(snap["prompt"]["user"].as_str().unwrap().contains(guidance));
        }
        // The teacher sees their own words, not the guidance.
        assert_eq!(state["request"], request);
        assert!(!state.to_string().contains(guidance), "{state}");
    }
}
