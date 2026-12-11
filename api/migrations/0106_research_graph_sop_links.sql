-- Manna DLS: the research graph's 逐步設計 links and picture downloads (issue #366, part 3).
--
-- 1. A worksheet made from a lesson SOP (`worksheets.source_sop_version_id`, the 逐步設計 path)
--    gets an `aligns` edge to every curriculum item that SOP version's objectives link to, and
--    those items are drawn like the ones a 課堂活動 cites. The views keep their columns; only
--    their definitions change, so the read-only login's grant stays.
-- 2. The graph can be downloaded as an SVG or PNG picture, drawn in the browser. Each download is
--    logged in `research_export_logs` with subject 'graph': `row_count` is the points drawn,
--    `sha256` the file's checksum, and `graph_view` what the picture showed (scope, id, edges and
--    filters). A graph download names no worksheet and no CoRe teacher.

CREATE OR REPLACE VIEW research.graph_nodes AS
WITH people AS (SELECT id FROM research.teachers),
activities AS (
    SELECT t.id, t.result, t.created_at, s.teacher_id, s.deleted_at
      FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id
     WHERE t.kind = 'activity' AND t.status = 'done' AND t.result IS NOT NULL
       AND s.teacher_id IN (SELECT id FROM people)
),
cited AS (
    SELECT code.value #>> '{}' AS item_code
      FROM activities a
     CROSS JOIN LATERAL jsonb_path_query(a.result, 'lax $.goals[*].curriculum_codes[*]') AS code(value)
    UNION
    -- A 逐步設計 worksheet cites the items its lesson SOP's objectives link to.
    SELECT code.value #>> '{}'
      FROM worksheets w JOIN lesson_sop_versions v ON v.id = w.source_sop_version_id
     CROSS JOIN LATERAL jsonb_path_query(v.content, 'lax $.objectives[*].links[*].item_code') AS code(value)
     WHERE w.teacher_id IN (SELECT id FROM people)
)
SELECT 'teacher:' || t.id AS id, 'teacher'::text AS kind, t.research_id AS label, t.id AS teacher_id,
       t.created_at, t.deleted_at IS NOT NULL AS deleted
  FROM teachers t WHERE t.id IN (SELECT id FROM people)
UNION ALL
SELECT 'unit:' || u.id, 'unit', u.title, u.teacher_id, u.created_at, u.deleted_at IS NOT NULL
  FROM units u WHERE u.teacher_id IN (SELECT id FROM people)
UNION ALL
SELECT 'lesson:' || l.id, 'lesson', l.title, u.teacher_id, l.created_at,
       l.deleted_at IS NOT NULL OR u.deleted_at IS NOT NULL
  FROM lessons l JOIN units u ON u.id = l.unit_id WHERE u.teacher_id IN (SELECT id FROM people)
UNION ALL
SELECT 'material:' || m.id, 'own_material', m.title, m.teacher_id, m.created_at, false
  FROM materials m WHERE m.scope = 'personal' AND m.teacher_id IN (SELECT id FROM people)
UNION ALL
SELECT 'material:' || m.id, 'platform_material', m.title, NULL, m.created_at, false
  FROM materials m
 WHERE m.scope = 'platform' AND EXISTS (SELECT 1 FROM material_links l WHERE l.material_id = m.id)
UNION ALL
SELECT 'worksheet:' || w.id, 'worksheet', w.title, w.teacher_id, w.created_at, w.deleted_at IS NOT NULL
  FROM worksheets w WHERE w.teacher_id IN (SELECT id FROM people)
UNION ALL
SELECT 'activity:' || a.id, 'activity', COALESCE(NULLIF(btrim(a.result ->> 'title'), ''), '課堂活動'),
       a.teacher_id, a.created_at, a.deleted_at IS NOT NULL
  FROM activities a
UNION ALL
-- One point per item code (every version of an item is the same item); retired items stay.
SELECT 'curriculum:' || k.item_code, 'curriculum', k.item_code, NULL, min(k.created_at), false
  FROM knowledge_items k JOIN cited c ON c.item_code = k.item_code
 WHERE k.category = 'curriculum'
 GROUP BY k.item_code
UNION ALL
-- A withdrawn or hidden resource counts as deleted.
SELECT 'resource:' || p.id, 'resource', p.title, p.teacher_id, p.created_at,
       p.shared_at IS NULL OR p.hidden_at IS NOT NULL
  FROM community_posts p WHERE p.kind = 'resource' AND p.teacher_id IN (SELECT id FROM people);

COMMENT ON VIEW research.graph_nodes IS
    'Every point of the research graph: teachers, units, lessons, materials (own; platform ones only when linked), worksheets, 課堂活動, curriculum items cited by an activity or a 逐步設計 worksheet''s SOP, and community resources. id is kind:key; teacher_id is the owner, NULL for platform materials and curriculum items.';

CREATE OR REPLACE VIEW research.graph_edges AS
SELECT 'teacher:' || u.teacher_id AS source, 'unit:' || u.id AS target, 'own'::text AS kind, u.created_at
  FROM units u
UNION ALL
SELECT 'teacher:' || m.teacher_id, 'material:' || m.id, 'own', m.created_at
  FROM materials m WHERE m.scope = 'personal'
UNION ALL
SELECT 'teacher:' || w.teacher_id, 'worksheet:' || w.id, 'own', w.created_at FROM worksheets w
UNION ALL
SELECT 'teacher:' || s.teacher_id, 'activity:' || t.id, 'own', t.created_at
  FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id
 WHERE t.kind = 'activity' AND t.status = 'done' AND t.result IS NOT NULL
UNION ALL
SELECT 'teacher:' || p.teacher_id, 'resource:' || p.id, 'own', p.created_at
  FROM community_posts p WHERE p.kind = 'resource'
UNION ALL
SELECT 'lesson:' || l.id, 'unit:' || l.unit_id, 'belong', l.created_at FROM lessons l
UNION ALL
SELECT 'worksheet:' || w.id, 'lesson:' || w.lesson_id, 'belong', w.created_at
  FROM worksheets w WHERE w.lesson_id IS NOT NULL
UNION ALL
-- `material_links.target_kind` is 'lesson' or 'worksheet', the same words as the point ids.
SELECT l.target_kind || ':' || l.target_id, 'material:' || l.material_id, 'use', l.created_at
  FROM material_links l
UNION ALL
-- A community resource a teacher uses with one of her worksheets.
SELECT 'worksheet:' || r.worksheet_id, 'resource:' || r.post_id, 'use', r.created_at
  FROM worksheet_resources r JOIN community_posts p ON p.id = r.post_id AND p.kind = 'resource'
UNION ALL
-- A 課堂活動 planned from a worksheet (#351).
SELECT 'activity:' || t.id, 'worksheet:' || t.worksheet_id, 'plan', t.created_at
  FROM prep_turns t
 WHERE t.kind = 'activity' AND t.status = 'done' AND t.result IS NOT NULL AND t.worksheet_id IS NOT NULL
UNION ALL
SELECT DISTINCT 'activity:' || t.id, 'curriculum:' || (code.value #>> '{}'), 'aligns', t.created_at
  FROM prep_turns t
 CROSS JOIN LATERAL jsonb_path_query(t.result, 'lax $.goals[*].curriculum_codes[*]') AS code(value)
 WHERE t.kind = 'activity' AND t.status = 'done' AND t.result IS NOT NULL
UNION ALL
-- A worksheet made from a lesson SOP (逐步設計) aligns with the items that SOP version's
-- objectives link to (#366, part 3).
SELECT DISTINCT 'worksheet:' || w.id, 'curriculum:' || (code.value #>> '{}'), 'aligns', w.created_at
  FROM worksheets w JOIN lesson_sop_versions v ON v.id = w.source_sop_version_id
 CROSS JOIN LATERAL jsonb_path_query(v.content, 'lax $.objectives[*].links[*].item_code') AS code(value)
UNION ALL
SELECT 'worksheet:' || w.id, 'worksheet:' || w.remixed_from, 'remix', w.created_at
  FROM worksheets w WHERE w.remixed_from IS NOT NULL
UNION ALL
SELECT 'worksheet:' || s.worksheet_id, 'worksheet:' || s.source_id, 'compose', min(w.created_at)
  FROM worksheet_compose_sources s JOIN worksheets w ON w.id = s.worksheet_id
 GROUP BY s.worksheet_id, s.source_id
UNION ALL
-- Saves and stickers go to the post: a worksheet post is drawn as its worksheet.
SELECT 'teacher:' || v.teacher_id,
       CASE WHEN p.kind = 'worksheet' THEN 'worksheet:' || p.worksheet_id ELSE 'resource:' || p.id END,
       'save', v.created_at
  FROM community_saves v JOIN community_posts p ON p.id = v.post_id
UNION ALL
SELECT 'teacher:' || k.teacher_id,
       CASE WHEN p.kind = 'worksheet' THEN 'worksheet:' || p.worksheet_id ELSE 'resource:' || p.id END,
       'sticker', k.created_at
  FROM community_stickers k JOIN community_posts p ON p.id = k.post_id;

COMMENT ON VIEW research.graph_edges IS
    'Every recorded link of the research graph: own, belong, use, plan, aligns (activity or 逐步設計 worksheet to curriculum item), remix, compose, save, sticker. source and target are research.graph_nodes ids; an edge may name a point that view leaves out.';

ALTER TABLE research_export_logs
    DROP CONSTRAINT research_export_logs_subject_check,
    ADD CONSTRAINT research_export_logs_subject_check
        CHECK (subject IN ('worksheet', 'core', 'graph')),
    DROP CONSTRAINT research_export_logs_format_check,
    ADD CONSTRAINT research_export_logs_format_check
        CHECK (format IN ('jsonl', 'csv', 'xlsx', 'svg', 'png')),
    ADD COLUMN graph_view JSONB,
    ADD CONSTRAINT research_export_logs_graph_names_view
        CHECK ((subject = 'graph') = (graph_view IS NOT NULL));
