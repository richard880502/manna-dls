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
use super::checks::without_cjk_glosses;
use super::from_text;
use super::tiered::student_order_for;
use super::{
    Block, Content, Item, ItemTier, Level, Objective, Scaffold, ScaffoldType, Settings,
    KIND_EXAMPLE, KIND_FRAMES, KIND_STEPS, KIND_WORD_LIST,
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
/// `blocks`. Every string and array is capped.
pub fn schema(ids: &[String], blocks: &[String]) -> Value {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let blocks: Vec<&str> = blocks.iter().map(String::as_str).collect();
    obj(vec![
        (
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
        ),
        (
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
        ),
    ])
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
    "Here is what I think.",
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
    "Here is what I concluded.",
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
/// questions, matched by id (a question `made` does not have gets none), each block's `steps`
/// for them, and the words the 語言目標 name. `from` is the version they were made from.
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
        // The fixed steps every version prints the same.
        let same = b.same_in_all_versions();
        for item in &mut b.items {
            item.levels = Level::ALL.to_vec();
            if let Some(made) = made.get(item.id.as_str()).filter(|_| !same) {
                add_versions(item, made, k);
                if b.word_step.is_some() || b.pattern_step.is_some() {
                    english_only_versions(item);
                }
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
        for s in &mut b.scaffolds {
            if s.kind_type == ScaffoldType::Procedural {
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
        if !b.items.is_empty() && !same {
            let lines = steps
                .get(&b.id)
                .cloned()
                .unwrap_or_else(|| FALLBACK_STEPS.map(str::to_string).to_vec());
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

/// The fixed-step sheets are all English: the Chinese glosses a 基礎版 adds come off again, and a
/// wording with other Chinese is not used.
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::assemble::{project, Sheet};
    use crate::worksheet::{Audience, BlockKind, Bloom, Gloss, Origin, SupportKind};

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
