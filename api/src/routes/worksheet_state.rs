//! Worksheet read model: the state the editor loads (`WorksheetState`) and the projected
//! sheet of a version, shared by the worksheet routes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::application::worksheets::sop_sync as sync;
use crate::application::worksheets::synchronization::lesson_sop_diff;
use crate::error::{AppError, AppResult};
use crate::materials::exam_files::{self, MaterialExam};
use crate::progress::Progress;
use crate::worksheet::ai::{self as ws_ai, Job};
use crate::worksheet::assemble::{keep_original_text, overlay, project, Sheet};
use crate::worksheet::images::{self, WorksheetImages};
use crate::worksheet::store::{self, Summary, Worksheet};
use crate::worksheet::{Audience, Brief, Content, Level, Material, Settings};
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct SopSyncState {
    pub linked: bool,
    pub changes: usize,
}

/// The template a worksheet follows (「照我的版型」).
#[derive(Debug, Serialize)]
pub struct TemplateRef {
    pub id: i64,
    pub title: String,
    pub version_no: i32,
}

#[derive(Debug, Serialize)]
pub struct WorksheetState {
    #[serde(flatten)]
    pub summary: Summary,
    pub material: Material,
    /// Set while the material is a platform exam paper.
    pub material_exam: Option<MaterialExam>,
    pub settings: Settings,
    pub suggested: Settings,
    pub brief: Brief,
    pub versions_count: i64,
    pub saved_at: DateTime<Utc>,
    pub content: Content,
    pub jobs: Vec<Job>,
    pub running: bool,
    /// The steps of the latest run (docs/API.md「產生進度」); `null` for a run made before they
    /// were kept, or a worksheet never generated.
    pub progress: Option<Progress>,
    pub undoable: Vec<String>,
    pub sop_sync: SopSyncState,
    pub template: Option<TemplateRef>,
    /// 「教師的要求」 ("" when none).
    pub request: String,
    /// The pictures of the blocks' slots (docs/API.md「學習單的圖片」).
    pub images: WorksheetImages,
    /// 「改編自 …」: the shared worksheet this one was remixed from, while it is still shared and
    /// the 社群 switch is on; otherwise `null`.
    pub remixed_from: Option<crate::community::RemixSource>,
    /// 「改編自 …」 of a worksheet made by 挑大題合成: the shared worksheets it took blocks from
    /// that are still shared (empty otherwise).
    pub composed_from: Vec<crate::community::RemixSource>,
    /// 「來源」 of each block of a composed worksheet (docs/COMMUNITY.md); empty otherwise.
    pub block_sources: Vec<crate::community::compose::BlockSource>,
    /// The blocks whose original author shares something about them now (「打開原作者的說明」).
    pub explanations: Vec<crate::community::process::Explained>,
    /// 「回到初稿檢核」: the draft review this worksheet was converted from, while it still exists;
    /// otherwise `null`.
    pub draft_review: Option<crate::prep::draft_review::origin::DraftReviewRef>,
}

pub(crate) async fn state_of(state: &AppState, id: i64) -> AppResult<WorksheetState> {
    let ws = store::by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這份學習單。"))?;
    state_from(state, ws).await
}

/// [`state_of`] a worksheet already read.
pub(crate) async fn state_from(state: &AppState, ws: Worksheet) -> AppResult<WorksheetState> {
    let db = &state.db;
    let id = ws.id;
    let latest = store::latest(db, id).await?;
    let (jobs, running) = ws_ai::jobs(state, id).await?;
    let progress = ws_ai::progress(state, id, &jobs, running).await?;
    let sop_sync = match lesson_sop_diff(&state.db, &ws, &latest.content).await? {
        Some((_, _, changes)) => SopSyncState {
            linked: true,
            changes: sync::pending(&changes),
        },
        None => SopSyncState {
            linked: false,
            changes: 0,
        },
    };
    let template = match ws.template_id {
        Some(template_id) => {
            let title: Option<String> =
                sqlx::query_scalar("SELECT title FROM worksheet_templates WHERE id = $1")
                    .bind(template_id)
                    .fetch_optional(db)
                    .await?;
            title.map(|title| TemplateRef {
                id: template_id,
                title,
                version_no: ws.template_version_no.unwrap_or(1),
            })
        }
        None => None,
    };
    let latest_blocks: Vec<String> = latest.content.blocks.iter().map(|b| b.id.clone()).collect();
    Ok(WorksheetState {
        template,
        summary: store::summary_of(db, &ws, &latest).await?,
        versions_count: store::versions_count(db, id).await?,
        saved_at: latest.created_at,
        content: latest.content,
        undoable: store::undoable(db, id).await?,
        jobs,
        running,
        progress,
        sop_sync,
        material_exam: exam_files::of_material(
            db,
            ws.material.source.material_id,
            ws.material.source.section.clone(),
        )
        .await?,
        material: ws.material,
        settings: ws.settings,
        suggested: ws.suggested,
        brief: ws.brief,
        request: ws.request,
        images: images::states(state, id).await?,
        remixed_from: crate::community::remix_source(db, id).await?,
        composed_from: crate::community::compose::sources_of(db, id).await?,
        block_sources: crate::community::compose::block_sources(
            db,
            id,
            ws.teacher_id,
            &latest_blocks,
        )
        .await?,
        explanations: crate::community::process::explanations(db, id, &latest_blocks).await?,
        draft_review: crate::prep::draft_review::origin::of_worksheet(db, id, ws.teacher_id)
            .await?,
    })
}

#[derive(Debug, Default, Deserialize)]
pub struct SheetQuery {
    pub level: Option<String>,
    pub audience: Option<String>,
    pub format: Option<String>,
    /// The overlay teacher version (issue #289): the other version (basic | standard |
    /// advanced) this one is compared with; every support this version adds over it is marked
    /// and a summary card goes on top. Teacher sheets only.
    pub base: Option<String>,
    /// 「列印時附上課文」 (issue #544): `true` prints the reading text at the end of an export.
    pub with_text: Option<bool>,
}

pub(crate) fn sheet_for(ws: &Worksheet, content: &Content, q: &SheetQuery) -> AppResult<Sheet> {
    let level = match q.level.as_deref() {
        Some(l) => Level::parse(l)
            .ok_or_else(|| AppError::bad_request("level 需為 basic、standard 或 advanced。"))?,
        None => content.levels.first().copied().unwrap_or(Level::Standard),
    };
    if !content.levels.contains(&level) {
        return Err(AppError::bad_request(format!(
            "這份學習單沒有{}。",
            level.label()
        )));
    }
    let audience = match q.audience.as_deref() {
        Some(a) => Audience::parse(a)
            .ok_or_else(|| AppError::bad_request("audience 需為 student 或 teacher。"))?,
        None => Audience::Student,
    };
    let mut sheet = project(&ws.title, content, level, audience);
    if let Some(base) = q.base.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
        let base = Level::parse(base)
            .ok_or_else(|| AppError::bad_request("base 需為 basic、standard 或 advanced。"))?;
        if audience != Audience::Teacher {
            return Err(AppError::bad_request("疊加版只有教師版。"));
        }
        if base == level || !content.levels.contains(&base) {
            return Err(AppError::bad_request(
                "疊加版要拿這份學習單的另一個版本當底稿。",
            ));
        }
        overlay(&mut sheet, &ws.title, content, base);
    }
    keep_original_text(&mut sheet, content, &ws.material);
    if q.with_text == Some(true) {
        crate::worksheet::assemble::attach_text(&mut sheet, &ws.material);
    }
    Ok(sheet)
}

/// The sheet of an earlier version: its pictures are the rows it recorded (the current ones for
/// a version from before pictures were kept).
pub(crate) async fn sheet_of_version(
    state: &AppState,
    ws: &Worksheet,
    content: &Content,
    pictures: Option<&serde_json::Value>,
    q: &SheetQuery,
) -> AppResult<Sheet> {
    let mut sheet = sheet_for(ws, content, q)?;
    let slots = match pictures {
        Some(p) => images::of_version(&state.db, ws.id, p).await?,
        None => images::states(state, ws.id).await?.slots,
    };
    images::decorate(&mut sheet, content, &slots);
    Ok(sheet)
}
