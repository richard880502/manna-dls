//! Applying the teacher's choices as one new worksheet version.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::text::{clip_chars, collapse_ws};
use crate::worksheet::store::{self, Worksheet};
use crate::worksheet::vocab::{
    self, OverLevelWord, VocabCheck, ACTION_GLOSS, ACTION_LEAVE, ACTION_REPLACE,
};
use crate::worksheet::{Block, Gloss, Level, Origin};
use crate::AppState;

use super::{
    add_gloss, check_rewrite, collect_places, field_mut, prune_glosses, FieldKey, GlossScope,
    KEY_GLOSS, KEY_REPLACE, MAX_PLACES, MSG_RUNNING, MSG_STALE,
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
    #[serde(default)]
    pub gloss: Option<GlossInput>,
    /// The suggestion call this word's suggestion came from, if any.
    #[serde(default)]
    pub interaction_id: Option<i64>,
    /// 換字: how many rewritten sentences of this word the teacher was shown (for the record:
    /// all applied → adopt, some unticked → revise).
    #[serde(default)]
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
    /// The version analysed again.
    pub check: VocabCheck,
}

/// One sentence to write: `start..end` of a text becomes the rewrite.
pub(super) type Edit = (usize, usize, String);

pub(super) struct Decision {
    interaction_id: i64,
    item_index: i32,
    decision: &'static str,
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
            decision: "reject",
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
        decision: if adopted { "adopt" } else { "revise" },
        revised_content: (!adopted).then(|| final_text.to_string()),
        note,
    }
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
    let mut content = latest.content.clone();
    let gloss_levels: Vec<Level> = match req.gloss_scope {
        GlossScope::Level => vec![level],
        GlossScope::All => content.levels.clone(),
    };

    // Every word once, each known to the check.
    let mut choices: Vec<(WordChoice, &OverLevelWord)> = Vec::new();
    for choice in &req.words {
        let base = choice.base.trim().to_lowercase();
        let Some(word) = check.words.iter().find(|w| w.base == base) else {
            return Err(AppError::bad_request(format!(
                "「{}」不是這次分析中超出級別的字。",
                clip_chars(&base, 40)
            )));
        };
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
    let replacing: Vec<&str> = choices
        .iter()
        .filter(|(c, _)| c.action == ACTION_REPLACE)
        .map(|(c, _)| c.base.as_str())
        .collect();

    // 換字: the sentences exactly as shown, checked again against the text and the word list.
    let mut changed_blocks: BTreeMap<String, Option<i64>> = BTreeMap::new();
    let interaction_of = |base: &str| {
        choices
            .iter()
            .find(|(c, _)| c.base == base)
            .and_then(|(c, _)| c.interaction_id)
    };
    let mut by_field: Vec<(FieldKey, Vec<Edit>)> = Vec::new();
    let mut applied_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &req.rewrites {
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
        let Some(text) = field_mut(&mut content, level, &r.field).map(|t| t.clone()) else {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        };
        let chars: Vec<char> = text.chars().collect();
        if r.start > r.end
            || r.end > chars.len()
            || chars[r.start..r.end].iter().collect::<String>() != r.original
        {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        }
        let new =
            check_rewrite(&lex, target, &r.original, &r.rewritten, &bases).map_err(|why| {
                AppError::bad_request(format!(
                    "「{}」不能這樣改：{why}",
                    clip_chars(&r.original, 60)
                ))
            })?;
        match by_field.iter_mut().find(|(k, _)| *k == r.field) {
            Some((_, edits)) => edits.push((r.start, r.end, new.clone())),
            None => by_field.push((r.field.clone(), vec![(r.start, r.end, new.clone())])),
        }
        for b in &bases {
            applied_of.entry(b.clone()).or_default().push(new.clone());
        }
        changed_blocks
            .entry(r.field.block.clone())
            .or_insert_with(|| interaction_of(&bases[0]));
    }
    for (key, mut edits) in by_field {
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        if edits.windows(2).any(|w| w[1].1 > w[0].0) {
            return Err(AppError::bad_request("有兩句改寫重疊了。"));
        }
        let Some(text) = field_mut(&mut content, level, &key) else {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        };
        let mut chars: Vec<char> = text.chars().collect();
        for (start, end, new) in edits {
            chars.splice(start..end, new.chars());
        }
        *text = chars.into_iter().collect();
    }

    let mut glossed = Vec::new();
    let mut replaced = Vec::new();
    let mut left = Vec::new();
    let mut handled = Vec::new();
    let mut decisions: Vec<Decision> = Vec::new();
    let mut research: Vec<Value> = Vec::new();
    // The calls the words come from (usually one or two for all of them), read once.
    let ids: Vec<i64> = choices
        .iter()
        .filter_map(|(c, _)| c.interaction_id)
        .collect();
    let suggestions = interactions(state, teacher_id, &ids).await?;
    for (choice, word) in &choices {
        let base = choice.base.clone();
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
        let mut final_text = String::new();
        let mut applied = 0;
        match choice.action.as_str() {
            ACTION_GLOSS => {
                let g = choice
                    .gloss
                    .as_ref()
                    .ok_or_else(|| AppError::bad_request(format!("「{base}」要附上中文意思。")))?;
                let meaning = collapse_ws(&g.meaning_zh);
                if meaning.is_empty() {
                    return Err(AppError::bad_request(format!("「{base}」要附上中文意思。")));
                }
                let edited = suggestion.as_ref().is_some_and(|(_, (_, out))| {
                    out["glosses"].as_array().is_some_and(|a| {
                        !a.iter().any(|e| {
                            e["word"].as_str().map(str::to_lowercase).as_deref()
                                == Some(base.as_str())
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
                    origin: match (&suggestion, edited) {
                        (None, _) => Origin::Teacher,
                        (Some(_), true) => Origin::AiEdited,
                        (Some(_), false) => Origin::Ai,
                    },
                };
                for id in add_gloss(&ws.title, &mut content, &gloss_levels, &lex, &base, &gloss) {
                    changed_blocks.entry(id).or_insert(choice.interaction_id);
                }
                final_text = format!("{} {}", gloss.meaning_zh, gloss.definition_en)
                    .trim()
                    .to_string();
                glossed.push(base.clone());
                handled.push(base.clone());
                research.push(
                    json!({ "base": base, "level": word.level, "action": ACTION_GLOSS,
                                      "edited": edited }),
                );
            }
            ACTION_REPLACE => {
                let sentences = applied_of.get(&base).cloned().unwrap_or_default();
                if sentences.is_empty() {
                    return Err(AppError::bad_request(format!(
                        "「{base}」選了換字，但沒有勾選任何一句。"
                    )));
                }
                applied = sentences.len();
                for id in prune_glosses(&ws.title, &mut content, &lex, &base) {
                    changed_blocks.entry(id).or_insert(choice.interaction_id);
                }
                final_text = sentences.join(" / ");
                handled.push(base.clone());
                replaced.push((base.clone(), applied));
                research.push(
                    json!({ "base": base, "level": word.level, "action": ACTION_REPLACE,
                                      "sentences": applied, "offered": choice.offered }),
                );
            }
            _ => {
                left.push(base.clone());
                research.push(
                    json!({ "base": base, "level": word.level, "action": ACTION_LEAVE,
                                      "key_word": word.key_word }),
                );
            }
        }
        if let Some((id, (module, output))) = &suggestion {
            decisions.push(decision_for(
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
            &content,
            level,
            &lex,
            target,
            &replaced.iter().map(|(b, _)| b.clone()).collect::<Vec<_>>(),
        );
        let mut n = BTreeMap::new();
        for p in places {
            for b in p.bases {
                *n.entry(b).or_insert(0) += 1;
            }
        }
        n
    };
    let replaced: Vec<ReplacedWord> = replaced
        .into_iter()
        .map(|(base, sentences)| ReplacedWord {
            left: still.get(&base).copied().unwrap_or_default(),
            base,
            sentences,
        })
        .collect();

    content.normalise().map_err(AppError::bad_request)?;
    vocab::relookup_levels(&mut content, Some(&lex));
    let mut version_no = None;
    {
        let mut tx = db.begin().await?;
        let current = store::lock_latest(&mut tx, ws.id).await?.version_no;
        if current != req.base_version_no {
            return Err(AppError::Conflict(MSG_STALE.to_string()));
        }
        if content != latest.content {
            for (block_id, interaction_id) in &changed_blocks {
                let Some(old) = latest.content.blocks.iter().find(|b| &b.id == block_id) else {
                    continue;
                };
                let new: Option<&Block> = content.blocks.iter().find(|b| &b.id == block_id);
                if new == Some(old) {
                    continue;
                }
                store::push_history(&mut *tx, ws.id, old, *interaction_id).await?;
            }
            let block_ids: Vec<&String> = changed_blocks.keys().collect();
            let source = store::VersionSource::Vocabulary {
                block_ids: block_ids.into_iter().cloned().collect(),
            };
            let saved = store::insert_version(&mut tx, ws.id, &content, &source).await?;
            version_no = Some(saved.version_no);
        }
        for d in &decisions {
            sqlx::query(
                "INSERT INTO teacher_decisions
                   (ai_interaction_id, teacher_id, item_index, decision, revised_content, reason_note)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(d.interaction_id)
            .bind(teacher_id)
            .bind(d.item_index)
            .bind(d.decision)
            .bind(&d.revised_content)
            .bind(&d.note)
            .execute(&mut *tx)
            .await?;
        }
        log_usage(
            &mut *tx,
            teacher_id,
            "worksheet_vocabulary_applied",
            json!({
                "worksheet_id": ws.id, "check_id": check.id, "level": level,
                "target_level": target, "base_version_no": req.base_version_no,
                "version_no": version_no, "gloss_scope": req.gloss_scope, "words": research,
            }),
        )
        .await?;
        tx.commit().await?;
    }
    let check = vocab::run_with(state, ws, level, target, &left, &handled).await?;
    Ok(Applied {
        version_no,
        glossed,
        replaced,
        left,
        check,
    })
}
