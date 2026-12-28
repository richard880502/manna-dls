-- Research on shared explanations (issue #713): who adopted a 大題 with an explanation available,
-- who opened it first when, and what happened to that 大題 of the copy afterwards. The dashboard's
-- 「採用與說明」 reads these four views through the read-only login (api/src/research/explanations.rs).
--
-- Nothing here judges whether the author's reason was followed: opening only says it was shown.

-- `research.process_words` looks decisions and chat turns up from here, once per adoption.
CREATE INDEX teacher_decisions_interaction_idx ON teacher_decisions (ai_interaction_id);
CREATE INDEX prep_turns_chat_worksheet_idx ON prep_turns (chat_worksheet_id)
    WHERE chat_worksheet_id IS NOT NULL;

CREATE VIEW research.process_adoptions AS
SELECT a.id,
       a.teacher_id AS adopter_id, t.research_id AS adopter_research_id, tc.exportable AS adopter_exportable,
       tc.version_no AS consent_version, tc.decided_at AS consent_at,
       o.id AS author_id, o.research_id AS author_research_id, oc.exportable AS author_exportable,
       oc.version_no AS author_consent_version, oc.decided_at AS author_consent_at,
       a.copy_id, a.block_id,
       -- As it was adopted: the first version of the copy.
       (SELECT jsonb_path_query_first(v.content, '$.blocks[*] ? (@.id == $id)',
                                      jsonb_build_object('id', a.block_id)) ->> 'title'
          FROM worksheet_versions v WHERE v.worksheet_id = a.copy_id AND v.version_no = 1) AS block_title,
       a.source_id, w.title AS source_title, a.source_version_no, a.source_block_id,
       p.version_no AS process_version_no,
       cardinality(a.item_ids) AS items_available,
       (SELECT count(*) FROM community_process_items i
         WHERE i.id = ANY (a.item_ids) AND i.own)::int AS own_items_available,
       CASE WHEN NOT a.explained THEN 'none'
            WHEN a.first_opened_at IS NULL THEN 'unopened' ELSE 'opened' END AS state,
       a.created_at AS adopted_at, a.first_opened_at
  FROM community_adoptions a
  JOIN teachers t ON t.id = a.teacher_id
  JOIN teacher_research_consent tc ON tc.teacher_id = t.id
  JOIN worksheets w ON w.id = a.source_id
  JOIN teachers o ON o.id = w.teacher_id
  JOIN teacher_research_consent oc ON oc.teacher_id = o.id
  LEFT JOIN community_process_versions p ON p.id = a.process_id;

COMMENT ON VIEW research.process_adoptions IS
    'One row per 大題 adopted from another teacher (community_adoptions). state: none (no explanation in the author''s own words), unopened, opened (first_opened_at). consent_* are the adopter''s, author_consent_* the author''s. Copies made before migration 0141 have no rows.';

-- What could be opened beside the 大題 when it was adopted, with the text frozen then. The parts
-- name blocks of the author's worksheet, so they are matched with source_block_id.
CREATE VIEW research.process_items AS
SELECT a.id AS adoption_id, i.id AS item_id, i.position, i.ref, i.kind, i.group_label, i.label, i.own,
       (SELECT COALESCE(jsonb_agg(part.value ORDER BY part.n), '[]')
          FROM jsonb_array_elements(i.parts) WITH ORDINALITY AS part(value, n)
         WHERE COALESCE(part.value ->> 'block_id', a.source_block_id) = a.source_block_id) AS parts
  FROM community_adoptions a JOIN community_process_items i ON i.id = ANY (a.item_ids);

COMMENT ON VIEW research.process_items IS
    'The shared items available for an adopted 大題 at adoption: only the parts about that block or the whole worksheet. own: the author''s own words.';

-- Every later version of the copy in which this block is not what it was one version before; a
-- block taken out has no `after`. automatic: Manna adapted it to the new text by itself
-- (挑大題的「配合新課文調整」), the teacher did not ask for this change of this block.
CREATE VIEW research.process_edits AS
SELECT a.id AS adoption_id, v.version_no, v.cause, v.created_at AS at,
       EXISTS (SELECT 1 FROM worksheet_block_proposals p
                WHERE p.id::text = v.source ->> 'proposal_id' AND p.worksheet_id = a.copy_id
                  AND p.origin = 'compose_adapt') AS automatic,
       v.before, v.after, v.created_at > a.first_opened_at AS after_opening
  FROM community_adoptions a
 CROSS JOIN LATERAL (
        SELECT s.version_no, s.cause, s.created_at, s.source, s.block AS after,
               lag(s.block) OVER (ORDER BY s.version_no) AS before
          FROM (SELECT w.version_no, w.cause, w.created_at, w.source,
                       jsonb_path_query_first(w.content, '$.blocks[*] ? (@.id == $id)',
                                              jsonb_build_object('id', a.block_id)) AS block
                  FROM worksheet_versions w WHERE w.worksheet_id = a.copy_id) s
       ) v
 WHERE v.version_no > 1 AND v.before IS DISTINCT FROM v.after;

COMMENT ON VIEW research.process_edits IS
    'Changes of an adopted 大題 in the copy after adoption: the block before and after, and whether it was after the first opening (NULL when never opened).';

-- What the adopting teacher wrote afterwards. A 備課對話 request is about the whole worksheet
-- (whole_worksheet). A decision counts when its AI call was about this block; the notes the server
-- writes on decisions by itself (「學習單：…」, 「詞彙級別：…」) are not her words. `reason` is the
-- option she picked, `text` what she wrote.
CREATE VIEW research.process_words AS
SELECT x.adoption_id, x.source, x.whole_worksheet, x.at, x.reason, x.text,
       x.at > a.first_opened_at AS after_opening
  FROM community_adoptions a
  JOIN (
        SELECT a.id AS adoption_id, 'comment'::text AS source, false AS whole_worksheet,
               c.created_at AS at, NULL::text AS reason, btrim(c.note) AS text
          FROM community_adoptions a
          JOIN worksheet_comments c ON c.worksheet_id = a.copy_id AND c.block_id = a.block_id
         WHERE btrim(c.note) <> ''
        UNION ALL
        SELECT a.id, 'block_request', false, p.created_at, NULL, btrim(p.instruction)
          FROM community_adoptions a
          JOIN worksheet_block_proposals p ON p.worksheet_id = a.copy_id AND p.block_id = a.block_id
         WHERE p.origin = 'teacher' AND btrim(p.instruction) <> ''
        UNION ALL
        SELECT a.id, 'decision', false, d.created_at, d.reason, COALESCE(n.note, '')
          FROM community_adoptions a
         CROSS JOIN LATERAL (
                SELECT p.interaction_id FROM worksheet_block_proposals p
                 WHERE p.worksheet_id = a.copy_id AND p.block_id = a.block_id
                UNION
                SELECT h.interaction_id FROM worksheet_block_history h
                 WHERE h.worksheet_id = a.copy_id AND h.block_id = a.block_id) i
          JOIN teacher_decisions d ON d.ai_interaction_id = i.interaction_id
         CROSS JOIN LATERAL (
                SELECT CASE WHEN d.reason_note NOT LIKE '學習單：%' AND d.reason_note NOT LIKE '詞彙級別：%'
                            THEN NULLIF(btrim(d.reason_note), '') END AS note) n
         WHERE d.reason IS NOT NULL OR n.note IS NOT NULL
        UNION ALL
        SELECT a.id, 'chat', true, t.created_at, NULL, btrim(t.request)
          FROM community_adoptions a
          JOIN prep_turns t ON t.worksheet_id = a.copy_id
                            OR (t.worksheet_id IS NULL AND t.chat_worksheet_id = a.copy_id)
         WHERE btrim(t.request) <> ''
       ) x ON x.adoption_id = a.id;

COMMENT ON VIEW research.process_words IS
    'What the adopting teacher wrote about an adopted 大題 after adoption: comment, block_request, decision, chat (about the whole worksheet). after_opening is NULL when the explanation was never opened.';

-- An export of these rows is about many teachers, so its log row names no worksheet or teacher.
ALTER TABLE research_export_logs
    DROP CONSTRAINT research_export_logs_subject_check,
    ADD CONSTRAINT research_export_logs_subject_check
        CHECK (subject IN ('worksheet', 'core', 'graph', 'explanations'));

-- The read-only research login (README, 「研究儀表板」) must be able to read every view in the schema.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.process_adoptions, research.process_items, research.process_edits,
                        research.process_words TO manna_research;
    END IF;
END
$$;
