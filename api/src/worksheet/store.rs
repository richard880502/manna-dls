//! Reading and writing worksheets. Versions are append-only: a save is a new row, and a save
//! that changes nothing adds none. Version numbers and dates are the server's.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Transaction};

use super::{Block, Brief, Content, Level, Material, Settings, WordExtra};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct Worksheet {
    pub id: i64,
    pub teacher_id: i64,
    pub lesson_id: Option<i64>,
    pub class_id: Option<i64>,
    pub title: String,
    pub entry: Option<String>,
    pub filename: String,
    pub material: Material,
    pub paragraph_seq: i32,
    pub settings: Settings,
    pub suggested: Settings,
    pub brief: Brief,
    pub source_sop_version_id: Option<i64>,
    pub generated: bool,
    /// The teacher's template this worksheet follows, and the version it uses.
    pub template_id: Option<i64>,
    pub template_version_no: Option<i32>,
    /// The 備課對話 that made this worksheet; cleared when it is deleted.
    pub prep_session_id: Option<i64>,
    /// The teacher's request (「教師的要求」, ≤2000), sent to every model call; "" when none.
    pub request: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct WorksheetRow {
    id: i64,
    teacher_id: i64,
    lesson_id: Option<i64>,
    class_id: Option<i64>,
    title: String,
    entry: Option<String>,
    filename: String,
    material: serde_json::Value,
    paragraph_seq: i32,
    settings: serde_json::Value,
    suggested: serde_json::Value,
    brief: serde_json::Value,
    source_sop_version_id: Option<i64>,
    generated: bool,
    template_id: Option<i64>,
    template_version_no: Option<i32>,
    prep_session_id: Option<i64>,
    request: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<WorksheetRow> for Worksheet {
    fn from(r: WorksheetRow) -> Self {
        // Stored documents were validated on the way in; an older shape still reads, with
        // defaults for whatever it lacks.
        Self {
            id: r.id,
            teacher_id: r.teacher_id,
            lesson_id: r.lesson_id,
            class_id: r.class_id,
            title: r.title,
            entry: r.entry,
            filename: r.filename,
            material: serde_json::from_value(r.material).unwrap_or_default(),
            paragraph_seq: r.paragraph_seq,
            settings: serde_json::from_value(r.settings).unwrap_or_default(),
            suggested: serde_json::from_value(r.suggested).unwrap_or_default(),
            brief: serde_json::from_value(r.brief).unwrap_or_default(),
            source_sop_version_id: r.source_sop_version_id,
            generated: r.generated,
            template_id: r.template_id,
            template_version_no: r.template_version_no,
            prep_session_id: r.prep_session_id,
            request: r.request,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

const WORKSHEET_COLS: &str =
    "id, teacher_id, lesson_id, class_id, title, entry, filename, material,
    paragraph_seq, settings, suggested, brief, source_sop_version_id, generated, template_id,
    template_version_no, prep_session_id, request, created_at, updated_at";

/// The worksheet if it exists and belongs to `teacher_id`; otherwise 404 (no existence leak).
pub async fn owned(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    teacher_id: i64,
) -> AppResult<Worksheet> {
    let row: Option<WorksheetRow> = sqlx::query_as(&format!(
        "SELECT {WORKSHEET_COLS} FROM worksheets
          WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?;
    row.map(Worksheet::from)
        .ok_or_else(|| AppError::not_found("找不到這份學習單。"))
}

/// The rows of these ids that exist, deleted or not.
pub async fn by_ids(db: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<Worksheet>> {
    let rows: Vec<WorksheetRow> = sqlx::query_as(&format!(
        "SELECT {WORKSHEET_COLS} FROM worksheets WHERE id = ANY($1)"
    ))
    .bind(ids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Worksheet::from).collect())
}

/// For background work: the row by id, deleted or not.
pub async fn by_id(db: &PgPool, id: i64) -> sqlx::Result<Option<Worksheet>> {
    let row: Option<WorksheetRow> = sqlx::query_as(&format!(
        "SELECT {WORKSHEET_COLS} FROM worksheets WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(Worksheet::from))
}

#[derive(Debug, Clone, Serialize)]
pub struct LessonInfo {
    pub id: i64,
    pub title: String,
    pub unit_id: i64,
    pub unit_title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: i64,
    pub title: String,
    pub entry: Option<String>,
    pub filename: String,
    pub lesson: Option<LessonInfo>,
    pub class_id: Option<i64>,
    /// The 備課對話 that made this worksheet (「回到備課對話」); cleared when it is deleted.
    pub prep_session_id: Option<i64>,
    pub generated: bool,
    /// On the community wall (我的備課 says 已分享); still true while the PI hides it.
    pub shared: bool,
    pub levels: Vec<Level>,
    pub version_no: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: i64,
    title: String,
    entry: Option<String>,
    filename: String,
    lesson_id: Option<i64>,
    lesson_title: Option<String>,
    unit_id: Option<i64>,
    unit_title: Option<String>,
    class_id: Option<i64>,
    prep_session_id: Option<i64>,
    generated: bool,
    shared: bool,
    levels: Option<serde_json::Value>,
    version_no: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<SummaryRow> for Summary {
    fn from(r: SummaryRow) -> Self {
        let lesson = match (r.lesson_id, r.lesson_title, r.unit_id, r.unit_title) {
            (Some(id), Some(title), Some(unit_id), Some(unit_title)) => Some(LessonInfo {
                id,
                title,
                unit_id,
                unit_title,
            }),
            _ => None,
        };
        Self {
            id: r.id,
            title: r.title,
            entry: r.entry,
            filename: r.filename,
            lesson,
            class_id: r.class_id,
            prep_session_id: r.prep_session_id,
            generated: r.generated,
            shared: r.shared,
            levels: r
                .levels
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            version_no: r.version_no,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

const SUMMARY_SELECT: &str = "SELECT w.id, w.title, w.entry, w.filename, l.id AS lesson_id,
        l.title AS lesson_title, l.unit_id, u.title AS unit_title, w.class_id, w.prep_session_id,
        w.generated, (p.shared_at IS NOT NULL) AS shared,
        v.content -> 'levels' AS levels, v.version_no, w.created_at, w.updated_at
   FROM worksheets w
   LEFT JOIN community_posts p ON p.worksheet_id = w.id
   LEFT JOIN lessons l ON l.id = w.lesson_id AND l.deleted_at IS NULL
   LEFT JOIN units u ON u.id = l.unit_id
   JOIN LATERAL (SELECT version_no, content FROM worksheet_versions
                  WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE";

pub async fn list(
    db: &PgPool,
    teacher_id: i64,
    lesson_id: Option<i64>,
) -> sqlx::Result<Vec<Summary>> {
    let rows: Vec<SummaryRow> = sqlx::query_as(&format!(
        "{SUMMARY_SELECT}
          WHERE w.teacher_id = $1 AND w.deleted_at IS NULL
            AND ($2::BIGINT IS NULL OR w.lesson_id = $2)
          ORDER BY w.updated_at DESC, w.id DESC"
    ))
    .bind(teacher_id)
    .bind(lesson_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Summary::from).collect())
}

/// The summary of a worksheet and its latest version already read: only its 課例 and whether it
/// is shared are read.
pub async fn summary_of(db: &PgPool, ws: &Worksheet, latest: &Version) -> sqlx::Result<Summary> {
    let lesson = match ws.lesson_id {
        Some(id) => sqlx::query_as::<_, (i64, String, i64, String)>(
            "SELECT l.id, l.title, l.unit_id, u.title FROM lessons l
               JOIN units u ON u.id = l.unit_id
              WHERE l.id = $1 AND l.deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(db)
        .await?
        .map(|(id, title, unit_id, unit_title)| LessonInfo {
            id,
            title,
            unit_id,
            unit_title,
        }),
        None => None,
    };
    let shared: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM community_posts
                         WHERE worksheet_id = $1 AND shared_at IS NOT NULL)",
    )
    .bind(ws.id)
    .fetch_one(db)
    .await?;
    Ok(Summary {
        id: ws.id,
        title: ws.title.clone(),
        entry: ws.entry.clone(),
        filename: ws.filename.clone(),
        lesson,
        class_id: ws.class_id,
        prep_session_id: ws.prep_session_id,
        generated: ws.generated,
        shared,
        levels: latest.content.levels.clone(),
        version_no: latest.version_no,
        created_at: ws.created_at,
        updated_at: ws.updated_at,
    })
}

/// Where a worksheet was started (`worksheets.entry`, the start of its 製作歷程).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// In a 備課對話 (`prep_sessions.entry` says which page started the conversation).
    Prep,
    /// From a 課例 and its SOP.
    Lesson,
    /// On its own (`POST /api/worksheets` with neither).
    Direct,
    /// Converted from a 初稿檢核.
    DraftReview,
    /// Copied from a worksheet shared in 社群.
    CommunityRemix,
    /// Made of blocks of several worksheets shared in 社群 (挑大題合成).
    CommunityCompose,
}

impl Entry {
    pub fn as_str(self) -> &'static str {
        match self {
            Entry::Prep => "prep",
            Entry::Lesson => "lesson",
            Entry::Direct => "direct",
            Entry::DraftReview => "draft_review",
            Entry::CommunityRemix => "community_remix",
            Entry::CommunityCompose => "community_compose",
        }
    }

    /// A worksheet made by `POST /api/worksheets`: in a 備課對話, from a 課例, or on its own.
    pub fn of_created(prep_session_id: Option<i64>, lesson_id: Option<i64>) -> Self {
        match (prep_session_id, lesson_id) {
            (Some(_), _) => Entry::Prep,
            (None, Some(_)) => Entry::Lesson,
            (None, None) => Entry::Direct,
        }
    }
}

pub struct NewWorksheet<'a> {
    pub teacher_id: i64,
    pub entry: Entry,
    pub lesson_id: Option<i64>,
    pub class_id: Option<i64>,
    pub title: &'a str,
    pub filename: &'a str,
    pub material: &'a Material,
    pub paragraph_seq: i32,
    pub settings: &'a Settings,
    pub brief: &'a Brief,
    pub source_sop_version_id: Option<i64>,
    pub content: &'a Content,
    /// (template id, version number)
    pub template: Option<(i64, i32)>,
    /// The 備課對話 the worksheet is made in.
    pub prep_session_id: Option<i64>,
    /// 「教師的要求」 ("" when none).
    pub request: &'a str,
}

/// Creates the worksheet with its first version. `settings` starts as the suggestion.
pub async fn insert(db: &PgPool, new: NewWorksheet<'_>) -> AppResult<i64> {
    let mut tx = db.begin().await?;
    let id = insert_in(&mut tx, new).await?;
    tx.commit().await?;
    Ok(id)
}

pub(crate) async fn insert_in(
    tx: &mut Transaction<'_, Postgres>,
    new: NewWorksheet<'_>,
) -> AppResult<i64> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, lesson_id, class_id, title, filename, material,
                                 paragraph_seq, settings, suggested, brief, source_sop_version_id,
                                 template_id, template_version_no, prep_session_id, request,
                                 entry)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, $10, $11, $12, $13, $14, $15)
         RETURNING id",
    )
    .bind(new.teacher_id)
    .bind(new.lesson_id)
    .bind(new.class_id)
    .bind(new.title)
    .bind(new.filename)
    .bind(Json(new.material))
    .bind(new.paragraph_seq)
    .bind(Json(new.settings))
    .bind(Json(new.brief))
    .bind(new.source_sop_version_id)
    .bind(new.template.map(|(id, _)| id))
    .bind(new.template.map(|(_, no)| no))
    .bind(new.prep_session_id)
    .bind(new.request)
    .bind(new.entry.as_str())
    .fetch_one(&mut **tx)
    .await?;
    insert_version(tx, id, new.content, &VersionSource::Created).await?;
    Ok(id)
}

// ---------------------------------------------------------------- versions

#[derive(Debug, Clone)]
pub struct Version {
    pub id: i64,
    pub version_no: i32,
    pub content: Content,
    pub cause: String,
    pub created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    id: i64,
    version_no: i32,
    content: serde_json::Value,
    cause: String,
    created_at: DateTime<Utc>,
}

impl From<VersionRow> for Version {
    fn from(r: VersionRow) -> Self {
        Self {
            id: r.id,
            version_no: r.version_no,
            content: serde_json::from_value(r.content).unwrap_or_default(),
            cause: r.cause,
            created_at: r.created_at,
        }
    }
}

const VERSION_COLS: &str = "id, version_no, content, cause, created_at";

pub async fn latest(db: impl sqlx::PgExecutor<'_>, worksheet_id: i64) -> AppResult<Version> {
    latest_opt(db, worksheet_id).await?.ok_or_else(|| {
        AppError::Internal(anyhow::anyhow!("worksheet {worksheet_id} has no version"))
    })
}

/// The latest version, if the worksheet has one yet.
pub async fn latest_opt(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
) -> AppResult<Option<Version>> {
    let row: Option<VersionRow> = sqlx::query_as(&format!(
        "SELECT {VERSION_COLS} FROM worksheet_versions
          WHERE worksheet_id = $1 ORDER BY version_no DESC LIMIT 1"
    ))
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(Version::from))
}

/// Locks the worksheet's row for the rest of the transaction. Every write of a worksheet's
/// versions, pictures or jobs takes it first, so writers take turns.
pub async fn lock(conn: &mut sqlx::PgConnection, worksheet_id: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT id FROM worksheets WHERE id = $1 FOR UPDATE")
        .bind(worksheet_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// [`lock`], then the latest version as no one else can change it now.
pub async fn lock_latest(conn: &mut sqlx::PgConnection, worksheet_id: i64) -> AppResult<Version> {
    lock(conn, worksheet_id).await?;
    latest(conn, worksheet_id).await
}

pub async fn versions_count(db: &PgPool, worksheet_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM worksheet_versions WHERE worksheet_id = $1")
        .bind(worksheet_id)
        .fetch_one(db)
        .await
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct VersionSummary {
    pub version_no: i32,
    pub cause: String,
    /// The version has no blocks (the first version of a worksheet made before Manna wrote it): nothing to restore.
    pub empty: bool,
    /// What produced the version (docs/API.md「修改歷程」); `null` for a version made before
    /// the source was kept.
    pub source: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    /// The teacher's name on this version (為這一版命名), if any.
    pub snapshot: Option<Json<SnapshotLabel>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SnapshotLabel {
    pub id: i64,
    pub name: String,
}

pub async fn list_versions(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Vec<VersionSummary>> {
    sqlx::query_as(
        "SELECT v.version_no, v.cause, v.source, v.created_at,
                COALESCE(jsonb_array_length(v.content -> 'blocks'), 0) = 0 AS empty,
                CASE WHEN s.id IS NULL THEN NULL
                     ELSE jsonb_build_object('id', s.id, 'name', s.name) END AS snapshot
           FROM worksheet_versions v
           LEFT JOIN worksheet_snapshots s
             ON s.worksheet_id = v.worksheet_id AND s.version_no = v.version_no
          WHERE v.worksheet_id = $1 ORDER BY v.version_no DESC",
    )
    .bind(worksheet_id)
    .fetch_all(db)
    .await
}

/// One version of a worksheet with the pictures it showed (`{slot_id: worksheet_images.id}`;
/// `None` for a version made before they were kept).
pub async fn version_at(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
    version_no: i32,
) -> AppResult<Option<(Version, Option<serde_json::Value>)>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        v: VersionRow,
        pictures: Option<serde_json::Value>,
    }
    let row: Option<Row> = sqlx::query_as(&format!(
        "SELECT {VERSION_COLS}, pictures FROM worksheet_versions
          WHERE worksheet_id = $1 AND version_no = $2"
    ))
    .bind(worksheet_id)
    .bind(version_no)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| (Version::from(r.v), r.pictures)))
}

/// What made a version: `worksheet_versions.source` (tagged by `cause`) and, through
/// [`VersionSource::column_cause`], `worksheet_versions.cause`. The version history, the home
/// statistics and the research dashboard read both, so every key is written as it always was.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "cause", rename_all = "snake_case")]
pub enum VersionSource {
    Created,
    Generate,
    /// 「差異化學習單」: the 基礎版 and 進階版 were made from the 一般版.
    Differentiate,
    /// A save from the editor (`action` for the word-list buttons).
    Edit {
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        block_ids: Option<Vec<String>>,
    },
    Regenerate {
        interaction_id: i64,
        block_ids: Vec<String>,
    },
    /// 「加選活動」 on a finished 單字學習單: `block_ids` are the new parts.
    AddActivities {
        interaction_id: Option<i64>,
        block_ids: Vec<String>,
    },
    /// A 備課 turn's revision (`tool_chat` for the chat's tools).
    PrepTurn {
        turn_id: i64,
        interaction_id: Option<i64>,
        block_ids: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_chat: Option<bool>,
    },
    BlockProposal {
        proposal_id: i64,
        interaction_id: Option<i64>,
        round: i32,
        block_ids: Vec<String>,
    },
    BlockProposalPictures {
        proposal_id: i64,
        interaction_id: Option<i64>,
        round: i32,
        block_ids: Vec<String>,
    },
    /// 復原 of a step of a block's history.
    #[serde(rename = "undo")]
    UndoStep {
        history_id: i64,
        proposal_id: Option<i64>,
        interaction_id: Option<i64>,
        undone_version_no: Option<i32>,
        from_version_no: i32,
        block_ids: Vec<String>,
    },
    /// 復原 of a 備課對話 turn.
    #[serde(rename = "undo")]
    UndoTurn {
        turn_id: i64,
        from_version_no: i32,
        undone_version_no: i32,
        block_ids: Vec<String>,
    },
    /// 還原 of a version (`adopted_kind`: `version` for a block, `worksheet` for the whole).
    Restore {
        adopted_kind: &'static str,
        adopted_version_no: i32,
        from_version_no: i32,
        block_ids: Vec<String>,
    },
    /// 還原 of a block to a 改這一區 proposal.
    #[serde(rename = "restore")]
    RestoreProposal {
        adopted_kind: &'static str,
        proposal_id: i64,
        interaction_id: Option<i64>,
        round: i32,
        from_version_no: i32,
        warned_older: bool,
        block_ids: Vec<String>,
    },
    Pictures {
        action: &'static str,
        block_id: String,
        block_ids: Vec<String>,
        slot_id: String,
        image_id: i64,
        hint: String,
    },
    Vocabulary {
        block_ids: Vec<String>,
    },
}

impl VersionSource {
    /// A plain save from the editor.
    pub fn edit() -> Self {
        Self::Edit {
            action: None,
            block_ids: None,
        }
    }

    /// `worksheet_versions.cause`: the tag, except that every revision by Manna is `revise`.
    pub fn column_cause(&self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Generate => "generate",
            Self::Differentiate => "differentiate",
            Self::Edit { .. } => "edit",
            Self::Regenerate { .. } | Self::AddActivities { .. } => "regenerate",
            Self::PrepTurn { .. }
            | Self::BlockProposal { .. }
            | Self::BlockProposalPictures { .. } => "revise",
            Self::UndoStep { .. } | Self::UndoTurn { .. } => "undo",
            Self::Restore { .. } | Self::RestoreProposal { .. } => "restore",
            Self::Pictures { .. } => "pictures",
            Self::Vocabulary { .. } => "vocabulary",
        }
    }
}

/// Appends a version in `tx`, whose worksheet row the caller has locked ([`lock`]). Versions are
/// only ever appended.
///
/// A `Created` version with no blocks (a worksheet made empty, e.g. from the prep chat before
/// Manna writes anything) is stored as version 0, so the teacher's first content is 第 1 版
/// (#572). The empty version keeps its row; nothing is renumbered. Every other insert takes the
/// next number, and a worksheet created with content (a community copy) still starts at 1.
pub(crate) async fn insert_version(
    tx: &mut Transaction<'_, Postgres>,
    worksheet_id: i64,
    content: &Content,
    source: &VersionSource,
) -> AppResult<Version> {
    let json = serde_json::to_value(content).map_err(anyhow::Error::from)?;
    let source_json = serde_json::to_value(source).map_err(anyhow::Error::from)?;
    let row: VersionRow = sqlx::query_as(&format!(
        "INSERT INTO worksheet_versions (worksheet_id, version_no, content, cause, source, pictures)
         VALUES ($1, CASE WHEN $5 THEN 0
                          ELSE (SELECT COALESCE(MAX(version_no), 0) + 1 FROM worksheet_versions
                                 WHERE worksheet_id = $1) END, $2, $3, $4,
                 (SELECT COALESCE(jsonb_object_agg(slot_id, id), '{{}}'::jsonb)
                    FROM worksheet_images WHERE worksheet_id = $1 AND current))
         RETURNING {VERSION_COLS}"
    ))
    .bind(worksheet_id)
    .bind(json)
    .bind(source.column_cause())
    .bind(source_json)
    .bind(matches!(source, VersionSource::Created) && content.blocks.is_empty())
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("UPDATE worksheets SET updated_at = now() WHERE id = $1")
        .bind(worksheet_id)
        .execute(&mut **tx)
        .await?;
    Ok(row.into())
}

/// The current image row per slot. An empty map is a recorded version with no pictures.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VersionPictures(BTreeMap<String, i64>);

impl VersionPictures {
    pub fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        Some(Self(
            object
                .iter()
                .filter_map(|(slot, v)| v.as_i64().map(|id| (slot.clone(), id)))
                .collect(),
        ))
    }

    pub fn to_value(&self) -> Value {
        Value::Object(
            self.0
                .iter()
                .map(|(slot, id)| (slot.clone(), Value::from(*id)))
                .collect(),
        )
    }

    pub fn get(&self, slot_id: &str) -> Option<i64> {
        self.0.get(slot_id).copied()
    }

    pub fn insert(&mut self, slot_id: String, id: i64) {
        self.0.insert(slot_id, id);
    }

    pub fn ids(&self) -> Vec<i64> {
        self.0.values().copied().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Writes which picture was current in each slot at a step (`{slot_id: worksheet_images.id}`),
/// once the step's pictures are settled.
pub async fn set_version_pictures(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
    version_no: i32,
    pictures: &VersionPictures,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_versions SET pictures = $3 WHERE worksheet_id = $1 AND version_no = $2",
    )
    .bind(worksheet_id)
    .bind(version_no)
    .bind(pictures.to_value())
    .execute(db)
    .await?;
    Ok(())
}

/// Writes the pictures current right now as the pictures of a version (after the step's picture
/// actions ran).
pub async fn snapshot_version_pictures(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
    version_no: i32,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_versions
            SET pictures = (SELECT COALESCE(jsonb_object_agg(slot_id, id), '{}'::jsonb)
                              FROM worksheet_images WHERE worksheet_id = $1 AND current)
          WHERE worksheet_id = $1 AND version_no = $2",
    )
    .bind(worksheet_id)
    .bind(version_no)
    .execute(db)
    .await?;
    Ok(())
}

/// Adds slot → image row entries to the pictures of the newest version (pictures queued right
/// after a version was saved belong to it). Entries already there are replaced.
pub async fn merge_latest_pictures(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
    added: &VersionPictures,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_versions SET pictures = COALESCE(pictures, '{}'::jsonb) || $2
          WHERE worksheet_id = $1
            AND version_no = (SELECT MAX(version_no) FROM worksheet_versions WHERE worksheet_id = $1)",
    )
    .bind(worksheet_id)
    .bind(added.to_value())
    .execute(db)
    .await?;
    Ok(())
}

/// Said when an editor saves over a version it has not seen (409).
pub const MSG_EDITED_ELSEWHERE: &str = "這份學習單在你編輯的同時有了新的版本（例如在備課對話採用了 Manna 的逐區修改），所以你最近的修改沒有存進去。請重新載入，再改一次。";

/// Validates content the server wrote itself: a failure is our fault (`what` names it in the
/// log). Content sent by a teacher must use `normalise().map_err(AppError::bad_request)`
/// instead, and history and restore answer a 409 on purpose.
pub(crate) fn normalise_own(content: &mut Content, what: &str) -> AppResult<()> {
    content
        .normalise()
        .map_err(|e| AppError::Internal(anyhow::anyhow!("{what} failed validation: {e}")))
}

/// Saves `content` (already validated) as a new version; the latest one unchanged when the
/// content is the same. With `base_version_no` (the version an editor last saw): when a newer
/// version exists and this content differs from it, nothing is saved and the answer is a 409
/// (the editor would otherwise overwrite, for example, a block revision accepted elsewhere).
pub async fn save(
    db: &PgPool,
    worksheet_id: i64,
    content: &Content,
    base_version_no: Option<i32>,
    source: &VersionSource,
) -> AppResult<Version> {
    let mut tx = db.begin().await?;
    let saved = save_in_tx(&mut tx, worksheet_id, content, base_version_no, source).await?;
    tx.commit().await?;
    Ok(saved)
}

/// [`save`] inside the caller's transaction.
pub(crate) async fn save_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    worksheet_id: i64,
    content: &Content,
    base_version_no: Option<i32>,
    source: &VersionSource,
) -> AppResult<Version> {
    lock(tx, worksheet_id).await?;
    if let Some(v) = latest_opt(&mut **tx, worksheet_id).await? {
        if v.content == *content {
            return Ok(v);
        }
        if let Some(base) = base_version_no.filter(|base| *base != v.version_no) {
            // Versions that only moved pictures (the picture buttons) leave the text as the
            // editor saw it: saving over them loses nothing.
            let seen: Option<serde_json::Value> = sqlx::query_scalar(
                "SELECT content FROM worksheet_versions WHERE worksheet_id = $1 AND version_no = $2",
            )
            .bind(worksheet_id)
            .bind(base)
            .fetch_optional(&mut **tx)
            .await?;
            let unchanged = seen
                .and_then(|c| serde_json::from_value::<Content>(c).ok())
                .is_some_and(|c| c == v.content);
            if !unchanged {
                return Err(AppError::Conflict(MSG_EDITED_ELSEWHERE.to_string()));
            }
        }
    }
    insert_version(tx, worksheet_id, content, source).await
}

// ---------------------------------------------------------------- fields

pub async fn update_fields(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    title: &str,
    filename: &str,
    settings: &Settings,
    brief: &Brief,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheets SET title = $2, filename = $3, settings = $4, brief = $5,
                updated_at = CASE WHEN title = $2 AND filename = $3 AND settings = $4
                                       AND brief = $5 THEN updated_at ELSE now() END
          WHERE id = $1",
    )
    .bind(id)
    .bind(title)
    .bind(filename)
    .bind(Json(settings))
    .bind(Json(brief))
    .execute(db)
    .await?;
    Ok(())
}

/// Adds 加選活動 to the settings of a 單字學習單, whose row the caller has locked.
pub async fn add_word_extras(
    tx: &mut sqlx::PgConnection,
    id: i64,
    extras: &[WordExtra],
) -> sqlx::Result<()> {
    let Json(now): Json<Vec<WordExtra>> = sqlx::query_scalar(
        "SELECT COALESCE(settings->'word_extras', '[]') FROM worksheets WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let all = super::normalise_extras(&[now.as_slice(), extras].concat());
    sqlx::query(
        "UPDATE worksheets SET settings = jsonb_set(settings, '{word_extras}', $2), updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(Json(all))
    .execute(tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn set_material(
    db: &PgPool,
    id: i64,
    material: &Material,
    paragraph_seq: i32,
    settings: &Settings,
    suggested: &Settings,
    title: &str,
    filename: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheets SET material = $2, paragraph_seq = $3, settings = $4, suggested = $5,
                title = $6, filename = $7, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(Json(material))
    .bind(paragraph_seq)
    .bind(Json(settings))
    .bind(Json(suggested))
    .bind(title)
    .bind(filename)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_lesson(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    lesson_id: Option<i64>,
    source_sop_version_id: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheets SET lesson_id = $2, source_sop_version_id = $3, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(lesson_id)
    .bind(source_sop_version_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Sets the teacher's request ("" clears it).
pub async fn set_request(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    request: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheets SET request = $2,
                updated_at = CASE WHEN request = $2 THEN updated_at ELSE now() END
          WHERE id = $1",
    )
    .bind(id)
    .bind(request)
    .execute(db)
    .await?;
    Ok(())
}

/// Sets (or, with `None`, clears) the template a worksheet follows.
pub async fn set_template(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    template: Option<(i64, i32)>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheets SET template_id = $2, template_version_no = $3, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(template.map(|(t, _)| t))
    .bind(template.map(|(_, no)| no))
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_generated(db: impl sqlx::PgExecutor<'_>, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE worksheets SET generated = TRUE, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn soft_delete<'e, E>(db: E, id: i64) -> sqlx::Result<()>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query("UPDATE worksheets SET deleted_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------- per-block history

/// Keeps `block` as it is now, before a regeneration replaces it. Called in the transaction
/// that writes the new version, so the undo row and the version land together.
pub async fn push_history(
    db: impl sqlx::PgExecutor<'_>,
    worksheet_id: i64,
    block: &Block,
    interaction_id: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO worksheet_block_history (worksheet_id, block_id, block, interaction_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(worksheet_id)
    .bind(&block.id)
    .bind(Json(block))
    .bind(interaction_id)
    .execute(db)
    .await?;
    Ok(())
}

/// A kept earlier state of a block that is not taken back yet (the top of the undo stack).
pub struct HistoryStep {
    pub id: i64,
    pub block: Block,
    pub interaction_id: Option<i64>,
    pub proposal_id: Option<i64>,
    pub version_no: Option<i32>,
    /// The block as the step wrote it (a 採用); `None` for older steps.
    pub after_block: Option<Block>,
    pub picture_undo: Option<serde_json::Value>,
}

/// The newest kept state of a block that is not undone yet. Nothing is changed.
pub async fn peek_history(
    db: &PgPool,
    worksheet_id: i64,
    block_id: &str,
) -> sqlx::Result<Option<HistoryStep>> {
    type R = (
        i64,
        serde_json::Value,
        Option<i64>,
        Option<i64>,
        Option<i32>,
        Option<serde_json::Value>,
        Option<serde_json::Value>,
    );
    let row: Option<R> = sqlx::query_as(
        "SELECT id, block, interaction_id, proposal_id, version_no, after_block, picture_undo
           FROM worksheet_block_history
          WHERE worksheet_id = $1 AND block_id = $2 AND undone_at IS NULL
          ORDER BY id DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .bind(block_id)
    .fetch_optional(db)
    .await?;
    Ok(row.and_then(
        |(id, block, interaction_id, proposal_id, version_no, after, undo)| {
            Some(HistoryStep {
                id,
                block: serde_json::from_value::<Block>(block).ok()?,
                interaction_id,
                proposal_id,
                version_no,
                after_block: after.and_then(|v| serde_json::from_value::<Block>(v).ok()),
                picture_undo: undo,
            })
        },
    ))
}

/// Marks a kept state as taken back (it stays in the table: history is never deleted).
pub async fn mark_undone(
    db: impl sqlx::PgExecutor<'_>,
    history_id: i64,
    version_no: i32,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_block_history SET undone_at = now(), undone_in_version_no = $2
          WHERE id = $1 AND undone_at IS NULL",
    )
    .bind(history_id)
    .bind(version_no)
    .execute(db)
    .await?;
    Ok(())
}

/// Ids of the blocks that have a kept earlier state not taken back yet.
pub async fn undoable(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT DISTINCT block_id FROM worksheet_block_history
          WHERE worksheet_id = $1 AND undone_at IS NULL ORDER BY block_id",
    )
    .bind(worksheet_id)
    .fetch_all(db)
    .await
}

#[cfg(test)]
mod tests {
    use super::Entry;

    #[test]
    fn a_created_worksheet_starts_in_a_chat_a_lesson_or_on_its_own() {
        assert_eq!(Entry::of_created(Some(3), Some(4)), Entry::Prep);
        assert_eq!(Entry::of_created(None, Some(4)), Entry::Lesson);
        assert_eq!(Entry::of_created(None, None), Entry::Direct);
        assert_eq!(Entry::CommunityRemix.as_str(), "community_remix");
        assert_eq!(Entry::DraftReview.as_str(), "draft_review");
        assert_eq!(Entry::CommunityCompose.as_str(), "community_compose");
    }

    #[test]
    fn every_version_source_is_written_as_it_always_was() {
        use super::VersionSource as S;
        use serde_json::json;
        let ids = || vec!["b1".to_string()];
        let cases = [
            (S::Created, "created", json!({ "cause": "created" })),
            (S::Generate, "generate", json!({ "cause": "generate" })),
            (
                S::Differentiate,
                "differentiate",
                json!({ "cause": "differentiate" }),
            ),
            (S::edit(), "edit", json!({ "cause": "edit" })),
            (
                S::Edit {
                    action: Some("fill_vocabulary_meanings"),
                    block_ids: None,
                },
                "edit",
                json!({ "cause": "edit", "action": "fill_vocabulary_meanings" }),
            ),
            (
                S::Edit {
                    action: Some("restore_word_table"),
                    block_ids: Some(ids()),
                },
                "edit",
                json!({ "cause": "edit", "action": "restore_word_table", "block_ids": ["b1"] }),
            ),
            (
                S::Regenerate {
                    interaction_id: 7,
                    block_ids: ids(),
                },
                "regenerate",
                json!({ "cause": "regenerate", "interaction_id": 7, "block_ids": ["b1"] }),
            ),
            (
                S::AddActivities {
                    interaction_id: Some(7),
                    block_ids: ids(),
                },
                "regenerate",
                json!({ "cause": "add_activities", "interaction_id": 7, "block_ids": ["b1"] }),
            ),
            (
                S::PrepTurn {
                    turn_id: 3,
                    interaction_id: Some(7),
                    block_ids: ids(),
                    tool_chat: None,
                },
                "revise",
                json!({ "cause": "prep_turn", "turn_id": 3, "interaction_id": 7, "block_ids": ["b1"] }),
            ),
            (
                S::PrepTurn {
                    turn_id: 3,
                    interaction_id: None,
                    block_ids: ids(),
                    tool_chat: Some(true),
                },
                "revise",
                json!({ "cause": "prep_turn", "turn_id": 3, "interaction_id": null,
                        "block_ids": ["b1"], "tool_chat": true }),
            ),
            (
                S::BlockProposal {
                    proposal_id: 4,
                    interaction_id: Some(7),
                    round: 2,
                    block_ids: ids(),
                },
                "revise",
                json!({ "cause": "block_proposal", "proposal_id": 4, "interaction_id": 7,
                        "round": 2, "block_ids": ["b1"] }),
            ),
            (
                S::BlockProposalPictures {
                    proposal_id: 4,
                    interaction_id: None,
                    round: 1,
                    block_ids: ids(),
                },
                "revise",
                json!({ "cause": "block_proposal_pictures", "proposal_id": 4,
                        "interaction_id": null, "round": 1, "block_ids": ["b1"] }),
            ),
            (
                S::UndoStep {
                    history_id: 9,
                    proposal_id: None,
                    interaction_id: Some(7),
                    undone_version_no: Some(5),
                    from_version_no: 6,
                    block_ids: ids(),
                },
                "undo",
                json!({ "cause": "undo", "history_id": 9, "proposal_id": null, "interaction_id": 7,
                        "undone_version_no": 5, "from_version_no": 6, "block_ids": ["b1"] }),
            ),
            (
                S::UndoTurn {
                    turn_id: 3,
                    from_version_no: 6,
                    undone_version_no: 5,
                    block_ids: ids(),
                },
                "undo",
                json!({ "cause": "undo", "turn_id": 3, "from_version_no": 6,
                        "undone_version_no": 5, "block_ids": ["b1"] }),
            ),
            (
                S::Restore {
                    adopted_kind: "version",
                    adopted_version_no: 2,
                    from_version_no: 6,
                    block_ids: ids(),
                },
                "restore",
                json!({ "cause": "restore", "adopted_kind": "version", "adopted_version_no": 2,
                        "from_version_no": 6, "block_ids": ["b1"] }),
            ),
            (
                S::RestoreProposal {
                    adopted_kind: "proposal",
                    proposal_id: 4,
                    interaction_id: None,
                    round: 1,
                    from_version_no: 6,
                    warned_older: true,
                    block_ids: ids(),
                },
                "restore",
                json!({ "cause": "restore", "adopted_kind": "proposal", "proposal_id": 4,
                        "interaction_id": null, "round": 1, "from_version_no": 6,
                        "warned_older": true, "block_ids": ["b1"] }),
            ),
            (
                S::Pictures {
                    action: "redraw",
                    block_id: "b1".into(),
                    block_ids: ids(),
                    slot_id: "s1".into(),
                    image_id: 8,
                    hint: "畫一把傘".into(),
                },
                "pictures",
                json!({ "cause": "pictures", "action": "redraw", "block_id": "b1",
                        "block_ids": ["b1"], "slot_id": "s1", "image_id": 8, "hint": "畫一把傘" }),
            ),
            (
                S::Vocabulary { block_ids: ids() },
                "vocabulary",
                json!({ "cause": "vocabulary", "block_ids": ["b1"] }),
            ),
        ];
        for (source, column, written) in cases {
            assert_eq!(source.column_cause(), column, "{source:?}");
            assert_eq!(
                serde_json::to_value(&source).unwrap(),
                written,
                "{source:?}"
            );
        }
    }
}

#[cfg(test)]
mod normalise_own_tests {
    use super::{normalise_own, AppError, Block, Content};

    #[test]
    fn invalid_content_of_our_own_is_an_internal_error() {
        let mut content = Content {
            blocks: vec![Block::default(); 2],
            ..Content::default()
        };
        let result = normalise_own(&mut content, "generated worksheet");
        assert!(matches!(result, Err(AppError::Internal(_))));
    }
}

#[cfg(test)]
mod version_pictures_tests {
    use super::VersionPictures;
    use serde_json::json;

    #[test]
    fn distinguish_unrecorded_and_empty_versions() {
        assert_eq!(VersionPictures::from_value(&json!(null)), None);
        assert_eq!(VersionPictures::from_value(&json!([])), None);
        let empty = VersionPictures::from_value(&json!({})).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.to_value(), json!({}));
    }

    #[test]
    fn only_integer_picture_ids_are_kept() {
        let mut pictures = VersionPictures::from_value(&json!({
            "b": 2, "a": 1, "text": "3", "fraction": 1.5, "empty": null
        }))
        .unwrap();
        assert_eq!(pictures.ids(), vec![1, 2]);
        assert_eq!(pictures.get("text"), None);
        pictures.insert("a".into(), 4);
        assert_eq!(pictures.get("a"), Some(4));
        assert_eq!(pictures.to_value(), json!({"a":4,"b":2}));
    }
}
