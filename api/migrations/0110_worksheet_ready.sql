-- Manna DLS: 「學習單做好了」 in the bell for a worksheet the teacher left while it was being made (issue #547).

ALTER TABLE notifications DROP CONSTRAINT notifications_kind_check;
ALTER TABLE notifications
    ADD CONSTRAINT notifications_kind_check
        CHECK (kind IN ('borrowed', 'sticker', 'reflection_due', 'core_revision_due',
                        'cards_launched', 'share_names_changed', 'worksheet_ready'));

-- The page's estimate of how long a worksheet takes reads the last 30 generations on every poll.
CREATE INDEX usage_logs_worksheet_generated_idx ON usage_logs (created_at DESC)
    WHERE event = 'worksheet_generated';
