use super::*;

// ---------------------------------------------------------------- the document

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WsTemplate {
    pub worksheet_kind: String,
    pub instruction_language: String,
    pub header_fields: Vec<String>,
    pub shows_objectives: bool,
    pub includes_passage_text: bool,
    pub sections: Vec<WsTemplateSection>,
    pub generation_options: Vec<String>,
    pub style_notes: Vec<String>,
}

impl Default for WsTemplate {
    fn default() -> Self {
        Self {
            worksheet_kind: String::new(),
            instruction_language: INSTRUCTION_LANGUAGES[0].to_string(),
            header_fields: Vec::new(),
            shows_objectives: false,
            includes_passage_text: false,
            sections: Vec::new(),
            generation_options: Vec::new(),
            style_notes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WsTemplateSection {
    /// "s1", "s2"…: stable across edits.
    pub id: String,
    pub title_pattern: String,
    pub purpose: String,
    pub block_kind: BlockKind,
    /// Repeated once per paragraph of the new material.
    pub per_paragraph: bool,
    pub student_tasks: Vec<String>,
    pub answer_formats: Vec<String>,
    pub item_count: i64,
    pub text_scope: String,
    pub scaffolds: Vec<String>,
    /// The sample's labelled support boxes in this section, in the sample's order, each with its
    /// own heading ("Directions", "Sentence Frame for Sharing", "Word Bank"…). A block made from
    /// the section prints each one separately under that heading. Empty for a section without
    /// any, and for a template read before supports existed (its block prints one scaffold of
    /// its first kind, as before); absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<WsTemplateSupport>,
    pub instruction_style: String,
    /// Patterns of the numbered questions only: a frame is a support, never an item pattern.
    pub item_patterns: Vec<String>,
    /// Needs a video, recording, image or other text the teacher must supply.
    pub needs_external_material: bool,
}

/// What a support box of the sample is for. Each role prints as one scaffold kind of the spec
/// ([`SupportRole::kind`]); the box keeps the sample's heading.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SupportRole {
    /// Short imperative steps, no blanks (清楚的分步指示及完成順序, procedural).
    Directions,
    /// Sentences with blanks the student completes in writing (句型框架).
    #[default]
    SentenceFrame,
    /// A frame for sharing aloud; it may open with a greeting ("Hi! In Paragraph 2, …"). Never a
    /// numbered question (句型框架).
    SharingFrame,
    /// Words only (字詞表).
    WordBank,
    /// Short hints or prompts (提示與追問).
    Hints,
    /// Questions that guide the thinking, not answered on the sheet (引導問題).
    GuidingQuestions,
    /// A worked example (作答示例).
    Example,
}

impl SupportRole {
    pub const ALL: [Self; 7] = [
        Self::Directions,
        Self::SentenceFrame,
        Self::SharingFrame,
        Self::WordBank,
        Self::Hints,
        Self::GuidingQuestions,
        Self::Example,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Directions => "directions",
            Self::SentenceFrame => "sentence_frame",
            Self::SharingFrame => "sharing_frame",
            Self::WordBank => "word_bank",
            Self::Hints => "hints",
            Self::GuidingQuestions => "guiding_questions",
            Self::Example => "example",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s.trim())
    }

    /// The role a scaffold kind is printed for, if any (a sentence frame is a writing frame).
    pub fn of_kind(kind: &str) -> Option<Self> {
        [
            Self::Directions,
            Self::SentenceFrame,
            Self::WordBank,
            Self::Hints,
            Self::GuidingQuestions,
            Self::Example,
        ]
        .into_iter()
        .find(|r| r.kind() == kind)
    }

    /// The scaffold kind it prints as.
    pub fn kind(self) -> &'static str {
        match self {
            Self::Directions => KIND_STEPS,
            Self::SentenceFrame | Self::SharingFrame => KIND_FRAMES,
            Self::WordBank => KIND_WORD_LIST,
            Self::Hints => "提示與追問",
            Self::GuidingQuestions => KIND_GUIDING,
            Self::Example => KIND_EXAMPLE,
        }
    }

    pub fn kind_type(self) -> ScaffoldType {
        if self == Self::Directions {
            ScaffoldType::Procedural
        } else {
            ScaffoldType::Verbal
        }
    }

    /// The heading a box of this role gets when the sample gave it none.
    pub fn default_heading(self) -> &'static str {
        match self {
            Self::Directions => "Directions",
            Self::SentenceFrame => "Sentence Frames",
            Self::SharingFrame => "Sentence Frame for Sharing",
            Self::WordBank => "Word Bank",
            Self::Hints => "Hints",
            Self::GuidingQuestions => "Guiding Questions",
            Self::Example => "Example",
        }
    }
}

/// One labelled support box of the sample.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WsTemplateSupport {
    /// The sample's own heading, word for word (≤60).
    pub heading: String,
    pub role: SupportRole,
    /// What the box holds, as a reusable pattern with placeholders and blanks (≤300, may be
    /// empty).
    pub pattern: String,
}

/// Keeps the labels in the order given, without duplicates; one outside `allowed` is an error
/// naming it.
fn check_labels(what: &str, list: &[String], allowed: &[&str]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for label in list {
        let label = label.trim();
        if !allowed.contains(&label) {
            return Err(format!(
                "「{}」不是「{what}」的選項。",
                clip_chars(label, 40)
            ));
        }
        if !out.iter().any(|l| l == label) {
            out.push(label.to_string());
        }
    }
    Ok(out)
}

/// The labels of `list` that are in `allowed`, in the order given, without duplicates.
pub(super) fn keep_labels(list: &[String], allowed: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for label in list {
        let label = label.trim();
        if allowed.contains(&label) && !out.iter().any(|l| l == label) {
            out.push(label.to_string());
        }
    }
    out
}

fn trimmed_lines(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Lowest unused `s<n>` id.
fn next_id(taken: &HashSet<String>) -> String {
    (1..)
        .map(|n| format!("s{n}"))
        .find(|id| !taken.contains(id))
        .expect("an unused id")
}

impl WsTemplate {
    /// Checks a template the teacher saved. Labels must come from the spec's fixed sets (400
    /// otherwise, with a Chinese message); text is trimmed, empty lines are dropped and a
    /// section without an id gets a new one. Section ids must be unique.
    pub fn validate(&mut self) -> Result<(), String> {
        self.worksheet_kind = self.worksheet_kind.trim().to_string();
        max_chars("學習單類型", &self.worksheet_kind, MAX_KIND_CHARS)?;
        if !INSTRUCTION_LANGUAGES.contains(&self.instruction_language.as_str()) {
            return Err(format!(
                "「{}」不是「指示語言」的選項（英文、中文、中英並用）。",
                clip_chars(&self.instruction_language, 40)
            ));
        }
        self.header_fields = trimmed_lines(&self.header_fields);
        if self.header_fields.len() > MAX_HEADER_FIELDS {
            return Err(format!("表頭欄位最多 {MAX_HEADER_FIELDS} 個。"));
        }
        for f in &self.header_fields {
            max_chars("表頭欄位", f, MAX_HEADER_FIELD_CHARS)?;
        }
        if self.sections.is_empty() || self.sections.len() > MAX_SECTIONS {
            return Err(format!("版型需要 1 到 {MAX_SECTIONS} 個區塊。"));
        }
        let mut taken: HashSet<String> = HashSet::new();
        for s in &self.sections {
            let id = s.id.trim();
            if id.is_empty() {
                continue;
            }
            if id.chars().count() > MAX_ID_CHARS {
                return Err(format!("區塊的 id 最多 {MAX_ID_CHARS} 個字元。"));
            }
            if !taken.insert(id.to_string()) {
                return Err(format!("區塊的 id「{}」重複。", clip_chars(id, 40)));
            }
        }
        let all_tasks = student_tasks();
        let all_kinds = scaffold_kinds();
        for (i, s) in self.sections.iter_mut().enumerate() {
            let at = |m: String| format!("第 {} 個區塊：{m}", i + 1);
            s.id = s.id.trim().to_string();
            if s.id.is_empty() {
                s.id = next_id(&taken);
                taken.insert(s.id.clone());
            }
            s.title_pattern = s.title_pattern.trim().to_string();
            if s.title_pattern.is_empty() {
                return Err(at("標題不能是空的。".to_string()));
            }
            max_chars("標題", &s.title_pattern, MAX_TITLE_CHARS).map_err(at)?;
            s.purpose = s.purpose.trim().to_string();
            max_chars("用途說明", &s.purpose, MAX_PURPOSE_CHARS).map_err(at)?;
            s.student_tasks = check_labels("學生任務", &s.student_tasks, &all_tasks).map_err(at)?;
            s.answer_formats =
                check_labels("作答方式", &s.answer_formats, &ANSWER_FORMATS).map_err(at)?;
            if !(1..=MAX_ITEM_COUNT).contains(&s.item_count) {
                return Err(at(format!("題數需為 1 到 {MAX_ITEM_COUNT}。")));
            }
            s.text_scope = s.text_scope.trim().to_string();
            max_chars("課文範圍", &s.text_scope, MAX_TEXT_SCOPE_CHARS).map_err(at)?;
            s.scaffolds = check_labels("鷹架", &s.scaffolds, &all_kinds).map_err(at)?;
            if s.supports.len() > MAX_SUPPORTS {
                return Err(at(format!("提示框最多 {MAX_SUPPORTS} 個。")));
            }
            for sup in &mut s.supports {
                sup.heading = sup.heading.trim().to_string();
                if sup.heading.is_empty() {
                    return Err(at("提示框的標題不能是空的。".to_string()));
                }
                max_chars("提示框的標題", &sup.heading, MAX_SUPPORT_HEADING_CHARS).map_err(at)?;
                sup.pattern = sup.pattern.trim().to_string();
                max_chars("提示框的樣式", &sup.pattern, MAX_SUPPORT_PATTERN_CHARS).map_err(at)?;
            }
            s.instruction_style = s.instruction_style.trim().to_string();
            max_chars(
                "指示語寫法",
                &s.instruction_style,
                MAX_INSTRUCTION_STYLE_CHARS,
            )
            .map_err(at)?;
            s.item_patterns = trimmed_lines(&s.item_patterns);
            if s.item_patterns.len() > MAX_ITEM_PATTERNS {
                return Err(at(format!("題型樣式最多 {MAX_ITEM_PATTERNS} 條。")));
            }
            for p in &s.item_patterns {
                max_chars("題型樣式", p, MAX_ITEM_PATTERN_CHARS).map_err(at)?;
            }
        }
        self.generation_options =
            check_labels("產生設定", &self.generation_options, &GENERATION_OPTIONS)?;
        self.style_notes = trimmed_lines(&self.style_notes);
        if self.style_notes.len() > MAX_STYLE_NOTES {
            return Err(format!("設計習慣最多 {MAX_STYLE_NOTES} 條。"));
        }
        for n in &self.style_notes {
            max_chars("設計習慣", n, MAX_STYLE_NOTE_CHARS)?;
        }
        Ok(())
    }

    pub fn section(&self, id: &str) -> Option<&WsTemplateSection> {
        self.sections.iter().find(|s| s.id == id)
    }
}
