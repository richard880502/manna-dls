//! 社群 (docs/COMMUNITY.md): a teacher opts in to share a worksheet; the other teachers can
//! browse it, save it and remix it into a private copy. What is on the wall lives in
//! `community_posts` (one row per shared worksheet, one per 資源): this file is the worksheet
//! side, [`resources`] the 資源 side, [`attachments`] the note, links and pictures both share,
//! [`process`] what an author chose to share of how she designed a worksheet and [`moderation`] the
//! PI's power to take a post down. The retired columns `worksheets.shared_at`, `share_name`,
//! `share_allow_remix` and the table `worksheet_saves` are never read or written.
//!
//! What this module never hands out, whatever the caller asks: the owner's `teacher_id`, the
//! research id of an owner who shares anonymously, the owner's other worksheets, lessons, classes,
//! material library, memory or AI logs, and her requests, 備課對話, 單元想法 and lesson records
//! except the ones she ticked for this worksheet ([`process`]). A shared worksheet is only ever read
//! as its student sheet (what is printed), and a remix copies the document without any of those
//! links ([`remix`]).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder};

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::search;
use crate::validation::max_chars_400;
use crate::worksheet::assemble::{project, Sheet};
use crate::worksheet::images::{self, SlotState};
use crate::worksheet::material::{MaterialSource, SOURCE_PASTED};
use crate::worksheet::store;
use crate::worksheet::template::store as template_store;
use crate::worksheet::template::{
    scaffold_kinds, SupportRole, WsTemplate, WsTemplateSection, WsTemplateSupport,
    MAX_INSTRUCTION_STYLE_CHARS, MAX_ITEM_PATTERN_CHARS, MAX_SECTIONS, MAX_SUPPORTS,
    MAX_SUPPORT_HEADING_CHARS, MAX_SUPPORT_PATTERN_CHARS, MAX_TITLE_CHARS,
};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    auto_filename, student_tasks, Audience, Content, Level, Settings, ANSWER_FORMATS,
    GENERATION_OPTIONS,
};
use crate::AppState;

pub mod attachments;
pub mod cards;
pub mod compose;
pub mod moderation;
pub mod process;
pub mod reports;
pub mod resources;
pub mod stickers;
pub mod usage;

use attachments::{ImageRef, Link, LinkInput};
use stickers::StickerCount;

pub const MSG_DISABLED: &str = "社群功能目前沒有開放。";
pub const MSG_RESOURCES_DISABLED: &str = "說明文字與資源分享目前沒有開放。";
pub const MSG_NOT_FOUND: &str = "找不到這份分享的學習單，它可能已經取消分享。";

pub const DEFAULT_LIMIT: i64 = 24;
pub const MAX_LIMIT: i64 = 60;
const MAX_QUERY_CHARS: usize = 100;
/// A cover shows the top of the worksheet: this many blocks, this many questions in each.
const COVER_BLOCKS: usize = 2;
const COVER_ITEMS: usize = 3;
const COVER_WORDS: usize = 6;

/// Every community endpoint calls this first: with the switch off nothing is read or written.
pub async fn require_enabled(db: &PgPool) -> AppResult<()> {
    if crate::settings::community_enabled(db).await? {
        Ok(())
    } else {
        Err(AppError::Unavailable(MSG_DISABLED.into()))
    }
}

/// Every endpoint of the free-text parts (notes, links, pictures, 資源) calls this first: the
/// main switch and the second one must both be on.
pub async fn require_resources(db: &PgPool) -> AppResult<()> {
    require_enabled(db).await?;
    if crate::settings::community_resources_enabled(db).await? {
        Ok(())
    } else {
        Err(AppError::Unavailable(MSG_RESOURCES_DISABLED.into()))
    }
}

mod sharing;
use sharing::text_of;
pub use sharing::{post_for_upload, set_share, ShareName, ShareRequest, ShareState};
pub(crate) use sharing::{prepare_name, MSG_NEEDS_NAME};

mod wall;
use wall::page;
use wall::{
    check_query, clamp, content_of, cover, explain, lock_shared_post, CardRow, CARD_COLUMNS,
    CARD_FROM, FIELDS, LABELS, OBJECTIVES, REMIXES, STICKERS_OF_P,
};
pub use wall::{clamp_paging, explore, saved, Card, Meta, Page, Query, Sort};
pub(crate) use wall::{
    owner_key, owner_name, post_on_wall, visible, Scope, OWNER_AVATAR, OWNER_CODE, OWNER_KEY,
};

mod mine;
pub use mine::{mine, mine_one, mine_summary, Mine, MinePage, MineSummary};

mod preview;
pub use preview::{picture, preview, Preview};

mod saves;
use saves::shared_owner;
pub use saves::{save, unsave, use_as_template};

mod remix;
pub(crate) use remix::drop_author_notes;
use remix::{notify_borrowed, source_columns, SourceRow};
pub use remix::{remix, remix_source, RemixSource};

#[cfg(test)]
mod tests {
    use super::owner_key;

    #[test]
    fn only_a_signed_post_links_to_its_owner() {
        let key = || Some("k".to_string());
        assert_eq!(owner_key(Some("王老師"), key()), key());
        assert_eq!(owner_key(None, key()), None);
        assert_eq!(owner_key(Some("王老師"), None), None);
    }
}
