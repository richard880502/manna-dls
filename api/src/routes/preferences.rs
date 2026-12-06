//! 初次使用設定與「我的備課偏好」(docs/ONBOARDING.md §2, §5).

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::preferences::{
    self, current_academic_year, PreferenceAnswers, PreferenceQuestion, Preferences,
    PREFERENCE_QUESTIONS, QUESTION_SET_VERSION,
};
use crate::AppState;

#[derive(Serialize)]
pub struct QuestionSet {
    pub question_set_version: i32,
    pub questions: &'static [PreferenceQuestion],
    /// The 民國學年度 now (it turns on 1 August), so the page can work out years of teaching
    /// from P1 the same way the server checks it.
    pub current_academic_year: i32,
}

pub async fn questions() -> Json<QuestionSet> {
    Json(QuestionSet {
        question_set_version: QUESTION_SET_VERSION,
        questions: &PREFERENCE_QUESTIONS,
        current_academic_year: current_academic_year(),
    })
}

/// `Preferences | null` — null means onboarding has not been done (or skipped) yet.
pub async fn get_mine(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Option<Preferences>>> {
    Ok(Json(preferences::latest(&state.db, teacher.id()).await?))
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrefSource {
    Onboarding,
    Settings,
}

impl PrefSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Onboarding => "onboarding",
            Self::Settings => "settings",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PutPreferences {
    pub answers: PreferenceAnswers,
    pub skipped: bool,
    pub source: PrefSource,
}

/// Saves a new version (never overwrites older ones).
pub async fn put_mine(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<PutPreferences>,
) -> AppResult<Json<Preferences>> {
    let answers = req.answers.normalized();
    answers.validate(current_academic_year())?;
    let mut tx = state.db.begin().await?;
    let saved = preferences::insert_version(
        &mut tx,
        teacher.id(),
        &answers,
        req.skipped,
        req.source.as_str(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(saved))
}
