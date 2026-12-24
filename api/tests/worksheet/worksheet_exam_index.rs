//! The index of the exam papers' sentences (#643): it gives what a scan of every paper gives,
//! and follows what happens to the materials. Every paper here is invented.

use crate::common;

use common::TestApp;
use manna_api::worksheet::examples::exams::{scan, search, sync, sync_as, Row};
use manna_api::worksheet::examples::Asked;
use serde_json::{json, Value};

const PAPERS: [(&str, &str); 3] = [
    (
        "114 統測英文試題",
        "We found that it's hard to protect a garden in winter.\n\n\
         They don’t waste any water, and the wasteful pipes are gone.\n\n\
         1. The farmer built a fence to ____ the crops. (A) protect (B) paint (C) sell (D) count\n\n\
         2. Which word means a small boat? (A) canoe (B) wagon (C) sled (D) kite\n\n\
         He found out that the roof leaked badly.",
    ),
    (
        "113 學測英文試題",
        "It was so cold that the lake froze over.\n\n\
         The rangers gave the hikers some protection from the wind.\n\n\
         She is not only kind but also very patient.\n\n\
         You will find that the path is steep.",
    ),
    (
        "112 統測英文試題",
        "Please look after the little garden behind the school.\n\n\
         I don't think the museum opens on Mondays.",
    ),
];

async fn paper(app: &TestApp, t: &str, title: &str, category: &str, text: &str) -> i64 {
    let id = app.paste_id(t, title, text).await;
    sqlx::query("UPDATE materials SET scope = 'platform', category = $2 WHERE id = $1")
        .bind(id)
        .bind(category)
        .execute(&app.db)
        .await
        .unwrap();
    id
}

async fn papers(app: &TestApp, t: &str) -> Vec<i64> {
    let mut ids = Vec::new();
    for (title, text) in PAPERS {
        let category = if title.contains("學測") {
            "學測英文"
        } else {
            "統測英文"
        };
        ids.push(paper(app, t, title, category, text).await);
    }
    ids
}

async fn found(app: &TestApp, asked: Asked) -> Value {
    json!(search(&app.db, None, asked).await.unwrap())
}

fn words(list: &[&str]) -> Asked {
    Asked::Words(list.iter().map(|w| w.to_string()).collect())
}

async fn texts(app: &TestApp, word: &str) -> Vec<String> {
    found(app, words(&[word])).await[0]["hits"]
        .as_array()
        .map(|hits| {
            hits.iter()
                .map(|h| h["text"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Each indexed material's time and label.
async fn state(app: &TestApp) -> Vec<(i64, Option<String>, String)> {
    sqlx::query_as(
        "SELECT material_id, label, indexed_at::text FROM exam_papers ORDER BY material_id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn the_index_gives_what_a_scan_gives() {
    let app = test_app!();
    let t = app.teacher("T-INDEX-1", "general").await;
    papers(&app, &t).await;
    let rows = || async {
        sqlx::query_as::<_, Row>(
            "SELECT id, title, filename, tags, category, paragraphs, text_source
               FROM materials WHERE scope = 'platform' ORDER BY id",
        )
        .fetch_all(&app.db)
        .await
        .unwrap()
    };
    let mut asked = vec![words(&[
        "protect",
        "waste",
        "canoe",
        "it's",
        "don't",
        "don’t",
        "garden",
        "look after",
        "find",
        "giraffe",
    ])];
    for pattern in [
        "found that",
        "find that",
        "so + adj. + that + S + V",
        "not only … but also …",
        "don't think",
        "S + V + O",
    ] {
        asked.push(Asked::Pattern(pattern.to_string()));
    }
    for asked in asked {
        let through = found(&app, asked.clone()).await;
        let whole = json!(scan(rows().await, None, &asked));
        assert_eq!(through, whole, "{asked:?}");
    }
    let protect = found(&app, words(&["protect"])).await;
    assert_eq!(protect[0]["hits"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn the_index_follows_the_materials() {
    let app = test_app!();
    let t = app.teacher("T-INDEX-2", "general").await;
    let ids = papers(&app, &t).await;
    let other = paper(&app, &t, "114 統測英文答案", "統測英文", "1. A 2. B").await;
    assert_eq!(texts(&app, "museum").await.len(), 1);
    let first = state(&app).await;
    assert_eq!(first.len(), 4);
    assert_eq!(first[3], (other, None, first[3].2.clone()));
    // Nothing changed: nothing is cut again, the answers included.
    sync(&app.db).await.unwrap();
    assert_eq!(state(&app).await, first);

    sqlx::query(
        "UPDATE materials SET paragraphs = replace(paragraphs::text, 'museum', 'library')::jsonb
          WHERE id = $1",
    )
    .bind(ids[2])
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(texts(&app, "museum").await, Vec::<String>::new());
    assert_eq!(texts(&app, "library").await.len(), 1);
    assert_eq!(state(&app).await[..2], first[..2]);

    sqlx::query("UPDATE materials SET title = '111 統測英文試題' WHERE id = $1")
        .bind(ids[2])
        .execute(&app.db)
        .await
        .unwrap();
    let v = found(&app, words(&["library"])).await;
    assert_eq!(v[0]["hits"][0]["label"], "111 統測");

    sqlx::query("UPDATE materials SET category = '考試說明' WHERE id = $1")
        .bind(ids[2])
        .execute(&app.db)
        .await
        .unwrap();
    assert!(texts(&app, "library").await.is_empty());
    assert_eq!(state(&app).await.len(), 3);

    sqlx::query("DELETE FROM materials WHERE id = $1")
        .bind(ids[1])
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(texts(&app, "kind").await, Vec::<String>::new());
    assert_eq!(texts(&app, "protect").await.len(), 2);

    // Raised cutting rules: every material again.
    let before = state(&app).await;
    sync_as(&app.db, 999).await.unwrap();
    let after = state(&app).await;
    assert!(before.iter().zip(&after).all(|(a, b)| a.2 != b.2));
}

#[tokio::test]
async fn two_index_runs_at_once_leave_one_copy() {
    let app = test_app!();
    let t = app.teacher("T-INDEX-3", "general").await;
    papers(&app, &t).await;
    let (a, b) = tokio::join!(sync(&app.db), sync(&app.db));
    a.unwrap();
    b.unwrap();
    let (entries, seqs): (i64, i64) =
        sqlx::query_as("SELECT count(*), count(DISTINCT (material_id, seq)) FROM exam_entries")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(entries, seqs);
    assert_eq!(state(&app).await.len(), 3);
    assert_eq!(texts(&app, "protect").await.len(), 3);
}
