//! A real example on a sheet must stay as its source has it (例句, #643 and #674): no change
//! Manna makes may put a source after other words, or reword a sentence printed without one.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::pattern_leak::student_texts;
use crate::worksheet::assemble::vocab_phrases::shown_examples;
use crate::worksheet::checks::sheet_text::tokens;
use crate::worksheet::{source_mark, Block, Content, Output, RealExample, RealSource};

/// Anything that reads as an exam's source, however the brackets are typed.
static EXAM_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[（(]\s*\d{2,3}\s*(?:學測|統測(?:外語群)?)\s*[）)]").unwrap());
/// The number before a line of a list.
static LINE_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d+\.\s*").unwrap());

pub const MSG_MISQUOTE: &str =
    "歷屆試題的句子要和原文一樣，不能改寫。可以刪掉這一句，或寫成沒有出處的新句子。";
pub const MSG_REWORDED: &str = "例句要和原文一樣，不能改寫。可以刪掉這一句，或自己在學習單上修改。";

/// Of a sentence's words, the share a new line has to have to be a rewording of it.
const REWORDING_PERCENT: usize = 70;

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

/// The lines students read in `block`, without their numbers: deleting one line of a list
/// renumbers the others, which are not new for that.
fn lines(block: &Block) -> Vec<&str> {
    student_texts(block)
        .into_iter()
        .flat_map(str::lines)
        .map(|line| LINE_NUMBER.find(line).map_or(line, |m| &line[m.end()..]))
        .collect()
}

/// Whether `text` has most of the words of `sentence`.
fn rewords(text: &str, sentence: &str) -> bool {
    let mut left: HashMap<String, usize> = HashMap::new();
    for (_, _, word) in tokens(text) {
        *left.entry(word).or_default() += 1;
    }
    let words = tokens(sentence);
    let shared = words
        .iter()
        .filter(|(_, _, word)| {
            left.get_mut(word)
                .is_some_and(|n| std::mem::replace(n, n.saturating_sub(1)) > 0)
        })
        .count();
    shared * 100 >= words.len() * REWORDING_PERCENT
}

/// Whether `sentence`, which has no source to show it, stands less often in `after` while a new
/// line there says nearly the same.
fn reworded(before: &Block, after: &Block, sentence: &str) -> bool {
    let count =
        |lines: &[&str]| -> usize { lines.iter().map(|l| l.matches(sentence).count()).sum() };
    let (was, now) = (lines(before), lines(after));
    if count(&now) >= count(&was) {
        return false;
    }
    let old: HashSet<&str> = was.into_iter().collect();
    now.iter()
        .any(|line| !old.contains(line) && rewords(line, sentence))
}

/// Why `after` misquotes an example that `before` did not: it prints a source over words that
/// are not the source's, or rewords a corpus sentence printed without one.
pub fn misquotes(
    before: &Content,
    after: &Content,
    examples: &[RealExample],
) -> Option<&'static str> {
    let mut by_label: HashMap<&str, Vec<&RealExample>> = HashMap::new();
    let mut unmarked = Vec::new();
    let mut seen = HashSet::new();
    for e in examples {
        match e.printed_source() {
            // The same text picked for two words stands once.
            Some(label) if seen.insert((label, &e.text)) => {
                by_label.entry(label).or_default().push(e)
            }
            Some(_) => {}
            None => unmarked.push(e),
        }
    }
    after.blocks.iter().find_map(|block| {
        let was = before.block(&block.id);
        let marked = by_label.iter().find(|(label, picks)| {
            let had = was.map_or(0, |b| unbacked(b, label, picks));
            unbacked(block, label, picks) > had.max(0)
        });
        if let Some((_, picks)) = marked {
            let corpus = picks.iter().any(|p| p.source != RealSource::Exam);
            return Some(if corpus { MSG_REWORDED } else { MSG_MISQUOTE });
        }
        let was = was?;
        unmarked
            .iter()
            .any(|p| reworded(was, block, &p.text))
            .then_some(MSG_REWORDED)
    })
}

/// Whether a block of `after` has an exam source no pick has, and more of them than before.
fn invents_a_source(before: &Content, after: &Content, examples: &[RealExample]) -> bool {
    let picked: Vec<String> = examples.iter().map(RealExample::mark).collect();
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

// #687 · meta-models/Muse-Glimmer-1.5-30B
fn literal_examples(block: &Block) -> Vec<RealExample> {
    if block.word_step != Some(crate::worksheet::WordStep::Literal) {
        return Vec::new();
    }
    let mut examples = Vec::new();
    for item in &block.items {
        for line in item.prompt.lines() {
            let Some(line) = line
                .strip_prefix("A. ")
                .or_else(|| line.strip_prefix("B. "))
            else {
                continue;
            };
            let Some((text, label)) = line.strip_suffix('）').and_then(|s| s.rsplit_once('（'))
            else {
                continue;
            };
            if text.is_empty() || label.is_empty() || label == "AI 編寫" {
                continue;
            }
            examples.push(RealExample {
                text: text.to_owned(),
                label: label.to_owned(),
                note: true,
                source: RealSource::Tatoeba,
                ..RealExample::default()
            });
        }
    }
    examples
}

/// [`misquotes`] against the picks the sheet was made with and the corpus sentences its phrases
/// are shown in. On the fixed-step sheets, where every exam source is the server's, a source no
/// pick has is refused too.
pub fn rewrites_a_quote(before: &Content, after: &Content) -> Option<&'static str> {
    let c = before.chosen.as_ref()?;
    let picks = &c.settings.real_examples;
    let fixed_steps = matches!(c.settings.output, Output::Vocabulary | Output::Pattern);
    let automatic: Vec<RealExample> = before
        .blocks
        .iter()
        .flat_map(shown_examples)
        .chain(before.blocks.iter().flat_map(literal_examples))
        .collect();
    misquotes(before, after, picks)
        .or_else(|| misquotes(before, after, &automatic))
        .or_else(|| (fixed_steps && invents_a_source(before, after, picks)).then_some(MSG_MISQUOTE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{ExampleKind, Item};

    #[test]
    fn reworded_literal_example_rejected_but_deletion_and_ai_edit_allowed() {
        let mut before = content(
        "A. The cat sat on the mat.（CK, Tatoeba #1, CC BY 2.0 FR）\nB. A dog barked loudly.（AI 編寫）",
        &[],
    );
        before.blocks[0].word_step = Some(crate::worksheet::WordStep::Literal);

        let mut reworded = content(
        "A. A cat was sitting on the mat.（CK, Tatoeba #1, CC BY 2.0 FR）\nB. A dog barked loudly.（AI 編寫）",
        &[],
    );
        reworded.blocks[0].word_step = Some(crate::worksheet::WordStep::Literal);
        assert_eq!(
            misquotes(&before, &reworded, &literal_examples(&before.blocks[0])),
            Some(MSG_REWORDED)
        );

        let mut deleted = content("B. A dog barked loudly.（AI 編寫）", &[]);
        deleted.blocks[0].word_step = Some(crate::worksheet::WordStep::Literal);
        assert_eq!(
            misquotes(&before, &deleted, &literal_examples(&before.blocks[0])),
            None
        );

        let mut ai_only = content(
        "A. The cat sat on the mat.（CK, Tatoeba #1, CC BY 2.0 FR）\nB. A dog barked very loudly indeed.（AI 編寫）",
        &[],
    );
        ai_only.blocks[0].word_step = Some(crate::worksheet::WordStep::Literal);
        assert_eq!(
            misquotes(&before, &ai_only, &literal_examples(&before.blocks[0])),
            None
        );
    }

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
        assert_eq!(misquotes(&before, &changed, &picks), Some(MSG_MISQUOTE));
        for fine in [
            "\"The red kite flew away.\"（114 統測） What is red?",
            "The kite flew away. What flew?",
            "What flew?",
        ] {
            assert_eq!(
                misquotes(&before, &content(fine, &[]), &picks),
                None,
                "{fine}"
            );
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
        assert_eq!(misquotes(&before, &before, &picks), None);
        let changed = content(prompt, &["red", "green", "old", "new"]);
        assert_eq!(misquotes(&before, &changed, &picks), Some(MSG_MISQUOTE));
    }

    fn corpus_pick(note: bool) -> RealExample {
        RealExample {
            source: RealSource::Tatoeba,
            key: "tatoeba:1".to_string(),
            label: "CK, Tatoeba #1, CC BY 2.0 FR".to_string(),
            note,
            ..pick("He was so tired that he slept.", ExampleKind::Sentence)
        }
    }

    #[test]
    fn a_sentence_without_a_source_is_not_reworded_either() {
        let picks = [corpus_pick(false)];
        let before = content("\"He was so tired that he slept.\" Who slept?", &[]);
        let changed = content("\"He was very tired, so he slept.\" Who slept?", &[]);
        assert_eq!(misquotes(&before, &changed, &picks), Some(MSG_REWORDED));
        for fine in [
            "Who slept?",
            "\"He was so tired that he slept.\" Why?",
            "What do you do when you are tired?",
        ] {
            let after = content(fine, &[]);
            assert_eq!(misquotes(&before, &after, &picks), None, "{fine}");
        }
    }

    #[test]
    fn a_line_of_a_list_can_be_deleted() {
        let picks = [corpus_pick(false)];
        let before = content(
            "1. He was so tired that he slept.\n2. She was so tired that she left.",
            &[],
        );
        let deleted = content("1. She was so tired that she left.", &[]);
        assert_eq!(misquotes(&before, &deleted, &picks), None);
    }

    #[test]
    fn a_noted_corpus_sentence_keeps_its_words() {
        let picks = [corpus_pick(true)];
        let mark = "（CK, Tatoeba #1, CC BY 2.0 FR）";
        let before = content(&format!("He was so tired that he slept.{mark}"), &[]);
        let changed = content(&format!("Tom slept.{mark}"), &[]);
        assert_eq!(misquotes(&before, &changed, &picks), Some(MSG_REWORDED));
    }

    #[test]
    fn a_phrases_corpus_sentence_keeps_its_words() {
        use crate::worksheet::{Chosen, Scaffold, Settings, WordStep};
        let with = |lines: &str| {
            let mut c = content("", &[]);
            c.blocks[0].word_step = Some(WordStep::Chunks);
            c.blocks[0].scaffolds = vec![Scaffold {
                content: lines.to_string(),
                ..Scaffold::default()
            }];
            c.chosen = Some(Chosen {
                settings: Settings {
                    output: Output::Vocabulary,
                    ..Settings::default()
                },
                ..Chosen::default()
            });
            c
        };
        let line = "depend on — I depend on you.（CK, Tatoeba #1, CC BY 2.0 FR）";
        let before = with(line);
        let changed = with(&line.replace("on you", "on him"));
        assert_eq!(rewrites_a_quote(&before, &changed), Some(MSG_REWORDED));
        for fine in [
            "",
            "depend on somebody — I depend on you.（CK, Tatoeba #1, CC BY 2.0 FR）",
        ] {
            assert_eq!(rewrites_a_quote(&before, &with(fine)), None, "{fine}");
        }
    }
}
