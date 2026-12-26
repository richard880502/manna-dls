use super::*;

/// The printed name of a block: "A. Warm-up"; the exit ticket has no letter. A title that
/// already carries the letter (「Part A · Find the Facts」) is printed as it is.
pub(super) fn heading(b: &SheetBlock) -> String {
    let lettered = super::bloom::split_part_title(&b.title).is_some_and(|(l, _)| l == b.label);
    if b.label.is_empty() || lettered {
        b.title.clone()
    } else if b.title.is_empty() {
        format!("{}.", b.label)
    } else {
        format!("{}. {}", b.label, b.title)
    }
}

/// Where a question is answered: a table (表格整理), a drawn organizer (圖像組織 with one), a
/// box (圖像組織 without one) or answer lines.
pub(super) enum AnswerSpace<'a> {
    Table(SheetTable),
    Organizer(&'a SheetOrganizer),
    Box,
    Lines(u8),
}

pub(super) fn answer_space(item: &SheetItem) -> AnswerSpace<'_> {
    if let Some(o) = &item.organizer {
        return AnswerSpace::Organizer(o);
    }
    match (&item.table, item.answer_format.as_deref()) {
        (Some(t), _) => AnswerSpace::Table(t.clone()),
        // A sheet assembled before tables had their own size: the grid it always printed.
        (None, Some(f)) if f == FMT_TABLE => AnswerSpace::Table(SheetTable {
            columns: vec![String::new(); 2],
            rows: super::TABLE_ROWS,
            row_labels: Vec::new(),
        }),
        (None, Some(f)) if f == FMT_ORGANIZER => AnswerSpace::Box,
        _ => AnswerSpace::Lines(item.lines),
    }
}

pub(super) const META_LINE: &str = "Class ________   No. ________   Name ____________________";
/// Printed above the original paragraphs of a block that also has a simplified text (T8).
pub(super) const ORIGINAL_TEXT: &str =
    "Original text (read this first; the simplified text below is a help)";
/// Heading of a block's Glossary (詞彙級別檢查「提供字義」), printed at the end of the block.
pub const GLOSSARY: &str = "Glossary";

/// The printed labels both formats share.
pub(super) mod label {
    pub const HINT: &str = "Hint: ";
    pub const FRAME: &str = "Sentence frame: ";
    pub const START: &str = "Start: ";
    pub const SHARE: &str = "Share: ";
    pub const ANSWER: &str = "Answer: ";
    pub const SCORING: &str = "Scoring: ";
    pub const EVIDENCE: &str = "Evidence: ";
    pub const TEACHER_NOTES: &str = "Teacher notes: ";
    pub const KEY_VOCAB: &str = "Key Vocabulary";
    pub const TODAY_I_CAN: &str = "Today I can …";
}

/// The label printed before a hint: empty when the hint already opens with one of its own
/// ("Start with", "Hint", case-insensitive, followed by ':' or '：'), so it is not said twice.
pub(super) fn hint_label(hint: &str) -> &'static str {
    let head = hint.trim_start().to_lowercase();
    if head.starts_with("start with:")
        || head.starts_with("start with：")
        || head.starts_with("hint:")
        || head.starts_with("hint：")
    {
        ""
    } else {
        label::HINT
    }
}

/// A step as printed: "Step 2: …", unless the text already starts with "Step".
pub(super) fn step_text(i: usize, s: &str) -> String {
    if s.to_lowercase().starts_with("step") {
        s.to_string()
    } else {
        format!("Step {}: {s}", i + 1)
    }
}

/// A line of the teacher's notes under a question: its bold label and text; the evidence
/// quote prints in italics.
pub(super) struct Extra {
    pub(super) label: &'static str,
    pub(super) text: String,
    pub(super) italic: bool,
}

/// What the teacher version prints under a question: the answer, scoring and evidence.
pub(super) fn item_extras(it: &SheetItem, teacher: bool) -> Vec<Extra> {
    let mut out = Vec::new();
    if !teacher {
        return out;
    }
    let mut add = |label, text, italic| {
        out.push(Extra {
            label,
            text,
            italic,
        })
    };
    if let Some(a) = &it.answer {
        let a = printed_answer(it.answer_format.as_deref(), a, &it.options);
        add(label::ANSWER, a, false);
    }
    if let Some(sc) = &it.scoring {
        add(label::SCORING, sc.clone(), false);
    }
    if let Some(e) = &it.evidence {
        add(label::EVIDENCE, format!("“{e}”"), true);
    }
    out
}

/// The answer lines of a block that has no questions to hold them: an exit ticket is a free
/// reflection on two lines.
pub(super) fn block_answer_lines(b: &SheetBlock) -> Option<u8> {
    (b.kind == BlockKind::ExitTicket && b.items.is_empty()).then_some(2)
}

/// The name line, with the version's neutral code when the worksheet has several: students see
/// 「Version A」, never the level's name (T9).
pub(super) fn meta_line(sheet: &Sheet) -> String {
    match &sheet.version_code {
        Some(code) => format!("{META_LINE}   {}", student_version_name(code)),
        None => META_LINE.to_string(),
    }
}

pub(super) fn teacher_banner(sheet: &Sheet) -> String {
    let code = sheet
        .version_code
        .as_deref()
        .map(|c| format!(" (students' sheet: {})", student_version_name(c)))
        .unwrap_or_default();
    format!(
        "Teacher reference · {} version{code} · answers and notes are not on the student sheet",
        sheet.level.english()
    )
}

/// The PDF footer's label: the student's sheet carries the neutral code only (T9); the teacher's
/// keeps the level's name.
pub(super) fn footer_label(sheet: &Sheet) -> Option<String> {
    let code = sheet.version_code.as_deref().map(student_version_name);
    match (sheet.audience, code) {
        (Audience::Student, code) => code,
        (Audience::Teacher, Some(code)) => Some(format!("{} ({code})", sheet.level.english())),
        (Audience::Teacher, None) => Some(sheet.level.english().to_string()),
    }
}

/// The lines of a support box: the first prints after its heading, each other on a line of its
/// own (a Directions box is one step per line).
pub(super) fn box_lines(content: &str) -> (&str, Vec<&str>) {
    let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    (first, lines.collect())
}

/// How many of the lines after the first stay on the page of the heading: all of a short box, two
/// of a long list (the phrases of a 單字學習單), which would leave half a page empty.
pub(super) fn lines_kept(rest: &[&str]) -> usize {
    if rest.len() > 12 {
        2
    } else {
        rest.len()
    }
}

// ---------------------------------------------------------------- overlay marks (issue #289)

/// The colour of a kind of added support on the overlay version, and its name for the PDF's
/// legend (the PDF marks with coloured bars: its fonts have no emoji).
pub(super) fn added_colour(kind: AddedKind) -> (Rgb, &'static str, &'static str) {
    match kind {
        AddedKind::Hint => ((31, 111, 178), "1F6FB2", "藍"),
        AddedKind::Organizer => ((46, 125, 50), "2E7D32", "綠"),
        AddedKind::Example => ((106, 27, 154), "6A1B9A", "紫"),
        AddedKind::Checklist => ((0, 121, 107), "00796B", "青"),
        AddedKind::Gloss => ((141, 110, 99), "8D6E63", "棕"),
    }
}

/// The kind of support a question adds on one of its parts (overlay version only).
pub(super) fn added_on(it: &SheetItem, part: AddedPart) -> Option<AddedKind> {
    it.added.iter().find(|m| m.part == part).map(|m| m.kind)
}

/// What a version's support prints under a question of a 差異化學習單, as (bold label, text)
/// lines: the form's heading with its first line, the other lines, then the word bank.
pub(super) fn support_lines(s: &SheetItemSupport) -> Vec<(String, String)> {
    let words = s.word_bank.join("  /  ");
    let mut out: Vec<(String, String)> = Vec::new();
    if s.kind == SupportKind::WordBank {
        out.push((format!("{}: ", s.heading), words));
        out.extend(s.lines.iter().map(|l| (String::new(), l.clone())));
    } else {
        let mut lines = s.lines.iter();
        out.push((
            format!("{}: ", s.heading),
            lines.next().cloned().unwrap_or_default(),
        ));
        out.extend(lines.map(|l| (String::new(), l.clone())));
        if !words.is_empty() {
            out.push(("Word bank: ".to_string(), words));
        }
    }
    out
}

pub(super) type Rgb = (u8, u8, u8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_label_skips_a_hint_that_already_has_one() {
        assert_eq!(hint_label("Hint: read it"), "");
        assert_eq!(hint_label("hint: read it"), "");
        assert_eq!(hint_label("Start with: the facts"), "");
        assert_eq!(hint_label("Start with：the facts"), "");
    }

    #[test]
    fn hint_label_adds_the_label_otherwise() {
        assert_eq!(hint_label("read it"), label::HINT);
        assert_eq!(hint_label("Start with the facts"), label::HINT);
    }
}
