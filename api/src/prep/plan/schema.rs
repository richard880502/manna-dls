//! The JSON schemas of the activity plan (and the old ask turn).

use super::*;

use serde_json::{json, Value};

use crate::ai::schema::{enum_of, obj, s_max, strings_max};
use crate::objectives::TeacherObjectives;
use crate::prep::plan_part::{PartKind, PartRef};
use crate::worksheet::Bloom;

// ---------------------------------------------------------------- schemas (properties in written order)

pub const ACTIVITY_SCHEMA_NAME: &str = "prep_activity";
pub const ASK_SCHEMA_NAME: &str = "prep_ask";

fn int() -> Value {
    json!({ "type": "integer" })
}

/// An array of strings from `allowed` (at most `max`); an empty `allowed` allows none.
fn codes_schema(allowed: &[String], max: usize) -> Value {
    if allowed.is_empty() {
        return json!({ "type": "array", "items": s_max(CODE_CHARS), "maxItems": 0 });
    }
    let labels: Vec<&str> = allowed.iter().map(String::as_str).collect();
    json!({ "type": "array", "items": enum_of(&labels), "maxItems": max })
}

/// The six Bloom ids, in Bloom order.
fn bloom_ids() -> Vec<&'static str> {
    Bloom::ALL.iter().map(|b| b.as_str()).collect()
}

/// An array of `items`, `min`–`max` of them.
fn array_of(items: Value, min: usize, max: usize) -> Value {
    json!({ "type": "array", "items": items, "minItems": min, "maxItems": max })
}

/// How many goals a group may have: exactly one when the teacher gave it (kept word for word),
/// otherwise 1–2.
fn group_max(teacher: &TeacherObjectives, kind: GoalKind) -> usize {
    if teacher_text(teacher, kind).is_empty() {
        GOAL_GROUP_MAX
    } else {
        1
    }
}

/// The ids a 語言目標 may name as the 內容目標 it serves: `C1`, `C2`… up to `count`.
pub fn content_refs(count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("C{n}")).collect()
}

/// `prep_activity` (version 4), properties in the order they are written:
///
/// `title`; `content_goals` (1–2: `zh`, `en`, `curriculum_codes`), then `language_goals` derived
/// from them (1–2: `supports`, `category`, `zh`, `en`, `relation`, `curriculum_codes`), a group
/// the teacher gave exactly one; `key_vocabulary`; `materials`; `higher_order_questions`;
/// `background`; `steps` (each: `phase`, `title`, `minutes`, `idea`, `grouping`, `roles`,
/// `monitoring`, `skills`, `scaffolding`, `bloom`, `options`, `script`, `stuck_tip`); `review`;
/// `assessment`. Curriculum codes only from `candidates` (enum), every label from its fixed set
/// (enum), every string and array capped.
/// One 教學步驟: the activity schema's `steps` item, and the 教學步驟 part of [`part_schema`].
pub fn step_schema() -> Value {
    let option = obj(vec![
        ("title", s_max(STEP_TITLE_CHARS)),
        ("idea", s_max(IDEA_CHARS)),
        (
            "script",
            strings_max(OPTION_SCRIPT_LINES, SCRIPT_LINE_CHARS),
        ),
        ("minutes", int()),
    ]);
    let role = obj(vec![
        ("role", s_max(ROLE_CHARS)),
        ("task", s_max(ROLE_TASK_CHARS)),
    ]);
    obj(vec![
        ("phase", enum_of(&PHASES)),
        ("title", s_max(STEP_TITLE_CHARS)),
        ("minutes", int()),
        ("idea", s_max(IDEA_CHARS)),
        ("grouping", enum_of(&GROUPINGS)),
        ("roles", array_of(role, 0, ROLES_MAX)),
        ("monitoring", s_max(MONITORING_CHARS)),
        ("skills", array_of(enum_of(&SKILLS), 1, SKILLS.len())),
        ("scaffolding", s_max(SCAFFOLDING_CHARS)),
        ("bloom", array_of(enum_of(&bloom_ids()), 1, STEP_BLOOM_MAX)),
        (
            "options",
            json!({ "type": "array", "items": option, "maxItems": OPTIONS_MAX }),
        ),
        ("script", strings_max(STEP_SCRIPT_LINES, SCRIPT_LINE_CHARS)),
        ("stuck_tip", s_max(STUCK_TIP_CHARS)),
    ])
}

pub fn activity_schema(candidates: &[String], teacher: &TeacherObjectives) -> Value {
    let content_max = group_max(teacher, GoalKind::Content);
    let content_goal = obj(vec![
        ("zh", s_max(GOAL_ZH_CHARS)),
        ("en", s_max(GOAL_EN_CHARS)),
        ("curriculum_codes", codes_schema(candidates, GOAL_CODES_MAX)),
    ]);
    let refs = content_refs(content_max);
    let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
    let categories: Vec<&str> = LanguageCategory::ALL.iter().map(|c| c.label()).collect();
    let language_goal = obj(vec![
        ("supports", enum_of(&refs)),
        ("category", enum_of(&categories)),
        ("zh", s_max(GOAL_ZH_CHARS)),
        ("en", s_max(GOAL_EN_CHARS)),
        ("relation", s_max(RELATION_CHARS)),
        ("curriculum_codes", codes_schema(candidates, GOAL_CODES_MAX)),
    ]);
    let higher: Vec<&str> = HIGHER_ORDER.iter().map(|b| b.as_str()).collect();
    obj(vec![
        ("title", s_max(PLAN_TITLE_CHARS)),
        (
            goals_key(GoalKind::Content),
            array_of(content_goal, GOAL_GROUP_MIN, content_max),
        ),
        (
            goals_key(GoalKind::Language),
            array_of(
                language_goal,
                GOAL_GROUP_MIN,
                group_max(teacher, GoalKind::Language),
            ),
        ),
        (
            "key_vocabulary",
            array_of(
                obj(vec![
                    ("word", s_max(KEY_WORD_CHARS)),
                    ("zh", s_max(KEY_WORD_ZH_CHARS)),
                ]),
                1,
                KEY_WORDS_MAX,
            ),
        ),
        (
            "materials",
            array_of(s_max(MATERIAL_CHARS), 1, MATERIALS_MAX),
        ),
        (
            "higher_order_questions",
            array_of(
                obj(vec![
                    ("question", s_max(QUESTION_CHARS)),
                    ("bloom", enum_of(&higher)),
                ]),
                1,
                QUESTIONS_MAX,
            ),
        ),
        ("background", s_max(BACKGROUND_CHARS)),
        ("steps", array_of(step_schema(), STEPS_MIN, STEPS_MAX)),
        ("review", s_max(REVIEW_CHARS)),
        ("assessment", s_max(REVIEW_CHARS)),
        ("design_reason", s_max(DESIGN_REASON_CHARS)),
    ])
}

/// The part of a plan the teacher edits and Manna rewrites (`crate::prep::plan_part`), in the
/// shape `part_value` gives it: the same caps as the whole plan, so a rewrite can never be longer
/// than what the plan allows. A 教學步驟 is the stored step's own [`step_schema`], with the fields
/// an older plan left empty allowed to stay empty.
pub fn part_schema(plan: &ActivityPlan, part: PartRef) -> Value {
    let higher: Vec<&str> = HIGHER_ORDER.iter().map(|b| b.as_str()).collect();
    match part.part {
        PartKind::Goals => {
            // A goal the teacher wrote is stored up to `TEACHER_GOAL_CHARS` (`goal_chars` in
            // `apply_part`), so the schema must let it back through unchanged; the per-goal check
            // still holds Manna's own goals to their own caps.
            let teacher = plan.goals.iter().any(|g| g.from_teacher);
            let zh = if teacher {
                TEACHER_GOAL_CHARS
            } else {
                GOAL_ZH_CHARS
            };
            let en = if teacher {
                TEACHER_GOAL_CHARS
            } else {
                GOAL_EN_CHARS
            };
            array_of(
                obj(vec![
                    ("zh", s_max(zh)),
                    ("en", s_max(en)),
                    ("relation", s_max(RELATION_CHARS)),
                ]),
                plan.goals.len(),
                plan.goals.len(),
            )
        }
        PartKind::Prepare => obj(vec![
            (
                "key_vocabulary",
                array_of(
                    obj(vec![
                        ("word", s_max(KEY_WORD_CHARS)),
                        ("zh", s_max(KEY_WORD_ZH_CHARS)),
                    ]),
                    0,
                    KEY_WORDS_MAX,
                ),
            ),
            (
                "materials",
                array_of(s_max(MATERIAL_CHARS), 0, MATERIALS_MAX),
            ),
            (
                "higher_order_questions",
                array_of(
                    obj(vec![
                        ("question", s_max(QUESTION_CHARS)),
                        ("bloom", enum_of(&higher)),
                    ]),
                    0,
                    QUESTIONS_MAX,
                ),
            ),
            ("background", s_max(BACKGROUND_CHARS)),
        ]),
        PartKind::Step => match part.index.and_then(|i| plan.steps.get(i)) {
            Some(step) => stored_step_schema(step),
            None => step_schema(),
        },
        PartKind::Review => obj(vec![
            ("review", s_max(REVIEW_CHARS)),
            ("assessment", s_max(REVIEW_CHARS)),
        ]),
    }
}

/// The schema of one stored 教學步驟: [`step_schema`], except where the step itself is empty —
/// steps of older plans have `grouping: ""` and no `skills` or `bloom` (`clean_step` keeps them
/// that way), and the schema must let Manna copy such a step back instead of making it invent
/// them.
fn stored_step_schema(step: &Step) -> Value {
    let mut schema = step_schema();
    let props = schema
        .get_mut("properties")
        .and_then(Value::as_object_mut)
        .expect("the step schema has properties");
    if step.grouping.is_empty() {
        let grouping = props.get_mut("grouping").expect("grouping");
        grouping["enum"]
            .as_array_mut()
            .expect("the grouping enum")
            .push(json!(""));
    }
    for (key, empty) in [
        ("skills", step.skills.is_empty()),
        ("bloom", step.bloom.is_empty()),
    ] {
        if empty {
            props.get_mut(key).expect(key)["minItems"] = json!(0);
        }
    }
    schema
}

/// `prep_ask`.
pub fn ask_schema() -> Value {
    obj(vec![
        (
            "paragraphs",
            json!({
                "type": "array",
                "items": s_max(ANSWER_PARAGRAPH_CHARS),
                "minItems": 1,
                "maxItems": ANSWER_PARAGRAPHS,
            }),
        ),
        ("follow_ups", strings_max(FOLLOW_UPS_MAX, FOLLOW_UP_CHARS)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_plan(goals: Vec<Goal>, steps: Vec<Step>) -> ActivityPlan {
        serde_json::from_value(json!({
            "title": "課文教學",
            "goals": goals,
            "steps": steps,
            "curriculum": [],
        }))
        .expect("the plan")
    }

    fn goal(from_teacher: bool) -> Goal {
        serde_json::from_value(json!({
            "zh": "學生能讀懂課文。",
            "en": "Students read the text.",
            "curriculum_codes": [],
            "from_teacher": from_teacher,
        }))
        .expect("the goal")
    }

    fn step(grouping: &str, skills: Vec<&str>, bloom: Vec<&str>) -> Step {
        serde_json::from_value(json!({
            "phase": PHASE_WARMUP,
            "title": "引起動機",
            "minutes": 5,
            "idea": "老師問與課文有關的問題。",
            "grouping": grouping,
            "skills": skills,
            "bloom": bloom,
            "options": [],
            "script": [],
            "stuck_tip": "",
        }))
        .expect("the step")
    }

    /// The `maxLength` of one goal field of the 目標 part.
    fn goal_max(schema: &Value, field: &str) -> usize {
        schema["items"]["properties"][field]["maxLength"]
            .as_u64()
            .expect("maxLength") as usize
    }

    #[test]
    fn part_schema_lets_the_stored_part_through() {
        // (a) a goal the teacher wrote is stored up to `TEACHER_GOAL_CHARS`.
        for (from_teacher, zh, en) in [
            (true, TEACHER_GOAL_CHARS, TEACHER_GOAL_CHARS),
            (false, GOAL_ZH_CHARS, GOAL_EN_CHARS),
        ] {
            let p = stored_plan(vec![goal(false), goal(from_teacher)], vec![]);
            let schema = part_schema(
                &p,
                PartRef {
                    part: PartKind::Goals,
                    index: Some(0),
                },
            );
            assert_eq!(goal_max(&schema, "zh"), zh);
            assert_eq!(goal_max(&schema, "en"), en);
        }

        // (b) a step of an older plan has no grouping, skills or Bloom levels.
        for (s, empty) in [
            (step("", vec![], vec![]), true),
            (
                step(GROUP_CLASS, vec!["聽"], vec![Bloom::ALL[0].as_str()]),
                false,
            ),
        ] {
            let p = stored_plan(vec![], vec![s]);
            let schema = part_schema(
                &p,
                PartRef {
                    part: PartKind::Step,
                    index: Some(0),
                },
            );
            let grouping: Vec<Value> = schema["properties"]["grouping"]["enum"]
                .as_array()
                .expect("the grouping enum")
                .clone();
            assert_eq!(grouping.contains(&json!("")), empty);
            let min = if empty { 0 } else { 1 };
            assert_eq!(schema["properties"]["skills"]["minItems"], json!(min));
            assert_eq!(schema["properties"]["bloom"]["minItems"], json!(min));
        }
    }
}
