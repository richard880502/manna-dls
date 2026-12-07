//! Export of one teacher's CoRe cell events from `research.core_cell_events` (issue #286).
//!
//! Like the worksheet export, this pages through the rows and logs every download, but it
//! has no XLSX format: only CSV and JSONL are offered.

use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;

use super::{Access, Page, MAX_EXPORT};
use crate::auth::sha256_hex;
use crate::error::{ApiPath, ApiQuery, AppError, AppResult};
use crate::AppState;

const MAX_EXPORT_BYTES: usize = 8 * 1024 * 1024;

/// Only the two text formats are offered here; an `xlsx` request is rejected while the
/// query string is deserialized.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Csv,
    Jsonl,
}

impl Format {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::Csv => ("csv", "text/csv; charset=utf-8"),
            Self::Jsonl => ("jsonl", "application/x-ndjson"),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Query {
    format: Format,
    #[serde(default)]
    offset: i32,
    limit: Option<i32>,
}

/// One row of `research.core_cell_events`. The view's own `teacher_id` stays internal.
#[derive(sqlx::FromRow)]
struct ExportRow {
    unit_id: i64,
    unit_title: Option<String>,
    core_version_id: Option<i64>,
    phase: Option<String>,
    version_no: Option<i32>,
    core_focus_id: Option<i64>,
    question_id: Option<String>,
    event: String,
    event_id: i64,
    at: DateTime<Utc>,
    level: Option<i32>,
    example_code: Option<String>,
    example_version: Option<i32>,
    follow_up_id: Option<i64>,
    text: Option<String>,
    answer_revision_id: Option<i64>,
    answer_version: Option<i32>,
}

#[derive(serde::Serialize)]
struct ExportMeta {
    teacher_research_id: String,
    exported_by: String,
    exported_at: DateTime<Utc>,
    offset: i32,
    next_offset: Option<i32>,
}

pub(super) async fn download(
    State(state): State<AppState>,
    access: Access,
    ApiPath(teacher_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<Query>,
) -> AppResult<Response> {
    let research_id = sqlx::query_scalar::<_, Option<String>>(
        "SELECT research_id FROM research.teachers WHERE id = $1",
    )
    .bind(teacher_id)
    .fetch_optional(&access.reader)
    .await?
    .flatten();
    let Some(research_id) = research_id else {
        return Err(AppError::not_found("找不到這位老師。"));
    };
    let (offset, limit) = Page {
        offset: query.offset,
        limit: query.limit,
    }
    .bounds(200, MAX_EXPORT)?;
    let mut rows: Vec<ExportRow> = sqlx::query_as(
        "SELECT unit_id, unit_title, core_version_id, phase, version_no, core_focus_id,
                question_id, event, event_id, at, level, example_code, example_version,
                follow_up_id, text, answer_revision_id, answer_version
           FROM research.core_cell_events
          WHERE teacher_id = $1
          ORDER BY unit_id, core_version_id NULLS LAST, core_focus_id NULLS LAST,
                  question_id, at, event, event_id
            LIMIT $2 OFFSET $3",
    )
    .bind(teacher_id)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    let next_offset = (rows.len() > limit as usize).then_some(offset + limit);
    rows.truncate(limit as usize);
    if rows.is_empty() {
        return Err(AppError::bad_request("這一批沒有可匯出的 CoRe 紀錄。"));
    }
    let count = rows.len() as i32;
    let meta = ExportMeta {
        teacher_research_id: research_id.clone(),
        exported_by: access.actor.0.research_id.clone(),
        exported_at: Utc::now(),
        offset,
        next_offset,
    };
    let format = query.format;
    let bytes = tokio::task::spawn_blocking(move || make(format, meta, rows))
        .await
        .map_err(|error| AppError::Internal(error.into()))??;
    let checksum = sha256_hex(&bytes);
    let (ext, media) = format.info();
    sqlx::query(
        "INSERT INTO research_export_logs (actor_id, worksheet_id, subject, subject_teacher_id, format, row_count, page_offset, sha256)
         VALUES ($1, NULL, 'core', $2, $3, $4, $5, $6)",
    )
    .bind(access.actor.id())
    .bind(teacher_id)
    .bind(ext)
    .bind(count)
    .bind(offset)
    .bind(&checksum)
    .execute(&state.db)
    .await?;
    let disposition = format!("attachment; filename=\"core-{research_id}-{offset}.{ext}\"");
    let mut response = (
        [
            (CONTENT_TYPE.as_str(), media),
            (CONTENT_DISPOSITION.as_str(), disposition.as_str()),
        ],
        bytes,
    )
        .into_response();
    response
        .headers_mut()
        .insert("x-content-sha256", checksum.parse().unwrap());
    if let Some(next) = next_offset {
        response
            .headers_mut()
            .insert("x-next-offset", next.to_string().parse().unwrap());
    }
    Ok(response)
}

const COLUMN_COUNT: usize = 20;

const COLUMNS: [&str; COLUMN_COUNT] = [
    "teacher_research_id",
    "unit_id",
    "unit_title",
    "core_version_id",
    "phase",
    "version_no",
    "core_focus_id",
    "question_id",
    "event",
    "event_id",
    "at",
    "level",
    "example_code",
    "example_version",
    "follow_up_id",
    "text",
    "answer_revision_id",
    "answer_version",
    "exported_by",
    "exported_at",
];

fn cells(meta: &ExportMeta, row: &ExportRow) -> [String; COLUMN_COUNT] {
    let number = |n: Option<i64>| n.map(|n| n.to_string()).unwrap_or_default();
    let int4 = |n: Option<i32>| n.map(|n| n.to_string()).unwrap_or_default();
    let text = |t: &Option<String>| t.clone().unwrap_or_default();
    [
        meta.teacher_research_id.clone(),
        row.unit_id.to_string(),
        text(&row.unit_title),
        number(row.core_version_id),
        text(&row.phase),
        int4(row.version_no),
        number(row.core_focus_id),
        text(&row.question_id),
        row.event.clone(),
        row.event_id.to_string(),
        row.at.to_rfc3339(),
        int4(row.level),
        text(&row.example_code),
        int4(row.example_version),
        number(row.follow_up_id),
        text(&row.text),
        number(row.answer_revision_id),
        int4(row.answer_version),
        meta.exported_by.clone(),
        meta.exported_at.to_rfc3339(),
    ]
}

fn make(format: Format, meta: ExportMeta, rows: Vec<ExportRow>) -> AppResult<Vec<u8>> {
    match format {
        Format::Csv => csv(&meta, &rows),
        Format::Jsonl => jsonl(&meta, &rows),
    }
}

fn csv(meta: &ExportMeta, rows: &[ExportRow]) -> AppResult<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(Vec::from("\u{feff}".as_bytes()));
    writer
        .write_record(COLUMNS)
        .map_err(|error| AppError::Internal(error.into()))?;
    for row in rows {
        let mut fields = cells(meta, row);
        for field in &mut fields {
            // Spreadsheet applications can evaluate even a CSV field quoted by CSV syntax.
            if field.trim_start().starts_with(['=', '+', '-', '@']) {
                field.insert(0, '\'');
            }
        }
        writer
            .write_record(fields)
            .map_err(|error| AppError::Internal(error.into()))?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| AppError::Internal(error.into_error().into()))?;
    // This CSV carries full texts, so it is capped like the JSONL one.
    if bytes.len() > MAX_EXPORT_BYTES {
        return Err(AppError::bad_request("這批完整紀錄過大，請減少匯出筆數。"));
    }
    Ok(bytes)
}

fn jsonl(meta: &ExportMeta, rows: &[ExportRow]) -> AppResult<Vec<u8>> {
    let mut bytes = json!({ "export": meta }).to_string().into_bytes();
    bytes.push(b'\n');
    for row in rows {
        let line = json!({
            "unit_id": row.unit_id,
            "unit_title": row.unit_title,
            "core_version_id": row.core_version_id,
            "phase": row.phase,
            "version_no": row.version_no,
            "core_focus_id": row.core_focus_id,
            "question_id": row.question_id,
            "event": row.event,
            "event_id": row.event_id,
            "at": row.at,
            "level": row.level,
            "example_code": row.example_code,
            "example_version": row.example_version,
            "follow_up_id": row.follow_up_id,
            "text": row.text,
            "answer_revision_id": row.answer_revision_id,
            "answer_version": row.answer_version,
        })
        .to_string();
        if bytes.len() + line.len() + 1 > MAX_EXPORT_BYTES {
            return Err(AppError::bad_request("這批完整紀錄過大，請減少匯出筆數。"));
        }
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    Ok(bytes)
}
