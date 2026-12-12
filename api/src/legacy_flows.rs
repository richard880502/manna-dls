//! Two older AI flows kept apart so they can be retired together: plan suggestions for a lesson
//! (`POST /api/lessons/{id}/suggestions`) and the 教材優先 candidate focuses of a unit's material
//! (`POST /api/units/{id}/material-focuses`). Their output types, schemas, checks and fake replies
//! live here; nothing the current flows need does, so this file can be deleted with the two
//! endpoints.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::fake::excerpt;
use crate::checks::{level_mapping_violation, normalize_ws, CheckResult};
use crate::lesson_text::IcapLevel;
use crate::text::contains_cjk;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanSuggestion {
    pub title: String,
    pub body: String,
    pub activity_type: Option<String>,
    pub icap_level: Option<IcapLevel>,
    pub citations: Vec<String>,
    /// Estimated minutes (required when the teacher's P3 includes differentiation).
    pub duration_min: Option<i32>,
    /// Support for weaker students.
    pub support_note: Option<String>,
    /// Extension for stronger students.
    pub extension_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanSuggestOutput {
    pub kb_empty: bool,
    pub suggestions: Vec<PlanSuggestion>,
}

/// 教材優先: one candidate learning focus drawn from the teacher's pasted material.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaterialCandidate {
    pub big_idea: String,
    pub rationale: String,
    /// Must be a verbatim passage of the stored material (checked).
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct MaterialFocusesOutput {
    pub candidates: Vec<MaterialCandidate>,
}

pub(crate) const PLAN_SUGGEST_SCHEMA_NAME: &str = "plan_suggestions";
pub(crate) const MATERIAL_FOCUSES_SCHEMA_NAME: &str = "material_focuses";

pub(crate) fn plan_suggest_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kb_empty": { "type": "boolean" },
            "suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "body": { "type": "string" },
                        "activity_type": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                        "icap_level": {
                            "anyOf": [
                                { "type": "string", "enum": ["passive", "active", "constructive", "interactive"] },
                                { "type": "null" }
                            ]
                        },
                        "citations": { "type": "array", "items": { "type": "string" } },
                        "duration_min": { "anyOf": [{ "type": "integer" }, { "type": "null" }] },
                        "support_note": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                        "extension_note": { "anyOf": [{ "type": "string" }, { "type": "null" }] }
                    },
                    "required": ["title", "body", "activity_type", "icap_level", "citations",
                                 "duration_min", "support_note", "extension_note"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["kb_empty", "suggestions"],
        "additionalProperties": false
    })
}

pub(crate) fn material_focuses_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "candidates": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "big_idea": { "type": "string" },
                        "rationale": { "type": "string" },
                        "excerpt": { "type": "string" }
                    },
                    "required": ["big_idea", "rationale", "excerpt"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["candidates"],
        "additionalProperties": false
    })
}

// ---------------------------------------------------------------- plan suggestions

/// What the checks need to know about one retrieved item.
#[derive(Debug, Clone)]
pub(crate) struct RetrievedRef {
    pub item_code: String,
    pub school_track: String,
}

/// Checks for plan suggestions:
/// * kb_empty ⇔ no suggestions;
/// * each suggestion has ≥ 1 citation, every cited code was retrieved for this request, and
///   cited items belong to the teacher's track (or `both`);
/// * body is written in Chinese (contains CJK; a fully ASCII body is rejected);
/// * no 大考-level ↔ CEFR/grade equating in title or body.
pub(crate) fn check_plan(
    out: &PlanSuggestOutput,
    retrieved: &[RetrievedRef],
    teacher_track: &str,
) -> Vec<CheckResult> {
    let tracks: HashMap<&str, &str> = retrieved
        .iter()
        .map(|r| (r.item_code.as_str(), r.school_track.as_str()))
        .collect();
    let mut r = Vec::new();
    let consistent = out.kb_empty == out.suggestions.is_empty();
    r.push(CheckResult::new(
        "kb_empty_consistent",
        consistent,
        (!consistent).then(|| {
            format!(
                "kb_empty={} with {} suggestions",
                out.kb_empty,
                out.suggestions.len()
            )
        }),
    ));
    for (i, s) in out.suggestions.iter().enumerate() {
        r.push(CheckResult::new("has_citation", !s.citations.is_empty(), None).at(i));
        let unknown: Vec<&str> = s
            .citations
            .iter()
            .map(String::as_str)
            .filter(|c| !tracks.contains_key(c))
            .collect();
        r.push(
            CheckResult::new(
                "citations_retrieved",
                unknown.is_empty(),
                (!unknown.is_empty())
                    .then(|| format!("not in this retrieval: {}", unknown.join(", "))),
            )
            .at(i),
        );
        let wrong_track: Vec<&str> = s
            .citations
            .iter()
            .map(String::as_str)
            .filter(|c| {
                tracks
                    .get(c)
                    .is_some_and(|t| *t != "both" && *t != teacher_track)
            })
            .collect();
        r.push(
            CheckResult::new(
                "track_match",
                wrong_track.is_empty(),
                (!wrong_track.is_empty())
                    .then(|| format!("other track: {}", wrong_track.join(", "))),
            )
            .at(i),
        );
        let zh = contains_cjk(&s.body) && !s.title.trim().is_empty();
        r.push(
            CheckResult::new(
                "language_zh",
                zh,
                (!zh).then(|| "建議說明需以繁體中文撰寫".to_string()),
            )
            .at(i),
        );
        let mapping = level_mapping_violation(&format!("{}\n{}", s.title, s.body));
        r.push(CheckResult::new("level_mapping", mapping.is_none(), mapping).at(i));
    }
    r
}

/// Plausible range for an AI-estimated activity duration, in minutes.
pub(crate) const DURATION_RANGE: std::ops::RangeInclusive<i32> = 1..=120;

/// Differentiation fields of plan suggestions (docs/API.md Phase 1.1):
/// * when the teacher's P3 includes differentiation, every suggestion must carry
///   `duration_min`, a non-blank `support_note` and a non-blank `extension_note`;
/// * any `duration_min` given must lie in [`DURATION_RANGE`] (≤ 0 or > 120 is rejected).
pub(crate) fn check_plan_differentiation(
    out: &PlanSuggestOutput,
    required: bool,
) -> Vec<CheckResult> {
    let mut r = Vec::new();
    for (i, s) in out.suggestions.iter().enumerate() {
        if required {
            let blank = |v: &Option<String>| v.as_deref().is_none_or(|t| t.trim().is_empty());
            let mut missing = Vec::new();
            if s.duration_min.is_none() {
                missing.push("duration_min");
            }
            if blank(&s.support_note) {
                missing.push("support_note");
            }
            if blank(&s.extension_note) {
                missing.push("extension_note");
            }
            r.push(
                CheckResult::new(
                    "differentiation_fields",
                    missing.is_empty(),
                    (!missing.is_empty()).then(|| format!("missing: {}", missing.join(", "))),
                )
                .at(i),
            );
        }
        if let Some(d) = s.duration_min {
            let ok = DURATION_RANGE.contains(&d);
            r.push(
                CheckResult::new(
                    "duration_plausible",
                    ok,
                    (!ok).then(|| format!("duration_min={d} outside 1–120")),
                )
                .at(i),
            );
        }
    }
    r
}

/// Distinct cited codes in first-cited order.
pub(crate) fn cited_codes(out: &PlanSuggestOutput) -> Vec<String> {
    let mut seen = HashSet::new();
    out.suggestions
        .iter()
        .flat_map(|s| s.citations.iter())
        .filter(|c| seen.insert(c.as_str()))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------- material focuses

pub(crate) const MAX_MATERIAL_CANDIDATES: usize = 5;

/// Checks for 教材優先 candidate focuses:
/// * at most [`MAX_MATERIAL_CANDIDATES`] candidates (fewer than three, even none, is allowed);
/// * every excerpt is non-empty and, whitespace-normalised, a verbatim substring of the stored
///   material text;
/// * every big_idea contains Chinese; no 大考-level ↔ CEFR/grade equating.
pub(crate) fn check_material_focuses(
    out: &MaterialFocusesOutput,
    material: &str,
) -> Vec<CheckResult> {
    let n = out.candidates.len();
    let mut r = vec![CheckResult::new(
        "max_candidates",
        n <= MAX_MATERIAL_CANDIDATES,
        (n > MAX_MATERIAL_CANDIDATES).then(|| format!("{n} candidates")),
    )];
    let haystack = normalize_ws(material);
    for (i, c) in out.candidates.iter().enumerate() {
        let needle = normalize_ws(&c.excerpt);
        let verbatim = !needle.is_empty() && haystack.contains(&needle);
        r.push(
            CheckResult::new(
                "excerpt_verbatim",
                verbatim,
                (!verbatim).then(|| "excerpt 不是教材原文的一段".to_string()),
            )
            .at(i),
        );
        let zh = contains_cjk(&c.big_idea);
        r.push(
            CheckResult::new(
                "big_idea_zh",
                zh,
                (!zh).then(|| "學習重點需以中文撰寫".to_string()),
            )
            .at(i),
        );
        let mapping = level_mapping_violation(&format!("{}\n{}", c.big_idea, c.rationale));
        r.push(CheckResult::new("level_mapping", mapping.is_none(), mapping).at(i));
    }
    r
}

pub(crate) fn plan_suggest(ctx: &Value, invalid: bool, kb_empty: bool, no_diff: bool) -> Value {
    if kb_empty {
        return json!({ "kb_empty": true, "suggestions": [] });
    }
    if invalid {
        return json!({
            "kb_empty": false,
            "suggestions": [{
                "title": "未經檢索的建議",
                "body": "這是一個引用不存在條目的建議。",
                "activity_type": null,
                "icap_level": null,
                "citations": ["NOT-A-REAL-CODE"],
                "duration_min": null,
                "support_note": null,
                "extension_note": null
            }]
        });
    }
    let differentiation = ctx["differentiation"] == true && !no_diff;
    let items = ctx["items"].as_array().cloned().unwrap_or_default();
    let suggestions: Vec<Value> = items
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, it)| {
            let code = it["item_code"].as_str().unwrap_or_default();
            let title = it["title"].as_str().unwrap_or_default();
            let (duration, support, extension) = if differentiation {
                (
                    json!(10 + 5 * i),
                    json!("提供句型框架與兩個完成的例句，讓程度較弱的學生先照著改寫。"),
                    json!("請程度較好的學生改寫成更正式的語氣，並說明差別。"),
                )
            } else {
                (Value::Null, Value::Null, Value::Null)
            };
            json!({
                "title": format!("（測試建議）{title}"),
                "body": format!("參考條目 {code}「{title}」，安排一段兩兩練習：學生先觀察例句，再各自造句並互相檢查。這是測試用的示範建議。"),
                "activity_type": "配對討論",
                "icap_level": "interactive",
                "citations": [code],
                "duration_min": duration,
                "support_note": support,
                "extension_note": extension
            })
        })
        .collect();
    json!({ "kb_empty": suggestions.is_empty(), "suggestions": suggestions })
}

/// Sentences of `text` (split after . ! ? 。 ！ ？ and at line breaks), trimmed; each one is a
/// verbatim substring of `text`.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '\n') {
            let end = i + c.len_utf8();
            out.push(text[start..end].trim());
            start = end;
        }
    }
    out.push(text[start..].trim());
    out.retain(|s| s.chars().count() >= 6);
    out
}

pub(crate) fn material_focuses(ctx: &Value, invalid: bool) -> Value {
    if invalid {
        return json!({ "candidates": [{
            "big_idea": "Inversion",
            "rationale": "This passage is invented.",
            "excerpt": "This sentence does not appear in the material."
        }]});
    }
    let text = ctx["material_text"].as_str().unwrap_or_default();
    let candidates: Vec<Value> = sentences(text)
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(i, s)| {
            json!({
                "big_idea": format!("（測試候選 {}）{}", i + 1, excerpt(s, 16)),
                "rationale": "這段教材可以讓學生觀察語言形式與內容，這是測試用的示範說明。",
                "excerpt": s
            })
        })
        .collect();
    json!({ "candidates": candidates })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::all_passed;

    fn failed(r: &[CheckResult]) -> Vec<&'static str> {
        r.iter().filter(|c| !c.passed).map(|c| c.name).collect()
    }

    #[test]
    fn plan_schema_allows_null_for_differentiation_fields() {
        let s = plan_suggest_schema();
        let props = &s["properties"]["suggestions"]["items"]["properties"];
        for f in ["duration_min", "support_note", "extension_note"] {
            let any = props[f]["anyOf"].as_array().unwrap();
            assert!(any.contains(&json!({ "type": "null" })), "{f}");
        }
        assert_eq!(props["duration_min"]["anyOf"][0]["type"], "integer");
    }

    #[test]
    fn material_output_roundtrip() {
        let v = json!({ "candidates": [{ "big_idea": "倒裝句", "rationale": "r", "excerpt": "Not only" }] });
        let o: MaterialFocusesOutput = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&o).unwrap(), v);
        let extra = json!({ "candidates": [{ "big_idea": "a", "rationale": "r", "excerpt": "e", "page": 1 }] });
        assert!(serde_json::from_value::<MaterialFocusesOutput>(extra).is_err());
        let missing = json!({ "candidates": [{ "big_idea": "a", "rationale": "r" }] });
        assert!(serde_json::from_value::<MaterialFocusesOutput>(missing).is_err());
    }

    #[test]
    fn plan_output_roundtrip() {
        let v = json!({
            "kb_empty": false,
            "suggestions": [{
                "title": "t", "body": "b", "activity_type": null,
                "icap_level": "constructive", "citations": ["X-1"],
                "duration_min": 15, "support_note": "s", "extension_note": null
            }]
        });
        let o: PlanSuggestOutput = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(o.suggestions[0].icap_level, Some(IcapLevel::Constructive));
        assert_eq!(o.suggestions[0].duration_min, Some(15));
        assert_eq!(serde_json::to_value(&o).unwrap(), v);
        // v1-shaped output (no differentiation fields) still parses, as nulls.
        let v1 = json!({"kb_empty": false, "suggestions": [{"title": "t", "body": "b",
            "activity_type": null, "icap_level": null, "citations": ["X-1"]}]});
        let o: PlanSuggestOutput = serde_json::from_value(v1).unwrap();
        assert_eq!(o.suggestions[0].support_note, None);
        let bad = json!({"kb_empty": false, "suggestions": [{"title": "t", "body": "b",
            "activity_type": null, "icap_level": "deep", "citations": []}]});
        assert!(serde_json::from_value::<PlanSuggestOutput>(bad).is_err());
    }

    fn sug(body: &str, cites: &[&str]) -> PlanSuggestion {
        PlanSuggestion {
            title: "配對練習".into(),
            body: body.into(),
            activity_type: Some("配對討論".into()),
            icap_level: Some(IcapLevel::Interactive),
            citations: cites.iter().map(|c| c.to_string()).collect(),
            duration_min: None,
            support_note: None,
            extension_note: None,
        }
    }

    fn refs() -> Vec<RetrievedRef> {
        vec![
            RetrievedRef {
                item_code: "DEMO-GRM-001".into(),
                school_track: "both".into(),
            },
            RetrievedRef {
                item_code: "DEMO-CUR-V01".into(),
                school_track: "vocational".into(),
            },
        ]
    }

    #[test]
    fn plan_valid_output_passes() {
        let out = PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![sug("讓學生兩兩比較一般語序與倒裝句。", &["DEMO-GRM-001"])],
        };
        let r = check_plan(&out, &refs(), "general");
        assert!(all_passed(&r), "{r:?}");
        assert_eq!(cited_codes(&out), vec!["DEMO-GRM-001"]);
    }

    #[test]
    fn plan_rejects_missing_unknown_and_wrong_track_citations() {
        let out = PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![
                sug("沒有引用的建議。", &[]),
                sug("引用不存在的條目。", &["FAKE-999"]),
                sug("引用技高條目。", &["DEMO-CUR-V01"]),
            ],
        };
        let r = check_plan(&out, &refs(), "general");
        let f: Vec<(&str, Option<usize>)> = r
            .iter()
            .filter(|c| !c.passed)
            .map(|c| (c.name, c.item_index))
            .collect();
        assert_eq!(
            f,
            vec![
                ("has_citation", Some(0)),
                ("citations_retrieved", Some(1)),
                ("track_match", Some(2))
            ]
        );
        // a vocational teacher may cite the vocational item
        let ok = PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![sug("引用技高條目。", &["DEMO-CUR-V01"])],
        };
        assert!(all_passed(&check_plan(&ok, &refs(), "vocational")));
    }

    #[test]
    fn plan_rejects_english_only_body_and_level_mapping() {
        let out = PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![
                sug("Have students compare word order.", &["DEMO-GRM-001"]),
                sug(
                    "這些第四級單字相當於 CEFR B1，適合高二。",
                    &["DEMO-GRM-001"],
                ),
            ],
        };
        let f: Vec<&str> = failed(&check_plan(&out, &refs(), "general"));
        assert_eq!(f, vec!["language_zh", "level_mapping"]);
    }

    #[test]
    fn plan_kb_empty_consistency() {
        let empty = PlanSuggestOutput {
            kb_empty: true,
            suggestions: vec![],
        };
        assert!(all_passed(&check_plan(&empty, &refs(), "general")));
        let contradictory = PlanSuggestOutput {
            kb_empty: true,
            suggestions: vec![sug("內容。", &["DEMO-GRM-001"])],
        };
        assert_eq!(
            failed(&check_plan(&contradictory, &refs(), "general")),
            vec!["kb_empty_consistent"]
        );
        let nothing = PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![],
        };
        assert_eq!(
            failed(&check_plan(&nothing, &refs(), "general")),
            vec!["kb_empty_consistent"]
        );
    }

    fn diff(d: Option<i32>, support: Option<&str>, ext: Option<&str>) -> PlanSuggestOutput {
        let mut s = sug("讓學生兩兩練習。", &["DEMO-GRM-001"]);
        s.duration_min = d;
        s.support_note = support.map(str::to_string);
        s.extension_note = ext.map(str::to_string);
        PlanSuggestOutput {
            kb_empty: false,
            suggestions: vec![s],
        }
    }

    #[test]
    fn differentiation_fields_required_only_when_preferred() {
        let full = diff(Some(15), Some("提供句型框架"), Some("改寫成正式語氣"));
        assert!(all_passed(&check_plan_differentiation(&full, true)));
        let none = diff(None, None, None);
        assert!(all_passed(&check_plan_differentiation(&none, false)));
        let r = check_plan_differentiation(&none, true);
        assert_eq!(failed(&r), vec!["differentiation_fields"]);
        assert!(r[0].detail.as_deref().unwrap().contains("extension_note"));
        let blank = diff(Some(10), Some("  "), Some("延伸"));
        assert_eq!(
            failed(&check_plan_differentiation(&blank, true)),
            vec!["differentiation_fields"]
        );
    }

    #[test]
    fn absurd_durations_are_rejected() {
        for d in [0, -5, 121, 600] {
            let out = diff(Some(d), Some("支援"), Some("延伸"));
            assert_eq!(
                failed(&check_plan_differentiation(&out, false)),
                vec!["duration_plausible"],
                "{d}"
            );
        }
        for d in [1, 45, 120] {
            assert!(all_passed(&check_plan_differentiation(
                &diff(Some(d), Some("支援"), Some("延伸")),
                true
            )));
        }
    }

    const MATERIAL: &str = "Not only does Taiwan have tall mountains,\n  but it also has beautiful beaches.\n\n台灣的夜市 文化很有名。";

    fn cand(big_idea: &str, excerpt: &str) -> MaterialCandidate {
        MaterialCandidate {
            big_idea: big_idea.into(),
            rationale: "這段可以讓學生觀察倒裝句。".into(),
            excerpt: excerpt.into(),
        }
    }

    #[test]
    fn material_excerpts_must_be_verbatim_whitespace_normalised() {
        let out = MaterialFocusesOutput {
            candidates: vec![
                cand(
                    "倒裝句 Not only",
                    "Not only does Taiwan have tall mountains, but it also has",
                ),
                cand("夜市文化", "台灣的夜市文化很有名。"),
            ],
        };
        let r = check_material_focuses(&out, MATERIAL);
        assert!(all_passed(&r), "{r:?}");
        let bad = MaterialFocusesOutput {
            candidates: vec![
                cand("改寫的句子", "Taiwan has not only mountains"),
                cand("空白", "   "),
            ],
        };
        let f: Vec<(&str, Option<usize>)> = check_material_focuses(&bad, MATERIAL)
            .iter()
            .filter(|c| !c.passed)
            .map(|c| (c.name, c.item_index))
            .collect();
        assert_eq!(
            f,
            vec![("excerpt_verbatim", Some(0)), ("excerpt_verbatim", Some(1))]
        );
    }

    #[test]
    fn material_big_idea_needs_chinese_and_at_most_five() {
        let english = MaterialFocusesOutput {
            candidates: vec![cand("Inversion", "台灣的夜市")],
        };
        assert_eq!(
            failed(&check_material_focuses(&english, MATERIAL)),
            vec!["big_idea_zh"]
        );
        let six = MaterialFocusesOutput {
            candidates: (0..6).map(|_| cand("夜市", "夜市")).collect(),
        };
        assert_eq!(
            failed(&check_material_focuses(&six, MATERIAL)),
            vec!["max_candidates"]
        );
        let none = MaterialFocusesOutput { candidates: vec![] };
        assert!(all_passed(&check_material_focuses(&none, MATERIAL)));
        let two = MaterialFocusesOutput {
            candidates: vec![cand("夜市", "夜市"), cand("山", "mountains")],
        };
        assert!(all_passed(&check_material_focuses(&two, MATERIAL)));
    }
}
