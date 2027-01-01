//! 句型學習單 (#642): what the one call writes, and the rules the code holds it to. What fails
//! is left out (a guiding question is replaced by a fixed one); where each sentence came from
//! is decided here by comparing texts, never by the model.

use serde::Deserialize;
use serde_json::{json, Value};

use super::pattern_leak::LeakRule;
use super::pattern_rule::as_sentence;
use super::pattern_words::{self, Slot};
use super::sheet_text::{english, same_sentence, tokens};
use super::Eval;
use crate::ai::schema::{obj, s_max, strings_max};
use crate::cefr::{self, Cefr};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::{
    ExampleKind, ExampleSource, PatternApproach, PatternAsk, PatternExample, RealExample,
};

const ABOUT_CONTRAST: &str = "What is missing in the last sentence?";

/// The guiding questions used when the model's give the rule away or are missing.
pub const FIXED_QUESTIONS: [&str; 4] = [
    "Which words do you see in every sentence?",
    "What do these words tell us?",
    ABOUT_CONTRAST,
    "Where do these words go in the sentence?",
];

/// Sentences the sheet shows: fewer than this is told to the teacher, the list is filled up to
/// `FILL` with new ones and never has more than `MOST`.
pub const FEWEST_EXAMPLES: usize = 4;
const FILL: usize = 5;
const MOST_EXAMPLES: usize = 6;

const SENTENCE_WORDS: usize = 40;
const QUESTION_WORDS: usize = 30;
const ANSWER_WORDS: usize = 40;
const CCQ_WORDS: usize = 12;
const TASK_WORDS: usize = 60;
const NAME_WORDS: usize = 6;
const POINT_WORDS: usize = 25;
/// Most words the wrong sentence may lack of the example it is made from.
const MOST_MISSING: usize = 5;

/// A sentence of the article and its paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct ArticleSentence {
    pub text: String,
    pub paragraph_id: String,
}

/// What the code knows before the call.
pub struct PatternFacts {
    pub ask: PatternAsk,
    pub fixed: Vec<Slot>,
    pub article: Vec<ArticleSentence>,
    /// The real examples the teacher picked: all of their sentences are examples.
    pub picked: Vec<RealExample>,
    /// Words above this level of the 大考中心 list make a check question too hard.
    pub level_cap: u8,
    /// Whether the sheet's last sentence is a wrong one, when only the questions about it are
    /// made again; `None`: what this call writes decides.
    pub shows_wrong: Option<bool>,
    /// The option count this run's class memory asks for, allowed besides four. The schema still
    /// takes four at most.
    pub also_options: Option<usize>,
}

/// The class's level for the check questions: what the request states, else level 4.
pub fn level_cap(request: &str) -> u8 {
    match cefr::stated_level(request) {
        Some(Cefr::A1 | Cefr::A2) => 2,
        Some(Cefr::B2) => 5,
        Some(Cefr::C1 | Cefr::C2) => 6,
        Some(Cefr::B1) | None => 4,
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawQuestion {
    pub options: Vec<String>,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawPractice {
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawPatternSheet {
    pub names: Vec<String>,
    pub examples: Vec<String>,
    /// The example the model says it used: asked for so that it copies one, never trusted.
    pub contrast_from: String,
    pub contrast: String,
    pub contrast_point: String,
    pub questions: Vec<RawQuestion>,
    pub checks: Vec<RawQuestion>,
    pub practice: Vec<RawPractice>,
    pub about_text: String,
    pub about_me: String,
    pub model_answers: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Question {
    pub options: Vec<String>,
    pub prompt: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Practice {
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
}

/// The call's content after the checks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CleanPattern {
    pub names: Vec<String>,
    pub examples: Vec<PatternExample>,
    /// The example the wrong sentence `contrast` is made from.
    pub contrast_from: Option<PatternExample>,
    pub contrast: String,
    pub contrast_point: String,
    /// Empty when the call delivered nothing at all: the fixed ones are used.
    pub questions: Vec<Question>,
    pub checks: Vec<Question>,
    pub practice: Vec<Practice>,
    /// The two tasks of 「Use It」: about the text, about the student.
    pub about_text: Option<Question>,
    pub about_me: Option<Question>,
}

pub fn schema() -> Value {
    let pair = obj(vec![
        ("question", s_max(200)),
        ("options", strings_max(4, 150)),
        ("answer", s_max(250)),
    ]);
    let practice = obj(vec![
        ("prompt", s_max(400)),
        ("options", strings_max(4, 150)),
        ("answer", s_max(250)),
    ]);
    let list = |item: Value, min: usize, max: usize| json!({ "type": "array", "items": item, "minItems": min, "maxItems": max });
    obj(vec![
        ("names", list(s_max(60), 1, 4)),
        ("examples", list(s_max(250), 1, 8)),
        ("contrast_from", s_max(250)),
        ("contrast", s_max(250)),
        ("contrast_point", s_max(250)),
        ("questions", list(pair.clone(), 3, 4)),
        ("checks", list(pair, 3, 3)),
        ("practice", list(practice, 4, 6)),
        ("about_text", s_max(300)),
        ("about_me", s_max(300)),
        ("model_answers", list(s_max(300), 2, 2)),
    ])
}

fn push(
    list: &mut Vec<PatternExample>,
    text: &str,
    source: ExampleSource,
    paragraph: Option<&str>,
) {
    if list.len() < MOST_EXAMPLES && !list.iter().any(|e| same_sentence(&e.text, text)) {
        list.push(PatternExample {
            text: text.to_string(),
            source,
            paragraph_id: paragraph.map(str::to_string),
            label: None,
        });
    }
}

/// The teacher's picks, however many there are already; one the textbook has too gets the
/// pick's source.
fn push_picked(list: &mut Vec<PatternExample>, picked: &[RealExample]) {
    for pick in picked.iter().filter(|p| p.kind == ExampleKind::Sentence) {
        let example = PatternExample {
            text: pick.text.clone(),
            source: if pick.source.is_corpus() {
                ExampleSource::Corpus
            } else {
                ExampleSource::Exam
            },
            paragraph_id: None,
            label: pick.printed_source().map(str::to_string),
        };
        match list.iter_mut().find(|e| same_sentence(&e.text, &pick.text)) {
            Some(same) => *same = example,
            None => list.push(example),
        }
    }
}

/// The sentences of the sheet: the textbook's, the real sentences the teacher picked, then the
/// article's the model picked, then new ones of the model's until there are enough. Fixed words
/// alone do not make a sentence of the article an example (「have」 stands in many that do not
/// have 「have + p.p.」), so the code adds none.
pub fn examples(
    facts: &PatternFacts,
    proposed: &[String],
    problems: &mut Vec<String>,
) -> Vec<PatternExample> {
    let mut list = Vec::new();
    for e in &facts.ask.examples {
        push(&mut list, e, ExampleSource::Textbook, None);
    }
    push_picked(&mut list, &facts.picked);
    let article = |s: &str| facts.article.iter().find(|a| same_sentence(&a.text, s));
    let mut fresh = Vec::new();
    for p in proposed {
        if facts.ask.examples.iter().any(|e| same_sentence(e, p)) {
            continue;
        }
        if let Some(a) = article(p).filter(|a| pattern_words::in_order(&a.text, &facts.fixed)) {
            push(
                &mut list,
                &a.text,
                ExampleSource::Article,
                Some(&a.paragraph_id),
            );
        } else {
            match english(p, SENTENCE_WORDS).filter(|s| pattern_words::in_order(s, &facts.fixed)) {
                Some(s) => fresh.push(s),
                None => problems.push(format!(
                    "examples：「{}」要是一句英文，而且按順序含有這個句型的固定字。",
                    crate::text::clip_chars(p, 60)
                )),
            }
        }
    }
    for s in fresh {
        if list.len() >= FILL {
            break;
        }
        push(&mut list, &s, ExampleSource::Ai, None);
    }
    list
}

fn question(raw: &RawQuestion, words: usize) -> Option<Question> {
    Some(Question {
        options: vec![],
        prompt: english(&raw.question, words)?,
        answer: english(&raw.answer, ANSWER_WORDS)?,
    })
}

/// A word of `text` above the class's level that the sheet's sentences do not have.
fn too_hard(text: &str, facts: &PatternFacts, seen: &str, lex: Option<&Lexicon>) -> Option<String> {
    let lex = lex?;
    tokens(text).into_iter().map(|(_, _, t)| t).find(|t| {
        super::sheet_text::find_form(seen, t).is_none()
            && vocabulary::lookup(lex, t).is_some_and(|h| h.level > facts.level_cap)
    })
}

/// The words of a sentence without case and punctuation, numbers too.
fn plain_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .replace(['—', '–'], " ")
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The words `whole` has and `part` has not, when `part` is `whole` with only words taken out.
fn taken_out(part: &str, whole: &str) -> Option<Vec<String>> {
    let part = plain_words(part);
    let mut left = part.iter().peekable();
    let mut gone = plain_words(whole);
    gone.retain(|w| left.next_if(|l| *l == w).is_none());
    left.peek().is_none().then_some(gone)
}

/// The example `wrong` is made from by taking out the key part of the pattern: 1 to 5 words,
/// one of them fixed when the pattern has fixed words. With two fixed words or more one has to
/// stay: 「It was hot.」 made from 「It was so hot that we swam.」 has lost the whole pattern and is
/// a correct sentence. The closest example when several fit.
fn made_from(wrong: &str, examples: &[PatternExample], fixed: &[Slot]) -> Option<PatternExample> {
    let is_key = |word: &String| {
        let spans = pattern_words::word_spans(word);
        let mut parts = spans.iter().map(|(_, _, part)| part);
        parts.any(|p| {
            fixed
                .iter()
                .flatten()
                .any(|f| pattern_words::is_fixed_word(p, f))
        })
    };
    if fixed.len() > 1 && !plain_words(wrong).iter().any(is_key) {
        return None;
    }
    examples
        .iter()
        .filter_map(|e| Some((taken_out(wrong, &e.text)?, e)))
        .filter(|(gone, _)| {
            (1..=MOST_MISSING).contains(&gone.len())
                && (fixed.is_empty() || gone.iter().any(is_key))
        })
        .min_by_key(|(gone, _)| gone.len())
        .map(|(_, e)| e.clone())
}

/// Whether `text` speaks of 「the example」 or 「the contrast」, words the students do not see.
fn names_the_fields(text: &str) -> bool {
    let words = plain_words(text);
    words.iter().enumerate().any(|(i, w)| {
        let before = i.checked_sub(1).map_or("", |b| words[b].as_str());
        match w.as_str() {
            "example" | "examples" => before != "for",
            "contrast" => matches!(before, "the" | "this"),
            _ => false,
        }
    })
}

/// Whether a guiding question is about the wrong sentence at the end.
fn asks_of_last(question: &str) -> bool {
    let words = plain_words(question);
    words.iter().any(|w| w == "last" || w == "missing")
}

pub fn evaluate(
    raw: &RawPatternSheet,
    facts: &PatternFacts,
    lex: Option<&Lexicon>,
) -> Eval<CleanPattern> {
    let mut problems = Vec::new();
    let discover = facts.ask.approach == PatternApproach::Discover;
    let mut out = CleanPattern {
        names: raw
            .names
            .iter()
            .filter_map(|n| english(n, NAME_WORDS))
            .take(4)
            .collect(),
        ..CleanPattern::default()
    };
    if out.names.is_empty() {
        problems.push("names 要有 1 到 4 個文法書上的英文名稱。".to_string());
    }
    out.examples = examples(facts, &raw.examples, &mut problems);
    if out.examples.len() < FEWEST_EXAMPLES {
        problems.push(format!(
            "examples 要讓例句湊到 {FILL} 句：新寫的句子要按順序含有固定字。"
        ));
    }
    // Only a sheet whose students find the rule shows a wrong sentence.
    if discover {
        let wrong = english(&raw.contrast, SENTENCE_WORDS)
            .map(|c| as_sentence(&c))
            .filter(|c| !out.examples.iter().any(|e| same_sentence(&e.text, c)))
            .and_then(|c| Some((made_from(&c, &out.examples, &facts.fixed)?, c)));
        let point = english(&raw.contrast_point, POINT_WORDS).filter(|p| !names_the_fields(p));
        if wrong.is_none() {
            problems.push(format!(
                "contrast 要和學習單上的一句例句一樣，只拿掉 1 到 {MOST_MISSING} 個字（至少一個是固定字；固定字不只一個時要留下一個），不可以加字、改字或換順序。"
            ));
        }
        if point.is_none() {
            problems.push(format!(
                "contrast_point 要是 {POINT_WORDS} 個字以內的英文，說哪裡錯、怎麼改，不可以寫 the example 或 the contrast。"
            ));
        }
        if let (Some((from, wrong)), Some(point)) = (wrong, point) {
            out.contrast_from = Some(from);
            out.contrast = wrong;
            out.contrast_point = point;
        }
    }

    let rule = LeakRule::new(
        &facts.ask,
        &out.names,
        out.examples
            .iter()
            .map(|e| e.text.as_str())
            .chain(std::iter::once(out.contrast.as_str())),
    );
    let leaks = |text: &str| discover && rule.gives_away(text);

    // What the students have read, whose words a check question may use.
    let seen = out
        .examples
        .iter()
        .map(|e| e.text.as_str())
        .chain([facts.ask.pattern.as_str()])
        .collect::<Vec<_>>()
        .join(" ");

    let choices_for = |prompt: &str, answer: &str, options: &[String]| {
        super::choices::validated(options, answer, &[], facts.also_options, |o| {
            leaks(o)
                || too_hard(o, facts, &seen, lex).is_some()
                || raw
                    .questions
                    .iter()
                    .chain(&raw.checks)
                    .map(|q| (&q.question, &q.answer))
                    .chain(raw.practice.iter().map(|q| (&q.prompt, &q.answer)))
                    .any(|(p, a)| p != prompt && super::choices::reveals(o, a))
        })
    };
    let make_question = |r: &RawQuestion, words| {
        let mut q = question(r, words)?;
        if super::choices::asks_purpose(&q.prompt) || !r.options.is_empty() {
            q.options = choices_for(&q.prompt, &q.answer, &r.options)?;
        }
        Some(q)
    };
    if discover {
        let shows_wrong = facts.shows_wrong.unwrap_or(!out.contrast.is_empty());
        let fixed = fixed_questions(shows_wrong);
        for (i, raw) in raw.questions.iter().take(4).enumerate() {
            match make_question(raw, QUESTION_WORDS).filter(|q| !leaks(&q.prompt)) {
                Some(q) if shows_wrong || !asks_of_last(&q.prompt) => out.questions.push(q),
                // There is no last sentence to ask about.
                Some(_) => out.questions.extend(unused(&fixed, i, &out.questions)),
                None => {
                    problems.push(format!(
                        "questions 第 {} 題要是英文問題和答案，而且不可以說出句型、它的名稱或文法代號。",
                        i + 1
                    ));
                    out.questions.extend(unused(&fixed, i, &out.questions));
                }
            }
        }
        while out.questions.len() < 3 {
            match unused(&fixed, 0, &out.questions) {
                Some(q) => out.questions.push(q),
                None => break,
            }
        }
        if raw.questions.is_empty() {
            problems.push("questions 要有 3 到 4 個引導問題。".to_string());
        }
    }

    for (i, raw) in raw.checks.iter().enumerate() {
        let no = i + 1;
        let Some(q) = make_question(raw, CCQ_WORDS) else {
            problems.push(format!(
                "checks 第 {no} 題要是 12 個字以內的英文問題和簡短答案。"
            ));
            continue;
        };
        if !facts.fixed.is_empty() && pattern_words::in_order(&q.prompt, &facts.fixed) {
            problems.push(format!("checks 第 {no} 題不可以按順序用到句型的固定字。"));
        } else if leaks(&q.prompt) {
            problems.push(format!(
                "checks 第 {no} 題不可以說出句型、它的名稱或文法代號。"
            ));
        } else if let Some(word) = too_hard(&q.prompt, facts, &seen, lex) {
            problems.push(format!(
                "checks 第 {no} 題的 {word} 超出班級程度，換簡單的字。"
            ));
        } else if out.checks.len() < 3 {
            out.checks.push(q);
        }
    }
    if out.checks.len() < 2 {
        problems.push("checks 要剛好 3 個檢查理解的問題。".to_string());
    }

    for (i, raw) in raw.practice.iter().take(6).enumerate() {
        let prompt = english(&raw.prompt, TASK_WORDS);
        let answer = english(&raw.answer, TASK_WORDS);
        let options: Vec<String> = raw
            .options
            .iter()
            .filter_map(|o| english(o, ANSWER_WORDS))
            .collect();
        let (Some(prompt), Some(answer)) = (prompt, answer) else {
            problems.push(format!("practice 第 {} 題要有英文題目和答案。", i + 1));
            continue;
        };
        // Choices that do not hold the answer are dropped: the question is written out.
        let options = if super::choices::asks_purpose(&prompt) {
            let Some(valid) = choices_for(&prompt, &answer, &raw.options) else {
                problems.push(format!(
                    "practice 第 {} 題問目的，請給四個不同的簡易選項和唯一正解。",
                    i + 1
                ));
                continue;
            };
            valid
        } else if options.len() >= 2 && options.iter().any(|o| same_sentence(o, &answer)) {
            options
        } else {
            if !options.is_empty() {
                problems.push(format!(
                    "practice 第 {} 題的 answer 要是 options 裡的一個。",
                    i + 1
                ));
            }
            Vec::new()
        };
        out.practice.push(Practice {
            prompt,
            options,
            answer,
        });
    }
    if out.practice.len() < 4 {
        problems.push("practice 要有 4 到 6 題。".to_string());
    }

    let model = |i: usize| {
        raw.model_answers
            .get(i)
            .and_then(|a| english(a, TASK_WORDS))
            .unwrap_or_default()
    };
    let task = |text: &str, i: usize| {
        english(text, TASK_WORDS).map(|prompt| Question {
            options: vec![],
            prompt,
            answer: model(i),
        })
    };
    out.about_text = task(&raw.about_text, 0);
    out.about_me = task(&raw.about_me, 1);
    if out.about_text.is_none() || out.about_me.is_none() {
        problems.push("about_text 和 about_me 各要一個英文任務。".to_string());
    }

    let usable = !raw.examples.is_empty()
        || !out.checks.is_empty()
        || !out.practice.is_empty()
        || out.about_text.is_some();
    Eval {
        output: usable.then_some(out),
        results: Vec::new(),
        problems,
        repairs: Vec::new(),
    }
}

/// The fixed questions, without the one about the contrast when the sheet has none.
fn fixed_questions(contrast: bool) -> Vec<Question> {
    FIXED_QUESTIONS
        .iter()
        .filter(|q| contrast || **q != ABOUT_CONTRAST)
        .map(|q| Question {
            options: vec![],
            prompt: q.to_string(),
            answer: String::new(),
        })
        .collect()
}

/// A fixed question not on the list yet, the one for place `i` first.
fn unused(fixed: &[Question], i: usize, list: &[Question]) -> Option<Question> {
    fixed
        .iter()
        .cycle()
        .skip(i)
        .take(fixed.len())
        .find(|q| !list.iter().any(|x| x.prompt == q.prompt))
        .cloned()
}

/// What a call that delivered nothing leaves: the textbook's sentences, the article's when two or
/// more fixed words tell them, and the fixed questions.
pub fn without_model(facts: &PatternFacts) -> CleanPattern {
    let found: Vec<String> = if facts.fixed.len() < 2 {
        Vec::new()
    } else {
        let with_words = |a: &&ArticleSentence| pattern_words::in_order(&a.text, &facts.fixed);
        let texts = facts.article.iter().filter(with_words);
        texts.map(|a| a.text.clone()).collect()
    };
    CleanPattern {
        examples: examples(facts, &found, &mut Vec::new()),
        questions: fixed_questions(false),
        ..CleanPattern::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(approach: PatternApproach) -> PatternFacts {
        let ask = PatternAsk {
            pattern: "so + adj. + that".to_string(),
            examples: vec!["It was so hot that we swam.".to_string()],
            form: "so + adjective + that + clause".to_string(),
            meaning: "very, with a result".to_string(),
            function: "say what happens".to_string(),
            approach,
        };
        PatternFacts {
            fixed: pattern_words::fixed_words(&ask.pattern),
            article: vec![
                ArticleSentence {
                    text: "He was so tired that he slept.".to_string(),
                    paragraph_id: "p2".to_string(),
                },
                ArticleSentence {
                    text: "The dog ran home.".to_string(),
                    paragraph_id: "p3".to_string(),
                },
            ],
            level_cap: 4,
            picked: Vec::new(),
            shows_wrong: None,
            also_options: None,
            ask,
        }
    }

    fn q(question: &str) -> RawQuestion {
        RawQuestion {
            options: vec![],
            question: question.to_string(),
            answer: "Yes.".to_string(),
        }
    }

    #[test]
    fn the_code_says_where_each_sentence_came_from() {
        let proposed = [
            "it was so hot that we swam".to_string(),
            "He was so tired that he slept.".to_string(),
            "She ran so fast that she won.".to_string(),
            "The dog ran home.".to_string(),
            "That is all so new.".to_string(),
        ];
        let mut problems = Vec::new();
        let list = examples(&facts(PatternApproach::Discover), &proposed, &mut problems);
        let sources: Vec<(ExampleSource, &str)> =
            list.iter().map(|e| (e.source, e.text.as_str())).collect();
        assert_eq!(
            sources,
            [
                (ExampleSource::Textbook, "It was so hot that we swam."),
                (ExampleSource::Article, "He was so tired that he slept."),
                (ExampleSource::Ai, "She ran so fast that she won."),
            ]
        );
        // Without the fixed words, from the article or not, a sentence is not an example.
        assert_eq!(problems.len(), 2, "{problems:?}");
        // The code alone adds none of the article's.
        let list = examples(&facts(PatternApproach::Discover), &[], &mut Vec::new());
        assert_eq!(list.len(), 1);
        // Two fixed words are enough to go by when the call failed, one is not.
        let mut facts = facts(PatternApproach::Discover);
        assert_eq!(without_model(&facts).examples.len(), 2);
        facts.fixed = pattern_words::fixed_words("was + adj.");
        assert_eq!(without_model(&facts).examples.len(), 1);
    }

    #[test]
    fn a_class_memory_of_three_options_lets_such_a_question_through() {
        let mut check = q("Why did we swim?");
        check.options = ["Yes.", "No.", "Maybe."].map(str::to_owned).to_vec();
        let raw = RawPatternSheet {
            checks: vec![check],
            examples: vec!["She ran so fast that she won.".to_string()],
            ..RawPatternSheet::default()
        };
        let mut facts = facts(PatternApproach::RuleFirst);
        let checks = |facts: &PatternFacts| evaluate(&raw, facts, None).output.unwrap().checks;
        assert!(checks(&facts).is_empty());
        facts.also_options = Some(3);
        assert_eq!(checks(&facts)[0].options.len(), 3);
    }

    #[test]
    fn leaking_questions_are_replaced_and_bad_checks_dropped() {
        let raw = RawPatternSheet {
            names: vec!["result clause".to_string()],
            questions: vec![
                q("Is this a result clause?"),
                q("Which words repeat?"),
                q("Write S + V."),
            ],
            checks: vec![
                q("Is it so big that it falls?"),
                q("Did we swim?"),
                q("Is this a result clause?"),
            ],
            examples: vec!["She ran so fast that she won.".to_string()],
            ..RawPatternSheet::default()
        };
        let got = evaluate(&raw, &facts(PatternApproach::Discover), None);
        let out = got.output.unwrap();
        let prompts: Vec<&str> = out.questions.iter().map(|q| q.prompt.as_str()).collect();
        assert_eq!(
            prompts,
            [
                FIXED_QUESTIONS[0],
                "Which words repeat?",
                // No contrast on this sheet: nothing is asked about it.
                FIXED_QUESTIONS[3]
            ]
        );
        assert_eq!(out.checks.len(), 1);
        assert_eq!(out.checks[0].prompt, "Did we swim?");
        // With the rule given first nothing is a leak, and there are no guiding questions.
        let out = evaluate(&raw, &facts(PatternApproach::RuleFirst), None)
            .output
            .unwrap();
        assert!(out.questions.is_empty());
        assert_eq!(out.checks.len(), 2);
    }

    fn example(text: &str) -> PatternExample {
        PatternExample {
            text: text.to_string(),
            ..PatternExample::default()
        }
    }

    #[test]
    fn the_wrong_sentence_is_an_example_with_only_the_key_part_taken_out() {
        let fixed = pattern_words::fixed_words("be similar to that of");
        let phone = "The price of this phone is similar to that of a bike.";
        let list = [
            example("Ann’s room, in fact, is similar to that of her 2 sisters."),
            example(phone),
        ];
        let from = |wrong: &str| made_from(wrong, &list, &fixed).map(|e| e.text);
        assert_eq!(
            from("The price of this phone is similar to a bike.").as_deref(),
            Some(phone)
        );
        // Case, marks and the kind of apostrophe do not count; a number does.
        assert_eq!(
            from("ann's room in fact is similar to her 2 sisters"),
            Some(list[0].text.clone())
        );
        assert_eq!(
            from("Ann's room, in fact, is similar to her 3 sisters."),
            None
        );
        for wrong in [
            phone,
            "The price of this phone is similar to a car.",
            "The price of this phone is very similar to a bike.",
            "The price of this phone is to similar a bike.",
            "The price of the phone is similar to a bike.",
            // No fixed word is missing, or too many words are.
            "The price of phone is similar to that of a bike.",
            "The price of a bike.",
        ] {
            assert_eq!(from(wrong), None, "{wrong}");
        }
        // The whole pattern is gone: what is left is right.
        let swam = [example("It was so hot that we swam.")];
        let so_that = pattern_words::fixed_words("so + adj. + that");
        assert!(made_from("It was hot.", &swam, &so_that).is_none());
        assert!(made_from("It was hot that we swam.", &swam, &so_that).is_some());
        // One fixed word is the whole pattern.
        let rain = [example("Although it rained, we went out.")];
        let although = pattern_words::fixed_words("although + S + V");
        assert!(made_from("It rained, we went out.", &rain, &although).is_some());
        // Without fixed words any missing word will do.
        assert!(made_from(
            "She before I came.",
            &[example("She had left before I came.")],
            &[]
        )
        .is_some());
        // The closest of two.
        let two = [
            example("It was so very hot that we swam."),
            example("It was so hot that we swam."),
        ];
        let so = pattern_words::fixed_words("so + adj. + that");
        assert_eq!(
            made_from("It was hot that we swam.", &two, &so),
            Some(two[1].clone())
        );
    }

    #[test]
    fn a_sheet_without_a_good_wrong_sentence_asks_nothing_about_it() {
        let raw = |contrast: &str, point: &str| RawPatternSheet {
            examples: vec!["She ran so fast that she won.".to_string()],
            contrast_from: "not trusted".to_string(),
            contrast: contrast.to_string(),
            contrast_point: point.to_string(),
            questions: vec![
                q("Which words repeat?"),
                q("What is missing in the last sentence?"),
                q("Where do they stand?"),
            ],
            ..RawPatternSheet::default()
        };
        let point = "We cannot tell how fast. Put the small word back.";
        let run = |raw: &RawPatternSheet, facts: &PatternFacts| {
            let got = evaluate(raw, facts, None);
            let about = |p: &&String| p.starts_with("contrast");
            let told = got.problems.iter().filter(about).count();
            (got.output.unwrap(), told)
        };
        let mut facts = facts(PatternApproach::Discover);
        let (out, told) = run(&raw("she ran fast that she won", point), &facts);
        assert_eq!(
            (out.contrast.as_str(), told),
            ("She ran fast that she won.", 0)
        );
        assert_eq!(out.contrast_from.unwrap().source, ExampleSource::Ai);
        assert_eq!(
            out.questions[1].prompt,
            "What is missing in the last sentence?"
        );

        let long = "word ".repeat(26);
        for (contrast, point) in [
            ("She ran fast and won.", point),
            (
                "She ran fast that she won.",
                "The example has one more word.",
            ),
            ("She ran fast that she won.", long.as_str()),
        ] {
            let (out, told) = run(&raw(contrast, point), &facts);
            assert_eq!(told, 1, "{contrast} {point}");
            assert!(out.contrast.is_empty() && out.contrast_from.is_none());
            assert_eq!(out.questions[1].prompt, FIXED_QUESTIONS[1]);
        }
        // The questions made again alone go by the sentence the sheet already shows.
        facts.shows_wrong = Some(true);
        let (out, _) = run(&raw("", ""), &facts);
        assert_eq!(
            out.questions[1].prompt,
            "What is missing in the last sentence?"
        );
        // With the rule given first there is no wrong sentence, and none is asked for.
        facts.ask.approach = PatternApproach::RuleFirst;
        assert_eq!(run(&raw("", ""), &facts).1, 0);
    }
}
