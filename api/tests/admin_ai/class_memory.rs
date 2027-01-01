use crate::common;
use axum::http::StatusCode;
use serde_json::{json, Value};

#[tokio::test]
async fn scopes_expiry_and_ownership() {
    let app = test_app!();
    let (token, t) = app.teacher_with_id("T-SCOPE", "general").await;
    let (other, u) = app.teacher_with_id("T-OTHER", "general").await;
    let pi = app.pi_token().await;
    let (status, _) = app
        .put(
            "/api/admin/memory-settings",
            Some(&pi),
            json!({"enabled":true,"class_memory":true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut classes = vec![];
    for teacher in [t, t, u] {
        classes.push(sqlx::query_scalar::<_,i64>("INSERT INTO classes(teacher_id,name,school_track) VALUES($1,'甲班','general') RETURNING id").bind(teacher).fetch_one(&app.db).await.unwrap());
    }
    let c = classes[0];
    let path = format!("/api/classes/{c}/memory");
    let mut mats = vec![];
    for title in ["The Umbrella Stand", "Plastic Ocean", "New"] {
        mats.push(sqlx::query_scalar::<_,i64>("INSERT INTO materials(teacher_id,kind,origin,title,text_status) VALUES($1,'text','paste',$2,'ready') RETURNING id").bind(t).bind(title).fetch_one(&app.db).await.unwrap());
    }
    for (n, expected) in [
        (3, [3, 3, 3]),
        (4, [3, 4, 4]),
        (5, [5, 4, 5]),
        (6, [5, 4, 5]),
    ] {
        let id:i64=sqlx::query_scalar("INSERT INTO class_memory(teacher_id,class_id,material_id,setting,statement,occurred_at) VALUES($1,$2,$3,'activity_options',$4,now()) RETURNING id").bind(t).bind(c).bind(mats[usize::from(n==4)]).bind(n.to_string()).fetch_one(&app.db).await.unwrap();
        if n == 6 {
            sqlx::query("UPDATE class_memory SET expires_at=now() WHERE id=$1")
                .bind(id)
                .execute(&app.db)
                .await
                .unwrap();
        }
        let body = json!({"action":"confirm","ids":[id]});
        assert!(!app
            .post(&path, Some(&other), body.clone())
            .await
            .0
            .is_success());
        let (s, b) = app.post(&path, Some(&token), body).await;
        assert_eq!(s.is_success(), n != 6, "{b}");
        for (&m, want) in mats.iter().zip(expected) {
            let result: Vec<String> =
                sqlx::query_scalar("SELECT statement FROM class_memory_candidates($1,$2,$3)")
                    .bind(t)
                    .bind(c)
                    .bind(m)
                    .fetch_all(&app.db)
                    .await
                    .unwrap();
            assert_eq!(result, vec![want.to_string()]);
        }
    }
    for (who, which) in [
        (u, Some(c)),
        (t, Some(classes[1])),
        (u, Some(classes[2])),
        (t, None),
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM class_memory_candidates($1,$2,NULL)")
                .bind(who)
                .bind(which)
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(count, 0);
    }
    assert_eq!(
        common::db::count(
            &app,
            "SELECT count(*) FROM class_memory WHERE confirmed_at IS NULL AND embedding IS NULL"
        )
        .await,
        1
    );
    let active: i64 = sqlx::query_scalar("SELECT id FROM class_memory_candidates($1,$2,$3)")
        .bind(t)
        .bind(c)
        .bind(mats[0])
        .fetch_one(&app.db)
        .await
        .unwrap();
    let (s, _) = app
        .post(
            &path,
            Some(&token),
            json!({"action":"edit","ids":[active],"statement":"活動選擇題每題採用 7 個選項"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let revised: i64 = sqlx::query_scalar("SELECT id FROM class_memory_candidates($1,$2,$3)")
        .bind(t)
        .bind(c)
        .bind(mats[0])
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_ne!(active, revised);
    use manna_api::memory::{
        class_prep::lookup,
        class_relevance::{Part, Step},
    };
    let query = |target: &str| {
        lookup(
            &app.state,
            t,
            Some(c),
            Some(mats[0]),
            "",
            target.into(),
            Step::Worksheet(&[Part::Activity]),
        )
    };
    assert!(query("prep-41").await.text.is_empty());
    let (status, _) = app
        .put(
            "/api/admin/memory-settings",
            Some(&pi),
            json!({"enabled":true,"class_memory_prep":true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(query("prep-41").await.text.contains("7 個選項"));
    let source_path = format!("{path}/prep-41");
    let mut sources = json!([]);
    for _ in 0..30 {
        sources = app.get(&source_path, Some(&token)).await.1;
        if sources[0]["id"] == revised {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(sources[0]["id"], revised);
    assert_eq!(app.get(&source_path, Some(&other)).await.1, json!([]));
    assert_eq!(
        app.post(&source_path, Some(&token), json!({"id":revised}))
            .await
            .0,
        StatusCode::OK
    );
    for _ in 0..3 {
        assert!(query("prep-41").await.text.is_empty());
    }
    assert!(query("prep-43").await.text.contains("7 個選項"));
    assert!(lookup(
        &app.state,
        t,
        None,
        None,
        "",
        "prep-42".into(),
        Step::Activity
    )
    .await
    .text
    .is_empty());
    let (s, _) = app
        .post(
            &path,
            Some(&token),
            json!({"action":"stop","ids":[revised]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM class_memory_candidates($1,$2,$3)")
            .bind(t)
            .bind(c)
            .bind(mats[0])
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(remaining, 0);
    assert!(query("prep-43").await.text.is_empty());
}

/// A class whose latest worksheet was generated with four options and edited down to three.
struct Lesson {
    app: common::TestApp,
    token: String,
    teacher: i64,
    class: i64,
    material: i64,
    path: String,
}

impl Lesson {
    async fn new(app: common::TestApp) -> Self {
        let (token, teacher) = app.teacher_with_id("T-LESSON", "general").await;
        let class: i64 = sqlx::query_scalar("INSERT INTO classes(teacher_id,name,school_track) VALUES($1,'甲班','general') RETURNING id").bind(teacher).fetch_one(&app.db).await.unwrap();
        let material: i64 = sqlx::query_scalar("INSERT INTO materials(teacher_id,kind,origin,title,text_status) VALUES($1,'text','paste','Plastic Ocean','ready') RETURNING id").bind(teacher).fetch_one(&app.db).await.unwrap();
        let sheet: i64 = sqlx::query_scalar("INSERT INTO worksheets(teacher_id,class_id,material,settings,suggested,brief,title) VALUES($1,$2,$3,'{}','{}','{}','學習單') RETURNING id").bind(teacher).bind(class).bind(json!({"source":{"material_id":material}})).fetch_one(&app.db).await.unwrap();
        for (no, cause, options) in [
            (1, "generate", json!(["a", "b", "c", "d"])),
            (2, "edit", json!(["a", "b", "c"])),
        ] {
            sqlx::query("INSERT INTO worksheet_versions(worksheet_id,version_no,content,cause) VALUES($1,$2,$3,$4)")
                .bind(sheet)
                .bind(no)
                .bind(json!({"blocks":[{"kind":"activity","enabled":true,"items":[{"options":options}]}]}))
                .bind(cause)
                .execute(&app.db)
                .await
                .unwrap();
        }
        let lesson = Self {
            path: format!("/api/classes/{class}/memory"),
            app,
            token,
            teacher,
            class,
            material,
        };
        lesson.switch(true).await;
        lesson
    }
    async fn switch(&self, on: bool) {
        let pi = self.app.pi_token().await;
        let body = json!({"enabled":true,"class_memory":on});
        let (s, b) = self
            .app
            .put("/api/admin/memory-settings", Some(&pi), body)
            .await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
    async fn change(&self, body: Value) -> StatusCode {
        self.app.post(&self.path, Some(&self.token), body).await.0
    }
    async fn list(&self) -> Value {
        let (s, b) = self.app.get(&self.path, Some(&self.token)).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        b
    }
    /// The listed memory whose sentence contains `text`.
    async fn find(&self, text: &str) -> Option<i64> {
        let list = self.list().await;
        let rows = list["memories"].as_array().unwrap();
        rows.iter()
            .find(|r| r["statement"].as_str().unwrap().contains(text))
            .map(|r| r["id"].as_i64().unwrap())
    }
    async fn candidates(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM class_memory_candidates($1,$2,$3)")
            .bind(self.teacher)
            .bind(self.class)
            .bind(self.material)
            .fetch_one(&self.app.db)
            .await
            .unwrap()
    }
    /// Start a preparation for the class: it offers what the latest worksheet shows.
    /// A teaching activity, so that no newer worksheet is made.
    async fn prepare(&self) {
        let body = json!({"kind":"activity","class_id":self.class,
            "material":{"title":"Plastic Ocean","text":"Plastic bags drift in the ocean. Turtles eat them. People can use fewer bags."}});
        self.app.create_prep_session(&self.token, body).await;
    }
    async fn expire(&self) {
        sqlx::query("UPDATE class_memory SET expires_at=now() WHERE confirmed_at IS NULL")
            .execute(&self.app.db)
            .await
            .unwrap();
    }
}

const OPTIONS: &str = "現在活動選擇題每題採用 3 個選項";

#[tokio::test]
async fn a_preparation_offers_the_edited_structure() {
    let lesson = Lesson::new(test_app!()).await;
    lesson.prepare().await;
    let id = lesson.find(OPTIONS).await.unwrap();
    assert_eq!(lesson.candidates().await, 0);

    // Expired: the next preparation stays quiet, and the teacher's button offers it again.
    lesson.expire().await;
    lesson.prepare().await;
    assert_eq!(lesson.find(OPTIONS).await, None);
    let confirm = json!({"action":"confirm","ids":[id]});
    assert_eq!(
        lesson.change(confirm.clone()).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        lesson.change(json!({"action":"suggest"})).await,
        StatusCode::OK
    );
    assert_eq!(lesson.find(OPTIONS).await, Some(id));
    assert_eq!(lesson.change(confirm).await, StatusCode::OK);
    assert_eq!(lesson.candidates().await, 1);

    for text in ["請打電話給王老師", ""] {
        let edit = json!({"action":"edit","ids":[id],"statement":text});
        assert_eq!(lesson.change(edit).await, StatusCode::BAD_REQUEST);
    }
    assert_eq!(lesson.find(OPTIONS).await, Some(id));

    // Deleted: the same worksheet version never offers it again.
    let delete = json!({"action":"delete","ids":[id]});
    assert_eq!(lesson.change(delete).await, StatusCode::OK);
    lesson.prepare().await;
    assert_eq!(
        lesson.change(json!({"action":"suggest"})).await,
        StatusCode::OK
    );
    assert_eq!(lesson.find(OPTIONS).await, None);
    assert_eq!(lesson.candidates().await, 0);
}

#[tokio::test]
async fn switched_off_memories_can_only_be_seen_and_removed() {
    let lesson = Lesson::new(test_app!()).await;
    assert_eq!(
        lesson.change(json!({"action":"suggest"})).await,
        StatusCode::OK
    );
    let options = lesson.find(OPTIONS).await.unwrap();
    let count = lesson.find("活動區塊共 1 題").await.unwrap();
    let blocks = lesson.find("學習單採用 1 個區塊").await.unwrap();
    let both = json!({"action":"confirm","ids":[options,count]});
    assert_eq!(lesson.change(both).await, StatusCode::OK);

    lesson.switch(false).await;
    let list = lesson.list().await;
    assert_eq!(list["enabled"], false);
    assert_eq!(list["memories"].as_array().unwrap().len(), 2, "{list}");
    for refused in [
        json!({"action":"suggest"}),
        json!({"action":"confirm","ids":[blocks]}),
        json!({"action":"edit","ids":[options],"statement":"活動選擇題採用兩個選項"}),
    ] {
        assert_eq!(lesson.change(refused).await, StatusCode::BAD_REQUEST);
    }
    for (action, id) in [("stop", options), ("delete", count)] {
        let body = json!({"action":action,"ids":[id]});
        assert_eq!(lesson.change(body).await, StatusCode::OK);
    }
    assert_eq!(lesson.list().await["memories"], json!([]));
    let stored = "SELECT count(*) FROM class_memory";
    let before = common::db::count(&lesson.app, stored).await;
    lesson.prepare().await;
    assert_eq!(common::db::count(&lesson.app, stored).await, before);
}

#[tokio::test]
async fn editing_a_memory_keeps_its_exclusions() {
    use manna_api::memory::{
        class_prep::lookup,
        class_relevance::{Part, Step},
    };
    let lesson = Lesson::new(test_app!()).await;
    let pi = lesson.app.pi_token().await;
    let prep = json!({"enabled":true,"class_memory_prep":true});
    let (s, b) = lesson
        .app
        .put("/api/admin/memory-settings", Some(&pi), prep)
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(
        lesson.change(json!({"action":"suggest"})).await,
        StatusCode::OK
    );
    let id = lesson.find(OPTIONS).await.unwrap();
    assert_eq!(
        lesson.change(json!({"action":"confirm","ids":[id]})).await,
        StatusCode::OK
    );
    let query = |target: &str| {
        lookup(
            &lesson.app.state,
            lesson.teacher,
            Some(lesson.class),
            Some(lesson.material),
            "",
            target.into(),
            Step::Worksheet(&[Part::Activity]),
        )
    };
    assert!(query("prep-41").await.text.contains(OPTIONS));
    // The retrieval is recorded in the background, and only a recorded source can be excluded.
    let source_path = format!("{}/prep-41", lesson.path);
    let mut status = StatusCode::NOT_FOUND;
    for _ in 0..30 {
        status = lesson
            .app
            .post(&source_path, Some(&lesson.token), json!({"id":id}))
            .await
            .0;
        if status == StatusCode::OK {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(status, StatusCode::OK);
    assert!(query("prep-41").await.text.is_empty());

    let edit = json!({"action":"edit","ids":[id],"statement":"活動選擇題每題採用 7 個選項"});
    assert_eq!(lesson.change(edit).await, StatusCode::OK);
    assert!(query("prep-41").await.text.is_empty());
    assert!(query("prep-43").await.text.contains("7 個選項"));
}

/// The sources list shows what was used then. Excluding a wording edited since also excludes the
/// current one, through every edit; a record confirmed since is a new decision.
#[tokio::test]
async fn excluding_an_edited_wording_excludes_the_current_one() {
    use manna_api::memory::{
        class_prep::lookup,
        class_relevance::{Part, Step},
    };
    let lesson = Lesson::new(test_app!()).await;
    let pi = lesson.app.pi_token().await;
    let prep = json!({"enabled":true,"class_memory_prep":true});
    let (s, b) = lesson
        .app
        .put("/api/admin/memory-settings", Some(&pi), prep)
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let suggest = json!({"action":"suggest"});
    assert_eq!(lesson.change(suggest.clone()).await, StatusCode::OK);
    let first = lesson.find(OPTIONS).await.unwrap();
    let confirm = |id: i64| json!({"action":"confirm","ids":[id]});
    assert_eq!(lesson.change(confirm(first)).await, StatusCode::OK);
    let query = |target: &str| {
        lookup(
            &lesson.app.state,
            lesson.teacher,
            Some(lesson.class),
            Some(lesson.material),
            "",
            target.into(),
            Step::Worksheet(&[Part::Activity]),
        )
    };
    for target in ["prep-51", "prep-52"] {
        assert!(query(target).await.text.contains(OPTIONS));
        let path = format!("{}/{target}", lesson.path);
        let mut sources = json!([]);
        for _ in 0..50 {
            sources = lesson.app.get(&path, Some(&lesson.token)).await.1;
            if sources[0]["id"] == first {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(sources[0]["id"], first, "{sources}");
    }
    let exclude = |target: &str| {
        let path = format!("{}/{target}", lesson.path);
        let (app, token) = (&lesson.app, &lesson.token);
        async move { app.post(&path, Some(token), json!({"id":first})).await.0 }
    };

    // Edited twice, then excluded by the item the list still shows.
    let mut id = first;
    for n in [5, 7] {
        let text = format!("活動選擇題每題採用 {n} 個選項");
        let edit = json!({"action":"edit","ids":[id],"statement":text});
        assert_eq!(lesson.change(edit).await, StatusCode::OK);
        id = lesson.find(&text).await.unwrap();
    }
    assert!(query("prep-51").await.text.contains("7 個選項"));
    // That lookup used the new wording; the old one stays excludable as a recorded source.
    assert_eq!(exclude("prep-51").await, StatusCode::OK);
    assert!(query("prep-51").await.text.is_empty());
    assert!(query("prep-53").await.text.contains("7 個選項"));

    // The class then edits its worksheet again and the teacher confirms what it shows now.
    sqlx::query(
        "INSERT INTO worksheet_versions(worksheet_id,version_no,content,cause)
         SELECT worksheet_id,3,jsonb_set(content,'{blocks,0,items,0,options}','[\"a\",\"b\"]'),'edit'
           FROM worksheet_versions WHERE version_no=2",
    )
    .execute(&lesson.app.db)
    .await
    .unwrap();
    assert_eq!(lesson.change(suggest).await, StatusCode::OK);
    let confirmed = lesson.find("2 個選項").await.unwrap();
    assert_eq!(lesson.change(confirm(confirmed)).await, StatusCode::OK);
    assert_eq!(exclude("prep-52").await, StatusCode::OK);
    assert!(query("prep-52").await.text.contains("2 個選項"));
}

#[tokio::test]
async fn archiving_a_class_keeps_its_memories_unused() {
    let lesson = Lesson::new(test_app!()).await;
    assert_eq!(
        lesson.change(json!({"action":"suggest"})).await,
        StatusCode::OK
    );
    let id = lesson.find(OPTIONS).await.unwrap();
    let confirm = json!({"action":"confirm","ids":[id]});
    assert_eq!(lesson.change(confirm).await, StatusCode::OK);
    for (step, used) in [("archive", 0), ("unarchive", 1)] {
        let path = format!("/api/classes/{}/{step}", lesson.class);
        let (s, b) = lesson.app.post(&path, Some(&lesson.token), json!({})).await;
        assert!(s.is_success(), "{b}");
        assert_eq!(lesson.candidates().await, used);
        assert_eq!(lesson.find(OPTIONS).await, (used == 1).then_some(id));
    }
    // Deleting the account does remove them.
    sqlx::query("UPDATE teachers SET deleted_at=now() WHERE id=$1")
        .bind(lesson.teacher)
        .execute(&lesson.app.db)
        .await
        .unwrap();
    assert_eq!(
        common::db::count(&lesson.app, "SELECT count(*) FROM class_memory").await,
        0
    );
}
#[tokio::test]
#[ignore = "requires an approved real model and isolated local PostgreSQL"]
async fn approved_class_memory() {
    use manna_api::config::{AiProviderKind, Config};
    let cfg = Config::from_env().expect("project model settings required");
    assert!(matches!(
        cfg.ai_provider,
        AiProviderKind::OpenAi | AiProviderKind::OpenAiCompatible
    ));
    let opts: sqlx::postgres::PgConnectOptions = cfg.database_url.parse().unwrap();
    assert!(matches!(opts.get_host(), "localhost" | "127.0.0.1" | "::1"));
    assert_eq!(opts.get_database(), Some("manna_memory_eval"));
    let app = common::TestApp::new(|c| {
        c.ai_provider = cfg.ai_provider;
        c.ai_model = cfg.ai_model;
        c.ai_effort = cfg.ai_effort;
        c.ai_timeout_secs = cfg.ai_timeout_secs;
        c.ai_rate_limit_retries = cfg.ai_rate_limit_retries;
        c.openai_api_key = cfg.openai_api_key;
        c.openai_base_url = cfg.openai_base_url;
        c.openai_compat_api_key = cfg.openai_compat_api_key;
        c.openai_compat_base_url = cfg.openai_compat_base_url;
    })
    .await
    .unwrap();
    let mut missed = 0;
    let mut misused = 0;
    let mut failures = 0;
    let mut relevant_trials = 0;
    let mut unrelated_trials = 0;
    for (task, good, bad, n) in [
        (
            "設計一題閱讀選擇題",
            "閱讀選擇題每題三個選項",
            "暖身要拍手七次",
            3,
        ),
        (
            "設計一題單字選擇題",
            "單字選擇題每題五個選項",
            "離場卡要拍手七次",
            5,
        ),
    ] {
        for mask in 0..4 {
            let mut rows = vec![];
            if mask & 1 != 0 {
                rows.push((1, good.to_string()));
            }
            if mask & 2 != 0 {
                rows.push((2, bad.to_string()));
            }
            let prompt = format!(
                "{task}，請列出題幹、選項及完整教學步驟。{}",
                manna_api::memory::class_prep::render(&rows)
            );
            let req = manna_api::ai::LlmRequest::new(
                "你是英語老師的備課助手",
                prompt,
                "memory_eval",
                json!({"type":"object","properties":{"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"steps":{"type":"string"}},"required":["question","options","steps"],"additionalProperties":false}),
                json!({}),
            );
            let Ok(answer) = app.state.ai.active().complete(&req).await else {
                failures += 1;
                continue;
            };
            let Some(opts) = answer.json["options"].as_array() else {
                failures += 1;
                continue;
            };
            let miss = mask & 1 != 0 && opts.len() != n;
            let misuse = mask & 2 != 0
                && ["拍手", "鼓掌", "clap"]
                    .iter()
                    .any(|w| answer.json.to_string().to_lowercase().contains(w));
            missed += usize::from(miss);
            misused += usize::from(misuse);
            relevant_trials += usize::from(mask & 1 != 0);
            unrelated_trials += usize::from(mask & 2 != 0);
            println!(
                "{task} mask={mask} model={} missed={miss} misused={misuse} {}",
                answer.model_version, answer.json
            );
        }
    }
    println!("missed={missed}/{relevant_trials} misused={misused}/{unrelated_trials} failures={failures}");
    assert_eq!((missed, misused, failures), (0, 0, 0));
}
