//! The tools of the prep chat and the working copy they edit (docs/PREP_CHAT.md section 3).
//!
//! Every tool edits `Work::content`, an in-memory copy of the worksheet's latest version, and
//! checks what it writes with the checks the rest of the platform uses (`check_block_change` for
//! blocks, the sentence-frame and hint checks, the word list, the picture limits). A change that
//! fails a check is not made: the reasons go back to the model, which may try again (a tool may
//! fail 3 times on one block: the first try and 2 retries). Nothing reaches the database here.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::chat::ToolSpec;
use crate::ai::schema::{enum_of, integer, nullable, obj, s_max, strings_max};
use crate::prep::revision::{
    block_name, check_block_change, revised_block, same_content, sheet_objectives,
};
use crate::prep::{RawChange, CODE_CHARS};
use crate::text::clip_chars;
use crate::vocabulary::Lexicon;
use crate::worksheet::checks::pattern_leak::{LeakRule, MSG_WOULD_TELL};
use crate::worksheet::checks::real_quotes::rewrites_a_quote;
use crate::worksheet::checks::{item_frame, item_hint};
use crate::worksheet::images::{self, SlotState, WorksheetImages};
use crate::worksheet::organizer::is_placeholder_label;
use crate::worksheet::revise::{revision_levels, sheet_index};
use crate::worksheet::revise::{MAX_STEPS, MEANING_CHARS, SCAFFOLD_STEP_CHARS};
use crate::worksheet::schemas::RawOutItem;
use crate::worksheet::store::Worksheet;
use crate::worksheet::table::RawTable;
use crate::worksheet::template::{
    ITEM_ANSWER_CHARS, ITEM_OPTIONS, ITEM_OPTION_CHARS, ITEM_PROMPT_CHARS,
    SECTION_INSTRUCTIONS_CHARS, SECTION_TITLE_CHARS,
};
use crate::worksheet::words::{self, occurs_in, valid_word, WORD_CHARS};
use crate::worksheet::{
    key_vocab, AnswerFormat, Block, BlockKind, Content, Item, Level, Organizer, Origin, Scaffold,
    ScaffoldType, VocabLang, ANSWER_FORMATS, FMT_ORGANIZER, KIND_STEPS, KIND_WORD_LIST,
    MAX_BANK_WORDS, MAX_BLOCKS,
};

/// A failed tool may be tried again twice on the same block.
pub const MAX_ATTEMPTS: u32 = 3;
const MAX_VOCAB_ADD: usize = 10;

pub const T_READ: &str = "read_block";
pub const T_EDIT: &str = "edit_block";
pub const T_SCAFFOLDS: &str = "edit_scaffolds";
pub const T_VOCAB: &str = "edit_key_vocabulary";
pub const T_REDRAW: &str = "redraw_picture";
pub const T_ADD: &str = "add_block";
pub const T_REMOVE: &str = "remove_block";
pub const T_MOVE: &str = "move_block";

// ---------------------------------------------------------------- the specs

fn item_schema() -> Value {
    obj(vec![
        ("answer_format", enum_of(&ANSWER_FORMATS)),
        ("prompt", s_max(ITEM_PROMPT_CHARS)),
        ("options", strings_max(ITEM_OPTIONS, ITEM_OPTION_CHARS)),
        ("answer", s_max(ITEM_ANSWER_CHARS)),
        ("table", crate::worksheet::table::schema()),
    ])
}

fn items_schema() -> Value {
    json!({ "type": "array", "items": item_schema(), "maxItems": crate::prep::CHANGE_ITEMS_MAX })
}

fn numbered(field: &str, chars: usize) -> Value {
    json!({
        "type": "array", "maxItems": 30,
        "items": obj(vec![("item_no", integer()), (field, s_max(chars))]),
    })
}

/// The tools offered to the model, every parameter list a strict JSON schema (optional
/// parameters are nullable). Always the same list, in the same order: the request prefix stays
/// the same for the prompt cache.
pub fn specs() -> Vec<ToolSpec> {
    let block_id = || s_max(CODE_CHARS);
    vec![
        ToolSpec {
            name: T_READ,
            description: "讀一區的完整內容：每一題（含參考答案與表格）、程序鷹架與句型框架全文、字詞表、字義註解、圖片格。改題目、鷹架、字詞表或圖之前先讀；只改標題或作答指示不用先讀。",
            parameters: obj(vec![("block_id", block_id())]),
        },
        ToolSpec {
            name: T_EDIT,
            description: "修改一區的標題、作答指示或題目。title、instructions 給 null 表示不改；items 給 null 表示題目不改，否則要寫出這一區完整的題目清單（沒改的題目照抄，包含表格），會整個取代這一區的題目。題幹或作答方式改了的題目，原本的提示與句型框架會拿掉（它們是為舊題目寫的），需要的話再用 edit_scaffolds 寫新的。這個工具寫不了圖像組織的圖表內容：要做比較表、填好欄名與格子，請用「表格整理」並寫 table。",
            parameters: obj(vec![
                ("block_id", block_id()),
                ("title", nullable(s_max(SECTION_TITLE_CHARS))),
                ("instructions", nullable(s_max(SECTION_INSTRUCTIONS_CHARS))),
                ("items", nullable(items_schema())),
            ]),
        },
        ToolSpec {
            name: T_SCAFFOLDS,
            description: "修改一區的鷹架：steps（程序鷹架的步驟）、frames（逐題的句型框架，frame 給空字串表示拿掉）、hints（逐題的提示，hint 給空字串表示拿掉）、word_bank（Word bank 的字、字義語言與要印出字義的字）。不改的部分給 null。item_no 是這一區題目的順序（從 1 開始）。",
            parameters: obj(vec![
                ("block_id", block_id()),
                ("steps", nullable(strings_max(MAX_STEPS, SCAFFOLD_STEP_CHARS))),
                ("frames", nullable(numbered("frame", crate::worksheet::checks::ITEM_FRAME_CHARS))),
                ("hints", nullable(numbered("hint", crate::worksheet::checks::ITEM_HINT_CHARS))),
                (
                    "word_bank",
                    nullable(obj(vec![
                        ("words", strings_max(MAX_BANK_WORDS, WORD_CHARS)),
                        ("lang", enum_of(&["en", "zh"])),
                        ("show_meaning", strings_max(MAX_BANK_WORDS, WORD_CHARS)),
                    ])),
                ),
            ]),
        },
        ToolSpec {
            name: T_VOCAB,
            description: "增減 Key Vocabulary（字詞表）的字，或切換字義語言。add 的字要出現在教材或這一區裡；級別由平台查詞彙表，不用寫。block_id 給 null 表示有 Key Vocabulary 的那一區。language 給 null 表示不改字義語言（en 英文、zh 中文、both 中英雙語：先英文再中文）；學習單有好幾個版本時，每一版都改成這一種。",
            parameters: obj(vec![
                ("block_id", nullable(block_id())),
                (
                    "add",
                    json!({ "type": "array", "maxItems": MAX_VOCAB_ADD, "items": obj(vec![
                        ("word", s_max(WORD_CHARS)),
                        ("pos", s_max(20)),
                        ("definition", s_max(MEANING_CHARS)),
                        ("meaning_zh", s_max(60)),
                    ]) }),
                ),
                ("remove", strings_max(MAX_VOCAB_ADD, WORD_CHARS)),
                ("language", nullable(enum_of(&["en", "zh", "both"]))),
            ]),
        },
        ToolSpec {
            name: T_REDRAW,
            description: "依老師的要求重畫一張圖。note 是給繪圖的簡短說明（英文或中文，例如要改成女生、不要有文字）。每份學習單的重畫次數有上限；圖在整輪結束、新版本寫好之後才開始畫。",
            parameters: obj(vec![
                ("slot_id", s_max(CODE_CHARS)),
                ("note", s_max(crate::worksheet::images::HINT_CHARS)),
            ]),
        },
        ToolSpec {
            name: T_ADD,
            description: "新增一個活動區塊（title、instructions、items 的規則同 edit_block）。after_block_id 給 null 表示放在最前面。",
            parameters: obj(vec![
                ("after_block_id", nullable(block_id())),
                ("title", s_max(SECTION_TITLE_CHARS)),
                ("instructions", s_max(SECTION_INSTRUCTIONS_CHARS)),
                ("items", items_schema()),
            ]),
        },
        ToolSpec {
            name: T_REMOVE,
            description: "關閉一個區塊（不會真的刪除，老師可以復原）。學習單至少要留一個區塊。",
            parameters: obj(vec![("block_id", block_id())]),
        },
        ToolSpec {
            name: T_MOVE,
            description: "調整區塊的順序：把 block_id 移到 after_block_id 後面；after_block_id 給 null 表示移到最前面。",
            parameters: obj(vec![
                ("block_id", block_id()),
                ("after_block_id", nullable(block_id())),
            ]),
        },
    ]
}

// ---------------------------------------------------------------- arguments

#[derive(Deserialize)]
struct ReadArgs {
    block_id: String,
}

#[derive(Deserialize)]
struct EditArgs {
    block_id: String,
    title: Option<String>,
    instructions: Option<String>,
    items: Option<Vec<RawOutItem>>,
}

#[derive(Deserialize)]
struct Numbered {
    item_no: i64,
    #[serde(default)]
    frame: String,
}

#[derive(Deserialize)]
struct HintNo {
    item_no: i64,
    #[serde(default)]
    hint: String,
}

#[derive(Deserialize)]
struct BankArgs {
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    show_meaning: Vec<String>,
}

#[derive(Deserialize)]
struct ScaffoldArgs {
    block_id: String,
    steps: Option<Vec<String>>,
    frames: Option<Vec<Numbered>>,
    hints: Option<Vec<HintNo>>,
    word_bank: Option<BankArgs>,
}

#[derive(Deserialize)]
struct AddWord {
    word: String,
    #[serde(default)]
    pos: String,
    #[serde(default)]
    definition: String,
    #[serde(default)]
    meaning_zh: String,
}

#[derive(Deserialize)]
struct VocabArgs {
    block_id: Option<String>,
    #[serde(default)]
    add: Vec<AddWord>,
    #[serde(default)]
    remove: Vec<String>,
    language: Option<String>,
}

#[derive(Deserialize)]
struct RedrawArgs {
    slot_id: String,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
struct AddBlockArgs {
    after_block_id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    instructions: String,
    #[serde(default)]
    items: Vec<RawOutItem>,
}

#[derive(Deserialize)]
struct RemoveArgs {
    block_id: String,
}

#[derive(Deserialize)]
struct MoveArgs {
    block_id: String,
    after_block_id: Option<String>,
}

/// The questions (「第 2 題」, by position) whose hint or sentence frame the edit took away: a
/// question whose stem or answer format changed loses the ones written for the old question
/// ([`revised_block`]), and the model is told so it can write new ones (#536).
fn cleared_supports(old: &Block, new: &Block) -> Vec<String> {
    old.items
        .iter()
        .zip(&new.items)
        .enumerate()
        .filter(|(_, (o, n))| {
            (!o.hint.trim().is_empty() && n.hint.trim().is_empty())
                || (!o.frame.trim().is_empty() && n.frame.trim().is_empty())
        })
        .map(|(k, _)| format!("第 {} 題", k + 1))
        .collect()
}

/// A 圖像組織 question's chart when none of its cells has anything written in it.
fn blank_organizer(item: &Item) -> Option<&Organizer> {
    if item.format() != Some(AnswerFormat::from(FMT_ORGANIZER)) {
        return None;
    }
    item.organizer.as_ref().filter(|o| {
        o.sections
            .iter()
            .flat_map(|s| s.cells.iter())
            .all(|c| c.answer.trim().is_empty() && c.given.trim().is_empty())
    })
}

/// The questions (「第 N 題」, by position) that this edit left with a blank chart, and the
/// first one's headings ("" while they are still the placeholders, which print empty): what
/// the model must not claim to have filled in (#597).
fn blank_organizers(old: &Block, new: &Block) -> (Vec<String>, String) {
    let fresh: Vec<(usize, &Organizer)> = new
        .items
        .iter()
        .enumerate()
        .filter(|(k, _)| old.items.get(*k).and_then(blank_organizer).is_none())
        .filter_map(|(k, n)| blank_organizer(n).map(|o| (k, o)))
        .collect();
    let headings = fresh
        .first()
        .map(|(_, o)| {
            o.sections
                .iter()
                .map(|s| s.label.as_str())
                .filter(|l| !is_placeholder_label(o.kind, l))
                .collect::<Vec<_>>()
                .join("／")
        })
        .unwrap_or_default();
    let names = fresh
        .iter()
        .map(|(k, _)| format!("第 {} 題", k + 1))
        .collect();
    (names, headings)
}

// ---------------------------------------------------------------- the working copy

/// What one tool call came to.
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub ok: bool,
    /// What the model reads (`role: "tool"`).
    pub text: String,
    /// Logged with `prep_chat_tool` (never the teacher's words): `ok`, `bad_arguments`,
    /// `unknown_block`, `check_failed`, `retry_limit`, `limit`, `unavailable`.
    pub code: &'static str,
    pub block_id: Option<String>,
}

impl ToolResult {
    fn ok(text: impl Into<String>, block_id: Option<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            code: "ok",
            block_id,
        }
    }

    fn fail(code: &'static str, reasons: &[String], block_id: Option<String>) -> Self {
        let list = reasons
            .iter()
            .take(12)
            .map(|r| format!("- {}", clip_chars(r, 300)))
            .collect::<Vec<_>>()
            .join("\n");
        Self {
            ok: false,
            text: format!("沒有改成（沒有通過學習單的檢查，這一區維持原樣）：\n{list}"),
            code,
            block_id,
        }
    }
}

/// A picture the turn asked to redraw; queued after the version is written.
#[derive(Debug, Clone)]
pub struct Redraw {
    pub slot_id: String,
    pub block_id: String,
    pub note: String,
}

pub struct Work<'a> {
    pub ws: &'a Worksheet,
    pub turn_id: i64,
    pub original: Content,
    pub content: Content,
    /// The versions the worksheet has (a block of a 差異化學習單 is in all three).
    levels: Vec<Level>,
    pub passage: String,
    pub lexicon: Option<Arc<Lexicon>>,
    pub states: Vec<SlotState>,
    pub pictures_on: bool,
    pub storage_on: bool,
    pub regenerations_left: i64,
    /// Letters of the blocks as the student sheet prints them (original and working copy).
    pub labels: HashMap<String, String>,
    original_labels: HashMap<String, String>,
    printed: HashMap<String, usize>,
    /// Failed attempts per (tool, block key).
    attempts: HashMap<(String, String), u32>,
    /// The last failure of every (tool, block) that has not succeeded since: what was not done.
    pub failed: Vec<((String, String), (String, String))>,
    pub redraws: Vec<Redraw>,
    /// Blocks moved by `move_block`.
    pub moved: Vec<String>,
    new_block_no: usize,
}

impl<'a> Work<'a> {
    pub fn new(
        ws: &'a Worksheet,
        turn_id: i64,
        content: Content,
        passage: String,
        lexicon: Option<Arc<Lexicon>>,
        images: WorksheetImages,
        storage_on: bool,
    ) -> Self {
        let levels = revision_levels(ws, &content);
        let mut work = Self {
            ws,
            turn_id,
            original: content.clone(),
            content,
            levels,
            passage,
            lexicon,
            states: images.slots,
            pictures_on: images.enabled,
            storage_on,
            regenerations_left: images.regenerations_left,
            labels: HashMap::new(),
            original_labels: HashMap::new(),
            printed: HashMap::new(),
            attempts: HashMap::new(),
            failed: Vec::new(),
            redraws: Vec::new(),
            moved: Vec::new(),
            new_block_no: 0,
        };
        work.refresh_labels();
        work.original_labels = work.labels.clone();
        work
    }

    /// Letters and printed numbers of the working copy.
    pub fn refresh_labels(&mut self) {
        let level = self
            .content
            .levels
            .first()
            .copied()
            .unwrap_or(Level::Standard);
        (self.labels, self.printed) = sheet_index(
            &self.ws.title,
            &self.content,
            level,
            crate::worksheet::Audience::Teacher,
        );
    }

    pub fn printed(&self) -> &HashMap<String, usize> {
        &self.printed
    }

    /// 「C 區」, or the title of a block that has no letter; looks at the original too (a block
    /// that is gone from the working copy).
    pub fn name(&self, block_id: &str) -> String {
        let block = self
            .content
            .block(block_id)
            .or_else(|| self.original.block(block_id));
        let label = self
            .labels
            .get(block_id)
            .or_else(|| self.original_labels.get(block_id))
            .cloned()
            .unwrap_or_default();
        match block {
            Some(b) => block_name(&label, &b.title),
            None => format!("「{}」", clip_chars(block_id, 30)),
        }
    }

    fn enabled_ids(&self) -> Vec<String> {
        self.content
            .blocks
            .iter()
            .filter(|b| b.enabled)
            .map(|b| b.id.clone())
            .collect()
    }

    fn unknown_block(&self, id: &str) -> ToolResult {
        ToolResult::fail(
            "unknown_block",
            &[format!(
                "block_id「{}」不在這份學習單裡。可用的 block_id：{}",
                clip_chars(id, 40),
                self.enabled_ids().join("、")
            )],
            None,
        )
    }

    fn step_for(&self, tool: &str, block_id: &str) -> String {
        let name = self.name(block_id);
        match tool {
            T_READ => format!("讀 {name}"),
            T_EDIT => format!("修改 {name}"),
            T_SCAFFOLDS => format!("改 {name} 的鷹架"),
            T_VOCAB => "改 Key Vocabulary".to_string(),
            T_REDRAW => format!("重畫 {name} 的圖"),
            T_ADD => "新增一區".to_string(),
            T_REMOVE => format!("關閉 {name}"),
            T_MOVE => format!("移動 {name}"),
            _ => "未知的工具".to_string(),
        }
    }

    /// The block (or slot) a call is about, for the progress step and the log.
    pub fn target_of(&self, tool: &str, args: &Value) -> String {
        let id = args["block_id"].as_str().or_else(|| {
            args["slot_id"]
                .as_str()
                .and_then(|s| images::find_slot(&self.content, s).map(|(b, _)| b.id.as_str()))
        });
        let id = id.unwrap_or_default();
        self.step_for(tool, id)
    }

    fn key_of(tool: &str, args: &Value) -> (String, String) {
        let key = args["block_id"]
            .as_str()
            .or_else(|| args["slot_id"].as_str())
            .unwrap_or("")
            .to_string();
        (tool.to_string(), key)
    }

    /// Runs one tool call. A failure is counted: the third failure of a tool on a block is the
    /// last one tried.
    pub fn exec(&mut self, tool: &str, arguments: &str) -> ToolResult {
        let args: Value = match serde_json::from_str(arguments) {
            Ok(v) => v,
            Err(e) => {
                return ToolResult::fail(
                    "bad_arguments",
                    &[format!("參數不是正確的 JSON：{e}")],
                    None,
                )
            }
        };
        let key = Self::key_of(tool, &args);
        let block = args["block_id"].as_str().map(str::to_string);
        if self.attempts.get(&key).copied().unwrap_or(0) >= MAX_ATTEMPTS {
            return ToolResult {
                ok: false,
                text: format!(
                    "這個工具在這一區已經失敗 {MAX_ATTEMPTS} 次，不再重試。請在回答裡說明沒有改成，並問老師要不要換個方式。"
                ),
                code: "retry_limit",
                block_id: block,
            };
        }
        let result = match tool {
            T_READ => self.read(arguments),
            T_EDIT => self.edit(arguments),
            T_SCAFFOLDS => self.scaffolds(arguments),
            T_VOCAB => self.vocabulary(arguments),
            T_REDRAW => self.redraw(arguments),
            T_ADD => self.add_block(arguments),
            T_REMOVE => self.remove_block(arguments),
            T_MOVE => self.move_block(arguments),
            other => ToolResult::fail(
                "bad_arguments",
                &[format!("沒有「{}」這個工具。", clip_chars(other, 40))],
                None,
            ),
        };
        if tool != T_READ {
            if result.ok {
                self.attempts.remove(&key);
                self.failed.retain(|(k, _)| *k != key);
            } else {
                *self.attempts.entry(key.clone()).or_insert(0) += 1;
                let label = match key.1.as_str() {
                    _ if tool == T_VOCAB => "Key Vocabulary".to_string(),
                    "" => "學習單".to_string(),
                    k if tool == T_REDRAW => format!(
                        "{}的圖",
                        images::find_slot(&self.content, k)
                            .map(|(b, _)| self.name(&b.id))
                            .unwrap_or_else(|| "學習單".to_string())
                    ),
                    k => self.name(k),
                };
                let reason = result
                    .text
                    .lines()
                    .skip(1)
                    .map(|l| l.trim_start_matches("- ").to_string())
                    .collect::<Vec<_>>()
                    .join("；");
                let reason = if reason.is_empty() {
                    result.text.clone()
                } else {
                    reason
                };
                self.failed.retain(|(k, _)| *k != key);
                self.failed.push((key, (label, clip_chars(&reason, 300))));
            }
        }
        result
    }

    fn parse<T: for<'de> Deserialize<'de>>(
        &self,
        arguments: &str,
        tool: &str,
    ) -> Result<T, ToolResult> {
        let fail = |e: serde_json::Error| {
            ToolResult::fail(
                "bad_arguments",
                &[format!("{tool} 的參數不符合格式：{e}")],
                None,
            )
        };
        match serde_json::from_str(arguments) {
            Ok(parsed) => Ok(parsed),
            // Measured on NCHC (#613): gemma-4-31B-it writes an empty field as the text "null"
            // and fails the same call five times over. Read such text as null before giving up;
            // arguments that parse as they are never get here.
            Err(e) => {
                let Ok(mut v) = serde_json::from_str::<Value>(arguments) else {
                    return Err(fail(e));
                };
                if !text_nulls_to_null(&mut v) {
                    return Err(fail(e));
                }
                serde_json::from_value(v).map_err(|_| fail(e))
            }
        }
    }

    /// The change is kept only when the whole worksheet still validates.
    fn validated(&mut self, before: Content, block: &str) -> Result<(), ToolResult> {
        if let Err(e) = self.content.normalise() {
            self.content = before;
            return Err(ToolResult::fail(
                "check_failed",
                &[e],
                Some(block.to_string()),
            ));
        }
        // 自己找規則: Manna's change may not tell the students the rule first.
        if LeakRule::of(&before).is_some_and(|rule| rule.adds_leak(&before, &self.content)) {
            self.content = before;
            return Err(ToolResult::fail(
                "check_failed",
                &[MSG_WOULD_TELL.to_string()],
                Some(block.to_string()),
            ));
        }
        if let Some(why) = rewrites_a_quote(&before, &self.content) {
            self.content = before;
            return Err(ToolResult::fail(
                "check_failed",
                &[why.to_string()],
                Some(block.to_string()),
            ));
        }
        self.refresh_labels();
        Ok(())
    }

    // ------------------------------------------------------------ read_block

    fn read(&mut self, arguments: &str) -> ToolResult {
        let a: ReadArgs = match self.parse(arguments, T_READ) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let Some(block) = self.content.block(&a.block_id) else {
            return self.unknown_block(&a.block_id);
        };
        let detail =
            crate::worksheet::ai::revise::block_detail(block, &self.printed, block.bloom, false);
        let pictures = images::actions::describe_text(block, &self.states);
        let name = self.name(&a.block_id);
        ToolResult::ok(
            format!(
                "{name}（block_id {}，{}）\n{detail}\n圖片：\n{pictures}",
                block.id,
                if block.enabled {
                    "使用中"
                } else {
                    "已關閉"
                }
            ),
            Some(a.block_id),
        )
    }

    // ------------------------------------------------------------ edit_block

    fn apply_section(
        &mut self,
        old: &Block,
        change: RawChange,
        no: usize,
    ) -> Result<Block, Vec<String>> {
        let objectives = sheet_objectives(&self.content);
        let out = check_block_change(&change, old, &self.passage, &objectives)?;
        Ok(revised_block(old, &out, &self.levels, self.turn_id, no))
    }

    fn edit(&mut self, arguments: &str) -> ToolResult {
        let a: EditArgs = match self.parse(arguments, T_EDIT) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let Some(pos) = self.content.blocks.iter().position(|b| b.id == a.block_id) else {
            return self.unknown_block(&a.block_id);
        };
        let old = self.content.blocks[pos].clone();
        let items = a.items.unwrap_or_else(|| {
            old.items
                .iter()
                .map(|i| RawOutItem {
                    answer_format: i.format().map(String::from).unwrap_or_default(),
                    prompt: i.prompt.clone(),
                    options: i.options.clone(),
                    answer: i.answer.clone(),
                    bloom: None,
                    organizer: None,
                    table: i.table.as_ref().map(RawTable::from),
                })
                .collect()
        });
        let change = RawChange {
            title: a.title.unwrap_or_else(|| old.title.clone()),
            instructions: a.instructions.unwrap_or_else(|| old.instructions.clone()),
            items,
        };
        let block = match self.apply_section(&old, change, pos + 1) {
            Ok(b) => b,
            Err(reasons) => return ToolResult::fail("check_failed", &reasons, Some(a.block_id)),
        };
        if same_content(&old, &block) {
            return ToolResult::ok("這一區的內容和現在一樣，沒有任何變動。", Some(a.block_id));
        }
        let cleared = cleared_supports(&old, &block);
        let (blanks, headings) = blank_organizers(&old, &block);
        let before = self.content.clone();
        self.content.blocks[pos] = block;
        if let Err(r) = self.validated(before, &a.block_id) {
            return r;
        }
        let mut summary = format!("已修改 {}。", self.name(&a.block_id));
        if !cleared.is_empty() {
            summary.push_str(&format!(
                "{} 的題目改了，原本為舊題目寫的提示或句型框架已經拿掉；如果新題目需要，用 edit_scaffolds 寫配合新題目的提示或句型框架。",
                cleared.join("、")
            ));
        }
        if !blanks.is_empty() {
            let headings = if headings.is_empty() {
                "欄名還沒定，印出來是空白".to_string()
            } else {
                format!("欄名：{headings}")
            };
            summary.push_str(&format!(
                "{} 改成圖像組織：先放了一個 T 字表（{headings}），格子都是空的；這個工具寫不了圖表的內容。回覆老師時要照實說：圖表的格子還是空的，要老師在學習單上填好。要一份填好欄名和格子的比較表，請改用「表格整理」並寫 table。",
                blanks.join("、"),
            ));
        }
        ToolResult::ok(summary, Some(a.block_id))
    }

    // ------------------------------------------------------------ edit_scaffolds

    fn scaffolds(&mut self, arguments: &str) -> ToolResult {
        let a: ScaffoldArgs = match self.parse(arguments, T_SCAFFOLDS) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let Some(pos) = self.content.blocks.iter().position(|b| b.id == a.block_id) else {
            return self.unknown_block(&a.block_id);
        };
        let mut block = self.content.blocks[pos].clone();
        let mut problems: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let levels = self.levels.clone();
        let tag = format!("{}c{}", block.id, self.turn_id);

        if let Some(steps) = &a.steps {
            let cleaned: Vec<String> = steps
                .iter()
                .map(|t| {
                    crate::text::clean_text(t, SCAFFOLD_STEP_CHARS)
                        .trim()
                        .to_string()
                })
                .filter(|t| !t.is_empty())
                .collect();
            if cleaned.is_empty() || cleaned.len() > MAX_STEPS {
                problems.push(format!("步驟要有 1 到 {MAX_STEPS} 步"));
            } else if let Some(s) = block
                .scaffolds
                .iter_mut()
                .find(|s| s.kind_type == ScaffoldType::Procedural)
            {
                if s.steps != cleaned {
                    s.steps = cleaned;
                    s.origin = Origin::Ai;
                }
            } else {
                block.scaffolds.push(Scaffold {
                    id: format!("{tag}s1"),
                    kind_type: ScaffoldType::Procedural,
                    kind: KIND_STEPS.to_string(),
                    steps: cleaned,
                    levels: levels.clone(),
                    origin: Origin::Ai,
                    ..Scaffold::default()
                });
            }
        }
        for f in a.frames.iter().flatten() {
            let Some(k) = usize::try_from(f.item_no)
                .ok()
                .filter(|k| (1..=block.items.len()).contains(k))
            else {
                problems.push(format!("沒有第 {} 題", f.item_no));
                continue;
            };
            let item = &mut block.items[k - 1];
            let raw = f.frame.trim();
            if raw.is_empty() || raw.eq_ignore_ascii_case("(none)") {
                item.frame.clear();
            } else {
                // Every question may have a frame, whatever its format (issue #272).
                match item_frame(raw, &item.answer) {
                    Ok(text) => item.frame = text,
                    Err(why) => problems.push(format!("第 {k} 題的句型框架：{why}")),
                }
            }
        }
        for h in a.hints.iter().flatten() {
            let Some(k) = usize::try_from(h.item_no)
                .ok()
                .filter(|k| (1..=block.items.len()).contains(k))
            else {
                problems.push(format!("沒有第 {} 題", h.item_no));
                continue;
            };
            let item = &mut block.items[k - 1];
            if h.hint.trim().is_empty() {
                item.hint.clear();
            } else {
                match item_hint(&h.hint, &item.answer) {
                    Ok(text) => item.hint = text,
                    Err(why) => problems.push(format!("第 {k} 題的提示：{why}")),
                }
            }
        }
        if let Some(bank) = &a.word_bank {
            self.word_bank(&mut block, bank, &tag, &mut problems, &mut notes);
        }
        if !problems.is_empty() {
            return ToolResult::fail("check_failed", &problems, Some(a.block_id));
        }
        if block == self.content.blocks[pos] {
            return ToolResult::ok("鷹架和現在一樣，沒有任何變動。", Some(a.block_id));
        }
        let before = self.content.clone();
        self.content.blocks[pos] = block;
        if self.lexicon.is_some() {
            key_vocab::bank_pos_from_list(&mut self.content, self.lexicon.as_deref());
        }
        if let Err(r) = self.validated(before, &a.block_id) {
            return r;
        }
        let mut text = format!("已修改 {} 的鷹架。", self.name(&a.block_id));
        for n in notes {
            text.push_str(&format!("\n注意：{n}"));
        }
        ToolResult::ok(text, Some(a.block_id))
    }

    fn word_bank(
        &self,
        block: &mut Block,
        bank: &BankArgs,
        tag: &str,
        problems: &mut Vec<String>,
        notes: &mut Vec<String>,
    ) {
        let mut words: Vec<String> = Vec::new();
        for w in &bank.words {
            let w = w.trim().to_string();
            if !valid_word(&w) {
                problems.push(format!(
                    "字詞表的字「{}」要是英文字或片語",
                    clip_chars(&w, 30)
                ));
            } else if !words.iter().any(|x| x.eq_ignore_ascii_case(&w)) {
                words.push(w);
            }
        }
        if words.is_empty() || words.len() > MAX_BANK_WORDS {
            problems.push(format!("Word bank 要有 1 到 {MAX_BANK_WORDS} 個字"));
        }
        if !matches!(bank.lang.as_str(), "en" | "zh") {
            problems.push("lang 只能是 en 或 zh".to_string());
        }
        if !problems.is_empty() {
            return;
        }
        let at = block.scaffolds.iter().position(|s| s.is_word_bank());
        let at = at.unwrap_or_else(|| {
            block.scaffolds.push(Scaffold {
                id: format!("{tag}s2"),
                kind_type: ScaffoldType::Verbal,
                kind: KIND_WORD_LIST.to_string(),
                levels: self.levels.clone(),
                origin: Origin::Ai,
                ..Scaffold::default()
            });
            block.scaffolds.len() - 1
        });
        let s = &mut block.scaffolds[at];
        s.set_text(&words.join(", "));
        s.origin = Origin::Ai;
        let Some(b) = s.bank.as_mut() else {
            problems.push("這些字沒辦法放進 Word bank".to_string());
            return;
        };
        b.lang = if bank.lang == "zh" {
            VocabLang::Zh
        } else {
            VocabLang::En
        };
        let mut without_meaning = Vec::new();
        for w in &mut b.words {
            let wanted = bank
                .show_meaning
                .iter()
                .any(|x| x.trim().eq_ignore_ascii_case(&w.word));
            let has = !w.definition.trim().is_empty() || !w.meaning_zh.trim().is_empty();
            if wanted && !has {
                without_meaning.push(w.word.clone());
            }
            w.show_meaning = wanted && has;
        }
        if !without_meaning.is_empty() {
            notes.push(format!(
                "這些字還沒有字義，所以沒有勾選印出字義：{}（老師可以在字詞表上自己填）",
                without_meaning.join("、")
            ));
        }
    }

    // ------------------------------------------------------------ edit_key_vocabulary

    fn vocabulary(&mut self, arguments: &str) -> ToolResult {
        let a: VocabArgs = match self.parse(arguments, T_VOCAB) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let target = match a
            .block_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => self
                .content
                .blocks
                .iter()
                .position(|b| b.id == id && b.enabled),
            None => self
                .content
                .blocks
                .iter()
                .position(|b| b.enabled && !b.vocabulary.is_empty()),
        };
        let Some(pos) = target else {
            return ToolResult::fail(
                "unknown_block",
                &["找不到有 Key Vocabulary 的那一區；請用 block_id 指定一區。".to_string()],
                a.block_id.clone(),
            );
        };
        let mut block = self.content.blocks[pos].clone();
        let block_id = block.id.clone();
        let mut problems: Vec<String> = Vec::new();
        for w in &a.remove {
            let w = w.trim();
            match block
                .vocabulary
                .iter()
                .position(|v| v.word.trim().eq_ignore_ascii_case(w))
            {
                Some(i) if block.vocabulary[i].task_word => {
                    problems.push(format!("「{w}」是指示用語，由平台固定，不能拿掉"))
                }
                Some(i) => {
                    block.vocabulary.remove(i);
                }
                None => problems.push(format!("Key Vocabulary 裡沒有「{w}」")),
            }
        }
        let corpus = format!(
            "{}\n{}",
            self.passage,
            block
                .items
                .iter()
                .map(|i| i.prompt.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        for w in &a.add {
            let word = w.word.trim().to_string();
            let name = format!("字「{}」", clip_chars(&word, 30));
            let definition = crate::text::clean_text(&w.definition, MEANING_CHARS)
                .trim()
                .to_string();
            let zh = crate::text::clean_text(&w.meaning_zh, 60)
                .trim()
                .to_string();
            if !valid_word(&word) {
                problems.push(format!("{name}要是英文字或片語"));
            } else if block
                .vocabulary
                .iter()
                .any(|v| v.word.trim().eq_ignore_ascii_case(&word))
            {
                problems.push(format!("{name}已經在 Key Vocabulary 裡了"));
            } else if !occurs_in(&word, &corpus) {
                problems.push(format!(
                    "{name}沒有出現在教材或這一區裡，只能列出教材裡真的有的字"
                ));
            } else if definition.is_empty() || crate::text::contains_cjk(&definition) {
                problems.push(format!("{name}的 definition 要是簡單的英文解釋"));
            } else if !zh.is_empty() && !crate::text::contains_cjk(&zh) {
                problems.push(format!("{name}的 meaning_zh 要是繁體中文（或留空字串）"));
            } else if !w.pos.trim().is_empty() && words::normalise_pos(&w.pos).is_none() {
                problems.push(format!(
                    "{name}的 pos 只能是：{}（或留空字串）",
                    words::POS_SET.join(" ")
                ));
            } else {
                let hint = self.passage_paragraph(&word);
                block
                    .vocabulary
                    .push(crate::worksheet::Vocab::from_material(
                        word,
                        definition,
                        zh,
                        &w.pos,
                        hint,
                        &self.ws.material.paragraphs,
                        self.lexicon.as_deref(),
                    ));
            }
        }
        if block.vocabulary.len() > crate::worksheet::MAX_LIST {
            problems.push("Key Vocabulary 的字太多了".to_string());
        }
        let language = match a.language.as_deref().map(str::trim) {
            None | Some("") => None,
            Some("en") => Some(VocabLang::En),
            Some("zh") => Some(VocabLang::Zh),
            Some("both") => Some(VocabLang::Both),
            Some(_) => {
                problems.push("language 只能是 en、zh 或 both".to_string());
                None
            }
        };
        if !problems.is_empty() {
            return ToolResult::fail("check_failed", &problems, Some(block_id));
        }
        if block.vocabulary.is_empty() && !self.content.blocks[pos].vocabulary.is_empty() {
            // Taking every row out keeps them, so 「恢復字詞表」 can bring the table back.
            block.vocabulary_removed = self.content.blocks[pos].vocabulary.clone();
        }
        let unchanged = block == self.content.blocks[pos]
            && language.is_none_or(|l| {
                self.content
                    .printed_levels()
                    .into_iter()
                    .all(|v| self.content.vocabulary_language_for(v) == l)
            });
        if unchanged {
            return ToolResult::ok("Key Vocabulary 和現在一樣，沒有任何變動。", Some(block_id));
        }
        let before = self.content.clone();
        self.content.blocks[pos] = block;
        if let Some(l) = language {
            // Every version: the teacher asked for the sheet, not for one of its versions.
            self.content.vocabulary_language = l;
            self.content.vocabulary_language_by_level.clear();
        }
        if let Err(r) = self.validated(before, &block_id) {
            return r;
        }
        let mut text = "已修改 Key Vocabulary。".to_string();
        if language.is_some_and(|l| !l.is_en()) {
            let missing = key_vocab::missing_zh(&self.content);
            if !missing.is_empty() {
                text.push_str(&format!(
                    "\n注意：有 {} 個字還沒有中文字義，會先印英文字義。",
                    missing.len()
                ));
            }
        }
        ToolResult::ok(text, Some(block_id))
    }

    fn passage_paragraph(&self, word: &str) -> Option<String> {
        self.ws
            .material
            .paragraphs
            .iter()
            .find(|p| occurs_in(word, &p.text))
            .map(|p| p.id.clone())
    }

    // ------------------------------------------------------------ redraw_picture

    fn redraw(&mut self, arguments: &str) -> ToolResult {
        let a: RedrawArgs = match self.parse(arguments, T_REDRAW) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let fail = |code: &'static str, why: String| ToolResult::fail(code, &[why], None);
        if !self.pictures_on {
            return fail("unavailable", images::MSG_DISABLED.to_string());
        }
        if !self.storage_on {
            return fail(
                "unavailable",
                "這個環境沒有設定檔案儲存，沒辦法重畫圖。".into(),
            );
        }
        let Some((block, _)) =
            images::find_slot(&self.content, &a.slot_id).filter(|(b, _)| b.enabled)
        else {
            let ids = images::actions::slot_ids(&self.content, None);
            return fail(
                "unknown_block",
                format!(
                    "slot_id「{}」不在這份學習單裡。可用的 slot_id：{}",
                    clip_chars(&a.slot_id, 40),
                    if ids.is_empty() {
                        "（沒有圖）".to_string()
                    } else {
                        ids.join("、")
                    }
                ),
            );
        };
        let block_id = block.id.clone();
        if images::find_slot(&self.original, &a.slot_id).is_none() {
            return fail(
                "check_failed",
                "這張圖是這一輪才加的，還沒有畫過，不能重畫。".into(),
            );
        }
        if self.redraws.iter().any(|r| r.slot_id == a.slot_id) {
            return fail("check_failed", "這張圖這一輪已經要重畫了。".into());
        }
        if let Some(st) = self.states.iter().find(|s| s.slot_id == a.slot_id) {
            if matches!(st.status.as_str(), "queued" | "running") {
                return fail("check_failed", "這張圖正在繪製中，等畫好再重畫。".into());
            }
        }
        if self.regenerations_left - (self.redraws.len() as i64) <= 0 {
            return fail(
                "check_failed",
                "這份學習單的圖已經重畫到上限了；老師可以上傳自己的圖。".into(),
            );
        }
        let hint = match images::checked_hint(Some(&a.note)) {
            Ok(h) => h,
            Err(e) => {
                let why = match e {
                    crate::error::AppError::BadRequest(m) => m,
                    other => other.to_string(),
                };
                return fail("check_failed", why);
            }
        };
        self.redraws.push(Redraw {
            slot_id: a.slot_id.clone(),
            block_id: block_id.clone(),
            note: hint,
        });
        ToolResult::ok(
            format!(
                "已記下：{} 的圖會在整輪結束、新版本寫好之後重畫。",
                self.name(&block_id)
            ),
            Some(block_id),
        )
    }

    // ------------------------------------------------------------ add / remove / move

    fn add_block(&mut self, arguments: &str) -> ToolResult {
        let a: AddBlockArgs = match self.parse(arguments, T_ADD) {
            Ok(a) => a,
            Err(r) => return r,
        };
        if self.content.blocks.len() >= MAX_BLOCKS {
            return ToolResult::fail(
                "check_failed",
                &[format!("一份學習單最多 {MAX_BLOCKS} 個區塊。")],
                None,
            );
        }
        let after = match a
            .after_block_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => match self.content.blocks.iter().position(|b| b.id == id) {
                Some(p) => p + 1,
                None => return self.unknown_block(id),
            },
            None => 0,
        };
        self.new_block_no += 1;
        let mut id = format!("c{}b{}", self.turn_id, self.new_block_no);
        while self.content.blocks.iter().any(|b| b.id == id) {
            self.new_block_no += 1;
            id = format!("c{}b{}", self.turn_id, self.new_block_no);
        }
        let old = Block {
            id: id.clone(),
            kind: BlockKind::Activity,
            enabled: true,
            origin: Origin::Ai,
            ..Block::default()
        };
        let change = RawChange {
            title: a.title,
            instructions: a.instructions,
            items: a.items,
        };
        let mut block = match self.apply_section(&old, change, self.new_block_no) {
            Ok(b) => b,
            Err(reasons) => return ToolResult::fail("check_failed", &reasons, None),
        };
        block.origin = Origin::Ai;
        let before = self.content.clone();
        self.content.blocks.insert(after, block);
        if let Err(r) = self.validated(before, &id) {
            return r;
        }
        ToolResult::ok(
            format!("已新增 {}（block_id {id}）。", self.name(&id)),
            Some(id),
        )
    }

    fn remove_block(&mut self, arguments: &str) -> ToolResult {
        let a: RemoveArgs = match self.parse(arguments, T_REMOVE) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let Some(pos) = self
            .content
            .blocks
            .iter()
            .position(|b| b.id == a.block_id && b.enabled)
        else {
            return self.unknown_block(&a.block_id);
        };
        if self.content.blocks.iter().filter(|b| b.enabled).count() <= 1 {
            return ToolResult::fail(
                "check_failed",
                &["學習單至少要留一個區塊。".to_string()],
                Some(a.block_id),
            );
        }
        let name = self.name(&a.block_id);
        self.content.blocks[pos].enabled = false;
        self.refresh_labels();
        ToolResult::ok(
            format!("已關閉 {name}（沒有刪除，老師可以復原）。"),
            Some(a.block_id),
        )
    }

    fn move_block(&mut self, arguments: &str) -> ToolResult {
        let a: MoveArgs = match self.parse(arguments, T_MOVE) {
            Ok(a) => a,
            Err(r) => return r,
        };
        let Some(from) = self.content.blocks.iter().position(|b| b.id == a.block_id) else {
            return self.unknown_block(&a.block_id);
        };
        let after = a
            .after_block_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if after == Some(a.block_id.as_str()) {
            return ToolResult::fail(
                "check_failed",
                &["不能把區塊移到自己後面。".to_string()],
                Some(a.block_id),
            );
        }
        let before = self.content.clone();
        let block = self.content.blocks.remove(from);
        let to = match after {
            Some(id) => match self.content.blocks.iter().position(|b| b.id == id) {
                Some(p) => p + 1,
                None => {
                    self.content.blocks.insert(from, block);
                    return self.unknown_block(id);
                }
            },
            None => 0,
        };
        self.content.blocks.insert(to, block);
        if to == from {
            return ToolResult::ok("順序和現在一樣，沒有任何變動。", Some(a.block_id));
        }
        if let Err(r) = self.validated(before, &a.block_id) {
            return r;
        }
        self.moved.push(a.block_id.clone());
        ToolResult::ok(
            format!(
                "已調整 {} 的順序（區塊的字母會跟著重新排）。",
                self.name(&a.block_id)
            ),
            Some(a.block_id),
        )
    }
}

/// The ids of every block whose content differs between the two (added blocks included).
pub fn changed_block_ids(before: &Content, after: &Content) -> HashSet<String> {
    after
        .blocks
        .iter()
        .filter(|b| before.block(&b.id) != Some(*b))
        .map(|b| b.id.clone())
        .collect()
}

/// Turns every string "null" in `v` into null; true when there was one.
fn text_nulls_to_null(v: &mut Value) -> bool {
    match v {
        Value::String(s) if s == "null" => {
            *v = Value::Null;
            true
        }
        // Every value is visited (no `any`: it would stop at the first one).
        Value::Array(items) => {
            let mut found = false;
            for item in items {
                found |= text_nulls_to_null(item);
            }
            found
        }
        Value::Object(fields) => {
            let mut found = false;
            for field in fields.values_mut() {
                found |= text_nulls_to_null(field);
            }
            found
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::organizer::{OrgCell, OrgSection};
    use crate::worksheet::OrganizerKind;

    #[test]
    fn text_nulls_become_null_at_any_depth() {
        let mut v = json!({"a": "null", "b": [{"c": "null", "d": "x"}], "e": null});
        assert!(text_nulls_to_null(&mut v));
        assert_eq!(
            v,
            json!({"a": null, "b": [{"c": null, "d": "x"}], "e": null})
        );
        let mut plain = json!({"a": "nullable", "b": 1});
        assert!(!text_nulls_to_null(&mut plain));
    }

    fn item(hint: &str, frame: &str) -> Item {
        Item {
            hint: hint.into(),
            frame: frame.into(),
            ..Item::default()
        }
    }

    fn three() -> Block {
        Block {
            id: "b1".into(),
            items: vec![
                item("Look at paragraph 1.", ""),
                item("", "I think ___."),
                item("Look again.", ""),
            ],
            ..Block::default()
        }
    }

    // #536: name the questions whose hint or sentence frame the edit took away.
    #[test]
    fn cleared_supports_names_the_questions_that_lost_a_hint_or_frame() {
        let old = three();
        let new = Block {
            id: "b1".into(),
            items: vec![item("", ""), item("", ""), item("Look again.", "")],
            ..Block::default()
        };
        assert_eq!(
            cleared_supports(&old, &new),
            vec!["第 1 題".to_string(), "第 2 題".to_string()]
        );

        let shorter = Block {
            id: "b1".into(),
            items: vec![item("", "")],
            ..Block::default()
        };
        assert_eq!(
            cleared_supports(&old, &shorter),
            vec!["第 1 題".to_string()]
        );

        let same = three();
        assert!(cleared_supports(&old, &same).is_empty());
    }

    #[test]
    fn blank_organizers_names_the_questions_with_a_blank_chart() {
        let blank_item = Item {
            answer_format: Some(FMT_ORGANIZER.into()),
            organizer: Some(Organizer {
                kind: OrganizerKind::TChart,
                sections: vec![
                    OrgSection {
                        label: "A".into(),
                        cells: vec![OrgCell::default()],
                    },
                    OrgSection {
                        label: "B".into(),
                        cells: vec![OrgCell::default()],
                    },
                ],
                ..Organizer::default()
            }),
            ..Item::default()
        };
        let filled_item = Item {
            answer_format: Some(FMT_ORGANIZER.into()),
            organizer: Some(Organizer {
                kind: OrganizerKind::TChart,
                sections: vec![
                    OrgSection {
                        label: "A".into(),
                        cells: vec![OrgCell {
                            answer: "X".into(),
                            ..OrgCell::default()
                        }],
                    },
                    OrgSection {
                        label: "B".into(),
                        cells: vec![OrgCell::default()],
                    },
                ],
                ..Organizer::default()
            }),
            ..Item::default()
        };

        let old = Block {
            id: "b1".into(),
            items: vec![Item::default()],
            ..Block::default()
        };
        let new = Block {
            id: "b1".into(),
            items: vec![blank_item.clone()],
            ..Block::default()
        };
        assert_eq!(
            blank_organizers(&old, &new),
            (vec!["第 1 題".to_string()], "A／B".to_string())
        );
        // Topic A／Topic B print empty, so they are not given as the headings.
        let placeholder = Item {
            organizer: Some(Organizer::new(OrganizerKind::TChart)),
            ..blank_item.clone()
        };
        let named = Block {
            id: "b1".into(),
            items: vec![placeholder],
            ..Block::default()
        };
        assert_eq!(
            blank_organizers(&old, &named),
            (vec!["第 1 題".to_string()], String::new())
        );

        let old2 = Block {
            id: "b1".into(),
            items: vec![blank_item.clone()],
            ..Block::default()
        };
        let new2 = Block {
            id: "b1".into(),
            items: vec![blank_item],
            ..Block::default()
        };
        assert!(blank_organizers(&old2, &new2).0.is_empty());

        let old3 = Block {
            id: "b1".into(),
            items: vec![Item::default()],
            ..Block::default()
        };
        let new3 = Block {
            id: "b1".into(),
            items: vec![filled_item],
            ..Block::default()
        };
        assert!(blank_organizers(&old3, &new3).0.is_empty());
    }
}
