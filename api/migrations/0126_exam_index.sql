-- Manna DLS: #643 — an index of the sentences and questions of the exam papers, so a search does
-- not read and cut every paper again. It only says which entries can match; the server's own
-- matching decides. Kept by `worksheet::exam_sentences`; separate from the semantic index
-- (material_chunks).

-- One row per platform material looked at. `label` NULL: not a paper, or no year.
CREATE TABLE exam_papers (
    material_id BIGINT PRIMARY KEY REFERENCES materials (id) ON DELETE CASCADE,
    label       TEXT,
    year        INT,
    ocr         BOOLEAN NOT NULL,
    words       TEXT[] NOT NULL,
    fingerprint TEXT NOT NULL,
    indexed_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A sentence of a passage (`first`, `last`: its 題組) or a question (`first`: its number).
CREATE TABLE exam_entries (
    material_id BIGINT NOT NULL REFERENCES exam_papers (material_id) ON DELETE CASCADE,
    seq         INT NOT NULL,
    question    BOOLEAN NOT NULL,
    text        TEXT NOT NULL,
    blank       BOOLEAN NOT NULL,
    first       INT,
    last        INT,
    words       TEXT[] NOT NULL,
    PRIMARY KEY (material_id, seq)
);

CREATE INDEX exam_entries_words ON exam_entries USING GIN (words);
