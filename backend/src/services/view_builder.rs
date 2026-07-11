use anyhow::Result;
use sqlx::PgPool;

use crate::models::field_mapping_config::FieldMappingConfig;
use crate::models::target_schema_config::TargetSchemaConfig;

/// Generate the SQL view name for a (target_schema, target_table) pair.
/// Lowercased + underscore-joined so /api/data/query can resolve a flat table_name.
pub fn view_name(target_schema: &str, target_table: &str) -> String {
    format!(
        "v_{}_{}",
        sanitize(target_schema),
        sanitize(target_table)
    )
    .to_lowercase()
}

/// Drop + recreate the SQL view for a single target schema config row.
pub async fn refresh_view(pool: &PgPool, schema: &TargetSchemaConfig) -> Result<String> {
    let mappings: Vec<FieldMappingConfig> = sqlx::query_as::<_, FieldMappingConfig>(
        "SELECT * FROM FIELD_MAPPING_CONFIG WHERE schema_id = $1 AND active_flag = 1 ORDER BY mapping_id",
    )
    .bind(schema.schema_id)
    .fetch_all(pool)
    .await?;

    let view = view_name(&schema.target_schema, &schema.target_table);

    let mut cols = vec![
        "target_record_id".to_string(),
        "feed_id".to_string(),
        "parent_feed_id".to_string(),
        "source_system".to_string(),
        "feed_type".to_string(),
        "business_date".to_string(),
        "source_file_name".to_string(),
        "source_row_number".to_string(),
        "primary_key_value".to_string(),
        "load_timestamp".to_string(),
        "record_version".to_string(),
    ];
    for m in &mappings {
        // Postgres: target_payload is TEXT holding a JSON object. Cast to jsonb
        // and extract with ->> (which yields text), then cast to the target type.
        // Column name is embedded as a SQL literal — sanitize double-quotes only.
        let col_lit = m.target_column.replace('\'', "''");
        let extract = format!("(target_payload::jsonb ->> '{col_lit}')");
        let cast = match m.data_type.to_ascii_uppercase().as_str() {
            "INTEGER" | "INT" | "BIGINT" => format!(
                "NULLIF({extract}, '')::bigint AS \"{c}\"",
                c = m.target_column
            ),
            "DECIMAL" | "NUMERIC" | "FLOAT" | "DOUBLE" | "REAL" => format!(
                "NULLIF({extract}, '')::double precision AS \"{c}\"",
                c = m.target_column
            ),
            "BOOLEAN" => format!(
                // stored as 0/1/true/false strings — coerce to bool via double negation
                "CASE WHEN {extract} IN ('1','true','TRUE','t') THEN true WHEN {extract} IN ('0','false','FALSE','f') THEN false ELSE NULL END AS \"{c}\"",
                c = m.target_column
            ),
            _ => format!("{extract} AS \"{c}\"", c = m.target_column),
        };
        cols.push(cast);
    }

    let drop = format!("DROP VIEW IF EXISTS \"{view}\"");
    let create = format!(
        "CREATE VIEW \"{view}\" AS SELECT\n    {cols}\nFROM TARGET_RECORD\nWHERE schema_id = {sid} AND active_flag = 1",
        cols = cols.join(",\n    "),
        sid = schema.schema_id
    );

    sqlx::query(&drop).execute(pool).await?;
    sqlx::query(&create).execute(pool).await?;
    Ok(view)
}

pub async fn refresh_all_views(pool: &PgPool) -> Result<Vec<String>> {
    let schemas: Vec<TargetSchemaConfig> = sqlx::query_as::<_, TargetSchemaConfig>(
        "SELECT * FROM TARGET_SCHEMA_CONFIG WHERE active_flag = 1",
    )
    .fetch_all(pool)
    .await?;
    let mut views = Vec::new();
    for s in schemas {
        views.push(refresh_view(pool, &s).await?);
    }
    Ok(views)
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}
