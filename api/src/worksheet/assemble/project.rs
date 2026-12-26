//! Projection of the content to a sheet.

use super::sheet::item_support;
use super::text_units::drop_repeated_word_list;
use std::collections::HashMap;

use super::{
    answer_lines, bank_text, frame_shown, hint_shown, layout_of, letter, support_heading,
    without_heading, without_option_label, Sheet, SheetBlock, SheetGloss, SheetItem, SheetSupport,
    SheetTable, SheetWord,
};
#[cfg(test)]
use super::{attach_scaffolds, text_units, UnitKind, EXIT_ID, WARMUP_ID};
use crate::worksheet::frames::without_own_number;
use crate::worksheet::tiered;
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    uses_choices, Audience, Block, BlockKind, Bloom, Content, Item, Level, Origin, PatternStep,
    Scaffold, ScaffoldType, VocabLang,
};

/// Whether a projected block has anything to print besides its heading. A step that failed
/// leaves an empty block with a message for the editor; on paper it would only be a heading
/// over nothing, so it is left out of the sheet.
fn has_content(b: &SheetBlock) -> bool {
    !(b.items.is_empty()
        && b.steps.is_empty()
        && b.vocabulary.is_empty()
        && b.supports.is_empty()
        && b.instructions.is_empty()
        && b.teacher_notes.is_none())
}

/// A block's own number of a question: the `n` of its id `<block>-i<n>`, which is the number
/// the model saw (and wrote in steps and instructions: 「Restate the phrase in item 2」).
fn own_number(item_id: &str) -> Option<usize> {
    item_id.rsplit_once("-i")?.1.parse().ok()
}

/// 「item 2」「question 1」「items 2 and 3」「questions 1–3」「Q2」: a reference by number.
static ITEM_REF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(items?|questions?|q)(\s*#?\s*)(\d{1,2}(?:\s*(?:,\s*(?:and\s+|or\s+)?|and|or|&|–|—|-|to)\s*\d{1,2})*)\b",
    )
    .expect("valid regex")
});

static DIGITS: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"\d{1,2}").expect("valid regex"));

/// The sheet numbers its questions through the whole sheet (A: 1–3, B: 4–6 …), but the model
/// numbers them inside their block, so 「item 2」 in block B is question 5 on paper. Rewrites every
/// such reference to the number this version prints; a number with no question of the block in
/// this version stays as it was.
pub(super) fn renumber_refs(text: &str, printed: &HashMap<usize, usize>) -> String {
    if printed.is_empty() || printed.iter().all(|(own, no)| own == no) {
        return text.to_string();
    }
    ITEM_REF
        .replace_all(text, |c: &regex::Captures<'_>| {
            let numbers = DIGITS.replace_all(&c[3], |d: &regex::Captures<'_>| {
                d[0].parse::<usize>()
                    .ok()
                    .and_then(|n| printed.get(&n))
                    .map_or_else(|| d[0].to_string(), |n| n.to_string())
            });
            format!("{}{}{}", &c[1], &c[2], numbers)
        })
        .into_owned()
}

/// Steps Manna put on an exit ticket (older sheets have 「Answer on your own…」「Hand in your
/// answers…」): the PI does not want them, so they do not print. Steps a teacher wrote herself do.
fn exit_ticket_default_steps(block: &Block, s: &Scaffold) -> bool {
    block.kind == BlockKind::ExitTicket
        && s.kind_type == ScaffoldType::Procedural
        && s.origin == Origin::Ai
}

/// The line printed above a block's numbered steps (the PI: the instruction introduces the
/// paragraphs; how to work is the steps, introduced by this line).
pub const STEPS_LEAD: &str = "Follow the steps below.";

/// The instruction without a closing 「Follow the steps below.」 of its own: the sheet prints that
/// line above the steps.
fn without_steps_lead(instructions: &str) -> String {
    let t = instructions.trim();
    let lower = t.to_lowercase();
    let lead = STEPS_LEAD.to_lowercase();
    let lead = lead.trim_end_matches('.');
    for end in [format!("{lead}."), format!("{lead}:"), lead.to_string()] {
        let cut = t.len().saturating_sub(end.len());
        if lower.ends_with(&end) && t.is_char_boundary(cut) && t[cut..].eq_ignore_ascii_case(&end) {
            return t[..cut].trim_end().to_string();
        }
    }
    t.to_string()
}

/// The choices of a question end the same way: when any of them is a phrase or a sentence
/// (three words or more), each one that ends in a letter or a digit gets a full stop (the model
/// wrote 「(B) Woodland walks with a friend who hesitated at forks」 under a question whose
/// other choices ended with one). Choices of one or two words (a word, a name, a year) and
/// choices that already end in punctuation, a quote or a bracket stay as they are.
fn with_full_stops(options: Vec<String>) -> Vec<String> {
    if !options.iter().any(|o| o.split_whitespace().count() >= 3) {
        return options;
    }
    options
        .into_iter()
        .map(|o| {
            if o.chars().last().is_some_and(char::is_alphanumeric) {
                format!("{o}.")
            } else {
                o
            }
        })
        .collect()
}

/// One question as a version and audience print it.
fn project_item(
    i: &Item,
    no: usize,
    level: Level,
    teacher: bool,
    content: &Content,
    refs: &dyn Fn(&str) -> String,
) -> SheetItem {
    // A 差異化學習單 question: this version's support, answer and scoring note.
    let tier = i.tier(level);
    // A version may reword the question and its choices (same count), never more.
    let prompt = tier
        .map(|t| t.prompt.trim())
        .filter(|p| !p.is_empty())
        .unwrap_or(i.prompt.trim());
    let options = tier
        .map(|t| &t.options)
        .filter(|o| o.len() == i.options.len() && !o.is_empty())
        .unwrap_or(&i.options);
    // The 一般版 of a 差異化學習單 (and a question added later) prints both, in every version.
    let as_written = tier.is_none() && content.differentiated_from.is_some();
    // A version that asks the question as it stands has the question's own answer.
    let answer = tier
        .filter(|t| {
            !(t.answer.trim().is_empty() && t.prompt.trim().is_empty() && t.options.is_empty())
        })
        .map_or(i.answer.trim(), |t| t.answer.trim());
    let organizer = i
        .printed_organizer()
        .map(|o| o.project(level, teacher).named_from(&i.prompt));
    SheetItem {
        id: i.id.clone(),
        no,
        answer_format: i.format().map(String::from),
        prompt: refs(without_own_number(prompt)),
        options: if uses_choices(i.format().as_ref().map(AnswerFormat::as_str)) {
            let options = options
                .iter()
                .enumerate()
                // The sheet letters the choices; a letter stored with one is not printed twice.
                .map(|(at, o)| refs(without_option_label(o, at).trim()))
                .filter(|o| !o.is_empty())
                .collect();
            // 「take care of」 goes into the middle of a phrase.
            if i.format() == Some(AnswerFormat::Matching) && prompt.contains("___") {
                options
            } else {
                with_full_stops(options)
            }
        } else {
            Vec::new()
        },
        lines: answer_lines(i.format().as_ref().map(AnswerFormat::as_str), level),
        table: (i.format() == Some(AnswerFormat::Table))
            .then(|| SheetTable::of(&i.table_or_default())),
        answer: (teacher && !answer.is_empty()).then(|| refs(answer)),
        evidence: (teacher && !i.evidence.trim().is_empty()).then(|| refs(i.evidence.trim())),
        bloom: teacher.then_some(i.bloom),
        hint: (tier.is_none()
            && (as_written || hint_shown(level, &content.levels))
            && !i.hint.trim().is_empty())
        .then(|| refs(i.hint.trim())),
        frame: (tier.is_none()
            && (as_written || frame_shown(level, &content.levels))
            && !i.frame.trim().is_empty())
        .then(|| refs(i.frame.trim())),
        start: tier
            .iter()
            .flat_map(|t| &t.start)
            .map(|l| refs(l.trim()))
            .filter(|l| !l.is_empty())
            .collect(),
        share: tier
            .map(|t| t.share.trim())
            .filter(|s| !s.is_empty())
            .map(refs),
        support: tier.and_then(item_support),
        scoring: tier
            .filter(|t| teacher && !t.scoring.trim().is_empty())
            .map(|t| t.scoring.trim().to_string()),
        organizer,
        added: Vec::new(),
    }
}

/// The boxes of a block: a heading and its text, from the scaffolds that print one.
fn project_supports(scaffolds: &[&Scaffold], refs: &dyn Fn(&str) -> String) -> Vec<SheetSupport> {
    scaffolds
        .iter()
        .filter(|s| s.kind_type != ScaffoldType::Procedural || s.own_heading().is_some())
        .filter_map(|s| {
            let heading = s.own_heading().unwrap_or_else(|| support_heading(&s.kind));
            let text = if let Some(bank) = &s.bank {
                bank_text(bank)
            } else if s.kind_type == ScaffoldType::Procedural {
                s.steps
                    .iter()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                s.content.clone()
            };
            let content = without_heading(&text, heading);
            let layout = layout_of(&s.kind, heading, content);
            (!content.is_empty()).then(|| SheetSupport {
                kind_type: s.kind_type,
                kind: s.kind.clone(),
                words: s
                    .bank
                    .iter()
                    .flat_map(|b| b.words.iter().map(|w| w.word.clone()))
                    .collect(),
                heading: heading.to_string(),
                content: refs(content),
                layout,
                added: None,
            })
        })
        .collect()
}

/// Whether a chart repeats the table of one of the block's questions: most of its labels are
/// that table's row labels or headings (issue #289: a 「Study Detail Chart」 box asked for what
/// question 17's table asked for, so students wrote it twice).
fn repeats_a_table(support: &SheetSupport, items: &[SheetItem]) -> bool {
    let Some(layout) = &support.layout else {
        return false;
    };
    let key = |s: &str| s.trim().to_lowercase();
    let labels: Vec<String> = layout.labels().into_iter().map(key).collect();
    if labels.len() < 2 {
        return false;
    }
    items.iter().filter_map(|i| i.table.as_ref()).any(|t| {
        let names: Vec<String> = t
            .row_labels
            .iter()
            .chain(&t.columns)
            .map(|s| key(s))
            .filter(|s| !s.is_empty())
            .collect();
        let shared = labels.iter().filter(|l| names.contains(l)).count();
        shared * 5 >= labels.len() * 3
    })
}

/// The sheet one audience gets for one version. Switched-off blocks and blocks with nothing to
/// print in this version are left out, items and scaffolds follow their `levels`, items are
/// numbered through the whole sheet (and references to a block's questions by number follow
/// the printed numbers, [`renumber_refs`]). Answers, evidence and teacher notes exist only for
/// [`Audience::Teacher`].
pub fn project(title: &str, content: &Content, level: Level, audience: Audience) -> Sheet {
    let teacher = audience == Audience::Teacher;
    let language = content.vocabulary_language_for(level);
    let mut no = 0;
    let mut blocks = Vec::new();
    for b in content.blocks.iter().filter(|b| b.enabled) {
        // Lettered below, once the blocks that print are known.
        let label = String::new();
        let shown = |levels: &[Level]| levels.contains(&level);
        // A block of one Bloom level whose questions are all in other versions (分層練習 made
        // before the 差異化學習單 redesign) is not part of this one.
        if b.bloom.is_some() && !b.items.is_empty() && !b.items.iter().any(|i| shown(&i.levels)) {
            continue;
        }
        // The block's own question numbers and the numbers this version prints for them.
        let printed: HashMap<usize, usize> = b
            .items
            .iter()
            .filter(|i| shown(&i.levels))
            .enumerate()
            .filter_map(|(k, i)| own_number(&i.id).map(|own| (own, no + k + 1)))
            .collect();
        let refs = |text: &str| renumber_refs(text, &printed);
        let items = b
            .items
            .iter()
            .filter(|i| shown(&i.levels))
            .map(|i| {
                no += 1;
                project_item(i, no, level, teacher, content, &refs)
            })
            .collect::<Vec<SheetItem>>();
        let bloom_summary = teacher
            .then(|| {
                let counts: Vec<(Bloom, usize)> = Bloom::ALL
                    .into_iter()
                    .map(|bl| {
                        let n = items.iter().filter(|it| it.bloom == Some(Some(bl))).count();
                        (bl, n)
                    })
                    .filter(|(_, n)| *n > 0)
                    .collect();
                (!counts.is_empty()).then(|| crate::worksheet::bloom::summary(&counts))
            })
            .flatten();
        let scaffolds: Vec<&Scaffold> = b
            .scaffolds
            .iter()
            .filter(|s| shown(&s.levels) && !exit_ticket_default_steps(b, s))
            .collect();
        blocks.push(SheetBlock {
            id: b.id.clone(),
            kind: b.kind,
            label,
            title: b.title.trim().to_string(),
            instructions: refs(&without_steps_lead(&b.instructions)),
            // A procedural scaffold with a heading of its own is a box (below).
            steps: scaffolds
                .iter()
                .filter(|s| s.kind_type == ScaffoldType::Procedural && s.own_heading().is_none())
                .flat_map(|s| s.steps.iter())
                .map(|s| refs(s.trim()))
                .filter(|s| !s.is_empty())
                .collect(),
            // Set below, once the steps are known.
            steps_lead: String::new(),
            vocabulary: b
                .vocabulary
                .iter()
                .filter(|v| !v.word.trim().is_empty())
                .map(|v| SheetWord {
                    word: v.word.trim().to_string(),
                    level: v.level,
                    pos: v.pos.trim().to_string(),
                    // A 單字學習單 is all English: no Chinese stands in for a missing
                    // English meaning.
                    definition: if b.word_step.is_some() && language == VocabLang::En {
                        v.definition.trim().to_string()
                    } else {
                        v.meaning(language).into_owned()
                    },
                    task_word: v.task_word,
                })
                .collect(),
            // The one place a support's heading meets its text: every printed form (preview,
            // 複製, DOCX, PDF) shows the heading once. A chart that repeats a question's table
            // is left out: the question asks for it already.
            supports: project_supports(&scaffolds, &refs)
                .into_iter()
                .filter(|s| !repeats_a_table(s, &items))
                .collect(),
            items,
            teacher_notes: (teacher && !b.teacher_notes.trim().is_empty())
                .then(|| b.teacher_notes.trim().to_string()),
            bloom_summary,
            images: Vec::new(),
            original_text: Vec::new(),
            glosses: b
                .glosses
                .iter()
                .filter(|g| shown(&g.levels) && !g.word.trim().is_empty())
                .map(|g| SheetGloss {
                    word: g.word.trim().to_string(),
                    pos: g.pos.trim().to_string(),
                    meaning_zh: g.meaning_zh.trim().to_string(),
                    definition_en: g.definition_en.trim().to_string(),
                    added: false,
                })
                .collect(),
        });
    }
    blocks.retain(has_content);
    // 自己找規則: the rule leaves the sheet for a last page of its own, wherever the teacher
    // moved it.
    let is_rule = |b: &SheetBlock| {
        content.discovers()
            && content.block(&b.id).and_then(|c| c.pattern_step) == Some(PatternStep::Rule)
    };
    let last_page = blocks.iter().position(is_rule).map(|at| blocks.remove(at));
    for b in &mut blocks {
        if !b.steps.is_empty() {
            b.steps_lead = STEPS_LEAD.to_string();
        }
    }
    let mut lettered = 0;
    for b in &mut blocks {
        if b.kind != BlockKind::ExitTicket {
            b.label = letter(lettered);
            lettered += 1;
            // 「Part B · Look Closer」 follows the printed letter.
            if let Some((_, name)) = crate::worksheet::bloom::split_part_title(&b.title) {
                b.title = format!("Part {} · {name}", b.label);
            }
        }
    }
    let differentiated = content
        .blocks
        .iter()
        .any(|b| b.enabled && b.items.iter().any(|i| !i.tiers.is_empty()));
    // 字詞表放在學習單最後: the tables leave their blocks (a block that only had a table was kept
    // above) and print once, after the last block.
    let mut end_words: Vec<SheetWord> = Vec::new();
    if content.vocabulary_at_end {
        for b in &mut blocks {
            for w in std::mem::take(&mut b.vocabulary) {
                let key = w.word.to_lowercase();
                if !end_words.iter().any(|x| x.word.to_lowercase() == key) {
                    end_words.push(w);
                }
            }
        }
    }
    drop_repeated_word_list(&mut blocks, &end_words);
    Sheet {
        title: title.trim().to_string(),
        level,
        audience,
        version_code: tiered::version_code(&content.levels, &content.student_order, level),
        tiering_note: (teacher && differentiated).then(|| {
            match content.differentiated_from {
                Some(_) => tiered::TIERED_REASON,
                None => tiered::OLD_TIERED_REASON,
            }
            .to_string()
        }),
        design_reason: content
            .class_design
            .as_ref()
            .filter(|_| teacher)
            .map(|d| d.reason_zh.clone()),
        // Before the last page the objective would tell the rule: the teacher's version only.
        objectives: if (content.discovers() && teacher)
            || (!content.discovers() && content.show_objectives)
        {
            content
                .objectives
                .iter()
                .map(|o| o.student_facing_en.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect()
        } else {
            Vec::new()
        },
        blocks,
        end_words,
        overlay: None,
        last_page,
        end_text: None,
    }
}

#[cfg(test)]
mod item_frame_tests {
    use super::*;

    use crate::worksheet::schemas::RawScaffoldSet;

    use crate::worksheet::schemas::{RawItemFrame, RawItemHint, RawProcedure};
    use crate::worksheet::{
        Audience, Block, Content, Item, Level, KIND_FRAMES, KIND_GUIDING, KIND_STEPS,
        KIND_WORD_LIST,
    };

    fn item(id: &str, format: &str) -> Item {
        Item {
            id: id.into(),
            answer_format: Some(format.into()),
            prompt: format!("Question {id}?"),
            levels: Level::ALL.to_vec(),
            ..Item::default()
        }
    }

    fn set() -> RawScaffoldSet {
        RawScaffoldSet {
            target: "b1".into(),
            verbal: vec![
                crate::worksheet::schemas::RawSupport {
                    kind: KIND_FRAMES.into(),
                    content_en: "I think ___.".into(),
                },
                crate::worksheet::schemas::RawSupport {
                    kind: KIND_GUIDING.into(),
                    content_en: "Who? What? Why?".into(),
                },
                crate::worksheet::schemas::RawSupport {
                    kind: KIND_WORD_LIST.into(),
                    content_en: "Word bank: because".into(),
                },
            ],
            instructional: Vec::new(),
            procedural: vec![RawProcedure {
                kind: KIND_STEPS.into(),
                steps_en: vec!["Read.".into(), "Write.".into()],
                review: Vec::new(),
            }],
            item_frames: vec![
                RawItemFrame {
                    item_no: 1,
                    frame_en: "Hello, everyone. My answer is ___ because ___. Thank you.".into(),
                },
                RawItemFrame {
                    item_no: 2,
                    frame_en: "Hi, everyone. I chose ___ because ___. Thanks for listening.".into(),
                },
            ],
            item_hints: vec![RawItemHint {
                item_no: 2,
                hint_en: "Look at paragraph 2.".into(),
            }],
        }
    }

    fn block() -> Block {
        Block {
            id: "b1".into(),
            items: vec![item("b1-i1", "簡答題"), item("b1-i2", "選擇題")],
            ..Block::default()
        }
    }

    #[test]
    fn frames_and_hints_go_on_their_questions_instead_of_the_pooled_boxes() {
        let mut b = block();
        attach_scaffolds(&mut b, Some(&set()), &Level::ALL, &[]);
        assert!(b.items[0].frame.starts_with("Hello, everyone."));
        // Every question is shared aloud (issue #272): a 選擇題 has its frame too.
        assert!(b.items[1].frame.starts_with("Hi, everyone. I chose ___"));
        assert_eq!(b.items[1].hint, "Look at paragraph 2.");
        let kinds: Vec<&str> = b.scaffolds.iter().map(|s| s.kind.as_str()).collect();
        assert!(
            !kinds.contains(&KIND_FRAMES) && !kinds.contains(&KIND_GUIDING),
            "{kinds:?}"
        );
        assert!(kinds.contains(&KIND_WORD_LIST) && kinds.contains(&KIND_STEPS));
    }

    #[test]
    fn frames_are_left_out_when_the_teacher_ticked_other_supports_only() {
        let mut b = block();
        attach_scaffolds(&mut b, Some(&set()), &Level::ALL, &[KIND_WORD_LIST]);
        assert_eq!(b.items[0].frame, "");
        assert_eq!(b.items[1].hint, "");
        let kinds: Vec<&str> = b.scaffolds.iter().map(|s| s.kind.as_str()).collect();
        assert!(kinds.contains(&KIND_FRAMES), "{kinds:?}");
    }

    #[test]
    fn a_frame_prints_under_its_question_in_the_versions_that_print_frames() {
        let mut b = block();
        attach_scaffolds(&mut b, Some(&set()), &Level::ALL, &[]);
        let content = Content {
            levels: Level::ALL.to_vec(),
            blocks: vec![b],
            ..Content::default()
        };
        for audience in [Audience::Student, Audience::Teacher] {
            let basic = project("T", &content, Level::Basic, audience);
            let standard = project("T", &content, Level::Standard, audience);
            let advanced = project("T", &content, Level::Advanced, audience);
            assert!(basic.blocks[0].items[0].frame.is_some());
            assert!(standard.blocks[0].items[0].frame.is_some());
            assert_eq!(advanced.blocks[0].items[0].frame, None);
            assert!(basic.blocks[0].items[1].frame.is_some());
            assert_eq!(
                basic.blocks[0].items[1].hint.as_deref(),
                Some("Look at paragraph 2.")
            );
            let units = text_units(&basic);
            assert!(units
                .iter()
                .any(|u| u.kind == UnitKind::ItemFrame && u.place.ends_with("第 1 題句型框架")));
        }
        // An advanced-only worksheet keeps its frames.
        let only = Content {
            levels: vec![Level::Advanced],
            ..content
        };
        assert!(
            project("T", &only, Level::Advanced, Audience::Student).blocks[0].items[0]
                .frame
                .is_some()
        );
    }
}

#[cfg(test)]
mod item_ref_tests {
    use super::*;
    use std::collections::HashMap;

    use crate::worksheet::frames::without_own_number;

    use crate::worksheet::{
        Audience, Block, BlockKind, Content, Item, Level, Origin, Scaffold, ScaffoldType,
        KIND_STEPS,
    };

    fn item(id: &str, levels: &[Level], prompt: &str) -> Item {
        Item {
            id: id.into(),
            answer_format: Some("簡答題".into()),
            prompt: prompt.into(),
            levels: levels.to_vec(),
            origin: Origin::Ai,
            ..Item::default()
        }
    }

    fn steps(block: &str, steps: &[&str], levels: &[Level]) -> Scaffold {
        Scaffold {
            id: format!("{block}-sp1"),
            kind_type: ScaffoldType::Procedural,
            kind: KIND_STEPS.into(),
            content: String::new(),
            steps: steps.iter().map(|s| s.to_string()).collect(),
            levels: levels.to_vec(),
            auto: true,
            origin: Origin::Ai,
            heading: None,
            bank: None,
            review: Vec::new(),
        }
    }

    /// A warm-up of three questions (printed 1–3), then a block whose own questions 1–3 print
    /// as 4–6 (its question 3 is in the advanced version only).
    fn content() -> Content {
        let all = Level::ALL.to_vec();
        let warm = Block {
            id: WARMUP_ID.into(),
            kind: BlockKind::Warmup,
            title: "Warm-up".into(),
            instructions: "In this activity, you will answer question 1 first.".into(),
            items: (1..=3)
                .map(|n| item(&format!("{WARMUP_ID}-i{n}"), &all, "Warm-up question."))
                .collect(),
            ..Block::default()
        };
        let act = Block {
            id: "b2".into(),
            title: "Paragraphs 1–3".into(),
            instructions:
                "Paragraphs 1–3 introduce the poet. Watch your teacher answer question 1 first."
                    .into(),
            items: vec![
                item("b2-i1", &all, "Who wrote the poem?"),
                item(
                    "b2-i2",
                    &all,
                    "Use your answer to item 1. What does the phrase mean?",
                ),
                item("b2-i3", &[Level::Advanced], "Why?"),
            ],
            scaffolds: vec![steps(
                "b2",
                &[
                    "Reread paragraphs 1–3.",
                    "Restate the phrase in item 2 in plain English.",
                    "Compare your answers to items 1 and 2.",
                    "Check Q2 against paragraph 2.",
                ],
                &all,
            )],
            ..Block::default()
        };
        Content {
            blocks: vec![warm, act],
            levels: all,
            ..Content::default()
        }
    }

    #[test]
    fn references_by_number_follow_the_printed_numbers() {
        let sheet = project("T", &content(), Level::Standard, Audience::Student);
        // The first block's numbers are already the printed ones.
        assert_eq!(
            sheet.blocks[0].instructions,
            "In this activity, you will answer question 1 first."
        );
        let b = &sheet.blocks[1];
        assert_eq!(b.items.iter().map(|i| i.no).collect::<Vec<_>>(), vec![4, 5]);
        assert_eq!(
            b.instructions,
            "Paragraphs 1–3 introduce the poet. Watch your teacher answer question 4 first."
        );
        assert_eq!(
            b.steps,
            vec![
                "Reread paragraphs 1–3.",
                "Restate the phrase in item 5 in plain English.",
                "Compare your answers to items 4 and 5.",
                "Check Q5 against paragraph 2.",
            ]
        );
        assert_eq!(
            b.items[1].prompt,
            "Use your answer to item 4. What does the phrase mean?"
        );
    }

    #[test]
    fn a_question_missing_from_a_version_keeps_its_number() {
        let mut c = content();
        c.blocks[1].scaffolds[0].steps = vec!["Answer item 3 last.".into()];
        let standard = project("T", &c, Level::Standard, Audience::Student);
        assert_eq!(standard.blocks[1].steps, vec!["Answer item 3 last."]);
        let advanced = project("T", &c, Level::Advanced, Audience::Student);
        assert_eq!(advanced.blocks[1].steps, vec!["Answer item 6 last."]);
    }

    #[test]
    fn only_question_references_change() {
        let printed: HashMap<usize, usize> = [(1, 7), (2, 8)].into_iter().collect();
        assert_eq!(
            renumber_refs("Questions 1–2, then paragraph 2 and step 1.", &printed),
            "Questions 7–8, then paragraph 2 and step 1."
        );
        assert_eq!(
            renumber_refs("items 1, 2 and 3", &printed),
            "items 7, 8 and 3"
        );
        assert_eq!(
            renumber_refs("Ask an inquiry 2 times.", &printed),
            "Ask an inquiry 2 times."
        );
        assert_eq!(
            renumber_refs("Line 12 of item 1", &printed),
            "Line 12 of item 7"
        );
    }

    #[test]
    fn a_number_written_into_the_prompt_does_not_print_twice() {
        for (written, printed) in [
            ("1. ______(n.) 峰會；高峰會議", "______(n.) 峰會；高峰會議"),
            ("2.______ (n.) 同盟", "______ (n.) 同盟"),
            ("(3) Why did they meet?", "Why did they meet?"),
            ("（4）為什麼？", "為什麼？"),
            ("5) Explain.", "Explain."),
            ("6、說明原因。", "說明原因。"),
            ("  7 . Name the leaders.", "Name the leaders."),
            // A number that starts the sentence, a prompt that is only a number, a year.
            ("3.5 million people watched.", "3.5 million people watched."),
            ("1.", "1."),
            ("1945. The war ended.", "1945. The war ended."),
            ("Why did they meet?", "Why did they meet?"),
        ] {
            assert_eq!(without_own_number(written), printed, "{written}");
        }
        let mut c = content();
        c.blocks[1].items[0].prompt = "1. Who wrote the poem?".into();
        let sheet = project("T", &c, Level::Standard, Audience::Student);
        assert_eq!(sheet.blocks[1].items[0].no, 4);
        assert_eq!(sheet.blocks[1].items[0].prompt, "Who wrote the poem?");
    }
}

#[cfg(test)]
mod full_stop_tests {
    use super::with_full_stops;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn phrase_choices_end_with_a_full_stop() {
        assert_eq!(
            with_full_stops(v(&[
                "A debate with readers about difficult language",
                "Woodland walks with a friend who hesitated at forks",
                "A journey to find an unexplored forest.",
                "Edward Thomas",
            ])),
            v(&[
                "A debate with readers about difficult language.",
                "Woodland walks with a friend who hesitated at forks.",
                "A journey to find an unexplored forest.",
                "Edward Thomas.",
            ])
        );
    }

    #[test]
    fn short_choices_and_closing_marks_stay() {
        assert_eq!(
            with_full_stops(v(&["1915", "1916", "True"])),
            v(&["1915", "1916", "True"])
        );
        assert_eq!(
            with_full_stops(v(&[
                "Why did he choose it?",
                "“readers from all walks of life”",
                "the other road (the left one)"
            ])),
            v(&[
                "Why did he choose it?",
                "“readers from all walks of life”",
                "the other road (the left one)"
            ])
        );
    }
}

#[cfg(test)]
mod steps_lead_tests {
    use super::*;

    use crate::worksheet::{Audience, Block, Content, Item, Level};

    #[test]
    fn the_lead_is_printed_above_steps_and_not_twice() {
        assert_eq!(
            without_steps_lead("Paragraphs 4–6 show two roads. Follow the steps below."),
            "Paragraphs 4–6 show two roads."
        );
        assert_eq!(
            without_steps_lead("Paragraphs 4–6 show two roads. follow the steps below:"),
            "Paragraphs 4–6 show two roads."
        );
        assert_eq!(without_steps_lead("Read and think."), "Read and think.");
        let all = Level::ALL.to_vec();
        let mut with_steps = Block {
            id: "b1".into(),
            title: "Paragraphs 4–6".into(),
            instructions: "Paragraphs 4–6 show two roads. Follow the steps below.".into(),
            items: vec![Item {
                id: "b1-i1".into(),
                prompt: "Why?".into(),
                levels: all.clone(),
                ..Item::default()
            }],
            ..Block::default()
        };
        attach_scaffolds(&mut with_steps, None, &all, &[]);
        let without_steps = Block {
            id: "b2".into(),
            title: "Notes".into(),
            instructions: "Read the notes.".into(),
            ..Block::default()
        };
        let content = Content {
            blocks: vec![with_steps, without_steps],
            levels: all,
            ..Content::default()
        };
        let sheet = project("T", &content, Level::Standard, Audience::Student);
        assert!(!sheet.blocks[0].steps.is_empty());
        assert_eq!(sheet.blocks[0].steps_lead, STEPS_LEAD);
        assert_eq!(
            sheet.blocks[0].instructions,
            "Paragraphs 4–6 show two roads."
        );
        assert!(sheet.blocks[1].steps.is_empty());
        assert!(sheet.blocks[1].steps_lead.is_empty());
    }
}

#[cfg(test)]
mod exit_ticket_steps_tests {
    use super::*;

    use crate::worksheet::{
        Audience, Block, BlockKind, Content, Item, Level, Origin, Scaffold, ScaffoldType,
        KIND_STEPS,
    };

    fn exit(scaffolds: Vec<Scaffold>) -> Content {
        let all = Level::ALL.to_vec();
        Content {
            blocks: vec![Block {
                id: EXIT_ID.into(),
                kind: BlockKind::ExitTicket,
                title: "Exit ticket".into(),
                instructions: "Answer these before you leave.".into(),
                items: vec![Item {
                    id: format!("{EXIT_ID}-i1"),
                    prompt: "What did you learn?".into(),
                    levels: all.clone(),
                    ..Item::default()
                }],
                scaffolds,
                ..Block::default()
            }],
            levels: all,
            ..Content::default()
        }
    }

    fn steps(origin: Origin, text: &str) -> Scaffold {
        Scaffold {
            id: "exit-sp".into(),
            kind_type: ScaffoldType::Procedural,
            kind: KIND_STEPS.into(),
            content: String::new(),
            steps: vec![text.into()],
            levels: Level::ALL.to_vec(),
            auto: origin == Origin::Ai,
            origin,
            heading: None,
            bank: None,
            review: Vec::new(),
        }
    }

    #[test]
    fn a_new_exit_ticket_gets_no_steps() {
        let mut c = exit(Vec::new());
        attach_scaffolds(&mut c.blocks[0], None, &Level::ALL, &[]);
        assert!(c.blocks[0]
            .scaffolds
            .iter()
            .all(|s| s.kind_type != ScaffoldType::Procedural));
        let sheet = project("T", &c, Level::Standard, Audience::Student);
        assert!(sheet.blocks[0].steps.is_empty());
        assert!(sheet.blocks[0].steps_lead.is_empty());
    }

    #[test]
    fn old_default_steps_do_not_print_but_the_teachers_own_do() {
        let old = exit(vec![steps(
            Origin::Ai,
            "Answer on your own. Do not look back at your notes.",
        )]);
        let sheet = project("T", &old, Level::Standard, Audience::Student);
        assert!(sheet.blocks[0].steps.is_empty());
        let own = exit(vec![steps(Origin::Teacher, "Swap papers with a partner.")]);
        let sheet = project("T", &own, Level::Standard, Audience::Student);
        assert_eq!(sheet.blocks[0].steps, vec!["Swap papers with a partner."]);
    }
}
