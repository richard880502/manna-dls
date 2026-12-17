-- Manna DLS: a queued job keeps the text model it was queued with (issue #614).
--
-- A prep turn's settings live only in memory (`turn_pins`): a job still queued when the server
-- restarts later runs with whatever model is active then, so a teacher's work can come back in
-- a different model than the one they asked for. The job now carries the settings it was made
-- with, and the dispatcher runs it inside them.
-- NULL: a job queued before this column; it runs with the settings in force when it starts.

ALTER TABLE ai_jobs ADD COLUMN ai_settings JSONB;
