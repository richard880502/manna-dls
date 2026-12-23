//! Turn kinds, statuses, settings keys and the predicates over them.

use serde::Serialize;

use crate::error::AppResult;
use crate::validation::max_chars_400;
use crate::worksheet::Output;

/// What a turn of a prep session was asked to do. Its stored name ([`TurnKind::as_str`], the
/// `prep_turns.kind` CHECK list of migration 0056) is also what it serialises to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnKind {
    Worksheet,
    Assessment,
    Activity,
    Resources,
    /// Replaced by [`TurnKind::Chat`]: earlier turns still have it, no new ones are made.
    Ask,
    /// Replaced by [`TurnKind::Chat`]: earlier turns still have it, no new ones are made.
    Revise,
    Comprehension,
    Tiered,
    Kit,
    /// The tool-based chat (docs/PREP_CHAT.md): questions and edits in one box.
    Chat,
    /// 單字學習單 (#642): a worksheet that teaches the words of the session's options.
    Vocabulary,
    /// 句型學習單 (#642): a worksheet that teaches the pattern of the session's options.
    Pattern,
}

impl TurnKind {
    pub const ALL: [TurnKind; 12] = [
        TurnKind::Worksheet,
        TurnKind::Assessment,
        TurnKind::Activity,
        TurnKind::Resources,
        TurnKind::Ask,
        TurnKind::Revise,
        TurnKind::Comprehension,
        TurnKind::Tiered,
        TurnKind::Kit,
        TurnKind::Chat,
        TurnKind::Vocabulary,
        TurnKind::Pattern,
    ];

    /// The name stored in `prep_turns.kind` and sent in the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            TurnKind::Worksheet => "worksheet",
            TurnKind::Assessment => "assessment",
            TurnKind::Activity => "activity",
            TurnKind::Resources => "resources",
            TurnKind::Ask => "ask",
            TurnKind::Revise => "revise",
            TurnKind::Comprehension => "comprehension",
            TurnKind::Tiered => "tiered",
            TurnKind::Kit => "kit",
            TurnKind::Chat => "chat",
            TurnKind::Vocabulary => "vocabulary",
            TurnKind::Pattern => "pattern",
        }
    }

    /// The kind stored as `name`; `None` for any other string.
    pub fn parse(name: &str) -> Option<TurnKind> {
        TurnKind::ALL.into_iter().find(|k| k.as_str() == name)
    }

    /// The stored names of the kinds `keep` picks, for a `kind = ANY($n)` bind.
    pub fn names_where(keep: fn(TurnKind) -> bool) -> Vec<&'static str> {
        TurnKind::ALL
            .into_iter()
            .filter(|k| keep(*k))
            .map(TurnKind::as_str)
            .collect()
    }

    /// The chip label a turn of this kind stands for, used as its request when the teacher
    /// typed none.
    pub const fn label(self) -> &'static str {
        match self {
            TurnKind::Worksheet => "做學習單",
            TurnKind::Assessment => "設計評量",
            TurnKind::Activity => "規劃教學活動",
            TurnKind::Resources => "找教學資源",
            TurnKind::Ask => "直接問 AI",
            TurnKind::Revise => "修改學習單",
            TurnKind::Comprehension => "閱讀理解題",
            TurnKind::Tiered => "差異化學習單",
            TurnKind::Kit => "教學套件",
            TurnKind::Chat => "和 Manna 對話",
            TurnKind::Vocabulary => "單字學習單",
            TurnKind::Pattern => "句型學習單",
        }
    }

    /// Whether a turn of this kind makes a worksheet (a kit makes one beside its activity plan).
    pub const fn is_worksheet(self) -> bool {
        matches!(
            self,
            TurnKind::Worksheet
                | TurnKind::Assessment
                | TurnKind::Comprehension
                | TurnKind::Tiered
                | TurnKind::Kit
                | TurnKind::Vocabulary
                | TurnKind::Pattern
        )
    }

    /// [`TurnKind::is_worksheet`] without the kit: the turn is `running` exactly while its
    /// worksheet generates.
    pub const fn is_worksheet_only(self) -> bool {
        matches!(
            self,
            TurnKind::Worksheet
                | TurnKind::Assessment
                | TurnKind::Comprehension
                | TurnKind::Tiered
                | TurnKind::Vocabulary
                | TurnKind::Pattern
        )
    }

    /// What the worksheet of a turn of this kind makes: `None` for the full worksheet
    /// (`worksheet`, `assessment`) and for the kinds that make none.
    pub const fn output(self) -> Option<Output> {
        match self {
            TurnKind::Comprehension => Some(Output::Comprehension),
            TurnKind::Tiered | TurnKind::Kit => Some(Output::Tiered),
            TurnKind::Vocabulary => Some(Output::Vocabulary),
            TurnKind::Pattern => Some(Output::Pattern),
            TurnKind::Worksheet
            | TurnKind::Assessment
            | TurnKind::Activity
            | TurnKind::Resources
            | TurnKind::Ask
            | TurnKind::Revise
            | TurnKind::Chat => None,
        }
    }
}

/// For `#[sqlx(try_from = "String")]`: the CHECK constraint keeps any other value out of
/// `prep_turns.kind`.
impl TryFrom<String> for TurnKind {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        TurnKind::parse(&name).ok_or_else(|| format!("unknown prep turn kind: {name}"))
    }
}

/// Stored names still used as strings: bound into SQL, and `Session.next`.
pub const KIND_ACTIVITY: &str = TurnKind::Activity.as_str();
pub const KIND_KIT: &str = TurnKind::Kit.as_str();

pub const STATUS_RUNNING: &str = "running";
pub const STATUS_DONE: &str = "done";
pub const STATUS_FAILED: &str = "failed";

pub const KEY_ACTIVITY: &str = "prep_activity";
pub const KEY_CHAT: &str = "prep_chat";

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_TOPIC_CHARS: usize = 200;
pub const MAX_REQUEST_CHARS: usize = 2000;
/// A session's default title from the first request: at most this many characters.
pub const AUTO_TITLE_CHARS: usize = 40;

/// Labels the pages send as a request when the teacher typed nothing: the server's chip labels
/// and the home page's chips and tool names. Such a request is no 「教師的要求」. 差異化學習單 was
/// called 分層練習 before: a page loaded before the rename still sends the old name.
const BARE_LABELS: [&str; 17] = [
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
    "單字學習單",
    "句型學習單",
    ACTIVITY_FROM_WORKSHEET,
];

/// The request of the 「接下來可以」 chip that plans a 課堂活動 around the worksheet beside the
/// conversation (#351): a label, not a request of the teacher's.
pub const ACTIVITY_FROM_WORKSHEET: &str = "依這份學習單做課堂活動";

/// Whether a request is only a chip or tool label.
pub fn is_bare_label(request: &str) -> bool {
    BARE_LABELS.contains(&request.trim())
}

/// The 「教師的要求」 of a request: trimmed, at most [`MAX_REQUEST_CHARS`], and empty when it is
/// only a chip or tool label.
pub fn own_request(raw: Option<&str>) -> AppResult<&str> {
    let request = raw.unwrap_or_default().trim();
    max_chars_400("內容", request, MAX_REQUEST_CHARS)?;
    Ok(if is_bare_label(request) { "" } else { request })
}
