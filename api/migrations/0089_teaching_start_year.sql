-- #287: P1 asks for the academic year a teacher started teaching (民國學年度) and the years
-- spent away from teaching since, instead of a 0–2／3–9／10+ bracket. Answers stay in
-- teacher_preferences.answers (no new columns); this only adds the research columns.
--
-- research.teachers gains, from each teacher's latest preference version:
--   teaching_start_year, teaching_break_years  as answered (NULL until a start year is given)
--   experience_years  current academic year − start year − break years (first year = 0); the
--                     academic year turns on 1 August, Taipei time, so it updates by itself
--   exp_talis   0-5 / 6+                                    (OECD TALIS novice definition)
--   exp_vitae   0-3 / 4-7 / 8-15 / 16-23 / 24-30 / 31+     (Day et al., VITAE phases)
--   exp_10yr    0-10 / 11+
--   experience_legacy  the question-set-1 bracket while the teacher has not given a start year
-- (0088 is taken by the sentence-frame prompts, #272.) The bands match api/src/preferences.rs (exp_talis, exp_vitae, exp_10yr).
-- CREATE OR REPLACE keeps the view's grants (the research login's SELECT) and its first columns.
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
       CASE WHEN e.start_year IS NULL THEN e.legacy END AS experience_legacy
  FROM teachers t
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
