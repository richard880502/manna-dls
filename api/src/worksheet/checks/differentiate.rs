//! The checks of the 基礎版 and 進階版 of 「差異化學習單」 (`worksheet_differentiate`, #632). A
//! question is never dropped and never gets fewer versions: what fails falls back (to the
//! 一般版's wording, a generic share frame, the fixed steps) and is listed for the teacher.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::{clean, contains_answer, has_blank_marker, hint_gives_away, Eval, Tally, BLANK_MARKER};
use crate::text::{clip_chars, contains_cjk, norm};
use crate::worksheet::differentiate::{
    fallback_middle, middle_only, Made, RawDifferentiated, RawQuestion, RawVersion, ANSWER_CHARS,
    MAX_START_LINES, MAX_STEPS, MIN_START_LINES, MIN_STEPS, OPTION_CHARS, PROMPT_CHARS,
    SHARE_CHARS, START_CHARS, STEP_CHARS,
};
use crate::worksheet::tiered::points_to_answer_location;
use crate::worksheet::{ItemTier, Level, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_TRUE_FALSE};

const IDS: &str = "differentiate_ids";
const WORDING: &str = "differentiate_wording";
const CHOICES: &str = "differentiate_choices";
const START: &str = "differentiate_start";
const SHARE: &str = "differentiate_share";
const STEPS: &str = "differentiate_steps";
const SUGGESTIONS: &str = "differentiate_suggestions";

/// One question of the 一般版 as the checks need it.
#[derive(Debug, Clone, Default)]
pub struct DiffQuestion {
    pub id: String,
    pub block: String,
    pub format: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
    pub has_hint: bool,
    pub has_frame: bool,
}

/// What did not pass after the checks, for the teacher's notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// The question was not answered at all.
    Missing,
    Wording,
    Choices,
    Start,
    Share,
}

#[derive(Debug, Clone, Default)]
pub struct Differentiated {
    pub made: Vec<Made>,
    /// block id → the written steps that passed.
    pub steps: HashMap<String, Vec<String>>,
    pub fallbacks: Vec<(String, Level, Fallback)>,
    /// Blocks whose steps are the fixed ones.
    pub fixed_steps: Vec<String>,
}

/// Chinese in brackets, which only the 基礎版 may use to gloss a hard word.
static GLOSS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"（[^（）]*）|\([^()]*[\p{Han}][^()]*\)").expect("valid regex"));

fn english(text: &str, level: Level) -> bool {
    let text = if level == Level::Basic {
        GLOSS.replace_all(text, "")
    } else {
        text.into()
    };
    !contains_cjk(&text) && text.chars().any(|c| c.is_ascii_alphabetic())
}

/// Whether the teacher wrote this in Chinese (a sentence to translate, a task explained in
/// Chinese), not only a gloss in brackets. In English such a question would give itself away.
fn in_chinese(original: &str) -> bool {
    contains_cjk(&GLOSS.replace_all(original, ""))
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:[.,:]\d+)*").expect("valid regex"));
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z][A-Za-z-]*(?:['’][A-Za-z]+)?").expect("valid regex"));

/// The numbers and names of a question, which every version keeps: digits, and capitalised
/// words that do not start a sentence.
fn facts(prompt: &str) -> Vec<String> {
    let mut out: Vec<String> = NUMBER
        .find_iter(prompt)
        .map(|m| m.as_str().to_string())
        .collect();
    for m in TOKEN.find_iter(prompt) {
        let before = prompt[..m.start()].trim_end();
        let starts = before.is_empty()
            || before.ends_with(['.', '!', '?', ':', '"', '“', '(', '（', '/', '|', ';', '：']);
        let word = m.as_str().split(['\'', '’']).next().unwrap_or_default();
        if !starts
            && word.len() > 1
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && !["True", "False"].contains(&word)
        {
            out.push(word.to_string());
        }
    }
    out
}

fn words_of(text: &str) -> Vec<String> {
    norm(text)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_phrase(text: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && text.windows(phrase.len()).any(|w| w == phrase)
}

/// Whether a share frame says the answer: a long one word for word, a short one as a phrase
/// the question itself does not use.
fn says_answer(text: &str, q: &DiffQuestion) -> bool {
    if contains_answer(text, &q.answer) {
        return true;
    }
    let answer = words_of(&q.answer);
    answer.len() < 4
        && answer.join(" ").len() >= 4
        && !["true", "false"].contains(&answer.join(" ").as_str())
        && !has_phrase(&words_of(&q.prompt), &answer)
        && has_phrase(&words_of(text), &answer)
}

/// Whether a guiding question gives the answer away or says where it is. Words the question
/// already uses give nothing away.
fn gives_away(line: &str, q: &DiffQuestion) -> bool {
    let asked: HashSet<String> = words_of(&q.prompt).into_iter().collect();
    let answer = words_of(&q.answer);
    let answer = if answer.len() < 4 {
        answer
            .into_iter()
            .filter(|w| !asked.contains(w))
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        q.answer.clone()
    };
    contains_answer(line, &q.answer)
        || hint_gives_away(line, &answer).is_some()
        || points_to_answer_location(line)
}

/// This version's wording of the prompt: `Err` says what is wrong.
fn wording(raw: &str, q: &DiffQuestion, level: Level) -> Result<String, String> {
    let text = clean(raw);
    if text.is_empty() {
        return Err("prompt 是空的".to_string());
    }
    if text.chars().count() > PROMPT_CHARS {
        return Err(format!("prompt 超過 {PROMPT_CHARS} 字"));
    }
    if in_chinese(&q.prompt) {
        if !contains_cjk(&text) {
            return Err("這一題老師用中文寫，prompt 也要用中文".to_string());
        }
    } else if !english(&text, level) {
        return Err("prompt 要用英文（只有基礎版可以在括號裡附中文）".to_string());
    }
    let numbers: HashSet<&str> = NUMBER.find_iter(&text).map(|m| m.as_str()).collect();
    let words = words_of(&text);
    let missing: Vec<String> = facts(&q.prompt)
        .into_iter()
        .filter(|f| !numbers.contains(f.as_str()) && !has_phrase(&words, &words_of(f)))
        .collect();
    if !missing.is_empty() {
        return Err(format!("少了原題裡的 {}", missing.join("、")));
    }
    let blanks = |s: &str| BLANK_MARKER.find_iter(s).count();
    let (had, has) = (blanks(&q.prompt), blanks(&text));
    if q.format == FMT_BLANK && had != has {
        return Err(format!("填空題要保留 {had} 個空格"));
    }
    if has > had {
        return Err("不可以新增空格".to_string());
    }
    Ok(text)
}

/// This version's wording of the choices, same count and order.
fn choices(raw: &[String], q: &DiffQuestion, level: Level) -> Result<Vec<String>, String> {
    let out: Vec<String> = raw.iter().map(|o| clean(o)).collect();
    if out.len() != q.options.len() {
        return Err(format!("選項要有 {} 個，順序照原本的", q.options.len()));
    }
    let mut seen = HashSet::new();
    for (o, original) in out.iter().zip(&q.options) {
        if o.is_empty() || o.chars().count() > OPTION_CHARS {
            return Err("選項不可以空白或太長".to_string());
        }
        if in_chinese(original) {
            if !contains_cjk(o) {
                return Err("老師用中文寫的選項，這裡也要用中文".to_string());
            }
        } else if contains_cjk(o) && !english(o, level) {
            return Err("選項不可以夾中文".to_string());
        }
        if !seen.insert(norm(o).to_lowercase()) {
            return Err("選項不可以重複".to_string());
        }
    }
    Ok(out)
}

/// The middle of a share frame.
fn middle(raw: &str, q: &DiffQuestion, level: Level) -> Result<String, String> {
    let text = middle_only(&clean(raw));
    if !text.contains("___") || !has_blank_marker(&text) {
        return Err("share_middle 要有用 ___ 表示的空格".to_string());
    }
    if text.chars().count() > SHARE_CHARS || !english(&text, level) {
        return Err("share_middle 要是簡短的英文".to_string());
    }
    if says_answer(&text, q) {
        return Err("share_middle 寫出了答案".to_string());
    }
    Ok(text)
}

/// A guiding question (基礎版's Start lines, the 一般版's suggestion).
fn start_line(raw: &str, q: &DiffQuestion, level: Level) -> Option<String> {
    let text = clean(raw);
    (!text.is_empty()
        && text.chars().count() <= START_CHARS
        && english(&text, level)
        && !has_blank_marker(&text)
        && !gives_away(&text, q))
    .then_some(text)
}

fn version(
    raw: Option<&RawVersion>,
    q: &DiffQuestion,
    level: Level,
    no: usize,
    out: &mut Vec<(String, Level, Fallback)>,
    t: &mut Tally,
) -> ItemTier {
    let name = format!("第 {no} 題的{}", level.label());
    let mut fell = |kind: Fallback, check, why: String, repair: &str, t: &mut Tally| {
        t.fail(check, format!("{name}：{why}。"), repair);
        out.push((q.id.clone(), level, kind));
    };
    let mut tier = ItemTier {
        level,
        answer: q.answer.clone(),
        ..ItemTier::default()
    };
    let Some(raw) = raw else {
        tier.share = fallback_middle(level).to_string();
        return tier;
    };
    let closed = [FMT_CHOICE, FMT_TRUE_FALSE, FMT_MATCHING, FMT_BLANK].contains(&q.format.as_str());
    let answer = clean(&raw.answer);
    if !closed && !answer.is_empty() {
        tier.answer = clip_chars(&answer, ANSWER_CHARS);
    }
    match wording(&raw.prompt, q, level) {
        Ok(text) if text != q.prompt.trim() => tier.prompt = text,
        Ok(_) => {}
        Err(why) => fell(Fallback::Wording, WORDING, why, "改用原題的字", t),
    }
    if q.format == FMT_CHOICE && !q.options.is_empty() {
        match choices(&raw.options, q, level) {
            Ok(list) if list != q.options => {
                // The answer follows the choice it copies.
                let at = q
                    .options
                    .iter()
                    .position(|o| norm(o).eq_ignore_ascii_case(&norm(&q.answer)));
                if let Some(at) = at {
                    tier.answer = list[at].clone();
                }
                tier.options = list;
            }
            Ok(_) => {}
            Err(why) => fell(Fallback::Choices, CHOICES, why, "改用原本的選項", t),
        }
    }
    if level == Level::Basic {
        let lines: Vec<String> = raw
            .start
            .iter()
            .filter_map(|l| start_line(l, q, level))
            .take(MAX_START_LINES)
            .collect();
        if lines.len() < MIN_START_LINES {
            fell(
                Fallback::Start,
                START,
                format!(
                    "start 要有 {MIN_START_LINES}–{MAX_START_LINES} 個引導問題，不可有空格、不可透露答案或指出答案位置"
                ),
                "只留合格的問題",
                t,
            );
        } else if lines.len() < raw.start.len() {
            t.fixed(
                START,
                format!("{name}有引導問題透露了答案或不合格式。"),
                "拿掉那一行",
            );
        }
        tier.start = lines;
    }
    tier.share = match middle(&raw.share_middle, q, level) {
        Ok(text) => text,
        Err(why) => {
            fell(Fallback::Share, SHARE, why, "改用通用的句型", t);
            fallback_middle(level).to_string()
        }
    };
    tier
}

/// Checks one call's output against its questions (`numbers[i]` is question `i`'s number on the
/// sheet) and the blocks whose steps were asked for.
pub fn evaluate_differentiate(
    raw: &RawDifferentiated,
    questions: &[DiffQuestion],
    numbers: &[usize],
    blocks: &[String],
) -> Eval<Differentiated> {
    let mut t = Tally::new([IDS, WORDING, CHOICES, START, SHARE, STEPS, SUGGESTIONS]);
    let mut by_id: HashMap<&str, &RawQuestion> = HashMap::new();
    for item in &raw.items {
        by_id.entry(item.id.as_str()).or_insert(item);
    }
    let mut out = Differentiated::default();
    let mut matched = 0;
    for (q, no) in questions.iter().zip(numbers) {
        let found = by_id.get(q.id.as_str()).copied();
        if found.is_none() {
            t.fail(
                IDS,
                format!("第 {no} 題（id {}）沒有寫；每一題都要寫。", q.id),
                "先照一般版",
            );
            out.fallbacks
                .push((q.id.clone(), Level::Basic, Fallback::Missing));
        } else {
            matched += 1;
        }
        let basic = version(
            found.map(|i| &i.basic),
            q,
            Level::Basic,
            *no,
            &mut out.fallbacks,
            &mut t,
        );
        let advanced = version(
            found.map(|i| &i.advanced),
            q,
            Level::Advanced,
            *no,
            &mut out.fallbacks,
            &mut t,
        );
        let mut made = Made {
            id: q.id.clone(),
            basic,
            advanced,
            suggested_start: String::new(),
            suggested_share: String::new(),
        };
        if let Some(item) = found {
            if !q.has_hint {
                match start_line(&item.standard.start, q, Level::Standard) {
                    Some(line) => made.suggested_start = line,
                    None => t.fixed(
                        SUGGESTIONS,
                        format!("第 {no} 題建議的提示不合格。"),
                        "不給建議",
                    ),
                }
            }
            if !q.has_frame {
                match middle(&item.standard.share_middle, q, Level::Standard) {
                    Ok(text) => made.suggested_share = text,
                    Err(why) => t.fixed(
                        SUGGESTIONS,
                        format!("第 {no} 題建議的分享句型不合格（{why}）。"),
                        "不給建議",
                    ),
                }
            }
        }
        out.made.push(made);
    }
    for block in blocks {
        let lines: Vec<String> = raw
            .steps
            .iter()
            .find(|s| &s.block == block)
            .map(|s| {
                s.lines
                    .iter()
                    .map(|l| clean(l))
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let fine = (MIN_STEPS..=MAX_STEPS).contains(&lines.len())
            && lines.iter().all(|l| {
                !l.contains(['?', '？'])
                    && l.chars().count() <= STEP_CHARS
                    && english(l, Level::Standard)
            });
        if fine {
            out.steps.insert(block.clone(), lines);
        } else {
            t.fail(
                STEPS,
                format!("區塊 {block} 的 steps 要有 {MIN_STEPS}–{MAX_STEPS} 行英文操作步驟，不可以是問句，每行最多 {STEP_CHARS} 字。"),
                "改用固定的步驟",
            );
            out.fixed_steps.push(block.clone());
        }
    }
    t.finish((matched > 0).then_some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::differentiate::{RawSteps, RawSuggestion};
    use crate::worksheet::FMT_SHORT;

    fn question() -> DiffQuestion {
        DiffQuestion {
            id: "q1".into(),
            block: "b1".into(),
            format: FMT_SHORT.into(),
            prompt: "What did Wei-ting count in 2 days?".into(),
            answer: "umbrellas".into(),
            ..DiffQuestion::default()
        }
    }

    fn good(prompt: &str, start: &[&str]) -> RawVersion {
        RawVersion {
            prompt: prompt.into(),
            options: Vec::new(),
            start: start.iter().map(|s| s.to_string()).collect(),
            share_middle: "We think ___ because ___.".into(),
            answer: "She counted them.".into(),
        }
    }

    fn raw() -> RawDifferentiated {
        RawDifferentiated {
            items: vec![RawQuestion {
                id: "q1".into(),
                basic: good(
                    "What did Wei-ting count（計算） in 2 days?",
                    &["Who is counting?", "Why do people count things?"],
                ),
                advanced: good("Identify what Wei-ting counted over 2 days.", &[]),
                standard: RawSuggestion {
                    start: "Think about her notebook.".into(),
                    share_middle: "She counted ___ because ___.".into(),
                },
            }],
            steps: vec![RawSteps {
                block: "b1".into(),
                lines: vec!["Read.".into(), "Write.".into(), "Share.".into()],
            }],
        }
    }

    fn run(raw: &RawDifferentiated, q: DiffQuestion) -> (Differentiated, bool) {
        let eval = evaluate_differentiate(raw, &[q], &[3], &["b1".to_string()]);
        let repair = eval.needs_repair();
        (eval.output.expect("usable"), repair)
    }

    #[test]
    fn good_versions_pass() {
        let (out, repair) = run(&raw(), question());
        assert!(!repair, "{:?}", out.fallbacks);
        let m = &out.made[0];
        assert_eq!(m.basic.prompt, "What did Wei-ting count（計算） in 2 days?");
        assert_eq!(m.basic.start.len(), 2);
        assert!(m.advanced.start.is_empty());
        assert_eq!(m.basic.answer, "She counted them.");
        assert_eq!(m.suggested_start, "Think about her notebook.");
        assert_eq!(out.steps["b1"].len(), 3);
    }

    fn kinds(out: &Differentiated) -> Vec<(Level, Fallback)> {
        out.fallbacks.iter().map(|(_, l, k)| (*l, *k)).collect()
    }

    #[test]
    fn a_wording_that_changes_the_question_is_not_used() {
        for bad in [
            "",
            "What did she count in 2 days?",
            "What did Wei-ting count in two days?",
            "What did Wei-ting count in 2 days? ___",
            "Wei-ting 在 2 天算了什麼？",
        ] {
            let mut r = raw();
            r.items[0].advanced.prompt = bad.into();
            let (out, repair) = run(&r, question());
            assert!(repair, "{bad}");
            assert_eq!(out.made[0].advanced.prompt, "", "{bad}");
            assert_eq!(kinds(&out), [(Level::Advanced, Fallback::Wording)], "{bad}");
        }
        // A fill-in keeps its blanks.
        let q = DiffQuestion {
            format: FMT_BLANK.into(),
            prompt: "Wei-ting counted ___ .".into(),
            ..question()
        };
        let mut r = raw();
        r.items[0].basic.prompt = "Wei-ting counted things.".into();
        r.items[0].advanced.prompt = "Wei-ting tallied ___ .".into();
        let (out, _) = run(&r, q);
        assert_eq!(out.made[0].basic.prompt, "");
        assert_eq!(out.made[0].advanced.prompt, "Wei-ting tallied ___ .");
        assert_eq!(
            out.made[0].basic.answer, "umbrellas",
            "a closed answer is copied"
        );
    }

    #[test]
    fn a_question_the_teacher_wrote_in_chinese_stays_in_chinese() {
        let q = DiffQuestion {
            format: FMT_CHOICE.into(),
            prompt: "把這句翻成英文：林太太相信大家。".into(),
            options: vec!["相信".into(), "trust（相信）".into()],
            ..question()
        };
        let mut r = raw();
        r.items[0].basic.prompt = "用英文寫出這一句：林太太相信大家。".into();
        r.items[0].basic.options = vec!["信任".into(), "believe（相信）".into()];
        // In English the answer would be on the sheet.
        r.items[0].advanced.prompt = "Translate: Mrs. Lin trusts everyone.".into();
        r.items[0].advanced.options = vec!["trust".into(), "believe".into()];
        let (out, repair) = run(&r, q);
        assert!(repair);
        assert_eq!(
            out.made[0].basic.prompt,
            "用英文寫出這一句：林太太相信大家。"
        );
        assert_eq!(out.made[0].basic.options, ["信任", "believe（相信）"]);
        assert_eq!(
            kinds(&out),
            [
                (Level::Advanced, Fallback::Wording),
                (Level::Advanced, Fallback::Choices)
            ]
        );
        // A gloss in brackets does not make a question Chinese.
        assert!(!in_chinese("Why is it loud（吵的）?"));
    }

    #[test]
    fn choices_keep_their_count_and_the_answer_follows_its_choice() {
        let q = DiffQuestion {
            format: FMT_CHOICE.into(),
            options: vec!["umbrellas".into(), "bikes".into()],
            ..question()
        };
        let mut r = raw();
        r.items[0].basic.options = vec!["rain umbrellas".into(), "bikes".into()];
        r.items[0].advanced.options = vec!["parasols".into()];
        let (out, repair) = run(&r, q);
        assert!(repair);
        assert_eq!(out.made[0].basic.options, ["rain umbrellas", "bikes"]);
        assert_eq!(out.made[0].basic.answer, "rain umbrellas");
        assert!(out.made[0].advanced.options.is_empty());
        assert_eq!(out.made[0].advanced.answer, "umbrellas");
        assert_eq!(kinds(&out), [(Level::Advanced, Fallback::Choices)]);
    }

    #[test]
    fn guiding_questions_that_give_the_answer_are_removed() {
        let mut r = raw();
        r.items[0].basic.start = vec![
            "Were they umbrellas?".into(),
            "Look at paragraph 2.".into(),
            "Fill in ___.".into(),
            "Who is counting?".into(),
        ];
        let (out, repair) = run(&r, question());
        assert!(repair);
        assert_eq!(out.made[0].basic.start, ["Who is counting?"]);
        assert_eq!(kinds(&out), [(Level::Basic, Fallback::Start)]);
    }

    #[test]
    fn a_bad_share_frame_becomes_the_generic_one() {
        for bad in ["No blank here.", "I saw umbrellas and ___.", "我認為 ___。"] {
            let mut r = raw();
            r.items[0].basic.share_middle = bad.into();
            let (out, repair) = run(&r, question());
            assert!(repair, "{bad}");
            assert_eq!(
                out.made[0].basic.share,
                fallback_middle(Level::Basic),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_missing_question_keeps_both_versions_and_bad_steps_are_fixed() {
        let mut r = raw();
        r.items.push(RawQuestion {
            id: "q2".into(),
            ..r.items[0].clone()
        });
        r.items.remove(0);
        r.steps[0].lines = vec!["What is it?".into()];
        let eval = evaluate_differentiate(
            &r,
            &[
                question(),
                DiffQuestion {
                    id: "q2".into(),
                    ..question()
                },
            ],
            &[1, 2],
            &["b1".to_string()],
        );
        assert!(eval.needs_repair());
        let out = eval.output.unwrap();
        assert_eq!(out.made.len(), 2);
        assert_eq!(out.made[0].basic.share, fallback_middle(Level::Basic));
        assert_eq!(out.made[0].advanced.share, fallback_middle(Level::Advanced));
        assert_eq!(out.made[0].basic.answer, "umbrellas");
        assert_eq!(kinds(&out), [(Level::Basic, Fallback::Missing)]);
        assert_eq!(out.fixed_steps, ["b1"]);
        assert!(out.steps.is_empty());
    }
}
