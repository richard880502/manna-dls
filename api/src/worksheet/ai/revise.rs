//! 逐區修改: one model call (`worksheet_block_revise`) for one block, run in the background, whose
//! result is a proposal ([`crate::worksheet::revise`]). Nothing in the worksheet changes until
//! the teacher accepts it, so a revision is not a worksheet job: it does not lock the editor or
//! hide the preview. One runs at a time per worksheet (parts of one worksheet asked for at once
//! repeat each other); 「再改一次」 is a new proposal with the next `round`, which changes the
//! request (the gateway caches identical ones).
//!
//! The call goes through the same helper as the 備課對話 calls (`generation::call`): `max_tokens`
//! always set, one retry with the temperature raised and the failed checks listed, every
//! attempt its own `ai_interactions` row, the material logged only as its length and a hash.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::RunInput;
use crate::ai::pipeline::Links;
use crate::audit::{events, log_usage};
use crate::error::{AppError, AppResult};
use crate::generation::{call, nothing, prep_snapshot, Call, CallFailure, Checked};
use crate::queue::handlers::REF_WORKSHEET_PROPOSAL;
use crate::text::{clip_chars, lines_or, or_none, NONE};
use crate::validation::max_chars_400;
use crate::worksheet::checks::pattern_leak::{LeakRule, MSG_WOULD_TELL};
use crate::worksheet::checks::real_quotes::{rewrites_an_exam, MSG_MISQUOTE};
use crate::worksheet::checks::SectionCtx;
use crate::worksheet::comments::{self, Comment, Field, STATUS_OPEN};
use crate::worksheet::images::actions;
use crate::worksheet::revise::{
    self as rv, code, current_output, frames_ok, gloss_code, max_items, max_tokens, merge,
    revision_levels, scaffold_code, sheet_index, word_code, Extras, MergeCtx, Merged, NewProposal,
    Proposal, RawBlockRevision, Scope, KEY_BLOCK_REVISE, SCAFFOLD, SCHEMA_NAME,
};
use crate::worksheet::template::MSG_EXTERNAL;
use crate::worksheet::AnswerFormat;
use crate::worksheet::Bloom;
use crate::worksheet::{
    store, Audience, Block, BlockKind, Content, Level, ScaffoldType, ANSWER_FORMATS, FMT_ORGANIZER,
    MAX_ID_CHARS,
};
use crate::AppState;

const BASE_TEMPERATURE: f32 = 0.2;
const MSG_INTERNAL: &str = "處理這次修改時發生錯誤。請再請 Manna 改一次。";
const MSG_NOTHING_TO_DO: &str = "請寫下想怎麼改這一區，或先在這一區加一則勾了「提供給 AI」的註記。";

/// Why a changed block cannot be proposed: it tells a pattern's rule too early, or rewrites a
/// past exam's sentence.
fn refusal(content: &Content, revised: &Block) -> Option<&'static str> {
    let mut after = content.clone();
    if let Some(b) = after.blocks.iter_mut().find(|b| b.id == revised.id) {
        *b = revised.clone();
    }
    if LeakRule::of(content).is_some_and(|rule| rule.adds_leak(content, &after)) {
        Some(MSG_WOULD_TELL)
    } else {
        rewrites_an_exam(content, &after).then_some(MSG_MISQUOTE)
    }
}

/// What the teacher asked for.
#[derive(Debug, Clone, Default)]
pub struct ReviseRequest {
    pub instruction: String,
    /// Notes to revise by; none (and no instruction) means every open note of the block that is
    /// shared with Manna.
    pub comment_ids: Vec<i64>,
    /// 「可以動到這一區的其他題」
    pub whole_block: bool,
    /// Pictures uploaded to the worksheet's prep session (`POST /api/prep-sessions/:id/images`),
    /// at most 2, sent with the request.
    pub image_ids: Vec<i64>,
    /// [`rv::ORIGIN_TEACHER`], or [`rv::ORIGIN_COMPOSE_ADAPT`] for the proposals the adaptation
    /// of a composed worksheet makes itself (they are not blocked by that adaptation).
    pub origin: &'static str,
}

/// A revision still `running` after two attempts and a margin died with the server. One whose
/// job waits in the AI queue (or runs from it) is not stale while the queue is on: the queue's
/// leases tell whether its server is alive.
pub async fn expire_stale(state: &AppState, worksheet_id: i64) -> sqlx::Result<()> {
    let after_secs = (state.ai.longest_timeout_secs() * 2 + 60) as f64;
    sqlx::query(&format!(
        "UPDATE worksheet_block_proposals p
            SET status = 'failed', error = $2, finished_at = now()
          WHERE p.worksheet_id = $1 AND p.status = 'running'
            AND p.created_at < now() - make_interval(secs => $3)
            AND NOT ($4 AND EXISTS (SELECT 1 FROM ai_jobs j
                             WHERE j.ref_kind = '{REF_WORKSHEET_PROPOSAL}' AND j.ref_id = p.id
                               AND j.status IN ('queued', 'running')))"
    ))
    .bind(worksheet_id)
    .bind(rv::MSG_STALE_RUN)
    .bind(after_secs)
    .bind(state.config.ai_queue_enabled)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// Checks the request while it can still be answered with a 4xx, opens a `running` proposal and
/// starts the call in the background.
pub async fn start(
    state: &AppState,
    input: RunInput,
    block_id: &str,
    req: ReviseRequest,
) -> AppResult<Proposal> {
    let db = &state.db;
    let ws = &input.worksheet;
    let latest = store::latest(db, ws.id).await?;
    let block = latest
        .content
        .block(block_id)
        .cloned()
        .ok_or_else(|| AppError::not_found("找不到這個區塊。"))?;
    if super::jobs(state, ws.id).await?.1 {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再請 Manna 改這一區。".to_string(),
        ));
    }
    if req.origin != rv::ORIGIN_COMPOSE_ADAPT {
        super::adapt::ensure_not_adapting(db, ws.id).await?;
    }
    let instruction = req.instruction.trim().to_string();
    max_chars_400("修改指示", &instruction, rv::MAX_INSTRUCTION_CHARS)?;
    let in_block = |c: &Comment| c.anchor.block_id.as_deref().unwrap_or(&c.block_id) == block.id;
    let notes: Vec<Comment> = if req.comment_ids.is_empty() {
        if instruction.is_empty() {
            comments::list(db, ws.id, ws.teacher_id, &latest.content)
                .await?
                .into_iter()
                .filter(|c| in_block(c) && c.share_with_ai && c.status == STATUS_OPEN)
                .collect()
        } else {
            Vec::new()
        }
    } else {
        let mut ids = req.comment_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        let found =
            comments::by_ids(db, ws.id, ws.teacher_id, &req.comment_ids, &latest.content).await?;
        if found.len() != ids.len() {
            return Err(AppError::bad_request("找不到其中一則註記。"));
        }
        if let Some(c) = found.iter().find(|c| !in_block(c)) {
            return Err(AppError::bad_request(format!("註記 {} 不在這一區。", c.id)));
        }
        if found.iter().any(|c| !c.share_with_ai) {
            return Err(AppError::bad_request(
                "有一則註記沒有勾「提供給 AI」，Manna 不會讀它。",
            ));
        }
        if found.iter().any(|c| c.status != STATUS_OPEN) {
            return Err(AppError::bad_request(
                "有一則註記已經處理過了（已依此修改或已略過）。",
            ));
        }
        found
    };
    if instruction.is_empty() && notes.is_empty() {
        return Err(AppError::bad_request(MSG_NOTHING_TO_DO));
    }
    // Attached pictures belong to the prep session the worksheet was made in.
    let image_ids = if req.image_ids.is_empty() {
        Vec::new()
    } else {
        let session: Option<i64> =
            sqlx::query_scalar("SELECT prep_session_id FROM worksheets WHERE id = $1")
                .bind(ws.id)
                .fetch_one(db)
                .await?;
        let Some(session_id) = session else {
            return Err(AppError::bad_request(
                "這份學習單不是在備課對話裡做的，沒有地方可以附上圖片。",
            ));
        };
        crate::request_images::check_ids(db, ws.teacher_id, session_id, &req.image_ids).await?
    };
    expire_stale(state, ws.id).await?;
    // Checked before the block's open proposal is set aside (the insert checks again).
    if rv::any_running(db, ws.id).await? {
        return Err(AppError::Conflict(rv::MSG_ANOTHER_RUNNING.to_string()));
    }
    rv::set_aside_previous(db, ws.id, &block.id, ws.teacher_id).await?;
    let round = rv::rounds(db, ws.id, &block.id).await? + 1;
    let comment_ids: Vec<i64> = notes.iter().map(|c| c.id).collect();
    let proposal = rv::insert_running(
        db,
        NewProposal {
            worksheet_id: ws.id,
            teacher_id: ws.teacher_id,
            block: &block,
            base_version_no: latest.version_no,
            instruction: &instruction,
            comment_ids: &comment_ids,
            whole_block: req.whole_block,
            origin: req.origin,
            round: round as i32,
            queue: state.config.ai_queue_enabled.then_some(rv::ProposalQueue {
                max_queued: state.config.ai_max_queued_per_teacher,
                track: &input.track,
                ai_settings: state.ai.active().settings(),
            }),
        },
    )
    .await?;
    if let Err(e) = crate::request_images::attach_to_proposal(db, &image_ids, proposal.id).await {
        let message = match &e {
            AppError::Conflict(m) | AppError::BadRequest(m) => m.clone(),
            _ => MSG_INTERNAL.to_string(),
        };
        rv::finish(db, proposal.id, Err(message), None).await?;
        return Err(e);
    }
    log_usage(
        db,
        ws.teacher_id,
        events::WORKSHEET_BLOCK_REVISE_STARTED,
        json!({
            "worksheet_id": ws.id, "block_id": block.id, "proposal_id": proposal.id,
            "round": round, "comments": comment_ids.len(), "instruction": !instruction.is_empty(),
            "whole_block": req.whole_block, "images": image_ids.len(), "origin": req.origin,
        }),
    )
    .await?;
    if state.config.ai_queue_enabled {
        // Its job was made with the proposal; the dispatcher runs it ([`run_queued`]).
        state.queue.wake();
    } else {
        let job = Job {
            proposal_id: proposal.id,
            round: round as i32,
            previous_reply: rv::previous_reply(db, ws.id, &block.id, proposal.id).await?,
            scope: Scope::from(&instruction, &notes, req.whole_block),
            instruction,
            notes,
            content: latest.content,
            block,
            input,
        };
        spawn(state, job);
    }
    Ok(proposal)
}

/// Runs the revision the AI queue holds (the `block_revise` job) to its end: what [`spawn`]
/// runs, rebuilt from the proposal row (its instruction, notes and the block as it was sent),
/// the worksheet and the notes as they are now. A proposal that is no longer `running`
/// (cancelled, failed meanwhile) is left alone.
pub async fn run_queued(
    state: &AppState,
    teacher_id: i64,
    proposal_id: i64,
    track: &str,
) -> AppResult<()> {
    let db = &state.db;
    let worksheet_id: Option<i64> =
        sqlx::query_scalar("SELECT worksheet_id FROM worksheet_block_proposals WHERE id = $1")
            .bind(proposal_id)
            .fetch_optional(db)
            .await?;
    let Some(worksheet_id) = worksheet_id else {
        return Ok(());
    };
    let proposal = rv::get(db, worksheet_id, proposal_id).await?;
    if proposal.status != rv::STATUS_RUNNING {
        return Ok(());
    }
    let input = RunInput::load(db, teacher_id, track, worksheet_id).await?;
    let latest = store::latest(db, worksheet_id).await?;
    let notes = if proposal.comment_ids.is_empty() {
        Vec::new()
    } else {
        comments::by_ids(
            db,
            worksheet_id,
            teacher_id,
            &proposal.comment_ids,
            &latest.content,
        )
        .await?
    };
    let job = Job {
        proposal_id,
        round: proposal.round,
        previous_reply: rv::previous_reply(db, worksheet_id, &proposal.block_id, proposal_id)
            .await?,
        scope: Scope::from(&proposal.instruction, &notes, proposal.whole_block),
        instruction: proposal.instruction,
        notes,
        content: latest.content,
        block: proposal.before,
        input,
    };
    state.ai.pinned(run(state, job)).await
}

/// Everything the background call works with.
struct Job {
    proposal_id: i64,
    round: i32,
    previous_reply: Option<String>,
    scope: Scope,
    instruction: String,
    notes: Vec<Comment>,
    content: Content,
    block: Block,
    input: RunInput,
}

fn spawn(state: &AppState, job: Job) {
    let state = state.clone();
    let id = job.proposal_id;
    let pin = state.ai.active();
    tokio::spawn(async move {
        let work = {
            let state = state.clone();
            pin.scope(async move { run(&state, job).await })
        };
        let failed = crate::jobs::run("worksheet_revise", id, work)
            .await
            .err()
            .map(|_| MSG_INTERNAL);
        if let Some(message) = failed {
            if let Err(e) = rv::finish(&state.db, id, Err(message.to_string()), None).await {
                tracing::error!(proposal_id = id, error = %e, "could not close the block revise");
            }
            // A run that broke before it ended itself still hands the adaptation on.
            super::adapt::after_revise(&state, id).await;
        }
    });
}

/// Where a note is, in the words the model reads.
fn place_of(c: &Comment, codes: &HashMap<String, String>) -> String {
    match c.field {
        Field::Block => "整區".to_string(),
        Field::Title => "標題".to_string(),
        Field::Instructions => "作答指示".to_string(),
        Field::Item => c
            .anchor
            .item_id
            .as_deref()
            .and_then(|id| codes.get(id))
            .cloned()
            .unwrap_or_else(|| "整區（原本標的那一題已經不在了）".to_string()),
    }
}

fn options_line(options: &[String]) -> String {
    options
        .iter()
        .map(|o| clip_chars(o.trim(), 150))
        .collect::<Vec<_>>()
        .join(" ｜ ")
}

/// Where the students read a scaffold, as the teacher names it.
fn scaffold_label(s: &crate::worksheet::Scaffold) -> String {
    match s.kind_type {
        ScaffoldType::Procedural => format!("程序鷹架（{}）", s.kind),
        ScaffoldType::Verbal => format!("語言鷹架・{}", s.kind),
        ScaffoldType::Instructional => format!("教學鷹架・{}", s.kind),
    }
}

fn levels_line(levels: &[Level]) -> String {
    levels
        .iter()
        .map(|l| l.label())
        .collect::<Vec<_>>()
        .join("、")
}

/// What the block prints besides its questions, every part with its code, or 「（沒有）」: the
/// scaffolds (S), the word table (W) and the Glossary (G). The model can only talk about, keep,
/// change or remove what is listed here, so the list has to be the whole of it.
fn extras_detail(block: &Block) -> Vec<String> {
    let mut lines = Vec::new();
    if block.scaffolds.is_empty() {
        lines.push("鷹架（程序鷹架、句型框架、引導問題、作答示例等）：（沒有）".to_string());
    } else {
        lines.push("鷹架（學生版這一區印在題目旁的支持）：".to_string());
    }
    for (k, s) in block.scaffolds.iter().enumerate() {
        let heading = s
            .own_heading()
            .map(|h| format!("｜標題：{h}"))
            .unwrap_or_default();
        lines.push(format!(
            "{}｜{}｜印在：{}{}{heading}",
            scaffold_code(k),
            scaffold_label(s),
            levels_line(&s.levels),
            if s.auto { "｜系統自動產生" } else { "" },
        ));
        if s.kind_type == ScaffoldType::Procedural {
            for (n, step) in s.steps.iter().enumerate() {
                lines.push(format!("  步驟 {}：{}", n + 1, step.trim()));
            }
        } else {
            lines.push(format!("  內容：{}", s.content.trim()));
            if let Some(bank) = &s.bank {
                // The entries the sheet prints: part of speech always, the meaning only of the
                // words the teacher ticked.
                lines.push(format!(
                    "  字詞表的字（每個字都印詞性；老師勾選的字才印字義，字義語言：{}）：",
                    if bank.lang == crate::worksheet::VocabLang::Zh {
                        "中文"
                    } else {
                        "英文"
                    }
                ));
                for w in &bank.words {
                    lines.push(format!(
                        "    {}｜詞性：{}｜英文字義：{}｜中文字義：{}｜{}",
                        w.word.trim(),
                        or_none(&w.pos),
                        or_none(&w.definition),
                        or_none(&w.meaning_zh),
                        if w.show_meaning {
                            "印出字義"
                        } else {
                            "不印字義"
                        }
                    ));
                }
            }
        }
    }
    if block.vocabulary.is_empty() {
        lines.push("字詞表（學生版的 Word / Meaning / 級別 表格）：（沒有）".to_string());
    } else {
        lines.push(
            "字詞表（學生版這一區的 Word / Meaning / 級別 表格，每一列一個字）：".to_string(),
        );
    }
    for (k, v) in block.vocabulary.iter().enumerate() {
        let level = if v.task_word {
            "指示用語（解釋由平台決定，不能改）".to_string()
        } else {
            v.level
                .map_or("級別未知".to_string(), |l| format!("第 {l} 級"))
        };
        lines.push(format!(
            "{}｜{}｜{level}｜解釋：{}",
            word_code(k),
            v.word.trim(),
            or_none(&v.definition)
        ));
    }
    if block.glosses.is_empty() {
        lines.push("Glossary（印在這一區最後的字義註解）：（沒有）".to_string());
    } else {
        lines.push("Glossary（印在這一區最後的字義註解）：".to_string());
    }
    for (k, g) in block.glosses.iter().enumerate() {
        lines.push(format!(
            "{}｜{}｜{}｜印在：{}",
            gloss_code(k),
            g.word.trim(),
            g.meaning_zh.trim(),
            levels_line(&g.levels)
        ));
    }
    lines
}

/// The block as the model reads it: title, instructions, its fixed Bloom level or need for the
/// teacher's material, every question with its code and printed number, and then everything else
/// the sheet prints for the block (scaffolds, word table, Glossary), each with its code.
pub(crate) fn block_detail(
    block: &Block,
    printed: &HashMap<String, usize>,
    bloom: Option<Bloom>,
    needs_external: bool,
) -> String {
    let mut lines = vec![
        format!("標題：{}", or_none(&block.title)),
        format!("作答指示：{}", or_none(&block.instructions)),
    ];
    if let Some(b) = bloom {
        lines.push(format!(
            "這一區的 Bloom 層次固定是 {}：每一題（包括新增的）都用這個層次。",
            b.as_str()
        ));
    }
    if needs_external {
        lines.push(
            "這一區需要教師提供素材（影片、錄音、圖片或另一篇文章）：不可以寫出或編造素材、網址或影片名稱，題目只能留空位。".to_string(),
        );
    }
    if block.items.is_empty() {
        lines.push("（這一區還沒有題目）".to_string());
    }
    for (k, item) in block.items.iter().enumerate() {
        let no = printed
            .get(&item.id)
            .map(|n| format!("（學生版第 {n} 題）"))
            .unwrap_or_default();
        lines.push(format!(
            "{}{no}｜{}｜bloom: {}",
            code(k),
            item.format()
                .as_ref()
                .map(AnswerFormat::as_str)
                .unwrap_or("未指定"),
            item.bloom.map_or("未標", |b| b.as_str())
        ));
        lines.push(format!("  題目：{}", item.prompt.trim()));
        if !item.options.is_empty() {
            lines.push(format!("  選項：{}", options_line(&item.options)));
        }
        if !item.answer.trim().is_empty() {
            lines.push(format!("  參考答案：{}", item.answer.trim()));
        }
        if !item.frame.trim().is_empty() {
            lines.push(format!(
                "  句型框架（印在這一題下面）：{}",
                item.frame.trim()
            ));
        }
        if !item.hint.trim().is_empty() {
            lines.push(format!("  提示：{}", item.hint.trim()));
        }
        if let Some(table) = &item.table {
            let cols = table.columns.join("／");
            let row_labels = if table.row_labels.is_empty() {
                String::new()
            } else {
                format!("；列標題 {}", table.row_labels.join("／"))
            };
            lines.push(format!(
                "  表格：欄名 {cols}；{} 列{row_labels}",
                table.rows
            ));
        }
        if item.format() == Some(AnswerFormat::from(FMT_ORGANIZER)) {
            match &item.organizer {
                Some(org) => {
                    let labels: Vec<&str> = org.sections.iter().map(|s| s.label.as_str()).collect();
                    let n_with_answer = org
                        .sections
                        .iter()
                        .flat_map(|s| s.cells.iter())
                        .filter(|c| !c.answer.trim().is_empty())
                        .count();
                    let total = org.sections.iter().flat_map(|s| s.cells.iter()).count();
                    lines.push(format!(
                        "  圖表：{}，格子標題 {}；{n_with_answer} 格有參考答案，共 {total} 格",
                        org.kind.label(),
                        labels.join("／")
                    ));
                }
                None => {
                    lines.push("  圖表：沒有（印成空白方框）".to_string());
                }
            }
        }
    }
    lines.extend(extras_detail(block));
    lines.join("\n")
}

/// The other blocks, read-only: their letter, title and questions.
fn other_blocks(content: &Content, own: &str, labels: &HashMap<String, String>) -> String {
    let lines: Vec<String> = content
        .blocks
        .iter()
        .filter(|b| b.enabled && b.id != own)
        .map(|b| {
            let name = labels
                .get(&b.id)
                .filter(|l| !l.is_empty())
                .map(|l| format!("{l} 區"))
                .unwrap_or_else(|| block_kind_name(b.kind).to_string());
            let prompts: Vec<String> = b
                .items
                .iter()
                .map(|i| clip_chars(i.prompt.trim(), 120))
                .filter(|p| !p.is_empty())
                .collect();
            format!(
                "- {name}「{}」：{}",
                clip_chars(b.title.trim(), 60),
                if prompts.is_empty() {
                    "（沒有題目）".to_string()
                } else {
                    prompts.join("；")
                }
            )
        })
        .collect();
    if lines.is_empty() {
        "（沒有其他區塊）".to_string()
    } else {
        clip_chars(&lines.join("\n"), 4000)
    }
}

fn block_kind_name(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Warmup => "暖身",
        BlockKind::Activity => "活動區塊",
        BlockKind::ExitTicket => "Exit ticket",
    }
}

async fn run(state: &AppState, job: Job) -> AppResult<()> {
    let db = &state.db;
    let Job {
        proposal_id,
        round,
        previous_reply,
        scope,
        instruction,
        notes,
        content,
        block,
        input,
    } = job;
    let ws = &input.worksheet;
    let material = &ws.material;

    // The worksheet's first version as the student sheet prints it: letters and numbers.
    let output = current_output(ws, &content);
    let levels = revision_levels(ws, &content);
    let first = levels.first().copied().unwrap_or(Level::Standard);
    let (labels, printed) = sheet_index(&ws.title, &content, first, Audience::Student);
    let codes: HashMap<String, String> = block
        .items
        .iter()
        .enumerate()
        .map(|(k, i)| (i.id.clone(), code(k)))
        .collect();

    // The template section it came from: its style, and whether it needs the teacher's material.
    let template = super::template::for_block(db, ws, &block).await?;
    let section = template
        .as_ref()
        .map(|(tpl, index)| &tpl.content.sections[*index]);
    let needs_external = section.is_some_and(|s| s.needs_external_material)
        || block.message.as_deref() == Some(MSG_EXTERNAL);
    let style_note = match &template {
        Some((tpl, index)) => {
            let s = &tpl.content.sections[*index];
            let mut parts = vec![format!("指示語言：{}", tpl.content.instruction_language)];
            if !s.instruction_style.trim().is_empty() {
                parts.push(format!("指示語寫法：{}", s.instruction_style.trim()));
            }
            if !s.item_patterns.is_empty() {
                parts.push(format!("題型樣式：{}", s.item_patterns.join("；")));
            }
            if !tpl.content.style_notes.is_empty() {
                parts.push(format!(
                    "整份的設計習慣：{}",
                    tpl.content.style_notes.join("；")
                ));
            }
            format!(
                "\n\n這一區照教師的版型做（{}）。修改後仍要維持這個風格。",
                parts.join("；")
            )
        }
        None => String::new(),
    };
    let block_bloom = if output.by_bloom() {
        super::levels::level_of_block(&input, &block)
    } else {
        None
    };

    let material_notes = match material.source.material_id {
        Some(material_id) => {
            crate::materials::annotations::shared_with_ai(db, ws.teacher_id, material_id).await?
        }
        None => Vec::new(),
    };
    let notes_for_ai = crate::materials::annotations::ai_context_block(&material_notes);
    let block_notes = lines_or(
        notes
            .iter()
            .map(|c| comments::ai_line(c, &place_of(c, &codes)))
            .collect(),
        NONE,
    );
    let round_note = if round > 1 {
        format!(
            "\n\n這是教師第 {round} 次請你改這一區。上一次的改法教師沒有採用{}；請換一種改法。",
            previous_reply
                .as_deref()
                .map(|r| format!("（上一次你說：「{}」）", clip_chars(r, 200)))
                .unwrap_or_default()
        )
    } else {
        String::new()
    };
    let block_name = match labels.get(&block.id).filter(|l| !l.is_empty()) {
        Some(l) => format!("{l} 區「{}」", clip_chars(block.title.trim(), 60)),
        None => format!(
            "{}「{}」",
            block_kind_name(block.kind),
            clip_chars(block.title.trim(), 60)
        ),
    };
    let max = max_items(block.items.len());
    let extras = Extras::of(&block);
    let pictures_on = state.images.enabled();
    let states = crate::worksheet::images::current(db, ws.id).await?;
    let slot_ids = actions::slot_ids(&content, Some(&block.id));
    let attached = crate::request_images::load(state, None, Some(proposal_id)).await?;
    let mut vars: HashMap<&'static str, String> = HashMap::from([
        ("picture_rules", actions::rules(state).await?),
        (
            "pictures_note",
            format!(
                "這一區目前的圖片（redraw、remove 的 slot_id 只能用這裡列出的；沒有就是沒有圖）：\n{}",
                actions::describe_text(&block, &states)
            ),
        ),
        ("attachments_note", attached.note()),
        (
            "instruction",
            if instruction.is_empty() {
                "（沒有；請依下面的註記修改）".to_string()
            } else {
                instruction.clone()
            },
        ),
        ("block_notes", block_notes),
        ("scope", scope.describe(&block)),
        ("round_note", round_note),
        ("block_name", block_name),
        (
            "block_detail",
            block_detail(&block, &printed, block_bloom, needs_external),
        ),
        ("style_note", style_note),
        ("other_blocks", other_blocks(&content, &block.id, &labels)),
        ("objectives_summary", crate::objectives::summary_lines(&content.objectives)),
        ("class_profile", crate::class_start::for_prompt(&input.class_profile)),
        ("teacher_request", or_none(&crate::cefr::for_prompt(&ws.request))),
        ("teacher_notes_for_ai", notes_for_ai.clone()),
        (
            "material_title",
            material.display_title(),
        ),
        ("paragraph_count", material.paragraphs.len().to_string()),
        ("passage_numbered", material.marked()),
        ("answer_format_labels", ANSWER_FORMATS.join("、")),
    ]);
    // 內容目標 and 語言目標 (SIOP G1), and both in one line for `{{teacher_objective}}`.
    vars.extend(ws.settings.teacher_objectives().vars());
    let mut required = vec![
        ("instruction", "教師的修改指示"),
        ("block_notes", "教師在這一區的註記"),
        ("scope", "可以修改的範圍"),
        ("block_detail", "這一區目前的內容"),
        ("class_profile", "班級特性"),
    ];
    if !notes_for_ai.is_empty() {
        required.push(("teacher_notes_for_ai", "參考資料"));
    }
    let targets: Vec<String> = block
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| !scope.open && scope.items.contains(&i.id))
        .map(|(k, _)| code(k))
        .collect();
    let fake_context = json!({
        "task": KEY_BLOCK_REVISE,
        "items": block.items.iter().enumerate().map(|(k, i)| json!({
            "code": code(k), "answer_format": i.format().map(String::from), "prompt": i.prompt,
            "options": i.options, "answer": i.answer,
            "bloom": i.bloom.map(|b| b.as_str()),
        })).collect::<Vec<Value>>(),
        "targets": targets,
        "scaffolds": block.scaffolds.iter().enumerate().map(|(k, s)| json!({
            "code": scaffold_code(k), "kind": s.kind, "procedural": s.kind_type == ScaffoldType::Procedural,
            "content": s.content, "steps": s.steps,
        })).collect::<Vec<Value>>(),
        "words": block.vocabulary.iter().enumerate().map(|(k, v)| json!({
            "code": word_code(k), "word": v.word, "task_word": v.task_word, "meaning": v.definition,
        })).collect::<Vec<Value>>(),
        "glossary": block.glosses.iter().enumerate().map(|(k, g)| json!({
            "code": gloss_code(k), "word": g.word,
        })).collect::<Vec<Value>>(),
        "pictures": actions::describe(&block, &states),
        "block_id": block.id,
        "open": scope.open,
        "round": round,
        "title": block.title,
        "instructions": block.instructions,
    });
    let c = Call {
        key: KEY_BLOCK_REVISE,
        scaffold: SCAFFOLD,
        schema_name: SCHEMA_NAME,
        schema: rv::schema(
            block.items.len(),
            max,
            &block.id,
            &slot_ids,
            if pictures_on { actions::MAX_ACTIONS } else { 0 },
            &extras,
        ),
        vars,
        required,
        redact: vec![
            ("passage_numbered", "學習單教材"),
            ("block_detail", "由教材衍生的內容"),
            ("other_blocks", "由教材衍生的內容"),
        ],
        fake_context,
        max_tokens: max_tokens(max) + extras.tokens(),
        temperature: BASE_TEMPERATURE + 0.1 * (round - 1).clamp(0, 6) as f32,
        snapshot: prep_snapshot(json!({
            "worksheet_id": ws.id, "block_id": block.id, "proposal_id": proposal_id,
            "round": round, "comment_ids": notes.iter().map(|n| n.id).collect::<Vec<_>>(),
            "scope_open": scope.open, "material_source": material.source,
            // Ids, sizes and hashes of the attached pictures; never their bytes.
            "attached_images": attached.record,
        })),
        check_name: None,
        progress: None,
        images: attached.images.clone(),
        links: Links {
            worksheet_id: Some(ws.id),
            proposal_id: Some(proposal_id),
            ..Links::default()
        },
    };

    let passage: String = material
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    // The sheet's objectives (and the two fields, for a worksheet stored before they were
    // copied into it): a question the revision writes must not copy one.
    let objectives = crate::worksheet::checks::objective_lines(
        crate::objectives::ensured(&content.objectives, &ws.settings)
            .iter()
            .map(|o| (o.text.as_str(), o.student_facing_en.as_str())),
    );
    let section_ctx = SectionCtx {
        passage: &passage,
        item_count: max,
        needs_external,
        tables_asked: false,
        english_tables: false,
        objectives: &objectives,
    };
    let taken: HashSet<String> = content
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.id.clone()))
        .collect();
    let prefix = {
        let p = format!("{}-p{proposal_id}", block.id);
        // Room for `n<k>` (and a suffix when taken) within the id limit.
        if p.chars().count() + 6 <= MAX_ID_CHARS {
            p
        } else {
            format!("p{proposal_id}")
        }
    };
    let lexicon = crate::vocabulary::active(state).await?;
    // Frames only where the teacher wanted them (issue #272): a worksheet made without frames gets
    // none from a revision unless the block has some or the teacher asks for them.
    let words: Vec<&str> = std::iter::once(instruction.as_str())
        .chain(notes.iter().map(|c| c.note.as_str()))
        .collect();
    let kinds = crate::worksheet::assemble::selected_kinds(&ws.settings);
    let wanted = crate::worksheet::assemble::frames_wanted(&kinds);
    let frames_ok = frames_ok(wanted, &block, &words);
    let mctx = MergeCtx {
        old: &block,
        scope: &scope,
        section: &section_ctx,
        levels: &levels,
        block_bloom,
        taken: &taken,
        new_prefix: &prefix,
        printed: &printed,
        max_items: max,
        lexicon: lexicon.as_deref(),
        paragraphs: &material.paragraphs,
        frames_ok,
    };
    let name_of = |_: &str| None::<String>;
    let result = call(
        state,
        ws.teacher_id,
        c,
        crate::objectives::required,
        |raw: &RawBlockRevision| {
            let (merged, problems) = merge(raw, &mctx);
            // The picture actions: only this block's pictures, and nothing while pictures are
            // off. A dropped action is no reason for a second call.
            let (pictures, _notes) = actions::check(
                &raw.picture_actions,
                &actions::CheckCtx {
                    content: &content,
                    only_block: Some(&block.id),
                    name_of: &name_of,
                },
                pictures_on,
            );
            let dropped = if pictures_on {
                raw.picture_actions.len().saturating_sub(pictures.len())
            } else {
                0
            };
            let off = !pictures_on && !raw.picture_actions.is_empty();
            Checked {
                output: Some((merged, pictures, dropped, off)),
                problems,
            }
        },
        nothing,
    )
    .await?
    .map_err(CallFailure::into_message);
    let (outcome, interaction_id) = match result {
        Ok(((merged, pictures, dropped, off), id)) => {
            let Merged {
                block: revised,
                reply,
                changed,
                failed,
                false_claim,
            } = merged;
            let mut notes = String::new();
            if dropped > 0 {
                notes.push_str(&format!(
                    "（有 {dropped} 個圖片動作沒有通過檢查，沒有列進建議。）"
                ));
            }
            if actions::off_notice(usize::from(off), pictures_on).is_some() {
                notes.push_str("（這個環境沒有開啟 AI 產圖，圖片的部分沒有處理。）");
            }
            let refused = changed.then(|| refusal(&content, &revised)).flatten();
            if let Some(message) = refused {
                (Err(message.to_string()), Some(id))
            } else if changed || !pictures.is_empty() {
                let reply = if reply.is_empty() {
                    if changed {
                        "已依你的註記修改這一區。".to_string()
                    } else {
                        "建議調整這一區的圖片。".to_string()
                    }
                } else {
                    reply
                };
                (Ok((revised, format!("{reply}{notes}"), pictures)), Some(id))
            } else if false_claim {
                (
                    Err(format!(
                        "Manna 誤以為這一區沒有你要改的部分，所以沒有改動。可以再請 Manna 改一次，或直接按那一部分旁邊的「刪除」。{notes}"
                    )),
                    Some(id),
                )
            } else if !failed.is_empty() {
                (
                    Err(format!(
                        "Manna 的修改（{}）沒有通過學習單的檢查，這一區維持原樣。可以再請 Manna 改一次。{notes}",
                        failed.join("、")
                    )),
                    Some(id),
                )
            } else {
                (
                    Err(if reply.trim().is_empty() {
                        format!("Manna 這次沒有改動這一區。可以把註記寫得更具體，再請 Manna 改一次。{notes}")
                    } else {
                        format!("Manna 沒有改動這一區：{}{notes}", reply.trim())
                    }),
                    Some(id),
                )
            }
        }
        Err(message) => (Err(message), None),
    };
    rv::finish(db, proposal_id, outcome, interaction_id).await?;
    super::adapt::after_revise(state, proposal_id).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::organizer::{OrgCell, OrgSection};
    use crate::worksheet::{
        Gloss, Item, ItemTable, Organizer, OrganizerKind, Origin, Scaffold, Vocab, FMT_TABLE,
    };

    fn block() -> Block {
        Block {
            id: "b1".into(),
            title: "Identify the opening event".into(),
            instructions: "Read and answer.".into(),
            items: vec![Item {
                id: "i1".into(),
                answer_format: Some("簡答題".into()),
                prompt: "What happened first?".into(),
                ..Item::default()
            }],
            scaffolds: vec![
                Scaffold {
                    id: "s1".into(),
                    kind_type: ScaffoldType::Procedural,
                    kind: "清楚的分步指示及完成順序".into(),
                    steps: vec!["Read.".into(), "Underline.".into()],
                    levels: vec![Level::Basic, Level::Standard],
                    auto: true,
                    origin: Origin::Ai,
                    ..Scaffold::default()
                },
                Scaffold {
                    id: "s2".into(),
                    kind_type: ScaffoldType::Verbal,
                    kind: "句型框架".into(),
                    content: "The first event is ___.".into(),
                    levels: vec![Level::Standard],
                    origin: Origin::Ai,
                    ..Scaffold::default()
                },
            ],
            vocabulary: vec![
                Vocab {
                    word: "signal words".into(),
                    definition: "提示詞".into(),
                    task_word: true,
                    ..Vocab::default()
                },
                Vocab {
                    word: "umbrella".into(),
                    level: Some(2),
                    definition: "雨傘".into(),
                    ..Vocab::default()
                },
            ],
            glosses: vec![Gloss {
                word: "abandon".into(),
                meaning_zh: "放棄".into(),
                levels: vec![Level::Standard],
                ..Gloss::default()
            }],
            ..Block::default()
        }
    }

    #[test]
    fn the_model_reads_every_part_of_the_block_with_a_code() {
        let text = block_detail(&block(), &HashMap::new(), None, false);
        assert!(text.contains("Q1｜簡答題"), "{text}");
        assert!(
            text.contains(
                "S1｜程序鷹架（清楚的分步指示及完成順序）｜印在：基礎版、一般版｜系統自動產生"
            ),
            "{text}"
        );
        assert!(text.contains("  步驟 2：Underline."), "{text}");
        assert!(
            text.contains("S2｜語言鷹架・句型框架｜印在：一般版"),
            "{text}"
        );
        assert!(text.contains("  內容：The first event is ___."), "{text}");
        assert!(text.contains("Word / Meaning / 級別 表格"), "{text}");
        assert!(
            text.contains("W1｜signal words｜指示用語（解釋由平台決定，不能改）｜解釋：提示詞"),
            "{text}"
        );
        assert!(text.contains("W2｜umbrella｜第 2 級｜解釋：雨傘"), "{text}");
        assert!(text.contains("G1｜abandon｜放棄｜印在：一般版"), "{text}");
    }

    #[test]
    fn block_detail_shows_hint_table_and_organizer() {
        let item_with_hint = Item {
            id: "i1".into(),
            answer_format: Some("簡答題".into()),
            prompt: "What happened first?".into(),
            hint: "Look at paragraph 1.".into(),
            ..Item::default()
        };
        let text = block_detail(
            &Block {
                id: "b1".into(),
                items: vec![item_with_hint],
                ..Block::default()
            },
            &HashMap::new(),
            None,
            false,
        );
        assert!(text.contains("  提示：Look at paragraph 1."), "{text}");

        let item_with_table = Item {
            id: "i2".into(),
            answer_format: Some(FMT_TABLE.into()),
            prompt: "Compare.".into(),
            table: Some(ItemTable {
                columns: vec!["A".into(), "B".into()],
                rows: 3,
                row_labels: vec!["Claim".into(), "Evidence".into()],
                label_heading: String::new(),
            }),
            ..Item::default()
        };
        let text2 = block_detail(
            &Block {
                id: "b1".into(),
                items: vec![item_with_table],
                ..Block::default()
            },
            &HashMap::new(),
            None,
            false,
        );
        assert!(
            text2.contains("  表格：欄名 A／B；3 列；列標題 Claim／Evidence"),
            "{text2}"
        );

        let item_with_org = Item {
            id: "i3".into(),
            answer_format: Some(FMT_ORGANIZER.into()),
            prompt: "Organize.".into(),
            organizer: Some(Organizer {
                kind: OrganizerKind::TChart,
                sections: vec![OrgSection {
                    label: "X".into(),
                    cells: vec![OrgCell {
                        answer: "Y".into(),
                        ..OrgCell::default()
                    }],
                }],
                ..Organizer::default()
            }),
            ..Item::default()
        };
        let text3 = block_detail(
            &Block {
                id: "b1".into(),
                items: vec![item_with_org],
                ..Block::default()
            },
            &HashMap::new(),
            None,
            false,
        );
        assert!(text3.contains("  圖表："), "{text3}");

        let item_without_org = Item {
            id: "i4".into(),
            answer_format: Some(FMT_ORGANIZER.into()),
            prompt: "Organize without chart.".into(),
            ..Item::default()
        };
        let text4 = block_detail(
            &Block {
                id: "b1".into(),
                items: vec![item_without_org],
                ..Block::default()
            },
            &HashMap::new(),
            None,
            false,
        );
        assert!(text4.contains("  圖表：沒有（印成空白方框）"), "{text4}");
    }

    #[test]
    fn a_block_without_them_says_so_instead_of_saying_nothing() {
        let bare = Block {
            items: block().items,
            ..Block::default()
        };
        let text = block_detail(&bare, &HashMap::new(), None, false);
        assert!(text.contains("鷹架（程序鷹架、句型框架、引導問題、作答示例等）：（沒有）"));
        assert!(text.contains("Word / Meaning / 級別 表格）：（沒有）"));
        assert!(text.contains("Glossary（印在這一區最後的字義註解）：（沒有）"));
    }
}
