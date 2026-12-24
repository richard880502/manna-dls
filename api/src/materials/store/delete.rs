use super::*;
pub(super) use crate::sop::DELETED_MATERIAL_MARK;
use crate::sop::{namespace_paragraph_refs, scrub_material_evidence, SopContent};

// ---------------------------------------------------------------- deleting

/// Replaces every non-empty string under an `evidence` key. Model outputs of the SOP analysis
/// quote the material verbatim there and nowhere else (an output cut off at `max_tokens` keeps
/// an excerpt that may, under [`crate::ai::RUNAWAY_EXCERPT_KEY`]).
pub fn scrub_evidence(value: &mut Value) -> bool {
    match value {
        Value::Object(map) => {
            let mut changed = false;
            for (key, v) in map.iter_mut() {
                if key == "evidence"
                    || key == "context_sentence"
                    || key == crate::ai::RUNAWAY_EXCERPT_KEY
                {
                    if let Value::String(s) = v {
                        if !s.trim().is_empty() && s != DELETED_MATERIAL_MARK {
                            *s = DELETED_MATERIAL_MARK.to_string();
                            changed = true;
                        }
                        continue;
                    }
                }
                changed |= scrub_evidence(v);
            }
            changed
        }
        Value::Array(list) => list.iter_mut().fold(false, |c, v| scrub_evidence(v) | c),
        _ => false,
    }
}

/// A stored job result names the material it read (「教材：<title>（3 段，120 字）」) next to
/// the quotes: both go.
fn scrub_job_result(result: &mut Value) -> bool {
    let mut changed = scrub_evidence(result);
    if let Some(items) = result.get_mut("context").and_then(Value::as_array_mut) {
        for item in items {
            if item["label"] == "教材" && item["preview"] != DELETED_MATERIAL_MARK {
                item["preview"] = Value::String(DELETED_MATERIAL_MARK.to_string());
                changed = true;
            }
        }
    }
    changed
}

#[derive(Debug, Serialize)]
pub struct Deleted {
    pub deleted: bool,
    /// How many annotations went with it.
    pub annotations: i64,
    /// Lessons whose SOP now shows 「教材已刪除」.
    pub lessons: Vec<i64>,
}

/// Deletes a material for good (docs/BLUEPRINT.md §13.3):
///
/// 1. the original object (and its preview image, unless another material holds the same file)
///    is removed from the store first ([`remove_files`]). If that fails nothing else happens and
///    the teacher is told, so a file can never be left behind unreachable;
/// 2. in one transaction ([`delete_rows`]): the row (with the extracted text and paragraphs), its
///    annotations and links; SOP versions that pointed at it keep `material_deleted`
///    (「教材已刪除」) and lose the verbatim quotes taken from it; the same quotes are removed from
///    the logged AI outputs and job results. The teacher's own analysis, objectives and tasks
///    stay;
/// 3. a row in `material_deletions` records that a material was deleted: no title, no text.
///
/// `row` is one the caller may delete ([`writable`]); `actor_id` is who deletes it (the owner,
/// or the admin deleting a platform row) and is logged.
pub async fn delete(state: &AppState, actor_id: i64, row: MaterialRow) -> AppResult<Deleted> {
    remove_files(state, &row).await?;
    let mut tx = state.db.begin().await?;
    let deleted = delete_rows(&mut tx, actor_id, &row)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_MATERIAL_NOT_FOUND))?;
    tx.commit().await?;
    Ok(deleted)
}

/// Step 1 of [`delete`]: removes the original object, its preview and its kept pages from the
/// store. On an error (503, said in Chinese) the caller deletes no rows. An object that is
/// already gone is not an error, so a delete whose rows failed after this step can simply be
/// tried again.
pub async fn remove_files(state: &AppState, row: &MaterialRow) -> AppResult<()> {
    let id = row.id;
    if let Some(key) = &row.storage_key {
        let Some(storage) = state.storage.as_ref() else {
            return Err(AppError::Unavailable(
                "這個環境目前沒有連上檔案儲存空間，無法刪除原檔，所以這份教材還沒有刪除。請聯絡計畫團隊。"
                    .into(),
            ));
        };
        // Its preview (知識庫) and kept pages (看原檔) first: a failure there also leaves
        // everything in place.
        super::thumbnail::forget(state, row).await?;
        super::pages::forget(state, row).await?;
        match storage.delete(key).await {
            Ok(()) => {}
            Err(e) => {
                tracing::error!(material_id = id, error = %e, "deleting a material object failed");
                return Err(AppError::Unavailable(
                    "原檔沒有刪除成功（儲存空間暫時無法使用），所以這份教材還沒有刪除。請稍後再試一次。".into(),
                ));
            }
        }
    }
    Ok(())
}

/// Steps 2 and 3 of [`delete`], in the caller's transaction and after [`remove_files`], so the
/// caller can delete more in the same transaction (a template together with its sample). `None`
/// when the row is already gone.
pub async fn delete_rows(
    tx: &mut Transaction<'_, Postgres>,
    actor_id: i64,
    row: &MaterialRow,
) -> AppResult<Option<Deleted>> {
    let id = row.id;
    // Lock the row: a concurrent SOP save must not link it again halfway through.
    let still_there: Option<i64> =
        sqlx::query_scalar("SELECT id FROM materials WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    if still_there.is_none() {
        return Ok(None);
    }

    // ---- SOP versions: tombstone, no quotes, references marked as belonging to the deleted one
    #[derive(sqlx::FromRow)]
    struct VersionRow {
        id: i64,
        lesson_id: i64,
        material_id: Option<i64>,
        content: Value,
    }
    let versions: Vec<VersionRow> = sqlx::query_as(
        "SELECT id, lesson_id, material_id, content FROM lesson_sop_versions
          WHERE material_id = $1
             OR lesson_id IN (SELECT lesson_id FROM lesson_sop_versions WHERE material_id = $1)
          ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    let mut lessons: Vec<i64> = Vec::new();
    for v in versions {
        if !lessons.contains(&v.lesson_id) {
            lessons.push(v.lesson_id);
        }
        let current = v.material_id == Some(id);
        let mut content: SopContent = serde_json::from_value(v.content).unwrap_or_default();
        let mut changed = scrub_material_evidence(&mut content, id, current);
        if current {
            let before = content.clone();
            namespace_paragraph_refs(&mut content, id);
            changed |= content != before;
        }
        if changed || current {
            sqlx::query(
                "UPDATE lesson_sop_versions
                    SET content = $2,
                        material_deleted = material_deleted OR $3,
                        material_id = CASE WHEN $3 THEN NULL ELSE material_id END,
                        material_paragraph_ids =
                            CASE WHEN $3 THEN NULL ELSE material_paragraph_ids END
                  WHERE id = $1",
            )
            .bind(v.id)
            .bind(serde_json::to_value(&content).map_err(anyhow::Error::from)?)
            .bind(current)
            .execute(&mut **tx)
            .await?;
        }
    }

    // ---- logged AI outputs and job results of those lessons: no verbatim quotes
    #[derive(sqlx::FromRow)]
    struct Logged {
        id: i64,
        body: Value,
    }
    let outputs: Vec<Logged> = sqlx::query_as(
        "SELECT id, output AS body FROM ai_interactions
          WHERE lesson_id = ANY($1) AND module IN ('sop_analysis', 'sop_paragraph_tasks', 'sop_warmup', 'sop_exit_ticket')
            AND output IS NOT NULL
            AND COALESCE(input_snapshot #>> '{sop,material_id}', $2) = $2",
    )
    .bind(&lessons)
    .bind(id.to_string())
    .fetch_all(&mut **tx)
    .await?;
    for mut o in outputs {
        if scrub_evidence(&mut o.body) {
            sqlx::query("UPDATE ai_interactions SET output = $2 WHERE id = $1")
                .bind(o.id)
                .bind(&o.body)
                .execute(&mut **tx)
                .await?;
        }
    }
    let results: Vec<Logged> = sqlx::query_as(
        "SELECT id, result AS body FROM lesson_sop_jobs
          WHERE lesson_id = ANY($1) AND result IS NOT NULL
            AND COALESCE(material_id, $2) = $2",
    )
    .bind(&lessons)
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    for mut r in results {
        if scrub_job_result(&mut r.body) {
            sqlx::query("UPDATE lesson_sop_jobs SET result = $2 WHERE id = $1")
                .bind(r.id)
                .bind(&r.body)
                .execute(&mut **tx)
                .await?;
        }
    }
    sqlx::query("UPDATE lesson_sop_jobs SET material_id = NULL WHERE material_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;

    // ---- the material itself; annotations and links go with it (ON DELETE CASCADE)
    let annotations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM material_annotations WHERE material_id = $1")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;
    sqlx::query("DELETE FROM materials WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO material_deletions (material_id, teacher_id, kind, size_bytes, had_file, annotations)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(row.teacher_id)
    .bind(&row.kind)
    .bind(row.size_bytes)
    .bind(row.storage_key.is_some())
    .bind(annotations as i32)
    .execute(&mut **tx)
    .await?;
    log_usage(
        &mut **tx,
        actor_id,
        "material_deleted",
        json!({ "material_id": id, "kind": row.kind, "lessons": lessons.len(),
                "scope": row.scope }),
    )
    .await?;
    Ok(Some(Deleted {
        deleted: true,
        annotations,
        lessons,
    }))
}
