//! A sentence printed as a past exam's must stay the paper's (歷屆試題, #643): no change Manna
//! makes may put the source after other words.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::pattern_leak::student_texts;
use crate::worksheet::{source_mark, Block, Content, Output, RealExample};

/// Anything that reads as an exam's source, however the brackets are typed.
static EXAM_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[（(]\s*\d{2,3}\s*(?:學測|統測(?:外語群)?)\s*[）)]").unwrap());

pub const MSG_MISQUOTE: &str =
    "歷屆試題的句子要和原文一樣，不能改寫。可以刪掉這一句，或寫成沒有出處的新句子。";

/// How often the source `label` stands in `block` more often than a picked text of it does.
fn unbacked(block: &Block, label: &str, picks: &[&RealExample]) -> i64 {
    let texts = student_texts(block);
    let mark = source_mark(label);
    let count =
        |needle: &str| -> i64 { texts.iter().map(|t| t.matches(needle).count() as i64).sum() };
    let whole: i64 = picks.iter().map(|p| count(&p.text)).sum();
    // A choice question stands as its stem with its options beside it.
    let asked = block
        .items
        .iter()
        .filter(|i| {
            picks.iter().any(|p| {
                p.choices().is_some_and(|(stem, options)| {
                    !i.prompt.contains(&p.text)
                        && i.prompt.contains(stem)
                        && i.options.iter().map(|o| o.trim()).eq(options)
                })
            })
        })
        .count() as i64;
    count(&mark) - whole - asked
}

/// Whether `after` prints a source over words that are not the paper's, where `before` did not.
pub fn misquotes(before: &Content, after: &Content, examples: &[RealExample]) -> bool {
    let mut by_label: HashMap<&str, Vec<&RealExample>> = HashMap::new();
    let mut seen = HashSet::new();
    for e in examples {
        // The same text picked for two words stands once.
        if seen.insert((&e.label, &e.text)) {
            by_label.entry(&e.label).or_default().push(e);
        }
    }
    after.blocks.iter().any(|block| {
        by_label.iter().any(|(label, picks)| {
            let was = before
                .block(&block.id)
                .map_or(0, |b| unbacked(b, label, picks));
            unbacked(block, label, picks) > was.max(0)
        })
    })
}

/// Whether a block of `after` has an exam source no pick has, and more of them than before.
fn invents_a_source(before: &Content, after: &Content, examples: &[RealExample]) -> bool {
    let picked: Vec<String> = examples.iter().map(|e| source_mark(&e.label)).collect();
    let foreign = |block: &Block| -> usize {
        student_texts(block)
            .iter()
            .flat_map(|t| EXAM_MARK.find_iter(t))
            .filter(|m| !picked.iter().any(|p| p == m.as_str()))
            .count()
    };
    after
        .blocks
        .iter()
        .any(|b| foreign(b) > before.block(&b.id).map_or(0, foreign))
}

/// [`misquotes`] against the picks the sheet was made with. On the fixed-step sheets, where
/// every exam source is the server's, a source no pick has is refused too.
pub fn rewrites_an_exam(before: &Content, after: &Content) -> bool {
    before.chosen.as_ref().is_some_and(|c| {
        let picks = &c.settings.real_examples;
        let fixed_steps = matches!(c.settings.output, Output::Vocabulary | Output::Pattern);
        misquotes(before, after, picks) || fixed_steps && invents_a_source(before, after, picks)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{ExampleKind, Item};

    fn content(prompt: &str, options: &[&str]) -> Content {
        Content {
            blocks: vec![Block {
                id: "b".to_string(),
                items: vec![Item {
                    prompt: prompt.to_string(),
                    options: options.iter().map(|o| o.to_string()).collect(),
                    ..Item::default()
                }],
                ..Block::default()
            }],
            ..Content::default()
        }
    }

    fn pick(text: &str, kind: ExampleKind) -> RealExample {
        RealExample {
            text: text.to_string(),
            label: "114 統測".to_string(),
            kind,
            ..RealExample::default()
        }
    }

    #[test]
    fn only_the_papers_words_keep_its_source() {
        let picks = [pick("The red kite flew away.", ExampleKind::Sentence)];
        let before = content("\"The red kite flew away.\"（114 統測） What flew?", &[]);
        let changed = content("\"The kite flew away.\"（114 統測） What flew?", &[]);
        assert!(misquotes(&before, &changed, &picks));
        for fine in [
            "\"The red kite flew away.\"（114 統測） What is red?",
            "The kite flew away. What flew?",
            "What flew?",
        ] {
            assert!(!misquotes(&before, &content(fine, &[]), &picks), "{fine}");
        }
    }

    #[test]
    fn a_fixed_step_sheet_takes_no_source_of_its_own() {
        let picks = [pick("The red kite flew away.", ExampleKind::Sentence)];
        let before = content("My kite（110 學測） is here.", &[]);
        let same = content("Our kite（110 學測） is here.", &[]);
        assert!(!invents_a_source(&before, &same, &picks));
        for made_up in [
            "My kite（110 學測） and yours（111 統測） are here.",
            "My kite（110 學測） is here (114 統測).",
        ] {
            assert!(
                invents_a_source(&before, &content(made_up, &[]), &picks),
                "{made_up}"
            );
        }
    }

    #[test]
    fn a_questions_options_are_the_papers_too() {
        let text = "The kite is ___. (A) red (B) blue (C) old (D) new";
        let picks = [pick(text, ExampleKind::Question)];
        let prompt = "The kite is ___.（114 統測）";
        let before = content(prompt, &["red", "blue", "old", "new"]);
        assert!(!misquotes(&before, &before, &picks));
        let changed = content(prompt, &["red", "green", "old", "new"]);
        assert!(misquotes(&before, &changed, &picks));
    }
}
