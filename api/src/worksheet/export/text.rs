//! A printed block as plain text, with the labels the other printed forms use.

use super::*;

/// What the student sheet prints in a block below its [`heading`], a line for each part; the
/// pictures are left out. An answer, a scoring note, evidence or a teacher note is never part of
/// it, even when `b` comes from a teacher's sheet.
pub(crate) fn block_text(b: &SheetBlock) -> String {
    let mut out = vec![b.instructions.clone()];
    out.extend(b.steps.iter().enumerate().map(|(i, s)| step_text(i, s)));
    out.extend(b.vocabulary.iter().map(|w| {
        let pos = if w.pos.is_empty() {
            String::new()
        } else {
            format!(" ({})", w.pos)
        };
        format!("{}{pos}: {}", w.word, w.definition)
    }));
    out.extend(b.original_text.iter().cloned());
    for s in &b.supports {
        out.push(s.heading.clone());
        out.push(s.content.clone());
    }
    for it in &b.items {
        item_text(&mut out, it);
    }
    out.extend(b.glosses.iter().map(|g| format!("{} {}", g.word, g.text())));
    out.retain(|line| !line.trim().is_empty());
    out.join("\n")
}

fn item_text(out: &mut Vec<String>, it: &SheetItem) {
    out.push(format!("{}. {}", it.no, it.prompt));
    out.extend(
        it.options
            .iter()
            .enumerate()
            .map(|(i, o)| printed_option(o, i)),
    );
    if !it.start.is_empty() {
        out.push(format!("{}{}", label::START, it.start.join(" ")));
    }
    out.extend(
        it.support
            .iter()
            .flat_map(support_lines)
            .map(|(label, text)| format!("{label}{text}")),
    );
    if let Some(h) = &it.hint {
        out.push(format!("{}{h}", hint_label(h)));
    }
    if let Some(f) = &it.frame {
        out.push(format!("{}{f}", label::FRAME));
    }
    if let Some(s) = &it.share {
        out.push(format!("{}{s}", label::SHARE));
    }
    if let Some(t) = &it.table {
        out.push(filled(&t.columns, " | "));
        out.extend(t.row_labels.iter().cloned());
    }
    if let Some(o) = &it.organizer {
        out.extend([o.title.clone(), o.center.clone()]);
        for s in &o.sections {
            out.push(s.label.clone());
            // Only what the sheet gives; `answer` is the teacher's.
            out.extend(s.cells.iter().map(|c| c.given.clone()));
        }
    }
}

/// The texts that are not empty, on one line.
fn filled(texts: &[String], between: &str) -> String {
    let texts: Vec<&str> = texts
        .iter()
        .map(String::as_str)
        .filter(|t| !t.is_empty())
        .collect();
    texts.join(between)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::assemble::project;
    use crate::worksheet::{Block, Content, Item, Level};

    fn content() -> Content {
        Content {
            levels: vec![Level::Standard],
            blocks: vec![Block {
                id: "b1".into(),
                title: "Reading".into(),
                instructions: "Read about the lost kite.".into(),
                items: vec![Item {
                    id: "b1-i1".into(),
                    answer_format: Some("選擇題".into()),
                    prompt: "Where did the kite land?".into(),
                    options: vec!["On a roof".into(), "In a pond".into()],
                    answer: "SECRET-ANSWER".into(),
                    evidence: "SECRET-EVIDENCE".into(),
                    levels: vec![Level::Standard],
                    ..Item::default()
                }],
                teacher_notes: "SECRET-NOTE".into(),
                ..Block::default()
            }],
            ..Content::default()
        }
    }

    #[test]
    fn a_block_reads_as_the_student_sheet_prints_it() {
        for audience in [Audience::Student, Audience::Teacher] {
            let sheet = project("Kites", &content(), Level::Standard, audience);
            assert_eq!(heading(&sheet.blocks[0]), "A. Reading");
            assert_eq!(
                block_text(&sheet.blocks[0]),
                "Read about the lost kite.\n1. Where did the kite land?\n\
                 (A) On a roof.\n(B) In a pond."
            );
        }
    }
}
