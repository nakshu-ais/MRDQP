use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Column, Row, PgPool, TypeInfo};
use std::collections::HashMap;

use crate::services::view_builder;

/// JSON spec the client posts to /api/data/query.
#[derive(Debug, Clone, Deserialize)]
pub struct QueryRequest {
    pub table: String,
    #[serde(default)]
    pub target_schema: Option<String>,
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    #[serde(default)]
    pub filters: Option<Value>,         // map of column → value or {op, value}
    #[serde(default)]
    pub sort: Option<Vec<SortSpec>>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
    #[serde(default)]
    pub group_by: Option<Vec<String>>,
    #[serde(default)]
    pub aggregations: Option<Vec<Aggregation>>,
    #[serde(default)]
    pub pivot: Option<PivotSpec>,
    #[serde(default)]
    pub include_total: Option<bool>,
    /// Cross-table joins. When present, all column references in `columns`,
    /// `filters`, `sort`, and `group_by` must be qualified as `Table.Column`
    /// (or `Alias.Column` if the join spec sets an alias) — unambiguous
    /// resolution across tables. Every joined table's read permission is checked.
    #[serde(default)]
    pub joins: Option<Vec<JoinSpec>>,
    /// Post-aggregation filter — same syntax as `filters` but applied via HAVING,
    /// so it can reference aggregation aliases. Only meaningful with `aggregations`
    /// (and typically `group_by`).
    #[serde(default)]
    pub having: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JoinSpec {
    pub table: String,
    #[serde(default)]
    pub target_schema: Option<String>,
    /// INNER | LEFT | RIGHT | FULL. Case-insensitive; defaults to INNER.
    #[serde(default = "default_join_type")]
    pub join_type: String,
    pub on: Vec<JoinOn>,
    /// Optional alias — otherwise the (uppercased) table name is used.
    #[serde(default)]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JoinOn {
    /// Column on some already-introduced table. May be qualified (`T.col`) or
    /// unqualified (resolves to the primary table).
    pub left: String,
    /// Column on this join's table. Always resolves against this join's alias.
    pub right: String,
}

fn default_join_type() -> String {
    "INNER".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct SortSpec {
    pub column: String,
    #[serde(default)]
    pub desc: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Aggregation {
    pub column: String,
    pub function: String,
    #[serde(default)]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PivotSpec {
    pub rows: Vec<String>,
    pub columns: Vec<String>,
    pub values: Vec<Aggregation>,
}

#[derive(Debug, Serialize)]
pub struct QueryMetadata {
    pub query_id: i64,
    pub execution_ms: i64,
    pub total_records: Option<i64>,
    pub returned_records: i64,
    /// Output column names in SELECT order — clients should render columns in
    /// exactly this order (JSON object key order is also preserved server-side).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct QueryResponse {
    pub metadata: QueryMetadata,
    pub data: Vec<Value>,
}

/// Resolve (table, target_schema?) to (view_or_table_name, is_system).
/// System tables are a small allow-list; everything else must be an active
/// TARGET_SCHEMA_CONFIG view.
pub async fn resolve_table(pool: &PgPool, req: &QueryRequest) -> Result<(String, ResolvedKind)> {
    let table_u = req.table.to_ascii_uppercase();
    if let Some(s) = SYSTEM_TABLES.iter().find(|s| s.eq_ignore_ascii_case(&req.table)) {
        return Ok((s.to_string(), ResolvedKind::System));
    }

    let row: Option<(String, String)> = sqlx::query_as::<_, (String, String)>(
        r#"
        SELECT target_schema, target_table FROM TARGET_SCHEMA_CONFIG
        WHERE UPPER(target_table) = $1
          AND ($2 IS NULL OR UPPER(target_schema) = UPPER($2))
          AND active_flag = 1
        LIMIT 1
        "#,
    )
    .bind(&table_u)
    .bind(&req.target_schema)
    .fetch_optional(pool)
    .await?;

    if let Some((schema, table)) = row {
        Ok((view_builder::view_name(&schema, &table), ResolvedKind::View {
            target_schema: schema,
            target_table: table,
        }))
    } else {
        bail!(
            "table {:?}{} not in allow-list",
            req.table,
            req.target_schema.as_deref().map(|s| format!(" (schema {s})")).unwrap_or_default()
        )
    }
}

#[derive(Debug, Clone)]
pub enum ResolvedKind {
    System,
    View { target_schema: String, target_table: String },
}

const SYSTEM_TABLES: &[&str] = &[
    "FEED_UPLOAD",
    "DATA_LINEAGE",
    "VALIDATION_FINDING",
    "VALIDATION_RUN",
    "FEED_AUDIT",
    "FEED_RECORD_AUDIT",
    "FEED_STATUS_HISTORY",
];

/// Columns exposed by each system table (allow-list).
pub fn system_columns(table: &str) -> Option<&'static [&'static str]> {
    Some(match table {
        "FEED_UPLOAD" => &[
            "feed_id", "parent_feed_id", "source_system", "feed_type",
            "source_file_name", "business_date", "uploaded_by",
            "upload_timestamp", "status", "checksum_sha256", "file_size_bytes",
        ],
        "DATA_LINEAGE" => &[
            "lineage_id", "feed_id", "source_row_number", "schema_id",
            "target_schema", "target_table", "target_record_key", "loaded_at",
        ],
        "VALIDATION_FINDING" => &[
            "finding_id", "run_id", "feed_id", "source_row_number",
            "schema_id", "source_column", "target_column", "rule_name", "severity", "message",
        ],
        "VALIDATION_RUN" => &[
            "run_id", "feed_id", "started_at", "completed_at", "duration_ms",
            "overall_status", "total_records", "passed_records", "failed_records",
            "warning_records", "error_count", "warning_count", "executed_by",
        ],
        "FEED_AUDIT" => &["audit_id", "feed_id", "action", "actor", "action_at", "details"],
        "FEED_RECORD_AUDIT" => &[
            "record_audit_id", "feed_id", "schema_id", "target_table",
            "target_record_key", "source_row_number", "action", "actor", "action_at", "details",
        ],
        "FEED_STATUS_HISTORY" => &[
            "history_id", "feed_id", "from_status", "to_status", "changed_by", "changed_at", "notes",
        ],
        _ => return None,
    })
}

/// Columns exposed by a target view (from FIELD_MAPPING_CONFIG plus the row metadata).
pub async fn view_columns(pool: &PgPool, target_schema: &str, target_table: &str) -> Result<Vec<String>> {
    let cols: Vec<(String,)> = sqlx::query_as::<_, (String,)>(
        r#"
        SELECT m.target_column
        FROM FIELD_MAPPING_CONFIG m
        JOIN TARGET_SCHEMA_CONFIG t ON t.schema_id = m.schema_id
        WHERE t.target_schema = $1 AND t.target_table = $2 AND m.active_flag = 1
        ORDER BY m.mapping_id
        "#,
    )
    .bind(target_schema)
    .bind(target_table)
    .fetch_all(pool)
    .await?;
    let mut out: Vec<String> = vec![
        "target_record_id".into(),
        "feed_id".into(),
        "parent_feed_id".into(),
        "source_system".into(),
        "feed_type".into(),
        "business_date".into(),
        "source_file_name".into(),
        "source_row_number".into(),
        "primary_key_value".into(),
        "load_timestamp".into(),
        "record_version".into(),
    ];
    for c in cols {
        out.push(c.0);
    }
    Ok(out)
}

/// Allowed aggregation functions — case-insensitive match.
const AGG_FUNCS: &[&str] = &["COUNT", "SUM", "AVG", "MIN", "MAX"];

/// Context for validating and rendering column references across single-table
/// and multi-table (join) queries. When `has_joins`, every column ref MUST be
/// qualified as `Alias.column`.
struct ColumnCtx {
    primary_alias: String,
    primary_allowed: std::collections::HashSet<String>,
    joined: Vec<(String, std::collections::HashSet<String>)>, // (alias, allowed_lc)
    agg_aliases: std::collections::HashSet<String>,
    /// alias-in-lowercase → aggregate SQL expression (e.g. `AVG("weighted_ytm")`)
    /// so HAVING can substitute the alias with the real expression.
    agg_expr: std::collections::HashMap<String, String>,
    has_joins: bool,
}

impl ColumnCtx {
    fn parse(&self, spec: &str) -> Option<(String, String)> {
        // Returns (alias, column) when the spec is qualified as "Alias.col".
        if let Some(idx) = spec.find('.') {
            let a = spec[..idx].to_string();
            let c = spec[idx + 1..].to_string();
            if !a.is_empty() && !c.is_empty() {
                return Some((a, c));
            }
        }
        None
    }

    fn find_alias<'a>(&'a self, alias: &str) -> Option<&'a std::collections::HashSet<String>> {
        if alias.eq_ignore_ascii_case(&self.primary_alias) {
            Some(&self.primary_allowed)
        } else {
            self.joined
                .iter()
                .find(|(a, _)| a.eq_ignore_ascii_case(alias))
                .map(|(_, s)| s)
        }
    }

    /// Validate + return the SQL-safe rendered form. Aggregation aliases render
    /// unquoted-in-column-context; caller must use the returned string as-is.
    fn render(&self, spec: &str) -> Result<String> {
        let lc = spec.to_ascii_lowercase();
        // Aggregate alias: substitute with the underlying aggregate expression.
        // Postgres HAVING can't reference SELECT aliases, so we inline the expr.
        if let Some(expr) = self.agg_expr.get(&lc) {
            return Ok(expr.clone());
        }
        if self.agg_aliases.contains(&lc) && !self.has_joins {
            return Ok(format!("\"{}\"", spec));
        }
        if let Some((alias, col)) = self.parse(spec) {
            let set = self.find_alias(&alias)
                .ok_or_else(|| anyhow!("unknown table alias {alias:?} in column ref {spec:?}"))?;
            if !set.contains(&col.to_ascii_lowercase()) {
                bail!("column {col:?} not in allow-list for table {alias:?}");
            }
            return Ok(format!("\"{}\".\"{}\"", alias, col));
        }
        if self.has_joins {
            bail!(
                "column {spec:?} is ambiguous in a join query — qualify as \"Table.column\""
            );
        }
        if !self.primary_allowed.contains(&lc) {
            bail!("column {spec:?} not in allow-list for {}", self.primary_alias);
        }
        Ok(format!("\"{}\"", spec))
    }

    fn check(&self, spec: &str) -> Result<()> {
        self.render(spec).map(|_| ())
    }
}

pub async fn execute(
    pool: &PgPool,
    user_roles: &[String],
    requester: &str,
    req: &QueryRequest,
) -> Result<QueryResponse> {
    let started = Utc::now();
    let (table_name, kind) = resolve_table(pool, req).await?;

    // Authorization: caller must have at least one role with can_read = 1 on this (schema, table).
    let (perm_schema, perm_table) = match &kind {
        ResolvedKind::System => ("SYSTEM".to_string(), table_name.clone()),
        ResolvedKind::View { target_schema, target_table } => {
            (target_schema.clone(), target_table.clone())
        }
    };
    if !has_read_permission(pool, user_roles, &perm_schema, &perm_table).await? {
        bail!("forbidden: role(s) {:?} not granted read on {}.{}", user_roles, perm_schema, perm_table);
    }

    let allowed_columns: Vec<String> = match &kind {
        ResolvedKind::System => system_columns(&table_name)
            .ok_or_else(|| anyhow!("no allow-list for system table {table_name}"))?
            .iter()
            .map(|s| s.to_string())
            .collect(),
        ResolvedKind::View { target_schema, target_table } => {
            view_columns(pool, target_schema, target_table).await?
        }
    };
    let allowed_lc: std::collections::HashSet<String> =
        allowed_columns.iter().map(|s| s.to_ascii_lowercase()).collect();

    // Aggregation aliases become legal sort/filter columns too
    let mut alias_set: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(agg) = &req.aggregations {
        for a in agg {
            let alias = a
                .alias
                .clone()
                .unwrap_or_else(|| format!("{}_{}", a.function.to_lowercase(), a.column));
            alias_set.insert(alias.to_ascii_lowercase());
        }
    }

    // ---- JOIN RESOLUTION ----
    // For each join: resolve to a view, check permissions, extract its allowed columns.
    // Alias defaults to the (uppercased) target table name.
    let joins_spec = req.joins.clone().unwrap_or_default();
    let primary_alias = req
        .table
        .to_string();
    let mut joined_meta: Vec<(String, String, std::collections::HashSet<String>)> = Vec::new(); // (alias, view_name, allowed_lc)
    for j in &joins_spec {
        let inner_req = QueryRequest {
            table: j.table.clone(),
            target_schema: j.target_schema.clone(),
            columns: None, filters: None, sort: None, limit: None, offset: None,
            group_by: None, aggregations: None, pivot: None, include_total: None,
            joins: None, having: None,
        };
        let (jview, jkind) = resolve_table(pool, &inner_req).await?;
        let (js, jt) = match &jkind {
            ResolvedKind::System => ("SYSTEM".to_string(), jview.clone()),
            ResolvedKind::View { target_schema, target_table } => {
                (target_schema.clone(), target_table.clone())
            }
        };
        if !has_read_permission(pool, user_roles, &js, &jt).await? {
            bail!("forbidden: role(s) {:?} not granted read on {}.{}", user_roles, js, jt);
        }
        let jcols: Vec<String> = match &jkind {
            ResolvedKind::System => system_columns(&jview)
                .ok_or_else(|| anyhow!("no allow-list for system table {jview}"))?
                .iter().map(|s| s.to_string()).collect(),
            ResolvedKind::View { target_schema, target_table } => {
                view_columns(pool, target_schema, target_table).await?
            }
        };
        let jset: std::collections::HashSet<String> =
            jcols.iter().map(|s| s.to_ascii_lowercase()).collect();
        let alias = j.alias.clone().unwrap_or_else(|| j.table.clone());
        joined_meta.push((alias, jview, jset));
    }
    let has_joins = !joined_meta.is_empty();

    // Build alias → aggregate-expression map so HAVING can substitute the alias
    // with the underlying `FUNC("col")` expression (Postgres doesn't accept
    // SELECT-list aliases in HAVING).
    let mut agg_expr: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Some(agg) = &req.aggregations {
        for a in agg {
            let alias = a
                .alias
                .clone()
                .unwrap_or_else(|| format!("{}_{}", a.function.to_lowercase(), a.column.replace('.', "_")));
            let col_sql = if a.column.contains('.') {
                let (aa, cc) = a.column.split_once('.').unwrap();
                format!("\"{}\".\"{}\"", aa, cc)
            } else {
                format!("\"{}\"", a.column)
            };
            agg_expr.insert(alias.to_ascii_lowercase(), format!("{}({})", a.function.to_uppercase(), col_sql));
        }
    }

    let col_ctx = ColumnCtx {
        primary_alias: primary_alias.clone(),
        primary_allowed: allowed_lc.clone(),
        joined: joined_meta.iter().map(|(a, _, s)| (a.clone(), s.clone())).collect(),
        agg_aliases: alias_set.clone(),
        agg_expr,
        has_joins,
    };
    let check_col = |c: &str| -> Result<()> { col_ctx.check(c) };
    let render_col = |c: &str| -> Result<String> { col_ctx.render(c) };

    let pivot = req.pivot.clone();
    if let Some(p) = &pivot {
        for c in p.rows.iter().chain(p.columns.iter()) {
            check_col(c)?;
        }
        for a in &p.values {
            check_col(&a.column)?;
            require_agg(&a.function)?;
        }
        return execute_pivot(pool, requester, started, &table_name, p, &allowed_columns).await;
    }

    // ---- SELECT-list ----
    let mut select_cols: Vec<String> = Vec::new();
    if let Some(agg) = &req.aggregations {
        if let Some(g) = &req.group_by {
            for c in g {
                select_cols.push(render_col(c)?);
            }
        }
        for a in agg {
            let col_sql = render_col(&a.column)?;
            require_agg(&a.function)?;
            let alias = a
                .alias
                .clone()
                .unwrap_or_else(|| format!("{}_{}", a.function.to_lowercase(), a.column.replace('.', "_")));
            select_cols.push(format!("{}({}) AS \"{}\"", a.function.to_uppercase(), col_sql, alias));
        }
    } else if let Some(cols) = &req.columns {
        for c in cols {
            select_cols.push(render_col(c)?);
        }
    } else if !has_joins {
        for c in &allowed_columns {
            select_cols.push(format!("\"{}\"", c));
        }
    } else {
        // With joins but no explicit column list, select all from every participating table.
        for c in &allowed_columns {
            select_cols.push(format!("\"{}\".\"{}\"", primary_alias, c));
        }
        for (a, _, cols) in &joined_meta {
            for c in cols {
                select_cols.push(format!("\"{}\".\"{}\"", a, c));
            }
        }
    }
    if select_cols.is_empty() {
        select_cols.push("*".to_string());
    }

    // ---- WHERE ----
    let mut params: Vec<Value> = Vec::new();
    let where_sql = build_where_ctx(req.filters.as_ref(), &col_ctx, &mut params, "WHERE")?;

    // ---- GROUP BY ----
    let group_by_sql = req
        .group_by
        .as_ref()
        .map(|g| {
            let rendered: Result<Vec<String>> = g.iter().map(|c| render_col(c)).collect();
            Ok::<String, anyhow::Error>(format!(" GROUP BY {}", rendered?.join(", ")))
        })
        .transpose()?
        .unwrap_or_default();

    // ---- HAVING (post-aggregation filter) ----
    let having_sql = build_where_ctx(req.having.as_ref(), &col_ctx, &mut params, "HAVING")?;

    // ---- ORDER BY ----
    let order_by_sql = if let Some(sort) = &req.sort {
        let mut parts = Vec::new();
        for s in sort {
            parts.push(format!(
                "{} {}",
                render_col(&s.column)?,
                if s.desc { "DESC" } else { "ASC" }
            ));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!(" ORDER BY {}", parts.join(", "))
        }
    } else {
        String::new()
    };

    // ---- LIMIT / OFFSET ----
    let limit = req.limit.unwrap_or(1000).clamp(1, 50_000);
    let offset = req.offset.unwrap_or(0).max(0);

    // ---- FROM + JOINs ----
    // Physical relation names must be lowercase: Postgres folded our DDL
    // identifiers to lowercase, and quoted identifiers are case-sensitive.
    // Aliases keep the caller's casing (they're consistently quoted everywhere).
    let physical_primary = table_name.to_lowercase();
    let from_sql = if has_joins {
        let mut s = format!("\"{}\" AS \"{}\"", physical_primary, primary_alias);
        for (spec, (alias, view, _)) in joins_spec.iter().zip(joined_meta.iter()) {
            let jt = spec.join_type.to_uppercase();
            if !matches!(jt.as_str(), "INNER" | "LEFT" | "RIGHT" | "FULL") {
                bail!("join_type must be one of INNER/LEFT/RIGHT/FULL");
            }
            if spec.on.is_empty() {
                bail!("join on {alias} must have at least one ON clause");
            }
            let on_parts: Result<Vec<String>> = spec.on.iter().map(|jo| {
                // left may be unqualified (primary) or qualified
                let left_rendered = if jo.left.contains('.') {
                    render_col(&jo.left)?
                } else {
                    // Prepend primary alias
                    render_col(&format!("{}.{}", primary_alias, jo.left))?
                };
                let right_rendered = render_col(&format!("{}.{}", alias, jo.right))?;
                Ok(format!("{left_rendered} = {right_rendered}"))
            }).collect();
            s.push_str(&format!(
                " {jt} JOIN \"{}\" AS \"{alias}\" ON {}",
                view.to_lowercase(),
                on_parts?.join(" AND ")
            ));
        }
        s
    } else {
        format!("\"{}\"", physical_primary)
    };

    let sql = format!(
        "SELECT {} FROM {} {}{}{}{} LIMIT {} OFFSET {}",
        select_cols.join(", "),
        from_sql,
        where_sql,
        group_by_sql,
        having_sql,
        order_by_sql,
        limit,
        offset
    );

    // Execute (bind inline — concrete sqlite Arguments type)
    let mut q = sqlx::query(&sql);
    for p in &params {
        q = match p {
            Value::Null => q.bind::<Option<String>>(None),
            Value::Bool(b) => q.bind(*b as i64),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    q.bind(i)
                } else if let Some(f) = n.as_f64() {
                    q.bind(f)
                } else {
                    q.bind(n.to_string())
                }
            }
            Value::String(s) => q.bind(s.clone()),
            other => q.bind(other.to_string()),
        };
    }
    let rows = q.fetch_all(pool).await?;

    let mut out: Vec<Value> = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(sqlite_row_to_json(row)?);
    }

    let total = if req.include_total.unwrap_or(false) {
        let count_sql = format!(
            "SELECT COUNT(*) FROM (SELECT 1 FROM {} {}{}{}) AS _c",
            from_sql, where_sql, group_by_sql, having_sql
        );
        let mut cq = sqlx::query_as::<_, (i64,)>(&count_sql);
        for p in &params {
            cq = match p {
                Value::Null => cq.bind::<Option<String>>(None),
                Value::Bool(b) => cq.bind(*b as i64),
                Value::Number(n) => {
                    if let Some(i) = n.as_i64() {
                        cq.bind(i)
                    } else if let Some(f) = n.as_f64() {
                        cq.bind(f)
                    } else {
                        cq.bind(n.to_string())
                    }
                }
                Value::String(s) => cq.bind(s.clone()),
                other => cq.bind(other.to_string()),
            };
        }
        Some(cq.fetch_one(pool).await?.0)
    } else {
        None
    };

    let exec_ms = (Utc::now() - started).num_milliseconds();
    let query_id = audit_query(pool, requester, req, &sql, &out, total, exec_ms, "OK", None).await?;

    // Output column order = first row's key order (SELECT order, preserved by serde_json).
    let columns: Vec<String> = out
        .first()
        .and_then(|r| r.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();

    Ok(QueryResponse {
        metadata: QueryMetadata {
            query_id,
            execution_ms: exec_ms,
            total_records: total,
            returned_records: out.len() as i64,
            columns,
        },
        data: out,
    })
}

async fn execute_pivot(
    pool: &PgPool,
    requester: &str,
    started: chrono::DateTime<Utc>,
    table_name: &str,
    pivot: &PivotSpec,
    _allowed_columns: &[String],
) -> Result<QueryResponse> {
    // Long-form result, then collapse client-side.
    let mut select_parts: Vec<String> = Vec::new();
    for c in &pivot.rows {
        select_parts.push(format!("\"{c}\""));
    }
    for c in &pivot.columns {
        select_parts.push(format!("\"{c}\""));
    }
    for a in &pivot.values {
        let alias = a
            .alias
            .clone()
            .unwrap_or_else(|| format!("{}_{}", a.function.to_lowercase(), a.column));
        select_parts.push(format!("{}(\"{}\") AS \"{}\"", a.function.to_uppercase(), a.column, alias));
    }

    let mut group_by_parts: Vec<String> = Vec::new();
    for c in pivot.rows.iter().chain(pivot.columns.iter()) {
        group_by_parts.push(format!("\"{c}\""));
    }

    let sql = format!(
        "SELECT {} FROM \"{}\" GROUP BY {} LIMIT 50000",
        select_parts.join(", "),
        table_name.to_lowercase(),
        group_by_parts.join(", ")
    );

    let rows = sqlx::query(&sql).fetch_all(pool).await?;
    let long: Vec<Value> = rows
        .iter()
        .map(sqlite_row_to_json)
        .collect::<Result<_, _>>()?;

    // Collapse: row key (concatenated row columns) → {pivot column tag → values}
    let mut grouped: HashMap<String, serde_json::Map<String, Value>> = HashMap::new();
    for r in &long {
        let row_obj = r.as_object().ok_or_else(|| anyhow!("non-object pivot row"))?;
        let mut row_key_parts = Vec::new();
        let mut base = serde_json::Map::new();
        for c in &pivot.rows {
            let v = row_obj.get(c).cloned().unwrap_or(Value::Null);
            row_key_parts.push(v.to_string());
            base.insert(c.clone(), v);
        }
        let row_key = row_key_parts.join("||");
        let entry = grouped.entry(row_key).or_insert(base);
        let col_label: String = pivot
            .columns
            .iter()
            .map(|c| row_obj.get(c).map(value_to_string).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("_");
        for a in &pivot.values {
            let alias = a
                .alias
                .clone()
                .unwrap_or_else(|| format!("{}_{}", a.function.to_lowercase(), a.column));
            let label = format!("{col_label}__{alias}");
            entry.insert(label, row_obj.get(&alias).cloned().unwrap_or(Value::Null));
        }
    }

    let data: Vec<Value> = grouped.into_values().map(Value::Object).collect();
    let exec_ms = (Utc::now() - started).num_milliseconds();
    let dummy_req = QueryRequest {
        table: table_name.into(),
        target_schema: None,
        columns: None,
        filters: None,
        sort: None,
        limit: None,
        offset: None,
        group_by: None,
        aggregations: None,
        pivot: Some(pivot.clone()),
        include_total: None,
        joins: None,
        having: None,
    };
    let query_id = audit_query(pool, requester, &dummy_req, &sql, &data, None, exec_ms, "OK", None).await?;

    let columns: Vec<String> = data
        .first()
        .and_then(|r| r.as_object())
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    Ok(QueryResponse {
        metadata: QueryMetadata {
            query_id,
            execution_ms: exec_ms,
            total_records: None,
            returned_records: data.len() as i64,
            columns,
        },
        data,
    })
}

fn require_agg(name: &str) -> Result<()> {
    if !AGG_FUNCS.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        bail!("aggregation function {name:?} not allowed; allowed: {:?}", AGG_FUNCS);
    }
    Ok(())
}

async fn has_read_permission(
    pool: &PgPool,
    roles: &[String],
    target_schema: &str,
    target_table: &str,
) -> Result<bool> {
    if roles.iter().any(|r| r == "ADMINISTRATOR") {
        return Ok(true);
    }
    let (n,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        SELECT COUNT(*) FROM TABLE_PERMISSION tp
        JOIN ROLE_MASTER r ON r.role_id = tp.role_id
        WHERE r.role_name = ANY($1)
          AND tp.target_schema = $2 AND tp.target_table = $3 AND tp.can_read = 1
        "#,
    )
    .bind(roles)
    .bind(target_schema)
    .bind(target_table)
    .fetch_one(pool)
    .await?;
    Ok(n > 0)
}

/// Context-aware WHERE / HAVING builder. Emits Postgres `$N` binds and
/// resolves column references through `ctx.render(...)` so both qualified
/// `Table.col` and unqualified `col` refs work, with allow-list validation.
///
/// Supports one extra op vs `build_where`: **`or`** — an array of nested
/// filter maps combined with OR: `{"op":"or","value":[{a: 1},{b: 2}]}`.
fn build_where_ctx(
    filters: Option<&Value>,
    ctx: &ColumnCtx,
    params: &mut Vec<Value>,
    clause: &str, // "WHERE" or "HAVING"
) -> Result<String> {
    let filters = match filters {
        Some(Value::Object(m)) if !m.is_empty() => m,
        _ => return Ok(String::new()),
    };

    fn push_ph(params: &mut Vec<Value>, v: Value) -> String {
        params.push(v);
        format!("${}", params.len())
    }

    // Recursive helper so `or` can nest arbitrary maps.
    fn build_map(
        m: &serde_json::Map<String, Value>,
        ctx: &ColumnCtx,
        params: &mut Vec<Value>,
    ) -> Result<String> {
        let mut parts: Vec<String> = Vec::new();
        for (col, spec) in m {
            // Special "or" pseudo-key: value is an array of sub-maps.
            if col.eq_ignore_ascii_case("or") {
                if let Some(arr) = spec.as_array() {
                    let mut sub_parts = Vec::new();
                    for item in arr {
                        if let Value::Object(sub) = item {
                            let s = build_map(sub, ctx, params)?;
                            if !s.is_empty() {
                                sub_parts.push(format!("({})", s));
                            }
                        }
                    }
                    if !sub_parts.is_empty() {
                        parts.push(format!("({})", sub_parts.join(" OR ")));
                    }
                    continue;
                } else {
                    bail!("`or` expects an array of filter maps");
                }
            }

            let col_sql = ctx.render(col)?;
            match spec {
                Value::Null => parts.push(format!("{col_sql} IS NULL")),
                Value::Object(o) => {
                    let op = o.get("op").and_then(|v| v.as_str()).unwrap_or("eq").to_ascii_lowercase();
                    let v = o.get("value").cloned().unwrap_or(Value::Null);
                    match op.as_str() {
                        "eq"   => parts.push(format!("{col_sql} = {}",  push_ph(params, v))),
                        "ne"   => parts.push(format!("{col_sql} <> {}", push_ph(params, v))),
                        "lt"   => parts.push(format!("{col_sql} < {}",  push_ph(params, v))),
                        "lte"  => parts.push(format!("{col_sql} <= {}", push_ph(params, v))),
                        "gt"   => parts.push(format!("{col_sql} > {}",  push_ph(params, v))),
                        "gte"  => parts.push(format!("{col_sql} >= {}", push_ph(params, v))),
                        "like" => parts.push(format!("{col_sql} LIKE {}", push_ph(params, v))),
                        "ilike" => parts.push(format!("{col_sql} ILIKE {}", push_ph(params, v))),
                        "in" => {
                            let arr = v.as_array().ok_or_else(|| anyhow!("in expects array"))?;
                            if arr.is_empty() {
                                parts.push("1 = 0".to_string());
                            } else {
                                let phs: Vec<String> = arr.iter().map(|i| push_ph(params, i.clone())).collect();
                                parts.push(format!("{col_sql} IN ({})", phs.join(",")));
                            }
                        }
                        "between" => {
                            let arr = v.as_array().ok_or_else(|| anyhow!("between expects [lo, hi]"))?;
                            if arr.len() != 2 { bail!("between expects [lo, hi]"); }
                            let lo = push_ph(params, arr[0].clone());
                            let hi = push_ph(params, arr[1].clone());
                            parts.push(format!("{col_sql} BETWEEN {lo} AND {hi}"));
                        }
                        "isnull"  => parts.push(format!("{col_sql} IS NULL")),
                        "notnull" => parts.push(format!("{col_sql} IS NOT NULL")),
                        other => bail!("unsupported filter op {other:?}"),
                    }
                }
                other => {
                    let ph = push_ph(params, other.clone());
                    parts.push(format!("{col_sql} = {ph}"));
                }
            }
        }
        Ok(parts.join(" AND "))
    }

    let body = build_map(filters, ctx, params)?;
    if body.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!(" {clause} {body}"))
    }
}


fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn sqlite_row_to_json(row: &sqlx::postgres::PgRow) -> Result<Value> {
    use sqlx::ValueRef;
    let mut obj = serde_json::Map::new();
    for col in row.columns() {
        let name = col.name();
        let i = col.ordinal();

        // Postgres reports rich type_info() names — dispatch on canonical names.
        let raw = row.try_get_raw(i)?;
        if raw.is_null() {
            obj.insert(name.to_string(), Value::Null);
            continue;
        }
        let tn = raw.type_info();
        let runtime = tn.name();
        let v: Value = match runtime {
            "INT2" | "INT4" | "INT8" | "BIGINT" | "SMALLINT" | "OID" => row
                .try_get::<i64, _>(i)
                .ok()
                .map(|n| json!(n))
                .unwrap_or(Value::Null),
            "FLOAT4" | "FLOAT8" | "NUMERIC" => row
                .try_get::<f64, _>(i)
                .ok()
                .map(|n| json!(n))
                .unwrap_or(Value::Null),
            "BOOL" => row
                .try_get::<bool, _>(i)
                .ok()
                .map(|b| json!(b))
                .unwrap_or(Value::Null),
            "BYTEA" => Value::Null,
            "JSON" | "JSONB" => row
                .try_get::<Value, _>(i)
                .ok()
                .unwrap_or(Value::Null),
            _ => row
                .try_get::<String, _>(i)
                .ok()
                .map(Value::String)
                .unwrap_or_else(|| {
                    row.try_get::<f64, _>(i)
                        .ok()
                        .map(|n| json!(n))
                        .or_else(|| row.try_get::<i64, _>(i).ok().map(|n| json!(n)))
                        .unwrap_or(Value::Null)
                }),
        };
        obj.insert(name.to_string(), v);
    }
    Ok(Value::Object(obj))
}

#[allow(clippy::too_many_arguments)] // audit record fields are explicit by design
async fn audit_query(
    pool: &PgPool,
    requester: &str,
    req: &QueryRequest,
    sql_executed: &str,
    data: &[Value],
    total: Option<i64>,
    execution_ms: i64,
    status: &str,
    error: Option<String>,
) -> Result<i64> {
    let payload = serde_json::to_string(&AuditPayload {
        request: req,
        sql_executed,
    })
    .context("audit payload")?;
    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO QUERY_AUDIT (
            requester, payload, execution_ms, total_rows, returned_rows, status, error_message
        ) VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING audit_id
        "#,
    )
    .bind(requester)
    .bind(&payload)
    .bind(execution_ms)
    .bind(total)
    .bind(data.len() as i64)
    .bind(status)
    .bind(error)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

#[derive(Serialize)]
struct AuditPayload<'a> {
    request: &'a QueryRequest,
    sql_executed: &'a str,
}

// Allow Deserialize → Serialize on QueryRequest for audit logging.
impl Serialize for QueryRequest {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        // Re-encode via serde_json round-trip — simplest given the nested Value fields.
        let v = serde_json::json!({
            "table": self.table,
            "target_schema": self.target_schema,
            "columns": self.columns,
            "filters": self.filters,
            "sort": self.sort.as_ref().map(|s| s.iter().map(|x| json!({"column": x.column, "desc": x.desc})).collect::<Vec<_>>()),
            "limit": self.limit,
            "offset": self.offset,
            "group_by": self.group_by,
            "aggregations": self.aggregations.as_ref().map(|a| a.iter().map(|x| json!({"column": x.column, "function": x.function, "alias": x.alias})).collect::<Vec<_>>()),
            "pivot": self.pivot.as_ref().map(|p| json!({
                "rows": p.rows, "columns": p.columns,
                "values": p.values.iter().map(|x| json!({"column": x.column, "function": x.function, "alias": x.alias})).collect::<Vec<_>>()
            })),
            "include_total": self.include_total,
        });
        v.serialize(ser)
    }
}
