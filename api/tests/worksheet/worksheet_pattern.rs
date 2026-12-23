//! 句型學習單 (#642) with the fake provider: one pattern and its confirmed rule in, a worksheet
//! with fixed steps out. With 自己找規則 nothing the students read before the last page says it.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use common::fixtures::passage;
use common::{err_message, TestApp};

const PATTERN: &str = "more + noun + than";
const FORM: &str = "more + noun + than + clause";
const TEXTBOOK: &str = "I read more books than my brother does.";
/// The article's sentence with 「more … than」.
const ARTICLE: &str = "Today the stand holds more umbrellas than it did at the start.";

fn ask(approach: &str) -> Value {
    json!({
        "pattern": PATTERN,
        "examples": [TEXTBOOK],
        "form": FORM,
        "meaning": "a bigger number of one thing",
        "function": "compare two amounts",
        "approach": approach,
    })
}

async fn start(app: &TestApp, t: &str, options: Value, request: &str) -> (StatusCode, Value) {
    app.post(
        "/api/prep-sessions",
        Some(t),
        json!({
            "kind": "pattern",
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "options": options,
            "request": request,
        }),
    )
    .await
}

/// The worksheet a new conversation made.
async fn made(app: &TestApp, t: &str, approach: &str, request: &str) -> Value {
    let (s, v) = start(app, t, json!({ "pattern": ask(approach) }), request).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = app.wait_session(t, v["id"].as_i64().unwrap()).await;
    let turn = session["turns"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(turn["kind"], "pattern");
    assert_eq!(turn["status"], "done", "{turn}");
    app.wait_worksheet(t, turn["worksheet"]["id"].as_i64().unwrap())
        .await
}

async fn sheet(app: &TestApp, t: &str, id: i64, level: &str, audience: &str) -> Value {
    let (s, v) = app
        .get(
            &format!("/api/worksheets/{id}/sheet?level={level}&audience={audience}"),
            Some(t),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn block<'a>(state: &'a Value, step: &str) -> &'a Value {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["pattern_step"] == step)
        .unwrap_or_else(|| panic!("no {step} block"))
}

fn steps(state: &Value) -> Vec<&str> {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["pattern_step"].as_str().unwrap())
        .collect()
}

/// Every text of a part of the student sheet.
fn texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
        Value::Object(o) => o
            .iter()
            // Names the program uses, not text on paper.
            .filter(|(k, _)| !["answer_format", "kind", "id"].contains(&k.as_str()))
            .for_each(|(_, x)| texts(x, out)),
        _ => {}
    }
}

/// Nothing of `part` says the pattern, its form, a name of it or grammar notation.
fn assert_hidden(part: &Value) {
    let mut all = Vec::new();
    texts(part, &mut all);
    for t in &all {
        let t = t.to_lowercase();
        for leak in [PATTERN, FORM, "sample structure", "s + v", " + ", "句型"] {
            assert!(!t.contains(leak), "{leak}: {t}");
        }
    }
}

async fn regenerate(app: &TestApp, t: &str, id: i64, state: &Value, step: &str) -> Value {
    let block_id = block(state, step)["id"].as_str().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/regenerate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(t, id).await
}

async fn calls(app: &TestApp, id: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_interactions WHERE worksheet_id = $1 AND module = 'pattern_sheet'",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap()
}

async fn assert_exports(app: &TestApp, t: &str, id: i64) {
    let auth = format!("Bearer {t}");
    for format in ["docx", "pdf"] {
        for audience in ["student", "teacher"] {
            let r = app
                .send_raw(
                    Method::GET,
                    &format!(
                        "/api/worksheets/{id}/export?format={format}&level=standard&audience={audience}"
                    ),
                    &[("authorization", auth.as_str())],
                    Vec::new(),
                )
                .await;
            assert_eq!(r.status, StatusCode::OK, "{format} {audience}");
            assert!(r.body.len() > 1000);
        }
    }
}

#[tokio::test]
async fn the_students_find_the_rule_and_it_prints_last() {
    let app = test_app!();
    let t = app.teacher("T-PAT-1", "general").await;
    let state = made(&app, &t, "discover", "").await;
    let id = state["id"].as_i64().unwrap();

    assert_eq!(state["settings"]["output"], "pattern");
    assert_eq!(state["title"], "The Umbrella Stand: Sentence Pattern");
    assert_eq!(state["filename"], "The Umbrella Stand 句型學習單");
    assert_eq!(
        state["content"]["chosen"]["settings"]["pattern"],
        ask("discover")
    );
    assert_eq!(
        steps(&state),
        ["read", "look", "find", "check", "practice", "use", "share", "rule"]
    );
    let titles: Vec<&str> = state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles[0], "Part A · Read the Sentences");
    assert_eq!(titles[4], "Part E · Compare and Practice");
    assert_eq!(titles[7], "The Rule");

    // Textbook, article, then Manna's own, each marked; the sentence without the words is out.
    let examples = state["content"]["chosen"]["pattern_memo"]["examples"]
        .as_array()
        .unwrap();
    let sources: Vec<&str> = examples
        .iter()
        .map(|e| e["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["textbook", "article", "ai", "ai", "ai"]);
    assert_eq!(examples[1]["text"], ARTICLE);
    let look = block(&state, "look")["scaffolds"][0]["content"]
        .as_str()
        .unwrap();
    assert!(
        look.starts_with(&format!("1. {TEXTBOOK}\n2. {ARTICLE}\n3. ")),
        "{look}"
    );
    assert!(look.contains("（AI 編寫）"), "{look}");
    assert!(look.contains("\nDifferent: "), "{look}");
    let read = block(&state, "read")["items"][0]["prompt"]
        .as_str()
        .unwrap();
    assert!(
        read.contains(ARTICLE) && read.contains("(Paragraph 4)"),
        "{read}"
    );
    assert_eq!(block(&state, "find")["items"].as_array().unwrap().len(), 4);
    assert_eq!(block(&state, "check")["items"].as_array().unwrap().len(), 3);

    let student = sheet(&app, &t, id, "standard", "student").await;
    assert_eq!(student["objectives"], json!([]));
    assert_eq!(student["blocks"].as_array().unwrap().len(), 7);
    assert_eq!(student["last_page"]["title"], "The Rule");
    assert_eq!(student["last_page"]["label"], "");
    assert!(student["last_page"].to_string().contains(FORM));
    assert_hidden(&student["blocks"]);
    assert_hidden(&student["title"]);
    assert_hidden(&student["end_words"]);
    let filename = state["filename"].as_str().unwrap().to_lowercase();
    assert!(
        !filename.contains("more") && !filename.contains(" + "),
        "{filename}"
    );
    assert!(student["blocks"][4]["instructions"]
        .as_str()
        .unwrap()
        .starts_with("Turn to the last page."));
    for b in student["blocks"].as_array().unwrap() {
        for i in b["items"].as_array().unwrap() {
            assert!(i.get("answer").is_none_or(Value::is_null), "{i}");
        }
    }
    let teacher = sheet(&app, &t, id, "standard", "teacher").await;
    assert_eq!(
        teacher["objectives"],
        json!([format!("I can use \"{FORM}\" to compare two amounts.")])
    );

    assert_eq!(calls(&app, id).await, 1);

    // The editor's save keeps the steps, and the rule prints last wherever it is moved.
    let mut content = state["content"].clone();
    let blocks = content["blocks"].as_array_mut().unwrap();
    let rule = blocks.pop().unwrap();
    blocks.insert(0, rule);
    let (s, saved) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": content }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(steps(&saved)[0], "rule");
    let moved = sheet(&app, &t, id, "standard", "student").await;
    assert_eq!(moved["blocks"], student["blocks"]);
    assert_eq!(moved["last_page"], student["last_page"]);
    assert_exports(&app, &t, id).await;
}

#[tokio::test]
async fn the_rule_can_come_first() {
    let app = test_app!();
    let t = app.teacher("T-PAT-2", "general").await;
    let state = made(&app, &t, "rule_first", "").await;
    let id = state["id"].as_i64().unwrap();
    assert_eq!(
        steps(&state),
        ["read", "rule", "check", "practice", "use", "share"]
    );
    assert_eq!(block(&state, "rule")["title"], "Part B · The Rule");
    assert_eq!(block(&state, "practice")["title"], "Part D · Practice");
    assert!(!block(&state, "practice")["instructions"]
        .as_str()
        .unwrap()
        .contains("last page"));
    let student = sheet(&app, &t, id, "standard", "student").await;
    assert!(student.get("last_page").is_none(), "{student}");
    assert!(student["blocks"][1].to_string().contains(FORM));
    assert_eq!(student["objectives"].as_array().unwrap().len(), 1);
    assert_exports(&app, &t, id).await;
}

#[tokio::test]
async fn what_would_tell_the_rule_is_taken_out() {
    let app = test_app!();
    let t = app.teacher("T-PAT-3", "general").await;
    let state = made(&app, &t, "discover", "FAKE_PATTERN_LEAK").await;
    let id = state["id"].as_i64().unwrap();
    // The check failed, so the call was made again.
    assert_eq!(calls(&app, id).await, 2);
    assert_eq!(
        block(&state, "find")["items"][0]["prompt"],
        "Which words do you see in every sentence?"
    );
    assert_eq!(block(&state, "check")["items"].as_array().unwrap().len(), 2);
    assert_hidden(&sheet(&app, &t, id, "standard", "student").await["blocks"]);
}

#[tokio::test]
async fn a_failing_model_still_leaves_a_sheet_and_keeps_old_blocks() {
    let app = test_app!();
    let t = app.teacher("T-PAT-4", "general").await;
    let state = made(&app, &t, "discover", "FAKE_PATTERN_FAIL").await;
    let id = state["id"].as_i64().unwrap();
    let notices = state["content"]["notices"].to_string();
    assert!(notices.contains("沒有產生成功"), "{notices}");
    assert!(
        notices.contains("檢查理解題、練習題、應用任務"),
        "{notices}"
    );
    // Three fixed questions and the table: none about a contrast the sheet does not have.
    let find = block(&state, "find");
    assert_eq!(find["items"].as_array().unwrap().len(), 4);
    assert!(!find.to_string().contains("last sentence"), "{find}");
    let student = sheet(&app, &t, id, "standard", "student").await;
    // Read, look, find, the line that turns to the rule, and sharing.
    assert_eq!(student["blocks"].as_array().unwrap().len(), 5, "{student}");
    assert!(student["last_page"].is_object());
    assert_hidden(&student["blocks"]);

    let next = regenerate(&app, &t, id, &state, "check").await;
    assert_eq!(next["version_no"], state["version_no"]);
    let step = next["progress"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "pattern")
        .unwrap();
    assert_eq!(step["status"], "failed", "{step}");
    assert!(step.to_string().contains("原本的內容沒有改"), "{step}");
}

#[tokio::test]
async fn each_step_can_be_made_again_from_what_the_sheet_was_made_with() {
    let app = test_app!();
    let t = app.teacher("T-PAT-5", "general").await;
    let state = made(&app, &t, "discover", "").await;
    let id = state["id"].as_i64().unwrap();
    // New settings wait for a whole generation.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "pattern": {
                "pattern": "too + adj. + to", "approach": "rule_first",
            } } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let mut last = state.clone();
    let mut expected = 1;
    let first_contrast = "Today we only see picture 1.";
    assert!(block(&state, "rule").to_string().contains(first_contrast));
    for (step, called) in [
        ("read", 0),
        ("look", 1),
        ("find", 1),
        ("check", 1),
        ("practice", 1),
        ("use", 1),
        ("share", 0),
        ("rule", 0),
    ] {
        let old = block(&last, step).clone();
        let next = regenerate(&app, &t, id, &last, step).await;
        expected += called;
        assert_eq!(calls(&app, id).await, expected, "{step}");
        assert_eq!(
            next["version_no"],
            last["version_no"].as_i64().unwrap() + 1,
            "{step}"
        );
        assert_eq!(block(&next, step)["id"], old["id"]);
        assert_eq!(block(&next, step)["title"], old["title"]);
        assert_eq!(steps(&next), steps(&state), "{step}");
        last = next;
    }
    // The new sentences of 「Look Closely」 are the sheet's examples now.
    let look = block(&last, "look")["scaffolds"][0]["content"].to_string();
    assert!(look.contains("of try 3"), "{look}");
    let memo = last["content"]["chosen"]["pattern_memo"]["examples"].to_string();
    assert!(memo.contains("of try 3"), "{memo}");
    // The rule's page gives the contrast that 「Look Closely」 now shows.
    let contrast = last["content"]["chosen"]["pattern_memo"]["contrast"]
        .as_str()
        .unwrap();
    assert_ne!(contrast, first_contrast);
    assert!(look.contains(contrast), "{look}");
    let rule = block(&last, "rule").to_string();
    assert!(rule.contains(FORM));
    assert!(rule.contains(contrast), "{rule}");
    assert_hidden(&sheet(&app, &t, id, "standard", "student").await["blocks"]);
}

#[tokio::test]
async fn a_differentiated_sheet_changes_only_the_practice_and_the_tasks() {
    let app = test_app!();
    let t = app.teacher("T-PAT-6", "general").await;
    let state = made(&app, &t, "discover", "").await;
    let id = state["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/differentiate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let next = app.wait_worksheet(&t, id).await;
    assert_eq!(
        next["content"]["levels"],
        json!(["basic", "standard", "advanced"])
    );
    for step in ["read", "find", "check", "share"] {
        for item in block(&next, step)["items"].as_array().unwrap() {
            assert!(item.get("tiers").is_none_or(|t| t == &json!([])), "{item}");
        }
    }
    // What was sent: the answers that came back are for the practice and the tasks alone.
    let sent: Vec<Value> = sqlx::query_scalar(
        "SELECT output FROM ai_interactions
          WHERE worksheet_id = $1 AND module = 'worksheet_differentiate'",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    let asked: std::collections::BTreeSet<String> = sent
        .iter()
        .flat_map(|o| o["items"].as_array().unwrap())
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    let practised: std::collections::BTreeSet<String> = ["practice", "use"]
        .into_iter()
        .flat_map(|step| block(&next, step)["items"].as_array().unwrap())
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(asked, practised);
    let mut sheets = Vec::new();
    for level in ["basic", "standard", "advanced"] {
        let student = sheet(&app, &t, id, level, "student").await;
        assert_hidden(&Value::Array(
            student["blocks"].as_array().unwrap()[..4].to_vec(),
        ));
        assert_eq!(student["last_page"]["title"], "The Rule");
        sheets.push(student);
    }
    for at in [0, 1, 2, 3, 6] {
        assert_eq!(sheets[0]["blocks"][at], sheets[1]["blocks"][at], "{at}");
        assert_eq!(sheets[2]["blocks"][at], sheets[1]["blocks"][at], "{at}");
    }
    assert_eq!(sheets[0]["last_page"], sheets[1]["last_page"]);
    assert_ne!(sheets[0]["blocks"][4], sheets[1]["blocks"][4]);
}

#[tokio::test]
async fn the_pattern_and_its_rule_are_needed_to_generate() {
    let app = test_app!();
    let t = app.teacher("T-PAT-7", "general").await;
    let (s, v) = start(&app, &t, json!({}), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "請先填這次要教的句型。");
    let (s, v) = start(&app, &t, json!({ "pattern": { "pattern": PATTERN } }), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "請先確認句型的形式、意思和用法。");
    let long = "a".repeat(121);
    let (s, v) = start(&app, &t, json!({ "pattern": { "pattern": long } }), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "句型最多 120 個字元。");

    // Chosen on the settings page: saved while incomplete, refused when generated.
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(&t),
            json!({
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "settings": { "output": "pattern", "pattern": { "pattern": "  so  that " } },
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["settings"]["pattern"]["pattern"], "so that");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), "請先確認句型的形式、意思和用法。");
}

#[tokio::test]
async fn manna_suggests_patterns_and_writes_the_rule() {
    let app = test_app!();
    let t = app.teacher("T-PAT-8", "general").await;
    let post = |path: &'static str, body: Value| {
        let (app, t) = (&app, t.as_str());
        async move { app.post(path, Some(t), body).await }
    };
    let material = json!({ "title": "The Umbrella Stand", "text": passage("") });

    let (s, v) = post("/api/pattern-suggestions", json!({ "material": material })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "shown");
    let patterns = v["patterns"].as_array().unwrap();
    // The one whose sentence the text does not have is gone.
    assert_eq!(patterns.len(), 2, "{v}");
    for p in patterns {
        let sentence = p["sentences"][0].as_str().unwrap();
        assert!(passage("").contains(sentence), "{sentence}");
    }

    let (s, v) = post(
        "/api/pattern-rule",
        json!({ "material": material, "pattern": PATTERN, "examples": [] }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "shown", "{v}");
    assert_eq!(v["article_sentences"], json!([ARTICLE]));
    assert_eq!(v["in_article"], true);
    assert_eq!(v["message"], Value::Null);
    for field in ["form", "meaning", "function"] {
        assert!(!v[field].as_str().unwrap().is_empty(), "{v}");
    }

    let absent = json!({ "material": material, "pattern": "not only … but also …" });
    let (_, v) = post("/api/pattern-rule", absent.clone()).await;
    assert_eq!(v["in_article"], false, "{v}");
    assert_eq!(
        v["message"],
        "這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。"
    );
    let mut with_textbook = absent;
    with_textbook["examples"] = json!(["He is not only kind but also wise."]);
    let (_, v) = post("/api/pattern-rule", with_textbook).await;
    assert_eq!(
        v["message"],
        "這篇文章裡沒有這個句型，會改用你貼的課本例句。"
    );

    let (_, v) = post(
        "/api/pattern-rule",
        json!({ "material": { "text": passage("FAKE_ERROR") }, "pattern": PATTERN }),
    )
    .await;
    assert_eq!(v["status"], "error", "{v}");
    assert_eq!(v["form"], "");

    let (s, v) = post("/api/pattern-rule", json!({ "material": material })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "請先填這次要教的句型。");
    let (s, v) = post("/api/pattern-suggestions", json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        err_message(&v),
        "挑句型需要教材：請上傳檔案、從教材庫選，或貼上課文。"
    );
}

#[tokio::test]
async fn manna_may_not_tell_the_rule_when_changing_the_sheet() {
    let app = test_app!();
    let t = app.teacher("T-PAT-9", "general").await;
    // The same change on both kinds: refused only where the students find the rule.
    for (approach, refused) in [("discover", true), ("rule_first", false)] {
        let state = made(&app, &t, approach, "").await;
        let id = state["id"].as_i64().unwrap();
        let session = state["prep_session_id"].as_i64().unwrap();
        let (s, v) = app
            .post(
                &format!("/api/prep-sessions/{session}/turns"),
                Some(&t),
                json!({ "kind": "chat", "request": "第一題改一下 FAKE_CHAT_TELL" }),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        let done = app.wait_session(&t, session).await;
        let turn = done["turns"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(turn["status"], "done", "{turn}");
        let (_, after) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
        let told = block(&after, "read").to_string().contains("S + V");
        assert_eq!(told, !refused, "{approach}");
        if refused {
            assert_eq!(after["version_no"], state["version_no"]);
            let said = turn["result"].to_string();
            assert!(said.contains("這樣改會先告訴學生句型"), "{said}");
        }
    }
}
