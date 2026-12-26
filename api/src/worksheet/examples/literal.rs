//! 本義和比喻義 (#687) · meta-models/Muse-Glimmer-1.5-30B

use std::collections::HashSet;

use super::{corpus, hidden};

const DATA: &str = include_str!("../../../data/literal.tsv");

#[derive(Debug, Default, Clone, PartialEq)]
pub struct LiteralPairs {
    pub pairs: Vec<MeaningPair>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeaningPair {
    pub word: String,
    pub literal: String,
    pub metaphor: String,
    pub link: String,
}

impl LiteralPairs {
    pub fn notice(&self) -> Option<String> {
        if self.skipped.is_empty() {
            return None;
        }
        let quoted = self
            .skipped
            .iter()
            .map(|word| format!("「{word}」"))
            .collect::<Vec<_>>()
            .join("、");
        Some(format!(
            "本義和比喻義：沒有查到{quoted}的常用比喻義，這次先跳過。"
        ))
    }
}

pub async fn prepare(db: &sqlx::PgPool, words: &[String]) -> crate::error::AppResult<LiteralPairs> {
    let hidden_keys = hidden::keys(db).await?;
    let words = words.to_vec();
    super::off_thread(move || build(&words, &hidden_keys)).await
}

struct Row<'a> {
    lemma: &'a str,
    literal_key: &'a str,
    metaphor_key: &'a str,
    literal_fallback: &'a str,
    metaphor_fallback: &'a str,
    link: &'a str,
}

/// The two synset IDs in each row are the offline review trail (research/literal).
fn parse_rows() -> Vec<Row<'static>> {
    DATA.lines()
        .filter_map(|line| {
            if line.trim().is_empty() || line.starts_with('#') {
                return None;
            }
            let cols = line.split('\t').collect::<Vec<_>>();
            if let [
                lemma,
                _,
                _,
                literal_key,
                metaphor_key,
                literal_fallback,
                metaphor_fallback,
                link,
            ] = cols.as_slice()
            {
                Some(Row {
                    lemma,
                    literal_key,
                    metaphor_key,
                    literal_fallback,
                    metaphor_fallback,
                    link,
                })
            } else {
                None
            }
        })
        .collect()
}

fn build(words: &[String], hidden: &HashSet<String>) -> LiteralPairs {
    let entries = parse_rows();
    let mut result = LiteralPairs::default();
    for word in words {
        let Some(row) = entries
            .iter()
            .find(|row| row.lemma.eq_ignore_ascii_case(word))
        else {
            result.skipped.push(word.clone());
            continue;
        };
        result.pairs.push(MeaningPair {
            word: word.clone(),
            literal: sentence(row.literal_key, row.literal_fallback, word, hidden),
            metaphor: sentence(row.metaphor_key, row.metaphor_fallback, word, hidden),
            link: row.link.to_owned(),
        });
    }
    result
}

fn sentence(key: &str, fallback: &str, word: &str, hidden: &HashSet<String>) -> String {
    if key != "-" {
        if let Some(text) = corpus::text_of(key) {
            let pick = crate::worksheet::RealExample {
                source: corpus::source_of(key),
                text,
                key: key.into(),
                note: true,
                word: Some(word.to_owned()),
                ..crate::worksheet::RealExample::default()
            };
            if let Some(example) = corpus::found(&pick, None, None, hidden) {
                return format!("{}{}", example.text, example.mark());
            }
        }
    }
    format!("{fallback}（AI 編寫）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn literal_data_parsed_once_unique_synsets_and_link() {
        let lines: Vec<_> = DATA
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect();
        let rows = parse_rows();
        assert_eq!(lines.len(), rows.len());
        assert!(lines.iter().all(|l| l.split('\t').count() == 8));
        let mut seen = HashSet::new();
        for (line, row) in lines.iter().zip(&rows) {
            let cols: Vec<_> = line.split('\t').collect();
            assert!(!cols[1].is_empty() && !cols[2].is_empty() && cols[1] != cols[2]);
            assert!(!row.lemma.is_empty() && row.lemma == row.lemma.to_ascii_lowercase());
            assert!(seen.insert(row.lemma));
            assert!(!row.link.is_empty());
        }
    }
    #[test]
    fn literal_keys_resolve_and_hide_falls_back() {
        for row in parse_rows() {
            for (key, fb) in [
                (row.literal_key, row.literal_fallback),
                (row.metaphor_key, row.metaphor_fallback),
            ] {
                if key == "-" {
                    continue;
                }
                let got = sentence(key, "__FB__", row.lemma, &HashSet::new());
                assert!(
                    !got.ends_with("（AI 編寫）") && !got.contains("__FB__"),
                    "{key}"
                );
                let mut hidden = HashSet::new();
                hidden.insert(key.to_owned());
                assert_eq!(
                    sentence(key, fb, row.lemma, &hidden),
                    format!("{fb}（AI 編寫）")
                );
            }
        }
    }
    #[test]
    fn literal_consume_case_insensitive_and_unknown_skipped() {
        let out = build(&["Consume".into(), "zzunknown".into()], &HashSet::new());
        assert_eq!(out.pairs.len(), 1);
        assert_eq!(out.pairs[0].word, "Consume");
        assert_eq!(out.skipped, ["zzunknown".to_string()]);
        assert!(out.notice().unwrap().contains("zzunknown"));
    }
}
