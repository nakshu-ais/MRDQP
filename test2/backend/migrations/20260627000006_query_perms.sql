-- Default table-level permissions are no longer seeded.
-- ADMINISTRATOR bypasses the check anyway. Non-admin roles need explicit
-- grants via the Permissions page (or POST /api/permissions/tables) before
-- they can read anything via /api/data/query.
--
-- Kept as an empty migration for _sqlx_migrations version continuity.

SELECT 1;
