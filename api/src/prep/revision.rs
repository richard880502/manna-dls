//! The core edit helpers for a worksheet's blocks, shared by the prep chat tools.

use std::collections::HashMap;

use super::RawChange;
use super::CHANGE_ITEMS_MAX;
use crate::text::clip_chars;
use crate::validation::MAX_ID_CHARS;
use crate::worksheet::checks::{evaluate_section, CleanSection, CleanSectionItem, SectionCtx};
use crate::worksheet::revise::sheet_index;
use crate::worksheet::schemas::{RawOutItem, RawSectionOut};
use crate::worksheet::store::Worksheet;
use crate::worksheet::table::{self, RawTable};

use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    Audience, Block, Content, Item, ItemTable, Level, Organizer, Origin, FMT_ORGANIZER, FMT_TABLE,
};

/// A block's name in the reply: 「B 區」, or its title when it is not lettered.
pub(super) fn block_name(label: &str, title: &str) -> String {
    if label.is_empty() {
        format!("「{}」", clip_chars(title.trim(), 30))
    } else {
        format!("{label} 區")
    }
}

/// Letters of the blocks as the sheet of the worksheet's first level shows them.
pub(super) fn labels(ws: &Worksheet, content: &Content) -> HashMap<String, String> {
    let level = content.levels.first().copied().unwrap_or(Level::Standard);
    sheet_index(&ws.title, content, level, Audience::Teacher).0
}

/// One block change of a revision, checked like a template block: fixed answer-format labels,
/// well-formed closed items, no answer in the stem, dictionary syllables, at most 12 items, and
/// a 表格整理 item's table like a generated one (real English headings, row labels; a placeholder
/// heading is repaired from the headings the question names, else the change fails). A 表格整理
/// question copied back without a table keeps the one `block` has while the question is the same.
/// `passage` is the material's text; `objectives` the sheet's objectives
/// ([`crate::worksheet::checks::objective_lines`]), which no question may copy
/// (`checks::copied_objective`).
/// Returns the cleaned change, or why it cannot be applied (one line per failed check; nothing is
/// written anywhere).
pub(crate) fn check_block_change(
    change: &RawChange,
    block: &Block,
    passage: &str,
    objectives: &[String],
) -> Result<CleanSection, Vec<String>> {
    let ctx = SectionCtx {
        passage,
        item_count: CHANGE_ITEMS_MAX,
        needs_external: false,
        // A revision may write a 表格整理 table; students read English only.
        tables_asked: true,
        english_tables: true,
        objectives,
    };
    let mut items = change.items.clone();
    for (k, it) in items.iter_mut().enumerate() {
        keep_table_when_left_out(it, block.items.get(k));
    }
    let section = RawSectionOut {
        title: change.title.clone(),
        instructions: change.instructions.clone(),
        scaffold: String::new(),
        supports: Vec::new(),
        items,
    };
    let e = evaluate_section(&section, &ctx);
    match e.output {
        Some(out) if !e.needs_repair() => Ok(out),
        _ => {
            let failed: Vec<String> = e
                .results
                .iter()
                .filter(|r| !r.passed)
                .map(|r| r.detail.clone().unwrap_or_else(|| r.name.to_string()))
                .collect();
            Err(if failed.is_empty() {
                vec!["沒有通過檢查。".to_string()]
            } else {
                failed
            })
        }
    }
}

/// The sheet's objectives as the check of a block change reads them.
pub(crate) fn sheet_objectives(content: &Content) -> Vec<String> {
    crate::worksheet::checks::objective_lines(
        content
            .objectives
            .iter()
            .map(|o| (o.text.as_str(), o.student_facing_en.as_str())),
    )
}

/// A 表格整理 question the model copies back without a table (it is only changing something
/// else) keeps the table it has, as long as the question is the same and the table is fit to
/// print. Otherwise the table is checked like a generated one: a new question names its own
/// columns, or the model is asked for them.
fn keep_table_when_left_out(it: &mut RawOutItem, old: Option<&Item>) {
    if it.answer_format.trim() != FMT_TABLE || it.table.is_some() {
        return;
    }
    let Some(old) = old
        .filter(|o| o.format() == Some(AnswerFormat::Table) && o.prompt.trim() == it.prompt.trim())
    else {
        return;
    };
    let Some(table) = old.table.as_ref() else {
        return;
    };
    if table.columns.len() >= 2 && !table.columns.iter().any(|c| table::is_placeholder(c)) {
        it.table = Some(RawTable::from(table));
    }
}

/// An item id unique in the worksheet (≤ 40 characters).
fn item_id(block_id: &str, turn_id: i64, block_no: usize, k: usize) -> String {
    let id = format!("{block_id}-v{turn_id}i{k}");
    if id.chars().count() <= MAX_ID_CHARS {
        id
    } else {
        format!("v{turn_id}b{block_no}i{k}")
    }
}

/// The versions a revised item appears in: those of the item it replaces (same position);
/// otherwise all of the worksheet's (a 差異化學習單 has every question in all three). Always
/// some of the worksheet's versions (all of them when nothing is left).
fn revised_levels(replaced: Option<&Item>, levels: &[Level]) -> Vec<Level> {
    let kept: Vec<Level> = match replaced {
        Some(old) => levels
            .iter()
            .copied()
            .filter(|l| old.levels.contains(l))
            .collect(),
        None => Vec::new(),
    };
    if kept.is_empty() {
        levels.to_vec()
    } else {
        kept
    }
}

/// The table of a revised question: the one the model wrote (a table it copied back unchanged
/// stays as stored, with its row count); without one, the table of the question it replaces while
/// the question is the same. Only a 表格整理 question has one.
fn revised_table(replaced: Option<&Item>, it: &CleanSectionItem) -> Option<ItemTable> {
    if it.answer_format != FMT_TABLE {
        return None;
    }
    let old = replaced.and_then(|i| i.table.as_ref());
    match &it.table {
        Some(t) if old.is_some_and(|o| RawTable::from(o) == *t) => old.cloned(),
        Some(t) => Some(t.to_item_table()),
        None => replaced
            .filter(|i| i.prompt.trim() == it.prompt.trim())
            .and_then(|i| i.table.clone()),
    }
}

/// Whether a revised question is still the one it replaces: the same stem and answer format.
/// Its hint and sentence frame were written for that question, so they stay only then (a
/// choice question rewritten as a short answer kept a hint about a sentence starter, #536).
fn same_question(replaced: &Item, it: &CleanSectionItem) -> bool {
    let format = replaced.format();
    replaced.prompt.trim() == it.prompt.trim()
        && format.as_ref().map_or("", AnswerFormat::as_str) == it.answer_format.trim()
}

/// `old` with the change applied. Like the exit ticket's purpose, an item's Bloom label and
/// versions stay with its position, its hint and frame with the same question
/// ([`same_question`]); a new item takes the block's Bloom level (blocks made per Bloom level
/// have one) and every version.
pub(super) fn revised_block(
    old: &Block,
    out: &CleanSection,
    levels: &[Level],
    turn_id: i64,
    no: usize,
) -> Block {
    let mut block = old.clone();
    if !out.title.trim().is_empty() {
        block.title = out.title.clone();
    }
    block.instructions = out.instructions.clone();
    block.items = out
        .items
        .iter()
        .enumerate()
        .map(|(k, it)| {
            let replaced = old.items.get(k);
            let bloom = match replaced {
                Some(i) => i.bloom,
                None => old.bloom,
            };
            Item {
                id: item_id(&old.id, turn_id, no, k + 1),
                answer_format: Some(AnswerFormat::from(it.answer_format.as_str())),
                prompt: it.prompt.clone(),
                options: it.options.clone(),
                answer: it.answer.clone(),
                evidence: it.evidence.clone().unwrap_or_default(),
                purpose: replaced.and_then(|i| i.purpose),
                levels: revised_levels(replaced, levels),
                origin: Origin::Ai,
                bloom,
                // The hint and the frame fit the question they were written for only.
                hint: replaced
                    .filter(|i| same_question(i, it))
                    .map(|i| i.hint.clone())
                    .unwrap_or_default(),
                frame: replaced
                    .filter(|i| same_question(i, it))
                    .map(|i| i.frame.clone())
                    .unwrap_or_default(),
                suggested_start: replaced
                    .filter(|i| same_question(i, it))
                    .map(|i| i.suggested_start.clone())
                    .unwrap_or_default(),
                suggested_share: replaced
                    .filter(|i| same_question(i, it))
                    .map(|i| i.suggested_share.clone())
                    .unwrap_or_default(),
                // A 差異化學習單 question keeps its versions' support only while the question
                // itself is unchanged: a cloze cut from the old answer would not fit a new one.
                tiers: replaced
                    .filter(|i| i.prompt.trim() == it.prompt.trim())
                    .map(|i| i.tiers.clone())
                    .unwrap_or_default(),
                // The same for the teacher's table: a new prompt names its own columns.
                table: revised_table(replaced, it),
                kept_options: Vec::new(),
                suggested_option_indices: Vec::new(),
                // The revision's schema has no organizer: a question that stays 圖像組織 keeps
                // the one it had; when nothing is kept and the new format is 圖像組織, make a
                // T-chart organizer from the question's own words (#597).
                organizer: it.organizer.clone().or_else(|| {
                    replaced
                        .filter(|i| {
                            i.format() == Some(AnswerFormat::from(it.answer_format.as_str()))
                        })
                        .and_then(|i| i.organizer.clone())
                        .or_else(|| {
                            if it.answer_format == FMT_ORGANIZER {
                                Some(Organizer::for_prompt(&it.prompt))
                            } else {
                                None
                            }
                        })
                }),
            }
        })
        .collect();
    block.message = None;
    block
}

pub(super) fn same_content(a: &Block, b: &Block) -> bool {
    let items = |x: &Block| -> Vec<(Option<String>, String, Vec<String>, String)> {
        x.items
            .iter()
            .map(|i| {
                (
                    i.format().map(String::from),
                    i.prompt.clone(),
                    i.options.clone(),
                    i.answer.clone(),
                )
            })
            .collect()
    };
    a.title == b.title && a.instructions == b.instructions && items(a) == items(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::Bloom;
    use crate::worksheet::FMT_SHORT;

    fn content() -> Content {
        Content {
            blocks: vec![Block {
                id: "b1".into(),
                title: "Details".into(),
                items: vec![Item {
                    id: "b1-i1".into(),
                    answer_format: Some(FMT_SHORT.into()),
                    prompt: "Why did she put it there?".into(),
                    answer: "To help people.".into(),
                    levels: vec![Level::Standard],
                    ..Item::default()
                }],
                ..Block::default()
            }],
            levels: vec![Level::Standard],
            ..Content::default()
        }
    }

    fn change(format: &str) -> RawChange {
        RawChange {
            title: "Details".into(),
            instructions: "Answer.".into(),
            items: vec![RawOutItem {
                answer_format: format.into(),
                prompt: "Why did she put it there? (revised)".into(),
                options: vec![],
                answer: "To help people.".into(),
                bloom: None,
                organizer: None,
                table: None,
            }],
        }
    }

    #[test]
    fn a_change_with_a_label_outside_the_set_is_refused() {
        let c = content();
        assert!(check_block_change(&change(FMT_SHORT), &c.blocks[0], "text", &[]).is_ok());
        let reasons = check_block_change(&change("連連看"), &c.blocks[0], "text", &[]).unwrap_err();
        assert!(!reasons.is_empty());
    }

    #[test]
    fn revised_items_get_new_ids_and_keep_their_versions() {
        let c = content();
        let section = check_block_change(&change(FMT_SHORT), &c.blocks[0], "text", &[]).unwrap();
        let levels = [Level::Basic, Level::Standard];
        let b = revised_block(&c.blocks[0], &section, &levels, 7, 1);
        assert_eq!(b.items[0].id, "b1-v7i1");
        assert_eq!(b.items[0].levels, [Level::Standard], "by position");
        assert_eq!(b.items[0].origin, Origin::Ai);
        assert!(!same_content(&c.blocks[0], &b));
        assert_eq!(item_id(&"x".repeat(40), 7, 2, 3), "v7b2i3");
    }

    #[test]
    fn revised_block_makes_an_organizer_for_a_new_organizer_format() {
        let c = content();
        let section =
            check_block_change(&change(FMT_ORGANIZER), &c.blocks[0], "text", &[]).unwrap();
        let levels = [Level::Standard];
        let b = revised_block(&c.blocks[0], &section, &levels, 7, 1);
        assert!(b.items[0].organizer.is_some());
        assert_eq!(
            b.items[0].organizer.as_ref().unwrap().kind,
            crate::worksheet::OrganizerKind::TChart
        );
    }

    fn table_change(prompt: &str, columns: &[&str], rows: &[&str]) -> RawChange {
        RawChange {
            title: String::new(),
            instructions: "Compare.".into(),
            items: vec![RawOutItem {
                answer_format: FMT_TABLE.into(),
                prompt: prompt.into(),
                options: Vec::new(),
                answer: "Answers vary.".into(),
                bloom: None,
                organizer: None,
                table: Some(RawTable {
                    columns: columns.iter().map(|c| c.to_string()).collect(),
                    row_labels: rows.iter().map(|c| c.to_string()).collect(),
                    label_heading: String::new(),
                }),
            }],
        }
    }

    #[test]
    fn a_block_change_may_carry_a_checked_table() {
        let c = content();
        let block = &c.blocks[0];
        let named = "Complete a T-chart with two columns: Reading One and Reading Two.";
        let ok = check_block_change(
            &table_change(
                named,
                &["Reading One", "Reading Two"],
                &["Claim", "Evidence"],
            ),
            block,
            "text",
            &[],
        )
        .unwrap();
        let t = ok.items[0].table.clone().unwrap();
        assert_eq!(t.columns, ["Reading One", "Reading Two"]);
        assert_eq!(t.row_labels, ["Claim", "Evidence"]);
        let stored = revised_table(None, &ok.items[0]).unwrap();
        assert_eq!((stored.rows, stored.row_labels.len()), (2, 2));
        // 「Column 1」 over a question that names its columns: repaired.
        let fixed = check_block_change(
            &table_change(named, &["Column 1", "Column 2"], &["Claim"]),
            block,
            "text",
            &[],
        )
        .unwrap();
        assert_eq!(
            fixed.items[0].table.as_ref().unwrap().columns,
            ["Reading One", "Reading Two"]
        );
        // Placeholders and nothing to repair them from: refused with the reasons.
        let bad = check_block_change(
            &table_change("Complete the table.", &["Column 1", "Column 2"], &[]),
            block,
            "text",
            &[],
        );
        assert!(!bad.unwrap_err().is_empty());
        // Chinese headings are not for students.
        assert!(check_block_change(
            &table_change(named, &["優點", "Cons"], &["Claim"]),
            block,
            "text",
            &[]
        )
        .is_err());
        // A table on another format is dropped, not stored.
        let mut other = table_change(named, &["A", "B"], &["Claim"]);
        other.items[0].answer_format = FMT_SHORT.into();
        let out = check_block_change(&other, block, "text", &[]).unwrap();
        assert!(revised_table(None, &out.items[0]).is_none());
    }

    #[test]
    fn a_table_copied_back_without_changes_is_kept_as_stored() {
        let mut c = content();
        let stored = ItemTable {
            columns: vec!["Reading One".into(), "Reading Two".into()],
            rows: 2,
            row_labels: vec!["Claim".into(), "Evidence".into()],
            label_heading: String::new(),
        };
        let prompt = "Complete a T-chart with two columns: Reading One and Reading Two.";
        c.blocks[0].items[0].answer_format = Some(FMT_TABLE.into());
        c.blocks[0].items[0].prompt = prompt.into();
        c.blocks[0].items[0].table = Some(stored.clone());
        let mut change = table_change(prompt, &[], &[]);
        change.items[0].table = None;
        let out = check_block_change(&change, &c.blocks[0], "text", &[]).unwrap();
        let b = revised_block(&c.blocks[0], &out, &[Level::Standard], 9, 1);
        assert_eq!(b.items[0].table, Some(stored), "rows and headings stay");
    }

    #[test]
    fn revised_items_keep_their_versions_by_position() {
        let all = Level::ALL;
        let old = Block {
            id: "b4".into(),
            title: "Part D · Look Closer".into(),
            bloom: Some(Bloom::Analyze),
            items: vec![Item {
                id: "b4-i1".into(),
                levels: vec![Level::Advanced],
                bloom: Some(Bloom::Analyze),
                hint: "Look at paragraph 2.".into(),
                ..Item::default()
            }],
            ..Block::default()
        };
        let section = |n: usize| CleanSection {
            title: "Part D · Look Closer".into(),
            instructions: "Answer.".into(),
            items: (0..n)
                .map(|k| crate::worksheet::checks::CleanSectionItem {
                    answer_format: FMT_SHORT.into(),
                    prompt: format!("Why? {k}"),
                    options: vec![],
                    answer: "Because.".into(),
                    evidence: None,
                    bloom: None,
                    organizer: None,
                    table: None,
                })
                .collect(),
            scaffold: String::new(),
        };
        let b = revised_block(&old, &section(2), &all, 9, 1);
        // The replaced item keeps its versions and label; its hint was written for the question
        // it replaces, which was rewritten, so it goes (#536). A new one is in every version (a
        // 差異化學習單 has every question in all three) with the block's level.
        assert_eq!(b.items[0].levels, [Level::Advanced]);
        assert_eq!(b.items[0].bloom, Some(Bloom::Analyze));
        assert_eq!(b.items[0].hint, "");
        assert_eq!(b.items[1].levels, all);
        assert_eq!(b.items[1].bloom, Some(Bloom::Analyze));
        assert_eq!(b.items[1].hint, "");
        // Versions the worksheet no longer has are left out; none left → all of them.
        let only = [Level::Basic];
        let b = revised_block(&old, &section(2), &only, 9, 1);
        assert_eq!(b.items[0].levels, only);
        assert_eq!(b.items[1].levels, only);
        // A new item without a level: every version.
        let plain = Block {
            bloom: None,
            items: vec![],
            ..old.clone()
        };
        let b = revised_block(&plain, &section(1), &all, 9, 1);
        assert_eq!(b.items[0].levels, all);
        assert_eq!(b.items[0].bloom, None);
    }

    #[test]
    fn a_revised_differentiated_question_keeps_its_versions_only_while_unchanged() {
        let tier = |level| crate::worksheet::ItemTier {
            level,
            support_kind: crate::worksheet::SupportKind::None,
            model_sentence: String::new(),
            support: vec![],
            word_bank: vec![],
            answer: "Because.".into(),
            scoring: "完整句".into(),
            ..Default::default()
        };
        let old = Block {
            id: "b1".into(),
            bloom: Some(Bloom::Analyze),
            items: vec![
                Item {
                    id: "b1-i1".into(),
                    prompt: "Why? 0".into(),
                    levels: Level::ALL.to_vec(),
                    tiers: Level::ALL.into_iter().map(tier).collect(),
                    ..Item::default()
                },
                Item {
                    id: "b1-i2".into(),
                    prompt: "Old question".into(),
                    levels: Level::ALL.to_vec(),
                    tiers: Level::ALL.into_iter().map(tier).collect(),
                    ..Item::default()
                },
            ],
            ..Block::default()
        };
        let section = CleanSection {
            title: String::new(),
            instructions: String::new(),
            items: ["Why? 0", "A new question?"]
                .iter()
                .map(|p| crate::worksheet::checks::CleanSectionItem {
                    answer_format: FMT_SHORT.into(),
                    prompt: p.to_string(),
                    options: vec![],
                    answer: "Because.".into(),
                    evidence: None,
                    bloom: None,
                    organizer: None,
                    table: None,
                })
                .collect(),
            scaffold: String::new(),
        };
        let b = revised_block(&old, &section, &Level::ALL, 9, 1);
        assert_eq!(
            b.items[0].tiers.len(),
            3,
            "same question: its versions stay"
        );
        assert!(b.items[1].tiers.is_empty(), "a changed question loses them");
    }

    // #536: a hint and a frame belong to the question they were written for.
    #[test]
    fn a_hint_and_frame_stay_only_with_the_same_question() {
        use crate::worksheet::FMT_CHOICE;
        let replaced = Item {
            prompt: "Why did she put it there?".into(),
            answer_format: Some(FMT_SHORT.into()),
            ..Item::default()
        };
        let same = CleanSectionItem {
            answer_format: FMT_SHORT.to_string(),
            prompt: "  Why did she put it there? ".into(),
            options: vec![],
            answer: "To help people.".into(),
            evidence: None,
            bloom: None,
            organizer: None,
            table: None,
        };
        assert!(same_question(&replaced, &same));

        let other_format = CleanSectionItem {
            answer_format: FMT_CHOICE.to_string(),
            ..same.clone()
        };
        assert!(!same_question(&replaced, &other_format));

        let other_prompt = CleanSectionItem {
            prompt: "Why did she leave?".into(),
            ..same.clone()
        };
        assert!(!same_question(&replaced, &other_prompt));

        let bare = Item {
            prompt: "Why did she put it there?".into(),
            answer_format: None,
            ..Item::default()
        };
        let bare_section = CleanSectionItem {
            answer_format: "".into(),
            prompt: "Why did she put it there?".into(),
            options: vec![],
            answer: "To help people.".into(),
            evidence: None,
            bloom: None,
            organizer: None,
            table: None,
        };
        assert!(same_question(&bare, &bare_section));
    }

    // #536: a rewritten question must not keep the hint written for the old one.
    #[test]
    fn a_rewritten_question_drops_its_hint_and_frame() {
        let mut c = content();
        c.blocks[0].items[0].hint = "Look at paragraph 1.".into();
        c.blocks[0].items[0].frame = "She put it there because ___.".into();

        let unchanged = RawChange {
            title: "Details".into(),
            instructions: "Answer.".into(),
            items: vec![RawOutItem {
                answer_format: FMT_SHORT.to_string(),
                prompt: "Why did she put it there?".into(),
                options: vec![],
                answer: "To help people.".into(),
                bloom: None,
                organizer: None,
                table: None,
            }],
        };
        let section = check_block_change(&unchanged, &c.blocks[0], "text", &[]).unwrap();
        let b = revised_block(&c.blocks[0], &section, &[Level::Standard], 7, 1);
        assert_eq!(b.items[0].hint, "Look at paragraph 1.");
        assert_eq!(b.items[0].frame, "She put it there because ___.");

        let section = check_block_change(&change(FMT_SHORT), &c.blocks[0], "text", &[]).unwrap();
        let b = revised_block(&c.blocks[0], &section, &[Level::Standard], 7, 1);
        assert_eq!(b.items[0].hint, "");
        assert_eq!(b.items[0].frame, "");
    }
}
