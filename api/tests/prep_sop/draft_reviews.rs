//! Teacher draft → SIOP evidence and decisions → manual revision → recheck → worksheet.

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

const ROOT: &str = "/api/draft-reviews";

async fn create(app: &common::TestApp, token: &str, unit: i64, marker: &str) -> String {
    let (status, data) = app.post(ROOT, Some(token), json!({
        "unit_id": unit,
        "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop.\n\nHer neighbors left more umbrellas." },
        "draft": { "title": "Umbrella worksheet", "text": format!("Content objective\nStudents explain why the neighbors helped.\n\nRead the story. {marker}") },
    })).await;
    assert_eq!(status, StatusCode::CREATED, "{data}");
    format!("{ROOT}/{}", data["id"])
}

async fn start(app: &common::TestApp, token: &str, path: &str, version: i32) -> i64 {
    let (status, data) = app
        .post(
            &format!("{path}/checks"),
            Some(token),
            json!({ "version_no": version }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{data}");
    data["id"].as_i64().unwrap()
}

async fn settled(app: &common::TestApp, token: &str, path: &str) -> Value {
    app.poll_until(
        path,
        token,
        |v| v["check"]["status"] != "running",
        "draft review",
    )
    .await
}

fn item<'a>(check: &'a Value, id: &str) -> &'a Value {
    check["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["id"] == id)
        .unwrap()
}

#[tokio::test]
async fn a_teacher_can_review_record_decisions_edit_recheck_and_convert() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-1", "general").await;
    let another = app.teacher("T-DRAFT-2", "general").await;
    let unit = app.create_unit(&teacher, "Unit without CoRe").await;
    let path = create(&app, &teacher, unit, "[[draft-rewrite-once]]").await;
    assert_eq!(
        app.get(&path, Some(&another)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(app.get(ROOT, Some(&another)).await.1, json!([]));
    // Not converted yet: the list says so.
    let (_, listed) = app.get(ROOT, Some(&teacher)).await;
    assert_eq!(listed[0]["worksheet_id"], Value::Null, "{listed}");
    let first = start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    let checked = &detail["check"];
    assert_eq!(checked["status"], "done", "{detail}");
    assert_eq!(checked["core_used"], false);
    assert_eq!(checked["items"].as_array().unwrap().len(), 22);
    assert_eq!(item(checked, "1-2")["rating"], "partial");
    assert_eq!(
        item(checked, "1-2")["evidence"],
        json!([
            { "block": "A", "line": 1, "page": null, "quote": "Content objective" }
        ])
    );
    assert_eq!(item(checked, "3")["rating"], "met");
    assert_eq!(item(checked, "5")["rating"], "not_seen");
    assert_eq!(item(checked, "5")["evidence"], json!([]));
    // Where to make the change, apart from the evidence: in a block, or a new block beside one.
    assert_eq!(
        item(checked, "1-2")["fix_at"],
        json!({ "block": "A", "place": "before" })
    );
    assert_eq!(
        item(checked, "4")["fix_at"],
        json!({ "block": "A", "place": "in" })
    );
    assert_eq!(item(checked, "3")["fix_at"], Value::Null);
    assert_eq!(
        item(checked, "5")["fix_at"],
        json!({ "block": "B", "place": "after" })
    );
    for id in ["10", "18", "25", "26"] {
        assert_eq!(item(&detail, id)["scope"], "classroom");
        assert!(checked["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|it| it["id"] != id));
    }
    assert!(!detail.to_string().contains("替代題目"));
    assert!(!detail.to_string().contains("請用三句話寫出故事的結尾"));
    let attempts: Vec<(i32, String)> = sqlx::query_as(
        "SELECT attempt, status FROM ai_interactions WHERE module = 'siop_draft_check' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(attempts, [(1, "blocked".into()), (2, "shown".into())]);

    let decisions = format!("{path}/checks/{first}/decisions");
    assert_eq!(
        app.put(
            &format!("{decisions}/4"),
            Some(&teacher),
            json!({ "choice": "keep", "reason": " " })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app.put(
            &format!("{decisions}/10"),
            Some(&teacher),
            json!({ "choice": "revise" })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    for (id, choice, reason) in [
        ("1-2", "revise", ""),
        ("4", "keep", "課堂會另外提供圖片。"),
        ("5", "not_applicable", ""),
    ] {
        let (status, body) = app
            .put(
                &format!("{decisions}/{id}"),
                Some(&teacher),
                json!({
                    "choice": choice, "reason": reason,
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["choice"], choice);
    }
    let help = format!("{path}/checks/{first}/revision-help/1-2");
    let direction = json!({ "version_no": 1, "mode": "direction" });
    assert_eq!(
        app.post(&help, Some(&another), direction.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, help_text) = app.post(&help, Some(&teacher), direction).await;
    assert_eq!(status, StatusCode::OK, "{help_text}");
    assert!(help_text["direction"]
        .as_str()
        .unwrap()
        .contains("這一課最重要的概念"));
    let (status, handoff) = app
        .post(
            &help,
            Some(&teacher),
            json!({ "version_no": 1, "mode": "manna" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{handoff}");
    assert_eq!(handoff, json!({ "direction": null }));
    assert_eq!(
        app.post(
            &format!("{path}/checks/{first}/revision-help/4"),
            Some(&teacher),
            json!({ "version_no": 1, "mode": "direction" }),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (status, old_conversion) = app
        .post(
            &format!("{path}/convert"),
            Some(&teacher),
            json!({ "version_no": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let old_sheet_id = old_conversion["worksheet_id"].as_i64().unwrap();

    let save = json!({
        "version_no": 1,
        "blocks": [
            { "text": "Students explain why the neighbors helped.\nStudents compare their reasons in pairs.", "from": 0 },
            { "text": "Read and mark the clues.", "from": 1 }
        ],
    });
    let (status, body) = app
        .post(&format!("{path}/versions"), Some(&teacher), save.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version_no"], 2);
    assert_eq!(
        app.post(&format!("{path}/versions"), Some(&teacher), save)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (_, carried) = app.get(&path, Some(&teacher)).await;
    assert_eq!(carried["latest_conversion"], old_conversion);
    assert_eq!(carried["worksheet_id"], Value::Null);
    assert_eq!(
        app.post(
            &help,
            Some(&teacher),
            json!({ "version_no": 2, "mode": "direction" })
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        app.post(
            &help,
            Some(&teacher),
            json!({ "version_no": 1, "mode": "direction" })
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let rerun = start(&app, &teacher, &path, 2).await;
    let after = settled(&app, &teacher, &path).await;
    assert_eq!(after["check"]["id"], rerun);
    assert_eq!(after["version_no"], 2);
    assert_eq!(after["versions"].as_array().unwrap().len(), 2);
    assert_eq!(after["decisions"], json!([]));
    assert_eq!(
        item(&after["check"], "1-2")["evidence"][0]["quote"],
        "Students explain why the neighbors helped."
    );
    let before = app
        .get(
            &format!("{path}?version_no=1&check_id={first}"),
            Some(&teacher),
        )
        .await
        .1;
    assert_eq!(before["blocks"], detail["blocks"]);
    assert_eq!(before["decisions"].as_array().unwrap().len(), 3);
    assert_eq!(before["decisions"][1]["reason"], "課堂會另外提供圖片。");
    // A check finished before fix_at existed still opens, without positions.
    sqlx::query(
        "UPDATE draft_review_checks
            SET items = (SELECT jsonb_agg(item - 'fix_at') FROM jsonb_array_elements(items) item)
          WHERE id = $1",
    )
    .bind(first)
    .execute(&app.db)
    .await
    .unwrap();
    let (status, old) = app
        .get(
            &format!("{path}?version_no=1&check_id={first}"),
            Some(&teacher),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{old}");
    assert_eq!(item(&old["check"], "1-2")["fix_at"], Value::Null);
    assert_eq!(item(&old["check"], "1-2")["rating"], "partial");

    let (status, converted) = app
        .post(
            &format!("{path}/convert"),
            Some(&teacher),
            json!({ "version_no": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{converted}");
    let (_, repeated) = app
        .post(
            &format!("{path}/convert"),
            Some(&teacher),
            json!({ "version_no": 2 }),
        )
        .await;
    assert_eq!(converted, repeated);
    assert_eq!(converted["version_no"], 2);
    assert_ne!(converted["worksheet_id"], old_sheet_id);
    let (_, old_worksheet) = app
        .get(&format!("/api/worksheets/{old_sheet_id}"), Some(&teacher))
        .await;
    assert_eq!(old_worksheet["draft_review"]["version_no"], 1);
    assert!(old_worksheet["content"]["blocks"][1]["instructions"]
        .as_str()
        .unwrap()
        .starts_with("Read the story"));
    let worksheet_id = converted["worksheet_id"].as_i64().unwrap();
    let (_, worksheet) = app
        .get(&format!("/api/worksheets/{worksheet_id}"), Some(&teacher))
        .await;
    assert_eq!(worksheet["generated"], true, "{worksheet}");
    assert_eq!(worksheet["entry"], "draft_review");
    assert_eq!(
        worksheet["content"]["blocks"][1]["instructions"], "Read and mark the clues.",
        "{worksheet}"
    );
    assert_eq!(worksheet["content"]["blocks"][1]["origin"], "teacher");
    // The worksheet knows where it came from, and the list knows which draft became a worksheet.
    let review_id: i64 = path.rsplit('/').next().unwrap().parse().unwrap();
    assert_eq!(
        worksheet["draft_review"],
        json!({ "review_id": review_id, "version_no": 2, "title": worksheet["title"] }),
        "{worksheet}"
    );
    let (_, listed) = app.get(ROOT, Some(&teacher)).await;
    assert_eq!(listed[0]["worksheet_id"], worksheet_id, "{listed}");
    let (_, other_view) = app
        .get(&format!("/api/worksheets/{worksheet_id}"), Some(&another))
        .await;
    assert!(other_view.get("draft_review").is_none(), "{other_view}");
    // When the latest worksheet is deleted, the previous copy remains available.
    let (status, _) = app
        .delete(&format!("/api/worksheets/{worksheet_id}"), Some(&teacher))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, listed) = app.get(ROOT, Some(&teacher)).await;
    assert_eq!(listed[0]["worksheet_id"], old_sheet_id, "{listed}");
    let (_, details) = app.get(&path, Some(&teacher)).await;
    assert_eq!(details["latest_conversion"], old_conversion);
    let events: Vec<(String, Value)> = sqlx::query_as(
        "SELECT event, payload FROM usage_logs WHERE event LIKE 'draft_review_%' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(events
        .iter()
        .any(|(event, p)| event == "draft_review_check_started"
            && p["check_id"] == rerun
            && p["rerun"] == true));
    assert!(events
        .iter()
        .any(|(event, p)| event == "draft_review_converted" && p["worksheet_id"] == worksheet_id));
    let modes: Vec<_> = events
        .iter()
        .filter(|(event, _)| event == "draft_review_revision_help")
        .map(|(_, p)| (&p["mode"], &p["item_id"], &p["version_no"]))
        .collect();
    assert_eq!(
        modes,
        [
            (&json!("direction"), &json!("1-2"), &json!(1)),
            (&json!("manna"), &json!("1-2"), &json!(1)),
            (&json!("direction"), &json!("1-2"), &json!(2)),
        ]
    );
}

#[tokio::test]
async fn only_the_applicable_items_receive_filled_core_context() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-CORE", "general").await;
    let unit = app.create_unit(&teacher, "Unit with CoRe").await;
    let (status, body) = app.put(&format!("/api/units/{unit}/core/draft"), Some(&teacher), json!({
        "focuses": [{ "position": 1, "big_idea": "Trust in this community", "responses": {
            "Q1": { "answer": "Identify acts of trust", "status": "filled", "content_source": "self" },
            "Q2": { "answer": "This question is excluded", "status": "filled", "content_source": "self" },
            "Q5": { "answer": "Anticipate misleading clues", "status": "filled", "content_source": "self" },
            "Q7": { "answer": "Group clues by speaker", "status": "filled", "content_source": "self" },
            "Q8": { "answer": "Explain a choice in writing", "status": "filled", "content_source": "self" }
        }}],
    })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let path = create(&app, &teacher, unit, "").await;
    let check = start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["core_used"], true);
    assert_eq!(detail["check"]["status"], "done", "{detail}");
    let (core, interactions): (Value, Vec<i64>) = sqlx::query_as(
        "SELECT core_context, interaction_ids FROM draft_review_checks WHERE id = $1",
    )
    .bind(check)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let core = core.as_array().unwrap();
    assert_eq!(
        core.iter()
            .map(|row| row["question_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Q1", "Q5", "Q7", "Q8"]
    );
    assert_eq!(core[0]["big_idea"], "Trust in this community");
    assert_eq!(interactions.len(), 2);
    let calls: Vec<Value> = sqlx::query_scalar(
        "SELECT input_snapshot FROM ai_interactions WHERE id = ANY($1) ORDER BY id",
    )
    .bind(interactions)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(calls[0]["prep"]["core_used"], false);
    assert_eq!(calls[0]["prep"]["items"].as_array().unwrap().len(), 19);
    assert_eq!(calls[1]["prep"]["core_used"], true);
    assert_eq!(calls[1]["prep"]["items"], json!(["1-2", "23-24", "30"]));
}

#[tokio::test]
async fn a_paste_ready_replacement_is_retried_then_blocked_when_it_persists() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-BLOCK", "general").await;
    let unit = app.create_unit(&teacher, "Draft unit").await;
    let path = create(&app, &teacher, unit, "[[draft-rewrite-always]]").await;
    start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["status"], "failed");
    assert_eq!(detail["check"]["items"], json!([]));
    assert!(!detail.to_string().contains("請用三句話寫出故事的結尾"));
    let attempts: Vec<(i32, String)> = sqlx::query_as(
        "SELECT attempt, status FROM ai_interactions WHERE module = 'siop_draft_check' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(attempts, [(1, "blocked".into()), (2, "blocked".into())]);
}

#[tokio::test]
async fn draft_checks_run_with_the_durable_ai_queue_enabled() {
    let app = test_app!(|config| config.ai_queue_enabled = true);
    let teacher = app.teacher("T-DRAFT-QUEUE", "general").await;
    let unit = app.create_unit(&teacher, "Draft unit").await;
    let path = create(&app, &teacher, unit, "").await;
    let check_id = start(&app, &teacher, &path, 1).await;
    let queued: (String, String) = sqlx::query_as(
        "SELECT kind, status FROM ai_jobs WHERE ref_kind = 'draft_review_check' AND ref_id = $1",
    )
    .bind(check_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(queued, ("draft_review_check".into(), "queued".into()));
    assert_eq!(
        app.post(
            &format!("{path}/checks"),
            Some(&teacher),
            json!({ "version_no": 1 })
        )
        .await
        .0,
        StatusCode::CONFLICT,
    );
    let worker = tokio::spawn(manna_api::queue::dispatcher::run(app.state.clone()));
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["id"], check_id);
    assert_eq!(detail["check"]["status"], "done", "{detail}");
    app.state.queue.stop();
    worker.await.unwrap();
}

#[tokio::test]
async fn limits_are_explained_in_words_a_teacher_can_act_on() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-LIMITS", "general").await;
    let post = |text: String| {
        let app = &app;
        let teacher = &teacher;
        async move {
            let (status, data) = app
                .post(ROOT, Some(teacher), json!({
                    "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop." },
                    "draft": { "title": "Umbrella worksheet", "text": text },
                }))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{data}");
            data["error"]["message"].as_str().unwrap().to_string()
        }
    };
    // Pasted text keeps its blank-line blocks: 61 of them are too many.
    let many = (1..=61)
        .map(|i| format!("Question {i}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    let message = post(many).await;
    assert!(
        message.contains("最多 60 個區塊") && message.contains("空一行"),
        "{message}"
    );
    let long = (0..5)
        .map(|_| "word ".repeat(700))
        .collect::<Vec<_>>()
        .join("\n\n");
    let message = post(long).await;
    assert!(message.contains("檢核最多 16,000 字"), "{message}");
}

/// A review of three blocks (A: two lines, B, C) with its first check finished.
async fn checked_three_blocks(app: &common::TestApp, token: &str) -> (String, i64) {
    let unit = app.create_unit(token, "Carry unit").await;
    let (status, data) = app.post(ROOT, Some(token), json!({
        "unit_id": unit,
        "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop." },
        "draft": { "title": "Carry worksheet", "text": "Content objective\nStudents explain why.\n\nRead the story.\n\nWrite one reason." },
    })).await;
    assert_eq!(status, StatusCode::CREATED, "{data}");
    let path = format!("{ROOT}/{}", data["id"]);
    let check = start(app, token, &path, 1).await;
    settled(app, token, &path).await;
    (path, check)
}

async fn save_blocks(app: &common::TestApp, token: &str, path: &str, version: i32, blocks: Value) {
    let (status, body) = app
        .post(
            &format!("{path}/versions"),
            Some(token),
            json!({ "version_no": version, "blocks": blocks }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version_no"], version + 1);
}

#[tokio::test]
async fn a_new_version_shows_the_last_check_with_positions_moved_onto_it() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-CARRY", "general").await;
    let (path, first) = checked_three_blocks(&app, &teacher).await;

    // Saving the same text again (even with `from` filled in) makes no new version.
    let (status, same) = app
        .post(
            &format!("{path}/versions"),
            Some(&teacher),
            json!({ "version_no": 1, "blocks": [
                { "text": "Content objective\nStudents explain why.", "from": 0 },
                { "text": "Read the story.", "from": 1 },
                { "text": "Write one reason.", "from": 2 },
            ]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same["version_no"], 1);

    // Version 2: a new block first. Everything moves down one letter.
    save_blocks(
        &app,
        &teacher,
        &path,
        1,
        json!([
            { "text": "Warm up together." },
            { "text": "Content objective\nStudents explain why.", "from": 0 },
            { "text": "Read the story.", "from": 1 },
            { "text": "Write one reason.", "from": 2 },
        ]),
    )
    .await;
    let (_, v2) = app.get(&path, Some(&teacher)).await;
    assert_eq!(v2["version_no"], 2);
    assert_eq!(v2["checks"].as_array().unwrap().len(), 1);
    let carried = &v2["check"];
    assert_eq!(carried["id"], first);
    assert_eq!(carried["version_no"], 1);
    assert_eq!(carried["status"], "done");
    assert_eq!(
        item(carried, "1-2")["evidence"],
        json!([{ "block": "B", "line": 1, "page": null, "quote": "Content objective", "changed": false }])
    );
    assert_eq!(
        item(carried, "1-2")["fix_at"],
        json!({ "block": "B", "place": "before" })
    );
    assert_eq!(
        item(carried, "4")["fix_at"],
        json!({ "block": "B", "place": "in" })
    );
    assert_eq!(
        item(carried, "5")["fix_at"],
        json!({ "block": "D", "place": "after" })
    );
    // The stored check is untouched.
    let stored: Value = sqlx::query_scalar("SELECT items FROM draft_review_checks WHERE id = $1")
        .bind(first)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(stored[0]["evidence"][0]["block"], "A");
    assert!(stored[0]["evidence"][0].get("changed").is_none());
    // The page never sees where blocks came from.
    assert!(v2["blocks"][1].get("from").is_none());

    // A decision on the carried check is accepted and comes back with it.
    let (status, body) = app
        .put(
            &format!("{path}/checks/{first}/decisions/4"),
            Some(&teacher),
            json!({ "choice": "revise" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Version 3: the objective line moves to the second line, the new block and C are removed.
    save_blocks(
        &app,
        &teacher,
        &path,
        2,
        json!([
            { "text": "Class warm up\nContent objective\nStudents explain why.", "from": 1 },
            { "text": "Read the story.", "from": 2 },
        ]),
    )
    .await;
    let (_, v3) = app.get(&path, Some(&teacher)).await;
    let carried = &v3["check"];
    assert_eq!(carried["id"], first);
    assert_eq!(
        v3["decisions"],
        json!([{ "item_id": "4", "choice": "revise", "reason": "" }])
    );
    assert_eq!(
        item(carried, "1-2")["evidence"][0],
        json!({ "block": "A", "line": 2, "page": null, "quote": "Content objective", "changed": false })
    );
    assert_eq!(item(carried, "5")["fix_at"], Value::Null);

    // Version 4: that line is rewritten (changed, still linked to its block), block A removed
    // (gone), and the check shown for an older version keeps working.
    save_blocks(
        &app,
        &teacher,
        &path,
        3,
        json!([
            { "text": "Class warm up\nObjective rewritten\nStudents explain why.", "from": 0 },
            { "text": "Read the story.", "from": 1 },
        ]),
    )
    .await;
    let (_, v4) = app.get(&path, Some(&teacher)).await;
    assert_eq!(
        item(&v4["check"], "1-2")["evidence"][0],
        json!({ "block": "A", "line": 1, "page": null, "quote": "Content objective", "changed": true })
    );
    save_blocks(
        &app,
        &teacher,
        &path,
        4,
        json!([
            { "text": "Read the story.", "from": 1 },
        ]),
    )
    .await;
    let (_, v5) = app.get(&path, Some(&teacher)).await;
    let gone = &item(&v5["check"], "1-2")["evidence"][0];
    assert_eq!(gone["gone"], true);
    assert_eq!(gone["changed"], false);
    assert_eq!(item(&v5["check"], "1-2")["fix_at"], Value::Null);
    assert_eq!(item(&v5["check"], "4")["fix_at"], Value::Null);
    // Another check on the latest version replaces the carried one.
    let own = start(&app, &teacher, &path, 5).await;
    let after = settled(&app, &teacher, &path).await;
    assert_eq!(after["check"]["id"], own);
    assert_eq!(after["check"]["version_no"], 5);
    assert!(after["check"]["items"][0]["evidence"][0]
        .get("changed")
        .is_none());
    // An earlier version looks only at checks before it, and asking for a check by id never carries.
    let (_, old) = app
        .get(&format!("{path}?version_no=2"), Some(&teacher))
        .await;
    assert_eq!(old["check"]["id"], first);
    assert_eq!(item(&old["check"], "1-2")["evidence"][0]["block"], "B");
    assert_eq!(
        app.get(
            &format!("{path}?version_no=2&check_id={first}"),
            Some(&teacher)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn nothing_is_carried_before_a_check_has_finished() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-NOCARRY", "general").await;
    let unit = app.create_unit(&teacher, "Unit").await;
    let path = create(&app, &teacher, unit, "").await;
    save_blocks(
        &app,
        &teacher,
        &path,
        1,
        json!([
            { "text": "Only block.", "from": 0 },
        ]),
    )
    .await;
    let (_, detail) = app.get(&path, Some(&teacher)).await;
    assert_eq!(detail["check"], Value::Null);
    assert_eq!(detail["decisions"], json!([]));
    // A failed check is not carried either.
    sqlx::query(
        "INSERT INTO draft_review_checks (review_id, version_no, status, core_context) SELECT id, 1, 'failed', '[]' FROM draft_reviews ORDER BY id DESC LIMIT 1",
    )
    .execute(&app.db)
    .await
    .unwrap();
    let (_, detail) = app.get(&path, Some(&teacher)).await;
    assert_eq!(detail["check"], Value::Null);
}

#[tokio::test]
async fn versions_saved_before_blocks_remembered_their_origin_fall_back_to_identical_text() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-OLDFROM", "general").await;
    let (path, first) = checked_three_blocks(&app, &teacher).await;
    // Version 2 as an older release stored it: block C removed, the others swapped, no `from`.
    sqlx::query(
        "INSERT INTO draft_review_versions (review_id, version_no, blocks)
         SELECT id, 2, $1 FROM draft_reviews ORDER BY id DESC LIMIT 1",
    )
    .bind(json!([
        { "text": "Read the story.", "page": null },
        { "text": "Content objective\nStudents explain why.", "page": null },
    ]))
    .execute(&app.db)
    .await
    .unwrap();
    let (_, detail) = app.get(&path, Some(&teacher)).await;
    let carried = &detail["check"];
    assert_eq!(carried["id"], first);
    assert_eq!(
        item(carried, "1-2")["evidence"][0],
        json!({ "block": "B", "line": 1, "page": null, "quote": "Content objective", "changed": false })
    );
    assert_eq!(
        item(carried, "4")["fix_at"],
        json!({ "block": "B", "place": "in" })
    );
    assert_eq!(item(carried, "5")["fix_at"], Value::Null);
}

/// Each task as the draft has it: its block of a converted worksheet.
const QUESTION_BLOCKS: [&str; 3] = [
    "Part A Reading\nRead and answer.\n1. Who put an umbrella outside the shop?\n(A) A woman (B) A boy (C) A dog\n2. The neighbors left more ______.",
    "Part B Think\n3. Why did the neighbors help?\n________________",
    "Part C Writing\nWrite 3 sentences about a kind neighbor.\nPart D True or False\n1. She sold umbrellas.\n2. The neighbors laughed.",
];

/// A draft with questions, converted into a worksheet: (worksheet id, the worksheet).
async fn converted_with_questions(app: &common::TestApp, token: &str) -> (i64, Value) {
    let unit = app.create_unit(token, "Questions").await;
    let (status, review) = app
        .post(
            ROOT,
            Some(token),
            json!({
                "unit_id": unit,
                "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop.\n\nHer neighbors left more umbrellas." },
                "draft": { "title": "Umbrella questions", "text": QUESTION_BLOCKS.join("\n\n") },
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{review}");
    let (status, converted) = app
        .post(
            &format!("{ROOT}/{}/convert", review["id"]),
            Some(token),
            json!({ "version_no": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{converted}");
    let id = converted["worksheet_id"].as_i64().unwrap();
    let (_, worksheet) = app.get(&format!("/api/worksheets/{id}"), Some(token)).await;
    (id, worksheet)
}

async fn student_sheet(app: &common::TestApp, token: &str, id: i64, level: &str) -> Value {
    let (status, mut sheet) = app
        .get(
            &format!("/api/worksheets/{id}/sheet?level={level}&audience=student"),
            Some(token),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sheet}");
    // Only a worksheet of several versions prints its letter.
    sheet.as_object_mut().unwrap().remove("version_code");
    sheet
}

fn questions(content: &Value) -> Vec<(String, String, String)> {
    content["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap())
        .map(|i| {
            let field = |name: &str| i[name].as_str().unwrap().to_string();
            (field("id"), field("answer_format"), field("prompt"))
        })
        .collect()
}

async fn differentiate(app: &common::TestApp, token: &str, id: i64) -> Value {
    let (status, body) = app
        .post(
            &format!("/api/worksheets/{id}/differentiate"),
            Some(token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    app.wait_worksheet(token, id).await
}

fn expected_questions() -> Vec<(String, String, String)> {
    [
        ("b1-q1", "選擇題", "Who put an umbrella outside the shop?"),
        ("b1-q2", "填空題", "The neighbors left more ______."),
        ("b2-q1", "簡答題", "Why did the neighbors help?"),
        (
            "b3-q1",
            "簡答題",
            "Write 3 sentences about a kind neighbor.",
        ),
        ("b3-2-q1", "是非題", "She sold umbrellas."),
        ("b3-2-q2", "是非題", "The neighbors laughed."),
    ]
    .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
    .to_vec()
}

#[tokio::test]
async fn a_converted_draft_has_questions_and_can_be_differentiated() {
    let app = test_app!();
    let t = app.teacher("T-DRAFT-DIFF", "general").await;
    let (id, worksheet) = converted_with_questions(&app, &t).await;
    let content = &worksheet["content"];
    assert_eq!(questions(content), expected_questions(), "{content}");
    assert_eq!(
        content["blocks"][0]["instructions"],
        "Part A Reading\nRead and answer."
    );
    assert_eq!(content["blocks"][2]["instructions"], "Part C Writing");
    // The third draft block holds two parts: the check panel still finds the first.
    let blocks: Vec<&str> = content["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert_eq!(blocks, ["b1", "b2", "b3", "b3-2"]);
    assert_eq!(content["blocks"][3]["instructions"], "Part D True or False");
    let first = &content["blocks"][0]["items"][0];
    assert_eq!(first["options"], json!(["A woman", "A boy", "A dog"]));
    assert_eq!(first["origin"], "teacher");
    assert_eq!(first["levels"], content["levels"]);
    assert_eq!(first["bloom"], Value::Null);
    let before = student_sheet(&app, &t, id, "standard").await;

    let state = differentiate(&app, &t, id).await;
    assert_eq!(
        state["content"]["levels"],
        json!(["basic", "standard", "advanced"]),
        "{state}"
    );
    assert_eq!(student_sheet(&app, &t, id, "standard").await, before);
    for level in ["basic", "advanced"] {
        let sheet = student_sheet(&app, &t, id, level).await;
        let shares = sheet["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|b| b["items"].as_array().unwrap())
            .filter(|i| i["share"].is_string())
            .count();
        assert_eq!(shares, 6, "{level}: {sheet}");
    }
}

#[tokio::test]
async fn a_worksheet_converted_without_questions_can_still_be_differentiated() {
    let app = test_app!();
    let t = app.teacher("T-DRAFT-OLD", "general").await;
    let (id, worksheet) = converted_with_questions(&app, &t).await;
    // As converted before questions were read: all the text in the instructions.
    let mut content = worksheet["content"].clone();
    let blocks = content["blocks"].as_array_mut().unwrap();
    blocks.truncate(QUESTION_BLOCKS.len());
    for (block, text) in blocks.iter_mut().zip(QUESTION_BLOCKS) {
        block["instructions"] = text.into();
        block["items"] = json!([]);
    }
    app.rewrite_history(
        sqlx::query("UPDATE worksheet_versions SET content = $2 WHERE worksheet_id = $1")
            .bind(id)
            .bind(content),
    )
    .await;

    let state = differentiate(&app, &t, id).await;
    assert_eq!(
        questions(&state["content"]),
        expected_questions(),
        "{state}"
    );
    for q in state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap())
    {
        assert_eq!(q["tiers"].as_array().unwrap().len(), 2, "{q}");
    }
}
