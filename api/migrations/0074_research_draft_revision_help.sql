CREATE OR REPLACE VIEW research.timeline AS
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
 WHERE v.worksheet_id IS NOT NULL
UNION ALL
-- Events recorded before conversion become visible on each later conversion of the draft.
-- Match JSON identifiers as text so malformed historical payloads cannot break the view.
SELECT DISTINCT conversion.worksheet_id, 'operation', u.id, u.created_at,
       u.event, false, u.payload
  FROM usage_logs u
  JOIN draft_reviews draft ON draft.id::text = u.payload->>'review_id'
       AND draft.teacher_id = u.teacher_id
  JOIN draft_review_versions version ON version.review_id = draft.id
       AND version.version_no::text = u.payload->>'version_no'
  JOIN draft_review_conversions conversion ON conversion.review_id = version.review_id
       AND conversion.version_no >= version.version_no
 WHERE u.event = 'draft_review_revision_help' AND u.worksheet_id IS NULL
   AND conversion.worksheet_id IS NOT NULL;
