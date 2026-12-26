//! 單字學習單 (#642): what the two calls write for each word, and the rules the code holds it
//! to. A word never leaves the sheet: what fails here is only left out of its activity.

use crate::worksheet::RealExample;
use serde::Deserialize;
use serde_json::{json, Value};

use super::sheet_text::{copied_from, english, flat, same_word, tidy};
pub use super::sheet_text::{find_form, has_any_form};
use super::Eval;
use crate::ai::schema::{enum_of, nullable, obj, s_max, strings_max};
use crate::text::contains_cjk;
use crate::vocabulary::{self, Lexicon};
use crate::word_family;
use crate::worksheet::key_vocab::{listed_pos_of, resolve_pos};
use crate::worksheet::words::POS_SET;
use crate::worksheet::WordExtra;

/// The place to write in a form sentence.
pub const BLANK: &str = "______";
pub const MAX_FAMILY: usize = 3;
pub const DEFINITION_WORDS: usize = 15;
pub const TOPIC_WORDS: usize = 15;
pub const MEANING_ZH_CHARS: usize = 20;
const WHY_WORDS: usize = 20;
const SENTENCE_WORDS: usize = 40;

// ---------------------------------------------------------------- word families (dictionary)

/// The family members of `proposed` (word, part of speech) the dictionary confirms: single
/// words of the same family that the word list knows (when one is loaded), none the word
/// itself or an inflection of it.
pub fn kept_family(
    word: &str,
    proposed: &[(String, String)],
    lex: Option<&Lexicon>,
) -> Vec<(String, String)> {
    let word = word.to_lowercase();
    let mut out: Vec<(String, String)> = Vec::new();
    for (member, pos) in proposed {
        let member = member.trim().to_lowercase();
        let single = !member.is_empty() && member.bytes().all(|b| b.is_ascii_alphabetic());
        if !single
            || same_word(&member, &word)
            || same_word(&word, &member)
            || !word_family::related(&word, &member)
            || lex.is_some_and(|l| vocabulary::lookup(l, &member).is_none())
            || out.iter().any(|(m, _)| same_word(&member, m))
        {
            continue;
        }
        let listed = lex.map(|l| listed_pos_of(l, &member)).unwrap_or_default();
        out.push((member, resolve_pos(pos, &listed)));
        if out.len() == MAX_FAMILY {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------- call A: the words

/// What the code knows about a word before the call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordFacts {
    pub word: String,
    /// From the 大考中心 list, never from the model.
    pub level: Option<u8>,
    pub listed_pos: String,
    /// The article's sentence with the word, and its paragraph; `None`: the article lacks it.
    pub sentence: Option<String>,
    pub paragraph_id: Option<String>,
    /// The exam sentence the teacher picked that is `sentence`, when the article lacks the word.
    pub real: Option<RealExample>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawMember {
    pub word: String,
    pub pos: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawWord {
    pub word: String,
    pub pos: String,
    pub definition_en: String,
    pub meaning_zh: String,
    pub context_sentence: String,
    pub sentence_has_clue: bool,
    pub clue_word: String,
    pub clue_why_en: String,
    pub other_words: Vec<String>,
    pub family: Vec<RawMember>,
    pub form_sentence: String,
    pub form_answer: String,
    pub collocation: Option<String>,
    pub topic_en: String,
    pub model_sentence: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawWords {
    pub words: Vec<RawWord>,
}

/// A clue question: the clue word, two other words from the sentence, and why it helps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clue {
    pub word: String,
    pub others: [String; 2],
    pub why: String,
}

/// One word after the checks: `None` for what did not pass.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CleanWord {
    pub pos: String,
    pub definition_en: Option<String>,
    pub meaning_zh: Option<String>,
    /// The article's sentence, else the new one Manna wrote (`ai_sentence`).
    pub sentence: Option<String>,
    pub ai_sentence: bool,
    pub clue: Option<Clue>,
    pub family: Vec<(String, String)>,
    /// A sentence with one blank and what goes in it.
    pub form: Option<(String, String)>,
    pub collocation: Option<String>,
    pub topic: Option<String>,
    pub model_sentence: Option<String>,
}

impl CleanWord {
    fn has_anything(&self) -> bool {
        self.definition_en.is_some()
            || self.meaning_zh.is_some()
            || self.clue.is_some()
            || self.collocation.is_some()
            || self.topic.is_some()
            || self.model_sentence.is_some()
    }
}

/// Function words: never a clue, because they do not show what a word means.
const FUNCTION_WORDS: &[&str] = &[
    "a", "about", "above", "after", "against", "all", "am", "an", "and", "any", "are", "as", "at",
    "be", "because", "been", "being", "below", "between", "both", "but", "by", "can", "could",
    "did", "do", "does", "doing", "during", "each", "every", "for", "from", "had", "has", "have",
    "having", "he", "her", "here", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "may", "me", "might", "more", "most", "must", "my", "no", "nor", "not", "now", "of", "off",
    "on", "onto", "or", "our", "ours", "out", "over", "per", "shall", "she", "should", "so",
    "some", "such", "than", "that", "the", "their", "theirs", "them", "then", "there", "they",
    "this", "those", "through", "to", "too", "under", "unless", "until", "up", "upon", "us", "via",
    "very", "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom", "whose",
    "why", "will", "with", "within", "without", "would", "yet", "you", "your", "yours",
];

/// Exactly the words asked for, one entry each.
pub fn words_schema(words: &[String]) -> Value {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let member = obj(vec![("word", s_max(40)), ("pos", enum_of(&POS_SET))]);
    let entry = obj(vec![
        ("word", enum_of(&words)),
        ("pos", enum_of(&POS_SET)),
        ("definition_en", s_max(150)),
        ("meaning_zh", s_max(MEANING_ZH_CHARS)),
        ("context_sentence", s_max(250)),
        ("sentence_has_clue", json!({ "type": "boolean" })),
        ("clue_word", s_max(40)),
        ("clue_why_en", s_max(160)),
        (
            "other_words",
            json!({ "type": "array", "items": s_max(40), "minItems": 2, "maxItems": 2 }),
        ),
        (
            "family",
            json!({ "type": "array", "items": member, "maxItems": MAX_FAMILY }),
        ),
        ("form_sentence", s_max(250)),
        ("form_answer", s_max(40)),
        ("collocation", nullable(s_max(80))),
        ("topic_en", s_max(120)),
        ("model_sentence", s_max(250)),
    ]);
    obj(vec![(
        "words",
        json!({ "type": "array", "items": entry, "minItems": words.len(), "maxItems": words.len() }),
    )])
}

/// A run of underscores as [`BLANK`]; `None` unless there is exactly one.
fn one_blank(text: &str) -> Option<String> {
    let mut runs = 0;
    let mut out = String::new();
    let mut run = 0;
    for c in text.chars().chain(std::iter::once('\0')) {
        if c == '_' {
            run += 1;
            continue;
        }
        if run >= 3 {
            out.push_str(BLANK);
            runs += 1;
        } else {
            out.extend(std::iter::repeat_n('_', run));
        }
        run = 0;
        if c != '\0' {
            out.push(c);
        }
    }
    (runs == 1).then_some(out)
}

/// `candidate` as `sentence` spells it: lower case when it stands there so at least once,
/// else as it stands (a name, NASA, the first word). `None` when it is not a whole word there.
fn sentence_spelling(sentence: &str, candidate: &str) -> Option<String> {
    let candidate = candidate.trim().to_lowercase();
    if candidate.is_empty() || !candidate.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut found = None;
    for (from, to, token) in super::sheet_text::tokens(sentence) {
        if token != candidate {
            continue;
        }
        let written = &sentence[from..to];
        if written == candidate {
            return Some(candidate);
        }
        found.get_or_insert(written);
    }
    found.map(str::to_string)
}

fn check_clue(
    raw: &RawWord,
    sentence: &str,
    forms: &[String],
    taught: &[String],
    bad: &mut dyn FnMut(&str),
) -> Option<Clue> {
    let candidates: Vec<&str> = std::iter::once(raw.clue_word.as_str())
        .chain(raw.other_words.iter().map(String::as_str))
        .collect();
    if raw.other_words.len() != 2 {
        bad("other_words 要剛好 2 個字。");
        return None;
    }
    let mut spelled: Vec<String> = Vec::new();
    for candidate in &candidates {
        let lower = candidate.trim().to_lowercase();
        let Some(spelling) = sentence_spelling(sentence, candidate) else {
            bad("clue_word 和 other_words 要是那一句話裡的單一實詞。");
            return None;
        };
        if FUNCTION_WORDS.contains(&lower.as_str())
            || spelled.iter().any(|s| s.eq_ignore_ascii_case(&spelling))
            || taught.iter().any(|t| {
                same_word(&lower, t) || same_word(t, &lower) || word_family::related(&lower, t)
            })
            || forms.iter().any(|f| {
                same_word(&lower, f) || same_word(f, &lower) || word_family::related(&lower, f)
            })
        {
            bad("clue_word 和 other_words 不可以是功能詞、這個字或它的詞族、或另一個要教的字。");
            return None;
        }
        spelled.push(spelling);
    }
    let mut why = tidy(&raw.clue_why_en)
        .trim_end_matches(['.', ',', ';', '!', '?'])
        .to_string();
    if why.is_empty() || contains_cjk(&why) || why.split_whitespace().count() > WHY_WORDS {
        bad("clue_why_en 要是一句 20 個字以內的英文，說明線索為什麼有用。");
    }
    // Only the teacher reads it: a long one is not cut.
    if contains_cjk(&why) {
        why.clear();
    }
    let mut spelled = spelled.into_iter();
    Some(Clue {
        word: spelled.next().unwrap_or_default(),
        others: [
            spelled.next().unwrap_or_default(),
            spelled.next().unwrap_or_default(),
        ],
        why,
    })
}

fn check_word(
    raw: &RawWord,
    facts: &WordFacts,
    taught: &[String],
    paragraphs: &[String],
    lex: Option<&Lexicon>,
    problems: &mut Vec<String>,
) -> CleanWord {
    let word = facts.word.as_str();
    let mut bad = |what: &str| problems.push(format!("{word}：{what}"));
    let proposed: Vec<(String, String)> = raw
        .family
        .iter()
        .map(|m| (m.word.clone(), m.pos.clone()))
        .collect();
    let family = kept_family(word, &proposed, lex);
    let mut forms: Vec<String> = vec![word.to_string()];
    forms.extend(family.iter().map(|(m, _)| m.clone()));
    let mut out = CleanWord {
        pos: resolve_pos(&raw.pos, &facts.listed_pos),
        ..CleanWord::default()
    };

    out.definition_en =
        english(&raw.definition_en, DEFINITION_WORDS).filter(|d| !has_any_form(d, &forms));
    if out.definition_en.is_none() {
        bad("definition_en 要是 15 個字以內的英文，不可以用到這個字或它的詞族。");
    }
    let meaning = tidy(&raw.meaning_zh);
    if contains_cjk(&meaning) && meaning.chars().count() <= MEANING_ZH_CHARS {
        out.meaning_zh = Some(meaning);
    } else {
        bad("meaning_zh 要是 20 個字以內的繁體中文。");
    }

    let written =
        english(&raw.context_sentence, SENTENCE_WORDS).filter(|s| find_form(s, word).is_some());
    match &facts.sentence {
        // The article's sentence shows nothing of what the word means: Manna's own, which must
        // hold its clue. The sentence the teacher picked always stays.
        Some(s) if !raw.sentence_has_clue && facts.real.is_none() => {
            let better = written.filter(|c| sentence_spelling(c, &raw.clue_word).is_some());
            if better.is_none() {
                bad("課文這一句沒有線索時，context_sentence 要寫一句含有這個字和 clue_word 的英文句子。");
            }
            out.ai_sentence = better.is_some();
            out.sentence = better.or_else(|| Some(s.clone()));
        }
        Some(s) => out.sentence = Some(s.clone()),
        None => {
            if written.is_none() {
                bad("文章沒有這個字，context_sentence 要寫一句用到它的英文句子。");
            }
            out.ai_sentence = written.is_some();
            out.sentence = written;
        }
    }
    if let Some(sentence) = &out.sentence {
        out.clue = check_clue(raw, sentence, &forms, taught, &mut bad);
    }

    if !family.is_empty() {
        let answer = tidy(&raw.form_answer).to_lowercase();
        let sentence = one_blank(&tidy(&raw.form_sentence))
            .filter(|s| !contains_cjk(s) && !has_any_form(s, &forms));
        match sentence {
            Some(s) if forms.iter().any(|f| f.to_lowercase() == answer) => {
                out.form = Some((s, answer));
            }
            _ => bad(
                "form_sentence 要是剛好一個 ______ 的新句子，句中不可以出現這個詞族的字；form_answer 是這個字或 family 裡的一個字。",
            ),
        }
    }
    out.family = family;

    if let Some(phrase) = raw.collocation.as_deref().map(tidy) {
        let phrase = phrase
            .trim_end_matches(['.', ',', ';', ':', '!', '?'])
            .to_string();
        if !phrase.is_empty() {
            let count = phrase.split_whitespace().count();
            if (2..=6).contains(&count)
                && find_form(&phrase, word).is_some()
                && paragraphs.iter().any(|p| copied_from(&phrase, p))
            {
                out.collocation = Some(phrase);
            } else {
                bad("collocation 要是逐字抄自文章、2 到 6 個字、含有這個字的片語；沒有就給 null。");
            }
        }
    }

    out.topic = english(&raw.topic_en, TOPIC_WORDS)
        .map(|t| t.trim_end_matches('.').to_string())
        .filter(|t| !t.to_lowercase().contains("copy"));
    if out.topic.is_none() {
        bad("topic_en 要是 15 個字以內的英文，說明用這個字寫什麼。");
    }
    out.model_sentence =
        english(&raw.model_sentence, SENTENCE_WORDS).filter(|s| find_form(s, word).is_some());
    if out.model_sentence.is_none() {
        bad("model_sentence 要是一句用到這個字的英文句子。");
    }
    out
}

/// One entry for every word of `asked`, in that order. `taught` are all the words of the
/// sheet: no clue may be one of them.
pub fn evaluate_words(
    raw: &RawWords,
    asked: &[WordFacts],
    taught: &[String],
    paragraphs: &[String],
    lex: Option<&Lexicon>,
) -> Eval<Vec<CleanWord>> {
    let mut problems = Vec::new();
    let words: Vec<CleanWord> = asked
        .iter()
        .map(|facts| {
            let found = raw
                .words
                .iter()
                .find(|w| w.word.trim().eq_ignore_ascii_case(&facts.word));
            match found {
                Some(w) => check_word(w, facts, taught, paragraphs, lex, &mut problems),
                None => {
                    problems.push(format!("缺少「{}」。", facts.word));
                    CleanWord {
                        pos: resolve_pos("", &facts.listed_pos),
                        sentence: facts.sentence.clone(),
                        ..CleanWord::default()
                    }
                }
            }
        })
        .collect();
    Eval {
        output: words.iter().any(CleanWord::has_anything).then_some(words),
        results: Vec::new(),
        problems,
        repairs: Vec::new(),
    }
}

// ---------------------------------------------------------------- call B: the extras

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawSynonym {
    pub word: String,
    pub similar: Vec<String>,
    pub opposite: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawGroup {
    pub name: String,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawBranch {
    pub label: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawConcept {
    pub center: String,
    pub branches: Vec<RawBranch>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawExtras {
    pub synonyms: Vec<RawSynonym>,
    pub sorting: Vec<RawGroup>,
    pub concept_map: RawConcept,
}

/// One word's similar and opposite words.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Synonym {
    pub word: String,
    pub similar: Vec<String>,
    pub opposite: Vec<String>,
}

/// A branch of the concept map: its label and its words or short phrases.
pub type Branch = (String, Vec<String>);

/// The extras that passed; `None` for one not asked for or not usable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CleanExtras {
    pub synonyms: Option<Vec<Synonym>>,
    /// (group name, words)
    pub sorting: Option<Vec<(String, Vec<String>)>>,
    /// The centre idea and (branch, words or short phrases).
    pub concept_map: Option<(String, Vec<Branch>)>,
}

/// Only the extras chosen.
pub fn extras_schema(words: &[String], extras: &[WordExtra]) -> Value {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let mut props = Vec::new();
    if extras.contains(&WordExtra::Synonyms) {
        let entry = obj(vec![
            ("word", enum_of(&words)),
            ("similar", strings_max(2, 40)),
            ("opposite", strings_max(1, 40)),
        ]);
        props.push((
            "synonyms",
            json!({ "type": "array", "items": entry, "minItems": words.len(), "maxItems": words.len() }),
        ));
    }
    if extras.contains(&WordExtra::Sorting) {
        let group = obj(vec![
            ("name", s_max(40)),
            (
                "words",
                json!({ "type": "array", "items": enum_of(&words), "maxItems": words.len() }),
            ),
        ]);
        props.push((
            "sorting",
            json!({ "type": "array", "items": group, "minItems": 2, "maxItems": 4 }),
        ));
    }
    if extras.contains(&WordExtra::ConceptMap) {
        let branch = obj(vec![
            ("label", s_max(40)),
            (
                "items",
                json!({ "type": "array", "items": s_max(60), "minItems": 1, "maxItems": 3 }),
            ),
        ]);
        props.push((
            "concept_map",
            obj(vec![
                ("center", s_max(60)),
                (
                    "branches",
                    json!({ "type": "array", "items": branch, "minItems": 3, "maxItems": 5 }),
                ),
            ]),
        ));
    }
    obj(props)
}

/// `words` are the words taught, `forms` those and their families.
pub fn evaluate_extras(
    raw: &RawExtras,
    words: &[String],
    forms: &[String],
    extras: &[WordExtra],
) -> Eval<CleanExtras> {
    let mut problems = Vec::new();
    let mut out = CleanExtras::default();
    if extras.contains(&WordExtra::Synonyms) {
        let mut list = Vec::new();
        for word in words {
            let Some(found) = raw
                .synonyms
                .iter()
                .find(|s| s.word.eq_ignore_ascii_case(word))
            else {
                problems.push(format!("synonyms 缺少「{word}」。"));
                continue;
            };
            let mut used: Vec<String> = Vec::new();
            let mut keep = |from: &[String], most: usize| {
                let mut kept = Vec::new();
                for w in from {
                    let Some(w) = english(w, 4) else { continue };
                    if has_any_form(&w, forms) || used.contains(&flat(&w)) {
                        problems.push(format!("{word}：同反義字不可以是要教的字或詞族。"));
                        continue;
                    }
                    if kept.len() < most {
                        used.push(flat(&w));
                        kept.push(w);
                    }
                }
                kept
            };
            let similar = keep(&found.similar, 2);
            let opposite = keep(&found.opposite, 1);
            if !similar.is_empty() || !opposite.is_empty() {
                list.push(Synonym {
                    word: word.clone(),
                    similar,
                    opposite,
                });
            }
        }
        out.synonyms = (!list.is_empty()).then_some(list);
    }
    if extras.contains(&WordExtra::Sorting) {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        let mut placed: Vec<&String> = Vec::new();
        let mut fine = true;
        for g in &raw.sorting {
            let name = english(&g.name, 5).filter(|n| n.chars().count() <= 40);
            let mut members = Vec::new();
            for w in &g.words {
                match words.iter().find(|x| x.eq_ignore_ascii_case(w)) {
                    Some(x) if !placed.contains(&x) => {
                        placed.push(x);
                        members.push(x.clone());
                    }
                    _ => fine = false,
                }
            }
            match name {
                Some(n) if !groups.iter().any(|(o, _)| flat(o) == flat(&n)) => {
                    groups.push((n, members));
                }
                _ => fine = false,
            }
        }
        if fine && (2..=4).contains(&groups.len()) && placed.len() == words.len() {
            out.sorting = Some(groups);
        } else {
            problems.push("sorting 要有 2 到 4 個英文類別名稱，每個字剛好放進一類。".to_string());
        }
    }
    if extras.contains(&WordExtra::ConceptMap) {
        let center = english(&raw.concept_map.center, 8);
        let branches: Vec<Branch> = raw
            .concept_map
            .branches
            .iter()
            .filter_map(|b| {
                let label = english(&b.label, 5)?;
                let items: Vec<String> = b
                    .items
                    .iter()
                    .filter_map(|i| english(i, 8))
                    .take(3)
                    .collect();
                (!items.is_empty()).then_some((label, items))
            })
            .take(5)
            .collect();
        match center {
            Some(c) if branches.len() >= 3 => out.concept_map = Some((c, branches)),
            _ => problems.push(
                "concept_map 要有一個英文中心詞和 3 到 5 個分支，每個分支 1 到 3 個字或短語。"
                    .to_string(),
            ),
        }
    }
    let usable = out != CleanExtras::default();
    Eval {
        output: usable.then_some(out),
        results: Vec::new(),
        problems,
        repairs: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(word: &str, sentence: Option<&str>) -> WordFacts {
        WordFacts {
            word: word.to_string(),
            sentence: sentence.map(str::to_string),
            ..WordFacts::default()
        }
    }

    fn good() -> RawWord {
        RawWord {
            word: "waste".into(),
            pos: "v.".into(),
            definition_en: "to use more of something than you need".into(),
            meaning_zh: "浪費".into(),
            sentence_has_clue: true,
            clue_word: "food".into(),
            clue_why_en: "Food shows what is wasted.".into(),
            other_words: vec!["day".into(), "school".into()],
            family: vec![
                RawMember {
                    word: "wasteful".into(),
                    pos: "adj.".into(),
                },
                RawMember {
                    word: "banana".into(),
                    pos: "n.".into(),
                },
                RawMember {
                    word: "wasted".into(),
                    pos: "v.".into(),
                },
            ],
            form_sentence: "It is very _____ to leave the tap on.".into(),
            form_answer: "wasteful".into(),
            collocation: Some("waste a lot of food".into()),
            topic_en: "something you waste at home.".into(),
            model_sentence: "I often waste water.".into(),
            ..RawWord::default()
        }
    }

    fn check(raw: RawWord, sentence: Option<&str>) -> (CleanWord, Vec<String>) {
        let mut problems = Vec::new();
        let article = vec!["Every day we  Waste a lot of food at school.".to_string()];
        let out = check_word(
            &raw,
            &facts("waste", sentence),
            &["waste".to_string(), "protect".to_string()],
            &article,
            None,
            &mut problems,
        );
        (out, problems)
    }

    const SENTENCE: &str = "Every day we waste a lot of food at school.";

    #[test]
    fn a_good_word_passes_and_the_wrong_family_member_is_filtered() {
        let (w, problems) = check(good(), Some(SENTENCE));
        assert!(problems.is_empty(), "{problems:?}");
        // banana is not related; wasted is only an inflection.
        assert_eq!(w.family, [("wasteful".to_string(), "adj.".to_string())]);
        assert_eq!(
            w.form,
            Some((
                "It is very ______ to leave the tap on.".to_string(),
                "wasteful".to_string()
            ))
        );
        assert_eq!(w.clue.unwrap().word, "food");
        assert_eq!(w.collocation.as_deref(), Some("waste a lot of food"));
        assert_eq!(w.topic.as_deref(), Some("something you waste at home"));
        assert!(!w.ai_sentence);
    }

    #[test]
    fn what_breaks_a_rule_is_left_out() {
        let mut raw = good();
        raw.definition_en = "to be wasteful".into();
        raw.meaning_zh = "waste".into();
        raw.clue_word = "we".into();
        raw.form_sentence = "Wasting is ______.".into();
        raw.collocation = Some("waste much time".into());
        raw.model_sentence = "I like food.".into();
        let (w, problems) = check(raw, Some(SENTENCE));
        assert_eq!(w.definition_en, None);
        assert_eq!(w.meaning_zh, None);
        assert_eq!(w.clue, None);
        assert_eq!(w.form, None);
        assert_eq!(w.collocation, None);
        assert_eq!(w.model_sentence, None);
        assert_eq!(problems.len(), 6, "{problems:?}");
    }

    #[test]
    fn a_word_the_article_lacks_needs_a_new_sentence() {
        let mut raw = good();
        raw.collocation = None;
        raw.context_sentence = "Do not waste your precious time at school.".into();
        raw.clue_word = "time".into();
        raw.clue_why_en = "Time shows what is wasted.".into();
        raw.other_words = vec!["precious".into(), "school".into()];
        let (w, problems) = check(raw, None);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(w.ai_sentence);
    }

    #[test]
    fn a_function_word_or_a_word_not_in_the_sentence_is_refused() {
        let mut raw = good();
        raw.clue_word = "the".into();
        let (w, _) = check(raw, Some(SENTENCE));
        assert_eq!(w.clue, None);
        let mut raw = good();
        raw.other_words = vec!["banana".into(), "school".into()];
        let (w, _) = check(raw, Some(SENTENCE));
        assert_eq!(w.clue, None);
    }

    #[test]
    fn a_family_word_or_a_taught_word_is_refused() {
        let mut raw = good();
        raw.clue_word = "wasteful".into();
        let (w, _) = check(raw, Some(SENTENCE));
        assert_eq!(w.clue, None);
        let mut raw = good();
        raw.other_words = vec!["protect".into(), "school".into()];
        let (w, _) = check(raw, Some(SENTENCE));
        assert_eq!(w.clue, None);
    }

    #[test]
    fn no_clue_uses_an_ai_sentence_and_no_valid_clue_is_open() {
        let mut raw = good();
        raw.sentence_has_clue = false;
        raw.context_sentence = "Do not waste your precious time at school.".into();
        raw.clue_word = "time".into();
        raw.clue_why_en = "Time shows what is wasted.".into();
        raw.other_words = vec!["precious".into(), "school".into()];
        let (w, problems) = check(raw, Some(SENTENCE));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(w.ai_sentence);
        assert_eq!(
            w.sentence.as_deref(),
            Some("Do not waste your precious time at school.")
        );
        assert_eq!(w.clue.unwrap().word, "time");
        let mut raw = good();
        raw.sentence_has_clue = false;
        raw.context_sentence = "Do not waste time.".into();
        // Without its clue it is no better than the article's sentence, which stays.
        let (w, problems) = check(raw, Some(SENTENCE));
        assert!(!w.ai_sentence);
        assert_eq!(w.sentence.as_deref(), Some(SENTENCE));
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn the_sentence_the_teacher_picked_always_stays() {
        let mut raw = good();
        raw.sentence_has_clue = false;
        raw.context_sentence = "Do not waste your precious time at school.".into();
        raw.clue_word = "time".into();
        raw.other_words = vec!["precious".into(), "school".into()];
        let mut picked = facts("waste", Some(SENTENCE));
        picked.real = Some(RealExample::default());
        let taught = ["waste".to_string()];
        let w = check_word(&raw, &picked, &taught, &[], None, &mut Vec::new());
        assert_eq!(w.sentence.as_deref(), Some(SENTENCE));
        assert!(!w.ai_sentence);
        // Its clue is not in that sentence: an open question.
        assert_eq!(w.clue, None);
    }

    #[test]
    fn a_clue_is_spelled_as_the_sentence_spells_it() {
        let s = "Water is precious, so NASA sells no water to Mia.";
        assert_eq!(sentence_spelling(s, "WATER").as_deref(), Some("water"));
        assert_eq!(sentence_spelling(s, "nasa").as_deref(), Some("NASA"));
        assert_eq!(sentence_spelling(s, " mia ").as_deref(), Some("Mia"));
        assert_eq!(sentence_spelling(s, "wat"), None);
        assert_eq!(sentence_spelling(s, "no water"), None);
    }

    #[test]
    fn forms_are_found_but_not_look_alikes() {
        assert!(find_form("They wasted it.", "waste").is_some());
        assert!(find_form("She gave up early.", "give up").is_some());
        assert!(find_form("washing the car", "waste").is_none());
        assert!(find_form("a seed", "see").is_none());
        assert_eq!(find_form("We Waste.", "waste"), Some((3, 8)));
    }

    #[test]
    fn extras_keep_every_word_in_one_group() {
        let words = vec!["waste".to_string(), "protect".to_string()];
        let mut raw = RawExtras {
            sorting: vec![
                RawGroup {
                    name: "Bad".into(),
                    words: vec!["waste".into()],
                },
                RawGroup {
                    name: "Good".into(),
                    words: vec!["protect".into()],
                },
            ],
            ..RawExtras::default()
        };
        let extras = [WordExtra::Sorting];
        let ok = evaluate_extras(&raw, &words, &words, &extras);
        assert!(ok.problems.is_empty());
        assert_eq!(ok.output.unwrap().sorting.unwrap().len(), 2);
        raw.sorting[1].words = vec!["waste".into()];
        assert!(evaluate_extras(&raw, &words, &words, &extras)
            .output
            .is_none());
    }
}
