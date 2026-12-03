-- 組合學習單 (docs/COMMUNITY.md「挑大題合成」): a teacher ticks 大題 in several shared worksheets
-- and gets ONE private worksheet made of them.
--
-- worksheets.entry gains 'community_compose' (like 'community_remix', but made of blocks of
-- several worksheets).
ALTER TABLE worksheets DROP CONSTRAINT worksheets_entry_check;
ALTER TABLE worksheets ADD CONSTRAINT worksheets_entry_check
    CHECK (entry IN ('prep', 'lesson', 'direct', 'draft_review', 'community_remix',
                     'community_compose'));

-- Where a composed worksheet came from: one row per source worksheet, with how many of its blocks
-- were taken. `remixed_from` stays NULL for a composed sheet. Like a remix this is only read by
-- the composing teacher (as titles, while the source is still shared) and counted for the source
-- (its 改編 count), never listed: the source's owner sees no names. The source's rows are never
-- deleted (worksheets are soft-deleted), CASCADE only keeps the table consistent.
CREATE TABLE worksheet_compose_sources (
    worksheet_id BIGINT NOT NULL REFERENCES worksheets (id),
    source_id    BIGINT NOT NULL REFERENCES worksheets (id) ON DELETE CASCADE,
    blocks       INT NOT NULL CHECK (blocks > 0),
    -- The order the sources first appear in the composed worksheet (for 「改編自」).
    position     INT NOT NULL DEFAULT 0,
    PRIMARY KEY (worksheet_id, source_id)
);
-- Counting the composed sheets of a source.
CREATE INDEX worksheet_compose_sources_source_idx ON worksheet_compose_sources (source_id);
