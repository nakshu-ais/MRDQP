//! Dynamic documentation endpoints for MRDCP.
//!
//! `GET /docs/manual` — user-manual JSON assembled from live config tables
//! (roles, feed types, target schemas) plus static platform reference
//! (lifecycle, validation rule types, transformations, UI pages).
//!
//! `GET /docs/query`  — query-design reference: system-table allow-lists
//! (mirrors `services::query_engine::system_columns`), every active target
//! view with its columns/keys and generated example query bodies, and a
//! static request-schema reference.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Value};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::AppResult;
use crate::services::query_engine;
use crate::services::view_builder;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/docs/manual", get(manual))
        .route("/docs/query", get(query_docs))
}

const APP_NAME: &str = "MRDCP (Market Risk Data Congestion Portal)";

// ============================================================================
// GET /docs/manual
// ============================================================================

#[derive(Debug, Serialize)]
pub struct ManualResponse {
    pub app_name: String,
    pub generated_at: String,
    pub sections: Vec<ManualSection>,
}

#[derive(Debug, Serialize)]
pub struct ManualSection {
    pub title: String,
    pub content_md: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<ManualItem>>,
}

#[derive(Debug, Serialize)]
pub struct ManualItem {
    pub name: String,
    pub description: String,
}

async fn manual(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<ManualResponse>> {
    let mut sections: Vec<ManualSection> = Vec::new();

    // -- 1. About -------------------------------------------------------------
    sections.push(ManualSection {
        title: "About MRDCP".to_string(),
        content_md: format!(
            "{APP_NAME} is a locally-hosted market-risk data platform. \
It ingests delimited feed files, stages every row immutably, validates them against \
configurable rules, loads them atomically into configured target tables, and serves \
the results through a single generic JSON query API. \
Every step is audited: each target row can be traced back to the exact source file and row it came from, \
and any load can be reverted and reloaded without losing history."
        ),
        items: None,
    });

    // -- 2. Roles (live from ROLE_MASTER) --------------------------------------
    let roles: Vec<(String, Option<String>)> = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT role_name, description FROM ROLE_MASTER ORDER BY role_id",
    )
    .fetch_all(&state.pool)
    .await?;
    sections.push(ManualSection {
        title: "Roles".to_string(),
        content_md: "Access is role-based. A user holds one or more of the roles below; \
`ADMINISTRATOR` implicitly passes every permission check, while other roles read data only \
where a grant exists in the Permissions screen."
            .to_string(),
        items: Some(
            roles
                .into_iter()
                .map(|(name, desc)| ManualItem {
                    name,
                    description: desc.unwrap_or_else(|| "(no description)".to_string()),
                })
                .collect(),
        ),
    });

    // -- 3. Configured feed types (live from FEED_TYPE_CONFIG) -----------------
    #[derive(sqlx::FromRow)]
    struct FeedTypeRow {
        source_system: String,
        feed_type: String,
        file_format: String,
        naming_pattern: Option<String>,
        drop_folder_path: Option<String>,
        auto_ingest_mode: String,
        duplicate_load_mode: String,
        active_flag: i64,
    }
    let feed_types: Vec<FeedTypeRow> = sqlx::query_as::<_, FeedTypeRow>(
        r#"
        SELECT source_system, feed_type, file_format, naming_pattern,
               drop_folder_path, auto_ingest_mode, duplicate_load_mode, active_flag
        FROM FEED_TYPE_CONFIG
        ORDER BY source_system, feed_type
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    let feed_type_items: Vec<ManualItem> = feed_types
        .iter()
        .map(|f| ManualItem {
            name: format!("{} / {}", f.source_system, f.feed_type),
            description: format!(
                "Format: {} · Naming pattern: {} · Drop folder: {} · Ingest mode: {} · Duplicate mode: {}{}",
                f.file_format,
                f.naming_pattern.as_deref().unwrap_or("(none)"),
                f.drop_folder_path.as_deref().unwrap_or("(not set)"),
                f.auto_ingest_mode,
                f.duplicate_load_mode,
                if f.active_flag == 0 { " · INACTIVE" } else { "" }
            ),
        })
        .collect();
    sections.push(ManualSection {
        title: "Configured feed types".to_string(),
        content_md: if feed_type_items.is_empty() {
            "No feed types are configured yet. Onboard one via the Dashboard wizard, \
`Configurations` screen, or `scripts/setup-feed.sh`."
                .to_string()
        } else {
            "Each feed type defines how files from a source system are recognised and parsed: \
file format, filename pattern (with a `{DDMMYYYY}` business-date token), the drop folder scanned by \
`Fetch latest`, what happens after a scan (ingest mode), and how duplicate loads for the same business date \
are treated (`STRICT` rejects, `FLEXIBLE` supersedes)."
                .to_string()
        },
        items: Some(feed_type_items),
    });

    // -- 4. Target schemas per feed (live from TARGET_SCHEMA_CONFIG) -----------
    #[derive(sqlx::FromRow)]
    struct SchemaRow {
        source_system: String,
        feed_type: String,
        target_schema: String,
        target_table: String,
        load_sequence: i64,
        active_flag: i64,
        is_staging: i64,
    }
    let schemas: Vec<SchemaRow> = sqlx::query_as::<_, SchemaRow>(
        r#"
        SELECT source_system, feed_type, target_schema, target_table,
               load_sequence, active_flag, is_staging
        FROM TARGET_SCHEMA_CONFIG
        ORDER BY source_system, feed_type, load_sequence, target_schema, target_table
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    let schema_items: Vec<ManualItem> = schemas
        .iter()
        .map(|s| ManualItem {
            name: format!("{}.{}", s.target_schema, s.target_table),
            description: format!(
                "Loaded from {} / {} (load sequence {}){}{}",
                s.source_system,
                s.feed_type,
                s.load_sequence,
                if s.is_staging == 1 { " · STAGING" } else { "" },
                if s.active_flag == 0 { " · INACTIVE" } else { "" }
            ),
        })
        .collect();
    sections.push(ManualSection {
        title: "Target schemas".to_string(),
        content_md: if schema_items.is_empty() {
            "No target schemas are configured yet. A feed can fan out into one or more target \
tables; define them under `Configurations → Target schemas`."
                .to_string()
        } else {
            "A feed can fan out into one or more target tables. All tables of a feed load \
together in one transaction — if any ERROR-severity validation fires, nothing loads. Each loaded \
table is exposed to the query API through a generated SQL view."
                .to_string()
        },
        items: Some(schema_items),
    });

    // -- 5. Feed lifecycle (static state machine) -------------------------------
    sections.push(ManualSection {
        title: "Feed lifecycle".to_string(),
        content_md: "Every feed upload moves through a fixed state machine; each transition is \
recorded in `FEED_STATUS_HISTORY`.\n\
`UPLOADED` → `VALIDATING` → `VALIDATION_FAILED` or `VALIDATED`\n\
`VALIDATED` → `LOADING` → `LOAD_FAILED` or `LOADED`\n\
`LOADED` → `CERTIFIED` → `CONSUMED`\n\
`LOADED` / `CERTIFIED` / `CONSUMED` → `REVERTING` → `REVERTED` → `RELOADING` → `RELOADED`\n\
Any active feed → `ARCHIVED`"
            .to_string(),
        items: Some(vec![
            item("UPLOADED", "File received (upload or drop-folder scan) and staged row-by-row."),
            item("VALIDATING / VALIDATED / VALIDATION_FAILED", "Validation run in progress, passed, or failed. WARNING findings can be overridden; ERROR findings block the load unless force-loaded by an authorised user."),
            item("LOADING / LOADED / LOAD_FAILED", "Atomic load into all configured target tables. Any error rolls the whole feed back."),
            item("CERTIFIED / CONSUMED", "Business sign-off, then downstream consumption."),
            item("REVERTING / REVERTED", "Load undone; target rows flagged inactive, full audit kept."),
            item("RELOADING / RELOADED", "A reverted feed loaded again as a new version."),
            item("ARCHIVED", "Feed retired from the active pipeline; history retained."),
        ]),
    });

    // -- 6. Validation rule types (static) --------------------------------------
    sections.push(ManualSection {
        title: "Validation rule types".to_string(),
        content_md: "Rules are configuration rows in `VALIDATION_RULE_CONFIG` — no code needed. \
Each rule has a severity: `ERROR` fails the whole load atomically; `WARNING` reports findings the \
user may override. Parameters are JSON."
            .to_string(),
        items: Some(vec![
            item("NOT_NULL", "Column must not be null/empty. Parameters: {\"column\": \"isin\"}"),
            item("NEGATIVE", "Numeric column must be >= 0 (or > 0). Parameters: {\"column\": \"price\", \"allow_zero\": true}"),
            item("RANGE", "Numeric value within bounds. Parameters: {\"column\": \"yield\", \"min\": 0, \"max\": 100}"),
            item("REGEX", "String matches a pattern. Parameters: {\"column\": \"isin\", \"pattern\": \"^IN[A-Z0-9]{10}$\"}"),
            item("CROSS_FIELD", "Boolean comparison across columns of the same row. Parameters: {\"expression\": \"high_price >= low_price\"}"),
            item("DUPLICATE_PK", "No duplicate primary-key values within the load. Parameters: {}"),
            item("RECORD_COUNT_MIN / _MAX / _EXPECTED", "File row-count guardrails. Parameters: {\"min\": 100} / {\"max\": 100000} / {\"expected\": 356}"),
            item("REFERENCE_LOOKUP", "Column value must exist in REFERENCE_DATA (v1 stub — currently a no-op). Parameters: {\"column\": \"isin\", \"reference\": \"ISIN_MASTER\"}"),
        ]),
    });

    // -- 7. Transformations (static) --------------------------------------------
    sections.push(ManualSection {
        title: "Transformation rules".to_string(),
        content_md: "Applied per column during mapping (source → target), configured in \
`FIELD_MAPPING_CONFIG.transformation_rule`. Rules can be chained by the mapping engine and \
require no code — except `CUSTOM`, which references a named Rust function registered in \
`services/transforms.rs`."
            .to_string(),
        items: Some(vec![
            item("TRIM", "Strip leading/trailing whitespace."),
            item("UPPER", "Uppercase the value."),
            item("LOWER", "Lowercase the value."),
            item("DATE_FORMAT:<pattern>", "Parse the source string with a strftime-style pattern (e.g. DATE_FORMAT:%d-%b-%y) and emit an ISO-8601 date."),
            item("CONCAT", "Concatenate with other values / a template (e.g. prefix-${self}-suffix)."),
            item("REPLACE:from/to", "Simple substring replacement."),
            item("CUSTOM:function_name", "Invoke a named custom function registered in code."),
        ]),
    });

    // -- 8. UI pages (static) -----------------------------------------------------
    sections.push(ManualSection {
        title: "Application pages".to_string(),
        content_md: "What each screen in the sidebar is for.".to_string(),
        items: Some(vec![
            item("Dashboard", "Landing page with feed-level KPIs: recent uploads, validation outcomes, and load status at a glance. When the database is empty it shows an onboarding wizard that walks you through configuring your first feed."),
            item("Uploads", "Upload a feed file manually or click Fetch latest to scan the configured drop folders. Shows every feed's lifecycle status and lets you drive it forward: validate, load, certify, revert, or reload."),
            item("Configurations", "Admin CRUD for the five config tables: feed types, target schemas, field mappings, keys, and validation rules. Includes a CSV inspector that reads a sample file and proposes column mappings."),
            item("Validations", "Run validation for a staged feed and browse findings per run, with severity breakdown and CSV export. The force-load panel lets authorised users bypass specific failing rules with a full audit trail."),
            item("Audit & Lineage", "Search the append-only audit trail by feed, action, or record key. Walk any target row back to the exact source file and row number it came from via DATA_LINEAGE."),
            item("Query", "Interactive builder for the generic query API: pick a table, add filters, sorting, group-by, aggregations, having, joins, and pivots. Results render in a grid and every execution is recorded in QUERY_AUDIT."),
            item("DB Overview", "Live schema browser: every configured target table with its columns, keys, row counts, and generated view name. Staging schemas can be promoted to production or dropped from here."),
            item("Permissions", "Role-based grants controlling which roles may read which tables (and columns) through the query API. ADMINISTRATOR bypasses grants; everyone else needs an explicit row here."),
            item("Users", "Administer user accounts: create users, assign roles, reset passwords, and unlock accounts locked out after repeated failed logins."),
            item("Documentation", "This page — a user manual and query-design reference generated live from the current configuration, exportable as Markdown."),
        ]),
    });

    Ok(Json(ManualResponse {
        app_name: APP_NAME.to_string(),
        generated_at: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        sections,
    }))
}

fn item(name: &str, description: &str) -> ManualItem {
    ManualItem {
        name: name.to_string(),
        description: description.to_string(),
    }
}

// ============================================================================
// GET /docs/query
// ============================================================================

#[derive(Debug, Serialize)]
pub struct QueryDocsResponse {
    pub endpoint: String,
    pub system_tables: Vec<SystemTableDoc>,
    pub target_tables: Vec<TargetTableDoc>,
    pub request_schema: Vec<ReferenceSection>,
}

#[derive(Debug, Serialize)]
pub struct SystemTableDoc {
    pub table: String,
    pub description: String,
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TargetTableDoc {
    pub target_schema: String,
    pub target_table: String,
    pub view_name: String,
    pub source_system: String,
    pub feed_type: String,
    pub columns: Vec<TargetColumnDoc>,
    pub primary_key: Vec<String>,
    pub candidate_keys: Vec<CandidateKeyDoc>,
    pub examples: Vec<QueryExample>,
}

#[derive(Debug, Serialize)]
pub struct TargetColumnDoc {
    pub name: String,
    pub data_type: String,
    pub mandatory: bool,
    pub is_metadata: bool,
}

#[derive(Debug, Serialize)]
pub struct CandidateKeyDoc {
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct QueryExample {
    pub label: String,
    pub body: Value,
}

#[derive(Debug, Serialize)]
pub struct ReferenceSection {
    pub title: String,
    pub content_md: String,
}

const SYSTEM_TABLE_DESCRIPTIONS: &[(&str, &str)] = &[
    ("FEED_UPLOAD", "One row per uploaded/scanned feed file with its current lifecycle status."),
    ("DATA_LINEAGE", "Maps every loaded target record back to its source feed, row number, and table."),
    ("VALIDATION_FINDING", "Individual findings (row + column + rule + severity) produced by validation runs."),
    ("VALIDATION_RUN", "One row per validation execution with pass/fail counts and timings."),
    ("FEED_AUDIT", "Feed-level audit trail: uploads, validations, loads, force-loads, reverts, archives."),
    ("FEED_RECORD_AUDIT", "Record-level audit trail for individual target rows (loads, reverts, supersedes)."),
    ("FEED_STATUS_HISTORY", "Every lifecycle state transition of every feed, with actor and timestamp."),
];

/// The 11 row-metadata columns every generated target view carries in addition
/// to the mapped business columns (mirrors `query_engine::view_columns`).
const VIEW_METADATA_COLUMNS: &[(&str, &str)] = &[
    ("target_record_id", "INTEGER"),
    ("feed_id", "STRING"),
    ("parent_feed_id", "STRING"),
    ("source_system", "STRING"),
    ("feed_type", "STRING"),
    ("business_date", "DATE"),
    ("source_file_name", "STRING"),
    ("source_row_number", "INTEGER"),
    ("primary_key_value", "STRING"),
    ("load_timestamp", "DATETIME"),
    ("record_version", "INTEGER"),
];

async fn query_docs(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<QueryDocsResponse>> {
    // ---- System tables: mirror the query engine's allow-list exactly --------
    let system_tables: Vec<SystemTableDoc> = SYSTEM_TABLE_DESCRIPTIONS
        .iter()
        .map(|(table, description)| SystemTableDoc {
            table: table.to_string(),
            description: description.to_string(),
            columns: query_engine::system_columns(table)
                .unwrap_or(&[])
                .iter()
                .map(|c| c.to_string())
                .collect(),
        })
        .collect();

    // ---- Target tables: every active TARGET_SCHEMA_CONFIG row ---------------
    #[derive(sqlx::FromRow)]
    struct SchemaRow {
        schema_id: i64,
        source_system: String,
        feed_type: String,
        target_schema: String,
        target_table: String,
    }
    let cfgs: Vec<SchemaRow> = sqlx::query_as::<_, SchemaRow>(
        r#"
        SELECT schema_id, source_system, feed_type, target_schema, target_table
        FROM TARGET_SCHEMA_CONFIG
        WHERE active_flag = 1
        ORDER BY target_schema, target_table
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut target_tables: Vec<TargetTableDoc> = Vec::with_capacity(cfgs.len());
    for c in cfgs {
        #[derive(sqlx::FromRow)]
        struct MappingRow {
            target_column: String,
            data_type: String,
            mandatory_flag: i64,
        }
        let mapped: Vec<MappingRow> = sqlx::query_as::<_, MappingRow>(
            r#"
            SELECT target_column, data_type, mandatory_flag
            FROM FIELD_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY mapping_id
            "#,
        )
        .bind(c.schema_id)
        .fetch_all(&state.pool)
        .await?;

        // 11 standard view metadata columns first, then the mapped business columns
        // (same order as query_engine::view_columns).
        let mut columns: Vec<TargetColumnDoc> = VIEW_METADATA_COLUMNS
            .iter()
            .map(|(name, dt)| TargetColumnDoc {
                name: name.to_string(),
                data_type: dt.to_string(),
                mandatory: false,
                is_metadata: true,
            })
            .collect();
        for m in &mapped {
            columns.push(TargetColumnDoc {
                name: m.target_column.clone(),
                data_type: m.data_type.clone(),
                mandatory: m.mandatory_flag != 0,
                is_metadata: false,
            });
        }

        #[derive(sqlx::FromRow)]
        struct KeyRow {
            key_type: String,
            key_name: String,
            column_name: String,
        }
        let keys: Vec<KeyRow> = sqlx::query_as::<_, KeyRow>(
            r#"
            SELECT key_type, key_name, column_name
            FROM KEY_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY key_type, key_name, key_sequence
            "#,
        )
        .bind(c.schema_id)
        .fetch_all(&state.pool)
        .await?;
        let mut primary_key: Vec<String> = Vec::new();
        let mut candidates: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for k in keys {
            if k.key_type == "PRIMARY" {
                primary_key.push(k.column_name);
            } else {
                candidates.entry(k.key_name).or_default().push(k.column_name);
            }
        }
        let candidate_keys: Vec<CandidateKeyDoc> = candidates
            .into_iter()
            .map(|(name, columns)| CandidateKeyDoc { name, columns })
            .collect();

        let examples = build_examples(&c.target_table, &mapped_names(&mapped), &numeric_names(&mapped), &primary_key);

        target_tables.push(TargetTableDoc {
            view_name: view_builder::view_name(&c.target_schema, &c.target_table),
            target_schema: c.target_schema,
            target_table: c.target_table,
            source_system: c.source_system,
            feed_type: c.feed_type,
            columns,
            primary_key,
            candidate_keys,
            examples,
        });

        // helpers scoped to this loop body
        fn mapped_names(rows: &[MappingRow]) -> Vec<String> {
            rows.iter().map(|r| r.target_column.clone()).collect()
        }
        fn numeric_names(rows: &[MappingRow]) -> Vec<String> {
            rows.iter()
                .filter(|r| matches!(r.data_type.as_str(), "INTEGER" | "DECIMAL" | "NUMERIC"))
                .map(|r| r.target_column.clone())
                .collect()
        }
    }

    Ok(Json(QueryDocsResponse {
        endpoint: "POST /api/data/query".to_string(),
        system_tables,
        target_tables,
        request_schema: request_schema_reference(),
    }))
}

/// Build the two example query bodies for a target table from its real columns.
fn build_examples(
    target_table: &str,
    mapped: &[String],
    numeric: &[String],
    primary_key: &[String],
) -> Vec<QueryExample> {
    // Pick a sensible filter column: first PK column, else first mapped column,
    // else the business_date metadata column that every view carries.
    let filter_col = primary_key
        .first()
        .or_else(|| mapped.first())
        .cloned()
        .unwrap_or_else(|| "business_date".to_string());
    let sort_col = mapped
        .iter()
        .find(|c| **c != filter_col)
        .cloned()
        .unwrap_or_else(|| "load_timestamp".to_string());

    let filter_sort = json!({
        "table": target_table,
        "filters": {
            (filter_col.clone()): { "op": "notnull" },
            "business_date": { "op": "gte", "value": "2026-01-01" }
        },
        "sort": [
            { "column": sort_col, "desc": false },
            { "column": "load_timestamp", "desc": true }
        ],
        "limit": 100,
        "include_total": true
    });

    // Group by the first non-numeric mapped column (else business_date);
    // aggregate COUNT on the filter column and AVG on the first numeric column if any.
    let group_col = mapped
        .iter()
        .find(|c| !numeric.contains(c))
        .cloned()
        .unwrap_or_else(|| "business_date".to_string());
    let mut aggregations = vec![json!({
        "column": filter_col,
        "function": "COUNT",
        "alias": "row_count"
    })];
    if let Some(n) = numeric.first() {
        aggregations.push(json!({
            "column": n,
            "function": "AVG",
            "alias": format!("avg_{}", n)
        }));
    }
    let group_agg = json!({
        "table": target_table,
        "group_by": [group_col],
        "aggregations": aggregations,
        "having": { "row_count": { "op": "gt", "value": 1 } },
        "sort": [ { "column": "row_count", "desc": true } ],
        "limit": 50
    });

    vec![
        QueryExample {
            label: "Filter + sort".to_string(),
            body: filter_sort,
        },
        QueryExample {
            label: "Group by + aggregation".to_string(),
            body: group_agg,
        },
    ]
}

/// Static reference for the /api/data/query request schema.
fn request_schema_reference() -> Vec<ReferenceSection> {
    fn sec(title: &str, content_md: &str) -> ReferenceSection {
        ReferenceSection {
            title: title.to_string(),
            content_md: content_md.to_string(),
        }
    }
    vec![
        sec(
            "Request shape",
            "POST a JSON body to `POST /api/data/query`. Only `table` is required — every other key is optional.\n\
Keys: `table`, `target_schema`, `columns`, `filters`, `sort`, `group_by`, `aggregations`, `having`, `joins`, `pivot`, `limit`, `offset`, `include_total`.\n\
`table` may be a system table (see above) or any active target table; `target_schema` disambiguates when two schemas share a table name.",
        ),
        sec(
            "Filters",
            "`filters` is a map of column → condition. A bare value means equality: `{\"status\": \"LOADED\"}`.\n\
An object form selects an operator: `{\"price\": {\"op\": \"gte\", \"value\": 100}}`.\n\
Operators: `eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `like`, `ilike`, `in` (array value), `between` ([lo, hi]), `isnull`, `notnull`.\n\
OR-combinations use the `or` pseudo-key with an array of nested filter maps: `{\"or\": [{\"status\": \"LOADED\"}, {\"status\": \"CERTIFIED\"}]}`.\n\
Multiple keys in one map are combined with AND.",
        ),
        sec(
            "Sort",
            "`sort` is an array of `{\"column\": \"business_date\", \"desc\": true}` entries, applied in order. \
Aggregation aliases are valid sort columns too.",
        ),
        sec(
            "Group by + aggregations",
            "`group_by` is an array of column names; `aggregations` is an array of \
`{\"column\": \"price\", \"function\": \"AVG\", \"alias\": \"avg_price\"}`.\n\
Allowed functions: `COUNT`, `SUM`, `AVG`, `MIN`, `MAX`. If `alias` is omitted it defaults to `<function>_<column>` in lowercase. \
When `aggregations` is present the SELECT list is the group-by columns plus the aggregates.",
        ),
        sec(
            "Having",
            "`having` uses the same syntax as `filters` but applies after aggregation (SQL HAVING), so it can \
reference aggregation aliases: `{\"having\": {\"row_count\": {\"op\": \"gt\", \"value\": 10}}}`. \
Only meaningful together with `aggregations` (and typically `group_by`).",
        ),
        sec(
            "Joins",
            "`joins` is an array of `{\"table\": \"DATA_LINEAGE\", \"join_type\": \"LEFT\", \"alias\": \"L\", \
\"on\": [{\"left\": \"feed_id\", \"right\": \"feed_id\"}]}`.\n\
`join_type` is one of `INNER`, `LEFT`, `RIGHT`, `FULL` (default `INNER`). `on.left` resolves against the primary table \
unless qualified; `on.right` always resolves against the joined table.\n\
When any join is present, every column reference in `columns`, `filters`, `sort`, and `group_by` must be qualified \
as `Table.column` (or `Alias.column`). Read permission is checked on every joined table.",
        ),
        sec(
            "Pivot",
            "`pivot` is `{\"rows\": [\"isin\"], \"columns\": [\"business_date\"], \"values\": [{\"column\": \"price\", \
\"function\": \"AVG\"}]}` — rows stay as identifiers, distinct values of the pivot columns become output columns, \
and each value cell is the aggregate. Pivot is exclusive with the other query keys and is collapsed client-side over a long-form fetch.",
        ),
        sec(
            "Paging + totals",
            "`limit` defaults to 1000 (clamped to 1–50000); `offset` defaults to 0. \
Set `\"include_total\": true` to receive `metadata.total_records` — the unpaged row count of the same query.",
        ),
        sec(
            "Response + column order",
            "Responses are `{\"metadata\": {...}, \"data\": [...]}`. `metadata.columns` lists the output column names \
in SELECT order — render columns in exactly that order rather than relying on object-key iteration. \
`metadata` also carries `query_id` (the QUERY_AUDIT row), `execution_ms`, `returned_records`, and `total_records` (when requested).",
        ),
    ]
}
