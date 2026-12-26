//! Automatic checks of the four worksheet steps, ported from
//! research/sop-validation/chain/checks.py (docs/LLM_VALIDATION.md section 5).
//!
//! Every `evaluate_*` does two things at once: it reports which checks failed (a failure sends
//! the output back to the model once, with the problems listed), and it returns the output with
//! the offending parts taken out. After the repair call the cleaned output is what the teacher
//! gets, so one bad item never costs the whole step; only an output with nothing usable left is
//! blocked.

#[cfg(test)]
use super::frames::direction_line;
#[cfg(test)]
use items::{
    item_wellformed, missing_blank, true_false_fix, true_false_question, MissingBlank, TrueFalseFix,
};
#[cfg(test)]
use scaffolds::SCAFFOLD_CHECKS;
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use crate::checks::CheckResult;
use crate::text::clip_chars;
use crate::text::{clean_markup, locate_verbatim, norm, tokenize};
use crate::worksheet::Bloom;
use regex::Regex;

pub use crate::checks::Eval;

mod bloom;
pub(crate) mod choices;
mod differentiate;
mod exit;
mod items;
mod objective;
pub mod pattern_leak;
pub mod pattern_rule;
pub mod pattern_sheet;
pub mod pattern_words;
pub mod phrases;
pub mod real_quotes;
mod scaffolds;
mod section;
pub(crate) mod sheet_text;
mod supports;
pub(crate) mod synonyms;
mod tasks;
#[cfg(test)]
mod tests;
pub mod vocab_extras;
pub mod vocab_sheet;
mod warmup;

pub(crate) use super::frames::{
    greeting_frame, has_blank_marker, mentions_frame, repeated_frame_end, sentence_frame_only,
    split_directions, split_frames, starter_frame, word_count, BLANK_MARKER,
};
pub use super::frames::{open_format, without_own_number, BLANK, FRAME_TASK};
pub use bloom::{
    evaluate_bloom_check, evaluate_bloom_level, formats_named, steps_for_questions,
    steps_to_review, BloomCtx, CleanBloomItem, CleanBloomLevel, Judged,
};
pub use differentiate::{evaluate_differentiate, DiffQuestion, Differentiated, Fallback};
pub use exit::{evaluate_exit, evaluate_exit_items, uncovered_objectives, ExitCtx};
pub(crate) use items::normalize_choice;
pub use items::YES_NO_REASON;
pub(crate) use objective::ObjectiveCopy;
pub use objective::{
    objective_copy_note, objective_lines, CHECK_NOT_AN_OBJECTIVE, OBJECTIVE_COPY_WORDS,
};
pub use scaffolds::{
    canonical_target, evaluate_scaffolds, item_frame, item_hint, without_cjk_glosses, ScaffoldsCtx,
    TargetItems, ITEM_FRAME_CHARS, ITEM_HINT_CHARS,
};
pub use section::{
    evaluate_revision, evaluate_section, CleanRevision, CleanSection, CleanSectionItem,
    RevisionDraft, SectionCtx,
};
pub use supports::{evaluate_template_section, CleanSupport, SupportsCtx, TemplateSection};
pub use tasks::{default_block_title, evaluate_tasks, uncovered_paragraphs, TasksCtx};
pub use warmup::{evaluate_warmup, Candidate, CleanActivity, CleanWarmup, CleanWord, WarmupCtx};

/// The check that a block's steps and hints ask only for what its questions ask (#584).
pub const CHECK_STEPS_MATCH: &str = "steps_match_questions";

/// Words that ask students to compare two things (#584). Only wordings that mean a comparison
/// and nothing else: 「different」 or 「both」 are also said of one thing, so they are not here.
static COMPARE_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\bwhereas\b|\bcompar(?:e|es|ed|ing|ison|isons)\b|\bcontrast(?:s|ed|ing)?\b|\bunlike\b|\bon the other hand\b|\bdifferences?\b|\bdiffer(?:s|ed)?\b|\bsimilarit(?:y|ies)\b",
    )
    .expect("valid regex")
});

/// Checking one's own work is not a comparison of two things in the text: 「compare your
/// answers」「compare with a partner」 (#584).
static PEER_CHECK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\bcompar(?:e|ing)\s+(?:your|the|their|our)\s+(?:answers?|notes|work|ideas)\b|\bcompar(?:e|ing)\s+(?:answers?|notes)\b|\bcompar(?:e|ing)\s+with\s+(?:a|your)\s+(?:partner|classmate|group)\b",
    )
    .expect("valid regex")
});

/// Whether `text` asks students to compare (a step, a hint, a question or its answer). Checking
/// one's own work ([`PEER_CHECK`]) is taken out first: it does not compare two things.
pub fn asks_comparison(text: &str) -> bool {
    COMPARE_WORDS.is_match(&PEER_CHECK.replace_all(text, " "))
}

/// Whether a question asks for a comparison: its prompt or reference answer compares. The hint
/// is left out: a hint is what is being checked. (The checked items carry no sentence frame.)
pub fn question_compares(prompt: &str, answer: &str) -> bool {
    asks_comparison(prompt) || asks_comparison(answer)
}

/// Words a warm-up question uses whatever the text is about: they do not tie it to the text.
/// Run through [`tokenize`] like the question, so both have the same stems.
pub(super) const GENERIC_WORDS: &str =
    "know knew look find found name think thought where when which who \
    whom why people person thing something anything everything someone anyone everyone write \
    tell talk share listen partner group class classmate read reading text story passage title \
    picture photo ever time make want need good way many much also only really today already \
    down answer question word sentence idea guess like favorite favourite usually often never \
    always first last give take come feel similar situation experience happen happened kind \
    example important different theirs";

pub(super) static GENERIC: LazyLock<HashSet<String>> =
    LazyLock::new(|| tokenize(GENERIC_WORDS).into_iter().collect());

/// The Latin words of `text` that could tie it to a topic (no stopwords, no generic words).
pub(super) fn content_words(text: &str) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .filter(|t| t.chars().all(|c| c.is_ascii_alphabetic()) && !GENERIC.contains(t))
        .collect()
}

/// `word` is one of the text's words, or shares its start with one (garden, gardening; roof,
/// rooftop), counting only starts of four letters or more.
pub(super) fn in_text(word: &str, text_words: &[String]) -> bool {
    text_words.iter().any(|t| {
        t == word
            || (t.len().min(word.len()) >= 4
                && (t.starts_with(word) || word.starts_with(t.as_str())))
    })
}

/// Words a step uses whatever the text is about (how to work, not what about): they do not tie
/// a step to its questions (#584).
const STEP_WORDS: &str = "step steps paragraph paragraphs line lines underline highlight circle \
    box mark label check answer answers question questions sentence sentences word words key \
    clue clues detail details main idea ideas note notes list number numbers order first second \
    third next then finally before after again back carefully own use using quote evidence \
    support supports reason reasons explain describe choose pick fill blank blanks complete copy \
    draw match table chart organizer organiser frame example examples part parts end beginning \
    middle start information fact facts text title picture partner group share help helps under \
    best short long against aloud loud above below across through during without between among \
    within every whole together yourself slowly quickly sure ready least ask try work show decide \
    discuss agree disagree opinion understand remember imagine notice speak say mean meaning \
    means topic theme reread skim scan predict connect link linking locate search spot point \
    points summarize summarise summary retell paraphrase phrase phrases vocabulary column \
    columns row rows cell cells page side full correct finish finished begin stop pair pairs \
    teacher prompt task tasks activity activities worksheet tick writing count add sort \
    organize organise identify";

static STEP_GENERIC: LazyLock<HashSet<String>> =
    LazyLock::new(|| tokenize(STEP_WORDS).into_iter().collect());

/// The check that a step's details are in its own questions (#584).
pub const CHECK_STEPS_GROUNDED: &str = "steps_grounded";

/// The content words of what a step serves (its questions, answers, evidence; a warm-up's
/// questions and key words), to tie each step to (#584).
pub fn target_words(texts: &[&str]) -> Vec<String> {
    content_words(&texts.join(" "))
}

/// The content words of `step` that tie it to nothing in `target` (a word or a word sharing its
/// first four letters, as [`in_text`]): empty when the step names no content word, or names at
/// least one its target has. #574's rule, for steps (#584).
pub fn ungrounded_words(step: &str, target: &[String]) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for w in content_words(step) {
        if !STEP_GENERIC.contains(&w) && !words.contains(&w) {
            words.push(w);
        }
    }
    if words.is_empty() || target.is_empty() || words.iter().any(|w| in_text(w, target)) {
        return Vec::new();
    }
    words
}

/// Collects failures per check, in the order the checks are declared.
struct Tally {
    names: Vec<&'static str>,
    failures: BTreeMap<&'static str, Vec<String>>,
    /// Problems the code fixed completely: reported, but no reason for a repair call.
    fixed: BTreeMap<&'static str, Vec<String>>,
    problems: Vec<String>,
    repairs: Vec<String>,
}

fn joined(list: &[String]) -> String {
    list.iter()
        .take(5)
        .map(|s| clip_chars(s, 160))
        .collect::<Vec<_>>()
        .join("；")
}

impl Tally {
    fn new(names: impl IntoIterator<Item = &'static str>) -> Self {
        Self {
            names: names.into_iter().collect(),
            failures: BTreeMap::new(),
            fixed: BTreeMap::new(),
            problems: Vec::new(),
            repairs: Vec::new(),
        }
    }

    /// Records a failed check, what to tell the model and what the code does about it.
    fn fail(&mut self, name: &'static str, problem: String, repair: &str) {
        debug_assert!(self.names.contains(&name), "undeclared check {name}");
        self.failures.entry(name).or_default().push(problem.clone());
        if !repair.is_empty() {
            self.repairs
                .push(format!("{repair}：{}", clip_chars(&problem, 160)));
        }
        self.problems.push(problem);
    }

    /// Records a problem the code has fully repaired (`repair` says how). The check still
    /// passes: on its own it never costs a repair call, but if one is made for another reason
    /// the model is told about this too.
    fn fixed(&mut self, name: &'static str, problem: String, repair: &str) {
        debug_assert!(self.names.contains(&name), "undeclared check {name}");
        let note = format!("{repair}：{}", clip_chars(&problem, 160));
        self.fixed.entry(name).or_default().push(note.clone());
        self.repairs.push(note);
        self.problems.push(problem);
    }

    fn finish<T>(self, output: Option<T>) -> Eval<T> {
        let results = self
            .names
            .iter()
            .map(
                |name| match (self.failures.get(name), self.fixed.get(name)) {
                    (Some(list), _) => CheckResult::fail(name, joined(list)),
                    (None, Some(list)) => CheckResult::repaired(name, joined(list)),
                    (None, None) => CheckResult::pass(name),
                },
            )
            .collect();
        Eval {
            output,
            results,
            problems: self.problems,
            repairs: self.repairs,
        }
    }
}

pub(super) fn clean(s: &str) -> String {
    clean_markup(s)
}

/// A question's prompt, cleaned, without a number of its own at the start: the sheet numbers
/// its questions ([`crate::worksheet::assemble::without_own_number`]).
fn clean_prompt(s: &str) -> String {
    crate::worksheet::frames::without_own_number(&clean(s)).to_string()
}

fn clean_all(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|s| clean(s))
        .filter(|s| !s.is_empty())
        .collect()
}

fn checked_bloom(raw: Option<&str>, question: &str, tally: &mut Tally) -> Option<Bloom> {
    let bloom = raw.and_then(Bloom::parse);
    if bloom.is_none() {
        tally.fail(
            "labels_from_spec_sets",
            format!("{question} 缺少有效的 bloom 層次。"),
            "依這一題實際要求的認知活動補上 bloom",
        );
    }
    bloom
}

/// Shorter pieces of a spliced quote are fragments, not evidence.
pub const MIN_EVIDENCE_WORDS: usize = 5;

/// How a flow treats an item's evidence quote.
#[derive(Clone, Copy, PartialEq)]
enum Evidence {
    /// A note for the teacher: cut down or dropped in code, never costs a repair call.
    Note,
    /// Not shown as a requirement: a quote that is not verbatim is cut down or cleared.
    Optional,
    /// Every item needs one: none (or none verbatim) fails the item.
    Required,
}

/// The evidence of one item: cleaned, located in `passage` (cut down to its longest verbatim
/// piece when it is spliced), what the code repaired noted in `t`. `Err` when the item has to be
/// dropped ([`Evidence::Required`] with no usable quote).
fn checked_evidence(
    raw: &str,
    passage: &str,
    iname: &str,
    mode: Evidence,
    t: &mut Tally,
) -> Result<Option<String>, ()> {
    let evidence = clean(raw);
    if evidence.is_empty() && mode != Evidence::Required {
        return Ok(None);
    }
    let span = locate_verbatim(&evidence, passage).filter(|_| !evidence.is_empty());
    if mode == Evidence::Note && span.is_some() {
        return Ok(span);
    }
    let found =
        span.or_else(|| verbatim_piece(&evidence, passage).filter(|_| !evidence.is_empty()));
    let quoted = clip_chars(&evidence, 120);
    let cut = if found.is_some() {
        "只留下其中逐字的一段"
    } else {
        "清空這一題的依據"
    };
    match (mode, &found) {
        (Evidence::Note, _) => t.fixed(
            "evidence_verbatim",
            format!(
                "{iname} 的 evidence「{quoted}」不是教材的連續片段。請逐字複製一段連續文字，不可用「...」省略或拼接；找不到就填 null。"
            ),
            cut,
        ),
        (Evidence::Required, None) => {
            t.fail(
                "evidence_verbatim",
                if evidence.is_empty() {
                    format!("{iname} 沒有 evidence；這個層次的每一題都要從教材逐字複製一段連續文字當作依據。")
                } else {
                    format!(
                        "{iname} 的 evidence「{quoted}」不是教材的連續片段。請逐字複製一段連續文字（至少 5 個英文字），不可改寫，不可用「...」省略或拼接。"
                    )
                },
                "拿掉這一題",
            );
            return Err(());
        }
        (Evidence::Required, Some(piece)) if *piece != evidence => t.fixed(
            "evidence_verbatim",
            format!("{iname} 的 evidence「{quoted}」不完全是教材的連續片段。"),
            cut,
        ),
        (Evidence::Optional, _) if found.as_deref() != Some(evidence.as_str()) => t.fixed(
            "evidence_verbatim",
            format!("{iname} 的 evidence「{quoted}」不是教材的連續片段。"),
            cut,
        ),
        _ => {}
    }
    Ok(found)
}

/// The longest piece of a quote that is word for word in `passage` and at least five words
/// long ([`MIN_EVIDENCE_WORDS`]). The quote is cut where the model joined pieces: at "..." / "…"
/// and at sentence ends.
pub fn verbatim_piece(quote: &str, passage: &str) -> Option<String> {
    let mut pieces: Vec<String> = Vec::new();
    for part in quote.replace('…', "...").split("...") {
        // Where sentences may end; every run of consecutive sentences is a candidate (so an
        // abbreviation such as "Mrs." does not cut a sentence in two).
        let mut cuts = vec![0];
        let chars: Vec<(usize, char)> = part.char_indices().collect();
        for (k, (i, c)) in chars.iter().enumerate() {
            let next_is_space = chars.get(k + 1).is_none_or(|(_, n)| n.is_whitespace());
            if matches!(c, '.' | '!' | '?' | ';') && next_is_space {
                cuts.push(i + c.len_utf8());
            }
        }
        if cuts.last() != Some(&part.len()) {
            cuts.push(part.len());
        }
        for a in 0..cuts.len() {
            for b in a + 1..cuts.len() {
                pieces.push(part[cuts[a]..cuts[b]].to_string());
            }
        }
    }
    pieces
        .into_iter()
        .map(|p| {
            p.trim()
                .trim_matches(|c: char| c == '"' || c == '\'' || c == '“' || c == '”')
                .trim()
                .to_string()
        })
        .filter(|p| word_count(p) >= MIN_EVIDENCE_WORDS)
        .filter_map(|p| locate_verbatim(&p, passage))
        .max_by_key(|p| p.chars().count())
}

/// An answer of four words or more that appears word for word in `text`.
pub(crate) fn contains_answer(text: &str, answer: &str) -> bool {
    let a = norm(answer).to_lowercase();
    word_count(&a) >= 4 && norm(text).to_lowercase().contains(&a)
}

/// A hint that points at the answer's exact place: 「the word immediately before professor」.
static HINT_POSITION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(?:immediately|right|just|directly)\s+(?:before|after|next\s+to|in\s+front\s+of)\b|\bthe\s+(?:word|phrase|name)s?\s+(?:just\s+)?(?:before|after|next\s+to)\b|\b(?:first|last|second|third|final)\s+words?\s+(?:of|in)\b",
    )
    .expect("valid regex")
});

/// A hint that gives the answer's length: 「a two-word phrase」「one word」.
static HINT_LENGTH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(?:one|two|three|four|five|single|\d+)[-\s]words?\b|\bhow\s+many\s+words\b|\b\d+\s+letters?\b",
    )
    .expect("valid regex")
});

/// A hint that gives the answer's part of speech: 「Check the adjective that describes …」.
static HINT_PART_OF_SPEECH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(?:the|an?|one|which)\s+(?:adjective|adverb|noun|verb|preposition|conjunction|pronoun|article)s?\b",
    )
    .expect("valid regex")
});

/// Words of a short answer that say nothing on their own.
const HINT_COMMON_WORDS: [&str; 24] = [
    "about", "after", "also", "been", "before", "both", "from", "have", "into", "more", "most",
    "only", "some", "than", "that", "their", "them", "then", "there", "they", "this", "were",
    "what", "with",
];

/// Why a hint gives the answer away instead of narrowing the search, in the teacher's words, or
/// `None` (issue #289). A hint may name the paragraph to look in or a strategy; it may not point
/// at the answer's exact place, give its length or part of speech, or carry a word of a short
/// answer (an answer of four words or more is [`contains_answer`]'s; a choice letter, True,
/// False and the like say nothing).
pub(crate) fn hint_gives_away(hint: &str, answer: &str) -> Option<&'static str> {
    if HINT_POSITION.is_match(hint) {
        return Some("提示直接指出答案在哪個字的前後");
    }
    if HINT_LENGTH.is_match(hint) {
        return Some("提示透露了答案有幾個字");
    }
    if HINT_PART_OF_SPEECH.is_match(hint) {
        return Some("提示透露了答案的詞性");
    }
    let answer = norm(answer).to_lowercase();
    if word_count(&answer) < 4 {
        let hint_words: Vec<String> = norm(hint)
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        let gives = answer
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 4)
            .filter(|w| !HINT_COMMON_WORDS.contains(w))
            .filter(|w| !["true", "false", "given", "none"].contains(w))
            .any(|w| hint_words.iter().any(|h| h == w));
        if gives {
            return Some("提示裡寫出了答案的字");
        }
    }
    None
}
