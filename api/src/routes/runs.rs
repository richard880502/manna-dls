//! Teach & Record: lesson runs (開始／結束本節課), bookmarks synced from the device-side queue,
//! post-lesson review (課後補寫) and QR pairing for the phone remote (spec §4.3, §6.4;
//! contract: docs/API.md「Phase 1.2」). The phone remote's own endpoints are in `routes::remote`.

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::{new_token, sha256_hex, AuthTeacher};
use crate::error::{ApiJson, ApiJsonOrDefault, ApiPath, ApiQuery, AppError, AppResult};
use crate::record::clock::LESSON_MINUTES;
use crate::record::runs::{
    self as store, expire_runs, latest_plan, load_run, owned_run, LessonRun, RemoteDevice, RunPlan,
};
use crate::record::sync::{run_events, sync_ops, RecordEvent, SyncRequest, SyncResponse};
use crate::record::{
    normalize_behaviors, valid_handling, Actor, MAX_FOLLOWUP_CHARS, PAIRING_MINUTES,
};
use crate::teaching_context::{active_class, owned_class, owned_lesson};
use crate::validation::max_chars_400;
use crate::AppState;

// ---------------------------------------------------------------- shapes

#[derive(Debug, Serialize)]
pub struct RunDetail {
    #[serde(flatten)]
    pub run: LessonRun,
    pub events: Vec<RecordEvent>,
    pub plan: Option<RunPlan>,
    pub remotes: Vec<RemoteDevice>,
}

// ---------------------------------------------------------------- runs

#[derive(Debug, Default, Deserialize)]
pub struct RunsQuery {
    /// Only the runs taught in this class (must be the teacher's own, else 404).
    pub class_id: Option<i64>,
}

pub async fn list_mine(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<RunsQuery>,
) -> AppResult<Json<Vec<LessonRun>>> {
    if let Some(class_id) = q.class_id {
        owned_class(&state.db, class_id, teacher.id()).await?;
    }
    expire_runs(&state.db).await?;
    let runs = store::list_mine(&state.db, teacher.id(), q.class_id).await?;
    Ok(Json(runs))
}

pub async fn list_for_lesson(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(lesson_id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<RunsQuery>,
) -> AppResult<Json<Vec<LessonRun>>> {
    owned_lesson(&state.db, lesson_id, teacher.id()).await?;
    if let Some(class_id) = q.class_id {
        owned_class(&state.db, class_id, teacher.id()).await?;
    }
    expire_runs(&state.db).await?;
    let runs = store::list_for_lesson(&state.db, lesson_id, q.class_id).await?;
    Ok(Json(runs))
}

#[derive(Debug, Default, Deserialize)]
pub struct StartRequest {
    /// The class this lesson is taught in. Omitted or null: see [`start`].
    pub class_id: Option<i64>,
}

pub const MSG_CLASS_REQUIRED: &str = "這個單元有好幾個班級在用，請先選擇這節課是哪一班。";
pub const MSG_UNIT_NOT_IN_CLASS: &str = "這個班級還沒有取用這個單元，請先在班級頁加入。";

/// 開始本節課. At most one open run per lesson **and class** (partial unique index).
///
/// The class (docs/API.md Phase 1.4): with `class_id`, that class (it must be the teacher's,
/// not archived, and use this lesson's unit). Without it: the unit's only class when exactly one
/// class uses it; a run without a class when none does (never blocked); 409 when several do,
/// because the client must say which one.
pub async fn start(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(lesson_id): ApiPath<i64>,
    ApiJsonOrDefault(req): ApiJsonOrDefault<StartRequest>,
) -> AppResult<Json<LessonRun>> {
    let lesson = owned_lesson(&state.db, lesson_id, teacher.id()).await?;
    let using = store::classes_using_unit(&state.db, lesson.unit_id).await?;
    let class_id = match req.class_id {
        Some(class_id) => {
            active_class(&state.db, class_id, teacher.id()).await?;
            if !using.contains(&class_id) {
                return Err(AppError::Conflict(MSG_UNIT_NOT_IN_CLASS.into()));
            }
            Some(class_id)
        }
        None => match using.as_slice() {
            [] => None,
            [only] => Some(*only),
            _ => return Err(AppError::Conflict(MSG_CLASS_REQUIRED.into())),
        },
    };
    expire_runs(&state.db).await?;
    let id = store::insert_run(&state.db, lesson_id, class_id, LESSON_MINUTES).await?;
    let id =
        id.ok_or_else(|| AppError::Conflict("這節課已經開始了，請回到進行中的課堂紀錄。".into()))?;
    Ok(Json(load_run(&state.db, id).await?))
}

pub async fn detail(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
) -> AppResult<Json<RunDetail>> {
    let run = owned_run(&state.db, run_id, teacher.id()).await?;
    let events = run_events(&state.db, run_id, None).await?;
    let plan = latest_plan(&state.db, run.lesson_id).await?;
    let remotes = store::remote_devices(&state.db, run_id).await?;
    Ok(Json(RunDetail {
        run,
        events,
        plan,
        remotes,
    }))
}

/// 結束本節課並回顧. Idempotent: a retry keeps the first end time.
pub async fn end(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
) -> AppResult<Json<LessonRun>> {
    owned_run(&state.db, run_id, teacher.id()).await?;
    store::end_run(&state.db, run_id).await?;
    Ok(Json(load_run(&state.db, run_id).await?))
}

/// 完成課後補寫: records that the teacher pressed it; nothing has to be filled in (§6.4).
pub async fn complete_review(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
) -> AppResult<Json<LessonRun>> {
    let run = owned_run(&state.db, run_id, teacher.id()).await?;
    if run.ended_at.is_none() {
        return Err(AppError::Conflict("請先結束本節課。".into()));
    }
    store::mark_review_complete(&state.db, run_id).await?;
    Ok(Json(load_run(&state.db, run_id).await?))
}

// ---------------------------------------------------------------- bookmark sync

pub async fn sync(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
    ApiJson(req): ApiJson<SyncRequest>,
) -> AppResult<Json<SyncResponse>> {
    owned_run(&state.db, run_id, teacher.id()).await?;
    let (results, ended_at) = sync_ops(&state.db, run_id, Actor::Teacher, &req.ops).await?;
    Ok(Json(SyncResponse {
        results,
        events: run_events(&state.db, run_id, None).await?,
        ended_at,
    }))
}

// ---------------------------------------------------------------- 課後補寫

#[derive(Debug, Deserialize)]
pub struct ReviewRequest {
    pub activity_step_id: Option<i64>,
    #[serde(default)]
    pub behaviors: Vec<String>,
    pub handling: Option<String>,
    #[serde(default)]
    pub followup_text: String,
}

pub async fn review(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((run_id, device_event_id)): ApiPath<(i64, String)>,
    ApiJson(req): ApiJson<ReviewRequest>,
) -> AppResult<Json<RecordEvent>> {
    let run = owned_run(&state.db, run_id, teacher.id()).await?;
    let behaviors = normalize_behaviors(&req.behaviors)
        .map_err(|bad| AppError::bad_request(format!("學生可觀察行為「{bad}」不正確。")))?;
    let handling = req.handling.filter(|h| !h.trim().is_empty());
    if let Some(h) = &handling {
        if !valid_handling(h) {
            return Err(AppError::bad_request(format!("處理方式「{h}」不正確。")));
        }
    }
    let followup_text = req.followup_text.trim().to_string();
    max_chars_400("補寫", &followup_text, MAX_FOLLOWUP_CHARS)?;
    if let Some(step_id) = req.activity_step_id {
        let ok = store::step_in_lesson(&state.db, step_id, run.lesson_id).await?;
        if !ok {
            return Err(AppError::bad_request("活動歸屬只能選這個課例的教案步驟。"));
        }
    }

    let mut tx = state.db.begin().await?;
    let ev = store::review_state(&mut tx, run_id, &device_event_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這個書籤。"))?;
    if ev.deleted {
        return Err(AppError::Conflict("這個書籤已刪除。".into()));
    }
    let before = json!({
        "activity_step_id": ev.activity_step_id, "behaviors": ev.behaviors,
        "handling": ev.handling, "followup_text": ev.followup_text,
    });
    let after = json!({
        "activity_step_id": req.activity_step_id, "behaviors": behaviors,
        "handling": handling, "followup_text": followup_text,
    });
    if before != after {
        store::update_review(
            &mut tx,
            ev.id,
            req.activity_step_id,
            &behaviors,
            handling.as_deref(),
            &followup_text,
        )
        .await?;
        store::insert_review_revision(&mut tx, ev.id, &before, &after).await?;
    }
    tx.commit().await?;
    let event = store::event_by_id(&state.db, ev.id).await?;
    Ok(Json(event))
}

// ---------------------------------------------------------------- QR pairing

#[derive(Debug, Serialize)]
pub struct Pairing {
    pub pairing_id: i64,
    /// Shown once (inside the QR code); only its SHA-256 is stored.
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

pub async fn create_pairing(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
) -> AppResult<Json<Pairing>> {
    let run = owned_run(&state.db, run_id, teacher.id()).await?;
    if run.ended_at.is_some() {
        return Err(AppError::Conflict(
            "本節課已結束，不能再配對遙控器。".into(),
        ));
    }
    let code = new_token();
    let mut tx = state.db.begin().await?;
    // Only the newest QR code works: showing a new one retires the old ones.
    store::revoke_unused_pairings(&mut tx, run_id).await?;
    let (pairing_id, expires_at) =
        store::insert_pairing(&mut tx, run_id, &sha256_hex(&code), PAIRING_MINUTES as i32).await?;
    tx.commit().await?;
    Ok(Json(Pairing {
        pairing_id,
        code,
        expires_at,
    }))
}

/// Revokes unused QR codes and every paired remote of the run.
pub async fn revoke_pairing(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(run_id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    owned_run(&state.db, run_id, teacher.id()).await?;
    let mut tx = state.db.begin().await?;
    let pairings = store::revoke_unused_pairings(&mut tx, run_id)
        .await?
        .rows_affected();
    let remotes = store::revoke_remotes(&mut tx, run_id)
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(Json(json!({
        "ok": true,
        "revoked_pairings": pairings,
        "revoked_remotes": remotes,
    })))
}
