-- Long-lived API keys for downstream/system integrations — an alternative to
-- the short-lived JWT for machine callers. Only the SHA-256 hash is stored;
-- the raw key (mrk_<hex>) is shown exactly once at generation time.

CREATE TABLE API_KEY (
    key_id        BIGSERIAL PRIMARY KEY,
    user_id       BIGINT NOT NULL REFERENCES USER_MASTER(user_id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    key_prefix    TEXT NOT NULL,             -- first 12 chars, for display ("mrk_ab12cd34…")
    key_hash      TEXT NOT NULL UNIQUE,      -- hex(sha256(raw key))
    created_at    TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    last_used_at  TEXT,
    revoked       BIGINT NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1))
);

CREATE INDEX idx_api_key_hash ON API_KEY(key_hash) WHERE revoked = 0;
CREATE INDEX idx_api_key_user ON API_KEY(user_id);
