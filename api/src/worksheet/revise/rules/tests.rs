use super::*;
use crate::materials::annotations::AnchorStatus;
use crate::worksheet::comments::STATUS_OPEN;
use crate::worksheet::comments::{CommentAnchor, Field};
use chrono::Utc;

fn item(id: &str, prompt: &str, answer: &str) -> Item {
    Item {
        id: id.into(),
        answer_format: Some("簡答題".into()),
        prompt: prompt.into(),
        answer: answer.into(),
        levels: vec![Level::Standard],
        origin: Origin::Teacher,
        hint: format!("hint {id}"),
        ..Item::default()
    }
}

fn block() -> Block {
    Block {
        id: "b2".into(),
        title: "Find the facts".into(),
        instructions: "Answer in English.".into(),
        items: vec![
            item(
                "b2-i1",
                "Why did Mrs. Lin put out the stand?",
                "To help people.",
            ),
            item("b2-i2", "What did the neighbors think?", "It would fail."),
            item(
                "b2-i3",
                "What happened in the first month?",
                "Umbrellas disappeared.",
            ),
        ],
        teacher_notes: "keep me".into(),
        ..Block::default()
    }
}

fn keep(k: usize) -> RawRevisedItem {
    RawRevisedItem {
        frame: String::new(),
        source: code(k),
        keep: true,
        answer_format: "簡答題".into(),
        prompt: String::new(),
        options: Vec::new(),
        answer: String::new(),
        bloom: "remember".into(),
    }
}

fn change(source: &str, prompt: &str) -> RawRevisedItem {
    RawRevisedItem {
        frame: String::new(),
        source: source.into(),
        keep: false,
        answer_format: "簡答題".into(),
        prompt: prompt.into(),
        options: Vec::new(),
        answer: "Answers will vary.".into(),
        bloom: "understand".into(),
    }
}

fn run(raw: &RawBlockRevision, scope: &Scope) -> (Merged, Vec<String>) {
    run_on(&block(), raw, scope)
}

fn run_on(old: &Block, raw: &RawBlockRevision, scope: &Scope) -> (Merged, Vec<String>) {
    run_on_with(old, raw, scope, true)
}

fn run_on_with(
    old: &Block,
    raw: &RawBlockRevision,
    scope: &Scope,
    frames_ok: bool,
) -> (Merged, Vec<String>) {
    let passage = "Mrs. Lin put an umbrella stand outside her shop.";
    let section = SectionCtx {
        passage,
        item_count: 12,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let taken: HashSet<String> = old.items.iter().map(|i| i.id.clone()).collect();
    let printed = HashMap::from([("b2-i2".to_string(), 5)]);
    merge(
        raw,
        &MergeCtx {
            old,
            scope,
            section: &section,
            levels: &[Level::Standard],
            block_bloom: None,
            taken: &taken,
            new_prefix: "b2-p7",
            printed: &printed,
            max_items: 12,
            lexicon: None,
            paragraphs: &[],
            frames_ok,
        },
    )
}

fn note_on(id: &str) -> Comment {
    Comment {
        id: 1,
        worksheet_id: 1,
        block_id: "b2".into(),
        field: Field::Item,
        item_id: Some(id.into()),
        quote: String::new(),
        note: "太難".into(),
        share_with_ai: true,
        status: STATUS_OPEN.into(),
        proposal_id: None,
        anchor: CommentAnchor {
            status: AnchorStatus::Ok,
            block_id: Some("b2".into()),
            item_id: Some(id.into()),
            start: None,
            end: None,
        },
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn kept_questions_are_the_stored_ones_and_a_change_keeps_what_the_model_does_not_write() {
    let raw = RawBlockRevision {
        title: "".into(),
        instructions: "".into(),
        items: vec![
            keep(0),
            change("Q2", "Did the neighbors like the idea?"),
            keep(2),
        ],
        picture_actions: vec![],
        scaffolds: vec![],
        words: vec![],
        glossary: vec![],
        reply: "已把第 5 題改簡單。".into(),
    };
    let (m, problems) = run(&raw, &Scope::from("改簡單", &[], false));
    assert!(problems.is_empty(), "{problems:?}");
    assert!(m.changed);
    let old = block();
    assert_eq!(m.block.items[0], old.items[0], "byte for byte");
    assert_eq!(m.block.items[2], old.items[2]);
    let q2 = &m.block.items[1];
    assert_eq!(q2.id, "b2-i2", "same id");
    assert_eq!(q2.prompt, "Did the neighbors like the idea?");
    assert_eq!(q2.hint, "hint b2-i2", "the hint stays");
    assert_eq!(q2.origin, Origin::Ai);
    assert_eq!(
        m.block.teacher_notes, "keep me",
        "fields it never sees stay"
    );
    assert_eq!(m.block.title, old.title);
    let c = changes(&old, &m.block);
    assert_eq!(
        c.items.iter().map(|x| x.change).collect::<Vec<_>>(),
        ["kept", "modified", "kept"]
    );
}

fn revision_with(items: Vec<RawRevisedItem>) -> RawBlockRevision {
    RawBlockRevision {
        title: "".into(),
        instructions: "".into(),
        items,
        picture_actions: vec![],
        scaffolds: vec![],
        words: vec![],
        glossary: vec![],
        reply: "好了。".into(),
    }
}

const FRAME: &str = "Hello, everyone. My answer is ___ because ___. Thank you.";

#[test]
fn asks_for_frames_and_frames_ok() {
    for text in [
        "加句型框架",
        "每題加句首",
        "Add sentence starters",
        "add a FRAME",
    ] {
        assert!(asks_for_frames(text), "{text}");
    }
    assert!(!asks_for_frames("題目改簡單一點"));
    let b = block();
    assert!(
        !b.items.iter().any(|i| !i.frame.trim().is_empty())
            && !b.scaffolds.iter().any(|s| s.kind == KIND_FRAMES),
        "the test block has no frames"
    );
    assert!(!frames_ok(false, &b, &[]));
    assert!(
        frames_ok(true, &b, &[]),
        "the worksheet was made with frames"
    );
    assert!(
        frames_ok(false, &b, &["加句首"]),
        "the teacher asks for them"
    );
    let mut with_box = block();
    with_box.scaffolds.push(scaffold("s1", KIND_FRAMES, false));
    assert!(
        frames_ok(false, &with_box, &[]),
        "the block has a 句型框架 box"
    );
}

#[test]
fn a_question_frame_is_added_changed_kept_or_removed_by_what_the_model_writes() {
    let with = |source: &str, frame: &str| {
        let mut it = change(source, "Did the neighbors like the idea?");
        it.frame = frame.into();
        it
    };
    let scope = Scope::from("加句型框架", &[], false);
    // A frame for a question that has none.
    let raw = revision_with(vec![keep(0), with("Q2", FRAME), keep(2)]);
    let (m, problems) = run(&raw, &scope);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(m.block.items[1].frame, FRAME);
    assert_eq!(
        m.block.items[0].frame, "",
        "kept questions are the stored ones"
    );

    // Changing the prompt and writing nothing keeps the frame it had.
    let mut old = block();
    old.items[1].frame = FRAME.to_string();
    let (m, _) = run_on(
        &old,
        &revision_with(vec![keep(0), with("Q2", ""), keep(2)]),
        &scope,
    );
    assert_eq!(m.block.items[1].frame, FRAME);

    // "(none)" takes it away.
    let (m, _) = run_on(
        &old,
        &revision_with(vec![keep(0), with("Q2", FRAME_REMOVE), keep(2)]),
        &scope,
    );
    assert_eq!(m.block.items[1].frame, "");
    assert!(m.changed);

    // Something that is not a frame is not taken; the question keeps its own.
    let (m, _) = run_on(
        &old,
        &revision_with(vec![keep(0), with("Q2", "Just answer it."), keep(2)]),
        &scope,
    );
    assert_eq!(m.block.items[1].frame, FRAME);
    assert!(
        m.failed.iter().any(|f| f.contains("句型框架")),
        "{:?}",
        m.failed
    );

    // Every question may have a frame (issue #272): a 是非題 takes the one it is given, and
    // a question that becomes one keeps the frame it had.
    let mut tf = change("Q2", "The neighbors liked the idea.");
    tf.answer_format = "是非題".into();
    tf.options = vec!["True".into(), "False".into()];
    tf.answer = "False".into();
    tf.frame =
        "Hi, everyone. I think the sentence is ___ because ___. Thanks for listening.".into();
    let (m, problems) = run(&revision_with(vec![keep(0), tf.clone(), keep(2)]), &scope);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        m.block.items[1]
            .answer_format
            .as_ref()
            .map(AnswerFormat::as_str),
        Some("是非題")
    );
    assert!(m.block.items[1].frame.starts_with("Hi, everyone."));
    tf.frame = String::new();
    let (m, _) = run_on(&old, &revision_with(vec![keep(0), tf, keep(2)]), &scope);
    assert_eq!(
        m.block.items[1]
            .answer_format
            .as_ref()
            .map(AnswerFormat::as_str),
        Some("是非題")
    );
    assert_eq!(m.block.items[1].frame, FRAME);
}

#[test]
fn a_revision_adds_no_frames_the_teacher_left_out() {
    let with = |source: &str, frame: &str| {
        let mut it = change(source, "Did the neighbors like the idea?");
        it.frame = frame.into();
        it
    };
    let scope = Scope::from("改簡單一點", &[], false);
    let old = block();
    // The teacher left frames out and this block has none: the frame the model wrote is not
    // taken, and nothing is reported.
    let (m, problems) = run_on_with(
        &old,
        &revision_with(vec![keep(0), with("Q2", FRAME), keep(2)]),
        &scope,
        false,
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(m.block.items[1].frame, "");
    assert!(
        !m.failed.iter().any(|f| f.contains("句型框架")),
        "{:?}",
        m.failed
    );
    // A new question gets no frame either, and nothing is reported about it.
    let mut new = change("new", "What would you do?");
    new.frame = FRAME.to_string();
    let (m, _) = run_on_with(
        &old,
        &revision_with(vec![keep(0), keep(1), keep(2), new]),
        &scope,
        false,
    );
    assert_eq!(m.block.items[3].frame, "");
    assert!(
        !m.failed.iter().any(|f| f.contains("句型框架")),
        "{:?}",
        m.failed
    );
    // Frames wanted: the same change takes the frame.
    let (m, _) = run_on_with(
        &old,
        &revision_with(vec![keep(0), with("Q2", FRAME), keep(2)]),
        &scope,
        true,
    );
    assert_eq!(m.block.items[1].frame, FRAME);
    // A block that already has a frame takes the new one, frames not wanted or not.
    let mut old = block();
    old.items[1].frame = FRAME.to_string();
    let (m, _) = run_on_with(
        &old,
        &revision_with(vec![
            keep(0),
            with(
                "Q2",
                "Hi, everyone. My answer is ___. Thanks for listening.",
            ),
            keep(2),
        ]),
        &scope,
        false,
    );
    assert_eq!(
        m.block.items[1].frame,
        "Hi, everyone. My answer is ___. Thanks for listening."
    );
}

#[test]
fn a_note_on_one_question_keeps_the_others_whatever_the_model_wrote() {
    let raw = RawBlockRevision {
        title: "New title".into(),
        instructions: "".into(),
        // Q3 first, Q1 changed, Q2 changed, Q3 left out entirely, one new question.
        items: vec![
            change("Q1", "Touched one?"),
            change("Q2", "Did the neighbors like the idea?"),
            change("new", "What would you do?"),
        ],
        picture_actions: vec![],
        scaffolds: vec![],
        words: vec![],
        glossary: vec![],
        reply: "ok".into(),
    };
    let scope = Scope::from("", &[note_on("b2-i2")], false);
    let (m, _) = run(&raw, &scope);
    let old = block();
    assert_eq!(m.block.title, old.title, "only Q2 may change");
    assert_eq!(m.block.items[0], old.items[0]);
    assert_eq!(m.block.items[1].prompt, "Did the neighbors like the idea?");
    assert_eq!(
        m.block.items[2].prompt, "What would you do?",
        "a new one follows Q2"
    );
    assert_eq!(m.block.items[2].id, "b2-p7n1");
    assert_eq!(
        m.block.items[3], old.items[2],
        "left out but not in scope: kept"
    );
    // Opened up, a question left out is removed.
    let (m, _) = run(&raw, &Scope::from("", &[note_on("b2-i2")], true));
    assert_eq!(m.block.items.len(), 3);
    assert_eq!(m.block.title, "New title");
    let c = changes(&old, &m.block);
    assert_eq!(
        c.items
            .iter()
            .map(|x| (x.id.as_str(), x.change))
            .collect::<Vec<_>>(),
        [
            ("b2-i1", "modified"),
            ("b2-i2", "modified"),
            ("b2-p7n1", "new"),
            ("b2-i3", "removed")
        ]
    );
}

#[test]
fn a_change_that_fails_the_checks_keeps_the_question_and_is_retried() {
    let mut bad = change("Q2", "Did the neighbors like it?");
    bad.answer_format = "連連看".into();
    let raw = RawBlockRevision {
        title: "".into(),
        instructions: "".into(),
        items: vec![keep(0), bad, keep(2)],
        picture_actions: vec![],
        scaffolds: vec![],
        words: vec![],
        glossary: vec![],
        reply: "已修改。".into(),
    };
    let (m, problems) = run(&raw, &Scope::from("x", &[], false));
    assert!(!problems.is_empty());
    assert!(!m.changed);
    assert_eq!(m.block, block());
    assert_eq!(m.failed, ["第 5 題的修改"]);
    // A copy that changes nothing is not a change either.
    let same = RawRevisedItem {
        frame: String::new(),
        source: "Q1".into(),
        keep: false,
        answer_format: "簡答題".into(),
        prompt: " Why did Mrs. Lin put out the stand? ".into(),
        options: Vec::new(),
        answer: "To help people.".into(),
        bloom: "remember".into(),
    };
    let mut b = block();
    b.items[0].bloom = Some(Bloom::Remember);
    let raw = RawBlockRevision {
        title: "".into(),
        instructions: "".into(),
        items: vec![same, keep(1), keep(2)],
        picture_actions: vec![],
        scaffolds: vec![],
        words: vec![],
        glossary: vec![],
        reply: "".into(),
    };
    let (m, _) = run_on(&b, &raw, &Scope::from("x", &[], false));
    assert_eq!(m.block.items[0], b.items[0]);
    assert!(!m.changed);
}

#[test]
fn the_schema_writes_keep_before_the_question_and_the_reply_last() {
    let s = schema(3, 12, "b2", &[], 0, &Extras::default());
    let keys: Vec<&String> = s["properties"].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "title",
            "instructions",
            "items",
            "scaffolds",
            "words",
            "glossary",
            "picture_actions",
            "reply"
        ]
    );
    let item = &s["properties"]["items"]["items"];
    let keys: Vec<&String> = item["properties"].as_object().unwrap().keys().collect();
    assert_eq!(&keys[..2], ["source", "keep"]);
    assert_eq!(
        item["properties"]["source"]["enum"],
        json!(["Q1", "Q2", "Q3", "new"])
    );
    assert_eq!(s["properties"]["items"]["maxItems"], 12);
    assert_eq!(s["properties"]["reply"]["maxLength"], REPLY_CHARS);
    assert_eq!(max_items(20), 26);
    assert!(max_tokens(12) >= 2500);
}

// ------------------------------------------------ scaffolds, word table, Glossary

fn scaffold(id: &str, kind: &str, procedural: bool) -> Scaffold {
    Scaffold {
        id: id.into(),
        kind_type: if procedural {
            ScaffoldType::Procedural
        } else {
            ScaffoldType::Verbal
        },
        kind: kind.into(),
        content: if procedural {
            String::new()
        } else {
            "The first event is ___.".into()
        },
        steps: if procedural {
            vec!["Read.".into(), "Underline.".into()]
        } else {
            Vec::new()
        },
        levels: vec![Level::Standard],
        origin: Origin::Ai,
        ..Scaffold::default()
    }
}

fn rich_block() -> Block {
    Block {
        scaffolds: vec![
            scaffold("s1", KIND_STEPS, true),
            scaffold("s2", KIND_FRAMES, false),
        ],
        vocabulary: vec![
            Vocab {
                word: "signal words".into(),
                definition: "提示詞".into(),
                task_word: true,
                ..Vocab::default()
            },
            Vocab {
                word: "umbrella".into(),
                level: Some(2),
                definition: "雨傘".into(),
                ..Vocab::default()
            },
        ],
        glosses: vec![Gloss {
            word: "abandon".into(),
            meaning_zh: "放棄".into(),
            levels: vec![Level::Standard],
            ..Gloss::default()
        }],
        ..block()
    }
}

fn all_kept() -> Vec<RawRevisedItem> {
    vec![keep(0), keep(1), keep(2)]
}

fn scaffold_edit(source: &str, action: &str, content: &str, steps: &[&str]) -> RawScaffoldEdit {
    RawScaffoldEdit {
        source: source.into(),
        action: action.into(),
        kind: KIND_FRAMES.into(),
        content: content.into(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

fn word_edit(source: &str, action: &str, word: &str, meaning: &str) -> RawWordEdit {
    RawWordEdit {
        source: source.into(),
        action: action.into(),
        word: word.into(),
        meaning: meaning.into(),
    }
}

fn lex() -> Lexicon {
    use crate::vocabulary::LexiconRow;
    Lexicon::new(
        "test",
        [LexiconRow {
            word: "umbrella".into(),
            level: Some(3),
            pos: "n.".into(),
            kind: "word".into(),
            appendix_category: String::new(),
        }],
    )
}

fn run_extras(raw: &RawBlockRevision, scope: &Scope) -> (Merged, Vec<String>) {
    let old = rich_block();
    let paragraphs = [Paragraph {
        id: "p1".into(),
        text: "Mrs. Lin put an umbrella stand outside her shop. People used the umbrellas.".into(),
    }];
    let lexicon = lex();
    let section = SectionCtx {
        passage: &paragraphs[0].text,
        item_count: 12,
        needs_external: false,
        tables_asked: false,
        english_tables: false,
        objectives: &[],
    };
    let taken: HashSet<String> = old.items.iter().map(|i| i.id.clone()).collect();
    merge(
        raw,
        &MergeCtx {
            old: &old,
            scope,
            section: &section,
            levels: &[Level::Standard],
            block_bloom: None,
            taken: &taken,
            new_prefix: "b2-p7",
            printed: &HashMap::new(),
            max_items: 12,
            lexicon: Some(&lexicon),
            paragraphs: &paragraphs,
            frames_ok: true,
        },
    )
}

fn open() -> Scope {
    Scope::from("改", &[], false)
}

fn raw_with(
    scaffolds: Vec<RawScaffoldEdit>,
    words: Vec<RawWordEdit>,
    glossary: Vec<RawGlossEdit>,
    reply: &str,
) -> RawBlockRevision {
    RawBlockRevision {
        title: String::new(),
        instructions: String::new(),
        items: all_kept(),
        scaffolds,
        words,
        glossary,
        picture_actions: vec![],
        reply: reply.into(),
    }
}

#[test]
fn removing_every_row_removes_the_word_table_and_nothing_else() {
    let raw = raw_with(
        vec![],
        vec![
            word_edit("W1", "remove", "", ""),
            word_edit("W2", "remove", "", ""),
        ],
        vec![],
        "已刪除字詞表。",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(problems.is_empty(), "{problems:?}");
    assert!(m.changed);
    assert!(m.block.vocabulary.is_empty());
    let old = rich_block();
    assert_eq!(
        m.block.vocabulary_removed, old.vocabulary,
        "the rows are kept so 恢復字詞表 can bring them back"
    );
    assert_eq!(m.block.scaffolds, old.scaffolds);
    assert_eq!(m.block.glosses, old.glosses);
    assert_eq!(m.block.items, old.items);
    let c = changes(&old, &m.block);
    assert_eq!(
        c.extras
            .iter()
            .map(|e| (e.group, e.label.as_str(), e.change))
            .collect::<Vec<_>>(),
        [
            ("word", "signal words", "removed"),
            ("word", "umbrella", "removed")
        ]
    );
}

#[test]
fn what_the_model_does_not_list_stays_and_a_closed_scope_keeps_everything() {
    let raw = raw_with(vec![], vec![], vec![], "沒有要改的。");
    let (m, _) = run_extras(&raw, &open());
    assert!(!m.changed);
    assert_eq!(m.block, rich_block());
    // Notes on one question: the model's removals are not taken.
    let raw = raw_with(
        vec![scaffold_edit("S1", "remove", "", &[])],
        vec![word_edit("W2", "remove", "", "")],
        vec![RawGlossEdit {
            source: "G1".into(),
            action: "remove".into(),
        }],
        "ok",
    );
    let (m, _) = run_extras(&raw, &Scope::from("", &[note_on("b2-i2")], false));
    assert_eq!(m.block, rich_block());
    assert!(!m.changed);
}

#[test]
fn a_sentence_frame_and_steps_are_edited_in_place() {
    let raw = raw_with(
        vec![
            scaffold_edit("S1", "change", "", &["Read twice.", " ", "Underline."]),
            scaffold_edit("S2", "change", "The opening event is ___.", &[]),
        ],
        vec![],
        vec![],
        "已改。",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(problems.is_empty(), "{problems:?}");
    let s = &m.block.scaffolds;
    assert_eq!(s[0].steps, ["Read twice.", "Underline."], "blank steps go");
    assert_eq!(s[0].id, "s1");
    assert_eq!(s[1].content, "The opening event is ___.");
    assert_eq!((s[1].kind.as_str(), s[1].origin), (KIND_FRAMES, Origin::Ai));
    assert_eq!(s[1].levels, [Level::Standard]);
    // A copy that changes nothing is no change; an empty text is refused and retried.
    let same = raw_with(
        vec![scaffold_edit(
            "S2",
            "change",
            "The first event is ___.",
            &[],
        )],
        vec![],
        vec![],
        "",
    );
    assert!(!run_extras(&same, &open()).0.changed);
    let empty = raw_with(
        vec![
            scaffold_edit("S2", "change", "  ", &[]),
            scaffold_edit("S1", "change", "", &[]),
        ],
        vec![],
        vec![],
        "",
    );
    let (m, problems) = run_extras(&empty, &open());
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(m.block, rich_block());
    assert_eq!(m.failed, ["鷹架 S1的修改", "鷹架 S2的修改"]);
}

#[test]
fn a_new_scaffold_has_a_known_kind_and_the_worksheets_versions() {
    let raw = raw_with(
        vec![
            scaffold_edit("new", "change", "I think ___ because ___.", &[]),
            RawScaffoldEdit {
                kind: "不存在的種類".into(),
                ..scaffold_edit("new", "change", "x", &[])
            },
        ],
        vec![],
        vec![],
        "加了。",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert_eq!(m.block.scaffolds.len(), 3);
    let added = &m.block.scaffolds[2];
    assert_eq!(added.id, "b2-p7s1");
    assert_eq!(added.kind_type, ScaffoldType::Verbal);
    assert_eq!(added.levels, [Level::Standard]);
    assert_eq!(added.origin, Origin::Ai);
    assert!(!added.auto);
    assert_eq!(
        problems.len(),
        1,
        "the unknown kind is sent back: {problems:?}"
    );
}

#[test]
fn a_word_is_added_only_when_it_is_in_the_text_and_its_level_is_the_lists() {
    let raw = raw_with(
        vec![],
        vec![
            word_edit("new", "change", "stand", "攤位"),
            word_edit("new", "change", "zebra", "斑馬"),
            word_edit("new", "change", "Umbrella", "傘"),
            word_edit("new", "change", "shop", " "),
            word_edit("new", "change", "sh0p", "店"),
        ],
        vec![],
        "加了。",
    );
    let (m, problems) = run_extras(&raw, &open());
    let words: Vec<&str> = m.block.vocabulary.iter().map(|v| v.word.as_str()).collect();
    assert_eq!(words, ["signal words", "umbrella", "stand"]);
    let stand = &m.block.vocabulary[2];
    assert_eq!(stand.definition, "攤位");
    assert_eq!(stand.paragraph_id.as_deref(), Some("p1"));
    assert!(stand.context.contains("umbrella stand"));
    assert_eq!(
        stand.level, None,
        "not in the word list: unknown, not the model's guess"
    );
    assert!(!stand.task_word);
    assert_eq!(problems.len(), 4, "{problems:?}");
    // A word of the list gets the list's level.
    let raw = raw_with(
        vec![],
        vec![
            word_edit("W2", "remove", "", ""),
            word_edit("new", "change", "umbrellas", "雨傘（多個）"),
        ],
        vec![],
        "",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(m.block.vocabulary[1].word, "umbrellas");
    assert_eq!(m.block.vocabulary[1].level, Some(3));
}

#[test]
fn the_hint_of_a_task_word_is_the_codes_and_a_meaning_may_be_changed_but_not_emptied() {
    let raw = raw_with(
        vec![],
        vec![
            word_edit("W1", "change", "", "我亂寫的"),
            word_edit("W2", "change", "", "有遮雨功能的傘"),
        ],
        vec![],
        "",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(problems.is_empty());
    assert_eq!(m.block.vocabulary[0].definition, "提示詞");
    assert_eq!(m.block.vocabulary[1].definition, "有遮雨功能的傘");
    assert_eq!(m.block.vocabulary[1].level, Some(2), "level untouched");
    let raw = raw_with(vec![], vec![word_edit("W2", "change", "", "")], vec![], "");
    let (m, problems) = run_extras(&raw, &open());
    assert_eq!(problems.len(), 1);
    assert_eq!(m.block.vocabulary, rich_block().vocabulary);
}

#[test]
fn the_glossary_can_only_lose_entries() {
    let raw = raw_with(
        vec![],
        vec![],
        vec![RawGlossEdit {
            source: "G1".into(),
            action: "remove".into(),
        }],
        "已刪除。",
    );
    let (m, _) = run_extras(&raw, &open());
    assert!(m.block.glosses.is_empty());
    let c = changes(&rich_block(), &m.block);
    assert_eq!(c.extras[0].group, "gloss");
    assert_eq!(c.extras[0].change, "removed");
}

#[test]
fn a_reply_that_says_a_part_is_missing_while_it_is_there_is_wrong() {
    let b = rich_block();
    let says = |r: &str| false_absences(r, &b);
    assert_eq!(
        says("目前這一區沒有單字表格；請問您希望刪除或改成其他題型的是哪一題？"),
        ["字詞表"]
    );
    assert_eq!(says("這一區沒有字詞表。"), ["字詞表"]);
    assert_eq!(says("找不到任何鷹架。"), ["鷹架"]);
    assert_eq!(says("找不到句型框架，所以沒改。"), ["句型框架"]);
    assert_eq!(says("There is no word table in this block."), ["字詞表"]);
    assert_eq!(says("這一區沒有 Glossary。"), ["Glossary"]);
    // True statements, and statements about what was done, are not claims.
    assert!(says("已刪除單字表格。").is_empty());
    assert!(says("沒有改動鷹架，只刪除了字詞表。").is_empty());
    assert!(
        says("這一區沒有引導問題。").is_empty(),
        "it really has none"
    );
    assert!(says("沒有題目需要修改；請問要改哪一題？").is_empty());
    // A block that has none may say so.
    let bare = block();
    assert!(false_absences("這一區沒有單字表格。", &bare).is_empty());
}

#[test]
fn a_false_claim_is_a_problem_and_the_reply_is_not_shown() {
    let raw = raw_with(
        vec![],
        vec![],
        vec![],
        "目前這一區沒有單字表格；請問您希望刪除哪一題？",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(m.false_claim);
    assert!(m.reply.is_empty());
    assert!(!m.changed);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("回覆說這一區沒有字詞表")),
        "{problems:?}"
    );
    // Once the table is gone the same sentence is no longer a claim about what is there.
    let raw = raw_with(
        vec![],
        vec![
            word_edit("W1", "remove", "", ""),
            word_edit("W2", "remove", "", ""),
        ],
        vec![],
        "已刪除，現在這一區沒有單字表格了。",
    );
    let (m, problems) = run_extras(&raw, &open());
    assert!(!m.false_claim, "{problems:?}");
    assert!(problems.is_empty());
    assert!(m.reply.contains("沒有單字表格"));
}

#[test]
fn the_schema_has_the_three_arrays_with_codes_and_actions() {
    let extras = Extras::of(&rich_block());
    let s = schema(3, 12, "b2", &[], 0, &extras);
    let props = s["properties"].as_object().unwrap();
    let keys: Vec<&String> = props.keys().collect();
    assert_eq!(
        keys,
        [
            "title",
            "instructions",
            "items",
            "scaffolds",
            "words",
            "glossary",
            "picture_actions",
            "reply"
        ]
    );
    let sc = &props["scaffolds"]["items"]["properties"];
    assert_eq!(sc["source"]["enum"], json!(["S1", "S2", "new"]));
    assert_eq!(sc["action"]["enum"], json!(["keep", "change", "remove"]));
    assert!(sc["kind"]["enum"]
        .as_array()
        .unwrap()
        .contains(&json!(KIND_FRAMES)));
    assert_eq!(
        props["words"]["items"]["properties"]["source"]["enum"],
        json!(["W1", "W2", "new"])
    );
    let g = &props["glossary"];
    assert_eq!(g["items"]["properties"]["source"]["enum"], json!(["G1"]));
    assert_eq!(g["maxItems"], 1);
    // No Glossary: still a valid enum, and nothing may be listed.
    let none = schema(3, 12, "b2", &[], 0, &Extras::of(&block()));
    assert_eq!(none["properties"]["glossary"]["maxItems"], 0);
    assert!(extras.tokens() > Extras::default().tokens());
}
