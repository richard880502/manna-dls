//! Extraction of a template from one of the teacher's worksheets, as a background job (probe
//! v4): call A lists the outline (per-paragraph blocks once, sub-steps not separate) with the
//! header facts; call B writes exactly one section per outline item. Each call is retried once,
//! with the temperature raised by 0.4 (the gateway caches identical requests), when its output
//! ran to `max_tokens` or could not be read. The template row says how it went (`status`,
//! `error`); the browser polls `GET /api/worksheet-templates/:id`.
//!
//! Every call is an `ai_interactions` row. The worksheet's text is never logged: the snapshot
//! keeps its length and a hash, as for materials elsewhere.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::store::{self, TemplateRow, STATUS_EXTRACTING, STATUS_FAILED, STATUS_READY};
use super::{
    details_schema, from_extraction, outline_schema, RawDetails, RawOutline, WsTemplate,
    DETAILS_SCHEMA_NAME, MAX_SECTIONS, OUTLINE_SCHEMA_NAME,
};
use crate::application::generation::{self, Checked};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::catalog::suggest_sample_category;
use crate::materials::store::{self as material_store, MaterialRow};
use crate::AppState;

pub const KEY_OUTLINE: &str = "worksheet_template_outline";
pub const KEY_DETAILS: &str = "worksheet_template_details";
pub const SCAFFOLD_EXTRACT: &str = "SC-WS-TPL-EXTRACT";

/// Output budgets (probe: outline 2000, details 5000; a budget only matters on a runaway).
pub const OUTLINE_MAX_TOKENS: u32 = 2000;
pub const DETAILS_MAX_TOKENS: u32 = 5000;
const BASE_TEMPERATURE: f32 = 0.2;
/// Longer than this is not one worksheet (the probe's longest was well under it).
pub const MAX_SOURCE_CHARS: usize = 30_000;

pub const MSG_NO_TEXT: &str =
    "這份檔案讀不到文字（可能是掃描檔）。請上傳 DOCX、文字型 PDF，或直接貼上文字。";
pub const MSG_NOT_A_DOCUMENT: &str =
    "這份教材沒有文字可以讀。請選一份學習單文件（DOCX、PDF 或貼上的文字）。";
pub const MSG_MATERIAL_NOT_FOUND: &str = "找不到這份教材。";
pub const MSG_STALE: &str = "這次讀取中斷了（可能是系統剛更新）。請按「重試」。";
const MSG_UNREADABLE: &str = "Manna 這次沒有讀出這份學習單的設計（輸出不完整）。請按「重試」再試一次；一直失敗的話，可能是檔案太長或版面太亂。";
const MSG_TIMEOUT: &str = "AI 目前沒有回應，這次沒有讀出版型。請稍後按「重試」。";
const MSG_ERROR: &str = "AI 暫時無法使用，這次沒有讀出版型。請稍後按「重試」。";
const MSG_DISABLED: &str = "這個環境沒有開啟 AI 協助，無法讀出版型。";
const MSG_INTERNAL: &str = "讀取版型時發生錯誤。請按「重試」。";

/// The source material for an extraction: a library material the teacher can read (her own or
/// a platform one) with extracted text. Anything else is a 400 with a message the teacher can
/// act on.
pub async fn source(
    db: &sqlx::PgPool,
    teacher_id: i64,
    material_id: i64,
) -> AppResult<MaterialRow> {
    let row = material_store::readable(db, material_id, teacher_id)
        .await
        .map_err(|_| AppError::bad_request(MSG_MATERIAL_NOT_FOUND))?;
    crate::materials::ocr::check_idle(&row)?;
    check_source_text(&row.text_status, &row.text)?;
    Ok(row)
}

/// Whether a text can be read as one worksheet: there is extracted text (not an image, audio,
/// video or link; not a scanned file) and it is not longer than [`MAX_SOURCE_CHARS`].
pub fn check_source_text(text_status: &str, text: &str) -> AppResult<()> {
    if text_status == "not_applicable" {
        return Err(AppError::bad_request(MSG_NOT_A_DOCUMENT));
    }
    if text_status != "ready" || text.trim().is_empty() {
        return Err(AppError::bad_request(MSG_NO_TEXT));
    }
    if text.chars().count() > MAX_SOURCE_CHARS {
        return Err(AppError::bad_request(format!(
            "這份檔案的文字超過 {MAX_SOURCE_CHARS} 字，不像是一份學習單。請上傳單一份學習單。"
        )));
    }
    Ok(())
}

/// A new template's title when the teacher gave none: the material's title and 「版型」.
pub fn default_title(material_title: &str) -> String {
    let base = material_title.trim();
    let base = if base.is_empty() {
        "我的學習單"
    } else {
        base
    };
    crate::text::with_suffix(base, "版型", super::MAX_TITLE_CHARS)
}

/// Extractions still open long after their calls must have timed out died with the server: the
/// teacher's own, and the platform's (every teacher reads those). One whose job waits in the AI
/// queue (or runs from it) is not stale while the queue is on: the queue's leases tell whether
/// its server is alive.
pub async fn expire_stale(state: &AppState, teacher_id: i64) -> sqlx::Result<()> {
    let stale_secs = (state.ai.longest_timeout_secs() * 6 + 60) as f64;
    sqlx::query(&format!(
        "UPDATE worksheet_templates t
            SET status = '{STATUS_FAILED}', error = $2, updated_at = now()
          WHERE (t.teacher_id = $1 OR t.scope = '{}') AND t.status = '{STATUS_EXTRACTING}'
            AND t.extract_started_at < now() - make_interval(secs => $3)
            AND NOT ($4 AND EXISTS (SELECT 1 FROM ai_jobs j
                             WHERE j.ref_kind = 'worksheet_template' AND j.ref_id = t.id
                               AND j.status IN ('queued', 'running')))",
        crate::materials::catalog::SCOPE_PLATFORM
    ))
    .bind(teacher_id)
    .bind(MSG_STALE)
    .bind(stale_secs)
    .bind(state.config.ai_queue_enabled)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// Starts the extraction of `row` (already `extracting`) on `text`: as a `template_extract` job
/// of the AI queue when the queue is on (the job re-reads the sample, so `text` is not
/// kept), otherwise in a background task of its own. A queue that refuses the job (the teacher
/// has too many waiting) fails the template with why, so the page offers 「重試」.
pub async fn start(state: &AppState, row: &TemplateRow, text: String) {
    if state.config.ai_queue_enabled {
        enqueue(state, row.id, row.teacher_id, row.extract_run).await;
    } else {
        spawn(state, row, text);
    }
}

/// Queues the extraction of run `run` of template `id`; a refusal fails the template.
async fn enqueue(state: &AppState, id: i64, teacher_id: i64, run: i32) {
    let queued = crate::queue::enqueue(
        &state.db,
        crate::queue::NewJob {
            kind: crate::queue::handlers::KIND_TEMPLATE_EXTRACT,
            teacher_id,
            priority: 1,
            params: json!({ "template_id": id, "run": run }),
            ref_kind: "worksheet_template",
            ref_id: id,
        },
        state.config.ai_max_queued_per_teacher,
    )
    .await;
    match queued {
        Ok(_) => state.queue.wake(),
        Err(e) => {
            let message = match e {
                AppError::Conflict(m) | AppError::BadRequest(m) => m,
                _ => MSG_INTERNAL.to_string(),
            };
            if let Err(e) = finish(state, id, teacher_id, run, Err(message)).await {
                tracing::error!(template_id = id, error = %e, "could not close the template extraction");
            }
        }
    }
}

/// Runs the extraction the AI queue holds (the `template_extract` job) to its end: what
/// [`spawn`] runs, with the sample's text read again from its material. A template that is no
/// longer extracting this run (deleted, given up, restarted) is left alone.
pub async fn run_queued(state: &AppState, id: i64, run: i32) -> AppResult<()> {
    let db = &state.db;
    let row: Option<(i64, Option<i64>)> = sqlx::query_as(&format!(
        "UPDATE worksheet_templates SET extract_started_at = now()
          WHERE id = $1 AND status = '{STATUS_EXTRACTING}' AND extract_run = $2
        RETURNING teacher_id, source_material_id"
    ))
    .bind(id)
    .bind(run)
    .fetch_optional(db)
    .await?;
    let Some((teacher_id, material_id)) = row else {
        return Ok(());
    };
    let outcome = match material_id {
        None => Err(MSG_MATERIAL_NOT_FOUND.to_string()),
        Some(material_id) => match source(db, teacher_id, material_id).await {
            Ok(material) => state
                .ai
                .pinned(extract(state, id, teacher_id, run, &material.text))
                .await
                .unwrap_or_else(|e| {
                    tracing::error!(template_id = id, error = %e, "template extraction failed");
                    Err(MSG_INTERNAL.to_string())
                }),
            Err(
                AppError::BadRequest(m)
                | AppError::Conflict(m)
                | AppError::NotFound(m)
                | AppError::Unavailable(m)
                | AppError::Forbidden(m)
                | AppError::Unauthorized(m),
            ) => Err(m),
            Err(e) => return Err(e),
        },
    };
    finish(state, id, teacher_id, run, outcome).await
}

/// Closes a queued extraction that will not run (cancelled, lost with its server) as failed.
pub async fn close_failed(
    state: &AppState,
    id: i64,
    teacher_id: i64,
    run: i32,
    message: &str,
) -> AppResult<()> {
    finish(state, id, teacher_id, run, Err(message.to_string())).await
}

/// Starts the background task for `row` (already `extracting`) on `text` (the queue is off).
fn spawn(state: &AppState, row: &TemplateRow, text: String) {
    let state = state.clone();
    let (id, teacher_id, run) = (row.id, row.teacher_id, row.extract_run);
    let pin = state.ai.active();
    tokio::spawn(async move {
        let work = {
            let state = state.clone();
            pin.scope(async move { extract(&state, id, teacher_id, run, &text).await })
        };
        let outcome = crate::jobs::run("template_extract", id, work)
            .await
            .unwrap_or_else(|_| Err(MSG_INTERNAL.to_string()));
        if let Err(e) = finish(&state, id, teacher_id, run, outcome).await {
            tracing::error!(template_id = id, error = %e, "could not close the template extraction");
        }
    });
}

pub const MSG_OCR_FAILED: &str = "這份學習單的文字辨識（OCR）沒有成功，所以沒有讀出版型。請到教材庫按「用 OCR 重新讀取」，或上傳 DOCX、文字型 PDF。";
/// How often a template waiting for OCR looks at the material, and how often it says it is
/// still alive (`extract_started_at`, so neither it nor its prep turn is taken for stale).
const OCR_POLL: std::time::Duration = std::time::Duration::from_millis(300);
const OCR_HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(5);

/// Starts the job for `row` (already `extracting`) whose sample is still being read by OCR
/// (照我的學習單做 with a scanned worksheet, docs/API.md「Phase 2.10」): it waits for the OCR,
/// then extracts from the recognised text as [`start`] does. A failed OCR fails the template.
pub fn spawn_after_ocr(state: &AppState, row: &TemplateRow) {
    let state = state.clone();
    let (id, teacher_id, run) = (row.id, row.teacher_id, row.extract_run);
    let material_id = row.source_material_id;
    let pin = state.ai.active();
    tokio::spawn(async move {
        let work = {
            let state = state.clone();
            pin.scope(async move {
                let Some(material_id) = material_id else {
                    return Ok(Some(Err(MSG_MATERIAL_NOT_FOUND.to_string())));
                };
                after_ocr(&state, id, teacher_id, run, material_id).await
            })
        };
        let outcome = match crate::jobs::run("template_after_ocr", id, work).await {
            Ok(None) => return,
            Ok(Some(result)) => result,
            Err(_) => Err(MSG_INTERNAL.to_string()),
        };
        if let Err(e) = finish(&state, id, teacher_id, run, outcome).await {
            tracing::error!(template_id = id, error = %e, "could not close the template extraction");
        }
    });
}

/// `None`: the template is no longer extracting this run (deleted, or given up as stale).
async fn after_ocr(
    state: &AppState,
    id: i64,
    teacher_id: i64,
    run: i32,
    material_id: i64,
) -> AppResult<Option<Result<WsTemplate, String>>> {
    let db = &state.db;
    let alive = || async {
        let touched = sqlx::query(&format!(
            "UPDATE worksheet_templates SET extract_started_at = now()
              WHERE id = $1 AND status = '{STATUS_EXTRACTING}' AND extract_run = $2"
        ))
        .bind(id)
        .bind(run)
        .execute(db)
        .await?;
        Ok::<_, sqlx::Error>(touched.rows_affected() > 0)
    };
    let mut last_beat = std::time::Instant::now();
    loop {
        match crate::materials::ocr::status_of(db, material_id).await? {
            None => return Ok(Some(Err(MSG_MATERIAL_NOT_FOUND.to_string()))),
            Some((status, _)) if crate::materials::ocr::is_open(&status) => {}
            Some((status, _)) if status == crate::materials::ocr::STATUS_FAILED => {
                return Ok(Some(Err(MSG_OCR_FAILED.to_string())))
            }
            Some(_) => break,
        }
        if last_beat.elapsed() >= OCR_HEARTBEAT {
            if !alive().await? {
                return Ok(None);
            }
            // An OCR run that died without closing is reported as failed, so this ends.
            crate::materials::ocr::expire_stale(state, teacher_id).await?;
            last_beat = std::time::Instant::now();
        }
        tokio::time::sleep(OCR_POLL).await;
    }
    // The extraction proper starts now: its clock too.
    if !alive().await? {
        return Ok(None);
    }
    let material = match source(db, teacher_id, material_id).await {
        Ok(m) => m,
        Err(
            AppError::BadRequest(m)
            | AppError::Conflict(m)
            | AppError::NotFound(m)
            | AppError::Unavailable(m)
            | AppError::Forbidden(m)
            | AppError::Unauthorized(m),
        ) => return Ok(Some(Err(m))),
        Err(e) => return Err(e),
    };
    if state.config.ai_queue_enabled {
        // The extraction proper waits in the queue; the job closes the template.
        enqueue(state, id, teacher_id, run).await;
        return Ok(None);
    }
    extract(state, id, teacher_id, run, &material.text)
        .await
        .map(Some)
}

/// Stores the result, unless the template was deleted or another run took over meanwhile.
async fn finish(
    state: &AppState,
    id: i64,
    teacher_id: i64,
    run: i32,
    outcome: Result<WsTemplate, String>,
) -> AppResult<()> {
    let db = &state.db;
    let mut tx = db.begin().await?;
    let current: Option<(String, i32, String, String)> = sqlx::query_as(
        "SELECT status, extract_run, title, category FROM worksheet_templates
          WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, current_run, title, category)) = current else {
        return Ok(());
    };
    if status != STATUS_EXTRACTING || current_run != run {
        return Ok(());
    }
    // Nobody chose a category: suggest one from what was read (docs/API.md「Phase 2.9」).
    let category = match &outcome {
        Ok(content) if category.is_empty() => {
            suggest_sample_category(&content.worksheet_kind, &title).to_string()
        }
        _ => category,
    };
    let (status, error, version_no) = match &outcome {
        Ok(content) => {
            let no = store::add_version(&mut *tx, id, content, "ai").await?;
            (STATUS_READY, None, Some(no))
        }
        Err(message) => (STATUS_FAILED, Some(message.as_str()), None),
    };
    sqlx::query(
        "UPDATE worksheet_templates SET status = $2, error = $3, category = $4, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(error)
    .bind(&category)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "worksheet_template_extracted",
        json!({
            "template_id": id, "run": run, "status": status, "version_no": version_no,
            "sections": outcome.as_ref().map(|c| c.sections.len()).unwrap_or(0),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The two calls. `Ok(Err(message))`: the extraction failed, `message` says why (Chinese).
pub async fn extract(
    state: &AppState,
    id: i64,
    teacher_id: i64,
    run: i32,
    text: &str,
) -> AppResult<Result<WsTemplate, String>> {
    // ---- call A: outline and header facts
    let outline = Step {
        key: KEY_OUTLINE,
        schema_name: OUTLINE_SCHEMA_NAME,
        schema: outline_schema(),
        vars: HashMap::from([("worksheet_text", text.to_string())]),
        fake_context: json!({ "task": KEY_OUTLINE, "text": text }),
        max_tokens: OUTLINE_MAX_TOKENS,
    };
    let accept_outline = |o: &RawOutline| {
        (!o.outline.is_empty())
            .then_some(())
            .ok_or("outline 是空的".to_string())
    };
    let mut outline: RawOutline = match outline
        .call(state, id, teacher_id, run, accept_outline)
        .await?
    {
        Ok(o) => o,
        Err(message) => return Ok(Err(message)),
    };
    outline.outline.truncate(MAX_SECTIONS);
    let n = outline.outline.len();

    // ---- call B: one section per outline item
    let lines: Vec<String> = outline
        .outline
        .iter()
        .enumerate()
        .map(|(i, o)| {
            format!(
                "{}. {}{}",
                i + 1,
                o.title_pattern,
                if o.per_paragraph {
                    "（逐段重複，只寫一個 section，text_scope 寫「逐段」）"
                } else {
                    ""
                }
            )
        })
        .collect();
    let details = Step {
        key: KEY_DETAILS,
        schema_name: DETAILS_SCHEMA_NAME,
        schema: details_schema(n),
        vars: HashMap::from([
            ("worksheet_text", text.to_string()),
            ("outline_count", n.to_string()),
            ("outline_lines", lines.join("\n")),
        ]),
        fake_context: json!({
            "task": KEY_DETAILS,
            "outline": outline.outline,
            "text": text,
        }),
        max_tokens: DETAILS_MAX_TOKENS,
    };
    let accept_details = |d: &RawDetails| {
        if d.sections.len() == n {
            Ok(())
        } else {
            Err(format!(
                "sections 有 {} 項，大綱有 {n} 項",
                d.sections.len()
            ))
        }
    };
    let details: RawDetails = match details
        .call(state, id, teacher_id, run, accept_details)
        .await?
    {
        Ok(d) => d,
        Err(message) => return Ok(Err(message)),
    };
    Ok(Ok(from_extraction(&outline, &details)))
}

/// One extraction call.
struct Step {
    key: &'static str,
    schema_name: &'static str,
    schema: Value,
    vars: HashMap<&'static str, String>,
    fake_context: Value,
    max_tokens: u32,
}

impl Step {
    /// The call through the shared checked call ([`generation::call`]): one retry, with what
    /// `accept` found wrong, when the output ran away, could not be read or is not accepted.
    /// `Ok(Err(message))` when nothing usable came back.
    async fn call<R: DeserializeOwned + Clone>(
        self,
        state: &AppState,
        template_id: i64,
        teacher_id: i64,
        run: i32,
        accept: impl Fn(&R) -> Result<(), String>,
    ) -> AppResult<Result<R, String>> {
        let c = generation::Call {
            key: self.key,
            scaffold: SCAFFOLD_EXTRACT,
            schema_name: self.schema_name,
            schema: self.schema,
            vars: self.vars,
            // The teacher's worksheet stays deletable: the log keeps its length and a hash only.
            redact: vec![("worksheet_text", "教師的學習單")],
            fake_context: self.fake_context,
            max_tokens: self.max_tokens,
            temperature: BASE_TEMPERATURE,
            snapshot: serde_json::Map::from_iter([(
                "template".to_string(),
                json!({ "id": template_id, "extract_run": run }),
            )]),
            check_name: Some("shape"),
            ..Default::default()
        };
        let check = |r: &R| match accept(r) {
            Ok(()) => Checked {
                output: Some(r.clone()),
                problems: Vec::new(),
            },
            Err(problem) => Checked {
                output: None,
                problems: vec![problem],
            },
        };
        let result = generation::call(
            state,
            teacher_id,
            c,
            |_| Vec::new(),
            check,
            generation::nothing,
        )
        .await?;
        Ok(result.map(|(r, _)| r).map_err(|f| {
            match f.status {
                "disabled" => MSG_DISABLED,
                "timeout" => MSG_TIMEOUT,
                "error" => f.kind.message(MSG_ERROR),
                _ => MSG_UNREADABLE,
            }
            .to_string()
        }))
    }
}
