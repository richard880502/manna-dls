-- 貼紙: a teacher gives one preset sticker to a colleague's shared worksheet (#259). Preset keys
-- only, no free text, so there is nothing to moderate. One per teacher per post (changing it
-- replaces the row). The author sees a count, never who gave it. To change the set, edit this
-- CHECK in a new migration, `api/src/community/stickers.rs` and `web/src/components/community/stickers.ts`.
CREATE TABLE community_stickers (
    id         BIGSERIAL PRIMARY KEY,
    post_id    BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    teacher_id BIGINT NOT NULL REFERENCES teachers (id),
    sticker    TEXT NOT NULL CHECK (sticker IN
        ('perfect_for_class', 'thank_you', 'students_loved_it', 'so_useful', 'clever_idea')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (post_id, teacher_id)
);
CREATE INDEX community_stickers_post_idx ON community_stickers (post_id);
