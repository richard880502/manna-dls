-- One row per submission of a creating request (the web's Idempotency-Key): when the answer is
-- lost on the way and she presses again, the first answer is given back instead of making a
-- second copy. status is NULL while the first one is still being worked on. Kept for a day.
CREATE TABLE submissions (
    teacher_id BIGINT NOT NULL REFERENCES teachers (id) ON DELETE CASCADE,
    path       TEXT NOT NULL,
    key        TEXT NOT NULL,
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    status     SMALLINT,
    body       BYTEA,
    PRIMARY KEY (teacher_id, path, key)
);

-- Old rows are swept by age.
CREATE INDEX submissions_started_at ON submissions (started_at);
