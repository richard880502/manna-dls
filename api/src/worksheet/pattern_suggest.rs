//! The two questions the home page asks before a 句型學習單 (#642): 「請 Manna 從文章挑」 patterns,
//! and the form, meaning and use of the pattern the teacher chose. Sentences said to be from the
//! article are looked up in it: what is not there word for word is dropped. The call itself
//! ([`call`], [`Spec`], [`Asked`]) is shared with the word suggestions ([`super::word_suggest`]).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::ai::whole_sentences;
use super::checks::pattern_rule::{as_sentence, rule_problems, use_sentence};
use super::checks::pattern_words::{fixed_words, in_order, Slot};
use super::checks::sheet_text::{english, same_sentence, tidy};
use super::material::Material;
use super::{PATTERN_CHARS, PATTERN_RULE_CHARS};
use crate::ai::schema::{obj, s_max, strings_max};
use crate::error::AppResult;
use crate::generation::{self, Checked};
use crate::teaching_context::{resolved_profile, track_label};
use crate::text::{clip_chars, collapse_ws, contains_cjk, one_line, or_none};
use crate::AppState;

pub const SUGGEST_KEY: &str = "pattern_suggestions";
pub const RULE_KEY: &str = "pattern_rule";
const TEMPERATURE: f32 = 0.2;
const MOST_PATTERNS: usize = 3;
const MOST_SENTENCES: usize = 3;
const MOST_ARTICLE: usize = 6;
const REASON_CHARS: usize = 30;

const MSG_NONE_FOUND: &str = "這篇文章找不到適合教的句型，請自己填。";
const MSG_SUGGEST_FAILED: &str = "Manna 這次沒有挑出句型，請自己填，或再試一次。";
const MSG_RULE_FAILED: &str = "Manna 這次沒有整理出來，請自己填。";
const MSG_TIMEOUT: &str = "Manna 沒有回應，請自己填，或再試一次。";
const MSG_DISABLED: &str = "這個環境沒有開啟 AI 協助，請自己填。";
pub const MSG_USE_TEXTBOOK: &str = "這篇文章裡沒有這個句型，會改用你貼的課本例句。";
pub const MSG_AI_EXAMPLES: &str = "這篇文章裡沒有這個句型，你也沒有貼課本例句，例句會由 AI 編寫。";

/// What a question about an article is about, the word suggestions' too.
pub struct Asked<'a> {
    pub teacher_id: i64,
    pub track: &'a str,
    pub material: &'a Material,
    pub class_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SuggestedPattern {
    pub pattern: String,
    /// Sentences of the article that use it.
    pub sentences: Vec<String>,
    pub reason_zh: String,
}

#[derive(Debug, Serialize)]
pub struct Suggestions {
    /// `shown` | `error` | `timeout` | `disabled` | `blocked`
    pub status: &'static str,
    pub message: Option<String>,
    pub patterns: Vec<SuggestedPattern>,
}

#[derive(Debug, Serialize, Default)]
pub struct Rule {
    pub status: &'static str,
    pub message: Option<String>,
    pub form: String,
    pub meaning: String,
    pub function: String,
    pub article_sentences: Vec<String>,
    pub in_article: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPattern {
    pattern: String,
    sentences: Vec<String>,
    reason_zh: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPatterns {
    patterns: Vec<RawPattern>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawRule {
    form: String,
    meaning: String,
    function: String,
    article_sentences: Vec<String>,
}

fn sentences_of(material: &Material) -> Vec<String> {
    material
        .paragraphs
        .iter()
        .flat_map(|p| whole_sentences(&p.text))
        .collect()
}

/// The article's own copy of each proposed sentence it really has, each once.
fn copied(proposed: &[String], article: &[String], most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in proposed {
        let p = tidy(p);
        if let Some(a) = article.iter().find(|a| same_sentence(a, &p)) {
            if out.len() < most && !out.contains(a) {
                out.push(a.clone());
            }
        }
    }
    out
}

fn evaluate_patterns(raw: &RawPatterns, article: &[String]) -> Checked<Vec<SuggestedPattern>> {
    let mut out: Vec<SuggestedPattern> = Vec::new();
    let mut problems = Vec::new();
    for p in &raw.patterns {
        let pattern = collapse_ws(&p.pattern);
        if pattern.chars().count() > PATTERN_CHARS
            || !pattern.chars().any(|c| c.is_ascii_alphabetic())
            || out.iter().any(|o| o.pattern.eq_ignore_ascii_case(&pattern))
        {
            continue;
        }
        let sentences = copied(&p.sentences, article, MOST_SENTENCES);
        if sentences.is_empty() {
            problems.push(format!(
                "{pattern}：sentences 要逐字抄課文裡的整句；沒有的句型不要列。"
            ));
            continue;
        }
        let reason = collapse_ws(&p.reason_zh);
        let reason = if contains_cjk(&reason) {
            clip_chars(&reason, REASON_CHARS)
        } else {
            problems.push(format!("{pattern}：reason_zh 要是 30 字以內的繁體中文。"));
            String::new()
        };
        if out.len() < MOST_PATTERNS {
            out.push(SuggestedPattern {
                pattern,
                sentences,
                reason_zh: reason,
            });
        }
    }
    Checked {
        // An empty list is an answer too: nothing in this text is worth teaching.
        output: (!out.is_empty() || raw.patterns.is_empty()).then_some(out),
        problems,
    }
}

/// One call. `Err`: (status, message, call).
pub(super) async fn call<R, T>(
    state: &AppState,
    asked: &Asked<'_>,
    spec: Spec,
    failed: &str,
    eval: impl Fn(&R) -> Checked<T> + Send + Sync,
) -> AppResult<Result<(T, i64), (&'static str, String, Option<i64>)>>
where
    R: serde::de::DeserializeOwned + Send,
    T: Send,
{
    let profile = resolved_profile(&state.db, asked.teacher_id, asked.class_id, "").await?;
    let mut vars = spec.vars;
    vars.extend([
        ("school_track", track_label(asked.track).to_string()),
        (
            "class_profile",
            crate::class_start::for_prompt(&profile.text),
        ),
        ("passage_numbered", asked.material.marked()),
    ]);
    let call = generation::Call {
        key: spec.key,
        scaffold: spec.scaffold,
        schema_name: spec.key,
        schema: spec.schema,
        vars,
        required: vec![("class_profile", "班級特性")],
        redact: vec![
            ("passage_numbered", spec.passage_label),
            ("candidates", "由教材衍生的內容"),
            ("textbook_examples", "由教材衍生的內容"),
        ],
        fake_context: spec.fake_context,
        max_tokens: spec.max_tokens,
        temperature: TEMPERATURE,
        snapshot: serde_json::Map::from_iter([("class_context".to_string(), profile.snapshot())]),
        ..Default::default()
    };
    let result = generation::call_in(
        state,
        asked.teacher_id,
        (None, None),
        call,
        |_| Vec::new(),
        |raw: &R| eval(raw),
        |_| async { Ok(()) },
    )
    .await?;
    Ok(result.map_err(|f| {
        let (status, message) = match f.status {
            "timeout" => ("timeout", MSG_TIMEOUT.to_string()),
            "disabled" => ("disabled", MSG_DISABLED.to_string()),
            "error" if f.kind != crate::ai::ErrorKind::Other => {
                ("error", f.kind.message("").to_string())
            }
            "error" => ("error", failed.to_string()),
            _ => ("blocked", failed.to_string()),
        };
        (status, message, f.interaction_id)
    }))
}

/// What differs between the questions.
pub(super) struct Spec {
    pub(super) key: &'static str,
    pub(super) scaffold: &'static str,
    pub(super) schema: Value,
    pub(super) vars: HashMap<&'static str, String>,
    /// What the logged copy calls the article.
    pub(super) passage_label: &'static str,
    pub(super) fake_context: Value,
    pub(super) max_tokens: u32,
}

const PASSAGE_LABEL: &str = "句型學習單的教材";

/// The suggestions and the call that made them.
pub async fn suggest(
    state: &AppState,
    asked: &Asked<'_>,
    request: &str,
) -> AppResult<(Suggestions, Option<i64>)> {
    let article = sentences_of(asked.material);
    let entry = obj(vec![
        ("pattern", s_max(PATTERN_CHARS)),
        ("sentences", strings_max(MOST_SENTENCES, 400)),
        ("reason_zh", s_max(REASON_CHARS)),
    ]);
    let spec = Spec {
        key: SUGGEST_KEY,
        scaffold: "SC-PATTERN-SUGGEST",
        schema: obj(vec![(
            "patterns",
            json!({ "type": "array", "items": entry, "maxItems": MOST_PATTERNS }),
        )]),
        vars: HashMap::from([("teacher_request", request.to_string())]),
        passage_label: PASSAGE_LABEL,
        fake_context: json!({ "task": SUGGEST_KEY, "sentences": article }),
        max_tokens: 1500,
    };
    let result = call(
        state,
        asked,
        spec,
        MSG_SUGGEST_FAILED,
        |raw: &RawPatterns| evaluate_patterns(raw, &article),
    )
    .await?;
    Ok(match result {
        Ok((patterns, id)) => {
            let message = patterns.is_empty().then(|| MSG_NONE_FOUND.to_string());
            let shown = Suggestions {
                status: "shown",
                message,
                patterns,
            };
            (shown, Some(id))
        }
        Err((status, message, id)) => {
            let failed = Suggestions {
                status,
                message: Some(message),
                patterns: Vec::new(),
            };
            (failed, id)
        }
    })
}

/// A field of the rule within its limit: the whole sentences that fit, else the first one cut at
/// a word.
fn fit(text: &str) -> String {
    let mut out = String::new();
    for s in whole_sentences(text) {
        let longer = format!("{out} {s}").trim_start().to_string();
        if longer.chars().count() > PATTERN_RULE_CHARS {
            break;
        }
        out = longer;
    }
    if out.is_empty() {
        let cut = one_line(text, PATTERN_RULE_CHARS - 1);
        out = as_sentence(
            cut.rsplit_once(' ')
                .map_or(cut.as_str(), |(whole, _)| whole),
        );
    }
    out
}

/// The rule as the teacher sees it: full sentences, also where the model's fall short.
fn evaluate_rule(raw: &RawRule, article: &[String], fixed: &[Slot]) -> Checked<Rule> {
    let line = |text: &str| english(text, 50);
    let (Some(form), Some(meaning), Some(function)) =
        (line(&raw.form), line(&raw.meaning), line(&raw.function))
    else {
        return Checked {
            output: None,
            problems: vec!["form、meaning、function 各要一段簡單的英文。".to_string()],
        };
    };
    Checked {
        problems: rule_problems(&form, &meaning, &function),
        output: Some(Rule {
            status: "shown",
            message: None,
            form: fit(&as_sentence(&form)),
            meaning: fit(&as_sentence(&meaning)),
            function: fit(&use_sentence(&function)),
            // With fixed words, a copied sentence without them does not use the pattern.
            article_sentences: copied(&raw.article_sentences, article, MOST_ARTICLE)
                .into_iter()
                .filter(|s| in_order(s, fixed))
                .collect(),
            in_article: false,
        }),
    }
}

/// The pattern's rule for the teacher to confirm, and the call that wrote it.
pub async fn rule(
    state: &AppState,
    asked: &Asked<'_>,
    pattern: &str,
    textbook: &[String],
) -> AppResult<(Rule, Option<i64>)> {
    let article = sentences_of(asked.material);
    let fixed = fixed_words(pattern);
    let spec = Spec {
        key: RULE_KEY,
        scaffold: "SC-PATTERN-RULE",
        schema: obj(vec![
            ("form", s_max(PATTERN_RULE_CHARS)),
            ("meaning", s_max(PATTERN_RULE_CHARS)),
            ("function", s_max(PATTERN_RULE_CHARS)),
            ("article_sentences", strings_max(MOST_ARTICLE, 400)),
        ]),
        vars: HashMap::from([
            ("pattern", pattern.to_string()),
            ("textbook_examples", or_none(&textbook.join("\n"))),
        ]),
        passage_label: PASSAGE_LABEL,
        fake_context: json!({
            "task": RULE_KEY, "pattern": pattern, "fixed": fixed, "sentences": article,
        }),
        max_tokens: 1500,
    };
    let eval = |raw: &RawRule| evaluate_rule(raw, &article, &fixed);
    let result = call(state, asked, spec, MSG_RULE_FAILED, eval).await?;
    Ok(match result {
        Ok((mut rule, id)) => {
            rule.in_article = !rule.article_sentences.is_empty();
            if !rule.in_article {
                let message = if textbook.is_empty() {
                    MSG_AI_EXAMPLES
                } else {
                    MSG_USE_TEXTBOOK
                };
                rule.message = Some(message.to_string());
            }
            (rule, Some(id))
        }
        Err((status, message, id)) => {
            let failed = Rule {
                status,
                message: Some(message),
                ..Rule::default()
            };
            (failed, id)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_that_stays_short_of_sentences_is_mended() {
        let raw = RawRule {
            form: "so + adjective + that".to_string(),
            meaning: "one thing is very strong, with a result".to_string(),
            function: "say what happens".to_string(),
            article_sentences: Vec::new(),
        };
        let got = evaluate_rule(&raw, &[], &[]);
        assert_eq!(got.problems.len(), 4, "{:?}", got.problems);
        let rule = got.output.unwrap();
        assert_eq!(rule.form, "So + adjective + that.");
        assert_eq!(rule.meaning, "One thing is very strong, with a result.");
        assert_eq!(rule.function, "We use this pattern to say what happens.");
    }

    #[test]
    fn a_field_over_the_limit_keeps_whole_sentences() {
        let first = "We use this pattern to say what happens.";
        let kept = fit(&format!("{first} {}", "It goes on. ".repeat(20)));
        assert!(
            kept.starts_with(first) && kept.ends_with("goes on."),
            "{kept}"
        );
        let cut = fit(&format!("We say {}end.", "word ".repeat(60)));
        assert!(cut.ends_with(" word."), "{cut}");
        for text in [kept, cut] {
            assert!(text.chars().count() <= PATTERN_RULE_CHARS, "{text}");
        }
    }
}
