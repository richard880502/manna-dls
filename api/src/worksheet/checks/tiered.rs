//! Differentiated worksheet (T1-T6) levels.

use super::bloom::{
    clean_example, clean_steps, cut_to_count, shared_item, SharedRaw, BLOOM_CHECKS,
    TIERED_EXTRA_CHECKS,
};
use super::word_count;
use super::{
    clean, contains_answer, BloomCtx, CleanBloomItem, CleanBloomLevel, CleanLinking, Eval,
    ObjectiveCopy, Tally,
};
use crate::text::clip_chars;
use crate::worksheet::tiered::{RawLinkingWords, RawTieredLevel, RawVersion};
use crate::worksheet::{ItemTier, Level, FMT_TABLE};

// ---------------------------------------------------------------- 差異化學習單 (T1–T6)

/// The blanks of a cloze or frame line: three underscores or more (「___」).
fn has_blank(s: &str) -> bool {
    s.contains("___") || s.contains("＿＿＿")
}

/// One or two full sentences: four words or more, ending like a sentence (T6).
fn is_full_sentence(s: &str) -> bool {
    let s = s.trim();
    word_count(s) >= 4
        && s.trim_end_matches(['"', '\'', '”', '’', ')'])
            .ends_with(['.', '!', '?'])
}

/// Words of a list: cleaned, empty ones and repeats (any case) dropped, at most `max`.
fn clean_words(list: &[String], max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in list {
        let w = clean(w);
        if !w.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
            out.push(w);
        }
    }
    out.truncate(max);
    out
}

/// Checks one version of a question (T3–T6). Returns `None` when the version is unusable, which
/// drops the question: a question without its three versions is not differentiated.
fn tier_of(
    level: Level,
    raw: &RawVersion,
    format: &str,
    iname: &str,
    t: &mut Tally,
) -> Option<ItemTier> {
    use crate::worksheet::tiered::{
        allowed_kinds, points_to_answer_location, MAX_SUPPORT_LINES, MAX_WORD_BANK,
    };
    use crate::worksheet::SupportKind;
    let vname = format!("{iname}的{}", level.label());
    let Some(kind) = SupportKind::parse(&raw.support_kind) else {
        t.fail(
            "support_forms_by_version",
            format!(
                "{vname} support_kind「{}」不是固定的支持形式。",
                clip_chars(&raw.support_kind, 30)
            ),
            "拿掉這一題",
        );
        return None;
    };
    if !allowed_kinds(level).contains(&kind) {
        t.fail(
            "support_forms_by_version",
            format!(
                "{vname}不能用「{}」；只能用：{}。",
                kind.label(),
                allowed_kinds(level)
                    .iter()
                    .map(|k| k.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            ),
            "拿掉這一題",
        );
        return None;
    }
    let mut support: Vec<String> = Vec::new();
    for line in raw
        .support
        .iter()
        .map(|l| clean(l))
        .filter(|l| !l.is_empty())
    {
        if points_to_answer_location(&line) {
            t.fail(
                "no_answer_location",
                format!(
                    "{vname}的支持「{}」是在指出答案的位置；不可以這樣給提示，請改用克漏字、字庫、句型框架或句首。",
                    clip_chars(&line, 80)
                ),
                "拿掉這一行",
            );
            continue;
        }
        support.push(line);
    }
    support.truncate(MAX_SUPPORT_LINES);
    let mut word_bank = clean_words(&raw.word_bank, MAX_WORD_BANK);
    let mut model_sentence = clean(&raw.model_sentence);
    let malformed = |t: &mut Tally, why: &str| {
        t.fail(
            "support_wellformed",
            format!("{vname}（{}）{why}", kind.label()),
            "拿掉這一題",
        );
    };
    match kind {
        SupportKind::None => {
            if !support.is_empty() || !word_bank.is_empty() {
                t.fixed(
                    "support_wellformed",
                    format!("{vname}選了不給支持，卻寫了支持的內容。"),
                    "清空支持",
                );
            }
            support.clear();
            word_bank.clear();
            model_sentence.clear();
        }
        SupportKind::SentenceStarter => {
            if support.is_empty() {
                malformed(t, "沒有寫出句首。");
                return None;
            }
            if !word_bank.is_empty() {
                t.fixed(
                    "support_wellformed",
                    format!("{vname}只給句首，字庫比句首的支持多。"),
                    "拿掉字庫",
                );
                word_bank.clear();
            }
        }
        SupportKind::WordBank => {
            if word_bank.len() < 2 {
                malformed(t, "word_bank 至少要 2 個字詞。");
                return None;
            }
        }
        SupportKind::SentenceFrame | SupportKind::Cloze => {
            if !support.iter().any(|l| has_blank(l)) {
                malformed(t, "support 要有用 ___ 表示的空格。");
                return None;
            }
            if model_sentence.is_empty() {
                malformed(t, "要先寫出完整的範句（model_sentence），再挖空。");
                return None;
            }
            // T4: the word bank is the words taken out of the model sentence.
            let sentence = model_sentence.to_lowercase();
            let before = word_bank.len();
            word_bank.retain(|w| sentence.contains(&w.to_lowercase()));
            if word_bank.len() < before {
                t.fixed(
                    "support_wellformed",
                    format!("{vname}的字庫有不在範句裡的字詞。"),
                    "只留範句裡的字詞",
                );
            }
            if word_bank.is_empty() {
                malformed(t, "word_bank 要列出從範句挖掉的字詞。");
                return None;
            }
        }
    }
    let answer = clean(&raw.answer);
    if answer.is_empty() {
        t.fail(
            "answers_per_version",
            format!("{vname}沒有參考答案；每個版本都要寫這個版本預期的答案。"),
            "拿掉這一題",
        );
        return None;
    }
    // T6: 一般版 and 進階版 want one or two full sentences (a table or organizer is filled in).
    let open_writing = format != FMT_TABLE && format != crate::worksheet::FMT_ORGANIZER;
    if level != Level::Basic && open_writing && !is_full_sentence(&answer) {
        t.fail(
            "answers_per_version",
            format!(
                "{vname}的參考答案「{}」要是 1–2 個完整的英文句子。",
                clip_chars(&answer, 80)
            ),
            "",
        );
    }
    let scoring = clean(&raw.scoring_zh);
    if scoring.is_empty() {
        t.fail(
            "answers_per_version",
            format!("{vname}沒有評分說明（scoring_zh）。"),
            "",
        );
    }
    Some(ItemTier {
        level,
        support_kind: kind,
        model_sentence,
        support,
        word_bank,
        answer,
        scoring,
    })
}

/// The language function the linking words serve, as printed after 「Linking words for」
/// ("giving reasons"). A function the model could not finish is left out (the line then reads
/// 「Linking words: …」): one with a word in another language, or one that fills all the room the
/// schema gives, which may stop in the middle of a word. With room for 40 characters the model
/// wrote "contrasting interpretations and givingre" and "… and giving理由" (40 each).
pub(super) fn english_function(raw: &str, max_chars: usize) -> String {
    let text = clean(raw);
    let plain = text
        .chars()
        .all(|c| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’' | ',' | '/'));
    if plain && text.chars().count() < max_chars {
        text
    } else {
        String::new()
    }
}

/// Linking words, cumulative per version (T5): each version keeps the words of the one below
/// and adds its own; a word given twice stays at the lower version.
fn linking_of(raw: &RawLinkingWords, t: &mut Tally) -> Option<CleanLinking> {
    use crate::worksheet::tiered::{FUNCTION_CHARS, MAX_LINKING_WORDS};
    let basic = clean_words(&raw.basic, MAX_LINKING_WORDS);
    let fresh = |list: &[String], have: &[String]| -> Vec<String> {
        clean_words(list, MAX_LINKING_WORDS)
            .into_iter()
            .filter(|w| !have.iter().any(|h| h.eq_ignore_ascii_case(w)))
            .collect()
    };
    let mut standard = basic.clone();
    standard.extend(fresh(&raw.standard_more, &basic));
    let mut advanced = standard.clone();
    advanced.extend(fresh(&raw.advanced_more, &standard));
    if advanced.is_empty() {
        return None;
    }
    if basic.is_empty() {
        t.fail(
            "linking_words_graded",
            "linking_words.basic 要先給基礎版最基本的幾個轉折詞，一般版與進階版再往上加。"
                .to_string(),
            "",
        );
    }
    Some(CleanLinking {
        function: english_function(&raw.function, FUNCTION_CHARS),
        basic,
        standard,
        advanced,
    })
}

/// Checks the questions of one level of a 差異化學習單: each question's shared part as for 閱讀理解
/// 題 ([`shared_item`], with 進階版's answer as the one the stem must not give away), then its
/// three versions ([`tier_of`]): a support form each version may use, strictly less support from
/// 基礎版 to 進階版, no hint that points to where the answer is, a cloze or frame cut from a
/// model sentence with its word bank (T4), an answer and a scoring note per version, full
/// sentences above 基礎版 (T6). Then the steps (R5), the example and the linking words (T5).
pub fn evaluate_tiered_level(raw: &RawTieredLevel, ctx: &BloomCtx<'_>) -> Eval<CleanBloomLevel> {
    let mut t = Tally::new(BLOOM_CHECKS.into_iter().chain(TIERED_EXTRA_CHECKS));
    let copy = ObjectiveCopy::new(ctx.objectives, ctx.passage);
    let mut out = CleanBloomLevel::default();
    let no_options: Vec<String> = Vec::new();
    'items: for (ii, it) in raw.items.iter().enumerate() {
        let iname = format!("第 {} 題", ii + 1);
        let shared = SharedRaw {
            answer_format: &it.answer_format,
            prompt: &it.prompt,
            options: &no_options,
            answer: &it.advanced.answer,
            evidence: &it.evidence,
            paragraph_ids: &it.paragraph_ids,
            organizer: it.organizer.as_ref(),
            table: it.table.as_ref(),
            tiered: true,
        };
        let Some((item, paragraph_nos)) = shared_item(shared, &iname, (ctx, &copy), &mut t) else {
            continue;
        };
        let mut tiers: Vec<ItemTier> = Vec::new();
        for level in Level::ALL {
            match tier_of(
                level,
                it.version(level),
                &item.answer_format,
                &iname,
                &mut t,
            ) {
                Some(tier) => tiers.push(tier),
                None => continue 'items,
            }
        }
        let kinds: Vec<_> = tiers.iter().map(|x| x.support_kind).collect();
        if !(kinds[0] > kinds[1] && kinds[1] > kinds[2]) {
            t.fail(
                "support_forms_by_version",
                format!(
                    "{iname}的支持沒有由多到少：基礎版「{}」、一般版「{}」、進階版「{}」。基礎版要最多，進階版最少。",
                    kinds[0].label(),
                    kinds[1].label(),
                    kinds[2].label()
                ),
                "拿掉這一題",
            );
            continue;
        }
        // 一般版 and 進階版 print less support: neither may print the full answer as it.
        for tier in tiers.iter().filter(|x| x.level != Level::Basic) {
            if contains_answer(&tier.support.join(" "), &item.answer) {
                t.fail(
                    "support_wellformed",
                    format!("{iname}的{}支持直接寫出了答案。", tier.level.label()),
                    "拿掉這一題",
                );
                continue 'items;
            }
        }
        out.items.push(CleanBloomItem {
            item,
            paragraph_nos,
            hint: String::new(),
            tiers,
        });
    }
    cut_to_count(&mut out, ctx, &mut t);
    let answers: Vec<String> = out
        .items
        .iter()
        .flat_map(|i| i.tiers.iter().map(|x| x.answer.clone()))
        .collect();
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
    let target = super::bloom::level_target(&out.items);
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
    out.example = clean_example(&raw.example, &answers, &mut t);
    out.linking = linking_of(&raw.linking_words, &mut t);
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
