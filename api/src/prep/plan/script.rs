//! The 建議腳本 as Manna wrote it, with two slips put right that a prompt rule does not stop for
//! good (#702): 「Read Paragraph 1 and 2」 and 「Open your worksheet to Part A」.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::Step;

/// What the students are sent to, in the singular.
const NOUN: &str = "(?i:paragraph|section|part|question|sentence|exercise|step|line|group|page)";
/// A number or a letter; not I, which is the teacher (「Look at Part A and I will read it」).
const ID: &str = r"(?:\d{1,3}|[A-HJ-Z])";

/// Two ids or more: 「1 and 2」, 「A, B and C」, 「1-3」. Not 「1 or 2」, which stays singular.
fn list() -> String {
    format!(r"(?:{ID}(?:,\s*{ID})*,?\s+(?:and|to|through|&)\s+{ID}|{ID}[-–]{ID})")
}

static PLURAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\b({NOUN})(\s+{}\b)", list())).expect("plural regex"));

/// 「Open your worksheet to 」 and the place.
static OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"\b(?P<open>[Oo])pen\s+(?P<sheet>(?:your|the)\s+worksheets?)\s+to\s+(?P<place>{NOUN}s?\s+(?:{}|{ID}))\b",
        list()
    ))
    .expect("open regex")
});

/// One line of a script with the two slips put right; everything else stays as written.
fn tidy_line(line: &str) -> String {
    let line = OPEN.replace_all(line, |c: &Captures| {
        let (place, sheet) = (&c["place"], &c["sheet"]);
        let capital = &c["open"] == "O";
        let (verb, on) = match (place.to_lowercase().starts_with("page"), capital) {
            (true, true) => ("Turn to", "of"),
            (true, false) => ("turn to", "of"),
            (false, true) => ("Look at", "on"),
            (false, false) => ("look at", "on"),
        };
        format!("{verb} {place} {on} {sheet}")
    });
    PLURAL.replace_all(&line, "${1}s$2").into_owned()
}

/// Tidies the lines Manna wrote in `step` and its 選項. A line `before` (the step as it was)
/// already has is left alone: the teacher may have written it.
pub fn tidy_script(step: &mut Step, before: Option<&Step>) {
    let had: Vec<&String> = before.map(lines).unwrap_or_default();
    let options = step.options.iter_mut().flat_map(|o| o.script.iter_mut());
    for line in step.script.iter_mut().chain(options) {
        if !had.contains(&&*line) {
            *line = tidy_line(line);
        }
    }
}

fn lines(step: &Step) -> Vec<&String> {
    let options = step.options.iter().flat_map(|o| &o.script);
    step.script.iter().chain(options).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_slips_are_put_right_and_the_rest_stays() {
        let cases: &[(&str, &str)] = &[
            (
                "Read Paragraph 1 and 2 carefully.",
                "Read Paragraphs 1 and 2 carefully.",
            ),
            ("complete Section B and C", "complete Sections B and C"),
            (
                "Open your worksheet to Part A.",
                "Look at Part A on your worksheet.",
            ),
            (
                "Now open your worksheets to Section A.",
                "Now look at Section A on your worksheets.",
            ),
            (
                "Open your worksheet to Part B and C, please.",
                "Look at Parts B and C on your worksheet, please.",
            ),
            (
                "Open your worksheet to Part A and read the sentence.",
                "Look at Part A on your worksheet and read the sentence.",
            ),
            (
                "Open your worksheet to page 2.",
                "Turn to page 2 of your worksheet.",
            ),
            ("Read Paragraph 1-3.", "Read Paragraphs 1-3."),
            ("Read Paragraph 1–3.", "Read Paragraphs 1–3."),
            (
                "Read paragraph 1 and 2 carefully.",
                "Read paragraphs 1 and 2 carefully.",
            ),
            (
                "Complete Section A, B and C.",
                "Complete Sections A, B and C.",
            ),
            (
                "Complete Section A, B, and C.",
                "Complete Sections A, B, and C.",
            ),
            ("Do Exercise 1 to 3.", "Do Exercises 1 to 3."),
            ("Do Exercise 1 through 3.", "Do Exercises 1 through 3."),
            ("Do Exercise 1 & 2.", "Do Exercises 1 & 2."),
            ("Read Page 1 and 2.", "Read Pages 1 and 2."),
            (
                "Open your worksheet to Part A and B.",
                "Look at Parts A and B on your worksheet.",
            ),
            (
                "Open the worksheet to Section 1 and 2.",
                "Look at Sections 1 and 2 on the worksheet.",
            ),
            (
                "open your worksheet to page 3.",
                "turn to page 3 of your worksheet.",
            ),
            (
                "Open your worksheet to page 1 and 2.",
                "Turn to pages 1 and 2 of your worksheet.",
            ),
            (
                "Open your worksheet to Parts B and C.",
                "Look at Parts B and C on your worksheet.",
            ),
            (
                "Look at Part A and I will read it",
                "Look at Part A and I will read it",
            ),
            (
                "Read Paragraph 2 - 5 minutes.",
                "Read Paragraph 2 - 5 minutes.",
            ),
            ("Question 1 and 2nd", "Question 1 and 2nd"),
            ("Paragraph 1 and Paragraph 2", "Paragraph 1 and Paragraph 2"),
            (
                "Read Paragraphs 1 and 2 carefully.",
                "Read Paragraphs 1 and 2 carefully.",
            ),
            ("Read Paragraph 1 or 2.", "Read Paragraph 1 or 2."),
            ("Open your books to page 41.", "Open your books to page 41."),
            (
                "Open your textbooks to Paragraph 3.",
                "Open your textbooks to Paragraph 3.",
            ),
            ("Read the story.", "Read the story."),
        ];
        for (before, after) in cases {
            assert_eq!(&tidy_line(before), after, "input: {before}");
        }
    }

    fn make_step(script: Vec<&str>, option_script: Vec<&str>) -> Step {
        serde_json::from_value(serde_json::json!({
            "phase": "引起動機",
            "title": "t",
            "minutes": 5,
            "idea": "i",
            "options": [{ "title": "o", "idea": "i", "script": option_script, "minutes": 5 }],
            "script": script,
            "stuck_tip": ""
        }))
        .unwrap()
    }

    #[test]
    fn a_line_the_step_had_is_left_alone() {
        let mut step = make_step(
            vec!["Read Paragraph 1 and 2.", "Read Section 1 and 2."],
            vec!["Open your worksheet to Part A.", "Read Paragraph 1 and 2."],
        );
        let before = make_step(vec!["Open your worksheet to Part A."], vec![]);
        tidy_script(&mut step, Some(&before));
        let expected = make_step(
            vec!["Read Paragraphs 1 and 2.", "Read Sections 1 and 2."],
            vec!["Open your worksheet to Part A.", "Read Paragraphs 1 and 2."],
        );
        assert_eq!(step, expected);
        tidy_script(&mut step, None);
        assert_eq!(
            step.options[0].script[0],
            "Look at Part A on your worksheet."
        );
    }
}
