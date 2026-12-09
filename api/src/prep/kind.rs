//! Turn kinds, statuses, settings keys and the predicates over them.

use crate::worksheet::bloom::Output;

pub const KIND_WORKSHEET: &str = "worksheet";
pub const KIND_ASSESSMENT: &str = "assessment";
pub const KIND_ACTIVITY: &str = "activity";
pub const KIND_RESOURCES: &str = "resources";
pub const KIND_ASK: &str = "ask";
pub const KIND_REVISE: &str = "revise";
pub const KIND_COMPREHENSION: &str = "comprehension";
pub const KIND_TIERED: &str = "tiered";
pub const KIND_KIT: &str = "kit";
/// The tool-based chat (docs/PREP_CHAT.md): questions and edits in one box. Replaces `ask` and
/// `revise`, which earlier turns still have.
pub const KIND_CHAT: &str = "chat";
pub const KINDS: [&str; 10] = [
    KIND_WORKSHEET,
    KIND_ASSESSMENT,
    KIND_ACTIVITY,
    KIND_RESOURCES,
    KIND_ASK,
    KIND_REVISE,
    KIND_COMPREHENSION,
    KIND_TIERED,
    KIND_KIT,
    KIND_CHAT,
];
/// A worksheet that can serve as the starting design for differentiation.
pub fn is_differentiation_source(kind: &str) -> bool {
    matches!(kind, KIND_WORKSHEET | KIND_ASSESSMENT | KIND_COMPREHENSION)
}

pub const STATUS_RUNNING: &str = "running";
pub const STATUS_DONE: &str = "done";
pub const STATUS_FAILED: &str = "failed";

pub const KEY_ACTIVITY: &str = "prep_activity";
pub const KEY_ASK: &str = "prep_ask";
pub const KEY_REVISE: &str = "prep_revise";
pub const KEY_CHAT: &str = "prep_chat";

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_TOPIC_CHARS: usize = 200;
pub const MAX_REQUEST_CHARS: usize = 2000;
/// A session's default title from the first request: at most this many characters.
pub const AUTO_TITLE_CHARS: usize = 40;

/// The chip label a turn of `kind` stands for, used as its request when the teacher typed none.
pub fn chip_label(kind: &str) -> &'static str {
    match kind {
        KIND_WORKSHEET => "做學習單",
        KIND_ASSESSMENT => "設計評量",
        KIND_ACTIVITY => "規劃教學活動",
        KIND_RESOURCES => "找教學資源",
        KIND_ASK => "直接問 AI",
        KIND_COMPREHENSION => "閱讀理解題",
        KIND_TIERED => "差異化學習單",
        KIND_KIT => "教學套件",
        KIND_CHAT => "和 Manna 對話",
        _ => "修改學習單",
    }
}

/// Labels the pages send as a request when the teacher typed nothing: the server's chip labels
/// and the home page's chips and tool names. Such a request is no 「教師的要求」. 差異化學習單 was
/// called 分層練習 before: a page loaded before the rename still sends the old name.
const BARE_LABELS: [&str; 15] = [
    "做學習單",
    "設計評量",
    "規劃教學活動",
    "找教學資源",
    "直接問 AI",
    "修改學習單",
    "閱讀理解題",
    "差異化學習單",
    "分層練習",
    "課堂活動",
    "教學套件",
    "學習單",
    "完整學習單",
    "照我的學習單做",
    ACTIVITY_FROM_WORKSHEET,
];

/// The request of the 「接下來可以」 chip that plans a 課堂活動 around the worksheet beside the
/// conversation (#351): a label, not a request of the teacher's.
pub const ACTIVITY_FROM_WORKSHEET: &str = "依這份學習單做課堂活動";

/// Whether a request is only a chip or tool label.
pub fn is_bare_label(request: &str) -> bool {
    BARE_LABELS.contains(&request.trim())
}

/// Kinds whose turn makes a worksheet (a kit makes one beside its activity plan).
pub const WORKSHEET_KINDS: [&str; 5] = [
    KIND_WORKSHEET,
    KIND_ASSESSMENT,
    KIND_COMPREHENSION,
    KIND_TIERED,
    KIND_KIT,
];

/// [`WORKSHEET_KINDS`] without the kit: the turn is `running` exactly while its worksheet
/// generates.
pub const WORKSHEET_ONLY_KINDS: [&str; 4] = [
    KIND_WORKSHEET,
    KIND_ASSESSMENT,
    KIND_COMPREHENSION,
    KIND_TIERED,
];

pub fn is_worksheet_kind(kind: &str) -> bool {
    WORKSHEET_KINDS.contains(&kind)
}

/// What the worksheet of a turn of `kind` makes: `None` for the full worksheet (`worksheet`,
/// `assessment`).
pub fn output_of(kind: &str) -> Option<Output> {
    match kind {
        KIND_COMPREHENSION => Some(Output::Comprehension),
        KIND_TIERED | KIND_KIT => Some(Output::Tiered),
        _ => None,
    }
}
