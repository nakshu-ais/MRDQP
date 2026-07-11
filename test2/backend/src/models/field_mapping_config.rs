use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct FieldMappingConfig {
    pub mapping_id: i64,
    pub source_system: String,
    pub feed_type: String,
    pub schema_id: i64,
    pub mapping_group: String,
    pub source_column: String,
    pub target_column: String,
    pub data_type: String,
    pub mandatory_flag: i64,
    pub default_value: Option<String>,
    pub transformation_rule: Option<String>,
    pub effective_date: String,
    pub expiry_date: Option<String>,
    pub mapping_version: i64,
    pub active_flag: i64,
    pub created_at: String,
    pub created_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FieldMappingConfigUpsert {
    pub source_system: String,
    pub feed_type: String,
    pub schema_id: i64,
    pub mapping_group: String,
    pub source_column: String,
    pub target_column: String,
    pub data_type: String,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub mandatory_flag: Option<bool>,
    pub default_value: Option<String>,
    pub transformation_rule: Option<serde_json::Value>,
    pub effective_date: String,
    pub expiry_date: Option<String>,
    pub mapping_version: Option<i64>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub active_flag: Option<bool>,
}
