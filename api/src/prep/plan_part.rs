//! One part of a 課堂活動 ([`ActivityPlan`]): the 學習目標, the 課前準備, one 教學步驟 or the
//! 複習與評量, which the teacher edits one at a time (issue #351). [`apply_part`] checks an edited
//! part and stores it, and it is also what a part Manna rewrites goes through (step 3 of #351),
//! so the teacher's edit and Manna's follow the same rules.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::prep::plan::*;
use crate::text::clean_text;

// ---------------------------------------------------------------- the parts

/// The four kinds of part the web card draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Goals,
    Prepare,
    Step,
    Review,
}

/// Which part: `index` only (and always) for a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartRef {
    pub part: PartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
}

/// What a teacher edits in a goal: its kind, codes, category, `supports` and `from_teacher` stay
/// as they were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalText {
    pub zh: String,
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub relation: String,
}

/// 課前準備 as a teacher edits it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prepare {
    #[serde(default)]
    pub key_vocabulary: Vec<KeyWord>,
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub higher_order_questions: Vec<HigherQuestion>,
    #[serde(default)]
    pub background: String,
}

/// 複習與評量 as a teacher edits it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    #[serde(default)]
    pub review: String,
    #[serde(default)]
    pub assessment: String,
}

// ---------------------------------------------------------------- reading and writing

/// The part as JSON, the shape the client edits.
pub fn part_value(plan: &ActivityPlan, part: PartRef) -> Result<Value, String> {
    checked(plan, part)?;
    match part.part {
        PartKind::Goals => to_value(
            &plan
                .goals
                .iter()
                .map(|g| GoalText {
                    zh: g.zh.clone(),
                    en: g.en.clone(),
                    relation: g.relation.clone(),
                })
                .collect::<Vec<GoalText>>(),
        ),
        PartKind::Prepare => to_value(&Prepare {
            key_vocabulary: plan.key_vocabulary.clone(),
            materials: plan.materials.clone(),
            higher_order_questions: plan.higher_order_questions.clone(),
            background: plan.background.clone(),
        }),
        PartKind::Step => {
            let index = step_index(plan, part)?;
            to_value(&plan.steps[index])
        }
        PartKind::Review => to_value(&Review {
            review: plan.review.clone(),
            assessment: plan.assessment.clone(),
        }),
    }
}

/// `value` read into the part's edit type and written back, so a `before` the client sent without
/// the keys that default compares equal to [`part_value`]. No checks on the content.
pub fn normalised(part: PartRef, value: &Value) -> Result<Value, String> {
    let out: Value = match part.part {
        PartKind::Goals => json!(read::<Vec<GoalText>>(value)?),
        PartKind::Prepare => json!(read::<Prepare>(value)?),
        PartKind::Step => json!(read::<Step>(value)?),
        PartKind::Review => json!(read::<Review>(value)?),
    };
    Ok(out)
}

/// Checks `after` and puts it into `plan`. Nothing is cut silently: a text longer than its limit
/// is an error, not shortened.
pub fn apply_part(plan: &mut ActivityPlan, part: PartRef, after: &Value) -> Result<(), String> {
    checked(plan, part)?;
    match part.part {
        PartKind::Goals => apply_goals(plan, &read::<Vec<GoalText>>(after)?),
        PartKind::Prepare => apply_prepare(plan, &read::<Prepare>(after)?),
        PartKind::Step => apply_step(plan, part, &read::<Step>(after)?),
        PartKind::Review => {
            let r: Review = read(after)?;
            within("複習", &r.review, REVIEW_CHARS)?;
            within("評量", &r.assessment, REVIEW_CHARS)?;
            plan.review = clean_text(&r.review, REVIEW_CHARS);
            plan.assessment = clean_text(&r.assessment, REVIEW_CHARS);
            Ok(())
        }
    }
}

/// How the part is named to a teacher and in logs.
pub fn part_label(plan: &ActivityPlan, part: PartRef) -> String {
    match part.part {
        PartKind::Goals => "學習目標".to_string(),
        PartKind::Prepare => "課前準備".to_string(),
        PartKind::Review => "複習與評量".to_string(),
        PartKind::Step => {
            let n = part.index.map_or(0, |i| i + 1);
            match part.index.and_then(|i| plan.steps.get(i)) {
                Some(step) => format!("第 {n} 步「{}」", step.title.trim()),
                None => format!("第 {n} 步"),
            }
        }
    }
}

// ---------------------------------------------------------------- checks

fn to_value<T: Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|_| "這一部分的格式不對。".to_string())
}

/// A text longer than its limit is an error, not shortened.
fn within(label: &str, s: &str, max: usize) -> Result<(), String> {
    if s.trim().chars().count() > max {
        Err(format!("「{label}」最多 {max} 個字。"))
    } else {
        Ok(())
    }
}

fn within_minutes(m: i64) -> Result<(), String> {
    if (MINUTES_MIN..=MINUTES_MAX).contains(&m) {
        Ok(())
    } else {
        Err(format!(
            "每一步的時間是 {MINUTES_MIN} 到 {MINUTES_MAX} 分鐘。"
        ))
    }
}

/// The step `part` names, or the error a teacher reads.
fn step_index(plan: &ActivityPlan, part: PartRef) -> Result<usize, String> {
    match part.index {
        Some(i) if i < plan.steps.len() => Ok(i),
        _ => Err("找不到這個步驟。".to_string()),
    }
}

fn checked(plan: &ActivityPlan, part: PartRef) -> Result<(), String> {
    if part.part != PartKind::Step && part.index.is_some() {
        return Err("只有步驟有 index。".to_string());
    }
    if part.part == PartKind::Step {
        step_index(plan, part)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the four parts

fn apply_goals(plan: &mut ActivityPlan, goals: &[GoalText]) -> Result<(), String> {
    if goals.len() != plan.goals.len() {
        return Err("目標的數量不能改。".to_string());
    }
    // A goal the teacher wrote is stored up to `TEACHER_GOAL_CHARS`, so editing it may be that
    // long too; the others keep the model's limits.
    for (g, t) in plan.goals.iter().zip(goals) {
        within(
            "學習目標（中文）",
            &t.zh,
            goal_chars(g.from_teacher, GOAL_ZH_CHARS),
        )?;
        within(
            "學習目標（英文）",
            &t.en,
            goal_chars(g.from_teacher, GOAL_EN_CHARS),
        )?;
        within("目標的關係", &t.relation, RELATION_CHARS)?;
        if t.zh.trim().is_empty() && t.en.trim().is_empty() {
            return Err("目標不能空白，請寫中文或英文。".to_string());
        }
    }
    for (g, t) in plan.goals.iter_mut().zip(goals) {
        g.zh = clean_text(&t.zh, goal_chars(g.from_teacher, GOAL_ZH_CHARS));
        g.en = clean_text(&t.en, goal_chars(g.from_teacher, GOAL_EN_CHARS));
        g.relation = if g.kind == Some(GoalKind::Language) {
            clean_text(&t.relation, RELATION_CHARS)
        } else {
            String::new()
        };
    }
    Ok(())
}

/// How long a goal's `zh` or `en` may be: a goal the teacher wrote is kept as written, up to the
/// length of the objective field; otherwise the language's own limit, given by `default`.
fn goal_chars(from_teacher: bool, default: usize) -> usize {
    if from_teacher {
        TEACHER_GOAL_CHARS
    } else {
        default
    }
}

fn apply_prepare(plan: &mut ActivityPlan, p: &Prepare) -> Result<(), String> {
    let words: Vec<&KeyWord> = p
        .key_vocabulary
        .iter()
        .filter(|w| !w.word.trim().is_empty())
        .collect();
    if words.len() > KEY_WORDS_MAX {
        return Err(format!("關鍵字彙最多 {KEY_WORDS_MAX} 個。"));
    }
    for w in &words {
        within("關鍵字彙", &w.word, KEY_WORD_CHARS)?;
        within("關鍵字彙的中文", &w.zh, KEY_WORD_ZH_CHARS)?;
    }
    let materials: Vec<&String> = p
        .materials
        .iter()
        .filter(|m| !m.trim().is_empty())
        .collect();
    if materials.len() > MATERIALS_MAX {
        return Err(format!("教材與教具最多 {MATERIALS_MAX} 項。"));
    }
    for m in &materials {
        within("教材與教具", m, MATERIAL_CHARS)?;
    }
    let questions: Vec<&HigherQuestion> = p
        .higher_order_questions
        .iter()
        .filter(|q| !q.question.trim().is_empty())
        .collect();
    if questions.len() > QUESTIONS_MAX {
        return Err(format!("高層次問題最多 {QUESTIONS_MAX} 個。"));
    }
    for q in &questions {
        within("高層次問題", &q.question, QUESTION_CHARS)?;
        if !HIGHER_ORDER.contains(&q.bloom) {
            return Err("高層次問題的層次只能是分析、評鑑或創造。".to_string());
        }
    }
    within("背景連結", &p.background, BACKGROUND_CHARS)?;
    plan.key_vocabulary = words
        .iter()
        .map(|w| KeyWord {
            word: clean_text(&w.word, KEY_WORD_CHARS),
            zh: clean_text(&w.zh, KEY_WORD_ZH_CHARS),
        })
        .collect();
    plan.materials = materials
        .iter()
        .map(|m| clean_text(m, MATERIAL_CHARS))
        .collect();
    plan.higher_order_questions = questions
        .iter()
        .map(|q| HigherQuestion {
            question: clean_text(&q.question, QUESTION_CHARS),
            bloom: q.bloom,
        })
        .collect();
    plan.background = clean_text(&p.background, BACKGROUND_CHARS);
    Ok(())
}

fn apply_step(plan: &mut ActivityPlan, part: PartRef, s: &Step) -> Result<(), String> {
    let index = step_index(plan, part)?;
    // A step the model left without a title stays that way; a teacher does not have to give one.
    if s.title.trim().is_empty() && !plan.steps[index].title.trim().is_empty() {
        return Err("步驟要有名稱。".to_string());
    }
    within("步驟名稱", &s.title, STEP_TITLE_CHARS)?;
    within_minutes(s.minutes)?;
    within("教學思路", &s.idea, IDEA_CHARS)?;
    let script: Vec<&String> = s.script.iter().filter(|l| !l.trim().is_empty()).collect();
    if script.len() > STEP_SCRIPT_LINES {
        return Err(format!("建議腳本最多 {STEP_SCRIPT_LINES} 行。"));
    }
    for l in &script {
        within("建議腳本", l, SCRIPT_LINE_CHARS)?;
    }
    within("卡住了怎麼辦", &s.stuck_tip, STUCK_TIP_CHARS)?;
    let grouping = s.grouping.trim();
    if !grouping.is_empty() && !GROUPINGS.contains(&grouping) {
        return Err("分組方式不對。".to_string());
    }
    // A role with neither a 角色 nor a 工作 is not a role; one with only one of the two is an
    // edit the teacher has to finish.
    let roles: Vec<&Role> = s
        .roles
        .iter()
        .filter(|r| !(r.role.trim().is_empty() && r.task.trim().is_empty()))
        .collect();
    for r in &roles {
        if r.role.trim().is_empty() || r.task.trim().is_empty() {
            return Err("每個角色都要寫角色和工作。".to_string());
        }
    }
    match grouping {
        GROUP_PAIR => roles_ok(roles.len(), 2)?,
        GROUP_SMALL => roles_ok(roles.len(), ROLES_MAX)?,
        _ => {}
    }
    for r in &roles {
        within("角色", &r.role, ROLE_CHARS)?;
        within("角色的工作", &r.task, ROLE_TASK_CHARS)?;
    }
    within("教師巡視", &s.monitoring, MONITORING_CHARS)?;
    within("鷹架", &s.scaffolding, SCAFFOLDING_CHARS)?;
    for sk in &s.skills {
        if !SKILLS.contains(&sk.trim()) {
            return Err("語言技能只能是聽、說、讀、寫。".to_string());
        }
    }
    if s.bloom.len() > STEP_BLOOM_MAX {
        return Err(format!("每一步最多 {STEP_BLOOM_MAX} 個 Bloom 層次。"));
    }
    if s.options.len() > OPTIONS_MAX {
        return Err(format!("選項最多 {OPTIONS_MAX} 個。"));
    }
    for o in &s.options {
        within("選項名稱", &o.title, STEP_TITLE_CHARS)?;
        within("選項說明", &o.idea, IDEA_CHARS)?;
        within_minutes(o.minutes)?;
        let lines: Vec<&String> = o.script.iter().filter(|l| !l.trim().is_empty()).collect();
        if lines.len() > OPTION_SCRIPT_LINES {
            return Err(format!("選項腳本最多 {OPTION_SCRIPT_LINES} 行。"));
        }
        for l in &lines {
            within("建議腳本", l, SCRIPT_LINE_CHARS)?;
        }
    }
    // The phase stays the one the step had: a teacher does not move a step to another phase, and
    // `clean_step` drops the 選項 by phase.
    let raw = RawStep {
        phase: plan.steps[index].phase.clone(),
        title: s.title.clone(),
        minutes: s.minutes,
        idea: s.idea.clone(),
        grouping: s.grouping.clone(),
        roles: roles
            .iter()
            .map(|r| RawRole {
                role: r.role.clone(),
                task: r.task.clone(),
            })
            .collect(),
        monitoring: s.monitoring.clone(),
        skills: s.skills.clone(),
        scaffolding: s.scaffolding.clone(),
        bloom: s.bloom.iter().map(|b| b.as_str().to_string()).collect(),
        options: s
            .options
            .iter()
            .map(|o| RawOption {
                title: o.title.clone(),
                idea: o.idea.clone(),
                script: o.script.clone(),
                minutes: o.minutes,
            })
            .collect(),
        script: s.script.clone(),
        stuck_tip: s.stuck_tip.clone(),
    };
    plan.steps[index] = clean_step(&raw);
    Ok(())
}

fn roles_ok(n: usize, max: usize) -> Result<(), String> {
    if n > max {
        Err(format!("這種分組最多 {max} 個角色。"))
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::bloom::Bloom;
    use serde_json::json;

    fn plan() -> ActivityPlan {
        let mut p = ActivityPlan {
            title: "Harbour".to_string(),
            goals: vec![
                Goal::new(
                    GoalKind::Content,
                    "學生能讀懂課文",
                    "Students can read the text",
                    vec!["C1".to_string()],
                ),
                Goal::new(
                    GoalKind::Language,
                    "學生能用過去式描述經驗",
                    "Students use the past tense",
                    vec![],
                ),
            ],
            key_vocabulary: vec![KeyWord {
                word: "harbour".to_string(),
                zh: "港口".to_string(),
            }],
            materials: vec!["課本".to_string()],
            higher_order_questions: vec![HigherQuestion {
                question: "Why did the city change?".to_string(),
                bloom: Bloom::Analyze,
            }],
            background: "學生去過港口".to_string(),
            steps: vec![
                Step {
                    phase: PHASE_WARMUP.to_string(),
                    title: "Warm-up".to_string(),
                    minutes: 5,
                    idea: "connect".to_string(),
                    options: vec![StepOption {
                        title: "選項一".to_string(),
                        idea: "看圖片".to_string(),
                        script: vec!["Look at the picture".to_string()],
                        minutes: 3,
                    }],
                    script: vec![],
                    stuck_tip: String::new(),
                    bloom: vec![],
                    grouping: GROUP_CLASS.to_string(),
                    roles: vec![],
                    monitoring: String::new(),
                    skills: vec![],
                    scaffolding: String::new(),
                },
                Step {
                    phase: PHASE_DEVELOP.to_string(),
                    title: "Read".to_string(),
                    minutes: 20,
                    idea: "read".to_string(),
                    options: vec![],
                    script: vec!["Read the text".to_string()],
                    stuck_tip: "看標題".to_string(),
                    bloom: vec![Bloom::Analyze],
                    grouping: GROUP_PAIR.to_string(),
                    roles: vec![
                        Role {
                            role: "夥伴 A".to_string(),
                            task: "讀第一段".to_string(),
                        },
                        Role {
                            role: "夥伴 B".to_string(),
                            task: "讀第二段".to_string(),
                        },
                    ],
                    monitoring: String::new(),
                    skills: vec!["說".to_string(), "讀".to_string()],
                    scaffolding: "句型".to_string(),
                },
            ],
            review: "字卡複習".to_string(),
            assessment: "口頭回饋".to_string(),
            curriculum: vec![],
        };
        p.goals[1].relation = "學生要用過去式，才能描述經驗".to_string();
        p
    }

    fn pref(kind: PartKind, index: Option<usize>) -> PartRef {
        PartRef { part: kind, index }
    }

    fn step_json() -> Value {
        json!({
            "phase": PHASE_DEVELOP,
            "title": "Read",
            "minutes": 20,
            "idea": "read",
            "script": ["Read the text"],
            "stuck_tip": "看標題",
            "bloom": ["analyze"],
            "grouping": GROUP_PAIR,
            "roles": [{"role": "夥伴 A", "task": "讀第一段"}],
            "monitoring": "",
            "skills": ["說", "讀"],
            "scaffolding": "句型",
            "options": [],
        })
    }

    fn step_with(field: &str, value: Value) -> Value {
        let mut v = step_json();
        v[field] = value;
        v
    }

    #[test]
    fn writing_a_part_back_unchanged_leaves_the_plan_the_same() {
        for part in [
            pref(PartKind::Goals, None),
            pref(PartKind::Prepare, None),
            pref(PartKind::Step, Some(1)),
            pref(PartKind::Review, None),
        ] {
            let mut p = plan();
            let before = part_value(&p, part).unwrap();
            apply_part(&mut p, part, &before).unwrap();
            assert_eq!(p, plan());
        }
    }

    #[test]
    fn normalised_fills_in_the_keys_that_default() {
        let mut p = plan();
        p.steps[1].bloom = vec![];
        p.steps[1].grouping = String::new();
        p.steps[1].roles = vec![];
        p.steps[1].monitoring = String::new();
        p.steps[1].skills = vec![];
        p.steps[1].scaffolding = String::new();
        let mut step = part_value(&p, pref(PartKind::Step, Some(1))).unwrap();
        for key in [
            "bloom",
            "grouping",
            "roles",
            "monitoring",
            "skills",
            "scaffolding",
        ] {
            step.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(
            normalised(pref(PartKind::Step, Some(1)), &step).unwrap(),
            part_value(&p, pref(PartKind::Step, Some(1))).unwrap()
        );
        let goal = json!([{ "zh": "學生能讀懂課文" }]);
        assert_eq!(
            normalised(pref(PartKind::Goals, None), &goal).unwrap(),
            json!([{ "zh": "學生能讀懂課文", "en": "", "relation": "" }])
        );
    }

    #[test]
    fn apply_part_rejects_a_part_that_is_out_of_range() {
        let long_zh = "長".repeat(GOAL_ZH_CHARS + 1);
        let cases: Vec<(PartRef, Value, String)> = vec![
            (
                pref(PartKind::Goals, None),
                json!([{ "zh": "學生能讀懂課文" }]),
                "目標的數量不能改。".to_string(),
            ),
            (
                pref(PartKind::Goals, None),
                json!([{ "zh": "學生能讀懂課文" }, { "zh": "", "en": "" }]),
                "目標不能空白，請寫中文或英文。".to_string(),
            ),
            (
                pref(PartKind::Goals, None),
                json!([{ "zh": long_zh }, { "zh": "x" }]),
                format!("「學習目標（中文）」最多 {GOAL_ZH_CHARS} 個字。"),
            ),
            (
                pref(PartKind::Prepare, None),
                json!({
                    "key_vocabulary": (0..KEY_WORDS_MAX + 1)
                        .map(|i| json!({ "word": format!("w{i}"), "zh": "" }))
                        .collect::<Vec<_>>(),
                }),
                format!("關鍵字彙最多 {KEY_WORDS_MAX} 個。"),
            ),
            (
                pref(PartKind::Prepare, None),
                json!({ "higher_order_questions": [{ "question": "Why?", "bloom": "remember" }] }),
                "高層次問題的層次只能是分析、評鑑或創造。".to_string(),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("title", json!("")),
                "步驟要有名稱。".to_string(),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("minutes", json!(0)),
                format!("每一步的時間是 {MINUTES_MIN} 到 {MINUTES_MAX} 分鐘。"),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("minutes", json!(MINUTES_MAX + 1)),
                format!("每一步的時間是 {MINUTES_MIN} 到 {MINUTES_MAX} 分鐘。"),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("script", json!(["a", "b", "c", "d", "e", "f", "g"])),
                format!("建議腳本最多 {STEP_SCRIPT_LINES} 行。"),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("grouping", json!("全班一起")),
                "分組方式不對。".to_string(),
            ),
            (
                pref(PartKind::Step, Some(1)),
                step_with("skills", json!(["看"])),
                "語言技能只能是聽、說、讀、寫。".to_string(),
            ),
            (
                pref(PartKind::Step, Some(1)),
                {
                    let mut v = step_json();
                    v["grouping"] = json!(GROUP_SMALL);
                    v["roles"] = json!([{ "role": "組長", "task": "  " }]);
                    v
                },
                "每個角色都要寫角色和工作。".to_string(),
            ),
            (
                pref(PartKind::Step, Some(9)),
                step_json(),
                "找不到這個步驟。".to_string(),
            ),
        ];
        for (part, after, message) in cases {
            let mut p = plan();
            assert_eq!(apply_part(&mut p, part, &after).err(), Some(message));
        }
    }

    #[test]
    fn a_goal_edit_keeps_what_the_teacher_did_not_touch() {
        let mut p = plan();
        p.goals[0].from_teacher = true;
        p.goals[1].category = Some(LanguageCategory::Strategy);
        p.goals[1].supports = Some(1);
        let long = "課".repeat(250);
        let after = json!([
            { "zh": long.clone(), "en": "Students read for gist" },
            { "zh": "學生能用過去式描述經驗", "en": "Students use the past tense", "relation": "學生要用過去式，才能讀懂課文" },
        ]);
        apply_part(&mut p, pref(PartKind::Goals, None), &after).unwrap();
        assert_eq!(p.goals[0].zh, long);
        assert_eq!(p.goals[0].curriculum_codes, vec!["C1".to_string()]);
        assert!(p.goals[0].from_teacher);
        assert_eq!(p.goals[0].relation, "");
        assert_eq!(p.goals[1].category, Some(LanguageCategory::Strategy));
        assert_eq!(p.goals[1].supports, Some(1));
        assert_eq!(p.goals[1].relation, "學生要用過去式，才能讀懂課文");
    }

    #[test]
    fn a_step_edit_keeps_its_phase_and_drops_what_the_grouping_does_not_allow() {
        let mut p = plan();
        let after = json!({
            "phase": PHASE_WRAP_UP,
            "title": "Read and retell",
            "minutes": 20,
            "idea": "read",
            "script": ["Read the text"],
            "stuck_tip": "看標題",
            "bloom": ["analyze"],
            "grouping": GROUP_CLASS,
            "roles": [{ "role": "夥伴 A", "task": "讀第一段" }],
            "monitoring": "",
            "skills": ["說", "讀"],
            "scaffolding": "句型",
            "options": [{ "title": "選項一", "idea": "看圖片", "script": ["Look"], "minutes": 3 }],
        });
        apply_part(&mut p, pref(PartKind::Step, Some(1)), &after).unwrap();
        assert_eq!(p.steps[1].phase, PHASE_DEVELOP);
        assert!(p.steps[1].options.is_empty());
        assert!(p.steps[1].roles.is_empty());
        assert_eq!(p.steps[1].grouping, GROUP_CLASS);
    }

    #[test]
    fn empty_rows_are_dropped_in_prepare() {
        let mut p = plan();
        let after = json!({
            "key_vocabulary": [
                { "word": "harbour", "zh": "港口" },
                { "word": "  ", "zh": "空的" },
            ],
            "materials": ["課本", "  "],
            "higher_order_questions": [
                { "question": "Why?", "bloom": "analyze" },
                { "question": "  ", "bloom": "create" },
            ],
            "background": "學生去過港口",
        });
        apply_part(&mut p, pref(PartKind::Prepare, None), &after).unwrap();
        assert_eq!(
            p.key_vocabulary,
            vec![KeyWord {
                word: "harbour".to_string(),
                zh: "港口".to_string(),
            }]
        );
        assert_eq!(p.materials, vec!["課本".to_string()]);
        assert_eq!(
            p.higher_order_questions,
            vec![HigherQuestion {
                question: "Why?".to_string(),
                bloom: Bloom::Analyze,
            }]
        );
    }
}
