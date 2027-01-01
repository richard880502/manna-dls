//! Whether a confirmed class memory belongs in this step: fixed rules on its `setting`, decided
//! before ranking. A model told to ignore unrelated memories often used them anyway.
//!
//! The product records seven settings (`class_store::structure`), but a teacher may reword a
//! confirmed memory freely and its setting stays. So the sentence must also still name what its
//! setting is about; one that does not is left out of every step.
use crate::worksheet::BlockKind;

/// The step asking for memories.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    /// Writing a worksheet with blocks of these kinds.
    Worksheet(&'a [BlockKind]),
    Chat,
    Activity,
}

impl Step<'_> {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Worksheet(_) => "worksheet",
            Self::Chat => "chat",
            Self::Activity => "activity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Blocks,
    Items(BlockKind),
    Options(BlockKind),
}

fn setting(key: &str) -> Option<Setting> {
    use BlockKind::{Activity, ExitTicket, Warmup};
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

const WARMUP: &[&str] = &["暖身", "熱身", "warm-up", "warm up", "warmup"];
const EXIT: &[&str] = &[
    "離場",
    "出場券",
    "出場卡",
    "exit ticket",
    "exit-ticket",
    "exit card",
    "exit slip",
];
const OPTIONS: &[&str] = &[
    "選項",
    "選擇題",
    "單選題",
    "複選題",
    "多選題",
    "multiple choice",
    "multiple-choice",
];
const SHEET: &[&str] = &["學習單", "worksheet"];
const FORMAT: &[&str] = &[
    "格式",
    "版面",
    "版型",
    "結構",
    "架構",
    "排版",
    "編排",
    "幾個部分",
    "幾部分",
];

fn any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// 「活動」 is an everyday word: it means the activity blocks only beside 題 or 區塊, and not as
/// part of 「暖身活動」.
fn names_activity(text: &str) -> bool {
    let text = ["暖身活動", "熱身活動", "離場活動", "離場卡活動"]
        .iter()
        .fold(text.to_string(), |t, w| t.replace(w, ""));
    let questions = ["問題", "主題", "話題", "課題", "標題"]
        .iter()
        .fold(text.clone(), |t, w| t.replace(w, ""));
    text.contains("活動") && any(&questions, &["題", "區塊"])
}

fn names_part(text: &str, kind: BlockKind) -> bool {
    match kind {
        BlockKind::Warmup => any(text, WARMUP),
        BlockKind::Activity => names_activity(text),
        BlockKind::ExitTicket => any(text, EXIT),
    }
}

/// The blocks as a whole, not the blocks of one part (「離場卡區塊」).
fn names_format(text: &str) -> bool {
    let whole = ["暖身區塊", "活動區塊", "離場卡區塊"]
        .iter()
        .fold(text.to_string(), |t, w| t.replace(w, ""));
    whole.contains("區塊") || (any(text, SHEET) && any(text, FORMAT))
}

/// Does `request` mention what `setting` is about? Options asked for in a named part concern
/// that part only.
fn asked(setting: Setting, request: &str) -> bool {
    match setting {
        Setting::Blocks => names_format(request),
        Setting::Items(kind) => names_part(request, kind),
        Setting::Options(kind) => {
            let parts = [
                BlockKind::Warmup,
                BlockKind::Activity,
                BlockKind::ExitTicket,
            ];
            any(request, OPTIONS)
                && (names_part(request, kind) || !parts.iter().any(|p| names_part(request, *p)))
        }
    }
}

/// Does the sentence, perhaps reworded by the teacher, still say something about its setting?
fn on_topic(setting: Setting, statement: &str) -> bool {
    match setting {
        Setting::Blocks => statement.contains("區塊") || any(statement, SHEET),
        Setting::Items(kind) => names_part(statement, kind),
        Setting::Options(_) => any(statement, OPTIONS),
    }
}

/// 「…，現在學習單不設暖身區塊」: a part the class went without. It can only contradict a sheet
/// that has the part.
fn without_part(statement: &str) -> bool {
    statement
        .rsplit("現在")
        .next()
        .is_some_and(|now| now.contains("不設"))
}

pub(super) fn relevant(step: Step<'_>, key: &str, statement: &str, request: &str) -> bool {
    let Some(setting) = setting(key) else {
        return false;
    };
    if !on_topic(setting, &statement.to_lowercase()) {
        return false;
    }
    match step {
        Step::Activity => false,
        Step::Chat => asked(setting, &request.to_lowercase()),
        Step::Worksheet(kinds) => match setting {
            Setting::Blocks => true,
            Setting::Items(kind) => kinds.contains(&kind) && !without_part(statement),
            Setting::Options(kind) => kinds.contains(&kind),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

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

    fn carried(step: Step<'_>, request: &str) -> Vec<&'static str> {
        ALL.iter()
            .filter(|(key, text)| relevant(step, key, text, request))
            .map(|x| x.0)
            .collect()
    }

    #[test]
    fn a_worksheet_gets_only_the_parts_it_has() {
        use BlockKind::{Activity, ExitTicket, Warmup};
        let sheet = |kinds: &[BlockKind]| carried(Step::Worksheet(kinds), "");
        assert_eq!(sheet(&[Warmup, Activity, ExitTicket]).len(), 7);
        assert_eq!(
            sheet(&[Activity]),
            ["blocks", "activity", "activity_options"]
        );
        let all = Step::Worksheet(&[Warmup, Activity, ExitTicket]);
        let gone = "原本暖身區塊共 2 題，現在學習單不設暖身區塊。";
        assert!(!relevant(all, "warmup", gone, ""));
        let back = "原本學習單不設暖身區塊，現在暖身區塊共 2 題。";
        assert!(relevant(all, "warmup", back, ""));
    }

    #[test]
    fn a_chat_gets_what_the_request_mentions_and_an_activity_nothing() {
        let chat = |request| carried(Step::Chat, request);
        assert!(chat("").is_empty());
        assert!(chat("第一段要注意什麼？").is_empty());
        assert!(chat("設計一個小組活動，討論這個主題").is_empty());
        assert_eq!(chat("幫我出 Exit Ticket"), ["exit_ticket"]);
        assert_eq!(chat("暖身活動要出幾題"), ["warmup"]);
        assert_eq!(chat("學習單的格式怎麼排"), ["blocks"]);
        assert_eq!(chat("每題幾個選項").len(), 3);
        assert_eq!(
            chat("離場卡的選擇題怎麼出"),
            ["exit_ticket", "exit_ticket_options"]
        );
        assert!(carried(Step::Activity, "離場卡、暖身、選擇題和學習單格式").is_empty());
    }

    #[test]
    fn a_reworded_memory_must_still_name_its_setting() {
        let chat = |key, text| relevant(Step::Chat, key, text, "離場卡的選擇題怎麼出");
        assert!(chat("exit_ticket", "離場卡改成寫一句感想。"));
        assert!(!chat("exit_ticket", "分組時用計時器倒數。"));
        assert!(chat("exit_ticket_options", "選擇題改成三個選項。"));
        assert!(!chat("unknown", "離場卡區塊共 2 題。"));
    }

    #[derive(Deserialize)]
    struct Carry {
        id: String,
        setting: String,
        statement: String,
        request: String,
    }
    #[derive(Deserialize)]
    struct Block {
        id: String,
        request: String,
    }

    /// The offline evaluation, as chat requests: a case to carry passes when its memory gets
    /// through; one to block passes when none of the seven does.
    #[test]
    fn offline_cases() {
        let carry: Vec<Carry> =
            serde_json::from_str(include_str!("class_relevance_carry.json")).unwrap();
        let block: Vec<Block> =
            serde_json::from_str(include_str!("class_relevance_block.json")).unwrap();
        let missed: Vec<&str> = carry
            .iter()
            .filter(|c| !relevant(Step::Chat, &c.setting, &c.statement, &c.request))
            .map(|c| c.id.as_str())
            .collect();
        let let_in: Vec<&str> = block
            .iter()
            .filter(|c| !carried(Step::Chat, &c.request).is_empty())
            .map(|c| c.id.as_str())
            .collect();
        println!(
            "carried {}/{} missed {missed:?}; blocked {}/{} let in {let_in:?}",
            carry.len() - missed.len(),
            carry.len(),
            block.len() - let_in.len(),
            block.len()
        );
    }
}
