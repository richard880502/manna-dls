-- Research consent and the terms of service (issue #710).
--
-- 1. 研究說明: what the PI publishes for teachers to read before they decide. Every publication is
--    a new version and none is ever changed, so a decision always points at the words she read.
-- 2. 研究同意: one row per decision, never updated. The newest row of a teacher is what counts;
--    no row means she has not been asked or has not answered.
-- 3. The version of the 服務條款 an account was registered with.
-- 4. The research views say whether a teacher's data may be exported. Until the first 研究說明 is
--    published nobody can have been asked, so exports stay as they were.
--
-- `teachers.consent_scope` (0001) was never used and stays unused: the state is read from here.

CREATE TABLE research_statements (
    id           BIGSERIAL PRIMARY KEY,
    version_no   INTEGER NOT NULL UNIQUE CHECK (version_no >= 1),
    body         TEXT NOT NULL CHECK (char_length(btrim(body)) BETWEEN 1 AND 10000),
    published_by BIGINT NOT NULL REFERENCES teachers (id),
    published_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE research_consents (
    id           BIGSERIAL PRIMARY KEY,
    teacher_id   BIGINT NOT NULL REFERENCES teachers (id),
    statement_id BIGINT NOT NULL REFERENCES research_statements (id),
    agreed       BOOLEAN NOT NULL,
    -- Where she decided: 完成註冊, the window on the home page, or 個人設定.
    source       TEXT NOT NULL CHECK (source IN ('register', 'prompt', 'settings')),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX research_consents_teacher ON research_consents (teacher_id, id DESC);

ALTER TABLE teachers
    ADD COLUMN terms_version     TEXT,
    ADD COLUMN terms_accepted_at TIMESTAMPTZ;

-- The one place that says what a teacher's state is and whether her data may be exported.
CREATE VIEW teacher_research_consent AS
SELECT t.id AS teacher_id,
       CASE WHEN c.id IS NULL THEN 'pending' WHEN c.agreed THEN 'agreed' ELSE 'declined' END AS status,
       c.created_at AS decided_at,
       s.version_no,
       COALESCE(c.agreed, FALSE) OR NOT EXISTS (SELECT 1 FROM research_statements) AS exportable
  FROM teachers t
  LEFT JOIN LATERAL (SELECT id, agreed, created_at, statement_id FROM research_consents
                      WHERE teacher_id = t.id ORDER BY id DESC LIMIT 1) c ON TRUE
  LEFT JOIN research_statements s ON s.id = c.statement_id;

-- The dashboard's views keep their columns (and the read-only login its grants) and gain the state.
CREATE OR REPLACE VIEW research.teachers AS
SELECT t.id, t.research_id, t.school_track,
       (SELECT count(*) FROM worksheets w WHERE w.teacher_id = t.id) AS worksheet_count,
       e.start_year AS teaching_start_year,
       CASE WHEN e.start_year IS NOT NULL THEN e.break_years END AS teaching_break_years,
       e.years AS experience_years,
       CASE WHEN e.years IS NULL THEN NULL
            WHEN e.years <= 5 THEN '0-5' ELSE '6+' END AS exp_talis,
       CASE WHEN e.years IS NULL THEN NULL
            WHEN e.years <= 3 THEN '0-3' WHEN e.years <= 7 THEN '4-7'
            WHEN e.years <= 15 THEN '8-15' WHEN e.years <= 23 THEN '16-23'
            WHEN e.years <= 30 THEN '24-30' ELSE '31+' END AS exp_vitae,
       CASE WHEN e.years IS NULL THEN NULL
            WHEN e.years <= 10 THEN '0-10' ELSE '11+' END AS exp_10yr,
       CASE WHEN e.start_year IS NULL THEN e.legacy END AS experience_legacy,
       rc.status AS consent, rc.decided_at AS consent_at, rc.version_no AS consent_version, rc.exportable
  FROM teachers t
  JOIN teacher_research_consent rc ON rc.teacher_id = t.id
  LEFT JOIN LATERAL (
        SELECT a.start_year, a.break_years, a.legacy,
               -- 1 August minus seven months is 1 January of the same year.
               CASE WHEN a.start_year IS NOT NULL THEN GREATEST(
                   extract(year FROM (now() AT TIME ZONE 'Asia/Taipei') - interval '7 months')::int
                       - 1911 - a.start_year - a.break_years,
                   0) END AS years
          FROM (
                SELECT (p.answers ->> 'teaching_start_year')::int AS start_year,
                       COALESCE((p.answers ->> 'teaching_break_years')::int, 0) AS break_years,
                       p.answers ->> 'experience' AS legacy
                  FROM teacher_preferences p
                 WHERE p.teacher_id = t.id
                 ORDER BY p.version_no DESC
                 LIMIT 1
               ) a
       ) e ON true
 WHERE t.role = 'teacher' OR EXISTS (SELECT 1 FROM worksheets w WHERE w.teacher_id = t.id);

CREATE OR REPLACE VIEW research.blind_results AS
SELECT tu.id AS turn_id, tu.session_id, a.round_id, a.model_id,
       tu.blind_model_id, tu.blind_excluded,
       te.id AS teacher_id, te.research_id, te.school_track, te.role AS teacher_role,
       CASE WHEN tu.kind IN ('worksheet', 'comprehension', 'tiered', 'vocabulary', 'pattern') THEN 'worksheet' ELSE tu.kind END AS result_kind,
       tu.kind, tu.status, tu.created_at, tu.finished_at,
       CASE WHEN tu.finished_at IS NOT NULL THEN extract(epoch FROM tu.finished_at - tu.created_at)::float8 END AS wait_secs,
       tu.worksheet_id,
       -- the text models the turn's own calls used (not the judges', memory's, pictures' or OCR's),
       -- for the mismatch check
       ARRAY(SELECT DISTINCT i.model FROM ai_interactions i
              WHERE (i.prep_turn_id = tu.id OR (tu.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id
                     AND i.created_at >= tu.created_at AND i.created_at <= COALESCE(tu.finished_at, now())))
                AND i.module NOT IN ('siop_selfcheck', 'worksheet_bloom_check', 'teacher_memory_extract',
                                   'memory_graph_extract', 'memory_graph_embedding', 'admin_model_test',
                                   'worksheet_image', 'material_ocr')
              ORDER BY 1) AS used_models,
       (SELECT count(*) FROM ai_interactions i WHERE i.prep_turn_id = tu.id AND i.status = 'timeout') AS timeouts,
       (SELECT COALESCE(sum(COALESCE((i.usage ->> 'prompt_tokens')::numeric, 0)
                          + COALESCE((i.usage ->> 'completion_tokens')::numeric, 0)), 0)::bigint
          FROM ai_interactions i
         WHERE (i.prep_turn_id = tu.id OR (tu.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id
                AND i.created_at >= tu.created_at AND i.created_at <= COALESCE(tu.finished_at, now())))
           AND i.module NOT IN ('siop_selfcheck', 'worksheet_bloom_check', 'teacher_memory_extract',
                                   'memory_graph_extract', 'memory_graph_embedding', 'admin_model_test',
                                   'worksheet_image', 'material_ocr')) AS tokens,
       r.score, COALESCE(r.reasons, '{}') AS reasons, r.comment, r.shown_at, r.skipped_at, r.rated_at,
       r.worksheet_version_no,
       (SELECT count(*) FROM teacher_decisions d JOIN ai_interactions i ON i.id = d.ai_interaction_id
         WHERE d.thumbs = 'up' AND (i.prep_turn_id = tu.id OR (i.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id))) AS thumbs_up,
       (SELECT count(*) FROM teacher_decisions d JOIN ai_interactions i ON i.id = d.ai_interaction_id
         WHERE d.thumbs = 'down' AND (i.prep_turn_id = tu.id OR (i.worksheet_id IS NOT NULL AND i.worksheet_id = tu.worksheet_id))) AS thumbs_down,
       EXISTS (SELECT 1 FROM usage_logs u WHERE u.event IN ('worksheet_exported', 'worksheet_bundle_exported')
                 AND u.teacher_id = te.id AND tu.worksheet_id IS NOT NULL AND u.worksheet_id = tu.worksheet_id) AS exported,
       (SELECT count(*) FROM worksheet_versions v WHERE tu.worksheet_id IS NOT NULL AND v.worksheet_id = tu.worksheet_id
           AND v.cause IN ('edit', 'regenerate', 'undo'))
         + CASE WHEN tu.plan_edited_at IS NOT NULL THEN 1 ELSE 0 END AS edits,
       rc.decided_at AS consent_at, rc.version_no AS consent_version, rc.exportable
  FROM prep_turns tu
  JOIN prep_session_models a ON a.session_id = tu.session_id
  JOIN teachers te ON te.id = a.teacher_id
  JOIN teacher_research_consent rc ON rc.teacher_id = te.id
  LEFT JOIN prep_turn_ratings r ON r.turn_id = tu.id
 WHERE tu.kind IN ('worksheet', 'assessment', 'comprehension', 'tiered', 'vocabulary', 'pattern', 'activity', 'kit');
