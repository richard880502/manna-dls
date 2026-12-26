use super::*;

#[test]
fn an_exit_ticket_without_questions_prints_two_answer_lines_in_docx_and_pdf() {
    let ruled = |s: &Sheet| document(docx(s).unwrap()).matches("<w:pBdr>").count();
    let drawn = |s: &Sheet| {
        let fonts = Fonts::new(None).unwrap();
        let bank = ImageBank::new();
        let mut l = Layout::new(&fonts, &bank);
        layout_sheet(&mut l, s);
        l.pages
            .iter()
            .flatten()
            .filter(|op| matches!(op, Op::Line { .. }))
            .count()
    };
    let mut s = sheet(Audience::Student);
    s.blocks[0].items.clear();
    // The name line has the only rule.
    let (docx_before, pdf_before) = (ruled(&s), drawn(&s));
    assert_eq!(docx_before, 1);
    s.blocks[0].kind = BlockKind::ExitTicket;
    assert_eq!(ruled(&s), docx_before + 2);
    assert_eq!(drawn(&s), pdf_before + 2);
    // With a question, the question holds its own lines.
    let mut with_item = sheet(Audience::Student);
    with_item.blocks[0].kind = BlockKind::ExitTicket;
    with_item.blocks[0].items.truncate(1);
    with_item.blocks[0].items[0].lines = 0;
    with_item.blocks[0].items[0].answer_format = Some("簡答題".into());
    with_item.blocks[0].items[0].table = None;
    assert_eq!(ruled(&with_item), 1);
    assert_eq!(drawn(&with_item), pdf_before);
}

#[test]
fn a_table_prints_its_headings_over_empty_rows() {
    let xml = document(docx(&sheet(Audience::Student)).unwrap());
    // Question 3 names its columns: one heading row in bold, then three empty rows.
    for h in ["Who?", "What happened?", "Why?"] {
        let cell = format!("<w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{h}</w:t>");
        assert!(xml.contains(&cell), "{h}");
    }
    // Question 6 has row labels: a first column for them (empty heading) and two headings.
    for h in ["Path A", "Path B"] {
        let cell = format!("<w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{h}</w:t>");
        assert!(xml.contains(&cell), "{h}");
    }
    for label in ["Claim", "Supporting detail"] {
        assert!(xml.contains(&format!(">{label}<")), "{label}");
    }
    let three = (DOCX_WIDTH - 400) / 3;
    assert_eq!(
        xml.matches(&format!("<w:gridCol w:w=\"{three}\"/>"))
            .count(),
        6,
        "question 3 and question 6"
    );
    // A table without headings prints only its empty rows, in two columns.
    let two = (DOCX_WIDTH - 400) / 2;
    assert!(xml.matches(&format!("<w:gridCol w:w=\"{two}\"/>")).count() >= 2);
    // Choices still print for a question that has them.
    assert!(xml.contains("(A) Yes"));
    // The PDF draws it too (English only: no CJK font needed).
    let pdf = pdf(&sheet(Audience::Student)).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn a_box_prints_one_line_per_line_under_its_own_heading() {
    let mut s = sheet(Audience::Student);
    s.blocks[0].supports = vec![SheetSupport {
        words: Vec::new(),
        kind_type: ScaffoldType::Procedural,
        kind: "清楚的分步指示及完成順序".into(),
        heading: "Directions".into(),
        content: "Underline the topic sentence.\nCircle two details.".into(),
        layout: None,
        added: None,
    }];
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains(">Directions: <"));
    // Two paragraphs, not one line run together.
    assert!(xml.contains(">Underline the topic sentence.<"));
    assert!(xml.contains(">Circle two details.<"));
    assert!(!xml.contains("Underline the topic sentence. Circle"));
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

/// The phrases of a 單字學習單 of many words (#687).
#[test]
fn a_long_box_starts_under_its_heading_and_goes_on_over_the_page() {
    let pages = |count: usize| {
        let mut s = sheet(Audience::Student);
        let lines: Vec<String> = (1..=count).map(|n| format!("Phrase {n}.")).collect();
        s.blocks[0].supports[0].content = lines.join("\n");
        let of_line = |(page, _, _, text): (usize, f32, f32, String)| {
            text.contains("Phrase ").then_some(page)
        };
        let printed: Vec<usize> = pdf_texts(&s).into_iter().filter_map(of_line).collect();
        assert_eq!(printed.len(), count);
        (printed[0], printed[count - 1])
    };
    assert_eq!(pages(10), (0, 0));
    assert_eq!(pages(45), (0, 1));
}

#[test]
fn a_chart_prints_as_a_table_to_write_in_and_a_checklist_with_boxes() {
    // Issue #289: an organizer printed as 「Organizer: Message: Okay.」 lines with nowhere to
    // write, and a checklist without boxes.
    let support = |kind: &str, heading: &str, content: &str| {
        let content = content.to_string();
        SheetSupport {
            words: Vec::new(),
            kind_type: ScaffoldType::Instructional,
            kind: kind.into(),
            heading: heading.into(),
            layout: crate::worksheet::assemble::layout_of(kind, heading, &content),
            content,
            added: None,
        }
    };
    let mut s = sheet(Audience::Student);
    s.blocks[0].supports = vec![
        support(
            "圖像組織",
            "Organizer",
            "Message: Okay.\nBody signal: ___\nTone: ___",
        ),
        support(
            "Support",
            "Report Checklist",
            "I named the source.\nI gave one reason.",
        ),
    ];
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains(">Organizer<"), "the heading on its own line");
    assert!(xml.contains(">Body signal<") && xml.contains(">Okay.<"));
    assert!(
        !xml.contains("Body signal: ___"),
        "a cell to write in, not a blank line"
    );
    assert!(xml.contains("<w:cantSplit/>"));
    assert!(xml.contains(">☐  I named the source.<"));
    let pdf = pdf(&s).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn the_overlay_version_prints_its_card_and_marks_in_docx_and_pdf() {
    use crate::worksheet::assemble::{AddedMark, OverlayCount, OverlaySummary};
    let mut s = sheet(Audience::Teacher);
    s.overlay = Some(OverlaySummary {
        base_level: Level::Advanced,
        base_code: Some("C".into()),
        title: "一般版（B 版）＝進階版（C 版）＋以下鷹架".into(),
        counts: vec![OverlayCount {
            kind: AddedKind::Hint,
            icon: AddedKind::Hint.icon(),
            label: AddedKind::Hint.label(),
            count: 2,
            text: "提示 2 則".into(),
        }],
        warnings: vec![
            "第 7 題只在一般版（B 版），進階版（C 版）沒有：兩版的題號會對不上。".into(),
        ],
    });
    s.blocks[0].supports[0].added = Some(AddedKind::Hint);
    let it = &mut s.blocks[0].items[0];
    it.hint = Some("Look at paragraph 2.".into());
    it.added = vec![AddedMark {
        part: AddedPart::Hint,
        kind: AddedKind::Hint,
    }];
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains("一般版（B 版）＝進階版（C 版）＋以下鷹架"));
    assert!(xml.contains("💡 提示 2 則"));
    assert!(xml.contains("⚠ 第 7 題只在一般版"));
    assert!(xml.contains("💡 加上的提示"), "the tag over an added box");
    assert!(xml.contains(">💡 <"), "the icon before an added hint");
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn objectives_print_without_their_own_i_can() {
    let mut s = sheet(Audience::Student);
    s.objectives = vec![
        "I can identify the key elements of the story.".into(),
        "Retell the story in order.".into(),
    ];
    let xml = document(docx(&s).unwrap());
    // 「Today I can …」 then the line without its own "I can"; another line as it is.
    assert!(xml.contains("Today I can …"));
    assert!(xml.contains(">1. identify the key elements of the story.<"));
    assert!(!xml.contains("I can identify"));
    assert!(xml.contains(">2. Retell the story in order.<"));
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn choices_print_lettered_once_and_the_key_names_the_letter() {
    let mut s = sheet(Audience::Teacher);
    let it = &mut s.blocks[0].items[0];
    it.answer_format = Some("選擇題".into());
    it.options = vec![
        "A. Paris".into(),
        "B. London".into(),
        "Rome".into(),
        "Tokyo".into(),
    ];
    it.answer = Some("London".into());
    let xml = document(docx(&s).unwrap());
    for choice in ["(A) Paris", "(B) London", "(C) Rome", "(D) Tokyo"] {
        assert!(xml.contains(&format!(">{choice}<")), "{choice}");
    }
    assert!(!xml.contains("(A) A. Paris") && !xml.contains("(B) B. London"));
    assert!(xml.contains(">Answer: <") && xml.contains(">(B) London<"));
    // The PDF prints through the same helpers.
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn bloom_tags_print_in_the_teacher_version_and_hints_in_basic() {
    use crate::worksheet::{Block, Bloom, Content, Item};
    let content = Content {
        blocks: vec![Block {
            id: "b1".into(),
            title: "Part A · Look Closer".into(),
            bloom: Some(Bloom::Analyze),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("簡答題".into()),
                prompt: "Why does the writer compare trust to an umbrella?".into(),
                answer: "Both protect people.".into(),
                levels: Level::ALL.to_vec(),
                bloom: Some(Bloom::Analyze),
                hint: "Think about what an umbrella does.".into(),
                ..Item::default()
            }],
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        ..Content::default()
    };
    let sheet =
        |level, audience| crate::worksheet::assemble::project("T", &content, level, audience);
    let teacher = document(docx(&sheet(Level::Standard, Audience::Teacher)).unwrap());
    assert!(teacher.contains("〔Bloom：分析 Analyze〕"));
    assert!(teacher.contains("Bloom：分析 1"), "block summary line");
    assert!(
        teacher.contains(">Part A · Look Closer<"),
        "no second letter"
    );
    assert!(!teacher.contains("Think about what an umbrella does."));
    for level in Level::ALL {
        let student = document(docx(&sheet(level, Audience::Student)).unwrap());
        assert!(!student.contains("Bloom"), "{level:?}");
        assert_eq!(
            student.contains("Hint: ") && student.contains("Think about what an umbrella does."),
            level == Level::Basic,
            "{level:?}"
        );
    }
    let basic_teacher = document(docx(&sheet(Level::Basic, Audience::Teacher)).unwrap());
    assert!(basic_teacher.contains("Think about what an umbrella does."));
    // PDF: the student version has no Chinese, so no CJK font is needed for it.
    let pdf_bytes = pdf(&sheet(Level::Basic, Audience::Student)).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    assert!(needs_cjk(&sheet(Level::Standard, Audience::Teacher)));
    assert!(!needs_cjk(&sheet(Level::Basic, Audience::Student)));
}

#[test]
fn a_question_prints_its_own_sentence_frame_under_it() {
    use crate::worksheet::{Block, Content, Item};
    let frame = "Hello, everyone. My answer is ___ because ___. Thank you.";
    let content = Content {
        blocks: vec![Block {
            id: "b1".into(),
            title: "Look Closer".into(),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("簡答題".into()),
                prompt: "Why does the writer compare trust to an umbrella?".into(),
                levels: Level::ALL.to_vec(),
                frame: frame.into(),
                ..Item::default()
            }],
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        ..Content::default()
    };
    for audience in [Audience::Student, Audience::Teacher] {
        let sheet = crate::worksheet::assemble::project("T", &content, Level::Standard, audience);
        let xml = document(docx(&sheet).unwrap());
        let at = xml.find("Why does the writer").unwrap();
        let label = xml.find("Sentence frame: ").unwrap();
        assert!(at < label, "the frame is under the question");
        assert!(xml.contains("My answer is ___ because ___."));
        assert!(pdf_texts(&sheet).iter().any(|t| t.3.contains(frame)));
        assert!(pdf(&sheet).unwrap().starts_with(b"%PDF-"));
    }
}

#[test]
fn student_sheets_carry_a_neutral_code_and_teacher_sheets_the_level() {
    use crate::worksheet::{Block, Bloom, Content, Item, ItemTier};
    let tier = |level, kind, support: &[&str], bank: &[&str], answer: &str| ItemTier {
        level,
        support_kind: kind,
        model_sentence: "The neighbors thought the umbrellas would be gone.".into(),
        support: support.iter().map(|s| s.to_string()).collect(),
        word_bank: bank.iter().map(|s| s.to_string()).collect(),
        answer: answer.into(),
        scoring: "片語即可".into(),
        ..Default::default()
    };
    let content = Content {
        blocks: vec![Block {
            id: "b1".into(),
            title: "Understand the Text".into(),
            bloom: Some(Bloom::Understand),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("簡答題".into()),
                prompt: "What did the neighbors think?".into(),
                levels: Level::ALL.to_vec(),
                tiers: vec![
                    tier(
                        Level::Basic,
                        SupportKind::SentenceFrame,
                        &["The neighbors thought the ___ would be ___."],
                        &["umbrellas", "gone"],
                        "umbrellas, gone",
                    ),
                    tier(
                        Level::Standard,
                        SupportKind::WordBank,
                        &[],
                        &["think", "gone"],
                        "They thought the umbrellas would be gone.",
                    ),
                    tier(
                        Level::Advanced,
                        SupportKind::None,
                        &[],
                        &[],
                        "They were sure every umbrella would be gone.",
                    ),
                ],
                ..Item::default()
            }],
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        ..Content::default()
    };
    let sheet =
        |level, audience| crate::worksheet::assemble::project("T", &content, level, audience);
    for (level, code) in [
        (Level::Basic, "A"),
        (Level::Standard, "B"),
        (Level::Advanced, "C"),
    ] {
        let s = sheet(level, Audience::Student);
        assert_eq!(
            footer_label(&s).as_deref(),
            Some(format!("Version {code}").as_str())
        );
        let xml = document(docx(&s).unwrap());
        assert!(xml.contains(&format!("Version {code}")), "{level:?}");
        for name in [
            "Basic", "Standard", "Advanced", "基礎", "一般", "進階", "Scoring",
        ] {
            assert!(!xml.contains(name), "{name} on the {level:?} student sheet");
        }
        assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
    }
    let basic = document(docx(&sheet(Level::Basic, Audience::Student)).unwrap());
    assert!(basic.contains(">Sentence frame: <") && basic.contains("would be ___."));
    assert!(
        basic.contains(">gone  /  umbrellas<"),
        "word bank, alphabetical"
    );
    let standard = document(docx(&sheet(Level::Standard, Audience::Student)).unwrap());
    assert!(standard.contains(">Word bank: <") && standard.contains(">gone  /  think<"));
    let advanced = document(docx(&sheet(Level::Advanced, Audience::Student)).unwrap());
    assert!(!advanced.contains("Word bank") && !advanced.contains("Sentence frame"));
    // The teacher keeps the level's name, with the code its students see.
    let t = sheet(Level::Basic, Audience::Teacher);
    assert_eq!(footer_label(&t).as_deref(), Some("Basic (Version A)"));
    let xml = document(docx(&t).unwrap());
    assert!(xml.contains("Basic version (students' sheet: Version A)"));
    assert!(xml.contains(">Answer: <") && xml.contains(">umbrellas, gone<"));
    assert!(xml.contains(">Scoring: <") && xml.contains("片語即可"));
    assert!(
        xml.contains(crate::worksheet::tiered::OLD_TIERED_REASON),
        "分層說明"
    );
    // One version: nothing to tell apart, and still no level name for students.
    let mut single = content.clone();
    single.levels = vec![Level::Standard];
    let s = crate::worksheet::assemble::project("T", &single, Level::Standard, Audience::Student);
    assert_eq!(footer_label(&s), None);
    assert!(!document(docx(&s).unwrap()).contains("Version"));
}

#[test]
fn a_glossary_prints_at_the_end_of_its_block_in_docx_and_pdf() {
    use crate::worksheet::assemble::SheetGloss;
    let mut s = sheet(Audience::Student);
    s.blocks[0].glosses = vec![SheetGloss {
        word: "abandon".into(),
        pos: "v.".into(),
        meaning_zh: "拋棄".into(),
        definition_en: "to leave and not come back".into(),
        added: false,
    }];
    let xml = document(docx(&s).unwrap());
    let glossary = xml.find(GLOSSARY).expect("the Glossary heading");
    assert!(
        xml.find("Question 30").unwrap() < glossary,
        "after the questions"
    );
    assert!(xml.contains("(v.) 拋棄 — to leave and not come back"));
    // The PDF prints the same entries: they are part of what needs the CJK font.
    assert!(needs_cjk(&s));
    if pdf_supports_cjk() {
        assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
    } else {
        assert!(matches!(pdf(&s), Err(ExportError::NoCjkFont)));
    }
    s.blocks[0].glosses.clear();
    assert!(!document(docx(&s).unwrap()).contains(GLOSSARY));
}

#[test]
fn the_original_text_prints_before_a_simplified_one() {
    let mut s = sheet(Audience::Student);
    s.blocks[0].original_text = vec!["Mrs. Lin put an umbrella stand outside her shop.".into()];
    let xml = document(docx(&s).unwrap());
    let original = xml.find(ORIGINAL_TEXT).unwrap();
    assert!(
        original
            < xml
                .find("Mrs. Lin put an umbrella stand outside her shop.")
                .unwrap()
    );
    assert!(original < xml.find("Sentence frames").unwrap());
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn a_word_bank_that_starts_with_its_label_prints_the_label_once() {
    use crate::worksheet::{Block, Content, Item, Origin, Scaffold, KIND_WORD_LIST};
    let content = Content {
        blocks: vec![Block {
            id: "b1".into(),
            title: "Paragraph 1: Find".into(),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("簡答題".into()),
                prompt: "Why did she start the stand?".into(),
                levels: Level::ALL.to_vec(),
                ..Item::default()
            }],
            scaffolds: vec![Scaffold {
                id: "b1-sv1".into(),
                kind_type: ScaffoldType::Verbal,
                kind: KIND_WORD_LIST.into(),
                content: "Word Bank: reason, result, however".into(),
                steps: vec![],
                levels: Level::ALL.to_vec(),
                auto: false,
                origin: Origin::Ai,
                heading: None,
                bank: None,
                review: Vec::new(),
            }],
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        ..Content::default()
    };
    let sheet =
        crate::worksheet::assemble::project("T", &content, Level::Standard, Audience::Student);
    let xml = document(docx(&sheet).unwrap()).to_lowercase();
    assert_eq!(xml.matches("word bank").count(), 1, "{xml}");
    assert!(xml.contains(">reason, result, however<"));
    assert!(pdf(&sheet).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn pdf_of_an_english_sheet_needs_no_cjk_font_and_breaks_pages() {
    let bytes = pdf(&sheet(Audience::Student)).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.matches("/Type /Page").count() >= 3 || text.contains("/Count"));
    match pdf(&sheet(Audience::Teacher)) {
        Ok(b) => assert!(b.starts_with(b"%PDF-")),
        Err(ExportError::NoCjkFont) => assert!(!pdf_supports_cjk()),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn wrapping_keeps_every_word_and_breaks_chinese() {
    let fonts = Fonts::new(None).unwrap();
    let bank = ImageBank::new();
    let l = Layout::new(&fonts, &bank);
    let text = "one two three four five six seven eight nine ten eleven twelve";
    let lines = l.wrap(text, Weight::Regular, 12.0, 120.0);
    assert!(lines.len() > 1);
    assert_eq!(lines.join(" "), text);
    let zh = l.wrap(
        "先找出關鍵句再推論先找出關鍵句再推論先找出關鍵句再推論",
        Weight::Regular,
        12.0,
        60.0,
    );
    assert!(zh.len() > 1);
    assert_eq!(
        zh.concat(),
        "先找出關鍵句再推論先找出關鍵句再推論先找出關鍵句再推論"
    );
}

#[test]
fn pdf_embeds_pictures() {
    let bank = ImageBank::from([(
        7,
        ExportImage {
            bytes: jpeg(300, 200),
            width: 300,
            height: 200,
        },
    )]);
    let student = with_pictures(Audience::Student);
    let with = pdf_with_images(&student, &bank).unwrap();
    let without = pdf_with_images(&student, &ImageBank::new()).unwrap();
    assert!(with.starts_with(b"%PDF-"));
    let has_image = |pdf: &[u8]| {
        pdf.windows(13)
            .any(|w| w == b"/Subtype /Ima" || w == b"/Subtype/Imag")
    };
    assert!(has_image(&with), "an image XObject");
    assert!(!has_image(&without));
    assert!(with.len() > without.len());
    // The teacher version prints the purpose (Chinese): it needs the CJK font.
    match pdf_with_images(&with_pictures(Audience::Teacher), &bank) {
        Ok(b) => assert!(b.starts_with(b"%PDF-")),
        Err(ExportError::NoCjkFont) => assert!(!pdf_supports_cjk()),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn every_printed_field_with_chinese_needs_the_cjk_font() {
    type Edit = fn(&mut Sheet);
    let edits: [(&str, Edit); 6] = [
        ("last page", |s| {
            let mut b = s.blocks[0].clone();
            b.title = "規則".into();
            s.last_page = Some(b);
        }),
        ("support box title", |s| {
            s.blocks[0].supports[0].heading = "句型".into()
        }),
        ("part of speech", |s| {
            s.blocks[0].vocabulary[0].pos = "名".into()
        }),
        ("block letter", |s| s.blocks[0].label = "甲".into()),
        ("support box text", |s| {
            s.blocks[0].supports[0].content = "因為___".into()
        }),
        ("end word", |s| {
            s.end_words.push(SheetWord {
                word: "w".into(),
                level: None,
                pos: "名".into(),
                definition: "d".into(),
                task_word: false,
            })
        }),
    ];
    assert!(!needs_cjk(&sheet(Audience::Student)));
    for (name, edit) in edits {
        let mut s = sheet(Audience::Student);
        edit(&mut s);
        assert!(needs_cjk(&s), "{name}");
        if !pdf_supports_cjk() {
            assert!(matches!(pdf(&s), Err(ExportError::NoCjkFont)), "{name}");
        }
    }
}

#[test]
fn key_vocabulary_prints_two_columns_with_pos_in_english_by_default() {
    use crate::worksheet::VocabLang;
    for audience in [Audience::Student, Audience::Teacher] {
        let s = vocab_sheet(&vocab_content(VocabLang::En, true, true), audience);
        let xml = document(docx(&s).unwrap());
        assert!(xml.contains(">Key Vocabulary<"));
        assert!(!xml.contains("Key words"));
        for heading in ["Content", "Academic", "Word", "POS", "Meaning"] {
            assert!(xml.contains(&format!(">{heading}<")), "{heading}");
        }
        // side by side: one borderless layout table of two cells holding the two tables
        let layout = xml
            .find("<w:tblLayout w:type=\"fixed\"/>")
            .expect("layout table");
        let content = xml.find(">Content<").unwrap();
        let academic = xml.find(">Academic<").unwrap();
        assert!(layout < content && content < academic);
        assert_eq!(
            xml.matches("<w:tbl>").count(),
            3,
            "the layout table and the two tables in it"
        );
        // the part of speech and the English meaning of both groups
        assert!(xml.contains(">n.<") && xml.contains(">v.<"));
        assert!(xml.contains("a thing that keeps rain off you"));
        assert!(xml.contains("to look at how things are the same and different"));
        // no Chinese in the English default
        assert!(!xml.contains("雨傘") && !xml.contains("比較"));
        let teacher = audience == Audience::Teacher;
        assert_eq!(xml.contains("umbrella (Level 2)"), teacher);
        assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
    }
}

#[test]
fn key_vocabulary_prints_the_chosen_language_and_keeps_english_for_a_word_without_chinese() {
    use crate::worksheet::VocabLang;
    let content = vocab_content(VocabLang::Zh, true, true);
    let s = vocab_sheet(&content, Audience::Student);
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains("雨傘") && xml.contains("比較（找出相同與不同）"));
    assert!(!xml.contains("a thing that keeps rain off you"));
    assert!(!xml.contains("to look at how things are the same"));
    // "trust" has no Chinese meaning yet: its English one stays
    assert!(xml.contains("to believe someone is honest"));
    assert!(needs_cjk(&s));
    if pdf_supports_cjk() {
        assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
    } else {
        assert!(matches!(pdf(&s), Err(ExportError::NoCjkFont)));
    }
    // switching back loses nothing: the same content, the other switch
    let en = vocab_sheet(
        &crate::worksheet::Content {
            vocabulary_language: VocabLang::En,
            ..content
        },
        Audience::Student,
    );
    assert!(document(docx(&en).unwrap()).contains("a thing that keeps rain off you"));
}

#[test]
fn key_vocabulary_prints_both_languages_in_the_docx_and_the_pdf() {
    use crate::worksheet::VocabLang;
    let mut content = vocab_content(VocabLang::En, true, true);
    content
        .vocabulary_language_by_level
        .insert(Level::Standard, VocabLang::Both);
    for audience in [Audience::Student, Audience::Teacher] {
        let s = vocab_sheet(&content, audience);
        let xml = document(docx(&s).unwrap());
        assert!(xml.contains("a thing that keeps rain off you 雨傘"));
        assert!(xml.contains(">to believe someone is honest<"));
        assert!(needs_cjk(&s));
        if !pdf_supports_cjk() {
            assert!(matches!(pdf(&s), Err(ExportError::NoCjkFont)));
            continue;
        }
        assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
        // The meaning wraps in its column, so its lines are read together.
        let drawn: String = pdf_texts(&s)
            .into_iter()
            .map(|(_, _, _, t)| t + " ")
            .collect();
        let drawn = drawn.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            drawn.contains("a thing that keeps rain off you 雨傘"),
            "{drawn}"
        );
    }
    // The other versions stay in English.
    let basic = crate::worksheet::assemble::project("T", &content, Level::Basic, Audience::Student);
    assert!(!document(docx(&basic).unwrap()).contains("雨傘"));
    assert!(!needs_cjk(&basic));
}

#[test]
fn key_vocabulary_is_one_column_when_one_group_is_empty() {
    use crate::worksheet::VocabLang;
    for (academic, content, shown, hidden) in [
        (true, false, "Academic", "Content"),
        (false, true, "Content", "Academic"),
    ] {
        let s = vocab_sheet(
            &vocab_content(VocabLang::En, academic, content),
            Audience::Student,
        );
        let xml = document(docx(&s).unwrap());
        assert!(xml.contains(&format!(">{shown}<")));
        assert!(!xml.contains(&format!(">{hidden}<")));
        assert!(
            !xml.contains("<w:tblLayout"),
            "no layout table for one column"
        );
        let texts = pdf_texts(&s);
        assert!(texts.iter().any(|(_, _, _, t)| t == shown));
        assert!(!texts.iter().any(|(_, _, _, t)| t == hidden));
        // the one column starts at the left margin
        assert!(texts
            .iter()
            .any(|(_, x, _, t)| t == shown && (*x - MARGIN).abs() < 0.01));
    }
}

#[test]
fn key_vocabulary_columns_are_side_by_side_in_the_pdf() {
    use crate::worksheet::VocabLang;
    let s = vocab_sheet(&vocab_content(VocabLang::En, true, true), Audience::Student);
    let texts = pdf_texts(&s);
    let find = |what: &str| {
        texts
            .iter()
            .find(|(_, _, _, t)| t == what)
            .unwrap_or_else(|| panic!("{what} not drawn"))
    };
    assert!(texts.iter().any(|(_, _, _, t)| t == "Key Vocabulary"));
    let (_, content_x, content_y, _) = find("Content");
    let (_, academic_x, academic_y, _) = find("Academic");
    assert_eq!(content_y, academic_y, "the headings are on one line");
    assert!(
        academic_x > &(content_x + CONTENT_W / 2.0 - 1.0),
        "Academic is the right column"
    );
    // every column has its own Word | POS | Meaning headings
    assert_eq!(texts.iter().filter(|(_, _, _, t)| t == "POS").count(), 2);
    assert_eq!(
        texts.iter().filter(|(_, _, _, t)| t == "Meaning").count(),
        2
    );
    // the rows: the word, its part of speech and its meaning on one line
    let (_, wx, wy, _) = find("umbrella");
    let (_, px, py, _) = find("n.");
    assert_eq!(wy, py);
    assert!(px > wx);
    assert!(texts
        .iter()
        .any(|(_, x, y, t)| t == "a thing that keeps rain off you"
            || (t.starts_with("a thing") && *y == *wy && *x > *px)));
}

#[test]
fn a_long_key_vocabulary_table_continues_on_the_next_page_with_its_headings() {
    use crate::worksheet::{Block, BlockKind, Content, Vocab, VocabLang};
    let vocabulary = (1..=80)
        .map(|n| Vocab {
            word: format!("word{n}"),
            pos: "n.".into(),
            definition: "a longer meaning that needs more than one line of the column to fit"
                .into(),
            ..Vocab::default()
        })
        .collect();
    let content = Content {
        blocks: vec![Block {
            id: "warmup".into(),
            kind: BlockKind::Warmup,
            vocabulary,
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        vocabulary_language: VocabLang::En,
        ..Content::default()
    };
    let s = vocab_sheet(&content, Audience::Student);
    let texts = pdf_texts(&s);
    let pages: std::collections::BTreeSet<usize> = texts
        .iter()
        .filter(|(_, _, _, t)| t == "POS")
        .map(|(p, ..)| *p)
        .collect();
    assert!(pages.len() >= 2, "headings repeat on each page: {pages:?}");
    for n in 1..=80 {
        assert!(
            texts.iter().any(|(_, _, _, t)| *t == format!("word{n}")),
            "word{n}"
        );
    }
}

#[test]
fn a_word_list_that_repeats_the_key_vocabulary_is_not_printed() {
    use crate::worksheet::{Scaffold, ScaffoldType, VocabLang, KIND_WORD_LIST};
    let word_list = |content: &str| Scaffold {
        id: "warmup-sv1".into(),
        kind_type: ScaffoldType::Verbal,
        kind: KIND_WORD_LIST.into(),
        content: content.into(),
        levels: Level::ALL.to_vec(),
        ..Scaffold::default()
    };
    let mut c = vocab_content(VocabLang::En, true, true);
    c.blocks[0].scaffolds = vec![word_list("Umbrella, trust, compare")];
    for audience in [Audience::Student, Audience::Teacher] {
        let s = vocab_sheet(&c, audience);
        assert!(
            s.blocks[0].supports.is_empty(),
            "the repeated list is left out"
        );
        assert!(!document(docx(&s).unwrap()).contains("Word bank"));
        assert!(!pdf_texts(&s)
            .iter()
            .any(|(_, _, _, t)| t.contains("Word bank")));
    }
    // a list with a word the table does not have still prints
    c.blocks[0].scaffolds = vec![word_list("umbrella, trust, stand")];
    let s = vocab_sheet(&c, Audience::Student);
    assert_eq!(s.blocks[0].supports.len(), 1);
    assert!(document(docx(&s).unwrap()).contains("Word bank"));
    // other scaffolds stay
    let mut frames = word_list("I think ___ because ___.");
    frames.kind = "句型框架".into();
    c.blocks[0].scaffolds = vec![word_list("umbrella"), frames];
    let s = vocab_sheet(&c, Audience::Student);
    assert_eq!(s.blocks[0].supports.len(), 1);
    assert_eq!(s.blocks[0].supports[0].kind, "句型框架");
    // at the end of the sheet the words of every block count
    c.vocabulary_at_end = true;
    c.blocks[0].scaffolds = vec![word_list("umbrella, compare")];
    let s = vocab_sheet(&c, Audience::Student);
    assert!(s.blocks[0].supports.is_empty());
    assert_eq!(s.end_words.len(), 3);
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains(">Key Vocabulary<") && !xml.contains("Word bank"));
}

// Issue #544: the reading text must start on a page of its own, never sharing one with the questions.
#[test]
fn the_reading_text_starts_on_a_page_of_its_own() {
    use crate::worksheet::assemble::SheetText;

    let mut s = sheet(Audience::Student);
    s.end_text = Some(SheetText {
        title: "The Umbrella Stand".into(),
        paragraphs: vec![
            "Mrs. Lin opened a small stand.".into(),
            "Everyone laughed.".into(),
        ],
    });

    let texts = pdf_texts(&s);
    let last_question = texts
        .iter()
        .filter(|(_, _, _, t)| t.contains("Question 30"))
        .map(|(p, ..)| *p)
        .max()
        .unwrap();
    let reading = texts
        .iter()
        .find(|(_, _, _, t)| t.contains("[1] Mrs. Lin"))
        .map(|(p, ..)| *p)
        .unwrap();
    assert!(
        reading > last_question,
        "the reading text must start on a page after the last question (last question on page {last_question}, reading text on page {reading})"
    );

    let mut plain = sheet(Audience::Student);
    plain.end_text = None;
    assert!(
        pdf_texts(&plain)
            .iter()
            .all(|(_, _, _, t)| !t.contains("[1] Mrs. Lin")),
        "no reading text may be drawn when the sheet does not ask for one"
    );
}

// 句型學習單 (#690): a character no font has is drawn as an empty box, so the tick and cross must
// be in the sheet's own font (✓ and ✗ are in none).
#[test]
fn the_tick_and_cross_are_in_the_font_they_are_drawn_with() {
    let regular = include_bytes!("../../../../assets/fonts/LibertinusSerif-Regular.otf");
    let font = ttf_parser::Face::parse(regular, 0).unwrap();
    let mut s = sheet(Audience::Student);
    s.blocks[0].supports[0].heading = "Correct and Not Correct".into();
    s.blocks[0].supports[0].content =
        "✔ It was so hot that we swam.\n✘ It was hot that we swam.".into();
    let fonts = Fonts::new(None).unwrap();
    let bank = ImageBank::new();
    let mut l = Layout::new(&fonts, &bank);
    layout_sheet(&mut l, &s);
    for mark in ['✔', '✘'] {
        assert!(font.glyph_index(mark).is_some(), "{mark}");
        let drawn = l.pages.iter().flatten().find_map(|op| match op {
            Op::Text { face, text, .. } if text.contains(mark) => Some(*face),
            _ => None,
        });
        assert_eq!(drawn, Some(Weight::Regular as u8), "{mark}");
    }
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains("✔ It was so hot") && xml.contains("✘ It was hot"));
}

// 句型學習單 (#642): the rule is on a page after everything else, the reading text included.
#[test]
fn the_rule_prints_on_a_last_page_of_its_own() {
    use crate::worksheet::assemble::SheetText;

    let mut s = sheet(Audience::Student);
    let mut rule = s.blocks[0].clone();
    rule.title = "The Rule".into();
    rule.label = String::new();
    rule.items.clear();
    s.last_page = Some(rule);
    s.end_text = Some(SheetText {
        title: "The Umbrella Stand".into(),
        paragraphs: vec!["Mrs. Lin opened a small stand.".into()],
    });
    let texts = pdf_texts(&s);
    let page = |needle: &str| {
        let found = texts.iter().filter(|(_, _, _, t)| t.contains(needle));
        found.map(|(p, ..)| *p).max().unwrap()
    };
    assert!(page("[1] Mrs. Lin") > page("Question 30"));
    assert!(page("The Rule") > page("[1] Mrs. Lin"));
    assert_eq!(
        page("The Rule"),
        texts.iter().map(|(p, ..)| *p).max().unwrap()
    );

    let xml = document(docx(&s).unwrap());
    let at = xml.find("The Rule<").unwrap();
    let page_break = xml[..at].rfind("w:type=\"page\"").unwrap();
    assert!(page_break > xml.find("[1] Mrs. Lin").unwrap());
}

#[test]
fn word_family_18_supports_span_pages_complete_with_thick_borders() {
    let mut s = sheet(Audience::Student);
    s.blocks[0].supports = (0..18)
        .map(|i| SheetSupport {
            words: Vec::new(),
            kind_type: ScaffoldType::Instructional,
            kind: "word".into(),
            heading: "Word family".into(),
            content: format!(
                "Word: devotion{i}\nPrefix: de- (from)\nRoot: vot (vow)\nSuffix: -ion (makes a noun)\nFamily: devote (v.), devotion (n.)\nSource: Wiktionary{i}"
            ),
            layout: None,
            added: None,
        })
        .collect();
    let fonts = Fonts::new(None).unwrap();
    let bank = ImageBank::new();
    let mut l = Layout::new(&fonts, &bank);
    layout_sheet(&mut l, &s);

    let mut total_cards = 0usize;
    let mut pages_with_cards = 0usize;
    for page in &l.pages {
        let text = page
            .iter()
            .filter_map(|op| {
                if let Op::Text { text, .. } = op {
                    Some(text.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let thick = page
            .iter()
            .filter(|op| matches!(op, Op::Line{width,..} if *width>=1.9))
            .count();
        for i in 0..18 {
            assert_eq!(
                text.lines()
                    .any(|line| line == format!("Word: devotion{i}")),
                text.lines()
                    .any(|line| line == format!("Source: Wiktionary{i}"))
            );
        }
        let cards_here = (0..18)
            .filter(|&i| {
                text.lines()
                    .any(|line| line == format!("Word: devotion{i}"))
            })
            .count();
        assert!(thick >= cards_here * 4);
        total_cards += cards_here;
        if cards_here > 0 {
            pages_with_cards += 1;
        }
    }
    assert_eq!(total_cards, 18);
    assert!(pages_with_cards > 1);
    assert!(pdf(&s).unwrap().starts_with(b"%PDF-"));
}

/// The notes of a 單字學習單 have a line per word (#687): each starts on its own line.
#[test]
fn each_line_of_a_frame_for_sharing_aloud_starts_on_its_own_line() {
    use crate::worksheet::{Block, Content, Item, ItemTier};
    let task = "Choose two words. Tell your partner what each word means.";
    let lines = |k| crate::worksheet::sharing::share_frame(k, task, "");
    let old = "My word is ______. It means ______. My sentence is ______.";
    let mut content = Content {
        blocks: vec![Block {
            id: "b1".into(),
            title: "Share".into(),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("填空".into()),
                prompt: task.into(),
                levels: Level::ALL.to_vec(),
                frame: lines(0),
                tiers: [(Level::Basic, 1), (Level::Advanced, 2)]
                    .map(|(level, k)| ItemTier {
                        level,
                        share: lines(k),
                        ..ItemTier::default()
                    })
                    .to_vec(),
                ..Item::default()
            }],
            ..Block::default()
        }],
        levels: Level::ALL.to_vec(),
        differentiated_from: Some(1),
        ..Content::default()
    };
    for (level, k) in [
        (Level::Standard, 0),
        (Level::Basic, 1),
        (Level::Advanced, 2),
    ] {
        let sheet = crate::worksheet::assemble::project("T", &content, level, Audience::Student);
        let xml = document(docx(&sheet).unwrap());
        let texts = pdf_texts(&sheet);
        let frame = lines(k);
        for line in frame.lines() {
            // The start of a line is the start of a run after a break, and of a line of the page.
            let start: String = line.chars().take(20).collect();
            let in_xml = start.replace('\'', "&apos;");
            assert!(
                xml.contains(&format!("preserve\">{start}"))
                    || xml.contains(&format!("preserve\">{in_xml}")),
                "{level:?} {line}: {xml}"
            );
            assert!(
                texts.iter().any(|t| t.3.starts_with(&start)),
                "{level:?} {line}: {texts:?}"
            );
        }
        assert_eq!(xml.matches("<w:br/>").count(), frame.lines().count() - 1);
    }
    // A frame saved before (#687) stays the one line it was.
    content.blocks[0].items[0].frame = old.into();
    let sheet =
        crate::worksheet::assemble::project("T", &content, Level::Standard, Audience::Student);
    let xml = document(docx(&sheet).unwrap());
    assert!(xml.contains(old) && !xml.contains("<w:br/>"), "{xml}");
    assert!(pdf_texts(&sheet).iter().any(|t| t.3.contains(old)));
}

#[test]
fn each_line_of_the_teacher_notes_starts_on_its_own_line() {
    let mut s = sheet(Audience::Teacher);
    s.blocks[0].teacher_notes = Some("first note\nsecond note\nthird note".into());
    let xml = document(docx(&s).unwrap());
    assert!(xml.contains("first note</w:t></w:r><w:r><w:br/></w:r>"));
    let fonts = Fonts::new(None).unwrap();
    let bank = ImageBank::new();
    let mut l = Layout::new(&fonts, &bank);
    layout_sheet(&mut l, &s);
    let texts: Vec<&str> = l
        .pages
        .iter()
        .flatten()
        .filter_map(|op| match op {
            Op::Text { text, .. } if text.ends_with(" note") => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["first note", "second note", "third note"]);
}
