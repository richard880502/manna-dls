use super::stickers;
use super::*;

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
    /// `worksheet`, `comprehension`, `tiered`, `vocabulary` or `pattern`: the kind of worksheet.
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
    /// `worksheet`, `comprehension`, `tiered`, `vocabulary` or `pattern`.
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
pub(super) fn cover(title: &str, content: &Content) -> Option<Sheet> {
    // No versions set: 一般版, as everywhere else.
    let level = content.levels.first().copied().unwrap_or(Level::Standard);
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
    sheet.last_page = None;
    Some(sheet)
}

pub(super) fn content_of(value: serde_json::Value) -> Content {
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

pub(super) const REMIXES: &str = remixes_sql!();
/// 收到的貼紙數 of the post aliased `p` (我的分享).
pub(super) const STICKERS_OF_P: &str = stickers::stickers_sql!("p");

pub(super) const CARD_COLUMNS: &str = concat!(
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

pub(super) const CARD_FROM: &str = "FROM worksheets w
        JOIN community_posts cp ON cp.worksheet_id = w.id
        JOIN teachers t ON t.id = w.teacher_id
        JOIN LATERAL (SELECT content FROM worksheet_versions
                       WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE";

/// The latest version (`v`) has blocks: a worksheet with none has nothing to show on the wall.
const HAS_BLOCKS: &str = "jsonb_array_length(v.content -> 'blocks') > 0";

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

/// The post of a worksheet on the wall and its author, with the post row locked until the caller's
/// transaction ends; 404 when it is not on the wall. [`post_on_wall`] is stated besides
/// [`visible`] so that a withdrawal or a PI hide that commits while this waits wins.
pub(super) async fn lock_shared_post(
    conn: &mut sqlx::PgConnection,
    worksheet_id: i64,
) -> AppResult<(i64, i64)> {
    sqlx::query_as(&format!(
        "SELECT cp.id, cp.teacher_id
           FROM community_posts cp JOIN worksheets w ON w.id = cp.worksheet_id
          WHERE w.id = $1 AND {} AND {}
            FOR SHARE OF cp",
        visible("w"),
        post_on_wall("cp")
    ))
    .bind(worksheet_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

#[derive(sqlx::FromRow)]
pub(super) struct CardRow {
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

pub(super) struct CardParts {
    pub(super) meta: Meta,
    pub(super) post_id: i64,
    has_note: bool,
    pub(super) content: Content,
    saved_at: Option<DateTime<Utc>>,
    total: i64,
    labels: Vec<String>,
    objectives: String,
}

impl CardRow {
    pub(super) fn parts(self) -> CardParts {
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

pub(super) fn clamp(q: &Query) -> (i64, i64) {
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
pub(super) const LABELS: &str = "ARRAY(SELECT jsonb_array_elements_text(
        COALESCE(w.settings -> 'student_tasks', '[]'::jsonb)))";
pub(super) const OBJECTIVES: &str = "concat_ws(' ', COALESCE(w.settings ->> 'content_objective',
                                     w.settings ->> 'objective'),
                          w.settings ->> 'language_objective')";
pub(super) const FIELDS: [search::Field<'static>; 3] = [
    search::Field::text("title", "w.title", search::weight::TITLE),
    search::Field::tags("labels", LABELS, search::weight::LABEL),
    search::Field::text("objectives", OBJECTIVES, search::weight::SUMMARY),
];

pub(super) fn check_query(q: &Query) -> AppResult<(search::Query, Option<&str>, Option<&str>)> {
    let text = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    max_chars_400("搜尋字", text.unwrap_or_default(), MAX_QUERY_CHARS)?;
    let output = q.output.as_deref().filter(|o| !o.is_empty());
    if output.is_some_and(|o| crate::worksheet::Output::parse(o).is_none()) {
        return Err(AppError::bad_request(
            "output 需為 worksheet、comprehension、tiered、vocabulary 或 pattern。",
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

pub(super) fn explain(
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

pub(super) async fn page(db: &PgPool, viewer: i64, q: &Query, scope: Scope) -> AppResult<Page> {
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
    // Only 探索 keeps the guard: 我的收藏 and a card page list what they listed before.
    let guard = if scope == Scope::Wall {
        format!(" AND {HAS_BLOCKS}")
    } else {
        String::new()
    };
    let head = format!(
        "SELECT {CARD_COLUMNS}, {saved_col} AS saved_at, {LABELS} AS labels,
                {OBJECTIVES} AS objectives, COUNT(*) OVER () AS total
           {CARD_FROM} {saved_join}
          WHERE {visible_sql}{guard} AND ("
    )
    .replace("$1", &me);
    let mut qb = QueryBuilder::<Postgres>::new(head);
    qb.push_bind(output);
    qb.push("::TEXT IS NULL OR w.settings ->> 'output' = ");
    qb.push_bind(output);
    qb.push(") AND (");
    qb.push_bind(level);
    qb.push("::TEXT IS NULL OR (jsonb_exists(v.content -> 'levels', ");
    qb.push_bind(level);
    qb.push(") OR (");
    qb.push_bind(level);
    qb.push(" = 'standard' AND jsonb_array_length(v.content -> 'levels') = 0)))");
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
