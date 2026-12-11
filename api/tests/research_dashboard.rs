#[macro_use]
mod common;

use std::io::{Cursor, Read};

use axum::http::{Method, StatusCode};
use manna_api::auth::sha256_hex;
use serde_json::{json, Value};
use sqlx::ConnectOptions;

async fn get_id(app: &common::TestApp, token: &str) -> i64 {
    app.get("/api/me", Some(token)).await.1["id"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn the_dashboard_bundles_its_own_shell_behind_security_headers() {
    let assets = std::env::temp_dir().join(format!(
        "manna-research-assets-{}",
        manna_api::auth::new_token()
    ));
    let app = test_app!(|config| config.static_dir = assets.clone());
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("dashboard.html"), "<p>Research shell</p>").unwrap();
    std::fs::write(assets.join("index.html"), "<p>Teacher shell</p>").unwrap();
    let shell = app.send_raw(Method::GET, "/dashboard", &[], vec![]).await;
    assert_eq!(shell.status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(shell.body.clone()).unwrap(),
        "<p>Research shell</p>"
    );
    assert_eq!(shell.header("cache-control"), "no-store");
    assert_eq!(shell.header("x-frame-options"), "DENY");
    let directives: Vec<_> = shell
        .header("content-security-policy")
        .split(';')
        .map(str::trim)
        .collect();
    for expected in [
        "script-src 'self'",
        "connect-src 'self'",
        "frame-ancestors 'none'",
        "img-src 'self' data:",
    ] {
        assert!(directives.contains(&expected), "{directives:?}");
    }
    assert_eq!(
        app.get("/dashboard.html", None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(app.get("/prep", None).await.1, "<p>Teacher shell</p>");
    std::fs::remove_dir_all(assets).unwrap();
}

#[tokio::test]
async fn research_access_is_pi_only_and_fails_closed_without_an_independent_reader() {
    let app = test_app!();
    let teacher = app.teacher("T-RES-AUTH", "general").await;
    let ra = app.teacher("T-RES-RA", "general").await;
    let pi = app.pi_token().await;
    sqlx::query("UPDATE teachers SET role = 'ra' WHERE id = $1")
        .bind(get_id(&app, &ra).await)
        .execute(&app.db)
        .await
        .unwrap();

    for path in [
        "/api/research/session",
        "/api/research/overview",
        "/api/research/teachers",
        "/api/research/teachers/4/worksheets",
        "/api/research/teachers/4/core-assists",
        "/api/research/teachers/4/core-assists/3",
        "/api/research/worksheets/2/timeline",
        "/api/research/worksheets/2/events/model/1",
        "/api/research/worksheets/2/export?format=jsonl",
        "/api/research/graph?scope=all",
    ] {
        assert_eq!(
            app.get(path, None).await.0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
        for token in [&teacher, &ra] {
            assert_eq!(
                app.get(path, Some(token)).await.0,
                StatusCode::FORBIDDEN,
                "{path}"
            );
        }
        assert_eq!(
            app.get(path, Some(&pi)).await.0,
            StatusCode::SERVICE_UNAVAILABLE,
            "{path}"
        );
    }

    sqlx::query(
        "UPDATE sessions SET created_at = now() - interval '13 hours' WHERE token_hash = $1",
    )
    .bind(sha256_hex(&pi))
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(app.get("/api/me", Some(&pi)).await.0, StatusCode::OK);
    let res = app
        .send_raw(
            Method::GET,
            "/api/research/session",
            &[("authorization", &format!("Bearer {pi}"))],
            vec![],
        )
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert_eq!(res.header("cache-control"), "no-store");
}

#[tokio::test]
async fn the_reader_serves_real_history_and_writes_audit_and_checksum_rows() {
    let mut app = test_app!();
    let owner = app.teacher("T-RES-HISTORY", "general").await;
    let pi = app.pi_token().await;
    let owner_id = get_id(&app, &owner).await;
    let actor_id = get_id(&app, &pi).await;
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
    let writer_url = opts.to_url_lossy();
    assert!(
        manna_api::research::connect_reader(writer_url.as_str(), &app.db)
            .await
            .is_err()
    );
    let reader_url = opts
        .as_ref()
        .clone()
        .username(&role)
        .password("test-only-dashboard")
        .to_url_lossy();
    let reader = manna_api::research::connect_reader(reader_url.as_str(), &app.db)
        .await
        .unwrap();
    for statement in [
        "SELECT * FROM public.teachers",
        "SELECT * FROM public.sessions",
        "SELECT * FROM public.identity_map",
        "SELECT * FROM public.login_tickets",
        "SELECT * FROM public.research_access_logs",
        "INSERT INTO research.teachers (id) VALUES (1)",
    ] {
        assert!(
            sqlx::query(statement).execute(&reader).await.is_err(),
            "{statement}"
        );
    }
    let mut state = app.state.clone();
    state.research_db = Some(reader.clone());
    app.app = manna_api::build_app(state);

    let (status, worksheet) = app.post("/api/worksheets", Some(&owner), json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{worksheet}");
    let id = worksheet["id"].as_i64().unwrap();
    let marker = "<img src=x onerror=alert(1)>";
    let interaction: i64 = sqlx::query_scalar(
        "INSERT INTO ai_interactions (teacher_id, worksheet_id, module, input_snapshot, provider, model,
                    status, output, usage) VALUES ($1, $2, 'worksheet_tasks', $3, 'fake', 'fixture',
                    'shown', $4, $5) RETURNING id",
    ).bind(owner_id).bind(id)
      .bind(json!({ "prompt": { "system": "Research fixture", "user": marker } }))
      .bind(json!({ "topic": marker }))
      .bind(json!({ "prompt_tokens": 35, "completion_tokens": 17 }))
      .fetch_one(&app.db).await.unwrap();
    // A pre-migration model record can be inferred only within this teacher's worksheet job.
    sqlx::query(
        "INSERT INTO worksheet_jobs (worksheet_id, teacher_id, run_no, step, status, started_at, finished_at)
         VALUES ($1,$2,1,'tasks','done',now()-interval '3 minutes',now()-interval '1 minute')",
    ).bind(id).bind(owner_id).execute(&app.db).await.unwrap();
    sqlx::query(
        "INSERT INTO ai_interactions (teacher_id,module,input_snapshot,provider,model,status,created_at)
         VALUES ($1,'worksheet_tasks','{}','fake','fixture','shown',now()-interval '2 minutes')",
    ).bind(owner_id).execute(&app.db).await.unwrap();

    assert_eq!(
        app.delete(&format!("/api/worksheets/{id}"), Some(&owner))
            .await
            .0,
        StatusCode::OK
    );
    // #287: no start year yet → the research columns are null and the old bracket is listed.
    let save_prefs =
        |answers: Value| json!({ "answers": answers, "skipped": false, "source": "settings" });
    let (status, _) = app
        .put(
            "/api/me/preferences",
            Some(&owner),
            save_prefs(json!({ "experience": "3-9" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, teachers) = app.get("/api/research/teachers", Some(&pi)).await;
    assert_eq!(teachers["items"][0]["experience_years"], Value::Null);
    assert_eq!(teachers["items"][0]["exp_talis"], Value::Null);
    assert_eq!(teachers["items"][0]["experience_legacy"], "3-9");
    // Started nine academic years ago with one year away: 8 years of teaching now.
    let now = manna_api::preferences::current_academic_year();
    let (status, saved) = app
        .put(
            "/api/me/preferences",
            Some(&owner),
            save_prefs(json!({ "teaching_start_year": now - 9, "teaching_break_years": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (_, teachers) = app.get("/api/research/teachers", Some(&pi)).await;
    assert_eq!(teachers["items"][0]["research_id"], "T-RES-HISTORY");
    assert!(teachers["items"][0].get("name").is_none());
    let experience = &teachers["items"][0];
    assert_eq!(experience["teaching_start_year"], now - 9);
    assert_eq!(experience["teaching_break_years"], 1);
    assert_eq!(experience["experience_years"], 8);
    assert_eq!(
        (
            &experience["exp_talis"],
            &experience["exp_vitae"],
            &experience["exp_10yr"]
        ),
        (&json!("6+"), &json!("8-15"), &json!("0-10"))
    );
    assert_eq!(experience["experience_legacy"], Value::Null);
    let (_, worksheets) = app
        .get(
            &format!("/api/research/teachers/{owner_id}/worksheets"),
            Some(&pi),
        )
        .await;
    assert_eq!(worksheets["items"][0]["id"], id);
    assert!(worksheets["items"][0]["deleted_at"].is_string());
    assert_eq!(worksheets["items"][0]["model_count"], 1);
    assert_eq!(worksheets["items"][0]["estimated_model_count"], 1);

    let endpoint = format!("/api/research/worksheets/{id}");
    let (status, timeline) = app
        .get(&format!("{endpoint}/timeline?limit=1"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{timeline}");
    assert_eq!(timeline["items"][0]["estimated"], true);
    assert_eq!(timeline["next_offset"], 1);
    assert!(timeline["items"][0].get("details").is_none());
    let (status, detail) = app
        .get(&format!("{endpoint}/events/model/{interaction}"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["details"]["prompt"]["user"], marker);
    assert_eq!(detail["details"]["usage"]["completion_tokens"], 17);
    let (_, overview) = app.get("/api/research/overview", Some(&pi)).await;
    assert_eq!(overview["worksheets"], 1);
    assert_eq!(overview["estimated_calls"], 1);

    for ext in ["csv", "xlsx", "jsonl"] {
        let headers = [("authorization", format!("Bearer {pi}"))];
        let raw = app
            .send_raw(
                Method::GET,
                &format!("{endpoint}/export?format={ext}&offset=0&limit=200"),
                &[(headers[0].0, headers[0].1.as_str())],
                vec![],
            )
            .await;
        assert_eq!(
            raw.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&raw.body)
        );
        assert_eq!(raw.header("cache-control"), "no-store");
        assert_eq!(raw.header("x-content-sha256"), sha256_hex(&raw.body));
        assert!(raw
            .header("content-disposition")
            .ends_with(&format!(".{ext}\"")));
        if ext == "jsonl" {
            let records: Vec<Value> = String::from_utf8_lossy(&raw.body)
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(records[0]["export"]["exported_by"], "PI-001");
            assert_eq!(records[0]["export"]["teacher"]["experience_years"], 8);
            assert_eq!(records[0]["export"]["teacher"]["exp_vitae"], "8-15");
            assert!(records
                .iter()
                .any(|row| row["details"]["prompt"]["user"] == marker));
        } else if ext == "xlsx" {
            let mut zip = zip::ZipArchive::new(Cursor::new(&raw.body)).unwrap();
            let mut sheet = String::new();
            zip.by_name("xl/worksheets/sheet1.xml")
                .unwrap()
                .read_to_string(&mut sheet)
                .unwrap();
            assert!(sheet.contains("inlineStr"));
            assert!(sheet.contains("PI-001"));
        } else {
            let text = String::from_utf8_lossy(&raw.body);
            let mut lines = text.lines();
            assert!(lines.next().unwrap().ends_with(
                "exported_at,teaching_start_year,teaching_break_years,experience_years,exp_talis,exp_vitae,exp_10yr"
            ));
            assert!(lines
                .next()
                .unwrap()
                .ends_with(&format!(",{},1,8,6+,8-15,0-10", now - 9)));
            assert!(!text.contains(marker));
        }
    }
    assert_eq!(
        app.get(
            &format!("{endpoint}/export?format=jsonl&limit=501"),
            Some(&pi)
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let log: Vec<(String, Value)> = sqlx::query_as(
        "SELECT action, scope FROM research_access_logs WHERE actor_id = $1 ORDER BY id",
    )
    .bind(actor_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(log
        .iter()
        .any(|(action, scope)| action == "event" && scope["event_id"] == interaction));
    let exports: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM research_export_logs WHERE actor_id = $1 AND worksheet_id = $2 AND length(sha256) = 64",
    ).bind(actor_id).bind(id).fetch_one(&app.db).await.unwrap();
    assert_eq!(exports, 3);

    reader.close().await;
    sqlx::query(&format!("DROP OWNED BY {role}"))
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query(&format!("DROP ROLE {role}"))
        .execute(&app.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn revision_help_appears_on_applicable_converted_worksheets_once() {
    let app = test_app!();
    let owner = app.teacher("T-RES-REVISION", "general").await;
    let other = app.teacher("T-RES-OTHER", "general").await;
    let owner_id = get_id(&app, &owner).await;
    let other_id = get_id(&app, &other).await;
    let mut worksheets = Vec::new();
    for _ in 0..3 {
        let (status, worksheet) = app.post("/api/worksheets", Some(&owner), json!({})).await;
        assert_eq!(status, StatusCode::CREATED);
        worksheets.push(worksheet["id"].as_i64().unwrap());
    }
    let review: i64 = sqlx::query_scalar(
        "INSERT INTO draft_reviews (teacher_id,title,passage,passage_seq,class_profile)
         VALUES ($1,'draft','{}',1,'') RETURNING id",
    )
    .bind(owner_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    for version in 1..=3 {
        sqlx::query(
            "INSERT INTO draft_review_versions (review_id,version_no,blocks) VALUES ($1,$2,'[]')",
        )
        .bind(review)
        .bind(version)
        .execute(&app.db)
        .await
        .unwrap();
    }
    for (version, worksheet) in [
        (1, worksheets[0]),
        (2, worksheets[1]),
        (3, worksheets[2]),
        (3, worksheets[2]),
    ] {
        sqlx::query("INSERT INTO draft_review_conversions (review_id,version_no,worksheet_id) VALUES ($1,$2,$3)")
            .bind(review).bind(version).bind(worksheet).execute(&app.db).await.unwrap();
    }
    let payload = json!({"review_id": review, "version_no": 2, "check_id": 42,
                         "item_id": "1", "mode": "direction", "worksheet_id": null});
    let insert = |teacher: i64, event: &'static str, payload: Value, worksheet: Option<i64>| {
        sqlx::query_scalar::<_, i64>("INSERT INTO usage_logs (teacher_id,event,payload,worksheet_id) VALUES ($1,$2,$3,$4) RETURNING id")
            .bind(teacher).bind(event).bind(payload).bind(worksheet)
    };
    let before = insert(
        owner_id,
        "draft_review_revision_help",
        payload.clone(),
        None,
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    let linked = insert(
        owner_id,
        "draft_review_revision_help",
        payload.clone(),
        Some(worksheets[1]),
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    let wrong_teacher = insert(
        other_id,
        "draft_review_revision_help",
        payload.clone(),
        None,
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    let other_event = insert(owner_id, "other_event", payload, None)
        .fetch_one(&app.db)
        .await
        .unwrap();
    insert(
        owner_id,
        "draft_review_revision_help",
        json!({"review_id":"bad","version_no":"bad"}),
        None,
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    let rows: Vec<(i64, i64, Value)> = sqlx::query_as(
        "SELECT worksheet_id,event_id,details FROM research.timeline
         WHERE kind='operation' AND event_id = ANY($1) ORDER BY worksheet_id,event_id",
    )
    .bind(vec![before, linked, wrong_teacher, other_event])
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(
        rows.iter()
            .filter(|row| row.1 == before)
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        vec![worksheets[1], worksheets[2]]
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row.1 == linked)
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        vec![worksheets[1]]
    );
    assert_eq!(rows[0].2["mode"], "direction");
}

/// The columns the CoRe export lists, in the contract's order.
const CORE_CELL_COLUMNS: [&str; 20] = [
    "teacher_research_id",
    "unit_id",
    "unit_title",
    "core_version_id",
    "phase",
    "version_no",
    "core_focus_id",
    "question_id",
    "event",
    "event_id",
    "at",
    "level",
    "example_code",
    "example_version",
    "follow_up_id",
    "text",
    "answer_revision_id",
    "answer_version",
    "exported_by",
    "exported_at",
];

/// The independent read-only pool the research routes read through, and the role it logs in as.
async fn research_reader(app: &common::TestApp) -> (sqlx::PgPool, String) {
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
    let pool = manna_api::research::connect_reader(reader_url.as_str(), &app.db)
        .await
        .unwrap();
    (pool, role)
}

/// Removes the reader role again; the throwaway database goes away with the test.
async fn drop_research_reader(app: &common::TestApp, role: &str) {
    sqlx::query(&format!("DROP OWNED BY {role}"))
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query(&format!("DROP ROLE {role}"))
        .execute(&app.db)
        .await
        .unwrap();
}

/// Writes one CoRe cell (Q1) for `token` and asks Manna for help with it at layer 1, so the
/// research export has an `answer_saved` and a `help_layer` event for that cell.
async fn core_cell_with_help(app: &common::TestApp, token: &str) -> (i64, i64) {
    let unit = app.create_unit(token, "植物的光合作用").await;
    let (status, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(token),
            json!({ "focuses": [{ "position": 1, "big_idea": "植物的光合作用", "responses": {
                "Q1": { "answer": "先讓學生分享自己曬過太陽的經驗，再引入光合作用的說法。",
                        "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{core}");
    let focus_id = core["focuses"][0]["id"].as_i64().unwrap();
    let (status, assist) = app
        .post(
            "/api/core/assist",
            Some(token),
            json!({ "unit_id": unit, "focus_id": focus_id, "question_id": "Q1", "level": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{assist}");
    (unit, focus_id)
}

#[tokio::test]
async fn core_export_lists_a_teachers_cell_events() {
    let mut app = test_app!();
    let teacher = app.teacher("T-RES-CORE", "general").await;
    let pi = app.pi_token().await;
    let teacher_id = get_id(&app, &teacher).await;
    let pi_id = get_id(&app, &pi).await;
    let (unit, focus_id) = core_cell_with_help(&app, &teacher).await;
    let (reader, role) = research_reader(&app).await;
    let mut state = app.state.clone();
    state.research_db = Some(reader.clone());
    app.app = manna_api::build_app(state);

    let endpoint = format!("/api/research/teachers/{teacher_id}/core-export");
    let headers = [("authorization", format!("Bearer {pi}"))];
    let raw = app
        .send_raw(
            Method::GET,
            &format!("{endpoint}?format=csv&offset=0&limit=200"),
            &[(headers[0].0, headers[0].1.as_str())],
            vec![],
        )
        .await;
    assert_eq!(
        raw.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&raw.body)
    );
    assert_eq!(raw.header("cache-control"), "no-store");
    assert_eq!(raw.header("x-content-sha256"), sha256_hex(&raw.body));
    let body = String::from_utf8_lossy(&raw.body).into_owned();
    let body = body.strip_prefix('\u{feff}').unwrap_or(&body);
    let mut csv_reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(body.as_bytes());
    let mut records = csv_reader.records();
    let header: Vec<String> = records
        .next()
        .expect("the CSV header row")
        .unwrap()
        .iter()
        .map(str::to_owned)
        .collect();
    let listed: Vec<&str> = header.iter().map(String::as_str).collect();
    assert_eq!(listed, CORE_CELL_COLUMNS, "{header:?}");
    let rows: Vec<Vec<String>> = records
        .map(|record| {
            record
                .unwrap()
                .iter()
                .map(str::to_owned)
                .collect::<Vec<String>>()
        })
        .collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|listed| listed == name)
            .unwrap_or_else(|| panic!("the export has no {name} column"))
    };
    let saved = rows
        .iter()
        .find(|row| row[column("event")] == "answer_saved")
        .expect("an answer_saved row");
    assert_eq!(saved[column("teacher_research_id")], "T-RES-CORE");
    assert_eq!(saved[column("unit_id")], unit.to_string());
    assert_eq!(saved[column("core_focus_id")], focus_id.to_string());
    assert_eq!(saved[column("question_id")], "Q1");
    assert_eq!(saved[column("answer_version")], "1");
    let help = rows
        .iter()
        .find(|row| row[column("event")] == "help_layer")
        .expect("a help_layer row");
    assert_eq!(help[column("question_id")], "Q1");
    assert_eq!(help[column("level")], "1");
    assert_eq!(help[column("answer_version")], "1");

    let logs: Vec<(String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT subject, subject_teacher_id, worksheet_id FROM research_export_logs
          WHERE actor_id = $1 ORDER BY id",
    )
    .bind(pi_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(
        logs.iter()
            .any(|(subject, teacher, worksheet)| subject == "core"
                && *teacher == Some(teacher_id)
                && worksheet.is_none()),
        "{logs:?}"
    );

    let raw = app
        .send_raw(
            Method::GET,
            &format!("{endpoint}?format=jsonl&offset=0&limit=200"),
            &[(headers[0].0, headers[0].1.as_str())],
            vec![],
        )
        .await;
    assert_eq!(
        raw.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&raw.body)
    );
    let first = String::from_utf8_lossy(&raw.body)
        .lines()
        .next()
        .expect("the export header line")
        .to_owned();
    let meta: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(meta["export"]["teacher_research_id"], json!("T-RES-CORE"));

    reader.close().await;
    drop_research_reader(&app, &role).await;
}

#[tokio::test]
async fn core_export_needs_the_pi_and_pages() {
    let mut app = test_app!();
    let teacher = app.teacher("T-RES-CORE-PAGE", "general").await;
    let pi = app.pi_token().await;
    let teacher_id = get_id(&app, &teacher).await;
    core_cell_with_help(&app, &teacher).await;
    let (reader, role) = research_reader(&app).await;
    let mut state = app.state.clone();
    state.research_db = Some(reader.clone());
    app.app = manna_api::build_app(state);

    let endpoint = format!("/api/research/teachers/{teacher_id}/core-export");
    assert_eq!(
        app.get(&format!("{endpoint}?format=csv"), None).await.0,
        StatusCode::UNAUTHORIZED,
        "the export needs a session"
    );
    assert_eq!(
        app.get(&format!("{endpoint}?format=csv"), Some(&teacher))
            .await
            .0,
        StatusCode::FORBIDDEN,
        "a teacher's own session is not enough"
    );
    let headers = [("authorization", format!("Bearer {pi}"))];
    let raw = app
        .send_raw(
            Method::GET,
            &format!("{endpoint}?format=csv&limit=1"),
            &[(headers[0].0, headers[0].1.as_str())],
            vec![],
        )
        .await;
    assert_eq!(
        raw.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&raw.body)
    );
    assert_eq!(raw.header("x-next-offset"), "1");
    assert_eq!(
        app.get(&format!("{endpoint}?format=xlsx"), Some(&pi))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let missing: i64 = sqlx::query_scalar("SELECT coalesce(max(id), 0) + 500 FROM teachers")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(
        app.get(
            &format!("/api/research/teachers/{missing}/core-export?format=csv"),
            Some(&pi)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    reader.close().await;
    drop_research_reader(&app, &role).await;
}
