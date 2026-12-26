//! 「差異化學習單」 as an action on a finished worksheet (#632; contract: docs/API.md
//! 「差異化學習單」): the worksheet itself is the 一般版 and stays as it is; the action adds a
//! 基礎版 and a 進階版 to every question. The pure parts are here: what the 一般版 is, how the two
//! versions are put on it, the share frames, and the shape of what the model writes.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::assemble::hint_shown;
use super::assemble::pattern_sheet::READ_QUESTION;
use super::checks::without_cjk_glosses;
use super::from_text;
use super::tiered::student_order_for;
use super::{
    AnswerFormat, Block, Content, Item, ItemTier, Level, Objective, PatternStep, Scaffold,
    ScaffoldType, Settings, WordStep, FMT_CHOICE, FMT_TRUE_FALSE, KIND_EXAMPLE, KIND_FRAMES,
    KIND_STEPS, KIND_WORD_LIST,
};
use crate::ai::schema::{enum_of, obj, s_max, strings_max};
use crate::lesson_text::ObjectiveType;

pub const KEY: &str = "worksheet_differentiate";
pub const SCAFFOLD: &str = "SC-WS-DIFFERENTIATE";

/// Most questions of one model call.
pub const CHUNK_QUESTIONS: usize = 5;
pub const PROMPT_CHARS: usize = 500;
pub const OPTION_CHARS: usize = 200;
pub const MAX_OPTIONS: usize = 12;
pub const START_CHARS: usize = 200;
pub const MIN_START_LINES: usize = 2;
pub const MAX_START_LINES: usize = 3;
pub const SHARE_CHARS: usize = 400;
pub const ANSWER_CHARS: usize = 400;
pub const STEP_CHARS: usize = 150;
pub const MIN_STEPS: usize = 3;
pub const MAX_STEPS: usize = 5;

/// The steps of a block whose written ones did not pass the checks.
pub const FALLBACK_STEPS: [&str; 3] = [
    "Read the question.",
    "Write or choose your answer.",
    "Share your answer with a partner.",
];

/// The generic middle of a version whose share frame did not pass (基礎版, 進階版).
pub fn fallback_middle(level: Level) -> &'static str {
    match level {
        Level::Advanced => "The text shows that ___ because ___. As a result, ___.",
        _ => "My answer is ___ because ___.",
    }
}

/// The middle of the share frame under a question that asks for the student's own sentence
/// (#689). Written here, not by the model, whose frames wrote the sentence and left the student a
/// blank to fill. The words are ones a word list does not teach.
pub fn own_sentence_middle(level: Level) -> &'static str {
    match level {
        Level::Basic => "My sentence is ___. I wrote it because ___.",
        Level::Standard => "My sentence is ___, and I wrote it because ___.",
        Level::Advanced => {
            "My sentence is ___. I wrote about this because ___, and it shows that ___."
        }
    }
}

/// The 怎麼開始 of such a question in the 基礎版, when the written lines did not pass.
pub const OWN_SENTENCE_START: [&str; 2] = [
    "Who is in your sentence?",
    "Where are you, and what happens?",
];

/// A 基礎版 or 進階版 without anything the model wrote: the 一般版's words and a fixed frame.
pub fn fallback_tier(level: Level, answer: &str, own_sentence: bool) -> ItemTier {
    ItemTier {
        level,
        answer: answer.to_string(),
        share: if own_sentence {
            own_sentence_middle(level)
        } else {
            fallback_middle(level)
        }
        .to_string(),
        start: if own_sentence && level == Level::Basic {
            OWN_SENTENCE_START.map(str::to_string).to_vec()
        } else {
            Vec::new()
        },
        ..ItemTier::default()
    }
}

/// 怎麼開始 and 怎麼分享 of a question every version asks in the same words (句型學習單, #689).
struct FixedHelp {
    /// The two guiding questions of the 基礎版.
    start: [&'static str; 2],
    /// The hint suggested to the 一般版.
    hint: &'static str,
    /// The middle of the share frame: 基礎版, 一般版 (suggested), 進階版.
    share: [&'static str; 3],
}

/// The help of a question of a 句型學習單 the model does not write versions of: the steps that are
/// the same in all versions, and the exam questions the teacher picked for Practice. Most of these
/// stand before the rule, so they say nothing about it, and they avoid the words that are patterns
/// themselves (because, which, the same as …). `None` on The Rule, which asks nothing, and on
/// Share with a Partner: its only question is what to say to the partner and has its frame in
/// every version already.
fn fixed_help(step: PatternStep, item: &Item) -> Option<FixedHelp> {
    let format = item.format();
    let closed = [FMT_CHOICE, FMT_TRUE_FALSE];
    let help = match step {
        PatternStep::Rule | PatternStep::Share => return None,
        // The program's questions are open; the teacher may have made one a choice.
        _ if format
            .as_ref()
            .is_some_and(|f| closed.contains(&f.as_str())) =>
        {
            FixedHelp {
                start: [
                    "What does the question ask about?",
                    "Which sentence on this sheet can help you?",
                ],
                hint: "Read the sentences again before you choose.",
                share: [
                    "I chose ___. My reason is ___.",
                    "I chose ___, and my reason is ___.",
                    "I chose ___. My reason is ___, and this shows that ___.",
                ],
            }
        }
        PatternStep::Read if item.prompt.trim_end().ends_with(READ_QUESTION) => FixedHelp {
            start: [
                "Who or what is this sentence about?",
                "What happens, or what is it like?",
            ],
            hint: "First find who or what the sentence is about.",
            share: [
                "This sentence is about ___. It says that ___.",
                "This sentence is about ___, and it says that ___.",
                "This sentence is about ___. It says that ___, and this shows that ___.",
            ],
        },
        // 「Write the rule in your own words.」
        PatternStep::Find if format == Some(AnswerFormat::Table) => FixedHelp {
            start: [
                "What do you see in every sentence?",
                "When do people say sentences like these?",
            ],
            hint: "Use your answers to the questions above.",
            share: [
                "My rule is ___. We use it when ___.",
                "My rule is ___, and we use it when ___.",
                "My rule is ___. We use it when ___, and sentence ___ shows this.",
            ],
        },
        // 「What is missing in the last sentence?」
        PatternStep::Find if item.prompt.to_lowercase().contains("missing") => FixedHelp {
            start: [
                "What does the last sentence try to say?",
                "How do the correct sentences say it?",
            ],
            hint: "Read the last sentence and a correct one side by side.",
            share: [
                "The last sentence needs ___. I can see this in sentence ___.",
                "The last sentence needs ___, and I can see this in sentence ___.",
                "The last sentence needs ___. I can see this in sentence ___, and this shows that \
                 ___.",
            ],
        },
        PatternStep::Find => FixedHelp {
            start: [
                "What do you see in sentence 1?",
                "What do you see again in the other sentences?",
            ],
            hint: "Underline what you see again and again.",
            share: [
                "My answer is ___. I can see this in sentence ___.",
                "My answer is ___, and I can see this in sentence ___.",
                "My answer is ___. I can see this in sentence ___, and this shows that ___.",
            ],
        },
        PatternStep::Read
        | PatternStep::Look
        | PatternStep::Check
        | PatternStep::Practice
        | PatternStep::Use => FixedHelp {
            start: [
                "What does the question ask about?",
                "Which sentence on this sheet can help you?",
            ],
            hint: "Read the sentences again before you answer.",
            share: [
                "My answer is ___. I can see this in ___.",
                "My answer is ___, and I can see this in ___.",
                "My answer is ___. I can see this in ___, and this shows that ___.",
            ],
        },
    };
    Some(help)
}

/// Both versions of such a question: the 一般版's words with the fixed help.
fn fixed_versions(step: PatternStep, item: &Item) -> Option<Made> {
    let help = fixed_help(step, item)?;
    let [basic, standard, advanced] = help.share;
    let tier = |level, share: &str| ItemTier {
        level,
        answer: item.answer.clone(),
        share: share.to_string(),
        ..ItemTier::default()
    };
    Some(Made {
        id: item.id.clone(),
        basic: ItemTier {
            start: help.start.map(str::to_string).to_vec(),
            ..tier(Level::Basic, basic)
        },
        advanced: tier(Level::Advanced, advanced),
        suggested_start: help.hint.to_string(),
        suggested_share: standard.to_string(),
    })
}

/// How to work through such a step, for the two versions; what to look for is not said.
fn fixed_steps(step: PatternStep) -> Option<[&'static str; 3]> {
    match step {
        PatternStep::Read => Some([
            "Read each sentence slowly.",
            "Write what it says in your own words.",
            "Share your answer with a partner.",
        ]),
        PatternStep::Look => Some([
            "Read the sentences aloud.",
            "Underline what you see again and again.",
            "Show a partner what you found.",
        ]),
        PatternStep::Find => Some([
            "Go back to the sentences.",
            "Answer the questions one by one.",
            "Share your answers with a partner.",
        ]),
        PatternStep::Check => Some([
            "Read each question.",
            "Write a short answer.",
            "Tell a partner how you know.",
        ]),
        PatternStep::Rule | PatternStep::Share | PatternStep::Practice | PatternStep::Use => None,
    }
}

/// A prompt that asks for a sentence of the student's own: 「Write your own sentence with …」,
/// 「"waste": write a sentence about …」, 「Use the whole phrase "pay for" to write a sentence.」
static OWN_SENTENCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?ix)
        \b(?:write|make|create|compose|use)\b[^.?!]*?
            \b(?:your\s+own\s+(?:\w+\s+)?sentences?|sentences?\s+of\s+your\s+own)\b
        | \b(?:write|make|create|compose)\s+(?:a|one)\s+(?:\w+\s+){0,2}sentence,?\s+
            (?:with|using|about|that\s+(?:uses|has|includes))\b
        | \buse\s+(?:(?:the|this|these)\s+(?:\w+\s+)?(?:words?|phrases?|patterns?)\b[^.?!]*?
                |["“'‘][^"”'’]+["”'’]\s+)
            (?:to\s+(?:write|make)|in)\s+(?:a|one)\s+(?:\w+\s+)?sentence\b
        | 造句 | 造一個?句"#,
    )
    .expect("valid regex")
});

/// Whether a question's prompt asks the student to write a sentence of their own. A question
/// that is only answered in sentences (「Answer in complete sentences.」) does not.
pub fn asks_own_sentence(prompt: &str) -> bool {
    OWN_SENTENCE.is_match(prompt)
}

// ---------------------------------------------------------------- what the model writes

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawVersion {
    pub prompt: String,
    pub options: Vec<String>,
    pub start: Vec<String>,
    pub share_middle: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawSuggestion {
    pub start: String,
    pub share_middle: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawQuestion {
    pub id: String,
    pub basic: RawVersion,
    pub advanced: RawVersion,
    pub standard: RawSuggestion,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawSteps {
    pub block: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawDifferentiated {
    pub items: Vec<RawQuestion>,
    pub steps: Vec<RawSteps>,
}

fn version_schema(with_start: bool) -> Value {
    let mut fields = vec![
        ("prompt", s_max(PROMPT_CHARS)),
        ("options", strings_max(MAX_OPTIONS, OPTION_CHARS)),
    ];
    if with_start {
        fields.push(("start", strings_max(MAX_START_LINES, START_CHARS)));
    }
    fields.extend([
        ("share_middle", s_max(SHARE_CHARS)),
        ("answer", s_max(ANSWER_CHARS)),
    ]);
    obj(fields)
}

/// Exactly the questions `ids` with their two versions and suggestions, and the steps of
/// `blocks` (no `steps` at all when an earlier call wrote them). Every string and array is capped.
pub fn schema(ids: &[String], blocks: &[String]) -> Value {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let blocks: Vec<&str> = blocks.iter().map(String::as_str).collect();
    let mut fields = vec![(
        "items",
        json!({
            "type": "array",
            "items": obj(vec![
                ("id", enum_of(&ids)),
                ("basic", version_schema(true)),
                ("advanced", version_schema(false)),
                ("standard", obj(vec![
                    ("start", s_max(START_CHARS)),
                    ("share_middle", s_max(SHARE_CHARS)),
                ])),
            ]),
            "minItems": ids.len(),
            "maxItems": ids.len(),
        }),
    )];
    if !blocks.is_empty() {
        fields.push((
            "steps",
            json!({
                "type": "array",
                "items": obj(vec![
                    ("block", enum_of(&blocks)),
                    ("lines", json!({
                        "type": "array", "items": s_max(STEP_CHARS),
                        "minItems": MIN_STEPS, "maxItems": MAX_STEPS
                    })),
                ]),
                "minItems": blocks.len(),
                "maxItems": blocks.len(),
            }),
        ));
    }
    obj(fields)
}

/// Output budget of one call of `count` questions.
pub fn max_tokens(count: usize) -> u32 {
    (600 + 700 * count.min(CHUNK_QUESTIONS) as u32).clamp(1500, 6000)
}

// ---------------------------------------------------------------- the 一般版

/// What the 一般版 is, as a one-version document: the version the teacher made, without the
/// other versions and without the old suggestions.
pub fn standard_only(content: &Content) -> Content {
    let source = if content.levels.is_empty() || content.levels.contains(&Level::Standard) {
        Level::Standard
    } else {
        content.levels[0]
    };
    // After a differentiation the 一般版 printed both the hint and the frame.
    let hint_printed = content.differentiated_from.is_some() || hint_shown(source, &content.levels);
    let retag = |levels: &mut Vec<Level>| {
        if levels.contains(&source) {
            *levels = vec![Level::Standard];
        } else {
            levels.clear();
        }
    };
    let mut out = content.clone();
    // A draft converted before its questions were read has them in the text only. The ids
    // depend on the text alone, so every call of a run gets the same ones.
    if out.blocks.iter().all(|b| b.items.is_empty()) {
        let levels = if out.levels.is_empty() {
            vec![source]
        } else {
            out.levels.clone()
        };
        out.blocks = from_text::split(out.blocks, &levels);
    }
    out.levels = vec![Level::Standard];
    // The version that becomes the 一般版 keeps the language it printed its words in.
    if source != Level::Standard && !out.vocabulary_language_by_level.is_empty() {
        out.vocabulary_language_by_level
            .insert(Level::Standard, content.vocabulary_language_for(source));
    }
    out.differentiated_from = None;
    out.blocks.retain_mut(|b| {
        let had = !b.items.is_empty();
        for item in &mut b.items {
            retag(&mut item.levels);
            item.tiers.retain(|t| t.level == source);
            for t in &mut item.tiers {
                t.level = Level::Standard;
            }
            item.suggested_start.clear();
            item.suggested_share.clear();
            if !hint_printed {
                item.suggested_start = std::mem::take(&mut item.hint);
            }
            if let Some(org) = &mut item.organizer {
                for cell in org.sections.iter_mut().flat_map(|s| s.cells.iter_mut()) {
                    retag(&mut cell.prefilled);
                }
            }
        }
        b.items.retain(|i| !i.levels.is_empty());
        for s in &mut b.scaffolds {
            retag(&mut s.levels);
        }
        b.scaffolds.retain(|s| !s.levels.is_empty());
        for g in &mut b.glosses {
            retag(&mut g.levels);
        }
        b.glosses.retain(|g| !g.levels.is_empty());
        // A block of one Bloom level with all its questions in other versions never printed.
        !(had && b.items.is_empty() && b.bloom.is_some())
    });
    out
}

// ---------------------------------------------------------------- the two versions

/// The two versions of one question, as checked: each tier's `share` is only the middle of the
/// frame, and so is `suggested_share`.
#[derive(Debug, Clone)]
pub struct Made {
    pub id: String,
    pub basic: ItemTier,
    pub advanced: ItemTier,
    pub suggested_start: String,
    pub suggested_share: String,
}

const BASIC_OPENINGS: [&str; 5] = [
    "Hello, everyone.",
    "Hi, everyone.",
    "Hi, class.",
    "Hello, class.",
    "Hi, friends.",
];
const BASIC_THANKS: [&str; 4] = [
    "Thank you.",
    "Thanks.",
    "Thank you for listening.",
    "Thanks for listening.",
];
const STANDARD_OPENINGS: [&str; 5] = [
    "I'd like to share my answer.",
    "Let me share my idea.",
    "Here is my answer.",
    "I want to tell you my answer.",
    "Let me explain my answer.",
];
const STANDARD_THANKS: [&str; 4] = [
    "Thanks for listening.",
    "Thank you for listening.",
    "Thank you.",
    "Thanks for your time.",
];
const ADVANCED_OPENINGS: [&str; 5] = [
    "Here is my idea.",
    "I would like to share my view.",
    "Allow me to explain my thinking.",
    "I would like to present my answer.",
    "Let me present my response.",
];
const ADVANCED_THANKS: [&str; 4] = [
    "Thank you for listening.",
    "Thank you for your attention.",
    "I appreciate your time.",
    "Thank you for considering my view.",
];

/// Sentences that only open a talk or thank the listeners.
static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:(?:hello|hi|good\s+(?:morning|afternoon))\b|here\s+is\s+(?:my|what)\b|(?:i\s+would|i'd|i\s+want\s+to|let\s+me|allow\s+me\s+to)\s+(?:\w+\s+)?(?:like\s+to\s+)?(?:share|explain|tell|present)\b)",
    )
    .expect("valid regex")
});
static THANKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:thank|thanks|i\s+appreciate\b|that(?:'s|\s+is)\s+all\b)")
        .expect("valid regex")
});

/// The sentences of a frame.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|(_, n)| n.is_whitespace()) {
            out.push(text[start..i + c.len_utf8()].trim());
            start = i + c.len_utf8();
        }
    }
    out.push(text[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// The middle of a share frame: without an opening or a thank-you the model wrote anyway.
pub fn middle_only(text: &str) -> String {
    let mut list = sentences(text.trim());
    while list
        .first()
        .is_some_and(|s| !s.contains("___") && OPENING.is_match(s))
    {
        list.remove(0);
    }
    while list
        .last()
        .is_some_and(|s| !s.contains("___") && THANKS.is_match(s))
    {
        list.pop();
    }
    list.join(" ")
}

/// The whole frame of question `k` (0-based) of a version: an opening, the middle and a
/// thank-you, taking turns through two lists whose lengths have no common factor.
pub fn share_frame(level: Level, k: usize, middle: &str) -> String {
    let (openings, thanks) = match level {
        Level::Basic => (&BASIC_OPENINGS, &BASIC_THANKS),
        Level::Standard => (&STANDARD_OPENINGS, &STANDARD_THANKS),
        Level::Advanced => (&ADVANCED_OPENINGS, &ADVANCED_THANKS),
    };
    format!(
        "{} {} {}",
        openings[k % openings.len()],
        middle.trim(),
        thanks[k % thanks.len()]
    )
}

// ---------------------------------------------------------------- the words of the 語言目標

/// Linking words a 語言目標 may name, longest first so 「as a result」 is not also 「as」.
const LINKING: [&str; 40] = [
    "on the other hand",
    "as a result",
    "for example",
    "in addition",
    "for instance",
    "in contrast",
    "in conclusion",
    "even though",
    "such as",
    "therefore",
    "however",
    "although",
    "moreover",
    "furthermore",
    "meanwhile",
    "consequently",
    "whereas",
    "because",
    "finally",
    "instead",
    "besides",
    "similarly",
    "unlike",
    "before",
    "though",
    "unless",
    "since",
    "while",
    "after",
    "first",
    "second",
    "next",
    "then",
    "when",
    "also",
    "thus",
    "so",
    "but",
    "if",
    "or",
];

static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#""([^"]*)"|“([^”]*)”|‘([^’]*)’|「([^」]*)」|『([^』]*)』|(?:^|[\s(（：:])'([^']*)'"#,
    )
    .expect("valid regex")
});
static PHRASE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z][A-Za-z'’-]*(?:\s+[A-Za-z][A-Za-z'’-]*){0,3}$").expect("valid regex")
});
static LINKED: LazyLock<Regex> = LazyLock::new(|| {
    let words: Vec<String> = LINKING.iter().map(|w| w.replace(' ', r"\s+")).collect();
    // `regex` takes the first alternative that matches, so the longest phrases come first.
    Regex::new(&format!(r"(?i)\b(?:{})\b", words.join("|"))).expect("valid regex")
});

/// The words and short phrases a prompt puts in quotes: the word a vocabulary question is about.
pub fn quoted_words(prompt: &str) -> Vec<String> {
    QUOTED
        .captures_iter(prompt)
        .filter_map(|c| c.iter().skip(1).flatten().next())
        .map(|m| m.as_str().trim().to_string())
        .filter(|w| PHRASE.is_match(w))
        .collect()
}

/// The words and phrases the 語言目標 name (quoted ones and known linking words), in order.
pub fn objective_words(objectives: &[Objective], settings: &Settings) -> Vec<String> {
    let mut texts: Vec<&str> = settings.language_objective.as_deref().into_iter().collect();
    for o in objectives
        .iter()
        .filter(|o| o.kind == ObjectiveType::Language)
    {
        texts.extend([o.text.as_str(), o.student_facing_en.as_str()]);
    }
    let mut out: Vec<String> = Vec::new();
    let mut add = |word: &str| {
        let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
        if !out.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
            out.push(word);
        }
    };
    for text in texts {
        let mut found: Vec<(usize, String)> = Vec::new();
        let mut rest = text.to_string();
        for c in QUOTED.captures_iter(text) {
            let Some(inner) = c.iter().skip(1).flatten().next() else {
                continue;
            };
            let mut at = inner.start();
            for part in inner.as_str().split([',', '，', '、', '/']) {
                let word = part.trim().trim_end_matches('.');
                if PHRASE.is_match(word) {
                    found.push((at, word.to_string()));
                    // Not found again as a linking word inside the quote.
                    let blank = " ".repeat(inner.as_str().len());
                    rest.replace_range(inner.range(), &blank);
                }
                at += part.len() + 1;
            }
        }
        found.extend(
            LINKED
                .find_iter(&rest)
                .map(|m| (m.start(), m.as_str().to_lowercase())),
        );
        found.sort_by_key(|(at, _)| *at);
        for (_, word) in found {
            add(&word);
        }
    }
    out
}

// ---------------------------------------------------------------- putting the versions on

/// A block's 字詞表 heading-less word list, printed as 「Word bank」.
fn word_list(block: &str, words: &[String]) -> Scaffold {
    let mut s = Scaffold::support(
        format!("{block}-dw"),
        ScaffoldType::Verbal,
        KIND_WORD_LIST,
        words.join(", "),
        vec![Level::Basic, Level::Advanced],
    );
    s.sync_bank();
    s
}

/// Whether a word list both other versions print already has all of `words`.
fn listed(content: &Content, words: &[String]) -> bool {
    content
        .blocks
        .iter()
        .filter(|b| b.enabled)
        .flat_map(|b| &b.scaffolds)
        .filter(|s| s.levels.contains(&Level::Basic) && s.levels.contains(&Level::Advanced))
        .filter_map(|s| s.bank.as_ref())
        .any(|bank| {
            words
                .iter()
                .all(|w| bank.words.iter().any(|b| b.word.eq_ignore_ascii_case(w)))
        })
}

fn add_versions(item: &mut Item, made: &Made, k: usize) {
    for (level, tier) in [
        (Level::Basic, &made.basic),
        (Level::Advanced, &made.advanced),
    ] {
        let mut tier = tier.clone();
        tier.level = level;
        tier.share = share_frame(level, k, &tier.share);
        item.tiers.retain(|t| t.level != level);
        item.tiers.push(tier);
    }
    item.tiers.sort_by_key(|t| t.level);
    if item.hint.trim().is_empty() && item.suggested_start.is_empty() {
        item.suggested_start = made.suggested_start.clone();
    }
    if item.frame.trim().is_empty() && !made.suggested_share.is_empty() {
        item.suggested_share = share_frame(Level::Standard, k, &made.suggested_share);
    }
}

/// The 差異化學習單: `standard` (from [`standard_only`]) with the two versions of `made` on its
/// questions, matched by id (a question `made` does not have gets none, on a 句型學習單 the
/// program's help), each block's `steps`
/// for them, and the words the 語言目標 name. A fixed step whose words are the same in every
/// version gets the program's own help on a 句型學習單, and none on a 單字學習單. `from` is the
/// version they were made from.
pub fn with_versions(
    standard: Content,
    made: &[Made],
    steps: &HashMap<String, Vec<String>>,
    words: &[String],
    from: i32,
) -> Content {
    let made: HashMap<&str, &Made> = made.iter().map(|m| (m.id.as_str(), m)).collect();
    let both = [Level::Basic, Level::Advanced];
    let mut out = standard;
    out.levels = Level::ALL.to_vec();
    out.student_order = student_order_for(&out.levels, &out.student_order);
    out.differentiated_from = Some(from);
    let mut k = 0;
    for b in &mut out.blocks {
        // The fixed steps whose questions every version asks in the same words.
        let same = b.same_in_all_versions();
        let pattern_step = b.pattern_step.filter(|_| same);
        for item in &mut b.items {
            item.levels = Level::ALL.to_vec();
            if let Some(made) = made.get(item.id.as_str()).filter(|_| !same) {
                add_versions(item, made, k);
                if b.word_step.is_some() {
                    english_only_versions(item);
                }
                if b.word_step == Some(WordStep::Guess) {
                    keep_quoted(item);
                }
            } else if let Some(made) = b.pattern_step.and_then(|s| fixed_versions(s, item)) {
                add_versions(item, &made, k);
            }
            if let Some(org) = &mut item.organizer {
                for cell in org.sections.iter_mut().flat_map(|s| s.cells.iter_mut()) {
                    if cell.prefilled.contains(&Level::Standard) {
                        cell.prefilled = Level::ALL.to_vec();
                    }
                }
            }
            // The numbers the share frames take turns by.
            k += usize::from(b.enabled);
        }
        // A step that is the same in all versions keeps the steps the teacher gave it.
        let mut has_steps = false;
        for s in &mut b.scaffolds {
            if s.kind_type == ScaffoldType::Procedural {
                if pattern_step.is_some() {
                    s.levels = Level::ALL.to_vec();
                    has_steps = true;
                }
                continue;
            }
            // Every question of the other two versions has its own Share.
            if s.kind == KIND_FRAMES || s.kind.contains("句首") {
                continue;
            }
            s.levels = if s.kind == KIND_EXAMPLE {
                vec![Level::Basic, Level::Standard]
            } else {
                Level::ALL.to_vec()
            };
        }
        let lines = if same {
            // Steps alone would make an empty block print.
            let empty = b.items.is_empty() && b.scaffolds.is_empty();
            pattern_step
                .and_then(fixed_steps)
                .filter(|_| !has_steps && !empty)
                .map(|lines| lines.map(str::to_string).to_vec())
        } else {
            (!b.items.is_empty()).then(|| {
                steps
                    .get(&b.id)
                    .cloned()
                    .unwrap_or_else(|| FALLBACK_STEPS.map(str::to_string).to_vec())
            })
        };
        if let Some(lines) = lines {
            b.scaffolds.push(Scaffold::procedural(
                format!("{}-dv", b.id),
                KIND_STEPS,
                lines,
                &both,
            ));
        }
        for g in &mut b.glosses {
            g.levels = Level::ALL.to_vec();
        }
    }
    if !words.is_empty() && !listed(&out, words) {
        if let Some(b) = out
            .blocks
            .iter_mut()
            .find(|b: &&mut Block| b.enabled && !b.items.is_empty() && !b.same_in_all_versions())
        {
            let list = word_list(&b.id, words);
            b.scaffolds.push(list);
        }
    }
    out
}

/// 「Guess the Meaning」 quotes a sentence, and its choices are words of that sentence (#687):
/// every version has them as they stand, and only the help differs.
fn keep_quoted(item: &mut Item) {
    let from_the_sentence = item.options.iter().all(|o| item.prompt.contains(o));
    for t in item.tiers.iter_mut().filter(|t| t.level != Level::Standard) {
        t.prompt.clear();
        if from_the_sentence {
            t.options.clear();
            t.answer.clear();
        }
    }
}

/// A 單字學習單 is all English, as a gloss could tell a word's meaning: the Chinese glosses a
/// 基礎版 adds come off again, and a wording with other Chinese is not used.
fn english_only_versions(item: &mut Item) {
    let english = |text: &str| without_cjk_glosses(text).unwrap_or_default();
    for t in &mut item.tiers {
        if t.level == Level::Standard {
            continue;
        }
        t.prompt = english(&t.prompt);
        let options: Vec<String> = t.options.iter().map(|o| english(o)).collect();
        t.options = if options.iter().all(|o| !o.is_empty()) {
            options
        } else {
            Vec::new()
        };
        t.start = t.start.iter().map(|l| english(l)).collect();
        t.start.retain(|l| !l.is_empty());
        if let Some(share) = without_cjk_glosses(&t.share) {
            t.share = share;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::assemble::{printed_answer, printed_option, project, Sheet};
    use crate::worksheet::checks::pattern_leak::LeakRule;
    use crate::worksheet::checks::pattern_words::{
        fixed_words, in_order, is_everyday_word, is_fixed_word, word_spans,
    };
    use crate::worksheet::{
        Audience, BlockKind, Bloom, Chosen, Gloss, Origin, PatternApproach, PatternAsk, SupportKind,
    };

    fn item(id: &str, levels: &[Level]) -> Item {
        Item {
            id: id.into(),
            answer_format: Some("簡答題".into()),
            prompt: format!("Question {id}?"),
            answer: "Because it rained.".into(),
            hint: format!("Think about {id}."),
            frame: "I think ___.".into(),
            levels: levels.to_vec(),
            ..Item::default()
        }
    }

    fn verbal(id: &str, kind: &str, content: &str, levels: &[Level]) -> Scaffold {
        let mut s = Scaffold::support(
            id.into(),
            ScaffoldType::Verbal,
            kind,
            content.into(),
            levels.to_vec(),
        );
        s.sync_bank();
        s
    }

    fn content(levels: &[Level], items: Vec<Item>) -> Content {
        Content {
            levels: levels.to_vec(),
            blocks: vec![Block {
                id: "b1".into(),
                kind: BlockKind::Activity,
                title: "Read".into(),
                items,
                scaffolds: vec![
                    Scaffold::procedural(
                        "b1-sp".into(),
                        KIND_STEPS,
                        vec!["Read it.".into(), "Write.".into()],
                        levels,
                    ),
                    verbal("b1-s1", KIND_FRAMES, "I see ___.", levels),
                    verbal("b1-s2", KIND_EXAMPLE, "Q: Who? A: The cat.", levels),
                ],
                glosses: vec![Gloss {
                    word: "lane".into(),
                    meaning_zh: "巷子".into(),
                    levels: levels.to_vec(),
                    origin: Origin::Teacher,
                    ..Gloss::default()
                }],
                ..Block::default()
            }],
            ..Content::default()
        }
    }

    fn one_version() -> Content {
        let s = [Level::Standard];
        content(&s, vec![item("b1-i1", &s), item("b1-i2", &s)])
    }

    /// Made before: three versions without tiers, the hint printed in 基礎版 only.
    fn three_versions() -> Content {
        let all = Level::ALL;
        content(&all, vec![item("b1-i1", &all), item("b1-i2", &all)])
    }

    /// Made before: a 差異化學習單 with a tier per version.
    fn old_tiered() -> Content {
        let mut c = three_versions();
        c.blocks[0].bloom = Some(Bloom::Remember);
        for i in &mut c.blocks[0].items {
            i.tiers = Level::ALL
                .into_iter()
                .map(|level| ItemTier {
                    level,
                    support_kind: SupportKind::SentenceStarter,
                    support: vec![format!("{} starter …", level.as_str())],
                    answer: format!("The {} answer.", level.as_str()),
                    ..ItemTier::default()
                })
                .collect();
        }
        c
    }

    fn made(id: &str) -> Made {
        let tier = |level, start: &[&str]| ItemTier {
            level,
            prompt: format!("{} wording?", Level::as_str(level)),
            start: start.iter().map(|s| s.to_string()).collect(),
            share: "We say ___.".into(),
            answer: "Rain.".into(),
            ..ItemTier::default()
        };
        Made {
            id: id.into(),
            basic: tier(Level::Basic, &["Who?", "Why?"]),
            advanced: tier(Level::Advanced, &[]),
            suggested_start: "Think.".into(),
            suggested_share: "We say ___ because ___.".into(),
        }
    }

    fn differentiate(c: &Content) -> Content {
        with_versions(
            standard_only(c),
            &[made("b1-i1"), made("b1-i2")],
            &HashMap::new(),
            &["because".to_string()],
            3,
        )
    }

    #[test]
    fn the_versions_keep_their_language_of_meanings_when_made_again() {
        use crate::worksheet::VocabLang;
        let mut c = differentiate(&one_version());
        c.vocabulary_language_by_level = [
            (Level::Basic, VocabLang::Both),
            (Level::Standard, VocabLang::Zh),
        ]
        .into();
        // Alone, the 一般版 prints what it printed; made again, every version does.
        let alone = standard_only(&c);
        assert_eq!(
            alone.vocabulary_language_for(Level::Standard),
            VocabLang::Zh
        );
        let again = differentiate(&c);
        for level in Level::ALL {
            assert_eq!(
                again.vocabulary_language_for(level),
                c.vocabulary_language_for(level)
            );
        }
        // A sheet with a 基礎版 only: that version becomes the 一般版, with its language.
        c.levels = vec![Level::Basic];
        assert_eq!(
            standard_only(&c).vocabulary_language_for(Level::Standard),
            VocabLang::Both
        );
    }

    fn standard_sheet(c: &Content) -> Sheet {
        let mut s = project("T", c, Level::Standard, Audience::Teacher);
        s.version_code = None;
        s.tiering_note = None;
        s
    }

    #[test]
    fn the_general_version_prints_the_same_before_and_after_and_again() {
        for (name, before) in [
            ("one version", one_version()),
            ("three versions", three_versions()),
            ("tiered", old_tiered()),
        ] {
            let after = differentiate(&before);
            assert_eq!(standard_sheet(&after), standard_sheet(&before), "{name}");
            let again = differentiate(&after);
            assert_eq!(
                standard_sheet(&again),
                standard_sheet(&before),
                "{name} again"
            );
            assert_eq!(after.levels, Level::ALL, "{name}");
            assert_eq!(after.differentiated_from, Some(3), "{name}");
            assert_eq!(after.student_order, again.student_order, "{name}");
        }
        // The old three-version sheet did not print its hint in 一般版: it is offered instead.
        let after = differentiate(&three_versions());
        let item = &after.blocks[0].items[0];
        assert_eq!(item.hint, "");
        assert_eq!(item.suggested_start, "Think about b1-i1.");
        // The old 一般版 tier stays; the other two are new.
        let after = differentiate(&old_tiered());
        let tiers = &after.blocks[0].items[0].tiers;
        assert_eq!(tiers.len(), 3);
        assert_eq!(tiers[1].support, ["standard starter …"]);
        assert_eq!(tiers[0].support_kind, SupportKind::None);
        assert_eq!(tiers[0].prompt, "basic wording?");
    }

    #[test]
    fn both_versions_get_their_parts() {
        let c = differentiate(&one_version());
        let basic = project("T", &c, Level::Basic, Audience::Student);
        let advanced = project("T", &c, Level::Advanced, Audience::Student);
        let b = &basic.blocks[0];
        assert_eq!(b.items[0].prompt, "basic wording?");
        assert_eq!(b.items[0].start, ["Who?", "Why?"]);
        assert_eq!(
            b.items[0].share.as_deref(),
            Some("Hello, everyone. We say ___. Thank you.")
        );
        assert_eq!(
            b.items[1].share.as_deref(),
            Some("Hi, everyone. We say ___. Thanks.")
        );
        assert!(b.items[0].hint.is_none() && b.items[0].frame.is_none());
        assert_eq!(b.steps, FALLBACK_STEPS);
        assert!(advanced.blocks[0].items[0].start.is_empty());
        // The pooled frames and example do not follow the versions that have their own.
        let kinds = |s: &Sheet| -> Vec<String> {
            s.blocks[0]
                .supports
                .iter()
                .map(|x| x.kind.clone())
                .collect()
        };
        assert_eq!(kinds(&basic), [KIND_EXAMPLE, KIND_WORD_LIST]);
        assert_eq!(kinds(&advanced), [KIND_WORD_LIST]);
        assert_eq!(basic.blocks[0].glosses.len(), 1);
        // A question added later prints the 一般版's hint and frame everywhere.
        let mut c = c;
        c.blocks[0].items.push(item("b1-i9", &Level::ALL));
        let advanced = project("T", &c, Level::Advanced, Audience::Student);
        assert_eq!(
            advanced.blocks[0].items[2].hint.as_deref(),
            Some("Think about b1-i9.")
        );
        assert!(advanced.blocks[0].items[2].frame.is_some());
    }

    #[test]
    fn choices_saved_with_their_letters_print_them_once() {
        let mut c = differentiate(&one_version());
        let item = &mut c.blocks[0].items[0];
        item.answer_format = Some("選擇題".into());
        item.options = ["pay for", "care for", "wait"].map(str::to_string).to_vec();
        item.tiers[0].options = ["(A) pay for", "(B) look after", "(A) again"]
            .map(str::to_string)
            .to_vec();
        item.tiers[0].answer = "(B) look after".into();
        let sheet = project("T", &c, Level::Basic, Audience::Teacher);
        let printed = &sheet.blocks[0].items[0];
        let lines: Vec<String> = printed
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| printed_option(o, i))
            .collect();
        // 「(A) again」 is the third choice's own text.
        assert_eq!(lines, ["(A) pay for", "(B) look after", "(C) (A) again"]);
        let answer = printed.answer.as_deref().unwrap();
        assert_eq!(
            printed_answer(Some("選擇題"), answer, &printed.options),
            "(B) look after"
        );
    }

    #[test]
    fn suggestions_only_fill_what_is_missing() {
        let mut c = one_version();
        c.blocks[0].items[0].hint.clear();
        c.blocks[0].items[0].frame.clear();
        let after = differentiate(&c);
        let items = &after.blocks[0].items;
        assert_eq!(items[0].suggested_start, "Think.");
        assert_eq!(
            items[0].suggested_share,
            "I'd like to share my answer. We say ___ because ___. Thanks for listening."
        );
        assert_eq!(items[1].suggested_start, "");
        assert_eq!(items[1].suggested_share, "");
    }

    #[test]
    fn a_word_list_both_versions_print_is_not_repeated() {
        let mut c = one_version();
        c.blocks[0].scaffolds.push(verbal(
            "b1-s3",
            KIND_WORD_LIST,
            "because, so",
            &[Level::Standard],
        ));
        let after = differentiate(&c);
        assert!(after.blocks[0].scaffolds.iter().all(|s| s.id != "b1-dw"));
    }

    #[test]
    fn share_frames_take_turns_and_never_repeat_in_a_version() {
        for level in Level::ALL {
            let frames: Vec<String> = (0..20).map(|k| share_frame(level, k, "___.")).collect();
            let unique: std::collections::HashSet<&String> = frames.iter().collect();
            assert_eq!(unique.len(), 20, "{level:?}");
            assert!(frames
                .iter()
                .all(|f| f.to_lowercase().contains("thank") || f.contains("appreciate")));
        }
        assert_eq!(
            middle_only("Hello, everyone. We could count ___. As a result, ___. Thank you."),
            "We could count ___. As a result, ___."
        );
        assert_eq!(
            middle_only("Here is my idea. The data would show ___. Thanks for listening."),
            "The data would show ___."
        );
    }

    #[test]
    fn a_prompt_that_asks_for_a_sentence_of_the_students_own_is_known() {
        for own in [
            "\"waste\": write a sentence about something you waste at home.",
            "Write your own sentence with \"protect\".",
            "Write one sentence using so … that",
            "Write a true sentence about your school day.",
            "Use the whole phrase \"pay for\" to write a sentence.",
            "Use “eventual” in a sentence.",
            "Make two sentences of your own with the pattern.",
            "用 waste 造句。",
        ] {
            assert!(asks_own_sentence(own), "{own}");
        }
        for not in [
            "Answer in complete sentences.",
            "Write two sentences to explain why Wei-ting counted.",
            "Write one sentence that explains why the shop closed.",
            "Why did the shop close? Answer in one sentence.",
            "Which sentence is about the shop?",
            "Explain it in your own words. Use one sentence.",
            "Use details from the text to write one sentence.",
            "Read your own sentence to your partner.",
        ] {
            assert!(!asks_own_sentence(not), "{not}");
        }
    }

    #[test]
    fn an_own_sentence_frame_reads_after_every_opening() {
        assert_eq!(
            share_frame(Level::Basic, 1, own_sentence_middle(Level::Basic)),
            "Hi, everyone. My sentence is ___. I wrote it because ___. Thanks."
        );
        assert_eq!(
            share_frame(Level::Standard, 2, own_sentence_middle(Level::Standard)),
            "Here is my answer. My sentence is ___, and I wrote it because ___. Thank you."
        );
        assert_eq!(
            share_frame(Level::Advanced, 3, own_sentence_middle(Level::Advanced)),
            "I would like to present my answer. My sentence is ___. I wrote about this because \
             ___, and it shows that ___. Thank you for considering my view."
        );
        // Every opening is still recognised when the model writes one anyway.
        for level in Level::ALL {
            for k in 0..20 {
                assert_eq!(
                    middle_only(&share_frame(level, k, "We say ___.")),
                    "We say ___."
                );
            }
        }
    }

    /// A 句型學習單 of `pattern` with a question of every kind its fixed steps ask.
    fn pattern_sheet(pattern: &str, approach: PatternApproach) -> Content {
        let s = [Level::Standard];
        let ask = |step: PatternStep, prompts: &[&str]| Block {
            id: format!("ps-{step:?}").to_lowercase(),
            title: "Part A".into(),
            pattern_step: Some(step),
            items: prompts
                .iter()
                .enumerate()
                .map(|(i, prompt)| Item {
                    prompt: prompt.to_string(),
                    hint: String::new(),
                    frame: String::new(),
                    ..item(&format!("{step:?}-i{i}"), &s)
                })
                .collect(),
            ..Block::default()
        };
        let box_of = |id: &str| Scaffold {
            heading: Some("Examples".into()),
            ..verbal(id, "標示關鍵概念或字彙", "1. It rained.", &s)
        };
        let mut look = ask(PatternStep::Look, &[]);
        look.scaffolds = vec![box_of("look-s1")];
        let mut find = ask(
            PatternStep::Find,
            &[
                "Which words do you see in every sentence?",
                "What is missing in the last sentence?",
                "Write the rule in your own words.",
            ],
        );
        find.items[2].answer_format = Some(AnswerFormat::Table);
        let mut check = ask(PatternStep::Check, &["Do we see a dog?", "One day or two?"]);
        check.items[1].answer_format = Some(AnswerFormat::Choice);
        check.items[1].options = vec!["One".into(), "Two".into()];
        let mut share = ask(PatternStep::Share, &["Read one of your sentences."]);
        share.items[0].frame = "My sentence is ______.".into();
        let mut rule = ask(PatternStep::Rule, &[]);
        rule.scaffolds = vec![box_of("rule-s1")];
        let mut out = Content {
            levels: s.to_vec(),
            blocks: vec![
                ask(
                    PatternStep::Read,
                    &[&format!("\"It rained.\" (Paragraph 1) {READ_QUESTION}")],
                ),
                look,
                find,
                check,
                ask(PatternStep::Practice, &["Join the two sentences."]),
                share,
                rule,
            ],
            ..Content::default()
        };
        let mut chosen = Chosen::default();
        chosen.settings.pattern = Some(PatternAsk {
            pattern: pattern.into(),
            form: format!("Use {pattern} in a sentence."),
            approach,
            ..PatternAsk::default()
        });
        out.chosen = Some(chosen);
        out
    }

    fn versions_of(c: &Content) -> Content {
        with_versions(standard_only(c), &[], &HashMap::new(), &[], 1)
    }

    #[test]
    fn the_same_questions_of_a_pattern_sheet_get_fixed_help() {
        let before = pattern_sheet("more + noun + than", PatternApproach::Discover);
        let after = versions_of(&before);
        assert_eq!(standard_sheet(&after), standard_sheet(&before));
        let tier = |b: usize, i: usize, level| {
            let item = &after.blocks[b].items[i];
            item.tier(level).cloned().expect("a version")
        };
        let read = tier(0, 0, Level::Basic);
        assert_eq!((read.prompt.as_str(), read.options.len()), ("", 0));
        assert_eq!(read.answer, "Because it rained.");
        assert_eq!(read.start[0], "Who or what is this sentence about?");
        assert_eq!(
            read.share,
            "Hello, everyone. This sentence is about ___. It says that ___. Thank you."
        );
        assert!(tier(0, 0, Level::Advanced).start.is_empty());
        // Each question of Find has help that fits it, and the openings take turns.
        for (i, share) in [
            "Hi, everyone. My answer is ___. I can see this in sentence ___. Thanks.",
            "Hi, class. The last sentence needs ___. I can see this in sentence ___. Thank you \
             for listening.",
            "Hello, class. My rule is ___. We use it when ___. Thanks for listening.",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(tier(2, i, Level::Basic).share, share);
            assert_eq!(tier(2, i, Level::Basic).start.len(), 2);
        }
        assert!(tier(3, 0, Level::Basic).share.contains("My answer is ___."));
        assert_eq!(
            tier(3, 1, Level::Advanced).share,
            "Here is my idea. I chose ___. My reason is ___, and this shows that ___. Thank you \
             for your attention."
        );
        // The 一般版 gets the same as waiting suggestions.
        let item = &after.blocks[2].items[1];
        assert!(item.hint.is_empty() && item.frame.is_empty());
        assert!(item
            .suggested_share
            .contains("The last sentence needs ___, and I can see this in sentence ___."));
        assert!(!item.suggested_start.is_empty());
        // A question of Practice the model did not write (an exam question the teacher picked)
        // keeps its words and gets the program's help.
        let picked = tier(4, 0, Level::Basic);
        assert_eq!((picked.prompt.as_str(), picked.start.len()), ("", 2));
        assert!(picked.share.contains("My answer is ___."));
        // Share with a Partner has its frame in every version; The Rule asks nothing.
        for b in &after.blocks[5..] {
            assert!(b.items.iter().all(|i| i.tiers.is_empty()), "{}", b.id);
            assert!(b.scaffolds.iter().all(|s| s.steps.is_empty()), "{}", b.id);
        }
        for b in &after.blocks[..4] {
            let steps: Vec<_> = b.scaffolds.iter().filter(|s| !s.steps.is_empty()).collect();
            assert_eq!(steps.len(), 1, "{}", b.id);
            assert_eq!(steps[0].levels, [Level::Basic, Level::Advanced]);
        }
        // Again: nothing twice.
        assert_eq!(versions_of(&after).blocks, after.blocks);
    }

    #[test]
    fn the_teachers_steps_stay_and_an_empty_step_stays_empty() {
        let mut c = pattern_sheet("more + noun + than", PatternApproach::Discover);
        c.blocks[0].scaffolds.push(Scaffold::procedural(
            "t1".into(),
            KIND_STEPS,
            vec!["Listen first.".into()],
            &[Level::Standard],
        ));
        c.blocks[3].items.clear();
        let after = versions_of(&c);
        assert_eq!(after.blocks[0].scaffolds.len(), 1);
        assert_eq!(after.blocks[0].scaffolds[0].levels, Level::ALL);
        assert!(after.blocks[3].scaffolds.is_empty());
        // The fixed steps of a 單字學習單 have no versions at all.
        let mut c = one_version();
        c.blocks[0].word_step = Some(WordStep::Rate);
        let after = differentiate(&c);
        assert!(after.blocks[0].items.iter().all(|i| i.tiers.is_empty()));
        assert_eq!(after.blocks[0].scaffolds.len(), 3);
    }

    #[test]
    fn the_quoted_sentence_and_its_words_are_the_same_in_every_version() {
        let mut c = one_version();
        let block = &mut c.blocks[0];
        block.word_step = Some(WordStep::Guess);
        block.items.truncate(1);
        let item = &mut block.items[0];
        item.prompt = "\"Mia is frugal and saves her pay.\" Which word helps you?".into();
        item.options = vec!["saves".into(), "pay".into()];
        item.answer = "saves".into();
        let id = item.id.clone();
        let reworded = |options: &[&str]| ItemTier {
            prompt: "\"Mia is careful with money.\" Which word assists you?".into(),
            options: options.iter().map(|o| o.to_string()).collect(),
            answer: options[0].to_string(),
            start: vec!["What does Mia do?".into()],
            ..ItemTier::default()
        };
        let made = [Made {
            id,
            basic: reworded(&["keeps", "money"]),
            advanced: reworded(&["retains", "salary"]),
            suggested_start: String::new(),
            suggested_share: String::new(),
        }];
        let versions = |c: &Content| with_versions(c.clone(), &made, &HashMap::new(), &[], 1);
        for t in &versions(&c).blocks[0].items[0].tiers {
            assert!(t.prompt.is_empty() && t.options.is_empty() && t.answer.is_empty());
        }
        assert_eq!(
            versions(&c).blocks[0].items[0].tiers[0].start,
            ["What does Mia do?"]
        );
        // A sheet made before chose among meanings: those are worded for each version.
        c.blocks[0].items[0].options = vec!["careful with money".into(), "rich".into()];
        let old = versions(&c);
        assert_eq!(old.blocks[0].items[0].tiers[0].options, ["keeps", "money"]);
        assert!(old.blocks[0].items[0].tiers[0].prompt.is_empty());
    }

    #[test]
    fn the_fixed_help_says_nothing_about_the_rule() {
        for pattern in [
            "more + noun + than",
            "as + adj. + as",
            "the same as",
            "be identical to",
            "similar to that of",
            "so + adj. + that + S + V",
            "such + noun + that",
            "too … to",
            "adj. + enough + to V",
            "not only … but also …",
            "not … until …",
            "neither … nor …",
            "either … or …",
            "because of",
            "because",
            "in order to",
            "although + S + V",
            "despite + V-ing",
            "unless + S + V",
            "used to + V",
            "would rather … than …",
            "had better + V",
            "It is … that …",
            "If + S + had + p.p., S + would have + p.p.",
            "by the time",
            "no sooner … than …",
            "the + comparative, the + comparative",
            "prevent … from + V-ing",
            "instead of",
            ", which + V",
            "twice as … as",
            "compared with",
            "no matter how",
            "as if",
            "past perfect",
        ] {
            let before = pattern_sheet(pattern, PatternApproach::Discover);
            let after = versions_of(&before);
            let rule = LeakRule::of(&before).expect("the students find the rule");
            assert!(!rule.adds_leak(&before, &after), "{pattern}");
            let fixed = fixed_words(pattern);
            let mut help: Vec<String> = Vec::new();
            for b in &after.blocks[..4] {
                help.extend(b.scaffolds.iter().flat_map(|s| s.steps.clone()));
                for i in &b.items {
                    help.extend(i.tiers.iter().flat_map(|t| t.start.clone()));
                    help.push(i.suggested_start.clone());
                    // The openings and thanks are those of every sheet.
                    let shares = i.tiers.iter().map(|t| &t.share);
                    help.extend(shares.chain([&i.suggested_share]).map(|s| middle_only(s)));
                }
            }
            for text in &help {
                assert!(
                    fixed.len() < 2 || !in_order(text, &fixed),
                    "{pattern}: {text}"
                );
                for (_, _, word) in word_spans(text) {
                    let mut telling = fixed.iter().flatten().filter(|w| !is_everyday_word(w));
                    assert!(
                        !telling.any(|w| is_fixed_word(&word, w)),
                        "{pattern}: {text}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_call_whose_blocks_have_their_steps_is_not_asked_for_them() {
        let ids = ["q1".to_string()];
        assert!(schema(&ids, &["b1".to_string()])["properties"]
            .get("steps")
            .is_some());
        assert!(schema(&ids, &[])["properties"].get("steps").is_none());
    }

    #[test]
    fn the_language_objectives_name_their_words() {
        let objective = |kind, text: &str| Objective {
            id: "o1".into(),
            kind,
            text: text.into(),
            student_facing_en: String::new(),
            origin: Origin::Teacher,
            sop_id: None,
        };
        let settings = Settings {
            language_objective: Some("學生能用「data」和 because, so, as a result 說明。".into()),
            ..Settings::default()
        };
        let objectives = [
            objective(ObjectiveType::Content, "Explain however things change."),
            objective(
                ObjectiveType::Language,
                "I can use \"as a result\" and However.",
            ),
        ];
        assert_eq!(
            objective_words(&objectives, &settings),
            ["data", "because", "so", "as a result", "however"]
        );
    }
}
