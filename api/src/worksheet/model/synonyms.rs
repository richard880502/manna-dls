// Drafted with meta-models/Muse-Glimmer-1.5-30B (#687)
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynonymChoice {
    pub word: String,
    pub meaning_zh: String,
    pub level: Option<u8>,
    pub verified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynonymReview {
    pub word: String,
    pub meaning_zh: String,
    pub context: String,
    pub level: Option<u8>,
    pub similar: Vec<SynonymChoice>,
    pub opposite: Vec<SynonymChoice>,
}

fn validate_level(level: Option<u8>) -> Result<(), String> {
    if level.is_some_and(|l| !(1..=6).contains(&l)) {
        return Err("級數必須介於 1 到 6。".to_string());
    }
    Ok(())
}

fn validate_choice(choice: &SynonymChoice) -> Result<(), String> {
    if choice.word.trim().is_empty() {
        return Err("建議詞不可空白".to_string());
    }
    if choice.word.chars().count() > 40 {
        return Err("建議詞長度不得超過 40 字".to_string());
    }
    if choice.meaning_zh.trim().is_empty() {
        return Err("建議詞釋義不可空白".to_string());
    }
    if choice.meaning_zh.chars().count() > 20 {
        return Err("建議詞釋義長度不得超過 20 字".to_string());
    }
    validate_level(choice.level)
}

pub(super) fn validate_synonyms(rows: &[SynonymReview]) -> Result<(), String> {
    if rows.is_empty() {
        return Err("詞彙數量至少為 1 個".to_string());
    }
    if rows.len() > super::MAX_SHEET_WORDS {
        return Err(format!("詞彙數量不得超過 {} 個", super::MAX_SHEET_WORDS));
    }
    for row in rows {
        if row.word.trim().is_empty() {
            return Err("目標詞不可空白".to_string());
        }
        if row.word.chars().count() > super::SHEET_WORD_CHARS {
            return Err(format!("目標詞長度不得超過 {} 字", super::SHEET_WORD_CHARS));
        }
        if row.meaning_zh.chars().count() > 20 {
            return Err("目標詞釋義長度不得超過 20 字".to_string());
        }
        if row.context.chars().count() > 1000 {
            return Err("例句長度不得超過 1000 字".to_string());
        }
        validate_level(row.level)?;
        if row.similar.len() > 2 {
            return Err("相似字建議不可超過 2 個".to_string());
        }
        if row.opposite.len() > 2 {
            return Err("相反字建議不可超過 2 個".to_string());
        }
        for choice in row.similar.iter().chain(&row.opposite) {
            validate_choice(choice)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice() -> SynonymChoice {
        SynonymChoice {
            word: "happy".to_string(),
            meaning_zh: "開心的".to_string(),
            level: Some(2),
            verified: false,
        }
    }

    fn review() -> SynonymReview {
        SynonymReview {
            word: "glad".to_string(),
            meaning_zh: "高興的".to_string(),
            context: "I am glad.".to_string(),
            level: Some(2),
            similar: vec![choice()],
            opposite: vec![],
        }
    }

    #[test]
    fn valid() {
        assert!(validate_synonyms(&[review()]).is_ok());
    }

    #[test]
    fn empty_rows() {
        assert!(validate_synonyms(&[]).is_err());
    }

    #[test]
    fn invalid_level() {
        let mut row = review();
        row.level = Some(7);
        assert!(validate_synonyms(&[row]).is_err());
    }

    #[test]
    fn too_many_similar() {
        let mut row = review();
        row.similar = vec![choice(), choice(), choice()];
        assert!(validate_synonyms(&[row]).is_err());
    }

    #[test]
    fn long_suggestion_meaning() {
        let mut row = review();
        row.similar[0].meaning_zh = "好".repeat(21);
        assert!(validate_synonyms(&[row]).is_err());
    }

    #[test]
    fn empty_target_word() {
        let mut row = review();
        row.word = " ".to_string();
        assert!(validate_synonyms(&[row]).is_err());
    }
}
