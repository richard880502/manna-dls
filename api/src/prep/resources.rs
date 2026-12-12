//! The 找教學資源 turn.

use std::collections::{HashMap, HashSet};

use serde_json::json;

use super::store::SessionRow;
use super::{MaterialRef, ResourceItem, Resources, CURRICULUM_TOP, MATERIALS_TOP};
use crate::error::AppResult;
use crate::retrieval::{self, CurriculumFilter, KbItem};
use crate::AppState;

pub const MSG_NO_KB: &str = "知識庫裡沒有找到相關條目。";
pub const MSG_NO_EXTERNAL: &str = "外部資源（影片、網站）搜尋還沒有開放。";
use super::context::{curriculum_ref, logged_material_query, material, material_query};
use super::run::{Outcome, TurnInput, MSG_MATERIAL_GONE};

pub(super) async fn resources(state: &AppState, input: &TurnInput) -> AppResult<Outcome> {
    let db = &state.db;
    let session = &input.session;
    let m = material(db, session).await?;
    let topic = session.topic.clone().unwrap_or_default();
    let (query, logged_query) = match &m {
        Some(m) => {
            let q = material_query(m);
            let logged = logged_material_query(&q);
            (q, logged)
        }
        None => (topic.clone(), topic.clone()),
    };
    if query.trim().is_empty() {
        return Ok(Err(MSG_MATERIAL_GONE.to_string()));
    }
    let found = retrieval::retrieve_curriculum_hybrid(
        db,
        &state.embedder,
        &input.track,
        &CurriculumFilter::default(),
        &query,
        CURRICULUM_TOP,
    )
    .await?;
    let curriculum: Vec<ResourceItem> = found
        .items
        .iter()
        .map(|s| {
            let r = curriculum_ref(&s.item);
            ResourceItem {
                code: r.code,
                text: r.text,
                school_track: Some(s.item.school_track.clone()).filter(|t| !t.is_empty()),
                similarity: s.similarity,
            }
        })
        .collect();
    let codes: Vec<String> = curriculum.iter().map(|c| c.code.clone()).collect();
    retrieval::log(db, None, &logged_query, &input.track, &codes, &found.trace).await?;
    let materials = own_materials(db, session, &query).await?;
    let note = if curriculum.is_empty() && materials.is_empty() {
        format!("{MSG_NO_KB}{MSG_NO_EXTERNAL}")
    } else {
        MSG_NO_EXTERNAL.to_string()
    };
    let result = Resources {
        curriculum,
        materials,
        note,
    };
    Ok(Ok((Some(json!(result)), None)))
}

/// The teacher's own library materials (我的教材: personal, not worksheet samples) that share
/// words with `query` (keyword ranking), best first, without the session's own.
async fn own_materials(
    db: &sqlx::PgPool,
    session: &SessionRow,
    query: &str,
) -> AppResult<Vec<MaterialRef>> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, title, left(text, 6000) FROM materials
          WHERE teacher_id = $1 AND scope = 'personal' AND purpose = 'material'
            AND ($2::BIGINT IS NULL OR id <> $2)
          ORDER BY id DESC LIMIT 500",
    )
    .bind(session.teacher_id)
    .bind(session.material_id)
    .fetch_all(db)
    .await?;
    let titles: HashMap<String, (i64, String)> = rows
        .iter()
        .map(|(id, title, _)| (id.to_string(), (*id, title.clone())))
        .collect();
    let items: Vec<KbItem> = rows
        .into_iter()
        .map(|(id, title, text)| KbItem {
            item_code: id.to_string(),
            version: 1,
            category: "material".to_string(),
            school_track: String::new(),
            title,
            content: text,
            source_doc: String::new(),
            source_version: String::new(),
            source_page: String::new(),
            official_code: String::new(),
            item_kind: String::new(),
            strand_name: String::new(),
            stage: String::new(),
            subject: String::new(),
            advanced: false,
            recurring: false,
        })
        .collect();
    // Sharing a couple of common words ("students", "people") is not being related: a material
    // is listed when its title shares a word with the lesson, or when it shares at least 2
    // distinct words and at least a quarter of the shorter side's words.
    let query_words: HashSet<String> = crate::text::tokenize(query).into_iter().collect();
    let related = |item: &KbItem| {
        let words: HashSet<String> =
            crate::text::tokenize(&format!("{} {}", item.title, item.content))
                .into_iter()
                .collect();
        let shared = words.intersection(&query_words).count();
        let shorter = words.len().min(query_words.len());
        let title_shared = crate::text::tokenize(&item.title)
            .iter()
            .any(|w| query_words.contains(w));
        title_shared || (shared >= 2 && shared * 4 >= shorter)
    };
    let items: Vec<KbItem> = items.into_iter().filter(|i| related(i)).collect();
    let mut ranked = retrieval::rank(query, items, MATERIALS_TOP * 4);
    // Best score first, newest first among equals.
    ranked.sort_by(|a, b| {
        b.score.cmp(&a.score).then_with(|| {
            let id = |s: &retrieval::Scored| s.item.item_code.parse::<i64>().unwrap_or(0);
            id(b).cmp(&id(a))
        })
    });
    Ok(ranked
        .into_iter()
        .take(MATERIALS_TOP)
        .filter_map(|s| titles.get(&s.item.item_code).cloned())
        .map(|(id, title)| MaterialRef {
            id,
            title: if title.trim().is_empty() {
                "未命名教材".to_string()
            } else {
                title
            },
        })
        .collect())
}
