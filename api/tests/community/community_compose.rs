//! 挑大題合成 (docs/COMMUNITY.md): one private worksheet made of blocks of several shared ones.
use crate::common;

use std::collections::HashSet;

use axum::http::StatusCode;
use manna_api::worksheet::images::ImageConfig;
use serde_json::{json, Value};

use common::db::{count, while_withdrawing};
use common::fixtures::passage;
use common::storage::TempDir;

const PRIVATE_REQUEST: &str = "SECRET-REQUEST-ZEBRA 請多出推論題";
const PRIVATE_NOTE: &str = "SECRET-SOURCE-NOTE-OTTER";
const PRIVATE_LESSON: &str = "SECRET-LESSON-TITLE-HERON";
const PRIVATE_CLASS: &str = "SECRET-CLASS-NAME-BADGER";
const PRIVATE_SEED_TASK: &str = "SECRET-SEED-TASK-LYNX";
const THREE: [&str; 3] = ["basic", "standard", "advanced"];
/// The author's 教師備註 on a block, and the note her own generation left on one.
const PRIVATE_TEACHER_NOTE: &str = "SECRET-TEACHER-NOTE-MARTEN";
const PRIVATE_BLOCK_MESSAGE: &str = "SECRET-BLOCK-MESSAGE-PLOVER";

// ---------------------------------------------------------------- helpers

async fn make_with(
    app: &common::TestApp,
    t: &str,
    title: &str,
    text: &str,
    levels: &[&str],
    extra: Value,
) -> i64 {
    let mut body = json!({"material": {"title": title, "text": text}});
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    let (s, v) = app.post("/api/worksheets", Some(t), body).await;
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
    // The title is the worksheet's own, and every block carries it so that a taken block can be
    // told from the same block of another worksheet.
    edit(app, t, id, |c| {
        if levels != ["standard"] {
            // A generation makes the 一般版 only: the other versions are saved onto it.
            c["levels"] = json!(levels);
            for b in c["blocks"].as_array_mut().unwrap() {
                for k in ["items", "scaffolds", "glosses"] {
                    for x in b
                        .get_mut(k)
                        .and_then(Value::as_array_mut)
                        .into_iter()
                        .flatten()
                    {
                        x["levels"] = json!(levels);
                    }
                }
            }
        }
        for b in c["blocks"].as_array_mut().unwrap() {
            let block = b["id"].as_str().unwrap().to_string();
            b["title"] = json!(format!("{title}/{block}"));
        }
    })
    .await;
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

async fn make(app: &common::TestApp, t: &str, title: &str) -> i64 {
    make_with(app, t, title, &passage(""), &["standard"], json!({})).await
}

async fn state(app: &common::TestApp, t: &str, id: i64) -> Value {
    let (s, v) = app.get(&format!("/api/worksheets/{id}"), Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// Changes the content of the latest version and saves it.
async fn edit(app: &common::TestApp, t: &str, id: i64, f: impl FnOnce(&mut Value)) {
    let mut content = state(app, t, id).await["content"].clone();
    f(&mut content);
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(t),
            json!({"content": content}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

fn block_mut<'a>(c: &'a mut Value, id: &str) -> &'a mut Value {
    c["blocks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|b| b["id"] == id)
        .unwrap_or_else(|| panic!("no block {id}"))
}

async fn switch(app: &common::TestApp, on: bool) {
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

async fn share(app: &common::TestApp, t: &str, id: i64, name: &str, remix: bool) {
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": true, "name": name, "allow_remix": remix}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

/// The PI takes the worksheet's post off the wall (or puts it back).
async fn hide(app: &common::TestApp, id: i64, hidden: bool) {
    let post: i64 = sqlx::query_scalar("SELECT id FROM community_posts WHERE worksheet_id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            &format!("/api/admin/community/posts/{post}/hidden"),
            Some(&pi),
            json!({"hidden": hidden}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
}

async fn unshare(app: &common::TestApp, t: &str, id: i64) {
    let (s, _) = app
        .put(
            &format!("/api/worksheets/{id}/share"),
            Some(t),
            json!({"shared": false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
}

fn parts(list: &[(i64, &[&str])]) -> Value {
    json!(list
        .iter()
        .map(|(id, blocks)| json!({"worksheet_id": id, "block_ids": blocks}))
        .collect::<Vec<_>>())
}

async fn compose(app: &common::TestApp, t: &str, body: Value) -> (StatusCode, Value) {
    app.post("/api/community/compose", Some(t), body).await
}

async fn composed(app: &common::TestApp, t: &str, list: &[(i64, &[&str])]) -> i64 {
    let (s, v) = compose(app, t, json!({"parts": parts(list)})).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["worksheet_id"].as_i64().unwrap()
}

fn block_ids(content: &Value) -> Vec<String> {
    content["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap().to_string())
        .collect()
}

fn titles(content: &Value) -> Vec<String> {
    content["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["title"].as_str().unwrap().to_string())
        .collect()
}

/// Every version, both audiences: the sheet answers and prints exactly `blocks` blocks; and the
/// exports (DOCX and PDF) of each work.
async fn assert_prints_everywhere(
    app: &common::TestApp,
    t: &str,
    id: i64,
    levels: &[&str],
    expected: Option<usize>,
) {
    for level in levels {
        for audience in ["student", "teacher"] {
            let (s, sheet) = app
                .get(
                    &format!("/api/worksheets/{id}/sheet?level={level}&audience={audience}"),
                    Some(t),
                )
                .await;
            assert_eq!(s, StatusCode::OK, "{level} {audience} {sheet}");
            let n = sheet["blocks"].as_array().unwrap().len();
            assert!(n > 0, "{level} {audience} prints nothing");
            if let Some(expected) = expected {
                assert_eq!(n, expected, "{level} {audience}");
            }
            for format in ["docx", "pdf"] {
                let r = app
                    .send_raw(
                        axum::http::Method::GET,
                        &format!(
                            "/api/worksheets/{id}/export?format={format}&level={level}&audience={audience}"
                        ),
                        &[("authorization", &format!("Bearer {t}"))],
                        Vec::new(),
                    )
                    .await;
                assert_eq!(
                    r.status,
                    StatusCode::OK,
                    "{format} {level} {audience}: {}",
                    String::from_utf8_lossy(&r.body)
                );
                assert!(r.body.len() > 500);
            }
        }
    }
}

// ---------------------------------------------------------------- the document

#[tokio::test]
async fn blocks_of_several_worksheets_become_one_private_worksheet() {
    let app = test_app!();
    switch(&app, true).await;
    let a_owner = app.teacher("T-CA", "general").await;
    let b_owner = app.teacher("T-CB", "general").await;
    let me = app.teacher("T-CME", "general").await;
    let a = make(&app, &a_owner, "Sheet A").await;
    let b = make(&app, &b_owner, "Sheet B").await;
    // What the owners tied to their own SOP and templates, and an objective of A.
    edit(&app, &a_owner, a, |c| {
        c["objectives"] = json!([{
            "id": "obj1", "type": "content", "text": "A 的目標",
            "student_facing_en": "I can find details.", "origin": "teacher", "sop_id": "sop-o1"
        }, {
            "id": "obj2", "type": "language", "text": "不會被帶走", "student_facing_en": "Unused.",
            "origin": "teacher", "sop_id": "sop-o2"
        }]);
        c["show_objectives"] = json!(true);
        let b2 = block_mut(c, "r1b2");
        b2["objective_ids"] = json!(["obj1", "gone"]);
        b2["vocabulary"] =
            json!([{"word": "idea", "paragraph_id": "p2"}, {"word": "x", "paragraph_id": "p4"}]);
        let b1 = block_mut(c, "r1b1");
        b1["sop_block_id"] = json!("sop-b1");
        b1["template_section_id"] = json!("tpl-s1");
        b1["teacher_notes"] = json!(PRIVATE_TEACHER_NOTE);
        b1["message"] = json!(PRIVATE_BLOCK_MESSAGE);
    })
    .await;
    share(&app, &a_owner, a, "anonymous", true).await;
    share(&app, &b_owner, b, "name", true).await;

    let before_a = state(&app, &a_owner, a).await;
    let copy = composed(&app, &me, &[(a, &["r1b2", "r1b1"]), (b, &["r1b3", "exit"])]).await;
    let st = state(&app, &me, copy).await;
    let content = &st["content"];

    // Blocks: new unique ids in the order given; the rest of each block is kept.
    assert_eq!(block_ids(content), ["b1", "b2", "b3", "b4"]);
    assert_eq!(
        titles(content),
        [
            "Sheet A/r1b2",
            "Sheet A/r1b1",
            "Sheet B/r1b3",
            "Sheet B/exit"
        ]
    );
    // The authors' notes stay theirs; the answer keys come along.
    let text = content.to_string();
    for secret in [PRIVATE_TEACHER_NOTE, PRIVATE_BLOCK_MESSAGE] {
        assert!(!text.contains(secret), "{secret} in the composed sheet");
    }
    assert!(content["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b["teacher_notes"] == "" && b["message"].is_null()));
    let mut item_ids = HashSet::new();
    for (k, b) in content["blocks"].as_array().unwrap().iter().enumerate() {
        assert!(b["sop_block_id"].is_null() && b["template_section_id"].is_null());
        for i in b["items"].as_array().unwrap() {
            let id = i["id"].as_str().unwrap();
            assert!(id.starts_with(&format!("b{}-i", k + 1)), "{id}");
            assert!(item_ids.insert(id.to_string()), "{id} twice");
        }
    }
    // The questions keep their own numbers, which the texts refer to (「Question 5」).
    assert_eq!(content["blocks"][0]["items"][0]["id"], "b1-i1");
    assert_eq!(
        content["blocks"][0]["items"][0]["prompt"],
        before_a["content"]["blocks"][2]["items"][0]["prompt"]
    );

    // Paragraphs: A's two (p1, p2), then all of B's (the exit ticket names none), new ids.
    let src_a = before_a["material"]["paragraphs"]
        .as_array()
        .unwrap()
        .clone();
    let src_b = state(&app, &b_owner, b).await["material"]["paragraphs"]
        .as_array()
        .unwrap()
        .clone();
    let own: Vec<Value> = st["material"]["paragraphs"].as_array().unwrap().clone();
    let expect_ids: Vec<String> = (1..=own.len()).map(|n| format!("p{n}")).collect();
    assert_eq!(
        own.iter()
            .map(|p| p["id"].as_str().unwrap().to_string())
            .collect::<Vec<_>>(),
        expect_ids
    );
    assert_eq!(own.len(), 2 + src_b.len());
    assert_eq!(own[0]["text"], src_a[0]["text"]);
    assert_eq!(own[1]["text"], src_a[1]["text"]);
    let text_of = |id: &str| -> String {
        own.iter().find(|p| p["id"] == id).unwrap()["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    // b1 = A's r1b2 (paragraph 2), b2 = A's r1b1 (paragraph 1), b3 = B's r1b3, b4 = B's exit.
    let ids_of = |k: usize| -> Vec<String> {
        content["blocks"][k]["paragraph_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ids_of(0).iter().map(|i| text_of(i)).collect::<Vec<_>>(),
        [src_a[1]["text"].as_str().unwrap()]
    );
    assert_eq!(
        ids_of(1).iter().map(|i| text_of(i)).collect::<Vec<_>>(),
        [src_a[0]["text"].as_str().unwrap()]
    );
    let b3_source = state(&app, &b_owner, b).await["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == "r1b3")
        .unwrap()["paragraph_ids"][0]
        .as_str()
        .unwrap()
        .to_string();
    let b3_text = src_b
        .iter()
        .find(|p| p["id"] == b3_source.as_str())
        .unwrap()["text"]
        .clone();
    assert_eq!(
        ids_of(2).iter().map(|i| text_of(i)).collect::<Vec<_>>(),
        [b3_text.as_str().unwrap()]
    );
    // A block that named none now names its whole source text, and only that.
    assert_eq!(ids_of(3).len(), src_b.len());
    assert!(ids_of(3)
        .iter()
        .all(|i| src_b.iter().any(|p| p["text"] == text_of(i).as_str())));
    assert_eq!(
        count(
            &app,
            &format!("SELECT paragraph_seq::BIGINT FROM worksheets WHERE id = {copy}")
        )
        .await,
        own.len() as i64
    );
    // A vocabulary row names the copy of its paragraph, or none when it did not come along.
    let vocab = content["blocks"][0]["vocabulary"].as_array().unwrap();
    assert_eq!(
        text_of(vocab[0]["paragraph_id"].as_str().unwrap()),
        src_a[1]["text"].as_str().unwrap()
    );
    assert!(vocab[1]["paragraph_id"].is_null());

    // Objectives: only the one a taken block points at, new id, cut from A's SOP.
    let objectives = content["objectives"].as_array().unwrap();
    assert_eq!(objectives.len(), 1);
    assert_eq!(objectives[0]["id"], "o1");
    assert_eq!(objectives[0]["text"], "A 的目標");
    assert!(objectives[0]["sop_id"].is_null());
    assert_eq!(content["blocks"][0]["objective_ids"], json!(["o1"]));
    assert!(!st.to_string().contains("不會被帶走"));

    // The rest: versions and settings of the first source, nothing chosen, no notices, own title.
    assert_eq!(content["levels"], before_a["content"]["levels"]);
    assert!(content["chosen"].is_null());
    assert_eq!(content["notices"], json!([]));
    assert_eq!(st["title"], "組合學習單");
    assert_eq!(st["material"]["title"], "組合學習單");
    assert_eq!(st["material"]["source"]["kind"], "pasted");
    assert_eq!(st["settings"]["levels"], before_a["settings"]["levels"]);
    assert_eq!(st["settings"]["content_objective"], Value::Null);
    assert_eq!(st["generated"], true);

    // It is mine, private, with its own one-version history; the sources are untouched.
    let (s, _) = app
        .get(&format!("/api/worksheets/{copy}"), Some(&a_owner))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(
        state(&app, &a_owner, a).await["content"],
        before_a["content"]
    );
    let row: (Option<String>, Option<i64>, i64) = sqlx::query_as(
        "SELECT entry, remixed_from, (SELECT COUNT(*) FROM worksheet_versions
                                       WHERE worksheet_id = $1) FROM worksheets WHERE id = $1",
    )
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(row, (Some("community_compose".into()), None, 1));
    let sources: Vec<(i64, i32, i32)> = sqlx::query_as(
        "SELECT source_id, blocks, position FROM worksheet_compose_sources
          WHERE worksheet_id = $1 ORDER BY position",
    )
    .bind(copy)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(sources, [(a, 2, 0), (b, 2, 1)]);
    let log: Value =
        sqlx::query_scalar("SELECT payload FROM usage_logs WHERE event = 'community_compose'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(
        log,
        json!({
            "copy_id": copy, "sources": [a, b], "blocks": 4,
            "picks": [{"source_id": a, "block_ids": ["r1b2", "r1b1"]},
                      {"source_id": b, "block_ids": ["r1b3", "exit"]}],
            "origins": ["wall", "wall"], "mode": "as_is", "material_id": null,
            "paragraphs": null,
        })
    );

    // It prints, both audiences, and exports.
    assert_prints_everywhere(&app, &me, copy, &["standard"], None).await;

    // 「改編自」: both sources by how they chose to be shown, only while they are shared.
    let from = &st["composed_from"];
    assert_eq!(from[0]["id"], a);
    assert_eq!(from[0]["owner_name"], "一位老師");
    assert_eq!(from[1]["owner_name"], "T-CB");
    assert!(!from.to_string().contains("T-CA"));
    assert_eq!(st["remixed_from"], Value::Null);
    unshare(&app, &a_owner, a).await;
    let st = state(&app, &me, copy).await;
    assert_eq!(st["composed_from"].as_array().unwrap().len(), 1);
    assert_eq!(st["composed_from"][0]["id"], b);
    assert!(!st["content"]["blocks"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn composed_sheets_count_as_remixes_of_each_source() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-CNT-O", "general").await;
    let me = app.teacher("T-CNT-ME", "general").await;
    let a = make(&app, &owner, "Counted A").await;
    let b = make(&app, &owner, "Counted B").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &owner, b, "name", true).await;
    composed(&app, &me, &[(a, &["r1b1", "r1b2"]), (b, &["r1b1"])]).await;
    composed(&app, &me, &[(a, &["exit"])]).await;
    let (_, page) = app.get("/api/community/worksheets", Some(&me)).await;
    let remixes = |id: i64| {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["remixes"]
            .clone()
    };
    // One per composed sheet, not per block.
    assert_eq!((remixes(a), remixes(b)), (json!(2), json!(1)));
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    let mine_count = |id: i64| {
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["remixes"]
            .clone()
    };
    assert_eq!((mine_count(a), mine_count(b)), (json!(2), json!(1)));
    let (_, sorted) = app
        .get("/api/community/worksheets?sort=remixed", Some(&me))
        .await;
    assert_eq!(sorted["items"][0]["id"], a);
    assert!(!mine.to_string().contains("T-CNT-ME"));

    // The owner may compose from her own shared worksheets (keeping her own 教師備註), but that
    // does not raise their count.
    edit(&app, &owner, a, |c| {
        block_mut(c, "r1b1")["teacher_notes"] = json!(PRIVATE_TEACHER_NOTE);
    })
    .await;
    let own = composed(&app, &owner, &[(a, &["r1b1"]), (b, &["r1b2"])]).await;
    assert_eq!(
        state(&app, &owner, own).await["content"]["blocks"][0]["teacher_notes"],
        PRIVATE_TEACHER_NOTE
    );
    let (_, page) = app.get("/api/community/worksheets", Some(&me)).await;
    let count_of = |id: i64| {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["remixes"]
            .clone()
    };
    assert_eq!((count_of(a), count_of(b)), (json!(2), json!(1)));
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    let mine_count = |id: i64| {
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["remixes"]
            .clone()
    };
    assert_eq!((mine_count(a), mine_count(b)), (json!(2), json!(1)));
}

// ---------------------------------------------------------------- notices

/// The `borrowed` notifications of one teacher: the notice an author gets when one of her
/// worksheets is taken, the same one 拿來改 writes.
async fn borrowed(app: &common::TestApp, t: &str) -> Vec<Value> {
    let (s, v) = app.get("/api/notifications", Some(t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "borrowed")
        .cloned()
        .collect()
}

#[tokio::test]
async fn composing_notifies_each_colleague_whose_sheet_was_taken() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-NT-O", "general").await;
    let me = app.teacher("T-NT-ME", "general").await;
    let a = make(&app, &owner, "Notified A").await;
    let b = make(&app, &owner, "Notified B").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &owner, b, "name", true).await;
    composed(&app, &me, &[(a, &["r1b1"]), (b, &["r1b1"])]).await;

    let notices = borrowed(&app, &owner).await;
    assert_eq!(notices.len(), 2, "{notices:?}");
    let mut payloads: Vec<Value> = notices.iter().map(|n| n["payload"].clone()).collect();
    payloads.sort_by_key(|p| p["worksheet_id"].as_i64());
    assert_eq!(
        payloads,
        vec![
            json!({"worksheet_id": a, "title": "Notified A"}),
            json!({"worksheet_id": b, "title": "Notified B"}),
        ]
    );
    // Nothing about the composer: her teacher code is nowhere in the owner's notifications.
    let (_, all) = app.get("/api/notifications", Some(&owner)).await;
    assert!(!all.to_string().contains("T-NT-ME"), "{all}");
    assert!(borrowed(&app, &me).await.is_empty());
}

#[tokio::test]
async fn composing_from_my_own_sheet_does_not_notify_me() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-NO-O", "general").await;
    let colleague = app.teacher("T-NO-C", "general").await;
    let a = make(&app, &owner, "Mine A").await;
    let c = make(&app, &colleague, "Theirs C").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &colleague, c, "name", true).await;
    composed(&app, &owner, &[(a, &["r1b1"]), (c, &["r1b1"])]).await;
    // Her own worksheet is not another teacher using it: no notice to herself.
    assert!(borrowed(&app, &owner).await.is_empty());
    let notices = borrowed(&app, &colleague).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(
        notices[0]["payload"],
        json!({"worksheet_id": c, "title": "Theirs C"})
    );
}

#[tokio::test]
async fn a_remix_and_a_composition_are_two_borrowings() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-TWO-O", "general").await;
    let me = app.teacher("T-TWO-ME", "general").await;
    let a = make(&app, &owner, "Twice A").await;
    share(&app, &owner, a, "name", true).await;
    let (s, v) = app
        .post(
            &format!("/api/community/worksheets/{a}/remix"),
            Some(&me),
            json!({}),
        )
        .await;
    assert!(s.is_success(), "{v}");
    composed(&app, &me, &[(a, &["r1b1"])]).await;

    // The remix and the composition are two borrowings of the same worksheet, and their
    // dedupe keys never collide: the owner is noticed once for each of them.
    let notices = borrowed(&app, &owner).await;
    assert_eq!(notices.len(), 2, "{notices:?}");
    for n in &notices {
        assert_eq!(
            n["payload"],
            json!({"worksheet_id": a, "title": "Twice A"}),
            "{notices:?}"
        );
    }

    composed(&app, &me, &[(a, &["r1b1"])]).await;
    // One notice per borrowing, so a second composition from the same sheet is noticed too.
    assert_eq!(borrowed(&app, &owner).await.len(), 3);
}

#[tokio::test]
async fn the_preview_lists_the_blocks_the_version_prints() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-PV-O", "general").await;
    let me = app.teacher("T-PV-ME", "general").await;
    let a = make(&app, &owner, "Preview A").await;
    edit(&app, &owner, a, |c| {
        block_mut(c, "r1b2")["enabled"] = json!(false);
    })
    .await;
    share(&app, &owner, a, "name", true).await;
    let (s, v) = app
        .get(&format!("/api/community/worksheets/{a}"), Some(&me))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let ids: Vec<&str> = v["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["warmup", "r1b1", "r1b3", "r1b4", "exit"]);
    assert_eq!(v["blocks"][1]["title"], "Preview A/r1b1");
    assert_eq!(v["blocks"][1]["label"], "B");
    assert_eq!(v["blocks"][4]["label"], "");
    // The disabled block cannot be taken, and says which worksheet it was.
    let (s, v) = compose(&app, &me, json!({"parts": parts(&[(a, &["r1b2"])])})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Preview A"));
}

// ---------------------------------------------------------------- versions

fn levels_of(v: &Value) -> Vec<String> {
    v["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect()
}

/// A worksheet with the three versions, one of its questions with a 基礎版-only flag and tiers.
async fn tri(app: &common::TestApp, t: &str, title: &str) -> i64 {
    make_with(app, t, title, &passage(""), &THREE, json!({})).await
}

#[tokio::test]
async fn a_single_version_block_prints_in_every_version_of_a_three_version_sheet() {
    let app = test_app!();
    switch(&app, true).await;
    let o1 = app.teacher("T-LV1", "general").await;
    let o2 = app.teacher("T-LV2", "general").await;
    let me = app.teacher("T-LV-ME", "general").await;
    let three = tri(&app, &o1, "Three").await;
    let one = make(&app, &o2, "One").await;
    edit(&app, &o2, one, |c| {
        let b = block_mut(c, "r1b1");
        b["items"][0]["tiers"] = json!([{
            "level": "standard", "support_kind": "none", "support": ["Try: ___ ."],
            "answer": "std answer", "scoring": "score"
        }]);
        b["items"][0]["organizer"] = Value::Null;
    })
    .await;
    share(&app, &o1, three, "name", true).await;
    share(&app, &o2, one, "name", true).await;
    let src_items = state(&app, &o2, one).await["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == "r1b1")
        .unwrap()["items"]
        .as_array()
        .unwrap()
        .len();

    // The first source (three versions) decides.
    let copy = composed(&app, &me, &[(three, &["r1b1"]), (one, &["r1b1", "exit"])]).await;
    let st = state(&app, &me, copy).await;
    assert_eq!(levels_of(&st["content"]), THREE);
    let blocks = st["content"]["blocks"].as_array().unwrap();
    let from_one = &blocks[1];
    assert_eq!(from_one["title"], "One/r1b1");
    assert_eq!(from_one["items"].as_array().unwrap().len(), src_items);
    for item in from_one["items"].as_array().unwrap() {
        assert_eq!(levels_of(item), THREE, "{item}");
    }
    for s in from_one["scaffolds"].as_array().unwrap() {
        assert_eq!(levels_of(s), THREE);
    }
    // The tier of the one version is now the tier of each version, with that version's name.
    let tiers = from_one["items"][0]["tiers"].as_array().unwrap();
    let tier_levels: Vec<&str> = tiers.iter().map(|t| t["level"].as_str().unwrap()).collect();
    assert_eq!(tier_levels, THREE);
    assert!(tiers.iter().all(|t| t["answer"] == "std answer"));
    // Every version prints all three blocks, in both audiences, and exports.
    assert_prints_everywhere(&app, &me, copy, &THREE, Some(3)).await;
}

#[tokio::test]
async fn a_three_version_block_keeps_only_the_standard_content_in_a_single_version_sheet() {
    let app = test_app!();
    switch(&app, true).await;
    let o1 = app.teacher("T-LV3", "general").await;
    let o2 = app.teacher("T-LV4", "general").await;
    let me = app.teacher("T-LV-ME2", "general").await;
    let three = tri(&app, &o1, "Tri").await;
    let one = make(&app, &o2, "Single").await;
    edit(&app, &o1, three, |c| {
        let b = block_mut(c, "r1b3");
        let items = b["items"].as_array_mut().unwrap();
        // A question of the 基礎版 only, one of the 一般版, and tiers of all three versions.
        items[0]["levels"] = json!(["basic"]);
        items[1]["levels"] = json!(THREE);
        items[1]["tiers"] = json!(THREE
            .iter()
            .map(|l| json!({
                "level": l, "support_kind": "none", "support": [format!("support {l}")],
                "answer": format!("answer {l}"), "scoring": "s"
            }))
            .collect::<Vec<_>>());
        b["scaffolds"][0]["levels"] = json!(["advanced"]);
    })
    .await;
    share(&app, &o1, three, "name", true).await;
    share(&app, &o2, one, "name", true).await;
    let dropped = state(&app, &o1, three).await["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == "r1b3")
        .unwrap()["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // The single-version sheet comes first and decides: 一般版 only.
    let copy = composed(&app, &me, &[(one, &["r1b1"]), (three, &["r1b3", "r1b1"])]).await;
    let st = state(&app, &me, copy).await;
    assert_eq!(levels_of(&st["content"]), ["standard"]);
    let blocks = st["content"]["blocks"].as_array().unwrap();
    let taken = &blocks[1];
    assert_eq!(taken["title"], "Tri/r1b3");
    // The 基礎版-only question is gone; the other keeps only the 一般版 tier.
    let items = taken["items"].as_array().unwrap();
    let suffix = &dropped[dropped.rfind("-i").unwrap()..];
    assert!(
        items
            .iter()
            .all(|i| !i["id"].as_str().unwrap().ends_with(suffix)),
        "{items:?}"
    );
    assert!(
        items.iter().all(|i| levels_of(i) == ["standard"]),
        "{items:?}"
    );
    let with_tiers = items
        .iter()
        .find(|i| i["tiers"].as_array().is_some_and(|t| !t.is_empty()))
        .unwrap();
    assert_eq!(with_tiers["tiers"].as_array().unwrap().len(), 1);
    assert_eq!(with_tiers["tiers"][0]["level"], "standard");
    assert_eq!(with_tiers["tiers"][0]["answer"], "answer standard");
    // No orphans anywhere: every level in the document is the sheet's.
    for b in blocks {
        for i in b["items"].as_array().unwrap() {
            assert_eq!(
                i["tiers"]
                    .as_array()
                    .map_or(0, |t| t.iter().filter(|t| t["level"] != "standard").count()),
                0
            );
        }
        for s in b["scaffolds"].as_array().unwrap() {
            assert_eq!(levels_of(s), ["standard"]);
        }
    }
    // The block still has the questions the source printed in 一般版 (one fewer than before).
    let source_items = state(&app, &o1, three).await["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == "r1b3")
        .unwrap()["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| levels_of(i).contains(&"standard".to_string()))
        .count();
    assert_eq!(items.len(), source_items, "{dropped} left out");
    assert_prints_everywhere(&app, &me, copy, &["standard"], Some(3)).await;
}

#[tokio::test]
async fn a_block_with_nothing_in_the_new_versions_is_refused_by_name() {
    let app = test_app!();
    switch(&app, true).await;
    let o1 = app.teacher("T-LV5", "general").await;
    let o2 = app.teacher("T-LV6", "general").await;
    let me = app.teacher("T-LV-ME3", "general").await;
    let single = make(&app, &o1, "Std Sheet").await;
    // A source with the 基礎版 and 進階版 only, whose one block has a question of the 進階版
    // only and nothing else to print.
    let two = make_with(
        &app,
        &o2,
        "Two Sheet",
        &passage(""),
        &["basic", "advanced"],
        json!({}),
    )
    .await;
    edit(&app, &o2, two, |c| {
        let b = block_mut(c, "exit");
        b["instructions"] = json!("");
        b["scaffolds"] = json!([]);
        b["vocabulary"] = json!([]);
        let items = b["items"].as_array_mut().unwrap();
        items.truncate(1);
        items[0]["levels"] = json!(["advanced"]);
    })
    .await;
    share(&app, &o1, single, "name", true).await;
    share(&app, &o2, two, "name", true).await;
    // A 進階版-only question goes to the first version of the source (基礎版) when the sheet has
    // 一般版 and the source has none: nothing is left for it to print.
    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(single, &["r1b1"]), (two, &["exit"])])}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Two Sheet"));
    assert_eq!(
        count(&app, "SELECT COUNT(*) FROM worksheet_compose_sources").await,
        0
    );
}

// ---------------------------------------------------------------- permissions and limits

#[tokio::test]
async fn only_blocks_on_the_wall_and_open_to_remix_can_be_taken() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-PM-O", "general").await;
    let me = app.teacher("T-PM-ME", "general").await;
    let open = make(&app, &owner, "Open").await;
    let closed = make(&app, &owner, "Closed").await;
    let private = make(&app, &owner, "Private").await;
    let mine = make(&app, &me, "Mine").await;
    share(&app, &owner, open, "name", true).await;
    share(&app, &owner, closed, "name", false).await;

    let (s, v) = compose(&app, &me, json!({"parts": parts(&[(private, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(
        !v.to_string().contains("Private"),
        "the title of a worksheet that is not shared"
    );
    let (s, _) = compose(&app, &me, json!({"parts": parts(&[(999_999, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(open, &["r1b1"]), (closed, &["r1b1"])])}),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    // My own worksheet can be taken whether or not it is shared.
    composed(&app, &me, &[(mine, &["r1b1"])]).await;
    share(&app, &me, mine, "anonymous", false).await;
    composed(&app, &me, &[(mine, &["r1b1"]), (open, &["exit"])]).await;
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM worksheets WHERE entry = 'community_compose'"
        )
        .await,
        2,
        "the refused ones made nothing"
    );

    // Withdrawn or deleted since: refused, and the availability check says which.
    let (s, v) = app
        .post(
            "/api/community/compose/availability",
            Some(&me),
            json!({"worksheet_ids": [open, closed, private, 999_999]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({"available": [open], "unavailable": [closed, private, 999_999]})
    );
    unshare(&app, &owner, open).await;
    let (s, _) = compose(&app, &me, json!({"parts": parts(&[(open, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    share(&app, &owner, open, "name", true).await;
    let (s, _) = app
        .delete(&format!("/api/worksheets/{open}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = compose(&app, &me, json!({"parts": parts(&[(open, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Without a login, and with the switch off, nothing happens.
    let (s, _) = app
        .post("/api/community/compose", None, json!({"parts": []}))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    switch(&app, false).await;
    let before = count(&app, "SELECT COUNT(*) FROM worksheets").await;
    let (s, _) = compose(&app, &me, json!({"parts": parts(&[(mine, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    let (s, _) = app
        .post(
            "/api/community/compose/availability",
            Some(&me),
            json!({"worksheet_ids": [mine]}),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(count(&app, "SELECT COUNT(*) FROM worksheets").await, before);
}

#[tokio::test]
async fn a_source_the_pi_hides_cannot_be_taken_and_is_not_named() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-HID-O", "general").await;
    let me = app.teacher("T-HID-ME", "general").await;
    let a = make(&app, &owner, "Hidden A").await;
    let b = make(&app, &owner, "Shown B").await;
    share(&app, &owner, a, "anonymous", true).await;
    share(&app, &owner, b, "name", true).await;
    let copy = composed(&app, &me, &[(a, &["r1b1"]), (b, &["r1b1"])]).await;
    let names = |st: &Value| -> Vec<(i64, String)> {
        st["composed_from"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["id"].as_i64().unwrap(),
                    s["owner_name"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    assert_eq!(
        names(&state(&app, &me, copy).await),
        vec![(a, "一位老師".to_string()), (b, "T-HID-O".to_string())]
    );

    // Taken down by the PI: still shared by its owner, but off the wall for everybody.
    hide(&app, a, true).await;
    let (s, v) = compose(&app, &me, json!({"parts": parts(&[(a, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(!v.to_string().contains("Hidden A"));
    let (_, v) = app
        .post(
            "/api/community/compose/availability",
            Some(&me),
            json!({"worksheet_ids": [a, b]}),
        )
        .await;
    assert_eq!(v, json!({"available": [b], "unavailable": [a]}));
    assert_eq!(
        names(&state(&app, &me, copy).await),
        vec![(b, "T-HID-O".to_string())]
    );
    // Its owner's own worksheet stays hers to take blocks from: the hide is about the wall.
    composed(&app, &owner, &[(a, &["r1b1"])]).await;

    // Put back, and shown by the name the owner chose since: the post's choice is what counts.
    hide(&app, a, false).await;
    share(&app, &owner, a, "name", true).await;
    assert_eq!(
        names(&state(&app, &me, copy).await),
        vec![(a, "T-HID-O".to_string()), (b, "T-HID-O".to_string())]
    );
    composed(&app, &me, &[(a, &["r1b1"])]).await;
}

#[tokio::test]
async fn a_withdrawal_under_way_wins_over_a_composition() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-RACE-O", "general").await;
    let me = app.teacher("T-RACE-ME", "general").await;
    let a = make(&app, &owner, "Racing A").await;
    share(&app, &owner, a, "name", true).await;
    let body = json!({"parts": parts(&[(a, &["r1b1"])])});
    let (s, v) = while_withdrawing(&app, a, compose(&app, &me, body)).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM worksheets WHERE entry = 'community_compose'"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn the_request_is_checked_before_anything_is_made() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-RQ-O", "general").await;
    let me = app.teacher("T-RQ-ME", "general").await;
    let a = make(&app, &owner, "Req A").await;
    share(&app, &owner, a, "name", true).await;
    let mut many = Vec::new();
    for n in 0..6 {
        let w = make(&app, &owner, &format!("Many {n}")).await;
        share(&app, &owner, w, "name", true).await;
        many.push(w);
    }

    for (body, why) in [
        (json!({"parts": []}), "no parts"),
        (
            json!({"parts": parts(&[(a, &[])])}),
            "a part without blocks",
        ),
        (
            json!({"parts": parts(&[(a, &["nope"])])}),
            "an unknown block",
        ),
        (
            json!({"parts": parts(&[(a, &["r1b1", "r1b1"])])}),
            "a block twice",
        ),
        (
            json!({"parts": parts(&[(a, &["r1b1"]), (a, &["r1b1"])])}),
            "a block twice in two parts",
        ),
        (
            json!({"parts": parts(&[(a, &["r1b1"])]), "title": "字".repeat(81)}),
            "a long title",
        ),
        (
            json!({"parts": parts(&[(a, &["r1b1"])]), "extra": 1}),
            "an unknown field",
        ),
        (
            json!({"parts": parts(&[(a, &["r1b1"]), (many[0], &["r1b1"]), (many[1], &["r1b1"]),
                                    (many[2], &["r1b1"]), (many[3], &["r1b1"]), (many[4], &["r1b1"]),
                                    (many[5], &["r1b1"])])}),
            "seven worksheets",
        ),
    ] {
        let (s, v) = compose(&app, &me, body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{why}: {v}");
    }
    // More than twenty blocks (the worksheets have five each: 5 x 5 = 25).
    let five = ["warmup", "r1b1", "r1b2", "r1b3", "exit"];
    let list: Vec<(i64, &[&str])> = many[..5].iter().map(|w| (*w, &five[..])).collect();
    let (s, v) = compose(&app, &me, json!({"parts": parts(&list)})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM worksheets WHERE entry = 'community_compose'"
        )
        .await,
        0
    );

    // A title is kept (trimmed); the same worksheet may come in two parts, order as given.
    let (s, v) = compose(
        &app,
        &me,
        json!({"title": "  我的組合  ",
               "parts": parts(&[(a, &["r1b3"]), (many[0], &["r1b1"]), (a, &["r1b1"])])}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["worksheet_id"].as_i64().unwrap();
    let st = state(&app, &me, id).await;
    assert_eq!(st["title"], "我的組合");
    assert_eq!(
        titles(&st["content"]),
        ["Req A/r1b3", "Many 0/r1b1", "Req A/r1b1"]
    );
    // Twenty blocks are fine.
    let list: Vec<(i64, &[&str])> = many[..4].iter().map(|w| (*w, &five[..])).collect();
    composed(&app, &me, &list).await;
}

// ---------------------------------------------------------------- pictures and privacy

#[tokio::test]
async fn pictures_of_the_taken_blocks_come_along_under_the_new_ids() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(Some(ImageConfig::fake()), None));
    switch(&app, true).await;
    let owner = app.teacher("T-PIC-O", "general").await;
    let me = app.teacher("T-PIC-ME", "general").await;
    let a = make_with(
        &app,
        &owner,
        "Pic A",
        &passage("FAKE_IMG_PHOTO"),
        &["standard"],
        json!({}),
    )
    .await;
    app.wait_images(&owner, a).await;
    let other = make(&app, &owner, "Plain").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &owner, other, "name", true).await;
    let src = state(&app, &owner, a).await;
    let slotted: Vec<(String, String)> = src["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| {
            b["image_slots"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(move |s| {
                    (
                        b["id"].as_str().unwrap().to_string(),
                        s["id"].as_str().unwrap().to_string(),
                    )
                })
        })
        .collect();
    assert_eq!(slotted.len(), 2, "{slotted:?}");
    let (done_block, done_slot) = slotted[0].clone();
    let (failed_block, _) = slotted[1].clone();
    let source_row: (String, String) = sqlx::query_as(
        "SELECT storage_key, sha256 FROM worksheet_images
          WHERE worksheet_id = $1 AND slot_id = $2 AND current AND status = 'done'",
    )
    .bind(a)
    .bind(&done_slot)
    .fetch_one(&app.db)
    .await
    .unwrap();

    // The plain worksheet's block goes first, so the pictures' new block ids move.
    let copy = composed(
        &app,
        &me,
        &[
            (other, &["r1b3"]),
            (a, &[done_block.as_str(), failed_block.as_str(), "exit"]),
        ],
    )
    .await;
    let st = state(&app, &me, copy).await;
    let content = &st["content"];
    assert_eq!(block_ids(content), ["b1", "b2", "b3", "b4"]);
    assert_eq!(content["blocks"][1]["image_slots"][0]["id"], "b2-p1");
    assert_eq!(content["blocks"][2]["image_slots"][0]["id"], "b3-p1");
    let rows: Vec<(String, String, String, String, bool, i64)> = sqlx::query_as(
        "SELECT block_id, slot_id, storage_key, sha256, current, teacher_id FROM worksheet_images
          WHERE worksheet_id = $1 ORDER BY slot_id",
    )
    .bind(copy)
    .fetch_all(&app.db)
    .await
    .unwrap();
    // Only the finished picture has a row (the failed one stays an empty box, as in a remix).
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "b2");
    assert_eq!(rows[0].1, "b2-p1");
    assert_eq!(
        (rows[0].2.as_str(), rows[0].3.as_str()),
        (source_row.0.as_str(), source_row.1.as_str())
    );
    assert!(rows[0].4);
    let me_id: i64 = sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = 'T-PIC-ME'")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(rows[0].5, me_id);
    // The sheet prints it, and so does the export; the original is untouched.
    let (_, sheet) = app
        .get(
            &format!("/api/worksheets/{copy}/sheet?audience=student"),
            Some(&me),
        )
        .await;
    let printed: Vec<&Value> = sheet["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["images"].as_array().into_iter().flatten())
        .collect();
    assert_eq!(printed.len(), 2);
    assert_eq!(printed[0]["status"], "done");
    let r = app
        .send_raw(
            axum::http::Method::GET,
            &format!("/api/worksheets/{copy}/export?format=docx&audience=student"),
            &[("authorization", &format!("Bearer {me}"))],
            Vec::new(),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let zip = zip::ZipArchive::new(std::io::Cursor::new(r.body.clone())).unwrap();
    assert!(zip
        .file_names()
        .any(|n| n.is_ok_and(|n| n.starts_with("word/media/"))));
    assert_eq!(
        count(
            &app,
            &format!("SELECT COUNT(*) FROM worksheet_images WHERE worksheet_id = {a}")
        )
        .await,
        2
    );
}

#[tokio::test]
async fn nothing_that_belongs_to_the_owners_comes_along() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-PRIV-O", "general").await;
    let me = app.teacher("T-PRIV-ME", "general").await;
    let unit = app.create_unit(&owner, "SECRET-UNIT-TITLE-FALCON").await;
    let lesson = app.create_lesson(&owner, unit, PRIVATE_LESSON).await;
    let (s, class) = app
        .post(
            "/api/classes",
            Some(&owner),
            json!({"name": PRIVATE_CLASS, "class_profile": ""}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{class}");
    let a = make_with(
        &app,
        &owner,
        "Private A",
        &passage(""),
        &["standard"],
        json!({"lesson_id": lesson, "class_id": class["id"], "request": PRIVATE_REQUEST}),
    )
    .await;
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{a}"),
            Some(&owner),
            json!({"brief": {"tasks": [], "warmup": [PRIVATE_SEED_TASK], "vocabulary": [],
                             "exit_ticket": []}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sqlx::query("UPDATE worksheets SET material = jsonb_set(material, '{source,note}', to_jsonb($2::text)) WHERE id = $1")
        .bind(a)
        .bind(PRIVATE_NOTE)
        .execute(&app.db)
        .await
        .unwrap();
    // A word she took off the sheet: restorable on hers, not on the copy.
    edit(&app, &owner, a, |c| {
        block_mut(c, "r1b1")["vocabulary_removed"] =
            json!([{"word": "idea", "paragraph_id": "p1"}]);
    })
    .await;
    share(&app, &owner, a, "anonymous", true).await;
    let copy = composed(&app, &me, &[(a, &["r1b1", "r1b2"])]).await;
    let st = state(&app, &me, copy).await;
    for b in st["content"]["blocks"].as_array().unwrap() {
        assert!(b.get("vocabulary_removed").is_none(), "{b}");
        assert!(b.get("scaffolds_removed").is_none(), "{b}");
    }
    let text = st.to_string();
    for needle in [
        PRIVATE_REQUEST,
        PRIVATE_NOTE,
        PRIVATE_LESSON,
        PRIVATE_CLASS,
        PRIVATE_SEED_TASK,
        "T-PRIV-O",
        "SECRET-UNIT",
    ] {
        assert!(!text.contains(needle), "{needle} leaked: {text:.300}");
    }
    assert_eq!(st["lesson"], Value::Null);
    assert_eq!(st["class_id"], Value::Null);
    assert_eq!(st["request"], "");
    assert_eq!(st["material"]["source"]["note"], "");
    assert_eq!(st["template"], Value::Null);
    let row: (
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Value,
        bool,
    ) = sqlx::query_as(
        "SELECT lesson_id, class_id, template_id, source_sop_version_id, brief,
                EXISTS (SELECT 1 FROM community_posts p WHERE p.worksheet_id = w.id)
           FROM worksheets w WHERE w.id = $1",
    )
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(
        (row.0, row.1, row.2, row.3, row.5),
        (None, None, None, None, false)
    );
    assert!(!row.4.to_string().contains(PRIVATE_SEED_TASK));
    // The source's owner learns of a count and nothing else.
    let (_, mine) = app.get("/api/community/mine", Some(&owner)).await;
    assert_eq!(mine["items"][0]["remixes"], 1);
    assert!(!mine.to_string().contains("T-PRIV-ME"));
    // An anonymous owner is not named on the composed worksheet's page.
    assert_eq!(st["composed_from"][0]["owner_name"], "一位老師");
    assert!(!st["composed_from"].to_string().contains("T-PRIV-O"));
    // The log has ids and counts.
    let log: Value =
        sqlx::query_scalar("SELECT payload FROM usage_logs WHERE event = 'community_compose'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(
        log,
        json!({
            "copy_id": copy, "sources": [a], "blocks": 2,
            "picks": [{"source_id": a, "block_ids": ["r1b1", "r1b2"]}],
            "origins": ["wall"], "mode": "as_is", "material_id": null, "paragraphs": null,
        })
    );
}

// ---------------------------------------------------------------- own sources, origins, 來源

/// A worksheet that was made but never generated.
async fn empty_sheet(app: &common::TestApp, t: &str) -> i64 {
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(t),
            json!({"material": {"title": "Empty", "text": passage("")}}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

async fn sources_row(app: &common::TestApp, copy: i64) -> Vec<(i64, Option<String>)> {
    sqlx::query_as(
        "SELECT source_id, origin FROM worksheet_compose_sources WHERE worksheet_id = $1
          ORDER BY position",
    )
    .bind(copy)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn her_own_unshared_worksheet_can_be_taken_from_with_her_notes() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-OWN-O", "general").await;
    let other = app.teacher("T-OWN-X", "general").await;
    let mine = make(&app, &owner, "Own private").await;
    let theirs = make(&app, &other, "Others private").await;
    edit(&app, &owner, mine, |c| {
        block_mut(c, "r1b1")["teacher_notes"] = json!(PRIVATE_TEACHER_NOTE);
    })
    .await;
    // Never shared: no post at all.
    let (s, v) = app
        .post(
            "/api/community/compose/availability",
            Some(&owner),
            json!({"worksheet_ids": [mine, theirs]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (&v["available"], &v["unavailable"]),
        (&json!([mine]), &json!([theirs]))
    );

    let copy = composed(&app, &owner, &[(mine, &["r1b1", "r1b2"])]).await;
    let st = state(&app, &owner, copy).await;
    assert_eq!(
        st["content"]["blocks"][0]["teacher_notes"],
        PRIVATE_TEACHER_NOTE
    );
    assert_eq!(
        sources_row(&app, copy).await,
        [(mine, Some("own".to_string()))]
    );
    // Not the owner's own business to count, and not on the page as 「改編自」.
    assert_eq!(st["composed_from"], json!([]));

    // Somebody else's unshared worksheet is still not there; nor does it say whose it is.
    let (s, v) = compose(
        &app,
        &owner,
        json!({"parts": parts(&[(theirs, &["r1b1"])])}),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    assert!(!v.to_string().contains("Others private"));
    // A worksheet without content, and a deleted one, cannot be taken from.
    let blank = empty_sheet(&app, &owner).await;
    let (s, v) = compose(&app, &owner, json!({"parts": parts(&[(blank, &["b1"])])})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert!(v.to_string().contains("還沒有內容"));
    let gone = make(&app, &owner, "Deleted own").await;
    let (s, _) = app
        .delete(&format!("/api/worksheets/{gone}"), Some(&owner))
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = compose(&app, &owner, json!({"parts": parts(&[(gone, &["r1b1"])])})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn each_source_records_where_it_came_from() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-ORI-O", "general").await;
    let me = app.teacher("T-ORI-ME", "general").await;
    let wall = make(&app, &owner, "On the wall").await;
    let saved = make(&app, &owner, "Saved one").await;
    let mine = make(&app, &me, "My own").await;
    share(&app, &owner, wall, "name", true).await;
    share(&app, &owner, saved, "name", true).await;
    let (s, _) = app
        .post(
            &format!("/api/community/worksheets/{saved}/save"),
            Some(&me),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let copy = composed(
        &app,
        &me,
        &[(wall, &["r1b1"]), (saved, &["r1b2"]), (mine, &["r1b1"])],
    )
    .await;
    assert_eq!(
        sources_row(&app, copy).await,
        [
            (wall, Some("wall".to_string())),
            (saved, Some("saved".to_string())),
            (mine, Some("own".to_string()))
        ]
    );
    let log: Value = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'community_compose' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(log["origins"], json!(["wall", "saved", "own"]));
    assert_eq!(
        log["picks"],
        json!([
            {"source_id": wall, "block_ids": ["r1b1"]},
            {"source_id": saved, "block_ids": ["r1b2"]},
            {"source_id": mine, "block_ids": ["r1b1"]},
        ])
    );
    assert_eq!(log["mode"], "as_is");
    // Ids, counts and labels only.
    for needle in ["On the wall", "Saved one", "My own", "T-ORI"] {
        assert!(!log.to_string().contains(needle), "{needle} in the log");
    }
    // Her own source does not count as a remix of anything, the other two do.
    let (_, mine_page) = app.get("/api/community/mine", Some(&owner)).await;
    let count = |id: i64| {
        mine_page["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["remixes"]
            .clone()
    };
    assert_eq!((count(wall), count(saved)), (json!(1), json!(1)));
}

#[tokio::test]
async fn every_block_says_where_it_came_from_while_the_source_is_still_there() {
    let app = test_app!();
    switch(&app, true).await;
    let coded = app.teacher("T-BS-C", "general").await;
    let anon = app.teacher("T-BS-A", "general").await;
    let me = app.teacher("T-BS-ME", "general").await;
    let a = make(&app, &coded, "Coded sheet").await;
    let b = make(&app, &anon, "Anonymous sheet").await;
    let m = make(&app, &me, "Mine sheet").await;
    share(&app, &coded, a, "name", true).await;
    share(&app, &anon, b, "anonymous", true).await;
    let copy = composed(
        &app,
        &me,
        &[(a, &["r1b1"]), (b, &["r1b1", "r1b2"]), (m, &["exit"])],
    )
    .await;
    let st = state(&app, &me, copy).await;
    // The named source links to its owner's card (#313); 「一位老師」 links nowhere.
    let card: String = sqlx::query_scalar(
        "SELECT cc.key FROM community_cards cc JOIN teachers t ON t.id = cc.teacher_id
          WHERE t.research_id = 'T-BS-C' AND cc.name_kind = 'name'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(
        st["block_sources"],
        json!([
            {"block_id": "b1", "id": a, "title": "Coded sheet", "owner_name": "T-BS-C",
             "owner_key": card, "is_mine": false},
            {"block_id": "b2", "id": b, "title": "Anonymous sheet", "owner_name": "一位老師",
             "is_mine": false},
            {"block_id": "b3", "id": b, "title": "Anonymous sheet", "owner_name": "一位老師",
             "is_mine": false},
            {"block_id": "b4", "id": m, "title": "Mine sheet", "is_mine": true},
        ])
    );
    assert!(!st["block_sources"].to_string().contains("T-BS-A"));

    // A block that is no longer in the worksheet loses its line.
    edit(&app, &me, copy, |c| {
        c["blocks"]
            .as_array_mut()
            .unwrap()
            .retain(|b| b["id"] != "b3");
    })
    .await;
    let ids = |st: &Value| -> Vec<String> {
        st["block_sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["block_id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids(&state(&app, &me, copy).await), ["b1", "b2", "b4"]);

    // Withdrawn, hidden by the PI or switched off: the other teacher's line goes, her own stays.
    unshare(&app, &coded, a).await;
    assert_eq!(ids(&state(&app, &me, copy).await), ["b2", "b4"]);
    hide(&app, b, true).await;
    assert_eq!(ids(&state(&app, &me, copy).await), ["b4"]);
    hide(&app, b, false).await;
    switch(&app, false).await;
    assert_eq!(ids(&state(&app, &me, copy).await), ["b4"]);
    switch(&app, true).await;
    assert_eq!(ids(&state(&app, &me, copy).await), ["b2", "b4"]);
    // Her own source, deleted: gone.
    let (s, _) = app.delete(&format!("/api/worksheets/{m}"), Some(&me)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ids(&state(&app, &me, copy).await), ["b2"]);
    // A worksheet that is not composed has none.
    assert_eq!(
        state(&app, &me, a_copy_free(&app, &me).await).await["block_sources"],
        json!([])
    );
}

async fn a_copy_free(app: &common::TestApp, t: &str) -> i64 {
    make(app, t, "Not composed").await
}

// ---------------------------------------------------------------- mode

async fn block_rows(
    app: &common::TestApp,
    copy: i64,
) -> Vec<(String, i32, i64, String, Option<String>)> {
    sqlx::query_as(
        "SELECT block_id, position, source_id, source_block_id, adapt
           FROM worksheet_compose_blocks WHERE worksheet_id = $1 ORDER BY position",
    )
    .bind(copy)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn as_is_composition_records_which_block_came_from_where() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-MODE-O", "general").await;
    let me = app.teacher("T-MODE-ME", "general").await;
    let a = make(&app, &owner, "Mode A").await;
    let b = make(&app, &owner, "Mode B").await;
    share(&app, &owner, a, "name", true).await;
    share(&app, &owner, b, "name", true).await;
    let copy = composed(&app, &me, &[(a, &["r1b2", "r1b1"]), (b, &["exit"])]).await;
    assert_eq!(
        block_rows(&app, copy).await,
        [
            ("b1".to_string(), 0, a, "r1b2".to_string(), None),
            ("b2".to_string(), 1, a, "r1b1".to_string(), None),
            ("b3".to_string(), 2, b, "exit".to_string(), None),
        ]
    );
    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(a, &["r1b1"])]), "mode": "as_is"}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["adapting"], false);
}

#[tokio::test]
async fn adapt_mode_takes_the_chosen_text_and_marks_every_block_pending() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-ADP-O", "general").await;
    let me = app.teacher("T-ADP-ME", "general").await;
    let a = make(&app, &owner, "Adapt A").await;
    share(&app, &owner, a, "name", true).await;
    edit(&app, &owner, a, |c| {
        block_mut(c, "r1b2")["vocabulary"] = json!([{"word": "idea", "paragraph_id": "p2"}]);
    })
    .await;
    let new_text = "SECRET-NEW-TEXT-KITE first paragraph.\n\nSecond paragraph of the new text.";
    let (s, m) = app
        .post(
            "/api/materials",
            Some(&me),
            json!({"kind": "text", "title": "New lesson text", "text": new_text}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{m}");
    let material_id = m["id"].as_i64().unwrap();

    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(a, &["r1b2", "r1b1"])]), "mode": "adapt",
               "material_id": material_id}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["adapting"], true);
    assert_eq!(
        borrowed(&app, &owner).await.len(),
        1,
        "adapt mode notifies too"
    );
    let copy = v["worksheet_id"].as_i64().unwrap();
    let st = state(&app, &me, copy).await;
    // The chosen text, not the source's.
    let text = st["material"]["paragraphs"].to_string();
    assert!(text.contains("SECRET-NEW-TEXT-KITE"));
    assert_eq!(st["material"]["paragraphs"].as_array().unwrap().len(), 2);
    assert_eq!(st["material"]["source"]["kind"], "library");
    for b in st["content"]["blocks"].as_array().unwrap() {
        assert_eq!(b["paragraph_ids"], json!([]), "the whole text");
        for v in b["vocabulary"].as_array().unwrap() {
            assert_eq!(v["paragraph_id"], Value::Null);
        }
    }
    // Linked to the library material like a worksheet made from it.
    let linked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM material_links
          WHERE material_id = $1 AND target_kind = 'worksheet' AND target_id = $2",
    )
    .bind(material_id)
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(linked, 1);
    let rows = block_rows(&app, copy).await;
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|r| r.4.as_deref() == Some("pending") || r.4.as_deref() == Some("started")));
    assert_eq!((rows[0].3.as_str(), rows[1].3.as_str()), ("r1b2", "r1b1"));
    // The event: ids, counts and labels, no text.
    let log: Value = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'community_compose' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(log["mode"], "adapt");
    assert_eq!(log["material_id"], material_id);
    assert_eq!(log["paragraphs"], 2);
    for needle in ["SECRET-NEW-TEXT", "New lesson text", "Adapt A"] {
        assert!(!log.to_string().contains(needle), "{needle} in the log");
    }
}

#[tokio::test]
async fn adapt_mode_takes_a_pasted_text_and_keeps_it_in_the_library() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-ADP2-O", "general").await;
    let me = app.teacher("T-ADP2-ME", "general").await;
    let a = make(&app, &owner, "Adapt pasted").await;
    share(&app, &owner, a, "name", true).await;
    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(a, &["r1b1"])]), "mode": "adapt",
               "material": {"title": "Pasted", "text": "One short paragraph.\n\nAnother one."}}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let copy = v["worksheet_id"].as_i64().unwrap();
    let st = state(&app, &me, copy).await;
    assert_eq!(st["material"]["source"]["kind"], "pasted");
    assert_eq!(st["material"]["paragraphs"].as_array().unwrap().len(), 2);
    let linked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM material_links WHERE target_kind = 'worksheet' AND target_id = $1",
    )
    .bind(copy)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(linked, 1);
}

#[tokio::test]
async fn the_mode_and_its_text_are_checked_before_anything_is_made() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-ADP3-O", "general").await;
    let me = app.teacher("T-ADP3-ME", "general").await;
    let other = app.teacher("T-ADP3-X", "general").await;
    let a = make(&app, &owner, "Mode check").await;
    share(&app, &owner, a, "name", true).await;
    let (s, hers) = app
        .post(
            "/api/materials",
            Some(&other),
            json!({"kind": "text", "title": "Hers", "text": "Not yours to use."}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{hers}");
    let before = count(&app, "SELECT count(*) FROM worksheets").await;
    for (body, what) in [
        (json!({"mode": "adapt"}), "no text"),
        (
            json!({"mode": "adapt", "material": {"text": "  "}}),
            "blank text",
        ),
        (
            json!({"mode": "adapt", "material_id": hers["id"]}),
            "somebody else's material",
        ),
        (
            json!({"mode": "adapt", "material_id": 999_999}),
            "no such material",
        ),
        (
            json!({"mode": "as_is", "material": {"text": "Some text."}}),
            "text, but as is",
        ),
        (json!({"mode": "later"}), "unknown mode"),
    ] {
        let mut body = body;
        body["parts"] = parts(&[(a, &["r1b1"])]);
        let (s, v) = compose(&app, &me, body).await;
        assert!(s.is_client_error(), "{what}: {s} {v}");
        if what == "no text" || what == "blank text" {
            assert!(
                v.to_string().contains("請先選一篇課文，或貼上課文。"),
                "{what}: {v}"
            );
        }
    }
    assert_eq!(count(&app, "SELECT count(*) FROM worksheets").await, before);
    assert_eq!(
        count(&app, "SELECT count(*) FROM worksheet_compose_blocks").await,
        0
    );
}

// ---------------------------------------------------------------- compose, then adapt

/// Polls the adaptation the way the edit page does until it has ended.
async fn adaptation_ended(app: &common::TestApp, t: &str, ws: i64) -> Value {
    for _ in 0..1500 {
        let (s, v) = app
            .get(&format!("/api/worksheets/{ws}/compose-adaptation"), Some(t))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        if v["finished"] == true {
            return v;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the adaptation did not end");
}

/// The whole path a teacher takes: pick blocks of two teachers' sheets, ask Manna to fit them to
/// her own text, and get every block rewritten and applied with no button pressed, while each
/// block still says where it came from and the composed version stays in the history.
#[tokio::test]
async fn composing_with_adapt_rewrites_every_block_for_the_new_text_and_applies_it() {
    let app = test_app!();
    switch(&app, true).await;
    let owner = app.teacher("T-E2E-O", "general").await;
    let me = app.teacher("T-E2E-ME", "general").await;
    let a = make(&app, &owner, "E2E A").await;
    let mine = make(&app, &me, "E2E mine").await;
    share(&app, &owner, a, "name", true).await;
    let (s, m) = app
        .post(
            "/api/materials",
            Some(&me),
            json!({"kind": "text", "title": "Her text", "text": passage("")}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{m}");

    let (s, v) = compose(
        &app,
        &me,
        json!({"parts": parts(&[(a, &["r1b2"]), (mine, &["r1b1"])]), "mode": "adapt",
               "material_id": m["id"]}),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["adapting"], true);
    let copy = v["worksheet_id"].as_i64().unwrap();
    let composed = state(&app, &me, copy).await;

    let done = adaptation_ended(&app, &me, copy).await;
    assert_eq!(
        (
            &done["status"],
            &done["total"],
            &done["adjusted"],
            &done["failed"],
            &done["skipped"]
        ),
        (&json!("done"), &json!(2), &json!(2), &json!(0), &json!(0)),
        "{done}"
    );
    let after = state(&app, &me, copy).await;
    for b in ["b1", "b2"] {
        let find = |st: &Value| {
            st["content"]["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == b)
                .cloned()
                .unwrap()
        };
        assert_ne!(
            find(&composed)["items"],
            find(&after)["items"],
            "{b} was not rewritten"
        );
    }
    // Where each block came from is still shown after the rewrite.
    let sources = after["block_sources"].as_array().unwrap();
    assert_eq!(sources.len(), 2, "{sources:?}");
    assert!(sources
        .iter()
        .any(|s| s["block_id"] == "b1" && s["id"] == a && s["is_mine"] == false));
    assert!(sources
        .iter()
        .any(|s| s["block_id"] == "b2" && s["id"] == mine && s["is_mine"] == true));
    // The composed version is kept: one version for composing, one per applied block.
    let versions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worksheet_versions WHERE worksheet_id = $1")
            .bind(copy)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(versions, 3);
    // Her own source is not counted as a remix; the other teacher's is.
    let (_, wall) = app.get("/api/community/worksheets", Some(&owner)).await;
    let item = wall["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == a)
        .cloned()
        .unwrap();
    assert_eq!(item["remixes"], 1, "{item}");
}
