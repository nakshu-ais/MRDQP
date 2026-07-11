# Market Risk Data Quality & Query Platform

A locally-hosted web app that ingests Market Risk data feeds (NSE, BSE, NSDL, …), validates them against configurable rules, loads only validated data into target tables, and exposes everything downstream needs through one generic JSON query API — with full audit, lineage, and revert/reload support.

Full requirements: [`SPEC.md`](./SPEC.md). Agent-oriented briefing: [`AGENTS.md`](./AGENTS.md).

**Status: all 10 spec phases + two feedback rounds delivered — Postgres 16, pgAdmin, no-code config UI, force-load, cross-table joins, staging schemas, scripted onboarding. Containerized, validated end-to-end.**

---

## Table of contents

1. [What this is](#what-this-is)
2. [Architecture](#architecture)
3. [Tech stack](#tech-stack)
4. [Quick start (Docker)](#quick-start-docker)
5. [Development mode (native)](#development-mode-native)
6. [Golden path walkthrough](#golden-path-walkthrough)
7. [Fetch latest — drop-folder ingestion](#fetch-latest--drop-folder-ingestion)
8. [Data model at a glance](#data-model-at-a-glance)
9. [Adding a new source system or feed type](#adding-a-new-source-system-or-feed-type)
10. [API reference](#api-reference)
11. [Security model](#security-model)
12. [Configuration reference](#configuration-reference)
13. [Repository layout](#repository-layout)
14. [Deferred / roadmap](#deferred--roadmap)
15. [Troubleshooting](#troubleshooting)

---

## What this is

A single self-hosted app for the market-data operations team to answer:

- Which files did we get today, from whom, at what checksum?
- Which ones passed validation, which failed, and *why* — row by row?
- What actually made it into the target tables that risk calculations read from?
- If a downstream number looks wrong, which source file / source row produced it?
- If a feed was loaded by mistake, can we revert it — atomically, with a full audit trail — and reload the corrected version under a new ID that links back?

The platform enforces one non-negotiable pipeline:

```
CSV File → File Repository → Staging → Field Mapping → Validation → Target Tables → Audit & Lineage → Query API
```

No file ever loads directly into a target table. No partial loads. Every row in every target table is traceable back to `(feed, source file, source row, uploader, time, active/reverted state)`.

## Architecture

```
┌────────────────────┐        ┌──────────────────────────────────────────────┐
│  Browser (React    │        │  Rust backend (Axum + SQLx + sea-query)      │
│  SPA behind nginx) │◄──────►│                                              │
│                    │        │  ┌─ Auth: JWT + argon2 + lockouts             │
│  - Login           │  /api  │  ┌─ Config CRUD (feed types, target schemas, │
│  - Uploads         │        │  │   field mappings, keys, validation rules) │
│  - Configurations  │        │  ┌─ Upload → Staging service                 │
│  - Validations     │        │  ┌─ Mapping engine (multi-schema fan-out)    │
│  - Audit & Lineage │        │  ┌─ Validation engine                        │
│  - Query           │        │  ┌─ Load engine (transactional, all-or-none) │
│  - Users           │        │  ┌─ Revert / Reload                          │
└────────────────────┘        │  ┌─ Ingestion scanner ("Fetch latest")       │
                              │  ┌─ Generic /api/data/query                  │
                              │                                              │
                              │  Postgres 16 (docker service)                │
                              │  Files  ── data/uploads/ (immutable copies)  │
                              │  Inbox  ── data/inbox/<src>/<feed>/          │
                              └──────────────────────────────────────────────┘
```

**Key architectural properties:**

- **Config over code.** New feed types, new target schemas, new field mappings, new validation rules — all added as rows in `FEED_TYPE_CONFIG` / `TARGET_SCHEMA_CONFIG` / `FIELD_MAPPING_CONFIG` / `KEY_MAPPING_CONFIG` / `VALIDATION_RULE_CONFIG`. No new code required for a new source.
- **Multi-schema fan-out.** One upload can populate multiple target schemas/tables in one atomic transaction, each with its own mappings/keys/validations — just add one `TARGET_SCHEMA_CONFIG` row (or one `schemas:` entry in the setup YAML) per target table.
- **All-or-none.** If any target-schema load fails, the entire feed rolls back — no half-loaded state, ever.
- **Full lineage.** Every target row records the source file + source row + feed + schema it came from. Query `/api/lineage/target?target_schema=…&target_table=…&target_record_key=…` to walk backwards from any target value.
- **Zero external calls.** Everything runs on your own infra. Uploads land in a repository directory or a per-feed drop folder — no SaaS dependencies.

## Tech stack

| Layer | Choice | Why |
|---|---|---|
| Backend | Rust 2021, Axum, Tokio | State-machine-heavy pipeline; compile-time safety |
| DB | Postgres 16-alpine via SQLx (async, compile-time checks) | Real schemas, proper JSONB, concurrent-write safe. Started as SQLite; migrated to Postgres in Phase 3. |
| Query builder | sea-query | Dynamic query composition for `/api/data/query` without string concatenation (SQL-injection safe) |
| Auth | JWT (jsonwebtoken) + argon2 | Password policy, session TTL, account lockout after N failures |
| Frontend | React 19 + TypeScript + Vite 8 | SPA; axios talks to backend over `/api` |
| Data grids | Custom `DataTable` component + inline CSV/Excel export | Simple, no heavy dependency |
| Container runtime | Docker + Docker Compose v2 | Two-service topology (backend + nginx-served frontend) |

## Quick start (Docker)

**Prerequisites:**

- **Docker Desktop 4.x** (macOS / Windows) — on Windows use the **WSL2 backend** (default in modern Docker Desktop), *not* the older Hyper-V one.
- **or Docker Engine 24+ with Compose v2** (Linux).
- Ports **8080** and **8081** free on the host.

### macOS / Linux (bash / zsh)

```bash
git clone <this repo>
cd test2                                # or wherever you cloned to
cp .env.example .env                    # optional — see "Environment variables"

# First build takes 5–8 minutes (Rust release compile inside the container)
docker compose up -d --build

# Follow startup logs
docker compose logs -f backend | head -30
```

### Windows (PowerShell)

```powershell
git clone <this repo>
cd test2
Copy-Item .env.example .env             # optional

# First build takes 5–8 minutes
docker compose up -d --build

# Follow startup logs
docker compose logs -f backend | Select-Object -First 30
```

> **Windows Git tip:** this repo ships with `.gitattributes` forcing LF line endings on all text files. If your Git is very old, run `git config --global core.autocrlf false` before cloning to avoid CRLF rewriting `Dockerfile`, `nginx.conf`, and `*.sql`.

Then open **http://localhost:8081** and sign in with `admin` / `admin123` (**change immediately from the Users page**).

For subsequent runs, `docker compose up -d` (no `--build`) is enough — the image layer cache is reused.

### First run — fresh database, guided onboarding

The database starts **empty by design** — no demo feeds, no demo data. The Dashboard shows a
step-by-step onboarding guide until your first feed is configured. Two ways to get going:

**Path A — 60-second scripted demo** (uses the bundled `CORP_BOND.csv` sample, a real BSE corporate-bond file):

```bash
# 1. Bootstrap a full feed config (feed type + schema + 11 mappings + PK + rules) in one transaction:
scripts/setup-feed.sh scripts/example-feed.yaml

# 2. Drop the sample file into the feed's inbox (name must match the pattern corpbond{DDMMYYYY}.csv):
mkdir -p backend/data/inbox/NSE/CORPBOND
cp CORP_BOND.csv backend/data/inbox/NSE/CORPBOND/corpbond01072026.csv

# 3. In the UI: Uploads → Fetch latest → 356 rows staged → Validate → Load
```

Validation will flag **genuine data-quality issues in the sample** (11 duplicate ISIN/date pairs,
1 missing ISIN) — that's the platform doing its job. Use the **force-load panel** on the
Validations page to bypass those two rules and load anyway (fully audited).

**Path B — pure UI**: follow the Dashboard's onboarding steps (Configurations → New feed type →
upload a sample CSV to auto-extract headers → target schemas → bulk-create field mappings → keys →
rules → grant permissions → drop files → Fetch latest).

### What the containers do

| Service | Image | Port (host) | Contents |
|---|---|---|---|
| `postgres` | `postgres:16-alpine` | `5433` → 5432 (bound to `127.0.0.1`) | The database. Data lives in the `postgres-data` named volume. `psql -h localhost -p 5433 -U mrp market_risk` to poke it. |
| `backend` | `market-risk-backend:latest` (built from `backend/Dockerfile`) | `8080` → 8080 (bound to `127.0.0.1` for debugging) | Rust binary + embedded migrations. Health at `/health`. Depends on `postgres` being healthy. |
| `frontend` | `market-risk-frontend:latest` (built from `frontend/Dockerfile`) | `8081` → 80 | nginx serving the Vite build; reverse-proxies `/api/*` and `/healthz` to the backend service. |
| `pgadmin` | `dpage/pgadmin4:latest` | `5050` → 80 | Web DB browser, pre-configured with a connection to the `postgres` service. Login `admin@example.com` / `admin` (override via `PGADMIN_EMAIL`/`PGADMIN_PASSWORD`). |

Volumes:

- `postgres-data` (docker-managed named volume) — the entire database. Survives `docker compose down`, wiped by `docker compose down -v`.
- `pgadmin-data` — pgAdmin's own settings.
- `./backend/data:/app/data` — bind-mounted from the host. Contains immutable file storage (`uploads/`, one dir per feed_id) and the per-feed drop folders (`inbox/<SOURCE>/<FEED_TYPE>/`, created as you configure feeds). No DB files here — those live in the postgres service.

### Environment variables

Read from `.env` at the repo root. All are optional — sensible defaults are set in `docker-compose.yml`.

| Variable | Default | Notes |
|---|---|---|
| `FRONTEND_PORT` | `8081` | Host port for the SPA |
| `BACKEND_PORT` | `8080` | Host port for the backend (bound to loopback) |
| `JWT_SECRET` | `change-me-…` | **GENERATE ONE**: `openssl rand -hex 32` (Linux/macOS) or PowerShell: `-join ((1..32) \| ForEach-Object { '{0:x2}' -f (Get-Random -Max 256) })`. Without a stable value, tokens don't survive a restart. |
| `JWT_TTL_SECONDS` | `28800` (8h) | Token lifetime |
| `MAX_FAILED_ATTEMPTS` | `5` | Lockout threshold |
| `LOCKOUT_MINUTES` | `15` | Lockout duration |
| `BOOTSTRAP_ADMIN_USERNAME` | `admin` | Only created if `USER_MASTER` is empty on first start |
| `BOOTSTRAP_ADMIN_PASSWORD` | `admin123` | **Change on first login** |
| `RUST_LOG` | `info,market_risk_backend=debug,sqlx=warn,tower_http=info` | Standard `env_logger` filter syntax |

### Common docker commands (identical on macOS / Linux / Windows PowerShell)

```bash
docker compose up -d                    # start (build if needed)
docker compose logs -f                  # follow both services
docker compose logs -f backend
docker compose ps                       # check health
docker compose down                     # stop + remove containers (keeps data mount)
docker compose down -v                  # ALSO wipe named volumes (bind mount survives)
docker compose exec backend sh          # shell into the backend container
docker compose exec postgres psql -U mrp -d market_risk   # ad-hoc SQL
```

To fully reset a fresh state (wipe the DB, uploads, and any staged files):

**macOS / Linux:**
```bash
docker compose down -v                    # -v wipes the postgres-data volume
rm -rf backend/data/uploads
docker compose up -d
```

**Windows PowerShell:**
```powershell
docker compose down -v
Remove-Item backend\data\uploads -Recurse -Force -ErrorAction SilentlyContinue
docker compose up -d
```

## Development mode (native)

For iteration with hot reload, run the backend and frontend directly instead of in Docker.

```bash
# Prerequisites: rustup (stable), Node 22+, npm

# --- Backend ---
cd backend
cp .env.example .env
# edit .env — set JWT_SECRET at minimum
cargo run                              # listens 127.0.0.1:8080

# --- Frontend (in another terminal) ---
cd frontend
npm install
npm run dev                            # listens localhost:5173 (IPv6 only — use 'localhost', not '127.0.0.1')
```

Sign in at http://localhost:5173 with the bootstrap credentials. The Vite dev server proxies `/api/*` to the backend at `127.0.0.1:8080`, so CORS just works.

**Note on migrations:** `sqlx::migrate!()` embeds SQL files at compile time. After adding a new file under `backend/migrations/`, force a rebuild with `touch src/db.rs && cargo build`, otherwise cargo's incremental compile may keep the old set.

## Golden path walkthrough

After bootstrapping the example feed (First run, Path A above), walk this to prove everything works.

1. **Login** — http://localhost:8081, `admin` / `admin123`.
2. **Uploads** → **Fetch latest** — the sample `corpbond01072026.csv` you dropped in the inbox is staged: 356 rows.
3. **Validations** — pick the feed, **Run validation**. It FAILS with real findings (11 duplicate primary keys, 1 missing ISIN — the sample data genuinely has these).
4. **Force-load panel** (appears under a FAILED run) — tick the two rules, click **Force-load**. 356 rows land in `ANALYTICS_SCHEMA.CORP_BOND_PRICE`; a `FORCE_LOAD` audit row records exactly which rules were bypassed.
5. **Uploads** — click **Revert**, enter a reason. All 356 target rows flip to `active_flag=0, reverted_flag=1`, feed status → `REVERTED`.
6. **Reload** — Uploads → New upload → same file, paste the reverted feed's ID into the "Parent feed" box → new feed linked via `parent_feed_id`, status ends `RELOADED`.
7. **Audit & Lineage** — search an ISIN (e.g. `INE998Y07212`). Click the result → full drill-down: feed → source file → source row → raw CSV values → validation findings.
8. **Query** — try a filter + aggregation, e.g. `{"table":"CORP_BOND_PRICE","group_by":["issuer_name"],"aggregations":[{"column":"yield_pct","function":"AVG","alias":"avg_yield"}],"having":{"avg_yield":{"op":"gt","value":12}}}`.
9. **DB Overview** — see every schema/table with live row counts, columns, keys.
10. **Permissions** — grant `STANDARD_USER` read on the table; non-admin users can then query it (and nothing else).

## Fetch latest — drop-folder ingestion

Every feed type can be configured with a **drop folder** — a local path on the host that upstream systems (SFTP, cron, or a human) drop files into. Clicking **Fetch latest** on the Uploads page scans every configured drop folder and stages any file it hasn't seen before.

The drop folder + naming pattern are set per feed (New Feed Type form, or the `drop_folder_path`
/ `naming_pattern` YAML keys in `setup-feed.sh`). Example with the bundled feed config:

| Feed | Drop folder | Naming pattern | Mode |
|---|---|---|---|
| `NSE / CORPBOND` | `data/inbox/NSE/CORPBOND` | `corpbond{DDMMYYYY}.csv` | `STAGE_ONLY` |

**How to demo it:**

```bash
# On the host, drop a file matching the naming pattern
mkdir -p backend/data/inbox/NSE/CORPBOND
cp CORP_BOND.csv backend/data/inbox/NSE/CORPBOND/corpbond01072026.csv

# In the UI: Uploads → Fetch latest
# → Scan panel appears:  "1 new / 0 duplicate / 0 unmatched"
# → business_date auto-parsed from the filename → 2026-07-01
# → Uploads table now shows the newly-staged feed at UPLOADED, ready to Validate
```

**What each classification means:**

- `NEW` — filename matched the naming pattern, checksum wasn't seen before → staged
- `SKIPPED — DUPLICATE` — checksum matches an existing non-REVERTED feed → §6.5 dedup rule
- `SKIPPED — FILENAME MISMATCH` — file is in the drop folder but doesn't match the configured naming pattern
- `ERROR` — folder missing, unparseable date, filesystem error, etc.

**Auto-ingest modes** (set per feed on Configurations → Feed types):

| Mode | Behavior after scan | Use for |
|---|---|---|
| `STAGE_ONLY` (default) | File goes to staging with status `UPLOADED`. User clicks Validate → Load. | Everything, until you trust the feed |
| `AUTO_VALIDATE` | Auto-runs validation; user clicks Load. | Stable feeds |
| `AUTO_LOAD` | Full pipeline through `LOADED` in one click. | Trusted, high-frequency feeds |

> **Note:** the schema and API accept all three modes, but the current scanner only enforces `STAGE_ONLY`. Wiring `AUTO_VALIDATE` and `AUTO_LOAD` into `services/ingestion.rs::stage_file` is a small follow-up.

**No cron yet.** Scheduling is deliberately left as a follow-up — the button is the same code a `tokio_cron_scheduler` job would call. When you're ready, a system-cron `curl -X POST /api/ingestion/scan` at midnight IST does the job.

## Data model at a glance

Grouped by purpose. See [`backend/migrations/`](./backend/migrations/) for the full DDL.

**Config (admin-editable, drives behavior without code changes)**

- `FEED_TYPE_CONFIG` — file format, naming pattern, dup mode, drop folder, ingest mode
- `TARGET_SCHEMA_CONFIG` — one row per target schema/table a feed populates (multi-schema fan-out)
- `FIELD_MAPPING_CONFIG` — source column → target column, per schema, with transformation rule + effective/expiry dates + versioning
- `KEY_MAPPING_CONFIG` — primary + candidate key definitions, per schema
- `VALIDATION_RULE_CONFIG` — rule scope (file / structural / data-quality / count), type, params, severity

**Pipeline / operational**

- `FEED_UPLOAD` — one row per uploaded file: feed ID, uploader, checksum, storage path, business date, status
- `FILE_STORAGE` — physical-file metadata (path, size, sha256)
- `STAGING_RECORD` — raw column values keyed by `(feed_id, source_row_number)`
- `TARGET_RECORD` — loaded rows (EAV-style JSON payload + a per-schema SQL view auto-generated for each `(target_schema, target_table)`)
- `FEED_STATUS_HISTORY` — every state transition in the lifecycle

**Audit / lineage**

- `FEED_AUDIT` / `FEED_RECORD_AUDIT`
- `DATA_LINEAGE` — source-row → target-row map, keyed by schema + table + serialized target primary key
- `REVERT_HISTORY`

**Query / security**

- `QUERY_DEFINITION` / `QUERY_AUDIT`
- `TABLE_PERMISSION` / `COLUMN_PERMISSION` — enforced per role on every `/api/data/query` call (incl. each joined table); managed from the Permissions page. ADMINISTRATOR bypasses.

**Users / roles**

- `USER_MASTER`, `ROLE_MASTER`, `USER_ROLE` — 3 seeded roles: `STANDARD_USER`, `OPERATIONS_USER`, `ADMINISTRATOR`

**Reference**

- `REFERENCE_DATA` — for lookup-based validations (stub in v1)

**Feed lifecycle state machine**

```
UPLOADED → VALIDATING → VALIDATION_FAILED
                     → VALIDATED → LOADING → LOAD_FAILED
                                          → LOADED → CERTIFIED → CONSUMED
LOADED/CERTIFIED/CONSUMED → REVERTING → REVERTED → RELOADING → RELOADED
(any active feed) → ARCHIVED (per retention policy)
```

Every transition writes a row to `FEED_STATUS_HISTORY` with actor + timestamp.

## Adding a new source system or feed type

**Zero code changes.** New sources are added by inserting rows into the 5 config tables (`FEED_TYPE_CONFIG`, `TARGET_SCHEMA_CONFIG`, `FIELD_MAPPING_CONFIG`, `KEY_MAPPING_CONFIG`, `VALIDATION_RULE_CONFIG`). Two ways to do it — pick based on whether the source is a one-off exploration or something you want reproducible across environments.

### Path A — via the Configurations UI (best for exploration)

Log in as `ADMINISTRATOR`. Walk this in order (each step depends on the previous):

1. **Configurations → Feed types → New feed type** — declare the feed itself:
   - Source system: `BSE`
   - Feed type: `EQUITY`
   - File format: `CSV`
   - Duplicate mode: `STRICT` (recommended) or `FLEXIBLE` (allow multiple active loads per day)
   - Naming pattern: `bse_eq_{DDMMYYYY}.csv`
   - Drop folder: `data/inbox/BSE/EQUITY`
   - Auto-ingest mode: `STAGE_ONLY`
2. **Configurations → Target schemas** — one row per table this feed populates. E.g. `RISK_SCHEMA.EQUITY_TRADES` with `load_sequence=1`.
3. **Configurations → Field mappings** — one row per column. E.g.:
   - `TradeDate` → `trade_date` (type `DATE`, transformation `DATE_FORMAT:%d-%b-%y`)
   - `ISIN` → `isin` (type `TEXT`, mandatory, transformation `TRIM`)
   - `Symbol` → `symbol` (type `TEXT`, transformation `UPPER`)
   - `LastPrice` → `last_price` (type `NUMERIC`, mandatory)
4. **Configurations → Keys** — declare the primary and candidate keys for each target schema. E.g. PK = `(trade_date, isin)`, candidate key `(symbol, trade_date)`.
5. **Configurations → Validation rules** — attach the checks you want to enforce. See "Validation rule types" below.
6. **Create the drop folder** on the host — this happens outside the app:
   - macOS/Linux: `mkdir -p backend/data/inbox/BSE/EQUITY`
   - Windows: `New-Item -ItemType Directory -Force backend\data\inbox\BSE\EQUITY`
7. **Drop a file** matching the naming pattern → **Uploads** → **Fetch latest** → **Validate** → **Load**.

### Path B — via a migration file (best for reproducibility)

If you want a new source to come up automatically whenever anyone runs `docker compose up` (e.g. a colleague's fresh clone, a CI pipeline, a new environment), commit a new migration file. On startup the backend runs it exactly once and records it in `_sqlx_migrations`.

Create `backend/migrations/20260702000001_seed_bse_equity.sql` (any timestamp *after* the last existing migration):

```sql
-- ============================================================================
--  BSE / EQUITY — full config for a new source
-- ============================================================================

-- 1. The feed type itself
INSERT INTO FEED_TYPE_CONFIG (
    source_system, feed_type, file_format, delimiter, header_row_number,
    naming_pattern, duplicate_load_mode, drop_folder_path, auto_ingest_mode,
    created_by
) VALUES (
    'BSE', 'EQUITY', 'CSV', ',', 1,
    'bse_eq_{DDMMYYYY}.csv', 'STRICT', 'data/inbox/BSE/EQUITY', 'STAGE_ONLY',
    'migration'
);

-- 2. Target schema(s). Add another row here for multi-schema fan-out.
INSERT INTO TARGET_SCHEMA_CONFIG (
    source_system, feed_type, target_schema, target_table, load_sequence,
    active_flag, effective_date
) VALUES (
    'BSE', 'EQUITY', 'RISK_SCHEMA', 'EQUITY_TRADES', 1,
    1, '2026-01-01'
);

-- Capture the schema_id we just created (via a subquery — cleaner than currval hacks)
-- so we lookup by (source_system, feed_type, target_table) below.

-- 3. Field mappings — one per column
INSERT INTO FIELD_MAPPING_CONFIG (
    source_system, feed_type, schema_id, mapping_group, source_column,
    target_column, data_type, mandatory_flag, transformation_rule,
    effective_date, mapping_version, active_flag
)
SELECT 'BSE', 'EQUITY', s.schema_id, 'default', src, tgt, typ, mand, xf,
       '2026-01-01', 1, 1
FROM TARGET_SCHEMA_CONFIG s,
     (VALUES
        ('TradeDate',   'trade_date',   'DATE',    1, 'DATE_FORMAT:%d-%b-%y'),
        ('ISIN',        'isin',         'TEXT',    1, 'TRIM'),
        ('Symbol',      'symbol',       'TEXT',    1, 'UPPER'),
        ('Series',      'series',       'TEXT',    0, NULL),
        ('OpenPrice',   'open_price',   'NUMERIC', 0, NULL),
        ('HighPrice',   'high_price',   'NUMERIC', 0, NULL),
        ('LowPrice',    'low_price',    'NUMERIC', 0, NULL),
        ('LastPrice',   'last_price',   'NUMERIC', 1, NULL),
        ('Volume',      'volume',       'INTEGER', 0, NULL),
        ('Turnover',    'turnover_cr',  'NUMERIC', 0, NULL)
     ) AS m(src, tgt, typ, mand, xf)
WHERE s.source_system = 'BSE' AND s.feed_type = 'EQUITY'
  AND s.target_schema = 'RISK_SCHEMA' AND s.target_table = 'EQUITY_TRADES';

-- 4. Keys — primary + one candidate
INSERT INTO KEY_MAPPING_CONFIG (
    schema_id, key_type, key_name, column_name, key_sequence,
    effective_date, active_flag
)
SELECT s.schema_id, kt, kn, col, seq, '2026-01-01', 1
FROM TARGET_SCHEMA_CONFIG s,
     (VALUES
        ('PRIMARY',   'pk_bse_equity',        'trade_date', 1),
        ('PRIMARY',   'pk_bse_equity',        'isin',       2),
        ('CANDIDATE', 'ck_bse_equity_symbol', 'symbol',     1),
        ('CANDIDATE', 'ck_bse_equity_symbol', 'trade_date', 2)
     ) AS k(kt, kn, col, seq)
WHERE s.source_system = 'BSE' AND s.feed_type = 'EQUITY'
  AND s.target_schema = 'RISK_SCHEMA' AND s.target_table = 'EQUITY_TRADES';

-- 5. Validation rules
INSERT INTO VALIDATION_RULE_CONFIG (
    source_system, feed_type, schema_id, rule_name, scope, rule_type,
    parameters, severity, version, active_flag
)
SELECT 'BSE', 'EQUITY', s.schema_id, name, scope, typ, params, sev, 1, 1
FROM TARGET_SCHEMA_CONFIG s,
     (VALUES
        ('isin_not_null',    'data_quality', 'NOT_NULL',     '{"column":"isin"}',                                   'ERROR'),
        ('last_price_nonneg','data_quality', 'NEGATIVE',     '{"column":"last_price","allow_zero":true}',           'ERROR'),
        ('symbol_regex',     'data_quality', 'REGEX',        '{"column":"symbol","pattern":"^[A-Z0-9]+$"}',         'WARNING'),
        ('unique_pk',        'data_quality', 'DUPLICATE_PK', '{}',                                                  'ERROR'),
        ('record_min',       'record_count', 'RECORD_COUNT_MIN', '{"min":1}',                                       'ERROR'),
        ('record_max',       'record_count', 'RECORD_COUNT_MAX', '{"max":50000}',                                   'WARNING')
     ) AS r(name, scope, typ, params, sev)
WHERE s.source_system = 'BSE' AND s.feed_type = 'EQUITY'
  AND s.target_schema = 'RISK_SCHEMA' AND s.target_table = 'EQUITY_TRADES';
```

Then:

```bash
docker compose down
docker compose up -d --build       # runs the new migration on start
mkdir -p backend/data/inbox/BSE/EQUITY   # on Windows: New-Item -ItemType Directory -Force ...
```

Drop a file → Uploads → Fetch latest — the new feed is fully wired.

### Multi-schema fan-out (spec §6.3)

Want one BSE upload to populate three target tables at once? Just add more rows to `TARGET_SCHEMA_CONFIG` — one per (schema, table) — and give each its own field mappings, keys, and validations. The mapping engine fans out automatically; the whole load runs in one transaction so it's still all-or-nothing.

Example:
```sql
INSERT INTO TARGET_SCHEMA_CONFIG ... VALUES ('BSE','EQUITY','RISK_SCHEMA',      'EQUITY_TRADES',    1, ...);
INSERT INTO TARGET_SCHEMA_CONFIG ... VALUES ('BSE','EQUITY','REFERENCE_SCHEMA', 'INSTRUMENT',       2, ...);
INSERT INTO TARGET_SCHEMA_CONFIG ... VALUES ('BSE','EQUITY','ANALYTICS_SCHEMA', 'EQUITY_ANALYTICS', 3, ...);
```

Then add field mappings + keys + validations scoped to *each* schema via the `schema_id` column. The engine will resolve them independently at load time.

### Validation rule types (from `VALIDATION_RULE_CONFIG.rule_type`)

| Type | Parameters | What it checks |
|---|---|---|
| `NOT_NULL` | `{"column": "…"}` | Column is not null / not empty |
| `NEGATIVE` | `{"column": "…", "allow_zero": true}` | Numeric column ≥ 0 (or > 0) |
| `RANGE` | `{"column": "…", "min": …, "max": …}` | Numeric within range |
| `REGEX` | `{"column": "…", "pattern": "…"}` | String matches regex |
| `CROSS_FIELD` | `{"expression": "high_price >= low_price"}` | Arbitrary boolean expression across columns of the same row |
| `DUPLICATE_PK` | `{}` | No duplicate primary keys within the same load |
| `RECORD_COUNT_MIN` / `_MAX` / `_EXPECTED` | `{"min": …}` etc. | File row-count guardrails |
| `REFERENCE_LOOKUP` | *(stub v1)* | Column value must exist in `REFERENCE_DATA` |

Set `severity: ERROR` (whole load fails, atomic) or `WARNING` (user can override in the UI).

### Transformation rules (from `FIELD_MAPPING_CONFIG.transformation_rule`)

| Rule | Effect |
|---|---|
| `DATE_FORMAT:%d-%b-%y` | Parse source string with a `strftime`-style pattern → ISO 8601 date |
| `TRIM` | Strip leading/trailing whitespace |
| `UPPER` / `LOWER` | Case normalize |
| `CONCAT:col1,col2,…` | Concatenate other source columns |
| `REPLACE:from/to` | Simple string replace |
| `CUSTOM:function_name` | Call a named Rust function registered in `backend/src/services/transforms.rs` |

A UI for authoring **custom** transformations is deferred per spec §9 #4; for now, add them in code (single `match` arm in `transforms.rs`) and reference by name from config.

## API reference

All endpoints require `Authorization: Bearer <JWT>` except `/health`, `/api/auth/login`, and the SPA static assets. All request/response bodies are JSON except uploads (multipart).

### Auth
| Method | Path | Notes |
|---|---|---|
| `POST` | `/api/auth/login` | `{ username, password }` → `{ token, user }` |
| `GET`  | `/api/auth/me` | current user |
| `POST` | `/api/auth/logout` | invalidate token client-side |

### Feeds & uploads
| Method | Path | Notes |
|---|---|---|
| `GET`  | `/api/uploads` | list (filter by `source_system`, `feed_type`, `status`, `business_date`) |
| `POST` | `/api/uploads` | multipart: `source_system`, `feed_type`, `business_date`, `file`, optional `comments`, `parent_feed_id` |
| `GET`  | `/api/uploads/:feed_id` | one feed |
| `GET`  | `/api/uploads/:feed_id/staging` | staged rows (paginated) |
| `POST` | `/api/feeds/:feed_id/preview` | mapping preview per target schema |
| `POST` | `/api/feeds/:feed_id/validate` | run validation |
| `POST` | `/api/feeds/:feed_id/load` | load into target tables (atomic) |
| `POST` | `/api/feeds/:feed_id/certify` | LOADED → CERTIFIED |
| `POST` | `/api/feeds/:feed_id/consume` | CERTIFIED → CONSUMED |
| `POST` | `/api/feeds/:feed_id/revert` | `{ reason }` — flips target rows to inactive/reverted |
| `GET`  | `/api/feeds/:feed_id/status-history` | full state-machine trace |

### Ingestion & inspection
| Method | Path | Notes |
|---|---|---|
| `POST` | `/api/ingestion/scan` | scan every configured drop folder → `ScanReport { new, skipped_duplicate, skipped_unmatched, errors }`. Admin or Operations role only. |
| `POST` | `/api/inspect/csv` | multipart `file` → detected delimiter, extracted headers, 5 sample rows, row count. Nothing is saved — used by the UI's "auto-extract headers" flow. |

### Config CRUD (all `/api/configs/…`)
- `/feed-types`, `/target-schemas`, `/field-mappings`, `/key-mappings`, `/validation-rules` — full REST (list/get/create/update/deactivate). Administrator role required for write.

### Permissions & staging
| Method | Path | Notes |
|---|---|---|
| `GET/POST` | `/api/permissions/tables` | list / upsert role-level table grants (`can_read`, `can_write`, optional `row_filter`) |
| `DELETE` | `/api/permissions/tables/{id}` | revoke a grant |
| `GET`  | `/api/permissions/roles` | list roles |
| `POST` | `/api/staging/{schema_id}/promote` | flip a staging schema to production (data kept; metadata flip only) |
| `POST` | `/api/staging/{schema_id}/drop` | hard-delete a staging schema's data + lineage + SQL view; refuses non-staging schemas |

### API keys & feed deletion
| Method | Path | Notes |
|---|---|---|
| `GET/POST` | `/api/apikeys` | list / generate long-lived keys (`mrk_…`, shown once, SHA-256 stored). Auth with `X-Api-Key` header or `Authorization: Bearer mrk_…`; key inherits the owner's roles. |
| `DELETE` | `/api/apikeys/{id}` | revoke (owner or admin) |
| `DELETE` | `/api/uploads/{feed_id}` | hard-delete a feed + file + staged/derived rows. Only UPLOADED/VALIDATING/VALIDATION_FAILED/VALIDATED/LOAD_FAILED/REVERTED; loaded feeds must be reverted first; refuses if a reload references it. |

### Documentation (dynamic)
| Method | Path | Notes |
|---|---|---|
| `GET` | `/api/docs/manual` | dynamically-generated MRDCP user manual (live roles, feed configs, lifecycle, rule/transform reference, per-page guide) |
| `GET` | `/api/docs/query` | query-design reference: system tables + every configured target table with columns/keys + generated example query bodies |

Rendered on the **Documentation** page with per-tab "Download as Markdown".

### Force-load
`POST /api/feeds/{feed_id}/load` accepts an optional body `{ "ignore_rule_ids": [1, 2] }` —
bypasses those rules' ERROR findings for this load only (also allowed from `VALIDATION_FAILED`
status). Every bypass writes a `FORCE_LOAD` row to `FEED_AUDIT`. Mapping-engine errors
(missing mandatory columns, coerce failures) are never bypassable.

### Audit & lineage
| Method | Path | Notes |
|---|---|---|
| `GET`  | `/api/audit/search?q=…` | free-text over feed IDs, filenames, and target records |
| `GET`  | `/api/lineage/target` | `?target_schema=…&target_table=…&target_record_key=…` → `{ lineage, feed, target_record, staging_row }` |

### Generic data query
| Method | Path | Notes |
|---|---|---|
| `POST` | `/api/data/query` | Body: `{ table, columns?, filters?, sort?, group_by?, aggregations?, having?, joins?, pivot?, limit?, offset?, include_total? }`. Only allow-listed tables/columns via `TABLE_PERMISSION` (checked per joined table too); every call audited. |

Filter ops: `eq ne lt lte gt gte like ilike in between isnull notnull`, plus `{"or": [{...},{...}]}` for OR-combinations.

**Example — filter + sort:**
```json
{
  "table": "CORP_BOND_PRICE",
  "columns": ["security_code", "issuer_name", "yield_pct"],
  "filters": { "issuer_name": { "op": "like", "value": "%FINANCE%" } },
  "sort": [{ "column": "yield_pct", "desc": true }],
  "limit": 10
}
```

**Example — aggregation + HAVING (post-aggregation filter on the alias):**
```json
{
  "table": "CORP_BOND_PRICE",
  "group_by": ["issuer_name"],
  "aggregations": [{ "column": "yield_pct", "function": "AVG", "alias": "avg_yield" }],
  "having": { "avg_yield": { "op": "gt", "value": 12 } },
  "sort": [{ "column": "avg_yield", "desc": true }]
}
```

**Example — cross-table JOIN** (all column refs must be qualified `Table.column`; each joined table's read permission is enforced):
```json
{
  "table": "CORP_BOND_PRICE",
  "columns": ["CORP_BOND_PRICE.security_code", "FEED_UPLOAD.source_file_name", "FEED_UPLOAD.uploaded_by"],
  "joins": [{
    "table": "FEED_UPLOAD",
    "join_type": "INNER",
    "on": [{ "left": "feed_id", "right": "feed_id" }]
  }],
  "limit": 10
}
```
`join_type`: INNER | LEFT | RIGHT | FULL. System tables (`FEED_UPLOAD`, `DATA_LINEAGE`, `VALIDATION_FINDING`, …) are joinable for lineage-style queries.

### Admin
| Method | Path | Notes |
|---|---|---|
| `GET`  | `/api/dashboard` | summary counters |
| `POST` | `/api/admin/retention/run` | apply retention policy (manual for now) |
| `POST` | `/api/admin/views/refresh` | rebuild the per-target-table SQL views |
| `GET`  | `/api/admin/metrics` | row counts across the tables that matter |
| `GET`  | `/api/admin/health/db` | DB integrity check |

## Security model

- **Auth:** JWT (HS256), sent via `Authorization: Bearer …`. Passwords hashed with argon2id.
- **Session policy:** configurable TTL (`JWT_TTL_SECONDS`), account lockout after N failures (`MAX_FAILED_ATTEMPTS`), auto-unlock after `LOCKOUT_MINUTES`.
- **Roles:** `STANDARD_USER` (upload, view), `OPERATIONS_USER` (load, reload, ingest), `ADMINISTRATOR` (configure, revert, manage users).
- **Query API defenses:** allow-listed tables and columns only. Every query flows through sea-query's parameterized binder — no string concatenation from request input reaches SQL. Attempts to name unknown tables or use non-allow-listed columns return `400`.
- **File integrity:** every uploaded file's SHA-256 is stored in `FEED_UPLOAD.checksum_sha256`, and byte-identical duplicates are refused with `409`.

**One important note for production hardening:** the current build ships with an *ephemeral* `JWT_SECRET` if `.env` doesn't set one — sessions won't survive a restart in that mode. Always set a stable secret via `openssl rand -hex 32` before deploying anywhere real.

## Configuration reference

All persistent config lives in DB tables under `FEED_TYPE_CONFIG` etc. Env vars only cover process-level concerns:

| Where | What lives here |
|---|---|
| `.env` (root) | JWT secret, admin bootstrap creds, ports, log level |
| `postgres-data` (docker volume) | Everything else — every config table, every audit row, every user, every target record |
| `backend/data/inbox/<src>/<feed>/` | Drop folders scanned by "Fetch latest" |
| `backend/data/uploads/<feed_id>/` | Immutable copies of every uploaded file (kept for the file's retention period) |
| `backend/migrations/*.sql` | Schema and seed data — read at startup, embedded at compile time |

## Repository layout

```
├── docker-compose.yml           # 4 services: postgres, backend, frontend, pgadmin
├── pgadmin-servers.json         # pre-seeded pgAdmin connection to the postgres service
├── .env.example                 # copy to .env
├── .gitattributes               # forces LF line endings (Windows-safe)
├── .gitignore
├── README.md                    # you are here
├── SPEC.md                      # full functional requirements
├── AGENTS.md                    # onboarding brief for AI coding agents
├── CORP_BOND.csv                # sample: real BSE corp-bond file (356 rows, incl. genuine data-quality issues)
│
├── scripts/
│   ├── setup-feed.sh            # transactional YAML→SQL feed bootstrapper (--dry-run supported)
│   ├── setup-feed.bat           # Windows wrapper (WSL / git-bash)
│   ├── example-feed.yaml        # working NSE/CORPBOND config matching CORP_BOND.csv
│   └── README.md                # YAML schema + rollback recipe
│
├── backend/
│   ├── Dockerfile               # multi-stage: rust:1-slim build → debian:slim runtime
│   ├── .dockerignore
│   ├── Cargo.toml
│   ├── migrations/              # SQLx migrations (Postgres dialect), run on startup
│   │   ├── 20260627000001_init.sql              # §5 schema
│   │   ├── 20260627000002_seed_roles.sql        # the 3 roles (only remaining seed)
│   │   ├── 20260627000003..7                    # emptied seeds kept for version continuity + ingestion cols
│   │   └── 20260702000008_staging.sql           # is_staging flag
│   └── src/
│       ├── main.rs, config.rs, db.rs, error.rs, bootstrap.rs, state.rs
│       ├── auth/                # JWT + argon2 + middleware
│       ├── models/              # SQLx FromRow types
│       ├── services/
│       │   ├── csv_parser.rs, file_storage.rs
│       │   ├── ingestion.rs     # stage_file (shared by upload + scan) + scan_all_feeds
│       │   ├── mapping_engine.rs, transforms.rs
│       │   ├── validation_engine.rs
│       │   ├── load_engine.rs, revert_engine.rs, view_builder.rs
│       │   └── query_engine.rs  # filters/sort/agg/HAVING/OR/joins/pivot + permission checks
│       └── api/                 # thin HTTP handlers incl. permissions, staging,
│                                # inspect (CSV header extractor), db_overview, ingestion
│
└── frontend/
    ├── Dockerfile               # node:22 build → nginx:1.27 serve
    ├── nginx.conf               # SPA fallback + /api reverse-proxy
    ├── .dockerignore
    ├── vite.config.ts           # dev proxy: /api → 127.0.0.1:8080
    └── src/
        ├── api/                 # axios clients (auth, uploads, configs, ingestion, permissions, …)
        ├── auth/                # AuthContext + ProtectedRoute
        ├── components/          # DataTable, Badge
        └── pages/               # Login, Shell, Dashboard (w/ onboarding empty-state), Uploads,
                                 # Configs, Validations (w/ force-load), Audit, Query,
                                 # DbOverview, Permissions, Users, Documentation (MRDCP)
```

## Deferred / roadmap

**In-code but not fully wired:**

- `AUTO_VALIDATE` / `AUTO_LOAD` modes on `FEED_TYPE_CONFIG.auto_ingest_mode` — column and CHECK constraint accept them; scanner currently always stops at `STAGE_ONLY`. Wiring is ~20 lines in `services/ingestion.rs::stage_file`.
- Scheduled scan — no cron currently. Wrap `POST /api/ingestion/scan` in `tokio_cron_scheduler` or a system-cron `curl` when ready.
- Retention job — endpoint exists (`POST /api/admin/retention/run`), not on a timer.
- `REFERENCE_LOOKUP` validation — rule type exists in `VALIDATION_RULE_CONFIG.rule_type`, but the engine treats it as a no-op stub.
- Pivot pushdown — pivot in `/api/data/query` currently runs client-side over a long-form fetch. Works but not optimized.

**Not built:**

- ~~Postgres migration~~ — **done in Phase 3.** DB is now `postgres:16-alpine`.
- **XLSX upload** — CSV / TSV / PIPE only. Add `calamine` when needed.
- **Custom-transform / custom-SQL-validation UI** — those live in code and are referenced by name in config. Authoring UI is deferred.
- **DB-level key enforcement** — primary/candidate keys are enforced at the application layer during load, not as SQL `UNIQUE` constraints on target tables. Spec §9 #5.

## Troubleshooting

**Docker build fails compiling Rust.** The first build takes 5–8 minutes on a Mac (Rust release build in a container). Watch progress: `docker compose build --progress=plain`. If it fails on the `cargo build --release --locked` step, check `backend/Cargo.lock` exists.

**"Fetch latest" reports "drop folder does not exist".** Create the folder on the host: `mkdir -p backend/data/inbox/NSE/TRADE`. In Docker, the container path is `/app/data/inbox/NSE/TRADE` and it's bind-mounted from `./backend/data/inbox/NSE/TRADE`.

**"a file with this checksum has already been uploaded".** That's the §6.5 duplicate check working correctly. Either revert the existing feed (which excludes it from the dup check) or drop a file with different bytes.

**Backend logs "JWT_SECRET not set — generated an ephemeral secret".** You forgot to set `JWT_SECRET` in `.env`. Every restart will invalidate all existing tokens. Fix: `echo "JWT_SECRET=$(openssl rand -hex 32)" >> .env && docker compose up -d`.

**Container health status stays `starting`.** For the backend, normal for the first ~20s (waits for postgres healthy, then runs migrations + view refresh). If past 60s, `docker compose logs backend`.

**Postgres won't accept connections.** `docker compose logs postgres` — usually a permissions issue on the `postgres-data` volume. `docker compose down -v` and back up wipes it clean.

**"Validation FAILED — duplicate primary key".** The file genuinely has duplicate key values (the bundled `CORP_BOND.csv` sample deliberately does). Options: fix the data, lower the rule severity to WARNING, or use the **force-load panel** on the Validations page to bypass specific rules for that one load (fully audited via `FORCE_LOAD` rows in `FEED_AUDIT`).

**"transform/coerce failed: DATE parse ... trailing input".** Your date column carries a timestamp (`7/1/2026 12:00:00 AM`) but the transformation's `from` pattern is date-only. Include time specifiers: `{"op":"DATE","from":"%m/%d/%Y %I:%M:%S %p","to":"%Y-%m-%d"}`.

---

Licensed for internal use.
