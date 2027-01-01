use crate::common;
use axum::http::StatusCode;
use serde_json::json;

#[tokio::test]
async fn scopes_expiry_ownership_and_archive() {
    let app = test_app!();
    let (token, t) = app.teacher_with_id("T-SCOPE", "general").await;
    let (other, u) = app.teacher_with_id("T-OTHER", "general").await;
    let pi = app.pi_token().await;
    let (status, _) = app
        .put(
            "/api/admin/memory-settings",
            Some(&pi),
            json!({"enabled":true,"class_memory":true}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut classes = vec![];
    for teacher in [t, t, u] {
        classes.push(sqlx::query_scalar::<_,i64>("INSERT INTO classes(teacher_id,name,school_track) VALUES($1,'甲班','general') RETURNING id").bind(teacher).fetch_one(&app.db).await.unwrap());
    }
    let c = classes[0];
    let path = format!("/api/classes/{c}/memory");
    let mut mats = vec![];
    for title in ["The Umbrella Stand", "Plastic Ocean", "New"] {
        mats.push(sqlx::query_scalar::<_,i64>("INSERT INTO materials(teacher_id,kind,origin,title,text_status) VALUES($1,'text','paste',$2,'ready') RETURNING id").bind(t).bind(title).fetch_one(&app.db).await.unwrap());
    }
    for (n, expected) in [
        (3, [3, 3, 3]),
        (4, [3, 4, 4]),
        (5, [5, 4, 5]),
        (6, [5, 4, 5]),
    ] {
        let id:i64=sqlx::query_scalar("INSERT INTO class_memory(teacher_id,class_id,material_id,setting,statement,occurred_at) VALUES($1,$2,$3,'options',$4,now()) RETURNING id").bind(t).bind(c).bind(mats[usize::from(n==4)]).bind(n.to_string()).fetch_one(&app.db).await.unwrap();
        if n == 6 {
            sqlx::query("UPDATE class_memory SET expires_at=now() WHERE id=$1")
                .bind(id)
                .execute(&app.db)
                .await
                .unwrap();
        }
        let body = json!({"action":"confirm","ids":[id]});
        assert!(!app
            .post(&path, Some(&other), body.clone())
            .await
            .0
            .is_success());
        let (s, b) = app.post(&path, Some(&token), body).await;
        assert_eq!(s.is_success(), n != 6, "{b}");
        for (&m, want) in mats.iter().zip(expected) {
            let result: Vec<String> =
                sqlx::query_scalar("SELECT statement FROM class_memory_candidates($1,$2,$3)")
                    .bind(t)
                    .bind(c)
                    .bind(m)
                    .fetch_all(&app.db)
                    .await
                    .unwrap();
            assert_eq!(result, vec![want.to_string()]);
        }
    }
    for (who, which) in [
        (u, Some(c)),
        (t, Some(classes[1])),
        (u, Some(classes[2])),
        (t, None),
    ] {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM class_memory_candidates($1,$2,NULL)")
                .bind(who)
                .bind(which)
                .fetch_one(&app.db)
                .await
                .unwrap();
        assert_eq!(count, 0);
    }
    assert_eq!(
        common::db::count(
            &app,
            "SELECT count(*) FROM class_memory WHERE confirmed_at IS NULL AND embedding IS NULL"
        )
        .await,
        1
    );
    let active: i64 = sqlx::query_scalar("SELECT id FROM class_memory_candidates($1,$2,$3)")
        .bind(t)
        .bind(c)
        .bind(mats[0])
        .fetch_one(&app.db)
        .await
        .unwrap();
    let (s, _) = app
        .post(
            &path,
            Some(&token),
            json!({"action":"edit","ids":[active],"statement":"活動選擇題採用七個選項"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let revised: i64 = sqlx::query_scalar("SELECT id FROM class_memory_candidates($1,$2,$3)")
        .bind(t)
        .bind(c)
        .bind(mats[0])
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_ne!(active, revised);
    let (s, _) = app
        .post(
            &path,
            Some(&token),
            json!({"action":"stop","ids":[revised]}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM class_memory_candidates($1,$2,$3)")
            .bind(t)
            .bind(c)
            .bind(mats[0])
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(remaining, 0);
    sqlx::query("UPDATE classes SET archived_at=now() WHERE id=$1")
        .bind(c)
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(
        common::db::count(&app, "SELECT count(*) FROM class_memory").await,
        0
    );
}
