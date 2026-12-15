use super::*;

// ---------------------------------------------------------------- changing

/// New text for a pasted material, in place: paragraphs are split again, unchanged ones keep
/// their ids, and the revision goes up. The previous text is not kept anywhere.
pub async fn replace_text(
    tx: &mut Transaction<'_, Postgres>,
    row: &MaterialRow,
    text: &str,
) -> sqlx::Result<MaterialRow> {
    let (paragraphs, seq) =
        assign_paragraph_ids(&row.paragraphs.0, row.paragraph_seq, split_paragraphs(text));
    sqlx::query_as(&format!(
        "UPDATE materials
            SET text = $2, paragraphs = $3, paragraph_seq = $4, revision = revision + 1,
                size_bytes = $5, sha256 = $6, text_status = $7, looks_like_worksheet = $8,
                word_count = $9, updated_at = now()
          WHERE id = $1
          RETURNING {COLS}"
    ))
    .bind(row.id)
    .bind(text)
    .bind(Json(&paragraphs))
    .bind(seq)
    .bind(text.len() as i64)
    .bind(sha256_hex(text))
    .bind(if paragraphs.is_empty() {
        TextStatus::NoText.as_str()
    } else {
        TextStatus::Ready.as_str()
    })
    .bind(detect::looks_like_worksheet(text))
    .bind(words(text))
    .fetch_one(&mut **tx)
    .await
}

pub async fn set_meta(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    title: &str,
    source_note: &str,
) -> sqlx::Result<MaterialRow> {
    sqlx::query_as(&format!(
        "UPDATE materials SET title = $2, source_note = $3, updated_at = now()
          WHERE id = $1 RETURNING {COLS}"
    ))
    .bind(id)
    .bind(title)
    .bind(source_note)
    .fetch_one(&mut **tx)
    .await
}

/// The admin's catalogue fields of a platform row (already validated).
pub async fn set_catalog(
    db: &PgPool,
    id: i64,
    title: &str,
    category: &str,
    tags: &[String],
) -> sqlx::Result<MaterialRow> {
    sqlx::query_as(&format!(
        "UPDATE materials
            SET title = $2, category = $3, tags = $4,
                updated_at = CASE WHEN (title, category, tags) IS DISTINCT FROM ($2, $3, $4)
                                  THEN now() ELSE updated_at END
          WHERE id = $1 RETURNING {COLS}"
    ))
    .bind(id)
    .bind(title)
    .bind(category)
    .bind(tags)
    .fetch_one(db)
    .await
}

/// A personal material a template was made from is a worksheet sample from now on: it leaves
/// 我的教材 for 我的範本 (docs/API.md「Phase 2.9」). Platform rows are not touched.
pub async fn mark_sample<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE materials SET purpose = '{}' WHERE id = $1 AND scope = '{SCOPE_PERSONAL}'",
        super::catalog::PURPOSE_SAMPLE
    ))
    .bind(material_id)
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, Default)]
pub struct Patch {
    pub title: Option<String>,
    pub source_note: Option<String>,
    /// Pasted text, and the text a teacher pastes for a link (#583: a link only keeps its
    /// address, so to make a worksheet from it she pastes the text into the same material).
    pub text: Option<String>,
    /// Link materials only.
    pub url: Option<String>,
}

/// Changes a material the caller has checked she may write ([`writable`]).
pub async fn update(db: &PgPool, row: MaterialRow, patch: Patch) -> AppResult<MaterialRow> {
    let mut row = row;
    let id = row.id;
    let title = patch.title.unwrap_or_else(|| row.title.clone());
    let source_note = patch.source_note.unwrap_or_else(|| row.source_note.clone());
    check_meta(&title, &source_note)?;
    let mut tx = db.begin().await?;
    if title != row.title || source_note != row.source_note {
        row = set_meta(&mut tx, id, &title, &source_note).await?;
    }
    if let Some(text) = patch.text {
        if row.origin != "paste" && row.origin != "url" {
            return Err(AppError::bad_request(
                "上傳的檔案不能改文字；請刪除後重新上傳，或另外貼上文字。",
            ));
        }
        check_pasted(&text)?;
        if text.trim().is_empty() {
            return Err(AppError::bad_request(
                "教材文字不能是空的。不需要這份教材時請刪除它。",
            ));
        }
        if text != row.text {
            row = replace_text(&mut tx, &row, &text).await?;
        }
    }
    if let Some(url) = patch.url {
        if row.origin != "url" {
            return Err(AppError::bad_request("只有網址教材可以改網址。"));
        }
        if !super::valid_link(&url) {
            return Err(AppError::bad_request(
                "網址需以 http:// 或 https:// 開頭，且不能有空白。",
            ));
        }
        row = sqlx::query_as(&format!(
            "UPDATE materials SET url = $2, updated_at = now() WHERE id = $1 RETURNING {COLS}"
        ))
        .bind(id)
        .bind(&url)
        .fetch_one(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(row)
}
