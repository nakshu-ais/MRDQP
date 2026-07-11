-- Generic target storage with per-schema SQL views projecting columns out of the JSON payload.
-- Resolves §9 #3 decision: EAV-style physical storage, but every TARGET_SCHEMA_CONFIG row gets
-- a typed view that downstream code (and the /api/data/query endpoint) can hit directly.

CREATE TABLE TARGET_RECORD (
    target_record_id     BIGSERIAL PRIMARY KEY,
    feed_id              TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    parent_feed_id       TEXT,
    schema_id            BIGINT NOT NULL REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    target_schema        TEXT NOT NULL,
    target_table         TEXT NOT NULL,
    source_system        TEXT NOT NULL,
    feed_type            TEXT NOT NULL,
    business_date        TEXT NOT NULL,
    source_file_name     TEXT NOT NULL,
    source_row_number    BIGINT NOT NULL,
    primary_key_value    TEXT,
    target_payload       TEXT NOT NULL,
    upload_timestamp     TEXT NOT NULL,
    load_timestamp       TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    active_flag          BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    reverted_flag        BIGINT NOT NULL DEFAULT 0 CHECK (reverted_flag IN (0, 1)),
    reverted_at          TEXT,
    reverted_by          TEXT,
    record_version       BIGINT NOT NULL DEFAULT 1
);

CREATE INDEX idx_target_record_lookup
    ON TARGET_RECORD(target_schema, target_table, active_flag);
CREATE INDEX idx_target_record_feed
    ON TARGET_RECORD(feed_id);
CREATE INDEX idx_target_record_schema
    ON TARGET_RECORD(schema_id, active_flag);
CREATE INDEX idx_target_record_business_date
    ON TARGET_RECORD(business_date);
CREATE INDEX idx_target_record_pk
    ON TARGET_RECORD(target_schema, target_table, primary_key_value, active_flag);
