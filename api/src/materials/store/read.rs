use super::*;

// ---------------------------------------------------------------- reading

pub const MSG_NOT_FOUND: &str = "找不到這份教材。";
pub const MSG_PLATFORM_READ_ONLY: &str =
    "這是 Manna 知識庫的教材，只有計畫主持人或知識庫管理員可以修改或刪除。";

/// SQL condition (on `materials`, unqualified, `$2` = the teacher) for the rows a teacher may
/// read: her own personal rows and every platform row.
pub const READABLE_SQL: &str = "(scope = 'platform' OR (scope = 'personal' AND teacher_id = $2))";

/// One of the teacher's own personal materials; anything else (another teacher's, a platform
/// row) is a 404 (no existence leak). For what only the owner may do: link it to a lesson, the
/// SOP, the per-teacher quota.
pub async fn owned(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND teacher_id = $2 AND scope = '{SCOPE_PERSONAL}'"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

/// A material the teacher may read and use: her own personal one or any platform one; another
/// teacher's personal material is a 404.
pub async fn readable(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND {READABLE_SQL}"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

/// [`readable`] for a request that names the material: a missing one is the 400 a teacher can
/// act on; a database error stays a 500.
pub async fn readable_or_400(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    match readable(db, id, teacher_id).await {
        Err(AppError::NotFound(_)) => Err(AppError::bad_request(MSG_MATERIAL_NOT_FOUND)),
        other => other,
    }
}

/// A readable material that is not being read by OCR and has text to work with (409 / 400).
pub async fn usable_text(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    let row = readable_or_400(db, id, teacher_id).await?;
    ocr::check_idle(&row)?;
    if !row.has_paragraphs() {
        return Err(AppError::bad_request(MSG_NO_TEXT));
    }
    Ok(row)
}

/// How many of `ids` are paragraphs of the material; 400 unless all of them are.
pub fn check_selection(row: &MaterialRow, ids: &[String]) -> AppResult<usize> {
    let known = row
        .paragraphs
        .0
        .iter()
        .filter(|p| ids.contains(&p.id))
        .count();
    if known != ids.len() {
        return Err(AppError::bad_request(MSG_BAD_SELECTION));
    }
    Ok(known)
}

/// A material the teacher may change or delete: her own personal one, or a platform one when
/// she holds ManageKnowledge (403 otherwise). Another teacher's personal material is a 404.
pub async fn writable(db: &PgPool, id: i64, teacher: &AuthTeacher) -> AppResult<MaterialRow> {
    let row = readable(db, id, teacher.id()).await?;
    if row.is_platform() && !teacher.can(Capability::ManageKnowledge) {
        return Err(AppError::Forbidden(MSG_PLATFORM_READ_ONLY.into()));
    }
    Ok(row)
}

/// The platform row `id` (any purpose), for the admin endpoints; anything else is a 404.
pub async fn platform(db: &PgPool, id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND scope = '{SCOPE_PLATFORM}'"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這份平台教材。"))
}

pub async fn by_id(db: &PgPool, id: i64) -> sqlx::Result<Option<MaterialRow>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM materials WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// What OCR read of a material, page by page with its layout labels (`ocr_pages`); `None` when
/// OCR never read it.
pub async fn ocr_pages(
    db: &PgPool,
    id: i64,
) -> sqlx::Result<Option<Json<Vec<ocr::html::OcrPage>>>> {
    Ok(
        sqlx::query_scalar("SELECT ocr_pages FROM materials WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await?
            .flatten(),
    )
}

/// The material's id while the teacher may read it (hers, or a platform one), locked against
/// deletion (`FOR KEY SHARE`) until the transaction ends; `None` otherwise.
pub async fn lock_readable_id<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    id: i64,
    teacher_id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM materials WHERE id = $1 AND (teacher_id = $2 OR scope = 'platform')
         FOR KEY SHARE",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(executor)
    .await
}

/// The viewer's lessons that use these materials (a platform material can be in many teachers'
/// lessons; each sees only her own).
async fn lesson_uses(
    db: &PgPool,
    material_ids: &[i64],
    viewer: i64,
) -> sqlx::Result<Vec<(i64, LessonUse)>> {
    #[derive(sqlx::FromRow)]
    struct Use {
        material_id: i64,
        lesson_id: i64,
        lesson_title: String,
        unit_title: String,
    }
    let rows: Vec<Use> = sqlx::query_as(
        "SELECT k.material_id, l.id AS lesson_id, l.title AS lesson_title, u.title AS unit_title
           FROM material_links k
           JOIN lessons l ON l.id = k.target_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id AND u.deleted_at IS NULL
          WHERE k.target_kind = 'lesson' AND k.material_id = ANY($1) AND u.teacher_id = $2
          ORDER BY l.id",
    )
    .bind(material_ids)
    .bind(viewer)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.material_id,
                LessonUse {
                    lesson_id: r.lesson_id,
                    lesson_title: r.lesson_title,
                    unit_title: r.unit_title,
                },
            )
        })
        .collect())
}

async fn counts(
    db: &PgPool,
    sql: &str,
    material_ids: &[i64],
    viewer: i64,
) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as(sql)
        .bind(material_ids)
        .bind(viewer)
        .fetch_all(db)
        .await
}

/// Stores `looks_like_worksheet` and `word_count` for rows written before they existed
/// (computed from their text, which a list reads for those rows only).
async fn fill_derived(db: &PgPool, rows: &[MaterialRow]) -> sqlx::Result<()> {
    let mut ids = Vec::new();
    let mut flags = Vec::new();
    let mut counts = Vec::new();
    for r in rows
        .iter()
        .filter(|r| r.looks_like_worksheet.is_none() || r.word_count.is_none())
    {
        ids.push(r.id);
        flags.push(r.looks_like_worksheet());
        counts.push(r.word_count.unwrap_or_else(|| words(&r.text)));
    }
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE materials m
            SET looks_like_worksheet = COALESCE(m.looks_like_worksheet, x.flag),
                word_count = COALESCE(m.word_count, x.words)
           FROM UNNEST($1::BIGINT[], $2::BOOLEAN[], $3::INT[]) AS x(id, flag, words)
          WHERE m.id = x.id AND (m.looks_like_worksheet IS NULL OR m.word_count IS NULL)",
    )
    .bind(&ids)
    .bind(&flags)
    .bind(&counts)
    .execute(db)
    .await?;
    Ok(())
}

/// The list entries as `viewer` sees them: lessons, worksheet and annotation counts are her own
/// (a platform material is used and annotated by many teachers, each privately).
async fn summaries(db: &PgPool, rows: &[MaterialRow], viewer: i64) -> sqlx::Result<Vec<Material>> {
    fill_derived(db, rows).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let uses = lesson_uses(db, &ids, viewer).await?;
    let worksheets = counts(
        db,
        "SELECT k.material_id, COUNT(*) FROM material_links k
           JOIN worksheets w ON w.id = k.target_id AND w.teacher_id = $2
          WHERE k.target_kind = 'worksheet' AND k.material_id = ANY($1) GROUP BY k.material_id",
        &ids,
        viewer,
    )
    .await?;
    let annotations = counts(
        db,
        "SELECT material_id, COUNT(*) FROM material_annotations
          WHERE material_id = ANY($1) AND teacher_id = $2 GROUP BY material_id",
        &ids,
        viewer,
    )
    .await?;
    let mut lessons: HashMap<i64, Vec<LessonUse>> = HashMap::new();
    for (m, u) in uses {
        lessons.entry(m).or_default().push(u);
    }
    let worksheets: HashMap<i64, i64> = worksheets.into_iter().collect();
    let annotations: HashMap<i64, i64> = annotations.into_iter().collect();
    Ok(rows
        .iter()
        .map(|row| {
            row.summary(
                lessons.remove(&row.id).unwrap_or_default(),
                worksheets.get(&row.id).copied().unwrap_or(0),
                annotations.get(&row.id).copied().unwrap_or(0),
            )
        })
        .collect())
}

/// The material with its text, as `viewer` sees it (her own lessons, worksheets and notes).
pub async fn detail(db: &PgPool, row: MaterialRow, viewer: i64) -> sqlx::Result<MaterialDetail> {
    let material = summaries(db, std::slice::from_ref(&row), viewer)
        .await?
        .pop()
        .expect("one row in, one summary out");
    Ok(MaterialDetail {
        material,
        text: row.text,
        paragraphs: row.paragraphs.0,
    })
}

/// The teacher's own (personal) materials, newest first. `purpose` keeps one purpose
/// (`material`: 我的教材, `worksheet_sample`: her samples); `None` keeps both. With `lesson_id`,
/// only those linked to that lesson. `orphaned` keeps only those no template uses: samples left
/// behind by templates deleted before a sample went with its template, and uploads that never
/// became a template.
pub async fn list(
    db: &PgPool,
    teacher_id: i64,
    lesson_id: Option<i64>,
    purpose: Option<&str>,
    orphaned: bool,
) -> sqlx::Result<Vec<Material>> {
    let rows: Vec<MaterialRow> = sqlx::query_as(&format!(
        "SELECT {} FROM materials m
          WHERE teacher_id = $1 AND scope = '{SCOPE_PERSONAL}'
            AND ($3::TEXT IS NULL OR purpose = $3)
            AND ($2::BIGINT IS NULL OR EXISTS (
                 SELECT 1 FROM material_links k
                  WHERE k.material_id = m.id AND k.target_kind = 'lesson' AND k.target_id = $2))
            AND (NOT $4 OR NOT EXISTS (
                 SELECT 1 FROM worksheet_templates t WHERE t.source_material_id = m.id))
          ORDER BY id DESC",
        list_cols()
    ))
    .bind(teacher_id)
    .bind(lesson_id)
    .bind(purpose)
    .bind(orphaned)
    .fetch_all(db)
    .await?;
    summaries(db, &rows, teacher_id).await
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Usage {
    pub used_bytes: i64,
    pub quota_bytes: i64,
    pub count: i64,
    pub max_count: i64,
}

/// The teacher's own (personal) materials against her quota. Platform rows she uploaded as an
/// admin do not count.
pub async fn usage(db: &PgPool, teacher_id: i64) -> sqlx::Result<Usage> {
    let (used, count): (i64, i64) = sqlx::query_as(&format!(
        "SELECT COALESCE(SUM(size_bytes) FILTER (WHERE storage_key IS NOT NULL), 0)::BIGINT,
                COUNT(*)
           FROM materials WHERE teacher_id = $1 AND scope = '{SCOPE_PERSONAL}'"
    ))
    .bind(teacher_id)
    .fetch_one(db)
    .await?;
    Ok(Usage {
        used_bytes: used,
        quota_bytes: TEACHER_QUOTA_BYTES as i64,
        count,
        max_count: TEACHER_MAX_MATERIALS,
    })
}

/// Bytes of all stored files of the platform library.
pub async fn platform_used_bytes(db: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM(size_bytes) FILTER (WHERE storage_key IS NOT NULL), 0)::BIGINT
           FROM materials WHERE scope = '{SCOPE_PLATFORM}'"
    ))
    .fetch_one(db)
    .await
}

pub(super) async fn check_count(db: &PgPool, teacher_id: i64) -> AppResult<Usage> {
    let usage = usage(db, teacher_id).await?;
    if usage.count >= TEACHER_MAX_MATERIALS {
        return Err(AppError::bad_request(format!(
            "教材庫最多 {TEACHER_MAX_MATERIALS} 份教材。請先刪除不再使用的教材。"
        )));
    }
    Ok(usage)
}
