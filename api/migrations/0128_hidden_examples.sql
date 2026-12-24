-- Corpus example sentences (#674) a knowledge-base manager hid. The sentences themselves are
-- bundled with the server; only what is hidden is stored, with its text for the list.
CREATE TABLE hidden_examples (
    key        TEXT PRIMARY KEY,
    text       TEXT NOT NULL,
    hidden_by  BIGINT REFERENCES teachers ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
