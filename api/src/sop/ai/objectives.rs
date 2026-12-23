use super::*;

// ---------------------------------------------------------------- (b) objectives

pub(crate) fn analysis_summary(version: &Version, paragraphs: &[Paragraph]) -> String {
    let a = &version.content.analysis;
    let mut lines = Vec::new();
    if !a.text_type.trim().is_empty() {
        lines.push(format!("文體：{}", a.text_type.trim()));
    }
    if !a.main_idea.trim().is_empty() {
        lines.push(format!("主旨：{}", a.main_idea.trim()));
    }
    if !a.structure.trim().is_empty() {
        lines.push(format!("結構：{}", a.structure.trim()));
    }
    for p in paragraphs {
        let Some(pa) = a.paragraphs.iter().find(|x| x.paragraph_id == p.id) else {
            continue;
        };
        let features = pa
            .features
            .iter()
            .filter(|f| !f.feature.trim().is_empty())
            .map(|f| f.feature.trim())
            .collect::<Vec<_>>()
            .join("、");
        let mut line = format!("[P{}]", p.no);
        for (label, text) in [
            ("功能", pa.function.trim()),
            ("摘要", pa.summary.trim()),
            ("寫作特色", features.as_str()),
        ] {
            if !text.is_empty() {
                line.push_str(&format!(" {label}：{text}；"));
            }
        }
        if line.len() > format!("[P{}]", p.no).len() {
            lines.push(line);
        }
    }
    for f in &a.language_focus {
        if !f.item.trim().is_empty() {
            lines.push(format!("語言重點（{}）：{}", f.kind.trim(), f.item.trim()));
        }
    }
    lines.join("\n")
}

fn teacher_objectives(version: &Version, today: &str) -> String {
    let mut lines: Vec<String> = version
        .content
        .objectives
        .iter()
        .filter(|o| !o.text.trim().is_empty())
        .map(|o| format!("・{}：{}", o.kind.label(), o.text.trim()))
        .collect();
    if !today.trim().is_empty() {
        lines.push(format!("・教師寫的「今天要教什麼」：{}", today.trim()));
    }
    lines.join("\n")
}

fn objective_sources(out: &ObjectivesSuggestion) -> Vec<Source> {
    let mut seen = std::collections::HashSet::new();
    out.objectives
        .iter()
        .flat_map(|o| o.links.iter())
        .filter(|l| seen.insert(l.item_code.clone()))
        .map(|l| Source {
            item_code: l.item_code.clone(),
            title: l.title.clone(),
            category: l.category.clone(),
            source_doc: l.source_doc.clone(),
            source_page: l.source_page.clone(),
        })
        .collect()
}

pub(super) async fn run_objectives(
    state: &AppState,
    job_id: i64,
    input: &JobInput,
    temperature: f32,
    swap: Option<&Swap>,
    kind: Option<ObjectiveType>,
) -> AppResult<Done> {
    let db = &state.db;
    let only: Option<ObjectiveType> = swap.map(|s| s.kind).or(kind);
    let decided_content: Vec<String> = input
        .version
        .content
        .objectives
        .iter()
        .filter(|o| o.kind == ObjectiveType::Content)
        .map(|o| {
            let both = [o.text.trim(), o.student_facing_en.trim()]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>();
            both.join("｜")
        })
        .filter(|t| !t.is_empty())
        .collect();
    // 換一個 keeps one; a whole run for one kind keeps the first few.
    let keep_max = if swap.is_some() { 1 } else { KIND_MAX };
    let swap_note = match (swap, kind) {
        (Some(s), _) => stages::swap_note(s),
        (None, Some(k)) => stages::kind_note(k, &decided_content),
        (None, None) => String::new(),
    };
    let paragraphs = &input.material.paragraphs;
    let prompt = prompt(db, KEY_OBJECTIVES).await?;
    let passage = numbered_passage(paragraphs);
    let class_profile = input.profile.text.clone();
    let analysis = analysis_summary(&input.version, paragraphs);
    let own = teacher_objectives(&input.version, &input.today_objective);
    let query = [
        input.lesson.title.as_str(),
        input.material.title.as_str(),
        own.as_str(),
        analysis.as_str(),
        clip_chars(&input.material.text, 4000).as_str(),
    ]
    .join("\n");
    let (items, trace) = curriculum::items_for_track_hybrid(
        db,
        &state.embedder,
        &input.track,
        &query,
        CURRICULUM_LIMIT,
    )
    .await?;
    // The query contains material text, which must stay deletable: the log keeps the teacher's
    // own lines and, for the material, its length and a hash.
    let logged_query = clip_chars(
        &[
            input.lesson.title.as_str(),
            own.as_str(),
            analysis.as_str(),
            prompts::redacted(
                "課例教材",
                &format!(
                    "{}\n{}",
                    input.material.title,
                    clip_chars(&input.material.text, 4000)
                ),
            )
            .as_str(),
        ]
        .join("\n"),
        2000,
    );
    let allowed: HashMap<String, CurriculumItem> = items
        .iter()
        .cloned()
        .map(|i| (i.item_code.clone(), i))
        .collect();
    let codes: Vec<String> = items.iter().map(|i| i.item_code.clone()).collect();

    let mut vars: HashMap<&str, String> = HashMap::from([
        ("school_track", track_label(&input.track).to_string()),
        (
            "class_profile",
            crate::class_start::for_goals(&class_profile),
        ),
        (
            "teacher_objectives",
            if own.is_empty() {
                "（教師還沒有寫目標）".to_string()
            } else {
                own.clone()
            },
        ),
        ("passage_numbered", passage.clone()),
        (
            "analysis_summary",
            if analysis.is_empty() {
                "（教師還沒有做教材分析）".to_string()
            } else {
                analysis.clone()
            },
        ),
        (
            "curriculum_items",
            if items.is_empty() {
                "（知識庫目前沒有適用的課綱條目；所有目標請填 unlinked）".to_string()
            } else {
                curriculum::prompt_lines(&items, 600, "")
            },
        ),
    ]);
    let required = [
        ("class_profile", "班級特性"),
        ("curriculum_items", "可連結的 108 課綱條目（只能從這裡選）"),
    ];
    let system = prompts::render(&prompt.system_text, &vars);
    let user = format!(
        "{}{swap_note}",
        prompts::render_user_with(&prompt, &vars, &required)
    );
    vars.insert("passage_numbered", prompts::redacted("課例教材", &passage));
    // The list is identified by its codes in `retrieval`; no need to log every text again.
    vars.insert(
        "curriculum_items",
        format!("（{} 條，代碼見 retrieval.items）", items.len()),
    );
    let logged_user = format!(
        "{}{swap_note}",
        prompts::render_user_with(&prompt, &vars, &required)
    );
    let snapshot = json!({
        "inputs": vars,
        "class_context": input.profile.snapshot(),
        "sop": {
            "version_no": input.version.version_no,
            "material_id": input.material.id,
            "material_version_no": input.material.version_no,
        },
        "retrieval": {
            "query": logged_query,
            "limit": CURRICULUM_LIMIT,
            "method": trace.method,
            "fallback_reason": trace.fallback_reason,
            "items": items.iter().map(|i| json!({
                "item_code": i.item_code, "version": i.version
            })).collect::<Vec<_>>(),
        },
        "prompt": { "key": KEY_OBJECTIVES, "version_no": prompt.version_no,
                    "system": system, "user": logged_user },
        "schema": schemas::OBJECTIVES_SCHEMA_NAME,
        "request": { "temperature": temperature, "max_tokens": OBJECTIVES_MAX_TOKENS },
    });
    let meta = InteractionMeta {
        teacher_id: input.teacher_id,
        module: MODULE_OBJECTIVES,
        unit_id: Some(input.lesson.unit_id),
        lesson_id: Some(input.lesson.id),
        scaffold_id: scaffold_id(db, SCAFFOLD_OBJECTIVES).await?,
        prompt_version_id: Some(prompt.id),
        links: Default::default(),
    };
    let mut context = ContextList::default();
    context
        .add("教材", &input.material.label())
        .add(&input.profile.context_label(), &class_profile)
        .add("你已經寫的目標", &own)
        .add("你的教材分析", &analysis)
        .add(
            "可連結的課綱條目",
            &if items.is_empty() {
                "知識庫目前沒有適用的條目".to_string()
            } else {
                format!("{} 條（條文由知識庫帶出）", items.len())
            },
        );
    let context = context.into_vec();
    let mut req = LlmRequest {
        system,
        user: user.clone(),
        schema_name: schemas::OBJECTIVES_SCHEMA_NAME,
        schema: schemas::objectives_schema(),
        fake_context: json!({
            "task": KEY_OBJECTIVES,
            "only_type": only.map(ObjectiveType::label),
            "swap_index": swap.map(|s| s.index),
            "content_objectives": decided_content,
            "paragraphs": paragraphs.len(),
            "items": items.iter().map(|i| json!({
                "item_code": i.item_code, "title": i.title
            })).collect::<Vec<_>>(),
        }),
        attempt: 1,
        max_tokens: Some(OBJECTIVES_MAX_TOKENS),
        temperature: Some(temperature),
        images: Vec::new(),
    };

    let a1 = attempt(state, &meta, &snapshot, &req, None).await?;
    crate::retrieval::log(db, Some(a1.id), &logged_query, &input.track, &codes, &trace).await?;

    let cited = |e: &ObjectivesEval| -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        e.kept
            .iter()
            .flat_map(|o| o.links.iter())
            .filter(|l| seen.insert(l.item_code.clone()))
            .map(|l| l.item_code.clone())
            .collect()
    };

    let mut first: Option<(ObjectivesEval, Vec<CheckResult>)> = None;
    match &a1.response {
        Ok(resp) => match serde_json::from_value::<RawObjectives>(resp.json.clone()) {
            Ok(raw) => {
                let eval = evaluate_objectives(&raw, &allowed, paragraphs);
                let status = if eval.needs_repair_for(only) {
                    "blocked"
                } else {
                    "shown"
                };
                let mut results = vec![CheckResult::pass("schema")];
                results.extend(eval.results_for(only));
                finish_output_cited(
                    db,
                    &a1,
                    resp,
                    status,
                    checks::report(&results),
                    cited(&eval),
                )
                .await?;
                first = Some((eval, results));
            }
            Err(e) => {
                let results = [CheckResult::fail("schema", e.to_string())];
                finish_output(db, &a1, resp, "blocked", checks::report(&results)).await?;
            }
        },
        Err(e) => match finish_failure(db, a1.id, a1.latency_ms, e).await? {
            Failure::Timeout => {
                return Ok(not_shown::<ObjectivesSuggestion>(
                    Outcome::Timeout {
                        interaction_id: a1.id,
                    },
                    context,
                ))
            }
            Failure::Error(kind) => {
                return Ok(not_shown::<ObjectivesSuggestion>(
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

    let repair = first.as_ref().is_none_or(|(e, _)| e.needs_repair_for(only));
    let mut second: Option<(Attempt, ObjectivesEval, Vec<CheckResult>)> = None;
    let mut last_failure: Option<(i64, Failure)> = None;
    if repair {
        set_phase(db, job_id, PHASE_OBJECTIVES_REPAIR).await?;
        let mut note = String::from(
            "\n\n【重要：這是第二次請求】上一次的輸出沒有通過平台的檢查，請重新產生完整的 objectives。",
        );
        if let Some((e, _)) = &first {
            if !e.invalid_codes.is_empty() {
                note.push_str(&format!(
                    "\n- 這些代碼不在「可連結的 108 課綱條目」清單裡，不可以使用：{}。只能逐字複製清單中的代碼；沒有合適的條目就填 unlinked、curriculum_links 給空陣列。",
                    e.invalid_codes.join("、")
                ));
            }
            for d in &e.dropped {
                note.push_str(&format!("\n- 這個目標不符合規則：{d}。"));
            }
            if let Some(t) = only {
                if !e.usable_for(only) {
                    note.push_str(&format!("\n- objectives 必須有 1 項可用的{}。", t.label()));
                }
            } else if !e.has_both_types() {
                note.push_str("\n- 內容目標與語言目標都必須至少各有 1 項。");
            }
        }
        req.user = format!("{user}{note}");
        req.attempt = 2;
        req.temperature = Some(temperature + REPAIR_TEMPERATURE_STEP);
        let mut snap = snapshot.clone();
        snap["retry_of"] = json!(a1.id);
        snap["repair"] = json!({ "note": note });
        snap["request"]["temperature"] = json!(temperature + REPAIR_TEMPERATURE_STEP);
        let a2 = attempt(state, &meta, &snap, &req, Some(a1.id)).await?;
        match &a2.response {
            Ok(resp) => match serde_json::from_value::<RawObjectives>(resp.json.clone()) {
                Ok(raw) => {
                    let eval = evaluate_objectives(&raw, &allowed, paragraphs);
                    let mut results = vec![CheckResult::pass("schema")];
                    results.extend(eval.results_for(only));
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

    // The repair call's output is used when it has both objective types; otherwise what the
    // first call got right. Either way invented codes and rule-breaking objectives are gone.
    let repairs = |e: &ObjectivesEval| {
        json!({
            "attempts": if repair { 2 } else { 1 },
            "dropped_codes": e.invalid_codes,
            "dropped_objectives": e.dropped,
        })
    };
    let second_usable = second.as_ref().is_some_and(|(_, e, _)| e.usable_for(only));
    if let Some((a2, eval, results)) = second {
        if let Ok(resp) = &a2.response {
            let status = if second_usable { "shown" } else { "blocked" };
            finish_output_cited(
                db,
                &a2,
                resp,
                status,
                report_with(&results, repairs(&eval)),
                cited(&eval),
            )
            .await?;
        }
        if second_usable {
            let out = eval.restrict(only, keep_max).into_suggestion(items.len());
            let sources = objective_sources(&out);
            return Ok((
                result_json(AiResult::shown(a2.id, out, sources).with_context(context)),
                Some(a2.id),
            ));
        }
        if last_failure.is_none() {
            last_failure = Some((a2.id, Failure::Retryable));
        }
    }
    if let Some((eval, results)) = first {
        if eval.usable_for(only) {
            if repair {
                set_final(db, a1.id, "shown", report_with(&results, repairs(&eval))).await?;
            }
            let out = eval.restrict(only, keep_max).into_suggestion(items.len());
            let sources = objective_sources(&out);
            return Ok((
                result_json(AiResult::shown(a1.id, out, sources).with_context(context)),
                Some(a1.id),
            ));
        }
    }
    let outcome = match last_failure {
        Some((id, failure)) => Outcome::from_failure(id, failure),
        None => Outcome::Blocked {
            interaction_id: a1.id,
        },
    };
    Ok(not_shown::<ObjectivesSuggestion>(outcome, context))
}
