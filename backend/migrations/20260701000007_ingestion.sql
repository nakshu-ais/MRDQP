-- Ingestion: drop-folder scan support.
-- Adds a per-feed drop-folder path and a post-scan behaviour flag.
-- STAGE_ONLY is the safe default so an unclicked scan never auto-loads.

ALTER TABLE FEED_TYPE_CONFIG ADD COLUMN drop_folder_path TEXT;

ALTER TABLE FEED_TYPE_CONFIG ADD COLUMN auto_ingest_mode TEXT
    NOT NULL DEFAULT 'STAGE_ONLY'
    CHECK (auto_ingest_mode IN ('STAGE_ONLY', 'AUTO_VALIDATE', 'AUTO_LOAD'));

-- (No backfill — feeds are no longer seeded by default. Set drop_folder_path
--  in the New Feed Type form or via setup-feed.sh.)
