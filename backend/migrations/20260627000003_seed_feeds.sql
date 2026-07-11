-- Feed configurations are no longer seeded by default.
-- Set up feeds through the UI (Configurations → New feed type) or via the
-- scripts/setup-feed.sh helper for reproducible/CI-driven onboarding.
--
-- This file is kept as an empty migration so its version stays in
-- _sqlx_migrations for anyone with an older DB.

SELECT 1;
