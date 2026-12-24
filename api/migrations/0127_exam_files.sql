-- Which platform materials are exam files (#676): the paper itself, or a file about it (評分原則,
-- 答案, ...), and which belongs to which. Filled and kept up to date by materials/exam_files.rs.

-- One row per platform material, papers or not, so that nothing is read again until it changes.
-- No foreign key to materials: a deleted material must leave its row behind for the next sync to
-- find, because removing a 考試說明 hands its papers back to the one before it.
CREATE TABLE exam_files (
    material_id BIGINT PRIMARY KEY,
    paper       BOOLEAN NOT NULL,
    fingerprint TEXT NOT NULL,
    -- 學測 | 統測 | 統測外語群; NULL when the names do not say.
    exam        TEXT,
    year        INT,
    sample      BOOLEAN NOT NULL,
    since       BOOLEAN NOT NULL,
    -- What kinds of file about an exam this is (empty: none), and the label of each.
    kinds       TEXT[] NOT NULL,
    labels      TEXT[] NOT NULL
);

CREATE TABLE exam_references (
    paper_id     BIGINT NOT NULL REFERENCES exam_files (material_id) ON DELETE CASCADE,
    reference_id BIGINT NOT NULL REFERENCES exam_files (material_id) ON DELETE CASCADE,
    kind         TEXT NOT NULL CHECK (kind IN ('scoring', 'guide', 'features', 'answers', 'analysis')),
    label        TEXT NOT NULL,
    PRIMARY KEY (paper_id, reference_id, kind)
);

-- The 大題 a lesson uses of its material (NULL: the whole material).
ALTER TABLE lesson_sop_versions ADD COLUMN material_paragraph_ids TEXT[];
