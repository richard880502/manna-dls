// Drafted with meta-models/Muse-Glimmer-1.5-30B (#687)
use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{json, Value};

use super::sheet_text::{flat, has_any_form, tidy};
use crate::ai::schema::{enum_of, obj, s_max};
use crate::text::contains_cjk;
use crate::vocabulary::{self, Lexicon};
use crate::wordnet;
use crate::worksheet::model::{SynonymChoice, SynonymReview};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawCandidate {
    pub word: String,
    pub meaning_zh: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawSynonym {
    pub word: String,
    pub meaning_zh: String,
    pub similar: Vec<RawCandidate>,
    pub opposite: Vec<RawCandidate>,
}

pub fn synonyms_schema(words: &[&str]) -> Value {
    let candidate = obj(vec![("word", s_max(40)), ("meaning_zh", s_max(20))]);
    let item = obj(vec![
        ("word", enum_of(words)),
        ("meaning_zh", s_max(20)),
        (
            "similar",
            json!({
                "type": "array",
                "maxItems": 2,
                "items": candidate.clone(),
            }),
        ),
        (
            "opposite",
            json!({
                "type": "array",
                "maxItems": 2,
                "items": candidate,
            }),
        ),
    ]);
    json!({
        "type": "array",
        "minItems": words.len(),
        "maxItems": words.len(),
        "items": item,
    })
}

fn clean_meaning(raw: &str) -> Option<String> {
    let cleaned = tidy(raw);
    if cleaned.chars().count() <= 20 && contains_cjk(&cleaned) {
        Some(cleaned)
    } else {
        None
    }
}

fn clean_candidate_word(raw: &str) -> Option<String> {
    crate::worksheet::normalise_words(&[tidy(raw)]).ok()?.pop()
}

fn collect_candidates(
    raw: &[RawCandidate],
    target: &str,
    forms: &[String],
    opposite: bool,
    seen: &mut HashSet<String>,
    problems: &mut Vec<String>,
) -> Vec<SynonymChoice> {
    let label = if opposite { "相反字" } else { "相似字" };
    let mut out = Vec::new();
    for candidate in raw {
        if out.len() >= 2 {
            problems.push(format!(
                "「{target}」的{label}「{}」超過上限",
                candidate.word.trim()
            ));
            continue;
        }
        let Some(word) = clean_candidate_word(&candidate.word) else {
            problems.push(format!(
                "「{target}」的{label}「{}」無效",
                candidate.word.trim()
            ));
            continue;
        };
        let Some(meaning_zh) = clean_meaning(&candidate.meaning_zh) else {
            problems.push(format!(
                "「{target}」的{label}「{}」無效",
                candidate.word.trim()
            ));
            continue;
        };
        if has_any_form(&word, forms) {
            problems.push(format!(
                "「{target}」的{label}「{}」無效",
                candidate.word.trim()
            ));
            continue;
        }
        let key = flat(&word);
        if !seen.insert(key) {
            problems.push(format!(
                "「{target}」的{label}「{}」重複",
                candidate.word.trim()
            ));
            continue;
        }
        let verified = wordnet::related(target, &word, opposite);
        out.push(SynonymChoice {
            word,
            meaning_zh,
            level: None,
            verified,
        });
    }
    out
}

pub fn check_synonyms(
    raw: &[RawSynonym],
    words: &[String],
    forms: &[String],
    problems: &mut Vec<String>,
) -> Option<Vec<SynonymReview>> {
    if raw.is_empty() {
        return None;
    }
    let mut reviews = Vec::with_capacity(words.len());
    for word in words {
        let Some(entry) = raw.iter().find(|entry| flat(&entry.word) == flat(word)) else {
            problems.push(format!("缺少「{word}」的同反義建議"));
            reviews.push(SynonymReview {
                word: word.clone(),
                ..Default::default()
            });
            continue;
        };
        let meaning_zh = match clean_meaning(&entry.meaning_zh) {
            Some(meaning) => meaning,
            None => {
                problems.push(format!("「{word}」的中文釋義無效"));
                String::new()
            }
        };
        let mut seen = HashSet::new();
        let similar = collect_candidates(&entry.similar, word, forms, false, &mut seen, problems);
        let opposite = collect_candidates(&entry.opposite, word, forms, true, &mut seen, problems);
        reviews.push(SynonymReview {
            word: word.clone(),
            meaning_zh,
            context: String::new(),
            level: None,
            similar,
            opposite,
        });
    }
    Some(reviews)
}

fn sort_relation(choices: &mut [SynonymChoice], target: Option<u8>) {
    choices.sort_by_key(|choice| {
        let level = choice.level.unwrap_or(u8::MAX);
        (level > target.unwrap_or(6), level, !choice.verified)
    });
}

pub fn rank(row: &mut SynonymReview, lex: Option<&Lexicon>) {
    if let Some(lex) = lex {
        for choice in row.similar.iter_mut().chain(row.opposite.iter_mut()) {
            choice.level = vocabulary::word_level(lex, &flat(&choice.word)).level;
        }
    }
    sort_relation(&mut row.similar, row.level);
    sort_relation(&mut row.opposite, row.level);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(word: &str, meaning_zh: &str) -> RawCandidate {
        RawCandidate {
            word: word.to_string(),
            meaning_zh: meaning_zh.to_string(),
        }
    }

    fn entry(
        word: &str,
        meaning_zh: &str,
        similar: Vec<RawCandidate>,
        opposite: Vec<RawCandidate>,
    ) -> RawSynonym {
        RawSynonym {
            word: word.to_string(),
            meaning_zh: meaning_zh.to_string(),
            similar,
            opposite,
        }
    }

    fn choice(word: &str, level: Option<u8>, verified: bool) -> SynonymChoice {
        SynonymChoice {
            word: word.to_string(),
            meaning_zh: "測試".to_string(),
            level,
            verified,
        }
    }

    #[test]
    fn empty_raw_returns_none() {
        let mut problems = Vec::new();
        assert!(check_synonyms(
            &[],
            &["happy".to_string()],
            &["happy".to_string()],
            &mut problems
        )
        .is_none());
    }

    #[test]
    fn missing_target_still_gets_review() {
        let raw = vec![entry("happy", "開心的", Vec::new(), Vec::new())];
        let words = vec!["happy".to_string(), "sad".to_string()];
        let forms = words.clone();
        let mut problems = Vec::new();
        let reviews = check_synonyms(&raw, &words, &forms, &mut problems).expect("reviews");
        assert_eq!(reviews.len(), 2);
        assert_eq!(reviews[1].word, "sad");
        assert!(reviews[1].similar.is_empty());
        assert!(reviews[1].opposite.is_empty());
        assert_eq!(problems.len(), 1);
        assert!(problems.iter().any(|problem| problem.contains("sad")));
    }

    #[test]
    fn empty_arrays_have_no_problems() {
        let raw = vec![entry("happy", "開心的", Vec::new(), Vec::new())];
        let mut problems = Vec::new();
        let reviews = check_synonyms(
            &raw,
            &["happy".to_string()],
            &["happy".to_string()],
            &mut problems,
        )
        .expect("reviews");
        assert!(problems.is_empty());
        assert_eq!(reviews[0].meaning_zh, "開心的");
        assert!(reviews[0].context.is_empty());
        assert_eq!(reviews[0].level, None);
    }

    #[test]
    fn invalid_target_meaning_becomes_empty() {
        let raw = vec![entry("happy", "happy", Vec::new(), Vec::new())];
        let mut problems = Vec::new();
        let reviews = check_synonyms(
            &raw,
            &["happy".to_string()],
            &["happy".to_string()],
            &mut problems,
        )
        .expect("reviews");
        assert!(reviews[0].meaning_zh.is_empty());
        assert!(!problems.is_empty());
    }

    #[test]
    fn malformed_candidates_are_discarded() {
        let raw = vec![entry(
            "happy",
            "開心的",
            vec![
                candidate("hello!", "你好"),
                candidate("one two three four five", "太多"),
                candidate("good", "good"),
            ],
            Vec::new(),
        )];
        let mut problems = Vec::new();
        let reviews = check_synonyms(
            &raw,
            &["happy".to_string()],
            &["happy".to_string()],
            &mut problems,
        )
        .expect("reviews");
        assert!(reviews[0].similar.is_empty());
        assert_eq!(problems.len(), 3);
    }

    #[test]
    fn cross_relation_duplicate_is_discarded() {
        let raw = vec![entry(
            "large",
            "大的",
            vec![candidate("Big", "大的")],
            vec![candidate("big", "大的")],
        )];
        let mut problems = Vec::new();
        let reviews = check_synonyms(
            &raw,
            &["large".to_string()],
            &["large".to_string()],
            &mut problems,
        )
        .expect("reviews");
        assert_eq!(reviews[0].similar.len(), 1);
        assert!(reviews[0].opposite.is_empty());
        assert!(!problems.is_empty());
    }

    #[test]
    fn at_most_two_per_relation() {
        let raw = vec![entry(
            "happy",
            "開心的",
            vec![
                candidate("joyful", "快樂的"),
                candidate("cheerful", "快樂的"),
                candidate("glad", "快樂的"),
            ],
            Vec::new(),
        )];
        let mut problems = Vec::new();
        let reviews = check_synonyms(
            &raw,
            &["happy".to_string()],
            &["happy".to_string()],
            &mut problems,
        )
        .expect("reviews");
        assert_eq!(reviews[0].similar.len(), 2);
        assert!(!problems.is_empty());
    }

    #[test]
    fn rank_orders_lower_before_higher_before_unlisted_and_keeps_context() {
        use crate::vocabulary::LexiconRow;
        let lex = Lexicon::new(
            "fixture",
            [
                LexiconRow {
                    word: "possible".into(),
                    level: Some(1),
                    pos: "adj.".into(),
                    kind: "word".into(),
                    appendix_category: String::new(),
                },
                LexiconRow {
                    word: "feasible".into(),
                    level: Some(5),
                    pos: "adj.".into(),
                    kind: "word".into(),
                    appendix_category: String::new(),
                },
            ],
        );
        let mut review = SynonymReview {
            level: Some(3),
            context: "It is possible to try again.".into(),
            similar: vec![
                SynonymChoice {
                    word: "unlisted".into(),
                    ..Default::default()
                },
                SynonymChoice {
                    word: "feasible".into(),
                    verified: true,
                    ..Default::default()
                },
                SynonymChoice {
                    word: "possible".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        rank(&mut review, Some(&lex));
        let words: Vec<_> = review
            .similar
            .iter()
            .map(|choice| choice.word.as_str())
            .collect();
        assert_eq!(words, ["possible", "feasible", "unlisted"]);
        assert_eq!(review.context, "It is possible to try again.");
    }

    #[test]
    fn rank_orders_by_level_then_verified() {
        let mut row = SynonymReview {
            word: "test".to_string(),
            meaning_zh: "測試".to_string(),
            context: String::new(),
            level: Some(2),
            similar: vec![
                choice("b", Some(2), false),
                choice("c", Some(1), false),
                choice("a", Some(1), true),
            ],
            opposite: Vec::new(),
        };
        rank(&mut row, None);
        let words: Vec<&str> = row
            .similar
            .iter()
            .map(|choice| choice.word.as_str())
            .collect();
        assert_eq!(words, ["a", "c", "b"]);
    }

    #[test]
    fn schema_counts_words() {
        let schema = synonyms_schema(&["happy", "sad"]);
        assert_eq!(schema["type"], json!("array"));
        assert_eq!(schema["minItems"], json!(2));
        assert_eq!(schema["maxItems"], json!(2));
    }
}
