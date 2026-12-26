//! 「請 Manna 從文章挑」 (#642): the words of a text worth teaching. The code finds the
//! candidates and their levels with the 大考中心 list; the model only picks among them and says
//! why.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::ai::{key_word_candidates, whole_sentences, MAX_CANDIDATES};
use super::checks::Candidate;
use super::exam_items::is_unfinished;
use super::exam_read::{self, answered_by, whole_stem, ExamRead, Filled};
use super::key_vocab::resolve_pos;
use super::material::Material;
use super::pattern_suggest::{self, Asked, Spec};
use super::words::POS_SET;
use crate::ai::schema::{enum_of, obj, s_max};
use crate::error::AppResult;
use crate::generation::Checked;
use crate::text::{collapse_ws, contains_cjk};
use crate::vocabulary::Lexicon;
use crate::AppState;

pub const KEY: &str = "word_suggestions";
const SCAFFOLD: &str = "SC-WORD-SUGGEST";
const REASON_CHARS: usize = 30;
const REASON_SCHEMA_CHARS: usize = 120;

const MSG_NONE_FOUND: &str = "這篇文章找不到適合教的字，請自己填。";
const MSG_JUDGED: &str = "詞彙題的正解由 AI 判斷，請看過句子再勾選。";
/// After an exam question's right answer, for the model; and its reason when the model gave none.
const ANSWER_MARK: &str = "（詞彙題正解）";
const ANSWER_REASON: &str = "考卷詞彙題的正解。";
const MSG_FAILED: &str = "Manna 這次沒有挑出字，請自己填，或再試一次。";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SuggestedWord {
    pub word: String,
    pub level: Option<u8>,
    pub pos: String,
    /// The sentence of the text the word appears in.
    pub sentence: String,
    pub reason_zh: String,
}

#[derive(Debug, Serialize)]
pub struct Suggestions {
    /// `shown` | `error` | `timeout` | `disabled` | `blocked`
    pub status: &'static str,
    pub message: Option<String>,
    pub words: Vec<SuggestedWord>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPick {
    word: String,
    pos: String,
    reason_zh: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPicks {
    words: Vec<RawPick>,
}

fn suggestion(c: &Candidate, pos: &str, reason_zh: String) -> SuggestedWord {
    SuggestedWord {
        word: c.word.clone(),
        level: c.level,
        pos: resolve_pos(pos, &c.pos),
        sentence: c.sentence.clone(),
        reason_zh,
    }
}

/// A reason for the teacher: collapsed, and counted in wide characters only (CJK letters and
/// full-width punctuation; ASCII is free). At most 30 wide characters is fine. Longer text is
/// cut after the last sentence mark that keeps it within 30, the mark removed; without such a
/// mark the whole text is kept. The bool says whether it was fine.
pub(super) fn reason(raw: &str) -> (String, bool) {
    let text = collapse_ws(raw);
    if !contains_cjk(&text) {
        return (String::new(), false);
    }
    let wide = |s: &str| s.chars().filter(|c| !c.is_ascii()).count();
    if wide(&text) <= REASON_CHARS {
        return (text, true);
    }
    let mut before = 0usize;
    let mut cut: Option<usize> = None;
    for (idx, c) in text.char_indices() {
        if matches!(c, '。' | '，' | '；' | '、') && before <= REASON_CHARS {
            cut = Some(idx);
        }
        if !c.is_ascii() {
            before += 1;
        }
    }
    match cut {
        Some(idx) => (text[..idx].to_string(), false),
        None => (text, false),
    }
}

fn schema(candidates: &[Candidate], n: usize) -> Value {
    let words: Vec<&str> = candidates.iter().map(|c| c.word.as_str()).collect();
    let entry = obj(vec![
        ("word", enum_of(&words)),
        ("pos", enum_of(&POS_SET)),
        ("reason_zh", s_max(REASON_SCHEMA_CHARS)),
    ]);
    obj(vec![(
        "words",
        json!({ "type": "array", "items": entry, "minItems": n, "maxItems": n }),
    )])
}

/// The picks that are candidates, each once, at most `n`.
fn evaluate(raw: &RawPicks, candidates: &[Candidate], n: usize) -> Checked<Vec<SuggestedWord>> {
    let mut out: Vec<SuggestedWord> = Vec::new();
    let mut problems = Vec::new();
    for pick in &raw.words {
        let Some(c) = candidates
            .iter()
            .find(|c| c.word.eq_ignore_ascii_case(pick.word.trim()))
        else {
            problems.push("只能挑候選字。".to_string());
            continue;
        };
        if out.len() == n || out.iter().any(|w| w.word == c.word) {
            continue;
        }
        let (reason, ok) = reason(&pick.reason_zh);
        if !ok {
            problems.push(format!("{}：reason_zh 要是 30 字以內的繁體中文。", c.word));
        }
        out.push(suggestion(c, &pick.pos, reason));
    }
    if out.len() < n {
        problems.push(format!("要剛好挑 {n} 個不同的字。"));
    }
    Checked {
        output: (!out.is_empty()).then_some(out),
        problems,
    }
}

fn max_tokens(n: usize) -> u32 {
    (600 + 120 * n as u32).max(1500)
}

/// What the teacher should know about the words found.
fn notes(words: &[SuggestedWord], count: usize, read: Option<&ExamRead>) -> Option<String> {
    let mut out = Vec::new();
    if words.is_empty() {
        out.push(MSG_NONE_FOUND.to_string());
    } else if words.len() < count {
        let found = words.len();
        out.push(format!(
            "適合的字只找到 {found} 個，比你要的 {count} 個少。"
        ));
    }
    if let Some(read) = read {
        if words
            .iter()
            .any(|w| answered_by(&read.filled, &w.word).is_some())
        {
            out.push(MSG_JUDGED.to_string());
        }
        if read.unsolved > 0 {
            out.push(format!(
                "有 {} 題詞彙題沒有判斷出正解，沒有拿來挑字。",
                read.unsolved
            ));
        }
    }
    (!out.is_empty()).then(|| out.concat())
}

/// The candidates of a text, the right answers of its vocabulary questions first, each with the
/// sentence the teacher sees: a whole one, for a question its whole stem.
fn candidates(
    material: &Material,
    filled: &[Filled],
    lexicon: Option<&Lexicon>,
    count: usize,
) -> Vec<Candidate> {
    // A sentence of a paper with gaps or options in it teaches no word.
    let paragraphs: Vec<String> = material
        .paragraphs
        .iter()
        .map(|p| {
            let mut whole = whole_sentences(&p.text);
            whole.retain(|s| !is_unfinished(s));
            whole.join(" ")
        })
        .collect();
    let (mut out, _) = key_word_candidates(&paragraphs, lexicon, &[], usize::MAX);
    // Stable: the hardest first among the answers too.
    out.sort_by_key(|c| answered_by(filled, &c.word).is_none());
    let answers = out
        .iter()
        .take_while(|c| answered_by(filled, &c.word).is_some())
        .count();
    out.truncate(if answers >= count {
        answers
    } else {
        (count * 3).max(MAX_CANDIDATES)
    });
    for c in &mut out {
        if let Some(q) = answered_by(filled, &c.word) {
            c.sentence = q.sentence.clone();
            continue;
        }
        let Some(p) = usize::try_from(c.paragraph_no - 1)
            .ok()
            .and_then(|i| material.paragraphs.get(i))
        else {
            continue;
        };
        if let Some(stem) = whole_stem(filled, &p.id, &c.sentence) {
            c.sentence = stem.to_string();
        } else if let Some(whole) = whole_sentences(&p.text)
            .into_iter()
            .find(|s| s.contains(c.sentence.as_str()))
        {
            c.sentence = whole;
        }
    }
    out
}

/// The picks with the right answers of the questions first. `all`: every one of them belongs in,
/// also those the model passed over; then its last other words make room.
fn answers_first(
    mut words: Vec<SuggestedWord>,
    candidates: &[Candidate],
    filled: &[Filled],
    all: bool,
    n: usize,
) -> Vec<SuggestedWord> {
    let is_answer = |w: &SuggestedWord| answered_by(filled, &w.word).is_some();
    if all {
        for c in candidates {
            if answered_by(filled, &c.word).is_some() && !words.iter().any(|w| w.word == c.word) {
                words.push(suggestion(c, "", String::new()));
            }
        }
    }
    words.sort_by_key(|w| !is_answer(w));
    words.truncate(n);
    for w in &mut words {
        if w.reason_zh.is_empty() && is_answer(w) {
            w.reason_zh = ANSWER_REASON.to_string();
        }
    }
    words
}

/// The suggestions and the call that made them (`None`: no model was needed).
pub async fn suggest(
    state: &AppState,
    asked: &Asked<'_>,
    request: &str,
    count: usize,
) -> AppResult<(Suggestions, Option<i64>)> {
    // An exam paper: its vocabulary questions as sentences.
    let read = exam_read::read(state, asked.teacher_id, None, asked.material).await?;
    let material = read.as_ref().map_or(asked.material, |r| &r.material);
    let filled: &[Filled] = read.as_ref().map_or(&[], |r| &r.filled);
    let lexicon = crate::vocabulary::active(state).await?;
    let candidates = candidates(material, filled, lexicon.as_deref(), count);
    let shown = |words: Vec<SuggestedWord>| Suggestions {
        status: "shown",
        message: notes(&words, count, read.as_ref()),
        words,
    };
    // As many candidates as asked, or fewer: all of them, without a call.
    if candidates.len() <= count {
        let all = candidates
            .iter()
            .map(|c| suggestion(c, "", String::new()))
            .collect();
        return Ok((
            shown(answers_first(all, &candidates, filled, true, count)),
            None,
        ));
    }
    let listed = candidates
        .iter()
        .map(|c| {
            let level = c
                .level
                .map(|l| format!("（大考中心第 {l} 級）"))
                .unwrap_or_default();
            let answer = answered_by(filled, &c.word).map_or("", |_| ANSWER_MARK);
            format!("- {}{level}{answer}：{}", c.word, c.sentence)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let spec = Spec {
        key: KEY,
        scaffold: SCAFFOLD,
        schema: schema(&candidates, count),
        vars: HashMap::from([
            ("teacher_request", request.to_string()),
            ("candidates", listed),
            ("count", count.to_string()),
        ]),
        passage_label: "挑字的教材",
        fake_context: json!({
            "task": KEY,
            "candidates": candidates.iter().map(|c| c.word.as_str()).collect::<Vec<_>>(),
            "paragraphs": material.paragraphs.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
            "count": count,
        }),
        max_tokens: max_tokens(count),
    };
    let asked = Asked { material, ..*asked };
    let result = pattern_suggest::call(state, &asked, spec, MSG_FAILED, |raw: &RawPicks| {
        evaluate(raw, &candidates, count)
    })
    .await?;
    Ok(match result {
        // What the teacher asked for herself (「只要動詞」) goes before the questions' answers.
        Ok((words, id)) => {
            let all = request.is_empty();
            (
                shown(answers_first(words, &candidates, filled, all, count)),
                Some(id),
            )
        }
        Err((status, message, id)) => {
            let failed = Suggestions {
                status,
                message: Some(message),
                words: Vec::new(),
            };
            (failed, id)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::material::MaterialParagraph;

    fn material(texts: &[&str]) -> Material {
        Material {
            paragraphs: texts
                .iter()
                .enumerate()
                .map(|(i, text)| MaterialParagraph {
                    id: format!("p{}", i + 1),
                    text: text.to_string(),
                })
                .collect(),
            ..Material::default()
        }
    }

    fn filled(paragraph_id: &str, answer: &str, sentence: &str) -> Filled {
        Filled {
            paragraph_id: paragraph_id.to_string(),
            answer: answer.to_string(),
            sentence: sentence.to_string(),
        }
    }

    fn named(words: &[SuggestedWord]) -> Vec<&str> {
        words.iter().map(|w| w.word.as_str()).collect()
    }

    const STEM: &str = "Ben felt confident when he sang. The crowd clapped for his first song.";

    #[test]
    fn right_answers_come_first_with_their_whole_question() {
        let text = [
            "Visitors ______ through beautiful gardens. Travellers rested nearby.",
            STEM,
        ];
        let answers = [filled("p2", "confident", STEM)];
        let found = candidates(&material(&text), &answers, None, 5);
        assert_eq!(found[0].word, "confident");
        assert_eq!(found[0].sentence, STEM);
        // Nothing from the sentence with a gap.
        let words: Vec<&str> = found.iter().map(|c| c.word.as_str()).collect();
        assert_eq!(words, ["confident", "travellers", "clapped"]);
        // Another word of the same question shows the whole question too.
        assert_eq!(found[2].sentence, STEM);
        assert_eq!(found[1].sentence, "Travellers rested nearby.");
        // Enough answers: only those.
        let only = candidates(&material(&text), &answers, None, 1);
        assert_eq!(only.len(), 1);
    }

    #[test]
    fn an_answer_the_model_passed_over_takes_the_last_other_words_place() {
        let answers = [filled("p1", "confident", STEM)];
        let found = candidates(
            &material(&[STEM, "Travellers rested nearby."]),
            &answers,
            None,
            5,
        );
        let picked = |word: &str| {
            let c = found.iter().find(|c| c.word == word).unwrap();
            suggestion(c, "", "好用的字".to_string())
        };
        let model = vec![picked("travellers"), picked("clapped")];
        let words = answers_first(model.clone(), &found, &answers, true, 2);
        assert_eq!(named(&words), ["confident", "travellers"]);
        assert_eq!(words[0].reason_zh, ANSWER_REASON);
        // The teacher's own wish goes first.
        let words = answers_first(model, &found, &answers, false, 2);
        assert_eq!(named(&words), ["travellers", "clapped"]);
    }

    #[test]
    fn a_reason_is_never_cut_inside_a_sentence() {
        let long =
            "這個字在會考和學測都很常出現，學生寫作文描述自己的感受時也常常會用到它，值得先教。";
        let (cut, fine) = reason(long);
        assert!(!fine);
        assert_eq!(cut, "這個字在會考和學測都很常出現");
        // English letters do not count.
        let english = "跟 confident、confidence 和 confidently 是同一家的字，學一個就會三個。";
        assert_eq!(reason(english), (english.to_string(), true));
        let unbroken = "值".repeat(40);
        assert_eq!(reason(&unbroken), (unbroken, false));
        assert_eq!(reason("a good word").0, "");
    }

    #[test]
    fn the_teacher_is_told_what_was_not_found_and_what_the_ai_judged() {
        assert_eq!(notes(&[], 5, None).as_deref(), Some(MSG_NONE_FOUND));
        let found = candidates(&material(&["Travellers rested nearby."]), &[], None, 5);
        let words = [suggestion(&found[0], "", String::new())];
        assert_eq!(notes(&words, 1, None), None);
        assert_eq!(
            notes(&words, 5, None).as_deref(),
            Some("適合的字只找到 1 個，比你要的 5 個少。")
        );
        let read = ExamRead {
            material: Material::default(),
            filled: vec![filled("p1", "travellers", "Travellers rested nearby.")],
            unsolved: 2,
        };
        assert_eq!(
            notes(&words, 1, Some(&read)).as_deref(),
            Some("詞彙題的正解由 AI 判斷，請看過句子再勾選。有 2 題詞彙題沒有判斷出正解，沒有拿來挑字。")
        );
    }
}
