use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as DbJson;
use sqlx::PgExecutor;

use crate::audit::{events, log_usage};
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::materials::ocr::html::OcrPage;
use crate::materials::store as materials;
use crate::materials::PastedMaterial;
use crate::prep::draft_review;
use crate::prep::draft_review::blocks::Piece;
use crate::prep::draft_review::check::{DraftBlock, Judgement, MAX_DRAFT_CHARS};
use crate::prep::draft_review::ocr::DraftRead;
use crate::prep::draft_review::upload::draft_chars;
use crate::prep::selfcheck::{self, Rating};
use crate::queue::handlers::{KIND_DRAFT_REVIEW_CHECK, REF_DRAFT_REVIEW_CHECK};
use crate::teaching_context::owned_unit;
use crate::worksheet::{self, Block, Brief, Content, Material, Origin};
use crate::AppState;

#[derive(sqlx::FromRow)]
struct Review {
    id: i64,
    unit_id: Option<i64>,
    source_material_id: Option<i64>,
    title: String,
    passage: DbJson<Material>,
    passage_seq: i32,
    read_note: Option<String>,
}

async fn owned(db: impl PgExecutor<'_>, id: i64, teacher_id: i64, lock: bool) -> AppResult<Review> {
    let query = if lock {
        "SELECT id, unit_id, source_material_id, title, passage, passage_seq, read_note
           FROM draft_reviews WHERE id = $1 AND teacher_id = $2 FOR UPDATE"
    } else {
        "SELECT id, unit_id, source_material_id, title, passage, passage_seq, read_note
           FROM draft_reviews WHERE id = $1 AND teacher_id = $2"
    };
    sqlx::query_as(query)
        .bind(id)
        .bind(teacher_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這份初稿。"))
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct ReviewSummary {
    id: i64,
    title: String,
    created_at: DateTime<Utc>,
    /// The newest worksheet (any version) this review was converted into and that still exists.
    worksheet_id: Option<i64>,
}

pub(super) async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<ReviewSummary>>> {
    Ok(Json(
        sqlx::query_as(
            "SELECT r.id, r.title, r.created_at,
                    (SELECT w.id FROM draft_review_conversions c
                       JOIN worksheets w ON w.id = c.worksheet_id
                      WHERE c.review_id = r.id AND w.deleted_at IS NULL
                      ORDER BY c.version_no DESC, c.id DESC LIMIT 1) AS worksheet_id
               FROM draft_reviews r WHERE r.teacher_id = $1 ORDER BY r.id DESC",
        )
        .bind(teacher.id())
        .fetch_all(&state.db)
        .await?,
    ))
}

#[derive(Deserialize)]
pub(super) struct Create {
    unit_id: Option<i64>,
    material_id: Option<i64>,
    material: Option<PastedMaterial>,
    paragraph_ids: Option<Vec<String>>,
    source_material_id: Option<i64>,
    draft: Option<PastedMaterial>,
}

#[derive(Serialize)]
pub(super) struct Created {
    id: i64,
}

fn check_blocks(blocks: &[DraftBlock]) -> AppResult<()> {
    if blocks.is_empty() || blocks.iter().any(|block| block.text.trim().is_empty()) {
        return Err(AppError::bad_request("請填寫初稿，或移除空白的區塊。"));
    }
    if blocks.len() > worksheet::MAX_BLOCKS {
        return Err(AppError::bad_request(format!(
            "初稿最多 {} 個區塊。請把同一個大題放在同一個區塊（貼上文字時，空一行就會開始新區塊），或分成幾份初稿檢核。",
            worksheet::MAX_BLOCKS
        )));
    }
    let mut total = 0;
    for block in blocks {
        let len = block.text.chars().count();
        if len > crate::validation::MAX_FIELD_CHARS {
            return Err(AppError::bad_request(format!(
                "每個區塊最多 {} 字，請分成幾個區塊。",
                crate::validation::MAX_FIELD_CHARS
            )));
        }
        total += len;
    }
    if total > MAX_DRAFT_CHARS {
        return Err(too_long(total));
    }
    Ok(())
}

fn too_long(chars: usize) -> AppError {
    AppError::bad_request(draft_review::upload::too_long_message(chars))
}

/// A Word draft read again from its stored file, for what only the file knows: heading styles,
/// automatic numbering (「一、」 is often not in the text) and tables. `None` (no storage, the
/// file is gone or its text no longer matches the stored paragraphs) falls back to those.
async fn word_pieces(state: &AppState, row: &materials::MaterialRow) -> Option<Vec<Piece>> {
    let storage = state.storage.clone()?;
    let key = row.storage_key.clone()?;
    let data = match storage.read_all(&key).await {
        Ok(data) => data,
        Err(error) => {
            tracing::warn!(material_id = row.id, %error, "reading a Word draft again failed");
            return None;
        }
    };
    let paragraphs = tokio::task::spawn_blocking(move || crate::materials::docx::paragraphs(&data))
        .await
        .ok()??;
    let same = paragraphs.len() == row.paragraphs.len()
        && paragraphs
            .iter()
            .zip(row.paragraphs.iter())
            .all(|(read, stored)| read.text == stored.text);
    same.then(|| paragraphs.into_iter().map(Piece::from).collect())
}

fn stored_pieces(row: &materials::MaterialRow) -> Vec<Piece> {
    row.paragraphs.0.iter().cloned().map(Piece::from).collect()
}

/// A PDF draft read by OCR, from the layout-labelled blocks kept with it (`ocr_pages`): headings,
/// tables and lists in reading order, which the paragraphs alone no longer show; with those
/// blocks. `None` (not read by OCR, no blocks, or blocks that no longer give the stored
/// paragraphs) falls back to the paragraphs.
async fn ocr_pieces(
    db: &sqlx::PgPool,
    row: &materials::MaterialRow,
) -> sqlx::Result<Option<(Vec<Piece>, Vec<OcrPage>)>> {
    if row.text_source != crate::materials::ocr::SOURCE_OCR {
        return Ok(None);
    }
    let pages: Option<DbJson<Vec<OcrPage>>> =
        sqlx::query_scalar("SELECT ocr_pages FROM materials WHERE id = $1")
            .bind(row.id)
            .fetch_optional(db)
            .await?
            .flatten();
    Ok(pages.and_then(|pages| {
        draft_review::blocks::ocr_pieces(&pages.0, &row.paragraphs.0)
            .map(|pieces| (pieces, pages.0))
    }))
}

/// A PDF draft: cut by what OCR read and checked against the PDF's text layer, read again from
/// the stored file (`prep::draft_review::ocr`). Not read by OCR (OCR off, or its run failed): its
/// paragraphs, as before.
async fn pdf_read(state: &AppState, row: &materials::MaterialRow) -> AppResult<DraftRead> {
    let Some((pieces, pages)) = ocr_pieces(&state.db, row).await? else {
        let read_by = if row.text_source == crate::materials::ocr::SOURCE_OCR {
            draft_review::ocr::READ_BY_OCR
        } else {
            draft_review::ocr::READ_BY_TEXT
        };
        return Ok(DraftRead {
            pieces: stored_pieces(row),
            read_by,
            coverage: None,
            note: None,
        });
    };
    let data = match (state.storage.clone(), row.storage_key.clone()) {
        (Some(storage), Some(key)) => match storage.read_all(&key).await {
            Ok(data) => Some(data),
            Err(error) => {
                tracing::warn!(material_id = row.id, %error, "reading a PDF draft again failed");
                None
            }
        },
        _ => None,
    };
    let checked = tokio::task::spawn_blocking(move || {
        let layer = data.and_then(|data| crate::materials::extract::pdf_layer(&data));
        draft_review::ocr::check(pieces, &pages, layer.as_ref())
    })
    .await
    .map_err(|e| AppError::Internal(anyhow::anyhow!("draft check task failed: {e}")))?;
    Ok(checked)
}

fn pasted_blocks(text: &str) -> Vec<DraftBlock> {
    text.replace("\r\n", "\n")
        .lines()
        .collect::<Vec<_>>()
        .split(|line| line.trim().is_empty())
        .filter(|lines| !lines.is_empty())
        .map(|lines| DraftBlock {
            text: lines.join("\n").trim().to_string(),
            page: None,
            from: None,
        })
        .collect()
}

pub(super) async fn create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<Create>,
) -> AppResult<(StatusCode, Json<Created>)> {
    let db = &state.db;
    let class_profile = match req.unit_id {
        Some(unit_id) => owned_unit(db, unit_id, teacher.id()).await?.class_profile,
        None => String::new(),
    };
    let (passage, passage_seq) = match (req.material_id, req.material) {
        (Some(id), None) => {
            let row = materials::readable(db, id, teacher.id()).await?;
            crate::materials::ocr::check_idle(&row)?;
            let row = row.into();
            if let Some(ids) = req.paragraph_ids.as_deref().filter(|ids| !ids.is_empty()) {
                Material::from_library_selection(
                    worksheet::material::SOURCE_LIBRARY,
                    None,
                    &row,
                    ids,
                )
                .ok_or_else(|| AppError::bad_request("找不到選取的課文段落，請重新選取。"))?
            } else {
                Material::from_library(worksheet::material::SOURCE_LIBRARY, None, &row)
            }
        }
        (None, Some(pasted)) => {
            pasted.check(crate::materials::MAX_TITLE_CHARS)?;
            let title = pasted.title.as_deref().unwrap_or_default();
            Material::pasted(None, 0, title, &pasted.text, "")
        }
        _ => return Err(AppError::bad_request("請附上一份本課的課文。")),
    };
    if passage.paragraphs.is_empty() {
        return Err(AppError::bad_request("這份課文沒有可讀取的文字。"));
    }
    // How an uploaded draft was read: `read_by`, the coverage and the note
    // (`prep::draft_review::ocr`).
    let (title, blocks, how) = match (req.source_material_id, req.draft) {
        (Some(id), None) => {
            let row = materials::owned(db, id, teacher.id()).await?;
            if !matches!(row.ext.as_deref(), Some("docx" | "pdf")) {
                return Err(AppError::bad_request("初稿請用 Word（.docx）或 PDF。"));
            }
            crate::materials::ocr::check_idle(&row)?;
            if row.text_status != "ready" || row.text_truncated {
                return Err(AppError::bad_request(
                    "無法讀取完整初稿，請改用較短的檔案或貼上文字。",
                ));
            }
            // Its length first: a PDF is read again and compared with OCR only for a draft that
            // can be checked. (Cut from its text layer instead, it is measured again below.)
            let chars = draft_chars(&row);
            if chars > MAX_DRAFT_CHARS {
                return Err(too_long(chars));
            }
            let read = match row.ext.as_deref() {
                Some("docx") => DraftRead {
                    pieces: match word_pieces(&state, &row).await {
                        Some(pieces) => pieces,
                        None => stored_pieces(&row),
                    },
                    read_by: draft_review::ocr::READ_BY_TEXT,
                    coverage: None,
                    note: None,
                },
                _ => pdf_read(&state, &row).await?,
            };
            let chars = read.pieces.iter().map(|p| p.text.chars().count()).sum();
            if chars > MAX_DRAFT_CHARS {
                return Err(too_long(chars));
            }
            let blocks = draft_review::blocks::blocks(read.pieces);
            let how = Some((read.read_by, read.coverage, read.note));
            (row.title, blocks, how)
        }
        (None, Some(pasted)) => {
            let title = match pasted.title.as_deref().map(str::trim) {
                Some(t) if !t.is_empty() => t.to_string(),
                _ => "學習單初稿".to_string(),
            };
            (title, pasted_blocks(&pasted.text), None)
        }
        _ => return Err(AppError::bad_request("請上傳檔案或貼上初稿。")),
    };
    let read_note = how.and_then(|(_, _, note)| note);
    materials::check_meta(&title, "")?;
    check_blocks(&blocks)?;
    let mut tx = db.begin().await?;
    let id = sqlx::query_scalar(
        "INSERT INTO draft_reviews (teacher_id, unit_id, source_material_id, title, passage, passage_seq, class_profile, read_note)
          VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(teacher.id())
    .bind(req.unit_id)
    .bind(req.source_material_id)
    .bind(title)
    .bind(DbJson(&passage))
    .bind(passage_seq)
    .bind(class_profile.trim())
    .bind(read_note)
    .fetch_one(&mut *tx)
    .await?;
    insert_version(&mut *tx, id, 1, &blocks).await?;
    // Numbers and codes only: never the draft's text.
    log_usage(&mut *tx, teacher.id(), "draft_review_created", json!({
        "review_id": id, "version_no": 1, "unit_id": req.unit_id,
        "source_material_id": req.source_material_id, "passage_material_id": passage.source.material_id,
        "read_by": how.map(|(read_by, ..)| read_by), "coverage": how.and_then(|(_, coverage, _)| coverage),
    })).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

async fn insert_version(
    db: impl PgExecutor<'_>,
    id: i64,
    no: i32,
    blocks: &[DraftBlock],
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO draft_review_versions (review_id, version_no, blocks) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(no)
    .bind(DbJson(blocks))
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
pub(super) struct VersionRequest {
    version_no: i32,
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct VersionSummary {
    version_no: i32,
    created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
struct CheckSummary {
    id: i64,
    version_no: i32,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
struct Check {
    id: i64,
    /// The version the check read. A check shown on a later version has its positions moved
    /// onto that version (`draft_review::carry`).
    version_no: i32,
    status: String,
    error: Option<String>,
    core_used: bool,
    items: DbJson<Vec<Judgement>>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct Decision {
    item_id: String,
    choice: String,
    reason: String,
}

/// A block as the page sees it; `from` is bookkeeping for carried checks.
#[derive(Serialize)]
struct ShownBlock {
    text: String,
    page: Option<i32>,
}

#[derive(Serialize)]
pub(super) struct Detail {
    id: i64,
    title: String,
    unit_id: Option<i64>,
    source_material_id: Option<i64>,
    passage_title: String,
    version_no: i32,
    versions: Vec<VersionSummary>,
    blocks: Vec<ShownBlock>,
    checks: Vec<CheckSummary>,
    check: Option<Check>,
    decisions: Vec<Decision>,
    worksheet_id: Option<i64>,
    latest_conversion: Option<Converted>,
    items: &'static [selfcheck::SiopItem],
    /// How an uploaded PDF was read, when the teacher should know
    /// (`prep::draft_review::ocr::notice`); only on version 1, the one cut from the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<&'static str>,
}

#[derive(Deserialize)]
pub(super) struct Selection {
    version_no: Option<i32>,
    check_id: Option<i64>,
}

async fn version_blocks(db: impl PgExecutor<'_>, id: i64, no: i32) -> AppResult<Vec<DraftBlock>> {
    sqlx::query_scalar::<_, DbJson<Vec<DraftBlock>>>(
        "SELECT blocks FROM draft_review_versions WHERE review_id = $1 AND version_no = $2",
    )
    .bind(id)
    .bind(no)
    .fetch_optional(db)
    .await?
    .map(|blocks| blocks.0)
    .ok_or_else(|| AppError::not_found("找不到這個初稿版本。"))
}

pub(super) async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(selection): ApiQuery<Selection>,
) -> AppResult<Json<Detail>> {
    let db = &state.db;
    let review = owned(db, id, teacher.id(), false).await?;
    draft_review::check::expire_stale(db, id, 4.0 * selfcheck::stale_after(&state)).await?;
    let versions: Vec<VersionSummary> = sqlx::query_as(
        "SELECT version_no, created_at FROM draft_review_versions WHERE review_id = $1 ORDER BY version_no DESC",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let version_no = selection
        .version_no
        .unwrap_or_else(|| versions[0].version_no);
    let blocks = version_blocks(db, id, version_no).await?;
    let checks: Vec<CheckSummary> = sqlx::query_as(
        "SELECT id, version_no, status, created_at FROM draft_review_checks
          WHERE review_id = $1 ORDER BY id DESC",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let selected = checks
        .iter()
        .find(|c| c.version_no == version_no && selection.check_id.is_none_or(|id| c.id == id));
    if selection.check_id.is_some() && selected.is_none() {
        return Err(AppError::not_found("找不到這次檢核。"));
    }
    // An edit makes a new version with no check of its own. Until it is checked again, show the
    // newest finished check of an earlier version, so the teacher can keep working through it.
    let carried = selected.is_none() && selection.check_id.is_none();
    let source = selected.or_else(|| {
        carried
            .then(|| {
                checks
                    .iter()
                    .find(|c| c.status == "done" && c.version_no < version_no)
            })
            .flatten()
    });
    let (check, decisions) = if let Some(source) = source {
        let mut check: Check = sqlx::query_as(
            "SELECT id, version_no, status, error, items, jsonb_array_length(core_context) > 0 AS core_used
               FROM draft_review_checks WHERE id = $1",
        )
        .bind(source.id)
        .fetch_one(db)
        .await?;
        if check.version_no != version_no {
            let chain: Vec<DbJson<Vec<DraftBlock>>> = sqlx::query_scalar(
                "SELECT blocks FROM draft_review_versions
                  WHERE review_id = $1 AND version_no BETWEEN $2 AND $3 ORDER BY version_no",
            )
            .bind(id)
            .bind(check.version_no)
            .bind(version_no)
            .fetch_all(db)
            .await?;
            let chain: Vec<Vec<DraftBlock>> = chain.into_iter().map(|b| b.0).collect();
            check.items = DbJson(draft_review::carry::carry(check.items.0, &chain));
        }
        let decisions = sqlx::query_as(
            "SELECT DISTINCT ON (item_id) item_id, choice, reason FROM draft_review_decisions
              WHERE check_id = $1 ORDER BY item_id, id DESC",
        )
        .bind(source.id)
        .fetch_all(db)
        .await?;
        (Some(check), decisions)
    } else {
        (None, Vec::new())
    };
    let converted = find_conversion(db, id, Some(version_no)).await?;
    let latest_conversion = find_conversion(db, id, None).await?;
    Ok(Json(Detail {
        id: review.id,
        title: review.title,
        unit_id: review.unit_id,
        source_material_id: review.source_material_id,
        passage_title: review.passage.0.title,
        version_no,
        versions,
        blocks: blocks
            .into_iter()
            .map(|b| ShownBlock {
                text: b.text,
                page: b.page,
            })
            .collect(),
        checks,
        check,
        decisions,
        worksheet_id: converted.map(|value| value.worksheet_id),
        latest_conversion,
        items: &selfcheck::ITEMS,
        // How the file was read concerns version 1, the one cut from it, not her later edits.
        notice: review
            .read_note
            .as_deref()
            .filter(|_| version_no == 1)
            .and_then(draft_review::ocr::notice),
    }))
}

async fn assert_latest(db: impl PgExecutor<'_>, id: i64, version_no: i32) -> AppResult<()> {
    let latest: i32 = sqlx::query_scalar(
        "SELECT version_no FROM draft_review_versions
          WHERE review_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    if latest != version_no {
        return Err(AppError::Conflict(
            "已有較新的初稿版本，請重新開啟初稿後再試。".into(),
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Save {
    version_no: i32,
    blocks: Vec<EditedBlock>,
}

#[derive(Deserialize)]
struct EditedBlock {
    text: String,
    /// Position in the previous version; preserves the source PDF page after a block is moved.
    from: Option<usize>,
}

pub(super) async fn save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<Save>,
) -> AppResult<Json<VersionSummary>> {
    let mut tx = state.db.begin().await?;
    owned(&mut *tx, id, teacher.id(), true).await?;
    assert_latest(&mut *tx, id, req.version_no).await?;
    let previous = version_blocks(&mut *tx, id, req.version_no).await?;
    let blocks: Vec<_> = req
        .blocks
        .into_iter()
        .map(|b| DraftBlock {
            text: b.text.replace("\r\n", "\n").trim().to_string(),
            page: b.from.and_then(|i| previous.get(i)).and_then(|b| b.page),
            from: b.from.filter(|i| *i < previous.len()),
        })
        .collect();
    check_blocks(&blocks)?;
    let unchanged = blocks.len() == previous.len()
        && blocks.iter().zip(&previous).all(|(a, b)| a.same_content(b));
    let version_no = if unchanged {
        req.version_no
    } else {
        let no = req.version_no + 1;
        insert_version(&mut *tx, id, no, &blocks).await?;
        log_usage(
            &mut *tx,
            teacher.id(),
            "draft_review_version_saved",
            json!({
                "review_id": id, "version_no": no, "previous_version_no": req.version_no,
            }),
        )
        .await?;
        no
    };
    let version = sqlx::query_as(
        "SELECT version_no, created_at FROM draft_review_versions WHERE review_id = $1 AND version_no = $2",
    ).bind(id).bind(version_no).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(version))
}

pub(super) async fn start_check(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<VersionRequest>,
) -> AppResult<(StatusCode, Json<Created>)> {
    let db = &state.db;
    owned(db, id, teacher.id(), false).await?;
    draft_review::check::expire_stale(db, id, 4.0 * selfcheck::stale_after(&state)).await?;
    let mut tx = db.begin().await?;
    let review = owned(&mut *tx, id, teacher.id(), true).await?;
    assert_latest(&mut *tx, id, req.version_no).await?;
    let running: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM draft_review_checks WHERE review_id = $1 AND status = 'running'",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if running.is_some() {
        return Err(AppError::Conflict(
            "初稿檢核正在進行，完成後可以再檢核。".into(),
        ));
    }
    let core = draft_review::check::core_context(&mut *tx, teacher.id(), review.unit_id).await?;
    let check_id: i64 = sqlx::query_scalar(
        "INSERT INTO draft_review_checks (review_id, version_no, core_context)
          VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(id)
    .bind(req.version_no)
    .bind(DbJson(&core))
    .fetch_one(&mut *tx)
    .await?;
    let rerun: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM draft_review_checks WHERE review_id = $1 AND id <> $2)",
    )
    .bind(id)
    .bind(check_id)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        events::DRAFT_REVIEW_CHECK_STARTED,
        json!({
            "review_id": id, "version_no": req.version_no, "check_id": check_id, "rerun": rerun,
            "core_used": !core.is_empty(),
        }),
    )
    .await?;
    if state.config.ai_queue_enabled {
        crate::queue::enqueue_tx(
            &mut tx,
            crate::queue::NewJob {
                kind: KIND_DRAFT_REVIEW_CHECK,
                teacher_id: teacher.id(),
                priority: 1,
                params: json!({ "check_id": check_id }),
                ref_kind: REF_DRAFT_REVIEW_CHECK,
                ref_id: check_id,
            },
            state.config.ai_max_queued_per_teacher,
        )
        .await?;
    }
    tx.commit().await?;
    if state.config.ai_queue_enabled {
        state.queue.wake();
    } else {
        draft_review::check::spawn(&state, check_id);
    }
    Ok((StatusCode::ACCEPTED, Json(Created { id: check_id })))
}

#[derive(Deserialize)]
pub(super) struct DecisionRequest {
    choice: String,
    #[serde(default)]
    reason: String,
}

pub(super) async fn decide(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, check_id, item_id)): ApiPath<(i64, i64, String)>,
    ApiJson(req): ApiJson<DecisionRequest>,
) -> AppResult<Json<Decision>> {
    let reason = req.reason.trim();
    match req.choice.as_str() {
        "keep"
            if !reason.is_empty()
                && reason.chars().count() <= 240
                && !reason.contains(['\r', '\n']) => {}
        "keep" => {
            return Err(AppError::bad_request(
                "保留原設計時，請寫一句理由（最多 240 字）。",
            ))
        }
        "revise" | "not_applicable" if reason.is_empty() => {}
        _ => return Err(AppError::bad_request("請選擇有效的處理方式。")),
    }
    let mut tx = state.db.begin().await?;
    owned(&mut *tx, id, teacher.id(), true).await?;
    let items: DbJson<Vec<Judgement>> = sqlx::query_scalar(
        "SELECT items FROM draft_review_checks WHERE review_id = $1 AND id = $2 AND status = 'done'",
    ).bind(id).bind(check_id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| AppError::not_found("找不到已完成的檢核。"))?;
    if !items
        .iter()
        .any(|item| item.id == item_id && item.rating != Rating::Met)
    {
        return Err(AppError::bad_request(
            "只有部分符合或未見的項目可以記錄處理方式。",
        ));
    }
    let previous: Option<Decision> = sqlx::query_as(
        "SELECT item_id, choice, reason FROM draft_review_decisions
          WHERE check_id = $1 AND item_id = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(check_id)
    .bind(&item_id)
    .fetch_optional(&mut *tx)
    .await?;
    if previous
        .as_ref()
        .is_none_or(|it| it.choice != req.choice || it.reason != reason)
    {
        sqlx::query(
            "INSERT INTO draft_review_decisions (check_id, item_id, choice, reason) VALUES ($1, $2, $3, $4)",
        ).bind(check_id).bind(&item_id).bind(&req.choice).bind(reason).execute(&mut *tx).await?;
        log_usage(
            &mut *tx,
            teacher.id(),
            "draft_review_item_decided",
            json!({
                "review_id": id, "check_id": check_id, "item_id": item_id, "choice": req.choice,
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(Decision {
        item_id,
        choice: req.choice,
        reason: reason.to_string(),
    }))
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum HelpMode {
    Direction,
    Manna,
}

#[derive(Deserialize)]
pub(super) struct RevisionHelpRequest {
    version_no: i32,
    mode: HelpMode,
}

#[derive(Serialize)]
pub(super) struct RevisionHelp {
    direction: Option<&'static str>,
}

pub(super) async fn revision_help(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, check_id, item_id)): ApiPath<(i64, i64, String)>,
    ApiJson(req): ApiJson<RevisionHelpRequest>,
) -> AppResult<Json<RevisionHelp>> {
    let mut tx = state.db.begin().await?;
    owned(&mut *tx, id, teacher.id(), true).await?;
    assert_latest(&mut *tx, id, req.version_no).await?;
    // Use the same check the latest version shows: its own newest check, or the carried result.
    let check: Option<(i64, String, DbJson<Vec<Judgement>>)> = sqlx::query_as(
        "SELECT id, status, items FROM draft_review_checks
          WHERE review_id = $1 AND (version_no = $2 OR (version_no < $2 AND status = 'done'))
          ORDER BY (version_no = $2) DESC, id DESC LIMIT 1",
    )
    .bind(id)
    .bind(req.version_no)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((_, _, items)) = check.filter(|(id, status, _)| *id == check_id && status == "done")
    else {
        return Err(AppError::bad_request("檢核結果已更新，請重新載入初稿。"));
    };
    let item = items
        .iter()
        .find(|item| item.id == item_id && item.rating != Rating::Met)
        .ok_or_else(|| AppError::bad_request("只有部分符合或未見的項目可以查看修改協助。"))?;
    let choice: Option<String> = sqlx::query_scalar(
        "SELECT choice FROM draft_review_decisions
          WHERE check_id = $1 AND item_id = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(check_id)
    .bind(&item_id)
    .fetch_optional(&mut *tx)
    .await?;
    if choice.as_deref() != Some("revise") {
        return Err(AppError::bad_request("請先選擇「我會修改」。"));
    }
    let conversion = find_conversion(&mut *tx, id, Some(req.version_no)).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "draft_review_revision_help",
        json!({
            "review_id": id, "version_no": req.version_no, "check_id": check_id,
            "item_id": item_id, "mode": req.mode,
            "worksheet_id": conversion.map(|value| value.worksheet_id),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(RevisionHelp {
        direction: matches!(req.mode, HelpMode::Direction)
            .then(|| draft_review::check::revision_direction(item)),
    }))
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct Converted {
    worksheet_id: i64,
    version_no: i32,
}

async fn find_conversion(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: Option<i32>,
) -> sqlx::Result<Option<Converted>> {
    sqlx::query_as(
        "SELECT w.id AS worksheet_id, c.version_no
           FROM draft_review_conversions c JOIN worksheets w ON w.id = c.worksheet_id
          WHERE c.review_id = $1 AND ($2::integer IS NULL OR c.version_no = $2)
            AND w.deleted_at IS NULL
          ORDER BY c.version_no DESC, c.id DESC LIMIT 1",
    )
    .bind(id)
    .bind(version_no)
    .fetch_optional(db)
    .await
}

pub(super) async fn convert(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<VersionRequest>,
) -> AppResult<Json<Converted>> {
    let mut tx = state.db.begin().await?;
    let review = owned(&mut *tx, id, teacher.id(), true).await?;
    if let Some(converted) = find_conversion(&mut *tx, id, Some(req.version_no)).await? {
        return Ok(Json(converted));
    }
    assert_latest(&mut *tx, id, req.version_no).await?;
    let blocks = version_blocks(&mut *tx, id, req.version_no).await?;
    let mut material = review.passage.0;
    if let Some(material_id) = material.source.material_id {
        material.source.material_id = sqlx::query_scalar(
            "SELECT id FROM materials WHERE id = $1 AND (teacher_id = $2 OR scope = 'platform')
             FOR KEY SHARE",
        )
        .bind(material_id)
        .bind(teacher.id())
        .fetch_optional(&mut *tx)
        .await?;
    }
    let settings = worksheet::suggest_direct(&material);
    let filename = worksheet::auto_filename(&material, None);
    let content = Content {
        levels: settings.levels.clone(),
        blocks: blocks
            .into_iter()
            .enumerate()
            .map(|(index, block)| Block {
                id: format!("b{}", index + 1),
                instructions: block.text,
                origin: Origin::Teacher,
                ..Block::default()
            })
            .collect(),
        ..Content::default()
    };
    let worksheet_id = worksheet::store::insert_in(
        &mut tx,
        worksheet::store::NewWorksheet {
            teacher_id: teacher.id(),
            entry: worksheet::store::Entry::DraftReview,
            title: &review.title,
            filename: &filename,
            material: &material,
            paragraph_seq: review.passage_seq,
            settings: &settings,
            brief: &Brief::default(),
            content: &content,
            lesson_id: None,
            class_id: None,
            source_sop_version_id: None,
            template: None,
            prep_session_id: None,
            request: "",
        },
    )
    .await?;
    worksheet::store::set_generated(&mut *tx, worksheet_id).await?;
    if let Some(material_id) = material.source.material_id {
        materials::link(
            &mut *tx,
            material_id,
            materials::LinkTarget::Worksheet(worksheet_id),
        )
        .await?;
    }
    sqlx::query(
        "INSERT INTO draft_review_conversions (review_id, version_no, worksheet_id) VALUES ($1, $2, $3)",
    ).bind(id).bind(req.version_no).bind(worksheet_id).execute(&mut *tx).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "draft_review_converted",
        json!({
            "review_id": id, "version_no": req.version_no, "worksheet_id": worksheet_id,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(Converted {
        worksheet_id,
        version_no: req.version_no,
    }))
}
