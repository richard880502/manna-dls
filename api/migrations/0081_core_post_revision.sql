-- 單元教完後的 CoRe 修訂（issue #259）。修訂是一個 phase = 'post' 的 core_versions，內容從教學前的
-- 版本複製而來；教學前的版本不會被改動。

-- 修訂完成時老師寫的一句話（「這次你多想到了什麼？」）。headline_skipped：NULL 沒問過、
-- true 略過、false 有寫。
ALTER TABLE core_versions
    ADD COLUMN headline         TEXT NOT NULL DEFAULT '' CHECK (char_length(headline) <= 80),
    ADD COLUMN headline_skipped BOOLEAN;

-- 修訂版的學習重點對應到哪一個教學前的學習重點（改動比對用）；新增的重點為 NULL。
ALTER TABLE core_focuses ADD COLUMN copied_from_id BIGINT REFERENCES core_focuses (id);

-- 老師勾選「這個想法來自這次上課」：修訂的某一題 ↔ 一則課堂書籤。取消勾選只寫 removed_at，
-- 勾選與取消兩個動作都留作研究資料。
CREATE TABLE core_revision_links (
    id               BIGSERIAL PRIMARY KEY,
    core_version_id  BIGINT NOT NULL REFERENCES core_versions (id),
    core_focus_id    BIGINT NOT NULL REFERENCES core_focuses (id),
    question_id      TEXT NOT NULL CHECK (question_id IN ('Q1','Q2','Q3','Q4','Q5','Q6','Q7','Q8')),
    record_event_id  BIGINT NOT NULL REFERENCES record_events (id),
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    removed_at       TIMESTAMPTZ
);
CREATE UNIQUE INDEX core_revision_links_active_idx
    ON core_revision_links (core_focus_id, question_id, record_event_id) WHERE removed_at IS NULL;
CREATE INDEX core_revision_links_version_idx ON core_revision_links (core_version_id);

-- 修訂完成時，每個學習重點 × 題目的新增／刪除字數（逐字比對，演算法在應用程式裡）。
CREATE TABLE core_revision_cells (
    core_version_id BIGINT NOT NULL REFERENCES core_versions (id),
    core_focus_id   BIGINT NOT NULL REFERENCES core_focuses (id),
    question_id     TEXT NOT NULL CHECK (question_id IN ('Q1','Q2','Q3','Q4','Q5','Q6','Q7','Q8')),
    added_chars     INT NOT NULL CHECK (added_chars >= 0),
    removed_chars   INT NOT NULL CHECK (removed_chars >= 0),
    PRIMARY KEY (core_version_id, core_focus_id, question_id)
);

CREATE VIEW research.core_revisions AS
SELECT u.teacher_id, u.id AS unit_id, u.title AS unit_title,
       v.id AS core_version_id, v.version_no, v.copied_from_id AS source_version_id,
       v.created_at AS started_at, v.completed_at, v.headline, v.headline_skipped,
       f.id AS core_focus_id, f.position AS focus_position, f.copied_from_id AS pre_focus_id,
       c.question_id,
       COALESCE(pre.answer, '') AS pre_answer, COALESCE(post.answer, '') AS post_answer,
       c.added_chars, c.removed_chars,
       COALESCE((SELECT array_agg(l.record_event_id ORDER BY l.created_at, l.id)
                   FROM core_revision_links l
                  WHERE l.core_focus_id = f.id AND l.question_id = c.question_id
                    AND l.removed_at IS NULL), '{}') AS linked_event_ids,
       COALESCE((SELECT jsonb_agg(jsonb_build_object('record_event_id', l.record_event_id,
                                                      'created_at', l.created_at,
                                                      'removed_at', l.removed_at)
                                  ORDER BY l.created_at, l.id)
                   FROM core_revision_links l
                  WHERE l.core_focus_id = f.id AND l.question_id = c.question_id), '[]') AS link_history
  FROM core_revision_cells c
  JOIN core_versions v ON v.id = c.core_version_id
  JOIN units u ON u.id = v.unit_id
  JOIN core_focuses f ON f.id = c.core_focus_id
  LEFT JOIN core_responses post ON post.core_focus_id = f.id AND post.question_id = c.question_id
  LEFT JOIN core_responses pre ON pre.core_focus_id = f.copied_from_id AND pre.question_id = c.question_id;

INSERT INTO scaffolds (scaffold_code, version, name, category, process_stage,
                       professional_task, support_form, support_provider, use_level, adaptation_rule, evidence) VALUES
('SC-CORE-REVISE', 1, '教完後修訂單元想法', 'evidence_based_reflection',
 '單元教完後，回頭修訂教學前寫的 CoRe',
 '教師想把教學中看到的學生表現，帶回下一次教這個單元的想法',
 '教學前的答案與可改寫的答案並排，列出課堂書籤供對照；修訂完成後老師用一句話寫下新想到的事',
 'teacher', 'individual', '勾選課堂書籤、寫一句話都是選填，改多少由老師決定',
 'core_versions（phase = post）、core_revision_links、core_revision_cells');

-- The research dashboard's read-only login (README「研究 API」) must be able to read every view in
-- the schema, or it refuses to start. The role is created by the database administrator, so the
-- grant only applies where it already exists; elsewhere it is granted when the role is created.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'manna_research') THEN
        GRANT SELECT ON research.core_revisions TO manna_research;
    END IF;
END
$$;
