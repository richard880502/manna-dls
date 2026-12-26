//! Step (e): scaffolds (steps, frames, hints, word banks).

use super::supports::push_new;
use super::{
    clean, clean_all, contains_answer, has_blank_marker, hint_gives_away, mentions_frame,
    repeated_frame_end, split_frames, starter_frame, Eval, Tally, CHECK_STEPS_GROUNDED,
    CHECK_STEPS_MATCH,
};
use crate::text::clip_chars;
use crate::text::english_only;
use crate::worksheet::schemas::{RawScaffoldSet, RawScaffolds, TARGET_WARMUP};
use crate::worksheet::{
    INSTRUCTIONAL_KINDS, KIND_FRAMES, KIND_STEPS, PROCEDURAL_KINDS, VERBAL_KINDS,
};

// ---------------------------------------------------------------- (e) scaffolds

pub struct ScaffoldsCtx<'a> {
    /// `warm_up` and the block ids scaffolds were asked for.
    pub targets: &'a [String],
    /// Reference answers of the main tasks: none of them may appear in a scaffold.
    pub answers: &'a [String],
    /// The questions of each target, in the order the prompt numbers them: where a sentence
    /// frame of its own may go (an empty list: none is accepted, as in the SOP's step 5).
    pub items: &'a [TargetItems],
    /// Whether every question in `items` must have a sentence frame of its own: the teacher
    /// ticked 句型框架 or no kind of support ([`crate::worksheet::assemble::frames_wanted`]).
    /// Every question is shared aloud (issue #272), so one left without a frame asks for the
    /// repair call.
    pub frames_required: bool,
}

/// The questions of one target as the scaffolds step numbers them (1, 2 …).
#[derive(Debug, Clone, PartialEq)]
pub struct TargetItems {
    pub target: String,
    /// (answer format, reference answer) of each question.
    pub items: Vec<(String, String)>,
    /// The prompt of each question, in the same order as `items` (empty when unknown, as in the
    /// SOP's step 5).
    pub prompts: Vec<String>,
    /// Whether this target's questions ask for a comparison: a 比較資訊 block, or a prompt or
    /// reference answer that compares (#584).
    pub compares: bool,
    /// The content words of what this target's steps serve: its questions, answers and evidence
    /// (a warm-up's questions and key words), the details a step may use (#584).
    pub words: Vec<String>,
}

/// Most characters of a question's own sentence frame.
pub const ITEM_FRAME_CHARS: usize = 600;

/// Most characters of a hint under a question.
pub const ITEM_HINT_CHARS: usize = 200;

/// A hint for one question as the model wrote it (a guiding prompt that points at where to
/// look or what to think about, phrased as a hint): plain English, short, no answer in it, and
/// no sentence frame (a blank to fill, 「Use the frame: …」): that is the question's frame
/// (issue #272). It narrows the search without giving the answer away: no exact place, length,
/// part of speech or word of the answer ([`hint_gives_away`], issue #289).
pub fn item_hint(raw: &str, answer: &str) -> Result<String, String> {
    let text = clean(raw);
    if text.is_empty() {
        return Err("提示是空的".to_string());
    }
    if !english_only(&text) {
        return Err("提示含有中文；只能用英文".to_string());
    }
    if has_blank_marker(&text) || mentions_frame(&text) || starter_frame(&text).is_some() {
        return Err(
            "提示裡寫了句型框架（「Start with: …」這種句首也算）；提示只寫線索（去哪裡找、注意什麼），要學生填空或照著開頭的句型寫在這一題的句型框架"
                .to_string(),
        );
    }
    if text.chars().count() > ITEM_HINT_CHARS {
        return Err(format!("提示太長（最多 {ITEM_HINT_CHARS} 字）"));
    }
    if contains_answer(&text, answer) {
        return Err("提示直接寫出了參考答案".to_string());
    }
    if let Some(why) = hint_gives_away(&text, answer) {
        return Err(format!(
            "{why}；提示只能縮小範圍（例如在哪一段）或提醒策略，推理要留給學生"
        ));
    }
    Ok(text)
}

/// A question's own sentence frame as the model wrote it: plain English with at least one
/// `___` blank, not a direction, not a copy of the answer. `Err` says what is wrong (in the
/// teacher's words, for the repair call).
pub fn item_frame(raw: &str, answer: &str) -> Result<String, String> {
    let text = clean(raw);
    if text.is_empty() {
        return Err("句型框架是空的".to_string());
    }
    if !english_only(&text) {
        return Err("句型框架含有中文；只能用英文".to_string());
    }
    if !has_blank_marker(&text) {
        return Err("句型框架沒有空格 ___，學生沒有東西可以填".to_string());
    }
    if text.chars().count() > ITEM_FRAME_CHARS {
        return Err(format!("句型框架太長（最多 {ITEM_FRAME_CHARS} 字）"));
    }
    if contains_answer(&text, answer) {
        return Err("句型框架直接寫出了參考答案".to_string());
    }
    let (_, directions) = split_frames(std::slice::from_ref(&text));
    if directions.len() > 1 {
        return Err("句型框架裡寫了作答步驟；只寫有空格的句子".to_string());
    }
    Ok(text)
}

pub(super) const SCAFFOLD_CHECKS: [&str; 8] = [
    "targets_match_blocks_and_warmup",
    "each_target_has_procedural",
    "kinds_from_spec_sets",
    "english_only",
    "no_answer_leak",
    "supports_wellformed",
    super::CHECK_STEPS_MATCH,
    CHECK_STEPS_GROUNDED,
];

/// Most steps a procedural scaffold of the scaffolds step keeps once directions written in a
/// sentence-frame box have joined it.
const MAX_STEPS_WITH_DIRECTIONS: usize = 8;

/// Whether what follows a gloss is a word (or a blank, or something in brackets), which needs a
/// space before it; punctuation does not.
pub(super) fn word_follows(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_alphanumeric() || "_(（“‘".contains(c))
}

/// `text` without its parenthesised Chinese glosses ("routine (常規)", "routine（常規）"), when
/// that leaves English only; `None` when there is Chinese elsewhere too. The words on both sides
/// of a gloss stay apart (「badges(徽章)are」, #689).
pub fn without_cjk_glosses(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find(['(', '（']) {
        let after = &rest[open..];
        let close = after.find([')', '）'])?;
        let inner = &after[after.chars().next()?.len_utf8()..close];
        out.push_str(&rest[..open]);
        rest = &after[close + after[close..].chars().next()?.len_utf8()..];
        if english_only(inner) {
            out.push_str(&after[..after.len() - rest.len()]);
        } else {
            // Drop the space before the gloss too.
            while out.ends_with(' ') {
                out.pop();
            }
            if word_follows(rest) {
                out.push(' ');
            }
        }
    }
    out.push_str(rest);
    let out = out.trim().to_string();
    (!out.is_empty() && english_only(&out)).then_some(out)
}

/// A target id the way the model may spell it: "warm_up", "Warm-up" and "warmup" are one,
/// as are "B1", "b1" and "[B1]".
fn target_key(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The requested target the model meant, if any.
pub fn canonical_target(written: &str, targets: &[String]) -> Option<String> {
    let key = target_key(written);
    targets
        .iter()
        .find(|t| !key.is_empty() && target_key(t) == key)
        .cloned()
}

pub fn evaluate_scaffolds(raw: &RawScaffolds, ctx: &ScaffoldsCtx<'_>) -> Eval<Vec<RawScaffoldSet>> {
    let mut t = Tally::new(SCAFFOLD_CHECKS);
    let mut sets: Vec<RawScaffoldSet> = Vec::new();
    for s in &raw.scaffolds {
        let written = s.target.trim().to_string();
        let target = match canonical_target(&written, ctx.targets) {
            Some(target) => target,
            // The prompt names the warm-up's target even when the warm-up failed and was not
            // sent: a set for it is simply not needed.
            None if target_key(&written) == target_key(TARGET_WARMUP) => {
                t.fixed(
                    "targets_match_blocks_and_warmup",
                    format!("這次沒有暖身，不需要 target「{written}」。"),
                    "拿掉這一筆",
                );
                continue;
            }
            None => {
                t.fail(
                    "targets_match_blocks_and_warmup",
                    format!(
                        "target「{written}」不在要設計的區塊裡；只能用：{}。",
                        ctx.targets.join("、")
                    ),
                    "拿掉這一筆",
                );
                continue;
            }
        };
        if sets.iter().any(|x| x.target == target) {
            t.fixed(
                "targets_match_blocks_and_warmup",
                format!("target「{target}」重複了。"),
                "只留第一筆",
            );
            continue;
        }
        let mut support =
            |list: &[crate::worksheet::schemas::RawSupport], kinds: &[&str], what: &str| {
                let mut out = Vec::new();
                for sup in list {
                    let mut content = clean(&sup.content_en);
                    // A word bank with Chinese glosses, "behavior (行為), routine (常規)": the
                    // glosses go, the English stays.
                    if !english_only(&content) {
                        if let Some(english) = without_cjk_glosses(&content) {
                            t.fixed(
                                "english_only",
                                format!(
                                    "{target} 的{what}「{}」在括號裡加了中文；鷹架只能用英文。",
                                    sup.kind
                                ),
                                "拿掉括號裡的中文",
                            );
                            content = english;
                        }
                    }
                    if !kinds.contains(&sup.kind.as_str()) {
                        t.fail(
                            "kinds_from_spec_sets",
                            format!("{target} 的{what}種類「{}」不在允許的清單內。", sup.kind),
                            "拿掉這個鷹架",
                        );
                    } else if content.is_empty() || !english_only(&content) {
                        t.fail(
                            "english_only",
                            format!(
                                "{target} 的{what}「{}」含有中文或沒有內容；鷹架只能用英文。",
                                sup.kind
                            ),
                            "拿掉這個鷹架",
                        );
                    } else if ctx.answers.iter().any(|a| contains_answer(&content, a)) {
                        t.fail(
                            "no_answer_leak",
                            format!(
                                "{target} 的{what}「{}」直接寫出了參考答案；鷹架不可以給答案。",
                                sup.kind
                            ),
                            "拿掉這個鷹架",
                        );
                    } else {
                        out.push(crate::worksheet::schemas::RawSupport {
                            kind: sup.kind.clone(),
                            content_en: content,
                        });
                    }
                }
                out.truncate(2);
                out
            };
        let mut verbal = support(&s.verbal, &VERBAL_KINDS, "語言鷹架");
        let instructional = support(&s.instructional, &INSTRUCTIONAL_KINDS, "教學鷹架");
        let directions = frames_without_directions(&target, &mut verbal, &mut t);
        // A sentence starter written as a hint is the question's frame when the teacher wants
        // frames and the question has none; otherwise `item_hint` drops it below (#597).
        let mut all_frames = s.item_frames.clone();
        let mut hints: Vec<(i64, &str)> = Vec::new();
        for h in &s.item_hints {
            let frame = starter_frame(&h.hint_en).filter(|_| {
                ctx.frames_required && !all_frames.iter().any(|f| f.item_no == h.item_no)
            });
            let Some(frame_en) = frame else {
                hints.push((h.item_no, h.hint_en.as_str()));
                continue;
            };
            t.fixed(
                "supports_wellformed",
                format!(
                    "{target} 第 {} 題的提示其實是句型框架（「{}」），移到這一題的句型框架。",
                    h.item_no,
                    clip_chars(&h.hint_en, 80)
                ),
                "移到這一題的句型框架",
            );
            all_frames.push(crate::worksheet::schemas::RawItemFrame {
                item_no: h.item_no,
                frame_en,
            });
        }
        let frames: Vec<(i64, &str)> = all_frames
            .iter()
            .map(|f| (f.item_no, f.frame_en.as_str()))
            .collect();
        let item_frames = per_item(&target, &frames, ctx, &ITEM_FRAMES, &mut t)
            .into_iter()
            .map(
                |(item_no, frame_en)| crate::worksheet::schemas::RawItemFrame { item_no, frame_en },
            )
            .collect();
        if ctx.frames_required {
            frameless_questions(&target, &all_frames, ctx, &mut t);
        }
        let item_hints = per_item(&target, &hints, ctx, &ITEM_HINTS, &mut t);
        let item_hints = hints_that_fit(&target, item_hints, ctx, &mut t)
            .into_iter()
            .map(|(item_no, hint_en)| crate::worksheet::schemas::RawItemHint { item_no, hint_en })
            .collect();
        let mut procedural = Vec::new();
        let this_target = ctx.items.iter().find(|x| x.target == target);
        for p in &s.procedural {
            let mut steps = clean_all(&p.steps_en);
            steps.truncate(5);
            if !PROCEDURAL_KINDS.contains(&p.kind.as_str()) {
                t.fail(
                    "kinds_from_spec_sets",
                    format!("{target} 的程序鷹架種類「{}」不在允許的清單內。", p.kind),
                    "拿掉這個鷹架",
                );
            } else if steps.is_empty() || !steps.iter().all(|s| english_only(s)) {
                t.fail(
                    "english_only",
                    format!("{target} 的程序鷹架含有中文或沒有步驟；steps_en 只能用英文。"),
                    "拿掉這個鷹架",
                );
            } else if steps
                .iter()
                .any(|s| ctx.answers.iter().any(|a| contains_answer(s, a)))
            {
                t.fail(
                    "no_answer_leak",
                    format!("{target} 的程序鷹架步驟裡寫出了參考答案。"),
                    "拿掉這個鷹架",
                );
            } else {
                // Steps ask only for what this block's questions ask (#584).
                if this_target.is_some_and(|x| !x.compares) {
                    steps.retain(|step| {
                        if !super::asks_comparison(step) {
                            return true;
                        }
                        t.fail(
                            CHECK_STEPS_MATCH,
                            format!(
                                "{target} 的程序鷹架步驟「{}」要學生比較，但這一區的題目沒有要求比較；請只重寫這一步，題目不要改。",
                                clip_chars(step, 80)
                            ),
                            "拿掉這一步",
                        );
                        false
                    });
                }
                // A step with a detail none of the block's questions has stays (it may be a
                // paraphrase), but the teacher is asked to confirm it (#584).
                let mut review: Vec<String> = Vec::new();
                if let Some(x) = this_target.filter(|x| !x.words.is_empty()) {
                    for step in &steps {
                        let off = super::ungrounded_words(step, &x.words);
                        if off.is_empty() {
                            continue;
                        }
                        t.fail(
                            CHECK_STEPS_GROUNDED,
                            format!(
                                "{target} 的程序鷹架步驟「{}」提到「{}」，但這一區的題目都沒有；步驟只能用這一區題目裡的細節。請只重寫這一步，題目不要改。",
                                clip_chars(step, 80),
                                off.join("、")
                            ),
                            "",
                        );
                        review.push(step.clone());
                    }
                }
                if !steps.is_empty() {
                    procedural.push(crate::worksheet::schemas::RawProcedure {
                        kind: p.kind.clone(),
                        steps_en: steps,
                        review,
                    });
                }
            }
        }
        procedural.truncate(2);
        if !directions.is_empty() {
            let at = procedural
                .iter()
                .position(|p| p.kind == KIND_STEPS)
                .unwrap_or(0);
            match procedural.get_mut(at) {
                Some(p) => {
                    for d in directions {
                        push_new(&mut p.steps_en, d);
                    }
                    p.steps_en.truncate(MAX_STEPS_WITH_DIRECTIONS);
                }
                None => procedural.push(crate::worksheet::schemas::RawProcedure {
                    kind: KIND_STEPS.to_string(),
                    steps_en: directions
                        .into_iter()
                        .take(MAX_STEPS_WITH_DIRECTIONS)
                        .collect(),
                    review: Vec::new(),
                }),
            }
        }
        if procedural.is_empty() {
            t.fail(
                "each_target_has_procedural",
                format!(
                    "{target} 沒有可用的程序鷹架；每個區塊至少要 1 個，steps_en 列出 2–5 個步驟。"
                ),
                "由程式產生分步指示",
            );
        }
        sets.push(RawScaffoldSet {
            target,
            verbal,
            instructional,
            procedural,
            item_frames,
            item_hints,
        });
    }
    let missing: Vec<&str> = ctx
        .targets
        .iter()
        .filter(|target| !sets.iter().any(|s| &s.target == *target))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        t.fail(
            "targets_match_blocks_and_warmup",
            format!(
                "這些區塊沒有鷹架：{}。每個 target 都要有一筆。",
                missing.join("、")
            ),
            "缺的區塊由程式產生分步指示",
        );
    }
    // Frames the teacher left out are dropped later, so their wording is not worth a repair call.
    if ctx.frames_required {
        let frames: Vec<&str> = sets
            .iter()
            .flat_map(|s| s.item_frames.iter().map(|f| f.frame_en.as_str()))
            .collect();
        if let Some(said) = repeated_frame_end(&frames) {
            t.fail(
                "supports_wellformed",
                format!(
                    "句型框架的開頭或結尾幾乎每一題都一樣（「{}」）：每一題換一種上台真的會說的開頭和結尾，例如開頭 Hi, everyone.／Good morning, everyone.／Let me share my answer.／Here's what we found: …，結尾 Thanks for listening.／That's all from me.／Any questions?。",
                    clip_chars(&said, 60)
                ),
                "",
            );
        }
    }
    let output = if sets.is_empty() { None } else { Some(sets) };
    t.finish(output)
}

/// Questions of `target` the model gave no sentence frame (`written`, before the checks): each
/// is shared aloud, so each needs one (issue #272). Fails `supports_wellformed`, for the repair
/// call; the code adds nothing in their place. A frame that was written but not valid is
/// reported by [`per_item`] instead.
fn frameless_questions(
    target: &str,
    written: &[crate::worksheet::schemas::RawItemFrame],
    ctx: &ScaffoldsCtx<'_>,
    t: &mut Tally,
) {
    let count = ctx
        .items
        .iter()
        .find(|x| x.target == target)
        .map_or(0, |x| x.items.len());
    let missing: Vec<String> = (1..=count)
        .filter(|&n| !written.iter().any(|f| usize::try_from(f.item_no) == Ok(n)))
        .map(|n| n.to_string())
        .collect();
    if !missing.is_empty() {
        t.fail(
            "supports_wellformed",
            format!(
                "{target} 的第 {} 題沒有句型框架：每一題都要上台分享，item_frames 要每一題各給一個（開頭＋這一題的作答句型＋結尾）。",
                missing.join("、")
            ),
            "",
        );
    }
}

/// The hints of `target` that stay: one that asks for a comparison its question does not ask
/// for is dropped and fails the check, for the repair call (#584). Nothing is dropped when the
/// questions' prompts are not known.
fn hints_that_fit(
    target: &str,
    hints: Vec<(i64, String)>,
    ctx: &ScaffoldsCtx<'_>,
    t: &mut Tally,
) -> Vec<(i64, String)> {
    let Some(x) = ctx.items.iter().find(|x| x.target == target) else {
        return hints;
    };
    if x.prompts.is_empty() {
        return hints;
    }
    hints
        .into_iter()
        .filter(|(item_no, hint)| {
            let Some(n) = usize::try_from(*item_no).ok().filter(|n| *n >= 1) else {
                return true;
            };
            let (Some(prompt), Some((_, answer))) = (x.prompts.get(n - 1), x.items.get(n - 1))
            else {
                return true;
            };
            if !super::asks_comparison(hint) || super::question_compares(prompt, answer) {
                return true;
            }
            t.fail(
                CHECK_STEPS_MATCH,
                format!(
                    "{target} 第 {n} 題的提示（「{}」）要學生比較，但這一題沒有要求比較；請只重寫這個提示，題目不要改。",
                    clip_chars(hint, 80)
                ),
                "拿掉這個提示",
            );
            false
        })
        .collect()
}

/// What differs between the per-question frames and hints of a target.
struct PerItem {
    noun: &'static str,
    /// Valid text for the question's answer, or why it is not.
    check: fn(&str, &str) -> Result<String, String>,
}

const ITEM_FRAMES: PerItem = PerItem {
    noun: "句型框架",
    check: item_frame,
};
const ITEM_HINTS: PerItem = PerItem {
    noun: "提示",
    check: item_hint,
};

/// The per-question frames ([`ITEM_FRAMES`]) or hints ([`ITEM_HINTS`]) of one target that may
/// stay, as (question number, text). One for a question that is not there is dropped; so is a
/// second for the same question (the first stays). Any question may have a frame, whatever its
/// format (issue #272). One that is not valid ([`item_frame`], [`item_hint`]) fails
/// `supports_wellformed`, and so asks for the repair call.
fn per_item(
    target: &str,
    raw: &[(i64, &str)],
    ctx: &ScaffoldsCtx<'_>,
    kind: &PerItem,
    t: &mut Tally,
) -> Vec<(i64, String)> {
    let noun = kind.noun;
    let items: &[(String, String)] = ctx
        .items
        .iter()
        .find(|x| x.target == target)
        .map_or(&[], |x| x.items.as_slice());
    let mut out: Vec<(i64, String)> = Vec::new();
    for &(item_no, text) in raw {
        let at = usize::try_from(item_no)
            .ok()
            .filter(|n| (1..=items.len()).contains(n));
        let Some(n) = at else {
            if !items.is_empty() {
                t.fixed(
                    "supports_wellformed",
                    format!("{target} 沒有第 {item_no} 題，{noun}不能放在那裡。"),
                    &format!("拿掉這個{noun}"),
                );
            }
            continue;
        };
        let (_, answer) = &items[n - 1];
        if out.iter().any(|(no, _)| *no == item_no) {
            t.fixed(
                "supports_wellformed",
                format!("{target} 的第 {n} 題有兩個{noun}。"),
                "只留第一個",
            );
            continue;
        }
        match (kind.check)(text, answer) {
            Ok(text) => out.push((item_no, text)),
            Err(why) => t.fail(
                "supports_wellformed",
                format!(
                    "{target} 第 {n} 題的{noun}（「{}」）有問題：{why}。",
                    clip_chars(text, 80)
                ),
                &format!("拿掉這個{noun}"),
            ),
        }
    }
    out
}

/// A 句型框架 support of the scaffolds step holds frames only. Directions written in it
/// (imperative steps without a blank, 「Identify the topic sentence.」) fail
/// `supports_wellformed` and are returned, to join the target's procedural steps (the block's
/// directions); a 「Use this frame:」 lead goes. A support left without frames is dropped.
fn frames_without_directions(
    target: &str,
    verbal: &mut Vec<crate::worksheet::schemas::RawSupport>,
    t: &mut Tally,
) -> Vec<String> {
    let mut moved = Vec::new();
    for sup in verbal.iter_mut().filter(|s| s.kind == KIND_FRAMES) {
        let (frames, directions) = split_frames(std::slice::from_ref(&sup.content_en));
        if !directions.is_empty() {
            t.fail(
                "supports_wellformed",
                format!(
                    "{target} 的句型框架裡寫了作答步驟（「{}」）：句型框架只寫有空格 ___ 讓學生完成的句子，不要寫步驟或指示；步驟寫在程序鷹架的 steps_en。",
                    clip_chars(&directions.join(" "), 100)
                ),
                "步驟移到這一區的分步指示",
            );
            moved.extend(directions);
        }
        let content = frames.join("\n");
        if content != sup.content_en.trim() {
            sup.content_en = content;
        }
    }
    verbal.retain(|s| !s.content_en.trim().is_empty());
    moved
}

#[cfg(test)]
mod item_frame_tests {
    use super::*;

    use crate::worksheet::schemas::{RawItemFrame, RawItemHint};
    use crate::worksheet::schemas::{RawScaffoldSet, RawScaffolds};

    use crate::worksheet::KIND_STEPS;

    const FRAME: &str = "Hello, everyone. My answer is ___ because ___. Thank you.";
    /// Frames that open and close in their own ways.
    const VARIED: [&str; 3] = [
        "Hi, everyone. The three risks are ___, ___, and ___. Thanks for listening.",
        "Good morning, everyone. I chose ___ because ___. That's all from me.",
        "Let me share my answer. The main reason is ___. Any questions?",
    ];

    #[test]
    fn a_frame_has_a_blank_english_and_no_answer() {
        assert_eq!(item_frame(FRAME, "").unwrap(), FRAME);
        assert!(item_frame("Say your answer in a full sentence.", "")
            .unwrap_err()
            .contains("空格"));
        assert!(item_frame("我的答案是 ___。", "")
            .unwrap_err()
            .contains("中文"));
        assert!(item_frame("", "").is_err());
        assert!(item_frame(
            "The street was empty because the shops had closed ___.",
            "The street was empty because the shops had closed"
        )
        .unwrap_err()
        .contains("答案"));
        assert!(item_frame(&format!("{FRAME} {}", "x".repeat(700)), "").is_err());
    }

    #[test]
    fn a_hint_gives_clues_and_no_frame() {
        assert!(item_hint("Look at the second stanza.", "").is_ok());
        assert!(item_hint(
            "Look at paragraph 4. Find the words risk, concern, or challenge.",
            ""
        )
        .is_ok());
        // A clue that says 「pattern」 is not a sentence frame.
        for hint in [
            "Follow the pattern in the first row of the table.",
            "Use the pattern in paragraph 3: cause, then effect.",
            "Complete the pattern: -ed verbs.",
        ] {
            assert!(item_hint(hint, "").is_ok(), "{hint}");
        }
        assert!(item_hint("提示", "").is_err());
        // Issue #597: a sentence starter written as the hint is a frame too.
        assert!(item_hint("Start with: The writer …", "")
            .unwrap_err()
            .contains("句型框架"));
        assert!(item_hint("Start with the first paragraph.", "").is_ok());
        // Issue #272: the frame was written as the hint.
        for frame in [
            "Use the frame: The three risks are ___, ___, and ___.",
            "The three risks are ______.",
            "Try this sentence starter to answer.",
            "Use the sentence pattern from the box.",
        ] {
            assert!(
                item_hint(frame, "").unwrap_err().contains("句型框架"),
                "{frame}"
            );
        }
    }

    #[test]
    fn a_hint_narrows_the_search_without_giving_the_answer_away() {
        // Issue #289: these pointed at the answer instead of leaving the reasoning.
        for (hint, answer) in [
            (
                "Read the word immediately before professor in P3-P4.",
                "psychology",
            ),
            (
                "The blank needs a two-word phrase that introduces the source of the information.",
                "According to",
            ),
            (
                "Check the adjective that describes ability in P8.",
                "limited",
            ),
            (
                "Look for where the writer says according to whom.",
                "According to",
            ),
        ] {
            assert!(item_hint(hint, answer).is_err(), "{hint}");
        }
        // Naming the paragraph or a strategy is fine; a choice letter or True says nothing.
        for (hint, answer) in [
            (
                "Look at paragraph 4. Find the words risk, concern, or challenge.",
                "slower growth",
            ),
            (
                "Check yourself: is the percentage you chose more than half?",
                "B",
            ),
            (
                "Think about what the speaker wants the reader to do.",
                "True",
            ),
        ] {
            assert!(item_hint(hint, answer).is_ok(), "{hint}");
        }
    }

    fn set(frames: &[(i64, &str)], hints: &[(i64, &str)]) -> RawScaffolds {
        RawScaffolds {
            scaffolds: vec![RawScaffoldSet {
                target: "B1".into(),
                verbal: Vec::new(),
                instructional: Vec::new(),
                procedural: vec![crate::worksheet::schemas::RawProcedure {
                    kind: KIND_STEPS.into(),
                    steps_en: vec!["Read.".into(), "Write.".into()],
                    review: Vec::new(),
                }],
                item_frames: frames
                    .iter()
                    .map(|(n, f)| RawItemFrame {
                        item_no: *n,
                        frame_en: (*f).into(),
                    })
                    .collect(),
                item_hints: hints
                    .iter()
                    .map(|(n, h)| RawItemHint {
                        item_no: *n,
                        hint_en: (*h).into(),
                    })
                    .collect(),
            }],
        }
    }

    fn ctx_items() -> Vec<TargetItems> {
        vec![TargetItems {
            target: "B1".into(),
            items: vec![
                ("簡答題".into(), "Because it rained.".into()),
                ("選擇題".into(), "B".into()),
                ("段落寫作".into(), "".into()),
            ],
            prompts: vec![
                "Why did the match stop?".into(),
                "Which word is a noun?".into(),
                "Write about your weekend.".into(),
            ],
            compares: false,
            words: super::super::target_words(&[
                "Why did the match stop?",
                "Because it rained.",
                "Which word is a noun?",
                "Write about your weekend.",
            ]),
        }]
    }

    fn run_with(raw: &RawScaffolds, frames_required: bool) -> Eval<Vec<RawScaffoldSet>> {
        let items = ctx_items();
        evaluate_scaffolds(
            raw,
            &ScaffoldsCtx {
                targets: &["B1".to_string()],
                answers: &[],
                items: &items,
                frames_required,
            },
        )
    }

    fn run(raw: &RawScaffolds) -> Eval<Vec<RawScaffoldSet>> {
        run_with(raw, true)
    }

    #[test]
    fn procedural_steps_and_hints_that_compare_need_a_question_that_compares() {
        let mut raw = set(
            &[],
            &[
                (1, "Use whereas to compare the two."),
                (2, "Look at the text."),
            ],
        );
        raw.scaffolds[0].procedural[0].steps_en = vec![
            "Read.".into(),
            "Join the two eclipses with whereas.".into(),
            "Write.".into(),
        ];
        let e = run_with(&raw, false);
        assert!(e.needs_repair(), "{:?}", e.results);
        assert!(
            e.results
                .iter()
                .any(|r| r.name == CHECK_STEPS_MATCH && !r.passed),
            "{:?}",
            e.results
        );
        let out = e.output.expect("a set is kept");
        assert_eq!(out[0].procedural[0].steps_en, vec!["Read.", "Write."]);
        let hints: Vec<i64> = out[0].item_hints.iter().map(|h| h.item_no).collect();
        assert_eq!(hints, vec![2]);
        assert!(e.repairs.iter().any(|r| r.contains("拿掉這一步")));
        assert!(e.repairs.iter().any(|r| r.contains("拿掉這個提示")));

        // A comparing question keeps both.
        let mut items = ctx_items();
        items[0].compares = true;
        items[0].prompts[0] = "Compare the two eclipses.".into();
        let e = evaluate_scaffolds(
            &raw,
            &ScaffoldsCtx {
                targets: &["B1".to_string()],
                answers: &[],
                items: &items,
                frames_required: false,
            },
        );
        assert!(
            e.results
                .iter()
                .any(|r| r.name == CHECK_STEPS_MATCH && r.passed),
            "{:?}",
            e.results
        );
        let out = e.output.expect("a set is kept");
        assert_eq!(out[0].procedural[0].steps_en.len(), 3);
        assert_eq!(out[0].item_hints.len(), 2);
    }

    #[test]
    fn a_warm_up_step_with_a_detail_its_questions_lack_stays_for_the_teacher() {
        let items = vec![TargetItems {
            target: "warm_up".into(),
            items: Vec::new(),
            prompts: vec!["What can people grow in a rooftop garden?".into()],
            compares: false,
            words: super::super::target_words(&[
                "What can people grow in a rooftop garden?",
                "garden",
            ]),
        }];
        let mut raw = set(&[], &[]);
        raw.scaffolds[0].target = "warm_up".into();
        raw.scaffolds[0].procedural[0].steps_en = vec![
            "Find the names of the birds.".into(),
            "Talk about the garden.".into(),
        ];
        let e = evaluate_scaffolds(
            &raw,
            &ScaffoldsCtx {
                targets: &["warm_up".to_string()],
                answers: &[],
                items: &items,
                frames_required: false,
            },
        );
        assert!(
            e.results
                .iter()
                .any(|r| r.name == CHECK_STEPS_GROUNDED && !r.passed),
            "{:?}",
            e.results
        );
        let out = e.output.expect("a set is kept");
        assert_eq!(out[0].procedural[0].steps_en.len(), 2);
        assert_eq!(
            out[0].procedural[0].review,
            vec!["Find the names of the birds."]
        );
    }

    #[test]
    fn every_question_takes_a_frame_whatever_its_format() {
        let e = run(&set(
            &[
                (1, VARIED[0]),
                (2, VARIED[1]),
                (3, VARIED[2]),
                (9, FRAME),
                (1, FRAME),
            ],
            &[(2, "Look at paragraph 2."), (2, "Again.")],
        ));
        assert!(!e.needs_repair(), "{:?}", e.problems);
        let s = &e.output.unwrap()[0];
        let nos: Vec<i64> = s.item_frames.iter().map(|f| f.item_no).collect();
        assert_eq!(nos, [1, 2, 3], "the 選擇題 keeps its frame too");
        assert_eq!(s.item_frames[0].frame_en, VARIED[0], "the first one stays");
        assert_eq!(s.item_hints.len(), 1);
        assert_eq!(s.item_hints[0].hint_en, "Look at paragraph 2.");
    }

    #[test]
    fn a_question_without_a_frame_is_sent_back() {
        let e = run(&set(&[(1, VARIED[0]), (3, VARIED[2])], &[]));
        assert!(e.needs_repair());
        assert!(
            e.problems
                .iter()
                .any(|p| p.contains("B1 的第 2 題沒有句型框架")),
            "{:?}",
            e.problems
        );
        // The frames that are there stay; nothing is made up for the second question.
        let nos: Vec<i64> = e.output.unwrap()[0]
            .item_frames
            .iter()
            .map(|f| f.item_no)
            .collect();
        assert_eq!(nos, [1, 3]);

        // Frames the teacher left out (other kinds of support ticked) are not asked for.
        let e = run_with(&set(&[], &[]), false);
        assert!(!e.needs_repair(), "{:?}", e.problems);
    }

    #[test]
    fn a_frame_written_as_a_hint_is_sent_back_and_dropped() {
        let e = run(&set(
            &VARIED
                .iter()
                .enumerate()
                .map(|(k, f)| (k as i64 + 1, *f))
                .collect::<Vec<_>>(),
            &[(1, "Use the frame: The three risks are ___, ___, and ___.")],
        ));
        assert!(e.needs_repair());
        assert!(e.problems[0].contains("第 1 題的提示"), "{:?}", e.problems);
        assert!(e.output.unwrap()[0].item_hints.is_empty());
    }

    #[test]
    fn frames_that_all_open_or_close_alike_are_sent_back() {
        let e = run(&set(&[(1, FRAME), (2, FRAME), (3, VARIED[2])], &[]));
        assert!(e.needs_repair());
        assert!(
            e.problems
                .iter()
                .any(|p| p.contains("「Hello, everyone.」")),
            "{:?}",
            e.problems
        );
        assert_eq!(e.output.unwrap()[0].item_frames.len(), 3, "the frames stay");

        let same_end = [
            "Hi, everyone. My answer is ___. Thank you.",
            "Good morning. I think ___. Thank you.",
            "Let me share. The reason is ___. Any questions?",
        ];
        let e = run(&set(
            &same_end
                .iter()
                .enumerate()
                .map(|(k, f)| (k as i64 + 1, *f))
                .collect::<Vec<_>>(),
            &[],
        ));
        assert!(
            e.problems.iter().any(|p| p.contains("「Thank you.」")),
            "{:?}",
            e.problems
        );
    }

    #[test]
    fn repeated_openings_are_not_checked_when_frames_are_left_out() {
        let e = run_with(&set(&[(1, FRAME), (2, FRAME), (3, FRAME)], &[]), false);
        assert!(
            !e.problems.iter().any(|p| p.contains("開頭或結尾")),
            "{:?}",
            e.problems
        );
    }

    #[test]
    fn a_frame_without_a_blank_is_sent_back_and_dropped() {
        let e = run_with(&set(&[(1, "Say it in a sentence.")], &[]), false);
        assert!(e.needs_repair());
        assert!(e.problems[0].contains("第 1 題"), "{:?}", e.problems);
        assert!(e.output.unwrap()[0].item_frames.is_empty());
    }

    #[test]
    fn a_starter_hint_moves_into_the_frame_of_a_question_without_one() {
        let raw = set(&[], &[(1, "Start with: The writer …")]);
        let e = run_with(&raw, true);
        assert!(
            e.repairs.iter().any(|r| r.contains("移到這一題的句型框架")),
            "{:?}",
            e.repairs
        );
        assert!(
            !e.problems.iter().any(|p| p.contains("第 1 題沒有句型框架")),
            "{:?}",
            e.problems
        );
        let s = &e.output.unwrap()[0];
        let frames: Vec<(i64, &str)> = s
            .item_frames
            .iter()
            .map(|f| (f.item_no, f.frame_en.as_str()))
            .collect();
        assert_eq!(frames, vec![(1, "The writer ___.")]);
        assert!(s.item_hints.iter().all(|h| h.item_no != 1));
    }

    #[test]
    fn a_starter_hint_is_dropped_when_frames_are_not_wanted() {
        let raw = set(&[], &[(1, "Start with: The writer …")]);
        let e = run_with(&raw, false);
        assert!(e.needs_repair(), "{:?}", e.results);
        assert!(
            e.results
                .iter()
                .any(|r| r.name == "supports_wellformed" && !r.passed),
            "{:?}",
            e.results
        );
        let s = &e.output.unwrap()[0];
        assert!(s.item_frames.is_empty());
        assert!(s.item_hints.is_empty());
    }

    #[test]
    fn a_starter_hint_is_dropped_when_the_question_has_a_frame() {
        let raw = set(&[(1, FRAME)], &[(1, "Start with: The writer …")]);
        let e = run_with(&raw, true);
        assert!(e.needs_repair(), "{:?}", e.results);
        let s = &e.output.unwrap()[0];
        let frames: Vec<&str> = s.item_frames.iter().map(|f| f.frame_en.as_str()).collect();
        assert_eq!(frames, vec![FRAME]);
        assert!(s.item_hints.is_empty());
    }

    #[test]
    fn the_sop_step_takes_no_frames() {
        let raw = set(&[(1, FRAME)], &[(1, "Look.")]);
        let e = evaluate_scaffolds(
            &raw,
            &ScaffoldsCtx {
                targets: &["B1".to_string()],
                answers: &[],
                items: &[],
                frames_required: false,
            },
        );
        assert!(!e.needs_repair());
        let s = &e.output.unwrap()[0];
        assert!(s.item_frames.is_empty() && s.item_hints.is_empty());
    }
}
