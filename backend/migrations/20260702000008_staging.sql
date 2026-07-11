-- Staging schema flag: mark a target schema as "test/staging" so loads land there
-- for verification before promotion. On promote, is_staging → 0 (schema behaves normally
-- from that point on). On drop, all TARGET_RECORD rows for the schema are deleted and
-- the config row is soft-deactivated.

ALTER TABLE TARGET_SCHEMA_CONFIG ADD COLUMN is_staging BIGINT NOT NULL DEFAULT 0 CHECK (is_staging IN (0, 1));

CREATE INDEX idx_target_schema_staging ON TARGET_SCHEMA_CONFIG(is_staging);
