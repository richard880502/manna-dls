-- Manna DLS (#131): the 製作歷程 of a worksheet. Every model call and every logged step says
-- which worksheet it belongs to, every worksheet says where it was started, and the raw history
-- can no longer be changed or deleted.
--
-- 1. ai_interactions: the worksheet the call made or changed (or answered about), the 備課 turn
--    it answered, the generation step (worksheet_jobs row) it was part of and the 改這一區
--    proposal it wrote. Rows written before this migration get the ids their input snapshot or
--    a feature row recorded at the time; calls with no recorded link stay NULL (a research view
--    may estimate them from the teacher and the time, and must say so).
-- 2. usage_logs.worksheet_id: copied from `payload.worksheet_id` (the API sets it on insert).
-- 3. worksheets.entry: where the worksheet was started; prep_sessions.entry: which page started
--    the 備課對話 (home quick box or 建立學習單), until now kept only in the usage log.
-- 4. Append-only history: ai_interactions, usage_logs, worksheet_versions, teacher_decisions,
--    core_assist_logs and siop_checks rows cannot be deleted (nor the tables truncated), and only
--    the columns the API fills in after the insert can change. A deliberate correction (a migration, or a data request)
--    runs in a transaction after `SET LOCAL manna.history_rewrite = 'on'`.

-- ------------------------------------------------------------------ 1. model calls → worksheet

ALTER TABLE ai_interactions
    ADD COLUMN worksheet_id     BIGINT REFERENCES worksheets (id),
    ADD COLUMN prep_turn_id     BIGINT REFERENCES prep_turns (id),
    ADD COLUMN worksheet_job_id BIGINT REFERENCES worksheet_jobs (id),
    ADD COLUMN proposal_id      BIGINT REFERENCES worksheet_block_proposals (id);

-- A JSON number at `path` of the snapshot as an id (anything else: NULL).
CREATE FUNCTION pg_temp.snapshot_id(snapshot JSONB, path TEXT[]) RETURNS BIGINT
    LANGUAGE sql IMMUTABLE AS $$
    SELECT CASE WHEN jsonb_typeof(snapshot #> path) = 'number'
                THEN (snapshot #>> path)::NUMERIC::BIGINT END
$$;

-- What the snapshot recorded: `worksheet.id` (generation steps, word banks, vocabulary actions),
-- `prep.worksheet_id` (改這一區, 備課 turns and chat), `prep.worksheet.id` (SIOP self-check),
-- `worksheet_id` (pictures) and `source.worksheet_id` (teacher-memory extraction).
UPDATE ai_interactions a
   SET worksheet_id = w.id
  FROM worksheets w
 WHERE w.id = COALESCE(pg_temp.snapshot_id(a.input_snapshot, '{worksheet,id}'),
                       pg_temp.snapshot_id(a.input_snapshot, '{prep,worksheet_id}'),
                       pg_temp.snapshot_id(a.input_snapshot, '{prep,worksheet,id}'),
                       pg_temp.snapshot_id(a.input_snapshot, '{worksheet_id}'),
                       pg_temp.snapshot_id(a.input_snapshot, '{source,worksheet_id}'));

UPDATE ai_interactions a
   SET prep_turn_id = t.id
  FROM prep_turns t
 WHERE t.id = COALESCE(pg_temp.snapshot_id(a.input_snapshot, '{prep,turn_id}'),
                       pg_temp.snapshot_id(a.input_snapshot, '{source,turn_id}'));

UPDATE ai_interactions a
   SET proposal_id = p.id
  FROM worksheet_block_proposals p
 WHERE p.id = pg_temp.snapshot_id(a.input_snapshot, '{prep,proposal_id}');

-- Feature rows that point at the call they showed.
UPDATE ai_interactions a
   SET worksheet_job_id = j.id, worksheet_id = COALESCE(a.worksheet_id, j.worksheet_id)
  FROM worksheet_jobs j
 WHERE j.interaction_id = a.id;
UPDATE ai_interactions a
   SET proposal_id = COALESCE(a.proposal_id, p.id),
       worksheet_id = COALESCE(a.worksheet_id, p.worksheet_id)
  FROM worksheet_block_proposals p
 WHERE p.interaction_id = a.id;
UPDATE ai_interactions a
   SET prep_turn_id = COALESCE(a.prep_turn_id, t.id),
       worksheet_id = COALESCE(a.worksheet_id, t.worksheet_id)
  FROM prep_turns t
 WHERE t.interaction_id = a.id;
UPDATE ai_interactions a
   SET prep_turn_id = COALESCE(a.prep_turn_id, c.turn_id),
       worksheet_id = COALESCE(a.worksheet_id, c.worksheet_id)
  FROM siop_checks c
 WHERE c.interaction_id = a.id;
UPDATE ai_interactions a
   SET worksheet_id = i.worksheet_id
  FROM worksheet_images i
 WHERE i.interaction_id = a.id AND a.worksheet_id IS NULL;
UPDATE ai_interactions a
   SET worksheet_id = h.worksheet_id
  FROM worksheet_block_history h
 WHERE h.interaction_id = a.id AND a.worksheet_id IS NULL;

CREATE INDEX ai_interactions_worksheet_idx ON ai_interactions (worksheet_id, created_at)
    WHERE worksheet_id IS NOT NULL;
CREATE INDEX ai_interactions_prep_turn_idx ON ai_interactions (prep_turn_id)
    WHERE prep_turn_id IS NOT NULL;

-- ------------------------------------------------------------------ 2. usage events → worksheet

ALTER TABLE usage_logs ADD COLUMN worksheet_id BIGINT REFERENCES worksheets (id);
UPDATE usage_logs u
   SET worksheet_id = w.id
  FROM worksheets w
 WHERE w.id = pg_temp.snapshot_id(u.payload, '{worksheet_id}');
CREATE INDEX usage_logs_worksheet_idx ON usage_logs (worksheet_id, created_at)
    WHERE worksheet_id IS NOT NULL;

-- ------------------------------------------------------------------ 3. where a worksheet started

-- prep: made in a 備課對話 (prep_sessions.entry says which page started it); lesson: made from a
-- 課例 (its SOP); direct: made on its own; draft_review: converted from 初稿檢核;
-- community_remix: copied from 社群.
ALTER TABLE worksheets ADD COLUMN entry TEXT
    CHECK (entry IN ('prep', 'lesson', 'direct', 'draft_review', 'community_remix'));
-- Old worksheets: the worksheet_created event says what the worksheet was made with (a lesson
-- linked later does not count); without one, the columns set at creation.
UPDATE worksheets w
   SET entry = CASE
           WHEN w.remixed_from IS NOT NULL THEN 'community_remix'
           WHEN EXISTS (SELECT 1 FROM draft_review_conversions c WHERE c.worksheet_id = w.id)
               THEN 'draft_review'
           WHEN w.prep_session_id IS NOT NULL THEN 'prep'
           ELSE COALESCE(
               (SELECT CASE WHEN jsonb_typeof(u.payload -> 'lesson_id') = 'number' THEN 'lesson'
                            ELSE 'direct' END
                  FROM usage_logs u
                 WHERE u.event = 'worksheet_created' AND u.worksheet_id = w.id
                 ORDER BY u.id LIMIT 1),
               CASE WHEN w.source_sop_version_id IS NOT NULL OR w.lesson_id IS NOT NULL
                    THEN 'lesson' ELSE 'direct' END)
       END;

ALTER TABLE prep_sessions ADD COLUMN entry TEXT CHECK (entry IN ('home', 'create'));
UPDATE prep_sessions s
   SET entry = u.payload ->> 'entry'
  FROM usage_logs u
 WHERE u.event = 'prep_session_created'
   AND pg_temp.snapshot_id(u.payload, '{session_id}') = s.id
   AND u.payload ->> 'entry' IN ('home', 'create');

DROP FUNCTION pg_temp.snapshot_id(JSONB, TEXT[]);

-- ------------------------------------------------------------------ 4. append-only history

-- Rejects a DELETE, and an UPDATE that changes a column not named in the trigger's arguments.
CREATE FUNCTION manna_keep_history() RETURNS TRIGGER
    LANGUAGE plpgsql AS $$
DECLARE
    fillable TEXT[] := COALESCE(TG_ARGV, '{}');
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF current_setting('manna.history_rewrite', TRUE) = 'on' THEN
            RETURN OLD;
        END IF;
        RAISE EXCEPTION '% rows are research history and are never deleted', TG_TABLE_NAME
            USING ERRCODE = 'restrict_violation';
    END IF;
    IF current_setting('manna.history_rewrite', TRUE) = 'on' THEN
        RETURN NEW;
    END IF;
    IF (to_jsonb(NEW) - fillable) IS DISTINCT FROM (to_jsonb(OLD) - fillable) THEN
        RAISE EXCEPTION '% rows are research history: only % can change', TG_TABLE_NAME, fillable
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;

-- The status and output of a call are written when it ends (the output is also scrubbed when
-- a material it quoted is deleted).
CREATE TRIGGER ai_interactions_keep_history
    BEFORE UPDATE OR DELETE ON ai_interactions FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history('status', 'output', 'citations', 'check_results',
                                        'model_version', 'error_detail', 'latency_ms', 'usage');
CREATE TRIGGER usage_logs_keep_history
    BEFORE UPDATE OR DELETE ON usage_logs FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history();
-- A version's pictures are settled after the version is written.
CREATE TRIGGER worksheet_versions_keep_history
    BEFORE UPDATE OR DELETE ON worksheet_versions FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history('pictures');
CREATE TRIGGER teacher_decisions_keep_history
    BEFORE UPDATE OR DELETE ON teacher_decisions FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history();
-- Whether the teacher went on after the hint is known only later.
CREATE TRIGGER core_assist_logs_keep_history
    BEFORE UPDATE OR DELETE ON core_assist_logs FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history('continued');
-- A check runs after its row is written.
CREATE TRIGGER siop_checks_keep_history
    BEFORE UPDATE OR DELETE ON siop_checks FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history('status', 'items', 'error', 'interaction_id',
                                        'finished_at', 'worksheet_id', 'worksheet_version_no');

CREATE FUNCTION manna_keep_history_whole() RETURNS TRIGGER
    LANGUAGE plpgsql AS $$
BEGIN
    IF current_setting('manna.history_rewrite', TRUE) = 'on' THEN
        RETURN NULL;
    END IF;
    RAISE EXCEPTION '% rows are research history and are never deleted', TG_TABLE_NAME
        USING ERRCODE = 'restrict_violation';
END
$$;
CREATE TRIGGER ai_interactions_no_truncate BEFORE TRUNCATE ON ai_interactions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER usage_logs_no_truncate BEFORE TRUNCATE ON usage_logs
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER worksheet_versions_no_truncate BEFORE TRUNCATE ON worksheet_versions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER teacher_decisions_no_truncate BEFORE TRUNCATE ON teacher_decisions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER core_assist_logs_no_truncate BEFORE TRUNCATE ON core_assist_logs
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER siop_checks_no_truncate BEFORE TRUNCATE ON siop_checks
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
