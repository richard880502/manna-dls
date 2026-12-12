use super::*;

// ---------------------------------------------------------------- what the model returns

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawOutlineItem {
    pub title_pattern: String,
    pub per_paragraph: bool,
}

/// Call A: the outline and the header facts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawOutline {
    pub worksheet_kind: String,
    pub instruction_language: String,
    pub header_fields: Vec<String>,
    pub shows_objectives: bool,
    pub includes_passage_text: bool,
    pub outline: Vec<RawOutlineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawSection {
    pub title_pattern: String,
    pub purpose: String,
    pub block_kind: String,
    pub student_tasks: Vec<String>,
    pub answer_formats: Vec<String>,
    pub item_count: i64,
    pub text_scope: String,
    pub scaffolds: Vec<String>,
    /// `worksheet_template_details` version 3; absent from an older output.
    #[serde(default)]
    pub supports: Vec<RawSupport>,
    pub instruction_style: String,
    pub item_patterns: Vec<String>,
    pub needs_external_material: bool,
}

/// One support box as the extraction wrote it (`role` is checked when it is cleaned up).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RawSupport {
    pub heading: String,
    pub role: String,
    pub pattern: String,
}

/// Call B: one section per outline item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawDetails {
    pub sections: Vec<RawSection>,
    pub generation_options: Vec<String>,
    pub style_notes: Vec<String>,
}
