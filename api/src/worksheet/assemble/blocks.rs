//! Blocks made from step outputs, and sentence frames lifted out of questions.

use std::collections::HashMap;

use super::{item_levels, EXIT_ID, WARMUP_ID};
use crate::worksheet::checks::{CleanWarmup, CleanWord};
use crate::worksheet::frames::{greeting_frame, open_format, sentence_frame_only, FRAME_TASK};
use crate::worksheet::schemas::{RawBlock, RawExitItem, TARGET_WARMUP};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    exit_kind_from_label, info_function_from_label, normalise_levels, Block, BlockKind, Bloom,
    Item, Level, Material, Origin, Practice, Scaffold, ScaffoldType, Vocab, KIND_FRAMES,
};

// ---------------------------------------------------------------- sentence frames are not questions

/// A generated question that is only a sentence frame ([`sentence_frame_only`],
/// still so after the repair call) is a language scaffold, not a question: the frame goes into
/// the block's 句型框架 scaffold, printed un-numbered in the 「Sentence frames」 box above the
/// questions, in the versions the question was in. Right after an open question (簡答題,
/// 段落寫作) it is that question's frame and its number goes; otherwise the question stays and
/// asks to use the frame ([`FRAME_TASK`], a 簡答題 so it prints lines). A greeting-led frame
/// wrapped in a task (「Write … using the frame: Hi! …」, [`greeting_frame`]) is
/// lifted the same way, without the wrapper. The teacher's own questions are never touched.
/// Returns how many frames were moved.
pub fn lift_frames(block: &mut Block, passage: &str) -> usize {
    let mut frames: Vec<String> = Vec::new();
    let mut levels: Vec<Level> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    for mut item in std::mem::take(&mut block.items) {
        let frame = if item.origin != Origin::Ai {
            None
        } else if sentence_frame_only(&item.prompt, passage) {
            Some(item.prompt.trim().to_string())
        } else {
            greeting_frame(&item.prompt, passage)
        };
        let Some(frame) = frame else {
            items.push(item);
            continue;
        };
        frames.push(frame);
        levels.extend(item.levels.iter().copied());
        let open = |i: &Item| open_format(i.format().as_ref().map(AnswerFormat::as_str));
        if items.last().is_some_and(open) {
            continue;
        }
        item.prompt = FRAME_TASK.to_string();
        if !open(&item) {
            item.answer_format = Some(AnswerFormat::Short);
        }
        items.push(item);
    }
    block.items = items;
    if frames.is_empty() {
        return 0;
    }
    let levels = normalise_levels(&levels);
    let content = frames.join("\n");
    match block.scaffolds.iter_mut().find(|s| {
        s.kind_type == ScaffoldType::Verbal && s.kind == KIND_FRAMES && s.levels == levels
    }) {
        Some(s) => s.content = format!("{}\n{content}", s.content.trim_end()),
        None => block.scaffolds.push(Scaffold::support(
            format!("{}-sf1", block.id),
            ScaffoldType::Verbal,
            KIND_FRAMES,
            content,
            levels,
        )),
    }
    frames.len()
}

// ---------------------------------------------------------------- blocks from step outputs

pub fn activity_block(
    id: &str,
    raw: &RawBlock,
    material: &Material,
    levels: &[Level],
    objective_ids: &HashMap<String, String>,
) -> Block {
    let items = raw
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let shown = item_levels(&it.tier, levels);
            (!shown.is_empty()).then(|| Item {
                id: format!("{id}-i{}", i + 1),
                answer_format: Some(AnswerFormat::from(it.answer_format.as_str())),
                prompt: it.prompt_en.clone(),
                options: it.options.clone(),
                answer: it.answer_en.clone(),
                evidence: it.evidence.clone().unwrap_or_default(),
                levels: shown,
                origin: Origin::Ai,
                bloom: it.bloom.as_deref().and_then(Bloom::parse),
                table: it.table.as_ref().map(|t| t.to_item_table()),
                organizer: it
                    .organizer
                    .as_ref()
                    .map(|o| crate::worksheet::organizer::from_raw(o, false).0),
                ..Item::default()
            })
        })
        .collect();
    // Q4: the block's stage, said to the teacher first in its notes.
    let practice = raw.practice.as_deref().and_then(Practice::from_label);
    let teacher_notes = match practice {
        Some(p) if raw.design_reason_zh.trim().is_empty() => p.note().to_string(),
        Some(p) => format!("{}\n{}", p.note(), raw.design_reason_zh),
        None => raw.design_reason_zh.clone(),
    };
    Block {
        id: id.to_string(),
        kind: BlockKind::Activity,
        title: raw.title_en.clone(),
        instructions: raw.instructions_en.clone(),
        paragraph_ids: raw
            .paragraph_nos
            .iter()
            .filter_map(|no| material.id_of(*no))
            .map(str::to_string)
            .collect(),
        info_function: info_function_from_label(&raw.info_function),
        student_tasks: raw.student_tasks.clone(),
        objective_ids: raw
            .objective_refs
            .iter()
            .filter_map(|r| objective_ids.get(r).cloned())
            .collect(),
        items,
        teacher_notes,
        origin: Origin::Ai,
        // Cleaned here (never a reason for a repair call); none unless pictures are on.
        image_slots: crate::worksheet::images::with_ids(
            crate::worksheet::images::clean_slots(
                &raw.image_slots,
                crate::worksheet::images::MAX_SLOTS_PER_TASK_BLOCK,
            )
            .0,
            id,
        ),
        practice,
        ..Block::default()
    }
}

fn vocab_of(w: &CleanWord, material: &Material) -> Vocab {
    Vocab {
        word: w.word.clone(),
        level: w.level,
        definition: w.definition.clone(),
        pos: w.pos.clone(),
        meaning_zh: w.meaning_zh.clone(),
        context: w.context.clone(),
        paragraph_id: w
            .paragraph_no
            .and_then(|no| material.id_of(no))
            .map(str::to_string),
        task_word: false,
    }
}

pub fn warmup_block(warmup: &CleanWarmup, material: &Material, levels: &[Level]) -> Block {
    let mut items = Vec::new();
    let mut student_tasks: Vec<String> = Vec::new();
    let mut notes = Vec::new();
    for a in &warmup.activities {
        for (text, bloom) in &a.prompts {
            items.push(Item {
                id: format!("{WARMUP_ID}-i{}", items.len() + 1),
                answer_format: a.answer_format.as_deref().map(AnswerFormat::from),
                prompt: text.clone(),
                bloom: Some(*bloom),
                levels: levels.to_vec(),
                origin: Origin::Ai,
                ..Item::default()
            });
        }
        for t in &a.student_tasks {
            if !student_tasks.contains(t) {
                student_tasks.push(t.clone());
            }
        }
        if !a.purpose_zh.is_empty() {
            notes.push(a.purpose_zh.clone());
        }
    }
    let first = warmup.activities.first();
    Block {
        id: WARMUP_ID.to_string(),
        kind: BlockKind::Warmup,
        title: "Warm-up".to_string(),
        instructions: first.map(|a| a.instructions.clone()).unwrap_or_default(),
        student_tasks,
        vocabulary: warmup.words.iter().map(|w| vocab_of(w, material)).collect(),
        items,
        teacher_notes: notes.join("；"),
        origin: Origin::Ai,
        ..Block::default()
    }
}

pub fn exit_block(
    items: &[RawExitItem],
    levels: &[Level],
    objective_ids: &HashMap<String, String>,
) -> Block {
    let purpose = |label: &str| exit_kind_from_label(label).unwrap_or_default();
    let mut student_tasks: Vec<String> = Vec::new();
    let mut objectives: Vec<String> = Vec::new();
    for it in items {
        for t in &it.student_tasks {
            if !student_tasks.contains(t) {
                student_tasks.push(t.clone());
            }
        }
        for r in &it.objective_refs {
            if let Some(id) = objective_ids.get(r) {
                if !objectives.contains(id) {
                    objectives.push(id.clone());
                }
            }
        }
    }
    Block {
        id: EXIT_ID.to_string(),
        kind: BlockKind::ExitTicket,
        title: "Exit ticket".to_string(),
        instructions: "Answer these before you leave.".to_string(),
        student_tasks,
        objective_ids: objectives,
        items: items
            .iter()
            .enumerate()
            .map(|(i, it)| Item {
                id: format!("{EXIT_ID}-i{}", i + 1),
                answer_format: Some(AnswerFormat::from(it.answer_format.as_str())),
                prompt: it.prompt_en.clone(),
                options: it.options.clone(),
                answer: it.sample_answer_en.clone().unwrap_or_default(),
                bloom: it.bloom.as_deref().and_then(Bloom::parse),
                evidence: String::new(),
                purpose: Some(purpose(&it.purpose)),
                levels: levels.to_vec(),
                origin: Origin::Ai,
                ..Item::default()
            })
            .collect(),
        origin: Origin::Ai,
        ..Block::default()
    }
}

/// An empty block standing in for a step that did not deliver: it says why and can be written
/// by hand or regenerated.
pub fn placeholder(kind: BlockKind, id: &str, message: &str, material: &Material) -> Block {
    Block {
        id: id.to_string(),
        kind,
        title: match kind {
            BlockKind::Warmup => "Warm-up".to_string(),
            BlockKind::ExitTicket => "Exit ticket".to_string(),
            BlockKind::Activity => "Main tasks".to_string(),
        },
        paragraph_ids: if kind == BlockKind::Activity {
            material.paragraphs.iter().map(|p| p.id.clone()).collect()
        } else {
            Vec::new()
        },
        origin: Origin::Teacher,
        message: Some(message.to_string()),
        ..Block::default()
    }
}

/// The scaffold target a block was sent to the model as.
pub fn target_of(block: &Block) -> String {
    if block.kind == BlockKind::Warmup {
        TARGET_WARMUP.to_string()
    } else {
        block.id.clone()
    }
}
