//! Worksheet settings derived from a lesson SOP.

use crate::worksheet::{
    material_types_for, task_for_function, Level, Material, Settings, GEN_FRAMES, GEN_GUIDING,
    GEN_OBJECTIVES, GEN_WARMUP, GEN_WORD_LIST,
};

/// The starting selections for a worksheet made from a lesson: derived from what the SOP
/// already contains (spec §4.1, §7, §8).
pub fn suggest_from_sop(material: &Material, sop: &crate::sop::SopContent) -> Settings {
    derive_from_sop(material, sop, true)
}

/// What the SOP's content alone suggests, ignoring what the teacher chose in the steps
/// (`SopContent.options` and the labels on the task blocks): the starred (✦) defaults.
pub fn defaults_from_sop(material: &Material, sop: &crate::sop::SopContent) -> Settings {
    derive_from_sop(material, sop, false)
}

fn derive_from_sop(material: &Material, sop: &crate::sop::SopContent, chosen: bool) -> Settings {
    let mut tasks: Vec<String> = Vec::new();
    let mut verbal = false;
    for t in sop.task_blocks.iter().flat_map(|b| &b.tasks) {
        if let Some(f) = t.function {
            tasks.push(task_for_function(f).to_string());
        }
        verbal |= !t.scaffolds.verbal.trim().is_empty();
    }
    let has_tasks = sop
        .task_blocks
        .iter()
        .flat_map(|b| &b.tasks)
        .any(|t| !t.text.trim().is_empty());
    if has_tasks && tasks.is_empty() {
        tasks.push("理解內容".to_string());
    }
    let mut generation: Vec<String> = Vec::new();
    let has_warmup = sop
        .warmup
        .background
        .iter()
        .any(|a| !a.text.trim().is_empty())
        || sop
            .warmup
            .vocabulary
            .iter()
            .any(|v| !v.word.trim().is_empty());
    if has_warmup {
        generation.push(GEN_WARMUP.to_string());
    }
    if sop.objectives.iter().any(|o| !o.text.trim().is_empty()) {
        generation.push(GEN_OBJECTIVES.to_string());
    }
    if verbal {
        generation.push(GEN_GUIDING.to_string());
        generation.push(GEN_FRAMES.to_string());
    }
    if sop
        .warmup
        .vocabulary
        .iter()
        .any(|v| !v.word.trim().is_empty())
    {
        generation.push(GEN_WORD_LIST.to_string());
    }
    let mut settings = Settings {
        material_types: material_types_for(material),
        student_tasks: tasks,
        answer_formats: Vec::new(),
        generation,
        levels: vec![Level::Standard],
        minutes: None,
        ..Settings::default()
    };
    if chosen {
        // The teacher's choices in the steps (spec §7) win where there are any.
        let o = &sop.options;
        let blocks = sop.task_blocks.iter();
        let picked_tasks: Vec<String> = blocks
            .clone()
            .flat_map(|b| b.student_tasks.iter().cloned())
            .collect();
        if !picked_tasks.is_empty() {
            settings.student_tasks = picked_tasks;
        }
        settings.answer_formats = blocks
            .flat_map(|b| {
                b.answer_formats
                    .iter()
                    .cloned()
                    .chain(b.tasks.iter().map(|t| t.answer_format.clone()))
            })
            .filter(|f| !f.is_empty())
            .collect();
        if let Some(v) = &o.material_types {
            settings.material_types = v.clone();
        }
        if let Some(v) = &o.generation {
            settings.generation = v.clone();
        }
        if let Some(v) = &o.levels {
            settings.levels = v.clone();
        }
        settings.minutes = o.minutes;
        settings.skip_exit_ticket = o.exit_ticket == Some(false);
    }
    settings.normalised().unwrap_or_default()
}
