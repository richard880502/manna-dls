//! Invented papers only.

use super::matching::{search, Found};
use super::papers::{self, Paper, Row};
use super::units::{units, Unit};
use super::*;
use crate::lesson_text::Paragraph;
use crate::worksheet::examples::query::parts;
use crate::worksheet::ExampleKind;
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
             About 3 people shared one. He found out that the roof leaked badly. Few would 4 it.",
            Some("3-4"),
        ),
        ("3. (A) carry (B) waste (C) paint (D) sell", Some("3-4")),
        ("4. (A) lend (B) mend (C) bend (D) send", Some("3-4")),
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
            "People would __3__ the umbrella every day. (A) carry (B) waste (C) paint (D) sell",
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
    let marked: Vec<_> = parts(&hit.text, &hit.ranges)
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
            "The baker would __11__ the bread before sunrise. (A) knead (B) freeze (C) paint (D) count",
        ),
        (
            "melt",
            "第 12 題",
            "Her helper chose to __12__ the trays and then __13__ the floor. (A) scrub (B) bend (C) sing (D) melt",
        ),
        (
            "cloud",
            "第 14 題",
            "After that they rested by the __14__. (A) window (B) river (C) letter (D) cloud",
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
fn a_run_lists_so_many_and_counts_the_rest() {
    let list: Vec<String> = (0..27)
        .map(|i| format!("Lantern number {i} of group{i} glows{i} very softly{i} tonight{i}."))
        .collect();
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    let asked = Asked::Words(vec!["lantern".into(), "kite".into()]);
    let out = scan(
        vec![row(1, "114 統測試題", "統測英文", plain(&list))],
        None,
        &asked,
    );
    assert_eq!((out[0].hits.len(), out[0].more), (MOST_HITS, 3));
    assert!(out[1].hits.is_empty());
    let none = scan(Vec::new(), None, &Asked::Pattern("found that".into()));
    assert_eq!(none[0].message.as_deref(), Some(MSG_NO_PAPERS));
}

#[test]
fn a_pattern_stays_inside_one_sentence_of_a_question() {
    let options = "(A) Did it rain? (B) I like tea. (C) At noon. (D) By bus.";
    let list = [
        format!("1. Amy: Your kitten is so tiny! Ben: ____________ Amy: That's good to hear. {options}"),
        format!("2. Amy: The soup is so hot Ben: ____________ Amy: That is why I waited. {options}"),
        "3. Mr. Lin's coat was so thick and ____ that he wore it to bed. (A) warm (B) late (C) loud (D) rare".to_string(),
        "4. We ran home. The rain was so heavy that the ____ closed. (A) shop (B) song (C) snow (D) spoon".to_string(),
    ];
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    let papers = paper(1, "114 統測試題", &list);
    let found = pattern(&papers, "so + adj. + that + S + V");
    let numbers: Vec<&str> = found.iter().map(|f| f.no.as_str()).collect();
    assert_eq!(numbers, ["第 3 題", "第 4 題"]);
    let marked: Vec<_> = parts(&found[1].text, &found[1].ranges)
        .into_iter()
        .filter(|p| p.hit)
        .map(|p| p.text)
        .collect();
    assert_eq!(marked, ["so", "that"]);
    assert_eq!(pattern(&papers, "tiny … good").len(), 0);
}

/// A 統測 Word paper as it is stored: underlined gaps as underscores, a number alone before its
/// options, 「ˉ」 after each question, 題組 marked with a triangle.
fn group_word() -> Vec<Paragraph> {
    let list = [
        "Ⅰ. 字彙題：第1至2題，請選出最適當的答案。",
        "1. The painter used ______ to cover the old wall.",
        "(A) brushes",
        "(B) ladders",
        "(C) buckets",
        "(D) rollers",
        "ˉ",
        "Ⅱ. 對話題：第2題，請依對話內容選出答案。",
        "2. Amy: The library closes early today. Ben: ______.",
        "(A) Sure",
        "(B) Never",
        "(C) Maybe",
        "(D) Sorry",
        "ˉ",
        "Ⅲ. 綜合測驗：第21至24題。",
        "▲ 下篇短文共有4個空格，為第21 － 24題，請依短文文意，選出最適當的答案。",
        "The smallest bird in our garden weighs 21 grams in winter. Every morning it __21__ \
         for seeds under the frost. It can __22__ a whole hedge in minutes. Children __23__ \
         it from the window, and nobody dares to __24__ its nest.",
        "21.",
        "(A) hunts",
        "(B) sleeps",
        "(C) melts",
        "(D) prints",
        "ˉ",
        "22.",
        "(A) cross",
        "(B) paint",
        "(C) sell",
        "(D) fold",
        "ˉ",
        "23.",
        "(A) watch",
        "(B) boil",
        "(C) lend",
        "(D) type",
        "ˉ",
        "24.",
        "(A) disturb",
        "(B) borrow",
        "(C) explain",
        "(D) deliver",
        "ˉ",
        "Ⅳ. 閱讀測驗：第29至30題。",
        "▲ 閱讀下文，回答第29 － 30題",
        "The night market opens at six. About 29 stalls sell noodles, and the oldest of them \
         has served the street for 30 years without a single break.",
        "29. What do the stalls sell?",
        "(A) Noodles",
        "(B) Shoes",
        "(C) Maps",
        "(D) Lamps",
        "ˉ",
        "30. How long has the oldest stall been there?",
        "(A) One year",
        "(B) Two years",
        "(C) Six years",
        "(D) Thirty years",
    ];
    plain(&list)
}

#[test]
fn a_tongce_word_paper_reads_its_gaps_and_groups() {
    let papers = papers::read(vec![row(1, "114統測_英文_試題", "統測英文", group_word())]);
    let one = |word: &str| {
        let found = words(&papers, word);
        assert_eq!(found.len(), 1, "{word}: {:?}", texts(&found));
        (found[0].text.clone(), found[0].no.clone(), found[0].blank)
    };
    assert_eq!(
        one("cover").0,
        "The painter used ______ to cover the old wall. (A) brushes (B) ladders (C) buckets \
         (D) rollers"
    );
    assert_eq!(
        one("seeds"),
        (
            "Every morning it __21__ for seeds under the frost. (A) hunts (B) sleeps (C) melts \
             (D) prints"
                .to_string(),
            "第 21 題".to_string(),
            false
        )
    );
    assert!(one("hedge").0.starts_with("It can __22__ a whole hedge"));
    assert!(one("disturb").0.contains("__23__ it from the window"));
    // 「21 grams」 is a count, and a reading passage has no gaps.
    assert_eq!(
        one("grams").0,
        "The smallest bird in our garden weighs 21 grams in winter."
    );
    let stall = words(&papers, "stall");
    assert!(
        stall.iter().all(|f| !f.text.contains("__")),
        "{:?}",
        texts(&stall)
    );
    assert!(texts(&words(&papers, "market")).contains(&"The night market opens at six."));
}

#[test]
fn an_ocr_copy_is_read_only_when_it_is_the_only_one() {
    let ocr = |list: Vec<Paragraph>| Row {
        text_source: "ocr".to_string(),
        ..row(2, "114統測_英文_試題", "統測英文", list)
    };
    let scanned = plain(&["The painter used to cover the old wall with rollers."]);
    let both = papers::read(vec![
        row(1, "114統測_英文_試題", "統測英文", group_word()),
        ocr(scanned.clone()),
    ]);
    assert_eq!(both.iter().map(|p| p.material_id).collect::<Vec<_>>(), [1]);
    assert_eq!(papers::read(vec![ocr(scanned)]).len(), 1);
}

#[test]
fn the_two_tongce_papers_are_told_apart() {
    let body = |end: &str| plain(&[&format!("1. The ferry leaves the {end} at noon every day.")]);
    let papers = papers::read(vec![
        row(1, "114統測_英文_試題", "統測英文", body("harbour")),
        row(
            2,
            "114統測_外語群英語類專二_試題",
            "統測英文",
            body("harbour"),
        ),
    ]);
    let found = words(&papers, "ferry");
    let labels: Vec<&str> = found
        .iter()
        .map(|f| papers[f.paper].label.as_str())
        .collect();
    assert_eq!(labels, ["114 統測", "114 統測外語群"]);
}

/// A 學測 PDF's lines, page by page: headers differ on odd and even pages, gaps lost their lines.
fn gsat_pdf() -> Vec<Paragraph> {
    let odd = |n: u32| format!("第 {n} 頁 114年學測 共 11 頁 英文考科");
    let even = |n: u32| {
        vec![
            format!("- {} - 請記得在答題卷簽名欄位以正楷簽全名", n / 2),
            format!("114年學測 第 {n} 頁 英文考科 共 11 頁"),
        ]
    };
    let mut pages: Vec<Vec<String>> = vec![vec!["作答注意事項".into()]];
    let line = |s: &str| s.to_string();
    pages.push(
        [
            even(2),
            vec![
                line("第壹部分、選擇題"),
                line("1. If you put a ______ on the table, it rolls. (A) ball (B) book (C) cup (D) hat"),
                line("第 11 至 14 題為題組"),
                line("Old sailors had the idea that 11 rapidly around the"),
            ],
        ]
        .concat(),
    );
    pages.push(vec![
        odd(3),
        line("island would bring rain. The clouds were almost, 12 , touching"),
        line("the hills, and boats had to avoid 13 . The keeper of the light"),
    ]);
    pages.push(
        [
            even(4),
            vec![
                line("often 14 them for hours."),
                line("11. (A) sailing (B) singing (C) eating (D) reading"),
                line("12. (A) nearly (B) barely (C) loudly (D) sweetly"),
                line("13. (A) rocks (B) songs (C) letters (D) seeds"),
                line("14. (A) watched (B) baked (C) sold (D) drew"),
                line("第 31 至 32 題為題組"),
            ],
        ]
        .concat(),
    );
    pages.push(vec![
        odd(5),
        line("Some hotels are built of ice and close in spring, costing a lot. 31"),
        line("Guests still come from far away to sleep in them for one night. 32 Their"),
        line("rooms shine blue when the lamps are lit after dark."),
    ]);
    pages.push(
        [
            even(6),
            vec![
                line("(A) The builders start again with fresh snow every winter."),
                line("(B) Warm blankets and fur covers are handed to every visitor."),
                line("(C) Summer visitors swim in the lake behind the village."),
                line("(D) The nearest station is two hours away by sled."),
            ],
        ]
        .concat(),
    );
    pages.push(vec![
        odd(7),
        line("2. The end of the paper is near. (A) a (B) b (C) c (D) d"),
    ]);
    pages
        .iter()
        .enumerate()
        .flat_map(|(i, lines)| {
            lines.iter().map(move |text| Paragraph {
                id: String::new(),
                no: 0,
                text: text.clone(),
                page: Some(i as i32 + 1),
                group: None,
                front: false,
            })
        })
        .collect()
}

#[test]
fn a_gsat_pdf_loses_its_headers_and_shows_its_gaps() {
    let papers = papers::read(vec![row(1, "114學測英文_試題", "學測英文", gsat_pdf())]);
    let first = |word: &str| {
        let found = words(&papers, word);
        assert!(!found.is_empty(), "{word}");
        found[0].text.clone()
    };
    assert_eq!(
        first("sailors"),
        "Old sailors had the idea that __11__ rapidly around the island would bring rain. \
         (A) sailing (B) singing (C) eating (D) reading"
    );
    assert!(first("clouds").starts_with("The clouds were almost, __12__, touching the hills"));
    assert!(first("boats").contains("avoid __13__."));
    assert!(first("keeper").starts_with("The keeper of the light often __14__ them"));
    // 篇章結構: a gap that stands for a sentence is left out.
    assert_eq!(
        first("hotels"),
        "Some hotels are built of ice and close in spring, costing a lot."
    );
    assert_eq!(
        first("shine"),
        "Their rooms shine blue when the lamps are lit after dark."
    );
    assert_eq!(
        first("blankets"),
        "Warm blankets and fur covers are handed to every visitor."
    );
}
