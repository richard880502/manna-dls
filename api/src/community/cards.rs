//! 老師名片 (issue #313, docs/COMMUNITY.md「名片」): the 公開名稱 on the wall links to the teacher's
//! card: her name and 大頭貼, what she chose to tell the others about herself, and what she shares
//! under that name.
//!
//! Privacy, the reason for most of the shape here:
//! - One card per teacher (`community_cards`), reached by a random `key`, never by the teacher id or
//!   the research id (which other teachers never see). Anonymous posts have no card and are never
//!   listed on one, and no response carries a teacher id or a number that could be walked.
//! - The personal part (`community_profiles`, `teacher_tags.on_card`) is off until she turns it
//!   on, item by item. Her own words (介紹, 學段, 科目, 關鍵字) follow the resources switch like a
//!   post's 說明; 年資 is a band worked out from 開始任教學年度, never the year.
//! - The PI may hide the personal part and the 大頭貼 (the works stay); teachers may report it.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use super::reports::{self, Reported};
use super::{post_on_wall, require_enabled, require_resources, Page, Query, ShareName};
use crate::audit::log_usage;
use crate::avatars::Avatar;
use crate::error::{AppError, AppResult};
use crate::home::is_format_char;
use crate::preferences;
use crate::AppState;

pub const MSG_NO_CARD: &str = "找不到這張名片。";
pub const MAX_INTRO_CHARS: usize = 60;
pub const MAX_STAGE_CHARS: usize = 20;
pub const MAX_SUBJECT_CHARS: usize = 20;

/// The card of `teacher_id`, made when there is none; its key.
pub(crate) async fn ensure(conn: &mut PgConnection, teacher_id: i64) -> sqlx::Result<String> {
    // The no-op update is what lets `RETURNING` give the key of a card that already exists.
    sqlx::query_scalar(
        "INSERT INTO community_cards (teacher_id, name_kind) VALUES ($1, $2)
         ON CONFLICT (teacher_id, name_kind) DO UPDATE SET name_kind = EXCLUDED.name_kind
         RETURNING key",
    )
    .bind(teacher_id)
    .bind(ShareName::Name.as_str())
    .fetch_one(conn)
    .await
}

/// Whose card a key opens, and the name it shows now.
struct Owner {
    card_id: i64,
    teacher_id: i64,
    name: String,
}

/// The card behind `key`, named by her 公開名稱. A card whose owner has cleared it has no name and
/// is not found, like an unknown key (her named posts then show 「一位老師」 and link nowhere).
async fn owner_of(db: &PgPool, key: &str) -> AppResult<Owner> {
    let row: Option<(i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT c.id, c.teacher_id, NULLIF(btrim(t.public_name), '')
           FROM community_cards c JOIN teachers t ON t.id = c.teacher_id
          WHERE c.key = $1",
    )
    .bind(key)
    .fetch_optional(db)
    .await?;
    match row {
        Some((card_id, teacher_id, Some(name))) => Ok(Owner {
            card_id,
            teacher_id,
            name,
        }),
        _ => Err(AppError::not_found(MSG_NO_CARD)),
    }
}

// ---------------------------------------------------------------- the card others see

/// What a 「王老師」 card says about its owner: only what she chose to show. An item she did not
/// show is null (or no tags).
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Profile {
    pub intro: Option<String>,
    pub stage: Option<String>,
    pub subject: Option<String>,
    /// A band of years, 「4–7 年」.
    pub years: Option<String>,
    pub tags: Vec<String>,
}

impl Profile {
    fn is_empty(&self) -> bool {
        self == &Profile::default()
    }
}

#[derive(Debug, Serialize)]
pub struct TeacherCard {
    pub key: String,
    /// Her 公開名稱.
    pub name: String,
    /// Her 大頭貼 (none when she has none, or the PI hid the card's personal part).
    pub avatar: Option<Avatar>,
    pub is_mine: bool,
    /// Only when she shows something and the PI has not hidden it.
    pub profile: Option<Profile>,
    /// Worksheets on the wall under this name.
    pub worksheets: i64,
    /// 資源 on the wall under this name (0 while the resources switch is off).
    pub resources: i64,
}

/// The stored personal part of a card.
#[derive(Debug, Default, Clone, sqlx::FromRow)]
struct Stored {
    intro: String,
    show_intro: bool,
    stage: String,
    show_stage: bool,
    subject: String,
    show_subject: bool,
    show_years: bool,
    hidden: bool,
}

async fn stored(db: impl sqlx::PgExecutor<'_>, teacher_id: i64) -> sqlx::Result<Stored> {
    Ok(sqlx::query_as(
        "SELECT intro, show_intro, stage, show_stage, subject, show_subject, show_years,
                (hidden_at IS NOT NULL) AS hidden
           FROM community_profiles WHERE teacher_id = $1",
    )
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .unwrap_or_default())
}

/// 「4–7 年」: the band of years (issue #287's four) shown for 開始任教學年度.
pub fn years_label(years: i32) -> &'static str {
    match preferences::ai_band(years) {
        "0-3" => "0–3 年",
        "4-7" => "4–7 年",
        "8-15" => "8–15 年",
        _ => "16 年以上",
    }
}

/// The band for the teacher's latest 開始任教學年度; none without one.
async fn years_of(db: &PgPool, teacher_id: i64) -> sqlx::Result<Option<String>> {
    let answers = preferences::latest_answers(db, teacher_id).await?;
    Ok(answers
        .experience_years(preferences::current_academic_year())
        .map(|y| years_label(y).to_string()))
}

/// The labels of the teacher's 「我的關鍵字」 she put on her card, in her order.
async fn card_tags(db: &PgPool, teacher_id: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT label FROM teacher_tags
          WHERE teacher_id = $1 AND removed_at IS NULL AND on_card
          ORDER BY position, id",
    )
    .bind(teacher_id)
    .fetch_all(db)
    .await
}

fn shown(show: bool, text: &str) -> Option<String> {
    let text = text.trim();
    (show && !text.is_empty()).then(|| text.to_string())
}

/// What `s` shows (not looking at `hidden`: the PI's list reads it too), `words_on` saying whether
/// her own words may be shown (the resources switch).
async fn profile_of(
    db: &PgPool,
    teacher_id: i64,
    s: &Stored,
    words_on: bool,
) -> sqlx::Result<Profile> {
    let years = if s.show_years {
        years_of(db, teacher_id).await?
    } else {
        None
    };
    let tags = if words_on {
        card_tags(db, teacher_id).await?
    } else {
        Vec::new()
    };
    Ok(Profile {
        intro: shown(words_on && s.show_intro, &s.intro),
        stage: shown(words_on && s.show_stage, &s.stage),
        subject: shown(words_on && s.show_subject, &s.subject),
        years,
        tags,
    })
}

/// The personal part another teacher sees on the 「王老師」 card of `teacher_id`, if any.
async fn public_profile(db: &PgPool, teacher_id: i64) -> AppResult<Option<Profile>> {
    let s = stored(db, teacher_id).await?;
    if s.hidden {
        return Ok(None);
    }
    let words_on = crate::settings::community_resources_enabled(db).await?;
    let profile = profile_of(db, teacher_id, &s, words_on).await?;
    Ok((!profile.is_empty()).then_some(profile))
}

/// The 大頭貼 others see on her card and next to her name: none while the PI has hidden the card's
/// personal part.
async fn public_avatar(db: &PgPool, teacher_id: i64) -> sqlx::Result<Option<Avatar>> {
    let (preset, image, hidden): (Option<String>, Option<String>, bool) = sqlx::query_as(
        "SELECT t.avatar_preset,
                (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = t.id),
                EXISTS (SELECT 1 FROM community_profiles p
                         WHERE p.teacher_id = t.id AND p.hidden_at IS NOT NULL)
           FROM teachers t WHERE t.id = $1",
    )
    .bind(teacher_id)
    .fetch_one(db)
    .await?;
    Ok(if hidden {
        None
    } else {
        Avatar::of(preset, image)
    })
}

/// `GET /api/community/teachers/{key}`: the card, logged as `community_card_view` unless
/// `log_view` is false (the PI: her look is moderation, not a teacher's use of the wall, like the
/// preview of a post) or `preview` is set on her own card (個人設定's header shows it on every
/// visit: she did not open her card, #339). Someone else's card is logged even with `preview`.
pub async fn view(
    state: &AppState,
    viewer: i64,
    key: &str,
    log_view: bool,
    preview: bool,
) -> AppResult<TeacherCard> {
    require_enabled(&state.db).await?;
    let owner = owner_of(&state.db, key).await?;
    let profile = public_profile(&state.db, owner.teacher_id).await?;
    let avatar = public_avatar(&state.db, owner.teacher_id).await?;
    let worksheets: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM worksheets w JOIN community_posts cp ON cp.worksheet_id = w.id
          WHERE w.teacher_id = $1 AND cp.share_name = $2 AND w.deleted_at IS NULL AND {}",
        post_on_wall("cp")
    ))
    .bind(owner.teacher_id)
    .bind(ShareName::Name.as_str())
    .fetch_one(&state.db)
    .await?;
    let resources: i64 = if crate::settings::community_resources_enabled(&state.db).await? {
        sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM community_posts cp
              WHERE cp.kind = 'resource' AND cp.teacher_id = $1 AND cp.share_name = $2 AND {}",
            post_on_wall("cp")
        ))
        .bind(owner.teacher_id)
        .bind(ShareName::Name.as_str())
        .fetch_one(&state.db)
        .await?
    } else {
        0
    };
    let is_mine = owner.teacher_id == viewer;
    // The viewer, the card and the time: never the name on it.
    if log_view && !(preview && is_mine) {
        log_usage(
            &state.db,
            viewer,
            "community_card_view",
            json!({"card_id": owner.card_id, "own": is_mine}),
        )
        .await?;
    }
    Ok(TeacherCard {
        key: key.to_string(),
        name: owner.name,
        avatar,
        is_mine,
        profile,
        worksheets,
        resources,
    })
}

/// `GET /api/community/teachers/{key}/worksheets`: the worksheets on the wall under the card's
/// name, searched, filtered and sorted like 探索.
pub async fn worksheets(state: &AppState, viewer: i64, key: &str, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    let owner = owner_of(&state.db, key).await?;
    super::page(
        &state.db,
        viewer,
        q,
        super::Scope::Card(owner.teacher_id, ShareName::Name),
    )
    .await
}

/// `GET /api/community/teachers/{key}/resources`: the 資源 on the wall under the card's name.
pub async fn resources(
    state: &AppState,
    viewer: i64,
    key: &str,
    q: &super::resources::Query,
) -> AppResult<super::resources::Page> {
    require_resources(&state.db).await?;
    let owner = owner_of(&state.db, key).await?;
    super::resources::of_card(&state.db, viewer, q, owner.teacher_id, ShareName::Name).await
}

// ---------------------------------------------------------------- 回報

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRequest {
    /// Optional words for the PI.
    #[serde(default)]
    pub note: Option<String>,
}

/// `POST /api/community/teachers/{key}/report`: reports the personal part of a card. Only a card
/// that shows one to the reporter can be reported (404 otherwise, like a post off the wall); the
/// rest is the rule of post reports (not one's own, once per teacher, the shared daily limit).
pub async fn report(
    state: &AppState,
    reporter: i64,
    key: &str,
    req: ReportRequest,
) -> AppResult<Reported> {
    require_enabled(&state.db).await?;
    let note = reports::clean_note(req.note)?;
    let owner = owner_of(&state.db, key).await?;
    if public_profile(&state.db, owner.teacher_id).await?.is_none()
        && public_avatar(&state.db, owner.teacher_id)
            .await?
            .is_none_or(|a| !matches!(a, Avatar::Image(_)))
    {
        return Err(AppError::not_found(
            "這張名片沒有可以回報的個人資訊，它可能已經隱藏或改掉了。",
        ));
    }
    if owner.teacher_id == reporter {
        return Err(AppError::bad_request("這是你自己的名片，不能回報。"));
    }
    let mut tx = state.db.begin().await?;
    reports::take_turn(&mut tx, reporter).await?;
    let before: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM community_card_reports
                         WHERE teacher_id = $1 AND reporter_id = $2)",
    )
    .bind(owner.teacher_id)
    .bind(reporter)
    .fetch_one(&mut *tx)
    .await?;
    if before {
        // Said the same way whatever became of the first report.
        return Ok(Reported {
            reported: true,
            already: true,
        });
    }
    reports::check_daily_limit(&mut tx, reporter).await?;
    sqlx::query(
        "INSERT INTO community_card_reports (teacher_id, reporter_id, note) VALUES ($1, $2, $3)",
    )
    .bind(owner.teacher_id)
    .bind(reporter)
    .bind(&note)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        reporter,
        "community_card_report",
        json!({"card_id": owner.card_id, "has_note": !note.is_empty()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Reported {
        reported: true,
        already: false,
    })
}

// ---------------------------------------------------------------- 我的名片

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct MyTag {
    pub id: i64,
    pub label: String,
    pub on_card: bool,
}

/// 我的名片: what the teacher stored, whether each item is on the card, and her card's key (to
/// look at it as the others do).
#[derive(Debug, Serialize)]
pub struct MyCard {
    pub research_id: String,
    /// Her 公開名稱; while she has none, the others see no card (and her posts can only be anonymous).
    pub public_name: Option<String>,
    pub card_key: String,
    pub avatar: Option<Avatar>,
    pub intro: String,
    pub show_intro: bool,
    pub stage: String,
    pub show_stage: bool,
    pub subject: String,
    pub show_subject: bool,
    pub show_years: bool,
    /// The band 年資 would show; None without 開始任教學年度.
    pub years: Option<String>,
    pub tags: Vec<MyTag>,
    /// The PI hid the personal part.
    pub hidden: bool,
    /// The resources switch: off, her own words are not shown to the others.
    pub text_shown: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MyCardInput {
    pub intro: String,
    pub show_intro: bool,
    pub stage: String,
    pub show_stage: bool,
    pub subject: String,
    pub show_subject: bool,
    pub show_years: bool,
    /// The ids of the 「我的關鍵字」 to show; every other one is taken off.
    pub card_tags: Vec<i64>,
}

/// `GET /api/community/my-card`.
pub async fn mine(state: &AppState, teacher_id: i64) -> AppResult<MyCard> {
    require_enabled(&state.db).await?;
    let card_key = ensure(&mut *state.db.acquire().await?, teacher_id).await?;
    let (research_id, public_name, preset, image): (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT t.research_id, NULLIF(btrim(t.public_name), ''), t.avatar_preset,
                (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = t.id)
           FROM teachers t WHERE t.id = $1",
    )
    .bind(teacher_id)
    .fetch_one(&state.db)
    .await?;
    let s = stored(&state.db, teacher_id).await?;
    let tags: Vec<MyTag> = sqlx::query_as(
        "SELECT id, label, on_card FROM teacher_tags
          WHERE teacher_id = $1 AND removed_at IS NULL ORDER BY position, id",
    )
    .bind(teacher_id)
    .fetch_all(&state.db)
    .await?;
    Ok(MyCard {
        research_id,
        public_name,
        card_key,
        avatar: Avatar::of(preset, image),
        intro: s.intro,
        show_intro: s.show_intro,
        stage: s.stage,
        show_stage: s.show_stage,
        subject: s.subject,
        show_subject: s.show_subject,
        show_years: s.show_years,
        years: years_of(&state.db, teacher_id).await?,
        tags,
        hidden: s.hidden,
        text_shown: crate::settings::community_resources_enabled(&state.db).await?,
    })
}

/// One line of the teacher's own words: trimmed, at most `max` characters, no line breaks,
/// control or invisible characters (they could make the card read differently than it shows).
fn clean_line(what: &str, raw: &str, max: usize) -> AppResult<String> {
    let text = raw.trim();
    if text.chars().count() > max {
        return Err(AppError::bad_request(format!("{what}最多 {max} 個字。")));
    }
    if text.chars().any(|c| c.is_control() || is_format_char(c)) {
        return Err(AppError::bad_request(format!(
            "{what}不能換行，也不能有看不見的字元。"
        )));
    }
    Ok(text.to_string())
}

/// What the others would see, as a comparable value: logged when it changes.
#[derive(PartialEq, Eq)]
struct Public {
    intro: Option<String>,
    stage: Option<String>,
    subject: Option<String>,
    years: bool,
    tags: BTreeSet<i64>,
}

impl Public {
    fn of(s: &Stored, tags: BTreeSet<i64>) -> Self {
        Public {
            intro: shown(s.show_intro, &s.intro),
            stage: shown(s.show_stage, &s.stage),
            subject: shown(s.show_subject, &s.subject),
            years: s.show_years,
            tags,
        }
    }
}

/// `PUT /api/community/my-card`: replaces the personal part. Logged
/// (`community_card_settings_changed`, what is shown, never the words) when what the others would
/// see changes. A card the PI hid stays hidden.
pub async fn set_mine(state: &AppState, teacher_id: i64, req: MyCardInput) -> AppResult<MyCard> {
    require_enabled(&state.db).await?;
    let intro = clean_line("一句話介紹", &req.intro, MAX_INTRO_CHARS)?;
    let stage = clean_line("任教學段", &req.stage, MAX_STAGE_CHARS)?;
    let subject = clean_line("科目", &req.subject, MAX_SUBJECT_CHARS)?;
    let wanted: BTreeSet<i64> = req.card_tags.iter().copied().collect();

    let mut tx = state.db.begin().await?;
    // Two saves at once take turns on the teacher's row, so the logged change is the real one.
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR NO KEY UPDATE")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    ensure(&mut tx, teacher_id).await?;
    let active: Vec<(i64, bool)> = sqlx::query_as(
        "SELECT id, on_card FROM teacher_tags WHERE teacher_id = $1 AND removed_at IS NULL",
    )
    .bind(teacher_id)
    .fetch_all(&mut *tx)
    .await?;
    if wanted.iter().any(|id| !active.iter().any(|(a, _)| a == id)) {
        return Err(AppError::bad_request(
            "找不到這個關鍵字，它可能已經移除了。請重新整理頁面。",
        ));
    }
    let before_tags: BTreeSet<i64> = active
        .iter()
        .filter(|(_, on)| *on)
        .map(|(id, _)| *id)
        .collect();
    let before = stored(&mut *tx, teacher_id).await?;
    let after = Stored {
        intro,
        show_intro: req.show_intro,
        stage,
        show_stage: req.show_stage,
        subject,
        show_subject: req.show_subject,
        show_years: req.show_years,
        hidden: before.hidden,
    };
    // `hidden_at` is never written here: a card the PI hid stays hidden when it is edited.
    sqlx::query(
        "INSERT INTO community_profiles
             (teacher_id, intro, show_intro, stage, show_stage, subject, show_subject, show_years)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (teacher_id) DO UPDATE
            SET intro = EXCLUDED.intro, show_intro = EXCLUDED.show_intro,
                stage = EXCLUDED.stage, show_stage = EXCLUDED.show_stage,
                subject = EXCLUDED.subject, show_subject = EXCLUDED.show_subject,
                show_years = EXCLUDED.show_years, updated_at = now()",
    )
    .bind(teacher_id)
    .bind(&after.intro)
    .bind(after.show_intro)
    .bind(&after.stage)
    .bind(after.show_stage)
    .bind(&after.subject)
    .bind(after.show_subject)
    .bind(after.show_years)
    .execute(&mut *tx)
    .await?;
    let ids: Vec<i64> = wanted.iter().copied().collect();
    sqlx::query(
        "UPDATE teacher_tags SET on_card = (id = ANY($2))
          WHERE teacher_id = $1 AND removed_at IS NULL",
    )
    .bind(teacher_id)
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    let (old, new) = (Public::of(&before, before_tags), Public::of(&after, wanted));
    if old != new {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_card_settings_changed",
            json!({
                "intro": new.intro.is_some(), "stage": new.stage.is_some(),
                "subject": new.subject.is_some(), "years": new.years, "tags": new.tags.len(),
                // A shown item whose words changed (the words themselves are never logged).
                "edited": (old.intro.is_some() && new.intro.is_some() && old.intro != new.intro)
                    || (old.stage.is_some() && new.stage.is_some() && old.stage != new.stage)
                    || (old.subject.is_some() && new.subject.is_some() && old.subject != new.subject),
            }),
        )
        .await?;
    }
    tx.commit().await?;
    mine(state, teacher_id).await
}

// ---------------------------------------------------------------- the PI

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminQuery {
    /// `true`: only hidden cards; `false`: only the ones shown; absent: both.
    pub hidden: Option<bool>,
    /// `true`: only cards with an unresolved report, the most recently reported first.
    pub reported: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AdminReport {
    pub id: i64,
    /// The reporter's words, for the PI only.
    pub note: String,
    /// The reporter's research id.
    pub research_id: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct AdminCard {
    pub key: String,
    /// The owner's research id: the PI sees who it is.
    pub research_id: String,
    /// Her 公開名稱, or None once she cleared it.
    pub name: Option<String>,
    /// Her 大頭貼, hidden or not (the PI sees what the teacher chose).
    pub avatar: Option<Avatar>,
    /// What the teacher chose to show, whatever the switches say (the PI reads it all).
    pub intro: Option<String>,
    pub stage: Option<String>,
    pub subject: Option<String>,
    pub years: Option<String>,
    pub tags: Vec<String>,
    pub hidden: bool,
    pub hidden_at: Option<DateTime<Utc>>,
    pub reports_open: i64,
    pub last_reported_at: Option<DateTime<Utc>>,
    pub reports: Vec<AdminReport>,
}

#[derive(Debug, Serialize)]
pub struct AdminPage {
    pub items: Vec<AdminCard>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(sqlx::FromRow)]
struct AdminRow {
    key: String,
    teacher_id: i64,
    research_id: String,
    name: Option<String>,
    avatar_preset: Option<String>,
    avatar_image: Option<String>,
    #[sqlx(flatten)]
    stored: Stored,
    hidden_at: Option<DateTime<Utc>>,
    reports_open: i64,
    last_reported_at: Option<DateTime<Utc>>,
    total: i64,
}

/// `GET /api/admin/community/cards`: the cards that show something (or an uploaded 大頭貼), were
/// hidden, or were reported, newest change first (with `reported`, the most recently reported first).
pub async fn admin_list(state: &AppState, q: &AdminQuery) -> AppResult<AdminPage> {
    require_enabled(&state.db).await?;
    let (limit, offset) = super::clamp_paging(q.limit, q.offset);
    let only_reported = q.reported == Some(true);
    let rows: Vec<AdminRow> = sqlx::query_as(
        "SELECT c.key, t.id AS teacher_id, t.research_id,
                NULLIF(btrim(t.public_name), '') AS name, t.avatar_preset,
                (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = t.id) AS avatar_image,
                p.intro, p.show_intro, p.stage, p.show_stage, p.subject, p.show_subject, p.show_years,
                (p.hidden_at IS NOT NULL) AS hidden, p.hidden_at,
                COALESCE(r.open, 0) AS reports_open, r.last_reported_at,
                COUNT(*) OVER () AS total
           FROM community_profiles p
           JOIN teachers t ON t.id = p.teacher_id
           JOIN community_cards c ON c.teacher_id = p.teacher_id
           LEFT JOIN LATERAL (
                SELECT COUNT(*) AS open, MAX(created_at) AS last_reported_at
                  FROM community_card_reports WHERE teacher_id = p.teacher_id AND status = 'open') r ON TRUE
          WHERE (p.hidden_at IS NOT NULL OR r.open > 0
                 OR (p.show_intro AND btrim(p.intro) <> '') OR (p.show_stage AND btrim(p.stage) <> '')
                 OR (p.show_subject AND btrim(p.subject) <> '') OR p.show_years
                 OR EXISTS (SELECT 1 FROM teacher_avatars ta WHERE ta.teacher_id = p.teacher_id)
                 OR EXISTS (SELECT 1 FROM teacher_tags g
                             WHERE g.teacher_id = p.teacher_id AND g.removed_at IS NULL AND g.on_card))
            AND ($1::BOOLEAN IS NULL OR (p.hidden_at IS NOT NULL) = $1)
            AND (NOT $4 OR r.open > 0)
          ORDER BY (CASE WHEN $4 THEN r.last_reported_at END) DESC NULLS LAST,
                   p.updated_at DESC, p.teacher_id DESC
          LIMIT $2 OFFSET $3",
    )
    .bind(q.hidden)
    .bind(limit)
    .bind(offset)
    .bind(only_reported)
    .fetch_all(&state.db)
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let profile = profile_of(&state.db, r.teacher_id, &r.stored, true).await?;
        let reports: Vec<AdminReport> = sqlx::query_as(
            "SELECT r.id, r.note, t.research_id, r.status, r.created_at
               FROM community_card_reports r JOIN teachers t ON t.id = r.reporter_id
              WHERE r.teacher_id = $1
              ORDER BY (r.status = 'open') DESC, r.created_at DESC, r.id DESC",
        )
        .bind(r.teacher_id)
        .fetch_all(&state.db)
        .await?;
        items.push(AdminCard {
            key: r.key,
            research_id: r.research_id,
            name: r.name,
            avatar: Avatar::of(r.avatar_preset, r.avatar_image),
            intro: profile.intro,
            stage: profile.stage,
            subject: profile.subject,
            years: profile.years,
            tags: profile.tags,
            hidden: r.stored.hidden,
            hidden_at: r.hidden_at,
            reports_open: r.reports_open,
            last_reported_at: r.last_reported_at,
            reports,
        });
    }
    Ok(AdminPage {
        items,
        total,
        limit,
        offset,
    })
}

/// The owner and card id of a card, with its personal part locked.
async fn card_for_update(tx: &mut PgConnection, key: &str) -> AppResult<(i64, i64, bool)> {
    let card: Option<(i64, i64)> =
        sqlx::query_as("SELECT id, teacher_id FROM community_cards WHERE key = $1")
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
    let (card_id, teacher_id) = card.ok_or_else(|| AppError::not_found(MSG_NO_CARD))?;
    // A card with no personal part yet gets an empty row, so hiding it holds once she writes one.
    sqlx::query("INSERT INTO community_profiles (teacher_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    let hidden: bool = sqlx::query_scalar(
        "SELECT hidden_at IS NOT NULL FROM community_profiles WHERE teacher_id = $1 FOR UPDATE",
    )
    .bind(teacher_id)
    .fetch_one(&mut *tx)
    .await?;
    Ok((card_id, teacher_id, hidden))
}

/// `PUT /api/admin/community/cards/{key}/hidden`: hides or shows the personal part of a card.
/// Logged (`community_card_hidden`) when the state changes; hiding settles the open reports.
pub async fn set_hidden(state: &AppState, pi_id: i64, key: &str, hidden: bool) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let (card_id, teacher_id, was_hidden) = card_for_update(&mut tx, key).await?;
    if was_hidden != hidden {
        sqlx::query(
            "UPDATE community_profiles
                SET hidden_at = CASE WHEN $2 THEN now() END, hidden_by = CASE WHEN $2 THEN $3 END
              WHERE teacher_id = $1",
        )
        .bind(teacher_id)
        .bind(hidden)
        .bind(pi_id)
        .execute(&mut *tx)
        .await?;
        log_usage(
            &mut *tx,
            pi_id,
            "community_card_hidden",
            json!({"card_id": card_id, "hidden": hidden}),
        )
        .await?;
        if hidden {
            resolve_open(&mut tx, pi_id, card_id, teacher_id, "hidden").await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// `PUT /api/admin/community/cards/{key}/reports` with `dismiss`: closes the open reports.
pub async fn dismiss_reports(state: &AppState, pi_id: i64, key: &str) -> AppResult<i64> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let (card_id, teacher_id, _) = card_for_update(&mut tx, key).await?;
    let n = resolve_open(&mut tx, pi_id, card_id, teacher_id, "dismissed").await?;
    tx.commit().await?;
    Ok(n)
}

async fn resolve_open(
    tx: &mut PgConnection,
    pi_id: i64,
    card_id: i64,
    teacher_id: i64,
    action: &str,
) -> AppResult<i64> {
    let n = sqlx::query(
        "UPDATE community_card_reports SET status = $2, resolved_at = now(), resolved_by = $3
          WHERE teacher_id = $1 AND status = 'open'",
    )
    .bind(teacher_id)
    .bind(action)
    .bind(pi_id)
    .execute(&mut *tx)
    .await?
    .rows_affected() as i64;
    if n > 0 {
        log_usage(
            &mut *tx,
            pi_id,
            "community_card_report_resolved",
            json!({"card_id": card_id, "action": action, "reports": n}),
        )
        .await?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_are_shown_as_a_band() {
        assert_eq!(years_label(0), "0–3 年");
        assert_eq!(years_label(3), "0–3 年");
        assert_eq!(years_label(4), "4–7 年");
        assert_eq!(years_label(15), "8–15 年");
        assert_eq!(years_label(16), "16 年以上");
    }

    #[test]
    fn own_words_are_one_clean_line() {
        assert_eq!(clean_line("科目", "  英文 ", 20).unwrap(), "英文");
        assert!(clean_line("科目", "英\n文", 20).is_err());
        assert!(clean_line("科目", "英\u{200b}文", 20).is_err());
        assert!(clean_line("科目", &"字".repeat(21), 20).is_err());
        assert!(clean_line("科目", &"字".repeat(20), 20).is_ok());
    }

    #[test]
    fn only_shown_words_count() {
        assert_eq!(shown(true, "  "), None);
        assert_eq!(shown(false, "英文"), None);
        assert_eq!(shown(true, " 英文 "), Some("英文".to_string()));
    }
}
