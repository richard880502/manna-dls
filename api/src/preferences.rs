//! Onboarding preferences (docs/ONBOARDING.md §2): question set P1–P6, answer types, and how a
//! teacher's latest answers change AI behaviour (docs/API.md Phase 1.1).

use chrono::Datelike;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::error::{AppError, AppResult};
use crate::validation::max_chars_400;

/// Bump when the wording or options of [`PREFERENCE_QUESTIONS`] change; each saved
/// preference version records the set it answered. 2 (issues #282, #287): P1 asks for the
/// academic year a teacher started teaching instead of a bracket; P3 has nine options.
pub const QUESTION_SET_VERSION: i32 = 2;

/// Upper bound for the free-text class profile (P6 / `units.class_profile`).
pub const MAX_CLASS_PROFILE_CHARS: usize = 2000;

/// Upper bound for P3's 「其它」 text.
pub const MAX_HARDEST_OTHER_CHARS: usize = 100;

/// Earliest accepted P1 start year (民國 60 學年度).
pub const MIN_TEACHING_START_YEAR: i32 = 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrepRoute {
    Goal,
    Material,
    Student,
    Activity,
}

impl PrepRoute {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Goal => "goal",
            Self::Material => "material",
            Self::Student => "student",
            Self::Activity => "activity",
        }
    }
}

/// P3. Question set 1 offered goal, material, differentiation（差異化與時間安排）, activity,
/// worksheet（學習單與評量）and ai_communication; set 2 split the two combined options
/// (timing, assessment) and added `other` with free text in `hardest_other`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Hardest {
    Goal,
    Material,
    Activity,
    Differentiation,
    Timing,
    Worksheet,
    Assessment,
    AiCommunication,
    Other,
}

/// P1 in question set 1 (a bracket). Set 2 asks for the start year instead; a bracket saved
/// earlier stays in its version and is carried into new ones until the start year is given.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Experience {
    #[serde(rename = "0-2")]
    Novice,
    #[serde(rename = "3-9")]
    Mid,
    #[serde(rename = "10+")]
    Senior,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiExperience {
    None,
    Sometimes,
    Often,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    Concise,
    Medium,
    Detailed,
}

/// `PreferenceAnswers` from docs/API.md. Unknown fields or enum values are rejected (400).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PreferenceAnswers {
    /// Legacy P1 bracket (question set 1); cleared once `teaching_start_year` is given.
    pub experience: Option<Experience>,
    /// P1: the 民國學年度 the teacher started teaching (full-time or substitute, not the
    /// practicum; primary and junior high count).
    pub teaching_start_year: Option<i32>,
    /// P1: years away from teaching since then (0 unless the teacher says otherwise).
    #[serde(default)]
    pub teaching_break_years: i32,
    pub start_from: Option<PrepRoute>,
    #[serde(default)]
    pub hardest: Vec<Hardest>,
    /// P3 「其它」: what the teacher wrote; empty unless `hardest` has `other`.
    #[serde(default)]
    pub hardest_other: String,
    pub ai_experience: Option<AiExperience>,
    pub detail: Option<Detail>,
    #[serde(default)]
    pub class_profile: String,
}

impl PreferenceAnswers {
    pub fn has_hardest(&self, h: Hardest) -> bool {
        self.hardest.contains(&h)
    }

    /// Removes duplicate `hardest` entries (first occurrence kept) and trims the free text.
    /// 「其它」 text is kept only while `other` is chosen; break years only with a start year.
    /// A start year replaces the legacy bracket (older versions keep theirs).
    pub fn normalized(mut self) -> Self {
        let mut seen = Vec::new();
        self.hardest.retain(|h| {
            let new = !seen.contains(h);
            seen.push(*h);
            new
        });
        self.class_profile = self.class_profile.trim().to_string();
        self.hardest_other = if self.has_hardest(Hardest::Other) {
            self.hardest_other.trim().to_string()
        } else {
            String::new()
        };
        if self.teaching_start_year.is_some() {
            self.experience = None;
        } else {
            self.teaching_break_years = 0;
        }
        self
    }

    /// Checks on a save (400 otherwise): the start year lies between 民國 60 and
    /// `current_year`, and the break fits inside the years since then.
    pub fn validate(&self, current_year: i32) -> AppResult<()> {
        check_class_profile(&self.class_profile)?;
        max_chars_400("「其它」", &self.hardest_other, MAX_HARDEST_OTHER_CHARS)?;
        if let Some(start) = self.teaching_start_year {
            if !(MIN_TEACHING_START_YEAR..=current_year).contains(&start) {
                return Err(AppError::bad_request(format!(
                    "開始任教的學年度要介於 {MIN_TEACHING_START_YEAR} 到 {current_year} 之間。"
                )));
            }
            let most = current_year - start;
            if !(0..=most).contains(&self.teaching_break_years) {
                return Err(AppError::bad_request(format!(
                    "中間離開教職的年數要介於 0 到 {most} 年之間。"
                )));
            }
        } else if self.teaching_break_years < 0 {
            return Err(AppError::bad_request("中間離開教職的年數不能小於 0。"));
        }
        Ok(())
    }

    /// Years of teaching in `current_year` (the first year counts as 0); None without a start year.
    pub fn experience_years(&self, current_year: i32) -> Option<i32> {
        self.teaching_start_year
            .map(|start| (current_year - start - self.teaching_break_years).max(0))
    }

    /// The experience level AI adjustments use: the four bands of issue #287 from the start
    /// year, or the legacy bracket until the teacher gives one.
    pub fn ai_experience_band(&self, current_year: i32) -> Option<&'static str> {
        match self.experience_years(current_year) {
            Some(years) => Some(ai_band(years)),
            None => self.experience.map(|e| match e {
                Experience::Novice => "0-2",
                Experience::Mid => "3-9",
                Experience::Senior => "10+",
            }),
        }
    }

    /// Length instruction injected into every AI call (P5).
    pub fn detail_instruction(&self) -> &'static str {
        detail_instruction(self.detail)
    }
}

// ---------------------------------------------------------------- teaching experience

/// The 民國學年度 of `now` in Taiwan; a new academic year starts on 1 August.
pub fn academic_year(now: chrono::DateTime<chrono::Utc>) -> i32 {
    let taipei = chrono::FixedOffset::east_opt(8 * 3600).expect("valid offset");
    let local = now.with_timezone(&taipei);
    local.year() - if local.month() >= 8 { 1911 } else { 1912 }
}

/// The current academic year (see [`academic_year`]).
pub fn current_academic_year() -> i32 {
    academic_year(chrono::Utc::now())
}

/// AI adjustment bands (issue #287): 0–3, 4–7, 8–15, 16+.
pub fn ai_band(years: i32) -> &'static str {
    match years {
        ..=3 => "0-3",
        4..=7 => "4-7",
        8..=15 => "8-15",
        _ => "16+",
    }
}

// Research groupings (issue #287). The research view `research.teachers` computes the same
// bands in SQL (migration 0089); the unit tests below pin both to these boundaries.

/// OECD TALIS: novice teachers have at most five years.
pub fn exp_talis(years: i32) -> &'static str {
    if years <= 5 {
        "0-5"
    } else {
        "6+"
    }
}

/// Day et al. (VITAE) professional life phases.
pub fn exp_vitae(years: i32) -> &'static str {
    match years {
        ..=3 => "0-3",
        4..=7 => "4-7",
        8..=15 => "8-15",
        16..=23 => "16-23",
        24..=30 => "24-30",
        _ => "31+",
    }
}

pub fn exp_10yr(years: i32) -> &'static str {
    if years <= 10 {
        "0-10"
    } else {
        "11+"
    }
}

pub fn detail_instruction(detail: Option<Detail>) -> &'static str {
    match detail {
        Some(Detail::Concise) => "精簡——每一項內容兩句以內。",
        Some(Detail::Medium) => "適中——每一項內容三句以內。",
        Some(Detail::Detailed) => "詳細——每一項內容五句以內。",
        None => "老師沒有指定，維持簡短、每一項內容不超過五句。",
    }
}

pub fn detail_label(detail: Option<Detail>) -> &'static str {
    match detail {
        Some(Detail::Concise) => "精簡",
        Some(Detail::Medium) => "適中",
        Some(Detail::Detailed) => "詳細",
        None => "未指定",
    }
}

// ---------------------------------------------------------------- question set

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PrefOption {
    pub value: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PreferenceQuestion {
    pub id: &'static str,
    pub prompt: &'static str,
    /// A line under the prompt (empty when there is none).
    pub hint: &'static str,
    pub options: &'static [PrefOption],
    pub multi: bool,
}

const fn opt(value: &'static str, label: &'static str) -> PrefOption {
    PrefOption { value, label }
}

/// P1–P6 (ONBOARDING §2). Option values match the enums above. P1 is two numbers
/// (`teaching_start_year`, `teaching_break_years`) and P6 free text, so neither has options.
pub const PREFERENCE_QUESTIONS: [PreferenceQuestion; 6] = [
    PreferenceQuestion {
        id: "P1",
        prompt: "你從哪一學年度開始擔任教師？",
        hint: "填民國學年度，例如 105。專任與代理都算，不含實習；國中小也算。",
        options: &[],
        multi: false,
    },
    PreferenceQuestion {
        id: "P2",
        prompt: "你通常從哪裡開始備課？",
        hint: "",
        options: &[
            opt("material", "課文或教材"),
            opt("goal", "學習目標"),
            opt("student", "學生的問題"),
            opt("activity", "活動點子"),
        ],
        multi: false,
    },
    PreferenceQuestion {
        id: "P3",
        prompt: "哪些步驟最花時間或最困難？（可複選）",
        hint: "",
        options: &[
            opt("goal", "設定學習目標"),
            opt("material", "尋找合適教材"),
            opt("activity", "設計教學活動"),
            opt("differentiation", "設計差異化活動"),
            opt("timing", "安排課堂時間"),
            opt("worksheet", "設計學習單"),
            opt("assessment", "設計評量方式"),
            opt("ai_communication", "跟 AI 溝通"),
            opt("other", "其它"),
        ],
        multi: true,
    },
    PreferenceQuestion {
        id: "P4",
        prompt: "你使用 AI 備課的經驗",
        hint: "",
        options: &[
            opt("none", "沒用過"),
            opt("sometimes", "偶爾"),
            opt("often", "常用"),
        ],
        multi: false,
    },
    PreferenceQuestion {
        id: "P5",
        prompt: "AI 建議希望多詳細？",
        hint: "",
        options: &[
            opt("concise", "精簡"),
            opt("medium", "適中"),
            opt("detailed", "詳細"),
        ],
        multi: false,
    },
    PreferenceQuestion {
        id: "P6",
        prompt: "我的班級特性（選填；不要寫學生姓名或個人資料）",
        hint: "",
        options: &[],
        multi: false,
    },
];

// ---------------------------------------------------------------- storage

#[derive(Debug, Clone, Serialize)]
pub struct Preferences {
    pub version_no: i32,
    pub question_set_version: i32,
    pub answers: PreferenceAnswers,
    pub skipped: bool,
    pub source: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(sqlx::FromRow)]
struct PrefRow {
    version_no: i32,
    question_set_version: i32,
    answers: serde_json::Value,
    skipped: bool,
    source: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl PrefRow {
    fn into_prefs(self) -> Preferences {
        Preferences {
            version_no: self.version_no,
            question_set_version: self.question_set_version,
            // Stored answers were validated on write; a later schema change falls back to
            // defaults rather than failing every request.
            answers: serde_json::from_value(self.answers).unwrap_or_default(),
            skipped: self.skipped,
            source: self.source,
            created_at: self.created_at,
        }
    }
}

pub const PREF_COLS: &str =
    "version_no, question_set_version, answers, skipped, source, created_at";

pub async fn latest(db: &PgPool, teacher_id: i64) -> sqlx::Result<Option<Preferences>> {
    let row: Option<PrefRow> = sqlx::query_as(&format!(
        "SELECT {PREF_COLS} FROM teacher_preferences WHERE teacher_id = $1
          ORDER BY version_no DESC LIMIT 1"
    ))
    .bind(teacher_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(PrefRow::into_prefs))
}

/// The latest answers, or all-default answers when the teacher has none yet.
pub async fn latest_answers(db: &PgPool, teacher_id: i64) -> sqlx::Result<PreferenceAnswers> {
    Ok(latest(db, teacher_id)
        .await?
        .map(|p| p.answers)
        .unwrap_or_default())
}

/// Inserts a new version (version_no = previous + 1) inside `tx`.
pub async fn insert_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    teacher_id: i64,
    answers: &PreferenceAnswers,
    skipped: bool,
    source: &str,
) -> sqlx::Result<Preferences> {
    // Serialize concurrent saves of the same teacher so version_no stays gapless and unique.
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR UPDATE")
        .bind(teacher_id)
        .execute(&mut **tx)
        .await?;
    let answers_json = serde_json::to_value(answers).map_err(|e| sqlx::Error::Encode(e.into()))?;
    let row: PrefRow = sqlx::query_as(&format!(
        "INSERT INTO teacher_preferences (teacher_id, version_no, question_set_version, answers, skipped, source)
         VALUES ($1, (SELECT COALESCE(MAX(version_no), 0) + 1 FROM teacher_preferences WHERE teacher_id = $1),
                 $2, $3, $4, $5)
         RETURNING {PREF_COLS}"
    ))
    .bind(teacher_id)
    .bind(QUESTION_SET_VERSION)
    .bind(answers_json)
    .bind(skipped)
    .bind(source)
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.into_prefs())
}

/// Validates an optional class profile from a unit request.
pub fn check_class_profile(s: &str) -> AppResult<()> {
    max_chars_400("班級特性", s, MAX_CLASS_PROFILE_CHARS)
}

/// Summary of the preference fields that change AI behaviour, for the `context` list.
pub fn preference_summary(a: &PreferenceAnswers, extra: &[&str]) -> String {
    let mut parts = vec![format!("建議長度：{}", detail_label(a.detail))];
    parts.extend(extra.iter().map(|s| s.to_string()));
    parts.join("；")
}

/// JSON copy of the answers used in AI input snapshots. `experience_band` is the level AI
/// adjustments use ([`PreferenceAnswers::ai_experience_band`]), from the start year when given
/// (`experience_from: "start_year"`) or the legacy bracket (`"legacy"`).
pub fn snapshot(a: &PreferenceAnswers) -> Value {
    let band = a.ai_experience_band(current_academic_year());
    let from = match (a.teaching_start_year, band) {
        (Some(_), _) => Some("start_year"),
        (None, Some(_)) => Some("legacy"),
        (None, None) => None,
    };
    json!({ "detail": a.detail, "hardest": a.hardest, "experience_band": band, "experience_from": from })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn question_options_match_enums() {
        let p2: Vec<&str> = PREFERENCE_QUESTIONS[1]
            .options
            .iter()
            .map(|o| o.value)
            .collect();
        for v in p2 {
            serde_json::from_value::<PrepRoute>(json!(v)).unwrap();
        }
        assert!(PREFERENCE_QUESTIONS[0].options.is_empty());
        assert_eq!(PREFERENCE_QUESTIONS[2].options.len(), 9);
        for o in PREFERENCE_QUESTIONS[2].options {
            serde_json::from_value::<Hardest>(json!(o.value)).unwrap();
        }
        for o in PREFERENCE_QUESTIONS[3].options {
            serde_json::from_value::<AiExperience>(json!(o.value)).unwrap();
        }
        for o in PREFERENCE_QUESTIONS[4].options {
            serde_json::from_value::<Detail>(json!(o.value)).unwrap();
        }
        assert!(PREFERENCE_QUESTIONS[2].multi);
        assert!(PREFERENCE_QUESTIONS[5].options.is_empty());
        let ids: Vec<&str> = PREFERENCE_QUESTIONS.iter().map(|q| q.id).collect();
        assert_eq!(ids, ["P1", "P2", "P3", "P4", "P5", "P6"]);
    }

    #[test]
    fn answers_roundtrip_and_reject_unknown_values() {
        let v = json!({
            "experience": "10+", "teaching_start_year": null, "teaching_break_years": 0,
            "start_from": "material", "hardest": ["differentiation", "ai_communication"],
            "hardest_other": "", "ai_experience": "none", "detail": "concise", "class_profile": "高二普通班"
        });
        let a: PreferenceAnswers = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(a.experience, Some(Experience::Senior));
        assert!(a.has_hardest(Hardest::AiCommunication));
        assert_eq!(serde_json::to_value(&a).unwrap(), v);
        // Answers saved under question set 1 (no P1 start year, no 「其它」) still read.
        let old: PreferenceAnswers = serde_json::from_value(json!({
            "experience": "3-9", "hardest": ["worksheet"], "class_profile": ""
        }))
        .unwrap();
        assert_eq!(old.teaching_start_year, None);
        assert_eq!(old.teaching_break_years, 0);
        assert!(
            serde_json::from_value::<PreferenceAnswers>(json!({"start_from": "textbook"})).is_err()
        );
        assert!(serde_json::from_value::<PreferenceAnswers>(json!({"hardest": ["time"]})).is_err());
        assert!(serde_json::from_value::<PreferenceAnswers>(json!({"colour": "red"})).is_err());
        let empty: PreferenceAnswers = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, PreferenceAnswers::default());
    }

    #[test]
    fn normalization_dedups_hardest() {
        let a = PreferenceAnswers {
            hardest: vec![Hardest::Goal, Hardest::Worksheet, Hardest::Goal],
            class_profile: "  三十人  ".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(a.hardest, vec![Hardest::Goal, Hardest::Worksheet]);
        assert_eq!(a.class_profile, "三十人");
    }

    #[test]
    fn normalization_keeps_other_text_and_break_years_only_where_they_apply() {
        let a = PreferenceAnswers {
            hardest: vec![Hardest::Timing],
            hardest_other: "  寫教案  ".into(),
            teaching_break_years: 2,
            experience: Some(Experience::Mid),
            ..Default::default()
        }
        .normalized();
        assert_eq!(a.hardest_other, "");
        assert_eq!(a.teaching_break_years, 0);
        assert_eq!(
            a.experience,
            Some(Experience::Mid),
            "legacy bracket kept without a start year"
        );

        let b = PreferenceAnswers {
            hardest: vec![Hardest::Other],
            hardest_other: "  寫教案  ".into(),
            teaching_start_year: Some(105),
            teaching_break_years: 1,
            experience: Some(Experience::Mid),
            ..Default::default()
        }
        .normalized();
        assert_eq!(b.hardest_other, "寫教案");
        assert_eq!(b.teaching_break_years, 1);
        assert_eq!(b.experience, None, "the start year replaces the bracket");
    }

    #[test]
    fn academic_year_turns_on_the_first_of_august_in_taiwan() {
        let at = |s: &str| {
            chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M")
                .unwrap()
                .and_utc()
        };
        assert_eq!(academic_year(at("2026-12-06 00:00")), 115);
        assert_eq!(
            academic_year(at("2026-07-31 15:59")),
            114,
            "23:59 on 31 July in Taipei"
        );
        assert_eq!(
            academic_year(at("2026-07-31 16:00")),
            115,
            "00:00 on 1 August in Taipei"
        );
        assert_eq!(academic_year(at("2027-01-15 00:00")), 115);
    }

    #[test]
    fn start_year_and_break_are_validated_against_the_current_year() {
        let with = |start: Option<i32>, gap: i32| PreferenceAnswers {
            teaching_start_year: start,
            teaching_break_years: gap,
            ..Default::default()
        };
        assert!(with(Some(60), 0).validate(115).is_ok());
        assert!(with(Some(115), 0).validate(115).is_ok());
        assert!(with(Some(105), 10).validate(115).is_ok());
        assert!(with(None, 0).validate(115).is_ok());
        assert!(with(Some(59), 0).validate(115).is_err());
        assert!(with(Some(116), 0).validate(115).is_err());
        assert!(with(Some(105), 11).validate(115).is_err());
        assert!(with(Some(105), -1).validate(115).is_err());
        assert!(with(None, -1).validate(115).is_err());
        let long_other = PreferenceAnswers {
            hardest: vec![Hardest::Other],
            hardest_other: "字".repeat(MAX_HARDEST_OTHER_CHARS + 1),
            ..Default::default()
        };
        assert!(long_other.validate(115).is_err());
    }

    #[test]
    fn snapshot_says_where_the_experience_band_comes_from() {
        let now = current_academic_year();
        let from_year = PreferenceAnswers {
            experience: Some(Experience::Mid),
            teaching_start_year: Some(now - 5),
            hardest: vec![Hardest::Goal],
            ..Default::default()
        };
        let snap = snapshot(&from_year);
        assert_eq!(snap["experience_band"], "4-7");
        assert_eq!(snap["experience_from"], "start_year");
        assert_eq!(snap["hardest"], json!(["goal"]));
        let legacy = PreferenceAnswers {
            experience: Some(Experience::Mid),
            ..Default::default()
        };
        let snap = snapshot(&legacy);
        assert_eq!(snap["experience_band"], "3-9");
        assert_eq!(snap["experience_from"], "legacy");
        let snap = snapshot(&PreferenceAnswers::default());
        assert_eq!(snap["experience_band"], Value::Null);
        assert_eq!(snap["experience_from"], Value::Null);
    }

    #[test]
    fn experience_years_and_bands() {
        let a = PreferenceAnswers {
            teaching_start_year: Some(105),
            teaching_break_years: 2,
            ..Default::default()
        };
        assert_eq!(a.experience_years(115), Some(8));
        assert_eq!(a.ai_experience_band(115), Some("8-15"));
        let first_year = PreferenceAnswers {
            teaching_start_year: Some(115),
            ..Default::default()
        };
        assert_eq!(first_year.experience_years(115), Some(0));
        let legacy = PreferenceAnswers {
            experience: Some(Experience::Novice),
            ..Default::default()
        };
        assert_eq!(legacy.experience_years(115), None);
        assert_eq!(
            legacy.ai_experience_band(115),
            Some("0-2"),
            "old answer until re-answered"
        );
        assert_eq!(PreferenceAnswers::default().ai_experience_band(115), None);

        let bands = |f: fn(i32) -> &'static str| -> Vec<&'static str> {
            [0, 3, 4, 5, 6, 7, 8, 10, 11, 15, 16, 23, 24, 30, 31]
                .map(f)
                .to_vec()
        };
        assert_eq!(
            bands(ai_band),
            [
                "0-3", "0-3", "4-7", "4-7", "4-7", "4-7", "8-15", "8-15", "8-15", "8-15", "16+",
                "16+", "16+", "16+", "16+"
            ]
        );
        assert_eq!(
            bands(exp_talis),
            [
                "0-5", "0-5", "0-5", "0-5", "6+", "6+", "6+", "6+", "6+", "6+", "6+", "6+", "6+",
                "6+", "6+"
            ]
        );
        assert_eq!(
            bands(exp_vitae),
            [
                "0-3", "0-3", "4-7", "4-7", "4-7", "4-7", "8-15", "8-15", "8-15", "8-15", "16-23",
                "16-23", "24-30", "24-30", "31+"
            ]
        );
        assert_eq!(
            bands(exp_10yr),
            [
                "0-10", "0-10", "0-10", "0-10", "0-10", "0-10", "0-10", "0-10", "11+", "11+",
                "11+", "11+", "11+", "11+", "11+"
            ]
        );
    }

    #[test]
    fn detail_instructions_follow_contract() {
        assert!(detail_instruction(Some(Detail::Concise)).contains("兩句"));
        assert!(detail_instruction(Some(Detail::Medium)).contains("三句"));
        assert!(detail_instruction(Some(Detail::Detailed)).contains("五句"));
    }
}
