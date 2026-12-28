use super::*;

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
    /// 教師歷程 ([`process`]): the `ref`s of everything she shares besides the worksheet. Absent:
    /// unchanged for a share that is updated, nothing for a new one or one after a withdrawal. Not
    /// read when the share is withdrawn.
    pub process: Option<Vec<String>>,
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
    title: String,
    content: Option<serde_json::Value>,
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
pub(super) async fn text_of(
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
        "SELECT w.generated, w.title, v.content, p.id AS post_id,
                p.shared_at, p.share_name,
                COALESCE(p.allow_remix, TRUE) AS allow_remix, (p.hidden_at IS NOT NULL) AS hidden
           FROM worksheets w
           LEFT JOIN community_posts p ON p.worksheet_id = w.id
           LEFT JOIN LATERAL (SELECT content FROM worksheet_versions
                               WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE
          WHERE w.id = $1 AND w.teacher_id = $2 AND w.deleted_at IS NULL FOR UPDATE OF w",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(ShareRow {
        generated,
        title,
        content,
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
        if cover(&title, &content_of(content.unwrap_or_default())).is_none() {
            return Err(AppError::Conflict(
                "這份學習單沒有可以顯示的內容，補上題目之後才能分享。".into(),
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
        // Shared again without a word about the process, nothing goes along: what she withdrew is
        // not readable again before she has seen it ticked.
        if let Some(refs) = req.process.or((!update).then(Vec::new)) {
            process::save(&mut tx, teacher_id, id, &refs).await?;
        }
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
        let process_now = process::shared_count(&mut tx, id).await?;
        log_usage(
            &mut *tx,
            teacher_id,
            "community_share",
            json!({"worksheet_id": id, "post_id": post_id, "name": name_now,
                   "allow_remix": allow_now, "update": update, "note": !note_now.is_empty(),
                   "links": links_now.len(), "images": images_now.len(),
                   "process": process_now}),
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
    crate::storage::forget(state, &forget).await;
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
