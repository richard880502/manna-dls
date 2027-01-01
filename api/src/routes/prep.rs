//! 備課對話 endpoints (docs/API.md「Phase 2.6：備課對話」): sessions, their turns (all run in the
//! background; the page polls `GET /api/prep-sessions/:id`), the context PATCH, the hard
//! delete and the 教學套件 and 課堂活動 downloads. Every session belongs to one teacher; anyone
//! else's id is a 404.

use axum::extract::{Multipart, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audit::{events, log_usage};
use crate::auth::AuthTeacher;
use crate::blind;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::materials::exam;
use crate::materials::store::MSG_BAD_SELECTION;
use crate::materials::store::{self as material_store, MaterialRow};
use crate::materials::{ocr, photo, PastedMaterial, MSG_NO_TEXT};
use crate::memory;
use crate::prep::kit::{self, KitWorksheet};
use crate::prep::plan_ask::{AskPart, PartAnswer};
use crate::prep::plan_save::SavePart;
use crate::prep::run::{self, TurnInput};
use crate::prep::selfcheck::{self, SiopCheck};
use crate::prep::store::{self, Session, SessionRow, Summary};
use crate::prep::{
    ActivityPlan, SessionOptions, TurnKind, AUTO_TITLE_CHARS, MAX_REQUEST_CHARS, MAX_TITLE_CHARS,
    MAX_TOPIC_CHARS, STATUS_RUNNING,
};
use crate::request_images as prep_images;
use crate::routes::http::{download, sandboxed};
use crate::routes::upload::{single_file, upload_slot};
use crate::serde_support::double_option;
use crate::teaching_context::{owned_class, owned_unit};
use crate::text::clip_chars;
use crate::unit_core;
use crate::validation::max_chars_400;
use crate::worksheet::ai as ws_ai;
use crate::worksheet::examples;
use crate::worksheet::export;
use crate::worksheet::safe_filename;
use crate::worksheet::store as ws_store;
use crate::worksheet::template::extract as tpl_extract;
use crate::worksheet::template::store as tpl_store;
use crate::worksheet::thumbnail as ws_thumbnail;
use crate::worksheet::{
    still_hold, Output, PatternAsk, RealExample, MSG_NEED_PATTERN, MSG_NEED_WORDS,
};
use crate::AppState;

const MSG_KIND: &str =
    "kind 需為 worksheet、assessment、comprehension、tiered、kit、vocabulary、pattern、activity、resources 或 chat。";
const MSG_LEGACY_KIND: &str = "「直接問」和「修改學習單」已經合併成對話：請用 kind = chat。";
const MSG_NOT_KIT: &str = "這一輪不是教學套件，沒有教學套件可以下載。";
const MSG_KIT_RUNNING: &str = "教學套件還在產生，好了之後再下載。";
const MSG_KIT_EMPTY: &str = "這個教學套件沒有完成，沒有內容可以下載。請按「再試一次」。";
const MSG_KIT_FORMAT: &str = "format 需為 docx。";
const MSG_NOT_ACTIVITY: &str = "這一輪不是課堂活動，沒有課堂活動可以下載。";
const MSG_ACTIVITY_RUNNING: &str = "課堂活動還在產生，好了之後再下載。";
const MSG_ACTIVITY_EMPTY: &str = "這個課堂活動沒有完成，沒有內容可以下載。請按「再試一次」。";
const MSG_NEEDS_MATERIAL: &str = "這個動作需要教材：請上傳檔案、從教材庫選，或貼上課文。";
const MSG_NEEDS_MATERIAL_OR_TOPIC: &str = "找教學資源需要教材或主題。";
const MSG_NEEDS_REQUEST: &str = "請寫下你想問或想改的內容。";
const MSG_MATERIAL_DELETED: &str = "這個備課對話的教材已經刪除了，請開一個新的備課對話。";
const MSG_TIERED_MOVED: &str =
    "差異化學習單改成在做好的學習單上按「差異化學習單」：先做一份一般版。";
const MSG_SAMPLE_KIND: &str = "範本只適用於完整學習單";
const MSG_SAMPLE_DELETED: &str = "原本的學習單檔案已經刪除，無法重試；請重新上傳。";

#[derive(Debug, Serialize)]
pub struct SessionList {
    pub sessions: Vec<Summary>,
}

pub async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<SessionList>> {
    Ok(Json(SessionList {
        sessions: store::list(&state.db, teacher.id()).await?,
    }))
}

/// A kind the server makes turns of. `ask` and `revise` were replaced by `chat`: earlier turns
/// still load, but no new ones are made.
fn check_kind(kind: &str) -> AppResult<TurnKind> {
    let Some(kind) = TurnKind::parse(kind) else {
        return Err(AppError::bad_request(MSG_KIND));
    };
    if matches!(kind, TurnKind::Ask | TurnKind::Revise) {
        return Err(AppError::bad_request(MSG_LEGACY_KIND));
    }
    if kind == TurnKind::Tiered {
        return Err(AppError::bad_request(MSG_TIERED_MOVED));
    }
    Ok(kind)
}

/// A 單字學習單 needs the words it teaches, a 句型學習單 its pattern and the confirmed rule.
fn check_words(kind: TurnKind, options: &SessionOptions) -> AppResult<()> {
    if kind == TurnKind::Vocabulary && options.words.is_empty() {
        return Err(AppError::bad_request(MSG_NEED_WORDS));
    }
    if kind == TurnKind::Pattern {
        let missing = options
            .pattern
            .as_ref()
            .map_or(Some(MSG_NEED_PATTERN), PatternAsk::missing);
        if let Some(message) = missing {
            return Err(AppError::bad_request(message));
        }
    }
    Ok(())
}

fn check_request(request: &str) -> AppResult<String> {
    let request = request.trim();
    max_chars_400("內容", request, MAX_REQUEST_CHARS)?;
    Ok(request.to_string())
}

/// The request a turn records: the teacher's words, or the chip's label.
fn request_or_label(kind: TurnKind, request: String) -> String {
    if request.is_empty() {
        kind.label().to_string()
    } else {
        request
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateSession {
    pub kind: String,
    pub request: Option<String>,
    pub material_id: Option<i64>,
    pub material: Option<PastedMaterial>,
    pub topic: Option<String>,
    pub class_id: Option<i64>,
    /// 「這是哪個單元的？」: the teacher's unit, whose 單元想法 (CoRe) the worksheets made in the
    /// conversation are designed with. Optional.
    pub unit_id: Option<i64>,
    pub template_id: Option<i64>,
    /// A worksheet sample (one of the teacher's materials with text): its template is reused or
    /// extracted and becomes the session's template. `worksheet` only; ignored with
    /// `template_id`.
    pub template_material_id: Option<i64>,
    /// 出題選項, passed into every worksheet the session makes.
    pub options: Option<SessionOptions>,
    /// Which page started the session (`home` or `create`), for the research log only. Anything
    /// else (another string, another type) is ignored, never an error.
    pub entry: Option<serde_json::Value>,
}

/// The entries the usage log records; any other value is dropped.
fn known_entry(entry: Option<&serde_json::Value>) -> Option<&'static str> {
    match entry.and_then(|e| e.as_str()).map(str::trim) {
        Some("home") => Some("home"),
        Some("create") => Some("create"),
        _ => None,
    }
}

/// Options checked with the worksheet settings' rules (400 with their message).
fn checked_options(options: Option<SessionOptions>) -> AppResult<SessionOptions> {
    options
        .unwrap_or_default()
        .normalised()
        .map_err(AppError::bad_request)
}

/// Fills in the source of the picks among `options` (`known`: the conversation's own).
async fn resolve_examples(
    db: &sqlx::PgPool,
    options: &mut SessionOptions,
    known: &[RealExample],
) -> AppResult<()> {
    let pattern = options.pattern.as_ref().map(|p| p.pattern.clone());
    examples::resolve(db, &mut options.real_examples, known, pattern.as_deref()).await
}

/// A library material the session can work with: the teacher's own or a platform one, with
/// extracted text.
/// A worksheet sample (照我的學習單做) and whether its OCR is still running: such a sample is
/// waited for (docs/API.md「Phase 2.10」); any other follows the rules of
/// `POST /api/worksheet-templates` (400 otherwise).
async fn sample_source(
    db: &sqlx::PgPool,
    teacher_id: i64,
    id: i64,
) -> AppResult<(MaterialRow, bool)> {
    // The teacher's own sample or a platform one (學習單範本).
    let row = material_store::readable_or_400(db, id, teacher_id).await?;
    if ocr::is_open(&row.ocr_status) {
        return Ok((row, true));
    }
    Ok((tpl_extract::source(db, teacher_id, id).await?, false))
}

async fn spawn_turn(
    state: &AppState,
    teacher: &AuthTeacher,
    session: SessionRow,
    kind: TurnKind,
    request: &str,
    worksheet_id: Option<i64>,
    image_ids: &[i64],
) -> AppResult<i64> {
    let comparison = blind::for_session(&state.db, session.id).await?;
    // On the heap: the turn's future is large, and wrapping it in the pin's scope would copy it
    // onto the stack of the request's task.
    let now = Box::pin(spawn_turn_now(
        state,
        teacher,
        session,
        kind,
        request,
        worksheet_id,
        image_ids,
        &comparison,
    ));
    match &comparison {
        blind::Comparison::Compared { settings, .. } => {
            state.ai.compared(settings).scope(now).await
        }
        _ => now.await,
    }
}

/// The turn itself, run inside the compared model's pin when the session has one (#615).
#[allow(clippy::too_many_arguments)]
async fn spawn_turn_now(
    state: &AppState,
    teacher: &AuthTeacher,
    session: SessionRow,
    kind: TurnKind,
    request: &str,
    worksheet_id: Option<i64>,
    image_ids: &[i64],
    comparison: &blind::Comparison,
) -> AppResult<i64> {
    // A worksheet turn follows the session's template; it waits while that is extracting.
    let template_id = if kind == TurnKind::Worksheet {
        session.template_id
    } else {
        None
    };
    // With the AI queue on, the turn's job is made in the same transaction as the turn.
    let queue =
        (state.config.ai_queue_enabled && run::queued_kind(kind)).then_some(store::QueueTurn {
            max_queued: state.config.ai_max_queued_per_teacher,
            track: teacher.track(),
            worksheet_id,
            ai_settings: state.ai.active().settings(),
        });
    let turn = store::start_turn(&state.db, session.id, kind, request, template_id, queue).await?;
    blind::mark_turn(&state.db, turn.id, comparison).await?;
    // The pictures belong to the turn before it runs (the run reads them).
    if let Err(e) = prep_images::attach_to_turn(&state.db, image_ids, turn.id).await {
        let message = e
            .user_message()
            .unwrap_or("附上的圖片沒有存好，這次沒有送出。")
            .to_string();
        store::finish(&state.db, turn.id, Err(message)).await?;
        return Err(e);
    }
    let mut payload =
        json!({ "session_id": session.id, "turn_id": turn.id, (events::KEY_KIND): kind });
    match comparison {
        blind::Comparison::Compared { .. } => payload["compared"] = json!(true),
        blind::Comparison::Excluded => payload["blind_excluded"] = json!(true),
        blind::Comparison::None => {}
    }
    // The teacher's first message: what starts a conversation, made by hand or on opening a
    // worksheet (`prep_session_created.auto`).
    if turn.seq == 1 {
        payload["first"] = json!(true);
    }
    if let Some(template_id) = template_id {
        payload[events::KEY_TEMPLATE_ID] = json!(template_id);
    }
    // The worksheet the turn changes (or, for differentiation, starts from).
    if let Some(w) = worksheet_id {
        payload["worksheet_id"] = json!(w);
    }
    if !image_ids.is_empty() {
        payload["images"] = json!(image_ids.len());
    }
    log_usage(&state.db, teacher.id(), events::PREP_TURN_CREATED, payload).await?;
    let turn_id = turn.id;
    run::start(
        state,
        TurnInput {
            turn,
            session,
            track: teacher.track().to_string(),
            worksheet_id,
        },
    )
    .await?;
    Ok(turn_id)
}

/// What the teacher typed may state a lasting preference: Manna may offer to remember it (only a
/// suggestion, in the background, when the research switch is on).
async fn offer_habit(
    state: &AppState,
    teacher: &AuthTeacher,
    source: memory::Source,
    typed: bool,
    text: &str,
) {
    if typed {
        memory::detect::spawn(state, teacher.id(), source, text).await;
    }
}

pub async fn create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<CreateSession>,
) -> AppResult<(StatusCode, Json<Session>)> {
    let db = &state.db;
    let kind = check_kind(req.kind.trim())?;
    // The worksheet sample (照我的學習單做); a template given as well wins.
    let sample_id = req
        .template_material_id
        .filter(|_| req.template_id.is_none());
    if sample_id.is_some() && kind != TurnKind::Worksheet {
        return Err(AppError::bad_request(MSG_SAMPLE_KIND));
    }
    let request = check_request(req.request.as_deref().unwrap_or_default())?;
    let mut options = checked_options(req.options.clone())?;
    check_words(kind, &options)?;
    resolve_examples(db, &mut options, &[]).await?;
    let topic = req
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    max_chars_400(
        "主題",
        topic.as_deref().unwrap_or_default(),
        MAX_TOPIC_CHARS,
    )?;
    let pasted = req
        .material
        .as_ref()
        .filter(|m| !m.text.trim().is_empty() || m.title.is_some());
    let has_material = req.material_id.is_some() || pasted.is_some();
    match kind {
        TurnKind::Chat if request.is_empty() => {
            return Err(AppError::bad_request("請寫下你想問 Manna 的問題。"))
        }
        TurnKind::Resources if !has_material && topic.is_none() => {
            return Err(AppError::bad_request(MSG_NEEDS_MATERIAL_OR_TOPIC))
        }
        TurnKind::Chat | TurnKind::Resources => {}
        TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Activity
        | TurnKind::Ask
        | TurnKind::Revise
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Vocabulary
        | TurnKind::Pattern
        | TurnKind::Kit => {
            if !has_material {
                return Err(AppError::bad_request(MSG_NEEDS_MATERIAL));
            }
        }
    }
    if let Some(class_id) = req.class_id {
        owned_class(db, class_id, teacher.id()).await?;
    }
    if let Some(unit_id) = req.unit_id {
        owned_unit(db, unit_id, teacher.id()).await?;
    }
    if let Some(template_id) = req.template_id {
        tpl_store::ready_for_use(db, teacher.id(), template_id).await?;
    }
    let sample = match sample_id {
        Some(id) => Some(sample_source(db, teacher.id(), id).await?),
        None => None,
    };
    // A library material wins over pasted text (which is then not stored), as for worksheets.
    let material: Option<MaterialRow> = match (req.material_id, pasted) {
        (Some(id), _) => Some(material_store::usable_text(db, id, teacher.id()).await?),
        (None, Some(p)) => {
            let title = p.title.as_deref().unwrap_or_default().trim();
            let row = material_store::create_text(db, teacher.id(), title, "", &p.text).await?;
            if !row.has_paragraphs() {
                return Err(AppError::bad_request(MSG_NO_TEXT));
            }
            Some(row)
        }
        (None, None) => None,
    };
    // 只選要用的段落 needs a library material whose paragraphs have these ids.
    if !options.paragraph_ids.is_empty() {
        match &material {
            Some(row) => material_store::check_selection(row, &options.paragraph_ids)?,
            None => return Err(AppError::bad_request(MSG_BAD_SELECTION)),
        };
    }
    let typed = !request.is_empty();
    let request = request_or_label(kind, request);
    let title = match (&material, &topic) {
        (Some(m), _) if !m.title.trim().is_empty() => title_from(m, &options.paragraph_ids),
        (_, Some(t)) => clip_chars(t, MAX_TITLE_CHARS - 1),
        _ => clip_chars(&request, AUTO_TITLE_CHARS),
    };
    // The sample's template: the newest ready one made from it (or one still extracting),
    // otherwise a new one, inserted and extracted exactly as `POST /api/worksheet-templates`.
    // A sample still being read by OCR gets a new template (or one already waiting for it)
    // that is extracted once the OCR is done; the turn waits for it as for any extraction.
    let (template_id, extraction) = match sample {
        Some((m, after_ocr)) => {
            tpl_extract::expire_stale(&state, teacher.id()).await?;
            let reusable = if after_ocr {
                tpl_store::extracting_for_material(db, teacher.id(), m.id).await?
            } else {
                tpl_store::reusable_for_material(db, teacher.id(), m.id).await?
            };
            match reusable {
                Some(t) => (Some(t.id), None),
                None => {
                    let title = tpl_extract::default_title(&m.title);
                    let t = tpl_store::insert(db, teacher.id(), &title, m.id).await?;
                    // `None`: the text comes from the OCR.
                    let text = (!after_ocr).then_some(m.text);
                    (Some(t.id), Some((t, text)))
                }
            }
        }
        None => (req.template_id, None),
    };
    let made = async {
        let session = store::insert(
            db,
            store::NewSession {
                teacher_id: teacher.id(),
                title: &title,
                material_id: material.as_ref().map(|m| m.id),
                topic: topic.as_deref(),
                class_id: req.class_id,
                template_id,
                options: &options,
                entry: known_entry(req.entry.as_ref()),
                source_worksheet_id: None,
                unit_id: req.unit_id,
            },
        )
        .await?;
        blind::assign(db, session.id, teacher.id()).await?;
        if let Some(c) = req.class_id {
            let _ = tokio::time::timeout(
                std::time::Duration::from_millis(500),
                crate::memory::class_store::prepare(&state, teacher.id(), c),
            )
            .await;
        }
        log_usage(
            db,
            teacher.id(),
            "prep_session_created",
            json!({
                "session_id": session.id, "kind": kind, "material_id": session.material_id,
                "class_id": session.class_id, "unit_id": session.unit_id,
                "template_id": session.template_id,
                "template_material_id": sample_id,
                "entry": known_entry(req.entry.as_ref()),
                "ui_version": crate::prep::HOME_UI_VERSION,
            }),
        )
        .await?;
        if let Some((t, _)) = &extraction {
            log_usage(
                db,
                teacher.id(),
                "worksheet_template_created",
                json!({ "template_id": t.id, "material_id": t.source_material_id,
                        "prep_session_id": session.id }),
            )
            .await?;
        }
        let id = session.id;
        let turn_id = spawn_turn(&state, &teacher, session, kind, &request, None, &[]).await?;
        let source = memory::Source::PrepTurn {
            session_id: id,
            turn_id,
            entry: known_entry(req.entry.as_ref()),
        };
        offer_habit(&state, &teacher, source, typed, &request).await;
        // Read the answer before the extraction starts (a fast one could otherwise finish first).
        store::session(&state, id).await
    }
    .await;
    // The template exists either way: its extraction always runs.
    match extraction {
        Some((t, Some(text))) => tpl_extract::start(&state, &t, text).await,
        Some((t, None)) => tpl_extract::spawn_after_ocr(&state, &t),
        None => {}
    }
    Ok((StatusCode::CREATED, Json(made?)))
}

/// Where a worksheet made outside a conversation came from, for the usage log of the
/// conversation opened for it: 逐步設計 (`stepwise`, its lesson), 初稿檢核 (`draft_review`, the
/// draft and the version converted), or how else it was made (`direct`, `community_remix`).
async fn worksheet_source(
    db: &sqlx::PgPool,
    ws: &ws_store::Worksheet,
) -> AppResult<serde_json::Value> {
    let entry: Option<String> = sqlx::query_scalar("SELECT entry FROM worksheets WHERE id = $1")
        .bind(ws.id)
        .fetch_one(db)
        .await?;
    Ok(match entry.as_deref() {
        Some("lesson") => {
            let unit_id: Option<i64> = match ws.lesson_id {
                Some(lesson) => {
                    sqlx::query_scalar("SELECT unit_id FROM lessons WHERE id = $1")
                        .bind(lesson)
                        .fetch_optional(db)
                        .await?
                }
                None => None,
            };
            json!({ "source": "stepwise", "source_id": ws.lesson_id, "lesson_id": ws.lesson_id,
                    "unit_id": unit_id, "sop_version_id": ws.source_sop_version_id })
        }
        Some("draft_review") => {
            let review: Option<(i64, i32, Option<i64>)> = sqlx::query_as(
                "SELECT c.review_id, c.version_no, r.unit_id
                   FROM draft_review_conversions c JOIN draft_reviews r ON r.id = c.review_id
                  WHERE c.worksheet_id = $1 ORDER BY c.id DESC LIMIT 1",
            )
            .bind(ws.id)
            .fetch_optional(db)
            .await?;
            let (review_id, version_no, unit_id) = match review {
                Some((id, v, u)) => (Some(id), Some(v), u),
                None => (None, None, None),
            };
            json!({ "source": "draft_review", "source_id": review_id, "review_id": review_id,
                    "review_version_no": version_no, "unit_id": unit_id })
        }
        other => json!({ "source": other.unwrap_or("unknown"), "source_id": null,
                         "lesson_id": ws.lesson_id }),
    })
}

/// `Ok(None)` for a 404, any other error as it is.
fn found<T>(r: AppResult<T>) -> AppResult<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(AppError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `POST /api/worksheets/:id/prep-session` (opening a worksheet, #345): the conversation of a
/// worksheet made outside one (逐步設計, 初稿檢核, …), made the first time the worksheet is opened: 201 with
/// `{ session_id, created: true }`, then 200 with the same conversation. It starts from the
/// worksheet (its title, its library material, its class) and has no turn; its pane shows the
/// worksheet and the chat changes it. A worksheet made in a conversation answers with that one.
/// Owner only (404 for anyone else's worksheet).
pub async fn open_for_worksheet(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(worksheet_id): ApiPath<i64>,
) -> AppResult<(StatusCode, Json<store::Opened>)> {
    let db = &state.db;
    let ws = ws_store::owned(db, worksheet_id, teacher.id()).await?;
    // Already in a conversation that is still there: that one, nothing to read or log.
    if let Some(id) = ws.prep_session_id {
        if store::owned(db, id, teacher.id()).await.is_ok() {
            let opened = store::Opened {
                session_id: id,
                created: false,
            };
            return Ok((StatusCode::OK, Json(opened)));
        }
    }
    // A material or class the teacher can no longer use is left out (404 only).
    let material_id = match ws.material.source.material_id {
        Some(id) => found(material_store::readable(db, id, teacher.id()).await)?.map(|m| m.id),
        None => None,
    };
    let class_id = match ws.class_id {
        Some(id) => found(owned_class(db, id, teacher.id()).await)?.map(|c| c.id),
        None => None,
    };
    let title = [ws.title.trim(), ws.material.title.trim()]
        .into_iter()
        .find(|t| !t.is_empty())
        .map_or_else(
            || "學習單".to_string(),
            |t| clip_chars(t, MAX_TITLE_CHARS - 1),
        );
    let unit_id = unit_core::unit_of_worksheet(db, ws.id).await?;
    // A deleted unit is left out, like a class that is gone.
    let unit_id = match unit_id {
        Some(id) => found(owned_unit(db, id, teacher.id()).await)?.map(|u| u.id),
        None => None,
    };
    let mut log = worksheet_source(db, &ws).await?;
    log["worksheet_id"] = json!(ws.id);
    // 逐步設計 and 初稿檢核 already name their source's unit.
    if log.get("unit_id").is_none() {
        log["unit_id"] = json!(unit_id);
    }
    log["material_id"] = json!(material_id);
    log["class_id"] = json!(class_id);
    log["entry"] = json!("worksheet");
    // The conversation is made when the worksheet is opened (#345), not by a button the teacher
    // pressed; `auto` tells it from a conversation the teacher started, whose first turn is logged
    // with `first`.
    log["auto"] = json!(true);
    log["ui_version"] = json!(5);
    let opened = store::open_for_worksheet(
        db,
        store::ForWorksheet {
            teacher_id: teacher.id(),
            worksheet_id: ws.id,
            title: &title,
            material_id,
            class_id,
            unit_id,
            log,
        },
    )
    .await?;
    let status = if opened.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(opened)))
}

/// Before a new `worksheet` turn: a session template whose extraction failed is extracted
/// again (like `POST /api/worksheet-templates/:id/retry`), so that 「再試一次」 retries it. The
/// template's material, to start the job with once the turn is open; `None` when nothing is
/// to be retried.
async fn template_to_retry(
    state: &AppState,
    teacher_id: i64,
    session: &SessionRow,
) -> AppResult<Option<(i64, String)>> {
    let db = &state.db;
    let Some(template_id) = session.template_id else {
        return Ok(None);
    };
    tpl_extract::expire_stale(state, teacher_id).await?;
    let Some(t) = tpl_store::find(db, template_id, teacher_id).await? else {
        return Ok(None);
    };
    // A platform template is retried by its admins, never from a teacher's session.
    if t.status != tpl_store::STATUS_FAILED || t.is_platform() {
        return Ok(None);
    }
    let Some(material_id) = t.source_material_id else {
        return Err(AppError::bad_request(MSG_SAMPLE_DELETED));
    };
    let material = tpl_extract::source(db, teacher_id, material_id).await?;
    Ok(Some((template_id, material.text)))
}

pub async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Session>> {
    store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(store::session(&state, id).await?))
}

#[derive(Debug, Deserialize)]
pub struct PatchSession {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub class_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    pub template_id: Option<Option<i64>>,
    /// Replaces all the options; `null` clears them.
    #[serde(default, deserialize_with = "double_option")]
    pub options: Option<Option<SessionOptions>>,
}

pub async fn patch(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<PatchSession>,
) -> AppResult<Json<Session>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    let title = match req.title.as_deref().map(str::trim) {
        Some("") => return Err(AppError::bad_request("標題不能是空的。")),
        Some(t) => {
            max_chars_400("標題", t, MAX_TITLE_CHARS)?;
            Some(t)
        }
        other => other,
    };
    if let Some(Some(class_id)) = req.class_id {
        owned_class(db, class_id, teacher.id()).await?;
    }
    if let Some(Some(template_id)) = req.template_id {
        tpl_store::ready_for_use(db, teacher.id(), template_id).await?;
    }
    // 只選要用的段落 changes only through `PUT …/material-selection`: a PATCH of the options
    // keeps what is stored.
    let options = match req.options {
        Some(o) => {
            let mut checked = checked_options(o)?;
            let current = store::session_row(db, id).await?.options.0;
            let same = checked.pattern.as_ref().map(|p| &p.pattern)
                == current.pattern.as_ref().map(|p| &p.pattern);
            let known = still_hold(&current.real_examples, same);
            resolve_examples(db, &mut checked, &known).await?;
            checked.paragraph_ids = current.paragraph_ids;
            Some(checked)
        }
        None => None,
    };
    store::update(
        db,
        id,
        title,
        req.class_id,
        req.template_id,
        options.as_ref(),
    )
    .await?;
    Ok(Json(store::session(&state, id).await?))
}

/// The title of a conversation about the paragraphs `selected` of a material.
fn title_from(material: &MaterialRow, selected: &[String]) -> String {
    let section = exam::section_label(&material.paragraphs.0, selected);
    let title = exam::title_with_section(&material.title, section.as_deref());
    clip_chars(&title, MAX_TITLE_CHARS - 1)
}

#[derive(Debug, Deserialize)]
pub struct MaterialSelection {
    /// The paragraph ids (of the session's material) the turns work with; `null` or empty =
    /// all of them.
    pub paragraph_ids: Option<Vec<String>>,
}

/// `PUT /api/prep-sessions/:id/material-selection`: 只選要用的段落. Stored in the session's
/// options; the material itself is not changed. The turns after this one (and 重新產生) use it.
pub async fn put_material_selection(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<MaterialSelection>,
) -> AppResult<Json<Session>> {
    let db = &state.db;
    let row = store::owned(db, id, teacher.id()).await?;
    let Some(material_id) = row.material_id else {
        return Err(AppError::bad_request("這個備課對話沒有教材。"));
    };
    let ids = crate::worksheet::material::clean_selection(
        req.paragraph_ids.as_deref().unwrap_or_default(),
    )
    .map_err(AppError::bad_request)?
    .unwrap_or_default();
    let material = material_store::readable_or_400(db, material_id, teacher.id()).await?;
    let total = material.paragraphs.0.len();
    let known = material_store::check_selection(&material, &ids)?;
    let mut options = row.options.0.clone();
    // A title the teacher has not changed follows the 大題.
    let title = (row.title == title_from(&material, &options.paragraph_ids))
        .then(|| title_from(&material, &ids));
    options.paragraph_ids = ids;
    store::update(db, id, title.as_deref(), None, None, Some(&options)).await?;
    log_usage(
        db,
        teacher.id(),
        "prep_material_selection",
        json!({
            "session_id": id, "material_id": material_id, "total": total,
            "selected": if options.paragraph_ids.is_empty() { total } else { known },
            "all": options.paragraph_ids.is_empty(),
        }),
    )
    .await?;
    Ok(Json(store::session(&state, id).await?))
}

pub async fn delete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<serde_json::Value>> {
    store::owned(&state.db, id, teacher.id()).await?;
    // The attached pictures leave the storage first; if that fails nothing is deleted.
    prep_images::purge_session(&state, id).await?;
    let worksheets = store::delete(&state.db, id, teacher.id()).await?;
    // Their kept previews go too; a failure there never undoes or blocks the delete.
    ws_thumbnail::forget_many(&state, &worksheets).await;
    Ok(Json(
        json!({ "ok": true, "worksheets_deleted": worksheets.len() }),
    ))
}

// ---------------------------------------------------------------- attached pictures

/// `POST /api/prep-sessions/:id/images` (multipart `file`): one picture for the next revise
/// request (PNG, JPEG or WebP, ≤ 5 MB). 201 with the picture; it is re-encoded as JPEG (≤ 1568
/// px) and waits to be named in `image_ids`.
pub async fn upload_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    mut form: Multipart,
) -> AppResult<(StatusCode, Json<prep_images::PrepImage>)> {
    store::owned(&state.db, id, teacher.id()).await?;
    state.storage()?;
    let _slot = upload_slot(&state).await?;
    // The type is checked before the body is read.
    let Some((filename, data)) = single_file(&mut form, photo::accept).await? else {
        return Err(AppError::bad_request("請選擇要附上的圖片。"));
    };
    let original = data.len();
    let image = prep_images::upload(&state, teacher.id(), id, &filename, data).await?;
    log_usage(
        &state.db,
        teacher.id(),
        "prep_image_uploaded",
        json!({ "session_id": id, "image_id": image.id, "original_bytes": original,
                "stored_bytes": image.bytes, "width": image.width, "height": image.height }),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(image)))
}

/// `GET /api/prep-sessions/:id/images/:image_id`: the picture (JPEG), to its teacher only.
pub async fn image_file(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, image_id)): ApiPath<(i64, i64)>,
) -> AppResult<Response> {
    store::owned(&state.db, id, teacher.id()).await?;
    let row = prep_images::find(&state.db, id, image_id).await?;
    let bytes = prep_images::bytes_of(&state, &row.storage_key).await?;
    sandboxed(Response::builder().status(StatusCode::OK))
        .header(axum::http::header::CACHE_CONTROL, "private, max-age=3600")
        .header(axum::http::header::VARY, "Authorization")
        .header(CONTENT_TYPE, prep_images::MIME)
        .header(axum::http::header::CONTENT_LENGTH, bytes.len())
        .body(axum::body::Body::from(bytes))
        .map_err(|e| AppError::Internal(e.into()))
}

/// `DELETE /api/prep-sessions/:id/images/:image_id`: a picture that was not sent yet (409 once
/// it is attached to a message).
pub async fn delete_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, image_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<serde_json::Value>> {
    store::owned(&state.db, id, teacher.id()).await?;
    prep_images::delete_pending(&state, id, image_id).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Debug, Deserialize)]
pub struct CreateTurn {
    pub kind: Option<String>,
    pub request: Option<String>,
    /// Pictures uploaded with `POST /api/prep-sessions/:id/images` to send with this request
    /// (at most 2; only a chat message takes them).
    #[serde(default)]
    pub image_ids: Vec<i64>,
    /// `chat`: the target worksheet. `activity`: the worksheet the plan is made from.
    /// A worksheet of another session or teacher is a 404.
    pub worksheet_id: Option<i64>,
}

pub async fn create_turn(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateTurn>,
) -> AppResult<(StatusCode, Json<Session>)> {
    let db = &state.db;
    let session = store::owned(db, id, teacher.id()).await?;
    let request = check_request(req.request.as_deref().unwrap_or_default())?;
    store::refresh(&state, id).await?;
    let turns = store::turns(db, id).await?;
    let kind = match req.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => check_kind(k)?,
        // The bottom bar.
        None => TurnKind::Chat,
    };
    // Pictures go with a chat message only (the other turns do not read them).
    if !req.image_ids.is_empty() && kind != TurnKind::Chat {
        return Err(AppError::bad_request("只有對話的訊息可以附上圖片。"));
    }
    if req.worksheet_id.is_some() && !matches!(kind, TurnKind::Chat | TurnKind::Activity) {
        return Err(AppError::bad_request(
            "只有對話或課堂活動可以指定來源學習單。",
        ));
    }
    check_words(kind, &session.options.0)?;
    let image_ids = prep_images::check_ids(db, teacher.id(), id, &req.image_ids).await?;
    let has_material = session.material_id.is_some();
    let has_topic = session
        .topic
        .as_deref()
        .is_some_and(|t| !t.trim().is_empty());
    let mut worksheet_id = None;
    match kind {
        TurnKind::Chat if request.is_empty() => {
            return Err(AppError::bad_request(MSG_NEEDS_REQUEST))
        }
        TurnKind::Resources if !has_material && !has_topic => {
            return Err(AppError::bad_request(MSG_NEEDS_MATERIAL_OR_TOPIC))
        }
        // 依這份學習單做課堂活動 (#351): the plan reads that worksheet's material, so the
        // conversation needs none (one opened for a worksheet has none).
        TurnKind::Activity if req.worksheet_id.is_some() => {
            let wid = session_worksheet(db, teacher.id(), id, req.worksheet_id).await?;
            ws_ai::ensure_not_running(&state, wid, "做課堂活動").await?;
            worksheet_id = Some(wid);
        }
        TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Kit
        | TurnKind::Vocabulary
        | TurnKind::Pattern
        | TurnKind::Activity
            if !has_material =>
        {
            let had = turns
                .iter()
                .any(|t| !matches!(t.kind, TurnKind::Ask | TurnKind::Resources | TurnKind::Chat));
            return Err(AppError::bad_request(if had {
                MSG_MATERIAL_DELETED
            } else {
                MSG_NEEDS_MATERIAL
            }));
        }
        TurnKind::Chat => {
            // The worksheet asked for, which must be one of this session's; else the latest.
            worksheet_id = match req.worksheet_id {
                Some(_) => Some(session_worksheet(db, teacher.id(), id, req.worksheet_id).await?),
                None => store::revise_target(db, id).await?,
            };
        }
        TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Activity
        | TurnKind::Resources
        | TurnKind::Ask
        | TurnKind::Revise
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Vocabulary
        | TurnKind::Pattern
        | TurnKind::Kit => {}
    }
    if turns
        .iter()
        .any(|t| t.status == crate::prep::STATUS_RUNNING)
    {
        return Err(AppError::Conflict(store::MSG_BUSY.to_string()));
    }
    let retry = if kind == TurnKind::Worksheet {
        template_to_retry(&state, teacher.id(), &session).await?
    } else {
        None
    };
    // `None` when another request restarted it meanwhile: the turn waits for that one.
    let restarted = match &retry {
        Some((template_id, _)) => tpl_store::restart(db, *template_id).await?,
        None => None,
    };
    let typed = !request.is_empty();
    let request = request_or_label(kind, request);
    let made = async {
        if let Some(t) = &restarted {
            log_usage(
                db,
                teacher.id(),
                "worksheet_template_retried",
                json!({ "template_id": t.id, "run": t.extract_run, "prep_session_id": id }),
            )
            .await?;
        }
        let turn_id = spawn_turn(
            &state,
            &teacher,
            session,
            kind,
            &request,
            worksheet_id,
            &image_ids,
        )
        .await?;
        let source = memory::Source::PrepTurn {
            session_id: id,
            turn_id,
            entry: None,
        };
        offer_habit(&state, &teacher, source, typed, &request).await;
        // Read the answer before the extraction starts (a fast one could otherwise finish first).
        store::session(&state, id).await
    }
    .await;
    // The template was restarted either way: its extraction always runs.
    if let (Some(t), Some((_, text))) = (restarted, retry) {
        tpl_extract::start(&state, &t, text).await;
    }
    Ok((StatusCode::ACCEPTED, Json(made?)))
}

/// A worksheet of the conversation a turn names (`worksheet_id`): the teacher's, in this
/// conversation (made by it, or the one it was opened for) and not deleted; 404 otherwise.
async fn session_worksheet(
    db: &sqlx::PgPool,
    teacher_id: i64,
    session_id: i64,
    worksheet_id: Option<i64>,
) -> AppResult<i64> {
    let own: Option<i64> = match worksheet_id {
        Some(wid) => {
            sqlx::query_scalar(
                "SELECT id FROM worksheets
                  WHERE id = $1 AND teacher_id = $2 AND prep_session_id = $3
                    AND deleted_at IS NULL",
            )
            .bind(wid)
            .bind(teacher_id)
            .bind(session_id)
            .fetch_optional(db)
            .await?
        }
        None => None,
    };
    own.ok_or_else(|| AppError::not_found("找不到這份學習單。"))
}

// ---------------------------------------------------------------- 教學套件 and 課堂活動 downloads

/// The query of both downloads (`format` is DOCX or left out).
#[derive(Debug, Deserialize)]
pub struct KitQuery {
    pub format: Option<String>,
}

/// `GET /api/prep-sessions/:id/turns/:turn_id/kit?format=docx`: the kit as one DOCX (教學流程,
/// the student version of each level, 教師版). 404 for another teacher's session or a turn of
/// another session, 400 for a turn that is not a kit, 409 while it runs. A kit that failed is
/// exported with the part that succeeded (409 when neither did).
pub async fn kit(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
    ApiQuery(q): ApiQuery<KitQuery>,
) -> AppResult<Response> {
    let db = &state.db;
    let (session, turn) = export_turn(&state, &teacher, id, turn_id, &q).await?;
    if turn.kind != TurnKind::Kit {
        return Err(AppError::bad_request(MSG_NOT_KIT));
    }
    if turn.status == STATUS_RUNNING {
        return Err(AppError::Conflict(MSG_KIT_RUNNING.to_string()));
    }
    let plan: Option<ActivityPlan> = turn.plan();
    let worksheet = match turn.worksheet_id {
        Some(ws_id) => match ws_store::owned(db, ws_id, teacher.id()).await {
            Ok(ws) => Some((ws, ws_store::latest(db, ws_id).await?)),
            Err(AppError::NotFound(_)) => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    // A worksheet without questions (it could not start, or every level failed) is no part.
    let worksheet = worksheet.filter(|(_, v)| v.content.blocks.iter().any(|b| !b.items.is_empty()));
    if plan.is_none() && worksheet.is_none() {
        return Err(AppError::Conflict(MSG_KIT_EMPTY.to_string()));
    }
    let title = session.title.clone();
    let made = {
        let worksheet = worksheet.clone();
        let plan = plan.clone();
        tokio::task::spawn_blocking(move || {
            let ws = worksheet.as_ref().map(|(ws, v)| KitWorksheet {
                title: &ws.title,
                content: &v.content,
                material: Some(&ws.material),
                tiered: v
                    .content
                    .chosen
                    .as_ref()
                    .map_or(ws.settings.output, |c| c.settings.output)
                    == Output::Tiered,
            });
            kit::docx(&title, plan.as_ref(), ws)
        })
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??
    };
    let name = format!("{}_教學套件.docx", safe_filename(&session.title));
    log_usage(
        db,
        teacher.id(),
        "prep_kit_exported",
        json!({
            "session_id": id, "turn_id": turn_id,
            "worksheet_id": worksheet.as_ref().map(|(ws, _)| ws.id),
            "version_no": worksheet.as_ref().map(|(_, v)| v.version_no),
            "has_plan": plan.is_some(), "bytes": made.len(),
        }),
    )
    .await?;
    Ok(download(&name, export::DOCX_TYPE, made))
}

/// `GET /api/prep-sessions/:id/turns/:turn_id/activity?format=docx`: a 課堂活動 as one DOCX, the
/// same 教學流程 a 教學套件 starts with ([`kit::activity_docx`]). 404 for another teacher's
/// session or a turn of another session, 400 for a turn that is not a 課堂活動 (a kit's plan
/// comes with its kit), 409 while it runs or when it has no plan (it failed).
pub async fn activity(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
    ApiQuery(q): ApiQuery<KitQuery>,
) -> AppResult<Response> {
    let (session, turn) = export_turn(&state, &teacher, id, turn_id, &q).await?;
    if turn.kind != TurnKind::Activity {
        return Err(AppError::bad_request(MSG_NOT_ACTIVITY));
    }
    if turn.status == STATUS_RUNNING {
        return Err(AppError::Conflict(MSG_ACTIVITY_RUNNING.to_string()));
    }
    let plan: ActivityPlan = turn
        .plan()
        .ok_or_else(|| AppError::Conflict(MSG_ACTIVITY_EMPTY.to_string()))?;
    let title = session.title.clone();
    let made = tokio::task::spawn_blocking(move || kit::activity_docx(&title, &plan))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))??;
    let name = format!("{}_課堂活動.docx", safe_filename(&session.title));
    log_usage(
        &state.db,
        teacher.id(),
        "prep_activity_exported",
        json!({ "session_id": id, "turn_id": turn_id, "bytes": made.len() }),
    )
    .await?;
    Ok(download(&name, export::DOCX_TYPE, made))
}

/// The session and the turn a download asks for, the session brought up to date first: 404 for
/// another teacher's session or a turn of another session, 400 for a format other than DOCX.
async fn export_turn(
    state: &AppState,
    teacher: &AuthTeacher,
    id: i64,
    turn_id: i64,
    q: &KitQuery,
) -> AppResult<(SessionRow, store::TurnRow)> {
    let session = store::owned(&state.db, id, teacher.id()).await?;
    if q.format.as_deref().is_some_and(|f| f.trim() != "docx") {
        return Err(AppError::bad_request(MSG_KIT_FORMAT));
    }
    store::refresh(state, id).await?;
    let turn = store::turn_of(&state.db, id, turn_id).await?;
    Ok((session, turn))
}

// ---------------------------------------------------------------- SIOP 自我檢核

/// The turn `turn_id` of the teacher's session `id` (404 for another teacher's session or a
/// turn of another session), the session brought up to date first.
async fn own_turn(
    state: &AppState,
    teacher: &AuthTeacher,
    id: i64,
    turn_id: i64,
) -> AppResult<store::TurnRow> {
    store::owned(&state.db, id, teacher.id()).await?;
    store::refresh(state, id).await?;
    selfcheck::expire_stale(state, id).await?;
    store::turn_of(&state.db, id, turn_id).await
}

/// `GET /api/prep-sessions/:id/turns/:turn_id/siop-check`: the turn's latest SIOP 自我檢核
/// (the page polls it while it runs). 404 when the turn has none (or is not the teacher's).
pub async fn siop_check(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<SiopCheck>> {
    let turn = own_turn(&state, &teacher, id, turn_id).await?;
    let mut check = selfcheck::latest(&state.db, turn.id)
        .await?
        .ok_or_else(|| AppError::not_found(selfcheck::MSG_NO_CHECK))?;
    selfcheck::with_queue(&state, &mut check).await?;
    Ok(Json(check))
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/siop-check`: runs the turn's SIOP 自我檢核
/// again (再試一次, or after the worksheet was revised). 202 with the new run (`running`); 400
/// for a kind without a check; 409 while the turn is not `done` or a run of its check runs.
pub async fn rerun_siop_check(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
) -> AppResult<(StatusCode, Json<SiopCheck>)> {
    let turn = own_turn(&state, &teacher, id, turn_id).await?;
    let mut check = selfcheck::restart(&state, &turn).await?;
    selfcheck::with_queue(&state, &mut check).await?;
    log_usage(
        &state.db,
        teacher.id(),
        "siop_check_rerun",
        json!({ "session_id": id, "turn_id": turn_id, "run_no": check.run_no }),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(check)))
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/undo`: takes back everything a chat turn changed
/// in the worksheet, as one new version (`cause = "undo"`). Owner only (404 for anyone else's
/// session). 409 with a reason when a changed block was edited since, or the turn changed
/// nothing / was already undone. Answers with the updated turn.
pub async fn undo_turn(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<crate::prep::store::Turn>> {
    // `undo` checks the owner; `session` brings the turns up to date after it.
    crate::prep::chat::undo(&state, teacher.id(), id, turn_id).await?;
    let session = store::session(&state, id).await?;
    session
        .turns
        .into_iter()
        .find(|t| t.id == turn_id)
        .map(Json)
        .ok_or_else(|| AppError::not_found(store::MSG_TURN_NOT_FOUND))
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/plan/ask`: the teacher asks Manna about one part of
/// a 課堂活動 (issue #351 step 3) — a question, or a request to change that part. Manna answers and,
/// when asked to change it, proposes the part rewritten; nothing is saved by asking, the teacher
/// adopts the proposal with `PUT …/plan`. Owner only (404 for another teacher's session or a turn
/// of another session). 400 when the turn is not a 課堂活動, the part or the request is not usable,
/// or the model call fails; 409 while the turn is not done.
pub async fn ask_plan_part(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
    ApiJson(req): ApiJson<AskPart>,
) -> AppResult<Json<PartAnswer>> {
    let turn = own_turn(&state, &teacher, id, turn_id).await?;
    let session = store::owned(&state.db, id, teacher.id()).await?;
    Ok(Json(
        crate::prep::plan_ask::ask(&state, &session, &turn, &req).await?,
    ))
}

/// `PUT /api/prep-sessions/:id/turns/:turn_id/plan`: saves one part of a 課堂活動 the teacher
/// edited (issue #351) — the 學習目標, the 課前準備, one 教學步驟 or the 複習與評量. Owner only
/// (404 for another teacher's session or a turn of another session). 400 when the turn is not a
/// 課堂活動 or the edited part breaks a rule; 409 while the turn is not done, or when `before` is
/// not the part as it is now. Answers with the updated turn.
pub async fn save_plan_part(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
    ApiJson(req): ApiJson<SavePart>,
) -> AppResult<Json<store::Turn>> {
    own_turn(&state, &teacher, id, turn_id).await?;
    crate::prep::plan_save::save_part(&state.db, teacher.id(), turn_id, &req).await?;
    let session = store::session(&state, id).await?;
    session
        .turns
        .into_iter()
        .find(|t| t.id == turn_id)
        .map(Json)
        .ok_or_else(|| AppError::not_found(store::MSG_TURN_NOT_FOUND))
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/rating/shown`: records that the 滿意度調查 question
/// was first shown for this turn (#616). 200 with the rating; 404 for another teacher's session or
/// a turn of another session; 409 when the turn is not rateable.
pub async fn rating_shown(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<crate::prep::rating::Rating>> {
    Ok(Json(
        crate::prep::rating::shown(&state, teacher.id(), id, turn_id).await?,
    ))
}

/// `PUT /api/prep-sessions/:id/turns/:turn_id/rating`: saves the teacher's 滿意度 score, reasons
/// and comment (#616). 400 for a bad score, reason or comment; 404 / 409 as above.
pub async fn rating_save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
    ApiJson(body): ApiJson<crate::prep::rating::SaveRating>,
) -> AppResult<Json<crate::prep::rating::Rating>> {
    Ok(Json(
        crate::prep::rating::save(&state, teacher.id(), id, turn_id, body).await?,
    ))
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/rating/skip`: the teacher skips the 滿意度調查
/// for this turn (#616). 404 / 409 as above.
pub async fn rating_skip(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, turn_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<crate::prep::rating::Rating>> {
    Ok(Json(
        crate::prep::rating::skip(&state, teacher.id(), id, turn_id).await?,
    ))
}
