//! Applying the teacher's choices as one new worksheet version.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::decisions::{self, NewDecision};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::text::{clip_chars, collapse_ws};
use crate::vocabulary::Lexicon;
use crate::worksheet::checks::real_quotes::{rewrites_an_exam, MSG_MISQUOTE};
use crate::worksheet::store::{self, Worksheet};
use crate::worksheet::vocab::{
    self, OverLevelWord, VocabCheck, ACTION_GLOSS, ACTION_LEAVE, ACTION_REPLACE,
};
use crate::worksheet::{Block, Content, Gloss, Level, Origin};
use crate::AppState;

use super::{
    add_gloss, check_rewrite, collect_places, field_mut, over_level_word, prune_glosses, FieldKey,
    GlossScope, KEY_GLOSS, KEY_REPLACE, MAX_PLACES, MSG_RUNNING, MSG_STALE,
};

// ---------------------------------------------------------------- apply

#[derive(Debug, Clone, Deserialize)]
pub struct GlossInput {
    #[serde(default)]
    pub pos: String,
    #[serde(default)]
    pub meaning_zh: String,
    #[serde(default)]
    pub definition_en: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WordChoice {
    pub base: String,
    /// `gloss` | `replace` | `leave`
    pub action: String,
    pub gloss: Option<GlossInput>,
    /// The suggestion call this word's suggestion came from, if any.
    pub interaction_id: Option<i64>,
    /// 換字: how many rewritten sentences of this word the teacher was shown (for the record:
    /// all applied → adopt, some unticked → revise).
    pub offered: Option<usize>,
}

/// One sentence as the teacher was shown it (before → after) and kept ticked.
#[derive(Debug, Clone, Deserialize)]
pub struct RewriteInput {
    pub field: FieldKey,
    pub start: usize,
    pub end: usize,
    pub original: String,
    pub rewritten: String,
    pub bases: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyRequest {
    /// The worksheet version the check is about (`check.version_no`).
    pub base_version_no: i32,
    #[serde(default)]
    pub gloss_scope: GlossScope,
    pub words: Vec<WordChoice>,
    /// 換字: the sentences to write, exactly as shown.
    #[serde(default)]
    pub rewrites: Vec<RewriteInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplacedWord {
    pub base: String,
    /// Sentences rewritten.
    pub sentences: usize,
    /// Places 換字 could have changed that still have it (unticked, or no rewrite).
    pub left: usize,
}

#[derive(Debug, Serialize)]
pub struct Applied {
    /// The new worksheet version; `null` when nothing in the worksheet changed (only 不處理).
    pub version_no: Option<i32>,
    pub glossed: Vec<String>,
    pub replaced: Vec<ReplacedWord>,
    pub left: Vec<String>,
    /// Ticked sentences not written because they would change a past exam's words, each with
    /// why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_applied: Vec<String>,
    /// The version analysed again.
    pub check: VocabCheck,
}

/// One sentence to write: `start..end` of a text becomes the rewrite.
pub(super) type Edit = (usize, usize, String);

pub(super) struct Decision {
    interaction_id: i64,
    item_index: i32,
    decision: decisions::Decision,
    revised_content: Option<String>,
    note: String,
}

/// The suggestion call `id` of this teacher: its module and output.
pub(super) async fn interactions(
    state: &AppState,
    teacher_id: i64,
    ids: &[i64],
) -> AppResult<HashMap<i64, (String, Value)>> {
    let rows: Vec<(i64, String, Option<Value>)> = sqlx::query_as(
        "SELECT id, module, output FROM ai_interactions
          WHERE id = ANY($1) AND teacher_id = $2 AND module IN ($3, $4)",
    )
    .bind(ids)
    .bind(teacher_id)
    .bind(KEY_GLOSS)
    .bind(KEY_REPLACE)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, m, o)| (id, (m, o.unwrap_or(Value::Null))))
        .collect())
}

/// What the teacher did with a word a call suggested something for (`teacher_decisions`):
/// taken as it was → adopt; changed (a meaning edited, some sentences unticked) → revise;
/// another action → reject.
pub(super) fn decision_for(
    choice: &WordChoice,
    module: &str,
    output: &Value,
    id: i64,
    final_text: &str,
    applied: usize,
) -> Decision {
    let list = if module == KEY_GLOSS {
        &output["glosses"]
    } else {
        &output["words"]
    };
    let (index, entry) = list
        .as_array()
        .and_then(|a| {
            a.iter().enumerate().find(|(_, e)| {
                e["word"].as_str().map(str::to_lowercase).as_deref() == Some(&choice.base)
            })
        })
        .map(|(i, e)| (i as i32, e.clone()))
        .unwrap_or((0, Value::Null));
    let matching_action = (module == KEY_GLOSS && choice.action == ACTION_GLOSS)
        || (module == KEY_REPLACE && choice.action == ACTION_REPLACE);
    if !matching_action {
        let what = match choice.action.as_str() {
            ACTION_GLOSS => "改用提供字義",
            ACTION_REPLACE => "改用換字",
            _ => "不處理",
        };
        return Decision {
            interaction_id: id,
            item_index: index,
            decision: decisions::Decision::Reject,
            revised_content: None,
            note: format!("詞彙級別：{}→{what}", choice.base),
        };
    }
    let (adopted, note) = if module == KEY_GLOSS {
        let same = choice.gloss.as_ref().is_some_and(|g| {
            entry["meaning_zh"].as_str().map(collapse_ws).as_deref() == Some(g.meaning_zh.trim())
        });
        (same, format!("詞彙級別：提供字義 {}", choice.base))
    } else {
        let offered = choice.offered.unwrap_or(applied).max(applied);
        (
            applied == offered,
            format!(
                "詞彙級別：換字 {}（套用 {applied}／{offered} 句）",
                choice.base
            ),
        )
    };
    Decision {
        interaction_id: id,
        item_index: index,
        decision: if adopted {
            decisions::Decision::Adopt
        } else {
            decisions::Decision::Revise
        },
        revised_content: (!adopted).then(|| final_text.to_string()),
        note,
    }
}

/// What the helpers of [`apply`] work with.
struct Ctx<'a> {
    state: &'a AppState,
    teacher_id: i64,
    ws: &'a Worksheet,
    check: &'a VocabCheck,
    req: &'a ApplyRequest,
    lex: &'a Lexicon,
    level: Level,
    target: u8,
}

/// The content being edited and the blocks it changed (each with the call of the word that
/// changed it first).
struct Draft {
    content: Content,
    changed_blocks: BTreeMap<String, Option<i64>>,
}

/// What each word came to.
#[derive(Default)]
struct Tally {
    glossed: Vec<String>,
    /// (word, sentences rewritten)
    replaced: Vec<(String, usize)>,
    left: Vec<String>,
    handled: Vec<String>,
    decisions: Vec<Decision>,
    research: Vec<Value>,
}

/// Every word once, each known to the check, with a known action.
fn validate_choices<'a>(
    check: &'a VocabCheck,
    words: &[WordChoice],
) -> AppResult<Vec<(WordChoice, &'a OverLevelWord)>> {
    let mut choices: Vec<(WordChoice, &OverLevelWord)> = Vec::new();
    for choice in words {
        let base = choice.base.trim().to_lowercase();
        let word = over_level_word(check, &base)?;
        if choices.iter().any(|(c, _)| c.base == base) {
            return Err(AppError::bad_request(format!("「{base}」重複了。")));
        }
        if !matches!(
            choice.action.as_str(),
            ACTION_GLOSS | ACTION_REPLACE | ACTION_LEAVE
        ) {
            return Err(AppError::bad_request(
                "action 需為 gloss、replace 或 leave。",
            ));
        }
        choices.push((
            WordChoice {
                base,
                ..choice.clone()
            },
            word,
        ));
    }
    Ok(choices)
}

/// What became of the ticked sentences.
#[derive(Default)]
struct Rewritten {
    /// The sentences written for each word.
    of_word: BTreeMap<String, Vec<String>>,
    /// Why each of the others was not.
    not_applied: Vec<String>,
    /// The words of those others.
    refused: HashSet<String>,
}

/// A ticked sentence that passed its own checks.
struct Checked<'a> {
    rewrite: &'a RewriteInput,
    bases: Vec<String>,
    new: String,
}

/// Writes the edits of one field.
fn write_field(
    content: &mut Content,
    level: Level,
    key: &FieldKey,
    mut edits: Vec<Edit>,
) -> AppResult<()> {
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    if edits.windows(2).any(|w| w[1].1 > w[0].0) {
        return Err(AppError::bad_request("有兩句改寫重疊了。"));
    }
    let Some(text) = field_mut(content, level, key) else {
        return Err(AppError::Conflict(MSG_STALE.to_string()));
    };
    let mut chars: Vec<char> = text.chars().collect();
    for (start, end, new) in edits {
        chars.splice(start..end, new.chars());
    }
    *text = chars.into_iter().collect();
    Ok(())
}

/// 換字: writes the sentences exactly as shown, each checked again against the text and the
/// word list. A field whose new text would misquote a past exam stays as it was.
fn apply_rewrites(
    cx: &Ctx<'_>,
    draft: &mut Draft,
    choices: &[(WordChoice, &OverLevelWord)],
    replacing: &[&str],
) -> AppResult<Rewritten> {
    let (level, lex, target) = (cx.level, cx.lex, cx.target);
    let interaction_of = |base: &str| {
        choices
            .iter()
            .find(|(c, _)| c.base == base)
            .and_then(|(c, _)| c.interaction_id)
    };
    let mut by_field: Vec<(FieldKey, Vec<Edit>)> = Vec::new();
    let mut checked = Vec::new();
    for r in &cx.req.rewrites {
        let bases: Vec<String> = r.bases.iter().map(|b| b.trim().to_lowercase()).collect();
        if bases.is_empty() {
            return Err(AppError::bad_request("每一句都要寫出要換的字。"));
        }
        if let Some(b) = bases.iter().find(|b| !replacing.contains(&b.as_str())) {
            return Err(AppError::bad_request(format!(
                "「{}」這一句也換掉了「{b}」：「{b}」要選換字，或取消這一句。",
                clip_chars(&r.original, 60)
            )));
        }
        let Some(text) = field_mut(&mut draft.content, level, &r.field).map(|t| t.clone()) else {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        };
        let chars: Vec<char> = text.chars().collect();
        if r.start > r.end
            || r.end > chars.len()
            || chars[r.start..r.end].iter().collect::<String>() != r.original
        {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        }
        let new = check_rewrite(lex, target, &r.original, &r.rewritten, &bases).map_err(|why| {
            AppError::bad_request(format!(
                "「{}」不能這樣改：{why}",
                clip_chars(&r.original, 60)
            ))
        })?;
        match by_field.iter_mut().find(|(k, _)| *k == r.field) {
            Some((_, edits)) => edits.push((r.start, r.end, new.clone())),
            None => by_field.push((r.field.clone(), vec![(r.start, r.end, new.clone())])),
        }
        checked.push(Checked {
            rewrite: r,
            bases,
            new,
        });
    }
    let mut misquoting: Vec<FieldKey> = Vec::new();
    for (key, edits) in by_field {
        let before = draft.content.clone();
        write_field(&mut draft.content, level, &key, edits)?;
        if rewrites_an_exam(&before, &draft.content) {
            draft.content = before;
            misquoting.push(key);
        }
    }
    let mut out = Rewritten::default();
    for c in checked {
        if misquoting.contains(&c.rewrite.field) {
            out.not_applied.push(format!(
                "「{}」不能這樣改：{MSG_MISQUOTE}",
                clip_chars(&c.rewrite.original, 60)
            ));
            out.refused.extend(c.bases);
            continue;
        }
        draft
            .changed_blocks
            .entry(c.rewrite.field.block.clone())
            .or_insert_with(|| interaction_of(&c.bases[0]));
        for b in c.bases {
            out.of_word.entry(b).or_default().push(c.new.clone());
        }
    }
    Ok(out)
}

/// 提供字義: adds the teacher's meaning to the Glossary of the levels in scope. `suggested` is
/// the output of the call the meaning came from, if any. Returns the text the teacher settled on.
fn apply_gloss(
    cx: &Ctx<'_>,
    draft: &mut Draft,
    gloss_levels: &[Level],
    (choice, word): (&WordChoice, &OverLevelWord),
    suggested: Option<&Value>,
    tally: &mut Tally,
) -> AppResult<String> {
    let base = choice.base.clone();
    let g = choice
        .gloss
        .as_ref()
        .ok_or_else(|| AppError::bad_request(format!("「{base}」要附上中文意思。")))?;
    let meaning = collapse_ws(&g.meaning_zh);
    if meaning.is_empty() {
        return Err(AppError::bad_request(format!("「{base}」要附上中文意思。")));
    }
    let edited = suggested.is_some_and(|out| {
        out["glosses"].as_array().is_some_and(|a| {
            !a.iter().any(|e| {
                e["word"].as_str().map(str::to_lowercase).as_deref() == Some(base.as_str())
                    && e["meaning_zh"].as_str().map(collapse_ws).as_deref()
                        == Some(meaning.as_str())
            })
        })
    });
    let gloss = Gloss {
        word: base.clone(),
        pos: collapse_ws(&g.pos),
        meaning_zh: meaning.clone(),
        definition_en: collapse_ws(&g.definition_en),
        levels: Vec::new(),
        origin: match (suggested, edited) {
            (None, _) => Origin::Teacher,
            (Some(_), true) => Origin::AiEdited,
            (Some(_), false) => Origin::Ai,
        },
    };
    let ws_title = &cx.ws.title;
    for id in add_gloss(
        ws_title,
        &mut draft.content,
        gloss_levels,
        cx.lex,
        &base,
        &gloss,
    ) {
        draft
            .changed_blocks
            .entry(id)
            .or_insert(choice.interaction_id);
    }
    tally.glossed.push(base.clone());
    tally.handled.push(base.clone());
    tally.research.push(
        json!({ "base": base, "level": word.level, "action": ACTION_GLOSS,
                                      "edited": edited }),
    );
    Ok(format!("{} {}", gloss.meaning_zh, gloss.definition_en)
        .trim()
        .to_string())
}

/// 換字: the sentences were written by [`apply_rewrites`]; the word's Glossary entries go, as
/// it is no longer printed. Returns the sentences written and the text the teacher settled on.
fn apply_replace(
    cx: &Ctx<'_>,
    draft: &mut Draft,
    (choice, word): (&WordChoice, &OverLevelWord),
    applied_of: &BTreeMap<String, Vec<String>>,
    tally: &mut Tally,
) -> AppResult<(usize, String)> {
    let base = choice.base.clone();
    let sentences = applied_of.get(&base).cloned().unwrap_or_default();
    if sentences.is_empty() {
        return Err(AppError::bad_request(format!(
            "「{base}」選了換字，但沒有勾選任何一句。"
        )));
    }
    let applied = sentences.len();
    for id in prune_glosses(&cx.ws.title, &mut draft.content, cx.lex, &base) {
        draft
            .changed_blocks
            .entry(id)
            .or_insert(choice.interaction_id);
    }
    tally.handled.push(base.clone());
    tally.replaced.push((base.clone(), applied));
    tally.research.push(
        json!({ "base": base, "level": word.level, "action": ACTION_REPLACE,
                                      "sentences": applied, "offered": choice.offered }),
    );
    Ok((applied, sentences.join(" / ")))
}

/// The new version, the history of the changed blocks, the decisions and the usage row, in one
/// transaction. `before` is the content the choices were made on; `None` when nothing in the
/// worksheet changed.
async fn write_version(
    cx: &Ctx<'_>,
    before: &Content,
    draft: &Draft,
    tally: &Tally,
) -> AppResult<Option<i32>> {
    let (ws, req) = (cx.ws, cx.req);
    let mut version_no = None;
    let mut tx = cx.state.db.begin().await?;
    let current = store::lock_latest(&mut tx, ws.id).await?.version_no;
    if current != req.base_version_no {
        return Err(AppError::Conflict(MSG_STALE.to_string()));
    }
    if draft.content != *before {
        for (block_id, interaction_id) in &draft.changed_blocks {
            let Some(old) = before.blocks.iter().find(|b| &b.id == block_id) else {
                continue;
            };
            let new: Option<&Block> = draft.content.blocks.iter().find(|b| &b.id == block_id);
            if new == Some(old) {
                continue;
            }
            store::push_history(&mut *tx, ws.id, old, *interaction_id).await?;
        }
        let block_ids: Vec<&String> = draft.changed_blocks.keys().collect();
        let source = store::VersionSource::Vocabulary {
            block_ids: block_ids.into_iter().cloned().collect(),
        };
        let saved = store::insert_version(&mut tx, ws.id, &draft.content, &source).await?;
        version_no = Some(saved.version_no);
    }
    for d in &tally.decisions {
        decisions::record(
            &mut *tx,
            NewDecision {
                interaction_id: d.interaction_id,
                teacher_id: cx.teacher_id,
                item_index: d.item_index,
                decision: d.decision,
                revised_content: d.revised_content.clone(),
                reason: None,
                reason_note: Some(d.note.clone()),
                thumbs: None,
            },
        )
        .await?;
    }
    log_usage(
        &mut *tx,
        cx.teacher_id,
        "worksheet_vocabulary_applied",
        json!({
            "worksheet_id": ws.id, "check_id": cx.check.id, "level": cx.level,
            "target_level": cx.target, "base_version_no": req.base_version_no,
            "version_no": version_no, "gloss_scope": req.gloss_scope, "words": tally.research,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(version_no)
}

/// Applies the teacher's choices for the words of `check` to the latest version: one new version
/// (`cause = "vocabulary"`), the changed blocks kept in `worksheet_block_history`, the decisions
/// recorded, and the version analysed again.
pub async fn apply(
    state: &AppState,
    teacher_id: i64,
    ws: &Worksheet,
    check: &VocabCheck,
    req: ApplyRequest,
) -> AppResult<Applied> {
    let db = &state.db;
    if check.stale || req.base_version_no != check.version_no {
        return Err(AppError::Conflict(MSG_STALE.to_string()));
    }
    if crate::worksheet::ai::is_running(state, ws.id).await? {
        return Err(AppError::Conflict(MSG_RUNNING.to_string()));
    }
    if req.words.is_empty() {
        return Err(AppError::bad_request("請先選要怎麼處理這些字。"));
    }
    if req.words.len() > check.words.len() || req.rewrites.len() > MAX_PLACES * 5 {
        return Err(AppError::bad_request("要處理的字太多了。"));
    }
    let lex = vocab::require_lexicon(state).await?;
    let target = check.target_level.clamp(1, 6) as u8;
    let level = check.level;
    let latest = store::latest(db, ws.id).await?;
    if latest.version_no != req.base_version_no {
        return Err(AppError::Conflict(MSG_STALE.to_string()));
    }
    let cx = Ctx {
        state,
        teacher_id,
        ws,
        check,
        req: &req,
        lex: &lex,
        level,
        target,
    };
    let mut draft = Draft {
        content: latest.content.clone(),
        changed_blocks: BTreeMap::new(),
    };
    let gloss_levels: Vec<Level> = match req.gloss_scope {
        GlossScope::Level => vec![level],
        GlossScope::All => draft.content.levels.clone(),
    };

    let choices = validate_choices(check, &req.words)?;
    let replacing: Vec<&str> = choices
        .iter()
        .filter(|(c, _)| c.action == ACTION_REPLACE)
        .map(|(c, _)| c.base.as_str())
        .collect();
    let rewritten = apply_rewrites(&cx, &mut draft, &choices, &replacing)?;

    let mut tally = Tally::default();
    // The calls the words come from (usually one or two for all of them), read once.
    let ids: Vec<i64> = choices
        .iter()
        .filter_map(|(c, _)| c.interaction_id)
        .collect();
    let suggestions = interactions(state, teacher_id, &ids).await?;
    for (choice, word) in &choices {
        let suggestion = match choice.interaction_id {
            Some(id) => Some((
                id,
                suggestions
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| AppError::not_found("找不到這筆 AI 建議。"))?,
            )),
            None => None,
        };
        let none_written = !rewritten.of_word.contains_key(&choice.base);
        // Every sentence of this word would have misquoted: it stays to be dealt with.
        if choice.action == ACTION_REPLACE
            && none_written
            && rewritten.refused.contains(&choice.base)
        {
            continue;
        }
        let mut final_text = String::new();
        let mut applied = 0;
        match choice.action.as_str() {
            ACTION_GLOSS => {
                let suggested = suggestion.as_ref().map(|(_, (_, out))| out);
                let pair = (choice, *word);
                final_text =
                    apply_gloss(&cx, &mut draft, &gloss_levels, pair, suggested, &mut tally)?;
            }
            ACTION_REPLACE => {
                let pair = (choice, *word);
                (applied, final_text) =
                    apply_replace(&cx, &mut draft, pair, &rewritten.of_word, &mut tally)?;
            }
            _ => {
                tally.left.push(choice.base.clone());
                tally.research.push(
                    json!({ "base": choice.base, "level": word.level, "action": ACTION_LEAVE,
                                      "key_word": word.key_word }),
                );
            }
        }
        if let Some((id, (module, output))) = &suggestion {
            tally.decisions.push(decision_for(
                choice,
                module,
                output,
                *id,
                &final_text,
                applied,
            ));
        }
    }
    // What 換字 left where it could have changed the word (unticked, or no rewrite).
    let still: BTreeMap<String, usize> = {
        let places = collect_places(
            &ws.title,
            &draft.content,
            level,
            &lex,
            target,
            &tally
                .replaced
                .iter()
                .map(|(b, _)| b.clone())
                .collect::<Vec<_>>(),
        );
        let mut n = BTreeMap::new();
        for p in places {
            for b in p.bases {
                *n.entry(b).or_insert(0) += 1;
            }
        }
        n
    };
    let replaced: Vec<ReplacedWord> = std::mem::take(&mut tally.replaced)
        .into_iter()
        .map(|(base, sentences)| ReplacedWord {
            left: still.get(&base).copied().unwrap_or_default(),
            base,
            sentences,
        })
        .collect();

    draft.content.normalise().map_err(AppError::bad_request)?;
    vocab::relookup_levels(&mut draft.content, Some(&lex));
    let version_no = write_version(&cx, &latest.content, &draft, &tally).await?;
    let Tally {
        glossed,
        left,
        handled,
        ..
    } = tally;
    let check = vocab::run(state, ws, level, target, &left, &handled).await?;
    Ok(Applied {
        version_no,
        glossed,
        replaced,
        left,
        not_applied: rewritten.not_applied,
        check,
    })
}
