# Feed setup scripts

Transactional command-line onboarding for feed configurations — the alternative
to clicking through the Configurations UI.

## `setup-feed.sh` / `setup-feed.bat`

Reads a YAML (or JSON) file describing a full feed configuration and applies
it to Postgres as one `BEGIN ... COMMIT` block. If any step fails, the entire
transaction rolls back — you never end up with a half-configured feed.

### Requirements

- **macOS / Linux:** `bash`, `jq`, [`yq`](https://github.com/mikefarah/yq) (Go version, not the Python one), `psql`
- **Windows:** either Git for Windows (bash) or WSL2. The `.bat` wrapper delegates to whichever is available.

### Usage

```bash
# Preview the generated SQL without applying
scripts/setup-feed.sh --dry-run scripts/example-feed.yaml

# Apply it
scripts/setup-feed.sh scripts/example-feed.yaml
```

Windows equivalent:
```powershell
scripts\setup-feed.bat scripts\example-feed.yaml
```

### Connection settings

Reads `.env` at the repo root, falls back to sensible defaults:

| var | default |
|---|---|
| `POSTGRES_HOST` | `127.0.0.1` |
| `POSTGRES_PORT` | `5433` |
| `POSTGRES_USER` | `mrp` |
| `POSTGRES_PASSWORD` | `mrp` |
| `POSTGRES_DB` | `market_risk` |

### YAML schema

```yaml
source_system: NSE
feed_type: CORPBOND
file_format: CSV                  # CSV | TSV | PIPE | XLSX
delimiter: ","                    # optional; auto-detected if omitted
naming_pattern: "corpbond{DDMMYYYY}.csv"
duplicate_load_mode: STRICT       # STRICT | FLEXIBLE
drop_folder_path: "data/inbox/NSE/CORPBOND"
auto_ingest_mode: STAGE_ONLY      # STAGE_ONLY | AUTO_VALIDATE | AUTO_LOAD
retention_days: 90

schemas:
  - target_schema: ANALYTICS_SCHEMA
    target_table: CORP_BOND_PRICE
    load_sequence: 1
    effective_date: "2026-01-01"
    is_staging: false             # true = load into scratch namespace for testing

    mappings:
      - source_column: "ISIN No"
        target_column: isin
        data_type: STRING          # STRING | INTEGER | DECIMAL | DATE | DATETIME | BOOLEAN
        mandatory: true
        transformation: '{"op":"TRIM"}'   # optional; see Transformations below
      # ... more mappings ...

    keys:
      - type: PRIMARY               # PRIMARY | CANDIDATE
        name: pk_corpbond
        columns: [trade_date, isin] # composite key: order matters

validation_rules:
  - name: corpbond_isin_required
    scope: DATA_QUALITY             # DATA_QUALITY | STRUCTURAL | COUNT | FILE
    type: NOT_NULL                  # see AGENTS.md for the full rule-type list
    severity: ERROR                 # ERROR | WARNING
    parameters: { column: isin }
    # optional: apply to just one schema:
    # schema: ANALYTICS_SCHEMA.CORP_BOND_PRICE
```

### Multi-schema fan-out

To have one upload populate multiple target tables (e.g. RISK.SECURITY_MASTER
+ REFERENCE.INSTRUMENT + ANALYTICS.SECURITY_REFERENCE from the same WDM_MASTER
CSV), add multiple entries under `schemas:`. Each gets its own mappings, keys,
and can be independently validated. The whole load is one Postgres transaction.

### Transformations

| `op` | Behaviour |
|---|---|
| `TRIM` | Strip leading/trailing whitespace |
| `UPPER` / `LOWER` | Case-fold |
| `DATE`, from, to | Parse date via strftime pattern; e.g. `{"op":"DATE","from":"%d-%b-%y","to":"%Y-%m-%d"}` |
| `CONCAT`, cols | Concatenate source columns |
| `REPLACE`, from, to | Simple string replace |
| `CUSTOM`, fn | Call a Rust function registered in `backend/src/services/transforms.rs` by name |

### Roll back a feed setup

The script is transactional per invocation but doesn't provide a "delete this
feed's config" operation — deactivate through the UI, or run:

```sql
BEGIN;
DELETE FROM VALIDATION_RULE_CONFIG WHERE source_system='NSE' AND feed_type='CORPBOND';
DELETE FROM KEY_MAPPING_CONFIG WHERE schema_id IN
    (SELECT schema_id FROM TARGET_SCHEMA_CONFIG WHERE source_system='NSE' AND feed_type='CORPBOND');
DELETE FROM FIELD_MAPPING_CONFIG WHERE source_system='NSE' AND feed_type='CORPBOND';
DELETE FROM TARGET_SCHEMA_CONFIG WHERE source_system='NSE' AND feed_type='CORPBOND';
DELETE FROM FEED_TYPE_CONFIG WHERE source_system='NSE' AND feed_type='CORPBOND';
COMMIT;
```

(This won't work if `TARGET_RECORD` rows already reference the schemas via `schema_id`;
you'd need to also delete or migrate those first.)
