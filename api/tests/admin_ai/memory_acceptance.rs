//! Manual release check for #721. Use an isolated local test database and an approved
//! model only. No chat generation: insert the synthetic turn and await detection directly.
use crate::common;
use manna_api::config::{AiProviderKind, Config};
use manna_api::memory::{candidates, detect, Source};

#[tokio::test]
#[ignore = "requires an approved real model and isolated local PostgreSQL"]
async fn approved_memory_blind2() {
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
    let mut scores = Vec::new();
    let pi = app.pi_token().await;
    for wide in [false, true] {
        let (status, _) = app
            .put(
                "/api/admin/memory-settings",
                Some(&pi),
                serde_json::json!({"enabled": true, "wide_detection": wide}),
            )
            .await;
        assert!(status.is_success());
        let mut asked = [0, 0];
        let mut totals = [0, 0];
        let mut failures = 0;
        let mut prompts = 0;
        for (i, line) in include_str!("../../src/memory/persistent_examples.tsv")
            .lines()
            .filter(|l| l.starts_with("blind2\t"))
            .enumerate()
        {
            let (_, rest) = line.split_once('\t').unwrap();
            let (label, text) = rest.split_once('\t').unwrap();
            let class = usize::from(label == "one_off");
            totals[class] += 1;
            let (_, teacher) = app
                .teacher_with_id(&format!("EVAL-{}-{i}", u8::from(wide)), "general")
                .await;
            let session_id = sqlx::query_scalar("INSERT INTO prep_sessions (teacher_id,title,entry) VALUES ($1,'eval','home') RETURNING id")
                .bind(teacher).fetch_one(&app.db).await.unwrap();
            let turn_id = sqlx::query_scalar("INSERT INTO prep_turns (session_id,seq,kind,request,status) VALUES ($1,1,'chat',$2,'done') RETURNING id")
                .bind(session_id).bind(text).fetch_one(&app.db).await.unwrap();
            let source = Source::PrepTurn {
                session_id,
                turn_id,
                entry: Some("home"),
            };
            let result = detect::detect(&app.state, teacher, &source, text).await;
            let failed: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ai_interactions WHERE teacher_id=$1
                 AND module='teacher_memory_extract' AND (status NOT IN ('shown','blocked') OR error_detail IS NOT NULL))"
            ).bind(teacher).fetch_one(&app.db).await.unwrap();
            let n = candidates::pending(&app.db, teacher, &Default::default())
                .await
                .unwrap()
                .len();
            failures += i32::from(result.is_err() || failed);
            prompts += n;
            asked[class] += i32::from(n > 0);
            println!(
                "wide={wide} row={i} label={label} prompts={n} failed={}",
                result.is_err() || failed
            );
        }
        assert_eq!(totals, [40, 40]);
        println!("wide={wide} asked={asked:?} prompts={prompts} failures={failures}");
        scores.push((asked, failures));
    }
    let (old, new) = (scores[0].0, scores[1].0);
    assert!(scores.iter().all(|s| s.1 == 0));
    assert!(new[0] >= 32 && new[0] > old[0]);
    assert!(new[1] <= 2 && new[1] <= old[1]);
}
