//! Worksheet-template operations shared by the teacher's and the platform library routes.

use serde::Deserialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::catalog;
use crate::materials::store as material_store;
use crate::worksheet::template::extract;
use crate::worksheet::template::store::{self, TemplateRow, STATUS_FAILED};
use crate::AppState;

/// Tags sent either as a list or as one comma-separated string.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum TagsInput {
    List(Vec<String>),
    Text(String),
}

impl TagsInput {
    pub fn cleaned(&self) -> AppResult<Vec<String>> {
        match self {
            Self::List(list) => catalog::clean_tags(list),
            Self::Text(text) => catalog::split_tags(text),
        }
    }
}

/// Opens another extraction of a failed template (`POST …/retry`, also for the admin's platform
/// templates): 409 unless it is `failed`, 400 when its sample is gone. Returns the template
/// (now `extracting`) and the sample's text; the caller reads its answer, then
/// [`spawn_retry`]s.
pub async fn begin_retry(state: &AppState, row: &TemplateRow) -> AppResult<(TemplateRow, String)> {
    let db = &state.db;
    if row.status != STATUS_FAILED {
        return Err(AppError::Conflict(
            "只有讀取失敗的版型可以重試。".to_string(),
        ));
    }
    let Some(material_id) = row.source_material_id else {
        return Err(AppError::bad_request(
            "原本的學習單檔案已經刪除，無法重試；請重新上傳。",
        ));
    };
    // The template's owner reads its sample (a platform template's sample is a platform row).
    let material = extract::source(db, row.teacher_id, material_id).await?;
    let Some(row) = store::restart(db, row.id).await? else {
        return Err(AppError::Conflict(
            "只有讀取失敗的版型可以重試。".to_string(),
        ));
    };
    Ok((row, material.text))
}

/// Starts the extraction [`begin_retry`] opened and logs it.
pub async fn spawn_retry(
    state: &AppState,
    actor_id: i64,
    row: &TemplateRow,
    text: String,
) -> AppResult<()> {
    extract::start(state, row, text).await;
    log_usage(
        &state.db,
        actor_id,
        "worksheet_template_retried",
        json!({ "template_id": row.id, "run": row.extract_run }),
    )
    .await?;
    Ok(())
}

/// Hard delete of a template, and of its sample (the worksheet uploaded for it) when the sample
/// goes with it ([`store::SAMPLE_GOES_SQL`]): a teacher's own sample of her own template, or the
/// platform sample of a platform template, that no other template uses. The sample goes through
/// the material's real delete (docs/BLUEPRINT.md §13.3), in one transaction that first locks the
/// sample and the template:
///
/// 1. the sample's file (and preview) is removed first: when the store fails, nothing is deleted
///    and the 503 says so;
/// 2. the sample's rows ([`material_store::delete_rows`]: text, annotations, links, quotes,
///    `material_deletions`, `material_deleted`) and the template are deleted in the same commit,
///    so one never goes without the other. Should that commit fail after the file is gone, both
///    rows are still there and the same delete can simply be sent again.
pub async fn remove(state: &AppState, actor_id: i64, row: &TemplateRow) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let sample = store::lock_sample_going_with(&mut tx, row.id).await?;
    if let Some(sample) = &sample {
        material_store::remove_files(state, sample).await?;
        material_store::delete_rows(&mut tx, actor_id, sample).await?;
    }
    store::delete(&mut *tx, row.id).await?;
    log_usage(
        &mut *tx,
        actor_id,
        "worksheet_template_deleted",
        json!({ "template_id": row.id, "scope": row.scope,
                "deleted_sample_id": sample.map(|m| m.id) }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
