-- Sharing under a 公開名稱, and 大頭貼 (the platform owner's decisions after #313).
--
-- A post now shows either the teacher's 公開名稱 (a name she sets herself in 個人設定, e.g.
-- 「小林老師」) or 「一位老師」. The research id (代號) and 「{姓氏}老師」 are no longer offered: the
-- research id stays the research team's, and the 公開名稱 takes the place of the 姓氏.
-- One teacher, one card: the card shows her 公開名稱, her 大頭貼, what she put on it, and her works
-- shared under that name.

-- 公開名稱: 1–20 characters (the rules are in home::clean_public_name). A teacher who had set a
-- 姓氏 chose to be seen as 「{姓氏}老師」, so that is her 公開名稱 from now on.
ALTER TABLE teachers
    ADD COLUMN public_name TEXT,
    ADD CONSTRAINT teachers_public_name_check
        CHECK (public_name IS NULL OR char_length(btrim(public_name)) BETWEEN 1 AND 20);
UPDATE teachers SET public_name = btrim(surname) || '老師'
 WHERE COALESCE(btrim(surname), '') <> '';
-- `teachers.surname` is retired: never read or written from here on. It is not dropped yet, since
-- the old containers still read it for a moment while a deployment switches over.

-- Every teacher whose posts on the wall change how they are named is told once, in the bell.
ALTER TABLE notifications DROP CONSTRAINT notifications_kind_check;
ALTER TABLE notifications
    ADD CONSTRAINT notifications_kind_check
        CHECK (kind IN ('borrowed', 'sticker', 'reflection_due', 'core_revision_due',
                        'cards_launched', 'share_names_changed'));
INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
SELECT DISTINCT cp.teacher_id, 'share_names_changed',
       jsonb_build_object('public_name', t.public_name), 'share_names_changed'
  FROM community_posts cp
  JOIN teachers t ON t.id = cp.teacher_id
 WHERE cp.share_name IN ('code', 'surname') AND cp.shared_at IS NOT NULL
ON CONFLICT (teacher_id, dedupe_key) DO NOTHING;

-- The research record of what changed, one row per post (the teacher did not choose it: `migrated`).
INSERT INTO usage_logs (teacher_id, event, payload, worksheet_id)
SELECT cp.teacher_id, 'community_share_name_migrated',
       jsonb_build_object('post_id', cp.id, 'kind', cp.kind, 'from', cp.share_name,
                          'to', CASE WHEN t.public_name IS NOT NULL THEN 'name' ELSE 'anonymous' END,
                          'shared', cp.shared_at IS NOT NULL),
       cp.worksheet_id
  FROM community_posts cp
  JOIN teachers t ON t.id = cp.teacher_id
 WHERE cp.share_name IN ('code', 'surname');

-- 'name' (the 公開名稱) or 'anonymous'. A post under the research id or 「{姓氏}老師」 takes her
-- 公開名稱 when she has one, and becomes anonymous otherwise.
ALTER TABLE community_posts DROP CONSTRAINT community_posts_share_name_check;
UPDATE community_posts cp
   SET share_name = CASE WHEN t.public_name IS NOT NULL THEN 'name' ELSE 'anonymous' END
  FROM teachers t
 WHERE t.id = cp.teacher_id AND cp.share_name IN ('code', 'surname');
ALTER TABLE community_posts
    ADD CONSTRAINT community_posts_share_name_check
        CHECK (share_name IN ('name', 'anonymous'));

-- One card per teacher. The 「王老師」 card keeps its key (links to it still work); the research-id
-- cards go (their works are no longer shown under the research id).
DELETE FROM community_cards WHERE name_kind = 'code';
ALTER TABLE community_cards DROP CONSTRAINT community_cards_name_kind_check;
UPDATE community_cards SET name_kind = 'name' WHERE name_kind = 'surname';
ALTER TABLE community_cards
    ADD CONSTRAINT community_cards_name_kind_check CHECK (name_kind = 'name');

-- 大頭貼: one of the platform's own pictures (`avatar_preset`, an id the web app draws), or a
-- picture she uploads (`teacher_avatars`: re-encoded as a square JPEG, no EXIF). At most one is in
-- use: choosing a preset removes the upload, and an upload clears the preset. Google's picture is
-- never stored. Others see it on her card and next to her 公開名稱, never on an anonymous post;
-- the PI hiding the card's personal part hides it too.
ALTER TABLE teachers
    ADD COLUMN avatar_preset TEXT,
    ADD CONSTRAINT teachers_avatar_preset_check
        CHECK (avatar_preset IS NULL OR avatar_preset ~ '^[a-z][a-z0-9_]{0,31}$');
CREATE TABLE teacher_avatars (
    teacher_id   BIGINT PRIMARY KEY REFERENCES teachers (id),
    storage_key  TEXT NOT NULL,
    content_type TEXT NOT NULL DEFAULT 'image/jpeg',
    bytes        INT NOT NULL,
    sha256       TEXT NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
