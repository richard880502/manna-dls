//! A small file of the bundled file's own shape, and what the bundled file has for ordinary
//! words.

use super::*;
use crate::vocabulary::LexiconRow;
use crate::worksheet::checks::phrases::gapped;

/// Sentences without the words looked for: how common a word is counts against them.
const OTHERS: [&str; 24] = [
    "The sun is up.",
    "Rain fell all day.",
    "He likes tea.",
    "Birds sing early.",
    "We walked home.",
    "The door is open.",
    "She reads a lot.",
    "They live nearby.",
    "It was cold.",
    "The cat sleeps.",
    "Ann plays chess.",
    "Snow is white.",
    "The bus was late.",
    "He laughed loudly.",
    "We ate lunch.",
    "The sea is blue.",
    "A dog barked.",
    "She sings well.",
    "The room is dark.",
    "They left early.",
    "He works hard.",
    "Winter is long.",
    "The road is wet.",
    "We need milk.",
];

/// Tatoeba's sentences, each a text of its own.
fn corpus(sentences: &[&str]) -> Corpus {
    let lines: Vec<String> = (1..)
        .zip(sentences.iter().chain(&OTHERS))
        .map(|(id, s)| format!("T\t{id}\tCK\t0\t{s}"))
        .collect();
    Corpus::parse(&lines.join("\n"))
}

fn lexicon() -> Lexicon {
    let words = [
        "time", "life", "take", "teaching", "food", "storm", "cave", "town", "empty", "bag",
    ];
    let row = |w: &str| LexiconRow {
        word: w.to_string(),
        level: Some(1),
        pos: "n.".to_string(),
        kind: "base".to_string(),
        appendix_category: String::new(),
    };
    Lexicon::new("T", words.into_iter().map(row))
}

/// The phrases of `word`, without the sentences whose keys are `hidden`.
fn forms(corpus: &Corpus, word: &str, hidden: &[&str]) -> Vec<String> {
    let hidden = hidden.iter().map(|k| k.to_string()).collect();
    let ranked = corpus.ranked(word, Some(&lexicon()), &corpus.numbers(&hidden));
    ranked.into_iter().map(|r| r.form).collect()
}

#[test]
fn a_phrase_is_what_three_texts_have_in_a_form_to_use_again() {
    let c = corpus(&[
        "Don't waste my time.",
        "She wasted her time there.",
        "You are wasting your time!",
        "We waste food, water and more.",
        "They waste food.",
    ]);
    assert_eq!(forms(&c, "waste", &[]), ["waste one's time"]);
    // Without one of the three it is no phrase, and a hidden sentence is as good as gone.
    assert_eq!(forms(&c, "waste", &["tatoeba:2"]), Vec::<String>::new());
    let best = c
        .phrase("waste", Some(&lexicon()), &HashSet::new())
        .unwrap();
    // The sentence that has it as the list does, with its source.
    assert_eq!(best.example.text, "Don't waste my time.");
    assert_eq!(best.example.mark(), "（CK, Tatoeba #1, CC BY 2.0 FR）");
    assert_eq!(best.example.key, "tatoeba:1");
}

#[test]
fn sentences_of_one_document_are_one_text() {
    let document =
        "G\tgum\tGUM_news_x\tPipes\tWikinews\thttps://en.wikinews.org/wiki/P\tCC BY 2.5\n\
                    S\t0\tThey waste time.\nS\t0\tWe waste time.\nS\t0\tPeople waste time.\n";
    let others: String = (1..)
        .zip(OTHERS)
        .map(|(id, s)| format!("T\t{id}\tCK\t0\t{s}\n"))
        .collect();
    let c = Corpus::parse(&format!("{others}{document}"));
    assert!(forms(&c, "waste", &[]).is_empty());
}

#[test]
fn marks_names_and_rare_words_end_a_string() {
    for sentences in [
        [
            "Waste, time is.",
            "We waste. Time flies.",
            "No waste (time).",
        ],
        ["We waste Time.", "They waste Time.", "You waste Time."],
        [
            "We waste 3 time.",
            "They waste 5 time.",
            "You waste 7 time.",
        ],
        // Not in the word list.
        ["We waste gruel.", "They waste gruel.", "You waste gruel."],
        // Nothing beside it that says anything.
        ["They waste the.", "We waste him.", "You waste it."],
    ] {
        let found = forms(&corpus(&sentences), "waste", &[]);
        assert!(found.is_empty(), "{sentences:?}: {found:?}");
    }
}

#[test]
fn the_form_is_the_one_a_student_can_use() {
    let one = |word: &str, sentences: &[&str]| forms(&corpus(sentences), word, &[]).remove(0);
    // Mostly part of a longer one, and 「himself」 is anyone.
    let devoted = [
        "He devoted himself to teaching.",
        "She devotes herself to Tom.",
        "They devote themselves to Ann.",
    ];
    assert_eq!(one("devote", &devoted), "devote oneself to");
    let caves = [
        "Tom explored the cave.",
        "Ann explored the cave.",
        "They explored the cave.",
    ];
    assert_eq!(one("explore", &caves), "explore the cave");
    let towns = [
        "The town was surrounded by Ann.",
        "It is surrounded by Tom.",
        "He was surrounded by Bob.",
    ];
    assert_eq!(one("surround", &towns), "be surrounded by");
    let care = [
        "We take care of him.",
        "I take care of Ann.",
        "They take care of the bag.",
    ];
    assert_eq!(one("care", &care), "take care of");
    // A phrase may be what is taught.
    let bags = [
        "I take care of the bag.",
        "She took care of the bag.",
        "Ann takes care of a bag.",
    ];
    assert_eq!(one("take care of", &bags), "take care of the bag");
}

#[test]
fn half_a_noun_and_who_does_it_are_no_phrase() {
    let half = [
        "Replace the empty bag.",
        "I replace the empty bag.",
        "They replace the empty bag now.",
    ];
    assert_eq!(
        forms(&corpus(&half), "replace", &[]),
        ["replace the empty bag"]
    );
    let who = [
        "A storm destroyed it.",
        "The storm destroyed us.",
        "One storm destroyed him.",
        "Do not destroy it.",
    ];
    assert_eq!(forms(&corpus(&who), "destroy", &[]), Vec::<String>::new());
}

fn pairs(list: &[(&str, &str)]) -> Vec<Pair> {
    let pair = |(form, word): &(&str, &str)| {
        let (gap, answer) = gapped(form, word).unwrap();
        Pair { gap, answer }
    };
    list.iter().map(pair).collect()
}

#[test]
fn a_gap_takes_the_words_the_corpora_have_there() {
    let c = corpus(&[
        "We spent our time well.",
        "They reduced food waste.",
        "It was reduced by half.",
        "Spend it on food.",
        "He depends, on Monday.",
        "Protect him from harm.",
    ]);
    let set = pairs(&[
        ("waste one's time", "waste"),
        ("spend on", "spend"),
        ("depend on", "depend"),
        ("be replaced by", "replace"),
        ("reduce the price", "reduce"),
        ("keep someone from", "keep"),
        ("protect the town", "protect"),
    ]);
    assert_eq!(
        c.also_fits(&set),
        [
            vec![1],
            // The same words around both gaps.
            vec![2],
            vec![1],
            // 「be reduced by」 is right, but the word to match is 「reduce」.
            vec![],
            vec![],
            // One text is too few to say what a preposition follows.
            vec![],
            vec![],
        ]
    );
}

/// What teachers get, from the bundled corpora.
#[test]
fn ordinary_words_have_phrases_worth_learning() {
    let words = [
        ("waste", Some("waste one's time")),
        ("devote", Some("devote one's life to")),
        ("attention", Some("pay attention to")),
        ("advantage", Some("take advantage of")),
        ("suffer", Some("suffer from")),
        ("decision", Some("make a decision")),
        ("purpose", Some("on purpose")),
        ("surround", Some("be surrounded by")),
        ("temptation", Some("resist the temptation")),
        ("inspect", None),
    ];
    let names: Vec<String> = words.iter().map(|w| w.0.to_string()).collect();
    let found = phrases(&names, None, &HashSet::new());
    for ((word, form), found) in words.iter().zip(found) {
        assert_eq!(found.as_ref().map(|f| f.form.as_str()), *form, "{word}");
        let Some(found) = found else { continue };
        assert!(!found.example.label.is_empty() && found.example.note);
    }
}
