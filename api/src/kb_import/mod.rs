//! CSV parsing for knowledge-base, vocabulary and teacher-case imports (no HTTP); the writes and
//! reads behind them are in [`apply`].

use std::collections::HashSet;

use serde::Deserialize;

use crate::auth;

pub(crate) mod apply;

pub(crate) const KNOWLEDGE_COLUMNS: [&str; 8] = [
    "item_code",
    "category",
    "school_track",
    "title",
    "content",
    "source_doc",
    "source_version",
    "source_page",
];
pub(crate) const CASE_COLUMNS: [&str; 7] = [
    "case_code",
    "school_track",
    "grade",
    "topic",
    "summary",
    "details",
    "approved",
];

pub(crate) const VOCABULARY_COLUMNS: [&str; 10] = [
    "word",
    "headword",
    "level",
    "pos",
    "kind",
    "appendix_category",
    "list_version",
    "source_doc",
    "source_page",
    "source_sha256",
];

fn bool_cell<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let s = String::deserialize(d)?;
    parse_bool_cell(&s)
        .ok_or_else(|| serde::de::Error::custom(format!("「{s}」不是 true 或 false")))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct KnowledgeRow {
    pub item_code: String,
    pub category: String,
    pub school_track: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub source_doc: String,
    #[serde(default)]
    pub source_version: String,
    #[serde(default)]
    pub source_page: String,
    /// The code as printed in the source (e.g. `3-Ⅴ-7`); `item_code` is the unique import code.
    #[serde(default)]
    pub official_code: String,
    /// `learning_performance` (學習表現) | `learning_content` (學習內容) | empty.
    #[serde(default)]
    pub item_kind: String,
    #[serde(default)]
    pub strand: String,
    #[serde(default)]
    pub strand_name: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default, deserialize_with = "bool_cell")]
    pub advanced: bool,
    #[serde(default, deserialize_with = "bool_cell")]
    pub recurring: bool,
    /// SHA-256 of the source document (not of the CSV); empty when the CSV has no such column.
    #[serde(default)]
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct VocabularyRow {
    pub word: String,
    pub headword: String,
    /// 1–6; empty for appendix words.
    pub level: Option<i16>,
    #[serde(default)]
    pub pos: String,
    pub kind: String,
    #[serde(default)]
    pub appendix_category: String,
    pub list_version: String,
    #[serde(default)]
    pub source_doc: String,
    #[serde(default)]
    pub source_page: String,
    #[serde(default)]
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct RawCaseRow {
    case_code: String,
    school_track: String,
    #[serde(default)]
    grade: String,
    #[serde(default)]
    topic: String,
    summary: String,
    #[serde(default)]
    details: String,
    #[serde(default)]
    approved: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaseRow {
    pub case_code: String,
    pub school_track: String,
    pub grade: String,
    pub topic: String,
    pub summary: String,
    pub details: String,
    pub approved: bool,
}

fn csv_reader(bytes: &[u8]) -> Result<csv::Reader<&[u8]>, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes); // Excel UTF-8 BOM
    std::str::from_utf8(bytes).map_err(|_| "檔案需為 UTF-8 編碼。".to_string())?;
    Ok(csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(false)
        .from_reader(bytes))
}

fn check_headers(rdr: &mut csv::Reader<&[u8]>, expected: &[&str]) -> Result<(), String> {
    let headers = rdr.headers().map_err(|e| format!("無法讀取標題列：{e}"))?;
    let have: HashSet<&str> = headers.iter().collect();
    let missing: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|c| !have.contains(c))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("CSV 缺少欄位：{}", missing.join(", ")))
    }
}

fn parse_rows<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    expected: &[&str],
) -> Result<Vec<T>, String> {
    let mut rdr = csv_reader(bytes)?;
    check_headers(&mut rdr, expected)?;
    rdr.deserialize()
        .enumerate()
        .map(|(i, r)| r.map_err(|e| format!("第 {} 列格式錯誤：{e}", i + 2)))
        .collect()
}

pub(crate) fn parse_knowledge_csv(bytes: &[u8]) -> Result<Vec<KnowledgeRow>, String> {
    let rows: Vec<KnowledgeRow> = parse_rows(bytes, &KNOWLEDGE_COLUMNS)?;
    let mut codes = HashSet::new();
    for (i, r) in rows.iter().enumerate() {
        let line = i + 2;
        for (name, v) in [
            ("item_code", &r.item_code),
            ("category", &r.category),
            ("title", &r.title),
            ("content", &r.content),
        ] {
            if v.is_empty() {
                return Err(format!("第 {line} 列的 {name} 不可空白。"));
            }
        }
        if !valid_item_track(&r.school_track) {
            return Err(format!("第 {line} 列的 school_track 需為 {TRACKS_HINT}。"));
        }
        if !matches!(
            r.item_kind.as_str(),
            "" | "learning_performance" | "learning_content"
        ) {
            return Err(format!(
                "第 {line} 列的 item_kind 需為 learning_performance、learning_content 或空白。"
            ));
        }
        if !valid_sha256_cell(&r.source_sha256) {
            return Err(format!(
                "第 {line} 列的 source_sha256 需為 64 個十六進位字元或空白。"
            ));
        }
        if !codes.insert(r.item_code.clone()) {
            return Err(format!("第 {line} 列的 item_code {} 重複。", r.item_code));
        }
    }
    Ok(rows)
}

const TRACKS_HINT: &str = "general、vocational、comprehensive 或 both";

/// Tracks a knowledge item or teacher case may carry (`both` = shared by every school type).
fn valid_item_track(s: &str) -> bool {
    auth::valid_track(s) || s == "both"
}

fn valid_sha256_cell(s: &str) -> bool {
    s.is_empty() || (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn parse_vocabulary_csv(bytes: &[u8]) -> Result<Vec<VocabularyRow>, String> {
    let rows: Vec<VocabularyRow> = parse_rows(bytes, &VOCABULARY_COLUMNS)?;
    let mut keys = HashSet::new();
    for (i, r) in rows.iter().enumerate() {
        let line = i + 2;
        for (name, v) in [
            ("word", &r.word),
            ("headword", &r.headword),
            ("list_version", &r.list_version),
        ] {
            if v.is_empty() {
                return Err(format!("第 {line} 列的 {name} 不可空白。"));
            }
        }
        match (r.kind.as_str(), r.level) {
            ("base" | "variant" | "derived", Some(1..=6)) | ("appendix", None) => {}
            ("base" | "variant" | "derived" | "appendix", _) => {
                return Err(format!(
                    "第 {line} 列的 level 需為 1–6（kind 為 appendix 時留空）。"
                ));
            }
            _ => {
                return Err(format!(
                    "第 {line} 列的 kind 需為 base、variant、derived 或 appendix。"
                ));
            }
        }
        if !valid_sha256_cell(&r.source_sha256) {
            return Err(format!(
                "第 {line} 列的 source_sha256 需為 64 個十六進位字元或空白。"
            ));
        }
        if !keys.insert(r.key()) {
            return Err(format!(
                "第 {line} 列的詞形 {}（詞條 {}）重複。",
                r.word, r.headword
            ));
        }
    }
    Ok(rows)
}

pub(crate) type VocabularyKey = (String, String, String, String, String, String);

impl VocabularyRow {
    /// Identity of a word form across imports: a row with the same key and different data is a
    /// new version of it. The appendix category is part of it because a word can be in two
    /// appendix lists (a country that is also a continent).
    pub(crate) fn key(&self) -> VocabularyKey {
        (
            self.list_version.clone(),
            self.word.clone(),
            self.headword.clone(),
            self.pos.clone(),
            self.kind.clone(),
            self.appendix_category.clone(),
        )
    }
}

pub(crate) fn parse_bool_cell(s: &str) -> Option<bool> {
    match s.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "y" | "是" | "已核准" | "核准" => Some(true),
        "" | "false" | "0" | "no" | "n" | "否" | "未核准" => Some(false),
        _ => None,
    }
}

pub(crate) fn parse_cases_csv(bytes: &[u8]) -> Result<Vec<CaseRow>, String> {
    let raw: Vec<RawCaseRow> = parse_rows(bytes, &CASE_COLUMNS)?;
    let mut codes = HashSet::new();
    raw.into_iter()
        .enumerate()
        .map(|(i, r)| {
            let line = i + 2;
            if r.case_code.is_empty() || r.summary.is_empty() {
                return Err(format!("第 {line} 列的 case_code 與 summary 不可空白。"));
            }
            if !valid_item_track(&r.school_track) {
                return Err(format!("第 {line} 列的 school_track 需為 {TRACKS_HINT}。"));
            }
            if !codes.insert(r.case_code.clone()) {
                return Err(format!("第 {line} 列的 case_code {} 重複。", r.case_code));
            }
            let approved = parse_bool_cell(&r.approved)
                .ok_or_else(|| format!("第 {line} 列的 approved 需為 true 或 false。"))?;
            Ok(CaseRow {
                case_code: r.case_code,
                school_track: r.school_track,
                grade: r.grade,
                topic: r.topic,
                summary: r.summary,
                details: r.details,
                approved,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: &str =
        "item_code,category,school_track,title,content,source_doc,source_version,source_page\n\
        T-1,grammar,both,倒裝句,\"Not only, but also\",doc,v1,p.3\n\
        T-2,vocab,general,環境詞彙,pollution,,,\n";

    #[test]
    fn parses_knowledge_csv_with_bom_and_quotes() {
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(KB.as_bytes());
        let rows = parse_knowledge_csv(&bytes).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].content, "Not only, but also");
        assert_eq!(rows[1].source_doc, "");
    }

    #[test]
    fn knowledge_csv_errors() {
        assert!(parse_knowledge_csv(b"item_code,title\nA,B\n")
            .unwrap_err()
            .contains("缺少欄位"));
        let bad_track = KB.replace("T-2,vocab,general", "T-2,vocab,college");
        assert!(parse_knowledge_csv(bad_track.as_bytes())
            .unwrap_err()
            .contains("第 3 列"));
        let dup = KB.replace("T-2,", "T-1,");
        assert!(parse_knowledge_csv(dup.as_bytes())
            .unwrap_err()
            .contains("重複"));
        let empty = KB.replace("倒裝句", "");
        assert!(parse_knowledge_csv(empty.as_bytes())
            .unwrap_err()
            .contains("title"));
        assert!(parse_knowledge_csv(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn parses_cases_csv() {
        let csv = "case_code,school_track,grade,topic,summary,details,approved\n\
                   C-1,both,高二,閱讀,摘要,細節,TRUE\n\
                   C-2,vocational,,口說,摘要二,,否\n";
        let rows = parse_cases_csv(csv.as_bytes()).unwrap();
        assert!(rows[0].approved);
        assert!(!rows[1].approved);
        let bad = csv.replace("TRUE", "maybe");
        assert!(parse_cases_csv(bad.as_bytes()).is_err());
    }
}
