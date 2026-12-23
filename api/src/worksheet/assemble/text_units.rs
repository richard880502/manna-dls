//! Word banks and the text units a sheet is made of.

use serde::Serialize;

use super::{Sheet, SheetBlock, SheetWord, KIND_SIMPLIFIED};
use crate::worksheet::{pick_meaning, BankWord, BlockKind, WordBank, KIND_WORD_LIST};

/// A word bank as it prints: every word with its part of speech (「plain (adj.)」, no 「(…)」
/// when it is not known yet). Without a ticked word it is one line, words separated by commas;
/// with ticked words each word is a line of its own and a ticked one is followed by its meaning
/// in the bank's language (the Chinese one falls back to the English one; nothing to show:
/// the word alone).
pub fn bank_text(bank: &WordBank) -> String {
    let label = |w: &BankWord| match w.pos.trim() {
        "" => w.word.trim().to_string(),
        pos => format!("{} ({pos})", w.word.trim()),
    };
    if !bank.words.iter().any(|w| w.show_meaning) {
        return bank.words.iter().map(label).collect::<Vec<_>>().join(", ");
    }
    bank.words
        .iter()
        .map(|w| {
            match (
                w.show_meaning,
                pick_meaning(&w.definition, &w.meaning_zh, bank.lang),
            ) {
                (true, m) if !m.is_empty() => format!("{}: {m}", label(w)),
                _ => label(w),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The words of a 字詞表 scaffold's text (`reason, evidence, …`), lower-cased.
fn word_list_words(text: &str) -> Vec<String> {
    let text = text.trim();
    let text = text
        .get(..10)
        .filter(|head| head.eq_ignore_ascii_case("word bank:"))
        .map_or(text, |_| text[10..].trim());
    text.split([',', '，', '、', ';', '；', '\n'])
        .map(|w| w.trim().trim_end_matches('.').trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Key Vocabulary already lists the key words, so a 字詞表 scaffold (「Word bank: …」) whose words
/// are all in the table (wherever the table is printed) is left out of what is printed; a list
/// with a word the table does not have, and every other scaffold, stays. The stored content is
/// not changed, so worksheets made before this show no repeated list either.
pub(super) fn drop_repeated_word_list(blocks: &mut [SheetBlock], end_words: &[SheetWord]) {
    let table: std::collections::HashSet<String> = blocks
        .iter()
        .flat_map(|b| b.vocabulary.iter())
        .chain(end_words)
        .map(|w| w.word.trim().to_lowercase())
        .collect();
    if table.is_empty() {
        return;
    }
    for b in blocks {
        b.supports.retain(|s| {
            if s.kind != KIND_WORD_LIST {
                return true;
            }
            let words = if s.words.is_empty() {
                word_list_words(&s.content)
            } else {
                s.words.iter().map(|w| w.trim().to_lowercase()).collect()
            };
            words.is_empty() || !words.iter().all(|w| table.contains(w))
        });
    }
}

/// The name of a block in the teacher's words, e.g. 「A 暖身」.
pub fn block_name(b: &SheetBlock) -> String {
    let kind = match b.kind {
        BlockKind::Warmup => "暖身",
        BlockKind::Activity => "活動",
        BlockKind::ExitTicket => "Exit ticket",
    };
    if b.label.is_empty() {
        kind.to_string()
    } else {
        format!("{} {kind}", b.label)
    }
}

/// What kind of printed text a line of the vocabulary check is: says whether 換字 may change it
/// (詞彙級別檢查: the questions, instructions and options may change; the title, the objectives,
/// the key words, word banks, simplified texts and captions stay as they are).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Title,
    Objective,
    BlockTitle,
    Instructions,
    Step,
    /// 字詞表: the key words the lesson teaches.
    KeyWord,
    Support,
    /// 調整文本: a rewrite of the reading text (T8).
    SimplifiedText,
    Caption,
    Question,
    Option,
    /// 表格整理: a question's table column headings.
    TableHeading,
    /// 圖像組織: an organizer's title and its section labels (column headings, row labels, box
    /// names): changed like the question they belong to, as table headings are.
    OrganizerHeading,
    /// 圖像組織: a mind map's centre word and the text pre-filled in a cell (and, in the teacher
    /// version, a cell's answer): what the question is about and its answers, never changed.
    OrganizerContent,
    Hint,
    /// A question's own sentence frame (an 句型框架 under the question).
    ItemFrame,
    ItemSupport,
    /// A word bank (a question's, or a 字詞表 support): the words to answer with.
    WordBank,
}

impl UnitKind {
    /// Whether 換字 may change text of this kind.
    pub fn replaceable(self) -> bool {
        matches!(
            self,
            Self::BlockTitle
                | Self::Instructions
                | Self::Step
                | Self::Support
                | Self::Question
                | Self::Option
                | Self::TableHeading
                | Self::OrganizerHeading
                | Self::Hint
                | Self::ItemFrame
                | Self::ItemSupport
        )
    }
}

/// One printed text of a sheet (for the vocabulary check).
#[derive(Debug, Clone, PartialEq)]
pub struct TextUnit {
    /// Where it is, in the teacher's words: 「C 活動 · 第 4 題」.
    pub place: String,
    /// Line breaks inside the text become spaces.
    pub text: String,
    pub kind: UnitKind,
}

/// Every printed text of a sheet, one unit per line, with where it is and what kind of text it
/// is. The Glossary is not part of it: it explains words, it is not reading load.
pub fn text_units(sheet: &Sheet) -> Vec<TextUnit> {
    let mut lines: Vec<TextUnit> = Vec::new();
    let mut push = |place: String, text: &str, kind: UnitKind| {
        // One unit per line: line breaks inside a text become spaces.
        let flat = crate::text::collapse_ws(text);
        if !flat.is_empty() {
            lines.push(TextUnit {
                place,
                text: flat,
                kind,
            });
        }
    };
    push("標題".to_string(), &sheet.title, UnitKind::Title);
    for (i, o) in sheet.objectives.iter().enumerate() {
        push(format!("學習目標第 {} 項", i + 1), o, UnitKind::Objective);
    }
    for b in sheet.all_blocks() {
        let name = block_name(b);
        push(format!("{name} · 標題"), &b.title, UnitKind::BlockTitle);
        push(
            format!("{name} · 作答指示"),
            &b.instructions,
            UnitKind::Instructions,
        );
        for (i, s) in b.steps.iter().enumerate() {
            push(format!("{name} · 步驟 {}", i + 1), s, UnitKind::Step);
        }
        for v in &b.vocabulary {
            push(
                format!("{name} · 字詞表"),
                &format!("{} {}", v.word, v.definition),
                UnitKind::KeyWord,
            );
        }
        for s in &b.supports {
            let kind = match s.kind.as_str() {
                KIND_SIMPLIFIED => UnitKind::SimplifiedText,
                // A word bank lists the words to answer with.
                KIND_WORD_LIST => UnitKind::WordBank,
                _ => UnitKind::Support,
            };
            push(format!("{name} · {}", s.kind), &s.content, kind);
        }
        for img in &b.images {
            push(format!("{name} · 圖說"), &img.caption, UnitKind::Caption);
        }
        for it in &b.items {
            push(
                format!("{name} · 第 {} 題", it.no),
                &it.prompt,
                UnitKind::Question,
            );
            for o in &it.options {
                push(format!("{name} · 第 {} 題選項", it.no), o, UnitKind::Option);
            }
            if let Some(t) = &it.table {
                push(
                    format!("{name} · 第 {} 題表格", it.no),
                    &t.columns.join(" "),
                    UnitKind::TableHeading,
                );
            }
            for line in &it.start {
                push(
                    format!("{name} · 第 {} 題怎麼開始", it.no),
                    line,
                    UnitKind::Hint,
                );
            }
            if let Some(s) = &it.share {
                push(
                    format!("{name} · 第 {} 題怎麼分享", it.no),
                    s,
                    UnitKind::ItemFrame,
                );
            }
            if let Some(h) = &it.hint {
                push(format!("{name} · 第 {} 題提示", it.no), h, UnitKind::Hint);
            }
            if let Some(f) = &it.frame {
                push(
                    format!("{name} · 第 {} 題句型框架", it.no),
                    f,
                    UnitKind::ItemFrame,
                );
            }
            if let Some(o) = &it.organizer {
                // In the order the organizer prints them (as `SheetOrganizer::texts`).
                let place = format!("{name} · 第 {} 題圖像組織", it.no);
                push(format!("{place}標題"), &o.title, UnitKind::OrganizerHeading);
                push(
                    format!("{place}中心詞"),
                    &o.center,
                    UnitKind::OrganizerContent,
                );
                for s in &o.sections {
                    push(format!("{place}標籤"), &s.label, UnitKind::OrganizerHeading);
                    for c in &s.cells {
                        push(format!("{place}預填"), &c.given, UnitKind::OrganizerContent);
                        if let Some(a) = &c.answer {
                            push(format!("{place}答案"), a, UnitKind::OrganizerContent);
                        }
                    }
                }
            }
            if let Some(s) = &it.support {
                for line in &s.lines {
                    push(
                        format!("{name} · 第 {} 題支持", it.no),
                        line,
                        UnitKind::ItemSupport,
                    );
                }
                if !s.word_bank.is_empty() {
                    push(
                        format!("{name} · 第 {} 題字庫", it.no),
                        &s.word_bank.join(", "),
                        UnitKind::WordBank,
                    );
                }
            }
        }
    }
    for v in &sheet.end_words {
        push(
            "字詞表".to_string(),
            &format!("{} {}", v.word, v.definition),
            UnitKind::KeyWord,
        );
    }
    lines
}
