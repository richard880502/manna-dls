//! 逐區修改 (docs/WORKSHEET_BLOCK_EDIT_RESEARCH.md §4–§5; contract: docs/API.md「學習單：逐區修改與
//! 註記」): what `worksheet_block_revise` writes, how it is merged with the block, and the
//! proposals the teacher accepts or discards. The model call itself is in [`super::ai::revise`].
//!
//! The model sees one block and lists every question of it, marking each `keep` or not. The
//! server builds the result from the stored block: a kept question is the stored one, byte for
//! byte (same id, the teacher's edits, levels, hint); a changed one keeps everything the model
//! does not write (id, levels, hint, purpose). The model also sees what the block prints besides
//! its questions (the scaffolds, the word table, the Glossary) and may keep, change, remove or
//! add them, each by its code (`S1`, `W1`, `G1`): the stored one is kept unless the model lists it
//! (a word added to the table must be in the material, its level comes from the word list, an
//! 指示用語 keeps the hint the code gave it). Fields it never sees (notes, and whatever later work
//! adds) are untouched. What may change is decided by the code ([`Scope`]), not by the prompt:
//! with notes only on some questions, the others, the title, the instructions and the scaffolds
//! are kept whatever the model wrote.

pub const KEY_BLOCK_REVISE: &str = "worksheet_block_revise";
pub const SCHEMA_NAME: &str = "worksheet_block_revise";
pub const SCAFFOLD: &str = "SC-WS-BLOCK-REVISE";
pub const REPLY_CHARS: usize = 200;
pub const MAX_INSTRUCTION_CHARS: usize = 2000;
/// What a new code for a question added by the model is called in the schema.
pub const NEW: &str = "new";

/// Who asked for a proposal (`worksheet_block_proposals.origin`).
pub const ORIGIN_TEACHER: &str = "teacher";
pub const ORIGIN_COMPOSE_ADAPT: &str = "compose_adapt";

pub const STATUS_RUNNING: &str = "running";
pub const STATUS_PROPOSED: &str = "proposed";
pub const STATUS_ACCEPTED: &str = "accepted";
pub const STATUS_REJECTED: &str = "rejected";
pub const STATUS_STALE: &str = "stale";
pub const STATUS_FAILED: &str = "failed";

pub const MSG_STALE_RUN: &str = "這次修改中斷了（可能是系統剛更新）。請再請 Manna 改一次。";
pub const MSG_CHANGED_MEANWHILE: &str =
    "這一區在 Manna 改好之後又被改過了，所以這個修改沒有套用。可以再請 Manna 改一次。";
/// An earlier attempt of the round whose block was changed since.
pub const MSG_EARLIER_CHANGED: &str = "這一區之後改過了，這個版本不能直接採用。";
pub const MSG_ANOTHER_RUNNING: &str = "Manna 正在改另一區，好了之後再送出。";
pub const MSG_BLOCK_RUNNING: &str = "Manna 還在改這一區，好了之後再採用。";

mod persistence;
mod rules;

use std::collections::HashMap;

use super::assemble::project;
use super::store::Worksheet;
use super::Output;
use super::{Audience, Content, Level};

/// What the worksheet's current questions were made as (the generation's settings; before any
/// generation, the worksheet's own).
pub fn current_output(ws: &Worksheet, content: &Content) -> Output {
    content.generation_settings(&ws.settings).output
}

/// The versions a rewritten question may appear in: the worksheet's own, else all three for
/// tiered practice, else the standard one.
pub fn revision_levels(ws: &Worksheet, content: &Content) -> Vec<Level> {
    if !content.levels.is_empty() {
        content.levels.clone()
    } else if current_output(ws, content) == Output::Tiered {
        Level::ALL.to_vec()
    } else {
        vec![Level::Standard]
    }
}

/// The letter of every block and the printed number of every question, as the sheet of `level`
/// prints them for `audience`.
pub fn sheet_index(
    title: &str,
    content: &Content,
    level: Level,
    audience: Audience,
) -> (HashMap<String, String>, HashMap<String, usize>) {
    let sheet = project(title, content, level, audience);
    let labels = sheet
        .blocks
        .iter()
        .map(|b| (b.id.clone(), b.label.clone()))
        .collect();
    let printed = sheet
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| (i.id.clone(), i.no)))
        .collect();
    (labels, printed)
}

pub use persistence::*;
pub use rules::*;
