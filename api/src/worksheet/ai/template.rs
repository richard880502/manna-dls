//! Generation from a template (gen2 of docs/WORKSHEET_TEMPLATE_PROBE.md): instead of the four
//! steps (tasks, warm-up, scaffolds, exit ticket), every block of the template is one model
//! call, at most [`MAX_PARALLEL`] at a time, all in one background job (step `template`).
//!
//! Each section becomes one block; a per-paragraph section one block per paragraph of the new
//! material, capped at 16 blocks in all ([`plan_blocks`]). A call is checked
//! ([`evaluate_section`]) and retried once with a changed request (higher temperature, the
//! problems listed) when it ran away, could not be read or failed the checks; a block that
//! still fails keeps a `message` and the others are generated anyway. A section that needs the
//! teacher's own material (a video, another text) never gets an invented one: the prompt
//! forbids it, the checks remove any web address, and the block says so in its `message`.

use std::collections::HashMap;
use std::sync::Mutex;

use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde_json::json;

use super::{
    close, drive, empty_message, mark_outcome, open_progress, pictures_step, replace_block,
    run_step, Close, JobStep, Run, RunInput, Start, StepCall, StepInfo, StepResult,
};
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::unit_core;
use crate::worksheet::assemble::{self, scaffold_levels};
use crate::worksheet::checks::{
    evaluate_template_section, CleanSupport, Eval, SectionCtx, SupportsCtx, TemplateSection,
};
use crate::worksheet::images::{self, asked, ImageSlot, WithSlots, MAX_SLOTS_PER_BLOCK};
use crate::worksheet::schemas::RawSectionOut;
use crate::worksheet::store::Worksheet;
use crate::worksheet::template::store::{self as tpl_store, STATUS_READY};
use crate::worksheet::template::{
    plan_blocks, scaffold_type_of, section_out_schema, title_for, WsTemplate, WsTemplateSection,
    MSG_EXTERNAL, SECTION_SCHEMA_NAME,
};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    resolve, Block, BlockKind, Item, Level, Material, Origin, PictureAsk, Scaffold, ScaffoldType,
    SuppliedMaterial, KIND_GUIDING,
};
use crate::AppState;

pub const KEY_SECTION: &str = "worksheet_template_section";

const SECTION: StepInfo = StepInfo {
    key: KEY_SECTION,
    scaffold: "SC-WS-TPL-GEN",
    schema_name: SECTION_SCHEMA_NAME,
    phase: "正在依版型產生區塊",
    repair_phase: "有區塊沒有通過檢查，正在重試",
    progress: JobStep::Template.as_str(),
    // The blocks are written side by side: the step counts them instead.
    retry_note: false,
};

pub const L_TEMPLATE: &str = "照版型寫各區塊";
pub const L_TEMPLATE_AGAIN: &str = "照版型重寫這一區";

/// Output budget of one block (probe gen2: 2500).
pub const SECTION_MAX_TOKENS: u32 = 2500;
/// Section calls running at once.
pub const MAX_PARALLEL: usize = 3;

/// The template (one version of it) a worksheet is generated from.
pub struct TemplateUse {
    pub id: i64,
    pub title: String,
    pub version_no: i32,
    pub content: WsTemplate,
    /// Pictures OCR found on the teacher's sample (0 when it was not scanned): a hint for the
    /// picture slots until templates record where the sample has pictures.
    pub sample_pictures: i64,
}

/// For a whole generation: the latest version of the worksheet's template, if it has one.
pub(super) async fn for_generation(
    db: &sqlx::PgPool,
    ws: &Worksheet,
) -> AppResult<Option<TemplateUse>> {
    let Some(id) = ws.template_id else {
        return Ok(None);
    };
    let Some(row) = tpl_store::find(db, id, ws.teacher_id).await? else {
        return Ok(None);
    };
    if row.status != STATUS_READY {
        return Err(AppError::Conflict(
            "這份學習單用的版型還沒有準備好；請等它讀取完成，或改成不使用版型。".to_string(),
        ));
    }
    let sample_pictures = images::sample_pictures(db, row.source_material_id).await?;
    Ok(tpl_store::latest_version(db, id)
        .await?
        .map(|(version_no, content)| TemplateUse {
            id,
            title: row.title,
            version_no,
            // A template read before supports gets the boxes its patterns hold.
            content: content.for_generation(),
            sample_pictures,
        }))
}

/// For regenerating one block: the template version the worksheet was generated from and the
/// section the block came from. `None` (the regular steps are used) for a block that did not
/// come from a template section.
pub(super) async fn for_block(
    db: &sqlx::PgPool,
    ws: &Worksheet,
    block: &Block,
) -> AppResult<Option<(TemplateUse, usize)>> {
    let (Some(id), Some(section_id)) = (ws.template_id, block.template_section_id.as_deref())
    else {
        return Ok(None);
    };
    let Some(row) = tpl_store::find(db, id, ws.teacher_id).await? else {
        return Ok(None);
    };
    let pinned = match ws.template_version_no {
        Some(no) => tpl_store::version(db, id, no).await?.map(|c| (no, c)),
        None => None,
    };
    let Some((version_no, content)) = (match pinned {
        Some(v) => Some(v),
        None => tpl_store::latest_version(db, id).await?,
    }) else {
        return Ok(None);
    };
    let content = content.for_generation();
    let Some(index) = content.sections.iter().position(|s| s.id == section_id) else {
        return Ok(None);
    };
    let sample_pictures = images::sample_pictures(db, row.source_material_id).await?;
    Ok(Some((
        TemplateUse {
            id,
            title: row.title,
            version_no,
            content,
            sample_pictures,
        },
        index,
    )))
}

// ---------------------------------------------------------------- the teacher's own material

/// The teacher's material for one block, read when the run starts.
pub(super) struct Supplied {
    pub material_id: i64,
    pub title: String,
    /// The material's paragraphs, in order (non-empty).
    pub paragraphs: Vec<String>,
}
/// How much of a supplied material one section call carries (characters).
pub(super) const MAX_SUPPLIED_CHARS: usize = 12_000;

/// The material `material_id` as the teacher's own material for a block: readable by her, not
/// being read by OCR, with text (`materials::store::usable_text`, whose errors are returned).
pub(super) async fn supplied(
    db: &sqlx::PgPool,
    teacher_id: i64,
    material_id: i64,
) -> AppResult<Supplied> {
    let row = crate::materials::store::usable_text(db, material_id, teacher_id).await?;
    let paragraphs: Vec<String> = row
        .paragraphs
        .0
        .iter()
        .map(|p| p.text.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if paragraphs.is_empty() {
        return Err(AppError::bad_request("這份素材沒有可以用的文字。"));
    }
    let title = row.title.trim();
    let title = if title.is_empty() {
        "未命名教材".to_string()
    } else {
        title.to_string()
    };
    Ok(Supplied {
        material_id: row.id,
        title,
        paragraphs,
    })
}

/// The material a block already has (`block.supplied_material`), read again for a regeneration;
/// `None` when the block has none or the material can no longer be used for her (it is gone, she
/// cannot read it, or it has no text): the block then waits for material again. Every other error
/// is returned, so a temporary failure does not silently drop the material.
pub(super) async fn supplied_of(
    db: &sqlx::PgPool,
    teacher_id: i64,
    block: &Block,
) -> AppResult<Option<Supplied>> {
    let Some(m) = block.supplied_material.as_ref() else {
        return Ok(None);
    };
    match supplied(db, teacher_id, m.material_id).await {
        Ok(s) => Ok(Some(s)),
        Err(AppError::BadRequest(_) | AppError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The `supplied_material` variable: `《{title}》` on the first line, then the paragraphs numbered
/// the way [`Material::marked`] numbers the article's, cut to [`MAX_SUPPLIED_CHARS`] characters
/// (on a character boundary); when it was cut, a last line says so.
fn supplied_text(s: &Supplied) -> String {
    let body = s
        .paragraphs
        .iter()
        .enumerate()
        .map(|(i, p)| format!("[第 {} 段] {}", i + 1, p))
        .collect::<Vec<_>>()
        .join("\n\n");
    let text = format!("《{}》\n\n{}", s.title, body);
    if text.chars().count() <= MAX_SUPPLIED_CHARS {
        return text;
    }
    let cut: String = text.chars().take(MAX_SUPPLIED_CHARS).collect();
    format!("{cut}\n（素材較長，只附上前面的部分。）")
}

// ---------------------------------------------------------------- one block: one call

struct SectionRequest<'a> {
    template: &'a WsTemplate,
    section: &'a WsTemplateSection,
    paragraph: Option<usize>,
    /// A per-paragraph section done once over the whole text.
    collapsed: bool,
    block_no: usize,
    block_total: usize,
    finished_titles: &'a [String],
    sample_pictures: i64,
    /// The teacher's own material this block is written from, when it has one.
    supplied: Option<&'a Supplied>,
    /// The picture the teacher asked this block for.
    ask: Option<&'a PictureAsk>,
}

/// A checked block and the picture slots the model wrote for it (cleaned, without ids).
type SectionOut = (TemplateSection, Vec<ImageSlot>);

async fn section_call(
    run: &Run,
    job_id: i64,
    r: SectionRequest<'_>,
) -> AppResult<StepResult<SectionOut>> {
    let material = &run.input.worksheet.material;
    let mut target = serde_json::to_value(r.section).map_err(anyhow::Error::from)?;
    if let Some(map) = target.as_object_mut() {
        map.remove("id");
        map.remove("per_paragraph");
        if r.supplied.is_some() {
            map.insert("needs_external_material".to_string(), json!(false));
        }
    }
    let head = json!({
        "worksheet_kind": r.template.worksheet_kind,
        "instruction_language": r.template.instruction_language,
        "style_notes": r.template.style_notes,
    });
    // With the teacher's own material the questions are about it, not about a paragraph of the
    // article, so the per-paragraph note stays empty.
    let paragraph_note = if r.supplied.is_some() {
        String::new()
    } else {
        match (r.paragraph, r.collapsed) {
            (Some(p), _) => format!("\n\n這個區塊只針對新教材第 {p} 段。"),
            (None, true) => {
                "\n\n這個區塊在版型裡是逐段重複的；這次對全文只做一次，題目可以涵蓋各段。"
                    .to_string()
            }
            (None, false) => String::new(),
        }
    };
    let mut vars: HashMap<&'static str, String> = HashMap::from([
        ("template_head", head.to_string()),
        ("target_section", target.to_string()),
        ("block_no", r.block_no.to_string()),
        ("block_total", r.block_total.to_string()),
        ("paragraph_note", paragraph_note),
        (
            "done_titles",
            if r.finished_titles.is_empty() {
                "（無）".to_string()
            } else {
                r.finished_titles.join("、")
            },
        ),
        ("material_title", material.display_title()),
        ("paragraph_count", material.paragraphs.len().to_string()),
        ("passage_numbered", material.marked()),
        ("class_profile", run.class_profile_var()),
        ("teacher_notes_for_ai", run.notes_for_ai(true)),
        (unit_core::VAR, run.core_text()),
    ]);
    if let Some(s) = r.supplied {
        vars.insert("supplied_material", supplied_text(s));
    }
    // Pictures on: the model decides per block whether it needs one. Templates do not record
    // where the sample had pictures yet (a later phase); the number OCR counted on a scanned
    // sample is the hint for now. A section that needs the teacher's own material covers the
    // pictures she supplies herself.
    let slots = !run.slot_rules.is_empty();
    if slots {
        let mut rules = images::rules_with_sample_hint(&run.slot_rules, r.sample_pictures);
        if let Some(ask) = r.ask {
            let one = std::slice::from_ref(ask);
            rules = asked::block_rules(&rules, one, ask.place, "").unwrap_or(rules);
        }
        vars.insert("image_slot_rules", rules);
    }
    let objectives = run.objective_texts();
    let (fake_paragraph, fake_paragraphs) = match r.supplied {
        Some(s) => (json!(null), json!(s.paragraphs)),
        None => (json!(r.paragraph), json!(run.paragraphs)),
    };
    let fake_context = json!({
        "task": KEY_SECTION,
        "image_slots": if slots { MAX_SLOTS_PER_BLOCK } else { 0 },
        "section": target,
        "item_count": r.section.item_count,
        "paragraph": fake_paragraph,
        "paragraphs": fake_paragraphs,
        "instruction_language": r.template.instruction_language,
        "run_no": run.run_no,
        // For the fake provider's copied-objective outputs only.
        "objectives": objectives,
    });
    let passage = match r.supplied {
        Some(s) => s.paragraphs.join("\n"),
        None => run.passage.clone(),
    };
    // 圖像組織 is in the section's formats (or it names none, so any format may come).
    let organizers = r.section.answer_formats.is_empty()
        || r.section
            .answer_formats
            .iter()
            .any(|f| f == crate::worksheet::FMT_ORGANIZER);
    let tables = r.section.answer_formats.is_empty()
        || r.section
            .answer_formats
            .iter()
            .any(|f| f == crate::worksheet::FMT_TABLE);
    let ctx = SectionCtx {
        passage: &passage,
        item_count: r.section.item_count.clamp(1, 12) as usize,
        needs_external: r.supplied.is_none() && r.section.needs_external_material,
        tables_asked: tables,
        english_tables: false,
        objectives: &objectives,
    };
    let mut schema = section_out_schema(ctx.item_count, (organizers, tables), &r.section.supports);
    let legacy = legacy_kind(r.section);
    let supports = SupportsCtx {
        supports: &r.section.supports,
        legacy: (legacy.0, legacy.1.as_str()),
    };
    if slots {
        // Last: the block first, then the pictures it needs.
        images::add_slots_property(&mut schema, None, MAX_SLOTS_PER_BLOCK);
    }
    run_step(
        run,
        &SECTION,
        job_id,
        StepCall {
            vars,
            schema,
            fake_context,
            supplied_material_id: r.supplied.map(|s| s.material_id),
            max_tokens: SECTION_MAX_TOKENS,
        },
        |raw: &WithSlots<RawSectionOut>| {
            let e = evaluate_template_section(&raw.inner, &ctx, &supports);
            // Slots are cleaned, never a reason for a repair call.
            let (slots, _) = images::clean_slots(&raw.image_slots, MAX_SLOTS_PER_BLOCK);
            Eval {
                output: e.output.map(|o| (o, slots)),
                results: e.results,
                problems: e.problems,
                repairs: e.repairs,
            }
        },
    )
    .await
}

// ---------------------------------------------------------------- blocks from outputs

/// The kind of the one scaffold a block gets from a section without support boxes (a template
/// read before supports): the section's first scaffold kind (引導問題 when it names none).
fn legacy_kind(section: &WsTemplateSection) -> (ScaffoldType, String) {
    section
        .scaffolds
        .iter()
        .find_map(|k| scaffold_type_of(k).map(|t| (t, k.clone())))
        .unwrap_or((ScaffoldType::Verbal, KIND_GUIDING.to_string()))
}

/// The block's support boxes as scaffolds, in print order, each under its heading (the sample's;
/// none for a template read before supports, which prints the kind's own heading). Procedural
/// boxes keep their lines as steps; the others as lines of text.
fn template_scaffolds(
    block_id: &str,
    supports: &[CleanSupport],
    levels: &[Level],
) -> Vec<Scaffold> {
    supports
        .iter()
        .filter(|s| !s.lines.is_empty())
        .enumerate()
        .map(|(i, s)| {
            let (content, steps) = if s.kind_type == ScaffoldType::Procedural {
                (String::new(), s.lines.iter().take(12).cloned().collect())
            } else {
                (s.lines.join("\n"), Vec::new())
            };
            let shown = scaffold_levels(s.kind_type, &s.kind, levels, &[s.kind.as_str()])
                .unwrap_or_else(|| levels.to_vec());
            Scaffold {
                steps,
                heading: s.heading.clone(),
                ..Scaffold::support(
                    format!("{block_id}-s{}", i + 1),
                    s.kind_type,
                    &s.kind,
                    content,
                    shown,
                )
            }
        })
        .collect()
}

fn paragraph_ids(material: &Material, paragraph: Option<usize>) -> Vec<String> {
    paragraph
        .and_then(|p| material.id_of(p as i64))
        .map(|id| vec![id.to_string()])
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn section_block(
    id: &str,
    section: &WsTemplateSection,
    paragraph: Option<usize>,
    (out, slots): &SectionOut,
    material: &Material,
    levels: &[Level],
    language: &str,
    supplied: Option<&Supplied>,
) -> Block {
    let supports = &out.supports;
    let out = &out.section;
    let title = if out.title.trim().is_empty() {
        &section.title_pattern
    } else {
        &out.title
    };
    let items = out
        .items
        .iter()
        .enumerate()
        .map(|(k, it)| Item {
            id: format!("{id}-i{}", k + 1),
            answer_format: Some(AnswerFormat::from(it.answer_format.as_str())),
            prompt: it.prompt.clone(),
            options: it.options.clone(),
            answer: it.answer.clone(),
            evidence: it.evidence.clone().unwrap_or_default(),
            purpose: None,
            levels: levels.to_vec(),
            origin: Origin::Ai,
            bloom: it.bloom,
            organizer: it.organizer.clone(),
            table: it.table.as_ref().map(|t| t.to_item_table()),
            ..Item::default()
        })
        .collect();
    Block {
        id: id.to_string(),
        kind: section.block_kind,
        title: title_for(title, paragraph, language),
        instructions: out.instructions.clone(),
        paragraph_ids: paragraph_ids(material, paragraph),
        student_tasks: section.student_tasks.clone(),
        items,
        scaffolds: template_scaffolds(id, supports, levels),
        teacher_notes: section.purpose.clone(),
        origin: Origin::Ai,
        message: match supplied {
            Some(_) => None,
            None => section
                .needs_external_material
                .then(|| MSG_EXTERNAL.to_string()),
        },
        template_section_id: Some(section.id.clone()),
        supplied_material: supplied.map(|s| SuppliedMaterial {
            material_id: s.material_id,
            title: s.title.clone(),
        }),
        image_slots: images::with_ids(slots.clone(), id),
        ..Block::default()
    }
}

/// A block whose call did not deliver: it says why and can be written by hand or regenerated.
/// A block that needs the teacher's material gets an empty item to fill in instead.
fn failed_block(
    id: &str,
    section: &WsTemplateSection,
    paragraph: Option<usize>,
    reason: &str,
    material: &Material,
    levels: &[Level],
    language: &str,
) -> Block {
    let external = section.needs_external_material;
    Block {
        id: id.to_string(),
        kind: section.block_kind,
        title: title_for(&section.title_pattern, paragraph, language),
        paragraph_ids: paragraph_ids(material, paragraph),
        student_tasks: section.student_tasks.clone(),
        items: if external {
            vec![Item {
                id: format!("{id}-i1"),
                answer_format: Some(
                    section
                        .answer_formats
                        .first()
                        .map(|format| AnswerFormat::from(format.as_str()))
                        .unwrap_or(AnswerFormat::Short),
                ),
                prompt: "（放上你提供的素材後，在這裡寫題目。）".to_string(),
                levels: levels.to_vec(),
                origin: Origin::Teacher,
                ..Item::default()
            }]
        } else {
            Vec::new()
        },
        teacher_notes: section.purpose.clone(),
        origin: Origin::Teacher,
        message: Some(if external {
            MSG_EXTERNAL.to_string()
        } else {
            empty_message("這一區", reason)
        }),
        template_section_id: Some(section.id.clone()),
        ..Block::default()
    }
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the template generation of run `run_no`.
pub(super) async fn begin_generation(
    state: &AppState,
    input: RunInput,
    tpl: TemplateUse,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Template];
    let steps = [
        Some(Step::new(JobStep::Template.as_str(), L_TEMPLATE)),
        pictures_step(state, !input.worksheet.settings.pictures.is_empty()),
    ];
    let tracker = open_progress(state, worksheet_id, run_no, steps.into_iter().flatten()).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let mut run = Run::new(&state2, input, run_no, Some(job_id), progress).await?;
        super::class_design::design(&mut run, job_id).await?;
        generate(&run, job_id, &tpl).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

type BlockOutcome = Result<i64, (&'static str, String)>;

#[allow(clippy::too_many_arguments)]
async fn make_block(
    run: &Run,
    job_id: i64,
    tpl: &TemplateUse,
    target: crate::worksheet::template::Target,
    j: usize,
    total: usize,
    levels: &[Level],
    done: &Mutex<Vec<(usize, String)>>,
    ask: Option<&PictureAsk>,
) -> AppResult<(Block, BlockOutcome)> {
    let section = &tpl.content.sections[target.section];
    let material = &run.input.worksheet.material;
    let language = &tpl.content.instruction_language;
    let id = format!("r{}b{}", run.run_no, j + 1);
    let finished: Vec<String> = {
        let mut list = done.lock().map(|d| d.clone()).unwrap_or_default();
        list.sort();
        list.into_iter().map(|(_, t)| t).collect()
    };
    let result = section_call(
        run,
        job_id,
        SectionRequest {
            template: &tpl.content,
            section,
            paragraph: target.paragraph,
            collapsed: target.collapsed,
            block_no: j + 1,
            block_total: total,
            finished_titles: &finished,
            sample_pictures: tpl.sample_pictures,
            supplied: None,
            ask,
        },
    )
    .await?;
    run.progress.bump(JobStep::Template.as_str()).await;
    Ok(match result {
        StepResult::Shown {
            interaction_id,
            output,
        } => {
            let block = section_block(
                &id,
                section,
                target.paragraph,
                &output,
                material,
                levels,
                language,
                None,
            );
            if let Ok(mut d) = done.lock() {
                d.push((j, block.title.clone()));
            }
            (block, Ok(interaction_id))
        }
        StepResult::Failed {
            outcome, reason, ..
        } => (
            failed_block(
                &id,
                section,
                target.paragraph,
                &reason,
                material,
                levels,
                language,
            ),
            Err((outcome, reason)),
        ),
    })
}

async fn generate(run: &Run, job_id: i64, tpl: &TemplateUse) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let material = &ws.material;
    // The worksheet records the version it was generated from (single-block regeneration
    // uses the same one).
    sqlx::query("UPDATE worksheets SET template_version_no = $2 WHERE id = $1")
        .bind(ws.id)
        .bind(tpl.version_no)
        .execute(db)
        .await?;
    let mut chosen = resolve(&ws.settings, material, !run.objectives.is_empty());
    chosen.reasons.insert(0, format!("依版型：{}", tpl.title));
    let (targets, notices) = plan_blocks(&tpl.content, material.paragraphs.len());
    let levels = chosen.settings.levels.clone();
    let total = targets.len();
    let budget: usize = targets
        .iter()
        .map(|t| tpl.content.sections[t.section].item_count.max(0) as usize)
        .sum();
    chosen.item_budget = budget;
    run.progress
        .count(JobStep::Template.as_str(), 0, total)
        .await;
    let done: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
    let levels = &levels;
    let done = &done;
    // What the teacher asked for goes to the sections of that place; the one picture of the
    // task blocks to the first of them.
    let kinds: Vec<BlockKind> = targets
        .iter()
        .map(|t| tpl.content.sections[t.section].block_kind)
        .collect();
    let first_task = kinds.iter().position(|k| *k == BlockKind::Activity);
    let pictures = &ws.settings.pictures;
    let made: Vec<(Block, BlockOutcome)> = stream::iter(targets.into_iter().enumerate())
        .map(move |(j, target)| {
            let ask = asked::ask_for(pictures, asked::place_of(kinds[j]))
                .filter(|_| kinds[j] != BlockKind::Activity || first_task == Some(j));
            make_block(run, job_id, tpl, target, j, total, levels, done, ask)
        })
        .buffered(MAX_PARALLEL)
        .try_collect()
        .await?;

    let failures: Vec<&(&'static str, String)> =
        made.iter().filter_map(|(_, r)| r.as_ref().err()).collect();
    let (outcome, message) = match failures.first() {
        None => ("shown", None),
        Some((first, _)) if failures.len() == total => (
            *first,
            Some("所有區塊都沒有產生成功；你可以按「產生」再試一次，或自己寫。".to_string()),
        ),
        Some(_) => (
            "shown",
            Some(format!(
                "{} 個區塊沒有產生成功；可以在那一區按「重新產生」，或自己寫。",
                failures.len()
            )),
        ),
    };
    let context = run.context(&[
        ("版型", format!("{}（第 {} 版）", tpl.title, tpl.version_no)),
        ("要產生的區塊", format!("{total} 個")),
    ]);
    match (failures.len() == total, &message) {
        (true, Some(m)) => run.progress.fail(JobStep::Template.as_str(), m).await,
        _ => run.progress.done(JobStep::Template.as_str()).await,
    }
    mark_outcome(
        db,
        job_id,
        Close::Held,
        outcome,
        message.as_deref(),
        None,
        &context,
    )
    .await?;
    let failed = failures.len();
    let mut blocks: Vec<Block> = made.into_iter().map(|(b, _)| b).collect();
    // One name per idea on the whole sheet (the blocks were written side by side): the
    // template's, then the material's.
    let template_text = serde_json::to_string(&tpl.content).unwrap_or_default();
    assemble::unify_terms(&mut blocks, &[&template_text, &run.passage], true);

    let content = super::content_from_latest(run, blocks, chosen, levels.clone(), notices).await?;
    super::save_generated(
        run,
        content,
        true,
        true,
        json!({
            "template_id": tpl.id, "template_version_no": tpl.version_no,
            "failed_blocks": failed,
        }),
    )
    .await
}

// ---------------------------------------------------------------- one block again

/// The progress and the work of regenerating one template block of run `run_no`.
#[allow(clippy::too_many_arguments)]
pub(super) async fn begin_block(
    state: &AppState,
    input: RunInput,
    old: Block,
    tpl: TemplateUse,
    section: usize,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Template];
    let settings = input.content.generation_settings(&input.worksheet.settings);
    let asked = asked::ask_for(&settings.pictures, asked::place_of(old.kind)).is_some();
    let steps = [
        Some(Step::new(JobStep::Template.as_str(), L_TEMPLATE_AGAIN)),
        pictures_step(state, asked),
    ];
    let tracker = open_progress(state, worksheet_id, run_no, steps.into_iter().flatten()).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let run = Run::new(&state2, input, run_no, Some(job_id), progress).await?;
        regenerate(&run, job_id, old, &tpl, section).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

async fn regenerate(
    run: &Run,
    job_id: i64,
    old: Block,
    tpl: &TemplateUse,
    index: usize,
) -> AppResult<()> {
    // The material the block already has, read from the block itself.
    let supplied = supplied_of(run.db(), run.input.worksheet.teacher_id, &old).await?;
    let section = &tpl.content.sections[index];
    let material = &run.input.worksheet.material;
    let content = &run.input.content;
    let paragraph = if section.per_paragraph {
        old.paragraph_ids.first().and_then(|id| material.no_of(id))
    } else {
        None
    };
    let levels: Vec<Level> = if !content.levels.is_empty() {
        content.levels.clone()
    } else if let Some(c) = content
        .chosen
        .as_ref()
        .filter(|c| !c.settings.levels.is_empty())
    {
        c.settings.levels.clone()
    } else {
        vec![Level::Standard]
    };
    let block_no = content
        .blocks
        .iter()
        .position(|b| b.id == old.id)
        .map_or(1, |p| p + 1);
    // The other blocks that have content, so the new one does not repeat them.
    let finished: Vec<String> = content
        .blocks
        .iter()
        .filter(|b| b.id != old.id && !b.items.is_empty())
        .map(|b| b.title.clone())
        .collect();
    // The one picture of the task blocks is not asked of this one when another has it.
    let another_has = old.kind == BlockKind::Activity
        && content.blocks.iter().any(|b| {
            b.id != old.id
                && b.enabled
                && b.kind == BlockKind::Activity
                && !b.image_slots.is_empty()
        });
    let ask = asked::ask_for(
        &content
            .generation_settings(&run.input.worksheet.settings)
            .pictures,
        asked::place_of(old.kind),
    )
    .filter(|_| !another_has);
    let result = section_call(
        run,
        job_id,
        SectionRequest {
            template: &tpl.content,
            section,
            paragraph,
            collapsed: section.per_paragraph && paragraph.is_none(),
            block_no,
            block_total: content.blocks.len().max(block_no),
            finished_titles: &finished,
            sample_pictures: tpl.sample_pictures,
            supplied: supplied.as_ref(),
            ask,
        },
    )
    .await?;
    let context = run.context(&[("版型", format!("{}（第 {} 版）", tpl.title, tpl.version_no))]);
    let Ok((out, interaction_id)) =
        close(run, job_id, JobStep::Template.as_str(), result, &context).await?
    else {
        return Ok(());
    };
    let block = section_block(
        &old.id,
        section,
        paragraph,
        &out,
        material,
        &levels,
        &tpl.content.instruction_language,
        supplied.as_ref(),
    );
    // The name the rest of the sheet uses for an idea.
    let others: Vec<Block> = content
        .blocks
        .iter()
        .filter(|b| b.id != old.id)
        .cloned()
        .collect();
    let mut one = [block];
    assemble::unify_terms(&mut one, &[&assemble::blocks_text(&others)], false);
    let [block] = one;
    let asked_slots = !run.slot_rules.is_empty();
    replace_block(run, &old, block, asked_slots, interaction_id, Vec::new()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_supplied_variable_numbers_paragraphs_and_marks_a_cut() {
        let s = Supplied {
            material_id: 7,
            title: "我的教材".to_string(),
            paragraphs: vec!["第一段。".to_string(), "第二段。".to_string()],
        };
        let text = supplied_text(&s);
        assert!(text.starts_with("《我的教材》"));
        assert!(text.contains("[第 1 段] 第一段。"));
        assert!(text.contains("[第 2 段] 第二段。"));
        assert!(!text.contains("素材較長"));

        let long = Supplied {
            material_id: 8,
            title: "長".to_string(),
            paragraphs: vec!["字".repeat(MAX_SUPPLIED_CHARS)],
        };
        let cut = supplied_text(&long);
        let note = "（素材較長，只附上前面的部分。）";
        assert!(cut.ends_with(note));
        let head = cut.strip_suffix(note).unwrap();
        let body = head.strip_suffix('\n').unwrap();
        assert_eq!(body.chars().count(), MAX_SUPPLIED_CHARS);
    }
}
