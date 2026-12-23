-- 更新公告: what an administrator tells every teacher from inside the app. A published one is
-- written into each account's bell (`notifications`, kind 'announcement'); who has seen it is kept
-- apart, because reading the bell and seeing the announcement are not the same thing.
CREATE TABLE announcements (
    id           BIGSERIAL PRIMARY KEY,
    title        TEXT NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 60),
    body         TEXT NOT NULL CHECK (char_length(btrim(body)) BETWEEN 1 AND 2000),
    -- Also shown in a window the next time she opens the home page, not only in the bell.
    popup        BOOLEAN NOT NULL DEFAULT TRUE,
    created_by   BIGINT NOT NULL REFERENCES teachers (id),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL: a draft.
    published_at TIMESTAMPTZ,
    withdrawn_at TIMESTAMPTZ CHECK (withdrawn_at IS NULL OR published_at IS NOT NULL)
);

CREATE TABLE announcement_views (
    announcement_id BIGINT NOT NULL REFERENCES announcements (id) ON DELETE CASCADE,
    teacher_id      BIGINT NOT NULL REFERENCES teachers (id),
    seen_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (announcement_id, teacher_id)
);

ALTER TABLE notifications DROP CONSTRAINT notifications_kind_check;
ALTER TABLE notifications
    ADD CONSTRAINT notifications_kind_check
        CHECK (kind IN ('borrowed', 'sticker', 'reflection_due', 'core_revision_due',
                        'cards_launched', 'share_names_changed', 'worksheet_ready',
                        'announcement'));
