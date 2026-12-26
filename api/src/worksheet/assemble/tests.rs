//! Tests of the assembly.

use super::*;
use std::collections::HashMap;

use crate::worksheet::frames::{without_own_number, FRAME_TASK};
use crate::worksheet::schemas::RawScaffoldSet;
use crate::worksheet::tiered;
use crate::worksheet::AnswerFormat;
use crate::worksheet::SupportKind;
use crate::worksheet::{
    Audience, Block, BlockKind, Bloom, Content, Item, Level, Material, Origin, Scaffold,
    ScaffoldType, Vocab, FMT_BLANK, FMT_CHOICE, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE,
    KIND_FRAMES, KIND_GUIDING, KIND_STEPS, KIND_WORD_LIST,
};

/// Every printed text of a sheet, one unit per line, with where it is.
fn text_lines(sheet: &Sheet) -> Vec<(String, String)> {
    text_units(sheet)
        .into_iter()
        .map(|u| (u.place, u.text))
        .collect()
}

#[derive(serde::Deserialize)]
struct TextCase<T> {
    text: String,
    expected: T,
}

#[derive(serde::Deserialize)]
struct LabelCase {
    index: usize,
    expected: String,
}

#[derive(serde::Deserialize)]
struct OptionCase {
    index: usize,
    #[serde(flatten)]
    printed: TextCase<String>,
}

#[derive(serde::Deserialize)]
struct AnswerCase {
    format: Option<String>,
    answer: String,
    options: Vec<String>,
    expected: String,
}

#[derive(serde::Deserialize)]
struct LinesCase {
    format: Option<String>,
    level: Level,
    expected: u8,
}

#[derive(serde::Deserialize)]
struct ReferenceCase {
    numbers: HashMap<usize, usize>,
    #[serde(flatten)]
    printed: TextCase<String>,
}

#[derive(serde::Deserialize)]
struct ShareCase {
    prompt: String,
    frame: String,
    expected: Option<(usize, usize)>,
}

#[derive(serde::Deserialize)]
struct ProjectionBlock {
    id: String,
    bloom: Option<crate::worksheet::Bloom>,
    instructions: String,
    item_levels: Vec<Level>,
}

#[derive(serde::Deserialize)]
struct ProjectionCase {
    level: Level,
    expected: Vec<(String, String, Vec<usize>)>,
}

#[derive(serde::Deserialize)]
struct BloomProjection {
    blocks: Vec<ProjectionBlock>,
    cases: Vec<ProjectionCase>,
}

#[derive(serde::Deserialize)]
struct AnswerFormats {
    all: Vec<String>,
    choices: Vec<String>,
    tiered: Vec<String>,
}

#[derive(serde::Deserialize)]
struct ScaffoldKinds {
    verbal: Vec<String>,
    instructional: Vec<String>,
    procedural: Vec<String>,
}

#[derive(serde::Deserialize)]
struct Limits {
    material_text_chars: usize,
    material_title_chars: usize,
    removed_scaffolds: usize,
}

#[derive(serde::Deserialize)]
struct BloomCounts {
    total_min: i32,
    total_max: i32,
    level_max: i32,
}

#[derive(serde::Deserialize)]
struct Rules {
    answer_formats: AnswerFormats,
    scaffold_kinds: ScaffoldKinds,
    bloom_counts: BloomCounts,
    limits: Limits,
    option_labels: Vec<LabelCase>,
    printed_options: Vec<OptionCase>,
    printed_answers: Vec<AnswerCase>,
    columns: Vec<TextCase<Option<Vec<String>>>>,
    placeholder_headings: Vec<TextCase<bool>>,
    answer_lines: Vec<LinesCase>,
    question_numbers: Vec<TextCase<String>>,
    references: Vec<ReferenceCase>,
    word_lists: Vec<TextCase<Option<Vec<String>>>>,
    share_counts: Vec<ShareCase>,
    block_letters: Vec<LabelCase>,
    bloom_projection: BloomProjection,
}

fn rules() -> Rules {
    serde_json::from_str(include_str!("../../../tests/fixtures/worksheet_rules.json"))
        .expect("worksheet rules shared with Vitest")
}

#[test]
fn labels_and_bloom_limits_match_the_shared_fixture() {
    use crate::materials::{MAX_PASTED_CHARS, MAX_TITLE_CHARS};
    use crate::worksheet::{
        tiered::OPEN_FORMATS, uses_choices, ANSWER_FORMATS, INSTRUCTIONAL_KINDS, MAX_LEVEL_COUNT,
        MAX_REMOVED_SCAFFOLDS, PROCEDURAL_KINDS, QUESTION_COUNT_RANGE, VERBAL_KINDS,
    };

    let Rules {
        answer_formats,
        scaffold_kinds,
        bloom_counts,
        limits,
        ..
    } = rules();
    assert_eq!(answer_formats.all, ANSWER_FORMATS);
    let choice_formats: Vec<_> = ANSWER_FORMATS
        .into_iter()
        .filter(|format| uses_choices(Some(format)))
        .collect();
    assert_eq!(answer_formats.choices, choice_formats);
    assert_eq!(answer_formats.tiered, OPEN_FORMATS);
    assert_eq!(scaffold_kinds.verbal, VERBAL_KINDS);
    assert_eq!(scaffold_kinds.instructional, INSTRUCTIONAL_KINDS);
    assert_eq!(scaffold_kinds.procedural, PROCEDURAL_KINDS);
    assert_eq!(bloom_counts.total_min, *QUESTION_COUNT_RANGE.start());
    assert_eq!(bloom_counts.total_max, *QUESTION_COUNT_RANGE.end());
    assert_eq!(bloom_counts.level_max, MAX_LEVEL_COUNT);
    assert_eq!(limits.material_text_chars, MAX_PASTED_CHARS);
    assert_eq!(limits.material_title_chars, MAX_TITLE_CHARS);
    assert_eq!(limits.removed_scaffolds, MAX_REMOVED_SCAFFOLDS);
}

#[test]
fn choices_and_answers_follow_the_shared_rules() {
    let rules = rules();
    for case in rules.option_labels {
        assert_eq!(option_label(case.index), case.expected);
    }
    for OptionCase { index, printed } in rules.printed_options {
        assert_eq!(
            printed_option(&printed.text, index),
            printed.expected,
            "{:?}",
            printed.text
        );
    }
    for case in rules.printed_answers {
        assert_eq!(
            printed_answer(case.format.as_deref(), &case.answer, &case.options),
            case.expected,
            "{:?} {:?}",
            case.format,
            case.answer,
        );
    }
}

#[test]
fn what_is_shared_is_counted_by_the_shared_rules() {
    for case in rules().share_counts {
        assert_eq!(
            crate::worksheet::sharing::share_counts(&case.prompt, &case.frame),
            case.expected,
            "{:?} {:?}",
            case.prompt,
            case.frame
        );
    }
}

#[test]
fn tables_and_word_lists_follow_the_shared_rules() {
    let rules = rules();
    for case in rules.columns {
        assert_eq!(
            super::super::columns_from_prompt(&case.text),
            case.expected,
            "{:?}",
            case.text
        );
    }
    for case in rules.placeholder_headings {
        assert_eq!(
            super::super::table::is_placeholder(&case.text),
            case.expected,
            "{:?}",
            case.text
        );
    }
    for case in rules.word_lists {
        assert_eq!(
            super::super::parse_word_list(&case.text),
            case.expected,
            "{:?}",
            case.text
        );
    }
}

#[test]
fn question_numbers_and_lines_follow_the_shared_rules() {
    let rules = rules();
    for case in rules.answer_lines {
        assert_eq!(
            answer_lines(case.format.as_deref(), case.level),
            case.expected,
            "{:?} {:?}",
            case.format,
            case.level
        );
    }
    for case in rules.question_numbers {
        assert_eq!(
            without_own_number(&case.text),
            case.expected,
            "{:?}",
            case.text
        );
    }
    for ReferenceCase { numbers, printed } in rules.references {
        assert_eq!(
            renumber_refs(&printed.text, &numbers),
            printed.expected,
            "{:?}",
            printed.text
        );
    }
}

#[test]
fn block_letters_and_bloom_projection_follow_the_shared_rules() {
    let rules = rules();
    for case in rules.block_letters {
        assert_eq!(letter(case.index), case.expected, "index {}", case.index);
    }
    let projection = rules.bloom_projection;
    let content = Content {
        levels: Level::ALL.to_vec(),
        blocks: projection
            .blocks
            .into_iter()
            .map(|block| {
                let items = if block.item_levels.is_empty() {
                    vec![]
                } else {
                    vec![item(
                        &format!("{}-i1", block.id),
                        &block.item_levels,
                        "簡答題",
                    )]
                };
                Block {
                    id: block.id,
                    enabled: true,
                    bloom: block.bloom,
                    instructions: block.instructions,
                    items,
                    ..Block::default()
                }
            })
            .collect(),
        ..Content::default()
    };
    for case in projection.cases {
        let sheet = project("Worksheet", &content, case.level, Audience::Student);
        let actual: Vec<_> = sheet
            .blocks
            .into_iter()
            .map(|block| {
                (
                    block.id,
                    block.label,
                    block.items.iter().map(|item| item.no).collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(actual, case.expected, "{:?}", case.level);
    }
}

#[test]
fn a_frame_written_as_a_question_prints_in_the_sentence_frames_box() {
    const FRAME: &str = "Hi! In the 3rd paragraph, the author describes ______. After reading it carefully, I identified ______ as one of the main characteristics of narrative writing.";
    let frame = |id: &str, format: &str| Item {
        prompt: FRAME.into(),
        ..item(id, &Level::ALL, format)
    };
    let question = |id: &str, format: &str, prompt: &str| Item {
        prompt: prompt.into(),
        ..item(id, &Level::ALL, format)
    };
    let content = |blocks: Vec<Block>| Content {
        blocks,
        levels: Level::ALL.to_vec(),
        ..Content::default()
    };

    // After an open question: the frame is that question's, and its number goes.
    let mut after_open = Block {
        id: "b1".into(),
        enabled: true,
        items: vec![
            question("q1", "簡答題", "What makes paragraph 3 a narrative?"),
            frame("q2", FMT_BLANK),
            question("q3", FMT_CHOICE, "Which word is a verb?"),
        ],
        ..Block::default()
    };
    assert_eq!(lift_frames(&mut after_open, ""), 1);
    let ids: Vec<&str> = after_open.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["q1", "q3"]);
    let s = &after_open.scaffolds[0];
    assert_eq!(
        (s.kind_type, s.kind.as_str(), s.content.as_str()),
        (ScaffoldType::Verbal, KIND_FRAMES, FRAME)
    );
    assert_eq!(s.levels, Level::ALL);

    // Otherwise the question stays (an exit ticket keeps its count) and asks for the frame.
    let mut alone = Block {
        id: "exit".into(),
        kind: BlockKind::ExitTicket,
        enabled: true,
        items: vec![
            frame("e1", FMT_BLANK),
            question("e2", "簡答題", "Which part was the hardest for you?"),
        ],
        ..Block::default()
    };
    assert_eq!(lift_frames(&mut alone, ""), 1);
    assert_eq!(alone.items[0].prompt, FRAME_TASK);
    assert_eq!(
        alone.items[0]
            .answer_format
            .as_ref()
            .map(AnswerFormat::as_str),
        Some("簡答題")
    );
    assert_eq!(alone.items[0].answer, "Answer e1", "its answer stays");

    // The teacher's own frame is hers.
    let mut mine = Block {
        id: "b2".into(),
        enabled: true,
        items: vec![Item {
            origin: Origin::Teacher,
            ..frame("t1", FMT_BLANK)
        }],
        ..Block::default()
    };
    assert_eq!(lift_frames(&mut mine, ""), 0);
    assert!(mine.scaffolds.is_empty());

    // On paper: one box, not numbered; the questions numbered 1, 2, 3 through the sheet.
    let sheet = project(
        "T",
        &content(vec![after_open, alone]),
        Level::Standard,
        Audience::Student,
    );
    let nos: Vec<usize> = sheet
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.no))
        .collect();
    assert_eq!(nos, [1, 2, 3, 4]);
    let prompts: Vec<&str> = sheet
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.prompt.as_str()))
        .collect();
    assert!(prompts.iter().all(|p| !p.contains("I identified")));
    for b in &sheet.blocks {
        assert_eq!(b.supports.len(), 1, "{}", b.id);
        assert_eq!(b.supports[0].heading, "Sentence frames");
        assert_eq!(b.supports[0].content, FRAME);
    }
}

fn item(id: &str, levels: &[Level], format: &str) -> Item {
    Item {
        id: id.into(),
        answer_format: Some(format.into()),
        prompt: format!("Prompt {id}"),
        answer: format!("Answer {id}"),
        evidence: "Evidence".into(),
        levels: levels.to_vec(),
        origin: Origin::Ai,
        ..Item::default()
    }
}

fn content() -> Content {
    let all = Level::ALL.to_vec();
    let mut warm = Block {
        id: WARMUP_ID.into(),
        kind: BlockKind::Warmup,
        title: "Warm-up".into(),
        items: vec![item("w1", &all, "簡答題")],
        vocabulary: vec![Vocab {
            word: "trust".into(),
            level: Some(2),
            definition: "belief".into(),
            ..Vocab::default()
        }],
        ..Block::default()
    };
    attach_scaffolds(&mut warm, None, &all, &[]);
    let mut act = Block {
        id: "b1".into(),
        title: "Paragraph 1: Find".into(),
        items: vec![
            item("s", &[Level::Basic], "簡答題"),
            item("c", &all, "段落寫作"),
            item("x", &[Level::Advanced], "選擇題"),
        ],
        teacher_notes: "設計理由".into(),
        ..Block::default()
    };
    let set = RawScaffoldSet {
        item_frames: Vec::new(),
        item_hints: Vec::new(),
        target: "b1".into(),
        verbal: vec![
            crate::worksheet::schemas::RawSupport {
                kind: KIND_FRAMES.into(),
                content_en: "I think ___ because ___.".into(),
            },
            crate::worksheet::schemas::RawSupport {
                kind: "提示與追問".into(),
                content_en: "Look at line 2.".into(),
            },
        ],
        instructional: vec![],
        procedural: vec![],
    };
    attach_scaffolds(&mut act, Some(&set), &all, &[]);
    let exit = Block {
        id: EXIT_ID.into(),
        kind: BlockKind::ExitTicket,
        title: "Exit ticket".into(),
        items: vec![item("e1", &all, "簡答題")],
        ..Block::default()
    };
    Content {
        blocks: vec![warm, act, exit],
        levels: all,
        ..Content::default()
    }
}

#[test]
fn word_tables_print_once_at_the_end_when_asked() {
    let mut c = content();
    c.blocks[1].vocabulary = vec![
        Vocab {
            word: "Trust".into(),
            definition: "again".into(),
            ..Vocab::default()
        },
        Vocab {
            word: "gather".into(),
            definition: "meet".into(),
            ..Vocab::default()
        },
    ];
    let in_blocks = project("T", &c, Level::Standard, Audience::Student);
    assert!(in_blocks.end_words.is_empty());
    assert_eq!(in_blocks.blocks[0].vocabulary.len(), 1);
    c.vocabulary_at_end = true;
    let at_end = project("T", &c, Level::Standard, Audience::Student);
    assert!(at_end.blocks.iter().all(|b| b.vocabulary.is_empty()));
    let words: Vec<&str> = at_end.end_words.iter().map(|w| w.word.as_str()).collect();
    assert_eq!(
        words,
        ["trust", "gather"],
        "a word listed twice prints once"
    );
    assert_eq!(
        at_end.blocks.len(),
        in_blocks.blocks.len(),
        "no block is lost"
    );
    assert!(text_units(&at_end)
        .iter()
        .any(|u| u.place == "字詞表" && u.kind == UnitKind::KeyWord));
}

#[test]
fn each_version_prints_its_own_language_of_meanings() {
    use crate::worksheet::{VocabLang, WordStep};
    let row = |word: &str, en: &str, zh: &str| Vocab {
        word: word.into(),
        definition: en.into(),
        meaning_zh: zh.into(),
        ..Vocab::default()
    };
    let mut c = content();
    c.blocks[0].vocabulary.clear();
    c.blocks[1].vocabulary = vec![
        row("amateur", "not doing something as a job", "業餘的"),
        row("trust", "to believe someone is honest", ""),
        row("glue", "", "膠水"),
    ];
    let printed = |c: &Content, level: Level, audience: Audience| -> Vec<String> {
        let sheet = project("T", c, level, audience);
        sheet
            .blocks
            .iter()
            .flat_map(|b| &b.vocabulary)
            .chain(&sheet.end_words)
            .map(|w| w.definition.clone())
            .collect()
    };
    let english = [
        "not doing something as a job",
        "to believe someone is honest",
        "膠水",
    ];
    let both = [
        "not doing something as a job 業餘的",
        "to believe someone is honest",
        "膠水",
    ];
    let chinese = ["業餘的", "to believe someone is honest", "膠水"];

    c.vocabulary_language = VocabLang::Both;
    for level in Level::ALL {
        assert_eq!(printed(&c, level, Audience::Student), both);
        assert_eq!(printed(&c, level, Audience::Teacher), both);
    }
    // One choice per version; the version without one follows the worksheet.
    c.vocabulary_language = VocabLang::Zh;
    c.vocabulary_language_by_level = [
        (Level::Basic, VocabLang::Both),
        (Level::Advanced, VocabLang::En),
    ]
    .into();
    for at_end in [false, true] {
        c.vocabulary_at_end = at_end;
        for audience in [Audience::Student, Audience::Teacher] {
            assert_eq!(printed(&c, Level::Basic, audience), both);
            assert_eq!(printed(&c, Level::Standard, audience), chinese);
            assert_eq!(printed(&c, Level::Advanced, audience), english);
        }
    }
    // A 單字學習單 in English never shows Chinese for a missing English meaning; one that also
    // prints the Chinese does.
    c.blocks[1].word_step = Some(WordStep::Guess);
    assert_eq!(
        printed(&c, Level::Advanced, Audience::Student),
        [english[0], english[1], ""]
    );
    assert_eq!(printed(&c, Level::Basic, Audience::Student), both);
}

#[test]
fn blocks_of_failed_steps_are_not_printed_and_letters_close_up() {
    let material = Material::default();
    let mut c = content();
    // The warm-up step failed: the editor keeps an empty block with a message.
    c.blocks[0] = placeholder(BlockKind::Warmup, WARMUP_ID, "暖身沒有產生成功", &material);
    c.blocks.insert(
        2,
        placeholder(
            BlockKind::Activity,
            "r1b2",
            "主要任務沒有產生成功",
            &material,
        ),
    );
    for audience in [Audience::Student, Audience::Teacher] {
        let sheet = project("T", &c, Level::Standard, audience);
        let kinds: Vec<BlockKind> = sheet.blocks.iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [BlockKind::Activity, BlockKind::ExitTicket]);
        assert_eq!(
            sheet.blocks[0].label, "A",
            "letters skip what is not printed"
        );
        assert_eq!(sheet.blocks[0].items[0].no, 1);
    }
    // A block that only has items in another version is left out of this one alone.
    let mut c = content();
    c.blocks[1].items.retain(|i| i.levels == [Level::Advanced]);
    c.blocks[1].scaffolds.clear();
    c.blocks[1].teacher_notes.clear();
    let standard = project("T", &c, Level::Standard, Audience::Student);
    assert_eq!(standard.blocks.len(), 2);
    let advanced = project("T", &c, Level::Advanced, Audience::Student);
    assert_eq!(advanced.blocks.len(), 3);
    assert_eq!(advanced.blocks[1].label, "B");
    // Instructions alone are worth printing (a discussion task without items).
    let mut c = content();
    c.blocks[1].items.clear();
    c.blocks[1].scaffolds.clear();
    c.blocks[1].instructions = "Discuss with a partner.".into();
    assert_eq!(
        project("T", &c, Level::Standard, Audience::Student)
            .blocks
            .len(),
        3
    );
}

#[test]
fn versions_share_the_core_and_differ_in_support() {
    let c = content();
    let sheet = |level| project("T", &c, level, Audience::Student);
    let (basic, standard, advanced) = (
        sheet(Level::Basic),
        sheet(Level::Standard),
        sheet(Level::Advanced),
    );
    let prompts =
        |s: &Sheet| -> Vec<String> { s.blocks[1].items.iter().map(|i| i.prompt.clone()).collect() };
    assert_eq!(prompts(&basic), ["Prompt s", "Prompt c"]);
    assert_eq!(prompts(&standard), ["Prompt c"]);
    assert_eq!(prompts(&advanced), ["Prompt c", "Prompt x"]);
    // Support: basic ≥ standard ≥ advanced; the procedural steps are everywhere.
    assert_eq!(basic.blocks[1].supports.len(), 2);
    assert_eq!(standard.blocks[1].supports.len(), 1);
    assert_eq!(advanced.blocks[1].supports.len(), 0);
    for s in [&basic, &standard, &advanced] {
        assert!(!s.blocks[1].steps.is_empty());
        assert!(
            !s.blocks[0].steps.is_empty(),
            "the program adds steps when the model gave none"
        );
    }
    // The same room to answer in every version (issue #289).
    assert_eq!(basic.blocks[1].items[1].lines, 5);
    assert_eq!(advanced.blocks[1].items[0].lines, 5);
    assert_eq!(advanced.blocks[1].items[1].lines, 0);
}

#[test]
fn glosses_print_in_their_versions_and_are_not_analysed() {
    let mut c = content();
    c.blocks[1].glosses = vec![crate::worksheet::Gloss {
        word: "abandon".into(),
        pos: "v.".into(),
        meaning_zh: "拋棄".into(),
        definition_en: String::new(),
        levels: vec![Level::Basic],
        origin: Origin::Ai,
    }];
    let basic = project("T", &c, Level::Basic, Audience::Student);
    assert_eq!(basic.blocks[1].glosses[0].text(), "(v.) 拋棄");
    let teacher = project("T", &c, Level::Basic, Audience::Teacher);
    assert_eq!(teacher.blocks[1].glosses.len(), 1, "both audiences");
    let standard = project("T", &c, Level::Standard, Audience::Student);
    assert!(standard.blocks[1].glosses.is_empty());
    assert!(!serde_json::to_string(&standard)
        .unwrap()
        .contains("glosses"));
    assert!(text_units(&basic).iter().all(|u| !u.text.contains("拋棄")));
    // What 換字 may change.
    let kinds: Vec<UnitKind> = text_units(&basic).iter().map(|u| u.kind).collect();
    assert_eq!(kinds[0], UnitKind::Title);
    assert!(kinds.contains(&UnitKind::KeyWord) && kinds.contains(&UnitKind::Question));
    assert!(!UnitKind::KeyWord.replaceable() && !UnitKind::WordBank.replaceable());
    assert!(UnitKind::Question.replaceable() && UnitKind::Option.replaceable());
    assert!(UnitKind::TableHeading.replaceable());
    assert!(UnitKind::OrganizerHeading.replaceable() && !UnitKind::OrganizerContent.replaceable());
}

#[test]
fn answers_exist_only_in_the_teacher_version() {
    let c = content();
    let student =
        serde_json::to_value(project("T", &c, Level::Standard, Audience::Student)).unwrap();
    let text = student.to_string();
    assert!(!text.contains("Answer") && !text.contains("Evidence") && !text.contains("設計理由"));
    assert!(!text.contains("\"answer\"") && !text.contains("teacher_notes"));
    let teacher = project("T", &c, Level::Standard, Audience::Teacher);
    assert_eq!(
        teacher.blocks[1].items[0].answer.as_deref(),
        Some("Answer c")
    );
    assert_eq!(teacher.blocks[1].teacher_notes.as_deref(), Some("設計理由"));
}

#[test]
fn order_letters_numbers_and_switches() {
    let mut c = content();
    let s = project("T", &c, Level::Standard, Audience::Student);
    assert_eq!(
        s.blocks
            .iter()
            .map(|b| b.label.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", ""]
    );
    assert_eq!(
        s.blocks
            .iter()
            .flat_map(|b| b.items.iter().map(|i| i.no))
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    c.blocks[0].enabled = false;
    c.blocks[2].enabled = false;
    let s = project("T", &c, Level::Standard, Audience::Student);
    assert_eq!(s.blocks.len(), 1);
    assert_eq!(
        (s.blocks[0].label.as_str(), s.blocks[0].items[0].no),
        ("A", 1)
    );
    let lines = text_lines(&s);
    assert!(lines
        .iter()
        .any(|(place, text)| place == "A 活動 · 第 1 題" && text == "Prompt c"));
}

#[test]
fn a_ticked_kind_is_kept_in_the_lowest_selected_version() {
    let only_advanced = [Level::Advanced];
    assert_eq!(
        scaffold_levels(
            ScaffoldType::Verbal,
            KIND_GUIDING,
            &only_advanced,
            &[KIND_GUIDING]
        ),
        Some(vec![Level::Advanced])
    );
    assert_eq!(
        scaffold_levels(ScaffoldType::Verbal, KIND_GUIDING, &only_advanced, &[]),
        None
    );
    assert_eq!(
        scaffold_levels(ScaffoldType::Procedural, KIND_STEPS, &only_advanced, &[]),
        Some(vec![Level::Advanced])
    );
    assert_eq!(
        item_levels("support", &[Level::Standard]),
        Vec::<Level>::new()
    );
}

#[test]
fn hints_print_in_the_lowest_version_there_is() {
    let mut c = content();
    c.blocks[1].items[1].hint = "Look at the second sentence.".into();
    let hint_in = |c: &Content, level: Level| {
        project("T", c, level, Audience::Student).blocks[1]
            .items
            .iter()
            .any(|i| i.hint.as_deref() == Some("Look at the second sentence."))
    };
    // A 閱讀理解題 of one version prints its hints there, never nowhere.
    c.levels = vec![Level::Standard];
    assert!(hint_in(&c, Level::Standard));
    // Without 基礎版, 一般版 has the most support.
    c.levels = vec![Level::Standard, Level::Advanced];
    assert!(hint_in(&c, Level::Standard));
    assert!(!hint_in(&c, Level::Advanced));
    c.levels = vec![Level::Advanced];
    assert!(hint_in(&c, Level::Advanced));
    // With 基礎版, only there (as before).
    c.levels = Level::ALL.to_vec();
    assert!(hint_in(&c, Level::Basic));
    assert!(!hint_in(&c, Level::Standard));
    // No versions set (older worksheets): 一般版.
    assert!(hint_shown(Level::Standard, &[]));
    assert!(!hint_shown(Level::Basic, &[]));
}

#[test]
fn bloom_tags_are_for_teachers_and_hints_for_the_basic_version() {
    let mut c = content();
    c.blocks[1].title = "Part B · Look Closer".into();
    c.blocks[1].items[1].bloom = Some(Bloom::Analyze);
    c.blocks[1].items[1].hint = "Look at the second sentence.".into();
    c.blocks[1].items[0].hint = "Start with: The writer …".into();
    for level in Level::ALL {
        let student = project("T", &c, level, Audience::Student);
        let json = serde_json::to_value(&student).unwrap().to_string();
        assert!(!json.contains("\"bloom\"") && !json.contains("bloom_summary"));
        let hints: Vec<&SheetItem> = student
            .blocks
            .iter()
            .flat_map(|b| &b.items)
            .filter(|i| i.hint.is_some())
            .collect();
        if level == Level::Basic {
            assert_eq!(hints.len(), 2);
            assert!(json.contains("Look at the second sentence."));
        } else {
            assert!(hints.is_empty(), "{level:?}");
            assert!(!json.contains("Look at the second sentence."));
        }
    }
    // The teacher version tags every question (null when it has no level) and sums up
    // each block; hints still only in 基礎版.
    let teacher = project("T", &c, Level::Standard, Audience::Teacher);
    let item = &teacher.blocks[1].items[0];
    assert_eq!(item.bloom, Some(Some(Bloom::Analyze)));
    assert_eq!(item.hint, None);
    assert_eq!(teacher.blocks[0].items[0].bloom, Some(None));
    assert_eq!(
        teacher.blocks[1].bloom_summary.as_deref(),
        Some("Bloom：分析 1")
    );
    assert_eq!(teacher.blocks[0].bloom_summary, None);
    let json = serde_json::to_value(&teacher).unwrap();
    assert_eq!(
        json["blocks"][0]["items"][0]["bloom"],
        serde_json::Value::Null
    );
    assert!(json["blocks"][0]["items"][0].get("bloom").is_some());
    assert_eq!(json["blocks"][1]["items"][0]["bloom"], "analyze");
    let basic = project("T", &c, Level::Basic, Audience::Teacher);
    assert_eq!(
        basic.blocks[1].items[0].hint.as_deref(),
        Some("Start with: The writer …")
    );
    // The Part letter follows the printed letter.
    assert_eq!(teacher.blocks[1].title, "Part B · Look Closer");
    c.blocks[0].enabled = false;
    let s = project("T", &c, Level::Standard, Audience::Student);
    assert_eq!(s.blocks[0].title, "Part A · Look Closer");
    assert!(
        text_lines(&project("T", &c, Level::Basic, Audience::Student))
            .iter()
            .any(|(place, text)| place.ends_with("題提示") && text == "Start with: The writer …")
    );
}

/// A 差異化學習單 block: one question with its three versions, plus a question stored before
/// the redesign (no versions of its own, a hint).
fn differentiated() -> Content {
    use crate::worksheet::ItemTier;
    let tier = |level, kind, support: &[&str], bank: &[&str], answer: &str| ItemTier {
        level,
        support_kind: kind,
        model_sentence: "The neighbors thought the umbrellas would be gone.".into(),
        support: support.iter().map(|s| s.to_string()).collect(),
        word_bank: bank.iter().map(|s| s.to_string()).collect(),
        answer: answer.into(),
        scoring: format!("{} 評分", level.label()),
        ..Default::default()
    };
    let all = Level::ALL.to_vec();
    Content {
        blocks: vec![Block {
            id: "r1b1".into(),
            title: "Understand the Text".into(),
            bloom: Some(Bloom::Understand),
            items: vec![
                Item {
                    id: "q1".into(),
                    answer_format: Some("簡答題".into()),
                    prompt: "What did the neighbors think?".into(),
                    answer: "They were sure every umbrella would be gone.".into(),
                    levels: all.clone(),
                    bloom: Some(Bloom::Understand),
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
                            SupportKind::SentenceStarter,
                            &["The neighbors thought that …"],
                            &[],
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
                },
                Item {
                    id: "old".into(),
                    answer_format: Some("簡答題".into()),
                    prompt: "An older question?".into(),
                    answer: "Old answer.".into(),
                    levels: all.clone(),
                    hint: "Start with: I think".into(),
                    ..Item::default()
                },
            ],
            ..Block::default()
        }],
        levels: all,
        ..Content::default()
    }
}

#[test]
fn the_three_versions_share_the_questions_and_differ_in_support() {
    let c = differentiated();
    let sheet = |level, audience| project("T", &c, level, audience);
    let prompts = |s: &Sheet| -> Vec<String> {
        s.blocks
            .iter()
            .flat_map(|b| b.items.iter().map(|i| i.prompt.clone()))
            .collect()
    };
    let basic = sheet(Level::Basic, Audience::Student);
    let standard = sheet(Level::Standard, Audience::Student);
    let advanced = sheet(Level::Advanced, Audience::Student);
    assert_eq!(prompts(&basic), prompts(&standard));
    assert_eq!(prompts(&standard), prompts(&advanced));
    // Support: 基礎版 a frame with its word bank in alphabetical order, 一般版 a starter,
    // 進階版 none.
    let s = basic.blocks[0].items[0].support.as_ref().unwrap();
    assert_eq!(
        (s.kind, s.heading),
        (SupportKind::SentenceFrame, "Sentence frame")
    );
    assert_eq!(s.word_bank, ["gone", "umbrellas"]);
    let s = standard.blocks[0].items[0].support.as_ref().unwrap();
    assert_eq!(s.lines, ["The neighbors thought that …"]);
    assert_eq!(advanced.blocks[0].items[0].support, None);
    // The older question keeps its hint in 基礎版 only.
    assert_eq!(
        basic.blocks[0].items[1].hint.as_deref(),
        Some("Start with: I think")
    );
    assert_eq!(standard.blocks[0].items[1].hint, None);
    assert_eq!(basic.blocks[0].items[0].hint, None);
    // Students: a neutral code, no answers, no scoring notes, no 分層說明.
    let codes: Vec<Option<String>> = [&basic, &standard, &advanced]
        .iter()
        .map(|s| s.version_code.clone())
        .collect();
    assert_eq!(
        codes,
        [Some("A".into()), Some("B".into()), Some("C".into())]
    );
    for s in [&basic, &standard, &advanced] {
        let json = serde_json::to_value(s).unwrap().to_string();
        assert!(!json.contains("\"answer\"") && !json.contains("scoring"));
        assert!(!json.contains("tiering_note") && !json.contains("評分"));
        assert!(!json.contains("model_sentence"));
    }
    // Teachers: this version's answer and scoring note, and the 分層說明.
    let t = sheet(Level::Basic, Audience::Teacher);
    assert_eq!(
        t.blocks[0].items[0].answer.as_deref(),
        Some("umbrellas, gone")
    );
    assert_eq!(t.blocks[0].items[0].scoring.as_deref(), Some("基礎版 評分"));
    assert_eq!(t.blocks[0].items[1].answer.as_deref(), Some("Old answer."));
    // Made before the 「差異化學習單」 button: its own 分層說明, not the new one.
    assert_eq!(t.tiering_note.as_deref(), Some(tiered::OLD_TIERED_REASON));
    let t = sheet(Level::Advanced, Audience::Teacher);
    assert_eq!(
        t.blocks[0].items[0].answer.as_deref(),
        Some("They were sure every umbrella would be gone.")
    );
    // The same Bloom distribution in every version.
    let summaries: Vec<Option<String>> = Level::ALL
        .iter()
        .map(|l| sheet(*l, Audience::Teacher).blocks[0].bloom_summary.clone())
        .collect();
    assert!(summaries.iter().all(|x| *x == summaries[0]));
    // The vocabulary check reads the printed support too.
    assert!(text_lines(&basic)
        .iter()
        .any(|(place, text)| place.ends_with("題字庫") && text == "gone, umbrellas"));
    // Made with the button: the note that says wording, start and share differ.
    let mut made = differentiated();
    made.differentiated_from = Some(1);
    let t = project("T", &made, Level::Basic, Audience::Teacher);
    assert_eq!(t.tiering_note.as_deref(), Some(tiered::TIERED_REASON));
    // One version only: no code, no note.
    let mut single = differentiated();
    single.levels = vec![Level::Standard];
    let s = project("T", &single, Level::Standard, Audience::Student);
    assert_eq!(s.version_code, None);
}

#[test]
fn a_simplified_text_keeps_the_original_paragraphs() {
    let material = Material::pasted(
        None,
        0,
        "T",
        "First paragraph of the text.\n\nSecond paragraph of the text.",
        "",
    )
    .0;
    let mut c = content();
    c.blocks[1].paragraph_ids = vec![material.paragraphs[1].id.clone()];
    c.blocks[1].scaffolds.push(Scaffold {
        id: "b1-si9".into(),
        kind_type: ScaffoldType::Instructional,
        kind: KIND_SIMPLIFIED.into(),
        content: "An easier way to say it.".into(),
        levels: vec![Level::Basic],
        origin: Origin::Ai,
        ..Scaffold::default()
    });
    let mut basic = project("T", &c, Level::Basic, Audience::Student);
    keep_original_text(&mut basic, &c, &material);
    assert_eq!(
        basic.blocks[1].original_text,
        ["Second paragraph of the text."]
    );
    assert!(basic.blocks[1]
        .supports
        .iter()
        .any(|s| s.heading == "Simplified text"));
    // A version without the simplified text prints no original either.
    let mut standard = project("T", &c, Level::Standard, Audience::Student);
    keep_original_text(&mut standard, &c, &material);
    assert!(standard.blocks.iter().all(|b| b.original_text.is_empty()));
}

#[test]
fn a_support_does_not_repeat_its_heading() {
    let headings = SUPPORT_HEADINGS
        .iter()
        .map(|(_, h)| *h)
        .chain([SUPPORT_FALLBACK]);
    for heading in headings {
        for content in [
            format!("{heading}: reason, result"),
            format!("{}: reason, result", heading.to_uppercase()),
            format!("{}:reason, result", heading.to_lowercase()),
            format!("  {heading} ：reason, result"),
            format!("{heading}\nreason, result"),
            "reason, result".to_string(),
        ] {
            assert_eq!(
                without_heading(&content, heading),
                "reason, result",
                "{heading}: {content:?}"
            );
        }
        assert_eq!(without_heading(&format!("{heading}:"), heading), "");
        assert_eq!(without_heading(heading, heading), "");
        // The heading word starting a sentence, or a longer word, is part of the text.
        let sentence = format!("{heading} helps you answer.");
        assert_eq!(without_heading(&sentence, heading), sentence);
        let plural = format!("{heading}s: reason");
        assert_eq!(without_heading(&plural, heading), plural);
    }
    let example = "Example (a different question): Q: Why? A: Because.";
    assert_eq!(without_heading(example, "Example"), example);
    // Only the support's own heading goes; a different label is its text.
    assert_eq!(
        without_heading("Word bank: reason", "Key words"),
        "Word bank: reason"
    );
    // Non-ASCII text where the heading would end does not panic.
    assert_eq!(without_heading("字詞表：理由", "Hints"), "字詞表：理由");
}

#[test]
fn the_sheet_prints_a_support_heading_once() {
    let all = Level::ALL.to_vec();
    let mut b = Block {
        id: "b1".into(),
        title: "Paragraph 1: Find".into(),
        items: vec![item("c", &all, "簡答題")],
        ..Block::default()
    };
    let support = |kind: &str, content: &str| crate::worksheet::schemas::RawSupport {
        kind: kind.into(),
        content_en: content.into(),
    };
    let set = RawScaffoldSet {
        item_frames: Vec::new(),
        item_hints: Vec::new(),
        target: "b1".into(),
        verbal: vec![
            support(KIND_WORD_LIST, "Word Bank: reason, result, however"),
            support(KIND_FRAMES, "Sentence frames:\nI think ___ because ___."),
            // Nothing but the heading: nothing to print.
            support(KIND_GUIDING, "Guiding questions:"),
        ],
        instructional: vec![],
        procedural: vec![],
    };
    attach_scaffolds(&mut b, Some(&set), &all, &[KIND_GUIDING]);
    let c = Content {
        blocks: vec![b],
        levels: all,
        ..Content::default()
    };
    let sheet = project("T", &c, Level::Basic, Audience::Student);
    let printed: Vec<(&str, &str)> = sheet.blocks[0]
        .supports
        .iter()
        .map(|s| (s.heading.as_str(), s.content.as_str()))
        .collect();
    assert_eq!(
        printed,
        [
            ("Word bank", "reason, result, however"),
            ("Sentence frames", "I think ___ because ___."),
        ]
    );
    // The vocabulary check reads the same printed text.
    assert!(text_lines(&sheet)
        .iter()
        .any(|(_, text)| text == "reason, result, however"));
}

#[test]
fn row_labels_become_a_first_column_and_an_old_table_prints_as_before() {
    use crate::worksheet::ItemTable;
    let t = ItemTable {
        columns: vec!["Path A".into(), " Path B ".into()],
        rows: 3,
        row_labels: vec![" Claim ".into(), "Supporting detail".into()],
        label_heading: String::new(),
    };
    let s = SheetTable::of(&t);
    // A corner cell for the labels, then the headings; every row has a label (or none).
    assert_eq!(s.columns, ["", "Path A", "Path B"]);
    assert_eq!(s.row_labels, ["Claim", "Supporting detail", ""]);
    assert!(s.has_headings());
    // No labels (or only blank ones): the table the sheet always printed.
    for labels in [vec![], vec![" ".to_string()]] {
        let old = SheetTable::of(&ItemTable {
            row_labels: labels,
            ..t.clone()
        });
        assert_eq!(old.columns, ["Path A", "Path B"]);
        assert!(old.row_labels.is_empty());
    }
    // A stored table from before row labels existed still loads.
    let stored: ItemTable = serde_json::from_str(r#"{"columns":["A","B"],"rows":3}"#).unwrap();
    assert!(stored.row_labels.is_empty());
    assert!(!serde_json::to_string(&stored)
        .unwrap()
        .contains("row_labels"));
}

#[test]
fn each_format_prints_its_own_answer_space() {
    let q = |id: &str, format: &str| Item {
        id: id.into(),
        answer_format: Some(format.into()),
        prompt: "Complete the table: Who? / Why? (Question 1)".into(),
        options: vec!["A choice".into(), " ".into(), "Another".into()],
        levels: vec![Level::Standard],
        ..Item::default()
    };
    let mut own = q("own", FMT_TABLE);
    own.table = Some(crate::worksheet::ItemTable {
        columns: vec![" Problem ".into(), "Solution".into(), String::new()],
        rows: 5,
        row_labels: Vec::new(),
        label_heading: String::new(),
    });
    let mut legacy = q("legacy", "");
    legacy.answer_format = None;
    let c = Content {
        blocks: vec![Block {
            id: "b1".into(),
            items: vec![
                q("choice", FMT_CHOICE),
                q("short", "簡答題"),
                q("table", FMT_TABLE),
                own,
                q("organizer", FMT_ORGANIZER),
                legacy,
            ],
            ..Block::default()
        }],
        levels: vec![Level::Standard],
        ..Content::default()
    };
    let s = project("T", &c, Level::Standard, Audience::Student);
    let items = &s.blocks[0].items;
    // Choices print for the formats that use them (and for a question without a format),
    // without the empty ones; the other formats keep them unprinted.
    assert_eq!(items[0].options, ["A choice", "Another"]);
    assert_eq!(items[5].options, ["A choice", "Another"]);
    for it in &items[1..5] {
        assert!(it.options.is_empty(), "{}", it.id);
    }
    // A table: the prompt's columns until the teacher sets her own; nothing else has one.
    assert_eq!(
        items[2].table,
        Some(SheetTable {
            columns: vec!["Who?".into(), "Why?".into()],
            rows: crate::worksheet::TABLE_ROWS,
            row_labels: Vec::new(),
        })
    );
    let t = items[3].table.as_ref().unwrap();
    assert_eq!(t.columns, ["Problem", "Solution", ""]);
    assert_eq!(t.rows, 5);
    assert!(t.has_headings());
    assert_eq!((items[2].lines, items[4].lines, items[1].lines), (0, 0, 3));
    for i in [0, 1, 4, 5] {
        assert_eq!(items[i].table, None);
    }
    assert!(text_lines(&s)
        .iter()
        .any(|(place, text)| place.ends_with("第 4 題表格") && text == "Problem Solution"));
}

#[test]
fn a_starter_never_prints_a_word_bank() {
    let mut c = differentiated();
    // 一般版 switched from a frame to a starter keeps its bank (for the way back) unprinted.
    c.blocks[0].items[0].tiers[1].word_bank = vec!["umbrellas".into()];
    let standard = project("T", &c, Level::Standard, Audience::Student);
    let s = standard.blocks[0].items[0].support.as_ref().unwrap();
    assert_eq!(s.kind, SupportKind::SentenceStarter);
    assert!(s.word_bank.is_empty());
    // A bank still prints with a frame, a cloze and a word bank.
    for kind in [
        SupportKind::SentenceFrame,
        SupportKind::Cloze,
        SupportKind::WordBank,
    ] {
        c.blocks[0].items[0].tiers[1].support_kind = kind;
        let s = project("T", &c, Level::Standard, Audience::Student);
        assert_eq!(
            s.blocks[0].items[0].support.as_ref().unwrap().word_bank,
            ["umbrellas"]
        );
    }
}

#[test]
fn group_work_gets_its_own_steps() {
    let b = Block {
        student_tasks: vec!["小組共同完成".into()],
        paragraph_ids: vec!["p1".into()],
        ..Block::default()
    };
    assert!(auto_steps(&b).iter().any(|s| s.contains("group")));
}

#[test]
fn a_frame_wrapped_in_a_writing_task_is_lifted_too() {
    const FRAME: &str =
        "Hi! In Paragraph 2, the author describes ______. I identified ______ as the main idea.";
    let mut b = Block {
        id: "b1".into(),
        enabled: true,
        items: vec![
            Item {
                prompt: "Which sentence is the topic sentence?".into(),
                ..item("q1", &Level::ALL, FMT_CHOICE)
            },
            Item {
                prompt: format!("Write a short analysis paragraph using the frame: {FRAME}"),
                ..item("q2", &Level::ALL, FMT_PARAGRAPH)
            },
        ],
        ..Block::default()
    };
    assert_eq!(lift_frames(&mut b, ""), 1);
    // Not after an open question: it stays and asks for the frame (#71), without the wrapper.
    assert_eq!(b.items[1].prompt, FRAME_TASK);
    assert_eq!(b.scaffolds[0].content, FRAME);
}

#[test]
fn a_support_prints_under_its_own_heading() {
    let support = |id: &str, kind_type, kind: &str, heading: Option<&str>| Scaffold {
        id: id.into(),
        kind_type,
        kind: kind.into(),
        levels: Level::ALL.to_vec(),
        heading: heading.map(str::to_string),
        ..Scaffold::default()
    };
    let mut c = content();
    c.blocks[1].scaffolds = vec![
        // Unheaded steps print as the block's numbered steps, as before.
        Scaffold {
            steps: vec!["Read the paragraph.".into()],
            ..support("b1-sp", ScaffoldType::Procedural, KIND_STEPS, None)
        },
        // A template's Directions box prints as a box of lines under the sample's heading.
        Scaffold {
            steps: vec![
                "Identify the common idea.".into(),
                "Underline the topic sentence.".into(),
            ],
            ..support(
                "b1-s1",
                ScaffoldType::Procedural,
                KIND_STEPS,
                Some("Directions"),
            )
        },
        Scaffold {
            content: "Sentence Frame for Sharing: Hi! In Paragraph 1, the author describes ___."
                .into(),
            ..support(
                "b1-s2",
                ScaffoldType::Verbal,
                KIND_FRAMES,
                Some(" Sentence Frame for Sharing "),
            )
        },
        Scaffold {
            content: "The author describes ___ to show ___.".into(),
            ..support("b1-s3", ScaffoldType::Verbal, KIND_FRAMES, None)
        },
    ];
    c.normalise().unwrap();
    assert_eq!(
        c.blocks[1].scaffolds[2].heading.as_deref(),
        Some("Sentence Frame for Sharing"),
        "trimmed"
    );
    let sheet = project("T", &c, Level::Standard, Audience::Student);
    let b = sheet
        .blocks
        .iter()
        .find(|b| b.id == c.blocks[1].id)
        .unwrap();
    assert_eq!(b.steps, ["Read the paragraph."]);
    let printed: Vec<(&str, &str)> = b
        .supports
        .iter()
        .map(|s| (s.heading.as_str(), s.content.as_str()))
        .collect();
    assert_eq!(
        printed,
        [
            (
                "Directions",
                "Identify the common idea.\nUnderline the topic sentence."
            ),
            (
                "Sentence Frame for Sharing",
                "Hi! In Paragraph 1, the author describes ___."
            ),
            ("Sentence frames", "The author describes ___ to show ___."),
        ]
    );
    // A heading longer than a heading is refused.
    let mut long = c.clone();
    long.blocks[1].scaffolds[1].heading = Some("H".repeat(81));
    assert!(long.normalise().is_err());
}

#[test]
fn a_sheet_uses_one_name_for_one_idea() {
    let block = |id: &str, instructions: &str, prompt: &str| Block {
        id: id.into(),
        instructions: instructions.into(),
        items: vec![Item {
            prompt: prompt.into(),
            ..item(&format!("{id}-i1"), &Level::ALL, "簡答題")
        }],
        ..Block::default()
    };
    let sheet = || {
        vec![
            block(
                "b1",
                "Read paragraph 1 of this informative writing.",
                "Name one feature of informative writing.",
            ),
            block(
                "b2",
                "Expository writing explains facts.",
                "Which expository text features do you see? Informative texts use facts.",
            ),
        ]
    };
    // The template's word wins.
    let mut blocks = sheet();
    let n = unify_terms(
        &mut blocks,
        &["Features of expository writing", "informative"],
        true,
    );
    assert_eq!(n, 3);
    assert_eq!(
        blocks[0].instructions,
        "Read paragraph 1 of this expository writing."
    );
    assert_eq!(
        blocks[1].items[0].prompt,
        "Which expository text features do you see? Expository texts use facts."
    );
    // Without one there, the material's; without that either, the most used (capitals kept).
    let mut blocks = sheet();
    unify_terms(&mut blocks, &["", "An informative essay about bees."], true);
    assert_eq!(
        blocks[1].instructions,
        "Informative writing explains facts."
    );
    let mut blocks = sheet();
    unify_terms(&mut blocks, &[], true);
    assert_eq!(
        blocks[1].instructions,
        "Informative writing explains facts."
    );
    // A third name of the same idea.
    let mut three = vec![block(
        "b3",
        "Informational texts give facts.",
        "Name one feature of informative writing.",
    )];
    unify_terms(&mut three, &["informative writing"], true);
    assert_eq!(three[0].instructions, "Informative texts give facts.");
    // One word throughout: nothing to do; one block made again follows the others.
    let mut one = [sheet().remove(0)];
    assert_eq!(unify_terms(&mut one, &["expository texts"], true), 0);
    assert_eq!(unify_terms(&mut one, &["expository texts"], false), 2);
    assert_eq!(
        one[0].items[0].prompt,
        "Name one feature of expository writing."
    );
}

#[test]
fn the_overlay_marks_what_a_version_adds_and_counts_it() {
    // Issue #289: one teacher sheet that shows what the more supported version adds.
    let mut c = content();
    c.blocks[1].items[1].hint = "Look at the last paragraph.".into();
    c.blocks[1].items[1].frame = "Hi, everyone. I think ___ because ___. Thanks.".into();
    let mut basic = project("T", &c, Level::Basic, Audience::Teacher);
    assert!(basic.overlay.is_none(), "only when asked");
    overlay(&mut basic, "T", &c, Level::Advanced);
    let o = basic.overlay.clone().unwrap();
    assert!(
        o.title.starts_with("基礎版") && o.title.contains("＝進階版"),
        "{}",
        o.title
    );
    // The shared question: its hint and frame print in 基礎版 only.
    let shared = basic.blocks[1].items.iter().find(|i| i.id == "c").unwrap();
    let parts: Vec<AddedPart> = shared.added.iter().map(|m| m.part).collect();
    assert_eq!(parts, [AddedPart::Hint, AddedPart::Frame]);
    // The block's frames and hints boxes are 基礎版's (and 一般版's) only.
    let added: Vec<Option<AddedKind>> = basic.blocks[1].supports.iter().map(|s| s.added).collect();
    assert!(
        added.iter().all(|a| *a == Some(AddedKind::Hint)),
        "{added:?}"
    );
    let hints = o.counts.iter().find(|n| n.kind == AddedKind::Hint).unwrap();
    assert_eq!(hints.count, 2 + added.len());
    assert!(hints.text.starts_with("提示 ") && hints.text.ends_with(" 則"));
    // Questions of one version only are said, both ways (the versions should match).
    assert_eq!(o.warnings.len(), 2, "{:?}", o.warnings);
    // A hint that gives the answer away is said too.
    c.blocks[1].items[1].hint = "Read the word immediately before professor.".into();
    let mut again = project("T", &c, Level::Basic, Audience::Teacher);
    overlay(&mut again, "T", &c, Level::Advanced);
    let warnings = again.overlay.unwrap().warnings;
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("可能洩漏答案") && w.contains("哪個字的前後")),
        "{warnings:?}"
    );
    // The base marks nothing against itself: a version that adds nothing says so in counts.
    let mut adv = project("T", &c, Level::Advanced, Audience::Teacher);
    overlay(&mut adv, "T", &c, Level::Advanced);
    let none = adv.overlay.unwrap();
    assert!(none.counts.is_empty());
    let json = serde_json::to_value(project("T", &c, Level::Basic, Audience::Teacher)).unwrap();
    assert!(
        json.get("overlay").is_none(),
        "absent from every other sheet"
    );
}

#[test]
fn settle_review_drops_stale_entries_and_notes_each_block() {
    let scaffold = |steps: &[&str], review: &[&str]| Scaffold {
        id: "sp".into(),
        kind_type: ScaffoldType::Procedural,
        kind: KIND_STEPS.into(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
        review: review.iter().map(|s| s.to_string()).collect(),
        ..Scaffold::default()
    };
    let block = |title: &str, scaffold: Scaffold| Block {
        enabled: true,
        title: title.into(),
        scaffolds: vec![scaffold],
        ..Block::default()
    };
    let mut content = Content {
        blocks: vec![
            block(
                "Roof gardens",
                scaffold(&["Read.", "Find the birds."], &["Find the birds.", "Gone."]),
            ),
            block(
                "Other",
                scaffold(&["Read.", "Write."], &["Rewritten step."]),
            ),
        ],
        ..Content::default()
    };
    assert_eq!(settle_review(&mut content), 1);
    assert_eq!(
        content.blocks[0].scaffolds[0].review,
        vec!["Find the birds."]
    );
    assert!(content.blocks[1].scaffolds[0].review.is_empty());
    assert_eq!(content.notices.len(), 1, "{:?}", content.notices);
    assert!(
        content.notices[0].contains("Roof gardens")
            && content.notices[0].contains("Find the birds.")
    );
}

#[test]
fn settle_review_drops_flagged_steps_when_enough_remain() {
    let scaffold = |steps: &[&str], review: &[&str]| Scaffold {
        id: "sp".into(),
        kind_type: ScaffoldType::Procedural,
        kind: KIND_STEPS.into(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
        review: review.iter().map(|s| s.to_string()).collect(),
        ..Scaffold::default()
    };
    let mut content = Content {
        blocks: vec![Block {
            enabled: true,
            title: "Test".into(),
            scaffolds: vec![scaffold(&["Step 1.", "Step 2.", "Step 3."], &["Step 2."])],
            ..Block::default()
        }],
        ..Content::default()
    };
    assert_eq!(settle_review(&mut content), 0);
    assert_eq!(
        content.blocks[0].scaffolds[0].steps,
        vec!["Step 1.", "Step 3."]
    );
    assert!(content.blocks[0].scaffolds[0].review.is_empty());
    assert!(content.notices.is_empty());
}

#[test]
fn note_missing_formats_pushes_a_notice_for_unused_formats() {
    let mut content = Content {
        blocks: vec![Block {
            enabled: true,
            items: vec![Item {
                answer_format: Some(FMT_SHORT.into()),
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };
    let ticked = vec![FMT_SHORT.to_string(), FMT_TABLE.to_string()];
    let missing = note_missing_formats(&mut content, &ticked);
    assert_eq!(missing, vec![FMT_TABLE.to_string()]);
    assert_eq!(content.notices.len(), 1);
    assert!(content.notices[0].contains(FMT_TABLE));

    let mut content2 = Content {
        blocks: vec![Block {
            enabled: true,
            items: vec![Item {
                answer_format: Some(FMT_SHORT.into()),
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };
    let ticked2 = vec![FMT_SHORT.to_string()];
    let missing2 = note_missing_formats(&mut content2, &ticked2);
    assert!(missing2.is_empty());
    assert!(content2.notices.is_empty());

    let mut content3 = Content {
        blocks: vec![Block {
            enabled: false,
            items: vec![Item {
                answer_format: Some(FMT_SHORT.into()),
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };
    let ticked3 = vec![FMT_SHORT.to_string()];
    let missing3 = note_missing_formats(&mut content3, &ticked3);
    assert_eq!(missing3, vec![FMT_SHORT.to_string()]);
}
