//! Clean-up of what the model wrote into an [`ActivityPlan`] and the other stored results.

use super::*;
use std::collections::HashSet;

use crate::objectives::TeacherObjectives;
use crate::text::{clean_text, clip_chars, NONE};
use crate::text::{contains_cjk, is_cjk};
use crate::worksheet::Bloom;

// ---------------------------------------------------------------- the teacher's objectives

/// The teacher's objective of a goal group, their lines joined ("" when they gave none).
pub(super) fn teacher_text(teacher: &TeacherObjectives, kind: GoalKind) -> String {
    match kind {
        GoalKind::Content => teacher.content_text(),
        GoalKind::Language => teacher.language_text(),
    }
}

// ---------------------------------------------------------------- clean-up

fn clean_lines(lines: &[String], max_lines: usize, max_chars: usize) -> Vec<String> {
    lines
        .iter()
        .map(|l| clean_text(l, max_chars))
        .filter(|l| !l.is_empty())
        .take(max_lines)
        .collect()
}

fn clamp_minutes(m: i64) -> i64 {
    m.clamp(MINUTES_MIN, MINUTES_MAX)
}

/// A step's Bloom levels: ids outside the set and repeats dropped, the first three the model
/// wrote kept, then put in Bloom order.
pub fn step_bloom(raw: &[String]) -> Vec<Bloom> {
    let mut out: Vec<Bloom> = Vec::new();
    for b in raw.iter().filter_map(|s| Bloom::parse(s)) {
        if !out.contains(&b) && out.len() < STEP_BLOOM_MAX {
            out.push(b);
        }
    }
    out.sort();
    out
}

/// English for a student-facing goal: some Latin letters and no Chinese characters.
fn is_english(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic()) && !contains_cjk(s)
}

/// Verbs that do not show what a student can do (SIOP R1: no learn / know / understand), as the
/// first verb of a goal. Matched after 「學生能（夠）」 or "Students will be able to", so the English
/// list can hold phrases ("be aware"). The objective drafts (`objectives`) keep their own lists,
/// matched word by word; the two are kept apart on purpose (#400 item 12): merging them changes
/// what one of the two checks tells teachers.
const VAGUE_ZH: [&str; 13] = [
    "了解", "瞭解", "理解", "認識", "知道", "學會", "學習", "明白", "熟悉", "體會", "欣賞", "懂得",
    "懂",
];
const VAGUE_EN: [&str; 11] = [
    "learn",
    "know",
    "understand",
    "appreciate",
    "realize",
    "realise",
    "comprehend",
    "grasp",
    "be aware",
    "become aware",
    "be familiar",
];

/// The vague verb a goal starts with, if any (in either line).
pub fn vague_verb(zh: &str, en: &str) -> Option<&'static str> {
    let zh = zh.trim();
    let body = ["學生能夠", "學生能", "學生可以", "能夠", "能"]
        .iter()
        .find_map(|p| zh.strip_prefix(p))
        .unwrap_or(zh)
        .trim_start();
    if let Some(v) = VAGUE_ZH.iter().find(|v| body.starts_with(*v)) {
        return Some(v);
    }
    let en = en.trim().to_lowercase();
    let body = [
        "students will be able to",
        "students are able to",
        "students will",
        "students should",
        "students can",
        "i will be able to",
        "i will",
        "i can",
    ]
    .iter()
    .find_map(|p| en.strip_prefix(p))
    .unwrap_or(&en)
    .trim_start();
    VAGUE_EN.iter().copied().find(|v| {
        body.strip_prefix(v)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic()))
    })
}

/// Pieces two texts share that say they are about the same thing: Chinese bigrams (without
/// 「學生」「生能」, which every goal has) and English words of four letters or more (without the
/// words every goal line has).
fn shares_meaning(a: &str, b: &str) -> bool {
    const COMMON_EN: [&str; 8] = [
        "students", "will", "able", "with", "that", "this", "their", "from",
    ];
    let bigrams = |s: &str| -> HashSet<String> {
        let cjk: Vec<char> = s.chars().filter(|c| is_cjk(*c)).collect();
        cjk.windows(2)
            .map(|w| w.iter().collect::<String>())
            .filter(|g| g != "學生" && g != "生能")
            .collect()
    };
    let words = |s: &str| -> HashSet<String> {
        s.split(|c: char| !c.is_ascii_alphabetic())
            .map(str::to_lowercase)
            .filter(|w| w.len() >= 4 && !COMMON_EN.contains(&w.as_str()))
            .collect()
    };
    !bigrams(a).is_disjoint(&bigrams(b)) || !words(a).is_disjoint(&words(b))
}

/// Whether `relation` states how a 語言目標 serves `content`, in the fixed form
/// 「學生要用［語言目標］，才能［內容目標］」: both halves written, and the half after 「才能」
/// about the same thing as the 內容目標 (they share a Chinese bigram or an English word).
pub fn relation_holds(relation: &str, content: &Goal) -> bool {
    let r = relation
        .trim()
        .trim_start_matches(['「', '“', '"'])
        .trim_start();
    let Some(rest) = r.strip_prefix("學生要用") else {
        return false;
    };
    let Some((means, goal)) = rest.split_once("才能") else {
        return false;
    };
    let means = means.trim().trim_end_matches(['，', ',', '、']).trim();
    let goal = goal
        .trim()
        .trim_end_matches(['。', '.', '」', '”', '"'])
        .trim();
    means.chars().count() >= 2
        && goal.chars().count() >= 2
        && (shares_meaning(goal, &content.zh) || shares_meaning(goal, &content.en))
}

fn clean_codes(raw: &[String], allowed: &HashSet<&str>) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.iter()
        .map(|c| c.trim().to_string())
        .filter(|c| allowed.contains(c.as_str()) && seen.insert(c.clone()))
        .take(GOAL_CODES_MAX)
        .collect()
}

/// A goal the teacher gave, word for word: in `zh` when it has Chinese, otherwise in `en`; the
/// other line is the model's (when it is in the right language), the codes too.
fn teacher_goal(
    kind: GoalKind,
    text: &str,
    raw: Option<&RawGoal>,
    allowed: &HashSet<&str>,
) -> Goal {
    let text: String = text.trim().chars().take(TEACHER_GOAL_CHARS).collect();
    let model_zh = raw
        .map(|g| clean_text(&g.zh, GOAL_ZH_CHARS))
        .filter(|z| contains_cjk(z))
        .unwrap_or_default();
    let model_en = raw
        .map(|g| clean_text(&g.en, GOAL_EN_CHARS))
        .filter(|e| is_english(e))
        .unwrap_or_default();
    let (zh, en) = if contains_cjk(&text) {
        (text, model_en)
    } else {
        (model_zh, text)
    };
    Goal {
        from_teacher: true,
        ..Goal::new(
            kind,
            &zh,
            &en,
            raw.map(|g| clean_codes(&g.curriculum_codes, allowed))
                .unwrap_or_default(),
        )
    }
}

/// The 內容目標: the teacher's (one, word for word) or else the model's usable ones, at most two.
/// A goal whose `zh` has no Chinese, whose `en` is not English or that starts with a vague verb
/// is dropped. Also returns, for every goal the model wrote, where it ended up (its index among
/// the kept goals), so a 語言目標's `supports` can be followed.
fn clean_content_goals(
    raw: &[RawGoal],
    teacher: &str,
    allowed: &HashSet<&str>,
) -> (Vec<Goal>, Vec<Option<usize>>) {
    if !teacher.is_empty() {
        let goal = teacher_goal(GoalKind::Content, teacher, raw.first(), allowed);
        let mut map = vec![None; raw.len().max(1)];
        map[0] = Some(0);
        return (vec![goal], map);
    }
    let mut kept: Vec<Goal> = Vec::new();
    let mut map = Vec::with_capacity(raw.len());
    for g in raw {
        let zh = clean_text(&g.zh, GOAL_ZH_CHARS);
        let en = clean_text(&g.en, GOAL_EN_CHARS);
        let usable = contains_cjk(&zh)
            && is_english(&en)
            && vague_verb(&zh, &en).is_none()
            && kept.len() < GOAL_GROUP_MAX;
        if usable {
            map.push(Some(kept.len()));
            let codes = clean_codes(&g.curriculum_codes, allowed);
            kept.push(Goal::new(GoalKind::Content, &zh, &en, codes));
        } else {
            map.push(None);
        }
    }
    (kept, map)
}

/// The 內容目標 a 語言目標 names (`"C2"` → the second one the model wrote), as its index among
/// the kept 內容目標.
fn supported(supports: &str, map: &[Option<usize>]) -> Option<usize> {
    let n: usize = supports
        .trim()
        .trim_start_matches(['C', 'c'])
        .parse()
        .ok()?;
    map.get(n.checked_sub(1)?).copied().flatten()
}

/// The 語言目標: the teacher's (one, word for word, its relation kept when it holds), or else
/// the model's usable ones. A model goal is dropped when its lines are not Chinese / English,
/// when it starts with a vague verb, when the 內容目標 it names was not kept, or when its
/// `relation` does not hold ([`relation_holds`]): a 語言目標 that cannot say how it serves a
/// 內容目標 is not used, however well it is written. The kept goals are put strategy first
/// (stable), then at most two are kept.
fn clean_language_goals(
    raw: &[RawGoal],
    teacher: &str,
    allowed: &HashSet<&str>,
    content: &[Goal],
    map: &[Option<usize>],
) -> Vec<Goal> {
    let link = |g: &RawGoal| -> Option<(usize, String)> {
        let target = supported(&g.supports, map)?;
        let relation = clean_text(&g.relation, RELATION_CHARS);
        relation_holds(&relation, &content[target]).then_some((target, relation))
    };
    if !teacher.is_empty() {
        let first = raw.first();
        let mut goal = teacher_goal(GoalKind::Language, teacher, first, allowed);
        goal.category = first.and_then(|g| LanguageCategory::from_label(&g.category));
        if let Some((target, relation)) = first.and_then(link) {
            goal.supports = Some(target + 1);
            goal.relation = relation;
        }
        return vec![goal];
    }
    let mut kept: Vec<Goal> = raw
        .iter()
        .filter_map(|g| {
            let zh = clean_text(&g.zh, GOAL_ZH_CHARS);
            let en = clean_text(&g.en, GOAL_EN_CHARS);
            if !contains_cjk(&zh) || !is_english(&en) || vague_verb(&zh, &en).is_some() {
                return None;
            }
            let (target, relation) = link(g)?;
            Some(Goal {
                category: LanguageCategory::from_label(&g.category),
                supports: Some(target + 1),
                relation,
                ..Goal::new(
                    GoalKind::Language,
                    &zh,
                    &en,
                    clean_codes(&g.curriculum_codes, allowed),
                )
            })
        })
        .collect();
    kept.sort_by_key(|g| g.category != Some(LanguageCategory::Strategy));
    kept.truncate(GOAL_GROUP_MAX);
    kept
}

/// The roles of a step as its grouping wants them: a pair keeps two, a small group up to six,
/// the whole class and individual work none. A role without a task is dropped.
fn clean_roles(raw: &[RawRole], grouping: &str) -> Vec<Role> {
    let max = match grouping {
        GROUP_PAIR => 2,
        GROUP_SMALL => ROLES_MAX,
        _ => 0,
    };
    raw.iter()
        .map(|r| Role {
            role: clean_text(&r.role, ROLE_CHARS),
            task: clean_text(&r.task, ROLE_TASK_CHARS),
        })
        .filter(|r| !r.task.is_empty())
        .take(max)
        .collect()
}

/// 聽／說／讀／寫 the step names, once each, in that order.
fn clean_skills(raw: &[String]) -> Vec<String> {
    SKILLS
        .iter()
        .filter(|s| raw.iter().any(|r| r.trim() == **s))
        .map(|s| s.to_string())
        .collect()
}

pub fn clean_step(s: &RawStep) -> Step {
    let phase = s.phase.trim().to_string();
    let options = if phase == PHASE_WARMUP {
        s.options
            .iter()
            .map(|o| StepOption {
                title: clean_text(&o.title, STEP_TITLE_CHARS),
                idea: clean_text(&o.idea, IDEA_CHARS),
                script: clean_lines(&o.script, OPTION_SCRIPT_LINES, SCRIPT_LINE_CHARS),
                minutes: clamp_minutes(o.minutes),
            })
            .filter(|o| !o.title.is_empty() || !o.idea.is_empty())
            .take(OPTIONS_MAX)
            .collect()
    } else {
        Vec::new()
    };
    let grouping = GROUPINGS
        .iter()
        .find(|g| **g == s.grouping.trim())
        .map(|g| g.to_string())
        .unwrap_or_default();
    Step {
        title: clean_text(&s.title, STEP_TITLE_CHARS),
        minutes: clamp_minutes(s.minutes),
        idea: clean_text(&s.idea, IDEA_CHARS),
        options,
        script: clean_lines(&s.script, STEP_SCRIPT_LINES, SCRIPT_LINE_CHARS),
        stuck_tip: clean_text(&s.stuck_tip, STUCK_TIP_CHARS),
        bloom: step_bloom(&s.bloom),
        roles: clean_roles(&s.roles, &grouping),
        monitoring: clean_text(&s.monitoring, MONITORING_CHARS),
        skills: clean_skills(&s.skills),
        scaffolding: clean_text(&s.scaffolding, SCAFFOLDING_CHARS),
        grouping,
        phase,
    }
}

/// What the retry should fix in the steps (SIOP A2, A3): at least two groupings in the lesson; a
/// pair says what both partners do; a small group lists at least three member roles and how the
/// teacher monitors; all four skills are used somewhere.
fn step_problems(steps: &[Step]) -> Vec<String> {
    let mut problems = Vec::new();
    let used: Vec<&str> = GROUPINGS
        .iter()
        .copied()
        .filter(|g| steps.iter().any(|s| s.grouping == *g))
        .collect();
    if used.len() < 2 {
        problems.push(format!(
            "一節課至少要用兩種分組方式（grouping：全班、兩人一組、小組、個人），這次只有：{}。",
            if used.is_empty() {
                NONE.to_string()
            } else {
                used.join("、")
            }
        ));
    }
    for (i, s) in steps.iter().enumerate() {
        let name = format!("第 {} 步「{}」", i + 1, s.title);
        if s.grouping == GROUP_PAIR && s.roles.len() != 2 {
            problems.push(format!(
                "{name}是兩人一組：roles 要寫 2 項，分別寫夥伴 A、夥伴 B 各做什麼。"
            ));
        }
        if s.grouping == GROUP_SMALL {
            if s.roles.len() < SMALL_GROUP_ROLES_MIN {
                problems.push(format!(
                    "{name}是小組：roles 要寫出每個成員的角色與責任，至少 {SMALL_GROUP_ROLES_MIN} 項（例如主持、記錄、計時、報告）。"
                ));
            }
            if s.monitoring.is_empty() {
                problems.push(format!(
                    "{name}是小組：monitoring 要寫教師怎麼巡視、什麼時候介入。"
                ));
            }
        }
    }
    let missing: Vec<&str> = SKILLS
        .iter()
        .copied()
        .filter(|k| !steps.iter().any(|s| s.skills.iter().any(|x| x == k)))
        .collect();
    if !missing.is_empty() {
        problems.push(format!(
            "整節課要用到聽、說、讀、寫四種技能（skills），這次沒有用到：{}。",
            missing.join("、")
        ));
    }
    if !steps
        .iter()
        .rev()
        .take(2)
        .any(|s| s.skills.iter().any(|k| k == SKILL_SPEAKING))
    {
        problems.push(
            "最後兩個步驟要讓學生口頭分享：至少有一步的 skills 有「說」，idea 寫清楚學生怎麼開口分享。"
                .to_string(),
        );
    }
    problems
}

/// The checked plan and what the retry should still fix, or (`Err`) why the plan cannot be used
/// at all.
///
/// Goals ([`clean_content_goals`], [`clean_language_goals`]): the 內容目標, then the 語言目標
/// derived from them, at most two each; a group the teacher gave is that one goal, word for
/// word. A group left without a usable goal is a problem for the retry, and so is a set of
/// 語言目標 without a 學習策略 goal (when the teacher did not give the 語言目標), a teacher's
/// 語言目標 whose relation does not hold, a missing 背景連結, and the steps' groupings, roles
/// and skills ([`step_problems`]); the plan stays usable: when the retry does no better, the
/// teacher still gets it. No usable goal at all, or fewer than three usable steps, makes the
/// plan unusable. Codes outside `candidates` are dropped, a step whose phase is not one of the
/// three labels is dropped, minutes are clamped to 1–50, options are kept for 引起動機 only, a
/// step keeps at most three Bloom levels (in Bloom order), a whole-class or individual step
/// keeps no roles, and every text is cleaned and capped. The curriculum list is filled from
/// `candidates` (text from the knowledge base), in their order.
pub fn clean_plan(
    raw: &RawPlan,
    candidates: &[CurriculumRef],
    teacher: &TeacherObjectives,
) -> Result<(ActivityPlan, Vec<String>), String> {
    let allowed: HashSet<&str> = candidates.iter().map(|c| c.code.as_str()).collect();
    let (content, map) = clean_content_goals(
        &raw.content_goals,
        &teacher_text(teacher, GoalKind::Content),
        &allowed,
    );
    let language = clean_language_goals(
        &raw.language_goals,
        &teacher_text(teacher, GoalKind::Language),
        &allowed,
        &content,
        &map,
    );
    let mut missing: Vec<String> = Vec::new();
    if content.is_empty() {
        missing.push(format!(
            "content_goals 沒有可用的內容目標：要有 {GOAL_GROUP_MIN}–{GOAL_GROUP_MAX} 個，每個的 zh 用繁體中文、en 用英文，各寫一句，用看得到表現的動詞（不要用 learn、know、understand、了解、知道、學會）。"
        ));
    }
    if language.is_empty() {
        missing.push(format!(
            "language_goals 沒有可用的語言目標：要有 {GOAL_GROUP_MIN}–{GOAL_GROUP_MAX} 個，每個的 zh 用繁體中文、en 用英文，各寫一句；supports 寫它支持的內容目標，relation 寫成「學生要用……，才能……」，「才能」後面接那個內容目標。"
        ));
    }
    let goals: Vec<Goal> = content.into_iter().chain(language).collect();
    let steps: Vec<Step> = raw
        .steps
        .iter()
        .filter(|s| PHASES.contains(&s.phase.trim()))
        .map(|s| {
            let mut step = clean_step(s);
            tidy_script(&mut step, None);
            step
        })
        .filter(|s| !s.title.is_empty() || !s.idea.is_empty())
        .take(STEPS_MAX)
        .collect();
    let mut problems = Vec::new();
    if goals.is_empty() {
        problems.extend(missing.iter().cloned());
    }
    if steps.len() < STEPS_MIN {
        problems.push(format!(
            "steps 要有 {STEPS_MIN}–{STEPS_MAX} 個步驟（phase 只能是「引起動機」「發展活動」「統整與評量」），這次可用的只有 {} 個。",
            steps.len()
        ));
    }
    if !problems.is_empty() {
        return Err(problems.join(" "));
    }
    let language_goals: Vec<&Goal> = goals
        .iter()
        .filter(|g| g.kind == Some(GoalKind::Language))
        .collect();
    if teacher.language.is_empty()
        && !language_goals.is_empty()
        && !language_goals
            .iter()
            .any(|g| g.category == Some(LanguageCategory::Strategy))
    {
        missing.push(
            "語言目標以語言學習策略優先：第一個語言目標的 category 要是「學習策略」（例如讀不懂時重讀、先預測再確認、讀前先看標題）。"
                .to_string(),
        );
    }
    if let Some(g) = language_goals
        .iter()
        .find(|g| g.from_teacher && g.relation.is_empty())
    {
        missing.push(format!(
            "教師的語言目標「{}」要寫 supports 與 relation：「學生要用……，才能……」，「才能」後面接它支持的內容目標。",
            if g.zh.is_empty() { &g.en } else { &g.zh }
        ));
    }
    let background = clean_text(&raw.background, BACKGROUND_CHARS);
    if background.is_empty() {
        missing.push(
            "background 是空的：要寫出引起動機連結的學生生活經驗或舊知，以及怎麼連結。".to_string(),
        );
    }
    missing.extend(step_problems(&steps));
    let cited: HashSet<&str> = goals
        .iter()
        .flat_map(|g| g.curriculum_codes.iter().map(String::as_str))
        .collect();
    let curriculum = candidates
        .iter()
        .filter(|c| cited.contains(c.code.as_str()))
        .cloned()
        .collect();
    let mut seen_words = HashSet::new();
    let plan = ActivityPlan {
        title: clean_text(&raw.title, PLAN_TITLE_CHARS),
        goals,
        key_vocabulary: raw
            .key_vocabulary
            .iter()
            .map(|w| KeyWord {
                word: clean_text(&w.word, KEY_WORD_CHARS),
                zh: clean_text(&w.zh, KEY_WORD_ZH_CHARS),
            })
            .filter(|w| {
                w.word.chars().any(|c| c.is_ascii_alphabetic())
                    && seen_words.insert(w.word.to_lowercase())
            })
            .take(KEY_WORDS_MAX)
            .collect(),
        materials: clean_lines(&raw.materials, MATERIALS_MAX, MATERIAL_CHARS),
        higher_order_questions: raw
            .higher_order_questions
            .iter()
            .filter_map(|q| {
                let bloom = Bloom::parse(q.bloom.trim()).filter(|b| HIGHER_ORDER.contains(b))?;
                let question = clean_text(&q.question, QUESTION_CHARS);
                question
                    .chars()
                    .any(|c| c.is_ascii_alphabetic())
                    .then_some(HigherQuestion { question, bloom })
            })
            .take(QUESTIONS_MAX)
            .collect(),
        background,
        steps,
        review: clean_text(&raw.review, REVIEW_CHARS),
        assessment: clean_text(&raw.assessment, REVIEW_CHARS),
        design_reason: clean_text(&raw.design_reason, DESIGN_REASON_CHARS),
        curriculum,
    };
    Ok((plan, missing))
}

/// The answer of `prep_ask` and the chat as text: each paragraph plain (no Markdown) and capped,
/// the empty ones dropped, joined with `sep` and capped as a whole; follow-ups cleaned, empty
/// ones dropped.
pub fn clean_paragraphs(
    paragraphs: &[String],
    follow_ups: &[String],
    sep: &str,
) -> (String, Vec<String>) {
    let kept: Vec<String> = paragraphs
        .iter()
        .map(|p| clean_text(&strip_markdown(p.trim()), ANSWER_PARAGRAPH_CHARS))
        .filter(|p| !p.is_empty())
        .collect();
    (
        clip_chars(&kept.join(sep), ANSWER_CHARS),
        clean_lines(follow_ups, FOLLOW_UPS_MAX, FOLLOW_UP_CHARS),
    )
}

/// The checked answer: the paragraphs one per line ([`clean_paragraphs`]); an empty one fails.
pub fn clean_answer(raw: &RawAnswer) -> Result<Answer, String> {
    let (answer, follow_ups) = clean_paragraphs(&raw.paragraphs, &raw.follow_ups, "\n");
    if answer.is_empty() {
        return Err("answer 是空的。".to_string());
    }
    Ok(Answer { answer, follow_ups })
}

/// Markdown the prompt asks the model not to write: heading marks and bullet stars at the
/// start of a line (`clean_markup` already removes `**`).
fn strip_markdown(s: &str) -> String {
    s.lines()
        .map(|l| {
            let t = l.trim_start();
            let t = t.trim_start_matches('#').trim_start();
            match t.strip_prefix("* ") {
                Some(rest) => format!("・{rest}"),
                None => t.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The ideas of a plan's 引起動機 steps (title + idea), for a worksheet's warm-up brief.
pub fn warmup_ideas(plan: &ActivityPlan) -> Vec<String> {
    let mut out = Vec::new();
    for s in plan.steps.iter().filter(|s| s.phase == PHASE_WARMUP) {
        let ideas: Vec<(&str, &str)> = if s.options.is_empty() {
            vec![(s.title.as_str(), s.idea.as_str())]
        } else {
            s.options
                .iter()
                .map(|o| (o.title.as_str(), o.idea.as_str()))
                .collect()
        };
        for (title, idea) in ideas {
            let line = match (title.trim(), idea.trim()) {
                ("", i) => i.to_string(),
                (t, "") => t.to_string(),
                (t, i) => format!("{t}：{i}"),
            };
            if !line.is_empty() {
                out.push(line);
            }
        }
    }
    out
}
