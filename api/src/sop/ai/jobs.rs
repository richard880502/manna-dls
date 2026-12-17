use super::*;

// ---------------------------------------------------------------- jobs

#[derive(Debug, Serialize)]
pub struct Job {
    pub id: i64,
    pub lesson_id: i64,
    pub kind: String,
    pub status: String,
    /// What a running job is doing, for the teacher; empty once it is done.
    pub phase: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub sop_version_no: Option<i32>,
    pub result: Option<Value>,
    /// `item_index` values the teacher already decided on.
    pub decided: Vec<i32>,
    /// `""` for a whole stage; otherwise the one suggestion this job redoes.
    pub slot: String,
    /// The job whose suggestion this one redoes.
    pub parent_job_id: Option<i64>,
    /// While the job waits in the AI queue: where it stands (docs/API.md「AI 工作佇列」).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<crate::progress::QueueInfo>,
}

#[derive(sqlx::FromRow)]
struct JobRow {
    id: i64,
    lesson_id: i64,
    kind: String,
    status: String,
    phase: String,
    created_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    sop_version_no: Option<i32>,
    interaction_id: Option<i64>,
    result: Option<Value>,
    slot: String,
    parent_job_id: Option<i64>,
}

const JOB_SELECT: &str = "SELECT j.id, j.lesson_id, j.kind, j.status, j.phase, j.created_at,
        j.finished_at, v.version_no AS sop_version_no, j.interaction_id, j.result,
        j.slot, j.parent_job_id
   FROM lesson_sop_jobs j LEFT JOIN lesson_sop_versions v ON v.id = j.sop_version_id";

async fn into_job(state: &AppState, row: JobRow) -> sqlx::Result<Job> {
    let db = &state.db;
    let queue = if row.status == "running" {
        crate::queue::info_for_ref(state, REF_SOP_JOB, row.id).await?
    } else {
        None
    };
    let decided = match row.interaction_id {
        Some(id) => {
            sqlx::query_scalar(
                "SELECT DISTINCT item_index FROM teacher_decisions
                  WHERE ai_interaction_id = $1 ORDER BY item_index",
            )
            .bind(id)
            .fetch_all(db)
            .await?
        }
        None => Vec::new(),
    };
    Ok(Job {
        id: row.id,
        lesson_id: row.lesson_id,
        kind: row.kind,
        // What a job was doing is over once it is done (rows finished before the phase was
        // cleared still carry their last one).
        phase: if row.status == "done" {
            String::new()
        } else {
            row.phase
        },
        status: row.status,
        started_at: row.created_at,
        finished_at: row.finished_at,
        sop_version_no: row.sop_version_no,
        result: row.result,
        decided,
        slot: row.slot,
        parent_job_id: row.parent_job_id,
        queue,
    })
}

pub(crate) fn result_json<T: Serialize>(result: AiResult<T>) -> Value {
    serde_json::to_value(result).unwrap_or_else(|_| json!({ "status": "error" }))
}

fn error_result(message: &str) -> Value {
    json!({
        "interaction_id": null, "status": "error", "message": message, "output": null,
        "sources": [], "context": []
    })
}

/// A job still `running` long after its calls must have timed out died with the server.
fn stale_after(state: &AppState) -> f64 {
    (state.ai.longest_timeout_secs() * 2 + 60) as f64
}

async fn expire_stale(state: &AppState, lesson_id: i64) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE lesson_sop_jobs s SET status = 'done', phase = '', finished_at = now(), result = $2
          WHERE s.lesson_id = $1 AND s.status = 'running'
            AND s.created_at < now() - make_interval(secs => $3)
            -- A job that waits in the AI queue (or runs from it) is not stale: the queue's
            -- leases tell whether its server is alive. (Only while the queue is on.)
            AND NOT ($4 AND EXISTS (SELECT 1 FROM ai_jobs j
                             WHERE j.ref_kind = '{REF_SOP_JOB}' AND j.ref_id = s.id
                               AND j.status IN ('queued', 'running')))"
    ))
    .bind(lesson_id)
    .bind(error_result(MSG_STALE))
    .bind(stale_after(state))
    .bind(state.config.ai_queue_enabled)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// A job of this teacher, or None.
pub async fn job(state: &AppState, id: i64, teacher_id: i64) -> sqlx::Result<Option<Job>> {
    let lesson_id: Option<i64> = sqlx::query_scalar(
        "SELECT lesson_id FROM lesson_sop_jobs WHERE id = $1 AND teacher_id = $2",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&state.db)
    .await?;
    let Some(lesson_id) = lesson_id else {
        return Ok(None);
    };
    expire_stale(state, lesson_id).await?;
    let row: JobRow = sqlx::query_as(&format!("{JOB_SELECT} WHERE j.id = $1"))
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok(Some(into_job(state, row).await?))
}

/// The most recent job of a kind for a lesson.
pub async fn latest_job(
    state: &AppState,
    lesson_id: i64,
    kind: JobKind,
) -> sqlx::Result<Option<Job>> {
    expire_stale(state, lesson_id).await?;
    let row: Option<JobRow> = sqlx::query_as(&format!(
        "{JOB_SELECT} WHERE j.lesson_id = $1 AND j.kind = $2 AND j.slot = '' ORDER BY j.id DESC LIMIT 1"
    ))
    .bind(lesson_id)
    .bind(kind.as_str())
    .fetch_optional(&state.db)
    .await?;
    match row {
        Some(row) => Ok(Some(into_job(state, row).await?)),
        None => Ok(None),
    }
}

/// The jobs that redo one suggestion (換一個, 這一段再建議一次) since the last whole run of
/// their stage, oldest first: the page puts each where it belongs.
pub async fn redo_jobs(state: &AppState, lesson_id: i64) -> sqlx::Result<Vec<Job>> {
    expire_stale(state, lesson_id).await?;
    let rows: Vec<JobRow> = sqlx::query_as(&format!(
        "{JOB_SELECT} WHERE j.lesson_id = $1 AND j.slot <> ''
            AND j.id > COALESCE((SELECT MAX(w.id) FROM lesson_sop_jobs w
                                  WHERE w.lesson_id = j.lesson_id AND w.kind = j.kind
                                    AND w.slot = ''), 0)
          ORDER BY j.id DESC LIMIT 100"
    ))
    .bind(lesson_id)
    .fetch_all(&state.db)
    .await?;
    let mut jobs = Vec::with_capacity(rows.len());
    for row in rows.into_iter().rev() {
        jobs.push(into_job(state, row).await?);
    }
    Ok(jobs)
}

/// What a job needs, loaded while the request is still there to answer with a 4xx.
pub struct JobInput {
    pub kind: JobKind,
    pub scope: Scope,
    pub teacher_id: i64,
    pub track: String,
    pub lesson: LessonRef,
    pub profile: ResolvedProfile,
    pub version: Version,
    pub material: MaterialText,
    /// The plan's 「今天要教什麼？」 line.
    pub today_objective: String,
}

/// Creates the job (or joins the one already running for this lesson and kind) and starts the
/// background work. Returns the job id.
pub async fn start(state: &AppState, input: JobInput) -> AppResult<i64> {
    let lesson_id = input.lesson.id;
    let kind = input.kind;
    expire_stale(state, lesson_id).await?;
    if !state.ai.enabled() {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO lesson_sop_jobs
               (lesson_id, teacher_id, kind, status, sop_version_id, material_id, result, finished_at,
                slot, parent_job_id, params)
             VALUES ($1, $2, $3, 'done', $4, $5, $6, now(), $7, $8, $9) RETURNING id",
        )
        .bind(lesson_id)
        .bind(input.teacher_id)
        .bind(kind.as_str())
        .bind(input.version.id)
        .bind(input.material.id)
        .bind(result_json(AiResult::<Value>::disabled()))
        .bind(input.scope.slot())
        .bind(input.scope.parent())
        .bind(input.scope.params())
        .fetch_one(&state.db)
        .await?;
        return Ok(id);
    }
    // How often this was asked before: a retry must not be the request the gateway cached.
    let earlier: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lesson_sop_jobs WHERE lesson_id = $1 AND kind = $2",
    )
    .bind(lesson_id)
    .bind(kind.as_str())
    .fetch_one(&state.db)
    .await?;
    let queued = state.config.ai_queue_enabled;
    let mut tx = state.db.begin().await?;
    let created: Option<i64> = sqlx::query_scalar(
        "INSERT INTO lesson_sop_jobs
           (lesson_id, teacher_id, kind, status, phase, sop_version_id, material_id,
            slot, parent_job_id, params)
         VALUES ($1, $2, $3, 'running', $4, $5, $6, $7, $8, $9)
         ON CONFLICT (lesson_id, kind, slot) WHERE status = 'running' DO NOTHING
         RETURNING id",
    )
    .bind(lesson_id)
    .bind(input.teacher_id)
    .bind(kind.as_str())
    .bind(if queued {
        PHASE_QUEUED
    } else {
        kind.first_phase(&input.scope)
    })
    .bind(input.version.id)
    .bind(input.material.id)
    .bind(input.scope.slot())
    .bind(input.scope.parent())
    .bind(input.scope.params())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(job_id) = created else {
        drop(tx);
        let running: i64 = sqlx::query_scalar(
            "SELECT id FROM lesson_sop_jobs
              WHERE lesson_id = $1 AND kind = $2 AND slot = $3 AND status = 'running'",
        )
        .bind(lesson_id)
        .bind(kind.as_str())
        .bind(input.scope.slot())
        .fetch_one(&state.db)
        .await?;
        return Ok(running);
    };
    if queued {
        // The job row and its queue entry are one commit.
        crate::queue::enqueue_tx(
            &mut tx,
            crate::queue::NewJob {
                kind: crate::queue::handlers::KIND_SOP_STEP,
                teacher_id: input.teacher_id,
                priority: 1,
                params: json!({
                    "sop_job_id": job_id, "class_id": input.profile.class.as_ref().map(|c| c.id),
                    "track": input.track,
                }),
                ai_settings: Some(state.ai.active().settings()),
                ref_kind: REF_SOP_JOB,
                ref_id: job_id,
            },
            state.config.ai_max_queued_per_teacher,
        )
        .await?;
    }
    tx.commit().await?;
    if queued {
        state.queue.wake();
        return Ok(job_id);
    }

    let state = state.clone();
    let temperature = BASE_TEMPERATURE + 0.1 * earlier.min(4) as f32;
    let pin = state.ai.active();
    tokio::spawn(async move {
        // The work runs in its own task so that a panic there still ends the job.
        let work = pin.scope({
            let state = state.clone();
            async move { execute(&state, job_id, &input, temperature).await }
        });
        let (result, interaction_id) = match crate::jobs::run("sop", job_id, work).await {
            Ok(done) => done,
            Err(_) => (error_result(pipeline::MSG_ERROR), None),
        };
        store_result(&state.db, job_id, result, interaction_id).await;
    });
    Ok(job_id)
}

/// The work of a job: the stage `input.kind` names.
async fn execute(
    state: &AppState,
    job_id: i64,
    input: &JobInput,
    temperature: f32,
) -> AppResult<Done> {
    match input.kind {
        JobKind::Analysis => run_analysis(state, job_id, input, temperature).await,
        JobKind::Objectives => {
            let swap = match &input.scope {
                Scope::Swap(s) => Some(s),
                _ => None,
            };
            let kind = match &input.scope {
                Scope::Kind(k) => Some(*k),
                _ => None,
            };
            run_objectives(state, job_id, input, temperature, swap, kind).await
        }
        JobKind::Goals => stages::run_goals(state, job_id, input, temperature).await,
        JobKind::Tasks => stages::run_tasks(state, job_id, input, temperature).await,
        JobKind::Warmup => stages::run_warmup(state, job_id, input, temperature).await,
        JobKind::ExitTicket => stages::run_exit(state, job_id, input, temperature).await,
    }
}

async fn store_result(db: &PgPool, job_id: i64, result: Value, interaction_id: Option<i64>) {
    let saved = sqlx::query(
        "UPDATE lesson_sop_jobs
            SET status = 'done', phase = '', finished_at = now(), result = $2,
                interaction_id = $3
          WHERE id = $1 AND status = 'running'",
    )
    .bind(job_id)
    .bind(result)
    .bind(interaction_id)
    .execute(db)
    .await;
    if let Err(e) = saved {
        tracing::error!(job_id, error = %e, "could not store the SOP job result");
    }
}

/// Closes a job that will not run (cancelled in the queue, lost with its server) as one that
/// ended with `message`: the page shows it with 「再試一次」.
pub async fn close_failed(db: &PgPool, job_id: i64, message: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE lesson_sop_jobs SET status = 'done', phase = '', finished_at = now(), result = $2
          WHERE id = $1 AND status = 'running'",
    )
    .bind(job_id)
    .bind(error_result(message))
    .execute(db)
    .await?;
    Ok(())
}

/// Runs the job the AI queue holds (the `sop_step` job) to its end: what [`start`] spawns,
/// rebuilt from the job row, its version and material (as they were when it was asked for)
/// and the lesson as it is now. `class_id` and `track` are the request's. A job that is no
/// longer running (cancelled, failed meanwhile) is left alone; one that fails stores an error
/// result, as the spawned task does.
pub async fn run_queued(
    state: &AppState,
    job_id: i64,
    teacher_id: i64,
    class_id: Option<i64>,
    track: &str,
) -> AppResult<()> {
    let db = &state.db;
    #[derive(sqlx::FromRow)]
    struct Row {
        lesson_id: i64,
        kind: String,
        slot: String,
        parent_job_id: Option<i64>,
        params: Option<Value>,
        sop_version_id: Option<i64>,
        material_id: Option<i64>,
    }
    let row: Option<Row> = sqlx::query_as(
        "SELECT lesson_id, kind, slot, parent_job_id, params, sop_version_id, material_id
           FROM lesson_sop_jobs WHERE id = $1 AND status = 'running'",
    )
    .bind(job_id)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else { return Ok(()) };
    let kind = [
        JobKind::Analysis,
        JobKind::Objectives,
        JobKind::Goals,
        JobKind::Tasks,
        JobKind::Warmup,
        JobKind::ExitTicket,
    ]
    .into_iter()
    .find(|k| k.as_str() == row.kind)
    .ok_or_else(|| AppError::Internal(anyhow::anyhow!("SOP job {job_id} has kind {}", row.kind)))?;
    let lesson = owned_lesson(db, row.lesson_id, teacher_id).await?;
    let profile = resolved_profile(db, teacher_id, class_id, &lesson.unit_class_profile).await?;
    let version_id = row
        .sop_version_id
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("SOP job {job_id} has no version")))?;
    let version = super::store::version_by_id(db, version_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這個版本。"))?;
    let material = super::store::material(db, row.material_id.or(version.material_id))
        .await?
        .ok_or_else(|| AppError::not_found("教材已經刪除。"))?;
    let params = row.params.unwrap_or(Value::Null);
    let scope = match (kind, row.parent_job_id, row.slot.as_str()) {
        (JobKind::Objectives, Some(parent_id), _) => {
            let index = params["index"]
                .as_i64()
                .and_then(|i| i32::try_from(i).ok())
                .ok_or_else(|| AppError::bad_request("找不到要換掉的那一項建議。"))?;
            Scope::Swap(swap_of(state, teacher_id, lesson.id, parent_id, index, &version).await?)
        }
        (JobKind::Goals | JobKind::Analysis, parent, slot) if slot.starts_with("p:") => {
            Scope::Paragraph {
                parent_job_id: parent,
                paragraph_id: params["paragraph_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            }
        }
        (
            JobKind::Analysis | JobKind::Tasks | JobKind::Warmup | JobKind::ExitTicket,
            Some(parent_id),
            _,
        ) => {
            let index = params["index"]
                .as_i64()
                .and_then(|i| i32::try_from(i).ok())
                .ok_or_else(|| AppError::bad_request("找不到要換掉的那一項建議。"))?;
            Scope::Item(item_of(state, teacher_id, lesson.id, kind, parent_id, index).await?)
        }
        (JobKind::Objectives, None, _) => Scope::Kind(
            if params["only_type"].as_str() == Some(ObjectiveType::Language.label()) {
                ObjectiveType::Language
            } else {
                ObjectiveType::Content
            },
        ),
        _ => Scope::Whole,
    };
    let today_objective: String = sqlx::query_scalar(
        "SELECT objective FROM lesson_versions WHERE lesson_id = $1
          ORDER BY version_no DESC LIMIT 1",
    )
    .bind(lesson.id)
    .fetch_optional(db)
    .await?
    .unwrap_or_default();
    // How often this was asked before: a retry must not be the request the gateway cached.
    let earlier: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lesson_sop_jobs WHERE lesson_id = $1 AND kind = $2 AND id < $3",
    )
    .bind(lesson.id)
    .bind(kind.as_str())
    .bind(job_id)
    .fetch_one(db)
    .await?;
    let temperature = BASE_TEMPERATURE + 0.1 * earlier.min(4) as f32;
    let input = JobInput {
        kind,
        scope,
        teacher_id,
        track: track.to_string(),
        lesson,
        profile,
        version,
        material,
        today_objective,
    };
    set_phase(db, job_id, kind.first_phase(&input.scope)).await?;
    let (result, interaction_id) = match state
        .ai
        .pinned(execute(state, job_id, &input, temperature))
        .await
    {
        Ok(done) => done,
        Err(e) => {
            tracing::error!(job_id, error = %e, "SOP job failed");
            (error_result(pipeline::MSG_ERROR), None)
        }
    };
    store_result(db, job_id, result, interaction_id).await;
    Ok(())
}

/// The suggestion of an objectives job that 換一個 replaces (read from the stored result, never
/// from the request), and the objectives the new one must not repeat.
pub async fn swap_of(
    state: &AppState,
    teacher_id: i64,
    lesson_id: i64,
    parent_id: i64,
    index: i32,
    version: &Version,
) -> AppResult<Swap> {
    let parent = job(state, parent_id, teacher_id)
        .await?
        .filter(|j| j.lesson_id == lesson_id && j.kind == "objectives" && j.status == "done")
        .ok_or_else(|| AppError::not_found("找不到這一批建議。"))?;
    let list = parent
        .result
        .as_ref()
        .and_then(|r| r["output"]["objectives"].as_array())
        .ok_or_else(|| AppError::bad_request("這一批沒有可以換的建議。"))?;
    let chosen = usize::try_from(index)
        .ok()
        .and_then(|i| list.get(i))
        .ok_or_else(|| AppError::bad_request("找不到要換掉的那一項建議。"))?;
    let kind = match chosen["type"].as_str() {
        Some("language") => ObjectiveType::Language,
        Some("content") => ObjectiveType::Content,
        _ => return Err(AppError::bad_request("這一項建議沒有目標類型。")),
    };
    let text_of = |o: &Value| o["text"].as_str().unwrap_or_default().trim().to_string();
    let mut avoid: Vec<String> = version
        .content
        .objectives
        .iter()
        .filter(|o| !o.text.trim().is_empty())
        .map(|o| o.text.trim().to_string())
        .collect();
    avoid.extend(
        list.iter()
            .enumerate()
            .filter(|(i, _)| *i != index as usize)
            .map(|(_, o)| text_of(o))
            .filter(|t| !t.is_empty()),
    );
    Ok(Swap {
        parent_job_id: parent_id,
        index,
        kind,
        declined: text_of(chosen),
        avoid,
    })
}

/// The suggestion of an earlier job of the same stage that 換一個 replaces (read from the stored
/// result, never from the request), and the job's other suggestions. Which list `index` counts
/// in is the stage's: the analysis of the whole text is 0 (its paragraphs are redone with
/// 這一段再分析一次), the blocks of step 5, the activities of step 6 and its word group
/// ([`stages::VOCABULARY_ITEM_INDEX`]), the items of step 7.
pub async fn item_of(
    state: &AppState,
    teacher_id: i64,
    lesson_id: i64,
    kind: JobKind,
    parent_id: i64,
    index: i32,
) -> AppResult<ItemRedo> {
    let parent = job(state, parent_id, teacher_id)
        .await?
        .filter(|j| j.lesson_id == lesson_id && j.kind == kind.as_str() && j.status == "done")
        .ok_or_else(|| AppError::not_found("找不到這一批建議。"))?;
    let output = parent
        .result
        .as_ref()
        .filter(|r| r["status"] == "shown")
        .map(|r| r["output"].clone())
        .ok_or_else(|| AppError::bad_request("這一批沒有可以換的建議。"))?;
    let missing = || AppError::bad_request("找不到要換掉的那一項建議。");
    let pick = |list: &Value| -> AppResult<(Value, Vec<Value>)> {
        let list = list.as_array().ok_or_else(missing)?;
        let i = usize::try_from(index).map_err(|_| missing())?;
        let chosen = list.get(i).cloned().ok_or_else(missing)?;
        let others = list
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, v)| v.clone())
            .collect();
        Ok((chosen, others))
    };
    let (declined, others) = match kind {
        JobKind::Analysis if index == 0 => {
            let mut overall = output.clone();
            if let Some(o) = overall.as_object_mut() {
                o.remove("paragraphs");
                o.remove("missing_paragraph_ids");
            }
            (overall, Vec::new())
        }
        JobKind::Tasks => pick(&output["blocks"])?,
        JobKind::Warmup if index == stages::VOCABULARY_ITEM_INDEX => {
            let words = output["vocabulary"].clone();
            if words.as_array().is_none_or(Vec::is_empty) {
                return Err(missing());
            }
            (words, Vec::new())
        }
        JobKind::Warmup => pick(&output["background"])?,
        JobKind::ExitTicket => pick(&output["items"])?,
        _ => return Err(missing()),
    };
    Ok(ItemRedo {
        parent_job_id: parent_id,
        index,
        declined,
        others,
    })
}

pub(crate) async fn set_phase(db: &PgPool, job_id: i64, phase: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE lesson_sop_jobs SET phase = $2 WHERE id = $1 AND status = 'running'")
        .bind(job_id)
        .bind(phase)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) type Done = (Value, Option<i64>);

pub(super) fn not_shown<T: Serialize>(outcome: Outcome<T>, context: Vec<AiContextItem>) -> Done {
    let id = outcome.interaction_id();
    (
        result_json(outcome.into_result(|_| Vec::new()).with_context(context)),
        Some(id),
    )
}

pub(super) fn nos(list: &[i32]) -> String {
    crate::text::paragraph_labels(list, "、")
}
