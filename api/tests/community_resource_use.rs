//! 搭配資源 (docs/COMMUNITY.md「資源用在學習單」): a teacher attaches a community resource to her
//! own worksheet as a reference for herself. It is a live reference that never travels with the
//! worksheet.
#[macro_use]
mod common;

use std::future::Future;
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::{count, usage};
use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};
use common::TestApp;

const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];
const SECRET_TITLE: &str = "SECRET-RESOURCE-TITLE-OTTER";
const SECRET_BODY: &str = "SECRET-RESOURCE-BODY-LYNX";
const SECRET_LINK: &str = "https://example.org/SECRET-RESOURCE-LINK-PLOVER";

async fn community_on(app: &TestApp) {
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn worksheet(app: &TestApp, t: &str, title: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({"material": {"title": title, "text": P.join("\n\n")}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet_jobs(t, id).await;
    id
}

async fn resource(app: &TestApp, t: &str, title: &str, shared: bool) -> i64 {
    let mut body = json!({"title": title, "body": SECRET_BODY, "shared": shared,
                          "links": [{"url": SECRET_LINK, "label": "", "kind": "video"}]});
    if shared {
        body["name"] = json!("code");
    }
    let (s, v) = app.post("/api/community/resources", Some(t), body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

async fn attach(app: &TestApp, t: &str, ws: i64, body: Value) -> (StatusCode, Value) {
    app.post(&format!("/api/worksheets/{ws}/resources"), Some(t), body)
        .await
}

async fn attached(app: &TestApp, t: &str, ws: i64) -> Value {
    let (s, v) = app
        .get(&format!("/api/worksheets/{ws}/resources"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn post_ids(list: &Value) -> Vec<i64> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["post_id"].as_i64().unwrap())
        .collect()
}

async fn first_block(app: &TestApp, t: &str, ws: i64) -> (String, String) {
    let (_, v) = app.get(&format!("/api/worksheets/{ws}"), Some(t)).await;
    let b = &v["content"]["blocks"][0];
    (
        b["id"].as_str().unwrap().to_string(),
        b["kind"].as_str().unwrap().to_string(),
    )
}

async fn set_post(app: &TestApp, post: i64, sql: &str) {
    sqlx::query(&format!("UPDATE community_posts SET {sql} WHERE id = $1"))
        .bind(post)
        .execute(&app.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_resource_is_attached_listed_moved_and_removed() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-ME", "general").await;
    let author = app.teacher("T-USE-AU", "general").await;
    let ws = worksheet(&app, &me, "我的學習單").await;
    let (block, kind) = first_block(&app, &me, ws).await;
    let wall = resource(&app, &author, SECRET_TITLE, true).await;
    let mine_draft = resource(&app, &me, "我自己的草稿", false).await;

    // Whole worksheet.
    let (s, v) = attach(&app, &me, ws, json!({"post_id": wall})).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(
        (v["post_id"].as_i64(), &v["block_id"]),
        (Some(wall), &Value::Null)
    );
    assert_eq!(v["resource"]["title"], SECRET_TITLE);
    assert_eq!(v["resource"]["links"][0]["url"], SECRET_LINK);
    let (s, _) = attach(&app, &me, ws, json!({"post_id": mine_draft})).await;
    assert_eq!(s, StatusCode::CREATED);
    let list = attached(&app, &me, ws).await;
    assert_eq!(post_ids(&list), vec![wall, mine_draft]);
    assert_eq!(list["unavailable"], 0);

    // The same call again moves it to a block, without a second row; a block that is not in the
    // latest version is a 400 and changes nothing.
    let (s, v) = attach(&app, &me, ws, json!({"post_id": wall, "block_id": "nope"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, v) = attach(&app, &me, ws, json!({"post_id": wall, "block_id": block})).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let list = attached(&app, &me, ws).await;
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    assert_eq!(list["items"][0]["block_id"], json!(block));
    assert_eq!(list["items"][1]["block_id"], Value::Null);
    // Calling again with what is stored is no new event.
    attach(&app, &me, ws, json!({"post_id": wall, "block_id": block})).await;

    let used = usage(&app, "community_resource_used").await;
    assert_eq!(
        used,
        vec![
            json!({"post_id": wall, "worksheet_id": ws, "own": false, "saved": false,
                   "block": false, "block_kind": null}),
            json!({"post_id": mine_draft, "worksheet_id": ws, "own": true, "saved": false,
                   "block": false, "block_kind": null}),
            json!({"post_id": wall, "worksheet_id": ws, "own": false, "saved": false,
                   "block": true, "block_kind": kind}),
        ]
    );
    let text = serde_json::to_string(&used).unwrap();
    for word in [SECRET_TITLE, SECRET_BODY, SECRET_LINK, "我的學習單"] {
        assert!(!text.contains(word), "{word} in {text}");
    }

    // Saving first shows in the event.
    let other = resource(&app, &author, "第二則", true).await;
    app.post(
        &format!("/api/community/resources/{other}/save"),
        Some(&me),
        json!({}),
    )
    .await;
    attach(&app, &me, ws, json!({"post_id": other})).await;
    assert_eq!(
        usage(&app, "community_resource_used").await[3]["saved"],
        true
    );

    // Removing, twice: the second is quiet.
    let path = format!("/api/worksheets/{ws}/resources/{wall}");
    let (s, v) = app.delete(&path, Some(&me)).await;
    assert_eq!(
        (s, &v),
        (StatusCode::OK, &json!({"post_id": wall, "used": false}))
    );
    let (s, _) = app.delete(&path, Some(&me)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        usage(&app, "community_resource_unused").await,
        vec![json!({"post_id": wall, "worksheet_id": ws})]
    );
    assert_eq!(
        post_ids(&attached(&app, &me, ws).await),
        vec![mine_draft, other]
    );
}

#[tokio::test]
async fn only_the_owner_of_the_worksheet_and_only_visible_resources() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-O1", "general").await;
    let stranger = app.teacher("T-USE-O2", "general").await;
    let ws = worksheet(&app, &me, "我的").await;
    let theirs = worksheet(&app, &stranger, "別人的").await;
    let wall = resource(&app, &me, "牆上", true).await;
    let draft = resource(&app, &stranger, "別人的草稿", false).await;
    attach(&app, &me, ws, json!({"post_id": wall})).await;

    // Somebody else's worksheet: 404 for every verb, and the list does not leak.
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/resources"), Some(&stranger))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = attach(&app, &stranger, ws, json!({"post_id": wall})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .delete(
            &format!("/api/worksheets/{ws}/resources/{wall}"),
            Some(&stranger),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(post_ids(&attached(&app, &me, ws).await), vec![wall]);
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/resources"), None)
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Somebody else's draft, a missing id and a worksheet post are not resources I can attach.
    for id in [draft, 987_654_321] {
        let (s, v) = attach(&app, &me, ws, json!({"post_id": id})).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
        assert_eq!(
            v["error"]["message"],
            "找不到這則資源，它可能已經取消分享。"
        );
    }
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{theirs}/share"),
            Some(&stranger),
            json!({"shared": true, "name": "code"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let post: i64 = sqlx::query_scalar("SELECT id FROM community_posts WHERE worksheet_id = $1")
        .bind(theirs)
        .fetch_one(&app.db)
        .await
        .unwrap();
    let (s, _) = attach(&app, &me, ws, json!({"post_id": post})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Unknown fields and a deleted worksheet.
    let (s, _) = attach(&app, &me, ws, json!({"post_id": wall, "level": "x"})).await;
    assert!(s.is_client_error());
    let (s, _) = app
        .delete(&format!("/api/worksheets/{ws}"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/resources"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn at_most_ten_and_both_switches_are_needed() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-LIM", "general").await;
    let author = app.teacher("T-USE-LIM2", "general").await;
    let ws = worksheet(&app, &me, "限制").await;
    let mut posts = Vec::new();
    for i in 0..11 {
        posts.push(resource(&app, &author, &format!("資源 {i}"), true).await);
    }
    for post in &posts[..10] {
        let (s, v) = attach(&app, &me, ws, json!({"post_id": post})).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
    }
    let (s, v) = attach(&app, &me, ws, json!({"post_id": posts[10]})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    // One that is already there can still be moved.
    let (block, _) = first_block(&app, &me, ws).await;
    let (s, _) = attach(
        &app,
        &me,
        ws,
        json!({"post_id": posts[0], "block_id": block}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM worksheet_resources").await,
        10
    );

    let pi = app.pi_token().await;
    let (s, _) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"resources_enabled": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/resources"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = attach(&app, &me, ws, json!({"post_id": posts[10]})).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .delete(
            &format!("/api/worksheets/{ws}/resources/{}", posts[0]),
            Some(&me),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": false, "resources_enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .get(&format!("/api/worksheets/{ws}/resources"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_withdrawn_or_hidden_resource_disappears_from_every_worksheet() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-W1", "general").await;
    let author = app.teacher("T-USE-W2", "general").await;
    let a = worksheet(&app, &me, "甲").await;
    let b = worksheet(&app, &me, "乙").await;
    let wall = resource(&app, &author, SECRET_TITLE, true).await;
    let own = resource(&app, &me, "我的", true).await;
    for ws in [a, b] {
        attach(&app, &me, ws, json!({"post_id": wall})).await;
    }
    attach(&app, &me, a, json!({"post_id": own})).await;

    // The author withdraws it.
    let (s, _) = app
        .put(
            &format!("/api/community/resources/{wall}"),
            Some(&author),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    for (ws, left, gone) in [(a, vec![own], 1), (b, vec![], 1)] {
        let list = attached(&app, &me, ws).await;
        assert_eq!(post_ids(&list), left);
        assert_eq!(list["unavailable"], gone);
        // My own resource shares the marker body and link; the author's title is the author's.
        let text = list.to_string();
        assert!(!text.contains(SECRET_TITLE), "{text}");
        let shown = left.len();
        assert_eq!(text.matches(SECRET_LINK).count(), shown, "{text}");
    }
    // It cannot be attached again while it is down; sharing again brings the old attachment back.
    let (s, _) = attach(&app, &me, b, json!({"post_id": wall})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    app.put(
        &format!("/api/community/resources/{wall}"),
        Some(&author),
        json!({"shared": true, "name": "code"}),
    )
    .await;
    assert_eq!(post_ids(&attached(&app, &me, b).await), vec![wall]);

    // The PI hides it: gone again. Mine stays mine even when hidden.
    set_post(&app, wall, "hidden_at = now()").await;
    set_post(&app, own, "hidden_at = now()").await;
    let list = attached(&app, &me, a).await;
    assert_eq!(post_ids(&list), vec![own]);
    assert_eq!(list["unavailable"], 1);
    // She can always take a gone one off her list.
    let (s, _) = app
        .delete(&format!("/api/worksheets/{b}/resources/{wall}"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(attached(&app, &me, b).await["unavailable"], 0);

    // Deleting the resource removes the rows with it.
    let (s, _) = app
        .delete(&format!("/api/community/resources/{own}"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::OK);
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM worksheet_resources WHERE post_id = $1")
            .bind(own)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(left, 0);
}

/// Runs `request` while the owner's withdrawal of resource `post` is under way: the post row is
/// updated but not committed, and the request first read it as still shared.
async fn while_withdrawing<F>(app: &TestApp, post: i64, request: F) -> (StatusCode, Value)
where
    F: Future<Output = (StatusCode, Value)>,
{
    let mut tx = app.db.begin().await.unwrap();
    sqlx::query("UPDATE community_posts SET shared_at = NULL, share_name = NULL WHERE id = $1")
        .bind(post)
        .execute(&mut *tx)
        .await
        .unwrap();
    let commit = async {
        let mut waited = false;
        for _ in 0..250 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pg_stat_activity
                  WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&app.db)
            .await
            .unwrap();
            if waiting > 0 {
                waited = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tx.commit().await.unwrap();
        waited
    };
    let (result, waited) = tokio::join!(request, commit);
    assert!(waited, "the request never waited for the withdrawal");
    result
}

#[tokio::test]
async fn a_withdrawal_that_commits_during_the_attach_wins() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-R1", "general").await;
    let author = app.teacher("T-USE-R2", "general").await;
    let ws = worksheet(&app, &me, "競爭").await;
    let wall = resource(&app, &author, "競爭資源", true).await;
    let (s, v) =
        while_withdrawing(&app, wall, attach(&app, &me, ws, json!({"post_id": wall}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM worksheet_resources").await,
        0
    );
}

#[tokio::test]
async fn an_attached_resource_never_travels_with_the_worksheet() {
    let app = test_app!();
    community_on(&app).await;
    let me = app.teacher("T-USE-T1", "general").await;
    let reader = app.teacher("T-USE-T2", "general").await;
    let author = app.teacher("T-USE-T3", "general").await;
    let ws = worksheet(&app, &me, "要分享的").await;
    let wall = resource(&app, &author, SECRET_TITLE, true).await;
    let (block, _) = first_block(&app, &me, ws).await;
    attach(&app, &me, ws, json!({"post_id": wall, "block_id": block})).await;
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{ws}/share"),
            Some(&me),
            json!({"shared": true, "name": "code", "allow_remix": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // The share preview, the worksheet's own JSON, both sheets and every export carry none of it.
    let mut bodies = Vec::new();
    let (_, v) = app
        .get(&format!("/api/community/worksheets/{ws}"), Some(&reader))
        .await;
    bodies.push(v);
    let (_, v) = app.get("/api/community/worksheets", Some(&reader)).await;
    bodies.push(v);
    let (_, v) = app.get(&format!("/api/worksheets/{ws}"), Some(&me)).await;
    bodies.push(v);
    for audience in ["student", "teacher"] {
        let (s, v) = app
            .get(
                &format!("/api/worksheets/{ws}/sheet?audience={audience}"),
                Some(&me),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        bodies.push(v);
    }
    // 拿來改 and 挑大題 make private copies that start with nothing attached.
    let (s, copy) = app
        .post(
            &format!("/api/community/worksheets/{ws}/remix"),
            Some(&reader),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{copy}");
    let copy = copy["worksheet_id"].as_i64().unwrap();
    let (s, composed) = app
        .post(
            "/api/community/compose",
            Some(&reader),
            json!({"parts": [{"worksheet_id": ws, "block_ids": [block]}]}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{composed}");
    let composed = composed["worksheet_id"].as_i64().unwrap();
    for id in [copy, composed] {
        let list = attached(&app, &reader, id).await;
        assert_eq!(list, json!({"items": [], "unavailable": 0}));
        let (_, v) = app
            .get(&format!("/api/worksheets/{id}"), Some(&reader))
            .await;
        bodies.push(v);
    }
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM worksheet_resources").await,
        1
    );
    for body in bodies {
        let text = body.to_string();
        for word in [
            SECRET_TITLE,
            SECRET_BODY,
            SECRET_LINK,
            "worksheet_resources",
        ] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }
}
