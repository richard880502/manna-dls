-- Issue #281: a teacher may share a worksheet or a resource as 「{姓氏}老師」 (王老師), besides her
-- research id (代號) or 「一位老師」 (匿名).
--
-- 姓氏: typed by the teacher in her account menu (or when she finishes registering), only so that
-- she can share as 「王老師」. It shows on a post only while that post's share_name is 'surname',
-- which she picks herself each time she shares; cleared, such posts show 「一位老師」. It is not
-- in notifications, research views or exports (research.teachers selects its columns by name and
-- does not select it). The 稱呼 (display_name) stays hers alone.
ALTER TABLE teachers
    ADD COLUMN surname TEXT,
    ADD CONSTRAINT teachers_surname_check
        CHECK (surname IS NULL OR char_length(btrim(surname)) BETWEEN 1 AND 10);

-- share_name: 'code' shows the research id, 'anonymous' 「一位老師」, 'surname' 「{姓氏}老師」.
ALTER TABLE community_posts DROP CONSTRAINT IF EXISTS community_posts_share_name_check;
ALTER TABLE community_posts
    ADD CONSTRAINT community_posts_share_name_check
        CHECK (share_name IN ('code', 'anonymous', 'surname'));
