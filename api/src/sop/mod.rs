//! 課例 SOP (seven-stage lesson preparation): the document model, paragraph splitting and the
//! validation applied before a version is stored. Contract: docs/API.md「Phase 2.1」.
//!
//! Nothing in the document is required. The server never writes AI output into it: adopting a
//! suggestion is the client putting it into the document (with `origin`) and saving as usual.

pub mod ai;
pub mod checks;
pub mod fake;
pub mod schemas;
pub mod stages;
pub mod store;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::curriculum::CurriculumItem;
use crate::validation::{max_chars, unique_ids, MAX_FIELD_CHARS};

/// Upper bound for the pasted material (same as unit materials and 我的範例).
/// Upper bound for any list in the SOP document.
pub const MAX_LIST_ITEMS: usize = 200;

// ---------------------------------------------------------------- document

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Teacher,
    AiAdopted,
    AiEdited,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveType {
    Content,
    Language,
}

impl ObjectiveType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Content => "內容目標",
            Self::Language => "語言目標",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    Linked,
    #[default]
    Unlinked,
}

/// 資訊處理功能 (spec §2, §8): 發現／整理／分析／比較／創造資訊.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfoFunction {
    Discover,
    Organize,
    Analyze,
    Compare,
    Create,
}

impl InfoFunction {
    /// The verb of a block title for this function (「Find」 for 發現資訊).
    pub fn verb(self) -> &'static str {
        match self {
            Self::Discover => "Find",
            Self::Organize => "Organize",
            Self::Analyze => "Analyze",
            Self::Compare => "Compare",
            Self::Create => "Create",
        }
    }
}

/// What an exit-ticket item is for (spec §2 step 7).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExitKind {
    #[default]
    Formative,
    Reflection,
    Questions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Feature {
    pub id: String,
    pub feature: String,
    pub evidence: String,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ParagraphAnalysis {
    pub paragraph_id: String,
    pub function: String,
    pub summary: String,
    pub features: Vec<Feature>,
    pub origin: Origin,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct LanguageFocus {
    pub id: String,
    pub kind: String,
    pub item: String,
    pub paragraph_id: Option<String>,
    pub evidence: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Analysis {
    pub text_type: String,
    pub main_idea: String,
    pub structure: String,
    pub overall_origin: Origin,
    pub language_focus: Vec<LanguageFocus>,
    pub paragraphs: Vec<ParagraphAnalysis>,
}

/// A link from an objective to a 108 curriculum item. Everything except `item_code` and `why`
/// is filled in by the server from `knowledge_items`; what a client sends there is ignored.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct CurriculumLink {
    pub item_code: String,
    pub why: String,
    /// The code as printed in the source (`3-Ⅴ-7`); `item_code` is the knowledge base's own.
    pub official_code: String,
    pub title: String,
    pub text: String,
    pub category: String,
    pub source_doc: String,
    pub source_version: String,
    pub source_page: String,
}

impl CurriculumLink {
    pub fn from_item(item: &CurriculumItem, why: &str) -> Self {
        Self {
            item_code: item.item_code.clone(),
            why: why.to_string(),
            official_code: item.official_code.clone(),
            title: item.title.clone(),
            text: item.content.clone(),
            category: item.category.clone(),
            source_doc: item.source_doc.clone(),
            source_version: item.source_version.clone(),
            source_page: item.source_page.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Objective {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ObjectiveType,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub student_facing_en: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub paragraph_ids: Vec<String>,
    #[serde(default)]
    pub links: Vec<CurriculumLink>,
    #[serde(default)]
    pub link_status: LinkStatus,
    #[serde(default)]
    pub origin: Origin,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ParagraphGoal {
    pub paragraph_id: String,
    pub objective_ids: Vec<String>,
    pub note: String,
    /// Who wrote it (`teacher` for everything saved before suggestions were possible).
    pub origin: Origin,
}

/// The three scaffold types of spec §3. Procedural scaffolds are a plain editable field for now.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Scaffolds {
    pub verbal: String,
    pub instructional: String,
    pub procedural: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub function: Option<InfoFunction>,
    pub text: String,
    pub scaffolds: Scaffolds,
    pub origin: Origin,
    /// 作答方式 (one of the generator's labels; empty: not chosen).
    pub answer_format: String,
    /// The choices of a 選擇題 or the items of a 配對題.
    pub options: Vec<String>,
    /// Reference answer (teacher version only).
    pub answer: String,
    /// A verbatim piece of the paragraph(s) the answer rests on.
    pub evidence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom: Option<crate::worksheet::Bloom>,
}

/// Questions or tasks for one paragraph, or for several merged paragraphs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TaskBlock {
    pub id: String,
    pub paragraph_ids: Vec<String>,
    pub tasks: Vec<Task>,
    /// 學生任務 labels chosen for this block (the generator's own labels, spec §5.2).
    pub student_tasks: Vec<String>,
    /// 作答方式 labels chosen for this block (spec §5.3).
    pub answer_formats: Vec<String>,
    /// The labels Manna chose when the block was adopted from a suggestion (shown with a star
    /// even if the teacher has changed the selection since).
    pub ai_student_tasks: Vec<String>,
    pub ai_answer_formats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WarmupActivity {
    pub id: String,
    pub text: String,
    pub scaffolds: Scaffolds,
    pub origin: Origin,
    /// One level per generated prompt, in the order they appear in the activity text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prompt_blooms: Vec<Option<crate::worksheet::Bloom>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct VocabularyItem {
    pub id: String,
    pub word: String,
    pub note: String,
    pub origin: Origin,
    /// The word's level in the CEEC list. Always set by the server from the word list when the
    /// document is saved; what a client sends is ignored.
    pub level: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Warmup {
    pub background: Vec<WarmupActivity>,
    pub vocabulary: Vec<VocabularyItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ExitItem {
    pub id: String,
    pub kind: ExitKind,
    pub text: String,
    pub origin: Origin,
    /// The objective a formative item checks (id of a step 3 objective; empty: none).
    pub objective_id: String,
    /// Reference answer of a formative item (teacher version only).
    pub answer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom: Option<crate::worksheet::Bloom>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ExitTicket {
    pub items: Vec<ExitItem>,
}

/// What the teacher chose for the worksheet while going through the steps (spec §7). `None`:
/// not chosen, the worksheet's default derived from the rest of the SOP is used. The per-paragraph
/// 學生任務 and 作答方式 live on the task blocks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SopOptions {
    pub material_types: Option<Vec<String>>,
    pub generation: Option<Vec<String>>,
    pub levels: Option<Vec<crate::worksheet::Level>>,
    pub minutes: Option<i32>,
    /// Whether the worksheet ends with an exit ticket (`None`: yes).
    pub exit_ticket: Option<bool>,
}

/// The whole SOP document of one version (`lesson_sop_versions.content`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SopContent {
    pub analysis: Analysis,
    pub objectives: Vec<Objective>,
    pub paragraph_goals: Vec<ParagraphGoal>,
    pub task_blocks: Vec<TaskBlock>,
    pub warmup: Warmup,
    pub exit_ticket: ExitTicket,
    pub options: SopOptions,
}

// ---------------------------------------------------------------- paragraph references
//
// Paragraph ids (`p3`) are only unique inside one material. The SOP document refers to them by
// that bare id, so a bare reference always means "a paragraph of the material this version
// points at". When a lesson stops using a material (another one is picked, it is taken off the
// lesson, or it is deleted) the references to it are renamed `m<material id>-p3`: they can no
// longer be mistaken for a paragraph of the next material, and they come back if the teacher
// returns to the first one. The frontend shows references it cannot resolve as 「原段落已變更」.

fn each_paragraph_ref(content: &mut SopContent, mut f: impl FnMut(&mut String)) {
    for focus in &mut content.analysis.language_focus {
        if let Some(id) = focus.paragraph_id.as_mut() {
            f(id);
        }
    }
    for p in &mut content.analysis.paragraphs {
        f(&mut p.paragraph_id);
    }
    for o in &mut content.objectives {
        o.paragraph_ids.iter_mut().for_each(&mut f);
    }
    for g in &mut content.paragraph_goals {
        f(&mut g.paragraph_id);
    }
    for b in &mut content.task_blocks {
        b.paragraph_ids.iter_mut().for_each(&mut f);
    }
}

/// `m12-p3`: a reference to a paragraph of material 12, which this version does not point at.
pub fn is_foreign_paragraph_ref(id: &str) -> bool {
    id.strip_prefix('m')
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(digits, tail)| {
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && !tail.is_empty()
        })
}

/// Marks every bare paragraph reference as belonging to `material_id`.
pub fn namespace_paragraph_refs(content: &mut SopContent, material_id: i64) {
    each_paragraph_ref(content, |id| {
        if !id.trim().is_empty() && !is_foreign_paragraph_ref(id) {
            *id = format!("m{material_id}-{id}");
        }
    });
}

/// The reverse: references to `material_id` become bare again.
pub fn restore_paragraph_refs(content: &mut SopContent, material_id: i64) {
    let prefix = format!("m{material_id}-");
    each_paragraph_ref(content, |id| {
        if let Some(bare) = id.strip_prefix(&prefix) {
            *id = bare.to_string();
        }
    });
}

/// What stands where a verbatim quote of a deleted material used to be.
pub const DELETED_MATERIAL_MARK: &str = "［教材已刪除］";

/// Removes the verbatim quotes (`evidence`) taken from material `material_id`. `current` says
/// whether this version points at that material, i.e. whether bare references are its. The
/// teacher's own words (function, summary, explanation, notes) stay. Returns whether anything
/// changed.
pub fn scrub_material_evidence(content: &mut SopContent, material_id: i64, current: bool) -> bool {
    let prefix = format!("m{material_id}-");
    let belongs = |id: Option<&str>| match id {
        Some(id) if id.starts_with(&prefix) => true,
        Some(id) => current && !is_foreign_paragraph_ref(id),
        None => current,
    };
    let mut changed = false;
    let mut scrub = |evidence: &mut String| {
        if !evidence.trim().is_empty() && evidence != DELETED_MATERIAL_MARK {
            *evidence = DELETED_MATERIAL_MARK.to_string();
            changed = true;
        }
    };
    for focus in &mut content.analysis.language_focus {
        if belongs(focus.paragraph_id.as_deref()) {
            scrub(&mut focus.evidence);
        }
    }
    for p in &mut content.analysis.paragraphs {
        if belongs(Some(&p.paragraph_id)) {
            p.features.iter_mut().for_each(|f| scrub(&mut f.evidence));
        }
    }
    for b in &mut content.task_blocks {
        let from_it = if b.paragraph_ids.is_empty() {
            current
        } else {
            b.paragraph_ids.iter().any(|id| belongs(Some(id)))
        };
        if from_it {
            b.tasks.iter_mut().for_each(|t| scrub(&mut t.evidence));
        }
    }
    changed
}

// ---------------------------------------------------------------- validation

struct Validator {
    error: Option<String>,
}

impl Validator {
    fn fail(&mut self, msg: String) {
        if self.error.is_none() {
            self.error = Some(msg);
        }
    }

    fn text(&mut self, what: &str, s: &str) {
        if let Err(msg) = max_chars(what, s, MAX_FIELD_CHARS) {
            self.fail(msg);
        }
    }

    fn list(&mut self, what: &str, len: usize) {
        if len > MAX_LIST_ITEMS {
            self.fail(format!("{what}最多 {MAX_LIST_ITEMS} 項。"));
        }
    }

    /// Ids are made by the client; they only have to be present, short and unique in their list.
    fn ids<'a>(&mut self, what: &str, ids: impl Iterator<Item = &'a str>) {
        if let Err(msg) = unique_ids(what, ids) {
            self.fail(msg);
        }
    }

    /// Labels must be the generator's own (spec §5: never renamed, never extended).
    fn labels(&mut self, what: &str, labels: &[String], allowed: &[&str]) {
        self.list(what, labels.len());
        if let Some(bad) = labels.iter().find(|l| !allowed.contains(&l.as_str())) {
            self.fail(format!("{what}「{bad}」不在可選的清單裡。"));
        }
    }

    fn scaffolds(&mut self, s: &Scaffolds) {
        self.text("語言鷹架", &s.verbal);
        self.text("教學鷹架", &s.instructional);
        self.text("程序鷹架", &s.procedural);
    }
}

/// Size and id checks. No field is required: an empty document is valid.
pub fn validate(content: &SopContent) -> Result<(), String> {
    let mut v = Validator { error: None };
    let a = &content.analysis;
    v.text("文體", &a.text_type);
    v.text("主旨", &a.main_idea);
    v.text("結構", &a.structure);
    v.list("語言重點", a.language_focus.len());
    v.ids("語言重點", a.language_focus.iter().map(|f| f.id.as_str()));
    for f in &a.language_focus {
        v.text("語言重點", &f.kind);
        v.text("語言重點", &f.item);
        v.text("語言重點的原文", &f.evidence);
        v.text("語言重點的說明", &f.note);
    }
    v.list("段落分析", a.paragraphs.len());
    v.ids(
        "段落分析",
        a.paragraphs.iter().map(|p| p.paragraph_id.as_str()),
    );
    for p in &a.paragraphs {
        v.text("段落功能", &p.function);
        v.text("段落摘要", &p.summary);
        v.list("寫作特色", p.features.len());
        v.ids("寫作特色", p.features.iter().map(|f| f.id.as_str()));
        for f in &p.features {
            v.text("寫作特色", &f.feature);
            v.text("寫作特色的原文", &f.evidence);
            v.text("寫作特色的說明", &f.explanation);
        }
    }
    v.list("目標", content.objectives.len());
    v.ids("目標", content.objectives.iter().map(|o| o.id.as_str()));
    for o in &content.objectives {
        v.text("目標", &o.text);
        v.text("學生版目標", &o.student_facing_en);
        v.text("推薦理由", &o.reason);
        v.list("目標對應的段落", o.paragraph_ids.len());
        v.list("課綱連結", o.links.len());
        for l in &o.links {
            v.text("課綱連結的說明", &l.why);
        }
    }
    v.list("逐段整合", content.paragraph_goals.len());
    v.ids(
        "逐段整合",
        content
            .paragraph_goals
            .iter()
            .map(|g| g.paragraph_id.as_str()),
    );
    for g in &content.paragraph_goals {
        v.list("段落對應的目標", g.objective_ids.len());
        v.text("逐段整合的筆記", &g.note);
    }
    v.list("問題或任務區塊", content.task_blocks.len());
    v.ids(
        "問題或任務區塊",
        content.task_blocks.iter().map(|b| b.id.as_str()),
    );
    for b in &content.task_blocks {
        v.list("區塊的段落", b.paragraph_ids.len());
        v.list("問題或任務", b.tasks.len());
        v.ids("問題或任務", b.tasks.iter().map(|t| t.id.as_str()));
        v.labels(
            "學生任務",
            &b.student_tasks,
            &crate::worksheet::student_tasks(),
        );
        v.labels(
            "作答方式",
            &b.answer_formats,
            &crate::worksheet::ANSWER_FORMATS,
        );
        v.labels(
            "Manna 選的學生任務",
            &b.ai_student_tasks,
            &crate::worksheet::student_tasks(),
        );
        v.labels(
            "Manna 選的作答方式",
            &b.ai_answer_formats,
            &crate::worksheet::ANSWER_FORMATS,
        );
        for t in &b.tasks {
            v.text("問題或任務", &t.text);
            v.text("參考答案", &t.answer);
            v.text("原文依據", &t.evidence);
            v.list("選項", t.options.len());
            for o in &t.options {
                v.text("選項", o);
            }
            if !t.answer_format.is_empty()
                && !crate::worksheet::ANSWER_FORMATS.contains(&t.answer_format.as_str())
            {
                v.fail(format!("作答方式「{}」不在可選的清單裡。", t.answer_format));
            }
            v.scaffolds(&t.scaffolds);
        }
    }
    let w = &content.warmup;
    v.list("暖身活動", w.background.len());
    v.ids("暖身活動", w.background.iter().map(|b| b.id.as_str()));
    for b in &w.background {
        v.text("暖身活動", &b.text);
        v.scaffolds(&b.scaffolds);
    }
    v.list("關鍵字彙", w.vocabulary.len());
    v.ids("關鍵字彙", w.vocabulary.iter().map(|x| x.id.as_str()));
    for x in &w.vocabulary {
        v.text("關鍵字彙", &x.word);
        v.text("關鍵字彙的說明", &x.note);
    }
    v.list("Exit ticket", content.exit_ticket.items.len());
    v.ids(
        "Exit ticket",
        content.exit_ticket.items.iter().map(|i| i.id.as_str()),
    );
    for i in &content.exit_ticket.items {
        v.text("Exit ticket", &i.text);
        v.text("Exit ticket 的參考答案", &i.answer);
    }
    let o = &content.options;
    if let Some(l) = &o.material_types {
        v.labels("素材類型", l, &crate::worksheet::MATERIAL_TYPES);
    }
    if let Some(l) = &o.generation {
        v.labels("產生設定", l, &crate::worksheet::GENERATION_OPTIONS);
    }
    if let Some(m) = o.minutes {
        if !crate::worksheet::MINUTES_RANGE.contains(&m) {
            v.fail(format!(
                "預計完成時間需為 {} 到 {} 分鐘；也可以不填。",
                crate::worksheet::MINUTES_RANGE.start(),
                crate::worksheet::MINUTES_RANGE.end()
            ));
        }
    }
    match v.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Every curriculum code the document links to (distinct, in first-seen order).
pub fn linked_codes(content: &SopContent) -> Vec<String> {
    let mut seen = HashSet::new();
    content
        .objectives
        .iter()
        .flat_map(|o| o.links.iter())
        .filter(|l| seen.insert(l.item_code.clone()))
        .map(|l| l.item_code.clone())
        .collect()
}

/// Replaces what the client sent for each link with the database's own text and source, drops
/// duplicate links inside an objective and derives `link_status`. A code that is not in the
/// knowledge base is an error (the code is returned): curriculum text never comes from outside.
pub fn resolve_links(
    content: &mut SopContent,
    items: &HashMap<String, CurriculumItem>,
) -> Result<(), String> {
    for o in &mut content.objectives {
        let mut seen = HashSet::new();
        let mut links = Vec::with_capacity(o.links.len());
        for l in &o.links {
            let code = l.item_code.trim();
            let Some(item) = items.get(code) else {
                return Err(code.to_string());
            };
            if seen.insert(code.to_string()) {
                links.push(CurriculumLink::from_item(item, &l.why));
            }
        }
        o.link_status = if links.is_empty() {
            LinkStatus::Unlinked
        } else {
            LinkStatus::Linked
        };
        o.links = links;
    }
    Ok(())
}

fn filled(s: &str) -> bool {
    !s.trim().is_empty()
}

/// Which of the seven steps hold something, in step order. The same rule as the workspace's
/// progress rail (`stageSummary` in web/src/lib/sop.ts): step 1 is the material, the others
/// their part of the document.
pub fn steps_done(has_material: bool, c: &SopContent) -> [bool; 7] {
    let a = &c.analysis;
    [
        has_material,
        a.paragraphs
            .iter()
            .any(|p| filled(&p.function) || filled(&p.summary) || !p.features.is_empty())
            || filled(&a.main_idea)
            || filled(&a.structure)
            || filled(&a.text_type),
        c.objectives.iter().any(|o| filled(&o.text)),
        c.paragraph_goals
            .iter()
            .any(|g| !g.objective_ids.is_empty() || filled(&g.note)),
        c.task_blocks
            .iter()
            .any(|b| b.tasks.iter().any(|t| filled(&t.text))),
        c.warmup.background.iter().any(|b| filled(&b.text))
            || c.warmup.vocabulary.iter().any(|v| filled(&v.word)),
        c.exit_ticket.items.iter().any(|i| filled(&i.text)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_refs_are_namespaced_restored_and_scrubbed() {
        let mut c: SopContent = serde_json::from_value(serde_json::json!({
            "analysis": {
                "language_focus": [
                    { "id": "f1", "item": "however", "paragraph_id": "p2", "evidence": "However, it rained." },
                    { "id": "f2", "item": "so", "paragraph_id": null, "evidence": "so we left" }
                ],
                "paragraphs": [
                    { "paragraph_id": "p1", "function": "開場",
                      "features": [{ "id": "a", "feature": "故事", "evidence": "Once upon a time" }] },
                    { "paragraph_id": "m7-p1", "function": "舊教材",
                      "features": [{ "id": "b", "feature": "引用", "evidence": "An older quote" }] }
                ]
            },
            "objectives": [{ "id": "o1", "type": "content", "paragraph_ids": ["p1", "p2"] }],
            "paragraph_goals": [{ "paragraph_id": "p2" }],
            "task_blocks": [{ "id": "b1", "paragraph_ids": ["p1"] }]
        }))
        .unwrap();
        let original = c.clone();
        assert!(is_foreign_paragraph_ref("m7-p1"));
        for bare in ["p1", "m-p1", "m7-", "mx-p1", "memo-1"] {
            assert!(!is_foreign_paragraph_ref(bare), "{bare}");
        }

        namespace_paragraph_refs(&mut c, 3);
        assert_eq!(c.analysis.paragraphs[0].paragraph_id, "m3-p1");
        assert_eq!(
            c.analysis.paragraphs[1].paragraph_id, "m7-p1",
            "already foreign"
        );
        assert_eq!(c.objectives[0].paragraph_ids, ["m3-p1", "m3-p2"]);
        assert_eq!(c.paragraph_goals[0].paragraph_id, "m3-p2");
        assert_eq!(c.task_blocks[0].paragraph_ids, ["m3-p1"]);
        assert_eq!(
            c.analysis.language_focus[0].paragraph_id.as_deref(),
            Some("m3-p2")
        );
        assert!(validate(&c).is_ok());
        restore_paragraph_refs(&mut c, 3);
        assert_eq!(c, original);

        // Deleting material 7 while the version points at another one: only its quotes go.
        let mut other = original.clone();
        assert!(scrub_material_evidence(&mut other, 7, false));
        assert_eq!(
            other.analysis.paragraphs[1].features[0].evidence,
            DELETED_MATERIAL_MARK
        );
        assert_eq!(
            other.analysis.paragraphs[0].features[0].evidence,
            "Once upon a time"
        );
        assert_eq!(other.analysis.paragraphs[1].function, "舊教材");
        // Deleting the material the version points at: every bare-referenced quote goes.
        let mut current = original.clone();
        assert!(scrub_material_evidence(&mut current, 3, true));
        assert_eq!(
            current.analysis.paragraphs[0].features[0].evidence,
            DELETED_MATERIAL_MARK
        );
        assert_eq!(
            current.analysis.language_focus[0].evidence,
            DELETED_MATERIAL_MARK
        );
        assert_eq!(
            current.analysis.language_focus[1].evidence,
            DELETED_MATERIAL_MARK
        );
        assert_eq!(
            current.analysis.paragraphs[1].features[0].evidence,
            "An older quote"
        );
        assert_eq!(current.analysis.paragraphs[0].function, "開場");
        assert!(
            !scrub_material_evidence(&mut current, 3, true),
            "nothing left to scrub"
        );
    }

    #[test]
    fn empty_document_is_valid_and_ids_must_be_unique() {
        assert!(validate(&SopContent::default()).is_ok());
        let doc: SopContent = serde_json::from_value(serde_json::json!({
            "objectives": [
                {"id": "o1", "type": "content", "text": "a"},
                {"id": "o1", "type": "language", "text": "b"}
            ]
        }))
        .unwrap();
        assert!(validate(&doc).unwrap_err().contains("重複"));
        let long: SopContent = serde_json::from_value(serde_json::json!({
            "exit_ticket": {"items": [{"id": "e1", "text": "字".repeat(MAX_FIELD_CHARS + 1)}]}
        }))
        .unwrap();
        assert!(validate(&long).is_err());
    }

    #[test]
    fn links_take_their_text_from_the_database() {
        let mut doc: SopContent = serde_json::from_value(serde_json::json!({
            "objectives": [{
                "id": "o1", "type": "content", "text": "學生能…", "link_status": "unlinked",
                "links": [
                    {"item_code": "CUR-1", "why": "因為", "text": "模型寫的條文", "source_doc": "假來源"},
                    {"item_code": "CUR-1", "why": "重複"}
                ]
            }, {"id": "o2", "type": "language", "link_status": "linked"}]
        }))
        .unwrap();
        let item = CurriculumItem {
            item_code: "CUR-1".into(),
            version: 2,
            category: "curriculum".into(),
            school_track: "general".into(),
            title: "3-V-7".into(),
            content: "官方條文".into(),
            source_doc: "課綱".into(),
            source_version: "107".into(),
            source_page: "12".into(),
            official_code: "3-Ⅴ-7".into(),
            item_kind: "learning_performance".into(),
            strand_name: String::new(),
            stage: "V".into(),
            subject: "英語文".into(),
            advanced: false,
            recurring: false,
        };
        let items = HashMap::from([("CUR-1".to_string(), item)]);
        resolve_links(&mut doc, &items).unwrap();
        let o = &doc.objectives[0];
        assert_eq!(o.links.len(), 1);
        assert_eq!(o.links[0].text, "官方條文");
        assert_eq!(o.links[0].source_doc, "課綱");
        assert_eq!(o.links[0].official_code, "3-Ⅴ-7");
        assert_eq!(o.links[0].why, "因為");
        assert_eq!(o.link_status, LinkStatus::Linked);
        assert_eq!(doc.objectives[1].link_status, LinkStatus::Unlinked);
        assert_eq!(linked_codes(&doc), vec!["CUR-1"]);

        doc.objectives[1].links.push(CurriculumLink {
            item_code: "MADE-UP".into(),
            ..Default::default()
        });
        assert_eq!(resolve_links(&mut doc, &items), Err("MADE-UP".to_string()));
    }
}
