//! Class memories in lesson planning (#721, third stage): 「這次不要用」 holds for the whole
//! conversation and the worksheets made in it, the prompts are byte-identical while the switch is
//! off, and a slow or failing embedder only costs the similarity order.
use crate::common;
use std::sync::Arc;
use std::time::Duration;

use axum::{http::StatusCode, routing::post, Json, Router};
use common::fixtures::{last_turn, passage};
use manna_api::embedding::{fake_embedding, Embedder, EmbeddingConfig, EmbeddingProviderKind};
use manna_api::memory::class_prep::{lookup, render};
use manna_api::memory::class_relevance::{Part, Step};
use serde_json::{json, Value};

const STATEMENT: &str = "活動選擇題每題採用 7 個選項";
/// Asks about the very thing the memory is about: a chat still gets none.
const CHAT: &str = "選擇題每題要放幾個選項？ FAKE_CHAT_ASK";

async fn switches(app: &common::TestApp, body: Value) {
    let pi = app.pi_token().await;
    let (s, v) = app.put("/api/admin/memory-settings", Some(&pi), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn remember(app: &common::TestApp, t: i64, c: i64, m: i64, setting: &str, text: &str) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO class_memory(teacher_id,class_id,material_id,setting,statement,occurred_at,confirmed_at)
         VALUES($1,$2,$3,$4,$5,now(),clock_timestamp()) RETURNING id",
    )
    .bind(t)
    .bind(c)
    .bind(m)
    .bind(setting)
    .bind(text)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO class_memory_scope(memory_id,teacher_id,class_id,setting,material_id)
         VALUES($1,$2,$3,$4,$5)",
    )
    .bind(id)
    .bind(t)
    .bind(c)
    .bind(setting)
    .bind(m)
    .execute(&app.db)
    .await
    .unwrap();
    id
}

async fn session(app: &common::TestApp, token: &str, class: i64, material: i64) -> i64 {
    let v = app
        .create_prep_session(
            token,
            json!({"kind":"chat","request":CHAT,"class_id":class,"material_id":material}),
        )
        .await;
    let id = v["id"].as_i64().unwrap();
    assert_eq!(
        last_turn(&app.wait_session(token, id).await)["status"],
        "done"
    );
    id
}

/// Sends a turn and returns it, finished.
async fn turn(app: &common::TestApp, token: &str, session: i64, kind: &str) -> Value {
    let request = match kind {
        "chat" => CHAT,
        "activity" => "請設計一個有選擇題的活動，每題要有選項",
        _ => "請設計給這個班的內容",
    };
    let done = app
        .add_turn(token, session, json!({"kind":kind,"request":request}))
        .await;
    let turn = last_turn(&done);
    assert_eq!(turn["status"], "done", "{turn}");
    turn
}

/// The system and user text of the last call of `module`, as the model got it (the material is
/// shown by its length).
async fn sent(app: &common::TestApp, module: &str) -> String {
    let v: Value = sqlx::query_scalar(
        "SELECT input_snapshot->'prompt' FROM ai_interactions WHERE module=$1 ORDER BY id DESC LIMIT 1",
    )
    .bind(module)
    .fetch_one(&app.db)
    .await
    .unwrap();
    format!(
        "{}\n{}",
        v["system"].as_str().unwrap(),
        v["user"].as_str().unwrap()
    )
}

/// `prompt` without the memory block. A template's 「。」 after the class text is dropped when that
/// text already ends with one, so taking the block out can leave two.
fn without(prompt: &str, block: &str) -> String {
    prompt.replace(block, "").replace("。。", "。")
}

/// Makes a worksheet in `session`: its id and every prompt that was given the class.
async fn worksheet(app: &common::TestApp, token: &str, session: i64) -> (i64, Vec<String>) {
    let turn = turn(app, token, session, "worksheet").await;
    let id = turn["worksheet"]["id"].as_i64().unwrap();
    app.wait_worksheet(token, id).await;
    (id, worksheet_prompts(app, id).await)
}

async fn worksheet_prompts(app: &common::TestApp, id: i64) -> Vec<String> {
    let mut prompts: Vec<String> = sqlx::query_scalar(
        "SELECT module || E'\\n' || (input_snapshot->'prompt'->>'system') || E'\\n' || (input_snapshot->'prompt'->>'user')
           FROM ai_interactions WHERE worksheet_id=$1 AND input_snapshot->'inputs' ? 'class_profile'",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    prompts.sort();
    assert!(!prompts.is_empty());
    prompts
}

/// The last lookup of one step; it is recorded in the background.
async fn event(app: &common::TestApp, target: &str, step: &str, after: i64) -> (i64, Value) {
    for _ in 0..100 {
        let row: Option<(i64, Value)> = sqlx::query_as(
            "SELECT id,details FROM class_memory_events WHERE action='retrieve' AND id>$3
             AND details->>'target'=$1 AND details->>'step'=$2 ORDER BY id DESC LIMIT 1",
        )
        .bind(target)
        .bind(step)
        .bind(after)
        .fetch_optional(&app.db)
        .await
        .unwrap();
        if let Some(row) = row {
            return row;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no {step} lookup for {target}");
}

#[tokio::test]
async fn an_exclusion_lasts_for_the_preparation_and_off_changes_no_prompt() {
    let app = test_app!();
    let (token, t) = app.teacher_with_id("T-PREP-SKIP", "general").await;
    let class = app.create_class(&token, "高一仁", "不愛開口").await;
    let material = app
        .paste_id(&token, "The Umbrella Stand", &passage(""))
        .await;

    // What each step sends when nothing about class memory exists.
    let prep = session(&app, &token, class, material).await;
    let chat = sent(&app, "prep_chat").await;
    turn(&app, &token, prep, "activity").await;
    let activity = sent(&app, "prep_activity").await;
    let plain = session(&app, &token, class, material).await;
    let (_, sheet) = worksheet(&app, &token, plain).await;

    // A confirmed memory, every switch on but the one of this stage: not one byte differs.
    let id = remember(&app, t, class, material, "activity_options", STATEMENT).await;
    switches(&app, json!({"enabled":true,"class_memory":true})).await;
    turn(&app, &token, prep, "chat").await;
    assert_eq!(sent(&app, "prep_chat").await, chat);
    turn(&app, &token, prep, "activity").await;
    assert_eq!(sent(&app, "prep_activity").await, activity);
    let off = session(&app, &token, class, material).await;
    assert_eq!(worksheet(&app, &token, off).await.1, sheet);

    // On: a chat and an activity get nothing, whatever they ask about, byte for byte what is sent
    // while the switch is off. The event says the rule left the memory out.
    switches(&app, json!({"enabled":true,"class_memory_prep":true})).await;
    let target = format!("prep-{prep}");
    for (kind, module, before) in [
        ("chat", "prep_chat", &chat),
        ("activity", "prep_activity", &activity),
    ] {
        turn(&app, &token, prep, kind).await;
        assert_eq!(&sent(&app, module).await, before);
        let (_, details) = event(&app, &target, kind, 0).await;
        assert_eq!(details["status"], "not_relevant", "{details}");
        assert_eq!(details["found"], json!([id]), "{details}");
        assert_eq!(details["not_relevant"], json!([id]), "{details}");
        assert_eq!(details["removed"], json!([]), "{details}");
        assert_eq!(details["used"], json!([]), "{details}");
    }

    // A worksheet gets the same prompts with the block added, and nothing else.
    let block = render(&[(id, STATEMENT.to_string())]);
    let (made, prompts) = worksheet(&app, &token, off).await;
    assert!(prompts.iter().any(|p| p.contains(&block)), "{prompts:?}");
    let other = session(&app, &token, class, material).await;
    let (sheet_id, prompts) = worksheet(&app, &token, other).await;
    assert_ne!(made, sheet_id);
    assert!(prompts.iter().any(|p| p.contains(&block)), "{prompts:?}");
    let stripped: Vec<String> = prompts.iter().map(|p| without(p, &block)).collect();
    assert_eq!(stripped, sheet);

    // 「這次不要用」 on the worksheet, pressed twice: the second press is no error.
    let target = format!("sheet-{sheet_id}");
    let (seen, details) = event(&app, &target, "worksheet", 0).await;
    assert_eq!(details["status"], "selected", "{details}");
    let path = format!("/api/classes/{class}/memory/{target}");
    let (_, sources) = app.get(&path, Some(&token)).await;
    assert_eq!(sources[0]["skip"], false, "{sources}");
    for _ in 0..2 {
        let (s, v) = app.post(&path, Some(&token), json!({"id":id})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (_, sources) = app.get(&path, Some(&token)).await;
    assert_eq!(sources[0]["skip"], true, "{sources}");

    // It holds for the conversation the worksheet belongs to: a chat message, an activity, then
    // another worksheet. The events show it was found and left out, not that the lookup failed.
    let left_out = |details: &Value| {
        assert_eq!(details["status"], "no_match", "{details}");
        assert_eq!(details["found"], json!([id]), "{details}");
        assert_eq!(details["removed"], json!([id]), "{details}");
    };
    let target = format!("prep-{other}");
    for kind in ["chat", "activity"] {
        turn(&app, &token, other, kind).await;
        left_out(&event(&app, &target, kind, seen).await.1);
    }
    let (made, prompts) = worksheet(&app, &token, other).await;
    assert!(
        prompts.iter().all(|p| !p.contains(STATEMENT)),
        "{prompts:?}"
    );
    let target = format!("sheet-{made}");
    left_out(&event(&app, &target, "worksheet", seen).await.1);

    // Another preparation for the same class still uses it.
    let (_, prompts) = worksheet(&app, &token, prep).await;
    assert!(prompts.iter().any(|p| p.contains(&block)), "{prompts:?}");
}

/// A 句型學習單 always has four options, so it gets the class's other memories but no option count.
#[tokio::test]
async fn a_pattern_sheet_gets_no_option_count() {
    let app = test_app!();
    let (token, t) = app.teacher_with_id("T-PREP-PATTERN", "general").await;
    let class = app.create_class(&token, "高一仁", "").await;
    let material = app
        .paste_id(&token, "The Umbrella Stand", &passage(""))
        .await;
    switches(
        &app,
        json!({"enabled":true,"class_memory":true,"class_memory_prep":true}),
    )
    .await;
    let options = remember(&app, t, class, material, "activity_options", STATEMENT).await;
    let text = "活動區塊共 6 題";
    let items = remember(&app, t, class, material, "activity", text).await;
    let made = app
        .create_prep_session(
            &token,
            json!({"kind":"pattern","class_id":class,"material_id":material,"options":{"pattern":{
                "pattern":"found that","form":"found that + clause","meaning":"learned a fact",
                "function":"report what someone learned","approach":"rule_first"}}}),
        )
        .await;
    let turn = last_turn(&app.wait_session(&token, made["id"].as_i64().unwrap()).await);
    assert_eq!(turn["status"], "done", "{turn}");
    let id = turn["worksheet"]["id"].as_i64().unwrap();
    app.wait_worksheet(&token, id).await;
    let (_, details) = event(&app, &format!("sheet-{id}"), "worksheet", 0).await;
    assert_eq!(details["used"], json!([items]), "{details}");
    assert_eq!(details["not_relevant"], json!([options]), "{details}");
}

fn provider(base_url: String) -> Arc<Embedder> {
    Arc::new(Embedder::new(EmbeddingConfig {
        provider: EmbeddingProviderKind::OpenAiCompatible,
        base_url: Some(base_url),
        model: "test-model".into(),
        dims: 16,
        ..EmbeddingConfig::disabled()
    }))
}

#[tokio::test]
async fn without_a_query_vector_the_newest_memories_come_first() {
    let app = test_app!();
    let (token, t) = app.teacher_with_id("T-PREP-VECTOR", "general").await;
    let class = app.create_class(&token, "高一仁", "").await;
    let material = app
        .paste_id(&token, "The Umbrella Stand", &passage(""))
        .await;
    switches(
        &app,
        json!({"enabled":true,"class_memory":true,"class_memory_prep":true}),
    )
    .await;
    let (close, newest) = ("活動選擇題每題採用 3 個選項", "暖身選擇題每題採用 5 個選項");
    for (setting, text) in [("activity_options", close), ("warmup_options", newest)] {
        let id = remember(&app, t, class, material, setting, text).await;
        sqlx::query("UPDATE class_memory SET embedding=$2::vector,model='test-model' WHERE id=$1")
            .bind(id)
            .bind(manna_api::embedding::vector_literal(&fake_embedding(
                text, 16,
            )))
            .execute(&app.db)
            .await
            .unwrap();
    }
    let stub = Router::new()
        .route(
            "/ok/embeddings",
            post(|| async {
                Json(json!({"data":[{"index":0,"embedding":fake_embedding(close, 16)}]}))
            }),
        )
        .route(
            "/broken/embeddings",
            post(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        )
        .route(
            "/slow/embeddings",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                StatusCode::OK
            }),
        );
    let (url, _server) = common::stub::serve(stub).await;
    for (kind, ranking, order) in [
        ("ok", "vector", [close, newest]),
        ("broken", "recent_fallback", [newest, close]),
        ("slow", "recent_fallback", [newest, close]),
    ] {
        let mut state = app.state.clone();
        state.embedder = provider(format!("{url}/{kind}"));
        let target = format!("prep-{kind}");
        let text = lookup(
            &state,
            t,
            Some(class),
            Some(material),
            "設計選擇題",
            target.clone(),
            Step::Worksheet(&[Part::Warmup, Part::Activity]),
        )
        .await
        .text;
        let (_, details) = event(&app, &target, "worksheet", 0).await;
        assert_eq!(details["ranking"], ranking, "{details}");
        assert_eq!(details["status"], "selected", "{details}");
        assert!(details["ms"].as_u64().unwrap() <= 550, "{details}");
        let at = order.map(|s| text.find(s).expect("both memories are used"));
        assert!(at[0] < at[1], "{kind}: {text}");
    }
}
