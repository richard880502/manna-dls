//! The teacher's 出題選項 of a prep session ([`SessionOptions`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::objectives::TeacherObjectives;
use crate::worksheet::{Bloom, Output};
use crate::worksheet::{PatternAsk, PictureAsk, RealExample, Settings, SettingsPatch, WordExtra};

/// A list that may also be sent as `null` (taken as empty).
fn null_as_empty<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

/// 出題選項 of a session (`POST` / `PATCH /api/prep-sessions`, echoed as `PrepSession.options`):
/// passed into every worksheet the session makes, as the worksheet settings of the same names.
/// Absent keys are not set (and not serialised): all six levels, the output's default count,
/// the formats that suit each level, no objective.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SessionOptions {
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub bloom: Vec<Bloom>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_counts: Option<BTreeMap<Bloom, i32>>,
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub answer_formats: Vec<String>,
    /// 內容目標 (≤300, one objective per line). A session stored before the two fields existed
    /// has one `objective`: it is read as the 內容目標.
    #[serde(skip_serializing_if = "Option::is_none", alias = "objective")]
    pub content_objective: Option<String>,
    /// 語言目標 (≤300, one objective per line).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language_objective: Option<String>,
    /// 只選要用的段落: the ids of the session material's paragraphs every turn works with
    /// (empty = all of them). The material itself is never changed by it.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub paragraph_ids: Vec<String>,
    /// 「需要配圖」: the places of the session's worksheets that need a picture.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub pictures: Vec<PictureAsk>,
    /// 單字學習單: the words to teach (1–12).
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub words: Vec<String>,
    /// 單字學習單: 加選活動.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub word_extras: Vec<WordExtra>,
    /// 句型學習單: the pattern and its rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<PatternAsk>,
    /// 單字／句型學習單: the exam sentences picked (stored resolved).
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "null_as_empty"
    )]
    pub real_examples: Vec<RealExample>,
}

impl SessionOptions {
    /// Checked with the worksheet settings' own rules (fixed labels, 3–30 questions, 0–12 per
    /// level and 3–30 in all, objectives of at most 300 characters) and put in their order:
    /// levels in Bloom order without duplicates, formats in label order, every objective line
    /// trimmed (empty is none).
    pub fn normalised(&self) -> Result<SessionOptions, String> {
        let s = Settings {
            answer_formats: self.answer_formats.clone(),
            bloom: self.bloom.clone(),
            question_count: self.question_count,
            bloom_counts: self.bloom_counts.clone(),
            content_objective: self.content_objective.clone(),
            language_objective: self.language_objective.clone(),
            pictures: self.pictures.clone(),
            words: self.words.clone(),
            word_extras: self.word_extras.clone(),
            pattern: self.pattern.clone(),
            real_examples: self.real_examples.clone(),
            ..Settings::default()
        }
        .normalised()?;
        Ok(SessionOptions {
            bloom: s.bloom,
            question_count: s.question_count,
            bloom_counts: s.bloom_counts,
            answer_formats: s.answer_formats,
            content_objective: s.content_objective,
            language_objective: s.language_objective,
            paragraph_ids: crate::worksheet::material::clean_selection(&self.paragraph_ids)?
                .unwrap_or_default(),
            pictures: s.pictures,
            words: s.words,
            word_extras: s.word_extras,
            pattern: s.pattern,
            real_examples: s.real_examples,
        })
    }

    /// The teacher's 內容目標 and 語言目標, one line per objective.
    pub fn teacher_objectives(&self) -> TeacherObjectives {
        TeacherObjectives::from_fields(
            self.content_objective.as_deref(),
            self.language_objective.as_deref(),
        )
    }

    /// The partial settings of a worksheet the session makes: `output` (none for the full
    /// worksheet) and the options that are set. An assessment keeps its own answer formats
    /// (`with_formats = false`). `None` when there is nothing to set.
    pub fn settings_patch(
        &self,
        output: Option<Output>,
        with_formats: bool,
    ) -> Option<SettingsPatch> {
        // The words belong to the 單字學習單 alone.
        let vocabulary = output == Some(Output::Vocabulary);
        let pattern = (output == Some(Output::Pattern))
            .then(|| self.pattern.clone().map(Some))
            .flatten();
        // A word's picks are for the 單字學習單, the others for the 句型學習單.
        let picks: Vec<RealExample> = self
            .real_examples
            .iter()
            .filter(|e| match output {
                Some(Output::Vocabulary) => e.word.is_some(),
                Some(Output::Pattern) => e.word.is_none(),
                _ => false,
            })
            .cloned()
            .collect();
        let patch = SettingsPatch {
            output,
            bloom: (!self.bloom.is_empty()).then(|| self.bloom.clone()),
            question_count: self.question_count.map(Some),
            bloom_counts: self.bloom_counts.clone().map(Some),
            answer_formats: (with_formats && !self.answer_formats.is_empty())
                .then(|| self.answer_formats.clone()),
            content_objective: self.content_objective.clone().map(Some),
            language_objective: self.language_objective.clone().map(Some),
            pictures: (!self.pictures.is_empty()).then(|| self.pictures.clone()),
            words: (vocabulary && !self.words.is_empty()).then(|| self.words.clone()),
            word_extras: (vocabulary && !self.word_extras.is_empty())
                .then(|| self.word_extras.clone()),
            pattern,
            real_examples: (!picks.is_empty()).then_some(picks),
            ..SettingsPatch::default()
        };
        (patch != SettingsPatch::default()).then_some(patch)
    }
}
