//! Where a worksheet made by 「轉入學習單」 came from, so the editing page can keep the draft's
//! SIOP check beside it.

use serde::Serialize;
use sqlx::PgExecutor;

/// The draft review a worksheet was converted from (`docs/API.md`「初稿檢核留在學習單旁邊」).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DraftReviewRef {
    pub review_id: i64,
    /// The version whose blocks became the worksheet's blocks `b1…bn`.
    pub version_no: i32,
    pub title: String,
}

/// The review `worksheet_id` was converted from, when it is still the teacher's own.
pub async fn of_worksheet(
    db: impl PgExecutor<'_>,
    worksheet_id: i64,
    teacher_id: i64,
) -> sqlx::Result<Option<DraftReviewRef>> {
    sqlx::query_as(
        "SELECT r.id AS review_id, c.version_no, r.title
           FROM draft_review_conversions c
           JOIN draft_reviews r ON r.id = c.review_id
          WHERE c.worksheet_id = $1 AND r.teacher_id = $2
          ORDER BY c.id DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await
}
