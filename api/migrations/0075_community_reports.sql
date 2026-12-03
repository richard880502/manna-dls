-- 回報 (docs/COMMUNITY.md): a teacher tells the PI a post on the wall has a broken link, is
-- inappropriate or breaks copyright. Nothing is hidden automatically; the PI decides. The note
-- is read by the PI only, never by the author or other teachers, and never logged as an event.
CREATE TABLE community_reports (
    id          BIGSERIAL PRIMARY KEY,
    post_id     BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    reporter_id BIGINT NOT NULL REFERENCES teachers (id),
    reason      TEXT NOT NULL CHECK (reason IN ('broken_link', 'inappropriate', 'copyright')),
    note        TEXT NOT NULL DEFAULT '' CHECK (char_length(note) <= 300),
    status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'hidden', 'dismissed')),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    resolved_at TIMESTAMPTZ,
    resolved_by BIGINT REFERENCES teachers (id),
    CHECK ((status = 'open') = (resolved_at IS NULL)),
    -- One report per teacher and post.
    UNIQUE (post_id, reporter_id));
CREATE INDEX community_reports_open_idx ON community_reports (post_id) WHERE status = 'open';
CREATE INDEX community_reports_reporter_idx ON community_reports (reporter_id, created_at DESC);
