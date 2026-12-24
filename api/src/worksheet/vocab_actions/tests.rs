use super::*;
use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::vocabulary::LexiconRow;
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::assemble::{project, text_units};
use crate::worksheet::key_vocab;
use crate::worksheet::vocab::{self, OverLevelWord, ACTION_REPLACE};
use crate::worksheet::{Audience, Block, Content, Item, Level};

fn lex() -> Lexicon {
    let rows = [
        ("a", 1, "art."),
        ("an", 1, "art."),
        ("the", 1, "art."),
        ("they", 1, "pron."),
        ("it", 1, "pron."),
        ("why", 1, "adv."),
        ("did", 1, "aux."),
        ("do", 1, "aux./v."),
        ("what", 1, "pron."),
        ("does", 1, "aux."),
        ("would", 1, "aux."),
        ("happen", 1, "v."),
        ("if", 1, "conj."),
        ("mean", 1, "v."),
        ("family", 1, "n."),
        ("house", 1, "n."),
        ("old", 1, "adj."),
        ("their", 1, "pron."),
        ("tree", 1, "n."),
        ("saw", 1, "v."),
        ("we", 1, "pron."),
        ("leave", 1, "v."),
        ("give", 1, "v."),
        ("up", 1, "adv."),
        ("big", 1, "adj."),
        ("huge", 2, "adj."),
        ("problem", 1, "n."),
        ("text", 3, "n."),
        ("base", 2, "n./v."),
        ("on", 1, "prep."),
        ("to", 1, "prep."),
        ("and", 1, "conj."),
        ("not", 1, "adv."),
        ("come", 1, "v."),
        ("back", 1, "adv."),
        ("abandon", 5, "v."),
        ("enormous", 5, "adj."),
        ("obstacle", 5, "n."),
        ("accord", 5, "n./v."),
        ("gigantic", 6, "adj."),
    ];
    Lexicon::new(
        "T",
        rows.into_iter().map(|(w, l, p)| LexiconRow {
            word: w.into(),
            level: Some(l),
            pos: p.into(),
            kind: "base".into(),
            appendix_category: String::new(),
        }),
    )
}

fn word(base: &str, forms: &[&str]) -> OverLevelWord {
    OverLevelWord {
        base: base.into(),
        level: 5,
        pos: "v.".into(),
        count: forms.len(),
        forms: forms.iter().map(|f| f.to_string()).collect(),
        replaceable: 1,
        fixed: vec![],
        in_material: false,
        key_word: false,
        glossed: None,
        kept: false,
        suggested: ACTION_REPLACE.into(),
        reason: String::new(),
        contexts: vec![],
    }
}

fn b(s: &str) -> Vec<String> {
    vec![s.to_string()]
}

#[test]
fn a_phrase_is_rewritten_as_a_whole() {
    let lex = lex();
    let original = "What would happen if bees disappeared, according to the text?";
    assert_eq!(
        check_rewrite(
            &lex,
            4,
            original,
            "What would happen if bees disappeared, based on the text?",
            &b("accord")
        )
        .unwrap(),
        "What would happen if bees disappeared, based on the text?"
    );
    // Swapping the form alone leaves the word… and keeping 「according」 is not allowed.
    assert!(check_rewrite(&lex, 4, original, original, &b("accord")).is_err());
    // Words the sentence already had (bees, disappeared: not listed) are fine; new ones not.
    assert!(check_rewrite(
        &lex,
        4,
        original,
        "What would happen if bees disappeared, as stated in the text?",
        &b("accord")
    )
    .unwrap_err()
    .contains("不在參考詞彙表"));
}

#[test]
fn a_rewrite_with_a_harder_word_or_a_new_sentence_is_rejected() {
    let lex = lex();
    let original = "Why did the family abandon their old house?";
    assert!(check_rewrite(
        &lex,
        4,
        original,
        "Why did the family leave their old house?",
        &b("abandon")
    )
    .is_ok());
    assert!(check_rewrite(
        &lex,
        4,
        original,
        "Why did the family gigantic their old house?",
        &b("abandon")
    )
    .unwrap_err()
    .contains("第 6 級"));
    let whole = check_rewrite(
        &lex,
        4,
        original,
        "The family left the house.",
        &b("abandon"),
    );
    assert!(whole.unwrap_err().contains("改動太多"));
    // A change far from the word.
    assert!(check_rewrite(
        &lex,
        4,
        "Why did the family abandon their old house and come back to the big tree?",
        "Why did the family leave their old house and come back to the huge tree?",
        &b("abandon")
    )
    .unwrap_err()
    .contains("較遠"));
    assert!(check_rewrite(&lex, 4, original, "為什麼", &b("abandon")).is_err());
    // A quoted word may stay.
    assert!(check_rewrite(
        &lex,
        4,
        "They abandon “abandon”.",
        "They leave “abandon”.",
        &b("abandon")
    )
    .is_ok());
}

#[test]
fn sentences_are_found_and_shared_by_the_words_in_them() {
    let lex = lex();
    let content = Content {
        levels: vec![Level::Standard],
        blocks: vec![Block {
            id: "b1".into(),
            title: "Part A".into(),
            instructions: "Read it. Do not abandon a hard one. Then come back.".into(),
            items: vec![Item {
                id: "i1".into(),
                prompt: "Why did they abandon their enormous house? What does \"abandon\" mean?"
                    .into(),
                options: vec!["an enormous tree".into()],
                levels: vec![Level::Standard],
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };
    let bases = vec!["abandon".to_string(), "enormous".to_string()];
    let places = collect_places("T", &content, Level::Standard, &lex, 4, &bases);
    let got: Vec<(&str, &str, Vec<&str>)> = places
        .iter()
        .map(|p| {
            (
                p.place.as_str(),
                p.original.as_str(),
                p.bases.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "A 活動 · 作答指示",
                "Do not abandon a hard one.",
                vec!["abandon"]
            ),
            (
                "A 活動 · 第 1 題",
                "Why did they abandon their enormous house?",
                vec!["abandon", "enormous"]
            ),
            (
                "A 活動 · 第 1 題選項 1",
                "an enormous tree",
                vec!["enormous"]
            ),
        ]
    );
    assert_eq!(places[1].start, 0);
    assert_eq!(places[0].start, 9);
    let mut c = content.clone();
    assert_eq!(
        field_mut(&mut c, Level::Standard, &places[2].field).unwrap(),
        "an enormous tree"
    );
    assert!(field_mut(&mut c, Level::Basic, &places[2].field).is_none());
}

#[test]
fn hints_are_rewritten_in_the_version_that_prints_them() {
    use crate::worksheet::{ItemTier, SupportKind};
    let lex = lex();
    let hinted = |id: &str, levels: &[Level], tiers: Vec<ItemTier>| Item {
        id: id.into(),
        prompt: "Why did they leave?".into(),
        hint: "They abandon the house.".into(),
        levels: levels.to_vec(),
        tiers,
        ..Item::default()
    };
    let sheet = |levels: Vec<Level>, item: Item| Content {
        levels,
        blocks: vec![Block {
            id: "b1".into(),
            title: "Part A".into(),
            items: vec![item],
            ..Block::default()
        }],
        ..Content::default()
    };
    let bases = b("abandon");
    let hint_places = |content: &Content, level: Level| -> Vec<String> {
        collect_places("T", content, level, &lex, 4, &bases)
            .into_iter()
            .filter(|p| p.field.part == FieldPart::Hint)
            .map(|p| p.original)
            .collect()
    };

    // 一般版 only: the hint prints there (the lowest version), so 換字 may change it there.
    let mut standard = sheet(
        vec![Level::Standard],
        hinted("i1", &[Level::Standard], vec![]),
    );
    let printed = project("T", &standard, Level::Standard, Audience::Student);
    assert_eq!(
        printed.blocks[0].items[0].hint.as_deref(),
        Some("They abandon the house.")
    );
    assert_eq!(
        hint_places(&standard, Level::Standard),
        ["They abandon the house."]
    );
    let key = FieldKey {
        block: "b1".into(),
        part: FieldPart::Hint,
        id: Some("i1".into()),
        index: None,
    };
    *field_mut(&mut standard, Level::Standard, &key).unwrap() = "They leave the house.".into();
    assert_eq!(standard.blocks[0].items[0].hint, "They leave the house.");

    // 基礎版 and 一般版: only 基礎版 prints it.
    let both = Level::ALL[..2].to_vec();
    let mut two = sheet(both.clone(), hinted("i1", &both, vec![]));
    assert_eq!(hint_places(&two, Level::Basic), ["They abandon the house."]);
    assert!(hint_places(&two, Level::Standard).is_empty());
    assert!(field_mut(&mut two, Level::Standard, &key).is_none());
    assert!(field_mut(&mut two, Level::Basic, &key).is_some());

    // A question with versions of its own prints its support, never the hint.
    let tier = ItemTier {
        level: Level::Basic,
        support_kind: SupportKind::None,
        model_sentence: String::new(),
        support: vec![],
        word_bank: vec![],
        answer: String::new(),
        scoring: String::new(),
        ..Default::default()
    };
    let mut tiered = sheet(both.clone(), hinted("i1", &both, vec![tier]));
    assert!(
        project("T", &tiered, Level::Basic, Audience::Student).blocks[0].items[0]
            .hint
            .is_none()
    );
    assert!(hint_places(&tiered, Level::Basic).is_empty());
    assert!(field_mut(&mut tiered, Level::Basic, &key).is_none());
}

#[test]
fn an_organizer_is_analysed_and_only_its_title_and_labels_are_rewritten() {
    use crate::worksheet::organizer::{OrgCell, OrgSection, Organizer};
    use crate::worksheet::OrganizerKind;
    use crate::worksheet::FMT_ORGANIZER;
    let lex = lex();
    let cell = |answer: &str, given: &str| OrgCell {
        answer: answer.into(),
        given: given.into(),
        prefilled: if given.is_empty() {
            vec![]
        } else {
            vec![Level::Standard]
        },
    };
    let mut content = Content {
        levels: vec![Level::Standard],
        blocks: vec![Block {
            id: "b1".into(),
            title: "Part A".into(),
            items: vec![Item {
                id: "i1".into(),
                prompt: "Fill in the map.".into(),
                answer_format: Some(FMT_ORGANIZER.into()),
                organizer: Some(Organizer {
                    kind: OrganizerKind::MindMap,
                    title: "An enormous problem".into(),
                    center: "obstacle".into(),
                    sections: vec![
                        OrgSection {
                            label: "Why they abandon it".into(),
                            cells: vec![cell("", "They abandon the old house.")],
                        },
                        OrgSection {
                            label: "Big".into(),
                            cells: vec![cell("an enormous tree", "")],
                        },
                        OrgSection {
                            label: "Old".into(),
                            cells: vec![cell("", "")],
                        },
                    ],
                }),
                levels: vec![Level::Standard],
                ..Item::default()
            }],
            ..Block::default()
        }],
        ..Content::default()
    };

    // The analysis reads what the student sheet prints: title, centre, labels and the
    // pre-filled cell, never the answer (teacher version only).
    let sheet = project("T", &content, Level::Standard, Audience::Student);
    let units = text_units(&sheet);
    let text = units
        .iter()
        .map(|u| u.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("obstacle") && text.contains("They abandon the old house."));
    assert!(!text.contains("enormous tree"));
    let analysis = vocabulary::analyze(&text, &lex, 4);
    let words = vocab::over_level_words(
        &analysis,
        &units,
        &content,
        Level::Standard,
        "",
        &lex,
        &BTreeSet::new(),
    );
    let get = |base: &str| words.iter().find(|w| w.base == base).unwrap();
    // abandon: the label may change, the pre-filled cell may not.
    assert_eq!(get("abandon").replaceable, 1);
    assert_eq!(
        get("abandon").fixed,
        vec!["A 活動 · 第 1 題圖像組織預填：圖像組織的中心詞或預填答案"]
    );
    assert_eq!(get("enormous").replaceable, 1);
    assert_eq!(get("obstacle").replaceable, 0);
    assert_eq!(
        get("obstacle").fixed,
        vec!["A 活動 · 第 1 題圖像組織中心詞：圖像組織的中心詞或預填答案"]
    );

    // 換字: the title and the label, not the centre, the pre-filled text or the answers.
    let bases: Vec<String> = ["abandon", "enormous", "obstacle"]
        .map(String::from)
        .to_vec();
    let places = collect_places("T", &content, Level::Standard, &lex, 4, &bases);
    let got: Vec<(&str, &str)> = places
        .iter()
        .map(|p| (p.place.as_str(), p.original.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("A 活動 · 第 1 題圖像組織標題", "An enormous problem"),
            ("A 活動 · 第 1 題圖像組織標籤 1", "Why they abandon it"),
        ]
    );
    let mut c = content.clone();
    *field_mut(&mut c, Level::Standard, &places[1].field).unwrap() = "Why they leave it".into();
    let org = c.blocks[0].items[0].organizer.as_ref().unwrap();
    assert_eq!(org.sections[0].label, "Why they leave it");
    assert_eq!(
        org.sections[0].cells[0].given,
        "They abandon the old house."
    );

    // A question that no longer prints its organizer has nothing there to change.
    content.blocks[0].items[0].answer_format = Some("簡答".into());
    assert!(collect_places("T", &content, Level::Standard, &lex, 4, &bases).is_empty());
    assert!(field_mut(&mut content, Level::Standard, &places[0].field).is_none());
}

#[test]
fn every_listed_text_is_found_again_by_its_key() {
    use super::fields::texts_mut;
    use crate::worksheet::organizer::{OrgSection, Organizer};
    use crate::worksheet::FMT_ORGANIZER;
    use crate::worksheet::{ItemTable, ItemTier, OrganizerKind, Scaffold, ScaffoldType};
    let scaffold = |id: &str, kind_type| Scaffold {
        id: id.into(),
        kind_type,
        kind: "k".into(),
        content: format!("content {id}"),
        steps: vec![format!("step 1 {id}"), format!("step 2 {id}")],
        levels: Level::ALL.to_vec(),
        ..Scaffold::default()
    };
    let item = |id: &str, tiers| Item {
        id: id.into(),
        prompt: format!("prompt {id}"),
        options: vec!["one".into(), "two".into()],
        table: Some(ItemTable {
            columns: vec!["left".into(), "right".into()],
            ..ItemTable::for_prompt("")
        }),
        answer_format: Some(FMT_ORGANIZER.into()),
        organizer: Some(Organizer {
            title: "map".into(),
            sections: vec![OrgSection {
                label: "branch".into(),
                cells: vec![],
            }],
            ..Organizer::new(OrganizerKind::MindMap)
        }),
        hint: "hint".into(),
        levels: Level::ALL.to_vec(),
        tiers,
        ..Item::default()
    };
    let tier = ItemTier {
        level: Level::Basic,
        prompt: "easier".into(),
        options: vec!["1".into(), "2".into()],
        start: vec!["start".into()],
        support: vec!["support".into()],
        ..Default::default()
    };
    let content = Content {
        levels: vec![Level::Basic],
        blocks: vec![Block {
            id: "b1".into(),
            title: "title".into(),
            instructions: "instructions".into(),
            scaffolds: vec![
                scaffold("s1", ScaffoldType::Procedural),
                scaffold("s2", ScaffoldType::Verbal),
                scaffold("s3", ScaffoldType::Instructional),
            ],
            items: vec![item("i1", vec![]), item("i2", vec![tier])],
            ..Block::default()
        }],
        ..Content::default()
    };
    let listed: Vec<(FieldKey, String)> = texts_mut(&mut content.clone(), Level::Basic)
        .into_iter()
        .map(|(key, text)| (key, text.clone()))
        .collect();
    let parts: BTreeSet<String> = listed
        .iter()
        .map(|(key, _)| format!("{:?}", key.part))
        .collect();
    // Every kind of text there is.
    assert_eq!(parts.len(), 14, "{parts:?}");
    let mut copy = content.clone();
    for (key, text) in &listed {
        assert_eq!(
            field_mut(&mut copy, Level::Basic, key),
            Some(&mut text.clone()),
            "{key:?}"
        );
    }
}

#[test]
fn the_fake_rewrites_a_phrase_and_the_hints_are_checked() {
    let lex = lex();
    let places = vec![Place {
        id: "p1".into(),
        field: FieldKey {
            block: "b1".into(),
            part: FieldPart::Prompt,
            id: Some("i1".into()),
            index: None,
        },
        place: String::new(),
        start: 0,
        end: 10,
        original: "What would happen if bees disappeared, according to the text?".into(),
        bases: b("accord"),
    }];
    let ctx = json!({ "words": [{ "base": "accord" }],
                      "places": [{ "id": "p1", "sentence": places[0].original, "bases": ["accord"] }] });
    let raw: RawReplace =
        serde_json::from_value(crate::worksheet::fake::vocab::replace(&ctx, 1, &|_| false))
            .unwrap();
    let r = evaluate_rewrites(&raw, &b("accord"), &places, &lex, 4);
    assert_eq!(
        r.sentences["p1"],
        "What would happen if bees disappeared, based on the text?"
    );
    assert_eq!(r.hints["accord"], "based on");
    let raw: RawReplace =
        serde_json::from_value(crate::worksheet::fake::vocab::replace(&ctx, 1, &|m| {
            m == "FAKE_VOCAB_OVER"
        }))
        .unwrap();
    let r = evaluate_rewrites(&raw, &b("accord"), &places, &lex, 4);
    assert!(r.sentences.is_empty(), "{:?}", r.failed);
    assert!(r.notes["accord"][0].contains("colossal"));
}

#[test]
fn glosses_need_chinese_and_lose_a_hard_definition() {
    let lex = lex();
    let words = vec![
        word("abandon", &["abandoned"]),
        word("enormous", &["enormous"]),
    ];
    let raw = RawGlosses {
        glosses: vec![
            RawGloss {
                word: "abandon".into(),
                pos: "v".into(),
                meaning_zh: "拋棄\n放棄".into(),
                definition_en: "to abandon something".into(),
            },
            RawGloss {
                word: "enormous".into(),
                pos: "adj.".into(),
                meaning_zh: "very big".into(),
                definition_en: String::new(),
            },
        ],
    };
    let (ok, problems) = evaluate_glosses(&raw, &words, &lex, 4);
    let (g, notes) = &ok["abandon"];
    assert_eq!(g.meaning_zh, "拋棄 放棄");
    assert_eq!(g.pos, "v.");
    assert_eq!(g.definition_en, "", "{notes:?}");
    assert!(notes[0].contains("abandon"));
    assert!(!ok.contains_key("enormous"));
    assert!(problems.iter().any(|p| p.contains("enormous")));
}

#[test]
fn a_gloss_names_its_part_of_speech_as_the_key_vocabulary_does() {
    let lex = lex();
    let listed = |base: &str, pos: &str| OverLevelWord {
        pos: pos.into(),
        ..word(base, &[base])
    };
    let gloss = |w: &str, pos: &str, zh: &str| RawGloss {
        word: w.into(),
        pos: pos.into(),
        meaning_zh: zh.into(),
        definition_en: String::new(),
    };
    let cases = [
        ("the", "art.", "art.", "這個"),
        ("wow", "int", "int.", "哇"),
        ("base", "adj.", "n./v.", "基礎的"),
    ];
    let words: Vec<OverLevelWord> = cases.iter().map(|c| listed(c.0, c.2)).collect();
    let raw = RawGlosses {
        glosses: cases.iter().map(|c| gloss(c.0, c.1, c.3)).collect(),
    };
    let (ok, problems) = evaluate_glosses(&raw, &words, &lex, 4);
    assert!(problems.is_empty(), "{problems:?}");
    for (w, model, list, _) in cases {
        assert_eq!(ok[w].0.pos, key_vocab::resolve_pos(model, list), "{w}");
    }
    assert_eq!(ok["the"].0.pos, "det.");
    assert_eq!(ok["wow"].0.pos, "interj.");
    // Not one the list gives, and the list gives two: the model's.
    assert_eq!(ok["base"].0.pos, "adj.");
}

#[test]
fn a_hint_must_be_within_the_level() {
    let lex = lex();
    assert_eq!(replacement_level(&lex, "give up", 4), Ok(1));
    assert!(replacement_level(&lex, "gigantic", 4)
        .unwrap_err()
        .contains("第 6 級"));
    assert!(replacement_level(&lex, "colossal", 4)
        .unwrap_err()
        .contains("不在參考詞彙表"));
}

#[test]
fn schemas_bound_every_string_and_array() {
    let bases = vec!["abandon".to_string(), "enormous".to_string()];
    let g = gloss_schema(&bases);
    assert_eq!(g["properties"]["glosses"]["maxItems"], 2);
    assert_eq!(
        g["properties"]["glosses"]["items"]["properties"]["word"]["enum"],
        json!(["abandon", "enormous"])
    );
    let places = vec![Place {
        id: "p1".into(),
        field: FieldKey {
            block: "b1".into(),
            part: FieldPart::Title,
            id: None,
            index: None,
        },
        place: String::new(),
        start: 0,
        end: 4,
        original: "Abandon it.".into(),
        bases: b("abandon"),
    }];
    let r = replace_schema(&bases, &places);
    assert_eq!(r["properties"]["sentences"]["maxItems"], 1);
    assert_eq!(
        r["properties"]["sentences"]["items"]["properties"]["id"]["enum"],
        json!(["p1"])
    );
    let text = r.to_string();
    assert!(text.find("\"words\"").unwrap() < text.find("\"sentences\"").unwrap());
    assert!(text.find("\"id\"").unwrap() < text.find("\"rewritten\"").unwrap());
    fn bounded(v: &Value, path: &str) {
        match v {
            Value::Object(o) => {
                match o.get("type").and_then(Value::as_str) {
                    Some("string") if !o.contains_key("enum") => {
                        assert!(o.contains_key("maxLength"), "{path}")
                    }
                    Some("array") => assert!(o.contains_key("maxItems"), "{path}"),
                    _ => {}
                }
                for (k, x) in o {
                    bounded(x, &format!("{path}.{k}"));
                }
            }
            Value::Array(a) => a.iter().for_each(|x| bounded(x, path)),
            _ => {}
        }
    }
    bounded(&g, "gloss");
    bounded(&r, "replace");
}
