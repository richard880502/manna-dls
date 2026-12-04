-- #259 teacher home: the name the home page greets a teacher by, and the research view that keeps
-- the two numbers the home page no longer shows (AI tokens, foreground work time).

-- 稱呼: typed by the teacher, shown only to her (the greeting and her own account menu). It never
-- leaves her account: not in the community, notifications, research views or exports.
ALTER TABLE teachers
    ADD COLUMN display_name TEXT,
    ADD CONSTRAINT teachers_display_name_check
        CHECK (display_name IS NULL OR char_length(btrim(display_name)) BETWEEN 1 AND 20);

-- Per teacher: model tokens as the provider reported them (the same rows the old home statistics
-- summed: finished calls, not the admin model test) and the seconds a worksheet page was in use.
-- research.teachers lists the same accounts; display_name is deliberately not selected.
CREATE VIEW research.teacher_usage AS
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
         WHERE status <> 'pending' AND module <> 'admin_model_test'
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

-- The read-only research login (README, "研究儀表板") is checked at start-up for SELECT on every
-- view in the research schema, so a new view is granted to it where the role exists.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.teacher_usage TO manna_research;
    END IF;
END $$;
