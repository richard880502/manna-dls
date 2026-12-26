//! 學習單產生器 endpoints (docs/API.md「Phase 2.3」): worksheets, their versions, generation as
//! background jobs, single-block regeneration and undo, sync back to the lesson SOP, the
//! vocabulary check and DOCX / PDF export. Every worksheet belongs to one teacher; anything else
//! is a 404.

use std::io::{Cursor, Write};
use std::sync::Arc;

use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::worksheet_state::{sheet_for, state_from, state_of, SheetQuery, WorksheetState};
use crate::application::worksheets::sop_sync::Preview;
use crate::application::worksheets::{
    editing::{self, MaterialSelection, SaveWorksheet},
    synchronization::{self, ApplySync, LinkLesson, SaveAsLesson},
    CreateOverrides, CreateWorksheet, WorksheetService,
};
use crate::audit::{events, log_usage};
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiJsonOrDefault, ApiPath, ApiQuery, AppError, AppResult};
use crate::progress::Progress;
use crate::routes::http::{download, private_bytes, serve_image};
use crate::routes::upload::{
    any_material, field_text, multipart_error, read_file_field, single_file, upload_slot,
};
use crate::worksheet::ai::{self as ws_ai, Job};
use crate::worksheet::assemble::Sheet;
use crate::worksheet::export::{self, ExportError};
use crate::worksheet::history;
use crate::worksheet::images::{self, WorksheetImages};
use crate::worksheet::store::{self, Summary, Worksheet};
use crate::worksheet::thumbnail;
use crate::worksheet::vocab::{self, VocabCheck};
use crate::worksheet::{Audience, Content, Level};
use crate::AppState;

// ---------------------------------------------------------------- list, create, read

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub lesson_id: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> AppResult<Json<Vec<Summary>>> {
    Ok(Json(
        store::list(&state.db, teacher.id(), q.lesson_id).await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJsonOrDefault(req): ApiJsonOrDefault<CreateWorksheet>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    // 「教師的要求」 typed when the worksheet is made (not the autosaves of later edits).
    let typed = req.request.clone().unwrap_or_default();
    let id = WorksheetService::new(&state.db)
        .create(teacher.id(), req, CreateOverrides::default())
        .await?;
    crate::memory::detect::spawn(
        &state,
        teacher.id(),
        crate::memory::Source::WorksheetRequest { worksheet_id: id },
        &typed,
    )
    .await;
    Ok((StatusCode::CREATED, Json(state_of(&state, id).await?)))
}

pub async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<WorksheetState>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    crate::notifications::read_worksheet_ready(&state.db, teacher.id(), id).await?;
    Ok(Json(state_from(&state, ws).await?))
}

pub async fn delete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<serde_json::Value>> {
    editing::delete(&state, teacher.id(), id).await?;
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- save

pub async fn save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<SaveWorksheet>,
) -> AppResult<Json<WorksheetState>> {
    editing::save(&state, teacher.id(), id, req).await?;
    Ok(Json(state_of(&state, id).await?))
}

pub async fn put_material(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<crate::materials::PastedMaterial>,
) -> AppResult<Json<WorksheetState>> {
    editing::put_material(&state, teacher.id(), id, req).await?;
    Ok(Json(state_of(&state, id).await?))
}

/// Replace the library-material paragraph selection through the application command.
pub async fn put_material_selection(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<MaterialSelection>,
) -> AppResult<Json<WorksheetState>> {
    editing::put_material_selection(&state, teacher.id(), id, req).await?;
    Ok(Json(state_of(&state, id).await?))
}

// ---------------------------------------------------------------- generation

pub async fn generate(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    ws_ai::start_generation(&state, input).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

/// `POST /api/worksheets/:id/differentiate` (「差異化學習單」) → 202 with the worksheet state.
pub async fn differentiate(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    ws_ai::differentiate::start(&state, input).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

#[derive(Debug, Serialize)]
pub struct JobsState {
    pub running: bool,
    pub jobs: Vec<Job>,
    pub version_no: i32,
    /// As in the worksheet state.
    pub progress: Option<Progress>,
}

pub async fn jobs(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<JobsState>> {
    store::owned(&state.db, id, teacher.id()).await?;
    let (jobs, running) = ws_ai::jobs(&state, id).await?;
    let version_no = store::latest(&state.db, id).await?.version_no;
    let progress = ws_ai::progress(&state, id, &jobs, running).await?;
    Ok(Json(JobsState {
        running,
        jobs,
        version_no,
        progress,
    }))
}

pub async fn regenerate_block(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    ws_ai::start_block(&state, input, &block_id).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

#[derive(Debug, Deserialize)]
pub struct AddActivities {
    pub extras: Vec<crate::worksheet::WordExtra>,
}

/// `POST /api/worksheets/:id/word-extras` (「加選活動」 of a finished 單字學習單) → 202 with the
/// worksheet state, as `regenerate_block`; 409 while a run is in progress.
pub async fn add_word_extras(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<AddActivities>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    ws_ai::start_activities(&state, input, &req.extras).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

#[derive(Debug, Deserialize)]
pub struct SupplyMaterial {
    pub material_id: Option<i64>,
    pub material: Option<crate::materials::PastedMaterial>,
}

/// `POST /api/worksheets/:id/blocks/:block_id/supplied-material` (「把素材交給 Manna」) → 202 with
/// the worksheet state, the same reply as `regenerate_block`. The body carries exactly one of
/// `material_id` (a material she can read) or `material` (pasted text, saved as her own material
/// first and then used). The refusals of `ws_ai::check_can_supply` come first — 400/404, and 409
/// while a run is in progress — so nothing is created when the block cannot take the material.
pub async fn supply_block_material(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
    ApiJson(req): ApiJson<SupplyMaterial>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    ws_ai::check_can_supply(&state, &input, &block_id).await?;
    let material_id = match (req.material_id, req.material) {
        (Some(material_id), None) => material_id,
        (None, Some(pasted)) => {
            pasted.check(crate::materials::MAX_TITLE_CHARS)?;
            let title = pasted.title.as_deref().unwrap_or_default();
            let purpose = crate::materials::catalog::parse_purpose(None)?;
            crate::materials::store::create_text_placed(
                &state.db,
                teacher.id(),
                title,
                "",
                &pasted.text,
                &crate::materials::catalog::Placement::personal(purpose),
            )
            .await?
            .id
        }
        _ => return Err(AppError::bad_request("請附上這一區要用的素材。")),
    };
    ws_ai::start_block_with_material(&state, input, &block_id, material_id).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

pub async fn undo_block(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
) -> AppResult<Json<WorksheetState>> {
    editing::undo_block(&state, teacher.id(), id, &block_id).await?;
    Ok(Json(state_of(&state, id).await?))
}

/// `POST /api/worksheets/:id/blocks/:block_id/restore-word-table` (「恢復字詞表」)
pub async fn restore_word_table(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
) -> AppResult<Json<WorksheetState>> {
    editing::restore_word_table(&state, teacher.id(), id, &block_id).await?;
    Ok(Json(state_of(&state, id).await?))
}

#[derive(Debug, Serialize)]
pub struct FilledMeaningsReply {
    #[serde(flatten)]
    pub worksheet: WorksheetState,
    /// Said plainly to the teacher when some words keep their English meaning; `null` otherwise.
    pub notice: Option<String>,
    /// How many words got a Chinese meaning from the model in this call.
    pub filled: usize,
}

/// `POST /api/worksheets/:id/vocabulary-meanings` `{ "tables": bool, "banks": bool }`
/// (「補上中文字義」 after switching Key Vocabulary to Chinese; the word banks' part of speech
/// and meanings)
pub async fn fill_vocabulary_meanings(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(scope): ApiJson<crate::worksheet::key_vocab::Scope>,
) -> AppResult<Json<FilledMeaningsReply>> {
    let done = editing::fill_vocabulary_meanings(&state, teacher.id(), id, scope).await?;
    Ok(Json(FilledMeaningsReply {
        worksheet: state_of(&state, id).await?,
        notice: done.notice,
        filled: done.filled,
    }))
}

// ---------------------------------------------------------------- sheets and versions

/// The projected sheet with the pictures of `slots` (or their empty boxes).
fn decorated(
    ws: &Worksheet,
    content: &Content,
    q: &SheetQuery,
    slots: &[images::SlotState],
) -> AppResult<Sheet> {
    let mut sheet = sheet_for(ws, content, q)?;
    images::decorate(&mut sheet, content, slots);
    Ok(sheet)
}

/// The pictures of a worksheet for a file. A file prints only the pictures that are done, so
/// the open rows need no closing first (a dead one shows as still drawing: an empty box either
/// way).
async fn export_slots(state: &AppState, worksheet_id: i64) -> AppResult<Vec<images::SlotState>> {
    Ok(images::current(&state.db, worksheet_id).await?)
}

pub async fn sheet(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<SheetQuery>,
) -> AppResult<Json<Sheet>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    let content = store::latest(&state.db, id).await?.content;
    let slots = images::states(&state, id).await?.slots;
    Ok(Json(decorated(&ws, &content, &q, &slots)?))
}

pub async fn versions(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Vec<store::VersionSummary>>> {
    store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(store::list_versions(&state.db, id).await?))
}

pub async fn export(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<SheetQuery>,
) -> AppResult<Response> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher.id()).await?;
    let latest = store::latest(db, id).await?;
    let format = q.format.as_deref().unwrap_or("docx");
    if !matches!(format, "docx" | "pdf") {
        return Err(AppError::bad_request("format 需為 docx 或 pdf。"));
    }
    let sheet = decorated(&ws, &latest.content, &q, &export_slots(&state, id).await?)?;
    let bank = images::bank_for(&state, id, [&sheet]).await?;
    let pictures = sheet.blocks.iter().map(|b| b.images.len()).sum::<usize>();
    let embedded = bank.len();
    let (level, audience) = (sheet.level, sheet.audience);
    // A student's file names the neutral code, never the level (T9): 「…_A版_學生版」.
    let version = match audience {
        Audience::Student => sheet
            .version_code
            .as_deref()
            .map(|code| format!("_{code}版"))
            .unwrap_or_default(),
        // The overlay teacher version names both versions (issue #289).
        Audience::Teacher => match &sheet.overlay {
            Some(o) => format!(
                "_疊加版（{}＝{}＋鷹架）",
                level.label(),
                o.base_level.label()
            ),
            None => format!("_{}", level.label()),
        },
    };
    let base = sheet.overlay.as_ref().map(|o| o.base_level);
    let pdf = format == "pdf";
    let (bytes, content_type) = render_export(sheet, Arc::new(bank), pdf).await?;
    let name = format!(
        "{}{version}_{}.{format}",
        if ws.filename.trim().is_empty() {
            "學習單"
        } else {
            ws.filename.trim()
        },
        audience.label()
    );
    log_usage(
        db,
        teacher.id(),
        events::WORKSHEET_EXPORTED,
        json!({
            "worksheet_id": id, "version_no": latest.version_no, "format": format,
            "level": level, "audience": audience, "base": base, "bytes": bytes.len(),
            "pictures": pictures, "pictures_embedded": embedded,
        }),
    )
    .await?;
    Ok(download(&name, content_type, bytes))
}

async fn render_export(
    sheet: Sheet,
    images: Arc<export::ImageBank>,
    pdf: bool,
) -> AppResult<(Vec<u8>, &'static str)> {
    if pdf {
        return Ok((
            render_pdf(sheet, images, MSG_PDF_NO_FONT).await?,
            export::PDF_TYPE,
        ));
    }
    let bytes = tokio::task::spawn_blocking(move || export::docx_with_images(&sheet, &images))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??;
    Ok((bytes, export::DOCX_TYPE))
}

const MSG_PDF_NO_FONT: &str = "這份學習單裡有中文（例如教師備註或字彙的中文提示），但伺服器沒有中文字型，無法做成 PDF。請改用 DOCX，或請管理者安裝中文字型。";

/// The PDF of a sheet, made off the async threads; `no_font` answers a sheet with Chinese on a
/// server without a CJK font.
async fn render_pdf(
    sheet: Sheet,
    images: Arc<export::ImageBank>,
    no_font: &'static str,
) -> AppResult<Vec<u8>> {
    tokio::task::spawn_blocking(move || export::pdf_with_images(&sheet, &images))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?
        .map_err(|e| match e {
            ExportError::NoCjkFont => AppError::Conflict(no_font.to_string()),
            ExportError::Other(e) => AppError::Internal(e),
        })
}

/// The latest available class activity (including a legacy kit's plan) of this worksheet's
/// own prep session. The ownership and active-session predicates also protect standalone exports.
async fn export_activity(
    db: &sqlx::PgPool,
    worksheet_id: i64,
    teacher_id: i64,
) -> AppResult<Option<(String, crate::prep::ActivityPlan)>> {
    let row: Option<(String, sqlx::types::Json<crate::prep::ActivityPlan>)> = sqlx::query_as(
        "SELECT s.title, t.result
         FROM worksheets w
         JOIN prep_sessions s ON s.id = w.prep_session_id
         JOIN prep_turns t ON t.session_id = s.id
         WHERE w.id = $1 AND w.teacher_id = $2 AND s.teacher_id = $2
           AND w.deleted_at IS NULL AND s.deleted_at IS NULL
           AND t.kind = ANY($3) AND t.status <> 'running'
           AND jsonb_typeof(t.result->'steps') = 'array'
         ORDER BY t.seq DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .bind([crate::prep::KIND_ACTIVITY, crate::prep::KIND_KIT].as_slice())
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(title, plan)| (title, plan.0)))
}

pub async fn export_options(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<serde_json::Value>> {
    store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(json!({
        "activity": export_activity(&state.db, id, teacher.id()).await?.is_some(),
    })))
}

#[derive(Deserialize)]
pub struct ExportBundleQuery {
    parts: String,
    level: Option<String>,
    /// 「列印時附上課文」 (issue #544).
    with_text: Option<bool>,
}

pub async fn export_bundle(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<ExportBundleQuery>,
) -> AppResult<Response> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher.id()).await?;
    let latest = store::latest(db, id).await?;
    let mut parts: Vec<&str> = Vec::new();
    for part in q.parts.split(',') {
        if !matches!(
            part,
            "student-docx" | "student-pdf" | "teacher-docx" | "teacher-pdf" | "activity"
        ) {
            return Err(AppError::bad_request(
                "請選擇要匯出的學生版、教師版或課堂活動。",
            ));
        }
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    // Each audience is projected once, and every file prints from one bank of pictures.
    let slots = export_slots(&state, id).await?;
    let mut sheets: Vec<(&str, Sheet)> = Vec::new();
    for part in &parts {
        let Some((audience, _)) = part.split_once('-') else {
            continue;
        };
        if !sheets.iter().any(|(a, _)| *a == audience) {
            let q = SheetQuery {
                level: q.level.clone(),
                audience: Some(audience.to_string()),
                format: None,
                base: None,
                with_text: q.with_text,
            };
            sheets.push((audience, decorated(&ws, &latest.content, &q, &slots)?));
        }
    }
    let bank = Arc::new(images::bank_for(&state, id, sheets.iter().map(|(_, s)| s)).await?);
    let mut files = Vec::with_capacity(parts.len());
    for part in &parts {
        if *part == "activity" {
            let (title, plan) = export_activity(db, id, teacher.id())
                .await?
                .ok_or_else(|| AppError::Conflict("這份備課沒有可匯出的課堂活動。".to_string()))?;
            let bytes =
                tokio::task::spawn_blocking(move || crate::prep::kit::activity_docx(&title, &plan))
                    .await
                    .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??;
            files.push(("課堂活動.docx".to_string(), export::DOCX_TYPE, bytes));
            continue;
        }
        let (audience, format) = part.split_once('-').expect("validated export part");
        let (_, sheet) = sheets
            .iter()
            .find(|(a, _)| *a == audience)
            .expect("projected above");
        let name = format!("{}.{format}", sheet.audience.label());
        let (bytes, content_type) =
            render_export(sheet.clone(), bank.clone(), format == "pdf").await?;
        files.push((name, content_type, bytes));
    }
    let (name, content_type, bytes) = if files.len() == 1 {
        files.pop().expect("one export")
    } else {
        let bytes = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let options = zip::write::SimpleFileOptions::default();
            for (name, _, bytes) in files {
                zip.start_file(name, options)?;
                zip.write_all(&bytes)?;
            }
            Ok(zip.finish()?.into_inner())
        })
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??;
        let name = format!("{}_匯出.zip", crate::worksheet::safe_filename(&ws.title));
        (name, "application/zip", bytes)
    };
    log_usage(db, teacher.id(), events::WORKSHEET_BUNDLE_EXPORTED, json!({
        "worksheet_id": id, "version_no": latest.version_no, "parts": parts, "bytes": bytes.len(),
    })).await?;
    Ok(download(&name, content_type, bytes))
}

/// `GET /api/worksheets/:id/thumbnail`: page 1 of the student PDF (default level, pictures
/// included) as a 480 px wide JPEG, for the cards of 我的備課. A preview, not an export: no
/// usage log. 409 while the worksheet is being made. `Cache-Control: private, max-age=0,
/// must-revalidate` + an `ETag` of the state the picture shows (304 on `If-None-Match`).
pub async fn thumbnail(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher.id()).await?;
    if !ws.generated {
        return Err(AppError::Conflict(thumbnail::MSG_NOT_GENERATED.to_string()));
    }
    let running = ws_ai::is_running(&state, id).await?;
    if running {
        return Err(AppError::Conflict(thumbnail::MSG_RUNNING.to_string()));
    }
    let latest = store::latest(db, id).await?;
    let fingerprint = thumbnail::fingerprint(db, &ws).await?;
    let key = thumbnail::cache_key(id, latest.version_no, &fingerprint);
    private_bytes(
        &headers,
        thumbnail::CONTENT_TYPE,
        "private, max-age=0, must-revalidate".to_string(),
        &thumbnail::etag(id, latest.version_no, &fingerprint),
        thumbnail::get_or_render(&state, &key, async {
            let q = SheetQuery::default();
            let sheet = decorated(&ws, &latest.content, &q, &export_slots(&state, id).await?)?;
            let bank = images::bank_for(&state, id, [&sheet]).await?;
            render_pdf(
                sheet,
                Arc::new(bank),
                "這份學習單裡有中文，但伺服器沒有中文字型，做不出預覽圖。",
            )
            .await
        }),
    )
    .await
}

// ---------------------------------------------------------------- pictures

/// `GET /api/worksheets/:id/images`: the pictures of the slots (polled while some are made).
pub async fn images_state(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<WorksheetImages>> {
    store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(images::states(&state, id).await?))
}

/// `GET /api/worksheets/:id/images/:image_id`: one stored picture (JPEG) of the teacher's own
/// worksheet. ETag = its SHA-256; `Cache-Control: private`; `Vary: Authorization`.
pub async fn image_file(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, image_id)): ApiPath<(i64, i64)>,
    headers: HeaderMap,
) -> AppResult<Response> {
    store::owned(&state.db, id, teacher.id()).await?;
    let (key, sha) = images::stored(&state.db, id, image_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這張圖。"))?;
    serve_image(&state, &key, &sha, &headers).await
}

#[derive(Debug, Default, Deserialize)]
pub struct RegenerateImage {
    /// The teacher's note (≤200), e.g. 「改成晴天」.
    pub hint: Option<String>,
}

/// `POST /api/worksheets/:id/image-slots/:slot_id/regenerate` (「重畫」) → 202 with the pictures.
pub async fn regenerate_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, slot_id)): ApiPath<(i64, String)>,
    ApiJson(req): ApiJson<RegenerateImage>,
) -> AppResult<(StatusCode, Json<WorksheetImages>)> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    images::regenerate(&state, &ws, &slot_id, req.hint.as_deref()).await?;
    history::record_picture_button(
        &state.db,
        id,
        &slot_id,
        history::PictureButton::Regenerate,
        req.hint.as_deref().unwrap_or_default(),
    )
    .await;
    Ok((
        StatusCode::ACCEPTED,
        Json(images::states(&state, id).await?),
    ))
}

/// `POST /api/worksheets/:id/image-slots/:slot_id/upload` (「換成我的圖」): multipart `file`, a
/// png / jpg / webp / gif within the upload limit for pictures.
pub async fn upload_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, slot_id)): ApiPath<(i64, String)>,
    mut form: Multipart,
) -> AppResult<Json<WorksheetImages>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    state.storage()?;
    let _slot = upload_slot(&state).await?;
    let file = single_file(&mut form, picture_upload).await?;
    let Some((filename, data)) = file else {
        return Err(AppError::bad_request("請選擇要上傳的圖片。"));
    };
    images::replace_with_upload(&state, &ws, &slot_id, &filename, data).await?;
    history::record_picture_button(&state.db, id, &slot_id, history::PictureButton::Upload, "")
        .await;
    Ok(Json(images::states(&state, id).await?))
}

/// `DELETE /api/worksheets/:id/image-slots/:slot_id` (「拿掉」).
pub async fn remove_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, slot_id)): ApiPath<(i64, String)>,
) -> AppResult<Json<WorksheetImages>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    images::remove(&state, &ws, &slot_id).await?;
    history::record_picture_button(&state.db, id, &slot_id, history::PictureButton::Remove, "")
        .await;
    Ok(Json(images::states(&state, id).await?))
}

#[derive(Debug, Default, Deserialize)]
pub struct AddDrawnPicture {
    /// What Manna draws (≤300), e.g. 「兩位學生在教室裡看地圖」.
    pub description: Option<String>,
    /// Printed under the picture (≤80; empty: none).
    pub caption: Option<String>,
}

/// `POST /api/worksheets/:id/blocks/:block_id/pictures` (「加一張圖」→「請 Manna 畫」): a new
/// slot at the end of the block, drawn in the background → 202 with the worksheet.
pub async fn add_drawn_picture(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
    ApiJson(req): ApiJson<AddDrawnPicture>,
) -> AppResult<(StatusCode, Json<WorksheetState>)> {
    let description = images::add::checked_description(req.description.as_deref())?;
    let caption = images::add::checked_caption(req.caption.as_deref())?;
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    let picture = images::add::NewPicture::Draw {
        description,
        caption,
    };
    images::add::add_picture(&state, &ws, &block_id, picture).await?;
    Ok((StatusCode::ACCEPTED, Json(state_of(&state, id).await?)))
}

/// `POST /api/worksheets/:id/blocks/:block_id/pictures/upload` (「加一張圖」→「上傳我的圖」):
/// multipart `file` (png / jpg / webp / gif) and an optional `caption` → the worksheet.
pub async fn add_uploaded_picture(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
    mut form: Multipart,
) -> AppResult<Json<WorksheetState>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    state.storage()?;
    let _slot = upload_slot(&state).await?;
    let (mut file, mut caption) = (None, None);
    while let Some(mut field) = form.next_field().await.map_err(multipart_error)? {
        match field.name().map(str::to_owned).as_deref() {
            Some("file") => file = Some(read_file_field(&mut field, picture_upload).await?),
            Some("caption") => caption = Some(field_text(field).await?),
            _ => {}
        }
    }
    let caption = images::add::checked_caption(caption.as_deref())?;
    let Some((filename, data)) = file else {
        return Err(AppError::bad_request("請選擇要上傳的圖片。"));
    };
    let picture = images::add::NewPicture::Upload {
        filename,
        data,
        caption,
    };
    images::add::add_picture(&state, &ws, &block_id, picture).await?;
    Ok(Json(state_of(&state, id).await?))
}

/// Only pictures, with the size limit of their kind.
fn picture_upload(name: &str) -> AppResult<crate::routes::upload::Limit> {
    match crate::materials::file_type_for_name(name) {
        Some(t) if t.kind == crate::materials::Kind::Image => any_material(name),
        _ => Err(AppError::bad_request(
            "只能上傳圖片（.png、.jpg、.webp、.gif）。",
        )),
    }
}

// ---------------------------------------------------------------- lesson link and sync

pub async fn sync_preview(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Preview>> {
    let preview = synchronization::sync_preview(&state.db, teacher.id(), id).await?;
    Ok(Json(preview))
}

pub async fn sync_apply(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ApplySync>,
) -> AppResult<Json<serde_json::Value>> {
    let result = synchronization::sync_apply(&state.db, teacher.id(), id, req).await?;
    Ok(Json(result))
}

pub async fn link(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<LinkLesson>,
) -> AppResult<Json<WorksheetState>> {
    synchronization::link(&state.db, teacher.id(), id, req).await?;
    Ok(Json(state_of(&state, id).await?))
}

pub async fn save_as_lesson(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<SaveAsLesson>,
) -> AppResult<Json<WorksheetState>> {
    synchronization::save_as_lesson(&state.db, teacher.id(), id, req).await?;
    Ok(Json(state_of(&state, id).await?))
}

// ---------------------------------------------------------------- final check

#[derive(Debug, Deserialize)]
pub struct VocabularyCheckRequest {
    pub level: String,
    pub target_level: Option<i64>,
}

pub async fn check_vocabulary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<VocabularyCheckRequest>,
) -> AppResult<Json<VocabCheck>> {
    let ws = store::owned(&state.db, id, teacher.id()).await?;
    let level = Level::parse(&req.level)
        .ok_or_else(|| AppError::bad_request("level 需為 basic、standard 或 advanced。"))?;
    let target = req
        .target_level
        .unwrap_or(crate::vocabulary::DEFAULT_TARGET_LEVEL as i64);
    if !(1..=6).contains(&target) {
        return Err(AppError::bad_request("target_level 需為 1 到 6。"));
    }
    let check = vocab::run(&state, &ws, level, target as u8, &[], &[]).await?;
    log_usage(
        &state.db,
        teacher.id(),
        "worksheet_vocabulary_checked",
        json!({ "worksheet_id": id, "level": level, "version_no": check.version_no, "target_level": target }),
    )
    .await?;
    Ok(Json(check))
}

pub async fn checks(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Vec<VocabCheck>>> {
    store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(vocab::latest(&state.db, id).await?))
}
