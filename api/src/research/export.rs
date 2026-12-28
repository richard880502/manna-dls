use std::borrow::Cow;
use std::io::{Cursor, Write};

use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;

use super::{export_consent, worksheet_owner, Access, Consent, Page, MAX_EXPORT};
use crate::auth::sha256_hex;
use crate::error::{ApiPath, ApiQuery, AppError, AppResult};
use crate::AppState;

pub(super) const MAX_EXPORT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Format {
    Jsonl,
    Csv,
    Xlsx,
}

impl Format {
    pub(super) fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::Jsonl => ("jsonl", "application/x-ndjson"),
            Self::Csv => ("csv", "text/csv; charset=utf-8"),
            Self::Xlsx => (
                "xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Query {
    pub(super) format: Format,
    #[serde(default)]
    pub(super) offset: i32,
    pub(super) limit: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct ExportRow {
    created_at: DateTime<Utc>,
    kind: String,
    event_id: i64,
    label: String,
    estimated: bool,
    details: Option<Value>,
}

#[derive(serde::Serialize)]
struct ExportMeta {
    worksheet_id: i64,
    exported_by: String,
    exported_at: DateTime<Utc>,
    offset: i32,
    next_offset: Option<i32>,
    /// The worksheet owner's years of teaching as of the export (#287), from `research.teachers`.
    teacher: TeacherExperience,
    #[serde(flatten)]
    consent: Consent,
}

/// P1 as answered and the research groupings; all null until the teacher gives a start year.
#[derive(Default, serde::Serialize, sqlx::FromRow)]
struct TeacherExperience {
    teaching_start_year: Option<i32>,
    teaching_break_years: Option<i32>,
    experience_years: Option<i32>,
    exp_talis: Option<String>,
    exp_vitae: Option<String>,
    exp_10yr: Option<String>,
}

pub(super) async fn download(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<Query>,
) -> AppResult<Response> {
    let owner = worksheet_owner(&access.reader, id).await?;
    let consent = export_consent(&access.reader, owner).await?;
    let (offset, limit) = Page {
        offset: query.offset,
        limit: query.limit,
    }
    .bounds(200, MAX_EXPORT)?;
    let mut rows: Vec<ExportRow> = sqlx::query_as(
        "SELECT created_at, kind, event_id, label, estimated,
                CASE WHEN $4 THEN details END AS details
           FROM research.timeline WHERE worksheet_id = $1
          ORDER BY created_at, kind, event_id LIMIT $2 OFFSET $3",
    )
    .bind(id)
    .bind(limit + 1)
    .bind(offset)
    .bind(matches!(query.format, Format::Jsonl))
    .fetch_all(&access.reader)
    .await?;
    let next_offset = (rows.len() > limit as usize).then_some(offset + limit);
    rows.truncate(limit as usize);
    if rows.is_empty() {
        return Err(AppError::bad_request("這一批沒有可匯出的歷程。"));
    }
    let count = rows.len() as i32;
    let teacher = sqlx::query_as(
        "SELECT teaching_start_year, teaching_break_years, experience_years,
                exp_talis, exp_vitae, exp_10yr
           FROM research.teachers WHERE id = $1",
    )
    .bind(owner)
    .fetch_optional(&access.reader)
    .await?
    .unwrap_or_default();
    let meta = ExportMeta {
        worksheet_id: id,
        exported_by: access.actor.0.research_id.clone(),
        exported_at: Utc::now(),
        offset,
        next_offset,
        teacher,
        consent,
    };
    let format = query.format;
    let bytes = tokio::task::spawn_blocking(move || make(format, meta, rows))
        .await
        .map_err(|error| AppError::Internal(error.into()))??;
    let checksum = sha256_hex(&bytes);
    let (ext, media) = format.info();
    sqlx::query(
        "INSERT INTO research_export_logs (actor_id, worksheet_id, format, row_count, page_offset, sha256)
         VALUES ($1, $2, $3, $4, $5, $6)",
    ).bind(access.actor.id()).bind(id).bind(ext).bind(count).bind(offset).bind(&checksum)
      .execute(&state.db).await?;
    let name = format!("worksheet-{id}-{offset}.{ext}");
    Ok(attachment(bytes, &checksum, media, &name, next_offset))
}

/// An export file as the response: its name, checksum and where the next page starts.
pub(super) fn attachment(
    bytes: Vec<u8>,
    checksum: &str,
    media: &str,
    name: &str,
    next_offset: Option<i32>,
) -> Response {
    let disposition = format!("attachment; filename=\"{name}\"");
    let mut response = (
        [
            (CONTENT_TYPE.as_str(), media),
            (CONTENT_DISPOSITION.as_str(), disposition.as_str()),
        ],
        bytes,
    )
        .into_response();
    let headers = response.headers_mut();
    headers.insert("x-content-sha256", checksum.parse().unwrap());
    if let Some(next) = next_offset {
        headers.insert("x-next-offset", next.to_string().parse().unwrap());
    }
    response
}

const COLUMN_COUNT: usize = 16;

const COLUMNS: [&str; COLUMN_COUNT] = [
    "worksheet_id",
    "created_at",
    "kind",
    "event_id",
    "label",
    "estimated",
    "exported_by",
    "exported_at",
    "teaching_start_year",
    "teaching_break_years",
    "experience_years",
    "exp_talis",
    "exp_vitae",
    "exp_10yr",
    "consent_version",
    "consent_at",
];

fn cells(meta: &ExportMeta, row: &ExportRow) -> [String; COLUMN_COUNT] {
    let number = |n: Option<i32>| n.map(|n| n.to_string()).unwrap_or_default();
    let teacher = &meta.teacher;
    [
        meta.worksheet_id.to_string(),
        row.created_at.to_rfc3339(),
        row.kind.clone(),
        row.event_id.to_string(),
        row.label.clone(),
        row.estimated.to_string(),
        meta.exported_by.clone(),
        meta.exported_at.to_rfc3339(),
        number(teacher.teaching_start_year),
        number(teacher.teaching_break_years),
        number(teacher.experience_years),
        teacher.exp_talis.clone().unwrap_or_default(),
        teacher.exp_vitae.clone().unwrap_or_default(),
        teacher.exp_10yr.clone().unwrap_or_default(),
        number(meta.consent.consent_version),
        meta.consent
            .consent_at
            .map(|at| at.to_rfc3339())
            .unwrap_or_default(),
    ]
}

fn make(format: Format, meta: ExportMeta, rows: Vec<ExportRow>) -> AppResult<Vec<u8>> {
    match format {
        Format::Csv => csv(&meta, &rows),
        Format::Xlsx => workbook(
            &COLUMNS,
            rows.iter().map(|row| Vec::from(cells(&meta, row))),
        )
        .map_err(AppError::Internal),
        Format::Jsonl => jsonl_bytes(
            &meta,
            rows.into_iter().map(|row| {
                json!({
                    "created_at": row.created_at, "kind": row.kind, "event_id": row.event_id,
                    "label": row.label, "estimated": row.estimated, "details": row.details,
                })
            }),
        ),
    }
}

/// A JSONL file: the export's own line, then one line per row.
pub(super) fn jsonl_bytes(
    meta: &impl serde::Serialize,
    rows: impl Iterator<Item = Value>,
) -> AppResult<Vec<u8>> {
    let mut bytes = json!({ "export": meta }).to_string().into_bytes();
    bytes.push(b'\n');
    for row in rows {
        let line = row.to_string();
        if bytes.len() + line.len() + 1 > MAX_EXPORT_BYTES {
            return Err(AppError::bad_request("這批完整紀錄過大，請減少匯出筆數。"));
        }
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    Ok(bytes)
}

fn csv(meta: &ExportMeta, rows: &[ExportRow]) -> AppResult<Vec<u8>> {
    csv_bytes(&COLUMNS, rows.iter().map(|row| Vec::from(cells(meta, row))))
}

pub(super) fn csv_bytes(
    columns: &[&str],
    rows: impl Iterator<Item = Vec<String>>,
) -> AppResult<Vec<u8>> {
    let mut writer = csv::Writer::from_writer(Vec::from("\u{feff}".as_bytes()));
    writer
        .write_record(columns)
        .map_err(|error| AppError::Internal(error.into()))?;
    for mut fields in rows {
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
    writer
        .into_inner()
        .map_err(|error| AppError::Internal(error.into_error().into()))
}

pub(super) fn workbook(
    columns: &[&str],
    rows: impl Iterator<Item = Vec<String>>,
) -> anyhow::Result<Vec<u8>> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (path, content) in [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="History" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
    ] {
        archive.start_file(path, options)?;
        archive.write_all(content.as_bytes())?;
    }
    archive.start_file("xl/worksheets/sheet1.xml", options)?;
    archive.write_all(br#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#)?;
    write_row(&mut archive, columns)?;
    for row in rows {
        write_row(&mut archive, &row)?;
    }
    archive.write_all(b"</sheetData></worksheet>")?;
    Ok(archive.finish()?.into_inner())
}

/// The most characters Excel takes in one cell; it calls a file with a longer one damaged.
const MAX_CELL: usize = 32_767;
const CUT: &str = "…（太長，完整內容請下載 JSONL）";

fn write_row(output: &mut impl Write, cells: &[impl AsRef<str>]) -> std::io::Result<()> {
    output.write_all(b"<row>")?;
    for cell in cells {
        let cell = fitted(cell.as_ref());
        // Explicit inline strings keep user-entered data out of spreadsheet formulas.
        let text: String = cell
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
            .collect();
        write!(
            output,
            r#"<c t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            quick_xml::escape::escape(&text)
        )?;
    }
    output.write_all(b"</row>")
}

/// A cell's text, cut (and saying so) when Excel could not hold it. Excel counts UTF-16 units.
fn fitted(text: &str) -> Cow<'_, str> {
    if text.encode_utf16().count() <= MAX_CELL {
        return text.into();
    }
    let room = MAX_CELL - CUT.encode_utf16().count();
    let mut used = 0;
    let kept: String = text
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= room
        })
        .collect();
    (kept + CUT).into()
}
