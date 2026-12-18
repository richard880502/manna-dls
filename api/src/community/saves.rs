use super::*;

// ---------------------------------------------------------------- save, unsave

/// The owner of a shared worksheet (to refuse saving and remixing one's own) and whether it may
/// be remixed. 404 when it is not shared or deleted.
pub(super) async fn shared_owner(db: &PgPool, id: i64) -> AppResult<(i64, bool)> {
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
    save_in_tx(&mut tx, teacher_id, id).await?;
    tx.commit().await?;
    Ok(())
}

/// The caller owns the transaction so saving the original and creating a remix are atomic.
pub(super) async fn save_in_tx(
    tx: &mut sqlx::PgConnection,
    teacher_id: i64,
    id: i64,
) -> AppResult<()> {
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
