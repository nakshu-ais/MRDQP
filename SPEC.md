# Market Risk Data Quality, Lineage & Query Platform — Build Spec

## 0. How to use this document with Claude Code

This is a large multi-module system. Don't paste the whole thing into one prompt and expect a finished app — Claude Code will do much better if it builds incrementally and you check in after each phase.

Recommended workflow:
1. Save this file as `SPEC.md` (or `CLAUDE.md`) in your project root.
2. Open Claude Code in that directory.
3. Prompt: *"Read SPEC.md. Build Phase 1 only. Scaffold the project, set up the database schema from Section 5, and confirm it runs before doing anything else."*
4. After each phase works, move to the next: *"Now build Phase 2 from SPEC.md."*
5. Keep this file updated if you change any decision (DB choice, auth approach, etc.) — Claude Code will treat it as the source of truth.

If you'd rather build a thin vertical slice first (upload → validate → load → query for one feed type) and add breadth later, say so explicitly — that's usually faster to get to something demoable than going module-by-module.

---

## 1. Objective

A locally-hosted web app that ingests Market Risk data feeds (NSE, BSE, NSDL, ...), validates them against configurable rules, loads only validated data into target tables, and exposes everything downstream needs through one generic JSON query API — with full audit, lineage, and revert/reload support. No external integrations; internal network only.

## 2. Non-negotiable constraints

- **No file ever loads directly into a target table.** Path is always: File → Staging → Mapping → Validation → Target.
- **No partial loads.** If any rule with severity ERROR fails, the entire file load fails. WARNING-only failures allow a user to review and proceed.
- **Config over code.** Field mappings and validation rules live in database config tables and must be editable without redeploying code.
- **Everything is auditable.** Every row in every target table must be traceable back to (feed, source file, source row, uploader, load time, current active/reverted state).
- **Local only.** No outbound internet calls, no SaaS dependencies. Everything runs on local infra.

## 3. Recommended tech stack

| Layer | Choice | Notes |
|---|---|---|
| Backend | Rust, Axum | async (Tokio), strong typing — good fit for a state-machine-heavy pipeline like the feed lifecycle |
| DB access | SQLx (async, compile-time-checked SQL) + sea-query as the dynamic query builder for Section 6.14 | SQLite to start; swap to PostgreSQL later via a driver feature flag/connection string — never hand-build SQL strings, especially for the generic query API |
| File parsing | `csv` + `serde` crates | CSV parsing, dtype checks, validation logic; add `rust_xlsxwriter`/`calamine` if Excel import/export is needed |
| Auth | JWT (`jsonwebtoken` crate), `argon2` password hashing | session timeout + account lockout per Section 6.13 |
| Frontend | React + TypeScript + Vite | separate SPA; talks to the Rust backend purely as a REST/JSON API — no server-rendered templates |
| Data grids | TanStack Table (or AG Grid for built-in CSV/Excel export) | needed for the Validation Error Grid and Investigation screens |
| Background work | `tokio::spawn` tasks for now | no external queue (e.g. RabbitMQ) needed at this scale; add a simple job-status table if you need the resume/recovery behavior in 6.15 |

Tradeoff to be aware of: Rust buys real performance and compile-time safety, but the config-driven mapping, validation, and generic-query engines (Phases 3, 4, 8) are inherently more boilerplate-heavy in a statically typed language with no runtime reflection than they'd be in something like Python. Budget more time for those three phases than you would on a dynamic-language stack.

## 4. Architecture

```
CSV File → File Repository → Staging Tables → Field Mapping Engine →
Validation Engine → Target Tables → Audit & Lineage Tables →
Generic Query API → Downstream Risk Systems
```

Every box above is a real, separately testable component — not a single pipeline function. Mapping and validation in particular must be driven by config tables, not hardcoded per source system.

## 5. Data model

Group tables by purpose. Treat these as a starting schema — Claude Code should generate full DDL/SQLx models with appropriate types, FKs, and indexes (especially on `feed_id`, `business_date`, `source_system`, `instrument_id`, and now `schema_id`).

**Config tables** (admin-editable, drive behavior without code changes)
- `FEED_TYPE_CONFIG` — source system + feed type → file format, delimiter, header row, naming pattern, max file size/record count, duplicate-load mode, allow reload, allow feed ID reuse, retention period, downstream-consumption flag
- `TARGET_SCHEMA_CONFIG` — one row per target schema/table a feed configuration loads into: schema ID, source system, feed type, target schema name, target table name, load sequence, active flag, effective/expiry date. A single feed can have multiple active rows here — this is what enables multi-schema fan-out (Section 6.3).
- `FIELD_MAPPING_CONFIG` — source system, feed type, **schema ID** (which `TARGET_SCHEMA_CONFIG` row this mapping belongs to), **mapping group**, source column, target column, data type, mandatory flag, default value, transformation rule, effective/expiry date, mapping version, active flag
- `KEY_MAPPING_CONFIG` — primary/candidate key definitions, scoped per target schema: key mapping ID, schema ID, key type (PRIMARY/CANDIDATE), key name, column name, key sequence (for composite keys), active flag, effective/expiry date
- `VALIDATION_RULE_CONFIG` — rule name, scope (file/structural/data quality/count), rule type, parameters, severity (ERROR/WARNING), source system, feed type, active flag, version

**Pipeline / operational tables**
- `FEED_UPLOAD` — feed ID, source system, feed type, source file name, business date, comments, upload timestamp, uploaded by, file size, checksum (SHA-256), file version, storage path, status
- `FILE_STORAGE` — pointer/metadata for the physical file on disk
- `STAGING_<feed_type>` (or one generic `STAGING_RECORD` with a JSON/key-value payload) — feed ID, source system, feed type, business date, source file name, source row number, upload timestamp, raw column values
- `TARGET_<feed_type>` tables (e.g. `MARKET_PRICE`, `POSITION`, `SECURITY_MASTER`) — business columns + feed ID, parent feed ID, source system, feed type, business date, source file name, source row number, upload/load timestamp, active flag, record version
- `FEED_STATUS_HISTORY` — feed ID, status, changed by, changed at (every transition through the lifecycle in Section 6.8)

**Audit / lineage tables**
- `FEED_AUDIT` / `FEED_RECORD_AUDIT` — every state-changing action against a feed or record
- `DATA_LINEAGE` — explicit source-row → target-row mapping: feed ID, source row number, **schema ID, target schema, target table**, and a serialized **target record key** (the resolved primary key value for that row) — scoped per target schema so a single source row can be traced into each of the schemas it fanned out into (Section 6.3)
- `REVERT_HISTORY` — feed ID, reverted by, revert reason, reverted timestamp, reverted flag

**Query / security tables**
- `QUERY_DEFINITION` — saved/templated queries
- `QUERY_AUDIT` — every call to the generic query API: query ID, requester, payload, execution time, row counts
- `TABLE_PERMISSION` / `COLUMN_PERMISSION` — role-based table/column-level authorization for the query API

**User/role tables**
- `USER_MASTER`, `ROLE_MASTER`, `USER_ROLE`

**Reference data**
- `REFERENCE_DATA` — for reference/lookup validations (valid ISINs, instrument IDs, etc.)

## 6. Functional requirements by module

### 6.1 File Upload
Upload screen capturing: source system, feed type, source file name, business date, feed ID, optional comments (all mandatory except comments). System auto-captures: upload timestamp, uploaded-by, file size, checksum, file version, storage path. Both file and metadata are persisted — file goes to a repository path, metadata to `FEED_UPLOAD`.

### 6.2 Feed Configuration
Admin screen to configure, per source system + feed type: file format, delimiter, header row number, naming pattern, max file size, max record count, duplicate-load rules, allow-reload flag, allow-feed-ID-reuse flag, retention period, downstream-consumption flag. Stored in `FEED_TYPE_CONFIG`.

### 6.3 Source-to-Target Field Mapping
Per source system + feed type + mapping version, map each source column to a target column with: data type, mandatory flag, default value, transformation rule, effective/expiry date, active flag. Must support versioning (multiple mapping versions over time, only one active per effective date range).

Supported transformations: date conversion, trim, upper/lower case, default-value assignment, lookup, derived columns, concatenation, and a pluggable "custom function" hook (named function registered in code, referenced by name from config — this is the one place code is involved, but the *mapping itself* stays config-driven).

**Multi-schema fan-out.** A single feed configuration can map into more than one target schema/table — e.g. one `SECURITY_MASTER` upload populating `RISK_SCHEMA.SECURITY_MASTER`, `REFERENCE_SCHEMA.INSTRUMENT`, and `ANALYTICS_SCHEMA.SECURITY_REFERENCE` from the same staged data:

```
SECURITY_MASTER Feed
        |
        +----> RISK_SCHEMA.SECURITY_MASTER
        |
        +----> REFERENCE_SCHEMA.INSTRUMENT
        |
        +----> ANALYTICS_SCHEMA.SECURITY_REFERENCE
```

Each target schema is its own row in `TARGET_SCHEMA_CONFIG` and has fully **independent** field mappings, transformation rules, validation rules, and key definitions — they only share the source feed and staging data. `FIELD_MAPPING_CONFIG` rows carry the `schema_id` they belong to (plus a `mapping_group`), so three independent sets of column mappings can be active for the same feed at once.

**Configurable keys.** Each `TARGET_SCHEMA_CONFIG` row has its own key definitions in `KEY_MAPPING_CONFIG`:
- **Primary key** — single column or composite (column order set by `key_sequence`).
- **Candidate keys** — one or more alternative column combinations, used for duplicate detection and business validations, independent of the primary key.

Example, for the `SECURITY_MASTER` feed loading into `RISK_SCHEMA.SECURITY_MASTER`:
- Primary key: `ISIN`
- Candidate keys: `(ISIN, BUSINESS_DATE)`, `(INSTRUMENT_ID, BUSINESS_DATE)`

Keys are effective-dated like mappings — changing from a single-column to a composite key (or onboarding a new schema entirely) must be a config change, never a code change.

**Updated processing flow** (the mapping engine fans out per schema before validation):
```
CSV File → File Repository → Staging → Mapping Engine
                                          ├── Schema 1 → Target Table A
                                          ├── Schema 2 → Target Table B
                                          └── Schema 3 → Target Table C
                                          → Validation Engine → Target Tables → Audit & Lineage
```

**Per-schema load behavior**, run for every target schema configured on a feed:
1. Read that schema's mapping configuration.
2. Apply that schema's transformations.
3. Resolve that schema's configured primary/candidate keys.
4. Run that schema's validations.
5. Load into that schema's target table.
6. Write lineage records for that schema (Section 6.10).

**Failure handling stays feed-wide, not schema-wide.** If any one schema's load fails with an ERROR, the entire feed load fails — every configured schema for that feed rolls back together, in a single transaction. There's no valid state where Schema 1 loaded but Schema 2 didn't; this is the same "no partial loads" rule from Section 2, just applied across schemas instead of across rows.

### 6.4 Staging Layer
Every uploaded file lands in staging before anything else touches it. Each staging record carries feed ID, source system, feed type, business date, source file name, source row number, upload timestamp, and the original (unmapped, untransformed) column values.

### 6.5 Validation Engine
All rules are configurable rows in `VALIDATION_RULE_CONFIG`, not hardcoded per feed.

| Category | Examples |
|---|---|
| File-level | format, empty file, size limit, header check, delimiter check, naming convention, duplicate-file-by-checksum |
| Structural | mandatory columns present, missing/extra columns, column sequence |
| Data quality | mandatory/null checks, data type, date format, string length, numeric precision, duplicate records, invalid identifiers, negative values, range checks, cross-field rules, reference-data lookups, business rules, custom SQL |
| Record count | min/max/expected count, control totals |

Every rule has a severity: `ERROR` or `WARNING`.
- Any ERROR → whole file load fails, nothing loads. No partial loads, ever.
- Only WARNINGs → user can review and explicitly choose to proceed.

### 6.6 Validation Results Screen
Summary: total / passed / failed / warning record counts, validation duration, overall status. Error grid: row number, source column, target column, validation message, severity, rule name — with search, filter, sort, and CSV/Excel export.

### 6.7 Database Load + duplicate prevention
Loads validated staging rows into target tables. Every target row carries feed ID, parent feed ID, source system, feed type, business date, source file name, source row number, upload/load timestamps, active flag, record version.

Duplicate handling is configurable per feed type:
- **Strict mode**: only one active load allowed for (source system + business date + feed type).
- **Flexible mode**: multiple loads allowed under different feed IDs.
- File-level duplicate detection always uses checksum, regardless of mode.

When a feed maps to multiple target schemas (Section 6.3), this load step runs once per configured schema, all inside one transaction — see the per-schema load behavior there.

### 6.8 Feed lifecycle

```
UPLOADED → VALIDATING → VALIDATION_FAILED
                      → VALIDATED → LOADING → LOAD_FAILED
                                            → LOADED → CERTIFIED → CONSUMED
LOADED/CERTIFIED/CONSUMED → REVERTING → REVERTED → RELOADING → RELOADED
(any active feed) → ARCHIVED (per retention policy)
```
Every transition is written to `FEED_STATUS_HISTORY` with actor and timestamp.

### 6.9 Revert & reload
- Only feeds in `LOADED`, `CERTIFIED`, or `CONSUMED` can be reverted, and only if not already reverted.
- Revert reason is mandatory; restricted to authorized users; entire operation runs in one transaction.
- Effect: `ACTIVE_FLAG='N'`, `REVERTED_FLAG='Y'`, `REVERTED_TIMESTAMP`, `REVERTED_BY` on every affected target row.
- Reload = new upload with a new feed ID, linked back via `PARENT_FEED_ID` to the reverted feed. (e.g. F1001 initial load → F1002 reload with `PARENT_FEED_ID = F1001`.)

### 6.10 Audit & lineage
Every loaded row must answer, without ambiguity: which source system, which file, which row, who loaded it, was it reverted/reloaded, and where the data currently lives downstream. This is the join of `FEED_UPLOAD` + `STAGING` + `TARGET` + `DATA_LINEAGE` + `FEED_STATUS_HISTORY` + `REVERT_HISTORY` — make sure the keys (`feed_id`, `source_row_number`) are consistent across all of them so this join is actually possible.

For feeds with multiple target schemas, `DATA_LINEAGE` also carries `schema_id`, `target_schema`, `target_table`, and a serialized `target_record_key` per row, so the trace extends one level deeper: `Source File → Source Row → Schema → Target Table → Target Record`. A single source row can legitimately have multiple lineage entries — one per schema it fanned out into.

### 6.11 Investigation & drill-down
Search by feed ID, source system, business date, feed type, instrument ID, ISIN, or source file name. Drill-down path:
`Risk calculation → target record → feed ID → source file → source row → original CSV value → validation results → load/revert history`.

### 6.12 Dashboard
Cards: files uploaded today, successful loads, failed loads, reverted feeds, pending-validation files, total records loaded today, validation errors, warning count.

### 6.13 User management & RBAC
Roles: **Standard User** (upload, validate, view history), **Operations User** (load, reload), **Administrator** (configure mappings/rules, revert feeds, manage users). Auth requirements: password policy, session timeout, account lockout after N failed attempts, password reset, full RBAC enforcement on every endpoint.

### 6.14 Generic Data Query API

**`POST /api/data/query`** — the single endpoint downstream systems use to read anything.

Capabilities: column selection, filters, sort, pagination, aggregation, group-by, pivot, joins, saved queries/templates, and lineage queries (i.e. the drill-down in 6.11 should be queryable through this same endpoint, not a separate bespoke one).

Plain retrieval example:
```json
{
  "table": "MARKET_PRICE",
  "columns": ["instrumentId", "price", "businessDate"],
  "filters": { "businessDate": "2026-06-23", "sourceSystem": "NSE" }
}
```

Pivot example:
```json
{
  "table": "MARKET_PRICE",
  "rows": ["instrumentId"],
  "columns": ["businessDate"],
  "values": [{ "column": "price", "function": "MAX" }]
}
```

Every response includes metadata: query ID, execution time, total records, returned records, plus the data payload.

Security (all mandatory, not optional):
- Table-level and column-level authorization tied to the caller's role.
- Optional row-level security hooks.
- Strict query validation — only allow-listed tables/columns/functions, parameterized queries only, **no raw SQL string concatenation from request input** (this is the SQL-injection surface; build the query through a parameterized builder like `sea-query`, bound and executed via SQLx — never via `format!`/string concatenation).
- Configurable per-role query limits (max rows, timeout).
- Every call logged to `QUERY_AUDIT`.

### 6.15 Monitoring & recovery
System logs, validation duration, load duration, error logs, automatic rollback on failure, resume capability for interrupted jobs, basic health endpoint, failed-job recovery/retry.

### 6.16 Retention policy

| Item | Retention |
|---|---|
| Uploaded files | 90 days |
| Validation reports | 180 days |
| Application logs | 90 days |
| Audit history | 7 years |

Implement as a scheduled/cron-style cleanup job — doesn't need to be real-time.

---

## 7. Suggested build phases

Each phase should be independently runnable and demoable before moving to the next.

1. **Foundation** — project scaffold (backend + frontend), DB schema from Section 5, basic auth/login, empty shell UI.
2. **Upload + Staging** — file upload screen, feed config CRUD, file lands in repository + `FEED_UPLOAD`, parsed into staging.
3. **Mapping engine** — `TARGET_SCHEMA_CONFIG`, `FIELD_MAPPING_CONFIG`, and `KEY_MAPPING_CONFIG` CRUD, plus an engine that applies each target schema's mappings/transformations/keys from staging independently (no load yet — transform + key resolution + preview, per schema).
4. **Validation engine** — rule config CRUD, run rules against staged/mapped data, validation results screen with error grid + export.
5. **Load + duplicate prevention + lifecycle** — load into every configured target schema/table for a feed within a single transaction (Section 6.3), enforce strict/flexible duplicate modes, implement the full status state machine.
6. **Audit, lineage, revert, reload** — wire up `DATA_LINEAGE` (including its per-schema `schema_id`/`target_schema`/`target_table`/`target_record_key` columns), `FEED_AUDIT`, `REVERT_HISTORY`; implement revert and reload end-to-end across every target schema a feed touches.
7. **Investigation & drill-down UI** — search + drill-down screens built on top of what Phase 6 created.
8. **Generic Query API** — the `/api/data/query` endpoint with filters/agg/pivot/joins, plus table/column authorization and query audit logging.
9. **Dashboard + user management** — summary cards, full RBAC, password policy/lockout/reset.
10. **Monitoring, retention, hardening** — logs, rollback/resume, retention cleanup jobs, and a pass over the SQL-injection/authz checks in 6.14.

## 8. Definition of done

- A file with a bad row (e.g. negative price) fails the whole load with a clear error grid; a file with only warnings can be proceeded past.
- No data ever appears in a target table without a corresponding staging row and lineage entry.
- A loaded feed can be reverted, then reloaded under a new feed ID linked to the original via `parent_feed_id`, and the UI shows that full history.
- Given a value in a target table, the investigation screen can walk back to the exact source file and row that produced it.
- `/api/data/query` can do a plain filtered select and a pivot/aggregation against the same table, enforces table/column permissions per role, and rejects anything that isn't a allow-listed table or column.
- Adding a new source system or feed type requires only new config rows (mapping + validation), not new code.
- A `SECURITY_MASTER`-style feed configured with three target schemas loads all three from one upload, each with its own mappings/keys/validations, succeeding or failing together as one transaction — and lineage shows which schema produced which target row.

## 9. Decisions Claude Code should flag rather than assume

- Final choice of SQLite vs PostgreSQL if you expect concurrent multi-user load testing soon (SQLite struggles under concurrent writes).
- Whether to use SQLx + sea-query throughout (assumed above, for the flexibility the dynamic query API in 6.14 needs) or a higher-level ORM like SeaORM/Diesel for the simpler CRUD-heavy config tables, falling back to sea-query only for the query API itself.
- Whether target tables should be one-per-feed-type (e.g. `MARKET_PRICE`, `POSITION`) or a single generic EAV-style target table — the spec assumes one-per-feed-type for query performance and clarity, but flag if that changes.
- Whether "custom transformation functions" and "custom SQL validations" need a UI for non-developers to author them, or whether registering them in code (referenced by name from config) is acceptable for v1.
- Whether `KEY_MAPPING_CONFIG` primary/candidate keys should be enforced as real DB-level unique constraints/indexes on each target table (stronger integrity, harder to change live) or checked only at application level during load (more flexible across effective-dated key changes, weaker protection against out-of-band writes). The spec doesn't assume either — flag your preference before Phase 3.
