//! 句型學習單 (#642): what the one call writes, and the rules the code holds it to. What fails
//! is left out (a guiding question is replaced by a fixed one); where each sentence came from
//! is decided here by comparing texts, never by the model.

use serde::Deserialize;
use serde_json::{json, Value};

use super::pattern_leak::LeakRule;
use super::pattern_words::{self, Slot};
use super::sheet_text::{english, same_sentence, tokens};
use super::Eval;
use crate::ai::schema::{obj, s_max, strings_max};
use crate::cefr::{self, Cefr};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::{
    ExampleKind, ExampleSource, PatternApproach, PatternAsk, PatternExample, RealExample,
    RealSource,
};

const ABOUT_CONTRAST: &str = "How is the last sentence different?";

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
    let pair = obj(vec![("question", s_max(200)), ("answer", s_max(250))]);
    let practice = obj(vec![
        ("prompt", s_max(400)),
        ("options", strings_max(4, 150)),
        ("answer", s_max(250)),
    ]);
    let list = |item: Value, min: usize, max: usize| json!({ "type": "array", "items": item, "minItems": min, "maxItems": max });
    obj(vec![
        ("names", list(s_max(60), 1, 4)),
        ("examples", list(s_max(250), 1, 8)),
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
            source: match pick.source {
                RealSource::Exam => ExampleSource::Exam,
                RealSource::Tatoeba | RealSource::Gum => ExampleSource::Corpus,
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
    out.contrast = english(&raw.contrast, SENTENCE_WORDS)
        .filter(|c| !out.examples.iter().any(|e| same_sentence(&e.text, c)))
        .unwrap_or_default();
    out.contrast_point = english(&raw.contrast_point, TASK_WORDS).unwrap_or_default();
    if out.contrast.is_empty() || out.contrast_point.is_empty() {
        out.contrast.clear();
        out.contrast_point.clear();
        problems.push(
            "contrast 要是一句和例句不同的英文句子，contrast_point 用英文說明差別。".to_string(),
        );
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

    if discover {
        let fixed = fixed_questions(!out.contrast.is_empty());
        for (i, raw) in raw.questions.iter().take(4).enumerate() {
            match question(raw, QUESTION_WORDS).filter(|q| !leaks(&q.prompt)) {
                Some(q) => out.questions.push(q),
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

    // What the students have read, whose words a check question may use.
    let seen = out
        .examples
        .iter()
        .map(|e| e.text.as_str())
        .chain([facts.ask.pattern.as_str()])
        .collect::<Vec<_>>()
        .join(" ");
    for (i, raw) in raw.checks.iter().enumerate() {
        let no = i + 1;
        let Some(q) = question(raw, CCQ_WORDS) else {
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
        let options = if options.len() >= 2 && options.iter().any(|o| same_sentence(o, &answer)) {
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
            ask,
        }
    }

    fn q(question: &str) -> RawQuestion {
        RawQuestion {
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
}
