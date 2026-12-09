//! 備課對話 (prep sessions): a conversation-first entry point (docs/API.md「Phase 2.6：備課對話」).
//!
//! A session holds the lesson's context (a library material or only a topic, an optional class
//! and template, the teacher's 出題選項 [`SessionOptions`]); every request is one turn, run in
//! the background ([`run`]). The kinds: `worksheet` / `assessment` / `comprehension` / `tiered`
//! make an ordinary worksheet and start its generation; `activity` plans a lesson (one model
//! call); `kit` (教學套件) does both, an activity plan and a tiered worksheet; `resources` lists
//! curriculum items and the teacher's own materials (no model); `chat` answers questions and
//! edits the session's worksheet with tools ([`chat`], docs/PREP_CHAT.md); `ask` and `revise`
//! are the earlier turns it replaced (no new ones are made).
//!
//! Every string and array the model writes has a cap in its JSON schema: the gateway enforces
//! `maxLength` / `maxItems` while decoding, which is what stops a runaway.

pub mod activity;
pub mod activity_outline;
pub mod chat;
pub mod context;
pub(crate) mod draft_blocks;
pub(crate) mod draft_carry;
pub(crate) mod draft_check;
pub(crate) mod draft_ocr;
pub mod draft_origin;
pub mod draft_upload;
pub mod fake;
pub mod images;
pub mod kind;
pub mod kit;
pub mod options;
pub mod plan;
pub mod plan_ask;
pub mod plan_part;
pub mod plan_save;
pub mod resources;
pub mod revision;
pub mod run;
pub mod selfcheck;
pub mod store;
pub mod worksheet;

pub use kind::*;
pub use kit::kit_error;
pub use options::*;
pub use plan::*;

#[cfg(test)]
mod tests;

/// The `ui_version` of the home page in the research log (`prep_session_created` and
/// `lesson_created` from the home page). 4: the third card was added; 5: issue #288 took
/// 「或直接跟 Manna 說」 away and gave 「Manna 幫我設計」 邊讀邊做／讀完再做 and 題數.
pub const HOME_UI_VERSION: i64 = 5;
