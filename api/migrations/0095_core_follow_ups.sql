-- Manna DLS: the follow-up question leaves the 「需要協助」 panel (issue #286, items 5 and 6).
--
-- Item 5 — 「Manna 有個問題想問你」: when a teacher has written a CoRe cell (status filled, non-blank
-- answer) and leaves it, the page saves the draft and offers a small hint under that cell. Clicking
-- it asks POST /api/core/assist at level 3 (the endpoint is unchanged) and shows Manna's one
-- question; the teacher may answer it or ignore it, and writing is never blocked. `core_follow_ups`
-- keeps one row per offer, tied to the `core_response_revisions` row the hint was offered for, so a
-- new save means a new offer and an old offer is never rewritten.
--
-- Item 6 — the CoRe page no longer shows the 「這格內容的來源」 select, but the draft still carries
-- `content_source` as loaded from the server (the revision page sets it when an AI example is
-- adopted), so PUT /api/units/{id}/core/draft is unchanged. Researchers get each cell's record from
-- the new view `research.core_cell_events` and from a new export
-- GET /api/research/teachers/{teacher_id}/core-export, so `research_export_logs` records which kind
-- of subject was exported.

-- ---------------------------------------------------------------- follow-up question
-- One row per offer of Manna's question for one CoRe cell. Everything after `offered_at` is filled
-- in later, and stays NULL when the teacher never opened, answered or dismissed the question.
CREATE TABLE core_follow_ups (
    id                        BIGSERIAL PRIMARY KEY,
    teacher_id                BIGINT NOT NULL REFERENCES teachers (id),
    unit_id                   BIGINT NOT NULL REFERENCES units (id),
    core_focus_id             BIGINT NOT NULL REFERENCES core_focuses (id),
    question_id               TEXT NOT NULL
                              CHECK (question_id IN ('Q1','Q2','Q3','Q4','Q5','Q6','Q7','Q8')),
    core_response_revision_id BIGINT REFERENCES core_response_revisions (id), -- NULL when the cell has no revision row
    offered_at                TIMESTAMPTZ NOT NULL DEFAULT now(), -- when the hint was offered
    opened_at                 TIMESTAMPTZ, -- the teacher opened Manna's question
    ai_interaction_id         BIGINT REFERENCES ai_interactions (id), -- the level-3 call behind it
    question                  TEXT, -- the question Manna asked (ai_interactions.output->>'text')
    answer                    TEXT, -- what the teacher wrote in reply
    answered_at               TIMESTAMPTZ,
    dismissed_at              TIMESTAMPTZ -- the teacher ignored the question
);
CREATE INDEX core_follow_ups_cell ON core_follow_ups (core_focus_id, question_id, offered_at);

-- ---------------------------------------------------------------- layer-3 prompt (new version)
-- The follow-up question is no longer pressed inside the help panel: the teacher just wrote the
-- cell and left it. The latest version of `core_assist_l3` gets the new paragraph (and the two
-- reworded template lines) as a new version; a prompt edited in the back office since keeps its
-- edits, and one that no longer has the old paragraph is left alone.

INSERT INTO prompt_versions (prompt_key, version_no, system_text, user_template, note)
SELECT latest.prompt_key,
       latest.version_no + 1,
       replace(replace(latest.system_text, w.old_text, w.new_text),
               '2–3 個重要學習重點',
               '2–3 個可以遷移到新情境的重要概念（學生離開這一課，在別的文本或情境中仍用得上的理解或能力）'),
       replace(replace(latest.user_template,
                       '學習重點：{{big_idea}}', '可以遷移到新情境的重要概念：{{big_idea}}'),
               '同一個學習重點的其他題（供參考）：', '同一個重要概念的其他題（供參考）：'),
       '#286: the follow-up question leaves the help panel'
FROM (VALUES
('core_assist_l3',
 '這次老師按下的是第三層：根據老師既有內容提出一個具體追問。請讀老師在這一題、以及同一個學習重點其他題已經寫下的內容，找出一個值得再想清楚的地方，提出一個具體的問題。問題要扣住老師自己寫過的字句（可以用「」引用一小段），讓老師能順著自己的想法往下寫。只問一個問題，並以問號結尾；問題前後不要附上建議答案或示範寫法。如果這一題還沒有內容，就根據學習重點或其他題的內容來問。',
 '老師剛寫完這一題、離開了那一格，平台在旁邊提示「Manna 有個問題想問你」，老師點開了。請讀老師在這一題、以及同一個重要概念其他題已經寫下的內容，找出一個值得再想清楚的地方，提出一個具體的問題。問題要扣住老師自己寫過的字句（可以用「」引用一小段），讓老師能順著自己的想法往下寫。只問一個問題，並以問號結尾；問題前後不要附上建議答案或示範寫法。老師可以回答，也可以不理會，所以問題要短、容易回答。')
) AS w(prompt_key, old_text, new_text)
JOIN LATERAL (
    SELECT prompt_key, version_no, system_text, user_template
    FROM prompt_versions
    WHERE prompt_key = w.prompt_key
    ORDER BY version_no DESC
    LIMIT 1
) AS latest ON true
WHERE strpos(latest.system_text, w.old_text) > 0;

-- ---------------------------------------------------------------- export log subject
-- A core export has no worksheet; a worksheet export always names one. A core export always names
-- the teacher whose records were exported, so the log says whose CoRe was exported.

ALTER TABLE research_export_logs ALTER COLUMN worksheet_id DROP NOT NULL;

ALTER TABLE research_export_logs
    ADD COLUMN subject TEXT NOT NULL DEFAULT 'worksheet'
        CHECK (subject IN ('worksheet', 'core')),
    ADD COLUMN subject_teacher_id BIGINT REFERENCES teachers (id); -- whose CoRe records were exported

ALTER TABLE research_export_logs
    ADD CONSTRAINT research_export_logs_subject_matches_worksheet
        CHECK ((subject = 'worksheet') = (worksheet_id IS NOT NULL));

ALTER TABLE research_export_logs
    ADD CONSTRAINT research_export_logs_core_names_teacher
        CHECK (subject <> 'core' OR subject_teacher_id IS NOT NULL);

-- ---------------------------------------------------------------- research view index
-- `research.core_cell_events` looks up a cell's answer version for every event, so each event
-- reads that cell's revisions by response. Without it one export page took 4 s over 108k
-- revisions; with it, 19 ms.
CREATE INDEX core_response_revisions_by_response ON core_response_revisions (core_response_id, created_at, id);

-- ---------------------------------------------------------------- research view
-- Everything that happened in one CoRe cell, one row per event. `answer_revision_id` and
-- `answer_version` are the cell's latest answer revision at that moment (1-based among the cell's
-- revisions), so a researcher can see which text was on screen for each event.
CREATE VIEW research.core_cell_events AS
SELECT e.teacher_id, e.unit_id, e.unit_title, e.core_version_id, e.phase, e.version_no,
       e.core_focus_id, e.question_id, e.event, e.event_id, e."at", e.level,
       e.example_code, e.example_version, e.follow_up_id, e.text,
       answer.answer_revision_id, answer.answer_version
  FROM (
        -- Every save of a cell's answer.
        SELECT u.teacher_id, u.id AS unit_id, u.title AS unit_title,
               v.id AS core_version_id, v.phase, v.version_no,
               f.id AS core_focus_id, cr.question_id,
               'answer_saved'::text AS event, r.id AS event_id, r.created_at AS "at",
               NULL::int AS level, NULL::text AS example_code, NULL::int AS example_version,
               NULL::bigint AS follow_up_id, r.answer AS text
          FROM core_response_revisions r
          JOIN core_responses cr ON cr.id = r.core_response_id
          JOIN core_focuses f ON f.id = cr.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
        UNION ALL
        -- Layers 1 and 2 of 「需要協助」; a level-3 call is only shown here when it is not
        -- linked to a follow-up (see the next branch).
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               f.id, l.question_id, 'help_layer'::text, l.id, l.created_at,
               l.level, NULL::text, NULL::int, NULL::bigint,
               CASE WHEN ai.status = 'shown' THEN ai.output->>'text' END
          FROM core_assist_logs l
          JOIN core_focuses f ON f.id = l.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
          LEFT JOIN ai_interactions ai ON ai.id = l.ai_interaction_id
         WHERE l.level <= 2
        UNION ALL
        -- Level-3 calls that no follow-up owns: production still has level-3 calls made from the
        -- old help panel, and a new level-3 call whose `open` failed is linked to no follow-up.
        -- A linked level-3 call stays represented by `follow_up_opened` instead.
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               f.id, l.question_id, 'help_layer'::text, l.id, l.created_at,
               l.level, NULL::text, NULL::int, NULL::bigint,
               CASE WHEN ai.status = 'shown' THEN ai.output->>'text' END
          FROM core_assist_logs l
          JOIN core_focuses f ON f.id = l.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
          LEFT JOIN ai_interactions ai ON ai.id = l.ai_interaction_id
         WHERE l.level = 3
           AND (l.ai_interaction_id IS NULL
                OR NOT EXISTS (SELECT 1
                                 FROM core_follow_ups fu
                                WHERE fu.ai_interaction_id = l.ai_interaction_id))
        UNION ALL
        -- An example the research team wrote, shown on layer 2. The view row may have no focus.
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               ev.core_focus_id, ev.question_id, 'example_viewed'::text, ev.id, ev.created_at,
               NULL::int, ex.code, ex.version, NULL::bigint, ex.body
          FROM core_example_views ev
          JOIN core_examples ex ON ex.id = ev.core_example_id
          JOIN units u ON u.id = ev.unit_id
          LEFT JOIN core_focuses f ON f.id = ev.core_focus_id
          LEFT JOIN core_versions v ON v.id = f.core_version_id
        UNION ALL
        -- A follow-up question: one row per timestamp that is set.
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               fu.core_focus_id, fu.question_id, 'follow_up_offered'::text, fu.id, fu.offered_at,
               NULL::int, NULL::text, NULL::int, fu.id, NULL::text
          FROM core_follow_ups fu
          JOIN core_focuses f ON f.id = fu.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
         WHERE fu.offered_at IS NOT NULL
        UNION ALL
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               fu.core_focus_id, fu.question_id, 'follow_up_opened'::text, fu.id, fu.opened_at,
               NULL::int, NULL::text, NULL::int, fu.id, fu.question
          FROM core_follow_ups fu
          JOIN core_focuses f ON f.id = fu.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
         WHERE fu.opened_at IS NOT NULL
        UNION ALL
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               fu.core_focus_id, fu.question_id, 'follow_up_answered'::text, fu.id, fu.answered_at,
               NULL::int, NULL::text, NULL::int, fu.id, fu.answer
          FROM core_follow_ups fu
          JOIN core_focuses f ON f.id = fu.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
         WHERE fu.answered_at IS NOT NULL
        UNION ALL
        SELECT u.teacher_id, u.id, u.title, v.id, v.phase, v.version_no,
               fu.core_focus_id, fu.question_id, 'follow_up_dismissed'::text, fu.id, fu.dismissed_at,
               NULL::int, NULL::text, NULL::int, fu.id, NULL::text
          FROM core_follow_ups fu
          JOIN core_focuses f ON f.id = fu.core_focus_id
          JOIN core_versions v ON v.id = f.core_version_id
          JOIN units u ON u.id = v.unit_id
         WHERE fu.dismissed_at IS NOT NULL
  ) AS e
  LEFT JOIN LATERAL (
      SELECT r.id AS answer_revision_id,
             (SELECT count(*)::int
                FROM core_response_revisions older
                JOIN core_responses oc ON oc.id = older.core_response_id
               WHERE oc.core_focus_id = e.core_focus_id
                 AND oc.question_id = e.question_id
                 AND (older.created_at < r.created_at
                      OR (older.created_at = r.created_at AND older.id <= r.id))) AS answer_version
        FROM core_responses cr
        JOIN core_response_revisions r ON r.core_response_id = cr.id
       WHERE cr.core_focus_id = e.core_focus_id
         AND cr.question_id = e.question_id
         AND r.created_at <= e."at"
       ORDER BY r.created_at DESC, r.id DESC
       LIMIT 1
  ) AS answer ON true;

COMMENT ON VIEW research.core_cell_events IS
    'One row per CoRe cell event: an answer save, a help layer (1–2, plus level 3 only when the call is not linked to a follow-up), an example view, or a follow-up question offered, opened, answered or dismissed. answer_revision_id and answer_version are the latest answer revision of that cell at that moment, numbered from 1.';

-- The research dashboard's read-only login (README「研究 API」) must be able to read every view in
-- the schema, or it refuses to start. The role is created by the database administrator, so the
-- grant only applies where it already exists; elsewhere it is granted when the role is created.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.core_cell_events TO manna_research;
    END IF;
END
$$;
