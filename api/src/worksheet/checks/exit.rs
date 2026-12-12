//! Step (f): the exit ticket.

use super::items::{
    blank_check, choice_rule, frame_check, true_false_check, ChoiceFault, ChoiceRule,
};
use super::objective::objective_check;
use std::collections::HashSet;

use super::{
    checked_bloom, clean, clean_all, clean_prompt, contains_answer, normalize_choice, Eval,
    ObjectiveCopy, Tally, CHECK_NOT_AN_OBJECTIVE,
};
use crate::lesson_text::ExitKind;
use crate::text::{english_only, norm};
use crate::worksheet::schemas::{RawExit, RawExitItem};
use crate::worksheet::{
    exit_kind_from_label, exit_kind_label, student_tasks, ANSWER_FORMATS, FMT_CHOICE,
};

// ---------------------------------------------------------------- (f) exit ticket

pub struct ExitCtx<'a> {
    pub objective_ids: &'a [String],
    /// Prompts of the main tasks: the exit ticket must not repeat them.
    pub task_prompts: &'a [String],
    /// The material, paragraphs joined (a cloze of it is not a sentence frame).
    pub passage: &'a str,
    /// The sheet's learning objectives ([`objective_lines`]): no question may copy one so that it
    /// gives the answer away ([`copied_objective`], [`CHECK_NOT_AN_OBJECTIVE`]).
    pub objectives: &'a [String],
}

const EXIT_CHECKS: [&str; 11] = [
    "labels_from_spec_sets",
    "english_only",
    "items_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "not_a_repeat_of_main_task",
    "item_count_2_4",
    "has_formative_item",
    "has_reflection_or_question_item",
    "formative_has_sample_answer",
    "covers_every_objective",
];

/// SIOP E1: the codes of the objectives no exit-ticket item checks (in the order given).
pub fn uncovered_objectives(items: &[RawExitItem], objective_ids: &[String]) -> Vec<String> {
    objective_ids
        .iter()
        .filter(|code| !items.iter().any(|i| i.objective_refs.contains(code)))
        .cloned()
        .collect()
}

pub fn evaluate_exit(raw: &RawExit, ctx: &ExitCtx<'_>) -> Eval<Vec<RawExitItem>> {
    evaluate_exit_items(raw, ctx, true)
}

/// [`evaluate_exit`]; with `whole_set` false (one item again, 換一個 in the lesson SOP) the
/// checks that count a whole exit ticket (2–4 items, one of each kind, every objective) are
/// left out: one usable item is enough (the caller picks the one it asked for).
pub fn evaluate_exit_items(
    raw: &RawExit,
    ctx: &ExitCtx<'_>,
    whole_set: bool,
) -> Eval<Vec<RawExitItem>> {
    let mut t = Tally::new(EXIT_CHECKS);
    let copy = ObjectiveCopy::new(ctx.objectives, ctx.passage);
    let all_tasks = student_tasks();
    let prompts: HashSet<String> = ctx
        .task_prompts
        .iter()
        .map(|p| norm(p).to_lowercase())
        .collect();
    let formative = exit_kind_label(ExitKind::Formative);
    let mut items: Vec<RawExitItem> = Vec::new();
    for (i, it) in raw.items.iter().enumerate() {
        let name = format!("第 {} 題", i + 1);
        if exit_kind_from_label(&it.purpose).is_none()
            || !ANSWER_FORMATS.contains(&it.answer_format.as_str())
        {
            t.fail(
                "labels_from_spec_sets",
                format!("{name} 的 purpose 或 answer_format 不在允許的清單內。"),
                "拿掉這一題",
            );
            continue;
        }
        let mut item = it.clone();
        item.prompt_en = clean_prompt(&it.prompt_en);
        item.options = clean_all(&it.options);
        item.sample_answer_en = it
            .sample_answer_en
            .as_deref()
            .map(clean)
            .filter(|s| !s.is_empty());
        let Some(bloom) = checked_bloom(it.bloom.as_deref(), &name, &mut t) else {
            continue;
        };
        item.bloom = Some(bloom.as_str().to_string());
        if item.answer_format == FMT_CHOICE {
            let mut answer = item.sample_answer_en.clone().unwrap_or_default();
            normalize_choice(&mut item.options, &mut answer);
            if item.sample_answer_en.is_some() {
                item.sample_answer_en = Some(answer);
            }
        }
        let english = english_only(&item.prompt_en)
            && item.options.iter().all(|o| english_only(o))
            && item.sample_answer_en.as_deref().is_none_or(english_only);
        if item.prompt_en.is_empty() || !english {
            t.fail(
                "english_only",
                format!("{name} 含有中文或題目是空的；題目只能用英文。"),
                "拿掉這一題",
            );
            continue;
        }
        let answer = item.sample_answer_en.clone().unwrap_or_default();
        blank_check(
            &mut item.answer_format,
            &mut item.prompt_en,
            &answer,
            &name,
            "prompt_en",
            &mut t,
        );
        true_false_check(
            &mut item.answer_format,
            &mut item.prompt_en,
            &mut item.options,
            item.sample_answer_en.as_mut(),
            (&name, "prompt_en"),
            &mut t,
        );
        // A reflection or a question for the teacher has no right answer: it may quote one.
        if item.purpose == formative
            && !objective_check(
                (
                    &item.answer_format,
                    &item.prompt_en,
                    item.sample_answer_en.as_deref().unwrap_or_default(),
                ),
                &name,
                &copy,
                &mut t,
            )
        {
            continue;
        }
        frame_check(&item.prompt_en, ctx.passage, &name, "prompt_en", &mut t);
        // A reflection has no sample answer: only an answer that is there has to be an option.
        if item.answer_format == FMT_CHOICE {
            let wrong = match choice_rule(
                &item.options,
                item.sample_answer_en.as_deref(),
                ChoiceRule::AtLeast(2),
            ) {
                Ok(()) => None,
                Err(ChoiceFault::Options) if item.options.len() < 2 => {
                    Some("是選擇題，options 要列出選項。")
                }
                Err(ChoiceFault::Options) => Some("是選擇題，options 不可以有重複的選項。"),
                Err(ChoiceFault::Answer) => {
                    Some("是選擇題，sample_answer_en 必須與其中一個選項完全相同。")
                }
            };
            if let Some(wrong) = wrong {
                t.fail("items_wellformed", format!("{name} {wrong}"), "拿掉這一題");
                continue;
            }
        }
        if contains_answer(
            &item.prompt_en,
            item.sample_answer_en.as_deref().unwrap_or_default(),
        ) {
            t.fail(
                "answer_not_in_prompt",
                format!("{name} 的題幹直接寫出了答案。"),
                "拿掉這一題",
            );
            continue;
        }
        if prompts.contains(&norm(&item.prompt_en).to_lowercase()) {
            t.fail(
                "not_a_repeat_of_main_task",
                format!("{name} 與主要任務的題目重複。"),
                "拿掉這一題",
            );
            continue;
        }
        let before = item.student_tasks.len();
        item.student_tasks
            .retain(|l| all_tasks.contains(&l.as_str()));
        if item.student_tasks.len() != before {
            t.fail(
                "labels_from_spec_sets",
                format!("{name} 的 student_tasks 用了清單以外的標籤。"),
                "拿掉清單以外的標籤",
            );
        }
        item.objective_refs
            .retain(|r| ctx.objective_ids.contains(r));
        if item.purpose == formative && item.sample_answer_en.is_none() {
            t.fail(
                "formative_has_sample_answer",
                format!("{name} 是形成性評量，需要 sample_answer_en。"),
                "",
            );
        }
        items.push(item);
    }
    if !whole_set {
        if items.is_empty() {
            t.fail(
                "item_count_2_4",
                "items 需要 1 題可用的題目。".to_string(),
                "",
            );
        }
        let output = if items.is_empty() { None } else { Some(items) };
        return t.finish(output);
    }
    if !(2..=4).contains(&items.len()) {
        t.fail(
            "item_count_2_4",
            format!(
                "Exit ticket 需要 2–4 題可用的題目，現在有 {} 題。",
                items.len()
            ),
            if items.len() > 4 {
                "只留前 4 題"
            } else {
                ""
            },
        );
    }
    items.truncate(4);
    if !items.iter().any(|i| i.purpose == formative) {
        t.fail(
            "has_formative_item",
            "至少要有 1 題形成性評量。".to_string(),
            "",
        );
    }
    if !items.iter().any(|i| i.purpose != formative) {
        t.fail(
            "has_reflection_or_question_item",
            "至少要有 1 題學生反思或蒐集問題。".to_string(),
            "",
        );
    }
    // E1: every 內容目標 and 語言目標 is checked by at least one item (`objective_refs`).
    let uncovered = uncovered_objectives(&items, ctx.objective_ids);
    if !items.is_empty() && !uncovered.is_empty() {
        t.fail(
            "covers_every_objective",
            format!(
                "Exit ticket 要檢核這一課的每一個目標，這些目標沒有任何一題檢核（objective_refs 沒有它）：{}。請讓每個目標至少有一題，一題可以同時檢核兩個目標。",
                uncovered.join("、")
            ),
            "",
        );
    }
    for (i, it) in items.iter_mut().enumerate() {
        it.item_id = format!("E{}", i + 1);
    }
    let output = if items.is_empty() { None } else { Some(items) };
    t.finish(output)
}
