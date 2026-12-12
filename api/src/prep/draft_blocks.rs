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
//!    options), common section names (Warm-up, Vocabulary, Exit ticket, 暖身, 字彙 …), Word heading
//!    styles, OCR's `Section-Header`, and circled numbers ❶ ① ➀ ⓵ … where they number the tasks
//!    rather than the questions in them ([`circled_tasks`]). With at least two of them, every other
//!    paragraph and table joins the task above it; without, each paragraph and table stays a block
//!    of its own as before.
//! 3. A block never passes [`MAX_FIELD_CHARS`] or a page break: a longer task goes on in the next
//!    block, paragraph by paragraph (one paragraph longer than that is cut between sentences).
//! 4. Over [`MAX_BLOCKS`], neighbouring blocks are merged, the weakest boundary and then the
//!    shortest pair first, a page break last, so 「原檔第 n 頁」 stays right.
//!
//! A draft whose text came from OCR is read from the layout-labelled blocks kept with it
//! ([`ocr_pieces`]), the way a Word draft is read from its file: in reading order, a
//! `Section-Header` as a heading, a `Table`'s rows and a `List-Group`'s items as one unit like a
//! Word table. An exam paper's 題組 (PDF, `materials::exam`) stays one block per group as before;
//! only step 4 applies to it. Each paragraph (table row) is a line of its block, which is what a
//! check's 「區塊 X 第 n 行」 counts.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::draft_check::DraftBlock;
use crate::lesson_text::{is_heading_like, Paragraph};
use crate::materials::ocr::html::{
    OcrPage, LABEL_LIST, LABEL_SECTION_HEADER, LABEL_TABLE, PICTURE_LABELS, SKIPPED_LABELS,
};
use crate::materials::ocr::job::in_order;
use crate::materials::{docx, extract};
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
    /// A picture OCR found came before it on its page: something was between it and the paragraph
    /// above, though no text.
    pub after_picture: bool,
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

impl From<extract::Block> for Piece {
    fn from(b: extract::Block) -> Self {
        Self {
            text: b.text,
            page: b.page,
            group: b.group,
            front: b.front,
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
    /// 「❶」 (style, number): a task, unless it is one of a run of items or not the draft's style.
    Circled(u8, u8),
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

/// Circled and dingbat numbers: first, last, style, the number of the first. Parenthesized ⑴
/// and full-stop ⒈ numbers are left out, like 「(1)」 and 「1.」: they number questions.
const CIRCLED: [(char, char, u8, u8); 9] = [
    ('①', '⑳', 0, 1),
    ('㉑', '㉟', 0, 21),
    ('㊱', '㊿', 0, 36),
    ('❶', '❿', 1, 1),
    ('⓫', '⓴', 1, 11),
    ('⓵', '⓾', 2, 1),
    ('➀', '➉', 3, 1),
    ('➊', '➓', 4, 1),
    ('㊀', '㊉', 5, 1),
];

/// A circled number as (style, number).
fn circled(c: char) -> Option<(u8, u8)> {
    CIRCLED
        .iter()
        .find(|(first, last, ..)| (*first..=*last).contains(&c))
        .map(|&(first, _, style, n)| (style, n + (c as u32 - first as u32) as u8))
}

/// A blank to fill in: 「____」 「＿＿」 「( )」 「（　）」.
static BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"__|＿|[(（][\s　]*[)）]").unwrap());

/// The circled number a paragraph starts with, unless another of the same style follows in it:
/// 「① apple ② pear」 is a line of options.
fn leading_circled(text: &str) -> Option<(u8, u8)> {
    let mut chars = text.trim_start().chars();
    let (style, n) = circled(chars.next()?)?;
    chars
        .all(|c| circled(c).is_none_or(|(other, _)| other != style))
        .then_some((style, n))
}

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

/// Whether a paragraph opens a task in its own words or numbers (「一、」 「Part A」 「(一)」
/// 「Task 1」 「Warm-up」), not by a heading style or a layout label. 「A.」 is decided with its
/// neighbours ([`units`]).
fn written_marker(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() <= 200
        && (TASK_MARK.is_match(text) || SUBTASK_MARK.is_match(text) || named(text))
}

/// Whether a paragraph that starts with a circled number reads like a task's title or
/// instruction (「❶ Look and say.」 「❸ Write.」 「① 暖身」) rather than a question, a blank to fill
/// in or an option (「① Who is Ben?」 「② Ben lives in a ____.」 「③ cat」).
fn task_like(text: &str) -> bool {
    let text = text.trim_start();
    let rest = text[text.chars().next().map_or(0, char::len_utf8)..].trim();
    let sentence = rest.ends_with(['.', '!', ':', '：', '。', '！']);
    let words = rest.split_whitespace().count();
    let wide = rest.chars().filter(|c| crate::text::is_cjk(*c)).count();
    !rest.ends_with(['?', '？'])
        && !BLANK.is_match(rest)
        && rest.chars().count() <= 80
        && (sentence || words >= 2 || wide >= 2)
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
    if let Some((style, n)) = leading_circled(text) {
        return Some(Marker::Circled(style, n));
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
    /// The circled number it starts with, also when a heading style opens it.
    circled: Option<(u8, u8)>,
    /// It opens a task in its own words or numbers ([`written_marker`], a section 「A.」).
    written: bool,
    table: bool,
    after_blank: bool,
    after_picture: bool,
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
                        circled: None,
                        written: false,
                        table: true,
                        after_blank: piece.after_blank,
                        after_picture: piece.after_picture,
                    }),
                }
                table = Some((t, row, cell));
            }
            None => {
                table = None;
                units.push(Unit {
                    marker: marker(&piece.text, piece.heading),
                    circled: leading_circled(&piece.text),
                    written: written_marker(&piece.text),
                    lines,
                    page: piece.page,
                    table: false,
                    after_blank: piece.after_blank,
                    after_picture: piece.after_picture,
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
            unit.written = unit.marker.is_some();
        }
    }
    let tasks = circled_tasks(&units);
    for (unit, task) in units.iter_mut().zip(tasks) {
        if matches!(unit.marker, Some(Marker::Circled(..))) {
            unit.marker = task.then_some(Marker::Opens(TASK));
        }
    }
    units
}

/// Which units' circled numbers open a task. Worksheets number their tasks with them (「❶ Sentence
/// Check」) as often as the questions and options in a task (「① Who is Ben?」), so they open
/// tasks only
///
/// 1. when the draft has fewer than two other task markers written in it (「一、」 「Part A」
///    「(一)」 「Warm-up」 …): with two, those are its tasks and the circled numbers number the
///    questions in them. One such line (a title 「Unit 2」, a 「Learning objectives」 box) does not
///    cut a draft. Heading styles and OCR's `Section-Header` do not count: OCR labels one task's
///    title a heading and the next one's plain text;
/// 2. in a style used at least twice that counts up: one that starts again (① after ②) numbers
///    the questions of each task. Of two such styles, the one with something between its numbers
///    (a task's text, a table, a picture OCR found) wins, else the first: ❶ tasks keep their ①
///    questions, and a stray 「① Bring your book.」 decides nothing;
/// 3. except in a run on neighbouring paragraphs counting on by one (「① Who?」 「② Where?」, a
///    question per paragraph), unless every number in the run reads like a task's title or
///    instruction ([`task_like`]): without its pictures, which OCR leaves out, one task can end
///    right where the next begins (「❶ Look and say.」 「❷ Listen and circle.」).
fn circled_tasks(units: &[Unit]) -> Vec<bool> {
    let mut opens = vec![false; units.len()];
    if units.iter().filter(|u| u.written).count() >= 2 {
        return opens;
    }
    // Each style's numbers in order, as (unit, number).
    let mut styles: BTreeMap<u8, Vec<(usize, u8)>> = BTreeMap::new();
    for (i, unit) in units.iter().enumerate() {
        if let Some((style, n)) = unit.circled {
            styles.entry(style).or_default().push((i, n));
        }
    }
    // The style that numbers the tasks, ranked (something between its numbers, the first), and
    // the units it opens.
    let mut best_rank: Option<(bool, Reverse<usize>)> = None;
    let mut best = Vec::new();
    for numbers in styles.into_values() {
        if numbers.len() < 2 || numbers.windows(2).any(|w| w[1].1 <= w[0].1) {
            continue;
        }
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for (k, &(i, n)) in numbers.iter().enumerate() {
            let next_to = k > 0 && {
                let (j, m) = numbers[k - 1];
                j + 1 == i && m + 1 == n && !units[i].after_picture
            };
            match runs.last_mut() {
                Some(run) if next_to => run.push(i),
                _ => runs.push(vec![i]),
            }
        }
        let apart = runs.iter().any(|run| run.len() == 1);
        let tasks: Vec<usize> = runs
            .into_iter()
            .filter(|run| run.len() == 1 || run.iter().all(|&i| task_like(&units[i].lines[0])))
            .flatten()
            .collect();
        let rank = (apart, Reverse(numbers[0].0));
        if !tasks.is_empty() && best_rank.is_none_or(|best| rank > best) {
            best_rank = Some(rank);
            best = tasks;
        }
    }
    for i in best {
        opens[i] = true;
    }
    opens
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

/// The paragraphs of a draft read by OCR, from the layout-labelled blocks kept with it
/// (`materials.ocr_pages`), in chandra's reading order and with their pages: a `Section-Header` is
/// a heading; the rows of a `Table` and the items of a `List-Group` stay together as one unit, a
/// line each, like a Word table; a picture is noted on the paragraph after it. A paragraph keeps
/// its 題組 and exam cover (`materials::exam`, set when OCR's text was stored), so an exam paper
/// is still cut by its groups. `None` when those blocks no longer give the material's
/// paragraphs (an exam paper rebuilt across its pages, a text changed since): the caller then
/// uses the paragraphs, like a Word draft whose file no longer matches.
pub(crate) fn ocr_pieces(pages: &[OcrPage], paragraphs: &[Paragraph]) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut tables = 0u32;
    for page in in_order(pages).into_iter().filter(|p| p.error.is_none()) {
        let mut picture = false;
        for block in &page.blocks {
            if SKIPPED_LABELS.contains(&block.label.as_str()) {
                picture |= PICTURE_LABELS.contains(&block.label.as_str());
                continue;
            }
            // The same lines `materials::ocr::html::paragraphs` made the material's paragraphs of.
            let lines: Vec<&str> = block
                .text
                .split('\n')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                continue;
            }
            let rows = matches!(block.label.as_str(), LABEL_TABLE | LABEL_LIST) && lines.len() > 1;
            let heading = (block.label == LABEL_SECTION_HEADER).then_some(2);
            for (row, line) in lines.into_iter().enumerate() {
                pieces.push(Piece {
                    text: line.to_string(),
                    page: Some(page.page),
                    heading,
                    cell: rows.then_some([tables, row as u32, 0]),
                    after_picture: row == 0 && picture,
                    ..Piece::default()
                });
            }
            picture = false;
            tables += u32::from(rows);
        }
    }
    let same = pieces.len() == paragraphs.len()
        && pieces
            .iter()
            .zip(paragraphs)
            .all(|(piece, stored)| piece.text == stored.text);
    same.then(|| {
        pieces
            .into_iter()
            .zip(paragraphs)
            .map(|(piece, stored)| Piece {
                group: stored.group.clone(),
                front: stored.front,
                ..piece
            })
            .collect()
    })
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
        for (text, style, n) in [
            ("❶ Sentence Check", 1, 1),
            ("❷Circle, Match & Say!", 1, 2),
            ("⓬ Review", 1, 12),
            ("① 暖身活動", 0, 1),
            ("⑳", 0, 20),
            ("㉑ Extra", 0, 21),
            ("⓷ Learn and Write", 2, 3),
            ("➀ Read", 3, 1),
            ("➓ Share", 4, 10),
            ("㊂ 寫作", 5, 3),
        ] {
            assert_eq!(
                marker(text, None),
                Some(Marker::Circled(style, n)),
                "{text}"
            );
        }
        for not in [
            "① apple ② pear ③ plum",
            "⑴ What did she say?",
            "⒈ Who came first?",
            "Match ❶ with a picture.",
        ] {
            assert_eq!(marker(not, None), None, "{not}");
        }
        // A heading style comes first; the number is still known for the draft's style.
        assert_eq!(
            marker("❶ Sentence Check", Some(2)),
            Some(Marker::Opens(SUBTASK))
        );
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
    fn circled_numbers_open_tasks_but_not_runs_of_items_or_a_second_style() {
        let blocks = blocks(
            [
                "My Ideal Pet",
                "Name: ________ Class: ____",
                "Content Objective: I can name pets and say what owners do.",
                "❶ Sentence Check",
                "Read the sentence and answer.",
                "① Where does Ben live?",
                "② Why does Kim get up early?",
                "❷ Circle, Match & Say!",
                "① Sing the chant.",
                "________________",
                "② Match the pets with the places.",
                "a. cage",
                "b. stable",
                "❸ Learn and Write",
                "1. Learn about the pets in the story.",
                "2. Write about your ideal pet.",
            ]
            .into_iter()
            .map(piece)
            .collect(),
        );
        assert_eq!(
            texts(&blocks),
            [
                "My Ideal Pet\nName: ________ Class: ____\nContent Objective: I can name pets and say what owners do.",
                "❶ Sentence Check\nRead the sentence and answer.\n① Where does Ben live?\n② Why does Kim get up early?",
                "❷ Circle, Match & Say!\n① Sing the chant.\n________________\n② Match the pets with the places.\na. cage\nb. stable",
                "❸ Learn and Write\n1. Learn about the pets in the story.\n2. Write about your ideal pet.",
            ]
        );
        // Tasks numbered ① … with their text between them.
        let blocks = super::blocks(
            [
                "① 暖身",
                "看圖說一說。",
                "② 閱讀",
                "讀短文。",
                "③ 寫作",
                "寫三句話。",
            ]
            .into_iter()
            .map(piece)
            .collect(),
        );
        assert_eq!(
            texts(&blocks),
            [
                "① 暖身\n看圖說一說。",
                "② 閱讀\n讀短文。",
                "③ 寫作\n寫三句話。"
            ]
        );
        // A run of numbered items is not a set of tasks: every paragraph stays a block.
        let blocks = super::blocks(
            ["Answer the questions.", "① Who?", "② Where?", "③ Why?"]
                .into_iter()
                .map(piece)
                .collect(),
        );
        assert_eq!(blocks.len(), 4);
    }

    fn cut(lines: &[&str]) -> Vec<String> {
        blocks(lines.iter().map(|text| piece(text)).collect())
            .into_iter()
            .map(|b| b.text)
            .collect()
    }

    #[test]
    fn circled_numbers_under_other_task_markers_number_their_questions() {
        // 「一、」 「二、」 are the tasks: ① ② are questions in the first one (two blocks, as before
        // circled numbers were read).
        assert_eq!(
            cut(&[
                "一、閱讀理解",
                "閱讀短文，回答問題。",
                "① Who is Ben?",
                "答：________",
                "② Where does he live?",
                "答：________",
                "二、寫作",
                "寫三句話。",
            ]),
            [
                "一、閱讀理解\n閱讀短文，回答問題。\n① Who is Ben?\n答：________\n② Where does he live?\n答：________",
                "二、寫作\n寫三句話。",
            ]
        );
        assert_eq!(
            cut(&[
                "Part A Reading",
                "Read and answer.",
                "① Who is Ben?",
                "________",
                "② Where does he live?",
                "________",
                "Part B Writing",
                "Write three sentences.",
            ]),
            [
                "Part A Reading\nRead and answer.\n① Who is Ben?\n________\n② Where does he live?\n________",
                "Part B Writing\nWrite three sentences.",
            ]
        );
        // One such line, a title, does not make them questions.
        assert_eq!(
            cut(&[
                "Unit 2 My Pets",
                "Name: ____",
                "❶ Read",
                "Read the story.",
                "❷ Write",
                "Write a story."
            ]),
            [
                "Unit 2 My Pets\nName: ____",
                "❶ Read\nRead the story.",
                "❷ Write\nWrite a story.",
            ]
        );
    }

    #[test]
    fn a_circled_style_that_starts_again_or_is_used_once_numbers_no_tasks() {
        // ① after ②: the questions of each part, numbered again. No other marker: every
        // paragraph stays a block.
        let lines = [
            "Read the story.",
            "① Who is Ben?",
            "________",
            "② Where does he live?",
            "________",
            "Write about your pet.",
            "① My pet is ________",
            "② It likes ________",
        ];
        assert_eq!(cut(&lines), lines);
        // A stray ① does not decide the style: the ❶ tasks still open blocks.
        assert_eq!(
            cut(&[
                "My Pets",
                "① Bring your book.",
                "❶ Read",
                "Read the story.",
                "❷ Write",
                "Write a story."
            ]),
            [
                "My Pets\n① Bring your book.",
                "❶ Read\nRead the story.",
                "❷ Write\nWrite a story.",
            ]
        );
        // Two styles: the one with text between its numbers numbers the tasks, also when the
        // other one's run reads like instructions.
        assert_eq!(
            cut(&[
                "❶ Read",
                "Read the story.",
                "① Look at the picture.",
                "② Say the words.",
                "❷ Write",
                "Write a story.",
            ]),
            [
                "❶ Read\nRead the story.\n① Look at the picture.\n② Say the words.",
                "❷ Write\nWrite a story.",
            ]
        );
    }

    #[test]
    fn tasks_next_to_each_other_open_blocks_when_they_read_like_tasks() {
        // OCR left out each task's picture: the instructions are next to each other.
        assert_eq!(
            cut(&[
                "My Pets",
                "Name: ____",
                "❶ Look and say.",
                "❷ Listen and circle.",
                "❸ Write.",
                "I like cats."
            ]),
            [
                "My Pets\nName: ____",
                "❶ Look and say.",
                "❷ Listen and circle.",
                "❸ Write.\nI like cats.",
            ]
        );
        // Questions, blanks and options one per paragraph stay items: every paragraph a block.
        for items in [
            [
                "Answer the questions.",
                "① Who?",
                "② Where?",
                "③ Why?",
                "Draw your pet.",
            ],
            [
                "Fill in the blanks.",
                "① Ben has a ____.",
                "② Kim feeds the ( ).",
                "③ 他住在哪裡？",
                "Draw your pet.",
            ],
            ["Circle one.", "① cat", "② dog", "③ 貓", "Draw your pet."],
        ] {
            assert_eq!(cut(&items), items);
        }
        // A picture OCR found between two numbers separates them like text does.
        use crate::materials::ocr::html::OcrBlock;
        let block = |label: &str, text: &str| OcrBlock {
            label: label.into(),
            text: text.into(),
            bbox: None,
        };
        let pages = vec![OcrPage {
            page: 1,
            blocks: vec![
                block("Section-Header", "My Pets"),
                block("Text", "Name: ____"),
                block("Text", "❶ Look"),
                block("Picture", ""),
                block("Text", "❷ Listen"),
                block("Figure", ""),
                block("Page-Footer", "1"),
                block("Text", "❸ Circle"),
                block("Picture", ""),
                block("Text", "I like cats."),
            ],
            pictures: 3,
            error: None,
        }];
        let read: Vec<String> = crate::materials::ocr::job::assemble(&pages)
            .blocks
            .into_iter()
            .map(|b| b.text)
            .collect();
        let (paragraphs, _) = crate::lesson_text::assign_paragraph_ids(&[], 0, read);
        let pieces = ocr_pieces(&pages, &paragraphs).expect("the blocks give the paragraphs");
        assert_eq!(
            pieces.iter().map(|p| p.after_picture).collect::<Vec<_>>(),
            [false, false, false, true, true, true]
        );
        assert_eq!(
            texts(&blocks(pieces)),
            [
                "My Pets\nName: ____",
                "❶ Look",
                "❷ Listen",
                "❸ Circle\nI like cats."
            ]
        );
        // The same lines with nothing between them are a run of options.
        assert_eq!(
            cut(&[
                "My Pets",
                "Name: ____",
                "❶ Look",
                "❷ Listen",
                "❸ Circle",
                "I like cats."
            ])
            .len(),
            6
        );
    }

    #[test]
    fn an_exam_read_by_ocr_keeps_its_groups() {
        use crate::materials::ocr::html::OcrBlock;
        let block = |label: &str, text: String| OcrBlock {
            label: label.into(),
            text,
            bbox: None,
        };
        let mut read = vec![
            block(
                "Section-Header",
                "112學年度第一學期 期中考 英語科試題".into(),
            ),
            block("Text", "考試時間：50分鐘 請將答案寫在答案卡".into()),
            block("Text", "一、單選題".into()),
        ];
        for i in 1..=8 {
            read.push(block(
                "Text",
                format!("{i}. ( ) Which one is a pet number {i}? (A) cat (B) desk (C) pen (D) cup"),
            ));
        }
        let pages = vec![OcrPage {
            page: 1,
            blocks: read,
            pictures: 0,
            error: None,
        }];
        // The material's paragraphs as the OCR job stores them, with their groups and cover.
        let assembled = crate::materials::ocr::job::assemble(&pages);
        let (mut paragraphs, _) = crate::lesson_text::assign_paragraph_ids(
            &[],
            0,
            assembled.blocks.iter().map(|b| b.text.clone()).collect(),
        );
        for (p, b) in paragraphs.iter_mut().zip(&assembled.blocks) {
            p.page = b.page;
            p.group = b.group.clone();
            p.front = b.front;
        }
        assert!(paragraphs.iter().any(|p| p.group.is_some() || p.front));
        let pieces = ocr_pieces(&pages, &paragraphs).expect("the blocks give the paragraphs");
        assert_eq!(
            pieces
                .iter()
                .map(|p| (p.group.clone(), p.front))
                .collect::<Vec<_>>(),
            paragraphs
                .iter()
                .map(|p| (p.group.clone(), p.front))
                .collect::<Vec<_>>()
        );
        let from_paragraphs = blocks(paragraphs.iter().cloned().map(Piece::from).collect());
        assert_eq!(texts(&blocks(pieces)), texts(&from_paragraphs));
        assert_eq!(from_paragraphs.len(), 11, "{:#?}", texts(&from_paragraphs));
    }

    #[test]
    fn a_draft_read_by_ocr_is_cut_by_its_layout_labels() {
        use crate::materials::ocr::html::OcrBlock;
        let block = |label: &str, text: &str| OcrBlock {
            label: label.into(),
            text: text.into(),
            bbox: None,
        };
        let page = |n: i32, blocks: Vec<OcrBlock>| OcrPage {
            page: n,
            blocks,
            pictures: 0,
            error: None,
        };
        let pages = vec![
            page(
                2,
                vec![
                    block("Section-Header", "Learn and Write"),
                    block("Text", "Write about your ideal pet."),
                    block("Page-Footer", "2"),
                ],
            ),
            page(
                1,
                vec![
                    block("Page-Header", "Unit 2 · Owners at Home"),
                    block("Section-Header", "My Ideal Pet"),
                    block("Text", "Name: ________"),
                    block("Section-Header", "Sentence Check"),
                    block(
                        "List-Group",
                        "Q1. Where does Ben live?\nQ2. Why does Kim get up early?",
                    ),
                    block("Text", "Circle and Match"),
                    block("Table", "Pet | Place\nrabbit | a. cage\nhorse | b. stable"),
                    block("Picture", ""),
                ],
            ),
            OcrPage::failed(3, "辨識逾時"),
            page(
                1,
                vec![block("Text", "A second answer for page 1 is not read.")],
            ),
        ];
        // The material's paragraphs, as the OCR job wrote them.
        let read: Vec<String> = crate::materials::ocr::job::assemble(&pages)
            .blocks
            .into_iter()
            .map(|b| b.text)
            .collect();
        let (paragraphs, _) = crate::lesson_text::assign_paragraph_ids(&[], 0, read);
        let pieces = ocr_pieces(&pages, &paragraphs).expect("the blocks give the paragraphs");
        assert_eq!(
            pieces.iter().map(|p| p.page).collect::<Vec<_>>(),
            [Some(1); 9]
                .into_iter()
                .chain([Some(2); 2])
                .collect::<Vec<_>>()
        );
        assert_eq!(pieces[0].heading, Some(2));
        assert_eq!(pieces[3].cell, Some([0, 0, 0]));
        assert_eq!(pieces[8].cell, Some([1, 2, 0]));
        let cut = blocks(pieces);
        assert_eq!(
            texts(&cut),
            [
                "My Ideal Pet\nName: ________",
                "Sentence Check\nQ1. Where does Ben live?\nQ2. Why does Kim get up early?\nCircle and Match\nPet | Place\nrabbit | a. cage\nhorse | b. stable",
                "Learn and Write\nWrite about your ideal pet.",
            ]
        );
        assert_eq!(
            cut.iter().map(|b| b.page).collect::<Vec<_>>(),
            [Some(1), Some(1), Some(2)]
        );
        // Paragraphs that are not what the blocks give: the caller uses the paragraphs.
        let mut edited = paragraphs.clone();
        edited[1].text = "Name: Kim".into();
        assert_eq!(ocr_pieces(&pages, &edited), None);
        assert_eq!(ocr_pieces(&pages, &paragraphs[1..]), None);
        assert_eq!(ocr_pieces(&[], &paragraphs), None);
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
