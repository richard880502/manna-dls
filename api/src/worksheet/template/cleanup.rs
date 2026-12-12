use super::*;

// ---------------------------------------------------------------- clean-up of an extraction

static SPECIFIC_PARAGRAPHS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)第\s*[0-9０-９一二三四五六七八九十]+\s*(段|[-–~、,，至到和與及])|\b(paragraphs?|para\.?|p)\s*[0-9]+",
    )
    .expect("valid regex")
});

/// True when a section's text scope names one or a few specific paragraphs (「第 2 段」,
/// "Paragraphs 2–3", "P4"), not every paragraph.
pub fn names_specific_paragraphs(text_scope: &str) -> bool {
    let s = text_scope.to_lowercase();
    let every = [
        "逐段",
        "每段",
        "每一段",
        "各段",
        "each paragraph",
        "every paragraph",
        "per paragraph",
    ];
    if every.iter().any(|k| s.contains(k)) {
        return false;
    }
    SPECIFIC_PARAGRAPHS.is_match(&s)
}

fn clip_trim(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

fn clip_list(list: &[String], count: usize, max: usize) -> Vec<String> {
    list.iter()
        .map(|s| clip_trim(s, max))
        .filter(|s| !s.is_empty())
        .take(count)
        .collect()
}

/// Turns the two extraction outputs into a template, leniently: section ids are assigned,
/// `item_count` is clamped to 1–12, labels outside the fixed lists are dropped, text is cut to
/// its limit, at most 12 sections are kept, and `per_paragraph` is switched off when the text
/// scope names specific paragraphs. The result passes [`WsTemplate::validate`].
pub fn from_extraction(outline: &RawOutline, details: &RawDetails) -> WsTemplate {
    let all_tasks = student_tasks();
    let all_kinds = scaffold_kinds();
    let sections: Vec<WsTemplateSection> = outline
        .outline
        .iter()
        .zip(details.sections.iter())
        .take(MAX_SECTIONS)
        .enumerate()
        .map(|(i, (o, d))| {
            let mut title = clip_trim(&d.title_pattern, MAX_TITLE_CHARS);
            if title.is_empty() {
                title = clip_trim(&o.title_pattern, MAX_TITLE_CHARS);
            }
            if title.is_empty() {
                title = format!("區塊 {}", i + 1);
            }
            let text_scope = clip_trim(&d.text_scope, MAX_TEXT_SCOPE_CHARS);
            let block_kind = match d.block_kind.trim() {
                "warmup" => BlockKind::Warmup,
                "exit_ticket" => BlockKind::ExitTicket,
                _ => BlockKind::Activity,
            };
            let mut section = WsTemplateSection {
                id: format!("s{}", i + 1),
                title_pattern: title,
                purpose: clip_trim(&d.purpose, MAX_PURPOSE_CHARS),
                block_kind,
                per_paragraph: o.per_paragraph && !names_specific_paragraphs(&text_scope),
                student_tasks: keep_labels(&d.student_tasks, &all_tasks),
                answer_formats: keep_labels(&d.answer_formats, &ANSWER_FORMATS),
                item_count: d.item_count.clamp(1, MAX_ITEM_COUNT),
                text_scope,
                scaffolds: keep_labels(&d.scaffolds, &all_kinds),
                supports: supports_from(&d.supports),
                instruction_style: clip_trim(&d.instruction_style, MAX_INSTRUCTION_STYLE_CHARS),
                item_patterns: clip_list(
                    &d.item_patterns,
                    MAX_ITEM_PATTERNS,
                    MAX_ITEM_PATTERN_CHARS,
                ),
                needs_external_material: d.needs_external_material,
            };
            settle_supports(&mut section);
            section
        })
        .collect();
    let sections = drop_header_section(sections);
    let language = outline.instruction_language.trim();
    WsTemplate {
        worksheet_kind: clip_trim(&outline.worksheet_kind, MAX_KIND_CHARS),
        instruction_language: if INSTRUCTION_LANGUAGES.contains(&language) {
            language.to_string()
        } else {
            INSTRUCTION_LANGUAGES[0].to_string()
        },
        header_fields: clip_list(
            &outline.header_fields,
            MAX_HEADER_FIELDS,
            MAX_HEADER_FIELD_CHARS,
        ),
        shows_objectives: outline.shows_objectives,
        includes_passage_text: outline.includes_passage_text,
        sections,
        generation_options: keep_labels(&details.generation_options, &GENERATION_OPTIONS),
        style_notes: clip_list(&details.style_notes, MAX_STYLE_NOTES, MAX_STYLE_NOTE_CHARS),
    }
}

/// The support boxes the extraction wrote, leniently: a role outside the set drops the box, an
/// empty heading becomes the role's default heading, text is cut to its limit, at most
/// [`MAX_SUPPORTS`].
fn supports_from(raw: &[RawSupport]) -> Vec<WsTemplateSupport> {
    raw.iter()
        .filter_map(|r| {
            let role = SupportRole::parse(&r.role)?;
            let mut heading = clip_trim(&r.heading, MAX_SUPPORT_HEADING_CHARS);
            if heading.is_empty() {
                heading = role.default_heading().to_string();
            }
            Some(WsTemplateSupport {
                heading,
                role,
                pattern: clip_trim(&r.pattern, MAX_SUPPORT_PATTERN_CHARS),
            })
        })
        .take(MAX_SUPPORTS)
        .collect()
}

/// A pattern that is a support box of the sample with its label: 「Directions: Underline …」,
/// 「Sentence Frame for Sharing: Hi! …」 (a template read before supports wrote them so). The
/// label as written, its role and what follows it.
static LABELLED_BOX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(directions?|sentence\s+frames?\s+for\s+sharing|sharing\s+frames?|sentence\s+frames?|sentence\s+starters?|word\s+banks?|hints?|tips|guiding\s+questions|examples?)\s*[:：]\s*(.+)$",
    )
    .expect("valid regex")
});

fn labelled_box(pattern: &str) -> Option<(String, SupportRole, String)> {
    let c = LABELLED_BOX.captures(pattern)?;
    let label = crate::text::collapse_ws(&c[1]);
    let key = label.to_lowercase();
    let role = if key.starts_with("direction") {
        SupportRole::Directions
    } else if key.contains("sharing") {
        SupportRole::SharingFrame
    } else if key.starts_with("sentence") {
        SupportRole::SentenceFrame
    } else if key.starts_with("word") {
        SupportRole::WordBank
    } else if key.starts_with("hint") || key == "tips" {
        SupportRole::Hints
    } else if key.starts_with("guiding") {
        SupportRole::GuidingQuestions
    } else {
        SupportRole::Example
    };
    Some((label, role, c[2].trim().to_string()))
}

/// A frame (or another support box) is never a question pattern (a teacher found her 「Sentence
/// Frame for Sharing」 numbered as a question in every paragraph block): an item pattern that is
/// a labelled box (「Directions: …」, [`labelled_box`]), a greeting-led fill-in frame
/// ([`crate::worksheet::checks::greeting_frame`]) or a frame in the student's voice
/// ([`crate::worksheet::checks::sentence_frame_only`]) leaves `item_patterns` and becomes the
/// pattern of the section's box of that role, which is added (under the label as written, or the
/// role's default heading) when the section has none. A section that had no boxes and whose
/// frames came without a label keeps, first, a box of its first scaffold kind (its one scaffold
/// printed before). When the patterns were one per question (as many as `item_count`), the count
/// goes down with them.
fn frames_out_of_patterns(s: &mut WsTemplateSection) {
    use crate::worksheet::frames::{greeting_frame, sentence_frame_only};
    let one_per_item = s.item_patterns.len() as i64 == s.item_count;
    let had_supports = !s.supports.is_empty();
    let mut moved: Vec<(Option<String>, SupportRole, String)> = Vec::new();
    let mut kept = Vec::new();
    for p in std::mem::take(&mut s.item_patterns) {
        if let Some((label, role, rest)) = labelled_box(&p) {
            let rest = match role {
                SupportRole::SharingFrame => greeting_frame(&rest, "").unwrap_or(rest),
                _ => rest,
            };
            moved.push((Some(label), role, rest));
        } else if let Some(frame) = greeting_frame(&p, "") {
            moved.push((None, SupportRole::SharingFrame, frame));
        } else if sentence_frame_only(&p, "") {
            moved.push((None, SupportRole::SentenceFrame, p));
        } else {
            kept.push(p);
        }
    }
    s.item_patterns = kept;
    if moved.is_empty() {
        return;
    }
    if !had_supports && moved.iter().all(|(label, _, _)| label.is_none()) {
        let first = s.scaffolds.iter().find_map(|k| SupportRole::of_kind(k));
        if let Some(first) = first.filter(|r| moved.iter().all(|(_, role, _)| role != r)) {
            s.supports.push(WsTemplateSupport {
                heading: first.default_heading().to_string(),
                role: first,
                pattern: String::new(),
            });
        }
    }
    let count = moved.len() as i64;
    for (label, role, text) in moved {
        let text = clip_trim(&text, MAX_SUPPORT_PATTERN_CHARS);
        match s.supports.iter().position(|x| x.role == role) {
            Some(at) if s.supports[at].pattern.is_empty() => s.supports[at].pattern = text,
            Some(_) => {}
            None if s.supports.len() < MAX_SUPPORTS => s.supports.push(WsTemplateSupport {
                heading: label
                    .map(|l| clip_trim(&l, MAX_SUPPORT_HEADING_CHARS))
                    .unwrap_or_else(|| role.default_heading().to_string()),
                role,
                pattern: text,
            }),
            None => {}
        }
    }
    if one_per_item {
        s.item_count = (s.item_count - count).max(1);
    }
}

/// A section read before supports existed, brought up to date: its labelled boxes and frames
/// move out of the question patterns ([`frames_out_of_patterns`]) and its kinds follow
/// ([`kinds_of_supports`]). A section whose patterns hold no box stays as it is.
fn settle_supports(s: &mut WsTemplateSection) {
    frames_out_of_patterns(s);
    kinds_of_supports(s);
}

impl WsTemplate {
    /// The template as a worksheet is generated from it: sections read before supports existed
    /// get the boxes their question patterns hold ([`settle_supports`]). The stored versions are
    /// not changed; a section that has boxes is used as it is.
    pub fn for_generation(mut self) -> Self {
        for s in self.sections.iter_mut().filter(|s| s.supports.is_empty()) {
            settle_supports(s);
        }
        self
    }
}

/// The scaffold kinds of a section include those its support boxes print as.
fn kinds_of_supports(s: &mut WsTemplateSection) {
    for sup in &s.supports {
        let kind = sup.role.kind();
        if !s.scaffolds.iter().any(|k| k == kind) {
            s.scaffolds.push(kind.to_string());
        }
    }
}
