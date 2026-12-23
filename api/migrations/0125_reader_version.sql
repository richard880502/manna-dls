-- Manna DLS: #643 — the reader of Word files now keeps underlined gaps. Which version read a
-- file (materials::docx::READER_VERSION) tells the platform's to be read again once.

ALTER TABLE materials ADD COLUMN reader_version SMALLINT NOT NULL DEFAULT 0;
