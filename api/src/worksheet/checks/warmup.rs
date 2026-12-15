//! Step (d): the warm-up.

use super::{checked_bloom, clean, clean_prompt, Eval, Tally};
use crate::text::{clip_chars, english_only, is_verbatim, tokenize};
use crate::worksheet::schemas::RawWarmup;
use crate::worksheet::Bloom;
use crate::worksheet::{student_tasks, ANSWER_FORMATS, FMT_CHOICE, FMT_MATCHING, FMT_SHORT};
use std::collections::HashSet;
use std::sync::LazyLock;

// ---------------------------------------------------------------- (d) warm-up

/// A word the model may pick as a key word: found in the material by the code, with its level
/// from the word list (never from the model).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub word: String,
    pub level: Option<u8>,
    pub paragraph_no: i64,
    /// The sentence of the material the word appears in.
    pub sentence: String,
    /// The parts of speech the word list prints for it (`n./v.`); "" when unlisted.
    pub pos: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanActivity {
    pub title: String,
    pub instructions: String,
    pub prompts: Vec<(String, Bloom)>,
    pub student_tasks: Vec<String>,
    pub answer_format: Option<String>,
    pub purpose_zh: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanWord {
    pub word: String,
    pub level: Option<u8>,
    pub definition: String,
    /// Part of speech in the context sentence, one of `words::POS_SET` or "".
    pub pos: String,
    /// Traditional Chinese meaning; "" when the model gave none that could be used.
    pub meaning_zh: String,
    pub context: String,
    pub paragraph_no: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanWarmup {
    pub activities: Vec<CleanActivity>,
    pub words: Vec<CleanWord>,
}

pub struct WarmupCtx<'a> {
    /// The material's title: its words tie a question to the text as well.
    pub title: &'a str,
    pub paragraphs: &'a [String],
    pub candidates: &'a [Candidate],
    pub vocab_count: usize,
}

const WARMUP_CHECKS: [&str; 6] = [
    "background_1_2_activities",
    "english_only",
    "labels_from_spec_sets",
    "vocab_only_from_candidates",
    "context_sentence_verbatim",
    "background_on_topic",
];

/// Words a warm-up question uses whatever the text is about: they do not tie it to the text.
/// Run through [`tokenize`] like the question, so both have the same stems.
const GENERIC_WORDS: &str = "know knew look find found name think thought where when which who \
    whom why people person thing something anything everything someone anyone everyone write \
    tell talk share listen partner group class classmate read reading text story passage title \
    picture photo ever time make want need good way many much also only really today already \
    down answer question word sentence idea guess like favorite favourite usually often never \
    always first last give take come feel similar situation experience happen happened kind \
    example important different theirs";

static GENERIC: LazyLock<HashSet<String>> =
    LazyLock::new(|| tokenize(GENERIC_WORDS).into_iter().collect());

/// The Latin words of `text` that could tie it to a topic (no stopwords, no generic words).
fn content_words(text: &str) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .filter(|t| t.chars().all(|c| c.is_ascii_alphabetic()) && !GENERIC.contains(t))
        .collect()
}

/// `word` is one of the text's words, or shares its start with one (garden, gardening; roof,
/// rooftop), counting only starts of four letters or more.
fn in_text(word: &str, text_words: &[String]) -> bool {
    text_words.iter().any(|t| {
        t == word
            || (t.len().min(word.len()) >= 4
                && (t.starts_with(word) || word.starts_with(t.as_str())))
    })
}

pub fn evaluate_warmup(raw: &RawWarmup, ctx: &WarmupCtx<'_>) -> Eval<CleanWarmup> {
    let mut t = Tally::new(WARMUP_CHECKS);
    let all_tasks = student_tasks();
    let text_words = content_words(&format!("{} {}", ctx.title, ctx.paragraphs.join(" ")));
    let mut activities = Vec::new();
    for (i, a) in raw.background_activities.iter().enumerate() {
        let name = format!("background_activities 第 {} 個", i + 1);
        let title = clean(&a.title_en);
        let instructions = clean(&a.instructions_en);
        let prompts: Vec<_> = a
            .prompts_en
            .iter()
            .enumerate()
            .filter_map(|(index, prompt)| {
                let text = clean_prompt(&prompt.text);
                let bloom = checked_bloom(
                    prompt.bloom.as_deref(),
                    &format!("{name} 第 {} 題", index + 1),
                    &mut t,
                )?;
                (!text.is_empty()).then_some((text, bloom))
            })
            .collect();
        let english = english_only(&title)
            && english_only(&instructions)
            && prompts.iter().all(|(text, _)| english_only(text));
        if !english || (prompts.is_empty() && instructions.is_empty()) {
            t.fail(
                "english_only",
                format!("{name} 含有中文或沒有內容；題目與指示只能用英文。"),
                "拿掉這個活動",
            );
            continue;
        }
        // #574: a question that shares no word with the text or its title (a bird under a text
        // about a rooftop garden) is most likely about something else. The code cannot be sure,
        // so the question stays and the model is asked once to tie it to the text.
        for (index, (text, _)) in prompts.iter().enumerate() {
            let words = content_words(text);
            if !words.is_empty() && !words.iter().any(|w| in_text(w, &text_words)) {
                t.fail(
                    "background_on_topic",
                    format!(
                        "{name} 第 {} 題「{}」沒有用到文章或標題裡的任何一個詞，看起來和文章的主題無關；暖身題要連到這篇文章：改成和文章有關的題目，並用上文章裡的詞。",
                        index + 1,
                        clip_chars(text, 80)
                    ),
                    "",
                );
            }
        }
        let student_tasks: Vec<String> = a
            .student_tasks
            .iter()
            .filter(|l| all_tasks.contains(&l.as_str()))
            .cloned()
            .collect();
        let format_ok = ANSWER_FORMATS.contains(&a.answer_format.as_str());
        if student_tasks.len() != a.student_tasks.len() || !format_ok {
            t.fail(
                "labels_from_spec_sets",
                format!("{name} 的 student_tasks 或 answer_format 用了清單以外的標籤。"),
                "拿掉清單以外的標籤",
            );
        }
        // A warm-up activity has prompts but no options: as 選擇題 or 配對題 it would print a
        // question with nothing to choose from (real-model run), so it becomes 簡答題.
        let answer_format = format_ok.then(|| {
            if a.answer_format == FMT_CHOICE || a.answer_format == FMT_MATCHING {
                t.fixed(
                    "labels_from_spec_sets",
                    format!(
                        "{name} 的 answer_format 是「{}」，但暖身活動沒有選項。",
                        a.answer_format
                    ),
                    "改成簡答題",
                );
                FMT_SHORT.to_string()
            } else {
                a.answer_format.clone()
            }
        });
        activities.push(CleanActivity {
            title,
            instructions,
            prompts,
            student_tasks,
            answer_format,
            purpose_zh: clean(&a.purpose_zh),
        });
    }
    if activities.is_empty() {
        t.fail(
            "background_1_2_activities",
            "background_activities 需要 1–2 個可用的活動。".to_string(),
            "",
        );
    }
    activities.truncate(2);

    let mut words: Vec<CleanWord> = Vec::new();
    for v in &raw.key_vocabulary {
        let word = v.word.trim();
        let Some(candidate) = ctx
            .candidates
            .iter()
            .find(|c| c.word.eq_ignore_ascii_case(word))
        else {
            t.fail(
                "vocab_only_from_candidates",
                format!("關鍵字「{word}」不在候選字彙清單裡；只能從清單挑，寫法要完全相同。"),
                "拿掉這個字",
            );
            continue;
        };
        if words.iter().any(|w| w.word == candidate.word) {
            continue;
        }
        let definition = clean(&v.student_friendly_definition_en);
        if !english_only(&definition) {
            t.fail(
                "english_only",
                format!("關鍵字「{word}」的解釋含有中文，必須用簡單的英文。"),
                "清空這個字的解釋",
            );
        }
        let sentence = clean(&v.context_sentence);
        let paragraph = usize::try_from(v.paragraph_no)
            .ok()
            .and_then(|p| p.checked_sub(1))
            .and_then(|p| ctx.paragraphs.get(p));
        let verbatim = paragraph.is_some_and(|p| is_verbatim(&sentence, p));
        let (context, paragraph_no) = if verbatim {
            (sentence, Some(v.paragraph_no))
        } else {
            // The code found the word's sentence in the material itself, so this is fully
            // repaired here (gemma drops the quotation marks of dialogue, for one).
            t.fixed(
                "context_sentence_verbatim",
                format!(
                    "關鍵字「{word}」的 context_sentence 不是 [P{}] 的原句；請逐字複製含有這個字的句子。",
                    v.paragraph_no
                ),
                "改用程式在教材中找到的句子",
            );
            (candidate.sentence.clone(), Some(candidate.paragraph_no))
        };
        let meaning_zh = clean(&v.meaning_zh);
        words.push(CleanWord {
            word: candidate.word.clone(),
            level: candidate.level,
            pos: crate::worksheet::key_vocab::resolve_pos(&v.pos, &candidate.pos),
            meaning_zh: if crate::text::contains_cjk(&meaning_zh) {
                meaning_zh
            } else {
                String::new()
            },
            definition: if english_only(&definition) {
                definition
            } else {
                String::new()
            },
            context,
            paragraph_no,
        });
    }
    words.truncate(ctx.vocab_count.max(1));
    let output = if activities.is_empty() && words.is_empty() {
        None
    } else {
        Some(CleanWarmup { activities, words })
    };
    t.finish(output)
}
