-- Keep historical runs as they were. New runs get a deadline when they start.
ALTER TABLE lesson_runs ADD COLUMN auto_end_at timestamptz;

CREATE INDEX lesson_runs_open_deadline_idx ON lesson_runs (auto_end_at)
    WHERE ended_at IS NULL AND auto_end_at IS NOT NULL;
