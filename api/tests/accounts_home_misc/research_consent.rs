//! 研究說明與研究同意 (docs/API.md「研究說明與研究同意」): the PI publishes versions that are never
//! changed, every account answers once and may change her mind, and registering records the
//! 服務條款 and the answer given there. What the exports do with it is in `tests/research`.
use crate::common;

use std::sync::Arc;

use axum::http::StatusCode;
use manna_api::google_login::FakeGoogle;
use serde_json::{json, Value};

use common::{err_message, google, TestApp};

const ADMIN: &str = "/api/admin/research-statements";
const PUBLIC: &str = "/api/research-statement";
const MINE: &str = "/api/me/research-consent";
const UNKNOWN_VERSION: &str = "找不到這一版研究說明，請重新整理頁面再選一次。";

async fn get(app: &TestApp, token: Option<&str>, path: &str) -> Value {
    let (s, v) = app.get(path, token).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// Every recorded decision, oldest first: research id, version, agreed, source.
async fn decisions(app: &TestApp) -> Vec<(String, i32, bool, String)> {
    sqlx::query_as(
        "SELECT t.research_id, s.version_no, c.agreed, c.source
           FROM research_consents c JOIN teachers t ON t.id = c.teacher_id
           JOIN research_statements s ON s.id = c.statement_id ORDER BY c.id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn publishing_adds_versions_and_anyone_reads_the_newest() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let me = app.teacher("T-RC-READ", "general").await;

    // Nothing published: nobody has anything to answer.
    assert_eq!(
        get(&app, None, PUBLIC).await,
        json!({ "statement": Value::Null })
    );
    assert_eq!(
        get(&app, Some(&me), MINE).await,
        json!({ "status": "pending", "decided_at": null, "version_no": null, "statement": null })
    );
    assert_eq!(
        get(&app, Some(&pi), ADMIN).await,
        json!({ "items": [], "counts": { "agreed": 0, "declined": 0, "pending": 2 } })
    );

    let publish = |body: String| app.post(ADMIN, Some(&pi), json!({ "body": body }));
    let (s, first) = publish("  第一版\r\n第二行\n".into()).await;
    assert_eq!(s, StatusCode::CREATED, "{first}");
    assert_eq!(first["version_no"], 1);
    assert_eq!(first["body"], "第一版\n第二行");
    assert_eq!(first["published_by"], "PI-001");
    let (s, v) = publish("第一版\n第二行".into()).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_message(&v), "內容和目前這一版相同，不用再發布。");

    for (body, message) in [
        (" \n　".to_string(), "請填研究說明的內容。"),
        ("字".repeat(10_001), "研究說明最多 10000 個字。"),
    ] {
        let (s, v) = publish(body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(err_message(&v), message);
    }
    let (s, second) = publish("字".repeat(10_000)).await;
    assert_eq!(s, StatusCode::CREATED, "{second}");
    // An earlier text may come back as a new version.
    let (s, third) = publish("第一版\n第二行".into()).await;
    assert_eq!(s, StatusCode::CREATED, "{third}");
    assert_eq!(third["version_no"], 3);

    assert_eq!(
        get(&app, Some(&pi), ADMIN).await["items"],
        json!([third, second, first])
    );
    let current =
        json!({ "version_no": 3, "body": "第一版\n第二行", "published_at": third["published_at"] });
    assert_eq!(get(&app, None, PUBLIC).await["statement"], current);
    assert_eq!(get(&app, Some(&me), MINE).await["statement"], current);
}

#[tokio::test]
async fn publications_at_the_same_moment_get_their_own_numbers() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let publish = |body: &'static str| app.post(ADMIN, Some(&pi), json!({ "body": body }));
    let (a, b, c, d) = tokio::join!(publish("甲"), publish("乙"), publish("丙"), publish("丁"));
    let mut numbers: Vec<i64> = [a, b, c, d]
        .iter()
        .map(|(s, v)| {
            assert_eq!(*s, StatusCode::CREATED, "{v}");
            v["version_no"].as_i64().unwrap()
        })
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, [1, 2, 3, 4]);
}

#[tokio::test]
async fn only_the_pi_publishes_and_answering_needs_a_sign_in() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let teacher = app.teacher("T-RC-ROLE", "general").await;
    let (kb, _) = app.account("KB-RC-ROLE", "general", "kb_manager").await;
    app.publish_statement(&pi, "研究說明").await;

    let body = json!({ "body": "別人寫的" });
    for (token, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(teacher.as_str()), StatusCode::FORBIDDEN),
        (Some(kb.as_str()), StatusCode::FORBIDDEN),
    ] {
        assert_eq!(app.get(ADMIN, token).await.0, expected);
        assert_eq!(app.post(ADMIN, token, body.clone()).await.0, expected);
    }
    let answer = json!({ "agreed": true, "version_no": 1, "source": "prompt" });
    assert_eq!(app.get(MINE, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        app.put(MINE, None, answer.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(&app, None, PUBLIC).await["statement"]["body"],
        "研究說明"
    );
    // Any signed-in account may answer.
    let (s, v) = app.put(MINE, Some(&kb), answer).await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

#[tokio::test]
async fn the_newest_answer_counts_and_every_answer_is_kept() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let me = app.teacher("T-RC-ME", "general").await;
    let put = |body: Value| app.put(MINE, Some(&me), body);

    // Nothing to answer yet.
    let answer = json!({ "agreed": true, "version_no": 1, "source": "prompt" });
    let (s, v) = put(answer.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), UNKNOWN_VERSION);

    app.publish_statement(&pi, "第一版").await;
    assert_eq!(get(&app, Some(&me), MINE).await["status"], "pending");

    // The same answer twice at one moment is one decision, and once more later adds nothing.
    let ((s, v), (s2, _)) = tokio::join!(put(answer.clone()), put(answer.clone()));
    assert_eq!((s, s2), (StatusCode::OK, StatusCode::OK), "{v}");
    let (s, agreed) = put(json!({ "agreed": true, "version_no": 1, "source": "settings" })).await;
    assert_eq!(s, StatusCode::OK, "{agreed}");
    assert_eq!(agreed, v);
    assert_eq!(agreed["status"], "agreed");
    assert_eq!(agreed["version_no"], 1);
    assert!(agreed["decided_at"].is_string());
    assert_eq!(agreed["statement"]["body"], "第一版");
    assert_eq!(get(&app, Some(&me), MINE).await, agreed);
    assert_eq!(decisions(&app).await.len(), 1);

    // A new version does not undo her answer; she may still answer on the one she read.
    app.publish_statement(&pi, "第二版").await;
    let mine = get(&app, Some(&me), MINE).await;
    assert_eq!(mine["status"], "agreed");
    assert_eq!(mine["version_no"], 1);
    assert_eq!(mine["statement"]["version_no"], 2);
    assert_eq!(
        app.research_consent(&me, 1, false).await["status"],
        "declined"
    );
    app.research_consent(&me, 2, false).await;
    assert_eq!(app.research_consent(&me, 2, true).await["version_no"], 2);

    for (body, message) in [
        (
            json!({ "agreed": true, "version_no": 3, "source": "prompt" }),
            Some(UNKNOWN_VERSION),
        ),
        // Only registering itself records that source.
        (
            json!({ "agreed": true, "version_no": 2, "source": "register" }),
            None,
        ),
        (json!({ "agreed": true, "version_no": 2 }), None),
        (json!({ "version_no": 2, "source": "prompt" }), None),
    ] {
        let (s, v) = put(body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        if let Some(message) = message {
            assert_eq!(err_message(&v), message);
        }
    }
    let kept: Vec<(i32, bool, String)> = decisions(&app)
        .await
        .into_iter()
        .map(|(_, version, agreed, source)| (version, agreed, source))
        .collect();
    let row = |version, agreed, source: &str| (version, agreed, source.to_string());
    assert_eq!(
        kept,
        [
            row(1, true, "prompt"),
            row(1, false, "settings"),
            row(2, false, "settings"),
            row(2, true, "settings"),
        ]
    );
}

#[tokio::test]
async fn the_counts_are_of_the_accounts_in_use() {
    let app = test_app!();
    let pi = app.pi_token().await;
    app.publish_statement(&pi, "研究說明").await;
    let mut ids = Vec::new();
    for (name, answer) in [
        ("T-RC-YES", Some(true)),
        ("T-RC-NO", Some(false)),
        ("T-RC-LATER", None),
        ("T-RC-GONE", Some(true)),
        ("T-RC-OFF", Some(false)),
    ] {
        let (token, id) = app.teacher_with_id(name, "general").await;
        if let Some(agreed) = answer {
            app.research_consent(&token, 1, agreed).await;
        }
        ids.push(id);
    }
    for (sql, id) in [
        (
            "UPDATE teachers SET deleted_at = now() WHERE id = $1",
            ids[3],
        ),
        (
            "UPDATE teachers SET disabled_at = now() WHERE id = $1",
            ids[4],
        ),
    ] {
        sqlx::query(sql).bind(id).execute(&app.db).await.unwrap();
    }
    // The PI has not answered either.
    assert_eq!(
        get(&app, Some(&pi), ADMIN).await["counts"],
        json!({ "agreed": 1, "declined": 1, "pending": 2 })
    );
}

#[tokio::test]
async fn registering_records_the_terms_and_the_answer_given_there() {
    let fake = Arc::new(FakeGoogle::default());
    let Some(app) = TestApp::new(|c| google::configure(c, &fake)).await else {
        return;
    };
    let pi = app.pi_token().await;
    app.publish_statement(&pi, "研究說明").await;
    let ticket = |sub: &'static str| {
        let (app, fake) = (&app, &fake);
        async move {
            let email = format!("{sub}@example.com");
            app.google_sign_in(fake, sub, &email).await.ticket.unwrap()
        }
    };
    let with_answer = |answer: Value| {
        let mut body = google::registration();
        body["research_consent"] = answer;
        body
    };

    // A form that is refused, even one refused after the ticket was claimed, keeps the ticket
    // and makes no account.
    let first = ticket("sub-yes").await;
    for (body, message) in [
        (
            json!({ "school_track": "general",
                    "research_consent": { "agreed": true, "version_no": 1 } }),
            "請先同意服務條款。",
        ),
        (
            with_answer(json!({ "agreed": true, "version_no": 2 })),
            UNKNOWN_VERSION,
        ),
    ] {
        let (s, v) = app.google_register(Some(&first), body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(err_message(&v), message);
    }
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM teachers")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(accounts, 1, "only the PI");
    assert!(decisions(&app).await.is_empty());

    let mut registered = Vec::new();
    for (ticket, body, status) in [
        (
            first,
            with_answer(json!({ "agreed": true, "version_no": 1 })),
            "agreed",
        ),
        (
            ticket("sub-no").await,
            with_answer(json!({ "agreed": false, "version_no": 1 })),
            "declined",
        ),
        // The page had nothing to show: she is asked later.
        (ticket("sub-later").await, google::registration(), "pending"),
    ] {
        let (s, v) = app.google_register(Some(&ticket), body).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let token = v["token"].as_str().unwrap();
        assert_eq!(get(&app, Some(token), MINE).await["status"], status);
        let research_id = v["teacher"]["research_id"].as_str().unwrap().to_string();
        let (version, dated): (String, bool) = sqlx::query_as(
            "SELECT terms_version, terms_accepted_at = created_at FROM teachers WHERE research_id = $1",
        )
        .bind(&research_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
        assert_eq!(version, google::TERMS_VERSION);
        assert!(dated, "accepted when the account was made");
        registered.push(research_id);
    }
    assert_eq!(
        decisions(&app).await,
        [
            (registered[0].clone(), 1, true, "register".to_string()),
            (registered[1].clone(), 1, false, "register".to_string()),
        ]
    );
}
