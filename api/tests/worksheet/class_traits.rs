//! #635: 班級特性 is the students' starting point. Every prompt that writes a worksheet is told
//! how to use it; a class with a profile gets an arrangement and, for the teacher only, the
//! reason for it.

use crate::common;

use axum::http::{Method, StatusCode};
use common::fixtures::passage;
use serde_json::{json, Value};

const PRINCIPLE: &str = "班級特性是學生的起點";
const UNKNOWN: &str = "不要自行猜測這個班的樣子";
const ARRANGED: &str = "這次的安排：";
const QUIET: &str = "不愛開口，上課很安靜。";
const NOISY: &str = "很吵，愛聊天。";

async fn class(app: &common::TestApp, t: &str, profile: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/classes",
            Some(t),
            json!({ "name": "高一仁", "class_profile": profile }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["id"].as_i64().unwrap()
}

async fn generated(app: &common::TestApp, t: &str, class: i64, settings: Value) -> (i64, Value) {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({
                "class_id": class,
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "settings": settings,
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let state = app.generate_and_wait(t, id).await;
    assert_eq!(state["generated"], true, "{state}");
    (id, state)
}

/// (worksheet id, status, input_snapshot) of every call of a module, in order.
async fn calls(app: &common::TestApp, module: &str) -> Vec<(Option<i64>, String, Value)> {
    sqlx::query_as(
        "SELECT worksheet_id, status, input_snapshot FROM ai_interactions
          WHERE module = $1 ORDER BY id",
    )
    .bind(module)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

/// The class text every call of `module` for worksheet `id` was sent.
async fn class_texts(app: &common::TestApp, module: &str, id: i64) -> Vec<String> {
    let texts: Vec<String> = calls(app, module)
        .await
        .into_iter()
        .filter(|(ws, _, _)| *ws == Some(id))
        .map(|(_, _, snap)| {
            let text = snap["inputs"]["class_profile"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(snap["prompt"]["user"].as_str().unwrap().contains(&text));
            text
        })
        .collect();
    assert!(!texts.is_empty(), "no {module} call for {id}");
    texts
}

async fn sheet(app: &common::TestApp, t: &str, id: i64, audience: &str) -> Value {
    let (s, v) = app
        .get(
            &format!("/api/worksheets/{id}/sheet?level=standard&audience={audience}"),
            Some(t),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn docx(app: &common::TestApp, t: &str, id: i64, audience: &str) -> String {
    let auth = format!("Bearer {t}");
    let r = app
        .send_raw(
            Method::GET,
            &format!("/api/worksheets/{id}/export?format=docx&level=standard&audience={audience}"),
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

#[tokio::test]
async fn every_writer_is_told_the_class_is_a_starting_point() {
    let app = test_app!();
    let t = app.teacher("T-CLASS-ALL", "general").await;
    let quiet = class(&app, &t, QUIET).await;

    let (classic, state) = generated(&app, &t, quiet, json!({})).await;
    for module in [
        "worksheet_tasks",
        "worksheet_warmup",
        "worksheet_scaffolds",
        "worksheet_exit_ticket",
    ] {
        for text in class_texts(&app, module, classic).await {
            assert!(text.starts_with(QUIET), "{module}: {text}");
            assert!(text.contains(PRINCIPLE), "{module}: {text}");
            assert!(text.contains(ARRANGED), "{module}: {text}");
        }
    }
    // The teacher is shown their own words only.
    let jobs = state["jobs"].to_string();
    assert!(jobs.contains(QUIET) && !jobs.contains(PRINCIPLE), "{jobs}");

    for (output, module) in [
        ("comprehension", "worksheet_bloom_level"),
        ("tiered", "worksheet_differentiate"),
    ] {
        let (id, _) = generated(&app, &t, quiet, json!({ "output": output })).await;
        for text in class_texts(&app, module, id).await {
            assert!(
                text.contains(PRINCIPLE) && text.contains(ARRANGED),
                "{text}"
            );
        }
    }

    let template = super::worksheet_bloom::ready_template(&app, &t).await;
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(&t),
            json!({
                "class_id": quiet, "template_id": template,
                "material": { "title": "The Umbrella Stand", "text": passage("") },
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let state = app.generate_and_wait(&t, id).await;
    assert!(state["content"]["class_design"].is_object(), "{state}");
    for text in class_texts(&app, "worksheet_template_section", id).await {
        assert!(
            text.contains(PRINCIPLE) && text.contains(ARRANGED),
            "{text}"
        );
    }

    // 改這一區 and 用對話修改.
    let (_, state) = app
        .get(&format!("/api/worksheets/{classic}"), Some(&t))
        .await;
    let block = state["content"]["blocks"][1]["id"].as_str().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{classic}/blocks/{block}/revise"),
            Some(&t),
            json!({ "instruction": "簡單一點" }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let proposal = v["id"].as_i64().unwrap();
    app.poll_until(
        &format!("/api/worksheets/{classic}/proposals/{proposal}"),
        &t,
        |v| v["status"] != "running",
        "block proposal",
    )
    .await;
    for text in class_texts(&app, "worksheet_block_revise", classic).await {
        assert!(text.contains(PRINCIPLE), "{text}");
    }

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{classic}/prep-session"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = v["session_id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{session}/turns"),
            Some(&t),
            json!({ "kind": "chat", "request": "FAKE_CHAT_ASK 這份怎麼樣？" }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_session(&t, session).await;
    let sent: Vec<Value> =
        sqlx::query_scalar("SELECT input_snapshot FROM ai_interactions WHERE module = 'prep_chat'")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert!(!sent.is_empty());
    for snap in sent {
        assert!(snap.to_string().contains(PRINCIPLE), "{snap}");
    }
}

#[tokio::test]
async fn a_blank_profile_is_not_guessed_about() {
    let app = test_app!();
    let t = app.teacher("T-CLASS-BLANK", "general").await;
    let blank = class(&app, &t, "").await;
    let (id, state) = generated(&app, &t, blank, json!({})).await;
    for text in class_texts(&app, "worksheet_tasks", id).await {
        assert!(text.contains(UNKNOWN), "{text}");
        assert!(
            !text.contains(PRINCIPLE) && !text.contains(ARRANGED),
            "{text}"
        );
    }
    assert!(calls(&app, "worksheet_class_design").await.is_empty());
    assert!(state["content"].get("class_design").is_none(), "{state}");
    let teacher = sheet(&app, &t, id, "teacher").await;
    assert!(teacher.get("design_reason").is_none(), "{teacher}");
    assert!(!docx(&app, &t, id, "teacher").await.contains("設計理由"));
}

#[tokio::test]
async fn two_classes_differ_in_arrangement_and_not_in_what_is_asked() {
    let app = test_app!();
    let t = app.teacher("T-CLASS-TWO", "general").await;
    let mut made = Vec::new();
    for profile in [QUIET, NOISY] {
        let class = class(&app, &t, profile).await;
        let (id, state) = generated(&app, &t, class, json!({ "output": "comprehension" })).await;
        let asked: Vec<Value> = state["content"]["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|b| b["items"].as_array().unwrap())
            .map(|i| i["bloom"].clone())
            .collect();
        let design = state["content"]["class_design"].clone();
        let sent = class_texts(&app, "worksheet_bloom_level", id).await[0].clone();
        assert!(
            sent.contains(design["steps_zh"].as_str().unwrap()),
            "{sent}"
        );
        assert!(
            sent.contains(design["grouping_zh"].as_str().unwrap()),
            "{sent}"
        );
        assert!(
            sent.contains(design["share_zh"].as_str().unwrap()),
            "{sent}"
        );
        assert!(design["share_zh"].as_str().unwrap().contains("分享") || profile == NOISY);
        made.push((id, design, asked, state["content"]["objectives"].clone()));
    }
    let (quiet, noisy) = (&made[0], &made[1]);
    assert_ne!(quiet.1["steps_zh"], noisy.1["steps_zh"]);
    assert_ne!(quiet.1["grouping_zh"], noisy.1["grouping_zh"]);
    assert!(!quiet.2.is_empty());
    assert_eq!(quiet.2, noisy.2, "the same Bloom levels");
    let texts = |objectives: &Value| -> Vec<Value> {
        objectives
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["student_facing_en"].clone())
            .collect()
    };
    assert_eq!(texts(&quiet.3), texts(&noisy.3), "the same objectives");

    // The reason is on the teacher's sheet and file only.
    let id = quiet.0;
    let reason = quiet.1["reason_zh"].as_str().unwrap();
    assert_eq!(
        sheet(&app, &t, id, "teacher").await["design_reason"],
        reason
    );
    let student = sheet(&app, &t, id, "student").await;
    assert!(student.get("design_reason").is_none(), "{student}");
    assert!(!student.to_string().contains(reason), "{student}");
    assert!(docx(&app, &t, id, "teacher")
        .await
        .contains(&format!("設計理由：{reason}")));
    assert!(!docx(&app, &t, id, "student").await.contains("設計理由"));

    // One block again: the stored arrangement, no new call.
    let before = calls(&app, "worksheet_class_design").await.len();
    assert_eq!(before, 2);
    let (_, state) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    let block = state["content"]["blocks"][0]["id"].as_str().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block}/regenerate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let state = app.wait_worksheet(&t, id).await;
    assert_eq!(state["content"]["class_design"], quiet.1);
    assert_eq!(calls(&app, "worksheet_class_design").await.len(), before);
    let again = class_texts(&app, "worksheet_bloom_level", id).await;
    assert!(again.last().unwrap().contains(ARRANGED));
}

#[tokio::test]
async fn an_arrangement_without_speaking_is_repaired_or_left_out() {
    let app = test_app!();
    let t = app.teacher("T-CLASS-SILENT", "general").await;
    let once = class(&app, &t, "不愛開口 FAKE_WS_CLASS_SILENT").await;
    let (id, state) = generated(&app, &t, once, json!({})).await;
    let share = state["content"]["class_design"]["share_zh"]
        .as_str()
        .unwrap();
    assert!(
        share.contains("分享") && !share.contains("不要求"),
        "{share}"
    );
    let status: Vec<String> = calls(&app, "worksheet_class_design")
        .await
        .into_iter()
        .filter(|(ws, _, _)| *ws == Some(id))
        .map(|(_, status, _)| status)
        .collect();
    assert_eq!(status, ["blocked", "shown"]);

    let always = class(&app, &t, "不愛開口 FAKE_WS_CLASS_SILENT_ALWAYS").await;
    let (id, state) = generated(&app, &t, always, json!({})).await;
    assert!(state["content"].get("class_design").is_none(), "{state}");
    assert!(!state["content"]["blocks"].as_array().unwrap().is_empty());
    for text in class_texts(&app, "worksheet_tasks", id).await {
        assert!(
            text.contains(PRINCIPLE) && !text.contains(ARRANGED),
            "{text}"
        );
    }
}
