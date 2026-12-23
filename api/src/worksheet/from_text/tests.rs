use super::*;
use crate::worksheet::{Block, Level, Origin, MAX_BLOCKS};

fn q(prompt: &str, options: &[&str], format: &'static str) -> Question {
    Question {
        prompt: prompt.into(),
        options: options.iter().map(|o| o.to_string()).collect(),
        format,
    }
}

fn short(prompt: &str) -> Question {
    q(prompt, &[], FMT_SHORT)
}

#[track_caller]
fn read(text: &str, instructions: &str, questions: &[Question]) {
    let found = from_text(text);
    assert_eq!(found.instructions, instructions, "{text}");
    assert_eq!(found.questions, questions, "{text}");
}

#[track_caller]
fn kept(text: &str) {
    read(text, text, &[]);
}

#[test]
fn numbered_lines_are_questions() {
    for [a, b] in [
        ["1. Who is Ben?", "2. Where is he?"],
        ["1．Who is Ben?", "2．Where is he?"],
        ["1、Who is Ben?", "2、Where is he?"],
        ["1) Who is Ben?", "2) Where is he?"],
        ["(1) Who is Ben?", "(2) Where is he?"],
        ["（１）Who is Ben?", "（２）Where is he?"],
        ["Q1. Who is Ben?", "Q2. Where is he?"],
        ["Q1: Who is Ben?", "Q2: Where is he?"],
        ["(   ) 1. Who is Ben?", "(   ) 2. Where is he?"],
        ["____ 1. Who is Ben?", "____ 2. Where is he?"],
        ["① Who is Ben?", "② Where is he?"],
        ["❶ Who is Ben?", "❷ Where is he?"],
        ["⑴ Who is Ben?", "⑵ Where is he?"],
    ] {
        read(
            &format!("Reading\nAnswer the questions.\n{a}\n{b}"),
            "Reading\nAnswer the questions.",
            &[short("Who is Ben?"), short("Where is he?")],
        );
    }
    // Drafts number across parts, and a line after a question belongs to it.
    read(
        "7. Why did they laugh?\nGive one reason.\n8. Who came?",
        "",
        &[
            short("Why did they laugh? Give one reason."),
            short("Who came?"),
        ],
    );
    // A number out of order, or a list of another style, stays inside the question.
    read(
        "1. Put these in order:\n(1) rain\n(2) sun\n2. Why?\n5. Because.",
        "",
        &[
            short("Put these in order: (1) rain (2) sun"),
            short("Why? 5. Because."),
        ],
    );
    // A lone numbered heading over its own list gives way to the list.
    read(
        "1. Answer.\n(1) Who?\n(2) Why?",
        "1. Answer.",
        &[short("Who?"), short("Why?")],
    );
}

#[test]
fn numbers_that_mark_nothing_are_left_alone() {
    kept("Reading\n3.5 million people live there.\n4.2 million moved.");
    kept("Reading\n1999. The shop opened.\n2000. It closed.");
    kept("① Read the story.");
    kept("1. Reading\nRead the story.");
}

#[test]
fn choices_become_options() {
    let pets = &["cat", "dog", "pig"];
    for text in [
        "1. Which pet?\n(A) cat\n(B) dog\n(C) pig",
        "1. Which pet?\n（A）cat\n（B）dog\n（C）pig",
        "1. Which pet?\nA. cat\nB. dog\nC. pig",
        "1. Which pet?\nA) cat\nB) dog\nC) pig",
        "1. Which pet?\n(A) cat (B) dog (C) pig",
        "1. Which pet? (A) cat (B) dog (C) pig",
        "1. Which pet?\nA. cat  B. dog\nC. pig",
    ] {
        read(text, "", &[q("Which pet?", pets, FMT_CHOICE)]);
    }
    read(
        "1. Ben ____ a dog. (A) has (B) have",
        "",
        &[q("Ben ____ a dog.", &["has", "have"], FMT_CHOICE)],
    );
    // One letter, letters out of order and letters inside a sentence are not choices.
    read("1. Why?\nA. rain", "", &[short("Why? A. rain")]);
    read(
        "1. Why?\nA. rain\nC. sun",
        "",
        &[short("Why? A. rain C. sun")],
    );
    read(
        "1. Can you match (A) and (B)?",
        "",
        &[short("Can you match (A) and (B)?")],
    );
    read(
        "1. Walk to point A. Then walk to point B. How far?",
        "",
        &[short("Walk to point A. Then walk to point B. How far?")],
    );
}

#[test]
fn true_or_false_only_when_the_task_says_so() {
    let options = &["True", "False"];
    for heading in ["True or False", "Write T/F.", "T or F", "是非題"] {
        read(
            &format!("{heading}\n(   ) 1. Ben is a boy.\n2. Ben has a dog. ______"),
            heading,
            &[
                q("Ben is a boy.", options, FMT_TRUE_FALSE),
                q("Ben has a dog.", options, FMT_TRUE_FALSE),
            ],
        );
    }
    read(
        "1. Is it true?\n2. Ben is a boy.",
        "",
        &[short("Is it true?"), short("Ben is a boy.")],
    );
}

#[test]
fn blanks_in_a_sentence_and_room_to_answer() {
    read(
        "1. Ben lives in a ____.\n2. 他住在＿＿。\n3. My pet is ______",
        "",
        &[
            q("Ben lives in a ____.", &[], FMT_BLANK),
            q("他住在＿＿。", &[], FMT_BLANK),
            q("My pet is ______", &[], FMT_BLANK),
        ],
    );
    read(
        "1. Who is Ben? ________\n2. Why?\n__________\n3. Write about your pet. ______",
        "",
        &[
            short("Who is Ben?"),
            short("Why?"),
            short("Write about your pet."),
        ],
    );
    read("1. Why?\n答：______", "", &[short("Why? 答：______")]);
    // Numbered lines to write on are not questions.
    read(
        "Writing\nWrite three sentences about your pet.\n1. ______\n2. ______",
        "Writing",
        &[short("Write three sentences about your pet.")],
    );
}

#[test]
fn a_short_task_that_asks_is_one_question() {
    for (heading, ask) in [
        ("Writing", "Write 3 sentences about your pet."),
        ("Exit ticket", "What did you learn today?"),
        ("Talk", "Explain why the neighbors helped."),
        ("三、寫作", "寫三句話介紹你的寵物。"),
        ("討論", "請說明鄰居為什麼幫忙。"),
        ("Read the story.", "Retell the story to your partner."),
    ] {
        read(&format!("{heading}\n{ask}"), heading, &[short(ask)]);
        read(ask, "", &[short(ask)]);
    }
    read(
        "Fill in.\nThe shop has ______ umbrellas.",
        "Fill in.",
        &[q("The shop has ______ umbrellas.", &[], FMT_BLANK)],
    );
    read(
        "C. Draw your favorite pet.",
        "",
        &[short("C. Draw your favorite pet.")],
    );
}

#[test]
fn what_is_no_question_stays_as_it_is() {
    kept("Read the story.");
    kept("Read and mark the clues.");
    kept("Discussion");
    kept("❸ Write.\nI like cats.");
    kept("Lesson 3 Worksheet\nName: ________ Class: ____");
    kept("Content objective\nStudents explain why the neighbors helped.");
    kept("Learning objectives\n1. Explain why the neighbors helped.\n2. Compare reasons.");
    kept("Today\n1. I can name pets.\n2. I can say what owners do.");
    kept("Word bank\numbrella, neighbor, shop");
    kept("Vocabulary\n1. umbrella 雨傘\n2. neighbor 鄰居");
    kept("Reading\nA woman put an umbrella outside her shop. Her neighbors left more umbrellas.");
    let paragraph = "The woman put an umbrella outside her shop. ".repeat(6);
    kept(&format!("1. {paragraph}\n2. {paragraph}"));
    // Too long to be one question.
    kept(&format!("Story\n{paragraph}{paragraph}Why?"));
}

#[test]
fn tables_are_never_run_together() {
    // A numbered row, and rows after a question: the block is not split.
    kept("Match.\n1. cat | a. milk\n2. dog | b. bone");
    kept("1. Who came?\n2. Why did they laugh?\nWho | What\nMrs. Lin | a stand");
    kept("Chart\nWho | What?\nMrs. Lin | ______");
    // A table before the questions stays in the instructions.
    read(
        "Who | What\nMrs. Lin | a stand\n1. Who came?",
        "Who | What\nMrs. Lin | a stand",
        &[short("Who came?")],
    );
}

#[test]
fn no_word_the_teacher_wrote_is_lost() {
    // Question numbers, choice letters and underscores are the only things taken out.
    let marker = regex(
        r"^(?:Q?\d{1,2}[.:)、]|[(（]\d{1,2}[)）]|[①②③④]|[(（]?[A-H][.)）]|[_＿]+|[(（]|[)）])$",
    );
    let texts = [
        "B. Reading\nRead, then answer.\n1. Who put out the stand?\nA. Mrs. Lin\nB. Her son\nC. A neighbor\n2. Why did the neighbors laugh? ______",
        "True or False\n( ) 1. Ben is a boy.\n( ) 2. Kim has a dog. ______\nThink about it.",
        "1. Which pet? (A) a small cat (B) a big dog\nAsk your partner too.\n2. Ben has a ____.\n________\nShare it.",
        "Writing\nWrite 3 sentences about your pet.\n1. ______\n2. ______\nUse because.",
        "① Who is Ben?\n答：________\n② Where does he live?",
        "Exit ticket\nWrite one thing you learned.",
    ];
    for text in texts {
        let found = from_text(text);
        assert!(!found.questions.is_empty(), "{text}");
        let mut out = found.instructions.clone();
        for q in &found.questions {
            out.push_str(&format!(" {} {}", q.prompt, q.options.join(" ")));
        }
        for word in text.split_whitespace().filter(|w| !marker.is_match(w)) {
            let word = word.trim_end_matches('_');
            assert!(out.contains(word), "{word} of {text:?} in {out:?}");
        }
    }
}

fn block(text: &str) -> Block {
    Block {
        id: "b1".into(),
        instructions: text.into(),
        enabled: true,
        origin: Origin::Teacher,
        ..Block::default()
    }
}

/// A block made: its id, instructions and questions.
type Made = (String, String, Vec<Question>);

/// What a block of `text` becomes.
fn cut(text: &str) -> Vec<Made> {
    split(vec![block(text)], &[Level::Standard])
        .into_iter()
        .map(|b| {
            let questions = b
                .items
                .iter()
                .map(|i| {
                    let format = i.answer_format.as_ref().map_or("", |f| f.as_str());
                    let format = [FMT_CHOICE, FMT_TRUE_FALSE, FMT_BLANK, FMT_SHORT]
                        .into_iter()
                        .find(|f| *f == format)
                        .expect("a format of from_text");
                    let options: Vec<&str> = i.options.iter().map(String::as_str).collect();
                    q(&i.prompt, &options, format)
                })
                .collect();
            (b.id, b.instructions, questions)
        })
        .collect()
}

fn part(id: &str, instructions: &str, questions: &[Question]) -> Made {
    (id.into(), instructions.into(), questions.to_vec())
}

// Drafts as teachers paste them; each entry is one draft block (cut at empty lines).
const STEPS: [&str; 2] = [
    "Part A. Read and share\n1. Read the story again.\n2. Underline the key words.\n3. Tell your partner what you found.",
    "Part B. Answer\n1. Why did Mrs. Lin buy umbrellas?\n2. What did the neighbors say?",
];
const WRAPPED: &str = "一、選擇題\n1. Who helped the student get to the exam?\n(A) A stranger who was waiting\nat the station\n(B) His teacher\n(C) Mrs. Lin\n2. Where was the stand?\na. near the station\nb. in the school\nc. at home";
const RESTART: &str = "Choose the best answer.\n1. Who is kind?\n(A) Tom (B) Mrs. Lin (C) Ben\n2. Where is she?\n(A) home (B) station (C) school\nTrue or False\n1. She sold umbrellas.\n2. The neighbors laughed.";
const ZH: &str = "第一部分 閱讀理解\n(   ) 1. 林太太為什麼準備雨傘？\n(A) 賺錢 (B) 幫助別人 (C) 好玩\n(   ) 2. 誰留下紙條？\n(A) 學生 (B) 老師 (C) 鄰居\n第二部分 填空\n3. People could ______ an umbrella for free.\n4. She ______ them to bring it back.\n第三部分 寫作\n請寫三句話說明你會不會還傘，並說出理由。";
const BANK: [&str; 2] = [
    "Vocabulary\nWord bank: borrow, trust, stranger, note\n1. You can ______ my pen.\n2. I ______ my best friend.",
    "Exit ticket\nWhat did you learn today?",
];
const DIALOG: [&str; 2] = [
    "Role play\nA: Can I borrow an umbrella?\nB: Sure. Please bring it back.",
    "Reflection\nWould you return the umbrella? Why or why not?\n_______________________\n_______________________",
];

#[test]
fn pasted_drafts_are_read_part_by_part() {
    assert_eq!(cut(STEPS[0]), [part("b1", STEPS[0], &[])]);
    let answers = [
        short("Why did Mrs. Lin buy umbrellas?"),
        short("What did the neighbors say?"),
    ];
    assert_eq!(cut(STEPS[1]), [part("b1", "Part B. Answer", &answers)]);
    let helped = [
        "A stranger who was waiting at the station",
        "His teacher",
        "Mrs. Lin",
    ];
    let stand = ["near the station", "in the school", "at home"];
    assert_eq!(
        cut(WRAPPED),
        [part(
            "b1",
            "一、選擇題",
            &[
                q(
                    "Who helped the student get to the exam?",
                    &helped,
                    FMT_CHOICE
                ),
                q("Where was the stand?", &stand, FMT_CHOICE),
            ]
        )]
    );
    let truth = &["True", "False"];
    assert_eq!(
        cut(RESTART),
        [
            part(
                "b1",
                "Choose the best answer.",
                &[
                    q("Who is kind?", &["Tom", "Mrs. Lin", "Ben"], FMT_CHOICE),
                    q("Where is she?", &["home", "station", "school"], FMT_CHOICE),
                ]
            ),
            part(
                "b1-2",
                "True or False",
                &[
                    q("She sold umbrellas.", truth, FMT_TRUE_FALSE),
                    q("The neighbors laughed.", truth, FMT_TRUE_FALSE),
                ]
            ),
        ]
    );
    let why = ["賺錢", "幫助別人", "好玩"];
    let who = ["學生", "老師", "鄰居"];
    assert_eq!(
        cut(ZH),
        [
            part(
                "b1",
                "第一部分 閱讀理解",
                &[
                    q("林太太為什麼準備雨傘？", &why, FMT_CHOICE),
                    q("誰留下紙條？", &who, FMT_CHOICE),
                ]
            ),
            part(
                "b1-2",
                "第二部分 填空",
                &[
                    q("People could ______ an umbrella for free.", &[], FMT_BLANK),
                    q("She ______ them to bring it back.", &[], FMT_BLANK),
                ]
            ),
            part(
                "b1-3",
                "第三部分 寫作",
                &[short("請寫三句話說明你會不會還傘，並說出理由。")]
            ),
        ]
    );
    assert_eq!(
        cut(BANK[0]),
        [part(
            "b1",
            "Vocabulary\nWord bank: borrow, trust, stranger, note",
            &[
                q("You can ______ my pen.", &[], FMT_BLANK),
                q("I ______ my best friend.", &[], FMT_BLANK),
            ]
        )]
    );
    let learned = [short("What did you learn today?")];
    assert_eq!(cut(BANK[1]), [part("b1", "Exit ticket", &learned)]);
    assert_eq!(cut(DIALOG[0]), [part("b1", DIALOG[0], &[])]);
    let back = [short("Would you return the umbrella? Why or why not?")];
    assert_eq!(cut(DIALOG[1]), [part("b1", "Reflection", &back)]);
}

#[test]
fn a_part_starts_only_at_a_task_or_a_restart() {
    // Steps inside a task open none, and headings stay with what follows them.
    assert_eq!(cut("1. Who?\nStep 2\n2. Why?").len(), 1);
    assert_eq!(cut("Part A\nTask 1\n1. Who?\n2. Why?").len(), 1);
    // Without a question the block is not cut.
    assert_eq!(cut("Warm-up\nLook.\nReading\nRead it.").len(), 1);
    // A restart without a heading of its own starts at the 「1.」.
    assert_eq!(
        cut("1. Who?\n2. Why?\n1. When?"),
        [
            part("b1", "", &[short("Who?"), short("Why?")]),
            part("b1-2", "", &[short("When?")]),
        ]
    );
    // A list of another style inside a question is no restart.
    assert_eq!(cut("1. Order:\n(1) a\n2. Then:\n(1) b").len(), 1);
}

#[test]
fn numbered_steps_stay_instructions() {
    kept("1. Read the story.\n2. Write three sentences.");
    kept("1. 讀課文。\n2. 圈出生字。");
    // No verb of procedure, a question or a blank: questions.
    for text in [
        "1. Write about your pet.\n2. Explain your choice.",
        "1. Find the main idea.\n2. Explain why it matters.",
        "1. Read the title.\n2. Who is it about?",
        "1. Read and fill: a ____.\n2. Circle it.",
        "1. Read it.\n2. The story is sad.",
    ] {
        assert_eq!(from_text(text).questions.len(), 2, "{text}");
    }
}

#[test]
fn wrapped_and_small_letter_choices() {
    for text in [
        "1. Who?\n(a) a man\nat home\n(b) a boy",
        "1. Who?\na) a man\nat home\nb) a boy",
        "1. Who?\n(a) a man\nat home (b) a boy",
    ] {
        read(
            text,
            "",
            &[q("Who?", &["a man at home", "a boy"], FMT_CHOICE)],
        );
    }
    // In lower case it goes on with the last choice; a closing line goes to the question.
    read(
        "1. Who?\n(A) Ben\n(B) the man\nat home",
        "",
        &[q("Who?", &["Ben", "the man at home"], FMT_CHOICE)],
    );
    read(
        "1. Who?\n(A) Ben\n(B) Kim\nTell why.",
        "",
        &[q("Who? Tell why.", &["Ben", "Kim"], FMT_CHOICE)],
    );
    for text in [
        "1. Name a pet, e.g. a cat. Why?",
        "1. Is it 8 a.m. or p.m. now?",
        "1. What is it, i.e. who?",
    ] {
        assert_eq!(from_text(text).questions[0].format, FMT_SHORT, "{text}");
    }
}

#[test]
fn a_dialogue_or_a_long_task_is_not_one_question() {
    kept("Talk\nTom: Is this yours?\nMrs. Lin: Yes.");
    kept("對話\n甲：你好嗎？\n乙：很好。");
    kept("Think\nWho?\nWhere?\nWhen?\nWhy?");
    let one = from_text("Think\nNote: be brief.\nWho came?");
    assert_eq!(one.questions.len(), 1);
}

#[test]
fn cutting_loses_no_word() {
    let marker = regex(r"^(?:\d{1,2}[.]|[(（]?[A-Ha-h][.)）]|[_＿]+|[(（]|[)）])$");
    let drafts = [
        STEPS[0], STEPS[1], WRAPPED, RESTART, ZH, BANK[0], BANK[1], DIALOG[0], DIALOG[1],
    ];
    for text in drafts {
        let mut out = String::new();
        for (_, instructions, questions) in cut(text) {
            out.push_str(&format!(" {instructions}"));
            for q in questions {
                out.push_str(&format!(" {} {}", q.prompt, q.options.join(" ")));
            }
        }
        for word in text.split_whitespace().filter(|w| !marker.is_match(w)) {
            assert!(out.contains(word), "{word} of {text:?} in {out:?}");
        }
    }
}

#[test]
fn blocks_get_stable_ids_and_stay_within_the_most_a_worksheet_holds() {
    let blocks = vec![block("1. Who?\n2. Why?")];
    let made = split(blocks.clone(), &[Level::Standard]);
    assert_eq!(made, split(blocks, &[Level::Standard]));
    let ids: Vec<&str> = made[0].items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["b1-q1", "b1-q2"]);
    assert!(made[0].items.iter().all(|i| i.levels == [Level::Standard]
        && i.origin == Origin::Teacher
        && i.answer.is_empty()
        && i.bloom.is_none()));
    let made = split(vec![block("1. Who?\n1. Why?")], &[Level::Standard]);
    assert_eq!(made[1].items[0].id, "b1-2-q1");
    assert!(made[1].enabled);
    // A full worksheet: the block is neither cut nor read.
    let full: Vec<Block> = (0..MAX_BLOCKS)
        .map(|i| Block {
            id: format!("b{}", i + 1),
            ..block("1. Who?\n1. Why?")
        })
        .collect();
    assert_eq!(split(full.clone(), &[Level::Standard]), full);
}
