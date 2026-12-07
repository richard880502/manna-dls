//! 完成設定 (issue #313 B, docs/ONBOARDING.md §2): the home checklist of what a teacher has not
//! set up yet, and her choice to put it away. Whether an item is done is read from her own data
//! every time, so there is nothing to keep in step; only 「不用了」 is stored
//! (`teachers.setup_dismissed_at`), on the account, so another device does not ask again.

use serde::Serialize;
use serde_json::json;
use sqlx::PgPool;

use crate::audit::log_usage;
use crate::error::AppResult;
use crate::preferences;

/// One line of the checklist. `id` is fixed: `about`, `tags`, `card`, `preferences`, `habits`.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Item {
    pub id: &'static str,
    pub done: bool,
}

#[derive(Debug, Serialize)]
pub struct Setup {
    /// She pressed 「不用了」: the checklist is not shown, whatever is left.
    pub dismissed: bool,
    /// In the order the checklist shows them; `card` only while the community is on.
    pub items: Vec<Item>,
}

/// What `teacher_id` has set up. 關於你 is done with a 稱呼 and a 開始任教學年度 (the 姓氏 is only
/// for sharing as 「王老師」, so it is not asked for); 備課偏好 with P2–P5 all answered.
pub async fn load(db: &PgPool, teacher_id: i64) -> AppResult<Setup> {
    let row: (bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT t.setup_dismissed_at IS NOT NULL,
                COALESCE(btrim(t.display_name), '') <> '',
                EXISTS (SELECT 1 FROM teacher_tags g WHERE g.teacher_id = t.id AND g.removed_at IS NULL),
                EXISTS (SELECT 1 FROM community_profiles p WHERE p.teacher_id = t.id),
                EXISTS (SELECT 1 FROM teacher_memories m WHERE m.teacher_id = t.id AND m.invalid_at IS NULL)
           FROM teachers t WHERE t.id = $1",
    )
    .bind(teacher_id)
    .fetch_one(db)
    .await?;
    let (dismissed, named, tagged, carded, habits) = row;
    let answers = preferences::latest_answers(db, teacher_id).await?;
    let preferred = answers.start_from.is_some()
        && !answers.hardest.is_empty()
        && answers.ai_experience.is_some()
        && answers.detail.is_some();
    let mut items = vec![
        Item {
            id: "about",
            done: named && answers.teaching_start_year.is_some(),
        },
        Item {
            id: "tags",
            done: tagged,
        },
    ];
    if crate::settings::community_enabled(db).await? {
        items.push(Item {
            id: "card",
            done: carded,
        });
    }
    items.push(Item {
        id: "preferences",
        done: preferred,
    });
    items.push(Item {
        id: "habits",
        done: habits,
    });
    Ok(Setup { dismissed, items })
}

/// 「不用了」 (or taking it back from 個人設定). Logged as `setup_checklist_dismissed` with how
/// many items were done then, when the choice changes.
pub async fn set_dismissed(db: &PgPool, teacher_id: i64, dismissed: bool) -> AppResult<Setup> {
    let changed = sqlx::query(
        "UPDATE teachers SET setup_dismissed_at = CASE WHEN $2 THEN now() END
          WHERE id = $1 AND (setup_dismissed_at IS NOT NULL) <> $2",
    )
    .bind(teacher_id)
    .bind(dismissed)
    .execute(db)
    .await?
    .rows_affected()
        > 0;
    let setup = load(db, teacher_id).await?;
    if changed {
        log_usage(
            db,
            teacher_id,
            "setup_checklist_dismissed",
            json!({
                "dismissed": dismissed,
                "done": setup.items.iter().filter(|i| i.done).count(),
                "total": setup.items.len(),
            }),
        )
        .await?;
    }
    Ok(setup)
}
