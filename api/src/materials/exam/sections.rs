//! The 大題 of a paper (閱讀測驗, 詞彙題, ...), found in its stored paragraphs (#676). Most papers
//! are one paragraph per printed line, without `group` or `front`, so this reads the text alone:
//! it serves those, OCR text, Word files and rebuilt papers alike.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::{
    group_range, is_furniture, normalize_line, question_no, NOTE, OPTION_START, SUB_QUESTION,
};
use crate::lesson_text::Paragraph;
use crate::text::{clip_chars, is_cjk};

/// How far into a paragraph its section name is looked for.
const HEADING_WITHIN: usize = 80;
/// A heading longer than this holds the questions too.
const HEADING_ALONE: usize = 160;
const PREVIEW_CHARS: usize = 200;

macro_rules! numerals {
    () => {
        "[壹貳參肆伍陸柒捌玖拾一二三四五六七八九十]{1,3}"
    };
}
/// 第壹部分、, 一、, Ⅰ., IV. (on a [`compact`]ed line).
macro_rules! mark {
    () => {
        concat!(
            "(?:第",
            numerals!(),
            "部分[、.．:：,，]?|",
            numerals!(),
            "[、.．]|(?:[Ⅰ-Ⅹ]|IX|IV|VI{0,3}|I{1,3}|X)[、.．])"
        )
    };
}
/// The 大題 answered by choosing, then the others.
macro_rules! choice_names {
    () => {
        "詞彙題|字彙題|綜合測驗|文意選填|篇章結構|閱讀測驗|閱讀理解|對話題|混合題"
    };
}

static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(mark!()).unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "^(",
        choice_names!(),
        "|填充|填寫|句子重組|中譯英|英譯中|翻譯|英文作文|作文|寫作)(測驗|題)?"
    ))
    .unwrap()
});
/// 「綜合測驗：下面三篇…」, a heading without a number.
static BARE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(concat!("^(", choice_names!(), ")(測驗|題)?[:：(（]")).unwrap());
/// Where a section ends without another beginning.
static END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        "^(?:第",
        numerals!(),
        "部分|(?:",
        mark!(),
        ")?非選擇題[(（]|【(?:參考答案|解答)|(?:參考答案|解答)(?:[:：】]|$))"
    ))
    .unwrap()
});
/// 「第1題至第10題」, 「第1至8題」, 「第29 - 42題」.
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"第(\d{1,3})題?\s*(?:至|到|-|－|–|—|−|─|~|～)\s*第?(\d{1,3})題").unwrap()
});

/// Two questions asked together: 「47-48 請…」.
static PAIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d{1,3})\s*[-－–—−~～]\s*(\d{1,3})(?:[.．\s]|$)").unwrap());
static IN_BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new("（[^（）]*）").unwrap());

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Section {
    /// 「閱讀測驗」.
    pub title: String,
    /// 「閱讀測驗（第 35–46 題）」.
    pub label: String,
    pub first: Option<u32>,
    pub last: Option<u32>,
    pub paragraph_ids: Vec<String>,
    /// The start of its text.
    pub preview: String,
    /// The heading, which a selection may hold besides the section's paragraphs.
    #[serde(skip)]
    heading_id: String,
}

/// A line as headings are compared: no spaces beside a CJK character or punctuation, which the
/// papers' text layers scatter (「第 壹 部分 、 選 擇 題」).
fn compact(line: &str) -> String {
    let closes = |c: char| is_cjk(c) || "、。,.:()，．：（）".contains(c);
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    for (i, &c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            let before = out.chars().next_back();
            let after = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if before.is_none_or(closes) || after.is_none_or(|&c| closes(c)) {
                continue;
            }
            if before.is_some_and(char::is_whitespace) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// The name (as shown) of the section a paragraph starts, and whether it is answered by
/// choosing.
fn heading(line: &str) -> Option<(String, bool)> {
    let head: String = line.chars().take(HEADING_WITHIN).collect();
    let after_mark = MARK.find(&head).filter(|m| m.start() == 0).and_then(|_| {
        MARK.find_iter(&head)
            .filter_map(|m| NAME.captures(&head[m.end()..]))
            .last()
    });
    let found = after_mark.or_else(|| BARE_NAME.captures(&head))?;
    let name = match &found[1] {
        "填寫" => "填充",
        name => name,
    };
    let suffix = found.get(2).map_or("", |m| m.as_str());
    let choice = choice_names!().split('|').any(|n| n == name);
    Some((format!("{name}{suffix}"), choice))
}

/// A line of instructions in Chinese: more Chinese than letters, and nothing a question is
/// made of.
fn is_chinese_prose(line: &str) -> bool {
    let cjk = line.chars().filter(|&c| is_cjk(c)).count();
    cjk > line.chars().filter(char::is_ascii_alphabetic).count()
        && group_range(line).is_none()
        && question_no(line).is_none()
        && !OPTION_START.is_match(line)
        && !SUB_QUESTION.is_match(line)
        && !line.starts_with(['▲', '△'])
}

/// A section being read.
struct Open<'a> {
    title: String,
    choice: bool,
    heading_id: &'a str,
    /// The heading and the instructions under it, where the question numbers are.
    preamble: String,
    /// Nothing but instructions read so far.
    opening: bool,
    content: Vec<&'a Paragraph>,
}

impl Open<'_> {
    fn close(self) -> Option<Section> {
        if self.content.is_empty() {
            return None;
        }
        let range = RANGE
            .captures(&self.preamble)
            .and_then(|c| Some((c[1].parse().ok()?, c[2].parse().ok()?)));
        // Else from its questions and the 題組 lines over them.
        let numbers: Vec<(u32, u32)> = self
            .content
            .iter()
            .filter_map(|p| {
                let line = normalize_line(&p.text);
                group_range(&line).or_else(|| question_no(&line).map(|n| (n, n)))
            })
            .collect();
        let range = range.or_else(|| {
            let first = numbers.iter().map(|r| r.0).min()?;
            let last = numbers.iter().map(|r| r.1).max()?;
            // 「47-48 請…」 before question 49.
            let paired = self.content.iter().find_map(|p| {
                let c = PAIR.captures(&p.text)?;
                let (a, b): (u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?);
                (a < b && b + 1 == first).then_some(a)
            });
            Some((paired.unwrap_or(first), last))
        });
        let label = match range {
            Some((a, b)) if a == b => format!("{}（第 {a} 題）", self.title),
            Some((a, b)) => format!("{}（第 {a}–{b} 題）", self.title),
            None => self.title.clone(),
        };
        let text: Vec<&str> = self.content.iter().map(|p| p.text.as_str()).collect();
        Some(Section {
            label,
            first: range.map(|r| r.0),
            last: range.map(|r| r.1),
            paragraph_ids: self.content.iter().map(|p| p.id.clone()).collect(),
            preview: clip_chars(&text.join(" "), PREVIEW_CHARS),
            heading_id: self.heading_id.to_string(),
            title: self.title,
        })
    }
}

/// The 大題 of a material, in order; none for a text that has no such headings.
pub fn sections(paragraphs: &[Paragraph]) -> Vec<Section> {
    let mut out = Vec::new();
    let mut open: Option<Open> = None;
    for p in paragraphs.iter().filter(|p| !p.front) {
        let line = normalize_line(&p.text);
        let compact = compact(&line);
        if let Some((title, choice)) = heading(&compact) {
            out.extend(open.take().and_then(Open::close));
            let holds_questions = p.text.chars().count() > HEADING_ALONE;
            open = Some(Open {
                title,
                choice,
                heading_id: &p.id,
                preamble: compact,
                opening: !holds_questions,
                content: if holds_questions { vec![p] } else { Vec::new() },
            });
            continue;
        }
        if END.is_match(&compact) {
            out.extend(open.take().and_then(Open::close));
            continue;
        }
        let Some(section) = open.as_mut() else {
            continue;
        };
        if is_furniture(&line) || is_furniture(&compact) {
            continue;
        }
        if section.opening && (NOTE.is_match(&compact) || is_chinese_prose(&line)) {
            section.preamble.push_str(&compact);
            // How to answer a choice is not part of the text; the task of the others is.
            if section.choice {
                continue;
            }
        } else {
            section.opening = false;
        }
        section.content.push(p);
    }
    out.extend(open.and_then(Open::close));
    out
}

/// What a selection of paragraphs is called: the 大題 it is, several whole ones, or a part of
/// one. `None` for anything else, and for no selection.
pub fn section_label(paragraphs: &[Paragraph], selected: &[String]) -> Option<String> {
    let chosen: HashSet<&str> = selected.iter().map(String::as_str).collect();
    let found = sections(paragraphs);
    let whole: Vec<&Section> = found
        .iter()
        .filter(|s| {
            s.paragraph_ids
                .iter()
                .all(|id| chosen.contains(id.as_str()))
        })
        .collect();
    let within = |parts: &[&Section]| {
        !chosen.is_empty()
            && chosen.iter().all(|id| {
                parts
                    .iter()
                    .any(|s| s.heading_id == *id || s.paragraph_ids.iter().any(|x| x == id))
            })
    };
    if !whole.is_empty() && within(&whole) {
        let labels: Vec<&str> = whole.iter().map(|s| s.label.as_str()).collect();
        return Some(labels.join("、"));
    }
    found
        .iter()
        .find(|s| within(&[s]) && s.paragraph_ids.iter().any(|x| chosen.contains(x.as_str())))
        .map(|s| format!("{}（部分段落）", s.title))
}

/// What something made from a material is called: its title, and the names of the 大題 used
/// (「… 閱讀測驗」, without the question numbers), which tell the work on one paper apart. Empty
/// without a title.
pub fn title_with_section(title: &str, section: Option<&str>) -> String {
    let title = title.trim();
    match section {
        Some(section) if !title.is_empty() => {
            format!("{title} {}", IN_BRACKETS.replace_all(section, ""))
        }
        _ => title.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One paragraph per line, as most stored papers are.
    fn paragraphs(lines: &[&str]) -> Vec<Paragraph> {
        lines
            .iter()
            .enumerate()
            .map(|(i, text)| Paragraph {
                id: format!("p{}", i + 1),
                no: i as i32 + 1,
                text: text.to_string(),
                page: None,
                group: None,
                front: false,
            })
            .collect()
    }

    fn shown(found: &[Section]) -> Vec<(&str, Vec<&str>)> {
        found
            .iter()
            .map(|s| {
                let ids = s.paragraph_ids.iter().map(String::as_str).collect();
                (s.label.as_str(), ids)
            })
            .collect()
    }

    const LINE_BY_LINE: [&str; 20] = [
        "第 1 頁 115 年學測 共 3 頁 英文考科",
        "第壹部分 、 選 擇 題 ( 占 6 2 分)",
        "一 、詞彙題 ( 占 2 分 )",
        "說 明 ︰ 第 1 題 至 第 2 題，每題有 4 個選項，請選出",
        "最適當的一個選項。各題答對者，得 1 分。",
        "1. The kite flew ______ over the quiet harbor.",
        "(A) gently (B) barely (C) rarely (D) sadly",
        "- 1 -",
        "2. Our baker opens the shop before ______.",
        "(A) dawn (B) lawn (C) yawn (D) pawn",
        "請記得在答題卷簽名欄位以正楷簽全名",
        "五 、閱讀測驗 ( 占 2 4 分 )",
        "第 3 至 4 題為題組",
        "A small town keeps its library open all night.",
        "3. Why is the library open?",
        "背面尚有試題",
        "4. Who pays for the lamps?",
        "第貳部分、非選擇題（占38分）",
        "二、非選擇題(占20分)",
        "1. Nothing here belongs to a section.",
    ];

    #[test]
    fn sections_of_a_line_by_line_paper_leave_out_headings_notes_and_furniture() {
        let found = sections(&paragraphs(&LINE_BY_LINE));
        assert_eq!(
            shown(&found),
            [
                ("詞彙題（第 1–2 題）", vec!["p6", "p7", "p9", "p10"]),
                ("閱讀測驗（第 3–4 題）", vec!["p13", "p14", "p15", "p17"]),
            ]
        );
        assert_eq!((found[0].first, found[0].last), (Some(1), Some(2)));
        assert!(found[0].preview.starts_with("1. The kite flew"));
    }

    #[test]
    fn roman_headings_of_a_word_paper() {
        let found = sections(&paragraphs(&[
            "Ⅰ. 字彙題：第1至2題",
            "1. A ______ of bees lives in the old oak.",
            "2. She ______ the door before leaving.",
            "IV. 閱讀測驗:以下有兩篇短文,共有14個題目,為第29 - 42題,請依文意選出答案。",
            "Tea was first grown on these hills long ago.",
            "I. M. Pei is a name, not a heading.",
        ]));
        assert_eq!(
            shown(&found),
            [
                ("字彙題（第 1–2 題）", vec!["p2", "p3"]),
                ("閱讀測驗（第 29–42 題）", vec!["p5", "p6"]),
            ]
        );
    }

    #[test]
    fn ocr_headings_without_numbers_and_tasks_that_are_no_choice() {
        let found = sections(&paragraphs(&[
            "一、 綜合測驗：下面兩篇短文共有10 題,每篇各有5題,為第1 − 10題",
            "The ferry leaves the island twice a day.",
            "閱讀測驗（占 20 分）",
            "▲ 閱讀下文，回答第11-12題",
            "Rice fields turn gold in early summer.",
            "二 、 填寫",
            "說明：請填入一個字。",
            "31. The sun ______ in the east.",
            "第二部分：非選擇題（40分） 一、翻譯測驗（占8分）",
            "提示：請譯成英文。",
            "1. 弟弟每天早上餵兔子。",
            "二、寫作測驗",
            "提示：寫一封信給未來的自己。",
            "【參考答案】",
            "(A)",
        ]));
        assert_eq!(
            shown(&found),
            [
                ("綜合測驗（第 1–10 題）", vec!["p2"]),
                ("閱讀測驗（第 11–12 題）", vec!["p4", "p5"]),
                ("填充（第 31 題）", vec!["p7", "p8"]),
                ("翻譯測驗（第 1 題）", vec!["p10", "p11"]),
                ("寫作測驗", vec!["p13"]),
            ]
        );
    }

    #[test]
    fn a_foreign_language_group_paper_and_a_long_heading() {
        let long = format!(
            "三、對話題：第21-22題 {}",
            "Ann: Where is the station? Bo: Just past the bakery. ".repeat(4)
        );
        let found = sections(&paragraphs(&[
            "一、句子重組",
            "1. (A) the (B) cat (C) sat",
            "二、中譯英",
            &long,
            "第參部分",
            "Left over.",
        ]));
        assert_eq!(
            shown(&found),
            [
                ("句子重組（第 1 題）", vec!["p2"]),
                // 中譯英 has no content and is dropped.
                ("對話題（第 21–22 題）", vec!["p4"]),
            ]
        );
    }

    #[test]
    fn a_rebuilt_paper_with_groups_and_cover_text() {
        let mut ps = paragraphs(&[
            "作答注意事項",
            "一、詞彙題（占 10 分）",
            "說明：第 1 題至第 1 題，每題選一個。該題以零分計算。",
            "1. The river runs ______ the town. (A) past (B) post (C) pest (D) pit",
            "三、混合題",
            "第 47 至 49 題為題組",
            "Three friends plan a trip to the mountains.",
        ]);
        ps[0].front = true;
        ps[6].group = Some("47-49".into());
        let found = sections(&ps);
        assert_eq!(
            shown(&found),
            [
                ("詞彙題（第 1 題）", vec!["p4"]),
                ("混合題（第 47–49 題）", vec!["p6", "p7"]),
            ]
        );
    }

    #[test]
    fn two_questions_asked_together_count() {
        let found = sections(&paragraphs(&[
            "第貳部分、混合題（占10分）",
            "說明︰本部分共有1題組，每一子題配分標於題末。",
            "Our town grows 10-15 kinds of pears.",
            "20-30 of them are sold abroad.",
            "47-48 請從文章中找出兩個單詞。",
            "49. Where do the pears grow?",
            "50. Who buys them?",
        ]));
        assert_eq!(found[0].label, "混合題（第 47–50 題）");
    }

    #[test]
    fn a_text_without_sections_has_none() {
        let story = paragraphs(&[
            "Mr. Wu repairs clocks on Maple Street.",
            "一、他每天很早起床。",
            "1. Wind the clock.",
        ]);
        assert_eq!(sections(&story), []);
        assert_eq!(section_label(&story, &["p1".into()]), None);
    }

    #[test]
    fn a_selection_is_named_after_its_sections() {
        let ps = paragraphs(&LINE_BY_LINE);
        let label = |ids: &[&str]| {
            let ids: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
            section_label(&ps, &ids)
        };
        let reading = ["p13", "p14", "p15", "p17"];
        assert_eq!(label(&reading).as_deref(), Some("閱讀測驗（第 3–4 題）"));
        // With its heading chosen too.
        assert_eq!(
            label(&["p12", "p13", "p14", "p15", "p17"]).as_deref(),
            Some("閱讀測驗（第 3–4 題）")
        );
        assert_eq!(
            label(&["p6", "p7", "p9", "p10", "p13", "p14", "p15", "p17"]).as_deref(),
            Some("詞彙題（第 1–2 題）、閱讀測驗（第 3–4 題）")
        );
        assert_eq!(
            label(&["p14", "p15"]).as_deref(),
            Some("閱讀測驗（部分段落）")
        );
        assert_eq!(
            title_with_section("115 試題", label(&["p14"]).as_deref()),
            "115 試題 閱讀測驗"
        );
        assert_eq!(
            title_with_section("115 試題", Some("詞彙題（第 1–2 題）、混合題")),
            "115 試題 詞彙題、混合題"
        );
        assert_eq!(title_with_section(" ", Some("詞彙題")), "");
        assert_eq!(label(&["p10", "p13"]), None);
        assert_eq!(label(&["p20"]), None);
        assert_eq!(label(&[]), None);
    }
}
