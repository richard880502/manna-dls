//! Set-up for tests that share worksheets with the community.

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::fixtures::{UMBRELLA_1, UMBRELLA_2, UMBRELLA_4};
use super::TestApp;

/// The paragraphs of the worksheets these tests share.
pub const SHARED_PARAGRAPHS: [&str; 3] = [UMBRELLA_1, UMBRELLA_2, UMBRELLA_4];

/// A worksheet made from [`SHARED_PARAGRAPHS`] and generated; nobody has opened it.
pub async fn generated_worksheet(app: &TestApp, t: &str, title: &str) -> i64 {
    let id = app
        .create_worksheet(
            t,
            json!({"material": {"title": title, "text": SHARED_PARAGRAPHS.join("\n\n")}}),
        )
        .await;
    app.start_generate(t, id).await;
    app.wait_worksheet_jobs(t, id).await;
    id
}

/// [`generated_worksheet`] with `title` saved as the worksheet's own.
pub async fn simple_worksheet(app: &TestApp, t: &str, title: &str) -> i64 {
    let id = generated_worksheet(app, t, title).await;
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(t),
            json!({"title": title}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    id
}

/// The PI turns the community on or off.
pub async fn switch(app: &TestApp, on: bool) {
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/community-settings",
            Some(&pi),
            json!({"enabled": on}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

pub async fn share(app: &TestApp, t: &str, id: i64, name: &str, remix: bool) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": true, "name": name, "allow_remix": remix}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["shared"], true);
}

pub async fn unshare(app: &TestApp, t: &str, id: i64) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["shared"], false);
}

/// The community's list of worksheets; `query` starts with `?` or is empty.
pub async fn explore(app: &TestApp, t: &str, query: &str) -> Value {
    let (s, v) = app
        .get(&format!("/api/community/worksheets{query}"), Some(t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// The ids of a page of the community list, in order.
pub fn ids(page: &Value) -> Vec<i64> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect()
}
