-- A shared resource (docs/COMMUNITY.md「資源」) may point at one of its author's own lessons or
-- worksheets. Only resources link: a worksheet post IS the worksheet.
ALTER TABLE community_posts
    ADD COLUMN linked_lesson_id    BIGINT REFERENCES lessons (id),
    ADD COLUMN linked_worksheet_id BIGINT REFERENCES worksheets (id),
    ADD CONSTRAINT community_posts_link_check CHECK (
        num_nonnulls(linked_lesson_id, linked_worksheet_id) = 0
        OR (kind = 'resource' AND num_nonnulls(linked_lesson_id, linked_worksheet_id) = 1));
CREATE INDEX community_posts_linked_worksheet_idx ON community_posts (linked_worksheet_id)
    WHERE linked_worksheet_id IS NOT NULL;
CREATE INDEX community_posts_linked_lesson_idx ON community_posts (linked_lesson_id)
    WHERE linked_lesson_id IS NOT NULL;

-- A resource a teacher uses with her own worksheet: a live reference for the teacher only, never
-- copied into the worksheet, printed or exported, so it disappears when the resource is withdrawn
-- or hidden.
CREATE TABLE worksheet_resources (
    worksheet_id BIGINT NOT NULL REFERENCES worksheets (id),
    post_id      BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    -- NULL: the whole worksheet; otherwise the block it goes with.
    block_id     TEXT CHECK (char_length(block_id) <= 80),
    teacher_id   BIGINT NOT NULL REFERENCES teachers (id),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (worksheet_id, post_id));
CREATE INDEX worksheet_resources_post_idx ON worksheet_resources (post_id);
