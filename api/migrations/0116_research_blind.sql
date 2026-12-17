-- #617 模型比較: the blind comparison rounds, the models each round compared, and one row per
-- result turn of a session that was given a model. The research dashboard's 模型比較 page reads
-- these through the read-only login; every number is computed in api/src/research/blind.rs.

CREATE VIEW research.blind_rounds AS
SELECT id, started_at, ended_at FROM blind_rounds;

COMMENT ON VIEW research.blind_rounds IS
    '盲測輪次（id、開始、結束）；模型比較頁的輪次選單， newest first。';

CREATE VIEW research.blind_models AS
SELECT id, round_id, position, provider, model, weight, stopped_at FROM blind_round_models;

COMMENT ON VIEW research.blind_models IS
    '每一輪比較的模型（依 position 排序）；provider/model 是模型名稱，weight 是分配權重，stopped_at 是停用時間。';

CREATE VIEW research.blind_results AS
SELECT tu.id AS turn_id, tu.session_id, a.round_id, a.model_id,
       tu.blind_model_id, tu.blind_excluded,
       te.id AS teacher_id, te.research_id, te.school_track, te.role AS teacher_role,
       CASE WHEN tu.kind IN ('worksheet', 'comprehension', 'tiered') THEN 'worksheet' ELSE tu.kind END AS result_kind,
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
         + CASE WHEN tu.plan_edited_at IS NOT NULL THEN 1 ELSE 0 END AS edits
  FROM prep_turns tu
  JOIN prep_session_models a ON a.session_id = tu.session_id
  JOIN teachers te ON te.id = a.teacher_id
  LEFT JOIN prep_turn_ratings r ON r.turn_id = tu.id
 WHERE tu.kind IN ('worksheet', 'assessment', 'comprehension', 'tiered', 'activity', 'kit');

COMMENT ON VIEW research.blind_results IS
    '每一筆有分配模型的結果一列（學習單、評量、課堂活動、教學套件）：模型、老師、等待、token、評分、按讚、匯出與修改次數；used_models 是這筆結果自己的模型呼叫（不含評審），供比對實際使用的模型和分配的不同。';

-- The read-only research login (README, "研究儀表板") is checked at start-up for SELECT on every
-- view in the research schema, so a new view is granted to it where the role exists.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.blind_rounds, research.blind_models, research.blind_results TO manna_research;
    END IF;
END $$;
