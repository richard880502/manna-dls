//! Single-field polishing previews and applies without touching the rest of the worksheet.
use crate::common;

use axum::http::StatusCode;
use manna_api::worksheet::{store, Block, Item};
use serde_json::json;

#[tokio::test]
async fn polish_previews_then_records_each_choice_against_the_worksheet() {
    let app = test_app!();
    let teacher = app.teacher("T-POLISH", "general").await;
    let other = app.teacher("T-POLISH-OTHER", "general").await;
    let class = app
        .create_class(
            &teacher,
            "Class A2",
            "A2 students need short classroom instructions.",
        )
        .await;
    let (status, created) = app
        .post(
            "/api/worksheets",
            Some(&teacher),
            json!({
                "class_id": class,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    let mut content = store::latest(&app.db, id).await.unwrap().content;
    let prompt = "1. Kindly write your answer: ____";
    content.blocks.push(Block {
        id: "b1".into(),
        instructions: "Kindly read this text.".into(),
        items: vec![Item {
            id: "i1".into(),
            prompt: prompt.into(),
            answer: "Never sent to the model".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let base = store::save(&app.db, id, &content, None, &store::VersionSource::edit())
        .await
        .unwrap();
    let path = format!("/api/worksheets/{id}/text-polish");
    let body =
        json!({"target":{"field":"prompt","block_id":"b1","item_id":"i1"},"original":prompt});
    assert_eq!(
        app.post(&path, Some(&other), body.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, preview) = app.post(&path, Some(&teacher), body).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["original"], prompt);
    assert_eq!(preview["suggestion"], "1. Please write your answer: ____");
    assert_eq!(
        store::latest(&app.db, id).await.unwrap().version_no,
        base.version_no
    );
    let apply = format!("{path}/{}/decision", preview["id"]);
    assert_eq!(
        app.post(
            &apply,
            Some(&teacher),
            json!({"choice":"revise","text":"2. Write your answer here."})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (status, adopted) = app
        .post(&apply, Some(&teacher), json!({"choice":"adopt"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{adopted}");
    assert_eq!(
        app.post(&apply, Some(&teacher), json!({"choice":"adopt"}))
            .await
            .1,
        adopted
    );
    let snapshot = store::latest(&app.db, id).await.unwrap();
    assert_eq!(snapshot.version_no, base.version_no + 1);
    let mut expected = content.clone();
    expected.blocks[0].items[0].prompt = "1. Please write your answer: ____".into();
    assert_eq!(snapshot.content, expected);
    let requested = json!({"target":{"field":"instructions","block_id":"b1"},"original":"Kindly read this text."});
    let (_, edit) = app.post(&path, Some(&teacher), requested.clone()).await;
    let (_, stale) = app.post(&path, Some(&teacher), requested).await;
    let edit_path = format!("{path}/{}/decision", edit["id"]);
    let edited = json!({"choice":"revise","text":"Read this text carefully."});
    assert_eq!(
        app.post(&edit_path, Some(&teacher), edited).await.0,
        StatusCode::OK
    );
    let stale_path = format!("{path}/{}/decision", stale["id"]);
    assert_eq!(
        app.post(&stale_path, Some(&teacher), json!({"choice":"adopt"}))
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        app.post(&stale_path, Some(&teacher), json!({"choice":"reject"}))
            .await
            .0,
        StatusCode::OK
    );
    let latest = store::latest(&app.db, id).await.unwrap();
    assert_eq!(latest.version_no, base.version_no + 2);
    assert_eq!(
        latest.content.blocks[0].instructions,
        "Read this text carefully."
    );
    let timeline: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT details FROM research.timeline WHERE worksheet_id=$1 AND label='worksheet_text_polish_decided' ORDER BY event_id",
    ).bind(id).fetch_all(&app.db).await.unwrap();
    assert_eq!(
        timeline
            .iter()
            .map(|v| v["decision"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["adopt", "revise", "reject"]
    );
    assert_eq!(timeline[1]["final_text"], "Read this text carefully.");
    assert_eq!(timeline[2]["final_text"], "Read this text carefully.");
    let prompts: Vec<String> = sqlx::query_scalar(
        "SELECT p.prompt::text FROM research_model_payloads p
         JOIN ai_interactions a ON a.id=p.interaction_id WHERE a.worksheet_id=$1 AND a.module='worksheet_text_polish'",
    ).bind(id).fetch_all(&app.db).await.unwrap();
    assert_eq!(prompts.len(), 3);
    assert!(prompts
        .iter()
        .all(|prompt| prompt.contains("A2 students need short classroom instructions.")));
    assert!(prompts
        .iter()
        .all(|prompt| !prompt.contains("Never sent to the model")));
}

#[tokio::test]
async fn goal_polish_keeps_the_other_goal_and_manually_edited_student_lines() {
    let app = test_app!();
    let teacher = app.teacher("T-POLISH-GOALS", "general").await;
    let (_, created) = app.post("/api/worksheets", Some(&teacher), json!({})).await;
    let id = created["id"].as_i64().unwrap();
    let worksheet = format!("/api/worksheets/{id}");
    let settings = json!({
        "settings": {
            "content_objective": "Kindly explain the main idea.",
            "language_objective": "Kindly give a reason.",
        }
    });
    assert!(app
        .put(&worksheet, Some(&teacher), settings)
        .await
        .0
        .is_success());
    let mut content = store::latest(&app.db, id).await.unwrap().content;
    assert_eq!(content.objectives.len(), 2);
    content.objectives[0].student_facing_en = "I can explain the main idea.".into();
    store::save(&app.db, id, &content, None, &store::VersionSource::edit())
        .await
        .unwrap();

    let polish = format!("{worksheet}/text-polish");
    let (status, preview) = app
        .post(
            &polish,
            Some(&teacher),
            json!({
                "target": {"field": "objective_setting", "kind": "content"},
                "original": "Kindly explain the main idea.",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let (status, _) = app
        .post(
            &format!("{polish}/{}/decision", preview["id"]),
            Some(&teacher),
            json!({"choice":"adopt"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, state) = app.get(&worksheet, Some(&teacher)).await;
    assert_eq!(
        state["settings"]["content_objective"],
        "Please explain the main idea."
    );
    assert_eq!(
        state["settings"]["language_objective"],
        "Kindly give a reason."
    );
    let latest = store::latest(&app.db, id).await.unwrap();
    assert_eq!(
        latest.content.objectives[0].text,
        "Please explain the main idea."
    );
    assert_eq!(
        latest.content.objectives[0].student_facing_en,
        "I can explain the main idea."
    );
    assert_eq!(latest.content.objectives[1], content.objectives[1]);

    let (status, preview) = app
        .post(
            &polish,
            Some(&teacher),
            json!({
                "target": {"field": "objective", "objective_id": "teacher-l1"},
                "original": "Kindly give a reason.",
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let (status, _) = app
        .post(
            &format!("{polish}/{}/decision", preview["id"]),
            Some(&teacher),
            json!({"choice":"adopt"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, state) = app.get(&worksheet, Some(&teacher)).await;
    assert_eq!(
        state["settings"]["language_objective"],
        "Kindly give a reason."
    );
    let latest = store::latest(&app.db, id).await.unwrap();
    assert_eq!(latest.content.objectives[1].text, "Kindly give a reason.");
    assert_eq!(
        latest.content.objectives[1].student_facing_en,
        "Please give a reason."
    );
}
#[tokio::test]
async fn choice_suggestions_keep_manual_slots_and_only_preview() {
    let app = test_app!();
    let teacher = app.teacher("T-CHOICE", "general").await;
    let other = app.teacher("T-CHOICE-OTHER", "general").await;
    let class = app
        .create_class(
            &teacher,
            "Class A2",
            "A2 students need short classroom instructions.",
        )
        .await;
    let (status, created) = app
        .post(
            "/api/worksheets",
            Some(&teacher),
            json!({
                "class_id": class,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_i64().unwrap();
    let mut content = store::latest(&app.db, id).await.unwrap().content;
    let prompt = "1. Kindly write your answer: ____";
    content.blocks.push(Block {
        id: "b1".into(),
        instructions: "Kindly read this text.".into(),
        items: vec![Item {
            id: "i1".into(),
            prompt: prompt.into(),
            answer_format: Some(manna_api::worksheet::AnswerFormat::Choice),
            options: vec![String::new(), "To share a plan".into()],
            ..Default::default()
        }],
        ..Default::default()
    });
    store::save(&app.db, id, &content, None, &store::VersionSource::edit())
        .await
        .unwrap();

    let path = format!("/api/worksheets/{id}/choice-suggestions");
    let mut body = json!({"block_id":"b1","item_id":"i1","prompt":prompt});
    assert_eq!(
        app.post(&path, Some(&other), body.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, r) = app.post(&path, Some(&teacher), body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["options"][1], "To share a plan");
    assert_eq!(r["options"].as_array().unwrap().len(), 4);
    assert!(r["options"].as_array().unwrap().contains(&r["answer"]));
    assert_eq!(store::latest(&app.db, id).await.unwrap().content, content);
    body["prompt"] = json!("changed");
    assert_eq!(
        app.post(&path, Some(&teacher), body).await.0,
        StatusCode::CONFLICT
    );
}
