//! 更新公告 (docs/API.md「更新公告」): an administrator writes and publishes, every account there is
//! gets one notification, and a withdrawn one is gone from both the bell and the teacher's list.
use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

const ADMIN: &str = "/api/admin/announcements";
const MINE: &str = "/api/announcements";
const SEEN: &str = "/api/announcements/seen";

async fn write(app: &common::TestApp, pi: &str, title: &str, popup: bool, publish: bool) -> Value {
    let (s, v) = app
        .post(
            ADMIN,
            Some(pi),
            json!({"title": title, "body": "第一行\r\n第二行", "popup": popup, "publish": publish}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v
}

async fn act(app: &common::TestApp, pi: &str, id: i64, action: &str) -> (StatusCode, Value) {
    app.post(&format!("{ADMIN}/{id}/{action}"), Some(pi), json!({}))
        .await
}

async fn get(app: &common::TestApp, token: &str, path: &str) -> Value {
    let (s, v) = app.get(path, Some(token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn sent(app: &common::TestApp) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM notifications WHERE kind = 'announcement'")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn publishing_tells_the_accounts_there_are_and_seeing_it_is_recorded() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let me = app.teacher("T-ANN-ME", "general").await;
    let (gone, gone_id) = app.teacher_with_id("T-ANN-GONE", "general").await;
    sqlx::query("UPDATE teachers SET deleted_at = now() WHERE id = $1")
        .bind(gone_id)
        .execute(&app.db)
        .await
        .unwrap();
    drop(gone);
    let accounts: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM teachers WHERE deleted_at IS NULL")
            .fetch_one(&app.db)
            .await
            .unwrap();

    let item = write(&app, &pi, "新功能", true, true).await;
    let id = item["id"].as_i64().unwrap();
    assert_eq!(item["status"], "published");
    assert_eq!(item["recipients"], accounts);
    assert_eq!(item["seen"], 0);
    assert_eq!(sent(&app).await, accounts);

    let bell = get(&app, &me, "/api/notifications").await;
    assert_eq!(bell["unread"], 1);
    assert_eq!(bell["items"][0]["kind"], "announcement");
    assert_eq!(
        bell["items"][0]["payload"],
        json!({"announcement_id": id, "title": "新功能"})
    );
    let mine = get(&app, &me, MINE).await;
    assert_eq!(mine["items"][0]["title"], "新功能");
    assert_eq!(mine["items"][0]["body"], "第一行\n第二行");
    assert_eq!(mine["items"][0]["popup"], true);
    assert_eq!(mine["items"][0]["seen"], false);

    // An account made later was not sent it, and saying it saw it records nothing.
    let later = app.teacher("T-ANN-LATER", "general").await;
    assert_eq!(get(&app, &later, MINE).await["items"], json!([]));
    assert_eq!(get(&app, &later, "/api/notifications").await["unread"], 0);
    let (s, v) = app.post(SEEN, Some(&later), json!({"ids": [id]})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(sent(&app).await, accounts);

    let (s, v) = app
        .post(SEEN, Some(&me), json!({"ids": [id, id + 999]}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(get(&app, &me, MINE).await["items"][0]["seen"], true);
    let bell = get(&app, &me, "/api/notifications").await;
    assert_eq!(bell["unread"], 0);
    assert_ne!(bell["items"][0]["read_at"], Value::Null);
    assert_eq!(get(&app, &pi, ADMIN).await["items"][0]["seen"], 1);
    // Another account's copy is untouched.
    assert_eq!(get(&app, &pi, MINE).await["items"][0]["seen"], false);
    assert_eq!(get(&app, &pi, "/api/notifications").await["unread"], 1);

    for body in [
        json!({"ids": []}),
        json!({"ids": (0..51).collect::<Vec<i64>>()}),
        json!({"ids": [id], "extra": 1}),
    ] {
        let (s, v) = app.post(SEEN, Some(&me), body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    }
}

#[tokio::test]
async fn withdrawing_hides_it_and_publishing_again_tells_nobody_twice() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let me = app.teacher("T-ANN-HIDE", "general").await;
    let id = write(&app, &pi, "只放鈴鐺的公告", false, true).await["id"]
        .as_i64()
        .unwrap();
    assert_eq!(get(&app, &me, MINE).await["items"][0]["popup"], false);
    let before = sent(&app).await;
    let published_at = get(&app, &pi, ADMIN).await["items"][0]["published_at"].clone();

    let (s, v) = act(&app, &pi, id, "publish").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(common::err_message(&v), "這則公告已經發布了。");

    let (s, v) = act(&app, &pi, id, "withdraw").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "withdrawn");
    assert_eq!(get(&app, &me, MINE).await["items"], json!([]));
    let bell = get(&app, &me, "/api/notifications").await;
    assert_eq!(bell["items"], json!([]));
    assert_eq!(bell["unread"], 0);

    app.teacher("T-ANN-HIDE-LATER", "general").await;
    let (s, v) = act(&app, &pi, id, "publish").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "published");
    assert_eq!(v["published_at"], published_at);
    assert_eq!(sent(&app).await, before);
    assert_eq!(get(&app, &me, "/api/notifications").await["unread"], 1);

    // A new title shows in the bell; a new body and way of showing reach the list.
    let (s, v) = app
        .patch(
            &format!("{ADMIN}/{id}"),
            Some(&pi),
            json!({"title": "改過的標題", "body": "改過的內容", "popup": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(sent(&app).await, before);
    let bell = get(&app, &me, "/api/notifications").await;
    assert_eq!(bell["items"][0]["payload"]["title"], "改過的標題");
    let mine = get(&app, &me, MINE).await;
    assert_eq!(mine["items"][0]["body"], "改過的內容");
    assert_eq!(mine["items"][0]["popup"], true);

    let (s, v) = app.delete(&format!("{ADMIN}/{id}"), Some(&pi)).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(
        common::err_message(&v),
        "已經發布的公告不能刪除，請改用「收回」。"
    );
}

#[tokio::test]
async fn a_draft_is_the_administrators_alone_and_limits_count_characters() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let me = app.teacher("T-ANN-DRAFT", "general").await;
    let draft = write(&app, &pi, &"字".repeat(60), true, false).await;
    let id = draft["id"].as_i64().unwrap();
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["recipients"], 0);
    assert_eq!(draft["published_at"], Value::Null);
    assert_eq!(get(&app, &me, MINE).await["items"], json!([]));
    assert_eq!(
        get(&app, &me, "/api/notifications").await["items"],
        json!([])
    );

    for (title, body, message) in [
        ("字".repeat(61), "內容".to_string(), "標題最多 60 個字。"),
        (" \n　".to_string(), "內容".to_string(), "請填標題。"),
        ("標題".to_string(), "  ".to_string(), "請填內容。"),
        (
            "標題".to_string(),
            "字".repeat(2001),
            "內容最多 2000 個字。",
        ),
    ] {
        let (s, v) = app
            .post(
                ADMIN,
                Some(&pi),
                json!({"title": title, "body": body, "popup": true, "publish": true}),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(common::err_message(&v), message);
    }
    let (s, v) = app
        .patch(
            &format!("{ADMIN}/{id}"),
            Some(&pi),
            json!({"body": "字".repeat(2000)}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    for (method, path, body) in [
        ("GET", ADMIN.to_string(), Value::Null),
        (
            "POST",
            ADMIN.to_string(),
            json!({"title": "a", "body": "b", "popup": true, "publish": true}),
        ),
        ("PATCH", format!("{ADMIN}/{id}"), json!({"title": "a"})),
        ("POST", format!("{ADMIN}/{id}/publish"), json!({})),
        ("POST", format!("{ADMIN}/{id}/withdraw"), json!({})),
        ("DELETE", format!("{ADMIN}/{id}"), Value::Null),
    ] {
        let (s, v) = match method {
            "GET" => app.get(&path, Some(&me)).await,
            "POST" => app.post(&path, Some(&me), body).await,
            "PATCH" => app.patch(&path, Some(&me), body).await,
            _ => app.delete(&path, Some(&me)).await,
        };
        assert_eq!(s, StatusCode::FORBIDDEN, "{method} {path}: {v}");
    }
    assert_eq!(sent(&app).await, 0);

    let (s, v) = act(&app, &pi, id, "withdraw").await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let (s, v) = app.delete(&format!("{ADMIN}/{id}"), Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(get(&app, &pi, ADMIN).await["items"], json!([]));
    let (s, v) = act(&app, &pi, id, "publish").await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(common::err_message(&v), "找不到這則公告。");
}
