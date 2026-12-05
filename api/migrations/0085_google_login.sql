-- Google sign-in and open registration (issue #267, docs/API.md「Google 登入」).
--
-- * identity_map finally holds something: the Google account (sub) as a SHA-256 hash, the
--   verified Email and an Email the PI assigned, both AES-256-GCM encrypted with IDENTITY_KEY.
--   The research reader still has no access to it (public schema, see 0065).
-- * teachers.disabled_at: a PI can disable an account; it keeps its content.
-- * login_tickets: the one-time ticket the Google callback leaves in an HttpOnly cookie for
--   POST /api/auth/google/finish and /register. Only the hash of the ticket is stored.

-- The sub is hashed without a key, so a lost or wrong IDENTITY_KEY never blocks sign-in.
ALTER TABLE identity_map
    ADD COLUMN google_sub_hash    TEXT UNIQUE,
    ADD COLUMN assigned_email_enc BYTEA,
    DROP COLUMN google_sub_enc,
    DROP COLUMN name_enc;

ALTER TABLE teachers ADD COLUMN disabled_at TIMESTAMPTZ;

CREATE TABLE login_tickets (
    id              BIGSERIAL PRIMARY KEY,
    token_hash      TEXT NOT NULL UNIQUE,
    kind            TEXT NOT NULL CHECK (kind IN ('login', 'register')),
    -- login: the account the ticket signs in to.
    teacher_id      BIGINT REFERENCES teachers (id),
    -- register: who the new account will belong to.
    google_sub_hash TEXT,
    email_enc       BYTEA,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ NOT NULL,
    used_at         TIMESTAMPTZ,
    CHECK (kind <> 'login' OR teacher_id IS NOT NULL),
    CHECK (kind <> 'register' OR (google_sub_hash IS NOT NULL AND email_enc IS NOT NULL))
);
CREATE INDEX login_tickets_expires_idx ON login_tickets (expires_at);
