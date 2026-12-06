//! How a support box lays out its lines (issue #289). A box of plain text printed an organizer
//! as 「Organizer: Message: Okay.」 followed by 「Body signal: ___」 lines, with nowhere to write,
//! and a report checklist without boxes to tick. Every printed form (preview, DOCX, PDF) reads
//! the same layout, decided here once.

use serde::Serialize;

/// One labelled row of a chart: the label, and what is given in it (empty: room to write).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SupportField {
    pub label: String,
    pub given: String,
}

/// The layout of a support box other than plain lines.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SupportLayout {
    /// A chart: lines before the first field (a title) print above it, then one row per field,
    /// the label beside a cell to write in (or the given text).
    Fields {
        #[serde(skip_serializing_if = "Vec::is_empty")]
        caption: Vec<String>,
        rows: Vec<SupportField>,
    },
    /// One box to tick per line.
    Checklist { items: Vec<String> },
}

/// Scaffold kinds that are charts to fill in.
const CHART_KINDS: [&str; 2] = ["圖像組織", "部分完成的大綱或內容"];

/// Words in a heading that make the box a chart to fill in.
const CHART_HEADINGS: [&str; 5] = ["organizer", "organiser", "chart", "outline", "map"];

/// Words in a heading or kind that make the box a checklist.
const CHECKLIST_HEADINGS: [&str; 5] = ["checklist", "check list", "self-check", "檢核", "檢查表"];

/// How a self-check line starts: 「Did I …?」「Have I …?」.
const CHECK_STARTS: [&str; 8] = [
    "did i ",
    "have i ",
    "do i ",
    "is my ",
    "does my ",
    "can i ",
    "did you ",
    "have you ",
];

/// A line without its bullet or an empty tick box someone already typed (「- 」「☐ 」「[ ] 」).
fn without_mark(line: &str) -> &str {
    let mut l = line.trim();
    for mark in ["- [ ]", "[ ]", "☐", "□", "•", "-", "*", "·"] {
        if let Some(rest) = l.strip_prefix(mark) {
            l = rest.trim_start();
            break;
        }
    }
    l
}

/// Whether a value is only a place to write: underscores, dashes, dots or empty brackets.
fn is_blank(value: &str) -> bool {
    value
        .chars()
        .all(|c| c.is_whitespace() || "_＿-—.…()（）".contains(c))
}

/// A line as a labelled field (「Body signal: ___」 → label 「Body signal」, room to write;
/// 「Message: Okay.」 → given 「Okay.」), or `None` when it is not one: no colon, a label longer
/// than 40 characters or without letters, or a label that is itself a blank to fill.
fn field(line: &str) -> Option<SupportField> {
    let (label, value) = line.split_once([':', '：'])?;
    let label = label.trim();
    let fits = (1..=40).contains(&label.chars().count())
        && label.chars().any(char::is_alphabetic)
        && !label.contains("___");
    fits.then(|| SupportField {
        label: label.to_string(),
        given: if is_blank(value) {
            String::new()
        } else {
            value.trim().to_string()
        },
    })
}

/// The layout of a support box of `kind` printed under `heading` with these lines (the
/// heading already taken off), or `None` for plain lines:
/// - a checklist: the heading or kind says so (「Report Checklist」, 檢核), or every line of two
///   or more asks 「Did I …?」;
/// - a chart: an organizer or outline kind, or a heading naming a chart, with two or more
///   labelled lines (「Body signal: ___」). Other lines before the first field are its caption;
///   after it, a line of its own is a row to write beside.
pub fn layout_of(kind: &str, heading: &str, content: &str) -> Option<SupportLayout> {
    let lines: Vec<&str> = content
        .lines()
        .map(without_mark)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let names = format!("{} {}", heading.to_lowercase(), kind);
    let asks = |l: &&str| {
        let l = l.to_lowercase();
        CHECK_STARTS.iter().any(|s| l.starts_with(s))
    };
    if CHECKLIST_HEADINGS.iter().any(|w| names.contains(w))
        || (lines.len() >= 2 && lines.iter().all(asks))
    {
        return Some(SupportLayout::Checklist {
            items: lines.iter().map(|l| (*l).to_string()).collect(),
        });
    }
    let chart = CHART_KINDS.contains(&kind) || CHART_HEADINGS.iter().any(|w| names.contains(w));
    if !chart || lines.iter().filter_map(|l| field(l)).count() < 2 {
        return None;
    }
    let mut caption = Vec::new();
    let mut rows: Vec<SupportField> = Vec::new();
    for l in lines {
        match field(l) {
            Some(f) => rows.push(f),
            None if rows.is_empty() => caption.push(l.to_string()),
            None => rows.push(SupportField {
                label: l.to_string(),
                given: String::new(),
            }),
        }
    }
    Some(SupportLayout::Fields { caption, rows })
}

impl SupportLayout {
    /// The labels of a chart, for comparing it with a question's table; none for a checklist.
    pub fn labels(&self) -> Vec<&str> {
        match self {
            Self::Fields { rows, .. } => rows.iter().map(|r| r.label.as_str()).collect(),
            Self::Checklist { .. } => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_organizer_becomes_a_chart_to_write_in() {
        let l = layout_of(
            "圖像組織",
            "Organizer",
            "Study notes\nMessage: Okay.\nBody signal: ___\nTone: ______\nWhy it matters",
        )
        .unwrap();
        let SupportLayout::Fields { caption, rows } = &l else {
            panic!("{l:?}");
        };
        assert_eq!(caption, &["Study notes"]);
        let pairs: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.label.as_str(), r.given.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("Message", "Okay."),
                ("Body signal", ""),
                ("Tone", ""),
                ("Why it matters", "")
            ]
        );
        assert_eq!(l.labels().len(), 4);
        // A template box named a chart counts too; one labelled line is not a chart.
        assert!(layout_of("Support", "Study Detail Chart", "Who: ___\nWhen: ___").is_some());
        assert_eq!(
            layout_of("圖像組織", "Organizer", "Who: ___\nThink about it."),
            None
        );
        // A sentence frame box stays plain lines.
        assert_eq!(
            layout_of(
                "句型框架",
                "Sentence frames",
                "I think ___ because ___.\nFirst: ___"
            ),
            None
        );
    }

    #[test]
    fn a_checklist_gets_boxes_to_tick() {
        let l = layout_of(
            "Support",
            "Report Checklist",
            "- [ ] I named the source.\n☐ I gave one reason.\n\n• I spoke clearly.",
        );
        assert_eq!(
            l,
            Some(SupportLayout::Checklist {
                items: vec![
                    "I named the source.".into(),
                    "I gave one reason.".into(),
                    "I spoke clearly.".into()
                ]
            })
        );
        assert!(matches!(
            layout_of(
                "提示與追問",
                "Hints",
                "Did I use the frame?\nHave I checked P2?"
            ),
            Some(SupportLayout::Checklist { .. })
        ));
        assert_eq!(
            layout_of("提示與追問", "Hints", "Did I use the frame?"),
            None
        );
    }
}
