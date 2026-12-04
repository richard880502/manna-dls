-- 關於我: the teacher's own labels (「高二英文」「學測作文」), at most four at a time. They are
-- the teacher's own words about her teaching and are shown only to her. Removing a tag is soft
-- (`removed_at`), so how the set changed over time stays as research data. "At most four active"
-- is enforced by the handler under a lock on the teacher's row (`teacher_tags::replace`).
CREATE TABLE teacher_tags (
    id          BIGSERIAL PRIMARY KEY,
    teacher_id  BIGINT NOT NULL REFERENCES teachers (id),
    label       TEXT NOT NULL CHECK (char_length(btrim(label)) BETWEEN 1 AND 12),
    position    INT NOT NULL CHECK (position >= 0),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    removed_at  TIMESTAMPTZ
);
-- One active tag per label and teacher; the active ones in their shown order.
CREATE UNIQUE INDEX teacher_tags_active_label_idx ON teacher_tags (teacher_id, label)
    WHERE removed_at IS NULL;
CREATE INDEX teacher_tags_active_idx ON teacher_tags (teacher_id, position)
    WHERE removed_at IS NULL;
