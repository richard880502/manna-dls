//! An exam paper as a 單字學習單 reads it (#687): the AI answers its vocabulary questions, and each
//! becomes its sentence with the right answer in. A batch that fails leaves its questions out and
//! the rest goes on. The request names no teacher or class, so the questions answered when the
//! words were suggested come from the gateway's cache when the sheet is made.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::checks::vocab_sheet::find_form;
use super::exam_items::{self, RawAnswers, Reading};
use super::examples::exams::stem_of;
use super::material::{Material, MaterialParagraph};
use crate::ai::interactions::Links;
use crate::error::AppResult;
use crate::generation::{self, Call};
use crate::AppState;

/// A vocabulary question with its answer in the gap.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filled {
    pub paragraph_id: String,
    pub answer: String,
    /// The whole stem, also when it is two sentences.
    pub sentence: String,
}

/// A material with its vocabulary questions as sentences.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExamRead {
    pub material: Material,
    pub filled: Vec<Filled>,
    /// Vocabulary questions without an answer; they are left out of `material`.
    pub unsolved: usize,
}

/// The question `word` (or a form of it) is the right answer of. A word inside a longer answer
/// (「over」 in 「take over」) is not.
pub(super) fn answered_by<'a>(filled: &'a [Filled], word: &str) -> Option<&'a Filled> {
    let length = word.split_whitespace().count();
    filled.iter().find(|q| {
        q.answer.split_whitespace().count() == length && find_form(&q.answer, word).is_some()
    })
}

/// The whole stem `sentence` of the paragraph is a part of.
pub(super) fn whole_stem<'a>(
    filled: &'a [Filled],
    paragraph_id: &str,
    sentence: &str,
) -> Option<&'a str> {
    filled
        .iter()
        .find(|q| q.paragraph_id == paragraph_id && q.sentence.contains(sentence))
        .map(|q| q.sentence.as_str())
}

/// Whether a sentence can be printed as an example: no gap, and no options run into it.
pub(super) fn is_whole(sentence: &str) -> bool {
    !sentence.contains("__") && stem_of(sentence) == sentence
}

const KEY: &str = "exam_word_answers";
const BATCH: usize = 20;

/// `None`: the material has no vocabulary question and is read as it is.
pub(super) async fn read(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: Option<i64>,
    material: &Material,
) -> AppResult<Option<ExamRead>> {
    let texts: Vec<String> = material.paragraphs.iter().map(|p| p.text.clone()).collect();
    let questions = exam_items::questions(&texts);
    if questions.is_empty() {
        return Ok(None);
    }
    let mut answers: Vec<Option<usize>> = Vec::with_capacity(questions.len());
    for batch in questions.chunks(BATCH) {
        let fake_questions: Vec<Value> = batch
            .iter()
            .map(|q| json!({ "options": q.options }))
            .collect();
        let call = Call {
            key: KEY,
            scaffold: "SC-EXAM-ANSWERS",
            schema_name: KEY,
            schema: exam_items::answers_schema(batch),
            vars: HashMap::from_iter([("questions", exam_items::listed(batch))]),
            redact: vec![("questions", "教材裡的詞彙題")],
            fake_context: json!({ "task": KEY, "questions": fake_questions }),
            max_tokens: 300 + 60 * batch.len() as u32,
            temperature: 0.0,
            links: Links {
                worksheet_id,
                ..Links::default()
            },
            ..Default::default()
        };
        match generation::call_in(
            state,
            teacher_id,
            (None, None),
            call,
            |_| Vec::new(),
            |raw: &RawAnswers| exam_items::evaluate(raw, batch),
            generation::nothing,
        )
        .await?
        {
            Ok((batch_answers, _)) => answers.extend(batch_answers),
            Err(_) => answers.extend(std::iter::repeat_n(None, batch.len())),
        }
    }
    let reading = exam_items::reading(&texts, &questions, &answers);
    Ok(Some(assemble(material, reading)))
}

/// The new paragraph texts with the original ids, dropping empty paragraphs.
fn assemble(material: &Material, reading: Reading) -> ExamRead {
    let paragraphs: Vec<MaterialParagraph> = material
        .paragraphs
        .iter()
        .zip(reading.paragraphs.iter())
        .filter(|(_, text)| !text.is_empty())
        .map(|(old, text)| MaterialParagraph {
            id: old.id.clone(),
            text: text.clone(),
        })
        .collect();
    let filled = reading
        .solved
        .into_iter()
        .filter_map(|q| {
            Some(Filled {
                paragraph_id: material.paragraphs.get(q.paragraph)?.id.clone(),
                answer: q.answer,
                sentence: q.sentence,
            })
        })
        .collect();
    ExamRead {
        material: Material {
            title: material.title.clone(),
            paragraphs,
            source: material.source.clone(),
        },
        filled,
        unsolved: reading.unsolved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::exam_items::Solved;

    fn material() -> Material {
        Material {
            title: "A day at school".to_string(),
            paragraphs: vec![
                MaterialParagraph {
                    id: "p1".to_string(),
                    text: "We go to school every day.".to_string(),
                },
                MaterialParagraph {
                    id: "p2".to_string(),
                    text: "Pick the right word.".to_string(),
                },
                MaterialParagraph {
                    id: "p3".to_string(),
                    text: "We eat lunch together.".to_string(),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn ids_stay_with_their_paragraphs() {
        let reading = Reading {
            paragraphs: vec![
                "We go to school every day.".to_string(),
                "Pick the right word.".to_string(),
                "We eat lunch together.".to_string(),
            ],
            solved: vec![Solved {
                paragraph: 1,
                answer: "word".to_string(),
                sentence: "Pick the right word.".to_string(),
            }],
            unsolved: 0,
        };
        let read = assemble(&material(), reading);
        assert_eq!(read.material.title, "A day at school");
        assert_eq!(
            read.material.paragraphs,
            vec![
                MaterialParagraph {
                    id: "p1".to_string(),
                    text: "We go to school every day.".to_string(),
                },
                MaterialParagraph {
                    id: "p2".to_string(),
                    text: "Pick the right word.".to_string(),
                },
                MaterialParagraph {
                    id: "p3".to_string(),
                    text: "We eat lunch together.".to_string(),
                },
            ]
        );
        assert_eq!(read.filled.len(), 1);
        assert_eq!(read.filled[0].paragraph_id, "p2");
        assert_eq!(read.unsolved, 0);
    }

    #[test]
    fn an_unsolved_questions_paragraph_is_gone_and_counted() {
        let reading = Reading {
            paragraphs: vec![
                "We go to school every day.".to_string(),
                String::new(),
                "We eat lunch together.".to_string(),
            ],
            solved: Vec::new(),
            unsolved: 1,
        };
        let read = assemble(&material(), reading);
        assert_eq!(
            read.material.paragraphs,
            vec![
                MaterialParagraph {
                    id: "p1".to_string(),
                    text: "We go to school every day.".to_string(),
                },
                MaterialParagraph {
                    id: "p3".to_string(),
                    text: "We eat lunch together.".to_string(),
                },
            ]
        );
        assert_eq!(read.unsolved, 1);
    }

    #[test]
    fn a_word_finds_its_question_and_the_whole_stem() {
        let q = |id: &str, answer: &str, sentence: &str| Filled {
            paragraph_id: id.into(),
            answer: answer.into(),
            sentence: sentence.into(),
        };
        let all = [
            q("p1", "took over", "Ann took over the shop. It was old."),
            q("p2", "amateurs", "They are amateurs. They play for fun."),
        ];
        let answer_of = |w: &str| answered_by(&all, w).map(|q| q.paragraph_id.as_str());
        assert_eq!(answer_of("amateur"), Some("p2"));
        assert_eq!(answer_of("take over"), Some("p1"));
        assert_eq!(answer_of("over"), None);
        assert_eq!(answer_of("shop"), None);
        assert_eq!(
            whole_stem(&all, "p2", "They play for fun."),
            Some("They are amateurs. They play for fun.")
        );
        assert_eq!(whole_stem(&all, "p1", "They play for fun."), None);
        assert!(is_whole("They play for fun."));
        assert!(!is_whole("They play for ______."));
        assert!(!is_whole("They play for fun. (A) see (B) go"));
    }

    #[test]
    fn an_article_without_questions_has_none() {
        assert!(exam_items::questions(&[
            "We go to school every day.".to_string(),
            "We eat lunch together.".to_string(),
        ])
        .is_empty());
    }
}
