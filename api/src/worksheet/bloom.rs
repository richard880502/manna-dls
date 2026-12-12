//! Bloom's cognitive levels (Bloom 認知層次): the fixed set of six, what each level asks of the
//! students, the answer formats that suit it, and the rules that turn a worksheet's settings into
//! the questions to generate per level. Contract: docs/API.md「Phase 2.7」.
//!
//! The model never decides the distribution, the tiers or the block titles: they are all here,
//! in code. The model writes the questions of one level per call (`worksheet_bloom_level`) and a
//! separate judge call (`worksheet_bloom_check`) classifies every question independently.

#[cfg(test)]
use super::{check_counts, Output, FMT_BLANK, FMT_CHOICE, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE};
#[cfg(test)]
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::model::{normalise_bloom_levels, Bloom};
use super::{Settings, ANSWER_FORMATS, FMT_ORGANIZER};
use crate::ai::schema::{enum_of, obj, s_max, strings_max};

/// A block title: 「Find the Facts」. The sheet, the editor and the exports print the block's
/// letter in front of it (「A. Find the Facts」), so the title does not carry one: it would be
/// printed twice and go stale when the teacher reorders blocks.
pub fn block_title(b: Bloom) -> String {
    b.title_name().to_string()
}

/// A title of the form 「Part A · Find the Facts」 as (letter, name). The sheet renumbers the
/// letter to the printed one.
pub fn split_part_title(title: &str) -> Option<(&str, &str)> {
    let rest = title.strip_prefix("Part ")?;
    let (letter, name) = rest.split_once(" · ")?;
    (!letter.is_empty() && letter.chars().all(|c| c.is_ascii_uppercase())).then_some((letter, name))
}

/// The level of a block from its fixed title, when the title is one of them (also the older
/// 「Part A · Find the Facts」 form).
pub fn level_of_title(title: &str) -> Option<Bloom> {
    let title = title.trim();
    let name = split_part_title(title).map_or(title, |(_, name)| name);
    Bloom::ALL.into_iter().find(|b| b.title_name() == name)
}

/// 「Bloom：記憶 2、理解 2」
pub fn summary(counts: &[(Bloom, usize)]) -> String {
    format!(
        "Bloom：{}",
        counts
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(b, n)| format!("{} {n}", b.label()))
            .collect::<Vec<_>>()
            .join("、")
    )
}

/// Spreads `total` questions over `levels` (in Bloom order): every level gets one, and the rest
/// go to the lower levels first, round-robin upward (8 over six levels: 2, 2, 1, 1, 1, 1).
/// Fewer questions than levels keep the total (issue #288: 老師填幾題就出幾題): one each for
/// `total` levels picked evenly from the lowest to the highest (3 over six levels: 記憶, 分析,
/// 創造), so the questions still go from easy to hard.
pub fn distribute(levels: &[Bloom], total: usize) -> Vec<(Bloom, usize)> {
    let levels = normalise_bloom_levels(levels);
    let n = levels.len();
    if n == 0 || total == 0 {
        return Vec::new();
    }
    if total < n {
        if total == 1 {
            return vec![(levels[0], 1)];
        }
        // The i-th of `total` evenly spaced positions over 0..n, rounded half up.
        let step = |i: usize| (2 * i * (n - 1) + (total - 1)) / (2 * (total - 1));
        return (0..total).map(|i| (levels[step(i)], 1)).collect();
    }
    let rest = total - n;
    levels
        .into_iter()
        .enumerate()
        .map(|(i, b)| (b, 1 + rest / n + usize::from(i < rest % n)))
        .collect()
}

/// The questions to generate per level, in Bloom order: `bloom_counts` when it is set (the
/// levels with a count above 0), otherwise `question_count` (or the output's default) spread
/// over `bloom` (empty: all six).
pub fn plan(settings: &Settings) -> Vec<(Bloom, usize)> {
    if let Some(counts) = &settings.bloom_counts {
        return Bloom::ALL
            .into_iter()
            .filter_map(|b| counts.get(&b).filter(|n| **n > 0).map(|n| (b, *n as usize)))
            .collect();
    }
    let levels = if settings.bloom.is_empty() {
        Bloom::ALL.to_vec()
    } else {
        settings.bloom.clone()
    };
    let total = settings
        .question_count
        .map_or(settings.output.default_count(), |n| n.max(1) as usize);
    distribute(&levels, total)
}

/// The answer formats a level may use: its suitable formats that the teacher selected; when
/// none of them is selected, the teacher's selection; when she selected nothing, all of its
/// suitable formats.
pub fn level_formats(b: Bloom, selected: &[String]) -> Vec<&'static str> {
    if selected.is_empty() {
        return b.formats().to_vec();
    }
    let both: Vec<&'static str> = b
        .formats()
        .iter()
        .copied()
        .filter(|f| selected.iter().any(|s| s == f))
        .collect();
    if !both.is_empty() {
        return both;
    }
    ANSWER_FORMATS
        .into_iter()
        .filter(|f| selected.iter().any(|s| s == f))
        .collect()
}

/// Whether the judge's level is too far from the target: any lower level, or two levels or more
/// higher.
pub fn is_mismatch(target: Bloom, judged: Bloom) -> bool {
    // Any question judged lower than asked is a mismatch: in the real-model run 9 of 90 questions
    // were one level lower (a 理解 question that only looked up a fact). One level higher is fine.
    judged < target || judged.rank() >= target.rank() + 2
}

/// The notice for a question that is relabelled.
pub fn relabel_notice(no: usize, target: Bloom, judged: Bloom) -> String {
    format!(
        "第 {no} 題原本要出『{}』，Manna 判斷是『{}』，已改標為『{}』。",
        target.label(),
        judged.label(),
        judged.label()
    )
}

/// Paragraph codes the model sees ("P1"…), matching the `[P1]` markers of the material.
pub fn paragraph_codes(paragraphs: usize) -> Vec<String> {
    (1..=paragraphs).map(|n| format!("P{n}")).collect()
}

// ---------------------------------------------------------------- model outputs and schemas

pub const LEVEL_SCHEMA_NAME: &str = "worksheet_bloom_level";
pub const CHECK_SCHEMA_NAME: &str = "worksheet_bloom_check";

pub const PROMPT_CHARS: usize = 500;
pub const OPTIONS: usize = 6;
pub const OPTION_CHARS: usize = 150;
pub const ANSWER_CHARS: usize = 400;
pub const EVIDENCE_CHARS: usize = 300;
pub const PARAGRAPHS_PER_ITEM: usize = 3;
pub const HINT_CHARS: usize = 150;
pub const REASON_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawBloomItem {
    pub answer_format: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
    #[serde(default)]
    pub evidence: String,
    #[serde(default)]
    pub paragraph_ids: Vec<String>,
    #[serde(default)]
    pub hint: String,
    /// 圖像組織 (prompt version 3): the organizer; `null` for the other formats.
    pub organizer: Option<super::organizer::RawOrganizer>,
    /// 表格整理: the column headings and row labels; `null` for the other formats.
    pub table: Option<super::table::RawTable>,
}

/// The questions of one level, then the block's written steps (R5, prompt version 2) and an
/// optional worked example. Version 1 wrote one sentence of `instructions` instead.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawBloomLevel {
    #[serde(default)]
    pub instructions: String,
    pub items: Vec<RawBloomItem>,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub example: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawJudgement {
    pub id: String,
    pub bloom: String,
    #[serde(default)]
    pub reason: String,
}

/// The judge's classification of every question.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawBloomCheck {
    pub items: Vec<RawJudgement>,
}

/// Exactly `count` questions of the given formats, then the block's steps (2–5, one array item
/// per step: gemma ends a string where it wants a line break) and an optional example. Every
/// string and array is capped: the gateway enforces the caps while decoding, which stops
/// repetition runaways. When 圖像組織 is one of the formats, every question has an `organizer`
/// after its options (`null` unless it is an organizer question); otherwise there is none.
pub fn level_schema(formats: &[&str], paragraph_codes: &[String], count: usize) -> Value {
    use super::tiered::{EXAMPLE_CHARS, MAX_STEPS, MIN_STEPS, STEP_CHARS};
    let codes: Vec<&str> = paragraph_codes.iter().map(String::as_str).collect();
    let count = count.max(1);
    let mut item = vec![
        ("answer_format", enum_of(formats)),
        ("prompt", s_max(PROMPT_CHARS)),
        ("options", strings_max(OPTIONS, OPTION_CHARS)),
    ];
    if formats.contains(&FMT_ORGANIZER) {
        item.push(("organizer", super::organizer::schema(false)));
    }
    if formats.contains(&super::FMT_TABLE) {
        item.push(("table", super::table::schema()));
    }
    item.extend([
        ("answer", s_max(ANSWER_CHARS)),
        ("evidence", s_max(EVIDENCE_CHARS)),
        (
            "paragraph_ids",
            json!({
                "type": "array", "items": enum_of(&codes), "maxItems": PARAGRAPHS_PER_ITEM
            }),
        ),
        ("hint", s_max(HINT_CHARS)),
    ]);
    obj(vec![
        (
            "items",
            json!({
                "type": "array",
                "items": obj(item),
                "minItems": count,
                "maxItems": count
            }),
        ),
        (
            "steps",
            json!({
                "type": "array",
                "items": s_max(STEP_CHARS),
                "minItems": MIN_STEPS,
                "maxItems": MAX_STEPS
            }),
        ),
        ("example", s_max(EXAMPLE_CHARS)),
    ])
}

/// One judgement per question id.
pub fn check_schema(ids: &[String]) -> Value {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let levels: Vec<&str> = Bloom::ALL.iter().map(|b| b.as_str()).collect();
    obj(vec![(
        "items",
        json!({
            "type": "array",
            "items": obj(vec![
                ("id", enum_of(&ids)),
                ("bloom", enum_of(&levels)),
                ("reason", s_max(REASON_CHARS)),
            ]),
            "minItems": ids.len(),
            "maxItems": ids.len()
        }),
    )])
}

/// Output budget of one level call.
pub fn level_max_tokens(count: usize) -> u32 {
    (400 + 300 * count.min(30) as u32).clamp(1500, 6000)
}

/// Output budget of the judge call.
pub fn check_max_tokens(count: usize) -> u32 {
    (300 + 80 * count.min(60) as u32).clamp(1000, 3000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(plan: &[(Bloom, usize)]) -> Vec<usize> {
        plan.iter().map(|(_, n)| *n).collect()
    }

    #[test]
    fn eight_over_six_levels_is_two_two_one_one_one_one() {
        assert_eq!(
            counts(&distribute(&Bloom::ALL, 8)),
            [2, 2, 1, 1, 1, 1],
            "lower levels first"
        );
        assert_eq!(counts(&distribute(&Bloom::ALL, 12)), [2; 6]);
        assert_eq!(counts(&distribute(&Bloom::ALL, 6)), [1; 6]);
        assert_eq!(counts(&distribute(&Bloom::ALL, 15)), [3, 3, 3, 2, 2, 2]);
        let picked = distribute(&[Bloom::Evaluate, Bloom::Understand, Bloom::Evaluate], 5);
        assert_eq!(picked, [(Bloom::Understand, 3), (Bloom::Evaluate, 2)]);
        assert!(distribute(&[], 8).is_empty());
    }

    #[test]
    fn fewer_questions_than_levels_keep_the_total_from_easy_to_hard() {
        use Bloom::*;
        assert_eq!(
            distribute(&Bloom::ALL, 3),
            [(Remember, 1), (Analyze, 1), (Create, 1)]
        );
        assert_eq!(
            distribute(&Bloom::ALL, 4),
            [(Remember, 1), (Apply, 1), (Analyze, 1), (Create, 1)]
        );
        assert_eq!(
            distribute(&Bloom::ALL, 5),
            [
                (Remember, 1),
                (Understand, 1),
                (Analyze, 1),
                (Evaluate, 1),
                (Create, 1)
            ]
        );
        assert_eq!(
            distribute(&[Understand, Apply, Evaluate], 2),
            [(Understand, 1), (Evaluate, 1)]
        );
        assert_eq!(distribute(&[Apply, Create], 1), [(Apply, 1)]);
        for total in 1..=30 {
            let plan = distribute(&Bloom::ALL, total);
            assert_eq!(
                plan.iter().map(|(_, n)| n).sum::<usize>(),
                total,
                "{total} 題"
            );
        }
    }

    #[test]
    fn the_plan_follows_the_settings() {
        let mut s = Settings {
            output: Output::Comprehension,
            ..Settings::default()
        };
        assert_eq!(counts(&plan(&s)), [2, 2, 1, 1, 1, 1]);
        s.output = Output::Tiered;
        assert_eq!(counts(&plan(&s)), [1; 6], "差異化學習單 default is 6");
        s.bloom = vec![Bloom::Analyze, Bloom::Remember];
        s.question_count = Some(7);
        assert_eq!(plan(&s), [(Bloom::Remember, 4), (Bloom::Analyze, 3)]);
        // Explicit counts win over bloom and question_count; zero means not generated.
        s.bloom_counts = Some(BTreeMap::from([
            (Bloom::Create, 2),
            (Bloom::Understand, 0),
            (Bloom::Apply, 5),
        ]));
        assert_eq!(plan(&s), [(Bloom::Apply, 5), (Bloom::Create, 2)]);
    }

    #[test]
    fn counts_are_checked() {
        assert!(check_counts(&BTreeMap::from([(Bloom::Remember, 3)])).is_ok());
        assert!(check_counts(&BTreeMap::from([(Bloom::Remember, 2)])).is_err());
        assert!(check_counts(&BTreeMap::from([(Bloom::Remember, 13)])).is_err());
        assert!(check_counts(&BTreeMap::from([(Bloom::Remember, -1), (Bloom::Apply, 5)])).is_err());
        let many: BTreeMap<Bloom, i32> = Bloom::ALL.into_iter().map(|b| (b, 6)).collect();
        assert!(check_counts(&many).is_err(), "36 in all");
    }

    #[test]
    fn mismatch_rule() {
        use Bloom::*;
        // Higher targets: any lower judgement is a mismatch.
        assert!(is_mismatch(Analyze, Apply));
        assert!(is_mismatch(Evaluate, Analyze));
        assert!(is_mismatch(Create, Evaluate));
        assert!(!is_mismatch(Analyze, Analyze));
        assert!(!is_mismatch(Analyze, Evaluate));
        assert!(is_mismatch(Analyze, Create), "two levels higher");
        // Lower targets: any lower judgement, or two levels higher.
        assert!(!is_mismatch(Remember, Understand));
        assert!(is_mismatch(Understand, Remember));
        assert!(is_mismatch(Apply, Understand));
        assert!(is_mismatch(Remember, Apply));
        assert!(is_mismatch(Apply, Remember));
        assert!(is_mismatch(Understand, Evaluate));
    }

    #[test]
    fn formats_follow_the_teachers_selection() {
        let sel = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(level_formats(Bloom::Apply, &[]), [FMT_SHORT, FMT_BLANK]);
        assert_eq!(
            level_formats(
                Bloom::Remember,
                &sel(&[FMT_PARAGRAPH, FMT_CHOICE, FMT_SHORT])
            ),
            [FMT_CHOICE, FMT_SHORT]
        );
        // Nothing suitable selected: the teacher's selection, in label order.
        assert_eq!(
            level_formats(Bloom::Create, &sel(&[FMT_CHOICE, FMT_BLANK])),
            [FMT_BLANK, FMT_CHOICE]
        );
    }

    #[test]
    fn labels_ids_and_titles() {
        assert_eq!(Bloom::parse("analyze"), Some(Bloom::Analyze));
        assert_eq!(Bloom::parse("Analyze"), None);
        assert_eq!(Bloom::Analyze.tag(), "〔Bloom：分析 Analyze〕");
        assert_eq!(block_title(Bloom::Remember), "Find the Facts");
        assert_eq!(level_of_title("Part C · Look Closer"), Some(Bloom::Analyze));
        assert_eq!(level_of_title("Look Closer"), Some(Bloom::Analyze));
        assert_eq!(level_of_title("My own title"), None);
        assert_eq!(split_part_title("Part AB · x"), Some(("AB", "x")));
        assert_eq!(split_part_title("Part a · x"), None);
        assert_eq!(
            summary(&[(Bloom::Remember, 2), (Bloom::Apply, 0), (Bloom::Create, 1)]),
            "Bloom：記憶 2、創造 1"
        );
        let err = serde_json::from_str::<Bloom>("\"thinking\"").unwrap_err();
        assert!(err.to_string().contains("不是 Bloom 認知層次的選項"));
        assert!(serde_json::from_str::<Output>("\"quiz\"").is_err());
        assert_eq!(
            serde_json::to_value(BTreeMap::from([(Bloom::Create, 1), (Bloom::Remember, 2)]))
                .unwrap()
                .to_string(),
            r#"{"remember":2,"create":1}"#
        );
    }

    #[test]
    fn schemas_are_capped_and_keep_the_written_order() {
        let s = level_schema(&[FMT_CHOICE, FMT_SHORT], &paragraph_codes(3), 4);
        let top: Vec<&str> = s["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            top,
            ["items", "steps", "example"],
            "R5: steps, no one-line instructions"
        );
        let items = &s["properties"]["items"];
        assert_eq!(items["maxItems"], 4);
        assert_eq!(items["minItems"], 4);
        let keys: Vec<&str> = items["items"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "answer_format",
                "prompt",
                "options",
                "answer",
                "evidence",
                "paragraph_ids",
                "hint"
            ]
        );
        // Every string and array has a cap.
        fn capped(v: &Value) {
            match v.get("type").and_then(Value::as_str) {
                Some("string") if v.get("enum").is_none() => {
                    assert!(v.get("maxLength").is_some(), "{v}")
                }
                Some("array") => {
                    assert!(v.get("maxItems").is_some(), "{v}");
                    capped(&v["items"]);
                }
                Some("object") => {
                    for p in v["properties"].as_object().unwrap().values() {
                        capped(p);
                    }
                }
                _ => {}
            }
        }
        capped(&s);
        assert!(items["items"]["properties"].get("organizer").is_none());
        // With 圖像組織 allowed, an organizer after the options (capped in turn).
        let o = level_schema(&[FMT_TABLE, FMT_ORGANIZER], &paragraph_codes(2), 2);
        let props = &o["properties"]["items"]["items"]["properties"];
        let keys: Vec<&str> = props
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        // With 表格整理 too, a table after the organizer.
        assert_eq!(
            &keys[..6],
            [
                "answer_format",
                "prompt",
                "options",
                "organizer",
                "table",
                "answer"
            ]
        );
        capped(&props["organizer"]["anyOf"][0]);
        capped(&props["table"]["anyOf"][0]);
        assert_eq!(props["table"]["anyOf"][1]["type"], "null");
        let only_table = level_schema(&[FMT_TABLE], &paragraph_codes(2), 2);
        assert!(only_table["properties"]["items"]["items"]["properties"]
            .get("table")
            .is_some());
        assert!(items["items"]["properties"].get("table").is_none());
        let c = check_schema(&["Q1".to_string(), "Q2".to_string()]);
        capped(&c);
        assert_eq!(c["properties"]["items"]["maxItems"], 2);
        assert_eq!(
            c["properties"]["items"]["items"]["properties"]["id"]["enum"],
            json!(["Q1", "Q2"])
        );
    }
}
