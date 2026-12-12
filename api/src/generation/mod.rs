//! Checked structured generation with one repair attempt and a usable-output fallback.
//!
//! Features supply required-context rules and content validators. This runner owns
//! prompt rendering/redaction, attempt tracing, repair requests and progress updates.
//! [`prepare`] and [`Prepared::attempt`] are the single traced attempt underneath [`call_in`],
//! for a feature whose policy differs (one call only, or merging the two attempts).

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};

use self::attempt::{attempt, finish_failure, finish_output, set_final, Attempt, Failure};
use crate::ai::pipeline::{InteractionMeta, Links};
use crate::ai::{ErrorKind, LlmRequest, ProviderError};
use crate::audit::scaffold_id;
use crate::checks::{self as base_checks, CheckResult, Eval};
use crate::error::AppResult;
use crate::progress::{self, Tracker};
use crate::prompts::{self, latest_required as prompt, Rendered};
use crate::text::clip_chars;
use crate::AppState;

pub(crate) mod attempt;

const RETRY_TEMPERATURE_STEP: f32 = 0.4;
pub(crate) const MSG_UNREADABLE: &str =
    "Manna 這次沒有交出可以用的內容（輸出不完整或沒有通過檢查）。請按「再試一次」。";
pub(crate) const MSG_TIMEOUT: &str = "AI 目前沒有回應，這次沒有完成。請稍後按「再試一次」。";
pub(crate) const MSG_ERROR: &str = "AI 暫時無法使用，這次沒有完成。請稍後按「再試一次」。";
pub(crate) const MSG_DISABLED: &str = "這個環境沒有開啟 AI 協助。";

/// The name of the check result that sums up a validator's problems, unless the call names
/// its own ([`Call::check_name`]).
const CHECK_NAME: &str = "checks";

// ---------------------------------------------------------------- one model call, retried once

#[derive(Default)]
pub(crate) struct Call {
    pub(crate) key: &'static str,
    pub(crate) scaffold: &'static str,
    pub(crate) schema_name: &'static str,
    pub(crate) schema: Value,
    pub(crate) vars: HashMap<&'static str, String>,
    /// Placeholders that must reach the model even with a prompt version that lacks them.
    pub(crate) required: Vec<(&'static str, &'static str)>,
    /// Variables logged only as their length and a hash.
    pub(crate) redact: Vec<(&'static str, &'static str)>,
    pub(crate) fake_context: Value,
    pub(crate) max_tokens: u32,
    /// The first attempt's temperature (the retry adds 0.4).
    pub(crate) temperature: f32,
    /// Merged at the top of every attempt's input snapshot (ids, never text): the 備課 calls log
    /// `{"prep": …}` ([`prep_snapshot`]).
    pub(crate) snapshot: Map<String, Value>,
    /// The name of the check result that sums up the problems of a validator that reports no
    /// results of its own (`checks` when `None`).
    pub(crate) check_name: Option<&'static str>,
    /// The step of a run's progress the call is (its retry is said there as 「重試中」).
    pub(crate) progress: Option<(Arc<Tracker>, &'static str)>,
    /// Pictures the teacher attached; sent after the user message's text.
    pub(crate) images: Vec<crate::ai::LlmImage>,
    /// The worksheet, 備課 turn and proposal every attempt is logged with.
    pub(crate) links: Links,
}

/// The snapshot of a 備課 call: its trace under `"prep"`.
pub(crate) fn prep_snapshot(trace: Value) -> Map<String, Value> {
    Map::from_iter([("prep".to_string(), trace)])
}

/// The output of an attempt after the server's checks: what can be used, and what to tell the
/// model in the retry. A validator with results of its own returns an [`Eval`] instead.
pub(crate) struct Checked<T> {
    pub(crate) output: Option<T>,
    pub(crate) problems: Vec<String>,
}

impl<T> From<Checked<T>> for Eval<T> {
    /// No results of its own: the runner records the problems as one check.
    fn from(c: Checked<T>) -> Self {
        Eval {
            output: c.output,
            results: Vec::new(),
            problems: c.problems,
            repairs: Vec::new(),
        }
    }
}

/// What happens around the attempts, for [`call`]'s `on_attempt` hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Attempted {
    /// The first attempt answered (well or not); its row.
    First(i64),
    /// The repair attempt is about to be sent.
    Retrying,
}

/// The hook of a call that does nothing around its attempts.
pub(crate) async fn nothing(_: Attempted) -> AppResult<()> {
    Ok(())
}

/// Why a checked call ended without a usable output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CallFailure {
    /// `disabled` | `timeout` | `error` | `blocked`, as an `AiResult.status`.
    pub(crate) status: &'static str,
    /// The provider error's kind (quota, rate limit) when `status` is `error`.
    pub(crate) kind: ErrorKind,
    /// The row of the last attempt (none when nothing was sent).
    pub(crate) interaction_id: Option<i64>,
}

impl CallFailure {
    fn new(status: &'static str, interaction_id: Option<i64>) -> Self {
        let kind = ErrorKind::Other;
        Self {
            status,
            kind,
            interaction_id,
        }
    }

    /// What the teacher is told.
    pub(crate) fn message(&self) -> &'static str {
        match self.status {
            "disabled" => MSG_DISABLED,
            "timeout" => MSG_TIMEOUT,
            "error" => self.kind.message(MSG_ERROR),
            _ => MSG_UNREADABLE,
        }
    }

    pub(crate) fn into_message(self) -> String {
        self.message().to_string()
    }
}

/// The note appended to the user message of the repair attempt: what the first attempt got
/// wrong (at most 12 problems of at most 300 characters each). `ask` follows 「完整的 JSON」.
pub(crate) fn repair_note(problems: &[String], ask: &str) -> String {
    format!(
        "\n\n【重要：這是第二次請求】上一次的輸出沒有通過平台的檢查。請修正下列問題後，重新輸出完整的 JSON{ask}：\n{}",
        problems
            .iter()
            .take(12)
            .map(|p| format!("- {}", clip_chars(p, 300)))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// One call and, when the output ran away, could not be read or has problems, one retry with
/// a higher temperature and the problems listed. The retry's usable output wins; when it has
/// none, the first attempt's usable output (if any) is used. `Ok(Err(failure))`: nothing usable.
pub(crate) async fn call<R, T, E, F>(
    state: &AppState,
    teacher_id: i64,
    c: Call,
    context_requirements: impl FnOnce(&prompts::PromptVersion) -> Vec<(&'static str, &'static str)>,
    check: impl Fn(&R) -> E,
    on_attempt: impl Fn(Attempted) -> F,
) -> AppResult<Result<(T, i64), CallFailure>>
where
    R: DeserializeOwned,
    E: Into<Eval<T>>,
    F: Future<Output = AppResult<()>>,
{
    call_in(
        state,
        teacher_id,
        (None, None),
        c,
        context_requirements,
        check,
        on_attempt,
    )
    .await
}

/// [`call`] for work that belongs to a unit and lesson (the 課例 SOP steps): `scope` is
/// `(unit_id, lesson_id)` of the logged interactions.
pub(crate) async fn call_in<R, T, E, F>(
    state: &AppState,
    teacher_id: i64,
    scope: (Option<i64>, Option<i64>),
    c: Call,
    context_requirements: impl FnOnce(&prompts::PromptVersion) -> Vec<(&'static str, &'static str)>,
    check: impl Fn(&R) -> E,
    on_attempt: impl Fn(Attempted) -> F,
) -> AppResult<Result<(T, i64), CallFailure>>
where
    R: DeserializeOwned,
    E: Into<Eval<T>>,
    F: Future<Output = AppResult<()>>,
{
    // Keep all attempts of this generation on the same model. `pinned` preserves an
    // enclosing job's pin, and otherwise snapshots the settings at this entry point.
    state
        .ai
        .pinned(async move {
            let db = &state.db;
            if !state.ai.enabled() {
                return Ok(Err(CallFailure::new("disabled", None)));
            }
            let p = prepare(state, teacher_id, scope, c, context_requirements).await?;
            let mut retry_of: Option<i64> = None;
            let mut note = String::new();
            let mut first: Option<(T, i64, Value)> = None;
            for attempt_no in 1..=2 {
                if attempt_no == 2 {
                    if let Some((tracker, key)) = &p.call.progress {
                        tracker.note(key, Some(progress::NOTE_RETRY)).await;
                    }
                    on_attempt(Attempted::Retrying).await?;
                }
                let a = p.attempt(attempt_no, &note, retry_of).await?;
                if attempt_no == 1 {
                    on_attempt(Attempted::First(a.id)).await?;
                }
                retry_of = Some(a.id);
                let problems: Vec<String> = match &a.response {
                    Ok(resp) => match serde_json::from_value::<R>(resp.json.clone()) {
                        Ok(raw) => {
                            let checked = p.judge(check(&raw).into());
                            match checked.output {
                                // A usable output from the retry is what the teacher gets, problems and
                                // all (the parts that failed were taken out by the check).
                                Some(output) if checked.passed || attempt_no == 2 => {
                                    finish_output(db, &a, resp, "shown", checked.kept).await?;
                                    return Ok(Ok((output, a.id)));
                                }
                                Some(output) => {
                                    finish_output(db, &a, resp, "blocked", checked.report).await?;
                                    first = Some((output, a.id, checked.kept));
                                }
                                None => {
                                    finish_output(db, &a, resp, "blocked", checked.report).await?;
                                }
                            }
                            if checked.problems.is_empty() {
                                vec!["上一次沒有交出可用的內容。".to_string()]
                            } else {
                                checked.problems
                            }
                        }
                        Err(e) => {
                            let report =
                                base_checks::report(&[CheckResult::fail("schema", e.to_string())]);
                            finish_output(db, &a, resp, "blocked", report).await?;
                            vec!["上一次的輸出不符合指定的 JSON 格式。".to_string()]
                        }
                    },
                    Err(e) => match finish_failure(db, a.id, a.latency_ms, e).await? {
                        // The retry did not answer: what was usable in the first attempt is kept.
                        Failure::Timeout | Failure::Error(_) if first.is_some() => break,
                        Failure::Timeout => {
                            return Ok(Err(CallFailure::new("timeout", Some(a.id))))
                        }
                        Failure::Error(_) if matches!(e, ProviderError::Disabled) => {
                            return Ok(Err(CallFailure::new("disabled", Some(a.id))))
                        }
                        Failure::Error(kind) => {
                            let failure = CallFailure::new("error", Some(a.id));
                            return Ok(Err(CallFailure { kind, ..failure }));
                        }
                        Failure::Retryable => vec!["上一次沒有交出完整的輸出。".to_string()],
                    },
                };
                note = repair_note(&problems, "");
            }
            if let Some((output, id, report)) = first {
                set_final(db, id, "shown", report).await?;
                return Ok(Ok((output, id)));
            }
            Ok(Err(CallFailure::new("blocked", retry_of)))
        })
        .await
}

// ---------------------------------------------------------------- the single traced attempt

/// A call with its prompt rendered (and the logged copy redacted), ready for its attempts.
/// Made by [`prepare`]; an attempt is [`Prepared::attempt`]. Run it inside `state.ai.pinned`
/// (as [`call_in`] does) so every attempt goes to the same model.
pub(crate) struct Prepared<'a> {
    state: &'a AppState,
    pub(crate) call: Call,
    pub(crate) meta: InteractionMeta,
    pub(crate) rendered: Rendered,
    version_no: i32,
}

/// What a validator said about one output, ready to record ([`Prepared::judge`]).
pub(crate) struct Judged<T> {
    pub(crate) output: Option<T>,
    /// Every check passed (the schema, then the validator's results or its summed problems).
    pub(crate) passed: bool,
    pub(crate) report: Value,
    /// The report of an output that is kept (shown, or fallen back on): with what the code
    /// repaired, when the validator reports its own results.
    pub(crate) kept: Value,
    pub(crate) problems: Vec<String>,
}

/// Loads the call's prompt, renders it (and the logged copy, without the redacted variables)
/// and makes the row metadata every attempt is logged with.
pub(crate) async fn prepare<'a>(
    state: &'a AppState,
    teacher_id: i64,
    scope: (Option<i64>, Option<i64>),
    call: Call,
    context_requirements: impl FnOnce(&prompts::PromptVersion) -> Vec<(&'static str, &'static str)>,
) -> AppResult<Prepared<'a>> {
    let db = &state.db;
    let prompt = prompt(db, call.key).await?;
    let mut required = call.required.clone();
    required.extend(context_requirements(&prompt));
    let rendered = prompts::render_logged(&prompt, &call.vars, &required, &call.redact);
    let meta = InteractionMeta {
        teacher_id,
        module: call.key,
        unit_id: scope.0,
        lesson_id: scope.1,
        scaffold_id: scaffold_id(db, call.scaffold).await?,
        prompt_version_id: Some(prompt.id),
        links: call.links,
    };
    Ok(Prepared {
        state,
        call,
        meta,
        rendered,
        version_no: prompt.version_no,
    })
}

impl Prepared<'_> {
    /// The temperature of attempt `no` (the retry adds 0.4).
    pub(crate) fn temperature(&self, no: i32) -> f32 {
        self.call.temperature + RETRY_TEMPERATURE_STEP * (no - 1) as f32
    }

    /// What attempt `no` is logged with: the redacted inputs and prompt (the user message with
    /// the repair `note`), the call's own keys, the request, and for a retry what it repairs.
    pub(crate) fn snapshot(&self, no: i32, note: &str, retry_of: Option<i64>) -> Value {
        let r = &self.rendered;
        let mut snapshot = json!({
            "inputs": r.logged_vars,
            "prompt": { "key": self.call.key, "version_no": self.version_no,
                        "system": r.logged_system, "user": format!("{}{note}", r.logged_user) },
            "schema": self.call.schema_name,
            "request": { "temperature": self.temperature(no), "max_tokens": self.call.max_tokens },
            "retry_of": retry_of,
        });
        for (key, value) in &self.call.snapshot {
            snapshot[key] = value.clone();
        }
        if !note.is_empty() {
            snapshot["repair_note"] = json!(note);
        }
        snapshot
    }

    /// Attempt `no`, with the repair `note` added to the user message (empty for the first),
    /// traced as a retry of `retry_of`. The caller closes its row from the response.
    pub(crate) async fn attempt(
        &self,
        no: i32,
        note: &str,
        retry_of: Option<i64>,
    ) -> AppResult<Attempt> {
        let c = &self.call;
        let req = LlmRequest::new(
            self.rendered.system.clone(),
            format!("{}{note}", self.rendered.user),
            c.schema_name,
            c.schema.clone(),
            c.fake_context.clone(),
        )
        .attempt(no)
        .max_tokens(c.max_tokens)
        .temperature(self.temperature(no))
        .images(c.images.clone());
        let snapshot = self.snapshot(no, note, retry_of);
        attempt(self.state, &self.meta, &snapshot, &req, retry_of).await
    }

    /// Records a validator's verdict on one parsed output: the schema passed, then its own
    /// results, or (a validator without results) its problems as one check.
    pub(crate) fn judge<T>(&self, eval: Eval<T>) -> Judged<T> {
        let mut results = vec![CheckResult::pass("schema")];
        let own = !eval.results.is_empty();
        if own {
            results.extend(eval.results);
        } else {
            results.push(CheckResult::from_problems(
                self.call.check_name.unwrap_or(CHECK_NAME),
                &eval.problems,
            ));
        }
        let report = base_checks::report(&results);
        Judged {
            output: eval.output,
            passed: base_checks::all_passed(&results),
            kept: if own {
                self::attempt::report_with(&results, json!(eval.repairs))
            } else {
                report.clone()
            },
            report,
            problems: eval.problems,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_tells_the_teacher_what_happened() {
        let said = |status, kind| {
            CallFailure {
                status,
                kind,
                interaction_id: None,
            }
            .message()
        };
        assert_eq!(said("disabled", ErrorKind::Other), MSG_DISABLED);
        assert_eq!(said("timeout", ErrorKind::Other), MSG_TIMEOUT);
        assert_eq!(said("error", ErrorKind::Other), MSG_ERROR);
        assert_eq!(
            said("error", ErrorKind::Quota),
            crate::ai::pipeline::MSG_QUOTA
        );
        assert_eq!(said("blocked", ErrorKind::Other), MSG_UNREADABLE);
        let note = repair_note(
            &(1..=14).map(|i| format!("問題 {i}")).collect::<Vec<_>>(),
            "",
        );
        assert!(note.starts_with("\n\n【重要：這是第二次請求】"));
        assert!(note.contains("- 問題 12") && !note.contains("- 問題 13"));
    }
}
