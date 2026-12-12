//! Exact text sent to a worksheet or CoRe model, stored separately from operational logs.
//! No file bytes, bearer tokens or private model reasoning are supplied by callers.

use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::interactions::InteractionMeta;

pub(crate) async fn text(
    db: &PgPool,
    meta: &InteractionMeta,
    interaction: i64,
    system: &str,
    user: &str,
) -> sqlx::Result<()> {
    if meta.links.worksheet_id.is_some()
        || meta.links.prep_turn_id.is_some()
        || matches!(meta.module, "core_assist" | "siop_draft_check")
    {
        capture(db, interaction, json!({ "system": system, "user": user })).await?;
    }
    Ok(())
}

pub(crate) async fn capture(db: &PgPool, interaction: i64, mut prompt: Value) -> sqlx::Result<()> {
    crate::ai::strip_nul(&mut prompt);
    sqlx::query(
        "WITH source_ids AS MATERIALIZED (
            SELECT DISTINCT source_id::bigint AS id
              FROM ai_interactions a
              LEFT JOIN prep_turns t ON t.id = a.prep_turn_id
              LEFT JOIN prep_sessions s ON s.id = t.session_id
              LEFT JOIN worksheets w ON w.id = COALESCE(a.worksheet_id, t.worksheet_id, t.chat_worksheet_id)
              LEFT JOIN worksheet_templates tpl ON tpl.id = COALESCE(w.template_id, s.template_id)
              LEFT JOIN draft_reviews d ON a.module = 'siop_draft_check'
                  AND d.id::text = a.input_snapshot #>> '{prep,draft_review_id}'
              CROSS JOIN LATERAL unnest(ARRAY[
                 s.material_id::text, tpl.source_material_id::text, d.source_material_id::text,
                 w.material #>> '{source,material_id}', d.passage #>> '{source,material_id}',
                 a.input_snapshot #>> '{prep,material_id}', a.input_snapshot #>> '{sop,material_id}',
                 a.input_snapshot #>> '{material_id}'
              ]) AS refs(source_id)
             WHERE a.id = $1 AND source_id ~ '^[1-9][0-9]{0,17}$'
        ), present AS MATERIALIZED (
            SELECT m.id FROM materials m JOIN source_ids s ON s.id = m.id
             ORDER BY m.id FOR KEY SHARE OF m
        )
        INSERT INTO research_model_payloads (interaction_id, material_ids, prompt, purged_at)
        SELECT $1, ARRAY(SELECT id FROM source_ids ORDER BY id),
               CASE WHEN found_all THEN $2 END,
               CASE WHEN NOT found_all THEN now() END
          FROM (SELECT (SELECT count(*) FROM source_ids) = (SELECT count(*) FROM present) AS found_all) origin
        ON CONFLICT (interaction_id) DO NOTHING",
    )
    .bind(interaction).bind(prompt).execute(db).await?;
    Ok(())
}

pub(crate) async fn reply(db: &PgPool, interaction: i64, mut response: Value) -> sqlx::Result<()> {
    crate::ai::strip_nul(&mut response);
    sqlx::query(
        "UPDATE research_model_payloads SET response = $2
          WHERE interaction_id = $1 AND purged_at IS NULL AND response IS NULL",
    )
    .bind(interaction)
    .bind(response)
    .execute(db)
    .await?;
    Ok(())
}
