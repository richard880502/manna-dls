//! What both fixed-step sheets print of the teacher's picks (歷屆試題, #643). Code writes it all:
//! the text is the paper's, with its source.

use crate::worksheet::{source_mark, AnswerFormat, ExampleKind, Item, RealExample, MSG_NO_KEY};

/// A picked question as `item`: a choice question when its text splits into its options,
/// else a short one with the whole text.
pub fn ask_question(item: &mut Item, example: &RealExample) {
    let options = example.choices().map(|(_, options)| options);
    item.answer_format = Some(match options {
        Some(_) => AnswerFormat::Choice,
        None => AnswerFormat::Short,
    });
    item.prompt = format!("{}{}", example.quote(), source_mark(&example.label));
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

/// For the teacher only: where each example is from, and that a question has no key.
pub fn sources_note(examples: &[&RealExample]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    let sources: Vec<String> = examples
        .iter()
        .map(|e| format!("{} {}", beginning(&e.text), e.full_source()))
        .collect();
    let mut note = format!("出處：{}", sources.join("；"));
    if examples.iter().any(|e| e.kind == ExampleKind::Question) {
        note.push('\n');
        note.push_str(MSG_NO_KEY);
    }
    note
}
