use super::{
    Chosen, Level, Settings, GEN_FRAMES, GEN_OBJECTIVES, GEN_WARMUP, GEN_WORD_LIST, MATERIAL_TYPES,
    QUESTION_COUNT_RANGE,
};
use crate::worksheet::Material;

// ---------------------------------------------------------------- suggestions and system choices

/// Share of digit characters above which a pasted text is also suggested as 資料／數據.
const DATA_DIGIT_SHARE: f64 = 0.06;

fn looks_like_data(material: &Material) -> bool {
    let text = material.text();
    let total = text.chars().filter(|c| !c.is_whitespace()).count();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    total >= 80 && digits as f64 / total as f64 >= DATA_DIGIT_SHARE
}

pub(crate) fn material_types_for(material: &Material) -> Vec<String> {
    if material.paragraphs.is_empty() {
        return Vec::new();
    }
    let mut types = vec![MATERIAL_TYPES[0].to_string()];
    if looks_like_data(material) {
        types.push(MATERIAL_TYPES[4].to_string());
    }
    types
}

/// The starting selections for a worksheet made directly from pasted material: the material
/// type judged from the text, plus the common settings. All of it can be unticked.
pub fn suggest_direct(material: &Material) -> Settings {
    Settings {
        material_types: material_types_for(material),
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

const MIXED_ABILITY_HINTS: [&str; 6] = ["落差", "差異", "程度不一", "補救", "基礎較弱", "低成就"];

/// Fills in every option block the teacher left empty (spec §4.6) and says what was chosen.
/// `hard_share`: share of the material's listed words above the default target level, when a
/// word list is available.
pub fn resolve(
    settings: &Settings,
    material: &Material,
    has_objectives: bool,
    class_profile: &str,
    hard_share: Option<f64>,
) -> Chosen {
    let mut s = settings.clone();
    let mut auto = Vec::new();
    let mut reasons = Vec::new();
    if s.material_types.is_empty() {
        s.material_types = material_types_for(material);
        auto.push("material_types".to_string());
        reasons.push(format!(
            "素材類型：依教材內容判斷為「{}」。",
            s.material_types.join("、")
        ));
    }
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
    if s.levels.is_empty() {
        s.levels = vec![Level::Standard];
        let mixed = MIXED_ABILITY_HINTS
            .iter()
            .any(|h| class_profile.contains(h));
        let hard = hard_share.is_some_and(|h| h >= 0.08);
        if mixed || hard {
            s.levels.insert(0, Level::Basic);
        }
        auto.push("levels".to_string());
        reasons.push(if mixed {
            "版本：班級特性提到程度差異，所以產生基礎版與一般版。".to_string()
        } else if hard {
            "版本：教材中超出第 4 級的詞偏多，所以產生基礎版與一般版。".to_string()
        } else {
            "版本：預設產生一般版。".to_string()
        });
    }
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
    }
}

// ---------------------------------------------------------------- titles and file names

/// The worksheet's printed title: the material's title when it has one.
pub fn auto_title(material: &Material) -> String {
    let t = material.title.trim();
    if t.is_empty() {
        "Worksheet".to_string()
    } else {
        format!("{t}: Worksheet")
    }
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
    let base = [
        material.title.trim(),
        lesson_title.unwrap_or_default().trim(),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or("");
    if base.is_empty() {
        "學習單".to_string()
    } else {
        safe_filename(&format!("{base} 學習單"))
    }
}
