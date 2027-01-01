-- No free-form source material. Pending rows are inert even after expiry.
CREATE TABLE class_memory (
 id bigserial PRIMARY KEY,
 teacher_id bigint NOT NULL REFERENCES teachers ON DELETE CASCADE,
 class_id bigint NOT NULL REFERENCES classes ON DELETE CASCADE,
 material_id bigint NOT NULL REFERENCES materials ON DELETE CASCADE,
 version_id bigint REFERENCES worksheet_versions ON DELETE CASCADE,
 setting text NOT NULL,
 statement text NOT NULL CHECK (length(statement) BETWEEN 1 AND 120),
 occurred_at timestamptz NOT NULL,
 expires_at timestamptz NOT NULL DEFAULT (clock_timestamp()+interval '15 minutes'),
 confirmed_at timestamptz,
 stopped_at timestamptz,
 embedding vector,
 model text,
 UNIQUE (teacher_id,class_id,version_id,setting),
 UNIQUE (id,teacher_id,class_id,setting)
);
CREATE TABLE class_memory_scope (
 id bigserial PRIMARY KEY,
 memory_id bigint NOT NULL,
 teacher_id bigint NOT NULL,
 class_id bigint NOT NULL,
 setting text NOT NULL,
 material_id bigint REFERENCES materials ON DELETE CASCADE,
 valid_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 invalid_at timestamptz,
 replaced_by bigint REFERENCES class_memory_scope ON DELETE SET NULL,
 FOREIGN KEY(memory_id,teacher_id,class_id,setting)
 REFERENCES class_memory(id,teacher_id,class_id,setting) ON DELETE CASCADE
);
CREATE UNIQUE INDEX class_memory_current ON class_memory_scope
 (teacher_id,class_id,setting,coalesce(material_id,0)) WHERE invalid_at IS NULL;
CREATE TABLE class_memory_events (
 id bigserial PRIMARY KEY,
 teacher_id bigint NOT NULL REFERENCES teachers ON DELETE CASCADE,
 class_id bigint REFERENCES classes ON DELETE CASCADE,
 action text NOT NULL,
 details jsonb NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
-- What a teacher deleted, without its text, so the same worksheet version does not offer it again.
CREATE TABLE class_memory_dismissed (
 teacher_id bigint NOT NULL REFERENCES teachers ON DELETE CASCADE,
 class_id bigint NOT NULL REFERENCES classes ON DELETE CASCADE,
 version_id bigint NOT NULL REFERENCES worksheet_versions ON DELETE CASCADE,
 setting text NOT NULL,
 PRIMARY KEY (teacher_id,class_id,version_id,setting)
);
-- Archiving a class keeps its memories: they are unused until the class is restored.
CREATE FUNCTION purge_class_memory() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 DELETE FROM class_memory WHERE teacher_id=NEW.id;
 DELETE FROM class_memory_events WHERE teacher_id=NEW.id;
 DELETE FROM class_memory_dismissed WHERE teacher_id=NEW.id;
 RETURN NEW;
END $$;
CREATE TRIGGER erase_memory AFTER UPDATE OF deleted_at ON teachers
 FOR EACH ROW WHEN (NEW.deleted_at IS NOT NULL) EXECUTE FUNCTION purge_class_memory();

-- Resolve scopes before ranking. No fallback to a superseded version.
CREATE FUNCTION class_memory_candidates(t bigint,c bigint,m bigint)
RETURNS SETOF class_memory LANGUAGE sql STABLE AS $$
 SELECT DISTINCT ON (s.setting) a.*
 FROM class_memory_scope s JOIN class_memory a ON a.id=s.memory_id
 JOIN classes k ON k.id=s.class_id AND k.teacher_id=t AND k.archived_at IS NULL
 JOIN teachers u ON u.id=t AND u.deleted_at IS NULL
 WHERE s.teacher_id=t AND s.class_id=c AND s.invalid_at IS NULL
 AND a.confirmed_at IS NOT NULL AND a.stopped_at IS NULL
 AND (s.material_id=m OR s.material_id IS NULL)
 ORDER BY s.setting,s.material_id NULLS LAST
$$;
