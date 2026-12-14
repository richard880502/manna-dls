//! The site manual the prep chat (備課對話) reads when a teacher asks "how do I …?".
//!
//! The manual itself is `site_help.md` next to this file: one `## ` section per area of the site,
//! with the pages, how to get there, what it is for and the words a teacher is likely to use. The
//! chat answers how-to questions only from here (issue #361): every turn gets the whole site index
//! plus the sections the chat is on ([`ALWAYS`]), and up to [`FOUND`] more sections found by
//! keyword search on the teacher's own words ([`find`], [`found_text`]).
//!
//! It is not stored in the database: the manual ships with the code, it is tiny, it is parsed once
//! ([`sections`]) and searched in memory.

use std::sync::LazyLock;

use crate::retrieval::{self, KbItem};

/// One section of the site manual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The heading after `## `, trimmed.
    pub title: String,
    /// `- 頁面：` split at 、 and trimmed (empty parts dropped), e.g. `["/prep", "/prep/:sessionId"]`.
    pub pages: Vec<String>,
    /// `- 用途：` trimmed.
    pub purpose: String,
    /// `- 老師可能會問：` trimmed (kept as one string).
    pub phrases: String,
    /// The whole section as written, heading included, trimmed: what goes into the prompt.
    pub text: String,
}

/// Titles of the sections every chat turn gets in full: the page the chat is on.
pub const ALWAYS: [&str; 3] = [
    "備課對話",
    "學習單編輯：區塊與題目",
    "學習單編輯：圖片、字詞、版本、列印與匯出",
];
/// How many other sections a turn gets, found by its request.
pub const FOUND: usize = 3;
/// A section is sent only with at least this keyword score (a word of the request in the section's
/// title or 「老師可能會問」 counts twice, in its text once). Edit requests score 1–3 through words
/// like 「一題」 (`edit_requests_find_nothing`); the quiz's sections score 4 or more. When a real
/// question falls below, add its words to the section's 「老師可能會問」.
pub const MIN_SCORE: usize = 4;

/// Pure: the sections of `markdown`, in order. Text before the first `## ` line is ignored.
pub fn parse(markdown: &str) -> Vec<Section> {
    let mut out = Vec::new();
    let mut buf: Vec<&str> = Vec::new();
    for line in markdown.lines() {
        if line.starts_with("## ") {
            flush(&mut buf, &mut out);
            buf.push(line);
        } else if !buf.is_empty() {
            buf.push(line);
        }
    }
    flush(&mut buf, &mut out);
    out
}

fn flush(buf: &mut Vec<&str>, out: &mut Vec<Section>) {
    let text = buf.join("\n").trim().to_string();
    buf.clear();
    if text.is_empty() {
        return;
    }
    let mut section = Section {
        title: String::new(),
        pages: Vec::new(),
        purpose: String::new(),
        phrases: String::new(),
        text,
    };
    for line in section.text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            section.title = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("- 頁面：") {
            section.pages = rest
                .split('、')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect();
        } else if let Some(rest) = line.strip_prefix("- 用途：") {
            section.purpose = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("- 老師可能會問：") {
            section.phrases = rest.trim().to_string();
        }
    }
    out.push(section);
}

static MANUAL: LazyLock<Vec<Section>> = LazyLock::new(|| parse(include_str!("site_help.md")));

/// The manual of this build: `parse(include_str!("site_help.md"))`, parsed once.
pub fn sections() -> &'static [Section] {
    &MANUAL
}

/// 全站目錄: a first line 「網站的頁面（全站目錄）：」 then one line per section.
pub fn index(sections: &[Section]) -> String {
    let mut lines = vec!["網站的頁面（全站目錄）：".to_string()];
    for s in sections {
        let pages = if s.pages.is_empty() {
            String::new()
        } else {
            format!("（{}）", s.pages.join("、"))
        };
        lines.push(format!("- {}{}：{}", s.title, pages, s.purpose));
    }
    lines.join("\n")
}

/// The fixed part every turn gets (a prompt variable): the index, then the ALWAYS sections in order.
pub fn fixed_text(sections: &[Section]) -> String {
    let mut parts = vec![index(sections)];
    for title in ALWAYS {
        if let Some(s) = sections.iter().find(|s| s.title == title) {
            parts.push(s.text.clone());
        }
    }
    parts.join("\n\n")
}

/// Pure keyword search: at most `top_k` sections for `query`, best first, never an ALWAYS section.
pub fn find<'a>(sections: &'a [Section], query: &str, top_k: usize) -> Vec<&'a Section> {
    let items: Vec<KbItem> = sections
        .iter()
        .enumerate()
        .filter(|(_, s)| !ALWAYS.contains(&s.title.as_str()))
        .map(|(i, s)| KbItem {
            item_code: i.to_string(),
            version: 1,
            category: String::new(),
            school_track: String::new(),
            title: format!("{} {}", s.title, s.phrases),
            content: s.text.clone(),
            source_doc: String::new(),
            source_version: String::new(),
            source_page: String::new(),
            official_code: String::new(),
            item_kind: String::new(),
            strand_name: String::new(),
            stage: String::new(),
            subject: String::new(),
            advanced: false,
            recurring: false,
        })
        .collect();
    retrieval::rank(query, items, usize::MAX)
        .into_iter()
        .filter(|scored| scored.score >= MIN_SCORE)
        .take(top_k)
        .filter_map(|scored| scored.item.item_code.parse::<usize>().ok())
        .filter_map(|i| sections.get(i))
        .collect()
}

/// The extra message for a turn: None when `found` is empty.
pub fn found_text(found: &[&Section]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let mut out = String::from(
        "可能和這一輪有關的網站說明（只在老師問用法、或你做不到老師要求的事時參考）：\n\n",
    );
    let texts: Vec<&str> = found.iter().map(|s| s.text.as_str()).collect();
    out.push_str(&texts.join("\n\n"));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sec(title: &str, pages: &str, purpose: &str, phrases: &str) -> Section {
        let mut text = format!("## {title}");
        if !pages.is_empty() {
            text.push_str(&format!("\n- 頁面：{pages}"));
        }
        text.push_str(&format!("\n- 用途：{purpose}"));
        if !phrases.is_empty() {
            text.push_str(&format!("\n- 老師可能會問：{phrases}"));
        }
        Section {
            title: title.to_string(),
            pages: pages
                .split('、')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            purpose: purpose.to_string(),
            phrases: phrases.to_string(),
            text,
        }
    }

    const FIXTURE: &str = "前言不算。

## 備課對話
- 頁面：/prep/:sessionId
- 怎麼進去：從側欄點備課
- 用途：和 AI 討論一節課怎麼上
- 老師可能會問：怎麼開始、換一個說法

1. 輸入問題：…

## 學習單編輯：區塊與題目
- 頁面：/worksheets/:worksheetId、/prep/:sessionId
- 用途：改學習單的題目
";

    #[test]
    fn parse_reads_sections_and_fields() {
        let s = parse(FIXTURE);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].title, "備課對話");
        assert_eq!(s[0].pages, vec!["/prep/:sessionId".to_string()]);
        assert_eq!(s[0].purpose, "和 AI 討論一節課怎麼上");
        assert_eq!(s[0].phrases, "怎麼開始、換一個說法");
        assert!(s[0].text.starts_with("## 備課對話"));
        assert!(s[0].text.contains("1. 輸入問題"));
        assert!(!s[0].text.contains("前言"));
        assert_eq!(s[1].title, "學習單編輯：區塊與題目");
        assert_eq!(
            s[1].pages,
            vec![
                "/worksheets/:worksheetId".to_string(),
                "/prep/:sessionId".to_string()
            ]
        );
        assert_eq!(s[1].purpose, "改學習單的題目");
        assert_eq!(s[1].phrases, "");
        assert!(s[1].text.ends_with("改學習單的題目"));
    }

    #[test]
    fn index_lists_pages_and_purpose() {
        let sections = parse(FIXTURE);
        let text = index(&sections);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "網站的頁面（全站目錄）：");
        assert_eq!(
            lines[1],
            "- 備課對話（/prep/:sessionId）：和 AI 討論一節課怎麼上"
        );
        assert_eq!(
            lines[2],
            "- 學習單編輯：區塊與題目（/worksheets/:worksheetId、/prep/:sessionId）：改學習單的題目"
        );
        let bare = index(&[sec("成績輸入", "", "輸入學期成績", "怎麼輸入成績")]);
        assert!(bare.contains("- 成績輸入：輸入學期成績"));
        assert!(!bare.contains("（）"));
    }

    #[test]
    fn fixed_text_has_index_and_always_sections() {
        let s = vec![
            sec(ALWAYS[1], "/prep", "改題目", "加題目"),
            sec(ALWAYS[0], "/prep/:sessionId", "討論一節課", "怎麼開始"),
        ];
        let t = fixed_text(&s);
        assert!(t.starts_with("網站的頁面（全站目錄）："));
        assert!(t.contains("討論一節課\n\n## 備課對話"));
        assert!(t.contains(&format!("## {}", ALWAYS[1])));
        assert!(!t.contains(ALWAYS[2]));
    }

    #[test]
    fn find_ranks_by_keywords_and_never_returns_always() {
        let s = vec![
            sec(
                ALWAYS[0],
                "/prep/:sessionId",
                "和 AI 討論",
                "怎麼開始、換一個說法",
            ),
            sec(ALWAYS[1], "/worksheets/:id", "改題目", "加題目、刪掉一題"),
            sec(
                "成績輸入",
                "/scores",
                "輸入學期成績",
                "怎麼輸入成績、改分數",
            ),
            sec("列印學習單", "/print", "列印學習單", "列印、印出來"),
        ];
        let found = find(&s, "怎麼輸入成績", 3);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "成績輸入");
        let all = find(&s, "備課對話怎麼開始、列印學習單、加題目", 10);
        assert!(all.iter().any(|s| s.title == "列印學習單"));
        assert!(all.iter().all(|s| !ALWAYS.contains(&s.title.as_str())));
        assert_eq!(find(&s, "輸入成績", 1).len(), 1);
        // One word of the title alone is below MIN_SCORE.
        assert!(find(&s, "分數表", 3).is_empty());
        assert!(find(&s, "", 3).is_empty());
        assert!(find(&s, "!!!", 3).is_empty());
    }

    #[test]
    fn found_text_has_header_and_every_text() {
        assert!(found_text(&[]).is_none());
        let s = [
            sec("成績輸入", "/scores", "輸入學期成績", "怎麼輸入成績"),
            sec("列印學習單", "/print", "列印學習單", "列印"),
        ];
        let t = found_text(&[&s[0], &s[1]]).expect("found");
        assert!(t.starts_with(
            "可能和這一輪有關的網站說明（只在老師問用法、或你做不到老師要求的事時參考）：\n\n"
        ));
        assert!(t.contains("## 成績輸入"));
        assert!(t.contains("## 列印學習單"));
    }

    #[test]
    fn real_manual_is_complete() {
        let s = sections();
        assert!(!s.is_empty(), "site_help.md has no sections");
        let mut titles: Vec<&str> = s.iter().map(|x| x.title.as_str()).collect();
        let before = titles.len();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), before, "section titles must be unique");
        for t in ALWAYS {
            assert!(s.iter().any(|x| x.title == t), "missing section {t}");
        }
        for x in s {
            assert!(!x.pages.is_empty(), "{}: no - 頁面：", x.title);
            assert!(!x.purpose.is_empty(), "{}: no - 用途：", x.title);
            assert!(!x.phrases.is_empty(), "{}: no - 老師可能會問：", x.title);
        }
    }

    /// 「怎麼做…」考題 (issue #361): a teacher's question and the section it must find among the
    /// first [`FOUND`]. When one fails after a UI change, fix the section's 「老師可能會問」 line, not
    /// the question.
    const QUIZ: &[(&str, &str)] = &[
        ("怎麼把我的學習單分享給其他老師", "社群分享"),
        ("我想看別人分享的學習單", "社群分享"),
        ("課堂紀錄在哪裡看", "班級與課堂紀錄"),
        ("怎麼設定班級特性", "班級與課堂紀錄"),
        ("上課時怎麼用手機遙控", "班級與課堂紀錄"),
        ("我要上傳自己的教材", "我的教材、教材參考與範本"),
        ("有沒有學測的試題可以用", "我的教材、教材參考與範本"),
        ("怎麼用我自己的學習單範本", "我的教材、教材參考與範本"),
        ("單元想法要怎麼寫", "單元想法（CoRe）"),
        ("CoRe 是什麼", "單元想法（CoRe）"),
        ("我想一步一步設計教案", "逐步設計"),
        ("怎麼寫學習目標", "逐步設計"),
        ("初稿檢核在哪裡", "學習單檢核與初稿檢核"),
        (
            "我有一份自己寫好的學習單想請 Manna 檢核",
            "學習單檢核與初稿檢核",
        ),
        ("怎麼新增一個單元", "單元、備課庫與課程"),
        ("怎麼開始新的備課", "首頁與開始備課"),
        ("怎麼搜尋以前做過的學習單", "側邊欄、搜尋與通知"),
        ("通知在哪裡看", "側邊欄、搜尋與通知"),
        ("怎麼換大頭貼", "偏好、設定與個人資料"),
        ("我的備課偏好在哪裡改", "偏好、設定與個人資料"),
        ("為什麼我看不到知識庫", "知識庫"),
    ];

    #[test]
    fn edit_requests_find_nothing() {
        // Requests about the worksheet share a word or two with some section (「一題」, 「區」):
        // below MIN_SCORE, so the turn gets no extra message.
        for request in [
            "第一題改難一點",
            "第一題改成比較表",
            "問個問題",
            "再多一個",
            "圖重畫",
            "加一區再移到最前面",
            "C 區的鷹架太多了，拿掉一些",
            "暖身題換成跟雨傘有關的",
        ] {
            let got: Vec<&str> = find(sections(), request, FOUND)
                .iter()
                .map(|s| s.title.as_str())
                .collect();
            assert!(got.is_empty(), "{request} → {got:?}");
        }
    }

    #[test]
    fn quiz_questions_find_their_section() {
        let misses: Vec<String> = QUIZ
            .iter()
            .filter_map(|(question, want)| {
                let got: Vec<&str> = find(sections(), question, FOUND)
                    .iter()
                    .map(|s| s.title.as_str())
                    .collect();
                (!got.contains(want)).then(|| format!("{question} → {got:?}（要有 {want}）"))
            })
            .collect();
        assert!(misses.is_empty(), "{misses:#?}");
    }

    /// The page the chat is on answers #355 without a search: the fixed part says how to add a
    /// picture and how to take a turn back.
    #[test]
    fn the_fixed_part_answers_the_chat_pages_questions() {
        let fixed = fixed_text(sections());
        for label in [
            "「加一張圖」",
            "「上傳我的圖」",
            "「復原這一輪」",
            "「改這一區」",
        ] {
            assert!(fixed.contains(label), "{label}");
        }
    }
}
