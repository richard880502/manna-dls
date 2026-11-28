-- Keep one union of active worksheet intervals per teacher and Taipei calendar day.
-- This makes overlapping browser tabs and retried requests idempotent.
CREATE TABLE worksheet_activity_days (
    teacher_id BIGINT NOT NULL REFERENCES teachers(id) ON DELETE CASCADE,
    day DATE NOT NULL,
    active_periods TSTZMULTIRANGE NOT NULL,
    PRIMARY KEY (teacher_id, day)
);

CREATE INDEX usage_logs_home_stats_idx ON usage_logs (teacher_id, created_at)
    WHERE event IN (
        'prep_turn_created', 'worksheet_created', 'worksheet_block_revise_started',
        'worksheet_exported', 'worksheet_bundle_exported', 'draft_review_check_started',
        'lesson_created'
    );
