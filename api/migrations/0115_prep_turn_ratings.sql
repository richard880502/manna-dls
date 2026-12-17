-- 滿意度調查 (#616): one row per rated result; shown_at is when the question was first shown (the answer rate).
CREATE TABLE prep_turn_ratings (
    turn_id              BIGINT PRIMARY KEY REFERENCES prep_turns (id),
    teacher_id           BIGINT NOT NULL REFERENCES teachers (id),
    score                SMALLINT CHECK (score BETWEEN 1 AND 5),
    reasons              TEXT[] NOT NULL DEFAULT '{}' CHECK (reasons <@ ARRAY[
                             'difficulty', 'wrong_content', 'off_text', 'not_as_asked', 'format', 'too_slow']::TEXT[]),
    comment              TEXT CHECK (char_length(comment) <= 500),
    -- The worksheet's latest version_no when the score was last saved (NULL for a 課堂活動): rated as made, or after edits.
    worksheet_version_no INT,
    shown_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    skipped_at           TIMESTAMPTZ,
    rated_at             TIMESTAMPTZ,      -- first time a score was saved
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX prep_turn_ratings_teacher_idx ON prep_turn_ratings (teacher_id);
