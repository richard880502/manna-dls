//! 採用與說明 (#713): every 大題 a teacher adopted from another teacher, whether an explanation in
//! the author's own words was available, when it was first opened, and what happened to that 大題 of
//! the copy afterwards. Reads the `research.process_*` views of migration 0142.
//!
//! Opening is only opening: whether the author's reason was followed is left to a person
//! (`reason_reuse`), and the open rate never counts adoptions with nothing to open.

use axum::extract::State;
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use super::export::{attachment, csv_bytes, jsonl_bytes, workbook, Format, MAX_EXPORT_BYTES};
use super::{export, log_access, paged, Access, Page, MAX_EXPORT, MAX_PAGE};
use crate::auth::sha256_hex;
use crate::error::{ApiPath, ApiQuery, AppError, AppResult};
use crate::AppState;

/// The state as the dashboard and the exports say it; `None` for a word that is no state.
fn state_label(state: &str) -> Option<&'static str> {
    match state {
        "none" => Some("無說明可開"),
        "unopened" => Some("有說明，尚未開啟"),
        "opened" => Some("已開啟"),
        _ => None,
    }
}

/// Whether the author's reason was followed. Never decided here: an opened explanation waits for
/// a researcher to read the later edits and words.
fn reason_reuse(state: &str) -> &'static str {
    if state == "opened" {
        "待判讀"
    } else {
        "不適用"
    }
}

/// Opened adoptions out of those with an explanation; `None` when there was none to open.
fn open_rate(unopened: i64, opened: i64) -> Option<f64> {
    let available = unopened + opened;
    (available > 0).then_some(opened as f64 / available as f64)
}

/// One adoption with what could be opened, the later edits and the teacher's later words.
const FULL_ROW: &str = "to_jsonb(a) || jsonb_build_object(
    'items', (SELECT COALESCE(jsonb_agg(to_jsonb(i) - 'adoption_id' ORDER BY i.position), '[]')
                FROM research.process_items i WHERE i.adoption_id = a.id),
    'edits', (SELECT COALESCE(jsonb_agg(to_jsonb(e) - 'adoption_id' ORDER BY e.version_no), '[]')
                FROM research.process_edits e WHERE e.adoption_id = a.id),
    'words', (SELECT COALESCE(jsonb_agg(to_jsonb(w) - 'adoption_id' ORDER BY w.at), '[]')
                FROM research.process_words w WHERE w.adoption_id = a.id))";

#[derive(Deserialize)]
pub(super) struct ListQuery {
    state: Option<String>,
    #[serde(default)]
    offset: i32,
    limit: Option<i32>,
}

/// `GET /api/research/explanations`: the numbers over every adoption, and one page of rows
/// (newest first), of one state when asked.
pub(super) async fn list(
    State(state): State<AppState>,
    access: Access,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> AppResult<Json<Value>> {
    let wanted = query.state.filter(|s| !s.is_empty());
    if wanted.as_deref().is_some_and(|s| state_label(s).is_none()) {
        return Err(AppError::bad_request(
            "狀態只能是無說明可開、尚未開啟或已開啟（state=none|unopened|opened）。",
        ));
    }
    let (offset, limit) = Page {
        offset: query.offset,
        limit: query.limit,
    }
    .bounds(30, MAX_PAGE)?;
    let (adoptions, none, unopened, opened): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE state = 'none'),
                count(*) FILTER (WHERE state = 'unopened'), count(*) FILTER (WHERE state = 'opened')
           FROM research.process_adoptions",
    )
    .fetch_one(&access.reader)
    .await?;
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(a) FROM (
           SELECT * FROM research.process_adoptions WHERE $1::text IS NULL OR state = $1
            ORDER BY adopted_at DESC, id DESC LIMIT $2 OFFSET $3) a
          ORDER BY adopted_at DESC, id DESC",
    )
    .bind(&wanted)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    log_access(
        &state.db,
        &access,
        "explanations",
        json!({ "state": wanted, "offset": offset, "limit": limit }),
    )
    .await?;
    let Json(page) = paged(rows, offset, limit);
    Ok(Json(json!({
        "summary": {
            "adoptions": adoptions, "none": none, "unopened": unopened, "opened": opened,
            "open_rate": open_rate(unopened, opened),
        },
        "items": page.items,
        "next_offset": page.next_offset,
    })))
}

/// `GET /api/research/explanations/{id}`: one adoption with everything needed to judge it.
pub(super) async fn detail(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    let row: Option<Value> = sqlx::query_scalar(&format!(
        "SELECT {FULL_ROW} FROM research.process_adoptions a WHERE a.id = $1"
    ))
    .bind(id)
    .fetch_optional(&access.reader)
    .await?;
    let mut row = row.ok_or_else(|| AppError::not_found("找不到這筆採用紀錄。"))?;
    row["reason_reuse"] = reason_reuse(row["state"].as_str().unwrap_or_default()).into();
    log_access(
        &state.db,
        &access,
        "explanation",
        json!({ "adoption_id": id }),
    )
    .await?;
    Ok(Json(row))
}

/// Why there is nothing on this page of the export: nobody may be exported, or no rows are left.
async fn nothing_to_export(db: &PgPool) -> AppResult<AppError> {
    let (adoptions, exportable): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE adopter_exportable)
           FROM research.process_adoptions",
    )
    .fetch_one(db)
    .await?;
    Ok(if adoptions > 0 && exportable == 0 {
        AppError::Conflict("接手教師都沒有同意把資料用於研究，或還沒有回答，所以不能匯出。".into())
    } else {
        AppError::bad_request("這一批沒有可匯出的採用紀錄。")
    })
}

/// `GET /api/research/explanations/export`: the adoptions of the teachers who agreed to research
/// use, oldest first so a later page is not moved by new rows.
pub(super) async fn download(
    State(state): State<AppState>,
    access: Access,
    ApiQuery(query): ApiQuery<export::Query>,
) -> AppResult<Response> {
    let (offset, limit) = Page {
        offset: query.offset,
        limit: query.limit,
    }
    .bounds(200, MAX_EXPORT)?;
    let rows: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT {FULL_ROW} FROM (
           SELECT * FROM research.process_adoptions WHERE adopter_exportable
            ORDER BY id LIMIT $1 OFFSET $2) a
          ORDER BY a.id"
    ))
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(&access.reader)
    .await?;
    let Json(page) = paged(rows, offset, limit);
    if page.items.is_empty() {
        return Err(nothing_to_export(&access.reader).await?);
    }
    let count = page.items.len() as i32;
    let meta = json!({
        "exported_by": access.actor.0.research_id, "exported_at": Utc::now(),
        "offset": offset, "next_offset": page.next_offset,
    });
    let format = query.format;
    let bytes = tokio::task::spawn_blocking(move || make(format, meta, page.items))
        .await
        .map_err(|error| AppError::Internal(error.into()))??;
    let checksum = sha256_hex(&bytes);
    let (ext, media) = format.info();
    sqlx::query(
        "INSERT INTO research_export_logs (actor_id, subject, format, row_count, page_offset, sha256)
         VALUES ($1, 'explanations', $2, $3, $4, $5)",
    )
    .bind(access.actor.id())
    .bind(ext)
    .bind(count)
    .bind(offset)
    .bind(&checksum)
    .execute(&state.db)
    .await?;
    let name = format!("explanations-{offset}.{ext}");
    Ok(attachment(bytes, &checksum, media, &name, page.next_offset))
}

/// The columns of an exported row; in JSONL the same keys, with the four lists as they are.
const COLUMNS: [&str; 29] = [
    "id",
    "adopter_research_id",
    "adopted_at",
    "copy_id",
    "block_id",
    "block_title",
    "author_withheld",
    "author_research_id",
    "source_id",
    "source_title",
    "source_version_no",
    "source_block_id",
    "process_version_no",
    "items_available",
    "own_items_available",
    "state",
    "state_label",
    "first_opened_at",
    "own_items",
    "other_items",
    "edits",
    "words",
    "reason_reuse",
    "author_consent_version",
    "author_consent_at",
    "exported_by",
    "exported_at",
    "consent_version",
    "consent_at",
];

/// What an author who did not agree to research use leaves empty: who she is, which worksheet it
/// was, and what she wrote.
const WITHHELD: [&str; 6] = [
    "author_research_id",
    "source_id",
    "source_title",
    "source_block_id",
    "author_consent_version",
    "author_consent_at",
];

/// A row as it is exported: research ids only, and nothing of an author who did not agree.
fn exported(mut row: Value) -> Value {
    let withheld = row["author_exportable"] != true;
    let items = match row["items"].take() {
        Value::Array(items) if !withheld => items,
        _ => Vec::new(),
    };
    let (own, other): (Vec<Value>, Vec<Value>) = items.into_iter().partition(|i| i["own"] == true);
    let state = row["state"].as_str().unwrap_or_default().to_string();
    if let Some(fields) = row.as_object_mut() {
        for key in [
            "items",
            "adopter_id",
            "adopter_exportable",
            "author_id",
            "author_exportable",
        ] {
            fields.remove(key);
        }
    }
    if withheld {
        for key in WITHHELD {
            row[key] = Value::Null;
        }
    }
    row["author_withheld"] = withheld.into();
    row["own_items"] = own.into();
    row["other_items"] = other.into();
    row["state_label"] = state_label(&state).into();
    row["reason_reuse"] = reason_reuse(&state).into();
    row
}

fn make(format: Format, meta: Value, rows: Vec<Value>) -> AppResult<Vec<u8>> {
    let rows = rows.into_iter().map(exported);
    let cells = |mut row: Value| {
        row["exported_by"] = meta["exported_by"].clone();
        row["exported_at"] = meta["exported_at"].clone();
        COLUMNS.map(|key| cell(key, &row[key])).to_vec()
    };
    let bytes = match format {
        Format::Jsonl => jsonl_bytes(&meta, rows)?,
        Format::Csv => csv_bytes(&COLUMNS, rows.map(cells))?,
        Format::Xlsx => workbook(&COLUMNS, rows.map(cells)).map_err(AppError::Internal)?,
    };
    // The tables carry full texts too, so every format is capped like JSONL.
    if bytes.len() > MAX_EXPORT_BYTES {
        return Err(AppError::bad_request("這批完整紀錄過大，請減少匯出筆數。"));
    }
    Ok(bytes)
}

/// A value of a row in one cell. The lists become lines a person can read; the blocks before and
/// after an edit are only in JSONL.
fn cell(key: &str, value: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let when = |v: &Value| match v["after_opening"].as_bool() {
        Some(true) => "｜開啟說明後",
        Some(false) => "｜開啟說明前",
        None => "",
    };
    let entry = |v: &Value| match key {
        "edits" => format!(
            "第 {} 版｜{}{}｜{}{}",
            v["version_no"],
            text(&v["cause"]),
            if v["automatic"] == true {
                "（自動）"
            } else {
                ""
            },
            text(&v["at"]),
            when(v),
        ),
        "words" => {
            let source = match v["source"].as_str().unwrap_or_default() {
                "comment" => "註記",
                "block_request" => "改這一區的要求",
                "decision" => "採用或不採用的理由",
                _ => "備課對話（整份學習單）",
            };
            let said: Vec<String> = [&v["reason"], &v["text"]]
                .into_iter()
                .map(text)
                .filter(|s| !s.is_empty())
                .collect();
            format!(
                "{source}｜{}{}\n{}",
                text(&v["at"]),
                when(v),
                said.join("：")
            )
        }
        _ => {
            let mut lines = vec![format!(
                "{}｜{}",
                text(&v["group_label"]),
                text(&v["label"])
            )];
            for part in v["parts"].as_array().into_iter().flatten() {
                lines.extend(part["heading"].as_str().map(str::to_string));
                lines.push(text(&part["text"]));
            }
            lines.join("\n")
        }
    };
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(entries) => entries.iter().map(entry).collect::<Vec<_>>().join("\n\n"),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_rate_leaves_out_adoptions_with_nothing_to_open() {
        assert_eq!(open_rate(0, 0), None);
        assert_eq!(open_rate(3, 0), Some(0.0));
        assert_eq!(open_rate(1, 3), Some(0.75));
    }

    #[test]
    fn only_an_opened_explanation_waits_for_a_judgement() {
        assert_eq!(reason_reuse("opened"), "待判讀");
        assert_eq!(reason_reuse("unopened"), "不適用");
        assert_eq!(reason_reuse("none"), "不適用");
    }

    #[test]
    fn an_author_who_did_not_agree_leaves_no_trace_of_herself() {
        let row = json!({
            "id": 1, "adopter_id": 8, "adopter_research_id": "T-B", "adopter_exportable": true,
            "author_id": 7, "author_research_id": "T-A", "author_exportable": false,
            "author_consent_version": 1, "author_consent_at": "2026-12-01",
            "source_id": 70, "source_title": "Her sheet", "source_version_no": 3,
            "source_block_id": "b9", "items_available": 1, "own_items_available": 1,
            "state": "opened",
            "items": [{ "own": true, "group_label": "g", "label": "l", "ref": "core:70:Q5",
                        "parts": [{ "block_id": null, "heading": null, "text": "Her reason" }] }],
            "edits": [], "words": [],
        });
        let agreed = {
            let mut row = row.clone();
            row["author_exportable"] = true.into();
            exported(row)
        };
        assert_eq!(agreed["own_items"][0]["parts"][0]["text"], "Her reason");
        assert_eq!(agreed["author_withheld"], false);
        let withheld = exported(row);
        assert_eq!(withheld["author_withheld"], true);
        assert_eq!(withheld["own_items"], json!([]));
        // How much there was to open stays.
        assert_eq!(withheld["own_items_available"], 1);
        assert_eq!(withheld["state_label"], "已開啟");
        let text = withheld.to_string();
        for hers in ["T-A", "Her", "b9", "70", "author_id", "adopter_id"] {
            assert!(!text.contains(hers), "{hers}: {text}");
        }
    }
}
