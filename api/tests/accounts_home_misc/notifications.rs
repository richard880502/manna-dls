//! 通知 (docs/API.md「通知」): written when a worksheet is borrowed, due reminders computed on
//! read, own notifications only, and no other teacher's identity anywhere.
use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};

const P: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];
const LIST: &str = "/api/notifications";
const READ: &str = "/api/notifications/read";

async fn shared_worksheet(app: &common::TestApp, owner: &str, title: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(owner),
            json!({"material": {"title": title, "text": P.join("\n\n")}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(owner),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet_jobs(owner, id).await;
    // These tests are about what others do with the worksheet, not its own 「做好了」.
    sqlx::query("DELETE FROM notifications WHERE kind = 'worksheet_ready'")
        .execute(&app.db)
        .await
        .unwrap();
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(owner),
            json!({"title": title}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(owner),
            json!({"shared": true, "name": "name", "allow_remix": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    id
}

async fn borrow(app: &common::TestApp, who: &str, id: i64) -> StatusCode {
    app.post(
        &format!("/api/community/worksheets/{id}/remix"),
        Some(who),
        json!({}),
    )
    .await
    .0
}

async fn list(app: &common::TestApp, t: &str) -> Value {
    let (s, v) = app.get(LIST, Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// An ended run (optionally 課後補寫), backdated so that it ended `days` ago.
async fn ended_run(app: &common::TestApp, t: &str, days: i32, reviewed: bool) -> i64 {
    let unit = app.create_unit(t, "單元甲").await;
    let lesson = app.create_lesson(t, unit, "第一課").await;
    let (s, v) = app
        .post(&format!("/api/lessons/{lesson}/runs"), Some(t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let run = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(&format!("/api/runs/{run}/end"), Some(t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sqlx::query(
        "UPDATE lesson_runs SET ended_at = now() - make_interval(days => $2) WHERE id = $1",
    )
    .bind(run)
    .bind(days)
    .execute(&app.db)
    .await
    .unwrap();
    if reviewed {
        let (s, v) = app
            .post(
                &format!("/api/runs/{run}/review/complete"),
                Some(t),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    run
}

#[tokio::test]
async fn borrowing_notifies_the_author_anonymously_and_never_the_borrower() {
    let app = test_app!();
    let (owner, owner_id) = app.teacher_with_id("T-NOTE-OWNER", "general").await;
    let (me, _) = app.teacher_with_id("T-NOTE-BORROWER", "general").await;
    let ws = shared_worksheet(&app, &owner, "The Umbrella Stand").await;

    assert_eq!(list(&app, &owner).await["unread"], 0);
    assert_eq!(borrow(&app, &me, ws).await, StatusCode::CREATED);
    // Borrowing one's own worksheet is refused and leaves nothing behind.
    assert_eq!(borrow(&app, &owner, ws).await, StatusCode::BAD_REQUEST);

    let mine = list(&app, &owner).await;
    assert_eq!(mine["unread"], 1);
    let items = mine["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["kind"], "borrowed");
    assert_eq!(items[0]["payload"]["worksheet_id"], ws);
    assert_eq!(items[0]["payload"]["title"], "The Umbrella Stand");
    assert_eq!(items[0]["read_at"], Value::Null);
    let text = mine.to_string();
    for secret in ["T-NOTE-BORROWER", "borrower"] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let stored: String = sqlx::query_scalar("SELECT payload::text FROM notifications")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(!stored.contains("T-NOTE-BORROWER"));
    // The borrower sees nothing, and the author's own id is not in the payload either.
    assert_eq!(list(&app, &me).await["items"], json!([]));
    assert!(!stored.contains(&format!("\"teacher_id\":{owner_id}")));
}

#[tokio::test]
async fn reading_marks_some_or_all_and_only_my_own() {
    let app = test_app!();
    let owner = app.teacher("T-NOTE-READ", "general").await;
    let other = app.teacher("T-NOTE-READ-2", "general").await;
    let first = shared_worksheet(&app, &owner, "Umbrella One").await;
    let second = shared_worksheet(&app, &owner, "Umbrella Two").await;
    for ws in [first, second] {
        assert_eq!(borrow(&app, &other, ws).await, StatusCode::CREATED);
    }
    let before = list(&app, &owner).await;
    assert_eq!(before["unread"], 2);
    // Newest first.
    assert_eq!(before["items"][0]["payload"]["title"], "Umbrella Two");
    let newest = before["items"][0]["id"].as_i64().unwrap();
    let oldest = before["items"][1]["id"].as_i64().unwrap();

    // Another teacher's read of my ids changes nothing.
    let (s, v) = app
        .post(READ, Some(&other), json!({"ids": [newest, oldest]}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["marked"], 0);
    assert_eq!(list(&app, &owner).await["unread"], 2);

    let (s, v) = app.post(READ, Some(&owner), json!({"ids": [newest]})).await;
    assert_eq!((s, &v["marked"]), (StatusCode::OK, &json!(1)));
    let after = list(&app, &owner).await;
    assert_eq!(after["unread"], 1);
    assert!(after["items"][0]["read_at"].is_string());
    assert_eq!(after["items"][1]["read_at"], Value::Null);

    let (_, v) = app.post(READ, Some(&owner), json!({})).await;
    assert_eq!(v["marked"], 1);
    assert_eq!(list(&app, &owner).await["unread"], 0);
    // Nothing left: no second research event.
    let (_, v) = app.post(READ, Some(&owner), json!({})).await;
    assert_eq!(v["marked"], 0);
    let events: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'notification_read' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1], json!({"count": 1, "kinds": ["borrowed"]}));

    assert_eq!(app.get(LIST, None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_same_event_is_stored_once() {
    let app = test_app!();
    let (owner, owner_id) = app.teacher_with_id("T-NOTE-DEDUPE", "general").await;
    let mut tx = app.db.begin().await.unwrap();
    let key = Some("sticker:1");
    let mut written = Vec::new();
    for _ in 0..2 {
        written.push(
            manna_api::notifications::notify(
                &mut tx,
                owner_id,
                manna_api::notifications::Kind::Sticker,
                json!({"worksheet_id": 1, "title": "x", "sticker": "star"}),
                key,
            )
            .await
            .unwrap(),
        );
    }
    tx.commit().await.unwrap();
    assert_eq!(written, [true, false]);
    assert_eq!(list(&app, &owner).await["unread"], 1);
}

#[tokio::test]
async fn a_finished_run_without_a_review_reminds_once_a_day_later() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-DUE", "general").await;
    let fresh = ended_run(&app, &t, 0, false).await;
    let _ = fresh;
    assert_eq!(list(&app, &t).await["unread"], 0, "not yet a day");

    let due = ended_run(&app, &t, 2, false).await;
    let _reviewed = ended_run(&app, &t, 2, true).await;
    let _old = ended_run(&app, &t, 90, false).await;

    let first = list(&app, &t).await;
    assert_eq!(first["unread"], 1);
    let item = &first["items"][0];
    assert_eq!(item["kind"], "reflection_due");
    assert_eq!(item["payload"]["run_id"], due);
    assert_eq!(item["payload"]["unit_title"], "單元甲");
    assert_eq!(item["payload"]["lesson_title"], "第一課");

    // Reading again does not add a second one, even after it was read.
    app.post(READ, Some(&t), json!({})).await;
    let again = list(&app, &t).await;
    assert_eq!(
        (again["items"].as_array().unwrap().len(), &again["unread"]),
        (1, &json!(0))
    );

    // Writing the review takes the reminder away.
    let (s, v) = app
        .post(
            &format!("/api/runs/{due}/review/complete"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(list(&app, &t).await["items"], json!([]));
}

#[tokio::test]
async fn up_to_id_clears_every_unread_one_past_the_list_limit() {
    let app = test_app!();
    let (owner, owner_id) = app.teacher_with_id("T-NOTE-MANY", "general").await;
    let mut tx = app.db.begin().await.unwrap();
    for i in 0..35 {
        manna_api::notifications::notify(
            &mut tx,
            owner_id,
            manna_api::notifications::Kind::Borrowed,
            json!({"worksheet_id": 9000 + i, "title": format!("雨傘 {i}")}),
            Some(&format!("borrowed:{i}")),
        )
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM notifications WHERE teacher_id = $1 ORDER BY id")
            .bind(owner_id)
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(ids.len(), 35);
    let up_to_id = *ids.iter().max().unwrap();

    // The list only shows the newest 30, so the ids alone could never clear the rest.
    let before = list(&app, &owner).await;
    assert_eq!(before["unread"], 35);
    assert_eq!(before["items"].as_array().unwrap().len(), 30);

    let (s, v) = app
        .post(READ, Some(&owner), json!({"up_to_id": up_to_id}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["marked"], 35);
    assert_eq!(v["unread"], 0);
    assert_eq!(list(&app, &owner).await["unread"], 0);
}

#[tokio::test]
async fn a_deleted_unit_hides_its_reminder() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-DELETED", "general").await;
    let unit = app.create_unit(&t, "單元甲").await;
    let lesson = app.create_lesson(&t, unit, "第一課").await;
    let (s, v) = app
        .post(&format!("/api/lessons/{lesson}/runs"), Some(&t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let run = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(&format!("/api/runs/{run}/end"), Some(&t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sqlx::query("UPDATE lesson_runs SET ended_at = now() - make_interval(days => 2) WHERE id = $1")
        .bind(run)
        .execute(&app.db)
        .await
        .unwrap();

    let first = list(&app, &t).await;
    assert_eq!(first["unread"], 1);
    assert_eq!(first["items"][0]["kind"], "reflection_due");

    sqlx::query("UPDATE units SET deleted_at = now() WHERE id = $1")
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();

    let after = list(&app, &t).await;
    assert_eq!(after["items"], json!([]));
    assert_eq!(after["unread"], 0);
}

/// The items of one kind, newest first: a list may hold reminders of other kinds too.
fn of_kind<'a>(list: &'a Value, kind: &str) -> Vec<&'a Value> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == kind)
        .collect()
}

/// A unit whose pre-unit CoRe is written and completed (docs/API.md「單元想法」).
async fn pre_unit(app: &common::TestApp, t: &str, title: &str) -> i64 {
    let unit = app.create_unit(t, title).await;
    let (s, v) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(t),
            json!({"focuses": [{"position": 1, "big_idea": "因果句",
                "responses": {"Q1": {"answer": "舊", "status": "filled",
                                     "content_source": "self"}}}]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/complete"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    unit
}

/// A finished run of a lesson of `unit`, backdated so that it ended `days` ago.
async fn ended_run_in(app: &common::TestApp, t: &str, unit: i64, days: i32) -> i64 {
    let lesson = app.create_lesson(t, unit, "第一課").await;
    let (s, v) = app
        .post(&format!("/api/lessons/{lesson}/runs"), Some(t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let run = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(&format!("/api/runs/{run}/end"), Some(t), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sqlx::query(
        "UPDATE lesson_runs SET ended_at = now() - make_interval(days => $2) WHERE id = $1",
    )
    .bind(run)
    .bind(days)
    .execute(&app.db)
    .await
    .unwrap();
    run
}

#[tokio::test]
async fn a_sticker_notifies_the_author_once_and_never_names_the_giver() {
    let app = test_app!();
    let (owner, owner_id) = app.teacher_with_id("T-NOTE-STICKER", "general").await;
    let (giver, _giver_id) = app.teacher_with_id("T-NOTE-STICKER-GIVER", "general").await;
    let ws = shared_worksheet(&app, &owner, "The Umbrella Stand").await;
    let path = format!("/api/community/worksheets/{ws}/sticker");

    let (s, v) = app
        .put(&path, Some(&giver), json!({"sticker": "thank_you"}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let mine = list(&app, &owner).await;
    let items = of_kind(&mine, "sticker");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["payload"]["worksheet_id"], ws);
    assert_eq!(items[0]["payload"]["title"], "The Umbrella Stand");
    let mut keys: Vec<&str> = items[0]["payload"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        ["sticker", "title", "worksheet_id"],
        "the giver is named"
    );
    let payload: Value =
        sqlx::query_scalar("SELECT payload FROM notifications WHERE teacher_id = $1")
            .bind(owner_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(!payload.to_string().contains("T-NOTE-STICKER-GIVER"));
    assert_eq!(
        payload,
        json!({"title": "The Umbrella Stand", "worksheet_id": ws, "sticker": "thank_you"})
    );
    // The giver gets nothing of her own.
    assert_eq!(list(&app, &giver).await["items"], json!([]));

    // Taken back and given again: still one notification for the author.
    assert_eq!(app.delete(&path, Some(&giver)).await.0, StatusCode::OK);
    assert_eq!(
        app.put(&path, Some(&giver), json!({"sticker": "thank_you"}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(of_kind(&list(&app, &owner).await, "sticker").len(), 1);

    // Changed to another sticker: nothing new either, and the one notification names the new key.
    assert_eq!(
        app.put(&path, Some(&giver), json!({"sticker": "so_useful"}))
            .await
            .0,
        StatusCode::OK
    );
    let listed = list(&app, &owner).await;
    let after = of_kind(&listed, "sticker");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0]["payload"]["sticker"], "so_useful");

    // Taken back and given a different sticker: still one notification, and it names the newest key.
    assert_eq!(app.delete(&path, Some(&giver)).await.0, StatusCode::OK);
    assert_eq!(
        app.put(&path, Some(&giver), json!({"sticker": "clever_idea"}))
            .await
            .0,
        StatusCode::OK
    );
    let listed = list(&app, &owner).await;
    let again = of_kind(&listed, "sticker");
    assert_eq!(again.len(), 1);
    assert_eq!(again[0]["payload"]["sticker"], "clever_idea");
    let stored: Value =
        sqlx::query_scalar("SELECT payload FROM notifications WHERE teacher_id = $1")
            .bind(owner_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(
        stored,
        json!({"title": "The Umbrella Stand", "worksheet_id": ws, "sticker": "clever_idea"})
    );
}

#[tokio::test]
async fn a_unit_taught_a_few_days_ago_reminds_for_its_revision() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-REV", "general").await;
    let unit = pre_unit(&app, &t, "單元甲").await;
    let run = ended_run_in(&app, &t, unit, 4).await;

    let first = list(&app, &t).await;
    let items = of_kind(&first, "core_revision_due");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["payload"]["unit_id"], unit);
    assert_eq!(items[0]["payload"]["unit_title"], "單元甲");
    assert_eq!(items[0]["payload"]["run_id"], run);
    assert!(items[0]["payload"]["ended_at"].is_string());

    // Reading again does not add a second one.
    app.post(READ, Some(&t), json!({})).await;
    assert_eq!(of_kind(&list(&app, &t).await, "core_revision_due").len(), 1);

    // A revision completed after the run takes the reminder away.
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/revision"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/core/revision/complete"),
            Some(&t),
            json!({"skipped": true}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(of_kind(&list(&app, &t).await, "core_revision_due").is_empty());
}

#[tokio::test]
async fn a_unit_taught_again_keeps_one_revision_reminder() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-REV-AGAIN", "general").await;
    let unit = pre_unit(&app, &t, "單元甲").await;
    ended_run_in(&app, &t, unit, 10).await;
    assert_eq!(of_kind(&list(&app, &t).await, "core_revision_due").len(), 1);

    let second = ended_run_in(&app, &t, unit, 5).await;
    let after = list(&app, &t).await;
    let items = of_kind(&after, "core_revision_due");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["payload"]["run_id"], second);
    // The older reminder is hidden and not counted: the unread ones are the two 課後補寫 reminders
    // and this newest revision reminder.
    assert_eq!(after["unread"], 3);
}

#[tokio::test]
async fn a_unit_taught_yesterday_or_too_long_ago_is_not_reminded() {
    let app = test_app!();
    for (code, days) in [("T-NOTE-REV-2", 1), ("T-NOTE-REV-3", 40)] {
        let t = app.teacher(code, "general").await;
        let unit = pre_unit(&app, &t, "單元甲").await;
        ended_run_in(&app, &t, unit, days).await;
        assert!(
            of_kind(&list(&app, &t).await, "core_revision_due").is_empty(),
            "{days} days ago"
        );
    }
}

#[tokio::test]
async fn a_deleted_unit_hides_its_revision_reminder() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-DELETED-REV", "general").await;
    let unit = pre_unit(&app, &t, "單元甲").await;
    ended_run_in(&app, &t, unit, 4).await;

    let first = list(&app, &t).await;
    assert_eq!(of_kind(&first, "core_revision_due").len(), 1);

    sqlx::query("UPDATE units SET deleted_at = now() WHERE id = $1")
        .bind(unit)
        .execute(&app.db)
        .await
        .unwrap();

    let after = list(&app, &t).await;
    assert!(of_kind(&after, "core_revision_due").is_empty());
    assert_eq!(after["items"], json!([]));
    assert_eq!(after["unread"], 0);
}

#[tokio::test]
async fn due_reminders_belong_to_the_unit_owner_only() {
    let app = test_app!();
    let t = app.teacher("T-NOTE-DUE-A", "general").await;
    let other = app.teacher("T-NOTE-DUE-B", "general").await;
    ended_run(&app, &t, 3, false).await;
    assert_eq!(list(&app, &other).await["unread"], 0);
    assert_eq!(list(&app, &t).await["unread"], 1);
}
