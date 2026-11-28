//! Personal homepage aggregates. Only authenticated teachers can read or record their own activity.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as DbJson;

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiQuery, AppError, AppResult};
use crate::AppState;

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Period {
    #[default]
    Recent,
    All,
}

#[derive(Deserialize)]
pub(super) struct StatsQuery {
    #[serde(default)]
    period: Period,
}

#[derive(Debug, Serialize, Deserialize)]
struct Feature {
    kind: String,
    count: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub(super) struct Stats {
    prompt_tokens: i64,
    completion_tokens: i64,
    reported_calls: i64,
    total_calls: i64,
    worksheet_count: i64,
    active_seconds: i64,
    features: DbJson<Vec<Feature>>,
}

pub(super) async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(query): ApiQuery<StatsQuery>,
) -> AppResult<Json<Stats>> {
    let stats = sqlx::query_as(
        "WITH bounds AS (
            SELECT CASE WHEN $2 THEN '-infinity'::date
                     ELSE (now() AT TIME ZONE 'Asia/Taipei')::date - 29 END AS day
        ), window_start AS (
            SELECT day, day::timestamp AT TIME ZONE 'Asia/Taipei' AS since FROM bounds
        ), model_calls AS (
            SELECT COALESCE((usage->>'prompt_tokens')::numeric, 0) AS prompt,
                   COALESCE((usage->>'completion_tokens')::numeric, 0) AS completion
              FROM ai_interactions, window_start
             WHERE teacher_id = $1 AND created_at >= since
               AND status <> 'pending' AND module <> 'admin_model_test'
        ), token_stats AS (
            SELECT COALESCE(sum(prompt), 0)::bigint AS prompt_tokens,
                   COALESCE(sum(completion), 0)::bigint AS completion_tokens,
                   count(*) FILTER (WHERE prompt + completion > 0) AS reported_calls,
                   count(*) AS total_calls
              FROM model_calls
        ), worksheets_done AS (
            SELECT count(*) AS worksheet_count
              FROM worksheets w
              CROSS JOIN window_start
              LEFT JOIN LATERAL (
                  SELECT v.created_at FROM worksheet_versions v
                   WHERE v.worksheet_id = w.id AND v.cause = 'generate'
                   ORDER BY v.version_no LIMIT 1
              ) first_generation ON TRUE
             WHERE w.teacher_id = $1 AND w.deleted_at IS NULL AND w.generated
               AND COALESCE(first_generation.created_at, w.created_at) >= since
        ), activity AS (
            SELECT COALESCE(floor(sum(extract(epoch FROM upper(span)-lower(span)))), 0)::bigint
                       AS active_seconds
              FROM worksheet_activity_days a
              CROSS JOIN window_start b
              CROSS JOIN LATERAL unnest(a.active_periods) AS spans(span)
             WHERE a.teacher_id = $1 AND a.day >= b.day
        ), feature_events AS (
            SELECT CASE event
                   WHEN 'prep_turn_created' THEN CASE
                       WHEN payload->>'kind' = 'worksheet' AND payload->>'template_id' IS NOT NULL
                       THEN 'mimic'
                       WHEN payload->>'kind' IN ('worksheet', 'comprehension', 'tiered', 'activity',
                             'assessment', 'kit', 'resources', 'ask', 'chat', 'revise')
                       THEN payload->>'kind' END
                   WHEN 'worksheet_created' THEN CASE
                       WHEN payload->>'prep_session_id' IS NULL THEN CASE
                           WHEN payload->>'template_id' IS NOT NULL THEN 'mimic'
                           WHEN payload->>'output' IN ('tiered', 'comprehension') THEN payload->>'output'
                           ELSE 'worksheet' END END
                   WHEN 'lesson_created' THEN CASE WHEN payload->>'entry' = 'home' THEN 'stepwise' END
                   WHEN 'draft_review_check_started' THEN 'draft_review'
                   WHEN 'worksheet_block_revise_started' THEN 'block_revise'
                   WHEN 'worksheet_exported' THEN 'export'
                   WHEN 'worksheet_bundle_exported' THEN 'export'
                   END AS kind
              FROM usage_logs, window_start
             WHERE teacher_id = $1 AND created_at >= since
               AND event IN ('prep_turn_created', 'worksheet_created', 'worksheet_block_revise_started',
                             'worksheet_exported', 'worksheet_bundle_exported',
                             'draft_review_check_started', 'lesson_created')
        ), top_features AS (
            SELECT kind, count(*) AS count FROM feature_events WHERE kind IS NOT NULL
             GROUP BY kind ORDER BY count DESC, kind LIMIT 3
        )
        SELECT token_stats.*, worksheets_done.*, activity.*,
               COALESCE((SELECT jsonb_agg(f ORDER BY f.count DESC, f.kind) FROM top_features f), '[]')
                   AS features
          FROM token_stats, worksheets_done, activity",
    )
    .bind(teacher.id())
    .bind(matches!(query.period, Period::All))
    .fetch_one(&state.db)
    .await?;
    Ok(Json(stats))
}

#[derive(Deserialize)]
pub(super) struct Activity {
    started_at: DateTime<Utc>,
    ended_at: DateTime<Utc>,
}

pub(super) async fn record_activity(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(period): ApiJson<Activity>,
) -> AppResult<StatusCode> {
    let now = Utc::now();
    let duration = period.ended_at.signed_duration_since(period.started_at);
    if duration <= TimeDelta::zero()
        || duration > TimeDelta::seconds(30)
        || period.started_at < now - TimeDelta::minutes(5)
        || period.ended_at > now + TimeDelta::seconds(5)
    {
        return Err(AppError::bad_request(
            "這筆學習單活動時間不在可記錄的範圍內。",
        ));
    }
    let end = period.ended_at.min(now);
    if period.started_at >= end {
        return Ok(StatusCode::NO_CONTENT);
    }
    sqlx::query(
        "WITH days AS (
            SELECT ($2::timestamptz AT TIME ZONE 'Asia/Taipei')::date AS day
            UNION
            SELECT ($3::timestamptz AT TIME ZONE 'Asia/Taipei')::date
        ), clipped AS (
            SELECT day, tstzrange($2, $3, '[)') * tstzrange(
                day::timestamp AT TIME ZONE 'Asia/Taipei',
                (day+1)::timestamp AT TIME ZONE 'Asia/Taipei', '[)'
            ) AS span FROM days
        )
        INSERT INTO worksheet_activity_days (teacher_id, day, active_periods)
        SELECT $1, day, tstzmultirange(span) FROM clipped WHERE NOT isempty(span) ORDER BY day
        ON CONFLICT (teacher_id, day) DO UPDATE SET active_periods =
            worksheet_activity_days.active_periods + excluded.active_periods",
    )
    .bind(teacher.id())
    .bind(period.started_at)
    .bind(end)
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
