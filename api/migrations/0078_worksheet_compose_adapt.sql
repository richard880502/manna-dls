-- 請 Manna 配合新課文調整: after composing, Manna revises the blocks one by one with the existing
-- 「改這一區」 proposals and applies each result on its own (docs/COMMUNITY.md).
ALTER TABLE worksheet_block_proposals
    ADD COLUMN origin TEXT NOT NULL DEFAULT 'teacher' CHECK (origin IN ('teacher', 'compose_adapt'));

CREATE TABLE worksheet_compose_adaptations (
    worksheet_id BIGINT PRIMARY KEY REFERENCES worksheets (id),
    teacher_id   BIGINT NOT NULL REFERENCES teachers (id),
    track        TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'done', 'cancelled')),
    total        INT NOT NULL CHECK (total > 0),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at  TIMESTAMPTZ);
