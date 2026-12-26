use crate::worksheet::Material;
use std::collections::BTreeMap;

use super::*;

fn labels(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn label_sets_match_the_spec() {
    assert_eq!(student_tasks().len(), 16);
    assert_eq!(STUDENT_TASK_GROUPS.len(), 5);
    assert_eq!(ANSWER_FORMATS.len(), 8);
    assert_eq!(GENERATION_OPTIONS.len(), 6);
    let all: Vec<&str> = student_tasks()
        .into_iter()
        .chain(ANSWER_FORMATS)
        .chain(GENERATION_OPTIONS)
        .collect();
    for forbidden in FORBIDDEN_LABELS {
        assert!(
            !all.contains(&forbidden),
            "{forbidden} must not be an option"
        );
    }
}

#[test]
fn settings_reject_labels_outside_the_sets_and_keep_spec_order() {
    let s = Settings {
        student_tasks: labels(&["寫作", "理解內容", "寫作"]),
        levels: vec![Level::Advanced, Level::Basic],
        ..Settings::default()
    };
    let n = s.normalised().unwrap();
    assert_eq!(n.student_tasks, labels(&["理解內容", "寫作"]));
    assert_eq!(n.levels, vec![Level::Basic, Level::Advanced]);
    for forbidden in FORBIDDEN_LABELS {
        let s = Settings {
            student_tasks: labels(&[forbidden]),
            ..Settings::default()
        };
        assert!(s.normalised().is_err(), "{forbidden}");
    }
    let s = Settings {
        minutes: Some(3),
        ..Settings::default()
    };
    assert!(s.normalised().is_err());
}

#[test]
fn bloom_settings_are_validated_and_patched() {
    let s = Settings {
        output: Output::Comprehension,
        bloom: vec![Bloom::Create, Bloom::Remember, Bloom::Create],
        question_count: Some(10),
        content_objective: Some("  Students can explain the writer's view.  ".into()),
        language_objective: Some(" I can underline because. \n\n  I can retell it. ".into()),
        ..Settings::default()
    };
    let n = s.normalised().unwrap();
    assert_eq!(n.bloom, vec![Bloom::Remember, Bloom::Create]);
    assert_eq!(
        n.content_objective.as_deref(),
        Some("Students can explain the writer's view.")
    );
    // One objective per line, every line trimmed, blank lines dropped.
    assert_eq!(
        n.language_objective.as_deref(),
        Some("I can underline because.\nI can retell it.")
    );
    for bad in [2, 31] {
        let s = Settings {
            question_count: Some(bad),
            ..Settings::default()
        };
        assert!(s.normalised().unwrap_err().contains("題數"), "{bad}");
    }
    let s = Settings {
        content_objective: Some("o".repeat(301)),
        ..Settings::default()
    };
    assert!(s.normalised().unwrap_err().contains("內容目標"));
    let s = Settings {
        language_objective: Some("o".repeat(301)),
        ..Settings::default()
    };
    assert!(s.normalised().unwrap_err().contains("語言目標"));
    let s = Settings {
        content_objective: Some("   ".into()),
        language_objective: Some(" \n ".into()),
        ..Settings::default()
    };
    let blank = s.normalised().unwrap();
    assert_eq!(blank.content_objective, None);
    assert_eq!(blank.language_objective, None);
    // A row stored with the single field from before the two: read as the 內容目標, and
    // written back without it.
    let old: Settings =
        serde_json::from_value(serde_json::json!({ "objective": "能說出主旨" })).unwrap();
    assert_eq!(old.content_objective.as_deref(), Some("能說出主旨"));
    assert_eq!(old.language_objective, None);
    let written = serde_json::to_value(&old).unwrap();
    assert!(written.get("objective").is_none(), "{written}");
    let s = Settings {
        bloom_counts: Some(BTreeMap::from([(Bloom::Apply, 1), (Bloom::Create, 1)])),
        ..Settings::default()
    };
    assert!(s.normalised().is_err(), "2 in all");

    // A patch replaces what it names; null clears an optional field.
    let patch: SettingsPatch = serde_json::from_value(serde_json::json!({
        "output": "tiered", "question_count": null, "bloom_counts": { "analyze": 4 },
    }))
    .unwrap();
    let p = patch.apply(&n);
    assert_eq!(p.output, Output::Tiered);
    assert_eq!(p.question_count, None);
    assert_eq!(p.bloom, n.bloom, "not named, kept");
    assert_eq!(p.content_objective, n.content_objective);
    assert_eq!(p.language_objective, n.language_objective);
    assert_eq!(p.bloom_counts, Some(BTreeMap::from([(Bloom::Analyze, 4)])));
    let err = serde_json::from_value::<SettingsPatch>(serde_json::json!({ "bloom": ["think"] }))
        .unwrap_err();
    assert!(err.to_string().contains("Bloom"));
    assert!(
        serde_json::from_value::<SettingsPatch>(serde_json::json!({ "output": "quiz" })).is_err()
    );
}

#[test]
fn practice_moves_from_modelling_to_independent_work() {
    use Practice::*;
    let at = |n: usize| {
        (0..n)
            .map(|i| Practice::for_position(i, n))
            .collect::<Vec<_>>()
    };
    assert_eq!(at(1), [Independent]);
    assert_eq!(at(2), [Model, Independent]);
    assert_eq!(at(3), [Model, Peer, Independent]);
    assert_eq!(at(4), [Model, Guided, Peer, Independent]);
    assert_eq!(at(6), [Model, Model, Guided, Peer, Peer, Independent]);
    for n in 1..=12 {
        let s: Vec<Option<Practice>> = at(n).into_iter().map(Some).collect();
        assert!(Practice::in_order(&s), "{n}");
    }
    assert!(!Practice::in_order(&[Some(Model), None]));
    assert!(!Practice::in_order(&[
        Some(Model),
        Some(Peer),
        Some(Guided),
        Some(Independent)
    ]));
    assert!(
        !Practice::in_order(&[Some(Guided), Some(Independent)]),
        "starts with 示範"
    );
    assert!(
        !Practice::in_order(&[Some(Model), Some(Peer)]),
        "ends with 獨立應用"
    );
    assert!(
        !Practice::in_order(&[Some(Model), Some(Model), Some(Peer), Some(Independent)]),
        "four blocks use all four"
    );
    assert!(Practice::in_order(&[
        Some(Model),
        Some(Guided),
        Some(Independent)
    ]));
    assert_eq!(Practice::from_label(" 同儕練習 "), Some(Peer));
    assert_eq!(serde_json::json!(Peer), "peer");
}

#[test]
fn amount_follows_the_time() {
    assert!(item_budget(Some(10), 4, true) < item_budget(Some(50), 4, true));
    assert_eq!(item_budget(Some(10), 4, true), 3);
    assert_eq!(item_budget(None, 4, true), 8);
    assert_eq!(item_budget(None, 1, false), 4);
    assert!(vocab_count(Some(15)) < vocab_count(Some(50)));
    assert_eq!(exit_count(Some(15)), 2);
}

#[test]
fn empty_selections_are_filled_in_and_reported() {
    let material = Material::pasted(None, 0, "T", "One paragraph here.\n\nAnother one.", "").0;
    let c = resolve(&Settings::default(), &material, false);
    assert!(c.settings.wants(GEN_WARMUP) && !c.settings.wants(GEN_OBJECTIVES));
    assert_eq!(c.settings.levels, vec![Level::Standard]);
    for part in [
        "student_tasks",
        "answer_formats",
        "generation",
        "levels",
        "minutes",
    ] {
        assert!(c.auto.iter().any(|a| a == part), "{part}");
    }
    // A generation makes the 一般版 only (#632), whatever an older worksheet had ticked.
    let own = Settings {
        levels: vec![Level::Advanced],
        generation: labels(&[GEN_FRAMES]),
        ..Settings::default()
    };
    let c = resolve(&own, &material, true);
    assert_eq!(c.settings.levels, vec![Level::Standard]);
    assert_eq!(c.settings.generation, labels(&[GEN_FRAMES]));
    assert!(!c.auto.iter().any(|a| a == "levels" || a == "generation"));
}

#[test]
fn file_names_are_safe() {
    assert_eq!(safe_filename("a/b:c?.docx"), "a b c .docx");
    assert_eq!(safe_filename("  "), "學習單");
}

// The editor reads prompts the same way: web/src/__tests__/editorControls.test.tsx has
// these cases too.
#[test]
fn a_placeholder_heading_never_prints() {
    let t = |cols: &[&str]| ItemTable {
        columns: labels(cols),
        rows: 3,
        row_labels: Vec::new(),
        label_heading: String::new(),
    };
    let named = "Complete a T-chart with two columns: Pros and Cons. Add one detail.";
    // The question names the headings: they replace 「Column 1」.
    assert_eq!(
        t(&["Column 1", "Column 2"])
            .without_placeholders(named)
            .columns,
        ["Pros", "Cons"]
    );
    // It names none: the placeholder goes, a real heading stays, an empty one stays empty.
    assert_eq!(
        t(&["Who", "Column 2", ""])
            .without_placeholders("Complete the table.")
            .columns,
        ["Who", "", ""]
    );
    assert_eq!(
        t(&["", ""]).without_placeholders(named).columns,
        ["", ""],
        "empty headings are left to the teacher"
    );
    // An item without a table of its own takes the one its question names.
    let item = Item {
        prompt: named.into(),
        ..Item::default()
    };
    assert_eq!(item.table_or_default().columns, ["Pros", "Cons"]);
}

#[test]
fn a_table_takes_its_columns_from_the_prompt() {
    let cols = |p: &str| columns_from_prompt(p);
    assert_eq!(
        cols("Complete the table for P1: Who? / What happened? / Why? (Question 2)"),
        Some(labels(&["Who?", "What happened?", "Why?"]))
    );
    assert_eq!(
        cols("Fill in the chart： Cause | Effect."),
        Some(labels(&["Cause", "Effect"]))
    );
    for none in [
        "Complete the table about his/her day.",
        "Complete the table: Cause",
        "Compare them: what the neighbors expected before the stand opened / what really happened after a month",
        "Complete the table: a / b / c / d / e / f / g",
        "Complete the table: Who? / / Why?",
        "",
    ] {
        assert_eq!(cols(none), None, "{none}");
    }
    assert_eq!(
        ItemTable::for_prompt("Complete the table."),
        ItemTable {
            columns: labels(&["", ""]),
            rows: TABLE_ROWS,
            row_labels: Vec::new(),
            label_heading: String::new(),
        }
    );
    assert!(uses_choices(None) && uses_choices(Some(FMT_TRUE_FALSE)));
    assert!(!uses_choices(Some(FMT_SHORT)) && !uses_choices(Some(FMT_BLANK)));
}

#[test]
fn a_saved_table_and_kept_choices_are_checked() {
    let with = |table: Option<ItemTable>, kept: Vec<String>| Content {
        blocks: vec![Block {
            id: "b1".into(),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some(FMT_TABLE.into()),
                table,
                kept_options: kept,
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };
    let table = |n: usize, rows: u8| {
        Some(ItemTable {
            columns: vec!["Who?".to_string(); n],
            rows,
            row_labels: Vec::new(),
            label_heading: String::new(),
        })
    };
    assert!(with(table(3, 3), labels(&["A", "B"])).normalise().is_ok());
    assert!(with(None, Vec::new()).normalise().is_ok());
    for bad in [table(0, 3), table(7, 3), table(2, 0), table(2, 13)] {
        assert!(with(bad, Vec::new()).normalise().is_err());
    }
    assert!(with(None, vec!["x".to_string(); 13]).normalise().is_err());
    // Old rows (no `table`, no `kept_options`) read as before, and the new keys are only
    // written when they hold something.
    let old: Item = serde_json::from_str(r#"{"id":"i1","answer_format":"表格整理"}"#).unwrap();
    assert_eq!((old.table, old.kept_options.len()), (None, 0));
    let json = serde_json::to_string(&Item::default()).unwrap();
    assert!(!json.contains("table") && !json.contains("kept_options"));
    let t: ItemTable = serde_json::from_str(r#"{"columns":["A"]}"#).unwrap();
    assert_eq!(t.rows, TABLE_ROWS);
}

#[test]
fn saving_keeps_only_the_newest_removed_scaffolds() {
    let removed = |n: usize| -> Vec<Scaffold> {
        (0..n)
            .map(|k| Scaffold {
                id: format!("s{k}"),
                kind: KIND_FRAMES.into(),
                content: format!("frame {k}"),
                ..Scaffold::default()
            })
            .collect()
    };
    let mut c = Content {
        blocks: vec![Block {
            id: "b1".into(),
            scaffolds_removed: removed(MAX_REMOVED_SCAFFOLDS + 5),
            ..Block::default()
        }],
        ..Content::default()
    };
    c.normalise().unwrap();
    let ids: Vec<_> = c.blocks[0]
        .scaffolds_removed
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ids.len(), MAX_REMOVED_SCAFFOLDS);
    assert_eq!(
        (ids[0], ids[ids.len() - 1]),
        ("s5", "s24"),
        "the oldest go first"
    );
}

#[test]
fn old_vocabulary_content_reads_in_the_new_shape() {
    use serde_json::json;
    // A task word's Chinese hint was its `definition`: it moves to `meaning_zh`.
    let v: Vocab = serde_json::from_value(json!({
        "word": "compare", "definition": "比較（找出相同與不同）", "task_word": true
    }))
    .unwrap();
    assert_eq!(v.meaning_zh, "比較（找出相同與不同）");
    assert_eq!(
        v.definition,
        "to look at how things are the same and different"
    );
    assert_eq!(v.pos, "v.");
    // New content is left as it is, and a key word of the text without a part of speech too.
    let v: Vocab = serde_json::from_value(json!({
        "word": "compare", "definition": "to check", "meaning_zh": "比較", "task_word": true, "pos": "v."
    }))
    .unwrap();
    assert_eq!(
        (v.definition.as_str(), v.meaning_zh.as_str()),
        ("to check", "比較")
    );
    let v: Vocab =
        serde_json::from_value(json!({ "word": "umbrella", "definition": "a thing for rain" }))
            .unwrap();
    assert!(v.pos.is_empty() && v.meaning_zh.is_empty());
    // Nothing new is written when it is empty.
    assert!(serde_json::to_value(&v).unwrap().get("pos").is_none());
    // The meaning printed: the language asked for, else the other one.
    let v = Vocab {
        definition: "a thing for rain".into(),
        meaning_zh: "雨傘".into(),
        ..Vocab::default()
    };
    assert_eq!(v.meaning(VocabLang::En), "a thing for rain");
    assert_eq!(v.meaning(VocabLang::Zh), "雨傘");
    let v = Vocab {
        meaning_zh: String::new(),
        ..v
    };
    assert_eq!(v.meaning(VocabLang::Zh), "a thing for rain");
}

#[test]
fn both_meanings_print_english_first_and_a_missing_one_leaves_no_gap() {
    for (en, zh, printed) in [
        (
            "not doing something as a job",
            "業餘的",
            "not doing something as a job 業餘的",
        ),
        (" a thing for rain ", " 雨傘 ", "a thing for rain 雨傘"),
        ("a thing for rain", " ", "a thing for rain"),
        ("", "雨傘", "雨傘"),
        ("", "", ""),
        // Chinese typed into the English field is not said twice.
        ("雨傘", "雨傘", "雨傘"),
        ("a thing for rain 雨傘", "雨傘", "a thing for rain 雨傘"),
    ] {
        let v = Vocab {
            definition: en.into(),
            meaning_zh: zh.into(),
            ..Vocab::default()
        };
        assert_eq!(v.meaning(VocabLang::Both), printed, "{en:?} {zh:?}");
    }
}

#[test]
fn a_version_prints_its_own_language_or_the_worksheets() {
    use serde_json::json;
    // Content made before: no keys, English everywhere, and nothing new is written.
    let old: Content = serde_json::from_value(json!({ "levels": ["standard"] })).unwrap();
    for level in Level::ALL {
        assert_eq!(old.vocabulary_language_for(level), VocabLang::En);
    }
    let written = serde_json::to_value(&old).unwrap();
    assert!(written.get("vocabulary_language").is_none());
    assert!(written.get("vocabulary_language_by_level").is_none());

    let stored = json!({
        "levels": ["basic", "standard", "advanced"],
        "vocabulary_language": "zh",
        "vocabulary_language_by_level": { "basic": "both", "advanced": "en" },
    });
    let mut c: Content = serde_json::from_value(stored.clone()).unwrap();
    c.normalise().unwrap();
    assert_eq!(c.vocabulary_language_for(Level::Basic), VocabLang::Both);
    assert_eq!(c.vocabulary_language_for(Level::Standard), VocabLang::Zh);
    assert_eq!(c.vocabulary_language_for(Level::Advanced), VocabLang::En);
    let written = serde_json::to_value(&c).unwrap();
    for key in ["vocabulary_language", "vocabulary_language_by_level"] {
        assert_eq!(written[key], stored[key]);
    }
    // Only the known versions and languages are read.
    for bad in [json!({ "expert": "zh" }), json!({ "basic": "fr" })] {
        assert!(
            serde_json::from_value::<Content>(json!({ "vocabulary_language_by_level": bad }))
                .is_err()
        );
    }
}

#[test]
fn a_word_bank_prints_one_language_only() {
    use serde_json::json;
    let mut c: Content = serde_json::from_value(json!({
        "levels": ["standard"],
        "blocks": [{ "id": "b1", "kind": "activity", "scaffolds": [{
            "id": "s1", "type": "verbal", "kind": "字詞表", "content": "plain",
            "bank": { "lang": "both", "words": [{ "word": "plain" }] },
        }] }],
    }))
    .unwrap();
    assert!(c.normalise().unwrap_err().contains("英文或中文"));
}

#[test]
fn a_plain_text_word_bank_is_read_as_its_words() {
    use serde_json::json;
    let s: Scaffold = serde_json::from_value(json!({
        "id": "s1", "type": "verbal", "kind": "字詞表", "content": "Word bank: plain, profound, in the end"
    }))
    .unwrap();
    let words: Vec<&str> = s
        .bank
        .as_ref()
        .unwrap()
        .words
        .iter()
        .map(|w| w.word.as_str())
        .collect();
    assert_eq!(words, ["plain", "profound", "in the end"]);
    assert_eq!(s.content, "plain, profound, in the end");
    // Not a list of words: kept as text, no bank.
    for text in [
        "Linking words for contrast: however, but",
        "Write what you think.",
        "",
    ] {
        let s: Scaffold = serde_json::from_value(json!({
            "id": "s1", "type": "verbal", "kind": "字詞表", "content": text
        }))
        .unwrap();
        assert!(s.bank.is_none(), "{text}");
    }
    // Another kind of scaffold never has one.
    let s: Scaffold = serde_json::from_value(json!({
        "id": "s1", "type": "verbal", "kind": "句型框架", "content": "plain, profound"
    }))
    .unwrap();
    assert!(s.bank.is_none());
    // With words stored, they are the truth: the text follows them; new text keeps what is known.
    let mut s: Scaffold = serde_json::from_value(json!({
        "id": "s1", "type": "verbal", "kind": "字詞表", "content": "old",
        "bank": { "lang": "zh", "words": [
            { "word": "plain", "pos": "adj", "meaning_zh": "明顯的", "show_meaning": true },
            { "word": "fork", "pos": "n." }
        ]}
    }))
    .unwrap();
    assert_eq!(s.content, "plain, fork");
    assert_eq!(
        s.bank.as_ref().unwrap().words[0].pos,
        "adj.",
        "the part of speech is normalised"
    );
    s.set_text("Plain, fork, hesitate");
    let bank = s.bank.as_ref().unwrap();
    assert_eq!(bank.lang, VocabLang::Zh);
    assert!(bank.words[0].show_meaning && bank.words[0].meaning_zh == "明顯的");
    assert_eq!(bank.words[2].word, "hesitate");
    assert!(bank.words[2].pos.is_empty());
    s.set_text("fork");
    assert_eq!(s.bank.as_ref().unwrap().words.len(), 1);
}

#[test]
fn regeneration_uses_the_saved_choice_before_current_settings() {
    let own = Settings {
        output: Output::Comprehension,
        levels: vec![Level::Advanced],
        ..Default::default()
    };
    let mut content = Content::default();
    assert_eq!(content.generation_settings(&own), &own);

    content.chosen = Some(Chosen {
        settings: Settings {
            output: Output::Tiered,
            ..own.clone()
        },
        ..Default::default()
    });
    let saved = content.generation_settings(&own);
    assert_eq!(saved.output, Output::Tiered);
}

#[test]
fn answer_formats_preserve_exact_labels_and_json() {
    for (label, expected) in [
        (FMT_BLANK, AnswerFormat::Blank),
        (FMT_CHOICE, AnswerFormat::Choice),
        (FMT_TRUE_FALSE, AnswerFormat::TrueFalse),
        (FMT_MATCHING, AnswerFormat::Matching),
        (FMT_SHORT, AnswerFormat::Short),
        (FMT_TABLE, AnswerFormat::Table),
        (FMT_ORGANIZER, AnswerFormat::Organizer),
        (FMT_PARAGRAPH, AnswerFormat::Paragraph),
        ("連連看", AnswerFormat::Other("連連看".into())),
        ("", AnswerFormat::Other(String::new())),
        (" 填空題 ", AnswerFormat::Other(" 填空題 ".into())),
    ] {
        let format = AnswerFormat::from(label.to_owned());
        assert_eq!(format, expected);
        assert_eq!(AnswerFormat::from(label), format);
        let json = serde_json::to_string(label).unwrap();
        assert_eq!(serde_json::to_string(&format).unwrap(), json);
        assert_eq!(serde_json::from_str::<AnswerFormat>(&json).unwrap(), format);
        assert_eq!(String::from(format), label);
    }
}

#[test]
fn a_review_entry_must_still_be_one_of_the_steps() {
    // issue #584: steps the teacher is asked to confirm; one that was rewritten is not asked about.
    let scaffold = Scaffold {
        id: "b1-sp".into(),
        kind_type: ScaffoldType::Procedural,
        kind: KIND_STEPS.into(),
        steps: labels(&["Read.", "Find the birds."]),
        review: labels(&["Find the birds.", "Find the birds.", "Gone."]),
        ..Scaffold::default()
    };
    let json = serde_json::to_value(&scaffold).unwrap();
    let back: Scaffold = serde_json::from_value(json).unwrap();
    assert_eq!(back, scaffold);

    let mut c = Content {
        blocks: vec![Block {
            id: "b1".into(),
            scaffolds: vec![scaffold],
            ..Block::default()
        }],
        ..Content::default()
    };
    c.normalise().unwrap();
    assert_eq!(
        c.blocks[0].scaffolds[0].review,
        labels(&["Find the birds."])
    );

    let none = Scaffold::default();
    let json = serde_json::to_value(&none).unwrap();
    assert!(json.get("review").is_none(), "{json}");
}

#[test]
fn picture_asks_are_checked_and_put_in_order() {
    let ask = |place, what: &str| PictureAsk {
        place,
        what: what.to_string(),
    };
    let with = |pictures| {
        Settings {
            pictures,
            ..Settings::default()
        }
        .normalised()
    };
    let ok = with(vec![
        ask(PicturePlace::ExitTicket, ""),
        ask(PicturePlace::Warmup, "  一把\n雨傘 "),
    ])
    .unwrap();
    assert_eq!(
        ok.pictures,
        [
            ask(PicturePlace::Warmup, "一把 雨傘"),
            ask(PicturePlace::ExitTicket, "")
        ]
    );
    let error = |pictures| with(pictures).unwrap_err();
    assert_eq!(
        error(vec![
            ask(PicturePlace::Tasks, "a"),
            ask(PicturePlace::Tasks, "b")
        ]),
        "同一個位置只能指定一張圖。"
    );
    assert!(with(vec![ask(PicturePlace::Tasks, &"字".repeat(120))]).is_ok());
    assert_eq!(
        error(vec![ask(PicturePlace::Tasks, &"字".repeat(121))]),
        "要畫什麼最多 120 字。"
    );
    assert_eq!(
        error(vec![ask(PicturePlace::Tasks, "像 www.example.com 那張")]),
        "要畫什麼不能有網址。"
    );
    // Left out of the JSON when none was asked for, and cleared by an empty list.
    let none = serde_json::to_value(Settings::default()).unwrap();
    assert!(none.get("pictures").is_none());
    let patch: SettingsPatch =
        serde_json::from_value(serde_json::json!({ "pictures": [] })).unwrap();
    assert!(patch.apply(&ok).pictures.is_empty());
    assert_eq!(Settings::default().with_focus_of(&ok).pictures, ok.pictures);
}

#[test]
fn an_old_worksheet_reads_without_the_setting_that_is_gone() {
    let c: Chosen = serde_json::from_value(serde_json::json!({
        "settings": { "material_types": ["閱讀文本"], "student_tasks": ["寫作"], "minutes": 40 },
        "auto": ["material_types", "levels"],
        "item_budget": 6,
        "reasons": ["素材類型：依教材內容判斷為「閱讀文本」。", "版本：預設產生一般版。"],
    }))
    .unwrap();
    assert_eq!(
        c,
        Chosen {
            settings: Settings {
                student_tasks: labels(&["寫作"]),
                minutes: Some(40),
                ..Settings::default()
            },
            auto: labels(&["levels"]),
            item_budget: 6,
            reasons: labels(&["版本：預設產生一般版。"]),
            pattern_memo: None,
        }
    );
}

#[test]
fn a_mind_map_saved_as_a_concept_map_still_reads() {
    let saved = serde_json::json!({
        "levels": ["standard"],
        "blocks": [{
            "id": "vs-concept", "kind": "activity", "word_step": "concept_map",
            "title": "Part E · Make a Concept Map",
            "items": [{
                "id": "vs-concept-i1", "prompt": "Complete the concept map.",
                "answer_format": "圖像組織", "levels": ["standard"],
                "organizer": {
                    "type": "mind_map", "title": "", "center": "Saving water",
                    "sections": [
                        { "label": "At home", "cells": [{ "answer": "a shorter shower" }] },
                        { "label": "At school", "cells": [{ "answer": "a full bottle" }] },
                        { "label": "In town", "cells": [{ "answer": "a rain tank" }] },
                    ],
                },
            }],
        }],
        "chosen": { "settings": { "words": ["shower"], "word_extras": ["concept_map"] } },
    });
    let c: Content = serde_json::from_value(saved).unwrap();
    let block = &c.blocks[0];
    assert_eq!(block.word_step, Some(WordStep::MindMap));
    assert_eq!(block.title, "Part E · Make a Concept Map");
    let map = block.items[0].organizer.as_ref().unwrap();
    assert_eq!(map.kind, OrganizerKind::MindMap);
    let chosen = &c.chosen.as_ref().unwrap().settings;
    assert_eq!(chosen.word_extras, [WordExtra::MindMap]);
    // Saved again with the ids of now.
    let v = serde_json::to_value(&c).unwrap();
    assert_eq!(v["blocks"][0]["word_step"], "mind_map");
    assert_eq!(
        v["chosen"]["settings"]["word_extras"],
        serde_json::json!(["mind_map"])
    );
}
