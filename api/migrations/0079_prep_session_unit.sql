-- The unit a 備課對話 is about (picked on the home page or in 更多設定, optional): worksheets made
-- in it are designed with that unit's 單元想法 (CoRe).
ALTER TABLE prep_sessions ADD COLUMN unit_id BIGINT REFERENCES units (id) ON DELETE SET NULL;
