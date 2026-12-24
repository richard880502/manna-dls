//! Exam files among the platform's materials (#676): which are papers (試卷), which are files
//! about an exam (評分原則, 考試說明, 答案, ...), and which of those belong to which paper. The
//! naming rules here are the only ones: the sentence search
//! (`worksheet::examples::exams::papers`) reads them too.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use sqlx::types::Json;
use sqlx::{PgExecutor, PgPool};

use super::catalog::{PURPOSE_MATERIAL, SCOPE_PLATFORM};
use super::exam;
use crate::lesson_text::Paragraph;

/// The categories of the two exams, with the name printed.
pub const EXAMS: [(&str, &str); 2] = [("學測英文", "學測"), ("統測英文", "統測")];
/// A title, filename or tag with this is about the sample paper (參考試卷) of an exam.
const SAMPLE_WORD: &str = "參考試卷";
/// A title, filename or tag with one of these is about an exam, not the paper itself.
const NOT_PAPERS: [&str; 15] = [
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
    "研討",
    "意見",
    "反映",
];
const PAPER_WORDS: [&str; 2] = ["試題", "試卷"];
/// Files in these categories show sample questions, so their text never makes them papers.
const NOT_BY_TEXT: [&str; 3] = ["課綱", "詞彙表", "考試說明"];
/// How far into the text 「114 學年度」 is looked for.
const YEAR_WITHIN: usize = 1_500;
/// Raise when a file is read differently here, so that every file is read again.
const RULES_VERSION: i32 = 2;
/// The advisory lock that lets one request rebuild at a time.
const SYNC_LOCK: i64 = 0x4558_414D_0676;

static SCHOOL_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{2,3})\s*學\s*年\s*度").unwrap());

/// What a material is called: its title, filename, tags and category.
#[derive(Debug, Clone, Copy)]
pub struct Names<'a> {
    pub title: &'a str,
    pub filename: Option<&'a str>,
    pub tags: &'a [String],
    pub category: &'a str,
}

impl<'a> Names<'a> {
    /// Title, filename and tags: the category says which exam, never what the file is.
    fn all(self) -> impl Iterator<Item = &'a str> {
        std::iter::once(self.title)
            .chain(self.filename)
            .chain(self.tags.iter().map(String::as_str))
    }

    fn has(self, words: &[&str]) -> bool {
        self.all().any(|n| words.iter().any(|w| n.contains(w)))
    }
}

/// 統測 has a second English paper, for 外語群.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exam {
    Gsat,
    Tvet,
    TvetForeign,
}

impl Exam {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gsat => "學測",
            Self::Tvet => "統測",
            Self::TvetForeign => "統測外語群",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        [Self::Gsat, Self::Tvet, Self::TvetForeign]
            .into_iter()
            .find(|e| e.name() == name)
    }

    fn of(printed: &str, names: Names) -> Self {
        match printed {
            "學測" => Self::Gsat,
            _ if names.has(&["外語群"]) => Self::TvetForeign,
            _ => Self::Tvet,
        }
    }
}

/// The exam of a material filed in one of the two exam categories.
pub fn category_exam(names: Names) -> Option<Exam> {
    let (_, printed) = EXAMS.iter().find(|(c, _)| *c == names.category)?;
    Some(Exam::of(printed, names))
}

/// [`category_exam`], or for a file elsewhere (考試說明) the exam its names say.
fn exam_of(names: Names) -> Option<Exam> {
    category_exam(names).or_else(|| {
        let (_, printed) = EXAMS.iter().find(|(_, p)| names.has(&[*p]))?;
        Some(Exam::of(printed, names))
    })
}

fn year_in(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|run| (2..=3).contains(&run.len()))
        .filter_map(|run| run.parse().ok())
        .find(|y| (80..=199).contains(y))
}

/// The 民國 year of a file: from its title, filename, tags, then its first page.
fn year_of(names: Names, paragraphs: &[Paragraph]) -> Option<u32> {
    names.all().find_map(year_in).or_else(|| {
        let mut head = String::new();
        for p in paragraphs {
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

/// Whether the file is a paper, a 參考試卷 included. The text decides only when neither the names
/// nor the category say.
fn is_paper(names: Names, paragraphs: &[Paragraph]) -> bool {
    if names.has(&NOT_PAPERS) {
        return false;
    }
    if names.has(&PAPER_WORDS) || names.has(&[SAMPLE_WORD]) {
        return true;
    }
    !NOT_BY_TEXT.contains(&names.category) && {
        let lines: Vec<String> = paragraphs
            .iter()
            .flat_map(|p| p.text.lines())
            .map(exam::normalize_line)
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        exam::looks_like_exam(&lines)
    }
}

/// What a file about an exam is, in the order they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Scoring,
    Guide,
    Features,
    Answers,
    Analysis,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Scoring,
        Self::Guide,
        Self::Features,
        Self::Answers,
        Self::Analysis,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scoring => "scoring",
            Self::Guide => "guide",
            Self::Features => "features",
            Self::Answers => "answers",
            Self::Analysis => "analysis",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// The kinds a file's names say, each with the label it is shown under. A file may be two
/// (「參考答案及評分原則」).
fn reference_kinds(names: Names) -> Vec<(Kind, &'static str)> {
    let mut kinds = Vec::new();
    if names.has(&["評分"]) {
        kinds.push((Kind::Scoring, "評分原則"));
    }
    if let Some((_, label)) = [
        ("考試說明", "考試說明"),
        ("學習指引", "學習指引"),
        ("說明", "說明"),
    ]
    .into_iter()
    .find(|(word, _)| names.has(&[*word]))
    {
        kinds.push((Kind::Guide, label));
    }
    if names.has(&["特色"]) {
        kinds.push((Kind::Features, "試題特色"));
    }
    if names.has(&["答案"]) {
        kinds.push((Kind::Answers, "答案"));
    }
    if names.has(&["解析", "詳解"]) {
        kinds.push((Kind::Analysis, "解析"));
    }
    kinds
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    Paper,
    /// 答題卷: of no use to anyone preparing a lesson.
    AnswerSheet,
    References(Vec<(Kind, &'static str)>),
    Other,
}

/// What the names (and, where they say nothing, the text) tell about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub exam: Option<Exam>,
    /// 民國.
    pub year: Option<u32>,
    /// Is, or is about, a 參考試卷.
    pub sample: bool,
    /// 「起適用」: holds from its year on.
    pub since: bool,
    pub role: Role,
}

pub fn facts(names: Names, paragraphs: &[Paragraph]) -> Facts {
    let role = if names.has(&["答題卷", "答案卷"]) {
        Role::AnswerSheet
    } else {
        let kinds = reference_kinds(names);
        if !kinds.is_empty() {
            Role::References(kinds)
        } else if is_paper(names, paragraphs) {
            Role::Paper
        } else {
            Role::Other
        }
    };
    Facts {
        exam: exam_of(names),
        year: year_of(names, paragraphs),
        sample: names.has(&[SAMPLE_WORD]),
        since: names.has(&["起適用"]),
        role,
    }
}

// ---------------------------------------------------------------- links

/// `reference` belongs to `paper` as a `kind`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub paper: i64,
    pub reference: i64,
    pub kind: Kind,
    pub label: &'static str,
}

/// Which file about an exam belongs to which paper (the same exam always):
///
/// * one of a 參考試卷 belongs to that year's 參考試卷 only;
/// * another 「起適用」 one (考試說明) to every paper from its year on, until the next such file of
///   the same kind;
/// * any other to the papers of its year that are no 參考試卷.
pub fn links(files: &[(i64, Facts)]) -> Vec<Link> {
    let references: Vec<(i64, &Facts, Kind, &'static str)> = files
        .iter()
        .filter_map(|(id, f)| match &f.role {
            Role::References(kinds) => Some(kinds.iter().map(move |(k, l)| (*id, f, *k, *l))),
            _ => None,
        })
        .flatten()
        .collect();
    let lasting = |f: &Facts| f.since && !f.sample;
    let mut out = Vec::new();
    for (paper, p) in files.iter().filter(|(_, f)| f.role == Role::Paper) {
        let (Some(exam), Some(year)) = (p.exam, p.year) else {
            continue;
        };
        for &(reference, r, kind, label) in &references {
            let Some(of) = r.year.filter(|_| r.exam == Some(exam)) else {
                continue;
            };
            let belongs = if r.sample {
                p.sample && of == year
            } else if r.since {
                of <= year
                    && !references.iter().any(|&(_, next, k, _)| {
                        k == kind
                            && lasting(next)
                            && next.exam == Some(exam)
                            && next.year.is_some_and(|y| y > of && y <= year)
                    })
            } else {
                !p.sample && of == year
            };
            if belongs {
                out.push(Link {
                    paper: *paper,
                    reference,
                    kind,
                    label,
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------- the tables

/// The platform materials whose row is not of their present names and text, with the
/// fingerprint to store, or `None` for one that is gone. Computed in the database, so that
/// nothing is read when nothing changed; the text is told apart by its revision and length.
async fn stale(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<(i64, Option<String>)>> {
    sqlx::query_as(
        "WITH now AS (
             SELECT id, md5(concat_ws(E'\\x1f', $1::int::text, title, coalesce(filename, ''),
                        tags::text, category, text_status, text_source, revision::text,
                        coalesce(word_count, -1)::text)) AS fingerprint
               FROM materials WHERE scope = $2 AND purpose = $3)
         SELECT coalesce(now.id, f.material_id), now.fingerprint
           FROM now FULL JOIN exam_files f ON f.material_id = now.id
          WHERE now.fingerprint IS DISTINCT FROM f.fingerprint",
    )
    .bind(RULES_VERSION)
    .bind(SCOPE_PLATFORM)
    .bind(PURPOSE_MATERIAL)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
struct Source {
    id: i64,
    title: String,
    filename: Option<String>,
    tags: Vec<String>,
    category: String,
    paragraphs: Json<Vec<Paragraph>>,
}

#[derive(sqlx::FromRow)]
struct Stored {
    material_id: i64,
    paper: bool,
    exam: Option<String>,
    year: Option<i32>,
    sample: bool,
    since: bool,
    kinds: Vec<String>,
    labels: Vec<String>,
}

/// The labels are a closed set, so a stored one is found among them again.
fn known_label(label: &str) -> Option<&'static str> {
    [
        "評分原則",
        "考試說明",
        "學習指引",
        "說明",
        "試題特色",
        "答案",
        "解析",
    ]
    .into_iter()
    .find(|l| *l == label)
}

impl Stored {
    fn facts(self) -> (i64, Facts) {
        let kinds: Vec<(Kind, &'static str)> = self
            .kinds
            .iter()
            .zip(&self.labels)
            .filter_map(|(k, l)| Some((Kind::parse(k)?, known_label(l)?)))
            .collect();
        let role = if self.paper {
            Role::Paper
        } else if kinds.is_empty() {
            Role::Other
        } else {
            Role::References(kinds)
        };
        let facts = Facts {
            exam: self.exam.as_deref().and_then(Exam::parse),
            year: self.year.and_then(|y| u32::try_from(y).ok()),
            sample: self.sample,
            since: self.since,
            role,
        };
        (self.material_id, facts)
    }
}

/// Brings `exam_files` and `exam_references` up to the platform's materials. With nothing changed
/// it is one cheap query.
pub async fn sync(db: &PgPool) -> anyhow::Result<()> {
    if stale(db).await?.is_empty() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SYNC_LOCK)
        .execute(&mut *tx)
        .await?;
    // Another request may have done the work while this one waited.
    let changed = stale(&mut *tx).await?;
    if changed.is_empty() {
        return Ok(());
    }
    let gone: Vec<i64> = changed
        .iter()
        .filter(|(_, f)| f.is_none())
        .map(|(id, _)| *id)
        .collect();
    sqlx::query("DELETE FROM exam_files WHERE material_id = ANY($1)")
        .bind(&gone)
        .execute(&mut *tx)
        .await?;
    let ids: Vec<i64> = changed
        .iter()
        .filter(|(_, f)| f.is_some())
        .map(|(id, _)| *id)
        .collect();
    let sources: Vec<Source> = sqlx::query_as(
        "SELECT id, title, filename, tags, category, paragraphs FROM materials WHERE id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;
    let read: Vec<(i64, Facts)> = tokio::task::spawn_blocking(move || {
        sources
            .iter()
            .map(|s| {
                let names = Names {
                    title: &s.title,
                    filename: s.filename.as_deref(),
                    tags: &s.tags,
                    category: &s.category,
                };
                (s.id, facts(names, &s.paragraphs))
            })
            .collect()
    })
    .await?;
    for (id, facts) in read {
        let Some((_, Some(fingerprint))) = changed.iter().find(|(c, _)| *c == id) else {
            continue;
        };
        let (kinds, labels): (Vec<&str>, Vec<&str>) = match &facts.role {
            Role::References(kinds) => kinds.iter().map(|(k, l)| (k.as_str(), *l)).unzip(),
            _ => Default::default(),
        };
        sqlx::query(
            "INSERT INTO exam_files
                (material_id, paper, fingerprint, exam, year, sample, since, kinds, labels)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (material_id) DO UPDATE SET
                paper = excluded.paper, fingerprint = excluded.fingerprint, exam = excluded.exam,
                year = excluded.year, sample = excluded.sample, since = excluded.since,
                kinds = excluded.kinds, labels = excluded.labels",
        )
        .bind(id)
        .bind(facts.role == Role::Paper)
        .bind(fingerprint)
        .bind(facts.exam.map(Exam::name))
        .bind(facts.year.and_then(|y| i32::try_from(y).ok()))
        .bind(facts.sample)
        .bind(facts.since)
        .bind(&kinds)
        .bind(&labels)
        .execute(&mut *tx)
        .await?;
    }

    let stored: Vec<Stored> = sqlx::query_as(
        "SELECT material_id, paper, exam, year, sample, since, kinds, labels FROM exam_files
          ORDER BY material_id",
    )
    .fetch_all(&mut *tx)
    .await?;
    let files: Vec<(i64, Facts)> = stored.into_iter().map(Stored::facts).collect();
    let links = links(&files);
    sqlx::query("DELETE FROM exam_references")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO exam_references (paper_id, reference_id, kind, label)
         SELECT * FROM UNNEST($1::bigint[], $2::bigint[], $3::text[], $4::text[])
         ON CONFLICT DO NOTHING",
    )
    .bind(links.iter().map(|l| l.paper).collect::<Vec<_>>())
    .bind(links.iter().map(|l| l.reference).collect::<Vec<_>>())
    .bind(links.iter().map(|l| l.kind.as_str()).collect::<Vec<_>>())
    .bind(links.iter().map(|l| l.label).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------- answers

/// A file about the exam of a paper, which the teacher can open beside it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExamReference {
    pub kind: String,
    pub label: String,
    pub id: i64,
    pub title: String,
}

/// What the design screens show of a platform exam paper (docs/API.md「知識庫」).
#[derive(Debug, Clone, Serialize)]
pub struct MaterialExam {
    /// The 大題 used; `None` when what is used is not one.
    pub section: Option<String>,
    pub references: Vec<ExamReference>,
}

/// The references of `material_id` when it is a platform exam paper, otherwise `None`. A
/// material of a teacher's own costs one look at its row.
pub async fn references_of(
    db: &PgPool,
    material_id: i64,
) -> anyhow::Result<Option<Vec<ExamReference>>> {
    let platform: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM materials WHERE id = $1 AND scope = $2 AND purpose = $3)",
    )
    .bind(material_id)
    .bind(SCOPE_PLATFORM)
    .bind(PURPOSE_MATERIAL)
    .fetch_one(db)
    .await?;
    if !platform {
        return Ok(None);
    }
    sync(db).await?;
    let paper: Option<bool> =
        sqlx::query_scalar("SELECT paper FROM exam_files WHERE material_id = $1")
            .bind(material_id)
            .fetch_optional(db)
            .await?;
    if paper != Some(true) {
        return Ok(None);
    }
    // The PDF and the Word copy of one file are listed once, the PDF for its pages.
    let references = sqlx::query_as(
        "SELECT kind, label, id, title FROM (
             SELECT DISTINCT ON (r.kind, m.title) r.kind, r.label, m.id, m.title
               FROM exam_references r JOIN materials m ON m.id = r.reference_id
              WHERE r.paper_id = $1
              ORDER BY r.kind, m.title, (m.ext = 'pdf') DESC NULLS LAST, m.id) one
          ORDER BY array_position(ARRAY['scoring', 'guide', 'features', 'answers', 'analysis'],
                                  kind), title, id",
    )
    .bind(material_id)
    .fetch_all(db)
    .await?;
    Ok(Some(references))
}

/// `material_exam` of something made from `material_id`, using the 大題 `section`.
pub async fn of_material(
    db: &PgPool,
    material_id: Option<i64>,
    section: Option<String>,
) -> anyhow::Result<Option<MaterialExam>> {
    let Some(id) = material_id else {
        return Ok(None);
    };
    Ok(references_of(db, id).await?.map(|references| MaterialExam {
        section,
        references,
    }))
}

/// [`of_material`] for something that keeps the chosen paragraph ids rather than the 大題 (a
/// 備課對話): the 大題 is read from the material as it is now.
pub async fn of_selection(
    db: &PgPool,
    material_id: Option<i64>,
    selected: &[String],
) -> anyhow::Result<Option<MaterialExam>> {
    let mut exam = of_material(db, material_id, None).await?;
    if let (Some(exam), Some(id), false) = (&mut exam, material_id, selected.is_empty()) {
        let paragraphs: Option<Json<Vec<Paragraph>>> =
            sqlx::query_scalar("SELECT paragraphs FROM materials WHERE id = $1")
                .bind(id)
                .fetch_optional(db)
                .await?;
        exam.section = paragraphs.and_then(|p| exam::section_label(&p, selected));
    }
    Ok(exam)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(title: &str, category: &str, tags: &[&str]) -> Facts {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        let names = Names {
            title,
            filename: None,
            tags: &tags,
            category,
        };
        facts(names, &[])
    }

    const GSAT: &str = "學測英文";
    const TVET: &str = "統測英文";
    const GUIDE: &str = "考試說明";

    /// The titles of the live site.
    #[test]
    fn the_platform_files_are_told_apart() {
        use Exam::{Gsat, Tvet, TvetForeign};
        use Kind::{Analysis, Answers, Features, Guide, Scoring};
        let paper = Role::Paper;
        let about = |kinds: &[(Kind, &'static str)]| Role::References(kinds.to_vec());
        type Case = (
            &'static str,
            &'static str,
            &'static [&'static str],
            Option<Exam>,
            u32,
            Role,
        );
        let cases: Vec<Case> = vec![
            (
                "115學測英文_試題",
                GSAT,
                &[],
                Some(Gsat),
                115,
                paper.clone(),
            ),
            (
                "115統測_英文_試題",
                TVET,
                &[],
                Some(Tvet),
                115,
                paper.clone(),
            ),
            (
                "115統測_外語群英語類專二_試題",
                TVET,
                &[],
                Some(TvetForeign),
                115,
                paper.clone(),
            ),
            (
                "115起適用_學測英文參考試卷",
                GUIDE,
                &[],
                Some(Gsat),
                115,
                paper.clone(),
            ),
            (
                "111起適用_學測英文參考試卷",
                GSAT,
                &[],
                Some(Gsat),
                111,
                paper.clone(),
            ),
            (
                "115學測英文_答題卷",
                GSAT,
                &[],
                Some(Gsat),
                115,
                Role::AnswerSheet,
            ),
            (
                "115學測英文_答案",
                GSAT,
                &[],
                Some(Gsat),
                115,
                about(&[(Answers, "答案")]),
            ),
            (
                "115學測英文_非選評分原則",
                GSAT,
                &[],
                Some(Gsat),
                115,
                about(&[(Scoring, "評分原則")]),
            ),
            (
                "115統測_英文_標準答案",
                TVET,
                &[],
                Some(Tvet),
                115,
                about(&[(Answers, "答案")]),
            ),
            (
                "115統測_英文_試題特色",
                TVET,
                &["115", "試題"],
                Some(Tvet),
                115,
                about(&[(Features, "試題特色")]),
            ),
            (
                "115統測_英文_學習指引",
                TVET,
                &[],
                Some(Tvet),
                115,
                about(&[(Guide, "學習指引")]),
            ),
            (
                "115統測_外語群英語類專二_標準答案",
                TVET,
                &[],
                Some(TvetForeign),
                115,
                about(&[(Answers, "答案")]),
            ),
            (
                "115統測_外語群英語類專二_試題特色",
                TVET,
                &["試題"],
                Some(TvetForeign),
                115,
                about(&[(Features, "試題特色")]),
            ),
            (
                "115統測_外語群英語類專二_學習指引",
                TVET,
                &[],
                Some(TvetForeign),
                115,
                about(&[(Guide, "學習指引")]),
            ),
            (
                "115學年度起適用_學測英文考科考試說明",
                GUIDE,
                &[],
                Some(Gsat),
                115,
                about(&[(Guide, "考試說明")]),
            ),
            (
                "111學年度起適用_學測英文考科考試說明",
                GUIDE,
                &[],
                Some(Gsat),
                111,
                about(&[(Guide, "考試說明")]),
            ),
            (
                "115起適用_學測英文參考試卷_參考答案及評分原則",
                GUIDE,
                &[],
                Some(Gsat),
                115,
                about(&[(Scoring, "評分原則"), (Answers, "答案")]),
            ),
            (
                "115起適用_學測英文參考試卷_解析",
                GUIDE,
                &[],
                Some(Gsat),
                115,
                about(&[(Analysis, "解析")]),
            ),
            (
                "115起適用_學測英文參考試卷_說明",
                GUIDE,
                &[],
                Some(Gsat),
                115,
                about(&[(Guide, "說明")]),
            ),
            (
                "111起適用_學測英文參考試卷_參考答案",
                GUIDE,
                &[],
                Some(Gsat),
                111,
                about(&[(Answers, "答案")]),
            ),
            (
                "111起適用_學測英文參考試卷_試題解析",
                GUIDE,
                &["試題"],
                Some(Gsat),
                111,
                about(&[(Analysis, "解析")]),
            ),
            (
                "111起適用_學測英文參考試卷_說明",
                GUIDE,
                &[],
                Some(Gsat),
                111,
                about(&[(Guide, "說明")]),
            ),
            (
                "技術型高中_外語群課程綱要_110年8月版",
                "課綱",
                &[],
                None,
                110,
                Role::Other,
            ),
            (
                "高中英文參考詞彙表(111學年度起適用)",
                "詞彙表",
                &[],
                None,
                111,
                Role::Other,
            ),
            (
                "十二年國教英語文課綱_107年版",
                "課綱",
                &[],
                None,
                107,
                Role::Other,
            ),
        ];
        for (title, category, tags, exam, year, role) in cases {
            let f = read(title, category, tags);
            assert_eq!(
                (f.exam, f.year, &f.role),
                (exam, Some(year), &role),
                "{title}"
            );
            assert_eq!(f.sample, title.contains("參考試卷"), "{title}");
            assert_eq!(f.since, title.contains("起適用"), "{title}");
        }
    }

    #[test]
    fn the_text_decides_only_where_papers_are_filed() {
        let text = "第 1 至 2 題為題組\n1. Who sells the kites?\n2. When is the fair?";
        let paragraphs = [Paragraph {
            id: "p1".into(),
            no: 1,
            text: text.into(),
            page: None,
            group: None,
            front: false,
        }];
        let role = |category: &str| {
            let names = Names {
                title: "英語文課程綱要",
                filename: None,
                tags: &[],
                category,
            };
            facts(names, &paragraphs).role
        };
        assert_eq!(role(TVET), Role::Paper);
        assert_eq!(role("其他"), Role::Paper);
        for category in ["課綱", "詞彙表", GUIDE] {
            assert_eq!(role(category), Role::Other, "{category}");
        }
    }

    #[test]
    fn files_belong_to_the_papers_of_their_exam_and_year() {
        let file = |id: i64, title: &str, category: &str| (id, read(title, category, &[]));
        let files = [
            file(1, "111學測英文_試題", GSAT),
            file(2, "115學測英文_試題", GSAT),
            file(3, "115起適用_學測英文參考試卷", GUIDE),
            file(4, "115學測英文_答案", GSAT),
            file(5, "115起適用_學測英文參考試卷_解析", GUIDE),
            file(6, "111學年度起適用_學測英文考科考試說明", GUIDE),
            file(7, "115學年度起適用_學測英文考科考試說明", GUIDE),
            file(8, "115統測_英文_試題", TVET),
            file(9, "115統測_英文_試題特色", TVET),
            file(10, "115統測_外語群英語類專二_標準答案", TVET),
            file(11, "115學測英文_答題卷", GSAT),
            file(12, "學測英文_試題", GSAT),
            // The Word copy of a paper gets the same files.
            file(13, "115學測英文_試題", GSAT),
        ];
        let of = |paper: i64| -> Vec<i64> {
            links(&files)
                .iter()
                .filter(|l| l.paper == paper)
                .map(|l| l.reference)
                .collect()
        };
        assert_eq!(of(1), [6]);
        assert_eq!(of(2), [4, 7]);
        assert_eq!(of(13), [4, 7]);
        assert_eq!(of(3), [5, 7]);
        assert_eq!(of(8), [9]);
        assert_eq!(of(12), Vec::<i64>::new());
    }
}
