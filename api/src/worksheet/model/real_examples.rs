//! Real examples the teacher picked for a sheet (歷屆試題例句, #643): a sentence or a whole
//! question of an exam paper, with where it is from. The client names them; only the server
//! fills in the source (`worksheet::exam_sentences`).

use serde::{Deserialize, Serialize};

use super::Item;

/// Most picks of a 句型學習單 and of a 單字學習單.
pub const MAX_PATTERN_PICKS: usize = 6;
pub const MAX_WORD_PICKS: usize = 20;
/// Printed with a question we have no key for.
pub const MSG_NO_KEY: &str = "考題沒有附答案，請看公布的參考答案。";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExampleKind {
    #[default]
    Sentence,
    /// The whole question with its options.
    Question,
}

/// Where real examples come from; VOA sentences (#644) will be another.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RealSource {
    #[default]
    Exam,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RealExample {
    pub material_id: i64,
    /// Verbatim from the paper.
    pub text: String,
    pub kind: ExampleKind,
    /// The sentence has a gap students must fill.
    pub blank: bool,
    /// What is printed: 「114 統測」.
    pub label: String,
    /// For the teacher only: 「第 12 題」, or "".
    pub no: String,
    /// The word it was picked for; `None` for a pattern.
    pub word: Option<String>,
    pub source: RealSource,
}

/// A label as printed directly after the sentence.
pub fn source_mark(label: &str) -> String {
    format!("（{label}）")
}

/// A question's stem and its options (A)–(D), when its text splits cleanly into them.
pub fn split_options(text: &str) -> Option<(&str, Vec<&str>)> {
    let mut marks: Vec<(usize, usize, char)> = Vec::new();
    for (at, open) in text.match_indices(['(', '（']) {
        let mut rest = text[at + open.len()..].chars();
        let (Some(letter @ 'A'..='E'), Some(close @ (')' | '）'))) = (rest.next(), rest.next())
        else {
            continue;
        };
        marks.push((at, at + open.len() + 1 + close.len_utf8(), letter));
    }
    if !marks.iter().map(|m| m.2).eq(['A', 'B', 'C', 'D']) {
        return None;
    }
    let stem = text[..marks[0].0].trim();
    let options: Vec<&str> = (0..4)
        .map(|i| {
            let end = marks.get(i + 1).map_or(text.len(), |m| m.0);
            text[marks[i].1..end].trim()
        })
        .collect();
    (!stem.is_empty() && options.iter().all(|o| !o.is_empty())).then_some((stem, options))
}

impl RealExample {
    /// The same pick: paper, text and word.
    pub fn same_pick(&self, other: &RealExample) -> bool {
        let word = |e: &RealExample| e.word.as_ref().map(|w| w.to_lowercase());
        self.material_id == other.material_id
            && self.text == other.text
            && word(self) == word(other)
    }

    /// The options of a question that splits into them.
    pub fn choices(&self) -> Option<(&str, Vec<&str>)> {
        (self.kind == ExampleKind::Question)
            .then(|| split_options(&self.text))
            .flatten()
    }

    /// The piece of the text a sheet prints as it is: the stem of a choice question, else all.
    pub fn quote(&self) -> &str {
        self.choices().map_or(self.text.as_str(), |(stem, _)| stem)
    }

    /// Whether `item` quotes this example with its source.
    pub fn quoted_by(&self, item: &Item) -> bool {
        item.prompt.contains(self.quote()) && item.prompt.contains(&source_mark(&self.label))
    }

    /// 「114 統測 第 12 題」.
    pub fn full_source(&self) -> String {
        if self.no.is_empty() {
            self.label.clone()
        } else {
            format!("{} {}", self.label, self.no)
        }
    }
}

/// The stored picks that still hold: a new pattern leaves the old one's behind.
pub fn still_hold(picks: &[RealExample], same_pattern: bool) -> Vec<RealExample> {
    picks
        .iter()
        .filter(|e| same_pattern || e.word.is_some())
        .cloned()
        .collect()
}

/// The picks as stored: each once, a word's under its current spelling (a word no longer taught
/// drops its picks), within the limits.
pub fn normalise_examples(
    picks: &[RealExample],
    words: &[String],
) -> Result<Vec<RealExample>, String> {
    let mut out: Vec<RealExample> = Vec::new();
    for pick in picks {
        let mut pick = pick.clone();
        if let Some(word) = &pick.word {
            let typed = word.trim().replace('’', "'");
            let Some(word) = words.iter().find(|w| w.eq_ignore_ascii_case(&typed)) else {
                continue;
            };
            pick.word = Some(word.clone());
        }
        if !out.iter().any(|o| o.same_pick(&pick)) {
            out.push(pick);
        }
    }
    let of_words = out.iter().filter(|e| e.word.is_some()).count();
    for (count, most) in [
        (of_words, MAX_WORD_PICKS),
        (out.len() - of_words, MAX_PATTERN_PICKS),
    ] {
        if count > most {
            return Err(format!("最多選 {most} 句歷屆試題。"));
        }
    }
    Ok(out)
}
