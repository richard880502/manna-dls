-- What the pictures of a PDF show, so that a search finds them (docs/SEARCH.md「圖片內容」).
--
-- `materials.pictures`: NULL until the pages were looked at; then one `{"page", "text"}` per page
-- with pictures (`[]`: none). Written by api/src/materials/pictures.rs, never shown as the
-- material's text.
ALTER TABLE materials ADD COLUMN pictures JSONB;

-- A passage of the index is either a piece of the text (its offsets) or a page's pictures.
ALTER TABLE material_chunks
    ADD COLUMN picture TEXT,
    ALTER COLUMN start_char DROP NOT NULL,
    ALTER COLUMN char_len DROP NOT NULL,
    ADD CONSTRAINT material_chunks_source_check
        CHECK (num_nonnulls(picture, start_char) = 1 AND num_nonnulls(picture, char_len) = 1);
