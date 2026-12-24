use super::{
    Chosen, Level, Settings, GEN_FRAMES, GEN_OBJECTIVES, GEN_WARMUP, GEN_WORD_LIST,
    QUESTION_COUNT_RANGE,
};
use crate::materials::exam::title_with_section;
use crate::worksheet::Material;

// ---------------------------------------------------------------- suggestions and system choices

/// The starting selections for a worksheet made directly from pasted material: the common
/// settings. All of it can be unticked.
pub fn suggest_direct() -> Settings {
    Settings {
        student_tasks: vec!["理解內容".to_string()],
        answer_formats: Vec::new(),
        generation: vec![
            GEN_WARMUP.to_string(),
            GEN_WORD_LIST.to_string(),
            GEN_FRAMES.to_string(),
        ],
        levels: vec![Level::Standard],
        minutes: None,
        ..Settings::default()
    }
}

/// Core main-task items for the time available (spec §9.2): after five minutes for a warm-up
/// and three for the exit ticket, one item per 2.5 minutes. Without a time, two per paragraph.
pub fn item_budget(minutes: Option<i32>, paragraphs: usize, warmup: bool) -> usize {
    match minutes {
        Some(m) => {
            let main = (m - if warmup { 5 } else { 0 } - 3).max(5) as f64;
            ((main / 2.5).round() as usize).clamp(3, 24)
        }
        None => (paragraphs * 2).clamp(4, 14),
    }
}

/// Key words in the warm-up and items in the exit ticket also follow the time.
pub fn vocab_count(minutes: Option<i32>) -> usize {
    match minutes {
        Some(m) if m <= 20 => 4,
        Some(m) if m <= 35 => 6,
        _ => 8,
    }
}

pub fn exit_count(minutes: Option<i32>) -> usize {
    match minutes {
        Some(m) if m <= 20 => 2,
        _ => 3,
    }
}

/// Fills in every option block the teacher left empty (spec §4.6) and says what was chosen.
pub fn resolve(settings: &Settings, material: &Material, has_objectives: bool) -> Chosen {
    let mut s = settings.clone();
    let mut auto = Vec::new();
    let mut reasons = Vec::new();
    if s.student_tasks.is_empty() {
        auto.push("student_tasks".to_string());
        reasons.push("學生任務：由 Manna 依各段內容設計，實際用到的列在這裡。".to_string());
    }
    if s.answer_formats.is_empty() {
        auto.push("answer_formats".to_string());
        reasons.push("作答方式：由 Manna 依題目性質搭配，實際用到的列在這裡。".to_string());
    }
    if s.generation.is_empty() {
        s.generation = vec![GEN_WARMUP.to_string()];
        if has_objectives {
            s.generation.push(GEN_OBJECTIVES.to_string());
        }
        s.generation.push(GEN_WORD_LIST.to_string());
        s.generation.push(GEN_FRAMES.to_string());
        auto.push("generation".to_string());
        reasons.push(format!(
            "產生設定：使用常用的組合「{}」。",
            s.generation.join("、")
        ));
    }
    // A generation makes the 一般版 only; the other two come from 「差異化學習單」 (#632).
    if s.levels.is_empty() {
        auto.push("levels".to_string());
        reasons.push("版本：預設產生一般版。".to_string());
    }
    s.levels = vec![Level::Standard];
    let warmup = s.wants(GEN_WARMUP);
    // 題數 the teacher gave is the exact number of core items (issue #288); without one the
    // time or the paragraphs decide, as before.
    let budget = match s.question_count {
        Some(n) => n.clamp(*QUESTION_COUNT_RANGE.start(), *QUESTION_COUNT_RANGE.end()) as usize,
        None => item_budget(s.minutes, material.paragraphs.len(), warmup),
    };
    if s.question_count.is_some() {
        reasons.push(format!(
            "份量：照你填的題數，逐段任務共 {budget} 題核心題（不含暖身與 Exit ticket）。"
        ));
    } else if s.minutes.is_none() {
        auto.push("minutes".to_string());
        reasons.push(format!(
            "份量：沒有填預計完成時間，依教材 {} 段安排約 {budget} 題核心題。",
            material.paragraphs.len()
        ));
    } else {
        reasons.push(format!(
            "份量：依預計 {} 分鐘安排約 {budget} 題核心題。",
            s.minutes.unwrap_or_default()
        ));
    }
    Chosen {
        settings: s,
        auto,
        item_budget: budget,
        reasons,
        pattern_memo: None,
    }
}

// ---------------------------------------------------------------- titles and file names

/// The material's title, with the 大題 used of an exam paper.
fn named(material: &Material) -> String {
    title_with_section(&material.title, material.source.section.as_deref())
}

/// "{material title}: {name}", or the name alone when the material has no title.
fn titled(material: &Material, name: &str) -> String {
    let t = named(material);
    if t.is_empty() {
        name.to_string()
    } else {
        format!("{t}: {name}")
    }
}

/// The file name "{base} {name}", or the name alone when there is no base.
fn filename_of(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_string()
    } else {
        safe_filename(&format!("{base} {name}"))
    }
}

/// The worksheet's printed title: the material's title when it has one.
pub fn auto_title(material: &Material) -> String {
    titled(material, "Worksheet")
}

/// The title of a 單字學習單 (#642), like [`auto_title`].
pub fn vocabulary_title(material: &Material) -> String {
    titled(material, "Vocabulary")
}

/// Its file name, like [`auto_filename`].
pub fn vocabulary_filename(material: &Material) -> String {
    filename_of(&named(material), "單字學習單")
}

/// The title of a 句型學習單 (#642): never the pattern, which the students may have to find.
pub fn pattern_title(material: &Material) -> String {
    titled(material, "Sentence Pattern")
}

/// Its file name, like [`auto_filename`].
pub fn pattern_filename(material: &Material) -> String {
    filename_of(&named(material), "句型學習單")
}

/// Characters a file name may not contain on common systems are replaced.
pub fn safe_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n' | '\r' | '\t' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let cleaned = crate::text::collapse_ws(&cleaned);
    let cleaned: String = cleaned.trim_matches('.').chars().take(80).collect();
    if cleaned.trim().is_empty() {
        "學習單".to_string()
    } else {
        cleaned.trim().to_string()
    }
}

pub fn auto_filename(material: &Material, lesson_title: Option<&str>) -> String {
    let material = named(material);
    let base = [material.as_str(), lesson_title.unwrap_or_default().trim()]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or("");
    filename_of(base, "學習單")
}
