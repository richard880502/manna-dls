use super::*;
use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::objectives::TeacherObjectives;
use crate::worksheet::{Bloom, Output};

fn role(role: &str, task: &str) -> RawRole {
    RawRole {
        role: role.into(),
        task: task.into(),
    }
}

fn raw_step(phase: &str, minutes: i64, options: usize) -> RawStep {
    RawStep {
        phase: phase.into(),
        title: format!("**{phase}**"),
        minutes,
        idea: "想法".into(),
        grouping: GROUP_CLASS.into(),
        roles: vec![],
        monitoring: String::new(),
        skills: SKILLS.iter().map(|s| s.to_string()).collect(),
        scaffolding: "示範".into(),
        bloom: vec![
            "evaluate".into(),
            "remember".into(),
            "Thinking".into(),
            "remember".into(),
            "apply".into(),
            "create".into(),
        ],
        options: (0..options)
            .map(|i| RawOption {
                title: format!("選項{i}"),
                idea: "做法".into(),
                script: vec!["Look at this.".into(); 6],
                minutes: 99,
            })
            .collect(),
        script: vec!["Hello.".into(); 9],
        stuck_tip: String::new(),
    }
}

fn candidates() -> Vec<CurriculumRef> {
    vec![
        CurriculumRef {
            code: "A-1".into(),
            text: "條文一".into(),
        },
        CurriculumRef {
            code: "B-2".into(),
            text: "條文二".into(),
        },
    ]
}

fn raw_goal(zh: &str, en: &str, codes: &[&str]) -> RawGoal {
    RawGoal {
        zh: zh.into(),
        en: en.into(),
        curriculum_codes: codes.iter().map(|c| c.to_string()).collect(),
        ..RawGoal::default()
    }
}

/// A 語言目標 serving `supports` (`"C1"`…), of `category`, with its relation.
fn raw_language(supports: &str, category: &str, zh: &str, en: &str, relation: &str) -> RawGoal {
    RawGoal {
        supports: supports.into(),
        category: category.into(),
        relation: relation.into(),
        ..raw_goal(zh, en, &[])
    }
}

/// Steps that keep every A2/A3 rule: 兩人一組 (two partners), 小組 (four roles, monitored),
/// 個人, and all four skills.
fn steps() -> Vec<RawStep> {
    let mut warm = raw_step(PHASE_WARMUP, 5, 0);
    warm.grouping = GROUP_PAIR.into();
    warm.roles = vec![role("夥伴 A", "描述圖片"), role("夥伴 B", "猜主題")];
    let mut develop = raw_step(PHASE_DEVELOP, 30, 0);
    develop.grouping = GROUP_SMALL.into();
    develop.roles = vec![
        role("主持", "帶討論"),
        role("記錄", "寫重點"),
        role("計時", "提醒時間"),
        role("報告", "向全班說明"),
    ];
    develop.monitoring = "巡視各組".into();
    let mut wrap = raw_step(PHASE_WRAP_UP, 10, 0);
    wrap.grouping = GROUP_SOLO.into();
    vec![warm, develop, wrap]
}

fn content_main() -> RawGoal {
    raw_goal(
        "學生能說出各段的重點",
        "Students will be able to tell the main point of each paragraph.",
        &[],
    )
}

fn strategy() -> RawGoal {
    raw_language(
        "C1",
        "學習策略",
        "學生能在讀不懂時重讀並畫出關鍵句",
        "Students will be able to reread and underline the key sentence.",
        "學生要用重讀並畫出關鍵句的策略，才能說出各段的重點。",
    )
}

fn plan_with(content: Vec<RawGoal>, language: Vec<RawGoal>, steps: Vec<RawStep>) -> RawPlan {
    RawPlan {
        design_reason: String::new(),
        title: "計畫".into(),
        content_goals: content,
        language_goals: language,
        key_vocabulary: vec![],
        materials: vec![],
        higher_order_questions: vec![],
        background: "借東西的經驗".into(),
        steps,
        review: String::new(),
        assessment: String::new(),
    }
}

fn none() -> TeacherObjectives {
    TeacherObjectives::default()
}

#[test]
fn plan_is_cleaned_and_codes_come_from_the_candidates() {
    let mut raw = plan_with(
        vec![raw_goal(
            "學生能說出主旨",
            "Students will be able to tell the main idea.",
            &["B-2", "MADE-UP", "B-2"],
        )],
        vec![raw_language(
            "C1",
            "學習策略",
            "學生能先看標題預測主旨",
            "Students will be able to predict the main idea from the title.",
            "學生要用先看標題再預測的策略，才能說出主旨",
        )],
        vec![
            raw_step(PHASE_WARMUP, 0, 5),
            raw_step("暖身", 5, 0),
            raw_step(PHASE_DEVELOP, 80, 2),
            raw_step(PHASE_WRAP_UP, 10, 0),
        ],
    );
    raw.steps[0].grouping = GROUP_PAIR.into();
    raw.steps[0].roles = vec![
        role("夥伴 A", "說"),
        role("夥伴 B", "聽"),
        role("多的", "x"),
    ];
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(plan.goals[0].curriculum_codes, ["B-2"]);
    assert_eq!(
        plan.curriculum,
        vec![CurriculumRef {
            code: "B-2".into(),
            text: "條文二".into()
        }]
    );
    let phases: Vec<&str> = plan.steps.iter().map(|s| s.phase.as_str()).collect();
    assert_eq!(phases, [PHASE_WARMUP, PHASE_DEVELOP, PHASE_WRAP_UP]);
    assert_eq!(plan.steps[0].minutes, 1);
    assert_eq!(plan.steps[1].minutes, 50);
    assert_eq!(plan.steps[0].options.len(), 3);
    assert_eq!(plan.steps[0].options[0].script.len(), 4);
    assert_eq!(plan.steps[0].options[0].minutes, 50);
    assert!(plan.steps[1].options.is_empty());
    assert_eq!(plan.steps[0].script.len(), 6);
    assert_eq!(plan.steps[0].title, PHASE_WARMUP);
    // A pair keeps two partners.
    assert_eq!(plan.steps[0].roles.len(), 2);
    // At most three levels, the first ones written, in Bloom order.
    assert_eq!(
        plan.steps[0].bloom,
        [Bloom::Remember, Bloom::Apply, Bloom::Evaluate]
    );
    let ideas = warmup_ideas(&plan);
    assert_eq!(ideas.len(), 3);
    assert_eq!(ideas[0], "選項0：做法");
}

#[test]
fn a_plan_without_enough_steps_is_retried() {
    let raw = plan_with(vec![], vec![], vec![raw_step(PHASE_WARMUP, 5, 0)]);
    let err = clean_plan(&raw, &candidates(), &none()).unwrap_err();
    assert!(
        err.contains("content_goals") && err.contains("language_goals") && err.contains("steps"),
        "{err}"
    );
}

#[test]
fn goals_come_in_two_groups_of_at_most_two_in_both_languages() {
    let raw = plan_with(
        vec![
            raw_goal(
                "學生能說出**主旨**",
                "Students will be able to tell the main idea.",
                &["A-1"],
            ),
            // Not Chinese / not English: dropped.
            raw_goal("Students can retell.", "Students can retell.", &[]),
            raw_goal("學生能說出原因", "學生能說出原因", &[]),
            raw_goal("學生能說出原因", "", &[]),
            raw_goal(
                "學生能比較兩個角色",
                "Students will be able to compare the two characters.",
                &[],
            ),
            // A third usable one: R1 keeps two.
            raw_goal(
                "學生能評論結局",
                "Students will be able to comment on the ending.",
                &[],
            ),
        ],
        vec![raw_language(
            "C1",
            "學習策略",
            &format!("學生能{}", "重讀".repeat(100)),
            &format!("Students will be able to {}", "a".repeat(300)),
            "學生要用重讀的策略，才能說出主旨",
        )],
        steps(),
    );
    let mut raw = raw;
    raw.language_goals[0].curriculum_codes =
        vec!["B-2".into(), "A-1".into(), "MADE-UP".into(), "B-2".into()];
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let kinds: Vec<Option<GoalKind>> = plan.goals.iter().map(|g| g.kind).collect();
    assert_eq!(
        kinds,
        [
            Some(GoalKind::Content),
            Some(GoalKind::Content),
            Some(GoalKind::Language),
        ],
        "at most two per group, the content goals first"
    );
    assert_eq!(plan.goals[0].zh, "學生能說出主旨");
    assert_eq!(
        plan.goals[0].en,
        "Students will be able to tell the main idea."
    );
    assert_eq!(plan.goals[1].zh, "學生能比較兩個角色");
    let language = &plan.goals[2];
    assert_eq!(language.zh.chars().count(), GOAL_ZH_CHARS);
    assert_eq!(language.en.chars().count(), GOAL_EN_CHARS);
    assert_eq!(language.curriculum_codes, ["B-2", "A-1"]);
    assert_eq!(language.category, Some(LanguageCategory::Strategy));
    assert_eq!(language.supports, Some(1));
    assert_eq!(language.relation, "學生要用重讀的策略，才能說出主旨");
    // Every cited code is listed, in the candidates' order.
    let listed: Vec<&str> = plan.curriculum.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(listed, ["A-1", "B-2"]);
    // A 內容目標 is stored with its kind, in Chinese and English, nothing else.
    assert_eq!(
        json!(plan.goals[0]),
        json!({
            "kind": "content",
            "zh": "學生能說出主旨",
            "en": "Students will be able to tell the main idea.",
            "curriculum_codes": ["A-1"],
        })
    );
    assert_eq!(
        json!(plan.goals[2])["category"],
        "strategy",
        "a 語言目標 also has its category, supports and relation"
    );
}

#[test]
fn vague_verbs_are_not_goals() {
    for (zh, en) in [
        (
            "學生能了解主角的心情",
            "Students will be able to describe the feeling.",
        ),
        (
            "學生能夠理解作者的觀點",
            "Students will be able to state the view.",
        ),
        ("學生能說出主旨", "Students will understand the main idea."),
        (
            "學生能說出主旨",
            "Students will be able to learn the words.",
        ),
        ("學生能說出主旨", "Students will be able to know the plot."),
    ] {
        assert!(vague_verb(zh, en).is_some(), "{zh} / {en}");
    }
    for (zh, en) in [
        (
            "學生能說明自己對文章的理解",
            "Students will be able to explain the text.",
        ),
        (
            "學生能辨識關鍵字",
            "Students will be able to identify the key words.",
        ),
        (
            "學生能說出主旨",
            "Students will be able to knowingly compare.",
        ),
    ] {
        assert_eq!(vague_verb(zh, en), None, "{zh} / {en}");
    }
    let raw = plan_with(
        vec![
            raw_goal(
                "學生能了解主旨",
                "Students will understand the main idea.",
                &[],
            ),
            content_main(),
        ],
        vec![
            // Serves the vague goal, which is gone: dropped with it.
            raw_language(
                "C1",
                "學習策略",
                "學生能重讀找出主旨句",
                "Students will be able to reread to find the topic sentence.",
                "學生要用重讀的策略，才能了解主旨",
            ),
            raw_language(
                "C2",
                "學習策略",
                "學生能在讀不懂時重讀並畫出關鍵句",
                "Students will be able to reread and underline the key sentence.",
                "學生要用重讀並畫出關鍵句的策略，才能說出各段的重點。",
            ),
        ],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let zh: Vec<&str> = plan.goals.iter().map(|g| g.zh.as_str()).collect();
    assert_eq!(
        zh,
        ["學生能說出各段的重點", "學生能在讀不懂時重讀並畫出關鍵句"]
    );
    assert_eq!(plan.goals[1].supports, Some(1), "renumbered among the kept");
}

#[test]
fn a_language_goal_must_say_how_it_serves_a_content_goal() {
    let content = Goal::new(
        GoalKind::Content,
        "學生能說明作者用哪些例子支持論點",
        "Students will be able to explain which examples support the argument.",
        vec![],
    );
    for ok in [
        "學生要用 for example、such as、this shows that 指出例子並說明它支持的論點，才能說明作者用哪些例子支持論點",
        "「學生要用 for example 指出例子，才能說明作者的例子」",
        "學生要用 such as 舉例，才能 explain the examples in the argument",
    ] {
        assert!(relation_holds(ok, &content), "{ok}");
    }
    for bad in [
        "",
        "這個目標很重要。",
        "學生要用 for example 指出例子",
        "學生要用，才能說明作者用哪些例子支持論點",
        "學生要用 for example 指出例子，才能",
        // Says how, but about another goal.
        "學生要用 because 和 so，才能比較兩個角色的做法",
    ] {
        assert!(!relation_holds(bad, &content), "{bad}");
    }
    let raw = plan_with(
        vec![content_main()],
        vec![
            raw_language(
                "C1",
                "語言結構或文法",
                "學生能用 first、next 排出順序",
                "Students will be able to use first and next.",
                "這個目標很重要。",
            ),
            raw_language(
                "C9",
                "學習策略",
                "學生能重讀",
                "Students will be able to reread.",
                "學生要用重讀，才能說出各段的重點",
            ),
        ],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert_eq!(plan.goals.len(), 1, "both 語言目標 dropped");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("language_goals 沒有可用的語言目標") && p.contains("relation")),
        "{problems:?}"
    );
}

#[test]
fn language_category_reads_the_previous_structure_label() {
    assert_eq!(
        LanguageCategory::from_label("句型文法"),
        Some(LanguageCategory::Structure)
    );
    assert_eq!(LanguageCategory::Structure.label(), "語言結構或文法");
}

#[test]
fn language_goals_are_strategy_first() {
    let function = raw_language(
        "C1",
        "語言功能",
        "學生能用 because 說明原因",
        "Students will be able to use because to give reasons.",
        "學生要用 because 說明原因，才能說出各段的重點",
    );
    let structure = raw_language(
        "C1",
        "語言結構或文法",
        "學生能用 not only … but also 寫句子",
        "Students will be able to write sentences with not only … but also.",
        "學生要用 not only … but also，才能說出各段的重點",
    );
    let raw = plan_with(
        vec![content_main()],
        vec![function.clone(), structure.clone(), strategy()],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let categories: Vec<Option<LanguageCategory>> =
        plan.goals[1..].iter().map(|g| g.category).collect();
    assert_eq!(
        categories,
        [
            Some(LanguageCategory::Strategy),
            Some(LanguageCategory::Function)
        ],
        "the strategy first, then the first of the others; two at most"
    );
    // No strategy at all: retried, the plan stays usable.
    let raw = plan_with(vec![content_main()], vec![function, structure], steps());
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert_eq!(plan.goals.len(), 3);
    assert!(
        problems.iter().any(|p| p.contains("學習策略")),
        "{problems:?}"
    );
}

#[test]
fn the_teachers_objectives_are_the_goals_word_for_word() {
    let teacher = TeacherObjectives::from_fields(
        Some("  學生能說明作者用哪些例子支持論點  "),
        Some("Students will be able to use for example to point to examples."),
    );
    let raw = plan_with(
        vec![
            raw_goal(
                "學生能說出作者的例子（模型改寫）",
                "Students will be able to explain which examples support the argument.",
                &["A-1", "MADE-UP"],
            ),
            raw_goal("學生能比較", "Students will be able to compare.", &[]),
        ],
        vec![RawGoal {
            supports: "C1".into(),
            category: "語言功能".into(),
            relation: "學生要用 for example 指出例子，才能說明作者用哪些例子支持論點".into(),
            ..raw_goal(
                "學生能用 for example 指出例子",
                "Students can point to examples (reworded).",
                &[],
            )
        }],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &teacher).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(plan.goals.len(), 2, "one goal per group the teacher gave");
    let content = &plan.goals[0];
    assert_eq!(content.zh, "學生能說明作者用哪些例子支持論點");
    assert_eq!(
        content.en, "Students will be able to explain which examples support the argument.",
        "the other line is the model's"
    );
    assert!(content.from_teacher);
    assert_eq!(content.curriculum_codes, ["A-1"]);
    let language = &plan.goals[1];
    assert_eq!(
        language.en, "Students will be able to use for example to point to examples.",
        "English from the teacher stays in en"
    );
    assert_eq!(language.zh, "學生能用 for example 指出例子");
    assert!(language.from_teacher);
    assert_eq!(language.supports, Some(1));
    assert_eq!(language.category, Some(LanguageCategory::Function));
    assert_eq!(json!(content)["from_teacher"], true);

    // Kept even when the model cannot relate it (or wrote nothing); the retry is asked for
    // the relation. No 學習策略 is asked for: the teacher chose the 語言目標.
    let raw = plan_with(
        vec![],
        vec![raw_language("C1", "學習策略", "x", "y", "沒有關係")],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &teacher).unwrap();
    assert_eq!(plan.goals[0].zh, "學生能說明作者用哪些例子支持論點");
    assert_eq!(plan.goals[0].en, "");
    assert_eq!(plan.goals[1].zh, "");
    assert_eq!(plan.goals[1].relation, "");
    assert_eq!(plan.goals[1].supports, None);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("教師的語言目標"), "{problems:?}");

    // Only the content objective: the model derives the 語言目標 from it.
    let only_content = TeacherObjectives {
        language: Vec::new(),
        ..teacher
    };
    let raw = plan_with(
        vec![raw_goal(
            "學生能說出例子",
            "Students will be able to name examples.",
            &[],
        )],
        vec![raw_language(
            "C1",
            "學習策略",
            "學生能畫出例子的關鍵字",
            "Students will be able to underline the key words of examples.",
            "學生要用畫關鍵字的策略，才能說明作者用哪些例子支持論點",
        )],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &only_content).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert!(plan.goals[0].from_teacher && !plan.goals[1].from_teacher);
    assert_eq!(plan.goals[1].supports, Some(1));
}

#[test]
fn groupings_roles_and_skills_are_checked() {
    let (plan, problems) = clean_plan(
        &plan_with(vec![content_main()], vec![strategy()], steps()),
        &candidates(),
        &none(),
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let groupings: Vec<&str> = plan.steps.iter().map(|s| s.grouping.as_str()).collect();
    assert_eq!(groupings, [GROUP_PAIR, GROUP_SMALL, GROUP_SOLO]);
    assert_eq!(plan.steps[1].roles.len(), 4);
    assert_eq!(plan.steps[1].monitoring, "巡視各組");
    assert_eq!(plan.steps[0].skills, ["聽", "說", "讀", "寫"]);

    // One grouping only, a pair with one partner, a small group without roles or
    // monitoring, two skills: every rule broken is a problem; the plan stays usable.
    let mut flat = steps();
    flat[0].grouping = GROUP_PAIR.into();
    flat[0].roles = vec![role("夥伴 A", "說")];
    flat[1].grouping = GROUP_SMALL.into();
    flat[1].roles = vec![role("主持", "帶"), role("記錄", "")];
    flat[1].monitoring = String::new();
    flat[2].grouping = GROUP_CLASS.into();
    flat[2].roles = vec![role("不該有", "全班沒有角色")];
    for s in &mut flat {
        s.skills = vec!["讀".into(), "讀".into(), "看".into(), "說".into()];
    }
    let (plan, problems) = clean_plan(
        &plan_with(vec![content_main()], vec![strategy()], flat.clone()),
        &candidates(),
        &none(),
    )
    .unwrap();
    assert_eq!(plan.steps[0].skills, ["說", "讀"], "known, once, in order");
    assert!(
        plan.steps[2].roles.is_empty(),
        "the whole class has no roles"
    );
    assert_eq!(
        plan.steps[1].roles.len(),
        1,
        "a role without a task is dropped"
    );
    let all = problems.join("\n");
    for part in [
        "第 1 步「引起動機」是兩人一組",
        "第 2 步「發展活動」是小組：roles",
        "第 2 步「發展活動」是小組：monitoring",
        "沒有用到：聽、寫",
    ] {
        assert!(all.contains(part), "{part} missing from {all}");
    }
    assert!(!all.contains("兩種分組方式"), "three groupings here");
    for s in &mut flat {
        s.grouping = GROUP_CLASS.into();
    }
    let (_, problems) = clean_plan(
        &plan_with(vec![content_main()], vec![strategy()], flat),
        &candidates(),
        &none(),
    )
    .unwrap();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("兩種分組方式") && p.contains("全班")),
        "{problems:?}"
    );
}

#[test]
fn the_a6_fields_are_cleaned() {
    let mut raw = plan_with(vec![content_main()], vec![strategy()], steps());
    raw.key_vocabulary = (0..10)
        .map(|i| RawWord {
            word: format!("word{i}"),
            zh: "意思".into(),
        })
        .chain([
            RawWord {
                word: "Word0".into(),
                zh: "重複".into(),
            },
            RawWord {
                word: "鄰居".into(),
                zh: "不是英文".into(),
            },
        ])
        .collect();
    raw.key_vocabulary.rotate_right(2);
    raw.key_vocabulary.swap(0, 2);
    raw.materials = vec!["課文".into(), " ".into(), "**圖片**".into()];
    raw.higher_order_questions = vec![
        RawQuestion {
            question: "Who is he?".into(),
            bloom: "remember".into(),
        },
        RawQuestion {
            question: "Why did it work?".into(),
            bloom: "evaluate".into(),
        },
        RawQuestion {
            question: "為什麼？".into(),
            bloom: "analyze".into(),
        },
    ];
    raw.background = " ".into();
    raw.review = "字卡".into();
    raw.assessment = "x".repeat(300);
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    let words: Vec<&str> = plan
        .key_vocabulary
        .iter()
        .map(|w| w.word.as_str())
        .collect();
    assert_eq!(words.len(), KEY_WORDS_MAX);
    assert_eq!(words[0], "word0", "Word0 repeats it; 鄰居 is not English");
    assert_eq!(plan.materials, ["課文", "圖片"]);
    assert_eq!(
        plan.higher_order_questions,
        [HigherQuestion {
            question: "Why did it work?".into(),
            bloom: Bloom::Evaluate,
        }]
    );
    assert_eq!(plan.background, "");
    assert!(
        problems.iter().any(|p| p.starts_with("background")),
        "A1: {problems:?}"
    );
    assert_eq!(plan.review, "字卡");
    assert_eq!(plan.assessment.chars().count(), REVIEW_CHARS);
}

#[test]
fn a_missing_goal_group_is_retried_but_the_plan_stays_usable() {
    let raw = plan_with(
        vec![raw_goal(
            "學生能說出主旨",
            "Students will be able to tell the main idea.",
            &[],
        )],
        // Only English: no usable 語言目標.
        vec![raw_language(
            "C1",
            "學習策略",
            "Use because.",
            "Use because.",
            "",
        )],
        steps(),
    );
    let (plan, problems) = clean_plan(&raw, &candidates(), &none()).unwrap();
    assert_eq!(plan.goals.len(), 1);
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains("language_goals") && problems[0].contains("語言目標"),
        "{problems:?}"
    );
    // No usable goal in either group: nothing to show.
    let raw = RawPlan {
        content_goals: vec![],
        ..raw
    };
    assert!(clean_plan(&raw, &candidates(), &none()).is_err());
}

#[test]
fn a_stored_plan_of_any_version_is_read() {
    // Version 1 of the prompt: goals with one Chinese `text`, steps without Bloom levels.
    let v1: ActivityPlan = serde_json::from_value(json!({
        "title": "舊的規劃",
        "goals": [{ "text": "學生能說出主旨", "curriculum_codes": ["A-1"] }],
        "steps": [{
            "phase": PHASE_WARMUP, "title": "看圖", "minutes": 5, "idea": "看圖猜主題",
            "options": [], "script": [], "stuck_tip": "",
        }],
        "curriculum": [{ "code": "A-1", "text": "條文一" }],
    }))
    .unwrap();
    assert_eq!(
        v1.goals,
        [Goal {
            kind: None,
            ..Goal::new(GoalKind::Content, "學生能說出主旨", "", vec!["A-1".into()])
        }]
    );
    assert!(v1.steps[0].bloom.is_empty());
    assert!(v1.steps[0].grouping.is_empty() && v1.steps[0].skills.is_empty());
    assert!(v1.key_vocabulary.is_empty() && v1.background.is_empty());
    // Version 3: both groups, in Chinese and English, nothing of version 4.
    let v3: ActivityPlan = serde_json::from_value(json!({
        "title": "新的規劃",
        "goals": [
            { "kind": "content", "zh": "學生能說出主旨",
              "en": "Students will be able to tell the main idea.", "curriculum_codes": [] },
            { "kind": "language", "zh": "學生能用 because",
              "en": "Students will be able to use because.", "curriculum_codes": ["A-1"] },
        ],
        "steps": [],
        "curriculum": [],
    }))
    .unwrap();
    assert_eq!(v3.goals[1].kind, Some(GoalKind::Language));
    assert_eq!(v3.goals[1].en, "Students will be able to use because.");
    assert_eq!(v3.goals[1].category, None);
    assert_eq!(v3.goals[1].relation, "");
    // Version 4 round-trips.
    let (v4, _) = clean_plan(
        &plan_with(vec![content_main()], vec![strategy()], steps()),
        &candidates(),
        &none(),
    )
    .unwrap();
    let back: ActivityPlan = serde_json::from_value(json!(v4)).unwrap();
    assert_eq!(back, v4);
    // A kind outside the two is not a plan.
    assert!(serde_json::from_value::<ActivityPlan>(json!({
        "title": "t",
        "goals": [{ "kind": "skill", "zh": "學生能", "curriculum_codes": [] }],
        "steps": [],
        "curriculum": [],
    }))
    .is_err());
}

#[test]
fn the_activity_schema_is_bounded_and_in_order() {
    let schema = activity_schema(&["A-1".into()], &none());
    let props: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
    assert_eq!(
        props,
        [
            "title",
            "content_goals",
            "language_goals",
            "key_vocabulary",
            "materials",
            "higher_order_questions",
            "background",
            "steps",
            "review",
            "assessment",
            "design_reason",
        ],
        "the gateway writes the fields in this order: content goals before language goals"
    );
    assert_eq!(schema["required"], json!(props));
    let content = &schema["properties"]["content_goals"];
    assert_eq!(
        (content["minItems"].clone(), content["maxItems"].clone()),
        (json!(1), json!(2))
    );
    let fields: Vec<&String> = content["items"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(fields, ["zh", "en", "curriculum_codes"]);
    let language = &schema["properties"]["language_goals"];
    assert_eq!(
        (language["minItems"].clone(), language["maxItems"].clone()),
        (json!(1), json!(2))
    );
    let goal = &language["items"];
    let fields: Vec<&String> = goal["properties"].as_object().unwrap().keys().collect();
    assert_eq!(
        fields,
        [
            "supports",
            "category",
            "zh",
            "en",
            "relation",
            "curriculum_codes"
        ]
    );
    assert_eq!(goal["properties"]["supports"]["enum"], json!(["C1", "C2"]));
    assert_eq!(
        goal["properties"]["category"]["enum"],
        json!(["學習策略", "語言功能", "語言結構或文法", "學術字彙"]),
        "the strategy first"
    );
    assert_eq!(goal["properties"]["relation"]["maxLength"], RELATION_CHARS);
    assert_eq!(goal["properties"]["zh"]["maxLength"], GOAL_ZH_CHARS);
    assert_eq!(goal["properties"]["en"]["maxLength"], GOAL_EN_CHARS);
    assert_eq!(
        goal["properties"]["curriculum_codes"]["items"]["enum"],
        json!(["A-1"])
    );
    let step = &schema["properties"]["steps"]["items"];
    let fields: Vec<&String> = step["properties"].as_object().unwrap().keys().collect();
    assert_eq!(
        fields,
        [
            "phase",
            "title",
            "minutes",
            "idea",
            "grouping",
            "roles",
            "monitoring",
            "skills",
            "scaffolding",
            "bloom",
            "options",
            "script",
            "stuck_tip",
        ]
    );
    assert_eq!(
        step["properties"]["grouping"]["enum"],
        json!(["全班", "兩人一組", "小組", "個人"])
    );
    assert_eq!(step["properties"]["skills"]["items"]["enum"], json!(SKILLS));
    assert_eq!(step["properties"]["roles"]["maxItems"], ROLES_MAX);
    assert_eq!(
        schema["properties"]["higher_order_questions"]["items"]["properties"]["bloom"]["enum"],
        json!(["analyze", "evaluate", "create"])
    );
    // A group the teacher gave: exactly one goal (kept word for word), C1 only.
    let teacher = TeacherObjectives::from_fields(Some("學生能說出主旨"), Some("學生能重讀"));
    let schema = activity_schema(&[], &teacher);
    for key in ["content_goals", "language_goals"] {
        assert_eq!(schema["properties"][key]["maxItems"], 1, "{key}");
    }
    assert_eq!(
        schema["properties"]["language_goals"]["items"]["properties"]["supports"]["enum"],
        json!(["C1"])
    );
}

#[test]
fn options_are_checked_with_the_settings_rules() {
    let o = SessionOptions {
        bloom: vec![Bloom::Evaluate, Bloom::Remember, Bloom::Evaluate],
        answer_formats: vec!["簡答題".into(), "選擇題".into()],
        content_objective: Some("  能說出主旨  ".into()),
        language_objective: Some("I can use because.\n I can retell it. ".into()),
        ..SessionOptions::default()
    }
    .normalised()
    .unwrap();
    assert_eq!(o.bloom, [Bloom::Remember, Bloom::Evaluate]);
    assert_eq!(o.answer_formats, ["選擇題", "簡答題"]);
    assert_eq!(o.content_objective.as_deref(), Some("能說出主旨"));
    assert_eq!(
        o.language_objective.as_deref(),
        Some("I can use because.\nI can retell it.")
    );
    let blank = SessionOptions {
        content_objective: Some(" ".into()),
        language_objective: Some("".into()),
        ..SessionOptions::default()
    };
    assert_eq!(blank.normalised().unwrap(), SessionOptions::default());
    for bad in [
        SessionOptions {
            question_count: Some(2),
            ..SessionOptions::default()
        },
        SessionOptions {
            bloom_counts: Some(BTreeMap::from([(Bloom::Apply, 13)])),
            ..SessionOptions::default()
        },
        SessionOptions {
            answer_formats: vec!["連連看".into()],
            ..SessionOptions::default()
        },
        SessionOptions {
            content_objective: Some("字".repeat(301)),
            ..SessionOptions::default()
        },
        SessionOptions {
            language_objective: Some("字".repeat(301)),
            ..SessionOptions::default()
        },
    ] {
        assert!(bad.normalised().is_err(), "{bad:?}");
    }
    // Serialised without the keys that are not set.
    assert_eq!(json!(SessionOptions::default()), json!({}));
    // A session stored with the single `objective`: read as the 內容目標.
    let old: SessionOptions = serde_json::from_value(json!({ "objective": "能說出主旨" })).unwrap();
    assert_eq!(old.content_objective.as_deref(), Some("能說出主旨"));
    assert_eq!(
        json!(old),
        json!({ "content_objective": "能說出主旨" }),
        "written back with the new name"
    );
    let parsed: SessionOptions =
        serde_json::from_value(json!({ "bloom": null, "question_count": null })).unwrap();
    assert_eq!(parsed, SessionOptions::default());
    assert!(serde_json::from_value::<SessionOptions>(json!({ "bloom": ["thinking"] })).is_err());
}

#[test]
fn options_become_a_settings_patch() {
    assert_eq!(SessionOptions::default().settings_patch(None, true), None);
    let o = SessionOptions {
        question_count: Some(6),
        answer_formats: vec!["簡答題".into()],
        content_objective: Some("C".into()),
        language_objective: Some("L".into()),
        ..SessionOptions::default()
    };
    let p = o.settings_patch(Some(Output::Tiered), true).unwrap();
    assert_eq!(p.output, Some(Output::Tiered));
    assert_eq!(p.question_count, Some(Some(6)));
    assert_eq!(p.answer_formats, Some(vec!["簡答題".to_string()]));
    assert_eq!(p.content_objective, Some(Some("C".to_string())));
    assert_eq!(p.language_objective, Some(Some("L".to_string())));
    assert_eq!(p.bloom, None, "not set: the worksheet's own");
    assert_eq!(p.bloom_counts, None);
    assert_eq!(o.settings_patch(None, false).unwrap().answer_formats, None);
    assert_eq!(p.pictures, None, "none asked: the worksheet's own");
}

#[test]
fn session_options_keep_the_pictures_asked_for() {
    let o: SessionOptions = serde_json::from_value(json!({
        "pictures": [{ "place": "exit_ticket" }, { "place": "warmup", "what": " 雨傘 " }],
    }))
    .unwrap();
    let o = o.normalised().unwrap();
    let asks = json!([
        { "place": "warmup", "what": "雨傘" },
        { "place": "exit_ticket", "what": "" },
    ]);
    assert_eq!(json!(o), json!({ "pictures": asks }));
    let patch = o.settings_patch(None, true).unwrap();
    assert_eq!(json!(patch.pictures), asks);
    let none: SessionOptions = serde_json::from_value(json!({ "pictures": null })).unwrap();
    assert_eq!(none, SessionOptions::default());
}

#[test]
fn own_request_drops_labels_and_refuses_too_long_text() {
    assert_eq!(own_request(Some(" 8 題 ")).unwrap(), "8 題");
    assert_eq!(own_request(Some(" 閱讀理解題 ")).unwrap(), "");
    assert_eq!(own_request(None).unwrap(), "");
    assert!(own_request(Some(&"字".repeat(MAX_REQUEST_CHARS))).is_ok());
    assert!(own_request(Some(&"字".repeat(MAX_REQUEST_CHARS + 1))).is_err());
}

#[test]
fn the_bare_labels() {
    for label in [
        "做學習單",
        "設計評量",
        "規劃教學活動",
        "找教學資源",
        "直接問 AI",
        "修改學習單",
        "閱讀理解題",
        "差異化學習單",
        "分層練習",
        "課堂活動",
        "教學套件",
        "學習單",
        "完整學習單",
        "照我的學習單做",
        "單字學習單",
        "句型學習單",
        "依這份學習單做課堂活動",
    ] {
        assert!(is_bare_label(label), "{label}");
    }
    assert!(!is_bare_label("和 Manna 對話"));
}

#[test]
fn labels_and_kit_errors() {
    assert!(is_bare_label(" 閱讀理解題 "));
    // 差異化學習單 and its old name, 分層練習 (a page loaded before the rename).
    assert!(is_bare_label("差異化學習單") && is_bare_label("分層練習"));
    assert_eq!(TurnKind::Tiered.label(), "差異化學習單");
    assert!(is_bare_label(TurnKind::Kit.label()));
    assert!(!is_bare_label("閱讀理解題，8 題"));
    assert_eq!(TurnKind::Kit.output(), Some(Output::Tiered));
    assert_eq!(TurnKind::Worksheet.output(), None);
    assert!(TurnKind::Kit.is_worksheet() && !TurnKind::Activity.is_worksheet());
    assert_eq!(kit_error(None, None), None);
    assert_eq!(
        kit_error(Some("A。"), None).unwrap(),
        "教學套件的課堂活動沒有完成：A。"
    );
    assert_eq!(
        kit_error(Some("A。"), Some("W。")).unwrap(),
        "教學套件沒有完成。課堂活動：A。差異化學習單：W。"
    );
}

#[test]
fn turn_kinds_match_the_database_constraint() {
    let migration = include_str!("../../migrations/0124_pattern_sheet.sql");
    let list = migration
        .split("CHECK (kind IN")
        .nth(1)
        .and_then(|rest| rest.split("))").next())
        .unwrap();
    let stored: Vec<&str> = list
        .split(',')
        .map(|n| n.trim_matches(|c: char| c == '(' || c == '\'' || c.is_whitespace()))
        .collect();
    assert_eq!(TurnKind::ALL.map(TurnKind::as_str).to_vec(), stored);
    for kind in TurnKind::ALL {
        assert_eq!(TurnKind::parse(kind.as_str()), Some(kind));
        assert_eq!(TurnKind::try_from(kind.as_str().to_string()), Ok(kind));
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(kind.as_str()));
    }
    assert_eq!(TurnKind::parse("unknown"), None);
    assert_eq!(TurnKind::parse(" chat"), None);
    assert!(TurnKind::try_from("unknown".to_string()).is_err());
}

#[test]
fn answers_are_plain_text() {
    let a = clean_answer(&RawAnswer {
        paragraphs: vec![
            "## 標題".into(),
            "* **重點**一".into(),
            " ".into(),
            "正文".into(),
        ],
        follow_ups: vec!["  ".into(), "下一步？".into()],
    })
    .unwrap();
    assert_eq!(a.answer, "標題\n・重點一\n正文");
    assert_eq!(a.follow_ups, ["下一步？"]);
    assert!(clean_answer(&RawAnswer {
        paragraphs: vec![" ".into()],
        follow_ups: vec![]
    })
    .is_err());
}

#[test]
fn paragraphs_are_plain_and_capped_one_by_one() {
    let long = "字".repeat(ANSWER_PARAGRAPH_CHARS + 50);
    let (answer, follow_ups) = clean_paragraphs(
        &["# 標題".into(), long, "* 重點".into()],
        &["追問".into(), "  ".into()],
        "\n\n",
    );
    let parts: Vec<&str> = answer.split("\n\n").collect();
    assert_eq!(parts[0], "標題");
    assert_eq!(parts[1].chars().count(), ANSWER_PARAGRAPH_CHARS);
    assert_eq!(parts[2], "・重點");
    assert_eq!(follow_ups, ["追問"]);
}

fn caps(v: &Value, path: &str, problems: &mut Vec<String>) {
    match v.get("type").and_then(Value::as_str) {
        Some("string") if v.get("enum").is_none() && v.get("maxLength").is_none() => {
            problems.push(format!("{path}: string without maxLength"))
        }
        Some("array") if v.get("maxItems").is_none() => {
            problems.push(format!("{path}: array without maxItems"))
        }
        _ => {}
    }
    if let Some(props) = v.get("properties").and_then(Value::as_object) {
        for (k, p) in props {
            caps(p, &format!("{path}.{k}"), problems);
        }
    }
    if let Some(items) = v.get("items") {
        caps(items, &format!("{path}[]"), problems);
    }
}

#[test]
fn every_string_and_array_has_a_cap() {
    let mut problems = Vec::new();
    for (name, schema) in [
        ("activity", activity_schema(&["A-1".into()], &none())),
        ("activity_no_kb", activity_schema(&[], &none())),
        (
            "activity_teacher",
            activity_schema(&[], &TeacherObjectives::from_fields(Some("c"), Some("l"))),
        ),
        ("selfcheck", selfcheck::schema(&selfcheck::judged_ids())),
        ("ask", ask_schema()),
    ] {
        caps(&schema, name, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn what_each_turn_kind_is() {
    // The kind, its chip label, whether it makes a worksheet, a worksheet only (no kit), and
    // what that worksheet makes.
    let table = [
        (TurnKind::Worksheet, "做學習單", true, true, None),
        (TurnKind::Assessment, "設計評量", true, true, None),
        (TurnKind::Activity, "規劃教學活動", false, false, None),
        (TurnKind::Resources, "找教學資源", false, false, None),
        (TurnKind::Ask, "直接問 AI", false, false, None),
        (TurnKind::Revise, "修改學習單", false, false, None),
        (
            TurnKind::Comprehension,
            "閱讀理解題",
            true,
            true,
            Some(Output::Comprehension),
        ),
        (
            TurnKind::Tiered,
            "差異化學習單",
            true,
            true,
            Some(Output::Tiered),
        ),
        (TurnKind::Kit, "教學套件", true, false, Some(Output::Tiered)),
        (TurnKind::Chat, "和 Manna 對話", false, false, None),
        (
            TurnKind::Vocabulary,
            "單字學習單",
            true,
            true,
            Some(Output::Vocabulary),
        ),
        (
            TurnKind::Pattern,
            "句型學習單",
            true,
            true,
            Some(Output::Pattern),
        ),
    ];
    assert_eq!(table.map(|row| row.0), TurnKind::ALL);
    for (kind, label, worksheet, worksheet_only, output) in table {
        assert_eq!(kind.label(), label, "{kind:?}");
        assert_eq!(kind.is_worksheet(), worksheet, "{kind:?}");
        assert_eq!(kind.is_worksheet_only(), worksheet_only, "{kind:?}");
        assert_eq!(kind.output(), output, "{kind:?}");
    }
}
