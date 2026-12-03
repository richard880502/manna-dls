//! An uploaded draft worksheet cut into blocks, one per task.
//!
//! A draft is checked block by block (`draft_check` cites 「區塊 B 第 3 行」) and can be carried
//! into a worksheet, where a block is one task. A Word file has a paragraph for every heading,
//! instruction, question, option and table cell, so taking every paragraph as a block put an
//! ordinary worksheet over [`MAX_BLOCKS`] before anything was checked. Here:
//!
//! 1. A table is one unit: a line per row, its cells joined by 「 | 」.
//! 2. A paragraph that opens a task starts a block ([`marker`]): 一、 (一) 第一部分, Roman
//!    numerals, Part / Section / Unit / Lesson, Task / Activity / Step, A. B. … (but not a run of
//!    options), common section names (Warm-up, Vocabulary, Exit ticket, 暖身, 字彙 …) and Word
//!    heading styles. With at least two of them, every other paragraph and table joins the task
//!    above it; without, each paragraph and table stays a block of its own as before.
//! 3. A block never passes [`MAX_FIELD_CHARS`] or a page break: a longer task goes on in the next
//!    block, paragraph by paragraph (one paragraph longer than that is cut between sentences).
//! 4. Over [`MAX_BLOCKS`], neighbouring blocks are merged, the weakest boundary and then the
//!    shortest pair first, a page break last, so 「原檔第 n 頁」 stays right.
//!
//! An exam paper's 題組 (PDF, `materials::exam`) stays one block per group as before; only step 4
//! applies to it. Each paragraph (table row) is a line of its block, which is what a check's
//! 「區塊 X 第 n 行」 counts.

use std::sync::LazyLock;

use regex::Regex;

use super::draft_check::DraftBlock;
use crate::materials::docx;
use crate::sop::{is_heading_like, Paragraph};
use crate::validation::MAX_FIELD_CHARS;
use crate::worksheet::MAX_BLOCKS;

/// One paragraph of an uploaded draft, with what is known about where it sits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Piece {
    pub text: String,
    pub page: Option<i32>,
    /// 題組 key (exam papers).
    pub group: Option<String>,
    /// Exam cover text.
    pub front: bool,
    /// Word heading level.
    pub heading: Option<u8>,
    /// `[table, row, cell]` (Word).
    pub cell: Option<[u32; 3]>,
    /// An empty paragraph came before it (Word).
    pub after_blank: bool,
}

impl From<Paragraph> for Piece {
    fn from(p: Paragraph) -> Self {
        Self {
            text: p.text,
            page: p.page,
            group: p.group,
            front: p.front,
            ..Self::default()
        }
    }
}

impl From<docx::Paragraph> for Piece {
    fn from(p: docx::Paragraph) -> Self {
        Self {
            text: p.shown(),
            heading: p.heading,
            cell: p.cell,
            after_blank: p.after_blank,
            ..Self::default()
        }
    }
}

// How far apart two neighbouring blocks are: merged weakest first when there are too many.
/// The same task cut for length, or plain paragraphs.
const SAME: u8 = 0;
/// An empty paragraph or a table edge between plain paragraphs.
const GAP: u8 = 1;
const SUBTASK: u8 = 2;
const TASK: u8 = 3;
/// Never merged while anything else can be: a block names the page it starts on.
const PAGE: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    /// Opens a task (`TASK` or `SUBTASK`).
    Opens(u8),
    /// 「A.」: a section, unless it is one of a run of options.
    Letter(u8),
}

const HAN_DIGITS: &str = "壹貳參肆伍陸柒捌玖拾一二三四五六七八九十";

/// 「一、」, 「第一部分」, 「II. 」, "Part A", "Unit 3", "Lesson Two".
static TASK_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:第\s*[{HAN_DIGITS}0-9０-９]{{1,3}}\s*(?:部\s*分|大\s*題|單\s*元|節|課|關|站)|[{HAN_DIGITS}]{{1,3}}\s*[、.．]|(?:I{{1,3}}|IV|VI{{0,3}}|IX|X)(?:\s*[、．]|\.\s)|(?i:(?:part|section|unit|lesson|chapter|module)(?:\s*\d{{1,2}}|\s+(?:[a-h]|[ivx]{{1,4}}|one|two|three|four|five|six|seven|eight|nine|ten))\b))"
    ))
    .unwrap()
});

/// 「(一)」, "Task 2", "Activity B", "Step 1".
static SUBTASK_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:[(（]\s*[{HAN_DIGITS}]{{1,3}}\s*[)）]|(?i:(?:task|activity|step|stage|exercise|practice|round|station)(?:\s*\d{{1,2}}|\s+(?:[a-h]|one|two|three|four|five|six))\b))"
    ))
    .unwrap()
});

/// 「A. Warm-up」.
static LETTER_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-H])\s*[.．、]\s*\S").unwrap());

/// Section names a worksheet task often starts with. Longer names first where one starts
/// another.
const NAMES: &[&str] = &[
    "warm-up",
    "warm up",
    "warmup",
    "warmer",
    "lead-in",
    "lead in",
    "pre-reading",
    "while-reading",
    "post-reading",
    "pre-listening",
    "while-listening",
    "post-listening",
    "before you read",
    "while you read",
    "after you read",
    "reading comprehension",
    "comprehension check",
    "comprehension",
    "reading",
    "vocabulary",
    "word bank",
    "key words",
    "keywords",
    "grammar",
    "sentence patterns",
    "listening",
    "speaking",
    "writing",
    "pronunciation",
    "discussion",
    "group work",
    "pair work",
    "role play",
    "role-play",
    "presentation",
    "reflection",
    "self-assessment",
    "self assessment",
    "self-evaluation",
    "peer review",
    "exit ticket",
    "exit slip",
    "exit card",
    "homework",
    "assignment",
    "review",
    "wrap-up",
    "wrap up",
    "extension",
    "challenge",
    "summary",
    "graphic organizer",
    "cloze",
    "translation",
    "learning objectives",
    "learning goals",
    "learning targets",
    "objectives",
    "brainstorming",
    "quiz",
    "answer key",
    "think and share",
];

const NAMES_ZH: &[&str] = &[
    "暖身",
    "引起動機",
    "課前",
    "預習",
    "閱讀理解",
    "閱讀",
    "字彙",
    "單字",
    "詞彙",
    "文法",
    "句型",
    "聽力",
    "口說",
    "寫作",
    "翻譯",
    "小組討論",
    "討論",
    "分組",
    "反思",
    "省思",
    "自我評量",
    "自評",
    "延伸",
    "挑戰",
    "回家作業",
    "作業",
    "課後",
    "出場券",
    "離場券",
    "總結",
    "統整",
    "學習目標",
    "學習重點",
    "心智圖",
    "克漏字",
    "解答",
    "複習",
    "課堂活動",
];

/// Whether a paragraph starts with a section name: 「Warm-up」, 「Vocabulary: match …」,
/// 「字彙練習」, 「暖身（5 分鐘）」. A word list ("review (v.) 複習") and prose ("Reading is …")
/// do not.
fn named(text: &str) -> bool {
    let english = text.starts_with(|c: char| c.is_ascii_uppercase())
        && NAMES.iter().any(|name| {
            let Some(rest) = text
                .get(..name.len())
                .filter(|head| head.eq_ignore_ascii_case(name))
                .map(|_| &text[name.len()..])
            else {
                return false;
            };
            match rest.chars().next() {
                None => true,
                Some(c) if c.is_ascii_alphanumeric() => false,
                Some(':' | '：' | '-' | '–' | '—' | '|' | '｜' | '/' | '（') => true,
                Some(c) if c.is_whitespace() => {
                    !rest.trim_start().starts_with('(') && is_heading_like(text)
                }
                Some(_) => false,
            }
        });
    english
        || NAMES_ZH.iter().any(|name| {
            let Some(rest) = text.strip_prefix(name) else {
                return false;
            };
            match rest.chars().next() {
                None => true,
                Some(
                    ':' | '：' | '、' | '-' | '–' | '—' | '|' | '｜' | '/' | '(' | '（' | ' '
                    | '　',
                ) => true,
                Some(_) => text.chars().count() <= 12 && is_heading_like(text),
            }
        })
}

fn marker(text: &str, heading: Option<u8>) -> Option<Marker> {
    let text = text.trim();
    if text.chars().count() > 200 {
        return None;
    }
    if TASK_MARK.is_match(text) || heading == Some(1) {
        return Some(Marker::Opens(TASK));
    }
    if heading.is_some_and(|level| level <= 3) || SUBTASK_MARK.is_match(text) || named(text) {
        return Some(Marker::Opens(SUBTASK));
    }
    LETTER_MARK
        .captures(text)
        .map(|c| Marker::Letter(c[1].as_bytes()[0]))
}

/// A paragraph, or a whole table.
#[derive(Debug)]
struct Unit {
    lines: Vec<String>,
    page: Option<i32>,
    marker: Option<Marker>,
    table: bool,
    after_blank: bool,
}

impl Unit {
    fn chars(&self) -> usize {
        self.lines.iter().map(|l| l.chars().count()).sum::<usize>() + self.lines.len()
            - usize::from(!self.lines.is_empty())
    }

    fn opens(&self) -> Option<u8> {
        match self.marker {
            Some(Marker::Opens(strength)) => Some(strength),
            _ => None,
        }
    }
}

/// Text longer than `max` characters cut into pieces of at most `max`: after a sentence in the
/// second half of a piece, else at a space there, else at `max`.
fn split_long(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while rest.chars().count() > max {
        let cut = rest.char_indices().nth(max).map_or(rest.len(), |(i, _)| i);
        let head = &rest[..cut];
        let half = head.char_indices().nth(max / 2).map_or(0, |(i, _)| i);
        let sentence = head[half..]
            .char_indices()
            .rfind(|(_, c)| matches!(c, '.' | '!' | '?' | ';' | '。' | '！' | '？' | '；'))
            .map(|(i, c)| half + i + c.len_utf8());
        let space = head[half..]
            .char_indices()
            .rfind(|(_, c)| c.is_whitespace())
            .map(|(i, _)| half + i);
        let at = sentence.or(space).filter(|&at| at > 0).unwrap_or(cut);
        out.push(rest[..at].trim().to_string());
        rest = rest[at..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

/// The paragraphs of an upload as units: a table's paragraphs become one unit, a line per row.
fn units(pieces: Vec<Piece>) -> Vec<Unit> {
    let mut units: Vec<Unit> = Vec::new();
    let mut table: Option<(u32, u32, u32)> = None;
    for piece in pieces {
        let lines = split_long(&piece.text, MAX_FIELD_CHARS);
        if lines.is_empty() {
            continue;
        }
        match piece.cell {
            Some([t, row, cell]) => {
                let unit = units
                    .last_mut()
                    .filter(|u| u.table && table.is_some_and(|(at, ..)| at == t));
                match (unit, table) {
                    (Some(unit), Some((_, last_row, last_cell))) => {
                        let joined = lines.join(" ");
                        if row != last_row {
                            unit.lines.push(joined);
                        } else {
                            let line = unit.lines.last_mut().expect("a table unit has a line");
                            line.push_str(if cell != last_cell { " | " } else { " " });
                            line.push_str(&joined);
                        }
                    }
                    _ => units.push(Unit {
                        lines: vec![lines.join(" ")],
                        page: piece.page,
                        marker: None,
                        table: true,
                        after_blank: piece.after_blank,
                    }),
                }
                table = Some((t, row, cell));
            }
            None => {
                table = None;
                units.push(Unit {
                    marker: marker(&piece.text, piece.heading),
                    lines,
                    page: piece.page,
                    table: false,
                    after_blank: piece.after_blank,
                });
            }
        }
    }
    // A row can grow past the limit: cut it like a long paragraph.
    for unit in units.iter_mut().filter(|u| u.table) {
        unit.lines = unit
            .lines
            .iter()
            .flat_map(|line| split_long(line, MAX_FIELD_CHARS))
            .collect();
    }
    // 「A.」 「B.」 on neighbouring paragraphs are options, not sections.
    let letters: Vec<Option<u8>> = units
        .iter()
        .map(|u| match u.marker {
            Some(Marker::Letter(c)) => Some(c),
            _ => None,
        })
        .collect();
    for (i, unit) in units.iter_mut().enumerate() {
        if let Some(c) = letters[i] {
            let before = i.checked_sub(1).and_then(|j| letters[j]) == Some(c.wrapping_sub(1));
            let after = letters.get(i + 1).copied().flatten() == Some(c + 1);
            unit.marker = (!before && !after).then_some(Marker::Opens(SUBTASK));
        }
    }
    units
}

#[derive(Debug)]
struct Block {
    lines: Vec<String>,
    page: Option<i32>,
    chars: usize,
}

/// Blocks in order, and how far apart each is from the next.
#[derive(Debug, Default)]
struct Blocks {
    blocks: Vec<Block>,
    apart: Vec<u8>,
}

impl Blocks {
    fn start(&mut self, line: String, page: Option<i32>, apart: u8) {
        if !self.blocks.is_empty() {
            self.apart.push(apart);
        }
        self.blocks.push(Block {
            chars: line.chars().count(),
            lines: vec![line],
            page,
        });
    }

    /// Adds the line to the last block when it fits there.
    fn append(&mut self, line: String, page: Option<i32>) -> Result<(), String> {
        let len = line.chars().count();
        match self.blocks.last_mut() {
            Some(b) if b.page == page && b.chars + 1 + len <= MAX_FIELD_CHARS => {
                b.chars += 1 + len;
                b.lines.push(line);
                Ok(())
            }
            _ => Err(line),
        }
    }

    fn page_break(&self, page: Option<i32>) -> bool {
        self.blocks.last().is_some_and(|b| b.page != page)
    }

    /// Appends the line to the last block, or starts the next one with it.
    fn push(&mut self, line: String, page: Option<i32>) {
        if let Err(line) = self.append(line, page) {
            let apart = if self.page_break(page) { PAGE } else { SAME };
            self.start(line, page, apart);
        }
    }

    /// Adds a unit: in a new block when `new` says how far apart it is from the last one,
    /// otherwise on in the last block. A table that does not fit there whole starts a block of
    /// its own; a paragraph goes on in the next block.
    fn add(&mut self, unit: Unit, new: Option<u8>) {
        let page = unit.page;
        let page_break = self.page_break(page);
        let chars = unit.chars();
        let fits_last = !page_break
            && self
                .blocks
                .last()
                .is_some_and(|b| b.chars + 1 + chars <= MAX_FIELD_CHARS);
        let mut lines = unit.lines.into_iter();
        if new.is_none() && (fits_last || !unit.table || chars > MAX_FIELD_CHARS) {
            for line in lines {
                self.push(line, page);
            }
            return;
        }
        let Some(first) = lines.next() else { return };
        let apart = if page_break {
            PAGE
        } else {
            new.unwrap_or(SAME)
        };
        self.start(first, page, apart);
        for line in lines {
            self.push(line, page);
        }
    }

    /// Merges neighbours until there are at most [`MAX_BLOCKS`]: the weakest boundary first,
    /// then the shortest pair. Stops when no pair fits in one block (the draft is too long).
    fn fit(&mut self) {
        while self.blocks.len() > MAX_BLOCKS {
            let best = (0..self.blocks.len() - 1)
                .filter(|&i| self.blocks[i].chars + 1 + self.blocks[i + 1].chars <= MAX_FIELD_CHARS)
                .min_by_key(|&i| {
                    (
                        self.apart[i],
                        self.blocks[i].chars + self.blocks[i + 1].chars,
                    )
                });
            let Some(i) = best else { break };
            let next = self.blocks.remove(i + 1);
            self.apart.remove(i);
            let block = &mut self.blocks[i];
            block.chars += 1 + next.chars;
            block.lines.extend(next.lines);
        }
    }

    fn finish(mut self) -> Vec<DraftBlock> {
        self.fit();
        self.blocks
            .into_iter()
            .map(|b| DraftBlock {
                text: b.lines.join("\n"),
                page: b.page,
                from: None,
            })
            .collect()
    }
}

/// An exam paper as before: the paragraphs of one 題組 on one page share a block, every other
/// paragraph is a block of its own.
fn exam_blocks(pieces: Vec<Piece>) -> Blocks {
    let mut out = Blocks::default();
    let mut last_group = None;
    for piece in pieces {
        let group = piece.group;
        let joins = out.blocks.last().is_some_and(|block| {
            group.is_some()
                && group == last_group
                && piece.page == block.page
                && block.chars + piece.text.chars().count() < MAX_FIELD_CHARS
        });
        if joins {
            let block = out.blocks.last_mut().expect("checked above");
            block.chars += 1 + piece.text.chars().count();
            block.lines.push(piece.text);
        } else {
            let apart = if out.page_break(piece.page) {
                PAGE
            } else {
                SAME
            };
            out.start(piece.text, piece.page, apart);
        }
        last_group = group;
    }
    out
}

/// The blocks of an uploaded draft (see the module documentation). The caller checks the
/// total length first: within [`super::draft_check::MAX_DRAFT_CHARS`] there are always at most
/// [`MAX_BLOCKS`] blocks.
pub(crate) fn blocks(pieces: Vec<Piece>) -> Vec<DraftBlock> {
    if pieces.iter().any(|p| p.group.is_some() || p.front) {
        return exam_blocks(pieces).finish();
    }
    let units = units(pieces);
    let tasks = units.iter().filter(|u| u.opens().is_some()).count() >= 2;
    let mut out = Blocks::default();
    let mut after_table = false;
    for unit in units {
        let new = if tasks {
            unit.opens()
        } else if unit.after_blank || unit.table || after_table {
            Some(unit.opens().unwrap_or(GAP))
        } else {
            Some(unit.opens().unwrap_or(SAME))
        };
        after_table = unit.table;
        out.add(unit, new);
    }
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str) -> Piece {
        Piece {
            text: text.into(),
            ..Piece::default()
        }
    }

    fn texts(blocks: &[DraftBlock]) -> Vec<&str> {
        blocks.iter().map(|b| b.text.as_str()).collect()
    }

    #[test]
    fn task_markers_are_recognised() {
        for opens in [
            "一、Warm-up",
            "二. 閱讀理解",
            "第一部分 字彙",
            "第 2 大題",
            "II. Pre-reading",
            "III、Writing",
            "Part A",
            "Part 2: Reading",
            "Section B Vocabulary",
            "Unit 3",
            "Lesson Two",
            "(一) 選擇題",
            "（二）簡答",
            "Task 1",
            "Activity B: Pair work",
            "Step 3",
            "Warm-up",
            "Warm-up Activity",
            "Vocabulary: Match the words with their meanings.",
            "Exit ticket",
            "Reading Comprehension",
            "Graphic Organizer（10 min）",
            "暖身",
            "字彙練習",
            "閱讀（一）",
            "回家作業：寫一段話",
        ] {
            assert!(
                matches!(marker(opens, None), Some(Marker::Opens(_))),
                "{opens}"
            );
        }
        for not in [
            "1. What did Mrs. Lin put outside her shop?",
            "(1) She was kind.",
            "(A) umbrella",
            "Reading is fun.",
            "review (v.) 複習",
            "grammar",
            "Particular people came.",
            "Unite the class.",
            "I.e. the story ends here.",
            "Part of the story is sad.",
            "閱讀下列文章，並回答問題。",
            "Name: ________ Class: ____",
        ] {
            assert!(
                !matches!(marker(not, None), Some(Marker::Opens(_))),
                "{not}"
            );
        }
        assert_eq!(marker("A. Warm-up", None), Some(Marker::Letter(b'A')));
        assert_eq!(marker("Plain words", Some(1)), Some(Marker::Opens(TASK)));
        assert_eq!(marker("Plain words", Some(2)), Some(Marker::Opens(SUBTASK)));
        assert_eq!(marker("Plain words", Some(4)), None);
    }

    #[test]
    fn a_worksheet_is_cut_into_tasks_with_its_table_and_options_kept_together() {
        let mut pieces: Vec<Piece> = [
            "Lesson 3 Worksheet",
            "Name: ________",
            "A. Warm-up",
            "Look at the picture.",
            "B. Reading",
            "1. Who put out the stand?",
            "A. Mrs. Lin",
            "B. Her son",
            "C. A neighbor",
            "2. Why did the neighbors laugh?",
        ]
        .into_iter()
        .map(piece)
        .collect();
        for (row, cells) in [["Who", "What"], ["Mrs. Lin", "an umbrella stand"]]
            .iter()
            .enumerate()
        {
            for (cell, text) in cells.iter().enumerate() {
                pieces.push(Piece {
                    cell: Some([0, row as u32, cell as u32]),
                    ..piece(text)
                });
            }
        }
        pieces.push(piece("Exit ticket"));
        pieces.push(piece("Write one thing you learned."));
        let blocks = blocks(pieces);
        assert_eq!(
            texts(&blocks),
            [
                "Lesson 3 Worksheet\nName: ________",
                "A. Warm-up\nLook at the picture.",
                "B. Reading\n1. Who put out the stand?\nA. Mrs. Lin\nB. Her son\nC. A neighbor\n2. Why did the neighbors laugh?\nWho | What\nMrs. Lin | an umbrella stand",
                "Exit ticket\nWrite one thing you learned.",
            ]
        );
    }

    #[test]
    fn without_task_markers_paragraphs_stay_blocks_as_before() {
        let blocks = blocks(vec![piece("Content objective"), piece("Read the story.")]);
        assert_eq!(texts(&blocks), ["Content objective", "Read the story."]);
        // One heading is not enough to cut by.
        let blocks = super::blocks(vec![
            Piece {
                heading: Some(1),
                ..piece("Title")
            },
            piece("One."),
            piece("Two."),
        ]);
        assert_eq!(blocks.len(), 3);
    }

    #[test]
    fn too_many_blocks_are_merged_shortest_and_weakest_first_without_crossing_pages() {
        // 130 short paragraphs on two pages, with an empty line before every tenth.
        let pieces: Vec<Piece> = (0..130)
            .map(|i| Piece {
                text: format!("Line {i}."),
                page: Some(if i < 65 { 1 } else { 2 }),
                after_blank: i % 10 == 0,
                ..Piece::default()
            })
            .collect();
        let blocks = blocks(pieces);
        assert!(blocks.len() <= MAX_BLOCKS);
        let lines: Vec<&str> = blocks.iter().flat_map(|b| b.text.lines()).collect();
        let expected: Vec<String> = (0..130).map(|i| format!("Line {i}.")).collect();
        assert_eq!(lines, expected, "order is kept");
        for block in &blocks {
            let first: usize = block.text[5..block.text.find('.').unwrap()]
                .parse()
                .unwrap();
            let last_line = block.text.lines().last().unwrap();
            let last: usize = last_line[5..last_line.len() - 1].parse().unwrap();
            let page = |i: usize| Some(if i < 65 { 1 } else { 2 });
            assert_eq!(block.page, page(first));
            assert_eq!(block.page, page(last), "{block:?} crosses a page");
            // Merged within the paragraphs between empty lines first.
            assert_eq!(first / 10, last / 10, "{block:?}");
        }
    }

    #[test]
    fn a_long_task_goes_on_in_the_next_block_and_a_long_paragraph_is_cut_between_sentences() {
        let sentence = "The neighbors brought their umbrellas back every rainy morning. ";
        let long = sentence.repeat(MAX_FIELD_CHARS / sentence.len() + 10);
        let pieces = vec![
            piece("一、Reading"),
            piece(&long),
            piece("Answer the questions."),
            piece("二、Writing"),
            piece("Write a summary."),
        ];
        let blocks = blocks(pieces);
        assert!(blocks
            .iter()
            .all(|b| b.text.chars().count() <= MAX_FIELD_CHARS));
        assert_eq!(blocks.len(), 3, "{:#?}", texts(&blocks));
        assert!(blocks[0].text.starts_with("一、Reading\nThe neighbors"));
        assert!(blocks[0].text.ends_with("morning."), "{}", blocks[0].text);
        assert!(blocks[1].text.ends_with("morning.\nAnswer the questions."));
        assert_eq!(blocks[2].text, "二、Writing\nWrite a summary.");
        let rejoined: String = blocks[..2]
            .iter()
            .map(|b| b.text.replace('\n', " "))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            rejoined.split_whitespace().collect::<Vec<_>>(),
            format!("一、Reading {long} Answer the questions.")
                .split_whitespace()
                .collect::<Vec<_>>()
        );
        assert_eq!(split_long("abcdef", 4), ["abcd", "ef"]);
    }

    #[test]
    fn an_exam_keeps_its_groups_and_pages() {
        let p = |text: &str, page: i32, group: Option<&str>| Piece {
            text: text.into(),
            page: Some(page),
            group: group.map(String::from),
            ..Piece::default()
        };
        let blocks = blocks(vec![
            p("一、詞彙題", 1, None),
            p("1. The stand was ____.", 1, None),
            p("第 2 至 3 題為題組", 1, Some("2-3")),
            p("A passage.", 1, Some("2-3")),
            p("2. Why?", 2, Some("2-3")),
            p("3. How?", 2, Some("2-3")),
        ]);
        assert_eq!(
            texts(&blocks),
            [
                "一、詞彙題",
                "1. The stand was ____.",
                "第 2 至 3 題為題組\nA passage.",
                "2. Why?\n3. How?"
            ]
        );
        assert_eq!(
            blocks.iter().map(|b| b.page).collect::<Vec<_>>(),
            [Some(1), Some(1), Some(1), Some(2)]
        );
    }
}
