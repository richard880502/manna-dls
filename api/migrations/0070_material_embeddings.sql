-- Semantic search over the platform's teaching materials (docs/SEARCH.md「語意搜尋」).
--
-- * Only platform materials (scope 'platform', purpose 'material') are embedded; a teacher's
--   own materials are never sent to the embedding provider. The indexing job
--   (api/src/material_embeddings.rs) enforces that, and deletes the rows of a material that
--   stops qualifying.
-- * A material is cut into chunks of about 600 characters; one vector per chunk. Search takes
--   each material's best chunk. `start_char` / `char_len` are character offsets into
--   `materials.text`, so the best passage can be shown without storing it twice.
-- * No vector index: the table holds a few thousand rows at most (≈85 long platform
--   documents, ≈1.5k chunks), so an exact scan takes milliseconds and cannot miss a chunk
--   the way an approximate index can after filtering. Add one if the library grows by
--   orders of magnitude.
-- * The column is an untyped `vector` (as in knowledge_embeddings) so a model of another size
--   can replace the old one without a migration; search only reads rows of the configured
--   model and dimensions.
-- * `material_embedding_state` says what each material was last indexed with. A material is
--   current when model, dimensions and `content_hash` (recipe version, title, category,
--   text) all match; the others are rebuilt (all chunks at once, in one transaction).
--   A material whose text yields no chunk still has a state row, so it is not retried.

CREATE TABLE material_chunks (
    material_id  BIGINT NOT NULL REFERENCES materials (id) ON DELETE CASCADE,
    seq          INT NOT NULL,
    start_char   INT NOT NULL CHECK (start_char >= 0),
    char_len     INT NOT NULL CHECK (char_len > 0),
    model        TEXT NOT NULL,
    dims         INT NOT NULL CHECK (dims > 0),
    embedding    vector NOT NULL,
    PRIMARY KEY (material_id, seq),
    CHECK (vector_dims(embedding) = dims)
);

CREATE TABLE material_embedding_state (
    material_id   BIGINT PRIMARY KEY REFERENCES materials (id) ON DELETE CASCADE,
    model         TEXT NOT NULL,
    dims          INT NOT NULL CHECK (dims > 0),
    content_hash  TEXT NOT NULL,
    chunk_count   INT NOT NULL CHECK (chunk_count >= 0),
    embedded_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- One indexing run covers either the knowledge base or the materials; the admin page's
-- knowledge-base status reads only the first kind. For materials, `total` and `embedded`
-- count materials, not chunks. 'edit' is a run started by a change to a platform material.
ALTER TABLE embedding_jobs
    ADD COLUMN target TEXT NOT NULL DEFAULT 'knowledge'
        CHECK (target IN ('knowledge', 'materials'));
ALTER TABLE embedding_jobs DROP CONSTRAINT embedding_jobs_trigger_check;
ALTER TABLE embedding_jobs ADD CONSTRAINT embedding_jobs_trigger_check
    CHECK (trigger IN ('import', 'manual', 'startup', 'edit'));
