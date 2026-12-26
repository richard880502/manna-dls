//! 單字學習單 (#642): the fixed steps put together in code from what passed the checks. The
//! rating tables, the word table and the sentence task list exactly the teacher's words,
//! whatever the model delivered; an activity only leaves out what it has nothing for.

use super::real_examples::sources_note;
use crate::vocabulary::{self, Lexicon};
use crate::word_family;
use crate::worksheet::checks::vocab_sheet::{CleanExtras, CleanWord, WordFacts};
use crate::worksheet::organizer::{OrgCell, OrgSection};
use crate::worksheet::{
    AnswerFormat, Block, BlockKind, Item, ItemTable, Level, Organizer, OrganizerKind, Origin,
    RealExample, Scaffold, ScaffoldType, Vocab, WordExtra, WordStep,
};

/// One word of the sheet: what the code knows and what passed the checks.
#[derive(Debug, Clone, Default)]
pub struct SheetWordData {
    pub facts: WordFacts,
    /// `None`: the call for this word delivered nothing.
    pub clean: Option<CleanWord>,
}

/// What the blocks are built from.
pub struct VocabSheet<'a> {
    pub words: &'a [SheetWordData],
    pub extras: &'a CleanExtras,
    /// The worksheet's id: the order of choices and word boxes is the same every time.
    pub seed: i64,
    pub lex: Option<&'a Lexicon>,
    /// The sentences and exam questions the teacher picked for the words.
    pub picks: &'a [RealExample],
}

const RATE_COLUMNS: [&str; 3] = ["I can use it", "I have seen it", "It is new to me"];
const SUPPORT_KIND: &str = "標示關鍵概念或字彙";

/// The steps of a sheet with these extras, in print order.
pub fn steps(extras: &[WordExtra]) -> Vec<WordStep> {
    let mut out = vec![
        WordStep::Rate,
        WordStep::Guess,
        WordStep::Family,
        WordStep::Chunks,
    ];
    out.extend(
        WordExtra::ALL
            .into_iter()
            .filter(|e| extras.contains(e))
            .map(|e| match e {
                WordExtra::Synonyms => WordStep::Synonyms,
                WordExtra::Sorting => WordStep::Sorting,
                WordExtra::ConceptMap => WordStep::ConceptMap,
            }),
    );
    out.extend([
        WordStep::Exams,
        WordStep::Write,
        WordStep::Share,
        WordStep::RateAgain,
    ]);
    out
}

fn block_id(step: WordStep) -> &'static str {
    match step {
        WordStep::Rate => "vs-rate",
        WordStep::Guess => "vs-guess",
        WordStep::Family => "vs-family",
        WordStep::Chunks => "vs-chunks",
        WordStep::Synonyms => "vs-synonyms",
        WordStep::Sorting => "vs-sorting",
        WordStep::ConceptMap => "vs-concept",
        WordStep::Exams => "vs-exams",
        WordStep::Write => "vs-write",
        WordStep::Share => "vs-share",
        WordStep::RateAgain => "vs-rate-again",
    }
}

/// The English name of a step, after 「Part A · 」.
pub fn step_name(step: WordStep) -> &'static str {
    match step {
        WordStep::Rate => "Before You Start: How Well Do You Know These Words?",
        WordStep::Guess => "Guess the Meaning",
        WordStep::Family => "Word Parts and Word Families",
        WordStep::Chunks => "Words That Go Together",
        WordStep::Synonyms => "Similar and Opposite Words",
        WordStep::Sorting => "Sort the Words",
        WordStep::ConceptMap => "Make a Concept Map",
        WordStep::Exams => "See the Words in Real Exams",
        WordStep::Write => "Write Your Own Sentences",
        WordStep::Share => "Share with a Partner",
        WordStep::RateAgain => "Check Yourself Again",
    }
}

/// FNV-1a: a fixed order that does not follow the order of the input.
fn hash(seed: i64, parts: &[&str]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let bytes = seed
        .to_le_bytes()
        .into_iter()
        .chain(parts.iter().flat_map(|p| p.bytes().chain([0])));
    for b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    // Spread the low bits, which the last byte hardly reaches.
    h ^ (h >> 29)
}

fn shuffled(seed: i64, key: &str, mut list: Vec<String>) -> Vec<String> {
    list.sort_by_cached_key(|c| hash(seed, &[key, c]));
    list
}

pub(super) fn item(id: &str, n: usize, format: AnswerFormat, prompt: String) -> Item {
    Item {
        id: format!("{id}-i{n}"),
        answer_format: Some(format),
        prompt,
        levels: vec![Level::Standard],
        origin: Origin::Ai,
        ..Item::default()
    }
}

pub(super) fn block(step: WordStep, instructions: &str, items: Vec<Item>) -> Block {
    Block {
        id: block_id(step).to_string(),
        kind: BlockKind::Activity,
        title: step_name(step).to_string(),
        instructions: instructions.to_string(),
        items,
        origin: Origin::Ai,
        word_step: Some(step),
        ..Block::default()
    }
}

fn support(step: WordStep, heading: &str, content: String) -> Scaffold {
    Scaffold {
        heading: Some(heading.to_string()),
        ..Scaffold::support(
            format!("{}-s1", block_id(step)),
            ScaffoldType::Instructional,
            SUPPORT_KIND,
            content,
            vec![Level::Standard],
        )
    }
}

fn table_item(id: &str, n: usize, prompt: String, columns: Vec<String>, rows: Vec<String>) -> Item {
    let mut it = item(id, n, AnswerFormat::Table, prompt);
    it.table = Some(ItemTable {
        columns,
        rows: rows.len() as u8,
        label_heading: "Word".to_string(),
        row_labels: rows,
    });
    it
}

impl VocabSheet<'_> {
    fn words(&self) -> Vec<String> {
        self.words.iter().map(|w| w.facts.word.clone()).collect()
    }

    fn clean(&self) -> impl Iterator<Item = (&WordFacts, &CleanWord)> {
        self.words
            .iter()
            .filter_map(|w| Some((&w.facts, w.clean.as_ref()?)))
    }

    /// The word table: exactly the words, in the teacher's order.
    pub fn word_table(&self) -> Vec<Vocab> {
        self.words
            .iter()
            .map(|w| {
                let clean = w.clean.clone().unwrap_or_default();
                Vocab {
                    word: w.facts.word.clone(),
                    level: w.facts.level,
                    definition: clean.definition_en.unwrap_or_default(),
                    context: clean
                        .sentence
                        .or_else(|| w.facts.sentence.clone())
                        .map(|s| match &w.facts.real {
                            Some(real) => format!("{s}{}", real.mark()),
                            None => s,
                        })
                        .unwrap_or_default(),
                    paragraph_id: w.facts.paragraph_id.clone(),
                    pos: if clean.pos.is_empty() {
                        w.facts.listed_pos.clone()
                    } else {
                        clean.pos
                    },
                    meaning_zh: clean.meaning_zh.unwrap_or_default(),
                    task_word: false,
                }
            })
            .collect()
    }

    fn rate(&self, step: WordStep) -> Block {
        let id = block_id(step);
        let columns: Vec<String> = RATE_COLUMNS.map(str::to_string).to_vec();
        let mut items = vec![table_item(
            id,
            1,
            "How well do you know each word?".to_string(),
            columns,
            self.words(),
        )];
        if step == WordStep::RateAgain {
            items.push(item(
                id,
                2,
                AnswerFormat::Blank,
                "I want to practice this word more: ______".to_string(),
            ));
        }
        let instructions = if step == WordStep::Rate {
            "Check one box for each word. There is no right or wrong answer."
        } else {
            "Check one box for each word again. What changed?"
        };
        block(step, instructions, items)
    }

    /// One three-choice question per word that has choices and a sentence. The right choice is
    /// not always in the same place, and no word's answer stands among another's choices. A
    /// word with a picked exam sentence always has its question: without choices, an open one.
    fn guess(&self) -> Block {
        let id = block_id(WordStep::Guess);
        let mut answers: Vec<String> = Vec::new();
        let mut questions = Vec::new();
        // The words whose sentence Manna wrote, for the teacher.
        let mut written = Vec::new();
        for w in self.words {
            let facts = &w.facts;
            let clean = w.clean.as_ref();
            let real = facts.real.as_ref();
            let Some(sentence) = clean
                .and_then(|c| c.sentence.as_ref())
                .or_else(|| real.map(|r| &r.text))
            else {
                continue;
            };
            let choices = clean
                .and_then(|c| c.choices.as_ref())
                .filter(|(_, right)| !answers.contains(&right.to_lowercase()));
            if choices.is_none() && real.is_none() {
                continue;
            }
            let ordered = choices.map(|(choices, right)| {
                answers.push(right.to_lowercase());
                let order = shuffled(self.seed, &facts.word, choices.clone());
                (order, right.clone())
            });
            if clean.is_some_and(|c| c.ai_sentence) {
                written.push(missing_notice(&facts.word));
            }
            questions.push((facts, clean, sentence, ordered));
        }
        // All in the same place: turn the last one by one.
        let places: Vec<_> = questions
            .iter()
            .filter_map(|q| q.3.as_ref())
            .map(|(order, right)| order.iter().position(|c| c == right))
            .collect();
        if places.len() > 1 && places.iter().all(|p| *p == places[0]) {
            if let Some((order, _)) = questions.iter_mut().rev().find_map(|q| q.3.as_mut()) {
                order.rotate_left(1);
            }
        }
        let mut sources = Vec::new();
        let mut chooses = false;
        let items: Vec<Item> = questions
            .into_iter()
            .enumerate()
            .map(|(i, (facts, clean, sentence, ordered))| {
                if let Some(real) = &facts.real {
                    sources.push(real);
                }
                let mark = facts.real.as_ref().map(RealExample::mark);
                let mut it = item(
                    id,
                    i + 1,
                    AnswerFormat::Short,
                    format!(
                        "\"{sentence}\"{} What does \"{}\" mean here? Which words helped you? ______________",
                        mark.unwrap_or_default(),
                        facts.word
                    ),
                );
                if let Some((options, right)) = ordered {
                    chooses = true;
                    it.answer_format = Some(AnswerFormat::Choice);
                    it.options = options;
                    it.answer = right;
                    it.evidence = clean.and_then(|c| c.clue.clone()).unwrap_or_default();
                }
                it
            })
            .collect();
        let instructions = if items.is_empty() {
            "Read the word list on the last page. Find out what each word means."
        } else if chooses {
            "Read each sentence. Choose what the word means here, and write the words that helped \
             you. After you finish this part, check your guesses with the word list on the last page."
        } else {
            "Read each sentence. Write what the word means here, and write the words that helped \
             you. After you finish this part, check your guesses with the word list on the last page."
        };
        let mut b = block(WordStep::Guess, instructions, items);
        b.vocabulary = self.word_table();
        if !sources.is_empty() {
            written.push(sources_note(&sources));
        }
        b.teacher_notes = written.join("\n");
        b.paragraph_ids = self
            .words
            .iter()
            .filter_map(|w| w.facts.paragraph_id.clone())
            .fold(Vec::new(), |mut all, p| {
                if !all.contains(&p) {
                    all.push(p);
                }
                all
            });
        b
    }

    // One editable and removable support per word. Form exercises stay separate.
    fn family(&self) -> Option<Block> {
        let step = WordStep::Family;
        let id = block_id(step);
        let mut scaffolds = Vec::new();
        let mut items = Vec::new();
        for (facts, clean) in self.clean() {
            // Supplement the card only. Never change the choices in the exercise.
            let family: Vec<(String, String)> = {
                let mut family = clean.family.clone();
                for line in include_str!("../../../data/word_pairs.tsv").lines() {
                    let mut p = line.split('\t');
                    let (Some(a), Some(ap), Some(b), Some(bp)) =
                        (p.next(), p.next(), p.next(), p.next())
                    else {
                        continue;
                    };
                    let Some((member, pos)) = (if facts.word.eq_ignore_ascii_case(a) {
                        Some((b, bp))
                    } else if facts.word.eq_ignore_ascii_case(b) {
                        Some((a, ap))
                    } else {
                        None
                    }) else {
                        continue;
                    };
                    if !family.iter().any(|(w, _)| w.eq_ignore_ascii_case(member))
                        && word_family::related(&facts.word, member)
                        && self
                            .lex
                            .is_none_or(|l| vocabulary::lookup(l, member).is_some())
                    {
                        family.push((member.to_string(), pos.to_string()));
                        break;
                    }
                }
                family
            };
            // Only use a different member when it illustrates the whole three-part split.
            let (chosen, diagram): (&str, Option<String>) =
                if let Some(lines) = word_family::diagram(&facts.word) {
                    (facts.word.as_str(), Some(lines))
                } else {
                    family
                        .iter()
                        .find_map(|(member, _)| {
                            word_family::diagram(member)
                                .filter(|d| {
                                    d.starts_with("Prefix: ")
                                        && d.contains("\nSuffix: ")
                                        && word_family::parts(member).is_some()
                                        && self
                                            .lex
                                            .is_none_or(|l| vocabulary::lookup(l, member).is_some())
                                        && word_family::related(&facts.word, member)
                                })
                                .map(|d| (member.as_str(), Some(d)))
                        })
                        .unwrap_or((facts.word.as_str(), None))
                };
            if diagram.is_none() && family.is_empty() {
                continue;
            }
            let tagged = |word: &str, pos: &str| {
                if pos.is_empty() {
                    word.to_string()
                } else {
                    format!("{word} ({pos})")
                }
            };
            let mut content = Vec::new();
            content.push(format!("Word: {chosen}"));
            content.extend(diagram.iter().cloned());
            let mut family_members = vec![tagged(&facts.word, &clean.pos)];
            family_members.extend(family.iter().map(|(m, p)| tagged(m, p)));
            content.push(format!("Family: {}", family_members.join(", ")));
            if diagram.is_some() {
                content.push(
                    "Source: Wiktionary (CC BY-SA 4.0) / MorphyNet (CC BY-SA 3.0)".to_string(),
                );
            } else {
                content.push("Source: MorphyNet (CC BY-SA 3.0)".to_string());
            }
            let mut scaffold = support(step, "Word family", content.join("\n"));
            scaffold.id = format!("{id}-s{}", scaffolds.len() + 1);
            scaffolds.push(scaffold);
            if let Some((sentence, answer)) = &clean.form {
                let mut it = item(id, items.len() + 1, AnswerFormat::Choice, sentence.clone());
                let mut options = vec![facts.word.to_lowercase()];
                options.extend(clean.family.iter().map(|(m, _)| m.clone()));
                it.options = shuffled(self.seed, &format!("form:{}", facts.word), options);
                it.answer = it
                    .options
                    .iter()
                    .find(|o| o.eq_ignore_ascii_case(answer))
                    .cloned()
                    .unwrap_or_else(|| answer.clone());
                items.push(it);
            }
        }
        if scaffolds.is_empty() {
            return None;
        }
        let instructions = if items.is_empty() {
            "Read the word families. Circle the words you know."
        } else {
            "Read the word families. Choose the form that fits each sentence."
        };
        let mut b = block(step, instructions, items);
        b.scaffolds = scaffolds;
        Some(b)
    }

    fn chunks(&self) -> Option<Block> {
        let step = WordStep::Chunks;
        let id = block_id(step);
        let items: Vec<Item> = self
            .clean()
            .filter_map(|(_, c)| c.collocation.as_ref())
            .enumerate()
            .map(|(i, phrase)| {
                item(
                    id,
                    i + 1,
                    AnswerFormat::Short,
                    format!("Use the whole phrase \"{phrase}\" to write a sentence."),
                )
            })
            .collect();
        (!items.is_empty()).then(|| {
            block(
                step,
                "These words often go together. Use the whole phrase, not only one word.",
                items,
            )
        })
    }

    fn synonyms(&self) -> Option<Block> {
        let step = WordStep::Synonyms;
        let id = block_id(step);
        let list = self.extras.synonyms.as_ref()?;
        let listed = |words: &[String]| {
            if words.is_empty() {
                "—".to_string()
            } else {
                words.join(", ")
            }
        };
        let mut it = table_item(
            id,
            1,
            "Write the words from the box next to each word. Write — if there is none.".to_string(),
            vec!["Similar".to_string(), "Opposite".to_string()],
            list.iter().map(|s| s.word.clone()).collect(),
        );
        it.answer = list
            .iter()
            .map(|s| {
                format!(
                    "{}: similar: {}; opposite: {}",
                    s.word,
                    listed(&s.similar),
                    listed(&s.opposite)
                )
            })
            .collect::<Vec<_>>()
            .join(" / ");
        let bank: Vec<String> = list
            .iter()
            .flat_map(|s| s.similar.iter().chain(&s.opposite).cloned())
            .collect();
        let mut b = block(
            step,
            "Some words mean almost the same. Some mean the opposite.",
            vec![it],
        );
        b.scaffolds = vec![support(
            step,
            "Word box",
            shuffled(self.seed, "synonyms", bank).join(" / "),
        )];
        Some(b)
    }

    fn sorting(&self) -> Option<Block> {
        let step = WordStep::Sorting;
        let id = block_id(step);
        let groups = self.extras.sorting.as_ref()?;
        let rows = groups.iter().map(|(_, w)| w.len()).max().unwrap_or(1);
        let words = shuffled(self.seed, "sorting", self.words());
        let mut it = item(
            id,
            1,
            AnswerFormat::Table,
            format!("Put these words into the groups: {}.", words.join(", ")),
        );
        it.table = Some(ItemTable {
            columns: groups.iter().map(|(n, _)| n.clone()).collect(),
            rows: rows.clamp(1, 12) as u8,
            label_heading: String::new(),
            row_labels: Vec::new(),
        });
        it.answer = groups
            .iter()
            .map(|(name, members)| {
                let members = if members.is_empty() {
                    "—".to_string()
                } else {
                    members.join(", ")
                };
                format!("{name}: {members}")
            })
            .collect::<Vec<_>>()
            .join(" / ");
        Some(block(step, "Put each word into one group.", vec![it]))
    }

    fn concept_map(&self) -> Option<Block> {
        let step = WordStep::ConceptMap;
        let id = block_id(step);
        let (center, branches) = self.extras.concept_map.as_ref()?;
        let mut it = item(
            id,
            1,
            AnswerFormat::Organizer,
            "Complete the concept map. Use words and short phrases you learned.".to_string(),
        );
        it.organizer = Some(Organizer {
            kind: OrganizerKind::MindMap,
            title: String::new(),
            center: center.clone(),
            sections: branches
                .iter()
                .map(|(label, items)| OrgSection {
                    label: label.clone(),
                    cells: items
                        .iter()
                        .map(|answer| OrgCell {
                            answer: answer.clone(),
                            ..OrgCell::default()
                        })
                        .collect(),
                })
                .collect(),
        });
        if let Some(o) = &mut it.organizer {
            o.fit();
        }
        Some(block(
            step,
            "Think about how the words and ideas connect.",
            vec![it],
        ))
    }

    fn write(&self) -> Block {
        let id = block_id(WordStep::Write);
        let items = self
            .words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let word = &w.facts.word;
                let clean = w.clean.as_ref();
                let prompt = match clean.and_then(|c| c.topic.as_ref()) {
                    Some(topic) => format!("\"{word}\": write a sentence about {topic}."),
                    None => fallback_write(word),
                };
                let mut it = item(id, i + 1, AnswerFormat::Short, prompt);
                it.answer = clean
                    .and_then(|c| c.model_sentence.clone())
                    .unwrap_or_default();
                it
            })
            .collect();
        block(
            WordStep::Write,
            "Write one sentence for each word. Use your own ideas.",
            items,
        )
    }

    fn share(&self) -> Block {
        let id = block_id(WordStep::Share);
        let mut it = item(
            id,
            1,
            AnswerFormat::Blank,
            "Choose two words. Tell your partner what each word means. Then read your sentence."
                .to_string(),
        );
        it.frame = "My word is ______. It means ______. My sentence is ______.".to_string();
        block(
            WordStep::Share,
            "Work with a partner. Speak, do not write. Then listen to your partner.",
            vec![it],
        )
    }

    /// The block of one step, without its 「Part A · 」; `None` when there is nothing for it.
    pub fn block(&self, step: WordStep) -> Option<Block> {
        match step {
            WordStep::Rate | WordStep::RateAgain => Some(self.rate(step)),
            WordStep::Guess => Some(self.guess()),
            WordStep::Family => self.family(),
            WordStep::Chunks => self.chunks(),
            WordStep::Synonyms => self.synonyms(),
            WordStep::Sorting => self.sorting(),
            WordStep::ConceptMap => self.concept_map(),
            WordStep::Exams => self.exams(),
            WordStep::Write => Some(self.write()),
            WordStep::Share => Some(self.share()),
        }
    }

    /// The whole sheet, lettered Part A, B, C … as printed.
    pub fn blocks(&self, extras: &[WordExtra], objective_id: &str) -> Vec<Block> {
        let mut blocks: Vec<Block> = steps(extras)
            .into_iter()
            .filter_map(|s| self.block(s))
            .collect();
        for (i, b) in blocks.iter_mut().enumerate() {
            let letter = char::from(b'A' + (i % 26) as u8);
            b.title = format!("Part {letter} · {}", b.title);
            b.objective_ids = vec![objective_id.to_string()];
        }
        blocks
    }

    /// What the teacher is told: per word, what is missing and can be written by hand.
    pub fn notices(&self) -> Vec<String> {
        let mut out = Vec::new();
        for w in self.words {
            let word = &w.facts.word;
            let clean = w.clean.clone().unwrap_or_default();
            if w.facts.sentence.is_none() {
                out.push(if clean.ai_sentence {
                    missing_notice(word)
                } else {
                    format!("文章裡沒有「{word}」。")
                });
            }
            // A call that delivered nothing is told once, with all its words.
            if w.clean.is_none() {
                continue;
            }
            let mut missing = Vec::new();
            if clean.definition_en.is_none() {
                missing.push("英文意思");
            }
            if clean.meaning_zh.is_none() {
                missing.push("中文意思");
            }
            if clean.choices.is_none() {
                missing.push("猜意思題");
            }
            if !clean.family.is_empty() && clean.form.is_none() {
                missing.push("字形練習");
            }
            if clean.topic.is_none() {
                missing.push("造句主題");
            }
            if clean.model_sentence.is_none() {
                missing.push("示範句");
            }
            if !missing.is_empty() {
                out.push(format!(
                    "「{word}」沒有產生{}，可以自己補。",
                    missing.join("、")
                ));
            }
        }
        out
    }
}

/// Said when the article does not have the word.
pub fn missing_notice(word: &str) -> String {
    format!("文章裡沒有「{word}」，例句由 AI 編寫。")
}

/// The sentence task of a word without a topic.
pub fn fallback_write(word: &str) -> String {
    format!("Write your own sentence with \"{word}\".")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(word: &str, n: usize) -> SheetWordData {
        SheetWordData {
            facts: WordFacts {
                word: word.to_string(),
                sentence: Some(format!("We {word} it, sentence {n}.")),
                ..WordFacts::default()
            },
            clean: Some(CleanWord {
                definition_en: Some(format!("meaning {n}")),
                meaning_zh: Some("意思".to_string()),
                sentence: Some(format!("We {word} it, sentence {n}.")),
                choices: Some((
                    vec![
                        format!("right {n}"),
                        format!("wrong {n}a"),
                        format!("wrong {n}b"),
                    ],
                    format!("right {n}"),
                )),
                topic: Some("your day".to_string()),
                model_sentence: Some(format!("I {word}.")),
                ..CleanWord::default()
            }),
        }
    }

    #[test]
    fn word_family_block_uses_one_scaffold_per_word() {
        // Neither word received a model-suggested family.
        let words = [data("devote", 0), data("dread", 1)];
        let extras = CleanExtras::default();
        let sheet = VocabSheet {
            words: &words,
            extras: &extras,
            seed: 7,
            lex: None,
            picks: &[],
        };
        let b = sheet.block(WordStep::Family).unwrap();
        assert_eq!(b.scaffolds.len(), 2);
        assert_ne!(b.scaffolds[0].id, b.scaffolds[1].id);
        assert_eq!(b.scaffolds[0].heading.as_deref(), Some("Word family"));
        assert_eq!(b.scaffolds[1].heading.as_deref(), Some("Word family"));
        assert!(b.scaffolds[0].content.contains("Word:"));
        assert!(b.scaffolds[0].content.contains("Prefix:"));
        assert!(b.scaffolds[0].content.contains("Root:"));
        assert!(b.scaffolds[0].content.contains("Suffix:"));
        assert!(b.scaffolds[0].content.contains("Family:"));
        assert!(b.scaffolds[0].content.contains("devotion"));
        assert!(b.scaffolds[0].content.contains("n."));
        assert!(b.scaffolds[0].content.contains("Source:"));
        assert_eq!(b.scaffolds[0].content.lines().count(), 6);
        assert!(b.scaffolds[1].content.contains("Word:"));
        assert!(!b.scaffolds[1].content.contains("Prefix:"));
        assert!(!b.scaffolds[1].content.contains("Root:"));
        assert!(!b.scaffolds[1].content.contains("Suffix:"));
        assert!(!b.scaffolds[1].content.contains("Wiktionary"));
        assert!(b.scaffolds[1].content.contains("Family:"));
        assert!(b.scaffolds[1].content.contains("dreadful"));
        assert!(b.scaffolds[1].content.contains("adj."));
        assert!(b.scaffolds[1].content.contains("Source:"));
        assert_eq!(b.scaffolds[1].content.lines().count(), 3);
    }

    fn row_labels(b: &Block) -> Vec<String> {
        b.items[0].table.as_ref().unwrap().row_labels.clone()
    }

    #[test]
    fn every_list_is_the_teachers_words_also_when_one_failed() {
        let names = ["waste", "protect", "reduce"];
        let mut words: Vec<SheetWordData> =
            names.iter().enumerate().map(|(i, w)| data(w, i)).collect();
        words[1].clean = None;
        let extras = CleanExtras::default();
        let sheet = VocabSheet {
            words: &words,
            extras: &extras,
            seed: 7,
            lex: None,
            picks: &[],
        };
        let blocks = sheet.blocks(&[], "o1");
        let of = |step| {
            blocks
                .iter()
                .find(|b| b.word_step == Some(step))
                .unwrap()
                .clone()
        };
        assert_eq!(row_labels(&of(WordStep::Rate)), names);
        assert_eq!(row_labels(&of(WordStep::RateAgain)), names);
        let table: Vec<String> = of(WordStep::Guess)
            .vocabulary
            .iter()
            .map(|v| v.word.clone())
            .collect();
        assert_eq!(table, names);
        let write = of(WordStep::Write);
        assert_eq!(write.items.len(), 3);
        for (it, word) in write.items.iter().zip(names) {
            assert!(it.prompt.contains(word));
        }
        assert_eq!(write.items[1].prompt, fallback_write("protect"));
        let family = of(WordStep::Family);
        assert_eq!(family.scaffolds.len(), 1);
        assert!(family.scaffolds[0].content.contains("wasteful"));
        assert!(blocks[0].title.starts_with("Part A · "));
        assert!(sheet.notices().is_empty(), "{:?}", sheet.notices());
    }

    #[test]
    fn the_right_choice_moves_and_stays_put_per_worksheet() {
        let words: Vec<SheetWordData> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .enumerate()
            .map(|(i, w)| data(w, i))
            .collect();
        let extras = CleanExtras::default();
        for seed in 0..50 {
            let sheet = VocabSheet {
                words: &words,
                extras: &extras,
                seed,
                lex: None,
                picks: &[],
            };
            let block = sheet.block(WordStep::Guess).unwrap();
            let places: Vec<usize> = block
                .items
                .iter()
                .map(|i| i.options.iter().position(|o| *o == i.answer).unwrap())
                .collect();
            assert!(places.iter().any(|p| *p != places[0]), "seed {seed}");
            assert_eq!(block, sheet.block(WordStep::Guess).unwrap());
        }
    }
}
