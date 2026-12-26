//! 自己找規則 (句型學習單, #642): before the last page nothing the student reads may tell the
//! rule. One check, [`LeakRule::gives_away`], used when the sheet is generated, when a block is
//! made again, when Manna changes it and when it is differentiated. The teacher's own typing is
//! never refused.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::text::collapse_ws;
use crate::worksheet::{Block, Content, PatternApproach, PatternAsk, PatternMemo, PatternStep};

/// Said when a change by Manna would tell the rule.
pub const MSG_WOULD_TELL: &str =
    "這樣改會先告訴學生句型，和「自己找規則」的做法衝突。可以改在「The Rule」那一頁寫。";

/// Grammar notation: a word followed by 「 + 」, and 「S+V」 or 「so+adj.」 without spaces.
static NOTATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)[a-z.)\]]\s+\+(\s|$)",
        r"|[a-z.)\]]\s*\+\s*(s|v|o|n|be|aux|adj|adv|noun|verb|clause|v-?ing|to-?v|p\.?p|that)\b",
        r"|句型",
    ))
    .expect("valid regex")
});

/// Single words too ordinary to say anything about a pattern on their own.
pub(super) const ORDINARY: [&str; 14] = [
    "a", "an", "the", "to", "of", "so", "as", "if", "that", "which", "what", "when", "how", "be",
];

/// Lower case, straight apostrophes, one space.
fn norm(text: &str) -> String {
    collapse_ws(&text.replace('’', "'").replace('…', "...")).to_lowercase()
}

/// A pattern or name as it would stand in a text: without the dots and stops around it.
fn needle(text: &str) -> String {
    norm(text)
        .trim_matches(|c: char| c.is_whitespace() || ".。!?,;:\"".contains(c))
        .to_string()
}

/// Whether `piece` stands in `text` as whole words (a plural 「s」 allowed).
fn stands_in(piece: &str, text: &str) -> bool {
    !piece.is_empty()
        && text.match_indices(piece).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let rest = &text[at + piece.len()..];
            let rest = rest.strip_prefix('s').unwrap_or(rest);
            !before.is_some_and(char::is_alphanumeric)
                && !rest.chars().next().is_some_and(char::is_alphanumeric)
        })
}

/// What would give one sheet's rule away.
#[derive(Debug, Clone, Default)]
pub struct LeakRule {
    needles: Vec<String>,
    /// The sheet's sentences, which may of course show the pattern: longest first.
    sentences: Vec<String>,
}

impl LeakRule {
    pub fn new<'a>(
        ask: &PatternAsk,
        names: &[String],
        sentences: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let mut needles: Vec<String> = [&ask.pattern, &ask.form]
            .into_iter()
            .map(|s| needle(s))
            .filter(|n| !ORDINARY.contains(&n.as_str()))
            .chain(names.iter().map(|n| needle(n)))
            .filter(|n| n.chars().count() > 1)
            .collect();
        needles.dedup();
        let mut sentences: Vec<String> = sentences
            .into_iter()
            .map(norm)
            .filter(|s| !s.is_empty())
            .collect();
        sentences.sort_by_key(|s| std::cmp::Reverse(s.len()));
        LeakRule { needles, sentences }
    }

    /// The rule of a saved sheet; `None` unless its students find the rule themselves.
    pub fn of(content: &Content) -> Option<LeakRule> {
        let chosen = content.chosen.as_ref()?;
        let memo = chosen.pattern_memo.clone().unwrap_or_default();
        LeakRule::of_sheet(chosen.settings.pattern.as_ref()?, &memo)
    }

    /// The same of a sheet made with `ask` that shows what `memo` holds.
    pub fn of_sheet(ask: &PatternAsk, memo: &PatternMemo) -> Option<LeakRule> {
        if ask.approach != PatternApproach::Discover {
            return None;
        }
        let sentences = memo
            .examples
            .iter()
            .map(|e| e.text.as_str())
            .chain(ask.examples.iter().map(String::as_str))
            .chain(std::iter::once(memo.contrast.as_str()));
        Some(LeakRule::new(ask, &memo.names, sentences))
    }

    /// Whether `text` tells the pattern, its form, one of its names or grammar notation.
    pub fn gives_away(&self, text: &str) -> bool {
        let mut t = norm(text);
        for s in &self.sentences {
            t = t.replace(s.as_str(), " ");
        }
        NOTATION.is_match(&t) || self.needles.iter().any(|n| stands_in(n, &t))
    }

    /// The student's texts before the rule that give it away, as (block id, text).
    fn leaks(&self, content: &Content) -> HashSet<(String, String)> {
        before_rule(content)
            .flat_map(|b| {
                student_texts(b)
                    .into_iter()
                    .filter(|t| self.gives_away(t))
                    .map(|t| (b.id.clone(), t.to_string()))
            })
            .collect()
    }

    /// Whether `after` tells something `before` did not.
    pub fn adds_leak(&self, before: &Content, after: &Content) -> bool {
        !self.leaks(after).is_subset(&self.leaks(before))
    }
}

/// The blocks a student reads before comparing with the rule: the steps before it, and any
/// other block printed above the first practice.
pub fn before_rule(content: &Content) -> impl Iterator<Item = &Block> {
    let practice = content
        .blocks
        .iter()
        .position(|b| b.enabled && b.pattern_step == Some(PatternStep::Practice))
        .unwrap_or(content.blocks.len());
    content
        .blocks
        .iter()
        .enumerate()
        .filter(move |(i, b)| {
            b.enabled
                && match b.pattern_step {
                    Some(step) => step.before_rule(),
                    None => *i < practice,
                }
        })
        .map(|(_, b)| b)
}

/// Every text of a block the student version may print, in any level.
pub fn student_texts(b: &Block) -> Vec<&str> {
    let mut out: Vec<&str> = vec![&b.title, &b.instructions];
    for s in &b.scaffolds {
        out.extend(s.heading.as_deref());
        out.push(&s.content);
        out.extend(s.steps.iter().map(String::as_str));
        out.extend(
            s.bank
                .iter()
                .flat_map(|k| k.words.iter().map(|w| w.word.as_str())),
        );
    }
    for i in &b.items {
        out.extend([i.prompt.as_str(), i.hint.as_str(), i.frame.as_str()]);
        out.extend(i.options.iter().map(String::as_str));
        for t in &i.tiers {
            out.extend([t.prompt.as_str(), t.share.as_str()]);
            out.extend(
                t.options
                    .iter()
                    .chain(&t.support)
                    .chain(&t.word_bank)
                    .chain(&t.start)
                    .map(String::as_str),
            );
        }
        if let Some(table) = &i.table {
            out.extend(
                table
                    .columns
                    .iter()
                    .chain(&table.row_labels)
                    .map(String::as_str),
            );
        }
        if let Some(o) = &i.organizer {
            out.extend([o.title.as_str(), o.center.as_str()]);
            out.extend(o.sections.iter().map(|s| s.label.as_str()));
        }
    }
    for g in &b.glosses {
        out.extend([g.word.as_str(), g.definition_en.as_str()]);
    }
    for v in &b.vocabulary {
        out.extend([v.word.as_str(), v.definition.as_str()]);
    }
    out.retain(|t| !t.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> LeakRule {
        let ask = PatternAsk {
            pattern: "used to + V".to_string(),
            form: "used to + base verb".to_string(),
            ..PatternAsk::default()
        };
        LeakRule::new(
            &ask,
            &["past habit".to_string()],
            ["I used to + V here.", "I used to swim."],
        )
    }

    #[test]
    fn the_pattern_its_names_and_notation_give_it_away() {
        let r = rule();
        for text in [
            "Use USED TO + V here.",
            "This is about past habits.",
            "Write S + V.",
            "Look: had + p.p.",
            "Put adj. + noun.",
            "Write so+adj.+that.",
            "找出這個句型",
        ] {
            assert!(r.gives_away(text), "{text}");
        }
        for text in [
            "Which words do you see in every sentence?",
            "\"I used to swim.\" What does it say?",
            "Is 2 more than 1?",
            "Did she get an A+ in English?",
            "I usedto it.",
        ] {
            assert!(!r.gives_away(text), "{text}");
        }
    }

    // What Manna's changes and 逐區修改 are held to.
    #[test]
    fn a_change_is_refused_only_when_it_tells_something_new() {
        let mut before = Content {
            blocks: vec![Block {
                id: "look".to_string(),
                instructions: "Look at these sentences.".to_string(),
                pattern_step: Some(PatternStep::Look),
                ..Block::default()
            }],
            ..Content::default()
        };
        let r = rule();
        let mut after = before.clone();
        after.blocks[0].instructions = "Find used to + V here.".to_string();
        assert!(r.adds_leak(&before, &after));
        // What the teacher typed herself stays and refuses nothing else.
        before = after.clone();
        after.blocks[0].title = "Look Closely".to_string();
        assert!(!r.adds_leak(&before, &after));
        // The rule's own page may say everything.
        after.blocks.push(Block {
            id: "rule".to_string(),
            instructions: "used to + V".to_string(),
            pattern_step: Some(PatternStep::Rule),
            ..Block::default()
        });
        assert!(!r.adds_leak(&before, &after));
    }

    #[test]
    fn one_ordinary_word_is_not_a_leak() {
        let ask = PatternAsk {
            pattern: "which".to_string(),
            ..PatternAsk::default()
        };
        assert!(!LeakRule::new(&ask, &[], []).gives_away("Which words do you see?"));
    }
}
