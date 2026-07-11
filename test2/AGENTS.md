# AGENTS.md — Briefing for AI Coding Agents

> This file is read by AI coding assistants (Claude Code, Cursor, Copilot, Aider, etc.) that open this repository. If you are a human, `README.md` is what you want. This file describes conventions, invariants, and the mental model needed to make correct changes.

## TL;DR — the 60-second briefing

- **What:** A locally-hosted Market Risk data-quality / lineage / query platform. Ingests CSV feeds → validates → loads into target tables → serves via one generic JSON query API. Full audit + revert/reload support.
- **Stack:** Rust (Axum + SQLx + sea-query) backend on `:8080`, React 19 + Vite 8 SPA served through nginx on `:8081`, **Postgres 16** on `:5433` (named volume `postgres-data`), pgAdmin4 on `:5050`, JWT auth.
- **Runs via:** `docker compose up -d --build` at repo root. Four services (`postgres`, `backend`, `frontend`, `pgadmin`).
- **DB starts EMPTY** (no seed feeds/rules/permissions — only the 3 roles). Onboard feeds via the Dashboard's empty-state wizard or `scripts/setup-feed.sh` (transactional YAML→SQL).
- **Ground truth for behavior:** [`SPEC.md`](./SPEC.md). Ground truth for wiring: the source. Ground truth for state after each phase: the DB.
- **All 10 spec phases + drop-folder ingestion are shipped.** No pending TODOs in code.

## Non-negotiable invariants — never violate

These are the load-bearing rules the whole design rests on. Break one and you break the audit story.

1. **No file ever loads directly into a target table.** Path is *always*: File → `FILE_STORAGE` → `STAGING_RECORD` → mapping engine → validation engine → `TARGET_RECORD` (+ `DATA_LINEAGE`). Any shortcut around this breaks lineage.
2. **No partial loads.** If any ERROR-severity validation fires on any target schema of a feed, the entire feed's load rolls back — every configured schema together, one DB transaction. See `services/load_engine.rs`.
3. **Config over code.** New feed types, new columns, new validation rules → new rows in `FEED_TYPE_CONFIG` / `TARGET_SCHEMA_CONFIG` / `FIELD_MAPPING_CONFIG` / `KEY_MAPPING_CONFIG` / `VALIDATION_RULE_CONFIG`. Never hard-code per-source logic. The only code touch-point is registering a *custom transformation* or *custom validation* function by name in `services/transforms.rs`.
4. **Never build SQL via string concatenation from request input.** Every dynamic query is composed through `sea-query`, bound via SQLx. See `services/query_engine.rs`. Any allow-list bypass here is a SQL-injection CVE.
5. **Every mutation goes through `services/`, not directly in `api/`.** API handlers parse input, call a service, format the response. Business logic lives in `services/*.rs`. When you're tempted to inline logic in a handler, resist.

## Repository map

```
test2/
├── docker-compose.yml           # orchestrates the four services
├── pgadmin-servers.json         # pre-seeded pgAdmin connection
├── scripts/                     # setup-feed.sh/.bat + example-feed.yaml + README (feed bootstrap)
├── .env.example                 # copy to .env (docker-compose loads it)
├── README.md                    # human-facing onboarding
├── SPEC.md                      # full functional requirements — the "why"
├── AGENTS.md                    # you are here
│
├── backend/
│   ├── Cargo.toml, Cargo.lock   # exact deps: axum, sqlx, sea-query, argon2, jsonwebtoken, regex, chrono, uuid
│   ├── Dockerfile               # multi-stage: rust:1-slim build → debian:slim runtime, non-root `app` user
│   ├── .dockerignore
│   ├── .env.example             # for native `cargo run` dev mode
│   ├── migrations/              # SQLx migrations, Postgres dialect (embedded at compile via `sqlx::migrate!()`)
│   │   ├── 20260627000001_init.sql              # §5 schema (config, pipeline, audit/lineage, query/security, users)
│   │   ├── 20260627000002_seed_roles.sql        # the 3 roles — the ONLY remaining seed
│   │   ├── 20260627000003_seed_feeds.sql        # emptied (no feed seeds); kept for version continuity
│   │   ├── 20260627000004_validation.sql        # VALIDATION_RUN + VALIDATION_FINDING tables (rule seeds removed)
│   │   ├── 20260627000005_target_record.sql
│   │   ├── 20260627000006_query_perms.sql       # emptied (no default grants); kept for version continuity
│   │   ├── 20260701000007_ingestion.sql         # drop_folder_path + auto_ingest_mode columns
│   │   └── 20260702000008_staging.sql           # is_staging flag on TARGET_SCHEMA_CONFIG
│   ├── src/
│   │   ├── main.rs, config.rs, db.rs, error.rs, bootstrap.rs, state.rs
│   │   ├── auth/                # JWT + argon2 + AuthenticatedUser extractor
│   │   ├── models/              # SQLx FromRow types (one file per table)
│   │   ├── services/            # ALL business logic lives here
│   │   │   ├── csv_parser.rs
│   │   │   ├── file_storage.rs
│   │   │   ├── ingestion.rs     # stage_file() (shared by upload+scan) + scan_all_feeds()
│   │   │   ├── transforms.rs    # named transformation functions
│   │   │   ├── mapping_engine.rs
│   │   │   ├── validation_engine.rs
│   │   │   ├── load_engine.rs
│   │   │   ├── revert_engine.rs
│   │   │   ├── view_builder.rs
│   │   │   └── query_engine.rs
│   │   └── api/                 # HTTP handlers — thin, delegate to services
│   │       ├── mod.rs           # route composition
│   │       ├── uploads.rs, feeds.rs, ingestion.rs, inspect.rs, docs.rs, apikeys.rs
│   │       ├── feed_type_config.rs, target_schema_config.rs,
│   │       ├── field_mapping_config.rs, key_mapping_config.rs, validation_rule_config.rs
│   │       ├── validations.rs, audit.rs, query.rs, permissions.rs, staging.rs
│   │       ├── dashboard.rs, db_overview.rs, users.rs, admin.rs
│   └── data/                    # bind-mounted from host: uploads/ (immutable copies) +
│       └── inbox/<SRC>/<FEED>/  # drop folders for "Fetch latest" (created per feed config)
│
└── frontend/
    ├── Dockerfile               # node:22 build → nginx:1.27 serve
    ├── nginx.conf               # SPA fallback + /api reverse-proxy
    ├── package.json, tsconfig*, vite.config.ts, index.html
    └── src/
        ├── main.tsx, App.tsx, index.css
        ├── api/                 # axios clients — one file per resource
        │   ├── client.ts        # base URL + token interceptor
        │   └── auth.ts, uploads.ts, configs.ts, ingestion.ts, inspect.ts,
        │       validations.ts, audit.ts, query.ts, dashboard.ts, users.ts,
        │       dbOverview.ts, permissions.ts, staging.ts, docs.ts, apikeys.ts
        ├── auth/                # AuthContext + ProtectedRoute
        ├── components/          # DataTable, Badge
        └── pages/               # LoginPage, Shell, DashboardPage (w/ onboarding empty-state),
                                 # UploadsPage, ConfigsPage (CRUD + CSV inspector),
                                 # ValidationsPage (w/ force-load panel), AuditPage, QueryPage,
                                 # DbOverviewPage (staging promote/drop), PermissionsPage, UsersPage, DocumentationPage (MRDCP manual + query reference)
```

## Data model — mental model

Six categories of tables. Understand which category a table belongs to before touching it:

| Category | Tables | Rule |
|---|---|---|
| **Config** (admin-editable, drives behavior) | `FEED_TYPE_CONFIG`, `TARGET_SCHEMA_CONFIG`, `FIELD_MAPPING_CONFIG`, `KEY_MAPPING_CONFIG`, `VALIDATION_RULE_CONFIG` | Effective-dated, versioned, `active_flag`. Change via config CRUD. Never bypass. |
| **Pipeline** (each upload's lifecycle) | `FEED_UPLOAD`, `FILE_STORAGE`, `STAGING_RECORD`, `TARGET_RECORD`, `FEED_STATUS_HISTORY` | Immutable-ish: writes only via service functions. Reads via API. |
| **Audit/lineage** | `FEED_AUDIT`, `FEED_RECORD_AUDIT`, `DATA_LINEAGE`, `REVERT_HISTORY` | Append-only. **Never delete rows here.** |
| **Query/security** | `QUERY_DEFINITION`, `QUERY_AUDIT`, `TABLE_PERMISSION`, `COLUMN_PERMISSION` | Backing store for the generic query API. |
| **Users/roles** | `USER_MASTER`, `ROLE_MASTER`, `USER_ROLE` | 3 seeded roles: `STANDARD_USER`, `OPERATIONS_USER`, `ADMINISTRATOR`. |
| **Reference** | `REFERENCE_DATA` | Lookup values for `REFERENCE_LOOKUP` validation (v1 stub). |

**Feed lifecycle state machine** — every transition writes to `FEED_STATUS_HISTORY`:

```
UPLOADED → VALIDATING → VALIDATION_FAILED
                     → VALIDATED → LOADING → LOAD_FAILED
                                          → LOADED → CERTIFIED → CONSUMED
LOADED / CERTIFIED / CONSUMED → REVERTING → REVERTED → RELOADING → RELOADED
(any active feed) → ARCHIVED
```

Any new transition must be added atomically with the status-history write.

## Common tasks — recipes with file pointers

### Add a new source system or feed type
See [`README.md` § "Adding a new source system or feed type"](./README.md) — has a **full worked BSE example** including a ready-to-paste migration file. **Zero code changes** if you can express the mappings/validations in the built-in rule/transform vocabulary. If you need a novel transformation, register it in `backend/src/services/transforms.rs` by name, then reference from config.

### Add a new API endpoint
1. Create the handler in `backend/src/api/<resource>.rs` (thin — parse input, call a service, format response).
2. Register the route in that file's `pub fn routes() -> Router<AppState>`.
3. If new module: also add it to `backend/src/api/mod.rs` and merge into the `routes()` composition there.
4. Business logic → `backend/src/services/<name>.rs` — never inline in the handler.
5. Add an axios client in `frontend/src/api/<resource>.ts` (mirror the pattern of `ingestion.ts` — small, typed).
6. Wire into the relevant page in `frontend/src/pages/<Page>.tsx`.

### Add a new frontend page
1. `frontend/src/pages/<Name>Page.tsx` — one exported component.
2. Import + route in `frontend/src/App.tsx` under the protected route tree.
3. Add a sidebar entry in `frontend/src/pages/Shell.tsx`.
4. Any new CSS classes go in `frontend/src/index.css` — no CSS-in-JS convention here.

### Add a new validation rule type
1. Extend the `rule_type` match arms in `backend/src/services/validation_engine.rs`.
2. Document the `parameters` shape (JSON) — see the "Validation rule types" table in `README.md` for the existing conventions.
3. Add a row to `VALIDATION_RULE_CONFIG` (via UI, API, or a migration) referencing the new type.

### Add a new transformation
1. Add a match arm in `backend/src/services/transforms.rs::apply_transform()`.
2. Update the "Transformation rules" table in `README.md`.
3. Reference from `FIELD_MAPPING_CONFIG.transformation_rule` (either literal `"UPPER"` or `"CUSTOM:my_function_name"`).

### Add a database migration
1. New file: `backend/migrations/YYYYMMDDNNNNNN_description.sql` (timestamp *strictly greater* than the last one; the number order is what SQLx uses).
2. **Migrations are embedded at compile time via `sqlx::migrate!()`** — if `cargo build` finishes in <1s after you added the file, force a rebuild: `touch backend/src/db.rs && cargo build` (or `docker compose build backend --no-cache` for the container path).
3. Migrations run on startup, exactly once, recorded in `_sqlx_migrations`. **Never edit an applied migration** — write a new one that fixes forward.
4. Postgres dialect: `BIGSERIAL PRIMARY KEY` for surrogate ints, `BIGINT` (not INTEGER) for anything Rust reads as `i64`, timestamps stored as TEXT via `to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')`, JSON payloads stored as TEXT and cast on read via `target_payload::jsonb ->> 'col'`. Positional binds are `$1, $2, …` (not `?N`).

## Coding conventions

### Backend (Rust)
- Async everywhere. `#[tokio::main]`.
- Return types are `AppResult<T>` (defined in `error.rs`) — never `panic!` in request paths.
- SQL is written inline in `sqlx::query`/`query_as` macros with positional binds (`?1`, `?2`, …) — do NOT use string interpolation for values.
- Dynamic query composition (unknown columns, dynamic filters) → `sea-query`, then execute via `sqlx-binder`. See `services/query_engine.rs`.
- Handler pattern:
  ```rust
  async fn handler(
      State(state): State<AppState>,
      user: AuthenticatedUser,           // enforces JWT auth
      Json(body): Json<InputType>,       // last arg (axum extractor order)
  ) -> AppResult<Json<OutputType>> {
      user.require_role("ADMINISTRATOR")?; // if needed
      let out = services::something::do_work(&state, body).await?;
      Ok(Json(out))
  }
  ```
- Prefer `sqlx::query_as::<_, MyType>` over hand-mapping rows.
- Compile-time warnings: 3 pre-existing (dead fields/functions). Don't add more.

### Frontend (React 19 + TS)
- Function components only. Hooks only. No class components.
- One page per file under `pages/`. One API client per resource under `api/`.
- Errors from axios: `String(e?.response?.data?.error?.message ?? e)` — the backend's error envelope is `{ error: { code, message } }`.
- Auth: `axios` instance in `api/client.ts` injects `Authorization: Bearer <token>` automatically from `localStorage['mrp_token']`. Don't re-implement.
- Type imports: `import type { ... }` for type-only imports (TS strict + verbatim-module-syntax).
- Styling: plain CSS classes in `index.css`. No CSS-in-JS, no Tailwind here.

### Response shapes
The backend uses a **mix of envelope styles** — historical, not by design:
- Some endpoints return `T` directly (e.g. `GET /api/uploads` → `FeedUpload[]`)
- Others return `{ metadata, data }` (query endpoint)
- Others return `{ run, summary }` or `{ feed, ... }`

When wiring a new frontend call, **always inspect the actual response** with `curl` first before writing types. Don't guess from the field names.

### Error envelope
Every error response is:
```json
{ "error": { "code": "conflict", "message": "human readable" } }
```
HTTP status codes:
- `200` — success
- `400` — validation / bad input / config missing
- `401` — no/invalid token
- `403` — role check failed
- `404` — resource not found
- `409` — conflict (duplicates, illegal state transitions)
- `500` — internal error (bug)

## Testing / verification protocol

There is **no unit-test suite** in this repo — the value here is end-to-end behavior against a real DB. To verify a change:

1. **Build:** `docker compose build` (or `cargo build` in `backend/` for native dev).
2. **Run:** `docker compose up -d`.
3. **Curl the surface** you touched. Get a token via `POST /api/auth/login` and drive the endpoint.
4. **Inspect the DB:** `docker compose exec postgres psql -U mrp -d market_risk` — every observable behavior has a row somewhere.
5. **For UI changes:** open http://localhost:8081, click through the flow. If UI behavior is claimed, screenshot it — don't declare success from typecheck alone.

Type checks (`npx tsc -b`) and `cargo build --release` prove the code *compiles*. They do **not** prove the feature works. The app has to actually run.

Two small in-file unit tests exist in `services/ingestion.rs` (`naming_pattern_to_regex`, `parse_ddmmyyyy`). If you add helper functions that are pure and non-trivial, put a `#[cfg(test)]` block next to them. Don't build a broader test framework.

## Gotchas — things that will trip you up

- **`sqlx::migrate!()` is a compile-time embed.** If you add a new SQL file under `backend/migrations/` and cargo says "no changes", `touch backend/src/db.rs` and rebuild. Similarly `docker compose build backend --no-cache` for the container path.
- **API routes double-prefix trap.** `api/mod.rs` mounts children into `/api`. So an inner module's routes should be relative (`/ingestion/scan`) not absolute (`/api/ingestion/scan`) — otherwise the final path becomes `/api/api/ingestion/scan` and you get 404s.
- **The Vite dev server binds IPv6 only** at `localhost:5173` — use `localhost`, not `127.0.0.1`. Not an issue behind nginx in Docker.
- **Postgres data lives in a named docker volume.** `docker compose down` preserves it. `docker compose down -v` wipes it. Bind mount at `./backend/data` is ONLY for uploads/ and inbox/ now — no DB files.
- **The bundled `CORP_BOND.csv` sample has genuine data-quality issues** (11 duplicate date+ISIN pairs, 1 missing ISIN, `-` null-sentinels) — validation is SUPPOSED to fail on it; that's the guardrail demo. Use the force-load panel, don't weaken the rules.
- **Mapping-level `mandatory` flag is never bypassable** (structural contract); put required-ness in a `NOT_NULL` validation rule if force-load must stay possible for a feed.
- **`.gitkeep` files in the inbox are hidden files** and the scanner silently skips them (see `services/ingestion.rs::scan_all_feeds`). Any hidden-file filter change should keep this behavior.
- **The backend runs relative to CWD in the container.** `WORKDIR /app` in the Dockerfile means `data/inbox/NSE/TRADE` in `FEED_TYPE_CONFIG.drop_folder_path` resolves to `/app/data/inbox/NSE/TRADE`. Which is bind-mounted from host `./backend/data/inbox/NSE/TRADE`. Don't use absolute paths in config unless you really mean it.
- **JWT_SECRET is ephemeral if unset.** Backend logs a WARN and generates a random one — every restart invalidates existing tokens. Always set it via `.env` for anything longer-lived than a demo.
- **The frontend nginx proxies `/api` to `backend:8080`.** That name resolves via Docker's service DNS. If you rename the service in `docker-compose.yml`, update `nginx.conf` too.

## Deferred — deliberately not built

These are known gaps, spec §9 or STATUS-era decisions:

| Item | Where the seam is | Effort |
|---|---|---|
| `AUTO_VALIDATE` / `AUTO_LOAD` ingestion modes | Column + CHECK constraint exist; wire into `services/ingestion.rs::stage_file` after commit | ~20 lines |
| Cron / scheduled scan | Endpoint exists (`POST /api/ingestion/scan`); wrap in `tokio_cron_scheduler` or system cron | Small |
| Retention on a timer | Endpoint exists (`POST /api/admin/retention/run`); same cron pattern | Small |
| `REFERENCE_LOOKUP` validation | Rule type exists in `VALIDATION_RULE_CONFIG`; engine treats as no-op | Medium — needs `REFERENCE_DATA` UX too |
| Pivot pushed to SQL | Currently client-side over long-form fetch | Medium |
| XLSX upload | CSV/TSV/PIPE only; add `calamine` crate | Small |
| Custom-transform UI | Code-registered by name only; §9 #4 defers UI | Medium |
| DB-level PK/candidate-key constraints | App-level only; §9 #5 | Small — one migration + care around live schema changes |
| ~~Postgres migration~~ | ✅ **Done in Phase 3.** DB is now `postgres:16-alpine`. | done |

## What NOT to do

- ❌ Don't hard-code source-system logic in mapping/validation engines. Add config rows.
- ❌ Don't add `format!()` or string concatenation into SQL from request input. Use `sea-query` allow-listed builder.
- ❌ Don't delete rows in `FEED_AUDIT`, `FEED_RECORD_AUDIT`, `DATA_LINEAGE`, or `REVERT_HISTORY`. Ever.
- ❌ Don't shortcut around the pipeline (skip staging, skip validation, load into target directly). Every target row must have a traceable staging row.
- ❌ Don't add tests-for-tests-sake. Behavior verification here is end-to-end via `curl` + DB inspection. Add unit tests only for pure, non-trivial helper functions.
- ❌ Don't introduce new state stores. Everything persistent lives in Postgres (`postgres-data` volume). Files live in `data/uploads/` (immutable) and `data/inbox/` (drop location) via the bind mount.
- ❌ Don't create npm-published-style component libraries. Keep the frontend flat: pages/, components/, api/.
- ❌ Don't add global CSS frameworks (Tailwind, Bootstrap). Match the existing minimal `index.css` style.
- ❌ Don't add authentication providers (Auth0, Firebase, OIDC). Local JWT is the design.

## Environment quick reference

| Env var | Default | Purpose |
|---|---|---|
| `DATABASE_URL` | `postgres://mrp:mrp@postgres:5432/market_risk` (Docker) / `postgres://mrp:mrp@localhost:5433/market_risk` (native) | SQLx connection string |
| `POSTGRES_USER` / `POSTGRES_PASSWORD` / `POSTGRES_DB` | `mrp` / `mrp` / `market_risk` | Postgres bootstrap credentials |
| `POSTGRES_PORT` | `5433` | Host port for direct `psql` access |
| `BIND_ADDR` | `0.0.0.0:8080` (Docker) / `127.0.0.1:8080` (native) | HTTP listen address |
| `JWT_SECRET` | ephemeral random | HS256 signing key — **set for anything but demo** |
| `JWT_TTL_SECONDS` | `28800` (8h) | Token lifetime |
| `MAX_FAILED_ATTEMPTS` | `5` | Lockout threshold |
| `LOCKOUT_MINUTES` | `15` | Lockout duration |
| `BOOTSTRAP_ADMIN_USERNAME` | `admin` | Only used if `USER_MASTER` empty on first start |
| `BOOTSTRAP_ADMIN_PASSWORD` | `admin123` | Change on first login |
| `RUST_LOG` | `info,market_risk_backend=debug,sqlx=warn,tower_http=info` | Standard env_logger filter |
| `FRONTEND_PORT` | `8081` | Host port for nginx |
| `BACKEND_PORT` | `8080` | Host port for backend (loopback-bound) |

## First-run demo (for orientation)

The DB starts empty (no feed seeds). The fastest end-to-end:

1. `docker compose up -d --build` (first build ~5–8 min, subsequent runs seconds).
2. `scripts/setup-feed.sh scripts/example-feed.yaml` — transactionally bootstraps the NSE/CORPBOND feed (feed type + schema + 11 mappings + PK + 3 rules).
3. `mkdir -p backend/data/inbox/NSE/CORPBOND && cp CORP_BOND.csv backend/data/inbox/NSE/CORPBOND/corpbond01072026.csv`
4. `open http://localhost:8081` → login `admin` / `admin123`.
5. **Uploads** → **Fetch latest** → 356 rows staged (business_date parsed from the filename).
6. **Validations** → Run → FAILS with genuine findings (11 dup PKs + 1 missing ISIN — the sample deliberately has them) → use the **force-load panel** to bypass those 2 rules → 356 rows land in `CORP_BOND_PRICE` with a `FORCE_LOAD` audit row.
7. **Query** → filter/aggregate/HAVING/joins against `CORP_BOND_PRICE`; **DB Overview** → live schema browser; **Permissions** → role grants.
8. **Audit & Lineage** → search `INE998Y07212` → walk a target row back to the source CSV row.

If you're a new agent picking this up, do the above once before making any change. It's the fastest way to build the mental model of what "correct" looks like.

## Handoff notes

- **Owner:** the human who owns this project uses AI agents actively. Terse feedback is appreciated. Never guess when uncertain — ask.
- **Read-only-by-default posture in interactive sessions:** any state-changing command (git push, package installs, DB writes outside the app, destructive `rm`) should be flagged and approval sought before execution. Local reversible edits (Edit/Write) inside this repo are fine.
- **Style:** short responses. Show, don't tell. Prefer running the app over asserting from code review.
