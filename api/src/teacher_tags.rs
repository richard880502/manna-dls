//! 關於我: a teacher's own labels, at most [`MAX_TAGS`] at a time (docs/API.md「關於我標籤」).
//! Tags are shown only to their owner. Removing one is soft (`removed_at`), so the history of
//! the set stays as research data; the usage event `teacher_tags_changed` carries counts only,
//! never the label text.

use sqlx::PgPool;

use crate::audit;
use crate::error::{AppError, AppResult};

pub const MAX_TAGS: usize = 4;
pub const MAX_LABEL_CHARS: usize = 12;

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, PartialEq, Eq)]
pub struct Tag {
    pub id: i64,
    pub label: String,
}

pub async fn list(db: &PgPool, teacher_id: i64) -> sqlx::Result<Vec<Tag>> {
    sqlx::query_as(
        "SELECT id, label FROM teacher_tags
          WHERE teacher_id = $1 AND removed_at IS NULL ORDER BY position, id",
    )
    .bind(teacher_id)
    .fetch_all(db)
    .await
}

/// The labels as stored: trimmed, empty ones and repeats (ignoring case) dropped, order kept.
/// Fails with a Chinese message when a label is too long or more than [`MAX_TAGS`] remain.
pub fn clean(raw: &[String]) -> AppResult<Vec<String>> {
    let mut labels: Vec<String> = Vec::new();
    for label in raw {
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        if label.chars().count() > MAX_LABEL_CHARS {
            return Err(AppError::bad_request(format!(
                "標籤最多 {MAX_LABEL_CHARS} 個字。"
            )));
        }
        let lowered = label.to_lowercase();
        if labels.iter().any(|l| l.to_lowercase() == lowered) {
            continue;
        }
        labels.push(label.to_string());
    }
    if labels.len() > MAX_TAGS {
        return Err(AppError::bad_request(format!(
            "「關於我」最多 {MAX_TAGS} 個標籤，請先移除一個。"
        )));
    }
    Ok(labels)
}

/// Makes `raw` the teacher's set of tags: tags no longer listed are removed (soft), new ones
/// added, the rest keep their row and take their new position. Returns the active tags.
pub async fn replace(db: &PgPool, teacher_id: i64, raw: &[String]) -> AppResult<Vec<Tag>> {
    let labels = clean(raw)?;
    let mut tx = db.begin().await?;
    // Two requests at once must not both pass the limit: they take turns on the teacher's row.
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR UPDATE")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    let current: Vec<Tag> = sqlx::query_as(
        "SELECT id, label FROM teacher_tags
          WHERE teacher_id = $1 AND removed_at IS NULL ORDER BY position, id",
    )
    .bind(teacher_id)
    .fetch_all(&mut *tx)
    .await?;

    let mut removed = 0usize;
    for tag in &current {
        if !labels.contains(&tag.label) {
            sqlx::query("UPDATE teacher_tags SET removed_at = now() WHERE id = $1")
                .bind(tag.id)
                .execute(&mut *tx)
                .await?;
            removed += 1;
        }
    }
    let mut added = 0usize;
    for (position, label) in labels.iter().enumerate() {
        let position = position as i32;
        if current.iter().any(|t| &t.label == label) {
            sqlx::query(
                "UPDATE teacher_tags SET position = $3
                  WHERE teacher_id = $1 AND label = $2 AND removed_at IS NULL",
            )
            .bind(teacher_id)
            .bind(label)
            .bind(position)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(
                "INSERT INTO teacher_tags (teacher_id, label, position) VALUES ($1, $2, $3)",
            )
            .bind(teacher_id)
            .bind(label)
            .bind(position)
            .execute(&mut *tx)
            .await?;
            added += 1;
        }
    }
    if added + removed > 0 {
        audit::log_usage(
            &mut *tx,
            teacher_id,
            "teacher_tags_changed",
            serde_json::json!({ "count": labels.len(), "added": added, "removed": removed }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(list(db, teacher_id).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn clean_trims_drops_empties_and_repeats() {
        let got = clean(&s(&["  高二英文 ", "", "   ", "高二英文", "AI", "ai"])).unwrap();
        assert_eq!(got, s(&["高二英文", "AI"]));
    }

    #[test]
    fn clean_limits_length_and_count() {
        assert!(clean(&s(&["一二三四五六七八九十一二三"])).is_err());
        assert!(clean(&s(&["一二三四五六七八九十一二"])).is_ok());
        assert!(clean(&s(&["a", "b", "c", "d", "e"])).is_err());
        assert!(clean(&s(&["a", "b", "c", "d", "", "a"])).is_ok());
    }
}
