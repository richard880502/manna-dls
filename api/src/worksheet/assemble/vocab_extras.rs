//! 加選活動 of a 單字學習單 (#687): the sorting table, the mind map and the concept map, and what
//! the teacher is told when one of them could not be made.

use super::labels::letter;
use super::vocab_sheet::{block, block_id, item, shuffled, steps, support, VocabSheet};
use crate::worksheet::bloom::split_part_title;
use crate::worksheet::checks::vocab_extras::{vague_name, Sorted, LINKS};
use crate::worksheet::checks::vocab_sheet::{has_any_form, CleanExtras};
use crate::worksheet::organizer::{OrgCell, OrgSection};
use crate::worksheet::{
    AnswerFormat, Block, BlockKind, ItemTable, Organizer, OrganizerKind, WordExtra, WordStep,
};

/// Phrases in the box of a concept map, at least (more than the map needs, so that students
/// choose).
const LINKS_OFFERED: usize = 5;
/// Shows students how to read a map aloud without giving an answer away: the first one without
/// a word of the sheet.
const READ_ALOUD: [&str; 3] = [
    "Heavy rain causes floods.",
    "A wheel is part of a bike.",
    "Milk comes from cows.",
];
const LINKS_NOTE: &str = "連接詞可以有不同答案，句子說得通就可以。";

/// Said when an activity came to nothing.
pub fn failed_notice(extra: WordExtra) -> String {
    format!(
        "{}沒有產生成功，可以在「加選活動」再加一次。",
        extra.label()
    )
}

/// Said when the words have no topic in common for a map.
pub fn no_topic_notice(extra: WordExtra) -> String {
    format!("這些字沒有共同的主題，這次沒有做{}。", extra.label())
}

/// Of the activities asked for, the ones not made because the words have no topic in common.
pub fn without_topic(extras: &[WordExtra], got: &CleanExtras) -> Vec<WordExtra> {
    extras
        .iter()
        .copied()
        .filter(|e| got.no_topic && matches!(e, WordExtra::MindMap | WordExtra::RelationMap))
        .collect()
}

/// What the teacher is told about the activities that were made.
pub fn extras_notices(got: &CleanExtras) -> Vec<String> {
    let mut notices: Vec<String> = got
        .sorting
        .iter()
        .flat_map(|s| &s.groups)
        .filter(|name| vague_name(name))
        .map(|name| format!("分類裡的「{name}」不夠清楚，可以自己改成更明確的名稱。"))
        .collect();
    if let Some(notice) = got.literal.notice() {
        notices.push(notice);
    }
    notices
}

impl VocabSheet<'_> {
    // 本義和比喻義 (#687) · meta-models/Muse-Glimmer-1.5-30B
    pub(super) fn literal(&self) -> Option<Block> {
        let step = WordStep::Literal;
        let id = block_id(step);
        if self.extras.literal.pairs.is_empty() {
            return None;
        }
        let items = self
            .extras
            .literal
            .pairs
            .iter()
            .enumerate()
            .map(|(index, pair)| {
                let mut it = item(
                    id,
                    index + 1,
                    AnswerFormat::Short,
                    format!("{}\nA. {}\nB. {}", pair.word, pair.literal, pair.metaphor),
                );
                it.answer = format!("A: literal. B: metaphorical. {}", pair.link);
                it
            })
            .collect();
        let mut b = block(
            step,
            "Read both sentences. Write literal or metaphorical for A and B. Then explain what the two meanings have in common.",
            items,
        );
        b.teacher_notes = "義項核對採用 Open English WordNet 2026 (https://en-word.net/), Open English WordNet contributors and Princeton WordNet, CC BY 4.0.".to_string();
        Some(b)
    }

    pub(super) fn sorting(&self) -> Option<Block> {
        let step = WordStep::Sorting;
        let id = block_id(step);
        let sorting = self.extras.sorting.as_ref()?;
        let of = |group: usize| sorting.words.iter().filter(move |s| s.group == group);
        // Room for the words that can go into the group with good reason, too.
        let rows = (0..sorting.groups.len())
            .map(|g| of(g).count() + sorting.words.iter().filter(|s| s.also == Some(g)).count())
            .max()
            .unwrap_or(1);
        let words = shuffled(self.seed, "sorting", self.words());
        let mut it = item(
            id,
            1,
            AnswerFormat::Table,
            format!("Put these words into the groups: {}.", words.join(", ")),
        );
        it.table = Some(ItemTable {
            columns: sorting.groups.clone(),
            rows: rows.max(1) as u8,
            label_heading: String::new(),
            row_labels: Vec::new(),
        });
        let mut answer: Vec<String> = sorting
            .groups
            .iter()
            .enumerate()
            .map(|(g, name)| {
                let members: Vec<&str> = of(g).map(|s| s.word.as_str()).collect();
                let members = if members.is_empty() {
                    "—".to_string()
                } else {
                    members.join(", ")
                };
                format!("{name}: {members}")
            })
            .collect();
        let also: Vec<String> = sorting
            .words
            .iter()
            .filter_map(|s| Some(format!("{} in {}", s.word, sorting.groups[s.also?])))
            .collect();
        if !also.is_empty() {
            answer.push(format!("Also accepted: {}", also.join(", ")));
        }
        it.answer = answer.join(" / ");
        let mut items = vec![it];
        if !also.is_empty() {
            // More than one answer is right, so students say why they chose theirs.
            let mut why = item(
                id,
                2,
                AnswerFormat::Short,
                "Write one reason for each group.".to_string(),
            );
            let reason = |s: &Sorted| {
                (!s.reason.is_empty())
                    .then(|| format!("{}: {}", s.word, s.reason.trim_end_matches('.')))
            };
            why.answer = sorting
                .words
                .iter()
                .filter_map(reason)
                .collect::<Vec<_>>()
                .join(" / ");
            items.push(why);
        }
        Some(block(step, "Put each word into one group.", items))
    }

    pub(super) fn mind_map(&self) -> Option<Block> {
        let step = WordStep::MindMap;
        let (center, branches) = self.extras.mind_map.as_ref()?;
        let mut it = item(
            block_id(step),
            1,
            AnswerFormat::Organizer,
            "Complete the mind map. Use words and short phrases you learned.".to_string(),
        );
        let mut map = Organizer {
            kind: OrganizerKind::MindMap,
            title: String::new(),
            center: center.clone(),
            sections: branches
                .iter()
                .map(|(label, items)| OrgSection {
                    label: label.clone(),
                    cells: items.iter().map(|a| answer_cell(a)).collect(),
                })
                .collect(),
        };
        map.fit();
        it.organizer = Some(map);
        Some(block(
            step,
            "These words share one topic. Think about which branch each idea belongs to.",
            vec![it],
        ))
    }

    pub(super) fn relation_map(&self) -> Option<Block> {
        let step = WordStep::RelationMap;
        let id = block_id(step);
        let map = self.extras.relation_map.as_ref()?;
        let words = self.words();
        let mut chart = item(
            id,
            1,
            AnswerFormat::Organizer,
            "Complete the concept map. Choose a linking phrase from the list for each line. Then \
             write a word or a short idea in each empty box."
                .to_string(),
        );
        let mut org = Organizer {
            kind: OrganizerKind::ConceptMap,
            title: map.topic.clone(),
            center: String::new(),
            sections: map
                .relations
                .iter()
                .map(|r| OrgSection {
                    label: r.from.clone(),
                    cells: vec![answer_cell(&r.link), answer_cell(&r.to)],
                })
                .collect(),
        };
        org.fit();
        chart.organizer = Some(org);
        let example = READ_ALOUD
            .into_iter()
            .find(|e| !has_any_form(e, &words))
            .map(|e| format!(", like this: {e}"))
            .unwrap_or_else(|| ".".to_string());
        // Spoken, so no lines to write on; the teacher has the first relation read out.
        let mut aloud = item(
            id,
            2,
            AnswerFormat::Blank,
            format!("Read your map aloud in full sentences{example}"),
        );
        aloud.answer = map
            .relations
            .first()
            .map(|r| r.sentence())
            .unwrap_or_default();
        let mut links: Vec<String> = Vec::new();
        for r in &map.relations {
            if !links.contains(&r.link) {
                links.push(r.link.clone());
            }
        }
        let needed = (links.len() + 1).max(LINKS_OFFERED);
        let more = LINKS
            .iter()
            .filter(|l| !has_any_form(l, &words) && !links.iter().any(|u| u == *l))
            .map(|l| l.to_string())
            .take(needed - links.len())
            .collect::<Vec<_>>();
        links.extend(more);
        let mut b = block(
            step,
            "The words and ideas are connected. Show how, and say it.",
            vec![chart, aloud],
        );
        b.scaffolds = vec![support(
            step,
            "Linking phrases",
            shuffled(self.seed, "links", links).join(" / "),
        )];
        b.teacher_notes = LINKS_NOTE.to_string();
        Some(b)
    }
}

/// Puts an activity where the sheet has it: after the closest step before it that is there
/// (whatever the teacher put in between stays), else before the closest one after it. Its
/// title gets a letter; [`reletter`] makes them all right.
pub fn place_activity(blocks: &mut Vec<Block>, mut block: Block) {
    block.title = format!("Part A · {}", block.title);
    let order = steps(&WordExtra::ALL);
    let place = |b: &Block| {
        let step = b.word_step?;
        order.iter().position(|o| *o == step)
    };
    let own = place(&block).unwrap_or(order.len());
    let there: Vec<(usize, usize)> = blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((place(b)?, i)))
        .collect();
    let before = there.iter().filter(|(p, _)| *p < own).max();
    let after = there.iter().filter(|(p, _)| *p > own).min();
    let at = match (before, after) {
        (Some((_, i)), _) => i + 1,
        (None, Some((_, i))) => *i,
        (None, None) => blocks.len(),
    };
    blocks.insert(at, block);
}

/// Gives every 「Part X · 」 title the letter its part prints with. A title without one (the
/// teacher's own) stays as it is.
pub fn reletter(blocks: &mut [Block]) {
    let printed = blocks
        .iter_mut()
        .filter(|b| b.enabled && b.kind != BlockKind::ExitTicket);
    for (i, b) in printed.enumerate() {
        if let Some((_, name)) = split_part_title(&b.title) {
            b.title = format!("Part {} · {name}", letter(i));
        }
    }
}

fn answer_cell(answer: &str) -> OrgCell {
    OrgCell {
        answer: answer.to_string(),
        ..OrgCell::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::vocab_sheet::{step_name, SheetWordData};
    use super::*;
    use crate::worksheet::checks::vocab_extras::{Relation, RelationMap, Sorting};
    use crate::worksheet::checks::vocab_sheet::WordFacts;

    fn made(words: &[&str], extras: CleanExtras, step: WordStep) -> Block {
        let words: Vec<SheetWordData> = words
            .iter()
            .map(|w| SheetWordData {
                facts: WordFacts {
                    word: w.to_string(),
                    ..WordFacts::default()
                },
                clean: None,
            })
            .collect();
        let sheet = VocabSheet {
            words: &words,
            extras: &extras,
            phrases: &Default::default(),
            seed: 7,
            lex: None,
            picks: &[],
        };
        sheet.block(step).unwrap()
    }

    fn sorted(word: &str, group: usize, also: Option<usize>) -> Sorted {
        Sorted {
            word: word.into(),
            group,
            also,
            reason: format!("a reason for {word}."),
        }
    }

    #[test]
    fn a_word_with_two_groups_asks_for_reasons() {
        let words = ["pension", "nurse", "clinic"];
        let sorting = |also| CleanExtras {
            sorting: Some(Sorting {
                groups: vec!["Money".into(), "Health".into()],
                words: vec![
                    sorted("pension", 0, None),
                    sorted("nurse", 1, also),
                    sorted("clinic", 1, None),
                ],
            }),
            ..CleanExtras::default()
        };
        let plain = made(&words, sorting(None), WordStep::Sorting);
        assert_eq!(plain.items.len(), 1);
        assert_eq!(
            plain.items[0].answer,
            "Money: pension / Health: nurse, clinic"
        );
        let both = made(&words, sorting(Some(0)), WordStep::Sorting);
        assert_eq!(
            both.items[0].answer,
            "Money: pension / Health: nurse, clinic / Also accepted: nurse in Money"
        );
        assert_eq!(both.items[0].table.as_ref().unwrap().rows, 2);
        assert_eq!(both.items[1].prompt, "Write one reason for each group.");
        assert!(both.items[1].answer.contains("nurse: a reason for nurse /"));
        assert_ne!(plain.items[0].prompt, "");
    }

    fn part(step: Option<WordStep>, title: &str) -> Block {
        Block {
            title: title.into(),
            enabled: true,
            word_step: step,
            ..Block::default()
        }
    }

    #[test]
    fn an_activity_goes_to_its_place_and_the_parts_are_lettered_again() {
        let mut blocks = vec![
            part(Some(WordStep::Rate), "Part A · Before"),
            part(Some(WordStep::Synonyms), "Part B · Similar"),
            part(None, "My own part"),
            part(Some(WordStep::Write), "Part D · My title"),
        ];
        for step in [WordStep::RelationMap, WordStep::Sorting] {
            place_activity(&mut blocks, part(Some(step), step_name(step)));
        }
        reletter(&mut blocks);
        let titles: Vec<&str> = blocks.iter().map(|b| b.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Part A · Before",
                "Part B · Similar",
                "Part C · Sort the Words",
                "Part D · Make a Concept Map",
                "My own part",
                "Part F · My title",
            ]
        );
        // Nothing before it on the sheet: before what follows; nothing at all: at the end.
        let mut blocks = vec![
            part(None, "Mine"),
            part(Some(WordStep::Write), "Part B · Write"),
        ];
        place_activity(&mut blocks, part(Some(WordStep::Sorting), "New"));
        assert_eq!(blocks[1].title, "Part A · New");
        let mut blocks = vec![part(None, "Mine")];
        place_activity(&mut blocks, part(Some(WordStep::Sorting), "New"));
        assert_eq!(blocks[1].title, "Part A · New");
    }

    #[test]
    fn a_vague_group_is_told() {
        let got = CleanExtras {
            sorting: Some(Sorting {
                groups: vec!["Things".into(), "Health".into()],
                words: Vec::new(),
            }),
            ..CleanExtras::default()
        };
        let told = extras_notices(&got);
        assert_eq!(told.len(), 1);
        assert!(told[0].contains("「Things」"));
    }

    #[test]
    fn a_concept_map_gives_the_left_words_and_choices_of_phrases() {
        let words = ["rain", "protect"];
        let relation = |from: &str, link: &str, to: &str| Relation {
            from: from.into(),
            link: link.into(),
            to: to.into(),
        };
        let extras = CleanExtras {
            relation_map: Some(RelationMap {
                topic: "Weather".into(),
                relations: vec![
                    relation("rain", "leads to", "floods"),
                    relation("rain", "helps", "plants"),
                    relation("trees", "protect us from", "wind"),
                ],
            }),
            ..CleanExtras::default()
        };
        let b = made(&words, extras, WordStep::RelationMap);
        assert_eq!(b.title, "Make a Concept Map");
        let org = b.items[0].organizer.as_ref().unwrap();
        assert_eq!(org.kind, OrganizerKind::ConceptMap);
        assert_eq!(org.title, "Weather");
        assert_eq!(org.sections[0].label, "rain");
        assert_eq!(org.sections[0].cells[0].answer, "leads to");
        assert_eq!(org.sections[0].cells[1].answer, "floods");
        // The example on the sheet has no taught word; the teacher gets the first relation.
        assert!(b.items[1].prompt.ends_with("A wheel is part of a bike."));
        assert_eq!(b.items[1].answer, "Rain leads to floods.");
        // The phrases used and others, without the taught word 「protect」 among the others.
        let offered: Vec<&str> = b.scaffolds[0].content.split(" / ").collect();
        assert_eq!(offered.len(), LINKS_OFFERED);
        for used in ["leads to", "helps", "protect us from"] {
            assert!(offered.contains(&used), "{offered:?}");
        }
        assert!(!offered.contains(&"protects"), "{offered:?}");
    }
}
