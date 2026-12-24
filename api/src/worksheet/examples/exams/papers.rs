//! Which platform materials are exam papers, and of which exam and year.

use std::collections::{HashMap, HashSet};

use sqlx::types::Json;
use sqlx::PgPool;

use super::index::{self, Document, Entry};
use super::units::{self, Unit};
use crate::lesson_text::Paragraph;
use crate::materials::exam_files::{self, Names, Role, EXAMS};
use crate::materials::ocr::SOURCE_OCR;

/// Raise when a paper is read or cut differently (here, units.rs, sentences.rs or the exam
/// rebuild they use), so that every paper is indexed again.
const INDEX_VERSION: i32 = 1;

/// A material as it is cut.
#[derive(Debug, sqlx::FromRow)]
pub struct Row {
    pub id: i64,
    pub title: String,
    pub filename: Option<String>,
    pub tags: Vec<String>,
    pub category: String,
    pub paragraphs: Json<Vec<Paragraph>>,
    pub text_source: String,
}

/// A paper ready to search.
#[derive(Debug, Clone)]
pub struct Paper {
    pub material_id: i64,
    /// 「114 統測」.
    pub label: String,
    pub year: u32,
    /// Read by OCR.
    pub ocr: bool,
    pub units: Vec<Unit>,
}

/// A paper as `row` has it. A material that is no paper, or has no year (every sentence must
/// say its year), has none.
fn paper(row: &Row) -> Option<Paper> {
    let names = Names {
        title: &row.title,
        filename: row.filename.as_deref(),
        tags: &row.tags,
        category: &row.category,
    };
    let facts = exam_files::facts(names, &row.paragraphs);
    // A 參考試卷 is not an exam that was sat: its sentences are not searched.
    let year = facts
        .year
        .filter(|_| facts.role == Role::Paper && !facts.sample)?;
    Some(Paper {
        material_id: row.id,
        label: format!("{year} {}", exam_files::category_exam(names)?.name()),
        year,
        ocr: row.text_source == SOURCE_OCR,
        units: units::units(&row.paragraphs),
    })
}

/// A copy read by OCR is left out when there is another copy of the same paper, as OCR loses
/// numbers and moves gaps.
pub fn without_ocr_copies(mut papers: Vec<Paper>) -> Vec<Paper> {
    let with_text: HashSet<String> = papers
        .iter()
        .filter(|p| !p.ocr)
        .map(|p| p.label.clone())
        .collect();
    papers.retain(|p| !p.ocr || !with_text.contains(&p.label));
    papers
}

/// The papers among `rows`, with their questions and sentences.
pub fn read(rows: Vec<Row>) -> Vec<Paper> {
    without_ocr_copies(rows.iter().filter_map(paper).collect())
}

// ---------------------------------------------------------------- the index

fn entry_of(unit: &Unit) -> Entry {
    let number = |n: u32| i32::try_from(n).ok();
    match unit {
        Unit::Question { text, no } => Entry {
            question: true,
            text: text.clone(),
            blank: false,
            first: no.and_then(number),
            last: None,
        },
        Unit::Sentence { text, blank, range } => Entry {
            question: false,
            text: text.clone(),
            blank: *blank,
            first: range.and_then(|r| number(r.0)),
            last: range.and_then(|r| number(r.1)),
        },
    }
}

fn unit_of(entry: Entry) -> Unit {
    let first = entry.first.and_then(|n| u32::try_from(n).ok());
    let last = entry.last.and_then(|n| u32::try_from(n).ok());
    if entry.question {
        Unit::Question {
            text: entry.text,
            no: first,
        }
    } else {
        Unit::Sentence {
            text: entry.text,
            blank: entry.blank,
            range: first.zip(last),
        }
    }
}

/// The platform materials whose index is not of their present text, meta or cutting rules: with
/// the fingerprint to store, or `None` for one that no longer belongs. Computed in the database,
/// so that nothing is read when nothing changed.
async fn stale(db: &PgPool, version: i32) -> sqlx::Result<Vec<(i64, Option<String>)>> {
    let categories: Vec<&str> = EXAMS.iter().map(|(c, _)| *c).collect();
    sqlx::query_as(
        "WITH now AS (
             SELECT id, md5(concat_ws(E'\\x1f', $2::int::text, title, coalesce(filename, ''),
                        tags::text, category, text_source, text_status, scope, purpose,
                        md5(paragraphs::text))) AS fingerprint
               FROM materials
              WHERE scope = 'platform' AND purpose = 'material' AND text_status = 'ready'
                AND category = ANY($1))
         SELECT coalesce(now.id, p.material_id), now.fingerprint
           FROM now FULL JOIN exam_papers p ON p.material_id = now.id
          WHERE now.fingerprint IS DISTINCT FROM p.fingerprint",
    )
    .bind(categories)
    .bind(version)
    .fetch_all(db)
    .await
}

/// Cuts one material again and stores it.
async fn index_one(db: &PgPool, id: i64, fingerprint: Option<String>) -> anyhow::Result<()> {
    let Some(fingerprint) = fingerprint else {
        index::replace(db, id, None).await?;
        return Ok(());
    };
    let row: Option<Row> = sqlx::query_as(
        "SELECT id, title, filename, tags, category, paragraphs, text_source FROM materials
          WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let document = tokio::task::spawn_blocking(move || {
        let paper = paper(&row);
        Document {
            label: paper.as_ref().map(|p| p.label.clone()),
            year: paper.as_ref().and_then(|p| i32::try_from(p.year).ok()),
            ocr: row.text_source == SOURCE_OCR,
            fingerprint,
            entries: paper.map_or_else(Vec::new, |p| p.units.iter().map(entry_of).collect()),
        }
    })
    .await?;
    index::replace(db, id, Some(&document)).await?;
    Ok(())
}

/// [`sync`] as the rules of `version` cut.
pub async fn sync_as(db: &PgPool, version: i32) -> sqlx::Result<()> {
    for (id, fingerprint) in stale(db, version).await? {
        // One that fails is tried again the next time.
        if let Err(e) = index_one(db, id, fingerprint).await {
            tracing::warn!(material_id = id, error = %e, "could not index an exam paper");
        }
    }
    Ok(())
}

/// Brings the index up to the platform's materials. With nothing changed it is one cheap query.
pub async fn sync(db: &PgPool) -> sqlx::Result<()> {
    sync_as(db, INDEX_VERSION).await
}

#[derive(sqlx::FromRow)]
struct Indexed {
    material_id: i64,
    label: String,
    year: i32,
    ocr: bool,
    words: Vec<String>,
}

/// The indexed papers (`ids`: only these), each without its entries, with its words.
pub async fn shelf(db: &PgPool, ids: Option<&[i64]>) -> sqlx::Result<Vec<(Paper, Vec<String>)>> {
    let rows: Vec<Indexed> = sqlx::query_as(
        "SELECT material_id, label, year, ocr, words FROM exam_papers
          WHERE label IS NOT NULL AND ($1::bigint[] IS NULL OR material_id = ANY($1))
          ORDER BY material_id",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let paper = Paper {
                material_id: r.material_id,
                label: r.label,
                year: u32::try_from(r.year).unwrap_or_default(),
                ocr: r.ocr,
                units: Vec::new(),
            };
            (paper, r.words)
        })
        .collect())
}

/// `papers` with `entries` as what is searched in them, each paper's in order.
pub fn filled(papers: &[Paper], entries: Vec<(i64, Entry)>) -> Vec<Paper> {
    let mut out = papers.to_vec();
    let at: HashMap<i64, usize> = out
        .iter()
        .enumerate()
        .map(|(i, p)| (p.material_id, i))
        .collect();
    for (id, entry) in entries {
        if let Some(&i) = at.get(&id) {
            out[i].units.push(unit_of(entry));
        }
    }
    out
}
