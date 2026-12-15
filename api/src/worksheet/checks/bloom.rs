//! Questions of one Bloom level, and the Bloom judge.

use super::items::{organizer_of, table_of};
use super::objective::objective_check;
use super::section::{item_checks, syllable_answer_from_dictionary};
use super::{
    checked_evidence, clean, clean_all, clean_prompt, contains_answer, hint_gives_away,
    CleanSectionItem, Eval, Evidence, ObjectiveCopy, Tally, CHECK_NOT_AN_OBJECTIVE,
    CHECK_STEPS_GROUNDED, CHECK_STEPS_MATCH,
};
use crate::syllables;
use crate::text::clip_chars;
use crate::worksheet::bloom::{RawBloomCheck, RawBloomLevel, HINT_CHARS, REASON_CHARS};
use crate::worksheet::organizer::RawOrganizer;
use crate::worksheet::table::RawTable;
use crate::worksheet::Bloom;
use crate::worksheet::{
    ItemTier, Level, FMT_CHOICE, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE, FMT_TRUE_FALSE,
};

// ---------------------------------------------------------------- questions of one Bloom level

/// One call of `worksheet_bloom_level` (or `worksheet_tiered_level`): the level, the formats it
/// may use, the material and how many questions were asked for.
pub struct BloomCtx<'a> {
    pub bloom: Bloom,
    pub formats: &'a [&'static str],
    /// The material, paragraphs joined.
    pub passage: &'a str,
    /// "P1"…, in material order.
    pub paragraph_codes: &'a [String],
    pub count: usize,
    /// The sheet's learning objectives ([`objective_lines`]): no question may copy one so that it
    /// gives the answer away ([`copied_objective`], [`CHECK_NOT_AN_OBJECTIVE`]).
    pub objectives: &'a [String],
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanBloomItem {
    /// Format, prompt, options, answer and the verbatim evidence (if any). For a 差異化學習單
    /// question the answer is 進階版's (the full one).
    pub item: CleanSectionItem,
    /// 1-based paragraph numbers the question is about.
    pub paragraph_nos: Vec<usize>,
    pub hint: String,
    /// 差異化學習單: the three versions, in level order; empty otherwise.
    pub tiers: Vec<ItemTier>,
}

/// Linking words for one language function, cumulative per version (T5).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CleanLinking {
    pub function: String,
    pub basic: Vec<String>,
    /// 基礎版's words and the ones 一般版 adds.
    pub standard: Vec<String>,
    /// 一般版's words and the more formal ones 進階版 adds.
    pub advanced: Vec<String>,
}

impl CleanLinking {
    pub fn words(&self, level: Level) -> &[String] {
        match level {
            Level::Basic => &self.basic,
            Level::Standard => &self.standard,
            Level::Advanced => &self.advanced,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CleanBloomLevel {
    /// The one sentence of prompt version 1 (kept for a prompt edited back to it).
    pub instructions: String,
    /// The written steps, in the order students work (R5); empty when the model gave fewer than
    /// two usable ones (the program writes its own).
    pub steps: Vec<String>,
    /// The written steps that use a detail none of the level's questions has (#584): they stay,
    /// and the editor asks the teacher to confirm them. Each is one of `steps`.
    pub steps_review: Vec<String>,
    /// A worked or partly worked example on a question that is not on the sheet ("" for none).
    pub example: String,
    /// 差異化學習單 only.
    pub linking: Option<CleanLinking>,
    pub items: Vec<CleanBloomItem>,
}

pub(super) const BLOOM_CHECKS: [&str; 12] = [
    "labels_from_spec_sets",
    "items_wellformed",
    "organizer_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "evidence_verbatim",
    "item_count_within_plan",
    "has_items",
    "syllables_match_dictionary",
    "steps_written",
    CHECK_STEPS_MATCH,
    CHECK_STEPS_GROUNDED,
];

/// What a tiered level checks besides [`BLOOM_CHECKS`].
pub(super) const TIERED_EXTRA_CHECKS: [&str; 5] = [
    "support_forms_by_version",
    "support_wellformed",
    "no_answer_location",
    "answers_per_version",
    "linking_words_graded",
];

/// The parts of a question that every version shares, as the model wrote them.
pub(super) struct SharedRaw<'a> {
    pub(super) answer_format: &'a str,
    pub(super) prompt: &'a str,
    pub(super) options: &'a [String],
    pub(super) answer: &'a str,
    pub(super) evidence: &'a str,
    pub(super) paragraph_ids: &'a [String],
    pub(super) organizer: Option<&'a RawOrganizer>,
    pub(super) table: Option<&'a RawTable>,
    /// 差異化學習單: cells are pre-filled per version.
    pub(super) tiered: bool,
}

/// The checks of a question's shared part, the way a template block is checked (the level's
/// formats only, well-formed closed items, no answer in the stem, the dictionary's syllables),
/// plus: a fill-in item has a blank, and a remember / understand question quotes the text word
/// for word as its evidence (cut down to its longest verbatim piece of five words or more; with
/// none the question fails). Other levels need no evidence: one that is not verbatim is cleared.
/// Returns the cleaned item and its paragraph numbers, or `None` when it is dropped.
pub(super) fn shared_item(
    raw: SharedRaw<'_>,
    iname: &str,
    (ctx, copy): (&BloomCtx<'_>, &ObjectiveCopy<'_>),
    t: &mut Tally,
) -> Option<(CleanSectionItem, Vec<usize>)> {
    let format = raw.answer_format.trim().to_string();
    if !ctx.formats.contains(&format.as_str()) {
        t.fail(
            "labels_from_spec_sets",
            format!(
                "{iname} 的 answer_format「{}」不能用在這個層次；只能用：{}。",
                raw.answer_format,
                ctx.formats.join("、")
            ),
            "拿掉這一題",
        );
        return None;
    }
    let mut item = CleanSectionItem {
        answer_format: format,
        prompt: clean_prompt(raw.prompt),
        options: clean_all(raw.options),
        answer: clean(raw.answer),
        evidence: None,
        // The level is the call's, not the item's (see `CleanBloomItem`).
        bloom: None,
        organizer: None,
        table: None,
    };
    if item.answer_format == FMT_TRUE_FALSE && item.options.is_empty() {
        item.options = vec!["True".to_string(), "False".to_string()];
    }
    if !item_checks(&mut item, iname, t) {
        return None;
    }
    if !objective_check(
        (&item.answer_format, &item.prompt, &item.answer),
        iname,
        copy,
        t,
    ) {
        return None;
    }
    let mode = if ctx.bloom.needs_evidence() {
        Evidence::Required
    } else {
        Evidence::Optional
    };
    item.evidence = checked_evidence(raw.evidence, ctx.passage, iname, mode, t).ok()?;
    if syllables::mentions_syllables(&item.prompt)
        && !syllable_answer_from_dictionary(&mut item, iname, t)
    {
        return None;
    }
    item.organizer = organizer_of(
        &item.answer_format,
        raw.organizer,
        iname,
        (
            raw.tiered,
            false,
            ctx.formats.contains(&crate::worksheet::FMT_ORGANIZER),
        ),
        t,
    );
    item.table = table_of(
        &item.answer_format,
        raw.table,
        &item.prompt,
        iname,
        (false, ctx.formats.contains(&crate::worksheet::FMT_TABLE)),
        t,
    );
    let mut paragraph_nos: Vec<usize> = raw
        .paragraph_ids
        .iter()
        .filter_map(|code| ctx.paragraph_codes.iter().position(|c| c == code.trim()))
        .map(|i| i + 1)
        .collect();
    paragraph_nos.sort_unstable();
    paragraph_nos.dedup();
    Some((item, paragraph_nos))
}

/// Words in a step that name one answer format: a step that says 「write the short answer」
/// is only right on a block that has a 簡答題. Only wordings that mean that format and nothing
/// else are here (「circle」「blank」「match」 are also said of the text, of a sentence frame or
/// of a word, so they are not).
static FORMAT_WORDS: std::sync::LazyLock<Vec<(&'static str, regex::Regex)>> =
    std::sync::LazyLock::new(|| {
        [
            (FMT_SHORT, r"\bshort[- ]answers?\b"),
            (
                FMT_CHOICE,
                r"\bmultiple[- ]choice\b|\b(?:choose|circle|pick|mark|select) the (?:best|correct|right) (?:answer|option|choice|letter)s?\b",
            ),
            (FMT_TRUE_FALSE, r"\btrue or false\b|\btrue/false\b|\bT/F\b"),
            (FMT_TABLE, r"\b(?:complete|fill in|fill out) the (?:table|chart)\b"),
            (FMT_ORGANIZER, r"\bgraphic organi[sz]er\b"),
            (FMT_PARAGRAPH, r"\bwrite (?:a|one|your) (?:short )?paragraph\b"),
        ]
        .into_iter()
        .map(|(format, words)| {
            let re = regex::Regex::new(&format!("(?i){words}")).expect("valid regex");
            (format, re)
        })
        .collect()
    });

/// The answer formats a step names ([`FORMAT_WORDS`]), in that list's order.
pub fn formats_named(step: &str) -> Vec<&'static str> {
    FORMAT_WORDS
        .iter()
        .filter(|(_, re)| re.is_match(step))
        .map(|(format, _)| *format)
        .collect()
}

/// The written steps (R5): trimmed, empty ones, ones that give an answer away and ones that
/// name an answer format none of the questions has (「write the short answer」 over choice
/// questions, #534) dropped, and so are steps that ask for a comparison none of the kept
/// questions asks for (#584); at most five. Fewer than two usable steps is a failed check (the
/// program then writes its own). `formats` are the formats of the questions kept; `compares`
/// is whether any kept question asks for a comparison.
pub(super) fn clean_steps(
    raw: &[String],
    answers: &[&str],
    formats: &[&str],
    compares: bool,
    target: &[String],
    review: &mut Vec<String>,
    t: &mut Tally,
) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for s in raw {
        let s = clean(s);
        if s.is_empty() {
            continue;
        }
        if answers.iter().any(|a| contains_answer(&s, a)) {
            t.fixed(
                "steps_written",
                format!("步驟「{}」寫出了題目的答案。", clip_chars(&s, 80)),
                "拿掉這一步",
            );
            continue;
        }
        let missing: Vec<&str> = formats_named(&s)
            .into_iter()
            .filter(|f| !formats.contains(f))
            .collect();
        if !missing.is_empty() {
            let mut used: Vec<&str> = Vec::new();
            for f in formats {
                if !used.contains(f) {
                    used.push(f);
                }
            }
            t.fail(
                "steps_written",
                format!(
                    "步驟「{}」提到{}，但這一區的題目沒有這種題型（這一區是{}）；步驟要配合題目實際的作答方式。",
                    clip_chars(&s, 80),
                    missing.join("、"),
                    used.join("、")
                ),
                "拿掉這一步",
            );
            continue;
        }
        if !compares && super::asks_comparison(&s) {
            t.fail(
                CHECK_STEPS_MATCH,
                format!(
                    "步驟「{}」要學生比較，但這一區的題目沒有要求比較；請只重寫這一步，題目不要改。",
                    clip_chars(&s, 80)
                ),
                "拿掉這一步",
            );
            continue;
        }
        // A step may use only details its own questions have; one that cannot be tied to them
        // stays (it may be a paraphrase) but the teacher is asked to confirm it (#584).
        let off = super::ungrounded_words(&s, target);
        if !off.is_empty() {
            t.fail(
                CHECK_STEPS_GROUNDED,
                format!(
                    "步驟「{}」提到「{}」，但這一區的題目、答案和原文依據都沒有；步驟只能用這一區題目裡的細節。請只重寫這一步，題目不要改。",
                    clip_chars(&s, 80),
                    off.join("、")
                ),
                "",
            );
            review.push(s.clone());
        }
        steps.push(s);
    }
    steps.truncate(crate::worksheet::tiered::MAX_STEPS);
    review.retain(|r| steps.contains(r));
    if steps.len() < crate::worksheet::tiered::MIN_STEPS {
        t.fail(
            "steps_written",
            format!(
                "steps 要依學生實際作答的順序寫 {} 到 {} 個步驟（每個步驟一個陣列元素）。",
                crate::worksheet::tiered::MIN_STEPS,
                crate::worksheet::tiered::MAX_STEPS
            ),
            "",
        );
        review.clear();
        return Vec::new();
    }
    steps
}

/// The content words of what a level's kept questions say: prompt, answer, evidence and hint,
/// the details its steps may use (#584).
pub(super) fn level_target(items: &[CleanBloomItem]) -> Vec<String> {
    let texts: Vec<&str> = items
        .iter()
        .flat_map(|i| {
            [
                i.item.prompt.as_str(),
                i.item.answer.as_str(),
                i.item.evidence.as_deref().unwrap_or(""),
                i.hint.as_str(),
            ]
        })
        .collect();
    super::target_words(&texts)
}

/// The steps (of `steps`) that use a detail none of `questions` has (#584). `questions` are the
/// texts of the new questions: prompt, answer, evidence, hint.
pub fn steps_to_review(steps: &[String], questions: &[&str]) -> Vec<String> {
    let target = super::target_words(questions);
    steps
        .iter()
        .filter(|s| !super::ungrounded_words(s, &target).is_empty())
        .cloned()
        .collect()
}

/// The steps kept when the questions they were written for were replaced (#584): those that ask
/// for a comparison none of the new questions asks for go, and fewer than two left means none
/// (the program writes its own). `questions` are the (prompt, answer) of each new question.
pub fn steps_for_questions(steps: &[String], questions: &[(&str, &str)]) -> Vec<String> {
    if questions
        .iter()
        .any(|(p, a)| super::question_compares(p, a))
    {
        return steps.to_vec();
    }
    let kept: Vec<String> = steps
        .iter()
        .filter(|s| !super::asks_comparison(s))
        .cloned()
        .collect();
    if kept.len() < crate::worksheet::tiered::MIN_STEPS {
        return Vec::new();
    }
    kept
}

/// A worked example must not be one of the sheet's answers.
pub(super) fn clean_example(raw: &str, answers: &[&str], t: &mut Tally) -> String {
    let example = clean(raw);
    if !example.is_empty() && answers.iter().any(|a| contains_answer(&example, a)) {
        t.fixed(
            "steps_written",
            format!("example「{}」寫出了題目的答案。", clip_chars(&example, 80)),
            "拿掉範例",
        );
        return String::new();
    }
    example
}

/// Checks the questions of one level (閱讀理解題): every question's shared checks
/// ([`shared_item`]), its hint, the written steps and the example. More questions than asked
/// for are cut.
pub fn evaluate_bloom_level(raw: &RawBloomLevel, ctx: &BloomCtx<'_>) -> Eval<CleanBloomLevel> {
    let mut t = Tally::new(BLOOM_CHECKS);
    let copy = ObjectiveCopy::new(ctx.objectives, ctx.passage);
    let mut out = CleanBloomLevel {
        instructions: clean(&raw.instructions),
        ..CleanBloomLevel::default()
    };
    for (ii, it) in raw.items.iter().enumerate() {
        let iname = format!("第 {} 題", ii + 1);
        let shared = SharedRaw {
            answer_format: &it.answer_format,
            prompt: &it.prompt,
            options: &it.options,
            answer: &it.answer,
            evidence: &it.evidence,
            paragraph_ids: &it.paragraph_ids,
            organizer: it.organizer.as_ref(),
            table: it.table.as_ref(),
            tiered: false,
        };
        let Some((item, paragraph_nos)) = shared_item(shared, &iname, (ctx, &copy), &mut t) else {
            continue;
        };
        // A hint narrows the search without giving the answer away (issue #289).
        let mut hint: String = clean(&it.hint).chars().take(HINT_CHARS).collect();
        if let Some(why) = hint_gives_away(&hint, &item.answer).filter(|_| !hint.is_empty()) {
            t.fixed(
                "items_wellformed",
                format!("{iname} 的提示（「{}」）：{why}。", clip_chars(&hint, 80)),
                "拿掉這個提示",
            );
            hint.clear();
        }
        // A hint helps with this question only: it asks for a comparison only when the question
        // does (#584).
        if !hint.is_empty()
            && super::asks_comparison(&hint)
            && !super::question_compares(&item.prompt, &item.answer)
        {
            t.fail(
                CHECK_STEPS_MATCH,
                format!(
                    "{iname} 的提示（「{}」）要學生比較，但這一題沒有要求比較；請只重寫這個提示，題目不要改。",
                    clip_chars(&hint, 80)
                ),
                "拿掉這個提示",
            );
            hint.clear();
        }
        out.items.push(CleanBloomItem {
            item,
            paragraph_nos,
            hint,
            tiers: Vec::new(),
        });
    }
    cut_to_count(&mut out, ctx, &mut t);
    let answers: Vec<String> = out.items.iter().map(|i| i.item.answer.clone()).collect();
    let answers: Vec<&str> = answers.iter().map(String::as_str).collect();
    let formats: Vec<&str> = out
        .items
        .iter()
        .map(|i| i.item.answer_format.as_str())
        .collect();
    let compares = out
        .items
        .iter()
        .any(|i| super::question_compares(&i.item.prompt, &i.item.answer));
    // Version 1 wrote one sentence of instructions and no steps: that is not a failure.
    if !(raw.steps.is_empty() && !out.instructions.is_empty()) {
        let target = level_target(&out.items);
        let mut review = Vec::new();
        out.steps = clean_steps(
            &raw.steps,
            &answers,
            &formats,
            compares,
            &target,
            &mut review,
            &mut t,
        );
        out.steps_review = review;
    }
    out.example = clean_example(&raw.example, &answers, &mut t);
    if out.items.is_empty() {
        t.fail(
            "has_items",
            "沒有交出可以用的題目；至少要有 1 題。".to_string(),
            "",
        );
        return t.finish(None);
    }
    t.finish(Some(out))
}

pub(super) fn cut_to_count(out: &mut CleanBloomLevel, ctx: &BloomCtx<'_>, t: &mut Tally) {
    if out.items.len() > ctx.count {
        t.fixed(
            "item_count_within_plan",
            format!("交出 {} 題，這個層次要 {} 題。", out.items.len(), ctx.count),
            "只留前面幾題",
        );
        out.items.truncate(ctx.count);
    }
}

/// One question's level as the judge classified it.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    /// Index into the ids the judge was given.
    pub index: usize,
    pub bloom: Bloom,
    pub reason: String,
}

const BLOOM_CHECK_CHECKS: [&str; 2] = ["ids_valid", "every_item_judged"];

/// Checks the judge's output: every id it was given, once, with a level from the fixed set.
/// Unknown ids and levels are dropped, a repeated id keeps its first judgement; a question left
/// out is a failure (one repair call), after which it simply stays unjudged.
pub fn evaluate_bloom_check(raw: &RawBloomCheck, ids: &[String]) -> Eval<Vec<Judged>> {
    let mut t = Tally::new(BLOOM_CHECK_CHECKS);
    let mut out: Vec<Judged> = Vec::new();
    for j in &raw.items {
        let Some(index) = ids.iter().position(|id| id == j.id.trim()) else {
            t.fail(
                "ids_valid",
                format!("「{}」不是要判斷的題號。", clip_chars(&j.id, 20)),
                "拿掉這一筆",
            );
            continue;
        };
        let Some(bloom) = Bloom::parse(&j.bloom) else {
            t.fail(
                "ids_valid",
                format!(
                    "{} 的 bloom「{}」不是六個層次之一。",
                    ids[index],
                    clip_chars(&j.bloom, 20)
                ),
                "拿掉這一筆",
            );
            continue;
        };
        if out.iter().any(|o| o.index == index) {
            t.fixed(
                "ids_valid",
                format!("{} 判斷了兩次。", ids[index]),
                "只留第一次的判斷",
            );
            continue;
        }
        out.push(Judged {
            index,
            bloom,
            reason: clean(&j.reason).chars().take(REASON_CHARS).collect(),
        });
    }
    let missing: Vec<&str> = ids
        .iter()
        .enumerate()
        .filter(|(i, _)| !out.iter().any(|o| o.index == *i))
        .map(|(_, id)| id.as_str())
        .collect();
    if !missing.is_empty() {
        t.fail(
            "every_item_judged",
            format!(
                "這些題目沒有判斷：{}。每一題都要有一筆。",
                missing.join("、")
            ),
            "",
        );
    }
    out.sort_by_key(|j| j.index);
    if out.is_empty() {
        return t.finish(None);
    }
    t.finish(Some(out))
}
