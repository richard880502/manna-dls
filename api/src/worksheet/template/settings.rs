use super::*;

// ---------------------------------------------------------------- settings a template implies

/// The worksheet settings a template implies, on top of `base`: the student tasks and answer
/// formats used by its sections, its generation options, and 「顯示學習目標」 when the
/// template shows objectives. Material types, versions and time stay as they were.
pub fn prefill_settings(base: &Settings, t: &WsTemplate) -> Settings {
    let used = |pick: fn(&WsTemplateSection) -> &Vec<String>, label: &str| {
        t.sections
            .iter()
            .any(|s| pick(s).iter().any(|l| l == label))
    };
    let mut generation: Vec<String> = t.generation_options.clone();
    generation.retain(|g| g != GEN_OBJECTIVES);
    if t.shows_objectives {
        generation.push(GEN_OBJECTIVES.to_string());
    }
    let settings = Settings {
        student_tasks: student_tasks()
            .into_iter()
            .filter(|l| used(|s| &s.student_tasks, l))
            .map(str::to_string)
            .collect(),
        answer_formats: ANSWER_FORMATS
            .into_iter()
            .filter(|l| used(|s| &s.answer_formats, l))
            .map(str::to_string)
            .collect(),
        generation: GENERATION_OPTIONS
            .into_iter()
            .filter(|l| generation.iter().any(|g| g == l))
            .map(str::to_string)
            .collect(),
        ..base.clone()
    };
    settings.normalised().unwrap_or(settings)
}
