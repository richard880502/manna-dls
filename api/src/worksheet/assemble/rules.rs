//! Version rules and the scaffolds that go on a block.

use crate::worksheet::schemas::{RawScaffoldSet, TIER_CHALLENGE, TIER_SUPPORT};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    Block, BlockKind, Level, Scaffold, ScaffoldType, Settings, FMT_BLANK, FMT_CHOICE, FMT_MATCHING,
    FMT_ORGANIZER, FMT_PARAGRAPH, FMT_TABLE, FMT_TRUE_FALSE, GEN_EXAMPLE, GEN_FRAMES, GEN_GUIDING,
    GEN_WORD_LIST, KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING, KIND_STEPS, KIND_WORD_LIST,
};

// ---------------------------------------------------------------- version rules (spec §5.4)

/// Which versions an item of a tier appears in. Core items are the shared core tasks; support
/// items exist only in 基礎版 and challenge items only in 進階版.
pub fn item_levels(tier: &str, selected: &[Level]) -> Vec<Level> {
    let wanted: &[Level] = match tier {
        TIER_SUPPORT => &[Level::Basic],
        TIER_CHALLENGE => &[Level::Advanced],
        _ => &Level::ALL,
    };
    selected
        .iter()
        .copied()
        .filter(|l| wanted.contains(l))
        .collect()
}

/// The scaffold kinds the teacher asked for in 產生設定.
pub fn selected_kinds(settings: &Settings) -> Vec<&'static str> {
    [
        (GEN_GUIDING, KIND_GUIDING),
        (GEN_EXAMPLE, KIND_EXAMPLE),
        (GEN_WORD_LIST, KIND_WORD_LIST),
        (GEN_FRAMES, KIND_FRAMES),
    ]
    .into_iter()
    .filter(|(option, _)| settings.wants(option))
    .map(|(_, kind)| kind)
    .collect()
}

/// Whether the questions get sentence frames of their own: when the teacher ticked no kinds
/// of support (Manna decides), or ticked 句型框架.
pub fn frames_wanted(ticked: &[&str]) -> bool {
    ticked.is_empty() || ticked.contains(&KIND_FRAMES)
}

/// Whether the questions get hints (guiding prompts) of their own: when the teacher ticked no
/// kinds of support, or ticked 引導問題.
pub fn hints_wanted(ticked: &[&str]) -> bool {
    ticked.is_empty() || ticked.contains(&KIND_GUIDING)
}

/// Which versions a scaffold appears in: support is greatest in 基礎版 and least in 進階版.
/// Procedural scaffolds stay everywhere; word lists, sentence frames and whatever the teacher
/// ticked stay in 基礎版 and 一般版; the rest only in 基礎版. A kind the teacher ticked is never
/// lost: it appears at least in the lowest selected version. `None`: nowhere, leave it out.
pub fn scaffold_levels(
    kind_type: ScaffoldType,
    kind: &str,
    selected: &[Level],
    ticked: &[&str],
) -> Option<Vec<Level>> {
    if kind_type == ScaffoldType::Procedural {
        return Some(selected.to_vec());
    }
    let asked = ticked.contains(&kind);
    let wanted: &[Level] = if asked || kind == KIND_WORD_LIST || kind == KIND_FRAMES {
        &[Level::Basic, Level::Standard]
    } else {
        &[Level::Basic]
    };
    let levels: Vec<Level> = selected
        .iter()
        .copied()
        .filter(|l| wanted.contains(l))
        .collect();
    if !levels.is_empty() {
        Some(levels)
    } else if asked {
        selected.first().map(|l| vec![*l])
    } else {
        None
    }
}

/// Lines to answer on under a question that is not answered on choices, in blanks, a table or an
/// organizer.
pub const ANSWER_LINES: u8 = 3;

/// Lines to answer on: the same in every version (issue #289: the versions ask the same
/// question, and a version with more support must not get less room to write), two more for
/// 段落寫作, none for closed formats.
pub fn answer_lines(answer_format: Option<&str>, _level: Level) -> u8 {
    let base = ANSWER_LINES;
    match answer_format {
        Some(f)
            if [
                FMT_BLANK,
                FMT_CHOICE,
                FMT_TRUE_FALSE,
                FMT_MATCHING,
                FMT_TABLE,
                FMT_ORGANIZER,
            ]
            .contains(&f) =>
        {
            0
        }
        Some(f) if f == FMT_PARAGRAPH => base + 2,
        _ => base,
    }
}

// ---------------------------------------------------------------- procedural scaffolds (always there)

/// Step-by-step instructions made by the program from what the block asks for. Used whenever
/// the model did not deliver a usable procedural scaffold, so every block has one (spec §3.3).
pub fn auto_steps(block: &Block) -> Vec<String> {
    let has = |label: &str| block.student_tasks.iter().any(|t| t == label);
    let format = |f: AnswerFormat| block.items.iter().any(|i| i.format().as_ref() == Some(&f));
    let mut steps = Vec::new();
    match block.kind {
        BlockKind::Warmup => {
            steps.push("Think about the questions on your own for one minute.".to_string());
            steps.push("Share your ideas with a partner.".to_string());
            if !block.vocabulary.is_empty() {
                steps.push("Look at the key words. Circle the ones you already know.".to_string());
            }
        }
        // The PI: the exit ticket needs no steps (its instruction says it all).
        BlockKind::ExitTicket => {}
        BlockKind::Activity => {
            steps.push(if block.paragraph_ids.is_empty() {
                "Read the questions first.".to_string()
            } else {
                "Read the paragraph(s) on your own. Then read the questions.".to_string()
            });
            if format(AnswerFormat::Table) || format(AnswerFormat::Organizer) {
                steps.push(
                    "Underline the information you need, then fill in the organizer.".to_string(),
                );
            } else {
                steps.push("Underline the words in the text that help you answer.".to_string());
            }
            if has("小組共同完成") {
                steps.push(
                    "Work in a group of four. Decide who writes, who checks and who reports."
                        .to_string(),
                );
                steps.push("Agree on one answer for the group and write it down.".to_string());
            } else if has("討論／分享") {
                steps.push(
                    "Write your own answer first. Then compare it with a partner.".to_string(),
                );
            } else {
                steps.push("Write your answers.".to_string());
            }
            if format(AnswerFormat::Paragraph) || has("寫作") {
                steps.push(
                    "Read your writing once more and check it against the instructions."
                        .to_string(),
                );
            } else {
                steps.push("Check your answers against the text.".to_string());
            }
        }
    }
    steps
}

fn auto_procedural(block: &Block, levels: &[Level]) -> Scaffold {
    Scaffold::procedural(
        format!("{}-sp", block.id),
        KIND_STEPS,
        auto_steps(block),
        levels,
    )
}

/// Puts the scaffolds of one target on its block. Without a usable procedural scaffold from the
/// model, the program adds its own.
pub fn attach_scaffolds(
    block: &mut Block,
    set: Option<&RawScaffoldSet>,
    levels: &[Level],
    ticked: &[&str],
) {
    block.scaffolds.clear();
    if let Some(set) = set {
        for (i, p) in set.procedural.iter().enumerate() {
            block.scaffolds.push(Scaffold {
                review: p.review.clone(),
                ..Scaffold::procedural(
                    format!("{}-sp{}", block.id, i + 1),
                    &p.kind,
                    p.steps_en.clone(),
                    levels,
                )
            });
        }
        // (A question's number is the one in its id: questions that are not in every version
        // are not all in the block.)
        // A sentence frame goes under its own question (every question is shared aloud, issue
        // #272), when the teacher did not leave frames out by ticking other kinds of support
        // only. Frames of the questions replace the block's one box of frames: the same
        // sentences must not print twice.
        let mut own_frames = 0;
        if frames_wanted(ticked) {
            for f in &set.item_frames {
                let want = format!("{}-i{}", block.id, f.item_no);
                if let Some(item) = block.items.iter_mut().find(|i| i.id == want) {
                    item.frame = f.frame_en.clone();
                    own_frames += 1;
                }
            }
        }
        // The same for guiding prompts: each is a hint under the question it serves, never a
        // list of questions that compete with the block's own.
        let mut own_hints = 0;
        if hints_wanted(ticked) {
            for h in &set.item_hints {
                let want = format!("{}-i{}", block.id, h.item_no);
                let item = block.items.iter_mut().find(|i| i.id == want);
                if let Some(item) = item.filter(|i| i.hint.trim().is_empty()) {
                    item.hint = h.hint_en.clone();
                    own_hints += 1;
                }
            }
        }
        let supports = set
            .verbal
            .iter()
            .filter(|s| own_frames == 0 || s.kind != KIND_FRAMES)
            .filter(|s| own_hints == 0 || s.kind != KIND_GUIDING)
            .map(|s| (ScaffoldType::Verbal, "sv", s))
            .chain(
                set.instructional
                    .iter()
                    .map(|s| (ScaffoldType::Instructional, "si", s)),
            );
        for (i, (kind_type, prefix, s)) in supports.enumerate() {
            if let Some(shown) = scaffold_levels(kind_type, &s.kind, levels, ticked) {
                block.scaffolds.push(Scaffold::support(
                    format!("{}-{prefix}{}", block.id, i + 1),
                    kind_type,
                    &s.kind,
                    s.content_en.clone(),
                    shown,
                ));
            }
        }
    }
    if !block
        .scaffolds
        .iter()
        .any(|s| s.kind_type == ScaffoldType::Procedural)
    {
        let auto = auto_procedural(block, levels);
        if !auto.steps.is_empty() {
            block.scaffolds.insert(0, auto);
        }
    }
    // A word bank of plain words gets its entries (part of speech and meanings are filled in
    // by `key_vocab::fill`).
    for s in &mut block.scaffolds {
        s.sync_bank();
    }
}
