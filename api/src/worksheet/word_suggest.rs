//! 「請 Manna 從文章挑」 (#642): the words of a text worth teaching. The code finds the
//! candidates and their levels with the 大考中心 list; the model only picks among them and says
//! why.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::ai::{key_word_candidates, whole_sentences};
use super::checks::Candidate;
use super::key_vocab::resolve_pos;
use super::material::Material;
use super::words::POS_SET;
use crate::ai::schema::{enum_of, obj, s_max};
use crate::checks::Eval;
use crate::error::AppResult;
use crate::generation;
use crate::teaching_context::{resolved_profile, track_label};
use crate::text::{clip_chars, collapse_ws, contains_cjk};
use crate::AppState;

pub const KEY: &str = "word_suggestions";
const SCAFFOLD: &str = "SC-WORD-SUGGEST";
const MAX_TOKENS: u32 = 1500;
const TEMPERATURE: f32 = 0.2;
const FEWEST: usize = 5;
const MOST: usize = 8;
const REASON_CHARS: usize = 30;

const MSG_NONE_FOUND: &str = "這篇文章找不到適合教的字，請自己填。";
const MSG_FAILED: &str = "Manna 這次沒有挑出字，請自己填，或再試一次。";
const MSG_TIMEOUT: &str = "Manna 沒有回應，請自己填，或再試一次。";
const MSG_DISABLED: &str = "這個環境沒有開啟 AI 協助，請自己填。";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SuggestedWord {
    pub word: String,
    pub level: Option<u8>,
    pub pos: String,
    /// The sentence of the text the word appears in.
    pub sentence: String,
    pub reason_zh: String,
}

#[derive(Debug, Serialize)]
pub struct Suggestions {
    /// `shown` | `error` | `timeout` | `disabled` | `blocked`
    pub status: &'static str,
    pub message: Option<String>,
    pub words: Vec<SuggestedWord>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPick {
    word: String,
    pos: String,
    reason_zh: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPicks {
    words: Vec<RawPick>,
}

fn suggestion(c: &Candidate, pos: &str, reason_zh: String) -> SuggestedWord {
    SuggestedWord {
        word: c.word.clone(),
        level: c.level,
        pos: resolve_pos(pos, &c.pos),
        sentence: c.sentence.clone(),
        reason_zh,
    }
}

fn schema(candidates: &[Candidate]) -> Value {
    let words: Vec<&str> = candidates.iter().map(|c| c.word.as_str()).collect();
    let entry = obj(vec![
        ("word", enum_of(&words)),
        ("pos", enum_of(&POS_SET)),
        ("reason_zh", s_max(REASON_CHARS)),
    ]);
    obj(vec![(
        "words",
        json!({ "type": "array", "items": entry, "minItems": FEWEST, "maxItems": MOST }),
    )])
}

/// The picks that are candidates, each once, at most [`MOST`].
fn evaluate(raw: &RawPicks, candidates: &[Candidate]) -> Eval<Vec<SuggestedWord>> {
    let mut out: Vec<SuggestedWord> = Vec::new();
    let mut problems = Vec::new();
    for pick in &raw.words {
        let Some(c) = candidates
            .iter()
            .find(|c| c.word.eq_ignore_ascii_case(pick.word.trim()))
        else {
            problems.push("只能挑候選字。".to_string());
            continue;
        };
        if out.len() == MOST || out.iter().any(|w| w.word == c.word) {
            continue;
        }
        let reason = collapse_ws(&pick.reason_zh);
        if !contains_cjk(&reason) || reason.chars().count() > REASON_CHARS {
            problems.push(format!("{}：reason_zh 要是 30 字以內的繁體中文。", c.word));
        }
        let reason = if contains_cjk(&reason) {
            clip_chars(&reason, REASON_CHARS)
        } else {
            String::new()
        };
        out.push(suggestion(c, &pick.pos, reason));
    }
    if out.len() < FEWEST {
        problems.push(format!("要挑 {FEWEST} 到 {MOST} 個不同的字。"));
    }
    Eval {
        output: (!out.is_empty()).then_some(out),
        results: Vec::new(),
        problems,
        repairs: Vec::new(),
    }
}

/// The suggestions and the call that made them (`None`: no model was needed).
pub async fn suggest(
    state: &AppState,
    teacher_id: i64,
    track: &str,
    material: &Material,
    class_id: Option<i64>,
    request: &str,
) -> AppResult<(Suggestions, Option<i64>)> {
    let paragraphs: Vec<String> = material.paragraphs.iter().map(|p| p.text.clone()).collect();
    let lexicon = crate::vocabulary::active(state).await?;
    let (mut candidates, _) = key_word_candidates(&paragraphs, lexicon.as_deref(), &[]);
    // The sentence shown to the teacher is a whole one.
    for c in &mut candidates {
        let whole = usize::try_from(c.paragraph_no - 1)
            .ok()
            .and_then(|i| paragraphs.get(i))
            .and_then(|p| {
                whole_sentences(p)
                    .into_iter()
                    .find(|s| s.contains(c.sentence.as_str()))
            });
        if let Some(whole) = whole {
            c.sentence = whole;
        }
    }
    let shown = |words: Vec<SuggestedWord>, message: Option<&str>| Suggestions {
        status: "shown",
        message: message.map(str::to_string),
        words,
    };
    if candidates.is_empty() {
        return Ok((shown(Vec::new(), Some(MSG_NONE_FOUND)), None));
    }
    // Too few to choose from: all of them.
    if candidates.len() < FEWEST {
        let all = candidates
            .iter()
            .map(|c| suggestion(c, "", String::new()))
            .collect();
        return Ok((shown(all, None), None));
    }
    let profile = resolved_profile(&state.db, teacher_id, class_id, "").await?;
    let listed = candidates
        .iter()
        .map(|c| {
            let level = c
                .level
                .map(|l| format!("（大考中心第 {l} 級）"))
                .unwrap_or_default();
            format!("- {}{level}：{}", c.word, c.sentence)
        })
        .collect::<Vec<_>>()
        .join("\n");
    let vars = HashMap::from([
        ("school_track", track_label(track).to_string()),
        (
            "class_profile",
            crate::class_start::for_prompt(&profile.text),
        ),
        ("teacher_request", request.to_string()),
        ("passage_numbered", material.marked()),
        ("candidates", listed),
    ]);
    let spec = generation::Call {
        key: KEY,
        scaffold: SCAFFOLD,
        schema_name: KEY,
        schema: schema(&candidates),
        vars,
        required: vec![("class_profile", "班級特性")],
        redact: vec![
            ("passage_numbered", "挑字的教材"),
            ("candidates", "由教材衍生的內容"),
        ],
        fake_context: json!({
            "task": KEY,
            "candidates": candidates.iter().map(|c| c.word.as_str()).collect::<Vec<_>>(),
            "paragraphs": paragraphs,
        }),
        max_tokens: MAX_TOKENS,
        temperature: TEMPERATURE,
        snapshot: serde_json::Map::from_iter([("class_context".to_string(), profile.snapshot())]),
        ..Default::default()
    };
    let result = generation::call_in(
        state,
        teacher_id,
        (None, None),
        spec,
        |_| Vec::new(),
        |raw: &RawPicks| evaluate(raw, &candidates),
        |_| async { Ok(()) },
    )
    .await?;
    Ok(match result {
        Ok((words, id)) => (shown(words, None), Some(id)),
        Err(f) => {
            let (status, message) = match f.status {
                "timeout" => ("timeout", MSG_TIMEOUT.to_string()),
                "disabled" => ("disabled", MSG_DISABLED.to_string()),
                "error" if f.kind != crate::ai::ErrorKind::Other => {
                    ("error", f.kind.message("").to_string())
                }
                "error" => ("error", MSG_FAILED.to_string()),
                _ => ("blocked", MSG_FAILED.to_string()),
            };
            let failed = Suggestions {
                status,
                message: Some(message),
                words: Vec::new(),
            };
            (failed, f.interaction_id)
        }
    })
}
