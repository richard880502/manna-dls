use super::*;
use crate::worksheet::schemas::RawSectionOut;

fn labels(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn section(title: &str, per_paragraph: bool) -> WsTemplateSection {
    WsTemplateSection {
        id: String::new(),
        title_pattern: title.to_string(),
        per_paragraph,
        item_count: 3,
        answer_formats: labels(&["簡答題"]),
        ..WsTemplateSection::default()
    }
}

fn template(sections: Vec<WsTemplateSection>) -> WsTemplate {
    WsTemplate {
        worksheet_kind: "課文深度閱讀".into(),
        sections,
        ..WsTemplate::default()
    }
}

#[test]
fn specific_paragraphs_are_recognised() {
    for yes in ["第 2 段", "第1、2段", "Paragraphs 2–3", "P4", "第三段"] {
        assert!(names_specific_paragraphs(yes), "{yes}");
    }
    for no in ["逐段", "每一段", "全文", "課文外", "each paragraph", ""] {
        assert!(!names_specific_paragraphs(no), "{no}");
    }
}

#[test]
fn validation_rejects_labels_outside_the_sets() {
    let mut t = template(vec![section("TASK 1", false), section("TASK 2", true)]);
    t.validate().unwrap();
    assert_eq!(
        t.sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["s1", "s2"]
    );
    let mut bad = t.clone();
    bad.sections[0].answer_formats = labels(&["探究"]);
    assert!(bad.validate().unwrap_err().contains("作答方式"));
    let mut bad = t.clone();
    bad.sections[1].item_count = 13;
    assert!(bad.validate().unwrap_err().contains("第 2 個區塊"));
    let mut bad = t.clone();
    bad.sections[1].id = "s1".into();
    assert!(bad.validate().is_err());
    let mut bad = t.clone();
    bad.sections.clear();
    assert!(bad.validate().is_err());
    let mut bad = t.clone();
    bad.instruction_language = "日文".into();
    assert!(bad.validate().is_err());
    let mut bad = t.clone();
    bad.sections[0].scaffolds = labels(&["鷹架X"]);
    assert!(bad.validate().is_err());
    let mut ok = t.clone();
    ok.sections[0].scaffolds = labels(&["句型框架", "清楚的分步指示及完成順序", "句型框架"]);
    ok.validate().unwrap();
    assert_eq!(ok.sections[0].scaffolds.len(), 2);
}

#[test]
fn extraction_is_cleaned_up_and_valid() {
    let outline = RawOutline {
        worksheet_kind: "逐段提問單".into(),
        instruction_language: "火星文".into(),
        header_fields: labels(&["Name", " ", "No"]),
        shows_objectives: true,
        includes_passage_text: false,
        outline: (0..14)
            .map(|i| RawOutlineItem {
                title_pattern: format!("Part {i}"),
                per_paragraph: true,
            })
            .collect(),
    };
    let raw = |i: i64| RawSection {
        title_pattern: if i == 0 {
            String::new()
        } else {
            format!("Part {i}: [主題]")
        },
        purpose: "p".repeat(400),
        block_kind: "nonsense".into(),
        student_tasks: labels(&["理解內容", "探究", "理解內容"]),
        answer_formats: labels(&["簡答題", "SDGs"]),
        item_count: if i == 1 { 40 } else { 0 },
        text_scope: if i == 2 {
            "第 2 段".into()
        } else {
            "逐段".into()
        },
        scaffolds: labels(&["引導問題", "高層次思考"]),
        supports: Vec::new(),
        instruction_style: "英文".into(),
        item_patterns: labels(&["a", "b", "c", "d", "e", "f", "g"]),
        needs_external_material: i == 3,
    };
    let details = RawDetails {
        sections: (0..14).map(raw).collect(),
        generation_options: labels(&["提供引導問題", "SEL"]),
        style_notes: labels(&["n"; 10]),
    };
    let mut t = from_extraction(&outline, &details);
    assert_eq!(t.sections.len(), MAX_SECTIONS);
    assert_eq!(t.instruction_language, "英文");
    assert_eq!(t.header_fields, labels(&["Name", "No"]));
    let s = &t.sections;
    assert_eq!(
        s[0].title_pattern, "Part 0",
        "falls back to the outline title"
    );
    assert_eq!(s[1].item_count, 12);
    assert_eq!(s[0].item_count, 1);
    assert!(s[0].per_paragraph && !s[2].per_paragraph);
    assert!(s[3].needs_external_material);
    assert_eq!(s[0].student_tasks, labels(&["理解內容"]));
    assert_eq!(s[0].answer_formats, labels(&["簡答題"]));
    assert_eq!(s[0].scaffolds, labels(&["引導問題"]));
    assert_eq!(s[0].block_kind, BlockKind::Activity);
    assert_eq!(s[0].item_patterns.len(), MAX_ITEM_PATTERNS);
    assert_eq!(s[0].purpose.chars().count(), MAX_PURPOSE_CHARS);
    assert_eq!(t.generation_options, labels(&["提供引導問題"]));
    assert_eq!(t.style_notes.len(), MAX_STYLE_NOTES);
    let before = t.clone();
    t.validate().unwrap();
    assert_eq!(t, before, "a cleaned extraction is already valid");
}

#[test]
fn expansion_is_capped() {
    let t = template(vec![
        section("Warm-up", false),
        section("Paragraph [n]", true),
        section("Details [n]", true),
        section("Wrap up", false),
    ]);
    let (targets, notices) = plan_blocks(&t, 5);
    // 4 sections; the first per-paragraph section expands to 5 (total 8), the second would
    // make 12: still within 16.
    assert_eq!(targets.len(), 12);
    assert!(notices.is_empty());
    let (targets, notices) = plan_blocks(&t, 9);
    // 4 + 8 = 12 for the first; the second would make 20, so it is done once.
    assert_eq!(targets.len(), 12);
    assert_eq!(notices.len(), 1);
    assert!(notices[0].contains("Details [n]"));
    assert!(targets
        .iter()
        .any(|x| x.section == 2 && x.paragraph.is_none() && x.collapsed));
    assert_eq!(
        targets
            .iter()
            .filter(|x| x.section == 1)
            .map(|x| x.paragraph)
            .collect::<Vec<_>>(),
        (1..=9).map(Some).collect::<Vec<_>>()
    );
    let (targets, _) = plan_blocks(&t, 30);
    assert_eq!(targets.len(), 4);
}

#[test]
fn a_leading_worksheet_title_is_not_a_section() {
    let kept = drop_header_section(vec![
        section("[單元名稱] Vocabulary Worksheet", false),
        section("Task I. Syllables", false),
    ]);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title_pattern, "Task I. Syllables");
    assert_eq!(kept[0].id, "s1");
    // A real activity, or the only section, stays.
    assert_eq!(
        drop_header_section(vec![
            section("Task 1 Reading Worksheet", false),
            section("B", false)
        ])
        .len(),
        2
    );
    assert_eq!(
        drop_header_section(vec![section("Worksheet", false)]).len(),
        1
    );
}

#[test]
fn titles_name_the_paragraph() {
    assert_eq!(
        title_for("Paragraph [n]: Details", Some(3), "英文"),
        "Paragraph 3: Details"
    );
    assert_eq!(
        title_for("Details", Some(2), "英文"),
        "Paragraph 2: Details"
    );
    assert_eq!(title_for("細節", Some(2), "中文"), "第 2 段：細節");
    assert_eq!(
        title_for("Para 4 notes", Some(4), "英文"),
        "Paragraph 4: notes"
    );
    // The forms gemma produced in the real-model run all become one form.
    for raw in [
        "1 Paragraph Analysis",
        "[1] Paragraph Analysis",
        "Paragraph 1 Paragraph Analysis",
        "[n] Paragraph Analysis",
        "Paragraph [n]: Paragraph Analysis",
    ] {
        assert_eq!(
            title_for(raw, Some(1), "英文"),
            "Paragraph 1: Paragraph Analysis",
            "{raw}"
        );
    }
    assert_eq!(
        title_for("第 [n] 段 字彙", Some(2), "中文"),
        "第 2 段：字彙"
    );
    assert_eq!(title_for("[n]", Some(5), "英文"), "Paragraph 5");
    assert_eq!(
        title_for("Vocabulary (第 1 段)", Some(1), "中文"),
        "第 1 段：Vocabulary"
    );
    assert_eq!(
        title_for("Reading (Paragraph [n])", Some(2), "英文"),
        "Paragraph 2: Reading"
    );
    assert_eq!(title_for(" Wrap up ", None, "英文"), "Wrap up");
}

#[test]
fn settings_follow_the_template() {
    let mut t = template(vec![section("A", false), section("B", false)]);
    t.sections[0].student_tasks = labels(&["寫作"]);
    t.sections[1].student_tasks = labels(&["理解內容"]);
    t.sections[1].answer_formats = labels(&["選擇題"]);
    t.generation_options = labels(&["提供句型框架", "顯示學習目標"]);
    t.shows_objectives = false;
    let base = Settings {
        material_types: labels(&["閱讀文本"]),
        generation: labels(&["加入暖身活動"]),
        levels: vec![super::super::Level::Standard],
        ..Settings::default()
    };
    let s = prefill_settings(&base, &t);
    assert_eq!(s.student_tasks, labels(&["理解內容", "寫作"]));
    assert_eq!(s.answer_formats, labels(&["選擇題", "簡答題"]));
    assert_eq!(s.generation, labels(&["提供句型框架"]));
    assert_eq!(s.material_types, base.material_types);
    t.shows_objectives = true;
    assert!(prefill_settings(&base, &t).wants(GEN_OBJECTIVES));
}

#[test]
fn a_block_reads_scaffold_lines_and_bloom_levels() {
    let v2: RawSectionOut = serde_json::from_value(json!({
        "title": "Details", "instructions": "Answer.",
        "scaffold": ["Step 1: find the key words.", " ", "Step 2: answer in a sentence."],
        "items": [{ "answer_format": "簡答題", "prompt": "Why?", "options": [],
                    "answer": "Because.", "bloom": "analyze" }],
    }))
    .unwrap();
    assert_eq!(
        v2.scaffold,
        "Step 1: find the key words.\nStep 2: answer in a sentence."
    );
    assert_eq!(v2.items[0].bloom.as_deref(), Some("analyze"));
    // Version 1 (a scaffold string, no Bloom level) and a revision still read.
    let v1: RawSectionOut = serde_json::from_value(json!({
        "title": "Details", "instructions": "Answer.", "scaffold": "Look first.",
        "items": [{ "answer_format": "簡答題", "prompt": "Why?", "options": [],
                    "answer": "Because." }],
    }))
    .unwrap();
    assert_eq!(v1.scaffold, "Look first.");
    assert_eq!(v1.items[0].bloom, None);
}

#[test]
fn schemas_keep_the_written_order() {
    let s = details_schema(3);
    let keys: Vec<&str> = s["properties"]["sections"]["items"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys.first(), Some(&"title_pattern"));
    assert_eq!(keys.last(), Some(&"needs_external_material"));
    assert_eq!(s["properties"]["sections"]["minItems"], 3);
    assert_eq!(s["properties"]["sections"]["maxItems"], 3);
    let o = outline_schema();
    let keys: Vec<&String> = o["properties"].as_object().unwrap().keys().collect();
    assert_eq!(keys.last().map(|k| k.as_str()), Some("outline"));
    let out = section_out_schema(20, (false, false), &[]);
    assert_eq!(out["properties"]["items"]["maxItems"], 12, "capped at 12");
    assert_eq!(
        section_out_schema(3, (false, false), &[])["properties"]["items"]["maxItems"],
        3
    );
    // A section that may use 圖像組織: an organizer after the options.
    let with = section_out_schema(3, (true, false), &[]);
    let keys: Vec<&String> = with["properties"]["items"]["items"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(
        keys,
        [
            "answer_format",
            "prompt",
            "options",
            "organizer",
            "answer",
            "bloom"
        ]
    );
    assert_eq!(
        out["properties"]["items"]["items"]["properties"]["answer"]["maxLength"],
        ITEM_ANSWER_CHARS
    );
    // Version 2: a Bloom level per item, last; the scaffold is an array of capped lines.
    let item_keys: Vec<&String> = out["properties"]["items"]["items"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(
        item_keys,
        ["answer_format", "prompt", "options", "answer", "bloom"]
    );
    assert_eq!(
        out["properties"]["items"]["items"]["properties"]["bloom"]["enum"],
        json!([
            "remember",
            "understand",
            "apply",
            "analyze",
            "evaluate",
            "create"
        ])
    );
    assert_eq!(out["properties"]["scaffold"]["type"], "array");
    assert_eq!(
        out["properties"]["scaffold"]["maxItems"],
        SECTION_SCAFFOLD_LINES
    );
    assert_eq!(
        out["properties"]["scaffold"]["items"]["maxLength"],
        SECTION_SCAFFOLD_LINE_CHARS
    );
    assert_eq!(
        out["required"],
        json!(["title", "instructions", "scaffold", "items"])
    );
    for schema in [o, s, out] {
        let text = schema.to_string();
        for label in super::super::FORBIDDEN_LABELS {
            assert!(!text.contains(&format!("\"{label}\"")), "{label}");
        }
    }
}

fn raw_section(supports: Vec<RawSupport>, patterns: &[&str], count: i64) -> RawSection {
    RawSection {
        title_pattern: "[n] Paragraph Analysis".into(),
        purpose: "p".into(),
        block_kind: "activity".into(),
        student_tasks: labels(&["理解內容"]),
        answer_formats: labels(&["是非題", "段落寫作"]),
        item_count: count,
        text_scope: "逐段".into(),
        scaffolds: labels(&["句型框架", "提示與追問"]),
        supports,
        instruction_style: "英文祈使句".into(),
        item_patterns: labels(patterns),
        needs_external_material: false,
    }
}

fn extracted(section: RawSection) -> WsTemplateSection {
    let outline = RawOutline {
        worksheet_kind: "逐段分析".into(),
        instruction_language: "英文".into(),
        header_fields: Vec::new(),
        shows_objectives: false,
        includes_passage_text: false,
        outline: vec![RawOutlineItem {
            title_pattern: "[n] Paragraph Analysis".into(),
            per_paragraph: true,
        }],
    };
    let details = RawDetails {
        sections: vec![section],
        generation_options: Vec::new(),
        style_notes: Vec::new(),
    };
    let mut t = from_extraction(&outline, &details);
    let before = t.clone();
    t.validate().unwrap();
    assert_eq!(t, before, "a cleaned extraction is already valid");
    t.sections.remove(0)
}

const SHARING_PATTERN: &str = "Hi! In the [段落編號] paragraph, the author describes _____. After reading it carefully, I identified _____ as one of the main characteristics...";

#[test]
fn the_samples_support_boxes_are_kept_with_their_headings() {
    let raw = |heading: &str, role: &str, pattern: &str| RawSupport {
        heading: heading.into(),
        role: role.into(),
        pattern: pattern.into(),
    };
    let s = extracted(raw_section(
        vec![
            raw(
                "Directions",
                "directions",
                "Identify [關鍵概念] in the first sentence.",
            ),
            raw(
                " Sentence Frame for Sharing ",
                "sharing_frame",
                SHARING_PATTERN,
            ),
            raw("", "word_bank", "[字詞], [字詞]"),
            raw("Tips", "nonsense", "x"),
        ],
        &["Do you think [句子] is the topic sentence?"],
        3,
    ));
    assert_eq!(
        s.supports,
        [
            WsTemplateSupport {
                heading: "Directions".into(),
                role: SupportRole::Directions,
                pattern: "Identify [關鍵概念] in the first sentence.".into(),
            },
            WsTemplateSupport {
                heading: "Sentence Frame for Sharing".into(),
                role: SupportRole::SharingFrame,
                pattern: SHARING_PATTERN.into(),
            },
            WsTemplateSupport {
                heading: "Word Bank".into(),
                role: SupportRole::WordBank,
                pattern: "[字詞], [字詞]".into(),
            },
        ]
    );
    // The kinds the boxes print as join the section's kinds.
    assert_eq!(
        s.scaffolds,
        labels(&["句型框架", "提示與追問", KIND_STEPS, KIND_WORD_LIST])
    );
    assert_eq!(s.item_count, 3);
    // Stored as it was read; a template without boxes keeps its JSON as before.
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["supports"][1]["role"], "sharing_frame");
    let old: WsTemplateSection = serde_json::from_value(json!({
        "id": "s1", "title_pattern": "Paragraph [n]", "item_count": 2,
    }))
    .unwrap();
    assert!(old.supports.is_empty());
    assert!(serde_json::to_value(&old)
        .unwrap()
        .get("supports")
        .is_none());
}

#[test]
fn a_frame_read_as_a_question_pattern_becomes_a_box() {
    // As the teacher's template was read: the sharing frame is the 4th of 4 question patterns.
    let s = extracted(raw_section(
        Vec::new(),
        &[
            "What is the common idea about [主題] in the first sentence?",
            "Which sentence introduces the main point of paragraph [n]?",
            "Do you think [句子] serves as a topic sentence? (True/False)",
            SHARING_PATTERN,
        ],
        4,
    ));
    assert_eq!(s.item_patterns.len(), 3);
    assert_eq!(s.item_count, 3, "the frame was not a question");
    // The box of its first kind stays (a template read without boxes printed it), then the
    // sharing frame's.
    assert_eq!(
        s.supports
            .iter()
            .map(|b| (b.heading.as_str(), b.role))
            .collect::<Vec<_>>(),
        [
            ("Sentence Frames", SupportRole::SentenceFrame),
            ("Sentence Frame for Sharing", SupportRole::SharingFrame),
        ]
    );
    assert_eq!(s.supports[1].pattern, SHARING_PATTERN);
    // A wrapped frame among more patterns than questions: the count stays.
    let s = extracted(raw_section(
        vec![RawSupport {
            heading: "Sentence Frame for Sharing".into(),
            role: "sharing_frame".into(),
            pattern: String::new(),
        }],
        &[
            "What does [人物] do?",
            &format!("Write a paragraph using the frame: {SHARING_PATTERN}"),
        ],
        4,
    ));
    assert_eq!(s.item_patterns, labels(&["What does [人物] do?"]));
    assert_eq!(s.item_count, 4);
    assert_eq!(s.supports.len(), 1);
    assert_eq!(s.supports[0].pattern, SHARING_PATTERN);
}

#[test]
fn a_template_read_before_supports_gets_its_boxes_when_generating() {
    // As a real-model extraction on main read a sample with a Directions part and a
    // Sentence Frame for Sharing part: both among the question patterns, with their labels.
    let old = WsTemplateSection {
        id: "s1".into(),
        title_pattern: "Part A. Paragraph [n] Analysis".into(),
        per_paragraph: true,
        item_count: 3,
        scaffolds: labels(&["透過上下文解釋詞義", "句型框架"]),
        item_patterns: labels(&[
            "Directions: Underline the topic sentence, circle two supporting details.",
            "Do you think the [第一] sentence serves as the topic sentence? (A) True (B) False",
            "Which detail best supports the main idea of Paragraph [n]?",
            "In your own words, what does the word \"[關鍵字]\" mean? ______",
            "Sentence Frame for Sharing: Hi! In Paragraph [n], the author describes ______.",
        ]),
        ..WsTemplateSection::default()
    };
    let plain = section("Wrap-up", false);
    let t = template(vec![old, plain.clone()]).for_generation();
    let s = &t.sections[0];
    assert_eq!(
        s.supports,
        [
            WsTemplateSupport {
                heading: "Directions".into(),
                role: SupportRole::Directions,
                pattern: "Underline the topic sentence, circle two supporting details.".into(),
            },
            WsTemplateSupport {
                heading: "Sentence Frame for Sharing".into(),
                role: SupportRole::SharingFrame,
                pattern: "Hi! In Paragraph [n], the author describes ______.".into(),
            },
        ]
    );
    assert_eq!(s.item_patterns.len(), 3);
    assert_eq!(
        s.item_count, 3,
        "five patterns for three questions: the count stays"
    );
    assert!(s.scaffolds.contains(&KIND_STEPS.to_string()));
    // Nothing to move, or boxes already there: as stored.
    assert_eq!(t.sections[1], plain);
    let read = template(vec![s.clone()]);
    assert_eq!(read.clone().for_generation(), read);
}

#[test]
fn support_boxes_are_validated() {
    let mut t = template(vec![section("TASK 1", false)]);
    t.sections[0].supports = vec![WsTemplateSupport {
        heading: " Directions ".into(),
        role: SupportRole::Directions,
        pattern: String::new(),
    }];
    t.validate().unwrap();
    assert_eq!(t.sections[0].supports[0].heading, "Directions");
    let mut bad = t.clone();
    bad.sections[0].supports[0].heading = " ".into();
    assert!(bad.validate().unwrap_err().contains("提示框"));
    let mut bad = t.clone();
    bad.sections[0].supports[0].heading = "H".repeat(61);
    assert!(bad.validate().is_err());
    let mut bad = t.clone();
    bad.sections[0].supports = vec![t.sections[0].supports[0].clone(); 7];
    assert!(bad.validate().is_err());
    // A role outside the set is not a template.
    let parsed: Result<WsTemplateSupport, _> =
        serde_json::from_value(json!({ "heading": "Tips", "role": "tips" }));
    assert!(parsed.is_err());
}

#[test]
fn a_section_with_boxes_is_asked_for_each_box() {
    let boxes = vec![
        WsTemplateSupport {
            heading: "Directions".into(),
            role: SupportRole::Directions,
            pattern: String::new(),
        },
        WsTemplateSupport {
            heading: "Sentence Frame for Sharing".into(),
            role: SupportRole::SharingFrame,
            pattern: String::new(),
        },
    ];
    let out = section_out_schema(3, (false, false), &boxes);
    let keys: Vec<&String> = out["properties"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["title", "instructions", "supports", "items"]);
    let sup = &out["properties"]["supports"];
    assert_eq!(
        (sup["minItems"].clone(), sup["maxItems"].clone()),
        (json!(2), json!(2))
    );
    assert_eq!(
        sup["items"]["properties"]["heading"]["enum"],
        json!(["Directions", "Sentence Frame for Sharing"])
    );
    // Read back: supports as lines (or one string), no scaffold.
    let v: RawSectionOut = serde_json::from_value(json!({
        "title": "P1", "instructions": "Read.",
        "supports": [
            { "heading": "Directions", "lines": ["Underline it.", " "] },
            { "heading": "Sentence Frame for Sharing", "lines": "Hi! ______\nThanks." },
        ],
        "items": [],
    }))
    .unwrap();
    assert_eq!(v.scaffold, "");
    assert_eq!(v.supports[0].lines, ["Underline it."]);
    assert_eq!(v.supports[1].lines, ["Hi! ______", "Thanks."]);
    // The details schema asks for the boxes before the question patterns.
    let d = details_schema(1);
    let keys: Vec<&String> = d["properties"]["sections"]["items"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    let at = |k: &str| keys.iter().position(|x| *x == k).unwrap();
    assert!(at("supports") < at("item_patterns"));
}
