use super::*;

// ---------------------------------------------------------------- (a) passage analysis

pub(super) async fn run_analysis(
    state: &AppState,
    job_id: i64,
    input: &JobInput,
    temperature: f32,
) -> AppResult<Done> {
    let db = &state.db;
    let paragraphs = &input.material.paragraphs;
    // The paragraphs this job asks for: all of them, or (這一段再分析一次, 換一個 for the whole
    // text) one; the analysis of the whole text comes with every answer.
    let (all, redo_note) = analysis_scope(state, input).await?;
    let asked: Vec<Paragraph> = paragraphs
        .iter()
        .filter(|p| all.contains(&p.no))
        .cloned()
        .collect();
    let prompt = prompt(db, KEY_ANALYSIS).await?;
    let passage = numbered_passage(paragraphs);
    let class_profile = input.profile.text.clone();
    let mut vars: HashMap<&str, String> = HashMap::from([
        ("school_track", track_label(&input.track).to_string()),
        ("class_profile", or_blank(&class_profile)),
        ("passage_numbered", passage.clone()),
    ]);
    let required = [("class_profile", "班級特性")];
    let system = prompts::render(&prompt.system_text, &vars);
    let user = format!(
        "{}{redo_note}",
        prompts::render_user_with(&prompt, &vars, &required)
    );
    // The material must stay deletable: the logged copy keeps only its length and a hash (and
    // so does what a redo says about the earlier suggestion, which is made from it).
    vars.insert("passage_numbered", prompts::redacted("課例教材", &passage));
    let logged_user = format!(
        "{}{}",
        prompts::render_user_with(&prompt, &vars, &required),
        prompts::redacted("由教材衍生的內容", &redo_note)
    );
    let snapshot = json!({
        "inputs": vars,
        "class_context": input.profile.snapshot(),
        "sop": {
            "version_no": input.version.version_no,
            "material_id": input.material.id,
            "material_version_no": input.material.version_no,
            "paragraph_ids": paragraphs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        },
        "prompt": { "key": KEY_ANALYSIS, "version_no": prompt.version_no,
                    "system": system, "user": logged_user },
        "schema": schemas::ANALYSIS_SCHEMA_NAME,
        "request": { "temperature": temperature, "max_tokens": analysis_max_tokens(paragraphs.len()) },
    });
    let meta = InteractionMeta {
        teacher_id: input.teacher_id,
        module: MODULE_ANALYSIS,
        unit_id: Some(input.lesson.unit_id),
        lesson_id: Some(input.lesson.id),
        scaffold_id: scaffold_id(db, SCAFFOLD_ANALYSIS).await?,
        prompt_version_id: Some(prompt.id),
        links: Default::default(),
    };
    let mut context = ContextList::default();
    context
        .add("教材", &input.material.label())
        .add(&input.profile.context_label(), &class_profile);
    let context = context.into_vec();
    let fake_paragraphs: Vec<Value> = paragraphs
        .iter()
        .map(|p| json!({ "no": p.no, "text": p.text }))
        .collect();
    let mut fake_context = json!({ "task": KEY_ANALYSIS, "paragraphs": fake_paragraphs });
    if !redo_note.is_empty() {
        fake_context["only_paragraphs"] = json!(all);
        fake_context["redo"] = json!(job_id);
    }
    let mut req = LlmRequest {
        system,
        user: user.clone(),
        schema_name: schemas::ANALYSIS_SCHEMA_NAME,
        schema: schemas::analysis_schema(),
        fake_context,
        attempt: 1,
        max_tokens: Some(analysis_max_tokens(paragraphs.len())),
        temperature: Some(temperature),
        images: Vec::new(),
    };

    // ---- first call: the whole passage
    let a1 = attempt(state, &meta, &snapshot, &req, None).await?;
    let mut first: Option<AnalysisEval> = None;
    let mut first_results: Vec<CheckResult> = Vec::new();
    match &a1.response {
        Ok(resp) => match serde_json::from_value::<RawAnalysis>(resp.json.clone()) {
            Ok(raw) => {
                let eval = evaluate_analysis(&raw, paragraphs, &all);
                let status = if eval.needs_repair() {
                    "blocked"
                } else {
                    "shown"
                };
                let mut results = vec![CheckResult::pass("schema")];
                results.extend(eval.results.clone());
                finish_output(db, &a1, resp, status, checks::report(&results)).await?;
                first_results = results;
                first = Some(eval);
            }
            Err(e) => {
                let results = [CheckResult::fail("schema", e.to_string())];
                finish_output(db, &a1, resp, "blocked", checks::report(&results)).await?;
            }
        },
        Err(e) => match finish_failure(db, a1.id, a1.latency_ms, e).await? {
            Failure::Timeout => {
                return Ok(not_shown::<AnalysisSuggestion>(
                    Outcome::Timeout {
                        interaction_id: a1.id,
                    },
                    context,
                ))
            }
            Failure::Error(kind) => {
                return Ok(not_shown::<AnalysisSuggestion>(
                    Outcome::Error {
                        interaction_id: a1.id,
                        kind,
                    },
                    context,
                ))
            }
            Failure::Retryable => {}
        },
    }

    // ---- repair call: only what is missing or wrong, with a changed request
    let mut second: Option<(Attempt, AnalysisEval, Vec<CheckResult>)> = None;
    let mut last_failure: Option<(i64, Failure)> = None;
    let targets: Vec<i32> = match &first {
        None => all.clone(),
        Some(e) if e.needs_repair() => {
            let mut t = e.missing.clone();
            t.extend(e.redo());
            t.sort_unstable();
            // Only the overall summary was unusable: one paragraph is enough to get it again.
            if t.is_empty() {
                t = all.iter().copied().take(1).collect();
            }
            t
        }
        Some(_) => Vec::new(),
    };
    if !targets.is_empty() {
        set_phase(db, job_id, PHASE_ANALYSIS_REPAIR).await?;
        let mut note = format!(
            "\n\n【重要：這是第二次請求】上一次的輸出沒有通過平台的檢查。這次 paragraphs 只需要輸出以下段落，每段一筆，不要輸出其他段落：{}。",
            nos(&targets)
        );
        if let Some(e) = &first {
            if !e.missing.is_empty() {
                note.push_str(&format!(
                    "\n- 上一次沒有輸出這些段落：{}。",
                    nos(&e.missing)
                ));
            }
            for (no, p) in &e.paragraphs {
                for bad in &p.bad_evidence {
                    note.push_str(&format!(
                        "\n- [P{no}] 的 evidence「{}」不是該段原文的連續片段。請改成從 [P{no}] 逐字複製的一段連續文字，不可用「...」省略或拼接。",
                        clip_chars(bad, 200)
                    ));
                }
                if !p.zh_ok {
                    note.push_str(&format!(
                        "\n- [P{no}] 的 function_zh、summary_zh 必須用繁體中文。"
                    ));
                }
            }
            if e.overall.is_none() {
                note.push_str("\n- main_idea_zh、structure_zh 必須用繁體中文。");
            }
        }
        note.push_str("\ntext_type、main_idea_zh、structure_zh、language_focus 仍然針對全文填寫。");
        req.user = format!("{user}{note}");
        req.attempt = 2;
        req.temperature = Some(temperature + REPAIR_TEMPERATURE_STEP);
        req.fake_context["only_paragraphs"] = json!(targets);
        let mut snap = snapshot.clone();
        snap["retry_of"] = json!(a1.id);
        snap["repair"] = json!({ "paragraphs": targets, "note": note });
        snap["request"]["temperature"] = json!(temperature + REPAIR_TEMPERATURE_STEP);
        let a2 = attempt(state, &meta, &snap, &req, Some(a1.id)).await?;
        match &a2.response {
            Ok(resp) => match serde_json::from_value::<RawAnalysis>(resp.json.clone()) {
                Ok(raw) => {
                    let eval = evaluate_analysis(&raw, paragraphs, &targets);
                    let mut results = vec![CheckResult::pass("schema")];
                    results.extend(eval.results.clone());
                    second = Some((a2, eval, results));
                }
                Err(e) => {
                    let results = [CheckResult::fail("schema", e.to_string())];
                    finish_output(db, &a2, resp, "blocked", checks::report(&results)).await?;
                }
            },
            Err(e) => {
                let failure = finish_failure(db, a2.id, a2.latency_ms, e).await?;
                last_failure = Some((a2.id, failure));
            }
        }
    }

    // ---- merge, drop what is still wrong, decide
    let merged = merge_analysis(first.as_ref(), second.as_ref().map(|s| &s.1), &asked);
    let usable = !merged.paragraphs.is_empty();
    let repairs = json!({
        "attempts": if targets.is_empty() { 1 } else { 2 },
        "repaired_paragraphs": targets,
        "missing_paragraph_ids": merged.missing_paragraph_ids,
        "dropped_evidence": merged.dropped_evidence,
    });
    let final_id = match &second {
        Some((a2, _, results)) => {
            if let Ok(resp) = &a2.response {
                let status = if usable { "shown" } else { "blocked" };
                finish_output(db, a2, resp, status, report_with(results, repairs)).await?;
            }
            a2.id
        }
        None => {
            if usable && !targets.is_empty() {
                // The repair call failed: what the first call got right is still shown.
                set_final(db, a1.id, "shown", report_with(&first_results, repairs)).await?;
            }
            a1.id
        }
    };
    if !usable {
        let outcome = match last_failure {
            Some((id, failure)) => Outcome::from_failure(id, failure),
            None => Outcome::Blocked {
                interaction_id: final_id,
            },
        };
        return Ok(not_shown::<AnalysisSuggestion>(outcome, context));
    }
    Ok((
        result_json(AiResult::shown(final_id, merged, Vec::new()).with_context(context)),
        Some(final_id),
    ))
}

/// The paragraph numbers an analysis job asks for, and what the request adds for a redo: the
/// paragraph alone (這一段再分析一次) or, for 換一個 on the analysis of the whole text, the
/// first paragraph (the answer's shape needs one) with that analysis set aside. Empty note: the
/// whole stage.
async fn analysis_scope(state: &AppState, input: &JobInput) -> AppResult<(Vec<i32>, String)> {
    let paragraphs = &input.material.paragraphs;
    let all: Vec<i32> = paragraphs.iter().map(|p| p.no).collect();
    match &input.scope {
        Scope::Paragraph {
            parent_job_id,
            paragraph_id,
        } => {
            let Some(p) = paragraphs.iter().find(|p| &p.id == paragraph_id) else {
                return Err(AppError::bad_request("找不到這一段。"));
            };
            // What the teacher set aside, when the request says which job it came from.
            let earlier = match parent_job_id {
                Some(id) => job(state, *id, input.teacher_id)
                    .await?
                    .and_then(|j| j.result)
                    .and_then(|r| {
                        r["output"]["paragraphs"]
                            .as_array()?
                            .iter()
                            .find(|x| x["paragraph_id"] == paragraph_id.as_str())
                            .cloned()
                    }),
                None => None,
            };
            Ok((vec![p.no], paragraph_redo_note(p.no, earlier.as_ref())))
        }
        Scope::Item(r) => Ok((
            all.iter().copied().take(1).collect(),
            overall_redo_note(&r.declined, all.first().copied().unwrap_or(1)),
        )),
        _ => Ok((all, String::new())),
    }
}

fn paragraph_redo_note(no: i32, earlier: Option<&Value>) -> String {
    let mut note = format!(
        "\n\n【這次只要重新分析 [P{no}]】paragraphs 只輸出 [P{no}] 一筆，不要輸出其他段落；text_type、main_idea_zh、structure_zh、language_focus 仍然針對全文填寫。"
    );
    if let Some(e) = earlier {
        let features: Vec<String> = e["features"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|f| f["feature"].as_str())
                    .map(|f| clip_chars(f, 80))
                    .collect()
            })
            .unwrap_or_default();
        note.push_str(&format!(
            "\n教師不要上一次對這一段的分析，請換一個角度看這一段（不同的寫作特色或不同的說法）：\n上一次的功能：{}\n上一次的摘要：{}\n上一次的寫作特色：{}",
            clip_chars(e["function"].as_str().unwrap_or_default(), 120),
            clip_chars(e["summary"].as_str().unwrap_or_default(), 200),
            labels_or(&features, NONE)
        ));
    }
    note
}

fn overall_redo_note(declined: &Value, first_no: i32) -> String {
    let focus: Vec<String> = declined["language_focus"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|f| f["item"].as_str())
                .map(|f| clip_chars(f, 60))
                .collect()
        })
        .unwrap_or_default();
    format!(
        "\n\n【這次只要重新分析全文】教師不要上一次對全文的分析，請換一個角度重寫 text_type、main_idea_zh、structure_zh 與 language_focus（挑不同的語言重點）。paragraphs 只需要輸出 [P{first_no}] 一筆。\n上一次的文體：{}\n上一次的主旨：{}\n上一次的結構：{}\n上一次的語言重點：{}",
        clip_chars(declined["text_type"].as_str().unwrap_or_default(), 40),
        clip_chars(declined["main_idea"].as_str().unwrap_or_default(), 200),
        clip_chars(declined["structure"].as_str().unwrap_or_default(), 200),
        labels_or(&focus, NONE)
    )
}
