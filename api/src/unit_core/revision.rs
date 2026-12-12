//! 教完後修訂單元想法（CoRe, issue #259）：修訂是一個 `phase = 'post'` 的版本，內容從教學前
//! 的版本複製而來。這裡放修訂的規則與資料操作：複製、逐字比對、「改動最多的一題」、老師勾選
//! 的課堂書籤、完成，以及首頁「你多想到了這些」用的 [`growth_for_teacher`]。教學前的版本與
//! `unit_core` 讀的資料完全不受影響。

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use super::questions::{self as core_questions, QUESTION_IDS};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};

/// 單元想法一句話的字數上限（資料庫 CHECK 也是 80）。
pub const MAX_HEADLINE_CHARS: usize = 80;

// ---------------------------------------------------------------- diff

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub text: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diff {
    pub segments: Vec<Segment>,
    pub added_chars: usize,
    pub removed_chars: usize,
}

impl Diff {
    pub fn score(&self) -> usize {
        self.added_chars + self.removed_chars
    }

    /// 修訂後的文字：相同與新增的部分（新增的帶標記）。
    pub fn after_segments(&self) -> Vec<Segment> {
        self.segments
            .iter()
            .filter(|s| s.kind != Kind::Removed)
            .cloned()
            .collect()
    }

    /// 教之前的文字：相同與被刪掉的部分。
    pub fn before_segments(&self) -> Vec<Segment> {
        self.segments
            .iter()
            .filter(|s| s.kind != Kind::Added)
            .cloned()
            .collect()
    }
}

/// 兩段文字不比對的上限：中間（去掉共同頭尾後）兩邊字數相乘超過它，就整段視為換掉。
const LCS_CELL_LIMIT: usize = 4_000_000;

/// 以 Unicode 字元逐字比對（最長共同子序列）。中文沒有空白分詞，所以不以詞為單位。
pub fn diff_chars(before: &str, after: &str) -> Diff {
    let a: Vec<char> = before.chars().collect();
    let b: Vec<char> = after.chars().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    let mid_a = &a[prefix..a.len() - suffix];
    let mid_b = &b[prefix..b.len() - suffix];

    let mut ops: Vec<(Kind, char)> = a[..prefix].iter().map(|&c| (Kind::Same, c)).collect();
    if mid_a.is_empty() || mid_b.is_empty() || mid_a.len() * mid_b.len() > LCS_CELL_LIMIT {
        ops.extend(mid_a.iter().map(|&c| (Kind::Removed, c)));
        ops.extend(mid_b.iter().map(|&c| (Kind::Added, c)));
    } else {
        lcs_ops(mid_a, mid_b, &mut ops);
    }
    ops.extend(a[a.len() - suffix..].iter().map(|&c| (Kind::Same, c)));

    let mut segments: Vec<Segment> = Vec::new();
    let (mut added_chars, mut removed_chars) = (0, 0);
    for (kind, c) in ops {
        match kind {
            Kind::Added => added_chars += 1,
            Kind::Removed => removed_chars += 1,
            Kind::Same => {}
        }
        match segments.last_mut() {
            Some(last) if last.kind == kind => last.text.push(c),
            _ => segments.push(Segment {
                text: c.to_string(),
                kind,
            }),
        }
    }
    Diff {
        segments,
        added_chars,
        removed_chars,
    }
}

fn lcs_ops(a: &[char], b: &[char], ops: &mut Vec<(Kind, char)>) {
    let (n, m) = (a.len(), b.len());
    let width = m + 1;
    // lcs[i * width + j] = length of the longest common subsequence of a[i..] and b[j..].
    let mut lcs = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i * width + j] = if a[i] == b[j] {
                lcs[(i + 1) * width + j + 1] + 1
            } else {
                lcs[(i + 1) * width + j].max(lcs[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            ops.push((Kind::Same, a[i]));
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * width + j] >= lcs[i * width + j + 1] {
            ops.push((Kind::Removed, a[i]));
            i += 1;
        } else {
            ops.push((Kind::Added, b[j]));
            j += 1;
        }
    }
    ops.extend(a[i..].iter().map(|&c| (Kind::Removed, c)));
    ops.extend(b[j..].iter().map(|&c| (Kind::Added, c)));
}

// ---------------------------------------------------------------- versions

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PostVersion {
    pub id: i64,
    pub unit_id: i64,
    pub version_no: i32,
    pub completed_at: Option<DateTime<Utc>>,
    pub headline: String,
    pub headline_skipped: Option<bool>,
}

const POST_COLS: &str = "id, unit_id, version_no, completed_at, headline, headline_skipped";

/// The unit's newest post-teaching version (completed or not).
pub async fn latest_post(
    db: impl sqlx::PgExecutor<'_>,
    unit_id: i64,
) -> sqlx::Result<Option<PostVersion>> {
    sqlx::query_as(&format!(
        "SELECT {POST_COLS} FROM core_versions
          WHERE unit_id = $1 AND phase = 'post' ORDER BY version_no DESC LIMIT 1"
    ))
    .bind(unit_id)
    .fetch_optional(db)
    .await
}

/// The unit's newest COMPLETED post-teaching revision.
pub async fn latest_completed_post(
    db: impl sqlx::PgExecutor<'_>,
    unit_id: i64,
) -> sqlx::Result<Option<PostVersion>> {
    sqlx::query_as(&format!(
        "SELECT {POST_COLS} FROM core_versions
          WHERE unit_id = $1 AND phase = 'post' AND completed_at IS NOT NULL
          ORDER BY version_no DESC LIMIT 1"
    ))
    .bind(unit_id)
    .fetch_optional(db)
    .await
}

/// The post version being edited: the newest one, if it is not completed.
pub async fn open_post(
    db: impl sqlx::PgExecutor<'_>,
    unit_id: i64,
) -> sqlx::Result<Option<PostVersion>> {
    Ok(latest_post(db, unit_id)
        .await?
        .filter(|v| v.completed_at.is_none()))
}

/// Starts a revision, or returns the one in progress. The new version copies the unit's newest
/// completed revision (so a second round starts from the first), otherwise the newest pre-unit
/// version, which must be completed. Each copied focus points at its pre-unit focus.
/// Returns the version and whether it was just created.
pub async fn start(db: &PgPool, teacher_id: i64, unit_id: i64) -> AppResult<(PostVersion, bool)> {
    let mut tx = db.begin().await?;
    // Serializes two clicks on 「教完了，修訂」.
    sqlx::query("SELECT id FROM units WHERE id = $1 FOR UPDATE")
        .bind(unit_id)
        .execute(&mut *tx)
        .await?;
    if let Some(open) = open_post(&mut *tx, unit_id).await? {
        return Ok((open, false));
    }
    let pre: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM core_versions
          WHERE unit_id = $1 AND phase = 'pre' AND completed_at IS NOT NULL
          ORDER BY version_no DESC LIMIT 1",
    )
    .bind(unit_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(pre) = pre else {
        return Err(AppError::Conflict(
            "請先完成教學前的單元想法，再來修訂。".into(),
        ));
    };
    let source: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT id FROM core_versions
                           WHERE unit_id = $1 AND phase = 'post' AND completed_at IS NOT NULL
                           ORDER BY version_no DESC LIMIT 1), $2)",
    )
    .bind(unit_id)
    .bind(pre)
    .fetch_one(&mut *tx)
    .await?;
    let version: PostVersion = sqlx::query_as(&format!(
        "INSERT INTO core_versions (unit_id, phase, version_no, copied_from_id)
         VALUES ($1, 'post', COALESCE((SELECT MAX(version_no) FROM core_versions
                                        WHERE unit_id = $1 AND phase = 'post'), 0) + 1, $2)
         RETURNING {POST_COLS}"
    ))
    .bind(unit_id)
    .bind(source)
    .fetch_one(&mut *tx)
    .await?;
    copy_content(&mut tx, source, version.id).await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "core_revision_started",
        json!({ "unit_id": unit_id, "version_id": version.id, "copied_from": source }),
    )
    .await?;
    tx.commit().await?;
    Ok((version, true))
}

async fn copy_content(
    tx: &mut Transaction<'_, Postgres>,
    source: i64,
    target: i64,
) -> sqlx::Result<()> {
    let focuses: Vec<(i64, i32, String, Option<i64>)> = sqlx::query_as(
        "SELECT id, position, big_idea, copied_from_id FROM core_focuses
          WHERE core_version_id = $1 AND deleted_at IS NULL ORDER BY position, id",
    )
    .bind(source)
    .fetch_all(&mut **tx)
    .await?;
    for (old_id, position, big_idea, root) in focuses {
        let new_id: i64 = sqlx::query_scalar(
            "INSERT INTO core_focuses (core_version_id, position, big_idea, copied_from_id)
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(target)
        .bind(position)
        .bind(big_idea)
        .bind(root.unwrap_or(old_id))
        .fetch_one(&mut **tx)
        .await?;
        sqlx::query(
            "WITH copied AS (
               INSERT INTO core_responses (core_focus_id, question_id, answer, status, content_source)
               SELECT $2, question_id, answer, status, content_source
                 FROM core_responses WHERE core_focus_id = $1
               RETURNING id, answer, status, content_source)
             INSERT INTO core_response_revisions (core_response_id, answer, status, content_source)
             SELECT id, answer, status, content_source FROM copied",
        )
        .bind(old_id)
        .bind(new_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------- cells and changes

#[derive(Debug, Clone, Serialize)]
pub struct Link {
    pub run_id: i64,
    pub event_id: i64,
    pub run_date: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Cell {
    pub focus_id: i64,
    pub focus_position: i32,
    pub big_idea: String,
    pub question_id: String,
    pub prompt: String,
    pub before: String,
    pub after: String,
    pub added_chars: usize,
    pub removed_chars: usize,
    /// 教之前（相同＋刪掉的字）
    pub before_segments: Vec<Segment>,
    /// 下次再教（相同＋新增的字）
    pub after_segments: Vec<Segment>,
    /// 老師勾選的課堂書籤；沒勾就沒有
    pub link: Option<Link>,
    #[serde(skip)]
    diff: Diff,
}

impl Cell {
    pub fn score(&self) -> usize {
        self.diff.score()
    }
    pub fn changed(&self) -> bool {
        self.score() > 0
    }
}

#[derive(sqlx::FromRow)]
struct CellRow {
    focus_id: i64,
    position: i32,
    big_idea: String,
    question_id: String,
    before: String,
    after: String,
}

/// Every focus × question of the post version, pre vs post, in focus then question order.
/// Before/after come from the snapshot in `core_revision_cells` when a row exists (a completed
/// revision), otherwise from the live answers.
pub async fn cells(conn: &mut sqlx::PgConnection, version_id: i64) -> sqlx::Result<Vec<Cell>> {
    let rows: Vec<CellRow> = sqlx::query_as(
        "SELECT f.id AS focus_id, f.position, f.big_idea, q.question_id,
                COALESCE(s.before_text, pre.answer, '') AS before,
                COALESCE(s.after_text, post.answer, '') AS after
           FROM core_focuses f
          CROSS JOIN unnest($2::text[]) AS q(question_id)
           LEFT JOIN core_revision_cells s ON s.core_version_id = $1 AND s.core_focus_id = f.id AND s.question_id = q.question_id
           LEFT JOIN core_responses post ON post.core_focus_id = f.id AND post.question_id = q.question_id
           LEFT JOIN core_responses pre ON pre.core_focus_id = f.copied_from_id AND pre.question_id = q.question_id
          WHERE f.core_version_id = $1 AND f.deleted_at IS NULL
          ORDER BY f.position, f.id, q.question_id",
    )
    .bind(version_id)
    .bind(QUESTION_IDS.to_vec())
    .fetch_all(&mut *conn)
    .await?;
    let mut links = active_links(conn, version_id).await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let diff = diff_chars(&r.before, &r.after);
            Cell {
                prompt: core_questions::find(&r.question_id)
                    .map(|q| q.prompt.to_string())
                    .unwrap_or_default(),
                link: links.remove(&(r.focus_id, r.question_id.clone())),
                focus_id: r.focus_id,
                focus_position: r.position,
                big_idea: r.big_idea,
                question_id: r.question_id,
                before: r.before,
                after: r.after,
                added_chars: diff.added_chars,
                removed_chars: diff.removed_chars,
                before_segments: diff.before_segments(),
                after_segments: diff.after_segments(),
                diff,
            }
        })
        .collect())
}

/// Rule 2: the cell with the most added + removed characters; a tie goes to the lower question
/// number, then the earlier focus. Nothing changed → `None`.
pub fn most_changed(cells: &[Cell]) -> Option<&Cell> {
    cells.iter().filter(|c| c.changed()).min_by_key(|c| {
        (
            std::cmp::Reverse(c.score()),
            c.question_id.clone(),
            c.focus_position,
            c.focus_id,
        )
    })
}

/// The ticked bookmark of each (focus, question): the newest tick wins. Only ticks whose bookmark
/// is still a live ⚠️ event of the version's unit are returned (the same filter `set_links` uses).
async fn active_links(
    conn: &mut sqlx::PgConnection,
    version_id: i64,
) -> sqlx::Result<HashMap<(i64, String), Link>> {
    let rows: Vec<(i64, String, i64, i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT l.core_focus_id, l.question_id, e.id, r.id, r.started_at
           FROM core_revision_links l
           JOIN core_versions v ON v.id = l.core_version_id
           JOIN record_events e ON e.id = l.record_event_id AND e.deleted_at IS NULL
                AND e.polarity = 'stuck'
           JOIN lesson_runs r ON r.id = e.lesson_run_id
           JOIN lessons ls ON ls.id = r.lesson_id AND ls.deleted_at IS NULL
           JOIN units u ON u.id = ls.unit_id AND u.id = v.unit_id AND u.deleted_at IS NULL
          WHERE l.core_version_id = $1 AND l.removed_at IS NULL
          ORDER BY l.created_at DESC, l.id DESC",
    )
    .bind(version_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut map = HashMap::new();
    for (focus, question, event_id, run_id, run_date) in rows {
        map.entry((focus, question)).or_insert(Link {
            run_id,
            event_id,
            run_date,
        });
    }
    Ok(map)
}

// ---------------------------------------------------------------- bookmarks and ticks

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Bookmark {
    pub event_id: i64,
    pub run_id: i64,
    pub run_date: DateTime<Utc>,
    pub lesson_title: String,
    pub note: String,
}

/// The unit's ⚠️ (卡住) bookmarks from its own lessons' runs, newest class first.
pub async fn bookmarks(db: &PgPool, teacher_id: i64, unit_id: i64) -> sqlx::Result<Vec<Bookmark>> {
    sqlx::query_as(
        "SELECT e.id AS event_id, r.id AS run_id, r.started_at AS run_date,
                l.title AS lesson_title, e.note
           FROM record_events e
           JOIN lesson_runs r ON r.id = e.lesson_run_id
           JOIN lessons l ON l.id = r.lesson_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id
          WHERE u.id = $1 AND u.teacher_id = $2 AND u.deleted_at IS NULL
            AND e.polarity = 'stuck' AND e.deleted_at IS NULL
          ORDER BY r.started_at DESC, e.device_ts DESC, e.id DESC",
    )
    .bind(unit_id)
    .bind(teacher_id)
    .fetch_all(db)
    .await
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkIn {
    pub focus_id: i64,
    pub question_id: String,
    pub record_event_id: i64,
}

/// A tick the teacher currently has set: (focus, question, event).
pub type LinkKey = (i64, String, i64);

/// Makes the version's ticks equal `links`: new ones are inserted, ones no longer sent are
/// soft-deleted (`removed_at`), so both actions stay as research data. Every focus must be one of
/// the version's (otherwise 400); a tick whose event is not one of the unit's own live ⚠️
/// bookmarks is silently skipped.
pub async fn set_links(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    version: &PostVersion,
    links: &[LinkIn],
) -> AppResult<()> {
    let focuses: HashSet<i64> = sqlx::query_scalar(
        "SELECT id FROM core_focuses WHERE core_version_id = $1 AND deleted_at IS NULL",
    )
    .bind(version.id)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let event_ids: Vec<i64> = links.iter().map(|l| l.record_event_id).collect();
    let valid_events: HashSet<i64> = sqlx::query_scalar(
        "SELECT e.id FROM record_events e
           JOIN lesson_runs r ON r.id = e.lesson_run_id
           JOIN lessons l ON l.id = r.lesson_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id
          WHERE e.id = ANY($1) AND u.id = $2 AND u.teacher_id = $3 AND u.deleted_at IS NULL
            AND e.polarity = 'stuck' AND e.deleted_at IS NULL",
    )
    .bind(&event_ids)
    .bind(version.unit_id)
    .bind(teacher_id)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let mut wanted: HashSet<LinkKey> = HashSet::new();
    for l in links {
        if core_questions::find(&l.question_id).is_none() {
            return Err(AppError::bad_request(format!(
                "題號 {} 不正確。",
                l.question_id
            )));
        }
        if !focuses.contains(&l.focus_id) {
            return Err(AppError::bad_request(format!(
                "重要概念 {} 不屬於這次修訂。",
                l.focus_id
            )));
        }
        // A tick whose event is no longer valid (deleted, not ⚠️, or not this unit's) is silently
        // skipped: it is not stored, and the existing logic soft-removes any active row for it.
        if !valid_events.contains(&l.record_event_id) {
            continue;
        }
        wanted.insert((l.focus_id, l.question_id.clone(), l.record_event_id));
    }
    let existing: Vec<(i64, i64, String, i64)> = sqlx::query_as(
        "SELECT id, core_focus_id, question_id, record_event_id FROM core_revision_links
          WHERE core_version_id = $1 AND removed_at IS NULL",
    )
    .bind(version.id)
    .fetch_all(&mut **tx)
    .await?;
    let mut have: HashSet<LinkKey> = HashSet::new();
    for (id, focus, question, event) in existing {
        let key = (focus, question, event);
        if wanted.contains(&key) {
            have.insert(key);
            continue;
        }
        sqlx::query("UPDATE core_revision_links SET removed_at = now() WHERE id = $1")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        log_link(tx, teacher_id, version, &key, "core_revision_link_removed").await?;
    }
    let mut added: Vec<&LinkKey> = wanted.difference(&have).collect();
    added.sort();
    for key in added {
        sqlx::query(
            "INSERT INTO core_revision_links (core_version_id, core_focus_id, question_id, record_event_id)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(version.id)
        .bind(key.0)
        .bind(&key.1)
        .bind(key.2)
        .execute(&mut **tx)
        .await?;
        log_link(tx, teacher_id, version, key, "core_revision_link_set").await?;
    }
    Ok(())
}

async fn log_link(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    version: &PostVersion,
    key: &LinkKey,
    event: &str,
) -> sqlx::Result<()> {
    log_usage(
        &mut **tx,
        teacher_id,
        event,
        json!({ "unit_id": version.unit_id, "version_id": version.id, "focus_id": key.0,
                "question_id": key.1, "record_event_id": key.2 }),
    )
    .await
}

// ---------------------------------------------------------------- completion

/// What the teacher answered to 「這次你多想到了什麼？」.
pub fn headline_of(headline: Option<&str>) -> AppResult<String> {
    let text = headline.unwrap_or("").trim().to_string();
    if text.chars().count() > MAX_HEADLINE_CHARS {
        return Err(AppError::bad_request(format!(
            "這一句話最多 {MAX_HEADLINE_CHARS} 個字。"
        )));
    }
    Ok(text)
}

/// Completes the open revision of the unit: stores the per-cell counts (research view), the
/// headline (or that it was skipped) and the completion time. Completing an already completed
/// version changes nothing.
pub async fn complete(
    db: &PgPool,
    teacher_id: i64,
    unit_id: i64,
    headline: Option<&str>,
    skipped: bool,
) -> AppResult<PostVersion> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM units WHERE id = $1 FOR UPDATE")
        .bind(unit_id)
        .execute(&mut *tx)
        .await?;
    let Some(version) = latest_post(&mut *tx, unit_id).await? else {
        return Err(AppError::Conflict("這個單元還沒有開始修訂。".into()));
    };
    if version.completed_at.is_some() {
        return Ok(version);
    }
    // The headline is only validated once we know this revision is not already completed.
    let headline = if skipped {
        String::new()
    } else {
        headline_of(headline)?
    };
    let cells = cells(&mut tx, version.id).await?;
    for c in &cells {
        sqlx::query(
            "INSERT INTO core_revision_cells (core_version_id, core_focus_id, question_id, added_chars, removed_chars, before_text, after_text)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(version.id)
        .bind(c.focus_id)
        .bind(&c.question_id)
        .bind(c.added_chars as i32)
        .bind(c.removed_chars as i32)
        .bind(&c.before)
        .bind(&c.after)
        .execute(&mut *tx)
        .await?;
    }
    let linked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM core_revision_links WHERE core_version_id = $1 AND removed_at IS NULL",
    )
    .bind(version.id)
    .fetch_one(&mut *tx)
    .await?;
    let done: PostVersion = sqlx::query_as(&format!(
        "UPDATE core_versions SET completed_at = now(), headline = $2, headline_skipped = $3
          WHERE id = $1 RETURNING {POST_COLS}"
    ))
    .bind(version.id)
    .bind(&headline)
    .bind(headline.is_empty())
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "core_revision_completed",
        json!({ "unit_id": unit_id, "version_id": version.id,
                "headline_written": !headline.is_empty(),
                "changed_questions": cells.iter().filter(|c| c.changed()).count(),
                "linked_events": linked }),
    )
    .await?;
    tx.commit().await?;
    Ok(done)
}

// ---------------------------------------------------------------- home page

/// The home page's 「你多想到了這些」: the newest completed revision across the teacher's units,
/// and in it the most changed question.
#[derive(Debug, Clone, Serialize)]
pub struct Growth {
    pub unit_id: i64,
    pub unit_title: String,
    pub version_id: i64,
    pub completed_at: DateTime<Utc>,
    /// The teacher's own sentence; the question prompt when they wrote none.
    pub headline: String,
    pub headline_written: bool,
    pub question_id: String,
    pub prompt: String,
    pub before: String,
    /// 下次再教: same and added segments (added ones are the highlighted text).
    pub after: Vec<Segment>,
    /// Only when the teacher ticked a bookmark for this very question.
    pub link: Option<Link>,
    /// Other changed questions, for 「看其他改動」.
    pub other_changes: usize,
}

pub async fn growth_for_teacher(db: &PgPool, teacher_id: i64) -> AppResult<Option<Growth>> {
    let latest: Option<(i64, i64, String, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT v.id, v.unit_id, u.title, v.completed_at, v.headline
           FROM core_versions v JOIN units u ON u.id = v.unit_id
          WHERE u.teacher_id = $1 AND u.deleted_at IS NULL
            AND v.phase = 'post' AND v.completed_at IS NOT NULL
            AND EXISTS (SELECT 1 FROM core_revision_cells c WHERE c.core_version_id = v.id AND c.added_chars + c.removed_chars > 0)
          ORDER BY v.completed_at DESC, v.id DESC LIMIT 1",
    )
    .bind(teacher_id)
    .fetch_optional(db)
    .await?;
    let Some((version_id, unit_id, unit_title, completed_at, headline)) = latest else {
        return Ok(None);
    };
    let mut conn = db.acquire().await?;
    let cells = cells(&mut conn, version_id).await?;
    let Some(top) = most_changed(&cells) else {
        return Ok(None);
    };
    let written = !headline.is_empty();
    Ok(Some(Growth {
        unit_id,
        unit_title,
        version_id,
        completed_at,
        headline: if written {
            headline
        } else {
            top.prompt.clone()
        },
        headline_written: written,
        question_id: top.question_id.clone(),
        prompt: top.prompt.clone(),
        before: top.before.clone(),
        after: top.after_segments.clone(),
        link: top.link.clone(),
        other_changes: cells.iter().filter(|c| c.changed()).count() - 1,
    }))
}

/// 「修訂單元想法」 step of a unit on the home page.
#[derive(Debug, Clone, Serialize)]
pub struct ReviseStatus {
    pub done: bool,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Done once the unit has a completed revision; `completed_at` is the newest completion.
pub async fn revise_status(db: &PgPool, unit_id: i64) -> sqlx::Result<ReviseStatus> {
    let at: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(completed_at) FROM core_versions WHERE unit_id = $1 AND phase = 'post'",
    )
    .bind(unit_id)
    .fetch_one(db)
    .await?;
    Ok(ReviseStatus {
        done: at.is_some(),
        completed_at: at,
    })
}

/// The ticks the teacher currently has set on the version.
pub async fn active_link_keys(db: &PgPool, version_id: i64) -> sqlx::Result<Vec<LinkKey>> {
    sqlx::query_as(
        "SELECT l.core_focus_id, l.question_id, l.record_event_id
           FROM core_revision_links l
           JOIN core_versions v ON v.id = l.core_version_id
           JOIN record_events e ON e.id = l.record_event_id AND e.deleted_at IS NULL
                AND e.polarity = 'stuck'
           JOIN lesson_runs r ON r.id = e.lesson_run_id
           JOIN lessons ls ON ls.id = r.lesson_id AND ls.deleted_at IS NULL
           JOIN units u ON u.id = ls.unit_id AND u.id = v.unit_id AND u.deleted_at IS NULL
          WHERE l.core_version_id = $1 AND l.removed_at IS NULL
          ORDER BY l.id",
    )
    .bind(version_id)
    .fetch_all(db)
    .await
}

/// The teacher's units with a completed revision, with the newest completion time of each.
pub async fn revised_units(
    db: &PgPool,
    teacher_id: i64,
) -> sqlx::Result<HashMap<i64, DateTime<Utc>>> {
    Ok(sqlx::query_as::<_, (i64, DateTime<Utc>)>(
        "SELECT v.unit_id, MAX(v.completed_at) FROM core_versions v
           JOIN units u ON u.id = v.unit_id
          WHERE u.teacher_id = $1 AND u.deleted_at IS NULL AND v.phase = 'post'
            AND v.completed_at IS NOT NULL
          GROUP BY v.unit_id",
    )
    .bind(teacher_id)
    .fetch_all(db)
    .await?
    .into_iter()
    .collect())
}

/// Per-question view for the revision screen: the pre-unit answer of each (post focus, question).
pub fn before_map(cells: &[Cell]) -> BTreeMap<i64, BTreeMap<String, String>> {
    let mut map: BTreeMap<i64, BTreeMap<String, String>> = BTreeMap::new();
    for c in cells {
        map.entry(c.focus_id)
            .or_default()
            .insert(c.question_id.clone(), c.before.clone());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(d: &Diff) -> Vec<(&str, Kind)> {
        d.segments
            .iter()
            .map(|s| (s.text.as_str(), s.kind))
            .collect()
    }

    #[test]
    fn identical_text_has_one_same_segment() {
        let d = diff_chars("學生分不清", "學生分不清");
        assert_eq!(d.score(), 0);
        assert_eq!(kinds(&d), vec![("學生分不清", Kind::Same)]);
    }

    #[test]
    fn appended_text_is_added_by_unicode_chars() {
        let d = diff_chars("學生分不清。", "學生分不清，常漏逗號。");
        assert_eq!(d.removed_chars, 0);
        assert_eq!(d.added_chars, 5);
        let after: String = d.after_segments().iter().map(|s| s.text.as_str()).collect();
        assert_eq!(after, "學生分不清，常漏逗號。");
        let before: String = d
            .before_segments()
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(before, "學生分不清。");
    }

    #[test]
    fn replacement_counts_both_sides() {
        let d = diff_chars("abc", "axc");
        assert_eq!((d.added_chars, d.removed_chars), (1, 1));
        assert_eq!(
            kinds(&d),
            vec![
                ("a", Kind::Same),
                ("b", Kind::Removed),
                ("x", Kind::Added),
                ("c", Kind::Same)
            ]
        );
    }

    #[test]
    fn empty_sides() {
        assert_eq!(diff_chars("", "新").added_chars, 1);
        assert_eq!(diff_chars("舊", "").removed_chars, 1);
        assert_eq!(diff_chars("", "").segments, vec![]);
    }

    #[test]
    fn huge_middle_falls_back_to_a_full_replacement() {
        let a = "甲".repeat(2_500);
        let b = "乙".repeat(2_500);
        let d = diff_chars(&a, &b);
        assert_eq!((d.added_chars, d.removed_chars), (2_500, 2_500));
    }

    #[test]
    fn headline_is_trimmed_and_capped() {
        assert_eq!(headline_of(Some("  想到了  ")).unwrap(), "想到了");
        assert_eq!(headline_of(None).unwrap(), "");
        assert!(headline_of(Some(&"字".repeat(81))).is_err());
        assert!(headline_of(Some(&"字".repeat(80))).is_ok());
    }
}
