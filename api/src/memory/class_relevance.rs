//! Whether a confirmed class memory belongs in this step: fixed rules on its `setting`, decided
//! before ranking. A model told to ignore unrelated memories often used them anyway.
//!
//! Only writing a worksheet gets any. Choosing by the words of a chat request missed the bars set
//! for it (docs/TEACHER_MEMORY.md; the cases are kept in `class_relevance_*.json`).
//!
//! The product records seven settings (`class_store::structure`), but a teacher may reword a
//! confirmed memory freely and its setting stays. A sentence that is no longer one the product
//! writes for that setting is left out of every step.

/// The parts of a worksheet a setting is about (the worksheet module's block kinds; this layer
/// does not know that module).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Warmup,
    Activity,
    ExitTicket,
}

/// The step asking for memories.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    /// Writing a worksheet that has these parts.
    Worksheet(&'a [Part]),
    /// Writing a 句型學習單 that has these parts: its questions always have four options, so no
    /// option count is carried.
    PatternSheet(&'a [Part]),
    Chat,
    Activity,
}

impl Step<'_> {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Worksheet(_) | Self::PatternSheet(_) => "worksheet",
            Self::Chat => "chat",
            Self::Activity => "activity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Blocks,
    Items(Part),
    Options(Part),
}

fn setting(key: &str) -> Option<Setting> {
    use Part::{Activity, ExitTicket, Warmup};
    Some(match key {
        "blocks" => Setting::Blocks,
        "warmup" => Setting::Items(Warmup),
        "activity" => Setting::Items(Activity),
        "exit_ticket" => Setting::Items(ExitTicket),
        "warmup_options" => Setting::Options(Warmup),
        "activity_options" => Setting::Options(Activity),
        "exit_ticket_options" => Setting::Options(ExitTicket),
        _ => return None,
    })
}

/// What a recorded sentence says the class has now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Now {
    Count(usize),
    /// The sheet goes without this part.
    Without,
}

fn label(kind: Part) -> &'static str {
    match kind {
        Part::Warmup => "暖身",
        Part::Activity => "活動",
        Part::ExitTicket => "離場卡",
    }
}

/// One clause as `class_store::structure` words it, without its spaces.
fn clause(setting: Setting, text: &str) -> Option<Now> {
    let (before, after) = match setting {
        Setting::Blocks => ("學習單採用".to_string(), "個區塊"),
        Setting::Items(kind) => {
            if text == format!("學習單不設{}區塊", label(kind)) {
                return Some(Now::Without);
            }
            (format!("{}區塊共", label(kind)), "題")
        }
        Setting::Options(kind) => (format!("{}選擇題每題採用", label(kind)), "個選項"),
    };
    let number = text.strip_prefix(before.as_str())?.strip_suffix(after)?;
    number
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| number.parse().ok().map(Now::Count))?
}

/// The sentence read back, or `None` when it is not one the product writes for this setting
/// (the teacher reworded it): what it means is then unknown. Also `None` for fewer than two
/// options, which no multiple-choice question can have.
fn read(setting: Setting, statement: &str) -> Option<Now> {
    let text: String = statement.chars().filter(|c| !c.is_whitespace()).collect();
    let text = text.trim_end_matches('。');
    let now = match text.strip_prefix("原本") {
        Some(change) => {
            let (old, now) = change.split_once("，現在")?;
            clause(setting, old)?;
            clause(setting, now)
        }
        None => clause(setting, text),
    }?;
    let too_few = matches!((setting, now), (Setting::Options(_), Now::Count(0 | 1)));
    (!too_few).then_some(now)
}

/// The option count a memory gives the activity questions, the ones a worksheet's option checks
/// look at.
pub(super) fn activity_options(key: &str, statement: &str) -> Option<usize> {
    let wanted = Setting::Options(Part::Activity);
    match (setting(key)? == wanted).then(|| read(wanted, statement))?? {
        Now::Count(n) => Some(n),
        Now::Without => None,
    }
}

pub(super) fn relevant(step: Step<'_>, key: &str, statement: &str) -> bool {
    let (parts, pattern) = match step {
        Step::Worksheet(parts) => (parts, false),
        Step::PatternSheet(parts) => (parts, true),
        Step::Chat | Step::Activity => return false,
    };
    let Some(setting) = setting(key) else {
        return false;
    };
    let Some(now) = read(setting, statement) else {
        return false;
    };
    match setting {
        Setting::Blocks => true,
        Setting::Items(part) => parts.contains(&part) && now != Now::Without,
        Setting::Options(part) => parts.contains(&part) && !pattern,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Part::{Activity, ExitTicket, Warmup};

    const ALL: [(&str, &str); 7] = [
        ("blocks", "學習單採用 5 個區塊。"),
        ("warmup", "暖身區塊共 2 題。"),
        ("activity", "活動區塊共 6 題。"),
        (
            "exit_ticket",
            "原本離場卡區塊共 3 題，現在離場卡區塊共 2 題。",
        ),
        ("warmup_options", "暖身選擇題每題採用 3 個選項。"),
        ("activity_options", "活動選擇題每題採用 4 個選項。"),
        ("exit_ticket_options", "離場卡選擇題每題採用 3 個選項。"),
    ];
    const SHEET: Step<'_> = Step::Worksheet(&[Warmup, Activity, ExitTicket]);

    fn carried(step: Step<'_>) -> Vec<&'static str> {
        ALL.iter()
            .filter(|(key, text)| relevant(step, key, text))
            .map(|x| x.0)
            .collect()
    }

    #[test]
    fn a_worksheet_gets_only_the_parts_it_has() {
        assert_eq!(carried(SHEET).len(), 7);
        assert_eq!(
            carried(Step::Worksheet(&[Activity])),
            ["blocks", "activity", "activity_options"]
        );
        let gone = "原本暖身區塊共 2 題，現在學習單不設暖身區塊。";
        assert!(!relevant(SHEET, "warmup", gone));
        let back = "原本學習單不設暖身區塊，現在暖身區塊共 2 題。";
        assert!(relevant(SHEET, "warmup", back));
    }

    #[test]
    fn only_a_worksheet_gets_any_and_a_pattern_sheet_no_option_count() {
        assert!(carried(Step::Chat).is_empty());
        assert!(carried(Step::Activity).is_empty());
        assert_eq!(
            carried(Step::PatternSheet(&[Warmup, Activity, ExitTicket])),
            ["blocks", "warmup", "activity", "exit_ticket"]
        );
    }

    #[test]
    fn only_sentences_the_product_writes_are_carried() {
        let sheet = |key, text| relevant(SHEET, key, text);
        assert!(sheet("exit_ticket", "離場卡區塊共 1 題。"));
        assert!(sheet("exit_ticket", "離場卡區塊共1題"));
        assert!(sheet(
            "exit_ticket_options",
            "離場卡選擇題每題採用 2 個選項。"
        ));
        for (key, text) in [
            ("exit_ticket", "離場卡改成寫一句感想。"),
            ("exit_ticket", "離場卡區塊共 2 題，都要寫完整句子。"),
            ("exit_ticket", "離場卡區塊共 題。"),
            ("exit_ticket", "原本離場卡寫感想，現在離場卡區塊共 2 題。"),
            ("exit_ticket_options", "離場卡選擇題每題採用三個選項。"),
            ("exit_ticket_options", "活動選擇題每題採用 3 個選項。"),
            ("unknown", "離場卡區塊共 2 題。"),
        ] {
            assert!(!sheet(key, text), "{text}");
        }
    }

    #[test]
    fn fewer_than_two_options_are_neither_carried_nor_allowed() {
        for (n, fits) in [(0, false), (1, false), (2, true)] {
            for (key, part) in [
                ("warmup_options", "暖身"),
                ("activity_options", "活動"),
                ("exit_ticket_options", "離場卡"),
            ] {
                let now = format!("{part}選擇題每題採用 {n} 個選項");
                let changed = format!("原本{part}選擇題每題採用 4 個選項，現在{now}。");
                for text in [now, changed] {
                    assert_eq!(relevant(SHEET, key, &text), fits, "{text}");
                    let count = (fits && key == "activity_options").then_some(n);
                    assert_eq!(activity_options(key, &text), count, "{text}");
                }
            }
        }
        // What it was before does not matter, and one question or block is fine.
        let grown = "原本活動選擇題每題採用 1 個選項，現在活動選擇題每題採用 3 個選項。";
        assert_eq!(activity_options("activity_options", grown), Some(3));
        assert!(relevant(SHEET, "activity", "活動區塊共 1 題。"));
        assert!(relevant(SHEET, "blocks", "學習單採用 1 個區塊。"));
    }

    #[test]
    fn the_activity_option_count_is_read_from_the_fixed_sentence_only() {
        let count = |text| activity_options("activity_options", text);
        assert_eq!(count("活動選擇題每題採用 3 個選項。"), Some(3));
        let changed = "原本活動選擇題每題採用 4 個選項，現在活動選擇題每題採用 3 個選項。";
        assert_eq!(count(changed), Some(3));
        assert_eq!(count("活動選擇題給 3 個選項就好。"), None);
        assert_eq!(activity_options("activity", "活動區塊共 3 題。"), None);
        let exit = "離場卡選擇題每題採用 3 個選項。";
        assert_eq!(activity_options("exit_ticket_options", exit), None);
    }
}
