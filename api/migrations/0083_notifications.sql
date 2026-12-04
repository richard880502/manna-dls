-- 通知 (issue #259): the 0001 `notifications` table was reserved and never written or read, so it
-- is reshaped in place. `state` ('pending') and `email_on` are dropped: nothing sends e-mail and
-- "read" is the one state a teacher sees, kept as `read_at`.
ALTER TABLE notifications
    DROP COLUMN state,
    DROP COLUMN email_on,
    -- What the bell needs to draw one line and link to the page: worksheet / unit / run ids and
    -- titles. Never who borrowed or gave a sticker: those teachers stay anonymous.
    ADD COLUMN payload    JSONB NOT NULL DEFAULT '{}',
    ADD COLUMN read_at    TIMESTAMPTZ,
    -- Makes writing idempotent: the same event (or the same due reminder) is stored once.
    ADD COLUMN dedupe_key TEXT,
    ADD CONSTRAINT notifications_kind_check
        CHECK (kind IN ('borrowed', 'sticker', 'reflection_due', 'core_revision_due'));

CREATE INDEX notifications_teacher_idx ON notifications (teacher_id, created_at DESC);
CREATE INDEX notifications_unread_idx ON notifications (teacher_id) WHERE read_at IS NULL;
-- A NULL key never collides, so a notification without a key is always stored.
ALTER TABLE notifications
    ADD CONSTRAINT notifications_dedupe_key UNIQUE (teacher_id, dedupe_key);
