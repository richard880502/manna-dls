//! The semantic index of the teaching materials, and the semantic half of their
//! search (docs/SEARCH.md「語意搜尋」).
//!
//! * **What is embedded**: every material (`purpose = 'material'`) with text or described
//!   pictures, the platform's and the teachers' own. A teacher's own are searched only by that
//!   teacher ([`similar`]); the privacy page (`web/src/pages/PrivacyPage.tsx`) says that they
//!   are sent.
//! * **Chunks**: a material is cut into passages of at most [`CHUNK_CHARS`] characters
//!   ([`chunk_spans`]); each is embedded as `標題｜類別：passage` ([`embed_text`]). What the
//!   pictures of a material show ([`crate::materials::pictures`]) is one more passage per page
//!   or picture. Search takes each material's best passage.
//! * **Idempotent and resumable**, like [`crate::kb_embeddings`] (whose guard and retries it
//!   shares): a material is current when its stored model, dimensions and content hash match,
//!   and only the others are rebuilt. A material is rebuilt as a whole, in one transaction
//!   (delete the old chunks, insert the new, write the state), so a run that stops leaves
//!   every material either old or new, never half of each.
//! * **Never in the way**: runs happen in the background (startup and every few minutes,
//!   after an admin changes a platform material or its OCR ends, or by hand). A material that fails is logged and recorded
//!   in `embedding_jobs`; the run gives up after [`MAX_CONSECUTIVE_FAILURES`] in a row (the
//!   provider is down) and the next run continues. Search keeps working by keyword.
//!   The same run first brings the exam papers' sentence index up to date
//!   ([`crate::worksheet::exam_sentences`]), which needs no provider.
//! * **Search** ([`similar`]): the query's vector against every chunk of the current model,
//!   best chunk per material, the top [`VECTOR_CANDIDATES`] materials. How these join the
//!   keyword results is `materials::browse`'s business; the constants that decide it are here.

use std::collections::HashSet;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::PgPool;

use crate::embedding::{vector_literal, Embedder};
use crate::kb_embeddings::{embed_with_retries, finish, BATCH};
use crate::materials::catalog::{PURPOSE_MATERIAL, SCOPE_PERSONAL, SCOPE_PLATFORM};
use crate::materials::pictures::{self, PagePictures};
use crate::AppState;

/// Longest passage, in characters. The chunker is mirrored by the evaluation of
/// docs/LIBRARY_SEARCH_EVAL.md; change both together.
pub const CHUNK_CHARS: usize = 600;
/// A passage with fewer non-whitespace characters than this is dropped.
pub const MIN_CHUNK_CHARS: usize = 20;
/// Longest text sent for one passage (with its title and category).
const EMBED_CHARS: usize = 2_000;
/// Part of the content hash: bump it when the chunker or [`embed_text`] changes, so every
/// material is rebuilt.
const RECIPE_VERSION: &str = "manna-material-chunks-v1";
/// A run stops after this many materials failing one after the other.
const MAX_CONSECUTIVE_FAILURES: usize = 3;

// Search parameters; docs/LIBRARY_SEARCH_EVAL.md says how they were chosen.
/// Materials taken from the vector ranking (best chunk of each).
pub const VECTOR_CANDIDATES: i64 = 20;
/// A material that does not match by keyword is admitted only if its best-chunk similarity is
/// within this of the highest among the candidates (absolute similarities are no use: every
/// document scores about the same against every query).
pub const SEMANTIC_MARGIN: f32 = 0.05;
/// Most materials that join the results this way, best first.
pub const SEMANTIC_ONLY_MAX: usize = 5;
/// With this many keyword matches or more, no material joins by similarity (the vector ranking
/// still takes part in ordering the keyword matches).
pub const KEYWORD_ENOUGH: i64 = 3;
/// Characters of the passage shown on a card that matched by similarity only.
const PASSAGE_CHARS: usize = 110;

/// The materials the index may cover (`m` is `materials`): all of them, except the own
/// materials of a disabled or deleted account.
pub(crate) fn covered() -> String {
    format!(
        "m.purpose = '{PURPOSE_MATERIAL}'
         AND (m.scope = '{SCOPE_PLATFORM}' OR NOT EXISTS (SELECT 1 FROM teachers t
              WHERE t.id = m.teacher_id
                AND (t.disabled_at IS NOT NULL OR t.deleted_at IS NOT NULL)))"
    )
}

/// The rows the index covers: those of [`covered`] with text or with described pictures.
fn eligible() -> String {
    format!(
        "{} AND (btrim(m.text) <> ''
              OR jsonb_array_length(COALESCE(m.pictures, '[]'::jsonb)) > 0)",
        covered()
    )
}

// ---------------------------------------------------------------- chunks

/// `(start_char, char_len)` of every passage of `text`; offsets count characters.
///
/// The text is split at `\n`. Consecutive lines are joined (with the `\n` between them) while
/// the passage stays within [`CHUNK_CHARS`]; a line longer than that is cut into pieces of
/// [`CHUNK_CHARS`], each its own passage. Passages with fewer than [`MIN_CHUNK_CHARS`]
/// non-whitespace characters are dropped.
pub fn chunk_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    let mut pos = 0usize;
    for line in text.split('\n') {
        let len = line.chars().count();
        if len > CHUNK_CHARS {
            spans.extend(open.take());
            let mut at = 0;
            while at < len {
                let piece = CHUNK_CHARS.min(len - at);
                spans.push((pos + at, piece));
                at += piece;
            }
        } else {
            open = match open {
                Some((start, total)) if total + 1 + len <= CHUNK_CHARS => {
                    Some((start, total + 1 + len))
                }
                Some(full) => {
                    spans.push(full);
                    Some((pos, len))
                }
                None => Some((pos, len)),
            };
        }
        pos += len + 1;
    }
    spans.extend(open);
    let chars: Vec<char> = text.chars().collect();
    spans.retain(|&(start, len)| {
        chars[start..start + len]
            .iter()
            .filter(|c| !c.is_whitespace())
            .count()
            >= MIN_CHUNK_CHARS
    });
    spans
}

/// The passage at `(start, len)` of `chars`.
fn passage(chars: &[char], (start, len): (usize, usize)) -> String {
    chars[start..start + len].iter().collect()
}

/// A passage of the index: a piece of the text (`span`), or what a page or picture shows.
struct Passage {
    span: Option<(usize, usize)>,
    picture: Option<String>,
}

/// `標題｜類別：passage`, whitespace runs collapsed to one space, cut at [`EMBED_CHARS`]. The
/// title and the category say what kind of document a passage belongs to, which a passage of
/// an exam paper often does not say itself.
pub fn embed_text(title: &str, category: &str, passage: &str) -> String {
    let text = format!(
        "{}｜{}：{}",
        title,
        category,
        passage.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    text.chars().take(EMBED_CHARS).collect()
}

/// SHA-256 of the recipe version, title, category, text and, for every entry of `pictures`, its
/// number and text. Without pictures this is unchanged, so nothing is rebuilt.
pub fn content_hash(title: &str, category: &str, text: &str, pictures: &[PagePictures]) -> String {
    let mut h = Sha256::new();
    for part in [RECIPE_VERSION, title, category, text] {
        h.update(part.as_bytes());
        h.update(b"\n");
    }
    for p in pictures {
        h.update(p.page.to_string().as_bytes());
        h.update(b"\n");
        h.update(p.text.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

// ---------------------------------------------------------------- indexing job

#[derive(sqlx::FromRow)]
struct MaterialRow {
    id: i64,
    title: String,
    category: String,
    text: String,
    pictures: Option<Json<Vec<PagePictures>>>,
    model: Option<String>,
    dims: Option<i32>,
    content_hash: Option<String>,
}

/// Eligible materials whose index is missing or was made with another model, size or text.
/// With `force`, all of them. Newest first, so that a few materials that always fail cannot
/// keep the others from their turn.
async fn pending(db: &PgPool, embedder: &Embedder, force: bool) -> sqlx::Result<Vec<i64>> {
    let rows: Vec<MaterialRow> = sqlx::query_as(&format!(
        "SELECT m.id, m.title, m.category, m.text, m.pictures, s.model, s.dims, s.content_hash
           FROM materials m
           LEFT JOIN material_embedding_state s ON s.material_id = m.id
          WHERE {}
          ORDER BY m.id DESC",
        eligible()
    ))
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let pictures = r.pictures.as_deref().map_or(&[][..], Vec::as_slice);
            let hash = content_hash(&r.title, &r.category, &r.text, pictures);
            let current = r.model.as_deref() == Some(embedder.model())
                && r.dims == Some(embedder.dims() as i32)
                && r.content_hash.as_deref() == Some(hash.as_str());
            (force || !current).then_some(r.id)
        })
        .collect())
}

/// Embeds every passage of one material and replaces its chunks.
async fn index_material(
    db: &PgPool,
    embedder: &Embedder,
    job_id: i64,
    id: i64,
) -> Result<(), String> {
    // Re-read because the text or eligibility may have changed since the run started.
    type Row = (
        String,
        String,
        String,
        Option<Json<Vec<PagePictures>>>,
        Option<String>,
    );
    let row: Option<Row> = sqlx::query_as(&format!(
        "SELECT m.title, m.category, m.text, m.pictures, m.ext FROM materials m
          WHERE m.id = $1 AND {}",
        eligible()
    ))
    .bind(id)
    .fetch_optional(db)
    .await
    .map_err(|e| format!("database error: {e}"))?;
    let Some((title, category, text, pictures, ext)) = row else {
        return Ok(());
    };
    let pictures = pictures.map(|p| p.0).unwrap_or_default();
    let hash = content_hash(&title, &category, &text, &pictures);
    let chars: Vec<char> = text.chars().collect();
    let spans = chunk_spans(&text).into_iter().map(|span| Passage {
        span: Some(span),
        picture: None,
    });
    let passages: Vec<Passage> = spans
        .chain(pictures.iter().map(|p| Passage {
            span: None,
            picture: Some(pictures::labelled(ext.as_deref(), p)),
        }))
        .collect();
    let texts: Vec<String> = passages
        .iter()
        .map(|p| match (&p.picture, p.span) {
            (Some(picture), _) => embed_text(&title, &category, picture),
            (None, span) => embed_text(
                &title,
                &category,
                &passage(&chars, span.unwrap_or_default()),
            ),
        })
        .collect();
    let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(texts.len());
    for batch in texts.chunks(BATCH) {
        vectors.extend(
            embed_with_retries(embedder, batch)
                .await
                .map_err(|e| e.to_string())?,
        );
    }
    store(db, embedder, job_id, id, &hash, &passages, &vectors)
        .await
        .map_err(|e| format!("database error: {e}"))
}

async fn store(
    db: &PgPool,
    embedder: &Embedder,
    job_id: i64,
    id: i64,
    hash: &str,
    passages: &[Passage],
    vectors: &[Vec<f32>],
) -> sqlx::Result<()> {
    let seqs: Vec<i32> = (0..passages.len() as i32).collect();
    let spans = || passages.iter().map(|p| p.span);
    let starts: Vec<Option<i32>> = spans().map(|s| s.map(|s| s.0 as i32)).collect();
    let lens: Vec<Option<i32>> = spans().map(|s| s.map(|s| s.1 as i32)).collect();
    let pictures: Vec<Option<&str>> = passages.iter().map(|p| p.picture.as_deref()).collect();
    let literals: Vec<String> = vectors.iter().map(|v| vector_literal(v)).collect();
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM material_chunks WHERE material_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO material_chunks (material_id, seq, start_char, char_len, picture, model, dims, embedding)
         SELECT $1, t.seq, t.start_char, t.char_len, t.picture, $2, $3, t.embedding::vector
           FROM UNNEST($4::int[], $5::int[], $6::int[], $7::text[], $8::text[])
                AS t(seq, start_char, char_len, picture, embedding)",
    )
    .bind(id)
    .bind(embedder.model())
    .bind(embedder.dims() as i32)
    .bind(&seqs)
    .bind(&starts)
    .bind(&lens)
    .bind(&pictures)
    .bind(&literals)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO material_embedding_state (material_id, model, dims, content_hash, chunk_count)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (material_id) DO UPDATE
            SET model = EXCLUDED.model, dims = EXCLUDED.dims,
                content_hash = EXCLUDED.content_hash, chunk_count = EXCLUDED.chunk_count,
                embedded_at = now()",
    )
    .bind(id)
    .bind(embedder.model())
    .bind(embedder.dims() as i32)
    .bind(hash)
    .bind(passages.len() as i32)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE embedding_jobs SET embedded = embedded + 1 WHERE id = $1")
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// One indexing run over the materials. Returns the job id when a job row was written
/// (nothing to do and not asked for by hand: no row).
pub(crate) async fn run_once(
    db: &PgPool,
    embedder: &Embedder,
    trigger: &str,
    started_by: Option<i64>,
    force: bool,
) -> sqlx::Result<Option<i64>> {
    // What no longer qualifies (its text was emptied, with no described pictures) is never read;
    // a deleted material took its rows with it.
    for table in ["material_chunks", "material_embedding_state"] {
        sqlx::query(&format!(
            "DELETE FROM {table} x USING materials m
              WHERE m.id = x.material_id AND NOT ({})",
            eligible()
        ))
        .execute(db)
        .await?;
    }

    let todo = pending(db, embedder, force).await?;
    if todo.is_empty() && trigger != "manual" {
        return Ok(None);
    }
    let job_id: i64 = sqlx::query_scalar(
        "INSERT INTO embedding_jobs (target, trigger, model, dims, total, started_by)
         VALUES ('materials', $1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(trigger)
    .bind(embedder.model())
    .bind(embedder.dims() as i32)
    .bind(todo.len() as i32)
    .bind(started_by)
    .fetch_one(db)
    .await?;

    let (mut failed, mut in_a_row, mut first_error) = (0usize, 0usize, None::<String>);
    for &id in &todo {
        match index_material(db, embedder, job_id, id).await {
            Ok(()) => in_a_row = 0,
            Err(message) => {
                tracing::warn!(job_id, material_id = id, error = %message, "material embedding failed");
                failed += 1;
                in_a_row += 1;
                first_error.get_or_insert(format!("material {}: {message}", id));
                if in_a_row == MAX_CONSECUTIVE_FAILURES {
                    break;
                }
            }
        }
    }
    let error = first_error.map(|e| format!("{failed} failed; first: {e}"));
    finish(db, job_id, error.as_deref()).await?;
    tracing::info!(
        job_id,
        materials = todo.len(),
        failed,
        "material embedding job done"
    );
    Ok(Some(job_id))
}

/// Coverage of the material index and the latest run (`materials` of the embedding status).
pub async fn status(state: &AppState) -> sqlx::Result<Value> {
    let embedder = &state.embedder;
    let (total, embedded, chunks): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT COUNT(*),
                COUNT(s.material_id) FILTER (WHERE s.model = $1 AND s.dims = $2),
                COALESCE(SUM(s.chunk_count) FILTER (WHERE s.model = $1 AND s.dims = $2), 0)::bigint
           FROM materials m
           LEFT JOIN material_embedding_state s ON s.material_id = m.id
          WHERE {}",
        eligible()
    ))
    .bind(embedder.model())
    .bind(embedder.dims() as i32)
    .fetch_one(&state.db)
    .await?;
    let job: Option<crate::kb_embeddings::JobRow> = sqlx::query_as(
        "SELECT id, trigger, model, dims, status, total, embedded, error, created_at, finished_at
           FROM embedding_jobs WHERE target = 'materials' ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(&state.db)
    .await?;
    let enabled = embedder.enabled();
    Ok(json!({
        "total": total,
        // Materials indexed with the current model; 0 while embeddings are off.
        "embedded": if enabled { embedded } else { 0 },
        "chunks": if enabled { chunks } else { 0 },
        "job": job,
    }))
}

// ---------------------------------------------------------------- search

/// A material near the query: its best passage.
#[derive(Debug, Clone, PartialEq)]
pub struct Similar {
    pub id: i64,
    /// Cosine similarity of the best passage.
    pub similarity: f32,
    /// The best passage, as stored (whitespace not collapsed).
    pub passage: String,
}

/// The [`VECTOR_CANDIDATES`] materials nearest to `query`, best first: the platform's, or with
/// `owner` only that teacher's own (nobody else's are ever read). `None` when embeddings are
/// off, the query cannot be embedded within its time budget, nothing is indexed with the current
/// model, or the lookup fails: the caller then searches by keyword only.
pub async fn similar(
    db: &PgPool,
    embedder: &Embedder,
    query: &str,
    owner: Option<i64>,
) -> Option<Vec<Similar>> {
    if !embedder.enabled() {
        return None;
    }
    let vector = match embedder.embed_query(query).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "material search: query embedding failed; keyword only");
            return None;
        }
    };
    let rows: sqlx::Result<Vec<(i64, f64, String)>> = sqlx::query_as(&format!(
        "SELECT best.material_id, best.similarity,
                COALESCE(best.picture, substr(m.text, best.start_char + 1, best.char_len))
           FROM (SELECT DISTINCT ON (c.material_id) c.material_id, c.start_char, c.char_len,
                        c.picture, 1 - (c.embedding <=> $1::vector) AS similarity
                   FROM material_chunks c
                   JOIN materials o ON o.id = c.material_id
                  WHERE c.model = $2 AND c.dims = $3
                    AND o.purpose = '{PURPOSE_MATERIAL}'
                    AND CASE WHEN $5::bigint IS NULL THEN o.scope = '{SCOPE_PLATFORM}'
                             ELSE o.scope = '{SCOPE_PERSONAL}' AND o.teacher_id = $5 END
                  ORDER BY c.material_id, c.embedding <=> $1::vector) best
           JOIN materials m ON m.id = best.material_id
          ORDER BY best.similarity DESC, best.material_id
          LIMIT $4",
    ))
    .bind(vector_literal(&vector))
    .bind(embedder.model())
    .bind(embedder.dims() as i32)
    .bind(VECTOR_CANDIDATES)
    .bind(owner)
    .fetch_all(db)
    .await;
    match rows {
        Ok(rows) if !rows.is_empty() => Some(
            rows.into_iter()
                .map(|(id, similarity, passage)| Similar {
                    id,
                    similarity: similarity as f32,
                    passage,
                })
                .collect(),
        ),
        Ok(_) => None,
        Err(e) => {
            tracing::warn!(error = %e, "material search: vector lookup failed; keyword only");
            None
        }
    }
}

/// The candidates that join the results without matching by keyword (`hits` is best first):
/// none when `keyword_total` (all materials the keywords match) is [`KEYWORD_ENOUGH`] or more;
/// otherwise those within [`SEMANTIC_MARGIN`] of the best candidate, at most
/// [`SEMANTIC_ONLY_MAX`].
pub fn semantic_only(
    hits: &[Similar],
    keyword_matched: &HashSet<i64>,
    keyword_total: i64,
) -> Vec<Similar> {
    let Some(best) = hits.first().map(|h| h.similarity) else {
        return Vec::new();
    };
    if keyword_total >= KEYWORD_ENOUGH {
        return Vec::new();
    }
    hits.iter()
        .filter(|h| h.similarity >= best - SEMANTIC_MARGIN && !keyword_matched.contains(&h.id))
        .take(SEMANTIC_ONLY_MAX)
        .cloned()
        .collect()
}

/// The passage of a card that matched by similarity: whitespace collapsed, cut at
/// [`PASSAGE_CHARS`] with 「…」; `None` when it is empty.
pub fn passage_snippet(passage: &str) -> Option<String> {
    let text = passage.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    Some(if text.chars().count() > PASSAGE_CHARS {
        let cut: String = text.chars().take(PASSAGE_CHARS).collect();
        format!("{cut}…")
    } else {
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The passages as text.
    fn cut(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        chunk_spans(text)
            .into_iter()
            .map(|s| passage(&chars, s))
            .collect()
    }

    #[test]
    fn short_lines_are_joined_up_to_the_limit() {
        let line = "字".repeat(250);
        let text = format!("{line}\n{line}\n{line}");
        // 250 + 1 + 250 = 501 fits; a third line would make 752.
        let spans = chunk_spans(&text);
        assert_eq!(spans, vec![(0, 501), (502, 250)]);
        let exact = format!("{}\n{}", "a".repeat(299), "b".repeat(300));
        assert_eq!(chunk_spans(&exact), vec![(0, 600)]);
        let over = format!("{}\n{}", "a".repeat(300), "b".repeat(300));
        assert_eq!(chunk_spans(&over), vec![(0, 300), (301, 300)]);
    }

    #[test]
    fn a_long_line_is_cut_into_pieces_of_its_own() {
        let text = format!(
            "{}\n{}\n{}",
            "短".repeat(30),
            "長".repeat(1_300),
            "尾".repeat(30)
        );
        assert_eq!(
            chunk_spans(&text),
            vec![(0, 30), (31, 600), (631, 600), (1231, 100), (1332, 30)]
        );
    }

    #[test]
    fn tiny_passages_are_dropped() {
        // Whitespace does not count: 19 letters among spaces and newlines are too few.
        let text = format!("{}\n\n{}", "a b c d e f g h i j", "k".repeat(700));
        assert_eq!(chunk_spans(&text), vec![(21, 600), (621, 100)]);
        assert!(chunk_spans("").is_empty());
        assert!(chunk_spans(&"x".repeat(19)).is_empty());
        assert_eq!(chunk_spans(&"x".repeat(20)), vec![(0, 20)]);
    }

    #[test]
    fn offsets_count_characters_not_bytes() {
        let first = "第一段是中文，內容夠長所以會留下來，還要再多寫幾個字。";
        let second = "Second paragraph with 中英 mixed words.";
        let text = format!("{first}\n{}\n{second}", "字".repeat(700));
        let spans = chunk_spans(&text);
        let head = first.chars().count();
        assert_eq!(spans[0], (0, head));
        assert_eq!(spans[1], (head + 1, 600));
        assert_eq!(spans[2], (head + 601, 100));
        let last = (head + 702, second.chars().count());
        assert_eq!(spans[3], last);
        // The offsets index the characters of the original text.
        assert_eq!(cut(&text)[3], second);
        assert_eq!(cut(&text)[0], first);
    }

    #[test]
    fn the_embedded_text_names_the_document_and_collapses_whitespace() {
        assert_eq!(
            embed_text(
                "115學測英文_試題",
                "學測英文",
                "第一題\n  Read  the\tpassage."
            ),
            "115學測英文_試題｜學測英文：第一題 Read the passage."
        );
        let long = "字".repeat(5_000);
        assert_eq!(embed_text("t", "c", &long).chars().count(), EMBED_CHARS);
    }

    #[test]
    fn the_hash_covers_title_category_and_text() {
        let base = content_hash("t", "c", "x", &[]);
        assert_eq!(base, content_hash("t", "c", "x", &[]));
        assert_eq!(base.len(), 64);
        for other in [
            content_hash("t2", "c", "x", &[]),
            content_hash("t", "c2", "x", &[]),
            content_hash("t", "c", "y", &[]),
            // The parts do not run together.
            content_hash("tc", "", "x", &[]),
        ] {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn the_hash_of_a_pdf_with_pictures_is_the_stored_one() {
        // A changed value would embed every such material again.
        let pictures = [PagePictures {
            page: 2,
            text: "照片：一座燈塔。".into(),
        }];
        assert_eq!(
            content_hash("港口", "其他", "Boats come home.", &pictures),
            "f55eb35be28d4f4c7d9b106be0f874e8b6f897631b19db618a9cba69374f52f4"
        );
    }

    fn hit(id: i64, similarity: f32) -> Similar {
        Similar {
            id,
            similarity,
            passage: String::new(),
        }
    }

    #[test]
    fn only_materials_near_the_best_one_join_when_keywords_find_little() {
        // 0.80, 0.79, ... : within 0.05 of the best are ids 1..=6, id 1 matches by keyword.
        let hits: Vec<Similar> = (1..=14).map(|i| hit(i, 0.81 - i as f32 * 0.01)).collect();
        let matched: HashSet<i64> = [1].into();
        let only = semantic_only(&hits, &matched, 1);
        assert_eq!(only.len(), SEMANTIC_ONLY_MAX);
        assert_eq!(only[0].id, 2);
        // The margin is relative to the best candidate, whatever its value.
        let low = [hit(5, 0.20), hit(6, 0.16), hit(7, 0.14)];
        let only = semantic_only(&low, &HashSet::new(), 0);
        assert_eq!(only.iter().map(|h| h.id).collect::<Vec<_>>(), vec![5, 6]);
        // Enough keyword matches: nobody joins.
        assert!(semantic_only(&hits, &matched, KEYWORD_ENOUGH).is_empty());
        assert!(semantic_only(&[], &matched, 0).is_empty());
    }

    #[test]
    fn a_passage_is_shortened_for_the_card() {
        assert_eq!(passage_snippet(" \n "), None);
        assert_eq!(passage_snippet("a  b\nc").as_deref(), Some("a b c"));
        let long = "字".repeat(300);
        let snippet = passage_snippet(&long).unwrap();
        assert_eq!(snippet.chars().count(), PASSAGE_CHARS + 1);
        assert!(snippet.ends_with('…'));
    }
}
