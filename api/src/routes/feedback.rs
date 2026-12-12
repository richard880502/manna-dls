//! Teacher decisions on AI output, scaffold events, and "其他老師怎麼教" (teacher cases).

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Postgres, QueryBuilder};

use crate::ai::decisions::{self, NewDecision};
use crate::audit::scaffold_id;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::search;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct DecisionRequest {
    pub item_index: Option<i32>,
    pub decision: String,
    pub revised_content: Option<String>,
    pub reason: Option<String>,
    pub reason_note: Option<String>,
    pub thumbs: Option<String>,
}

pub async fn decision(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(interaction_id): ApiPath<i64>,
    ApiJson(req): ApiJson<DecisionRequest>,
) -> AppResult<Json<Value>> {
    if !matches!(
        req.decision.as_str(),
        "adopt" | "revise" | "reject" | "answer" | "skip"
    ) {
        return Err(AppError::bad_request("判斷類型不正確。"));
    }
    let reason = req.reason.filter(|r| !r.is_empty());
    if let Some(r) = &reason {
        if !matches!(
            r.as_str(),
            "source_problem"
                | "curriculum_mismatch"
                | "not_feasible"
                | "unclear"
                | "better_idea"
                | "other"
        ) {
            return Err(AppError::bad_request("理由選項不正確。"));
        }
    }
    let thumbs = req.thumbs.filter(|t| !t.is_empty());
    if let Some(t) = &thumbs {
        if !matches!(t.as_str(), "up" | "down") {
            return Err(AppError::bad_request("👍／👎 的值不正確。"));
        }
    }
    let item_index = req.item_index.unwrap_or(0);
    if item_index < 0 {
        return Err(AppError::bad_request("item_index 不可為負數。"));
    }
    let owned: Option<i64> =
        sqlx::query_scalar("SELECT id FROM ai_interactions WHERE id = $1 AND teacher_id = $2")
            .bind(interaction_id)
            .bind(teacher.id())
            .fetch_optional(&state.db)
            .await?;
    if owned.is_none() {
        return Err(AppError::not_found("找不到這筆 AI 建議。"));
    }
    decisions::record(
        &state.db,
        NewDecision {
            interaction_id,
            teacher_id: teacher.id(),
            item_index,
            decision: decisions::Decision::parse(&req.decision)
                .ok_or_else(|| AppError::bad_request("判斷類型不正確。"))?,
            revised_content: req.revised_content,
            reason: reason.as_deref().and_then(decisions::Reason::parse),
            reason_note: req.reason_note,
            thumbs: thumbs.as_deref().and_then(decisions::Thumbs::parse),
        },
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct ScaffoldEventRequest {
    pub scaffold_code: String,
    pub action: String,
    pub trigger: Option<String>,
    pub dwell_ms: Option<i64>,
}

pub async fn scaffold_event(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<ScaffoldEventRequest>,
) -> AppResult<Json<Value>> {
    if !matches!(req.action.as_str(), "show" | "expand" | "use" | "skip") {
        return Err(AppError::bad_request("鷹架動作不正確。"));
    }
    let dwell_ms = match req.dwell_ms {
        None => None,
        Some(ms) if (0..=i64::from(i32::MAX)).contains(&ms) => Some(ms as i32),
        Some(_) => return Err(AppError::bad_request("dwell_ms 超出範圍。")),
    };
    let scaffold = scaffold_id(&state.db, &req.scaffold_code)
        .await?
        .ok_or_else(|| AppError::bad_request(format!("鷹架編號 {} 不存在。", req.scaffold_code)))?;
    sqlx::query(
        "INSERT INTO scaffold_events (teacher_id, scaffold_id, trigger, action, dwell_ms)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(teacher.id())
    .bind(scaffold)
    .bind(req.trigger.unwrap_or_default())
    .bind(&req.action)
    .bind(dwell_ms)
    .execute(&state.db)
    .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct CaseQuery {
    pub q: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TeacherCase {
    pub case_code: String,
    pub school_track: String,
    pub grade: String,
    pub topic: String,
    pub summary: String,
    pub details: String,
    /// Why the case is in the results; only while a search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(sqlx::FromRow)]
struct CaseRow {
    case_code: String,
    school_track: String,
    grade: String,
    topic: String,
    summary: String,
    details: String,
    details_snippet: Option<String>,
}

/// The searched fields of a teacher case (docs/SEARCH.md).
const CASE_FIELDS: [search::Field<'static>; 5] = [
    search::Field::text("code", "case_code", search::weight::CODE),
    search::Field::text("topic", "topic", search::weight::TITLE),
    search::Field::text("grade", "grade", search::weight::LABEL),
    search::Field::text("summary", "summary", search::weight::SUMMARY),
    search::Field::text("details", "details", search::weight::BODY),
];

/// Approved cases for the teacher's track (or `both`), filtered by the search words (every word
/// in some field) and ordered by relevance, then case code.
pub async fn teacher_cases(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(query): ApiQuery<CaseQuery>,
) -> AppResult<Json<Vec<TeacherCase>>> {
    let q = search::Query::parse(query.q.as_deref().unwrap_or_default());
    let mut qb = QueryBuilder::<Postgres>::new(
        "SELECT case_code, school_track, grade, topic, summary, details, ",
    );
    q.push_snippet(&mut qb, &CASE_FIELDS, "details");
    qb.push(" AS details_snippet FROM teacher_cases WHERE approved AND school_track IN (");
    qb.push_bind(teacher.track().to_string());
    qb.push(", 'both')");
    q.push_filter(&mut qb, &CASE_FIELDS);
    qb.push(" ORDER BY ");
    if !q.is_empty() {
        q.push_score(&mut qb, &CASE_FIELDS);
        qb.push(" DESC, ");
    }
    qb.push("case_code");
    let rows: Vec<CaseRow> = qb.build_query_as().fetch_all(&state.db).await?;
    let items = rows
        .into_iter()
        .map(|r| {
            let matched = q.explain(
                &[
                    ("code", r.case_code.as_str()),
                    ("topic", r.topic.as_str()),
                    ("grade", r.grade.as_str()),
                    ("summary", r.summary.as_str()),
                ],
                &[],
                Some(("details", r.details_snippet)),
            );
            TeacherCase {
                case_code: r.case_code,
                school_track: r.school_track,
                grade: r.grade,
                topic: r.topic,
                summary: r.summary,
                details: r.details,
                matched,
            }
        })
        .collect();
    Ok(Json(items))
}
