//! 單字學習單 (#642): what the two calls write for each word, and the rules the code holds it
//! to. A word never leaves the sheet: what fails here is only left out of its activity.

use serde::Deserialize;
use serde_json::{json, Value};

use super::Eval;
use crate::ai::schema::{enum_of, nullable, obj, s_max, strings_max};
use crate::text::{clean_markup, collapse_ws, contains_cjk};
use crate::vocabulary::{self, inflection_candidates, Lexicon};
use crate::word_family::{self, NOT_INFLECTED};
use crate::worksheet::key_vocab::{listed_pos_of, resolve_pos};
use crate::worksheet::words::POS_SET;
use crate::worksheet::WordExtra;

/// The place to write in a form sentence.
pub const BLANK: &str = "______";
pub const MAX_FAMILY: usize = 3;
pub const DEFINITION_WORDS: usize = 15;
pub const TOPIC_WORDS: usize = 15;
pub const MEANING_ZH_CHARS: usize = 20;
const CHOICE_WORDS: usize = 12;
const SENTENCE_WORDS: usize = 40;

// ---------------------------------------------------------------- finding a word in a text

/// The words of `text` with their place (bytes), in lower case.
fn tokens(text: &str) -> Vec<(usize, usize, String)> {
    let inside = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-');
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (inside(c), start) {
            (true, None) => start = Some(i),
            (false, Some(from)) => {
                let raw = &text[from..i];
                let word = raw.trim_matches(|c| matches!(c, '\'' | '’' | '-'));
                if !word.is_empty() {
                    let at = from + raw.find(word).unwrap_or(0);
                    out.push((at, at + word.len(), word.to_lowercase().replace('’', "'")));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Whether `token` of a text is `word` or one of its inflected forms (wasted, gave).
fn same_word(token: &str, word: &str) -> bool {
    let inflected = |a: &str, b: &str| {
        !NOT_INFLECTED.contains(&a) && inflection_candidates(a, false).iter().any(|c| c == b)
    };
    token == word
        || token.strip_suffix("'s") == Some(word)
        || inflected(token, word)
        // The teacher may give an inflected form (wasted) of the article's word.
        || (word.len() >= 5 && inflected(word, token))
}

/// Where `word` (or a phrase) first stands in `text`, in any of its forms.
pub fn find_form(text: &str, word: &str) -> Option<(usize, usize)> {
    let parts: Vec<String> = word
        .split_whitespace()
        .map(|w| w.to_lowercase().replace('’', "'"))
        .collect();
    if parts.is_empty() {
        return None;
    }
    tokens(text).windows(parts.len()).find_map(|w| {
        w.iter()
            .zip(&parts)
            .all(|((_, _, t), p)| same_word(t, p))
            .then(|| (w[0].0, w[w.len() - 1].1))
    })
}

/// Whether any of `words` stands in `text` in any form.
pub fn has_any_form<S: AsRef<str>>(text: &str, words: &[S]) -> bool {
    words.iter().any(|w| find_form(text, w.as_ref()).is_some())
}

/// Lower case, single spaces, straight apostrophes: what 「copied, case and spacing aside」
/// compares.
fn flat(text: &str) -> String {
    collapse_ws(&text.replace('’', "'")).to_lowercase()
}

/// Whether `piece` stands in `text` as whole words.
fn copied_from(piece: &str, text: &str) -> bool {
    let (piece, text) = (flat(piece), flat(text));
    !piece.is_empty()
        && text.match_indices(&piece).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + piece.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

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
    pub clue_en: String,
    pub choices: Vec<String>,
    pub answer: String,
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

/// One word after the checks: `None` for what did not pass.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CleanWord {
    pub pos: String,
    pub definition_en: Option<String>,
    pub meaning_zh: Option<String>,
    /// The article's sentence, else the new one Manna wrote (`ai_sentence`).
    pub sentence: Option<String>,
    pub ai_sentence: bool,
    pub clue: Option<String>,
    /// Three meanings and the right one.
    pub choices: Option<(Vec<String>, String)>,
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
            || self.choices.is_some()
            || self.collocation.is_some()
            || self.topic.is_some()
            || self.model_sentence.is_some()
    }
}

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
        ("clue_en", s_max(120)),
        (
            "choices",
            json!({ "type": "array", "items": s_max(100), "minItems": 3, "maxItems": 3 }),
        ),
        ("answer", s_max(100)),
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

fn tidy(text: &str) -> String {
    collapse_ws(&clean_markup(text))
}

/// `text` when it is English of at most `words` words.
fn english(text: &str, words: usize) -> Option<String> {
    let t = tidy(text);
    let fits = !t.is_empty()
        && !contains_cjk(&t)
        && t.chars().any(|c| c.is_ascii_alphabetic())
        && t.split_whitespace().count() <= words;
    fits.then_some(t)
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

    match &facts.sentence {
        Some(s) => out.sentence = Some(s.clone()),
        None => {
            out.sentence = english(&raw.context_sentence, SENTENCE_WORDS)
                .filter(|s| find_form(s, word).is_some());
            out.ai_sentence = out.sentence.is_some();
            if out.sentence.is_none() {
                bad("文章沒有這個字，context_sentence 要寫一句用到它的英文句子。");
            }
        }
    }
    if let Some(sentence) = &out.sentence {
        let clue = tidy(&raw.clue_en)
            .trim_end_matches(['.', ',', ';', '!', '?'])
            .to_string();
        if copied_from(&clue, sentence) && find_form(&clue, word).is_none() {
            out.clue = Some(clue);
        } else {
            bad("clue_en 要逐字抄自那一句話，而且不是這個字本身。");
        }

        let choices: Vec<String> = raw
            .choices
            .iter()
            .filter_map(|c| english(c.trim_end_matches(['.', ' ']), CHOICE_WORDS))
            .collect();
        let distinct = choices
            .iter()
            .enumerate()
            .all(|(i, c)| !choices[..i].iter().any(|o| flat(o) == flat(c)));
        let answer = flat(raw.answer.trim_end_matches(['.', ' ']));
        let right = choices.iter().find(|c| flat(c) == answer).cloned();
        let gives_away = choices
            .iter()
            .any(|c| has_any_form(c, taught) || has_any_form(c, &forms));
        match right {
            Some(right) if choices.len() == 3 && distinct && !gives_away => {
                out.choices = Some((choices, right));
            }
            _ => bad(
                "choices 要剛好 3 個不同的簡短英文意思，answer 是其中一個；選項不可以出現要教的字或詞族。",
            ),
        }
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
/// sheet: no choice may show one of them.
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
    let mut words = words;
    let rights: Vec<(usize, String)> = words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| Some((i, flat(&w.choices.as_ref()?.1))))
        .collect();
    for (i, word) in words.iter_mut().enumerate() {
        let gives = word.choices.as_ref().is_some_and(|(choices, _)| {
            choices
                .iter()
                .any(|c| rights.iter().any(|(j, r)| *j != i && flat(c) == *r))
        });
        if gives {
            word.choices = None;
            problems.push(format!(
                "{}：choices 不可以用到另一個字的正確答案。",
                asked[i].word
            ));
        }
    }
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
            clue_en: "a lot of food".into(),
            choices: vec!["use badly".into(), "keep safe".into(), "give away".into()],
            answer: "Use badly.".into(),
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
        assert_eq!(w.choices.unwrap().1, "use badly");
        assert_eq!(w.collocation.as_deref(), Some("waste a lot of food"));
        assert_eq!(w.topic.as_deref(), Some("something you waste at home"));
        assert!(!w.ai_sentence);
    }

    #[test]
    fn what_breaks_a_rule_is_left_out() {
        let mut raw = good();
        raw.definition_en = "to be wasteful".into();
        raw.meaning_zh = "waste".into();
        raw.clue_en = "waste a lot".into();
        raw.choices[1] = "protect things".into();
        raw.form_sentence = "Wasting is ______.".into();
        raw.collocation = Some("waste much time".into());
        raw.model_sentence = "I like food.".into();
        let (w, problems) = check(raw, Some(SENTENCE));
        assert_eq!(w.definition_en, None);
        assert_eq!(w.meaning_zh, None);
        assert_eq!(w.clue, None);
        assert_eq!(w.choices, None);
        assert_eq!(w.form, None);
        assert_eq!(w.collocation, None);
        assert_eq!(w.model_sentence, None);
        assert_eq!(problems.len(), 7, "{problems:?}");
    }

    #[test]
    fn a_word_the_article_lacks_needs_a_new_sentence() {
        let mut raw = good();
        raw.collocation = None;
        raw.context_sentence = "Do not waste your time.".into();
        raw.clue_en = "your time".into();
        let (w, problems) = check(raw, None);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(w.ai_sentence);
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
