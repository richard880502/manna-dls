-- 用對話修改: a 備課對話 opened for a worksheet made outside one (逐步設計, 初稿檢核, …). The
-- worksheet joins the conversation (`worksheets.prep_session_id`), and the conversation keeps
-- which worksheet it was opened for: its pane shows that worksheet before any turn made one, and a
-- chat turn without a worksheet of its own changes it. One live conversation per worksheet.
ALTER TABLE prep_sessions
    ADD COLUMN source_worksheet_id BIGINT REFERENCES worksheets (id) ON DELETE SET NULL;
CREATE UNIQUE INDEX prep_sessions_source_worksheet ON prep_sessions (source_worksheet_id)
    WHERE source_worksheet_id IS NOT NULL AND deleted_at IS NULL;
