//! Real examples the teacher picked for a sheet (例句, #643 and #674): a sentence or a whole
//! question of an exam paper, or a sentence of a corpus, with where it is from. The client names
//! them; only the server fills in the source (`worksheet::examples`).

use serde::de::value::{Error as NameError, StrDeserializer};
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

/// The dataset a real example comes from.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RealSource {
    #[default]
    Exam,
    Tatoeba,
    Gum,
    GlobalVoices,
    Voa,
    Gutenberg,
}

impl RealSource {
    /// A sentence of a bundled corpus, not of an exam paper.
    pub fn is_corpus(self) -> bool {
        self != RealSource::Exam
    }

    /// What a dataset is called on the wire, in the data file and at the front of a key.
    pub fn name(self) -> &'static str {
        match self {
            RealSource::Exam => "exam",
            RealSource::Tatoeba => "tatoeba",
            RealSource::Gum => "gum",
            RealSource::GlobalVoices => "global_voices",
            RealSource::Voa => "voa",
            RealSource::Gutenberg => "gutenberg",
        }
    }

    pub fn named(name: &str) -> Option<RealSource> {
        RealSource::deserialize(StrDeserializer::<NameError>::new(name)).ok()
    }
}

/// Where a corpus sentence is from, and under which licence it may be shared.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Credit {
    pub site: String,
    pub title: Option<String>,
    pub author: String,
    pub url: String,
    pub licence: String,
    pub licence_url: Option<String>,
    /// The licence or the site asks for the source to be named.
    pub attribution: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RealExample {
    /// The paper; 0 for a corpus sentence.
    pub material_id: i64,
    /// Verbatim from its source.
    pub text: String,
    pub kind: ExampleKind,
    /// The sentence has a gap students must fill.
    pub blank: bool,
    /// The source as printed: 「114 統測」, or a corpus sentence's author and licence.
    pub label: String,
    /// For the teacher only: 「第 12 題」, or "".
    pub no: String,
    /// The word it was picked for; `None` for a pattern.
    pub word: Option<String>,
    pub source: RealSource,
    /// A corpus sentence's name; "" for an exam's.
    pub key: String,
    /// The teacher wants a corpus sentence's source printed; an exam's always is.
    pub note: bool,
    /// `None` for an exam.
    pub credit: Option<Credit>,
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
    /// The same pick: source, sentence and word, whether or not its source is noted.
    pub fn same_pick(&self, other: &RealExample) -> bool {
        let word = |e: &RealExample| e.word.as_ref().map(|w| w.to_lowercase());
        self.source == other.source
            && self.material_id == other.material_id
            && self.key == other.key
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

    /// The source a sheet prints, if it prints one: the one place that decides it.
    pub fn printed_source(&self) -> Option<&str> {
        (!self.source.is_corpus() || self.note).then_some(self.label.as_str())
    }

    /// What stands directly after the sentence on a sheet.
    pub fn mark(&self) -> String {
        self.printed_source().map(source_mark).unwrap_or_default()
    }

    /// Whether `item` quotes this example as a sheet prints it.
    pub fn quoted_by(&self, item: &Item) -> bool {
        item.prompt.contains(self.quote()) && item.prompt.contains(&self.mark())
    }

    /// 「114 統測 第 12 題」, or a corpus sentence's label and address.
    pub fn full_source(&self) -> String {
        if let Some(credit) = &self.credit {
            format!("{} {}", self.label, credit.url)
        } else if self.no.is_empty() {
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
            return Err(format!("最多選 {most} 句例句。"));
        }
    }
    Ok(out)
}
