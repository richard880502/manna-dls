-- Manna DLS: a teacher edits a 課堂活動 one part at a time (issue #351).
--
-- The 課堂活動 card lets the teacher rewrite one part — the 學習目標, the 課前準備, one 教學步驟 or
-- the 複習與評量 — and save it (`PUT /api/prep-sessions/:id/turns/:turn_id/plan`). The turn's
-- `result` then holds the edited plan; the model's own output stays in `ai_interactions`, so the
-- original is never lost, and every edit is kept as a `teacher_decisions` row.
--
-- `plan_edited_at` tells the SIOP 自我檢核 note that the plan changed after the check: it is set
-- with the first saved part and is NULL on every turn that was never edited.

ALTER TABLE prep_turns ADD COLUMN plan_edited_at timestamptz;
