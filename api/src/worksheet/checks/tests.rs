//! Tests of the step checks.

use super::*;
use crate::checks::CheckResult;
use crate::memory::OptionHabits;
use crate::worksheet::bloom::{RawBloomCheck, RawBloomLevel};
use crate::worksheet::organizer::RawOrganizer;
use crate::worksheet::schemas::{
    RawBlock, RawExit, RawExitItem, RawItem, RawScaffoldSet, RawScaffolds, RawTasks, RawWarmup,
};
use crate::worksheet::schemas::{RawProcedure, RawSupport};
use crate::worksheet::table::RawTable;
use crate::worksheet::template::{SupportRole, WsTemplateSupport};
use crate::worksheet::tiered::{RawLinkingWords, RawTieredLevel, RawVersion};
use crate::worksheet::Bloom;
use crate::worksheet::FMT_PARAGRAPH;
use crate::worksheet::{
    Level, Practice, ScaffoldType, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_SHORT, FMT_TRUE_FALSE,
    KIND_FRAMES,
};

fn choice_item(options: &[&str]) -> RawItem {
    serde_json::from_value(serde_json::json!({
        "item_id":"q1","answer_format":FMT_CHOICE,"tier":"core","prompt_en":"Choose.",
        "options":options,"answer_en":"One","evidence":null
    }))
    .unwrap()
}

#[test]
fn without_a_habit_the_option_rules_are_exactly_the_old_ones() {
    // The switch off (or no count habit): exactly 4 distinct options, matching ≥ 3, with
    // the same messages as before teacher memory existed.
    let none = OptionHabits::default();
    assert!(item_wellformed(&choice_item(&["One", "Two", "Three", "Four"]), none).is_ok());
    for options in [
        &["One", "Two"][..],
        &["One", "Two", "Three"],
        &["One", "Two", "Three", "Four", "Five"],
        &["One", "Two", "Two", "Four"],
    ] {
        assert_eq!(
            item_wellformed(&choice_item(options), none).unwrap_err(),
            "選擇題要有 4 個不重複的選項"
        );
    }
    assert_eq!(
        item_wellformed(&choice_item(&["Two", "Three", "Four", "Five"]), none).unwrap_err(),
        "選擇題的 answer_en 必須與其中一個選項完全相同"
    );
    let mut matching = choice_item(&["a", "b"]);
    matching.answer_format = FMT_MATCHING.into();
    assert_eq!(
        item_wellformed(&matching, none).unwrap_err(),
        "配對題的 options 至少要 3 個"
    );
    matching.options.push("c".into());
    assert!(item_wellformed(&matching, none).is_ok());
}

#[test]
fn a_confirmed_count_habit_additionally_allows_that_count_only() {
    let three = OptionHabits {
        choice_options: Some(3),
        matching_pairs: Some(2),
    };
    assert!(item_wellformed(&choice_item(&["One", "Two", "Three"]), three).is_ok());
    // The default stays acceptable (the teacher's explicit request for this run wins).
    assert!(item_wellformed(&choice_item(&["One", "Two", "Three", "Four"]), three).is_ok());
    for options in [
        &["One", "Two"][..],
        &["One", "Two", "Three", "Four", "Five"],
    ] {
        assert_eq!(
            item_wellformed(&choice_item(options), three).unwrap_err(),
            "選擇題要有 4 個或 3 個（老師確認的習慣）不重複的選項"
        );
    }
    assert!(item_wellformed(&choice_item(&["One", "Two", "Two"]), three).is_err());
    let mut matching = choice_item(&["a", "b"]);
    matching.answer_format = FMT_MATCHING.into();
    assert!(item_wellformed(&matching, three).is_ok());
    matching.options.pop();
    assert_eq!(
        item_wellformed(&matching, three).unwrap_err(),
        "配對題的 options 至少要 2 個"
    );
    // A habit above the default minimum does not make matching stricter.
    let six = OptionHabits {
        choice_options: Some(5),
        matching_pairs: Some(6),
    };
    let mut matching = choice_item(&["a", "b", "c"]);
    matching.answer_format = FMT_MATCHING.into();
    assert!(item_wellformed(&matching, six).is_ok());
    assert!(item_wellformed(&choice_item(&["One", "Two", "Three", "Four", "Five"]), six).is_ok());
}

fn out_item(
    format: &str,
    prompt: &str,
    options: &[&str],
    answer: &str,
) -> crate::worksheet::schemas::RawOutItem {
    crate::worksheet::schemas::RawOutItem {
        answer_format: format.into(),
        prompt: prompt.into(),
        options: options.iter().map(|o| o.to_string()).collect(),
        answer: answer.into(),
        bloom: None,
        organizer: None,
        table: None,
    }
}

#[test]
fn choice_letters_are_stripped_and_letter_answers_become_the_option() {
    let mut options: Vec<String> = [
        "A. To stop fishing",
        "B. To use fewer bags",
        "C. To build a museum",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut answer = "B".to_string();
    normalize_choice(&mut options, &mut answer);
    assert_eq!(
        options,
        ["To stop fishing", "To use fewer bags", "To build a museum"]
    );
    assert_eq!(answer, "To use fewer bags");

    let mut options: Vec<String> = ["(A) red", "(B) blue"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut answer = "(B) Blue.".to_string();
    normalize_choice(&mut options, &mut answer);
    assert_eq!(answer, "blue");

    // Options that merely start with a capital "A" word are left alone.
    let mut options: Vec<String> = ["A lot of people", "Few people"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut answer = "few people".to_string();
    normalize_choice(&mut options, &mut answer);
    assert_eq!(options, ["A lot of people", "Few people"]);
    assert_eq!(answer, "Few people");
}

#[test]
fn syllable_answers_come_from_the_dictionary() {
    let passage = paragraphs().join("\n");
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Task I. Syllable Separation and Oral Reading".into(),
        instructions: "Separate the words into syllables (e.g., be-ha-vior).".into(),
        scaffold: "".into(),
        supports: Vec::new(),
        items: vec![
            out_item(FMT_BLANK, "dramatic", &[], "dra-ma-tic"),
            out_item(FMT_BLANK, "invisible", &[], "in-vis-i-ble"),
            out_item(FMT_BLANK, "Kaohsiung", &[], "Kao-hsi-ung"),
            out_item(
                FMT_CHOICE,
                "Which division is right?",
                &["au-to-ma-tic", "au-to-mat-ic"],
                "au-to-ma-tic",
            ),
            out_item(
                FMT_CHOICE,
                "Which division is right?",
                &["pat-ience", "pati-ence"],
                "pat-ience",
            ),
        ],
    };
    let ctx = SectionCtx {
        passage: &passage,
        item_count: 5,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let e = evaluate_section(&raw, &ctx);
    let out = e.output.unwrap();
    assert_eq!(
        out.instructions,
        "Separate the words into syllables (e.g., be-hav-ior)."
    );
    let answers: Vec<&str> = out.items.iter().map(|i| i.answer.as_str()).collect();
    assert_eq!(
        answers,
        ["dra-mat-ic", "in-vis-i-ble", "Kao-hsi-ung", "au-to-mat-ic"],
        "corrected, kept, unknown word left alone, choice moved; no right option: dropped"
    );
    let result = e
        .results
        .iter()
        .find(|r| r.name == "syllables_match_dictionary")
        .unwrap();
    assert!(!result.passed, "the dropped choice item fails the check");

    // Outside a syllable section an answer with a hyphen is not touched.
    let other = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 1: Details".into(),
        instructions: "Answer.".into(),
        scaffold: "".into(),
        supports: Vec::new(),
        items: vec![out_item(FMT_BLANK, "Word?", &[], "dra-ma-tic")],
    };
    let out = evaluate_section(&other, &ctx).output.unwrap();
    assert_eq!(out.items[0].answer, "dra-ma-tic");
}

#[test]
fn template_sections_are_checked_and_grounded() {
    let passage = paragraphs().join("\n");
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 1: Details".into(),
        instructions: "請閱讀第一段並回答。".into(),
        scaffold: "".into(),
        supports: Vec::new(),
        items: vec![
            out_item(
                FMT_CHOICE,
                "Which sentence is in paragraph 1?",
                &[P1, "No.", "Yes."],
                "A",
            ),
            out_item(FMT_CHOICE, "Pick one.", &["a", "a"], "a"),
            out_item("探究", "Explore.", &[], "x"),
            out_item("簡答題", &format!("Why? {P2}"), &[], P2),
            out_item("簡答題", "What happened first?", &[], "Something happened."),
            out_item("簡答題", "And then?", &[], "More."),
        ],
    };
    let e = evaluate_section(
        &raw,
        &SectionCtx {
            passage: &passage,
            item_count: 1,
            needs_external: false,
            tables_asked: false,
            english_tables: false,
            objectives: &[],
        },
    );
    assert!(e.needs_repair());
    let out = e.output.unwrap();
    // Chinese instructions are fine here (the template's language decides).
    assert_eq!(out.instructions, "請閱讀第一段並回答。");
    assert_eq!(out.items.len(), 1, "capped at item_count");
    assert_eq!(out.items[0].answer, P1, "a bare letter names the option");
    assert_eq!(out.items[0].evidence.as_deref(), Some(P1));

    let external = crate::worksheet::schemas::RawSectionOut {
        title: "Watch https://youtube.com/x".into(),
        instructions: "Watch the video your teacher gives you.".into(),
        scaffold: "".into(),
        supports: Vec::new(),
        items: vec![
            out_item(
                "簡答題",
                "See www.ted.com/talk and answer: ______",
                &[],
                "x",
            ),
            out_item(
                "簡答題",
                "After the material, write one key point: ______",
                &[],
                P1,
            ),
        ],
    };
    let e = evaluate_section(
        &external,
        &SectionCtx {
            passage: &passage,
            item_count: 3,
            needs_external: true,
            tables_asked: false,
            english_tables: false,
            objectives: &[],
        },
    );
    let out = e.output.unwrap();
    assert_eq!(out.title, "");
    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].evidence, None);
    let empty = crate::worksheet::schemas::RawSectionOut {
        items: Vec::new(),
        ..external
    };
    let e = evaluate_section(
        &empty,
        &SectionCtx {
            passage: &passage,
            item_count: 3,
            needs_external: true,
            tables_asked: false,
            english_tables: false,
            objectives: &[],
        },
    );
    assert!(e.output.is_none() && e.needs_repair());
}

const P1: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.";
const P2: &str = "Her neighbors laughed at the idea. They were sure every umbrella would be gone.";
const P3: &str =
    "In the first month, twelve umbrellas did disappear. However, something unexpected followed.";

fn paragraphs() -> Vec<String> {
    vec![P1.to_string(), P2.to_string(), P3.to_string()]
}

fn item(format: &str, prompt: &str, answer: &str) -> RawItem {
    RawItem {
        item_id: "x".into(),
        answer_format: format.into(),
        tier: "core".into(),
        prompt_en: prompt.into(),
        options: vec![],
        organizer: None,
        table: None,
        answer_en: answer.into(),
        evidence: None,
        bloom: Some("understand".into()),
    }
}

fn block(nos: &[i64], function: &str, items: Vec<RawItem>) -> RawBlock {
    RawBlock {
        block_id: "B".into(),
        paragraph_nos: nos.to_vec(),
        title_en: "Read".into(),
        info_function: function.into(),
        practice: None,
        student_tasks: vec!["理解內容".into()],
        objective_refs: vec![],
        instructions_en: "Answer.".into(),
        items,
        design_reason_zh: "理由".into(),
        image_slots: Vec::new(),
    }
}

/// The blocks with their Q4 stages written in order, as version 3 of the prompt asks.
fn staged(mut blocks: Vec<RawBlock>) -> Vec<RawBlock> {
    let n = blocks.len();
    for (i, b) in blocks.iter_mut().enumerate() {
        b.practice = Some(Practice::for_position(i, n).label().to_string());
    }
    blocks
}

fn failed(e: &[CheckResult]) -> Vec<&'static str> {
    e.iter().filter(|r| !r.passed).map(|r| r.name).collect()
}

fn tasks_ctx<'a>(paragraphs: &'a [String], objectives: &'a [String]) -> TasksCtx<'a> {
    TasksCtx {
        paragraphs,
        objective_ids: objectives,
        item_budget: 6,
        exact_count: false,
        only: None,
        habits: OptionHabits::default(),
        objectives: &[],
    }
}

#[test]
fn good_tasks_pass_and_get_sequential_ids() {
    let p = paragraphs();
    let raw = RawTasks {
        blocks: staged(vec![
            block(
                &[1],
                "發現資訊",
                vec![item("簡答題", "Where was the stand?", "Outside her shop.")],
            ),
            block(
                &[2],
                "分析資訊",
                vec![item(
                    "簡答題",
                    "Why did they laugh?",
                    "They expected theft.",
                )],
            ),
            block(
                &[3],
                "創造資訊",
                vec![item("段落寫作", "Write your own ending.", "Answers vary.")],
            ),
        ]),
    };
    let e = evaluate_tasks(&raw, &tasks_ctx(&p, &[]));
    assert!(!e.needs_repair(), "{:?}", failed(&e.results));
    let blocks = e.output.unwrap();
    assert_eq!(blocks[2].block_id, "B3");
    assert_eq!(blocks[2].items[0].item_id, "B3-1");
}

#[test]
fn task_organizers_are_cleaned_and_english_only() {
    use crate::worksheet::organizer::{RawOrgCell, RawOrgSection};
    let p = paragraphs();
    let org = |label: &str| RawOrganizer {
        kind: "t_chart".into(),
        title: String::new(),
        center: "not a mind map".into(),
        sections: [label, "After"]
            .iter()
            .map(|l| RawOrgSection {
                label: l.to_string(),
                cells: vec![RawOrgCell {
                    answer: "rain".into(),
                    ..RawOrgCell::default()
                }],
            })
            .collect(),
    };
    let with = |format: &str, label: &str| {
        let mut it = item(format, "Complete the chart.", "Answers vary.");
        it.organizer = Some(org(label));
        RawTasks {
            blocks: staged(vec![block(&[1, 2, 3], "整理資訊", vec![it])]),
        }
    };
    let e = evaluate_tasks(&with("圖像組織", "Before"), &tasks_ctx(&p, &[]));
    assert!(!failed(&e.results).contains(&"english_only"));
    let kept = e.output.unwrap()[0].items[0].organizer.clone().unwrap();
    assert_eq!(kept.kind, "t_chart");
    assert!(kept.center.is_empty(), "the centre is only for a mind map");
    // Chinese in an organizer: a repair call, and the organizer is dropped (a box prints).
    let e = evaluate_tasks(&with("圖像組織", "之前"), &tasks_ctx(&p, &[]));
    assert!(failed(&e.results).contains(&"english_only"));
    assert!(e.output.unwrap()[0].items[0].organizer.is_none());
    // An organizer on another format is dropped without a repair call.
    let e = evaluate_tasks(&with("簡答題", "Before"), &tasks_ctx(&p, &[]));
    assert!(!failed(&e.results).contains(&"organizer_wellformed"));
    assert!(e.output.unwrap()[0].items[0].organizer.is_none());
}

#[test]
fn task_tables_carry_real_headings_and_row_labels() {
    let p = paragraphs();
    let prompt = "Complete a T-chart with two columns: Unconventional Path as a Positive Choice and Speaker Justifying His Decision. For each interpretation, record its claim and one supporting detail.";
    let with = |format: &str, prompt: &str, table: Option<RawTable>| {
        let mut it = item(format, prompt, "Answers vary.");
        it.table = table;
        RawTasks {
            blocks: staged(vec![block(&[1, 2, 3], "整理資訊", vec![it])]),
        }
    };
    let table = |cols: &[&str], rows: &[&str]| RawTable {
        columns: cols.iter().map(|c| c.to_string()).collect(),
        row_labels: rows.iter().map(|c| c.to_string()).collect(),
        label_heading: String::new(),
    };
    // Real headings and labels pass untouched.
    let good = table(&["Path", "Speaker"], &["Claim", "Supporting detail"]);
    let e = evaluate_tasks(
        &with("表格整理", prompt, Some(good.clone())),
        &tasks_ctx(&p, &[]),
    );
    assert!(e.results.iter().all(|r| r.passed), "{:?}", e.problems);
    assert_eq!(e.output.unwrap()[0].items[0].table, Some(good));
    // 「Column 1」: repaired from the question's own words, no repair call.
    let bad = table(&["Column 1", "Column 2"], &["Claim", "Supporting detail"]);
    let e = evaluate_tasks(&with("表格整理", prompt, Some(bad)), &tasks_ctx(&p, &[]));
    assert!(!e.needs_repair(), "{:?}", e.problems);
    assert!(e.repairs.iter().any(|r| r.contains("欄名改用題目裡寫的")));
    let t = e.output.unwrap()[0].items[0].table.clone().unwrap();
    assert_eq!(
        t.columns,
        [
            "Unconventional Path as a Positive Choice",
            "Speaker Justifying His Decision"
        ]
    );
    // The question names nothing and the model wrote placeholders and no labels: a repair
    // call, and the question stays (the teacher fills the headings in).
    let e = evaluate_tasks(
        &with(
            "表格整理",
            "Complete the table.",
            Some(table(&["Column 1", "Column 2"], &[])),
        ),
        &tasks_ctx(&p, &[]),
    );
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    let t = e.output.unwrap()[0].items[0].table.clone().unwrap();
    assert_eq!(t.columns, ["", ""]);
    // Chinese headings in a student table: a repair call, the table is dropped.
    let e = evaluate_tasks(
        &with(
            "表格整理",
            prompt,
            Some(table(&["優點", "Cons"], &["Claim"])),
        ),
        &tasks_ctx(&p, &[]),
    );
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    assert!(e.output.unwrap()[0].items[0].table.is_none());
    // A table on another format is dropped without a repair call.
    let e = evaluate_tasks(
        &with("簡答題", prompt, Some(table(&["A", "B"], &["Claim"]))),
        &tasks_ctx(&p, &[]),
    );
    assert!(!e.needs_repair());
    assert!(e.output.unwrap()[0].items[0].table.is_none());
}

#[test]
fn tasks_go_from_modelling_to_independent_work() {
    let p = paragraphs();
    let three = |stages: [Option<&str>; 3]| RawTasks {
        blocks: vec![
            (1, "發現資訊", stages[0]),
            (2, "分析資訊", stages[1]),
            (3, "創造資訊", stages[2]),
        ]
        .into_iter()
        .map(|(no, f, s)| {
            let mut b = block(&[no], f, vec![item("簡答題", &format!("Q{no}?"), "A.")]);
            b.practice = s.map(str::to_string);
            b
        })
        .collect(),
    };
    // In order: no repair.
    let ok = three([Some("示範"), Some("同儕練習"), Some("獨立應用")]);
    assert!(!evaluate_tasks(&ok, &tasks_ctx(&p, &[])).needs_repair());
    // Backwards, a label outside the four, or missing: one repair call, and the blocks are
    // relabelled in order so the output stays usable.
    for bad in [
        three([Some("獨立應用"), Some("同儕練習"), Some("示範")]),
        three([Some("示範"), Some("討論"), Some("獨立應用")]),
        three([None, None, None]),
    ] {
        let e = evaluate_tasks(&bad, &tasks_ctx(&p, &[]));
        assert_eq!(failed(&e.results), ["practice_in_order"]);
        assert!(e.problems.iter().any(|p| p.contains("示範 → 共同練習")));
        let stages: Vec<String> = e
            .output
            .unwrap()
            .into_iter()
            .map(|b| b.practice.unwrap())
            .collect();
        assert_eq!(stages, ["示範", "同儕練習", "獨立應用"]);
    }
    // Reordered blocks are judged in their new order (the stage follows the position).
    let mut swapped = three([Some("示範"), Some("同儕練習"), Some("獨立應用")]);
    swapped.blocks.swap(0, 2);
    let e = evaluate_tasks(&swapped, &tasks_ctx(&p, &[]));
    let names = failed(&e.results);
    assert!(names.contains(&"blocks_in_paragraph_order"), "{names:?}");
    assert!(!names.contains(&"practice_in_order"), "{names:?}");
    // A single-block regeneration keeps its block's stage (set by the caller).
    let only = [2i64];
    let ctx = TasksCtx {
        only: Some(&only),
        ..tasks_ctx(&p, &[])
    };
    let one = RawTasks {
        blocks: vec![block(&[2], "分析資訊", vec![item("簡答題", "Q?", "A.")])],
    };
    assert!(!evaluate_tasks(&one, &ctx).needs_repair());
}

#[test]
fn tasks_drop_what_fails_and_say_why() {
    let p = paragraphs();
    let mut cjk = item("簡答題", "請回答 Why?", "Because.");
    cjk.tier = "support".into();
    let mut spliced = item(
        "簡答題",
        "What happened in the first month?",
        "Twelve disappeared.",
    );
    spliced.evidence = Some("In the first month ... unexpected followed.".into());
    let mut mcq = item("選擇題", "Pick one.", "A");
    mcq.options = vec!["A".into(), "B".into()];
    let leak = item(
        "簡答題",
        "They were sure every umbrella would be gone. What were they sure about?",
        "every umbrella would be gone",
    );
    let mut labelled = block(
        &[2],
        "發現資訊",
        vec![item("簡答題", "Who laughed?", "The neighbors."), leak],
    );
    labelled.student_tasks.push("探究".into());
    labelled.objective_refs = vec!["O9".into()];
    let raw = RawTasks {
        blocks: vec![
            block(
                &[1],
                "發現資訊",
                vec![item("簡答題", "Where?", "Outside."), cjk, mcq],
            ),
            labelled,
            block(&[3], "發現資訊", vec![spliced]),
            block(&[3], "高層次思考", vec![item("簡答題", "Q?", "A.")]),
        ],
    };
    let objectives = vec!["O1".to_string()];
    let e = evaluate_tasks(&raw, &tasks_ctx(&p, &objectives));
    let names = failed(&e.results);
    for expected in [
        "labels_from_spec_sets",
        "english_only",
        "items_wellformed",
        "answer_not_in_prompt",
        "objective_refs_valid",
        "at_least_3_info_functions",
    ] {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    let blocks = e.output.unwrap();
    assert_eq!(
        blocks.len(),
        3,
        "the block with a label outside the set is gone"
    );
    assert_eq!(blocks[0].items.len(), 1);
    assert_eq!(blocks[1].student_tasks, vec!["理解內容".to_string()]);
    assert!(blocks[1].objective_refs.is_empty());
    assert_eq!(blocks[1].items.len(), 1);
    // The spliced evidence has no verbatim piece of five words: cleared in code, reported
    // as repaired (not as a failure).
    assert_eq!(blocks[2].items[0].evidence, None);
    let evidence = e
        .results
        .iter()
        .find(|r| r.name == "evidence_verbatim")
        .unwrap();
    assert!(evidence.passed);
    assert!(evidence
        .detail
        .as_deref()
        .unwrap()
        .contains("清空這一題的依據"));
    assert!(!e.repairs.is_empty() && !e.problems.is_empty());
}

#[test]
fn blanks_are_recognised_in_every_form_the_sheet_prints() {
    for prompt in [
        "The town was ______.",
        "The town was ___ and ___.",
        "The town was ＿＿＿.",
        "The town was ( ).",
        "The town was (   ).",
        "The town was （　）.",
        "The town was （）.",
    ] {
        assert!(has_blank_marker(prompt), "{prompt}");
    }
    for prompt in [
        "The town was quiet.",
        "The town_was quiet.",
        "Call f() twice.",
        "The town was __ quiet.",
    ] {
        assert!(!has_blank_marker(prompt), "{prompt}");
    }
}

#[test]
fn a_fill_in_without_a_blank_is_blanked_from_its_answer_or_made_a_short_answer() {
    // The teacher's report: the full sentences, the answer's phrases listed apart.
    let prompt = "Narrative writing helps readers understand a sequence of events and the emotions of the characters... When a text creates a vivid image of the scene, it becomes more engaging and persuasive.";
    let answer = "Narrative writing, understand a sequence of events and the emotions of the characters, vivid image of the scene, engaging, persuasive";
    assert_eq!(
        missing_blank(prompt, answer),
        MissingBlank::Blanked(
            "______ helps readers ______... When a text creates a ______, it becomes more ______ and ______."
                .into()
        )
    );
    // Any case, whole words only, numbering and end punctuation of the answer ignored.
    assert_eq!(
        missing_blank(
            "The stand was outside her shop. Outside, it rained; the outsider waited.",
            "(1) outside."
        ),
        MissingBlank::Blanked(
            "The stand was ______ her shop. ______, it rained; the outsider waited.".into()
        )
    );
    assert_eq!(
        missing_blank(
            "Mrs. Lin put an umbrella stand outside.",
            "1. umbrella stand; 2) a"
        ),
        MissingBlank::Blanked("Mrs. Lin put an ______ outside.".into()),
        "a part shorter than three characters is not blanked"
    );
    // Nothing of the answer in the prompt, or nothing left to read: a 簡答題.
    assert_eq!(
        missing_blank("Mrs. Lin put an umbrella stand", "outside"),
        MissingBlank::ShortAnswer
    );
    assert_eq!(
        missing_blank("Narrative writing.", "narrative writing"),
        MissingBlank::ShortAnswer
    );
    assert_eq!(missing_blank("Why?", ""), MissingBlank::ShortAnswer);
}

#[test]
fn a_fill_in_needs_a_blank_in_every_generator() {
    let p = paragraphs();
    let passage = p.join("\n");
    // 完整學習單 (tasks): a blank passes; none fails and is blanked from the answer; none and
    // no answer in the prompt fails and becomes a 簡答題.
    let raw = RawTasks {
        blocks: staged(vec![block(
            &[1],
            "發現資訊",
            vec![
                item(
                    "填空題",
                    "Mrs. Lin put an umbrella stand ______ her shop.",
                    "outside",
                ),
                item(
                    "填空題",
                    "Mrs. Lin put an umbrella stand outside her shop.",
                    "outside",
                ),
                item(
                    "填空題",
                    "What did Mrs. Lin put outside?",
                    "an umbrella stand",
                ),
            ],
        )]),
    };
    let one = TasksCtx {
        only: Some(&[1]),
        ..tasks_ctx(&p, &[])
    };
    let e = evaluate_tasks(&raw, &one);
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    assert!(
        e.problems.iter().all(|p| p.contains("沒有空格")),
        "{:?}",
        e.problems
    );
    let items = &e.output.unwrap()[0].items;
    assert_eq!(items.len(), 3);
    assert_eq!(
        items[0].prompt_en,
        "Mrs. Lin put an umbrella stand ______ her shop."
    );
    assert_eq!(
        items[1].prompt_en,
        "Mrs. Lin put an umbrella stand ______ her shop."
    );
    assert_eq!(items[1].answer_format, "填空題");
    assert_eq!(items[2].answer_format, FMT_SHORT);
    assert!(e
        .repairs
        .iter()
        .any(|r| r.starts_with("把題目裡參考答案的字詞換成 ______")));
    assert!(e
        .repairs
        .iter()
        .any(|r| r.starts_with("題目裡沒有參考答案的字詞可以挖空，改成簡答題")));
    // With the blank everywhere, nothing fails.
    let raw = RawTasks {
        blocks: staged(vec![block(
            &[1],
            "發現資訊",
            vec![item("填空題", "The stand was outside her ( ).", "shop")],
        )]),
    };
    assert!(!evaluate_tasks(&raw, &one).needs_repair());

    // 照版型產生, 逐區修改 and the prep revise (evaluate_section / evaluate_revision).
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 2".into(),
        instructions: "Answer.".into(),
        scaffold: "".into(),
        supports: Vec::new(),
        items: vec![out_item(
            FMT_BLANK,
            "Her neighbors laughed at the idea.",
            &[],
            "laughed",
        )],
    };
    let ctx = SectionCtx {
        passage: &passage,
        item_count: 5,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let e = evaluate_section(&raw, &ctx);
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    let out = e.output.unwrap();
    assert_eq!(out.items[0].prompt, "Her neighbors ______ at the idea.");
    assert_eq!(out.items[0].answer_format, FMT_BLANK);

    // Exit ticket: a reflection has no answer to blank: a 簡答題.
    let raw = RawExit {
        estimated_minutes: 3,
        items: vec![
            exit_item(
                "E1",
                "形成性評量",
                "Today I learned that ______.",
                Some("trust matters"),
            ),
            exit_item(
                "E2",
                "學生反思",
                "The hardest part of today was the reading.",
                None,
            ),
        ],
    };
    let e = evaluate_exit(
        &raw,
        &ExitCtx {
            objective_ids: &[],
            task_prompts: &[],
            passage: "",
            objectives: &[],
        },
    );
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    let items = e.output.unwrap();
    assert_eq!(items[0].answer_format, FMT_BLANK);
    assert_eq!(items[1].answer_format, FMT_SHORT);
}

#[test]
fn a_sentence_frame_alone_is_not_a_question() {
    let passage =
        "I went to the market with my mother. The neighbors thought the umbrellas would be gone.";
    for frame in [
        // The teacher's report: printed as question 20.
        "Hi! In the 3rd paragraph, the author describes ______. After reading it carefully, I identified ______ as one of the main characteristics of narrative writing, as seen in the text where ______.",
        "I think ______ because ______.",
        "Today I learned that ___.",
        "In my opinion, the ending is ______ because ______.",
    ] {
        assert!(sentence_frame_only(frame, passage), "{frame}");
    }
    for question in [
        // Not the student's voice: a fill-in question about the text.
        "The neighbors thought the ______ would be gone.",
        // First person, but quoted from the material: a cloze.
        "I ______ to the market with my mother.",
        // A question or an instruction of its own, with a frame to use.
        "What do I think about the ______?",
        "Use the frame to answer: I think ______ because ______.",
        "Complete the sentence: I identified ______ as a feature of the story.",
        "Explain your choice. I chose ______ because ______.",
        // No blank to complete.
        "I think the story is sad.",
    ] {
        assert!(!sentence_frame_only(question, passage), "{question}");
    }
}

#[test]
fn an_exit_question_that_is_only_a_frame_is_sent_back() {
    let frame = "Hi! In the 3rd paragraph, the author describes ______. After reading it carefully, I identified ______ as one of the main characteristics of narrative writing.";
    let mut first = exit_item("E1", "形成性評量", frame, Some("the setting"));
    first.answer_format = FMT_SHORT.into();
    let mut second = exit_item(
        "E2",
        "學生反思",
        "Which part of today's text was the hardest for you?",
        None,
    );
    second.answer_format = FMT_SHORT.into();
    let raw = RawExit {
        estimated_minutes: 3,
        items: vec![first, second],
    };
    let e = evaluate_exit(
        &raw,
        &ExitCtx {
            objective_ids: &[],
            task_prompts: &[],
            passage: &paragraphs().join("\n"),
            objectives: &[],
        },
    );
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    assert!(e.problems[0].contains("只有句型框架"), "{:?}", e.problems);
    assert!(e.problems[0].contains("招呼語"));
    assert!(e.repairs[0].starts_with("句型框架移出題號"));
    // Kept: the block is assembled with the frame in its box (assemble::lift_frames).
    assert_eq!(e.output.unwrap()[0].prompt_en, frame);
}

fn exit_item(id: &str, purpose: &str, prompt: &str, answer: Option<&str>) -> RawExitItem {
    RawExitItem {
        item_id: id.into(),
        purpose: purpose.into(),
        prompt_en: prompt.into(),
        answer_format: FMT_BLANK.into(),
        options: vec![],
        student_tasks: vec!["學習反思".into()],
        objective_refs: vec![],
        sample_answer_en: answer.map(str::to_string),
        bloom: Some("understand".into()),
    }
}

/// What `evaluate_exit_items` makes of one exit-ticket item (the checks of a whole ticket
/// left out), as its failed checks and whether it is kept.
fn exit_verdict(item: RawExitItem) -> (Vec<&'static str>, bool) {
    let raw = RawExit {
        estimated_minutes: 3,
        items: vec![item],
    };
    let e = evaluate_exit_items(
        &raw,
        &ExitCtx {
            objective_ids: &[],
            task_prompts: &[],
            passage: "",
            objectives: &[],
        },
        false,
    );
    (failed(&e.results), e.output.is_some())
}

#[test]
fn exit_choice_items_are_as_strict_as_the_other_flows() {
    let choice = |purpose: &str, options: &[&str], answer: Option<&str>| {
        let mut it = exit_item("E1", purpose, "Which word fits the text best?", answer);
        it.answer_format = FMT_CHOICE.into();
        it.options = options.iter().map(|o| o.to_string()).collect();
        it
    };
    let good = ["umbrella", "stand", "rain"];
    let (names, kept) = exit_verdict(choice("形成性評量", &good, Some("stand")));
    assert!(names.is_empty() && kept, "{names:?}");
    // Repeated options and an answer that is none of them are sent back.
    let (names, kept) = exit_verdict(choice(
        "形成性評量",
        &["stand", "rain", "stand"],
        Some("rain"),
    ));
    assert_eq!(names[0], "items_wellformed");
    assert!(!kept);
    let (names, kept) = exit_verdict(choice("形成性評量", &good, Some("shop")));
    assert_eq!(names[0], "items_wellformed");
    assert!(!kept);
    // A reflection has no sample answer, so there is nothing to match; options still count.
    let (names, kept) = exit_verdict(choice("學生反思", &good, None));
    assert!(names.is_empty() && kept, "{names:?}");
    let (names, _) = exit_verdict(choice("學生反思", &["stand", "stand"], None));
    assert_eq!(names[0], "items_wellformed");
    let (names, _) = exit_verdict(choice("學生反思", &["stand"], None));
    assert_eq!(names[0], "items_wellformed");
}

#[test]
fn an_exit_question_that_states_its_answer_is_sent_back() {
    let mut item = exit_item(
        "E1",
        "形成性評量",
        "Why is this true? The neighbors began to return the umbrellas after a month.",
        Some("the neighbors began to return the umbrellas after a month"),
    );
    item.answer_format = FMT_SHORT.into();
    let (names, kept) = exit_verdict(item);
    assert_eq!(names[0], "answer_not_in_prompt");
    assert!(!kept);
    let mut ok = exit_item(
        "E1",
        "形成性評量",
        "What did the neighbors do?",
        Some("They returned them."),
    );
    ok.answer_format = FMT_SHORT.into();
    let (names, kept) = exit_verdict(ok);
    assert!(names.is_empty() && kept, "{names:?}");
}

#[test]
fn spliced_evidence_is_cut_to_its_verbatim_piece_without_a_repair_call() {
    let p = paragraphs();
    let passage = p.join("\n");
    // Two sentences that are not next to each other (the model's habit), and a "..." splice.
    assert_eq!(
        verbatim_piece(
            "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday. However, something unexpected followed.",
            &passage
        )
        .as_deref(),
        Some("Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.")
    );
    assert_eq!(
        verbatim_piece(
            "In the first month, twelve umbrellas did disappear … something unexpected",
            &passage
        )
        .as_deref(),
        Some("In the first month, twelve umbrellas did disappear")
    );
    assert_eq!(
        verbatim_piece("Her neighbors ... the idea.", &passage),
        None
    );
    assert_eq!(
        verbatim_piece("Nothing like the text at all here.", &passage),
        None
    );

    let mut spliced = item(
        "簡答題",
        "What happened in the first month?",
        "Twelve went.",
    );
    spliced.evidence = Some(
        "In the first month, twelve umbrellas did disappear. ... something unexpected followed."
            .into(),
    );
    let raw = RawTasks {
        blocks: staged(vec![
            block(&[1], "發現資訊", vec![item("簡答題", "Where?", "Outside.")]),
            block(&[2], "分析資訊", vec![spliced]),
            block(
                &[3],
                "創造資訊",
                vec![item("段落寫作", "Write.", "Varies.")],
            ),
        ]),
    };
    let e = evaluate_tasks(&raw, &tasks_ctx(&p, &[]));
    assert!(!e.needs_repair(), "{:?}", failed(&e.results));
    let blocks = e.output.unwrap();
    assert_eq!(
        blocks[1].items[0].evidence.as_deref(),
        Some("In the first month, twelve umbrellas did disappear.")
    );
    assert!(e.repairs.iter().any(|r| r.contains("只留下其中逐字的一段")));
    // If a repair call is made for another reason, the model hears about it too.
    assert!(e.problems.iter().any(|p| p.contains("evidence")));
}

#[test]
fn tasks_report_uncovered_paragraphs_and_trim_to_the_budget() {
    let p = paragraphs();
    let many: Vec<RawItem> = (0..12)
        .map(|i| item("簡答題", &format!("Question {i}?"), "Yes."))
        .collect();
    let raw = RawTasks {
        blocks: vec![
            block(&[2], "發現資訊", many),
            block(&[1], "分析資訊", vec![item("簡答題", "Q?", "A.")]),
        ],
    };
    let mut ctx = tasks_ctx(&p, &[]);
    ctx.item_budget = 4;
    let e = evaluate_tasks(&raw, &ctx);
    let names = failed(&e.results);
    assert!(names.contains(&"all_paragraphs_covered"));
    assert!(names.contains(&"blocks_in_paragraph_order"));
    assert!(names.contains(&"item_count_within_budget"));
    let blocks = e.output.unwrap();
    assert_eq!(blocks[0].paragraph_nos, vec![1]);
    let core: usize = blocks.iter().map(|b| b.items.len()).sum();
    assert_eq!(core, 6, "1.5 times the budget of 4");
    assert_eq!(uncovered_paragraphs(&blocks, 3), vec![3]);
}

#[test]
fn a_count_the_teacher_gave_is_cut_to_exactly_and_a_shortfall_is_sent_back() {
    let p = paragraphs();
    let questions = |n: usize| -> Vec<RawItem> {
        (0..n)
            .map(|i| item("簡答題", &format!("Question {i}?"), "Yes."))
            .collect()
    };
    let three = |a: usize, b: usize, c: usize| RawTasks {
        blocks: staged(vec![
            block(&[1], "發現資訊", questions(a)),
            block(&[2], "分析資訊", questions(b)),
            block(&[3], "整理資訊", questions(c)),
        ]),
    };
    let mut ctx = tasks_ctx(&p, &[]);
    ctx.item_budget = 4;
    ctx.exact_count = true;
    // Too many: cut to exactly 4 (not 1.5 times), each block keeping one; no repair call.
    let e = evaluate_tasks(&three(4, 2, 1), &ctx);
    assert!(
        !failed(&e.results).contains(&"item_count_within_budget"),
        "{:?}",
        e.results
    );
    assert!(e.repairs.iter().any(|r| r.contains("教師指定正好 4 題")));
    let blocks = e.output.unwrap();
    let counts: Vec<usize> = blocks.iter().map(|b| b.items.len()).collect();
    assert_eq!(counts.iter().sum::<usize>(), 4, "{counts:?}");
    assert!(counts.iter().all(|n| *n >= 1));
    // Too few: back to the model once, with the number.
    let e = evaluate_tasks(&three(1, 1, 1), &ctx);
    assert!(failed(&e.results).contains(&"item_count_within_budget"));
    assert!(e.problems.iter().any(|p| p.contains("請補到 4 題")));
    // More blocks than questions: neighbours have to share a block.
    ctx.item_budget = 2;
    let e = evaluate_tasks(&three(1, 1, 1), &ctx);
    assert!(
        failed(&e.results).contains(&"item_count_within_budget"),
        "{:?} {:?}",
        e.results,
        e.problems
    );
    assert!(e.problems.iter().any(|p| p.contains("相鄰段落合併")));
    // Without a count the old allowance stays: 6 of a budget of 4 is fine.
    ctx.item_budget = 4;
    ctx.exact_count = false;
    let e = evaluate_tasks(&three(2, 2, 2), &ctx);
    assert!(!failed(&e.results).contains(&"item_count_within_budget"));
}

#[test]
fn warmup_keeps_only_candidates_and_levels_from_data() {
    let p = paragraphs();
    let candidates = vec![
        Candidate {
            word: "disappear".into(),
            level: Some(2),
            paragraph_no: 3,
            pos: "v.".into(),
            sentence: "In the first month, twelve umbrellas did disappear.".into(),
        },
        Candidate {
            word: "unexpected".into(),
            level: Some(4),
            paragraph_no: 3,
            pos: "adj.".into(),
            sentence: "However, something unexpected followed.".into(),
        },
    ];
    let raw = RawWarmup {
        background_activities: vec![RawBackground {
            title_en: "Before you read".into(),
            instructions_en: "Talk to a partner.".into(),
            prompts_en: vec![crate::worksheet::schemas::RawWarmupPrompt {
                text: "Have you ever lent something to a stranger?".into(),
                bloom: Some("remember".into()),
            }],
            student_tasks: vec!["討論／分享".into(), "合作活動".into()],
            answer_format: "簡答題".into(),
            purpose_zh: "連結個人經驗".into(),
        }],
        key_vocabulary: vec![
            RawKeyWord {
                word: "Disappear".into(),
                paragraph_no: 3,
                context_sentence: "twelve umbrellas did disappear".into(),
                student_friendly_definition_en: "to go away".into(),
                pos: "verb".into(),
                meaning_zh: "消失".into(),
            },
            RawKeyWord {
                word: "unexpected".into(),
                paragraph_no: 1,
                context_sentence: "made up sentence".into(),
                student_friendly_definition_en: "沒想到的".into(),
                pos: String::new(),
                meaning_zh: String::new(),
            },
            RawKeyWord {
                word: "trust".into(),
                paragraph_no: 1,
                context_sentence: "x".into(),
                student_friendly_definition_en: "belief".into(),
                pos: "n.".into(),
                meaning_zh: "belief".into(),
            },
        ],
    };
    let e = evaluate_warmup(
        &raw,
        &WarmupCtx {
            title: "",
            paragraphs: &p,
            candidates: &candidates,
            vocab_count: 6,
        },
    );
    let names = failed(&e.results);
    for expected in [
        "labels_from_spec_sets",
        "vocab_only_from_candidates",
        "english_only",
    ] {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    // A context sentence that is not verbatim is replaced by the one the code found:
    // repaired, not a reason for another call.
    let context = e
        .results
        .iter()
        .find(|r| r.name == "context_sentence_verbatim")
        .unwrap();
    assert!(context.passed && context.detail.is_some());
    let w = e.output.unwrap();
    assert_eq!(
        w.activities[0].student_tasks,
        vec!["討論／分享".to_string()]
    );
    assert_eq!(w.words.len(), 2);
    assert_eq!(
        (w.words[0].word.as_str(), w.words[0].level),
        ("disappear", Some(2))
    );
    assert_eq!(
        w.words[1].context,
        "However, something unexpected followed."
    );
    assert_eq!(w.words[1].definition, "");
    // The model's part of speech is normalised and checked against the list's.
    assert_eq!(
        (w.words[0].pos.as_str(), w.words[0].meaning_zh.as_str()),
        ("v.", "消失")
    );
    assert_eq!(w.words[1].pos, "adj.", "none given: the list's single one");
    assert_eq!(w.words[1].meaning_zh, "");
}
#[test]
fn warmup_reports_a_question_about_something_else() {
    let p = paragraphs();
    let prompt = |text: &str| crate::worksheet::schemas::RawWarmupPrompt {
        text: text.into(),
        bloom: Some("remember".into()),
    };
    let raw = |prompts: Vec<crate::worksheet::schemas::RawWarmupPrompt>| RawWarmup {
        background_activities: vec![RawBackground {
            title_en: "Before you read".into(),
            instructions_en: "Talk to a partner.".into(),
            prompts_en: prompts,
            student_tasks: vec!["討論／分享".into()],
            answer_format: "簡答題".into(),
            purpose_zh: "連結經驗".into(),
        }],
        key_vocabulary: vec![],
    };
    let ctx = WarmupCtx {
        title: "The Umbrella Stand",
        paragraphs: &p,
        candidates: &[],
        vocab_count: 6,
    };
    let on_topic = |e: &Eval<CleanWarmup>| {
        e.results
            .iter()
            .find(|r| r.name == "background_on_topic")
            .unwrap()
            .clone()
    };

    // #574: the bird question under a text about umbrellas is reported, and kept.
    let e = evaluate_warmup(
        &raw(vec![
            prompt("Have you ever borrowed an umbrella from a shop?"),
            prompt("If you see a bird you do not know, where could you look to find its name?"),
        ]),
        &ctx,
    );
    let check = on_topic(&e);
    assert!(!check.passed);
    assert!(check.detail.unwrap_or_default().contains("第 2 題"));
    assert_eq!(e.output.unwrap().activities[0].prompts.len(), 2);

    // A word of the text or the title, or only generic words, is fine.
    let e = evaluate_warmup(
        &raw(vec![
            prompt("What do your neighbors think about new ideas?"),
            prompt("Look at the title. What is a stand?"),
            prompt("Have you ever been in a similar situation? Tell your partner."),
        ]),
        &ctx,
    );
    assert!(on_topic(&e).passed);
}
use crate::worksheet::schemas::{RawBackground, RawKeyWord};

#[test]
fn scaffolds_need_a_procedure_and_must_not_give_the_answer() {
    let targets = vec!["warm_up".to_string(), "B1".to_string(), "B2".to_string()];
    let answers = vec!["because a stranger once shared his umbrella".to_string()];
    let steps = |s: &[&str]| RawProcedure {
        kind: "清楚的分步指示及完成順序".into(),
        steps_en: s.iter().map(|x| x.to_string()).collect(),
        review: Vec::new(),
    };
    let raw = RawScaffolds {
        scaffolds: vec![
            RawScaffoldSet {
                item_frames: Vec::new(),
                item_hints: Vec::new(),
                target: "warm_up".into(),
                // Directions written among the frames (a teacher's 「Sentence frames」 box).
                verbal: vec![RawSupport {
                    kind: "句型框架".into(),
                    content_en: "Circle the key word in the title.\nUse this frame: I think ___ because ___.".into(),
                }],
                instructional: vec![],
                procedural: vec![steps(&["Read.", "Talk."])],
            },
            RawScaffoldSet {
                item_frames: Vec::new(),
                item_hints: Vec::new(),
                target: "B1".into(),
                verbal: vec![
                    RawSupport {
                        kind: "句型框架".into(),
                        content_en: "She started it ___ because ___.".into(),
                    },
                    RawSupport {
                        kind: "作答示例".into(),
                        content_en:
                            "She did it because a stranger once shared his umbrella with her."
                                .into(),
                    },
                    RawSupport {
                        kind: "自創".into(),
                        content_en: "x".into(),
                    },
                ],
                instructional: vec![RawSupport {
                    kind: "圖像組織".into(),
                    content_en: "請畫表格".into(),
                }],
                procedural: vec![],
            },
            RawScaffoldSet {
                item_frames: Vec::new(),
                item_hints: Vec::new(),
                target: "B9".into(),
                verbal: vec![],
                instructional: vec![],
                procedural: vec![steps(&["Go."])],
            },
        ],
    };
    let e = evaluate_scaffolds(
        &raw,
        &ScaffoldsCtx {
            targets: &targets,
            answers: &answers,
            items: &[],
            frames_required: false,
        },
    );
    let names = failed(&e.results);
    // No questions are given here, so there is nothing for the steps to match (#584).
    for expected in SCAFFOLD_CHECKS
        .into_iter()
        .filter(|c| *c != CHECK_STEPS_MATCH && *c != CHECK_STEPS_GROUNDED)
    {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    let sets = e.output.unwrap();
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[1].verbal.len(), 1);
    assert!(sets[1].instructional.is_empty() && sets[1].procedural.is_empty());
    // The direction joined the steps; the frame stays, without its lead.
    assert_eq!(
        sets[0].procedural[0].steps_en,
        ["Read.", "Talk.", "Circle the key word in the title."]
    );
    assert_eq!(sets[0].verbal[0].content_en, "I think ___ because ___.");
}

#[test]
fn chinese_glosses_are_taken_out_of_a_word_bank() {
    assert_eq!(
        without_cjk_glosses("Word Bank: behavior (行為), automatic（自動的）, effort (try)")
            .as_deref(),
        Some("Word Bank: behavior, automatic, effort (try)")
    );
    assert_eq!(without_cjk_glosses("請用這個句型 (frame)"), None);
    assert_eq!(without_cjk_glosses("(行為)"), None);
    assert_eq!(without_cjk_glosses("unclosed (行為"), None);

    let raw = RawScaffolds {
        scaffolds: vec![RawScaffoldSet {
            item_frames: Vec::new(),
            item_hints: Vec::new(),
            target: "B1".into(),
            verbal: vec![RawSupport {
                kind: "字詞表".into(),
                content_en: "Word Bank: habit (習慣), routine (常規)".into(),
            }],
            instructional: vec![],
            procedural: vec![RawProcedure {
                kind: "清楚的分步指示及完成順序".into(),
                steps_en: vec!["Read.".into(), "Write.".into()],
                review: Vec::new(),
            }],
        }],
    };
    let e = evaluate_scaffolds(
        &raw,
        &ScaffoldsCtx {
            targets: &["B1".to_string()],
            answers: &[],
            items: &[],
            frames_required: false,
        },
    );
    assert!(!e.needs_repair(), "{:?}", failed(&e.results));
    assert_eq!(
        e.output.unwrap()[0].verbal[0].content_en,
        "Word Bank: habit, routine"
    );
}

#[test]
fn scaffold_targets_are_matched_however_they_are_spelled() {
    let set = |target: &str| RawScaffoldSet {
        item_frames: Vec::new(),
        item_hints: Vec::new(),
        target: target.into(),
        verbal: vec![],
        instructional: vec![],
        procedural: vec![RawProcedure {
            kind: "清楚的分步指示及完成順序".into(),
            steps_en: vec!["Read.".into(), "Write.".into()],
            review: Vec::new(),
        }],
    };
    assert_eq!(
        canonical_target("Warm-up", &["warm_up".into()]).as_deref(),
        Some("warm_up")
    );
    assert_eq!(
        canonical_target("[b2]", &["B1".into(), "B2".into()]).as_deref(),
        Some("B2")
    );
    assert_eq!(canonical_target("", &["B1".into()]), None);

    // The warm-up failed, so only the blocks were sent; the model still wrote a warm-up
    // set (the prompt describes its target) and spelled the blocks its own way.
    let targets = vec!["B1".to_string(), "B2".to_string()];
    let raw = RawScaffolds {
        scaffolds: vec![set("warmup"), set("b1"), set("[B2]"), set("B2")],
    };
    let e = evaluate_scaffolds(
        &raw,
        &ScaffoldsCtx {
            targets: &targets,
            answers: &[],
            items: &[],
            frames_required: false,
        },
    );
    assert!(!e.needs_repair(), "{:?}", failed(&e.results));
    let sets = e.output.unwrap();
    let names: Vec<&str> = sets.iter().map(|s| s.target.as_str()).collect();
    assert_eq!(names, ["B1", "B2"]);
    let check = e
        .results
        .iter()
        .find(|r| r.name == "targets_match_blocks_and_warmup")
        .unwrap();
    assert!(check.detail.as_deref().unwrap().contains("沒有暖身"));

    // With the warm-up requested, "warm-up" is its set; a made-up target still fails.
    let targets = vec!["warm_up".to_string(), "B1".to_string()];
    let raw = RawScaffolds {
        scaffolds: vec![set("Warm-up"), set("B1"), set("B7")],
    };
    let e = evaluate_scaffolds(
        &raw,
        &ScaffoldsCtx {
            targets: &targets,
            answers: &[],
            items: &[],
            frames_required: false,
        },
    );
    assert_eq!(failed(&e.results), ["targets_match_blocks_and_warmup"]);
    let sets = e.output.unwrap();
    assert_eq!(sets[0].target, "warm_up");
    assert_eq!(sets.len(), 2);
}

#[test]
fn exit_ticket_needs_both_purposes() {
    let ex = |purpose: &str, prompt: &str, sample: Option<&str>| RawExitItem {
        item_id: "x".into(),
        purpose: purpose.into(),
        prompt_en: prompt.into(),
        answer_format: "簡答題".into(),
        options: vec![],
        student_tasks: vec!["學習反思".into()],
        objective_refs: vec!["O1".into(), "O7".into()],
        sample_answer_en: sample.map(str::to_string),
        bloom: Some("understand".into()),
    };
    let objectives = vec!["O1".to_string()];
    let prompts = vec!["Why did they laugh?".to_string()];
    let ctx = ExitCtx {
        objective_ids: &objectives,
        task_prompts: &prompts,
        passage: "",
        objectives: &[],
    };
    let good = RawExit {
        estimated_minutes: 3,
        items: vec![
            ex(
                "形成性評量",
                "Explain the main idea in one sentence.",
                Some("Trust grows when it is given."),
            ),
            ex("學生反思", "What was hard today?", None),
        ],
    };
    let e = evaluate_exit(&good, &ctx);
    assert!(!e.needs_repair(), "{:?}", failed(&e.results));
    let items = e.output.unwrap();
    assert_eq!(items[0].objective_refs, vec!["O1".to_string()]);
    assert_eq!(items[1].item_id, "E2");

    let bad = RawExit {
        estimated_minutes: 3,
        items: vec![
            ex("形成性評量", "why did they laugh?", None),
            ex("形成性評量", "今天學到什麼？", None),
        ],
    };
    let e = evaluate_exit(&bad, &ctx);
    let names = failed(&e.results);
    for expected in [
        "english_only",
        "not_a_repeat_of_main_task",
        "item_count_2_4",
        "has_formative_item",
        "has_reflection_or_question_item",
    ] {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    assert!(e.output.is_none());
}

#[test]
fn exit_ticket_checks_every_objective() {
    let ex = |purpose: &str, prompt: &str, refs: &[&str]| RawExitItem {
        item_id: "x".into(),
        purpose: purpose.into(),
        prompt_en: prompt.into(),
        answer_format: "簡答題".into(),
        options: vec![],
        student_tasks: vec![],
        objective_refs: refs.iter().map(|r| r.to_string()).collect(),
        sample_answer_en: (purpose == "形成性評量").then(|| "A sample.".to_string()),
        bloom: Some("understand".into()),
    };
    let objectives = vec!["O1".to_string(), "O2".to_string(), "O3".to_string()];
    let ctx = ExitCtx {
        objective_ids: &objectives,
        task_prompts: &[],
        passage: "",
        objectives: &[],
    };
    let raw = RawExit {
        estimated_minutes: 3,
        items: vec![
            ex("形成性評量", "Explain the main idea.", &["O1"]),
            ex("學生反思", "Which signal word helped you most?", &["O3"]),
        ],
    };
    let e = evaluate_exit(&raw, &ctx);
    assert_eq!(failed(&e.results), ["covers_every_objective"]);
    assert!(e.problems[0].contains("O2"), "{:?}", e.problems);
    // Still usable: after the repair call the teacher gets it, with a notice.
    let items = e.output.unwrap();
    assert_eq!(uncovered_objectives(&items, &objectives), ["O2"]);

    // One item may check two objectives.
    let raw = RawExit {
        estimated_minutes: 3,
        items: vec![
            ex(
                "形成性評量",
                "Explain the main idea with because.",
                &["O1", "O2"],
            ),
            ex("學生反思", "Which signal word helped you most?", &["O3"]),
        ],
    };
    assert!(!evaluate_exit(&raw, &ctx).needs_repair());
    // Without objectives there is nothing to cover.
    let none = ExitCtx {
        objective_ids: &[],
        task_prompts: &[],
        passage: "",
        objectives: &[],
    };
    assert!(!evaluate_exit(&raw, &none).needs_repair());
}

fn bloom_item(
    format: &str,
    prompt: &str,
    options: &[&str],
    answer: &str,
    evidence: &str,
) -> crate::worksheet::bloom::RawBloomItem {
    crate::worksheet::bloom::RawBloomItem {
        answer_format: format.into(),
        prompt: prompt.into(),
        options: options.iter().map(|o| o.to_string()).collect(),
        answer: answer.into(),
        evidence: evidence.into(),
        paragraph_ids: vec!["P2".into(), "P9".into()],
        hint: "Look at paragraph 2.".into(),
        organizer: None,
        table: None,
    }
}

#[test]
fn remember_questions_must_quote_the_text() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = |bloom, count| BloomCtx {
        bloom,
        formats: bloom_formats(bloom),
        passage: &passage,
        paragraph_codes: &codes,
        count,
        objectives: &[],
    };
    fn bloom_formats(b: Bloom) -> &'static [&'static str] {
        b.formats()
    }
    // Prompt version 1: one sentence of instructions, no steps (not a failure).
    let raw = RawBloomLevel {
        instructions: "Answer the questions.".into(),
        steps: vec![],
        example: String::new(),
        items: vec![
            // verbatim
            bloom_item(
                FMT_SHORT,
                "Where did Mrs. Lin put the stand?",
                &[],
                "Outside her shop.",
                P1,
            ),
            // not in the text at all: fails, repair
            bloom_item(
                FMT_SHORT,
                "What day was it?",
                &[],
                "Monday.",
                "It was a sunny Tuesday in the city.",
            ),
            // a spliced quote with a verbatim piece: cut down, no repair needed for it
            bloom_item(
                FMT_SHORT,
                "What happened?",
                &[],
                "Umbrellas disappeared.",
                "In the first month, twelve umbrellas did disappear ... and so on",
            ),
            // a format the level may not use
            bloom_item(FMT_PARAGRAPH, "Write about it.", &[], "Answers vary.", P1),
            // a fill-in item without a blank, its answer nowhere in it: a 簡答題
            bloom_item(
                FMT_BLANK,
                "Mrs. Lin put an umbrella stand",
                &[],
                "outside",
                P1,
            ),
        ],
    };
    let e = evaluate_bloom_level(&raw, &ctx(Bloom::Remember, 8));
    assert!(e.needs_repair());
    let failed: Vec<&str> = e
        .results
        .iter()
        .filter(|r| !r.passed)
        .map(|r| r.name)
        .collect();
    assert_eq!(
        failed,
        [
            "labels_from_spec_sets",
            "items_wellformed",
            "evidence_verbatim"
        ]
    );
    let out = e.output.unwrap();
    assert_eq!(out.items.len(), 3);
    assert_eq!(out.items[0].item.evidence.as_deref(), Some(P1));
    assert_eq!(
        out.items[1].item.evidence.as_deref(),
        Some("In the first month, twelve umbrellas did disappear")
    );
    assert_eq!(out.items[2].item.answer_format, FMT_SHORT);
    assert!(e.repairs.iter().any(|r| r.contains("改成簡答題")));
    assert_eq!(out.items[0].paragraph_nos, [2], "unknown codes are dropped");
    assert_eq!(out.items[0].hint, "Look at paragraph 2.");

    // Analyze needs no evidence: one that is not verbatim is cleared without a repair.
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Read the question and think about why the writer says it.".into(),
            "Write your answer in one or two sentences.".into(),
        ],
        example: String::new(),
        items: vec![
            bloom_item(
                FMT_SHORT,
                "Why does the writer mention the first month?",
                &[],
                "To show the change.",
                "made up words that are not there",
            ),
            bloom_item(
                FMT_CHOICE,
                "What is the purpose of paragraph 3?",
                &["To warn", "To surprise", "To list", "To end"],
                "B",
                "",
            ),
            bloom_item(FMT_SHORT, "Third question?", &[], "x", ""),
        ],
    };
    let e = evaluate_bloom_level(&raw, &ctx(Bloom::Analyze, 2));
    assert!(!e.needs_repair(), "{:?}", e.results);
    let out = e.output.unwrap();
    assert_eq!(out.items.len(), 2, "cut to the count");
    assert_eq!(out.items[0].item.evidence, None);
    assert_eq!(
        out.items[1].item.answer, "To surprise",
        "a letter names its option"
    );
    assert!(e.repairs.iter().any(|r| r.contains("只留前面幾題")));

    // Nothing usable: no output.
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![],
        example: String::new(),
        items: vec![bloom_item("探究", "x", &[], "y", "")],
    };
    assert!(evaluate_bloom_level(&raw, &ctx(Bloom::Create, 1))
        .output
        .is_none());
}

// ------------------------------------------------------------ 差異化學習單

fn version(kind: &str, model: &str, support: &[&str], bank: &[&str], answer: &str) -> RawVersion {
    RawVersion {
        support_kind: kind.into(),
        model_sentence: model.into(),
        support: support.iter().map(|s| s.to_string()).collect(),
        word_bank: bank.iter().map(|s| s.to_string()).collect(),
        answer: answer.into(),
        scoring_zh: "內容正確即給分".into(),
    }
}

/// A well-formed 差異化學習單 question: a frame for 基礎版, a starter for 一般版, nothing for
/// 進階版.
fn tiered_item(prompt: &str) -> crate::worksheet::tiered::RawTieredItem {
    crate::worksheet::tiered::RawTieredItem {
        answer_format: FMT_SHORT.into(),
        prompt: prompt.into(),
        evidence: P2.into(),
        paragraph_ids: vec!["P2".into()],
        organizer: None,
        table: None,
        advanced: version(
            "none",
            "",
            &[],
            &[],
            "They were sure that every umbrella would be gone within a week.",
        ),
        standard: version(
            "sentence_starter",
            "",
            &["The neighbors thought that …"],
            &[],
            "They thought every umbrella would be gone.",
        ),
        basic: version(
            "sentence_frame",
            "The neighbors thought the umbrellas would be gone.",
            &["The neighbors thought the ___ would be ___."],
            &["umbrellas", "gone"],
            "umbrellas, gone",
        ),
    }
}

fn tiered_raw(items: Vec<crate::worksheet::tiered::RawTieredItem>) -> RawTieredLevel {
    RawTieredLevel {
        items,
        steps: vec![
            "Read the question first.".into(),
            "Underline the words in the text that help you.".into(),
            "Write your answer with the help under the question.".into(),
        ],
        example: "Q: Who is the story about? A: It is about a shop owner.".into(),
        linking_words: RawLinkingWords {
            function: "giving reasons".into(),
            basic: vec!["because".into(), "so".into()],
            standard_more: vec!["since".into(), "because".into()],
            advanced_more: vec!["consequently".into()],
        },
    }
}

fn tiered_ctx<'a>(passage: &'a str, codes: &'a [String], count: usize) -> BloomCtx<'a> {
    BloomCtx {
        bloom: Bloom::Understand,
        formats: &[FMT_SHORT],
        passage,
        paragraph_codes: codes,
        count,
        objectives: &[],
    }
}

#[test]
fn a_garbled_language_function_is_left_out() {
    let room = crate::worksheet::tiered::FUNCTION_CHARS;
    for (raw, want) in [
        ("giving reasons", "giving reasons"),
        (
            "contrasting interpretations and giving reasons",
            "contrasting interpretations and giving reasons",
        ),
        (
            "comparing ideas, giving examples",
            "comparing ideas, giving examples",
        ),
        ("給理由", ""),
        ("", ""),
    ] {
        assert_eq!(english_function(raw, room), want, "{raw}");
    }
    // What the model wrote with room for 40: a Chinese word, a word cut short.
    for raw in [
        "contrasting interpretations and giving理由",
        "contrasting interpretations and givingre",
    ] {
        assert_eq!(english_function(raw, 40), "", "{raw}");
    }
    let mut raw = tiered_raw(vec![tiered_item(
        "What did the neighbors think would happen?",
    )]);
    raw.linking_words.function = "contrasting interpretations and giving理由".into();
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let e = evaluate_tiered_level(&raw, &tiered_ctx(&passage, &codes, 1));
    let linking = e.output.unwrap().linking.unwrap();
    assert_eq!(
        linking.function, "",
        "the words stay, the garbled function goes"
    );
    assert_eq!(linking.basic, ["because", "so"]);
}

#[test]
fn a_differentiated_question_is_written_once_with_three_versions() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let e = evaluate_tiered_level(
        &tiered_raw(vec![tiered_item(
            "What did the neighbors think would happen?",
        )]),
        &tiered_ctx(&passage, &codes, 1),
    );
    assert!(!e.needs_repair(), "{:?}", e.problems);
    let out = e.output.unwrap();
    let q = &out.items[0];
    assert_eq!(q.item.prompt, "What did the neighbors think would happen?");
    let levels: Vec<Level> = q.tiers.iter().map(|t| t.level).collect();
    assert_eq!(levels, Level::ALL, "one part per version, in level order");
    use crate::worksheet::SupportKind::*;
    let kinds: Vec<_> = q.tiers.iter().map(|t| t.support_kind).collect();
    assert_eq!(kinds, [SentenceFrame, SentenceStarter, None]);
    // T6: per-version answers; the shared answer is 進階版's full one.
    assert_eq!(
        q.tiers[0].answer, "umbrellas, gone",
        "基礎版 accepts a phrase"
    );
    assert_eq!(q.item.answer, q.tiers[2].answer);
    assert!(q.tiers.iter().all(|t| !t.scoring.is_empty()));
    // R5 steps, the example, and the linking words, cumulative per version (T5).
    assert_eq!(out.steps.len(), 3);
    assert!(!out.example.is_empty());
    let l = out.linking.unwrap();
    assert_eq!(l.basic, ["because", "so"]);
    assert_eq!(l.standard, ["because", "so", "since"], "repeats stay lower");
    assert_eq!(l.advanced, ["because", "so", "since", "consequently"]);
}

#[test]
fn support_must_go_down_and_never_point_to_the_answer() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = tiered_ctx(&passage, &codes, 5);
    // 1. As much support in 一般版 as in 基礎版: dropped, repair.
    let mut flat = tiered_item("Question one?");
    flat.standard = flat.basic.clone();
    // 2. A form 進階版 may not use: dropped.
    let mut rich = tiered_item("Question two?");
    rich.advanced = rich.basic.clone();
    // 3. A hint that gives the answer's location: the line goes, the question stays.
    let mut located = tiered_item("Question three?");
    located.basic.support.push("Look at paragraph 2.".into());
    // 4. A frame without its model sentence: dropped.
    let mut no_model = tiered_item("Question four?");
    no_model.basic.model_sentence = String::new();
    // 5. 一般版 answer that is not a sentence: kept, but a repair is asked for.
    let mut phrase = tiered_item("Question five?");
    phrase.standard.answer = "gone".into();
    let e = evaluate_tiered_level(
        &tiered_raw(vec![flat, rich, located, no_model, phrase]),
        &ctx,
    );
    assert!(e.needs_repair());
    let failed: Vec<&str> = e
        .results
        .iter()
        .filter(|r| !r.passed)
        .map(|r| r.name)
        .collect();
    assert_eq!(
        failed,
        [
            "support_forms_by_version",
            "support_wellformed",
            "no_answer_location",
            "answers_per_version"
        ]
    );
    let out = e.output.unwrap();
    let prompts: Vec<&str> = out.items.iter().map(|i| i.item.prompt.as_str()).collect();
    assert_eq!(prompts, ["Question three?", "Question five?"]);
    let kept = &out.items[0].tiers[0];
    assert_eq!(
        kept.support,
        ["The neighbors thought the ___ would be ___."]
    );
    assert!(out
        .items
        .iter()
        .flat_map(|i| &i.tiers)
        .flat_map(|t| &t.support)
        .all(|l| !crate::worksheet::tiered::points_to_answer_location(l)));
}

#[test]
fn a_frame_is_cut_from_its_model_sentence() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = tiered_ctx(&passage, &codes, 2);
    // A word bank word that is not in the model sentence goes (T4).
    let mut extra = tiered_item("Question one?");
    extra.basic.word_bank.push("laughed".into());
    // No blanks in the frame: dropped.
    let mut no_blank = tiered_item("Question two?");
    no_blank.basic.support = vec!["The neighbors thought the umbrellas would be gone.".into()];
    let e = evaluate_tiered_level(&tiered_raw(vec![extra, no_blank]), &ctx);
    let out = e.output.unwrap();
    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].tiers[0].word_bank, ["umbrellas", "gone"]);
    assert!(e.repairs.iter().any(|r| r.contains("只留範句裡的字詞")));
    // A starter that carries a word bank loses it; `none` keeps nothing.
    let mut item = tiered_item("Question three?");
    item.standard.word_bank = vec!["gone".into()];
    item.advanced.support = vec!["Think about it.".into()];
    let e = evaluate_tiered_level(&tiered_raw(vec![item]), &ctx);
    let out = e.output.unwrap();
    assert!(out.items[0].tiers[1].word_bank.is_empty());
    assert!(out.items[0].tiers[2].support.is_empty());
}

#[test]
fn steps_are_required_and_must_not_give_answers_away() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = tiered_ctx(&passage, &codes, 1);
    let mut raw = tiered_raw(vec![tiered_item("What did they think?")]);
    raw.steps = vec!["Read the question.".into()];
    raw.example = "Example: They thought every umbrella would be gone.".into();
    let e = evaluate_tiered_level(&raw, &ctx);
    assert!(e.needs_repair());
    let out = e.output.unwrap();
    assert!(
        out.steps.is_empty(),
        "one step is not enough: the program writes them"
    );
    assert_eq!(out.example, "", "an example that gives an answer goes");
}

#[test]
fn the_judge_must_judge_every_question_once() {
    use crate::worksheet::bloom::RawJudgement;
    let ids: Vec<String> = ["Q1", "Q2", "Q3"].iter().map(|s| s.to_string()).collect();
    let j = |id: &str, bloom: &str| RawJudgement {
        id: id.into(),
        bloom: bloom.into(),
        reason: "理由".into(),
    };
    let all = RawBloomCheck {
        items: vec![
            j("Q2", "analyze"),
            j("Q1", "remember"),
            j("Q3", "create"),
            j("Q3", "apply"),
        ],
    };
    let e = evaluate_bloom_check(&all, &ids);
    assert!(!e.needs_repair());
    let out = e.output.unwrap();
    assert_eq!(
        out.iter().map(|x| (x.index, x.bloom)).collect::<Vec<_>>(),
        [
            (0, Bloom::Remember),
            (1, Bloom::Analyze),
            (2, Bloom::Create)
        ]
    );
    let partial = RawBloomCheck {
        items: vec![j("Q1", "remember"), j("Q7", "apply"), j("Q2", "thinking")],
    };
    let e = evaluate_bloom_check(&partial, &ids);
    assert!(e.needs_repair());
    assert_eq!(e.output.unwrap().len(), 1);
    assert!(e.problems.iter().any(|p| p.contains("Q2、Q3")));
    assert!(evaluate_bloom_check(&RawBloomCheck { items: vec![] }, &ids)
        .output
        .is_none());
}

// ------------------------------------------------------------ support boxes, greetings, 是非題

/// The sharing frame of the teacher's report.
const SHARING: &str = "Hi! In Paragraph 1, the author describes _____. After reading it carefully, I identified _____ as one of the main characteristics of informative writing.";

#[test]
fn a_greeting_frame_is_found_alone_or_wrapped_in_a_task() {
    let passage = "Bees carry pollen from flower to flower. Hi Tom, I will be ______ late.";
    assert_eq!(greeting_frame(SHARING, passage).as_deref(), Some(SHARING));
    for wrapped in [
        format!("Write a short analysis paragraph using the frame: {SHARING}"),
        format!("Complete the analysis paragraph: {SHARING}"),
        format!("Complete the analysis paragraph：\n“{SHARING}”"),
    ] {
        assert_eq!(
            greeting_frame(&wrapped, passage).as_deref(),
            Some(SHARING),
            "{wrapped}"
        );
    }
    assert!(greeting_frame("Hello, my name is ______.", passage).is_some());
    for not_one in [
        // No blank.
        "Hi! In Paragraph 1, the author describes bees.",
        // A question that happens to start with "Hi…".
        "History tells us ______ about bees.",
        // A cloze of a letter in the material.
        "Hi Tom, I will be ______ late.",
        "What does the author describe in Paragraph 1? ______",
    ] {
        assert!(greeting_frame(not_one, passage).is_none(), "{not_one}");
    }
}

#[test]
fn directions_and_frames_are_told_apart() {
    // The box printed under 「Sentence frames」 in the teacher's report.
    let written: Vec<String> = [
        "Identify the common idea about bees in the first sentence.",
        "Look for the sentence that introduces the paragraph's main point.",
        "Use a detail about pollen, seeds, or fruit as evidence.",
        "Use this frame: The author describes _____ to show _____.",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let (frames, directions) = split_frames(&written);
    assert_eq!(frames, ["The author describes _____ to show _____."]);
    assert_eq!(directions, written[..3]);
    // Sentences of one line; a greeting stays with its frame; a starter without a blank stays.
    let (frames, directions) = split_frames(&[
        "1. Underline the topic sentence. The topic sentence is ______ because ______.".into(),
        SHARING.into(),
        "- I agree with the author.".into(),
    ]);
    assert_eq!(
        frames,
        [
            "The topic sentence is ______ because ______.",
            SHARING,
            "I agree with the author."
        ]
    );
    assert_eq!(directions, ["Underline the topic sentence."]);
    // A box of directions with a frame in it.
    let (steps, frames) = split_directions(&[
        "Step 1: Read the paragraph.".into(),
        "Use the frame: The author describes ______.".into(),
    ]);
    assert_eq!(steps, ["Read the paragraph."]);
    assert_eq!(frames, ["The author describes ______."]);
    assert!(direction_line("Circle two details."));
    assert!(!direction_line("Circle the ______."));
    assert!(!direction_line("Why is it the topic sentence?"));
    assert!(!direction_line("The author describes bees."));
}

#[test]
fn a_true_false_item_is_a_statement_to_judge() {
    let opinion = "Do you think this sentence serves as a topic sentence?";
    assert!(true_false_question(opinion));
    assert!(true_false_question(
        "Is the second sentence the topic sentence?"
    ));
    assert!(true_false_question(
        "In your opinion, the ending is the best part."
    ));
    assert!(!true_false_question(
        "The second sentence of Paragraph 1 is the topic sentence."
    ));
    assert_eq!(
        true_false_fix(opinion),
        TrueFalseFix::Statement("This sentence serves as a topic sentence.".into())
    );
    assert_eq!(
        true_false_fix("Is it true that bees carry pollen?"),
        TrueFalseFix::Statement("Bees carry pollen.".into())
    );
    assert_eq!(
        true_false_fix("Do you agree with the author?"),
        TrueFalseFix::YesNo(format!("Do you agree with the author? {YES_NO_REASON}"))
    );

    // A template block (and every path that shares `item_checks`).
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 1".into(),
        instructions: "Answer.".into(),
        scaffold: String::new(),
        supports: Vec::new(),
        items: vec![
            out_item(FMT_TRUE_FALSE, opinion, &["True", "False"], "True"),
            out_item(
                FMT_TRUE_FALSE,
                "Is the second sentence the topic sentence?",
                &["True", "False"],
                "False",
            ),
        ],
    };
    let ctx = SectionCtx {
        passage: "",
        item_count: 3,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let e = evaluate_section(&raw, &ctx);
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    assert!(e.problems[0].contains("直述句"), "{:?}", e.problems);
    let items = e.output.unwrap().items;
    assert_eq!(
        (items[0].answer_format.as_str(), items[0].prompt.as_str()),
        (FMT_TRUE_FALSE, "This sentence serves as a topic sentence.")
    );
    assert_eq!(items[0].answer, "True");
    assert_eq!(items[1].answer_format, FMT_SHORT);
    assert!(items[1].prompt.ends_with(YES_NO_REASON));
    assert!(items[1].options.is_empty());
    assert_eq!(items[1].answer, "No.");

    // The main tasks.
    let p = paragraphs();
    let mut tf = item(FMT_TRUE_FALSE, opinion, "True");
    tf.options = vec!["True".into(), "False".into()];
    let raw = RawTasks {
        blocks: staged(vec![
            block(&[1], "發現資訊", vec![tf]),
            block(
                &[2],
                "分析資訊",
                vec![item("簡答題", "Why did they laugh?", "They were sure.")],
            ),
            block(
                &[3],
                "整理資訊",
                vec![item("簡答題", "What happened?", "Twelve disappeared.")],
            ),
        ]),
    };
    let e = evaluate_tasks(&raw, &tasks_ctx(&p, &[]));
    assert_eq!(failed(&e.results), ["items_wellformed"]);
    let blocks = e.output.unwrap();
    assert_eq!(
        blocks[0].items[0].prompt_en,
        "This sentence serves as a topic sentence."
    );
}

fn box_of(heading: &str, role: SupportRole) -> WsTemplateSupport {
    WsTemplateSupport {
        heading: heading.into(),
        role,
        pattern: String::new(),
    }
}

fn written(heading: &str, lines: &[&str]) -> crate::worksheet::schemas::RawSupportOut {
    crate::worksheet::schemas::RawSupportOut {
        heading: heading.into(),
        lines: lines.iter().map(|l| l.to_string()).collect(),
    }
}

fn printed(out: &TemplateSection) -> Vec<(Option<&str>, Vec<&str>)> {
    out.supports
        .iter()
        .map(|s| {
            (
                s.heading.as_deref(),
                s.lines.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

/// The shapes of the teacher's report: an opinion as a 是非題, the sharing frame numbered
/// twice (once wrapped in a writing task), and the directions printed as sentence frames.
fn reported_items() -> Vec<crate::worksheet::schemas::RawOutItem> {
    vec![
        out_item(
            FMT_TRUE_FALSE,
            "Do you think this sentence serves as a topic sentence?",
            &["True", "False"],
            "True",
        ),
        out_item(
            FMT_SHORT,
            "What do bees carry from flower to flower?",
            &[],
            "Pollen.",
        ),
        out_item(
            FMT_PARAGRAPH,
            &format!("Write a short analysis paragraph using the frame: {SHARING}"),
            &[],
            "Answers will vary.",
        ),
        out_item(FMT_SHORT, SHARING, &[], "Answers will vary."),
    ]
}

const REPORTED_BOX: [&str; 4] = [
    "Identify the common idea about bees in the first sentence.",
    "Look for the sentence that introduces the paragraph's main point.",
    "Use a detail about pollen, seeds, or fruit as evidence.",
    "Use this frame: The author describes _____ to show _____.",
];

#[test]
fn a_template_block_prints_each_box_of_the_sample_apart() {
    let boxes = [
        box_of("Directions", SupportRole::Directions),
        box_of("Sentence Frames", SupportRole::SentenceFrame),
        box_of("Sentence Frame for Sharing", SupportRole::SharingFrame),
    ];
    let sup = SupportsCtx {
        supports: &boxes,
        legacy: (ScaffoldType::Verbal, KIND_GUIDING_FOR_TESTS),
    };
    let ctx = SectionCtx {
        passage: "Bees carry pollen from flower to flower.",
        item_count: 3,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    // Written well: each box under its heading, in the sample's order (matched by heading).
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 1".into(),
        instructions: "Read paragraph 1.".into(),
        scaffold: String::new(),
        supports: vec![
            written(
                "Sentence Frames",
                &["The author describes _____ to show _____."],
            ),
            written("Directions", &["Underline the topic sentence."]),
            written("Sentence Frame for Sharing", &[SHARING]),
        ],
        items: vec![out_item(
            FMT_SHORT,
            "What do bees carry from flower to flower?",
            &[],
            "Pollen.",
        )],
    };
    let e = evaluate_template_section(&raw, &ctx, &sup);
    assert!(!e.needs_repair(), "{:?}", e.problems);
    let out = e.output.unwrap();
    assert_eq!(
        printed(&out),
        [
            (Some("Directions"), vec!["Underline the topic sentence."]),
            (
                Some("Sentence Frames"),
                vec!["The author describes _____ to show _____."]
            ),
            (Some("Sentence Frame for Sharing"), vec![SHARING]),
        ]
    );
    assert_eq!(out.supports[0].kind_type, ScaffoldType::Procedural);
    assert_eq!(out.supports[2].kind, KIND_FRAMES);

    // The reported shapes: the directions leave the frames for the Directions box, the
    // sharing frame leaves the numbering for its box, the opinion becomes a statement.
    let bad = crate::worksheet::schemas::RawSectionOut {
        supports: vec![
            written("Directions", &[]),
            written("Sentence Frames", &REPORTED_BOX),
            written("Sentence Frame for Sharing", &[]),
        ],
        items: reported_items(),
        ..raw.clone()
    };
    let e = evaluate_template_section(&bad, &ctx, &sup);
    let names = failed(&e.results);
    assert_eq!(names, ["items_wellformed", "supports_wellformed"]);
    assert!(e
        .problems
        .iter()
        .any(|p| p.contains("口頭分享用的句型框架")));
    assert!(e.problems.iter().any(|p| p.contains("卻寫了作答步驟")));
    let out = e.output.unwrap();
    assert_eq!(
        printed(&out),
        [
            (Some("Directions"), REPORTED_BOX[..3].to_vec()),
            (
                Some("Sentence Frames"),
                vec!["The author describes _____ to show _____."]
            ),
            (Some("Sentence Frame for Sharing"), vec![SHARING]),
        ]
    );
    let prompts: Vec<&str> = out
        .section
        .items
        .iter()
        .map(|i| i.prompt.as_str())
        .collect();
    assert_eq!(
        prompts,
        [
            "This sentence serves as a topic sentence.",
            "What do bees carry from flower to flower?"
        ]
    );
    assert!(out
        .section
        .items
        .iter()
        .all(|i| greeting_frame(&i.prompt, "").is_none()));

    // A box the output left empty is reported and not printed.
    let empty = crate::worksheet::schemas::RawSectionOut {
        supports: vec![
            written("Directions", &["Underline the topic sentence."]),
            written("Sentence Frames", &[]),
            written("Sentence Frame for Sharing", &[SHARING]),
        ],
        ..raw
    };
    let e = evaluate_template_section(&empty, &ctx, &sup);
    assert_eq!(failed(&e.results), ["supports_wellformed"]);
    assert_eq!(e.output.unwrap().supports.len(), 2);
}

const KIND_GUIDING_FOR_TESTS: &str = "引導問題";

#[test]
fn a_template_read_before_supports_gets_the_same_boxes() {
    // The teacher's template as it was stored: 句型框架 first, no boxes, the sharing frame
    // among the questions.
    let sup = SupportsCtx {
        supports: &[],
        legacy: (ScaffoldType::Verbal, KIND_FRAMES),
    };
    let ctx = SectionCtx {
        passage: "Bees carry pollen from flower to flower.",
        item_count: 4,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let raw = crate::worksheet::schemas::RawSectionOut {
        title: "Paragraph 1".into(),
        instructions: "Read paragraph 1.".into(),
        scaffold: REPORTED_BOX.join("\n"),
        supports: Vec::new(),
        items: reported_items(),
    };
    let e = evaluate_template_section(&raw, &ctx, &sup);
    assert_eq!(
        failed(&e.results),
        ["items_wellformed", "supports_wellformed"]
    );
    let out = e.output.unwrap();
    assert_eq!(
        printed(&out),
        [
            (Some("Directions"), REPORTED_BOX[..3].to_vec()),
            (None, vec!["The author describes _____ to show _____."]),
            (Some("Sentence Frame for Sharing"), vec![SHARING]),
        ]
    );
    assert_eq!(out.section.items.len(), 2);
    // A plain frame in the student's voice is lifted as #71 does it: right after an open
    // question its number goes.
    let raw = crate::worksheet::schemas::RawSectionOut {
        scaffold: "The author says ______.".into(),
        items: vec![
            out_item(FMT_SHORT, "Why do bees matter?", &[], "They carry pollen."),
            out_item(
                FMT_SHORT,
                "I think ______ because ______.",
                &[],
                "Answers vary.",
            ),
        ],
        ..raw
    };
    let e = evaluate_template_section(&raw, &ctx, &sup);
    let out = e.output.unwrap();
    assert_eq!(out.section.items.len(), 1);
    // A first kind that is not 句型框架 (a real-model run on main): the sharing frame written
    // in its box goes to its own box, without a repair call (the scaffold had no other place).
    let words = SupportsCtx {
        supports: &[],
        legacy: (ScaffoldType::Verbal, "透過上下文解釋詞義"),
    };
    let raw_words = crate::worksheet::schemas::RawSectionOut {
        scaffold: "Step 1: Look for the sentence that tells the main idea.\nSentence Frame: Hi! In Paragraph 1, the author describes ______.".into(),
        items: vec![out_item(FMT_SHORT, "Why do bees matter?", &[], "They carry pollen.")],
        ..raw.clone()
    };
    let e = evaluate_template_section(&raw_words, &ctx, &words);
    assert!(!e.needs_repair(), "{:?}", e.problems);
    assert_eq!(
        printed(&e.output.unwrap()),
        [
            (
                None,
                vec!["Step 1: Look for the sentence that tells the main idea."]
            ),
            (
                Some("Sentence Frame for Sharing"),
                vec!["Hi! In Paragraph 1, the author describes ______."]
            ),
        ]
    );
    assert_eq!(
        printed(&out),
        [(
            None,
            vec!["The author says ______.", "I think ______ because ______."]
        )]
    );
}

// ------------------------------------------------------------ steps name the formats the block has (#534)

#[test]
fn a_step_names_a_format_only_by_words_that_mean_it() {
    // issue #534: formats_named names the answer formats a step mentions, by paraphrase, in FORMAT_WORDS order.
    let cases: Vec<(&str, Vec<&str>)> = vec![
        (
            "For the short answer, circle \"At first\" in paragraph 2.",
            vec![FMT_SHORT],
        ),
        (
            "Use your own words to write the short-answer question.",
            vec![FMT_SHORT],
        ),
        (
            "Read each multiple-choice question and choose the best answer.",
            vec![FMT_CHOICE],
        ),
        ("Circle the correct letter.", vec![FMT_CHOICE]),
        (
            "Decide TRUE OR FALSE for each sentence.",
            vec![FMT_TRUE_FALSE],
        ),
        (
            "Complete the table with words from the text.",
            vec![crate::worksheet::FMT_TABLE],
        ),
        (
            "Fill in the graphic organiser.",
            vec![crate::worksheet::FMT_ORGANIZER],
        ),
        (
            "Write one paragraph about your choice.",
            vec![FMT_PARAGRAPH],
        ),
        (
            "Write a short answer, then write a paragraph.",
            vec![FMT_SHORT, FMT_PARAGRAPH],
        ),
        ("Circle the words that show time.", vec![]),
        ("Fill in the blank in the sentence frame.", vec![]),
        ("Match each word with its meaning in the text.", vec![]),
        ("Read paragraph 2 again.", vec![]),
        ("Answer in short sentences.", vec![]),
        ("Underline the answer in the text.", vec![]),
    ];
    for (step, expected) in cases {
        assert_eq!(bloom::formats_named(step), expected, "step: {step}");
    }
}

#[test]
fn steps_that_name_a_format_the_block_lacks_are_sent_back() {
    // issue #534: a step naming an answer format none of the kept questions has is dropped and reported as a failed check.
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let formats = Bloom::Analyze.formats();
    let ctx = BloomCtx {
        bloom: Bloom::Analyze,
        formats,
        passage: &passage,
        paragraph_codes: &codes,
        count: 2,
        objectives: &[],
    };
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Read the question and look back at the text.".into(),
            "For the short answer, circle the clue words first.".into(),
            "Then use your own words to write the short answer.".into(),
            "Check your answer once more.".into(),
        ],
        example: String::new(),
        items: vec![
            bloom_item(
                FMT_CHOICE,
                "What is the purpose of paragraph 3?",
                &["To warn", "To surprise", "To list", "To end"],
                "B",
                "",
            ),
            bloom_item(
                FMT_CHOICE,
                "Why did the neighbors laugh?",
                &[
                    "They liked the rain",
                    "They thought the idea would fail",
                    "They owned a shop",
                    "They lost an umbrella",
                ],
                "They thought the idea would fail",
                "",
            ),
        ],
    };

    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(e.needs_repair(), "{:?}", e.results);
    assert!(
        e.results
            .iter()
            .any(|r| r.name == "steps_written" && !r.passed),
        "{:?}",
        e.results
    );
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert_eq!(
        steps,
        vec![
            "Read the question and look back at the text.".to_string(),
            "Check your answer once more.".to_string(),
        ],
        "{steps:?}"
    );
    assert!(
        e.repairs
            .iter()
            .any(|n| n.contains("拿掉這一步") && n.contains("簡答題") && n.contains("選擇題")),
        "{:?}",
        e.repairs
    );

    let mut raw = raw;
    raw.steps = vec![
        "For the short answer, circle the clue words first.".into(),
        "Then use your own words to write the short answer.".into(),
        "Check your answer once more.".into(),
    ];
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(e.needs_repair(), "{:?}", e.results);
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert!(steps.is_empty(), "{steps:?}");
}

#[test]
fn steps_that_match_the_formats_pass() {
    // issue #534: steps that only name formats the kept questions actually have pass with no repair.
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let formats = Bloom::Analyze.formats();
    let ctx = BloomCtx {
        bloom: Bloom::Analyze,
        formats,
        passage: &passage,
        paragraph_codes: &codes,
        count: 2,
        objectives: &[],
    };
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Choose the best answer for the first question.".into(),
            "Write a short answer for the second question.".into(),
            "Check both answers.".into(),
        ],
        example: String::new(),
        items: vec![
            bloom_item(
                FMT_SHORT,
                "Why does the writer mention the first month?",
                &[],
                "To show the change.",
                "",
            ),
            bloom_item(
                FMT_CHOICE,
                "What is the purpose of paragraph 3?",
                &["To warn", "To surprise", "To list", "To end"],
                "B",
                "",
            ),
        ],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(!e.needs_repair(), "{:?}", e.results);
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert_eq!(steps.len(), 3, "{steps:?}");

    let mut raw = tiered_raw(vec![tiered_item("What did the neighbors think?")]);
    raw.steps = vec![
        "Read the question first.".into(),
        "Write your short answer under the question.".into(),
    ];
    let e = evaluate_tiered_level(&raw, &tiered_ctx(&passage, &codes, 1));
    assert!(!e.needs_repair(), "{:?}", e.results);
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert!(
        e.results
            .iter()
            .any(|r| r.name == "steps_written" && r.passed),
        "{:?}",
        e.results
    );
}

// ------------------------------------------------------------ steps match the questions (#584)

fn analyze_ctx<'a>(passage: &'a str, codes: &'a [String], count: usize) -> BloomCtx<'a> {
    BloomCtx {
        bloom: Bloom::Analyze,
        formats: Bloom::Analyze.formats(),
        passage,
        paragraph_codes: codes,
        count,
        objectives: &[],
    }
}

fn steps_match_passed(e: &Eval<CleanBloomLevel>) -> Option<bool> {
    e.results
        .iter()
        .find(|r| r.name == CHECK_STEPS_MATCH)
        .map(|r| r.passed)
}

#[test]
fn comparison_words_are_found_only_where_they_compare() {
    let cases = [
        ("Join the two eclipses with whereas.", true),
        ("Compare the two shadows.", true),
        ("In contrast, the Moon blocks the light.", true),
        ("Unlike a solar eclipse, a lunar eclipse is long.", true),
        ("On the other hand, the Moon is dark.", true),
        ("List two differences.", true),
        ("How do they differ?", true),
        ("Find one similarity.", true),
        ("Read paragraph 2 again.", false),
        // 「different」 is also said of one thing (different colours), so it is not a comparison.
        ("Use different colours for each part.", false),
        ("Find the shadow in paragraph 1.", false),
        ("Quote one sentence that supports your answer.", false),
        // 「both」 is also said of one thing (both pictures), so it is not a comparison.
        ("Both pictures show the Sun.", false),
        // Checking one's own work is not a comparison of two things in the text.
        ("Compare your answers with a partner.", false),
        ("Check and compare your answer with the text.", false),
        ("Compare with a partner.", false),
        // The two eclipses are compared; the partner is only who does it with.
        ("Compare the two eclipses with your partner.", true),
        // 「whereas」 still counts.
        (
            "Compare your answer with the text, whereas the picture shows the Moon.",
            true,
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(asks_comparison(text), expected, "text: {text}");
    }
}

#[test]
fn a_step_that_compares_when_the_questions_do_not_is_sent_back() {
    // issue #584: a block whose questions do not compare must not have a step that joins two
    // things with 「whereas」.
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = analyze_ctx(&passage, &codes, 2);
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Read the question and find the paragraph about the solar eclipse.".into(),
            "Join the solar eclipse and the lunar eclipse with whereas.".into(),
            "Quote one sentence that supports your answer.".into(),
        ],
        example: String::new(),
        items: vec![
            bloom_item(
                FMT_SHORT,
                "Why does the Sun seem to disappear during a solar eclipse? Quote one sentence that supports your answer.",
                &[],
                "Because the Moon blocks the Sun's light.",
                "",
            ),
            bloom_item(
                FMT_CHOICE,
                "What is the purpose of paragraph 3?",
                &["To warn", "To surprise", "To list", "To end"],
                "B",
                "",
            ),
        ],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(e.needs_repair(), "{:?}", e.results);
    assert_eq!(steps_match_passed(&e), Some(false), "{:?}", e.results);
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert_eq!(
        steps,
        vec![
            "Read the question and find the paragraph about the solar eclipse.".to_string(),
            "Quote one sentence that supports your answer.".to_string(),
        ],
        "{steps:?}"
    );
    assert!(
        e.repairs
            .iter()
            .any(|n| n.contains("拿掉這一步") && n.contains("題目不要改")),
        "{:?}",
        e.repairs
    );
}

#[test]
fn a_hint_that_compares_when_its_question_does_not_is_sent_back() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = analyze_ctx(&passage, &codes, 1);
    let mut item = bloom_item(
        FMT_SHORT,
        "Why does the Sun seem to disappear during a solar eclipse?",
        &[],
        "Because the Moon blocks the Sun's light.",
        "",
    );
    item.hint = "Use whereas to compare the two eclipses.".into();
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: Vec::new(),
        example: String::new(),
        items: vec![item],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(e.needs_repair(), "{:?}", e.results);
    assert_eq!(steps_match_passed(&e), Some(false), "{:?}", e.results);
    let out = e.output.as_ref().expect("the question is kept");
    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].hint, "");
}

#[test]
fn steps_and_hints_that_compare_stay_when_the_question_compares() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = analyze_ctx(&passage, &codes, 1);
    let mut item = bloom_item(
        FMT_SHORT,
        "Compare a solar eclipse with a lunar eclipse. Use whereas in your answer.",
        &[],
        "A solar eclipse happens in the day, whereas a lunar eclipse happens at night.",
        "",
    );
    item.hint = "Use whereas to join the two eclipses.".into();
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Find what is the same and what is different about the two eclipses.".into(),
            "Join the two eclipses with whereas.".into(),
            "Check that your sentence has both eclipses.".into(),
        ],
        example: String::new(),
        items: vec![item],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert_eq!(steps_match_passed(&e), Some(true), "{:?}", e.results);
    let out = e.output.as_ref().expect("the question is kept");
    assert_eq!(out.steps.len(), 3, "{:?}", out.steps);
    assert_eq!(out.items[0].hint, "Use whereas to join the two eclipses.");
}

#[test]
fn tiered_steps_that_compare_when_the_questions_do_not_go() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let mut raw = tiered_raw(vec![tiered_item("What did the neighbors think?")]);
    raw.steps = vec![
        "Read the question first.".into(),
        "Join the two ideas with whereas.".into(),
        "Write your short answer under the question.".into(),
    ];
    let e = evaluate_tiered_level(&raw, &tiered_ctx(&passage, &codes, 1));
    assert!(e.needs_repair(), "{:?}", e.results);
    let steps = e
        .output
        .as_ref()
        .map(|o| o.steps.clone())
        .unwrap_or_default();
    assert_eq!(
        steps,
        vec![
            "Read the question first.".to_string(),
            "Write your short answer under the question.".to_string(),
        ],
        "{steps:?}"
    );
}

#[test]
fn steps_for_replaced_questions_keep_only_what_fits() {
    let steps = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
    let plain = [("Why did the Sun disappear?", "The Moon blocked it.")];
    let comparing = [("Compare the two eclipses.", "One is in the day.")];
    let three = steps(&[
        "Read the question.",
        "Join the two eclipses with whereas.",
        "Write your answer.",
    ]);
    // The comparing step goes when no new question compares.
    assert_eq!(
        steps_for_questions(&three, &plain),
        steps(&["Read the question.", "Write your answer."])
    );
    // Fewer than two left: none, so the program writes its own.
    let two = steps(&["Read the question.", "Compare the two eclipses."]);
    assert!(steps_for_questions(&two, &plain).is_empty());
    // A question that compares keeps every step.
    assert_eq!(steps_for_questions(&three, &comparing), three);
    // The answer counts too.
    let by_answer = [(
        "What happens at night?",
        "In contrast to the day, it is dark.",
    )];
    assert_eq!(steps_for_questions(&three, &by_answer), three);
}

// ---- steps use their own questions' details (#584)

#[test]
fn a_step_word_ties_to_its_questions_or_is_flagged() {
    let target = target_words(&[
        "What can people grow in a rooftop garden?",
        "Tomatoes and herbs.",
    ]);
    let cases: [(&str, Vec<&str>); 5] = [
        ("Find the names of the birds.", vec!["bird"]),
        ("Underline the plants people grow.", vec![]),
        ("Read paragraph 2 again.", vec![]),
        ("Check your answers with a partner.", vec![]),
        ("Find the tomatoes and the birds.", vec![]),
    ];
    for (step, expected) in cases {
        assert_eq!(ungrounded_words(step, &target), expected, "step: {step}");
    }
}

#[test]
fn a_step_with_a_detail_its_questions_lack_stays_for_the_teacher() {
    // issue #584: a step about birds over questions about what grows in a rooftop garden.
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = analyze_ctx(&passage, &codes, 1);
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Read the question about the rooftop garden.".into(),
            "Find the names of the birds.".into(),
            "Write your answer.".into(),
        ],
        example: String::new(),
        items: vec![bloom_item(
            FMT_SHORT,
            "What can people grow in a rooftop garden?",
            &[],
            "Tomatoes and herbs.",
            "",
        )],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(e.needs_repair(), "{:?}", e.results);
    assert!(
        e.results
            .iter()
            .any(|r| r.name == CHECK_STEPS_GROUNDED && !r.passed),
        "{:?}",
        e.results
    );
    let out = e.output.as_ref().expect("the question is kept");
    let bird = "Find the names of the birds.".to_string();
    assert_eq!(out.steps.len(), 3, "{:?}", out.steps);
    assert!(out.steps.contains(&bird));
    assert_eq!(out.steps_review, vec![bird]);
}

#[test]
fn steps_that_use_their_questions_details_pass() {
    let passage = [P1, P2, P3].join("\n");
    let codes = crate::worksheet::bloom::paragraph_codes(3);
    let ctx = analyze_ctx(&passage, &codes, 1);
    let raw = RawBloomLevel {
        instructions: String::new(),
        steps: vec![
            "Read the question about the rooftop garden.".into(),
            "Underline the plants people grow.".into(),
            "Write your answer.".into(),
        ],
        example: String::new(),
        items: vec![bloom_item(
            FMT_SHORT,
            "What can people grow in a rooftop garden?",
            &[],
            "Tomatoes and herbs.",
            "",
        )],
    };
    let e = evaluate_bloom_level(&raw, &ctx);
    assert!(
        e.results
            .iter()
            .any(|r| r.name == CHECK_STEPS_GROUNDED && r.passed),
        "{:?}",
        e.results
    );
    let out = e.output.as_ref().expect("the question is kept");
    assert_eq!(out.steps.len(), 3);
    assert!(out.steps_review.is_empty(), "{:?}", out.steps_review);
}

#[test]
fn procedural_steps_are_never_flagged() {
    // A step that only says how to work must not be flagged whatever the text is about.
    let target = target_words(&[
        "How do bees make honey?",
        "Bees collect nectar from flowers.",
    ]);
    let steps = [
        // The fake provider's own steps.
        "Step 1: Think about the questions on your own.",
        "Step 2: Share your ideas with a partner.",
        "Step 1: Read the paragraph on your own.",
        "Step 2: Underline the words that help you answer.",
        "Step 3: Write your answers, then check with a partner.",
        "Underline the sentence that tells the main idea.",
        "Circle two details that support it.",
        "Read the questions first.",
        "Read the text again and underline the words that help you.",
        "Write your answers, then check them against the text.",
        "Read the question first.",
        "Write your answer. Use the support under the question if you need it.",
        "Identify the main idea in the first sentence.",
        "Use one detail from the text as evidence.",
        // Others.
        "Discuss your ideas with your group and agree on one answer.",
        "Reread the paragraph slowly and mark the key words.",
        "Skim the text, then scan it for the answer.",
        "Ask your partner to check your work.",
        "Read the question aloud and decide what it asks you to do.",
    ];
    for step in steps {
        assert_eq!(
            ungrounded_words(step, &target),
            Vec::<String>::new(),
            "step: {step}"
        );
    }
    assert_eq!(
        ungrounded_words("Find the names of the birds.", &target),
        vec!["bird"]
    );
}
