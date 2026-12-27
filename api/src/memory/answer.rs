//! What the model answers about habits (`teacher_memory_extract`), and what the server accepts of
//! it: a list, each habit judged on its own (docs/TEACHER_MEMORY.md).
// Drafted with meta-models/Muse-Glimmer-1.5-30B.
use serde::Deserialize;
use serde_json::{json, Value};

use super::{canonical, scope, statement, Memory, CUSTOM, KINDS, VALUES};

pub const MAX_HABITS: usize = 10;
/// Why nothing (or not everything) in the text is a habit.
pub const REASONS: &[&str] = &[
    "none",
    "one_time",
    "personal_information",
    "not_teaching_preference",
    "unclear",
    "other",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    pub kind: String,
    pub value: String,
    pub statement: String,
    pub scope: Option<String>,
    pub replaces_id: Option<i64>,
}

/// What the server makes of one answer.
#[derive(Debug)]
pub struct Reading {
    /// The habits that may be offered to the teacher, in the order she said them.
    pub habits: Vec<Proposed>,
    /// Closed codes of why something was left out, without repeats, in order.
    pub reasons: Vec<&'static str>,
    /// Something was left out because it holds personal information.
    pub personal: bool,
    /// What the interaction log keeps: closed codes, ids, lengths, and only sentences that passed
    /// `statement::check`.
    pub output: Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    habits: Vec<Habit>,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Habit {
    kind: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    statement: String,
    #[serde(default)]
    scope: String,
    replaces_id: Option<i64>,
}

pub(crate) fn schema() -> Value {
    let mut kinds: Vec<&str> = KINDS.to_vec();
    kinds.push(CUSTOM);
    let mut values: Vec<&str> = VALUES.to_vec();
    values.push("");
    let mut scopes = scope::codes();
    scopes.push("none");
    json!({"type": "object", "additionalProperties": false,
        "properties": {
            "habits": {"type": "array", "maxItems": MAX_HABITS, "items": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "kind": {"type": "string", "enum": kinds},
                    "value": {"type": "string", "enum": values},
                    "statement": {"type": "string", "maxLength": statement::MAX_CHARS},
                    "scope": {"type": "string", "enum": scopes},
                    "replaces_id": {"type": ["integer", "null"]},
                },
                "required": ["kind", "value", "statement", "scope", "replaces_id"],
            }},
            "reason": {"type": "string", "enum": REASONS},
        },
        "required": ["habits", "reason"]})
}

fn push_reason(reasons: &mut Vec<&'static str>, code: &'static str) {
    if !reasons.contains(&code) {
        reasons.push(code);
    }
}

/// `None` when the answer is outside the schema or a closed vocabulary: nothing of it is stored.
pub fn read(answer: Value, active: &[Memory]) -> Option<Reading> {
    let answer: Answer = serde_json::from_value(answer).ok()?;
    if answer.habits.len() > MAX_HABITS {
        return None;
    }
    if !answer.reason.is_empty() && !REASONS.contains(&answer.reason.as_str()) {
        return None;
    }
    for h in &answer.habits {
        let custom = h.kind == CUSTOM;
        if !custom && !KINDS.contains(&h.kind.as_str()) {
            return None;
        }
        if !custom && !VALUES.contains(&h.value.as_str()) {
            return None;
        }
        if custom && !h.value.is_empty() {
            return None;
        }
        if !h.scope.is_empty() && h.scope != "none" && !scope::is_scope(&h.scope) {
            return None;
        }
    }

    let mut habits: Vec<Proposed> = Vec::new();
    let mut reasons: Vec<&'static str> = Vec::new();
    let mut personal = answer.reason == "personal_information";

    for h in &answer.habits {
        if h.kind == CUSTOM {
            let mut ok = true;
            if !scope::is_scope(&h.scope) {
                push_reason(&mut reasons, "scope_not_allowed");
                ok = false;
            }
            let checked = statement::check(&h.statement);
            if let Err(code) = &checked {
                if *code == "statement_personal_information" {
                    personal = true;
                }
                push_reason(&mut reasons, code);
                ok = false;
            }
            if !ok {
                continue;
            }
            let text = checked.ok()?;
            // Duplicates of an earlier kept habit add no reason.
            if habits.iter().any(|p| {
                p.kind == CUSTOM
                    && p.statement == text
                    && p.scope.as_deref() == Some(h.scope.as_str())
            }) {
                continue;
            }
            let mut replaces_id = match h.replaces_id {
                Some(id) if active.iter().any(|m| m.id == id && m.is_custom()) => Some(id),
                _ => None,
            };
            // A second custom habit naming the same id loses it.
            if replaces_id.is_some() && habits.iter().any(|p| p.replaces_id == replaces_id) {
                replaces_id = None;
            }
            habits.push(Proposed {
                kind: CUSTOM.into(),
                value: text.clone(),
                statement: text,
                scope: Some(h.scope.clone()),
                replaces_id,
            });
        } else {
            let Some(text) = canonical(&h.kind, &h.value) else {
                push_reason(&mut reasons, "value_not_allowed_for_kind");
                continue;
            };
            // Only the later habit of a closed kind stays, in its place.
            habits.retain(|p| p.kind != h.kind);
            habits.push(Proposed {
                kind: h.kind.clone(),
                value: h.value.clone(),
                statement: text,
                scope: None,
                replaces_id: active.iter().find(|m| m.kind == h.kind).map(|m| m.id),
            });
        }
    }

    if answer.habits.is_empty() {
        reasons = if answer.reason == "one_time" {
            vec!["not_persistent"]
        } else {
            vec!["unsupported"]
        };
    } else if matches!(
        answer.reason.as_str(),
        "not_teaching_preference" | "unclear" | "other"
    ) {
        // The model left something out: the teacher is told, or she would think it was kept.
        push_reason(&mut reasons, "unsupported");
    }

    let output = json!({
        "reason": if answer.reason.is_empty() { "none" } else { answer.reason.as_str() },
        "habits": answer.habits.iter().map(|h| {
            let statement = if h.kind == CUSTOM {
                statement::check(&h.statement).ok()
            } else {
                None
            };
            json!({
                "kind": h.kind,
                "value": h.value,
                "scope": if h.scope.is_empty() { "none" } else { h.scope.as_str() },
                "replaces_id": h.replaces_id,
                "statement": statement,
                "statement_chars": h.statement.chars().count(),
            })
        }).collect::<Vec<_>>(),
    });

    Some(Reading {
        habits,
        reasons,
        personal,
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;

    fn habit(
        kind: &str,
        value: &str,
        statement: &str,
        scope: &str,
        replaces_id: Option<i64>,
    ) -> Value {
        json!({"kind": kind, "value": value, "statement": statement, "scope": scope, "replaces_id": replaces_id})
    }

    fn answer(habits: Vec<Value>, reason: &str) -> Value {
        json!({"habits": habits, "reason": reason})
    }

    fn scope() -> &'static str {
        scope::codes()[0]
    }

    fn memory(id: i64, kind: &str) -> Memory {
        Memory {
            id,
            kind: kind.into(),
            value: String::new(),
            statement: String::new(),
            scope: None,
            valid_at: DateTime::from_timestamp(0, 0).unwrap(),
            invalid_at: None,
            superseded_by: None,
            invalidation_reason: None,
            interaction_id: 0,
        }
    }

    #[test]
    fn several_habits_are_all_offered() {
        let r = read(
            answer(
                vec![
                    habit("choice_options", "3", "", "none", None),
                    habit(CUSTOM, "", "題目前面先放一小段情境短文。", scope(), None),
                ],
                "none",
            ),
            &[],
        )
        .unwrap();
        assert_eq!(r.habits.len(), 2);
        assert!(r.reasons.is_empty());
    }

    #[test]
    fn one_bad_habit_does_not_take_the_others() {
        let r = read(
            answer(
                vec![
                    habit(CUSTOM, "", "", scope(), None),
                    habit("choice_options", "3", "", "none", None),
                ],
                "none",
            ),
            &[],
        )
        .unwrap();
        assert_eq!(r.habits.len(), 1);
        assert_eq!(r.habits[0].kind, "choice_options");
        assert_eq!(r.reasons, vec!["statement_empty"]);
    }

    #[test]
    fn personal_sentence_is_not_offered_or_logged() {
        let r = read(
            answer(
                vec![habit(
                    CUSTOM,
                    "",
                    "王小明有氣喘，題目要簡單。",
                    scope(),
                    None,
                )],
                "none",
            ),
            &[],
        )
        .unwrap();
        assert!(r.personal);
        assert!(r.habits.is_empty());
        let logged = r.output.to_string();
        assert!(!logged.contains("王小明"));
        assert!(!logged.contains("氣喘"));
        assert_eq!(r.output["habits"][0]["statement"], Value::Null);
    }

    #[test]
    fn closed_kind_replaces_id_comes_from_the_server() {
        let active = [memory(7, "choice_options")];
        for said in [None, Some(99)] {
            let r = read(
                answer(vec![habit("choice_options", "3", "", "none", said)], "none"),
                &active,
            )
            .unwrap();
            assert_eq!(r.habits[0].replaces_id, Some(7));
        }
    }

    #[test]
    fn custom_naming_a_closed_or_unknown_id_is_offered_with_none() {
        let active = [memory(7, "choice_options")];
        for said in [Some(7), Some(99)] {
            let r = read(
                answer(
                    vec![habit(
                        CUSTOM,
                        "",
                        "題目前面先放一小段情境短文。",
                        scope(),
                        said,
                    )],
                    "none",
                ),
                &active,
            )
            .unwrap();
            assert_eq!(r.habits.len(), 1);
            assert_eq!(r.habits[0].replaces_id, None);
        }
    }

    #[test]
    fn two_of_one_closed_kind_keep_the_later() {
        let r = read(
            answer(
                vec![
                    habit("choice_options", "2", "", "none", None),
                    habit("choice_options", "4", "", "none", None),
                ],
                "none",
            ),
            &[],
        )
        .unwrap();
        assert_eq!(r.habits.len(), 1);
        assert_eq!(r.habits[0].value, "4");
    }

    #[test]
    fn empty_with_one_time_gives_not_persistent() {
        let r = read(answer(vec![], "one_time"), &[]).unwrap();
        assert_eq!(r.reasons, vec!["not_persistent"]);
    }

    #[test]
    fn what_the_model_could_not_read_is_said_next_to_what_it_could() {
        let one = vec![habit("choice_options", "3", "", "none", None)];
        assert_eq!(
            read(answer(one.clone(), "unclear"), &[]).unwrap().reasons,
            vec!["unsupported"]
        );
        // A one-time request said with a habit is not a loss.
        assert!(read(answer(one, "one_time"), &[])
            .unwrap()
            .reasons
            .is_empty());
    }

    #[test]
    fn unknown_kind_gives_none() {
        assert!(read(
            answer(vec![habit("nope", "3", "", "none", None)], "none"),
            &[]
        )
        .is_none());
    }
}
