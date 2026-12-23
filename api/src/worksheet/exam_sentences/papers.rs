//! Which platform materials are exam papers, and of which exam and year.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use sqlx::types::Json;
use sqlx::PgPool;

use super::index::{self, Document, Entry};
use super::units::{self, Unit};
use crate::lesson_text::Paragraph;
use crate::materials::exam;
use crate::materials::ocr::SOURCE_OCR;

/// The categories of the two exams, with the name printed.
const EXAMS: [(&str, &str); 2] = [("學測英文", "學測"), ("統測英文", "統測")];
/// A title, filename or tag with one of these is about an exam, not the paper itself.
const NOT_PAPERS: [&str; 16] = [
    "答案",
    "解析",
    "詳解",
    "指引",
    "特色",
    "說明",
    "詞彙",
    "答題卷",
    "答案卷",
    "評分",
    "級分",
    "統計",
    "參考試卷",
    "研討",
    "意見",
    "反映",
];
const PAPER_WORDS: [&str; 2] = ["試題", "試卷"];
/// Raise when a paper is read or cut differently (here, units.rs, sentences.rs or the exam
/// rebuild they use), so that every paper is indexed again.
const INDEX_VERSION: i32 = 1;
/// How far into the text 「114 學年度」 is looked for.
const YEAR_WITHIN: usize = 1_500;

static SCHOOL_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{2,3})\s*學\s*年\s*度").unwrap());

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

fn year_in(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|run| (2..=3).contains(&run.len()))
        .filter_map(|run| run.parse().ok())
        .find(|y| (80..=199).contains(y))
}

/// The 民國 year of a paper: from its title, filename, tags, then its first page.
fn year_of(row: &Row) -> Option<u32> {
    let filename = row.filename.as_deref().unwrap_or_default();
    year_in(&row.title)
        .or_else(|| year_in(filename))
        .or_else(|| row.tags.iter().find_map(|t| year_in(t)))
        .or_else(|| {
            let mut head = String::new();
            for p in row.paragraphs.iter() {
                head.push_str(&p.text);
                head.push('\n');
                if head.len() > YEAR_WITHIN * 4 {
                    break;
                }
            }
            let head: String = head.chars().take(YEAR_WITHIN).collect();
            SCHOOL_YEAR
                .captures_iter(&head)
                .filter_map(|c| c[1].parse().ok())
                .find(|y| (80..=199).contains(y))
        })
}

fn is_paper(row: &Row) -> bool {
    let names: Vec<&str> = [row.title.as_str()]
        .into_iter()
        .chain(row.filename.as_deref())
        .chain(row.tags.iter().map(String::as_str))
        .collect();
    let has = |words: &[&str]| names.iter().any(|n| words.iter().any(|w| n.contains(w)));
    if has(&NOT_PAPERS) {
        return false;
    }
    has(&PAPER_WORDS) || {
        let lines: Vec<String> = row
            .paragraphs
            .iter()
            .flat_map(|p| p.text.lines())
            .map(exam::normalize_line)
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        exam::looks_like_exam(&lines)
    }
}

/// The exam and year printed with a paper's sentences: 「114 統測」. 統測 has a second English
/// paper, for 外語群.
fn label_of(row: &Row, year: u32) -> Option<String> {
    let (_, exam) = EXAMS.iter().find(|(c, _)| *c == row.category)?;
    let group = *exam == "統測"
        && [row.title.as_str()]
            .into_iter()
            .chain(row.filename.as_deref())
            .chain(row.tags.iter().map(String::as_str))
            .any(|n| n.contains("外語群"));
    Some(format!(
        "{year} {exam}{}",
        if group { "外語群" } else { "" }
    ))
}

/// A paper as `row` has it. A material that is no paper, or has no year (every sentence must
/// say its year), has none.
fn paper(row: &Row) -> Option<Paper> {
    let year = year_of(row).filter(|_| is_paper(row))?;
    Some(Paper {
        material_id: row.id,
        label: label_of(row, year)?,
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
