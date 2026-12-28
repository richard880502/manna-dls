//! 組合學習單 (docs/COMMUNITY.md「挑大題合成」): the caller ticks 大題 (blocks) in several shared
//! worksheets and gets ONE private worksheet made of them.
//!
//! Like [`super::remix`] the result is the printed document and nothing that belongs to the
//! owners: no lesson, class, 備課對話, template, SOP, library material, 教師的要求, brief,
//! 教師備註 ([`super::drop_author_notes`]), comments or history, and every id that points into an
//! owner's SOP or templates is cleared. Unlike a
//! remix it is built, not copied, so every id that is only unique inside one source (blocks,
//! questions, paragraphs, objectives, picture slots) is made again, in one pass ([`build`]).
//!
//! What is on the wall, and may be taken, is read in ONE place ([`lock_sources`], [`available`],
//! [`sources_of`]): they are the only functions here that read the share state, which lives in
//! the worksheet's row of `community_posts` (shared, not hidden by the PI, open to remix, under
//! which name), like everywhere else in the community.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Transaction};

use super::{
    notify_borrowed, owner_key, owner_name, post_on_wall, process, require_enabled, source_columns,
    visible, RemixSource, SourceRow, OWNER_CODE, OWNER_KEY,
};
use crate::application::worksheets::{chosen_material, library_material};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::store::{self as material_store, LinkTarget};
use crate::materials::PastedMaterial;
use crate::validation::max_chars_400;
use crate::worksheet::ai::adapt;
use crate::worksheet::assemble::{project, Sheet};
use crate::worksheet::material::{
    Material, MaterialParagraph, MaterialSource, SOURCE_LIBRARY, SOURCE_PASTED,
};
use crate::worksheet::store;
use crate::worksheet::{
    auto_filename, Audience, Block, Brief, Content, Level, Objective, Settings, MAX_BLOCKS,
    MAX_TITLE_CHARS as MAX_MATERIAL_TITLE_CHARS,
};
use crate::AppState;

/// Most source worksheets in one composition.
pub const MAX_SOURCES: usize = 6;
/// Most blocks in one composition.
pub const MAX_PICKED: usize = 20;
/// What a composition is called when the teacher gives no title.
pub const DEFAULT_TITLE: &str = "組合學習單";
const MAX_TITLE_CHARS: usize = 80;
const UNTITLED: &str = "未命名的學習單";

const MSG_WITHDRAWN: &str = "你挑的學習單裡有一份已經取消分享或被刪除，沒辦法合成。";
const MSG_NO_REMIX: &str = "你挑的學習單裡有一份的老師沒有開放改編。";

// ---------------------------------------------------------------- request

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub worksheet_id: i64,
    /// Block ids of that worksheet, in the order they go into the new one.
    pub block_ids: Vec<String>,
}

/// What happens to the picked blocks' content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// 照原樣搬過來: the blocks come with their source's text.
    #[default]
    AsIs,
    /// 請 Manna 配合新課文調整: the blocks go with the chosen text and Manna rewrites them one by
    /// one ([`adapt`]).
    Adapt,
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::AsIs => "as_is",
            Self::Adapt => "adapt",
        }
    }
}

const MSG_NEEDS_MATERIAL: &str = "請先選一篇課文，或貼上課文。";
const MSG_NO_MATERIAL_NEEDED: &str = "照原樣搬過來時不需要另外選課文。";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComposeRequest {
    /// 1–80 characters; left out or blank: 「組合學習單」.
    pub title: Option<String>,
    /// The blocks in the order of the new worksheet. A worksheet may appear in several parts
    /// (the order of the blocks is the caller's); at most [`MAX_SOURCES`] different ones.
    pub parts: Vec<Part>,
    /// Default `as_is`.
    #[serde(default)]
    pub mode: Mode,
    /// `adapt` only: a library material of the caller's (or a platform one) ...
    pub material_id: Option<i64>,
    /// ... of which only these paragraphs (empty or absent: all).
    pub paragraph_ids: Option<Vec<String>>,
    /// ... or a pasted text (which goes into her library like anywhere else). `material_id` wins.
    pub material: Option<PastedMaterial>,
}

/// What `POST /api/community/compose/availability` answers: the worksheets of `ids` that can be
/// taken from now, and the others (withdrawn, deleted, not open to remix, or not there).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvailabilityRequest {
    pub worksheet_ids: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct Availability {
    pub available: Vec<i64>,
    pub unavailable: Vec<i64>,
}

/// The shape of the request, before anything is read.
pub(super) struct Picks {
    title: String,
    /// Source ids in order of first appearance.
    sources: Vec<i64>,
    /// (index into `sources`, block id) in the order of the new worksheet.
    blocks: Vec<(usize, String)>,
}

fn check_request(req: &ComposeRequest) -> AppResult<Picks> {
    let title = match req.title.as_deref().map(str::trim) {
        None | Some("") => DEFAULT_TITLE.to_string(),
        Some(t) => {
            max_chars_400("標題", t, MAX_TITLE_CHARS)?;
            t.to_string()
        }
    };
    let has_material = req.material_id.is_some()
        || req
            .material
            .as_ref()
            .is_some_and(|m| !m.text.trim().is_empty());
    match req.mode {
        Mode::Adapt if !has_material => return Err(AppError::bad_request(MSG_NEEDS_MATERIAL)),
        Mode::AsIs
            if req.material_id.is_some()
                || req.paragraph_ids.is_some()
                || req.material.is_some() =>
        {
            return Err(AppError::bad_request(MSG_NO_MATERIAL_NEEDED))
        }
        _ => {}
    }
    if req.parts.is_empty() {
        return Err(AppError::bad_request("請先挑幾個大題。"));
    }
    let mut sources: Vec<i64> = Vec::new();
    let mut blocks: Vec<(usize, String)> = Vec::new();
    let mut seen: HashSet<(i64, &str)> = HashSet::new();
    for part in &req.parts {
        if part.block_ids.is_empty() {
            return Err(AppError::bad_request("每一份學習單至少要挑一個大題。"));
        }
        let index = match sources.iter().position(|id| *id == part.worksheet_id) {
            Some(i) => i,
            None => {
                sources.push(part.worksheet_id);
                sources.len() - 1
            }
        };
        for block in &part.block_ids {
            if !seen.insert((part.worksheet_id, block.as_str())) {
                return Err(AppError::bad_request("同一個大題不能挑兩次。"));
            }
            blocks.push((index, block.clone()));
        }
    }
    if sources.len() > MAX_SOURCES {
        return Err(AppError::bad_request(format!(
            "最多從 {MAX_SOURCES} 份學習單合成一份。"
        )));
    }
    if blocks.len() > MAX_PICKED {
        return Err(AppError::bad_request(format!(
            "最多挑 {MAX_PICKED} 個大題。"
        )));
    }
    Ok(Picks {
        title,
        sources,
        blocks,
    })
}

// ---------------------------------------------------------------- the share state (one place)

/// Where a source came from, for the research record and 「來源」 of a block.
const ORIGIN_OWN: &str = "own";
const ORIGIN_SAVED: &str = "saved";
const ORIGIN_WALL: &str = "wall";

const MSG_NOT_GENERATED: &str = "這份學習單還沒有內容，不能挑大題。";

/// A worksheet the caller may take blocks from: her own, or one on the wall.
struct Source {
    id: i64,
    title: String,
    /// The caller's own worksheet, shared or not: her own 教師備註 may come along.
    own: bool,
    /// `own`, `saved` (on the wall and in her 收藏) or `wall`.
    origin: &'static str,
}

/// The sources of a composition, read and locked, in the order of `ids`. Two kinds, read by two
/// queries (Postgres cannot lock the nullable side of an outer join, so one `LEFT JOIN` of the
/// posts is not possible):
///
/// * the caller's own worksheets, shared or not, as long as they are not deleted and have
///   content;
/// * the others': on the wall (shared, not hidden by the PI) and open to remix.
///
/// Both are `FOR SHARE`: a withdrawal or a PI hide that comes in meanwhile waits for the
/// transaction, so what was checked still holds when the copy is made; one that was already under
/// way wins, see [`post_on_wall`]. The answers do not name the worksheet: the caller may pass any
/// id, and one that is somebody else's and not on the wall is just as "not there" as a deleted one.
async fn lock_sources(
    tx: &mut Transaction<'_, Postgres>,
    caller: i64,
    ids: &[i64],
) -> AppResult<Vec<Source>> {
    let own: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT w.id, w.title, w.generated FROM worksheets w
          WHERE w.id = ANY($1) AND w.teacher_id = $2 AND w.deleted_at IS NULL FOR SHARE OF w",
    )
    .bind(ids)
    .bind(caller)
    .fetch_all(&mut **tx)
    .await?;
    let rest: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| !own.iter().any(|o| o.0 == *id))
        .collect();
    let wall: Vec<(i64, String, bool, bool)> = sqlx::query_as(&format!(
        "SELECT w.id, w.title, cp.allow_remix,
                EXISTS (SELECT 1 FROM community_saves s
                         WHERE s.post_id = cp.id AND s.teacher_id = $2)
           FROM worksheets w
           JOIN community_posts cp ON cp.worksheet_id = w.id
          WHERE w.id = ANY($1) AND w.teacher_id <> $2 AND {} AND {} FOR SHARE OF w, cp",
        visible("w"),
        post_on_wall("cp")
    ))
    .bind(&rest)
    .bind(caller)
    .fetch_all(&mut **tx)
    .await?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some((_, title, generated)) = own.iter().find(|r| r.0 == *id) {
            if !generated {
                return Err(AppError::bad_request(MSG_NOT_GENERATED));
            }
            out.push(Source {
                id: *id,
                title: title.clone(),
                own: true,
                origin: ORIGIN_OWN,
            });
            continue;
        }
        let Some((_, title, allow_remix, saved)) = wall.iter().find(|r| r.0 == *id) else {
            return Err(AppError::not_found(MSG_WITHDRAWN));
        };
        if !allow_remix {
            return Err(AppError::Forbidden(MSG_NO_REMIX.into()));
        }
        out.push(Source {
            id: *id,
            title: title.clone(),
            own: false,
            origin: if *saved { ORIGIN_SAVED } else { ORIGIN_WALL },
        });
    }
    Ok(out)
}

/// Which of `ids` can be taken from now ([`lock_sources`]'s rule, without the lock).
pub async fn available(
    state: &AppState,
    caller: i64,
    req: &AvailabilityRequest,
) -> AppResult<Availability> {
    require_enabled(&state.db).await?;
    if req.worksheet_ids.len() > 100 {
        return Err(AppError::bad_request("一次最多問 100 份。"));
    }
    let open: Vec<i64> = sqlx::query_scalar(&format!(
        "SELECT w.id FROM worksheets w
           LEFT JOIN community_posts cp ON cp.worksheet_id = w.id
          WHERE w.id = ANY($1)
            AND ((w.teacher_id = $2 AND w.deleted_at IS NULL AND w.generated)
                 OR (w.teacher_id <> $2 AND cp.allow_remix AND {}))",
        visible("w")
    ))
    .bind(&req.worksheet_ids)
    .bind(caller)
    .fetch_all(&state.db)
    .await?;
    let (available, unavailable) = req.worksheet_ids.iter().partition(|id| open.contains(id));
    Ok(Availability {
        available,
        unavailable,
    })
}

/// 「改編自」 of a composed worksheet: the sources that are still on the wall, in the order they
/// were composed (the switch off: none).
pub async fn sources_of(db: &PgPool, worksheet_id: i64) -> AppResult<Vec<RemixSource>> {
    if !crate::settings::community_enabled(db).await? {
        return Ok(Vec::new());
    }
    let rows: Vec<SourceRow> = sqlx::query_as(&format!(
        "SELECT {}
           FROM worksheet_compose_sources s
           JOIN worksheets w ON w.id = s.source_id
           JOIN community_posts cp ON cp.worksheet_id = w.id
           JOIN teachers t ON t.id = w.teacher_id
          WHERE s.worksheet_id = $1 AND {}
          ORDER BY s.position, w.id",
        source_columns("s.worksheet_id"),
        visible("w")
    ))
    .bind(worksheet_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(RemixSource::from).collect())
}

/// 「來源」 of one block of a composed worksheet.
#[derive(Debug, Serialize)]
pub struct BlockSource {
    pub block_id: String,
    pub id: i64,
    pub title: String,
    /// Another teacher's name for it (her code, or the anonymous name); none for the caller's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    /// The card another teacher's name links to; none for 「一位老師」 and the caller's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_key: Option<String>,
    pub is_mine: bool,
}

/// The source of each block of `worksheet_id` that is still in it (`present`: the ids of the
/// latest version's blocks). Another teacher's worksheet is named only while it is still on the
/// wall and the switch is on, like 「改編自」 ([`sources_of`]); the caller's own, while it is not
/// deleted. Whatever else it was is no longer a source worth showing, so the line goes.
pub async fn block_sources(
    db: &PgPool,
    worksheet_id: i64,
    owner: i64,
    present: &[String],
) -> AppResult<Vec<BlockSource>> {
    let enabled = crate::settings::community_enabled(db).await?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, i64, String, Option<String>, Option<String>, bool)> =
        sqlx::query_as(&format!(
            "SELECT cb.block_id, w.id, w.title, {OWNER_CODE}, {OWNER_KEY}, (w.teacher_id = $2)
           FROM worksheet_compose_blocks cb
           JOIN worksheets w ON w.id = cb.source_id
           JOIN teachers t ON t.id = w.teacher_id
           LEFT JOIN community_posts cp ON cp.worksheet_id = w.id
          WHERE cb.worksheet_id = $1 AND w.deleted_at IS NULL
            AND (w.teacher_id = $2 OR ($3 AND {}))
          ORDER BY cb.position",
            visible("w")
        ))
        .bind(worksheet_id)
        .bind(owner)
        .bind(enabled)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|r| present.contains(&r.0))
        .map(|(block_id, id, title, code, key, is_mine)| BlockSource {
            block_id,
            id,
            title,
            owner_key: (!is_mine)
                .then(|| owner_key(code.as_deref(), key))
                .flatten(),
            owner_name: (!is_mine).then(|| owner_name(code)),
            is_mine,
        })
        .collect())
}

// ---------------------------------------------------------------- building the document

/// One source as `build` reads it.
pub(super) struct SourceDoc {
    pub id: i64,
    pub title: String,
    /// The composing teacher's own worksheet (her notes on it are hers to keep).
    pub own: bool,
    pub origin: &'static str,
    pub material: Material,
    pub settings: Settings,
    pub content: Content,
    pub version_no: i32,
}

/// A picture slot that moves to another block / slot id; its rows are copied under the new ids.
#[derive(Debug, PartialEq)]
pub(super) struct SlotMove {
    pub source_id: i64,
    pub block_id: String,
    pub slot_id: String,
    pub new_block_id: String,
    pub new_slot_id: String,
}

pub(super) struct Composed {
    pub material: Material,
    pub settings: Settings,
    pub content: Content,
    pub slots: Vec<SlotMove>,
    /// (source id, blocks taken) in order of first appearance.
    pub counts: Vec<(i64, i32)>,
}

/// The ids of the blocks a version of the student sheet prints, over every version.
fn printed_ids(title: &str, content: &Content) -> HashSet<String> {
    content
        .printed_levels()
        .into_iter()
        .flat_map(|level| {
            let sheet = project(title, content, level, Audience::Student);
            sheet.blocks.into_iter().chain(sheet.last_page)
        })
        .map(|b| b.id)
        .collect()
}

/// The blocks of `sheet`, for the preview's 「挑大題」 list.
#[derive(Debug, Serialize)]
pub struct PrintedBlock {
    pub id: String,
    /// 「A」「B」…; empty for the exit ticket.
    pub label: String,
    pub title: String,
}

pub fn printed_blocks(sheet: &Sheet) -> Vec<PrintedBlock> {
    sheet
        .all_blocks()
        .map(|b| PrintedBlock {
            id: b.id.clone(),
            label: b.label.clone(),
            title: b.title.clone(),
        })
        .collect()
}

/// The version of a source that fills `target` when the source has not got it: the source's own
/// when it has it, else its 一般版, else its first.
fn source_level(source: &[Level], target: Level) -> Option<Level> {
    if source.contains(&target) {
        Some(target)
    } else if source.contains(&Level::Standard) {
        Some(Level::Standard)
    } else {
        Level::ALL.into_iter().find(|l| source.contains(l))
    }
}

/// Re-points everything in `block` that carries a version, from the versions of its source
/// (`from`) to those of the new worksheet (`to`): what the source printed in `source_level(T)`
/// is printed in T. A single-version block in a three-version sheet prints the same in all
/// three; a three-version block in a one-version sheet keeps that version's content only.
/// Questions, scaffolds and glosses that then print nowhere are dropped; a question's tiers
/// are copied per target version, and organizer cells keep the versions they were given in.
fn adapt_levels(block: &mut Block, from: &[Level], to: &[Level]) {
    let target: Vec<Level> = Level::ALL.into_iter().filter(|l| to.contains(l)).collect();
    let source: Vec<Level> = Level::ALL
        .into_iter()
        .filter(|l| from.contains(l))
        .collect();
    if target.is_empty() || source.is_empty() || target == source {
        return;
    }
    let pairs: Vec<(Level, Level)> = target
        .iter()
        .filter_map(|t| source_level(&source, *t).map(|s| (*t, s)))
        .collect();
    let remap = |levels: &[Level]| -> Vec<Level> {
        pairs
            .iter()
            .filter(|(_, s)| levels.contains(s))
            .map(|(t, _)| *t)
            .collect()
    };
    for item in &mut block.items {
        let tiers = std::mem::take(&mut item.tiers);
        item.levels = remap(&item.levels);
        item.tiers = pairs
            .iter()
            .filter(|(t, _)| item.levels.contains(t))
            .filter_map(|(t, s)| {
                tiers.iter().find(|x| x.level == *s).map(|x| {
                    let mut x = x.clone();
                    x.level = *t;
                    x
                })
            })
            .collect();
        if let Some(org) = &mut item.organizer {
            for cell in org.sections.iter_mut().flat_map(|s| s.cells.iter_mut()) {
                cell.prefilled = remap(&cell.prefilled);
            }
        }
    }
    block.items.retain(|i| !i.levels.is_empty());
    for scaffold in &mut block.scaffolds {
        scaffold.levels = remap(&scaffold.levels);
    }
    block.scaffolds.retain(|s| !s.levels.is_empty());
    for gloss in &mut block.glosses {
        gloss.levels = remap(&gloss.levels);
    }
    block.glosses.retain(|g| !g.levels.is_empty());
}

/// `old` with its block prefix replaced by `new` (`b2-i3` → `b5-i3`, so the question's own number
/// that the texts refer to stays), or `{new}-{kind}{n}` when it does not start with the block id.
fn renamed(old: &str, old_block: &str, new_block: &str, kind: char, n: usize) -> String {
    match old.strip_prefix(old_block) {
        Some(rest) if !old_block.is_empty() => format!("{new_block}{rest}"),
        _ => format!("{new_block}-{kind}{n}"),
    }
}

/// `id`, or `id` with a suffix when `taken` has it (the renaming of two ids met).
fn unique(id: String, taken: &mut HashSet<String>) -> String {
    let mut candidate = id.clone();
    let mut k = 1;
    while !taken.insert(candidate.clone()) {
        k += 1;
        candidate = format!("{id}-{k}");
    }
    candidate
}

/// The new worksheet's document from the picked blocks.
///
/// * Material: the paragraphs the taken blocks use, source after source (in order of first
///   appearance), each with a new id `p1…pN` (so `paragraph_seq` is N). A block that names
///   paragraphs uses those; a block that names none (it covers its source's whole text) uses
///   all of the source's paragraphs, and now names them, so that it does not come to cover the
///   other sources' text too.
/// * Objectives: those the taken blocks point at, new ids `o1…`, no `sop_id`.
/// * Blocks: new ids `b1…bN` in order; their questions, scaffolds and picture slots follow
///   (`b2-i3` becomes `b5-i3`, a slot `b5-p1`); `sop_block_id` and `template_section_id` cleared.
/// * Versions (`levels`): the first source's decide; blocks of a source with other versions are
///   adapted ([`adapt_levels`]).
/// * Their order, the objectives switch, the vocabulary switches: the first source's;
///   `notices` start empty, and `chosen` too unless it is a 自己找規則 句型學習單.
/// * Settings: the first source's, without its 內容目標 and 語言目標 (they describe that one
///   source; the objectives of the document are the ones above) and its 「需要配圖」 asks.
///
/// `adapt`: the text the blocks go with ([`Mode::Adapt`]): it is the new worksheet's material as
/// it is, and the blocks name no paragraph (the whole text) because the ids of their source's
/// paragraphs mean nothing in it.
pub(super) fn build(
    sources: &[SourceDoc],
    picks: &Picks,
    adapt: Option<Material>,
) -> AppResult<Composed> {
    let adapting = adapt.is_some();
    let first = sources
        .first()
        .ok_or_else(|| AppError::bad_request("請先挑幾個大題。"))?;
    // The blocks, found and checked in the order given.
    let printed: Vec<HashSet<String>> = sources
        .iter()
        .map(|s| printed_ids(&s.title, &s.content))
        .collect();
    let mut taken: Vec<(usize, &Block)> = Vec::new();
    for (index, id) in &picks.blocks {
        let source = &sources[*index];
        let found = source
            .content
            .block(id)
            .filter(|b| b.enabled && printed[*index].contains(&b.id));
        let Some(block) = found else {
            let title = source.title.trim();
            return Err(AppError::bad_request(format!(
                "「{}」裡找不到你挑的大題，它可能已經被改掉或關掉了。",
                if title.is_empty() { UNTITLED } else { title }
            )));
        };
        taken.push((*index, block));
    }

    // Which paragraphs of each source are used.
    let mut used: Vec<HashSet<&str>> = vec![HashSet::new(); sources.len()];
    let mut whole: Vec<bool> = vec![false; sources.len()];
    let known = |index: usize, id: &str| {
        sources[index]
            .material
            .paragraphs
            .iter()
            .any(|p| p.id == id)
    };
    for (index, block) in &taken {
        let named: Vec<&str> = block
            .paragraph_ids
            .iter()
            .map(String::as_str)
            .filter(|id| known(*index, id))
            .collect();
        if named.is_empty() && !adapting {
            whole[*index] = true;
        }
        if !adapting {
            used[*index].extend(named);
        }
    }
    let mut paragraphs: Vec<MaterialParagraph> = Vec::new();
    let mut new_paragraph: HashMap<(usize, &str), String> = HashMap::new();
    for (index, source) in sources.iter().enumerate() {
        for p in &source.material.paragraphs {
            if whole[index] || used[index].contains(p.id.as_str()) {
                let id = format!("p{}", paragraphs.len() + 1);
                new_paragraph.insert((index, p.id.as_str()), id.clone());
                paragraphs.push(MaterialParagraph {
                    id,
                    text: p.text.clone(),
                });
            }
        }
    }
    let whole_text = |index: usize| -> Vec<String> {
        sources[index]
            .material
            .paragraphs
            .iter()
            .filter_map(|p| new_paragraph.get(&(index, p.id.as_str())).cloned())
            .collect()
    };

    // The blocks, with their objectives and pictures.
    let mut objectives: Vec<Objective> = Vec::new();
    let mut new_objective: HashMap<(usize, String), String> = HashMap::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut slots: Vec<SlotMove> = Vec::new();
    let mut counts: Vec<(i64, i32)> = sources.iter().map(|s| (s.id, 0)).collect();
    for (k, (index, old)) in taken.iter().enumerate() {
        let new_id = format!("b{}", k + 1);
        let source = &sources[*index];
        let mut block = (*old).clone();
        if !source.own {
            super::drop_author_notes(&mut block);
        }
        adapt_levels(&mut block, &source.content.levels, &first.content.levels);
        counts[*index].1 += 1;

        let named: Vec<String> = old
            .paragraph_ids
            .iter()
            .filter_map(|id| new_paragraph.get(&(*index, id.as_str())).cloned())
            .collect();
        block.paragraph_ids = if adapting {
            Vec::new()
        } else if named.is_empty() {
            whole_text(*index)
        } else {
            named
        };

        // A word row names the paragraph it was taken from: the copy of that paragraph, or none
        // when the paragraph did not come along.
        for v in &mut block.vocabulary {
            v.paragraph_id = v
                .paragraph_id
                .as_deref()
                .and_then(|id| new_paragraph.get(&(*index, id)).cloned());
        }
        // The words and scaffolds the author removed are her discarded drafts: they do not come
        // along, as in a remix.
        block.vocabulary_removed.clear();
        block.scaffolds_removed.clear();

        block.objective_ids = old
            .objective_ids
            .iter()
            .filter_map(|oid| {
                if let Some(id) = new_objective.get(&(*index, oid.clone())) {
                    return Some(id.clone());
                }
                let objective = source.content.objectives.iter().find(|o| o.id == *oid)?;
                let id = format!("o{}", objectives.len() + 1);
                new_objective.insert((*index, oid.clone()), id.clone());
                objectives.push(Objective {
                    id: id.clone(),
                    sop_id: None,
                    ..objective.clone()
                });
                Some(id)
            })
            .collect();

        block.sop_block_id = None;
        block.template_section_id = None;
        let mut item_ids = HashSet::new();
        for (n, item) in block.items.iter_mut().enumerate() {
            item.id = unique(
                renamed(&item.id, &old.id, &new_id, 'i', n + 1),
                &mut item_ids,
            );
        }
        let mut scaffold_ids = HashSet::new();
        for (n, s) in block.scaffolds.iter_mut().enumerate() {
            s.id = unique(
                renamed(&s.id, &old.id, &new_id, 's', n + 1),
                &mut scaffold_ids,
            );
        }
        for (n, slot) in block.image_slots.iter_mut().enumerate() {
            let new_slot = format!("{new_id}-p{}", n + 1);
            slots.push(SlotMove {
                source_id: source.id,
                block_id: old.id.clone(),
                slot_id: slot.id.clone(),
                new_block_id: new_id.clone(),
                new_slot_id: new_slot.clone(),
            });
            slot.id = new_slot;
        }
        block.id = new_id;
        blocks.push(block);
    }

    let content = {
        let mut c = Content {
            objectives,
            show_objectives: first.content.show_objectives,
            blocks,
            levels: first.content.levels.clone(),
            student_order: first.content.student_order.clone(),
            vocabulary_at_end: first.content.vocabulary_at_end,
            vocabulary_language: first.content.vocabulary_language,
            vocabulary_language_by_level: first.content.vocabulary_language_by_level.clone(),
            // Except a 自己找規則 sheet's: without it the rule and the objective would print
            // before the students found them.
            chosen: first
                .content
                .chosen
                .clone()
                .filter(|_| first.content.discovers()),
            // A block of a 差異化學習單 keeps printing its 一般版 as written.
            differentiated_from: sources.iter().find_map(|s| s.content.differentiated_from),
            notices: Vec::new(),
            class_design: None,
        };
        if c.blocks.len() > MAX_BLOCKS {
            return Err(AppError::bad_request(format!(
                "一份學習單最多 {MAX_BLOCKS} 個區塊。"
            )));
        }
        c.normalise().map_err(AppError::bad_request)?;
        // A block whose content is in no version of the new worksheet (e.g. only in a version
        // that the first source does not have) cannot be taken.
        let prints = printed_ids(&picks.title, &c);
        for (k, (index, _)) in taken.iter().enumerate() {
            if !prints.contains(&format!("b{}", k + 1)) {
                let title = sources[*index].title.trim();
                return Err(AppError::bad_request(format!(
                    "「{}」裡你挑的大題，在合成後的版本裡沒有內容可以印。",
                    if title.is_empty() { UNTITLED } else { title }
                )));
            }
        }
        c
    };
    let mut settings = first.settings.clone();
    settings.content_objective = None;
    settings.language_objective = None;
    // What the author typed under 「需要配圖」 stays hers.
    settings.pictures.clear();
    let settings = settings.normalised().map_err(AppError::bad_request)?;
    let material = adapt.unwrap_or_else(|| Material {
        title: picks.title.clone(),
        source: MaterialSource {
            kind: SOURCE_PASTED.to_string(),
            ..MaterialSource::default()
        },
        paragraphs,
    });
    Ok(Composed {
        material,
        settings,
        content,
        slots,
        counts,
    })
}

// ---------------------------------------------------------------- the endpoint

/// What a composition made.
pub struct Composition {
    pub worksheet_id: i64,
    /// Manna is going to adapt the blocks to the new text ([`Mode::Adapt`]).
    pub adapting: bool,
}

/// The text of an `adapt` request, with the paragraph counter its worksheet starts from. A pasted
/// text goes into the library like anywhere else (and stays there if the composition then fails).
async fn adapt_material(
    db: &PgPool,
    teacher_id: i64,
    req: &ComposeRequest,
) -> AppResult<(Material, i32)> {
    let (material, seq) = match req.material_id {
        Some(id) => chosen_material(db, teacher_id, id, req.paragraph_ids.as_deref()).await?,
        None => {
            let pasted = req
                .material
                .as_ref()
                .ok_or_else(|| AppError::bad_request(MSG_NEEDS_MATERIAL))?;
            pasted.check(MAX_MATERIAL_TITLE_CHARS)?;
            library_material(db, teacher_id, None, 0, pasted).await?
        }
    };
    if material.paragraphs.is_empty() {
        return Err(AppError::bad_request(MSG_NEEDS_MATERIAL));
    }
    Ok((material, seq))
}

/// 挑大題合成: makes the caller's private worksheet from the blocks picked; returns its id.
/// `track` is the caller's school track (what the adaptation of [`Mode::Adapt`] works with).
pub async fn compose(
    state: &AppState,
    teacher_id: i64,
    track: &str,
    req: ComposeRequest,
) -> AppResult<Composition> {
    let db = &state.db;
    require_enabled(db).await?;
    let picks = check_request(&req)?;
    let adapting = req.mode == Mode::Adapt;
    let chosen = if adapting {
        Some(adapt_material(db, teacher_id, &req).await?)
    } else {
        None
    };

    let mut tx = db.begin().await?;
    // Checked and locked inside the transaction: a withdrawal that came in meanwhile wins.
    let locked = lock_sources(&mut tx, teacher_id, &picks.sources).await?;
    let mut docs = Vec::with_capacity(locked.len());
    for source in locked {
        let (Json(material), Json(settings)): (Json<Material>, Json<Settings>) =
            sqlx::query_as("SELECT material, settings FROM worksheets WHERE id = $1")
                .bind(source.id)
                .fetch_one(&mut *tx)
                .await?;
        let latest = store::latest(&mut *tx, source.id).await?;
        docs.push(SourceDoc {
            id: source.id,
            title: source.title,
            own: source.own,
            origin: source.origin,
            material,
            settings,
            content: latest.content,
            version_no: latest.version_no,
        });
    }
    let built = build(&docs, &picks, chosen.as_ref().map(|(m, _)| m.clone()))?;
    let filename = auto_filename(&built.material, None);
    let brief = Brief::default();
    let seq = chosen
        .as_ref()
        .map_or(built.material.paragraphs.len() as i32, |(_, seq)| *seq);

    let copy: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, title, filename, material, paragraph_seq, settings,
                                 suggested, brief, generated, entry)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, TRUE, 'community_compose') RETURNING id",
    )
    .bind(teacher_id)
    .bind(&picks.title)
    .bind(&filename)
    .bind(Json(&built.material))
    .bind(seq)
    .bind(Json(&built.settings))
    .bind(Json(&brief))
    .fetch_one(&mut *tx)
    .await?;
    // The text the blocks are adapted to is used by the new worksheet like in any other.
    if let (Some(material_id), true) = (
        built.material.source.material_id,
        adapting
            && (built.material.source.kind == SOURCE_PASTED
                || built.material.source.kind == SOURCE_LIBRARY),
    ) {
        material_store::link(&mut *tx, material_id, LinkTarget::Worksheet(copy)).await?;
    }

    // The pictures of the taken blocks: the same stored files (a picture never changes and is
    // never deleted), their own rows under the new block and slot ids.
    for source in &docs {
        let moves: Vec<&SlotMove> = built
            .slots
            .iter()
            .filter(|m| m.source_id == source.id)
            .collect();
        if moves.is_empty() {
            continue;
        }
        let field = |f: fn(&SlotMove) -> &str| -> Vec<String> {
            moves.iter().map(|m| f(m).to_string()).collect()
        };
        sqlx::query(
            "INSERT INTO worksheet_images (worksheet_id, teacher_id, block_id, slot_id, source,
                                           status, current, storage_key, content_type, bytes,
                                           width, height, sha256, finished_at)
             SELECT $1, $2, m.new_block, m.new_slot, i.source, i.status, TRUE, i.storage_key,
                    i.content_type, i.bytes, i.width, i.height, i.sha256, now()
               FROM worksheet_images i
               JOIN UNNEST($4::text[], $5::text[], $6::text[], $7::text[])
                    AS m(old_block, old_slot, new_block, new_slot)
                 ON i.block_id = m.old_block AND i.slot_id = m.old_slot
              WHERE i.worksheet_id = $3 AND i.current AND i.status IN ('done', 'removed')",
        )
        .bind(copy)
        .bind(teacher_id)
        .bind(source.id)
        .bind(field(|m| &m.block_id))
        .bind(field(|m| &m.slot_id))
        .bind(field(|m| &m.new_block_id))
        .bind(field(|m| &m.new_slot_id))
        .execute(&mut *tx)
        .await?;
    }
    store::insert_version(
        &mut tx,
        copy,
        &built.content,
        &store::VersionSource::Created,
    )
    .await?;
    for (position, (source_id, blocks)) in built.counts.iter().enumerate() {
        let origin = docs.iter().find(|d| d.id == *source_id).map(|d| d.origin);
        sqlx::query(
            "INSERT INTO worksheet_compose_sources (worksheet_id, source_id, blocks, position,
                                                    origin)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(copy)
        .bind(source_id)
        .bind(blocks)
        .bind(position as i32)
        .bind(origin)
        .execute(&mut *tx)
        .await?;
    }
    // The authors of the worksheets that were taken are told, as in a remix: one notice per
    // source that is not the caller's own (the rule the borrow count uses), and nothing about
    // her, the new worksheet or the blocks she picked.
    for source in docs.iter().filter(|d| !d.own) {
        let author: i64 = sqlx::query_scalar("SELECT teacher_id FROM worksheets WHERE id = $1")
            .bind(source.id)
            .fetch_one(&mut *tx)
            .await?;
        notify_borrowed(
            &mut tx,
            author,
            source.id,
            &source.title,
            &format!("borrowed:{copy}:{}", source.id),
        )
        .await?;
    }
    // Which block of which source each block of the new worksheet is (`b{k}` is the k-th pick).
    for (k, (index, source_block)) in picks.blocks.iter().enumerate() {
        sqlx::query(
            "INSERT INTO worksheet_compose_blocks
                    (worksheet_id, block_id, position, source_id, source_block_id, adapt)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(copy)
        .bind(format!("b{}", k + 1))
        .bind(k as i32)
        .bind(docs[*index].id)
        .bind(source_block)
        .bind(adapting.then_some("pending"))
        .execute(&mut *tx)
        .await?;
    }
    for (index, source) in docs.iter().enumerate().filter(|(_, d)| !d.own) {
        let taken: Vec<(String, &str)> = picks
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, (i, _))| *i == index)
            .map(|(k, (_, source_block))| (format!("b{}", k + 1), source_block.as_str()))
            .collect();
        let blocks: Vec<(&str, &str)> = taken.iter().map(|(b, s)| (b.as_str(), *s)).collect();
        let version_no = source.version_no;
        process::adopt(&mut tx, teacher_id, copy, source.id, version_no, &blocks).await?;
    }
    if adapting {
        adapt::begin(&mut tx, copy, teacher_id, track, picks.blocks.len() as i32).await?;
    }
    // Ids and counts only: no title, no text, no name.
    let by_source: Vec<Value> = picks
        .sources
        .iter()
        .enumerate()
        .map(|(index, id)| {
            json!({
                "source_id": id,
                "block_ids": picks
                    .blocks
                    .iter()
                    .filter(|(i, _)| *i == index)
                    .map(|(_, b)| b.as_str())
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    log_usage(
        &mut *tx,
        teacher_id,
        "community_compose",
        json!({
            "copy_id": copy,
            "sources": built.counts.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            "blocks": picks.blocks.len(),
            "picks": by_source,
            "origins": docs.iter().map(|d| d.origin).collect::<Vec<_>>(),
            "mode": req.mode.label(),
            "material_id": built.material.source.material_id.filter(|_| adapting),
            "paragraphs": adapting.then_some(built.material.paragraphs.len()),
        }),
    )
    .await?;
    tx.commit().await?;
    if adapting {
        adapt::advance(state, copy).await;
    }
    Ok(Composition {
        worksheet_id: copy,
        adapting,
    })
}
