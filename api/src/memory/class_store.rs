//! Only server-derived worksheet structure may produce a candidate.
use crate::{
    error::{AppError, AppResult},
    memory::statement,
    settings, AppState,
};

use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};
type Tx<'a> = Transaction<'a, Postgres>;

fn structure(doc: &Value) -> std::collections::BTreeMap<String, String> {
    let mut result = std::collections::BTreeMap::new();
    let blocks = doc["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["enabled"] == true)
        .collect::<Vec<_>>();
    if blocks.is_empty() {
        return result;
    }
    result.insert(
        "blocks".into(),
        format!("學習單採用 {} 個區塊", blocks.len()),
    );
    for (kind, label) in [
        ("warmup", "暖身"),
        ("activity", "活動"),
        ("exit_ticket", "離場卡"),
    ] {
        let group = blocks
            .iter()
            .filter(|b| b["kind"] == kind)
            .collect::<Vec<_>>();
        let items = group
            .iter()
            .flat_map(|b| b["items"].as_array().into_iter().flatten())
            .collect::<Vec<_>>();
        result.insert(
            kind.into(),
            if group.is_empty() {
                format!("學習單不設{label}區塊")
            } else {
                format!("{label}區塊共 {} 題", items.len())
            },
        );
        let counts = items
            .iter()
            .filter_map(|i| i["options"].as_array().map(Vec::len))
            .filter(|n| *n >= 2)
            .collect::<std::collections::BTreeSet<_>>();
        if counts.len() == 1 {
            result.insert(
                format!("{kind}_options"),
                format!("{label}選擇題每題採用 {} 個選項", counts.first().unwrap()),
            );
        }
    }
    result
}
async fn lock(tx: &mut Tx<'_>, t: i64, c: i64) -> AppResult<()> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM classes WHERE id=$1 AND teacher_id=$2 AND archived_at IS NULL FOR UPDATE",
    )
    .bind(c)
    .bind(t)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::not_found("找不到班級"))?;
    Ok(())
}
async fn enabled(state: &AppState) -> AppResult<bool> {
    Ok(settings::teacher_memory_enabled(&state.db).await?
        && settings::flag(&state.db, "class_memory", false).await?)
}
/// With the switch off nothing is offered, but what is stored can still be seen and removed.
pub async fn list(state: AppState, t: i64, c: i64) -> AppResult<Value> {
    let enabled = enabled(&state).await?;
    let rows=sqlx::query_scalar::<_,Value>("SELECT jsonb_build_object('id',a.id,'statement',a.statement,'title',m.title,'pending',a.confirmed_at IS NULL)
 FROM class_memory a JOIN materials m ON m.id=a.material_id AND m.teacher_id=$1
 JOIN classes k ON k.id=a.class_id AND k.teacher_id=$1 AND k.archived_at IS NULL
 WHERE a.teacher_id=$1 AND a.class_id=$2 AND a.stopped_at IS NULL AND
 (($3 AND a.confirmed_at IS NULL AND a.expires_at>clock_timestamp()) OR EXISTS(SELECT FROM class_memory_scope s WHERE s.memory_id=a.id AND s.invalid_at IS NULL))
 ORDER BY a.id DESC").bind(t).bind(c).bind(enabled).fetch_all(&state.db).await?;
    Ok(json!({"enabled":enabled,"memories":rows}))
}
/// Capture structure at the next preparation, independently of generation.
pub(crate) async fn prepare(state: &AppState, t: i64, c: i64) -> AppResult<()> {
    if enabled(state).await? {
        let mut tx = state.db.begin().await?;
        lock(&mut tx, t, c).await?;
        suggest(&mut tx, t, c, false).await?;
        tx.commit().await?;
    }
    Ok(())
}
/// `renew` offers an expired suggestion again: only when the teacher asks for it.
async fn suggest(tx: &mut Tx<'_>, t: i64, c: i64, renew: bool) -> AppResult<()> {
    let source:Option<(i64,i64,Value,Value)>=sqlx::query_as("SELECT v.id,m.id,g.content,v.content FROM worksheets w
 JOIN materials m ON m.id::text=w.material#>>'{source,material_id}' AND m.teacher_id=$1
 JOIN LATERAL (SELECT id,content FROM worksheet_versions WHERE worksheet_id=w.id ORDER BY version_no DESC LIMIT 1) v ON true
 JOIN LATERAL (SELECT content FROM worksheet_versions WHERE worksheet_id=w.id AND cause='generate' ORDER BY version_no DESC LIMIT 1) g ON true
 WHERE w.teacher_id=$1 AND w.class_id=$2 AND w.deleted_at IS NULL ORDER BY v.id DESC LIMIT 1").bind(t).bind(c).fetch_optional(&mut **tx).await?;
    if let Some((v, m, initial, current)) = source {
        let before = structure(&initial);
        for (key, value) in structure(&current) {
            if before.get(&key) == Some(&value) && value.contains("不設") {
                continue;
            }
            let value = match before.get(&key) {
                Some(old) if old != &value => format!("原本{old}，現在{value}"),
                _ => value,
            };
            let Ok(sentence) = statement::check(&value) else {
                continue;
            };
            sqlx::query("INSERT INTO class_memory(teacher_id,class_id,material_id,version_id,setting,statement,occurred_at)
 SELECT $1,$2,$3,id,$5,$6,created_at FROM worksheet_versions WHERE id=$4
 AND NOT EXISTS(SELECT FROM class_memory_dismissed WHERE teacher_id=$1 AND class_id=$2 AND version_id=$4 AND setting=$5)
 ON CONFLICT (teacher_id,class_id,version_id,setting) DO UPDATE SET expires_at=clock_timestamp()+interval '15 minutes'
 WHERE $7 AND class_memory.confirmed_at IS NULL AND class_memory.stopped_at IS NULL AND class_memory.expires_at<=clock_timestamp()").bind(t).bind(c).bind(m).bind(v).bind(key).bind(sentence).bind(renew).execute(&mut **tx).await?;
        }
    }
    Ok(())
}
async fn activate(tx: &mut Tx<'_>, t: i64, c: i64, id: i64, m: i64, key: &str) -> AppResult<()> {
    for scope in [Some(m), None] {
        let old:Option<i64>=sqlx::query_scalar("UPDATE class_memory_scope SET invalid_at=clock_timestamp() WHERE teacher_id=$1 AND class_id=$2 AND setting=$3 AND material_id IS NOT DISTINCT FROM $4 AND invalid_at IS NULL RETURNING id").bind(t).bind(c).bind(key).bind(scope).fetch_optional(&mut **tx).await?;
        let new:i64=sqlx::query_scalar("INSERT INTO class_memory_scope(memory_id,teacher_id,class_id,setting,material_id) VALUES($1,$2,$3,$4,$5) RETURNING id").bind(id).bind(t).bind(c).bind(key).bind(scope).fetch_one(&mut **tx).await?;
        if let Some(old) = old {
            sqlx::query("UPDATE class_memory_scope SET replaced_by=$1 WHERE id=$2")
                .bind(new)
                .bind(old)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    action: String,
    #[serde(default)]
    ids: Vec<i64>,
    statement: Option<String>,
}
pub async fn change(state: AppState, t: i64, c: i64, req: Change) -> AppResult<Value> {
    let invalid = || AppError::bad_request("記憶已過期或無法操作");
    let removing = matches!(req.action.as_str(), "stop" | "delete");
    if req.ids.len() > 50 || !(removing || enabled(&state).await?) {
        return Err(invalid());
    }
    let mut tx = state.db.begin().await?;
    lock(&mut tx, t, c).await?;
    let mut confirmed = vec![];
    if req.action == "suggest" && req.ids.is_empty() {
        suggest(&mut tx, t, c, true).await?;
    } else if req.ids.is_empty() {
        return Err(invalid());
    }
    for &id in &req.ids {
        let (m,key,text,pending):(i64,String,String,bool)=sqlx::query_as("SELECT material_id,setting,statement,confirmed_at IS NULL FROM class_memory WHERE id=$1 AND teacher_id=$2 AND class_id=$3 AND stopped_at IS NULL AND ((confirmed_at IS NULL AND expires_at>clock_timestamp()) OR EXISTS(SELECT FROM class_memory_scope WHERE memory_id=$1 AND invalid_at IS NULL)) FOR UPDATE").bind(id).bind(t).bind(c).fetch_optional(&mut *tx).await?.ok_or_else(invalid)?;
        match req.action.as_str() {
            "confirm" if pending => {
                sqlx::query("UPDATE class_memory SET confirmed_at=clock_timestamp() WHERE id=$1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                activate(&mut tx, t, c, id, m, &key).await?;
                confirmed.push((id, text));
            }
            "edit" if !pending && req.ids.len() == 1 => {
                let value = statement::check(req.statement.as_deref().unwrap_or_default())
                    .map_err(|_| AppError::bad_request("請輸入不含個資的單句"))?;
                let next:i64=sqlx::query_scalar("INSERT INTO class_memory(teacher_id,class_id,material_id,setting,statement,occurred_at,confirmed_at) VALUES($1,$2,$3,$4,$5,clock_timestamp(),clock_timestamp()) RETURNING id").bind(t).bind(c).bind(m).bind(&key).bind(&value).fetch_one(&mut *tx).await?;
                // New wording is not a new decision: what was excluded stays excluded.
                sqlx::query("INSERT INTO class_memory_skip(memory_id,target) SELECT $1,target FROM class_memory_skip WHERE memory_id=$2").bind(next).bind(id).execute(&mut *tx).await?;
                activate(&mut tx, t, c, next, m, &key).await?;
                confirmed.push((next, value));
            }
            "stop" => {
                sqlx::query("UPDATE class_memory SET stopped_at=clock_timestamp(),embedding=NULL,model=NULL WHERE id=$1").bind(id).execute(&mut *tx).await?;
                sqlx::query("UPDATE class_memory_scope SET invalid_at=clock_timestamp() WHERE memory_id=$1 AND invalid_at IS NULL").bind(id).execute(&mut *tx).await?;
            }
            "delete" => {
                sqlx::query("INSERT INTO class_memory_dismissed(teacher_id,class_id,version_id,setting) SELECT teacher_id,class_id,version_id,setting FROM class_memory WHERE id=$1 AND version_id IS NOT NULL ON CONFLICT DO NOTHING").bind(id).execute(&mut *tx).await?;
                sqlx::query("DELETE FROM class_memory WHERE id=$1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            _ => return Err(invalid()),
        }
    }
    sqlx::query(
        "INSERT INTO class_memory_events(teacher_id,class_id,action,details) VALUES($1,$2,$3,$4)",
    )
    .bind(t)
    .bind(c)
    .bind(req.action)
    .bind(json!({"ids":req.ids,"confirmed":confirmed.iter().map(|x|x.0).collect::<Vec<_>>()}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if state.embedder.enabled() && !confirmed.is_empty() {
        tokio::spawn(async move {
            let texts = confirmed.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
            if let Ok(vectors) = state.embedder.embed_documents(&texts).await {
                for ((id, _), v) in confirmed.into_iter().zip(vectors) {
                    let _=sqlx::query("UPDATE class_memory SET embedding=$2::vector,model=$3 WHERE id=$1 AND stopped_at IS NULL AND confirmed_at IS NOT NULL").bind(id).bind(crate::embedding::vector_literal(&v)).bind(state.embedder.model()).execute(&state.db).await;
                }
            }
        });
    }
    Ok(json!({"ok":true}))
}

#[test]
fn only_structural_fields() {
    let doc = json!({"blocks":[{"kind":"activity","enabled":true,"title":"私人","items":[{"prompt":"私人","options":["甲","乙","丙"]}]}]});
    let values = structure(&doc);
    assert_eq!(values["activity_options"], "活動選擇題每題採用 3 個選項");
    assert!(!format!("{values:?}").contains("私人"));
}

pub async fn sources(state: AppState, t: i64, c: i64, target: String) -> AppResult<Value> {
    if !crate::memory::class_prep::enabled(&state).await? {
        return Ok(json!([]));
    }
    let scopes = crate::memory::class_prep::skip_scopes(&state.db, t, &target).await?;
    let rows=sqlx::query_scalar::<_,Value>("WITH latest AS (SELECT details FROM class_memory_events WHERE teacher_id=$1 AND class_id=$2 AND action='retrieve' AND details->>'target'=$3 ORDER BY id DESC LIMIT 1)
 SELECT jsonb_build_object('id',a.id,'statement',a.statement,'title',m.title,'skip',EXISTS(SELECT FROM class_memory_skip x WHERE x.memory_id=a.id AND x.target=ANY($4)))
 FROM latest l JOIN class_memory a ON l.details->'used' @> jsonb_build_array(a.id)
 JOIN materials m ON m.id=a.material_id AND m.teacher_id=$1
 WHERE a.teacher_id=$1 AND a.class_id=$2 AND a.stopped_at IS NULL AND a.confirmed_at IS NOT NULL").bind(t).bind(c).bind(target).bind(scopes).fetch_all(&state.db).await?;
    Ok(json!(rows))
}
#[derive(Deserialize)]
pub struct Exclusion {
    id: i64,
}
pub async fn skip(
    state: AppState,
    t: i64,
    c: i64,
    target: String,
    req: Exclusion,
) -> AppResult<Value> {
    if !crate::memory::class_prep::enabled(&state).await? {
        return Err(AppError::not_found("未啟用"));
    }
    let scopes = crate::memory::class_prep::skip_scopes(&state.db, t, &target).await?;
    // Pressing it again is not an error: the exclusion is simply still there. The sources list
    // shows what was used then, so it may offer a wording edited since: the exclusion follows
    // the edits to the current one. An edit has no worksheet version, and takes over its own
    // material's scope; a newly confirmed record is a new decision and is not followed.
    let result=sqlx::query("WITH RECURSIVE wording(id) AS (
 SELECT a.id FROM class_memory a WHERE a.teacher_id=$1 AND a.class_id=$2 AND a.id=$4 AND a.stopped_at IS NULL
 AND EXISTS(SELECT FROM class_memory_events WHERE teacher_id=$1 AND class_id=$2 AND action='retrieve' AND details->>'target'=$3 AND details->'used' @> jsonb_build_array(a.id))
 UNION
 SELECT n.id FROM wording w JOIN class_memory_scope s ON s.memory_id=w.id AND s.material_id IS NOT NULL
 JOIN class_memory_scope r ON r.id=s.replaced_by JOIN class_memory n ON n.id=r.memory_id AND n.version_id IS NULL)
 INSERT INTO class_memory_skip(memory_id,target) SELECT w.id,x FROM wording w,unnest($5::text[]) x
 ON CONFLICT (memory_id,target) DO UPDATE SET target=excluded.target").bind(t).bind(c).bind(target).bind(req.id).bind(scopes).execute(&state.db).await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("找不到來源"));
    }
    Ok(json!({"ok":true}))
}
