//! A unit's 單元想法 (CoRe) as the prompts that read it take it: 初稿檢核 (with its 對照單元) and
//! worksheet generation. Read only, from the latest pre-unit version; nothing is ever created
//! here (opening the 單元想法 page does that).

use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;

pub(crate) mod assist;
pub(crate) mod examples;
pub(crate) mod follow_ups;
pub(crate) mod questions;
pub mod revision;
pub(crate) mod rules;
pub(crate) mod store;

use crate::text::{clip_chars, collapse_ws};
use questions::QUESTION_IDS;

/// The prompt variable worksheet generation fills (`auto`: appended under [`LABEL`] when a
/// prompt version has no placeholder for it).
pub(crate) const VAR: &str = "unit_core";
pub(crate) const LABEL: &str = "單元想法（CoRe）";

/// Most characters of one answer, and of all of them, in a worksheet prompt.
const MAX_ANSWER_CHARS: usize = 240;
pub(crate) const MAX_TEXT_CHARS: usize = 3_600;

/// How the model is to read the notes, ahead of them (prompt versions do not mention CoRe).
const GUIDE: &str = "以下是老師為這個單元寫下的想法。設計學習單時請參考：照顧老師預期學生會有的困難和誤解，配合老師打算的教法和檢核方式。這是老師的備課筆記，不要抄進學生看到的內容；和教材、學習目標或老師這次的要求不一致時，以它們為準。";

/// One focus of the version with one answered question (`question_id` and `answer` are NULL for
/// a focus that only has its 學習重點).
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub(crate) struct CoreAnswer {
    version_id: i64,
    pub(crate) focus_id: i64,
    pub(crate) big_idea: String,
    pub(crate) question_id: Option<String>,
    pub(crate) answer: Option<String>,
}

/// The answers to `questions` of the teacher's unit, in focus and question order. Empty without
/// a unit, for a unit that is deleted or another teacher's, and for one whose CoRe was never
/// opened.
pub(crate) async fn answers(
    db: impl PgExecutor<'_>,
    teacher_id: i64,
    unit_id: Option<i64>,
    questions: &[&str],
) -> sqlx::Result<Vec<CoreAnswer>> {
    let Some(unit_id) = unit_id else {
        return Ok(Vec::new());
    };
    sqlx::query_as(
        "SELECT f.core_version_id AS version_id, f.id AS focus_id, btrim(f.big_idea) AS big_idea,
                r.question_id, btrim(r.answer) AS answer
           FROM core_focuses f
           LEFT JOIN core_responses r ON r.core_focus_id = f.id
             AND r.question_id = ANY($3)
             AND btrim(r.answer) <> ''
          WHERE f.core_version_id = (
              SELECT v.id FROM core_versions v JOIN units u ON u.id = v.unit_id
               WHERE u.id = $1 AND u.teacher_id = $2 AND u.deleted_at IS NULL AND v.phase = 'pre'
               ORDER BY v.version_no DESC LIMIT 1
          ) AND f.deleted_at IS NULL AND (btrim(f.big_idea) <> '' OR r.answer IS NOT NULL)
          ORDER BY f.position, f.id, r.question_id",
    )
    .bind(unit_id)
    .bind(teacher_id)
    .bind(questions)
    .fetch_all(db)
    .await
}

/// 初稿檢核's form: each focus and its answers under their question codes.
pub(crate) fn lines(answers: &[CoreAnswer]) -> String {
    let mut text = Vec::new();
    let mut last = None;
    for row in answers {
        if last != Some(row.focus_id) {
            text.push(format!("學習重點：{}", row.big_idea));
            last = Some(row.focus_id);
        }
        if let (Some(question), Some(answer)) = (&row.question_id, &row.answer) {
            text.push(format!("{question}：{answer}"));
        }
    }
    text.join("\n")
}

/// The unit whose 單元想法 a worksheet is designed with: its lesson's; else the 對照單元 of the
/// 初稿檢核 it was converted from; else the one picked for the 備課對話 that made it.
pub(crate) async fn unit_of_worksheet(
    db: impl PgExecutor<'_>,
    worksheet_id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT COALESCE(
            (SELECT l.unit_id FROM lessons l WHERE l.id = w.lesson_id AND l.deleted_at IS NULL),
            (SELECT d.unit_id FROM draft_review_conversions c
               JOIN draft_reviews d ON d.id = c.review_id AND d.teacher_id = w.teacher_id
              WHERE c.worksheet_id = w.id ORDER BY c.id DESC LIMIT 1),
            (SELECT s.unit_id FROM prep_sessions s
              WHERE s.id = w.prep_session_id AND s.teacher_id = w.teacher_id))
           FROM worksheets w WHERE w.id = $1",
    )
    .bind(worksheet_id)
    .fetch_one(db)
    .await
}

/// `notes` behind the sentence that tells the model how to read them, as `{{unit_core}}` holds
/// them. Also for 試產生, where the project lead types the notes.
pub(crate) fn guided(notes: &str) -> String {
    format!("{GUIDE}\n{notes}")
}

/// A unit's CoRe as a worksheet generation takes it.
#[derive(Debug, Clone)]
pub struct WorksheetCore {
    pub unit_id: i64,
    pub unit_title: String,
    /// How many answers it holds.
    pub answered: usize,
    /// The value of [`VAR`].
    pub text: String,
}

/// The answered questions with their wording, under their focus; `None` when nothing is
/// answered (a 學習重點 alone is not an answer).
fn notes(answers: &[CoreAnswer]) -> Option<(String, usize)> {
    let mut text: Vec<String> = Vec::new();
    let mut focus = None;
    let mut focus_no = 0;
    let mut answered = 0;
    for row in answers {
        let (Some(id), Some(answer)) = (&row.question_id, &row.answer) else {
            continue;
        };
        if answer.trim().is_empty() {
            continue;
        }
        if focus != Some(row.focus_id) {
            focus = Some(row.focus_id);
            focus_no += 1;
            let idea = collapse_ws(&row.big_idea);
            text.push(if idea.is_empty() {
                format!("學習重點 {focus_no}")
            } else {
                format!(
                    "學習重點 {focus_no}：{}",
                    clip_chars(&idea, MAX_ANSWER_CHARS)
                )
            });
        }
        let question = questions::find(id).map_or(id.as_str(), |q| q.prompt);
        text.push(format!(
            "- {id} {question}{}",
            clip_chars(&collapse_ws(answer), MAX_ANSWER_CHARS)
        ));
        answered += 1;
    }
    (answered > 0).then(|| {
        let text = guided(&text.join("\n"));
        (clip_chars(&text, MAX_TEXT_CHARS), answered)
    })
}

/// What a worksheet of the teacher's unit `unit_id` is designed with; `None` without a unit or
/// without an answer.
pub(crate) async fn for_worksheet(
    db: &sqlx::PgPool,
    teacher_id: i64,
    unit_id: Option<i64>,
) -> sqlx::Result<Option<WorksheetCore>> {
    let Some(unit_id) = unit_id else {
        return Ok(None);
    };
    let rows = answers(db, teacher_id, Some(unit_id), &QUESTION_IDS).await?;
    let Some((text, answered)) = notes(&rows) else {
        return Ok(None);
    };
    let unit_title: String = sqlx::query_scalar("SELECT title FROM units WHERE id = $1")
        .bind(unit_id)
        .fetch_one(db)
        .await?;
    Ok(Some(WorksheetCore {
        unit_id,
        unit_title,
        answered,
        text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(focus_id: i64, big_idea: &str, answer: Option<(&str, &str)>) -> CoreAnswer {
        CoreAnswer {
            version_id: 1,
            focus_id,
            big_idea: big_idea.into(),
            question_id: answer.map(|a| a.0.into()),
            answer: answer.map(|a| a.1.into()),
        }
    }

    #[test]
    fn notes_hold_the_answers_under_their_focus_and_question() {
        let (text, answered) = notes(&[
            row(1, "只有學習重點", None),
            row(2, "水循環", Some(("Q1", "能說明三個階段"))),
            row(2, "水循環", Some(("Q5", "以為雲是\n水蒸氣"))),
            row(3, "", Some(("Q8", "請學生排序"))),
        ])
        .unwrap();
        assert_eq!(answered, 3);
        assert_eq!(
            text,
            format!(
                "{GUIDE}\n學習重點 1：水循環\n- Q1 你希望學生學會什麼？能說明三個階段\n\
                 - Q5 學生可能怎麼想或誤解？以為雲是 水蒸氣\n學習重點 2\n\
                 - Q8 你怎麼知道學生懂了？請學生排序"
            )
        );
    }

    #[test]
    fn nothing_answered_is_no_notes() {
        assert!(notes(&[]).is_none());
        assert!(notes(&[row(1, "水循環", None)]).is_none());
    }

    #[test]
    fn long_answers_are_cut_short() {
        let long = "長".repeat(2_000);
        let rows: Vec<CoreAnswer> = (1..=3)
            .flat_map(|f| QUESTION_IDS.map(|q| row(f, &long, Some((q, &long)))))
            .collect();
        let (text, answered) = notes(&rows).unwrap();
        assert_eq!(answered, 24);
        assert!(text.chars().count() <= MAX_TEXT_CHARS + 1);
        assert!(!text.contains(&"長".repeat(MAX_ANSWER_CHARS + 1)));
    }
}
