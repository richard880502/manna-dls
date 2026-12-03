-- ONE-WAY: after this migration the share state lives only in `community_posts`. A release from
-- before it reads the retired `worksheets.shared_at` / `share_name` and `worksheet_saves` and
-- ignores this table, so rolling back would bring back posts the PI hid or the teacher withdrew
-- since, and drop the new ones. Roll forward instead (docs/COMMUNITY.md「部署與回復」).
--
-- 社群 posts (docs/COMMUNITY.md): one table holds everything that is on the community wall, so
-- later features (comments, likes, follows) have one thing to point at. A post is either a
-- shared worksheet (`kind = 'worksheet'`, one per worksheet) or a 資源 that is not a worksheet
-- (`kind = 'resource'`: a video, an article, a picture with the teacher's own words).
--
-- The columns say how the owner is shown, never who the owner is:
--   share_name    'code' shows the research id, 'anonymous' shows 「一位老師」.
--   shared_at     NULL: not on the wall (a draft, or withdrawn). Unsharing keeps the row, so the
--                 note, links, pictures and saves come back when it is shared again.
--   hidden_at/by  the PI took it down: off the wall for everybody, and the owner cannot put it
--                 back (sharing or editing keeps `hidden_at`).
CREATE TABLE community_posts (
    id            BIGSERIAL PRIMARY KEY,
    teacher_id    BIGINT NOT NULL REFERENCES teachers (id),
    kind          TEXT NOT NULL CHECK (kind IN ('worksheet', 'resource')),
    worksheet_id  BIGINT UNIQUE REFERENCES worksheets (id),
    title         TEXT NOT NULL DEFAULT '',
    body          TEXT NOT NULL DEFAULT '' CHECK (char_length(body) <= 2000),
    share_name    TEXT CHECK (share_name IN ('code', 'anonymous')),
    allow_remix   BOOLEAN NOT NULL DEFAULT TRUE,
    shared_at     TIMESTAMPTZ,
    hidden_at     TIMESTAMPTZ,
    hidden_by     BIGINT REFERENCES teachers (id),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((kind = 'worksheet') = (worksheet_id IS NOT NULL)),
    CHECK ((shared_at IS NULL) = (share_name IS NULL))
);

-- The wall of each kind: shared, not hidden, newest first.
CREATE INDEX community_posts_wall_idx ON community_posts (kind, shared_at DESC, id DESC)
    WHERE shared_at IS NOT NULL AND hidden_at IS NULL;
-- A teacher's own posts.
CREATE INDEX community_posts_teacher_idx ON community_posts (teacher_id, kind, updated_at DESC);

CREATE TABLE community_post_links (
    id        BIGSERIAL PRIMARY KEY,
    post_id   BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    position  INT NOT NULL,
    url       TEXT NOT NULL,
    label     TEXT NOT NULL DEFAULT '',
    kind      TEXT NOT NULL DEFAULT 'other' CHECK (kind IN ('video', 'article', 'other'))
);
CREATE INDEX community_post_links_post_idx ON community_post_links (post_id, position);

-- Pictures: always re-encoded by the server (no metadata), stored under `community/`.
--   published  FALSE: uploaded while the owner's dialog is open, seen by nobody else. The
--              分享／儲存 that lists it sets it TRUE (and deletes the post's pictures it does not
--              list), so 取消 leaves the wall as it was. Others see a published picture only while
--              its post is on the wall. Unpublished ones older than a day are swept when the owner
--              next uploads or saves.
CREATE TABLE community_post_images (
    id            BIGSERIAL PRIMARY KEY,
    post_id       BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    position      INT NOT NULL,
    storage_key   TEXT NOT NULL,
    content_type  TEXT NOT NULL,
    bytes         INT NOT NULL,
    width         INT NOT NULL,
    height        INT NOT NULL,
    sha256        TEXT NOT NULL,
    published     BOOLEAN NOT NULL DEFAULT FALSE,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX community_post_images_post_idx ON community_post_images (post_id, position);

-- 我的收藏. A save outlives an unshare, so that sharing again brings it back.
CREATE TABLE community_saves (
    teacher_id  BIGINT NOT NULL REFERENCES teachers (id),
    post_id     BIGINT NOT NULL REFERENCES community_posts (id) ON DELETE CASCADE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (teacher_id, post_id)
);
CREATE INDEX community_saves_post_idx ON community_saves (post_id);

-- BACKFILL: the share state of today's worksheets moves into posts.
INSERT INTO community_posts
       (teacher_id, kind, worksheet_id, share_name, allow_remix, shared_at, created_at, updated_at)
SELECT w.teacher_id, 'worksheet', w.id, w.share_name, w.share_allow_remix, w.shared_at,
       w.shared_at, w.shared_at
  FROM worksheets w
 WHERE w.shared_at IS NOT NULL;

-- A worksheet that is not shared now but has been saved: a withdrawn post keeps its saves.
INSERT INTO community_posts (teacher_id, kind, worksheet_id, allow_remix)
SELECT w.teacher_id, 'worksheet', w.id, w.share_allow_remix
  FROM worksheets w
 WHERE w.shared_at IS NULL
   AND EXISTS (SELECT 1 FROM worksheet_saves s WHERE s.worksheet_id = w.id);

INSERT INTO community_saves (teacher_id, post_id, created_at)
SELECT s.teacher_id, p.id, s.created_at
  FROM worksheet_saves s
  JOIN community_posts p ON p.worksheet_id = s.worksheet_id;

-- RETIRED, NOT DROPPED: from now on the share state lives only in `community_posts`.
-- `worksheets.shared_at`, `worksheets.share_name`, `worksheets.share_allow_remix` (and its
-- constraint and index) and the table `worksheet_saves` stay in the database, unread and
-- unwritten by the code: the previous release is still serving for a moment while this one
-- starts. A later migration drops them. `worksheets.remixed_from` stays in use.
