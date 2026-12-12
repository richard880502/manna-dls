//! 社群 (docs/COMMUNITY.md): a teacher opts in to share a worksheet; the other teachers can
//! browse it, save it and remix it into a private copy. What is on the wall lives in
//! `community_posts` (one row per shared worksheet, one per 資源): this file is the worksheet
//! side, [`resources`] the 資源 side, [`attachments`] the note, links and pictures both share and
//! [`moderation`] the PI's power to take a post down. The retired columns `worksheets.shared_at`,
//! `share_name`, `share_allow_remix` and the table `worksheet_saves` are never read or written.
//!
//! What this module never hands out, whatever the caller asks: the owner's `teacher_id`, the
//! research id of an owner who shares anonymously, the owner's other worksheets, lessons, classes,
//! material library, requests, 備課對話, memory or AI logs. A shared worksheet is only ever read
//! as its student sheet (what is printed), and a remix copies the document without any of those
//! links ([`remix`]).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder};

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::search;
use crate::validation::max_chars_400;
use crate::worksheet::assemble::{project, Sheet};
use crate::worksheet::images::{self, SlotState};
use crate::worksheet::material::{MaterialSource, SOURCE_PASTED};
use crate::worksheet::store;
use crate::worksheet::template::store as template_store;
use crate::worksheet::template::{
    scaffold_kinds, SupportRole, WsTemplate, WsTemplateSection, WsTemplateSupport,
    MAX_INSTRUCTION_STYLE_CHARS, MAX_ITEM_PATTERN_CHARS, MAX_SECTIONS, MAX_SUPPORTS,
    MAX_SUPPORT_HEADING_CHARS, MAX_SUPPORT_PATTERN_CHARS, MAX_TITLE_CHARS,
};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    auto_filename, student_tasks, Audience, Content, Level, Settings, ANSWER_FORMATS,
    GENERATION_OPTIONS,
};
use crate::AppState;

pub mod attachments;
pub mod cards;
pub mod compose;
pub mod moderation;
pub mod reports;
pub mod resources;
pub mod stickers;
pub mod usage;

use attachments::{ImageRef, Link, LinkInput};
use stickers::StickerCount;

pub const MSG_DISABLED: &str = "社群功能目前沒有開放。";
pub const MSG_RESOURCES_DISABLED: &str = "說明文字與資源分享目前沒有開放。";
pub const MSG_NOT_FOUND: &str = "找不到這份分享的學習單，它可能已經取消分享。";

pub const DEFAULT_LIMIT: i64 = 24;
pub const MAX_LIMIT: i64 = 60;
const MAX_QUERY_CHARS: usize = 100;
/// A cover shows the top of the worksheet: this many blocks, this many questions in each.
const COVER_BLOCKS: usize = 2;
const COVER_ITEMS: usize = 3;
const COVER_WORDS: usize = 6;

/// Every community endpoint calls this first: with the switch off nothing is read or written.
pub async fn require_enabled(db: &PgPool) -> AppResult<()> {
    if crate::settings::community_enabled(db).await? {
        Ok(())
    } else {
        Err(AppError::Unavailable(MSG_DISABLED.into()))
    }
}

/// Every endpoint of the free-text parts (notes, links, pictures, 資源) calls this first: the
/// main switch and the second one must both be on.
pub async fn require_resources(db: &PgPool) -> AppResult<()> {
    require_enabled(db).await?;
    if crate::settings::community_resources_enabled(db).await? {
        Ok(())
    } else {
        Err(AppError::Unavailable(MSG_RESOURCES_DISABLED.into()))
    }
}

// ---------------------------------------------------------------- sharing

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareName {
    /// Her 公開名稱 is shown, and links to her card; while she has none, 「一位老師」.
    Name,
    /// 「一位老師」 is shown.
    Anonymous,
}

impl ShareName {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Anonymous => "anonymous",
        }
    }
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "name" => Some(Self::Name),
            "anonymous" => Some(Self::Anonymous),
            _ => None,
        }
    }
}

/// Said when a share asks for no name or an unknown one.
pub(crate) const MSG_NEEDS_NAME: &str =
    "分享時請選擇顯示的名字：name 需為 name（公開名稱）或 anonymous（匿名）。";

/// Called by every share before the post takes `name`. Sharing under the 公開名稱 needs one first:
/// refused (400) for a teacher who has none, so a post never says it is named and then shows
/// 「一位老師」 from the start. A named share makes her card ([`cards`]) when she has none yet, so
/// the name on the post links to it.
pub(crate) async fn prepare_name(
    conn: &mut sqlx::PgConnection,
    teacher_id: i64,
    name: ShareName,
) -> AppResult<()> {
    if name == ShareName::Anonymous {
        return Ok(());
    }
    let has: bool = sqlx::query_scalar(
        "SELECT COALESCE(btrim(public_name), '') <> '' FROM teachers WHERE id = $1",
    )
    .bind(teacher_id)
    .fetch_one(&mut *conn)
    .await?;
    if !has {
        return Err(AppError::bad_request(
            "要用公開名稱分享，請先在「個人設定」填公開名稱；也可以選匿名。",
        ));
    }
    cards::ensure(conn, teacher_id).await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    pub shared: bool,
    /// Required when sharing for the first time: the choice is the teacher's, there is no default.
    pub name: Option<ShareName>,
    /// Default: allowed for a new share, unchanged for a share that is updated.
    pub allow_remix: Option<bool>,
    /// 說明文字 (≤ 2000 characters). Absent: unchanged. Needs the resources switch unless empty.
    pub note: Option<String>,
    /// The whole list of links (≤ 5). Absent: unchanged. Needs the resources switch unless empty.
    pub links: Option<Vec<LinkInput>>,
    /// The pictures to keep, in order (≤ 4): these are published, every other picture of the post
    /// (an upload left out, or a published one the owner removed) is deleted. Absent: unchanged.
    /// Needs the resources switch unless empty.
    pub images: Option<Vec<i64>>,
}

#[derive(Debug, Serialize)]
pub struct ShareState {
    /// The worksheet's id.
    pub id: i64,
    /// The post that carries the share state, notes and pictures; `None` until there is one.
    pub post_id: Option<i64>,
    pub shared: bool,
    pub shared_at: Option<DateTime<Utc>>,
    pub name: Option<ShareName>,
    pub allow_remix: bool,
    /// The PI took the post down: it is `shared` but nobody sees it on the wall.
    pub hidden: bool,
    pub note: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
}

#[derive(sqlx::FromRow)]
struct ShareRow {
    generated: bool,
    post_id: Option<i64>,
    shared_at: Option<DateTime<Utc>>,
    share_name: Option<String>,
    allow_remix: bool,
    hidden: bool,
}

/// The post of a worksheet, made as a row that is not on the wall when there is none yet.
async fn ensure_post(
    conn: &mut sqlx::PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
) -> sqlx::Result<i64> {
    // The no-op update is what lets `RETURNING` give the id of a row that already exists.
    sqlx::query_scalar(
        "INSERT INTO community_posts (teacher_id, kind, worksheet_id)
         VALUES ($1, 'worksheet', $2)
         ON CONFLICT (worksheet_id) DO UPDATE SET worksheet_id = EXCLUDED.worksheet_id
         RETURNING id",
    )
    .bind(teacher_id)
    .bind(worksheet_id)
    .fetch_one(conn)
    .await
}

/// The post a picture of the caller's worksheet goes to (made when it does not exist yet).
/// 404 for anybody else's worksheet.
pub async fn post_for_upload(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
) -> AppResult<i64> {
    require_resources(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let owned: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM worksheets WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    if owned.is_none() {
        return Err(AppError::not_found("找不到這份學習單。"));
    }
    let post = ensure_post(&mut tx, teacher_id, worksheet_id).await?;
    tx.commit().await?;
    Ok(post)
}

/// The words, links and pictures of a post as its owner sees them. With the resources switch off
/// they are not shown (and nothing stored is deleted).
async fn text_of(
    db: &mut sqlx::PgConnection,
    resources_on: bool,
    post_id: Option<i64>,
) -> AppResult<(String, Vec<Link>, Vec<ImageRef>)> {
    let Some(post_id) = post_id.filter(|_| resources_on) else {
        return Ok((String::new(), Vec::new(), Vec::new()));
    };
    let body: String = sqlx::query_scalar("SELECT body FROM community_posts WHERE id = $1")
        .bind(post_id)
        .fetch_one(&mut *db)
        .await?;
    let links = attachments::links_of(&mut *db, &[post_id])
        .await?
        .remove(&post_id)
        .unwrap_or_default();
    let images = attachments::images_of(&mut *db, &[post_id])
        .await?
        .remove(&post_id)
        .unwrap_or_default();
    Ok((body, links, images))
}

/// Shares, updates or withdraws one of the caller's own worksheets. Unsharing is immediate: every
/// read of the community checks the post. The post row stays when it is withdrawn, so its note,
/// links, pictures and saves are there when it is shared again. The pictures uploaded while the
/// dialog was open are published here, in the same transaction ([`attachments::keep_images`]).
pub async fn set_share(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: ShareRequest,
) -> AppResult<ShareState> {
    require_enabled(&state.db).await?;
    let resources_on = crate::settings::community_resources_enabled(&state.db).await?;
    let note = req
        .note
        .as_deref()
        .map(|n| attachments::clean_text("說明文字", n, attachments::MAX_BODY_CHARS))
        .transpose()?;
    let links = req
        .links
        .as_deref()
        .map(attachments::check_links)
        .transpose()?;
    let has_text = note.as_deref().is_some_and(|n| !n.is_empty())
        || links.as_deref().is_some_and(|l| !l.is_empty())
        || req.images.as_deref().is_some_and(|i| !i.is_empty());
    if has_text && !resources_on {
        return Err(AppError::Unavailable(MSG_RESOURCES_DISABLED.into()));
    }
    // Off: an empty note or list changes nothing, since nothing stored is deleted.
    let (note, links, keep) = if resources_on {
        (note, links, req.images)
    } else {
        (None, None, None)
    };

    let mut tx = state.db.begin().await?;
    // Only the owner finds it (a 404 for anybody else, like every other worksheet endpoint).
    let current: Option<ShareRow> = sqlx::query_as(
        "SELECT w.generated, p.id AS post_id, p.shared_at, p.share_name,
                COALESCE(p.allow_remix, TRUE) AS allow_remix, (p.hidden_at IS NOT NULL) AS hidden
           FROM worksheets w
           LEFT JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.id = $1 AND w.teacher_id = $2 AND w.deleted_at IS NULL FOR UPDATE OF w",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(ShareRow {
        generated,
        mut post_id,
        shared_at,
        share_name: name,
        allow_remix,
        hidden,
    }) = current
    else {
        return Err(AppError::not_found("找不到這份學習單。"));
    };
    let name = name.as_deref().and_then(ShareName::parse);
    let update = shared_at.is_some();
    let (shared_now, name_now, allow_now) = if req.shared {
        if !generated {
            return Err(AppError::Conflict(
                "這份學習單還沒有內容，產生之後才能分享。".into(),
            ));
        }
        let Some(chosen) = req.name.or(name) else {
            return Err(AppError::bad_request(MSG_NEEDS_NAME));
        };
        prepare_name(&mut tx, teacher_id, chosen).await?;
        let allow = req
            .allow_remix
            .unwrap_or(if update { allow_remix } else { true });
        let post = ensure_post(&mut tx, teacher_id, id).await?;
        post_id = Some(post);
        let at: DateTime<Utc> = sqlx::query_scalar(
            "UPDATE community_posts
                SET shared_at = COALESCE(shared_at, now()), share_name = $2, allow_remix = $3,
                    body = COALESCE($4, body), updated_at = now()
              WHERE id = $1 RETURNING shared_at",
        )
        .bind(post)
        .bind(chosen.as_str())
        .bind(allow)
        .bind(note.as_deref())
        .fetch_one(&mut *tx)
        .await?;
        (Some(at), Some(chosen), allow)
    } else {
        if note.is_some() || links.is_some() || keep.is_some() {
            post_id = Some(ensure_post(&mut tx, teacher_id, id).await?);
        }
        if let Some(post) = post_id {
            sqlx::query(
                "UPDATE community_posts
                    SET shared_at = NULL, share_name = NULL, body = COALESCE($2, body),
                        updated_at = now()
                  WHERE id = $1",
            )
            .bind(post)
            .bind(note.as_deref())
            .execute(&mut *tx)
            .await?;
        }
        (None, None, allow_remix)
    };
    if let (Some(post), Some(links)) = (post_id, links.as_deref()) {
        attachments::replace_links(&mut tx, post, links).await?;
    }
    let mut forget = attachments::sweep_pending(&mut tx, teacher_id).await?;
    if let (Some(post), Some(keep)) = (post_id, keep.as_deref()) {
        forget.extend(attachments::keep_images(&mut tx, post, keep).await?.1);
    }
    // `images` in the event is the published count, never anything of the pictures themselves.
    let (note_now, links_now, images_now) = text_of(&mut tx, resources_on, post_id).await?;
    if req.shared {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_share",
            json!({"worksheet_id": id, "post_id": post_id, "name": name_now,
                   "allow_remix": allow_now, "update": update, "note": !note_now.is_empty(),
                   "links": links_now.len(), "images": images_now.len()}),
        )
        .await?;
    } else if update {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_unshare",
            json!({"worksheet_id": id, "post_id": post_id}),
        )
        .await?;
    }
    tx.commit().await?;
    attachments::forget_objects(state, &forget).await;
    Ok(ShareState {
        id,
        post_id,
        shared: shared_now.is_some(),
        shared_at: shared_now,
        name: name_now,
        allow_remix: allow_now,
        hidden,
        note: note_now,
        links: links_now,
        images: images_now,
    })
}

// ---------------------------------------------------------------- cards

/// What a card and the preview header say about a shared worksheet. No id of anybody.
#[derive(Debug, Serialize)]
pub struct Meta {
    pub id: i64,
    pub title: String,
    /// Her 公開名稱, or 「一位老師」.
    pub owner_name: String,
    /// The card the name links to (`/community/teachers/{key}`); none for 「一位老師」.
    pub owner_key: Option<String>,
    /// Her 大頭貼 next to the name; none for 「一位老師」 or when she has none.
    pub owner_avatar: Option<crate::avatars::Avatar>,
    pub shared_at: DateTime<Utc>,
    pub saves: i64,
    pub remixes: i64,
    /// How many stickers it has (never who gave them).
    pub stickers: i64,
    /// The sticker the viewer gave it, if any.
    pub my_sticker: Option<String>,
    pub is_mine: bool,
    pub saved: bool,
    pub allow_remix: bool,
    /// `worksheet`, `comprehension` or `tiered`: the kind of worksheet.
    pub output: Option<String>,
    pub levels: Vec<Level>,
}

#[derive(Debug, Serialize)]
pub struct Card {
    #[serde(flatten)]
    pub meta: Meta,
    /// The top of the student sheet (a few questions, no answers, no pictures), to be drawn small.
    pub cover: Option<Sheet>,
    /// The owner wrote a 說明 (only while the resources switch is on).
    pub has_note: bool,
    /// 我的收藏 only: when the teacher saved it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<DateTime<Utc>>,
    /// Why the card is in the results (the fields the search words occur in); only while a
    /// search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Card>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    /// 我的收藏 only: saved worksheets that are not available now (withdrawn or deleted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Newest,
    Remixed,
    Saved,
    /// Best match first (needs search words; without them it is `newest`).
    Relevance,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Search words (docs/SEARCH.md): every word must occur in the title, the material kinds,
    /// tasks or the objectives.
    pub q: Option<String>,
    /// Default: `relevance` while `q` has words, `newest` otherwise.
    pub sort: Option<Sort>,
    /// `worksheet`, `comprehension` or `tiered`.
    pub output: Option<String>,
    /// `basic`, `standard` or `advanced`: worksheets that have this version.
    pub level: Option<String>,
    /// 本週: only worksheets shared within this many days (1 to 366). Lists of the wall
    /// (`explore`, `saved`); `mine` ignores it.
    pub since_days: Option<i64>,
    /// `mine` only: just the worksheets on the wall (shared and not taken down), no drafts.
    pub shared_only: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// The student sheet of the first version, cut to the top of the page.
fn cover(title: &str, content: &Content) -> Option<Sheet> {
    let level = *content.levels.first()?;
    let mut sheet = project(title, content, level, Audience::Student);
    if sheet.blocks.is_empty() {
        return None;
    }
    sheet.blocks.truncate(COVER_BLOCKS);
    for b in &mut sheet.blocks {
        b.items.truncate(COVER_ITEMS);
        b.vocabulary.truncate(COVER_WORDS);
        b.images.clear();
        b.glosses.clear();
    }
    sheet.end_words.clear();
    Some(sheet)
}

fn content_of(value: serde_json::Value) -> Content {
    serde_json::from_value(value).unwrap_or_default()
}

pub(crate) fn owner_name(code: Option<String>) -> String {
    code.unwrap_or_else(|| crate::teacher_names::ANONYMOUS_NAME.to_string())
}

/// The key of the owner's 名片, given only when the post is signed with a 公開名稱 (`code`, as
/// [`owner_name`] takes it): an anonymous post never links to its teacher.
pub(crate) fn owner_key(code: Option<&str>, key: Option<String>) -> Option<String> {
    code.is_some().then_some(key).flatten()
}

/// The name the post `cp` (its teacher aliased `t`) shows when its owner chose one: her 公開名稱
/// (while she has none, none). For an anonymous post it is not even selected; [`owner_name`] says
/// 「一位老師」 for none. The research id is never shown to other teachers.
macro_rules! owner_code {
    () => {
        "CASE WHEN cp.share_name = 'name' AND COALESCE(btrim(t.public_name), '') <> ''
                   THEN btrim(t.public_name) END"
    };
}

pub(crate) const OWNER_CODE: &str = owner_code!();

/// The key of the card ([`cards`]) the name of the post `cp` (its teacher `t`) links to: there is
/// one exactly when [`owner_code!`] gives a name, so an anonymous post (or a named one whose owner
/// has since cleared her 公開名稱) links nowhere.
macro_rules! owner_key {
    () => {
        "(SELECT cc.key FROM community_cards cc
           WHERE cc.teacher_id = cp.teacher_id AND cp.share_name = 'name'
             AND COALESCE(btrim(t.public_name), '') <> '')"
    };
}

pub(crate) const OWNER_KEY: &str = owner_key!();

/// The 大頭貼 next to the name of the post `cp` (its teacher `t`), as `image:{version}` or
/// `preset:{id}` ([`crate::avatars::Avatar::from_column`]): only with a name ([`owner_code!`]) and
/// while the PI has not hidden her card's personal part.
macro_rules! owner_avatar {
    () => {
        "CASE WHEN cp.share_name = 'name' AND COALESCE(btrim(t.public_name), '') <> ''
                   AND NOT EXISTS (SELECT 1 FROM community_profiles hp
                                    WHERE hp.teacher_id = cp.teacher_id AND hp.hidden_at IS NOT NULL)
              THEN COALESCE((SELECT 'image:' || left(ta.sha256, 16) FROM teacher_avatars ta
                              WHERE ta.teacher_id = cp.teacher_id),
                            'preset:' || t.avatar_preset) END"
    };
}

pub(crate) const OWNER_AVATAR: &str = owner_avatar!();

/// 被改編幾次 of the worksheet `w`: its copies (拿來改 refuses one's own) plus the composed
/// worksheets that took blocks from it, those only when someone else composed them. A teacher may
/// compose from her own shared worksheet, but that is not another teacher using it, and it must
/// not let her raise her own count.
macro_rules! remixes_sql {
    () => {
        "((SELECT COUNT(*) FROM worksheets r WHERE r.remixed_from = w.id)
          + (SELECT COUNT(*) FROM worksheet_compose_sources c
               JOIN worksheets cw ON cw.id = c.worksheet_id
              WHERE c.source_id = w.id AND cw.teacher_id <> w.teacher_id))"
    };
}

const REMIXES: &str = remixes_sql!();
/// 收到的貼紙數 of the post aliased `p` (我的分享).
const STICKERS_OF_P: &str = stickers::stickers_sql!("p");

const CARD_COLUMNS: &str = concat!(
    "w.id, cp.id AS post_id, w.title, cp.shared_at, cp.allow_remix,
        ",
    owner_code!(),
    " AS owner_code,
        ",
    owner_key!(),
    " AS owner_key,
        ",
    owner_avatar!(),
    " AS owner_avatar,
        (w.teacher_id = $1) AS is_mine, w.settings ->> 'output' AS output,
        (SELECT COUNT(*) FROM community_saves s WHERE s.post_id = cp.id) AS saves,
        ",
    remixes_sql!(),
    " AS remixes,
        ",
    stickers::stickers_sql!("cp"),
    " AS stickers,
        ",
    stickers::my_sticker_sql!("cp"),
    " AS my_sticker,
        EXISTS (SELECT 1 FROM community_saves s
                 WHERE s.post_id = cp.id AND s.teacher_id = $1) AS saved,
        (cp.body <> '') AS has_note,
        v.content"
);

const CARD_FROM: &str = "FROM worksheets w
        JOIN community_posts cp ON cp.worksheet_id = w.id
        JOIN teachers t ON t.id = w.teacher_id
        JOIN LATERAL (SELECT content FROM worksheet_versions
                       WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE";

/// On the wall: not deleted, and its post is shared and not hidden by the PI. The only
/// worksheets the community ever shows. `alias` is the worksheets table's alias in the query.
pub(crate) fn visible(alias: &str) -> String {
    let p = format!("{alias}.");
    format!(
        "{p}deleted_at IS NULL AND EXISTS (
            SELECT 1 FROM community_posts vp WHERE vp.worksheet_id = {p}id AND {})",
        post_on_wall("vp")
    )
}

/// The post `alias` is on the wall: shared and not taken down by the PI. A query that locks the
/// post row (`FOR SHARE OF …`) states this on that row itself, not only through [`visible`]'s
/// sub-query: when a withdrawal or a PI hide commits while the lock waits, Postgres re-checks the
/// locked row's own conditions on its new version, but not a sub-query's, so only then does the
/// withdrawal win.
pub(crate) fn post_on_wall(alias: &str) -> String {
    format!("{alias}.shared_at IS NOT NULL AND {alias}.hidden_at IS NULL")
}

#[derive(sqlx::FromRow)]
struct CardRow {
    id: i64,
    post_id: i64,
    title: String,
    owner_code: Option<String>,
    owner_key: Option<String>,
    owner_avatar: Option<String>,
    shared_at: DateTime<Utc>,
    saves: i64,
    remixes: i64,
    stickers: i64,
    my_sticker: Option<String>,
    is_mine: bool,
    saved: bool,
    allow_remix: bool,
    has_note: bool,
    output: Option<String>,
    content: serde_json::Value,
    saved_at: Option<DateTime<Utc>>,
    total: i64,
    /// Selected by the list only: the labels and the objectives the search looks in.
    #[sqlx(default)]
    labels: Vec<String>,
    #[sqlx(default)]
    objectives: String,
}

struct CardParts {
    meta: Meta,
    post_id: i64,
    has_note: bool,
    content: Content,
    saved_at: Option<DateTime<Utc>>,
    total: i64,
    labels: Vec<String>,
    objectives: String,
}

impl CardRow {
    fn parts(self) -> CardParts {
        let content = content_of(self.content);
        CardParts {
            post_id: self.post_id,
            has_note: self.has_note,
            meta: Meta {
                id: self.id,
                title: self.title,
                owner_key: owner_key(self.owner_code.as_deref(), self.owner_key),
                owner_avatar: crate::avatars::Avatar::from_column(self.owner_avatar.as_deref()),
                owner_name: owner_name(self.owner_code),
                shared_at: self.shared_at,
                saves: self.saves,
                remixes: self.remixes,
                stickers: self.stickers,
                my_sticker: self.my_sticker,
                is_mine: self.is_mine,
                saved: self.saved,
                allow_remix: self.allow_remix,
                output: self.output,
                levels: content.levels.clone(),
            },
            saved_at: self.saved_at,
            total: self.total,
            labels: self.labels,
            objectives: self.objectives,
            content,
        }
    }
}

fn clamp(q: &Query) -> (i64, i64) {
    clamp_paging(q.limit, q.offset)
}

/// The page size and the offset a list asks for, within the limits.
pub fn clamp_paging(limit: Option<i64>, offset: Option<i64>) -> (i64, i64) {
    (
        limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
        offset.unwrap_or(0).max(0),
    )
}

/// The searched fields of a worksheet card (docs/SEARCH.md). `w` is the worksheet; only its
/// short descriptive fields, never the document text.
const LABELS: &str = "ARRAY(SELECT jsonb_array_elements_text(
        COALESCE(w.settings -> 'material_types', '[]'::jsonb)
        || COALESCE(w.settings -> 'student_tasks', '[]'::jsonb)))";
const OBJECTIVES: &str = "concat_ws(' ', COALESCE(w.settings ->> 'content_objective',
                                     w.settings ->> 'objective'),
                          w.settings ->> 'language_objective')";
const FIELDS: [search::Field<'static>; 3] = [
    search::Field::text("title", "w.title", search::weight::TITLE),
    search::Field::tags("labels", LABELS, search::weight::LABEL),
    search::Field::text("objectives", OBJECTIVES, search::weight::SUMMARY),
];

fn check_query(q: &Query) -> AppResult<(search::Query, Option<&str>, Option<&str>)> {
    let text = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    max_chars_400("搜尋字", text.unwrap_or_default(), MAX_QUERY_CHARS)?;
    let output = q.output.as_deref().filter(|o| !o.is_empty());
    if output.is_some_and(|o| crate::worksheet::Output::parse(o).is_none()) {
        return Err(AppError::bad_request(
            "output 需為 worksheet、comprehension 或 tiered。",
        ));
    }
    let level = q.level.as_deref().filter(|l| !l.is_empty());
    if level.is_some_and(|l| Level::parse(l).is_none()) {
        return Err(AppError::bad_request(
            "level 需為 basic、standard 或 advanced。",
        ));
    }
    Ok((
        search::Query::parse(text.unwrap_or_default()),
        output,
        level,
    ))
}

/// `since_days` within 1 to 366 (a week, a month, a year are all it is for).
fn check_since_days(q: &Query) -> AppResult<Option<i32>> {
    match q.since_days {
        None => Ok(None),
        Some(days) if (1..=366).contains(&days) => Ok(Some(days as i32)),
        Some(_) => Err(AppError::bad_request("since_days 需為 1 到 366。")),
    }
}

fn explain(
    words: &search::Query,
    title: &str,
    labels: &[String],
    objectives: &str,
) -> Option<search::Match> {
    words.explain(
        &[("title", title), ("objectives", objectives)],
        &[("labels", labels)],
        None,
    )
}

/// Which worksheets on the wall a list shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// 探索: all of them.
    Wall,
    /// 我的收藏: the viewer's saved ones, newest save first.
    Saved,
    /// A card ([`cards`]): the ones its teacher shares under its name.
    Card(i64, ShareName),
}

async fn page(db: &PgPool, viewer: i64, q: &Query, scope: Scope) -> AppResult<Page> {
    let saved_only = scope == Scope::Saved;
    let (words, output, level) = check_query(q)?;
    let since_days = check_since_days(q)?;
    let (limit, offset) = clamp(q);
    let relevance = !words.is_empty() && q.sort.is_none_or(|sort| sort == Sort::Relevance);
    let notes_on = crate::settings::community_resources_enabled(db).await?;
    let order = if saved_only {
        "ss.created_at DESC, w.id DESC"
    } else {
        match q.sort.unwrap_or_default() {
            Sort::Newest | Sort::Relevance => "cp.shared_at DESC, w.id DESC",
            Sort::Remixed => "remixes DESC, cp.shared_at DESC, w.id DESC",
            Sort::Saved => "saves DESC, cp.shared_at DESC, w.id DESC",
        }
    };
    // The viewer is a number, so it goes in as text and the columns keep their `$1`.
    let me = viewer.to_string();
    let (saved_col, saved_join) = if saved_only {
        (
            "ss.created_at",
            "JOIN community_saves ss ON ss.post_id = cp.id AND ss.teacher_id = $1",
        )
    } else {
        ("NULL::timestamptz", "")
    };
    let visible_sql = visible("w");
    let head = format!(
        "SELECT {CARD_COLUMNS}, {saved_col} AS saved_at, {LABELS} AS labels,
                {OBJECTIVES} AS objectives, COUNT(*) OVER () AS total
           {CARD_FROM} {saved_join}
          WHERE {visible_sql} AND ("
    )
    .replace("$1", &me);
    let mut qb = QueryBuilder::<Postgres>::new(head);
    qb.push_bind(output);
    qb.push("::TEXT IS NULL OR w.settings ->> 'output' = ");
    qb.push_bind(output);
    qb.push(") AND (");
    qb.push_bind(level);
    qb.push("::TEXT IS NULL OR jsonb_exists(v.content -> 'levels', ");
    qb.push_bind(level);
    qb.push("))");
    if let Some(days) = since_days {
        qb.push(" AND cp.shared_at >= now() - make_interval(days => ");
        qb.push_bind(days);
        qb.push(")");
    }
    if let Scope::Card(teacher_id, name) = scope {
        // Only this name: the teacher's posts under her other name belong to her other card.
        qb.push(" AND w.teacher_id = ");
        qb.push_bind(teacher_id);
        qb.push(" AND cp.share_name = ");
        qb.push_bind(name.as_str());
    }
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if relevance {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    qb.push(order);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    let rows: Vec<CardRow> = qb.build_query_as().fetch_all(db).await?;
    let mut total = 0;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let row = r.parts();
        total = row.total;
        let cover = cover(&row.meta.title, &row.content);
        let matched = explain(&words, &row.meta.title, &row.labels, &row.objectives);
        items.push(Card {
            meta: row.meta,
            cover,
            saved_at: row.saved_at,
            has_note: row.has_note && notes_on,
            matched,
        });
    }
    let unavailable = if saved_only {
        Some(
            sqlx::query_scalar(
                format!(
                    "SELECT COUNT(*) FROM community_saves ss
                   JOIN community_posts cp ON cp.id = ss.post_id
                   JOIN worksheets w ON w.id = cp.worksheet_id
                  WHERE ss.teacher_id = $1 AND NOT ({})",
                    visible("w")
                )
                .as_str(),
            )
            .bind(viewer)
            .fetch_one(db)
            .await?,
        )
    } else {
        None
    };
    Ok(Page {
        items,
        total,
        limit,
        offset,
        unavailable,
    })
}

/// 探索: the shared worksheets of every teacher, the caller's own included (marked `is_mine`).
pub async fn explore(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    page(&state.db, viewer, q, Scope::Wall).await
}

/// 我的收藏: what the caller saved and is still shared, newest save first.
pub async fn saved(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    page(&state.db, viewer, q, Scope::Saved).await
}

// ---------------------------------------------------------------- my shares

/// One of the caller's own worksheets in 我的分享.
#[derive(Debug, Serialize)]
pub struct Mine {
    pub id: i64,
    pub title: String,
    pub updated_at: DateTime<Utc>,
    pub shared: bool,
    pub shared_at: Option<DateTime<Utc>>,
    pub name: Option<ShareName>,
    pub allow_remix: bool,
    pub saves: i64,
    pub remixes: i64,
    /// 收到的貼紙數 (never who gave them).
    pub stickers: i64,
    /// 收到的貼紙, per kind: the kinds this worksheet has, in the preset order, never who gave them.
    pub sticker_kinds: Vec<StickerCount>,
    pub output: Option<String>,
    pub levels: Vec<Level>,
    pub cover: Option<Sheet>,
    /// The PI took the share down (it is `shared`, but nobody sees it).
    pub hidden: bool,
    pub note: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
    /// Why the worksheet is in the results; only while a search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(Debug, Serialize)]
pub struct MinePage {
    pub items: Vec<Mine>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(sqlx::FromRow)]
struct MineRow {
    id: i64,
    post_id: Option<i64>,
    title: String,
    updated_at: DateTime<Utc>,
    shared_at: Option<DateTime<Utc>>,
    share_name: Option<String>,
    allow_remix: bool,
    hidden: bool,
    body: String,
    output: Option<String>,
    saves: i64,
    remixes: i64,
    stickers: i64,
    sticker_kinds: sqlx::types::Json<std::collections::HashMap<String, i64>>,
    content: serde_json::Value,
    labels: Vec<String>,
    objectives: String,
    total: i64,
}

/// The caller's worksheets that have content (the ones that can be shared), newest edit first.
pub async fn mine(state: &AppState, teacher_id: i64, q: &Query) -> AppResult<MinePage> {
    require_enabled(&state.db).await?;
    let (words, _, _) = check_query(q)?;
    let (limit, offset) = clamp(q);
    let list = MineList {
        shared_only: q.shared_only.unwrap_or(false),
        by_remixes: q.sort == Some(Sort::Remixed),
    };
    let rows = mine_rows(&state.db, teacher_id, &words, None, list, limit, offset).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let items = mine_items(&state.db, rows, &words).await?;
    Ok(MinePage {
        items,
        total,
        limit,
        offset,
    })
}

/// 被借用 in all: how many times the caller's worksheets on the wall were taken from.
#[derive(Debug, Serialize)]
pub struct MineSummary {
    pub remixes: i64,
    /// 收到貼紙: stickers on the same worksheets (on the wall), never who gave them.
    pub stickers: i64,
}

pub async fn mine_summary(state: &AppState, teacher_id: i64) -> AppResult<MineSummary> {
    require_enabled(&state.db).await?;
    let remixes = sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM({REMIXES}), 0)::bigint
           FROM worksheets w JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.teacher_id = $1 AND w.deleted_at IS NULL AND {}",
        post_on_wall("p")
    ))
    .bind(teacher_id)
    .fetch_one(&state.db)
    .await?;
    let stickers = stickers::stickers_received(&state.db, teacher_id).await?;
    Ok(MineSummary { remixes, stickers })
}

/// One of the caller's worksheets as 我的分享 lists it: what 分享 on 我的作品 opens the dialog
/// with. Only hers, not deleted and with content (the ones that can be shared); a 404 otherwise,
/// like `PUT /worksheets/{id}/share`.
pub async fn mine_one(state: &AppState, teacher_id: i64, worksheet_id: i64) -> AppResult<Mine> {
    require_enabled(&state.db).await?;
    let words = search::Query::parse("");
    let rows = mine_rows(
        &state.db,
        teacher_id,
        &words,
        Some(worksheet_id),
        MineList::default(),
        1,
        0,
    )
    .await?;
    mine_items(&state.db, rows, &words)
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("找不到這份學習單。"))
}

/// How 我的分享 is listed: which worksheets, in which order.
#[derive(Clone, Copy, Default)]
struct MineList {
    /// Only the ones on the wall.
    shared_only: bool,
    /// Most borrowed first (after the search score, if any), instead of last edited first.
    by_remixes: bool,
}

async fn mine_rows(
    db: &PgPool,
    teacher_id: i64,
    words: &search::Query,
    only: Option<i64>,
    list: MineList,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<MineRow>> {
    let kinds = stickers::sticker_kinds_sql("p");
    let mut qb = QueryBuilder::<Postgres>::new(format!(
        "SELECT w.id, p.id AS post_id, w.title, w.updated_at, p.shared_at, p.share_name,
                COALESCE(p.allow_remix, TRUE) AS allow_remix,
                (p.hidden_at IS NOT NULL) AS hidden, COALESCE(p.body, '') AS body,
                w.settings ->> 'output' AS output,
                (SELECT COUNT(*) FROM community_saves s WHERE s.post_id = p.id) AS saves,
                {REMIXES} AS remixes,
                {STICKERS_OF_P} AS stickers,
                {kinds} AS sticker_kinds,
                v.content, {LABELS} AS labels, {OBJECTIVES} AS objectives,
                COUNT(*) OVER () AS total
           FROM worksheets w
           LEFT JOIN community_posts p ON p.worksheet_id = w.id
           JOIN LATERAL (SELECT content FROM worksheet_versions
                          WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE
          WHERE w.teacher_id = "
    ));
    qb.push_bind(teacher_id);
    qb.push(" AND w.deleted_at IS NULL AND w.generated");
    if let Some(id) = only {
        qb.push(" AND w.id = ");
        qb.push_bind(id);
    }
    if list.shared_only {
        qb.push(format!(" AND {}", post_on_wall("p")));
    }
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if !words.is_empty() {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    if list.by_remixes {
        qb.push("remixes DESC, ");
    }
    qb.push("w.updated_at DESC, w.id DESC LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    Ok(qb.build_query_as().fetch_all(db).await?)
}

async fn mine_items(
    db: &PgPool,
    rows: Vec<MineRow>,
    words: &search::Query,
) -> AppResult<Vec<Mine>> {
    let notes_on = crate::settings::community_resources_enabled(db).await?;
    let post_ids: Vec<i64> = rows.iter().filter_map(|r| r.post_id).collect();
    let (mut links, mut images) = if notes_on {
        (
            attachments::links_of(db, &post_ids).await?,
            attachments::images_of(db, &post_ids).await?,
        )
    } else {
        Default::default()
    };
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let post = r.post_id.unwrap_or_default();
        let content = content_of(r.content);
        let matched = explain(words, &r.title, &r.labels, &r.objectives);
        items.push(Mine {
            id: r.id,
            cover: cover(&r.title, &content),
            title: r.title,
            updated_at: r.updated_at,
            shared: r.shared_at.is_some(),
            shared_at: r.shared_at,
            name: r.share_name.as_deref().and_then(ShareName::parse),
            allow_remix: r.allow_remix,
            saves: r.saves,
            remixes: r.remixes,
            stickers: r.stickers,
            sticker_kinds: stickers::sticker_kinds(&r.sticker_kinds.0),
            output: r.output,
            levels: content.levels,
            hidden: r.hidden,
            note: if notes_on { r.body } else { String::new() },
            links: links.remove(&post).unwrap_or_default(),
            images: images.remove(&post).unwrap_or_default(),
            matched,
        });
    }
    Ok(items)
}

// ---------------------------------------------------------------- preview

#[derive(Debug, Serialize)]
pub struct Preview {
    #[serde(flatten)]
    pub meta: Meta,
    pub level: Level,
    /// The student version: what is printed on the worksheet, nothing else.
    pub sheet: Sheet,
    /// The blocks that version prints, in order: what 挑大題 offers (compose.rs).
    pub blocks: Vec<compose::PrintedBlock>,
    /// The owner's 說明, links and pictures (empty while the resources switch is off).
    pub note: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
    /// 資源 linked to this worksheet (on the wall under the same name): titles only.
    pub resources: Vec<resources::RelatedResource>,
}

async fn visible_meta(db: &PgPool, viewer: i64, id: i64) -> AppResult<(Meta, Content, i64)> {
    let sql = format!(
        "SELECT {CARD_COLUMNS}, NULL::timestamptz AS saved_at, 1::BIGINT AS total
           {CARD_FROM} WHERE w.id = $2 AND {}",
        visible("w")
    );
    let row: CardRow = sqlx::query_as(&sql)
        .bind(viewer)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let row = row.parts();
    Ok((row.meta, row.content, row.post_id))
}

/// Read-only content of one shared worksheet: its student sheet at `level` (the first version
/// when none is asked for), with the pictures it prints. Logged as `community_view` unless
/// `log_view` is false (the PI: her look at a post, often a reported one, is moderation, not a
/// teacher's use of the wall, and would count as a peer's view in the research timeline).
pub async fn preview(
    state: &AppState,
    viewer: i64,
    id: i64,
    level: Option<&str>,
    log_view: bool,
) -> AppResult<Preview> {
    require_enabled(&state.db).await?;
    let (meta, content, post_id) = visible_meta(&state.db, viewer, id).await?;
    let notes_on = crate::settings::community_resources_enabled(&state.db).await?;
    let (note, links, images) = if notes_on {
        text_of(&mut *state.db.acquire().await?, true, Some(post_id)).await?
    } else {
        Default::default()
    };
    let resources = if notes_on {
        resources::linked_to_worksheet(&state.db, post_id).await?
    } else {
        Vec::new()
    };
    let level = match level.filter(|l| !l.is_empty()) {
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
    let mut sheet = project(&meta.title, &content, level, Audience::Student);
    // The passage is printed only where the version prints its own simplified text.
    if let Some(ws) = store::by_id(&state.db, id).await? {
        crate::worksheet::assemble::keep_original_text(&mut sheet, &content, &ws.material);
    }
    let slots: Vec<SlotState> = images::current(&state.db, id).await?;
    images::decorate(&mut sheet, &content, &slots);
    if log_view {
        log_usage(
            &state.db,
            viewer,
            "community_view",
            json!({"worksheet_id": id, "own": meta.is_mine, "level": level}),
        )
        .await?;
    }
    let blocks = compose::printed_blocks(&sheet);
    Ok(Preview {
        meta,
        level,
        sheet,
        blocks,
        note,
        links,
        images,
        resources,
    })
}

/// A picture of a shared worksheet that its sheet prints: the storage key and SHA-256.
pub async fn picture(state: &AppState, id: i64, image_id: i64) -> AppResult<(String, String)> {
    require_enabled(&state.db).await?;
    let shared: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM worksheets w WHERE w.id = $1 AND {}",
        visible("w")
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if shared.is_none() {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    // Only the current picture of a slot (what the sheet prints), never an older one.
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM worksheet_images WHERE id = $1 AND worksheet_id = $2 AND current",
    )
    .bind(image_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if current.is_none() {
        return Err(AppError::not_found("找不到這張圖。"));
    }
    images::stored(&state.db, id, image_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這張圖。"))
}

// ---------------------------------------------------------------- save, unsave

/// The owner of a shared worksheet (to refuse saving and remixing one's own) and whether it may
/// be remixed. 404 when it is not shared or deleted.
async fn shared_owner(db: &PgPool, id: i64) -> AppResult<(i64, bool)> {
    sqlx::query_as(&format!(
        "SELECT w.teacher_id, p.allow_remix
           FROM worksheets w JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.id = $1 AND {}",
        visible("w")
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

pub async fn save(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let (owner, _) = shared_owner(&state.db, id).await?;
    if owner == teacher_id {
        return Err(AppError::bad_request("這是你自己的學習單，不必收藏。"));
    }
    let mut tx = state.db.begin().await?;
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO community_saves (teacher_id, post_id)
         SELECT $1, id FROM community_posts WHERE worksheet_id = $2
         ON CONFLICT DO NOTHING RETURNING post_id",
    )
    .bind(teacher_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    // `post_id` also tells this release's events from the previous one's (docs/COMMUNITY.md
    // 「部署與回復」).
    if let Some(post_id) = inserted {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_save",
            json!({"worksheet_id": id, "post_id": post_id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Removing a save needs no visible worksheet: a teacher can always clean up their own list.
pub async fn unsave(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let removed: Option<i64> = sqlx::query_scalar(
        "DELETE FROM community_saves
          WHERE teacher_id = $1
            AND post_id = (SELECT id FROM community_posts WHERE worksheet_id = $2)
         RETURNING post_id",
    )
    .bind(teacher_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(post_id) = removed {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_unsave",
            json!({"worksheet_id": id, "post_id": post_id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn clipped(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect::<String>()
}

fn language_of(content: &Content) -> String {
    let instructions = content
        .blocks
        .iter()
        .map(|b| b.instructions.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let has_han = crate::text::contains_cjk(&instructions);
    let has_latin = instructions.chars().any(|c| c.is_ascii_alphabetic());
    match (has_han, has_latin) {
        (true, true) => "中英並用",
        (true, false) => "中文",
        _ => "英文",
    }
    .to_string()
}

/// Reconstruct the reusable design only from the shared worksheet's printable document. This
/// deliberately does not read the author's personal template: style notes and other private
/// template metadata that were not printed on the shared sheet must not cross accounts.
fn template_of(settings: &Settings, content: &Content) -> AppResult<WsTemplate> {
    let allowed_scaffolds = scaffold_kinds();
    let allowed_tasks = student_tasks();
    let sections: Vec<WsTemplateSection> = content
        .blocks
        .iter()
        .filter(|b| b.enabled)
        .take(MAX_SECTIONS)
        .enumerate()
        .map(|(index, block)| {
            let answer_formats = ANSWER_FORMATS
                .iter()
                .filter(|format| {
                    block
                        .items
                        .iter()
                        .any(|item| item.format() == Some(AnswerFormat::from(**format)))
                })
                .map(|s| s.to_string())
                .collect();
            let scaffolds = allowed_scaffolds
                .iter()
                .filter(|kind| block.scaffolds.iter().any(|s| s.kind == **kind))
                .map(|s| s.to_string())
                .collect();
            let supports = block
                .scaffolds
                .iter()
                .filter_map(|s| {
                    let role = SupportRole::of_kind(&s.kind)?;
                    let heading = s.own_heading().unwrap_or_else(|| role.default_heading());
                    let pattern = if s.steps.is_empty() {
                        s.content.clone()
                    } else {
                        s.steps.join("；")
                    };
                    Some(WsTemplateSupport {
                        heading: clipped(heading, MAX_SUPPORT_HEADING_CHARS),
                        role,
                        pattern: clipped(&pattern, MAX_SUPPORT_PATTERN_CHARS),
                    })
                })
                .take(MAX_SUPPORTS)
                .collect();
            let mut title = clipped(&block.title, MAX_TITLE_CHARS);
            if title.is_empty() {
                title = format!("區塊 {}", index + 1);
            }
            WsTemplateSection {
                id: format!("s{}", index + 1),
                title_pattern: title,
                purpose: String::new(),
                block_kind: block.kind,
                per_paragraph: false,
                student_tasks: allowed_tasks
                    .iter()
                    .filter(|task| block.student_tasks.iter().any(|t| t == **task))
                    .map(|task| task.to_string())
                    .collect(),
                answer_formats,
                item_count: block.items.len().clamp(1, 12) as i64,
                text_scope: if block.paragraph_ids.is_empty() {
                    "全文".to_string()
                } else {
                    "對應段落".to_string()
                },
                scaffolds,
                supports,
                instruction_style: clipped(&block.instructions, MAX_INSTRUCTION_STYLE_CHARS),
                item_patterns: block
                    .items
                    .iter()
                    .map(|item| clipped(&item.prompt, MAX_ITEM_PATTERN_CHARS))
                    .filter(|p| !p.is_empty())
                    .take(6)
                    .collect(),
                needs_external_material: false,
            }
        })
        .collect();
    if sections.is_empty() {
        return Err(AppError::Conflict(
            "這份收藏的學習單沒有可做成範本的區塊。".into(),
        ));
    }
    let mut template = WsTemplate {
        worksheet_kind: settings.output.label().to_string(),
        instruction_language: language_of(content),
        header_fields: vec!["Name".into(), "Class".into(), "No".into()],
        shows_objectives: content.show_objectives,
        includes_passage_text: false,
        sections,
        generation_options: GENERATION_OPTIONS
            .iter()
            .filter(|option| settings.generation.iter().any(|g| g == **option))
            .map(|s| s.to_string())
            .collect(),
        style_notes: Vec::new(),
    };
    template.validate().map_err(AppError::bad_request)?;
    Ok(template)
}

/// Turns one still-shared worksheet in 我的收藏 into the caller's ready personal template.
pub async fn use_as_template(
    state: &AppState,
    teacher_id: i64,
    id: i64,
) -> AppResult<template_store::Detail> {
    require_enabled(&state.db).await?;
    let saved_and_visible: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (
           SELECT 1 FROM community_saves s
           JOIN community_posts p ON p.id = s.post_id
           JOIN worksheets w ON w.id = p.worksheet_id
          WHERE s.teacher_id = $1 AND p.worksheet_id = $2 AND {})",
        visible("w")
    ))
    .bind(teacher_id)
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    if !saved_and_visible {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    let source = store::by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let content = store::latest(&state.db, id).await?.content;
    let template = template_of(&source.settings, &content)?;
    let title = crate::text::with_suffix(&source.title, "（收藏範本）", MAX_TITLE_CHARS);
    let category =
        crate::materials::catalog::suggest_sample_category(&template.worksheet_kind, &title);
    let row =
        template_store::insert_ready(&state.db, teacher_id, &title, category, &template).await?;
    log_usage(
        &state.db,
        teacher_id,
        "community_template_created",
        json!({"worksheet_id": id, "template_id": row.id}),
    )
    .await?;
    template_store::detail(&state.db, row.id).await
}

// ---------------------------------------------------------------- remix

/// What a copy (拿來改, 挑大題合成) never takes from a block of someone else's worksheet: the
/// author's 教師備註 (the share dialog promises other teachers never see it), `message`, the note
/// her own generation left her on the block (why a step failed in her account, or that it waits for
/// her material), and `supplied_material`, the private material her block was written from — its
/// title is her material's, not the printed document's. What belongs to the author and not to the
/// printed document: her notes, the block's message, and which material of hers the block was
/// written from. The answer keys (參考答案, 依據, 評分說明) do come along: the dialog says a remix
/// includes the 參考答案.
pub(crate) fn drop_author_notes(block: &mut crate::worksheet::Block) {
    block.teacher_notes.clear();
    block.message = None;
    block.supplied_material = None;
}

/// 拿來改: a private copy of a shared worksheet for the caller. Returns the copy's id.
///
/// The copy is the printed document (material text, settings and the latest version, with its
/// pictures and answer keys) and nothing that belongs to the owner: no lesson, class, 備課對話,
/// template, SOP, library material, 教師的要求 or brief, 教師備註, what she deleted from the sheet
/// (字詞表 rows and 鷹架 kept for 恢復), no comments, proposals or history, and the ids that point
/// into the owner's SOP and templates are cleared. It starts private. `remixed_from` is
/// the only link back.
pub async fn remix(state: &AppState, teacher_id: i64, id: i64) -> AppResult<i64> {
    let db = &state.db;
    require_enabled(db).await?;
    let (owner, allow_remix) = shared_owner(db, id).await?;
    if owner == teacher_id {
        return Err(AppError::bad_request(
            "這是你自己的學習單，直接在我的作品裡編修就好。",
        ));
    }
    if !allow_remix {
        return Err(AppError::Forbidden("這份學習單的老師沒有開放改編。".into()));
    }
    let source = store::by_id(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let mut content = store::latest(db, id).await?.content;
    for objective in &mut content.objectives {
        objective.sop_id = None;
    }
    for block in &mut content.blocks {
        block.sop_block_id = None;
        block.template_section_id = None;
        // Her discarded drafts, not the printed document.
        block.vocabulary_removed.clear();
        block.scaffolds_removed.clear();
        drop_author_notes(block);
    }
    let mut material = source.material.clone();
    material.source = MaterialSource {
        kind: SOURCE_PASTED.to_string(),
        ..MaterialSource::default()
    };
    let filename = auto_filename(&material, None);
    let brief = crate::worksheet::Brief::default();

    let mut tx = db.begin().await?;
    // Re-check inside the transaction: a withdrawal that came in meanwhile wins.
    let still: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT p.allow_remix FROM worksheets w
           JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.id = $1 AND {} AND {} FOR SHARE OF w, p",
        visible("w"),
        post_on_wall("p")
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if still != Some(true) {
        return Err(if still.is_some() {
            AppError::Forbidden("這份學習單的老師沒有開放改編。".into())
        } else {
            AppError::not_found(MSG_NOT_FOUND)
        });
    }
    let copy: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, title, filename, material, paragraph_seq, settings,
                                 suggested, brief, generated, remixed_from, entry)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, TRUE, $8, 'community_remix') RETURNING id",
    )
    .bind(teacher_id)
    .bind(&source.title)
    .bind(&filename)
    .bind(sqlx::types::Json(&material))
    .bind(source.paragraph_seq)
    .bind(sqlx::types::Json(&source.settings))
    .bind(sqlx::types::Json(&brief))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    // The pictures of the slots: the same stored files (a picture never changes and is never
    // deleted), their own rows without the owner's model call.
    sqlx::query(
        "INSERT INTO worksheet_images (worksheet_id, teacher_id, block_id, slot_id, source, status,
                                       current, storage_key, content_type, bytes, width, height,
                                       sha256, finished_at)
         SELECT $1, $2, block_id, slot_id, source, status, TRUE, storage_key, content_type, bytes,
                width, height, sha256, now()
           FROM worksheet_images
          WHERE worksheet_id = $3 AND current AND status IN ('done', 'removed')",
    )
    .bind(copy)
    .bind(teacher_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    store::insert_version(&mut tx, copy, &content, &store::VersionSource::Created).await?;
    notify_borrowed(
        &mut tx,
        owner,
        id,
        &source.title,
        &format!("borrowed:{copy}"),
    )
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_remix",
        json!({"worksheet_id": id, "copy_id": copy}),
    )
    .await?;
    tx.commit().await?;
    Ok(copy)
}

/// Where a copy came from, for 「改編自 …」: only while the original is still shared (and the
/// switch is on). Afterwards the copy says nothing about it.
#[derive(Debug, Serialize)]
pub struct RemixSource {
    pub id: i64,
    pub title: String,
    pub owner_name: String,
    /// The card the name links to; none for 「一位老師」.
    pub owner_key: Option<String>,
}

/// 通知 for the author: someone borrowed the worksheet. The payload names the worksheet only;
/// `dedupe_key` is what keeps one notice per borrowing (a remix, or one source of a composition).
pub(super) async fn notify_borrowed(
    tx: &mut sqlx::PgConnection,
    owner: i64,
    worksheet_id: i64,
    title: &str,
    dedupe_key: &str,
) -> sqlx::Result<()> {
    crate::notifications::notify(
        tx,
        owner,
        crate::notifications::Kind::Borrowed,
        json!({"worksheet_id": worksheet_id, "title": title}),
        Some(dedupe_key),
    )
    .await?;
    Ok(())
}

pub async fn remix_source(db: &PgPool, worksheet_id: i64) -> AppResult<Option<RemixSource>> {
    if !crate::settings::community_enabled(db).await? {
        return Ok(None);
    }
    let row: Option<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(&format!(
        "SELECT w.id, w.title, {OWNER_CODE}, {OWNER_KEY}
           FROM worksheets c
           JOIN worksheets w ON w.id = c.remixed_from
           JOIN community_posts cp ON cp.worksheet_id = w.id
           JOIN teachers t ON t.id = w.teacher_id
          WHERE c.id = $1 AND {}",
        visible("w")
    ))
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, title, code, key)| RemixSource {
        id,
        title,
        owner_key: owner_key(code.as_deref(), key),
        owner_name: owner_name(code),
    }))
}

#[cfg(test)]
mod tests {
    use super::owner_key;

    #[test]
    fn only_a_signed_post_links_to_its_owner() {
        let key = || Some("k".to_string());
        assert_eq!(owner_key(Some("王老師"), key()), key());
        assert_eq!(owner_key(None, key()), None);
        assert_eq!(owner_key(Some("王老師"), None), None);
    }
}
