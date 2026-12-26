//! The material seam of the worksheet generator.
//!
//! Everything downstream (prompts, checks, assembly, the vocabulary check) reads a material only
//! through [`Material`]: a title, paragraphs with stable ids, and where it came from. Today there
//! are two sources, both already on `main`: text pasted on the 學習單 page ([`Material::pasted`])
//! and the lesson SOP's material ([`Material::from_lesson_sop`]). The material store
//! (branch `feature/materials-storage`: uploads, text extraction, annotations with an AI-share
//! flag) plugs in by adding one more constructor that returns the same shape and one more
//! `source.kind`; nothing else in `worksheet::*` has to change. Annotations the teacher shares
//! with the AI would be passed next to it as extra prompt context.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{AppError, AppResult};
use crate::lesson_text::wrap::ends_sentence;
use crate::lesson_text::{assign_paragraph_ids, split_paragraphs, Paragraph};
use crate::materials::exam;
use crate::materials::store::{self as material_store, MaterialText, MSG_BAD_SELECTION};
use crate::materials::{shown_title, PastedMaterial};
use crate::teaching_context::owned_class;
use crate::text::clip_chars;
use crate::worksheet::MAX_TITLE_CHARS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct MaterialParagraph {
    /// Stable while the paragraph's text is unchanged (`p3`).
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct MaterialSource {
    /// `pasted` | `lesson_sop` | `library`.
    pub kind: String,
    pub lesson_id: Option<i64>,
    pub material_version_no: Option<i32>,
    pub note: String,
    /// The material-library entry this snapshot was taken from (its viewer shows the teacher's
    /// annotations; the ones shared with the AI go into the prompts). `None` for older rows.
    pub material_id: Option<i64>,
    /// The paragraphs the teacher chose to use (ids of the library material); `None` = all of
    /// them. The snapshot's `paragraphs` are exactly these. The library material itself is
    /// never changed by a selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_ids: Option<Vec<String>>,
    /// How many paragraphs the library material has (set with `selected_ids`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_paragraphs: Option<i32>,
    /// The 大題 the chosen paragraphs are (「閱讀測驗（第 35–46 題）」), when they are one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

/// Fewest words of a paragraph of running text.
const PROSE_WORDS: usize = 8;

/// At most this many paragraph ids are accepted in a selection.
pub const MAX_SELECTED: usize = 1000;

/// A selection as sent: trimmed, without blanks and repeats, in the order given; `None` for an
/// empty one (= all paragraphs). More than [`MAX_SELECTED`] ids is an error.
pub fn clean_selection(ids: &[String]) -> Result<Option<Vec<String>>, String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        let id = id.trim();
        if id.is_empty() || out.iter().any(|x| x == id) {
            continue;
        }
        if id.chars().count() > crate::validation::MAX_ID_CHARS || out.len() >= MAX_SELECTED {
            return Err(MSG_BAD_SELECTION.to_string());
        }
        out.push(id.to_string());
    }
    Ok((!out.is_empty()).then_some(out))
}

pub const SOURCE_PASTED: &str = "pasted";
pub const SOURCE_LESSON_SOP: &str = "lesson_sop";
/// A material chosen from the teacher's library (`POST /api/worksheets { material_id }`).
pub const SOURCE_LIBRARY: &str = "library";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Material {
    pub title: String,
    pub paragraphs: Vec<MaterialParagraph>,
    pub source: MaterialSource,
}

/// A worksheet's paragraphs without a leading title line ("The Umbrella Stand" pasted above the
/// story): it is not a paragraph of the text, and counting it made 「第 1 段」 the title and
/// shifted every paragraph number by one (seen in a real run of 照我的學習單做). Only the first
/// paragraph, and only when at least two paragraphs remain; the library keeps the text as it is.
fn without_leading_heading<T>(mut paragraphs: Vec<T>, text: impl Fn(&T) -> &str) -> Vec<T> {
    if paragraphs.len() >= 3
        && paragraphs
            .first()
            .is_some_and(|p| crate::lesson_text::is_heading_like(text(p)))
    {
        paragraphs.remove(0);
    }
    paragraphs
}

/// The paragraphs an unselected (`null`) library selection stands for: all but the exam
/// paper's cover text; all of them when every paragraph is cover text.
pub fn default_paragraphs(paragraphs: &[Paragraph]) -> impl Iterator<Item = &Paragraph> {
    let all_front = paragraphs.iter().all(|p| p.front);
    paragraphs.iter().filter(move |p| all_front || !p.front)
}

impl Material {
    /// Pasted text, split into paragraphs in code. A paragraph whose text equals one of
    /// `previous` keeps that id; returns the material and the highest paragraph number used.
    pub fn pasted(
        previous: Option<&Material>,
        previous_seq: i32,
        title: &str,
        text: &str,
        note: &str,
    ) -> (Self, i32) {
        let prev: Vec<Paragraph> = previous
            .map(|m| {
                m.paragraphs
                    .iter()
                    .enumerate()
                    .map(|(i, p)| Paragraph {
                        id: p.id.clone(),
                        no: i as i32 + 1,
                        text: p.text.clone(),
                        page: None,
                        group: None,
                        front: false,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (paragraphs, seq) = assign_paragraph_ids(&prev, previous_seq, split_paragraphs(text));
        let paragraphs = without_leading_heading(paragraphs, |p| p.text.as_str());
        (
            Self {
                title: title.trim().to_string(),
                paragraphs: paragraphs
                    .into_iter()
                    .map(|p| MaterialParagraph {
                        id: p.id,
                        text: p.text,
                    })
                    .collect(),
                source: MaterialSource {
                    kind: SOURCE_PASTED.to_string(),
                    lesson_id: None,
                    material_version_no: None,
                    note: note.trim().to_string(),
                    material_id: None,
                    selected_ids: None,
                    total_paragraphs: None,
                    section: None,
                },
            },
            seq,
        )
    }

    /// A snapshot of the lesson SOP's material: same paragraphs, same ids. A material the lesson
    /// uses only part of already holds that part alone, which is used as it is.
    pub fn from_lesson_sop(
        lesson_id: i64,
        m: &crate::materials::store::MaterialText,
    ) -> (Self, i32) {
        let (mut material, seq) = Self::from_library(SOURCE_LESSON_SOP, Some(lesson_id), m);
        if let Some(ids) = &m.selected_ids {
            material.paragraphs = m
                .paragraphs
                .iter()
                .map(|p| MaterialParagraph {
                    id: p.id.clone(),
                    text: p.text.clone(),
                })
                .collect();
            material.source.selected_ids = Some(ids.clone());
            material.source.total_paragraphs = m.total_paragraphs;
            material.source.section = m.section.clone();
        }
        (material, seq)
    }

    /// A snapshot of a material-library entry (pasted text is stored in the library first, so
    /// paragraph ids match the library's and annotations can be located). The whole material
    /// is used, except the cover text of an exam paper (`front` paragraphs: 作答注意事項,
    /// 計分方式, ...), unless every paragraph is cover text. A teacher who wants it picks it
    /// ([`Self::from_library_selection`]).
    pub fn from_library(
        kind: &str,
        lesson_id: Option<i64>,
        m: &crate::materials::store::MaterialText,
    ) -> (Self, i32) {
        let seq = m
            .paragraphs
            .iter()
            .filter_map(|p| p.id.trim_start_matches('p').parse::<i32>().ok())
            .max()
            .unwrap_or(0)
            .max(m.paragraphs.len() as i32);
        (
            Self {
                title: m.title.clone(),
                paragraphs: without_leading_heading(
                    default_paragraphs(&m.paragraphs)
                        .map(|p| MaterialParagraph {
                            id: p.id.clone(),
                            text: p.text.clone(),
                        })
                        .collect(),
                    |p| p.text.as_str(),
                ),
                source: MaterialSource {
                    kind: kind.to_string(),
                    lesson_id,
                    material_version_no: Some(m.version_no),
                    note: m.source_note.clone(),
                    material_id: Some(m.id),
                    selected_ids: None,
                    total_paragraphs: None,
                    section: None,
                },
            },
            seq,
        )
    }

    /// A snapshot of only the paragraphs `ids` of a library entry (「只選要用的段落」), in the
    /// material's own order. No leading title is dropped: the teacher chose these paragraphs.
    /// `None` when none of the ids is a paragraph of the material.
    pub fn from_library_selection(
        kind: &str,
        lesson_id: Option<i64>,
        m: &crate::materials::store::MaterialText,
        ids: &[String],
    ) -> Option<(Self, i32)> {
        let chosen: Vec<MaterialParagraph> = m
            .paragraphs
            .iter()
            .filter(|p| ids.contains(&p.id))
            .map(|p| MaterialParagraph {
                id: p.id.clone(),
                text: p.text.clone(),
            })
            .collect();
        if chosen.is_empty() {
            return None;
        }
        let (mut material, seq) = Self::from_library(kind, lesson_id, m);
        material.source.selected_ids = Some(chosen.iter().map(|p| p.id.clone()).collect());
        material.source.total_paragraphs = Some(m.paragraphs.len() as i32);
        material.source.section = exam::section_label(&m.paragraphs, ids);
        material.paragraphs = chosen;
        Some((material, seq))
    }

    pub fn is_empty(&self) -> bool {
        self.paragraphs.is_empty()
    }

    /// How many paragraphs from the start the students can count to on their own copy: none of
    /// an exam paper or a part of a material, else those before the first title, caption or
    /// question, which they would not count.
    fn countable(&self) -> usize {
        let part = self.source.section.is_some()
            || self
                .source
                .selected_ids
                .as_ref()
                .is_some_and(|s| !s.is_empty());
        if part {
            return 0;
        }
        let texts: Vec<&str> = self.paragraphs.iter().map(|p| p.text.trim()).collect();
        if exam::looks_like_exam(&texts) {
            return 0;
        }
        let prose = |t: &&str| {
            t.split_whitespace().count() >= PROSE_WORDS
                && ends_sentence(t)
                && !t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '(' | '（'))
        };
        texts.iter().take_while(|t| prose(t)).count()
    }

    /// The number of the paragraph `id` when the students can count to it ([`Self::countable`]).
    pub fn countable_no(&self, id: &str) -> Option<usize> {
        let at = self.paragraphs.iter().position(|p| p.id == id)?;
        (at < self.countable()).then_some(at + 1)
    }

    /// The whole text, paragraphs separated by a blank line.
    pub fn text(&self) -> String {
        self.paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// The title the prompts and the teacher see: 「未命名教材」 when there is none, followed by
    /// the 大題 when only that is used.
    pub fn display_title(&self) -> String {
        let title = shown_title(&self.title);
        match &self.source.section {
            Some(section) => format!("{title}｜{section}"),
            None => title.to_string(),
        }
    }

    /// `[第 n 段] text` paragraphs, every one of them however many there are.
    pub fn marked(&self) -> String {
        self.paragraphs
            .iter()
            .enumerate()
            .map(|(i, p)| format!("[第 {} 段] {}", i + 1, p.text))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// The text for a plan of the lesson: `[第 n 段]` before each paragraph the students can
    /// count to, `[段落]` before the others, so the plan never names a paragraph by a number
    /// only the platform knows.
    pub fn marked_for_class(&self) -> String {
        let countable = self.countable();
        self.paragraphs
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i < countable {
                    format!("[第 {} 段] {}", i + 1, p.text)
                } else {
                    format!("[段落] {}", p.text)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// `[P1] text` lines, the form the prompts refer to.
    pub fn numbered(&self) -> String {
        self.paragraphs
            .iter()
            .enumerate()
            .map(|(i, p)| format!("[P{}] {}", i + 1, p.text))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Position of a paragraph id, from 1.
    pub fn no_of(&self, id: &str) -> Option<usize> {
        self.paragraphs
            .iter()
            .position(|p| p.id == id)
            .map(|i| i + 1)
    }

    pub fn id_of(&self, no: i64) -> Option<&str> {
        usize::try_from(no)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| self.paragraphs.get(i))
            .map(|p| p.id.as_str())
    }

    pub fn word_count(&self) -> usize {
        crate::lesson_text::word_count(&self.text())
    }

    /// For 「Manna 已帶入的資訊」.
    pub fn label(&self) -> String {
        let name = if self.title.trim().is_empty() {
            crate::text::clip_chars(
                self.paragraphs
                    .first()
                    .map(|p| p.text.as_str())
                    .unwrap_or(""),
                24,
            )
        } else {
            self.display_title()
        };
        format!(
            "{name}（{} 段，{} 字）",
            self.paragraphs.len(),
            self.word_count()
        )
    }
}

// ---------------------------------------------------------------- the material of a request

/// The text a request asks about, before there is a worksheet (`POST /api/objective-drafts`,
/// `/api/word-suggestions`, `/api/pattern-suggestions`, `/api/pattern-rule`), and the class.
#[derive(Debug, Deserialize)]
pub struct AskedText {
    /// One of the teacher's (or a platform) library materials with text; wins over `material`.
    pub material_id: Option<i64>,
    /// Pasted text: used for this question only, not stored.
    pub material: Option<PastedMaterial>,
    /// With `material_id`, only these paragraphs (ids) are read.
    pub paragraph_ids: Option<Vec<String>>,
    pub class_id: Option<i64>,
}

impl AskedText {
    /// The text, once the class is known to be the teacher's own. `missing` is what a request
    /// with neither a material nor pasted text is answered.
    pub async fn read(
        &self,
        db: &sqlx::PgPool,
        teacher_id: i64,
        missing: &str,
    ) -> AppResult<Material> {
        if let Some(class_id) = self.class_id {
            owned_class(db, class_id, teacher_id).await?;
        }
        if let Some(id) = self.material_id {
            let row = material_store::usable_text(db, id, teacher_id).await?;
            let stored = MaterialText::from(row);
            if let Some(ids) = self.paragraph_ids.as_deref().filter(|ids| !ids.is_empty()) {
                return Material::from_library_selection(SOURCE_LIBRARY, None, &stored, ids)
                    .map(|(m, _)| m)
                    .ok_or_else(|| AppError::bad_request(MSG_BAD_SELECTION));
            }
            return Ok(Material::from_library(SOURCE_LIBRARY, None, &stored).0);
        }
        let pasted = self
            .material
            .as_ref()
            .ok_or_else(|| AppError::bad_request(missing))?;
        material_store::check_pasted(&pasted.text)?;
        let title = clip_chars(
            pasted.title.as_deref().unwrap_or_default().trim(),
            MAX_TITLE_CHARS - 1,
        );
        let material = Material::pasted(None, 0, &title, &pasted.text, "").0;
        if material.paragraphs.is_empty() {
            return Err(AppError::bad_request(missing));
        }
        Ok(material)
    }

    /// What the usage record says of the question; no text of the teacher's.
    pub fn logged(&self, material: &Material) -> serde_json::Value {
        json!({
            "material_id": self.material_id, "paragraphs": material.paragraphs.len(),
            "selected": self.paragraph_ids.as_ref().is_some_and(|ids| !ids.is_empty()),
            "class_id": self.class_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exam(front: &[bool]) -> crate::materials::store::MaterialText {
        crate::materials::store::MaterialText {
            id: 9,
            version_no: 1,
            kind: "pdf".into(),
            origin: "upload".into(),
            title: "考卷".into(),
            source_note: String::new(),
            url: None,
            filename: None,
            has_file: true,
            text_status: "ready".into(),
            text_truncated: false,
            page_count: None,
            text: String::new(),
            paragraphs: front
                .iter()
                .enumerate()
                .map(|(i, f)| Paragraph {
                    id: format!("p{}", i + 1),
                    no: i as i32 + 1,
                    text: format!("Paragraph number {} of the exam.", i + 1),
                    page: None,
                    group: None,
                    front: *f,
                })
                .collect(),
            word_count: 0,
            created_at: chrono::Utc::now(),
            selected: None,
            total_paragraphs: None,
            selected_ids: None,
            section: None,
        }
    }

    fn ids(m: &Material) -> Vec<&str> {
        m.paragraphs.iter().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn marked_for_class_numbers_only_the_paragraphs_the_students_can_count_to() {
        let prose = "The old bus stopped at the end of the long road.";
        let of = |texts: &[&str]| Material {
            paragraphs: (1..)
                .zip(texts)
                .map(|(n, text)| MaterialParagraph {
                    id: format!("p{n}"),
                    text: text.to_string(),
                })
                .collect(),
            ..Material::default()
        };
        let story = of(&[prose, prose, "A short line", prose]);
        assert_eq!(
            story.marked_for_class(),
            format!(
                "[第 1 段] {prose}\n\n[第 2 段] {prose}\n\n[段落] A short line\n\n[段落] {prose}"
            )
        );
    }

    #[test]
    fn a_paragraph_is_numbered_only_when_the_students_can_count_to_it() {
        let prose = "The old bus stopped at the end of the long road.";
        let of = |texts: &[&str]| Material {
            paragraphs: (1..)
                .zip(texts)
                .map(|(n, text)| MaterialParagraph {
                    id: format!("p{n}"),
                    text: text.to_string(),
                })
                .collect(),
            ..Material::default()
        };
        let story = of(&[prose, prose, "A short line", prose]);
        assert_eq!(story.countable_no("p2"), Some(2));
        // A caption before it, or no such paragraph.
        assert_eq!(story.countable_no("p4"), None);
        assert_eq!(story.countable_no("p9"), None);
        for before in [
            "The Last Bus",
            "1. Why did the old bus stop at the end of the road?",
            "(A) It stopped because the road was long and very old.",
        ] {
            assert_eq!(of(&[before, prose]).countable_no("p2"), None, "{before}");
        }
        // Only a part of the material is used.
        let mut part = of(&[prose, prose]);
        part.source.selected_ids = Some(Vec::new());
        assert_eq!(part.countable_no("p2"), Some(2));
        part.source.selected_ids = Some(vec!["p1".into(), "p2".into()]);
        assert_eq!(part.countable_no("p2"), None);
        part.source.selected_ids = None;
        part.source.section = Some("閱讀測驗".into());
        assert_eq!(part.countable_no("p2"), None);
        // An exam paper, whatever stands first.
        let paper = of(&[
            prose,
            "第 1 至 2 題為題組",
            "1. Where did it stop? (A) Here (B) There",
            "2. When did it stop? (A) Now (B) Then",
        ]);
        assert_eq!(paper.countable_no("p1"), None);
    }

    #[test]
    fn from_library_leaves_out_the_cover_text() {
        let stored = exam(&[true, true, false, false, false]);
        let (m, seq) = Material::from_library(SOURCE_LIBRARY, None, &stored);
        assert_eq!(ids(&m), ["p3", "p4", "p5"]);
        assert_eq!(seq, 5);
    }

    #[test]
    fn from_library_keeps_everything_when_all_is_cover_text() {
        let stored = exam(&[true, true, true]);
        let (m, _) = Material::from_library(SOURCE_LIBRARY, None, &stored);
        assert_eq!(ids(&m), ["p1", "p2", "p3"]);
    }

    #[test]
    fn a_selection_keeps_the_chosen_cover_text() {
        let stored = exam(&[true, false, false]);
        let (m, _) =
            Material::from_library_selection(SOURCE_LIBRARY, None, &stored, &["p1".into()])
                .unwrap();
        assert_eq!(ids(&m), ["p1"]);
        assert_eq!(m.source.total_paragraphs, Some(3));
    }

    #[test]
    fn paragraph_json_without_the_exam_fields_still_reads_and_stays_unchanged() {
        let p: Paragraph =
            serde_json::from_str(r#"{"id":"p1","no":1,"text":"Hi.","page":2}"#).unwrap();
        assert_eq!((p.group.clone(), p.front), (None, false));
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            serde_json::json!({"id":"p1","no":1,"text":"Hi.","page":2})
        );
        let q = Paragraph {
            group: Some("6-10".into()),
            front: true,
            ..p
        };
        let v = serde_json::to_value(&q).unwrap();
        assert_eq!(v["group"], "6-10");
        assert_eq!(v["front"], true);
    }
    #[test]
    fn a_selection_keeps_only_the_chosen_paragraphs_in_order() {
        let stored = crate::materials::store::MaterialText {
            id: 7,
            version_no: 2,
            kind: "text".into(),
            origin: "paste".into(),
            title: "T".into(),
            source_note: String::new(),
            url: None,
            filename: None,
            has_file: false,
            text_status: "ready".into(),
            text_truncated: false,
            page_count: None,
            text: String::new(),
            paragraphs: (1..=5)
                .map(|n| Paragraph {
                    id: format!("p{n}"),
                    no: n,
                    text: format!("Paragraph {n}."),
                    page: None,
                    group: None,
                    front: false,
                })
                .collect(),
            word_count: 0,
            created_at: chrono::Utc::now(),
            selected: None,
            total_paragraphs: None,
            selected_ids: None,
            section: None,
        };
        let ids = vec!["p4".to_string(), "p2".to_string(), "gone".to_string()];
        let (m, _) = Material::from_library_selection(SOURCE_LIBRARY, None, &stored, &ids).unwrap();
        assert_eq!(
            m.paragraphs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["p2", "p4"]
        );
        assert_eq!(m.source.selected_ids.as_deref().map(<[_]>::len), Some(2));
        assert_eq!(m.source.total_paragraphs, Some(5));
        assert_eq!(m.source.material_id, Some(7));
        assert!(
            Material::from_library_selection(SOURCE_LIBRARY, None, &stored, &["x".into()])
                .is_none()
        );
    }

    #[test]
    fn a_leading_title_line_is_not_paragraph_one() {
        let (m, _) = Material::pasted(
            None,
            0,
            "",
            "The Umbrella Stand\n\nOn a rainy Monday, Mrs. Lin put out a bucket.\n\nHer neighbors laughed.",
            "",
        );
        let texts: Vec<&str> = m.paragraphs.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "On a rainy Monday, Mrs. Lin put out a bucket.",
                "Her neighbors laughed."
            ]
        );
        assert!(m.numbered().starts_with("[P1] On a rainy Monday"));
        // Two paragraphs only, or a first line that is prose: nothing is dropped.
        let (m, _) = Material::pasted(None, 0, "", "Short Title\n\nOne sentence here.", "");
        assert_eq!(m.paragraphs.len(), 2);
        let (m, _) = Material::pasted(
            None,
            0,
            "",
            "It rained.\n\nThen it stopped.\n\nThe end.",
            "",
        );
        assert_eq!(m.paragraphs.len(), 3);
    }

    #[test]
    fn pasted_text_is_split_and_ids_survive_an_edit() {
        let (m, seq) = Material::pasted(None, 0, " Title ", "One.\n\nTwo.\n\nThree.", "note");
        assert_eq!(m.title, "Title");
        assert_eq!(
            m.paragraphs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["p1", "p2", "p3"]
        );
        assert_eq!(seq, 3);
        let (m2, seq2) = Material::pasted(Some(&m), seq, "Title", "Zero.\n\nTwo.\n\nThree.", "");
        assert_eq!(
            m2.paragraphs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["p4", "p2", "p3"]
        );
        assert_eq!(seq2, 4);
        assert_eq!(m2.no_of("p2"), Some(2));
        assert_eq!(m2.id_of(3), Some("p3"));
        assert_eq!(m2.id_of(0), None);
        assert!(m2.numbered().starts_with("[P1] Zero."));
    }
}
