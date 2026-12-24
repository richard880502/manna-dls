//! 「See the Words in Real Exams／Sentences」 (#643, #674): the picks that are not already a
//! word's own sentence.

use super::real_examples::{ask_question, sources_note};
use super::vocab_sheet::{block, item, VocabSheet};
use crate::word_family;
use crate::worksheet::checks::sheet_text::{find_form, same_word, tokens};
use crate::worksheet::{AnswerFormat, Block, ExampleKind, RealExample, RealSource, WordStep};

/// The word as it stands in `text`: itself in any form, else a member of its family.
fn standing_form<'a>(text: &'a str, word: &'a str) -> &'a str {
    if let Some((from, to)) = find_form(text, word) {
        return &text[from..to];
    }
    let lower = word.to_lowercase();
    tokens(text)
        .into_iter()
        .find(|(_, _, t)| same_word(t, &lower) || word_family::related(&lower, t))
        .map_or(word, |(from, to, _)| &text[from..to])
}

impl VocabSheet<'_> {
    /// The picks in the teacher's word order, then as picked.
    fn other_picks(&self) -> Vec<&RealExample> {
        self.words
            .iter()
            .flat_map(|w| {
                let own = w.facts.real.as_ref();
                self.picks.iter().filter(move |p| {
                    p.word
                        .as_ref()
                        .is_some_and(|x| x.eq_ignore_ascii_case(&w.facts.word))
                        && !own.is_some_and(|o| o.same_pick(p))
                })
            })
            .collect()
    }

    pub(super) fn exams(&self) -> Option<Block> {
        let step = WordStep::Exams;
        let picks = self.other_picks();
        let items: Vec<_> = picks
            .iter()
            .enumerate()
            .map(|(i, pick)| {
                let mut it = item("vs-exams", i + 1, AnswerFormat::Short, String::new());
                if pick.kind == ExampleKind::Question {
                    ask_question(&mut it, pick);
                } else {
                    let word = pick.word.as_deref().unwrap_or_default();
                    it.prompt = format!(
                        "\"{}\"{} What does \"{}\" mean in this sentence?",
                        pick.text,
                        pick.mark(),
                        standing_form(&pick.text, word)
                    );
                }
                it
            })
            .collect();
        (!items.is_empty()).then(|| {
            let exams_only = picks.iter().all(|p| p.source == RealSource::Exam);
            let instructions = if exams_only {
                "These come from past exams. Read each one and answer."
            } else {
                "These are real sentences. Read each one and answer."
            };
            let mut b = block(step, instructions, items);
            if !exams_only {
                b.title = "See the Words in Real Sentences".to_string();
            }
            b.teacher_notes = sources_note(&picks);
            b
        })
    }
}
