-- Manna DLS: the research dashboard's graph (issue #366, part 1).
--
-- Two views in the `research` schema give the PI one picture of how teachers' work connects:
-- every point (`research.graph_nodes`) and every recorded link between two points
-- (`research.graph_edges`). Only relations the database already records are drawn; nothing is
-- inferred by similarity. GET /api/research/graph reads them through the read-only login.
--
-- A point's `id` is its kind and key, e.g. `worksheet:12` or `curriculum:<item_code>`, so an edge
-- names its two ends without a join. `teacher_id` is the owner (the sharer of a resource) and is
-- NULL for points no teacher owns: platform materials and curriculum items. Teachers are the ones
-- `research.teachers` lists, and only their work is drawn.
--
-- Platform materials and curriculum items are drawn only once something links to them: a
-- material a lesson or worksheet uses, a curriculum item a 課堂活動's goals cite.

CREATE VIEW research.graph_nodes AS
WITH people AS (SELECT id FROM research.teachers),
activities AS (
    SELECT t.id, t.result, t.created_at, s.teacher_id, s.deleted_at
      FROM prep_turns t JOIN prep_sessions s ON s.id = t.session_id
     WHERE t.kind = 'activity' AND t.status = 'done' AND t.result IS NOT NULL
       AND s.teacher_id IN (SELECT id FROM people)
),
cited AS (
    SELECT DISTINCT code.value #>> '{}' AS item_code
      FROM activities a
     CROSS JOIN LATERAL jsonb_path_query(a.result, 'lax $.goals[*].curriculum_codes[*]') AS code(value)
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
    'Every point of the research graph: teachers, units, lessons, materials (own; platform ones only when linked), worksheets, 課堂活動, cited curriculum items and community resources. id is kind:key; teacher_id is the owner, NULL for platform materials and curriculum items.';

-- An edge points from the work that refers to the one referred to (a worksheet to the material
-- it uses, a remix to its original), except `own`, `save` and `sticker`, which start at a
-- teacher. It may name a point `research.graph_nodes` leaves out (e.g. a non-teacher account's
-- worksheet); the API keeps only edges whose two ends are drawn.
CREATE VIEW research.graph_edges AS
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
    'Every recorded link of the research graph: own, belong, use, plan, aligns (activity to curriculum item), remix, compose, save, sticker. source and target are research.graph_nodes ids; an edge may name a point that view leaves out.';

-- The research dashboard's read-only login (README「研究 API」) must be able to read every view in
-- the schema, or it refuses to start. The role is created by the database administrator, so the
-- grant only applies where it already exists; elsewhere it is granted when the role is created.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.graph_nodes, research.graph_edges TO manna_research;
    END IF;
END
$$;
