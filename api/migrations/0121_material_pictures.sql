-- What the pictures of a PDF show, so that a search finds them (docs/SEARCH.md「圖片內容」).
--
-- `materials.pictures`: NULL until the pages were looked at; then one `{"page", "text"}` per page
-- with pictures (`[]`: none). Written by api/src/materials/pictures.rs, never shown as the
-- material's text. `pictures_tries`: how often that was started, to give up on a file that
-- always fails.
ALTER TABLE materials
    ADD COLUMN pictures JSONB,
    ADD COLUMN pictures_tries INT NOT NULL DEFAULT 0;

-- A passage of the index is either a piece of the text (its offsets) or a page's pictures.
ALTER TABLE material_chunks
    ADD COLUMN picture TEXT,
    ALTER COLUMN start_char DROP NOT NULL,
    ALTER COLUMN char_len DROP NOT NULL,
    ADD CONSTRAINT material_chunks_source_check
        CHECK (num_nonnulls(picture, start_char) = 1 AND num_nonnulls(picture, char_len) = 1);

-- As in 0080, without these calls: the server makes them on its own, for old files too, so they
-- say nothing about how much a teacher used the AI.
CREATE OR REPLACE VIEW research.teacher_usage AS
SELECT t.id AS teacher_id, t.research_id,
       COALESCE(m.prompt_tokens, 0)::bigint AS prompt_tokens,
       COALESCE(m.completion_tokens, 0)::bigint AS completion_tokens,
       COALESCE(m.calls, 0)::bigint AS model_calls,
       COALESCE(a.active_seconds, 0)::bigint AS active_seconds
  FROM teachers t
  LEFT JOIN (
        SELECT teacher_id,
               sum(COALESCE((usage ->> 'prompt_tokens')::numeric, 0)) AS prompt_tokens,
               sum(COALESCE((usage ->> 'completion_tokens')::numeric, 0)) AS completion_tokens,
               count(*) AS calls
          FROM ai_interactions
         WHERE status <> 'pending' AND module NOT IN ('admin_model_test', 'material_pictures')
         GROUP BY teacher_id
       ) m ON m.teacher_id = t.id
  LEFT JOIN (
        SELECT d.teacher_id,
               floor(sum(extract(epoch FROM upper(span) - lower(span)))) AS active_seconds
          FROM worksheet_activity_days d
         CROSS JOIN LATERAL unnest(d.active_periods) AS spans(span)
         GROUP BY d.teacher_id
       ) a ON a.teacher_id = t.id
 WHERE t.role = 'teacher' OR EXISTS (SELECT 1 FROM worksheets w WHERE w.teacher_id = t.id);
