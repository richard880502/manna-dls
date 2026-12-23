//! Sentences stored with their words, so a search reads only those that can match. Nothing here
//! knows what an exam is: which materials are indexed, how they are cut and what is printed
//! are the caller's ([`super::papers`]).

use std::collections::BTreeSet;

use sqlx::{PgPool, Postgres, QueryBuilder};

use crate::worksheet::checks::pattern_words::word_spans;
use crate::worksheet::checks::sheet_text::tokens;

/// The advisory lock under which one material is rewritten ("exam").
const LOCK: i32 = 0x6578_616d;

/// One sentence or question of a material, in reading order.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Entry {
    pub question: bool,
    pub text: String,
    pub blank: bool,
    pub first: Option<i32>,
    pub last: Option<i32>,
}

/// What is kept of a material besides its entries. No `label`: nothing of it is searched.
#[derive(Debug, Clone)]
pub struct Document {
    pub label: Option<String>,
    pub year: Option<i32>,
    pub ocr: bool,
    pub fingerprint: String,
    pub entries: Vec<Entry>,
}

/// The words of `text` as they are looked up: every way matching cuts it.
fn words(text: &str) -> BTreeSet<String> {
    tokens(text)
        .into_iter()
        .chain(word_spans(text))
        .map(|(_, _, word)| word.to_lowercase().replace('’', "'"))
        .collect()
}

/// Puts `document` in the place of what was stored of the material, `None` removing it: one
/// transaction, one writer at a time.
pub async fn replace(db: &PgPool, id: i64, document: Option<&Document>) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1, $2)")
        .bind(LOCK)
        .bind(id as i32)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM exam_papers WHERE material_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if let Some(d) = document {
        let of_entries: Vec<BTreeSet<String>> = d.entries.iter().map(|e| words(&e.text)).collect();
        let all: BTreeSet<&String> = of_entries.iter().flatten().collect();
        sqlx::query(
            "INSERT INTO exam_papers (material_id, label, year, ocr, words, fingerprint)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(&d.label)
        .bind(d.year)
        .bind(d.ocr)
        .bind(all.into_iter().collect::<Vec<_>>())
        .bind(&d.fingerprint)
        .execute(&mut *tx)
        .await?;
        // A text[] per row cannot come out of UNNEST: each row's words go as one string.
        let joined: Vec<String> = of_entries
            .into_iter()
            .map(|w| w.into_iter().collect::<Vec<_>>().join(" "))
            .collect();
        sqlx::query(
            "INSERT INTO exam_entries (material_id, seq, question, text, blank, first, last, words)
             SELECT $1, t.seq, t.question, t.text, t.blank, t.first, t.last,
                    string_to_array(t.words, ' ')
               FROM UNNEST($2::int[], $3::bool[], $4::text[], $5::bool[], $6::int[], $7::int[],
                           $8::text[]) AS t(seq, question, text, blank, first, last, words)",
        )
        .bind(id)
        .bind((0..d.entries.len() as i32).collect::<Vec<_>>())
        .bind(d.entries.iter().map(|e| e.question).collect::<Vec<_>>())
        .bind(
            d.entries
                .iter()
                .map(|e| e.text.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(d.entries.iter().map(|e| e.blank).collect::<Vec<_>>())
        .bind(d.entries.iter().map(|e| e.first).collect::<Vec<_>>())
        .bind(d.entries.iter().map(|e| e.last).collect::<Vec<_>>())
        .bind(joined)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

#[derive(sqlx::FromRow)]
struct Stored {
    material_id: i64,
    #[sqlx(flatten)]
    entry: Entry,
}

const COLUMNS: &str = "SELECT material_id, question, text, blank, first, last FROM exam_entries
      WHERE material_id = ANY(";

async fn fetch(
    db: &PgPool,
    mut query: QueryBuilder<'_, Postgres>,
) -> sqlx::Result<Vec<(i64, Entry)>> {
    query.push(" ORDER BY material_id, seq");
    let rows: Vec<Stored> = query.build_query_as().fetch_all(db).await?;
    Ok(rows.into_iter().map(|r| (r.material_id, r.entry)).collect())
}

/// Every entry of the materials `ids`, in order.
pub async fn entries(db: &PgPool, ids: &[i64]) -> sqlx::Result<Vec<(i64, Entry)>> {
    let mut query = QueryBuilder::new(COLUMNS);
    query.push_bind(ids.to_vec()).push(")");
    fetch(db, query).await
}

/// The entries of `ids` that could match a query, in order: those with a word of every set of
/// `wanted`.
pub async fn candidates(
    db: &PgPool,
    ids: &[i64],
    wanted: Vec<Vec<String>>,
) -> sqlx::Result<Vec<(i64, Entry)>> {
    if wanted.iter().any(Vec::is_empty) {
        return Ok(Vec::new());
    }
    let mut query = QueryBuilder::new(COLUMNS);
    query.push_bind(ids.to_vec()).push(")");
    for set in wanted {
        query.push(" AND words && ").push_bind(set);
    }
    fetch(db, query).await
}
