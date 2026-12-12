//! Step (c): the questions of each paragraph.

use super::items::{
    blank_check, frame_check, item_wellformed, organizer_of, table_of, true_false_check,
};
use super::objective::objective_check;
use std::collections::HashSet;

use super::{
    checked_bloom, checked_evidence, clean, clean_all, clean_prompt, contains_answer,
    normalize_choice, Eval, Evidence, ObjectiveCopy, Tally, CHECK_NOT_AN_OBJECTIVE,
};
use crate::lesson_text::InfoFunction;
use crate::memory::OptionHabits;
use crate::text::english_only;
use crate::worksheet::organizer::RawOrganizer;
use crate::worksheet::schemas::{
    RawBlock, RawItem, RawTasks, TIER_CHALLENGE, TIER_CORE, TIER_SUPPORT,
};
use crate::worksheet::{
    info_function_from_label, student_tasks, Practice, ANSWER_FORMATS, FMT_CHOICE,
};

// ---------------------------------------------------------------- (c) tasks

pub struct TasksCtx<'a> {
    pub paragraphs: &'a [String],
    pub objective_ids: &'a [String],
    pub item_budget: usize,
    /// The teacher gave 題數 (issue #288): exactly `item_budget` core items, not about as many.
    pub exact_count: bool,
    /// A single-block regeneration: the paragraph numbers the one block has to cover.
    pub only: Option<&'a [i64]>,
    /// Option counts the teacher's confirmed habits allow besides the defaults (empty while
    /// the teacher-memory switch is off, which keeps the default rules exactly).
    pub habits: OptionHabits,
    /// The sheet's learning objectives ([`objective_lines`]): no question may copy one so that it
    /// gives the answer away ([`copied_objective`], [`CHECK_NOT_AN_OBJECTIVE`]).
    pub objectives: &'a [String],
}

const TASK_CHECKS: [&str; 11] = [
    "labels_from_spec_sets",
    "english_only",
    "evidence_verbatim",
    "items_wellformed",
    "organizer_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "objective_refs_valid",
    "all_paragraphs_covered",
    "blocks_in_paragraph_order",
    "at_least_3_info_functions",
];
/// The checks only a whole design has (a single-block regeneration has no budget or stages).
const WHOLE_DESIGN_CHECKS: [&str; 2] = ["item_count_within_budget", "practice_in_order"];

/// SIOP Q4 on a whole design (blocks in their final order): when the stages do not go
/// 示範 → 共同練習 → 同儕練習 → 獨立應用 ([`Practice::in_order`]), a failure for the repair
/// call, and the blocks relabelled by position so that the output is usable as it is.
fn check_practice(blocks: &mut [RawBlock], t: &mut Tally) {
    let stages: Vec<Option<Practice>> = blocks
        .iter()
        .map(|b| b.practice.as_deref().and_then(Practice::from_label))
        .collect();
    if Practice::in_order(&stages) {
        return;
    }
    let written = blocks
        .iter()
        .map(|b| {
            format!(
                "{}={}",
                b.block_id.trim(),
                b.practice.as_deref().unwrap_or("（沒有寫）")
            )
        })
        .collect::<Vec<_>>()
        .join("、");
    t.fail(
        "practice_in_order",
        format!(
            "逐段任務的 practice 要依「示範 → 共同練習 → 同儕練習 → 獨立應用」排列：第一個區塊是示範，最後一個是獨立應用，中間不可倒退；四個以上區塊時四個階段都要有。這次是：{written}。"
        ),
        "依區塊順序重新標示 practice",
    );
    let n = blocks.len();
    for (i, b) in blocks.iter_mut().enumerate() {
        b.practice = Some(Practice::for_position(i, n).label().to_string());
    }
}

fn paragraph_label(nos: &[i64]) -> String {
    match nos {
        [] => "Whole text".to_string(),
        [one] => format!("Paragraph {one}"),
        [first, .., last] if (*last - *first) as usize + 1 == nos.len() => {
            format!("Paragraphs {first}–{last}")
        }
        many => format!(
            "Paragraphs {}",
            many.iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

pub fn default_block_title(nos: &[i64], function: Option<InfoFunction>) -> String {
    let verb = function.map_or("Read and answer", InfoFunction::verb);
    format!("{}: {verb}", paragraph_label(nos))
}

pub fn evaluate_tasks(raw: &RawTasks, ctx: &TasksCtx<'_>) -> Eval<Vec<RawBlock>> {
    let n = ctx.paragraphs.len() as i64;
    let passage = ctx.paragraphs.join("\n");
    let all_tasks = student_tasks();
    let copy = ObjectiveCopy::new(ctx.objectives, &passage);
    let mut t = Tally::new(
        TASK_CHECKS.into_iter().chain(
            WHOLE_DESIGN_CHECKS
                .into_iter()
                .filter(|_| ctx.only.is_none()),
        ),
    );
    let mut blocks: Vec<RawBlock> = Vec::new();

    for (bi, b) in raw.blocks.iter().enumerate() {
        let name = if b.block_id.trim().is_empty() {
            format!("B{}", bi + 1)
        } else {
            b.block_id.trim().to_string()
        };
        if info_function_from_label(&b.info_function).is_none() {
            t.fail(
                "labels_from_spec_sets",
                format!(
                    "{name} 的 info_function「{}」不在允許的清單內。",
                    b.info_function
                ),
                "整個區塊拿掉",
            );
            continue;
        }
        let mut block = b.clone();
        block.title_en = clean(&b.title_en);
        block.instructions_en = clean(&b.instructions_en);
        block.design_reason_zh = clean(&b.design_reason_zh);
        block.student_tasks = b
            .student_tasks
            .iter()
            .filter(|label| {
                let ok = all_tasks.contains(&label.as_str());
                if !ok {
                    t.fail(
                        "labels_from_spec_sets",
                        format!("{name} 的 student_tasks「{label}」不在允許的清單內。"),
                        "拿掉這個標籤",
                    );
                }
                ok
            })
            .cloned()
            .collect();
        block.student_tasks.dedup();
        block.paragraph_nos = match ctx.only {
            Some(only) => only.to_vec(),
            None => {
                let mut nos: Vec<i64> = b
                    .paragraph_nos
                    .iter()
                    .copied()
                    .filter(|p| (1..=n).contains(p))
                    .collect();
                nos.sort_unstable();
                nos.dedup();
                nos
            }
        };
        if block.paragraph_nos.is_empty() {
            t.fail(
                "all_paragraphs_covered",
                format!("{name} 的 paragraph_nos 沒有對應到教材的段落（1 到 {n}）。"),
                "整個區塊拿掉",
            );
            continue;
        }
        if !english_only(&block.title_en) || block.title_en.is_empty() {
            if !block.title_en.is_empty() {
                t.fail(
                    "english_only",
                    format!("{name} 的 title_en 含有中文，必須用英文。"),
                    "改用預設標題",
                );
            }
            block.title_en = default_block_title(
                &block.paragraph_nos,
                info_function_from_label(&block.info_function),
            );
        }
        if !english_only(&block.instructions_en) {
            t.fail(
                "english_only",
                format!("{name} 的 instructions_en 含有中文，必須用英文。"),
                "清空作答指示",
            );
            block.instructions_en = String::new();
        }
        let before = block.objective_refs.len();
        block
            .objective_refs
            .retain(|r| ctx.objective_ids.contains(r));
        if block.objective_refs.len() != before {
            t.fail(
                "objective_refs_valid",
                format!(
                    "{name} 的 objective_refs 只能使用這些代號：{}。",
                    if ctx.objective_ids.is_empty() {
                        "（沒有提供目標，請給空陣列）".to_string()
                    } else {
                        ctx.objective_ids.join("、")
                    }
                ),
                "拿掉不存在的目標代號",
            );
        }

        let mut items: Vec<RawItem> = Vec::new();
        for (ii, it) in b.items.iter().enumerate() {
            let iname = format!("{name} 第 {} 題", ii + 1);
            let mut item = it.clone();
            item.prompt_en = clean_prompt(&it.prompt_en);
            item.answer_en = clean(&it.answer_en);
            item.options = clean_all(&it.options);
            let Some(bloom) = checked_bloom(it.bloom.as_deref(), &iname, &mut t) else {
                continue;
            };
            item.bloom = Some(bloom.as_str().to_string());
            if !ANSWER_FORMATS.contains(&item.answer_format.as_str()) {
                t.fail(
                    "labels_from_spec_sets",
                    format!(
                        "{iname} 的 answer_format「{}」不在允許的清單內。",
                        it.answer_format
                    ),
                    "拿掉這一題",
                );
                continue;
            }
            let texts = [&item.prompt_en, &item.answer_en];
            if item.prompt_en.is_empty()
                || !texts.iter().all(|s| english_only(s))
                || !item.options.iter().all(|s| english_only(s))
            {
                t.fail(
                    "english_only",
                    format!(
                        "{iname} 的題目、選項或答案含有中文（或題目是空的）；學生看得到的欄位只能用英文。"
                    ),
                    "拿掉這一題",
                );
                continue;
            }
            if item.answer_format == FMT_CHOICE {
                normalize_choice(&mut item.options, &mut item.answer_en);
            }
            let answer = item.answer_en.clone();
            blank_check(
                &mut item.answer_format,
                &mut item.prompt_en,
                &answer,
                &iname,
                "prompt_en",
                &mut t,
            );
            true_false_check(
                &mut item.answer_format,
                &mut item.prompt_en,
                &mut item.options,
                Some(&mut item.answer_en),
                (&iname, "prompt_en"),
                &mut t,
            );
            if !objective_check(
                (&item.answer_format, &item.prompt_en, &item.answer_en),
                &iname,
                &copy,
                &mut t,
            ) {
                continue;
            }
            frame_check(&item.prompt_en, &passage, &iname, "prompt_en", &mut t);
            if let Err(why) = item_wellformed(&item, ctx.habits) {
                t.fail(
                    "items_wellformed",
                    format!("{iname}（{}）：{why}。", item.answer_format),
                    "拿掉這一題",
                );
                continue;
            }
            if contains_answer(&item.prompt_en, &item.answer_en) {
                t.fail(
                    "answer_not_in_prompt",
                    format!("{iname} 的題幹直接寫出了答案。"),
                    "拿掉這一題",
                );
                continue;
            }
            item.organizer = organizer_of(
                &item.answer_format,
                it.organizer.as_ref(),
                &iname,
                (false, true, true),
                &mut t,
            )
            .map(|o| RawOrganizer::from(&o));
            item.table = table_of(
                &item.answer_format,
                it.table.as_ref(),
                &item.prompt_en,
                &iname,
                (true, true),
                &mut t,
            );
            // Evidence is only a note for the teacher: one that is not verbatim is cut down to
            // its longest verbatim piece, or dropped, in code (as the SOP analysis drops it).
            // It never costs the step a repair call on its own.
            item.evidence = checked_evidence(
                it.evidence.as_deref().unwrap_or_default(),
                &passage,
                &iname,
                Evidence::Note,
                &mut t,
            )
            .unwrap_or_default();
            // Every version has the same questions (issue #289): a question for one version
            // only (a stepping stone for 基礎版, an extension for 進階版) is left out. What it
            // would have checked belongs in a hint on the question it serves (the scaffolds
            // step writes those).
            if [TIER_SUPPORT, TIER_CHALLENGE].contains(&item.tier.as_str()) {
                t.fixed(
                    "items_wellformed",
                    format!(
                        "{iname} 只給某一個版本（tier = {}）；每個版本的題目要相同，tier 一律是 core。",
                        item.tier
                    ),
                    "拿掉這一題",
                );
                continue;
            }
            item.tier = TIER_CORE.to_string();
            items.push(item);
        }
        if items.is_empty() {
            t.repairs
                .push(format!("{name} 沒有剩下可用的題目，整個區塊拿掉"));
            continue;
        }
        block.items = items;
        blocks.push(block);
    }

    if ctx.only.is_some() {
        blocks.truncate(1);
    } else {
        let covered: HashSet<i64> = blocks
            .iter()
            .flat_map(|b| b.paragraph_nos.clone())
            .collect();
        let missing: Vec<String> = (1..=n)
            .filter(|p| !covered.contains(p))
            .map(|p| format!("[P{p}]"))
            .collect();
        if !missing.is_empty() && !blocks.is_empty() {
            t.fail(
                "all_paragraphs_covered",
                format!(
                    "這些段落沒有被任何區塊涵蓋：{}。每一段都要有區塊。",
                    missing.join("、")
                ),
                "",
            );
        }
        // A closing whole-text block (first and last paragraph) may follow the others.
        let closing = blocks
            .last()
            .is_some_and(|b| n > 1 && b.paragraph_nos.contains(&1) && b.paragraph_nos.contains(&n));
        let ordered = if closing {
            blocks.len() - 1
        } else {
            blocks.len()
        };
        let firsts: Vec<i64> = blocks[..ordered]
            .iter()
            .map(|b| b.paragraph_nos[0])
            .collect();
        if firsts.windows(2).any(|w| w[0] > w[1]) {
            t.fail(
                "blocks_in_paragraph_order",
                "區塊沒有依段落順序排列。".to_string(),
                "依段落順序重新排列區塊",
            );
            blocks[..ordered].sort_by_key(|b| b.paragraph_nos[0]);
        }
        let functions: HashSet<&str> = blocks.iter().map(|b| b.info_function.as_str()).collect();
        if blocks.len() >= 3 && functions.len() < 3 {
            t.fail(
                "at_least_3_info_functions",
                format!(
                    "整份設計只用了 {} 種資訊處理功能；三個以上區塊時至少要 3 種。",
                    functions.len()
                ),
                "",
            );
        }
        // 題數 the teacher gave is exact; otherwise up to half again as many is fine.
        let limit = if ctx.exact_count {
            ctx.item_budget
        } else {
            (ctx.item_budget * 3).div_ceil(2)
        }
        .max(blocks.len());
        let core = |blocks: &[RawBlock]| -> usize {
            blocks
                .iter()
                .flat_map(|b| &b.items)
                .filter(|i| i.tier == TIER_CORE)
                .count()
        };
        let total = core(&blocks);
        if total > limit {
            let trim = |blocks: &mut Vec<RawBlock>| {
                while core(blocks) > limit {
                    let Some(fullest) = blocks
                        .iter_mut()
                        .filter(|b| b.items.iter().filter(|i| i.tier == TIER_CORE).count() > 1)
                        .max_by_key(|b| b.items.iter().filter(|i| i.tier == TIER_CORE).count())
                    else {
                        break;
                    };
                    if let Some(pos) = fullest.items.iter().rposition(|i| i.tier == TIER_CORE) {
                        fullest.items.remove(pos);
                    }
                }
            };
            if ctx.exact_count && limit == ctx.item_budget {
                // Cutting down to the number asked for is a complete fix: no repair call.
                trim(&mut blocks);
                t.fixed(
                    "item_count_within_budget",
                    format!(
                        "核心題（tier = core）共 {total} 題，教師指定正好 {} 題。",
                        ctx.item_budget
                    ),
                    "從題數最多的區塊末端刪去多的核心題",
                );
            } else {
                t.fail(
                    "item_count_within_budget",
                    if ctx.exact_count {
                        format!(
                            "核心題（tier = core）共 {total} 題，教師指定正好 {} 題，但有 {} 個區塊、每個區塊至少 1 題；請把相鄰段落合併成不超過 {} 個區塊。",
                            ctx.item_budget,
                            blocks.len(),
                            ctx.item_budget
                        )
                    } else {
                        format!(
                            "核心題（tier = core）共 {total} 題，超過這份學習單的時間能做完的量；請減少到大約 {} 題。",
                            ctx.item_budget
                        )
                    },
                    "從題數最多的區塊末端刪去多的核心題",
                );
                trim(&mut blocks);
            }
        } else if ctx.exact_count && ctx.only.is_none() && total != ctx.item_budget {
            t.fail(
                "item_count_within_budget",
                if total < ctx.item_budget {
                    format!(
                        "核心題（tier = core）只有 {total} 題，教師指定正好 {} 題；請補到 {} 題。",
                        ctx.item_budget, ctx.item_budget
                    )
                } else {
                    // One core item in each of more blocks than the count.
                    format!(
                        "核心題（tier = core）共 {total} 題，教師指定正好 {} 題，但有 {} 個區塊、每個區塊至少 1 題；請把相鄰段落合併成不超過 {} 個區塊。",
                        ctx.item_budget,
                        blocks.len(),
                        ctx.item_budget
                    )
                },
                "",
            );
        }
        // Q4, on the blocks as they will be printed (after any reordering above).
        check_practice(&mut blocks, &mut t);
    }

    for (bi, b) in blocks.iter_mut().enumerate() {
        b.block_id = format!("B{}", bi + 1);
        for (ii, it) in b.items.iter_mut().enumerate() {
            it.item_id = format!("B{}-{}", bi + 1, ii + 1);
        }
    }
    let output = if blocks.is_empty() {
        None
    } else {
        Some(blocks)
    };
    t.finish(output)
}

/// Paragraph numbers (from 1) that no block covers.
pub fn uncovered_paragraphs(blocks: &[RawBlock], paragraphs: usize) -> Vec<i64> {
    let covered: HashSet<i64> = blocks
        .iter()
        .flat_map(|b| b.paragraph_nos.clone())
        .collect();
    (1..=paragraphs as i64)
        .filter(|p| !covered.contains(p))
        .collect()
}
