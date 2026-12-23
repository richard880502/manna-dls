//! Which platform materials are exam papers, and of which exam and year.

use std::sync::LazyLock;

use regex::Regex;
use sqlx::types::Json;
use sqlx::PgPool;

use super::units::{self, Unit};
use crate::lesson_text::Paragraph;
use crate::materials::exam;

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
/// How far into the text 「114 學年度」 is looked for.
const YEAR_WITHIN: usize = 1_500;

static SCHOOL_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{2,3})\s*學\s*年\s*度").unwrap());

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
    /// Read by OCR: a text-layer copy of the same paper is preferred.
    pub ocr: bool,
    pub units: Vec<Unit>,
}

/// The platform materials that could be papers (`ids`: only these).
pub async fn rows(db: &PgPool, ids: Option<&[i64]>) -> sqlx::Result<Vec<Row>> {
    let categories: Vec<&str> = EXAMS.iter().map(|(c, _)| *c).collect();
    sqlx::query_as(
        "SELECT id, title, filename, tags, category, paragraphs, text_source FROM materials
          WHERE scope = 'platform' AND purpose = 'material' AND text_status = 'ready'
            AND category = ANY($1) AND ($2::bigint[] IS NULL OR id = ANY($2))
          ORDER BY id",
    )
    .bind(categories)
    .bind(ids)
    .fetch_all(db)
    .await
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

/// The papers among `rows`, with their questions and passages. A paper without a year is left
/// out: every sentence must say its year.
pub fn read(rows: Vec<Row>) -> Vec<Paper> {
    rows.into_iter()
        .filter(is_paper)
        .filter_map(|row| {
            let year = year_of(&row)?;
            let (_, exam) = EXAMS.iter().find(|(c, _)| *c == row.category)?;
            Some(Paper {
                material_id: row.id,
                label: format!("{year} {exam}"),
                year,
                ocr: row.text_source == "ocr",
                units: units::units(&row.paragraphs),
            })
        })
        .collect()
}
