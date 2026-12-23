//! The platform's Word files read again when the reader changes (#643): papers uploaded before it
//! lost their underlined gaps, so a sentence quoted from them was not the paper's.

use std::sync::Arc;

use sqlx::types::Json;

use super::docx::READER_VERSION;
use super::store::words;
use super::{detect, extract, file_type_for_name};
use crate::lesson_text::{assign_paragraph_ids_by, Paragraph};
use crate::storage::Storage;
use crate::AppState;

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    storage_key: String,
    text: String,
    paragraphs: Json<Vec<Paragraph>>,
    paragraph_seq: i32,
    revision: i32,
}

/// What a paragraph says apart from what the new reader adds to it, so it keeps its id:
/// teachers' worksheets point at the paragraphs they use.
fn without_gaps(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '\u{F020}' | '→' | '←' | '↑' | '↓'))
        .collect()
}

/// Reads each platform Word file an older reader read, one at a time. Returns how many. A file
/// storage cannot give is left for the next start.
pub async fn platform_word_files(state: &AppState) -> sqlx::Result<usize> {
    let Some(storage) = state.storage.clone() else {
        return Ok(0);
    };
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM materials
          WHERE scope = 'platform' AND ext = 'docx' AND storage_key IS NOT NULL
            AND reader_version < $1
          ORDER BY id",
    )
    .bind(READER_VERSION)
    .fetch_all(&state.db)
    .await?;
    let mut read = 0;
    for id in ids {
        read += usize::from(read_again(state, &storage, id).await?);
    }
    Ok(read)
}

async fn read_again(state: &AppState, storage: &Arc<dyn Storage>, id: i64) -> sqlx::Result<bool> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT id, storage_key, text, paragraphs, paragraph_seq, revision FROM materials
          WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let data = match storage.read_all(&row.storage_key).await {
        Ok(data) => data,
        Err(e) => {
            tracing::warn!(material_id = id, error = %e, "could not read a Word file again");
            return Ok(false);
        }
    };
    let file_type = file_type_for_name("a.docx");
    let extracted = tokio::task::spawn_blocking(move || {
        file_type.map(|file_type| extract::extract(file_type, &data))
    })
    .await;
    let Some(extracted) = extracted
        .ok()
        .flatten()
        .filter(|e| !e.text().trim().is_empty())
    else {
        tracing::warn!(material_id = id, "no text on reading a Word file again");
        sqlx::query("UPDATE materials SET reader_version = $2 WHERE id = $1")
            .bind(id)
            .bind(READER_VERSION)
            .execute(&state.db)
            .await?;
        return Ok(false);
    };
    save(state, &row, &extracted).await
}

/// The new text in place of the old; nobody edited the file, so `updated_at` stays.
async fn save(state: &AppState, row: &Row, extracted: &extract::Extracted) -> sqlx::Result<bool> {
    let text = extracted.text();
    let (mut paragraphs, seq) = assign_paragraph_ids_by(
        &row.paragraphs.0,
        row.paragraph_seq,
        extracted.blocks.iter().map(|b| b.text.clone()).collect(),
        without_gaps,
    );
    for p in &mut paragraphs {
        if let Some(old) = row.paragraphs.0.iter().find(|old| old.id == p.id) {
            p.page = old.page;
            p.group = old.group.clone();
            p.front = old.front;
        }
    }
    let done = sqlx::query(
        "UPDATE materials
            SET text = $3, paragraphs = $4, paragraph_seq = $5, word_count = $6,
                looks_like_worksheet = $7, text_truncated = $8, text_status = $9,
                reader_version = $10, revision = revision + $11
          WHERE id = $1 AND revision = $2",
    )
    .bind(row.id)
    .bind(row.revision)
    .bind(&text)
    .bind(Json(&paragraphs))
    .bind(seq)
    .bind(words(&text))
    .bind(detect::looks_like_worksheet(&text))
    .bind(extracted.truncated)
    .bind(extracted.status.as_str())
    .bind(READER_VERSION)
    .bind(i32::from(text != row.text))
    .execute(&state.db)
    .await?;
    Ok(done.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lesson_text::assign_paragraph_ids;

    #[test]
    fn a_paragraph_that_gained_its_gaps_keeps_its_id() {
        let old: Vec<String> = ["using chalks to draw", "ˉ", "idea that 11 spread", "ˉ"]
            .map(String::from)
            .to_vec();
        let (before, seq) = assign_paragraph_ids(&[], 0, old);
        let new = [
            "using ______ chalks to draw",
            "ˉ",
            "______",
            "idea that __11__ spread",
            "ˉ",
        ]
        .map(String::from)
        .to_vec();
        let (after, seq) = assign_paragraph_ids_by(&before, seq, new, without_gaps);
        let ids: Vec<&str> = after.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["p1", "p2", "p5", "p3", "p4"]);
        assert_eq!(seq, 5);
    }
}
