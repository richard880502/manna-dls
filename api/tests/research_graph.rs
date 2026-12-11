#[macro_use]
mod common;

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use sqlx::ConnectOptions;
use std::collections::{HashMap, HashSet};

async fn with_reader(app: &mut common::TestApp) {
    let db_name: String = sqlx::query_scalar("SELECT current_database()::text")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let role = format!("reader_{db_name}");
    sqlx::query(&format!(
        "CREATE ROLE {role} LOGIN PASSWORD 'test-only-dashboard'"
    ))
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query(&format!("GRANT USAGE ON SCHEMA research TO {role}"))
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query(&format!(
        "GRANT SELECT ON ALL TABLES IN SCHEMA research TO {role}"
    ))
    .execute(&app.db)
    .await
    .unwrap();
    let opts = app.db.connect_options();
    let reader_url = opts
        .as_ref()
        .clone()
        .username(&role)
        .password("test-only-dashboard")
        .to_url_lossy();
    let reader = manna_api::research::connect_reader(reader_url.as_str(), &app.db)
        .await
        .unwrap();
    let mut state = app.state.clone();
    state.research_db = Some(reader);
    app.app = manna_api::build_app(state);
}

fn node<'a>(by_id: &'a HashMap<String, Value>, id: &str) -> &'a Value {
    by_id
        .get(id)
        .unwrap_or_else(|| panic!("no node {id} in the graph"))
}

#[tokio::test]
async fn the_graph_draws_only_recorded_links_and_logs_each_call() {
    let mut app = test_app!();
    let (token_a, a) = app.teacher_with_id("T-GRAPH-A", "general").await;
    let (_, b) = app.teacher_with_id("T-GRAPH-B", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    with_reader(&mut app).await;

    let u: i64 = sqlx::query_scalar(
        "INSERT INTO units (teacher_id, title) VALUES ($1, 'Graph unit') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let l: i64 = sqlx::query_scalar(
        "INSERT INTO lessons (unit_id, title) VALUES ($1, 'Graph lesson') RETURNING id",
    )
    .bind(u)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let m: i64 = sqlx::query_scalar(
        "INSERT INTO materials (teacher_id, kind, origin, text_status, scope, title)
         VALUES ($1, 'text', 'paste', 'ready', 'personal', 'My text') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let p: i64 = sqlx::query_scalar(
        "INSERT INTO materials (teacher_id, kind, origin, text_status, scope, title)
         VALUES ($1, 'text', 'paste', 'ready', 'platform', 'Platform text') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let q: i64 = sqlx::query_scalar(
        "INSERT INTO materials (teacher_id, kind, origin, text_status, scope, title)
         VALUES ($1, 'text', 'paste', 'ready', 'platform', 'Unlinked platform text') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let w1: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, title, lesson_id)
         VALUES ($1, '{}', '{}', '{}', '{}', 'Water cycle', $2) RETURNING id",
    )
    .bind(a)
    .bind(l)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO material_links (material_id, target_kind, target_id)
         VALUES ($1, 'worksheet', $2)",
    )
    .bind(m)
    .bind(w1)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO material_links (material_id, target_kind, target_id)
         VALUES ($1, 'lesson', $2)",
    )
    .bind(p)
    .bind(l)
    .execute(&app.db)
    .await
    .unwrap();
    let w2: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, remixed_from)
         VALUES ($1, '{}', '{}', '{}', '{}', $2) RETURNING id",
    )
    .bind(b)
    .bind(w1)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let w3: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief)
         VALUES ($1, '{}', '{}', '{}', '{}') RETURNING id",
    )
    .bind(b)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO worksheet_compose_sources (worksheet_id, source_id, blocks)
         VALUES ($1, $2, 1)",
    )
    .bind(w3)
    .bind(w1)
    .execute(&app.db)
    .await
    .unwrap();
    let w4: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, deleted_at)
         VALUES ($1, '{}', '{}', '{}', '{}', now()) RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    for (code, version) in [("GRAPH-C1", 1), ("GRAPH-C1", 2), ("GRAPH-C2", 1)] {
        sqlx::query(
            "INSERT INTO knowledge_items (item_code, category, school_track, title, content, version)
             VALUES ($1, 'curriculum', 'general', $2, 'body', $3)",
        )
        .bind(code)
        .bind(format!("Item {code} v{version}"))
        .bind(version)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let s: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'Graph session') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let t: i64 = sqlx::query_scalar(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, worksheet_id, result)
         VALUES ($1, 1, 'activity', '', 'done', $2, $3) RETURNING id",
    )
    .bind(s)
    .bind(w1)
    .bind(json!({
        "title": "Role play",
        "goals": [{"zh": "g", "curriculum_codes": ["GRAPH-C1", "NOT-A-CODE"]}],
        "steps": []
    }))
    .fetch_one(&app.db)
    .await
    .unwrap();
    let f: i64 = sqlx::query_scalar(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status)
         VALUES ($1, 2, 'activity', '', 'failed') RETURNING id",
    )
    .bind(s)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let r: i64 = sqlx::query_scalar(
        "INSERT INTO community_posts (teacher_id, kind, title, shared_at, share_name)
         VALUES ($1, 'resource', 'Song', now(), 'name') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let pw: i64 = sqlx::query_scalar(
        "INSERT INTO community_posts (teacher_id, kind, title, worksheet_id, shared_at, share_name)
         VALUES ($1, 'worksheet', '', $2, now(), 'name') RETURNING id",
    )
    .bind(a)
    .bind(w1)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO worksheet_resources (worksheet_id, post_id, teacher_id)
         VALUES ($1, $2, $3)",
    )
    .bind(w2)
    .bind(r)
    .bind(b)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO community_saves (teacher_id, post_id) VALUES ($1, $2)")
        .bind(b)
        .bind(pw)
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO community_stickers (post_id, teacher_id, sticker)
         VALUES ($1, $2, 'thank_you')",
    )
    .bind(r)
    .bind(b)
    .execute(&app.db)
    .await
    .unwrap();

    let raw = app
        .send_raw(
            Method::GET,
            "/api/research/graph?scope=all",
            &[("authorization", &format!("Bearer {pi}"))],
            Vec::new(),
        )
        .await;
    assert_eq!(raw.status, StatusCode::OK);
    assert_eq!(
        raw.headers
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let body: Value = serde_json::from_slice(&raw.body).unwrap();
    let nodes: Vec<Value> = body["nodes"].as_array().unwrap().clone();
    let edges: Vec<Value> = body["edges"].as_array().unwrap().clone();
    let by_id: HashMap<String, Value> = nodes
        .iter()
        .map(|n| (n["id"].as_str().unwrap().to_string(), n.clone()))
        .collect();

    let teacher_a = node(&by_id, &format!("teacher:{a}"));
    assert_eq!(teacher_a["kind"], json!("teacher"));
    assert_eq!(teacher_a["label"], json!("T-GRAPH-A"));
    assert_eq!(teacher_a["teacher_id"], json!(a));
    assert!(by_id.contains_key(&format!("teacher:{b}")));
    assert!(!nodes.iter().any(|n| n["label"] == json!("PI-001")));

    let unit = node(&by_id, &format!("unit:{u}"));
    assert_eq!(unit["kind"], json!("unit"));
    assert_eq!(unit["teacher_id"], json!(a));
    let lesson = node(&by_id, &format!("lesson:{l}"));
    assert_eq!(lesson["kind"], json!("lesson"));
    assert_eq!(lesson["teacher_id"], json!(a));

    let own_material = node(&by_id, &format!("material:{m}"));
    assert_eq!(own_material["kind"], json!("own_material"));
    assert_eq!(own_material["teacher_id"], json!(a));
    let platform = node(&by_id, &format!("material:{p}"));
    assert_eq!(platform["kind"], json!("platform_material"));
    assert_eq!(platform["teacher_id"], Value::Null);
    assert!(!by_id.contains_key(&format!("material:{q}")));

    let water = node(&by_id, &format!("worksheet:{w1}"));
    assert_eq!(water["label"], json!("Water cycle"));
    assert_eq!(water["deleted"], json!(false));
    assert_eq!(
        node(&by_id, &format!("worksheet:{w4}"))["deleted"],
        json!(true)
    );

    let activity = node(&by_id, &format!("activity:{t}"));
    assert_eq!(activity["kind"], json!("activity"));
    assert_eq!(activity["label"], json!("Role play"));
    assert_eq!(activity["teacher_id"], json!(a));
    assert!(!by_id.contains_key(&format!("activity:{f}")));

    let curriculum = node(&by_id, "curriculum:GRAPH-C1");
    assert_eq!(curriculum["kind"], json!("curriculum"));
    assert_eq!(curriculum["teacher_id"], Value::Null);
    assert!(!by_id.contains_key("curriculum:GRAPH-C2"));
    assert!(!by_id.contains_key("curriculum:NOT-A-CODE"));

    let resource = node(&by_id, &format!("resource:{r}"));
    assert_eq!(resource["kind"], json!("resource"));
    assert_eq!(resource["teacher_id"], json!(a));
    assert_eq!(resource["deleted"], json!(false));

    let edge_set: HashSet<(String, String, String)> = edges
        .iter()
        .map(|e| {
            (
                e["source"].as_str().unwrap().to_string(),
                e["target"].as_str().unwrap().to_string(),
                e["kind"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let has = |source: &str, target: &str, kind: &str| {
        edge_set.contains(&(source.to_string(), target.to_string(), kind.to_string()))
    };
    assert!(has(&format!("teacher:{a}"), &format!("unit:{u}"), "own"));
    assert!(has(
        &format!("teacher:{a}"),
        &format!("material:{m}"),
        "own"
    ));
    assert!(has(
        &format!("teacher:{a}"),
        &format!("worksheet:{w1}"),
        "own"
    ));
    assert!(has(
        &format!("teacher:{a}"),
        &format!("activity:{t}"),
        "own"
    ));
    assert!(has(
        &format!("teacher:{a}"),
        &format!("resource:{r}"),
        "own"
    ));
    assert!(has(&format!("lesson:{l}"), &format!("unit:{u}"), "belong"));
    assert!(has(
        &format!("worksheet:{w1}"),
        &format!("lesson:{l}"),
        "belong"
    ));
    assert!(has(
        &format!("worksheet:{w1}"),
        &format!("material:{m}"),
        "use"
    ));
    assert!(has(&format!("lesson:{l}"), &format!("material:{p}"), "use"));
    assert!(has(
        &format!("worksheet:{w2}"),
        &format!("resource:{r}"),
        "use"
    ));
    assert!(has(
        &format!("activity:{t}"),
        &format!("worksheet:{w1}"),
        "plan"
    ));
    assert!(has(
        &format!("activity:{t}"),
        "curriculum:GRAPH-C1",
        "aligns"
    ));
    assert!(has(
        &format!("worksheet:{w2}"),
        &format!("worksheet:{w1}"),
        "remix"
    ));
    assert!(has(
        &format!("worksheet:{w3}"),
        &format!("worksheet:{w1}"),
        "compose"
    ));
    assert!(has(
        &format!("teacher:{b}"),
        &format!("worksheet:{w1}"),
        "save"
    ));
    assert!(has(
        &format!("teacher:{b}"),
        &format!("resource:{r}"),
        "sticker"
    ));
    assert!(!edge_set
        .iter()
        .any(|(_, target, _)| target == "curriculum:NOT-A-CODE"));
    for e in &edges {
        assert!(by_id.contains_key(e["source"].as_str().unwrap()));
        assert!(by_id.contains_key(e["target"].as_str().unwrap()));
        assert!(e["created_at"].is_string());
    }
    for n in &nodes {
        assert!(n["created_at"].is_string());
    }

    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM research_access_logs
          WHERE actor_id = $1 AND action = 'graph' AND scope = '{\"scope\":\"all\"}'::jsonb",
    )
    .bind(pi_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(logged, 1);

    let (status, _) = app
        .get("/api/research/graph?scope=all", Some(&token_a))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for path in [
        "/api/research/graph?scope=teacher",
        "/api/research/graph?scope=worksheet",
        "/api/research/graph?scope=school&id=1",
    ] {
        let (status, _) = app.get(path, Some(&pi)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    }
    let (status, _) = app
        .get("/api/research/graph?scope=all&id=1", Some(&pi))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_graph_refuses_more_than_two_thousand_points() {
    let mut app = test_app!();
    let (_token_a, a) = app.teacher_with_id("T-GRAPH-MANY", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    with_reader(&mut app).await;
    sqlx::query(
        "INSERT INTO units (teacher_id, title)
         SELECT $1, 'Unit ' || g FROM generate_series(1, 2000) g",
    )
    .bind(a)
    .execute(&app.db)
    .await
    .unwrap();
    let (status, body) = app.get("/api/research/graph?scope=all", Some(&pi)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(common::err_message(&body).contains("2,000"), "{body}");
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM research_access_logs
          WHERE actor_id = $1 AND action = 'graph'",
    )
    .bind(pi_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(logged, 0);
}

fn ids(body: &Value) -> Vec<String> {
    body["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn a_teacher_or_worksheet_scope_draws_its_part_and_logs_the_id() {
    let mut app = test_app!();
    let (_, a) = app.teacher_with_id("T-SCOPE-A", "general").await;
    let (_, b) = app.teacher_with_id("T-SCOPE-B", "general").await;
    let (_, c) = app.teacher_with_id("T-SCOPE-C", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    with_reader(&mut app).await;
    let sheet = |teacher: i64, from: Option<i64>| {
        let db = app.db.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, remixed_from)
                 VALUES ($1, '{}', '{}', '{}', '{}', $2) RETURNING id",
            )
            .bind(teacher)
            .bind(from)
            .fetch_one(&db)
            .await
            .unwrap()
        }
    };
    // a's worksheet is remixed by b, whose remix c remixes again; c also has one of their own.
    let wa = sheet(a, None).await;
    let wb = sheet(b, Some(wa)).await;
    let wc = sheet(c, Some(wb)).await;
    let other = sheet(c, None).await;

    let (status, body) = app
        .get(
            &format!("/api/research/graph?scope=teacher&id={b}"),
            Some(&pi),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut want = vec![
        format!("teacher:{a}"),
        format!("teacher:{b}"),
        format!("teacher:{c}"),
        format!("worksheet:{wa}"),
        format!("worksheet:{wb}"),
        format!("worksheet:{wc}"),
    ];
    want.sort();
    assert_eq!(
        ids(&body),
        want,
        "b's graph: b's work, what it borrows and who borrows it"
    );
    assert!(!ids(&body).contains(&format!("worksheet:{other}")));

    let (status, body) = app
        .get(
            &format!("/api/research/graph?scope=worksheet&id={wc}"),
            Some(&pi),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        ids(&body),
        want,
        "c's remix: two steps up its line, with the owners"
    );
    let remix: Vec<(String, String)> = body["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "remix")
        .map(|e| {
            (
                e["source"].as_str().unwrap().into(),
                e["target"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        remix,
        vec![
            (format!("worksheet:{wb}"), format!("worksheet:{wa}")),
            (format!("worksheet:{wc}"), format!("worksheet:{wb}")),
        ]
    );

    for path in [
        "/api/research/graph?scope=teacher&id=987654".to_string(),
        "/api/research/graph?scope=worksheet&id=987654".to_string(),
        // The PI is not one of the teachers being studied.
        format!("/api/research/graph?scope=teacher&id={pi_id}"),
    ] {
        let (status, _) = app.get(&path, Some(&pi)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }

    let scopes: Vec<Value> = sqlx::query_scalar(
        "SELECT scope FROM research_access_logs
          WHERE actor_id = $1 AND action = 'graph' ORDER BY id",
    )
    .bind(pi_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        scopes,
        vec![
            serde_json::json!({ "scope": "teacher", "id": b }),
            serde_json::json!({ "scope": "worksheet", "id": wc }),
        ],
        "a scope that is not found is not logged"
    );
}

#[tokio::test]
async fn a_stepwise_worksheet_aligns_with_its_sop_objectives_curriculum_items() {
    let mut app = test_app!();
    let (_, a) = app.teacher_with_id("T-SOP-A", "general").await;
    let pi = app.pi_token().await;
    with_reader(&mut app).await;

    for code in ["E-SOP-1", "E-SOP-2", "E-SOP-3"] {
        sqlx::query(
            "INSERT INTO knowledge_items (item_code, category, school_track, title, content, version)
             VALUES ($1, 'curriculum', 'general', $2, 'body', 1)",
        )
        .bind(code)
        .bind(format!("Item {code}"))
        .execute(&app.db)
        .await
        .unwrap();
    }
    let u: i64 = sqlx::query_scalar(
        "INSERT INTO units (teacher_id, title) VALUES ($1, 'SOP unit') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let l: i64 = sqlx::query_scalar(
        "INSERT INTO lessons (unit_id, title) VALUES ($1, 'SOP lesson') RETURNING id",
    )
    .bind(u)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let sop: i64 = sqlx::query_scalar(
        "INSERT INTO lesson_sop_versions (lesson_id, version_no, content)
         VALUES ($1, 1, $2) RETURNING id",
    )
    .bind(l)
    .bind(json!({"objectives": [
        {"id": "o1", "links": [{"item_code": "E-SOP-1"}, {"item_code": "E-SOP-2"}]},
        {"id": "o2", "links": [{"item_code": "E-SOP-1"}, {"item_code": "NOT-IN-KB"}]}
    ]}))
    .fetch_one(&app.db)
    .await
    .unwrap();
    let stepwise: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, title, lesson_id, source_sop_version_id)
         VALUES ($1, '{}', '{}', '{}', '{}', 'Stepwise sheet', $2, $3) RETURNING id",
    )
    .bind(a)
    .bind(l)
    .bind(sop)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let plain: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief, title, lesson_id)
         VALUES ($1, '{}', '{}', '{}', '{}', 'Plain sheet', $2) RETURNING id",
    )
    .bind(a)
    .bind(l)
    .fetch_one(&app.db)
    .await
    .unwrap();

    let (status, body) = app.get("/api/research/graph?scope=all", Some(&pi)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut aligns: Vec<(String, String)> = body["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "aligns")
        .map(|e| {
            (
                e["source"].as_str().unwrap().to_string(),
                e["target"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    aligns.sort();
    assert_eq!(
        aligns,
        vec![
            (
                format!("worksheet:{stepwise}"),
                "curriculum:E-SOP-1".to_string()
            ),
            (
                format!("worksheet:{stepwise}"),
                "curriculum:E-SOP-2".to_string()
            ),
        ],
        "one edge per code, unknown codes dropped"
    );
    let by_id: HashMap<String, Value> = body["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap().to_string(), n.clone()))
        .collect();
    for code in ["E-SOP-1", "E-SOP-2"] {
        let n = node(&by_id, &format!("curriculum:{code}"));
        assert_eq!(n["kind"], json!("curriculum"));
        assert_eq!(n["teacher_id"], Value::Null);
    }
    assert!(!by_id.contains_key("curriculum:E-SOP-3"));
    assert!(
        !aligns
            .iter()
            .any(|(source, _)| source == &format!("worksheet:{plain}")),
        "a worksheet without a source SOP version aligns with nothing"
    );

    let (status, body) = app
        .get(
            &format!("/api/research/graph?scope=worksheet&id={stepwise}"),
            Some(&pi),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let got = ids(&body);
    assert!(got.contains(&"curriculum:E-SOP-1".to_string()), "{got:?}");
    assert!(got.contains(&"curriculum:E-SOP-2".to_string()), "{got:?}");
}

#[tokio::test]
async fn a_graph_download_is_logged_before_the_file_is_saved() {
    let mut app = test_app!();
    let (token_a, a) = app.teacher_with_id("T-DL-A", "general").await;
    let pi = app.pi_token().await;
    let pi_id: i64 = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    with_reader(&mut app).await;
    let w: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, material, settings, suggested, brief)
         VALUES ($1, '{}', '{}', '{}', '{}') RETURNING id",
    )
    .bind(a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let sha = "ab".repeat(32);
    let upper_sha = "AB".repeat(32);

    let (status, body) = app
        .post(
            "/api/research/graph/exports",
            Some(&pi),
            json!({
                "scope": "worksheet",
                "id": w,
                "format": "png",
                "sha256": sha,
                "nodes": 2,
                "edges": 1,
                "filters": {"until": "2026-09-05", "cross_only": false}
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(body["id"].as_i64().is_some(), "{body}");

    // subject, format, row_count, page_offset, sha256, graph_view, worksheet_id, subject_teacher_id
    type ExportRow = (
        String,
        String,
        i32,
        i32,
        String,
        Value,
        Option<i64>,
        Option<i64>,
    );
    let rows: Vec<ExportRow> =
        sqlx::query_as::<_, ExportRow>(
            "SELECT subject, format, row_count, page_offset, sha256, graph_view, worksheet_id, subject_teacher_id
               FROM research_export_logs WHERE actor_id = $1",
        )
        .bind(pi_id)
        .fetch_all(&app.db)
        .await
        .unwrap();
    assert_eq!(
        rows,
        vec![(
            "graph".to_string(),
            "png".to_string(),
            2,
            0,
            sha.clone(),
            json!({
                "scope": "worksheet",
                "id": w,
                "edges": 1,
                "filters": {"until": "2026-09-05", "cross_only": false}
            }),
            None,
            None,
        )]
    );

    let (status, body) = app
        .post(
            "/api/research/graph/exports",
            Some(&pi),
            json!({
                "scope": "all",
                "format": "svg",
                "sha256": sha,
                "nodes": 3,
                "edges": 0
            }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let view: Value = sqlx::query_scalar(
        "SELECT graph_view FROM research_export_logs
          WHERE actor_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(pi_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(view, json!({"scope": "all", "edges": 0, "filters": null}));

    let bad: Vec<Value> = vec![
        json!({"scope": "all", "format": "pdf", "sha256": sha, "nodes": 1, "edges": 0}),
        json!({"scope": "all", "format": "svg", "sha256": "abc", "nodes": 1, "edges": 0}),
        json!({"scope": "all", "format": "svg", "sha256": upper_sha, "nodes": 1, "edges": 0}),
        json!({"scope": "all", "format": "svg", "sha256": sha, "nodes": -1, "edges": 0}),
        json!({"scope": "all", "format": "svg", "sha256": sha, "nodes": 2001, "edges": 0}),
        json!({"scope": "all", "format": "svg", "sha256": sha, "nodes": 1, "edges": -1}),
        json!({"scope": "all", "format": "svg", "sha256": sha, "nodes": 1, "edges": 0, "filters": "text"}),
        json!({"scope": "worksheet", "format": "svg", "sha256": sha, "nodes": 1, "edges": 0}),
        json!({"scope": "all", "id": 1, "format": "svg", "sha256": sha, "nodes": 1, "edges": 0}),
        json!({"scope": "school", "id": 1, "format": "svg", "sha256": sha, "nodes": 1, "edges": 0}),
    ];
    for body in bad {
        let (status, body) = app
            .post("/api/research/graph/exports", Some(&pi), body)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    for scope in ["worksheet", "teacher"] {
        let (status, body) = app
            .post(
                "/api/research/graph/exports",
                Some(&pi),
                json!({
                    "scope": scope,
                    "id": 987654,
                    "format": "svg",
                    "sha256": sha,
                    "nodes": 1,
                    "edges": 0
                }),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{scope}: {body}");
    }

    let (status, body) = app
        .post(
            "/api/research/graph/exports",
            Some(&token_a),
            json!({
                "scope": "all",
                "format": "svg",
                "sha256": sha,
                "nodes": 1,
                "edges": 0
            }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let logged: i64 =
        sqlx::query_scalar("SELECT count(*) FROM research_export_logs WHERE actor_id = $1")
            .bind(pi_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(logged, 2);
}
