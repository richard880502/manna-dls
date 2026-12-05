//! The model call that suggests meanings or rewrites for the chosen words.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::ai::pipeline::Links;
use crate::application::ai::{finish_failure, finish_output, Failure};
use crate::application::generation::{self, Checked};
use crate::checks::{self as base_checks, CheckResult};
use crate::error::{AppError, AppResult};
use crate::text::{clip_chars, collapse_ws};
use crate::vocabulary::Lexicon;
use crate::worksheet::store::{self, Worksheet};
use crate::worksheet::vocab::{self, OverLevelWord, VocabCheck, ACTION_GLOSS, ACTION_REPLACE};
use crate::AppState;

use super::{
    collect_places, evaluate_glosses, evaluate_rewrites, gloss_schema, over_level_word,
    replace_schema, GlossSuggestion, Place, PlaceSuggestion, RawGlosses, RawReplace, Suggestions,
    WordSuggestion, BASE_TEMPERATURE, KEY_GLOSS, KEY_REPLACE, MAX_PLACES, MAX_WORDS, MSG_STALE,
    SCAFFOLD, SCHEMA_GLOSS, SCHEMA_REPLACE,
};

// ---------------------------------------------------------------- the model call

pub(super) fn words_detail(words: &[&OverLevelWord]) -> String {
    words
        .iter()
        .map(|w| {
            let pos = if w.pos.is_empty() {
                String::new()
            } else {
                format!("；詞彙表詞性：{}", w.pos)
            };
            let contexts = w
                .contexts
                .iter()
                .map(|c| format!("「{}」", clip_chars(c, 100)))
                .collect::<Vec<_>>()
                .join("、");
            format!(
                "- {}（第 {} 級{pos}）\n  學習單裡的字形：{}\n  上下文：{contexts}",
                w.base,
                w.level,
                w.forms.join("、"),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// How many times this worksheet has asked for this kind of suggestion (the gateway caches
/// identical requests, so a request asked again must differ). The meanings Key Vocabulary
/// fills in use the same kind of call (`worksheet.purpose` = `key_vocabulary`) and are not
/// rounds of it.
pub(super) async fn round(
    state: &AppState,
    teacher_id: i64,
    key: &str,
    worksheet_id: i64,
) -> AppResult<i64> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_interactions
          WHERE teacher_id = $1 AND module = $2 AND attempt = 1
            AND input_snapshot->'worksheet'->>'id' = $3
            AND input_snapshot->'worksheet'->>'purpose' IS NULL",
    )
    .bind(teacher_id)
    .bind(key)
    .bind(worksheet_id.to_string())
    .fetch_one(&state.db)
    .await?;
    Ok(n + 1)
}

pub(super) fn places_detail(places: &[Place]) -> String {
    places
        .iter()
        .map(|p| {
            format!(
                "- {}｜{}｜要避開：{}\n  原句：{}",
                p.id,
                p.place,
                p.bases.join("、"),
                collapse_ws(&p.original)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What both kinds of suggestion start from: the words asked about and the word list.
struct Front<'a> {
    chosen: Vec<&'a OverLevelWord>,
    bases: Vec<String>,
    target: u8,
    lex: Arc<Lexicon>,
}

/// Checks the request against the analysis and loads what both kinds need.
async fn front<'a>(
    state: &AppState,
    check: &'a VocabCheck,
    action: &str,
    bases: &[String],
) -> AppResult<Front<'a>> {
    if check.stale {
        return Err(AppError::Conflict(MSG_STALE.to_string()));
    }
    let mut chosen: Vec<&OverLevelWord> = Vec::new();
    for b in bases {
        let b = b.trim().to_lowercase();
        let w = over_level_word(check, &b)?;
        if !chosen.iter().any(|c| c.base == w.base) {
            chosen.push(w);
        }
    }
    if chosen.is_empty() {
        return Err(AppError::bad_request("請先選要處理的字。"));
    }
    if chosen.len() > MAX_WORDS {
        return Err(AppError::bad_request(format!(
            "一次最多 {MAX_WORDS} 個字。"
        )));
    }
    if action == ACTION_REPLACE {
        if let Some(w) = chosen.iter().find(|w| w.replaceable == 0) {
            return Err(AppError::bad_request(format!(
                "「{}」出現的地方都不能換字（{}），請改用提供字義。",
                w.base,
                w.fixed.join("、")
            )));
        }
    }
    let bases: Vec<String> = chosen.iter().map(|w| w.base.clone()).collect();
    let target = check.target_level.clamp(1, 6) as u8;
    let lex = vocab::require_lexicon(state).await?;
    Ok(Front {
        chosen,
        bases,
        target,
        lex,
    })
}

/// The answer when nothing was suggested: every word and sentence, without a suggestion.
fn empty(
    action: &str,
    chosen: &[&OverLevelWord],
    places: &[Place],
    status: &'static str,
    message: &str,
    id: Option<i64>,
) -> Suggestions {
    Suggestions {
        action: action.to_string(),
        status,
        message: Some(message.to_string()),
        interaction_id: id,
        words: chosen
            .iter()
            .map(|w| WordSuggestion {
                places: places
                    .iter()
                    .filter(|p| p.bases.contains(&w.base))
                    .map(|p| p.id.clone())
                    .collect(),
                ..WordSuggestion::new(&w.base)
            })
            .collect(),
        places: places
            .iter()
            .map(|p| PlaceSuggestion {
                place: p.clone(),
                rewritten: None,
                interaction_id: None,
                problem: None,
            })
            .collect(),
    }
}

/// What differs between the call for meanings and the call for rewrites.
struct Ask {
    key: &'static str,
    schema_name: &'static str,
    schema: Value,
    max_tokens: u32,
}

/// Renders the call: the words (and, for 換字, the sentences) go in as variables.
async fn prepare_call<'a>(
    state: &'a AppState,
    teacher_id: i64,
    ws: &Worksheet,
    check: &VocabCheck,
    front: &Front<'_>,
    places: &[Place],
    ask: Ask,
) -> AppResult<generation::Prepared<'a>> {
    let Ask {
        key,
        schema_name,
        schema,
        max_tokens,
    } = ask;
    let round = round(state, teacher_id, key, ws.id).await?;
    let detail = words_detail(&front.chosen);
    let sentences = places_detail(places);
    let vars: HashMap<&'static str, String> = HashMap::from([
        ("target_level", front.target.to_string()),
        ("word_count", front.chosen.len().to_string()),
        ("words", detail.clone()),
        ("sentence_count", places.len().to_string()),
        ("sentences", sentences.clone()),
        ("version_label", check.level.label().to_string()),
        (
            "round_note",
            if round > 1 {
                format!("（這是這份學習單第 {round} 次請你建議。）")
            } else {
                String::new()
            },
        ),
    ]);
    let mut required = vec![("words", "要處理的字"), ("target_level", "目標級別")];
    if key == KEY_REPLACE {
        required.push(("sentences", "要改寫的句子"));
    }
    let call = generation::Call {
        key,
        scaffold: SCAFFOLD,
        schema_name,
        schema,
        vars,
        required,
        // The contexts and sentences come from the worksheet (made from the teacher's material):
        // the logged copy keeps their length and a hash.
        redact: vec![("words", "學習單上下文"), ("sentences", "學習單句子")],
        fake_context: json!({
            "task": key,
            "target_level": front.target,
            "words": front.chosen.iter().map(|w| json!({ "base": w.base, "forms": w.forms, "pos": w.pos }))
                .collect::<Vec<_>>(),
            "places": places.iter().map(|p| json!({ "id": p.id, "sentence": p.original, "bases": p.bases }))
                .collect::<Vec<_>>(),
        }),
        max_tokens,
        temperature: BASE_TEMPERATURE + 0.1 * (round - 1).clamp(0, 4) as f32,
        snapshot: serde_json::Map::from_iter([(
            "worksheet".to_string(),
            json!({ "id": ws.id, "check_id": check.id, "level": check.level,
                    "version_no": check.version_no, "words": front.bases,
                    "places": places.iter().map(|p| json!({ "id": p.id, "field": p.field,
                        "start": p.start, "end": p.end, "bases": p.bases })).collect::<Vec<_>>() }),
        )]),
        check_name: Some("rules"),
        links: Links::worksheet(ws.id),
        ..Default::default()
    };
    generation::prepare(state, teacher_id, (None, ws.lesson_id), call, |_| {
        Vec::new()
    })
    .await
}

/// What one answer of the model came to.
struct Parsed {
    /// Suggestions that were not there before.
    new: usize,
    problems: Vec<String>,
    /// Every word (or sentence) now has one.
    complete: bool,
}

/// How the attempts ended: the last call made and, when no call answered, why.
struct Tried {
    last_id: Option<i64>,
    failure: Option<&'static str>,
}

/// The call and, for what it left without a usable answer, one changed retry; `parse` reads one
/// answer (its JSON and the call's id) into the caller's results.
async fn attempts(
    state: &AppState,
    p: &generation::Prepared<'_>,
    mut parse: impl FnMut(&Value, i64) -> Result<Parsed, String>,
) -> AppResult<Tried> {
    let mut note = String::new();
    let mut last_id: Option<i64> = None;
    let mut failure: Option<&'static str> = None;
    let mut retry_of: Option<i64> = None;
    let mut complete = false;
    for attempt_no in 1..=2 {
        let a = p.attempt(attempt_no, &note, retry_of).await?;
        last_id = Some(a.id);
        retry_of = Some(a.id);
        let problems: Vec<String> = match &a.response {
            Ok(resp) => match parse(&resp.json, a.id) {
                Ok(parsed) => {
                    complete = parsed.complete;
                    let status = if parsed.new > 0 { "shown" } else { "blocked" };
                    let (output, listed) = (Some(()), parsed.problems.clone());
                    let report = p
                        .judge(
                            Checked {
                                output,
                                problems: listed,
                            }
                            .into(),
                        )
                        .report;
                    finish_output(&state.db, &a, resp, status, report).await?;
                    parsed.problems
                }
                Err(e) => {
                    let report = base_checks::report(&[CheckResult::fail("schema", e)]);
                    finish_output(&state.db, &a, resp, "blocked", report).await?;
                    vec!["上一次的輸出不符合指定的 JSON 格式。".to_string()]
                }
            },
            Err(e) => match finish_failure(&state.db, a.id, a.latency_ms, e).await? {
                Failure::Timeout => {
                    failure = Some("timeout");
                    break;
                }
                Failure::Error(kind) => {
                    failure = Some(if matches!(e, crate::ai::ProviderError::Disabled) {
                        "disabled"
                    } else {
                        kind.status()
                    });
                    break;
                }
                Failure::Retryable => vec!["上一次沒有交出完整的輸出。".to_string()],
            },
        };
        if complete || attempt_no == 2 {
            break;
        }
        failure = None;
        note = generation::repair_note(&problems, "（每一項都要有）");
    }
    Ok(Tried { last_id, failure })
}

/// The status and message of an answer with no suggestion at all.
fn nothing_found(failure: Option<&'static str>) -> (&'static str, &'static str) {
    match failure {
        Some("timeout") => ("timeout", crate::ai::pipeline::MSG_TIMEOUT),
        Some("disabled") => ("disabled", crate::ai::pipeline::MSG_DISABLED),
        Some("quota") => ("error", crate::ai::pipeline::MSG_QUOTA),
        Some("busy") => ("error", crate::ai::pipeline::MSG_BUSY),
        Some("daily_limit") => ("error", crate::ai::pipeline::MSG_DAILY_LIMIT),
        Some(_) => ("error", crate::ai::pipeline::MSG_ERROR),
        None => (
            "blocked",
            "這次沒有可用的建議，你可以再試一次，或直接在學習單上修改。",
        ),
    }
}

/// Meanings (`action = gloss`) or sentence rewrites (`replace`) for the chosen words of a
/// check: one call for all of them and, for what it left without a usable answer, one changed
/// retry.
pub async fn suggest(
    state: &AppState,
    teacher_id: i64,
    ws: &Worksheet,
    check: &VocabCheck,
    action: &str,
    bases: &[String],
) -> AppResult<Suggestions> {
    if !matches!(action, ACTION_GLOSS | ACTION_REPLACE) {
        return Err(AppError::bad_request("action 需為 gloss 或 replace。"));
    }
    let front = front(state, check, action, bases).await?;
    if action == ACTION_GLOSS {
        suggest_glosses(state, teacher_id, ws, check, &front).await
    } else {
        suggest_rewrites(state, teacher_id, ws, check, &front).await
    }
}

/// 提供字義: a meaning for each chosen word.
async fn suggest_glosses(
    state: &AppState,
    teacher_id: i64,
    ws: &Worksheet,
    check: &VocabCheck,
    front: &Front<'_>,
) -> AppResult<Suggestions> {
    if !state.ai.enabled() {
        let message = crate::ai::pipeline::MSG_DISABLED;
        return Ok(empty(
            ACTION_GLOSS,
            &front.chosen,
            &[],
            "disabled",
            message,
            None,
        ));
    }
    let ask = Ask {
        key: KEY_GLOSS,
        schema_name: SCHEMA_GLOSS,
        schema: gloss_schema(&front.bases),
        max_tokens: 300 + 120 * front.chosen.len() as u32,
    };
    let p = prepare_call(state, teacher_id, ws, check, front, &[], ask).await?;
    let owned: Vec<OverLevelWord> = front.chosen.iter().map(|w| (*w).clone()).collect();
    // base → (suggestion, notes, interaction)
    let mut glosses: BTreeMap<String, (GlossSuggestion, Vec<String>, i64)> = BTreeMap::new();
    let tried = attempts(state, &p, |json, id| {
        let raw = serde_json::from_value::<RawGlosses>(json.clone()).map_err(|e| e.to_string())?;
        let (ok, problems) = evaluate_glosses(&raw, &owned, &front.lex, front.target);
        let mut new = 0;
        for (base, (g, n)) in ok {
            glosses.entry(base).or_insert_with(|| {
                new += 1;
                (g, n, id)
            });
        }
        Ok(Parsed {
            new,
            problems,
            complete: glosses.len() == owned.len(),
        })
    })
    .await?;
    if glosses.is_empty() {
        let (status, message) = nothing_found(tried.failure);
        return Ok(empty(
            ACTION_GLOSS,
            &front.chosen,
            &[],
            status,
            message,
            tried.last_id,
        ));
    }
    let missing = owned.len() - glosses.len();
    let message = (missing > 0)
        .then(|| format!("有 {missing} 個字這次沒有可用的字義，可以再試一次，或自己寫。"));
    let words = owned
        .iter()
        .map(|w| match glosses.remove(&w.base) {
            Some((g, n, id)) => WordSuggestion {
                interaction_id: Some(id),
                gloss: Some(g),
                notes: n,
                ..WordSuggestion::new(&w.base)
            },
            None => WordSuggestion {
                notes: vec!["這個字這次沒有可用的字義。".to_string()],
                ..WordSuggestion::new(&w.base)
            },
        })
        .collect();
    Ok(Suggestions {
        action: ACTION_GLOSS.to_string(),
        status: "shown",
        message,
        interaction_id: tried.last_id,
        words,
        places: Vec::new(),
    })
}

/// 換字: a rewrite of every sentence the chosen words are in.
async fn suggest_rewrites(
    state: &AppState,
    teacher_id: i64,
    ws: &Worksheet,
    check: &VocabCheck,
    front: &Front<'_>,
) -> AppResult<Suggestions> {
    let latest = store::latest(&state.db, ws.id).await?;
    let places = collect_places(
        &ws.title,
        &latest.content,
        check.level,
        &front.lex,
        front.target,
        &front.bases,
    );
    if places.len() > MAX_PLACES {
        return Err(AppError::bad_request(format!(
            "這些字一共出現在 {} 句裡，一次最多改寫 {MAX_PLACES} 句；請少選幾個字。",
            places.len()
        )));
    }
    if places.is_empty() {
        return Err(AppError::bad_request(
            "這些字出現的地方都不能換字，請改用提供字義。",
        ));
    }
    if !state.ai.enabled() {
        let message = crate::ai::pipeline::MSG_DISABLED;
        return Ok(empty(
            ACTION_REPLACE,
            &front.chosen,
            &places,
            "disabled",
            message,
            None,
        ));
    }
    let sentence_tokens: u32 = places
        .iter()
        .map(|p| 40 + p.original.chars().count() as u32 / 2)
        .sum();
    let ask = Ask {
        key: KEY_REPLACE,
        schema_name: SCHEMA_REPLACE,
        schema: replace_schema(&front.bases, &places),
        max_tokens: (300 + 40 * front.chosen.len() as u32 + sentence_tokens).min(8000),
    };
    let p = prepare_call(state, teacher_id, ws, check, front, &places, ask).await?;
    // place id → (sentence, interaction); why the others failed; hints; notes
    let mut rewritten: BTreeMap<String, (String, i64)> = BTreeMap::new();
    let mut failed: BTreeMap<String, String> = BTreeMap::new();
    let mut hints: BTreeMap<String, String> = BTreeMap::new();
    let mut notes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let tried = attempts(state, &p, |json, id| {
        let raw = serde_json::from_value::<RawReplace>(json.clone()).map_err(|e| e.to_string())?;
        let r = evaluate_rewrites(&raw, &front.bases, &places, &front.lex, front.target);
        let mut new = 0;
        for (place_id, s) in r.sentences {
            failed.remove(&place_id);
            rewritten.entry(place_id).or_insert_with(|| {
                new += 1;
                (s, id)
            });
        }
        for (place_id, why) in r.failed {
            if !rewritten.contains_key(&place_id) {
                failed.insert(place_id, why);
            }
        }
        for (base, hint) in r.hints {
            hints.entry(base).or_insert(hint);
        }
        for (base, n) in r.notes {
            notes.entry(base).or_default().extend(n);
        }
        Ok(Parsed {
            new,
            problems: r.problems,
            complete: rewritten.len() == places.len(),
        })
    })
    .await?;
    if rewritten.is_empty() {
        let (status, message) = nothing_found(tried.failure);
        let mut out = empty(
            ACTION_REPLACE,
            &front.chosen,
            &places,
            status,
            message,
            tried.last_id,
        );
        for p in &mut out.places {
            p.problem = failed.get(&p.place.id).cloned();
        }
        if status == "blocked" {
            for w in &mut out.words {
                w.notes = notes.remove(&w.base).unwrap_or_default();
                w.notes
                    .push("這個字的句子都沒有可用的改寫，可以改用提供字義。".to_string());
            }
        }
        return Ok(out);
    }
    let missing = places.len() - rewritten.len();
    let message = (missing > 0).then(|| {
        format!("有 {missing} 句這次沒有可用的改寫（用了超出級別的字、改動太大或沒有寫出），這些地方不會改。")
    });
    let words = front
        .chosen
        .iter()
        .map(|w| {
            let mine: Vec<&Place> = places
                .iter()
                .filter(|p| p.bases.contains(&w.base))
                .collect();
            let mut word_notes = notes.remove(&w.base).unwrap_or_default();
            if !mine.iter().any(|p| rewritten.contains_key(&p.id)) {
                word_notes.push("這個字的句子都沒有可用的改寫，可以改用提供字義。".to_string());
            }
            WordSuggestion {
                interaction_id: mine
                    .iter()
                    .find_map(|p| rewritten.get(&p.id).map(|(_, id)| *id)),
                replacement: hints.get(&w.base).cloned(),
                places: mine.iter().map(|p| p.id.clone()).collect(),
                notes: word_notes,
                ..WordSuggestion::new(&w.base)
            }
        })
        .collect();
    Ok(Suggestions {
        action: ACTION_REPLACE.to_string(),
        status: "shown",
        message,
        interaction_id: tried.last_id,
        words,
        places: places
            .iter()
            .map(|p| PlaceSuggestion {
                place: p.clone(),
                rewritten: rewritten.get(&p.id).map(|(s, _)| s.clone()),
                interaction_id: rewritten.get(&p.id).map(|(_, id)| *id),
                problem: failed.get(&p.id).cloned(),
            })
            .collect(),
    })
}
