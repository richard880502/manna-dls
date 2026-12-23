//! #635: a 課堂活動 starts from the class, gives the teacher the reason and ends with students
//! speaking.

use crate::common;

use axum::http::{Method, StatusCode};
use common::fixtures::passage;
use serde_json::{json, Value};

const PRINCIPLE: &str = "班級特性是學生的起點";

/// The length the log shows for the class text of a 備課 call (never the words): it tells the
/// profile with the principle from the profile alone.
fn logged_chars(class_text: &str) -> usize {
    class_text
        .strip_prefix("［班級特性：")
        .and_then(|rest| rest.split_once(" 字"))
        .and_then(|(chars, _)| chars.parse().ok())
        .expect("a redacted class profile")
}

/// A finished 課堂活動 for a class with `profile`: `(session, turn)`.
async fn activity(app: &common::TestApp, t: &str, profile: &str, marker: &str) -> (i64, Value) {
    let (s, class) = app
        .post(
            "/api/classes",
            Some(t),
            json!({ "name": "高一仁", "class_profile": profile }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{class}");
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(t),
            json!({ "kind": "activity", "class_id": class["id"],
                    "material": { "title": "The Umbrella Stand", "text": passage(marker) } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let done = app.wait_session(t, id).await;
    let turn = done["turns"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(turn["status"], "done", "{turn}");
    (id, turn)
}

/// The inputs' class text of every call of `module`, in order, with the prompt's system text.
async fn sent(app: &common::TestApp, module: &str) -> Vec<(String, String, String)> {
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT input_snapshot FROM ai_interactions WHERE module = $1 ORDER BY id",
    )
    .bind(module)
    .fetch_all(&app.db)
    .await
    .unwrap();
    rows.iter()
        .map(|s| {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
            (
                text(&s["inputs"]["class_profile"]),
                text(&s["prompt"]["system"]),
                text(&s["prompt"]["user"]),
            )
        })
        .collect()
}

async fn activity_docx(app: &common::TestApp, t: &str, session: i64, turn: &Value) -> String {
    let auth = format!("Bearer {t}");
    let r = app
        .send_raw(
            Method::GET,
            &format!(
                "/api/prep-sessions/{session}/turns/{}/activity?format=docx",
                turn["id"]
            ),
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
async fn an_activity_for_a_class_says_why_and_keeps_the_reason_when_edited() {
    let app = test_app!();
    let t = app.teacher("T-ACT-CLASS", "general").await;
    let (session, turn) = activity(&app, &t, "不愛開口", "").await;
    let (class_text, system, _) = sent(&app, "prep_activity").await.remove(0);
    assert!(class_text.contains(PRINCIPLE), "{class_text}");
    assert!(system.contains(PRINCIPLE), "{system}");
    assert!(!system.contains("活動要配合班級特性"), "{system}");
    let reason = turn["result"]["design_reason"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(reason.contains("不愛開口"), "{reason}");
    assert!(activity_docx(&app, &t, session, &turn)
        .await
        .contains("設計理由"));

    // 「問 Manna」 about a part is told the same, and saving the part keeps the reason.
    let path = format!("/api/prep-sessions/{session}/turns/{}/plan", turn["id"]);
    let (s, answer) = app
        .post(
            &format!("{path}/ask"),
            Some(&t),
            json!({ "part": "review", "request": "請把複習改成兩分鐘的同桌討論。" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{answer}");
    let (class_text, _, _) = sent(&app, "prep_activity_part").await.remove(0);
    assert!(logged_chars(&class_text) > 100, "{class_text}");
    let (s, saved) = app
        .put(
            &path,
            Some(&t),
            json!({ "part": "review", "before": answer["before"], "after": answer["after"] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(saved["result"]["design_reason"], reason);
}

#[tokio::test]
async fn an_activity_without_a_profile_gives_no_reason() {
    let app = test_app!();
    let t = app.teacher("T-ACT-BLANK", "general").await;
    let (session, turn) = activity(&app, &t, "", "").await;
    let (class_text, _, _) = sent(&app, "prep_activity").await.remove(0);
    assert!(class_text.contains("不要自行猜測"), "{class_text}");
    assert!(!class_text.contains(PRINCIPLE), "{class_text}");
    assert!(turn["result"].get("design_reason").is_none(), "{turn}");
    assert!(!activity_docx(&app, &t, session, &turn)
        .await
        .contains("設計理由"));
}

#[tokio::test]
async fn an_activity_that_ends_without_speaking_is_asked_for_again() {
    let app = test_app!();
    let t = app.teacher("T-ACT-MUTE", "general").await;
    let (_, turn) = activity(&app, &t, "不愛開口", "FAKE_PREP_MUTE_ONCE").await;
    let calls = sent(&app, "prep_activity").await;
    assert_eq!(calls.len(), 2);
    assert!(
        calls[1].2.contains("最後兩個步驟要讓學生口頭分享"),
        "{}",
        calls[1].2
    );
    assert!(
        calls[1].2.contains("「不要求公開發表」拿掉了口說練習"),
        "{}",
        calls[1].2
    );
    let steps = turn["result"]["steps"].as_array().unwrap();
    assert!(steps[steps.len() - 2..]
        .iter()
        .any(|s| s["skills"].as_array().unwrap().contains(&json!("說"))));
}
