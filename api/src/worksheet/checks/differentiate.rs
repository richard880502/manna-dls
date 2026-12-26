//! The checks of the 基礎版 and 進階版 of 「差異化學習單」 (`worksheet_differentiate`, #632). A
//! question is never dropped and never gets fewer versions: what fails falls back (to the
//! 一般版's wording, a generic share frame, the fixed steps) and is listed for the teacher.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::pattern_words::{is_everyday_word, is_fixed_word, word_spans, Slot};
use super::scaffolds::word_follows;
use super::{
    clean, contains_answer, content_words, has_blank_marker, hint_gives_away, in_text, Eval, Tally,
    BLANK_MARKER,
};
use crate::text::{clip_chars, contains_cjk, norm};
use crate::worksheet::assemble::{choice_of, without_option_label};
use crate::worksheet::differentiate::{
    fallback_tier, own_sentence_middle, Made, RawDifferentiated, RawQuestion, RawVersion,
    ANSWER_CHARS, MAX_START_LINES, MAX_STEPS, MIN_START_LINES, MIN_STEPS, OPTION_CHARS,
    OWN_SENTENCE_START, PROMPT_CHARS, SHARE_CHARS, START_CHARS, STEP_CHARS,
};
use crate::worksheet::sharing::middle_only;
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
    /// It asks for a sentence of the student's own: its share frames are fixed (#689).
    pub own_sentence: bool,
    /// The quoted words of a vocabulary question, which no share frame may say.
    pub targets: Vec<String>,
    /// On a step of a 句型學習單 where the students use its pattern: the pattern's fixed words.
    pub pattern: Option<Vec<Slot>>,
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

/// Whether a share frame has most of the answer's own words (those the question does not use), so
/// filling its blanks leaves almost nothing to think of.
fn writes_most_of_answer(text: &str, q: &DiffQuestion) -> bool {
    let asked = content_words(&q.prompt);
    let said = content_words(text);
    let new: HashSet<String> = content_words(&q.answer)
        .into_iter()
        .filter(|w| !in_text(w, &asked))
        .collect();
    let given = new.iter().filter(|w| in_text(w, &said)).count();
    new.len() >= 3 && given * 2 > new.len()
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

/// `text` with its glosses as a 基礎版 prints them, 「badges (徽章) are」, whatever brackets and
/// spaces the model wrote. A gloss right after a fixed word of the pattern would explain the
/// pattern, so it comes off.
fn spaced_glosses(text: &str, pattern: &[Slot]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for gloss in GLOSS.find_iter(text).filter(|m| contains_cjk(m.as_str())) {
        out.push_str(text[at..gloss.start()].trim_end());
        at = gloss.end();
        let explains = word_spans(&out).last().is_some_and(|(_, to, word)| {
            *to == out.len() && pattern.iter().flatten().any(|w| is_fixed_word(word, w))
        });
        if !explains {
            if !out.is_empty() {
                out.push(' ');
            }
            let inner = gloss.as_str().trim_matches(['(', ')', '（', '）']).trim();
            out.push_str(&format!("({inner})"));
        }
        if word_follows(&text[at..]) {
            out.push(' ');
        }
    }
    out.push_str(&text[at..]);
    out
}

/// What the model wrote for one version of `original`, cleaned, its glosses spaced. The brackets
/// of a question the teacher wrote in Chinese are no glosses.
fn written(raw: &str, original: &str, q: &DiffQuestion, level: Level) -> String {
    let text = clean(raw);
    if level == Level::Basic && !in_chinese(original) {
        spaced_glosses(&text, q.pattern.as_deref().unwrap_or_default())
    } else {
        text
    }
}

/// A wording may share this many more words in a row with the answer than the 一般版 does: two
/// come with any honest rewording (an article, a name written in full), three are a piece of the
/// answer's own sentence.
const LONGER_RUN: usize = 3;

/// The longest run of words both texts have.
fn longest_run<'a>(a: &'a [String], b: &[String]) -> &'a [String] {
    let mut best: &[String] = &[];
    for i in 0..a.len() {
        for j in 0..b.len() {
            let run = a[i..].iter().zip(&b[j..]);
            let n = run.take_while(|(x, y)| x == y).count();
            if n > best.len() {
                best = &a[i..i + n];
            }
        }
    }
    best
}

/// Why `text` brings the student closer to the answer than the 一般版's prompt does, where the
/// answer has to use the pattern (#689): it has a fixed word of the pattern that is the student's
/// to find, or a piece of the answer. An everyday word counts only next to the same word as in the
/// answer (「so heavy」, not 「so that they」).
fn closer_to_answer(text: &str, q: &DiffQuestion) -> Option<String> {
    let pattern = q.pattern.as_ref()?;
    let words = |t: &str| -> Vec<String> {
        let spans = word_spans(&GLOSS.replace_all(t, " "));
        spans.into_iter().map(|(_, _, w)| w).collect()
    };
    let (new, old, answer) = (words(text), words(&q.prompt), words(&q.answer));
    let beside = |list: &[String], i: usize| {
        [i.checked_sub(1), Some(i + 1)]
            .map(|at| list.get(at?).filter(|w| !is_everyday_word(w)).cloned())
    };
    for word in pattern.iter().flatten() {
        let is = |w: &String| is_fixed_word(w, word);
        if old.iter().any(is) {
            continue;
        }
        let used =
            |list: &[String]| -> Vec<usize> { (0..list.len()).filter(|i| is(&list[*i])).collect() };
        let as_in_answer = |i: usize, j: usize| {
            let (here, there) = (beside(&new, i), beside(&answer, j));
            here.iter().zip(&there).any(|(a, b)| a.is_some() && a == b)
        };
        let in_answer = used(&answer);
        let shown = used(&new).into_iter().any(|i| {
            in_answer
                .iter()
                .any(|j| !is_everyday_word(word) || as_in_answer(i, *j))
        });
        if shown {
            return Some(format!(
                "prompt 用了學生要自己寫出來的句型（原題沒有的「{word}」）；只換用字，不可以先寫出句型"
            ));
        }
    }
    let run = longest_run(&new, &answer);
    (run.len() >= longest_run(&old, &answer).len() + LONGER_RUN).then(|| {
        format!(
            "prompt 比原題更接近答案（「{}」和答案一樣）；只換用字，不可以把句子改成答案的樣子",
            run.join(" ")
        )
    })
}

/// This version's wording of the prompt: `Err` says what is wrong.
fn wording(raw: &str, q: &DiffQuestion, level: Level) -> Result<String, String> {
    let text = written(raw, &q.prompt, q, level);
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
    if let Some(why) = closer_to_answer(&text, q) {
        return Err(why);
    }
    Ok(text)
}

/// Choices without the letters the sheet prints before them (the model copies the 「(A)」 it is
/// shown).
fn unlettered<'a>(options: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    options
        .into_iter()
        .enumerate()
        .map(|(i, o)| without_option_label(&clean(o), i).to_string())
        .collect()
}

/// This version's wording of the choices, same count and order.
fn choices(raw: &[String], q: &DiffQuestion, level: Level) -> Result<Vec<String>, String> {
    let mut out = unlettered(raw);
    if out.len() != q.options.len() {
        return Err(format!("選項要有 {} 個，順序照原本的", q.options.len()));
    }
    for (o, original) in out.iter_mut().zip(&q.options) {
        *o = written(o, original, q, level);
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
    let text = middle_only(&written(raw, "", q, level));
    if !text.contains("___") || !has_blank_marker(&text) {
        return Err("share_middle 要有用 ___ 表示的空格".to_string());
    }
    if text.chars().count() > SHARE_CHARS || !english(&text, level) {
        return Err("share_middle 要是簡短的英文".to_string());
    }
    if says_answer(&text, q) {
        return Err("share_middle 寫出了答案".to_string());
    }
    let words = words_of(&text);
    if let Some(word) = q.targets.iter().find(|w| has_phrase(&words, &words_of(w))) {
        return Err(format!("share_middle 寫出了題目要學的「{word}」"));
    }
    if writes_most_of_answer(&text, q) {
        return Err("share_middle 寫出了大部分的答案，學生只要填空".to_string());
    }
    Ok(text)
}

/// A guiding question (基礎版's Start lines, the 一般版's suggestion).
fn start_line(raw: &str, q: &DiffQuestion, level: Level) -> Option<String> {
    let text = written(raw, "", q, level);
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
    let mut tier = fallback_tier(level, &q.answer, q.own_sentence);
    let Some(raw) = raw else {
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
            Ok(list) if list != unlettered(&q.options) => {
                // The answer follows the choice it copies.
                if let Some(at) = choice_of(&q.answer, &q.options) {
                    tier.answer = list[at].clone();
                }
                tier.options = list;
            }
            Ok(_) => {}
            Err(why) => fell(Fallback::Choices, CHOICES, why, "改用原本的選項", t),
        }
    }
    if level == Level::Basic {
        let mut lines: Vec<String> = raw
            .start
            .iter()
            .filter_map(|l| start_line(l, q, level))
            .take(MAX_START_LINES)
            .collect();
        if lines.len() < MIN_START_LINES {
            let why = format!(
                "start 要有 {MIN_START_LINES}–{MAX_START_LINES} 個引導問題，不可有空格、不可透露答案或指出答案位置"
            );
            if q.own_sentence {
                t.fail(START, format!("{name}：{why}。"), "改用固定的引導問題");
                lines = OWN_SENTENCE_START.map(str::to_string).to_vec();
            } else {
                fell(Fallback::Start, START, why, "只留合格的問題", t);
            }
        } else if lines.len() < raw.start.len() {
            t.fixed(
                START,
                format!("{name}有引導問題透露了答案或不合格式。"),
                "拿掉那一行",
            );
        }
        tier.start = lines;
    }
    if !q.own_sentence {
        match middle(&raw.share_middle, q, level) {
            Ok(text) => tier.share = text,
            Err(why) => fell(Fallback::Share, SHARE, why, "改用通用的句型", t),
        }
    }
    tier
}

/// A step that names how many questions there are: 「all three prompts」「the 5 questions」
/// 「both questions」. Groups: what leads in, the number, a word between, what is counted.
static COUNTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(all\s+(?:of\s+)?(?:(?:the|these|those)\s+)?|(?:the|these|those)\s+)?(both(?:\s+of)?(?:\s+(?:the|these|those))?|\d{{1,2}}|{})\s+([a-z-]+\s+)?(questions|items|prompts|problems|tasks|sentences|words|blanks)\b",
        NUMBER_WORDS.join("|")
    ))
    .expect("valid regex")
});
/// From two: one of something is how to work (「one sentence」), not how many there are.
const NUMBER_WORDS: [&str; 19] = [
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];
/// What stands before a number of questions that is not all of them, or before a number that
/// names a part: 「Choose two questions」「Ask your partner two questions」「the Part 2 questions」.
static NOT_ALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:choose|pick|select|any|first|last|next|other|part|paragraph|step|page|unit)\s+|ask\s+(?:[\w'’]+\s+){0,3})$",
    )
    .expect("valid regex")
});

/// A step without a number of questions that is not the block's `count` (#689): the model may
/// see only some of a block's questions. 「all three prompts」 becomes 「all the prompts」, which is
/// right for any number. Counts of other things (「two reasons」, 「2 minutes」) stay, and so does
/// how much to write (「Write two sentences」) or a pair to work on (「Combine the two sentences」).
fn without_wrong_count(step: &str, count: usize) -> String {
    COUNTED
        .replace_all(step, |c: &regex::Captures<'_>| {
            let part = |i: usize| c.get(i).map_or("", |m| m.as_str());
            let (lead, number) = (part(1).to_lowercase(), part(2).to_lowercase());
            let (between, noun) = (part(3), part(4));
            let both = number.starts_with("both");
            let n = NUMBER_WORDS
                .iter()
                .position(|w| *w == number)
                .map(|i| i + 2)
                .or_else(|| number.parse().ok())
                .unwrap_or(2);
            let all = both || lead.starts_with("all");
            let of_questions =
                !["sentences", "words", "blanks"].contains(&noun.to_lowercase().as_str());
            // 「the two sentences」 may be a pair in one question; 「all three sentences」 is not.
            let counts_them = of_questions || (!both && (all || (!lead.is_empty() && n > 2)));
            let part_of_them = ["more", "other", "extra", "first", "last", "different"]
                .contains(&between.trim().to_lowercase().as_str());
            let start = c.get(0).map_or(0, |m| m.start());
            if n == count
                || !counts_them
                || part_of_them
                || (!all && NOT_ALL.is_match(&step[..start]))
            {
                return c[0].to_string();
            }
            let text = match (of_questions && count == 1, all) {
                (true, _) => format!("the {between}{}", noun.trim_end_matches(['s', 'S'])),
                (false, true) => format!("all the {between}{noun}"),
                (false, false) => format!("the {between}{noun}"),
            };
            if c[0].starts_with(|x: char| x.is_ascii_uppercase()) {
                text[..1].to_uppercase() + &text[1..]
            } else {
                text
            }
        })
        .into_owned()
}

/// Checks one call's output against its questions (`numbers[i]` is question `i`'s number on the
/// sheet) and the blocks whose steps were asked for, each with how many questions it has.
pub fn evaluate_differentiate(
    raw: &RawDifferentiated,
    questions: &[DiffQuestion],
    numbers: &[usize],
    blocks: &[(String, usize)],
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
        if q.own_sentence && !q.has_frame {
            made.suggested_share = own_sentence_middle(Level::Standard).to_string();
        }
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
            if !q.has_frame && !q.own_sentence {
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
    for (block, count) in blocks {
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
            let right: Vec<String> = lines
                .iter()
                .map(|l| without_wrong_count(l, *count))
                .collect();
            for (wrong, _) in lines.iter().zip(&right).filter(|(a, b)| a != b) {
                t.fail(
                    STEPS,
                    format!(
                        "區塊 {block} 有 {count} 題，步驟「{wrong}」寫的數量不對；不要寫有幾題。"
                    ),
                    "拿掉步驟裡的數量",
                );
            }
            out.steps.insert(block.clone(), right);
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
    use crate::worksheet::differentiate::{fallback_middle, RawSteps, RawSuggestion};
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
        let eval = evaluate_differentiate(raw, &[q], &[3], &[("b1".to_string(), 8)]);
        let repair = eval.needs_repair();
        (eval.output.expect("usable"), repair)
    }

    #[test]
    fn good_versions_pass() {
        let (out, repair) = run(&raw(), question());
        assert!(!repair, "{:?}", out.fallbacks);
        let m = &out.made[0];
        assert_eq!(m.basic.prompt, "What did Wei-ting count (計算) in 2 days?");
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
        assert_eq!(out.made[0].basic.options, ["信任", "believe (相信)"]);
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

    /// A question where the student has to use `pattern`.
    fn practice(pattern: &str, prompt: &str, answer: &str) -> DiffQuestion {
        DiffQuestion {
            prompt: prompt.into(),
            answer: answer.into(),
            pattern: Some(super::super::pattern_words::fixed_words(pattern)),
            ..question()
        }
    }

    #[test]
    fn a_gloss_is_printed_with_a_space_on_both_sides() {
        let q = practice(
            "be identical to",
            "Join them: The two badges are the same.",
            "The first badge is identical to the second one.",
        );
        let basic = |raw: &str| written(raw, &q.prompt, &q, Level::Basic);
        for raw in [
            "The badges(徽章)are blue.",
            "The badges （徽章）are blue.",
            "The badges (徽章) are blue.",
        ] {
            assert_eq!(basic(raw), "The badges (徽章) are blue.");
        }
        assert_eq!(basic("Is it loud（吵的）?"), "Is it loud (吵的)?");
        assert_eq!(basic("（一）Read it."), "(一) Read it.");
        assert_eq!(basic("Read it (again)."), "Read it (again).");
        // It would explain the pattern itself.
        assert_eq!(
            basic("The badges(徽章)are identical（相同的）to ours."),
            "The badges (徽章) are identical to ours."
        );
        // On an ordinary worksheet the word is only a hard word.
        let ordinary = DiffQuestion {
            pattern: None,
            ..q.clone()
        };
        assert_eq!(
            written("identical（相同的）to", "", &ordinary, Level::Basic),
            "identical (相同的) to"
        );
        // The guiding questions and choices are spaced the same way.
        assert_eq!(
            start_line("Is the badge(徽章)new?", &q, Level::Basic).as_deref(),
            Some("Is the badge (徽章) new?")
        );
        // Brackets in a question the teacher wrote in Chinese are no glosses.
        assert_eq!(
            written(
                "翻成英文（一句）：下雨了。",
                "寫成英文：下雨了。",
                &q,
                Level::Basic
            ),
            "翻成英文（一句）：下雨了。"
        );
    }

    #[test]
    fn a_wording_closer_to_the_answer_is_not_used() {
        let team = practice(
            "more + noun + than",
            "Combine the sentences: The school debate team included more detail in its proposals. \
             The visiting team included less.",
            "The school debate team included more detail in its proposals than the visiting team \
             did.",
        );
        let box_ = practice(
            "so + adj. + that + S + V",
            "Join them: The box was very heavy. He could not lift it.",
            "The box was so heavy that he could not lift it.",
        );
        // No word of this one is fixed: only the run of words tells.
        let train = practice(
            "past perfect",
            "Write one sentence: First the train left. Then Mei got to the station.",
            "The train had already left when Mei got to the station.",
        );
        let closer = |q: &DiffQuestion, text: &str| closer_to_answer(text, q);
        for (q, bad) in [
            (
                &team,
                "Combine these: The school debate team's proposals contained more detail than the \
                 visiting team's proposals did.",
            ),
            (
                &box_,
                "Join them: The box was so heavy. He could not lift it.",
            ),
            (
                &box_,
                "Rewrite: The box was very heavy, and this meant that he could not lift it.",
            ),
            (
                &train,
                "Rewrite: The train had already left when Mei got to the station.",
            ),
        ] {
            assert!(closer(q, bad).is_some(), "{bad}");
        }
        for (q, fine) in [
            (
                &team,
                "Merge the statements: The school debate team provided more detail in its \
                 proposals. The visiting team provided less.",
            ),
            (
                &team,
                "Make one sentence. The school debate team put more detail (細節) in its proposals. \
                 The visiting team put in less.",
            ),
            (
                &box_,
                "Rewrite these so that they form one sentence: The box was extremely heavy. He \
                 could not lift it.",
            ),
            (
                &train,
                "Combine into one sentence: The train departed first. Mei got to the station later.",
            ),
        ] {
            assert_eq!(closer(q, fine), None, "{fine}");
        }
        // The answer may be close to the 一般版 already: only what comes on top counts.
        assert_eq!(closer(&team, &team.prompt), None);
        // Every other question is only held to asking the same thing.
        let other = DiffQuestion {
            pattern: None,
            ..team.clone()
        };
        assert_eq!(closer(&other, &team.answer), None);

        // Asked for again, then the 一般版's wording.
        let mut r = raw();
        r.items[0].basic.prompt = team.prompt.clone();
        r.items[0].advanced.prompt = format!("Consider: {}", team.answer);
        let (out, repair) = run(&r, team);
        assert!(repair);
        assert_eq!(out.made[0].advanced.prompt, "");
        assert_eq!(kinds(&out), [(Level::Advanced, Fallback::Wording)]);
    }

    #[test]
    fn letters_the_model_copied_are_not_part_of_the_choices() {
        let q = DiffQuestion {
            format: FMT_CHOICE.into(),
            options: vec![
                "pay for".into(),
                "(B) look after".into(),
                "(A) and (B)".into(),
            ],
            answer: "(B) look after".into(),
            ..question()
        };
        let mut r = raw();
        r.items[0].basic.options = vec![
            "(A) pay for".into(),
            "(B) take care of".into(),
            "(A) and (B)".into(),
        ];
        // Only the letters were added: these are the 一般版's own choices.
        r.items[0].advanced.options = vec![
            "(A) pay for".into(),
            "B. look after".into(),
            "(C) (A) and (B)".into(),
        ];
        let (out, repair) = run(&r, q);
        assert!(!repair, "{:?}", out.fallbacks);
        let m = &out.made[0];
        assert_eq!(m.basic.options, ["pay for", "take care of", "(A) and (B)"]);
        assert_eq!(m.basic.answer, "take care of");
        assert!(m.advanced.options.is_empty());
    }

    fn own_sentence() -> DiffQuestion {
        DiffQuestion {
            prompt: "\"eventual\": write a sentence about a plan.".into(),
            answer: "The eventual cost of the plan was high.".into(),
            own_sentence: true,
            ..question()
        }
    }

    #[test]
    fn a_question_for_an_own_sentence_never_gets_a_frame_that_writes_it() {
        let mut r = raw();
        let i = &mut r.items[0];
        i.basic.prompt = "\"eventual\": write about a plan.".into();
        i.basic.start = vec!["Who made the plan?".into(), "How did you feel?".into()];
        i.basic.share_middle = "The eventual cost of ___ was higher than planned.".into();
        i.advanced.prompt = "\"eventual\": compose a sentence about a plan.".into();
        i.advanced.share_middle = String::new();
        i.standard.share_middle = "The eventual cost was ___.".into();
        let (out, repair) = run(&r, own_sentence());
        assert!(!repair, "{:?}", out.fallbacks);
        let m = &out.made[0];
        assert_eq!(m.basic.share, own_sentence_middle(Level::Basic));
        assert_eq!(m.advanced.share, own_sentence_middle(Level::Advanced));
        assert_eq!(m.suggested_share, own_sentence_middle(Level::Standard));
        assert_eq!(m.basic.start, ["Who made the plan?", "How did you feel?"]);

        // Guiding questions that fail: asked for again, then the fixed ones, with no notice.
        r.items[0].basic.start = vec!["Say ___.".into()];
        let (out, repair) = run(&r, own_sentence());
        assert!(repair);
        assert_eq!(out.made[0].basic.start, OWN_SENTENCE_START);
        assert!(out.fallbacks.is_empty(), "{:?}", out.fallbacks);

        // Not answered at all: the same fixed parts.
        r.items[0].id = "q9".into();
        let eval = evaluate_differentiate(&r, &[own_sentence()], &[3], &[]);
        assert!(eval.output.is_none());
        let tier = fallback_tier(Level::Basic, "", true);
        assert_eq!(tier.start, OWN_SENTENCE_START);
        assert_eq!(tier.share, own_sentence_middle(Level::Basic));
    }

    #[test]
    fn a_frame_may_not_say_the_word_or_most_of_the_answer() {
        let word = DiffQuestion {
            prompt: "What does \"eventual\" mean here?".into(),
            answer: "happening at the end".into(),
            targets: vec!["eventual".into()],
            ..question()
        };
        let long = DiffQuestion {
            prompt: "What happened to the bridge?".into(),
            answer: "The eventual cost of the bridge was much higher than planned.".into(),
            ..question()
        };
        let library = DiffQuestion {
            prompt: "Your school library is too loud. What can you count? How can the numbers \
                     help?"
                .into(),
            answer: "We could count how many students talk. The numbers would show the noise is \
                     highest at noon. As a result, we could open a quiet room."
                .into(),
            ..question()
        };
        let ok = |frame: &str, q: &DiffQuestion| middle(frame, q, Level::Basic).is_ok();
        assert!(!ok("The word eventual means ___.", &word));
        assert!(ok("I think it means ___ because ___.", &word));
        assert!(!ok(
            "The eventual cost of ___ was higher than planned.",
            &long
        ));
        assert!(ok("The bridge ___ because ___.", &long));
        // The three frames of the prompt's example.
        for frame in [
            "We could count ___. The numbers would show ___. As a result, we could ___.",
            "We could count ___ because ___, so the school could ___.",
            "If we collected data on ___, the evidence would show that ___. As a result, the \
             school could ___.",
        ] {
            assert!(ok(frame, &library), "{frame}");
        }
    }

    #[test]
    fn a_step_never_names_a_wrong_number_of_questions() {
        for (step, count, want) in [
            ("Read all three prompts.", 8, "Read all the prompts."),
            ("Answer the 5 questions.", 8, "Answer the questions."),
            ("Answer both questions.", 8, "Answer all the questions."),
            (
                "Both of the questions need a reason.",
                3,
                "All the questions need a reason.",
            ),
            ("Complete 3 items.", 8, "Complete the items."),
            (
                "Check all five writing prompts.",
                8,
                "Check all the writing prompts.",
            ),
            ("Read the five words.", 8, "Read the words."),
            ("Answer all three questions.", 1, "Answer the question."),
            ("Fill in all 3 blanks.", 1, "Fill in all the blanks."),
        ] {
            assert_eq!(without_wrong_count(step, count), want, "{step}");
        }
        for fine in [
            "Read all eight prompts.",
            "Answer the 8 questions.",
            "Give two reasons for each question.",
            "Talk for 2 minutes about the questions.",
            "Write two sentences for each question.",
            "Write one sentence for each word.",
            "Combine the two sentences.",
            "Read both sentences aloud.",
            "Choose two questions to share.",
            "Ask your partner two questions.",
            "Answer the first two questions alone.",
            "Answer the Part 2 questions.",
        ] {
            assert_eq!(without_wrong_count(fine, 8), fine);
        }
        let mut r = raw();
        r.steps[0].lines[0] = "Read all three prompts.".into();
        let (out, repair) = run(&r, question());
        assert!(repair);
        assert_eq!(out.steps["b1"][0], "Read all the prompts.");
        assert!(out.fixed_steps.is_empty());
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
            &[("b1".to_string(), 2)],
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
