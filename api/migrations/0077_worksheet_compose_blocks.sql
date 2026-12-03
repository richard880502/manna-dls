-- Where each block of a composed worksheet came from (「來源：…」 under the block), and whether
-- Manna still has to adapt it to the new passage. Sheets composed before this have no rows and
-- keep only the worksheet-level 「改編自」.
CREATE TABLE worksheet_compose_blocks (
    worksheet_id      BIGINT NOT NULL REFERENCES worksheets (id),
    -- The block's id in the composed worksheet (b1…bN).
    block_id          TEXT NOT NULL,
    position          INT NOT NULL,
    source_id         BIGINT NOT NULL REFERENCES worksheets (id) ON DELETE CASCADE,
    source_block_id   TEXT NOT NULL,
    -- NULL: taken as is.
    adapt             TEXT CHECK (adapt IN ('pending', 'started', 'skipped')),
    adapt_proposal_id BIGINT REFERENCES worksheet_block_proposals (id),
    PRIMARY KEY (worksheet_id, block_id));
CREATE INDEX worksheet_compose_blocks_source_idx ON worksheet_compose_blocks (source_id);

-- How the composing teacher reached each source. NULL for sheets composed before this.
ALTER TABLE worksheet_compose_sources
    ADD COLUMN origin TEXT CHECK (origin IN ('wall', 'saved', 'own'));
