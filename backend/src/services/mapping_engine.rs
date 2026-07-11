use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::collections::BTreeMap;

use crate::models::feed_upload::FeedUpload;
use crate::models::field_mapping_config::FieldMappingConfig;
use crate::models::key_mapping_config::KeyMappingConfig;
use crate::models::staging_record::StagingRecord;
use crate::models::target_schema_config::TargetSchemaConfig;
use crate::services::transforms;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MappingError {
    pub target_column: Option<String>,
    pub source_column: Option<String>,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MappedRow {
    pub source_row_number: i64,
    pub values: BTreeMap<String, Value>,
    pub errors: Vec<MappingError>,
    pub primary_key_value: Option<String>,
    pub candidate_key_values: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct KeyDef {
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SchemaMapping {
    pub schema_id: i64,
    pub target_schema: String,
    pub target_table: String,
    pub target_columns: Vec<String>,
    pub primary_key: Option<KeyDef>,
    pub candidate_keys: Vec<KeyDef>,
    pub rows: Vec<MappedRow>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MappingResult {
    pub feed_id: String,
    pub schemas: Vec<SchemaMapping>,
}

pub async fn run_for_feed(pool: &PgPool, feed: &FeedUpload) -> Result<MappingResult> {
    let target_schemas: Vec<TargetSchemaConfig> = sqlx::query_as::<_, TargetSchemaConfig>(
        r#"
        SELECT * FROM TARGET_SCHEMA_CONFIG
        WHERE source_system = $1 AND feed_type = $2 AND active_flag = 1
        ORDER BY load_sequence
        "#,
    )
    .bind(&feed.source_system)
    .bind(&feed.feed_type)
    .fetch_all(pool)
    .await?;

    let staging: Vec<StagingRecord> = sqlx::query_as::<_, StagingRecord>(
        "SELECT * FROM STAGING_RECORD WHERE feed_id = $1 ORDER BY source_row_number",
    )
    .bind(&feed.feed_id)
    .fetch_all(pool)
    .await?;

    let mut schemas_out = Vec::new();
    for schema in target_schemas {
        let mappings: Vec<FieldMappingConfig> = sqlx::query_as::<_, FieldMappingConfig>(
            r#"
            SELECT * FROM FIELD_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY mapping_id
            "#,
        )
        .bind(schema.schema_id)
        .fetch_all(pool)
        .await?;

        let keys: Vec<KeyMappingConfig> = sqlx::query_as::<_, KeyMappingConfig>(
            r#"
            SELECT * FROM KEY_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY key_type, key_name, key_sequence
            "#,
        )
        .bind(schema.schema_id)
        .fetch_all(pool)
        .await?;

        let mut primary_key: Option<KeyDef> = None;
        let mut candidate_keys: Vec<KeyDef> = Vec::new();
        for (name, group) in group_keys(&keys) {
            let key_type = keys
                .iter()
                .find(|k| k.key_name == name)
                .map(|k| k.key_type.clone())
                .unwrap_or_default();
            let def = KeyDef { name: name.clone(), columns: group };
            if key_type == "PRIMARY" {
                primary_key = Some(def);
            } else {
                candidate_keys.push(def);
            }
        }

        let target_columns: Vec<String> = mappings.iter().map(|m| m.target_column.clone()).collect();

        let mut rows_out = Vec::with_capacity(staging.len());
        for s in &staging {
            let payload: Value = serde_json::from_str(&s.raw_payload)?;
            let mut values: BTreeMap<String, Value> = BTreeMap::new();
            let mut errors: Vec<MappingError> = Vec::new();

            for m in &mappings {
                let raw = payload
                    .get(&m.source_column)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let rule = m
                    .transformation_rule
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Value>(s).ok());

                let coerced = transforms::apply(
                    &raw,
                    rule.as_ref(),
                    &m.data_type,
                    m.default_value.as_deref(),
                );

                match coerced {
                    Ok(v) => {
                        if v.is_null() && m.mandatory_flag == 1 {
                            errors.push(MappingError {
                                target_column: Some(m.target_column.clone()),
                                source_column: Some(m.source_column.clone()),
                                message: format!(
                                    "mandatory target column '{}' is null/empty",
                                    m.target_column
                                ),
                            });
                        }
                        values.insert(m.target_column.clone(), v);
                    }
                    Err(e) => {
                        errors.push(MappingError {
                            target_column: Some(m.target_column.clone()),
                            source_column: Some(m.source_column.clone()),
                            message: format!("transform/coerce failed: {e}"),
                        });
                        values.insert(m.target_column.clone(), Value::Null);
                    }
                }
            }

            let primary_key_value = primary_key.as_ref().map(|k| serialize_key(k, &values));
            let mut candidate_key_values = BTreeMap::new();
            for k in &candidate_keys {
                candidate_key_values.insert(k.name.clone(), serialize_key(k, &values));
            }

            rows_out.push(MappedRow {
                source_row_number: s.source_row_number,
                values,
                errors,
                primary_key_value,
                candidate_key_values,
            });
        }

        schemas_out.push(SchemaMapping {
            schema_id: schema.schema_id,
            target_schema: schema.target_schema,
            target_table: schema.target_table,
            target_columns,
            primary_key,
            candidate_keys,
            rows: rows_out,
        });
    }

    Ok(MappingResult {
        feed_id: feed.feed_id.clone(),
        schemas: schemas_out,
    })
}

fn group_keys(keys: &[KeyMappingConfig]) -> Vec<(String, Vec<String>)> {
    let mut by_name: BTreeMap<String, Vec<&KeyMappingConfig>> = BTreeMap::new();
    for k in keys {
        by_name.entry(k.key_name.clone()).or_default().push(k);
    }
    by_name
        .into_iter()
        .map(|(name, mut group)| {
            group.sort_by_key(|k| k.key_sequence);
            (name, group.iter().map(|k| k.column_name.clone()).collect())
        })
        .collect()
}

fn serialize_key(key: &KeyDef, values: &BTreeMap<String, Value>) -> String {
    let parts: Vec<String> = key
        .columns
        .iter()
        .map(|c| {
            values
                .get(c)
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                })
                .unwrap_or_default()
        })
        .collect();
    parts.join("||")
}
