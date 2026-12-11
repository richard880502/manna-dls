//! What the teacher's home page and sidebar show about her own work (`GET /api/home`): the counts
//! beside the 我的課例 links, the unit she touched last with its five-step checklist, and a
//! 「那年今天」 look back. Everything is derived from rows that exist; nothing is stored here.
//! The display name (稱呼) lives here too: it is the teacher's alone and goes into no other payload.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::PgPool;

use crate::core_revision::{self, Growth};
use crate::error::{AppError, AppResult};
use crate::unit_store::{Unit, UNIT_SELECT};

/// The longest 稱呼, in characters.
pub const DISPLAY_NAME_MAX: usize = 20;
/// The longest 姓氏 (issue #281): a family name, Chinese or not («歐陽», «Lin»).
/// The longest 公開名稱 (characters).
pub const PUBLIC_NAME_MAX: usize = 20;

/// The five steps of a unit, in the order the checklist lists them.
const STEP_KEYS: [&str; 5] = ["core", "plan", "record", "reflect", "revise"];

/// Counts for the sidebar (`nav`).
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Nav {
    /// The rows of 我的作品 (`/prep`): conversations, worksheets made on their own and 逐步設計 lessons.
    pub prep_count: i64,
    /// Ended lesson runs (課堂紀錄).
    pub run_count: i64,
    /// Ended runs whose 課後補寫 was not done yet (課程反思).
    pub reflections_pending: i64,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub key: &'static str,
    pub done: bool,
    /// When the step was last done (the day the checklist shows).
    pub at: Option<DateTime<Utc>>,
    /// A short note under the step, e.g. 「3 個標記」 for 課堂紀錄.
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Next {
    pub key: &'static str,
    pub hint: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RecentUnit {
    pub id: i64,
    pub title: String,
    pub updated_at: DateTime<Utc>,
    /// How many of the five steps are done.
    pub done: usize,
    pub steps: Vec<Step>,
    pub next: Option<Next>,
}

#[derive(Debug, Serialize)]
pub struct Lookback {
    pub unit_id: i64,
    pub title: String,
    pub started_on: NaiveDate,
}

#[derive(Debug, Serialize)]
pub struct Home {
    pub nav: Nav,
    pub recent_unit: Option<RecentUnit>,
    /// Other units with work in them whose 修訂單元想法 is not completed.
    pub other_units_in_progress: i64,
    /// 「你多想到了這些」: the newest completed revision's most changed question; null when no
    /// unit has a completed revision, or nothing changed in it.
    pub growth: Option<Growth>,
    pub lookback: Option<Lookback>,
}

pub async fn load(db: &PgPool, teacher_id: i64) -> AppResult<Home> {
    crate::record::clock::expire_runs(db).await?;
    let nav = nav(db, teacher_id).await?;
    let mut units: Vec<Unit> = sqlx::query_as(&format!("{UNIT_SELECT} ORDER BY u.id DESC"))
        .bind(teacher_id)
        .fetch_all(db)
        .await?;
    // A unit's last activity also counts the prep conversations and draft reviews tied to it (the
    // plan step counts them too).
    let extra: Vec<(i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT unit_id, MAX(at) FROM (
             SELECT s.unit_id, s.updated_at AS at FROM prep_sessions s
              WHERE s.teacher_id = $1 AND s.deleted_at IS NULL AND s.unit_id IS NOT NULL
             UNION ALL
             SELECT d.unit_id, d.created_at FROM draft_reviews d
              WHERE d.teacher_id = $1 AND d.unit_id IS NOT NULL
         ) x GROUP BY unit_id",
    )
    .bind(teacher_id)
    .fetch_all(db)
    .await?;
    for (unit_id, at) in extra {
        if let Some(unit) = units.iter_mut().find(|u| u.id == unit_id) {
            unit.last_activity_at = unit.last_activity_at.max(at);
        }
    }
    units.sort_by(|a, b| {
        b.last_activity_at
            .cmp(&a.last_activity_at)
            .then(b.id.cmp(&a.id))
    });
    let revised = revised_units(db, teacher_id).await?;
    let (recent_unit, other_units_in_progress) = match units.first() {
        None => (None, 0),
        Some(unit) => {
            let steps = steps_of(db, unit.id, revised.get(&unit.id).copied()).await?;
            let others = units[1..]
                .iter()
                .filter(|u| u.last_activity_at > u.created_at && !revised.contains_key(&u.id))
                .count() as i64;
            (Some(recent_unit(unit, steps)), others)
        }
    };
    Ok(Home {
        nav,
        recent_unit,
        other_units_in_progress,
        growth: core_revision::growth_for_teacher(db, teacher_id).await?,
        lookback: lookback(db, teacher_id).await?,
    })
}

async fn nav(db: &PgPool, teacher_id: i64) -> AppResult<Nav> {
    Ok(sqlx::query_as(
        "SELECT
           (SELECT COUNT(*) FROM prep_sessions s WHERE s.teacher_id = $1 AND s.deleted_at IS NULL)
         + (SELECT COUNT(*) FROM worksheets w
             WHERE w.teacher_id = $1 AND w.deleted_at IS NULL AND w.prep_session_id IS NULL
               AND EXISTS (SELECT 1 FROM worksheet_versions v WHERE v.worksheet_id = w.id))
         + (SELECT COUNT(*) FROM lessons l JOIN units u ON u.id = l.unit_id
             WHERE u.teacher_id = $1 AND l.deleted_at IS NULL AND u.deleted_at IS NULL
               AND (l.stepwise OR EXISTS (SELECT 1 FROM lesson_sop_versions v WHERE v.lesson_id = l.id)))
           AS prep_count,
           (SELECT COUNT(*) FROM lesson_runs r JOIN lessons l ON l.id = r.lesson_id
              JOIN units u ON u.id = l.unit_id
             WHERE u.teacher_id = $1 AND l.deleted_at IS NULL AND u.deleted_at IS NULL
               AND r.ended_at IS NOT NULL) AS run_count,
           (SELECT COUNT(*) FROM lesson_runs r JOIN lessons l ON l.id = r.lesson_id
              JOIN units u ON u.id = l.unit_id
             WHERE u.teacher_id = $1 AND l.deleted_at IS NULL AND u.deleted_at IS NULL
               AND r.ended_at IS NOT NULL AND r.review_completed_at IS NULL) AS reflections_pending",
    )
    .bind(teacher_id)
    .fetch_one(db)
    .await?)
}

/// The units whose 修訂單元想法 (the post-teaching CoRe) is completed, with the completion time.
async fn revised_units(db: &PgPool, teacher_id: i64) -> AppResult<HashMap<i64, DateTime<Utc>>> {
    Ok(core_revision::revised_units(db, teacher_id).await?)
}

/// The 修訂單元想法 step: done once the unit has a completed revision, dated by the newest one.
fn revise_step(completed_at: Option<DateTime<Utc>>) -> Step {
    Step {
        key: "revise",
        done: completed_at.is_some(),
        at: completed_at,
        note: None,
    }
}

#[derive(sqlx::FromRow)]
struct Facts {
    core_at: Option<DateTime<Utc>>,
    plan_at: Option<DateTime<Utc>>,
    record_at: Option<DateTime<Utc>>,
    marks: i64,
    reflect_at: Option<DateTime<Utc>>,
}

async fn steps_of(
    db: &PgPool,
    unit_id: i64,
    revised: Option<DateTime<Utc>>,
) -> AppResult<Vec<Step>> {
    let facts: Facts = sqlx::query_as(
        "SELECT
           (SELECT cv.completed_at FROM core_versions cv
             WHERE cv.unit_id = $1 AND cv.phase = 'pre'
             ORDER BY cv.version_no DESC LIMIT 1) AS core_at,
           (SELECT MAX(at) FROM (
               SELECT l.created_at AS at FROM lessons l
                WHERE l.unit_id = $1 AND l.deleted_at IS NULL
               UNION ALL
               SELECT v.created_at FROM lesson_versions v JOIN lessons l ON l.id = v.lesson_id
                WHERE l.unit_id = $1 AND l.deleted_at IS NULL
               UNION ALL
               SELECT v.created_at FROM lesson_sop_versions v JOIN lessons l ON l.id = v.lesson_id
                WHERE l.unit_id = $1 AND l.deleted_at IS NULL
               UNION ALL
               SELECT w.updated_at FROM worksheets w JOIN lessons l ON l.id = w.lesson_id
                WHERE l.unit_id = $1 AND l.deleted_at IS NULL AND w.deleted_at IS NULL AND w.generated
               UNION ALL
               SELECT s.updated_at FROM prep_sessions s
                WHERE s.unit_id = $1 AND s.deleted_at IS NULL
               UNION ALL
               SELECT d.created_at FROM draft_reviews d WHERE d.unit_id = $1
           ) plan) AS plan_at,
           (SELECT MAX(r.ended_at) FROM lesson_runs r JOIN lessons l ON l.id = r.lesson_id
             WHERE l.unit_id = $1 AND l.deleted_at IS NULL AND r.ended_at IS NOT NULL) AS record_at,
           (SELECT COUNT(*) FROM record_events e
              JOIN lesson_runs r ON r.id = e.lesson_run_id JOIN lessons l ON l.id = r.lesson_id
             WHERE l.unit_id = $1 AND l.deleted_at IS NULL AND r.ended_at IS NOT NULL
               AND e.deleted_at IS NULL) AS marks,
           (SELECT MAX(r.review_completed_at) FROM lesson_runs r JOIN lessons l ON l.id = r.lesson_id
             WHERE l.unit_id = $1 AND l.deleted_at IS NULL AND r.ended_at IS NOT NULL) AS reflect_at",
    )
    .bind(unit_id)
    .fetch_one(db)
    .await?;
    Ok(vec![
        Step {
            key: "core",
            done: facts.core_at.is_some(),
            at: facts.core_at,
            note: None,
        },
        Step {
            key: "plan",
            done: facts.plan_at.is_some(),
            at: facts.plan_at,
            note: None,
        },
        Step {
            key: "record",
            done: facts.record_at.is_some(),
            at: facts.record_at,
            note: (facts.record_at.is_some() && facts.marks > 0)
                .then(|| format!("{} 個標記", facts.marks)),
        },
        Step {
            key: "reflect",
            done: facts.reflect_at.is_some(),
            at: facts.reflect_at,
            note: None,
        },
        revise_step(revised),
    ])
}

fn hint_of(key: &str) -> &'static str {
    match key {
        "core" => "先寫下單元想法",
        "plan" => "做教案或學習單",
        "record" => "上課時記下書籤",
        "reflect" => "下課後補寫",
        _ => "教完後 3–7 天",
    }
}

fn recent_unit(unit: &Unit, steps: Vec<Step>) -> RecentUnit {
    debug_assert_eq!(steps.len(), STEP_KEYS.len());
    let next = steps.iter().find(|s| !s.done).map(|s| Next {
        key: s.key,
        hint: hint_of(s.key),
    });
    RecentUnit {
        id: unit.id,
        title: unit.title.clone(),
        updated_at: unit.last_activity_at,
        done: steps.iter().filter(|s| s.done).count(),
        steps,
        next,
    }
}

/// 回顧: a unit created on this calendar day (Taipei) in an earlier year; failing that, the unit
/// whose age is closest to three months, if it is at least four weeks old. None: nothing to show.
async fn lookback(db: &PgPool, teacher_id: i64) -> AppResult<Option<Lookback>> {
    let row: Option<(i64, String, NaiveDate)> = sqlx::query_as(
        "WITH t AS (
            SELECT id, title, created_at,
                   (created_at AT TIME ZONE 'Asia/Taipei')::date AS day,
                   (now() AT TIME ZONE 'Asia/Taipei')::date AS today
              FROM units WHERE teacher_id = $1 AND deleted_at IS NULL
         )
         SELECT id, title, day FROM t
          WHERE to_char(day, 'MMDD') = to_char(today, 'MMDD') AND day < today
          ORDER BY day ASC, id LIMIT 1",
    )
    .bind(teacher_id)
    .fetch_optional(db)
    .await?;
    let row = match row {
        Some(row) => Some(row),
        None => {
            sqlx::query_as(
                "SELECT id, title, (created_at AT TIME ZONE 'Asia/Taipei')::date FROM units
                  WHERE teacher_id = $1 AND deleted_at IS NULL
                    AND created_at <= now() - interval '28 days'
                  ORDER BY abs(extract(epoch FROM (now() - created_at)) / 86400 - 91), id LIMIT 1",
            )
            .bind(teacher_id)
            .fetch_optional(db)
            .await?
        }
    };
    Ok(row.map(|(unit_id, title, started_on)| Lookback {
        unit_id,
        title,
        started_on,
    }))
}

/// Unicode format characters (category Cf): zero-width and bidirectional controls, which make a
/// name look different from what it is. Shared with the 關於我 labels ([`crate::teacher_tags`]).
pub(crate) fn is_format_char(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{0600}'..='\u{0605}' | '\u{061C}' | '\u{06DD}' | '\u{070F}' | '\u{180E}'
        | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0001}' | '\u{E0020}'..='\u{E007F}')
}

/// The 稱呼 as stored: trimmed, 1 to [`DISPLAY_NAME_MAX`] characters, or None when empty (cleared).
pub fn clean_display_name(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(name) = raw.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > DISPLAY_NAME_MAX {
        return Err(AppError::bad_request(format!(
            "稱呼最多 {DISPLAY_NAME_MAX} 個字。"
        )));
    }
    if name.chars().any(|c| c.is_control() || is_format_char(c)) {
        return Err(AppError::bad_request("稱呼不能包含換行或控制字元。"));
    }
    Ok(Some(name.to_string()))
}

/// The 公開名稱 as stored: trimmed, 1 to [`PUBLIC_NAME_MAX`] characters of letters (and the space,
/// hyphen, apostrophe or middle dot of a name), or None when empty (cleared). Other teachers read it
/// next to everything she shares under it, so no digits, links or controls (a research id or a web
/// address is not a name), and not 「一位老師」, which is what an anonymous post says.
pub fn clean_public_name(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(name) = raw.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > PUBLIC_NAME_MAX {
        return Err(AppError::bad_request(format!(
            "公開名稱最多 {PUBLIC_NAME_MAX} 個字。"
        )));
    }
    let fits = |c: char| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’' | '·' | '・');
    if !name.chars().all(fits) || name.chars().any(is_format_char) {
        return Err(AppError::bad_request(
            "公開名稱只能填文字，不能有數字、符號或網址。",
        ));
    }
    if name == crate::community::ANONYMOUS_NAME {
        return Err(AppError::bad_request(
            "「一位老師」是匿名分享時顯示的名字，請換一個公開名稱。",
        ));
    }
    Ok(Some(name.to_string()))
}

/// Saves the 公開名稱 (`None` clears it: what she shared under it then shows 「一位老師」 and links
/// nowhere, until she sets one again).
pub async fn set_public_name(
    db: &PgPool,
    teacher_id: i64,
    name: Option<&str>,
) -> AppResult<Option<String>> {
    let name = clean_public_name(name)?;
    sqlx::query("UPDATE teachers SET public_name = $2 WHERE id = $1")
        .bind(teacher_id)
        .bind(&name)
        .execute(db)
        .await?;
    // The value itself is not logged: only that it changed, and whether it is set now.
    crate::audit::log_usage(
        db,
        teacher_id,
        "public_name_changed",
        serde_json::json!({ "set": name.is_some() }),
    )
    .await?;
    Ok(name)
}

pub async fn set_display_name(
    db: &PgPool,
    teacher_id: i64,
    name: Option<&str>,
) -> AppResult<Option<String>> {
    let name = clean_display_name(name)?;
    sqlx::query("UPDATE teachers SET display_name = $2 WHERE id = $1")
        .bind(teacher_id)
        .bind(&name)
        .execute(db)
        .await?;
    // The value itself is not logged: only that it changed, and whether it is set now.
    crate::audit::log_usage(
        db,
        teacher_id,
        "display_name_changed",
        serde_json::json!({ "set": name.is_some() }),
    )
    .await?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_name_is_letters_only_and_never_the_anonymous_name() {
        assert_eq!(clean_public_name(None).unwrap(), None);
        assert_eq!(clean_public_name(Some("  ")).unwrap(), None);
        assert_eq!(
            clean_public_name(Some(" 小林老師 ")).unwrap().as_deref(),
            Some("小林老師")
        );
        assert_eq!(
            clean_public_name(Some("Ms O'Neil")).unwrap().as_deref(),
            Some("Ms O'Neil")
        );
        for bad in [
            "T-2026-001",
            "林老師1",
            "https://x.org",
            "林\n老師",
            "林\u{200b}老師",
            "一位老師",
        ] {
            assert!(clean_public_name(Some(bad)).is_err(), "{bad}");
        }
        assert!(clean_public_name(Some(&"字".repeat(21))).is_err());
        assert!(clean_public_name(Some(&"字".repeat(20))).is_ok());
    }

    #[test]
    fn a_display_name_is_trimmed_and_empty_clears() {
        assert_eq!(clean_display_name(None).unwrap(), None);
        assert_eq!(clean_display_name(Some("  ")).unwrap(), None);
        assert_eq!(
            clean_display_name(Some(" 林老師 ")).unwrap().as_deref(),
            Some("林老師")
        );
        assert!(clean_display_name(Some(&"字".repeat(21))).is_err());
        assert!(clean_display_name(Some(&"字".repeat(20))).is_ok());
        assert!(clean_display_name(Some("a\nb")).is_err());
        assert!(clean_display_name(Some("林\u{200b}老師")).is_err());
        assert!(clean_display_name(Some("a\u{202e}b")).is_err());
    }
}
