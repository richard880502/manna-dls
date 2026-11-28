-- Only explicitly provisioned reader accounts can read this schema. It exposes teacher
-- research codes and study data, never identity_map, invite codes, or sessions.
CREATE SCHEMA research;
REVOKE ALL ON SCHEMA research FROM PUBLIC;

CREATE INDEX worksheet_jobs_research_time_idx ON worksheet_jobs (teacher_id, started_at, finished_at)
    WHERE started_at IS NOT NULL AND finished_at IS NOT NULL;
CREATE INDEX worksheets_research_teacher_idx ON worksheets (teacher_id, created_at, id);

-- Exact text is available only through the protected views. Existing operational snapshots
-- keep their original redactions. Deleting referenced library material clears the raw copy.
CREATE TABLE research_model_payloads (
    interaction_id BIGINT PRIMARY KEY REFERENCES ai_interactions(id),
    material_ids BIGINT[] NOT NULL,
    prompt JSONB,
    response JSONB,
    purged_at TIMESTAMPTZ
);
CREATE INDEX research_model_materials_idx ON research_model_payloads USING GIN (material_ids);

CREATE FUNCTION manna_purge_research_material() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    UPDATE research_model_payloads
       SET prompt = NULL, response = NULL, purged_at = now()
     WHERE material_ids @> ARRAY[OLD.id] AND purged_at IS NULL;
    RETURN OLD;
END
$$;
CREATE TRIGGER materials_purge_research_payloads BEFORE DELETE ON materials
    FOR EACH ROW EXECUTE FUNCTION manna_purge_research_material();

CREATE FUNCTION manna_keep_research_payload() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF NEW.interaction_id = OLD.interaction_id AND NEW.material_ids = OLD.material_ids AND (
            (NEW.purged_at IS NULL AND OLD.purged_at IS NULL
                AND NEW.prompt IS NOT DISTINCT FROM OLD.prompt AND OLD.response IS NULL)
            OR (OLD.purged_at IS NULL AND NEW.purged_at IS NOT NULL
                AND NEW.prompt IS NULL AND NEW.response IS NULL)
        ) THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION 'research_model_payloads are research history'
        USING ERRCODE = 'restrict_violation';
END
$$;
CREATE TRIGGER research_model_payloads_keep_history BEFORE UPDATE OR DELETE ON research_model_payloads
    FOR EACH ROW EXECUTE FUNCTION manna_keep_research_payload();
CREATE TRIGGER research_model_payloads_no_truncate BEFORE TRUNCATE ON research_model_payloads
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();

CREATE TABLE research_access_logs (
    id BIGSERIAL PRIMARY KEY,
    actor_id BIGINT NOT NULL REFERENCES teachers(id),
    action TEXT NOT NULL,
    scope JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TABLE research_export_logs (
    id BIGSERIAL PRIMARY KEY,
    actor_id BIGINT NOT NULL REFERENCES teachers(id),
    worksheet_id BIGINT NOT NULL REFERENCES worksheets(id),
    format TEXT NOT NULL CHECK (format IN ('jsonl', 'csv', 'xlsx')),
    row_count INT NOT NULL,
    page_offset INT NOT NULL,
    sha256 TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE TRIGGER research_access_keep_history BEFORE UPDATE OR DELETE ON research_access_logs
    FOR EACH ROW EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER research_export_keep_history BEFORE UPDATE OR DELETE ON research_export_logs
    FOR EACH ROW EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER research_access_no_truncate BEFORE TRUNCATE ON research_access_logs
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER research_export_no_truncate BEFORE TRUNCATE ON research_export_logs
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER draft_versions_keep_history BEFORE UPDATE OR DELETE ON draft_review_versions
    FOR EACH ROW EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER draft_checks_keep_history BEFORE UPDATE OR DELETE ON draft_review_checks
    FOR EACH ROW EXECUTE FUNCTION manna_keep_history('status', 'items', 'error', 'interaction_ids', 'finished_at');
CREATE TRIGGER draft_decisions_keep_history BEFORE UPDATE OR DELETE ON draft_review_decisions
    FOR EACH ROW EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER draft_versions_no_truncate BEFORE TRUNCATE ON draft_review_versions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER draft_checks_no_truncate BEFORE TRUNCATE ON draft_review_checks
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER draft_decisions_no_truncate BEFORE TRUNCATE ON draft_review_decisions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();

CREATE VIEW research.teachers AS
SELECT t.id, t.research_id, t.school_track,
       (SELECT count(*) FROM worksheets w WHERE w.teacher_id = t.id) AS worksheet_count
  FROM teachers t
 WHERE t.role = 'teacher' OR EXISTS (SELECT 1 FROM worksheets w WHERE w.teacher_id = t.id);

CREATE VIEW research.model_links AS
SELECT a.id AS interaction_id, COALESCE(a.worksheet_id, t.worksheet_id, t.chat_worksheet_id) AS worksheet_id,
       false AS estimated
  FROM ai_interactions a LEFT JOIN prep_turns t ON t.id = a.prep_turn_id
 WHERE COALESCE(a.worksheet_id, t.worksheet_id, t.chat_worksheet_id) IS NOT NULL
UNION ALL
SELECT a.id, conversion.worksheet_id, false
  FROM ai_interactions a
  JOIN draft_review_checks chk ON chk.id::text = a.input_snapshot #>> '{prep,check_id}'
      AND chk.review_id::text = a.input_snapshot #>> '{prep,draft_review_id}'
  JOIN draft_reviews draft ON draft.id = chk.review_id AND draft.teacher_id = a.teacher_id
  JOIN draft_review_conversions conversion ON conversion.review_id = chk.review_id
      AND conversion.version_no >= chk.version_no
 WHERE a.module = 'siop_draft_check' AND a.worksheet_id IS NULL AND a.prep_turn_id IS NULL
   AND conversion.worksheet_id IS NOT NULL
UNION ALL
-- Only infer a historical link if exactly one of this teacher's worksheet jobs covered the call.
SELECT a.id, candidate.worksheet_id, true
  FROM ai_interactions a
 CROSS JOIN LATERAL (
    SELECT min(j.worksheet_id) AS worksheet_id FROM worksheet_jobs j
     WHERE j.teacher_id = a.teacher_id AND j.started_at <= a.created_at
       AND j.finished_at >= a.created_at
    HAVING count(DISTINCT j.worksheet_id) = 1
 ) candidate
 WHERE a.worksheet_id IS NULL AND a.prep_turn_id IS NULL
   AND a.module IN ('worksheet_tasks', 'worksheet_bloom_level', 'worksheet_tiered_level',
       'worksheet_warmup', 'worksheet_scaffolds', 'worksheet_exit_ticket',
       'worksheet_template_section', 'worksheet_bloom_check', 'worksheet_key_vocab');

CREATE VIEW research.worksheets AS
SELECT w.id, w.teacher_id, w.title, COALESCE(w.entry, 'unknown') AS entry,
       CASE WHEN w.entry = 'prep' THEN s.entry END AS prep_entry,
       w.template_id IS NOT NULL AS has_template,
       w.created_at, w.updated_at, w.deleted_at,
       (SELECT count(*) FROM worksheet_versions v WHERE v.worksheet_id = w.id) AS version_count,
       (SELECT count(*) FROM research.model_links l WHERE l.worksheet_id = w.id
           AND NOT l.estimated) AS model_count,
       (SELECT count(*) FROM research.model_links l WHERE l.worksheet_id = w.id
           AND l.estimated) AS estimated_model_count
  FROM worksheets w LEFT JOIN prep_sessions s ON s.id = w.prep_session_id;

-- Each event kind has its own stable ID. The summary query only needs the first six columns.
CREATE VIEW research.timeline AS
SELECT u.worksheet_id, 'operation'::text AS kind, u.id AS event_id, u.created_at,
       u.event AS label, false AS estimated, u.payload AS details
  FROM usage_logs u WHERE u.worksheet_id IS NOT NULL
UNION ALL
SELECT v.worksheet_id, 'version', v.id, v.created_at, v.cause, false,
       jsonb_build_object('version_no', v.version_no, 'source', v.source, 'content', v.content,
                          'pictures', v.pictures, 'cause', v.cause)
  FROM worksheet_versions v
UNION ALL
SELECT l.worksheet_id, 'model', a.id, a.created_at, a.module, l.estimated,
       jsonb_build_object('module', a.module, 'status', a.status,
           'provider', a.provider, 'model', a.model, 'model_version', a.model_version,
           'attempt', a.attempt, 'retry_of', a.retry_of, 'latency_ms', a.latency_ms, 'usage', a.usage,
           'prompt_version_id', a.prompt_version_id, 'prompt_version_no', p.version_no,
           'prompt', COALESCE(raw.prompt, a.input_snapshot->'prompt'), 'prompt_purged_at', raw.purged_at,
           'input_snapshot', a.input_snapshot,
           'output', COALESCE(raw.response, a.output), 'citations', a.citations, 'checks', a.check_results,
           'error', a.error_detail, 'prep_turn_id', a.prep_turn_id,
           'worksheet_job_id', a.worksheet_job_id, 'proposal_id', a.proposal_id)
  FROM research.model_links l JOIN ai_interactions a ON a.id = l.interaction_id
  LEFT JOIN prompt_versions p ON p.id = a.prompt_version_id
  LEFT JOIN research_model_payloads raw ON raw.interaction_id = a.id
UNION ALL
SELECT l.worksheet_id, 'decision', d.id, d.created_at, d.decision, l.estimated,
       jsonb_build_object('interaction_id', d.ai_interaction_id, 'item_index', d.item_index,
           'decision', d.decision, 'revised_content', d.revised_content, 'reason', d.reason,
           'reason_note', d.reason_note, 'thumbs', d.thumbs)
  FROM teacher_decisions d JOIN research.model_links l ON l.interaction_id = d.ai_interaction_id
UNION ALL
SELECT COALESCE(t.worksheet_id, t.chat_worksheet_id), 'request', t.id, t.created_at, t.kind, false,
       jsonb_build_object('turn_id', t.id, 'session_id', t.session_id, 'request', t.request,
                          'status', t.status, 'finished_at', t.finished_at)
  FROM prep_turns t WHERE COALESCE(t.worksheet_id, t.chat_worksheet_id) IS NOT NULL
UNION ALL
SELECT p.worksheet_id, 'block_request', p.id, p.created_at, p.status, false,
       to_jsonb(p) - 'teacher_id' - 'before' - 'after'
  FROM worksheet_block_proposals p
UNION ALL
SELECT COALESCE(c.worksheet_id, t.worksheet_id), 'siop', c.id, c.created_at, c.status, false,
       jsonb_build_object('run_no', c.run_no, 'worksheet_version_no', c.worksheet_version_no,
           'items', c.items, 'status', c.status, 'error', c.error, 'interaction_id', c.interaction_id)
  FROM siop_checks c JOIN prep_turns t ON t.id = c.turn_id
 WHERE COALESCE(c.worksheet_id, t.worksheet_id) IS NOT NULL
UNION ALL
SELECT v.worksheet_id, 'draft_version', d.version_no::bigint, d.created_at, 'draft_version', false,
       jsonb_build_object('review_id', d.review_id, 'version_no', d.version_no, 'blocks', d.blocks)
  FROM draft_review_conversions v JOIN draft_review_versions d ON d.review_id = v.review_id
       AND d.version_no <= v.version_no
 WHERE v.worksheet_id IS NOT NULL
UNION ALL
SELECT v.worksheet_id, 'draft_check', c.id, c.created_at, c.status, false,
       jsonb_build_object('review_id', c.review_id, 'version_no', c.version_no, 'items', c.items,
                          'status', c.status, 'interaction_ids', c.interaction_ids, 'error', c.error)
  FROM draft_review_conversions v JOIN draft_review_checks c ON c.review_id = v.review_id
       AND c.version_no <= v.version_no
 WHERE v.worksheet_id IS NOT NULL
UNION ALL
SELECT v.worksheet_id, 'draft_decision', d.id, d.created_at, d.choice, false,
       jsonb_build_object('check_id', d.check_id, 'item_id', d.item_id, 'choice', d.choice,
                          'reason', d.reason, 'version_no', c.version_no)
  FROM draft_review_conversions v JOIN draft_review_checks c ON c.review_id = v.review_id
       AND c.version_no <= v.version_no
  JOIN draft_review_decisions d ON d.check_id = c.id
 WHERE v.worksheet_id IS NOT NULL;

CREATE VIEW research.core_assists AS
SELECT c.id, u.teacher_id, u.id AS unit_id, u.title AS unit_title, c.core_version_id,
       c.core_focus_id, c.question_id, c.level, c.continued, c.created_at,
       c.ai_interaction_id, a.status, a.model, COALESCE(raw.prompt, a.input_snapshot->'prompt') AS prompt,
       COALESCE(raw.response, a.output) AS output, raw.purged_at AS prompt_purged_at
  FROM core_assist_logs c JOIN core_versions v ON v.id = c.core_version_id
  JOIN units u ON u.id = v.unit_id LEFT JOIN ai_interactions a ON a.id = c.ai_interaction_id
  LEFT JOIN research_model_payloads raw ON raw.interaction_id = a.id;

CREATE VIEW research.overview AS
SELECT (SELECT count(*) FROM research.teachers) AS teachers,
       (SELECT count(*) FROM worksheets) AS worksheets,
       (SELECT count(DISTINCT interaction_id) FROM research.model_links WHERE NOT estimated) AS model_calls,
       (SELECT count(DISTINCT interaction_id) FROM research.model_links WHERE estimated) AS estimated_calls,
       (SELECT count(DISTINCT event_id) FROM research.timeline
         WHERE kind = 'decision' AND NOT estimated AND label IN ('adopt', 'revise')) AS adopted,
       (SELECT count(DISTINCT event_id) FROM research.timeline
         WHERE kind = 'decision' AND NOT estimated AND label IN ('adopt', 'revise', 'reject')) AS reviewed,
       (SELECT COALESCE(jsonb_object_agg(entry, amount), '{}') FROM (
         SELECT COALESCE(prep_entry, entry) AS entry, count(*) AS amount
           FROM research.worksheets GROUP BY COALESCE(prep_entry, entry)
       ) e) AS entries;
