//! Invented papers only.

use super::matching::{search, Found, Query};
use super::papers::{self, Paper, Row};
use super::units::{units, Unit};
use super::*;
use crate::lesson_text::Paragraph;
use sqlx::types::Json;

fn paragraphs(list: &[(&str, Option<&str>)]) -> Vec<Paragraph> {
    list.iter()
        .enumerate()
        .map(|(i, (text, group))| Paragraph {
            id: format!("p{i}"),
            no: i as i32 + 1,
            text: text.to_string(),
            page: None,
            group: group.map(str::to_string),
            front: false,
        })
        .collect()
}

fn plain(list: &[&str]) -> Vec<Paragraph> {
    paragraphs(&list.iter().map(|t| (*t, None)).collect::<Vec<_>>())
}

fn row(id: i64, title: &str, category: &str, list: Vec<Paragraph>) -> Row {
    Row {
        id,
        title: title.to_string(),
        filename: None,
        tags: Vec::new(),
        category: category.to_string(),
        paragraphs: Json(list),
        text_source: "file".to_string(),
    }
}

fn paper(id: i64, title: &str, list: &[&str]) -> Vec<Paper> {
    papers::read(vec![row(id, title, "統測英文", plain(list))])
}

fn texts(found: &[Found]) -> Vec<&str> {
    found.iter().map(|f| f.text.as_str()).collect()
}

fn words(papers: &[Paper], word: &str) -> Vec<Found> {
    search(papers, &Query::word(word))
}

fn pattern(papers: &[Paper], pattern: &str) -> Vec<Found> {
    search(papers, &Query::pattern(pattern, None).unwrap())
}

/// A rebuilt PDF: cover, heading, a question with a number, a cloze 題組.
fn pdf_paper() -> Vec<Paragraph> {
    let mut list = paragraphs(&[
        ("考試時間：80 分鐘，請勿浪費作答時間。", None),
        ("第壹部分、選擇題", None),
        (
            "1. Please do not ____ water in the kitchen. (A) waste (B) drink (C) boil (D) sell",
            None,
        ),
        (
            "2. The wasteful habits of the city worry many people. (A) Yes (B) No (C) Maybe (D) Never",
            None,
        ),
        ("第 3 至 4 題為題組", Some("3-4")),
        (
            "Farmers found that rain was rare. People would 3 the umbrella every day. \
             About 3 people shared one. He found out that the roof leaked badly.",
            Some("3-4"),
        ),
        (
            "3. (A) carry (B) waste (C) paint (D) sell",
            Some("3-4"),
        ),
    ]);
    list[0].front = true;
    list
}

#[test]
fn a_rebuilt_pdf_gives_questions_sentences_and_gaps() {
    let papers = papers::read(vec![row(1, "114年統測英文試題", "統測英文", pdf_paper())]);
    assert_eq!(papers[0].label, "114 統測");
    let found = words(&papers, "waste");
    assert_eq!(
        texts(&found),
        [
            "Please do not ____ water in the kitchen. (A) waste (B) drink (C) boil (D) sell",
            "People would 3 the umbrella every day. (A) carry (B) waste (C) paint (D) sell",
            "The wasteful habits of the city worry many people.",
        ],
        "the word itself before its family"
    );
    assert_eq!(found[0].kind, ExampleKind::Question);
    assert_eq!(
        (found[0].no.as_str(), found[2].no.as_str()),
        ("第 1 題", "第 2 題")
    );
    let found = words(&papers, "umbrella");
    assert_eq!(found.len(), 1, "the question has the passage's sentence");
    assert_eq!(found[0].no, "第 3 題");
    assert_eq!(found[0].kind, ExampleKind::Question);
    assert!(!words(&papers, "share")[0].blank, "3 people is a count");
}

#[test]
fn a_pattern_keeps_its_words_together() {
    let papers = paper(
        1,
        "114 統測試題",
        &[
            "He found out that the roof leaked badly.",
            "She found that the roof leaked badly.",
            "You should not cause a fire here.",
            "He is not only tall but also very strong.",
            "It was so hot that we stayed home.",
            "He was so he said that he left.",
            "They founded that school a century ago.",
        ],
    );
    assert_eq!(
        texts(&pattern(&papers, "found that")),
        ["She found that the roof leaked badly."]
    );
    assert_eq!(
        texts(&pattern(&papers, "not only … but also …")),
        ["He is not only tall but also very strong."]
    );
    assert_eq!(
        texts(&pattern(&papers, "so + adj. + that + S + V")),
        ["It was so hot that we stayed home."]
    );
    let hit = &pattern(&papers, "found that")[0];
    let marked: Vec<_> = matching::parts(&hit.text, &hit.ranges)
        .into_iter()
        .filter(|p| p.hit)
        .map(|p| p.text)
        .collect();
    assert_eq!(marked, ["found", "that"]);
    assert!(Query::pattern("S + V + O", None).is_none());
}

#[test]
fn a_word_paper_without_numbers_keeps_stems_and_options_together() {
    let list = units(&plain(&[
        "一、詞彙題",
        "The old man decided to ____ his bicycle.",
        "(A) repair (B) eat (C) sing (D) melt",
        "Which word fits the picture best?",
        "(A) lantern",
        "(B) ladder",
        "(C) lesson",
        "(D) lemon",
        "Mike: I lost my ticket at the station.",
        "Read the story below and answer the questions about the harbour town that was built long ago by the sea.",
        "(A) one (B) two (C) three (D) four",
        "(A) five (B) six (C) seven (D) eight",
        "參考答案",
        "1. A 2. B",
    ]));
    let questions: Vec<&str> = list
        .iter()
        .filter_map(|u| match u {
            Unit::Question { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        questions,
        [
            "The old man decided to ____ his bicycle. (A) repair (B) eat (C) sing (D) melt",
            "Which word fits the picture best? (A) lantern (B) ladder (C) lesson (D) lemon",
            "(A) one (B) two (C) three (D) four",
            "(A) five (B) six (C) seven (D) eight",
        ]
    );
    let papers = paper(
        2,
        "113 統測試卷",
        &["Mike: I lost my ticket at the station."],
    );
    assert_eq!(
        texts(&words(&papers, "ticket")),
        ["I lost my ticket at the station."]
    );
}

#[test]
fn an_older_upload_is_rebuilt_first() {
    // Wrapped lines with no structure at all.
    let list = plain(&[
        "1. The museum opens at\nnine in the morning. (A) Yes (B) No (C) So (D) Or",
        "2. A kind stranger returned my wallet. (A) Yes (B) No (C) So (D) Or",
        "3. We planted tomatoes behind the house. (A) Yes (B) No (C) So (D) Or",
        "4. The choir practises on Fridays. (A) Yes (B) No (C) So (D) Or",
        "5. My cousin collects old stamps. (A) Yes (B) No (C) So (D) Or",
    ]);
    let papers = papers::read(vec![row(3, "112 學測英文", "學測英文", list)]);
    assert_eq!(papers[0].label, "112 學測");
    let found = words(&papers, "museum");
    assert_eq!(texts(&found), ["The museum opens at nine in the morning."]);
    assert_eq!(found[0].no, "第 1 題");
}

#[test]
fn a_stem_may_have_brackets_of_its_own() {
    let papers = paper(
        1,
        "114 統測試題",
        &["1. The museum (built in 1920) opens at nine. (A) a (B) b (C) c (D) d"],
    );
    assert_eq!(
        texts(&words(&papers, "museum")),
        ["The museum (built in 1920) opens at nine."]
    );
}

/// A cloze 題組 as a rebuilt PDF has it: a gap alone, two in one sentence, one at its end.
fn cloze_pdf() -> Vec<Paragraph> {
    paragraphs(&[
        ("第 11 至 14 題為題組", Some("11-14")),
        (
            "The baker would 11 the bread before sunrise. Her helper chose to 12 the trays \
             and then 13 the floor. After that they rested by the 14 .",
            Some("11-14"),
        ),
        (
            "11. (A) knead (B) freeze (C) paint (D) count",
            Some("11-14"),
        ),
        ("12. (A) scrub (B) bend (C) sing (D) melt", Some("11-14")),
        ("13. (A) mop (B) fold (C) read (D) plant", Some("11-14")),
        (
            "14. (A) window (B) river (C) letter (D) cloud",
            Some("11-14"),
        ),
    ])
}

/// Its Word copy: no question numbers.
fn cloze_word() -> Vec<Paragraph> {
    plain(&[
        "第 11 至 14 題為題組",
        "The baker would 11 the bread before sunrise. Her helper chose to 12 the trays \
         and then 13 the floor. After that they rested by the 14 .",
        "(A) knead (B) freeze (C) paint (D) count",
        "(A) scrub (B) bend (C) sing (D) melt",
        "(A) mop (B) fold (C) read (D) plant",
        "(A) window (B) river (C) letter (D) cloud",
    ])
}

#[test]
fn a_cloze_question_gets_its_sentence_and_both_copies_are_one_hit() {
    let papers = papers::read(vec![
        row(1, "114 統測試題", "統測英文", cloze_word()),
        row(2, "114 統測試卷", "統測英文", cloze_pdf()),
    ]);
    for (word, no, text) in [
        (
            "bread",
            "第 11 題",
            "The baker would 11 the bread before sunrise. (A) knead (B) freeze (C) paint (D) count",
        ),
        (
            "melt",
            "第 12 題",
            "Her helper chose to 12 the trays and then 13 the floor. (A) scrub (B) bend (C) sing (D) melt",
        ),
        (
            "cloud",
            "第 14 題",
            "After that they rested by the 14 . (A) window (B) river (C) letter (D) cloud",
        ),
    ] {
        let found = words(&papers, word);
        assert_eq!(texts(&found), [text], "{word}");
        assert_eq!(found[0].no, no);
        let (stem, options) = crate::worksheet::split_options(&found[0].text).unwrap();
        assert!(text.starts_with(stem) && options.len() == 4);
    }
    // Two gaps of one sentence are two questions.
    let found = words(&papers, "helper");
    assert_eq!(found.len(), 2, "{:?}", texts(&found));
    assert!(found.iter().all(|f| f.kind == ExampleKind::Question));
    // The numberless copy alone names them by the gaps.
    let alone = papers::read(vec![row(1, "114 統測試題", "統測英文", cloze_word())]);
    assert_eq!(words(&alone, "plant")[0].no, "第 13 題");
}

#[test]
fn a_set_that_cannot_be_placed_stays_as_it_is() {
    // Two gaps, one set: which one is not to be told.
    let papers = papers::read(vec![row(
        1,
        "114 統測試題",
        "統測英文",
        plain(&[
            "第 5 至 6 題為題組",
            "The tailor would 5 the cloth and 6 the thread.",
            "(A) cut (B) eat (C) sing (D) melt",
        ]),
    )]);
    assert_eq!(
        texts(&words(&papers, "melt")),
        ["(A) cut (B) eat (C) sing (D) melt"]
    );
}

#[test]
fn a_bank_gives_its_sentences_and_otherwise_stays_whole() {
    let papers = paper(
        1,
        "114 學測試題",
        &[
            "第 31 至 32 題為題組",
            "Bees are busy in spring. 31 They return at dusk. 32",
            "(A) The hive hums with quiet work all day.",
            "(B) Gardeners plant clover near the fence.",
            "(C) A keeper wears a veil for safety.",
            "(D) Honey tastes of the flowers around it.",
            "(E) Winter is a time of long rest.",
            "(F) lantern (G) ladder (H) lesson (I) lemon (J) nectar",
        ],
    );
    let hive = words(&papers, "hive");
    assert_eq!(texts(&hive), ["The hive hums with quiet work all day."]);
    assert_eq!(hive[0].kind, ExampleKind::Sentence);
    assert_eq!(
        texts(&pattern(&papers, "a time of")),
        ["Winter is a time of long rest."]
    );
    let bank = words(&papers, "nectar");
    assert_eq!(bank[0].kind, ExampleKind::Question);
    assert!(bank[0].text.starts_with("(A) The hive") && bank[0].text.ends_with("(J) nectar"));
}

#[test]
fn the_typed_words_of_a_pattern_come_first() {
    let papers = paper(
        1,
        "114 統測試題",
        &[
            "You will find that the soil is dry.",
            "We found that the soil was wet.",
        ],
    );
    assert_eq!(
        texts(&pattern(&papers, "found that")),
        [
            "We found that the soil was wet.",
            "You will find that the soil is dry."
        ]
    );
}

#[test]
fn ligatures_are_read_as_their_letters() {
    let pdf = paragraphs(&[(
        "At \u{FB01}rst the pup\u{AD}pet show was di\u{FB03}cult to\u{200B} follow.",
        None,
    )]);
    let papers = papers::read(vec![
        row(1, "114 統測試題", "統測英文", pdf),
        row(
            2,
            "114 統測試卷",
            "統測英文",
            plain(&["At first the puppet show was difficult to follow."]),
        ),
    ]);
    for word in ["first", "difficult", "puppet"] {
        assert_eq!(
            texts(&words(&papers, word)),
            ["At first the puppet show was difficult to follow."],
            "{word}"
        );
    }
}

#[test]
fn only_papers_with_a_year_are_searched() {
    let body = || plain(&["The museum opens at nine in the morning."]);
    let read = |title: &str| papers::read(vec![row(1, title, "學測英文", body())]).len();
    for title in [
        "114 學測英文試題答案",
        "114 學測詞彙試題",
        "114 學測試題解析",
        "114 學測參考試卷",
        "114 學測考試說明",
        "114 學習指引",
        "學測英文試題",
        "114 學測英文",
    ] {
        assert_eq!(read(title), 0, "{title}");
    }
    assert_eq!(read("114 學測英文試題"), 1);
    let dated = plain(&["114 學年度", "The museum opens at nine in the morning."]);
    let found = papers::read(vec![row(1, "英文試題", "學測英文", dated)]);
    assert_eq!(found[0].year, 114);
}

#[test]
fn each_sentence_stands_once() {
    let mut papers = paper(
        1,
        "114 統測試題",
        &["The small museum near the old harbour opens at nine every single morning."],
    );
    papers.extend(paper(
        2,
        "114 統測試卷",
        &[
            "1. The small museum near the old harbour opens at nine every single morning! (A) a (B) b (C) c (D) d",
            "The small museum near the old port opens at nine every single morning.",
        ],
    ));
    let found = words(&papers, "museum");
    assert_eq!(found.len(), 1, "{:?}", texts(&found));
    assert_eq!((found[0].paper, found[0].no.as_str()), (1, "第 1 題"));
}

#[test]
fn a_run_lists_eight_and_counts_the_rest() {
    let list: Vec<String> = (0..11)
        .map(|i| format!("Lantern number {i} of group{i} glows{i} very softly{i} tonight{i}."))
        .collect();
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    let papers = paper(1, "114 統測試題", &list);
    let out = run(
        &papers,
        &Asked::Words(vec!["lantern".into(), "kite".into()]),
        None,
    );
    assert_eq!((out.groups[0].hits.len(), out.groups[0].more), (8, 3));
    assert!(out.groups[1].hits.is_empty());
    let none = run(&[], &Asked::Pattern("found that".into()), None);
    assert_eq!(none.message.as_deref(), Some(MSG_NO_PAPERS));
}
