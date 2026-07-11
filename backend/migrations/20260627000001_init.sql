-- Market Risk Platform — Phase 1 schema (SPEC §5). Postgres dialect.
--
-- Design choices for the SQLite → Postgres port:
--   • BIGSERIAL for surrogate PKs (drop-in for SQLite's INTEGER PRIMARY KEY auto-increment)
--   • Timestamps stay TEXT so all existing FromRow types (which use `String`) still work.
--     Default value: to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
--   • CHECK ... IN (0,1) kept as-is — Postgres supports it identically to SQLite.
--   • JSON payloads stay TEXT (not JSONB) for parity with the existing serialize/deserialize path.

-- ---------------------------------------------------------------------------
-- User / role tables
-- ---------------------------------------------------------------------------

CREATE TABLE USER_MASTER (
    user_id           BIGSERIAL PRIMARY KEY,
    username          TEXT NOT NULL UNIQUE,
    email             TEXT NOT NULL UNIQUE,
    password_hash     TEXT NOT NULL,
    display_name      TEXT,
    is_active         BIGINT NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    failed_attempts   BIGINT NOT NULL DEFAULT 0,
    locked_until      TEXT,
    last_login_at     TEXT,
    password_changed_at TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_by        TEXT,
    updated_at        TEXT
);

CREATE TABLE ROLE_MASTER (
    role_id           BIGSERIAL PRIMARY KEY,
    role_name         TEXT NOT NULL UNIQUE,
    description       TEXT,
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
);

CREATE TABLE USER_ROLE (
    user_id           BIGINT NOT NULL REFERENCES USER_MASTER(user_id) ON DELETE CASCADE,
    role_id           BIGINT NOT NULL REFERENCES ROLE_MASTER(role_id) ON DELETE CASCADE,
    granted_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    granted_by        TEXT,
    PRIMARY KEY (user_id, role_id)
);

-- ---------------------------------------------------------------------------
-- Config tables  (admin-editable, drive behavior without code changes)
-- ---------------------------------------------------------------------------

CREATE TABLE FEED_TYPE_CONFIG (
    feed_config_id          BIGSERIAL PRIMARY KEY,
    source_system           TEXT NOT NULL,
    feed_type               TEXT NOT NULL,
    file_format             TEXT NOT NULL CHECK (file_format IN ('CSV', 'XLSX', 'TSV', 'PIPE')),
    delimiter               TEXT,
    header_row_number       BIGINT NOT NULL DEFAULT 1,
    naming_pattern          TEXT,
    max_file_size_bytes     BIGINT,
    max_record_count        BIGINT,
    duplicate_load_mode     TEXT NOT NULL DEFAULT 'STRICT' CHECK (duplicate_load_mode IN ('STRICT', 'FLEXIBLE')),
    allow_reload            BIGINT NOT NULL DEFAULT 1 CHECK (allow_reload IN (0, 1)),
    allow_feed_id_reuse     BIGINT NOT NULL DEFAULT 0 CHECK (allow_feed_id_reuse IN (0, 1)),
    retention_days          BIGINT NOT NULL DEFAULT 90,
    downstream_consumption  BIGINT NOT NULL DEFAULT 1 CHECK (downstream_consumption IN (0, 1)),
    active_flag             BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    created_at              TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_by              TEXT,
    updated_at              TEXT,
    updated_by              TEXT,
    UNIQUE (source_system, feed_type)
);

CREATE TABLE TARGET_SCHEMA_CONFIG (
    schema_id         BIGSERIAL PRIMARY KEY,
    source_system     TEXT NOT NULL,
    feed_type         TEXT NOT NULL,
    target_schema     TEXT NOT NULL,
    target_table      TEXT NOT NULL,
    load_sequence     BIGINT NOT NULL DEFAULT 1,
    active_flag       BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    effective_date    TEXT NOT NULL,
    expiry_date       TEXT,
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_by        TEXT,
    FOREIGN KEY (source_system, feed_type) REFERENCES FEED_TYPE_CONFIG(source_system, feed_type),
    UNIQUE (source_system, feed_type, target_schema, target_table, effective_date)
);

CREATE INDEX idx_target_schema_feed
    ON TARGET_SCHEMA_CONFIG(source_system, feed_type, active_flag);

CREATE TABLE FIELD_MAPPING_CONFIG (
    mapping_id            BIGSERIAL PRIMARY KEY,
    source_system         TEXT NOT NULL,
    feed_type             TEXT NOT NULL,
    schema_id             BIGINT NOT NULL REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    mapping_group         TEXT NOT NULL,
    source_column         TEXT NOT NULL,
    target_column         TEXT NOT NULL,
    data_type             TEXT NOT NULL CHECK (data_type IN ('STRING','INTEGER','DECIMAL','DATE','DATETIME','BOOLEAN','TEXT','NUMERIC')),
    mandatory_flag        BIGINT NOT NULL DEFAULT 0 CHECK (mandatory_flag IN (0, 1)),
    default_value         TEXT,
    transformation_rule   TEXT,
    effective_date        TEXT NOT NULL,
    expiry_date           TEXT,
    mapping_version       BIGINT NOT NULL DEFAULT 1,
    active_flag           BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    created_at            TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_by            TEXT
);

CREATE INDEX idx_field_mapping_schema ON FIELD_MAPPING_CONFIG(schema_id, active_flag);
CREATE INDEX idx_field_mapping_feed   ON FIELD_MAPPING_CONFIG(source_system, feed_type, active_flag);

CREATE TABLE KEY_MAPPING_CONFIG (
    key_mapping_id    BIGSERIAL PRIMARY KEY,
    schema_id         BIGINT NOT NULL REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    key_type          TEXT NOT NULL CHECK (key_type IN ('PRIMARY', 'CANDIDATE')),
    key_name          TEXT NOT NULL,
    column_name       TEXT NOT NULL,
    key_sequence      BIGINT NOT NULL DEFAULT 1,
    active_flag       BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    effective_date    TEXT NOT NULL,
    expiry_date       TEXT,
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
);

CREATE INDEX idx_key_mapping_schema ON KEY_MAPPING_CONFIG(schema_id, active_flag);

CREATE TABLE VALIDATION_RULE_CONFIG (
    rule_id           BIGSERIAL PRIMARY KEY,
    source_system     TEXT NOT NULL,
    feed_type         TEXT NOT NULL,
    rule_name         TEXT NOT NULL,
    scope             TEXT NOT NULL CHECK (scope IN ('FILE', 'STRUCTURAL', 'DATA_QUALITY', 'COUNT')),
    rule_type         TEXT NOT NULL,
    parameters        TEXT,
    severity          TEXT NOT NULL CHECK (severity IN ('ERROR', 'WARNING')),
    schema_id         BIGINT REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    version           BIGINT NOT NULL DEFAULT 1,
    active_flag       BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    created_by        TEXT,
    UNIQUE (source_system, feed_type, rule_name, version)
);

CREATE INDEX idx_validation_rule_feed ON VALIDATION_RULE_CONFIG(source_system, feed_type, active_flag);

-- ---------------------------------------------------------------------------
-- Pipeline / operational tables
-- ---------------------------------------------------------------------------

CREATE TABLE FILE_STORAGE (
    file_storage_id   BIGSERIAL PRIMARY KEY,
    storage_path      TEXT NOT NULL UNIQUE,
    original_filename TEXT NOT NULL,
    file_size_bytes   BIGINT NOT NULL,
    checksum_sha256   TEXT NOT NULL,
    mime_type         TEXT,
    stored_at         TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
);

CREATE INDEX idx_file_storage_checksum ON FILE_STORAGE(checksum_sha256);

CREATE TABLE FEED_UPLOAD (
    feed_id            TEXT PRIMARY KEY,
    parent_feed_id     TEXT REFERENCES FEED_UPLOAD(feed_id),
    source_system      TEXT NOT NULL,
    feed_type          TEXT NOT NULL,
    source_file_name   TEXT NOT NULL,
    business_date      TEXT NOT NULL,
    comments           TEXT,
    upload_timestamp   TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    uploaded_by        TEXT NOT NULL,
    file_size_bytes    BIGINT NOT NULL,
    checksum_sha256    TEXT NOT NULL,
    file_version       BIGINT NOT NULL DEFAULT 1,
    storage_path       TEXT NOT NULL,
    file_storage_id    BIGINT REFERENCES FILE_STORAGE(file_storage_id),
    status             TEXT NOT NULL DEFAULT 'UPLOADED'
        CHECK (status IN ('UPLOADED','VALIDATING','VALIDATION_FAILED','VALIDATED',
                          'LOADING','LOAD_FAILED','LOADED','CERTIFIED','CONSUMED',
                          'REVERTING','REVERTED','RELOADING','RELOADED','ARCHIVED'))
);

CREATE INDEX idx_feed_upload_lookup        ON FEED_UPLOAD(source_system, feed_type, business_date, status);
CREATE INDEX idx_feed_upload_status        ON FEED_UPLOAD(status);
CREATE INDEX idx_feed_upload_business_date ON FEED_UPLOAD(business_date);

CREATE TABLE STAGING_RECORD (
    staging_id         BIGSERIAL PRIMARY KEY,
    feed_id            TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    source_system      TEXT NOT NULL,
    feed_type          TEXT NOT NULL,
    business_date      TEXT NOT NULL,
    source_file_name   TEXT NOT NULL,
    source_row_number  BIGINT NOT NULL,
    raw_payload        TEXT NOT NULL,
    upload_timestamp   TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    UNIQUE (feed_id, source_row_number)
);

CREATE INDEX idx_staging_feed   ON STAGING_RECORD(feed_id);
CREATE INDEX idx_staging_lookup ON STAGING_RECORD(source_system, feed_type, business_date);

CREATE TABLE FEED_STATUS_HISTORY (
    history_id        BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    from_status       TEXT,
    to_status         TEXT NOT NULL,
    changed_by        TEXT NOT NULL,
    changed_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    notes             TEXT
);

CREATE INDEX idx_feed_status_history_feed ON FEED_STATUS_HISTORY(feed_id, changed_at);

-- ---------------------------------------------------------------------------
-- Audit / lineage tables
-- ---------------------------------------------------------------------------

CREATE TABLE FEED_AUDIT (
    audit_id          BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    action            TEXT NOT NULL,
    actor             TEXT NOT NULL,
    action_at         TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    details           TEXT
);

CREATE INDEX idx_feed_audit_feed ON FEED_AUDIT(feed_id, action_at);

CREATE TABLE FEED_RECORD_AUDIT (
    record_audit_id   BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    schema_id         BIGINT REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    target_table      TEXT,
    target_record_key TEXT,
    source_row_number BIGINT,
    action            TEXT NOT NULL,
    actor             TEXT NOT NULL,
    action_at         TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    details           TEXT
);

CREATE INDEX idx_feed_record_audit_feed   ON FEED_RECORD_AUDIT(feed_id);
CREATE INDEX idx_feed_record_audit_target ON FEED_RECORD_AUDIT(target_table, target_record_key);

CREATE TABLE DATA_LINEAGE (
    lineage_id        BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    source_row_number BIGINT NOT NULL,
    schema_id         BIGINT NOT NULL REFERENCES TARGET_SCHEMA_CONFIG(schema_id),
    target_schema     TEXT NOT NULL,
    target_table      TEXT NOT NULL,
    target_record_key TEXT NOT NULL,
    loaded_at         TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    UNIQUE (feed_id, source_row_number, schema_id)
);

CREATE INDEX idx_data_lineage_feed   ON DATA_LINEAGE(feed_id);
CREATE INDEX idx_data_lineage_target ON DATA_LINEAGE(target_schema, target_table, target_record_key);
CREATE INDEX idx_data_lineage_schema ON DATA_LINEAGE(schema_id);

CREATE TABLE REVERT_HISTORY (
    revert_id         BIGSERIAL PRIMARY KEY,
    feed_id           TEXT NOT NULL REFERENCES FEED_UPLOAD(feed_id) ON DELETE CASCADE,
    reverted_by       TEXT NOT NULL,
    revert_reason     TEXT NOT NULL,
    reverted_at       TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    reverted_flag     BIGINT NOT NULL DEFAULT 1 CHECK (reverted_flag IN (0, 1))
);

CREATE INDEX idx_revert_history_feed ON REVERT_HISTORY(feed_id);

-- ---------------------------------------------------------------------------
-- Query / security tables
-- ---------------------------------------------------------------------------

CREATE TABLE QUERY_DEFINITION (
    query_id          BIGSERIAL PRIMARY KEY,
    name              TEXT NOT NULL UNIQUE,
    description       TEXT,
    query_payload     TEXT NOT NULL,
    created_by        TEXT NOT NULL,
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    updated_at        TEXT
);

CREATE TABLE QUERY_AUDIT (
    audit_id          BIGSERIAL PRIMARY KEY,
    query_id          BIGINT REFERENCES QUERY_DEFINITION(query_id),
    requester         TEXT NOT NULL,
    payload           TEXT NOT NULL,
    execution_ms      BIGINT,
    total_rows        BIGINT,
    returned_rows     BIGINT,
    status            TEXT NOT NULL CHECK (status IN ('OK', 'ERROR', 'DENIED', 'TIMEOUT')),
    error_message     TEXT,
    requested_at      TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
);

CREATE INDEX idx_query_audit_requester ON QUERY_AUDIT(requester, requested_at);

CREATE TABLE TABLE_PERMISSION (
    permission_id     BIGSERIAL PRIMARY KEY,
    role_id           BIGINT NOT NULL REFERENCES ROLE_MASTER(role_id) ON DELETE CASCADE,
    target_schema     TEXT NOT NULL,
    target_table      TEXT NOT NULL,
    can_read          BIGINT NOT NULL DEFAULT 1 CHECK (can_read IN (0, 1)),
    can_write         BIGINT NOT NULL DEFAULT 0 CHECK (can_write IN (0, 1)),
    row_filter        TEXT,
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    UNIQUE (role_id, target_schema, target_table)
);

CREATE TABLE COLUMN_PERMISSION (
    permission_id     BIGSERIAL PRIMARY KEY,
    role_id           BIGINT NOT NULL REFERENCES ROLE_MASTER(role_id) ON DELETE CASCADE,
    target_schema     TEXT NOT NULL,
    target_table      TEXT NOT NULL,
    column_name       TEXT NOT NULL,
    can_read          BIGINT NOT NULL DEFAULT 1 CHECK (can_read IN (0, 1)),
    created_at        TEXT NOT NULL DEFAULT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    UNIQUE (role_id, target_schema, target_table, column_name)
);

-- ---------------------------------------------------------------------------
-- Reference data
-- ---------------------------------------------------------------------------

CREATE TABLE REFERENCE_DATA (
    reference_id      BIGSERIAL PRIMARY KEY,
    reference_set     TEXT NOT NULL,
    code              TEXT NOT NULL,
    label             TEXT,
    attributes        TEXT,
    effective_date    TEXT NOT NULL,
    expiry_date       TEXT,
    active_flag       BIGINT NOT NULL DEFAULT 1 CHECK (active_flag IN (0, 1)),
    UNIQUE (reference_set, code, effective_date)
);

CREATE INDEX idx_reference_data_set ON REFERENCE_DATA(reference_set, code, active_flag);
