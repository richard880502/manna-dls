-- How many words a material's text has (sop::word_count), kept so the lists and cards need not
-- read the whole text (#154). Written with the text; rows from before this migration get it on
-- their first list read (as looks_like_worksheet did in 0016).
ALTER TABLE materials ADD COLUMN word_count INTEGER;
