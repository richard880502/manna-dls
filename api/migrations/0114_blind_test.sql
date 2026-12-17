-- 模型盲測 (#615): a round compares several text models; each new prep session is assigned one.
CREATE TABLE blind_model_tests (
    id          BIGSERIAL PRIMARY KEY,
    actor_id    BIGINT NOT NULL REFERENCES teachers (id),
    settings    JSONB NOT NULL,            -- AiSettings::to_json of the candidate
    ok          BOOLEAN NOT NULL,
    latency_ms  INT,                       -- the plain call's, when ok
    message     TEXT,                      -- why it failed, when not ok
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE blind_rounds (
    id          BIGSERIAL PRIMARY KEY,
    started_by  BIGINT NOT NULL REFERENCES teachers (id),
    started_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    ended_by    BIGINT REFERENCES teachers (id),
    ended_at    TIMESTAMPTZ
);
-- At most one open round.
CREATE UNIQUE INDEX blind_rounds_one_open ON blind_rounds ((true)) WHERE ended_at IS NULL;

CREATE TABLE blind_round_models (
    id          BIGSERIAL PRIMARY KEY,
    round_id    BIGINT NOT NULL REFERENCES blind_rounds (id),
    position    INT NOT NULL,              -- order shown to the PI (0-based)
    settings    JSONB NOT NULL,            -- AiSettings::to_json, copied from the passing test
    provider    TEXT NOT NULL,             -- settings.provider, for grouping
    model       TEXT NOT NULL,             -- settings.model, for grouping
    weight      INT NOT NULL CHECK (weight BETWEEN 1 AND 100),
    test_id     BIGINT NOT NULL REFERENCES blind_model_tests (id),
    stopped_by  BIGINT REFERENCES teachers (id),
    stopped_at  TIMESTAMPTZ,
    UNIQUE (round_id, provider, model)
);

-- Which model a prep session got (one row per session in a round; sessions made outside a round have none).
CREATE TABLE prep_session_models (
    session_id  BIGINT PRIMARY KEY REFERENCES prep_sessions (id),
    round_id    BIGINT NOT NULL REFERENCES blind_rounds (id),
    model_id    BIGINT NOT NULL REFERENCES blind_round_models (id),
    teacher_id  BIGINT NOT NULL REFERENCES teachers (id),
    assigned_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX prep_session_models_teacher_idx ON prep_session_models (round_id, teacher_id, model_id);

-- Per turn: the compared model it ran with, or that it ran outside the comparison although its session has a model
-- (that model was stopped or the round ended: the platform's model was used).
ALTER TABLE prep_turns
    ADD COLUMN blind_model_id BIGINT REFERENCES blind_round_models (id),
    ADD COLUMN blind_excluded BOOLEAN NOT NULL DEFAULT false;

-- A started round and its models cannot change: only stopping a model or ending the round (once).
CREATE FUNCTION manna_blind_round_keep() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND OLD.ended_at IS NULL AND NEW.ended_at IS NOT NULL
       AND NEW.id = OLD.id AND NEW.started_by = OLD.started_by AND NEW.started_at = OLD.started_at THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a blind round only ends' USING ERRCODE = 'restrict_violation';
END
$$;
CREATE TRIGGER blind_rounds_keep BEFORE UPDATE OR DELETE ON blind_rounds
    FOR EACH ROW EXECUTE FUNCTION manna_blind_round_keep();
CREATE FUNCTION manna_blind_model_keep() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND OLD.stopped_at IS NULL AND NEW.stopped_at IS NOT NULL
       AND NEW.id = OLD.id AND NEW.round_id = OLD.round_id AND NEW.position = OLD.position
       AND NEW.settings = OLD.settings AND NEW.provider = OLD.provider AND NEW.model = OLD.model
       AND NEW.weight = OLD.weight AND NEW.test_id = OLD.test_id THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a blind round model only stops' USING ERRCODE = 'restrict_violation';
END
$$;
CREATE TRIGGER blind_round_models_keep BEFORE UPDATE OR DELETE ON blind_round_models
    FOR EACH ROW EXECUTE FUNCTION manna_blind_model_keep();
