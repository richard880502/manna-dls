-- Issue #313 A: 老師名片. A name a post is shown under (代號, or 「王老師」) links to a page that
-- lists what that teacher shares under the same name, and, on the 「王老師」 one only, what she
-- chose to tell the others about herself (docs/COMMUNITY.md「名片」).
--
-- One card per teacher and name: her 代號 posts and her 「王老師」 posts are two cards that never
-- point at each other, or the card would say that T-2026-001 is 王老師. Anonymous posts have no
-- card. A card is reached by `key`, a random code (122 random bits of a v4 uuid), never by the
-- teacher id or the research id, so cards cannot be walked by number. Cards are made when a
-- teacher first shares under that name (and when she opens 我的名片); this migration makes them
-- for the names already on posts.
CREATE TABLE community_cards (
    id          BIGSERIAL PRIMARY KEY,
    key         TEXT NOT NULL UNIQUE DEFAULT replace(gen_random_uuid()::text, '-', ''),
    teacher_id  BIGINT NOT NULL REFERENCES teachers (id),
    name_kind   TEXT NOT NULL CHECK (name_kind IN ('code', 'surname')),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (teacher_id, name_kind)
);

INSERT INTO community_cards (teacher_id, name_kind)
SELECT DISTINCT teacher_id, share_name FROM community_posts
 WHERE share_name IN ('code', 'surname')
ON CONFLICT (teacher_id, name_kind) DO NOTHING;

-- What a teacher shows on her 「王老師」 card. Nothing is shown until she turns it on, item by
-- item (`show_*`; a 「我的關鍵字」 by `teacher_tags.on_card`). The words are hers, typed in 我的名片;
-- like a post's 說明 they are shown only while both community switches are on and are kept when
-- they are off. `hidden_at`: the PI took the personal part of the card down (the works stay);
-- editing does not bring it back.
CREATE TABLE community_profiles (
    teacher_id   BIGINT PRIMARY KEY REFERENCES teachers (id),
    intro        TEXT NOT NULL DEFAULT '' CHECK (char_length(intro) <= 60),
    show_intro   BOOLEAN NOT NULL DEFAULT false,
    stage        TEXT NOT NULL DEFAULT '' CHECK (char_length(stage) <= 20),
    show_stage   BOOLEAN NOT NULL DEFAULT false,
    subject      TEXT NOT NULL DEFAULT '' CHECK (char_length(subject) <= 20),
    show_subject BOOLEAN NOT NULL DEFAULT false,
    -- A band of years (「4–7 年」) worked out from 開始任教學年度, never the year itself.
    show_years   BOOLEAN NOT NULL DEFAULT false,
    hidden_at    TIMESTAMPTZ,
    hidden_by    BIGINT REFERENCES teachers (id),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A 「我的關鍵字」 she put on her card. A tag that is kept when the set is saved keeps its row, so
-- this survives; a new tag starts off the card.
ALTER TABLE teacher_tags ADD COLUMN on_card BOOLEAN NOT NULL DEFAULT false;

-- 回報 of a card's personal part (the works are reported as posts). Like community_reports: the
-- note is for the PI only, one report per teacher and card, never removed automatically.
CREATE TABLE community_card_reports (
    id           BIGSERIAL PRIMARY KEY,
    -- The card's owner: only her 「王老師」 card has a personal part.
    teacher_id   BIGINT NOT NULL REFERENCES teachers (id),
    reporter_id  BIGINT NOT NULL REFERENCES teachers (id),
    note         TEXT NOT NULL DEFAULT '' CHECK (char_length(note) <= 300),
    status       TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'hidden', 'dismissed')),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    resolved_at  TIMESTAMPTZ,
    resolved_by  BIGINT REFERENCES teachers (id),
    UNIQUE (teacher_id, reporter_id)
);
CREATE INDEX community_card_reports_open_idx ON community_card_reports (teacher_id)
    WHERE status = 'open';
CREATE INDEX community_card_reports_reporter_idx ON community_card_reports (reporter_id, created_at);

-- Decision 2 of #313: what is already shared shows on the cards from now on, so every teacher who
-- has a post on the wall under her 代號 or as 「王老師」 is told once, in the bell.
ALTER TABLE notifications DROP CONSTRAINT notifications_kind_check;
ALTER TABLE notifications
    ADD CONSTRAINT notifications_kind_check
        CHECK (kind IN ('borrowed', 'sticker', 'reflection_due', 'core_revision_due',
                        'cards_launched'));

INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
SELECT DISTINCT cp.teacher_id, 'cards_launched', '{}'::jsonb, 'cards_launched'
  FROM community_posts cp
  JOIN teachers t ON t.id = cp.teacher_id
  LEFT JOIN worksheets w ON w.id = cp.worksheet_id
 WHERE cp.shared_at IS NOT NULL AND cp.hidden_at IS NULL
   AND (cp.kind = 'resource' OR w.deleted_at IS NULL)
   AND (cp.share_name = 'code'
        OR (cp.share_name = 'surname' AND COALESCE(btrim(t.surname), '') <> ''))
ON CONFLICT (teacher_id, dedupe_key) DO NOTHING;
