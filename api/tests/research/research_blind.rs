//! 模型比較 (blind model comparison) API tests (#617).

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::json;

/// The research reader and a PI's token (the research routes need a recent login).
async fn research_pi(app: &mut common::TestApp) -> String {
    app.with_research_reader().await;
    app.pi_token().await
}

/// A round with two models, in position order.
async fn round_with_two_models(app: &common::TestApp) -> (i64, i64, i64) {
    // Any account starts the round; the PI's is the first one.
    let actor: i64 = sqlx::query_scalar("SELECT min(id) FROM teachers")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let test_id: i64 = sqlx::query_scalar(
        "INSERT INTO blind_model_tests (actor_id, settings, ok, latency_ms)
         VALUES ($1, '{}', true, 900) RETURNING id",
    )
    .bind(actor)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let round_id: i64 = sqlx::query_scalar(
        "INSERT INTO blind_rounds (started_by, started_at)
         VALUES ($1, now() - interval '6 days') RETURNING id",
    )
    .bind(actor)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let model_a: i64 = sqlx::query_scalar(
        "INSERT INTO blind_round_models (round_id, position, settings, provider, model, weight, test_id)
         VALUES ($1, 1, '{}', 'fake', 'blind-a', 1, $2) RETURNING id",
    )
    .bind(round_id)
    .bind(test_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let model_b: i64 = sqlx::query_scalar(
        "INSERT INTO blind_round_models (round_id, position, settings, provider, model, weight, test_id)
         VALUES ($1, 2, '{}', 'fake', 'blind-b', 1, $2) RETURNING id",
    )
    .bind(round_id)
    .bind(test_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    (round_id, model_a, model_b)
}

#[tokio::test]
async fn the_comparison_counts_each_model() {
    let mut app = test_app!();
    let pi = research_pi(&mut app).await;
    let (_t1, t1) = app.teacher_with_id("T-BLD-C1", "general").await;
    let (_t2, t2) = app.teacher_with_id("T-BLD-C2", "general").await;
    let (_t3, t3) = app.teacher_with_id("T-BLD-C3", "general").await;
    let (round_id, model_a, model_b) = round_with_two_models(&app).await;
    // model A: two teachers, scores 5 and 3.
    let s1: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'C1') RETURNING id",
    )
    .bind(t1)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(s1)
    .bind(round_id)
    .bind(model_a)
    .bind(t1)
    .execute(&app.db)
    .await
    .unwrap();
    let turn1: i64 = sqlx::query_scalar(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, created_at, finished_at, blind_model_id)
         VALUES ($1, 1, 'worksheet', 'r', 'done', now() - interval '10 minutes', now() - interval '9 minutes', $2)
         RETURNING id",
    )
    .bind(s1)
    .bind(model_a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_turn_ratings (turn_id, teacher_id, score, reasons, shown_at, rated_at)
         SELECT $1, s.teacher_id, 5, '{}', now(), now()
           FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id WHERE t.id = $1",
    )
    .bind(turn1)
    .execute(&app.db)
    .await
    .unwrap();
    let s2: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'C2') RETURNING id",
    )
    .bind(t2)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(s2)
    .bind(round_id)
    .bind(model_a)
    .bind(t2)
    .execute(&app.db)
    .await
    .unwrap();
    let turn2: i64 = sqlx::query_scalar(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, created_at, finished_at, blind_model_id)
         VALUES ($1, 1, 'worksheet', 'r', 'done', now() - interval '10 minutes', now() - interval '9 minutes', $2)
         RETURNING id",
    )
    .bind(s2)
    .bind(model_a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_turn_ratings (turn_id, teacher_id, score, reasons, shown_at, rated_at)
         SELECT $1, s.teacher_id, 3, '{}', now(), now()
           FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id WHERE t.id = $1",
    )
    .bind(turn2)
    .execute(&app.db)
    .await
    .unwrap();
    // model B: one failed turn, no rating.
    let s3: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'C3') RETURNING id",
    )
    .bind(t3)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(s3)
    .bind(round_id)
    .bind(model_b)
    .bind(t3)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, created_at, finished_at, blind_model_id)
         VALUES ($1, 1, 'worksheet', 'r', 'failed', now() - interval '10 minutes', now() - interval '9 minutes', $2)",
    )
    .bind(s3)
    .bind(model_b)
    .execute(&app.db)
    .await
    .unwrap();
    // The turns' AI calls: turn 1 made its text with its model, plus a picture and the SIOP judge
    // on other models (neither is a mismatch, neither counts as its tokens); turn 2's text came
    // from another model, which is the mismatch the page warns about.
    for (turn, teacher, module, model) in [
        (turn1, t1, "worksheet_tasks", "blind-a"),
        (turn1, t1, "worksheet_image", "image-model"),
        (turn1, t1, "siop_selfcheck", "platform-model"),
        (turn2, t2, "worksheet_tasks", "platform-model"),
    ] {
        sqlx::query(
            "INSERT INTO ai_interactions
                (teacher_id, module, input_snapshot, provider, model, status, prep_turn_id, usage)
             VALUES ($1, $2, '{}', 'fake', $3, 'shown', $4,
                     '{\"prompt_tokens\": 10, \"completion_tokens\": 5}')",
        )
        .bind(teacher)
        .bind(module)
        .bind(model)
        .bind(turn)
        .execute(&app.db)
        .await
        .unwrap();
    }

    let (status, body) = app
        .get(&format!("/api/research/blind/rounds/{round_id}"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let models = body["models"].as_array().unwrap();
    assert_eq!(models.len(), 2);
    let a = &models[0];
    let b = &models[1];
    assert_eq!(a["teachers"].as_i64(), Some(2));
    assert_eq!(a["sessions"].as_i64(), Some(2));
    assert_eq!(a["results"].as_i64(), Some(2));
    assert_eq!(a["failed_rate"].as_f64(), Some(0.0));
    assert_eq!(a["score_mean"].as_f64(), Some(4.0));
    assert_eq!(a["score_counts"], json!([0, 0, 1, 0, 1]));
    assert_eq!(a["ratings"].as_i64(), Some(2));
    assert_eq!(a["enough"].as_bool(), Some(false));
    assert_eq!(a["mismatched"].as_i64(), Some(1), "{a}");
    assert_eq!(a["tokens"].as_i64(), Some(30), "{a}");
    assert!(b["score_mean"].is_null());
    let logged: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM research_access_logs
          WHERE action = 'blind_compare' AND scope ->> 'round_id' = $1)",
    )
    .bind(round_id.to_string())
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(logged);
}

#[tokio::test]
async fn staff_and_excluded_turns_are_left_out_by_default() {
    let mut app = test_app!();
    let pi = research_pi(&mut app).await;
    let (_t1, t1) = app.teacher_with_id("T-BLD-S1", "general").await;
    let (_t2, t2) = app.teacher_with_id("T-BLD-S2", "general").await;
    let (_t3, t3) = app.teacher_with_id("T-BLD-S3", "general").await;
    sqlx::query("UPDATE teachers SET role = 'pi' WHERE id = $1")
        .bind(t2)
        .execute(&app.db)
        .await
        .unwrap();
    let (round_id, model_a, _model_b) = round_with_two_models(&app).await;
    for (teacher, title, excluded, score) in [
        (t1, "S1", false, 5),
        (t2, "S2", false, 4),
        (t3, "S3", true, 3),
    ] {
        let s: i64 = sqlx::query_scalar(
            "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, $2) RETURNING id",
        )
        .bind(teacher)
        .bind(title)
        .fetch_one(&app.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(s)
        .bind(round_id)
        .bind(model_a)
        .bind(teacher)
        .execute(&app.db)
        .await
        .unwrap();
        let turn: i64 = sqlx::query_scalar(
            "INSERT INTO prep_turns (session_id, seq, kind, request, status, created_at, finished_at, blind_model_id, blind_excluded)
             VALUES ($1, 1, 'worksheet', 'r', 'done', now() - interval '10 minutes', now() - interval '9 minutes', $2, $3)
             RETURNING id",
        )
        .bind(s)
        .bind(model_a)
        .bind(excluded)
        .fetch_one(&app.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO prep_turn_ratings (turn_id, teacher_id, score, reasons, shown_at, rated_at)
             SELECT $1, s.teacher_id, $2, '{}', now(), now()
               FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id WHERE t.id = $1",
        )
        .bind(turn)
        .bind(score)
        .execute(&app.db)
        .await
        .unwrap();
    }

    let (status, body) = app
        .get(&format!("/api/research/blind/rounds/{round_id}"), Some(&pi))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let a = &body["models"][0];
    // default: only the teacher counts (the pi-role teacher is staff, the excluded turn is out).
    assert_eq!(a["results"].as_i64(), Some(1));
    assert_eq!(a["teachers"].as_i64(), Some(1));
    assert_eq!(a["ratings"].as_i64(), Some(1));

    let (status, body) = app
        .get(
            &format!("/api/research/blind/rounds/{round_id}?include_staff=true"),
            Some(&pi),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let a = &body["models"][0];
    // include_staff: the pi-role teacher counts too; the excluded turn still does not.
    assert_eq!(a["results"].as_i64(), Some(2));
    assert_eq!(a["teachers"].as_i64(), Some(2));
    assert_eq!(a["ratings"].as_i64(), Some(2));
}

#[tokio::test]
async fn comments_and_csv_use_research_ids_only() {
    let mut app = test_app!();
    let pi = research_pi(&mut app).await;
    let (_token, t1) = app.teacher_with_id("T-BLD-X1", "general").await;
    sqlx::query("UPDATE teachers SET display_name = 'Secret Teacher Name' WHERE id = $1")
        .bind(t1)
        .execute(&app.db)
        .await
        .unwrap();
    let (round_id, model_a, _model_b) = round_with_two_models(&app).await;
    let s: i64 = sqlx::query_scalar(
        "INSERT INTO prep_sessions (teacher_id, title) VALUES ($1, 'X1') RETURNING id",
    )
    .bind(t1)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(s)
    .bind(round_id)
    .bind(model_a)
    .bind(t1)
    .execute(&app.db)
    .await
    .unwrap();
    let turn: i64 = sqlx::query_scalar(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, created_at, finished_at, blind_model_id)
         VALUES ($1, 1, 'worksheet', 'r', 'done', now() - interval '10 minutes', now() - interval '9 minutes', $2)
         RETURNING id",
    )
    .bind(s)
    .bind(model_a)
    .fetch_one(&app.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO prep_turn_ratings (turn_id, teacher_id, score, reasons, comment, shown_at, rated_at)
         SELECT $1, s.teacher_id, 5, '{}', 'Great worksheet', now(), now()
           FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id WHERE t.id = $1",
    )
    .bind(turn)
    .execute(&app.db)
    .await
    .unwrap();

    let (status, body) = app
        .get(
            &format!("/api/research/blind/rounds/{round_id}/models/{model_a}/comments"),
            Some(&pi),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let items = body.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["research_id"], "T-BLD-X1");
    assert_eq!(items[0]["comment"], "Great worksheet");
    assert!(!body.to_string().contains("Secret Teacher Name"));

    let res = app
        .send_raw(
            Method::GET,
            &format!("/api/research/blind/rounds/{round_id}/export"),
            &[("authorization", &format!("Bearer {pi}"))],
            vec![],
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let csv = String::from_utf8(res.body.clone()).unwrap();
    assert!(!csv.contains("comment"));
    assert!(!csv.contains("Great worksheet"));
    assert!(!csv.contains("Secret Teacher Name"));

    let res = app
        .send_raw(
            Method::GET,
            &format!("/api/research/blind/rounds/{round_id}/export?comments=true"),
            &[("authorization", &format!("Bearer {pi}"))],
            vec![],
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let csv = String::from_utf8(res.body.clone()).unwrap();
    assert!(csv.contains("comment"));
    assert!(csv.contains("Great worksheet"));
    assert!(!csv.contains("Secret Teacher Name"));
}

#[tokio::test]
async fn only_the_pi_reads_the_comparison() {
    let mut app = test_app!();
    let pi = research_pi(&mut app).await;
    let teacher = app.teacher("T-BLD-P1", "general").await;
    let (round_id, _model_a, _model_b) = round_with_two_models(&app).await;
    let paths = vec![
        "/api/research/blind/rounds".to_string(),
        format!("/api/research/blind/rounds/{round_id}"),
        format!("/api/research/blind/rounds/{round_id}/models/1/comments"),
        format!("/api/research/blind/rounds/{round_id}/export"),
    ];
    for path in paths {
        assert_eq!(
            app.get(&path, Some(&teacher)).await.0,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    assert_eq!(
        app.get("/api/research/blind/rounds/999999", Some(&pi))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(
            "/api/research/blind/rounds/999999/models/1/comments",
            Some(&pi)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get("/api/research/blind/rounds/999999/export", Some(&pi))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}
