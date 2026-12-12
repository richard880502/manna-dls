use super::*;

// ---------------------------------------------------------------- schemas

const BLOCK_KINDS: [&str; 3] = ["warmup", "activity", "exit_ticket"];

/// OUTLINE4_SCHEMA of the probe.
pub fn outline_schema() -> Value {
    obj(vec![
        ("worksheet_kind", s_max(MAX_KIND_CHARS)),
        ("instruction_language", enum_of(&INSTRUCTION_LANGUAGES)),
        (
            "header_fields",
            strings_max(MAX_HEADER_FIELDS, MAX_HEADER_FIELD_CHARS),
        ),
        ("shows_objectives", b()),
        ("includes_passage_text", b()),
        (
            "outline",
            json!({ "type": "array", "items": obj(vec![
                ("title_pattern", s_max(MAX_TITLE_CHARS)),
                ("per_paragraph", b()),
            ]), "maxItems": 20 }),
        ),
    ])
}

fn section_schema() -> Value {
    obj(vec![
        ("title_pattern", s_max(MAX_TITLE_CHARS)),
        ("purpose", s_max(MAX_PURPOSE_CHARS)),
        ("block_kind", enum_of(&BLOCK_KINDS)),
        ("student_tasks", enum_array(&student_tasks())),
        ("answer_formats", enum_array(&ANSWER_FORMATS)),
        ("item_count", json!({ "type": "integer" })),
        ("text_scope", s_max(MAX_TEXT_SCOPE_CHARS)),
        ("scaffolds", enum_array(&scaffold_kinds())),
        // Before the item patterns: what is a support box is decided first, so a frame does
        // not end up as a question pattern.
        (
            "supports",
            json!({ "type": "array", "items": obj(vec![
                ("heading", s_max(MAX_SUPPORT_HEADING_CHARS)),
                ("role", enum_of(&support_roles())),
                ("pattern", s_max(MAX_SUPPORT_PATTERN_CHARS)),
            ]), "maxItems": MAX_SUPPORTS }),
        ),
        ("instruction_style", s_max(MAX_INSTRUCTION_STYLE_CHARS)),
        (
            "item_patterns",
            strings_max(MAX_ITEM_PATTERNS, MAX_ITEM_PATTERN_CHARS),
        ),
        ("needs_external_material", b()),
    ])
}

fn support_roles() -> Vec<&'static str> {
    SupportRole::ALL.iter().map(|r| r.as_str()).collect()
}

/// `details_schema(n)` of the probe: exactly `n` sections (one per outline item).
pub fn details_schema(n: usize) -> Value {
    obj(vec![
        (
            "sections",
            json!({ "type": "array", "items": section_schema(), "minItems": n, "maxItems": n }),
        ),
        ("generation_options", enum_array(&GENERATION_OPTIONS)),
        (
            "style_notes",
            strings_max(MAX_STYLE_NOTES, MAX_STYLE_NOTE_CHARS),
        ),
    ])
}

/// Caps on one generated block. Generous for a worksheet item, small enough that a repetition
/// runaway is cut off early instead of eating the whole token budget.
pub const SECTION_TITLE_CHARS: usize = 150;
pub const SECTION_INSTRUCTIONS_CHARS: usize = 500;
/// The scaffold: at most this many lines of this many characters.
pub const SECTION_SCAFFOLD_LINES: usize = 6;
pub const SECTION_SCAFFOLD_LINE_CHARS: usize = 200;
pub const ITEM_PROMPT_CHARS: usize = 600;
pub const ITEM_OPTIONS: usize = 6;
pub const ITEM_OPTION_CHARS: usize = 150;
pub const ITEM_ANSWER_CHARS: usize = 400;

/// SECTION_OUT of the probe (gen2), with length caps; at most `item_count` items. Version 2 of
/// the prompt: the scaffold is an array of lines and every item ends with its Bloom level (an
/// enum of the six ids), written after the item so the label describes what was written.
/// `organizers` (the section may use 圖像組織): every item has an `organizer` after its options;
/// `tables` (the section may use 表格整理): and a `table` after that.
/// `supports` (the section's support boxes): instead of `scaffold`, exactly one entry per box,
/// its heading one of the boxes' headings, written before the items.
pub fn section_out_schema(
    item_count: usize,
    (organizers, tables): (bool, bool),
    supports: &[WsTemplateSupport],
) -> Value {
    let blooms: Vec<&str> = Bloom::ALL.iter().map(|b| b.as_str()).collect();
    let mut item = vec![
        ("answer_format", enum_of(&ANSWER_FORMATS)),
        ("prompt", s_max(ITEM_PROMPT_CHARS)),
        ("options", strings_max(ITEM_OPTIONS, ITEM_OPTION_CHARS)),
    ];
    if organizers {
        item.push(("organizer", crate::worksheet::organizer::schema(false)));
    }
    if tables {
        item.push(("table", crate::worksheet::table::schema()));
    }
    item.extend([
        ("answer", s_max(ITEM_ANSWER_CHARS)),
        ("bloom", enum_of(&blooms)),
    ]);
    let support = if supports.is_empty() {
        (
            "scaffold",
            strings_max(SECTION_SCAFFOLD_LINES, SECTION_SCAFFOLD_LINE_CHARS),
        )
    } else {
        let mut headings: Vec<&str> = Vec::new();
        for s in supports {
            if !headings.contains(&s.heading.as_str()) {
                headings.push(s.heading.as_str());
            }
        }
        (
            "supports",
            json!({
                "type": "array",
                "items": obj(vec![
                    ("heading", enum_of(&headings)),
                    ("lines", strings_max(SECTION_SCAFFOLD_LINES, SECTION_SCAFFOLD_LINE_CHARS)),
                ]),
                "minItems": supports.len(),
                "maxItems": supports.len(),
            }),
        )
    };
    obj(vec![
        ("title", s_max(SECTION_TITLE_CHARS)),
        ("instructions", s_max(SECTION_INSTRUCTIONS_CHARS)),
        support,
        (
            "items",
            json!({
                "type": "array",
                "items": obj(item),
                "maxItems": item_count.clamp(1, MAX_ITEM_COUNT as usize)
            }),
        ),
    ])
}
