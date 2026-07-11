-- Validation engine persistence + seed rules for the three sample feeds.

CREATE TABLE VALIDATION_RUN (
    run_id            BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    started_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    completed_at      TEXT,
    duration_ms       BIGINT,
    overall_status    TEXT NOT NULL CHECK (overall_status IN ('PASSED','WARNING','FAILED','RUNNING')),
    total_records     BIGINT NOT NULL DEFAULT 0,
    passed_records    BIGINT NOT NULL DEFAULT 0,
    failed_records    BIGINT NOT NULL DEFAULT 0,
    warning_records   BIGINT NOT NULL DEFAULT 0,
    error_count       BIGINT NOT NULL DEFAULT 0,
    warning_count     BIGINT NOT NULL DEFAULT 0,
    executed_by       TEXT NOT NULL
);

CREATE INDEX idx_validation_run_feed ON VALIDATION_RUN(feed_id, started_at DESC);

CREATE TABLE VALIDATION_FINDING (
    finding_id        BIGSERIAL PRIMARY KEY,
    run_id            BIGINT NOT NULL REFERENCES VALIDATION_RUN(run_id) ON DELETE CASCADE,
    feed_id           TEXT NOT NULL,
    source_row_number BIGINT,
    schema_id         BIGINT REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    source_column     TEXT,
    target_column     TEXT,
    rule_id           BIGINT REFERENCES VALIDATION_RULE_CONFIG(rule_id),
    rule_name         TEXT NOT NULL,
    severity          TEXT NOT NULL CHECK (severity IN ('ERROR','WARNING')),
    message           TEXT NOT NULL
);

CREATE INDEX idx_validation_finding_run ON VALIDATION_FINDING(run_id);
CREATE INDEX idx_validation_finding_severity ON VALIDATION_FINDING(run_id, severity);

-- (Seed validation rules removed — feeds are no longer seeded by default.
--  Add rules via Configurations → Validation rules or via scripts/setup-feed.sh.)
