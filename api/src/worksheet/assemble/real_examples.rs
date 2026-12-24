//! What both fixed-step sheets print of the teacher's picks (例句, #643 and #674). Code writes it
//! all: the text is the source's, with the source where it is printed.

use crate::worksheet::{AnswerFormat, ExampleKind, Item, RealExample, MSG_NO_KEY};

/// A picked question as `item`: a choice question when its text splits into its options,
/// else a short one with the whole text.
pub fn ask_question(item: &mut Item, example: &RealExample) {
    let options = example.choices().map(|(_, options)| options);
    item.answer_format = Some(match options {
        Some(_) => AnswerFormat::Choice,
        None => AnswerFormat::Short,
    });
    item.prompt = format!("{}{}", example.quote(), example.mark());
    item.options = options
        .unwrap_or_default()
        .into_iter()
        .map(str::to_string)
        .collect();
}

/// How many words of a text name it in the note.
const NAMED_BY: usize = 4;

/// 「"The air is cool…"」: the sheet numbers its questions from 1 to the end, so a source is
/// named by how its text begins, not by a number.
fn beginning(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.get(..NAMED_BY) {
        Some(first) if words.len() > NAMED_BY => format!("\"{}…\"", first.join(" ")),
        _ => format!("\"{text}\""),
    }
}

/// For the teacher only: where each example whose source is printed is from, and that a
/// question has no key.
pub fn sources_note(examples: &[&RealExample]) -> String {
    let sources: Vec<String> = examples
        .iter()
        .filter(|e| e.printed_source().is_some())
        .map(|e| format!("{} {}", beginning(&e.text), e.full_source()))
        .collect();
    if sources.is_empty() {
        return String::new();
    }
    let mut note = format!("出處：{}", sources.join("；"));
    if examples.iter().any(|e| e.kind == ExampleKind::Question) {
        note.push('\n');
        note.push_str(MSG_NO_KEY);
    }
    note
}
