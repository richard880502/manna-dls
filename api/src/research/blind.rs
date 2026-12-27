use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Serialize;

/// One result turn of a session that was given a model (`research.blind_results`).
#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct ResultRow {
    pub turn_id: i64,
    pub session_id: i64,
    pub round_id: i64,
    pub model_id: i64,
    pub blind_model_id: Option<i64>,
    pub blind_excluded: bool,
    pub teacher_id: i64,
    pub research_id: String,
    pub school_track: String,
    pub teacher_role: String,
    pub result_kind: String,
    pub kind: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub wait_secs: Option<f64>,
    pub worksheet_id: Option<i64>,
    pub used_models: Vec<String>,
    pub timeouts: i64,
    pub tokens: i64,
    pub score: Option<i16>,
    pub reasons: Vec<String>,
    pub comment: Option<String>,
    pub shown_at: Option<DateTime<Utc>>,
    pub skipped_at: Option<DateTime<Utc>>,
    pub rated_at: Option<DateTime<Utc>>,
    pub worksheet_version_no: Option<i32>,
    pub thumbs_up: i64,
    pub thumbs_down: i64,
    pub exported: bool,
    pub edits: i64,
    pub consent_at: Option<DateTime<Utc>>,
    pub consent_version: Option<i32>,
    /// Whether the CSV may carry it: the teacher agreed to research use.
    pub exportable: bool,
}

/// One compared model of a round (`research.blind_models`).
#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct ModelRow {
    pub id: i64,
    pub round_id: i64,
    pub position: i32,
    pub provider: String,
    pub model: String,
    pub weight: i32,
    pub stopped_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct Filters {
    pub result_kind: Option<String>,
    pub school_track: Option<String>,
    #[serde(default)]
    pub include_staff: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelStats {
    pub model_id: i64,
    pub provider: String,
    pub model: String,
    pub weight: i32,
    pub stopped_at: Option<DateTime<Utc>>,
    pub teachers: i64,
    pub sessions: i64,
    pub results: i64,
    pub done: i64,
    pub failed_rate: Option<f64>,
    pub timeout_rate: Option<f64>,
    pub wait_median_secs: Option<f64>,
    pub wait_p95_secs: Option<f64>,
    pub tokens: i64,
    pub ratings: i64,
    pub rated_teachers: i64,
    pub score_mean: Option<f64>,
    pub score_teacher_mean: Option<f64>,
    pub score_counts: [i64; 5],
    pub answer_rate: Option<f64>,
    pub reasons: BTreeMap<String, i64>,
    pub thumbs_up: i64,
    pub thumbs_down: i64,
    pub export_rate: Option<f64>,
    pub edits_per_result: Option<f64>,
    pub enough: bool,
    pub mismatched: i64,
}

const CSV_HEADER: [&str; 21] = [
    "turn_id",
    "session_id",
    "research_id",
    "school_track",
    "model",
    "result_kind",
    "status",
    "wait_secs",
    "tokens",
    "score",
    "reasons",
    "answered",
    "skipped",
    "worksheet_version_no",
    "thumbs_up",
    "thumbs_down",
    "exported",
    "edits",
    "mismatch",
    "consent_version",
    "consent_at",
];

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

/// Nearest rank on already sorted values: the value at index ceil(p·n) − 1.
fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (p * sorted.len() as f64).ceil() as usize;
    let rank = rank.clamp(1, sorted.len());
    sorted.get(rank - 1).copied()
}

fn ratio(numerator: i64, denominator: i64) -> Option<f64> {
    if denominator == 0 {
        None
    } else {
        Some(round2(numerator as f64 / denominator as f64))
    }
}

/// Which rows count: never a blind-excluded turn, by default only teachers, plus the filters.
pub fn counts(row: &ResultRow, f: &Filters) -> bool {
    if row.blind_excluded {
        return false;
    }
    if !f.include_staff && row.teacher_role != "teacher" {
        return false;
    }
    if let Some(kind) = f.result_kind.as_deref() {
        if row.result_kind != kind {
            return false;
        }
    }
    if let Some(track) = f.school_track.as_deref() {
        if row.school_track != track {
            return false;
        }
    }
    true
}

fn is_mismatch(row: &ResultRow, model: &ModelRow) -> bool {
    !row.used_models.is_empty()
        && !(row.used_models.len() == 1 && row.used_models[0] == model.model)
}

pub fn stats(models: &[ModelRow], rows: &[ResultRow], f: &Filters) -> Vec<ModelStats> {
    models
        .iter()
        .map(|model| {
            let picked: Vec<&ResultRow> = rows
                .iter()
                .filter(|row| row.model_id == model.id && counts(row, f))
                .collect();
            let done: Vec<&&ResultRow> = picked.iter().filter(|row| row.status == "done").collect();
            let rated: Vec<&&ResultRow> = picked.iter().filter(|row| row.score.is_some()).collect();
            let shown = picked.iter().filter(|row| row.shown_at.is_some()).count();
            let mut waits: Vec<f64> = done.iter().filter_map(|row| row.wait_secs).collect();
            waits.sort_by(f64::total_cmp);
            let mut score_counts = [0_i64; 5];
            let mut reasons: BTreeMap<String, i64> = BTreeMap::new();
            let mut by_teacher: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
            for row in &rated {
                let score = i64::from(row.score.unwrap_or_default());
                let index = usize::try_from(score).unwrap_or_default();
                if (1..=5).contains(&index) {
                    score_counts[index - 1] += 1;
                }
                for reason in &row.reasons {
                    *reasons.entry(reason.clone()).or_insert(0) += 1;
                }
                by_teacher
                    .entry(row.teacher_id)
                    .or_default()
                    .push(score as f64);
            }
            let teacher_means: Vec<f64> = by_teacher
                .values()
                .filter_map(|scores| mean(scores))
                .collect();
            let scores: Vec<f64> = rated
                .iter()
                .map(|row| f64::from(row.score.unwrap_or_default()))
                .collect();
            let rated_teachers = BTreeSet::from_iter(rated.iter().map(|row| row.teacher_id)).len();
            ModelStats {
                model_id: model.id,
                provider: model.provider.clone(),
                model: model.model.clone(),
                weight: model.weight,
                stopped_at: model.stopped_at,
                teachers: BTreeSet::from_iter(picked.iter().map(|row| row.teacher_id)).len() as i64,
                sessions: BTreeSet::from_iter(picked.iter().map(|row| row.session_id)).len() as i64,
                results: picked.len() as i64,
                done: done.len() as i64,
                failed_rate: ratio(
                    picked.iter().filter(|row| row.status == "failed").count() as i64,
                    picked.len() as i64,
                ),
                timeout_rate: ratio(
                    picked.iter().filter(|row| row.timeouts > 0).count() as i64,
                    picked.len() as i64,
                ),
                wait_median_secs: percentile(&waits, 0.5).map(round2),
                wait_p95_secs: percentile(&waits, 0.95).map(round2),
                tokens: picked.iter().map(|row| row.tokens).sum(),
                ratings: rated.len() as i64,
                rated_teachers: rated_teachers as i64,
                score_mean: mean(&scores).map(round2),
                score_teacher_mean: mean(&teacher_means).map(round2),
                score_counts,
                answer_rate: ratio(rated.len() as i64, shown as i64),
                reasons,
                thumbs_up: picked.iter().map(|row| row.thumbs_up).sum(),
                thumbs_down: picked.iter().map(|row| row.thumbs_down).sum(),
                export_rate: ratio(
                    done.iter().filter(|row| row.exported).count() as i64,
                    done.len() as i64,
                ),
                edits_per_result: ratio(done.iter().map(|row| row.edits).sum(), done.len() as i64),
                enough: rated.len() as i64 >= 30 && rated_teachers as i64 >= 10,
                mismatched: done.iter().filter(|row| is_mismatch(row, model)).count() as i64,
            }
        })
        .collect()
}

/// The rows that count but that [`csv`] leaves out, because their teachers have not agreed.
pub fn not_exported(rows: &[ResultRow], f: &Filters) -> usize {
    rows.iter()
        .filter(|row| counts(row, f) && !row.exportable)
        .count()
}

pub fn csv(rows: &[ResultRow], models: &[ModelRow], f: &Filters, with_comments: bool) -> Vec<u8> {
    let mut header: Vec<&str> = CSV_HEADER.to_vec();
    if with_comments {
        header.push("comment");
    }
    let mut writer = csv::Writer::from_writer(Vec::from("\u{feff}".as_bytes()));
    let _ = writer.write_record(&header);
    for model in models {
        for row in rows
            .iter()
            .filter(|row| row.model_id == model.id && counts(row, f) && row.exportable)
        {
            let mut fields = vec![
                row.turn_id.to_string(),
                row.session_id.to_string(),
                row.research_id.clone(),
                row.school_track.clone(),
                model.model.clone(),
                row.result_kind.clone(),
                row.status.clone(),
                row.wait_secs
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                row.tokens.to_string(),
                row.score.map(|score| score.to_string()).unwrap_or_default(),
                row.reasons.join("|"),
                row.shown_at.is_some().to_string(),
                row.skipped_at.is_some().to_string(),
                row.worksheet_version_no
                    .map(|version| version.to_string())
                    .unwrap_or_default(),
                row.thumbs_up.to_string(),
                row.thumbs_down.to_string(),
                row.exported.to_string(),
                row.edits.to_string(),
                is_mismatch(row, model).to_string(),
                row.consent_version
                    .map(|version| version.to_string())
                    .unwrap_or_default(),
                row.consent_at.map(|at| at.to_rfc3339()).unwrap_or_default(),
            ];
            if with_comments {
                fields.push(row.comment.clone().unwrap_or_default());
            }
            let _ = writer.write_record(fields);
        }
    }
    writer.into_inner().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2025-01-01T00:00:00Z")
            .expect("valid timestamp")
            .with_timezone(&Utc)
    }

    fn base(turn_id: i64) -> ResultRow {
        ResultRow {
            turn_id,
            session_id: 100 + turn_id,
            round_id: 1,
            model_id: 1,
            blind_model_id: Some(1),
            blind_excluded: false,
            teacher_id: 10 + turn_id,
            research_id: format!("R-{turn_id}"),
            school_track: "public".to_string(),
            teacher_role: "teacher".to_string(),
            result_kind: "worksheet".to_string(),
            kind: "worksheet".to_string(),
            status: "done".to_string(),
            created_at: ts(),
            finished_at: Some(ts()),
            wait_secs: Some(0.0),
            worksheet_id: Some(turn_id),
            used_models: vec!["model-a".to_string()],
            timeouts: 0,
            tokens: 0,
            score: None,
            reasons: vec![],
            comment: None,
            shown_at: Some(ts()),
            skipped_at: None,
            rated_at: Some(ts()),
            worksheet_version_no: Some(1),
            thumbs_up: 0,
            thumbs_down: 0,
            exported: false,
            edits: 0,
            consent_at: None,
            consent_version: None,
            exportable: true,
        }
    }

    fn models() -> Vec<ModelRow> {
        vec![
            ModelRow {
                id: 1,
                round_id: 1,
                position: 1,
                provider: "provider-a".to_string(),
                model: "model-a".to_string(),
                weight: 1,
                stopped_at: None,
            },
            ModelRow {
                id: 2,
                round_id: 1,
                position: 2,
                provider: "provider-b".to_string(),
                model: "model-b".to_string(),
                weight: 1,
                stopped_at: None,
            },
        ]
    }

    fn rows() -> Vec<ResultRow> {
        let mut r1 = base(1);
        r1.score = Some(5);
        r1.wait_secs = Some(10.0);
        r1.tokens = 100;
        r1.reasons = vec!["good".to_string()];
        r1.thumbs_up = 1;
        r1.exported = true;

        // The same teacher and session as r1: one teacher who rated twice (5 and 3).
        let mut r2 = base(2);
        r2.teacher_id = r1.teacher_id;
        r2.session_id = r1.session_id;
        r2.score = Some(3);
        r2.wait_secs = Some(20.0);
        r2.tokens = 50;
        r2.reasons = vec!["slow".to_string()];
        r2.edits = 1;

        let mut r3 = base(3);
        r3.score = Some(4);
        r3.wait_secs = Some(30.0);
        r3.tokens = 70;
        r3.thumbs_up = 1;
        r3.exported = true;

        let mut r4 = base(4);
        r4.score = Some(2);
        r4.wait_secs = Some(40.0);
        r4.tokens = 80;
        r4.reasons = vec!["other".to_string()];
        r4.thumbs_down = 1;
        r4.edits = 2;
        r4.school_track = "private".to_string();

        let mut r5 = base(5);
        r5.status = "failed".to_string();
        r5.wait_secs = None;
        r5.tokens = 10;
        r5.result_kind = "assessment".to_string();
        r5.school_track = "private".to_string();

        let mut r6 = base(6);
        r6.wait_secs = Some(50.0);
        r6.tokens = 20;
        r6.shown_at = None;
        r6.timeouts = 2;
        r6.used_models = vec![];
        r6.result_kind = "activity".to_string();

        let mut r7 = base(7);
        r7.wait_secs = Some(60.0);
        r7.tokens = 30;
        r7.used_models = vec!["model-b".to_string()];
        r7.result_kind = "kit".to_string();
        r7.school_track = "private".to_string();

        let mut r8 = base(8);
        r8.teacher_role = "pi".to_string();
        r8.wait_secs = Some(70.0);
        r8.tokens = 5;
        r8.shown_at = None;

        let mut r9 = base(9);
        r9.blind_excluded = true;
        r9.score = Some(1);

        vec![r1, r2, r3, r4, r5, r6, r7, r8, r9]
    }

    #[test]
    fn stats_default_excludes_staff_and_blind_rows() {
        let stats = stats(&models(), &rows(), &Filters::default());
        let a = &stats[0];
        assert_eq!(a.model_id, 1);
        assert_eq!(a.model, "model-a");
        assert_eq!(a.teachers, 6);
        assert_eq!(a.sessions, 6);
        assert_eq!(a.results, 7);
        assert_eq!(a.done, 6);
        assert_eq!(a.failed_rate, Some(0.14));
        assert_eq!(a.timeout_rate, Some(0.14));
        assert_eq!(a.wait_median_secs, Some(30.0));
        assert_eq!(a.wait_p95_secs, Some(60.0));
        assert_eq!(a.tokens, 360);
        assert_eq!(a.ratings, 4);
        assert_eq!(a.rated_teachers, 3);
        assert_eq!(a.score_mean, Some(3.5));
        assert_eq!(a.score_teacher_mean, Some(3.33));
        assert_eq!(a.score_counts, [0, 1, 1, 1, 1]);
        assert_eq!(a.answer_rate, Some(0.67));
        assert_eq!(
            a.reasons.iter().collect::<Vec<(&String, &i64)>>(),
            vec![
                (&"good".to_string(), &1),
                (&"other".to_string(), &1),
                (&"slow".to_string(), &1),
            ]
        );
        assert_eq!(a.thumbs_up, 2);
        assert_eq!(a.thumbs_down, 1);
        assert_eq!(a.export_rate, Some(0.33));
        assert_eq!(a.edits_per_result, Some(0.5));
        assert!(!a.enough);
        assert_eq!(a.mismatched, 1);
    }

    #[test]
    fn stats_counts_staff_when_asked() {
        let f = Filters {
            include_staff: true,
            ..Filters::default()
        };
        let stats = stats(&models(), &rows(), &f);
        let a = &stats[0];
        assert_eq!(a.teachers, 7);
        assert_eq!(a.sessions, 7);
        assert_eq!(a.results, 8);
        assert_eq!(a.done, 7);
        assert_eq!(a.failed_rate, Some(0.13));
        assert_eq!(a.timeout_rate, Some(0.13));
        assert_eq!(a.wait_median_secs, Some(40.0));
        assert_eq!(a.wait_p95_secs, Some(70.0));
        assert_eq!(a.tokens, 365);
        assert_eq!(a.ratings, 4);
        assert_eq!(a.rated_teachers, 3);
        assert_eq!(a.score_mean, Some(3.5));
        assert_eq!(a.score_teacher_mean, Some(3.33));
        assert_eq!(a.answer_rate, Some(0.67));
        assert_eq!(a.export_rate, Some(0.29));
        assert_eq!(a.edits_per_result, Some(0.43));
        assert_eq!(a.mismatched, 1);
    }

    #[test]
    fn stats_filters_by_result_kind() {
        let f = Filters {
            result_kind: Some("worksheet".to_string()),
            ..Filters::default()
        };
        let stats = stats(&models(), &rows(), &f);
        let a = &stats[0];
        assert_eq!(a.results, 4);
        assert_eq!(a.done, 4);
        assert_eq!(a.teachers, 3);
        assert_eq!(a.sessions, 3);
        assert_eq!(a.failed_rate, Some(0.0));
        assert_eq!(a.timeout_rate, Some(0.0));
        assert_eq!(a.wait_median_secs, Some(20.0));
        assert_eq!(a.wait_p95_secs, Some(40.0));
        assert_eq!(a.tokens, 300);
        assert_eq!(a.ratings, 4);
        assert_eq!(a.rated_teachers, 3);
        assert_eq!(a.score_mean, Some(3.5));
        assert_eq!(a.score_teacher_mean, Some(3.33));
        assert_eq!(a.answer_rate, Some(1.0));
        assert_eq!(a.export_rate, Some(0.5));
        assert_eq!(a.edits_per_result, Some(0.75));
        assert_eq!(a.mismatched, 0);
        assert!(!a.enough);
    }

    #[test]
    fn a_model_stopped_midway_with_one_teacher() {
        let mut stopped = models();
        stopped[1].stopped_at = Some(ts());
        // One teacher on model B: a result before the stop (rated 4), then one after it, which ran
        // on the platform's model and is marked blind_excluded (rated 1, never counted).
        let mut before = base(20);
        before.model_id = 2;
        before.blind_model_id = Some(2);
        before.score = Some(4);
        before.used_models = vec!["model-b".to_string()];
        let mut after = base(21);
        after.model_id = 2;
        after.teacher_id = before.teacher_id;
        after.session_id = before.session_id;
        after.blind_model_id = None;
        after.blind_excluded = true;
        after.score = Some(1);
        after.used_models = vec!["platform-model".to_string()];
        let stats = stats(&stopped, &[before, after], &Filters::default());
        let b = &stats[1];
        assert_eq!(b.stopped_at, Some(ts()));
        assert_eq!(b.teachers, 1);
        assert_eq!(b.results, 1);
        assert_eq!(b.ratings, 1);
        assert_eq!(b.rated_teachers, 1);
        assert_eq!(b.score_mean, Some(4.0));
        assert_eq!(b.score_teacher_mean, Some(4.0));
        assert_eq!(b.score_counts, [0, 0, 0, 1, 0]);
        assert_eq!(b.answer_rate, Some(1.0));
        assert_eq!(b.mismatched, 0);
        assert!(!b.enough);
        // Model A has no rows here at all: no ratings, every rate empty.
        let a = &stats[0];
        assert_eq!(a.ratings, 0);
        assert_eq!(a.score_mean, None);
        assert_eq!(a.answer_rate, None);
    }

    #[test]
    fn stats_filters_by_school_track() {
        let f = Filters {
            school_track: Some("private".to_string()),
            ..Filters::default()
        };
        let stats = stats(&models(), &rows(), &f);
        let a = &stats[0];
        assert_eq!(a.results, 3);
        assert_eq!(a.done, 2);
        assert_eq!(a.teachers, 3);
        assert_eq!(a.failed_rate, Some(0.33));
        assert_eq!(a.timeout_rate, Some(0.0));
        assert_eq!(a.wait_median_secs, Some(40.0));
        assert_eq!(a.wait_p95_secs, Some(60.0));
        assert_eq!(a.tokens, 120);
        assert_eq!(a.ratings, 1);
        assert_eq!(a.rated_teachers, 1);
        assert_eq!(a.score_mean, Some(2.0));
        assert_eq!(a.score_teacher_mean, Some(2.0));
        assert_eq!(a.score_counts, [0, 1, 0, 0, 0]);
        assert_eq!(a.answer_rate, Some(0.33));
        assert_eq!(a.thumbs_up, 0);
        assert_eq!(a.thumbs_down, 1);
        assert_eq!(a.export_rate, Some(0.0));
        assert_eq!(a.edits_per_result, Some(1.0));
        assert_eq!(a.mismatched, 1);
    }

    #[test]
    fn model_without_rows_has_no_rates() {
        let stats = stats(&models(), &rows(), &Filters::default());
        let b = &stats[1];
        assert_eq!(b.model_id, 2);
        assert_eq!(b.teachers, 0);
        assert_eq!(b.sessions, 0);
        assert_eq!(b.results, 0);
        assert_eq!(b.done, 0);
        assert_eq!(b.failed_rate, None);
        assert_eq!(b.timeout_rate, None);
        assert_eq!(b.wait_median_secs, None);
        assert_eq!(b.wait_p95_secs, None);
        assert_eq!(b.tokens, 0);
        assert_eq!(b.ratings, 0);
        assert_eq!(b.rated_teachers, 0);
        assert_eq!(b.score_mean, None);
        assert_eq!(b.score_teacher_mean, None);
        assert_eq!(b.score_counts, [0, 0, 0, 0, 0]);
        assert_eq!(b.answer_rate, None);
        assert!(b.reasons.is_empty());
        assert_eq!(b.thumbs_up, 0);
        assert_eq!(b.thumbs_down, 0);
        assert_eq!(b.export_rate, None);
        assert_eq!(b.edits_per_result, None);
        assert!(!b.enough);
        assert_eq!(b.mismatched, 0);
    }

    #[test]
    fn percentile_uses_nearest_rank() {
        let values = [10.0, 20.0, 30.0, 40.0, 50.0];
        assert_eq!(percentile(&values, 0.5), Some(30.0));
        assert_eq!(percentile(&values, 0.95), Some(50.0));
        assert_eq!(percentile(&[], 0.5), None);
        assert_eq!(mean(&[]), None);
        assert_eq!(mean(&[1.0, 2.0, 3.0]), Some(2.0));
    }

    #[test]
    fn csv_writes_bom_header_and_quotes_comments() {
        let mut rows = rows();
        rows[0].comment = Some("很好, 但是 \"太慢\"".to_string());
        let bytes = csv(&rows, &models(), &Filters::default(), true);
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(bytes[3..].to_vec()).expect("utf-8");
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let headers = reader.headers().expect("headers").clone();
        assert_eq!(headers.len(), 22);
        assert_eq!(headers.get(0), Some("turn_id"));
        assert_eq!(headers.get(18), Some("mismatch"));
        assert_eq!(headers.get(21), Some("comment"));
        let records: Vec<csv::StringRecord> = reader
            .records()
            .map(|record| record.expect("record"))
            .collect();
        assert_eq!(records.len(), 7);
        assert_eq!(records[0].get(0), Some("1"));
        assert_eq!(records[0].get(10), Some("good"));
        assert_eq!(records[0].get(21), Some("很好, 但是 \"太慢\""));
        assert_eq!(records[1].get(21), Some(""));
        let seventh = records
            .iter()
            .find(|record| record.get(0) == Some("7"))
            .expect("turn 7");
        assert_eq!(seventh.get(18), Some("true"));
    }

    #[test]
    fn csv_leaves_out_teachers_who_have_not_agreed() {
        let mut rows = rows();
        rows[0].exportable = false;
        // Not counted by the filters, so not a row the CSV leaves out.
        rows[8].exportable = false;
        rows[2].consent_version = Some(2);
        rows[2].consent_at = Some(ts());
        let f = Filters::default();
        assert_eq!(not_exported(&rows, &f), 1);
        let bytes = csv(&rows, &models(), &f, false);
        let mut reader = csv::Reader::from_reader(&bytes[3..]);
        let records: Vec<csv::StringRecord> = reader.records().map(Result::unwrap).collect();
        let turns: Vec<&str> = records.iter().filter_map(|r| r.get(0)).collect();
        assert_eq!(turns, ["2", "3", "4", "5", "6", "7"]);
        assert_eq!(
            (records[0].get(19), records[0].get(20)),
            (Some(""), Some(""))
        );
        assert_eq!(records[1].get(19), Some("2"));
        assert_eq!(records[1].get(20), Some("2025-01-01T00:00:00+00:00"));
    }

    #[test]
    fn csv_without_comments_ends_with_the_consent() {
        let bytes = csv(&rows(), &models(), &Filters::default(), false);
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(bytes[3..].to_vec()).expect("utf-8");
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let headers = reader.headers().expect("headers").clone();
        assert_eq!(headers.len(), 21);
        assert_eq!(headers.get(18), Some("mismatch"));
        assert_eq!(headers.get(19), Some("consent_version"));
        assert_eq!(headers.get(20), Some("consent_at"));
    }
}
