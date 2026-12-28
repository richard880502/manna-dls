-- 分享學習單時可選教師歷程（issue #713）。作者按「分享／儲存設定」時，她勾選的內容照當時的文字
-- 留一份（之後改了單元想法、版本或紀錄，這一份不變）；接手教師的副本記得採用當時的來源、版本和
-- 可以打開的說明，以及第一次真的看到說明的時間。

-- One row per save that changed the choice. A version without items means she shares only the
-- worksheet again.
CREATE TABLE community_process_versions (
    id           BIGSERIAL PRIMARY KEY,
    worksheet_id BIGINT NOT NULL REFERENCES worksheets (id),
    version_no   INT NOT NULL CHECK (version_no > 0),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (worksheet_id, version_no)
);

-- ref names the record the text was copied from (`core:12:Q5`), the same from one version to the
-- next: what an earlier copy may still open is what the newest version still names. own: her own
-- words (「說明」); a reply of Manna or a version of the worksheet is not. parts:
-- [{"block_id": "b2" or null for the whole worksheet, "heading": text or null, "text": text}].
CREATE TABLE community_process_items (
    id          BIGSERIAL PRIMARY KEY,
    process_id  BIGINT NOT NULL REFERENCES community_process_versions (id),
    position    INT NOT NULL,
    ref         TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN
                  ('core', 'chat', 'version', 'bookmark', 'followup', 'reflection')),
    group_label TEXT NOT NULL,
    label       TEXT NOT NULL,
    own         BOOLEAN NOT NULL,
    parts       JSONB NOT NULL,
    UNIQUE (process_id, ref)
);

-- One row per 大題 of a copy made from another teacher's worksheet (拿來改 or 挑大題).
-- item_ids: what could be opened beside it at that moment; explained: one of them is her words.
-- Copies made before this table have no rows.
CREATE TABLE community_adoptions (
    id                BIGSERIAL PRIMARY KEY,
    teacher_id        BIGINT NOT NULL REFERENCES teachers (id),
    copy_id           BIGINT NOT NULL REFERENCES worksheets (id),
    block_id          TEXT NOT NULL,
    source_id         BIGINT NOT NULL REFERENCES worksheets (id),
    source_version_no INT NOT NULL,
    source_block_id   TEXT NOT NULL,
    process_id        BIGINT REFERENCES community_process_versions (id),
    item_ids          BIGINT[] NOT NULL DEFAULT '{}',
    explained         BOOLEAN NOT NULL DEFAULT FALSE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    first_opened_at   TIMESTAMPTZ,
    UNIQUE (copy_id, block_id),
    CHECK (first_opened_at IS NULL OR explained)
);
CREATE INDEX community_adoptions_source_idx ON community_adoptions (source_id);
CREATE INDEX community_adoptions_teacher_idx ON community_adoptions (teacher_id);

-- Research history (0064): never deleted; only the first opening is filled in later.
CREATE TRIGGER community_process_versions_keep_history
    BEFORE UPDATE OR DELETE ON community_process_versions FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER community_process_items_keep_history
    BEFORE UPDATE OR DELETE ON community_process_items FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history();
CREATE TRIGGER community_adoptions_keep_history
    BEFORE UPDATE OR DELETE ON community_adoptions FOR EACH ROW
    EXECUTE FUNCTION manna_keep_history('first_opened_at');
CREATE TRIGGER community_process_versions_no_truncate BEFORE TRUNCATE ON community_process_versions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER community_process_items_no_truncate BEFORE TRUNCATE ON community_process_items
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
CREATE TRIGGER community_adoptions_no_truncate BEFORE TRUNCATE ON community_adoptions
    FOR EACH STATEMENT EXECUTE FUNCTION manna_keep_history_whole();
